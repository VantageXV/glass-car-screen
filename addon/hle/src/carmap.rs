//! What the car screen's Maps needs of the game: the roads, where the car is,
//! the waypoint and the way to it, the name of the street and the gas stations.
//! Build 1.0.2.1 only. `LARP_CAR_SCREEN_MAP=0` leaves all of it alone.
//!
//! No map comes with this. The game keeps its roads in regions of 512 m, 60 to
//! the east and 80 to the north, for its traffic and its own GPS, and has those
//! near the player in memory. Each is copied when it is there, and the others
//! are asked for a few at a time, by the call the game's own code makes for an
//! area. The program on this PC keeps them, so that is done once.
//!
//! One link to the program ([`talk`]) has all of it: `CARMAP1 <what the roads
//! are of> <regions>` and a line end, and the program answers with a bit for
//! each region it has. Then each side sends when it has something:
//! - to the program a byte for the kind, the length (u32) and that many bytes:
//!   [`ROADS`] ([`Region::bytes`]), [`PLACE`], [`WAY`], [`STATIONS`], [`NAMES`]
//!   of the streets and [`SHOPS`] (`crate::carplaces`) as JSON, and [`HOUSES`]
//!   (`crate::carhouses`);
//! - to the game [`ORDER`] bytes: 1 and a place for a waypoint there (x, y and
//!   z, f32), 2 and nothing for none, or 3 and how loud (0 to 1) for the chime
//!   of the low fuel warning ([`chime`]); 4 and 5 say which tiles of buildings
//!   the program has.
//!
//! Memory is read through the kernel by a thread of ours, as in `crate::car`.
//! The title's own functions are called on its thread, once a frame
//! ([`frame`]), its script commands' lock held.
//!
//! Where it is, from the title's code ([`SITES`]):
//! - [`PATHS`] has the regions' addresses from 0xc30 (0x1490fea), and from
//!   0x12b548 a word for each: with all of [`NONE`] there is no such region.
//! - A region has its nodes at 0 and their number (u16) at 8, the links at
//!   0x10. A node ([`NODE`] bytes) has its place at 0, flags at 0xc, its
//!   street's name at 0x20, the speed limit at 0x24 (a half float, m/s: what
//!   the script command 0x59394921903842f9 gives, 0x4483670), its first link at 0x26, the kind of road at 0x2b
//!   and the number of its links at 0x2c. A link ([`LINK`] bytes) has the other
//!   node at 4 (region, then index), a width at 0xc and the lanes at 0x1a.
//! - The waypoint: what the script commands for it call.
//! - The GPS' ways are in records of 0x2fb90 bytes (0x936f20).
//! - The table of places (0x2f6a33a) is in groups of sixteen.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::mem::transmute;
use std::net::{Ipv4Addr, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::car::{pointer, read, read_into, read_u32, there};
use crate::carradio::Title;

/// Where the program listens.
const PORT: u16 = 47817;
/// What the roads are of: another build's may be others.
const OF: &str = "10021";

const COLS: usize = 60;
const ROWS: usize = 80;
const REGIONS: usize = COLS * ROWS;
const SIZE: f32 = 512.0;
const WEST: f32 = -15360.0;
const SOUTH: f32 = -20480.0;

const PATHS: usize = 0x0a9e_88c0;
const REGIONS_AT: usize = 0xc30;
const WORDS_AT: usize = 0x12_b548;
const NONE: u32 = 0x3f_ffff;
const NODE: usize = 0x34;
const LINK: usize = 0x20;

const LOAD_AREA: usize = 0x0115_34e0;
const HAS_WAYPOINT: usize = 0x00d8_a740;
const WAYPOINT: usize = 0x044f_6450;
const SET_WAYPOINT: usize = 0x044e_dda0;
const NO_WAYPOINT: usize = 0x036b_ff20;
const GPS: usize = 0x07bc_7e88;
const RECORD: usize = 0x2_fb90;
/// In a record: the number of a way's points, and those.
const POINTS: usize = 0x10;
const POINTS_AT: usize = 0xa0;
const MOST_POINTS: usize = 4000;
const PLACES: usize = 0x09e2_5070;
/// Whether a control of the player's (0) is pressed, by its name's hash:
/// whatever key or button they have it on.
const PRESSED: usize = 0x00b1_afb0;
const GROUP: usize = 0xd10;
const ENTRY: usize = 0xd0;
const EMPTY: u8 = 0x80;

const SITES: [(usize, &[u8]); 12] = [
    crate::carplaces::SITE,
    (0x0149_0fea, &[0x4c, 0x8b, 5, 0xcf, 0x78, 0x55, 9, 0x89, 0xc0, 0x49, 0x8b, 0x84, 0xc0, 0x30, 0x0c, 0]),
    (0x04e9_1d50, &[0xc5, 0xfa, 0x10, 0x0d, 8, 0xc5, 0x2d, 1, 0xb9, 0x3b, 0, 0, 0, 0xc4, 0xe2, 0x79]),
    (0x04e9_1d80, &[0xc5, 0xfa, 0x10, 0x0d, 0xd8, 0xc4, 0x2d, 1, 0xb9, 0x4f, 0, 0, 0, 0xc4, 0xe2, 0x79]),
    (LOAD_AREA, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x58]),
    (HAS_WAYPOINT, &[0x48, 0x83, 0xec, 0x28, 0xe8, 0xf7, 0xe3, 0x13, 4, 0xe8, 0x12, 0, 0, 0, 0x48, 0x89]),
    (WAYPOINT, &[0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0xe8, 0xe3, 0x26, 0x9d, 0, 0xe8, 0xfe, 0x42]),
    (SET_WAYPOINT, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0xe8, 0, 0, 0, 0xc5, 0x78, 0x29, 0x84]),
    (NO_WAYPOINT, &[0x48, 0x83, 0xec, 0x28, 0xe8, 0x17, 0x8c, 0x80, 1, 0xe8, 0x32, 0xa8, 0x6c, 0xfd, 0x48, 0x89]),
    (PRESSED, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40, 0x89, 0xd6, 0xe8, 0x72, 0, 0, 0, 0x48, 0x8d]),
    (0x0093_6f40, &[0x48, 0x8b, 0x15, 0x41, 0x0f, 0x29, 7, 0x48, 0x89, 0xc8, 0x48, 0x89, 0x10, 0xc3]),
    (0x02f6_a33a, &[0x8b, 5, 0x30, 0xad, 0xeb, 6, 0x4c, 0x8b, 0x3d, 0x31, 0xad, 0xeb, 6]),
];

