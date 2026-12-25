//! Glass car screen: serves the car UI to a window on this PC and joins it to an Android phone.
//! It listens on this PC only, and every request needs the random key made at the start.

mod browser;
mod displays;
mod film;
mod game;
mod guests;
mod hidden;
mod phone;
mod polite;
mod rest;
mod roads;
mod skins;
mod tv;
mod vehicle;
mod views;
mod web;

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use guests::Guests;
use hidden::Hidden;
use phone::{Hub, Phone, Tools};
use roads::Roads;
use views::Views;
use web::Web;
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::{Message, WebSocket};

static PAGE: &str = include_str!("../ui/index.html");
static LINK: &str = include_str!("../ui/link.js");
static OS: &str = include_str!("../ui/os.js");
static DISPLAYS: &str = include_str!("../ui/displays.js");
static PARTS: &str = include_str!("../ui/parts.js");
static CLUSTER: &str = include_str!("../ui/cluster.js");
static SKINS: &str = include_str!("../ui/skins.js");
static CARFN: &str = include_str!("../ui/carfn.js");
static MAPS: &str = include_str!("../ui/maps.js");
static TV: &str = include_str!("../ui/tv.js");
static GUESTS_PAGE: &str = include_str!("../ui/guests.js");
/// What an app has: the script it talks to the car screen with, and the looks.
static SDK: &str = include_str!("../ui/sdk.js");
static SDK_STYLES: &str = include_str!("../ui/sdk.css");
/// The usual port. The page's settings are kept per address, so it should stay the same.
const PORT: u16 = 47815;
static PAGES: AtomicUsize = AtomicUsize::new(0);
static KEY: OnceLock<String> = OnceLock::new();
/// Another key, for the frames of apps: it only opens the folders of apps and skins.
static APP_KEY: OnceLock<String> = OnceLock::new();
static GUESTS: OnceLock<Arc<Guests>> = OnceLock::new();
static WEB: OnceLock<Arc<Web>> = OnceLock::new();
/// Settings and sign-ins, kept apart from the program so that a new version finds them.
static DATA: OnceLock<PathBuf> = OnceLock::new();
/// The folder with the skins, beside the program.
static SKIN_FOLDER: OnceLock<PathBuf> = OnceLock::new();
pub static ROADS: OnceLock<Roads> = OnceLock::new();

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn random() -> io::Result<String> {
    let mut key = [0u8; 16];
    getrandom::fill(&mut key).map_err(io::Error::other)?;
    Ok(key.iter().map(|b| format!("{b:02x}")).collect())
}

