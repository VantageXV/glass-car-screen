//! The radio's on demand episodes, for the car screen program: which there
//! are, which plays and where in it, their covers, and the program's wish for
//! one of them or for another place in it. This add-on's own; build 1.0.2.1
//! only.
//!
//! Runs in `crate::carradio`'s frame, with the lock held that the title's
//! script commands hold, and only calls what those commands call:
//! - On demand is a station of its own ([`MEDIA`], "Media Player"). Its
//!   settings have track lists (their number at 0x3c, 12 bytes each from 0x40);
//!   those the player has unlocked are in a list of the title's
//!   ([`UNLOCKED`], ids). A list still locked has 1 in the low two bits of
//!   its flags at 1.
//! - A list (kind 0x11) has its tracks' references from 0x4c, their number
//!   (u16) at 0x48, or shares another's (kind 2, by the reference at 0x44).
//! - A track (kind 0xf) has its sound's reference at 0xc. The object
//!   `RTT_<sound's name>` (kind 0x13) has the numbers of its texts, as
//!   `crate::carradio` reads them of a track that plays.
//! - [`ADD`] puts a list at the front of the station's queue and starts it, as
//!   the scripts do; [`SEEK`] is their "skip to time".
//! - A picture's key is the hash of its name ([`key`]), and the shows' are
//!   called `audio_podcast_<show>`.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::car::read_into;
use crate::carradio::{Title, number, pointer, read};
use crate::vehicle::ptr_ok;

pub(crate) const MEDIA: u32 = 0x4854_8c26;

const RADIO: usize = 0x0ab5_cdf8;
const STATION: usize = 0x009c_9040;
const STORE: usize = 0x04dd_b100;
const NAMED: usize = 0x0517_1e80;
const HANDLE: usize = 0x04dd_3330;
const HANDLED: usize = 0x04dd_3360;
const ALIAS: usize = 0x0508_65c0;
const IS_KIND: usize = 0x04dd_33e0;
const OF_KIND: usize = 0x04dd_3550;
const NAMED_OF_KIND: usize = 0x04e7_e0f0;
const NAME_OF: usize = 0x04e6_6270;
const LENGTH: usize = 0x00e1_0050;
const POSITION: usize = 0x051d_3b90;
const DURATION: usize = 0x04fc_4550;
const ADD: usize = 0x0246_0d90;
const SEEK: usize = 0x0246_0b30;
/// The unlocked lists: their number and where they are.
const UNLOCKED: [usize; 2] = [0x075a_0e3c, 0x075a_0e40];

/// The code the places above were read from.
const SITES: [(usize, &[u8]); 22] = [
    (STATION, &[0x56, 0x48, 0x83, 0xec, 0x20, 0x81, 0xfa, 0x68, 0x35, 0xe2, 0xeb]),
    (STORE, &[0x48, 0x63, 0xc1, 0x48, 0x8d, 0x15]),
    (NAMED, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x4c, 0x89, 0xc6, 0x41, 0xb8, 0xff, 0xff, 0xff, 0xff]),
    (HANDLE, &[0x56, 0x48, 0x83, 0xec, 0x30, 0x48, 0x89, 0xd6]),
    (HANDLED, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x4c, 0x89, 0xc6, 0x48, 0x89, 0xcf, 0xe8]),
    (ALIAS, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x38, 0x48, 0x89, 0xce]),
    (IS_KIND, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x85, 0xd2, 0x74]),
    (OF_KIND, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x44, 0x89, 0xc7]),
    (NAMED_OF_KIND, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x45, 0x31, 0xc9]),
    (NAME_OF, &[0x48, 0x83, 0xec, 0x38, 0x48, 0x8d, 0x54, 0x24, 0x2c, 0xe8]),
    (LENGTH, &[0x56, 0x48, 0x81, 0xec, 0x20, 0x01, 0, 0, 0x8b, 0x05]),
    (POSITION, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x38]),
    (DURATION, &[0x48, 0x83, 0xec, 0x38, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x20]),
    (ADD, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xc8]),
    (SEEK, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x38, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x20]),
    // "Skip to time": the manager. "Is it the Media Player".
    (0x04c0_2a6c, &[0x48, 0x8b, 0x0d, 0x85, 0xa3, 0xf5, 0x05]),
    (0x051c_3bb5, &[0x81, 0x79, 0x08, 0x26, 0x8c, 0x54, 0x48]),
    // The unlocked lists and a list's lock; what ADD reads of a list, and
    // where it puts the queue's entries.
    (0x0246_1b5c, &[0x48, 0x8b, 0x05, 0xdd, 0xf2, 0x13, 0x05, 0x8b, 0x0d, 0xd3, 0xf2, 0x13, 0x05]),
    (0x0246_11a0, &[0x41, 0x0f, 0xb7, 0x7f, 0x48]),
    (0x0246_140a, &[0x29, 0xf8, 0x89, 0x86, 0xf0, 0x05, 0, 0]),
    // A track's length, and its texts.
    (0x011b_0cda, &[0x8b, 0x48, 0x0c, 0xe8]),
    (0x011b_0d92, &[0x0f, 0x84, 0xb5, 0, 0, 0]),
];

