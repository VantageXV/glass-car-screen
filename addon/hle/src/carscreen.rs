//! The car screen program (`car-screen.exe`): a program of its own that draws
//! what a car's centre screen shows. Here is the game's side of it, with
//! `LARP_DASH_SCREEN=1`; it needs no mod.
//!
//! - Its pictures come over TCP from [`PICTURES`] on this PC ([`follow`]):
//!   we ask for a size once, it sends a picture whenever its own changes. A
//!   thread of ours reads them and keeps the newest ([`picture`]).
//!   A car with several screens has a connection for each
//!   ([`larp_gpu::dashscreen::DISPLAYS`]): the first is always there, has the
//!   program's messages and starts it; the others are open while the player's
//!   car has their screens. The program says which are on, and which of them
//!   the player uses ([`told_by_program`]).
//! - It is started, hidden, if nothing answers there and a path to it is set
//!   (`LARP_CAR_SCREEN_APP`; blank, it is not). It ends by itself a while
//!   after the game goes.
//! - A key or a controller's buttons (F2, LB and RB together, unless the
//!   player chose others: `crate::modules::gameinput::carpad`) let the player
//!   use the screen, in a car on the list whose engine runs: the camera goes
//!   to it (`crate::carcam`), and the mouse, the controller and the keys
//!   chosen for it go to the program ([`take`], sent by `crate::car`) and
//!   not to the game, all at any time. Directions highlight, the mouse and
//!   the right stick after its click have a pointer. The same again, leaving
//!   the car, its engine stopping, a menu, the map or another window ends
//!   it. Refused, it says why on the screen a moment.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use larp_gpu::dashscreen::{App, DISPLAYS, cost};

use crate::modules::gameinput::carpad::{self, Act, Action, Device};

/// The port on 127.0.0.1 the program sends its pictures from.
pub const PICTURES: u16 = 47817;
/// From one try to connect to the next.
const AGAIN: Duration = Duration::from_secs(1);
/// The program says something every second: this long without is gone.
const SILENT: Duration = Duration::from_secs(5);
/// But it may be silent this long before it says the first: it is starting.
const STARTS: Duration = Duration::from_secs(30);
/// How often it is looked meanwhile whether another size is wanted.
const PEEK: Duration = Duration::from_millis(500);
/// A connection this long after the last began to be waited for is with a
/// program that may be another.
const ANOTHER: Duration = Duration::from_secs(10);
/// The least and most pixels a side of a picture.
const SIDES: std::ops::RangeInclusive<u32> = 1..=4096;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Per screen.
static NEWEST: [Mutex<Option<Arc<App>>>; DISPLAYS] = [const { Mutex::new(None) }; DISPLAYS];
/// The size asked for, high in the upper half; 0: the car has no such screen.
static WANTED: [AtomicU64; DISPLAYS] = [const { AtomicU64::new(0) }; DISPLAYS];
/// The version of the greeting the first connection has; 0: it is not there.
static LINK: AtomicU32 = AtomicU32::new(0);

/// The program's newest picture for a screen, none while it is not connected.
pub(crate) fn picture(display: usize) -> Option<Arc<App>> {
    lock(&NEWEST[display]).clone()
}

/// The sizes the screens of the player's car want pictures in: the first
/// keeps its last if the car has none.
pub(crate) fn want(sizes: [Option<(u32, u32)>; DISPLAYS]) {
    for (n, size) in sizes.into_iter().enumerate() {
        if size.is_some() || n > 0 {
            let (wide, high) = size.unwrap_or_default();
            WANTED[n].store(u64::from(high) << 32 | u64::from(wide), Ordering::Relaxed);
        }
    }
}

fn wanted(display: usize) -> (u32, u32) {
    let v = WANTED[display].load(Ordering::Relaxed);
    (v as u32, (v >> 32) as u32)
}

const NEWEST_GREETING: u32 = 4;
/// The first with a connection for each screen.
const SEVERAL: u32 = 4;

/// The greeting after a connection with `version` that ended as `end`; `spoke`:
/// the program said something. Only one that hangs up without a word does not
/// know it: silence is no answer.
fn next_greeting(version: u32, end: &io::Result<()>, spoke: bool) -> u32 {
    use io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionReset, UnexpectedEof};
    match end {
        Ok(()) => version,
        Err(e) if !spoke && [UnexpectedEof, ConnectionReset, ConnectionAborted, BrokenPipe].contains(&e.kind()) => {
            if version > 1 { version - 1 } else { NEWEST_GREETING }
        }
        Err(_) if !spoke => version,
        Err(_) => NEWEST_GREETING,
    }
}

/// Starts the thread that has the program's pictures come.
pub(crate) fn install() {
    want(std::array::from_fn(|n| larp_gpu::dashscreen::picture_size(None, n).filter(|_| n == 0)));
    match larp_core::Config::load().and_then(|c| c.data_subdir("")) {
        Ok(folder) => {
            let file = KEPT.get_or_init(|| folder.join("car-screen.json"));
            choose(kept(file));
        }
        Err(e) => tracing::warn!(error = %e, "car screen: no folder to keep whose gauges the player chose in"),
    }
    for n in 1..DISPLAYS {
        if let Err(e) = std::thread::Builder::new().name(format!("car screen pictures {n}")).spawn(move || another(n)) {
            tracing::warn!(error = %e, screen = n, "car screen: no thread for this screen's pictures: it stays black");
        }
    }
    let started = std::thread::Builder::new().name("car screen pictures".into()).spawn(|| {
        behind_the_game();
        let mut program = Program::from_settings();
        let mut waiting = false;
        // Version 2 of the greeting has messages come too, version 3 changes of
        // a picture, version 4 which screen it is; a program that hangs up at
        // one gets the one before.
        let mut version = NEWEST_GREETING;
        let mut ended = Instant::now();
        loop {
            match TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, PICTURES)), AGAIN) {
                Ok(stream) => {
                    waiting = false;
                    if ended.elapsed() > ANOTHER {
                        version = NEWEST_GREETING;
                    }
                    crate::carart::connected(true);
                    tracing::info!(size = ?wanted(0), version, "car screen: connected to the car screen program");
                    let mut first = true;
                    let mut spoke = false;
                    LINK.store(version, Ordering::Release);
                    if version < SEVERAL {
                        tracing::info!(version, "car screen: an older program that knows one screen: a car's others stay dark, its gauges the title's");
                    }
                    let end = follow(stream, version, 0, || wanted(0), &mut spoke, |app| {
                        if std::mem::take(&mut first) {
                            tracing::info!(wide = app.wide, high = app.high, "car screen: the program's first picture is here");
                        }
                        *lock(&NEWEST[0]) = Some(Arc::new(app));
                    });
                    LINK.store(0, Ordering::Release);
                    forget();
                    crate::carradio::playing(false);
                    crate::carsound::volume(100);
                    TYPING.store(false, Ordering::Relaxed);
                    crate::carart::connected(false);
                    crate::cartv::gone();
                    *lock(&LACKING) = NO_PICTURE;
                    *lock(&NEWEST[0]) = None;
                    // (Another car's screen: the same program, which knows this one.)
                    version = next_greeting(version, &end, spoke);
                    ended = Instant::now();
                    match end {
                        Ok(()) => tracing::info!("car screen: another car's screen, asking for its size"),
                        Err(e) => tracing::warn!(error = %e, "car screen: the program is gone, the screen is black until it is back"),
                    }
                }
                Err(_) => {
                    // (One that hangs up at a greeting still listens.)
                    version = NEWEST_GREETING;
                    if !std::mem::replace(&mut waiting, true) {
                        tracing::info!(port = PICTURES, "car screen: waiting for the car screen program");
                    }
                    if NEEDED.load(Ordering::Acquire) {
                        program.tend();
                    }
                }
            }
            std::thread::sleep(AGAIN);
        }
    });
    if let Err(e) = started {
        tracing::warn!(error = %e, "car screen: no thread for the pictures: the screen stays black");
    }
}

/// Has the pictures of screen `n`, not the first, come while the player's car
/// has it and the first connection is there.
fn another(n: usize) {
    behind_the_game();
    let open = || if LINK.load(Ordering::Acquire) >= SEVERAL { wanted(n) } else { (0, 0) };
    loop {
        if open() == (0, 0) {
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        if let Ok(stream) = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, PICTURES)), AGAIN) {
            tracing::info!(screen = n, size = ?open(), "car screen: connected for another screen of the car");
            let end = follow(stream, SEVERAL, n, open, &mut false, |app| *lock(&NEWEST[n]) = Some(Arc::new(app)));
            *lock(&NEWEST[n]) = None;
            tracing::info!(screen = n, end = ?end.err().map(|e| e.to_string()), "car screen: no more pictures for that screen");
        }
        std::thread::sleep(AGAIN);
    }
}

