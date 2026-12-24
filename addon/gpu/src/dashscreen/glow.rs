//! A car screen's texture made again with room for light: a BC1 texture ends
//! at white, so a screen in one cannot be made brighter, and it has few
//! texels for a screen the camera goes up to. For each texture of
//! [`super::SCREENS`] that the title loads there is one more here, twice or
//! three times as wide, of half floats in linear light. It holds what the title's holds
//! (each of its levels as the card decodes it, below one more level that is
//! the first made larger the way a sampler would; at three times, each the
//! nearest larger one of its at another size, [`piece`]), with the screens' pictures
//! over their parts, times the brightness asked for. Only the views of the
//! title's textures known as a screen's are made of it instead
//! ([`of`], `crate::descriptor`): nothing else of the picture changes.
//!
//! `LARP_CAR_SCREEN_GLOW=0` leaves the title's textures in place.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use larp_formats::texture::Layout;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_BC1_UNORM_SRGB, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC};

use super::{App, Apps, BLACK, Card, DISPLAYS, Look, SCREENS, Scene, Shown, clock, cost, lock, point, resize, shown, slide, textures};
use crate::mips::Op;
use crate::texevents::Hosted;

/// The least side of a level the pictures are put on.
const LEAST: u32 = 16;
/// Upload memory taken at once, at most.
const STRIP: usize = 4 << 20;

type Texel = [u16; 4];

/// A level, or a part of one: rows from the top, linear.
struct Light {
    wide: usize,
    texels: Vec<[f32; 4]>,
}

#[derive(Default)]
struct Glow {
    /// The texture; `Some(None)`: there was no memory for it.
    made: Option<Option<Arc<Hosted>>>,
    /// Its pictures were sent to the card: it can be shown.
    sent: bool,
    /// The one before it, of another size: shown until then.
    before: Option<Arc<Hosted>>,
    /// Those not shown any more, and since when: the card may still read them.
    past: Vec<(Arc<Hosted>, Instant)>,
    /// There was no memory for one this many hundredth times as wide as the
    /// title's.
    refused: u32,
    /// The title's levels seen: side, blocks from the top.
    levels: Vec<(u32, Vec<u8>)>,
    /// How many of them the texture was last filled from.
    filled: usize,
    /// Of which of them each of its levels is, if not all are made anew each
    /// time.
    sources: Vec<u32>,
    /// What its pictures were last drawn from.
    drew: Option<([Look; DISPLAYS], u32, u32)>,
    /// Whose screens it has ([`super::shown`]); one more than its place.
    of: usize,
    /// The tiles `pictures` brings, until it is taken.
    unsent: Tiles,
    /// Copies for the next submission: of the title's levels, and behind
    /// them of the pictures (the newest only).
    ground: Vec<Op>,
    pictures: Vec<Op>,
}

static GLOWS: Mutex<Vec<Glow>> = Mutex::new(Vec::new());
static WAITING: AtomicU64 = AtomicU64::new(0);

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_CAR_SCREEN_GLOW").as_deref().map(str::trim) != Ok("0"))
}

fn with<R>(screen: usize, f: impl FnOnce(&mut Glow) -> R) -> R {
    let mut glows = lock(&GLOWS);
    if glows.len() <= screen {
        glows.resize_with(SCREENS.len(), Glow::default);
    }
    f(&mut glows[screen])
}

/// Level `mip` of `screen`'s texture as the title has it, if it was not seen
/// yet.
pub(crate) fn keep(screen: usize, layout: &Layout, tiled: &[u8], mip: u32, slice: u32) {
    let side = layout.desc.width >> mip;
    if !on() || with(screen, |g| g.levels.iter().any(|l| l.0 == side)) {
        return;
    }
    let row = side as usize / 4 * 8;
    let mut blocks = vec![0; row * (side as usize / 4)];
    if layout.detile(tiled, mip, slice, &mut blocks, row, row * (side as usize / 4)).is_ok() {
        with(screen, |g| {
            if g.levels.iter().all(|l| l.0 != side) {
                g.levels.push((side, blocks));
            }
        });
    }
}

/// Makes `screen`'s texture, black, if it is not there: before a view of the
/// title's is made.
pub(super) fn make(screen: usize) {
    if !on() {
        return;
    }
    with(screen, |g| {
        if g.made.is_some() {
            return;
        }
        let made = create(SCREENS[screen].side * super::times_now(shown(screen)) / 100).or_else(|| create(SCREENS[screen].side * SCREENS[shown(screen)].times));
        if let Some(hosted) = &made {
            g.ground.extend(first(hosted));
            WAITING.fetch_add(1, Ordering::Release);
            tracing::info!(car = SCREENS[screen].name, "dash screen: the screen has a texture of its own, for its brightness");
        } else {
            tracing::warn!(car = SCREENS[screen].name, "dash screen: no memory for the brighter screen, it stays as it is");
        }
        g.made = Some(made);
    });
}

/// The first copy moves a texture to the state it is read in.
fn first(hosted: &Arc<Hosted>) -> Option<Op> {
    copy(hosted, u32::from(hosted.desc().MipLevels) - 1, [0, 0], 1, &[[0, 0, 0, 0x3C00]])
}

/// How long one not shown any more is kept.
const KEEPS: std::time::Duration = std::time::Duration::from_secs(3);

