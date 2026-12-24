//! What `carpad` uses of LarpMoreBetter's `gameinput`, and the way to it from
//! the add-on ([`poll`]).

pub(crate) mod carpad;
mod mouse;

pub const MENU: u32 = 0x1;
pub const VIEW: u32 = 0x2;
pub const A: u32 = 0x4;
pub const B: u32 = 0x8;
pub const X: u32 = 0x10;
pub const Y: u32 = 0x20;
pub const UP: u32 = 0x40;
pub const DOWN: u32 = 0x80;
pub const LEFT: u32 = 0x100;
pub const RIGHT: u32 = 0x200;
pub const LEFT_SHOULDER: u32 = 0x400;
pub const RIGHT_SHOULDER: u32 = 0x800;
pub const LEFT_STICK: u32 = 0x1000;
pub const RIGHT_STICK: u32 = 0x2000;
pub const PADS: usize = 4;

/// A gamepad reading: triggers 0 to 1, sticks -1 to 1 (up positive).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadState {
    pub buttons: u32,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub left_x: f32,
    pub left_y: f32,
    pub right_x: f32,
    pub right_y: f32,
}

/// One key held down: scan code (0xE0xx when extended), character, key.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct KeyState {
    scan_code: u32,
    code_point: u32,
    virtual_key: u8,
    dead_key: bool,
}

/// Microseconds.
fn now() -> u64 {
    static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed().as_micros() as u64
}

/// Takes from the pads and the keys that are down what is for the car's screen
/// and has it done; what stays is the game's.
pub fn poll(pads: &mut [Option<PadState>; PADS], keys: &mut Vec<u8>, playing: impl FnOnce() -> bool) {
    let mut states: Vec<KeyState> = keys.iter().map(|&virtual_key| KeyState { virtual_key, ..Default::default() }).collect();
    carpad::poll(pads, &mut states, playing);
    *keys = states.iter().map(|k| k.virtual_key).collect();
}