fn run() -> io::Result<()> {
    let here = std::env::current_exe()?.parent().map(Path::to_path_buf).unwrap_or_default();
    let folder = std::env::var_os("CAR_SCREEN_SCRCPY").map_or_else(|| here.join("scrcpy"), PathBuf::from);
    let tools = Tools { adb: folder.join(if cfg!(windows) { "adb.exe" } else { "adb" }), server: folder.join("scrcpy-server") };
    for f in [&tools.adb, &tools.server] {
        if !f.is_file() {
            return Err(io::Error::other(format!("missing: {}", f.display())));
        }
    }
    let fresh = random()?;
    let key = KEY.get_or_init(|| fresh);
    let _ = APP_KEY.set(random()?);

    let _ = SKIN_FOLDER.set(std::env::var_os("CAR_SCREEN_SKINS").map_or_else(|| here.join("skins"), PathBuf::from));
    let data = DATA.get_or_init(|| data_folder(&here));
    std::fs::create_dir_all(data)?;
    let _ = ROADS.set(Roads::new(data.clone()));
    // Two at once would share one browser profile, and only one of them would work.
    let for_game = std::env::args().any(|a| a == "--game");
    let listener = TcpListener::bind(("127.0.0.1", PORT)).or_else(|e| if for_game { take_over() } else { Err(e) });
    let listener = listener.map_err(|_| io::Error::other("The car screen is already running: in the game, or in another window. After the game it takes a minute until it has closed."))?;
    let url = format!("http://127.0.0.1:{}/?k={key}#screen", listener.local_addr()?.port());
    let phone = Arc::new(Phone::new(tools));
    let p = phone.clone();
    std::thread::spawn(move || p.watch());
    let p = phone.clone();
    let _ = GUESTS.set(Guests::start(std::env::var_os("CAR_SCREEN_APPS").map_or_else(|| here.join("apps"), PathBuf::from), Box::new(move |v| p.events.send_json(v))));
    // The game starts the program this way: no window, the picture goes to the car's own screen.
    let hidden = if for_game {
        if let Err(e) = polite::after_the_game() {
            println!("could not step behind the game: {e}");
        }
        phone.set_power(std::fs::read_to_string(data.join("power")).map_or(true, |t| t.trim() != "off"));
        let h = Hidden::start(&browser::list()?, data, &url.replace("#screen", "#screen-game"), &format!("car-slot-{key}"), chip(&state()), ours(&state()), larger(&state()), phone.clone())?;
        let home = url.split("/?").next().unwrap_or("").to_owned();
        // One website plays at a time; the end of another's sound doesn't get in between.
        let (p, now) = (phone.clone(), Mutex::new((0, std::time::Instant::now())));
        let sound = move |n, b| {
            let mut g = now.lock().unwrap();
            if g.0 == n || g.1.elapsed() > Duration::from_millis(150) {
                *g = (n, std::time::Instant::now());
                p.play(b);
            }
        };
        let views = Views::start(data, web::HOOK, chip(&state()), Box::new(sound)).inspect_err(|e| println!("no WebView2, so the hidden browser has the websites too: {e}")).ok();
        let _ = WEB.set(Arc::new(Web::new(phone.clone(), home, key.clone(), h.clone(), views)));
        println!("hidden, for the game");
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(8)); // it looks for the chip while it starts
            if let Err(e) = WEB.get().unwrap().tell_chip() {
                println!("the browser does not say what it draws with: {e}");
            }
        });
        leave_with_the_game(h.clone());
        Some(h)
    } else {
        None
    };
    let (p, h) = (phone.clone(), hidden.clone());
    let rest = hidden.as_ref().zip(WEB.get()).map(|(h, w)| rest::Rest::new(phone.clone(), h.clone(), w.clone()));
    std::thread::spawn(move || {
        let press = |v: &serde_json::Value| {
            if let Some(h) = &h {
                h.input(v);
            }
        };
        let tell = |v| match &rest {
            Some(r) => r.heard(v, data),
            None => p.set_game(v),
        };
        if let Err(e) = game::listen(tell, press) {
            println!("the game's time is not available: {e}");
        }
    });
    if hidden.is_some() {
        // the game shows it
    } else if std::env::var_os("CAR_SCREEN_NO_WINDOW").is_some() {
        println!("{url}");
    } else {
        open_window(&url, data)?;
        if std::env::args().any(|a| a == "--demo") {
            // (The way that the game tells it.)
            let s = std::net::UdpSocket::bind(("127.0.0.1", 0))?;
            std::thread::spawn(move || {
                for n in 0u32.. {
                    let _ = s.send_to(demo(f64::from(n) / 10.0).to_string().as_bytes(), ("127.0.0.1", game::PORT));
                    std::thread::sleep(Duration::from_millis(100));
                }
            });
        }
    }
    for s in listener.incoming().flatten() {
        let p = phone.clone();
        std::thread::spawn(move || {
            let _ = serve(s, &p);
        });
    }
    Ok(())
}

