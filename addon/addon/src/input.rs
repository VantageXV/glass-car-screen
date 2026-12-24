//! The keyboard, the mouse and the controllers for the car's screen, from
//! outside of the program that runs the game (LarpMoreBetter, or one of the
//! many it has its reading of controllers in common with): it reads them
//! through functions of Windows and SDL that go through ours first
//! ([`imports`]), and its window's messages come here first ([`window`]).
//!
//! What is read is remembered here ([`seen`]). A thread has the screen's own
//! module (`carpad`) go over it every [`TICK`], and from then on what that
//! took is missing from what LarpMoreBetter reads. As long as the player is in
//! no car with a screen, all goes through as it is.

mod pads;
mod window;

use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use larp_hle::hands;
use larp_hle::modules::gameinput::{self, PADS, PadState};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::UI::Input::{RAWINPUT, RID_INPUT, RIM_TYPEMOUSE};

use crate::imports::Hook;

/// As often as LarpMoreBetter reads the controllers for the game.
const TICK: Duration = Duration::from_millis(8);
/// The same while the player is in no car with a screen.
const IDLE: Duration = Duration::from_millis(50);
/// A controller nobody has read for so long is gone.
const GONE: Duration = Duration::from_millis(500);

/// A controller as LarpMoreBetter reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    /// SDL's, by its handle.
    Sdl(usize),
    XInput(u32),
    /// A PlayStation controller read by its reports, by its handle.
    Reports(usize),
}

#[derive(Clone, Copy)]
struct Seat {
    who: Who,
    raw: PadState,
    at: Instant,
    /// What was left of it for the game; none while all of it is.
    left: Option<PadState>,
    /// Another mod makes it up from the keyboard and the mouse (VISE's
    /// `vise-mnk`): the screen has those from Windows already.
    made: bool,
}

impl Seat {
    /// What the game gets of `raw`: its buttons as they were gone over last,
    /// the rest as it is now.
    fn given(&self) -> PadState {
        let Some(left) = self.left else { return self.raw };
        if self.made {
            return left;
        }
        let mut given = PadState { buttons: left.buttons, ..self.raw };
        if (left.right_x, left.right_y) == (0.0, 0.0) {
            (given.right_x, given.right_y) = (0.0, 0.0);
        }
        given
    }
}

static SEATS: Mutex<[Option<Seat>; PADS]> = Mutex::new([None; PADS]);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A controller was read, a real one or one that is `made` up: what the game is
/// to get instead.
fn seen(who: Who, raw: PadState, made: bool) -> PadState {
    let now = Instant::now();
    let mut seats = lock(&SEATS);
    if let Some(seat) = seats.iter_mut().flatten().find(|s| s.who == who) {
        (seat.raw, seat.at, seat.made) = (raw, now, made);
        return seat.given();
    }
    if let Some(free) = seats.iter_mut().find(|s| s.is_none()) {
        tracing::info!(?who, made, "a controller");
        *free = Some(Seat { who, raw, at: now, left: None, made });
    }
    raw
}

/// What the game got of a controller the last time it was read.
fn given(who: Who) -> Option<PadState> {
    lock(&SEATS).iter().flatten().find(|s| s.who == who).map(Seat::given)
}

/// Whether the screen has the keys that a controller is made up from.
fn withheld(who: Who) -> bool {
    lock(&SEATS).iter().flatten().any(|s| s.who == who && s.made && s.left.is_some())
}

fn gone(who: Who) {
    lock(&SEATS).iter_mut().filter(|s| s.is_some_and(|s| s.who == who)).for_each(|s| *s = None);
}

/// Whether the keys are read from [`KEPT`]: the screen is used.
static USED: AtomicBool = AtomicBool::new(false);
/// The keys that are down, without the screen's.
static KEPT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// The keys that are down and not the game's.
static TAKEN: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn has(set: &[AtomicU64; 4], key: usize) -> bool {
    set[key / 64].load(Ordering::Relaxed) >> (key % 64) & 1 != 0
}

