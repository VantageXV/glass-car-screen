//! Where a car's screens are once the car is bent: the camera
//! (`crate::carcam`) goes to where a screen is, not to where it was built.
//! Build 1.0.2.1 only, and read only: another thread's reads of the title's
//! memory, each one checked.
//!
//! The title bends a car by a cage: points ([`Cage::rest`], where they were
//! built, and `now`), and cells of eight of them, a box each, that carry
//! what lies inside them. Its shader moves the car's vertices by it (named
//! `vehicle_deform`; 0x5473810 fills in what it reads, `now` less `rest`), and
//! the title's own code what is fixed to the car, by the cell nearest to it
//! and its place in that (0xc7c360, 0x10862f0). So does this, for nine points
//! of a screen.
//!
//! The car's own part ([`DRAW`]) leads to it: what is drawn of the entity at
//! 0x18, its pieces at 0x170 of that, the cage at 0x118 of those. Of a cage:
//! what it was built as at 0x78 (groups of cells at 0x30, their number at 0x38,
//! the points at 0x40, the cells at 0x60), its pieces' state at 0x110,
//! the number of points at 0x13c and where they are now at 0x140.
//!
//! `LARP_CAR_SCREEN_BENT=0` leaves the screens where they were built.

use std::sync::{Mutex, OnceLock};

use larp_gpu::dashscreen::{DISPLAYS, Stand};

use crate::car::{component, pointer, read, read_into, read_u32};

/// The tables of the parts of an entity of a vehicle's kind, and where the
/// drawn one's slot is.
const DRAW: [usize; 3] = [0x0abb_f834, 0x0abb_f840, 0x0abb_f850];
const DRAW_SLOT: usize = 0x0abb_f881;
/// A handle's kind, and a vehicle's.
const KIND: u32 = 0x003e_0000;
const VEHICLE: u32 = 0x0004_0000;
/// The most points the title gives its shader (0xb1b408), and the most cells
/// and groups looked at.
const POINTS: usize = 0x600;
const CELLS: usize = 0x1000;
const GROUPS: usize = 0x100;
/// Less than this is no move, more than that is no screen's, in metres.
const LEAST: f32 = 0.002;
const MOST: f32 = 1.5;
/// Farther from every cell than this, a screen isn't in the cage.
const NEAR: f32 = 0.25;

const SITES: [(usize, &[u8]); 6] = [
    // What is drawn of an entity of this kind.
    (0x4e2_5902, &[0x8b, 0x8e, 0x9c, 0, 0, 0]),
    (0x4e2_5990, &[0xb8, 0x11, 5, 0, 0, 0x48, 0x8d, 0x15, 0x14, 0x9a, 0xd9, 5]),
    // The cage of its pieces.
    (0x4e9_8ae5, &[0x48, 0x8b, 0x81, 0x18, 1, 0, 0]),
    // What the shader is given: the points now ...
    (0x547_38e0, &[0x4c, 0x8b, 0x56, 0x78, 0x4c, 0x8b, 0x9e, 0x40, 1, 0, 0]),
    // ... and as built.
    (0x547_38ee, &[0x4d, 0x8b, 0x52, 0x40]),
    // The cells: 32 bytes each.
    (0x0c7_c506, &[0x41, 0xc1, 0xe2, 5, 0x4c, 3, 0x53, 0x60]),
];

type V = [f32; 3];

/// What a cage was built as.
struct Cage {
    /// Where that is.
    at: usize,
    rest: Vec<V>,
    /// Eight points of each cell: bit 2 of a corner's number is its first way
    /// on, bit 1 its second and bit 0 its third.
    cells: Vec<[u16; 8]>,
    groups: Vec<Group>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Group {
    cells: (usize, usize),
    /// The number of its piece.
    piece: usize,
}

/// A point's place in the cage: the cell's points, how much each counts, and
/// what is left between the cell and it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    points: [u16; 8],
    by: [f32; 8],
    off: V,
}

/// A screen's nine points, row by row, and the group they are in.
type Nine = (usize, [Held; 9]);

