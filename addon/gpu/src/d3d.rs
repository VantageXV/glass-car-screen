//! D3D12 from outside: finds the listed cars' textures among all the game
//! shows, and puts the pictures in their place. No file and no memory of the
//! game is changed.
//!
//! - Some of D3D12's own functions are wrapped (their places in its tables):
//!   those that make and copy views, `ExecuteCommandLists`, and of command
//!   lists `CopyBufferRegion` and `SetDescriptorHeaps`.
//! - Each square BC1 texture is looked at a few times by a small compute
//!   shader: the mean brightness of 32x32 cells. One that is like a car's is
//!   read back and compared as LarpMoreBetter does it (`dashscreen::screen_of`).
//! - Then the views of it show a texture of ours ([`views`]), larger and
//!   brighter, that [`paint`] keeps up to date.
//! - [`pieces`] are buffers of the cars' models, changed on their way to the
//!   card; [`slots`] finds other textures of the game's.
//!
//! No texture or buffer is kept alive by us: each has a [`Watch`] as private
//! data, which D3D12 lets go when it ends, and which waits for our copies then.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;
use windows::core::{GUID, IUnknown, IUnknown_Vtbl, Interface, PCSTR, Result, s, w};

const BATCH: usize = 128;
/// When a texture is looked at, in ms after it was first shown: its levels may
/// come later than its view.
const LOOKS: [u64; 5] = [50, 300, 1000, 3000, 8000];
const SHADER_READ: D3D12_RESOURCE_STATES =
    D3D12_RESOURCE_STATES(D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0 | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE.0);
const KEY: GUID = GUID::from_u128(0x6d0c51f2_8d0e_4c3b_9f0a_7be1c2d4a913);

type CreateSrv = unsafe extern "system" fn(*mut c_void, *mut c_void, *const D3D12_SHADER_RESOURCE_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE);
type CreateCbv = unsafe extern "system" fn(*mut c_void, *const D3D12_CONSTANT_BUFFER_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE);
type CreateUav = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *const D3D12_UNORDERED_ACCESS_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE);
type Handles = *const D3D12_CPU_DESCRIPTOR_HANDLE;
type CopyRanges = unsafe extern "system" fn(*mut c_void, u32, Handles, *const u32, u32, Handles, *const u32, D3D12_DESCRIPTOR_HEAP_TYPE);
type CopyRange = unsafe extern "system" fn(*mut c_void, u32, D3D12_CPU_DESCRIPTOR_HANDLE, D3D12_CPU_DESCRIPTOR_HANDLE, D3D12_DESCRIPTOR_HEAP_TYPE);
type CopyBuffer = unsafe extern "system" fn(*mut c_void, *mut c_void, u64, *mut c_void, u64, u64);
type SetHeaps = unsafe extern "system" fn(*mut c_void, u32, *const *mut c_void);
type Execute = unsafe extern "system" fn(*mut c_void, u32, *const *mut c_void);

static CREATE_SRV: AtomicUsize = AtomicUsize::new(0);
static CREATE_CBV: AtomicUsize = AtomicUsize::new(0);
static CREATE_UAV: AtomicUsize = AtomicUsize::new(0);
static COPY_RANGES: AtomicUsize = AtomicUsize::new(0);
static COPY_RANGE: AtomicUsize = AtomicUsize::new(0);
/// From one descriptor of a view's kind to the next.
static STEP: AtomicUsize = AtomicUsize::new(0);
static EXECUTE: AtomicUsize = AtomicUsize::new(0);
/// The game's queue, once known.
static QUEUE: AtomicUsize = AtomicUsize::new(0);
static STOPPED: AtomicBool = AtomicBool::new(false);
/// How many textures there are with the screen on them.
static FOUND: AtomicUsize = AtomicUsize::new(0);
static VIEWS: AtomicU64 = AtomicU64::new(0);

/// A texture that may be the atlas.
struct Seen {
    texture: usize,
    side: u32,
    levels: u32,
    format: DXGI_FORMAT,
    first: Instant,
    looks: usize,
    /// The place among the listed of the car whose it is, and what the
    /// pictures' modules know it by.
    screen: Option<usize>,
    hosted: Option<Arc<Hosted>>,
    /// The last of our submissions that uses it.
    used: u64,
}

