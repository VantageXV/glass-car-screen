//! The built-in apps: websites in windows of the hidden browser that nobody sees. The page captures
//! each one with its sound, as a call would share a tab, and sends touches and keys back here.

use std::io::{self, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::{Message, WebSocket};

use crate::hidden::{GO_ON, Hidden, halt};
use crate::phone::{Phone, SCREENS};
use crate::views::{Ask, Mouse, Say, Views};

/// Runs in every site before its own scripts. Players keep their elements and buttons to
/// themselves, so this notes them, and it keeps links in the one window there is.
pub const HOOK: &str = include_str!("../ui/site.js");
const BACK: &str = "document.fullscreenElement ? document.exitFullscreen() : history.back()";
const POLL: Duration = Duration::from_millis(700);
/// After a press or a key a site is asked more often, for this long: whether it wants text shows at once then.
const EAGER: Duration = Duration::from_millis(1600);
const SOON: Duration = Duration::from_millis(90);

pub struct Web {
    phone: Arc<Phone>,
    /// Where the page is served, and its key.
    home: String,
    key: String,
    page: Arc<Hidden>,
    /// The websites, where WebView2 runs them. Without it they are windows of the hidden browser.
    pub views: Option<Views>,
    slots: [Mutex<Option<Sender<Do>>>; SCREENS],
    playing: [AtomicBool; SCREENS],
    /// Which window each slot has.
    windows: Mutex<[Option<String>; SCREENS]>,
    /// One capture at a time: the browser finds the window by its title.
    opening: Mutex<()>,
}

enum Do {
    Send(&'static str, Value),
    Go(String),
    /// In points of the picture, and how many of them are one of the site's, in percent.
    Size(u32, u32, u32),
    /// The page has the picture.
    Caught(bool),
    Touch(Value),
    Back,
    Rate(u32),
    Rest(bool),
    Close,
}

impl Web {
    pub fn new(phone: Arc<Phone>, home: String, key: String, page: Arc<Hidden>, views: Option<Views>) -> Self {
        Self { phone, home, key, page, views, slots: Default::default(), playing: Default::default(), windows: Mutex::default(), opening: Mutex::new(()) }
    }

    /// A message from the page. Anything malformed is ignored.
    pub fn handle(self: &Arc<Self>, v: &Value) {
        let Some(s) = v["s"].as_u64().and_then(|s| usize::try_from(s).ok()).filter(|s| *s < SCREENS) else { return };
        let to = |d: Do| {
            if let Some(t) = &*self.slots[s].lock().unwrap() {
                let _ = t.send(d);
            }
        };
        let js = |code: String| Do::Send("Runtime.evaluate", json!({"expression": code, "userGesture": true}));
        match v["op"].as_str().unwrap_or("") {
            "size" => {
                if let Some((w, h)) = size(v) {
                    to(Do::Size(w, h, v["k"].as_u64().map_or(100, |k| k.clamp(25, 400) as u32)));
                }
            }
            "touch" | "scroll" => to(Do::Touch(v.clone())),
            "key" => {
                for (m, p) in key(v["name"].as_str().unwrap_or("")) {
                    to(Do::Send(m, p));
                }
            }
            "text" => {
                if let Some(t) = v["text"].as_str().filter(|t| t.len() <= 300) {
                    to(Do::Send("Input.insertText", json!({"text": t})));
                }
            }
            // Everything in the field.
            "clear" => {
                for (m, p) in clear() {
                    to(Do::Send(m, p));
                }
            }
            "web" => match v["do"].as_str().unwrap_or("") {
                "open" => {
                    if let (Some(u), Some(size)) = (address(&v["url"]), size(v)) {
                        self.open(s, u, size);
                    }
                }
                "go" => {
                    if let Some(u) = address(&v["url"]) {
                        to(Do::Go(u));
                    }
                }
                "rate" => to(Do::Rate(v["n"].as_u64().unwrap_or(30).clamp(1, 60) as u32)),
                "filming" => self.page.film_again(),
                "caught" => to(Do::Caught(v["ok"] == true)),
                "back" => to(Do::Back),
                "reload" => to(Do::Send("Page.reload", json!({}))),
                "close" => to(Do::Close),
                // The page no longer gets its sound or picture, so nobody could stop it by hand.
                "lost" => {
                    println!("built-in app {s}: the capture ended");
                    to(js("window.__car?.pause()".into()));
                }
                c @ ("play" | "pause" | "next" | "previous" | "full" | "small" | "type") => {
                    if matches!(c, "play" | "pause") {
                        println!("built-in app {s}: asked to {c}");
                    }
                    to(js(format!("window.__car?.{c}()")));
                }
                "seek" => {
                    if let Some(t) = v["at"].as_f64().filter(|t| t.is_finite() && *t >= 0.0) {
                        to(js(format!("window.__car?.seek({t})")));
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Says in the log which graphics chip the browser really uses, and for what.
    pub fn tell_chip(&self) -> io::Result<()> {
        let version = get(self.page.port(), "/json/version")?;
        let v = Cdp::open(version["webSocketDebuggerUrl"].as_str().unwrap_or(""))?.call("SystemInfo.getInfo", json!({}))?;
        let g = &v["gpu"];
        let of = |k: &str| g["featureStatus"][k].as_str().unwrap_or("?").to_owned();
        println!("browser draws with: {}", g["auxAttributes"]["glRenderer"].as_str().unwrap_or("?"));
        println!("drawing {}, video {}, {} kinds of video on the chip", of("gpu_compositing"), of("video_decode"), g["videoDecoding"].as_array().map_or(0, Vec::len));
        Ok(())
    }

    pub fn page(&self) -> &Hidden {
        &self.page
    }

    /// Halts the websites, or lets them carry on.
    pub fn rest(&self, on: bool) {
        self.all(|| Do::Rest(on));
    }

    pub fn close_all(&self) {
        self.all(|| Do::Close);
    }

    fn all(&self, what: impl Fn() -> Do) {
        for s in &self.slots {
            if let Some(t) = &*s.lock().unwrap() {
                let _ = t.send(what());
            }
        }
    }

    /// Which of the page's websites are still there.
    pub fn live(&self) -> Vec<bool> {
        self.slots.iter().map(|s| s.lock().unwrap().is_some()).collect()
    }

    fn open(self: &Arc<Self>, s: usize, url: String, size: (u32, u32)) {
        let mut g = self.slots[s].lock().unwrap();
        if let Some(t) = &*g
            && t.send(Do::Go(url.clone())).is_ok()
        {
            return;
        }
        let (to, from) = channel();
        *g = Some(to);
        let me = self.clone();
        std::thread::spawn(move || {
            let mut url = url;
            let mut r;
            loop {
                r = match &me.views {
                    Some(v) => me.view(v, s, &url, size, &from),
                    None => me.run(s, &url, size, &from),
                };
                let mut g = me.slots[s].lock().unwrap();
                me.windows.lock().unwrap()[s] = None;
                // It may have been asked for again while this one closed.
                let again = from.try_iter().filter_map(|d| if let Do::Go(u) = d { Some(u) } else { None }).last();
                match again {
                    Some(u) if r.is_ok() => url = u,
                    _ => {
                        *g = None;
                        break;
                    }
                }
            }
            me.set_playing(s, false);
            me.page.film_again();
            if let Err(e) = r {
                println!("built-in app: {e}");
                me.phone.events.send_json(&json!({"op": "gone", "web": true, "s": s, "why": e.to_string()}));
            }
        });
    }

    /// Closes a window that no slot has, such as one that a site opened: nothing here could stop its sound.
    fn sweep(&self) {
        let Ok(_one) = self.opening.try_lock() else { return };
        let Ok(l) = get(self.page.port(), "/json/list") else { return };
        let ours = self.windows.lock().unwrap().clone();
        for t in l.as_array().into_iter().flatten() {
            let (id, url) = (t["id"].as_str().unwrap_or(""), t["url"].as_str().unwrap_or(""));
            if t["type"] != "page" || !url.starts_with("http") || url.starts_with(&self.home) || ours.iter().flatten().any(|w| w == id) {
                continue;
            }
            println!("built-in apps: closed a window that got away, at {}", host(url));
            let _ = get(self.page.port(), &format!("/json/close/{id}"));
        }
    }

    fn set_playing(&self, s: usize, on: bool) {
        self.playing[s].store(on, Ordering::Relaxed);
        self.phone.web_playing.store(self.playing.iter().any(|p| p.load(Ordering::Relaxed)), Ordering::Relaxed);
    }

    /// What a website says of itself goes to the page, and to the log if it began or stopped playing.
    fn news(&self, s: usize, mut now: Value, told: &mut Value, shown: &mut Value) {
        let Some(o) = now.as_object_mut() else { return };
        o.remove("w");
        o.remove("h");
        if now == *told {
            return;
        }
        self.set_playing(s, now["m"]["playing"] == true);
        let state = json!([host(now["url"].as_str().unwrap_or("")), now["m"]["playing"]]);
        if state != *shown {
            println!("built-in app {s}: {} {}", state[0].as_str().unwrap_or(""), match state[1].as_bool() { Some(true) => "plays", Some(false) => "is paused", None => "has no player" });
            *shown = state;
        }
        let mut out = now.clone();
        out["op"] = "site".into();
        out["s"] = s.into();
        self.phone.events.send_json(&out);
        *told = now;
    }

    /// A website in WebView2, until it closes.
    fn view(&self, views: &Views, s: usize, url: &str, size: (u32, u32), from: &Receiver<Do>) -> io::Result<()> {
        /// Closes it, also after an error.
        struct Shut<'a>(&'a Views, usize);
        impl Drop for Shut<'_> {
            fn drop(&mut self) {
                self.0.ask(self.1, Ask::Close);
            }
        }
        println!("built-in app {s}: opened {}", host(url));
        let (say, said) = channel();
        views.ask(s, Ask::Open { url: url.to_owned(), size, say });
        // No window of the PC has it, so without this it would think that nobody is typing in it.
        views.ask(s, Ask::Tool("Emulation.setFocusEmulationEnabled", json!({"enabled": true})));
        let _shut = Shut(views, s);
        self.phone.events.send_json(&json!({"op": "view", "s": s}));
        let (mut size, mut resting) = (size, false);
        let (mut told, mut shown) = (Value::Null, Value::Null);
        let (mut asked, mut asking, mut eager) = (Instant::now(), false, Instant::now());
        let mut evened = false;
        let (mut ear, mut begun) = ((0, String::new()), None);
        loop {
            let first = match from.recv_timeout(Duration::from_millis(if resting { 100 } else { 15 })) {
                Ok(d) => Some(d),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return Ok(()),
            };
            for d in first.into_iter().chain(from.try_iter()) {
                if stirs(&d) {
                    eager = Instant::now() + EAGER;
                }
                views.ask(s, match d {
                    Do::Send("Page.reload", _) => Ask::Script("location.reload()".into(), false),
                    Do::Send(m, p) => Ask::Tool(m, p),
                    Do::Go(u) => {
                        println!("built-in app {s}: opened {}", host(&u));
                        begun = None;
                        Ask::Go(u)
                    }
                    Do::Size(w, h, k) => {
                        size = (w, h);
                        Ask::Size(w, h, k)
                    }
                    Do::Rate(n) => Ask::Rate(n),
                    Do::Touch(v) => match mouse(&v, size) {
                        Some((m, x, y)) => Ask::Mouse(m, x, y),
                        None => continue,
                    },
                    Do::Back => Ask::Script(BACK.into(), false),
                    Do::Rest(on) => {
                        resting = on;
                        if on {
                            // A page that films itself would not sleep.
                            views.ask(s, Ask::Script("window.__car?.deaf()".into(), false));
                        }
                        begun = None;
                        Ask::Rest(on)
                    }
                    Do::Close => return Ok(()),
                    Do::Caught(_) => continue,
                });
            }
            for w in said.try_iter() {
                match w {
                    Say::Open => {}
                    Say::Script(mut now) => {
                        asking = false;
                        // Every page has to begin with its sound again. Without that it is silent, never loud on the PC.
                        if let Some(o) = now.as_object_mut()
                            && let (Some(e), why) = (o.remove("ear").and_then(|e| e.as_u64()), o.remove("why"))
                        {
                            let state = (e, why.and_then(|w| w.as_str().map(str::to_owned)).unwrap_or_default());
                            if state != ear {
                                match e {
                                    2 => println!("built-in app {s}: its sound goes to the car"),
                                    0 if !state.1.is_empty() => println!("built-in app {s}: no sound: {}", state.1),
                                    _ => {}
                                }
                                ear = state;
                            }
                            if e == 0 && !resting && begun.is_none_or(|b: Instant| b.elapsed() > Duration::from_secs(3)) {
                                begun = Some(Instant::now());
                                views.ask(s, Ask::Tool("Runtime.evaluate", json!({"expression": "void window.__car?.hear()", "userGesture": true})));
                            }
                        }
                        self.news(s, now, &mut told, &mut shown);
                    }
                    Say::Gone(why) => return Err(io::Error::other(why)),
                }
            }
            if !resting && asked.elapsed() > if asking { POLL * 5 } else if Instant::now() < eager { SOON } else { POLL } {
                (asked, asking) = (Instant::now(), true);
                // Only for a game without HDR on a screen with it. Anywhere else a video already looks as it should.
                let even = self.phone.game_hdr() == Some(false) && crate::views::screen_is_hdr();
                if even != evened {
                    println!("built-in app {s}: videos {}", if even { "are kept to the page's colours: Windows has HDR on, the game has it off" } else { "are left as they are" });
                    evened = even;
                }
                views.ask(s, Ask::Script(format!("window.__car?.now({even})"), true));
            }
        }
    }

    fn run(&self, s: usize, url: &str, size: (u32, u32), from: &Receiver<Do>) -> io::Result<()> {
        let version = get(self.page.port(), "/json/version")?;
        let mut all = Cdp::open(version["webSocketDebuggerUrl"].as_str().unwrap_or(""))?;
        let one = self.opening.lock().unwrap();
        let start = json!({"url": format!("{}/slot?k={}", self.home, self.key), "newWindow": true, "width": size.0, "height": size.1});
        let id = all.call("Target.createTarget", start)?["targetId"].as_str().unwrap_or("").to_owned();
        self.windows.lock().unwrap()[s] = Some(id.clone());
        let _close = Close(&mut all, id.clone());
        let mut c = Cdp::open(&format!("ws://127.0.0.1:{}/devtools/page/{id}", self.page.port()))?;
        c.call("Page.enable", json!({}))?;
        c.call("Emulation.setFocusEmulationEnabled", json!({"enabled": true}))?;
        // Sites treat a browser that says it has no window as a robot; this one has a person at it.
        let agent = version["User-Agent"].as_str().unwrap_or("").replace("Headless", "");
        c.call("Emulation.setUserAgentOverride", json!({"userAgent": agent}))?;
        c.call("Page.addScriptToEvaluateOnNewDocument", json!({"source": HOOK}))?;
        c.call("Target.setAutoAttach", inner())?;
        let began = Instant::now();
        while c.value("document.title")? != format!("car-slot-{}", self.key) {
            if began.elapsed() > Duration::from_secs(8) {
                return Err(io::Error::other("the window did not open"));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let window = c.call("Browser.getWindowForTarget", json!({}))?["windowId"].clone();
        let extra = c.value("[outerWidth - innerWidth, outerHeight - innerHeight]")?;
        // What the window has around the site. It changes: sharing adds a notice, for one.
        let mut extra = (extra[0].as_u64().unwrap_or(0) as u32, extra[1].as_u64().unwrap_or(0) as u32);
        let bounds = |(w, h): (u32, u32), extra: (u32, u32)| json!({"windowId": window, "bounds": {"width": w + extra.0, "height": h + extra.1}});
        c.call("Browser.setWindowBounds", bounds(size, extra))?;
        let mut size = size;
        let ask = json!({"expression": format!("carCapture({s})"), "userGesture": true});
        self.page.command("Runtime.evaluate", ask);
        let mut url = url.to_owned();
        loop {
            match from.recv_timeout(Duration::from_secs(12)) {
                Ok(Do::Caught(true)) => break,
                Ok(Do::Go(u)) => url = u,
                Ok(Do::Size(w, h, k)) => {
                    size = plain(w, h, k);
                    c.call("Browser.setWindowBounds", bounds(size, extra))?;
                }
                Ok(Do::Close) => return Ok(()),
                Ok(Do::Caught(false)) | Err(_) => return Err(io::Error::other("the browser did not share the window")),
                Ok(_) => {}
            }
        }
        self.page.film_again();
        // The browser finds a window by its title, so the next one must not find this one.
        c.value("document.title = 'taken'")?;
        drop(one);
        println!("built-in app {s}: opened {}", host(&url));
        c.call("Page.navigate", json!({"url": url}))?;
        let mut forget = true;
        let (mut resized, mut tries) = (Instant::now(), 0);
        let (mut held, mut resting) = (None, false);
        let (mut asked, mut asking, mut told, mut eager) = (Instant::now(), 0, Value::Null, Instant::now());
        let (mut shown, mut sweep) = (Value::Null, Instant::now());
        c.ws.get_ref().set_read_timeout(Some(Duration::from_millis(4)))?;
        loop {
            if let Some(v) = c.read()? {
                if v["id"] == asking {
                    asking = 0;
                    let now = v["result"]["result"]["value"].clone();
                    let real = (now["w"].as_u64().unwrap_or(0) as u32, now["h"].as_u64().unwrap_or(0) as u32);
                    if now.is_object() && real != size && now["full"] == false && resized.elapsed() > POLL && tries < 5 {
                        tries += 1;
                        extra = ((extra.0 + size.0).saturating_sub(real.0).min(400), (extra.1 + size.1).saturating_sub(real.1).min(400));
                        c.send("Browser.setWindowBounds", bounds(size, extra))?;
                        resized = Instant::now();
                    }
                    // Full screen takes the shape of the PC's screen, unless it is told this one.
                    let to = (now["full"] == true).then_some(size);
                    if now.is_object() && to != held {
                        match to {
                            Some((w, h)) => c.send("Emulation.setDeviceMetricsOverride", json!({"width": w, "height": h, "deviceScaleFactor": 0, "mobile": false}))?,
                            None => c.send("Emulation.clearDeviceMetricsOverride", json!({}))?,
                        };
                        held = to;
                    }
                    self.news(s, now, &mut told, &mut shown);
                } else if v["method"] == "Target.attachedToTarget" {
                    // A page from another site inside this one, which may have the player.
                    if v["params"]["targetInfo"]["type"] == "iframe" {
                        let to = &v["params"]["sessionId"];
                        c.send_to(to, "Page.enable", json!({}))?;
                        c.send_to(to, "Page.addScriptToEvaluateOnNewDocument", json!({"source": HOOK}))?;
                        c.send_to(to, "Runtime.evaluate", json!({"expression": HOOK}))?;
                        c.send_to(to, "Target.setAutoAttach", inner())?;
                    }
                } else if v["sessionId"].is_string() {
                    // The rest is about the window itself.
                } else if v["method"] == "Page.javascriptDialogOpening" {
                    // Nobody could see it. Leaving a page is always allowed.
                    let yes = v["params"]["type"] == "beforeunload";
                    c.send("Page.handleJavaScriptDialog", json!({"accept": yes}))?;
                } else if v["method"] == "Page.frameNavigated" && v["params"]["frame"]["parentId"].is_null() {
                    asking = 0;
                    if std::mem::take(&mut forget) {
                        c.send("Page.resetNavigationHistory", json!({}))?; // Back stays in the app
                    }
                } else if v["method"] == "Inspector.targetCrashed" {
                    return Err(io::Error::other("the website stopped"));
                }
            }
            while let Ok(d) = from.try_recv() {
                if stirs(&d) {
                    eager = Instant::now() + EAGER;
                }
                match d {
                    Do::Send(m, p) => {
                        c.send(m, p)?;
                    }
                    Do::Go(u) => {
                        forget = true;
                        println!("built-in app {s}: opened {}", host(&u));
                        c.send("Page.navigate", json!({"url": u}))?;
                    }
                    Do::Size(w, h, k) => {
                        size = plain(w, h, k);
                        (resized, tries) = (Instant::now(), 0);
                        c.send("Browser.setWindowBounds", bounds(size, extra))?;
                    }
                    Do::Touch(v) => {
                        for (m, p) in touch(&v, size) {
                            c.send(m, p)?;
                        }
                    }
                    Do::Back => {
                        c.send("Runtime.evaluate", json!({"expression": BACK}))?;
                    }
                    Do::Rest(on) => {
                        resting = on;
                        if on {
                            for (m, p) in halt() {
                                c.send(m, p)?;
                            }
                        } else {
                            c.send(GO_ON, json!({}))?;
                        }
                        c.ws.get_ref().set_read_timeout(Some(Duration::from_millis(if on { 100 } else { 4 })))?;
                    }
                    Do::Close => {
                        if resting {
                            // A halted page can't answer that it may be closed.
                            c.send(GO_ON, json!({}))?;
                        }
                        return Ok(());
                    }
                    Do::Caught(_) | Do::Rate(_) => {}
                }
            }
            if !resting && sweep.elapsed() > Duration::from_secs(5) {
                sweep = Instant::now();
                self.sweep();
            }
            // An answer that is late still counts: a busy PC would otherwise never be heard.
            if !resting && asked.elapsed() > if asking != 0 { POLL * 5 } else if Instant::now() < eager { SOON } else { POLL } {
                asked = Instant::now();
                asking = c.send("Runtime.evaluate", json!({"expression": "window.__car?.now()", "returnByValue": true}))?;
            }
        }
    }
}

/// Closes the window, also after an error.
struct Close<'a>(&'a mut Cdp, String);

impl Drop for Close<'_> {
    fn drop(&mut self) {
        let _ = self.0.send("Target.closeTarget", json!({"targetId": self.1}));
        std::thread::sleep(Duration::from_millis(50)); // the link must outlive the message
    }
}

/// A link to one window of the browser, or to the whole browser.
struct Cdp {
    ws: WebSocket<TcpStream>,
    id: u64,
}

impl Cdp {
    fn open(url: &str) -> io::Result<Self> {
        let host = url.strip_prefix("ws://").and_then(|u| u.split('/').next()).ok_or_else(|| io::Error::other("no browser link"))?;
        let s = TcpStream::connect(host)?;
        s.set_nodelay(true)?;
        s.set_read_timeout(Some(Duration::from_secs(10)))?;
        let config = tungstenite::protocol::WebSocketConfig::default().max_message_size(None).max_frame_size(None);
        let ws = tungstenite::client::client_with_config(url, s, Some(config)).map_err(|e| io::Error::other(e.to_string()))?.0;
        Ok(Self { ws, id: 0 })
    }

    fn send(&mut self, method: &str, params: Value) -> io::Result<u64> {
        self.id += 1;
        self.ws.send(Message::text(json!({"id": self.id, "method": method, "params": params}).to_string())).map_err(io::Error::other)?;
        Ok(self.id)
    }

    /// To a page inside the one that this link is for.
    fn send_to(&mut self, session: &Value, method: &str, params: Value) -> io::Result<()> {
        self.id += 1;
        self.ws.send(Message::text(json!({"id": self.id, "sessionId": session, "method": method, "params": params}).to_string())).map_err(io::Error::other)
    }

    /// The next message, or nothing when there is none yet.
    fn read(&mut self) -> io::Result<Option<Value>> {
        match self.ws.read() {
            Ok(Message::Text(t)) => serde_json::from_str(&t).map(Some).map_err(io::Error::other),
            Ok(Message::Close(_)) => Err(io::Error::other("the window closed")),
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(io::Error::other(e)),
        }
    }

    /// Sends, and waits for the answer.
    fn call(&mut self, method: &str, params: Value) -> io::Result<Value> {
        let id = self.send(method, params)?;
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(10) {
            if let Some(mut v) = self.read()?
                && v["id"] == id
            {
                if v["error"].is_object() {
                    return Err(io::Error::other(format!("{method}: {}", v["error"]["message"])));
                }
                return Ok(v["result"].take());
            }
        }
        Err(io::Error::other(format!("{method}: no answer")))
    }

    fn value(&mut self, code: &str) -> io::Result<Value> {
        Ok(self.call("Runtime.evaluate", json!({"expression": code, "returnByValue": true}))?["result"]["value"].take())
    }
}

fn get(port: u16, path: &str) -> io::Result<Value> {
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n")?;
    crate::hidden::body(&mut BufReader::new(s.take(1 << 20)))
}

pub fn address(v: &Value) -> Option<String> {
    let u = v.as_str()?;
    ((u.starts_with("https://") || u.starts_with("http://")) && u.len() < 4000 && !u.contains(char::is_whitespace)).then(|| u.to_owned())
}

/// Asks to be told of the pages from other sites inside a page.
fn inner() -> Value {
    json!({"autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true})
}

/// Only the name of the site, for the log: the rest of an address can be private.
fn host(url: &str) -> &str {
    url.split("://").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("")
}

fn size(v: &Value) -> Option<(u32, u32)> {
    let side = |k: &str| v[k].as_u64().filter(|n| (100..=4096).contains(n)).map(|n| n as u32);
    Some((side("w")?, side("h")?))
}

/// A window of the browser shows a site as large as it is by itself.
fn plain(w: u32, h: u32, k: u32) -> (u32, u32) {
    (w * 100 / k, h * 100 / k)
}

/// `x` and `y` are in the picture of `w` by `h` that the page shows.
fn place(v: &Value, (w, h): (u32, u32)) -> Option<(f64, f64)> {
    let on = |k: &str, side: &str, full: u32| Some((v[k].as_f64()? / v[side].as_f64().filter(|s| *s > 0.0)?).clamp(0.0, 1.0) * f64::from(full - 1));
    Some((on("x", "w", w)?, on("y", "h", h)?))
}

fn mouse(v: &Value, size: (u32, u32)) -> Option<(Mouse, i32, i32)> {
    let (x, y) = place(v, size)?;
    let m = if v["op"] == "scroll" {
        Mouse::Wheel((v["v"].as_f64().unwrap_or(0.0).clamp(-20.0, 20.0) * 120.0) as i32)
    } else {
        [Mouse::Down, Mouse::Up, Mouse::Drag, Mouse::Move].get(v["a"].as_u64()? as usize).copied()?
    };
    Some((m, x.round() as i32, y.round() as i32))
}

fn touch(v: &Value, size: (u32, u32)) -> Vec<(&'static str, Value)> {
    let Some((x, y)) = place(v, size) else { return Vec::new() };
    if v["op"] == "scroll" {
        let by = v["v"].as_f64().unwrap_or(0.0).clamp(-20.0, 20.0) * -100.0;
        return vec![("Input.dispatchMouseEvent", json!({"type": "mouseWheel", "x": x, "y": y, "deltaX": 0, "deltaY": by}))];
    }
    let (kind, button, held) = match v["a"].as_u64() {
        Some(0) => ("mousePressed", "left", 1),
        Some(1) => ("mouseReleased", "left", 0),
        Some(2) => ("mouseMoved", "left", 1),
        Some(3) => ("mouseMoved", "none", 0),
        _ => return Vec::new(),
    };
    vec![("Input.dispatchMouseEvent", json!({"type": kind, "x": x, "y": y, "button": button, "buttons": held, "clickCount": 1}))]
}

fn clear() -> Vec<(&'static str, Value)> {
    let all = json!({"type": "rawKeyDown", "key": "a", "code": "KeyA", "windowsVirtualKeyCode": 65, "modifiers": 2, "commands": ["selectAll"]});
    let mut up = all.clone();
    up["type"] = "keyUp".into();
    up.as_object_mut().unwrap().remove("commands");
    [("Input.dispatchKeyEvent", all), ("Input.dispatchKeyEvent", up)].into_iter().chain(key("Backspace")).collect()
}

/// Whether the site may want text after this, or no longer.
fn stirs(d: &Do) -> bool {
    match d {
        Do::Touch(v) => v["a"] == 1,
        Do::Send(m, _) => m.starts_with("Input.") || *m == "Runtime.evaluate",
        Do::Go(_) | Do::Back => true,
        _ => false,
    }
}

fn key(name: &str) -> Vec<(&'static str, Value)> {
    let code = match name {
        "ArrowUp" => 38,
        "ArrowDown" => 40,
        "ArrowLeft" => 37,
        "ArrowRight" => 39,
        "Enter" => 13,
        "Tab" => 9,
        "Backspace" => 8,
        _ => return Vec::new(),
    };
    let mut down = json!({"type": "keyDown", "key": name, "code": name, "windowsVirtualKeyCode": code});
    let mut up = down.clone();
    up["type"] = "keyUp".into();
    if name == "Enter" {
        down["text"] = "\r".into();
    }
    vec![("Input.dispatchKeyEvent", down), ("Input.dispatchKeyEvent", up)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses() {
        for (u, ok) in [("https://a.example/x?y", true), ("file:///c:/x", false), ("javascript:alert(1)", false), ("https://a b", false), ("chrome://settings", false)] {
            assert_eq!(address(&json!(u)).is_some(), ok, "{u}");
        }
    }

    #[test]
    fn touches_are_scaled() {
        let t = touch(&json!({"op": "touch", "a": 0, "x": 500, "y": 250, "w": 1000, "h": 500}), (801, 401));
        assert_eq!((t[0].1["x"].as_f64(), t[0].1["y"].as_f64()), (Some(400.0), Some(200.0)));
        assert!(touch(&json!({"op": "touch", "a": 0, "x": 1, "y": 1, "w": 0, "h": 5}), (800, 400)).is_empty());
    }
}