/// Another texture for `screen` if its pictures are to be of another size
/// than it is for. The one there stays in view until the new one has them.
fn renew(screen: usize) {
    let new = with(screen, |g| {
        g.past.retain(|p| p.1.elapsed() < KEEPS);
        let times = super::times_now(shown(screen));
        let side = SCREENS[screen].side * times / 100;
        let now = g.made.as_ref()?.as_ref()?.clone();
        // (One after the other.)
        if now.desc().Width as u32 == side || g.refused == times || !g.sent || g.before.is_some() {
            return None;
        }
        let hosted = crate::texevents::making(screen, || create(side));
        let bytes = u64::from(side) * u64::from(side) * 8 * 4 / 3 >> 20;
        let Some(hosted) = hosted else {
            g.refused = times;
            tracing::warn!(car = SCREENS[screen].name, side, megabytes = bytes, "dash screen: no memory for a texture for pictures of this size, they are drawn at the size of the one there");
            return None;
        };
        tracing::info!(car = SCREENS[screen].name, side, megabytes = bytes, "dash screen: another texture for pictures of another size");
        let (levels, past) = (std::mem::take(&mut g.levels), std::mem::take(&mut g.past));
        *g = Glow { ground: first(&hosted).into_iter().collect(), made: Some(Some(hosted)), before: Some(now), levels, past, ..Glow::default() };
        Some(())
    });
    if new.is_some()
        && let Some(kept) = lock(&KEPT).get_mut(screen)
    {
        kept.clear();
    }
}

/// The pictures of `screen`'s texture are on their way to the card.
pub(crate) fn sent(screen: usize) {
    with(screen, |g| g.sent = true);
}

/// Every view shows the newest texture that can be shown.
pub(crate) fn switched() {
    for g in lock(&GLOWS).iter_mut().filter(|g| g.sent) {
        g.past.extend(g.before.take().map(|b| (b, Instant::now())));
    }
}

impl Glow {
    /// The texture to show.
    fn shown(&self) -> Option<&Arc<Hosted>> {
        self.before.as_ref().filter(|_| !self.sent).or(self.made.as_ref()?.as_ref())
    }
}

/// Which texture that is, as a number.
pub(crate) fn now(screen: usize) -> usize {
    use windows::core::Interface;
    with(screen, |g| g.shown().and_then(|h| Some(h.made()?.as_raw() as usize)).unwrap_or(0))
}

fn create(side: u32) -> Option<Arc<Hosted>> {
    let host = crate::host::host()?;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(side),
        Height: side,
        DepthOrArraySize: 1,
        MipLevels: side.ilog2() as u16 + 1,
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation; the state is the one a texture never drained
    // is taken to be in (`Host::mips_send`). Its memory is zeroed.
    unsafe {
        host.device
            .CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut made,
            )
            .ok()?;
    }
    Some(Hosted::own(desc, made?))
}

/// The texture to view in place of `screen`'s, and how, for the title's view
/// `of` it: a view of the whole as sRGB, else none.
pub(crate) fn of(screen: usize, of: &D3D12_SHADER_RESOURCE_VIEW_DESC) -> Option<(ID3D12Resource, D3D12_SHADER_RESOURCE_VIEW_DESC)> {
    if of.Format != DXGI_FORMAT_BC1_UNORM_SRGB || of.ViewDimension != D3D12_SRV_DIMENSION_TEXTURE2D {
        return None;
    }
    let hosted = with(screen, |g| g.shown().cloned())?;
    let texture = hosted.made()?.clone();
    let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: of.Shader4ComponentMapping,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV { MipLevels: hosted.desc().MipLevels.into(), ..Default::default() },
        },
    };
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| tracing::info!(car = SCREENS[screen].name, "dash screen: the car shows the brighter screen"));
    VIEWED.store(true, Ordering::Release);
    Some((texture, view))
}

/// Whether there are any.
pub(super) fn waits() -> bool {
    WAITING.load(Ordering::Acquire) != 0
}

/// The copies due, for the submission about to go.
pub(super) fn patches() -> Vec<Op> {
    if WAITING.swap(0, Ordering::Acquire) == 0 {
        return Vec::new();
    }
    let take = |g: &mut Glow| {
        g.unsent.clear();
        g.ground.drain(..).chain(g.pictures.drain(..)).collect::<Vec<_>>()
    };
    lock(&GLOWS).iter_mut().flat_map(take).collect()
}

/// Whether every texture with a screen seen is shown by one of ours: the
/// title's own is not looked at then.
pub(super) fn serves() -> bool {
    on() && VIEWED.load(Ordering::Acquire) && lock(&GLOWS).iter().all(|g| !matches!(g.made, Some(None)))
}

/// A view of a texture of ours was made.
static VIEWED: AtomicBool = AtomicBool::new(false);

/// Tiles of a texture that changed: [`TILE`] texels wide on level 0, by their
/// place in it.
type Tiles = BTreeSet<(usize, usize)>;
const TILE: usize = 64;

/// A screen's picture as it was drawn last.
struct Kept {
    part: [usize; 4],
    percent: u32,
    /// The program's picture the card is, if it is one texel by texel.
    shows: Option<u64>,
    card: Card,
    /// What each value of the card is on the texture.
    light: Values,
    /// Per level its place there, and its texels: none on level 0, whose the
    /// card has ([`Kept::line`]).
    levels: Vec<([usize; 4], Light)>,
}

