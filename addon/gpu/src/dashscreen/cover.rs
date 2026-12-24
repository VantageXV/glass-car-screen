//! What else of a listed car's model is changed on its way to the card
//! (`crate::pieces`), beside [`super::larger`]: the title's memory stays as it
//! is, and no file is written.
//!
//! - Parts of the model that show a piece of a screen's area of the texture
//!   without being that screen ([`Strays`]) are pointed at a dark texel.
//! - Gauges are two surfaces: the dials, which are on the screens' texture, and
//!   just before them one of the same shape with a texture of the title's own
//!   making. While a picture is on the gauges that one ([`Front`]) is drawn
//!   together in one point, so not at all; its buffer goes up again when that
//!   begins and when it ends. That it holds the needles, and nothing the
//!   picture needs, was not seen in the running game yet.
//! - Dials whose places on the texture are not beside each other as in the car
//!   get others while a picture is on them ([`Dials`]), so that one picture
//!   goes over all.
//!
//! Each is known by its bytes, and left alone if one differs: a car whose gauges
//! do keeps the title's once the player's choice is known ([`fails`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{SCREENS, Scene, displays_now, lock};

pub(super) struct Cover {
    strays: Option<Strays>,
    front: Option<Front>,
    dials: Option<Dials>,
    caps: Option<Caps>,
}

/// Vertices whose texture coordinates are changed.
struct Strays {
    /// The buffer's, and bytes 0x60 to 0x80 of it.
    bytes: usize,
    units: [u32; 8],
    /// Where its texture coordinates are, four bytes each.
    shows: usize,
    first: usize,
    showing: &'static [u32],
    /// What they show instead: the one place, a dark texel, or each what is this
    /// far above its own.
    instead: Instead,
}

enum Instead {
    Dark(u32),
    Above(u32),
}

/// The surface before the gauges.
struct Front {
    bytes: usize,
    units: [u32; 8],
    vertices: usize,
    /// FNV-1a (64 bits) of their positions.
    hash: u64,
}

/// Dials shown by other places of the texture while a picture is on them.
struct Dials {
    bytes: usize,
    units: [u32; 8],
    first: usize,
    /// Where its texture coordinates are, four bytes each.
    shows: usize,
    /// FNV-1a (64 bits) of the positions from `first` on, and of the
    /// coordinates.
    hash: [u64; 2],
    /// The coordinates for a picture, from `first` on.
    showing: &'static [u32],
}

/// The caps the dials' needles turn under, a piece of a buffer: each is drawn together
/// in one point while a picture is on the dials. The picture is there without this too.
struct Caps {
    /// The piece's bytes, eight for each vertex, and FNV-1a (64 bits) of them.
    bytes: usize,
    hash: u64,
    /// Each one's first vertex there, and how many it has.
    caps: &'static [(usize, usize)],
}

pub(super) const DUBSTA: Cover = Cover {
    strays: None,
    front: Some(Front {
        bytes: 5456,
        units: [0x3f4a_95df, 0xbf13_cca7, 0x3f06_32d0, 1, 0x31c3_f9a2, 0x3292_b301, 0x353e_1e5e, 0x4080_0000],
        vertices: 148,
        hash: 0xc2bf_6f65_6f77_aec6,
    }),
    // The buffer of the screen in the middle too: its six vertices are first.
    dials: Some(Dials {
        bytes: 5780,
        units: [0xbf6e_8aee, 0xc013_dbbb, 0xbe94_50ce, 2, 0x33ee_8af0, 0x348e_8227, 0x37d7_6681, 0x4080_0000],
        first: 6,
        shows: 3268,
        hash: [0x82b6_7496_82df_eea0, 0x33e1_c8c3_5688_1e5c],
        // By where each is in the car; the rims below, one line of the
        // texture, on a dark place (136, 928).
        showing: &include!("dubsta_gauges.in"),
    }),
    caps: None,
};