/// This thread runs where the title's leave room. (Not for one that takes
/// locks they wait for.)
pub(crate) fn behind_the_game() {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    // SAFETY: this thread's own handle.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

/// Waits for the program's first word, up to `most`: false if it is not waited
/// for any more (`still`).
fn speaks(stream: &TcpStream, most: Duration, still: impl Fn() -> bool) -> io::Result<bool> {
    let began = Instant::now();
    stream.set_read_timeout(Some(PEEK.min(most)))?;
    let first = loop {
        match stream.peek(&mut [0]) {
            Ok(0) => break Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(_) => break Ok(true),
            Err(e) if [io::ErrorKind::TimedOut, io::ErrorKind::WouldBlock].contains(&e.kind()) && began.elapsed() < most => {
                if !still() {
                    break Ok(false);
                }
            }
            Err(e) => break Err(e),
        }
    };
    stream.set_read_timeout(Some(SILENT))?;
    first
}

/// Asks for pictures for screen `display` of the size `size` gives and hands each to `put` until
/// the program is gone or silent (an error), or another size is wanted.
/// `spoke`: whether it sent anything we know.
fn follow(mut stream: TcpStream, version: u32, display: usize, size: impl Fn() -> (u32, u32), spoke: &mut bool, mut put: impl FnMut(App)) -> io::Result<()> {
    // (Each screen its own: what changed is known by their order.)
    static NUMBERS: [AtomicU64; DISPLAYS] = [const { AtomicU64::new(1) }; DISPLAYS];
    let next = || NUMBERS[display].fetch_add(1, Ordering::Relaxed);
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(SILENT))?;
    stream.set_write_timeout(Some(SILENT))?;
    let asked = size();
    // The number of the last radio command: the first message's is old.
    let mut last = None;
    // And that of the last one for the car (`crate::carfn`).
    let mut last_fn = None;
    // The picture as it is, for the parts that come after it.
    let mut whole = (0, 0, Vec::new());
    let mut changes = VecDeque::new();
    let which = if version >= SEVERAL { format!(" {display}") } else { String::new() };
    stream.write_all(format!("CARSCREEN{version} {} {}{which}\n", asked.0, asked.1).as_bytes())?;
    if !speaks(&stream, STARTS, || size() == asked)? {
        return Ok(());
    }
    while size() == asked {
        let mut head = [0; 16];
        stream.read_exact(&mut head)?;
        if &head[..4] == b"CSJ1" {
            let long = u32::from_le_bytes([head[12], head[13], head[14], head[15]]) as usize;
            if long > LONGEST {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "too long a message"));
            }
            let mut text = vec![0; long];
            stream.read_exact(&mut text)?;
            *spoke = true;
            if display == 0 {
                let text = String::from_utf8_lossy(&text);
                // (It has an "n" of its own.)
                let (rest, vehicle) = crate::carfn::apart(&text);
                told_by_program(&rest, &mut last);
                if let Some(vehicle) = vehicle {
                    crate::carfn::told_by_program(vehicle, &mut last_fn);
                }
            }
            continue;
        }
        if &head[..4] == b"CSD1" {
            let v = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
            let (count, bytes) = (v(4) as usize, v(12) as usize);
            let wrong = || io::Error::new(io::ErrorKind::InvalidData, "not changes of the picture before");
            if count > MOST_PARTS || bytes > whole.2.len() + count * 16 {
                return Err(wrong());
            }
            let began = Instant::now();
            let mut parts = vec![0; bytes];
            stream.read_exact(&mut parts)?;
            let parts = put_parts(&mut whole.2, whole.0 as usize, &parts).filter(|p| p.len() == count).ok_or_else(wrong)?;
            *spoke = true;
            if parts.is_empty() {
                continue;
            }
            let number = next();
            if changes.len() == App::REMEMBERS {
                changes.pop_front();
            }
            changes.push_back((number, parts.into()));
            let rgba = whole.2.clone();
            cost::spent(cost::Step::Received, began, bytes as u64);
            put(App { number, wide: whole.0, high: whole.1, rgba, changes: changes.iter().cloned().collect() });
            continue;
        }
        let Some((wide, high, bytes)) = header(&head) else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "not a car screen picture"));
        };
        *spoke = true;
        if bytes == 0 {
            continue;
        }
        let began = Instant::now();
        let mut rgba = vec![0; bytes];
        stream.read_exact(&mut rgba)?;
        cost::spent(cost::Step::Received, began, bytes as u64);
        whole = (wide, high, rgba.clone());
        changes.clear();
        put(App { number: next(), wide, high, rgba, changes: Vec::new() });
    }
    Ok(())
}

/// The parts one message may have, at most.
const MOST_PARTS: usize = 1024;

/// Puts parts of a picture `wide` pixels wide on it, and says where they are (x
/// from, y from, x to, y to): each four numbers (x, y, width, height) and its
/// pixels, rows from the top. None, and the picture may be half done, if they
/// are not that.
fn put_parts(rgba: &mut [u8], wide: usize, mut parts: &[u8]) -> Option<Vec<[u32; 4]>> {
    let high = rgba.len() / 4 / wide.max(1);
    let mut all = Vec::new();
    while !parts.is_empty() {
        let (at, rest) = parts.split_at_checked(16)?;
        let [x, y, w, h] = [0, 4, 8, 12].map(|i| u32::from_le_bytes([at[i], at[i + 1], at[i + 2], at[i + 3]]) as usize);
        if w == 0 || h == 0 || x + w > wide || y + h > high {
            return None;
        }
        let (pixels, rest) = rest.split_at_checked(w * h * 4)?;
        for (n, row) in pixels.chunks_exact(w * 4).enumerate() {
            rgba[((y + n) * wide + x) * 4..][..w * 4].copy_from_slice(row);
        }
        all.push([x, y, x + w, y + h].map(|v| v as u32));
        parts = rest;
    }
    Some(all)
}

/// The longest message taken.
const LONGEST: usize = 1 << 16;

/// The player types into a field on the screen.
static TYPING: AtomicBool = AtomicBool::new(false);

/// Whether the keys are the screen's as text now.
pub(crate) fn typing() -> bool {
    on() && TYPING.load(Ordering::Relaxed)
}

/// The brightness asked for, in percent.
static BRIGHTNESS: AtomicU64 = AtomicU64::new(100);

pub(crate) fn brightness() -> f32 {
    BRIGHTNESS.load(Ordering::Relaxed) as f32 / 100.0
}

/// A message of the program: `{"brightness":100,"radio":"next","n":3,"playing":true}`;
/// the radio's command (`crate::carradio`) is a new one when `n` is another
/// than in the connection's `last` message; `playing` is the phone's,
/// `demand` whether it shows the on demand episodes (`crate::ondemand`).
/// `"tv":"0a1b2c3d"` is the TV's channel ("off" without it) and `"tvvolume":80`
/// how loud it is (`crate::cartv`).
/// `"volume":80` is the car radio's own stations' (the program sees to its
/// sound itself), `"typing":true` while a text field is used. `"on":[true,true,
/// false]` are the screens that are on, `"focus":1` the one the player uses,
/// `"edge":true` lets the pointer go from one to the other over their edge.
/// `"cluster"` is whose gauges the player chose ([`gauges`]). `"sizes":{"<a
/// car's name>":[150,100,100]}` is how large they want its screens' pictures, in
/// percent ([`larp_gpu::dashscreen::sizes`]).
fn told_by_program(text: &str, last: &mut Option<u64>) {
    if let Some(yes) = flag(text, "playing") {
        crate::carradio::playing(yes);
    }
    if let Some(yes) = flag(text, "demand") {
        crate::ondemand::shown(yes);
    }
    if let Some(channel) = word(text, "tv") {
        crate::cartv::ask(channel, number(text, "tvvolume"));
    }
    if let Some(n) = number(text, "n")
        && last.replace(n).is_some_and(|was| was != n)
        && let Some(what) = word(text, "radio")
    {
        crate::carradio::ask(what);
    }
    if let Some(ours) = flag(text, "cluster") {
        CHOSE.store(true, Ordering::Release);
        choose(Some(ours));
    }
    if let Some(on) = list(text, "on") {
        // (An older program: it says what has a picture only.)
        if !CHOSE.load(Ordering::Acquire) {
            choose(None);
        }
        let on = on.iter().take(DISPLAYS).enumerate().fold(0, |all, (n, &on)| all | u8::from(on) << n);
        if ON.swap(on, Ordering::AcqRel) != on {
            tracing::info!(on = format!("{on:03b}"), "car screen: the screens that are on, the last digit the first");
            settle();
        }
    }
    if let Some(yes) = flag(text, "edge") {
        EDGE.store(yes, Ordering::Release);
    }
    if let Some(n) = number(text, "focus").filter(|&n| n < DISPLAYS as u64)
        && u64::from(FOCUS.swap(n as u8, Ordering::AcqRel)) != n
    {
        go_to(n as usize);
    }
    if let Some(percent) = number(text, "volume") {
        crate::carsound::volume(percent.min(100) as u32);
    }
    if let Some(yes) = flag(text, "power") {
        KNOWS_POWER.store(true, Ordering::Relaxed);
        // As it was left the last time; from then on it is ours to say.
        if !SETTLED.swap(true, Ordering::AcqRel) {
            POWER.store(yes, Ordering::Release);
            tracing::info!(on = yes, "car screen: as it was left the last time");
        }
    }
    if let Some((_, sizes)) = text.split_once("\"sizes\":{") {
        let sizes = sizes.split_once('}').map_or(sizes, |s| s.0);
        for (model, name) in larp_gpu::dashscreen::cars() {
            larp_gpu::dashscreen::sizes(model, percents(sizes, name));
        }
    }
    if let Some(yes) = flag(text, "typing")
        && TYPING.swap(yes, Ordering::Relaxed) != yes
    {
        tracing::info!(yes, "car screen: a text field is used");
    }
    if let Some(percent) = number(text, "brightness").map(|p| p.clamp(50, 300))
        && BRIGHTNESS.swap(percent, Ordering::Relaxed) != percent
    {
        tracing::info!(percent, "car screen: the brightness asked for");
    }
    if let Some(fps) = number(text, "fps").map(|f| f.clamp(4, 30))
        && FPS.swap(fps, Ordering::Relaxed) != fps
    {
        tracing::info!(fps, "car screen: the pictures a second asked for");
    }
}

/// How often a second the screen may change, as the program asks.
static FPS: AtomicU64 = AtomicU64::new(30);

pub(crate) fn fps() -> u32 {
    FPS.load(Ordering::Relaxed) as u32
}

/// The whole number under `name` in a flat JSON object.
fn number(text: &str, name: &str) -> Option<u64> {
    let rest = text.split_once(&format!("\"{name}\""))?.1.trim_start().strip_prefix(':')?.trim_start();
    rest[..rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len())].parse().ok()
}