/// The most lists, tracks of one, and pairs of a track's texts looked at.
const LISTS: usize = 256;
const TRACKS: usize = 128;
const PAIRS: usize = 64;
/// From one reading of the lists to the next, and from one look for a show's
/// cover to the next, in ms.
const AGAIN: u64 = 15_000;
const COVERS: u64 = 1000;
/// The most episodes told: one message holds them all.
const EPISODES: usize = 200;
/// Shorter ones are jingles.
const SHORT: u32 = 45_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Episode {
    /// Its sound's reference, by which the program names it.
    pub id: u32,
    pub show: String,
    pub title: String,
    /// In seconds.
    pub long: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Now {
    /// The one that plays (0: none), where in it and how long it is, in s.
    id: u32,
    at: u32,
    long: u32,
    show: String,
    all: Vec<Episode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wish {
    Play(u32),
    Seek(u32),
}

/// The image, 0 while this is left alone.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The program shows the section.
static SHOWN: AtomicBool = AtomicBool::new(false);
static WISH: Mutex<Option<Wish>> = Mutex::new(None);
static NOW: Mutex<Option<Now>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `base`: where build 1.0.2.1 is mapped, `crate::carradio` in use there.
pub(crate) fn install(base: usize) {
    if std::env::var("LARP_CAR_SCREEN_ON_DEMAND").as_deref().map(str::trim) == Ok("0") {
        return;
    }
    let other = SITES.iter().find(|(rva, code)| {
        let mut there = [0u8; 16];
        !(read_into(base + rva, &mut there[..code.len()]) && crate::hands::same(base + rva, &there[..code.len()], code))
    });
    match other {
        Some((rva, _)) => tracing::warn!("on demand: unexpected code at title+{rva:#x}: the car screen does not list the episodes"),
        None => BASE.store(base, Ordering::Release),
    }
}

/// Whether the program shows the section.
pub(crate) fn shown(yes: bool) {
    if SHOWN.swap(yes, Ordering::Relaxed) != yes {
        tracing::info!(yes, "on demand: the car screen's section");
    }
}

/// A command of the program: `play 0a1b2c3d` or `seek 125`. False: neither.
pub(crate) fn ask(name: &str) -> bool {
    let wish = match name.split_once(' ') {
        Some(("play", id)) => u32::from_str_radix(id, 16).ok().map(Wish::Play),
        Some(("seek", at)) => at.parse().ok().map(Wish::Seek),
        _ => return false,
    };
    if let Some(wish) = wish.filter(|_| BASE.load(Ordering::Relaxed) != 0) {
        tracing::info!(?wish, "on demand: asked for by the car screen");
        *lock(&WISH) = Some(wish);
    }
    true
}

pub(crate) fn take() -> Option<Wish> {
    lock(&WISH).take()
}

pub(crate) fn forget() {
    *lock(&NOW) = None;
}

/// The picture for the radio's station: the show's while on demand plays.
pub(crate) fn picture(station: u32) -> u32 {
    if station != MEDIA {
        return station;
    }
    lock(&NOW).as_ref().filter(|n| !n.show.is_empty()).map_or(station, |n| cover(&n.show))
}

/// For the program: `{"now":"0a1b2c3d","at":12,"of":1800,"list":[["0a1b2c3d","Show","Title",1800,"art"]]}`.
pub(crate) fn told() -> Option<String> {
    let mut now = lock(&NOW).clone()?;
    // (An older program reads short messages only.)
    if !SHOWN.load(Ordering::Relaxed) {
        now.all.clear();
    }
    let mut art: BTreeMap<&str, String> = BTreeMap::new();
    for e in &now.all {
        art.entry(&e.show).or_insert_with(|| crate::carart::named(cover(&e.show)).unwrap_or_default());
    }
    let text = |t: &str| t.chars().filter(|c| !c.is_control()).collect::<String>().replace('\\', "\\\\").replace('"', "\\\"");
    let list: Vec<String> = now
        .all
        .iter()
        .map(|e| format!("[\"{:08x}\",\"{}\",\"{}\",{},\"{}\"]", e.id, text(&e.show), text(&e.title), e.long, art[e.show.as_str()]))
        .collect();
    let playing = if now.id == 0 { String::new() } else { format!("\"now\":\"{:08x}\",\"at\":{},\"of\":{},", now.id, now.at, now.long) };
    Some(format!("{{{playing}\"list\":[{}]}}", list.join(",")))
}

/// Puts what [`told`] says into the state's message.
pub(crate) fn with_demand(all: String, told: Option<&str>) -> String {
    match (told, all.strip_suffix('}')) {
        (Some(d), Some(open)) => format!("{open},\"demand\":{d}}}"),
        _ => all,
    }
}

/// The number a show's picture goes by, which no station has.
fn cover(show: &str) -> u32 {
    joaat(&format!("on demand {show}"))
}

/// The title's hash of a name, whose letters' case does not count.
fn joaat(name: &str) -> u32 {
    let h = name.bytes().fold(0u32, |h, c| {
        let h = h.wrapping_add(u32::from(c.to_ascii_lowercase()));
        let h = h.wrapping_add(h << 10);
        h ^ h >> 6
    });
    let h = h.wrapping_add(h << 3);
    let h = h ^ h >> 11;
    h.wrapping_add(h << 15)
}

/// The title's 64 bit hash of a name (0x4f66de0): the first half of
/// MurmurHash3's 128 bits, in small letters.
pub(crate) fn key(name: &str) -> u64 {
    const C: [u64; 2] = [0x87c3_7b91_1142_53d5, 0x4cf5_ad43_2745_937f];
    let mix1 = |k: u64| k.wrapping_mul(C[0]).rotate_left(31).wrapping_mul(C[1]);
    let mix2 = |k: u64| k.wrapping_mul(C[1]).rotate_left(33).wrapping_mul(C[0]);
    let last = |k: u64| {
        let k = (k ^ k >> 33).wrapping_mul(0xff51_afd7_ed55_8ccd);
        let k = (k ^ k >> 33).wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        k ^ k >> 33
    };
    let name = name.to_ascii_lowercase().into_bytes();
    let half = |b: &[u8]| b.iter().take(8).rev().fold(0u64, |k, &c| k << 8 | u64::from(c));
    let (mut a, mut b) = (0u64, 0u64);
    let whole = name.chunks_exact(16);
    let rest = whole.remainder();
    for c in whole {
        a = (a ^ mix1(half(c))).rotate_left(27).wrapping_add(b).wrapping_mul(5).wrapping_add(0x52dc_e729);
        b = (b ^ mix2(half(&c[8..]))).rotate_left(31).wrapping_add(a).wrapping_mul(5).wrapping_add(0x3849_5ab5);
    }
    if rest.len() > 8 {
        b ^= mix2(half(&rest[8..]));
    }
    a ^= mix1(half(rest));
    (a, b) = (a ^ name.len() as u64, b ^ name.len() as u64);
    a = a.wrapping_add(b);
    b = b.wrapping_add(a);
    last(a).wrapping_add(last(b))
}

/// What a show's cover can be called, the likeliest first: its texts say "The
/// Safe Trap" or "Vice City True Stories" for `the_safe_trap` and
/// `vc_true_stories`.
fn names(show: &str) -> Vec<String> {
    let plain: String = show.chars().filter(|c| !matches!(c, '\'' | '’' | '.')).map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' }).collect();
    let words: Vec<&str> = plain.split_whitespace().collect();
    let whole = words.join("_");
    let first: String = words.iter().filter_map(|w| w.chars().next()).collect();
    let short = whole.strip_prefix("the_").unwrap_or(&whole);
    let mut stems = vec![whole.clone(), short.to_owned(), format!("the_{short}"), short.replace("vice_city", "vc"), first];
    for known in ["drunk_kings", "final_act", "fmm", "the_safe_trap", "vc_true_stories"] {
        // (A longer title, as "Drunk Kings Podcast".)
        let part = known.trim_start_matches("the_").trim_start_matches("vc_");
        if whole.contains(part) || whole.replace('_', "").contains(&part.replace('_', "")) {
            stems.push(known.into());
        }
    }
    let mut all: Vec<String> = stems.iter().filter(|s| !s.is_empty()).map(|s| format!("audio_podcast_{s}")).collect();
    all.push(format!("audio_mix_{whole}"));
    all.extend(words.iter().map(|w| format!("audio_mix_{w}")));
    let mut seen = std::collections::BTreeSet::new();
    all.retain(|n| seen.insert(n.clone()));
    all
}

/// The title's functions this needs, its script commands' lock held.
struct Calls<'a> {
    title: &'a Title,
    store: usize,
}

impl Calls<'_> {
    fn new(title: &Title) -> Option<Calls<'_>> {
        let store = title.call1(STORE, 2);
        ptr_ok(store as u64).then_some(Calls { title, store })
    }

    fn call2(&self, rva: usize, a: usize, b: usize) -> usize {
        // SAFETY: a function of the title's of two arguments (SITES), on its
        // thread, see `Title::enter`.
        unsafe { std::mem::transmute::<usize, extern "system" fn(usize, usize) -> usize>(self.title.base + rva)(a, b) }
    }

    fn call4(&self, rva: usize, a: [usize; 4]) -> usize {
        // SAFETY: as in `call2`, of up to four.
        unsafe { std::mem::transmute::<usize, extern "system" fn(usize, usize, usize, usize) -> usize>(self.title.base + rva)(a[0], a[1], a[2], a[3]) }
    }

    fn station(&self) -> Option<usize> {
        let manager = pointer(self.title.base + RADIO)?;
        Some(self.call2(STATION, manager, MEDIA as usize)).filter(|&s| ptr_ok(s as u64))
    }

    fn handle(&self, reference: u32) -> u32 {
        let mut to = u32::MAX;
        self.call2(HANDLE, reference as usize, (&raw mut to) as usize);
        to
    }

    /// The object a reference or a name is of, through others' names for it,
    /// if it is of this kind.
    fn object(&self, reference: Option<u32>, name: u32, kind: u32) -> Option<usize> {
        #[repr(align(16))]
        struct Out([usize; 2]);
        let mut out = Out([0; 2]);
        let to = out.0.as_mut_ptr() as usize;
        let found = match reference {
            Some(r) => self.call4(HANDLED, [self.store, self.handle(r) as usize, to, 0]),
            None => self.call4(NAMED, [self.store, name as usize, to, 0]),
        };
        let yes = found as u8 != 0
            && self.title.call1(ALIAS, to) as u8 != 0
            // SAFETY: `out` is written by the calls before.
            && self.call4(IS_KIND, [unsafe { (to as *const usize).read_volatile() }, unsafe { (to as *const usize).add(1).read_volatile() }, kind as usize, 2]) as u8 != 0;
        // SAFETY: as above.
        let at = unsafe { (to as *const usize).read_volatile() };
        (yes && ptr_ok(at as u64)).then_some(at)
    }

    /// The station's lists that the player has.
    fn lists(&self, station: usize) -> Vec<usize> {
        let mut all = Vec::new();
        let mut add = |list: Option<usize>| {
            if let Some(list) = list
                && number(list + 1).is_some_and(|flags| flags & 3 != 1)
                && !all.contains(&list)
                && all.len() < LISTS
            {
                all.push(list);
            }
        };
        if let Some(settings) = pointer(station + 0x360) {
            for i in 0..number(settings + 0x3c).unwrap_or(0).min(LISTS as u32) as usize {
                add(number(settings + 0x40 + i * 12).and_then(|r| self.object(Some(r), 0, 0x11)));
            }
        }
        let [many, place] = UNLOCKED.map(|rva| self.title.base + rva);
        if let Some(place) = pointer(place) {
            for i in 0..number(many).unwrap_or(0).min(LISTS as u32) as usize {
                add(number(place + i * 4).and_then(|name| self.object(None, name, 0x11)));
            }
        }
        all
    }

    /// The tracks of a list, in its order.
    fn tracks(&self, list: usize) -> Vec<usize> {
        let shared = number(list + 0x44).and_then(|r| self.object(Some(r), 0, 2));
        let (many, from) = match shared {
            Some(s) => (number(s + 8).unwrap_or(0) as usize, s + 0xc),
            None => (read(list + 0x48).map_or(0, u16::from_le_bytes).into(), list + 0x4c),
        };
        (0..many.min(TRACKS))
            .filter_map(|i| {
                let handle = self.handle(number(from + i * 4)?);
                Some(self.call4(OF_KIND, [self.store, handle as usize, 0xf, 0])).filter(|&t| ptr_ok(t as u64))
            })
            .collect()
    }

    /// A track as the program sees it, if it has a title and is no jingle.
    fn episode(&self, track: usize) -> Option<Episode> {
        let id = number(track + 0xc).filter(|&r| r != 0 && r != u32::MAX)?;
        let ms = Some(self.title.call1(LENGTH, self.handle(id) as usize)).filter(|&at| ptr_ok(at as u64)).and_then(number).unwrap_or(0);
        if ms < SHORT {
            return None;
        }
        let name = self.title.call1(NAME_OF, id as usize) as u32;
        let texts = self.call4(NAMED_OF_KIND, [self.store, joaat(&format!("RTT_{name:08X}")) as usize, 0x13, 0]);
        ptr_ok(texts as u64).then_some(())?;
        let many = (number(texts + 8)? as usize).min(PAIRS);
        let text = (0..many).filter_map(|i| number(texts + 0x10 + i * 8)).find(|&n| n > 1)?;
        let [title, show] = ["S", "A"].map(|what| self.title.named(&format!("{text}{what}")));
        (!title.is_empty()).then_some(Episode { id, show, title, long: ms / 1000 })
    }

    /// The one that plays: its track, where in it, and how long it is.
    fn playing(&self, station: usize) -> Option<(usize, u32, u32)> {
        let what = self.title.playing_at(station)?;
        let seconds = |rva: usize| {
            // SAFETY: a function of the title's (SITES) of what plays, as its
            // script commands at 0x4c08e80 and 0x4c08f70 call it.
            let s = unsafe { std::mem::transmute::<usize, extern "system" fn(usize) -> f64>(self.title.base + rva)(what) };
            if s.is_finite() { s.clamp(0.0, 1e6) as u32 } else { 0 }
        };
        Some((pointer(what + 0x2f8)?, seconds(POSITION), seconds(DURATION)))
    }

    /// Puts this episode at the front of the station's queue and starts it.
    fn play(&self, station: usize, id: u32) -> bool {
        for list in self.lists(station) {
            let tracks = self.tracks(list);
            let Some(nth) = tracks.iter().position(|&t| number(t + 0xc) == Some(id)) else { continue };
            self.call4(ADD, [station, list, 1, 1]);
            // The list's others before it are taken off again.
            let queue = |o: usize| number(station + o).unwrap_or(0) as usize;
            let (room, many, head) = (queue(0x5e8), queue(0x5ec), queue(0x5f0));
            let entries = pointer(station + 0x5f8);
            let as_added = entries.is_some_and(|at| nth < many && many <= room && (0..=nth).all(|i| pointer(at + (head + i) % room * 0x18) == Some(tracks[i])));
            if nth > 0 && as_added {
                // SAFETY: the station's own numbers, read just now; the lock
                // is held as its script commands hold it.
                unsafe {
                    ((station + 0x5f0) as *mut u32).write_volatile(((head + nth) % room) as u32);
                    ((station + 0x5ec) as *mut u32).write_volatile((many - nth) as u32);
                }
            }
            tracing::info!(list = format_args!("{list:#x}"), nth, of = tracks.len(), as_added, room, many, head, "on demand: an episode is put in the queue");
            return true;
        }
        tracing::warn!(id = format_args!("{id:08x}"), "on demand: no list of the player's has this episode");
        false
    }
}