/// What a picture's value 0 to 255 is in linear light, at a brightness: as a
/// number, and as the half float of it.
struct Values {
    linear: [f32; 256],
    half: [u16; 256],
}

impl Values {
    fn at(percent: u32) -> Self {
        let linear: [f32; 256] = std::array::from_fn(|v| linear(v as f32 / 255.0) * percent as f32 / 100.0);
        Self { linear, half: linear.map(half) }
    }
}

/// Per texture, per part. (For the one thread that draws.)
static KEPT: Mutex<Vec<Vec<Kept>>> = Mutex::new(Vec::new());

/// Brings the textures up to what the screens show, at `percent` brightness.
/// On the thread that reads the game.
pub(super) fn show(scene: &Scene, apps: &Apps, percent: u32) {
    let larger = super::larger::are();
    for screen in textures() {
        let car = shown(screen);
        let s = &SCREENS[car];
        let looks: [Look; DISPLAYS] = std::array::from_fn(|n| scene.look(car, n));
        renew(screen);
        let due = with(screen, |g| {
            let hosted = g.made.clone().flatten()?;
            // Another car's screens are elsewhere on it: all of the title's under them again.
            if std::mem::replace(&mut g.of, car + 1) != car + 1 {
                (g.filled, g.drew) = (0, None);
                g.sources.clear();
            }
            let new = g.levels.len() != g.filled;
            (new || g.drew != Some((looks, percent, larger))).then(|| {
                let displays = super::displays_now(car);
                // The title's own is there again.
                let mut gone: Vec<[u32; 4]> = displays
                    .iter()
                    .filter(|d| d.titles && looks[d.number].is_none() && g.drew.is_some_and(|was| was.0[d.number].is_some()))
                    .map(|d| d.part)
                    .collect();
                // And what a picture of another size had and this one has not.
                if g.drew.is_some_and(|was| (was.2 ^ larger) & 1 << car != 0) {
                    gone.extend(super::larger::left(car));
                }
                let levels = (new || !gone.is_empty()).then(|| g.levels.clone());
                (hosted, levels, new, gone, g.sources.clone(), g.unsent.clone())
            })
        });
        let Some((hosted, levels, new, gone, mut sources, unsent)) = due else { continue };
        let began = Instant::now();
        let displays = super::displays_now(car);
        let whole = hosted.desc().Width as u32;
        // (On whole texels: `times_now`.)
        let on = |part: [u32; 4]| part.map(|v| v * (whole / 256) / (s.side / 256));
        // As wide as by itself, and that a power of two times the title's.
        let doubled = whole == s.side * s.times && s.times.is_power_of_two();
        let ground = levels.as_ref().map(|l| {
            let mut ops = Vec::new();
            if !doubled {
                refill(&hosted, l, &mut sources, &mut ops)?;
            } else if new {
                ops = fill(&hosted, whole, l)?;
            }
            let gone: Vec<[u32; 4]> = gone.iter().map(|part| on(*part)).collect();
            if !doubled {
                for part in &gone {
                    put_back(&hosted, l, *part, &mut ops)?;
                }
            } else if !new && !gone.is_empty() {
                // (From the same levels as `fill` puts there, to the last bit.)
                for (level, light) in lights(whole, hosted.desc().MipLevels.into(), l)?.iter().enumerate() {
                    for part in &gone {
                        put_part(&hosted, level as u32, light, *part, &mut ops)?;
                    }
                }
            }
            Some(ops)
        });
        let places: Vec<Place> = displays
            .iter()
            .filter(|d| !d.titles || looks[d.number].is_some())
            .map(|d| Place { part: on(d.part).map(|v| v as usize), look: looks[d.number], app: apps[d.number] })
            .collect();
        let mut kept = lock(&KEPT);
        if kept.len() <= screen {
            kept.resize_with(SCREENS.len(), Vec::new);
        }
        let kept = &mut kept[screen];
        // (The title's levels go under the pictures anew.)
        if new {
            kept.clear();
        }
        let mut tiles = unsent;
        tiles.extend(redraw(kept, &places, percent));
        let pictures = send(&hosted, whole, kept, &tiles);
        let (Some((pictures, bytes)), false) = (pictures, matches!(ground, Some(None))) else {
            // Whole, the next time.
            kept.clear();
            with(screen, |g| g.sources.clear());
            continue;
        };
        cost::spent(cost::Step::Drawn, began, bytes);
        with(screen, |g| {
            if let Some(Some(ground)) = ground {
                g.ground.extend(ground);
                if new {
                    g.filled = levels.map_or(0, |l| l.len());
                }
                g.sources = sources;
            }
            g.pictures = pictures;
            g.unsent = tiles;
            g.drew = Some((looks, percent, larger));
        });
        WAITING.fetch_add(1, Ordering::Release);
    }
    cost::say();
}

/// The level of the title's `wide` texels and more, but the least such, or the
/// largest there is.
fn source(levels: &[(u32, Vec<u8>)], wide: u32) -> Option<&(u32, Vec<u8>)> {
    levels.iter().filter(|l| l.0 >= wide).min_by_key(|l| l.0).or_else(|| levels.iter().max_by_key(|l| l.0))
}