/// The kinds of message.
const ROADS: u8 = 1;
const PLACE: u8 = 2;
const WAY: u8 = 3;
const STATIONS: u8 = 4;
const NAMES: u8 = 5;
const SHOPS: u8 = 6;
const HOUSES: u8 = 7;
const ORDER: usize = 13;

/// How often the car's place is told, the slower things are looked at, and the
/// table of places is.
const STEP: Duration = Duration::from_millis(100);
const SLOW: Duration = Duration::from_millis(500);
/// How often the speed limit is looked for.
const MEASURE: Duration = Duration::from_millis(200);
const TABLE: Duration = Duration::from_secs(20);
/// So many regions are asked for at once, each for so long at most.
const AT_ONCE: usize = 3;
const PATIENCE: Duration = Duration::from_secs(6);

static BASE: AtomicUsize = AtomicUsize::new(0);
/// Whether the program is there to be told.
static LINKED: AtomicBool = AtomicBool::new(false);
/// The regions the title is asked for.
static WANTED: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static ORDERS: Mutex<Vec<Order>> = Mutex::new(Vec::new());
/// The waypoint, as last seen.
static WAYPOINT_NOW: Mutex<Option<[f32; 2]>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Order {
    To([f32; 3]),
    Nowhere,
    Chime(f32),
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `base`: where the title is mapped.
pub fn install(base: usize) {
    if std::env::var("LARP_CAR_SCREEN_MAP").as_deref().map(str::trim) == Ok("0") {
        tracing::info!("car map: off (LARP_CAR_SCREEN_MAP=0)");
        return;
    }
    let other = SITES.iter().find(|(rva, code)| {
        let mut there = [0u8; 16];
        !(read_into(base + rva, &mut there[..code.len()]) && crate::hands::same(base + rva, &there[..code.len()], code))
    });
    if let Some((rva, _)) = other {
        tracing::warn!("car map: unexpected code at title+{rva:#x}: the car screen has no map");
        return;
    }
    crate::carhouses::install(base);
    match std::thread::Builder::new().name("car map".into()).spawn(move || run(base)) {
        Ok(_) => BASE.store(base, Ordering::Release),
        Err(e) => tracing::warn!("car map: no thread: {e}"),
    }
}

// --- on the title's thread ---

#[repr(C, align(16))]
struct Vec4([f32; 4]);

/// How often the player has pressed the horn, and whether they do.
static HONKS: AtomicU32 = AtomicU32::new(0);
static HONKING: AtomicBool = AtomicBool::new(false);

/// Once a frame.
pub fn frame() {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let base = BASE.load(Ordering::Acquire);
    if base == 0 || !LINKED.load(Ordering::Acquire) {
        return;
    }
    let orders = std::mem::take(&mut *lock(&ORDERS));
    let wanted = lock(&WANTED).clone();
    let look = COUNT.fetch_add(1, Ordering::Relaxed) % 8 == 0;
    // SAFETY: SITES, and carradio's, say this is the image; a title's thread,
    // during its frame.
    let title = unsafe { Title::enter(base) };
    // (Each frame, or a short one is missed.)
    // SAFETY: what the title's script command for it calls.
    let horn = unsafe { transmute::<usize, extern "system" fn(u32, u32) -> u8>(base + PRESSED)(0, joaat("input_veh_horn")) != 0 };
    if horn && !HONKING.load(Ordering::Relaxed) {
        HONKS.fetch_add(1, Ordering::Relaxed);
    }
    HONKING.store(horn, Ordering::Relaxed);
    for order in orders {
        tracing::info!(?order, "car map: asked for by the car screen");
        // SAFETY: what the title's script commands for the waypoint call.
        unsafe {
            match order {
                Order::To([x, y, z]) => transmute::<usize, extern "system" fn(f32, f32, f32, u32)>(base + SET_WAYPOINT)(x, y, z, 0),
                Order::Nowhere => transmute::<usize, extern "system" fn()>(base + NO_WAYPOINT)(),
                Order::Chime(_) => {}
            }
        }
    }
    if let Some(paths) = pointer(base + PATHS).filter(|_| !wanted.is_empty()) {
        for region in wanted {
            // (Inside it, or the next one is asked for too.)
            let [x, y] = corner(region);
            let (from, to) = (Vec4([x + 8.0, y + 8.0, 0.0, 0.0]), Vec4([x + SIZE - 8.0, y + SIZE - 8.0, 0.0, 0.0]));
            // SAFETY: the title's own function, which copies both.
            unsafe { transmute::<usize, extern "system" fn(usize, *const Vec4, *const Vec4)>(base + LOAD_AREA)(paths, &from, &to) };
        }
    }
    if look {
        // SAFETY: the title's own functions; the second fills in one vector.
        let way = unsafe {
            (transmute::<usize, extern "system" fn() -> u8>(base + HAS_WAYPOINT)() != 0).then(|| {
                let mut at = Vec4([0.0; 4]);
                transmute::<usize, extern "system" fn(*mut Vec4)>(base + WAYPOINT)(&mut at);
                world(&at.0)
            })
        };
        *lock(&WAYPOINT_NOW) = way.filter(|w| w.iter().all(|v| v.is_finite()));
    }
    crate::carplaces::frame(&title);
}

// --- the roads ---

fn corner(region: usize) -> [f32; 2] {
    [(region % COLS) as f32 * SIZE + WEST, (region / COLS) as f32 * SIZE + SOUTH]
}

fn region_at([x, y]: [f32; 2]) -> usize {
    let cell = |v: f32, most: usize| (v / SIZE).clamp(0.0, (most - 1) as f32) as usize;
    cell(y - SOUTH, ROWS) * COLS + cell(x - WEST, COLS)
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(b, at))
}

