//! What the game's TV channels show: its own tables of channels, programmes
//! and videos, read from the running game, and the order in which its TVs go
//! through them. Nothing of it is kept in this add-on. Build 1.0.2.1 only.
//!
//! - The tables are the title's hash tables ([`table`]): a channel has slots,
//!   each a wish for a programme by its tags ([`Query`]); a programme has
//!   parts, each a wish for one or more videos ([`Part`]); a video has tags.
//! - There is no timetable. A TV of the game's starts a channel at a random
//!   part of its first programme and goes on from there. So has each channel
//!   here a place of its own ([`Air`]), which goes on while nobody watches.
//! - The rules are those of the title's scripts (program 0x08d17348). They also
//!   work out a tag for the time of day, but nothing there uses it.

use std::collections::{BTreeMap, BTreeSet};

/// The game's memory: whether all bytes of `to` were read from an address.
pub(crate) trait Memory {
    fn read(&self, at: usize, to: &mut [u8]) -> bool;

    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        let mut b = [0; N];
        self.read(at, &mut b).then_some(b)
    }

    fn number(&self, at: usize) -> Option<u32> {
        self.bytes(at).map(u32::from_le_bytes)
    }

    fn pointer(&self, at: usize) -> Option<usize> {
        self.bytes(at).map(u64::from_le_bytes).filter(|&p| p >= 0x1_0000 && p >> 47 == 0).map(|p| p as usize)
    }
}

const MEDIA: usize = 0x098f_81e0;
const CHANNELS: usize = 0x098f_8200;
const PROGRAMMES: usize = 0x098f_8210;
const CONDITIONS: usize = 0x07ef_e930;

/// The code these were read from.
pub(crate) const SITES: [(usize, &[u8]); 4] = [
    (0x02b3_ea50, &[0x8b, 0x15, 0x8a, 0x97, 0xdb, 0x06]),
    (0x03e9_48c7, &[0x8b, 0x15, 0x33, 0x39, 0xa6, 0x05]),
    (0x01b8_185f, &[0x8b, 0x05, 0xab, 0x69, 0xd7, 0x07, 0x4c, 0x8b, 0x2d, 0xac, 0x69, 0xd7, 0x07]),
    (0x02f0_50f1, &[0x44, 0x8b, 0x05, 0x38, 0x98, 0xff, 0x04]),
];

/// The most groups of a table, slots, parts and tags taken.
const GROUPS: u32 = 4096;
const SLOTS: usize = 256;
const PARTS: usize = 256;
const TAGS: usize = 128;

pub(crate) const AD: u32 = joaat("ad");
/// One of a sort in a hundred, one in ten, three in ten, and the others.
const RARE: [u32; 4] = [0x3277_d9a2, 0x73e5_060f, 0x14d1_a81b, 0x4531_6b68];
/// Until its length is known, an advert counts for this many seconds.
const ADVERT: f32 = 30.0;
/// A channel does not show its last videos again if there are others.
const RECENT: usize = 10;

