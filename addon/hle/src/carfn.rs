//! What the car screen's program can work on the car: doors, lock, windows,
//! wing mirrors, wipers, lights, roof, engine, siren and horn. Told as `"fn"` in
//! `crate::car`'s message, asked for by `"vehicle"` in the program's
//! (`crate::carscreen`). Build 1.0.2.1 only; what a car has not got, or what
//! cannot be read, is left out.
//! `LARP_CAR_SCREEN_FUNCTIONS=0` leaves all of it alone.
//!
//! It runs on a title's thread ([`frame`]), its script commands' lock held,
//! ten looks a second at most, and calls what those commands and the title's
//! own controls call:
//! - Doors: [`OPEN`] and [`SHUT`], with the title's swing. Broken off is bit 18
//!   at 0x58 of a door, or bit 0 at 0x18 of its joint (0x4aa7a30).
//! - The lock is a number at 0xf4c of the seats' component: 1 is open, 2
//!   locked; [`LOCKED`] are those the title folds the mirrors for.
//!   Ours is a wish ([`Wish`]): on foot it is only locked while the player is
//!   away, as with a keyless car, since the title lets nobody into one with 2
//!   (0xd66510), its owner neither. A lock of the title's is left alone.
//! - Windows ([`ROLL`]) go by the glass' number, from 0x53 on. Some slide, and
//!   are a named moving part of the car then (0x528a800); of the others the
//!   title only hides the glass. Smashed ones stay open (0x4ec04e0).
//! - The wing mirrors are one moving part ([`MIRRORS`]): 0 open, 1 folded. The
//!   title moves it whenever it sets the lock ([`BY_LOCK`]). Held otherwise,
//!   its aim is put back when it differs.
//! - The wipers are one moving part too ([`WIPERS`]), 0 at rest and 1 across.
//!   0x900fb0 starts each stroke, for any car whose engine runs, from the
//!   weather's rain level (0xab46204, GET_RAIN_LEVEL's): none below 0.1, with
//!   pauses below 0.5, faster up to 0.75. It leaves them at rest indoors, in a
//!   car marked sheltered (0x515d9b0) and behind a broken windscreen. The place
//!   where it reads the level asks [`level`] instead, so a car's own can be
//!   other than the weather's: strokes, pauses and sound stay the title's.
//! - The headlights have the four settings of the title's own control for them
//!   (0x5d96750, read by 0x4ec3da0); indicators are switched as by the
//!   player's own buttons (0x36a2f90, 0x36a31b0).

use std::collections::VecDeque;
use std::mem::transmute;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use larp_loader::callhook;

use crate::car::{HEARS, apart as far_from, pointer, read, read_into, read_u32, there};
use crate::carradio::Title;
use crate::carsound::ms;

/// The title's functions: a component by the vehicle's handle ...
const LIGHTS_OF: usize = 0x04e9_dbe0;
const CONTROLS_OF: usize = 0x04ec_2d10;
const DOORS_OF: usize = 0x04f1_bf10;
const SEATS_OF: usize = 0x04eb_3780;
const SOUND_OF: usize = 0x04f8_0af0;
const ENGINE_OF: usize = 0x0505_72a0;
/// ... a moving part by its name, and what moves it. A part has two names:
/// [`PART_OF`] goes by the one its data gives it, as the windows' are; the
/// title's own code, for the mirrors and the wipers, by its bone's: with a
/// vehicle's parts ([`PARTS_OF`]), [`NAMED`] and whether it is of this kind
/// ([`MOVING`], by the function at 0x40 of its table) ...
const PART_OF: usize = 0x0117_56d0;
const PARTS_OF: usize = 0x04fc_ff50;
const NAMED: usize = 0x0056_2f00;
const MOVING: u32 = 0x4e71_1233;
const MOVES: usize = 0x0090_14c0;
const MOVE: usize = 0x0090_13e0;
/// ... and the rest.
const OPEN: usize = 0x04a9_db30;
const SHUT: usize = 0x04a9_da10;
const SET_LOCK: usize = 0x00fc_5030;
const BY_LOCK: usize = 0x00fc_51d0;
const ROLL: usize = 0x05aa_c780;
const HAS_LIGHT: usize = 0x03d1_ddc0;
const IS_LIT: usize = 0x0006_bd00;
const SWITCH: usize = 0x0006_be10;
const SWITCH_OVER: usize = 0x019b_8e40;
const HEADLIGHTS_TO: usize = 0x04ec_4230;
const INTERIOR_TO: usize = 0x04a9_d2e0;
const SIREN_TO: usize = 0x01cd_18d0;
const IS_CONVERTIBLE: usize = 0x04e6_8450;
const ROOF_IS: usize = 0x04eb_f770;
const ROOF_UP: usize = 0x04aa_56d0;
const ROOF_DOWN: usize = 0x05ad_67f0;
const ENGINE_TO: usize = 0x01b8_a940;
const HORN_ON: usize = 0x04aa_58d0;
const HORN_OFF: usize = 0x0158_b360;
/// Where the wipers' rain level is read, where that goes on, and where it does
/// past the looks for shelter.
const RAIN_READ: usize = 0x0090_1093;
const RAIN_KNOWN: usize = 0x0090_109b;
const RAINED_ON: usize = 0x0090_11c0;
const RAIN: usize = 0x0ab4_6204;
/// The glasses' numbers and the names of the parts that slide.
const GLASSES: usize = 0x066c_ea70;
const SLIDING: usize = 0x0654_41f0;

/// Names.
const LEFT: u32 = 0xe91d_4563;
const RIGHT: u32 = 0xf9c8_d7fc;
const HAZARD: u32 = 0x4549_7c0d;
const HEADLIGHTS: u32 = 0xc6a2_c4f2;
const FULL_BEAM: u32 = 0xe3a0_bac9;
const INTERIOR: u32 = 0xbd3f_844b;
const SIREN: u32 = 0x4033_cb99;
const MIRRORS: u32 = 0xb668_e5d5;
const WIPERS: u32 = 0x6784_5f4c;
/// The mirrors as they are when they are not folded, where that is another part.
const MIRRORS_OUT: u32 = 0xbd87_9f90;

/// The locks' numbers that keep people out, a bit each (0xfc51fc).
const LOCKED: u32 = 0x0010_05a4;
/// The first glass that opens.
const GLASS: u32 = 0x53;
/// Who asks for a light: the player's own controls, and the script commands,
/// whose need no running engine.
const PLAYER: u8 = 3;
const SCRIPT: u8 = 4;
/// The rain level wipers switched on have at least: the least without pauses.
const STEADY: f32 = 0.5;
/// From one stroke to the next at most, in ms (the title's pause is 1250 from
/// a stroke's start).
const PAUSE: u64 = 1300;
/// The most cars with wipers of their own.
const WIPED: usize = 8;
/// Where a vehicle has its handle.
const HANDLE: usize = 0x9c;
/// The horn's longest, in ms: nothing is left blowing.
const BLOWS: i32 = 3000;