/// The true or false under `name` in a flat JSON object.
fn flag(text: &str, name: &str) -> Option<bool> {
    let rest = text.split_once(&format!("\"{name}\""))?.1.trim_start().strip_prefix(':')?.trim_start();
    [("true", true), ("false", false)].into_iter().find(|(word, _)| rest.starts_with(word)).map(|(_, yes)| yes)
}

/// The trues and falses in the list under `name` in a flat JSON object.
fn list(text: &str, name: &str) -> Option<Vec<bool>> {
    let quoted = format!("\"{name}\"");
    // (It may be a text elsewhere: then no list follows.)
    let mut from = text.match_indices(&quoted).filter_map(|(at, _)| {
        text[at + quoted.len()..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('[')?.split_once(']')
    });
    from.next()?.0.split(',').map(|v| match v.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }).collect()
}

/// The numbers in the list under `name`, one for each screen: 100 where none is.
fn percents(text: &str, name: &str) -> [u32; DISPLAYS] {
    let list = text.split_once(&format!("\"{name}\":[")).and_then(|s| s.1.split_once(']')).map_or("", |s| s.0);
    let mut all = list.split(',').map(|v| v.trim().parse().unwrap_or(100));
    std::array::from_fn(|_| all.next().unwrap_or(100))
}

/// The text without marks under `name` in a flat JSON object.
fn word<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let rest = text.split_once(&format!("\"{name}\""))?.1.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(rest.split_once('"')?.0)
}

/// A picture's width, height and bytes (none: only a sign of life).
fn header(head: &[u8; 16]) -> Option<(u32, u32, usize)> {
    let v = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let (wide, high, bytes) = (v(4), v(8), v(12));
    let whole = SIDES.contains(&wide) && SIDES.contains(&high) && wide * high * 4 == bytes;
    (&head[..4] == b"CSF1" && (bytes == 0 || whole)).then_some((wide, high, bytes as usize))
}

/// The program, started by us or not at all.
struct Program {
    path: Option<PathBuf>,
    running: Option<Child>,
    started: Option<Instant>,
    /// Starts left.
    left: u32,
}

impl Program {
    fn from_settings() -> Self {
        let setting = std::env::var("LARP_CAR_SCREEN_APP").unwrap_or_default();
        let path = located(&setting, std::env::current_exe().ok().as_deref());
        if path.is_none() {
            tracing::info!("car screen: no program is set to be started (LARP_CAR_SCREEN_APP)");
        }
        Self { path, running: None, started: None, left: 3 }
    }

    /// Starts the program if it does not run: again half a minute after the
    /// last time at the earliest, three times in all.
    fn tend(&mut self) {
        let Some(path) = &self.path else { return };
        if let Some(child) = &mut self.running {
            match child.try_wait() {
                Ok(Some(status)) => {
                    tracing::warn!(%status, "car screen: the car screen program ended");
                    self.running = None;
                }
                _ => return,
            }
        }
        if self.left == 0 || self.started.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
            return;
        }
        if !path.is_file() {
            tracing::warn!(path = %path.display(), "car screen: the car screen program was not found, check LARP_CAR_SCREEN_APP");
            *lock(&LACKING) = "its program was not found (the car-screen folder is not where car_screen.txt says)";
            self.path = None;
            return;
        }
        self.left -= 1;
        self.started = Some(Instant::now());
        match start(path) {
            Ok(child) => {
                tracing::info!(path = %path.display(), pid = child.id(), "car screen: started the car screen program");
                self.running = Some(child);
            }
            Err(e) => tracing::warn!(path = %path.display(), error = %e, "car screen: the car screen program did not start"),
        }
    }
}

fn start(path: &Path) -> io::Result<Child> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut c = Command::new(path);
    // What it says goes into our log, if there is one.
    let says = || if tracing::enabled!(tracing::Level::INFO) { Stdio::from(io::stderr()) } else { Stdio::null() };
    c.arg("--game").stdin(Stdio::null()).stdout(says()).stderr(says()).creation_flags(CREATE_NO_WINDOW);
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        c.current_dir(folder);
    }
    c.spawn()
}

/// The path a setting names: as it is, or from the build's folder (`exe` is
/// in its `bin`) if it is not a full one; none if blank.
fn located(setting: &str, exe: Option<&Path>) -> Option<PathBuf> {
    let name = setting.trim().trim_matches('"').trim();
    if name.is_empty() {
        return None;
    }
    let path = Path::new(name);
    match exe.and_then(Path::parent).and_then(Path::parent) {
        Some(build) if !path.is_absolute() => Some(build.join(path)),
        _ => Some(path.to_owned()),
    }
}

// The mouse on the screen.

const NO_PICTURE: &str = "its program has sent no picture yet";
/// Why there is no picture while there is none.
static LACKING: Mutex<&str> = Mutex::new(NO_PICTURE);

pub(crate) fn lacking() -> &'static str {
    *lock(&LACKING)
}

/// How the screen is used: not at all, with a controller's buttons, or with
/// the pointer.
static MODE: AtomicU8 = AtomicU8::new(OFF);
const OFF: u8 = 0;
const PAD: u8 = 1;
const CURSOR: u8 = 2;
/// The keyboard's key started it, not a controller.
static BY_KEY: AtomicBool = AtomicBool::new(false);
/// The controller was used last, not the keyboard or the mouse.
static WITH_PAD: AtomicBool = AtomicBool::new(false);
/// When its use began, until the camera was looked after.
static BEGAN: Mutex<Option<Instant>> = Mutex::new(None);
/// How large the picture is to the mouse: counts across and down.
const COUNTS: (u32, u32) = (1280, 574);

/// That of a screen: the others as wide, in their own shape.
fn counts(display: usize) -> (u32, u32) {
    match wanted(display) {
        (wide, high) if display > 0 && wide > 0 => (COUNTS.0, (COUNTS.0 * high / wide).max(1)),
        _ => COUNTS,
    }
}

/// The screens of the player's car, and those the program says are on: a bit
/// each.
static HAS: AtomicU8 = AtomicU8::new(1);
static ON: AtomicU8 = AtomicU8::new(1);
/// Whether the pointer goes over the edge between two.
static EDGE: AtomicBool = AtomicBool::new(false);
/// The screen the program said last is used.
static FOCUS: AtomicU8 = AtomicU8::new(0);
/// The program told of a screen left shorter than this ago has not heard of the
/// next yet.
const HEARD: Duration = Duration::from_millis(400);

/// The screens of the player's car.
pub(crate) fn screens(there: [bool; DISPLAYS]) {
    let has = there.iter().enumerate().fold(0, |all, (n, &on)| all | u8::from(on) << n);
    // (With no car known, those of the last.)
    if has != 0 && HAS.swap(has, Ordering::AcqRel) != has {
        settle();
    }
}

/// Those of them that are on. A car's only one is always.
fn on_now() -> u8 {
    let has = HAS.load(Ordering::Acquire);
    if has.count_ones() == 1 { has } else { has & ON.load(Ordering::Acquire) }
}

pub(crate) fn shows(display: usize) -> bool {
    on_now() & 1 << display != 0
}

/// The screen the player uses, or would.
pub(crate) fn here() -> usize {
    lock(&HAND).display
}

/// The one to use first: the program's, if it is on.
fn first() -> usize {
    let (on, focus) = (on_now(), usize::from(FOCUS.load(Ordering::Acquire)));
    if on & 1 << focus != 0 || on == 0 { if on == 0 { 0 } else { focus } } else { on.trailing_zeros() as usize }
}

/// If the screen used is off now, another is.
fn settle() {
    let first = first();
    let mut hand = lock(&HAND);
    if !shows(hand.display) {
        hand.change(first, MODE.load(Ordering::Acquire) == CURSOR);
    }
}

/// The program has the player use another screen.
fn go_to(display: usize) {
    let mut hand = lock(&HAND);
    // (It says after us where the pointer went by itself.)
    let late = hand.crossed.is_some_and(|t| t.elapsed() < HEARD);
    if shows(display) && hand.display != display && !late {
        hand.change(display, MODE.load(Ordering::Acquire) == CURSOR);
        let screen = display;
        tracing::info!(screen, "car screen: the player uses this screen now");
    }
}

/// Whose gauges the player chose, in every car: 1 the title's, 2 ours, 0 not
/// known.
static GAUGES: AtomicU8 = AtomicU8::new(0);
/// The program connected now has said it.
static CHOSE: AtomicBool = AtomicBool::new(false);

/// Whether the gauges are to be ours, whatever the car and the program do. None:
/// not known, they are while there is a picture for them.
pub(crate) fn gauges() -> Option<bool> {
    match GAUGES.load(Ordering::Acquire) {
        0 => None,
        n => Some(n == 2),
    }
}

/// Remembers it, for the next start too.
fn choose(ours: Option<bool>) {
    let new = ours.map_or(0, |ours| 1 + u8::from(ours));
    if GAUGES.swap(new, Ordering::AcqRel) == new {
        return;
    }
    tracing::info!(?ours, "car screen: whether the gauges are to be ours, in every car");
    if let Some(Err(e)) = KEPT.get().map(|file| keep(file, ours)) {
        tracing::warn!(error = %e, "car screen: whose gauges the player chose is not kept for the next start");
    }
}

/// The file it is in, beside what the title keeps.
static KEPT: OnceLock<PathBuf> = OnceLock::new();

fn keep(file: &Path, ours: Option<bool>) -> io::Result<()> {
    let Some(ours) = ours else {
        return std::fs::remove_file(file).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) });
    };
    // (Whole or not at all.)
    let new = file.with_extension("new");
    std::fs::write(&new, format!("{{\"cluster\":{ours}}}\n"))?;
    std::fs::rename(new, file)
}

fn kept(file: &Path) -> Option<bool> {
    flag(&std::fs::read_to_string(file).ok()?, "cluster")
}