#[derive(Default)]
struct State {
    next: u64,
    seen: HashMap<u64, Seen>,
    /// Direct queues and how many lists each was given.
    queues: HashMap<usize, u64>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
static FENCE: OnceLock<ID3D12Fence> = OnceLock::new();

fn state() -> MutexGuard<'static, State> {
    STATE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

use crate::dashscreen::{self, outside};
use crate::texevents::{Hosted, making};

mod paint;
pub(crate) mod pieces;
pub(crate) mod slots;
mod views;

// ---- Watch: a COM object that tells when its texture ends.

#[repr(C)]
struct Watch {
    vtable: *const IUnknown_Vtbl,
    count: AtomicU32,
    id: u64,
}

unsafe extern "system" fn watch_query(this: *mut c_void, id: *const GUID, out: *mut *mut c_void) -> windows::core::HRESULT {
    unsafe {
        if *id == IUnknown::IID {
            watch_add(this);
            *out = this;
            S_OK
        } else {
            *out = std::ptr::null_mut();
            E_NOINTERFACE
        }
    }
}
unsafe extern "system" fn watch_add(this: *mut c_void) -> u32 {
    unsafe { (*this.cast::<Watch>()).count.fetch_add(1, AcqRel) + 1 }
}
unsafe extern "system" fn watch_release(this: *mut c_void) -> u32 {
    let left = unsafe { (*this.cast::<Watch>()).count.fetch_sub(1, AcqRel) - 1 };
    if left == 0 {
        let id = unsafe { Box::from_raw(this.cast::<Watch>()) }.id;
        let _ = std::panic::catch_unwind(|| ended(id));
    }
    left
}
static WATCH: IUnknown_Vtbl = IUnknown_Vtbl { QueryInterface: watch_query, AddRef: watch_add, Release: watch_release };

/// A texture ends: forgotten, and nothing of ours still uses it on return.
fn ended(id: u64) {
    // (Never for good: D3D12 may hold something of its own here.)
    let until = Instant::now() + Duration::from_secs(1);
    let gone = loop {
        match STATE.get_or_init(Default::default).try_lock() {
            Ok(mut s) => break s.seen.remove(&id),
            Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner().seen.remove(&id),
            Err(_) if Instant::now() > until => {
                STOPPED.store(true, Release);
                tracing::info!("a texture ended while we were busy: stopped");
                return;
            }
            Err(_) => std::thread::sleep(Duration::from_micros(200)),
        }
    };
    let Some(gone) = gone else { return pieces::ended(id) };
    views::ended(id);
    if let Some(screen) = gone.screen {
        FOUND.fetch_sub(1, AcqRel);
        tracing::info!(car = outside::name_of(screen), "the screen's texture ({}) was let go by the game", gone.side);
    }
    done(gone.used, until);
}

/// Waits until the card has done our submission `number`; whether it did.
fn done(number: u64, until: Instant) -> bool {
    let Some(fence) = FENCE.get() else { return number == 0 };
    while unsafe { fence.GetCompletedValue() } < number {
        if Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_micros(200));
    }
    true
}

/// The number of a resource with a [`Watch`], if it has one.
fn number(resource: &ID3D12Resource) -> Option<u64> {
    let mut size = size_of::<usize>() as u32;
    let mut there = std::ptr::null_mut::<c_void>();
    unsafe { resource.GetPrivateData(&KEY, &mut size, Some((&raw mut there).cast())) }.ok()?;
    // SAFETY: only we put something there, and it came with a reference.
    let id = unsafe { there.cast::<Watch>().as_ref() }?.id;
    drop(unsafe { IUnknown::from_raw(there) });
    Some(id)
}

/// Has us told when the resource ends, by `id`. Should it fail, it is as if it
/// ended now.
fn watch(resource: &ID3D12Resource, id: u64) {
    let watch = Box::into_raw(Box::new(Watch { vtable: &WATCH, count: AtomicU32::new(1), id }));
    let watch = unsafe { IUnknown::from_raw(watch.cast()) };
    let _ = unsafe { resource.SetPrivateDataInterface(&KEY, &watch) };
}

/// The number of a buffer, watched from now on.
fn watched(buffer: &ID3D12Resource) -> Option<u64> {
    if let Some(id) = number(buffer) {
        return Some(id);
    }
    let id = {
        let mut s = state();
        s.next += 1;
        s.next
    };
    watch(buffer, id);
    number(buffer)
}

// ---- What D3D12 calls instead of its own.

