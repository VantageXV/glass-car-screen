//! The mouse, the keyboard's messages and the pause state for the car's
//! screen: what LarpMoreBetter's `gameinput::mouse` and `mousehook` do for the
//! built-in one, for the add-on to call before LarpMoreBetter sees them.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::WindowsAndMessaging as wm;

use crate::car::{pointer, read, read_into, read_u32};
use crate::carscreen;

/// Whether `there`, found at `at`, is the known `code`, or was until a jump was
/// put at its start: LarpMoreBetter does that to the game's locks before it
/// loads add-ons, and others may to more. What it goes to does the same for a
/// caller.
pub(crate) fn same(at: usize, there: &[u8], code: &[u8]) -> bool {
    if there == code {
        return true;
    }
    let mut now = [0u8; 16];
    if !read_into(at, &mut now) || !led_away(at, &now, code, |to| read_into(to, &mut [0u8; 2])) {
        tracing::warn!("at {at:#x} is {there:02x?}, not {code:02x?}");
        return false;
    }
    tracing::info!("at {at:#x} another routine is in the game's place, which is used too");
    true
}

/// `now`, at `at`, is a jump to a place that is `there`, and past it still
/// `code`, or filled up.
fn led_away(at: usize, now: &[u8; 16], code: &[u8], there: impl Fn(usize) -> bool) -> bool {
    let word = |i: usize| usize::from_le_bytes(now[i..i + 8].try_into().expect("8 bytes"));
    let (long, to) = match now {
        [0xe9, a, b, c, d, ..] => (5, (at + 5).wrapping_add_signed(i32::from_le_bytes([*a, *b, *c, *d]) as isize)),
        // jmp [rip+0], the address; mov rax, the address, jmp rax
        [0xff, 0x25, 0, 0, 0, 0, ..] => (14, word(6)),
        [0x48, 0xb8, .., 0xff, 0xe0, _, _, _, _] => (12, word(2)),
        _ => return false,
    };
    let whole = now.iter().zip(code).skip(long).all(|(n, c)| n == c || matches!(n, 0x90 | 0xcc));
    whole && there(to)
}

/// Whether the car the player is in has a screen, and whether it is used.
pub fn state() -> (bool, bool) {
    let now = carscreen::now();
    (now.listed, now.used)
}

/// The mouse moved this far: whether the screen took it.
pub fn motion(dx: i32, dy: i32) -> bool {
    carscreen::motion(dx, dy)
}

/// The mouse's buttons that went down for the game: their release is its too.
static GAMES: AtomicU8 = AtomicU8::new(0);

/// A button's message: its bit, and whether it goes down.
fn button(message: u32, wparam: usize) -> Option<(u8, bool)> {
    Some(match message {
        wm::WM_LBUTTONDOWN | wm::WM_LBUTTONDBLCLK => (1, true),
        wm::WM_LBUTTONUP => (1, false),
        wm::WM_RBUTTONDOWN | wm::WM_RBUTTONDBLCLK => (2, true),
        wm::WM_RBUTTONUP => (2, false),
        wm::WM_MBUTTONDOWN | wm::WM_MBUTTONDBLCLK => (4, true),
        wm::WM_MBUTTONUP => (4, false),
        wm::WM_XBUTTONDOWN | wm::WM_XBUTTONDBLCLK => (8 << ((wparam >> 16) & 1), true),
        wm::WM_XBUTTONUP => (8 << ((wparam >> 16) & 1), false),
        _ => return None,
    })
}

