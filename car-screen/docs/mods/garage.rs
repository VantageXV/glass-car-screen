// The example garage in Rust, with `serde_json = "1"` in Cargo.toml. In a mod, keep `run` on a thread of its own.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;

struct House { id: u32, name: &'static str, price: u32, owned: bool, open: bool, x: f64, y: f64 }

/// On the map: a house that is owned lights up, and its garage has a button on the card.
fn place(h: &House) -> Value {
    let (note, button) = match (h.owned, h.open) {
        (false, _) => (format!("For sale: ${}", h.price), json!({"id": "buy", "name": "Buy"})),
        (_, true) => ("Garage open".into(), json!({"id": "door", "name": "Close"})),
        _ => ("Garage shut".into(), json!({"id": "door", "name": "Open"})),
    };
    json!({"op": "place", "id": h.id.to_string(), "x": h.x, "y": h.y, "name": h.name, "note": note, "owned": h.owned, "big": true, "buttons": [button]})
}

fn run(houses: &mut [House]) -> std::io::Result<()> {
    let mut to = TcpStream::connect(("127.0.0.1", 47818))?;
    let from = BufReader::new(to.try_clone()?);
    let mut send = |m: Value| to.write_all(format!("{m}\n").as_bytes());
    send(json!({"hello": "Garage", "id": "example-garage", "icon": "home", "color": "#2f7d5b"}))?;
    for h in houses.iter() {
        send(place(h))?;
    }
    for line in from.lines() {
        let m: Value = serde_json::from_str(&line?)?;
        println!("{m}");
        let data = &m["data"];
        let pressed = match m["op"].as_str() {
            Some("pressed") => m["place"].as_str().and_then(|p| p.parse().ok()),
            Some("told") if data["do"].is_string() => data["id"].as_u64(),
            _ => None,
        };
        if let Some(h) = houses.iter_mut().find(|h| Some(h.id as u64) == pressed) {
            if h.owned { h.open = !h.open } else { h.owned = true }
            send(place(h))?;
        }
        if pressed.is_some() || data["want"] == "houses" {
            let l: Vec<Value> = houses.iter().map(|h| json!({"id": h.id, "name": h.name, "price": h.price, "owned": h.owned, "open": h.open, "x": h.x, "y": h.y})).collect();
            send(json!({"op": "tell", "data": {"houses": l}}))?;
        }
    }
    Ok(())
}

fn main() {
    let mut houses = [
        House { id: 1, name: "Ocean View", price: 250_000, owned: true, open: false, x: 60.0, y: 40.0 },
        House { id: 2, name: "Little Haiti flat", price: 80_000, owned: false, open: false, x: -90.0, y: 60.0 },
    ];
    loop {
        let _ = run(&mut houses); // no car screen now
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}
