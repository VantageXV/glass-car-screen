//! Runs the car screen without a window and hands its picture to the game.
//!
//! The game connects to 127.0.0.1:47817 and sends one line, `CARSCREEN1 <width> <height>`.
//! It then gets a frame for each change: `CSF1`, then width, height and byte count as
//! little-endian u32, then RGBA pixels from the top left. A slow reader skips to the newest frame.
//! With `CARSCREEN2` it also gets `CSJ1`, two zeros, a byte count and JSON, for settings the game
//! applies, such as the brightness.
//!
//! A car with more displays opens a link for each: `CARSCREEN4 <width> <height> <display>`, 0 for the upper or
//! only one, 1 for a lower one, 2 for the dash cluster. Each link gets its own display's picture. The settings
//! then also say which displays are `on`, which one has the `focus`, and whether the pointer goes on past the `edge`,
//! and with `cluster` whether the person has chosen ours: the car's own then stays hidden, also while ours is off. One that is off gets a black picture.
//!
//! A station's picture comes on a link of its own: `CARART1 <id> <width> <height>` and a line end,
//! then RGBA pixels from the top left. The state then names it in the radio's `art`.
//!
//! What Maps needs comes on another one, `CARMAP1`: see `src/roads.rs`. The game's TV on `CARTV1`: `src/tv.rs`.
//!
//! For the sound it connects again and sends `CARSOUND1`. It gets `CSA1`, the rate, the channel
//! count and a byte count, then signed 16-bit samples. The page is silent while the game has them.
//! A byte count of zero, at least once a second, says that the link lives.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel, sync_channel};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::BASE64_STANDARD as BASE64;
use serde_json::{Value, json};
use tungstenite::{Bytes, Message, WebSocket};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::browser;
use crate::displays::{Area, COUNT, Displays, cut};
use crate::film::Film;
use crate::game::picture_id;
use crate::phone::Phone;

pub const PORT: u16 = 47817;

