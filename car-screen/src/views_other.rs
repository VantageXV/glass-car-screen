//! Stands in for WebView2 where there is none, for tests: a website is one colour that moves, and says it plays.

use std::io;
use std::path::Path;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;

use super::{Ask, Mouse, Picture, Say};
use crate::phone::SCREENS;

#[derive(Default)]
struct Site {
    url: String,
    size: (u32, u32),
    playing: bool,
    rest: bool,
    say: Option<Sender<Say>>,
}

pub struct Views {
    pub pictures: [Arc<Picture>; SCREENS],
    sites: Arc<[Mutex<Site>; SCREENS]>,
}

impl Views {
    pub fn start(_: &Path, _: &str, _: bool, sound: super::Sound) -> io::Result<Self> {
        if std::env::var_os("CAR_SCREEN_STAND_IN").is_none() {
            return Err(io::Error::other("only on Windows"));
        }
        let v = Self { pictures: Default::default(), sites: Arc::default() };
        let sound = Arc::new(Mutex::new(sound));
        for n in 0..SCREENS {
            let sound = sound.clone();
            let (p, sites) = (v.pictures[n].clone(), v.sites.clone());
            std::thread::spawn(move || {
                for i in 0u32.. {
                    std::thread::sleep(Duration::from_millis(33));
                    let g = sites[n].lock().unwrap();
                    if g.say.is_none() || g.rest || (!g.playing && i % 30 > 0) {
                        continue;
                    }
                    if g.playing {
                        sound.lock().unwrap()(n, [0, 40].repeat(1600 * 2));
                    }
                    let (w, h) = (g.size.0 as usize, g.size.1 as usize);
                    drop(g);
                    let mut b = [[60, 20, 200, 255], [40, 160, 30, 255], [210, 70, 20, 255]][n].repeat(w * h);
                    let x = i as usize * 6 % (w - 40);
                    b.chunks_exact_mut(w * 4).for_each(|r| r[x * 4..][..160].fill(255));
                    p.put(Some(super::film(&b, w * 4, w, h)));
                }
            });
        }
        Ok(v)
    }

    pub fn ask(&self, n: usize, what: Ask) {
        let mut g = self.sites[n].lock().unwrap();
        println!("stand-in {n}: {}", match &what {
            Ask::Open { size, .. } => format!("open {size:?}"),
            Ask::Go(u) => format!("go {u}"),
            Ask::Size(w, h, k) => format!("size {w}x{h} at {k}%"),
            Ask::Rate(r) => format!("rate {r}"),
            Ask::Script(c, false) => c.clone(),
            Ask::Script(c, true) => c.clone(),
            Ask::Tool(m, p) => format!("{m} {p}"),
            Ask::Mouse(m, x, y) => format!("{m:?} {x} {y}"),
            Ask::Rest(on) => format!("rest {on}"),
            Ask::Close => "close".into(),
        });
        match what {
            Ask::Open { url, size, say } => {
                let _ = say.send(Say::Open);
                *g = Site { url, size, say: Some(say), ..Default::default() };
            }
            Ask::Go(u) => g.url = u,
            Ask::Size(w, h, _) => g.size = (w, h),
            Ask::Tool(_, p) if p.to_string().contains(".play()") => g.playing = true,
            Ask::Tool(_, p) if p.to_string().contains(".pause()") => g.playing = false,
            Ask::Mouse(Mouse::Up, ..) => g.playing = !g.playing,
            Ask::Script(_, true) => {
                let v = json!({"w": g.size.0, "h": g.size.1, "text": "", "url": g.url, "name": format!("Site {n}"), "typing": false, "full": false, "ear": 2, "why": "",
                    "m": {"title": format!("Film {n}"), "artist": "", "art": "", "playing": g.playing, "at": 3, "dur": 60, "seek": true, "video": true}});
                if let Some(s) = &g.say {
                    let _ = s.send(Say::Script(v));
                }
            }
            Ask::Rest(on) => g.rest = on,
            Ask::Close => {
                *g = Site::default();
                self.pictures[n].put(None);
            }
            _ => {}
        }
    }
}

pub fn available() -> bool {
    std::env::var_os("CAR_SCREEN_STAND_IN").is_some()
}

pub fn sign_in(_: &Path, url: String, _: bool) {
    println!("stand-in: sign in at {url}");
}

pub fn screen_is_hdr() -> bool {
    std::env::var_os("CAR_SCREEN_STAND_IN").is_some_and(|v| v == "hdr")
}

pub fn signing_in() -> u32 {
    0
}

pub fn end_sign_in() {}
