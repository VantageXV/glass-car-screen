//! The car screen program's sound, played by the car's own radio: what plays
//! on the screen is heard as the title's radio is, with all it does to it
//! after the station. Build 1.0.2.1 only; `LARP_CAR_SCREEN_SOUND=0` leaves
//! the sound to the program (Windows plays it), as everything that fails
//! here does. `LARP_CAR_SCREEN_SOUND_GAIN_DB` makes it louder or quieter.
//!
//! The title mixes its sound itself, in groups: per channel 256 floats a
//! step at 48 kHz (pointers at group+0x670, channels at group+0x7d0), and a
//! group takes what it needs from the finished buffers of others
//! (0x4e59ee0). A station that plays has one of eight slots (station+0x61c),
//! and its music, talk and adverts meet in the slot's stereo group
//! `Radio_S_<slot>` ([`STEREO`]), made at 0x25a8140, from which the rest
//! follows. [`before_output`] runs when a group's step is done, before
//! another group takes it, and puts our sound in the place of the station's.
//!
//! So a station has to play for ours to be heard: `crate::carradio` has the
//! radio of the player's car run for it, says in which slot ([`carry`]), and says to
//! the program and the player that it is off. Another car with the same
//! station plays our sound too: they share the group.
//!
//! The sound comes over TCP from the program ([`follow`]), which plays none
//! itself while we are connected. Its volume is the program's own doing; that
//! of a station of the title's, which the car's radio plays by itself, is set
//! at the same place ([`volume`]).

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use larp_loader::callhook::{self, Regs};

/// The mixer's one call of a group's output step, and that step.
const OUTPUT_CALL: usize = 0x04e5_9702;
const OUTPUT_STEP: usize = 0x04e5_9960;
/// `mov rcx, rsi` before it, and the title's reading of the slot's stereo
/// group (0xa327d9) with the table at 0xaa282e0.
const SITES: [(usize, &[u8]); 3] = [
    (0x04e5_96ff, &[0x48, 0x89, 0xf1]),
    (0x00a3_27d2, &[0x48, 0x63, 0x96, 0x1c, 0x06, 0, 0, 0x4c, 0x8d, 0x05, 0, 0x5b, 0xff, 0x09]),
    (0x00a3_27ea, &[0x45, 0x0f, 0xbf, 0x84, 0x50, 0xf8, 0xbe, 0, 0]),
];
/// The ids of the slots' stereo groups (u16 each).
const STEREO: usize = 0x0aa2_82e0 + 0xbef8;
pub(crate) const SLOTS: u32 = 8;
/// The groups' manager: their number, the groups.
const MANAGER: usize = 0x0a92_4088;
const COUNT: usize = 0x14;
const GROUPS: usize = 0x18;
const GROUP: usize = 0x820;
const BUFFERS: usize = 0x670;
const CHANNELS: usize = 0x7d0;
const STEP: usize = 256;

const NONE: u32 = u32::MAX;
/// Kept before it plays (85 ms: a website's sound comes in pieces of 43 ms, and
/// up to 60 ms apart), and the most kept (171 ms).
const READY: usize = 4096;
const MOST: usize = 8192;
/// This long without sound from the program, or with none louder than this,
/// and nothing plays on it.
const QUIET: u64 = 1500;
const QUIETEST: f32 = 1e-4;
/// The program says something every second: this long without is gone.
const SILENT: Duration = Duration::from_secs(5);
/// To the next try to connect; after the title did not play it, the first
/// time (each time it is twice as long, up to 16 times).
const AGAIN: Duration = Duration::from_secs(3);
const LATER: u64 = 60_000;
/// The program is left this long after the car can no longer play it, for the
/// phone to stop: until then Windows would play it.
const LINGERS: u64 = 3000;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The slot whose sound is replaced.
static SLOT: AtomicU32 = AtomicU32::new(NONE);
/// The slot of the station the player's car plays, and how loud, in percent.
static STATION: AtomicU32 = AtomicU32::new(NONE);
static VOLUME: AtomicU32 = AtomicU32::new(100);
/// How loud its last step ended.
static LEVEL: AtomicU32 = AtomicU32::new(0x3f80_0000);
/// The player hears a car with a screen that runs; and when that ended last,
/// 0 if it did not.
static USABLE: AtomicBool = AtomicBool::new(false);
static ENDED: AtomicU64 = AtomicU64::new(0);
/// Times in a row the title did not play it.
static FAILED: AtomicU32 = AtomicU32::new(0);
/// When the title last took a step of the slot, and the program last sent
/// sound; until when it is not tried ([`ms`]).
static TAKEN: AtomicU64 = AtomicU64::new(0);
static CAME: AtomicU64 = AtomicU64::new(0);
static NOT_BEFORE: AtomicU64 = AtomicU64::new(0);
static GAIN: AtomicU32 = AtomicU32::new(0x3f80_0000);
static KEPT: Mutex<Kept> = Mutex::new(Kept::new());

