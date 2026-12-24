//! Buffers of the listed cars' models on their way to the card: changed as
//! LarpMoreBetter's own (`dashscreen::{larger, cover}`) ask for, by which a
//! screen is larger and its gauges can be ours. The game's memory and files
//! stay as they are.
//!
//! LarpMoreBetter copies each buffer from upload memory it has just filled
//! (`CopyBufferRegion`). One of the few lengths known and with the units known
//! at its start is a car's: it is changed in the upload memory, before the
//! copy runs. Buffers beside each other may go in one copy, but nothing can
//! follow one whose length is not a whole number of 256 bytes, as all of the
//! known are: so it is looked for at the copy's end.
//!
//! One is too long for that: it goes up in parts of who knows what lengths. Where it
//! is from another of its model is known, so it is read back from the card ([`beside`]).
//!
//! What was there is kept, for when it is to go up once more ([`again`]).

use super::*;
use crate::dashscreen::{cover, larger};

/// Lengths of the buffers known, and the first of their units.
const KNOWN: [(u64, u32); 11] = [
    (5780, 0xbf6e_8aee),
    (29_408, 0xbf6e_8aee),
    (5456, 0x3f4a_95df),
    (3152, 0xbf6f_7851),
    (397_904, 0xbf6f_7851),
    (1928, 0x3f0c_10e5),
    (7328, 0xbf65_19d1),
    (2612, 0x3ebd_d8d8),
    (6320, 0xbf67_9f80),
    (4448, 0x3ef8_e432),
    (2_147_768, 0xbf67_9f80),
];
/// Those of which only a piece is looked at and kept: their length, where the piece
/// begins, and its bytes.
const PIECES: [(u64, u64, u64); 1] = [(2_147_768, 128 + 18_183 * 8, 9488)];
/// Pieces of others, from where a known one lies: the length and the first of the units
/// of that, how far from its beginning the piece is (as in the model's file), and the
/// piece's bytes. Only taken if they are what is known.
const BESIDE: [(u64, u32, i64, u64); 1] = [(6320, 0xbf67_9f80, 0x5_e9a0 + 128 + 18_183 * 8 - 0xa0_2280, 9488)];
/// When it is looked for there, after the known one went up.
const TRIES: [u64; 6] = [300, 1500, 4000, 10_000, 30_000, 90_000];
const UNITS: u64 = 0x60;
/// What copies are laid out on.
const BLOCK: u64 = 256;

struct Record {
    number: u64,
    /// The buffer it lies in, by its own number, where in it, and its bytes as
    /// the game has them.
    buffer: u64,
    raw: usize,
    at: u64,
    bytes: Vec<u8>,
    /// Waits to go up, changed.
    due: Option<Vec<u8>>,
    /// The last of our submissions that writes or reads it.
    used: u64,
}

static RECORDS: Mutex<Vec<Record>> = Mutex::new(Vec::new());
/// How many are kept.
const MOST: usize = 256;
static ANY: AtomicUsize = AtomicUsize::new(0);
static DUE: AtomicBool = AtomicBool::new(false);
pub static COPIES: AtomicU64 = AtomicU64::new(0);
pub static CHANGED: AtomicU64 = AtomicU64::new(0);

/// Known ones that have a piece beside them: their number, its place in [`BESIDE`], since when, and tries.
static LOOKS: Mutex<Vec<(u64, usize, Instant, usize)>> = Mutex::new(Vec::new());