unsafe extern "system" fn create_srv(
    device: *mut c_void,
    texture: *mut c_void,
    desc: *const D3D12_SHADER_RESOURCE_VIEW_DESC,
    at: D3D12_CPU_DESCRIPTOR_HANDLE,
) {
    let own: CreateSrv = unsafe { std::mem::transmute(CREATE_SRV.load(Acquire)) };
    let write = || unsafe { own(device, texture, desc, at) };
    if STOPPED.load(Relaxed) {
        return views::other(at.ptr, write);
    }
    // SAFETY: the caller's.
    let about = unsafe { desc.as_ref() }.filter(|d| !texture.is_null() && d.ViewDimension == D3D12_SRV_DIMENSION_TEXTURE2D);
    let known = about.filter(|d| d.Format == DXGI_FORMAT_BC1_UNORM_SRGB || d.Format == DXGI_FORMAT_BC1_UNORM).and_then(|d| {
        let (id, screen) = std::panic::catch_unwind(|| unsafe { viewed(texture, d.Format) }).ok()??;
        Some((id, screen, d))
    });
    match known {
        Some((id, screen, d)) => views::write(at.ptr, id, screen, d, |ours| match ours {
            Some((texture, desc)) => unsafe { own(device, texture.as_raw(), &desc, at) },
            None => write(),
        }),
        None => views::other(at.ptr, write),
    }
    slots::wrote(at.ptr, if about.is_some() { texture } else { std::ptr::null_mut() });
}

unsafe extern "system" fn create_cbv(device: *mut c_void, desc: *const D3D12_CONSTANT_BUFFER_VIEW_DESC, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    let own: CreateCbv = unsafe { std::mem::transmute(CREATE_CBV.load(Acquire)) };
    views::other(at.ptr, || unsafe { own(device, desc, at) });
    slots::wrote(at.ptr, std::ptr::null_mut());
}

unsafe extern "system" fn create_uav(
    device: *mut c_void,
    texture: *mut c_void,
    counter: *mut c_void,
    desc: *const D3D12_UNORDERED_ACCESS_VIEW_DESC,
    at: D3D12_CPU_DESCRIPTOR_HANDLE,
) {
    let own: CreateUav = unsafe { std::mem::transmute(CREATE_UAV.load(Acquire)) };
    views::other(at.ptr, || unsafe { own(device, texture, counter, desc, at) });
    slots::wrote(at.ptr, std::ptr::null_mut());
}

unsafe extern "system" fn copy_ranges(
    device: *mut c_void,
    to_count: u32,
    to: Handles,
    to_sizes: *const u32,
    from_count: u32,
    from: Handles,
    from_sizes: *const u32,
    kind: D3D12_DESCRIPTOR_HEAP_TYPE,
) {
    let own: CopyRanges = unsafe { std::mem::transmute(COPY_RANGES.load(Acquire)) };
    let copy = || unsafe { own(device, to_count, to, to_sizes, from_count, from, from_sizes, kind) };
    if kind != D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV || to.is_null() || from.is_null() {
        return copy();
    }
    // SAFETY: the caller's: without sizes each is of one.
    let ranges = |n: u32, at: Handles, sizes: *const u32| -> Vec<(usize, u32)> {
        (0..n as usize).map(|i| unsafe { ((*at.add(i)).ptr, if sizes.is_null() { 1 } else { *sizes.add(i) }) }).collect()
    };
    let (to, from) = (ranges(to_count, to, to_sizes), ranges(from_count, from, from_sizes));
    let step = STEP.load(Relaxed);
    views::copied(&to, &from, step, copy);
    slots::copied(&to, &from, step);
}

unsafe extern "system" fn copy_range(
    device: *mut c_void,
    count: u32,
    to: D3D12_CPU_DESCRIPTOR_HANDLE,
    from: D3D12_CPU_DESCRIPTOR_HANDLE,
    kind: D3D12_DESCRIPTOR_HEAP_TYPE,
) {
    let own: CopyRange = unsafe { std::mem::transmute(COPY_RANGE.load(Acquire)) };
    let copy = || unsafe { own(device, count, to, from, kind) };
    if kind != D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV {
        return copy();
    }
    let (to, from, step) = ([(to.ptr, count)], [(from.ptr, count)], STEP.load(Relaxed));
    views::copied(&to, &from, step, copy);
    slots::copied(&to, &from, step);
}