fn kept() -> std::sync::MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Milliseconds since the first call, never 0.
pub(crate) fn ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// Sound on its way from the program to the title.
struct Kept {
    frames: VecDeque<[f32; 2]>,
    /// Enough was there, it plays.
    plays: bool,
    /// For the log: the station's and our loudness (sums of squares).
    levels: [f64; 2],
    steps: u32,
    /// For the log: how often it had to stop for want of sound.
    dry: u32,
}

impl Kept {
    const fn new() -> Self {
        Self { frames: VecDeque::new(), plays: false, levels: [0.0; 2], steps: 0, dry: 0 }
    }

    fn put(&mut self, new: &[[f32; 2]]) {
        self.frames.extend(new);
        // Late (the title stood still): only the newest goes on.
        if self.frames.len() > MOST {
            let old = self.frames.len() - READY;
            self.frames.drain(..old);
        }
    }

    /// The title's step gets our sound, or silence, for the station's.
    fn give(&mut self, left: &mut [f32], right: &mut [f32], gain: f32) {
        let played = self.plays;
        self.plays = self.frames.len() >= if played { left.len() } else { READY };
        self.dry += u32::from(played && !self.plays);
        self.levels[0] += left.iter().map(|&v| f64::from(v * v)).sum::<f64>();
        left.fill(0.0);
        right.fill(0.0);
        if self.plays {
            let ours = self.frames.drain(..left.len());
            for ((l, r), frame) in left.iter_mut().zip(right.iter_mut()).zip(ours) {
                (*l, *r) = (frame[0] * gain, frame[1] * gain);
            }
            self.levels[1] += left.iter().map(|&v| f64::from(v * v)).sum::<f64>();
        }
        self.steps += 1;
    }

    /// The station's and our loudness in dB since the last time.
    fn loudness(&mut self) -> [f64; 2] {
        let samples = f64::from(self.steps.max(1)) * STEP as f64;
        self.steps = 0;
        std::mem::take(&mut self.levels).map(|sum| 10.0 * (sum / samples).max(1e-12).log10())
    }
}

/// `base`: where build 1.0.2.1 is mapped, before any thread of it runs.
pub(crate) fn install(base: usize) {
    if std::env::var("LARP_CAR_SCREEN_SOUND").as_deref().map(str::trim) == Ok("0") {
        return;
    }
    let other = SITES.iter().find(|(rva, code)| {
        let mut there = [0u8; 16];
        !(crate::car::read_into(base + rva, &mut there[..code.len()]) && crate::hands::same(base + rva, &there[..code.len()], code))
    });
    if let Some((rva, _)) = other {
        tracing::warn!("car sound: unexpected code at title+{rva:#x}: Windows plays the car screen's sound");
        return;
    }
    GAIN.store(gain(std::env::var("LARP_CAR_SCREEN_SOUND_GAIN_DB").ok().as_deref()).to_bits(), Ordering::Relaxed);
    BASE.store(base, Ordering::Release);
    // SAFETY: the checked image, no thread of which runs yet; the call and
    // its target are checked too.
    if let Err(e) = unsafe { callhook::redirect_call(base + OUTPUT_CALL, base + OUTPUT_STEP, before_output) } {
        BASE.store(0, Ordering::Release);
        tracing::warn!("car sound: {e}: Windows plays the car screen's sound");
        return;
    }
    if let Err(e) = std::thread::Builder::new().name("car screen sound".into()).spawn(run) {
        tracing::warn!(error = %e, "car sound: no thread for it: Windows plays the car screen's sound");
    }
}

