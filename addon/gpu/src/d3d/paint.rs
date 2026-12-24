//! Puts the pictures of the moment on the card: what LarpMoreBetter does with
//! each submission of its own (`Host::texture_send`), done here by short lists
//! between the game's.

use super::*;
use crate::dashscreen;
use crate::host::PooledUpload;
use crate::mips::Op;

pub static SENT: AtomicU64 = AtomicU64::new(0);

struct Slot {
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    /// What it reads.
    holds: (Vec<Op>, Vec<PooledUpload>),
    busy: u64,
}

pub struct Painter {
    slots: Vec<Slot>,
}

impl Painter {
    pub fn new(device: &ID3D12Device) -> Result<Self> {
        let slots = (0..4)
            .map(|_| unsafe {
                let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
                let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
                list.Close()?;
                Ok(Slot { allocator, list, holds: Default::default(), busy: 0 })
            })
            .collect::<Result<_>>()?;
        tracing::info!("dash screen: textures rest in state {:#x}", rests().0);
        Ok(Self { slots })
    }

    /// Sends what is due, or waits a moment.
    pub fn paint(&mut self, queue: &ID3D12CommandQueue) -> Result<()> {
        let ended = unsafe { FENCE.get().expect("a fence").GetCompletedValue() };
        for slot in self.slots.iter_mut().filter(|s| s.busy <= ended) {
            slot.holds = Default::default();
        }
        let Some(slot) = self.slots.iter_mut().find(|s| s.busy <= ended) else {
            // (All four are still on their way: the card is far behind.)
            std::thread::sleep(Duration::from_millis(2));
            return Ok(());
        };
        let ops = dashscreen::patches(|| true);
        if ops.is_empty() && !pieces::waits() {
            std::thread::sleep(Duration::from_millis(if FOUND.load(Relaxed) == 0 { 20 } else { 3 }));
            return Ok(());
        }
        // SAFETY: nothing on the card uses the list or its memory any more.
        unsafe {
            slot.allocator.Reset()?;
            slot.list.Reset(&slot.allocator, None)?;
        }
        if pieces::waits() {
            let (list, uploads) = (&slot.list, &mut slot.holds.1);
            let copy = |into: &ID3D12Resource, at: u64, bytes: &[u8]| {
                let up = PooledUpload::new(bytes.len() as u64).ok_or(E_OUTOFMEMORY)?;
                // SAFETY: it has room for them, and the list is open.
                unsafe {
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), up.data(), bytes.len());
                    let own = LISTS.copy(list.as_raw());
                    own(list.as_raw(), into.as_raw(), at, up.resource().as_raw(), 0, bytes.len() as u64);
                }
                uploads.push(up);
                Ok(())
            };
            // (Closed and sent here: no buffer may end or change before.)
            pieces::send(copy, || unsafe {
                list.Close()?;
                submit(queue, list)
            })?;
            slot.busy = last();
            slot.holds.0 = Vec::new();
            if !ops.is_empty() {
                return self.pictures(queue, ops);
            }
            return Ok(());
        }
        unsafe { slot.list.Close()? };
        self.pictures(queue, ops)
    }

    fn pictures(&mut self, queue: &ID3D12CommandQueue, ops: Vec<Op>) -> Result<()> {
        let fence = FENCE.get().expect("a fence");
        let slot = loop {
            let ended = unsafe { fence.GetCompletedValue() };
            if let Some(i) = self.slots.iter().position(|s| s.busy <= ended) {
                break &mut self.slots[i];
            }
            std::thread::sleep(Duration::from_millis(1));
            unsafe { crate::host::host().expect("a card").device.GetDeviceRemovedReason()? };
        };
        slot.holds = Default::default();
        let list = &slot.list;
        let mut s = state();
        let mut filled = Vec::new();
        unsafe {
            slot.allocator.Reset()?;
            list.Reset(&slot.allocator, None)?;
            for Op::Patch { into, buffer, copies } in &ops {
                let raw = s.seen.get(&into.id).map_or(std::ptr::null_mut(), |t| t.texture as *mut c_void);
                // SAFETY: ours, or not ended: its watch would have waited for the lock.
                let Some(texture) = into.made().or_else(|| ID3D12Resource::from_raw_borrowed(&raw)) else { continue };
                let state = D3D12_RESOURCE_STATES(into.state.load(Relaxed));
                let own = into.made().is_some();
                // (Ours stay open for the copies after this one, and close below.)
                if state != D3D12_RESOURCE_STATE_COPY_DEST && state != D3D12_RESOURCE_STATE_COMMON {
                    list.ResourceBarrier(&[moved(texture, state, D3D12_RESOURCE_STATE_COPY_DEST)]);
                }
                for (level, at, [x, y]) in copies {
                    list.CopyTextureRegion(&level_of(texture, *level), *x, *y, 0, &placed(buffer.resource(), *at), None);
                }
                if own {
                    into.state.store(D3D12_RESOURCE_STATE_COPY_DEST.0, Relaxed);
                    if copies.iter().any(|c| c.0 == 0) && !into.filled.swap(true, Relaxed) {
                        filled.extend(into.screen());
                    }
                } else if state != D3D12_RESOURCE_STATE_COMMON {
                    list.ResourceBarrier(&[moved(texture, D3D12_RESOURCE_STATE_COPY_DEST, state)]);
                }
            }
            for Op::Patch { into, .. } in &ops {
                if let Some(texture) = into.made().filter(|_| into.state.swap(SHADER_READ.0, Relaxed) != SHADER_READ.0) {
                    list.ResourceBarrier(&[moved(texture, D3D12_RESOURCE_STATE_COPY_DEST, SHADER_READ)]);
                }
            }
            list.Close()?;
            slot.busy = submit(queue, list)?;
        }
        for Op::Patch { into, .. } in &ops {
            if let Some(t) = s.seen.get_mut(&into.id) {
                t.used = slot.busy;
            }
        }
        drop(s);
        slot.holds.0 = ops;
        filled.into_iter().for_each(views::is_ready);
        if SENT.fetch_add(1, Relaxed) == 0 {
            tracing::info!("dash screen: the first picture is on its way");
        }
        Ok(())
    }
}
