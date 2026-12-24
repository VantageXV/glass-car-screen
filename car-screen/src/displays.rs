//! The displays of a car. One page draws all that are on, below each other, and each gets its own part of the picture.

use serde_json::{Value, json};

/// The upper or only one, a lower one, and the dash cluster.
pub const COUNT: usize = 3;
/// Left, top, width and height.
pub type Area = [u32; 4];

#[derive(Clone, PartialEq, Debug)]
pub struct Displays {
    /// Those that the car has.
    size: [Option<(u32, u32)>; COUNT],
    /// Those that the page wants to show something on.
    on: [bool; COUNT],
}

impl Displays {
    pub fn new(first: (u32, u32)) -> Self {
        Self { size: [Some(first), None, None], on: [true, false, false] }
    }

    /// The first one always has a size, so that the page has one.
    pub fn set_size(&mut self, n: usize, size: Option<(u32, u32)>) {
        if n > 0 || size.is_some() {
            self.size[n] = size;
        }
    }

    pub fn set_on(&mut self, v: &Value) {
        for (i, on) in self.on.iter_mut().enumerate() {
            *on = v[i] == true;
        }
    }

    pub fn areas(&self) -> [Option<Area>; COUNT] {
        let mut top = 0;
        let mut a: [Option<Area>; COUNT] = std::array::from_fn(|i| {
            let (w, h) = self.size[i].filter(|_| self.on[i])?;
            top += h;
            Some([0, top - h, w, h])
        });
        // The one that was on may belong to the car before.
        if a.iter().all(Option::is_none) {
            a[0] = self.size[0].map(|(w, h)| [0, 0, w, h]);
        }
        a
    }

    /// The size of the page.
    pub fn total(&self) -> (u32, u32) {
        self.areas().iter().flatten().fold((0, 0), |(w, h), a| (w.max(a[2]), h.max(a[1] + a[3])))
    }

    pub fn json(&self) -> Value {
        json!({"op": "displays", "size": self.size, "area": self.areas()})
    }
}

/// One part of an RGBA picture that is `wide` points wide.
pub fn cut(rgba: &[u8], wide: u32, [x, y, w, h]: Area) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in y..y + h {
        let at = ((y * wide + x) * 4) as usize;
        out.extend_from_slice(&rgba[at..at + (w * 4) as usize]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below_each_other() {
        let mut d = Displays::new((1280, 574));
        d.set_on(&json!([true, true, false]));
        assert_eq!((d.areas(), d.total()), ([Some([0, 0, 1280, 574]), None, None], (1280, 574)));
        d.set_size(1, Some((800, 600)));
        assert_eq!((d.areas(), d.total()), ([Some([0, 0, 1280, 574]), Some([0, 574, 800, 600]), None], (1280, 1174)));
        d.set_on(&json!([false, true, false]));
        assert_eq!((d.areas(), d.total()), ([None, Some([0, 0, 800, 600]), None], (800, 600)));
        // The next car has one display only.
        d.set_size(1, None);
        d.set_size(0, None);
        assert_eq!((d.areas(), d.total()), ([Some([0, 0, 1280, 574]), None, None], (1280, 574)));
    }

    #[test]
    fn parts() {
        let p: Vec<u8> = (0..4 * 3).flat_map(|i| [i; 4]).collect();
        assert_eq!(cut(&p, 4, [0, 1, 2, 2]), [4, 4, 4, 4, 5, 5, 5, 5, 8, 8, 8, 8, 9, 9, 9, 9]);
    }
}