pub(super) const ANIMUS: Cover = Cover {
    // The sides of the small screen between the front seats.
    strays: Some(Strays {
        bytes: 3152,
        units: [0xbf6f_7851, 0xc01b_212c, 0xbe5c_df68, 2, 0x33ef_7853, 0x3499_5d8a, 0x37a1_af9a, 0x4080_0000],
        shows: 1808,
        first: 6,
        showing: &[
            0x1465_1ea7, 0x1a03_1ea6, 0x1a03_1ebe, 0x1465_1ec0, 0x19d3_1ec2, 0x1487_1ec3, 0x1944_1ec4, 0x14ee_1ec4,
            0x1a03_1555, 0x1a03_1573, 0x1462_1572, 0x1462_1553, 0x1484_154f, 0x19d3_154f, 0x14eb_154d, 0x1944_154d,
        ],
        instead: Instead::Dark(592 * 8 << 16 | 320 * 8),
    }),
    front: Some(Front {
        bytes: 1928,
        units: [0x3f0c_10e5, 0xbf08_63e1, 0x3f3a_71ac, 1, 0x31ad_f6a1, 0x3287_1881, 0x34d1_9e52, 0x4080_0000],
        vertices: 50,
        hash: 0xeced_215b_26cb_9769,
    }),
    dials: None,
    caps: None,
};

pub(super) const SCHAFTER: Cover = Cover {
    // The small screen for the back seats: its rows begin in the large one's. It
    // shows those just above them, of the title's.
    strays: Some(Strays {
        bytes: 7328,
        units: [0xbf65_19d1, 0xc010_d4ae, 0xbea8_c3a8, 2, 0x33e5_19d3, 0x348f_6bff, 0x379e_1ef0, 0x4080_0000],
        shows: 4128,
        first: 0,
        showing: &[
            0x109b_1e32, 0x109a_1a04, 0x10a1_1a04, 0x10a1_1e79, 0x109a_15d6, 0x10a1_158f, 0x1123_1ec9, 0x10db_1eb2,
            0x1122_153f, 0x10da_1556, 0x137c_1a03, 0x137c_1e76, 0x1343_1eb1, 0x1306_1ec4, 0x1383_1e28, 0x1382_1a02,
            0x1382_15dd, 0x137c_1590, 0x1305_1543, 0x1343_1556, 0x137c_1e76, 0x137c_1a03, 0x10a1_1a04, 0x1306_1ec4,
            0x1343_1eb1, 0x1123_1ec9, 0x10a1_1e79, 0x10db_1eb2, 0x109b_1e32, 0x109a_1a04, 0x109a_15d6, 0x10a1_158f,
            0x10da_1556, 0x1122_153f, 0x1383_1e28, 0x1382_1a02, 0x1382_15dd, 0x137c_1590, 0x1305_1543, 0x1343_1556,
        ],
        instead: Instead::Above(32 * 8),
    }),
    front: Some(Front {
        bytes: 2612,
        units: [0x3ebd_d8d8, 0xbf0b_e958, 0x3f23_142c, 1, 0x31fe_26b2, 0x329d_b2fd, 0x340f_10cf, 0x4080_0000],
        vertices: 69,
        hash: 0x7abd_7f1a_aeba_43a4,
    }),
    dials: None,
    caps: None,
};

pub(super) const PARAGON: Cover = Cover {
    strays: None,
    front: Some(Front {
        bytes: 4448,
        units: [0x3ef8_e432, 0xbf0b_21a4, 0x3f0d_0be5, 1, 0x31c4_871a, 0x328f_d147, 0x3536_5996, 0x4080_0000],
        vertices: 120,
        hash: 0x142d_9260_2190_ae03,
    }),
    dials: Some(Dials {
        bytes: 6320,
        units: [0xbf67_9f80, 0xc01d_ecac, 0xbe94_f2df, 2, 0x33da_2ade, 0x3494_7e5e, 0x379d_e590, 0x4080_0000],
        // (The first are the clock in the middle of the car.)
        first: 29,
        shows: 3568,
        hash: [0xe325_8a50_e741_35e9, 0x08bd_1208_c1ca_c06a],
        // By where each is in the car.
        showing: &include!("paragon_gauges.in"),
    }),
    caps: Some(Caps { bytes: 9488, hash: 0x3732_04d5_a321_05be, caps: &[(0, 50), (364, 50), (764, 50), (1136, 50)] }),
};

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

