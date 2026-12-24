//! A larger picture on a car's screen than its model has room for: the
//! picture's surface ends short of the screen's glass, and what is left of
//! it is a black surface of its own around it, the frame. On their way to
//! the card (`crate::pieces`) the vertices of both that lie on the edge they
//! share are moved outwards, and the picture's show more of the screen's
//! texture. The title's memory stays as it is, and no file is written.
//!
//! Each vertex moved is known by its bytes, and so are the units they are
//! in. A model's memory is loaded in blocks, each at a place of its own: two
//! surfaces in one are found one from the other, two that are apart by
//! themselves, and go up once more when both were seen ([`settle`]).
//! Both surfaces must be as they are known, or neither is changed; until
//! both were, the screen's parts and place are the model's own
//! ([`super::Screen::displays`]). `LARP_CAR_SCREEN_LARGE=0` only looks for them.

use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicU32, Ordering};

use super::cover::Piece;
use super::{Display, SCREENS, Stand, lock};

/// A screen made larger.
pub(super) struct Larger {
    /// As [`super::Screen::displays`], once it is.
    pub(super) displays: &'static [Display],
    /// Bytes 0x60 to 0x80 of both surfaces' vertex buffers: the origin and
    /// the steps their positions are in.
    units: [u32; 8],
    /// The positions on the edge, as stored: before and after.
    edge: &'static [(u64, u64)],
    /// The picture and the frame.
    surfaces: [Surface; 2],
    /// The two are in different blocks of the model's memory.
    apart: bool,
}

/// A vertex buffer: positions from 0x80 on, eight bytes each.
struct Surface {
    bytes: usize,
    /// Its place in the model's file: if the two are not apart, as far from the
    /// other's as in memory.
    at: usize,
    /// The vertices on the edge, and which of [`Larger::edge`] each is.
    vertices: &'static [(usize, usize)],
    /// Where the texture coordinates are, four bytes each, and those of the
    /// same vertices, before and after.
    shows: usize,
    showing: &'static [(u32, u32)],
}

pub(super) const DUBSTA: Larger = Larger {
    displays: &[Display {
        number: 0,
        part: [4, 600, 620, 904],
        // 25.0 by 12.34 cm, of 25.7 by 12.9 of glass.
        stand: Stand { centre: [0.0, 0.49325, 0.84678], right: [1.0, 0.0, 0.0], up: [0.0, 0.24490, 0.96955], wide: 0.25, high: 0.12338 },
        pixel: 1,
        titles: false,
        gauges: None,
    }, super::DUBSTA_GAUGES],
    units: [0xbf6e_8aee, 0xc013_dbbb, 0xbe94_50ce, 2, 0x33ee_8af0, 0x348e_8227, 0x37d7_6681, 0x4080_0000],
    edge: &[
        (0xb4a9_a1e6_6fd3_16ba, 0xb5fc_a207_6ed4_3d22),
        (0xb4a9_a1e6_8000_00ba, 0xb5fc_a207_7fff_ff22),
        (0xb4a9_a1e6_902c_e8ba, 0xb5fc_a207_912b_c122),
        (0xa51c_a06a_6fd3_10ce, 0xa3c9_a04a_6ed4_3d7a),
        (0xa51c_a06a_8000_00ce, 0xa3c9_a04a_7fff_ff7a),
        (0xa51c_a06a_902c_f0ce, 0xa3c9_a04a_912b_c17a),
    ],
    surfaces: [
        Surface {
            bytes: 5780,
            at: 0x8f_1980,
            vertices: &[(0, 1), (1, 4), (2, 5), (3, 2), (4, 0), (5, 3)],
            shows: 3268,
            showing: &[
                (0x12b4_09b6, uv(312, 600)),
                (0x1b57_09b7, uv(312, 904)),
                (0x1b56_135c, uv(620, 904)),
                (0x12b3_135b, uv(620, 600)),
                (0x12b5_0011, uv(4, 600)),
                (0x1b58_0012, uv(4, 904)),
            ],
        },
        Surface {
            bytes: 29_408,
            at: 0x89_df20,
            vertices: &[(19, 3), (25, 0), (29, 1), (30, 2), (35, 5), (37, 4)],
            shows: 0,
            showing: &[],
        },
    ],
    apart: true,
};

