//! The three ways LarpMoreBetter and its relatives read controllers, each through ours: SDL's
//! functions, XInput, and the reports PlayStation controllers send. Its own
//! readings are taken over from there, and written back without what the
//! screen took.

use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Devices::HumanInterfaceDevice::HIDD_ATTRIBUTES;
use windows_sys::Win32::Foundation::{HANDLE, HMODULE};
use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_DISK, GetFileType};
use windows_sys::Win32::System::IO::OVERLAPPED;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
use windows_sys::Win32::UI::Input::XboxController::{XINPUT_GAMEPAD, XINPUT_STATE};
use windows_sys::w;

use larp_hle::modules::gameinput::{
    A, B, DOWN, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER, RIGHT_STICK, UP, VIEW, X, Y,
};

use super::{Who, given, gone, keeping_the_error, lock, seen, withheld};
use crate::imports::Hook;

// ---- SDL

/// One of SDL's functions, which is looked up by name.
pub struct Sdl(AtomicUsize);

pub static SDL_BUTTON: Sdl = Sdl(AtomicUsize::new(0));
pub static SDL_AXIS: Sdl = Sdl(AtomicUsize::new(0));

type SdlButton = unsafe extern "C" fn(*mut c_void, i32) -> bool;
type SdlAxis = unsafe extern "C" fn(*mut c_void, i32) -> i16;

impl Sdl {
    /// Remembers what was found under its name: what to say instead.
    pub fn answer(&self, found: *mut c_void, ours: *const ()) -> *mut c_void {
        if TABLE.load(Ordering::Acquire) {
            return found;
        }
        if found.cast_const() != ours.cast() {
            self.0.store(found as usize, Ordering::Release);
        }
        ours.cast_mut().cast()
    }
}

/// Whether SDL itself leads to ours ([`take_over`]).
static TABLE: AtomicBool = AtomicBool::new(false);

/// SDL has been looked through before we were there: each of its functions is a
/// jump to where a table of its own says, and there ours goes. (That table is
/// how SDL lets another version of itself take over.)
unsafe fn take_over(library: HMODULE, name: &CStr, sdl: &Sdl, ours: *const ()) -> bool {
    // SAFETY: a library that is loaded, and a name that ends.
    let Some(function) = (unsafe { GetProcAddress(library, name.as_ptr().cast()) }) else { return false };
    let at = function as usize;
    // SAFETY: code of that library: a function is at least as long as a jump.
    let code = unsafe { (at as *const [u8; 7]).read() };
    let Some(slot) = slot(at, &code) else { return false };
    let mut was = 0;
    // SAFETY: the place the function itself reads, 8 bytes; it stays where it is.
    unsafe {
        let place = &*(slot as *const AtomicUsize);
        let real = place.load(Ordering::Acquire);
        if real == 0 || VirtualProtect(slot as *const c_void, 8, PAGE_READWRITE, &mut was) == 0 {
            return false;
        }
        // (Before ours can be called.)
        let _ = sdl.0.compare_exchange(0, real, Ordering::AcqRel, Ordering::Relaxed);
        if real != ours as usize {
            place.store(ours as usize, Ordering::Release);
        }
        VirtualProtect(slot as *const c_void, 8, was, &mut was);
    }
    true
}

/// Where the function at `at` jumps by: `jmp [rip+n]`, with or without a prefix.
fn slot(at: usize, code: &[u8; 7]) -> Option<usize> {
    let from = match code {
        [0xff, 0x25, ..] => 2,
        [0x48, 0xff, 0x25, ..] => 3,
        _ => return None,
    };
    let n = i32::from_le_bytes(code[from..from + 4].try_into().expect("4 bytes"));
    let slot = (at + from + 4).wrapping_add_signed(n as isize);
    slot.is_multiple_of(8).then_some(slot)
}

