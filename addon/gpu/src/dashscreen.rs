//! A live picture on cars' centre screens (`LARP_DASH_SCREEN`, off unless
//! asked for), black until the car's engine runs: `1` for the pictures of the
//! car screen program ([`App`], `larp_hle::carscreen`), black until it sends
//! one; `clock` for a test picture of our own, the game's time, its weekday
//! and a bar that slides.
//!
//! A car's centre screen shows a part of a BC1 texture, often an atlas that
//! also holds its gauge faces. [`SCREENS`] lists the textures known, each with
//! the parts of it that are screens: another car is another entry. Where a
//! level of such a texture is detiled into upload memory
//! (`crate::texture::detile_into`), the whole 4x4 blocks inside its screens'
//! parts are overwritten with the picture of the moment ([`put`]), and the
//! host texture it goes to is remembered ([`learn`]). From then on a change
//! of the picture ([`show`], on the thread that reads the game) is copied
//! over the same blocks of those textures ahead of the next submission
//! ([`patches`], `Host::mips_send`): the lists on the graphics queue before
//! it, and the compute lists in the air, are done with them by then. Nothing
//! else of the texture, no title memory and no file is written.
//!
//! A texture is known by what it shows, not by a name: the mean brightness
//! of a 32x32 grid over it ([`Screen::grid`]), which every level down to
//! 64x64 has nearly alike. A texture of another content fails within a few
//! cells. Levels under 64x64 are left as they are: a screen is a few dozen
//! texels wide there.
//!
//! A car may have several screens on its texture ([`Display`]), each with a
//! picture of its own. Only the texture of the player's car shows pictures;
//! cars that share it all show the same ones. Two listed cars may share a
//! texture and have their screens on other parts of it: it then has those of
//! the one the player was in last ([`shown`]).

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use larp_formats::texture::{Dimension, Layout};
use windows::Win32::Graphics::Direct3D12::{D3D12_PLACED_SUBRESOURCE_FOOTPRINT, D3D12_SUBRESOURCE_FOOTPRINT};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_BC1_TYPELESS, DXGI_FORMAT_BC1_UNORM, DXGI_FORMAT_BC1_UNORM_SRGB};

use crate::mips::Op;
use crate::texevents::Hosted;

pub(crate) mod outside;
pub mod cost;
pub(crate) mod cover;
pub(crate) mod glow;
pub(crate) mod larger;
pub(crate) use glow::keep;

/// A texture that car screens show parts of.
pub(crate) struct Screen {
    /// The car it was found on, as the player reads it.
    name: &'static str,
    /// The cars whose screen it is: their models' ids (64 bits, as the
    /// title's `GET_ENTITY_MODEL` gives them).
    models: &'static [u64],
    /// The first of [`SCREENS`] on the same texture: itself, or the car it shares it
    /// with. A place in [`SCREENS`] stands for a texture where it is that of such
    /// a first one (levels, [`glow`]'s, [`Target`]), for a car everywhere else.
    texture: usize,
    /// Its side in texels (square, a power of two).
    side: u32,
    /// The mean of the three channels in each cell of a 32x32 grid over it,
    /// 0-255 as stored (sRGB).
    grid: [[u8; CELLS]; CELLS],
    /// The same as its level of 128 texels has it, where that is much brighter: the title makes the
    /// smaller levels from light, and thin lines on black gain by it ([`outside::known`]).
    small_grid: Option<&'static [[u8; CELLS]; CELLS]>,
    /// Its screens, by their numbers.
    displays: &'static [Display],
    /// How many times as wide as it [`glow`]'s is, at the least ([`times_now`]).
    times: u32,
    /// How it is made larger, if it can be.
    larger: Option<larger::Larger>,
    /// What else of its cars' models is changed on its way to the card.
    cover: Option<cover::Cover>,
    /// Two smaller round dials beside those of [`Display::gauges`], if there are: each
    /// one's middle and radius, the left one first, as there.
    small: Option<[u32; 6]>,
}

/// The most screens a car has: 0 is its upper or only one, 1 the one below
/// it, 2 its gauges.
pub const DISPLAYS: usize = 3;

/// One screen of a car.
pub(crate) struct Display {
    /// Its place in its car: under [`DISPLAYS`], another for each.
    number: usize,
    /// x from, y from, x to, y to, in texels of level 0, on whole blocks.
    part: [u32; 4],
    stand: Stand,
    /// How many texels of [`glow`]'s texture a pixel of its picture is wide, as
    /// long as no other size is asked for ([`sizes`]).
    pixel: u32,
    /// The title shows something of its own there, which stays while the
    /// screen has no picture. (Only on [`glow`]'s texture.)
    titles: bool,
    /// If what is seen of it is two round dials and a panel between them: each
    /// dial's middle and radius, the left one first, then the panel's left,
    /// top, right and bottom; in texels of level 0 from the part's corner.
    gauges: Option<[u32; 10]>,
}

/// The car each texture has the screens of, by the texture; one more than its
/// place, 0 for none yet.
static SHOWN: [AtomicUsize; SCREENS.len()] = [const { AtomicUsize::new(0) }; SCREENS.len()];

/// The car whose screens are on that texture.
fn shown(texture: usize) -> usize {
    SHOWN[texture].load(Ordering::Acquire).checked_sub(1).unwrap_or(texture)
}

/// Every texture.
fn textures() -> impl Iterator<Item = usize> {
    (0..SCREENS.len()).filter(|&i| SCREENS[i].texture == i)
}

/// The player is in the `i`th car: its texture has its screens now.
fn enter(i: usize) {
    if SHOWN[SCREENS[i].texture].swap(i + 1, Ordering::AcqRel) != i + 1 && SCREENS.iter().filter(|s| s.texture == SCREENS[i].texture).count() > 1 {
        tracing::info!(car = SCREENS[i].name, "dash screen: the texture it shares has this car's screens now");
    }
}

/// The places in [`SCREENS`] of cars of `model`: one for each texture that its
/// screens are on, the one with the main screen first.
fn textures_of(model: u64) -> impl Iterator<Item = usize> {
    (0..SCREENS.len()).filter(move |&i| SCREENS[i].models.contains(&model))
}

/// Whether two places in [`SCREENS`] are of the same car.
fn same_car(a: usize, b: usize) -> bool {
    SCREENS[a].models == SCREENS[b].models
}

/// The place in [`SCREENS`] of screen `display` of cars of `model`, and the screen
/// as it is now.
fn find(model: u64, display: usize) -> Option<(usize, &'static Display)> {
    textures_of(model).find_map(|i| Some((i, displays_now(i).iter().find(|d| d.number == display)?)))
}

/// The places in [`SCREENS`] (bits) whose texture has only gauges, while they are
/// ours in the player's car. At any other time such a texture of [`glow`]'s is as
/// small as the title's: many cars share it.
static BUSY: AtomicU32 = AtomicU32::new(0);

/// The screens of the `i`th car as they are now.
fn displays_now(i: usize) -> &'static [Display] {
    SCREENS[i].larger.as_ref().filter(|_| larger::is(i)).map_or(SCREENS[i].displays, |l| l.displays)
}

