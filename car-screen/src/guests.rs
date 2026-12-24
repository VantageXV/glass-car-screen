//! Apps, redesigns and mods by others. An app is a folder in `apps` beside the program, with an `app.json` and its own
//! files; a skin can bring pages as well. Their pages run in frames of the car screen's page that are boxed in: they
//! have no address of their own, reach only their own folder and the sites that `app.json` names, and can only ask the
//! page for things (`ui/guests.js`, `ui/sdk.js`).
//!
//! A mod in the game, or any program on this PC, connects to 127.0.0.1:47818 instead and sends JSON, one message on
//! each line, with a line `{"hello":"My mod"}` first. It speaks the same words as an app. What it has told is kept here
//! while it is connected, since the page rests and starts anew. docs/For developers.md has all of it.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::skins::{self, bare, plain, text};

pub const PORT: u16 = 47818;
/// The longest message of a mod.
const LONGEST: u64 = 1 << 20;
const PLACES: usize = 3000;
/// Messages a second from one mod; what comes faster waits.
const FAST: u32 = 200;
const MODS: usize = 32;
const KINDS: [(&str, &str); 12] = [
    ("html", "text/html; charset=utf-8"), ("js", "text/javascript; charset=utf-8"), ("mjs", "text/javascript; charset=utf-8"), ("json", "application/json"), ("txt", "text/plain; charset=utf-8"), ("wasm", "application/wasm"),
    ("mp3", "audio/mpeg"), ("ogg", "audio/ogg"), ("wav", "audio/wav"), ("webm", "video/webm"), ("mp4", "video/mp4"), ("avif", "image/avif"),
];
/// The page that a script which works in the background gets.
const BEHIND: &str = "~background";

// --- the folders ---

/// Small letters, digits and dashes, so that it can stand anywhere on the page.
pub fn id_of(t: &str) -> String {
    let t: String = t.trim().chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let t: Vec<&str> = t.split('-').filter(|p| !p.is_empty()).collect();
    t.join("-").chars().take(40).collect()
}

/// All apps: the folder, and what its `app.json` says or what is wrong with it.
pub fn list(root: &Path) -> Value {
    let mut names: Vec<String> = std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()).filter(|n| plain(n)).collect();
    names.sort_by_key(|n| n.to_lowercase());
    let mut had: HashMap<String, String> = HashMap::new();
    names
        .into_iter()
        .take(100)
        .map(|n| {
            let folder = root.join(&n);
            let stamp = format!("{:x}", stamp(&folder));
            let (app, map) = match read(&folder) {
                Ok(r) => r,
                Err(e) => return json!({"folder": n, "id": id_of(&n), "stamp": stamp, "error": e}),
            };
            let id = match app["id"].as_str().map_or_else(|| id_of(&n), id_of) {
                id if id.is_empty() => format!("app-{:x}", hash(&n) as u32),
                id => id,
            };
            if let Some(other) = had.insert(id.clone(), n.clone()) {
                return json!({"folder": n, "id": format!("{id}-{:x}", hash(&n) as u16), "stamp": stamp, "error": format!("{other} has the same id. Give this one an \"id\" of its own in app.json")});
            }
            let mut app = app;
            app["internet"] = json!(sites(&app["internet"])); // as the page asks about them, so they are allowed
            json!({"folder": n, "id": id, "app": app, "map": map, "stamp": stamp})
        })
        .collect()
}

fn read(folder: &Path) -> Result<(Value, Value), String> {
    let app = json_file(folder, "app.json")?;
    for (k, ends) in [("page", ".html"), ("background", ".js")] {
        if let Some(f) = app[k].as_str() && (!f.ends_with(ends) || !folder.join(f).is_file()) {
            return Err(format!("app.json: \"{k}\" has to be a {ends} file in this folder"));
        }
    }
    let map = match &app["map"] {
        Value::String(f) => {
            let whole = skins::inside(folder.parent().unwrap_or(folder), &[&[folder.file_name().unwrap_or_default().to_str().unwrap_or("")][..], &f.split('/').collect::<Vec<_>>()].concat());
            if whole.is_none() {
                return Err("app.json: \"map\" has to be a .json file in this folder".into());
            }
            json_file(folder, f)?
        }
        v => v.clone(),
    };
    Ok((app, map))
}