fn put(set: &[AtomicU64; 4], keys: impl Iterator<Item = u8>) {
    let mut all = [0u64; 4];
    keys.for_each(|k| all[usize::from(k) / 64] |= 1 << (k % 64));
    set.iter().zip(all).for_each(|(to, v)| to.store(v, Ordering::Relaxed));
}

/// The keys LarpMoreBetter reads for the game.
const KEYS: std::ops::RangeInclusive<u8> = 0x08..=0xfe;

/// Goes over what was read: whether the screen may want something of it.
fn go_over(down: &mut Vec<u8>) -> bool {
    let (listed, used) = hands::state();
    down.clear();
    if (listed || used) && window::focused() {
        // (Left and right of Shift, Ctrl and Alt go by their own.)
        down.extend(KEYS.filter(|k| !(0x10..=0x12).contains(k) && window::is_down((*k).into())));
    }
    if window::focused() && hands::playing() {
        hands::looked(|k| window::is_down(k as i32));
    }
    let now = Instant::now();
    let mut pads = [None; PADS];
    {
        let mut seats = lock(&SEATS);
        for seat in seats.iter_mut() {
            let _ = seat.take_if(|s| now.saturating_duration_since(s.at) > GONE);
        }
        // LarpMoreBetter asks XInput about SDL's controllers now and then: they
        // are the same ones.
        let sdl = seats.iter().flatten().any(|s| matches!(s.who, Who::Sdl(_)));
        for (pad, seat) in pads.iter_mut().zip(seats.iter()) {
            *pad = seat.filter(|s| !s.made && !(sdl && matches!(s.who, Who::XInput(_)))).map(|s| s.raw);
        }
    }
    let (raw, mut keys) = (pads, down.clone());
    gameinput::poll(&mut pads, &mut keys, || window::focused() && hands::playing());
    let (_, used_now) = hands::state();
    let ours = listed || used || used_now;
    let mut any = false;
    // (With the screen in use, the car is still steered.)
    let steers = !taken(down, &keys).any(|k| b"WASD".contains(&k));
    for (seat, (raw, left)) in lock(&SEATS).iter_mut().zip(raw.iter().zip(pads)) {
        let Some(seat) = seat else { continue };
        if seat.made {
            let stick = if steers { (seat.raw.left_x, seat.raw.left_y) } else { (0.0, 0.0) };
            seat.left = used_now.then(|| PadState { left_x: stick.0, left_y: stick.1, ..Default::default() });
            continue;
        }
        let left = left.filter(|left| used_now || Some(*left) != *raw);
        any |= left.is_some();
        // (In such a car the buttons always come from here: those that may be
        // the screen's must not reach the game first.)
        seat.left = left.or(raw.filter(|_| ours));
    }
    put(&TAKEN, taken(down, &keys));
    put(&KEPT, keys.into_iter());
    USED.store(used_now, Ordering::Release);
    ours || any
}

/// The keys that are `down` and were not left to the game.
fn taken(down: &[u8], left: &[u8]) -> impl Iterator<Item = u8> {
    down.iter().copied().filter(|k| !left.contains(k))
}

/// All is the game's again.
fn let_go() {
    lock(&SEATS).iter_mut().flatten().for_each(|s| s.left = None);
    put(&TAKEN, std::iter::empty());
    USED.store(false, Ordering::Release);
}

fn start_going_over() -> std::io::Result<()> {
    std::thread::Builder::new().name("car screen: input".into()).spawn(|| {
        let (mut down, mut faults) = (Vec::new(), 0);
        while faults < 3 {
            let near = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                window::watch();
                go_over(&mut down)
            }));
            faults += u32::from(near.is_err());
            std::thread::sleep(if near.is_ok_and(|n| n) { TICK } else { IDLE });
        }
        let_go();
        tracing::warn!("a fault of ours: the screen is not controlled any more");
    })?;
    Ok(())
}

/// What ours do after the function they stand for must not change the error it
/// left.
fn keeping_the_error<T>(then: impl FnOnce() -> T) -> T {
    // SAFETY: this thread's own number.
    let error = unsafe { GetLastError() };
    let done = then();
    // SAFETY: as above.
    unsafe { SetLastError(error) };
    done
}