/// The code all that was read from.
const SITES: [(usize, &[u8]); 40] = [
    (LIGHTS_OF, &[0x89, 0xc8, 0x25, 0, 0, 0x3e, 0, 0x3d, 0, 0, 4, 0, 0x75, 0x3a, 0x81, 0xe1]),
    (CONTROLS_OF, &[0x89, 0xc8, 0x25, 0, 0, 0x3e, 0, 0x3d, 0, 0, 4, 0, 0x75, 0x3a, 0x81, 0xe1]),
    (DOORS_OF, &[0x89, 0xc8, 0x25, 0, 0, 0x3e, 0, 0x3d, 0, 0, 4, 0, 0x75, 0x23, 0x81, 0xe1]),
    (SEATS_OF, &[0xb8, 0x11, 5, 0, 0, 0x48, 0x8d, 0x15, 0x24, 0xbc, 0xd0, 5, 0xc4, 0xe2, 0x78, 0xf7]),
    (SOUND_OF, &[0x89, 0xc8, 0x25, 0, 0, 0x3e, 0, 0x3d, 0, 0, 4, 0, 0x75, 0x23, 0x81, 0xe1]),
    (ENGINE_OF, &[0x89, 0xc8, 0x25, 0, 0, 0x3e, 0, 0x3d, 0, 0, 4, 0, 0x75, 0x3a, 0x81, 0xe1]),
    (PART_OF, &[0x56, 0x48, 0x83, 0xec, 0x20, 0xe8, 0x36, 0, 0, 0, 0x48, 0x85, 0xc0, 0x74, 0x22, 0x4c]),
    (PARTS_OF, &[0x89, 0xc8, 0x25, 0, 0, 0x3e, 0, 0x3d, 0, 0, 4, 0, 0x75, 0x23, 0x81, 0xe1]),
    (NAMED, &[0x4c, 0x63, 0x81, 0x70, 1, 0, 0, 0x4d, 0x85, 0xc0, 0x74, 0x1a, 0x49, 0xc1, 0xe0, 3]),
    (0x00fc_52c0, &[0xba, 0x33, 0x12, 0x71, 0x4e, 0x48, 0x89, 0xf9, 0xff, 0x50, 0x40, 0x84, 0xc0]),
    (MOVES, &[0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8b, 0x59, 0x18, 0x48, 0x85, 0xdb, 0x74]),
    (MOVE, &[0x56, 0x48, 0x83, 0xec, 0x20, 0xc5, 0xfa, 0x10, 0x81, 0xf4, 0, 0, 0, 0xc5, 0xf8, 0x2e]),
    (OPEN, &[0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38, 0x8b, 0xa9, 0x9c, 0, 0, 0, 0x44, 0x89]),
    (SHUT, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x38, 0x8b, 0xb9, 0x9c, 0, 0, 0, 0x49]),
    (SET_LOCK, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28]),
    (BY_LOCK, &[0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x8b, 0xb9, 0x9c, 0, 0, 0, 0x48, 0x89]),
    // The locked numbers, and the mirrors' name where the title moves them.
    (0x00fc_51fc, &[0xb9, 0xa4, 5, 0x10, 0, 0x0f, 0xa3, 0xc1]),
    (0x00fc_52a8, &[0xba, 0xd5, 0xe5, 0x68, 0xb6]),
    (0x00fc_52fd, &[0xba, 0x90, 0x9f, 0x87, 0xbd]),
    // The wipers' name, the reading of the rain level, and the two places after
    // it. (`MOVE` is what moves them.)
    (0x0090_0fce, &[0xba, 0x4c, 0x5f, 0x84, 0x67]),
    (RAIN_READ, &RAIN_CODE),
    (RAIN_KNOWN, &[0xc5, 0xf8, 0x2e, 0x35, 0x7d, 0x5f, 0x6c, 5, 0x0f, 0x83, 0xdb, 0, 0, 0]),
    (RAINED_ON, &[0xc5, 0xfa, 0x10, 0x87, 0xf4, 0, 0, 0, 0xc5, 0xfa, 0x10, 0x8f, 0xfc, 0, 0, 0]),
    (ROLL, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x85, 0xc9, 0x74, 0x4c, 0x8b, 0x89, 0x9c, 0]),
    // Whether a window slides, and whether it is smashed.
    (0x0528_a800, &[0x8d, 0x42, 0xad, 0x83, 0xf8, 0x0b, 0x77, 0x0c, 0x89, 0xd0, 0x48, 0x29, 0xc1, 0x8a, 0x81, 0x2a]),
    (0x04ec_0508, &[0x48, 0x29, 0xc1, 0x8a, 0x81, 0x1e, 5, 0, 0, 0xc3]),
    (HAS_LIGHT, &[0x48, 0x83, 0xec, 0x28, 0xe8, 0x67, 0xdf, 0x34, 0xfc, 0x48, 0x85, 0xc0, 0x0f, 0x95, 0xc0, 0x48]),
    (IS_LIT, &[0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0x89, 0xd1, 0xe8, 0xd1, 1, 0, 0, 0x83]),
    (SWITCH, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xb8]),
    (SWITCH_OVER, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xb8]),
    (HEADLIGHTS_TO, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x58]),
    (INTERIOR_TO, &[0x53, 0x48, 0x81, 0xec, 0xa0, 0, 0, 0, 0x8b, 0x89, 0x9c, 0, 0, 0, 0x89, 0xd3]),
    (SIREN_TO, &[0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x85, 0xc9, 0x74, 0x27, 0x8b, 0x89, 0x9c, 0, 0, 0]),
    (IS_CONVERTIBLE, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x38, 0x48, 0x8d, 0x7c, 0x24, 0x30, 0x48, 0x89, 0xce, 0x48, 0x89]),
    (ROOF_IS, &[0x56, 0x53, 0x48, 0x83, 0xec, 0x28, 0x89, 0xd3, 0x89, 0xce, 0xe8, 0x71, 0x42, 0x12, 0, 0x48]),
    (ROOF_UP, &[0x53, 0x48, 0x83, 0xec, 0x20, 0x89, 0xd3, 0xe8, 0x34, 0xd6, 0x41, 0, 0x48, 0x89, 0xc1, 0x89]),
    (ROOF_DOWN, &[0x53, 0x48, 0x83, 0xec, 0x20, 0x89, 0xd3, 0xe8, 0x14, 0xc5, 0x3e, 0xff, 0x48, 0x89, 0xc1, 0x89]),
    (ENGINE_TO, &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x30, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x20]),
    (HORN_ON, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x89, 0xd3, 0x31, 0xd2, 0x44, 0x89, 0xc7, 0x48, 0x89]),
    (HORN_OFF, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x50, 0x48, 0x85, 0xc9, 0x0f, 0x84, 0xa8, 0, 0, 0]),
];
/// `vmovss xmm6, [RAIN]`.
const RAIN_CODE: [u8; 8] = [0xc5, 0xfa, 0x10, 0x35, 0x69, 0x51, 0x24, 0x0a];
/// The tables, as numbers.
const TABLES: [(usize, [u32; 4]); 2] =
    [(GLASSES, [0x53, 0x54, 0x55, 0x56]), (SLIDING, [0xff52_3403, 0x1dbb_dcce, 0x9d59_7007, 0x8c67_3a77])];

/// From one look to the next, how long one counts, and a command waits at
/// most, in ms.
const EVERY: u64 = 100;
const COUNTS: u64 = 1000;
const WAITS: u64 = 3000;
/// The most commands in one message, and waiting.
const COMMANDS: usize = 8;
const WAITING: usize = 32;
/// Further open than this is open.
const AJAR: f32 = 0.02;

