//! The radio of the player's car, for the car screen program's "now playing":
//! whether it is on, its station and what plays, and the program's commands
//! for it. The car is the one the player is in, or the last one with a car
//! screen (`crate::car`). Needs no mod; build 1.0.2.1 only.
//! `LARP_CAR_SCREEN_RADIO=0` leaves it alone.
//!
//! All of it runs once a frame at the title's camera handoff ([`frame`]), with
//! the lock held that the title's own script commands hold ([`LOCK`]), and
//! only calls what those commands and its radio controls call:
//! - The stations' manager ([`RADIO`]): its stations at 0x40 (their number at
//!   0x840). Its keys at 0xfa0 and 0xfa8 give the player's own portable radio
//!   (0x4fd45b0), which is another one than the car's and left alone here.
//! - [`CAR_RADIO`] gives a vehicle's radio, as 0x4fd4560 has it for the last
//!   vehicle of the player.
//! - A radio: on at 0x3d7, its station at 0x1c0. A station: its settings at
//!   0x360, their flags at 1 and the station's id at 8 (0x55abf30 finds a
//!   station by it).
//! - What plays ([`TRACK_OF`]) has a number ([`TEXT_ID`]; 0 and 1 are none):
//!   the texts `<number>S` and `<number>A` are its title and artist, as in
//!   the script commands at 0x4c0bc70 and 0x4c0bda0.
//! - On and off are the request ([`BLANK`], [`REQUEST`]) of the car's radio
//!   button (0x36a7920), another station that of 0x36a7860 ([`ASK_FOR`],
//!   [`SEND`]). There is no "previous": [`Title::other`] looks for the station
//!   as the title's 0x2433a50 looks for the next.

use std::ffi::CString;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::car::read_into;
use crate::carsound;
use crate::vehicle::{ENTITY_TYPE_VEHICLE, ptr_ok};

const RADIO: usize = 0x0ab5_cdf8;
const LOCK: usize = 0x0aad_44e0;
const ENTER: usize = 0x0000_4b40;
const LEAVE: usize = 0x04d9_dab0;
const CAR_RADIO: usize = 0x04fd_45c0;
const TRACK_OF: usize = 0x0510_3000;
const TEXT_ID: usize = 0x0246_2c30;
const HASH: usize = 0x04fc_2180;
const TEXT: usize = 0x010f_bf80;
const BLANK: usize = 0x014e_4890;
const REQUEST: usize = 0x014e_4fc0;
const ASK_FOR: usize = 0x0017_7370;
const SEND: usize = 0x0173_bd90;

/// The code the places above were read from.
const SITES: [(usize, &[u8]); 15] = [
    (ENTER, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53]),
    (LEAVE, &[0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75, 0x2a]),
    (CAR_RADIO, &[0x48, 0x83, 0xec, 0x28, 0x48, 0x85, 0xc9, 0x74, 0x3e, 0x8b, 0x89, 0x9c, 0, 0, 0, 0xe8]),
    (TRACK_OF, &[0xe9, 0x2b, 0, 0, 0]),
    (TEXT_ID, &[0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x01, 0x48, 0x89, 0xce, 0xff, 0x90, 0x88]),
    (HASH, &[0x89, 0xc8, 0x48, 0x8b, 0x0d, 0x8f, 0xcb, 0xa3, 0x04]),
    (TEXT, &[0x48, 0x83, 0xec, 0x28, 0x41, 0x89, 0xd0, 0x89, 0xca]),
    // The car's radio button and its request; the menu's "next station",
    // which takes the manager from RADIO; the first script command, LOCK.
    (0x036a_7920, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x68, 0x48, 0x8b, 0x0d, 0xcb, 0x54, 0x4b, 0x07, 0xb2, 0x01, 0xe8]),
    (BLANK, &[0xc5, 0xf8, 0x28, 0x0d, 0x98, 0x73, 0xc7, 0x04, 0xc5, 0xf8, 0x57, 0xc0]),
    (REQUEST, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x08]),
    (0x036a_7a10, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x68, 0x48, 0x8b, 0x3d, 0xdb, 0x53, 0x4b, 0x07]),
    (0x04bf_459f, &[0x48, 0x8d, 0x3d, 0x3a, 0xff, 0xed, 0x05]),
    (ASK_FOR, &[0x48, 0x89, 0xc8, 0x48, 0x89, 0x11, 0xc7, 0x41, 0x08]),
    (SEND, &[0x48, 0x83, 0xec, 0x38, 0x4c, 0x8b, 0x4a, 0x10]),
    (0x0243_3a50, &[0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce]),
];

/// Between two looks at the radio, in ms; a command is done at once.
const EVERY: u64 = 100;
/// The most stations looked through, and bytes of a text taken.
const STATIONS: usize = 256;
const LONG: usize = 160;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Radio {
    pub on: bool,
    /// The station, 0 if it is not known.
    pub id: u32,
    /// As the title shows them; empty where it has no text.
    pub station: String,
    pub title: String,
    pub artist: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Ask {
    Next = 1,
    Previous,
    Off,
    On,
}

impl Ask {
    fn named(name: &str) -> Option<Self> {
        match name {
            "next" => Some(Self::Next),
            "previous" => Some(Self::Previous),
            "off" => Some(Self::Off),
            "on" => Some(Self::On),
            _ => None,
        }
    }
}

/// The player's car, as `crate::car` found it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Place {
    /// The vehicle's address and handle.
    pub car: Option<(usize, u32)>,
    pub inside: bool,
    /// The car can play the car screen's sound: it has a screen, its engine
    /// runs, and the player hears it.
    pub usable: bool,
}

