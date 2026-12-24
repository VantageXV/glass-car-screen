//! Which texture is at each place of the heap the game draws with, and by that
//! the texture one of LarpMoreBetter's handles names (`mips::shown_image`).
//!
//! LarpMoreBetter's own table of handles cannot be asked from outside. But the
//! game keeps a heap of descriptors in its memory, 32 bytes each, in which
//! LarpMoreBetter writes a mark, and for a texture's view the texture's handle;
//! and its Direct3D 12 heap has the same views at the same places. So: the
//! place of a handle in the first ([`texture`]) is the place of its texture in
//! the second ([`wrote`]). (LarpMoreBetter's has fewer places, and its own ones
//! after the game's.)
//!
//! The game keeps where its heap is ([`game_keeps_it_at`]). If that is not as
//! known, there are no pictures of stations, and nothing else is missing.

use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;

use super::*;
use crate::mips::Image;

/// The heap: its first place, places, and from one to the next.
static HEAP: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
/// A texture's address, by its place; 0: not one.
type Place = AtomicUsize;
static PLACES: OnceLock<Box<[Place]>> = OnceLock::new();
/// The same for the heaps views are made in first: the place itself besides.
static ASIDE: [(AtomicUsize, Place); 4096] = [const { (AtomicUsize::new(0), AtomicUsize::new(0)) }; 4096];

/// The least places the game's heap has.
const LEAST: u32 = 50_000;

fn place(at: usize) -> Option<&'static Place> {
    let [first, count, step] = [0, 1, 2].map(|i| HEAP[i].load(Relaxed));
    let n = at.checked_sub(first).filter(|_| step != 0)? / step;
    (n < count).then(|| PLACES.get()?.get(n)).flatten()
}

fn aside(at: usize) -> &'static (AtomicUsize, Place) {
    &ASIDE[((at as u64 >> 4).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 52) as usize]
}

/// The card draws with these heaps from now on.
pub unsafe fn draws_with(heaps: &[*mut c_void]) {
    static SEEN: AtomicUsize = AtomicUsize::new(0);
    if PLACES.get().is_some() || heaps.first().is_none_or(|h| SEEN.swap(*h as usize, Relaxed) == *h as usize) {
        return;
    }
    for raw in heaps {
        // SAFETY: heaps in use.
        let Some(heap) = (unsafe { ID3D12DescriptorHeap::from_raw_borrowed(raw) }) else { continue };
        let desc = unsafe { heap.GetDesc() };
        if desc.Type != D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV || desc.NumDescriptors < LEAST {
            continue;
        }
        let mut device: Option<ID3D12Device> = None;
        let Some(device) = unsafe { heap.GetDevice(&mut device) }.ok().and(device) else { return };
        let (first, step) = unsafe { (heap.GetCPUDescriptorHandleForHeapStart().ptr, device.GetDescriptorHandleIncrementSize(desc.Type)) };
        if PLACES.set((0..desc.NumDescriptors).map(|_| Place::default()).collect()).is_ok() {
            HEAP[0].store(first, Relaxed);
            HEAP[1].store(desc.NumDescriptors as usize, Relaxed);
            HEAP[2].store(step as usize, Release);
            tracing::info!("the game's views: {} places", desc.NumDescriptors);
        }
        return;
    }
}

fn put(at: usize, texture: usize) {
    if let Some(p) = place(at) {
        p.store(texture, Relaxed);
    } else if texture != 0 || aside(at).0.load(Relaxed) == at {
        let a = aside(at);
        a.1.store(texture, Relaxed);
        a.0.store(at, Relaxed);
    }
}

/// A view of `texture` was written there, or (null) something else.
pub fn wrote(at: usize, texture: *mut c_void) {
    put(at, texture as usize);
}

pub fn copied(to: &[(usize, u32)], from: &[(usize, u32)], step: usize) {
    if PLACES.get().is_none() {
        return;
    }
    let places = |ranges: &[(usize, u32)]| ranges.iter().flat_map(|r| (0..r.1 as usize).map(|i| r.0 + i * step)).collect::<Vec<_>>();
    for (to, from) in places(to).into_iter().zip(places(from)) {
        let there = place(from).or_else(|| Some(aside(from)).filter(|a| a.0.load(Relaxed) == from).map(|a| &a.1));
        put(to, there.map_or(0, |p| p.load(Relaxed)));
    }
}