/// What the program that runs the game may have looked up or opened before us.
pub fn already() {
    LATE.store(true, Ordering::Release);
    // SAFETY: a plain question, by a name that ends.
    let library = unsafe { GetModuleHandleW(w!("SDL3.dll")) };
    if library.is_null() {
        return;
    }
    // SAFETY: each has the signature of the function it stands for.
    let there = unsafe {
        take_over(library, c"SDL_GetGamepadAxis", &SDL_AXIS, sdl_axis as *const ())
            && take_over(library, c"SDL_GetGamepadButton", &SDL_BUTTON, sdl_button as *const ())
    };
    TABLE.store(there, Ordering::Release);
    if there {
        tracing::info!("SDL was there before: its controllers are read from now on");
    } else {
        tracing::warn!("SDL was there before, and is not as expected: controllers may not reach the screen");
    }
}

/// Whether a controller of SDL's is one that a program makes up. (Asked now and
/// then: a handle may come to stand for another.)
fn sdl_made(pad: usize) -> bool {
    static KNOWN: Mutex<Vec<(usize, bool, Instant)>> = Mutex::new(Vec::new());
    let mut known = lock(&KNOWN);
    if let Some(k) = known.iter().find(|k| k.0 == pad && k.2.elapsed() < Duration::from_secs(2)) {
        return k.1;
    }
    // SAFETY: SDL's functions of these names and signatures, for a controller
    // that is open.
    let made = unsafe {
        let library = GetModuleHandleW(w!("SDL3.dll"));
        let find = |name: &CStr| (!library.is_null()).then(|| GetProcAddress(library, name.as_ptr().cast())).flatten();
        find(c"SDL_GetGamepadID").zip(find(c"SDL_IsJoystickVirtual")).is_some_and(|(id, made)| {
            let id = std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(usize) -> u32>(id)(pad);
            id != 0 && std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(u32) -> bool>(made)(id)
        })
    };
    known.retain(|k| k.0 != pad);
    known.push((pad, made, Instant::now()));
    made
}

/// SDL's number of each button.
const SDL_BUTTONS: [(i32, u32); 14] = [
    (0, A),
    (1, B),
    (2, X),
    (3, Y),
    (4, VIEW),
    (6, MENU),
    (7, LEFT_STICK),
    (8, RIGHT_STICK),
    (9, LEFT_SHOULDER),
    (10, RIGHT_SHOULDER),
    (11, UP),
    (12, DOWN),
    (13, LEFT),
    (14, RIGHT),
];

/// Asked for each button and axis of a controller in turn, the first button
/// first, which is when the whole controller is read here.
pub unsafe extern "C" fn sdl_button(pad: *mut c_void, button: i32) -> bool {
    // SAFETY: SDL's own function, remembered before ours was given out; it is
    // called for a controller the caller has open, on its thread.
    let next = |b| unsafe { std::mem::transmute::<usize, SdlButton>(SDL_BUTTON.0.load(Ordering::Acquire))(pad, b) };
    let is = next(button);
    let who = Who::Sdl(pad as usize);
    let state = if button == SDL_BUTTONS[0].0 {
        let axis = SDL_AXIS.0.load(Ordering::Acquire);
        if axis == 0 {
            return is;
        }
        // SAFETY: as above.
        let axis = |a| f32::from(unsafe { std::mem::transmute::<usize, SdlAxis>(axis)(pad, a) }) / 32767.0;
        let mut buttons = if is { SDL_BUTTONS[0].1 } else { 0 };
        buttons |= SDL_BUTTONS[1..].iter().filter(|b| next(b.0)).fold(0, |all, b| all | b.1);
        Some(seen(who, PadState {
            buttons,
            left_x: axis(0).max(-1.0),
            left_y: -axis(1).max(-1.0),
            right_x: axis(2).max(-1.0),
            right_y: -axis(3).max(-1.0),
            left_trigger: axis(4).max(0.0),
            right_trigger: axis(5).max(0.0),
        }, sdl_made(pad as usize)))
    } else {
        given(who)
    };
    match SDL_BUTTONS.iter().find(|b| b.0 == button).zip(state) {
        Some(((_, bit), state)) => state.buttons & bit != 0,
        None => is,
    }
}

