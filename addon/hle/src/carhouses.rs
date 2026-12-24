//! The buildings of the game's own map, for the car screen's Maps, and which of
//! them have an interior. Build 1.0.2.1 only. `LARP_CAR_SCREEN_MAP_BUILDINGS=0`
//! leaves all of it alone; without `crate::carmap` there is none of it either.
//!
//! No map comes with this. The game's pause map has a layer of buildings, cut
//! into tiles. When it starts it reads a list with every building of each tile
//! (0x168bd30) and gives it to the tile (0x168c2b0): there [`listed`] looks on.
//! An entry ([`ENTRY`] bytes) has the building's own number at 0, what it is at
//! 4 (0 a building, 1 to 3 a floor or an inside that takes a building's place),
//! its interior at 8, the building it takes the place of at 0xc, and the box it
//! fills, in the world's metres, at 0x20 and 0x30. The game's map tints those
//! with an interior; so does ours.
//!
//! That gives every building as a box. Its shape is in the tile's models, which
//! the game loads when its map shows them. The tiles are asked for one or two at
//! a time, by the call the map makes itself ([`WANT`]), the shapes read from
//! there ([`shapes`]) and the tile let go. The program on this PC keeps them, so
//! that is done once. Models are as in the game's files: a dictionary, its
//! numbers at 0x20 and the models at 0x30, and so on ([`Mesh::read`]).
//!
//! What goes to the program is a tile at a time ([`bytes`]).

use std::collections::{HashMap, HashSet};
use std::mem::transmute;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use larp_loader::callhook::{self, Regs};

use crate::car::{pointer, read, read_into, read_u32};

/// Where a tile is given its buildings, and by what.
const GIVES: usize = 0x0168_c0c2;
const GIVEN: usize = 0x0168_c2b0;
/// Where the game's maps are brought up to date each frame, and by what: the one
/// place where tiles are asked for, so ours are too ([`frame`]).
const RUNS: usize = 0x0096_34e9;
const RUN: usize = 0x0096_3550;
/// A tile of buildings' own calls: asked for or let go, and looked after.
const TILE: usize = 0x0631_5cb0;
const WANT: usize = 0x02a5_8eb0;
const TEND: usize = 0x02a5_9190;
/// Who asks: the tile keeps a list of them. No view of the map has this number.
const OURS: u32 = 0x4c43_5331;
const ENTRY: usize = 0x40;
/// Tiles asked for at once, for how long at most, and how many may fail before
/// it is left alone.
const AT_ONCE: usize = 2;
const PATIENCE: Duration = Duration::from_secs(8);
const FAILS: usize = 6;
/// Steps of the shapes, in a metre.
const STEPS: f32 = 8.0;

const SITES: [(usize, &[u8]); 5] = [
    (GIVEN, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38]),
    (WANT, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x48]),
    (TEND, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x60, 0xc5, 0x79]),
    // Where the map finds a building's model, and its place in the list.
    (0x02a5_9244, &[0x48, 0x8b, 0x46, 0x38, 0x44, 0x0f, 0xb7, 0x41, 0x28]),
    (0x02a5_9298, &[0x48, 0x8b, 0x79, 0x30, 0x4a, 0x8b, 0x3c, 0xff]),
];

#[derive(Clone, Copy, Debug, PartialEq)]
struct House {
    id: u32,
    kind: u32,
    inside: u32,
    instead: u32,
    /// The box it fills: from x, y to x, y.
    bounds: [f32; 4],
}

struct Tile {
    at: usize,
    /// Its place in the layer, as one number ([`key`]).
    key: u16,
    houses: Vec<House>,
}