/// From decibels, -30 to 20.
fn gain(raw: Option<&str>) -> f32 {
    let db = raw.and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0);
    10f32.powf(db.clamp(-30.0, 20.0) / 20.0)
}

/// Whether the player's car can play it (`crate::car`).
pub(crate) fn usable(yes: bool) {
    if USABLE.swap(yes, Ordering::Relaxed) && !yes {
        ENDED.store(ms(), Ordering::Relaxed);
    }
}

/// Whether the program's sound is to come here at `now`.
fn may(now: u64) -> bool {
    let ended = ENDED.load(Ordering::Relaxed);
    let usable = USABLE.load(Ordering::Relaxed) || ended != 0 && now < ended + LINGERS;
    usable && now >= NOT_BEFORE.load(Ordering::Relaxed)
}

/// Whether something plays on the car screen, for this car to play.
pub(crate) fn wants() -> bool {
    USABLE.load(Ordering::Relaxed) && CAME.load(Ordering::Relaxed) + QUIET > ms()
}

/// The slot whose station's sound gives way to ours, or none.
pub(crate) fn carry(slot: Option<u32>) {
    let slot = slot.filter(|&s| s < SLOTS).unwrap_or(NONE);
    if SLOT.swap(slot, Ordering::AcqRel) != slot {
        tracing::info!(slot = slot as i32, "car sound: the station's slot in which the car's radio plays the car screen (-1: none)");
    }
}

/// The slot of the title's own station the player hears in their car, or none.
pub(crate) fn station(slot: Option<u32>) {
    STATION.store(slot.filter(|&s| s < SLOTS).unwrap_or(NONE), Ordering::Release);
}

/// How loud that is to be, in percent.
pub(crate) fn volume(percent: u32) {
    if VOLUME.swap(percent.min(100), Ordering::Relaxed) != percent.min(100) {
        tracing::debug!(percent, "car sound: the station's volume");
    }
}

/// What a volume in percent multiplies the sound by: as the program does it
/// with its own.
fn loudness(percent: u32) -> f32 {
    (percent as f32 / 100.0).powi(2)
}

/// A step of `sound` goes evenly from one loudness to another.
fn fade(sound: &mut [f32], from: f32, to: f32) {
    let step = (to - from) / sound.len().max(1) as f32;
    for (i, v) in sound.iter_mut().enumerate() {
        *v *= from + step * (i + 1) as f32;
    }
}

/// Whether the title took a step of the slot at `since` or later.
pub(crate) fn taken(since: u64) -> bool {
    TAKEN.load(Ordering::Relaxed) >= since
}

/// The title does not play it: Windows does, for a while. `slot`: the one
/// the car's station has.
pub(crate) fn failed(why: &str, slot: Option<u32>) {
    let times = FAILED.fetch_add(1, Ordering::Relaxed);
    let wait = LATER << times.min(4);
    NOT_BEFORE.store(ms() + wait, Ordering::Relaxed);
    CAME.store(0, Ordering::Relaxed);
    let slot_is = slot.map_or(-1, |s| s as i32);
    tracing::warn!(why, slot = slot_is, group = ?group(slot), seconds = wait / 1000, "car sound: the title does not play it, Windows does for a while");
}