/// A message to the game's window: whether it is the screen's.
pub fn message(message: u32, wparam: usize, lparam: isize) -> bool {
    /// They open LarpMoreBetter's settings and Menyoo's menu.
    const MENUS: [usize; 2] = [0x79, 0x76];
    let key = matches!(message, wm::WM_KEYDOWN | wm::WM_SYSKEYDOWN);
    if carscreen::on()
        && (matches!(message, wm::WM_KILLFOCUS | wm::WM_NCDESTROY)
            || message == wm::WM_ACTIVATE && wparam & 0xffff == 0
            || key && MENUS.contains(&wparam) && !carscreen::key(wparam))
    {
        carscreen::end("a menu or another window");
    }
    if carscreen::typed(message, wparam) {
        return true;
    }
    let button = button(message, wparam);
    if let Some((bit, false)) = button
        && GAMES.fetch_and(!bit, Ordering::Relaxed) & bit != 0
    {
        return false;
    }
    if carscreen::message(message, wparam) {
        return true;
    }
    if let Some((bit, true)) = button {
        GAMES.fetch_or(bit, Ordering::Relaxed);
    }
    match message {
        wm::WM_KEYUP => {
            TOGGLE.lock().unwrap_or_else(|e| e.into_inner()).message(wparam, false);
        }
        wm::WM_KEYDOWN if carscreen::key(wparam) => {
            // (Held down it is the screen's still.)
            if lparam & (1 << 30) == 0 {
                TOGGLE.lock().unwrap_or_else(|e| e.into_inner()).message(wparam, true);
            }
            return true;
        }
        wm::WM_KEYDOWN if lparam & (1 << 30) == 0 => {
            // LarpMoreBetter's key that lets go of the mouse: the screen has
            // no use for it either then.
            if wparam == 0x75 && carscreen::on() {
                carscreen::end("the cursor was let go");
                return true;
            }
        }
        _ => {}
    }
    false
}

/// The toggle's key, which comes by the window's messages and by looking at
/// the keyboard: whichever is first counts, so it works without the other.
struct Toggle {
    down: Option<usize>,
    /// The last one seen to go up by looking, and when.
    seen: Option<(usize, Instant)>,
}

static TOGGLE: Mutex<Toggle> = Mutex::new(Toggle { down: None, seen: None });
/// So long a message can come after its key was seen.
const LATE: Duration = Duration::from_millis(1500);

impl Toggle {
    /// Whether that is new.
    fn is(&mut self, key: usize, down: bool) -> bool {
        let new = (self.down == Some(key)) != down;
        if new {
            self.down = down.then_some(key);
        }
        new
    }

    fn act(&mut self, key: usize, down: bool) -> bool {
        let new = self.is(key, down);
        if new && down {
            carscreen::key_down(key);
        } else if new {
            carscreen::key_up(key);
        }
        new
    }

    fn message(&mut self, key: usize, down: bool) {
        if !(down && self.late(key, Instant::now())) {
            self.act(key, down);
        }
    }

    /// Whether a message that it went down is of a press already seen to end.
    fn late(&mut self, key: usize, now: Instant) -> bool {
        self.seen.take_if(|s| s.0 == key && now.saturating_duration_since(s.1) < LATE).is_some()
    }
}

/// The keyboard was looked at while the game is played: whether each key of
/// the toggle's is down.
pub fn looked(down: impl Fn(usize) -> bool) {
    let mut toggle = TOGGLE.lock().unwrap_or_else(|e| e.into_inner());
    for key in (0x08..=0xfe).filter(|&k| carscreen::key(k)) {
        let is = down(key);
        if toggle.act(key, is) && !is {
            toggle.seen = Some((key, Instant::now()));
        }
    }
}

static BASE: AtomicUsize = AtomicUsize::new(0);

/// Where build 1.0.2.1's image is.
pub fn title(base: usize) {
    BASE.store(base, Ordering::Release);
}

/// Whether the game is played: not paused, loading or in its menus
/// (`mousehook::pause_state`).
pub fn playing() -> bool {
    const UI_FRONTEND_ACTIVE: usize = 0x0984_8c01;
    const USER_PAUSE: usize = 0x0abb_e2e0;
    const MENU_PAUSE: usize = 0x0abb_e2e1;
    const SYS_PAUSE: usize = 0x0744_6278;
    const LOCAL_PLAYER: usize = 0x0ab5_6e38;
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return false;
    }
    let set = |rva: usize| read::<1>(base + rva).is_none_or(|b| b[0] != 0);
    ![UI_FRONTEND_ACTIVE, USER_PAUSE, MENU_PAUSE, SYS_PAUSE].into_iter().any(set)
        && pointer(base + LOCAL_PLAYER).is_some()
        && !pause_menu(base).unwrap_or(false)
}