static TILES: Mutex<Vec<Tile>> = Mutex::new(Vec::new());
/// Counts the lists that came.
static CAME: AtomicUsize = AtomicUsize::new(0);
static LAST: Mutex<Option<Instant>> = Mutex::new(None);
static ON: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
/// Counts the frames.
static RAN: AtomicUsize = AtomicUsize::new(0);
/// Tiles to ask for, to look after and to let go, on the title's thread.
static JOBS: Mutex<Vec<(usize, Job)>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug, PartialEq)]
enum Job {
    Ask,
    Tend,
    Drop,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Before the title's code runs: it reads the list once, at its start.
pub fn install(base: usize) {
    if ["LARP_CAR_SCREEN_MAP_BUILDINGS", "LARP_CAR_SCREEN_MAP"].iter().any(|n| std::env::var(n).as_deref().map(str::trim) == Ok("0")) {
        tracing::info!("car map: no buildings (LARP_CAR_SCREEN_MAP_BUILDINGS=0)");
        return;
    }
    let other = SITES.iter().find(|(rva, code)| {
        let mut there = [0u8; 16];
        !(read_into(base + rva, &mut there[..code.len()]) && &there[..code.len()] == *code)
    });
    if let Some((rva, _)) = other {
        tracing::warn!("car map: unexpected code at title+{rva:#x}: no buildings");
        return;
    }
    BASE.store(base, Ordering::Release);
    // SAFETY: title code that does not run yet, checked by the calls.
    match unsafe { callhook::redirect_call(base + GIVES, base + GIVEN, listed).and_then(|()| callhook::redirect_call(base + RUNS, base + RUN, frame)) } {
        Ok(()) => ON.store(true, Ordering::Release),
        Err(e) => tracing::warn!("car map: no buildings: {e}"),
    }
}

/// A tile and its list, on their way to 0x168c2b0.
unsafe extern "C" fn listed(regs: *mut Regs) {
    // SAFETY: the thunk's.
    let (tile, list) = unsafe { ((*regs).rcx as usize, (*regs).rdx as usize) };
    let _ = std::panic::catch_unwind(|| {
        let Some(new) = taken(tile, list) else { return };
        let mut all = lock(&TILES);
        all.retain(|t| t.at != new.at && t.key != new.key);
        all.push(new);
        *lock(&LAST) = Some(Instant::now());
        CAME.fetch_add(1, Ordering::Release);
    });
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(b, at))
}

/// Row and column, 128 of each at most.
fn key(tile: usize) -> Option<u16> {
    let [a, b, c, d] = read::<4>(tile + 0x28)?;
    let (row, column) = (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]));
    (row < 128 && column < 128).then_some(row << 7 | column)
}

fn taken(tile: usize, list: usize) -> Option<Tile> {
    let many = usize::from(u16::from_le_bytes(read(list + 8)?));
    let mut b = vec![0; many * ENTRY];
    (many > 0 && read_into(pointer(list)?, &mut b)).then_some(())?;
    let houses = b.chunks_exact(ENTRY).map(|e| House { id: u32_at(e, 0), kind: u32_at(e, 4), inside: u32_at(e, 8), instead: u32_at(e, 0xc), bounds: [f32_at(e, 0x20), f32_at(e, 0x24), f32_at(e, 0x30), f32_at(e, 0x34)] });
    Some(Tile { at: tile, key: key(tile)?, houses: houses.collect() })
}

/// Which buildings have an interior, by their own numbers.
fn insides(tiles: &[Tile]) -> HashSet<u32> {
    let all = || tiles.iter().flat_map(|t| &t.houses);
    // (A number that many have is the one for none, whatever it is.)
    let mut many: HashMap<u32, usize> = HashMap::new();
    for h in all().filter(|h| h.kind == 0) {
        *many.entry(h.inside).or_default() += 1;
    }
    let most = (all().count() / 10).max(20);
    let none = |v: u32| v == 0 || v == u32::MAX || many.get(&v).is_some_and(|&n| n > most);
    let own = all().filter(|h| h.kind == 0 && !none(h.inside)).map(|h| h.id);
    let by_floor = all().filter(|h| (1..=3).contains(&h.kind) && h.instead != 0 && h.instead != u32::MAX).map(|h| h.instead);
    own.chain(by_floor).collect()
}

/// A line around a part of a building, in the world's metres.
type Line = Vec<[f32; 2]>;

