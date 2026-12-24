//! What the game tells the car screen: its own time, and whether the car is on.
//! The game sends small JSON messages to this PC's own address only; nothing is sent back.
//!
//! `car.gauges` is for a car with round gauges of its own in its dash cluster: ten numbers, in pixels of the picture
//! of display 2. x, y and radius of the left one, the same of the right one, then the left, top, right and bottom of
//! the part between them. Ours are then drawn in those places. `car.small`: the same of two smaller round gauges, the
//! left one first, if the car has them too.

use std::io;
use std::net::UdpSocket;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

pub const PORT: u16 = 47816;
/// Without a word for this long, the game is taken to be closed.
const QUIET: Duration = Duration::from_secs(3);

/// Calls `tell` with each change, and `press` with each press on the screen, for ever.
pub fn listen(tell: impl Fn(Value), press: impl Fn(&Value)) -> io::Result<()> {
    let s = UdpSocket::bind(("127.0.0.1", PORT))?;
    s.set_read_timeout(Some(Duration::from_millis(500)))?;
    let mut b = vec![0; 1 << 16]; // a message with many episodes is a long one
    let mut last = none();
    let mut heard = Instant::now();
    loop {
        let now = match s.recv(&mut b) {
            Ok(n) => {
                let Ok(v) = serde_json::from_slice::<Value>(&b[..n]) else { continue };
                if v["v"] == 1 && v["input"].is_object() {
                    press(&v["input"]);
                    continue;
                }
                let Some(v) = read(&v) else { continue };
                heard = Instant::now();
                v
            }
            Err(_) if heard.elapsed() > QUIET => none(),
            Err(_) => continue,
        };
        if now != last {
            tell(now.clone());
            last = now;
        }
    }
}

pub fn none() -> Value {
    json!({"op": "game"})
}

/// A number, a yes or no, a short text, or a short list of them.
fn plain(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.len() <= 12 && a.iter().all(|v| v.is_null() || (!v.is_array() && plain(v))),
        Value::String(s) => s.chars().count() <= 60,
        Value::Number(_) | Value::Bool(_) => true,
        _ => false,
    }
}

pub fn picture_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// The radio's on demand episodes: `list` has each one's id, show, title, length in seconds and picture (or nothing),
/// `now`, `at` and `of` are the one that plays, where in it and how long it is.
fn demand(d: &serde_json::Map<String, Value>) -> Option<Value> {
    let id = |v: &Value| v.as_str().filter(|id| picture_id(id)).map(str::to_owned);
    let text = |v: &Value| v.as_str().map(|t| t.chars().take(80).collect::<String>());
    let one = |e: &Value| Some(json!([id(&e[0])?, text(&e[1])?, text(&e[2]).filter(|t| !t.is_empty())?, e[3].as_u64()?, id(&e[4]).unwrap_or_default()]));
    let mut out = json!({"list": d.get("list")?.as_array()?.iter().take(200).filter_map(one).collect::<Vec<_>>()});
    if let Some(now) = d.get("now").and_then(id) {
        out["now"] = now.into();
        for k in ["at", "of"] {
            out[k] = d.get(k).and_then(Value::as_u64).unwrap_or(0).into();
        }
    }
    Some(out)
}

fn read(v: &Value) -> Option<Value> {
    if v["v"] != 1 {
        return None;
    }
    let mut out = none();
    for (k, limit) in [("min", 24 * 60), ("day", 7)] {
        if let Some(n) = v[k].as_u64().filter(|n| *n < limit) {
            out[k] = n.into();
        }
    }
    for k in ["engine", "invehicle", "hear", "power", "show", "tip", "hdr"] {
        if let Some(x) = v[k].as_bool() {
            out[k] = x.into();
        }
    }
    if let Some(p) = v["panel"].as_str().filter(|p| ["pad", "cursor"].contains(p)) {
        out["panel"] = p.into();
    }
    if let Some(on) = v["radio"]["on"].as_bool() {
        out["radio"] = json!({"on": on});
        for k in ["station", "title", "artist"] {
            if let Some(t) = v["radio"][k].as_str().filter(|t| !t.is_empty()) {
                out["radio"][k] = t.chars().take(80).collect::<String>().into();
            }
        }
    }
    if let Some(id) = v["radio"]["art"].as_str().filter(|id| picture_id(id))
        && out["radio"].is_object()
    {
        out["radio"]["art"] = id.into();
    }
    if let Some(d) = v["demand"].as_object().and_then(demand) {
        out["demand"] = d;
    }
    let tv = crate::tv::told(&v["tv"]);
    if tv.is_some() {
        out["tv"] = tv.into();
    }
    if let Some(c) = v["car"].as_object() {
        out["car"] = c.iter().filter(|(k, v)| k.len() <= 20 && plain(v)).take(40).map(|(k, v)| (k.clone(), v.clone())).collect::<serde_json::Map<_, _>>().into();
    }
    // What of the car can be opened, locked or switched, and how it stands (src/vehicle.rs).
    if let Some(f) = v["fn"].as_object() {
        out["fn"] = f.iter().filter(|(k, v)| k.len() <= 20 && plain(v)).take(30).map(|(k, v)| (k.clone(), v.clone())).collect::<serde_json::Map<_, _>>().into();
    }
    // The names of the buttons, as the person has set them.
    if let Some(l) = v["labels"].as_object() {
        for k in ["select", "back", "menu", "play", "cursor", "power", "display"] {
            if let Some(t) = l.get(k).and_then(Value::as_str).filter(|t| (1..=12).contains(&t.chars().count())) {
                out["labels"][k] = t.into();
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sensible_values_pass() {
        assert_eq!(read(&json!({"v":1,"min":845,"day":2,"engine":true})), Some(json!({"op":"game","min":845,"day":2,"engine":true})));
        assert_eq!(read(&json!({"v":1,"min":1440,"day":7})), Some(none()));
        assert_eq!(read(&json!({"v":2,"min":1})), None);
        assert_eq!(read(&json!({"v":1,"panel":"pad"})), Some(json!({"op":"game","panel":"pad"})));
        assert_eq!(read(&json!({"v":1,"panel":"<b>"})), Some(none()));
        assert_eq!(read(&json!({"v":1,"radio":{"on":true,"station":"A FM","title":"","art":"../x"}})), Some(json!({"op":"game","radio":{"on":true,"station":"A FM"}})));
        assert_eq!(
            read(&json!({"v":1,"demand":{"now":"0a","at":5,"of":60,"x":1,"list":[["0a","A show","One",60,"b1"],["0b","A show","",60,""],["../c","A","B",1,""],["0d","","Two",90,"../x"]]}})),
            Some(json!({"op":"game","demand":{"now":"0a","at":5,"of":60,"list":[["0a","A show","One",60,"b1"],["0d","","Two",90,""]]}}))
        );
        assert_eq!(read(&json!({"v":1,"car":{"speed":3.5,"doors":[true,null],"x":{"y":1}}})), Some(json!({"op":"game","car":{"speed":3.5,"doors":[true,null]}})));
        assert_eq!(read(&json!({"v":1,"labels":{"back":"Esc","x":"y","menu":""}})), Some(json!({"op":"game","labels":{"back":"Esc"}})));
    }
}