/// Those a picture is always on.
fn plain_now(i: usize) -> impl Iterator<Item = &'static Display> {
    displays_now(i).iter().filter(|d| !d.titles)
}

/// How large the player wants the pictures, in percent of what they are by
/// themselves: per texture and screen; 0: nothing asked.
static PERCENT: [[AtomicU32; DISPLAYS]; SCREENS.len()] = [const { [const { AtomicU32::new(0) }; DISPLAYS] }; SCREENS.len()];
/// From half to twice as wide and high.
pub const PERCENTS: std::ops::RangeInclusive<u32> = 50..=200;

/// The player wants the pictures of cars of `model` this large.
pub fn sizes(model: u64, percent: [u32; DISPLAYS]) {
    for (n, p) in percent.into_iter().enumerate() {
        let Some(at) = find(model, n).and_then(|(i, _)| PERCENT.get(i)).map(|p| &p[n]) else { continue };
        // (In steps: each other one is another texture.)
        let p = p.clamp(*PERCENTS.start(), *PERCENTS.end()).next_multiple_of(25);
        if at.swap(p, Ordering::AcqRel).max(1) != p {
            tracing::info!(car = name(model), screen = n, percent = p, "dash screen: how large the player wants its picture");
        }
    }
}

fn percent(screen: usize, display: usize) -> u32 {
    PERCENT.get(screen).map(|p| p[display].load(Ordering::Acquire)).filter(|&p| p != 0).unwrap_or(100)
}

/// How many times as wide as the title's texture [`glow`]'s is to be for the
/// `i`th car, in hundredths: as much as its largest picture needs. (A picture's part is on
/// whole texels at each step.)
fn times_now(i: usize) -> u32 {
    if SCREENS[i].displays.iter().all(|d| d.titles) && BUSY.load(Ordering::Acquire) & 1 << i == 0 {
        return 100;
    }
    let least = SCREENS[i].times * 100;
    SCREENS[i].displays.iter().map(|d| SCREENS[i].times * percent(i, d.number) / d.pixel).fold(least, u32::max)
}

fn index_of(model: u64) -> Option<usize> {
    textures_of(model).next()
}

/// Where a screen is in its car, in metres from the car's origin (x right,
/// y ahead, z up), as whoever sits before it sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub centre: [f32; 3],
    /// Along its width and its height, one long.
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub wide: f32,
    pub high: f32,
}

/// The Dubsta's: two dials and what is between them. One picture goes over all
/// three, 3488 texels to a metre, once their texture coordinates are changed
/// ([`cover::DUBSTA`]).
const DUBSTA_GAUGES: Display = Display {
    number: 2,
    part: [12, 4, 1012, 348],
    stand: Stand { centre: [-0.4339, 0.5483, 0.8430], right: [1.0, 0.0, 0.0], up: [0.0, 0.4525, 0.8918], wide: 0.2867, high: 0.0986 },
    pixel: 2,
    titles: true,
    gauges: Some([152, 218, 152, 847, 218, 152, 339, 0, 661, 320]),
};

/// The Animus's lower one.
const ANIMUS_LOWER: Display = Display {
    number: 1,
    // Its edges: 649.5, 648.8, 1019.5 and 835.1.
    part: [648, 648, 1020, 836],
    stand: Stand {
        centre: [-0.0011, 0.5395, 0.3427],
        right: [0.997_451, -0.071_097, -0.006],
        up: [0.056_828, 0.740_791, 0.669_328],
        wide: 0.2005,
        high: 0.1010,
    },
    pixel: 1,
    titles: false,
    gauges: None,
};

const ANIMUS_GAUGES: Display = Display {
    number: 2,
    // Its edges: -6, 1, 1038 and 333, its corners round.
    part: [0, 0, 1024, 332],
    stand: Stand {
        centre: [-0.4009, 0.7413, 0.5869],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 0.288_403, 0.957_509],
        wide: 0.2639,
        high: 0.0836,
    },
    pixel: 2,
    titles: true,
    gauges: None,
};

static SCREENS: &[Screen] = &[
    Screen {
        name: "Benefactor Dubsta",
        models: &[0x2e0b_7176_d197_8a5c],
        texture: 0,
        side: 1024,
        grid: include!("dashscreen/dubsta.in"),
        small_grid: None,
        displays: &[Display {
            number: 0,
            // The screen's own edges are at 2.2, 598.4, 619.5 and 875.0.
            part: [4, 600, 620, 876],
            stand: Stand { centre: [0.0, 0.49325, 0.84678], right: [1.0, 0.0, 0.0], up: [0.0, 0.24493, 0.96954], wide: 0.2355, high: 0.1054 },
            pixel: 1,
            titles: false,
            gauges: None,
        }, DUBSTA_GAUGES],
        times: 2,
        larger: Some(larger::DUBSTA),
        cover: Some(cover::DUBSTA),
        small: None,
    },
    Screen {
        name: "Obey Animus",
        models: &[0xda58_f0e6_efc4_0711],
        texture: 1,
        side: 1024,
        grid: include!("dashscreen/animus.in"),
        small_grid: None,
        displays: &[
            Display {
                number: 0,
                // Its edges: 640.6, 393.8, 1024.4 and 573.5.
                part: [640, 392, 1024, 576],
                stand: Stand {
                    centre: [0.0052, 0.6251, 0.4835],
                    right: [0.996_293, -0.085_799, -0.0063],
                    up: [0.045_477, 0.463_082, 0.885_148],
                    wide: 0.2307,
                    high: 0.1087,
                },
                pixel: 1,
                titles: false,
                gauges: None,
            },
            ANIMUS_LOWER,
            ANIMUS_GAUGES,
        ],
        times: 3,
        larger: Some(larger::ANIMUS),
        cover: Some(cover::ANIMUS),
        small: None,
    },
    Screen {
        name: "Benefactor Schafter S",
        models: &[0xfc18_bb00_1eee_ab2f],
        // Other parts of the Animus's.
        texture: 1,
        side: 1024,
        grid: include!("dashscreen/animus.in"),
        small_grid: None,
        displays: &[
            Display {
                number: 0,
                // Its edges: 675.3, 598.6, 990.4 and 944.0: higher than wide.
                part: [672, 596, 992, 944],
                stand: Stand {
                    centre: [0.0, 0.5379, 0.3171],
                    right: [1.0, 0.0, 0.0],
                    up: [0.0, 0.551_911, 0.833_903],
                    wide: 0.2001,
                    high: 0.2193,
                },
                pixel: 1,
                titles: false,
                gauges: None,
            },
            Display {
                number: 2,
                // Its edges: 29.9, 1.5, 1004.2 and 345.7; above them an arch that shows its
                // upper rows once more.
                part: [28, 0, 1004, 348],
                stand: Stand {
                    centre: [-0.3930, 0.6408, 0.4252],
                    right: [1.0, 0.0, 0.0],
                    up: [0.0, 0.070_486, 0.997_513],
                    wide: 0.3079,
                    high: 0.1091,
                },
                pixel: 2,
                titles: true,
                gauges: None,
            },
        ],
        times: 3,
        larger: None,
        cover: Some(cover::SCHAFTER),
        small: None,
    },
    Screen {
        name: "Enus Paragon",
        models: &[0xd97c_b42a_0c5c_c67d],
        texture: 3,
        side: 1024,
        grid: include!("dashscreen/paragon.in"),
        small_grid: None,
        // (Its gauges are on another texture: the next.)
        displays: &[Display {
            number: 0,
            // Its edges: 1.7, 345.3, 638.3 and 580.5.
            part: [0, 344, 640, 584],
            stand: Stand {
                centre: [0.0009, 0.4843, 0.5082],
                right: [0.999_982, 0.0052, -0.002_911],
                up: [0.0, 0.488_413, 0.872_613],
                wide: 0.2606,
                high: 0.0964,
            },
            pixel: 1,
            titles: false,
            gauges: None,
        }],
        times: 2,
        larger: None,
        cover: None,
        small: None,
    },
    Screen {
        // Its gauges: four round dials and a display of two pieces, on a texture that eleven
        // other models show parts of. One picture goes over all of them, on a place of it that no
        // model shows, 968 texels to a metre ([`cover::PARAGON`]).
        name: "Enus Paragon",
        models: &[0xd97c_b42a_0c5c_c67d],
        texture: 4,
        side: 1024,
        grid: include!("dashscreen/dials.in"),
        small_grid: Some(&include!("dashscreen/dials_small.in")),
        displays: &[Display {
            number: 2,
            part: [736, 164, 1008, 268],
            stand: Stand {
                centre: [-0.4030, 0.5700, 0.5394],
                right: [1.0, 0.0, 0.0],
                up: [0.0, 0.113_5, 0.993_5],
                wide: 0.2809,
                high: 0.1066,
            },
            pixel: 1,
            titles: true,
            gauges: Some([43, 53, 43, 229, 53, 43, 91, 0, 181, 64]),
        }],
        times: 3,
        larger: None,
        cover: Some(cover::PARAGON),
        small: Some([112, 87, 17, 160, 87, 17]),
    },
];