/// The image, 0 while the radio is left alone.
static BASE: AtomicUsize = AtomicUsize::new(0);
static ASKED: AtomicU8 = AtomicU8::new(0);
/// The phone plays, says the program.
static PLAYING: AtomicBool = AtomicBool::new(false);
static NOW: Mutex<Option<Radio>> = Mutex::new(None);
/// Where the player is, and since when ([`carsound::ms`]).
static PLACE: Mutex<(Place, u64)> = Mutex::new((Place { car: None, inside: false, usable: false }, 0));

fn now() -> std::sync::MutexGuard<'static, Option<Radio>> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn place() -> std::sync::MutexGuard<'static, (Place, u64)> {
    PLACE.lock().unwrap_or_else(|e| e.into_inner())
}

/// `base`: where build 1.0.2.1 is mapped.
pub(crate) fn install(base: usize) -> bool {
    if std::env::var("LARP_CAR_SCREEN_RADIO").as_deref().map(str::trim) == Ok("0") {
        return false;
    }
    let other = SITES.iter().find(|(rva, code)| {
        let mut there = [0u8; 16];
        !(read_into(base + rva, &mut there[..code.len()]) && crate::hands::same(base + rva, &there[..code.len()], code))
    });
    if let Some((rva, _)) = other {
        tracing::warn!("car radio: unexpected code at title+{rva:#x}: the car screen does not show the game's radio");
        return false;
    }
    BASE.store(base, Ordering::Release);
    crate::ondemand::install(base);
    true
}

/// The radio of the player's car; none if it is not known.
pub(crate) fn state() -> Option<Radio> {
    (BASE.load(Ordering::Relaxed) != 0).then(|| now().clone()).flatten()
}

/// Where the player is now (`crate::car`).
pub(crate) fn at(new: Place) {
    carsound::usable(new.usable);
    let mut old = place();
    if old.0 == new {
        return;
    }
    if old.0.car != new.car {
        ASKED.store(0, Ordering::Relaxed);
        *now() = None;
        crate::ondemand::forget();
    }
    *old = (new, carsound::ms());
}

/// Whether the phone plays, says the program.
pub(crate) fn playing(yes: bool) {
    if PLAYING.swap(yes, Ordering::Relaxed) != yes {
        tracing::info!(playing = yes, "car radio: the phone");
    }
}

/// A command of the program, for the next frame; the last one counts.
pub(crate) fn ask(name: &str) {
    let there = place().0;
    if there.car.is_some() && there.inside && crate::ondemand::ask(name) {
        return;
    }
    // (On foot the radio is only ever silenced.)
    let Some(ask) = Ask::named(name).filter(|&a| there.car.is_some() && (there.inside || a == Ask::Off)) else { return };
    tracing::info!(?ask, "car radio: asked for by the car screen");
    ASKED.store(ask as u8, Ordering::Release);
}

fn asked() -> Option<Ask> {
    let asked = ASKED.swap(0, Ordering::Acquire);
    [Ask::Next, Ask::Previous, Ask::Off, Ask::On].into_iter().find(|&a| a as u8 == asked)
}

/// What the frame finds: the car's radio, and what is wanted of it.
#[derive(Clone, Copy, Debug, Default)]
struct Found {
    ms: u64,
    /// The radio's address, whether it is on, and its station.
    emitter: usize,
    on: bool,
    station: usize,
    ask: Option<Ask>,
    /// The phone plays (`playing`); its sound comes for the car's radio to
    /// play (`carsound::wants`), and the car can (`Place`).
    playing: bool,
    wants: bool,
    usable: bool,
    /// The title took ours (`carsound::taken`), once the radio ran.
    taken: bool,
    /// The player is in the car, and since when they are where they are: the
    /// title itself switches a radio when they get in or out or the engine
    /// starts.
    inside: bool,
    moved: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Do {
    Nothing,
    Next,
    Previous,
    On,
    Off,
    /// Off, as the title does not play ours.
    GiveUp,
}

/// The radio running for the car screen's sound (`crate::carsound`): the
/// title's is off for the player and the program, and its station is not
/// heard. Another station, or the radio's own switch, makes it theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Carrier {
    emitter: usize,
    /// 0 until the radio runs.
    station: usize,
    since: u64,
    /// When the radio was first found off again, 0 if it is not.
    off: u64,
    /// How often the title switched it off with the player on the move.
    again: u32,
    /// Switched off, to be let go of when it is.
    ends: bool,
}

