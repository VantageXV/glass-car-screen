//! The game's TV for the car screen program: loads the video a channel is
//! showing, at the place it is at, plays its sound from the player's car, and
//! sends its picture to the program. This add-on's own; build 1.0.2.1 only.
//!
//! - What comes next is [`crate::cartvguide`]'s to say. The videos are the
//!   game's own files, opened and decoded by the game: nothing of them is kept.
//! - A video is asked for by the hash of its name as the title's scripts do it
//!   ([`OPEN`] with what [`wish`] makes), but without one of the eight slots
//!   scripts have, and as an instance of our own, so that no TV of the game's
//!   is moved. Runs in the title's frame, its scripts' lock held.
//! - The title's videos are at [`VIDEOS`]; one's player (at 8) has Bink's frame
//!   buffers at 0x58: how many, the sizes of the brightness and the colours,
//!   the last whole one, then 0x50 bytes for each: five planes of an address,
//!   how much of it is used and the bytes of a row. Bink decodes on the
//!   processor and writes the next one meanwhile, so the last is read in peace
//!   on a thread of ours ([`run`]).
//! - The program gets it as a station's logo: we connect and say `CARTV1`,
//!   then each picture is 16 bytes (`CST1`, width, height, 1 if its brightness
//!   goes from 0 to 255 and not from 16 to 235) and its I420. Width 0: none.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use crate::car::read_into;
use crate::carradio::{Title, number, pointer, read};
use crate::cartvguide::{self, Air, Guide, Memory, Now, Random, Video, joaat};

const VIDEOS: usize = 0x0916_5b98;
const COUNT: usize = 0x0918_7418;
const VIDEO: usize = 0x940;
/// In a video: its player and its handle.
const PLAYER: usize = 8;
const HANDLE: usize = 0x4c8;

const OPEN: usize = 0x0185_01e0;
const CLOSE: usize = 0x0175_b290;
const STATE_OF: usize = 0x0020_b840;
const START: usize = 0x0174_3c70;
const STOP: usize = 0x014a_5e70;
const SEEK: usize = 0x0184_ff80;
const AT: usize = 0x03a1_b830;
const SPEAKER: usize = 0x015a_0890;
const SPEAKER_VOLUME: usize = 0x0174_5e60;
const VOLUME: usize = 0x014a_4640;
const FRONT: usize = 0x0192_a2e0;
const AREA: usize = 0x020a_1960;
const AREA_OF: usize = 0x04f1_f810;
const PART_OF: usize = 0x04f9_3d60;
const STREAMER: usize = 0x04c0_7790;
const MODE: usize = 0x013a_fbc0;

const SITES: [(usize, &[u8]); 16] = [
    (OPEN, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x48, 0x81, 0x3a, 0xff, 0x3d, 0x00]),
    (CLOSE, &[0x48, 0x83, 0xec, 0x28, 0xe8, 0xc7, 0x68, 0x8f, 0xfe]),
    (STATE_OF, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x28, 0x44, 0x89, 0xc3, 0x89, 0xd6]),
    (START, &[0x48, 0x83, 0xec, 0x28, 0xe8, 0xe7, 0xde, 0x90, 0xfe]),
    (STOP, &[0x48, 0x83, 0xec, 0x28, 0xe8, 0xe7, 0xbc, 0xba, 0xfe]),
    (SEEK, &[0x48, 0x83, 0xec, 0x38, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x20, 0xc5, 0xf8, 0x28, 0xf1]),
    (AT, &[0x48, 0x83, 0xec, 0x28, 0xe8, 0x27, 0x63, 0x63, 0xfc]),
    (SPEAKER, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x44, 0x89, 0xc6, 0x48, 0x89, 0xd7]),
    (SPEAKER_VOLUME, &[0x56, 0x53, 0x48, 0x83, 0xec, 0x38, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x20]),
    (VOLUME, &[0x48, 0x83, 0xec, 0x38, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x20, 0xc5, 0xf8, 0x28, 0xf1]),
    (FRONT, &[0x56, 0x53, 0x48, 0x83, 0xec, 0x28, 0x44, 0x89, 0xc6, 0x89, 0xd3]),
    (AREA, &[0x56, 0x48, 0x81, 0xec, 0x60, 0x02, 0, 0]),
    (AREA_OF, &[0x85, 0xc9, 0x0f, 0x84]),
    (PART_OF, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x28, 0x85, 0xc9]),
    (STREAMER, &[0x48, 0x83, 0xec, 0x28, 0x48, 0x8b, 0x05, 0x45, 0xc5, 0xec, 0x05]),
    (MODE, &[0x53, 0x48, 0x83, 0xec, 0x20, 0xe8]),
];