/// The program is gone, and what it said of the screens but the player's choice.
fn forget() {
    CHOSE.store(false, Ordering::Release);
    ON.store(1, Ordering::Release);
    EDGE.store(false, Ordering::Release);
    FOCUS.store(0, Ordering::Release);
    settle();
}

/// Whether the pointer goes from the upper screen to the one below it and back.
fn joined() -> bool {
    EDGE.load(Ordering::Acquire) && on_now() & 3 == 3
}
/// The player is in a car on the list, whether or not its screen can be used.
static LISTED: AtomicBool = AtomicBool::new(false);
/// And its engine runs: the screen can be switched on and off.
static RUNS: AtomicBool = AtomicBool::new(false);
/// The message shown, by its number, and since when.
static NOTICE: Mutex<Option<(u64, Instant)>> = Mutex::new(None);
/// How long that is.
const READ: Duration = Duration::from_millis(3500);
/// Whether the screen can be used now, and if not, why.
static CAN: Mutex<Result<(), &str>> = Mutex::new(Err("the player is in no car yet"));
static HAND: Mutex<Hand> = Mutex::new(Hand::new());
/// Since when select is held.
static SELECT: Mutex<Option<Instant>> = Mutex::new(None);
/// Held shorter than this, it is an "enter" too.
const PRESS: Duration = Duration::from_millis(500);

/// The pointer, and what the program has not been told yet.
struct Hand {
    /// The screen it is on.
    display: usize,
    at: [f32; 2],
    /// It goes over the edge to the next ([`joined`]), and when it last did.
    joined: bool,
    crossed: Option<Instant>,
    held: bool,
    moved: bool,
    /// Of the wheel, less than a notch.
    turned: i32,
    told: Vec<String>,
}

impl Hand {
    const fn new() -> Self {
        Self { display: 0, at: [0.5; 2], joined: false, crossed: None, held: false, moved: false, turned: 0, told: Vec::new() }
    }

    /// `extra` where the pointer is.
    fn say(&mut self, extra: &str) {
        // (More than the program is told in a second: it is not being sent.)
        if self.told.len() < 256 {
            let on = if self.display == 0 { String::new() } else { format!(",\"display\":{}", self.display) };
            self.told.push(format!("{{\"v\":1,\"input\":{{\"x\":{:.4},\"y\":{:.4}{on}{extra}}}}}", self.at[0], self.at[1]));
        }
        self.moved = false;
    }

    fn go(&mut self, dx: i32, dy: i32, (wide, high): (u32, u32)) {
        self.by(dx as f32 / wide.max(1) as f32, dy as f32 / high.max(1) as f32);
    }

    fn by(&mut self, x: f32, y: f32) {
        self.at[0] = (self.at[0] + x).clamp(0.0, 1.0);
        let to = self.at[1] + y;
        // (What is dragged stays on its screen.)
        let next = match self.display {
            0 if to > 1.0 => Some((1, to - 1.0)),
            1 if to < 0.0 => Some((0, to + 1.0)),
            _ => None,
        };
        let next = next.filter(|_| self.joined && !self.held);
        if let Some((display, _)) = next {
            (self.display, self.crossed) = (display, Some(Instant::now()));
        }
        self.at[1] = next.map_or(to, |n| n.1).clamp(0.0, 1.0);
        self.moved = true;
    }

    /// To the middle of another screen; `seen`: there is a pointer.
    fn change(&mut self, display: usize, seen: bool) {
        self.button(false);
        (self.display, self.at, self.moved) = (display, [0.5; 2], seen);
    }

    fn button(&mut self, down: bool) {
        if down != self.held {
            // Where it was dragged to, before it is let go there.
            if self.moved && self.held {
                self.say(",\"held\":true");
            }
            self.held = down;
            self.say(if down { ",\"down\":true" } else { ",\"down\":false" });
        }
    }

    fn wheel(&mut self, delta: i32) {
        self.turned += delta;
        let notches = self.turned / 120;
        self.turned -= notches * 120;
        if notches != 0 {
            self.say(&format!(",\"wheel\":{notches}"));
        }
    }

    fn key(&mut self, name: &str) {
        self.plain(&format!("\"key\":\"{name}\""));
    }

    /// An input with no place.
    fn plain(&mut self, what: &str) {
        if self.told.len() < 256 {
            self.told.push(format!("{{\"v\":1,\"input\":{{{what}}}}}"));
        }
    }

    fn take(&mut self) -> Vec<String> {
        if self.moved {
            self.say(if self.held { ",\"held\":true" } else { "" });
        }
        std::mem::take(&mut self.told)
    }
}

/// What the log has of an input: a key by its name, or that the pointer's button
/// went down or up. Not where, not what is typed, no movement.
fn for_the_log(told: &str) -> Option<&str> {
    if let Some((_, key)) = told.split_once("\"key\":\"") {
        // (Select is told down and up.)
        return key.split('"').next().filter(|_| !told.contains("\"down\":false"));
    }
    let click = told.contains("\"x\":");
    match () {
        () if click && told.contains("\"down\":true") => Some("click"),
        () if click && told.contains("\"down\":false") => Some("click ends"),
        () => None,
    }
}

/// Whether the screen is used.
pub(crate) fn on() -> bool {
    MODE.load(Ordering::Acquire) != OFF
}

/// Whether the keyboard's key started that.
pub(crate) fn by_key() -> bool {
    BY_KEY.load(Ordering::Relaxed)
}

/// What the program is told of it.
pub(crate) fn panel() -> &'static str {
    match MODE.load(Ordering::Acquire) {
        PAD => "pad",
        CURSOR => "cursor",
        _ => "",
    }
}

/// The short names of what is pressed for each on the device used last.
pub(crate) fn labels() -> [(&'static str, &'static str); 7] {
    let pad = WITH_PAD.load(Ordering::Relaxed);
    let device = if pad { Device::Pad } else { Device::Keys };
    let name = |action| carpad::bindings().name(action, device);
    let pointer = !pad && MODE.load(Ordering::Acquire) == CURSOR;
    [
        ("select", if pointer { "Click" } else { name(Action::Select) }),
        ("back", name(Action::Back)),
        ("menu", name(Action::Menu)),
        ("play", name(Action::Play)),
        ("cursor", if pad { name(Action::Cursor) } else { "Mouse" }),
        ("power", carpad::bindings().hold_name(device)),
        ("display", if on_now().count_ones() > 1 { name(Action::Display) } else { "" }),
    ]
}

/// Whether the player has the screen on: [`switch`].
static POWER: AtomicBool = AtomicBool::new(true);
/// Whether that is known: the player switched it, or the program told how it
/// was left the last time.
static SETTLED: AtomicBool = AtomicBool::new(false);
/// Whether the program knows of it, and draws the tip.
static KNOWS_POWER: AtomicBool = AtomicBool::new(false);
/// The program is started from the first car with a screen on.
static NEEDED: AtomicBool = AtomicBool::new(false);
/// When the player was last told how to switch the screen on.
static TIP: Mutex<Option<Instant>> = Mutex::new(None);
/// How long that stays.
const TIPS: Duration = Duration::from_secs(3);
/// The toggle's key that is down, and since when.
static KEY: Mutex<Option<(usize, Instant)>> = Mutex::new(None);
/// Why the screen cannot be used if only its power is off.
pub(crate) const IS_OFF: &str = "the screen is off";
pub(crate) const ENGINE_OFF: &str = "the engine is off";

/// What of the screen is wanted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct On {
    pub power: bool,
    /// Its picture or its sound: it is on, and the player is in the car or near
    /// it with its engine running.
    pub show: bool,
    /// How to switch it on is to be read there.
    pub tip: bool,
}

impl On {
    /// `near`: the player hears a car with a screen.
    pub(crate) fn now(near: bool) -> Self {
        Self { power: power(), show: near && power(), tip: near && tip() }
    }
}

pub(crate) fn power() -> bool {
    POWER.load(Ordering::Acquire)
}

pub(crate) fn tip() -> bool {
    let mut tip = lock(&TIP);
    tip.take_if(|t| t.elapsed() >= TIPS);
    tip.is_some()
}

pub(crate) fn needed() {
    NEEDED.store(true, Ordering::Release);
}

/// How long the toggle is held to switch the screen on or off.
pub(crate) fn hold() -> Duration {
    static HOLD: OnceLock<Duration> = OnceLock::new();
    *HOLD.get_or_init(|| {
        let set = std::env::var("LARP_CAR_SCREEN_HOLD_MS").ok().and_then(|v| v.trim().parse().ok());
        Duration::from_millis(set.unwrap_or(700u64).clamp(300, 5000))
    })
}

/// The toggle was held: the screen goes on or off.
fn switch() {
    SETTLED.store(true, Ordering::Release);
    let on = !POWER.fetch_xor(true, Ordering::AcqRel);
    *lock(&TIP) = None;
    tracing::info!(on, "car screen: the player switched it");
    if !on {
        // (At once: not only when the car is looked at again.)
        *lock(&CAN) = Err(IS_OFF);
        end(IS_OFF);
    }
}

/// The toggle was pressed shortly: whether the screen is used now.
fn pressed(by_key: bool) -> bool {
    let can = *lock(&CAN);
    if power() || can.is_err_and(|why| why != IS_OFF) {
        return used(by_key);
    }
    WITH_PAD.store(!by_key, Ordering::Relaxed);
    *lock(&TIP) = Some(Instant::now());
    tracing::info!("car screen: the player is told how to switch it on");
    if !KNOWS_POWER.load(Ordering::Relaxed) || picture(0).is_none() {
        let device = if by_key { Device::Keys } else { Device::Pad };
        say(&format!("it is off. Hold {} to switch it on", carpad::bindings().hold_name(device)));
    }
    false
}