/// The upper screen. Its frame is a flat ring a centimetre wide in the panel
/// around it, and part of the panel's one buffer: the edge stays 1.5 mm and more
/// inside the ring's outer one, so none of its triangles turns over.
pub(super) const ANIMUS: Larger = Larger {
    displays: &[Display {
        number: 0,
        // (Rows no car's model shows, between the gauges' and those of the
        // cars that share the texture.)
        part: [600, 348, 1016, 556],
        stand: Stand {
            centre: [0.0052, 0.6251, 0.4835],
            right: [0.996_293, -0.085_799, -0.0063],
            up: [0.045_477, 0.463_082, 0.885_148],
            wide: 0.246,
            high: 0.123,
        },
        pixel: 1,
        titles: false,
        gauges: None,
    }, super::ANIMUS_LOWER, super::ANIMUS_GAUGES],
    units: [0xbf6f_7851, 0xc01b_212c, 0xbe5c_df68, 2, 0x33ef_7853, 0x3499_5d8a, 0x37a1_af9a, 0x4080_0000],
    edge: &[
        (0x979c_a4b5_7152_a17c, 0x98e4_a4f2_7053_6c6f),
        (0x9778_a43d_7ff0_b28a, 0x98bc_a462_8118_2020),
        (0x974e_a3b3_90dc_4400, 0x9894_a3d1_91dc_d4d2),
        (0x8419_a212_70a6_2f2c, 0x82d4_a1e7_6f8f_7990),
        (0x83ef_a186_8010_8c7c, 0x82ab_a157_8054_2e41),
        (0x83d0_a0f7_9002_7494, 0x8283_a0c6_9118_e2f3),
    ],
    surfaces: [
        Surface {
            bytes: 3152,
            at: 0x88_1c90,
            vertices: &[(28, 1), (29, 4), (30, 5), (31, 0), (32, 3), (33, 2)],
            shows: 1808,
            showing: &[
                (0x0c4e_19bf, uv(808, 348)),
                (0x11ec_19bf, uv(808, 556)),
                (0x11ec_2003, uv(1016, 556)),
                (0x0c4e_1405, uv(600, 348)),
                (0x11ec_1405, uv(600, 556)),
                (0x0c4e_2003, uv(1016, 348)),
            ],
        },
        Surface {
            bytes: 397_904,
            at: 0x50_f060,
            vertices: &[(2376, 5), (2379, 2), (2380, 4), (2383, 1), (2384, 3), (2387, 0), (2389, 0)],
            shows: 0,
            showing: &[],
        },
    ],
    apart: true,
};

/// A place on a texture 1024 texels wide, in the 8192ths it is stored in.
const fn uv(x: u32, y: u32) -> u32 {
    y * 8 << 16 | x * 8
}

impl Surface {
    /// Where its vertices and what they show are, with what is there before
    /// and after.
    fn words<'a>(&'a self, l: &'a Larger) -> impl Iterator<Item = (usize, usize, u64, u64)> + 'a {
        let edge = self.vertices.iter().map(|&(v, e)| (0x80 + v * 8, 8, l.edge[e].0, l.edge[e].1));
        let shows = self.vertices.iter().zip(self.showing).map(|(v, s)| (self.shows + v.0 * 4, 4, s.0.into(), s.1.into()));
        edge.chain(shows)
    }

    /// Whether `bytes` are in the units known; and how many of the words are
    /// not as they are known.
    fn other(&self, l: &Larger, bytes: &[u8]) -> Option<usize> {
        let units = l.units.iter().flat_map(|u| u.to_le_bytes());
        if bytes.len() != self.bytes || !bytes[0x60..0x80].iter().copied().eq(units) {
            return None;
        }
        Some(self.words(l).filter(|&(at, n, before, _)| bytes[at..at + n] != before.to_le_bytes()[..n]).count())
    }

    /// What is not as it is known, for the log: how many of its words, and the
    /// first of them.
    fn differs(&self, l: &Larger, bytes: &[u8]) -> Option<String> {
        let count = self.other(l, bytes).filter(|&n| n != 0)?;
        let (at, n, before, _) = self.words(l).find(|&(at, n, before, _)| bytes[at..at + n] != before.to_le_bytes()[..n])?;
        let there = bytes[at..at + n].iter().rev().fold(0u64, |v, &b| v << 8 | u64::from(b));
        Some(format!("{count} of {} differ, the first at {at:#x}: {there:#x}, not {before:#x}", self.words(l).count()))
    }

    fn change(&self, l: &Larger, bytes: &mut [u8]) {
        for (at, n, _, after) in self.words(l) {
            bytes[at..at + n].copy_from_slice(&after.to_le_bytes()[..n]);
        }
    }
}

/// The screens (bits by their place in [`SCREENS`]) that are larger now.
static ARE: AtomicU32 = AtomicU32::new(0);

pub(super) fn are() -> u32 {
    ARE.load(Ordering::Acquire)
}

pub(super) fn is(screen: usize) -> bool {
    are() & 1 << screen != 0
}

pub(super) fn set(screen: usize) {
    ARE.fetch_or(1 << screen, Ordering::SeqCst);
}

pub(super) fn unset(screen: usize) {
    ARE.fetch_and(!(1 << screen), Ordering::SeqCst);
}

/// The screen's part of the texture at its other size, if it is not all in the
/// one it has now.
pub(super) fn left(screen: usize) -> Option<[u32; 4]> {
    let s = &SCREENS[screen];
    let l = s.larger.as_ref()?;
    let (now, other) = if is(screen) { (l.displays, s.displays) } else { (s.displays, l.displays) };
    let (now, other) = (now[0].part, other[0].part);
    let within = now[0] <= other[0] && now[1] <= other[1] && other[2] <= now[2] && other[3] <= now[3];
    (!within).then_some(other)
}