/// Looks for the pieces beside known ones that are due. For one thread, at times.
pub fn beside() -> Result<()> {
    let due = {
        let mut looks = LOOKS.lock().unwrap_or_else(|e| e.into_inner());
        looks.retain(|l| l.3 < TRIES.len());
        let Some(l) = looks.iter_mut().find(|l| l.2.elapsed() > Duration::from_millis(TRIES[l.3])) else { return Ok(()) };
        l.3 += 1;
        *l
    };
    let (number, which, _, tries) = due;
    let (.., off, count) = BESIDE[which];
    let end = || LOOKS.lock().unwrap_or_else(|e| e.into_inner()).retain(|l| l.0 != number);
    let Some(host) = crate::host::host() else { return Ok(()) };
    let raw_queue = QUEUE.load(Acquire) as *mut c_void;
    // SAFETY: the game's queue, which lives as long as it does.
    let queue = unsafe { ID3D12CommandQueue::from_raw_borrowed(&raw_queue) }.ok_or(E_FAIL)?;
    let back = buffer(&host.device, D3D12_HEAP_TYPE_READBACK, count)?;
    let (allocator, list): (ID3D12CommandAllocator, ID3D12GraphicsCommandList) = unsafe {
        let a = host.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
        let l = host.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &a, None)?;
        (a, l)
    };
    let (buffer, raw, at, sent) = {
        let mut all = records();
        let Some(i) = all.iter().position(|r| r.number == number) else {
            end();
            return Ok(());
        };
        let (of, raw) = (all[i].buffer, all[i].raw);
        let at = all[i].at.checked_add_signed(off);
        if let Some(at) = at && all.iter().any(|r| r.raw == raw && r.at == at) {
            end(); // it went up whole
            return Ok(());
        }
        let pointer = raw as *mut c_void;
        // SAFETY: not ended: its watch would have taken the record out, for which it waits for this lock.
        let into = unsafe { ID3D12Resource::from_raw_borrowed(&pointer) }.expect("a buffer");
        let Some(at) = at.filter(|at| at + count <= unsafe { into.GetDesc() }.Width) else {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::info!("dash screen: the needles' caps are not in the buffer of the dials"));
            end();
            return Ok(());
        };
        let sent = unsafe {
            let own = LISTS.copy(list.as_raw());
            own(list.as_raw(), back.as_raw(), 0, into.as_raw(), at, count);
            list.Close()?;
            submit(queue, &list)?
        };
        all[i].used = all[i].used.max(sent);
        (of, raw, at, sent)
    };
    if !done(sent, Instant::now() + Duration::from_secs(5)) {
        // (The card may still use them.)
        std::mem::forget((back, allocator, list));
        return Ok(());
    }
    let mut bytes = vec![0u8; count as usize];
    // SAFETY: it holds that many, and nothing writes it any more.
    unsafe {
        let mut data = std::ptr::null_mut();
        back.Map(0, None, Some(&mut data))?;
        std::ptr::copy_nonoverlapping(data.cast::<u8>(), bytes.as_mut_ptr(), bytes.len());
        back.Unmap(0, None);
    }
    if !cover::is_caps(&bytes) {
        if tries == TRIES.len() {
            let none = bytes.iter().all(|&b| b == 0);
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::info!(none, "dash screen: the needles' caps are not where they are in the model's file"));
        }
        return Ok(());
    }
    end();
    let id = {
        let mut s = state();
        s.next += 1;
        s.next
    };
    let address = {
        let mut all = records();
        // (Gone meanwhile, with its buffer.)
        if !all.iter().any(|r| r.number == number) {
            return Ok(());
        }
        if all.len() == MOST {
            all.remove(0);
        }
        all.push(Record { number: id, buffer, raw, at, bytes, due: None, used: sent });
        ANY.store(all.len(), Relaxed);
        let pointer = raw as *mut c_void;
        // SAFETY: as above.
        unsafe { ID3D12Resource::from_raw_borrowed(&pointer).expect("a buffer").GetGPUVirtualAddress() + at }
    };
    again(address, id, 0, 0);
    Ok(())
}

fn records() -> MutexGuard<'static, Vec<Record>> {
    RECORDS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Bytes are about to be copied from upload memory into a buffer.
pub unsafe fn copying(into: *mut c_void, at: u64, from: *mut c_void, offset: u64, len: u64) {
    COPIES.fetch_add(1, Relaxed);
    if ANY.load(Relaxed) != 0 {
        forget(|r| r.raw == into as usize && r.at < at + len && at < r.at + r.bytes.len() as u64);
    }
    for (long, first) in KNOWN {
        if len < long || !(len - long).is_multiple_of(BLOCK) {
            continue;
        }
        // SAFETY: what the caller's list copies from and to.
        let Some(source) = (unsafe { ID3D12Resource::from_raw_borrowed(&from) }) else { return };
        let mut heap = D3D12_HEAP_PROPERTIES::default();
        // (Only memory a processor writes can be looked at.)
        if unsafe { source.GetHeapProperties(Some(&mut heap), None) }.is_err()
            || !(heap.Type == D3D12_HEAP_TYPE_UPLOAD || heap.Type == D3D12_HEAP_TYPE_CUSTOM && heap.CPUPageProperty == D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE)
        {
            return;
        }
        let mut data = std::ptr::null_mut::<c_void>();
        if unsafe { source.Map(0, None, Some(&mut data)) }.is_err() || data.is_null() {
            return;
        }
        let place = offset + len - long;
        // SAFETY: the source holds the copy's bytes, and is mapped.
        unsafe {
            let there = data.cast::<u8>().add(place as usize);
            if there.add(UNITS as usize).cast::<u32>().read_unaligned() == first {
                let (from, count) = PIECES.iter().find(|p| p.0 == long).map_or((0, long), |p| (p.1, p.2));
                let bytes = std::slice::from_raw_parts_mut(there.add(from as usize), count as usize);
                if let Some(target) = ID3D12Resource::from_raw_borrowed(&into) {
                    goes_up(target, at + len - long + from, bytes);
                }
            }
            source.Unmap(0, None);
        }
    }
}