// ---- The game's side.

const MARK: u32 = u32::from_le_bytes(*b"vVIE");
/// From one of the game's descriptors to the next.
const EACH: usize = 32;
/// The two top bits of a mark's third word if the view is of a handle; the 40
/// lowest of the 62 before them are the handle's, the others say its shape.
const OF_HANDLE: u32 = 3;
const HANDLE_BITS: u32 = 40;

/// The handle's bits in a mark, if it is one of a handle's view.
fn mark(words: [u32; 3]) -> Option<u64> {
    let all = u64::from(words[2]) << 32 | u64::from(words[1]);
    (words[0] == MARK && words[2] >> 30 == OF_HANDLE).then_some(all & ((1 << HANDLE_BITS) - 1))
}

/// The game's memory from `at` on, as far as it can be read.
fn read(at: usize, into: &mut [u8]) -> usize {
    let mut n = 0;
    // SAFETY: a copy by the system, which says if it cannot be read.
    let _ = unsafe { ReadProcessMemory(GetCurrentProcess(), at as _, into.as_mut_ptr().cast(), into.len(), Some(&mut n)) };
    n
}

fn marks(bytes: &[u8]) -> impl Iterator<Item = Option<u64>> + '_ {
    bytes.chunks_exact(EACH).map(|d| mark(std::array::from_fn(|i| u32::from_le_bytes(d[i * 4..][..4].try_into().expect("four")))))
}

/// Where the game keeps the address of its heap's first descriptor, the one
/// after the last, and from one to the next.
static LIST: AtomicUsize = AtomicUsize::new(0);

pub fn game_keeps_it_at(at: usize) {
    LIST.store(at, Release);
}

/// The game's heap: its first descriptor and how many there are; none before
/// it is made.
fn list() -> Option<(usize, usize)> {
    let at = Some(LIST.load(Acquire)).filter(|&l| l != 0)?;
    let mut words = [0; 24];
    if read(at, &mut words) != words.len() {
        return None;
    }
    let [first, end, step] = [0, 8, 16].map(|i| usize::from_le_bytes(words[i..i + 8].try_into().expect("eight")));
    let long = end.checked_sub(first).filter(|&l| first != 0 && step == EACH && l < 1 << 32)?;
    Some((first, long / EACH))
}

/// The texture at a place whose mark is `bits`' handle's.
fn texture(bits: u64) -> Option<u64> {
    let (Some(places), Some((start, count))) = (PLACES.get(), list()) else {
        tracing::info!("the game's views: {} on the card's side, {:?} on the game's", PLACES.get().map_or(0, |p| p.len()), list());
        return None;
    };
    let mut bytes = vec![0; EACH * 4096];
    // Marks, those of handles, and those of this one; the first and what is known there.
    let (mut any, mut handles, mut ours, mut first) = (0, 0, 0, None);
    for block in 0..count.div_ceil(4096) {
        let at = start + block * bytes.len();
        let n = read(at, &mut bytes).min((count - block * 4096) * EACH);
        any += bytes[..n].chunks_exact(EACH).filter(|d| d[..4] == MARK.to_le_bytes()).count();
        for (i, m) in marks(&bytes[..n]).enumerate().filter_map(|(i, m)| Some((i, m?))) {
            handles += 1;
            if m != bits {
                continue;
            }
            ours += 1;
            let raw = places.get(block * 4096 + i).map_or(0, |p| p.load(Relaxed)) as *mut c_void;
            first.get_or_insert((block * 4096 + i, !raw.is_null()));
            let mut now = [0; EACH];
            // LarpMoreBetter holds a texture for as long as a place shows it, and longer. (So: still the same.)
            if raw.is_null() || read(at + i * EACH, &mut now) != EACH || marks(&now).flatten().next() != Some(bits) {
                continue;
            }
            // SAFETY: as just said.
            if let Some(t) = unsafe { ID3D12Resource::from_raw_borrowed(&raw) } {
                return known(t);
            }
        }
    }
    tracing::info!("a station's picture is not among the game's views: {count} of the game's, {any} in use, {handles} of textures, {ours} of this one, the first {first:?}");
    None
}