/// For the log: a slot's group's id, the number of groups, and its channels.
fn group(slot: Option<u32>) -> Option<(u16, u32, Option<u32>)> {
    fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
        let mut b = [0; N];
        crate::car::read_into(at, &mut b).then_some(b)
    }
    let base = BASE.load(Ordering::Relaxed);
    let slot = slot.filter(|&s| s < SLOTS && base != 0)? as usize;
    let id = u16::from_le_bytes(read(base + STEREO + slot * 2)?);
    let manager = u64::from_le_bytes(read(base + MANAGER)?) as usize;
    let count = u32::from_le_bytes(read(manager.checked_add(COUNT)?)?);
    let groups = u64::from_le_bytes(read(manager + GROUPS)?) as usize;
    let channels = groups.checked_add(usize::from(id) * GROUP + CHANNELS).and_then(read).map(u32::from_le_bytes);
    Some((id, count, channels))
}

/// On the title's mixer threads, each time a group's step is done.
unsafe extern "C" fn before_output(regs: *mut Regs) {
    let mut slot = SLOT.load(Ordering::Acquire);
    let ours = slot < SLOTS;
    let mut fades = [1.0f32; 2];
    if !ours {
        slot = STATION.load(Ordering::Acquire);
        fades = [f32::from_bits(LEVEL.load(Ordering::Relaxed)), loudness(VOLUME.load(Ordering::Relaxed))];
        if slot >= SLOTS || fades == [1.0; 2] {
            return;
        }
    }
    let base = BASE.load(Ordering::Relaxed);
    // SAFETY: the thunk's registers: rcx is the group, one of the manager's
    // while its mixer runs; its channels' buffers hold STEP floats each and
    // are this thread's until the step ends. (Only four channels have
    // another order in them, see 0x4e5e980.)
    unsafe {
        let group = (*regs).rcx as usize;
        let manager = std::ptr::read_volatile((base + MANAGER) as *const usize);
        if manager == 0 {
            return;
        }
        let id = std::ptr::read_volatile((base + STEREO + slot as usize * 2) as *const u16);
        let count = std::ptr::read_volatile((manager + COUNT) as *const u32);
        let groups = std::ptr::read_volatile((manager + GROUPS) as *const usize);
        if id == 0xffff || u32::from(id) >= count || groups + usize::from(id) * GROUP != group {
            return;
        }
        let buffers = (group + BUFFERS) as *const *mut f32;
        let (left, right) = (*buffers, *buffers.add(1));
        if std::ptr::read_volatile((group + CHANNELS) as *const u32) != 2 || left.is_null() || right.is_null() || left == right {
            return;
        }
        let [left, right] = [left, right].map(|side| std::slice::from_raw_parts_mut(side, STEP));
        if !ours {
            fade(left, fades[0], fades[1]);
            fade(right, fades[0], fades[1]);
            LEVEL.store(fades[1].to_bits(), Ordering::Relaxed);
            return;
        }
        kept().give(left, right, f32::from_bits(GAIN.load(Ordering::Relaxed)));
    }
    TAKEN.store(ms(), Ordering::Relaxed);
}