/// The toggle's key `vk` goes down.
pub(crate) fn key_down(vk: usize) {
    if RUNS.load(Ordering::Relaxed) {
        *lock(&KEY) = Some((vk, Instant::now()));
    } else {
        used(true);
    }
}

/// A key goes up: whether that was a short press of the toggle's, and whether
/// the screen is used now.
pub(crate) fn key_up(vk: usize) -> Option<bool> {
    lock(&KEY).take_if(|k| k.0 == vk)?;
    Some(pressed(true))
}

/// Switches the screen if the toggle's key was held long enough. (A key let go
/// in another window does not count.)
fn key_held(down: impl Fn(usize) -> bool) {
    let held = lock(&KEY).take_if(|k| k.1.elapsed() >= hold());
    if held.is_some_and(|k| down(k.0)) && RUNS.load(Ordering::Relaxed) {
        WITH_PAD.store(false, Ordering::Relaxed);
        switch();
    }
}

/// The screen the pointer is on and where, while there is one.
pub(crate) fn pointer() -> Option<(usize, [f32; 2])> {
    (MODE.load(Ordering::Acquire) == CURSOR).then(|| {
        let hand = lock(&HAND);
        (hand.display, hand.at)
    })
}

/// What the program is to be told, in order.
pub(crate) fn take() -> Vec<String> {
    let mut hand = lock(&HAND);
    let told = hand.take();
    for what in told.iter().filter_map(|t| for_the_log(t)) {
        tracing::info!(what, screen = hand.display, "car screen: input");
    }
    told
}

/// Whether the screen can be used from now on (and if not, why); ends its use
/// if it cannot. `listed`: the player is in a car on the list.
pub(crate) fn can(now: Result<(), &'static str>, listed: bool) {
    *lock(&CAN) = now;
    LISTED.store(listed, Ordering::Relaxed);
    RUNS.store(listed && now != Err(ENGINE_OFF), Ordering::Relaxed);
    if let Err(why) = now {
        end(why);
    }
}

/// Whether screens show the program at all.
pub(crate) fn in_use_here() -> bool {
    larp_gpu::dashscreen::source() == Some(larp_gpu::dashscreen::Source::App)
}

/// Whether this virtual key starts and ends the use of the screen.
pub(crate) fn key(vk: usize) -> bool {
    in_use_here() && carpad::bindings().toggles(vk)
}

/// The key (`by_key`) or a controller asks for the screen, or gives it back:
/// whether it is used now.
fn used(by_key: bool) -> bool {
    if on() {
        end(if by_key { "the key" } else { "the controller" });
        return false;
    }
    let can = *lock(&CAN);
    if let Err(why) = can {
        refused(why);
        return false;
    }
    {
        let display = first();
        let mut hand = lock(&HAND);
        *hand = Hand { display, told: std::mem::take(&mut hand.told), ..Hand::new() };
    }
    BY_KEY.store(by_key, Ordering::Relaxed);
    WITH_PAD.store(!by_key, Ordering::Relaxed);
    *lock(&BEGAN) = Some(Instant::now());
    set(if by_key { CURSOR } else { PAD });
    tracing::info!(by_key, "car screen: the player uses the screen now");
    true
}

fn set(mode: u8) {
    MODE.store(mode, Ordering::Release);
}

/// Says in the log and for a moment on the screen why the screen cannot be
/// used now.
fn refused(why: &str) {
    tracing::info!(why, "car screen: it cannot be used now");
    say(why);
}

fn say(why: &str) {
    use larp_gpu::overlay::{Band, Panel, Row, Span, Tone, show_notice};
    let span = Span { column: 0, text: format!("Car screen: {why}"), tone: Tone::Text };
    let panel = Panel { columns: 1, rows: vec![Row { band: Band::Plain, spans: vec![span] }] }.fit(1);
    *lock(&NOTICE) = Some((show_notice(panel), Instant::now()));
}

/// Takes away a message that was there long enough, and says it if the
/// camera did not come along.
pub(crate) fn tidy() {
    // SAFETY: a plain query.
    key_held(|vk| unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk as i32) } < 0);
    let late = lock(&BEGAN).take_if(|t| t.elapsed() >= Duration::from_millis(600)).is_some();
    if late && on() && crate::carcam::allowed() && !crate::carcam::moves() {
        say("the camera only goes to it in first-person view");
    }
    let mut notice = lock(&NOTICE);
    if let Some((number, _)) = notice.take_if(|n| n.1.elapsed() >= READ) {
        larp_gpu::overlay::hide_notice(number);
    }
}

/// The mouse and the controller are the game's again.
pub(crate) fn end(why: &str) {
    if MODE.swap(OFF, Ordering::AcqRel) != OFF {
        lock(&HAND).button(false);
        select(false, false);
        tracing::info!(why, "car screen: the player drives on");
    }
}

/// Select goes down or up; `presses`: a short press is one.
fn select(down: bool, presses: bool) {
    let since = std::mem::replace(&mut *lock(&SELECT), down.then(Instant::now));
    if !down && since.is_none() {
        return;
    }
    let mut hand = lock(&HAND);
    hand.plain(&format!("\"key\":\"select\",\"down\":{down}"));
    if !down && presses && since.is_some_and(|t| t.elapsed() < PRESS) {
        hand.key("enter");
    }
}

/// What the controller and the keyboard have to know.
pub(crate) fn now() -> carpad::Now {
    let mode = MODE.load(Ordering::Acquire);
    carpad::Now {
        can: lock(&CAN).is_ok(),
        listed: LISTED.load(Ordering::Relaxed),
        used: mode != OFF,
        cursor: mode == CURSOR,
        typing: typing(),
        hold: RUNS.load(Ordering::Relaxed),
        several: on_now().count_ones() > 1,
    }
}

/// Does what the controller or the keyboard asks.
pub(crate) fn act(device: Device, act: Act) {
    if on() {
        WITH_PAD.store(device == Device::Pad, Ordering::Relaxed);
    }
    match act {
        Act::Toggle => {
            pressed(false);
        }
        Act::Power => {
            WITH_PAD.store(true, Ordering::Relaxed);
            switch();
        }
        Act::Why => {
            let can = *lock(&CAN);
            if let Err(why) = can {
                refused(why);
            }
        }
        _ if !on() => {}
        Act::End(why) => end(why),
        Act::Key(name) => {
            let mut hand = lock(&HAND);
            // A direction highlights: the pointer has gone.
            if matches!(name, "up" | "down" | "left" | "right") {
                hand.button(false);
                set(PAD);
            }
            hand.key(name);
        }
        Act::Wheel(n) if pointer().is_some() => lock(&HAND).wheel(n * 120),
        Act::Wheel(n) => lock(&HAND).plain(&format!("\"wheel\":{n}")),
        Act::Move(x, y) => {
            let mut hand = lock(&HAND);
            let (wide, high) = counts(hand.display);
            hand.joined = joined();
            hand.by(x, y * wide as f32 / high as f32);
        }
        Act::Press(down) => lock(&HAND).button(down),
        Act::Select(down) => select(down, true),
        Act::Cursor => {
            lock(&HAND).button(false);
            set(if pointer().is_some() { PAD } else { CURSOR });
        }
    }
}

/// The mouse moved this far: whether the screen took it.
pub(crate) fn motion(dx: i32, dy: i32) -> bool {
    match MODE.load(Ordering::Acquire) {
        OFF => return false,
        // (A knock at the desk brings no pointer.)
        PAD if dx.saturating_abs().saturating_add(dy.saturating_abs()) < 4 => return true,
        PAD => set(CURSOR),
        _ => {}
    }
    WITH_PAD.store(false, Ordering::Relaxed);
    let mut hand = lock(&HAND);
    let size = counts(hand.display);
    hand.joined = joined();
    hand.go(dx, dy, size);
    true
}

/// A window message while the player types on the screen: whether it is the
/// screen's. Characters come as the keyboard's layout makes them.
pub(crate) fn typed(message: u32, wparam: usize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    /// The first half of a character of two.
    static HALF: Mutex<Option<u16>> = Mutex::new(None);
    if !typing() {
        return false;
    }
    match message {
        wm::WM_CHAR => {
            let unit = wparam as u16;
            let mut half = lock(&HALF);
            if (0xd800..0xdc00).contains(&unit) {
                *half = Some(unit);
                return true;
            }
            let units = half.take().filter(|_| (0xdc00..0xe000).contains(&unit)).into_iter().chain([unit]);
            for c in char::decode_utf16(units).flatten().filter(|c| !c.is_control()) {
                let c = if matches!(c, '"' | '\\') { format!("\\{c}") } else { c.to_string() };
                lock(&HAND).plain(&format!("\"text\":\"{c}\""));
            }
        }
        wm::WM_DEADCHAR => {}
        // (The toggle leaves the screen; F keys are other programs'.)
        wm::WM_KEYDOWN if key(wparam) || (0x70..=0x87).contains(&wparam) => return false,
        wm::WM_KEYDOWN => {
            let name = match wparam {
                0x08 => "backspace",
                0x0d => "enter",
                0x1b => "back",
                0x25 => "left",
                0x26 => "up",
                0x27 => "right",
                0x28 => "down",
                _ => return true,
            };
            WITH_PAD.store(false, Ordering::Relaxed);
            lock(&HAND).key(name);
        }
        _ => return false,
    }
    true
}

