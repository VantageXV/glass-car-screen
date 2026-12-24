//! The page films itself and sends its pictures here as they are, in I420 or NV12: brightness for every point, colour
//! for every four. That spares the JPEG that the browser's own screencast makes of each picture, and its unpacking.

/// Four little-endian numbers go before each picture: width, height, 1 for NV12, 1 for the older colours (BT.601).
pub const HEAD: usize = 16;

pub struct Film<'a> {
    pub width: u32,
    pub height: u32,
    old_colours: bool,
    luma: &'a [u8],
    chroma: Chroma<'a>,
}

#[derive(Clone, Copy)]
enum Chroma<'a> {
    Apart(&'a [u8], &'a [u8]),
    Pairs(&'a [u8]),
}

impl<'a> Film<'a> {
    pub fn read(b: &'a [u8]) -> Option<Self> {
        let n = |i: usize| b.get(i * 4..i * 4 + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let (width, height, pairs, old_colours) = (n(0)?, n(1)?, n(2)? == 1, n(3)? == 1);
        if !(2..=4096).contains(&width) || !(2..=4096).contains(&height) {
            return None;
        }
        let (w, h) = (width as usize, height as usize);
        let quarter = w.div_ceil(2) * h.div_ceil(2);
        let b = &b[HEAD..];
        if b.len() != w * h + 2 * quarter {
            return None;
        }
        let (luma, rest) = b.split_at(w * h);
        let chroma = if pairs { Chroma::Pairs(rest) } else { Chroma::Apart(&rest[..quarter], &rest[quarter..]) };
        Some(Self { width, height, old_colours, luma, chroma })
    }

    /// The picture as RGBA. Rows that are the same as in `old`, a film and what came of it, are taken from there.
    pub fn rgba(&self, old: Option<(&Film, &[u8])>) -> Vec<u8> {
        let (w, h) = (self.width as usize, self.height as usize);
        let old = old.filter(|(f, p)| (f.width, f.height, f.old_colours) == (self.width, self.height, self.old_colours) && p.len() == w * h * 4);
        let half = h.div_ceil(2);
        let same: Vec<bool> = match old {
            Some((f, _)) => (0..half).map(|y| self.colours(y) == f.colours(y)).collect(),
            None => vec![false; half],
        };
        let mut out = Vec::with_capacity(w * h * 4);
        let (mut u, mut v) = (vec![0; w], vec![0; w]);
        for y in 0..h {
            let near = y / 2;
            // The colour of a row is three parts of its own and one part of the next one's.
            let far = if y % 2 == 0 { near.saturating_sub(1) } else { (near + 1).min(half - 1) };
            let luma = &self.luma[y * w..][..w];
            if let Some((f, p)) = old
                && same[near]
                && same[far]
                && luma == &f.luma[y * w..][..w]
            {
                out.extend_from_slice(&p[y * w * 4..][..w * 4]);
                continue;
            }
            self.row(y, near, far, &mut u, &mut v, &mut out);
        }
        out
    }

    fn row(&self, y: usize, near: usize, far: usize, u: &mut [i32], v: &mut [i32], out: &mut Vec<u8>) {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            #[target_feature(enable = "avx2")]
            fn wide(f: &Film, y: usize, near: usize, far: usize, u: &mut [i32], v: &mut [i32], out: &mut Vec<u8>) {
                f.row_plain(y, near, far, u, v, out);
            }
            // SAFETY: the processor has it.
            return unsafe { wide(self, y, near, far, u, v, out) };
        }
        self.row_plain(y, near, far, u, v, out);
    }

    #[inline(always)]
    fn row_plain(&self, y: usize, near: usize, far: usize, u: &mut [i32], v: &mut [i32], out: &mut Vec<u8>) {
        let w = self.width as usize;
        match self.chroma {
            Chroma::Apart(a, b) => {
                let n = w.div_ceil(2);
                widen::<1>(&a[near * n..][..n], &a[far * n..][..n], u);
                widen::<1>(&b[near * n..][..n], &b[far * n..][..n], v);
            }
            Chroma::Pairs(c) => {
                let n = w.div_ceil(2) * 2;
                widen::<2>(&c[near * n..][..n], &c[far * n..][..n], u);
                widen::<2>(&c[near * n + 1..][..n - 1], &c[far * n + 1..][..n - 1], v);
            }
        }
        paint(&self.luma[y * w..][..w], u, v, self.old_colours, out);
    }

    fn colours(&self, y: usize) -> (&[u8], &[u8]) {
        let n = (self.width as usize).div_ceil(2);
        match self.chroma {
            Chroma::Apart(a, b) => (&a[y * n..][..n], &b[y * n..][..n]),
            Chroma::Pairs(c) => (&c[y * n * 2..][..n * 2], &[]),
        }
    }
}