fn json_file(folder: &Path, name: &str) -> Result<Value, String> {
    let f = folder.join(name);
    if !f.is_file() {
        return Err(format!("There is no {name} in this folder"));
    }
    let v: Value = serde_json::from_str(&bare(&text(&f)?)).map_err(|e| format!("{name}, line {}: {}", e.line(), e.to_string().split(" at line").next().unwrap_or("")))?;
    if v.is_object() || name != "app.json" && v.is_array() { Ok(v) } else { Err(format!("{name} has to start with {{ and end with }}")) }
}

fn hash(t: &str) -> u64 {
    let mut h = DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

/// Changes whenever a file in the folder does.
fn stamp(folder: &Path) -> u64 {
    fn walk(d: &Path, deep: u32, left: &mut u32, h: &mut DefaultHasher) {
        let mut all: Vec<_> = std::fs::read_dir(d).into_iter().flatten().flatten().collect();
        all.sort_by_key(std::fs::DirEntry::file_name);
        for e in all {
            if *left == 0 {
                return;
            }
            *left -= 1;
            let Ok(m) = e.metadata() else { continue };
            e.file_name().hash(h);
            if m.is_dir() {
                if deep > 0 {
                    walk(&e.path(), deep - 1, left, h);
                }
            } else {
                (m.len(), m.modified().ok()).hash(h);
            }
        }
    }
    let mut h = DefaultHasher::new();
    walk(folder, 4, &mut 1000, &mut h);
    h.finish()
}

/// A file that a frame asked for: what follows its key in the address, `a/<app>/<file>` or `s/<skin>/<file>`.
pub struct Page {
    pub kind: &'static str,
    pub bytes: Vec<u8>,
    /// What the frame may load, and from where.
    pub rules: String,
}

pub fn file(apps: &Path, skins: &Path, base: &str, path: &str) -> Option<Page> {
    let (of, path) = path.split_once('/')?;
    let root = match of {
        "a" => apps,
        "s" => skins,
        _ => return None,
    };
    let (folder, rest) = path.split_once('/')?;
    let name = skins::decoded(folder).filter(|n| plain(n))?;
    let app = if of == "a" { json_file(&root.join(&name), "app.json").ok()? } else { Value::Null };
    let rules = rules(&format!("{base}{of}/{folder}/"), &format!("{base}s/"), &app["internet"]);
    if rest == BEHIND {
        let script = app["background"].as_str().filter(|s| s.split('/').all(plain) && s.ends_with(".js"))?.replace('&', "&amp;").replace('"', "&quot;");
        let bytes = format!("<!DOCTYPE html><meta charset=utf-8><script src=\"/car-screen.js\"></script><script src=\"{script}\"></script>").into_bytes();
        return Some(Page { kind: KINDS[0].1, bytes, rules });
    }
    let kinds: Vec<_> = KINDS.iter().chain(&skins::KINDS).copied().collect();
    let (kind, bytes) = skins::find(root, path, &kinds)?;
    Some(Page { kind, bytes, rules })
}

/// The frame's own folder, the car screen's script and styles, the skin's letters, and the sites that were named.
fn rules(own: &str, fonts: &str, internet: &Value) -> String {
    let host = own.split('/').take(3).collect::<Vec<_>>().join("/");
    let own = own.replace(';', "%3B").replace(',', "%2C");
    let sites: String = sites(internet).iter().map(|s| if s.starts_with("localhost") { format!(" http://{s} ws://{s}") } else { format!(" https://{s} wss://{s}") }).collect();
    format!("sandbox allow-scripts; default-src 'none'; script-src {own} {host}/car-screen.js 'unsafe-inline' 'wasm-unsafe-eval'; style-src {own} {host}/car-screen.css 'unsafe-inline'; img-src {own} data: blob:{sites}; font-src {own} {fonts} data:; media-src {own} data: blob:{sites}; connect-src {own}{sites}; worker-src blob:; base-uri 'none'; form-action 'none'; webrtc 'block'; frame-ancestors {host}")
}

/// Names of sites and nothing else; `localhost:1234` for a program of the app's own on this PC, but never for this one.
pub fn sites(v: &Value) -> Vec<String> {
    let fits = |s: &&str| {
        let (name, port) = s.split_once(':').map_or((*s, None), |(n, p)| (n, Some(p)));
        let port = match port.map(str::parse::<u16>) {
            None => None,
            Some(Ok(p)) => Some(p),
            Some(Err(_)) => return false,
        };
        if name == "localhost" {
            return port.is_some_and(|p| p > 1023 && !(47800..47900).contains(&p));
        }
        let parts: Vec<&str> = name.strip_prefix("*.").unwrap_or(name).split('.').collect();
        parts.len() > 1 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')) && parts.last().unwrap().bytes().any(|b| b.is_ascii_lowercase())
    };
    v.as_array().into_iter().flatten().filter_map(Value::as_str).filter(fits).take(12).map(str::to_owned).collect()
}

// --- the mods that are connected ---

struct Mod {
    /// Counts the connections, so that an old one's end doesn't take the new one away.
    turn: u64,
    to: TcpStream,
    /// What it has told, for a page that opens later.
    hello: Value,
    places: Things,
    areas: Value,
    panel: Value,
    rows: Things,
    items: Things,
    listen: Value,
}

/// Things with an `id` each, in the order they came.
#[derive(Default)]
struct Things(Vec<Map<String, Value>>);

impl Things {
    fn all(v: &Value) -> Self {
        let mut t = Self::default();
        v.as_array().into_iter().flatten().for_each(|v| t.put(v));
        t
    }

    /// Changes the one with this id, or adds it.
    fn put(&mut self, v: &Value) {
        let Some(new) = v.as_object() else { return };
        match new.get("id").and_then(|id| self.0.iter().position(|m| m.get("id") == Some(id))) {
            Some(i) => self.0[i].extend(new.clone()),
            None if self.0.len() < PLACES => self.0.push(new.clone()),
            None => {}
        }
    }

    fn take(&mut self, id: &Value) {
        self.0.retain(|m| m.get("id") != Some(id));
    }
}

impl Mod {
    fn told(&mut self, m: &Value) {
        match m["op"].as_str().unwrap_or("") {
            "places" => self.places = Things::all(&m["list"]),
            "place" => self.places.put(m),
            "remove" => self.places.take(&m["id"]),
            "areas" => self.areas = m["list"].clone(),
            "panel" => {
                self.rows = Things::all(&m["rows"]);
                self.panel = m.clone();
            }
            "row" => self.rows.put(m),
            "item" => self.items.put(m),
            "listen" => self.listen = m["to"].clone(),
            _ => {}
        }
    }

    /// All of it again, as messages.
    fn again(&self) -> Vec<Value> {
        let mut v = vec![self.hello.clone()];
        if !self.places.0.is_empty() {
            v.push(json!({"op": "places", "list": self.places.0}));
        }
        if self.areas.is_array() {
            v.push(json!({"op": "areas", "list": self.areas}));
        }
        if self.panel.is_object() {
            let mut p = self.panel.clone();
            p["rows"] = self.rows.0.iter().cloned().map(Value::from).collect();
            v.push(p);
        }
        v.extend(self.items.0.iter().map(|i| { let mut i = i.clone(); i.insert("op".into(), "item".into()); i.into() }));
        if self.listen.is_array() {
            v.push(json!({"op": "listen", "to": self.listen}));
        }
        v
    }
}

type Tell = Box<dyn Fn(&Value) + Send + Sync>;

pub struct Guests {
    pub apps: PathBuf,
    mods: Mutex<HashMap<String, Mod>>,
    turns: AtomicU64,
    /// To every page that is open.
    tell: Tell,
}

impl Guests {
    pub fn start(apps: PathBuf, tell: Tell) -> Arc<Self> {
        let me = Arc::new(Self { apps, mods: Mutex::default(), turns: AtomicU64::new(0), tell });
        match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => {
                let g = me.clone();
                std::thread::spawn(move || {
                    for s in l.incoming().flatten() {
                        let g = g.clone();
                        std::thread::spawn(move || {
                            if let Err(e) = g.serve(s) {
                                println!("mods: a link ended: {e}");
                            }
                        });
                    }
                });
            }
            Err(e) => println!("mods can't connect: {e}"),
        }
        let g = me.clone();
        std::thread::spawn(move || {
            let mut was = stamp(&g.apps);
            loop {
                std::thread::sleep(Duration::from_secs(2));
                if crate::PAGES.load(Ordering::Relaxed) == 0 {
                    continue; // nobody sees it: once the page is back it reads all of it anyway
                }
                let now = stamp(&g.apps);
                if now != was {
                    was = now;
                    (g.tell)(&json!({"op": "appfolder"}));
                }
            }
        });
        me
    }

    fn say(&self, id: &str, m: &Value) {
        (self.tell)(&json!({"op": "mod", "id": id, "m": m}));
    }

    /// Everything a newly opened page needs.
    pub fn greeting(&self) -> Vec<Value> {
        let g = self.mods.lock().unwrap();
        std::iter::once(json!({"op": "mods", "on": g.keys().collect::<Vec<_>>()})).chain(g.iter().flat_map(|(id, m)| m.again().into_iter().map(move |m| json!({"op": "mod", "id": id, "m": m})))).collect()
    }

    /// `{"op":"mod","to":"garage","m":{…}}` from the page: a line for that mod.
    pub fn order(&self, v: &Value) {
        let to = v["to"].as_str().and_then(|id| self.mods.lock().unwrap().get(id).and_then(|m| m.to.try_clone().ok()));
        if let Some(mut s) = to {
            // (One that doesn't read is not waited for: see its time limit below.)
            if s.write_all(format!("{}\n", v["m"]).as_bytes()).is_err() {
                let _ = s.shutdown(Shutdown::Both);
            }
        }
    }

    fn serve(&self, s: TcpStream) -> io::Result<()> {
        s.set_nodelay(true)?;
        s.set_write_timeout(Some(Duration::from_millis(300)))?;
        s.set_read_timeout(Some(Duration::from_secs(10)))?;
        let mut r = BufReader::new(s.try_clone()?);
        // A website could have a browser send something here: that is never JSON on its first line.
        let hello = line(&mut r, 64 << 10)?.ok_or_else(|| io::Error::other("it said nothing"))?;
        let mut hello: Value = serde_json::from_str(&hello).map_err(|_| io::Error::other("the first line has to be {\"hello\":\"the mod's name\"}"))?;
        let name = hello["hello"].as_str().unwrap_or("").trim().chars().take(40).collect::<String>();
        let id = hello["id"].as_str().map_or_else(|| id_of(&name), id_of);
        if name.is_empty() || id.is_empty() {
            let _ = (&s).write_all(b"{\"op\":\"error\",\"text\":\"The first line has to be {\\\"hello\\\":\\\"the mod's name\\\"}\"}\n");
            return Err(io::Error::other("a mod without a name"));
        }
        hello["op"] = "hello".into();
        hello["name"] = name.clone().into();
        s.set_read_timeout(None)?;
        let turn = self.turns.fetch_add(1, Ordering::Relaxed);
        {
            let mut g = self.mods.lock().unwrap();
            if g.len() >= MODS && !g.contains_key(&id) {
                return Err(io::Error::other("there are too many mods"));
            }
            let m = Mod { turn, to: s.try_clone()?, hello: hello.clone(), places: Things::default(), areas: Value::Null, panel: Value::Null, rows: Things::default(), items: Things::default(), listen: Value::Null };
            if let Some(old) = g.insert(id.clone(), m) {
                let _ = old.to.shutdown(Shutdown::Both);
            }
        }
        println!("mods: {name} is here");
        self.say(&id, &json!({"op": "bye"}));
        self.say(&id, &hello);
        (&s).write_all(format!("{}\n", json!({"op": "hello", "id": id, "version": 1, "carScreen": env!("CARGO_PKG_VERSION")})).as_bytes())?;
        let r = self.hear(&mut r, &s, &id, turn);
        let mut g = self.mods.lock().unwrap();
        if g.get(&id).is_some_and(|m| m.turn == turn) {
            g.remove(&id);
            drop(g);
            self.say(&id, &json!({"op": "bye"}));
            println!("mods: {name} has gone");
        }
        r
    }

    fn hear(&self, r: &mut impl BufRead, mut s: &TcpStream, id: &str, turn: u64) -> io::Result<()> {
        let (mut since, mut n) = (Instant::now(), 0);
        while let Some(l) = line(r, LONGEST)? {
            if l.trim().is_empty() {
                continue;
            }
            n += 1;
            if n > FAST {
                std::thread::sleep(Duration::from_secs(1).saturating_sub(since.elapsed()));
            }
            if since.elapsed() >= Duration::from_secs(1) {
                (since, n) = (Instant::now(), 1);
            }
            match serde_json::from_str::<Value>(&l) {
                Ok(m) if m["op"].is_string() && m["op"] != "hello" && m["op"] != "bye" => {
                    if let Some(g) = self.mods.lock().unwrap().get_mut(id).filter(|g| g.turn == turn) {
                        g.told(&m);
                    }
                    self.say(id, &m);
                }
                Ok(_) => s.write_all(b"{\"op\":\"error\",\"text\":\"Every message needs an \\\"op\\\"\"}\n")?,
                Err(e) => s.write_all(format!("{}\n", json!({"op": "error", "text": format!("That line is not JSON: {e}")})).as_bytes())?,
            }
        }
        Ok(())
    }
}

