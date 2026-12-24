//! The names on the car screen's map: of the streets, and which shops, bars and
//! the like there are, from the running game. Build 1.0.2.1 only. Read only,
//! but for the texts, which the title's own function gives ([`frame`]).
//!
//! From the title's code:
//! - A road node's name (`crate::carmap`) is no text's: the title looks it up
//!   in its tables of streets first (0x2b06d20). [`TABLES`] has their number
//!   and [`TABLES`] + 4 where their addresses are. Each has at 0x30 the size of
//!   a hash table and at 0x38 that, with 32 bytes for each street: its name
//!   at 0 and the one of its text at 8.
//! - Places are in the table that `crate::carmap::spots` reads; their kinds
//!   are hashes of names, of which [`KINDS`] are those a driver looks for.
//!   Which of a place's numbers is its name's text is not known: all of them
//!   are looked up, and what most have a text at is taken ([`best`]).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use crate::car::{pointer, read, read_into, read_u32};
use crate::carradio::Title;

/// The lookup of a street, and what is read there.
pub const SITE: (usize, &[u8]) = (0x02b0_6d20, &[0x56, 0x57, 0x53, 0x85, 0xc9, 0x0f, 0x84, 0x91, 0, 0, 0, 0x8b, 5, 0x5b, 0xd8, 0x0c]);
const TABLES: usize = 0x07bd_458c;
const STREET: usize = 0x20;

/// The kinds of places for the map, by the title's names for them.
pub const KINDS: [&str; 47] = [
    "gasstation", "carwash", "payandspray", "convenience", "deli", "deliambient", "kiosk", "liquor", "bargainstore", "fastfood",
    "fastfoodambient", "drivethru", "fastfooddrivethru", "foodtruck", "deliicecream", "juicebarambient", "bar", "barambient", "barambientinterior", "bartankard",
    "bartankardambient", "nightclub", "stripclub", "clothing", "clothessports", "clothesthrift", "clothesformal", "shoe", "jewelry", "jewelrypawn",
    "electronics", "electronicsambient", "electronicspawn", "souvenir", "souvenirambient", "pawn", "pawnweapon", "ammunation", "ammunationstandard", "ammunationhunting",
    "bank", "loan", "atms_interior", "barber", "tattoo", "gym", "shootingrange",
];

/// So many texts a frame: each is a lookup in a table.
const A_FRAME: usize = 48;

#[derive(Default)]
struct Texts {
    ask: VecDeque<u32>,
    asked: HashSet<u32>,
    is: HashMap<u32, String>,
}

static TEXTS: Mutex<Option<Texts>> = Mutex::new(None);