/// For the program: the tile twice its key, or one more for shapes (u16), the
/// number of buildings (u16) and the place all is counted from (x and y, f32);
/// then of each what it is (a byte, 1 with an interior), the number of its lines
/// (a byte), and of each line the number of its points (a byte) and those, x and
/// y in 1/8 m (u16 each). A line around a hole goes the other way round.
fn bytes(key: u16, exact: bool, houses: &[(bool, Vec<Line>)]) -> Vec<u8> {
    let points = || houses.iter().flat_map(|h| &h.1).flatten();
    let [west, south] = [0, 1].map(|i| points().map(|p| p[i]).fold(f32::MAX, f32::min).floor());
    let fits = |h: &&(bool, Vec<Line>)| h.1.iter().flatten().all(|p| p[0] - west < 8000.0 && p[1] - south < 8000.0);
    let houses: Vec<_> = houses.iter().filter(|h| !h.1.is_empty()).filter(fits).take(u16::MAX.into()).collect();
    let mut out = Vec::with_capacity(12 + houses.len() * 32);
    out.extend((key << 1 | u16::from(exact)).to_le_bytes());
    out.extend((houses.len() as u16).to_le_bytes());
    out.extend(west.to_le_bytes());
    out.extend(south.to_le_bytes());
    for (inside, lines) in houses {
        out.extend([u8::from(*inside), lines.len().min(255) as u8]);
        for line in lines.iter().take(255) {
            out.push(line.len().min(255) as u8);
            for p in line.iter().take(255) {
                out.extend((((p[0] - west) * STEPS).round() as u16).to_le_bytes());
                out.extend((((p[1] - south) * STEPS).round() as u16).to_le_bytes());
            }
        }
    }
    out
}