/// The cage last looked at, and the screens in it.
struct Known {
    cage: Cage,
    /// The screens as built. (One may be made larger while the game runs.)
    built: [Option<Stand>; DISPLAYS],
    held: [Option<Nine>; DISPLAYS],
}

fn less(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}

fn plus(a: V, b: V, by: f32) -> V {
    std::array::from_fn(|i| a[i] + b[i] * by)
}

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn long(a: V) -> f32 {
    dot(a, a).sqrt()
}

/// How much each corner counts at `t` in a cell.
fn shares(t: V) -> [f32; 8] {
    std::array::from_fn(|n| (0..3).map(|i| if n >> (2 - i) & 1 == 1 { t[i] } else { 1.0 - t[i] }).product())
}

/// Where that is.
fn mixed(corners: &[V; 8], by: &[f32; 8]) -> V {
    std::array::from_fn(|k| (0..8).map(|n| corners[n][k] * by[n]).sum())
}

/// The place in a cell nearest to `p`: how much each corner counts there.
fn within(corners: &[V; 8], p: V) -> [f32; 8] {
    let mut t = [0.5f32; 3];
    for _ in 0..10 {
        let off = less(p, mixed(corners, &shares(t)));
        // How it moves with each of the three.
        let way: [V; 3] = std::array::from_fn(|i| {
            let (mut a, mut b) = (t, t);
            (a[i], b[i]) = (0.0, 1.0);
            less(mixed(corners, &shares(b)), mixed(corners, &shares(a)))
        });
        let full = dot(way[0], cross(way[1], way[2]));
        if full.abs() < 1e-9 {
            break;
        }
        let step = [cross(way[1], way[2]), cross(way[2], way[0]), cross(way[0], way[1])].map(|c| dot(off, c) / full);
        let next: V = std::array::from_fn(|i| (t[i] + step[i]).clamp(0.0, 1.0));
        let moved = long(less(next, t));
        t = next;
        if moved < 1e-5 {
            break;
        }
    }
    shares(t)
}

impl Cage {
    fn read(at: usize, points: usize) -> Option<Cage> {
        let many = usize::from(u16::from_le_bytes(read(at + 0x38)?));
        if !(1..=GROUPS).contains(&many) || !(1..=POINTS).contains(&points) {
            return None;
        }
        let (first, built, boxes) = (pointer(at + 0x30)?, pointer(at + 0x40)?, pointer(at + 0x60)?);
        let mut raw = vec![0; many * 22];
        read_into(first, &mut raw).then_some(())?;
        let groups: Vec<Group> = raw
            .chunks_exact(22)
            .map(|g| {
                let v = |i: usize| usize::from(u16::from_le_bytes([g[i], g[i + 1]]));
                Group { cells: (v(0xa), v(0xa) + v(8)), piece: v(0xc) }
            })
            .collect();
        let count = groups.iter().map(|g| g.cells.1).max()?;
        (1..=CELLS).contains(&count).then_some(())?;
        let mut raw = vec![0; count * 32];
        read_into(boxes, &mut raw).then_some(())?;
        let cells: Vec<[u16; 8]> = raw.chunks_exact(32).map(|c| std::array::from_fn(|n| u16::from_le_bytes([c[n * 2], c[n * 2 + 1]]))).collect();
        let mut raw = vec![0; points * 12];
        read_into(built, &mut raw).then_some(())?;
        let rest: Vec<V> = raw.chunks_exact(12).map(floats).collect();
        let known = |c: &[u16; 8]| c.iter().all(|&n| usize::from(n) < points);
        let fine = groups.iter().flat_map(|g| &cells[g.cells.0.min(g.cells.1)..g.cells.1]).all(known) && rest.iter().flatten().all(|v| v.abs() < 50.0);
        fine.then_some(Cage { at, rest, cells, groups })
    }

