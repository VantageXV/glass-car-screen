//! What [`crate::d3d`] needs of the listed cars' textures. Only this file is
//! not LarpMoreBetter's here.

use super::*;

/// The most a texture may be off by the look the card takes at it.
const LOOSE: f32 = 6.0;

/// Which screens' texture the means of a 32x32 grid are of, and how far off
/// they are from it; else none, and the least they are off. `cell`: by row and
/// column.
pub(crate) fn known(cell: impl Fn(usize, usize) -> f32) -> (Option<usize>, f32) {
    let off_from = |texture: usize, grid: &[[u8; CELLS]; CELLS]| {
        let of = || SCREENS.iter().filter(|s| s.texture == texture);
        let (mut sum, mut cells) = (0.0, 0);
        for (y, line) in grid.iter().enumerate() {
            for (x, &known) in line.iter().enumerate() {
                // (Where a picture of ours may be already does not count.)
                let own = |d: &Display| {
                    let [x0, y0, x1, y1] = d.part.map(|v| v as usize);
                    !d.titles && x * 32 < x1 && x * 32 + 32 > x0 && y * 32 < y1 && y * 32 + 32 > y0
                };
                if !of().flat_map(|s| s.displays.iter().chain(s.larger.iter().flat_map(|l| l.displays))).any(own) {
                    sum += (cell(y, x) - f32::from(known)).abs();
                    cells += 1;
                }
            }
        }
        sum / cells as f32
    };
    let off = |t: usize| SCREENS[t].small_grid.map_or(f32::MAX, |g| off_from(t, g)).min(off_from(t, &SCREENS[t].grid));
    let nearest = textures().map(|t| (t, off(t))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, f32::MAX));
    (Some(nearest.0).filter(|_| nearest.1 <= LOOSE), nearest.1)
}

pub(crate) fn name_of(screen: usize) -> &'static str {
    SCREENS[screen].name
}

/// How many cars are listed.
pub(crate) fn count() -> usize {
    SCREENS.len()
}