/// For the radio to come on or go off, in ms; for the title to play ours;
/// for the car's engine to be found off after its radio; for the title's own
/// switching after the player moved; for the phone to stop after the player
/// picked a station.
const SETTLES: u64 = 2000;
const PLAYS: u64 = 4000;
const ENGINE: u64 = 300;
const MOVES: u64 = 4000;
const PICKED: u64 = 6000;
/// How often a carrier is switched on again.
const AGAIN: u32 = 3;

/// Kept from frame to frame.
#[derive(Clone, Copy, Debug, Default)]
struct Keeper {
    carrier: Option<Carrier>,
    /// No carrier, and nothing of our own accord, before.
    quiet: u64,
    /// The radio, its state and station the last time.
    was: (usize, bool, usize),
    /// When the player last chose the radio, 0 if they did not.
    picked: u64,
    /// Switched off by us and not off yet: it is off for the program.
    silenced: bool,
}

impl Keeper {
    /// What to do with the radio. While there is a carrier, the radio is off
    /// for everybody else.
    fn next(&mut self, f: Found) -> Do {
        let was = std::mem::replace(&mut self.was, (f.emitter, f.on, f.station));
        let settled = f.ms > f.moved + MOVES;
        if self.silenced && (!f.on || f.ms >= self.quiet) {
            self.silenced = false;
        }
        if was.0 != f.emitter {
            self.picked = 0;
        }
        if self.carrier.is_some() {
            return self.carried(f, settled);
        }
        if f.on && f.inside && settled && f.ms >= self.quiet && was.0 == f.emitter && (!was.1 || was.2 != f.station) {
            self.picked = f.ms;
        }
        // The phone and the station are never heard together.
        let late = f.playing && f.on && f.ms >= self.quiet && (self.picked == 0 || f.ms > self.picked + PICKED);
        let act = match f.ask {
            Some(Ask::Next) => Do::Next,
            // (Off, it starts where it was, as with the title's "next".)
            Some(Ask::Previous) => if f.on { Do::Previous } else { Do::Next },
            Some(Ask::On) if !f.on => Do::On,
            // Running already, it goes on for ours.
            Some(Ask::Off) if f.on && f.wants => return self.take(f),
            None if late && f.wants => return self.take(f),
            Some(Ask::Off) if f.on => Do::Off,
            None if late => Do::Off,
            _ => Do::Nothing,
        };
        match act {
            // The title does it a little later.
            Do::Off => (self.quiet, self.picked, self.silenced) = (f.ms + SETTLES, 0, true),
            Do::Nothing if f.wants && !f.on && f.emitter != 0 && f.ms >= self.quiet => {
                self.take(Found { station: 0, ..f });
                return Do::On;
            }
            Do::Nothing => {}
            _ => (self.quiet, self.picked, self.silenced) = (f.ms + SETTLES, f.ms, false),
        }
        act
    }

    fn take(&mut self, f: Found) -> Do {
        self.picked = 0;
        self.silenced = false;
        self.carrier = Some(Carrier { emitter: f.emitter, station: f.station, since: f.ms, off: 0, again: 0, ends: false });
        Do::Nothing
    }

    fn carried(&mut self, f: Found, settled: bool) -> Do {
        // Let go of, unless it is put back.
        let Some(mut c) = self.carrier.take() else { return Do::Nothing };
        let mut end = |then: Do, theirs: bool| {
            self.quiet = f.ms + SETTLES;
            self.picked = if theirs { f.ms } else { 0 };
            self.silenced = !theirs && f.on;
            then
        };
        if f.emitter != c.emitter {
            return end(Do::Nothing, false);
        }
        if c.ends {
            if !f.on || f.ms > c.since + SETTLES {
                return end(Do::Nothing, false);
            }
            self.carrier = Some(c);
            return Do::Nothing;
        }
        // The program or the player wants the title's radio.
        match f.ask {
            Some(Ask::Next) => return end(Do::Next, true),
            Some(Ask::Previous) => return end(if f.on { Do::Previous } else { Do::Next }, true),
            Some(Ask::On) => return end(if f.on { Do::Nothing } else { Do::On }, true),
            _ => {}
        }
        // (Between two songs no sound comes, but the phone plays.)
        let wants = f.wants || f.playing && f.taken;
        if f.on {
            c.off = 0;
            if f.station != 0 && f.station != c.station {
                if c.station != 0 && settled && f.inside {
                    return end(Do::Nothing, true);
                }
                (c.station, c.since) = (f.station, f.ms);
            }
            if !f.usable || !wants {
                self.carrier = Some(Carrier { ends: true, since: f.ms, ..c });
                return Do::Off;
            }
            if !f.taken && f.ms > c.since + PLAYS {
                self.carrier = Some(Carrier { ends: true, since: f.ms, ..c });
                return Do::GiveUp;
            }
        } else if !f.usable || !wants {
            return end(Do::Nothing, false);
        } else if c.station != 0 {
            if c.off == 0 {
                c.off = f.ms;
            } else if f.ms > c.off + ENGINE {
                // Switched by the player, to whom it was off: so it is to be
                // on. The title does it too as they get in or out: ours goes on.
                if settled && f.inside {
                    return end(Do::On, true);
                }
                if c.again >= AGAIN {
                    return end(Do::GiveUp, false);
                }
                (c.again, c.since, c.off) = (c.again + 1, f.ms, f.ms + SETTLES);
                self.carrier = Some(c);
                return Do::On;
            }
        } else if f.ms > c.since + SETTLES {
            return end(Do::GiveUp, false);
        }
        self.carrier = Some(c);
        Do::Nothing
    }
}