/// A texture's number, and the screen whose it is if that is known; none if it
/// cannot be a car's.
unsafe fn viewed(texture: *mut c_void, format: DXGI_FORMAT) -> Option<(u64, Option<usize>)> {
    VIEWS.fetch_add(1, Relaxed);
    let resource = unsafe { ID3D12Resource::from_raw_borrowed(&texture) }?;
    if let Some(id) = number(resource) {
        return state().seen.get(&id).map(|t| (id, t.screen));
    }
    let d = unsafe { resource.GetDesc() };
    let side = d.Width as u32;
    let fits = d.Width == u64::from(d.Height) && side.is_power_of_two() && (128..=1024).contains(&side) && d.DepthOrArraySize == 1;
    // (128 texels a side is the level looked at.)
    if !fits || u32::from(d.MipLevels) <= (side / 128).ilog2() {
        return None;
    }
    let id = {
        let mut s = state();
        s.next += 1;
        let id = s.next;
        let levels = d.MipLevels.into();
        s.seen.insert(id, Seen { texture: texture as usize, side, levels, format, first: Instant::now(), looks: 0, screen: None, hosted: None, used: 0 });
        id
    };
    watch(resource, id);
    Some((id, None))
}

/// Everything of ours is made with the device the game draws with: that of the
/// first queue for drawing it uses.
fn takes_device(queue: *mut c_void) {
    if crate::host::host().is_some() {
        return;
    }
    // SAFETY: a queue in use.
    let Some(queue) = (unsafe { ID3D12CommandQueue::from_raw_borrowed(&queue) }) else { return };
    let mut device: Option<ID3D12Device> = None;
    if unsafe { queue.GetDesc() }.Type != D3D12_COMMAND_LIST_TYPE_DIRECT || unsafe { queue.GetDevice(&mut device) }.is_err() {
        return;
    }
    if let Some(device) = device
        && let Ok(fence) = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }
    {
        STEP.store(unsafe { device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) } as usize, Release);
        let _ = FENCE.set(fence);
        crate::host::set(&device);
    }
}

unsafe extern "system" fn execute(queue: *mut c_void, count: u32, lists: *const *mut c_void) {
    let _ = std::panic::catch_unwind(|| {
        takes_device(queue);
        views::used(queue);
        if QUEUE.load(Relaxed) == 0 {
            let Some(q) = (unsafe { ID3D12CommandQueue::from_raw_borrowed(&queue) }) else { return };
            if unsafe { q.GetDesc() }.Type == D3D12_COMMAND_LIST_TYPE_DIRECT {
                *state().queues.entry(queue as usize).or_default() += u64::from(count);
            }
        } else if QUEUE.load(Relaxed) == queue as usize && !STOPPED.load(Relaxed) {
            views::settle(queue);
        }
    });
    let own: Execute = unsafe { std::mem::transmute(EXECUTE.load(Acquire)) };
    unsafe { own(queue, count, lists) };
}

/// The tables of command lists that were changed (there may be one for each
/// kind of list, and for open and closed ones), and what they had.
struct Lists([[AtomicUsize; 3]; 12]);
static LISTS: Lists = Lists([const { [const { AtomicUsize::new(0) }; 3] }; 12]);

impl Lists {
    /// What the table of `list` had in place `n`.
    unsafe fn had(&self, list: *mut c_void, n: usize) -> usize {
        let table = unsafe { list.cast::<usize>().read() };
        let of = self.0.iter().find(|l| l[0].load(Acquire) == table).unwrap_or(&self.0[0]);
        of[n].load(Acquire)
    }

    unsafe fn copy(&self, list: *mut c_void) -> CopyBuffer {
        unsafe { std::mem::transmute(self.had(list, 1)) }
    }

    unsafe fn heaps(&self, list: *mut c_void) -> SetHeaps {
        unsafe { std::mem::transmute(self.had(list, 2)) }
    }