/// A region's nodes and links as the title has them.
#[derive(Clone, PartialEq)]
struct Region {
    number: usize,
    nodes: Vec<u8>,
    links: Vec<u8>,
}

impl Region {
    /// None if it is not in memory, or was not as a whole.
    fn read(base: usize, number: usize) -> Option<Self> {
        let place = pointer(base + PATHS)? + REGIONS_AT + number * 8;
        let at = pointer(place)?;
        let count = usize::from(u16::from_le_bytes(read(at + 8)?));
        if count == 0 {
            // (Then it has only what is not for cars, or is not there yet.)
            return (u16::from_le_bytes(read(at + 0x48)?) != 0).then(|| Self { number, nodes: Vec::new(), links: Vec::new() });
        }
        let mut nodes = vec![0; count * NODE];
        read_into(pointer(at)?, &mut nodes).then_some(())?;
        let last = nodes.chunks_exact(NODE).filter(|n| n[0x2c] != 0).map(|n| usize::from(u16_at(n, 0x26)) + usize::from(n[0x2c])).max().unwrap_or(0);
        let mut links = vec![0; last * LINK];
        (last == 0 || read_into(pointer(at + 0x10)?, &mut links)).then_some(())?;
        // Each node says which it is: else this is something else by now.
        let own = nodes.chunks_exact(NODE).enumerate().all(|(i, n)| usize::from(u16_at(n, 0x14)) == number && usize::from(u16_at(n, 0x16)) == i);
        (own && pointer(place)? == at).then_some(Self { number, nodes, links })
    }

    fn node(&self, i: usize) -> &[u8] {
        &self.nodes[i * NODE..][..NODE]
    }

    fn links_of(&self, i: usize) -> impl Iterator<Item = &[u8]> {
        let n = self.node(i);
        let from = usize::from(u16_at(n, 0x26));
        self.links.chunks_exact(LINK).skip(from).take(n[0x2c].into())
    }

    /// For the program: the region, the number of nodes (u16 each), and of each
    /// its place in 1/64 m from 128 m before the corner and its height in 1/8 m
    /// (2, 2 and 2 bytes), a byte of what it is ([`kind`]), the kind of road and
    /// the street's name (u32); then the number of links (u32) and of each the
    /// node, the other's region and number (u16 each), the lanes both ways (4
    /// bits each) and the width in m. One that goes both ways is there once if
    /// both ends are here.
    fn bytes(&self) -> Vec<u8> {
        let [west, south] = corner(self.number);
        let count = self.nodes.len() / NODE;
        let mut out = Vec::with_capacity(8 + count * 34);
        out.extend((self.number as u16).to_le_bytes());
        out.extend((count as u16).to_le_bytes());
        for n in self.nodes.chunks_exact(NODE) {
            for (at, from) in [(0, west), (4, south)] {
                out.extend((((f32_at(n, at) - from + 128.0) * 64.0) as u16).to_le_bytes());
            }
            out.extend(((f32_at(n, 8) * 8.0) as i16).to_le_bytes());
            out.extend([kind(u32_at(n, 0xc)), n[0x2b]]);
            out.extend(&n[0x20..0x24]);
        }
        let mut links = Vec::new();
        let mut many = 0u32;
        for i in 0..count {
            for l in self.links_of(i) {
                let (region, other) = (usize::from(u16_at(l, 4)), usize::from(u16_at(l, 6)));
                let back = |l: &[u8]| usize::from(u16_at(l, 4)) == self.number && usize::from(u16_at(l, 6)) == i;
                if region >= REGIONS || region == self.number && (other >= count || other < i && self.links_of(other).any(back)) {
                    continue;
                }
                for v in [i, region, other] {
                    links.extend((v as u16).to_le_bytes());
                }
                links.extend([l[0x1a].min(15) | l[0x1b].min(15) << 4, f32_at(l, 0xc).clamp(0.0, 255.0) as u8]);
                many += 1;
            }
        }
        out.extend(many.to_le_bytes());
        out.extend(links);
        out
    }

    /// How far a place is from the nearest road's middle, in metres.
    fn nearest(&self, [x, y]: [f32; 2]) -> Option<f32> {
        let lines = (0..self.nodes.len() / NODE).flat_map(|i| self.links_of(i).map(move |l| (i, l)));
        let own = lines.filter(|(_, l)| usize::from(u16_at(l, 4)) == self.number && usize::from(u16_at(l, 6)) < self.nodes.len() / NODE);
        own.map(|(i, l)| {
            let [a, b] = [i, u16_at(l, 6).into()].map(|i| [f32_at(self.node(i), 0), f32_at(self.node(i), 4)]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy).max(0.01)).clamp(0.0, 1.0);
            (a[0] + t * dx - x).hypot(a[1] + t * dy - y)
        })
        .min_by(f32::total_cmp)
        .map(f32::round)
    }

    /// The pieces of road near a place: how badly each fits a car there, and its limit.
    fn limits<'a>(&'a self, all: &'a [Region], [x, y, z]: [f32; 3], heading: f32) -> impl Iterator<Item = (f32, f32)> + 'a {
        let ahead = heading.to_radians().sin_cos();
        let near = move |n: &[u8]| (f32_at(n, 0) - x).abs() < 300.0 && (f32_at(n, 4) - y).abs() < 300.0 && kind(u32_at(n, 0xc)) & 1 == 0;
        (0..self.nodes.len() / NODE).filter(move |&i| near(self.node(i))).flat_map(move |i| self.links_of(i).map(move |l| (i, l))).filter_map(move |(i, l)| {
            let other = all.iter().find(|r| r.number == usize::from(u16_at(l, 4)))?;
            let k = usize::from(u16_at(l, 6));
            let (a, b) = (self.node(i), (k < other.nodes.len() / NODE).then(|| other.node(k))?);
            let at = |n: &[u8]| [0, 4, 8].map(|o| f32_at(n, o));
            let (p, q) = (at(a), at(b));
            let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
            let long = d[0].hypot(d[1]).max(0.1);
            let t = (((x - p[0]) * d[0] + (y - p[1]) * d[1]) / (long * long)).clamp(0.0, 1.0);
            let far = (p[0] + t * d[0] - x).hypot(p[1] + t * d[1] - y);
            let high = (p[2] + t * d[2] - z).abs();
            let lanes = f32::from(l[0x1a].max(l[0x1b]).clamp(1, 8));
            let wide = lanes * f32_at(l, 0xc).clamp(2.0, 8.0) + 4.0;
            if far > wide || high > 5.0 {
                return None;
            }
            // Of two that cross, the one the car goes along; of two above each
            // other, the one it is on.
            let across = 1.0 - ((d[0] * ahead.0 + d[1] * ahead.1) / long).abs();
            let [first, then] = if t < 0.5 { [a, b] } else { [b, a] };
            let limit = [first, then].map(|n| half(u16_at(n, 0x24))).into_iter().find(|v| (1.0..100.0).contains(v))?;
            Some((far + across * 15.0 + high * 2.0, limit))
        })
    }

    /// The street of the node nearest to a place, if one is near.
    fn street(&self, [x, y]: [f32; 2]) -> u32 {
        let far = |n: &[u8]| (f32_at(n, 0) - x).powi(2) + (f32_at(n, 4) - y).powi(2);
        let named = self.nodes.chunks_exact(NODE).filter(|n| u32_at(n, 0x20) != 0 && kind(u32_at(n, 0xc)) & 1 == 0);
        named.map(|n| (far(n), u32_at(n, 0x20))).filter(|n| n.0 < 60.0 * 60.0).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |n| n.1)
    }
}