static KEEPER: Mutex<Keeper> =
    Mutex::new(Keeper { carrier: None, quiet: 0, was: (0, false, 0), picked: 0, silenced: false });

/// Once a frame, on the title's thread that hands its camera on.
pub fn frame() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    // The car whose radio carried our sound.
    static CARRYING: Mutex<Option<(usize, u32)>> = Mutex::new(None);
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    let mut keeper = KEEPER.lock().unwrap_or_else(|e| e.into_inner());
    let (there, moved) = *place();
    if there.car.is_none() && keeper.carrier.is_none() {
        carsound::station(None);
        return;
    }
    let ms = carsound::ms();
    let wish = crate::ondemand::take().filter(|_| there.inside);
    // (An episode is chosen as the radio itself is.)
    let ask = if matches!(wish, Some(crate::ondemand::Wish::Play(_))) { Some(Ask::On) } else { asked() };
    let asked = ask.is_some() || wish.is_some();
    // (Every frame with a carrier: the station's slot can change.)
    if !asked && keeper.carrier.is_none() && ms < LAST.load(Ordering::Relaxed) + EVERY {
        return;
    }
    LAST.store(ms, Ordering::Relaxed);
    // Nobody sees or hears the screen: the radio is left alone, unread.
    if !asked && keeper.carrier.is_none() && !there.usable {
        *keeper = Keeper { quiet: keeper.quiet, ..Keeper::default() };
        carsound::carry(None);
        carsound::station(None);
        crate::ondemand::forget();
        *now() = None;
        return;
    }
    // SAFETY: SITES says this is the image the places are of; a title's
    // thread, during its frame.
    let title = unsafe { Title::enter(base) };
    let mut carrying = CARRYING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = carrying.filter(|&c| Some(c) != there.car) {
        // Another car: the one before is not left with its station on.
        *carrying = None;
        if let Some(radio) = title.radio_of(old).filter(|&r| Title::runs(r).0) {
            title.switch(radio, None);
        }
        tracing::info!("car radio: another car, the one before is silent");
    }
    let emitter = there.car.and_then(|c| title.radio_of(c)).unwrap_or(0);
    let (on, station) = Title::runs(emitter);
    let since = keeper.carrier.map_or(0, |c| c.since);
    let found = Found {
        ms,
        emitter,
        on,
        station,
        ask,
        // (With the screen off the program is silent, whatever it says.)
        playing: PLAYING.load(Ordering::Relaxed) && there.usable,
        wants: carsound::wants(),
        usable: there.usable,
        taken: carsound::taken(since),
        inside: there.inside,
        moved,
    };
    let (was_carried, was_picked) = (keeper.carrier.is_some(), keeper.picked);
    let act = keeper.next(found);
    let media = wish.filter(|_| emitter != 0).and_then(|w| crate::ondemand::act(&title, w));
    if media.is_some() {
        (keeper.quiet, keeper.picked, keeper.silenced) = (ms + SETTLES, ms, false);
    }
    let carried = keeper.carrier.is_some();
    // Before the radio runs on, so that its station is not heard.
    let slot = number(station + 0x61c).filter(|_| station != 0);
    carsound::carry(slot.filter(|_| carried));
    carsound::station(slot.filter(|_| on && !carried && there.usable));
    match act {
        _ if media.is_some() => {
            if !on {
                title.switch(emitter, media);
            } else if media != Some(station) {
                title.tune(emitter, media.unwrap_or(station));
            }
        }
        Do::Nothing => {}
        Do::On => title.switch(emitter, Some(station)),
        Do::Off => title.switch(emitter, None),
        Do::Next if !on => title.switch(emitter, Some(station)),
        Do::Next => title.other(emitter, true),
        Do::Previous => title.other(emitter, false),
        Do::GiveUp => {
            carsound::failed(if on { "the radio runs, but its group was not mixed" } else { "the radio did not come on" }, slot);
            if on {
                title.switch(emitter, None);
            }
        }
    }
    if carried {
        *carrying = there.car;
    } else {
        *carrying = None;
    }
    if act != Do::Nothing || was_carried != carried || was_picked != keeper.picked {
        let picked = keeper.picked != 0;
        tracing::info!(?act, carried, picked, slot = slot.map_or(-1, |s| s as i32), ?found, "car radio: a change");
    }
    let radio = there.car.filter(|_| emitter != 0).map(|_| {
        if carried || keeper.silenced || !on { Radio::default() } else { title.radio(emitter, station, slot) }
    });
    let heard = radio.as_ref().is_some_and(|r| r.on);
    let cover = crate::ondemand::frame(&title, if heard { station } else { 0 }, ms);
    drop(title);
    if let Some(show) = cover {
        crate::ondemand::look(&show);
    }
    if let Some(r) = radio.as_ref().filter(|r| r.on) {
        crate::carart::look(r.id);
    }
    let mut was = now();
    if *was != radio {
        tracing::info!(?radio, "car radio");
        *was = radio;
    }
}