type Car = (usize, u32);

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The car to work, and the one the player is in.
static CAR: Mutex<(Option<Car>, Option<Car>)> = Mutex::new((None, None));
static WISH: Mutex<Option<Wish>> = Mutex::new(None);
static NOW: Mutex<Option<(u64, Car, State)>> = Mutex::new(None);
static ASKED: Mutex<VecDeque<(u64, Car, Do)>> = Mutex::new(VecDeque::new());
static ANY: AtomicBool = AtomicBool::new(false);
/// Cars whose mirrors are held, and whether folded.
static HELD: Mutex<Vec<(Car, bool)>> = Mutex::new(Vec::new());
/// Cars whose wipers are held on or off; the same for [`level`], which any of
/// the title's threads asks: the handle, and above it 1 for on or 2 for off.
static WIPES: Mutex<Vec<(Car, bool)>> = Mutex::new(Vec::new());
static WIPE: [AtomicU64; WIPED] = [const { AtomicU64::new(0) }; WIPED];
/// Whether the title asks us.
static ASKS: AtomicBool = AtomicBool::new(false);
/// When a car's wipers were last seen to move.
static SWEPT: Mutex<Option<(Car, u64)>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A command of the program.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    /// None: all.
    Door(Option<u32>, bool),
    Window(Option<u32>, bool),
    Lock(bool),
    /// Folded or open; none: as the title has them.
    Mirrors(Option<bool>),
    /// On or off; none: as the title has them.
    Wipers(Option<bool>),
    /// Down.
    Roof(bool),
    Lights(Lights),
    Indicators(Indicators),
    Interior(bool),
    Engine(bool),
    Siren(bool),
    Horn(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Lights {
    Auto,
    Off,
    Low,
    High,
}

impl Lights {
    const ALL: [(&str, Self); 4] = [("auto", Self::Auto), ("off", Self::Off), ("low", Self::Low), ("high", Self::High)];
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Indicators {
    Off,
    Left,
    Right,
    Hazard,
}

impl Indicators {
    const ALL: [(&str, Self); 4] = [("off", Self::Off), ("left", Self::Left), ("right", Self::Right), ("hazard", Self::Hazard)];
}

fn named<T: Copy>(all: &[(&'static str, T)], name: &str) -> Option<T> {
    all.iter().find(|(n, _)| *n == name).map(|a| a.1)
}

fn name_of<T: Copy + PartialEq>(all: &[(&'static str, T)], what: T) -> &'static str {
    all.iter().find(|a| a.1 == what).map_or("", |a| a.0)
}

/// What the car is like; none: it has no such thing, or it cannot be read.
#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    locked: Option<bool>,
    /// By the title's number, as in `crate::cardata`: how far open, and
    /// whether broken off.
    doors: Vec<Option<(f32, bool)>>,
    /// Front left and right, rear left and right, two between: open.
    windows: Vec<Option<bool>>,
    /// Held folded or open, or neither; and whether folded now.
    mirrors: Option<(Option<bool>, bool)>,
    /// Held on or off, or neither; and whether they wipe now.
    wipers: Option<(Option<bool>, bool)>,
    roof: Option<&'static str>,
    lights: Option<Lights>,
    indicators: Option<Indicators>,
    interior: Option<bool>,
    engine: Option<bool>,
    siren: Option<bool>,
    horn: Option<bool>,
}

/// `base`: where build 1.0.2.1 is mapped, `crate::carradio` in use there.
pub(crate) fn install(base: usize) {
    if std::env::var("LARP_CAR_SCREEN_FUNCTIONS").as_deref().map(str::trim) == Ok("0") {
        tracing::info!("car functions: off (LARP_CAR_SCREEN_FUNCTIONS=0)");
        return;
    }
    let other = SITES.iter().find(|(rva, code)| {
        let mut there = [0u8; 16];
        !(read_into(base + rva, &mut there[..code.len()]) && crate::hands::same(base + rva, &there[..code.len()], code))
    });
    let table = TABLES.iter().find(|(rva, all)| (0..4).any(|i| read_u32(base + rva + i * 4) != Some(all[i])));
    match other.map(|s| s.0).or(table.map(|t| t.0)) {
        Some(rva) => tracing::warn!("car functions: unexpected code at title+{rva:#x}: the car screen has none"),
        None => {
            // SAFETY: the checked code, no thread of which runs yet; `asks`
            // stands in for what is replaced.
            match unsafe { callhook::jump_out(base + RAIN_READ, &RAIN_CODE, &asks(base)) } {
                Ok(()) => ASKS.store(true, Ordering::Release),
                Err(e) => tracing::warn!("car functions: {e}: none for the wipers"),
            }
            BASE.store(base, Ordering::Release);
        }
    }
}

/// In place of [`RAIN_CODE`]: xmm6 is what [`level`] says. The function has the
/// vehicle in rbx, the broken windscreen in bpl, and at this place nothing in
/// the registers a call may change, a stack that is aligned, and room on it.
fn asks(base: usize) -> Vec<u8> {
    let mut c = vec![0x48, 0x89, 0xd9]; // mov rcx, rbx
    c.extend([0x48, 0xb8]); // mov rax, RAIN
    c.extend(((base + RAIN) as u64).to_le_bytes());
    c.extend([0xc5, 0xfa, 0x10, 0x08]); // vmovss xmm1, [rax]
    c.extend([0x44, 0x0f, 0xb6, 0xc5]); // movzx r8d, bpl
    c.extend([0x48, 0xb8]); // mov rax, level
    c.extend((level as extern "system" fn(usize, f32, u8) -> u64 as usize as u64).to_le_bytes());
    c.extend([0xff, 0xd0]); // call rax
    c.extend([0xc5, 0xf9, 0x6e, 0xf0]); // vmovd xmm6, eax
    c.extend([0x48, 0x0f, 0xba, 0xe0, 32]); // bt rax, 32
    c.extend([0x72, 14]); // jc over the next jump
    for to in [RAIN_KNOWN, RAINED_ON] {
        c.extend([0xff, 0x25, 0, 0, 0, 0]); // jmp [rip]
        c.extend(((base + to) as u64).to_le_bytes());
    }
    c
}

/// The rain level for a vehicle's wipers, as bits; bit 32: whatever shelters
/// it. On any thread of the title's.
extern "system" fn level(vehicle: usize, rain: f32, broken: u8) -> u64 {
    // SAFETY: the title's own vehicle, which it is at work on.
    let handle = unsafe { ((vehicle + HANDLE) as *const u32).read() };
    let how = WIPE.iter().map(|w| w.load(Ordering::Relaxed)).find(|&w| w != 0 && w as u32 == handle).map(|w| w >> 32 == 1);
    rained(how, rain, broken != 0)
}

fn rained(how: Option<bool>, rain: f32, broken: bool) -> u64 {
    match how {
        None => rain.to_bits().into(),
        Some(false) => 0,
        Some(true) => u64::from(rain.max(STEADY).to_bits()) | u64::from(!broken) << 32,
    }
}

/// Tells [`level`]; the longest held go back to the title if there are more
/// than it has room for.
fn wipe(held: &mut Vec<(Car, bool)>) {
    held.drain(..held.len().saturating_sub(WIPED));
    for (i, place) in WIPE.iter().enumerate() {
        place.store(held.get(i).map_or(0, |&((_, handle), on)| u64::from(handle) | if on { 1 } else { 2 } << 32), Ordering::Relaxed);
    }
}

/// The car to look at and to work from now on, and the one the player is in.
pub(crate) fn at(car: Option<Car>, inside: Option<Car>) {
    *lock(&CAR) = (car, inside);
}

/// The car the player is in, or else the one to work.
pub(crate) fn theirs() -> Option<Car> {
    let (car, inside) = *lock(&CAR);
    inside.or(car)
}

/// The lock's number for what we lock.
const OURS: u32 = 2;
/// In the car this long, its door is shut behind the player, in ms.
const SEATED: u64 = 3000;
/// The program may be gone this long, in ms, before its lock is.
const GONE: u64 = 5000;

/// A car the program locked. The title's own value is `set`, or it is the
/// title's to say.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wish {
    car: Car,
    /// The value before, 0 or 1: both let people in.
    was: u32,
    set: u32,
    /// Since when the player is in it.
    inside: Option<u64>,
    /// Since when it is not the car to work.
    unknown: Option<u64>,
}

/// Where the player is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Player {
    Inside,
    InAnother,
    /// The square of how far, if that is known.
    OnFoot(Option<f32>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Then {
    Nothing,
    Set(u32),
    /// The wish is over, with this value put back.
    End(Option<u32>),
}

impl Wish {
    /// None if the lock is the title's.
    fn new(car: Car, value: u32, ms: u64) -> Option<Self> {
        // (Asked for by one who sits in it, it counts at once.)
        (value < OURS).then(|| Self { car, was: value, set: value, inside: Some(ms.saturating_sub(SEATED)), unknown: None })
    }

    fn end(&self) -> Then {
        Then::End((self.set != self.was).then_some(self.was))
    }

    /// `value`: the lock's now; `known`: it is the car to work.
    fn next(&mut self, ms: u64, value: u32, player: Player, known: bool) -> Then {
        if value != self.set {
            return Then::End(None);
        }
        self.unknown = if known { None } else { self.unknown.or(Some(ms)) };
        if player == Player::InAnother || self.unknown.is_some_and(|since| ms >= since + GONE) {
            return self.end();
        }
        let locked = self.set == OURS;
        let locks = match player {
            Player::Inside => locked || ms >= *self.inside.get_or_insert(ms) + SEATED,
            // (Just out is near.)
            Player::OnFoot(far) => self.inside.take().is_none() && far.is_some_and(|d| d > HEARS[usize::from(!locked)].powi(2)),
            Player::InAnother => false,
        };
        let to = if locks { OURS } else { self.was };
        if to == self.set {
            return Then::Nothing;
        }
        self.set = to;
        Then::Set(to)
    }
}

/// `text` without its `"vehicle":{...}`, whose names are its own, and that.
pub(crate) fn apart(text: &str) -> (String, Option<&str>) {
    let whole = || (text.to_owned(), None);
    let Some(name) = text.find("\"vehicle\"") else { return whole() };
    let after = &text[name + 9..];
    let Some(open) = after.trim_start().strip_prefix(':').map(str::trim_start).filter(|r| r.starts_with('{')) else { return whole() };
    let (mut deep, mut quoted, mut escaped) = (0, false, false);
    for (i, c) in open.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '{' if !quoted => deep += 1,
            '}' if !quoted => {
                deep -= 1;
                if deep == 0 {
                    return (format!("{}\"vehicle\":0{}", &text[..name], &open[i + 1..]), Some(&open[..=i]));
                }
            }
            _ => {}
        }
    }
    whole()
}

/// The program's `{"n":7,"cmds":[[6,"door",0,true],[7,"window",-1,false]]}`:
/// each command with a number above `last` is done, in their order. The first
/// message of a connection only says where the numbers are, and so does one
/// whose `n` is lower than before (it began anew).
pub(crate) fn told_by_program(vehicle: &str, last: &mut Option<u64>) {
    let new = commands(vehicle, last);
    if new.is_empty() || BASE.load(Ordering::Acquire) == 0 {
        return;
    }
    let Some(car) = lock(&CAR).0 else { return };
    tracing::info!(?new, "car functions: asked for by the car screen");
    let mut asked = lock(&ASKED);
    asked.extend(new.into_iter().map(|d| (ms(), car, d)));
    let over = asked.len().saturating_sub(WAITING);
    asked.drain(..over);
    ANY.store(true, Ordering::Release);
}

fn commands(vehicle: &str, last: &mut Option<u64>) -> Vec<Do> {
    let Some(n) = after(vehicle, "n").and_then(|r| r[..r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len())].parse::<u64>().ok()) else {
        return Vec::new();
    };
    let Some(was) = last.replace(n).filter(|&was| n > was) else { return Vec::new() };
    let Some(mut rest) = after(vehicle, "cmds").and_then(|r| r.strip_prefix('[')) else { return Vec::new() };
    let mut all = Vec::new();
    // (None has a list in it.)
    while let Some((_, one)) = rest.split_once('[') {
        let Some((one, more)) = one.split_once(']') else { break };
        all.push(one);
        rest = more;
    }
    let from = all.len().saturating_sub(COMMANDS);
    let mut done = was;
    let mut new = Vec::new();
    for one in &all[from..] {
        let mut parts = one.split(',').map(str::trim);
        let Some(number) = parts.next().and_then(|p| p.parse::<u64>().ok()).filter(|&i| i > done && i <= n) else { continue };
        done = number;
        new.extend(command(&parts.collect::<Vec<_>>()));
    }
    new
}

fn after<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    Some(text.split_once(&format!("\"{name}\""))?.1.trim_start().strip_prefix(':')?.trim_start())
}

fn command(parts: &[&str]) -> Option<Do> {
    let word = |p: &'_ str| p.strip_prefix('"').and_then(|p| p.strip_suffix('"')).map(str::to_owned);
    let flag = |p: &str| match p {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    };
    // (-1 is all.)
    let index = |p: &str| if p == "-1" { Some(None) } else { p.parse::<u32>().ok().filter(|&i| i < 16).map(Some) };
    let (what, rest) = parts.split_first()?;
    Some(match (word(what)?.as_str(), rest) {
        ("door", [i, on]) => Do::Door(index(i)?, flag(on)?),
        ("window", [i, on]) => Do::Window(index(i)?, flag(on)?),
        ("lock", [on]) => Do::Lock(flag(on)?),
        ("mirrors", [how]) => Do::Mirrors(named(&[("auto", None), ("folded", Some(true)), ("open", Some(false))], &word(how)?)?),
        ("wipers", [how]) => Do::Wipers(named(&[("auto", None), ("on", Some(true)), ("off", Some(false))], &word(how)?)?),
        ("roof", [down]) => Do::Roof(flag(down)?),
        ("lights", [how]) => Do::Lights(named(&Lights::ALL, &word(how)?)?),
        ("ind", [how]) => Do::Indicators(named(&Indicators::ALL, &word(how)?)?),
        ("interior", [on]) => Do::Interior(flag(on)?),
        ("engine", [on]) => Do::Engine(flag(on)?),
        ("siren", [on]) => Do::Siren(flag(on)?),
        ("horn", [on]) => Do::Horn(flag(on)?),
        _ => return None,
    })
}

/// On a title's thread, once a frame.
pub fn frame() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    let now = ms();
    let asked = ANY.load(Ordering::Acquire);
    if !asked && now < LAST.load(Ordering::Relaxed) + EVERY {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    let (car, inside) = *lock(&CAR);
    let car = car.filter(|&c| there(c));
    let todo: Vec<_> = if asked {
        ANY.store(false, Ordering::Release);
        lock(&ASKED).drain(..).collect()
    } else {
        Vec::new()
    };
    let mut held = lock(&HELD);
    held.retain(|h| there(h.0));
    let mut wipes = lock(&WIPES);
    let had = wipes.len();
    wipes.retain(|w| there(w.0));
    if wipes.len() != had {
        wipe(&mut wipes);
    }
    let mut wish = lock(&WISH);
    *wish = wish.filter(|w| there(w.car));
    if car.is_none() && held.is_empty() && wish.is_none() {
        return;
    }
    // SAFETY: SITES, and carradio's, say this is the image; a title's thread,
    // during its frame.
    let title = unsafe { Title::enter(base) };
    if let Some(car) = car {
        let on = On { title: &title, base, vehicle: car.0, handle: car.1 };
        for (_, _, what) in todo.into_iter().filter(|t| t.1 == car && now < t.0 + WAITS) {
            if let Do::Mirrors(how) = what {
                held.retain(|h| h.0 != car);
                held.extend(how.filter(|_| on.mirrors().is_some()).map(|folded| (car, folded)));
            }
            if let Do::Wipers(how) = what {
                wipes.retain(|w| w.0 != car);
                wipes.extend(how.filter(|_| on.wipers().is_some()).map(|on| (car, on)));
                wipe(&mut wipes);
            }
            if let Do::Lock(yes) = what {
                on.wish(&mut wish, yes, now);
            }
            on.act(what);
        }
    }
    if let Some(mut w) = *wish {
        let on = On { title: &title, base, vehicle: w.car.0, handle: w.car.1 };
        let player = match inside {
            Some(c) if c == w.car => Player::Inside,
            Some(_) => Player::InAnother,
            None => Player::OnFoot(far_from(base, w.car.0)),
        };
        // (Its lock cannot be read: no longer ours to set.)
        let then = on.lock_now().map_or(Then::End(None), |value| w.next(now, value, player, car == Some(w.car)));
        *wish = Some(w).filter(|_| !matches!(then, Then::End(_)));
        if then != Then::Nothing {
            tracing::info!(?then, ?player, "car functions: our lock");
        }
        if let Then::Set(to) | Then::End(Some(to)) = then {
            on.set_lock(to);
        }
    }
    for &((vehicle, handle), folded) in held.iter() {
        On { title: &title, base, vehicle, handle }.hold(folded);
    }
    let state = car.map(|car| {
        let how = |all: &[(Car, bool)]| all.iter().find(|h| h.0 == car).map(|h| h.1);
        (car, On { title: &title, base, vehicle: car.0, handle: car.1 }.state(how(&held), how(&wipes), now))
    });
    drop(title);
    drop((held, wipes, wish));
    *lock(&NOW) = state.map(|(car, state)| (now, car, state));
}

/// A glass that opens.
struct Window {
    open: bool,
}

/// A car that is there, the title's lock held.
struct On<'a> {
    title: &'a Title,
    base: usize,
    vehicle: usize,
    handle: u32,
}

/// A light's switch may be told what to do then: nothing.
#[repr(C, align(16))]
struct Nothing([u64; 14]);

impl On<'_> {
    fn of(&self, getter: usize) -> Option<usize> {
        Some(self.title.call1(getter, self.handle as usize)).filter(|&c| c != 0)
    }

    fn lit(&self, lights: usize, name: u32) -> bool {
        // SAFETY: the title's function, of its lights' component.
        unsafe { transmute::<usize, extern "system" fn(usize, u32) -> u8>(self.base + IS_LIT)(lights, name) != 0 }
    }

    fn has_light(&self, lights: usize, name: u32) -> bool {
        let Some((count, list)) = read_u32(lights + 0x6c).zip(pointer(lights + 0x70)) else { return false };
        // SAFETY: the title's function, of the lights' own list.
        unsafe { transmute::<usize, extern "system" fn(u32, usize, u32) -> u8>(self.base + HAS_LIGHT)(count, list, name) != 0 }
    }

    fn switch(&self, how: usize, lights: usize, name: u32, who: u8, on: bool) {
        let nothing = Nothing([0; 14]);
        // SAFETY: as the title's own controls call it: the name and the
        // callback are copied.
        unsafe {
            transmute::<usize, extern "system" fn(usize, *const u32, u8, u8, u32, u32, *const Nothing)>(self.base + how)(lights, &name, who, on.into(), 0, 0, &nothing);
        }
    }

    /// The doors by their number: each its own address, and its joint's.
    fn doors(&self) -> Vec<Option<(usize, usize)>> {
        let mut doors = Vec::new();
        let Some(all) = self.of(DOORS_OF) else { return doors };
        let Some((count, list)) = read_u32(all + 0x24).filter(|n| (1..=16).contains(n)).zip(pointer(all + 0x30)) else { return doors };
        for at in (0..count as usize).map(|i| list + i * 0xc0) {
            let Some((number, joint)) = read_u32(at + 0x60).filter(|&n| n < 16).zip(pointer(at + 8)) else { continue };
            let number = number as usize;
            if doors.len() <= number {
                doors.resize(number + 1, None);
            }
            doors[number] = Some((at, joint));
        }
        doors
    }

    fn part(&self, name: u32) -> Option<usize> {
        // SAFETY: the title's function, by a vehicle's handle.
        let part = unsafe { transmute::<usize, extern "system" fn(u32, u32) -> usize>(self.base + PART_OF)(self.handle, name) };
        Some(part).filter(|&p| p != 0)
    }

    /// The part whose bone has that name.
    fn bone(&self, name: u32) -> Option<usize> {
        let parts = self.of(PARTS_OF)?;
        // SAFETY: the title's functions, as at 0xfc5284: the vehicle's parts, and
        // one of them.
        unsafe {
            let part = Some(transmute::<usize, extern "system" fn(usize, u32) -> usize>(self.base + NAMED)(parts, name)).filter(|&p| p != 0)?;
            let is = pointer(pointer(part)? + 0x40)?;
            (transmute::<usize, extern "system" fn(usize, u32) -> u8>(is)(part, MOVING) != 0).then_some(part)
        }
    }

    fn windows(&self) -> Vec<Option<Window>> {
        let has = || pointer(pointer(pointer(self.vehicle + 0x20)? + 0xf8)?);
        let Some((doors, glasses)) = self.of(DOORS_OF).zip(has()) else { return Vec::new() };
        let is = |at: usize| read::<1>(at).is_some_and(|b| b[0] != 0);
        let all: [_; 6] = std::array::from_fn(|i| {
            let id = GLASS as usize + i;
            read(glasses + id * 2).map(i16::from_le_bytes).filter(|&g| g >= 0)?;
            let slides = is(doors + 0x52a - id);
            let smashed = is(doors + 0x51e - id);
            let open = if slides {
                let part = self.part(read_u32(self.base + SLIDING + i * 4)?)?;
                float(part + 0xfc)? > AJAR
            } else {
                is(doors + 0x4c0 + 0x5e - id)
            };
            Some((slides, open || smashed))
        });
        opening(all)
    }

    fn mirrors(&self) -> Option<usize> {
        self.bone(MIRRORS)
    }

    fn wipers(&self) -> Option<usize> {
        self.bone(WIPERS).filter(|_| ASKS.load(Ordering::Acquire))
    }

    /// Whether they wipe, the pauses between strokes included.
    fn wiping(&self, held: Option<bool>, engine: Option<bool>, ms: u64) -> Option<bool> {
        let part = self.wipers()?;
        let moves = float(part + 0xf4)? != float(part + 0xfc)?;
        let car = (self.vehicle, self.handle);
        let mut swept = lock(&SWEPT);
        if moves {
            *swept = Some((car, ms));
        }
        let last = swept.filter(|s| s.0 == car).map(|s| s.1);
        Some(wiping(moves, last, held, engine, ms))
    }

    /// Moves the mirrors if the title wants them otherwise.
    fn hold(&self, folded: bool) {
        let aim = if folded { 1.0 } else { 0.0 };
        let Some(part) = self.mirrors().filter(|&p| float(p + 0xf4).is_some_and(|now| now != aim)) else { return };
        // SAFETY: the title's functions, of its own part, as at 0xfc535f.
        unsafe {
            if transmute::<usize, extern "system" fn(usize, u8) -> u8>(self.base + MOVES)(part, 1) != 0 {
                let moves = transmute::<usize, extern "system" fn(usize, f32, f32)>(self.base + MOVE);
                moves(part, aim, 1.0);
                if let Some(out) = self.bone(MIRRORS_OUT) {
                    moves(out, 1.0 - aim, 1.0);
                }
            }
        }
    }

    /// 0: up, 2: down, others between (0x453f9b0); 5 and 6 are up and down
    /// for good.
    fn roof(&self) -> Option<&'static str> {
        let model = pointer(self.vehicle + 0x20)?;
        self.of(CONTROLS_OF)?;
        // SAFETY: the title's functions, of the vehicle's model and handle.
        let state = unsafe {
            if transmute::<usize, extern "system" fn(usize) -> u8>(self.base + IS_CONVERTIBLE)(model) == 0 {
                return None;
            }
            transmute::<usize, extern "system" fn(u32, u8) -> u32>(self.base + ROOF_IS)(self.handle, 1)
        };
        roof(state)
    }

    fn lights(&self, lights: usize) -> Option<Lights> {
        let auto = read::<1>(lights + 0x60)?[0] & 7 == 0;
        Some(match () {
            () if auto => Lights::Auto,
            () if self.lit(lights, FULL_BEAM) => Lights::High,
            () if self.lit(lights, HEADLIGHTS) => Lights::Low,
            () => Lights::Off,
        })
    }

    fn lock_now(&self) -> Option<u32> {
        read_u32(self.of(SEATS_OF)? + 0xf4c)
    }

    fn set_lock(&self, to: u32) {
        let Some(seats) = self.of(SEATS_OF) else { return };
        // SAFETY: the title's function, of the seats' component.
        unsafe { transmute::<usize, extern "system" fn(usize, u32, u8, u8)>(self.base + SET_LOCK)(seats, to, 0, 0) };
    }

    /// The program locks or unlocks this car: only ever what we locked, or
    /// what nobody did.
    fn wish(&self, wish: &mut Option<Wish>, yes: bool, ms: u64) {
        let car = (self.vehicle, self.handle);
        // (Another car's ended when the player got into this one.)
        let ours = wish.filter(|w| w.car == car);
        let Some(value) = self.lock_now() else { return };
        match (yes, ours) {
            (true, None) => match Wish::new(car, value, ms) {
                Some(new) => *wish = Some(new),
                None => tracing::info!(value, "car functions: the lock is the game's, and left alone"),
            },
            (false, Some(w)) => {
                *wish = None;
                if let Then::End(Some(to)) = w.end()
                    && value == w.set
                {
                    self.set_lock(to);
                }
            }
            (false, None) if locked(value) => tracing::info!(value, "car functions: the lock is the game's, and left alone"),
            _ => {}
        }
    }

    /// `held`, `wipes`: the mirrors and the wipers, if they are.
    fn state(&self, held: Option<bool>, wipes: Option<bool>, ms: u64) -> State {
        let engine = crate::car::engine(self.base, self.handle);
        let lights = self.of(LIGHTS_OF);
        let light = |name| lights.filter(|&l| self.has_light(l, name)).map(|l| self.lit(l, name));
        let indicators = || {
            let (left, right) = light(LEFT).zip(light(RIGHT))?;
            Some(match () {
                () if self.lit(lights?, HAZARD) || left && right => Indicators::Hazard,
                () if left => Indicators::Left,
                () if right => Indicators::Right,
                () => Indicators::Off,
            })
        };
        let door = |(at, joint): (usize, usize)| {
            let gone = read_u32(at + 0x58)? & 0x4_0000 != 0 || read_u32(joint + 0x18)? & 1 != 0;
            Some((float(joint + 8)?.clamp(0.0, 1.0), gone))
        };
        let siren = lights.filter(|&l| self.has_light(l, SIREN)).and_then(|l| read::<1>(l + 0x60));
        State {
            locked: self.lock_now().map(locked),
            doors: self.doors().into_iter().map(|d| d.and_then(door)).collect(),
            windows: self.windows().into_iter().map(|w| w.map(|w| w.open)).collect(),
            mirrors: self.mirrors().and_then(|p| float(p + 0xfc)).map(|at| (held, at > 0.5)),
            wipers: self.wiping(wipes, engine, ms).map(|now| (wipes, now)),
            roof: self.roof(),
            lights: lights.filter(|&l| self.has_light(l, HEADLIGHTS)).and_then(|l| self.lights(l)),
            indicators: indicators(),
            interior: light(INTERIOR),
            engine,
            siren: siren.map(|mode| mode[0] & 0x38 != 0),
            // (A car need not have the part that sounds until it does.)
            horn: Some(self.of(SOUND_OF).and_then(|s| float(s + 0x5b4)).is_some_and(|loud| loud > 0.5)),
        }
    }

    /// Does it if the car has it.
    fn act(&self, what: Do) {
        let (base, vehicle) = (self.base, self.vehicle);
        match what {
            Do::Door(which, open) => {
                for (id, _) in self.doors().iter().enumerate().filter(|(i, d)| d.is_some() && which.is_none_or(|w| w as usize == *i)) {
                    let id = id as u32;
                    // SAFETY: the title's functions, of a door that is there.
                    unsafe {
                        if open {
                            transmute::<usize, extern "system" fn(usize, u32, u8, u8)>(base + OPEN)(vehicle, id, 0, 0);
                        } else {
                            transmute::<usize, extern "system" fn(usize, u32, u8)>(base + SHUT)(vehicle, id, 0);
                        }
                    }
                }
            }
            Do::Window(which, open) => {
                for (i, _) in self.windows().iter().enumerate().filter(|(i, w)| w.is_some() && which.is_none_or(|n| n as usize == *i)) {
                    // SAFETY: the title's function, of a glass that is there.
                    unsafe { transmute::<usize, extern "system" fn(usize, u8, i32, u8)>(base + ROLL)(vehicle, (!open).into(), i as i32, 0) };
                }
            }
            // (By `wish`.)
            Do::Lock(_) => {}
            // (Held by `hold`, and by `level`.)
            Do::Mirrors(Some(_)) | Do::Wipers(_) => {}
            Do::Mirrors(None) => {
                // SAFETY: the title's function, of a vehicle.
                unsafe { transmute::<usize, extern "system" fn(usize, u8)>(base + BY_LOCK)(vehicle, 0) };
            }
            Do::Roof(down) => {
                let to = match self.roof() {
                    Some("up") if down => ROOF_DOWN,
                    Some("down") if !down => ROOF_UP,
                    _ => return,
                };
                // SAFETY: the title's functions; `roof` saw that the car has
                // its controls' component.
                unsafe { transmute::<usize, extern "system" fn(u32, u8)>(base + to)(self.handle, 0) };
            }
            Do::Lights(how) => {
                let Some(lights) = self.of(LIGHTS_OF).filter(|&l| self.has_light(l, HEADLIGHTS)) else { return };
                let mode = match how {
                    Lights::Auto => 0,
                    Lights::Off => 1,
                    Lights::Low | Lights::High => 2,
                };
                // SAFETY: the title's function, as its own control calls it.
                unsafe { transmute::<usize, extern "system" fn(usize, u8, u32, u32, u32)>(base + HEADLIGHTS_TO)(lights, PLAYER, mode, 0, 0) };
                if how != Lights::Auto {
                    self.switch(SWITCH, lights, FULL_BEAM, PLAYER, how == Lights::High);
                }
            }
            Do::Indicators(how) => {
                let Some(lights) = self.of(LIGHTS_OF).filter(|&l| self.has_light(l, LEFT) && self.has_light(l, RIGHT)) else { return };
                let want = match how {
                    Indicators::Off => None,
                    Indicators::Left => Some(LEFT),
                    Indicators::Right => Some(RIGHT),
                    Indicators::Hazard => Some(HAZARD),
                };
                for name in [HAZARD, LEFT, RIGHT].into_iter().filter(|&n| want != Some(n) && self.lit(lights, n)) {
                    self.switch(SWITCH_OVER, lights, name, SCRIPT, false);
                }
                if let Some(name) = want.filter(|&n| !self.lit(lights, n)) {
                    self.switch(SWITCH_OVER, lights, name, SCRIPT, true);
                }
            }
            Do::Interior(on) => {
                if self.of(LIGHTS_OF).is_some_and(|l| self.has_light(l, INTERIOR)) {
                    // SAFETY: the title's function, of a vehicle.
                    unsafe { transmute::<usize, extern "system" fn(usize, u8)>(base + INTERIOR_TO)(vehicle, on.into()) };
                }
            }
            Do::Engine(on) => {
                if self.of(ENGINE_OF).is_some() {
                    // SAFETY: as SET_VEHICLE_ENGINE_ON calls it.
                    unsafe { transmute::<usize, extern "system" fn(usize, u8, u8, f32, u8)>(base + ENGINE_TO)(vehicle, on.into(), 0, -1.0, 0) };
                }
            }
            Do::Siren(on) => {
                if self.of(LIGHTS_OF).is_some_and(|l| self.has_light(l, SIREN)) {
                    // SAFETY: the title's function, of a vehicle.
                    unsafe { transmute::<usize, extern "system" fn(usize, u32)>(base + SIREN_TO)(vehicle, on.into()) };
                }
            }
            Do::Horn(on) => {
                if self.of(SOUND_OF).is_none() {
                    return;
                }
                // SAFETY: the title's functions, of a vehicle, as its script
                // commands call them.
                unsafe {
                    if on {
                        transmute::<usize, extern "system" fn(usize, u32, i32)>(base + HORN_ON)(vehicle, 0, BLOWS);
                    } else {
                        transmute::<usize, extern "system" fn(usize, u32)>(base + HORN_OFF)(vehicle, 0);
                    }
                }
            }
        }
    }
}

