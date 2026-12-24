//! Which descriptors show which of the game's textures, so that those of a
//! car's texture can show ours in its place, also those made before the car
//! was known.
//!
//! Every place a candidate's view was written to is kept, and every other
//! write there takes it out again, copies among descriptors too. Nearly all
//! writes are elsewhere: one look at a bit tells that ([`might`]).
//!
//! A view that lists on the card may still read must not change under them:
//! [`settle`] waits for those first, once for each time a car's texture comes.

use super::*;

struct View {
    /// The texture's number.
    id: u64,
    desc: D3D12_SHADER_RESOURCE_VIEW_DESC,
    /// The texture of ours that is there in its place; 0: none.
    ours: usize,
}
// SAFETY: plain numbers.
unsafe impl Send for View {}

static VIEWS: Mutex<Option<HashMap<usize, View>>> = Mutex::new(None);
const BITS: u32 = 20;
static MAY: [AtomicU64; 1 << (BITS - 6)] = [const { AtomicU64::new(0) }; 1 << (BITS - 6)];
/// Screens with a texture of ours that can be shown.
static READY: AtomicU32 = AtomicU32::new(0);
/// Views wait for [`settle`].
static DUE: AtomicBool = AtomicBool::new(false);

fn bit(at: usize) -> (usize, u64) {
    let n = ((at as u64 >> 4).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (64 - BITS)) as usize;
    (n / 64, 1 << (n % 64))
}

fn might(at: usize) -> bool {
    let (word, bit) = bit(at);
    MAY[word].load(Relaxed) & bit != 0
}

fn views() -> MutexGuard<'static, Option<HashMap<usize, View>>> {
    VIEWS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Writes a view of the texture `id` (and `screen`'s, if it is known to be one)
/// by `own`, or one of ours.
pub fn write(at: usize, id: u64, screen: Option<usize>, desc: &D3D12_SHADER_RESOURCE_VIEW_DESC, own: impl FnOnce(Option<(ID3D12Resource, D3D12_SHADER_RESOURCE_VIEW_DESC)>)) {
    let (word, bit) = bit(at);
    let mut views = views();
    let lit = screen.filter(|&s| ready(s)).and_then(|s| crate::dashscreen::glow::of(s, desc));
    let ours = lit.as_ref().map_or(0, |l| l.0.as_raw() as usize);
    own(lit);
    MAY[word].fetch_or(bit, Relaxed);
    views.get_or_insert_default().insert(at, View { id, desc: *desc, ours });
}

/// Something else is written there by `own`.
pub fn other(at: usize, own: impl FnOnce()) {
    if !might(at) {
        return own();
    }
    let mut views = views();
    own();
    views.get_or_insert_default().remove(&at);
}

/// Descriptors are copied by `own`: what is at each place of `from` is then at
/// the same one of `to`, both by a first place and a count. `step`: from one
/// descriptor to the next.
pub fn copied(to: &[(usize, u32)], from: &[(usize, u32)], step: usize, own: impl FnOnce()) {
    let places = |ranges: &[(usize, u32)]| ranges.iter().flat_map(|r| (0..r.1 as usize).map(|i| r.0 + i * step)).collect::<Vec<_>>();
    let any = |ranges: &[(usize, u32)]| ranges.iter().any(|r| (0..r.1 as usize).any(|i| might(r.0 + i * step)));
    if !any(from) && !any(to) {
        return own();
    }
    let mut views = views();
    own();
    let views = views.get_or_insert_default();
    for (to, from) in places(to).into_iter().zip(places(from)) {
        match views.get(&from).map(|v| View { ..*v }) {
            Some(v) => {
                let (word, bit) = bit(to);
                MAY[word].fetch_or(bit, Relaxed);
                views.insert(to, v);
            }
            None => {
                views.remove(&to);
            }
        }
    }
}

/// A texture ended.
pub fn ended(id: u64) {
    if let Some(views) = views().as_mut() {
        views.retain(|_, v| v.id != id);
    }
}

pub fn ready(screen: usize) -> bool {
    READY.load(Acquire) & 1 << screen != 0
}

/// `screen` has a texture of ours that is filled, or another one now.
pub fn is_ready(screen: usize) {
    crate::dashscreen::glow::sent(screen);
    READY.fetch_or(1 << screen, AcqRel);
    DUE.store(true, Release);
}

/// A texture is known to be a screen's now.
pub fn is_known(screen: usize) {
    if ready(screen) {
        DUE.store(true, Release);
    }
}

/// Queues there are, held, each with a fence of its own to wait with.
static QUEUES: Mutex<Vec<(ID3D12CommandQueue, ID3D12Fence, u64)>> = Mutex::new(Vec::new());
static KNOWN: [AtomicUsize; 16] = [const { AtomicUsize::new(0) }; 16];

/// `queue` is given lists.
pub fn used(queue: *mut c_void) {
    if KNOWN.iter().any(|k| k.load(Relaxed) == queue as usize) {
        return;
    }
    let mut queues = QUEUES.lock().unwrap_or_else(|e| e.into_inner());
    let (Some(place), Some(host)) = (KNOWN.get(queues.len()), crate::host::host()) else { return };
    // SAFETY: a queue in use.
    let Some(held) = (unsafe { ID3D12CommandQueue::from_raw_borrowed(&queue) }) else { return };
    if place.load(Relaxed) == 0
        && !queues.iter().any(|q| q.0.as_raw() == queue)
        && let Ok(fence) = unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }
    {
        queues.push((held.clone(), fence, 0));
        place.store(queue as usize, Relaxed);
    }
}