pub unsafe extern "C" fn sdl_axis(pad: *mut c_void, axis: i32) -> i16 {
    // SAFETY: as in `sdl_button`.
    let value = unsafe { std::mem::transmute::<usize, SdlAxis>(SDL_AXIS.0.load(Ordering::Acquire))(pad, axis) };
    if withheld(Who::Sdl(pad as usize)) {
        let left = given(Who::Sdl(pad as usize)).unwrap_or_default();
        return if matches!(axis, 0 | 1) && (left.left_x, left.left_y) != (0.0, 0.0) { value } else { 0 };
    }
    // (The right stick.)
    if matches!(axis, 2 | 3) && given(Who::Sdl(pad as usize)).is_some_and(|s| (s.right_x, s.right_y) == (0.0, 0.0)) {
        return 0;
    }
    value
}

// ---- XInput

pub static XINPUT: Hook = Hook::new(3, c"xinput1_4.dll", c"XInputGetState");

const XINPUT_BUTTONS: [(u16, u32); 14] = [
    (0x0001, UP),
    (0x0002, DOWN),
    (0x0004, LEFT),
    (0x0008, RIGHT),
    (0x0010, MENU),
    (0x0020, VIEW),
    (0x0040, LEFT_STICK),
    (0x0080, RIGHT_STICK),
    (0x0100, LEFT_SHOULDER),
    (0x0200, RIGHT_SHOULDER),
    (0x1000, A),
    (0x2000, B),
    (0x4000, X),
    (0x8000, Y),
];

fn of_xinput(pad: &XINPUT_GAMEPAD) -> PadState {
    let stick = |v: i16| (f32::from(v) / 32767.0).max(-1.0);
    PadState {
        buttons: XINPUT_BUTTONS.iter().filter(|b| pad.wButtons & b.0 != 0).fold(0, |all, b| all | b.1),
        left_trigger: f32::from(pad.bLeftTrigger) / 255.0,
        right_trigger: f32::from(pad.bRightTrigger) / 255.0,
        left_x: stick(pad.sThumbLX),
        left_y: stick(pad.sThumbLY),
        right_x: stick(pad.sThumbRX),
        right_y: stick(pad.sThumbRY),
    }
}

/// Whether VISE's `xinput1_4.dll` makes this controller up, as it says itself.
fn xinput_made(slot: u32) -> bool {
    static SAYS: OnceLock<Option<unsafe extern "C" fn(u32) -> i32>> = OnceLock::new();
    let says = SAYS.get_or_init(|| {
        // SAFETY: a question by names that end; VISE's function has this signature.
        unsafe {
            let library = GetModuleHandleW(w!("xinput1_4.dll"));
            let found = if library.is_null() { None } else { GetProcAddress(library, c"vise_xinput_has_physical_pad".as_ptr().cast()) };
            found.map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(u32) -> i32>(f))
        }
    });
    // SAFETY: that function takes any number.
    says.is_some_and(|says| unsafe { says(slot) } == 0)
}

pub unsafe extern "system" fn xinput(slot: u32, state: *mut XINPUT_STATE) -> u32 {
    /// How often what is given changed without the controller's own count.
    static CHANGES: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
    static LAST: Mutex<[(u16, bool); 4]> = Mutex::new([(0, false); 4]);
    let (next, _inside) = XINPUT.next();
    if next == 0 {
        // ERROR_DEVICE_NOT_CONNECTED
        return 1167;
    }
    // SAFETY: the function's own signature and what it was called with.
    let result = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32>(next)(slot, state) };
    let i = slot as usize;
    if state.is_null() || i >= 4 {
        return result;
    }
    if result != 0 {
        gone(Who::XInput(slot));
        return result;
    }
    // SAFETY: just filled.
    let state = unsafe { &mut *state };
    let raw = of_xinput(&state.Gamepad);
    let left = seen(Who::XInput(slot), raw, xinput_made(slot));
    let known: u16 = XINPUT_BUTTONS.iter().fold(0, |all, b| all | b.0);
    let buttons = XINPUT_BUTTONS.iter().filter(|b| left.buttons & b.1 != 0).fold(0, |all, b| all | b.0);
    let stick = (left.right_x, left.right_y) == (0.0, 0.0);
    state.Gamepad.wButtons = state.Gamepad.wButtons & !known | buttons;
    if stick {
        (state.Gamepad.sThumbRX, state.Gamepad.sThumbRY) = (0, 0);
    }
    if withheld(Who::XInput(slot)) {
        (state.Gamepad.bLeftTrigger, state.Gamepad.bRightTrigger) = (0, 0);
        if (left.left_x, left.left_y) == (0.0, 0.0) {
            (state.Gamepad.sThumbLX, state.Gamepad.sThumbLY) = (0, 0);
        }
    }
    let last = std::mem::replace(&mut lock(&LAST)[i], (buttons, stick));
    if left != raw && last != (buttons, stick) {
        CHANGES[i].fetch_add(1, Ordering::Relaxed);
    }
    state.dwPacketNumber = state.dwPacketNumber.wrapping_add(CHANGES[i].load(Ordering::Relaxed));
    0
}