/// `--demo`: a made-up drive for the window on the desktop, to try apps and skins without the game. `t` is in seconds.
fn demo(t: f64) -> serde_json::Value {
    // Away from a light, along, and to a stop again, once a minute.
    let at = t % 60.0;
    let speed = if at < 25.0 { 34.0 * (at / 25.0 * std::f64::consts::FRAC_PI_2).sin() } else if at < 45.0 { 34.0 + (at - 25.0).sin() } else if at < 55.0 { 33.0 * (55.0 - at) / 10.0 } else { 0.0 };
    let gear = (speed / 7.0) as i64 + 1;
    let revs = 900.0 + (speed - (gear - 1) as f64 * 7.0) * 620.0 + speed * 25.0;
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    serde_json::json!({
        "v": 1, "min": (1080.0 + t / 2.0) as i64 % 1440, "day": 5, "engine": true, "invehicle": true, "hear": true, "panel": "",
        "car": {
            "name": "Made-up car", "speed": round(speed), "reverse": false, "gear": gear, "rpm": round(revs / 7500.0), "revs": revs.round(), "maxRevs": 7500,
            "fuel": round(1.0 - t / 1800.0 % 1.0), "engineHealth": 0.9, "bodyHealth": 0.75, "left": at > 50.0, "right": (20.0..24.0).contains(&at), "lights": true, "lightsAuto": true, "beam": false,
            "handbrake": at > 56.0, "throttle": if at < 25.0 { 0.8 } else if at < 45.0 { 0.3 } else { 0.0 }, "brake": if (45.0..56.0).contains(&at) { 0.5 } else { 0.0 }, "steer": round((t / 3.0).sin() * 0.3),
            "tyres": [1, 1, 0.8, 1], "doors": [false, false, false, false]
        },
        "fn": { "locked": false, "doors": [0, 0, 0, 0, 0, 0], "windows": [false, false, false, false], "mirrors": "auto", "wipers": "auto", "lights": "auto", "ind": "off", "interior": false, "engine": true }
    })
}

/// What the game's car screen says to one that is open on the desktop. No request of a browser begins like this.
const MAKE_WAY: &str = "CAR-SCREEN-FOR-THE-GAME\n";

/// Has the one on the desktop close, which has the same port, browser and logins, and waits for that.
fn take_over() -> io::Result<TcpListener> {
    println!("another car screen is open: asking it to make way for the game");
    let _ = TcpStream::connect(("127.0.0.1", PORT)).and_then(|mut s| s.write_all(MAKE_WAY.as_bytes()));
    let mut last = io::Error::other("it stays");
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(200));
        match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => return Ok(l),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// The browser with the window on the desktop.
static WINDOW: Mutex<Option<std::process::Child>> = Mutex::new(None);