/// The least level side a picture is put on.
const LEAST: u32 = 64;
const CELLS: usize = 32;
/// The mean difference per cell a texture may have and be the atlas.
const TOLERANCE: f32 = 2.5;

/// What the screens show while the engine runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The car screen program's pictures.
    App,
    /// Our own test picture.
    Clock,
}

/// What the screens were asked to show, if anything.
#[inline(never)]
pub fn source() -> Option<Source> {
    static ON: OnceLock<Option<Source>> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = asked(std::env::var("LARP_DASH_SCREEN").ok().as_deref());
        if let Some(shows) = on {
            tracing::info!(screens = SCREENS.len(), ?shows, "dash screen: on, waiting for the screens' textures");
        }
        on
    })
}

/// Whether the screens were asked for.
pub fn enabled() -> bool {
    source().is_some()
}

fn asked(value: Option<&str>) -> Option<Source> {
    match value.map(str::trim) {
        Some("1" | "on" | "true") => Some(Source::App),
        Some("clock") => Some(Source::Clock),
        _ => None,
    }
}

/// Whether cars of `model` have a screen known here.
pub fn listed(model: u64) -> bool {
    SCREENS.iter().any(|s| s.models.contains(&model))
}

/// The car of `model`, if it is listed.
pub fn name(model: u64) -> Option<&'static str> {
    SCREENS.iter().find(|s| s.models.contains(&model)).map(|s| s.name)
}

/// The cars listed: a model of each, and its name.
pub fn cars() -> impl Iterator<Item = (u64, &'static str)> {
    SCREENS.iter().enumerate().filter_map(|(i, s)| Some((*s.models.first().filter(|&&m| index_of(m) == Some(i))?, s.name)))
}

/// Which screens cars of `model` have.
pub fn displays(model: u64) -> [bool; DISPLAYS] {
    std::array::from_fn(|n| find(model, n).is_some())
}

/// Where screen `display` of cars of `model` is.
pub fn stand(model: u64, display: usize) -> Option<Stand> {
    find(model, display).map(|(_, d)| d.stand)
}

/// The size a picture is asked for in for screen `display` of the car (the
/// first known one for a car not listed): that of its part of [`glow`]'s
/// texture, or a whole part of that, unless the player wants another
/// ([`sizes`]). None: the car has no such screen.
pub fn picture_size(model: Option<u64>, display: usize) -> Option<(u32, u32)> {
    let (of, d) = match model.filter(|&m| listed(m)) {
        Some(model) => find(model, display)?,
        None => (0, displays_now(0).iter().find(|d| d.number == display)?),
    };
    let (wide, high) = first_size(of, d);
    let size = |v: u32| match percent(of, display) {
        100 => v,
        // (Even: the program films in pairs of pixels.)
        p => (v * p / 100).next_multiple_of(2),
    };
    Some((size(wide), size(high)))
}

fn first_size(of: usize, d: &Display) -> (u32, u32) {
    let [x0, y0, x1, y1] = d.part;
    let size = |v: u32| v * SCREENS[of].times / d.pixel;
    (size(x1 - x0), size(y1 - y0))
}

/// What [`picture_size`] is for each screen of cars of `model` while nothing
/// else is asked for.
pub fn first_sizes(model: u64) -> Option<[Option<(u32, u32)>; DISPLAYS]> {
    listed(model).then(|| std::array::from_fn(|n| find(model, n).map(|(of, d)| first_size(of, d))))
}

/// Where a car's dials and the panel between them are on the picture for its
/// gauges, in its pixels (`Display::gauges`), and its smaller ones (`Screen::small`).
pub fn gauges(model: u64) -> Option<([u32; 10], Option<[u32; 6]>)> {
    let (of, d, g) = textures_of(model).find_map(|of| displays_now(of).iter().find_map(|d| Some((of, d, d.gauges?))))?;
    let on = |v: u32| v * SCREENS[of].times * percent(of, d.number) / d.pixel / 100;
    Some((g.map(on), SCREENS[of].small.map(|s| s.map(on))))
}

/// The names of the listed cars whose texture is on the card now.
pub fn loaded() -> Vec<&'static str> {
    let mut all: Vec<_> = lock(&TARGETS).iter().filter(|t| t.hosted.strong_count() != 0).map(|t| SCREENS[shown(t.screen)].name).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// A picture of the car screen program: RGBA in sRGB, rows from the top.
pub struct App {
    /// Another for each picture.
    pub number: u64,
    pub wide: u32,
    pub high: u32,
    pub rgba: Vec<u8>,
    /// Where it differs from the pictures before it, the oldest first: a
    /// picture's number, and what changed from the one before to it (x from,
    /// y from, x to, y to). As far back as is known, up to this one.
    pub changes: Vec<(u64, Arc<[[u32; 4]]>)>,
}

impl App {
    /// How many pictures back [`App::changes`] goes at most.
    pub const REMEMBERS: usize = 16;

    /// What changed since picture `number`, if that is known.
    fn since(&self, number: u64) -> Option<impl Iterator<Item = [u32; 4]> + '_> {
        let from = self.changes.iter().position(|c| c.0 == number + 1)?;
        let known = self.changes[from..].iter().zip(number + 1..).all(|(c, n)| c.0 == n) && self.changes.last()?.0 == self.number;
        known.then(|| self.changes[from..].iter().flat_map(|c| c.1.iter().copied()))
    }
}