static KEY_STATE: Hook = Hook::new(0, c"user32.dll", c"GetAsyncKeyState");
static RAW_INPUT: Hook = Hook::new(1, c"user32.dll", c"GetRawInputData");
static FIND: Hook = Hook::new(2, c"kernel32.dll", c"GetProcAddress");

unsafe extern "system" fn key_state(key: i32) -> i16 {
    let (next, _inside) = KEY_STATE.next();
    let Some(k) = u8::try_from(key).ok().filter(|k| KEYS.contains(k) && !(0x10..=0x12).contains(k)).map(usize::from) else {
        // SAFETY: the function's own signature, here and below.
        return unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(i32) -> i16>(next)(key) };
    };
    if USED.load(Ordering::Acquire) {
        return if has(&KEPT, k) { i16::MIN } else { 0 };
    }
    // SAFETY: as above.
    let state = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(i32) -> i16>(next)(key) };
    if has(&TAKEN, k) { 0 } else { state }
}

type RawInputData = unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut u32, u32) -> u32;

unsafe extern "system" fn raw_input(which: *mut c_void, command: u32, data: *mut c_void, size: *mut u32, head: u32) -> u32 {
    let (next, _inside) = RAW_INPUT.next();
    // SAFETY: the function's own signature and what it was called with.
    let got = unsafe { std::mem::transmute::<usize, RawInputData>(next)(which, command, data, size, head) };
    if command == RID_INPUT && !data.is_null() && got != u32::MAX && got as usize >= size_of::<RAWINPUT>() {
        keeping_the_error(|| {
            // SAFETY: just filled, and long enough. (It need not be aligned.)
            let mut input = unsafe { data.cast::<RAWINPUT>().read_unaligned() };
            if input.header.dwType != RIM_TYPEMOUSE {
                return;
            }
            // SAFETY: it is a mouse's.
            let mouse = unsafe { &mut input.data.mouse };
            let relative = mouse.usFlags & 1 == 0 && (mouse.lLastX, mouse.lLastY) != (0, 0);
            if relative && window::raw_motion(mouse.lLastX, mouse.lLastY) {
                (mouse.lLastX, mouse.lLastY) = (0, 0);
                // SAFETY: as above.
                unsafe { data.cast::<RAWINPUT>().write_unaligned(input) };
            }
        });
    }
    got
}

unsafe extern "system" fn find(library: *mut c_void, name: *const u8) -> *mut c_void {
    let (next, _inside) = FIND.next();
    // SAFETY: the function's own signature and what it was called with.
    let found = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(*mut c_void, *const u8) -> *mut c_void>(next)(library, name) };
    if found.is_null() || name as usize <= 0xffff {
        return found;
    }
    // SAFETY: a name that ends, or it would not have been found.
    match unsafe { CStr::from_ptr(name.cast()) }.to_bytes() {
        b"SDL_GetGamepadButton" => keeping_the_error(|| pads::SDL_BUTTON.answer(found, pads::sdl_button as *const ())),
        b"SDL_GetGamepadAxis" => keeping_the_error(|| pads::SDL_AXIS.answer(found, pads::sdl_axis as *const ())),
        _ => found,
    }
}

/// Puts ours in place. What the program looked up before, when we came `late`,
/// is found by [`pads::already`].
pub fn install(base: usize, late: bool) {
    hands::title(base);
    // SAFETY: each has the signature of the function it stands for.
    let there = unsafe {
        [
            ("keys", KEY_STATE.install(key_state as *const ())),
            ("mouse", RAW_INPUT.install(raw_input as *const ())),
            ("SDL's controllers", FIND.install(find as *const ())),
            ("XInput's controllers", pads::XINPUT.install(pads::xinput as *const ())),
            ("PlayStation controllers", pads::install_reports()),
        ]
    };
    for (what, _) in there.iter().filter(|t| !t.1) {
        tracing::warn!("the program that runs the game does not read {what} as expected: they may not reach the screen");
    }
    if late {
        pads::already();
    }
    match start_going_over() {
        Ok(()) => tracing::info!("the screen can be controlled: F2, or LB + RB"),
        Err(e) => tracing::warn!("no thread to read the controls with: {e}"),
    }
}