    /// Changes the table of `list`, if that is not done.
    unsafe fn wrap(&self, list: *mut c_void) -> Result<()> {
        let table = unsafe { list.cast::<usize>().read() };
        for l in &self.0 {
            match l[0].load(Acquire) {
                t if t == table => return Ok(()),
                0 => {
                    // (What it has comes first: it is called from the moment it is changed.)
                    let at = |slot: usize| unsafe { (table as *const usize).add(slot).read() };
                    l[1].store(at(15), Release);
                    l[2].store(at(28), Release);
                    l[0].store(table, Release);
                    unsafe {
                        wrap(list, 15, copy_buffer as *const () as usize, &l[1])?;
                        return wrap(list, 28, set_heaps as *const () as usize, &l[2]);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

unsafe extern "system" fn copy_buffer(list: *mut c_void, into: *mut c_void, at: u64, from: *mut c_void, offset: u64, len: u64) {
    if !STOPPED.load(Relaxed) {
        let _ = std::panic::catch_unwind(|| unsafe { pieces::copying(into, at, from, offset, len) });
    }
    unsafe { LISTS.copy(list)(list, into, at, from, offset, len) }
}

unsafe extern "system" fn set_heaps(list: *mut c_void, count: u32, heaps: *const *mut c_void) {
    if !heaps.is_null() {
        let _ = std::panic::catch_unwind(|| unsafe { slots::draws_with(std::slice::from_raw_parts(heaps, count as usize)) });
    }
    unsafe { LISTS.heaps(list)(list, count, heaps) }
}

/// Puts `new` at `slot` of a COM object's table, and what was there in `old`
/// before anyone can call `new`.
unsafe fn wrap(object: *mut c_void, slot: usize, new: usize, old: &AtomicUsize) -> Result<()> {
    unsafe {
        let at = (*object.cast::<*mut usize>()).add(slot);
        let mut was = PAGE_PROTECTION_FLAGS(0);
        VirtualProtect(at.cast(), size_of::<usize>(), PAGE_READWRITE, &mut was)?;
        old.store(at.read(), Release);
        std::ptr::write_volatile(at, new);
        VirtualProtect(at.cast(), size_of::<usize>(), was, &mut was)
    }
}

const SHADER: &str = "
Texture2D<float4> t : register(t0);
RWTexture2D<float> o : register(u0);
cbuffer c : register(b0) { uint level; uint srgb; uint row; };
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    float sum = 0;
    for (uint i = 0; i < 16; i++) {
        float3 v = t.Load(int3(id.x * 4 + i % 4, id.y * 4 + i / 4, level)).rgb;
        if (srgb != 0) {
            float3 low = v * 12.92;
            float3 high = 1.055 * pow(max(v, 0.0031308), 1.0 / 2.4) - 0.055;
            v = v <= 0.0031308 ? low : high;
        }
        sum += v.x + v.y + v.z;
    }
    o[uint2(id.x, id.y + row * 32)] = sum * 255.0 / 48.0;
}";

fn worker() -> Result<()> {
    // The game's program sets D3D12 up first. The device made here is for the
    // tables all devices share, no more: the game may draw with another card
    // than the one Windows names first (`takes_device`).
    let began = Instant::now();
    while unsafe { GetModuleHandleW(w!("D3D12Core.dll")) }.is_err() {
        if began.elapsed() > Duration::from_secs(600) {
            tracing::info!("D3D12 was never started: nothing to do");
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_secs(2));
    let factory: IDXGIFactory6 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))? };
    let mut device: Option<ID3D12Device> = None;
    for i in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(i, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE) }) else { break };
        let about = unsafe { adapter.GetDesc1()? };
        if unsafe { D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device) }.is_ok() && device.is_some() {
            let end = about.Description.iter().position(|&c| c == 0).unwrap_or(about.Description.len());
            tracing::info!("graphics card: {}", String::from_utf16_lossy(&about.Description[..end]));
            break;
        }
    }
    let Some(device) = device else {
        tracing::info!("no D3D12 device: nothing to do");
        return Ok(());
    };
    // A queue of ours, for the table all queues share.
    let queue: ID3D12CommandQueue =
        unsafe { device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })? };
    STEP.store(unsafe { device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) } as usize, Release);
    unsafe {
        for kind in [D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_LIST_TYPE_COPY, D3D12_COMMAND_LIST_TYPE_COMPUTE] {
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(kind)?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, kind, &allocator, None)?;
            LISTS.wrap(list.as_raw())?;
            list.Close()?;
            LISTS.wrap(list.as_raw())?;
        }
        wrap(device.as_raw(), 17, create_cbv as *const () as usize, &CREATE_CBV)?;
        wrap(device.as_raw(), 19, create_uav as *const () as usize, &CREATE_UAV)?;
        wrap(device.as_raw(), 23, copy_ranges as *const () as usize, &COPY_RANGES)?;
        wrap(device.as_raw(), 24, copy_range as *const () as usize, &COPY_RANGE)?;
        wrap(device.as_raw(), 18, create_srv as *const () as usize, &CREATE_SRV)?;
        wrap(queue.as_raw(), 10, execute as *const () as usize, &EXECUTE)?;
    }
    drop(queue);
    tracing::info!("in place, waiting for the game to draw");
    let queue = loop {
        std::thread::sleep(Duration::from_secs(3));
        let s = state();
        if let Some((&q, &n)) = s.queues.iter().max_by_key(|q| q.1).filter(|q| *q.1 >= 30) {
            tracing::info!("the game's queue is known ({n} lists; {} queue(s) seen)", s.queues.len());
            break q;
        }
    };
    QUEUE.store(queue, Release);
    let raw = queue as *mut c_void;
    // SAFETY: it draws the game, and lives as long.
    let queue = unsafe { ID3D12CommandQueue::from_raw_borrowed(&raw) }.expect("a queue").clone();
    let device = crate::host::host().ok_or(E_FAIL)?.device.clone();
    let mut looker = Looker::new(&device)?;
    let mut painter = paint::Painter::new(&device)?;
    {
        let (device, queue) = (device.clone(), queue.clone());
        let paints = move || -> Result<()> {
            while !STOPPED.load(Acquire) {
                unsafe { device.GetDeviceRemovedReason()? };
                painter.paint(&queue)?;
            }
            Ok(())
        };
        let named = std::thread::Builder::new().name("car screen painter".into());
        named.spawn(|| ends("the painter", paints)).map_err(|_| E_FAIL)?;
    }
    let mut told = Instant::now();
    let (mut looked, mut nearest) = (0u64, f32::MAX);
    while !STOPPED.load(Acquire) {
        let tick = Instant::now();
        unsafe { device.GetDeviceRemovedReason()? };
        for (id, screen, off) in looker.look(&device, &queue)? {
            looked += 1;
            match screen {
                Some(screen) => learn(id, screen, off)?,
                None => nearest = nearest.min(off),
            }
        }
        pieces::beside()?;
        if told.elapsed() > Duration::from_secs(60) {
            told = Instant::now();
            let known = state().seen.len();
            let (places, ours) = views::counts();
            tracing::info!("dash screen: {} views, {known} textures known at {places} places, {looked} looks, nearest other {nearest:.1}, {} are cars', {ours} places show ours, {} pictures sent; {} buffers copied, {} of them changed",
                VIEWS.load(Relaxed), FOUND.load(Relaxed), paint::SENT.load(Relaxed), pieces::COPIES.load(Relaxed), pieces::CHANGED.load(Relaxed));
        }
        std::thread::sleep(Duration::from_millis(100).saturating_sub(tick.elapsed()));
    }
    Ok(())
}