/// The scripts' words for a speaker: "all of it", and their own of a TV's
/// that sounds everywhere.
const WHOLE: u32 = 0xbaaa_b8b6;
const EVERYWHERE: u32 = 0xe38f_cf16;
/// Tags the title keeps out: with its option for streaming on, and in the mode
/// its start asks for.
const LICENSED: u32 = 0x4fae_396a;
const NOT_IN_MODE_1: u32 = 0x027c_3494;

/// From one look at the video to the next, in ms.
const EVERY: u64 = 50;
/// The longest wait for a video to load, and from one try for the tables to
/// the next.
const LOADS: u64 = 8000;
const TABLES: Duration = Duration::from_secs(3);
/// The next video is loaded this long before the end, in s, and this close to
/// the end it is over.
const BEFORE: f32 = 6.0;
const ENDS: f32 = 0.08;
/// The most videos loaded only to learn how long they are, on the way to where
/// a channel is now; and the most passed over whose length is known.
const SKIPS: u32 = 3;
const PASSED: usize = 200;
/// A video's player that is playing.
const PLAYS: u8 = 9;

/// The names of the networks, by one of the videos each shows of itself.
const NETWORKS: [(&str, &[&str]); 4] = [
    ("Weazel", &["tv/brnd_wzl_idnt_long", "tv/brnd_wzl_idnt_shrt", "tv/brnd_wzl_break"]),
    ("Vice Life", &["tv/brnd_vl_idnt_beac", "tv/brnd_vl_idnt_cltr", "tv/brnd_vl_idnt_nght", "tv/brnd_vl_idnt_shop", "tv/brnd_vl_idnt_wetl"]),
    ("Mega", &["tv/brnd_mega_idnt_long", "tv/brnd_mega_idnt_shrt", "tv/brnd_mega_break"]),
    ("Sports", &["tv/sprt/bskt/brnd_sprt_idnt_long", "tv/sprt/bskt/brnd_sprt_idnt_shrt"]),
];

struct Game;

impl Memory for Game {
    fn read(&self, at: usize, to: &mut [u8]) -> bool {
        read_into(at, to)
    }
}

/// The tables, and of each channel what the program is told.
struct Tables {
    guide: Guide,
    channels: Vec<(usize, String)>,
}

/// What the program asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Asked {
    /// The TV is open, on this channel (0: the one it chooses).
    channel: Option<u32>,
    /// In percent.
    volume: u32,
}

/// What the program is told.
#[derive(Clone, Debug, Default, PartialEq)]
struct Told {
    on: u32,
    /// "load", "play" or "none" (with nothing to show).
    state: &'static str,
    /// Where in it and how long, in s, and what kind of thing it is.
    at: u32,
    long: u32,
    kind: &'static str,
    /// The channels, those received here first, and how many these are.
    channels: Vec<(u32, String)>,
    here: usize,
}

/// A video of the title's we opened.
#[derive(Clone, Copy, Debug)]
struct Opened {
    handle: u32,
    id: u32,
    since: u64,
}

/// A channel's own time: what it shows, and since when (ms; can lie ahead).
#[derive(Default)]
struct Goes {
    air: Air,
    video: Option<(u32, u64)>,
}

struct Set {
    random: Random,
    goes: BTreeMap<u32, Goes>,
    shown: BTreeMap<u32, u32>,
    long: BTreeMap<u32, f32>,
    /// Videos that did not load.
    bad: Vec<u32>,
    on: u32,
    now: Option<Opened>,
    plays: bool,
    /// Skipped so far to come to now.
    skips: u32,
    next: Option<Opened>,
    /// The speaker's car and volume.
    speaker: Option<(usize, u32)>,
    here: Vec<u32>,
    looked: u64,
}