#[derive(PartialEq)]
struct Frame {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

#[derive(Default)]
struct Newest {
    frame: Mutex<(u64, Option<Arc<Frame>>)>,
    changed: Condvar,
}

pub struct Hidden {
    newest: Newest,
    /// Commands for the browser.
    to: Mutex<Sender<(&'static str, Value)>>,
    displays: Mutex<Displays>,
    /// The display that the highlight is on.
    focus: AtomicUsize,
    /// Whether the pointer and the highlight go on to another display past the edge.
    edge: AtomicBool,
    /// Whether the dash cluster is to be ours: only the person's choice, whatever is on.
    cluster: AtomicBool,
    /// How large the person wants each display drawn, in percent, by the car's name.
    sizes: Mutex<Value>,
    readers: [AtomicUsize; COUNT],
    listeners: AtomicUsize,
    /// Where the browser takes commands.
    port: OnceLock<u16>,
    phone: Arc<Phone>,
    asleep: AtomicBool,
    /// The page sends its own pictures, so the browser needn't.
    filmed: AtomicBool,
    /// Counts the times that the next picture is to be sent whole.
    whole: AtomicUsize,
}

impl Hidden {
    /// Starts the browser on `url`, and listens for the game. Returns once both are up.
    pub fn start(browsers: &[PathBuf], here: &Path, url: &str, title: &str, chip: bool, cluster: bool, sizes: Value, phone: Arc<Phone>) -> io::Result<Arc<Self>> {
        let listener = TcpListener::bind(("127.0.0.1", PORT))?;
        let (to, from) = channel();
        let me = Arc::new(Self {
            newest: Newest::default(),
            to: Mutex::new(to),
            displays: Mutex::new(Displays::new((1280, 574))),
            focus: AtomicUsize::new(0),
            edge: AtomicBool::new(true),
            cluster: AtomicBool::new(cluster),
            sizes: Mutex::new(sizes),
            readers: Default::default(),
            listeners: AtomicUsize::new(0),
            port: OnceLock::new(),
            phone,
            asleep: AtomicBool::new(false),
            filmed: AtomicBool::new(false),
            whole: AtomicUsize::new(0),
        });
        // Before the browser is up, which can take a while: a game that hears nothing takes this for an older program.
        let h = me.clone();
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let h = h.clone();
                std::thread::spawn(move || {
                    if let Err(e) = h.clone().serve(&s) {
                        println!("game link closed: {e}");
                    }
                });
            }
        });
        let begun = Instant::now();
        let (child, ws, port) = browser::first(browsers, here, |b, p| open(b, p, title, chip))?;
        println!("the browser is up after {:.1} s", begun.elapsed().as_secs_f32());
        let _ = me.port.set(port);
        let h = me.clone();
        let url = url.to_owned();
        std::thread::spawn(move || {
            let child = Browser(child);
            if let Err(e) = h.drive(ws, &from, &url) {
                println!("the hidden car screen stopped: {e}");
            }
            drop(child);
            std::process::exit(1);
        });
        Ok(me)
    }

    /// Halts the page and stops its pictures, or carries on.
    pub fn rest(&self, on: bool) {
        self.asleep.store(on, Ordering::Relaxed);
        if on {
            self.command("Page.stopScreencast", json!({}));
            self.command("Runtime.evaluate", json!({"expression": "carRest(true)"}));
            for (m, p) in halt() {
                self.command(m, p);
            }
        } else {
            // The game may have dropped the last picture: the next one is sent whole, even if it is the same.
            let mut g = self.newest.frame.lock().unwrap();
            *g = (g.0 + 1, None);
            drop(g);
            self.whole.fetch_add(1, Ordering::Relaxed);
            self.command(GO_ON, json!({}));
            self.command("Page.startScreencast", film());
            self.command("Runtime.evaluate", json!({"expression": "carRest(false)"}));
        }
    }

    /// Has the page film itself, if it doesn't yet. Only a press may start that, or this.
    pub fn ask_for_film(&self) {
        self.command("Runtime.evaluate", json!({"expression": "carFilm()", "userGesture": true}));
    }

    /// Takes the pictures that the page makes of itself, for as long as it does.
    pub fn watch(&self, ws: &mut WebSocket<TcpStream>) -> io::Result<()> {
        let mut last: Option<(Bytes, Arc<Frame>)> = None;
        let r = loop {
            let b = match ws.read() {
                Ok(Message::Binary(b)) => b,
                Ok(Message::Close(_)) => break Ok(()),
                Ok(_) => continue,
                Err(e) => break Err(io::Error::other(e)),
            };
            let Some(f) = Film::read(&b) else { continue };
            // While the browser makes room to film something, it films in odd sizes.
            if (f.width, f.height) != self.total() {
                continue;
            }
            let old = last.as_ref().and_then(|(b, p)| Some((Film::read(b)?, p)));
            let rgba = f.rgba(old.as_ref().map(|(f, p)| (f, &p.rgba[..])));
            let p = Arc::new(Frame { width: f.width, height: f.height, rgba });
            if !self.filmed.swap(true, Ordering::Relaxed) {
                println!("the page films itself");
                self.command("Page.stopScreencast", json!({}));
            }
            self.show(p.clone());
            last = Some((b, p));
        };
        if self.filmed.swap(false, Ordering::Relaxed) && !self.asleep.load(Ordering::Relaxed) {
            self.command("Page.startScreencast", film());
        }
        r
    }

    fn show(&self, f: Arc<Frame>) {
        let mut g = self.newest.frame.lock().unwrap();
        if g.1.as_ref().is_none_or(|old| **old != *f) {
            *g = (g.0 + 1, Some(f));
            self.newest.changed.notify_all();
        }
    }

    /// Ends the browser, and then the program.
    pub fn stop(&self) {
        self.command("Browser.close", json!({}));
    }

    pub fn has_reader(&self) -> bool {
        self.readers.iter().any(|r| r.load(Ordering::Relaxed) > 0)
    }

    pub fn command(&self, method: &'static str, params: Value) {
        let _ = self.to.lock().unwrap().send((method, params));
    }

    /// A press or a move from the game: see `press` for the forms.
    pub fn input(&self, v: &Value) {
        let areas = self.displays.lock().unwrap().areas();
        let pointed = v["x"].is_number().then(|| v["display"].as_u64().unwrap_or(0) as usize);
        let at = pointed.unwrap_or(self.focus.load(Ordering::Relaxed));
        // A place on a display that is off is nowhere; the rest goes to one that is on.
        let Some(area) = areas.get(at).copied().flatten().or(if pointed.is_some_and(|n| n > 0) { None } else { areas.into_iter().flatten().next() }) else { return };
        for (m, p) in press(v, area) {
            self.command(m, p);
        }
    }

    pub fn port(&self) -> u16 {
        *self.port.get().unwrap()
    }

    /// The browser forgets the page's size, and stops filming it, when another window opens or closes.
    pub fn film_again(&self) {
        std::thread::sleep(Duration::from_millis(300));
        self.command("Emulation.clearDeviceMetricsOverride", json!({})); // the same size again would change nothing
        self.command("Emulation.setDeviceMetricsOverride", metrics(self.total()));
    }

    fn total(&self) -> (u32, u32) {
        self.displays.lock().unwrap().total()
    }

    pub fn displays(&self) -> Value {
        self.displays.lock().unwrap().json()
    }

    /// Changes the displays, and has the page follow.
    fn arrange(&self, change: impl FnOnce(&mut Displays)) {
        let mut d = self.displays.lock().unwrap();
        let was = d.clone();
        change(&mut d);
        if *d == was {
            return;
        }
        if d.total() != was.total() {
            self.command("Emulation.setDeviceMetricsOverride", metrics(d.total()));
        }
        self.phone.events.send_json(&d.json());
        drop(d);
        // One that has gone off is told so without a new picture.
        self.newest.frame.lock().unwrap().0 += 1;
        self.newest.changed.notify_all();
    }

    /// The page says which displays it shows something on, and which one has the highlight.
    pub fn handle(&self, v: &Value) {
        if v["on"].is_array() {
            self.arrange(|d| d.set_on(&v["on"]));
        }
        if let Some(n) = v["focus"].as_u64().filter(|n| *n < COUNT as u64) {
            self.focus.store(n as usize, Ordering::Relaxed);
        }
        if let Some(on) = v["edge"].as_bool() {
            self.edge.store(on, Ordering::Relaxed);
        }
        if let Some(on) = v["cluster"].as_bool() {
            self.cluster.store(on, Ordering::Relaxed);
        }
        if let Some(s) = sizes(&v["sizes"]) {
            *self.sizes.lock().unwrap() = s;
        }
    }

    fn settings(&self, version: u8) -> Value {
        let mut v = self.phone.settings();
        if version > 3 {
            v["on"] = self.displays.lock().unwrap().areas().map(|a| a.is_some()).into();
            v["focus"] = self.focus.load(Ordering::Relaxed).into();
            v["edge"] = self.edge.load(Ordering::Relaxed).into();
            v["cluster"] = self.cluster.load(Ordering::Relaxed).into();
            v["sizes"] = self.sizes.lock().unwrap().clone();
        }
        v
    }

    fn serve(self: Arc<Self>, s: &TcpStream) -> io::Result<()> {
        s.set_nodelay(true)?;
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut hello = String::new();
        let mut r = BufReader::new(s);
        (&mut r).take(80).read_line(&mut hello)?;
        if let Some((id, w, h)) = station(&hello) {
            let mut p = vec![0; (w * h * 4) as usize];
            r.read_exact(&mut p)?;
            self.phone.set_station(id, bitmap(w, h, &p));
            return Ok(());
        }
        if hello.starts_with("CARMAP1 ") {
            return crate::ROADS.get().map_or(Ok(()), |m| m.serve(&hello, s, &mut r, &self.phone.events));
        }
        if hello.trim() == "CARTV1" {
            return self.phone.tv.serve(s, &mut r);
        }
        if hello.trim() == "CARSOUND1" {
            self.listeners.fetch_add(1, Ordering::Relaxed);
            self.phone.sound_to_game(true);
            let r = self.feed_sound(s);
            if self.listeners.fetch_sub(1, Ordering::Relaxed) == 1 {
                self.phone.sound_to_game(false);
            }
            return r;
        }
        let (size, version, n) = greeting(&hello).ok_or_else(|| io::Error::other("not the game"))?;
        self.readers[n].fetch_add(1, Ordering::Relaxed);
        let r = self.feed(s, size, version, n);
        if self.readers[n].fetch_sub(1, Ordering::Relaxed) == 1 && n > 0 {
            // The link may only have broken: the car still has the display then.
            std::thread::sleep(Duration::from_secs(2));
            if self.readers[n].load(Ordering::Relaxed) == 0 {
                self.arrange(|d| d.set_size(n, None));
            }
        }
        r
    }

    fn feed_sound(&self, mut s: &TcpStream) -> io::Result<()> {
        println!("game sound link");
        // About a third of a second: a game that falls behind that far starts again from now.
        let (tx, mut rx) = sync_channel(16);
        self.phone.audio.add(tx);
        loop {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(m) => {
                    head(s, *b"CSA1", 48000, 2, m.len() as u32)?;
                    s.write_all(&m)?;
                }
                Err(RecvTimeoutError::Timeout) => head(s, *b"CSA1", 48000, 2, 0)?,
                Err(RecvTimeoutError::Disconnected) => {
                    let (tx, again) = sync_channel(16);
                    self.phone.audio.add(tx);
                    rx = again;
                }
            }
        }
    }

    fn feed(&self, s: &TcpStream, size: (u32, u32), version: u8, n: usize) -> io::Result<()> {
        println!("game picture link: {}x{}{}", size.0, size.1, if n > 0 { format!(", display {n}") } else { String::new() });
        let mut told = Value::Null;
        self.arrange(|d| d.set_size(n, Some(size)));
        let mut seen = 0;
        let mut sent: Option<Arc<Frame>> = None;
        let mut whole = self.whole.load(Ordering::Relaxed);
        let mut said = Instant::now();
        loop {
            if version > 1 {
                let now = self.settings(version);
                if now != told {
                    let b = now.to_string();
                    head(s, *b"CSJ1", 0, 0, b.len() as u32)?;
                    { s }.write_all(b.as_bytes())?;
                    told = now;
                }
            }
            // Nothing new to send: an empty frame says the link still lives, and finds a closed one.
            if said.elapsed() >= Duration::from_millis(200) {
                head(s, *b"CSF1", 0, 0, 0)?;
                said = Instant::now();
            }
            let f = {
                let g = self.newest.frame.lock().unwrap();
                let (g, _) = self.newest.changed.wait_timeout_while(g, Duration::from_millis(200), |g| g.0 == seen).unwrap();
                if g.0 == seen {
                    continue;
                }
                seen = g.0;
                g.1.clone()
            };
            let again = self.whole.load(Ordering::Relaxed);
            if again != whole {
                (whole, sent) = (again, None);
            }
            let (area, total) = {
                let d = self.displays.lock().unwrap();
                (d.areas()[n], d.total())
            };
            let f = match area {
                None => Some(Arc::new(Frame { width: size.0, height: size.1, rgba: [0, 0, 0, 255].repeat((size.0 * size.1) as usize) })),
                // Frames of the size before are not what was asked for.
                Some(a) if (a[2], a[3]) == size => f.filter(|f| (f.width, f.height) == total).map(|f| part(f, a)),
                Some(_) => None,
            };
            if let Some(f) = f {
                let parts = sent.as_ref().filter(|_| version > 2).map(|o| changed(o, &f));
                match parts.filter(|p| p.iter().map(|r| r[2] * r[3]).sum::<u32>() * 5 < f.width * f.height * 3) {
                    Some(p) if p.is_empty() => continue,
                    Some(p) => {
                        let b = pack(&f, &p);
                        head(s, *b"CSD1", p.len() as u32, 0, b.len() as u32)?;
                        { s }.write_all(&b)?;
                    }
                    None => {
                        head(s, *b"CSF1", f.width, f.height, f.rgba.len() as u32)?;
                        { s }.write_all(&f.rgba)?;
                    }
                }
                said = Instant::now();
                sent = Some(f);
            }
        }
    }

    fn drive(&self, mut ws: WebSocket<TcpStream>, from: &Receiver<(&'static str, Value)>, url: &str) -> io::Result<()> {
        let mut id = 0u64;
        let mut say = |ws: &mut WebSocket<TcpStream>, method: &str, params: Value| {
            id += 1;
            ws.send(Message::text(json!({"id": id, "method": method, "params": params}).to_string())).map_err(io::Error::other)
        };
        say(&mut ws, "Page.enable", json!({}))?;
        say(&mut ws, "Emulation.setDeviceMetricsOverride", metrics(self.total()))?;
        // Without a window the page would take itself to be in the background, and hide its highlight.
        say(&mut ws, "Emulation.setFocusEmulationEnabled", json!({"enabled": true}))?;
        say(&mut ws, "Page.navigate", json!({"url": url}))?;
        say(&mut ws, "Page.startScreencast", film())?;
        ws.get_ref().set_read_timeout(Some(Duration::from_millis(4)))?;
        let (mut owed, mut paid, mut slow) = (Vec::new(), Instant::now(), false);
        loop {
            let asleep = self.asleep.load(Ordering::Relaxed);
            if asleep != slow {
                slow = asleep;
                ws.get_ref().set_read_timeout(Some(Duration::from_millis(if slow { 100 } else { 4 })))?;
            }
            match ws.read() {
                Ok(Message::Text(t)) => {
                    let v: Value = serde_json::from_str(&t).map_err(io::Error::other)?;
                    if v["method"] == "Page.screencastFrame" {
                        owed.push(v["params"]["sessionId"].clone());
                        if self.has_reader()
                            && !self.filmed.load(Ordering::Relaxed)
                            && let Some(f) = v["params"]["data"].as_str().and_then(|d| BASE64.decode(d).ok()).and_then(|d| decode(&d))
                        {
                            self.show(Arc::new(f));
                        }
                    } else if v["error"].is_object() {
                        println!("browser: {}", v["error"]["message"]);
                    }
                }
                Ok(Message::Close(_)) => return Err(io::Error::other("the browser closed")),
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
                Err(e) => return Err(io::Error::other(e)),
            }
            // The browser films no faster than it is answered, and the game needs the time more.
            if !owed.is_empty() && paid.elapsed() >= Duration::from_millis(960 / self.phone.fps()) {
                paid = Instant::now();
                for id in owed.drain(..) {
                    say(&mut ws, "Page.screencastFrameAck", json!({"sessionId": id}))?;
                }
            }
            while let Ok((m, p)) = from.try_recv() {
                say(&mut ws, m, p)?;
            }
        }
    }
}

