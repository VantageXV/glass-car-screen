//! The controller and the keyboard on the car's screen (`crate::carscreen`).
//! What each does there is the player's to choose ([`Bindings`], the
//! `LARP_CAR_SCREEN_*` lines of lmb.toml). Both work at any time, and the
//! mouse too (`super::mouse`).
//!
//! While the screen is used, the left stick, its click (unless the car has
//! several screens on: it goes to the next then), the triggers and every key
//! with no use there still go to the game; the rest of the pad goes
//! to the screen. The menu button ends it and reaches the game.
//!
//! The toggle may be two buttons at once (LB and RB). In a car whose screen
//! can be used, each of them alone reaches the game [`TOGETHER`] late, or on
//! its release if that is sooner: else every toggle would also pull the
//! handbrake. On the screen they act on their release. A button or key that
//! was down when it changed hands reaches neither side until it is let go.
//!
//! While the player types there (`crate::carscreen::typing`), no key reaches
//! the game or has its use here: the window's messages have what is typed.

use super::{A, B, DOWN, KeyState, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PADS, PadState, RIGHT, RIGHT_SHOULDER, RIGHT_STICK, UP, VIEW, X, Y};

/// Microseconds, as all times here: how far apart the toggle's buttons may
/// go down.
const TOGETHER: u64 = 150_000;
/// How long a button let go within that is down for the game.
const TAP: u64 = 60_000;
/// A held direction's: to the first repeat, and between them.
const REPEAT: [u64; 2] = [400_000, 110_000];
/// The right stick's rest.
const REST: f32 = 0.2;
/// Of the wheel in a second, the stick held right over.
const NOTCHES: f32 = 14.0;
/// Widths of the picture in a second, the same.
const SPEED: f32 = 1.1;
/// The pad's buttons, by bit.
const BUTTONS: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Toggle,
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
    Menu,
    Play,
    Previous,
    Next,
    Switch,
    Cursor,
    Display,
}

/// Each action, its name in lmb.toml after `LARP_CAR_SCREEN_`, and what it is
/// on unless that says otherwise.
const ACTIONS: [(Action, &str, &str); 14] = [
    (Action::Toggle, "TOGGLE", "F2, PAD_LB+PAD_RB"),
    (Action::Up, "UP", "UP, PAD_UP"),
    (Action::Down, "DOWN", "DOWN, PAD_DOWN"),
    (Action::Left, "LEFT", "LEFT, PAD_LEFT"),
    (Action::Right, "RIGHT", "RIGHT, PAD_RIGHT"),
    (Action::Select, "SELECT", "ENTER, PAD_A"),
    (Action::Back, "BACK", "BACKSPACE, PAD_B"),
    (Action::Menu, "MENU", "HOME, PAD_Y"),
    (Action::Play, "PLAY", "P, PAD_X"),
    (Action::Previous, "PREVIOUS", "PAGEUP, PAD_LB"),
    (Action::Next, "NEXT", "PAGEDOWN, PAD_RB"),
    (Action::Switch, "SWITCH", "TAB, PAD_VIEW"),
    (Action::Cursor, "CURSOR", "PAD_RS"),
    // (Last: what is on another action too stays that one's.)
    (Action::Display, "DISPLAY", "END, PAD_LS"),
];

const NAMES: [(&str, u32); BUTTONS] = [
    ("A", A),
    ("B", B),
    ("X", X),
    ("Y", Y),
    ("UP", UP),
    ("DOWN", DOWN),
    ("LEFT", LEFT),
    ("RIGHT", RIGHT),
    ("LB", LEFT_SHOULDER),
    ("RB", RIGHT_SHOULDER),
    ("LS", LEFT_STICK),
    ("RS", RIGHT_STICK),
    ("VIEW", VIEW),
    ("MENU", MENU),
];

/// What an action is on: keys, and pad buttons (each entry all at once).
#[derive(Clone, Debug, Default, PartialEq)]
struct On {
    keys: Vec<u8>,
    pads: Vec<u32>,
    /// The first of each, as the car screen shows it.
    names: [String; 2],
}

/// `F2, PAD_LB+PAD_RB`: none if a part of it is not known here.
fn parse(setting: &str) -> Option<On> {
    let mut on = On::default();
    if setting.trim().eq_ignore_ascii_case("none") {
        return Some(on);
    }
    for part in setting.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let upper = part.to_ascii_uppercase();
        if upper.starts_with("PAD_") {
            let buttons: Option<Vec<&(&str, u32)>> = upper
                .split('+')
                .map(|b| b.trim().strip_prefix("PAD_").and_then(|b| NAMES.iter().find(|n| n.0 == b)))
                .collect();
            let buttons = buttons?;
            if on.pads.is_empty() {
                on.names[1] = buttons.iter().map(|b| b.0).collect::<Vec<_>>().join("+");
            }
            on.pads.push(buttons.iter().fold(0, |m, b| m | b.1));
        } else {
            let key = super::mouse::parse_vk(part)?;
            if on.keys.is_empty() {
                let (first, rest) = upper.split_at(upper.chars().next()?.len_utf8());
                on.names[0] = format!("{first}{}", rest.to_ascii_lowercase());
            }
            on.keys.push(key);
        }
    }
    (!on.keys.is_empty() || !on.pads.is_empty()).then_some(on)
}