fn run() {
    let may = || may(ms());
    let mut refused = false;
    loop {
        if may() {
            let to = SocketAddr::from((Ipv4Addr::LOCALHOST, crate::carscreen::PICTURES));
            let mut spoke = false;
            let end = TcpStream::connect_timeout(&to, Duration::from_secs(1)).and_then(|s| follow(s, may, &mut spoke));
            CAME.store(0, Ordering::Relaxed);
            *kept() = Kept::new();
            // In the log once: a program too old for it hangs up each time.
            if spoke || !std::mem::replace(&mut refused, true) {
                match end {
                    Ok(()) => tracing::info!("car sound: left to the program again"),
                    Err(e) => tracing::info!(error = %e, spoke, "car sound: no sound from the car screen program"),
                }
            }
            refused &= !spoke;
            std::thread::sleep(AGAIN);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Has the program's sound come and keeps it, while `may`.
fn follow(mut stream: TcpStream, may: impl Fn() -> bool, spoke: &mut bool) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(SILENT))?;
    stream.set_write_timeout(Some(SILENT))?;
    stream.write_all(b"CARSOUND1\n")?;
    let (mut said, mut told) = (ms(), false);
    let mut bytes = Vec::new();
    while may() {
        let mut head = [0; 16];
        stream.read_exact(&mut head)?;
        let Some(long) = header(&head) else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "not the car screen's sound"));
        };
        if !std::mem::replace(spoke, true) {
            tracing::info!("car sound: connected, the car screen's sound comes to the car's radio");
        }
        if long == 0 {
            continue;
        }
        bytes.resize(long, 0);
        stream.read_exact(&mut bytes)?;
        let frames = frames(&bytes);
        // (The program sends silence too while nothing plays.)
        if frames.iter().flatten().any(|v| v.abs() > QUIETEST) {
            CAME.store(ms(), Ordering::Relaxed);
        }
        let mut kept = kept();
        kept.put(&frames);
        // (Soon at first, to see in the log that the title takes it.)
        if kept.steps > 0 && ms() > said + if told { 10_000 } else { 1000 } {
            (said, told) = (ms(), true);
            FAILED.store(0, Ordering::Relaxed);
            let [station, ours] = kept.loudness();
            let dry = std::mem::take(&mut kept.dry);
            drop(kept);
            tracing::info!(ran_out = dry, "car sound: loudness of the station {station:.1} dB, of the car screen {ours:.1} dB");
        }
    }
    Ok(())
}

/// The bytes that follow a head: 48 kHz, two channels of 16 bits.
fn header(head: &[u8; 16]) -> Option<usize> {
    let v = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let known = &head[..4] == b"CSA1" && v(12) <= 1 << 20 && v(12) % 4 == 0;
    (known && (v(12) == 0 || (v(4), v(8)) == (48_000, 2))).then_some(v(12) as usize)
}

