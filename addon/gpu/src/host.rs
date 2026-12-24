//! The graphics card, for the picture's modules: the game's own device, and
//! memory to send things up from, used again and again.

use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::{D3D12_HEAP_TYPE_UPLOAD, ID3D12Device, ID3D12Resource};

pub(crate) struct Host {
    pub(crate) device: ID3D12Device,
}

static HOST: OnceLock<Host> = OnceLock::new();

pub(crate) fn set(device: &ID3D12Device) {
    let _ = HOST.set(Host { device: device.clone() });
}

pub(crate) fn host() -> Option<&'static Host> {
    HOST.get()
}

/// Not from outside: where a buffer is in the game's memory is not known.
pub(crate) fn read_title(_: *const u8, _: &mut [u8]) -> bool {
    false
}

/// Upload memory of its holders' alone, and mapped.
pub(crate) struct PooledUpload {
    resource: Option<ID3D12Resource>,
    data: usize,
    bytes: u64,
}

/// What is kept for the next, at most.
const KEPT: u64 = 96 << 20;
/// Resource, address and size of what nobody holds.
static FREE: Mutex<Vec<(ID3D12Resource, usize, u64)>> = Mutex::new(Vec::new());

fn free() -> std::sync::MutexGuard<'static, Vec<(ID3D12Resource, usize, u64)>> {
    FREE.lock().unwrap_or_else(|e| e.into_inner())
}

impl PooledUpload {
    pub(crate) fn new(len: u64) -> Option<Self> {
        let bytes = len.max(1).next_power_of_two().max(64 << 10);
        let there = {
            let mut all = free();
            all.iter().position(|f| f.2 == bytes).map(|i| all.swap_remove(i))
        };
        if let Some((resource, data, bytes)) = there {
            return Some(Self { resource: Some(resource), data, bytes });
        }
        let resource = crate::d3d::buffer(&host()?.device, D3D12_HEAP_TYPE_UPLOAD, bytes).ok()?;
        let mut data = std::ptr::null_mut();
        // SAFETY: an upload buffer, mapped for as long as it is there.
        unsafe { resource.Map(0, None, Some(&mut data)).ok()? };
        Some(Self { resource: Some(resource), data: data as usize, bytes })
    }

    pub(crate) fn resource(&self) -> &ID3D12Resource {
        self.resource.as_ref().expect("held until the drop")
    }

    pub(crate) fn data(&self) -> *mut u8 {
        self.data as *mut u8
    }
}

impl Drop for PooledUpload {
    fn drop(&mut self) {
        let Some(resource) = self.resource.take() else { return };
        let mut all = free();
        if all.iter().map(|f| f.2).sum::<u64>() + self.bytes <= KEPT {
            all.push((resource, self.data, self.bytes));
        }
    }
}