/// Before the game's next lists, on the thread that sends them: has the views
/// of known textures show ours.
pub fn settle(now: *mut c_void) {
    if !DUE.load(Relaxed) || !DUE.swap(false, AcqRel) {
        return;
    }
    let Some(host) = crate::host::host() else { return };
    let known: HashMap<u64, usize> =
        state().seen.iter().filter_map(|(&id, t)| Some((id, t.screen?))).filter(|t| ready(t.1)).collect();
    let newest: HashMap<usize, usize> = known.values().map(|&s| (s, crate::dashscreen::glow::now(s))).collect();
    let due = |v: &View| known.get(&v.id).is_some_and(|s| newest[s] != v.ours) && v.desc.Format == DXGI_FORMAT_BC1_UNORM_SRGB;
    if !views().as_ref().is_some_and(|v| v.values().any(due)) {
        crate::dashscreen::glow::switched();
        return;
    }
    static MISSED: AtomicU32 = AtomicU32::new(0);
    let began = Instant::now();
    // (After a few in vain only for the queue that is sent to: the others may
    // wait for something that comes after this.)
    if !idle(now, MISSED.load(Relaxed) >= 3) {
        MISSED.fetch_add(1, Relaxed);
        DUE.store(true, Release);
        return;
    }
    MISSED.store(0, Relaxed);
    let own: CreateSrv = unsafe { std::mem::transmute(CREATE_SRV.load(Acquire)) };
    let mut changed = 0;
    for (&at, v) in views().as_mut().into_iter().flatten().filter(|(_, v)| due(v)) {
        if let Some((texture, desc)) = crate::dashscreen::glow::of(known[&v.id], &v.desc) {
            // SAFETY: a live texture, and a place a view of the game's is at.
            unsafe { own(host.device.as_raw(), texture.as_raw(), &desc, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: at }) };
            v.ours = texture.as_raw() as usize;
            changed += 1;
        }
    }
    crate::dashscreen::glow::switched();
    tracing::info!("dash screen: {changed} views show the brighter texture now, after {:.1} ms", began.elapsed().as_secs_f32() * 1000.0);
}

/// Waits until the card has done all it was given; whether it did in time.
fn idle(now: *mut c_void, alone: bool) -> bool {
    let mut queues = QUEUES.lock().unwrap_or_else(|e| e.into_inner());
    let mut waits = Vec::new();
    for (queue, fence, last) in queues.iter_mut().filter(|q| !alone || q.0.as_raw() == now) {
        *last += 1;
        // SAFETY: a queue and a fence held.
        if unsafe { queue.Signal(&*fence, *last) }.is_ok() {
            waits.push((fence.clone(), *last));
        }
    }
    drop(queues);
    let until = Instant::now() + Duration::from_millis(250);
    waits.iter().all(|(fence, last)| {
        while unsafe { fence.GetCompletedValue() } < *last {
            if Instant::now() > until {
                return false;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        true
    })
}

pub fn counts() -> (usize, usize) {
    views().as_ref().map_or((0, 0), |v| (v.len(), v.values().filter(|v| v.ours != 0).count()))
}