fn float(at: usize) -> Option<f32> {
    read(at).map(f32::from_le_bytes).filter(|v| v.is_finite())
}

/// `last`: when they were last seen to move. Off or without an engine they do
/// not pause, they rest.
fn wiping(moves: bool, last: Option<u64>, held: Option<bool>, engine: Option<bool>, ms: u64) -> bool {
    moves || held != Some(false) && engine != Some(false) && last.is_some_and(|last| ms < last + PAUSE)
}

fn locked(number: u32) -> bool {
    number < 32 && LOCKED >> number & 1 != 0
}

fn roof(state: u32) -> Option<&'static str> {
    match state {
        0 | 5 => Some("up"),
        2 | 6 => Some("down"),
        1 | 3 | 4 => Some("moving"),
        _ => None,
    }
}

/// The glasses there are, each whether it slides and is open: where some
/// slide, the others are fixed.
fn opening(all: [Option<(bool, bool)>; 6]) -> Vec<Option<Window>> {
    let slide = all.iter().flatten().any(|w| w.0);
    let mut windows: Vec<_> = all.iter().map(|w| w.filter(|w| w.0 || !slide).map(|w| Window { open: w.1 })).collect();
    windows.truncate(windows.iter().rposition(Option::is_some).map_or(0, |i| i + 1));
    windows
}

