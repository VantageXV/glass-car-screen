//! Websites in WebView2, the browser part that Windows has for programs. No window shows them: each one is drawn into a
//! surface of its own, which is copied for the page that puts the car screen together. (The browser that draws that page
//! has to be steered from outside, and some sites stop playing in a browser that is.)

use std::sync::{Condvar, Mutex};
use std::time::Duration;

use serde_json::Value;
use tungstenite::Bytes;

pub use imp::{Views, available, end_sign_in, screen_is_hdr, sign_in, signing_in};

/// Takes the sound of the website in a slot.
pub type Sound = Box<dyn Fn(usize, Vec<u8>) + Send>;

/// From what a page sent. Any script in the page can send, so it is checked.
#[cfg_attr(not(windows), allow(dead_code))]
fn samples(t: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let b = base64::engine::general_purpose::STANDARD.decode(t).ok()?;
    (!b.is_empty() && b.len() % 4 == 0 && b.len() <= 1 << 16).then_some(b)
}

/// What a website is asked to do.
pub enum Ask {
    /// Opens it. What it says goes to the sender.
    Open { url: String, size: (u32, u32), say: std::sync::mpsc::Sender<Say> },
    Go(String),
    /// Width and height in points of the picture, and how many of those are one of the site's, in percent.
    Size(u32, u32, u32),
    /// How many pictures a second are wanted.
    Rate(u32),
    /// Runs in the page. What comes out is said, if `true`.
    Script(String, bool),
    /// One command of the browser's own tools, for what a script can't do.
    Tool(&'static str, Value),
    Mouse(Mouse, i32, i32),
    /// Nobody sees or hears it: it stops until this is off again.
    Rest(bool),
    Close,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mouse {
    Down,
    Up,
    Drag,
    Move,
    Wheel(i32),
}

pub enum Say {
    Open,
    Script(Value),
    #[cfg_attr(not(windows), allow(dead_code))]
    Gone(String),
}

/// The newest picture of a website, as `film` reads them.
#[derive(Default)]
pub struct Picture {
    newest: Mutex<(u64, Option<Bytes>)>,
    changed: Condvar,
}

impl Picture {
    pub fn put(&self, p: Option<Vec<u8>>) {
        let mut g = self.newest.lock().unwrap();
        *g = (g.0 + 1, p.map(Bytes::from));
        self.changed.notify_all();
    }

    /// A newer one than `seen`, if there is one within a second.
    pub fn next(&self, seen: &mut u64) -> Option<Bytes> {
        let g = self.newest.lock().unwrap();
        let (g, _) = self.changed.wait_timeout_while(g, Duration::from_secs(1), |g| g.0 == *seen).unwrap();
        if g.0 == *seen {
            return None;
        }
        *seen = g.0;
        g.1.clone()
    }
}

/// From blue, green, red and one unused, with rows `pitch` apart, to what `film` reads: BT.709, colour for every four points.
#[cfg_attr(not(windows), allow(dead_code))]
fn film(bgra: &[u8], pitch: usize, w: usize, h: usize) -> Vec<u8> {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        #[target_feature(enable = "avx2")]
        fn wide(b: &[u8], pitch: usize, w: usize, h: usize) -> Vec<u8> {
            film_plain(b, pitch, w, h)
        }
        // SAFETY: the processor has it.
        return unsafe { wide(bgra, pitch, w, h) };
    }
    film_plain(bgra, pitch, w, h)
}

#[inline(always)]
fn film_plain(bgra: &[u8], pitch: usize, w: usize, h: usize) -> Vec<u8> {
    const HEAD: usize = crate::film::HEAD;
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![0; HEAD + w * h + 2 * cw * ch];
    for (i, n) in [w as u32, h as u32, 0, 0].into_iter().enumerate() {
        out[i * 4..][..4].copy_from_slice(&n.to_le_bytes());
    }
    let (luma, colour) = out[HEAD..].split_at_mut(w * h);
    let (us, vs) = colour.split_at_mut(cw * ch);
    for (y, row) in luma.chunks_exact_mut(w).enumerate() {
        for (o, p) in row.iter_mut().zip(bgra[y * pitch..][..w * 4].chunks_exact(4)) {
            let (b, g, r) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
            *o = ((11966 * r + 40254 * g + 4064 * b + (16 << 16) + 32768) >> 16) as u8;
        }
    }
    for y in 0..ch {
        let (a, b) = (&bgra[2 * y * pitch..][..w * 4], &bgra[(2 * y + 1).min(h - 1) * pitch..][..w * 4]);
        let (us, vs) = (&mut us[y * cw..][..cw], &mut vs[y * cw..][..cw]);
        for x in 0..w / 2 {
            let (a, b) = (&a[x * 8..][..8], &b[x * 8..][..8]);
            let sum = |k: usize| i32::from(a[k]) + i32::from(a[k + 4]) + i32::from(b[k]) + i32::from(b[k + 4]);
            let (b, g, r) = (sum(0), sum(1), sum(2));
            us[x] = ((-6596 * r - 22189 * g + 28784 * b + (128 << 18) + (1 << 17)) >> 18) as u8;
            vs[x] = ((28784 * r - 26145 * g - 2640 * b + (128 << 18) + (1 << 17)) >> 18) as u8;
        }
        if w % 2 == 1 {
            let at = |k: usize| 2 * (i32::from(a[(w - 1) * 4 + k]) + i32::from(b[(w - 1) * 4 + k]));
            let (b, g, r) = (at(0), at(1), at(2));
            us[cw - 1] = ((-6596 * r - 22189 * g + 28784 * b + (128 << 18) + (1 << 17)) >> 18) as u8;
            vs[cw - 1] = ((28784 * r - 26145 * g - 2640 * b + (128 << 18) + (1 << 17)) >> 18) as u8;
        }
    }
    out
}

#[cfg(windows)]
#[path = "views_windows.rs"]
mod imp;
#[cfg(not(windows))]
#[path = "views_other.rs"]
mod imp;

#[cfg(test)]
mod tests {
    #[test]
    fn colours_survive() {
        for (b, g, r) in [(0, 0, 0), (255, 255, 255), (30, 20, 220), (200, 80, 10), (0, 255, 0)] {
            let (w, h, pitch) = (7, 5, 40);
            let row: Vec<u8> = [b, g, r, 255].into_iter().cycle().take(w * 4).chain([9; 12]).collect();
            let f = super::film(&row.repeat(h), pitch, w, h);
            let back = crate::film::Film::read(&f).unwrap().rgba(None);
            for p in back.chunks(4) {
                for (a, b) in p.iter().zip([r, g, b]) {
                    assert!(a.abs_diff(b) <= 3, "{p:?} for {r} {g} {b}");
                }
            }
        }
    }
}