/// The screens' texture that level `mip` of slice `slice` of `layout` is a
/// level of, if any: its first car's place in [`SCREENS`]. `tiled` holds the layout's bytes from `offset` on.
pub(crate) fn screen_of(layout: &Layout, mip: u32, slice: u32, offset: u64, tiled: &[u8]) -> Option<usize> {
    if !enabled() {
        return None;
    }
    textures().find(|&t| SCREENS[t].matches(layout, mip, slice, offset, tiled))
}

impl Screen {
    fn matches(&self, layout: &Layout, mip: u32, slice: u32, offset: u64, tiled: &[u8]) -> bool {
        let d = &layout.desc;
        if d.dimension != Dimension::Tex2d
            || d.element_bytes != 8
            || d.block != 4
            || d.samples != 1
            || layout.slices != 1
            || d.width != d.height
            || d.width > self.side
            || !d.width.is_power_of_two()
        {
            return false;
        }
        let side = d.width.checked_shr(mip).unwrap_or(0);
        if side < LEAST || mip as usize >= layout.mips.len() {
            return false;
        }
        let blocks = side / 4;
        // Cells a side at this level, the blocks of one, the cells of `GRID` of one.
        let cells = blocks.min(CELLS as u32);
        let (per, merge) = (blocks / cells, CELLS as u32 / cells);
        let budget = TOLERANCE * (cells * cells) as f32;
        let mut off = 0.0;
        // From the bottom: its rows are the least like another texture's.
        for cy in (0..cells).rev() {
            for cx in 0..cells {
                let mut sum = 0.0;
                for by in 0..per {
                    for bx in 0..per {
                        let Some(block) = layout
                            .offset(mip, cx * per + bx, cy * per + by, slice)
                            .ok()
                            .and_then(|at| usize::try_from(at.checked_sub(offset)?).ok())
                            .and_then(|at| tiled.get(at..at.checked_add(8)?))
                        else {
                            return false;
                        };
                        sum += mean(block);
                    }
                }
                let mut known = 0u32;
                for y in 0..merge {
                    for x in 0..merge {
                        known += u32::from(self.grid[(cy * merge + y) as usize][(cx * merge + x) as usize]);
                    }
                }
                off += (sum / (per * per) as f32 - known as f32 / (merge * merge) as f32).abs();
                if off > budget {
                    return false;
                }
            }
        }
        true
    }
}

/// What the game says that the screens show or need.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Car {
    /// Minutes since midnight in the game.
    pub minutes: Option<u32>,
    /// 0 Sunday to 6 Saturday.
    pub day: Option<u32>,
    /// The player is in a vehicle.
    pub in_vehicle: bool,
    /// Its engine runs; out of one, that of the car the player left.
    pub engine: bool,
    /// Out of one: the player is near the car they left.
    pub near: bool,
}

/// The pictures of a moment.
struct Frame {
    number: u64,
    pictures: Vec<Picture>,
}

/// The picture for one level of one part, in blocks.
struct Picture {
    /// Its texture's place in [`SCREENS`], and the level's side.
    screen: usize,
    side: u32,
    x: usize,
    y: usize,
    wide: usize,
    blocks: Vec<u8>,
}

/// What a picture shows: `None`, black.
type Look = Option<Shown>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    /// Minutes, weekday, and the bar's place in thousandths of its way.
    Clock(Option<u32>, Option<u32>, u32),
    /// The program's picture of this number, and where the pointer is on it,
    /// in 4096ths.
    App(u64, Option<[u32; 2]>),
    /// Nothing, in place of what the title shows there.
    Dark,
}

/// What a screen of the player's car is to show.
#[derive(Clone, Copy, Default)]
pub struct Showing<'a> {
    /// The program's picture for it.
    pub app: Option<&'a App>,
    /// It is on.
    pub on: bool,
    /// Where the pointer is on it (0-1 across and down).
    pub pointer: Option<[f32; 2]>,
}

/// What all screens show at a moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Scene {
    /// The place in [`SCREENS`] of the player's car: the others are black.
    /// None: all show the same.
    of: Option<usize>,
    looks: [Look; DISPLAYS],
    /// Whose gauges the player chose, for every car that has them: ours, the
    /// title's, or not known, then ours while there is a picture.
    ours: Option<bool>,
}

type Apps<'a> = [Option<&'a App>; DISPLAYS];

impl Scene {
    fn look(&self, screen: usize, display: usize) -> Look {
        let look = self.looks[display].filter(|_| self.of.is_none_or(|of| same_car(of, screen)));
        let titles = || SCREENS[screen].displays.iter().any(|d| d.number == display && d.titles);
        match self.ours {
            Some(ours) if titles() => look.or(Some(Shown::Dark)).filter(|_| ours && !cover::fails(screen)),
            _ => look,
        }
    }
}

/// What stands still behind the bar or the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Behind {
    #[default]
    Nothing,
    Clock(Option<u32>, Option<u32>),
    App(u64),
}

/// The last frame drawn, and what the next is drawn from.
#[derive(Default)]
struct Studio {
    scene: Scene,
    /// Which screens were larger ([`larger::are`]).
    larger: u32,
    /// Whose screens each texture had ([`shown`]).
    shown: [usize; SCREENS.len()],
    /// Per screen part, in order: what is behind the bar or the pointer (and
    /// which that is), and the whole.
    cards: Vec<(Behind, Card, Card)>,
    frame: Option<Arc<Frame>>,
}

static STUDIO: Mutex<Option<Studio>> = Mutex::new(None);
static FRAME: Mutex<Option<Arc<Frame>>> = Mutex::new(None);

/// A host texture with a screen in it, and the number of the frame it shows.
struct Target {
    hosted: Weak<Hosted>,
    screen: usize,
    shows: u64,
}

static TARGETS: Mutex<Vec<Target>> = Mutex::new(Vec::new());
static HELD: AtomicUsize = AtomicUsize::new(0);
/// Of a texture whose picture is not known.
const NO_FRAME: u64 = u64::MAX;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The frame of the moment; black before the first.
fn frame() -> Arc<Frame> {
    lock(&FRAME).get_or_insert_with(|| Arc::new(Studio::default().draw(&Scene::default(), &Apps::default(), 0))).clone()
}

