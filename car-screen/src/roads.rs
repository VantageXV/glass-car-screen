//! The roads and places for Maps, from the running game. Nothing of the map comes with this program: the game's side
//! collects the roads from the game's memory, and they are kept in a file here, so that this is done once.
//!
//! The game connects to the picture port and sends `CARMAP1 <what the roads are of> <regions>` and a line end. It gets
//! a bit for each region that is here already. Then it sends messages, each a byte for the kind, a length (u32,
//! little-endian) and that many bytes: 1 a region with its roads, which starts with its number (u16) and which only the
//! page reads (`ui/maps.js`); 2 where the car is, 3 the way of the GPS, 4 the gas stations, 5 the streets' names and 6
//! the shops, as JSON; 7 a tile of buildings, which starts with its number (u16; odd: with their shapes, not boxes) and
//! is kept and given to the page as the roads are. It gets 13 bytes for an order: 1 and three f32 for a waypoint, 2 for
//! none, 3 and an f32 for the low fuel chime, how loud; first 4 and six numbers of tiles that are here (u16, 0xffff for
//! none) as often as it takes, and 5.

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::phone::Hub;

const REGIONS: usize = 4800;
const TILES: usize = 1 << 15;
const LONGEST: usize = 8 << 20;
/// How much one request of the page gets, about.
const PART: usize = 4 << 20;

#[derive(Default)]
struct Kept {
    /// How many there can be.
    most: usize,
    file: Option<File>,
    regions: Vec<Arc<Vec<u8>>>,
    have: HashSet<u16>,
}

impl Kept {
    /// The file: for each region its length (u32) and its bytes. What a crash left half written goes.
    fn open(path: PathBuf, most: usize) -> io::Result<Self> {
        let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)?;
        let mut all = Vec::new();
        file.read_to_end(&mut all)?;
        let mut k = Self { most, ..Default::default() };
        let mut at = 0;
        while let Some(b) = all.get(at..at + 4).map(|n| u32::from_le_bytes(n.try_into().unwrap()) as usize).filter(|n| (4..=LONGEST).contains(n)).and_then(|n| all.get(at + 4..at + 4 + n)) {
            k.take(b.to_vec());
            at += 4 + b.len();
        }
        if at < all.len() {
            file.set_len(at as u64)?;
        }
        io::Seek::seek(&mut file, io::SeekFrom::Start(at as u64))?;
        k.file = Some(file);
        Ok(k)
    }

    /// Whether it is a new one.
    fn take(&mut self, region: Vec<u8>) -> bool {
        let n = u16::from_le_bytes([region[0], region[1]]);
        let new = usize::from(n) < self.most && self.have.insert(n);
        if new {
            self.regions.push(Arc::new(region));
        }
        new
    }

    /// Takes and writes down one from the game; whether it is a new one.
    fn add(&mut self, b: Vec<u8>) -> bool {
        let whole = [&(b.len() as u32).to_le_bytes()[..], &b].concat();
        let new = self.take(b);
        if new && let Some(Err(e)) = self.file.as_mut().map(|f| f.write_all(&whole)) {
            println!("maps: a part of the map is not kept: {e}");
            self.file = None;
        }
        new
    }

    /// Those from the `from`th on: for each its length (u32) and its bytes.
    fn part(&self, from: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for r in self.regions.iter().skip(from) {
            if out.len() > PART {
                break;
            }
            out.extend((r.len() as u32).to_le_bytes());
            out.extend(r.iter());
        }
        out
    }
}

pub struct Roads {
    folder: PathBuf,
    of: Mutex<String>,
    kept: Mutex<Kept>,
    houses: Mutex<Kept>,
    /// The last of each kind, for a page that opens later.
    now: Mutex<[Option<Value>; 5]>,
    game: Mutex<Option<TcpStream>>,
}