/// The copies that put the title's levels on a texture not twice, four times
/// ... as wide: on the levels whose nearest level of the title's (`sources`)
/// is another now.
fn refill(hosted: &Arc<Hosted>, levels: &[(u32, Vec<u8>)], sources: &mut Vec<u32>, ops: &mut Vec<Op>) -> Option<()> {
    let count = usize::from(hosted.desc().MipLevels);
    sources.resize(count, 0);
    for (level, was) in sources.iter_mut().enumerate() {
        let wide = (hosted.desc().Width as u32 >> level).max(1);
        let (side, blocks) = source(levels, wide)?;
        if std::mem::replace(was, *side) != *side {
            piece(hosted, level as u32, &decoded(*side, blocks), [0, 0, wide, wide], ops)?;
        }
    }
    Some(())
}

/// The copies that put the title's levels back where a picture was: `part` of
/// level 0, and of each other level all that lies in it or on its edge.
fn put_back(hosted: &Arc<Hosted>, levels: &[(u32, Vec<u8>)], part: [u32; 4], ops: &mut Vec<Op>) -> Option<()> {
    for level in 0..u32::from(hosted.desc().MipLevels) {
        let wide = (hosted.desc().Width as u32 >> level).max(1);
        let (side, blocks) = source(levels, wide)?;
        let to = |v: u32| v.div_ceil(1 << level).min(wide);
        let part = [part[0] >> level, part[1] >> level, to(part[2]), to(part[3])];
        if part[0] < part[2] && part[1] < part[3] {
            piece(hosted, level, &decoded(*side, blocks), part, ops)?;
        }
    }
    Some(())
}

/// The copies that put `part` of `from`, a whole level, on a level at another
/// size.
fn piece(hosted: &Arc<Hosted>, level: u32, from: &Light, part: [u32; 4], ops: &mut Vec<Op>) -> Option<()> {
    let whole = (hosted.desc().Width as u32 >> level).max(1) as usize;
    let part = part.map(|v| v as usize);
    let wide = part[2] - part[0];
    let rows = (STRIP / 8 / wide).max(1);
    for y in (part[1]..part[3]).step_by(rows) {
        let texels: Vec<Texel> = at_size(from, whole, [part[0], y, part[2], (y + rows).min(part[3])]).iter().map(|t| t.map(half)).collect();
        ops.push(copy(hosted, level, [part[0] as u32, y as u32], wide, &texels)?);
    }
    Some(())
}

/// `part` of `l`, a whole level, made `whole` texels wide: each the mean of what
/// is around its place, weighted by nearness, as [`resize`] has it.
fn at_size(l: &Light, whole: usize, part: [usize; 4]) -> Vec<[f32; 4]> {
    let ratio = l.wide as f32 / whole as f32;
    let reach = ratio.max(1.0);
    let weights = |range: std::ops::Range<usize>| -> Vec<(usize, Vec<f32>)> {
        range
            .map(|i| {
                let middle = (i as f32 + 0.5) * ratio;
                let first = (middle - reach).floor().max(0.0) as usize;
                let last = ((middle + reach).ceil() as usize).min(l.wide);
                let w: Vec<f32> = (first..last).map(|k| (1.0 - (k as f32 + 0.5 - middle).abs() / reach).max(0.0)).collect();
                let sum: f32 = w.iter().sum();
                (first, w.into_iter().map(|w| w / sum).collect())
            })
            .collect()
    };
    let (across, down) = (weights(part[0]..part[2]), weights(part[1]..part[3]));
    let mut out = Vec::with_capacity(across.len() * down.len());
    let mut row = vec![[0f32; 4]; l.wide];
    for (first, w) in &down {
        row.fill([0.0; 4]);
        for (n, w) in w.iter().enumerate() {
            for (to, t) in row.iter_mut().zip(&l.texels[(first + n) * l.wide..][..l.wide]) {
                (0..4).for_each(|k| to[k] += t[k] * w);
            }
        }
        out.extend(across.iter().map(|(first, w)| {
            let mut sum = [0f32; 4];
            for (t, w) in row[*first..].iter().zip(w) {
                (0..4).for_each(|k| sum[k] += t[k] * w);
            }
            sum
        }));
    }
    out
}

/// The copies that put the title's levels on the texture, `whole` texels wide:
/// a power of two times theirs.
fn fill(hosted: &Arc<Hosted>, whole: u32, levels: &[(u32, Vec<u8>)]) -> Option<Vec<Op>> {
    let mut ops = Vec::new();
    for (level, light) in lights(whole, hosted.desc().MipLevels.into(), levels)?.iter().enumerate() {
        put_part(hosted, level as u32, light, [0, 0, whole, whole], &mut ops)?;
    }
    Some(ops)
}

/// The copies that put the part of `light`, all of `level`, that `part` of
/// level 0 lies in or on the edge of.
fn put_part(hosted: &Arc<Hosted>, level: u32, light: &Light, part: [u32; 4], ops: &mut Vec<Op>) -> Option<()> {
    let to = |v: u32| (v.div_ceil(1 << level) as usize).min(light.wide);
    let [x0, y0, x1, y1] = [(part[0] >> level) as usize, (part[1] >> level) as usize, to(part[2]), to(part[3])];
    if x0 >= x1 || y0 >= y1 {
        return Some(());
    }
    let rows = (STRIP / 8 / (x1 - x0)).max(1);
    for y in (y0..y1).step_by(rows) {
        let texels: Vec<Texel> =
            (y..(y + rows).min(y1)).flat_map(|y| &light.texels[y * light.wide..][x0..x1]).map(|t| t.map(half)).collect();
        ops.push(copy(hosted, level, [x0 as u32, y as u32], x1 - x0, &texels)?);
    }
    Some(())
}