// ---- PlayStation controllers' reports

static ATTRIBUTES: Hook = Hook::new(4, c"hid.dll", c"HidD_GetAttributes");
static READ: Hook = Hook::new(5, c"kernel32.dll", c"ReadFile");
static DONE: Hook = Hook::new(6, c"kernel32.dll", c"GetOverlappedResultEx");
static CLOSE: Hook = Hook::new(7, c"kernel32.dll", c"CloseHandle");

/// A PlayStation controller that is open, and where its next report goes.
#[derive(Clone, Copy)]
struct Open {
    handle: usize,
    dual_sense: bool,
    to: usize,
    long: usize,
}

static OPEN: Mutex<Vec<Open>> = Mutex::new(Vec::new());
/// We may have come after some were opened.
static LATE: AtomicBool = AtomicBool::new(false);
/// Handles that were asked about then, and are none.
static OTHERS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// How many of those there are: nearly all files read are the game's, and
/// those are let through at once.
static COUNT: AtomicUsize = AtomicUsize::new(0);

pub fn install_reports() -> bool {
    // SAFETY: each has the signature of the function it stands for.
    unsafe {
        // (First what forgets a handle, last what remembers one.)
        CLOSE.install(close as *const ())
            && DONE.install(done as *const ())
            && READ.install(read as *const ())
            && ATTRIBUTES.install(attributes as *const ())
    }
}

unsafe extern "system" fn attributes(handle: HANDLE, to: *mut HIDD_ATTRIBUTES) -> bool {
    let (next, _inside) = ATTRIBUTES.next();
    // SAFETY: the function's own signature and what it was called with.
    let ok = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(HANDLE, *mut HIDD_ATTRIBUTES) -> bool>(next)(handle, to) };
    if ok && !to.is_null() {
        // SAFETY: just filled.
        let which = unsafe { ((*to).VendorID, (*to).ProductID) };
        let dual_sense = match which {
            (0x054c, 0x0ce6 | 0x0df2) => true,
            (0x054c, 0x05c4 | 0x09cc | 0x0ba0) => false,
            _ => return ok,
        };
        keeping_the_error(|| {
            let mut open = lock(&OPEN);
            open.retain(|o| o.handle != handle as usize);
            open.push(Open { handle: handle as usize, dual_sense, to: 0, long: 0 });
            COUNT.store(open.len(), Ordering::Release);
        });
    }
    ok
}

/// A handle that something is read from as from a controller: whether it is one.
fn opened_before(handle: HANDLE) {
    let at = handle as usize;
    if lock(&OPEN).iter().any(|o| o.handle == at) || lock(&OTHERS).contains(&at) {
        return;
    }
    // SAFETY: a handle that is open, and a place for the answer.
    unsafe {
        // (Not a file's.)
        if GetFileType(handle) != FILE_TYPE_DISK {
            let mut about = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
            attributes(handle, &mut about);
        }
    }
    if !lock(&OPEN).iter().any(|o| o.handle == at) {
        let mut others = lock(&OTHERS);
        if others.len() < 4096 {
            others.push(at);
        }
    }
}