/// Looks closely at a texture that is like a listed car's, and if it is one has
/// the pictures' modules know it.
fn learn(id: u64, screen: usize, off: f32) -> Result<()> {
    let Some(format) = state().seen.get(&id).map(|t| t.format) else { return Ok(()) };
    // (It may have ended just now.)
    let Ok((desc, _, all)) = slots::levels(id, None) else { return Ok(()) };
    let (side, levels) = (desc.Width as u32, all.len() as u32);
    let bytes = all.concat();
    let layout = larp_formats::texture::Layout::levels(side, levels);
    let known: Vec<u32> = (0..levels).filter(|&m| dashscreen::screen_of(&layout, m, 0, 0, &bytes) == Some(screen)).collect();
    if known.first() != Some(&0) {
        tracing::info!(car = outside::name_of(screen), "dash screen: a texture {side} texels wide is {off:.2} off by a first look, but not the car's by a closer one (levels that are: {known:?})");
        return Ok(());
    }
    known.iter().for_each(|&m| dashscreen::keep(screen, &layout, &bytes, m, 0));
    let hosted = Hosted::titles(desc, id, rests());
    {
        let mut s = state();
        let Some(t) = s.seen.get_mut(&id) else { return Ok(()) };
        (t.screen, t.hosted) = (Some(screen), Some(hosted.clone()));
    }
    FOUND.fetch_add(1, AcqRel);
    making(screen, || dashscreen::learn(&hosted, screen));
    views::is_known(screen);
    tracing::info!(car = outside::name_of(screen), "dash screen: found the car's texture: {side} texels wide, {levels} levels, {off:.2} from what is expected (format {})", format.0);
    Ok(())
}

/// Runs a thread's work, and stops all of this if it fails: the game goes on
/// without the picture.
fn ends(who: &str, work: impl FnOnce() -> Result<()>) {
    let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
    STOPPED.store(true, Release);
    match end {
        Ok(Ok(())) => tracing::info!("dash screen: {who} ended"),
        Ok(Err(e)) => tracing::warn!("dash screen: {who} stopped: {e}"),
        Err(_) => tracing::warn!("dash screen: {who} stopped: a fault of ours"),
    }
}

