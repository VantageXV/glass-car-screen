//! The phone link: adb, the scrcpy 5.2 server, and its three sockets.

use crate::vehicle::Orders;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::BASE64_STANDARD as BASE64;
use serde_json::{Value, json};

pub const SCRCPY_VERSION: &str = "5.2";
const MEDIA_JAR: &[u8] = include_bytes!("../phone/media.jar");
const MEDIA_REMOTE: &str = "/data/local/tmp/car-screen-media.jar";
/// The server deletes its own file once it runs, so the app list has a copy of its own.
const LIST_JAR: &str = "/data/local/tmp/car-screen-list.jar";
const RESET_VIDEO: u8 = 17;

pub struct Tools {
    pub adb: PathBuf,
    pub server: PathBuf,
}

impl Tools {
    fn command(&self, serial: Option<&str>) -> Command {
        let mut c = Command::new(&self.adb);
        if let Some(s) = serial {
            c.args(["-s", s]);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // no console window
        }
        c
    }

    fn run(&self, serial: Option<&str>, args: &[&str]) -> io::Result<String> {
        let out = self.command(serial).args(args).stdin(Stdio::null()).output()?;
        if !out.status.success() {
            return Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned()));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

/// What the page is told about the link.
#[derive(Clone, PartialEq, Debug)]
pub enum Status {
    NoPhone,
    Unauthorized,
    Several,
    Connecting,
    Ready(String),
    Failed(String),
}

impl Status {
    pub fn json(&self) -> Value {
        let (s, name) = match self {
            Self::NoPhone => ("none", ""),
            Self::Unauthorized => ("unauthorized", ""),
            Self::Several => ("several", ""),
            Self::Connecting => ("connecting", ""),
            Self::Ready(n) => ("ready", n.as_str()),
            Self::Failed(e) => ("error", e.as_str()),
        };
        json!({"op": "state", "s": s, "name": name})
    }
}

/// Subscribers to one kind of message. A subscriber that falls behind is dropped, and reconnects.
#[derive(Default)]
pub struct Hub(Mutex<Vec<SyncSender<Arc<Vec<u8>>>>>);

impl Hub {
    pub fn add(&self, tx: SyncSender<Arc<Vec<u8>>>) {
        self.0.lock().unwrap().push(tx);
    }
    fn send(&self, m: Vec<u8>) {
        let m = Arc::new(m);
        self.0.lock().unwrap().retain(|t| t.try_send(m.clone()).is_ok());
    }
    pub fn send_json(&self, v: &Value) {
        self.send(v.to_string().into_bytes());
    }
}

/// How many apps can be open at once: each one has a display of its own on the phone.
pub const SCREENS: usize = 4;

/// One app's display: its picture comes out, touches go in.
#[derive(Default)]
struct Screen {
    video: Hub,
    state: Mutex<ScreenState>,
}

#[derive(Default)]
struct ScreenState {
    /// The last video size message, for a page that joins late.
    size: Option<Vec<u8>>,
    control: Option<TcpStream>,
    wanted: Option<(u16, u16)>,
    /// What to open once the display is there.
    app: Option<String>,
    starting: bool,
}

#[derive(Default)]
struct Shared {
    status: Option<Status>,
    apps: Option<Value>,
    media: Option<Value>,
    serial: Option<String>,
    /// Where the phone's part takes play, pause and seek.
    media_in: Option<ChildStdin>,
    art: Option<(String, Arc<Vec<u8>>)>,
}

pub struct Phone {
    tools: Tools,
    pub events: Hub,
    pub audio: Hub,
    screens: [Screen; SCREENS],
    shared: Mutex<Shared>,
    game: Mutex<Option<Value>>,
    /// True while the game plays the phone's sound, and the page must not.
    sound: AtomicBool,
    /// Percent. The game applies it to the car's screen.
    brightness: AtomicU64,
    /// Percent, for the sound of the apps.
    volume: AtomicU64,
    /// The most pictures a second that the page is worth now.
    fps: AtomicU64,
    /// Whether the person has the car screen turned on.
    power: AtomicBool,
    /// True while a text field on the screen is in use.
    typing: AtomicBool,
    /// True while the built-in apps are used, and the phone is left alone.
    local: AtomicBool,
    pub web_playing: AtomicBool,
    /// The last request about the game's radio, and how many there have been.
    radio: Mutex<(String, u64)>,
    /// The page shows the radio's on demand episodes, so the game is to list them.
    demand: AtomicBool,
    /// The game's own TV, and what it is asked for: a channel's id, nothing for any, or "off"; and how loud, in percent.
    pub tv: crate::tv::Tv,
    channel: Mutex<(String, u64)>,
    /// The last orders for the car itself, each with its number.
    vehicle: Mutex<Orders>,
    /// The stations' pictures, from the game. They are never saved.
    stations: Mutex<Vec<(String, Arc<Vec<u8>>)>>,
}

/// What the game's radio can be asked for: also an episode, by its id, and a place in the one that plays, in seconds.
fn radio_order(c: &str) -> bool {
    ["on", "off", "next", "previous"].contains(&c)
        || c.strip_prefix("play ").is_some_and(|id| id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        || c.strip_prefix("seek ").is_some_and(|at| (1..=6).contains(&at.len()) && at.bytes().all(|b| b.is_ascii_digit()))
}

impl Phone {
    pub fn new(tools: Tools) -> Self {
        Self { tools, events: Hub::default(), audio: Hub::default(), screens: Default::default(), shared: Mutex::default(), game: Mutex::default(), sound: AtomicBool::new(false), brightness: AtomicU64::new(100), volume: AtomicU64::new(100), fps: AtomicU64::new(30), power: AtomicBool::new(true), typing: AtomicBool::new(false), local: AtomicBool::new(false), web_playing: AtomicBool::new(false), radio: Mutex::default(), demand: AtomicBool::new(false), tv: Default::default(), channel: Mutex::new(("off".into(), 0)), vehicle: Mutex::new(Orders::new()), stations: Mutex::default() }
    }

    fn set_status(&self, s: Status) {
        let mut g = self.shared.lock().unwrap();
        if g.status.as_ref() != Some(&s) {
            println!("phone: {s:?}");
            self.events.send_json(&s.json());
            g.status = Some(s);
        }
    }

    /// Everything a newly opened page needs.
    pub fn greeting(&self) -> Vec<Value> {
        let g = self.shared.lock().unwrap();
        let mut v = vec![g.status.clone().unwrap_or(Status::NoPhone).json()];
        v.extend(g.apps.clone());
        v.extend(g.media.clone());
        v.extend(self.game.lock().unwrap().clone());
        v.push(json!({"op": "sound", "game": self.sound.load(Ordering::Relaxed)}));
        v
    }

    pub fn sound_to_game(&self, on: bool) {
        self.sound.store(on, Ordering::Relaxed);
        self.events.send_json(&json!({"op": "sound", "game": on}));
    }

    /// Says whether that is a change.
    pub fn set_power(&self, on: bool) -> bool {
        self.power.swap(on, Ordering::Relaxed) != on
    }

    pub fn fps(&self) -> u64 {
        self.fps.load(Ordering::Relaxed)
    }

    /// What the page sets and the game applies.
    pub fn settings(&self) -> Value {
        let r = self.radio.lock().unwrap();
        let playing = self.shared.lock().unwrap().media.as_ref().is_some_and(|m| m["playing"] == true) || self.web_playing.load(Ordering::Relaxed);
        let car = self.vehicle.lock().unwrap().json();
        let tv = self.channel.lock().unwrap();
        let channel = if self.power.load(Ordering::Relaxed) { tv.0.as_str() } else { "off" };
        json!({"tv": channel, "tvvolume": tv.1, "vehicle": car, "brightness": self.brightness.load(Ordering::Relaxed), "radio": r.0, "n": r.1, "playing": playing, "volume": self.volume.load(Ordering::Relaxed), "typing": self.typing.load(Ordering::Relaxed), "fps": self.fps(), "power": self.power.load(Ordering::Relaxed), "demand": self.demand.load(Ordering::Relaxed)})
    }

    /// Whether the game's own picture is HDR, if it says so.
    pub fn game_hdr(&self) -> Option<bool> {
        self.game.lock().unwrap().as_ref()?["hdr"].as_bool()
    }

    pub fn set_game(&self, v: Value) {
        self.events.send_json(&v);
        let was = self.game.lock().unwrap().replace(v.clone()).unwrap_or_default();
        for k in ["engine", "invehicle", "hear", "radio", "power", "show", "tip", "hdr"] {
            if was[k] != v[k] {
                println!("game: {k} {}", v[k]);
            }
        }
    }

    pub fn art(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        self.shared.lock().unwrap().art.as_ref().filter(|a| a.0 == id).map(|a| a.1.clone())
    }

    pub fn station(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        self.stations.lock().unwrap().iter().find(|s| s.0 == id).map(|s| s.1.clone())
    }

    pub fn set_station(&self, id: &str, picture: Vec<u8>) {
        let mut all = self.stations.lock().unwrap();
        all.retain(|s| s.0 != id);
        if all.len() >= 64 {
            all.remove(0);
        }
        all.push((id.into(), Arc::new(picture)));
    }

    pub fn video(&self, screen: usize) -> &Hub {
        &self.screens[screen].video
    }

    pub fn video_size(&self, screen: usize) -> Option<Vec<u8>> {
        self.screens[screen].state.lock().unwrap().size.clone()
    }

    pub fn reset_video(&self, screen: usize) {
        self.control(screen, &[RESET_VIDEO]);
    }

    /// False when that display is not there.
    fn control(&self, screen: usize, m: &[u8]) -> bool {
        let mut g = self.screens[screen].state.lock().unwrap();
        if let Some(c) = g.control.as_mut()
            && c.write_all(m).is_err()
        {
            g.control = None;
        }
        g.control.is_some()
    }

    /// A message from the page. Anything malformed is ignored.
    pub fn handle(self: &Arc<Self>, v: &Value) {
        let Some(screen) = v["s"].as_u64().map_or(Some(0), |s| usize::try_from(s).ok()).filter(|s| *s < SCREENS) else { return };
        match v["op"].as_str() {
            Some("size") => {
                if let (Some(w), Some(h)) = (dimension(&v["w"]), dimension(&v["h"])) {
                    self.screens[screen].state.lock().unwrap().wanted = Some((w, h));
                    self.control(screen, &resize(w, h));
                }
            }
            Some("media") => {
                if let Some(cmd) = media_command(v) {
                    println!("to the phone: {cmd}");
                    self.media(cmd);
                }
            }
            Some("brightness") => {
                if let Some(b) = v["at"].as_u64().filter(|b| (50..=300).contains(b)) {
                    self.brightness.store(b, Ordering::Relaxed);
                }
            }
            Some("volume") => {
                if let Some(n) = v["at"].as_u64().filter(|n| *n <= 100) {
                    self.volume.store(n, Ordering::Relaxed);
                }
            }
            Some("fps") => {
                if let Some(n) = v["at"].as_u64().filter(|n| (5..=30).contains(n)) {
                    self.fps.store(n, Ordering::Relaxed);
                }
            }
            Some("typing") => self.typing.store(v["on"] == true, Ordering::Relaxed),
            Some("mode") => {
                let local = v["local"] == true;
                if self.local.swap(local, Ordering::Relaxed) != local && local {
                    self.drop_link();
                }
            }
            Some("radio") => {
                if let Some(c) = v["cmd"].as_str().filter(|c| radio_order(c)) {
                    let mut r = self.radio.lock().unwrap();
                    *r = (c.into(), r.1 + 1);
                    println!("to the game: radio {c}, number {}", r.1);
                }
            }
            Some("tv") => {
                if let (Some(c), Some(v)) = (crate::tv::order(&v["channel"]), v["volume"].as_u64()) {
                    *self.channel.lock().unwrap() = (c, v.min(100));
                }
            }
            Some("demand") => self.demand.store(v["on"] == true, Ordering::Relaxed),
            Some("vehicle") => {
                if let Some(c) = crate::vehicle::order(&v["cmd"]) {
                    println!("to the game: {}", Value::from(c.clone()));
                    self.vehicle.lock().unwrap().add(c);
                }
            }
            Some("apps") => {
                let me = self.clone();
                std::thread::spawn(move || me.load_apps());
            }
            Some("app") => {
                let (Some(m), Some(app)) = (encode(v), v["app"].as_str()) else { return };
                if !self.control(screen, &m) {
                    self.screens[screen].state.lock().unwrap().app = Some(app.to_owned());
                    self.start_screen(screen);
                }
            }
            _ => {
                if let Some(m) = encode(v) {
                    self.control(screen, &m);
                }
            }
        }
    }

    fn media(self: &Arc<Self>, cmd: String) {
        let mut g = self.shared.lock().unwrap();
        if let Some(i) = g.media_in.as_mut()
            && writeln!(i, "{cmd}").and_then(|()| i.flush()).is_ok()
        {
            return;
        }
        let Some(s) = g.serial.clone().filter(|_| !cmd.starts_with("seek")) else { return };
        let me = self.clone();
        std::thread::spawn(move || me.tools.run(Some(&s), &["shell", "cmd", "media_session", "dispatch", &cmd]));
    }

    fn serial(&self) -> Option<String> {
        self.shared.lock().unwrap().serial.clone()
    }

    fn load_apps(&self) {
        let Some(s) = self.serial() else { return };
        let mut why = String::new();
        for _ in 0..3 {
            match self.list_apps(&s) {
                Ok(l) if !l.is_empty() => {
                    println!("apps: {}", l.len());
                    let v = json!({"op": "apps", "list": l});
                    self.events.send_json(&v);
                    self.shared.lock().unwrap().apps = Some(v);
                    return;
                }
                Ok(_) => why = "the phone listed none".into(),
                Err(e) => why = e.to_string(),
            }
            println!("app list failed: {why}");
            std::thread::sleep(Duration::from_secs(1));
            if self.serial().as_deref() != Some(&s) {
                return;
            }
        }
        // A list that was read before is still good, so it stays.
        let v = json!({"op": "noapps", "why": why});
        self.events.send_json(&v);
        self.shared.lock().unwrap().apps.get_or_insert(v);
    }

    fn list_apps(&self, serial: &str) -> io::Result<Vec<Value>> {
        let s = Some(serial);
        self.tools.run(s, &["push", &self.tools.server.to_string_lossy(), LIST_JAR])?;
        let class = format!("CLASSPATH={LIST_JAR}");
        let t = self.tools.run(s, &["shell", &class, "app_process", "/", "com.genymobile.scrcpy.Server", SCRCPY_VERSION, "list_apps=true"])?;
        Ok(parse_apps(&t))
    }

    /// Looks for a phone for ever, and runs the link while there is one.
    pub fn watch(self: Arc<Self>) {
        loop {
            if self.local.load(Ordering::Relaxed) {
                self.shared.lock().unwrap().status = None;
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
            match self.tools.run(None, &["devices"]).map(|t| pick_device(&t)) {
                Ok(Ok(serial)) => {
                    self.set_status(Status::Connecting);
                    let began = Instant::now();
                    if let Err(e) = self.session(&serial, 0) {
                        println!("link ended: {e}");
                        self.drop_link();
                        let still_there = matches!(self.tools.run(None, &["devices"]).map(|t| pick_device(&t)), Ok(Ok(_)));
                        if still_there && began.elapsed() < Duration::from_secs(15) {
                            self.set_status(Status::Failed(plain(&e)));
                            std::thread::sleep(Duration::from_secs(5));
                        }
                    }
                }
                Ok(Err(s)) => self.set_status(s),
                Err(e) => self.set_status(Status::Failed(format!("adb: {e}"))),
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    fn drop_link(&self) {
        let mut g = self.shared.lock().unwrap();
        *g = Shared { status: g.status.take(), ..Shared::default() };
        drop(g);
        for s in &self.screens {
            let mut g = s.state.lock().unwrap();
            if let Some(c) = &g.control {
                let _ = c.shutdown(Shutdown::Both);
            }
            *g = ScreenState { wanted: g.wanted, starting: g.starting, ..ScreenState::default() };
        }
    }

    /// The first display comes with the link; another one is made when an app is first opened on it.
    fn start_screen(self: &Arc<Self>, screen: usize) {
        let Some(serial) = self.serial().filter(|_| screen > 0) else { return };
        if std::mem::replace(&mut self.screens[screen].state.lock().unwrap().starting, true) {
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let r = me.session(&serial, screen);
            let mut g = me.screens[screen].state.lock().unwrap();
            *g = ScreenState { wanted: g.wanted, ..ScreenState::default() };
            drop(g);
            if let Err(e) = r {
                println!("display {screen} ended: {e}");
                // Unplugging ends every display, and that is said in its own way.
                std::thread::sleep(Duration::from_millis(500));
                if me.serial().as_deref() != Some(&serial) {
                    return;
                }
                me.events.send_json(&json!({"op": "gone", "s": screen, "why": plain(&e)}));
            }
        });
    }

    fn session(self: &Arc<Self>, serial: &str, screen: usize) -> io::Result<()> {
        let s = Some(serial);
        let first = screen == 0;
        // The server deletes its own file once it runs, so each has its own copy.
        let jar = format!("/data/local/tmp/car-screen-{screen}.jar");
        self.tools.run(s, &["push", &self.tools.server.to_string_lossy(), &jar])?;
        let mut id = [0u8; 4];
        getrandom::fill(&mut id).map_err(io::Error::other)?;
        let scid = u32::from_be_bytes(id) & 0x7fff_ffff;
        let port: u16 = self
            .tools
            .run(s, &["forward", "tcp:0", &format!("localabstract:scrcpy_{scid:08x}")])?
            .trim()
            .parse()
            .map_err(io::Error::other)?;
        let (w, h) = self.screens[screen].state.lock().unwrap().wanted.unwrap_or((1240, 952));
        let args = [
            format!("CLASSPATH={jar}"),
            "app_process".into(),
            "/".into(),
            "com.genymobile.scrcpy.Server".into(),
            SCRCPY_VERSION.into(),
            format!("scid={scid:08x}"),
            "log_level=info".into(),
            "tunnel_forward=true".into(),
            // The first one brings the whole phone's sound.
            if first { "audio_codec=raw" } else { "audio=false" }.into(),
            "max_fps=60".into(),
            format!("new_display={w}x{h}/200"),
            "flex_display=true".into(),
            "vd_system_decorations=false".into(),
            "display_ime_policy=local".into(),
            "keep_active=true".into(),
            "clipboard_autosync=false".into(),
        ];
        let child = self.tools.command(s).arg("shell").args(&args).stdin(Stdio::null()).spawn()?;
        let _running = Running { child, tools: &self.tools, serial, port };

        let mut video = connect_first(port)?;
        let audio = if first { Some(TcpStream::connect(("127.0.0.1", port))?) } else { None };
        let control = TcpStream::connect(("127.0.0.1", port))?;
        for t in [Some(&video), audio.as_ref(), Some(&control)].into_iter().flatten() {
            t.set_nodelay(true)?;
        }
        let mut name = [0u8; 64];
        video.read_exact(&mut name)?;
        let name = String::from_utf8_lossy(&name).trim_end_matches('\0').to_owned();

        // Replies we do not use still have to be read, or the phone's side fills up.
        let mut replies = control.try_clone()?;
        std::thread::spawn(move || io::copy(&mut replies, &mut io::sink()));
        let (app, now) = {
            let mut g = self.screens[screen].state.lock().unwrap();
            g.control = Some(control);
            (g.app.take(), g.wanted)
        };
        if let Some((nw, nh)) = now.filter(|n| *n != (w, h)) {
            self.control(screen, &resize(nw, nh));
        }
        if let Some(m) = app.and_then(|a| encode(&json!({"op": "app", "app": a}))) {
            self.control(screen, &m);
        }
        if first {
            self.shared.lock().unwrap().serial = Some(serial.to_owned());
            self.set_status(Status::Ready(name));
        } else if self.serial().as_deref() != Some(serial) {
            return Err(io::Error::other("the phone has gone"));
        }
        if let Some(mut audio) = audio {
            let me = self.clone();
            std::thread::spawn(move || {
                if let Err(e) = me.audio_loop(&mut audio) {
                    println!("sound ended: {e}");
                }
            });
            let me = self.clone();
            std::thread::spawn(move || me.load_apps());
            let (me, mine) = (self.clone(), serial.to_owned());
            std::thread::spawn(move || {
                if let Err(e) = me.media_loop(&mine) {
                    println!("pictures and song length are not available: {e}");
                }
                // The plainer way: title, artist and position only.
                while me.serial().as_deref() == Some(&mine) {
                    me.poll_media(&mine);
                    std::thread::sleep(Duration::from_secs(1));
                }
            });
        }
        self.video_loop(&mut video, screen)
    }

    fn video_loop(&self, s: &mut TcpStream, screen: usize) -> io::Result<()> {
        let codec = read_u32(s)?;
        if codec != 0x6832_3634 {
            return Err(io::Error::other(format!("unexpected video codec {codec:#x}")));
        }
        let to = &self.screens[screen];
        let mut config = Vec::new();
        loop {
            match read_packet(s)? {
                Packet::Size(w, h) => {
                    let mut m = vec![0];
                    m.extend(w.to_be_bytes());
                    m.extend(h.to_be_bytes());
                    to.state.lock().unwrap().size = Some(m.clone());
                    to.video.send(m);
                }
                Packet::Data { config: true, data, .. } => config = data,
                Packet::Data { key, pts, data, .. } => {
                    let mut m = Vec::with_capacity(9 + config.len() + data.len());
                    m.push(if key { 2 } else { 1 });
                    m.extend(pts.to_be_bytes());
                    if key {
                        m.extend(&config);
                    }
                    m.extend(data);
                    to.video.send(m);
                }
            }
        }
    }

    /// Sound for the car: 48 kHz, stereo, 16 bit.
    pub fn play(&self, mut data: Vec<u8>) {
        let v = self.volume.load(Ordering::Relaxed) as f32 / 100.0;
        if v < 1.0 {
            let v = v * v; // ears are not linear
            for s in data.chunks_exact_mut(2) {
                s.copy_from_slice(&((f32::from(i16::from_le_bytes([s[0], s[1]])) * v) as i16).to_le_bytes());
            }
        }
        self.audio.send(data);
    }

    fn audio_loop(&self, s: &mut TcpStream) -> io::Result<()> {
        let codec = read_u32(s)?;
        if codec != 0x0072_6177 {
            return Err(io::Error::other("the phone does not offer its sound"));
        }
        loop {
            if let Packet::Data { config: false, data, .. } = read_packet(s)? {
                self.play(data);
            }
        }
    }

    /// Runs our own small part on the phone (phone/carscreen/Media.java) for as long as it lasts.
    fn media_loop(&self, serial: &str) -> io::Result<()> {
        let s = Some(serial);
        let file = std::env::temp_dir().join("car-screen-media.jar");
        std::fs::write(&file, MEDIA_JAR)?;
        self.tools.run(s, &["push", &file.to_string_lossy(), MEDIA_REMOTE])?;
        let class = format!("CLASSPATH={MEDIA_REMOTE}");
        let mut child = self
            .tools
            .command(s)
            .args(["shell", &class, "app_process", "/", "carscreen.Media"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let ready = lines.by_ref().map_while(Result::ok).any(|l| {
            let ready = l.trim() == "READY";
            if !ready && !l.trim().is_empty() {
                println!("  {l}");
            }
            ready
        });
        if ready {
            println!("media: ready");
            self.shared.lock().unwrap().media_in = input;
            for l in lines.map_while(Result::ok) {
                self.media_line(l.trim());
                if self.serial().as_deref() != Some(serial) {
                    break;
                }
            }
            self.shared.lock().unwrap().media_in = None;
        }
        let _ = child.kill();
        let _ = child.wait();
        Err(io::Error::other(if ready { "it stopped" } else { "it did not start" }))
    }

    fn media_line(&self, l: &str) {
        if let Some((id, data)) = l.strip_prefix("ART ").and_then(|r| r.split_once(' ')) {
            if let Ok(b) = BASE64.decode(data) {
                self.shared.lock().unwrap().art = Some((id.to_owned(), Arc::new(b)));
            }
        } else if let Ok(Value::Object(mut o)) = serde_json::from_str(l) {
            o.insert("op".into(), "media".into());
            for k in ["at", "dur"] {
                if let Some(ms) = o.get(k).and_then(Value::as_f64) {
                    o.insert(k.into(), (ms / 1000.0).into());
                }
            }
            self.set_media(Value::Object(o));
        }
    }

    fn poll_media(&self, serial: &str) {
        let Ok(t) = self.tools.run(Some(serial), &["shell", "cat /proc/uptime; dumpsys media_session"]) else { return };
        self.set_media(parse_media(&t));
    }

    fn set_media(&self, v: Value) {
        let mut g = self.shared.lock().unwrap();
        if g.serial.is_some() && g.media.as_ref() != Some(&v) {
            self.events.send_json(&v);
            if g.media.as_ref().is_none_or(|m| m["playing"] != v["playing"] || m["app"] != v["app"]) {
                println!("phone: {} {}", v["app"], if v["playing"] == true { "plays" } else { "is paused" });
            }
            g.media = Some(v);
        }
    }
}

/// An error in words for the car screen.
fn plain(e: &io::Error) -> String {
    if e.kind() == io::ErrorKind::UnexpectedEof { "The phone closed the connection.".into() } else { e.to_string() }
}

fn media_command(v: &Value) -> Option<String> {
    match v["cmd"].as_str()? {
        c @ ("play" | "pause" | "next" | "previous") => Some(c.to_owned()),
        "seek" => v["at"].as_f64().filter(|a| (0.0..1e6).contains(a)).map(|a| format!("seek {}", (a * 1000.0) as u64)),
        _ => None,
    }
}

struct Running<'a> {
    child: Child,
    tools: &'a Tools,
    serial: &'a str,
    port: u16,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let _ = self.tools.run(Some(self.serial), &["forward", "--remove", &format!("tcp:{}", self.port)]);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// adb accepts before the phone's server listens, so the first byte is what tells.
fn connect_first(port: u16) -> io::Result<TcpStream> {
    for _ in 0..100 {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
            let mut b = [0];
            if s.read_exact(&mut b).is_ok() {
                return Ok(s);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(io::Error::other("the phone did not answer"))
}

fn read_u32(s: &mut impl Read) -> io::Result<u32> {
    let mut b = [0; 4];
    s.read_exact(&mut b)?;
    Ok(u32::from_be_bytes(b))
}

#[derive(Debug, PartialEq)]
enum Packet {
    Size(u32, u32),
    Data { config: bool, key: bool, pts: u64, data: Vec<u8> },
}

fn read_packet(s: &mut impl Read) -> io::Result<Packet> {
    let mut b = [0; 12];
    s.read_exact(&mut b)?;
    let head = u64::from_be_bytes(b[..8].try_into().unwrap());
    let last = u32::from_be_bytes(b[8..].try_into().unwrap());
    if head >> 63 == 1 {
        return Ok(Packet::Size(head as u32, last));
    }
    if last > 32 << 20 {
        return Err(io::Error::other("oversized packet"));
    }
    let mut data = vec![0; last as usize];
    s.read_exact(&mut data)?;
    Ok(Packet::Data { config: head >> 62 & 1 == 1, key: head >> 61 & 1 == 1, pts: head & ((1 << 61) - 1), data })
}

fn pick_device(t: &str) -> Result<String, Status> {
    let rows: Vec<(&str, &str)> = t.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a, b.trim())).collect();
    let ready: Vec<_> = rows.iter().filter(|r| r.1 == "device").collect();
    match ready.as_slice() {
        [one] => Ok(one.0.to_owned()),
        [] if rows.iter().any(|r| r.1 == "unauthorized") => Err(Status::Unauthorized),
        [] => Err(Status::NoPhone),
        _ => Err(Status::Several),
    }
}

/// The server's list: ` - Name      package`, a long name having its package on the next line.
fn parse_apps(t: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let mut long: Option<String> = None;
    for l in t.lines() {
        if let Some(name) = long.take() {
            if is_package(l.trim()) {
                out.push(json!([name, l.trim()]));
            }
        } else if let Some(r) = l.strip_prefix(" - ").or_else(|| l.strip_prefix(" * ")) {
            match r.trim_end().rsplit_once(' ') {
                Some((n, p)) if r.chars().count() > 31 && is_package(p) => out.push(json!([n.trim_end(), p])),
                _ => long = Some(r.trim_end().to_owned()),
            }
        }
    }
    out
}

fn is_package(p: &str) -> bool {
    p.contains('.') && p.len() < 256 && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
}

/// The first session that plays, or else the first that has something to show.
fn parse_media(t: &str) -> Value {
    let up: f64 = t.split_whitespace().next().and_then(|u| u.parse().ok()).unwrap_or(0.0);
    let (mut package, mut state) = (String::new(), (0, 0.0));
    let mut best: Option<(bool, Value)> = None;
    for l in t.lines().map(str::trim) {
        if let Some(p) = l.strip_prefix("package=") {
            package = p.to_owned();
            state = (0, 0.0);
        } else if l.starts_with("state=PlaybackState") {
            let field = |k: &str| {
                let r = &l[l.find(k)? + k.len()..];
                r[..r.find([',', '}', ')']).unwrap_or(r.len())].trim().parse::<f64>().ok()
            };
            let code = l.find("{state=").map(|i| &l[i + 7..]).map_or(0, |r| {
                let n = &r[..r.find([',', '}']).unwrap_or(r.len())];
                let n = n.rsplit_once('(').map_or(n, |(_, b)| b.trim_end_matches(')'));
                n.parse().unwrap_or(0)
            });
            let mut at = field(", position=").unwrap_or(0.0) / 1000.0;
            if code == 3
                && let Some(updated) = field("updated=")
            {
                at += (up - updated / 1000.0).max(0.0) * field("speed=").unwrap_or(1.0);
            }
            state = (code, at.max(0.0));
        } else if let Some(d) = l.strip_prefix("metadata:").and_then(|r| r.split_once("description=")).map(|r| r.1) {
            let mut parts: Vec<&str> = d.split(", ").collect();
            if parts.len() > 2 {
                parts.pop(); // the album
            }
            let artist = if parts.len() > 1 { parts.pop().unwrap() } else { "" };
            let title = parts.join(", ");
            let clean = |s: &str| if s == "null" { String::new() } else { s.to_owned() };
            if clean(&title).is_empty() {
                continue;
            }
            let playing = state.0 == 3;
            if best.as_ref().is_none_or(|b| playing && !b.0) {
                let v = json!({"op": "media", "title": title, "artist": clean(artist), "app": package, "playing": playing, "at": state.1.round()});
                best = Some((playing, v));
            }
        }
    }
    best.map_or(json!({"op": "media"}), |b| b.1)
}

fn dimension(v: &Value) -> Option<u16> {
    // The encoder wants multiples of eight.
    v.as_u64().filter(|n| (200..=2560).contains(n)).map(|n| (n & !7) as u16)
}

fn resize(w: u16, h: u16) -> Vec<u8> {
    let mut m = vec![21];
    m.extend(w.to_be_bytes());
    m.extend(h.to_be_bytes());
    m
}

/// The scrcpy control message for a page's message.
fn encode(v: &Value) -> Option<Vec<u8>> {
    let position = |m: &mut Vec<u8>| {
        m.extend((v["x"].as_i64()? as i32).to_be_bytes());
        m.extend((v["y"].as_i64()? as i32).to_be_bytes());
        m.extend(u16::try_from(v["w"].as_u64()?).ok()?.to_be_bytes());
        m.extend(u16::try_from(v["h"].as_u64()?).ok()?.to_be_bytes());
        Some(())
    };
    let mut m = Vec::new();
    match v["op"].as_str()? {
        "touch" => {
            let action = v["a"].as_u64().filter(|a| *a <= 2)? as u8;
            m.extend([2, action]);
            m.extend(v["id"].as_u64()?.to_be_bytes());
            position(&mut m)?;
            m.extend(if action == 1 { 0u16 } else { 0xffff }.to_be_bytes());
            m.extend([0; 8]);
        }
        "scroll" => {
            m.push(3);
            position(&mut m)?;
            let step = (v["v"].as_f64()?.clamp(-16.0, 16.0) / 16.0 * 32767.0) as i16;
            m.extend(0i16.to_be_bytes());
            m.extend(step.to_be_bytes());
            m.extend([0; 4]);
        }
        "key" => {
            // Back, the arrows, tab, enter and delete: all the page ever sends.
            let code = v["code"].as_u64().filter(|c| [4, 19, 20, 21, 22, 61, 66, 67].contains(c))? as u32;
            for action in [0, 1] {
                m.extend([0, action]);
                m.extend(code.to_be_bytes());
                m.extend([0; 8]);
            }
        }
        "text" => {
            let t = v["text"].as_str().filter(|t| t.len() <= 300)?;
            m.push(1);
            m.extend((t.len() as u32).to_be_bytes());
            m.extend(t.as_bytes());
        }
        "app" => {
            let p = v["app"].as_str().filter(|p| is_package(p))?;
            m.extend([16, p.len() as u8]);
            m.extend(p.as_bytes());
        }
        _ => return None,
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices() {
        let h = "List of devices attached\n";
        assert_eq!(pick_device(h), Err(Status::NoPhone));
        assert_eq!(pick_device(&format!("{h}R5\tunauthorized\n")), Err(Status::Unauthorized));
        assert_eq!(pick_device(&format!("{h}R5\tdevice\r\n")), Ok("R5".into()));
        assert_eq!(pick_device(&format!("{h}R5\tdevice\nR6\tdevice\n")), Err(Status::Several));
    }

    #[test]
    fn apps_with_long_names_and_spaces() {
        let t = format!(
            "[server] INFO: List of apps:\n * {:<30} com.google.android.apps.maps\n - {:<30} com.spotify.music\n - A name that is longer than thirty characters\n   {:30} com.example.long\n",
            "Google Maps", "Spotify", " "
        );
        assert_eq!(
            Value::from(parse_apps(&t)),
            json!([["Google Maps", "com.google.android.apps.maps"], ["Spotify", "com.spotify.music"], ["A name that is longer than thirty characters", "com.example.long"]])
        );
    }

    #[test]
    fn media_prefers_what_plays_and_keeps_commas() {
        let t = "1000.50 3000.0\n  package=com.google.android.youtube\n  state=PlaybackState {state=PAUSED(2), position=5000, buffered position=0, speed=0.0, updated=900000, actions=1}\n  metadata: size=5, description=A video, A channel, null\n  package=com.spotify.music\n  state=PlaybackState {state=3, position=60000, buffered position=0, speed=1.0, updated=990500, actions=1}\n  metadata: size=9, description=Hello, Goodbye, The Band, The Album\n";
        assert_eq!(
            parse_media(t),
            json!({"op":"media","title":"Hello, Goodbye","artist":"The Band","app":"com.spotify.music","playing":true,"at":70.0})
        );
        assert_eq!(parse_media("1.0 1.0\n"), json!({"op": "media"}));
    }

    #[test]
    fn control_messages_have_the_sizes_the_server_reads() {
        let at = |mut v: Value| {
            for (k, n) in [("x", 10), ("y", 20), ("w", 1240), ("h", 952)] {
                v[k] = n.into();
            }
            encode(&v)
        };
        assert_eq!(at(json!({"op":"touch","a":0,"id":1})).unwrap().len(), 32);
        assert_eq!(at(json!({"op":"scroll","v":-1.0})).unwrap().len(), 21);
        assert_eq!(encode(&json!({"op":"key","code":4})).unwrap().len(), 28);
        assert_eq!(encode(&json!({"op":"key","code":26})), None);
        assert_eq!(encode(&json!({"op":"app","app":"com.a.b"})).unwrap(), b"\x10\x07com.a.b");
        assert_eq!(encode(&json!({"op":"app","app":"com.a;reboot"})), None);
        assert_eq!(resize(1240, 952), [21, 4, 216, 3, 184]);
    }

    #[test]
    fn media_commands() {
        assert_eq!(media_command(&json!({"cmd": "seek", "at": 61.5})), Some("seek 61500".into()));
        assert_eq!(media_command(&json!({"cmd": "seek", "at": -1})), None);
        assert_eq!(media_command(&json!({"cmd": "stop\nplay"})), None);
    }

    #[test]
    fn the_radio_is_asked_for_nothing_else() {
        assert!(["on", "next", "play 0a1b2c3d", "seek 0", "seek 1800"].iter().all(|c| radio_order(c)));
        assert!(!["", "play", "play 1", "play \"x\"", "seek -1", "seek 1.5", "louder"].iter().any(|c| radio_order(c)));
    }

    #[test]
    fn packets() {
        let mut b: &[u8] = &[0x80, 0, 0, 1, 0, 0, 4, 216, 0, 0, 3, 184, 0x20, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 1, 7];
        assert_eq!(read_packet(&mut b).unwrap(), Packet::Size(1240, 952));
        assert_eq!(read_packet(&mut b).unwrap(), Packet::Data { config: false, key: true, pts: 9, data: vec![7] });
    }
}