fn in_units(bytes: &[u8], long: usize, units: &[u32; 8]) -> bool {
    bytes.len() == long && bytes[0x60..0x80].iter().copied().eq(units.iter().flat_map(|u| u.to_le_bytes()))
}

impl Strays {
    /// Changes `bytes` if they are its buffer; whether all was as known, none if
    /// they are not.
    fn change(&self, bytes: &mut [u8]) -> Option<bool> {
        if !in_units(bytes, self.bytes, &self.units) {
            return None;
        }
        let from = self.shows + self.first * 4;
        let there = &mut bytes[from..from + self.showing.len() * 4];
        let known = there.iter().copied().eq(self.showing.iter().flat_map(|s| s.to_le_bytes()));
        if known {
            for (t, was) in there.chunks_exact_mut(4).zip(self.showing) {
                let new = match self.instead {
                    Instead::Dark(at) => at,
                    Instead::Above(by) => was - (by << 16),
                };
                t.copy_from_slice(&new.to_le_bytes());
            }
        }
        Some(known)
    }
}

impl Front {
    fn known(&self, bytes: &[u8]) -> Option<bool> {
        in_units(bytes, self.bytes, &self.units).then(|| fnv(&bytes[0x80..0x80 + self.vertices * 8]) == self.hash)
    }

    /// All its vertices in the place of the first.
    fn hide(&self, bytes: &mut [u8]) {
        let first: [u8; 8] = std::array::from_fn(|i| bytes[0x80 + i]);
        bytes[0x80..0x80 + self.vertices * 8].chunks_exact_mut(8).for_each(|v| v.copy_from_slice(&first));
    }
}

impl Caps {
    fn known(&self, bytes: &[u8]) -> bool {
        bytes.len() == self.bytes && fnv(bytes) == self.hash
    }

    fn hide(&self, bytes: &mut [u8]) {
        for &(first, count) in self.caps {
            let cap = &mut bytes[first * 8..][..count * 8];
            let one: [u8; 8] = std::array::from_fn(|i| cap[i]);
            cap.chunks_exact_mut(8).for_each(|v| v.copy_from_slice(&one));
        }
    }
}

impl Dials {
    fn coordinates(&self) -> std::ops::Range<usize> {
        let from = self.shows + self.first * 4;
        from..from + self.showing.len() * 4
    }

    fn known(&self, bytes: &[u8]) -> Option<bool> {
        in_units(bytes, self.bytes, &self.units).then(|| {
            let from = 0x80 + self.first * 8;
            [from..from + self.showing.len() * 8, self.coordinates()].map(|r| fnv(&bytes[r])) == self.hash
        })
    }

    fn change(&self, bytes: &mut [u8]) {
        bytes[self.coordinates()].chunks_exact_mut(4).zip(self.showing).for_each(|(b, s)| b.copy_from_slice(&s.to_le_bytes()));
    }
}

/// The screens' textures (bits by their place in [`SCREENS`]) with a picture on
/// the gauges.
static COVERED: AtomicU32 = AtomicU32::new(0);
/// Those whose front (the even bits) or dials (the odd) were not as known the
/// last time they went up.
static UNKNOWN: AtomicU32 = AtomicU32::new(0);

/// Whether the gauges of that screen's cars cannot be covered.
pub(super) fn fails(screen: usize) -> bool {
    UNKNOWN.load(Ordering::Relaxed) & 3 << (2 * screen) != 0
}

/// Whether these are a car's needles' caps, as the game has them.
pub(crate) fn is_caps(bytes: &[u8]) -> bool {
    SCREENS.iter().any(|s| s.cover.as_ref().is_some_and(|c| c.caps.as_ref().is_some_and(|c| c.known(bytes))))
}