/// The image, 0 while there is no TV.
static BASE: AtomicUsize = AtomicUsize::new(0);
static ASKED: Mutex<Asked> = Mutex::new(Asked { channel: None, volume: 100 });
static TOLD: Mutex<Option<Told>> = Mutex::new(None);
static TABLE: Mutex<Option<Arc<Tables>>> = Mutex::new(None);
/// The handle of the video whose picture is shown, 0 without one.
static SHOWS: AtomicU32 = AtomicU32::new(0);
static WORK: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
static SET: Mutex<Option<Set>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `base`: where build 1.0.2.1 is mapped, `crate::carradio` in use there.
pub(crate) fn install(base: usize) {
    if std::env::var("LARP_CAR_SCREEN_TV").as_deref().map(str::trim) == Ok("0") {
        return;
    }
    let other = SITES.iter().chain(&cartvguide::SITES).find(|(rva, code)| {
        let mut there = [0u8; 16];
        !(read_into(base + rva, &mut there[..code.len()]) && crate::hands::same(base + rva, &there[..code.len()], code))
    });
    if let Some((rva, _)) = other {
        tracing::warn!("car screen TV: unexpected code at title+{rva:#x}: there is no TV on the car screen");
        return;
    }
    match std::thread::Builder::new().name("car screen TV".into()).spawn(move || run(base)) {
        Ok(_) => BASE.store(base, Ordering::Release),
        Err(e) => tracing::warn!(error = %e, "car screen TV: no thread for its picture"),
    }
}

/// The program's wish: the TV on a channel (its id in hex, "" for any), or none
/// ("off"), and its volume in percent.
pub(crate) fn ask(channel: &str, volume: Option<u64>) {
    let mut asked = lock(&ASKED);
    let channel = match channel {
        "off" => None,
        id => Some(u32::from_str_radix(id, 16).unwrap_or(0)),
    };
    let new = Asked { channel, volume: volume.map_or(asked.volume, |v| v.min(100) as u32) };
    if new != *asked {
        tracing::info!(?new, "car screen TV: asked for");
        *asked = new;
        drop(asked);
        *lock(&WORK.0) = true;
        WORK.1.notify_all();
    }
}

/// The program is gone, and nobody watches.
pub(crate) fn gone() {
    let volume = u64::from(lock(&ASKED).volume);
    ask("off", Some(volume));
}

/// For the program: `{"on":"0a1b2c3d","state":"play","at":5,"of":30,"kind":"ad","here":2,"channels":[["0a1b2c3d","Weazel"]]}`.
pub(crate) fn told() -> Option<String> {
    if BASE.load(Ordering::Relaxed) == 0 {
        return None;
    }
    let told = lock(&TOLD).clone().unwrap_or_default();
    let channels: Vec<String> = told.channels.iter().map(|(id, name)| format!("[\"{id:08x}\",\"{name}\"]")).collect();
    Some(format!(
        "{{\"on\":\"{:08x}\",\"state\":\"{}\",\"at\":{},\"of\":{},\"kind\":\"{}\",\"here\":{},\"channels\":[{}]}}",
        told.on,
        told.state,
        told.at,
        told.long,
        told.kind,
        told.here,
        channels.join(",")
    ))
}

/// `message` with what [`told`] says.
pub(crate) fn with_tv(message: String, tv: Option<&str>) -> String {
    match (tv, message.strip_suffix('}')) {
        (Some(tv), Some(rest)) => format!("{rest},\"tv\":{tv}}}"),
        _ => message,
    }
}

/// The names of the channels that are the game's TV: a network's, and with a
/// number if it has several.
fn named(guide: &Guide) -> Vec<(usize, String)> {
    let mut all = Vec::new();
    for (n, channel) in guide.channels.iter().enumerate() {
        let reach = guide.reach(channel);
        let own = NETWORKS.iter().find(|(_, videos)| videos.iter().any(|v| reach.contains(&joaat(v))));
        tracing::info!(
            channel = format_args!("{:08x}", channel.id),
            network = own.map_or("", |o| o.0),
            tag = format_args!("{:08x}", channel.network),
            slots = channel.slots.len(),
            videos = reach.len(),
            "car screen TV: a channel"
        );
        if !reach.is_empty() {
            all.push((n, own.map_or("Channel", |o| o.0).to_owned()));
        }
    }
    let same = |name: &str, all: &[(usize, String)]| all.iter().filter(|a| a.1 == name).count();
    let plain = all.clone();
    for i in 0..all.len() {
        if same(&plain[i].1, &plain) > 1 || plain[i].1 == "Channel" {
            all[i].1 = format!("{} {}", plain[i].1, same(&plain[i].1, &plain[..=i]));
        }
    }
    all
}

/// What the title's scripts say of a video they want: its name's hash, an
/// instance of its own, no more.
fn wish(id: u32) -> [u8; 0x78] {
    let mut w = [0u8; 0x78];
    w[..4].copy_from_slice(&id.to_le_bytes());
    w[4] = 0x2b;
    w[0x2a] = 1;
    w[0x2c] = 1;
    w[0x58..].fill(0xff);
    w
}