unsafe extern "system" fn read(handle: HANDLE, to: *mut u8, long: u32, got: *mut u32, overlapped: *mut OVERLAPPED) -> i32 {
    let (next, _inside) = READ.next();
    // (A controller's reports are 64 to 547 bytes long, and are waited for.)
    if LATE.load(Ordering::Acquire) && (64..=1024).contains(&long) && !overlapped.is_null() {
        keeping_the_error(|| opened_before(handle));
    }
    if COUNT.load(Ordering::Acquire) != 0
        && let Some(open) = lock(&OPEN).iter_mut().find(|o| o.handle == handle as usize)
    {
        (open.to, open.long) = (to as usize, long as usize);
    }
    type Read = unsafe extern "system" fn(HANDLE, *mut u8, u32, *mut u32, *mut OVERLAPPED) -> i32;
    // SAFETY: the function's own signature and what it was called with.
    let ok = unsafe { std::mem::transmute::<usize, Read>(next)(handle, to, long, got, overlapped) };
    keeping_the_error(|| drop(_inside));
    ok
}

unsafe extern "system" fn done(handle: HANDLE, overlapped: *const OVERLAPPED, got: *mut u32, wait: u32, alertable: i32) -> i32 {
    let (next, _inside) = DONE.next();
    type Done = unsafe extern "system" fn(HANDLE, *const OVERLAPPED, *mut u32, u32, i32) -> i32;
    // SAFETY: the function's own signature and what it was called with.
    let ok = unsafe { std::mem::transmute::<usize, Done>(next)(handle, overlapped, got, wait, alertable) };
    keeping_the_error(|| {
        drop(_inside);
        if ok == 0 || COUNT.load(Ordering::Acquire) == 0 || got.is_null() {
            return;
        }
        let open = lock(&OPEN).iter_mut().find(|o| o.handle == handle as usize).map(|o| std::mem::replace(o, Open { to: 0, ..*o }));
        // SAFETY: how much was read, and that much of the caller's own place
        // for it, which the read has just ended filling.
        unsafe {
            let got = *got as usize;
            if let Some(open) = open.filter(|o| o.to != 0 && got <= o.long) {
                report(&open, std::slice::from_raw_parts_mut(open.to as *mut u8, got));
            }
        }
    });
    ok
}

unsafe extern "system" fn close(handle: HANDLE) -> i32 {
    let (next, _inside) = CLOSE.next();
    if LATE.load(Ordering::Acquire) {
        lock(&OTHERS).retain(|&h| h != handle as usize);
    }
    if COUNT.load(Ordering::Acquire) != 0 {
        let mut open = lock(&OPEN);
        let before = open.len();
        open.retain(|o| o.handle != handle as usize);
        COUNT.store(open.len(), Ordering::Release);
        let closed = open.len() != before;
        drop(open);
        if closed {
            gone(Who::Reports(handle as usize));
        }
    }
    // SAFETY: the function's own signature and what it was called with.
    let ok = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(HANDLE) -> i32>(next)(handle) };
    keeping_the_error(|| drop(_inside));
    ok
}

/// Where in the three bytes of buttons each is; the directions are the first
/// byte's lower half, clockwise from up, 8 for none.
const REPORTED: [(usize, u8, u32); 11] = [
    (0, 0x10, X),
    (0, 0x20, A),
    (0, 0x40, B),
    (0, 0x80, Y),
    (1, 0x01, LEFT_SHOULDER),
    (1, 0x02, RIGHT_SHOULDER),
    (1, 0x10, VIEW),
    (1, 0x20, MENU),
    (1, 0x40, LEFT_STICK),
    (1, 0x80, RIGHT_STICK),
    (2, 0x02, VIEW),
];
const HAT: [u32; 8] = [UP, UP | RIGHT, RIGHT, RIGHT | DOWN, DOWN, DOWN | LEFT, LEFT, LEFT | UP];