impl Roads {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder, of: Mutex::default(), kept: Mutex::default(), houses: Mutex::default(), now: Mutex::default(), game: Mutex::default() }
    }

    /// Everything a newly opened page needs.
    pub fn greeting(&self) -> Vec<Value> {
        let n = |k: &Mutex<Kept>| k.lock().unwrap().regions.len();
        let mut v = vec![json!({"op": "roads", "n": n(&self.kept)}), json!({"op": "houses", "n": n(&self.houses)})];
        v.extend(self.now.lock().unwrap().iter().flatten().cloned());
        v
    }

    pub fn part(&self, from: usize) -> Vec<u8> {
        self.kept.lock().unwrap().part(from)
    }

    pub fn houses(&self, from: usize) -> Vec<u8> {
        self.houses.lock().unwrap().part(from)
    }

    /// `{"op":"waypoint","at":[x,y,z]}`, without `at` for none, or `{"op":"chime","loud":0.5}`.
    pub fn order(&self, v: &Value) {
        let mut b = vec![0; 13];
        let mut put = |i: usize, x: f64| b[1 + i * 4..][..4].copy_from_slice(&(x as f32).to_le_bytes());
        let kind = if v["op"] == "chime" {
            put(0, v["loud"].as_f64().unwrap_or(1.0));
            3
        } else if let Some(at) = v["at"].as_array() {
            let Some(at) = at.iter().map(Value::as_f64).collect::<Option<Vec<_>>>().filter(|a| a.len() == 3 && a.iter().all(|x| x.abs() < 30000.0)) else { return };
            at.iter().enumerate().for_each(|(i, x)| put(i, *x));
            1
        } else {
            2
        };
        b[0] = kind;
        if let Some(mut s) = self.game.lock().unwrap().as_ref() {
            let _ = s.write_all(&b);
        }
    }

    /// `hello` is the first line; `r` what comes after it.
    pub fn serve(&self, hello: &str, mut s: &TcpStream, r: &mut impl Read, page: &Hub) -> io::Result<()> {
        let of = greeting(hello).ok_or_else(|| io::Error::other("not the game's map"))?;
        let mut bits = [0u8; REGIONS / 8];
        let mut tiles = Vec::new();
        {
            let (mut last, mut k, mut h) = (self.of.lock().unwrap(), self.kept.lock().unwrap(), self.houses.lock().unwrap());
            if *last != of {
                *k = Kept::open(self.folder.join(format!("roads-{of}.bin")), REGIONS)?;
                *h = Kept::open(self.folder.join(format!("houses-{of}.bin")), TILES)?;
                of.clone_into(&mut last);
                println!("maps: {} parts of the roads and {} of the buildings are here", k.regions.len(), h.regions.len());
            }
            for n in k.have.iter().map(|n| usize::from(*n)) {
                bits[n / 8] |= 1 << (n % 8);
            }
            let have: Vec<u16> = h.have.iter().copied().collect();
            for six in have.chunks(6) {
                tiles.push(4);
                (0..6).for_each(|i| tiles.extend(six.get(i).unwrap_or(&u16::MAX).to_le_bytes()));
            }
            tiles.extend([&[5][..], &[0; 12]].concat());
        }
        for v in &self.greeting()[..2] {
            page.send_json(v);
        }
        s.write_all(&bits)?;
        s.write_all(&tiles)?;
        *self.game.lock().unwrap() = Some(s.try_clone()?);
        s.set_read_timeout(None)?;
        let e = self.follow(r, page);
        *self.game.lock().unwrap() = None;
        *self.now.lock().unwrap() = Default::default();
        page.send_json(&json!({"op": "place"}));
        e
    }

    fn follow(&self, r: &mut impl Read, page: &Hub) -> io::Result<()> {
        loop {
            let mut head = [0; 5];
            r.read_exact(&mut head)?;
            let long = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
            if long > LONGEST {
                return Err(io::Error::other("too long"));
            }
            let mut b = vec![0; long];
            r.read_exact(&mut b)?;
            match head[0] {
                kind @ (1 | 7) if long >= 4 => {
                    let (which, op) = if kind == 1 { (&self.kept, "roads") } else { (&self.houses, "houses") };
                    let mut k = which.lock().unwrap();
                    if k.add(b) {
                        page.send_json(&json!({"op": op, "n": k.regions.len()}));
                    }
                }
                kind @ 2..=6 => {
                    let Ok(v) = serde_json::from_slice::<Value>(&b) else { continue };
                    let v = json!({"op": (["place", "way", "stations", "names", "shops"][usize::from(kind) - 2]), "v": v});
                    page.send_json(&v);
                    self.now.lock().unwrap()[usize::from(kind) - 2] = Some(v);
                }
                _ => {} // from a newer game side
            }
        }
    }
}

pub fn greeting(l: &str) -> Option<&str> {
    let (of, regions) = l.trim().strip_prefix("CARMAP1 ")?.split_once(' ')?;
    ((1..=32).contains(&of.len()) && of.bytes().all(|b| b.is_ascii_alphanumeric()) && regions == REGIONS.to_string()).then_some(of)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_roads_are_kept_and_half_of_one_is_not() {
        let d = std::env::temp_dir().join(format!("roads-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("roads-7.bin"), [4, 0, 0, 0, 5, 0, 1, 1, 9, 0, 0, 0, 1]).unwrap();
        let mut k = Kept::open(d.join("roads-7.bin"), REGIONS).unwrap();
        assert_eq!((k.regions.len(), std::fs::metadata(d.join("roads-7.bin")).unwrap().len()), (1, 8));
        assert!(!k.take(vec![5, 0, 0, 0]) && k.take(vec![6, 0, 0, 0]) && !k.take(vec![0xc0, 0x12, 0, 0]));
        let r = Roads::new(d.clone());
        *r.kept.lock().unwrap() = k;
        assert_eq!((r.part(1), r.part(2)), (vec![4, 0, 0, 0, 6, 0, 0, 0], vec![]));
        std::fs::remove_dir_all(d).unwrap();
        assert_eq!((greeting("CARMAP1 10021 4800\n"), greeting("CARMAP1 ../a 4800"), greeting("CARMAP1 1 9")), (Some("10021"), None, None));
    }
}