/// The car as it is now, `at` this time of the picture's own, with what each
/// screen of cars of `model` is to show: draws the screens anew if what they
/// show has changed and a texture of theirs is there. `light`: how bright, 1 as
/// the title's texture would be. `ours`: whose gauges the player chose, if known: with
/// ours the title's are gone, in any car and whatever it does. For one thread, not the title's.
pub fn show(car: &Car, at: Duration, model: Option<u64>, showing: &[Showing; DISPLAYS], ours: Option<bool>, light: f32) {
    let Some(source) = source() else { return };
    let there = {
        let mut targets = lock(&TARGETS);
        targets.retain(|t| t.hosted.strong_count() != 0);
        HELD.store(targets.len(), Ordering::Release);
        !targets.is_empty()
    };
    let of = model.and_then(index_of);
    let scene = Scene { ours: ours.filter(|_| source == Source::App), ..scene_for(source, there, car, at, of, showing) };
    let apps = showing.map(|s| s.app);
    if let Some(i) = of {
        (0..SCREENS.len()).filter(|&j| same_car(i, j)).for_each(enter);
    }
    let ours = |j: usize| of.is_some_and(|i| same_car(i, j)) && SCREENS[j].displays.iter().any(|d| d.titles && scene.look(j, d.number).is_some());
    BUSY.store((0..SCREENS.len()).filter(|&j| ours(j)).fold(0, |all, j| all | 1 << j), Ordering::Release);
    larger::settle();
    if there {
        glow::show(&scene, &apps, (light * 100.0).round() as u32);
    }
    cover::show(&scene);
    let mut studio = lock(&STUDIO);
    let studio = studio.get_or_insert_with(Studio::default);
    let (larger, shown) = (larger::are(), std::array::from_fn(shown));
    // (Black where nobody looks at the title's texture: a picture on it
    // costs as much as on ours.)
    let scene = if glow::serves() { Scene::default() } else { scene };
    if studio.frame.is_some() && studio.scene == scene && studio.larger == larger && studio.shown == shown {
        return;
    }
    let number = studio.frame.as_ref().map_or(1, |f| f.number + 1);
    if studio.larger != larger || studio.shown != shown {
        // What was drawn last is of another size, or elsewhere.
        *studio = Studio { larger, shown, ..Studio::default() };
    }
    let next = Arc::new(studio.draw(&scene, &apps, number));
    studio.frame = Some(next.clone());
    *lock(&FRAME) = Some(next);
}

/// The program's pictures on the screens of the player's car that are on, or the
/// test picture on every screen without something of the title's.
fn scene_for(source: Source, there: bool, car: &Car, at: Duration, of: Option<usize>, showing: &[Showing; DISPLAYS]) -> Scene {
    let look = |s: &Showing| look_for(source, there, car, at, s.app, s.pointer);
    match source {
        Source::Clock => Scene { of: None, looks: [look(&showing[0]), look(&showing[0]), None], ours: None },
        Source::App => match of {
            Some(_) => Scene { of, looks: std::array::from_fn(|n| Some(&showing[n]).filter(|s| s.on).and_then(look)), ours: None },
            None => Scene::default(),
        },
    }
}

/// Black unless the player is in a car whose engine runs, or near the one they
/// left running, and until the
/// program has sent a picture.
fn look_for(source: Source, there: bool, car: &Car, at: Duration, app: Option<&App>, pointer: Option<[f32; 2]>) -> Look {
    let runs = there && car.engine && (car.in_vehicle || car.near);
    match source {
        Source::Clock => runs.then(|| ticking(car, at)),
        Source::App => app
            .filter(|_| runs)
            .map(|a| Shown::App(a.number, pointer.map(|p| p.map(|v| (v.clamp(0.0, 1.0) * 4096.0) as u32)))),
    }
}

/// The test picture at this moment.
fn ticking(car: &Car, at: Duration) -> Shown {
    // The bar's way from left to right and back, in thousandths: 4 s.
    let t = (at.as_millis() % 4000) as u32;
    let bar = if t < 2000 { t / 2 } else { (4000 - t) / 2 };
    Shown::Clock(car.minutes, car.day, bar)
}

/// `hosted` gets levels of `screen`'s texture: its picture is kept up to
/// date from when it is shown.
pub(crate) fn learn(hosted: &Arc<Hosted>, screen: usize) {
    glow::make(screen);
    hosted.set_screen(screen);
    let mut targets = lock(&TARGETS);
    if !targets.iter().any(|t| std::ptr::eq(t.hosted.as_ptr(), Arc::as_ptr(hosted))) {
        targets.push(Target { hosted: Arc::downgrade(hosted), screen, shows: NO_FRAME });
        HELD.store(targets.len(), Ordering::Release);
    }
}

/// Whether the texture of the `i`th car's screens is on the card, or was some seconds ago.
fn found(i: usize) -> bool {
    static LAST: Mutex<[Option<Instant>; SCREENS.len()]> = Mutex::new([None; SCREENS.len()]);
    let texture = SCREENS[i].texture;
    let there = lock(&TARGETS).iter().any(|t| t.screen == texture && t.hosted.strong_count() != 0);
    let mut last = lock(&LAST);
    if there {
        last[texture] = Some(Instant::now());
    }
    last[texture].is_some_and(|t| t.elapsed() < Duration::from_secs(10))
}

/// `into` gets levels of `from`, a screen's texture or not.
pub(crate) fn learn_from(from: &Arc<Hosted>, into: &Arc<Hosted>) {
    if HELD.load(Ordering::Acquire) == 0 {
        return;
    }
    let screen = lock(&TARGETS).iter().find(|t| std::ptr::eq(t.hosted.as_ptr(), Arc::as_ptr(from))).map(|t| t.screen);
    if let Some(screen) = screen {
        learn(into, screen);
    }
}

/// The copies that bring the screens' textures up to the frame of the
/// moment, for the submission about to go: none if they show it.
///
/// `free`: whether they cost the graphics queue no wait of its own for the
/// compute lists in the air. If they do they stay for a later submission, up
/// to [`PATIENCE`].
pub(crate) fn patches(free: impl FnOnce() -> bool) -> Vec<Op> {
    static SINCE: Mutex<Option<Instant>> = Mutex::new(None);
    if HELD.load(Ordering::Acquire) == 0 {
        return Vec::new();
    }
    let shown = frame().number;
    if !glow::waits() && lock(&TARGETS).iter().all(|t| t.shows == shown) {
        return Vec::new();
    }
    let mut since = lock(&SINCE);
    let free = free();
    if !free && since.get_or_insert_with(Instant::now).elapsed() < PATIENCE {
        return Vec::new();
    }
    *since = None;
    drop(since);
    let ops = cost::timed(cost::Step::Submitted, take);
    if !ops.is_empty() {
        cost::sent(!free);
    }
    ops
}

/// How long a picture waits for a submission it costs no wait.
const PATIENCE: Duration = Duration::from_millis(25);

fn take() -> Vec<Op> {
    let mut ops = glow::patches();
    let frame = frame();
    let due: Vec<(Arc<Hosted>, usize)> = {
        let targets = lock(&TARGETS);
        if targets.iter().all(|t| t.shows == frame.number) {
            return ops;
        }
        targets.iter().filter(|t| t.shows != frame.number).filter_map(|t| Some((t.hosted.upgrade()?, t.screen))).collect()
    };
    let done = if crate::untile_sw4kb::background_enabled() { crate::untile_sw4kb::poll_completed() } else { u64::MAX };
    for (hosted, screen) in due {
        if !hosted.shown() || !hosted.untile_ready(done) {
            continue;
        }
        let Some(op) = patch(&hosted, screen, &frame) else { continue };
        ops.push(op);
        if let Some(t) = lock(&TARGETS).iter_mut().find(|t| std::ptr::eq(t.hosted.as_ptr(), Arc::as_ptr(&hosted))) {
            t.shows = frame.number;
        }
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::info!(car = SCREENS[screen].name, "dash screen: the live picture goes to the screen's texture"));
    }
    ops
}