/// The title's levels as each of the `count` of a texture `whole` texels wide,
/// a power of two times theirs.
fn lights(whole: u32, count: u32, levels: &[(u32, Vec<u8>)]) -> Option<Vec<Light>> {
    let best = levels.iter().max_by_key(|l| l.0)?;
    let mut first = decoded(best.0, &best.1);
    while (first.wide as u32) < whole / 2 {
        first = larger(&first);
    }
    let mut all = vec![larger(&first), first];
    for level in 2..count {
        let wide = whole >> level;
        let last = &all[level as usize - 1];
        all.push(match levels.iter().find(|l| l.0 == wide) {
            Some((_, blocks)) => decoded(wide, blocks),
            None => smaller(last, [0, 0, last.wide, last.wide]).0,
        });
    }
    all.truncate(count as usize);
    Some(all)
}

/// What a part of the texture is to show.
struct Place<'a> {
    /// In texels of the texture.
    part: [usize; 4],
    look: Look,
    app: Option<&'a App>,
}

/// Brings what is kept of the pictures up to `places`: the tiles that changed.
fn redraw(kept: &mut Vec<Kept>, places: &[Place], percent: u32) -> Tiles {
    let mut tiles = Tiles::new();
    for (n, &Place { part, look, app }) in places.iter().enumerate() {
        let size = ((part[2] - part[0]) as u32, (part[3] - part[1]) as u32);
        let plain = match (look, app) {
            (Some(Shown::App(of, None)), Some(app)) if app.number == of && fits(app, size) => Some(app),
            _ => None,
        };
        let shows = plain.map(|a| a.number);
        if let (Some(k), Some(app)) = (kept.get_mut(n).filter(|k| k.part == part && k.percent == percent), plain)
            && let Some(changes) = k.shows.and_then(|was| app.since(was))
        {
            // What changed is known: only that is looked at.
            let mut new = Tiles::new();
            for [x0, y0, x1, y1] in changes.map(|r| r.map(|v| v as usize)) {
                let [x0, y0, x1, y1] = put(&mut k.card, app, [x0, y0, x1, y1]);
                let (tx, ty) = ((part[0] + x0) / TILE..(part[0] + x1).div_ceil(TILE), (part[1] + y0) / TILE..(part[1] + y1).div_ceil(TILE));
                new.extend(ty.flat_map(|y| tx.clone().map(move |x| (y, x))));
            }
            k.light(&new);
            k.shows = shows;
            tiles.extend(new);
            continue;
        }
        let card = card(size.0, size.1, look, app);
        match kept.get_mut(n).filter(|k| k.part == part && k.percent == percent) {
            Some(k) => {
                let new = differ(&k.card, &card, part);
                k.card = card;
                k.shows = shows;
                k.light(&new);
                tiles.extend(new);
            }
            None => {
                let light = Values::at(percent);
                let mut levels: Vec<_> = pictures(&card, part, &light.linear)
                    .into_iter()
                    .map(|(_, at, l)| ([at[0], at[1], at[0] + l.wide, at[1] + l.texels.len() / l.wide], l))
                    .collect();
                levels[0].1.texels = Vec::new();
                kept.truncate(n);
                kept.push(Kept { part, percent, shows, card, light, levels });
                tiles.extend((part[1] / TILE..part[3].div_ceil(TILE)).flat_map(|y| (part[0] / TILE..part[2].div_ceil(TILE)).map(move |x| (y, x))));
            }
        }
    }
    kept.truncate(places.len());
    tiles
}

/// Whether [`put`] can put it on a card of this size: one as large or larger,
/// but for the texel that sizes are rounded by.
fn fits(app: &App, (wide, high): (u32, u32)) -> bool {
    app.wide != 0 && app.high != 0 && app.rgba.len() >= app.wide as usize * app.high as usize * 4 && app.wide <= wide + 1 && app.high <= high + 1
}

/// Puts `rect` of the program's picture on a card as large or larger: where
/// the card changed. Between two pixels it is as a sampler shows it.
fn put(card: &mut Card, app: &App, rect: [usize; 4]) -> [usize; 4] {
    let (wide, high) = (app.wide as usize, app.high as usize);
    let across = card.wide as usize;
    let pixel = across / wide;
    if (wide * pixel, high * pixel) != (across, card.high as usize) {
        return stretch(card, app, rect);
    }
    let [x0, y0, x1, y1] = rect;
    if pixel == 1 {
        for y in y0..y1 {
            let row = (y * across + x0)..(y * across + x1);
            let from = app.rgba[row.start * 4..row.end * 4].as_chunks::<4>().0;
            card.texels[row].iter_mut().zip(from).for_each(|(to, p)| *to = [p[0], p[1], p[2]]);
        }
        return rect;
    }
    // (The pixels beside them show there too.)
    let near = |v: usize, most: usize| -> [(usize, u32); 2] {
        // Its middle, in 2 * `pixel`ths of a pixel, from that of pixel 0.
        let at = (2 * (v % pixel) + 1 + pixel) as u32;
        let (first, over) = if at >= 2 * pixel as u32 { (v / pixel, at - 2 * pixel as u32) } else { ((v / pixel).wrapping_sub(1), at) };
        let whole = 2 * pixel as u32;
        [(if first == usize::MAX { 0 } else { first }, whole - over), (first.wrapping_add(1).min(most - 1), over)]
    };
    let to = [x0.saturating_sub(1) * pixel, y0.saturating_sub(1) * pixel, (x1 + 1).min(wide) * pixel, (y1 + 1).min(high) * pixel];
    let columns: Vec<_> = (to[0]..to[2]).map(|x| near(x, wide)).collect();
    let whole = 4 * (pixel * pixel) as u32;
    for y in to[1]..to[3] {
        let [(a, up), (b, down)] = near(y, high);
        let row = |y: usize| app.rgba[y * wide * 4..][..wide * 4].as_chunks::<4>().0;
        let (a, b) = (row(a), row(b));
        for (t, [(l, left), (r, right)]) in card.texels[y * across + to[0]..].iter_mut().zip(&columns) {
            *t = std::array::from_fn(|k| {
                let p = |row: &[[u8; 4]]| u32::from(row[*l][k]) * left + u32::from(row[*r][k]) * right;
                ((p(a) * up + p(b) * down + whole / 2) / whole) as u8
            });
        }
    }
    to
}