/// Its number, watched from now on.
fn known(texture: &ID3D12Resource) -> Option<u64> {
    if let Some(id) = number(texture) {
        return Some(id);
    }
    let d = unsafe { texture.GetDesc() };
    let id = {
        let mut s = state();
        s.next += 1;
        let id = s.next;
        // (Never one of a car: not looked at any more.)
        let looks = usize::MAX;
        s.seen.insert(id, Seen { texture: texture.as_raw() as usize, side: d.Width as u32, levels: d.MipLevels.into(), format: d.Format, first: Instant::now(), looks, screen: None, hosted: None, used: 0 });
        id
    };
    watch(texture, id);
    Some(id)
}

pub(crate) fn image(handle: u64) -> Option<Image> {
    let texture = texture(handle & ((1 << HANDLE_BITS) - 1))?;
    levels(texture, Some(1))
        .inspect_err(|e| tracing::warn!("a station's picture was not read: {e}"))
        .ok()
        .map(|(desc, row_bytes, mut all)| Image { width: desc.Width as u32, height: desc.Height, row_bytes, bytes: all.remove(0) })
}

/// The first `count` levels (none: all that are whole blocks) of the texture
/// `id` as the card has them, without gaps between rows; and the bytes of a row
/// of the first. It rests as the game's do.
pub fn levels(id: u64, count: Option<u32>) -> Result<(D3D12_RESOURCE_DESC, u32, Vec<Vec<u8>>)> {
    let device = &crate::host::host().ok_or(E_FAIL)?.device;
    let raw = QUEUE.load(Acquire) as *mut c_void;
    // SAFETY: the game's queue, which lives as long as it does.
    let queue = unsafe { ID3D12CommandQueue::from_raw_borrowed(&raw) }.ok_or(E_FAIL)?;
    unsafe {
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
        let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
        let rest = rests();
        let common = rest == D3D12_RESOURCE_STATE_COMMON;
        let mut s = state();
        let t = s.seen.get_mut(&id).ok_or(E_FAIL)?;
        let raw = t.texture as *mut c_void;
        // SAFETY: not ended: its watch would have waited for the lock, and waits for what is sent under it.
        let texture = ID3D12Resource::from_raw_borrowed(&raw).ok_or(E_FAIL)?;
        let desc = texture.GetDesc();
        let count = count.unwrap_or_else(|| t.levels.min(t.side.ilog2() - 1));
        let n = count as usize;
        let (mut at, mut rows, mut wide, mut total) = (vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); n], vec![0u32; n], vec![0u64; n], 0u64);
        device.GetCopyableFootprints(&desc, 0, count, 0, Some(at.as_mut_ptr()), Some(rows.as_mut_ptr()), Some(wide.as_mut_ptr()), Some(&mut total));
        let back = buffer(device, D3D12_HEAP_TYPE_READBACK, total)?;
        if !common {
            list.ResourceBarrier(&[moved(texture, rest, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        }
        for (i, at) in at.iter().enumerate() {
            list.CopyTextureRegion(&placed(&back, *at), 0, 0, 0, &level_of(texture, i as u32), None);
        }
        if !common {
            list.ResourceBarrier(&[moved(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, rest)]);
        }
        list.Close()?;
        // (Counted: let go again below, and there for as long as LarpMoreBetter wants it.)
        device.MakeResident(&[Some(texture.cast()?)])?;
        let number = submit(queue, &list)?;
        t.used = t.used.max(number);
        drop(s);
        let ran = done(number, Instant::now() + Duration::from_secs(10));
        if let Some(t) = state().seen.get(&id) {
            let raw = t.texture as *mut c_void;
            // SAFETY: as above.
            let texture = ID3D12Resource::from_raw_borrowed(&raw).ok_or(E_FAIL)?;
            let _ = device.Evict(&[Some(texture.cast()?)]);
        }
        if !ran {
            // (The card may still use them.)
            std::mem::forget((back, allocator, list));
            return Err(E_FAIL.into());
        }
        let mut data = std::ptr::null_mut();
        back.Map(0, None, Some(&mut data))?;
        let all = (0..n)
            .map(|i| {
                let first = data.cast::<u8>().add(at[i].Offset as usize);
                let pitch = at[i].Footprint.RowPitch as usize;
                (0..rows[i] as usize).flat_map(|y| std::slice::from_raw_parts(first.add(y * pitch), wide[i] as usize)).copied().collect()
            })
            .collect();
        back.Unmap(0, None);
        Ok((desc, wide[0] as u32, all))
    }
}