/// Decibels for a volume in percent, as the title takes them.
fn decibels(percent: u32) -> f32 {
    if percent == 0 { -100.0 } else { (20.0 * (percent as f32 / 100.0).log10()).max(-100.0) }
}

/// The title's calls for a video.
struct Videos<'a>(&'a Title);

impl Videos<'_> {
    fn open(&self, id: u32) -> u32 {
        let (mut handle, what) = (0u32, wish(id));
        // SAFETY: as at 0x3c284a0 (see `SITES`); what it wants is whole, and
        // `handle` is ours.
        unsafe { std::mem::transmute::<usize, extern "system" fn(*mut u32, *const u8)>(self.0.base + OPEN)(&raw mut handle, what.as_ptr()) };
        handle
    }

    fn close(&self, handle: u32) {
        self.0.call1(STOP, handle as usize);
        self.0.call1(CLOSE, handle as usize);
    }

    /// Loaded (2), loading (1), or not there.
    fn state(&self, handle: u32) -> u32 {
        // SAFETY: as at 0xdc57c0.
        unsafe { std::mem::transmute::<usize, extern "system" fn(u32, u32, u32) -> u32>(self.0.base + STATE_OF)(handle, 0, 0) }
    }

    /// `rva`, a function of a handle and a number.
    fn set(&self, rva: usize, handle: u32, to: f32) {
        // SAFETY: SEEK (seconds) or VOLUME (0 to 1).
        unsafe { std::mem::transmute::<usize, extern "system" fn(u32, f32)>(self.0.base + rva)(handle, to) }
    }

    fn at(&self, handle: u32) -> f32 {
        // SAFETY: a function of a handle.
        unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> f32>(self.0.base + AT)(handle) }
    }

    fn sound(&self, handle: u32, car: usize, percent: u32, new: bool) {
        // SAFETY: as at 0x1745e00 and 0x192a2b0; `car` is the player's car,
        // looked up this frame.
        unsafe {
            if everywhere() {
                if new {
                    std::mem::transmute::<usize, extern "system" fn(u32, u32, u32)>(self.0.base + FRONT)(handle, 1, EVERYWHERE);
                }
                self.set(VOLUME, handle, percent as f32 / 100.0);
                return;
            }
            if new {
                std::mem::transmute::<usize, extern "system" fn(u32, usize, u32)>(self.0.base + SPEAKER)(handle, car, WHOLE);
                self.set(VOLUME, handle, 1.0);
            }
            std::mem::transmute::<usize, extern "system" fn(u32, usize, f32, u32)>(self.0.base + SPEAKER_VOLUME)(handle, car, decibels(percent), 1);
        }
    }
}

/// `LARP_CAR_SCREEN_TV_SOUND=everywhere`: not from the car.
fn everywhere() -> bool {
    static SAYS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SAYS.get_or_init(|| std::env::var("LARP_CAR_SCREEN_TV_SOUND").is_ok_and(|v| v.trim().eq_ignore_ascii_case("everywhere")))
}

/// Whether a video of this length is as good as over after so long, in s.
fn over(length: f32, past: f32) -> bool {
    past >= length - (length / 4.0).min(1.0)
}

/// The address of the video with a handle.
fn video(base: usize, handle: u32) -> Option<usize> {
    let count = number(base + COUNT)?.min(256) as usize;
    (0..count).map(|n| base + VIDEOS + n * VIDEO).find(|&v| number(v + HANDLE) == Some(handle))
}

/// A video's length in seconds.
fn long(base: usize, handle: u32) -> Option<f32> {
    let player = pointer(video(base, handle)? + PLAYER)?;
    let fps = f32::from_bits(number(player + 0x204)?);
    let frames = number(player + 0x208)?;
    let long = frames as f32 / fps;
    (fps > 1.0 && fps < 250.0 && long > 0.0 && long < 7200.0).then_some(long)
}

/// The channels received at a place, as the title keeps them for its areas.
fn received(title: &Title, car: usize) -> Vec<u32> {
    #[repr(align(16))]
    struct At([u8; 16]);
    let Some(at) = read::<16>(car + 0x70).map(At) else { return Vec::new() };
    let area = title.call1(AREA, at.0.as_ptr() as usize) as u32;
    let found = || {
        let area = Some(title.call1(AREA_OF, area as usize)).filter(|&a| a != 0)?;
        let (many, parts) = (number(area + 0x24)?, pointer(area + 0x28)?);
        // SAFETY: as at 0x3e9a2c8.
        let part = unsafe { std::mem::transmute::<usize, extern "system" fn(u32, usize, u32) -> usize>(title.base + PART_OF)(many, parts, 0x6a) };
        let (many, from) = (number(Some(part).filter(|&p| p != 0)? + 0xc)?, pointer(part + 0x10)?);
        Some((0..many.min(64) as usize).filter_map(|n| number(from + n * 16 + 8)).filter(|&id| id != 0).collect())
    };
    if area == 0 { Vec::new() } else { found().unwrap_or_default() }
}