/// [`put`] at a size that is not a whole number of times the picture's.
fn stretch(card: &mut Card, app: &App, [x0, y0, x1, y1]: [usize; 4]) -> [usize; 4] {
    let (wide, high) = (app.wide as usize, app.high as usize);
    let (across, down) = (card.wide as usize, card.high as usize);
    const WHOLE: u32 = 256;
    // The two pixels a texel is between, and how much of the second it is.
    let near = |v: usize, from: usize, to: usize| -> (usize, usize, u32) {
        // From the middle of pixel 0, in 2 * `to`ths of a pixel.
        let at = ((2 * v + 1) * from).saturating_sub(to);
        let first = (at / (2 * to)).min(from - 1);
        (first, (first + 1).min(from - 1), (at % (2 * to)) as u32 * WHOLE / (2 * to) as u32)
    };
    // (The pixels beside them show there too.)
    let reach = |a: usize, b: usize, from: usize, to: usize| (a.saturating_sub(1) * to / from, ((b + 1) * to).div_ceil(from).min(to));
    let ((u0, u1), (v0, v1)) = (reach(x0, x1, wide, across), reach(y0, y1, high, down));
    let columns: Vec<_> = (u0..u1).map(|x| near(x, wide, across)).collect();
    let row = |y: usize| app.rgba[y * wide * 4..][..wide * 4].as_chunks::<4>().0;
    for y in v0..v1 {
        let (a, b, lower) = near(y, high, down);
        let (a, b, upper) = (row(a), row(b), WHOLE - lower);
        for (t, &(l, r, right)) in card.texels[y * across + u0..].iter_mut().zip(&columns) {
            let (al, ar, bl, br, left) = (a[l], a[r], b[l], b[r], WHOLE - right);
            *t = std::array::from_fn(|k| {
                let mix = |l: u8, r: u8| u32::from(l) * left + u32::from(r) * right;
                ((mix(al[k], ar[k]) * upper + mix(bl[k], br[k]) * lower + WHOLE * WHOLE / 2) / (WHOLE * WHOLE)) as u8
            });
        }
    }
    [u0, v0, u1, v1]
}

/// The tiles in which the two cards of one part differ.
fn differ(a: &Card, b: &Card, part: [usize; 4]) -> Tiles {
    let mut tiles = Tiles::new();
    let wide = b.wide as usize;
    for (y, (p, q)) in a.texels.chunks_exact(wide).zip(b.texels.chunks_exact(wide)).enumerate() {
        if p == q {
            continue;
        }
        for x in part[0] / TILE..part[2].div_ceil(TILE) {
            let (from, to) = ((x * TILE).max(part[0]) - part[0], ((x + 1) * TILE).min(part[2]) - part[0]);
            if p[from..to] != q[from..to] {
                tiles.insert(((part[1] + y) / TILE, x));
            }
        }
    }
    tiles
}

/// The texels of a level that any of `tiles` tiles across from the first is in,
/// of those its place `at` has.
fn within(at: [usize; 4], (y, x): (usize, usize), tiles: usize, level: usize) -> Option<[usize; 4]> {
    let r = [
        (x * TILE >> level).max(at[0]),
        (y * TILE >> level).max(at[1]),
        ((x + tiles) * TILE).div_ceil(1 << level).min(at[2]),
        ((y + 1) * TILE).div_ceil(1 << level).min(at[3]),
    ];
    (r[0] < r[2] && r[1] < r[3]).then_some(r)
}