/// `message` with `"fn":{...}`, if anything is known of the car.
pub(crate) fn with_fn(message: String, told: Option<&str>) -> String {
    match (told, message.strip_prefix('{')) {
        (Some(told), Some(rest)) => format!("{{\"fn\":{told},{rest}"),
        _ => message,
    }
}

/// The car as the message has it: `{"locked":false,"doors":[0.00,null],...}`.
pub(crate) fn told(car: Car) -> Option<String> {
    if BASE.load(Ordering::Acquire) == 0 {
        return None;
    }
    // (Asked for more often than there is anything new.)
    static MADE: Mutex<Option<(u64, Car, Option<String>)>> = Mutex::new(None);
    let now = lock(&NOW);
    let (at, _, state) = now.as_ref().filter(|n| n.1 == car && ms() < n.0 + COUNTS)?;
    let mut made = lock(&MADE);
    if let Some((_, _, text)) = made.as_ref().filter(|m| (m.0, m.1) == (*at, car)) {
        return text.clone();
    }
    let text = object(state);
    log(car.1, state, &text);
    *made = Some((*at, car, text.clone()));
    text
}

fn object(state: &State) -> Option<String> {
    let mut all = Vec::new();
    let mut put = |name: &str, value: Option<String>| all.extend(value.map(|v| format!("\"{name}\":{v}")));
    let word = |w: &str| format!("\"{w}\"");
    let flag = |v: Option<bool>| v.map(|v| v.to_string());
    fn list<T>(all: &[Option<T>], one: impl Fn(&T) -> String) -> Option<String> {
        all.iter().any(Option::is_some).then(|| {
            let all: Vec<_> = all.iter().map(|v| v.as_ref().map_or_else(|| "null".to_owned(), &one)).collect();
            format!("[{}]", all.join(","))
        })
    }
    put("locked", flag(state.locked));
    put("doors", list(&state.doors, |d| format!("{:.2}", d.0)));
    put("gone", list(&state.doors, |d| d.1.to_string()));
    put("windows", list(&state.windows, bool::to_string));
    put("mirrors", state.mirrors.map(|m| word(m.0.map_or("auto", |folded| if folded { "folded" } else { "open" }))));
    put("mirrorsFolded", flag(state.mirrors.map(|m| m.1)));
    put("wipers", state.wipers.map(|w| word(w.0.map_or("auto", |on| if on { "on" } else { "off" }))));
    put("wiping", flag(state.wipers.map(|w| w.1)));
    put("roof", state.roof.map(word));
    put("lights", state.lights.map(|l| word(name_of(&Lights::ALL, l))));
    put("ind", state.indicators.map(|i| word(name_of(&Indicators::ALL, i))));
    put("interior", flag(state.interior));
    put("engine", flag(state.engine));
    put("siren", flag(state.siren));
    put("horn", flag(state.horn));
    (!all.is_empty()).then(|| format!("{{{}}}", all.join(",")))
}