/// A half float.
fn half(b: u16) -> f32 {
    let (power, rest) = (i32::from(b >> 10 & 31), f32::from(b & 1023) / 1024.0);
    let v = if power == 0 { rest * 2f32.powi(-14) } else { (1.0 + rest) * 2f32.powi(power - 15) };
    if b >> 15 == 0 { v } else { -v }
}

/// The speed limit of the road a car is on, in m/s, from the regions around it.
fn limit(around: &[Region], at: [f32; 3], heading: f32) -> Option<f32> {
    around.iter().flat_map(|r| r.limits(around, at, heading)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|l| l.1)
}

/// The region a place is in, and those beside it that are close.
fn beside([x, y]: [f32; 2]) -> Vec<usize> {
    let mut all: Vec<usize> = [[0.0, 0.0], [-90.0, 0.0], [90.0, 0.0], [0.0, -90.0], [0.0, 90.0]].map(|[a, b]| region_at([x + a, y + b])).into();
    all.sort_unstable();
    all.dedup();
    all
}

/// The limit that is told: another only once it was found twice, so that a road
/// that is crossed is none, and none only after a while.
#[derive(Default)]
struct Limit {
    told: Option<f32>,
    next: Option<f32>,
    times: u8,
}

impl Limit {
    fn found(&mut self, new: Option<f32>) {
        if new == self.told {
            self.times = 0;
            return;
        }
        self.times = if new == self.next { self.times + 1 } else { 1 };
        self.next = new;
        if self.told.is_none() || self.times >= if new.is_some() { 3 } else { 10 } {
            (self.told, self.times) = (new, 0);
        }
    }
}

/// 1 is on water, 2 a junction, 4 in a tunnel or inside.
fn kind(flags: u32) -> u8 {
    [8, 0x10, 0x20].iter().enumerate().map(|(i, f)| u8::from(flags & f != 0) << i).sum()
}

/// Which regions there are at all.
fn all_regions(base: usize) -> Option<Vec<usize>> {
    let mut words = vec![0; REGIONS * 4];
    read_into(pointer(base + PATHS)? + WORDS_AT, &mut words).then(|| (0..REGIONS).filter(|&i| !u32_at(&words, i * 4) & NONE != 0).collect())
}

/// Gets one region after the other.
struct Collector {
    /// Those the program has or was sent.
    have: HashSet<usize>,
    /// Those there are; none: not known yet.
    all: Option<HashSet<usize>>,
    /// Asked for, and since when.
    asked: HashMap<usize, Instant>,
    /// Those that did not come: tried again when all others are done.
    late: HashSet<usize>,
    /// Read once: sent when it is the same the next time.
    seen: HashMap<usize, Region>,
}

impl Collector {
    fn new(bits: &[u8]) -> Self {
        let have = (0..REGIONS).filter(|i| bits[i / 8] >> (i % 8) & 1 != 0).collect();
        Self { have, all: None, asked: HashMap::new(), late: HashSet::new(), seen: HashMap::new() }
    }

    /// The regions to send now, and those to ask the title for.
    fn next(&mut self, base: usize, here: Option<[f32; 2]>) -> (Vec<Region>, Vec<usize>) {
        if self.all.as_ref().is_none_or(HashSet::is_empty) {
            self.all = all_regions(base).map(|a| a.into_iter().collect());
            if let Some(all) = self.all.as_ref().filter(|a| !a.is_empty()) {
                tracing::info!(regions = all.len(), have = self.have.len(), "car map: the regions with roads");
            }
        }
        let Some((all, here)) = self.all.as_ref().zip(here) else { return Default::default() };
        let from = region_at(here);
        let far = |r: usize| (r % COLS).abs_diff(from % COLS).pow(2) + (r / COLS).abs_diff(from / COLS).pow(2);
        let mut left: Vec<usize> = all.iter().copied().filter(|r| !self.have.contains(r)).collect();
        left.sort_unstable_by_key(|&r| (self.late.contains(&r), far(r), r));
        // (Those around the player are there anyway.)
        let mut out = Vec::new();
        for r in left.iter().copied().filter(|r| far(*r) <= 8).chain(self.asked.keys().copied()).collect::<HashSet<_>>() {
            match (Region::read(base, r), self.seen.remove(&r)) {
                (Some(new), Some(old)) if new == old => out.push(new),
                (Some(new), _) => drop(self.seen.insert(r, new)),
                (None, _) => {}
            }
        }
        for r in &out {
            self.have.insert(r.number);
            self.asked.remove(&r.number);
            self.late.remove(&r.number);
        }
        let late: Vec<usize> = self.asked.iter().filter(|a| a.1.elapsed() > PATIENCE).map(|a| *a.0).collect();
        for r in late {
            self.asked.remove(&r);
            self.late.insert(r);
        }
        for r in left {
            if self.asked.len() >= AT_ONCE {
                break;
            }
            // (Those that did not come only while there is nothing else; the
            // player may come by them.)
            if !self.have.contains(&r) && !self.asked.contains_key(&r) && !(self.late.contains(&r) && far(r) > 8) {
                self.asked.insert(r, Instant::now());
            }
        }
        (out, self.asked.keys().copied().collect())
    }
}