/// The size of the blocks that are compared. The browser packs its pictures in blocks of 16 too.
const BLOCK: u32 = 16;

/// What one display shows of the page.
fn part(f: Arc<Frame>, a: Area) -> Arc<Frame> {
    if a == [0, 0, f.width, f.height] {
        return f;
    }
    Arc::new(Frame { width: a[2], height: a[3], rgba: cut(&f.rgba, f.width, a) })
}

/// The parts that differ, as x, y, width and height. They never overlap.
fn changed(old: &Frame, new: &Frame) -> Vec<[u32; 4]> {
    let (w, h) = (new.width, new.height);
    let mut all: Vec<[u32; 4]> = Vec::new();
    for y in (0..h).step_by(BLOCK as usize) {
        let tall = BLOCK.min(h - y);
        let line = |f: &Frame, x: u32, wide: u32, y: u32| -> std::ops::Range<usize> {
            let at = ((y * f.width + x) * 4) as usize;
            at..at + (wide * 4) as usize
        };
        let same = |x: u32, wide: u32| (y..y + tall).all(|y| old.rgba[line(old, x, wide, y)] == new.rgba[line(new, x, wide, y)]);
        if same(0, w) {
            continue;
        }
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for x in (0..w).step_by(BLOCK as usize) {
            let wide = BLOCK.min(w - x);
            if !same(x, wide) {
                match runs.last_mut() {
                    Some(r) if x - r.1 <= 2 * BLOCK => r.1 = x + wide, // a small gap costs less than another part
                    _ => runs.push((x, x + wide)),
                }
            }
        }
        for (a, b) in runs {
            match all.iter_mut().find(|r| r[0] == a && r[2] == b - a && r[1] + r[3] == y) {
                Some(r) => r[3] += tall,
                None => all.push([a, y, b - a, tall]),
            }
        }
    }
    all
}