#[derive(Debug)]
pub(crate) struct Bindings([On; ACTIONS.len()]);

impl Bindings {
    fn from(setting: impl Fn(&str) -> Option<String>) -> Self {
        Self(std::array::from_fn(|i| {
            let (action, name, usual) = ACTIONS[i];
            let usual = || parse(usual).expect("the usual ones are known");
            match setting(name).filter(|s| !s.trim().is_empty()) {
                Some(s) => parse(&s).unwrap_or_else(|| {
                    tracing::warn!(setting = s, "car screen: LARP_CAR_SCREEN_{name} is not understood, using {}", ACTIONS[i].2);
                    usual()
                }),
                None => {
                    let mut on = usual();
                    // The setting before there were these.
                    if let Some(old) = (action == Action::Toggle).then(|| setting("KEY")).flatten().as_deref().and_then(parse)
                        && !old.keys.is_empty()
                    {
                        (on.keys, on.names[0]) = (old.keys, old.names[0].clone());
                    }
                    on
                }
            }
        }))
    }

    fn on(&self, action: Action) -> &On {
        &self.0[action as usize]
    }

    pub(crate) fn toggles(&self, key: usize) -> bool {
        self.on(Action::Toggle).keys.iter().any(|&k| usize::from(k) == key)
    }

    /// The short name of what `action` is on, for the car screen's hints.
    pub(crate) fn name(&self, action: Action, device: Device) -> &str {
        &self.on(action).names[usize::from(device == Device::Pad)]
    }

    /// What is held for the screen's power, at most 12 characters.
    pub(crate) fn hold_name(&self, device: Device) -> &'static str {
        static NAMES: [std::sync::OnceLock<String>; 2] = [const { std::sync::OnceLock::new() }; 2];
        let name = || self.name(Action::Toggle, device).replace('+', " + ").chars().take(12).collect();
        NAMES[usize::from(device == Device::Pad)].get_or_init(name)
    }

    /// The buttons that make the toggle only together.
    fn shared(&self) -> u32 {
        self.on(Action::Toggle).pads.iter().filter(|m| m.count_ones() > 1).fold(0, |a, m| a | m)
    }

    /// The actions there are, the toggle aside: that for another screen only
    /// where there are `several`.
    fn actions(several: bool) -> impl Iterator<Item = Action> {
        ACTIONS.iter().map(|a| a.0).filter(move |&a| a != Action::Toggle && (several || a != Action::Display))
    }

    /// What the screen's button `bit` does.
    fn button(&self, bit: u32, several: bool) -> Option<Action> {
        Self::actions(several).find(|&a| self.on(a).pads.contains(&bit))
    }

    fn key(&self, vk: u8, several: bool) -> Option<Action> {
        Self::actions(several).find(|&a| {
            self.on(a).keys.iter().any(|&k| super::mouse::vk_matches(k, vk))
        })
    }
}