fn frames(bytes: &[u8]) -> Vec<[f32; 2]> {
    let v = |a, b| f32::from(i16::from_le_bytes([a, b])) / 32768.0;
    bytes.chunks_exact(4).map(|b| [v(b[0], b[1]), v(b[2], b[3])]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_station_gives_way_to_ours_in_order_or_to_silence() {
        let mut kept = Kept::new();
        let step = |kept: &mut Kept| {
            let (mut l, mut r) = ([0.5f32; STEP], [0.5f32; STEP]);
            kept.give(&mut l, &mut r, 2.0);
            (l, r)
        };
        // Too little yet: silence, never the station.
        kept.put(&vec![[0.1, -0.1]; READY - 1]);
        assert_eq!(step(&mut kept), ([0.0; STEP], [0.0; STEP]));
        kept.put(&[[0.25, -0.25]]);
        for _ in 0..READY / STEP {
            let (l, r) = step(&mut kept);
            assert_eq!((l[0], r[0]), (0.2, -0.2));
        }
        // The last one was the last.
        assert!(kept.frames.is_empty());
        assert_eq!(step(&mut kept), ([0.0; STEP], [0.0; STEP]));
        // It gathers anew before it goes on.
        kept.put(&vec![[0.1; 2]; STEP]);
        assert_eq!(step(&mut kept).0[0], 0.0);
        let [station, ours] = kept.loudness();
        assert!((station + 6.02).abs() < 0.01 && ours < station && kept.steps == 0);
    }

    #[test]
    fn a_stations_volume_goes_evenly_and_full_changes_nothing() {
        let mut sound = [1.0; 4];
        fade(&mut sound, 1.0, 0.0);
        assert_eq!(sound, [0.75, 0.5, 0.25, 0.0]);
        let mut sound = [0.3, -0.7];
        fade(&mut sound, 1.0, 1.0);
        assert_eq!(sound, [0.3, -0.7]);
        assert_eq!([0, 50, 100].map(loudness), [0.0, 0.25, 1.0]);
    }

    #[test]
    fn the_program_is_left_a_little_after_the_car() {
        assert!(!may(1) && !may(1 << 40));
        usable(true);
        assert!(may(1 << 40));
        usable(false);
        let ended = ENDED.load(Ordering::Relaxed);
        assert!(may(ended + LINGERS - 1) && !may(ended + LINGERS));
        assert_eq!((group(None), group(Some(0))), (None, None));
    }

    /// 43 ms at a time, now and then 60 ms apart, against steps of 5.3 ms.
    #[test]
    fn a_websites_pieces_play_without_a_gap() {
        let mut kept = Kept::new();
        let (mut came, mut heard) = (0, 0);
        // In samples: when each piece comes; every fifth is 17 ms late.
        for step in 0..4000 {
            let now = step * STEP;
            while came * 2048 + if came % 5 == 4 { 816 } else { 0 } <= now {
                kept.put(&[[0.5; 2]; 2048]);
                came += 1;
            }
            let (mut l, mut r) = ([0.0; STEP], [0.0; STEP]);
            kept.give(&mut l, &mut r, 1.0);
            heard += usize::from(l == [0.5; STEP]);
            assert!(heard == 0 || l == [0.5; STEP], "{step}");
        }
        assert!(kept.dry == 0 && heard > 3980, "{heard}");
    }

    #[test]
    fn what_comes_too_late_is_left_out() {
        let mut kept = Kept::new();
        for i in 0..100 {
            kept.put(&vec![[i as f32; 2]; 480]);
            assert!(kept.frames.len() <= MOST);
        }
        assert_eq!(kept.frames.back(), Some(&[99.0; 2]));
    }

    #[test]
    fn heads_samples_and_gains_are_read() {
        let head = |rate: u32, channels: u32, long: u32| {
            let mut h = *b"CSA1000000000000";
            h[4..8].copy_from_slice(&rate.to_le_bytes());
            h[8..12].copy_from_slice(&channels.to_le_bytes());
            h[12..].copy_from_slice(&long.to_le_bytes());
            header(&h)
        };
        assert_eq!((head(48_000, 2, 1920), head(48_000, 2, 0), head(0, 0, 0)), (Some(1920), Some(0), Some(0)));
        assert_eq!((head(44_100, 2, 4), head(48_000, 1, 4), head(48_000, 2, 3), head(48_000, 2, u32::MAX)), (None, None, None, None));
        assert_eq!(header(b"CSF1\0\0\0\0\0\0\0\0\0\0\0\0"), None);
        assert_eq!(frames(&[0, 0x40, 0, 0x80, 1]), [[0.5, -1.0]]);
        assert_eq!((gain(None), gain(Some("x")), gain(Some("0"))), (1.0, 1.0, 1.0));
        assert!((gain(Some("-6")) - 0.501).abs() < 0.001 && gain(Some("99")) == 10.0);
    }

    #[test]
    fn the_programs_sound_is_asked_for_and_kept() {
        let there = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let to = there.local_addr().unwrap();
        let program = std::thread::spawn(move || {
            let (mut s, _) = there.accept().unwrap();
            let mut asked = [0; 10];
            s.read_exact(&mut asked).unwrap();
            let mut out = b"CSA1".to_vec();
            for v in [48_000u32, 2, 0] {
                out.extend(v.to_le_bytes());
            }
            out.extend(b"CSA1");
            for v in [48_000u32, 2, 4] {
                out.extend(v.to_le_bytes());
            }
            out.extend([0, 0x40, 0, 0xc0]);
            s.write_all(&out).unwrap();
            asked
        });
        let mut spoke = false;
        // The program ends: an error, after what it sent was kept.
        assert!(follow(TcpStream::connect(to).unwrap(), || true, &mut spoke).is_err());
        assert_eq!((&program.join().unwrap(), spoke), (b"CARSOUND1\n", true));
        assert_eq!(kept().frames.pop_back(), Some([0.5, -0.5]));
        assert!(CAME.load(Ordering::Relaxed) > 0 && !wants());
    }
}