fn pack(f: &Frame, parts: &[[u32; 4]]) -> Vec<u8> {
    let mut b = Vec::with_capacity(parts.iter().map(|r| 16 + (r[2] * r[3] * 4) as usize).sum());
    for r in parts {
        b.extend(r.iter().flat_map(|v| v.to_le_bytes()));
        for y in r[1]..r[1] + r[3] {
            let at = ((y * f.width + r[0]) * 4) as usize;
            b.extend_from_slice(&f.rgba[at..at + (r[2] * 4) as usize]);
        }
    }
    b
}

struct Browser(Child);

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn head(mut s: &TcpStream, kind: [u8; 4], a: u32, b: u32, n: u32) -> io::Result<()> {
    let mut m = [0; 16];
    m[..4].copy_from_slice(&kind);
    for (i, v) in [a, b, n].into_iter().enumerate() {
        m[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
    }
    s.write_all(&m)
}

/// The browser won't freeze a page that is on show, and all of ours count as that, so the debugger holds them.
/// "Debugger.pause" would overtake "Debugger.enable".
pub fn halt() -> [(&'static str, Value); 2] {
    [("Debugger.enable", json!({})), ("Runtime.evaluate", json!({"expression": "debugger"}))]
}

/// Ends that.
pub const GO_ON: &str = "Debugger.disable";

fn film() -> Value {
    json!({"format": "jpeg", "quality": 95, "everyNthFrame": 1, "maxWidth": 4096, "maxHeight": 4096})
}

fn metrics((w, h): (u32, u32)) -> Value {
    json!({"width": w, "height": h, "deviceScaleFactor": 1, "mobile": false})
}

fn station(l: &str) -> Option<(&str, u32, u32)> {
    let mut p = l.trim().strip_prefix("CARART1 ")?.split(' ');
    let id = p.next().filter(|id| picture_id(id))?;
    let mut side = || p.next()?.parse().ok().filter(|n| (16..=1024).contains(n));
    let (w, h) = (side()?, side()?);
    p.next().is_none().then_some((id, w, h))
}

/// A picture file that the page can show, without any packing.
fn bitmap(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    const HEAD: u32 = 14 + 108;
    let mut b = Vec::with_capacity(HEAD as usize + rgba.len());
    b.extend(b"BM");
    // The file's size, nothing, and where the pixels start; then the second header with its size.
    for v in [HEAD + rgba.len() as u32, 0, HEAD, 108, w, h.wrapping_neg()] {
        b.extend(v.to_le_bytes()); // a negative height counts from the top
    }
    b.extend([1, 0, 32, 0]); // one plane, 32 bits
    // Bit masks for the colours, then the pixels' size, resolution and palette, then the masks.
    for v in [3, rgba.len() as u32, 0, 0, 0, 0, 0xff, 0xff00, 0xff_0000, 0xff00_0000, 0x7352_4742] {
        b.extend(v.to_le_bytes());
    }
    b.resize(HEAD as usize, 0);
    b.extend(rgba);
    b
}

/// `{"<a car's name>": [100, 100, 100]}`, as the page keeps it. Another car's size stays at 100.
pub fn sizes(v: &Value) -> Option<Value> {
    let fine = |name: &str, p: &Value| {
        let plain = (1..=40).contains(&name.len()) && !name.contains(['"', '\\', '{', '}', '[', ']']);
        plain && p.as_array().is_some_and(|p| p.len() == COUNT && p.iter().all(|n| n.as_u64().is_some_and(|n| (50..=200).contains(&n))))
    };
    Some(v.as_object()?.iter().filter(|(k, p)| fine(k, p)).take(40).map(|(k, p)| (k.clone(), p.clone())).collect::<serde_json::Map<_, _>>().into())
}

/// The size asked for, the version, and for which display.
fn greeting(l: &str) -> Option<((u32, u32), u8, usize)> {
    let (version, rest) = l.trim().strip_prefix("CARSCREEN")?.split_once(' ')?;
    let version = version.parse().ok().filter(|v| (1..=4).contains(v))?;
    let n: Vec<u32> = rest.split(' ').map(str::parse).collect::<Result<_, _>>().ok()?;
    let (w, h, display) = match n[..] {
        [w, h] if version < 4 => (w, h, 0),
        [w, h, d] if version == 4 && d < COUNT as u32 => (w, h, d as usize),
        _ => return None,
    };
    [w, h].iter().all(|n| (120..=4096).contains(n)).then_some(((w, h), version, display))
}

fn decode(jpeg: &[u8]) -> Option<Frame> {
    let o = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut d = JpegDecoder::new_with_options(ZCursor::new(jpeg), o);
    let rgba = d.decode().ok()?;
    let (w, h) = d.dimensions()?;
    Some(Frame { width: w as u32, height: h as u32, rgba })
}

/// Turns the game's `{"x","y","down","wheel"}` (0 to 1 across the display) or `{"key"}` into browser input.
fn press(v: &Value, [left, top, w, h]: Area) -> Vec<(&'static str, Value)> {
    if let Some(t) = v["text"].as_str().filter(|t| t.len() <= 64) {
        return t.chars().filter(|c| !c.is_control()).map(|c| ("Input.dispatchKeyEvent", json!({"type": "keyDown", "key": c.to_string(), "text": c.to_string()}))).collect();
    }
    if let (Some("select"), Some(d)) = (v["key"].as_str(), v["down"].as_bool()) {
        // Holding the button is the page's business; a short press also comes as "enter".
        return vec![("Input.dispatchKeyEvent", json!({"type": if d { "keyDown" } else { "keyUp" }, "key": "F17", "code": "F17", "windowsVirtualKeyCode": 128}))];
    }
    if let Some(k) = v["key"].as_str() {
        let (key, code) = match k {
            "up" => ("ArrowUp", 38),
            "down" => ("ArrowDown", 40),
            "left" => ("ArrowLeft", 37),
            "right" => ("ArrowRight", 39),
            "enter" => ("Enter", 13),
            "back" => ("Escape", 27),
            "home" | "menu" => ("Home", 36),
            // Keys no keyboard press makes by accident; link.js knows them.
            "switch" => ("F13", 124),
            "play" => ("F14", 125),
            "previous" => ("F15", 126),
            "next" => ("F16", 127),
            "display" => ("F18", 129),
            "backspace" => ("Backspace", 8),
            _ => return Vec::new(),
        };
        let mut down = json!({"type": "keyDown", "key": key, "code": key, "windowsVirtualKeyCode": code});
        let mut up = down.clone();
        up["type"] = "keyUp".into();
        if key == "Enter" {
            down["text"] = "\r".into();
        }
        return vec![("Input.dispatchKeyEvent", down), ("Input.dispatchKeyEvent", up)];
    }
    // The scroll stick has no place of its own: the middle of the app area stands for it.
    let middle = v["wheel"].is_number().then_some(0.4);
    let (Some(x), Some(y)) = (v["x"].as_f64().or(middle), v["y"].as_f64().or(middle)) else { return Vec::new() };
    let (x, y) = (f64::from(left) + x.clamp(0.0, 1.0) * f64::from(w - 1), f64::from(top) + y.clamp(0.0, 1.0) * f64::from(h - 1));
    let at = |kind: &str, held: bool| json!({"type": kind, "x": x, "y": y, "button": if held { "left" } else { "none" }, "buttons": u8::from(held), "clickCount": 1});
    if let Some(n) = v["wheel"].as_f64() {
        let mut m = at("mouseWheel", false);
        m["deltaX"] = 0.into();
        m["deltaY"] = (-n.clamp(-20.0, 20.0) * 100.0).into();
        return vec![("Input.dispatchMouseEvent", m)];
    }
    let held = v["held"] == true;
    match v["down"].as_bool() {
        Some(true) => vec![("Input.dispatchMouseEvent", at("mouseMoved", false)), ("Input.dispatchMouseEvent", at("mousePressed", true))],
        Some(false) => {
            let mut m = at("mouseReleased", true);
            m["buttons"] = 0.into();
            vec![("Input.dispatchMouseEvent", m)]
        }
        None => vec![("Input.dispatchMouseEvent", at("mouseMoved", held))],
    }
}

fn open(browser: &Path, profile: &Path, title: &str, chip: bool) -> io::Result<(Child, WebSocket<TcpStream>, u16)> {
    let port_file = profile.join("DevToolsActivePort");
    let _ = std::fs::remove_file(&port_file);
    let mut c = Command::new(browser);
    c.args(["--headless=new", "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--hide-scrollbars", "--autoplay-policy=no-user-gesture-required"])
        // The built-in apps: shared with the page without asking, never slowed, and usable without a mouse.
        .arg(format!("--auto-select-tab-capture-source-by-title={title}"))
        .args(["--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows", "--enable-spatial-navigation", "--auto-accept-this-tab-capture"])
        // The play and pause keys of the keyboard are not for the car: it wouldn't know what they changed.
        .arg("--disable-features=HardwareMediaKeyHandling")
        // Windows may enlarge everything, and the websites would be drawn bigger than they show.
        .arg("--force-device-scale-factor=1")
        .args((!chip).then_some("--disable-gpu"))
        .arg(format!("--user-data-dir={}", profile.display()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if cfg!(target_os = "linux") {
        c.arg("--no-sandbox"); // only the test container runs this as root
    }
    let mut child = c.arg("about:blank").spawn()?;
    let began = Instant::now();
    let r = loop {
        match attach(&port_file) {
            Ok(ws) => break Ok(ws),
            Err(e) if began.elapsed() > Duration::from_secs(20) => break Err(e),
            Err(e) if began.elapsed() > Duration::from_secs(4) && matches!(child.try_wait(), Ok(Some(_))) => break Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    if r.is_err() {
        let _ = child.kill();
    }
    Ok((child, r?, port(&port_file)?))
}

fn port(port_file: &Path) -> io::Result<u16> {
    std::fs::read_to_string(port_file)?.lines().next().unwrap_or("").parse().map_err(io::Error::other)
}

fn attach(port_file: &Path) -> io::Result<WebSocket<TcpStream>> {
    let port = port(port_file)?;
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(s, "GET /json/list HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n")?;
    let list = body(&mut BufReader::new(s))?;
    let url = list.as_array().and_then(|a| a.iter().find(|p| p["type"] == "page")).and_then(|p| p["webSocketDebuggerUrl"].as_str());
    let url = url.ok_or_else(|| io::Error::other("the browser has no page"))?;
    let s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_nodelay(true)?;
    let config = tungstenite::protocol::WebSocketConfig::default().max_message_size(None).max_frame_size(None);
    tungstenite::client::client_with_config(url, s, Some(config)).map(|r| r.0).map_err(|e| io::Error::other(e.to_string()))
}

/// The JSON in the browser's answer to a plain request.
pub fn body(r: &mut impl BufRead) -> io::Result<Value> {
    let (mut l, mut n) = (String::new(), 0);
    while r.read_line(&mut l)? > 2 {
        if let Some((k, v)) = l.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            n = v.trim().parse().map_err(io::Error::other)?;
        }
        l.clear();
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b)?;
    Ok(serde_json::from_slice(&b)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greetings() {
        assert_eq!(greeting("CARSCREEN1 1280 574\n"), Some(((1280, 574), 1, 0)));
        assert_eq!(greeting("CARSCREEN2 1280 574\n"), Some(((1280, 574), 2, 0)));
        assert_eq!(greeting("CARSCREEN3 1280 574\n"), Some(((1280, 574), 3, 0)));
        assert_eq!(greeting("CARSCREEN4 1280 574\n"), None);
        assert_eq!(greeting("CARSCREEN4 1280 574 1\n"), Some(((1280, 574), 4, 1)));
        assert_eq!(greeting("CARSCREEN4 1280 574 3\n"), None);
        assert_eq!(greeting("CARSCREEN1 1280 9000\n"), None);
        assert_eq!(greeting("POST / HTTP/1.1\r\n"), None);
    }

    #[test]
    fn sizes_of_displays() {
        let v = json!({"A car": [50, 100, 200], "Another": [50, 100], "A third": [10, 100, 100], "x\"}": [100, 100, 100]});
        assert_eq!(sizes(&v), Some(json!({"A car": [50, 100, 200]})));
        assert_eq!(sizes(&Value::Null), None);
    }

    #[test]
    fn only_what_changed() {
        let old = Frame { width: 100, height: 40, rgba: vec![0; 16000] };
        let mut new = Frame { width: 100, height: 40, rgba: vec![0; 16000] };
        assert!(changed(&old, &new).is_empty());
        for (x, y) in [(0, 0), (5, 20), (99, 39)] {
            new.rgba[(y * 100 + x) * 4] = 9;
        }
        let parts = changed(&old, &new);
        assert_eq!(parts, [[0, 0, 16, 32], [96, 32, 4, 8]]);
        // Put back together, it is the new picture.
        let (b, mut now, mut at) = (pack(&new, &parts), old.rgba, 0);
        for r in parts {
            at += 16;
            for y in r[1]..r[1] + r[3] {
                let (to, n) = (((y * 100 + r[0]) * 4) as usize, (r[2] * 4) as usize);
                now[to..to + n].copy_from_slice(&b[at..at + n]);
                at += n;
            }
        }
        assert!(now == new.rgba && at == b.len());
    }

    #[test]
    fn station_pictures() {
        assert_eq!(station("CARART1 a1 256 128\n"), Some(("a1", 256, 128)));
        assert_eq!(station("CARART1 ../a 256 128\n"), None);
        assert_eq!(station("CARART1 a1 256 4096\n"), None);
        assert_eq!(bitmap(16, 16, &[7; 1024]).len(), 122 + 1024);
    }

    #[test]
    fn presses() {
        assert_eq!(press(&json!({"key": "f4"}), [0, 0, 100, 50]), vec![]);
        let p = press(&json!({"x": 1.5, "y": 0.0, "down": true}), [0, 0, 101, 51]);
        assert_eq!((p[1].1["x"].as_f64(), p[1].1["type"].as_str()), (Some(100.0), Some("mousePressed")));
        let p = press(&json!({"x": 0.5, "y": 0.5}), [0, 574, 101, 51]);
        assert_eq!((p[0].1["x"].as_f64(), p[0].1["y"].as_f64()), (Some(50.0), Some(599.0)));
    }
}