impl Set {
    fn new() -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_nanos() as u64) | 1;
        Self {
            random: Random(seed),
            goes: BTreeMap::new(),
            shown: BTreeMap::new(),
            long: BTreeMap::new(),
            bad: Vec::new(),
            on: 0,
            now: None,
            plays: false,
            skips: 0,
            next: None,
            speaker: None,
            here: Vec::new(),
            looked: 0,
        }
    }

    fn close(&mut self, videos: &Videos) {
        SHOWS.store(0, Ordering::Release);
        for o in [self.now.take(), self.next.take()].into_iter().flatten().filter(|o| o.handle != 0) {
            videos.close(o.handle);
        }
        (self.plays, self.speaker) = (false, None);
    }

    /// The next video of the channel that is on.
    fn choose(&mut self, title: &Title, tables: &Tables) -> Option<u32> {
        let channel = tables.guide.channels.iter().find(|c| c.id == self.on)?;
        let mut never = Vec::new();
        if title.call1(STREAMER, 0) & 0xff != 0 {
            never.push(LICENSED);
        }
        if title.call1(MODE, 0) & 0xff == 1 {
            never.push(NOT_IN_MODE_1);
        }
        let (base, bad) = (title.base, &self.bad);
        let may = |id: u32, v: &Video| !bad.contains(&id) && cartvguide::come_true(&Game, base, v.condition);
        let mut now = Now { guide: &tables.guide, random: &mut self.random, never: &never, may: &may, shown: &self.shown, long: &self.long };
        let id = self.goes.entry(self.on).or_default().air.next(channel, &mut now)?;
        *self.shown.entry(id).or_default() += 1;
        Some(id)
    }

    /// On to the channel's next video, from `since` on; the one loaded for it
    /// if there is one.
    fn go_on(&mut self, title: &Title, tables: &Tables, since: u64, ms: u64) {
        let videos = Videos(title);
        if let Some(old) = self.now.take().filter(|o| o.handle != 0) {
            videos.close(old.handle);
        }
        (self.plays, self.speaker) = (false, None);
        let mut since = since;
        self.now = self.next.take().map(|o| Opened { since: ms, ..o }).or_else(|| {
            let mut id = self.choose(title, tables)?;
            // Over by now, as far as is known: no need to load it.
            for _ in 0..PASSED {
                let Some(&length) = self.long.get(&id).filter(|&&l| l > 0.0 && over(l, ms.saturating_sub(since) as f32 / 1000.0)) else { break };
                since += (length * 1000.0) as u64;
                id = self.choose(title, tables)?;
            }
            Some(Opened { handle: videos.open(id), id, since: ms })
        });
        self.goes.entry(self.on).or_default().video = self.now.map(|o| (o.id, since));
    }

    fn step(&mut self, title: &Title, tables: &Tables, car: usize, asked: Asked, ms: u64) -> Told {
        let videos = Videos(title);
        if ms >= self.looked + 2000 || self.looked == 0 {
            self.looked = ms;
            let here = received(title, car);
            if here != self.here {
                tracing::info!(channels = ?here.iter().map(|id| format!("{id:08x}")).collect::<Vec<_>>(), "car screen TV: received here");
                self.here = here;
            }
        }
        let all = || tables.channels.iter().map(|(n, name)| (tables.guide.channels[*n].id, name.clone()));
        let (mut channels, others): (Vec<_>, Vec<_>) = all().partition(|c| self.here.contains(&c.0));
        let here = channels.len();
        channels.extend(others);
        let wants = asked.channel.filter(|id| channels.iter().any(|c| c.0 == *id)).or(channels.iter().map(|c| c.0).find(|&id| id == self.on)).or(channels.first().map(|c| c.0)).unwrap_or(0);
        if wants != self.on {
            self.close(&videos);
            (self.on, self.skips) = (wants, 0);
        }
        let mut told = Told { on: self.on, state: "none", here, channels, ..Told::default() };
        if self.on == 0 {
            return told;
        }
        told.state = "load";
        let Some(now) = self.now else {
            // Where the channel is by now, or its first video.
            match self.goes.get(&self.on).and_then(|g| g.video) {
                Some((id, since)) if self.long.get(&id).is_some_and(|&l| l > 0.0 && over(l, ms.saturating_sub(since) as f32 / 1000.0)) => {
                    let ended = since + (self.long[&id] * 1000.0) as u64;
                    self.go_on(title, tables, ended, ms);
                }
                Some((id, _)) if !self.bad.contains(&id) => self.now = Some(Opened { handle: videos.open(id), id, since: ms }),
                _ => self.go_on(title, tables, ms, ms),
            }
            if self.now.is_none() {
                told.state = "none";
            }
            return told;
        };
        let since = self.goes.get(&self.on).and_then(|g| g.video).map_or(ms, |v| v.1);
        if !self.plays {
            let state = if now.handle == 0 { 0 } else { videos.state(now.handle) };
            if state != 2 {
                if state == 0 && ms > now.since + 500 || ms > now.since + LOADS {
                    tracing::warn!(video = format_args!("{:08x}", now.id), handle = now.handle, state, "car screen TV: a video did not load");
                    self.bad.push(now.id);
                    self.go_on(title, tables, ms, ms);
                }
                return told;
            }
            let length = long(title.base, now.handle).unwrap_or(0.0);
            self.long.insert(now.id, length);
            let past = ms.saturating_sub(since) as f32 / 1000.0;
            if length > 0.0 && over(length, past) {
                // It is over by now: on to the one after.
                self.skips += 1;
                let from = if self.skips > SKIPS { ms } else { since + (length * 1000.0) as u64 };
                self.go_on(title, tables, from, ms);
                return told;
            }
            if past > 0.3 {
                videos.set(SEEK, now.handle, past);
            }
            videos.0.call1(START, now.handle as usize);
            (self.plays, self.skips) = (true, 0);
            SHOWS.store(now.handle, Ordering::Release);
            *lock(&WORK.0) = true;
            WORK.1.notify_all();
            tracing::info!(video = format_args!("{:08x}", now.id), channel = format_args!("{:08x}", self.on), at = past, length, "car screen TV: a video plays");
        }
        if self.speaker != Some((car, asked.volume)) {
            videos.sound(now.handle, car, asked.volume, self.speaker.is_none_or(|s| s.0 != car));
            self.speaker = Some((car, asked.volume));
        }
        let length = self.long.get(&now.id).copied().unwrap_or(0.0);
        let at = videos.at(now.handle).clamp(0.0, 7200.0);
        // The channel's time is the video's: it stands still with the game's.
        if let Some(v) = self.goes.get_mut(&self.on).and_then(|g| g.video.as_mut()) {
            v.1 = ms.saturating_sub((at * 1000.0) as u64);
        }
        if length > 0.0 && at > length - BEFORE && self.next.is_none() {
            self.next = self.choose(title, tables).map(|id| Opened { handle: videos.open(id), id, since: ms });
        }
        let stands = video(title.base, now.handle).and_then(|v| pointer(v + PLAYER)).and_then(|p| read::<1>(p + 0x1c4)).is_none_or(|s| s[0] != PLAYS);
        if length > 0.0 && (at >= length - ENDS || stands && at > length - 1.0) || length == 0.0 && stands && ms > now.since + LOADS {
            self.go_on(title, tables, ms, ms);
            return Told { state: "play", ..told };
        }
        let tags = tables.guide.videos.get(&now.id).map_or(&[][..], |v| &v.is.all);
        let kind = [("ad", "ad"), ("news", "news"), ("sports", "sports")].iter().find(|k| tags.contains(&joaat(k.0))).map_or("", |k| k.1);
        Told { state: "play", at: at as u32, long: length as u32, kind, ..told }
    }
}