pub(crate) fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
    let mut b = [0; N];
    read_into(at, &mut b).then_some(b)
}

pub(crate) fn number(at: usize) -> Option<u32> {
    read(at).map(u32::from_le_bytes)
}

pub(crate) fn pointer(at: usize) -> Option<usize> {
    read(at).map(u64::from_le_bytes).filter(|&p| ptr_ok(p)).map(|p| p as usize)
}

/// The title's functions, its script commands' lock held.
pub(crate) struct Title {
    pub(crate) base: usize,
}

impl Title {
    /// # Safety
    /// `base` is where the image [`SITES`] is of is mapped; on a thread of the
    /// title's, during its frame.
    pub(crate) unsafe fn enter(base: usize) -> Self {
        // SAFETY: as the title's script commands take it; the same thread may
        // take it again.
        unsafe { std::mem::transmute::<usize, extern "system" fn(usize)>(base + ENTER)(base + LOCK) };
        Self { base }
    }

    pub(crate) fn call1(&self, rva: usize, a: usize) -> usize {
        // SAFETY: a function of the title's of one argument, see `enter`.
        unsafe { std::mem::transmute::<usize, extern "system" fn(usize) -> usize>(self.base + rva)(a) }
    }

    /// Whether the radio at `emitter` (0: none) is on, and its station.
    fn runs(emitter: usize) -> (bool, usize) {
        if emitter == 0 {
            return (false, 0);
        }
        (read::<1>(emitter + 0x3d7).is_some_and(|b| b[0] != 0), pointer(emitter + 0x1c0).unwrap_or(0))
    }

    /// The radio of the vehicle at an address, if it is there still.
    fn radio_of(&self, (vehicle, handle): (usize, u32)) -> Option<usize> {
        let same = read::<1>(vehicle + 0x30) == Some([ENTITY_TYPE_VEHICLE]) && number(vehicle + 0x9c) == Some(handle);
        let e = same.then(|| self.call1(CAR_RADIO, vehicle))?;
        (ptr_ok(e as u64) && read::<8>(e).is_some()).then_some(e)
    }

    /// The running radio at `emitter`, for the car screen.
    fn radio(&self, emitter: usize, station: usize, slot: Option<u32>) -> Radio {
        if emitter == 0 || station == 0 {
            return Radio { on: true, ..Default::default() };
        }
        let settings = pointer(station + 0x360);
        let id = settings.and_then(|s| number(s + 8)).filter(|&id| id != 0);
        let name = id.and_then(|id| self.text(id)).unwrap_or_default();
        // (Without a slot nothing of the station is played, and what is next
        // in its list may be old.)
        let track = slot.filter(|&s| s < carsound::SLOTS).and_then(|_| self.playing(station));
        let [title, artist] = track.map_or_else(Default::default, |n| ["S", "A"].map(|what| self.named(&format!("{n}{what}"))));
        if let Some((settings, id)) = settings.zip(id) {
            self.describe(settings, id, &name, track);
        }
        Radio { on: true, id: id.unwrap_or(0), station: name, title, artist }
    }

    /// The number of what the station plays now.
    fn playing(&self, station: usize) -> Option<u32> {
        let track = self.playing_at(station)?;
        Some(self.call1(TEXT_ID, track) as u32).filter(|&n| n > 1)
    }

    /// What the station plays now, as the title has it.
    pub(crate) fn playing_at(&self, station: usize) -> Option<usize> {
        let track = self.call1(TRACK_OF, station);
        // (Its class's table: the title calls through it.)
        (ptr_ok(track as u64) && pointer(track).is_some()).then_some(track)
    }

    /// The title's text under `key`.
    pub(crate) fn named(&self, key: &str) -> String {
        let Ok(key) = CString::new(key) else { return String::new() };
        // SAFETY: the title's hash of a text's name (kind 0), as at 0x4c0bce1.
        let hash = unsafe { std::mem::transmute::<usize, extern "system" fn(u32, *const i8) -> u32>(self.base + HASH)(0, key.as_ptr().cast()) };
        self.text(hash).unwrap_or_default()
    }

    pub(crate) fn text(&self, hash: u32) -> Option<String> {
        // SAFETY: the title's text of a hash, 0 without one (second argument
        // 0); it takes the texts' own lock.
        let at = unsafe { std::mem::transmute::<usize, extern "system" fn(u32, u8) -> usize>(self.base + TEXT)(hash, 0) };
        text_at(at)
    }

    /// The request of the car's radio button: on with this station (0: the
    /// title's choice), or off.
    fn switch(&self, emitter: usize, station: Option<usize>) {
        if emitter == 0 {
            return;
        }
        let mut what = [0u64; 8];
        self.call1(BLANK, what.as_mut_ptr() as usize);
        request(&mut what, station);
        // SAFETY: the title's own request (0x39 bytes), filled in as at
        // 0x36a7949, and its sending to the radio.
        unsafe { std::mem::transmute::<usize, extern "system" fn(usize, *const u64) -> usize>(self.base + REQUEST)(emitter, what.as_ptr()) };
    }