/// Ends the one on the desktop. The windows to sign in close as if by hand, so that their logins are kept.
fn leave_the_desktop() {
    println!("the game's car screen takes over");
    views::end_sign_in();
    for _ in 0..30 {
        if views::signing_in() == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if let Some(mut w) = WINDOW.lock().unwrap().take() {
        let _ = w.kill();
        let _ = w.wait();
    }
    std::process::exit(0);
}

fn data_folder(here: &Path) -> PathBuf {
    std::env::var_os("CAR_SCREEN_DATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|p| Path::new(&p).join("Glass car screen")))
        .unwrap_or_else(|| here.join("data"))
}

/// The page's settings, as it last sent them.
fn state() -> String {
    std::fs::read_to_string(DATA.get().unwrap().join("settings.json")).ok().filter(|s| serde_json::from_str::<serde_json::Value>(s).is_ok_and(|v| v.is_object())).unwrap_or_else(|| "null".into())
}

/// Whether the person lets the hidden browser use the graphics chip.
fn chip(state: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(state).map_or(true, |v| v["cargpu"] != "off")
}

/// Whether the person has chosen our dash cluster over the car's own.
fn ours(state: &str) -> bool {
    let page = |t: &str| serde_json::from_str::<serde_json::Value>(t).ok();
    page(state).and_then(|v| page(v["cardisp"].as_str()?)).is_some_and(|v| v["cluster"] == true)
}

/// How large the person wants the displays drawn: the game asks for that from the start.
fn larger(state: &str) -> serde_json::Value {
    let page = |t: &str| serde_json::from_str::<serde_json::Value>(t).ok();
    page(state).and_then(|v| page(v["carres"].as_str()?)).and_then(|v| hidden::sizes(&v)).unwrap_or_else(|| serde_json::json!({}))
}

fn save(v: &serde_json::Value) -> io::Result<()> {
    if !v.is_object() || v.to_string().len() > 1 << 20 {
        return Ok(());
    }
    // Written beside the old one first: a crash halfway must not lose both.
    let f = DATA.get().unwrap().join("settings.json");
    let new = f.with_extension("new");
    std::fs::write(&new, v.to_string())?;
    std::fs::rename(new, f)
}

fn leave_with_the_game(h: Arc<Hidden>) {
    std::thread::spawn(move || {
        // Long enough for the game to load, or to come back to its picture link.
        let mut alone = 0;
        while alone < 60 {
            std::thread::sleep(Duration::from_secs(1));
            alone = if h.has_reader() { 0 } else { alone + 1 };
        }
        println!("the game has gone");
        h.stop();
        std::thread::sleep(Duration::from_secs(3));
        std::process::exit(0);
    });
}

/// A plain window of the browser, with its own profile; the program ends with it.
fn open_window(url: &str, here: &Path) -> io::Result<()> {
    let window = browser::first(&browser::list()?, here, |b, profile| {
        std::process::Command::new(b)
            .arg(format!("--app={url}"))
            .arg(format!("--user-data-dir={}", profile.display()))
            .args(["--window-size=1296,759", "--no-first-run", "--disable-background-mode", "--no-default-browser-check", "--autoplay-policy=no-user-gesture-required"])
            .spawn()
    })?;
    *WINDOW.lock().unwrap() = Some(window);
    // It may stay behind without a window, so the open page is what is watched.
    std::thread::spawn(|| {
        let (mut seen, mut gone) = (false, 0);
        while gone < 5 {
            std::thread::sleep(Duration::from_secs(1));
            let open = PAGES.load(Ordering::Relaxed) > 0 || views::signing_in() > 0;
            seen |= open;
            gone = if seen && !open { gone + 1 } else { 0 };
        }
        std::process::exit(0);
    });
    Ok(())
}

fn serve(s: TcpStream, phone: &Arc<Phone>) -> io::Result<()> {
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut line = [0u8; 1024];
    let n = s.peek(&mut line)?;
    let line = String::from_utf8_lossy(&line[..n]).into_owned();
    if line == MAKE_WAY && WEB.get().is_none() {
        leave_the_desktop();
    }
    let target = line.split(' ').nth(1).unwrap_or("").to_owned();
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let key = KEY.get().unwrap();
    // The key is in the path here, because a skin's styles name their files without one.
    if let Some(p) = path.strip_prefix("/skin/").and_then(|p| p.strip_prefix(key.as_str())).and_then(|p| p.strip_prefix('/')) {
        return match skins::file(SKIN_FOLDER.get().unwrap(), p) {
            Some((kind, b)) => answer(s, "200 OK", kind, b),
            None => answer(s, "404 Not Found", "text/plain", "Not found"),
        };
    }
    match path {
        "/car-screen.js" => return answer_with(s, "200 OK", "text/javascript; charset=utf-8", OPEN, SDK),
        "/car-screen.css" => return answer_with(s, "200 OK", "text/css; charset=utf-8", OPEN, SDK_STYLES),
        _ => {}
    }
    // An app's files. It never learns the page's own key, and has no address of its own (`sandbox` in its rules).
    let app_key = APP_KEY.get().unwrap();
    if let Some(p) = path.strip_prefix("/app/").and_then(|p| p.strip_prefix(app_key.as_str())).and_then(|p| p.strip_prefix('/')) {
        return match guests::file(&GUESTS.get().unwrap().apps, SKIN_FOLDER.get().unwrap(), &format!("http://127.0.0.1:{PORT}/app/{app_key}/"), p) {
            Some(f) => answer_with(s, "200 OK", f.kind, &format!("{OPEN}Content-Security-Policy: {}\r\n", f.rules), f.bytes),
            None => answer(s, "404 Not Found", "text/plain", "Not found"),
        };
    }
    if query != format!("k={key}") {
        return answer(s, "403 Forbidden", "text/plain", "Open Glass car screen from its own program.");
    }
    match path {
        "/" => {
            let page = PAGE.replacen("<script>{", &format!("<script>window.CAR='{key}';window.CARAPPS='/app/{app_key}/';window.CARSTATE={};window.CARSITES={};\n{OS}\n{PARTS}\n{DISPLAYS}\n{CLUSTER}\n{CARFN}\n{MAPS}\n{TV}\n{GUESTS_PAGE}\n{SKINS}\n{LINK}</script>\n<script>{{", state().replace('<', "\\u003c"), WEB.get().is_none() && views::available()), 1);
            // (A frame can't take itself elsewhere.)
            answer_with(s, "200 OK", "text/html; charset=utf-8", &format!("X-Frame-Options: DENY\r\nContent-Security-Policy: frame-src http://127.0.0.1:{PORT}/app/{app_key}/\r\n"), &page)
        }
        "/apps" => answer(s, "200 OK", "application/json", guests::list(&GUESTS.get().unwrap().apps).to_string()),
        "/skins" => answer(s, "200 OK", "application/json", skins::list(SKIN_FOLDER.get().unwrap()).to_string()),
        "/slot" => answer(s, "200 OK", "text/html; charset=utf-8", format!("<title>car-slot-{key}</title><body style=background:#000>")),
        "/sound" => {
            let mut ws = accept(s)?;
            ws.get_ref().set_read_timeout(None)?;
            while let Ok(m) = ws.read() {
                if let Message::Binary(b) = m
                    && b.len() % 4 == 0
                {
                    phone.play(b.to_vec());
                }
            }
            Ok(())
        }
        "/film" => {
            let mut ws = accept(s)?;
            ws.get_ref().set_read_timeout(None)?;
            WEB.get().map_or(Ok(()), |w| w.page().watch(&mut ws))
        }
        "/site0" | "/site1" | "/site2" | "/site3" => {
            let Some(v) = WEB.get().and_then(|w| w.views.as_ref()) else { return Ok(()) };
            let picture = &v.pictures[usize::from(path.as_bytes()[5] - b'0')];
            let mut ws = accept(s)?;
            let mut seen = 0;
            loop {
                match picture.next(&mut seen) {
                    Some(p) => ws.send(Message::binary(p)),
                    None => ws.send(Message::Ping(Default::default())), // finds a page that is gone
                }
                .map_err(io::Error::other)?;
            }
        }
        "/events" => {
            let ws = accept(s)?;
            PAGES.fetch_add(1, Ordering::Relaxed);
            let r = events(ws, phone);
            PAGES.fetch_sub(1, Ordering::Relaxed);
            r
        }
        "/video0" | "/video1" | "/video2" | "/video3" => {
            let screen = usize::from(path.as_bytes()[6] - b'0');
            let rx = subscribe(phone.video(screen));
            let mut ws = accept(s)?;
            if let Some(m) = phone.video_size(screen) {
                ws.send(Message::binary(m)).map_err(io::Error::other)?;
            }
            phone.reset_video(screen);
            forward(ws, &rx)
        }
        "/tv" => phone.tv.show(accept(s)?),
        "/audio" => {
            let rx = subscribe(&phone.audio);
            forward(accept(s)?, &rx)
        }
        _ if path.starts_with("/roads/") => match (path[7..].parse(), ROADS.get()) {
            (Ok(from), Some(r)) => answer(s, "200 OK", "application/octet-stream", r.part(from)),
            _ => answer(s, "404 Not Found", "text/plain", ""),
        },
        _ if path.starts_with("/houses/") => match (path[8..].parse(), ROADS.get()) {
            (Ok(from), Some(r)) => answer(s, "200 OK", "application/octet-stream", r.houses(from)),
            _ => answer(s, "404 Not Found", "text/plain", ""),
        },
        _ => match path.strip_prefix("/art/").and_then(|id| phone.station(id).map(|b| ("image/bmp", b)).or_else(|| phone.art(id).map(|b| ("image/jpeg", b)))) {
            Some((kind, b)) => answer(s, "200 OK", kind, b.as_slice()),
            None => answer(s, "404 Not Found", "text/plain", ""),
        },
    }
}

fn take(v: &serde_json::Value, phone: &Arc<Phone>) {
    if v["op"] == "save" {
        if let Err(e) = save(&v["state"]) {
            println!("the settings were not saved: {e}");
        }
    } else if v["op"] == "signin" && WEB.get().is_none() {
        if let Some(u) = web::address(&v["url"]) {
            views::sign_in(DATA.get().unwrap(), u, chip(&state()));
        }
    } else if v["op"] == "waypoint" || v["op"] == "chime" {
        if let Some(r) = ROADS.get() {
            r.order(v);
        }
    } else if v["op"] == "mod" {
        if let Some(g) = GUESTS.get() {
            g.order(v);
        }
    } else if v["op"] == "displays" {
        if let Some(w) = WEB.get() {
            w.page().handle(v);
        }
    } else if v["web"] == true || v["op"] == "web" {
        if let Some(w) = WEB.get() {
            w.handle(v);
        }
    } else {
        phone.handle(v);
    }
}

/// For frames, whose pages have no address: without this they couldn't read their own files.
const OPEN: &str = "Access-Control-Allow-Origin: *\r\n";

fn answer(s: TcpStream, status: &str, kind: &str, body: impl AsRef<[u8]>) -> io::Result<()> {
    answer_with(s, status, kind, "X-Frame-Options: DENY\r\n", body)
}

fn answer_with(mut s: TcpStream, status: &str, kind: &str, more: &str, body: impl AsRef<[u8]>) -> io::Result<()> {
    let mut r = BufReader::new(&s).take(64 << 10);
    let mut l = String::new();
    while r.read_line(&mut l)? > 2 {
        l.clear();
    }
    let body = body.as_ref();
    write!(
        s,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n{more}Connection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(body)
}

fn accept(s: TcpStream) -> io::Result<WebSocket<TcpStream>> {
    #[allow(clippy::result_large_err)]
    let same_page = |req: &Request, res: Response| -> Result<Response, ErrorResponse> {
        let header = |n: &str| req.headers().get(n).and_then(|v| v.to_str().ok()).unwrap_or("");
        if header("origin") == format!("http://{}", header("host")) { Ok(res) } else { Err(ErrorResponse::new(None)) }
    };
    tungstenite::accept_hdr(s, same_page).map_err(|e| io::Error::other(e.to_string()))
}

fn subscribe(h: &Hub) -> Receiver<Arc<Vec<u8>>> {
    let (tx, rx) = sync_channel(240);
    h.add(tx);
    rx
}

fn forward(mut ws: WebSocket<TcpStream>, rx: &Receiver<Arc<Vec<u8>>>) -> io::Result<()> {
    while let Ok(m) = rx.recv() {
        ws.send(Message::binary(m.to_vec())).map_err(io::Error::other)?;
    }
    Ok(())
}

fn events(mut ws: WebSocket<TcpStream>, phone: &Arc<Phone>) -> io::Result<()> {
    let rx = subscribe(&phone.events);
    if let Some(w) = WEB.get() {
        w.page().ask_for_film();
    }
    for v in phone.greeting().into_iter().chain(ROADS.get().map(Roads::greeting).unwrap_or_default()).chain(GUESTS.get().map(|g| g.greeting()).unwrap_or_default()) {
        ws.send(Message::text(v.to_string())).map_err(io::Error::other)?;
    }
    if let Some(w) = WEB.get() {
        ws.send(Message::text(w.page().displays().to_string())).map_err(io::Error::other)?;
        ws.send(Message::text(serde_json::json!({"op": "webs", "live": w.live()}).to_string())).map_err(io::Error::other)?;
    }
    ws.get_ref().set_read_timeout(Some(Duration::from_millis(8)))?;
    loop {
        match ws.read() {
            Ok(Message::Text(t)) => {
                if let Ok(v) = serde_json::from_str(&t) {
                    take(&v, phone);
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(io::Error::other(e)),
        }
        loop {
            match rx.recv_timeout(Duration::ZERO) {
                Ok(m) => ws.send(Message::text(String::from_utf8_lossy(&m).into_owned())).map_err(io::Error::other)?,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }
}