fn learned(screen: usize, dials: bool, known: bool) {
    let bit = 1 << (2 * screen + usize::from(dials));
    if known { UNKNOWN.fetch_and(!bit, Ordering::Relaxed) } else { UNKNOWN.fetch_or(bit, Ordering::Relaxed) };
}

/// A buffer on the card: its address and which making of it, where it is in the
/// title's memory, and its bytes.
pub(super) type Piece = (u64, u64, usize, usize);

/// The gauges' surfaces that went up, by screen.
static FRONTS: Mutex<Vec<(usize, Piece)>> = Mutex::new(Vec::new());
/// How many are remembered: cars come and go, their pieces are found gone.
const MOST: usize = 64;

/// The buffer `piece` goes up: `bytes`.
pub(crate) fn going_up(piece: Piece, bytes: &mut [u8]) {
    if !super::enabled() {
        return;
    }
    for (i, s) in SCREENS.iter().enumerate() {
        let Some(c) = &s.cover else { continue };
        if let Some(known) = c.strays.as_ref().and_then(|s| s.change(bytes)) {
            say(i, 0, known);
        }
        let front = c.front.as_ref().and_then(|f| f.known(bytes));
        let dials = c.dials.as_ref().and_then(|d| d.known(bytes));
        let caps = c.caps.as_ref().is_some_and(|c| c.known(bytes));
        if caps {
            say(i, 3, true);
        } else {
            let Some(known) = front.or(dials) else { continue };
            say(i, if front.is_some() { 1 } else { 2 }, known);
            learned(i, front.is_none(), known);
            if !known {
                continue;
            }
        }
        {
            // (Before it is asked whether to hide it: no change is missed.)
            let mut fronts = lock(&FRONTS);
            if !fronts.iter().any(|f| f.1 == piece) {
                if fronts.len() == MOST {
                    fronts.remove(0);
                }
                fronts.push((i, piece));
            }
        }
        if COVERED.load(Ordering::SeqCst) & 1 << i != 0 {
            match (&c.front, &c.dials, &c.caps) {
                (_, _, Some(c)) if caps => c.hide(bytes),
                (Some(f), ..) if front.is_some() => f.hide(bytes),
                (_, Some(d), _) => d.change(bytes),
                _ => {}
            }
        }
    }
}

fn say(screen: usize, what: u32, known: bool) {
    static SAID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let bit = 1u64 << (8 * screen as u32 + 2 * what + u32::from(known));
    if SAID.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        let car = SCREENS[screen].name;
        let what = ["the other screens' edges", "the front of the gauges", "the dials", "the needles' caps"][what as usize];
        if known {
            tracing::info!(car, what, "dash screen: as known");
        } else {
            tracing::warn!(car, what, "dash screen: not as known, it is left as it is");
        }
    }
}

/// What of the gauges is covered from now on.
pub(super) fn show(scene: &Scene) {
    let now = covered(scene, super::glow::serves());
    let was = COVERED.swap(now, Ordering::SeqCst);
    if was == now {
        return;
    }
    tracing::info!(covered = now != 0, "dash screen: the gauges are the program's or the title's");
    let again: Vec<Piece> = lock(&FRONTS).iter().filter(|f| (was ^ now) & 1 << f.0 != 0).map(|f| f.1).collect();
    let gone: Vec<Piece> = again.into_iter().filter(|&(address, id, system, len)| !crate::pieces::again(address, id, system, len)).collect();
    lock(&FRONTS).retain(|f| !gone.contains(&f.1));
}

/// `serves`: the pictures are seen ([`super::glow`]). Gauges on a texture of their own are
/// the title's until that is found: there would be no picture on them.
fn covered(scene: &Scene, serves: bool) -> u32 {
    let on = |i: usize| serves && (SCREENS[i].displays.iter().any(|d| !d.titles) || super::found(i)) && displays_now(i).iter().any(|d| d.titles && scene.look(i, d.number).is_some());
    (0..SCREENS.len()).filter(|&i| on(i)).fold(0, |all, i| all | 1 << i)
}