    /// The station after or before the one that plays, asked for as the
    /// car's radio control does.
    fn other(&self, emitter: usize, after: bool) {
        let Some(manager) = pointer(self.base + RADIO) else { return };
        let count = number(manager + 0x840).unwrap_or(0) as usize;
        let all: Vec<usize> = (0..count.min(STATIONS)).map_while(|i| pointer(manager + 0x40 + i * 8)).collect();
        let playable = |s: usize| pointer(s + 0x360).and_then(|set| number(set + 1)).is_some_and(playable);
        let now = pointer(emitter + 0x1c0).and_then(|s| all.iter().position(|&a| a == s));
        let Some(station) = beside(all.len(), now, after, |i| playable(all[i])).map(|i| all[i]) else { return };
        self.tune(emitter, station);
    }

    /// Another station for a radio that is on.
    fn tune(&self, emitter: usize, station: usize) {
        let mut what = [0u64; 4];
        // SAFETY: the title's own request (24 bytes) for the station and its
        // sending to the radio, as at 0x36a78a9.
        unsafe {
            std::mem::transmute::<usize, extern "system" fn(*mut u64, usize, u32, u32) -> usize>(self.base + ASK_FOR)(what.as_mut_ptr(), station, u32::MAX, 4);
            std::mem::transmute::<usize, extern "system" fn(usize, *const u64, u8)>(self.base + SEND)(emitter, what.as_ptr(), 1);
        }
    }

    /// In the log, once for each station: its name, the number of what plays,
    /// and without a name under its id, which of its settings have a text.
    fn describe(&self, settings: usize, id: u32, name: &str, track: Option<u32>) {
        static SEEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if seen.contains(&id) || seen.len() >= STATIONS {
            return;
        }
        seen.push(id);
        let others: Vec<(usize, String)> = if name.is_empty() {
            (0xc..0x3c).filter_map(|o| Some((o, self.text(number(settings + o).filter(|&v| v != 0)?)?))).collect()
        } else {
            Vec::new()
        };
        tracing::info!(id = format_args!("{id:#010x}"), name, track, ?others, "car radio: a station");
    }
}

impl Drop for Title {
    fn drop(&mut self) {
        // SAFETY: taken in `enter` on this thread.
        unsafe { std::mem::transmute::<usize, extern "system" fn(usize)>(self.base + LEAVE)(self.base + LOCK) };
    }
}

/// The blank request filled in as at 0x36a7949.
fn request(what: &mut [u64; 8], station: Option<usize>) {
    if let Some(station) = station {
        what[0] = station as u64;
    }
    what[4] = if station.is_some() { 0x1_0000_0001 } else { 0x2_0000_0002 };
    what[5] = what[5] & !0xffff_ffff | 4;
    what[7] |= 0x40;
}

/// The text at an address, which can be any, even or odd.
fn text_at(at: usize) -> Option<String> {
    if at < 0x1_0000 || at >> 47 != 0 {
        return None;
    }
    // Not past the page's end unless the text goes on there.
    let mut raw = [0u8; LONG];
    let first = (0x1000 - (at & 0xfff)).min(LONG);
    read_into(at, &mut raw[..first]).then_some(())?;
    if first < LONG && !raw[..first].contains(&0) {
        let _ = read_into(at + first, &mut raw[first..]);
    }
    Some(shown(&raw)).filter(|t| !t.is_empty())
}

/// Whether the player can have a station with these flags (0x2433acf).
fn playable(flags: u32) -> bool {
    flags & 0x30 != 0x10 && flags & 0xc != 4
}

/// The nearest playable of `count` stations after or before `now`, round the
/// end.
fn beside(count: usize, now: Option<usize>, after: bool, playable: impl Fn(usize) -> bool) -> Option<usize> {
    let from = now.unwrap_or(0);
    (1..count).map(|n| (from + if after { n } else { count - n }) % count).find(|&i| playable(i))
}