/// A controller's report, read and written back without what the screen took.
/// (Layouts as in LarpMoreBetter's `playstation::parse`.)
fn report(open: &Open, bytes: &mut [u8]) {
    // Over USB the reports are 64 bytes long.
    let usb = open.long <= 64;
    let (sticks, triggers, buttons) = match (open.dual_sense, bytes.first(), usb) {
        (true, Some(0x01), true) => (1, 5, 8),
        (true, Some(0x31), false) => (2, 6, 9),
        (true, Some(0x01), false) | (false, Some(0x01), _) => (1, 8, 5),
        (false, Some(0x11), _) => (3, 10, 7),
        _ => return,
    };
    if bytes.len() < (sticks + 4).max(triggers + 2).max(buttons + 3) {
        return;
    }
    let axis = |v: u8| ((f32::from(v) - 127.5) / 127.5).clamp(-1.0, 1.0);
    let hat = HAT.get(usize::from(bytes[buttons] & 0xf)).copied().unwrap_or(0);
    let raw = PadState {
        buttons: REPORTED.iter().filter(|b| bytes[buttons + b.0] & b.1 != 0).fold(hat, |all, b| all | b.2),
        left_trigger: f32::from(bytes[triggers]) / 255.0,
        right_trigger: f32::from(bytes[triggers + 1]) / 255.0,
        left_x: axis(bytes[sticks]),
        left_y: -axis(bytes[sticks + 1]),
        right_x: axis(bytes[sticks + 2]),
        right_y: -axis(bytes[sticks + 3]),
    };
    let left = seen(Who::Reports(open.handle), raw, false);
    if left == raw {
        return;
    }
    if (left.right_x, left.right_y) == (0.0, 0.0) {
        bytes[sticks + 2..sticks + 4].fill(0x80);
    }
    let directions = left.buttons & (UP | DOWN | LEFT | RIGHT);
    let hat = HAT.iter().position(|&h| h == directions).unwrap_or(8) as u8;
    bytes[buttons] = bytes[buttons] & 0xf0 | hat;
    let had = raw.buttons;
    for (byte, mask, bit) in REPORTED {
        // (The view button is on two: only what the screen took goes, and
        // what it gives back comes on the first.)
        if left.buttons & bit == 0 {
            bytes[buttons + byte] &= !mask;
        } else if had & bit == 0 && (byte, mask) != (2, 0x02) {
            bytes[buttons + byte] |= mask;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the path of an SDL3.dll in SDL3_DLL: its functions were looked up
    /// before, and a controller is made up as VISE does it.
    #[test]
    fn sdl_that_was_there_before() {
        use windows_sys::Win32::System::LibraryLoader::LoadLibraryA;
        let Ok(path) = std::env::var("SDL3_DLL") else { return };
        let path = std::ffi::CString::new(path).unwrap();
        type Nothing = unsafe extern "system" fn() -> isize;
        #[repr(C)]
        struct Described([u32; 34]);
        // SAFETY: SDL's functions as its headers have them.
        unsafe {
            let library = LoadLibraryA(path.as_ptr().cast());
            assert!(!library.is_null(), "{}", std::io::Error::last_os_error());
            let find = |name: &CStr| GetProcAddress(library, name.as_ptr().cast()).unwrap_or_else(|| panic!("{name:?}"));
            assert!(std::mem::transmute::<Nothing, unsafe extern "C" fn(u32) -> bool>(find(c"SDL_Init"))(0x2000));
            // SDL_VirtualJoystickDesc: version, type, axes, buttons, and what they are.
            let mut about = Described([0; 34]);
            about.0[0] = size_of::<Described>() as u32;
            about.0[1] = 1; // SDL_JOYSTICK_TYPE_GAMEPAD
            about.0[3] = 6 | 15 << 16;
            (about.0[6], about.0[7]) = ((1 << 15) - 1, (1 << 6) - 1);
            let id = std::mem::transmute::<Nothing, unsafe extern "C" fn(*const Described) -> u32>(find(c"SDL_AttachVirtualJoystick"))(&about);
            assert!(id != 0, "{:?}", CStr::from_ptr(std::mem::transmute::<Nothing, unsafe extern "C" fn() -> *const i8>(find(c"SDL_GetError"))()));
            let pad = std::mem::transmute::<Nothing, unsafe extern "C" fn(u32) -> *mut c_void>(find(c"SDL_OpenGamepad"))(id);
            assert!(!pad.is_null());
            let stick = std::mem::transmute::<Nothing, unsafe extern "C" fn(*mut c_void) -> *mut c_void>(find(c"SDL_GetGamepadJoystick"))(pad);
            let button = std::mem::transmute::<Nothing, SdlButton>(find(c"SDL_GetGamepadButton"));
            let axis = std::mem::transmute::<Nothing, SdlAxis>(find(c"SDL_GetGamepadAxis"));
            already();
            assert!(TABLE.load(Ordering::Acquire));
            std::mem::transmute::<Nothing, unsafe extern "C" fn(*mut c_void, i32, bool) -> bool>(find(c"SDL_SetJoystickVirtualButton"))(stick, 0, true);
            for (i, v) in [(0, 9000i16), (2, 12000), (5, 32767)] {
                std::mem::transmute::<Nothing, unsafe extern "C" fn(*mut c_void, i32, i16) -> bool>(find(c"SDL_SetJoystickVirtualAxis"))(stick, i, v);
            }
            std::mem::transmute::<Nothing, unsafe extern "C" fn()>(find(c"SDL_UpdateGamepads"))();
            assert!(button(pad, 0) && !button(pad, 1) && axis(pad, 0) == 9000 && axis(pad, 2) == 12000);
            let who = Who::Sdl(pad as usize);
            assert_eq!(given(who).map(|g| g.buttons), Some(A));
            assert!(sdl_made(pad as usize), "it says that it is made up");
            // The screen is used: only the steering is left.
            let seat = |left| super::super::SEATS.lock().unwrap().iter_mut().flatten().find(|s| s.who == who).unwrap().left = left;
            seat(Some(PadState { left_x: 0.27, ..Default::default() }));
            assert!(!button(pad, 0) && axis(pad, 0) == 9000 && axis(pad, 2) == 0 && axis(pad, 5) == 0);
            seat(None);
            assert!(button(pad, 0) && axis(pad, 5) > 32000);
            gone(who);
        }
    }

    #[test]
    fn the_place_a_function_of_sdls_jumps_by() {
        assert_eq!(slot(0x1000, &[0xff, 0x25, 0x02, 0x10, 0, 0, 0xcc]), Some(0x2008));
        assert_eq!(slot(0x1000, &[0x48, 0xff, 0x25, 0xf1, 0xff, 0xff, 0xff]), Some(0xff8));
        assert_eq!(slot(0x1000, &[0x48, 0x89, 0x5c, 0x24, 0x08, 0x57, 0x48]), None);
    }

    #[test]
    fn a_report_that_is_the_games_stays_as_it_is() {
        let mut bytes = [0u8; 64];
        bytes[..11].copy_from_slice(&[1, 10, 20, 200, 90, 0, 255, 7, 0x28, 0x03, 0]);
        let was = bytes;
        report(&Open { handle: 1, dual_sense: true, to: 0, long: 64 }, &mut bytes);
        assert_eq!(bytes, was);
        let seen = given(Who::Reports(1)).unwrap();
        assert_eq!(seen.buttons, A | LEFT_SHOULDER | RIGHT_SHOULDER);
        assert!(seen.right_trigger == 1.0 && seen.right_x > 0.5 && seen.right_y > 0.2);
        // What the screen took is gone from the next one, the rest is not.
        super::super::SEATS.lock().unwrap()[0].as_mut().unwrap().left = Some(PadState { buttons: UP, right_x: 0.0, right_y: 0.0, ..seen });
        report(&Open { handle: 1, dual_sense: true, to: 0, long: 64 }, &mut bytes);
        assert_eq!(bytes[..11], [1, 10, 20, 0x80, 0x80, 0, 255, 7, 0, 0, 0]);
        gone(Who::Reports(1));
        assert!(given(Who::Reports(1)).is_none());
    }
}