/// The title's hash of a name.
pub(crate) const fn joaat(s: &str) -> u32 {
    let (s, mut h, mut i) = (s.as_bytes(), 0u32, 0);
    while i < s.len() {
        h = h.wrapping_add(s[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Query {
    /// Needed.
    pub all: Vec<u32>,
    /// Needed as well; of a video, what the next part has to have.
    pub link: Vec<u32>,
    pub not: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Part {
    /// One video.
    One { of: Query, keeps: bool, passes: bool, network: bool, other: u32, chance: u32 },
    /// One for each of some of the tags, which are shuffled.
    Several { tags: Vec<u32>, of: Query, keeps: bool, passes: bool, network: bool, least: u32, most: u32, other: u32, rarity: bool, chance: u32 },
    List(Vec<u32>),
    /// Some of a list, shuffled.
    Some { list: Vec<u32>, least: u32, most: u32 },
    /// Adverts for one of these times, in seconds.
    Adverts { of: Query, network: bool, seconds: Vec<f32> },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Channel {
    pub id: u32,
    /// Its network's tag.
    pub network: u32,
    pub slots: Vec<Query>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Programme {
    pub id: u32,
    pub is: Query,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Video {
    pub is: Query,
    /// It is only shown once this has come true (0: always).
    pub condition: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Guide {
    pub channels: Vec<Channel>,
    pub programmes: Vec<Programme>,
    pub videos: BTreeMap<u32, Video>,
}

/// The entries of the title's hash table at `at`, `long` bytes each: their keys
/// and addresses. It has groups of 16 control bytes, the high bit set where
/// there is nothing, and as many entries.
fn table(m: &impl Memory, at: usize, long: usize) -> Vec<(u32, usize)> {
    let Some(groups) = m.number(at).filter(|&n| n > 0 && n <= GROUPS) else { return Vec::new() };
    let Some(from) = m.pointer(at + 8) else { return Vec::new() };
    let mut all = Vec::new();
    for group in (0..groups as usize).map(|g| from + g * (16 + 16 * long)) {
        let Some(used) = m.bytes::<16>(group) else { return Vec::new() };
        for entry in (0..16).filter(|&n| used[n] & 0x80 == 0).map(|n| group + 16 + n * long) {
            all.extend(m.number(entry).filter(|&key| key != 0).map(|key| (key, entry)));
        }
    }
    all
}

/// A list of the title's: an address and a number of 16 bits.
fn list(m: &impl Memory, at: usize, most: usize) -> Vec<u32> {
    let many = m.bytes(at + 8).map_or(0, u16::from_le_bytes) as usize;
    let from = m.pointer(at).filter(|_| many > 0 && many <= most);
    let mut raw = vec![0; many * 4];
    match from {
        Some(from) if m.read(from, &mut raw) => raw.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(),
        _ => Vec::new(),
    }
}

fn query(m: &impl Memory, at: usize) -> Query {
    Query { all: list(m, at, TAGS), link: list(m, at + 0x10, TAGS), not: list(m, at + 0x20, TAGS) }
}

/// The number a function returns that does only that.
fn constant(m: &impl Memory, function: usize) -> Option<u32> {
    match m.bytes::<6>(function)? {
        [0x31 | 0x33, 0xc0, 0xc3, ..] => Some(0),
        [0xb8, a, b, c, d, 0xc3] => Some(u32::from_le_bytes([a, b, c, d])),
        _ => None,
    }
}

fn part(m: &impl Memory, at: usize) -> Option<Part> {
    // Its second virtual function says which kind it is.
    let kind = constant(m, m.pointer(m.pointer(at)? + 8)?)?;
    let yes = |o: usize| m.bytes::<1>(at + o).is_some_and(|b| b[0] != 0);
    let n = |o: usize| m.number(at + o).unwrap_or(0);
    Some(match kind {
        0 => Part::One { of: query(m, at + 8), keeps: yes(0x38), passes: yes(0x39), network: yes(0x3a), other: n(0x3c), chance: n(0x40) },
        1 => Part::Several {
            of: query(m, at + 8),
            keeps: yes(0x38),
            passes: yes(0x39),
            // (Only the script's side reads this one from 0x3a.)
            network: yes(0x38),
            least: n(0x3c),
            most: n(0x40),
            tags: list(m, at + 0x48, TAGS),
            other: n(0x58),
            rarity: yes(0x5c),
            chance: n(0x60),
        },
        2 => Part::List(list(m, at + 8, PARTS)),
        3 => Part::Some { list: list(m, at + 8, PARTS), least: n(0x18), most: n(0x1c) },
        4 => Part::Adverts { of: query(m, at + 8), network: yes(0x38), seconds: list(m, at + 0x40, TAGS).into_iter().map(f32::from_bits).collect() },
        _ => return None,
    })
}

impl Guide {
    /// The title's tables, its image at `base`; none if they are not there
    /// (yet). The second: how many parts were of no known kind.
    pub(crate) fn read(m: &impl Memory, base: usize) -> Option<(Self, usize)> {
        let videos = table(m, base + MEDIA, 0x48).into_iter().map(|(key, at)| (key, Video { is: query(m, at + 8), condition: m.number(at + 0x3c).unwrap_or(0) }));
        let videos: BTreeMap<u32, Video> = videos.collect();
        let mut unknown = 0;
        let mut programmes = Vec::new();
        for (id, at) in table(m, base + PROGRAMMES, 0x48) {
            let many = m.bytes(at + 0x40).map_or(0, u16::from_le_bytes) as usize;
            let from = m.pointer(at + 0x38).unwrap_or(0);
            let parts: Vec<_> = (0..many.min(PARTS)).map(|n| m.pointer(from + n * 8).and_then(|at| part(m, at))).collect();
            unknown += parts.iter().filter(|p| p.is_none()).count();
            programmes.push(Programme { id, is: query(m, at + 8), parts: parts.into_iter().flatten().collect() });
        }
        let mut channels = Vec::new();
        for (id, at) in table(m, base + CHANNELS, 0x30) {
            let many = m.bytes(at + 0x20).map_or(0, u16::from_le_bytes) as usize;
            let from = m.pointer(at + 0x18).unwrap_or(0);
            let slots = (0..many.min(SLOTS)).map(|n| query(m, from + n * 0x30)).collect();
            channels.push(Channel { id, network: m.number(at + 0x10).unwrap_or(0), slots });
        }
        // (Their order in a table is by chance.)
        channels.sort_by_key(|c| c.id);
        programmes.sort_by_key(|p| p.id);
        let all = !videos.is_empty() && !channels.is_empty() && !programmes.is_empty();
        all.then_some((Self { channels, programmes, videos }, unknown))
    }

    /// The programmes that fit a slot.
    fn fitting<'a>(&'a self, slot: &'a Query) -> impl Iterator<Item = usize> + 'a {
        let fits = |p: &Programme| slot.all.iter().all(|t| p.is.all.contains(t)) && !p.is.all.iter().any(|t| slot.not.contains(t));
        (0..self.programmes.len()).filter(move |&n| fits(&self.programmes[n]))
    }

    /// Every video a channel can come to show.
    pub(crate) fn reach(&self, channel: &Channel) -> BTreeSet<u32> {
        let mut all = BTreeSet::new();
        let programmes: BTreeSet<usize> = channel.slots.iter().flat_map(|s| self.fitting(s)).collect();
        for part in programmes.iter().flat_map(|&n| &self.programmes[n].parts) {
            let with = |tags: Vec<u32>| self.videos.iter().filter(move |(_, v)| tags.iter().all(|t| v.is.all.contains(t))).map(|(&id, _)| id);
            let network = |yes: bool| Some(channel.network).filter(|&n| yes && n != 0);
            match part {
                Part::One { of, network: n, .. } => all.extend(with(of.all.iter().copied().chain(network(*n)).collect())),
                Part::Several { tags, of, network: n, .. } => tags.iter().for_each(|&t| all.extend(with(of.all.iter().copied().chain([t]).chain(network(*n)).collect()))),
                Part::List(list) | Part::Some { list, .. } => all.extend(list.iter().filter(|id| self.videos.contains_key(id))),
                Part::Adverts { of, network: n, .. } => all.extend(with(of.all.iter().copied().chain([AD]).chain(network(*n)).collect())),
            }
        }
        all
    }
}

/// Whether a video's condition has come true, as the title looks it up.
pub(crate) fn come_true(m: &impl Memory, base: usize, condition: u32) -> bool {
    // (The table's entries: the condition, and what holds it 8 on.)
    let found = || {
        let groups = m.number(base + CONDITIONS).filter(|&n| n > 0)?;
        let from = m.pointer(base + CONDITIONS + 8)?;
        for step in 0..groups.min(GROUPS) {
            let group = from + ((condition >> 7).wrapping_add(step) & (groups - 1)) as usize * 0x110;
            let used = m.bytes::<16>(group)?;
            let at = (0..16).filter(|&n| u32::from(used[n]) == condition & 0x7f).map(|n| group + 16 + n * 16);
            if let Some(at) = at.into_iter().find(|&at| m.number(at) == Some(condition)) {
                return m.bytes::<1>(m.pointer(at + 8)? + 0x18);
            }
            if used.contains(&0x80) {
                return None;
            }
        }
        None
    };
    condition == 0 || found().is_some_and(|b| b[0] & 1 != 0)
}

pub(crate) struct Random(pub u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % n.max(1)
    }

    fn between(&mut self, least: u32, most: u32) -> usize {
        least as usize + self.below(most.saturating_sub(least) as usize + 1)
    }

    fn shuffled(&mut self, mut list: Vec<u32>) -> Vec<u32> {
        for n in (1..list.len()).rev() {
            list.swap(n, self.below(n + 1));
        }
        list
    }
}

/// What a choice depends on.
pub(crate) struct Now<'a> {
    pub guide: &'a Guide,
    pub random: &'a mut Random,
    /// Tags that must not be shown.
    pub never: &'a [u32],
    /// Whether a video may be shown at all.
    pub may: &'a dyn Fn(u32, &Video) -> bool,
    /// How often each was shown, and the lengths known, in seconds.
    pub shown: &'a BTreeMap<u32, u32>,
    pub long: &'a BTreeMap<u32, f32>,
}

/// Where a part is.
#[derive(Clone, Debug, Default, PartialEq)]
struct Place {
    done: bool,
    /// What is still to come, the next one last.
    left: Vec<u32>,
    /// An advert break's: its rest in seconds, and the tags it has shown.
    rest: f32,
    seen: Vec<u32>,
}

impl Place {
    fn new(part: &Part, random: &mut Random) -> Self {
        let some = |list: &Vec<u32>, least, most, random: &mut Random| {
            // (As the scripts have it: the number is the last one's index.)
            let many = random.between(least, most) + 1;
            let mut list = random.shuffled(list.clone());
            list.truncate(many);
            list
        };
        match part {
            Part::One { .. } => Self::default(),
            Part::Several { tags, least, most, .. } => Self { left: some(tags, *least, *most, random), ..Self::default() },
            Part::Some { list, least, most } => Self { left: some(list, *least, *most, random), ..Self::default() },
            Part::List(list) => Self { left: list.iter().rev().copied().collect(), ..Self::default() },
            Part::Adverts { seconds, .. } => Self { rest: seconds.get(random.below(seconds.len())).copied().unwrap_or(0.0), ..Self::default() },
        }
    }
}

/// A channel's place in what it shows.
#[derive(Clone, Debug, Default)]
pub(crate) struct Air {
    slot: usize,
    programme: Option<usize>,
    part: usize,
    places: Vec<Place>,
    /// What the video before asks of the next.
    link: Vec<u32>,
    recent: Vec<u32>,
}

impl Air {
    fn enter(&mut self, channel: &Channel, now: &mut Now) {
        let all: Vec<usize> = channel.slots.get(self.slot).map_or_else(Vec::new, |s| now.guide.fitting(s).collect());
        self.programme = all.get(now.random.below(all.len())).copied();
        self.restart(now);
    }

    fn restart(&mut self, now: &mut Now) {
        let parts = self.programme.map_or(&[][..], |n| &now.guide.programmes[n].parts);
        self.places = parts.iter().map(|p| Place::new(p, now.random)).collect();
        (self.part, self.link) = (0, Vec::new());
    }

    /// The next video, as the game's TVs go on.
    pub(crate) fn next(&mut self, channel: &Channel, now: &mut Now) -> Option<u32> {
        if self.programme.is_none() && !channel.slots.is_empty() {
            self.enter(channel, now);
            // As they start: anywhere in it.
            self.part = now.random.below(self.places.len());
        }
        for _ in 0..=channel.slots.len() {
            if channel.slots.is_empty() {
                break;
            }
            if self.slot >= channel.slots.len() {
                self.slot = 0;
                self.enter(channel, now);
            }
            if let Some(video) = self.in_programme(channel, now) {
                return Some(self.showing(video));
            }
            self.slot += 1;
            self.enter(channel, now);
        }
        // Nothing fits: one of its adverts, as they do.
        let video = self.pick(&[Some(AD), Some(channel.network).filter(|&n| n != 0)].into_iter().flatten().collect::<Vec<_>>(), &[], now);
        video.map(|v| self.showing(v))
    }

    fn showing(&mut self, video: u32) -> u32 {
        self.recent.push(video);
        if self.recent.len() > RECENT {
            self.recent.remove(0);
        }
        video
    }

    fn in_programme(&mut self, channel: &Channel, now: &mut Now) -> Option<u32> {
        let guide = now.guide;
        let programme = &guide.programmes[self.programme?];
        // (A slot's own second list goes along to the parts.)
        let extra = channel.slots.get(self.slot).map_or(&[][..], |s| &s.link);
        while let Some(part) = programme.parts.get(self.part) {
            if let Some(video) = self.in_part(part, channel, extra, now) {
                if matches!(part, Part::One { passes: true, .. } | Part::Several { passes: true, .. }) {
                    self.link = guide.videos.get(&video).map_or_else(Vec::new, |v| v.is.link.clone());
                }
                return Some(video);
            }
            self.places[self.part] = Place::new(part, now.random);
            self.part += 1;
        }
        self.restart(now);
        None
    }

    fn in_part(&mut self, part: &Part, channel: &Channel, extra: &[u32], now: &mut Now) -> Option<u32> {
        let network = |yes: bool| Some(channel.network).filter(|&n| yes && n != 0);
        // The tags a part needs besides its own.
        let asked = |keeps: bool, passes: bool, net: bool, tags: &mut Vec<u32>| {
            if keeps {
                tags.extend(&self.link);
            }
            if keeps || passes {
                tags.extend(extra);
            }
            tags.extend(network(net));
        };
        match part {
            Part::One { of, keeps, passes, network: net, other, chance } => {
                if self.places[self.part].done || now.random.below(101) > *chance as usize {
                    return None;
                }
                let mut tags = [of.all.as_slice(), &of.link].concat();
                asked(*keeps, *passes, *net, &mut tags);
                let video = self.pick(&tags, &[], now).or_else(|| self.instead(*other, channel, of, now));
                self.places[self.part].done = video.is_some();
                video
            }
            Part::Several { of, keeps, passes, network: net, other, rarity, chance, .. } => {
                if now.random.below(101) > *chance as usize {
                    return None;
                }
                let tag = self.places[self.part].left.pop()?;
                let mut tags = [&[tag], of.all.as_slice()].concat();
                asked(*keeps, *passes, *net, &mut tags);
                if *rarity {
                    let which = match now.random.below(96) {
                        0 => 0,
                        1..11 => 1,
                        11..41 => 2,
                        _ => 3,
                    };
                    for r in [RARE[which], RARE[3]] {
                        let with = [tags.as_slice(), &[r]].concat();
                        if let Some(video) = self.pick(&with, &[], now) {
                            return Some(video);
                        }
                    }
                }
                self.pick(&tags, &[], now).or_else(|| self.instead(*other, channel, of, now))
            }
            Part::List(_) | Part::Some { .. } => loop {
                let id = self.places[self.part].left.pop()?;
                if now.guide.videos.get(&id).is_some_and(|v| (now.may)(id, v)) {
                    return Some(id);
                }
            },
            Part::Adverts { of, network: net, .. } => {
                if self.places[self.part].rest <= 0.0 {
                    return None;
                }
                let seen = std::mem::take(&mut self.places[self.part].seen);
                let mut tags = [of.all.as_slice(), &[AD]].concat();
                tags.extend(network(*net));
                let plain: Vec<u32> = [AD].into_iter().chain(network(*net)).collect();
                let video = self.pick(&tags, &seen, now).or_else(|| self.pick(&plain, &seen, now)).or_else(|| self.pick(&plain, &[], now));
                let place = &mut self.places[self.part];
                place.seen = seen;
                let video = video?;
                place.rest -= now.long.get(&video).copied().unwrap_or(ADVERT);
                // (What all adverts have is no reason to leave one out.)
                let own = now.guide.videos[&video].is.link.iter().filter(|t| !tags.contains(t));
                place.seen.extend(own);
                Some(video)
            }
        }
    }

    /// A part's other wish.
    fn instead(&self, other: u32, channel: &Channel, of: &Query, now: &mut Now) -> Option<u32> {
        let tags = [&[other, channel.network], of.all.as_slice()].concat();
        if other == 0 { None } else { self.pick(&tags.into_iter().filter(|&t| t != 0).collect::<Vec<_>>(), &[], now) }
    }

    /// Of the videos with all these tags, the one shown least.
    fn pick(&self, tags: &[u32], seen: &[u32], now: &mut Now) -> Option<u32> {
        let mut best: Option<(usize, u32)> = None;
        for (&id, v) in &now.guide.videos {
            let barred = |t: &u32| now.never.contains(t) || seen.contains(t);
            let fits = !tags.is_empty() && tags.iter().all(|t| v.is.all.contains(t));
            if !fits || v.is.all.iter().chain(&v.is.link).any(barred) || !(now.may)(id, v) {
                continue;
            }
            let shown = now.shown.get(&id).copied().unwrap_or(0) as usize;
            let score = (shown * 1000 + now.random.below(1000)) * if self.recent.contains(&id) { 2 } else { 1 } + if self.recent.contains(&id) { 1000 } else { 0 };
            if best.is_none_or(|(least, _)| score < least) {
                best = Some((score, id));
            }
        }
        best.map(|b| b.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guide() -> Guide {
        let video = |all: &[u32], link: &[u32], condition| Video { is: Query { all: all.to_vec(), link: link.to_vec(), not: vec![] }, condition };
        let one = |tag: u32, keeps, passes| Part::One { of: Query { all: vec![tag], ..Query::default() }, keeps, passes, network: false, other: 0, chance: 100 };
        Guide {
            channels: vec![Channel { id: 1, network: 100, slots: vec![Query { all: vec![7], link: vec![], not: vec![8] }, Query { all: vec![9], ..Query::default() }] }],
            programmes: vec![
                Programme { id: 1, is: Query { all: vec![7], ..Query::default() }, parts: vec![one(20, false, true), one(21, true, false), Part::Adverts { of: Query::default(), network: true, seconds: vec![60.0] }] },
                Programme { id: 2, is: Query { all: vec![7, 8], ..Query::default() }, parts: vec![Part::List(vec![99])] },
                Programme { id: 3, is: Query { all: vec![9], ..Query::default() }, parts: vec![Part::List(vec![4, 5])] },
            ],
            videos: BTreeMap::from([
                (1, video(&[20], &[50], 0)),
                (2, video(&[21, 50], &[], 0)),
                (3, video(&[21, 51], &[], 0)),
                (4, video(&[], &[], 0)),
                (5, video(&[], &[], 1)),
                (10, video(&[AD, 100], &[], 0)),
                (11, video(&[AD, 100], &[], 0)),
                (12, video(&[AD, 101], &[], 0)),
                (13, video(&[AD, 100, 66], &[], 0)),
                (99, video(&[], &[], 0)),
            ]),
        }
    }

    #[test]
    fn a_channel_goes_through_its_programmes() {
        let (guide, may, long) = (guide(), |_: u32, v: &Video| v.condition == 0, BTreeMap::from([(10, 20.0), (11, 40.0)]));
        for seed in 1..60 {
            let (mut random, mut air, mut shown) = (Random(seed * 7919), Air::default(), BTreeMap::new());
            let mut all = Vec::new();
            for _ in 0..40 {
                let id = air.next(&guide.channels[0], &mut Now { guide: &guide, random: &mut random, never: &[66], may: &may, shown: &shown, long: &long }).unwrap();
                *shown.entry(id).or_default() += 1;
                all.push(id);
            }
            assert!(all.iter().all(|id| [1, 2, 3, 4, 10, 11].contains(id)), "nothing of others, locked or kept out: {all:?}");
            // After the first round, which starts anywhere: both parts, what
            // the first asked for, a minute of adverts, the other programme.
            let from = all.iter().position(|&id| id == 4).unwrap() + 1;
            let round = &all[from..];
            let end = round.iter().position(|&id| id == 4).unwrap();
            assert_eq!(round[..2], [1, 2], "{all:?}");
            assert!((2..=3).contains(&(end - 2)) && round[2..end].iter().all(|id| [10, 11].contains(id)), "{all:?}");
        }
    }

    #[test]
    fn what_a_channel_can_show() {
        let guide = guide();
        assert_eq!(guide.reach(&guide.channels[0]).into_iter().collect::<Vec<_>>(), [1, 2, 3, 4, 5, 10, 11, 13]);
        assert_eq!(joaat("ad"), 0xd3b2_39ea);
        assert_eq!(joaat("TV/SHOW_BYB_BLIND"), 0x484a_4209);
    }
}