// --- the way and the places ---

/// A place of the title's that may be told by its sector, as an entity's is
/// (`crate::car::unpacked`): then its x and y are small, and the sector's
/// numbers are none that a float next to them would be.
fn world(v: &[f32; 4]) -> [f32; 2] {
    let sector = v[3].to_bits();
    let [i, j] = [sector as i16, (sector >> 16) as i16].map(f32::from);
    let by_sector = v[0].abs() <= 33.0 && v[1].abs() <= 33.0 && i.abs() <= 640.0 && j.abs() <= 640.0;
    if by_sector { [v[0] + i * 32.0, v[1] + j * 32.0] } else { [v[0], v[1]] }
}

/// The way of the GPS that ends or begins at the waypoint.
fn way(base: usize, to: [f32; 2]) -> Option<Vec<[i32; 2]>> {
    let records = pointer(pointer(base + GPS)? + 0x30)?;
    let near = |p: [f32; 2]| (p[0] - to[0]).hypot(p[1] - to[1]);
    let mut best: Option<(f32, Vec<[f32; 2]>)> = None;
    for record in (0..3).map(|i| records + i * RECORD) {
        let Some(count) = read_u32(record + POINTS).map(|n| n as usize).filter(|n| (2..=MOST_POINTS).contains(n)) else { continue };
        let mut b = vec![0; count * 16];
        if !read_into(record + POINTS_AT, &mut b) {
            continue;
        }
        let points: Vec<[f32; 2]> = b.chunks_exact(16).map(|p| world(&[0, 4, 8, 12].map(|i| f32_at(p, i)))).collect();
        if points.iter().flatten().any(|v| !v.is_finite() || v.abs() > 30000.0) {
            continue;
        }
        let far = near(points[0]).min(near(points[count - 1]));
        if far < 400.0 && best.as_ref().is_none_or(|b| far < b.0) {
            best = Some((far, points));
        }
    }
    let mut all: Vec<[i32; 2]> = best?.1.iter().map(|p| p.map(|v| v.round() as i32)).collect();
    all.dedup();
    Some(all)
}

/// Names a place that sells fuel may have, as the title's hashes (joaat).
const FUEL: [&str; 9] = ["gasstation", "gas_station", "gasstations", "gas_stations", "petrolstation", "petrol_station", "fuelstation", "gas", "fuel"];