/// Does the program's wish; the station to be tuned to, if it is an episode.
pub(crate) fn act(title: &Title, wish: Wish) -> Option<usize> {
    let calls = Calls::new(title)?;
    let station = calls.station()?;
    match wish {
        Wish::Play(id) => calls.play(station, id).then_some(station),
        Wish::Seek(at) => {
            // SAFETY: the title's "skip to time" (SITES) of a station, as at
            // 0x4c02a92; it looks at the length itself.
            let done = unsafe { std::mem::transmute::<usize, extern "system" fn(usize, f64) -> u8>(title.base + SEEK)(station, f64::from(at)) };
            tracing::info!(at, done, "on demand: another place in the episode");
            None
        }
    }
}

/// Kept between two frames.
#[derive(Default)]
struct Kept {
    all: Vec<Episode>,
    /// When the lists were read, and how many the player had unlocked.
    read: Option<(u64, u32)>,
    covers: u64,
    turn: usize,
    said: BTreeMap<String, bool>,
}

static KEPT: Mutex<Kept> = Mutex::new(Kept { all: Vec::new(), read: None, covers: 0, turn: 0, said: BTreeMap::new() });

/// Reads what there is and what plays. `station`: what the player hears, 0
/// for nothing. What to look for a cover of, for [`look`].
pub(crate) fn frame(title: &Title, station: usize, ms: u64) -> Option<String> {
    if BASE.load(Ordering::Acquire) == 0 {
        return None;
    }
    let plays = station != 0 && pointer(station + 0x360).and_then(|s| number(s + 8)) == Some(MEDIA);
    if !plays && !SHOWN.load(Ordering::Relaxed) {
        forget();
        return None;
    }
    let calls = Calls::new(title)?;
    let mut kept = lock(&KEPT);
    let unlocked = number(title.base + UNLOCKED[0]).unwrap_or(0);
    if kept.read.is_none_or(|(at, many)| many != unlocked || ms > at + AGAIN) {
        kept.read = Some((ms, unlocked));
        let mut all: Vec<Episode> = Vec::new();
        for track in calls.station().map(|s| calls.lists(s)).unwrap_or_default().into_iter().flat_map(|l| calls.tracks(l)) {
            if all.len() < EPISODES && number(track + 0xc).is_some_and(|id| all.iter().all(|e| e.id != id)) {
                all.extend(calls.episode(track));
            }
        }
        if kept.all != all {
            tracing::info!(unlocked, episodes = all.len(), ?all, "on demand: what the player has");
            kept.all = all;
        }
    }
    let mut now = Now { all: kept.all.clone(), ..Now::default() };
    if plays && let Some((track, at, long)) = calls.playing(station) {
        let id = number(track + 0xc).unwrap_or(0);
        let known = kept.all.iter().find(|e| e.id == id).cloned().or_else(|| calls.episode(track));
        // (Between two episodes, jingles.)
        (now.at, now.long) = (at.min(long), long);
        if let Some(e) = known {
            (now.id, now.show) = (id, e.show);
        }
    }
    let mut shows: Vec<String> = Vec::new();
    for e in &kept.all {
        if !shows.contains(&e.show) {
            shows.push(e.show.clone());
        }
    }
    // The one that plays first, then the others in turn.
    let mut look = None;
    if ms >= kept.covers + COVERS {
        kept.covers = ms;
        kept.turn += 1;
        look = if kept.turn % 2 == 1 && !now.show.is_empty() { Some(now.show.clone()) } else { shows.get(kept.turn / 2 % shows.len().max(1)).cloned() };
    }
    *lock(&NOW) = Some(now);
    look
}