fn texts<T>(f: impl FnOnce(&mut Texts) -> T) -> T {
    f(TEXTS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// On the title's thread, its script commands' lock held.
pub(crate) fn frame(title: &Title) {
    let some: Vec<u32> = texts(|t| (0..A_FRAME).map_while(|_| t.ask.pop_front()).collect());
    if some.is_empty() {
        return;
    }
    let found: Vec<(u32, String)> = some.into_iter().filter_map(|h| title.text(h).map(|t| (h, t))).collect();
    texts(|t| t.is.extend(found));
}

/// Has the texts of these looked up: true once that is done.
fn look_up(all: impl IntoIterator<Item = u32>) -> bool {
    texts(|t| {
        for h in all {
            if t.asked.insert(h) {
                t.ask.push_back(h);
            }
        }
        t.ask.is_empty()
    })
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The streets' names, each with its text's.
fn streets(base: usize) -> Option<HashMap<u32, u32>> {
    let many = read_u32(base + TABLES).filter(|n| (1..=64).contains(n))?;
    let from = pointer(base + TABLES + 4)?;
    let mut out = HashMap::new();
    for table in (0..many as usize).filter_map(|i| pointer(from + i * 8)) {
        let Some(size) = read_u32(table + 0x30).filter(|n| (1..=0x1_0000).contains(n)) else { continue };
        let mut b = vec![0; size as usize * STREET];
        if pointer(table + 0x38).is_some_and(|at| read_into(at, &mut b)) {
            out.extend(b.chunks_exact(STREET).map(|s| (u32_at(s, 0), u32_at(s, 8))).filter(|s| s.0 != 0 && s.1 != 0));
        }
    }
    Some(out).filter(|o| !o.is_empty())
}

/// A place of one of the [`KINDS`].
#[derive(Clone, PartialEq)]
pub struct Shop {
    pub kind: usize,
    pub at: [i32; 2],
    /// Each number that may be its name's, and where it was: 0x000 in the
    /// entry, 0x100 in what it is, 0x300 in the first of its marks, and 0x400,
    /// 0x500 and 0x600 the first of its lists.
    pub words: Vec<(u16, u32)>,
}

/// What of a place could be its name. `entry`: 0xd0 bytes.
pub fn words(entry: &[u8]) -> Vec<(u16, u32)> {
    let mut out = Vec::new();
    let mut add = |from: u16, b: &[u8]| {
        out.extend(b.chunks_exact(4).enumerate().map(|(i, _)| (from + i as u16 * 4, u32_at(b, i * 4))).filter(|w| w.1 > 0xffff && w.1 < 0xffff_0000));
    };
    let p = |at: usize| usize::from_le_bytes(entry[at..at + 8].try_into().expect("8 bytes"));
    add(0, &entry[..4]);
    add(0x18, &entry[0x18..0x30]);
    add(0x90, &entry[0x90..0x94]);
    add(0xc0, &entry[0xc0..0xcc]);
    for (from, at, long) in [(0x100, p(8), 0x90), (0x300, p(0x58), 0x40)] {
        let mut b = vec![0; long];
        if at != 0 && read_into(at, &mut b) {
            add(from, &b);
        }
    }
    for (from, list) in [(0x400, 0x30), (0x500, 0x40), (0x600, 0xb0)] {
        if u32_at(entry, list + 4) != 0
            && let Some(b) = read::<4>(p(list + 8))
        {
            add(from, &b);
        }
    }
    out
}

/// Whether a text can be a place's name.
fn name(t: &str) -> bool {
    (2..=40).contains(&t.chars().count()) && t.chars().any(char::is_alphabetic) && !t.contains(['{', '<', '_'])
}

/// Where the most places have a text, if that is not one and the same for all.
fn best(shops: &[Shop], text: &HashMap<u32, String>) -> Option<u16> {
    let mut at: HashMap<u16, (usize, HashSet<&str>)> = HashMap::new();
    for (from, w) in shops.iter().flat_map(|s| &s.words) {
        if let Some(t) = text.get(w).filter(|t| name(t)) {
            let a = at.entry(*from).or_default();
            a.0 += 1;
            a.1.insert(t);
        }
    }
    let mut all: Vec<_> = at.into_iter().collect();
    all.sort_unstable_by_key(|a| (std::cmp::Reverse(a.1.0), a.0));
    for (from, (many, texts)) in all.iter().filter(|a| a.1.0 > 2).take(12) {
        let mut some: Vec<_> = texts.iter().take(6).collect();
        some.sort_unstable();
        tracing::info!(places = many, texts = texts.len(), ?some, "car map: texts at {from:#x} of the places");
    }
    // (One of a kind here and there is chance.)
    all.into_iter().find(|(_, (many, texts))| *many > 2 && many * 10 >= shops.len() && texts.len() * 8 >= *many).map(|a| a.0)
}

fn quoted(t: &str) -> String {
    let t: String = t.chars().filter(|c| !c.is_control()).take(48).collect();
    format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `{"1234":"Ocean Drive"}`, by the numbers that the roads have.
fn told_streets(streets: &HashMap<u32, u32>, text: &HashMap<u32, String>) -> String {
    let mut all: Vec<_> = streets.iter().filter_map(|(k, t)| Some(format!("\"{k}\":{}", quoted(text.get(t)?)))).collect();
    all.sort_unstable();
    format!("{{{}}}", all.join(","))
}

/// `{"kinds":["bar"],"at":[[0,12,-5,"Its name"],[0,7,7]]}`.
fn told_shops(shops: &[Shop], from: Option<u16>, text: &HashMap<u32, String>) -> String {
    let one = |s: &Shop| {
        let named = s.words.iter().find(|w| Some(w.0) == from).and_then(|w| text.get(&w.1)).filter(|t| name(t));
        format!("[{},{},{}{}]", s.kind, s.at[0], s.at[1], named.map_or_else(String::new, |t| format!(",{}", quoted(t))))
    };
    let kinds: Vec<String> = KINDS.iter().map(|k| quoted(k)).collect();
    format!("{{\"kinds\":[{}],\"at\":[{}]}}", kinds.join(","), shops.iter().map(one).collect::<Vec<_>>().join(","))
}

/// What the program was told of the names, and what is to be told.
#[derive(Default)]
pub struct Names {
    streets: HashMap<u32, u32>,
    shops: Vec<Shop>,
    told: [String; 2],
}

impl Names {
    /// The text of a street, by the number a road node has.
    pub fn street(&self, node: u32) -> String {
        self.streets.get(&node).and_then(|h| texts(|t| t.is.get(h).cloned())).unwrap_or_default()
    }

    /// Now and then, as the title adds to both while it loads.
    pub fn look(&mut self, base: usize, shops: Vec<Shop>) {
        if !shops.is_empty() {
            self.shops = shops;
        }
        if let Some(new) = streets(base) {
            self.streets = new;
        }
    }

    /// The streets and the places, each if it is new.
    pub fn news(&mut self) -> [Option<String>; 2] {
        // The streets first: they are few.
        let streets = look_up(self.streets.values().copied());
        if self.streets.is_empty() && self.shops.is_empty() || !streets {
            return [None, None];
        }
        let done = look_up(self.shops.iter().flat_map(|s| s.words.iter().map(|w| w.1)));
        // (Until their names are there, the places go without.)
        if !done && !self.told[1].is_empty() {
            return [None, None];
        }
        let text = texts(|t| t.is.clone());
        let from = done.then(|| best_once(&self.shops, &text)).flatten();
        let new = [told_streets(&self.streets, &text), told_shops(&self.shops, from, &text)];
        let mut out = [None, None];
        for i in 0..2 {
            if new[i] != self.told[i] {
                self.told[i].clone_from(&new[i]);
                out[i] = Some(new[i].clone());
            }
        }
        if out[0].is_some() {
            tracing::info!(streets = self.streets.len(), named = new[0].matches("\":\"").count(), "car map: the streets' names");
        }
        out
    }
}

/// [`best`], worked out again only for other places.
fn best_once(shops: &[Shop], text: &HashMap<u32, String>) -> Option<u16> {
    static LAST: Mutex<(usize, Option<u16>)> = Mutex::new((0, None));
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 != shops.len() {
        *last = (shops.len(), best(shops, text));
        tracing::info!(places = shops.len(), from = ?last.1.map(|f| format!("{f:#x}")), "car map: the places' names");
    }
    last.1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shop(kind: usize, words: &[(u16, u32)]) -> Shop {
        Shop { kind, at: [kind as i32, -5], words: words.to_vec() }
    }

    #[test]
    fn the_name_is_where_most_have_a_text() {
        let text: HashMap<u32, String> = [(1, "Uncle Jack's"), (2, "Lucky \"Plucker\""), (3, "Buy"), (4, "OK_KEY"), (5, "Nine1Nine")].map(|(h, t)| (h, t.to_owned())).into();
        let shops = [shop(0, &[(0x100, 1), (0x18, 3)]), shop(1, &[(0x100, 2), (0x18, 4)]), shop(0, &[(0x100, 5), (0x300, 1)]), shop(2, &[(0x18, 9)])];
        assert_eq!(best(&shops, &text), Some(0x100));
        assert_eq!(best(&shops[..2], &text), None);
        let same: Vec<Shop> = (0..20).map(|_| shop(0, &[(0x18, 3)])).collect();
        assert_eq!(best(&same, &text), None);
        let all = told_shops(&shops, Some(0x100), &text);
        assert!(all.ends_with(r#""at":[[0,0,-5,"Uncle Jack's"],[1,1,-5,"Lucky \"Plucker\""],[0,0,-5,"Nine1Nine"],[2,2,-5]]}"#), "{all}");
        assert_eq!(told_streets(&[(7, 1), (8, 6)].into(), &text), r#"{"7":"Uncle Jack's"}"#);
    }
}