    /// `p` in the group's cell nearest to it, and how far from that it is.
    fn hold(&self, group: &Group, p: V) -> Option<(Held, f32)> {
        let mut best: Option<(Held, f32)> = None;
        for points in &self.cells[group.cells.0..group.cells.1] {
            let corners = points.map(|n| self.rest[usize::from(n)]);
            // (No nearer than its bounds are.)
            let bounds: V = std::array::from_fn(|k| {
                let (lo, hi) = corners.iter().fold((f32::MAX, f32::MIN), |(lo, hi), c| (lo.min(c[k]), hi.max(c[k])));
                (lo - p[k]).max(p[k] - hi).max(0.0)
            });
            if best.as_ref().is_some_and(|b| long(bounds) >= b.1) {
                continue;
            }
            let by = within(&corners, p);
            let off = less(p, mixed(&corners, &by));
            if best.as_ref().is_none_or(|b| long(off) < b.1) {
                best = Some((Held { points: *points, by, off }, long(off)));
            }
        }
        best
    }

    /// The nine points of a screen, in the group its middle is in or nearest to.
    fn nine(&self, stand: &Stand) -> Option<Nine> {
        let near = |g: &Group| self.hold(g, stand.centre).map_or(f32::MAX, |h| h.1);
        let mut best = (0, f32::MAX);
        for (n, g) in self.groups.iter().enumerate() {
            let d = near(g);
            // (Inside of several: the first.)
            if d + 1e-4 < best.1 {
                best = (n, d);
            }
        }
        if best.1 > NEAR {
            return None;
        }
        let group = &self.groups[best.0];
        let mut held = [Held { points: [0; 8], by: [0.0; 8], off: [0.0; 3] }; 9];
        for (n, h) in held.iter_mut().enumerate() {
            let [x, y] = side(n);
            *h = self.hold(group, plus(plus(stand.centre, stand.right, x * stand.wide * 0.5), stand.up, y * stand.high * 0.5))?.0;
        }
        Some((best.0, held))
    }
}

/// Which way of the middle point `n` of the nine is: across and up.
fn side(n: usize) -> [f32; 2] {
    [(n % 3) as f32 - 1.0, 1.0 - (n / 3) as f32]
}

fn floats(b: &[u8]) -> V {
    std::array::from_fn(|i| f32::from_le_bytes(std::array::from_fn(|k| b[i * 4 + k])))
}

/// The screen as its points lie now; as it was if that is no move, or none
/// that a screen makes.
fn bent(stand: &Stand, held: &[Held; 9], rest: &[V], now: impl Fn(u16) -> Option<V>) -> Option<Stand> {
    let mut points = [[0.0; 3]; 9];
    let mut most = 0.0f32;
    for (h, to) in held.iter().zip(&mut points) {
        let mut corners = [[0.0; 3]; 8];
        for (c, &n) in corners.iter_mut().zip(&h.points) {
            *c = now(n)?;
        }
        let was = h.points.map(|n| rest[usize::from(n)]);
        let (from, at) = (mixed(&was, &h.by), mixed(&corners, &h.by));
        most = most.max(long(less(at, from)));
        *to = plus(at, h.off, 1.0);
    }
    if most > MOST || !points.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    if most < LEAST {
        return Some(*stand);
    }
    let sum = |by: fn(usize) -> f32| points.iter().enumerate().fold([0.0; 3], |s, (n, p)| plus(s, *p, by(n)));
    let centre = sum(|_| 1.0 / 9.0);
    // Half its width and height: six points are a half away.
    let (right, up) = (sum(|n| side(n)[0] / 6.0), sum(|n| side(n)[1] / 6.0));
    let wide = long(right);
    let right = right.map(|v| v / wide);
    let up = plus(up, right, -dot(up, right));
    let high = long(up);
    let up = up.map(|v| v / high);
    let new = Stand { centre, right, up, wide: wide * 2.0, high: high * 2.0 };
    let turned = dot(cross(new.up, new.right), cross(stand.up, stand.right));
    // Folded over, or crushed to a line: as good as no screen.
    let fine = turned > 0.2 && (0.4..2.5).contains(&(new.wide / stand.wide)) && (0.4..2.5).contains(&(new.high / stand.high));
    fine.then_some(new)
}

fn allowed(base: usize) -> bool {
    static ALLOWED: OnceLock<bool> = OnceLock::new();
    *ALLOWED.get_or_init(|| {
        if std::env::var("LARP_CAR_SCREEN_BENT").as_deref().map(str::trim) == Ok("0") {
            return false;
        }
        let known = SITES.iter().all(|(rva, code)| {
            let mut there = [0u8; 32];
            read_into(base + rva, &mut there[..code.len()]) && crate::hands::same(base + rva, &there[..code.len()], code)
        });
        if !known {
            tracing::warn!("car screen: how a car bends is not known here: the camera goes to where the screens were built");
        }
        known
    })
}