/// Looks for a show's cover; with none of the title's locks held.
pub(crate) fn look(show: &str) {
    let names = names(show);
    let keys: Vec<u64> = names.iter().map(|n| key(n)).collect();
    let Some(there) = crate::carart::look_for(cover(show), &keys) else { return };
    let known = there.is_some();
    // In the log, once for each answer.
    if lock(&KEPT).said.insert(show.to_owned(), known) != Some(known) {
        tracing::info!(show, name = there.map(|n| names[n].as_str()), ?names, "on demand: a show's cover");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pictures_key_is_the_titles_hash_of_its_name() {
        // Two of the stations' logos, by their names, and a script.
        assert_eq!(key("radio_vice_city_fm"), 0xc176_ec7c_3d47_60fc);
        assert_eq!(key("Radio_V_Rock"), 0x0bec_ec32_ec86_8791);
        assert_eq!(key("radio_dirty_south_classics"), 0x2e4e_face_3675_392e);
        assert_eq!(key("bankheistprepcartelkidnap"), 0x0073_741b_bf86_3c76);
        assert_eq!(joaat("BankHeistPrepCartelKidnap"), 0x220b_60aa);
    }

    #[test]
    fn a_shows_cover_is_among_the_names_tried() {
        for (show, name) in [
            ("Drunk Kings", "audio_podcast_drunk_kings"),
            ("The Final Act", "audio_podcast_final_act"),
            ("Safe Trap", "audio_podcast_the_safe_trap"),
            ("The SafeTrap Podcast", "audio_podcast_the_safe_trap"),
            ("Vice City True Stories", "audio_podcast_vc_true_stories"),
            ("Find My Man", "audio_podcast_fmm"),
            ("Haitian Mixtape", "audio_mix_haitian"),
        ] {
            assert!(names(show).iter().any(|n| n == name), "{show}: {:?}", names(show));
        }
        assert!(names("").len() < 3);
    }

    #[test]
    fn a_command_is_taken_once_and_only_if_it_is_one() {
        BASE.store(1, Ordering::Release);
        assert!(!ask("next") && !ask("louder 3") && ask("play x"));
        assert_eq!(take(), None);
        assert!(ask("play 0a1b2c3d") && ask("seek 125"));
        assert_eq!((take(), take()), (Some(Wish::Seek(125)), None));
        BASE.store(0, Ordering::Release);
        assert!(ask("seek 1"));
        assert_eq!(take(), None);
    }

    #[test]
    fn the_program_is_told_what_there_is() {
        shown(true);
        *lock(&NOW) = Some(Now { id: 0xab, at: 12, long: 1800, show: "A \"B\"".into(), all: vec![Episode { id: 0xab, show: "A \"B\"".into(), title: "One".into(), long: 1800 }] });
        let all = with_demand("{\"v\":1}".into(), told().as_deref());
        assert_eq!(all, r#"{"v":1,"demand":{"now":"000000ab","at":12,"of":1800,"list":[["000000ab","A \"B\"","One",1800,""]]}}"#);
        assert_eq!((picture(7), picture(MEDIA)), (7, cover("A \"B\"")));
        shown(false);
        assert_eq!(told().as_deref(), Some(r#"{"now":"000000ab","at":12,"of":1800,"list":[]}"#));
        forget();
        assert_eq!((told(), picture(MEDIA), with_demand("{}".into(), None)), (None, MEDIA, "{}".into()));
    }
}
