//! Orders from the page for the car itself: its doors, locks, windows, mirrors and lights.
//!
//! The settings that the game gets carry the last few as `"vehicle": {"n": 12, "cmds": [[11, "door", 0, true], ...]}`,
//! each with a number of its own, always rising, also over a new start of this program. The game does those with a
//! higher number than the last one it did, and on a new link only notes `n`. It answers with how the car stands: `fn`
//! in its state, which leaves out what the car hasn't got.

use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// As many as the game may miss between two looks.
const KEPT: usize = 8;

pub struct Orders {
    n: u64,
    last: VecDeque<Vec<Value>>,
}

impl Orders {
    pub fn new() -> Self {
        Self { n: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64), last: VecDeque::new() }
    }

    pub fn add(&mut self, mut order: Vec<Value>) {
        self.n += 1;
        order.insert(0, self.n.into());
        self.last.push_back(order);
        if self.last.len() > KEPT {
            self.last.pop_front();
        }
    }

    pub fn json(&self) -> Value {
        json!({"n": self.n, "cmds": self.last})
    }
}

/// An order that makes sense: what, for doors and windows which one (-1 is all), and how it is to be.
pub fn order(v: &Value) -> Option<Vec<Value>> {
    let v = v.as_array()?;
    let one_of = |at: &Value, all: &[&str]| at.as_str().is_some_and(|t| all.contains(&t));
    let fine = match (v.first()?.as_str()?, &v[1..]) {
        ("door", [i, on]) => i.as_i64().is_some_and(|i| (-1..6).contains(&i)) && on.is_boolean(),
        ("window", [i, on]) => i.as_i64().is_some_and(|i| (-1..12).contains(&i)) && on.is_boolean(),
        ("mirrors", [to]) => one_of(to, &["auto", "folded", "open"]),
        ("lights", [to]) => one_of(to, &["auto", "off", "low", "high"]),
        ("wipers", [to]) => one_of(to, &["auto", "off", "on"]),
        ("ind", [to]) => one_of(to, &["off", "left", "right", "hazard"]),
        ("lock" | "roof" | "interior" | "engine" | "siren" | "horn", [on]) => on.is_boolean(),
        _ => false,
    };
    fine.then(|| v.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_orders_that_make_sense() {
        for good in [json!(["door", -1, false]), json!(["window", 3, true]), json!(["mirrors", "folded"]), json!(["lock", true])] {
            assert_eq!(order(&good).map(Value::from), Some(good));
        }
        for bad in [json!(["door", 6, true]), json!(["door", 1]), json!(["mirrors", "off"]), json!(["lock", 1]), json!(["boom", true]), json!([]), json!("door")] {
            assert_eq!(order(&bad), None);
        }
    }

    #[test]
    fn numbers_rise_and_few_are_kept() {
        let mut o = Orders { n: 5, last: VecDeque::new() };
        for _ in 0..10 {
            o.add(vec!["lock".into(), true.into()]);
        }
        let v = o.json();
        assert_eq!((v["n"].as_u64(), v["cmds"].as_array().unwrap().len()), (Some(15), KEPT));
        assert_eq!((&v["cmds"][0], &v["cmds"][7]), (&json!([8, "lock", true]), &json!([15, "lock", true])));
    }
}