/// The copies of `frame`'s pictures into the levels `hosted` has.
fn patch(hosted: &Arc<Hosted>, screen: usize, frame: &Frame) -> Option<Op> {
    let d = hosted.desc();
    if ![DXGI_FORMAT_BC1_TYPELESS, DXGI_FORMAT_BC1_UNORM, DXGI_FORMAT_BC1_UNORM_SRGB].contains(&d.Format) || d.DepthOrArraySize != 1 {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::warn!(format = d.Format.0, "dash screen: the texture is not one the live picture can go to"));
        return None;
    }
    let (total, pieces) = places(frame, screen, d.Width, u32::from(d.MipLevels), u64::from(d.Height));
    if pieces.is_empty() {
        return None;
    }
    let (buffer, at, data) = crate::texevents::upload_memory(total)?;
    let copies = pieces
        .into_iter()
        .map(|(sub, picture, offset, pitch)| {
            let row = picture.wide * 8;
            for (y, blocks) in picture.blocks.chunks_exact(row).enumerate() {
                // SAFETY: `total` bytes are ours to write from `data`, and
                // this row ends within them ([`places`]).
                unsafe { std::ptr::copy_nonoverlapping(blocks.as_ptr(), data.add(offset as usize + y * pitch), row) };
            }
            let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: at + offset,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: d.Format,
                    Width: picture.wide as u32 * 4,
                    Height: (picture.blocks.len() / row) as u32 * 4,
                    Depth: 1,
                    RowPitch: pitch as u32,
                },
            };
            (sub, footprint, [picture.x as u32 * 4, picture.y as u32 * 4])
        })
        .collect();
    Some(Op::Patch { into: hosted.clone(), buffer, copies })
}

/// The pictures for the levels of a texture `wide` x `high` with `levels`
/// levels: per picture its level, its place in the upload memory and its rows'
/// distance there; and the bytes all take.
fn places(frame: &Frame, screen: usize, wide: u64, levels: u32, high: u64) -> (u64, Vec<(u32, &Picture, u64, usize)>) {
    let mut total = 0u64;
    let mut pieces = Vec::new();
    if wide == high {
        for level in 0..levels {
            for picture in frame.pictures.iter().filter(|p| p.screen == screen && u64::from(p.side) == wide >> level) {
                let pitch = (picture.wide * 8).next_multiple_of(256);
                total = total.next_multiple_of(512);
                pieces.push((level, picture, total, pitch));
                total += (picture.blocks.len() / (picture.wide * 8) * pitch) as u64;
            }
        }
    }
    (total, pieces)
}

/// Puts the pictures of the moment on a level of `screen`'s texture `side`
/// texels wide, detiled in `linear` with rows of blocks `pitch` bytes apart.
pub(crate) fn put(screen: usize, linear: &mut [u8], pitch: usize, side: u32) {
    frame().put(screen, linear, pitch, side);
    static SAID: AtomicUsize = AtomicUsize::new(0);
    let bit = 1 << (side.trailing_zeros() + 12 * (screen as u32 % 4));
    if SAID.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        tracing::info!(car = SCREENS[screen].name, side, "dash screen: the picture is on a level of the screen's texture");
    }
}

impl Frame {
    fn put(&self, screen: usize, linear: &mut [u8], pitch: usize, side: u32) {
        for picture in self.pictures.iter().filter(|p| p.screen == screen && p.side == side) {
            let row = picture.wide * 8;
            for (y, blocks) in picture.blocks.chunks_exact(row).enumerate() {
                let at = (picture.y + y) * pitch + picture.x * 8;
                if let Some(to) = linear.get_mut(at..at + row) {
                    to.copy_from_slice(blocks);
                }
            }
        }
    }
}

impl Studio {
    /// `apps`: the pictures a [`Shown::App`] names; black without them.
    fn draw(&mut self, scene: &Scene, apps: &Apps, number: u64) -> Frame {
        let parts = || textures().flat_map(|t| plain_now(shown(t)).map(move |d| (t, SCREENS[t].side, d.number, &d.part)));
        let last = self.frame.take();
        let mut pictures = Vec::new();
        for (n, (screen, side, display, part)) in parts().enumerate() {
            let (look, app) = (scene.look(shown(screen), display), apps[display]);
            let (wide, high) = (part[2] - part[0], part[3] - part[1]);
            let still = match look {
                None | Some(Shown::Dark) => Behind::Nothing,
                Some(Shown::Clock(minutes, day, _)) => Behind::Clock(minutes, day),
                Some(Shown::App(of, _)) => Behind::App(of),
            };
            let whole = match look {
                None | Some(Shown::Dark) => Card::new(wide, high, BLACK),
                Some(shown) => {
                    if self.cards.len() == n {
                        self.cards.push((Behind::Nothing, Card::new(wide, high, BLACK), Card::new(wide, high, BLACK)));
                    }
                    let kept = &mut self.cards[n];
                    if kept.0 != still {
                        let behind = match (still, app) {
                            (Behind::Clock(minutes, day), _) => clock(wide, high, minutes, day),
                            (Behind::App(of), Some(app)) if app.number == of => {
                                Card { wide, high, texels: resize(&app.rgba, (app.wide, app.high), (wide, high)) }
                            }
                            _ => Card::new(wide, high, BLACK),
                        };
                        (kept.0, kept.1) = (still, behind);
                    }
                    let mut c = kept.1.clone();
                    match shown {
                        Shown::Clock(_, _, bar) => slide(&mut c, bar),
                        Shown::App(_, Some(at)) => point(&mut c, at),
                        Shown::App(_, None) | Shown::Dark => {}
                    }
                    c
                }
            };
            let before = self.cards.get(n).map(|c| &c.2);
            let changed = before.map_or(Some([0, 0, wide, high]), |b| changed(b, &whole));
            for mip in (0..).take_while(|m| side >> m >= LEAST) {
                let old = last.as_ref().and_then(|f| f.pictures.iter().filter(|p| p.screen == screen && p.side == side >> mip)
                    .find(|p| (p.x, p.y) == (blocks_of(part, mip)[0] as usize, blocks_of(part, mip)[1] as usize)));
                pictures.extend(picture(screen, side, part, &whole, mip, old.map(|p| (p, changed))));
            }
            match self.cards.get_mut(n) {
                Some(kept) => kept.2 = whole,
                None => self.cards.push((Behind::Nothing, Card::new(wide, high, BLACK), whole)),
            }
        }
        self.scene = *scene;
        Frame { number, pictures }
    }
}

/// The least rectangle that holds every texel the two differ in: x from, y
/// from, x to, y to.
fn changed(a: &Card, b: &Card) -> Option<[u32; 4]> {
    let mut r: Option<[u32; 4]> = None;
    let wide = b.wide as usize;
    for (y, (p, q)) in a.texels.chunks_exact(wide).zip(b.texels.chunks_exact(wide)).enumerate() {
        if p != q {
            let first = p.iter().zip(q).position(|(p, q)| p != q).unwrap_or(0) as u32;
            let last = p.iter().zip(q).rposition(|(p, q)| p != q).unwrap_or(wide - 1) as u32;
            let r = r.get_or_insert([first, y as u32, last + 1, 0]);
            (r[0], r[2], r[3]) = (r[0].min(first), r[2].max(last + 1), y as u32 + 1);
        }
    }
    r
}