fn joaat(name: &str) -> u32 {
    let mut h = 0u32;
    for b in name.bytes() {
        h = h.wrapping_add(b.into());
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// A place in the title's table: its kind, its mark's name, whether a name for
/// fuel is anywhere in it, and where it is.
struct Spot {
    kind: u32,
    mark: u32,
    fuel: bool,
    at: [f32; 2],
    /// For those of the kinds that the map shows.
    shop: Option<crate::carplaces::Shop>,
}

fn spots(base: usize) -> Option<Vec<Spot>> {
    let groups = read_u32(base + PLACES)? as usize;
    let from = pointer(base + PLACES + 8)?;
    (1..=0x4000).contains(&groups).then_some(())?;
    let names = FUEL.map(joaat);
    let kinds = crate::carplaces::KINDS.map(joaat);
    let mut out = Vec::new();
    let mut group = vec![0; GROUP];
    for g in 0..groups {
        if !read_into(from + g * GROUP, &mut group) {
            continue;
        }
        for e in (0..16).filter(|&e| group[e] != EMPTY).map(|e| &group[0x10 + e * ENTRY..][..ENTRY]) {
            let p = |at: usize| usize::from_le_bytes(e[at..at + 8].try_into().expect("8 bytes"));
            let (what, sort) = (p(8), p(0x10));
            if u32_at(e, 0x54) == 0 || what == 0 {
                continue;
            }
            let Some(at) = pointer(what + 0x30).and_then(read::<8>).map(|b| [f32_at(&b, 0), f32_at(&b, 4)]) else { continue };
            if at.iter().any(|v| !v.is_finite() || v.abs() > 30000.0) || at == [0.0; 2] {
                continue;
            }
            let kind = if sort == 0 { 0 } else { read_u32(sort).unwrap_or(0) };
            let fuel = names.contains(&kind) || (0..ENTRY / 4).any(|i| names.contains(&u32_at(e, i * 4)));
            let shop = kinds.iter().position(|&k| k == kind).map(|kind| crate::carplaces::Shop { kind, at: at.map(|v| v.round() as i32), words: crate::carplaces::words(e) });
            out.push(Spot { kind, mark: u32_at(e, 0x90), fuel, at, shop });
        }
    }
    Some(out)
}

/// Those that sell fuel. What there is goes to the log once, so that another
/// name for them can be found there.
fn stations(all: &[Spot], said: &mut usize) -> Vec<[i32; 2]> {
    let mut out: Vec<[i32; 2]> = all.iter().filter(|s| s.fuel).map(|s| s.at.map(|v| v as i32)).collect();
    out.sort_unstable();
    out.dedup();
    if all.len() > *said + *said / 4 {
        *said = all.len();
        let mut kinds: HashMap<(u32, u32), (usize, [i32; 2])> = HashMap::new();
        for s in all {
            kinds.entry((s.kind, s.mark)).or_insert((0, s.at.map(|v| v as i32))).0 += 1;
        }
        let mut kinds: Vec<_> = kinds.into_iter().collect();
        kinds.sort_unstable_by_key(|k| (std::cmp::Reverse(k.1.0), k.0));
        let mut text = String::new();
        for ((kind, mark), (many, at)) in kinds.iter().take(150) {
            let _ = write!(text, " {kind:08x}/{mark:08x}*{many}@{},{}", at[0], at[1]);
        }
        tracing::info!(places = all.len(), stations = out.len(), "car map: the game's places, as kind/mark*number@one:{text}");
    }
    out
}

// --- the link ---

fn run(base: usize) {
    let mut said = String::new();
    loop {
        if crate::carfn::theirs().is_some()
            && let Ok(link) = TcpStream::connect((Ipv4Addr::LOCALHOST, PORT))
        {
            let e = talk(base, link).err().map_or_else(String::new, |e| e.to_string());
            LINKED.store(false, Ordering::Release);
            lock(&WANTED).clear();
            // (Older programs know no map, and hang up each time.)
            if e != said {
                tracing::info!("car map: the link ended: {e}");
                said = e;
            }
        }
        std::thread::sleep(Duration::from_secs(4));
    }
}

fn say(link: &mut TcpStream, kind: u8, what: &[u8]) -> io::Result<()> {
    link.write_all(&[&[kind][..], &(what.len() as u32).to_le_bytes(), what].concat())
}

/// `[[1,2],[3,4]]`.
fn list(all: &[[i32; 2]]) -> String {
    let all: Vec<String> = all.iter().map(|p| format!("[{},{}]", p[0], p[1])).collect();
    format!("[{}]", all.join(","))
}

fn talk(base: usize, mut link: TcpStream) -> io::Result<()> {
    link.set_nodelay(true)?;
    link.set_read_timeout(Some(Duration::from_secs(5)))?;
    link.set_write_timeout(Some(Duration::from_secs(5)))?;
    link.write_all(format!("CARMAP1 {OF} {REGIONS}\n").as_bytes())?;
    let mut bits = [0; REGIONS / 8];
    link.read_exact(&mut bits)?;
    let mut roads = Collector::new(&bits);
    tracing::info!(have = roads.have.len(), "car map: linked to the car screen");
    lock(&ORDERS).clear();
    LINKED.store(true, Ordering::Release);
    link.set_nonblocking(true)?;
    let mut order = Vec::new();
    let (mut slow, mut table, mut shown): (Option<Instant>, Option<Instant>, Option<Instant>) = (None, None, None);
    let (mut told, mut told_way, mut told_stations) = (String::new(), None, Vec::new());
    let mut said = 0;
    let mut houses = crate::carhouses::Houses::default();
    let mut names = crate::carplaces::Names::default();
    let mut street = String::new();
    // The regions around the car, for its street and the speed limit.
    let mut around: Vec<Region> = Vec::new();
    let mut limited = Limit::default();
    let mut measured: Option<Instant> = None;
    loop {
        // What the program wants.
        let mut b = [0; ORDER * 4];
        match link.read(&mut b) {
            Ok(0) => return Ok(()),
            Ok(n) => order.extend(&b[..n]),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(e),
        }
        while order.len() >= ORDER {
            let one: Vec<u8> = order.drain(..ORDER).collect();
            if matches!(one[0], 4 | 5) {
                houses.has(&one);
                continue;
            }
            match order_of(&one) {
                Some(Order::Chime(loud)) => chime(loud),
                Some(o) => lock(&ORDERS).push(o),
                None => {}
            }
        }
        // (Written whole: the program reads all the time.)
        link.set_nonblocking(false)?;
        let place = crate::carfn::theirs().filter(|&c| there(c)).and_then(|c| place(c.0));
        let here = place.map(|p| [p[0], p[1]]);
        if slow.is_none_or(|t| t.elapsed() > SLOW) {
            slow = Some(Instant::now());
            let (new, wanted) = roads.next(base, here);
            *lock(&WANTED) = wanted;
            for r in &new {
                say(&mut link, ROADS, &r.bytes())?;
            }
            for tile in houses.next(here) {
                say(&mut link, HOUSES, &tile)?;
            }
            if let Some(here) = here {
                let region = region_at(here);
                let close = beside(here);
                around.retain(|r| close.contains(&r.number));
                for r in close {
                    if !around.iter().any(|a| a.number == r) {
                        around.extend(Region::read(base, r));
                    }
                }
                street = names.street(around.iter().find(|r| r.number == region).map_or(0, |r| r.street(here)));
            }
            for (kind, new) in [NAMES, SHOPS].into_iter().zip(names.news()) {
                if let Some(new) = new {
                    say(&mut link, kind, new.as_bytes())?;
                }
            }
            let to = *lock(&WAYPOINT_NOW);
            let now = to.and_then(|to| way(base, to)).unwrap_or_default();
            if told_way.as_ref() != Some(&now) {
                say(&mut link, WAY, list(&now).as_bytes())?;
                told_way = Some(now);
            }
        }
        if table.is_none_or(|t| t.elapsed() > TABLE) {
            table = Some(Instant::now());
            if let Some(all) = spots(base) {
                let now = stations(&all, &mut said);
                if now != told_stations {
                    say(&mut link, STATIONS, list(&now).as_bytes())?;
                    told_stations = now;
                }
                names.look(base, all.into_iter().filter_map(|s| s.shop).collect());
            }
        }
        if let Some(p) = place {
            if measured.is_none_or(|t| t.elapsed() > MEASURE) {
                measured = Some(Instant::now());
                let at = crate::carfn::theirs().and_then(|c| crate::car::position(c.0));
                limited.found(at.and_then(|at| limit(&around, at, p[2])));
            }
            // (Now and then, to be held against the game's own map.)
            if shown.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
                shown = Some(Instant::now());
                let near = around.iter().find(|r| r.number == region_at([p[0], p[1]])).and_then(|r| r.nearest([p[0], p[1]]));
                tracing::info!(at = ?p.map(f32::round), region = region_at([p[0], p[1]]), road_m = ?near, street, limit = ?limited.told, waypoint = ?*lock(&WAYPOINT_NOW), way = told_way.as_ref().map_or(0, Vec::len), have = roads.have.len(), "car map: where the car is");
            }
            let known = (roads.have.len(), roads.all.as_ref().map_or(0, HashSet::len));
            let now = told_place(p, *lock(&WAYPOINT_NOW), &street, limited.told, known, HONKS.load(Ordering::Relaxed));
            if now != told {
                say(&mut link, PLACE, now.as_bytes())?;
                told = now;
            }
        }
        link.set_nonblocking(true)?;
        std::thread::sleep(STEP);
    }
}

/// `{"x":1.0,"y":2.0,"h":90,"way":[1,2],"street":"A","have":3,"of":9,"honks":0}`:
/// the heading in degrees from north, to the east.
fn told_place(p: [f32; 3], way: Option<[f32; 2]>, street: &str, limit: Option<f32>, (have, of): (usize, usize), honks: u32) -> String {
    let way = way.map_or_else(String::new, |w| format!(",\"way\":[{:.0},{:.0}]", w[0], w[1]));
    let limit = limit.map_or_else(String::new, |l| format!(",\"limit\":{l:.2}"));
    let street = street.chars().filter(|c| !c.is_control()).take(40).collect::<String>().replace('\\', "\\\\").replace('"', "\\\"");
    format!("{{\"x\":{:.1},\"y\":{:.1},\"h\":{:.0}{way},\"street\":\"{street}\"{limit},\"have\":{have},\"of\":{of},\"honks\":{honks}}}", p[0], p[1], p[2])
}

fn order_of(b: &[u8]) -> Option<Order> {
    let at = [1, 5, 9].map(|i| f32_at(b, i));
    match b[0] {
        1 if at.iter().all(|v| v.is_finite() && v.abs() < 30000.0) => Some(Order::To(at)),
        2 => Some(Order::Nowhere),
        3 if at[0].is_finite() => Some(Order::Chime(at[0].clamp(0.0, 1.0))),
        _ => None,
    }
}

/// The chime, as a sound of the game's process, so that it goes with the game's
/// volume in Windows. (Through the car's radio it would only be heard while
/// that plays.)
fn chime(loud: f32) {
    use windows_sys::Win32::Media::Audio::{PlaySoundA, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // Windows reads it while it plays: it is never let go.
    static MADE: Mutex<Vec<(u32, &'static [u8])>> = Mutex::new(Vec::new());
    let step = (loud * 20.0).round() as u32;
    let mut made = lock(&MADE);
    let wave = match made.iter().find(|m| m.0 == step) {
        Some(m) => m.1,
        None => {
            let new: &'static [u8] = wave(step as f32 / 20.0).leak();
            made.push((step, new));
            new
        }
    };
    // SAFETY: a whole sound file that stays in memory.
    if unsafe { PlaySoundA(wave.as_ptr(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) } == 0 {
        tracing::info!("car map: Windows did not play the chime");
    }
}

/// Two soft notes, as a sound file: 48 kHz, one channel, 16 bits.
fn wave(loud: f32) -> Vec<u8> {
    const RATE: u32 = 48000;
    let note = |t: f32, from: f32, hz: f32| {
        let t = t - from;
        let tone = |k: f32| (std::f32::consts::TAU * hz * k * t).sin();
        if t < 0.0 { 0.0 } else { (tone(1.0) + 0.25 * tone(2.0)) * (t / 0.004).min(1.0) * (-t * 7.0).exp() }
    };
    let sound: Vec<u8> = (0..RATE * 9 / 10)
        .map(|i| i as f32 / RATE as f32)
        .flat_map(|t| (((note(t, 0.0, 988.0) + note(t, 0.16, 740.0)) * (0.9 - t).min(0.1) * 10.0 * loud * 0.3 * 32767.0) as i16).to_le_bytes())
        .collect();
    let size = sound.len() as u32;
    let mut b = Vec::with_capacity(44 + sound.len());
    b.extend(b"RIFF");
    b.extend((36 + size).to_le_bytes());
    b.extend(b"WAVEfmt ");
    for v in [16, 1 | 1 << 16, RATE, RATE * 2, 2 | 16 << 16] {
        b.extend(v.to_le_bytes());
    }
    b.extend(b"data");
    b.extend(size.to_le_bytes());
    b.extend(sound);
    b
}

/// Where a vehicle is, and its heading: its matrix has the way ahead at 0x50.
fn place(vehicle: usize) -> Option<[f32; 3]> {
    let b = read::<8>(vehicle + 0x50)?;
    let ([x, y, _], ahead) = (crate::car::position(vehicle)?, [f32_at(&b, 0), f32_at(&b, 4)]);
    let at = [x, y];
    let fine = ahead.iter().chain(&at).all(|v| v.is_finite()) && at.iter().all(|v| v.abs() < 30000.0) && at != [0.0; 2];
    fine.then(|| [at[0], at[1], ahead[0].atan2(ahead[1]).to_degrees().rem_euclid(360.0)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(region: u16, i: u16, at: [f32; 3], flags: u32, name: u32, first: u16, links: u8) -> Vec<u8> {
        let mut n = vec![0; NODE];
        for (k, v) in at.iter().enumerate() {
            n[k * 4..][..4].copy_from_slice(&v.to_le_bytes());
        }
        n[0xc..0x10].copy_from_slice(&flags.to_le_bytes());
        n[0x14..0x16].copy_from_slice(&region.to_le_bytes());
        n[0x16..0x18].copy_from_slice(&i.to_le_bytes());
        n[0x20..0x24].copy_from_slice(&name.to_le_bytes());
        n[0x26..0x28].copy_from_slice(&first.to_le_bytes());
        n[0x2b] = 3;
        n[0x2c] = links;
        n
    }

    fn link(region: u16, i: u16) -> Vec<u8> {
        let mut l = vec![0; LINK];
        l[4..6].copy_from_slice(&region.to_le_bytes());
        l[6..8].copy_from_slice(&i.to_le_bytes());
        l[0xc..0x10].copy_from_slice(&5.5f32.to_le_bytes());
        l[0x1a] = 2;
        l[0x1b] = 1;
        l
    }

    #[test]
    fn a_region_goes_to_the_program_with_each_road_once() {
        let r = region_at([100.0, -50.0]);
        let [x, y] = corner(r);
        assert_eq!((r, x, y), (39 * COLS + 30, 0.0, -512.0));
        let own = r as u16;
        let nodes = [node(own, 0, [10.0, -500.0, 2.0], 0x18, 7, 0, 1), node(own, 1, [20.0, -500.0, -2.0], 0, 8, 1, 2)].concat();
        let region = Region { number: r, nodes, links: [link(own, 1), link(own, 0), link(own + 1, 4)].concat() };
        let b = region.bytes();
        assert_eq!((u16_at(&b, 0), u16_at(&b, 2)), (own, 2));
        assert_eq!((u16_at(&b, 4), u16_at(&b, 6), u16_at(&b, 8) as i16), (138 * 64, 140 * 64, 16));
        assert_eq!((b[10], b[11], u32_at(&b, 12)), (3, 3, 7));
        assert_eq!(u16_at(&b, 20) as i16, -16);
        // One between the two, and one that leaves.
        assert_eq!(b[28..], [&2u32.to_le_bytes()[..], &[0, 0], &own.to_le_bytes(), &[1, 0, 0x12, 5], &[1, 0], &(own + 1).to_le_bytes(), &[4, 0, 0x12, 5]].concat());
        // The street: not the one on water, nor one that is far.
        assert_eq!((region.street([10.0, -500.0]), region.street([200.0, -500.0])), (8, 0));
    }

    #[test]
    fn the_speed_limit() {
        assert_eq!([0x4996, 0x4d07, 0, 0xbc00].map(half).map(|v| (v * 100.0).round()), [1117.0, 2011.0, 0.0, -100.0]);
        // Two roads that cross at [100, 100], the one to the north 20 m higher
        // from there on, and one over a region's edge.
        let own = region_at([100.0, 100.0]) as u16;
        let slow = |mut n: Vec<u8>, l: u16| { n[0x24..0x26].copy_from_slice(&l.to_le_bytes()); n };
        let nodes = [
            slow(node(own, 0, [20.0, 100.0, 5.0], 0, 7, 0, 1), 0x4996), slow(node(own, 1, [180.0, 100.0, 5.0], 0, 7, 1, 1), 0x4996),
            slow(node(own, 2, [100.0, 20.0, 5.0], 0, 8, 2, 1), 0x4d07), slow(node(own, 3, [100.0, 180.0, 5.0], 0, 8, 3, 1), 0x4d07),
            slow(node(own, 4, [500.0, 300.0, 5.0], 0, 9, 4, 1), 0),
        ];
        let links = [link(own, 1), link(own, 0), link(own, 3), link(own, 2), link(own + 1, 0)];
        let there = Region { number: usize::from(own) + 1, nodes: slow(node(own + 1, 0, [560.0, 300.0, 5.0], 0, 9, 0, 0), 0x4d07), links: Vec::new() };
        let all = [Region { number: own.into(), nodes: nodes.concat(), links: links.concat() }, there];
        let at = |x: f32, y: f32, z: f32, h: f32| limit(&all, [x, y, z], h).map(|v| (v * 2.23694).round());
        assert_eq!([at(60.0, 103.0, 6.0, 90.0), at(98.0, 101.0, 6.0, 268.0), at(98.0, 101.0, 6.0, 5.0)], [Some(25.0), Some(25.0), Some(45.0)]);
        assert_eq!([at(60.0, 103.0, 20.0, 90.0), at(60.0, 160.0, 6.0, 90.0)], [None, None]);
        assert_eq!(at(515.0, 300.0, 6.0, 90.0), Some(45.0));
        assert_eq!(beside([505.0, 300.0]), [usize::from(own), usize::from(own) + 1]);
        let mut l = Limit::default();
        let mut told = |new: Option<f32>, n: usize| { (0..n).for_each(|_| l.found(new)); l.told };
        assert_eq!([told(Some(11.0), 1), told(Some(20.0), 2), told(Some(11.0), 1), told(Some(20.0), 3), told(None, 9), told(None, 1)], [Some(11.0), Some(11.0), Some(11.0), Some(20.0), Some(20.0), None]);
    }

    #[test]
    fn what_the_program_wants() {
        let to = |x: f32| [&[1][..], &x.to_le_bytes(), &2f32.to_le_bytes(), &0f32.to_le_bytes()].concat();
        assert_eq!(order_of(&to(1.0)), Some(Order::To([1.0, 2.0, 0.0])));
        assert_eq!((order_of(&to(f32::NAN)), order_of(&[2; ORDER]), order_of(&[4; ORDER])), (None, Some(Order::Nowhere), None));
        assert_eq!(order_of(&[&[3][..], &5f32.to_le_bytes(), &[0; 8]].concat()), Some(Order::Chime(1.0)));
        let w = wave(1.0);
        assert_eq!((u32_at(&w, 4) as usize, u32_at(&w, 40) as usize, u16_at(&w, 20), u16_at(&w, 34)), (w.len() - 8, w.len() - 44, 1, 16));
        let loudest = w[44..].chunks_exact(2).map(|s| (u16_at(s, 0) as i16).unsigned_abs()).max().unwrap();
        assert!((8000..20000).contains(&loudest), "{loudest}");
    }

    #[test]
    fn places_by_sector() {
        let w = |i: i16, j: i16| f32::from_bits(u32::from(i as u16) | u32::from(j as u16) << 16);
        assert_eq!(world(&[10.5, 31.0, 3.0, w(-20, 7)]), [-629.5, 255.0]);
        assert_eq!(world(&[-617.0, -815.0, 3.0, w(-20, 7)]), [-617.0, -815.0]);
        assert_eq!((world(&[5.0, 6.0, 0.0, 0.0]), world(&[5.0, 6.0, 0.0, 1.0])), ([5.0, 6.0], [5.0, 6.0]));
    }

    #[test]
    fn what_the_program_is_told() {
        assert_eq!(told_place([1.0, -2.25, 90.0], Some([5.0, 6.0]), "A \"B\"", Some(11.176), (1, 9), 2), r#"{"x":1.0,"y":-2.2,"h":90,"way":[5,6],"street":"A \"B\"","limit":11.18,"have":1,"of":9,"honks":2}"#);
        assert_eq!((list(&[]), list(&[[1, -2], [3, 4]])), ("[]".into(), "[[1,-2],[3,4]]".into()));
        assert_eq!((joaat("gasstation"), joaat("gas")), (0x6a0b_f12f, 0xb951_a322));
    }
}