/// On a thread of the title's, during its frame, with none of its locks held.
pub fn frame() {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let (base, ms) = (BASE.load(Ordering::Acquire), crate::carsound::ms());
    if base == 0 || ms < LAST.load(Ordering::Relaxed) + EVERY {
        return;
    }
    LAST.store(ms, Ordering::Relaxed);
    let mut set = lock(&SET);
    let asked = *lock(&ASKED);
    // (Without a listed car or with its screen off there is nobody to watch.)
    let place = crate::carradio::place().0;
    let car = place.car.filter(|&(at, handle)| place.usable && read::<1>(at + 0x30) == Some([crate::vehicle::ENTITY_TYPE_VEHICLE]) && number(at + 0x9c) == Some(handle));
    let tables = lock(&TABLE).clone();
    let (Some((car, _)), Some(_), Some(tables)) = (car, asked.channel, tables) else {
        if let Some(set) = set.as_mut().filter(|s| s.now.is_some()) {
            // SAFETY: SITES says this is the image the places are of; a title's
            // thread, during its frame.
            let title = unsafe { Title::enter(base) };
            set.close(&Videos(&title));
            tracing::info!("car screen TV: off");
        }
        *lock(&TOLD) = asked.channel.map(|_| Told { state: "load", ..Told::default() });
        return;
    };
    // SAFETY: as above.
    let title = unsafe { Title::enter(base) };
    let told = set.get_or_insert_with(Set::new).step(&title, &tables, car, asked, ms);
    drop(title);
    *lock(&TOLD) = Some(told);
}