/// Starts the search for the car's texture on a thread of its own.
pub fn start() -> std::io::Result<()> {
    let thread = std::thread::Builder::new().name("car screen textures".into());
    thread.spawn(|| {
        unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); }
        ends("the search", worker);
    })?;
    Ok(())
}

static NUMBER: Mutex<u64> = Mutex::new(0);

/// The number of our last submission.
fn last() -> u64 {
    *NUMBER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Submits `list` on the game's queue; the number our fence has when it ran.
unsafe fn submit(queue: &ID3D12CommandQueue, list: &ID3D12GraphicsCommandList) -> Result<u64> {
    let own: Execute = unsafe { std::mem::transmute(EXECUTE.load(Acquire)) };
    // (Held until it is signalled: the fence only counts up.)
    let mut last = NUMBER.lock().unwrap_or_else(|e| e.into_inner());
    *last += 1;
    let number = *last;
    unsafe {
        own(queue.as_raw(), 1, &list.as_raw());
        queue.Signal(FENCE.get().expect("a fence"), number)?;
    }
    Ok(number)
}

pub(crate) fn buffer(device: &ID3D12Device, kind: D3D12_HEAP_TYPE, bytes: u64) -> Result<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
    let state = if kind == D3D12_HEAP_TYPE_UPLOAD { D3D12_RESOURCE_STATE_GENERIC_READ } else { D3D12_RESOURCE_STATE_COPY_DEST };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut made = None;
    unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made)? };
    made.ok_or_else(|| E_FAIL.into())
}

fn level_of(texture: &ID3D12Resource, level: u32) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: borrowed: the place never lets it go.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: level },
    }
}

fn placed(buffer: &ID3D12Resource, at: D3D12_PLACED_SUBRESOURCE_FOOTPRINT) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as above.
        pResource: unsafe { std::mem::transmute_copy(buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: at },
    }
}

fn moved(texture: &ID3D12Resource, from: D3D12_RESOURCE_STATES, to: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: borrowed: the barrier never lets it go.
                pResource: unsafe { std::mem::transmute_copy(texture) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: from,
                StateAfter: to,
            }),
        },
    }
}

/// Looks at textures: 32x32 means of each, on the card.
struct Looker {
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    heap: ID3D12DescriptorHeap,
    step: u32,
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    means: ID3D12Resource,
    back: ID3D12Resource,
}