/// A text of the title's up to its end, without its marks (`~s~`).
fn shown(raw: &[u8]) -> String {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let whole = match std::str::from_utf8(&raw[..end]) {
        Ok(t) => t,
        // Cut within a letter, or no text at all.
        Err(e) if e.error_len().is_none() => std::str::from_utf8(&raw[..e.valid_up_to()]).unwrap_or_default(),
        Err(_) => return String::new(),
    };
    let parts: Vec<&str> = whole.split('~').collect();
    // Marks are the odd parts; a lone '~' at the end is none.
    let text: String = if parts.len() % 2 == 1 { parts.into_iter().step_by(2).collect() } else { whole.to_owned() };
    text.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_shown_without_marks_and_whole_letters() {
        assert_eq!(shown(b"Vice ~h~City~s~ FM\0junk"), "Vice City FM");
        assert_eq!(shown(b"a ~ b\0"), "a ~ b");
        assert_eq!(shown("Beyonc\u{e9}".as_bytes()), "Beyonc\u{e9}");
        assert_eq!(shown(&"Beyonc\u{e9}".as_bytes()[..7]), "Beyonc");
        assert_eq!(shown(&[0xff, 0xfe, 0]), "");
        assert_eq!(shown(b"\0"), "");
    }

    #[test]
    fn a_text_is_read_at_any_address() {
        let mut b = vec![0u8; 512];
        for i in 0..8 {
            b[i..i + 5].copy_from_slice(b"V-FM\0");
            assert_eq!(text_at(b.as_ptr() as usize + i).as_deref(), Some("V-FM"), "{i}");
        }
        assert_eq!((text_at(0), text_at(1 << 47)), (None, None));
    }

    #[test]
    fn the_station_beside_is_playable_and_goes_round() {
        let ok = |i: usize| i != 2;
        assert_eq!(beside(5, Some(3), false, ok), Some(1));
        assert_eq!(beside(5, Some(0), false, ok), Some(4));
        assert_eq!(beside(5, None, false, ok), Some(4));
        assert_eq!((beside(5, Some(1), true, ok), beside(5, Some(4), true, ok)), (Some(3), Some(0)));
        assert_eq!(beside(5, Some(1), true, |_| false), None);
        assert_eq!((beside(1, Some(0), true, ok), beside(0, None, false, ok)), (None, None));
        assert!(playable(0) && !playable(0x10) && !playable(4) && playable(0x20 | 8));
    }

    #[test]
    fn a_request_is_the_radio_buttons() {
        // As the title's 0x14e4890 leaves it: 0x19 at 0x38.
        let blank = [0, 0, 0, 0, 0, u64::from(u32::MAX) << 32, 0, 0x19];
        let mut on = blank;
        request(&mut on, Some(0x1234));
        assert_eq!(on, [0x1234, 0, 0, 0, 0x1_0000_0001, 0xffff_ffff_0000_0004, 0, 0x59]);
        let mut off = blank;
        request(&mut off, None);
        assert_eq!(off, [0, 0, 0, 0, 0x2_0000_0002, 0xffff_ffff_0000_0004, 0, 0x59]);
    }

    /// The radio's answers to `next`, a frame each 100 ms.
    struct Car {
        found: Found,
        keeper: Keeper,
    }

    impl Car {
        fn new(on: bool) -> Self {
            let found = Found { ms: 10_000, emitter: 1, on, station: 7, wants: true, playing: true, usable: true, inside: true, ..Default::default() };
            Self { found, keeper: Keeper { was: (1, on, 7), ..Default::default() } }
        }

        /// The phone plays through the car's radio.
        fn carrying() -> Self {
            let mut car = Self::new(false);
            car.found.taken = true;
            assert_eq!(car.frames(20), [Do::On]);
            assert!(car.keeper.carrier.is_some() && car.found.on);
            car
        }

        fn frame(&mut self, ask: Option<Ask>) -> Do {
            self.found.ms += 100;
            let act = self.keeper.next(Found { ask, ..self.found });
            match act {
                Do::On | Do::Next => self.found.on = true,
                Do::Off | Do::GiveUp => self.found.on = false,
                _ => {}
            }
            act
        }

        fn frames(&mut self, n: usize) -> Vec<Do> {
            (0..n).map(|_| self.frame(None)).filter(|&d| d != Do::Nothing).collect()
        }

        fn phone(&mut self, plays: bool) {
            (self.found.playing, self.found.wants) = (plays, plays);
        }

        fn moves(&mut self, inside: bool) {
            (self.found.inside, self.found.moved) = (inside, self.found.ms);
        }

        /// What the program is told.
        fn told(&self) -> bool {
            self.found.on && self.keeper.carrier.is_none() && !self.keeper.silenced
        }
    }

    #[test]
    fn a_silent_radio_runs_for_the_car_screen_and_stops_with_it() {
        let mut car = Car::carrying();
        // The program goes on saying "off" for all it knows.
        assert_eq!((car.frames(100), car.frame(Some(Ask::Off)), car.told()), (vec![], Do::Nothing, false));
        // Between two songs no sound comes.
        car.found.wants = false;
        assert_eq!(car.frames(50), []);
        car.phone(false);
        assert_eq!((car.frames(50), car.found.on, car.keeper.carrier), (vec![Do::Off], false, None));
    }

    #[test]
    fn the_phone_silences_a_station_by_itself() {
        // A station plays, then the phone starts.
        let mut car = Car::new(true);
        car.phone(false);
        assert_eq!((car.frames(50), car.told()), (vec![], true));
        car.found.playing = true;
        assert_eq!((car.frame(None), car.told()), (Do::Off, false));
        // Its sound is there already: the radio goes on for it.
        let mut car = Car::new(true);
        assert_eq!((car.frame(None), car.told(), car.found.on), (Do::Nothing, false, true));
        assert!(car.keeper.carrier.is_some());
        // The title takes its time to switch it off: that is never told as on.
        let mut car = Car::new(true);
        car.found.wants = false;
        assert_eq!(car.frame(None), Do::Off);
        car.found.on = true;
        for _ in 0..10 {
            assert_eq!((car.frame(None), car.told()), (Do::Nothing, false));
        }
        // And the program's command does the same.
        let mut car = Car::new(true);
        car.phone(false);
        assert_eq!((car.frame(Some(Ask::Off)), car.found.on, car.told()), (Do::Off, false, false));
    }

    #[test]
    fn a_station_just_picked_plays_and_the_phone_has_time_to_stop() {
        let mut car = Car::carrying();
        car.found.ms += MOVES;
        car.found.station = 8;
        assert_eq!((car.frame(None), car.keeper.carrier, car.told()), (Do::Nothing, None, true));
        assert_eq!((car.frames(30), car.told()), (vec![], true));
        car.phone(false);
        assert_eq!((car.frames(100), car.told()), (vec![], true));
        // It did not stop: not both of them for long.
        let mut car = Car::carrying();
        car.found.ms += MOVES;
        car.found.station = 8;
        car.found.wants = false;
        assert_eq!((car.frames(59), car.frames(5)), (vec![], vec![Do::Off]));
        // Switched on by the player while the phone plays to Windows.
        let mut car = Car::new(false);
        car.found.wants = false;
        assert_eq!(car.frames(30), []);
        car.found.on = true;
        assert_eq!((car.frames(20), car.told()), (vec![], true));
    }

    #[test]
    fn the_radios_switch_and_the_programs_commands_give_it_back() {
        let mut car = Car::carrying();
        car.found.ms += MOVES;
        car.found.on = false;
        assert_eq!((car.frames(10), car.keeper.carrier, car.told()), (vec![Do::On], None, true));
        let mut car = Car::carrying();
        assert_eq!((car.frame(Some(Ask::On)), car.keeper.carrier, car.told()), (Do::Nothing, None, true));
        let mut car = Car::carrying();
        assert_eq!((car.frame(Some(Ask::Next)), car.keeper.carrier), (Do::Next, None));
    }

    #[test]
    fn getting_out_with_the_engine_on_does_not_end_it() {
        let mut car = Car::carrying();
        car.moves(false);
        assert_eq!(car.frames(50), []);
        // The title switches the radio off as the player gets out.
        car.found.on = false;
        assert_eq!((car.frames(10), car.found.on, car.told()), (vec![Do::On], true, false));
        // Or picks another station as they get in.
        car.moves(true);
        car.found.station = 9;
        assert_eq!(car.frames(10), []);
        assert!(car.keeper.carrier.is_some_and(|c| c.station == 9));
        // Too far away, and back.
        car.found.usable = false;
        car.phone(false);
        assert_eq!((car.frames(50), car.found.on), (vec![Do::Off], false));
        car.found.usable = true;
        car.phone(true);
        assert_eq!((car.frames(20), car.told()), (vec![Do::On], false));
        // Switched off again and again, it is left alone.
        car.moves(false);
        let mut done = Vec::new();
        for _ in 0..200 {
            car.found.on = false;
            done.extend(Some(car.frame(None)).filter(|&d| d != Do::Nothing));
            if done.last() == Some(&Do::GiveUp) {
                break;
            }
        }
        assert_eq!(done, [Do::On, Do::On, Do::On, Do::GiveUp]);
    }

    #[test]
    fn a_radio_the_title_starts_with_the_engine_is_no_choice() {
        let mut car = Car::new(false);
        car.phone(false);
        car.frames(30);
        car.moves(true);
        car.found.on = true;
        car.phone(true);
        assert_eq!((car.frame(None), car.told()), (Do::Nothing, false));
        assert!(car.keeper.carrier.is_some());
    }

    #[test]
    fn the_engine_off_or_another_car_ends_it() {
        let mut car = Car::carrying();
        // The title's radio goes off with the engine, a little earlier.
        car.found.on = false;
        assert_eq!(car.frames(2), []);
        car.found.usable = false;
        car.found.wants = false;
        assert_eq!((car.frames(20), car.keeper.carrier, car.found.on), (vec![], None, false));
        let mut car = Car::carrying();
        car.found.emitter = 2;
        car.found.wants = false;
        car.found.on = false;
        assert_eq!((car.frames(1), car.keeper.carrier), (vec![], None));
    }

    #[test]
    fn a_title_that_does_not_play_it_is_given_up() {
        let mut car = Car::new(false);
        let done = car.frames(45);
        assert_eq!((done, car.found.on), (vec![Do::On, Do::GiveUp], false));
        // It never comes on.
        let mut car = Car::new(false);
        car.found.station = 0;
        assert_eq!(car.frame(None), Do::On);
        car.found.on = false;
        assert_eq!(car.frames(22), [Do::GiveUp]);
    }

    #[test]
    fn a_command_needs_a_car_is_done_once_and_the_last_one_counts() {
        let car = Some((0x1_0000, 1));
        ask("next");
        assert_eq!(asked(), None);
        at(Place { car, inside: true, usable: false });
        ask("next");
        ask("off");
        ask("louder");
        assert_eq!((asked(), asked()), (Some(Ask::Off), None));
        // On foot by it, it is only silenced.
        at(Place { car, inside: false, usable: false });
        ask("next");
        assert_eq!(asked(), None);
        ask("off");
        assert_eq!(asked(), Some(Ask::Off));
        ask("off");
        at(Place::default());
        assert_eq!(asked(), None);
        // Not installed: nothing to tell, and a frame does nothing.
        frame();
        assert_eq!(state(), None);
    }
}