/// A window message: whether the screen took it.
pub(crate) fn message(message: u32, wparam: usize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    if !on() {
        return false;
    }
    match message {
        wm::WM_LBUTTONDOWN | wm::WM_LBUTTONDBLCLK => lock(&HAND).button(true),
        wm::WM_LBUTTONUP => lock(&HAND).button(false),
        wm::WM_RBUTTONDOWN | wm::WM_RBUTTONDBLCLK => lock(&HAND).key("back"),
        wm::WM_MOUSEWHEEL => lock(&HAND).wheel(i32::from((wparam >> 16) as u16 as i16)),
        wm::WM_RBUTTONUP
        | wm::WM_MOUSEMOVE
        | wm::WM_MOUSEHWHEEL
        | wm::WM_MBUTTONDOWN
        | wm::WM_MBUTTONUP
        | wm::WM_MBUTTONDBLCLK
        | wm::WM_XBUTTONDOWN
        | wm::WM_XBUTTONUP
        | wm::WM_XBUTTONDBLCLK => {}
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::net::TcpListener;

    fn head(wide: u32, high: u32, bytes: u32) -> Vec<u8> {
        [&b"CSF1"[..], &wide.to_le_bytes(), &high.to_le_bytes(), &bytes.to_le_bytes()].concat()
    }

    /// A stand-in for the program: reads the first line, then writes `sends`,
    /// a moment apart, and closes.
    fn program(sends: Vec<Vec<u8>>) -> (TcpStream, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let to = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut line = String::new();
            io::BufReader::new(s.try_clone().unwrap()).read_line(&mut line).unwrap();
            for b in sends {
                let _ = s.write_all(&b);
                std::thread::sleep(Duration::from_millis(5));
            }
            line
        });
        (to, t)
    }

    #[test]
    fn the_log_has_what_is_pressed_and_not_what_is_typed() {
        let mut h = Hand::new();
        h.go(3, 4, (100, 100));
        h.button(true);
        h.button(false);
        h.wheel(120);
        h.plain("\"key\":\"select\",\"down\":true");
        h.plain("\"key\":\"select\",\"down\":false");
        h.key("play");
        h.plain("\"text\":\"a\"");
        let told = h.take();
        assert_eq!(told.iter().filter_map(|t| for_the_log(t)).collect::<Vec<_>>(), ["click", "click ends", "select", "play"]);
    }

    #[test]
    fn pictures_come_whole_and_signs_of_life_are_none() {
        let one: Vec<u8> = (0..200 * 210 * 4).map(|i| i as u8).collect();
        let mut first = head(200, 210, one.len() as u32);
        first.extend(&one);
        // In pieces: the header cut, the pixels cut.
        let sends = vec![first[..7].to_vec(), first[7..5000].to_vec(), first[5000..].to_vec(), head(200, 210, 0), head(0, 0, 0), first.clone()];
        let (stream, t) = program(sends);
        let mut got = Vec::new();
        let mut spoke = false;
        let end = follow(stream, 1, 0, || (1280, 574), &mut spoke, |a| got.push(a));
        assert!(end.unwrap_err().kind() == io::ErrorKind::UnexpectedEof && spoke);
        assert_eq!(t.join().unwrap(), "CARSCREEN1 1280 574\n");
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|a| (a.wide, a.high) == (200, 210) && a.rgba == one) && got[0].number < got[1].number);
    }

    #[test]
    fn parts_go_on_the_picture_before_and_wild_ones_end_it() {
        let parts = |all: &[([u32; 4], u8)]| {
            let body: Vec<u8> = all
                .iter()
                .flat_map(|(r, v)| [r.iter().flat_map(|n| n.to_le_bytes()).collect(), vec![*v; (r[2] * r[3] * 4) as usize]].concat())
                .collect();
            [&b"CSD1"[..], &(all.len() as u32).to_le_bytes(), &[0; 4], &(body.len() as u32).to_le_bytes(), &body].concat()
        };
        let one = [head(8, 6, 8 * 6 * 4), vec![1; 8 * 6 * 4]].concat();
        let (stream, t) = program(vec![one.clone(), parts(&[([0, 0, 2, 1], 7), ([6, 4, 2, 2], 9)]), parts(&[([1, 0, 1, 1], 3)])]);
        let mut got = Vec::new();
        assert!(follow(stream, 3, 0, || (8, 6), &mut false, |a| got.push(a)).is_err());
        t.join().unwrap();
        let at = |a: &App, x: usize, y: usize| a.rgba[(y * 8 + x) * 4];
        assert_eq!(got.len(), 3);
        assert_eq!([at(&got[1], 0, 0), at(&got[1], 1, 0), at(&got[1], 2, 0), at(&got[1], 6, 4), at(&got[1], 7, 5), at(&got[1], 5, 4)], [7, 7, 1, 9, 9, 1]);
        let changes: Vec<_> = got[2].changes.iter().map(|c| (c.0, c.1.to_vec())).collect();
        assert_eq!(changes, [(got[1].number, vec![[0, 0, 2, 1], [6, 4, 8, 6]]), (got[2].number, vec![[1, 0, 2, 1]])]);
        assert_eq!([at(&got[2], 0, 0), at(&got[2], 1, 0), at(&got[2], 7, 5)], [7, 3, 9]);
        let short = [&b"CSD1"[..], &1u32.to_le_bytes(), &[0; 4], &17u32.to_le_bytes(), &[0; 8], &[1, 0, 0, 0, 1, 0, 0, 0, 5]].concat();
        let miscounted = [&b"CSD1"[..], &2u32.to_le_bytes(), &[0; 4], &20u32.to_le_bytes(), &[0; 8], &[1, 0, 0, 0, 1, 0, 0, 0, 5, 5, 5, 5]].concat();
        for bad in [parts(&[([0, 0, 9, 1], 1)]), parts(&[([7, 0, 2, 1], 1)]), parts(&[([0, 5, 1, 2], 1)]), parts(&[([0, 0, 0, 1], 1)]), short, miscounted] {
            let (stream, t) = program(vec![one.clone(), bad]);
            let mut got = 0;
            assert_eq!(follow(stream, 2, 0, || (8, 6), &mut false, |_| got += 1).unwrap_err().kind(), io::ErrorKind::InvalidData);
            assert_eq!(got, 1);
            t.join().unwrap();
        }
        // None before.
        let (stream, t) = program(vec![parts(&[([0, 0, 1, 1], 1)])]);
        assert_eq!(follow(stream, 2, 0, || (8, 6), &mut false, |_| panic!()).unwrap_err().kind(), io::ErrorKind::InvalidData);
        t.join().unwrap();
    }

    #[test]
    fn what_is_no_picture_ends_the_connection_and_takes_no_memory() {
        for bad in [head(1280, 574, 1280 * 574 * 4 - 1), head(1 << 16, 1 << 16, 0xffff_fff0), head(0, 5, 20), head(SIDES.end() + 1, 1, (SIDES.end() + 1) * 4), b"HTTP/1.1 400 Bad".to_vec()] {
            assert!(header(bad[..].try_into().unwrap()).is_none());
            let (stream, t) = program(vec![bad]);
            let end = follow(stream, 2, 0, || (1280, 574), &mut false, |_| panic!("no picture"));
            assert_eq!(end.unwrap_err().kind(), io::ErrorKind::InvalidData);
            t.join().unwrap();
        }
        assert_eq!(header(head(1280, 574, 1280 * 574 * 4)[..].try_into().unwrap()), Some((1280, 574, 1280 * 574 * 4)));
    }

    #[test]
    fn messages_come_between_pictures_and_a_wild_one_ends_it() {
        let say = |text: &str| [&b"CSJ1"[..], &[0; 8], &(text.len() as u32).to_le_bytes(), text.as_bytes()].concat();
        let sends = vec![say(r#"{"brightness": 180,"radio":"next","n":7,"fps":16}"#), head(1, 1, 4), vec![1, 2, 3, 4], say("{}"), say(r#"{"brightness":9000}"#)];
        let (stream, t) = program(sends);
        let mut got = 0;
        let mut seen = Vec::new();
        let end = follow(stream, 2, 0, || (1280, 574), &mut false, |_| {
            got += 1;
            seen.push(brightness());
        });
        assert_eq!((end.unwrap_err().kind(), got), (io::ErrorKind::UnexpectedEof, 1));
        assert_eq!(t.join().unwrap(), "CARSCREEN2 1280 574\n");
        assert_eq!((seen, brightness(), fps()), (vec![1.8], 3.0, 16));
        assert_eq!((number(r#"{"n":7}"#, "n"), number(r#"{"n":"x"}"#, "n"), number("", "n")), (Some(7), None, None));
        let wild = [&b"CSJ1"[..], &[0; 8], &u32::MAX.to_le_bytes()].concat();
        let (stream, t) = program(vec![wild]);
        assert_eq!(follow(stream, 2, 0, || (1, 1), &mut false, |_| ()).unwrap_err().kind(), io::ErrorKind::InvalidData);
        t.join().unwrap();
    }

    #[test]
    fn a_radio_command_is_new_with_another_number_only() {
        assert_eq!(word(r#"{"brightness":100,"radio": "off","n":3}"#, "radio"), Some("off"));
        assert_eq!((word(r#"{"radio":3}"#, "radio"), word(r#"{"radio":"of"#, "radio")), (None, None));
        let playing = |t: &str| flag(t, "playing");
        assert_eq!((playing(r#"{"n":3,"playing":true}"#), playing(r#"{"playing": false,"n":3}"#)), (Some(true), Some(false)));
        assert_eq!((playing(r#"{"n":3}"#), playing(r#"{"playing":"true"}"#)), (None, None));
        let mut last = None;
        // (No car here, so none is kept: only the numbers are looked at.)
        let mut numbers = Vec::new();
        for n in ["", r#""n":3"#, r#""n":3"#, r#""n":4"#, ""] {
            told_by_program(&format!("{{{n}}}"), &mut last);
            numbers.push(last);
        }
        assert_eq!(numbers, [None, Some(3), Some(3), Some(4), Some(4)]);
    }

    #[test]
    fn only_a_program_that_hangs_up_gets_an_older_greeting() {
        let err = |k: io::ErrorKind| Err(k.into());
        use io::ErrorKind::*;
        for v in 1..=4 {
            for silent in [TimedOut, WouldBlock] {
                assert_eq!(next_greeting(v, &err(silent), false), v, "starting");
            }
            for gone in [UnexpectedEof, ConnectionReset, ConnectionAborted] {
                assert_eq!(next_greeting(v, &err(gone), false), if v > 1 { v - 1 } else { 4 });
                assert_eq!(next_greeting(v, &err(gone), true), 4, "it may be another the next time");
            }
            assert_eq!([true, false].map(|spoke| next_greeting(v, &Ok(()), spoke)), [v; 2], "another car");
            assert_eq!(next_greeting(v, &err(TimedOut), true), 4);
        }
        // As the sockets really end.
        let (stream, t) = program(vec![]);
        let end = follow(stream, 4, 1, || (8, 8), &mut false, |_| ());
        assert_eq!(next_greeting(4, &end, false), 3, "{end:?}");
        t.join().unwrap();
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let quiet = || TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (a, b) = (quiet(), quiet());
        let end = speaks(&a, Duration::from_millis(60), || true).map(|_| ());
        assert!(end.is_err() && next_greeting(4, &end, false) == 4, "{end:?}");
        assert!(!speaks(&b, STARTS, || false).unwrap(), "another car meanwhile");
        // One that is slow to start is waited for, and nothing of it is lost.
        let (stream, t) = program(vec![vec![], vec![], head(0, 0, 0)]);
        let mut spoke = false;
        assert!(follow(stream, 4, 1, || (8, 8), &mut spoke, |_| ()).is_err() && spoke);
        t.join().unwrap();
    }

    #[test]
    fn whose_gauges_is_kept_in_a_file() {
        let file = std::env::temp_dir().join(format!("larp-car-screen-{}.json", std::process::id()));
        assert_eq!(kept(&file), None);
        for ours in [Some(true), Some(false), Some(true), None, None] {
            keep(&file, ours).unwrap();
            assert_eq!((kept(&file), file.exists()), (ours, ours.is_some()));
        }
        std::fs::write(&file, "{\"clu").unwrap();
        assert_eq!(kept(&file), None, "half a file");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn another_cars_size_is_asked_for_anew() {
        let (stream, t) = program(vec![head(0, 0, 0), head(0, 0, 0)]);
        let asked = std::cell::Cell::new(0);
        let size = || {
            asked.set(asked.get() + 1);
            if asked.get() < 3 { (1280, 574) } else { (1280, 720) }
        };
        assert!(follow(stream, 1, 0, size, &mut false, |_| ()).is_ok());
        t.join().unwrap();
    }

    #[test]
    fn a_path_is_full_or_from_the_builds_folder_and_blank_is_none() {
        let exe = Path::new(r"D:\b\bin\larp.exe");
        assert_eq!(located(r"D:\a\car-screen.exe", Some(exe)), Some(r"D:\a\car-screen.exe".into()));
        assert_eq!(located(r#" "car-screen\car-screen.exe" "#, Some(exe)), Some(r"D:\b\car-screen\car-screen.exe".into()));
        assert!(located("  ", Some(exe)).is_none() && located("\"\"", None).is_none());
    }

    #[test]
    fn a_program_that_is_not_there_is_tried_once() {
        let mut p = Program { path: Some(r"D:\no\such\car-screen.exe".into()), running: None, started: None, left: 3 };
        p.tend();
        assert!(p.path.is_none() && p.running.is_none());
        p.tend();
    }

    /// Starts a harmless program that ends at once.
    #[test]
    fn a_program_that_ends_is_not_started_again_at_once() {
        let mut p = Program { path: Some(r"C:\Windows\System32\where.exe".into()), running: None, started: None, left: 3 };
        p.tend();
        assert!(p.running.is_some() && p.left == 2);
        p.running.as_mut().unwrap().wait().unwrap();
        p.tend();
        p.tend();
        assert!(p.running.is_none() && p.left == 2);
    }

    #[test]
    fn the_hand_says_what_the_program_reads() {
        let mut h = Hand::new();
        assert!(h.take().is_empty());
        h.go(128, -5740, (1280, 574));
        assert_eq!(h.take(), [r#"{"v":1,"input":{"x":0.6000,"y":0.0000}}"#]);
        assert!(h.take().is_empty(), "said once");
        // Press, drag, let go, all between two tellings: in order.
        h.button(true);
        h.button(true);
        h.go(-128, 287, (1280, 574));
        h.button(false);
        assert_eq!(h.take(), [
            r#"{"v":1,"input":{"x":0.6000,"y":0.0000,"down":true}}"#,
            r#"{"v":1,"input":{"x":0.5000,"y":0.5000,"held":true}}"#,
            r#"{"v":1,"input":{"x":0.5000,"y":0.5000,"down":false}}"#,
        ]);
        h.button(true);
        h.take();
        h.go(1, 0, (1000, 1000));
        assert_eq!(h.take(), [r#"{"v":1,"input":{"x":0.5010,"y":0.5000,"held":true}}"#]);
        h.wheel(60);
        assert!(h.take().is_empty());
        h.wheel(180);
        h.wheel(-240);
        h.key("back");
        assert_eq!(for_the_log(h.told.last().unwrap()), Some("back"));
        assert_eq!(h.take(), [
            r#"{"v":1,"input":{"x":0.5010,"y":0.5000,"wheel":2}}"#,
            r#"{"v":1,"input":{"x":0.5010,"y":0.5000,"wheel":-2}}"#,
            r#"{"v":1,"input":{"key":"back"}}"#,
        ]);
        h.go(i32::MAX, i32::MIN, (0, 0));
        assert_eq!(h.at, [1.0, 0.0]);
    }

    #[test]
    fn a_list_is_read_and_a_text_of_its_name_is_none() {
        assert_eq!(list(r#"{"radio":"on","on":[true, false,true],"n":3}"#, "on"), Some(vec![true, false, true]));
        assert_eq!(list(r#"{"on" : []}"#, "on"), None);
        assert_eq!((list(r#"{"radio":"on"}"#, "on"), list(r#"{"on":[1,0]}"#, "on"), list(r#"{"on":[true"#, "on")), (None, None, None));
    }

    #[test]
    fn the_pointer_goes_over_the_edge_between_two_screens() {
        let mut h = Hand::new();
        h.by(0.25, 0.7);
        assert_eq!((h.display, h.at), (0, [0.75, 1.0]), "it stops there");
        h.joined = true;
        h.by(0.0, 0.1);
        assert!(h.display == 1 && h.at[0] == 0.75 && (h.at[1] - 0.1).abs() < 1e-6);
        assert_eq!(h.take(), [r#"{"v":1,"input":{"x":0.7500,"y":0.1000,"display":1}}"#]);
        h.wheel(120);
        assert_eq!(h.take(), [r#"{"v":1,"input":{"x":0.7500,"y":0.1000,"display":1,"wheel":1}}"#]);
        // Dragged it stays; let go it goes on.
        h.button(true);
        h.by(0.0, -0.5);
        assert_eq!((h.display, h.at[1]), (1, 0.0));
        h.button(false);
        h.by(0.0, -0.25);
        assert_eq!((h.display, h.at), (0, [0.75, 0.75]));
        assert!(h.take().last().unwrap().ends_with(r#""y":0.7500}}"#));
        // Past the outer edges there is nothing.
        h.by(0.0, -9.0);
        assert_eq!((h.display, h.at[1]), (0, 0.0));
        h.by(0.0, 9.0);
        h.by(0.0, 9.0);
        assert_eq!((h.display, h.at[1]), (1, 1.0));
        (h.display, h.at) = (2, [0.5; 2]);
        h.by(0.0, -9.0);
        assert_eq!((h.display, h.at[1]), (2, 0.0), "the gauges are by themselves");
    }

    #[test]
    fn a_screen_says_its_number_and_the_messages_of_the_others_are_not_read() {
        let say = |text: &str| [&b"CSJ1"[..], &[0; 8], &(text.len() as u32).to_le_bytes(), text.as_bytes()].concat();
        let one = [head(4, 2, 32), vec![9; 32]].concat();
        for (display, line) in [(0, "CARSCREEN4 1152 552 0\n"), (1, "CARSCREEN4 1152 552 1\n"), (2, "CARSCREEN4 1152 552 2\n")] {
            let (stream, t) = program(vec![one.clone(), one.clone()]);
            let mut got = Vec::new();
            assert!(follow(stream, 4, display, || (1152, 552), &mut false, |a| got.push(a.number)).is_err());
            assert_eq!((t.join().unwrap().as_str(), got.len()), (line, 2));
        }
        let mut last = None;
        told_by_program("{}", &mut last);
        let (stream, t) = program(vec![say(r#"{"typing":true}"#)]);
        assert!(follow(stream, 4, 2, || (8, 8), &mut false, |_| ()).is_err());
        t.join().unwrap();
        assert!(!TYPING.load(Ordering::Relaxed));
    }

    /// Part of the one test of the state all share.
    fn several_screens() {
        let said = |text: &str| told_by_program(text, &mut None);
        let act = |a| act(Device::Pad, a);
        end("a new part");
        can(Ok(()), true);
        take();
        // One screen: the program cannot switch it off or have another used.
        said(r#"{"on":[false,true,true],"focus":1,"edge":true}"#);
        assert!(shows(0) && !shows(1) && !shows(2) && here() == 0 && !now().several && labels()[6].1.is_empty());
        said(r#"{"focus":0}"#);
        // Another car, with three.
        screens([true; 3]);
        want([Some((1152, 552)), Some((1116, 564)), Some((1536, 498))]);
        assert!(!shows(0) && shows(1) && shows(2) && here() == 1, "the first is off: another is used");
        said(r#"{"on":[true,true,false],"focus":0,"edge":true}"#);
        assert!(shows(0) && shows(1) && !shows(2) && now().several && here() == 1, "no change of what it said");
        act(Act::Toggle);
        assert!(on() && here() == 0 && labels()[6] == ("display", "LS"));
        act(Act::Key("display"));
        assert_eq!(take(), [r#"{"v":1,"input":{"key":"display"}}"#]);
        assert_eq!(here(), 0, "the program says when");
        said(r#"{"focus":1}"#);
        assert!(here() == 1 && take().is_empty(), "no pointer, nothing to tell");
        said(r#"{"focus":1}"#);
        act(Act::Cursor);
        assert_eq!(pointer(), Some((1, [0.5; 2])));
        // Up over the edge; what the program says late does not take it back.
        act(Act::Move(0.1, -0.3));
        assert!(pointer().is_some_and(|p| p.0 == 0 && (p.1[0] - 0.6).abs() < 1e-6));
        said(r#"{"focus":0}"#);
        act(Act::Move(0.0, 0.3));
        assert_eq!(here(), 1);
        said(r#"{"focus":1}"#);
        said(r#"{"focus":0}"#);
        assert_eq!(here(), 1);
        said(r#"{"focus":1}"#);
        lock(&HAND).crossed = None;
        take();
        // By the key: to the middle, and the program hears where it is.
        said(r#"{"focus":0}"#);
        assert_eq!((pointer(), take()), (Some((0, [0.5; 2])), vec![r#"{"v":1,"input":{"x":0.5000,"y":0.5000}}"#.to_owned()]));
        // With the edge closed it stops.
        said(r#"{"edge":false}"#);
        act(Act::Move(0.0, 5.0));
        assert_eq!(pointer(), Some((0, [0.5, 1.0])));
        // The one used goes off, held or not.
        act(Act::Press(true));
        said(r#"{"on":[false,true,false]}"#);
        assert!(here() == 1 && !now().several && take().iter().any(|t| t.contains(r#""down":false"#)));
        // The gauges; then a car with one screen again: its others close.
        said(r#"{"on":[true,true,true],"focus":2}"#);
        assert!(here() == 2 && shows(2) && counts(2).1 < 420 && counts(0) == COUNTS);
        want([Some((1232, 608)), None, None]);
        screens([true, false, false]);
        assert!(here() == 0 && wanted(0) == (1232, 608) && [wanted(1), wanted(2)] == [(0, 0); 2] && !shows(2));
        // The gauges without a screen below.
        screens([true, false, true]);
        assert!(shows(2) && now().several && !joined());
        // In no car the first keeps its size.
        want([None; DISPLAYS]);
        assert_eq!(wanted(0), (1232, 608));
        // Whose gauges: as the program says, not by what has a picture.
        assert_eq!(gauges(), None);
        said(r#"{"cluster":true,"on":[true,false,false]}"#);
        said(r#"{"on":[true,false,false],"power":false}"#);
        assert!(gauges() == Some(true) && !shows(2));
        forget();
        assert_eq!(gauges(), Some(true), "without the program too");
        said(r#"{"n":4}"#);
        assert_eq!(gauges(), Some(true));
        said(r#"{"on":[true,false,true],"cluster":false}"#);
        assert_eq!(gauges(), Some(false));
        // An older program does not know it.
        forget();
        said(r#"{"on":[true,false,true]}"#);
        assert!(gauges().is_none() && shows(2));
        // The program goes: as before it came.
        forget();
        assert!(shows(0) && !shows(2) && here() == 0);
        screens([true, false, false]);
        end("done");
    }

    fn toggle() -> bool {
        key_down(0x71);
        key_up(0x71).unwrap_or_else(on)
    }

    /// The one test of the state all share.
    #[test]
    fn the_mouse_is_the_screens_only_while_it_is_used() {
        use windows_sys::Win32::UI::WindowsAndMessaging as wm;
        let takes = |m| message(m, 0);
        assert!(!toggle() && !on(), "no car yet");
        assert!(lock(&NOTICE).is_some(), "it says why");
        can(Ok(()), true);
        assert!(!motion(5, 5) && !takes(wm::WM_LBUTTONDOWN) && pointer().is_none());
        assert!(toggle() && on() && by_key() && panel() == "cursor");
        assert!(motion(5, 5) && takes(wm::WM_LBUTTONDOWN) && takes(wm::WM_RBUTTONDOWN) && takes(wm::WM_MOUSEWHEEL));
        assert!(!takes(wm::WM_KEYDOWN) && !takes(wm::WM_KEYUP) && !takes(wm::WM_INPUT), "the keys stay the game's");
        assert!(pointer().unwrap().1[0] > 0.5);
        take();
        // Leaving the car lets go of what is held.
        can(Err("left"), false);
        assert!(!on() && !takes(wm::WM_LBUTTONUP) && panel().is_empty());
        assert!(take().last().unwrap().contains(r#""down":false"#));
        assert!(!toggle());
        can(Ok(()), true);
        assert!(toggle() && !toggle() && !on(), "the same key ends it");

        // The controller: its buttons first, then its pointer.
        let act = |a| act(Device::Pad, a);
        take();
        act(Act::Key("up"));
        assert!(take().is_empty(), "nothing while it is not used");
        act(Act::Toggle);
        assert!(on() && !by_key() && panel() == "pad" && pointer().is_none() && now().used && !now().cursor);
        act(Act::Wheel(-2));
        act(Act::Key("next"));
        assert_eq!(take(), [r#"{"v":1,"input":{"wheel":-2}}"#, r#"{"v":1,"input":{"key":"next"}}"#]);
        assert!(motion(1, 1) && panel() == "pad");
        act(Act::Cursor);
        assert!(panel() == "cursor" && pointer() == Some((0, [0.5; 2])));
        act(Act::Press(true));
        act(Act::Move(0.25, 0.0));
        act(Act::Press(false));
        act(Act::Wheel(1));
        assert_eq!(take(), [
            r#"{"v":1,"input":{"x":0.5000,"y":0.5000,"down":true}}"#,
            r#"{"v":1,"input":{"x":0.7500,"y":0.5000,"held":true}}"#,
            r#"{"v":1,"input":{"x":0.7500,"y":0.5000,"down":false}}"#,
            r#"{"v":1,"input":{"x":0.7500,"y":0.5000,"wheel":1}}"#,
        ]);
        act(Act::Cursor);
        assert_eq!(labels()[0], ("select", "A"));
        assert!(panel() == "pad" && motion(9, 0) && panel() == "cursor", "the mouse brings the pointer too");
        assert_eq!((labels()[0].1, labels()[1].1), ("Click", "Backspace"));
        super::act(Device::Keys, Act::Key("down"));
        assert!(panel() == "pad" && labels()[0].1 == "Enter", "a direction takes it away");
        // Select: held or pressed, told apart.
        take();
        act(Act::Select(true));
        act(Act::Select(false));
        let [down, up] = ["true", "false"].map(|d| format!(r#"{{"v":1,"input":{{"key":"select","down":{d}}}}}"#));
        let enter = r#"{"v":1,"input":{"key":"enter"}}"#;
        assert_eq!(take(), [down.as_str(), &up, enter]);
        act(Act::Select(true));
        *lock(&SELECT) = Instant::now().checked_sub(PRESS);
        act(Act::Select(false));
        act(Act::Select(false));
        assert_eq!(take(), [down.clone(), up.clone()]);

        // A text field: characters, the keys that edit, and the way out.
        assert!(!typed(wm::WM_CHAR, 0x61));
        told_by_program(r#"{"typing":true,"volume":40}"#, &mut None);
        assert!(typing() && now().typing);
        for unit in [0x61, 0x22, 0x5c, 0xe9, 0xd83d, 0xde00, 0x08, 0x0d] {
            assert!(typed(wm::WM_CHAR, unit));
        }
        let text = |t: &str| format!(r#"{{"v":1,"input":{{"text":"{t}"}}}}"#);
        assert_eq!(take(), ["a", "\\\"", "\\\\", "é", "😀"].map(text));
        assert!([0x08, 0x0d, 0x1b, 0x25, 0x41].iter().all(|&k| typed(wm::WM_KEYDOWN, k)));
        assert_eq!(take(), ["backspace", "enter", "back", "left"].map(|k| format!(r#"{{"v":1,"input":{{"key":"{k}"}}}}"#)));
        assert!(!typed(wm::WM_KEYDOWN, 0x76) && !typed(wm::WM_SYSKEYDOWN, 0x41));
        act(Act::Select(true));
        act(Act::Toggle);
        assert!(!on() && !typing() && !typed(wm::WM_CHAR, 0x61));
        assert_eq!(take(), [down.clone(), up.clone()], "let go, and no press");
        told_by_program(r#"{"typing":false,"volume":100}"#, &mut None);

        // Its power: held, off and on; pressed while off, only the tip.
        assert!(power() && !tip() && labels()[5] == ("power", "LB + RB"));
        act(Act::Toggle);
        assert!(on());
        act(Act::Power);
        assert!(!on() && !power() && lock(&CAN).is_err() && now().hold);
        act(Act::Toggle);
        assert!(!on() && tip(), "it stays off, and says how");
        act(Act::Power);
        assert!(power() && !tip() && !on());
        can(Ok(()), true);
        key_down(0x71);
        key_held(|_| true);
        assert!(power(), "not yet");
        lock(&KEY).as_mut().unwrap().1 -= hold();
        key_held(|_| true);
        assert!(!power() && key_up(0x71).is_none(), "its release does nothing more");
        assert_eq!(labels()[5], ("power", "F2"));
        // The program's word counts the first time only.
        told_by_program(r#"{"power":true}"#, &mut None);
        assert!(!power());
        SETTLED.store(false, Ordering::Release);
        told_by_program(r#"{"power":true}"#, &mut None);
        assert!(power());
        // Let go in another window.
        key_down(0x71);
        lock(&KEY).as_mut().unwrap().1 -= hold();
        key_held(|_| false);
        assert!(power() && key_up(0x71).is_none());

        several_screens();
    }

}