impl Kept {
    /// Lights `tiles` anew from the card, on every level: each from the whole
    /// one above it.
    fn light(&mut self, tiles: &Tiles) {
        let (light, card) = (&self.light.linear, &self.card);
        let four = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| {
            let v: [f32; 3] = std::array::from_fn(|k| (a[k] + b[k] + c[k] + d[k]) / 4.0);
            [v[0], v[1], v[2], 1.0]
        };
        let lit = |c: &[u8; 3]| c.map(|v| light[v as usize]);
        for level in 1..self.levels.len() {
            let (above, rest) = self.levels.split_at_mut(level);
            let (at, l) = &mut rest[0];
            for [x0, y0, x1, y1] in tiles.iter().filter_map(|&t| within(*at, t, 1, level)) {
            for y in y0..y1 {
                let to = &mut l.texels[(y - at[1]) * l.wide + x0 - at[0]..][..x1 - x0];
                let (from, m) = &above[level - 1];
                if level == 1 {
                    let row = |y: usize| &card.texels[(y - from[1]) * card.wide as usize + 2 * x0 - from[0]..][..2 * (x1 - x0)];
                    let (a, b) = (row(2 * y), row(2 * y + 1));
                    for (to, (a, b)) in to.iter_mut().zip(a.as_chunks::<2>().0.iter().zip(b.as_chunks::<2>().0)) {
                        *to = four(lit(&a[0]), lit(&a[1]), lit(&b[0]), lit(&b[1]));
                    }
                    continue;
                }
                let row = |y: usize| &m.texels[(y - from[1]) * m.wide + 2 * x0 - from[0]..][..2 * (x1 - x0)];
                let (a, b) = (row(2 * y), row(2 * y + 1));
                for (to, (a, b)) in to.iter_mut().zip(a.as_chunks::<2>().0.iter().zip(b.as_chunks::<2>().0)) {
                    *to = std::array::from_fn(|k| (a[0][k] + a[1][k] + b[0][k] + b[1][k]) / 4.0);
                }
            }
            }
        }
    }

    /// Row `y` of a level from `x0` to `x1`, places in the level, as the
    /// texture holds it.
    fn line(&self, level: usize, y: usize, [x0, x1]: [usize; 2], line: &mut Vec<Texel>) {
        const ONE: u16 = 0x3c00;
        let (at, l) = &self.levels[level];
        let from = (y - at[1]) * l.wide + x0 - at[0];
        line.clear();
        if level == 0 {
            let half = &self.light.half;
            line.extend(self.card.texels[from..][..x1 - x0].iter().map(|c| [half[c[0] as usize], half[c[1] as usize], half[c[2] as usize], ONE]));
        } else {
            line.extend(l.texels[from..][..x1 - x0].iter().map(|t| t.map(half)));
        }
    }
}

/// The copy that puts `tiles` of the pictures kept on the texture, and its
/// bytes.
fn send(hosted: &Arc<Hosted>, whole: u32, kept: &[Kept], tiles: &Tiles) -> Option<(Vec<Op>, u64)> {
    // Tiles beside each other go as one.
    let mut runs: Vec<((usize, usize), usize)> = Vec::new();
    for &(y, x) in tiles {
        match runs.last_mut() {
            Some((from, n)) if (from.0, from.1 + *n) == (y, x) => *n += 1,
            _ => runs.push(((y, x), 1)),
        }
    }
    let mut total = 0;
    let mut pieces = Vec::new();
    for k in kept {
        for (level, (at, _)) in k.levels.iter().enumerate().take_while(|(m, _)| whole >> m >= LEAST) {
            for r in runs.iter().filter_map(|&(tile, n)| within(*at, tile, n, level)) {
                let pitch = ((r[2] - r[0]) * 8).next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT as usize);
                pieces.push((level as u32, k, r, total, pitch));
                total = (total + pitch * (r[3] - r[1])).next_multiple_of(512);
            }
        }
    }
    if pieces.is_empty() {
        return Some((Vec::new(), 0));
    }
    let (buffer, offset, data) = crate::texevents::upload_memory(total as u64)?;
    let mut line: Vec<Texel> = Vec::new();
    let mut copies = Vec::with_capacity(pieces.len());
    for (level, k, r, from, pitch) in pieces {
        for y in r[1]..r[3] {
            k.line(level as usize, y, [r[0], r[2]], &mut line);
            // SAFETY: `total` bytes are ours to write from `data`, and this
            // row ends within them.
            unsafe { std::ptr::copy_nonoverlapping(line.as_ptr().cast::<u8>(), data.add(from + (y - r[1]) * pitch), line.len() * 8) };
        }
        let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: offset + from as u64,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                Width: (r[2] - r[0]) as u32,
                Height: (r[3] - r[1]) as u32,
                Depth: 1,
                RowPitch: pitch as u32,
            },
        };
        copies.push((level, footprint, [r[0] as u32, r[1] as u32]));
    }
    Some((vec![Op::Patch { into: hosted.clone(), buffer, copies }], total as u64))
}

/// What a screen shows, `wide` x `high`.
fn card(wide: u32, high: u32, look: Look, app: Option<&App>) -> Card {
    match (look, app) {
        (Some(Shown::Clock(minutes, day, bar)), _) => {
            let mut c = clock(wide, high, minutes, day);
            slide(&mut c, bar);
            c
        }
        (Some(Shown::App(of, at)), Some(app)) if app.number == of => {
            let mut c = if (app.wide, app.high) != (wide, high) && fits(app, (wide, high)) {
                let mut c = Card::new(wide, high, BLACK);
                put(&mut c, app, [0, 0, app.wide as usize, app.high as usize]);
                c
            } else {
                Card { wide, high, texels: resize(&app.rgba, (app.wide, app.high), (wide, high)) }
            };
            if let Some(at) = at {
                point(&mut c, at);
            }
            c
        }
        _ => Card::new(wide, high, BLACK),
    }
}