/// Whether the game's HUD shows its pause menu; none if that is not known.
fn pause_menu(base: usize) -> Option<bool> {
    const UI_HUD_MGR: usize = 0x0999_abd8;
    const HUD_STD_STATE_VFN: usize = 0x04df_8430;
    /// joaat("pause_menu")
    const HUD_PAUSE_MENU: u32 = 0x01c4_6ad2;
    let manager = pointer(base + UI_HUD_MGR)?;
    let entries = pointer(manager + 0x20)?;
    let count = usize::from(u16::from_le_bytes(read(manager + 0x28)?));
    if !(1..=4096).contains(&count) {
        return None;
    }
    // Sorted by hash, 16 bytes each.
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        let at = entries + middle * 16;
        match read_u32(at)?.cmp(&HUD_PAUSE_MENU) {
            std::cmp::Ordering::Less => low = middle + 1,
            std::cmp::Ordering::Greater => high = middle,
            std::cmp::Ordering::Equal => {
                let menu = pointer(at + 8)?;
                if pointer(pointer(menu)? + 0x28)? != base + HUD_STD_STATE_VFN {
                    return None;
                }
                let mut state = [0u8; 7];
                if !read_into(menu + 0x34, &mut state) {
                    return None;
                }
                return Some(state[6] == 2 && state[4..6] == [0, 0] && (state[0] & 2 != 0 || state[0] & 1 == 0));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{LATE, Toggle, led_away};
    use std::time::Instant;

    #[test]
    fn a_press_of_the_toggle_counts_once() {
        let (mut t, now) = (Toggle { down: None, seen: None }, Instant::now());
        // Seen by looking, then its messages; and the other way round.
        assert!(t.is(0x71, true) && !t.is(0x71, true) && t.is(0x71, false) && !t.is(0x71, false));
        // Messages that come once all is over: not another press.
        t.seen = Some((0x71, now));
        assert!(!t.late(0x72, now) && t.late(0x71, now) && !t.late(0x71, now));
        t.seen = Some((0x71, now));
        assert!(!t.late(0x71, now + LATE));
    }

    #[test]
    fn functions_led_away() {
        let code = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53];
        let is = |start: &[u8], code: &[u8], to: usize| {
            let mut now = [0x33; 16];
            now[..code.len()].copy_from_slice(code);
            now[..start.len()].copy_from_slice(start);
            led_away(0x1000, &now, code, |t| t == to)
        };
        // As LarpMoreBetter does it, forward and back, and filled up after it.
        assert!(is(&[0xe9, 0xfb, 0xf, 0, 0], &code, 0x2000));
        assert!(is(&[0xe9, 0xfb, 0xf7, 0xff, 0xff], &code, 0x800));
        assert!(is(&[0xe9, 0xfb, 0xf, 0, 0, 0x90, 0x90, 0xcc], &code, 0x2000));
        assert!(is(&[0xff, 0x25, 0, 0, 0, 0, 0, 0x20, 0, 0, 0, 0, 0, 0], &code, 0x2000));
        assert!(is(&[0x48, 0xb8, 0, 0x20, 0, 0, 0, 0, 0, 0, 0xff, 0xe0], &code, 0x2000));
        // Nowhere, other code after it, and other code.
        assert!(!is(&[0xe9, 0xfb, 0xf, 0, 0], &code, 0x2001));
        assert!(!is(&[0xe9, 0xfb, 0xf, 0, 0, 0x57, 0x55, 0x54], &code, 0x2000));
        assert!(!is(&[0x48, 0x89, 0x5c], &code, 0x2000));
    }
}
