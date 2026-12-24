//! The game's own TV for the TV app. The game's side opens the game's video of the channel that is on, and its sound
//! comes from the car there; only the picture comes here. Nothing of it is kept.
//!
//! The game connects to the picture port and sends `CARTV1` and a line end, then each picture: `CST1`, its width, its
//! height and whether its brightness goes from 0 to 255 (else 16 to 235), all u32, little-endian, and its I420. The page
//! gets the same bytes (`/tv`), only ever the newest, and none at all once the game has hung up.

use std::io::{self, Read};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};

use tungstenite::{Message, WebSocket};

use crate::views::Picture;

#[derive(Default)]
pub struct Tv {
    picture: Picture,
    /// The link that counts is the last one made.
    link: AtomicU64,
}

/// How many bytes follow a picture's first 16, if it is one.
fn size(head: &[u8; 16]) -> Option<usize> {
    let n = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]) as usize;
    let (w, h) = (n(4), n(8));
    (head.starts_with(b"CST1") && (16..=4096).contains(&w) && (16..=2304).contains(&h) && w % 2 == 0 && h % 2 == 0 && n(12) < 2).then_some(w * h * 3 / 2)
}

impl Tv {
    pub fn serve(&self, s: &TcpStream, r: &mut impl Read) -> io::Result<()> {
        s.set_read_timeout(None)?; // a game that is paused has no new ones
        println!("the game's TV is on");
        let me = self.link.fetch_add(1, Ordering::Relaxed) + 1;
        let r = self.pictures(me, r);
        if self.link.load(Ordering::Relaxed) == me {
            self.picture.put(None);
        }
        println!("the game's TV is off");
        r
    }

    fn pictures(&self, me: u64, r: &mut impl Read) -> io::Result<()> {
        let mut head = [0; 16];
        while self.link.load(Ordering::Relaxed) == me {
            match r.read_exact(&mut head) {
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
                x => x?,
            }
            let n = size(&head).ok_or_else(|| io::Error::other("not a picture of the TV"))?;
            let mut p = Vec::with_capacity(16 + n);
            p.extend_from_slice(&head);
            if r.by_ref().take(n as u64).read_to_end(&mut p)? < n {
                return Ok(());
            }
            self.picture.put(Some(p));
        }
        Ok(())
    }

    pub fn show(&self, mut ws: WebSocket<TcpStream>) -> io::Result<()> {
        let mut seen = 0;
        loop {
            let before = seen;
            let m = match self.picture.next(&mut seen) {
                Some(p) => Message::binary(p),
                None if seen != before => Message::binary(Vec::new()), // it went off
                None => Message::Ping(Default::default()),             // finds a page that is gone
            };
            ws.send(m).map_err(io::Error::other)?;
        }
    }
}

/// The page's word for what the TV is to do: "off", a channel's id, or "" for any channel.
pub fn order(v: &serde_json::Value) -> Option<String> {
    let c = v.as_str()?;
    (c.is_empty() || c == "off" || id(c)).then(|| c.to_owned())
}

fn id(c: &str) -> bool {
    c.len() == 8 && c.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// What the game says of its TV: the channels (`here`: how many of the first are received where the car is), the one
/// that is on and where in it.
pub fn told(v: &serde_json::Value) -> Option<serde_json::Value> {
    let word = |k: &str, of: &[&str]| v[k].as_str().filter(|s| of.contains(s)).unwrap_or(of[0]).to_owned();
    let n = |k: &str, most: u64| v[k].as_u64().unwrap_or(0).min(most);
    let channel = |c: &serde_json::Value| {
        let name: String = c[1].as_str()?.chars().filter(|c| !c.is_control()).take(40).collect();
        c[0].as_str().filter(|i| id(i) && !name.is_empty()).map(|i| serde_json::json!([i, name]))
    };
    let channels: Vec<_> = v["channels"].as_array()?.iter().take(64).filter_map(channel).collect();
    Some(serde_json::json!({
        "on": v["on"].as_str().filter(|c| id(c)).unwrap_or(""),
        "state": word("state", &["none", "load", "play"]),
        "kind": word("kind", &["", "ad", "news", "sports"]),
        "at": n("at", 86400),
        "of": n("of", 86400),
        "here": n("here", channels.len() as u64),
        "channels": channels,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn picture(w: u32, h: u32, full: u32, v: u8) -> Vec<u8> {
        let mut p = b"CST1".to_vec();
        for n in [w, h, full] {
            p.extend_from_slice(&n.to_le_bytes());
        }
        p.resize(16 + (w * h * 3 / 2) as usize, v);
        p
    }

    #[test]
    fn the_newest_picture_is_kept_and_nothing_once_it_is_off() {
        let t = Tv::default();
        let mut all = picture(16, 16, 0, 1);
        all.extend(picture(32, 18, 1, 2));
        t.pictures(0, &mut &all[..]).unwrap();
        let mut seen = 0;
        assert_eq!(t.picture.next(&mut seen).unwrap()[..], picture(32, 18, 1, 2)[..]);
        // Half of one is none.
        t.pictures(0, &mut &picture(16, 16, 0, 3)[..100]).unwrap();
        assert_eq!(t.picture.next(&mut { 0 }).unwrap()[..], picture(32, 18, 1, 2)[..]);
        for bad in [picture(17, 16, 0, 0), picture(16, 4000, 0, 0), picture(16, 16, 2, 0)] {
            assert!(t.pictures(0, &mut &bad[..]).is_err());
        }
        // An older link stops for a newer one.
        t.link.store(5, Ordering::Relaxed);
        t.pictures(4, &mut &picture(16, 16, 0, 9)[..]).unwrap();
        assert_eq!(t.picture.next(&mut { 0 }).unwrap()[16], 2);
    }

    #[test]
    fn only_what_is_known_goes_on() {
        assert_eq!(["off", "", "0a1b2c3d", "0A1B2C3D", "on", "0a1b"].map(|c| order(&json!(c)).is_some()), [true, true, true, false, false, false]);
        assert_eq!(order(&json!(5)), None);
        assert_eq!(told(&json!({"on":"0a1b2c3d"})), None);
        assert_eq!(
            told(&json!({"on":"0a1b2c3d","state":"play","at":5,"of":30,"kind":"ad","here":9,"x":1,"channels":[["0a1b2c3d","Weazel"],["x","Y"],["0a1b2c3e",""]]})),
            Some(json!({"on":"0a1b2c3d","state":"play","at":5,"of":30,"kind":"ad","here":1,"channels":[["0a1b2c3d","Weazel"]]}))
        );
        assert_eq!(
            told(&json!({"on":"<b>","state":"odd","kind":"odd","at":-1,"channels":[]})),
            Some(json!({"on":"","state":"none","at":0,"of":0,"kind":"","here":0,"channels":[]}))
        );
    }
}