pub(crate) fn bindings() -> &'static Bindings {
    static BINDINGS: std::sync::OnceLock<Bindings> = std::sync::OnceLock::new();
    BINDINGS.get_or_init(|| Bindings::from(|name| std::env::var(format!("LARP_CAR_SCREEN_{name}")).ok()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Device {
    Keys,
    Pad,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Act {
    /// The toggle, pressed and let go.
    Toggle,
    /// The toggle, held ([`crate::carscreen::hold`]).
    Power,
    /// The toggle in a car whose screen cannot be used: say why.
    Why,
    End(&'static str),
    Key(&'static str),
    Wheel(i32),
    /// The pointer, across and down in widths of the picture.
    Move(f32, f32),
    Press(bool),
    /// The select button without a pointer.
    Select(bool),
    /// The pointer on or off.
    Cursor,
}

impl Act {
    /// What an action's going down does.
    fn of(action: Action, cursor: bool) -> Act {
        Act::Key(match action {
            Action::Up => "up",
            Action::Down => "down",
            Action::Left => "left",
            Action::Right => "right",
            Action::Select if cursor => return Act::Press(true),
            Action::Select => return Act::Select(true),
            Action::Back => "back",
            Action::Menu => "menu",
            Action::Play => "play",
            Action::Previous => "previous",
            Action::Next => "next",
            Action::Switch => "switch",
            Action::Display => "display",
            Action::Cursor => return Act::Cursor,
            Action::Toggle => return Act::Toggle,
        })
    }
}

fn repeats(action: Action) -> bool {
    matches!(action, Action::Up | Action::Down | Action::Left | Action::Right)
}

/// How the screen is used at the moment.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Now {
    pub can: bool,
    /// The car is on the list, whether or not its screen can be used.
    pub listed: bool,
    pub used: bool,
    pub cursor: bool,
    /// What is typed is text for the screen.
    pub typing: bool,
    /// The toggle can be held, for the screen's power.
    pub hold: bool,
    /// More than one screen of the car is on.
    pub several: bool,
}

/// What a pad's button or a key holds on the screen.
#[derive(Clone, Copy, Debug)]
struct Held {
    /// The direction that repeats, what holds it, and when.
    again: Option<(Action, u32, u64)>,
    /// What holds the pointer's button or select, and its release.
    pressed: Option<(u32, Act)>,
}

impl Held {
    const NONE: Held = Held { again: None, pressed: None };

    fn down(&mut self, action: Action, by: u32, cursor: bool, time: u64, acts: &mut Vec<Act>) {
        let act = Act::of(action, cursor);
        match act {
            Act::Press(true) => self.pressed = Some((by, Act::Press(false))),
            Act::Select(true) => self.pressed = Some((by, Act::Select(false))),
            _ => {}
        }
        if repeats(action) {
            self.again = Some((action, by, time + REPEAT[0]));
        }
        acts.push(act);
    }

    fn go_on(&mut self, held: impl Fn(u32) -> bool, time: u64, acts: &mut Vec<Act>) {
        if let Some((_, release)) = self.pressed.take_if(|p| !held(p.0)) {
            acts.push(release);
        }
        if let Some((action, by, at)) = self.again {
            if !held(by) {
                self.again = None;
            } else if time >= at {
                self.again = Some((action, by, time + REPEAT[1]));
                acts.push(Act::of(action, false));
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Pad {
    was: u32,
    last: u64,
    /// Down since before the pad changed hands.
    old: u32,
    /// The right stick is, too.
    old_stick: bool,
    /// When each button went down.
    at: [u64; BUTTONS],
    /// Those of the toggle the game is not told of yet.
    waiting: u32,
    /// Until when each is down for the game although it was let go.
    tap: [u64; BUTTONS],
    /// Those of the toggle that act once let go.
    fresh: u32,
    held: Held,
    turned: f32,
    /// How long the pointer has been moving, 0-1.
    ramp: f32,
    /// The toggle's buttons while they are down, since when, and whether that
    /// was long enough.
    toggle: Option<(u32, u64, bool)>,
}

fn bits(mask: u32) -> impl Iterator<Item = u32> {
    (0..BUTTONS as u32).map(|i| 1 << i).filter(move |b| mask & b != 0)
}

impl Pad {
    const NEW: Pad = Pad {
        was: 0,
        last: 0,
        old: 0,
        old_stick: false,
        at: [0; BUTTONS],
        waiting: 0,
        tap: [0; BUTTONS],
        fresh: 0,
        held: Held::NONE,
        turned: 0.0,
        ramp: 0.0,
        toggle: None,
    };

    /// The pad changes hands.
    fn turn_over(&mut self, buttons: u32) {
        *self = Pad { was: self.was, last: self.last, old: buttons, old_stick: true, toggle: self.toggle, ..Pad::NEW };
    }

    /// What of `pad` reaches the game; what the screen is to do goes to `acts`.
    fn step(&mut self, b: &Bindings, pad: &mut PadState, now: Now, time: u64, hold: u64, acts: &mut Vec<Act>) {
        let down = pad.buttons;
        let new = down & !std::mem::replace(&mut self.was, down);
        let dt = time.saturating_sub(std::mem::replace(&mut self.last, time)).min(50_000) as f32 / 1e6;
        self.old &= down;
        self.old_stick &= pad.right_x.hypot(pad.right_y) > REST;
        for bit in bits(new) {
            self.at[bit.trailing_zeros() as usize] = time;
        }
        let shared = b.shared();
        let toggles = b.on(Action::Toggle).pads.iter().copied().find(|&m| {
            let together = || bits(m).all(|b| time.saturating_sub(self.at[b.trailing_zeros() as usize]) < TOGETHER);
            down & m == m && new & m != 0 && self.old & m == 0 && (now.used || together())
        });
        if let Some((mask, since, done)) = self.toggle {
            if down & mask != mask {
                self.toggle = None;
                if !done && (now.used || now.can || now.hold) {
                    acts.push(Act::Toggle);
                    if now.used || now.can {
                        self.turn_over(down);
                    }
                }
            } else if !done && now.hold && time.saturating_sub(since) >= hold {
                self.toggle = Some((mask, since, true));
                acts.push(Act::Power);
            }
        }
        if let Some(mask) = toggles.filter(|_| now.used || now.can || now.hold) {
            self.toggle = Some((mask, time, false));
            // Neither side's until let go; the rest goes on as it was.
            self.old |= mask;
            self.waiting &= !mask;
            self.fresh &= !mask;
        }
        if acts.contains(&Act::Toggle) {
            // (Whose the pad is from here on is known at the next poll.)
        } else if now.used && new & MENU != 0 && b.button(MENU, now.several).is_none() {
            acts.push(Act::End("the menu button"));
            self.turn_over(down & !MENU);
        } else if now.used {
            self.screen(b, pad, down & !self.old, new, shared, now, time, dt, acts);
            pad.buttons &= if b.button(LEFT_STICK, now.several).is_none() { LEFT_STICK } else { 0 };
            (pad.right_x, pad.right_y) = (0.0, 0.0);
            return;
        } else {
            if toggles.is_some() && now.listed && !(now.can || now.hold) {
                acts.push(Act::Why);
            }
            self.hold_back(pad, new & !self.old, if now.can || now.hold { shared } else { 0 }, time);
        }
        pad.buttons &= !self.old;
        if self.old_stick {
            (pad.right_x, pad.right_y) = (0.0, 0.0);
        }
    }

    fn hold_back(&mut self, pad: &mut PadState, new: u32, shared: u32, time: u64) {
        let down = pad.buttons;
        self.waiting = (self.waiting | new) & shared;
        for bit in bits(self.waiting) {
            let i = bit.trailing_zeros() as usize;
            if down & bit == 0 {
                self.tap[i] = time + TAP;
            } else if time.saturating_sub(self.at[i]) < TOGETHER {
                pad.buttons &= !bit;
                continue;
            }
            self.waiting &= !bit;
        }
        for (i, until) in self.tap.iter().enumerate() {
            if time < *until {
                pad.buttons |= 1 << i;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn screen(&mut self, b: &Bindings, pad: &PadState, down: u32, new: u32, shared: u32, now: Now, time: u64, dt: f32, acts: &mut Vec<Act>) {
        let cursor = now.cursor;
        let let_go = self.fresh & !down;
        self.fresh = (self.fresh | new & shared) & down;
        for bit in bits(new & !shared | let_go) {
            if let Some(action) = b.button(bit, now.several) {
                self.held.down(action, bit, cursor, time, acts);
            }
        }
        self.held.go_on(|by| down & by != 0, time, acts);
        let long = pad.right_x.hypot(pad.right_y);
        let over = if self.old_stick { 0.0 } else { ((long - REST) / (1.0 - REST)).clamp(0.0, 1.0) };
        if over == 0.0 {
            (self.ramp, self.turned) = (0.0, 0.0);
        } else if cursor {
            self.ramp = (self.ramp + dt / 0.6).min(1.0);
            let by = over * over * (0.35 + 0.65 * self.ramp) * SPEED * dt / long;
            acts.push(Act::Move(pad.right_x * by, -pad.right_y * by));
        } else {
            self.turned += pad.right_y / long * over * NOTCHES * dt;
            let whole = self.turned.trunc();
            if whole != 0.0 {
                self.turned -= whole;
                acts.push(Act::Wheel(whole as i32));
            }
        }
    }
}

/// The keyboard: which keys are down, by virtual key.
struct Keyboard {
    was: [bool; 256],
    /// Down since before it changed hands.
    old: [bool; 256],
    held: Held,
}

impl Keyboard {
    const NEW: Keyboard = Keyboard { was: [false; 256], old: [false; 256], held: Held::NONE };

    fn step(&mut self, b: &Bindings, keys: &mut Vec<KeyState>, now: Now, changed: bool, time: u64, acts: &mut Vec<Act>) {
        let mut down = [false; 256];
        keys.iter().for_each(|k| down[usize::from(k.virtual_key)] = true);
        let typing = now.used && now.typing;
        for i in 0..256 {
            self.old[i] = down[i] && (self.old[i] || typing || changed && b.key(i as u8, now.several).is_some());
        }
        if changed {
            self.held = Held::NONE;
        }
        if typing {
            self.held.again = None;
            self.held.go_on(|by| down[by as usize], time, acts);
        } else if now.used {
            for vk in keys.iter().map(|k| k.virtual_key) {
                let i = usize::from(vk);
                if let Some(action) = b.key(vk, now.several).filter(|_| !self.was[i] && !self.old[i]) {
                    self.held.down(action, vk.into(), now.cursor, time, acts);
                }
            }
            self.held.go_on(|by| down[by as usize], time, acts);
        }
        self.was = down;
        keys.retain(|k| !self.old[usize::from(k.virtual_key)] && !(now.used && b.key(k.virtual_key, now.several).is_some()));
    }
}

pub(super) struct Hands {
    pads: [Pad; PADS],
    keyboard: Keyboard,
    /// The pad that took the screen; none if the keyboard did.
    slot: Option<usize>,
    /// Whether the screen was in use, as far as is known here.
    used: bool,
}

impl Hands {
    const fn new() -> Self {
        Self { pads: [Pad::NEW; PADS], keyboard: Keyboard::NEW, slot: None, used: false }
    }

    fn poll(
        &mut self,
        b: &Bindings,
        pads: &mut [Option<PadState>; PADS],
        keys: &mut Vec<KeyState>,
        now: Now,
        playing: bool,
        time: u64,
    ) -> Vec<(Device, Act)> {
        let mut acts = Vec::new();
        if !playing || (now.used && self.slot.is_some_and(|s| pads[s].is_none())) {
            if now.used {
                acts.push((Device::Pad, Act::End("a menu, or the controller is gone")));
            }
            for (state, pad) in self.pads.iter_mut().zip(pads.iter()) {
                state.was = pad.as_ref().map_or(0, |p| p.buttons);
                state.turn_over(0);
                state.toggle = None;
            }
            self.keyboard = Keyboard::NEW;
            keys.iter().for_each(|k| self.keyboard.was[usize::from(k.virtual_key)] = true);
            (self.slot, self.used) = (None, false);
            return acts;
        }
        let changed = std::mem::replace(&mut self.used, now.used) != now.used;
        if changed {
            // Not by a pad (the key, the engine, the car).
            for (i, pad) in pads.iter().enumerate() {
                if let Some(pad) = pad.as_ref().filter(|_| self.slot.is_none_or(|s| s == i)) {
                    self.pads[i].turn_over(pad.buttons);
                }
            }
        }
        if !now.used {
            self.slot = None;
        }
        for (i, pad) in pads.iter_mut().enumerate() {
            let Some(pad) = pad else {
                self.pads[i] = Pad::NEW;
                continue;
            };
            let others = now.used && self.slot.is_some_and(|s| s != i);
            let mut own = Vec::new();
            self.pads[i].step(b, pad, if others { Now::default() } else { now }, time, crate::carscreen::hold().as_micros() as u64, &mut own);
            // (With the screen off it changes nothing but the tip.)
            let toggled = own.contains(&Act::Toggle) && (now.used || now.can);
            if toggled {
                self.slot = (!now.used).then_some(i);
            }
            if toggled || own.iter().any(|a| matches!(a, Act::End(_))) {
                self.used = !now.used;
            }
            acts.extend(own.into_iter().map(|a| (Device::Pad, a)));
            if toggled {
                // One hand a poll.
                break;
            }
        }
        // (From here on as it is after a pad's toggle: its keys change hands now.)
        let after = Now { used: self.used, ..now };
        let mut own = Vec::new();
        self.keyboard.step(b, keys, after, changed || self.used != now.used, time, &mut own);
        acts.extend(own.into_iter().map(|a| (Device::Keys, a)));
        acts
    }
}

static HANDS: std::sync::Mutex<Hands> = std::sync::Mutex::new(Hands::new());

/// Takes from `pads` and `keys` what is for the car's screen, and has it done.
pub(super) fn poll(pads: &mut [Option<PadState>; PADS], keys: &mut Vec<KeyState>, playing: impl FnOnce() -> bool) {
    if !crate::carscreen::in_use_here() {
        return;
    }
    let now = crate::carscreen::now();
    let mut state = HANDS.lock().unwrap_or_else(|e| e.into_inner());
    // (Asked only where it matters: elsewhere all is the game's.)
    let playing = !(now.listed || now.used) || playing();
    for (device, act) in state.poll(bindings(), pads, keys, now, playing, super::now()) {
        crate::carscreen::act(device, act);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAN: Now = Now { can: true, listed: true, used: false, cursor: false, typing: false, hold: true, several: false };
    const USED: Now = Now { used: true, ..CAN };
    const CURSOR: Now = Now { cursor: true, ..USED };
    const LB: u32 = LEFT_SHOULDER;
    const RB: u32 = RIGHT_SHOULDER;

    fn usual() -> Bindings {
        Bindings::from(|_| None)
    }

    struct Player {
        hands: Hands,
        bindings: Bindings,
        time: u64,
    }

    impl Player {
        fn new() -> Self {
            Self { hands: Hands::new(), bindings: usual(), time: 1_000_000 }
        }

        /// 8 ms with this pad and these keys: what the game gets, and what is done.
        fn all(&mut self, pad: PadState, keys: &[u8], now: Now) -> (PadState, Vec<u8>, Vec<Act>) {
            self.time += 8_000;
            let mut pads = [Some(pad), None, None, None];
            let mut keys = keys.iter().map(|&virtual_key| KeyState { virtual_key, ..Default::default() }).collect();
            let acts = self.hands.poll(&self.bindings, &mut pads, &mut keys, now, true, self.time);
            (pads[0].unwrap(), keys.iter().map(|k| k.virtual_key).collect(), acts.into_iter().map(|a| a.1).collect())
        }

        fn with(&mut self, pad: PadState, now: Now) -> (PadState, Vec<Act>) {
            let (pad, _, acts) = self.all(pad, &[], now);
            (pad, acts)
        }

        fn buttons(&mut self, buttons: u32, now: Now) -> (u32, Vec<Act>) {
            let (pad, acts) = self.with(PadState { buttons, ..Default::default() }, now);
            (pad.buttons, acts)
        }

        fn keys(&mut self, keys: &[u8], now: Now) -> (Vec<u8>, Vec<Act>) {
            let (_, keys, acts) = self.all(PadState::default(), keys, now);
            (keys, acts)
        }
    }

    #[test]
    fn the_toggle_takes_and_gives_back_and_neither_button_reaches_the_game() {
        for first in [LB, RB] {
            let mut p = Player::new();
            assert_eq!(p.buttons(first, CAN), (0, vec![]));
            assert_eq!(p.buttons(LB | RB, CAN), (0, vec![]));
            assert_eq!(p.buttons(LB | RB, CAN), (0, vec![]));
            assert_eq!(p.buttons(RB, CAN), (0, vec![Act::Toggle]), "let go");
            for held in [RB, 0, 0] {
                assert_eq!(p.buttons(held, USED), (0, vec![]), "{held:#x}");
            }
            // Any time apart, on the screen.
            for _ in 0..50 {
                assert_eq!(p.buttons(first, USED), (0, vec![]));
            }
            assert_eq!(p.buttons(LB | RB, USED), (0, vec![]));
            assert_eq!(p.buttons(RB, USED), (0, vec![Act::Toggle]));
            for held in [RB, 0] {
                assert_eq!(p.buttons(held, CAN), (0, vec![]));
            }
            assert_eq!(p.buttons(UP | A, CAN), (UP | A, vec![]));
        }
    }

    #[test]
    fn held_it_is_the_power_once_and_its_release_nothing() {
        const OFF: Now = Now { can: false, ..CAN };
        for now in [CAN, USED, OFF] {
            let mut p = Player::new();
            p.buttons(0, now);
            p.buttons(LB, now);
            let after = if now.can { OFF } else { CAN };
            let mut acts = Vec::new();
            for i in 0..200 {
                let (got, done) = p.buttons(LB | RB, if acts.is_empty() { now } else { after });
                assert_eq!(got, 0);
                if !done.is_empty() {
                    assert!((86..=90).contains(&i), "{i}");
                }
                acts.extend(done);
            }
            assert_eq!(acts, [Act::Power]);
            assert_eq!(p.buttons(LB, after), (0, vec![]));
            assert_eq!(p.buttons(0, after), (0, vec![]));
        }
        // Pressed while it is off: only the tip, and what else is held goes on.
        let mut p = Player::new();
        p.buttons(X | LB, OFF);
        assert_eq!(p.buttons(X | LB | RB, OFF), (X, vec![]));
        assert_eq!(p.buttons(X | LB, OFF), (X, vec![Act::Toggle]));
        assert_eq!(p.buttons(X, OFF), (X, vec![]));
    }

    #[test]
    fn each_alone_reaches_the_game_late_as_a_tap_or_at_once_elsewhere() {
        for one in [LB, RB] {
            let mut p = Player::new();
            let got: Vec<u32> = (0..30).map(|_| p.buttons(one, CAN).0).collect();
            let late = got.iter().position(|&b| b != 0).unwrap();
            assert!((18..=20).contains(&late) && got[late..].iter().all(|&b| b == one), "{late}");
            // The handbrake held, then the other: the game's, both.
            let got: Vec<_> = (0..30).map(|_| p.buttons(LB | RB, CAN)).collect();
            assert!(got.iter().all(|g| g.1.is_empty() && g.0 & one != 0) && got[29].0 == LB | RB);
            assert_eq!(p.buttons(0, CAN).0, 0);
            p.buttons(one, CAN);
            p.buttons(one, CAN);
            let after = (0..20).map(|_| p.buttons(0, CAN).0).filter(|&b| b == one).count();
            assert!((7..=8).contains(&after), "{after}");
            // No screen here: untouched.
            assert_eq!(p.buttons(one, Now::default()), (one, vec![]));
            assert_eq!(p.buttons(LB | RB, Now::default()), (LB | RB, vec![]));
            // Its engine off: the game's, and why is said.
            let off = Now { can: false, hold: false, ..CAN };
            p.buttons(0, off);
            assert_eq!(p.buttons(one, off), (one, vec![]));
            assert_eq!(p.buttons(LB | RB, off), (LB | RB, vec![Act::Why]));
        }
    }

    #[test]
    fn ended_by_the_key_or_the_car_nothing_held_reaches_the_game() {
        let mut p = Player::new();
        p.buttons(0, USED);
        p.buttons(B, USED);
        assert_eq!(p.buttons(B, CAN), (0, vec![]));
        assert_eq!(p.buttons(0, CAN), (0, vec![]));
        assert_eq!(p.buttons(B, CAN), (B, vec![]));
        assert_eq!(p.buttons(B, USED), (0, vec![]), "nor the screen");
        p.keys(&[], USED);
        p.keys(&[0x0d], USED);
        assert_eq!(p.keys(&[0x0d, 0x57], CAN), (vec![0x57], vec![]));
        assert_eq!(p.keys(&[], CAN), (vec![], vec![]));
        assert_eq!(p.keys(&[0x0d], CAN), (vec![0x0d], vec![]));
        assert_eq!(p.keys(&[0x0d], USED), (vec![], vec![]));
    }

    #[test]
    fn driving_stays_the_games_and_the_rest_is_the_screens() {
        let mut p = Player::new();
        p.buttons(0, USED);
        let pad = PadState { buttons: A | B | X | Y | VIEW | LEFT_STICK, left_x: 0.5, left_y: -0.25, right_trigger: 1.0, left_trigger: 0.5, right_x: 0.1, right_y: 0.1 };
        let (got, mut acts) = p.with(pad, USED);
        assert_eq!(got, PadState { buttons: LEFT_STICK, right_x: 0.0, right_y: 0.0, ..pad });
        let select = acts.iter().position(|a| *a == Act::Select(true)).unwrap();
        acts.remove(select);
        let name = |a: &Act| if let Act::Key(k) = a { *k } else { panic!("{a:?}") };
        acts.sort_by_key(name);
        assert_eq!(acts, ["back", "menu", "play", "switch"].map(Act::Key));
        assert!(p.with(pad, USED).1.is_empty(), "each once");
        assert_eq!(p.buttons(0, USED).1, [Act::Select(false)]);
        for (button, key) in [(LB, "previous"), (RB, "next")] {
            assert_eq!(p.buttons(button, USED), (0, vec![]));
            assert_eq!(p.buttons(0, USED), (0, vec![Act::Key(key)]));
        }
    }

    #[test]
    fn the_keyboard_works_beside_the_pad_and_still_drives() {
        const W: u8 = 0x57;
        let mut p = Player::new();
        p.keys(&[W], USED);
        assert_eq!(p.keys(&[W, 0x26], USED), (vec![W], vec![Act::Key("up")]));
        assert_eq!(p.keys(&[W], USED), (vec![W], vec![]));
        assert_eq!(p.keys(&[W, 0x0d], USED), (vec![W], vec![Act::Select(true)]));
        // A pad's button meanwhile.
        let (_, keys, acts) = p.all(PadState { buttons: DOWN, ..Default::default() }, &[W, 0x0d], USED);
        assert_eq!((keys, acts), (vec![W], vec![Act::Key("down")]));
        // At the pointer: a press as long as the key is down.
        assert_eq!(p.keys(&[], CURSOR).1, [Act::Select(false)]);
        assert_eq!(p.keys(&[0x0d], CURSOR).1, [Act::Press(true)]);
        assert_eq!(p.keys(&[0x0d], CURSOR).1, []);
        assert_eq!(p.keys(&[], CURSOR).1, [Act::Press(false)]);
        // Off the screen it is all the game's.
        p.keys(&[], CAN);
        assert_eq!(p.keys(&[W, 0x26, 0x0d], CAN), (vec![W, 0x26, 0x0d], vec![]));
    }

    #[test]
    fn typing_keeps_every_key_and_what_is_held_after_it() {
        const TYPES: Now = Now { typing: true, ..USED };
        const P: u8 = 0x50;
        let mut p = Player::new();
        p.keys(&[0x57], USED);
        assert_eq!(p.keys(&[0x57, 0x0d], USED).1, [Act::Select(true)]);
        // Select brought the text field: its release still counts.
        assert_eq!(p.keys(&[0x57], TYPES), (vec![], vec![Act::Select(false)]));
        assert_eq!(p.keys(&[P, 0x26, 0x0d, 0x1b], TYPES), (vec![], vec![]));
        // Still down when the field is left: neither's until let go.
        for now in [USED, CAN] {
            assert_eq!(p.keys(&[P, 0x1b], now), (vec![], vec![]));
        }
        assert_eq!(p.keys(&[], USED), (vec![], vec![]));
        assert_eq!(p.keys(&[P, 0x57], USED), (vec![0x57], vec![Act::Key("play")]));
        // The pad goes on meanwhile.
        assert_eq!(p.buttons(DOWN, TYPES).1, [Act::Key("down")]);
    }

    #[test]
    fn a_held_direction_repeats() {
        let mut p = Player::new();
        p.buttons(0, USED);
        // In a second: at once, at 0.4 s, and each 0.11 s from there.
        let pad = (0..125).filter(|_| p.buttons(DOWN, USED).1 == [Act::Key("down")]).count();
        p.buttons(0, USED);
        let keys = (0..125).filter(|_| p.keys(&[0x28], USED).1 == [Act::Key("down")]).count();
        assert!((6..=7).contains(&pad) && pad == keys, "{pad} {keys}");
    }

    #[test]
    fn the_right_stick_scrolls_or_moves_the_pointer() {
        let mut p = Player::new();
        p.buttons(0, USED);
        let stick = |x, y| PadState { right_x: x, right_y: y, ..Default::default() };
        let mut notches = 0;
        for _ in 0..125 {
            let (got, acts) = p.with(stick(0.0, 1.0), USED);
            assert_eq!(got, PadState::default());
            notches += acts.iter().map(|a| if let Act::Wheel(n) = a { *n } else { panic!("{a:?}") }).sum::<i32>();
        }
        assert!((13..=14).contains(&notches), "{notches}");
        assert_eq!(p.buttons(RIGHT_STICK, USED).1, [Act::Cursor]);
        p.buttons(0, CURSOR);
        let mut at = [0f32; 2];
        for _ in 0..125 {
            for a in p.with(stick(1.0, 0.0), CURSOR).1 {
                let Act::Move(x, y) = a else { panic!("{a:?}") };
                at = [at[0] + x, at[1] + y];
            }
        }
        assert!((0.7..1.1).contains(&at[0]) && at[1] == 0.0, "{at:?}");
        // Gentle: a light touch is slow; up is up.
        let light = p.with(stick(0.0, 0.4), CURSOR).1;
        assert!(matches!(light[..], [Act::Move(x, y)] if x == 0.0 && y < 0.0 && y > -0.0006), "{light:?}");
    }

    #[test]
    fn a_presses_at_the_pointer_until_it_is_let_go() {
        let mut p = Player::new();
        assert_eq!(p.buttons(0, CURSOR).1, []);
        assert_eq!(p.buttons(A, CURSOR).1, [Act::Press(true)]);
        assert_eq!(p.buttons(A, CURSOR).1, []);
        assert_eq!(p.buttons(0, CURSOR).1, [Act::Press(false)]);
    }

    #[test]
    fn the_menu_button_ends_it_and_reaches_the_game() {
        let mut p = Player::new();
        p.buttons(A, USED);
        assert_eq!(p.buttons(A | MENU, USED), (MENU, vec![Act::End("the menu button")]));
        assert_eq!(p.buttons(A | MENU, CAN).0, MENU, "A is still held from before");
    }

    #[test]
    fn another_pad_drives_on_and_a_lost_one_ends_it() {
        let mut hands = Hands::new();
        let b = usual();
        let mut poll = |pads: &mut [Option<PadState>; PADS], now, playing, time| {
            hands.poll(&b, pads, &mut Vec::new(), now, playing, time).into_iter().map(|a| a.1).collect::<Vec<_>>()
        };
        let pad = |buttons| Some(PadState { buttons, right_x: 0.5, ..Default::default() });
        poll(&mut [pad(RB), pad(B), None, None], CAN, true, 1);
        assert_eq!(poll(&mut [pad(RB | LB), pad(B), None, None], CAN, true, 2), []);
        assert_eq!(poll(&mut [pad(RB), pad(B), None, None], CAN, true, 2), [Act::Toggle]);
        let mut both = [pad(0), pad(B), None, None];
        assert!(poll(&mut both, USED, true, 3).is_empty());
        assert_eq!(both[1], pad(B));
        assert!(matches!(poll(&mut [None, pad(B), None, None], USED, true, 4)[..], [Act::End(_)]));
        assert!(matches!(poll(&mut [pad(0), None, None, None], USED, false, 5)[..], [Act::End(_)]), "a menu");
    }

    #[test]
    fn every_action_can_be_put_elsewhere() {
        let set = |name: &str| match name {
            "TOGGLE" => Some("F3, pad_view".to_owned()),
            "BACK" => Some(" pad_lb , Z".to_owned()),
            "PLAY" => Some("none".to_owned()),
            "MENU" => Some("no such key".to_owned()),
            _ => None,
        };
        let mut p = Player { bindings: Bindings::from(set), ..Player::new() };
        assert!(p.bindings.toggles(0x72) && !p.bindings.toggles(0x71));
        // One button: no wait for a second, and LB acts at once.
        assert_eq!(p.buttons(RB, CAN), (RB, vec![]));
        assert_eq!(p.buttons(VIEW, CAN), (0, vec![]));
        assert_eq!(p.buttons(0, CAN), (0, vec![Act::Toggle]));
        p.buttons(0, USED);
        assert_eq!(p.buttons(LB, USED).1, [Act::Key("back")]);
        assert_eq!(p.buttons(X, USED).1, []);
        assert_eq!(p.buttons(Y, USED).1, [Act::Key("menu")], "not understood: as usual");
        assert_eq!(p.keys(&[0x5a, 0x50], USED), (vec![0x50], vec![Act::Key("back")]));
        let name = |a, d| p.bindings.name(a, d).to_owned();
        assert_eq!((name(Action::Back, Device::Pad), name(Action::Back, Device::Keys)), ("LB".into(), "Z".into()));
        assert_eq!((name(Action::Select, Device::Keys), name(Action::Play, Device::Pad)), ("Enter".into(), String::new()));
        // The key's setting from before.
        let old = Bindings::from(|n| (n == "KEY").then(|| "F4".to_owned()));
        assert!(old.toggles(0x73) && !old.toggles(0x71) && old.shared() == LB | RB);
        assert!(ACTIONS.iter().enumerate().all(|(i, a)| a.0 as usize == i && parse(a.2).is_some()));
    }
}