/// The next line, or nothing at the end.
fn line(r: &mut impl BufRead, most: u64) -> io::Result<Option<String>> {
    let mut b = Vec::new();
    r.by_ref().take(most).read_until(b'\n', &mut b)?;
    if b.is_empty() {
        return Ok(None);
    }
    if b.last() != Some(&b'\n') && b.len() as u64 >= most {
        return Err(io::Error::other("a message is too long"));
    }
    String::from_utf8(b).map(Some).map_err(|_| io::Error::other("a message has to be UTF-8"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("car-apps-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn app(d: &Path, n: &str, files: &[(&str, &str)]) {
        std::fs::create_dir_all(d.join(n)).unwrap();
        for (f, t) in files {
            std::fs::write(d.join(n).join(f), t).unwrap();
        }
    }

    #[test]
    fn lists_with_errors() {
        let d = folder("list");
        app(&d, "A Garage!", &[("app.json", "{\n// a note\n\"page\":\"i.html\",\"map\":\"m.json\"}"), ("i.html", "x"), ("m.json", "[{\"x\":1,\"y\":2}]")]);
        app(&d, "b", &[("app.json", "{\"id\":\"a-garage\"}")]);
        app(&d, "c", &[("app.json", "{\"page\":\"../A Garage!/i.html\"}")]);
        app(&d, "d", &[("app.json", "{\"map\":\"../b/app.json\"}")]);
        app(&d, "e", &[("app.json", "{\n\"a\":1,\n}")]);
        app(&d, "f", &[]);
        let l = list(&d);
        assert_eq!((l[0]["id"].as_str(), l[0]["map"][0]["y"].as_u64()), (Some("a-garage"), Some(2)));
        assert!(l[1]["error"].as_str().unwrap().contains("same id"));
        assert!(l[3]["error"].as_str().unwrap().contains("in this folder"), "{l}");
        assert!(l[4]["error"].as_str().unwrap().starts_with("app.json, line 3"));
        assert!(l[5]["error"].as_str().unwrap().contains("no app.json"));
        let was = stamp(&d);
        std::fs::write(d.join("b/more.js"), "1").unwrap();
        assert_ne!(stamp(&d), was);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_frame_gets_its_own_files_only() {
        let d = folder("file");
        app(&d, "My app", &[("app.json", "{\"background\":\"b.js\",\"internet\":[\"api.example.com\",\"evil.com; script-src *\",\"localhost:47815\",\"localhost:5000\"]}"), ("b.js", "1"), ("i.html", "x"), ("run.exe", "x")]);
        std::fs::write(d.join("secret.json"), "x").unwrap();
        let get = |p: &str| file(&d, &d, "http://127.0.0.1:47815/app/k/", p);
        let p = get("a/My%20app/i.html").unwrap();
        assert!(p.rules.starts_with("sandbox allow-scripts; default-src 'none'; script-src http://127.0.0.1:47815/app/k/a/My%20app/ http://127.0.0.1:47815/car-screen.js "));
        assert!(p.rules.contains("connect-src http://127.0.0.1:47815/app/k/a/My%20app/ https://api.example.com wss://api.example.com http://localhost:5000 ws://localhost:5000;"));
        assert!(!p.rules.contains("evil") && !p.rules.contains("localhost:47815"));
        assert!(String::from_utf8(get("a/My%20app/~background").unwrap().bytes).unwrap().contains("src=\"b.js\""));
        for p in ["a/secret.json", "a/My%20app/run.exe", "a/My%20app/../secret.json", "a/My%20app/%2e%2e/secret.json", "x/My%20app/i.html", "a/My%20app/"] {
            assert!(get(p).is_none(), "{p}");
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn what_a_mod_told_is_kept() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut m = Mod { turn: 0, to: TcpStream::connect(l.local_addr().unwrap()).unwrap(), hello: json!({"op": "hello"}), places: Things::default(), areas: Value::Null, panel: Value::Null, rows: Things::default(), items: Things::default(), listen: Value::Null };
        for v in [
            json!({"op": "places", "list": [{"id": "a", "x": 1, "y": 1, "name": "A"}, {"id": "b", "x": 2, "y": 2}]}),
            json!({"op": "place", "id": "a", "x": 5}),
            json!({"op": "remove", "id": "b"}),
            json!({"op": "panel", "title": "T", "rows": [{"id": "r", "type": "toggle", "on": false}]}),
            json!({"op": "row", "id": "r", "on": true}),
            json!({"op": "item", "id": "i", "text": "1"}),
            json!({"op": "item", "id": "i", "text": "2"}),
        ] {
            m.told(&v);
        }
        let a = m.again();
        assert_eq!(a.len(), 4);
        assert_eq!((a[1]["list"][0]["x"].as_u64(), a[1]["list"][0]["name"].as_str(), a[1]["list"].as_array().unwrap().len()), (Some(5), Some("A"), 1));
        assert_eq!((a[2]["title"].as_str(), a[2]["rows"][0]["on"].as_bool()), (Some("T"), Some(true)));
        assert_eq!(a[3]["text"], "2");
    }

    #[test]
    fn names_as_ids() {
        assert_eq!(id_of(" My Garage: Mod! "), "my-garage-mod");
        assert_eq!(id_of("..."), "");
    }
}