/// The surfaces apart that went up: the screen, which of the two, the buffer,
/// and whether it was as known.
type Seen = (usize, usize, Piece, bool);
static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
/// How many are remembered.
const MOST: usize = 64;

/// Remembers it, in place of what was known of that buffer.
fn see(seen: &mut Vec<Seen>, new: Seen) {
    seen.retain(|s| (s.0, s.1, s.2.0) != (new.0, new.1, new.2.0));
    if seen.len() == MOST {
        seen.remove(0);
    }
    seen.push(new);
}

/// Whether both surfaces of the screen went up, and all as known.
fn both(seen: &[Seen], screen: usize) -> bool {
    let of = |n| seen.iter().filter(move |s| (s.0, s.1) == (screen, n));
    [0, 1].into_iter().all(|n| of(n).count() != 0 && of(n).all(|s| s.3))
}

/// Has the screens whose surfaces are apart larger, or not any more, now that
/// both were seen: they go up again. On the thread that reads the game.
pub(super) fn settle() {
    for (i, _) in SCREENS.iter().enumerate().filter(|(_, s)| s.larger.as_ref().is_some_and(|l| l.apart)) {
        let again: Vec<Piece> = {
            let seen = lock(&SEEN);
            let now = on() && both(&seen, i);
            if now == is(i) {
                continue;
            }
            if now { set(i) } else { unset(i) }
            tracing::info!(car = SCREENS[i].name, larger = now, "dash screen: both the picture and its frame were seen, the screen's size");
            seen.iter().filter(|s| s.0 == i).map(|s| s.2).collect()
        };
        let gone: Vec<Piece> = again.into_iter().filter(|&(address, id, system, len)| !crate::pieces::again(address, id, system, len)).collect();
        lock(&SEEN).retain(|s| !gone.contains(&s.2));
    }
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| super::enabled() && std::env::var("LARP_CAR_SCREEN_LARGE").as_deref().map(str::trim) != Ok("0"))
}

/// A buffer of a model's goes up to the card: `bytes`, read from the title's
/// memory at `piece`'s third.
pub(crate) fn going_up(piece: Piece, bytes: &mut [u8]) {
    let system = piece.2;
    for (i, s) in SCREENS.iter().enumerate() {
        let Some(l) = &s.larger else { continue };
        if l.surfaces.iter().all(|f| f.bytes != bytes.len()) || !super::enabled() {
            continue;
        }
        let read = |at: usize, into: &mut [u8]| crate::host::read_title(at as *const u8, into);
        let found = l.surfaces.iter().find_map(|f| f.differs(l, bytes));
        let Some((picture, all)) = (if l.apart { by_itself(l, bytes) } else { change(l, system, bytes, on(), read) }) else { continue };
        if l.apart {
            // (Before it is asked whether to change it: no change is missed.)
            see(&mut lock(&SEEN), (i, usize::from(!picture), piece, all));
            if all && is(i) {
                l.surfaces[usize::from(!picture)].change(l, bytes);
            }
        } else if all && on() && picture {
            set(i);
        }
        static SAID: AtomicU32 = AtomicU32::new(0);
        let bit = 1 << (u32::from(picture) + 2 * u32::from(all) + 4 * i as u32);
        if SAID.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
            let what = if picture { "the picture" } else { "its frame" };
            if all {
                tracing::info!(car = s.name, what, at = format!("{system:#x}"), larger = on(), "dash screen: the screen's points are as known");
            } else {
                let found = found.unwrap_or_else(|| "itself as known, the other is not where it was in the file".into());
                tracing::warn!(car = s.name, what, at = format!("{system:#x}"), bytes = bytes.len(), found, "dash screen: the screen's points are not as known, it keeps its size");
            }
        }
    }
}

/// Whether `bytes` are the picture's surface, and all is as known; none if they
/// are neither.
fn by_itself(l: &Larger, bytes: &[u8]) -> Option<(bool, bool)> {
    l.surfaces.iter().enumerate().find_map(|(n, f)| Some((n == 0, f.other(l, bytes)? == 0)))
}

/// Changes `bytes` if they are one of `l`'s surfaces, the other is where it
/// should be and both are as known. Whether they are the picture's, and
/// whether all was as known; none if they are neither.
fn change(l: &Larger, system: usize, bytes: &mut [u8], on: bool, read: impl Fn(usize, &mut [u8]) -> bool) -> Option<(bool, bool)> {
    let (n, other) = l.surfaces.iter().enumerate().find_map(|(n, f)| Some((n, f.other(l, bytes)?)))?;
    let (this, second) = (&l.surfaces[n], &l.surfaces[1 - n]);
    let mut there = vec![0; second.bytes];
    let all = other == 0
        && (system + second.at).checked_sub(this.at).is_some_and(|at| read(at, &mut there))
        && second.other(l, &there) == Some(0);
    if all && on {
        this.change(l, bytes);
    }
    Some((n == 0, all))
}