/// The card on each level, its texels' place in it from level 0's `part`:
/// only those wholly inside.
fn pictures(card: &Card, part: [usize; 4], light: &[f32; 256]) -> Vec<(u32, [usize; 2], Light)> {
    let whole = card.texels.iter().map(|c| [light[c[0] as usize], light[c[1] as usize], light[c[2] as usize], 1.0]).collect();
    let mut out = vec![(0, [part[0], part[1]], Light { wide: card.wide as usize, texels: whole })];
    let mut at = part;
    loop {
        let (level, _, last) = &out[out.len() - 1];
        let (next, inside) = smaller(last, at);
        if inside[2] <= inside[0] || inside[3] <= inside[1] {
            return out;
        }
        out.push((level + 1, [inside[0], inside[1]], next));
        at = inside;
    }
}

/// The next level of `l`, which is the part `at` of its own: the texels all
/// of whose four are in it, and where they are.
fn smaller(l: &Light, at: [usize; 4]) -> (Light, [usize; 4]) {
    let to = [at[0].div_ceil(2), at[1].div_ceil(2), at[2] / 2, at[3] / 2];
    let wide = to[2].saturating_sub(to[0]);
    let mut texels = Vec::with_capacity(wide * to[3].saturating_sub(to[1]));
    for y in to[1]..to[3].max(to[1]) {
        let row = |y: usize| &l.texels[(y - at[1]) * l.wide..][..l.wide];
        let (a, b) = (row(2 * y), row(2 * y + 1));
        for x in to[0]..to[2].max(to[0]) {
            let x = 2 * x - at[0];
            texels.push(std::array::from_fn(|k| (a[x][k] + a[x + 1][k] + b[x][k] + b[x + 1][k]) / 4.0));
        }
    }
    (Light { wide, texels }, to)
}

/// `l`, a whole level, twice as wide: as a sampler shows it between its
/// texels.
fn larger(l: &Light) -> Light {
    let n = l.wide;
    let mut texels = Vec::with_capacity(4 * n * n);
    let near = |v: usize| (v / 2, if v % 2 == 1 { (v / 2 + 1).min(n - 1) } else { (v / 2).saturating_sub(1) });
    for y in 0..2 * n {
        let (a, b) = near(y);
        for x in 0..2 * n {
            let (c, d) = near(x);
            let (p, q, r, s) = (l.texels[a * n + c], l.texels[a * n + d], l.texels[b * n + c], l.texels[b * n + d]);
            texels.push(std::array::from_fn(|k| (9.0 * p[k] + 3.0 * (q[k] + r[k]) + s[k]) / 16.0));
        }
    }
    Light { wide: 2 * n, texels }
}

/// A BC1 level `side` texels wide as an sRGB view of it reads.
fn decoded(side: u32, blocks: &[u8]) -> Light {
    let wide = side as usize;
    let mut texels = vec![[0.0; 4]; wide * wide];
    for (i, block) in blocks.chunks_exact(8).enumerate() {
        let (a, b) = (u16::from_le_bytes([block[0], block[1]]), u16::from_le_bytes([block[2], block[3]]));
        let bits = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
        let end = |v: u16| [f32::from(v >> 11) / 31.0, f32::from(v >> 5 & 63) / 63.0, f32::from(v & 31) / 31.0];
        let (p, q) = (end(a), end(b));
        let mix = |t: f32| -> [f32; 4] {
            std::array::from_fn(|k| if k == 3 { 1.0 } else { linear(p[k] + (q[k] - p[k]) * t) })
        };
        let palette = if a > b { [mix(0.0), mix(1.0), mix(1.0 / 3.0), mix(2.0 / 3.0)] } else { [mix(0.0), mix(1.0), mix(0.5), [0.0; 4]] };
        let (bx, by) = (i % (wide / 4) * 4, i / (wide / 4) * 4);
        for n in 0..16 {
            texels[(by + n / 4) * wide + bx + n % 4] = palette[(bits >> (2 * n) & 3) as usize];
        }
    }
    Light { wide, texels }
}

fn linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// The nearest half float of a number from 0 to 65504.
fn half(v: f32) -> u16 {
    const LEAST_WHOLE: f32 = 6.103_515_6e-5;
    if v < LEAST_WHOLE {
        // (Of 2^-24ths.)
        return (v.max(0.0) * 16_777_216.0 + 0.5) as u16;
    }
    ((v.min(65504.0).to_bits() - (112 << 23) + (1 << 12)) >> 13) as u16
}

/// The copy of `texels`, rows of `wide`, to `at` on a level.
fn copy(hosted: &Arc<Hosted>, level: u32, at: [u32; 2], wide: usize, texels: &[Texel]) -> Option<Op> {
    let (high, row) = (texels.len() / wide, wide * 8);
    let pitch = row.next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT as usize);
    let (buffer, offset, data) = crate::texevents::upload_memory((pitch * high) as u64)?;
    for (y, from) in texels.chunks_exact(wide).enumerate() {
        // SAFETY: `pitch * high` bytes are ours to write from `data`.
        unsafe { std::ptr::copy_nonoverlapping(from.as_ptr().cast::<u8>(), data.add(y * pitch), row) };
    }
    let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
        Offset: offset,
        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            Width: wide as u32,
            Height: high as u32,
            Depth: 1,
            RowPitch: pitch as u32,
        },
    };
    Some(Op::Patch { into: hosted.clone(), buffer, copies: vec![(level, footprint, at)] })
}