impl Looker {
    fn new(device: &ID3D12Device) -> Result<Self> {
        unsafe {
            let (mut code, mut errors) = (None, None);
            let made = D3DCompile(
                SHADER.as_ptr().cast(), SHADER.len(), PCSTR::null(), None, None, s!("main"), s!("cs_5_0"), 0, 0, &mut code, Some(&mut errors),
            );
            if let (Err(_), Some(e)) = (&made, &errors) {
                let text = std::slice::from_raw_parts(e.GetBufferPointer().cast::<u8>(), e.GetBufferSize());
                tracing::info!("shader: {}", String::from_utf8_lossy(text));
            }
            made?;
            let code = code.ok_or(E_FAIL)?;
            let range = |kind, n| D3D12_DESCRIPTOR_RANGE { RangeType: kind, NumDescriptors: n, OffsetInDescriptorsFromTableStart: 0, ..Default::default() };
            let (srv, uav) = (range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 1));
            let table = |r: &D3D12_DESCRIPTOR_RANGE| D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: r } },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            };
            let parameters = [table(&srv), table(&uav), D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 3 } },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            }];
            let desc = D3D12_ROOT_SIGNATURE_DESC { NumParameters: 3, pParameters: parameters.as_ptr(), ..Default::default() };
            let mut blob = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or(E_FAIL)?;
            let root: ID3D12RootSignature =
                device.CreateRootSignature(0, std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()))?;
            let pipeline: ID3D12PipelineState = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.GetBufferPointer(), BytecodeLength: code.GetBufferSize() },
                ..Default::default()
            })?;
            let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: BATCH as u32 + 1,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            let mut means: Option<ID3D12Resource> = None;
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: 32,
                    Height: 32 * BATCH as u32,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: DXGI_FORMAT_R32_FLOAT,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    ..Default::default()
                },
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                None,
                &mut means,
            )?;
            let means = means.ok_or(E_FAIL)?;
            let mut at = heap.GetCPUDescriptorHandleForHeapStart();
            at.ptr += BATCH * step as usize;
            device.CreateUnorderedAccessView(&means, None, None, at);
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
            list.Close()?;
            let back = buffer(device, D3D12_HEAP_TYPE_READBACK, 256 * 32 * BATCH as u64)?;
            Ok(Self { allocator, list, heap, step, root, pipeline, means, back })
        }
    }

    /// Looks at the textures due: each one's number, the screen it may be
    /// of, and how far it is off.
    fn look(&mut self, device: &ID3D12Device, queue: &ID3D12CommandQueue) -> Result<Vec<(u64, Option<usize>, f32)>> {
        let mut s = state();
        let mut due: Vec<u64> = s
            .seen
            .iter()
            .filter(|(_, t)| t.screen.is_none() && LOOKS.get(t.looks).is_some_and(|&ms| t.first.elapsed() >= Duration::from_millis(ms)))
            .map(|(&id, _)| id)
            .collect();
        if due.is_empty() {
            return Ok(Vec::new());
        }
        // Those never looked at come first, the newest of them before all: the
        // game shows thousands at once, and the car is among the last.
        due.sort_unstable_by_key(|id| (s.seen[id].looks, std::cmp::Reverse(*id)));
        due.truncate(BATCH);
        let number = unsafe {
            self.allocator.Reset()?;
            let l = &self.list;
            l.Reset(&self.allocator, &self.pipeline)?;
            l.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            l.SetComputeRootSignature(&self.root);
            let (cpu, gpu) = (self.heap.GetCPUDescriptorHandleForHeapStart(), self.heap.GetGPUDescriptorHandleForHeapStart());
            let place = |i: usize| D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu.ptr + (i * self.step as usize) as u64 };
            l.SetComputeRootDescriptorTable(1, place(BATCH));
            let own: CreateSrv = std::mem::transmute(CREATE_SRV.load(Acquire));
            for (i, id) in due.iter().enumerate() {
                let t = s.seen.get_mut(id).expect("just listed");
                t.looks += 1;
                let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: t.format,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: t.levels, ..Default::default() } },
                };
                own(device.as_raw(), t.texture as _, &desc, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + i * self.step as usize });
                l.SetComputeRootDescriptorTable(0, place(i));
                let level = (t.side / 128).ilog2();
                let values = [level, u32::from(t.format == DXGI_FORMAT_BC1_UNORM_SRGB), i as u32];
                l.SetComputeRoot32BitConstants(2, 3, values.as_ptr().cast(), 0);
                l.Dispatch(4, 4, 1);
            }
            l.ResourceBarrier(&[moved(&self.means, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&self.means),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&self.back),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R32_FLOAT, Width: 32, Height: 32 * BATCH as u32, Depth: 1, RowPitch: 256 },
                    },
                },
            };
            l.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            l.ResourceBarrier(&[moved(&self.means, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
            l.Close()?;
            submit(queue, l)?
        };
        for id in &due {
            s.seen.get_mut(id).expect("just listed").used = number;
        }
        drop(s);
        let fence = FENCE.get().expect("a fence");
        while unsafe { fence.GetCompletedValue() } < number {
            unsafe { device.GetDeviceRemovedReason()? };
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut data = std::ptr::null_mut();
        unsafe { self.back.Map(0, None, Some(&mut data))? };
        let all = unsafe { std::slice::from_raw_parts(data.cast::<f32>().cast_const(), 64 * 32 * BATCH) };
        let found = due.iter().enumerate().map(|(i, &id)| {
            let rows = &all[i * 64 * 32..];
            let (screen, off) = outside::known(|y, x| rows[y * 64 + x]);
            (id, screen, off)
        }).collect();
        unsafe { self.back.Unmap(0, None) };
        Ok(found)
    }
}

/// The state LMB leaves its streamed textures in between its submissions
/// (its `untile_sw4kb::parse_mode`: "common" only when it untiles beside).
fn rests() -> D3D12_RESOURCE_STATES {
    let var = |name| std::env::var(name).unwrap_or_default().trim().to_ascii_lowercase();
    let beside = match var("LARP_GPU_UNTILE_SW4KB").as_str() {
        "2" | "bg" | "v2" => true,
        "1" => matches!(var("LARP_GPU_UNTILE_BG").as_str(), "1" | "true" | "on" | "yes"),
        _ => false,
    };
    if beside { D3D12_RESOURCE_STATE_COMMON } else { SHADER_READ }
}