fn goes_up(into: &ID3D12Resource, at: u64, there: &mut [u8]) {
    let Some(buffer) = watched(into) else { return };
    let was = there.to_vec();
    let number = {
        let mut s = state();
        s.next += 1;
        s.next
    };
    // (Known before it is asked for once more.)
    {
        let mut all = records();
        if all.len() == MOST {
            all.remove(0);
        }
        all.push(Record { number, buffer, raw: into.as_raw() as usize, at, bytes: was.clone(), due: None, used: 0 });
        ANY.store(all.len(), Relaxed);
    }
    let first = |b: &[u8]| b.get(UNITS as usize..UNITS as usize + 4).map(|u| u32::from_le_bytes([u[0], u[1], u[2], u[3]]));
    if let Some(i) = BESIDE.iter().position(|b| b.0 == was.len() as u64 && Some(b.1) == first(&was)) {
        let mut looks = LOOKS.lock().unwrap_or_else(|e| e.into_inner());
        if looks.len() == 32 {
            looks.remove(0);
        }
        looks.push((number, i, Instant::now(), 0));
    }
    let mut now = was.clone();
    changed((unsafe { into.GetGPUVirtualAddress() } + at, number), &mut now);
    if now != was {
        there.copy_from_slice(&now);
        CHANGED.fetch_add(1, Relaxed);
    }
}

fn changed((address, number): (u64, u64), bytes: &mut [u8]) {
    let piece = (address, number, 0, bytes.len());
    larger::going_up(piece, bytes);
    cover::going_up(piece, bytes);
}

/// The buffer `number` goes up once more, whole: false if it is gone.
pub(crate) fn again(address: u64, number: u64, _: usize, _: usize) -> bool {
    let Some(mut bytes) = records().iter().find(|r| r.number == number).map(|r| r.bytes.clone()) else { return false };
    // (With no lock held: it is asked for by those that decide on the change.)
    changed((address, number), &mut bytes);
    let mut all = records();
    let Some(r) = all.iter_mut().find(|r| r.number == number) else { return false };
    r.due = Some(bytes);
    DUE.store(true, Release);
    true
}

/// Whether some are to go up.
pub fn waits() -> bool {
    DUE.load(Relaxed)
}

/// Records the copies due by `copy` (the buffer, where in it, the bytes); then
/// `submit` sends them, and says by which number they are known to have ended.
/// None can be put to another use in between.
pub fn send(mut copy: impl FnMut(&ID3D12Resource, u64, &[u8]) -> Result<()>, submit: impl FnOnce() -> Result<u64>) -> Result<()> {
    DUE.store(false, Release);
    let mut all = records();
    let mut sent = Vec::new();
    for (i, r) in all.iter_mut().enumerate() {
        if let Some(bytes) = r.due.take() {
            let raw = r.raw as *mut c_void;
            // SAFETY: not ended: its watch would have taken the record out, for which it waits for this lock.
            copy(unsafe { ID3D12Resource::from_raw_borrowed(&raw) }.expect("a buffer"), r.at, &bytes)?;
            sent.push(i);
        }
    }
    let number = submit()?;
    sent.into_iter().for_each(|i| all[i].used = number);
    Ok(())
}

/// Those are gone, and nothing of ours still writes them on return.
fn forget(gone: impl Fn(&Record) -> bool) {
    let used = {
        let mut all = records();
        let used = all.iter().filter(|r| gone(r)).map(|r| r.used).max();
        if used.is_some() {
            all.retain(|r| !gone(r));
            ANY.store(all.len(), Relaxed);
        }
        used
    };
    if let Some(used) = used {
        done(used, Instant::now() + Duration::from_secs(1));
    }
}

/// A buffer ended.
pub fn ended(buffer: u64) {
    if ANY.load(Relaxed) != 0 {
        forget(|r| r.buffer == buffer);
    }
}