/// A picture of a video: its size, and its brightness and colours one after
/// the other (I420).
struct Picture {
    number: u32,
    wide: u32,
    high: u32,
    planes: Vec<u8>,
}

/// The last whole picture of the player at `player`, if it is another than
/// `last`.
fn picture(m: &impl Memory, player: usize, last: Option<u32>) -> Option<Picture> {
    let number = m.number(player + 0x6c)?;
    if last == Some(number) {
        return None;
    }
    let n = |at: usize| m.number(player + at);
    let (total, sizes) = (n(0x58)?, [n(0x5c)?, n(0x60)?, n(0x64)?, n(0x68)?]);
    let (wide, high) = (n(0x1f8)?.min(sizes[0]) & !1, n(0x1fc)?.min(sizes[1]) & !1);
    if number >= total || total > 8 || !(16..=4096).contains(&wide) || !(16..=2304).contains(&high) || sizes[2] * 2 < wide || sizes[3] * 2 < high {
        return None;
    }
    let mut planes = Vec::with_capacity((wide * high * 3 / 2) as usize);
    // (Bink has the red difference first.)
    for (plane, w, h) in [(0, wide, high), (2, wide / 2, high / 2), (1, wide / 2, high / 2)] {
        let at = player + 0x70 + number as usize * 0x50 + plane * 16;
        let (from, pitch) = (m.pointer(at)?, m.number(at + 12)? as usize);
        let (w, h) = (w as usize, h as usize);
        if pitch < w || pitch > 16384 {
            return None;
        }
        let mut rows = vec![0; pitch * (h - 1) + w];
        m.read(from, &mut rows).then_some(())?;
        rows.chunks(pitch).for_each(|row| planes.extend_from_slice(&row[..w]));
    }
    // (Bink went on meanwhile, twice: it may be half of another.)
    (m.number(player + 0x6c)? == number || total > 2).then_some(Picture { number, wide, high, planes })
}