/// The cage of a vehicle: where it is, and what it was built as.
fn cage_of(base: usize, handle: u32) -> Option<(usize, usize)> {
    if handle & KIND != VEHICLE {
        return None;
    }
    let slot = read::<1>(base + DRAW_SLOT)?[0];
    let part = component(base, DRAW, handle, usize::from(slot))?;
    let cage = pointer(pointer(pointer(part + 0x18)? + 0x170)? + 0x118)?;
    // (-1: not in use.)
    (u16::from_le_bytes(read(cage + 0x98)?) != u16::MAX).then_some(())?;
    Some((cage, pointer(cage + 0x78)?))
}

/// The car's screens where they are now.
pub(crate) fn stands(base: usize, handle: u32, built: [Option<Stand>; DISPLAYS]) -> [Option<Stand>; DISPLAYS] {
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    /// The last move told of in the log, in centimetres.
    static TOLD: Mutex<(u32, [i32; DISPLAYS])> = Mutex::new((0, [0; DISPLAYS]));
    if !allowed(base) {
        return built;
    }
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let Some((cage, kind)) = cage_of(base, handle) else { return built };
    let Some(points) = read_u32(cage + 0x13c).map(|n| (n as usize).min(POINTS)) else { return built };
    if known.as_ref().is_none_or(|k| k.cage.at != kind || k.built != built || k.cage.rest.len() != points) {
        *known = Cage::read(kind, points).map(|cage| {
            let held = built.map(|s| s.and_then(|s| cage.nine(&s)));
            let groups = held.map(|h| h.map(|h| h.0));
            tracing::info!(points, cells = cage.cells.len(), groups = cage.groups.len(), screens = ?groups, "car screen: how this car bends is known");
            Known { cage, built, held }
        });
    }
    let Some(k) = known.as_ref() else { return built };
    let Some(now) = pointer(cage + 0x140) else { return built };
    let mut raw = vec![0; points * 16];
    if !read_into(now, &mut raw) {
        return built;
    }
    let states = pointer(cage + 0x110);
    let new = std::array::from_fn(|n| {
        let stand = built[n]?;
        let Some((group, held)) = &k.held[n] else { return Some(stand) };
        // (A piece the title gives its shader no moves of.)
        if states.and_then(|s| read_u32(s + k.cage.groups[*group].piece * 0x80 + 0xc)) == Some(1) {
            return Some(stand);
        }
        let at = |n: u16| raw.get(usize::from(n) * 16..usize::from(n) * 16 + 12).map(floats);
        bent(&stand, held, &k.cage.rest, at).or(Some(stand))
    });
    // In the log, whenever one has moved by a centimetre or more since.
    let moved = std::array::from_fn(|n| new[n].zip(built[n]).map_or(0, |(a, b)| (long(less(a.centre, b.centre)) * 100.0).round() as i32));
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    if told.0 != handle || moved != told.1 {
        if moved != [0; DISPLAYS] || told.0 == handle {
            tracing::info!(centimetres = ?moved, screens = ?new, "car screen: the car is bent, and the camera goes to where its screens are now");
        }
        *told = (handle, moved);
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Boxes of 0.5 m from -1 to 1, along each way: 5 x 5 x 5 points.
    fn cage() -> Cage {
        let at = |i: usize, j: usize, k: usize| (i * 25 + j * 5 + k) as u16;
        let rest = (0..125).map(|n| [n / 25, n / 5 % 5, n % 5].map(|v| v as f32 * 0.5 - 1.0)).collect();
        let cells: Vec<_> = (0..64).map(|n| (n / 16, n / 4 % 4, n % 4)).map(|(i, j, k)| std::array::from_fn(|c| at(i + (c >> 2), j + (c >> 1 & 1), k + (c & 1)))).collect();
        Cage { at: 0, rest, cells, groups: vec![Group { cells: (0, 8), piece: 0 }, Group { cells: (0, 64), piece: 1 }] }
    }

    const STAND: Stand = Stand { centre: [0.05, 0.55, 0.7], right: [1.0, 0.0, 0.0], up: [0.0, 0.28, 0.96], wide: 0.3, high: 0.15 };

    fn near(a: V, b: V, by: f32) -> bool {
        long(less(a, b)) < by
    }

    #[test]
    fn a_whole_car_leaves_its_screen_as_built() {
        let cage = cage();
        let (group, held) = cage.nine(&STAND).unwrap();
        assert_eq!(group, 1, "the group that has it, not the first one near");
        assert_eq!(bent(&STAND, &held, &cage.rest, |n| Some(cage.rest[usize::from(n)])).unwrap(), STAND);
    }

    #[test]
    fn a_screen_goes_and_turns_with_the_cage() {
        let cage = cage();
        let (_, held) = cage.nine(&STAND).unwrap();
        // Shifted, turned about the car's right, and a little about its height.
        let (s, c) = 0.3f32.sin_cos();
        let (t, d) = 0.2f32.sin_cos();
        let turn = |p: V| {
            let p = [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c];
            [p[0] * d - p[1] * t, p[0] * t + p[1] * d, p[2]]
        };
        let to = |p: V| plus(turn(p), [0.1, -0.2, 0.05], 1.0);
        let new = bent(&STAND, &held, &cage.rest, |n| Some(to(cage.rest[usize::from(n)]))).unwrap();
        assert!(near(new.centre, to(STAND.centre), 1e-4), "{new:?}");
        assert!(near(new.right, turn(STAND.right), 1e-3) && near(new.up, turn(STAND.up.map(|v| v / long(STAND.up))), 1e-3), "{new:?}");
        assert!((new.wide - STAND.wide).abs() < 1e-3 && (new.high - STAND.high).abs() < 1e-3);
        assert!(dot(new.right, new.up).abs() < 1e-5);
    }

    #[test]
    fn only_a_dent_near_the_screen_moves_it() {
        let cage = cage();
        let (_, held) = cage.nine(&STAND).unwrap();
        let dent = |far: bool| {
            bent(&STAND, &held, &cage.rest, |n| {
                let p = cage.rest[usize::from(n)];
                Some(if (p[1] > 0.4) != far && p[1] <= 1.0 { plus(p, [0.0, -0.12, 0.04], 1.0) } else { p })
            })
            .unwrap()
        };
        assert!(near(dent(false).centre, plus(STAND.centre, [0.0, -0.12, 0.04], 1.0), 0.02));
        let half = dent(true);
        assert!(near(half.centre, STAND.centre, 0.02), "{half:?}");
    }

    #[test]
    fn nonsense_is_no_screen() {
        let cage = cage();
        let (_, held) = cage.nine(&STAND).unwrap();
        for to in [|p: V| p.map(|v| v * 0.01), |p: V| [-p[0], p[1], p[2]], |p: V| plus(p, [9.0, 0.0, 0.0], 1.0), |p: V| [p[0], f32::NAN, p[2]]] {
            assert!(bent(&STAND, &held, &cage.rest, |n| Some(to(cage.rest[usize::from(n)]))).is_none());
        }
        assert!(cage.nine(&Stand { centre: [3.0, 0.0, 0.0], ..STAND }).is_none());
        assert!(cage_of(0, 0x4_0001).is_none() && cage_of(0, 1).is_none());
    }

    #[test]
    fn a_place_in_a_crooked_box_is_found() {
        let corners: [V; 8] = std::array::from_fn(|n| {
            let p = [n >> 2 & 1, n >> 1 & 1, n & 1].map(|v| v as f32);
            [p[0] + 0.2 * p[2], p[1] * (1.0 + 0.3 * p[0]), p[2] - 0.1 * p[0] * p[1]]
        });
        for t in [[0.2, 0.7, 0.4], [0.0, 0.0, 1.0], [0.9, 0.1, 0.5]] {
            let p = mixed(&corners, &shares(t));
            assert!(near(mixed(&corners, &within(&corners, p)), p, 1e-4), "{t:?}");
        }
    }
}