fn square([x0, y0, x1, y1]: [f32; 4]) -> Line {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// A building there is something to show of.
fn shown(h: &&House) -> bool {
    let [x0, y0, x1, y1] = h.bounds;
    h.kind == 0 && h.bounds.iter().all(|v| v.is_finite() && v.abs() < 30000.0) && x1 - x0 > 0.5 && y1 - y0 > 0.5 && x1 - x0 < 2000.0 && y1 - y0 < 2000.0
}

// --- a building's model ---

struct Mesh {
    /// The box it says it fills: from x, y to x, y.
    bounds: [f32; 4],
    points: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
}

impl Mesh {
    /// The finest level of a drawable: its models at 0x50, of each the
    /// geometries at 8 and their number at 0x10.
    fn read(at: usize) -> Option<Self> {
        let head: [u8; 0xe0] = read(at)?;
        let v = |i: usize| f32_at(&head, i);
        let mut out = Self { bounds: [v(0x30), v(0x34), v(0x40), v(0x44)], points: Vec::new(), triangles: Vec::new() };
        let level = (0..4).find_map(|l| pointer(at + 0x50 + 8 * l))?;
        let models = pointer(level)?;
        for m in 0..usize::from(u16::from_le_bytes(read(level + 8)?)).min(16) {
            let model = pointer(models + 8 * m)?;
            let geometries = pointer(model + 8)?;
            for g in 0..usize::from(u16::from_le_bytes(read(model + 0x10)?)).min(64) {
                let (points, triangles) = geometry(pointer(geometries + 8 * g)?)?;
                let from = out.points.len() as u32;
                out.points.extend(points);
                out.triangles.extend(triangles.into_iter().map(|t| t.map(|i| i + from)));
            }
        }
        (!out.triangles.is_empty()).then_some(out)
    }
}

/// What a buffer holds, a word at a time: their number at 8, themselves at 0x18.
fn buffer(at: usize) -> Option<Vec<u8>> {
    let words = read_u32(at + 8)? as usize;
    let mut b = vec![0; words * 4];
    ((32..=1 << 20).contains(&words) && read_into(pointer(at + 0x18)?, &mut b)).then_some(b)
}

/// The points and triangles of a geometry: its points' buffer at 8, how they lie
/// there at 0x40 of that, and at 0x40 a record with the triangles' buffer.
fn geometry(at: usize) -> Option<(Vec<[f32; 3]>, Vec<[u32; 3]>)> {
    let points = pointer(at + 8)?;
    let lies: [u8; 0x140] = read(pointer(points + 0x40)?)?;
    let many = (u64::from_le_bytes(lies[0x138..].try_into().ok()?) >> 10) as usize;
    let data = buffer(points)?;
    let from = u32_at(&lies, 0) as usize;
    let points = places(&data, from, (lies[0x104], lies[0xd0]), many)?;
    let triangles = triangles(&buffer(pointer(pointer(at + 0x40)?)?)?, many)?;
    Some((points, triangles))
}

/// The places of the points: three floats, or 8 bytes of whole steps from an origin.
fn places(data: &[u8], from: usize, (form, size): (u8, u8), many: usize) -> Option<Vec<[f32; 3]>> {
    let all = data.get(from..from.checked_add(many.checked_mul(size.into())?)?)?;
    match (form, size) {
        (6, 12) => Some(all.chunks_exact(12).map(|p| [f32_at(p, 0), f32_at(p, 4), f32_at(p, 8)]).collect()),
        (0x10, 8) => {
            let origin = [0x60, 0x64, 0x68].map(|i| f32_at(data, i));
            let step = [0x70, 0x74, 0x78].map(|i| f32_at(data, i));
            let axes = [[2, 1, 0], [2, 0, 1], [0, 1, 2]].get(u32_at(data, 0x6c) as usize)?;
            let one = |p: &[u8]| {
                let (low, high) = (u32_at(p, 0), u32_at(p, 4));
                let steps = [low >> 8, (high & 0xffff) << 8 | low & 0xff, high >> 16];
                let mut out = [0.0; 3];
                for i in 0..3 {
                    out[axes[i]] = origin[i] + steps[i] as f32 * step[i];
                }
                out
            };
            Some(all.chunks_exact(8).map(one).collect())
        }
        _ => None,
    }
}

/// The triangles: three words (the number of groups, of triangles and of the
/// points listed), four words a group, one word a triangle (three numbers of 7
/// bits, within its group's piece of the list), and the list (u16).
fn triangles(data: &[u8], points: usize) -> Option<Vec<[u32; 3]>> {
    let word = |i: usize| data.get(i * 4..i * 4 + 4).map(|w| u32_at(w, 0));
    let (groups, many, listed) = ((word(0)? & 0xffff) as usize, word(1)? as usize, word(2)? as usize);
    let list = data.get(4 * (3 + 4 * groups + many)..)?.get(..listed.checked_mul(2)?)?;
    let mut starts: Vec<(usize, usize)> = Vec::with_capacity(groups);
    for g in 0..groups {
        let w = word(3 + 4 * g + 1)? as usize;
        let (mut a, mut b) = (w & 0xffff, w >> 16);
        // (Of 16 bits each: they may have gone round.)
        if let Some(&(x, y)) = starts.last() {
            while a < x {
                a += 1 << 16;
            }
            while b < y {
                b += 1 << 16;
            }
        }
        starts.push((a, b));
    }
    let mut group = 0;
    (0..many)
        .map(|i| {
            while group + 1 < groups && i >= starts[group + 1].1 {
                group += 1;
            }
            let w = word(3 + 4 * groups + i)?;
            let mut t = [0; 3];
            for (c, t) in t.iter_mut().enumerate() {
                let at = 2 * (starts.get(group)?.0 + (w >> (7 * c) & 0x7f) as usize);
                *t = u32::from(u16::from_le_bytes([*list.get(at)?, *list.get(at + 1)?]));
                (*t < points as u32).then_some(())?;
            }
            Some(t)
        })
        .collect()
}

/// The lines around what a model covers, seen from above. Roofs of different
/// heights that lie against each other become one.
fn around(mesh: &Mesh, by: [f32; 2]) -> Vec<Line> {
    let flat: Vec<[i32; 2]> = mesh.points.iter().map(|p| [0, 1].map(|i| ((p[i] + by[i]) * STEPS).round() as i32)).collect();
    let mut edges: HashMap<([i32; 2], [i32; 2]), i32> = HashMap::new();
    for t in &mesh.triangles {
        let [a, mut b, mut c] = t.map(|i| flat[i as usize]);
        let area = i64::from(b[0] - a[0]) * i64::from(c[1] - a[1]) - i64::from(b[1] - a[1]) * i64::from(c[0] - a[0]);
        if area.abs() <= 1 {
            continue; // a wall
        }
        if area < 0 {
            std::mem::swap(&mut b, &mut c);
        }
        for (p, q) in [(a, b), (b, c), (c, a)] {
            *edges.entry((p, q)).or_default() += 1;
        }
    }
    let mut next: HashMap<[i32; 2], Vec<[i32; 2]>> = HashMap::new();
    let mut outer: Vec<_> = edges.iter().filter(|((p, q), n)| **n > edges.get(&(*q, *p)).copied().unwrap_or(0)).map(|(e, _)| *e).collect();
    outer.sort_unstable();
    for (p, q) in &outer {
        next.entry(*p).or_default().push(*q);
    }
    let mut lines: Vec<(i64, Vec<[i32; 2]>)> = Vec::new();
    for (p, _) in &outer {
        while next.get(p).is_some_and(|n| !n.is_empty()) {
            let (mut line, mut at) = (vec![*p], *p);
            while let Some(to) = next.get_mut(&at).and_then(Vec::pop) {
                // (Where a line meets itself it is two.)
                if let Some(i) = line.iter().position(|q| *q == to) {
                    keep(&mut lines, line.split_off(i));
                    if line.is_empty() {
                        break;
                    }
                }
                line.push(to);
                at = to;
            }
        }
    }
    lines.sort_by_key(|l| std::cmp::Reverse(l.0));
    lines.truncate(16);
    lines.into_iter().map(|l| l.1.into_iter().map(|p| p.map(|v| v as f32 / STEPS)).collect()).collect()
}

/// Keeps a closed line if it goes around something, without the points that say nothing.
fn keep(lines: &mut Vec<(i64, Vec<[i32; 2]>)>, mut line: Vec<[i32; 2]>) {
    // How far `b` is from the line through its neighbours: under a quarter of a metre it goes.
    let idle = |a: [i32; 2], b: [i32; 2], c: [i32; 2]| {
        let (dx, dy) = (f64::from(c[0] - a[0]), f64::from(c[1] - a[1]));
        let off = f64::from(b[0] - a[0]) * dy - f64::from(b[1] - a[1]) * dx;
        off.abs() <= f64::from(STEPS) / 4.0 * dx.hypot(dy)
    };
    let mut i = 0;
    let mut since = 0;
    while line.len() > 3 && since < line.len() {
        let n = line.len();
        if idle(line[(i + n - 1) % n], line[i % n], line[(i + 1) % n]) {
            line.remove(i % n);
            i = i.min(line.len()) % line.len();
            since = 0;
        } else {
            i = (i + 1) % n;
            since += 1;
        }
    }
    let n = line.len();
    let area: i64 = (0..n).map(|i| (line[i], line[(i + 1) % n])).map(|(a, b)| i64::from(a[0]) * i64::from(b[1]) - i64::from(b[0]) * i64::from(a[1])).sum();
    // (Two square metres.)
    if n >= 3 && area.abs() > (4.0 * STEPS * STEPS) as i64 {
        lines.push((area.abs(), line));
    }
}

/// The shapes of a loaded tile's buildings: none if it is not there, or was let go meanwhile.
fn shapes(tile: &Tile, inside: &HashSet<u32>) -> Option<(Vec<u8>, usize)> {
    let there = || (read::<1>(tile.at + 0x2c)? == [1]).then(|| pointer(tile.at + 0x30)).flatten();
    let models = there()?;
    let many = usize::from(u16::from_le_bytes(read(models + 0x28)?));
    let (mut ids, mut places) = (vec![0; many * 4], vec![0; many * 8]);
    (many > 0 && read_into(pointer(models + 0x20)?, &mut ids) && read_into(pointer(models + 0x30)?, &mut places)).then_some(())?;
    let by: HashMap<u32, usize> = ids.chunks_exact(4).zip(places.chunks_exact(8)).map(|(i, p)| (u32_at(i, 0), usize::from_le_bytes(p.try_into().expect("8 bytes")))).collect();
    let mut exact = 0;
    let houses: Vec<_> = tile
        .houses
        .iter()
        .filter(shown)
        .map(|h| {
            let lines = by.get(&h.id).and_then(|&at| Mesh::read(at)).map(|m| {
                // A model counts from the world's corner, or from a place of its own.
                let mid = |b: [f32; 4]| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
                let (a, b) = (mid(h.bounds), mid(m.bounds));
                let by = [a[0] - b[0], a[1] - b[1]].map(|v| if v.abs() < 1.0 { 0.0 } else { v });
                around(&m, by)
            });
            let near = |l: &Vec<Line>| {
                let [x0, y0, x1, y1] = h.bounds;
                !l.is_empty() && l.iter().flatten().all(|p| p[0] > x0 - 5.0 && p[0] < x1 + 5.0 && p[1] > y0 - 5.0 && p[1] < y1 + 5.0)
            };
            let lines = lines.filter(near);
            exact += usize::from(lines.is_some());
            (inside.contains(&h.id), lines.unwrap_or_else(|| vec![square(h.bounds)]))
        })
        .collect();
    (there()? == models).then(|| (bytes(tile.key, true, &houses), exact))
}

// --- for the link ---

/// What of it the program has, and what it gets.
#[derive(Default)]
pub(crate) struct Houses {
    /// The program said all it has.
    ready: bool,
    have: HashSet<u16>,
    /// How many lists there were when they were last told.
    told: usize,
    asked: HashMap<usize, Instant>,
    failed: HashSet<usize>,
    inside: HashSet<u32>,
    /// None of the models could be read.
    hopeless: bool,
    read: usize,
    done: bool,
    ran: usize,
}

impl Houses {
    /// `4` and what the program has, in twos of bytes; `5` once that is all.
    pub(crate) fn has(&mut self, order: &[u8]) {
        match order[0] {
            4 => self.have.extend(order[1..].chunks_exact(2).map(|k| u16::from_le_bytes([k[0], k[1]])).filter(|k| *k != u16::MAX)),
            _ => self.ready = true,
        }
    }

    /// What goes to the program now. `here`: where the player is.
    pub(crate) fn next(&mut self, here: Option<[f32; 2]>) -> Vec<Vec<u8>> {
        // (The list comes in one go: once it is through.)
        if !self.ready || !ON.load(Ordering::Acquire) || lock(&LAST).is_none_or(|t| t.elapsed() < Duration::from_secs(3)) {
            return Vec::new();
        }
        let tiles = lock(&TILES);
        let came = CAME.load(Ordering::Acquire);
        let mut out = Vec::new();
        if self.told != came {
            self.told = came;
            self.inside = insides(&tiles);
            if self.asked.is_empty() {
                self.log(&tiles);
            }
            for t in tiles.iter() {
                if [0, 1].iter().any(|q| self.have.contains(&(t.key << 1 | q))) {
                    continue;
                }
                let houses: Vec<_> = t.houses.iter().filter(shown).map(|h| (self.inside.contains(&h.id), vec![square(h.bounds)])).collect();
                if !houses.is_empty() {
                    out.push(bytes(t.key, false, &houses));
                    self.have.insert(t.key << 1);
                }
            }
        }
        if self.hopeless || self.done {
            return out;
        }
        let mut jobs = Vec::new();
        let left: Vec<&Tile> = tiles.iter().filter(|t| !self.have.contains(&(t.key << 1 | 1)) && t.houses.iter().any(|h| shown(&h))).collect();
        for t in left {
            // (Also one that the game's own map has loaded.)
            let Some((b, exact)) = shapes(t, &self.inside) else { continue };
            if exact == 0 {
                self.fail(t.at, "its models could not be read");
            } else {
                if self.read == 0 {
                    tracing::info!(tile = t.key, exact, of = t.houses.len(), "car map: the shapes of buildings can be read");
                }
                self.read += 1;
                self.have.insert(t.key << 1 | 1);
                out.push(b);
            }
            if self.asked.remove(&t.at).is_some() {
                jobs.push((t.at, Job::Drop));
            }
            if out.len() >= 4 {
                break;
            }
        }
        // (No frames, no tiles: the title stands still, or loads.)
        let ran = RAN.load(Ordering::Acquire);
        if ran == std::mem::replace(&mut self.ran, ran) {
            self.asked.values_mut().for_each(|t| *t = Instant::now());
        }
        let late: Vec<usize> = self.asked.iter().filter(|a| a.1.elapsed() > PATIENCE).map(|a| *a.0).collect();
        for at in late {
            self.asked.remove(&at);
            jobs.push((at, Job::Drop));
            self.fail(at, "it did not come");
        }
        if let Some(here) = here {
            let far = |t: &&Tile| t.houses.first().map_or(0, |h| (h.bounds[0] - here[0]).hypot(h.bounds[1] - here[1]) as i64);
            let mut left: Vec<&Tile> = tiles.iter().filter(|t| !self.have.contains(&(t.key << 1 | 1)) && !self.asked.contains_key(&t.at) && !self.failed.contains(&t.at) && t.houses.iter().any(|h| shown(&h))).collect();
            left.sort_unstable_by_key(far);
            if left.is_empty() && self.asked.is_empty() {
                self.done = true;
                tracing::info!(read = self.read, failed = self.failed.len(), "car map: all buildings are done");
            }
            for t in left.into_iter().take(AT_ONCE.saturating_sub(if self.hopeless { AT_ONCE } else { self.asked.len() })) {
                self.asked.insert(t.at, Instant::now());
                jobs.push((t.at, Job::Ask));
            }
        }
        jobs.extend(self.asked.keys().map(|at| (*at, Job::Tend)));
        let mut waiting = lock(&JOBS);
        // (The title may be stopped: what waits once is enough.)
        for j in jobs {
            if !waiting.contains(&j) {
                waiting.push(j);
            }
        }
        out
    }

    fn fail(&mut self, at: usize, why: &str) {
        self.failed.insert(at);
        if self.failed.len() == 1 {
            tracing::info!("car map: a tile of buildings keeps its boxes: {why}");
        }
        if self.read == 0 && self.failed.len() >= FAILS {
            self.hopeless = true;
            tracing::warn!("car map: buildings are shown as boxes: {why}");
        }
    }

    fn log(&self, tiles: &[Tile]) {
        let all = || tiles.iter().flat_map(|t| &t.houses);
        let mut kinds: HashMap<u32, usize> = HashMap::new();
        let mut inside: HashMap<u32, usize> = HashMap::new();
        for h in all() {
            *kinds.entry(h.kind).or_default() += 1;
            *inside.entry(h.inside).or_default() += 1;
        }
        let mut most: Vec<_> = inside.into_iter().map(|(v, n)| (n, v)).collect();
        most.sort_unstable_by(|a, b| b.cmp(a));
        most.truncate(4);
        tracing::info!(tiles = tiles.len(), buildings = all().filter(|h| h.kind == 0).count(), with_interior = self.inside.len(), kinds = ?kinds, interiors = ?most, have = self.have.len(), first = ?all().next(), "car map: the game's buildings");
    }
}

impl Drop for Houses {
    fn drop(&mut self) {
        lock(&JOBS).extend(self.asked.keys().map(|at| (*at, Job::Drop)));
    }
}

/// Once a frame, where the title looks after its maps.
unsafe extern "C" fn frame(_: *mut Regs) {
    let base = BASE.load(Ordering::Acquire);
    RAN.fetch_add(1, Ordering::Release);
    let jobs = std::mem::take(&mut *lock(&JOBS));
    for (tile, job) in jobs {
        // (It may be gone, with the map it was part of.)
        if pointer(tile) != Some(base + TILE) {
            continue;
        }
        // SAFETY: SITES say these are the tile's own calls, and it is one; as the
        // title's map makes them.
        unsafe {
            match job {
                Job::Ask | Job::Drop => drop(transmute::<usize, extern "system" fn(usize, u8, u32) -> u8>(base + WANT)(tile, u8::from(job == Job::Ask), OURS)),
                Job::Tend => drop(transmute::<usize, extern "system" fn(usize) -> u8>(base + TEND)(tile)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat box of points as the game keeps them: 8 bytes each, from an origin.
    fn stored(points: &[[u32; 3]]) -> Vec<u8> {
        let mut b = vec![0; 0x80];
        for (i, v) in [(0x60, 100.0f32), (0x64, 200.0), (0x68, 5.0), (0x70, 0.5), (0x74, 0.5), (0x78, 0.5)] {
            b[i..i + 4].copy_from_slice(&v.to_le_bytes());
        }
        b[0x6c] = 2;
        for [x, y, z] in points {
            b.extend((x << 8 | y & 0xff).to_le_bytes());
            b.extend((y >> 8 | z << 16).to_le_bytes());
        }
        b
    }

    fn listed_triangles(all: &[[u32; 3]], points: u16) -> Vec<u8> {
        let mut w = vec![1 | 1 << 31, all.len() as u32, u32::from(points), 0, 0, 0, 0];
        w.extend(all.iter().map(|t| t[0] | t[1] << 7 | t[2] << 14));
        let mut b: Vec<u8> = w.iter().flat_map(|w| w.to_le_bytes()).collect();
        b.extend((0..points).flat_map(u16::to_le_bytes));
        b
    }

    #[test]
    fn a_model_becomes_the_line_around_it() {
        // An L of two roofs, the second higher, and a wall between.
        let points = [[0, 0, 0], [40, 0, 0], [40, 20, 0], [0, 20, 0], [0, 20, 9], [20, 20, 9], [20, 60, 9], [0, 60, 9], [20, 20, 0]];
        let places = places(&stored(&points), 0x80, (0x10, 8), points.len()).unwrap();
        assert_eq!((places[0], places[6]), ([100.0, 200.0, 5.0], [110.0, 230.0, 9.5]));
        let all = [[0, 1, 2], [0, 2, 8], [0, 8, 3], [4, 6, 5], [4, 6, 7], [3, 8, 5]];
        let triangles = triangles(&listed_triangles(&all, 9), 9).unwrap();
        assert_eq!(triangles, all);
        let mesh = Mesh { bounds: [100.0, 200.0, 120.0, 230.0], points: places, triangles };
        let lines = around(&mesh, [1000.0, 0.0]);
        assert_eq!(lines.len(), 1);
        let mut line = lines[0].clone();
        let first = line.iter().position(|p| *p == [1100.0, 200.0]).unwrap();
        line.rotate_left(first);
        assert_eq!(line, [[1100.0, 200.0], [1120.0, 200.0], [1120.0, 210.0], [1110.0, 210.0], [1110.0, 230.0], [1100.0, 230.0]]);
    }

    #[test]
    fn a_yard_is_a_hole() {
        let p = |x: u32, y: u32| [x, y, 0];
        let points = [p(0, 0), p(60, 0), p(60, 60), p(0, 60), p(20, 20), p(40, 20), p(40, 40), p(20, 40)];
        let all = [[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
        let mesh = Mesh { bounds: [0.0; 4], points: places(&stored(&points), 0x80, (0x10, 8), 8).unwrap(), triangles: all.to_vec() };
        let lines = around(&mesh, [0.0; 2]);
        let area = |l: &Line| (0..l.len()).map(|i| l[i][0] * l[(i + 1) % l.len()][1] - l[(i + 1) % l.len()][0] * l[i][1]).sum::<f32>() / 2.0;
        assert_eq!(lines.iter().map(area).collect::<Vec<_>>(), [900.0, -100.0]);
    }

    #[test]
    fn wild_models_are_none() {
        assert!(triangles(&[0; 8], 4).is_none());
        assert!(triangles(&listed_triangles(&[[0, 1, 9]], 3), 3).is_none());
        assert!(places(&stored(&[]), 0x80, (0x10, 8), 9).is_none());
        assert!(places(&stored(&[[0; 3]]), 0x80, (7, 8), 1).is_none());
    }

    #[test]
    fn those_with_an_interior_and_what_the_program_gets() {
        let h = |id, kind, inside, instead| House { id, kind, inside, instead, bounds: [id as f32 * 10.0, -50.0, id as f32 * 10.0 + 5.0, -42.5] };
        let mut houses = vec![h(1, 0, 77, 0), h(2, 0, 0, 0), h(3, 0, 0, 0), h(4, 2, 88, 3)];
        // (A number for none that is not 0.)
        houses.extend((5..60).map(|i| h(i, 0, 0x1234, 0)));
        let tile = Tile { at: 1, key: 3 << 7 | 2, houses };
        let inside = insides(std::slice::from_ref(&tile));
        assert_eq!({ let mut i: Vec<_> = inside.iter().copied().collect(); i.sort_unstable(); i }, [1, 3]);
        let b = bytes(tile.key, false, &tile.houses[..2].iter().map(|h| (inside.contains(&h.id), vec![square(h.bounds)])).collect::<Vec<_>>());
        assert_eq!(b[..4], [4, 3, 2, 0]);
        assert_eq!((f32_at(&b, 4), f32_at(&b, 8)), (10.0, -50.0));
        assert_eq!(b[12..19], [1, 1, 4, 0, 0, 0, 0]);
        assert_eq!(b.len(), 12 + 2 * (2 + 1 + 16));
        assert_eq!(b[31..34], [0, 1, 4]);
    }
}