/// One value for each point from one for each two, blended so that coloured edges stay smooth. In sixteenths.
#[inline(always)]
fn widen<const STEP: usize>(near: &[u8], far: &[u8], out: &mut [i32]) {
    let n = near.len().div_ceil(STEP);
    let at = |i: usize| 3 * i32::from(near[i * STEP]) + i32::from(far[i * STEP]);
    // The middle, laid out so that the compiler can do many at once.
    let (w, near2, far2) = (out.len(), &near[STEP..], &far[STEP..]);
    for (((o, a), b), (c, d)) in out[1..].chunks_exact_mut(2).zip(near.chunks(STEP)).zip(far.chunks(STEP)).zip(near2.chunks(STEP).zip(far2.chunks(STEP))) {
        let (a, b) = (3 * i32::from(a[0]) + i32::from(b[0]), 3 * i32::from(c[0]) + i32::from(d[0]));
        o[0] = 3 * a + b;
        o[1] = 3 * b + a;
    }
    out[0] = 4 * at(0);
    if w % 2 == 0 {
        out[w - 1] = 4 * at(n - 1);
    }
}

#[inline(always)]
fn paint(luma: &[u8], u: &[i32], v: &[i32], old_colours: bool, out: &mut Vec<u8>) {
    // For brightness 16 to 235 and colour 16 to 240, times 65536.
    let (vr, ug, vg, ub) = if old_colours { (104_597, 25_675, 53_279, 132_201) } else { (117_489, 13_975, 34_925, 138_438) };
    let from = out.len();
    out.resize(from + luma.len() * 4, 255);
    for (((o, &y), &u), &v) in out[from..].chunks_exact_mut(4).zip(luma).zip(u).zip(v) {
        let y = (i32::from(y) - 16) * 76_309 + 32_768;
        // The colours come in sixteenths.
        let (u, v) = (u - 2048, v - 2048);
        let r = ((y + ((v * (vr >> 2)) >> 2)) >> 16).clamp(0, 255);
        let g = ((y - ((u * (ug >> 2) + v * (vg >> 2)) >> 2)) >> 16).clamp(0, 255);
        let b = ((y + ((u * (ub >> 2)) >> 2)) >> 16).clamp(0, 255);
        o.copy_from_slice(&(r as u32 | (g as u32) << 8 | (b as u32) << 16 | 0xff00_0000).to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(w: u32, h: u32, pairs: bool, at: impl Fn(u32, u32) -> [f64; 3]) -> Vec<u8> {
        let mut b: Vec<u8> = [w, h, u32::from(pairs), 0].iter().flat_map(|n| n.to_le_bytes()).collect();
        let luma = |[r, g, b]: [f64; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
        for y in 0..h {
            b.extend((0..w).map(|x| (16.0 + luma(at(x, y)) * 219.0 / 255.0).round() as u8));
        }
        let colour = |k: usize, x: u32, y: u32| {
            let c = at(x * 2, y * 2);
            let d = if k == 0 { (c[2] - luma(c)) / 1.8556 } else { (c[0] - luma(c)) / 1.5748 };
            (128.0 + d * 224.0 / 255.0).round() as u8
        };
        let all = || (0..h.div_ceil(2)).flat_map(|y| (0..w.div_ceil(2)).map(move |x| (x, y)));
        if pairs {
            b.extend(all().flat_map(|(x, y)| [colour(0, x, y), colour(1, x, y)]));
        } else {
            b.extend(all().map(|(x, y)| colour(0, x, y)));
            b.extend(all().map(|(x, y)| colour(1, x, y)));
        }
        b
    }

    #[test]
    fn colours_come_back() {
        for c in [[0., 0., 0.], [255., 255., 255.], [255., 0., 0.], [0., 255., 0.], [0., 0., 255.], [46., 230., 107.], [12., 44., 52.]] {
            for pairs in [false, true] {
                let b = film(7, 5, pairs, |_, _| c);
                let p = Film::read(&b).unwrap().rgba(None);
                assert_eq!(p.len(), 7 * 5 * 4);
                for q in p.chunks(4) {
                    assert!((0..3).all(|i| (f64::from(q[i]) - c[i]).abs() <= 2.0) && q[3] == 255, "{c:?} became {q:?}");
                }
            }
        }
    }

    #[test]
    fn same_rows_are_taken_over() {
        let a = film(64, 40, false, |x, y| [f64::from(x * 4), f64::from(y * 6), 90.]);
        let b = film(64, 40, false, |x, y| if (20..23).contains(&y) { [200., 10., 30.] } else { [f64::from(x * 4), f64::from(y * 6), 90.] });
        let (a, b) = (Film::read(&a).unwrap(), Film::read(&b).unwrap());
        assert!(b.rgba(Some((&a, &a.rgba(None)))) == b.rgba(None));
    }

    #[test]
    fn wrong_films_are_refused() {
        let mut b = film(8, 8, false, |_, _| [0.; 3]);
        b.pop();
        assert!(Film::read(&b).is_none());
        assert!(Film::read(&[0; 9]).is_none());
    }
}