/// The blocks of level `mip` that lie whole in `part`: x from, y from, x
/// to, y to.
fn blocks_of(part: &[u32; 4], mip: u32) -> [u32; 4] {
    let texels = 4 << mip;
    [part[0].div_ceil(texels), part[1].div_ceil(texels), part[2] / texels, part[3] / texels]
}

/// `old`: the same picture before, and where the card has changed since: the
/// blocks elsewhere are taken from it.
fn picture(screen: usize, side: u32, part: &[u32; 4], card: &Card, mip: u32, old: Option<(&Picture, Option<[u32; 4]>)>) -> Option<Picture> {
    let [x0, y0, x1, y1] = blocks_of(part, mip);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let scale = 1u32 << mip;
    let mut blocks = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 8) as usize);
    for by in y0..y1 {
        for bx in x0..x1 {
            if let Some((old, changed)) = old {
                // The block's texels of the card.
                let (x, y, n) = (bx * 4 * scale - part[0], by * 4 * scale - part[1], 4 * scale);
                if !changed.is_some_and(|c| x < c[2] && c[0] < x + n && y < c[3] && c[1] < y + n) {
                    blocks.extend_from_slice(&old.blocks[blocks.len()..blocks.len() + 8]);
                    continue;
                }
            }
            let texels: [[u8; 3]; 16] = std::array::from_fn(|i| {
                let (tx, ty) = (bx * 4 + i as u32 % 4, by * 4 + i as u32 / 4);
                let mut sum = [0u32; 3];
                for y in 0..scale {
                    for x in 0..scale {
                        let c = card.at(tx * scale + x - part[0], ty * scale + y - part[1]);
                        (0..3).for_each(|k| sum[k] += u32::from(c[k]));
                    }
                }
                sum.map(|s| ((s + scale * scale / 2) / (scale * scale)) as u8)
            });
            blocks.extend_from_slice(&encode(&texels));
        }
    }
    Some(Picture { screen, side: side >> mip, x: x0 as usize, y: y0 as usize, wide: (x1 - x0) as usize, blocks })
}

const BLACK: [u8; 3] = [0, 0, 0];
const NIGHT: [u8; 3] = [8, 12, 24];
const TRACK: [u8; 3] = [33, 40, 57];
const WHITE: [u8; 3] = [255, 255, 255];
const GREY: [u8; 3] = [165, 178, 200];
const ACCENT: [u8; 3] = [66, 170, 255];

/// A picture `wide` x `high`, rows from the top.
#[derive(Clone)]
struct Card {
    wide: u32,
    high: u32,
    texels: Vec<[u8; 3]>,
}

impl Card {
    fn new(wide: u32, high: u32, colour: [u8; 3]) -> Self {
        Self { wide, high, texels: vec![colour; (wide * high) as usize] }
    }

    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        self.texels[(y * self.wide + x) as usize]
    }

    /// `colour` over the texel, by `cover`, 0-1; nothing outside the card.
    fn blend(&mut self, x: i32, y: i32, colour: [u8; 3], cover: f32) {
        if x >= 0 && y >= 0 && x < self.wide as i32 && y < self.high as i32 && cover > 0.0 {
            let t = &mut self.texels[(y as u32 * self.wide + x as u32) as usize];
            *t = std::array::from_fn(|k| (f32::from(t[k]) + (f32::from(colour[k]) - f32::from(t[k])) * cover.min(1.0)).round() as u8);
        }
    }
}

/// A length on a card drawn for a screen 276 texels high, on `c`.
fn scaled(c: &Card, v: f32) -> f32 {
    v * c.high.min(c.wide) as f32 / 276.0
}

/// The game's weekday and time, and the track the bar slides on.
fn clock(wide: u32, high: u32, minutes: Option<u32>, day: Option<u32>) -> Card {
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let mut c = Card::new(wide, high, NIGHT);
    let time = minutes.map_or("--:--".to_owned(), |m| format!("{:02}:{:02}", m / 60 % 24, m % 60));
    let (large, small) = (scaled(&c, 128.0), scaled(&c, 30.0));
    if let Some(day) = day.and_then(|d| DAYS.get(d as usize)) {
        let base = scaled(&c, 54.0);
        text(&mut c, base, small, day, GREY);
    }
    let base = scaled(&c, 176.0);
    text(&mut c, base, large, &time, WHITE);
    let [x, y, w, h] = track(&c);
    pill(&mut c, x, y, w, h, TRACK);
    c
}

/// The track's x, y, width and height.
fn track(c: &Card) -> [f32; 4] {
    let edge = scaled(c, 40.0);
    [edge, scaled(c, 220.0), c.wide as f32 - 2.0 * edge, scaled(c, 14.0)]
}

/// The bar, `at` thousandths of its way.
fn slide(c: &mut Card, at: u32) {
    let [x, y, w, h] = track(c);
    let long = w * 0.28;
    pill(c, x + (w - long) * at as f32 / 1000.0, y, long, h, ACCENT);
}

/// A bar with round ends.
fn pill(c: &mut Card, x: f32, y: f32, w: f32, h: f32, colour: [u8; 3]) {
    let r = h / 2.0;
    for ty in y.floor() as i32..(y + h).ceil() as i32 {
        for tx in x.floor() as i32..(x + w).ceil() as i32 {
            let (px, py) = (tx as f32 + 0.5, ty as f32 + 0.5);
            let (dx, dy) = (px - px.clamp(x + r, (x + w - r).max(x + r)), py - (y + r));
            c.blend(tx, ty, colour, r - dx.hypot(dy) + 0.5);
        }
    }
}

/// The pointer with its tip `at` 4096ths across and down.
fn point(c: &mut Card, at: [u32; 2]) {
    let (wide, arrow) = arrow(scaled(c, 30.0));
    let (x, y) = (at[0] * c.wide / 4096, at[1] * c.high / 4096);
    for (i, &[r, g, b, a]) in arrow.iter().enumerate() {
        c.blend(x as i32 + (i as u32 % wide) as i32 - 2, y as i32 + (i as u32 / wide) as i32 - 2, [r, g, b], f32::from(a) / 255.0);
    }
}

/// A white pointer with a dark edge, `high` pixels from its tip, which is at
/// 2, 2, to its foot: its width, and its pixels (RGBA).
pub(crate) fn arrow(high: f32) -> (u32, Vec<[u8; 4]>) {
    const SHAPE: [[f32; 2]; 7] = [[0.0, 0.0], [0.0, 0.85], [0.2, 0.67], [0.33, 0.98], [0.46, 0.92], [0.33, 0.62], [0.6, 0.62]];
    let edge = (high / 16.0).max(1.0);
    let (wide, rows) = ((high * 0.65 + 2.0 * edge).ceil() as u32 + 4, (high + 2.0 * edge).ceil() as u32 + 4);
    let shape = SHAPE.map(|p| p.map(|v| v * high + 2.0));
    // The distance to the shape's edge, less than 0 inside.
    let far = |p: [f32; 2]| {
        let (mut least, mut inside) = (f32::MAX, false);
        for i in 0..shape.len() {
            let (a, b) = (shape[i], shape[(i + 1) % shape.len()]);
            let (d, e) = ([p[0] - a[0], p[1] - a[1]], [b[0] - a[0], b[1] - a[1]]);
            let t = ((d[0] * e[0] + d[1] * e[1]) / (e[0] * e[0] + e[1] * e[1])).clamp(0.0, 1.0);
            least = least.min((d[0] - t * e[0]).hypot(d[1] - t * e[1]));
            if (a[1] > p[1]) != (b[1] > p[1]) && d[0] < e[0] * d[1] / e[1] {
                inside = !inside;
            }
        }
        if inside { -least } else { least }
    };
    let pixels = (0..wide * rows)
        .map(|i| {
            let d = far([(i % wide) as f32 + 0.5, (i / wide) as f32 + 0.5]);
            let (white, all) = ((0.5 - d).clamp(0.0, 1.0), (0.5 + edge - d).clamp(0.0, 1.0));
            let v = if all > 0.0 { (20.0 + 235.0 * (white / all)).round() as u8 } else { 0 };
            [v, v, v, (all * 255.0).round() as u8]
        })
        .collect();
    (wide, pixels)
}

