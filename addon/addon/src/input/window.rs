//! The game's window: its messages come here first, then go on to
//! LarpMoreBetter's own procedure (or another add-on's that was there before).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, EnumWindows, GWLP_WNDPROC, GetClassNameW, GetClientRect, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, SetWindowLongPtrW, WM_MOUSEMOVE, WM_NCDESTROY,
};

use larp_hle::hands;

/// The classes of windows that count as this process's and are not the game's:
/// our own for messages (`larp_gpu::overlay`), and a console.
const OTHERS: [&str; 3] = ["car screen messages", "ConsoleWindowClass", "PseudoConsoleWindow"];
/// The least the game's window is wide and high.
const LEAST: i32 = 200;

/// The window the player's keys go to.
static WINDOW: AtomicUsize = AtomicUsize::new(0);
/// Each window listened to, and the procedure that was its before. (More than
/// one only if the game's was not the first there was.)
static HEARD: [(AtomicUsize, AtomicIsize); 4] = [const { (AtomicUsize::new(0), AtomicIsize::new(0)) }; 4];

fn heard(window: usize) -> Option<&'static (AtomicUsize, AtomicIsize)> {
    HEARD.iter().find(|h| h.0.load(Ordering::Acquire) == window)
}

pub fn is_down(key: i32) -> bool {
    // SAFETY: a plain query.
    unsafe { GetAsyncKeyState(key) < 0 }
}

/// Whether the player's keys go to a window of the game's.
pub fn focused() -> bool {
    let mut owner = 0;
    // SAFETY: plain queries.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut owner);
        owner == GetCurrentProcessId()
    }
}

/// When the mouse last moved as a device, in ms, for [`moved`].
static RAW: AtomicU32 = AtomicU32::new(0);
/// Whether [`RAW`] is known at all.
static ANY_RAW: AtomicBool = AtomicBool::new(false);

fn ms() -> u32 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u32
}

/// The mouse moved this far: whether the screen took it.
pub fn raw_motion(dx: i32, dy: i32) -> bool {
    RAW.store(ms(), Ordering::Relaxed);
    ANY_RAW.store(true, Ordering::Relaxed);
    hands::motion(dx, dy)
}

/// The arrow moved in the window. LarpMoreBetter reads the mouse itself only
/// while it holds the arrow; without that its way over the window counts.
fn moved(place: LPARAM) {
    static LAST: Mutex<Option<(i32, i32)>> = Mutex::new(None);
    let at = (i32::from(place as i16), i32::from((place >> 16) as i16));
    let last = super::lock(&LAST).replace(at);
    let held = ANY_RAW.load(Ordering::Relaxed) && ms().wrapping_sub(RAW.load(Ordering::Relaxed)) < 250;
    if let Some(last) = last.filter(|l| *l != at && !held)
        && hands::state().1
    {
        hands::motion(at.0 - last.0, at.1 - last.1);
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let ours = std::panic::catch_unwind(|| {
        if message == WM_MOUSEMOVE {
            moved(l);
        }
        hands::message(message, w, l)
    });
    if ours.unwrap_or(false) {
        return 0;
    }
    let heard = heard(window as usize);
    let before = heard.map_or(0, |h| h.1.load(Ordering::Acquire));
    if message == WM_NCDESTROY {
        let _ = WINDOW.compare_exchange(window as usize, 0, Ordering::AcqRel, Ordering::Relaxed);
        if let Some(h) = heard {
            h.0.store(0, Ordering::Release);
        }
    }
    // SAFETY: the procedure Windows gave for this window, and its message.
    unsafe {
        if before == 0 {
            return DefWindowProcW(window, message, w, l);
        }
        CallWindowProcW(std::mem::transmute::<isize, windows_sys::Win32::UI::WindowsAndMessaging::WNDPROC>(before), window, message, w, l)
    }
}

fn class(window: HWND) -> String {
    let mut name = [0u16; 64];
    // SAFETY: a place long enough.
    let long = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&name[..long])
}

/// How large a window of this process is, if it can be the game's: 0 if not.
fn fits(window: HWND) -> i64 {
    let mut owner = 0;
    let mut size = RECT::default();
    // SAFETY: plain queries of a window Windows names.
    let there = unsafe {
        GetWindowThreadProcessId(window, &mut owner);
        owner == GetCurrentProcessId() && IsWindowVisible(window) != 0 && GetClientRect(window, &mut size) != 0
    };
    if !there || size.right < LEAST || size.bottom < LEAST || OTHERS.contains(&class(window).as_str()) {
        return 0;
    }
    i64::from(size.right) * i64::from(size.bottom)
}

unsafe extern "system" fn look(window: HWND, best: LPARAM) -> i32 {
    // SAFETY: the place `find` gave.
    let best = unsafe { &mut *(best as *mut (i64, usize)) };
    let long = fits(window);
    if long > best.0 {
        *best = (long, window as usize);
    }
    1
}

/// The game's window: the one the player's keys go to, else the largest there
/// is. (The game makes its own, of whatever class; only without one does
/// LarpMoreBetter.) 0 if there is none.
fn find() -> usize {
    // SAFETY: plain queries, and a place for what is found.
    unsafe {
        let front = GetForegroundWindow();
        if !front.is_null() && fits(front) > 0 {
            return front as usize;
        }
        let known = WINDOW.load(Ordering::Acquire);
        if known != 0 && IsWindow(known as HWND) != 0 {
            return known;
        }
        let mut best = (0i64, 0usize);
        EnumWindows(Some(look), &raw mut best as LPARAM);
        best.1
    }
}

/// Has the window's messages come here first, once.
fn listen(window: usize) -> bool {
    if heard(window).is_some() {
        return true;
    }
    let Some(free) = heard(0) else { return false };
    // SAFETY: a window of this process, and a procedure of ours that stays
    // (the library is never let go).
    unsafe {
        // (Known before a message can come here.)
        free.1.store(GetWindowLongPtrW(window as HWND, GWLP_WNDPROC), Ordering::Release);
        free.0.store(window, Ordering::Release);
        let before = SetWindowLongPtrW(window as HWND, GWLP_WNDPROC, procedure as *const () as isize);
        if before == 0 {
            static SAID: AtomicBool = AtomicBool::new(false);
            let why = std::io::Error::last_os_error();
            if !SAID.swap(true, Ordering::Relaxed) {
                tracing::warn!(class = class(window as HWND), "the game's window cannot be listened to: {why}");
            }
            free.0.store(0, Ordering::Release);
            return false;
        }
        free.1.store(before, Ordering::Release);
    }
    tracing::info!(class = class(window as HWND), "listening to the game's window");
    true
}

/// Finds the game's window once it is there, and keeps its shape known.
pub fn watch() {
    static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut next = super::lock(&NEXT);
        if next.is_some_and(|n| Instant::now() < n) {
            return;
        }
        *next = Some(Instant::now() + Duration::from_secs(1));
    }
    let window = find();
    if window == 0 {
        return;
    }
    if WINDOW.load(Ordering::Acquire) != window && listen(window) {
        WINDOW.store(window, Ordering::Release);
        larp_gpu::overlay::set_window(window);
    }
    // SAFETY: a plain query.
    unsafe {
        let mut size = RECT::default();
        if GetClientRect(window as HWND, &mut size) != 0 && size.right > 0 && size.bottom > 0 {
            larp_gpu::set_output_shape(size.right as f32 / size.bottom as f32);
        }
    }
}