/// In the log when the car or anything but how far a door is changes.
fn log(handle: u32, state: &State, text: &Option<String>) {
    static SAID: Mutex<Option<(u32, State)>> = Mutex::new(None);
    if !tracing::enabled!(tracing::Level::INFO) {
        return;
    }
    let mut state = state.clone();
    for door in state.doors.iter_mut().flatten() {
        door.0 = f32::from(u8::from(door.0 > AJAR));
    }
    let new = Some((handle, state));
    let mut said = lock(&SAID);
    if *said != new {
        tracing::info!(car = text.as_deref().unwrap_or("nothing"), "car functions");
        *said = new;
    }
}

/// The longest there can be, for the message's length.
#[cfg(test)]
pub(crate) fn longest_for_test() -> String {
    let state = State {
        locked: Some(false),
        doors: vec![Some((0.0, false)); 8],
        windows: vec![Some(false); 6],
        mirrors: Some((Some(true), false)),
        wipers: Some((None, false)),
        roof: Some("moving"),
        lights: Some(Lights::High),
        indicators: Some(Indicators::Hazard),
        interior: Some(false),
        engine: Some(false),
        siren: Some(false),
        horn: Some(false),
    };
    object(&state).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_known_is_told_and_nothing_else() {
        assert_eq!(object(&State::default()), None);
        let state = State {
            locked: Some(true),
            doors: vec![Some((0.0, false)), None, Some((0.456, true))],
            windows: vec![Some(true), Some(false)],
            mirrors: Some((None, true)),
            roof: roof(1),
            lights: Some(Lights::Auto),
            indicators: Some(Indicators::Hazard),
            engine: Some(true),
            ..State::default()
        };
        assert_eq!(
            object(&state).unwrap(),
            r#"{"locked":true,"doors":[0.00,null,0.46],"gone":[false,null,true],"windows":[true,false],"mirrors":"auto","mirrorsFolded":true,"roof":"moving","lights":"auto","ind":"hazard","engine":true}"#
        );
        let held = |how| object(&State { mirrors: Some((Some(how), false)), ..State::default() }).unwrap();
        assert_eq!(held(true), r#"{"mirrors":"folded","mirrorsFolded":false}"#);
        assert_eq!(held(false), r#"{"mirrors":"open","mirrorsFolded":false}"#);
        let wipers = |how, now| object(&State { wipers: Some((how, now)), ..State::default() }).unwrap();
        assert_eq!(wipers(None, true), r#"{"wipers":"auto","wiping":true}"#);
        assert_eq!(wipers(Some(true), true), r#"{"wipers":"on","wiping":true}"#);
        assert_eq!(wipers(Some(false), false), r#"{"wipers":"off","wiping":false}"#);
        assert_eq!(with_fn(r#"{"v":1}"#.into(), Some("{}")), r#"{"fn":{},"v":1}"#);
        assert_eq!(with_fn(r#"{"v":1}"#.into(), None), r#"{"v":1}"#);
    }

    #[test]
    fn commands_are_read_and_wrong_ones_are_not() {
        let one = |t: &str| command(&t.split(',').map(str::trim).collect::<Vec<_>>());
        for (text, what) in [
            (r#""door", 0, true"#, Do::Door(Some(0), true)),
            (r#""door",-1,false"#, Do::Door(None, false)),
            (r#""window",3,true"#, Do::Window(Some(3), true)),
            (r#""lock",true"#, Do::Lock(true)),
            (r#""mirrors","auto""#, Do::Mirrors(None)),
            (r#""mirrors","folded""#, Do::Mirrors(Some(true))),
            (r#""mirrors","open""#, Do::Mirrors(Some(false))),
            (r#""wipers","auto""#, Do::Wipers(None)),
            (r#""wipers","on""#, Do::Wipers(Some(true))),
            (r#""wipers","off""#, Do::Wipers(Some(false))),
            (r#""roof",true"#, Do::Roof(true)),
            (r#""lights","high""#, Do::Lights(Lights::High)),
            (r#""ind","hazard""#, Do::Indicators(Indicators::Hazard)),
            (r#""interior",false"#, Do::Interior(false)),
            (r#""engine",false"#, Do::Engine(false)),
            (r#""siren",true"#, Do::Siren(true)),
            (r#""horn",true"#, Do::Horn(true)),
        ] {
            assert_eq!(one(text), Some(what), "{text}");
        }
        for wrong in ["", r#""door",16,true"#, r#""door",-2,true"#, r#""door",0"#, r#""door",0,1"#, r#""lock","true""#, r#""lights","dim""#, r#""wipers",true"#, r#""wipers","fast""#, r#""fly",true"#, "lock,true"] {
            assert_eq!(one(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_command_is_done_once_in_order_and_never_the_first_messages() {
        let mut last = None;
        let first = r#"{"n":5,"cmds":[[4,"lock",true],[5,"lock",false]]}"#;
        assert_eq!((commands(first, &mut last), last), (vec![], Some(5)));
        assert_eq!(commands(first, &mut last), []);
        let more = r#"{"n": 8, "cmds": [ [5,"lock",false], [6,"door",0,true], [7,"fly",1], [8,"window",-1,false] ] }"#;
        assert_eq!((commands(more, &mut last), last), (vec![Do::Door(Some(0), true), Do::Window(None, false)], Some(8)));
        assert_eq!(commands(more, &mut last), []);
        // Not in order, twice the same, and above what was announced.
        let odd = r#"{"n":10,"cmds":[[10,"lock",true],[9,"lock",false],[10,"lock",false],[11,"lock",false]]}"#;
        assert_eq!(commands(odd, &mut last), [Do::Lock(true)]);
        // It began anew.
        assert_eq!((commands(r#"{"n":1,"cmds":[[1,"lock",true]]}"#, &mut last), last), (vec![], Some(1)));
        // The last eight only.
        let many: Vec<_> = (2..=13).map(|n| format!("[{n},\"door\",{n},true]")).collect();
        let done = commands(&format!("{{\"n\":13,\"cmds\":[{}]}}", many.join(",")), &mut last);
        assert_eq!((done.len(), done[0], done[7]), (8, Do::Door(Some(6), true), Do::Door(Some(13), true)));
        for broken in ["", "{}", r#"{"n":"x"}"#, r#"{"cmds":[[99,"lock",true]]}"#] {
            assert_eq!((commands(broken, &mut last), last), (vec![], Some(13)), "{broken}");
        }
        for broken in [r#"{"n":14}"#, r#"{"n":15,"cmds":[[15,"lock",true"#, r#"{"n":16,"cmds":7}"#] {
            assert_eq!(commands(broken, &mut last), [], "{broken}");
        }
    }

    #[test]
    fn the_cars_part_is_taken_out_of_the_settings() {
        let text = r#"{"vehicle":{"n":9,"cmds":[[9,"mirrors","}{"]]},"radio":"next","n":3}"#;
        let (rest, vehicle) = apart(text);
        assert_eq!(rest, r#"{"vehicle":0,"radio":"next","n":3}"#);
        assert_eq!(vehicle, Some(r#"{"n":9,"cmds":[[9,"mirrors","}{"]]}"#));
        for none in [r#"{"n":3}"#, r#"{"vehicle":null,"n":3}"#, r#"{"vehicle":{"n":3"#, ""] {
            assert_eq!(apart(none), (none.to_owned(), None));
        }
    }

    #[test]
    fn fixed_glass_is_no_window_where_others_slide() {
        let open = |all| opening(all).iter().map(|w| w.as_ref().map(|w| w.open)).collect::<Vec<_>>();
        let (up, down, fixed) = (Some((true, false)), Some((true, true)), Some((false, false)));
        assert_eq!(open([up, down, fixed, fixed, None, None]), [Some(false), Some(true)]);
        assert_eq!(open([fixed, None, fixed, None, None, None]), [Some(false), None, Some(false)]);
        assert_eq!(open([None; 6]), []);
    }

    #[test]
    fn wipers_have_the_weathers_rain_or_the_players() {
        const PAST: u64 = 1 << 32;
        let bits = |v: f32| u64::from(v.to_bits());
        for (rain, broken) in [(0.0, false), (0.3, true), (1.0, false)] {
            assert_eq!(rained(None, rain, broken), bits(rain));
            assert_eq!(rained(Some(false), rain, broken), 0);
        }
        assert_eq!([0.0, 0.3, 0.9].map(|r| rained(Some(true), r, false)), [0.5, 0.5, 0.9].map(|r| bits(r) | PAST));
        // The title keeps them at rest behind a broken windscreen.
        assert_eq!(rained(Some(true), 0.0, true), bits(0.5));
    }

    #[test]
    fn pauses_between_strokes_count_as_wiping() {
        let at = |ms, held, engine| wiping(false, Some(1000), held, engine, ms);
        assert!(wiping(true, None, Some(false), Some(false), 0));
        assert!(at(2200, None, Some(true)) && at(2200, Some(true), None));
        assert!(!at(2300, None, Some(true)) && !at(1100, Some(false), Some(true)) && !at(1100, None, Some(false)));
        assert!(!wiping(false, None, None, Some(true), 5000));
    }

    /// Runs the code that is put into the title, in a function with the
    /// registers and the stack of the title's, and leaves by both its ways.
    #[test]
    fn the_title_gets_each_cars_own_rain() {
        // A made-up vehicle and "image": the level, and the two places after.
        #[repr(align(16))]
        struct Vehicle([u8; 0xa0]);
        let car = |handle: u32| {
            let mut v = Box::new(Vehicle([0; 0xa0]));
            v.0[HANDLE..].copy_from_slice(&handle.to_le_bytes());
            v
        };
        // push rbx; push rbp; sub rsp,0x38; vmovaps [rsp+0x20],xmm6;
        // mov rbx,rcx; mov ebp,edx; the eight bytes to replace; and at both
        // places: vmovd eax,xmm6; [or eax,0x80000000]; vmovaps xmm6,[rsp+0x20];
        // add rsp,0x38; pop rbp; pop rbx; ret
        let start = [0x53, 0x55, 0x48, 0x83, 0xec, 0x38, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x20, 0x48, 0x89, 0xcb, 0x89, 0xd5];
        let end = [0xc5, 0xf8, 0x28, 0x74, 0x24, 0x20, 0x48, 0x83, 0xc4, 0x38, 0x5d, 0x5b, 0xc3];
        let size = RAIN + 0x1000;
        // SAFETY: memory of our own, only some pages of which are used.
        let base = unsafe {
            use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_READWRITE, VirtualAlloc};
            let base = VirtualAlloc(std::ptr::null(), size, MEM_RESERVE, PAGE_READWRITE) as usize;
            assert_ne!(base, 0);
            for (at, how) in [(RAIN_READ & !0xfff, PAGE_EXECUTE_READWRITE), (RAIN & !0xfff, PAGE_READWRITE)] {
                assert!(!VirtualAlloc((base + at) as _, 0x1000, MEM_COMMIT, how).is_null());
            }
            base
        };
        let put = |at: usize, code: &[u8]| {
            // SAFETY: the pages made above.
            unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), (base + at) as *mut u8, code.len()) }
        };
        put(RAIN_READ - start.len(), &start);
        put(RAIN_READ, &RAIN_CODE);
        put(RAIN_KNOWN, &[&[0xc5, 0xf9, 0x7e, 0xf0][..], &end].concat());
        put(RAINED_ON, &[&[0xc5, 0xf9, 0x7e, 0xf0, 0x0d, 0, 0, 0, 0x80][..], &end].concat());
        put(RAIN, &0.25f32.to_le_bytes());
        // SAFETY: the function above.
        let run: extern "system" fn(*const Vehicle, u32) -> u32 = unsafe { transmute(base + RAIN_READ - start.len()) };
        let (ours, other) = (car(0x0104_0007), car(0x0104_0008));
        let rain = |v: &Vehicle, broken| {
            let bits = run(v, broken);
            (f32::from_bits(bits & 0x7fff_ffff), bits >> 31 != 0)
        };
        assert_eq!(rain(&ours, 0), (0.25, false));
        // SAFETY: our own code, not running.
        unsafe { callhook::jump_out(base + RAIN_READ, &RAIN_CODE, &asks(base)) }.unwrap();
        assert_eq!([rain(&ours, 0), rain(&other, 0)], [(0.25, false); 2]);
        let mut held = vec![((1, 0x0104_0007), true)];
        wipe(&mut held);
        assert_eq!([rain(&ours, 0), rain(&ours, 1), rain(&other, 0)], [(0.5, true), (0.5, false), (0.25, false)]);
        held[0].1 = false;
        wipe(&mut held);
        assert_eq!([rain(&ours, 0), rain(&other, 0)], [(0.0, false), (0.25, false)]);
        // The oldest gives way.
        held.extend((0..8).map(|n| ((1, 100 + n), true)));
        wipe(&mut held);
        assert_eq!((held.len(), rain(&ours, 0)), (WIPED, (0.25, false)));
        wipe(&mut Vec::new());
        assert!(WIPE.iter().all(|w| w.load(Ordering::Relaxed) == 0));
    }

    /// Metres to the square of them.
    fn foot(far: f32) -> Player {
        Player::OnFoot(Some(far * far))
    }

    #[test]
    fn a_car_we_locked_opens_for_its_owner_and_locks_behind_them() {
        let mut w = Wish::new((1, 2), 1, 10_000).unwrap();
        let mut value = 1;
        let mut step = |ms, player| {
            let then = w.next(ms, value, player, true);
            if let Then::Set(to) = then {
                value = to;
            }
            then
        };
        // Asked for from inside: at once, and it stays.
        assert_eq!(step(10_000, Player::Inside), Then::Set(2));
        assert_eq!(step(10_100, Player::Inside), Then::Nothing);
        // Out counts as near, wherever that is.
        assert_eq!(step(20_000, foot(30.0)), Then::Set(1));
        assert_eq!([step(20_100, foot(1.0)), step(20_200, foot(19.0))], [Then::Nothing; 2]);
        assert_eq!(step(20_300, foot(20.5)), Then::Set(2));
        // No flicker between the two, open again when near.
        assert_eq!([step(20_400, foot(19.0)), step(20_500, foot(15.5)), step(20_600, foot(40.0))], [Then::Nothing; 3]);
        assert_eq!(step(20_700, foot(14.5)), Then::Set(1));
        assert_eq!([step(20_800, foot(15.5)), step(20_900, foot(19.5))], [Then::Nothing; 2]);
        // A distance not known is near.
        assert_eq!([step(21_000, foot(25.0)), step(21_100, Player::OnFoot(None)), step(21_200, Player::OnFoot(None))], [Then::Set(2), Then::Set(1), Then::Nothing]);
        // In again: once the door is shut.
        assert_eq!([step(22_000, Player::Inside), step(24_900, Player::Inside), step(25_000, Player::Inside)], [Then::Nothing, Then::Nothing, Then::Set(2)]);
    }

    #[test]
    fn our_lock_ends_with_the_car_as_it_was_and_the_titles_is_left_alone() {
        for value in 2..=20 {
            assert_eq!(Wish::new((1, 2), value, 0), None);
        }
        let far = Wish { set: 2, inside: None, ..Wish::new((1, 2), 0, 0).unwrap() };
        // Another car; the title changed it; both.
        assert_eq!(far.clone().next(0, 2, Player::InAnother, true), Then::End(Some(0)));
        for value in [0, 1, 7, 10] {
            assert_eq!(far.clone().next(0, value, foot(50.0), true), Then::End(None));
            assert_eq!(far.clone().next(0, value, Player::InAnother, true), Then::End(None));
        }
        let near = Wish { set: 0, ..far };
        assert_eq!(near.clone().next(0, 0, Player::InAnother, true), Then::End(None));
        // The program gone for a moment, and for good.
        let mut w = far;
        assert_eq!([w.next(1000, 2, foot(50.0), false), w.next(5900, 2, foot(50.0), false), w.next(5950, 2, foot(50.0), true)], [Then::Nothing; 3]);
        assert_eq!([w.next(6000, 2, foot(50.0), false), w.next(11_000, 2, foot(50.0), false)], [Then::Nothing, Then::End(Some(0))]);
    }

    #[test]
    fn locks_and_roofs_as_the_title_has_them() {
        let all: Vec<_> = (0..40).filter(|&n| locked(n)).collect();
        assert_eq!(all, [2, 5, 7, 8, 10, 20]);
        assert_eq!([0, 1, 2, 3, 4, 5, 6, 7].map(roof), [Some("up"), Some("moving"), Some("down"), Some("moving"), Some("moving"), Some("up"), Some("down"), None]);
    }
}