/// The thread that reads the tables, and the pictures and sends them.
fn run(base: usize) {
    let mut link: Option<TcpStream> = None;
    loop {
        {
            let work = lock(&WORK.0);
            let mut work = WORK.1.wait_timeout_while(work, Duration::from_secs(2), |w| !*w).unwrap_or_else(|e| e.into_inner()).0;
            *work = false;
        }
        while lock(&ASKED).channel.is_some() {
            if lock(&TABLE).is_none() {
                let Some((guide, unknown)) = Guide::read(&Game, base) else {
                    tracing::info!("car screen TV: the game has no channels loaded yet");
                    std::thread::sleep(TABLES);
                    continue;
                };
                tracing::info!(channels = guide.channels.len(), programmes = guide.programmes.len(), videos = guide.videos.len(), unknown, "car screen TV: the game's tables are read");
                let channels = named(&guide);
                *lock(&TABLE) = Some(Arc::new(Tables { guide, channels }));
            }
            let handle = SHOWS.load(Ordering::Acquire);
            if handle == 0 {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            if let Err(e) = show(base, handle, &mut link) {
                tracing::warn!(error = %e, "car screen TV: the program does not take its picture");
                link = None;
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        // (It hangs up: the program forgets the picture.)
        link = None;
    }
}

/// Sends one video's pictures until another is shown.
fn show(base: usize, handle: u32, link: &mut Option<TcpStream>) -> io::Result<()> {
    let (mut last, mut sent, mut dark, mut said) = (None, 0u32, 0u32, false);
    while SHOWS.load(Ordering::Acquire) == handle {
        let player = video(base, handle).and_then(|v| pointer(v + PLAYER));
        let Some(p) = player.and_then(|p| picture(&Game, p, last)) else {
            if !said && sent == 0 && last.is_none() {
                said = true;
                let has = player.map(|p| [0x58, 0x5c, 0x60, 0x64, 0x68, 0x6c, 0x1f8, 0x1fc, 0x208].map(|o| number(p + o).unwrap_or(u32::MAX)));
                tracing::info!(?has, "car screen TV: no picture of it yet");
            }
            std::thread::sleep(Duration::from_millis(4));
            continue;
        };
        last = Some(p.number);
        if sent == 0 {
            tracing::info!(wide = p.wide, high = p.high, "car screen TV: its first picture");
        }
        // Black is 16 in most videos; one with much below has all of the range.
        let (y, few) = (&p.planes[..(p.wide * p.high) as usize], (p.wide * p.high / 200) as usize);
        dark += u32::from(y.iter().step_by(7).filter(|&&v| v < 8).count() * 7 > few);
        let full = dark * 2 > sent.min(20) + 1;
        sent = sent.saturating_add(1);
        let to = match link {
            Some(to) => to,
            None => {
                let to = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, crate::carscreen::PICTURES)), Duration::from_secs(2))?;
                to.set_nodelay(true)?;
                to.set_write_timeout(Some(Duration::from_secs(2)))?;
                let to = link.insert(to);
                to.write_all(b"CARTV1\n")?;
                to
            }
        };
        let mut head = *b"CST1............";
        for (n, v) in [p.wide, p.high, u32::from(full)].into_iter().enumerate() {
            head[4 + n * 4..8 + n * 4].copy_from_slice(&v.to_le_bytes());
        }
        to.write_all(&head)?;
        to.write_all(&p.planes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Some of memory, from an address on.
    struct Part(usize, Vec<u8>);

    impl Memory for Part {
        fn read(&self, at: usize, to: &mut [u8]) -> bool {
            let from = at.checked_sub(self.0).and_then(|o| self.1.get(o..o + to.len()));
            from.map(|b| to.copy_from_slice(b)).is_some()
        }
    }

    impl Part {
        fn put(&mut self, at: usize, v: &[u8]) {
            self.1[at..at + v.len()].copy_from_slice(v);
        }
    }

    #[test]
    fn a_picture_is_the_last_whole_one_without_what_is_beside_it() {
        const HERE: usize = 0x10_0000;
        let mut m = Part(HERE, vec![0; 0x2_0000]);
        for (o, v) in [(0x58, 3u32), (0x5c, 32), (0x60, 24), (0x64, 16), (0x68, 12), (0x6c, 1), (0x1f8, 30), (0x1fc, 18)] {
            m.put(o, &v.to_le_bytes());
        }
        for (plane, w, value) in [(0usize, 32u32, 10u8), (1, 16, 20), (2, 16, 30)] {
            let (d, pitch, to) = (0x70 + 0x50 + plane * 16, w + 16, 0x1000 * (plane + 1));
            m.put(d, &((HERE + to) as u64).to_le_bytes());
            m.put(d + 12, &pitch.to_le_bytes());
            for y in 0..24 {
                m.put(to + y * pitch as usize, &vec![value; w as usize]);
            }
        }
        let p = picture(&m, HERE, None).unwrap();
        assert_eq!((p.number, p.wide, p.high, p.planes.len()), (1, 30, 18, 30 * 18 * 3 / 2));
        assert!(p.planes[..540].iter().all(|&v| v == 10) && p.planes[540..675].iter().all(|&v| v == 30) && p.planes[675..].iter().all(|&v| v == 20));
        assert!(picture(&m, HERE, Some(1)).is_none());
        // Not there, or not what it should be.
        m.put(0x6c, &3u32.to_le_bytes());
        assert!(picture(&m, HERE, None).is_none());
        m.put(0x6c, &0u32.to_le_bytes());
        assert!(picture(&m, HERE, None).is_none());
        assert!(picture(&m, HERE + 0x1_ff00, None).is_none());
    }

    #[test]
    fn volumes_and_ends() {
        assert_eq!((decibels(100), decibels(0)), (0.0, -100.0));
        assert!((decibels(50) + 6.02).abs() < 0.01);
        assert!(over(30.0, 29.1) && !over(30.0, 28.9) && !over(1.0, 0.0) && over(1.0, 0.8));
        assert_eq!(with_tv("{\"a\":1}".into(), Some("{}")), "{\"a\":1,\"tv\":{}}");
        assert_eq!(with_tv("{\"a\":1}".into(), None), "{\"a\":1}");
    }
}