/// `rgba`, `from` pixels large, at another size: each pixel the mean of what
/// is around its place, weighted by nearness (a triangle as wide as a pixel
/// of the coarser of the two).
pub(crate) fn resize(rgba: &[u8], from: (u32, u32), to: (u32, u32)) -> Vec<[u8; 3]> {
    let (fw, fh, tw, th) = (from.0 as usize, from.1 as usize, to.0 as usize, to.1 as usize);
    if from.0 == 0 || from.1 == 0 || rgba.len() < fw * fh * 4 {
        return vec![BLACK; tw * th];
    }
    let pixels = |y: usize| rgba[y * fw * 4..(y + 1) * fw * 4].chunks_exact(4);
    if from == to {
        return rgba[..fw * fh * 4].as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]]).collect();
    }
    // Per place: the first pixel taken and the weights from there on.
    let weights = |from: usize, to: usize| -> Vec<(usize, Vec<f32>)> {
        let ratio = from as f32 / to as f32;
        let reach = ratio.max(1.0);
        (0..to)
            .map(|i| {
                let middle = (i as f32 + 0.5) * ratio;
                let first = (middle - reach).floor().max(0.0) as usize;
                let last = ((middle + reach).ceil() as usize).min(from);
                let mut w: Vec<f32> = (first..last).map(|k| (1.0 - (k as f32 + 0.5 - middle).abs() / reach).max(0.0)).collect();
                let sum: f32 = w.iter().sum();
                w.iter_mut().for_each(|v| *v /= sum);
                (first, w)
            })
            .collect()
    };
    let (across, down) = (weights(fw, tw), weights(fh, th));
    let mut rows = vec![[0f32; 3]; tw * fh];
    for (y, row) in rows.chunks_exact_mut(tw).enumerate() {
        let line: Vec<[f32; 3]> = pixels(y).map(|p| [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])]).collect();
        for (to, (first, w)) in row.iter_mut().zip(&across) {
            for (p, w) in line[*first..].iter().zip(w) {
                (0..3).for_each(|k| to[k] += p[k] * w);
            }
        }
    }
    let mut out = Vec::with_capacity(tw * th);
    let mut sum = vec![[0f32; 3]; tw];
    for (first, w) in &down {
        sum.fill([0.0; 3]);
        for (row, w) in rows[first * tw..].chunks_exact(tw).zip(w) {
            for (to, p) in sum.iter_mut().zip(row) {
                (0..3).for_each(|k| to[k] += p[k] * w);
            }
        }
        out.extend(sum.iter().map(|c| c.map(|v| (v + 0.5) as u8)));
    }
    out
}

/// `s` centred across the card, its feet at `base`, letters `size` texels.
fn text(c: &mut Card, base: f32, size: f32, s: &str, colour: [u8; 3]) {
    static FONT: OnceLock<Option<fontdue::Font>> = OnceLock::new();
    let font = FONT.get_or_init(|| fontdue::Font::from_bytes(larp_ui::text::INTER_SEMIBOLD, fontdue::FontSettings::default()).ok());
    let Some(font) = font else { return };
    let long: f32 = s.chars().map(|l| font.metrics(l, size).advance_width).sum();
    let mut x = (c.wide as f32 - long) / 2.0;
    for letter in s.chars() {
        let (m, cover) = font.rasterize(letter, size);
        let (left, top) = ((x + m.xmin as f32).round() as i32, base.round() as i32 - m.ymin - m.height as i32);
        for (i, &v) in cover.iter().enumerate() {
            c.blend(left + (i % m.width) as i32, top + (i / m.width) as i32, colour, f32::from(v) / 255.0);
        }
        x += m.advance_width;
    }
}

fn to_565(c: [u8; 3]) -> u16 {
    let q = |v: u8, max: u32| ((u32::from(v) * max + 127) / 255) as u16;
    q(c[0], 31) << 11 | q(c[1], 63) << 5 | q(c[2], 31)
}

fn from_565(v: u16) -> [i32; 3] {
    let (r, g, b) = (i32::from(v >> 11), i32::from(v >> 5 & 63), i32::from(v & 31));
    [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
}

fn palette(a: u16, b: u16) -> [[i32; 3]; 4] {
    let (p, q) = (from_565(a), from_565(b));
    let mix = |m: i32, n: i32, d: i32| std::array::from_fn(|k| (p[k] * m + q[k] * n) / d);
    if a > b { [p, q, mix(2, 1, 3), mix(1, 2, 3)] } else { [p, q, mix(1, 1, 2), [0; 3]] }
}

/// A BC1 block of the texels, its ends the two furthest apart.
fn encode(t: &[[u8; 3]; 16]) -> [u8; 8] {
    let far = |a: [i32; 3], b: [i32; 3]| (0..3).map(|k| (a[k] - b[k]) * (a[k] - b[k])).sum::<i32>();
    let wide = t.map(|c| c.map(i32::from));
    let mut ends = (0, 0, 0);
    for i in 0..16 {
        for j in 0..i {
            let d = far(wide[i], wide[j]);
            if d > ends.0 {
                ends = (d, i, j);
            }
        }
    }
    let (a, b) = (to_565(t[ends.1]), to_565(t[ends.2]));
    let (a, b) = (a.max(b), a.min(b));
    let mut bits = 0u32;
    if a != b {
        let p = palette(a, b);
        for (i, c) in wide.iter().enumerate() {
            let best = (0..4).min_by_key(|&k| far(*c, p[k as usize])).unwrap_or(0);
            bits |= best << (2 * i);
        }
    }
    let mut out = [0; 8];
    out[..2].copy_from_slice(&a.to_le_bytes());
    out[2..4].copy_from_slice(&b.to_le_bytes());
    out[4..].copy_from_slice(&bits.to_le_bytes());
    out
}

/// The mean of the 48 channel values of a BC1 block.
fn mean(block: &[u8]) -> f32 {
    let p = palette(u16::from_le_bytes([block[0], block[1]]), u16::from_le_bytes([block[2], block[3]]))
        .map(|c| c.iter().sum::<i32>());
    let bits = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    (0..16).map(|i| p[(bits >> (2 * i) & 3) as usize]).sum::<i32>() as f32 / 48.0
}

