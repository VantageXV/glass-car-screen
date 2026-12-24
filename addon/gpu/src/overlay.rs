//! Messages for the player over the game's picture: a small window of ours
//! that takes no keys, no mouse and no focus, at the top of the game's, there
//! only while there is something to say. The game's own picture is not touched.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

pub enum Band {
    Plain,
}

pub enum Tone {
    Text,
}

pub struct Span {
    pub column: usize,
    pub text: String,
    pub tone: Tone,
}

pub struct Row {
    pub band: Band,
    pub spans: Vec<Span>,
}

pub struct Panel {
    pub columns: usize,
    pub rows: Vec<Row>,
}

impl Panel {
    pub fn fit(self, _: usize) -> Self {
        self
    }
}

static NUMBER: AtomicU64 = AtomicU64::new(0);
/// The game's window.
static GAME: AtomicUsize = AtomicUsize::new(0);

pub fn set_window(window: usize) {
    GAME.store(window, Ordering::Release);
}

enum Asked {
    Show(u64, String),
    Hide(u64),
}

fn ask(what: Asked) {
    static TO: OnceLock<Mutex<Sender<Asked>>> = OnceLock::new();
    let to = TO.get_or_init(|| {
        let (to, from) = channel();
        let _ = std::thread::Builder::new().name("car screen messages".into()).spawn(move || run(from));
        Mutex::new(to)
    });
    let _ = to.lock().unwrap_or_else(|e| e.into_inner()).send(what);
}

/// Shows it until it is hidden or another one comes: its number.
pub fn show_notice(panel: Panel) -> u64 {
    let lines: Vec<String> = panel.rows.iter().map(|r| r.spans.iter().map(|s| s.text.as_str()).collect()).collect();
    let number = NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
    ask(Asked::Show(number, lines.join("\n")));
    number
}

pub fn hide_notice(number: u64) {
    ask(Asked::Hide(number));
}

/// A panel with rounded corners: its width, height and pixels (BGRA, the
/// colours times the cover). `size`: the letters'.
fn draw(text: &str, size: f32) -> Option<(i32, i32, Vec<[u8; 4]>)> {
    const BACK: [f32; 3] = [16.0, 18.0, 24.0];
    const COVER: f32 = 0.88;
    static FONT: OnceLock<Option<fontdue::Font>> = OnceLock::new();
    let font = FONT.get_or_init(|| fontdue::Font::from_bytes(larp_ui::text::INTER_SEMIBOLD, fontdue::FontSettings::default()).ok()).as_ref()?;
    let long = |l: &str| l.chars().map(|c| font.metrics(c, size).advance_width).sum::<f32>();
    let edge = size * 0.8;
    let lines: Vec<&str> = text.lines().collect();
    let wide = (lines.iter().map(|l| long(l)).fold(0.0, f32::max) + 2.0 * edge).ceil() as i32;
    let high = (lines.len() as f32 * size * 1.4 + 1.2 * size).ceil() as i32;
    let round = size * 0.6;
    let mut ink = vec![0f32; (wide * high) as usize];
    for (n, line) in lines.iter().enumerate() {
        let (mut x, base) = (edge, size * (1.65 + 1.4 * n as f32));
        for letter in line.chars() {
            let (m, cover) = font.rasterize(letter, size);
            let (left, top) = ((x + m.xmin as f32).round() as i32, base.round() as i32 - m.ymin - m.height as i32);
            for (i, &v) in cover.iter().enumerate() {
                let (px, py) = (left + (i % m.width) as i32, top + (i / m.width) as i32);
                if (0..wide).contains(&px) && (0..high).contains(&py) {
                    let to = &mut ink[(py * wide + px) as usize];
                    *to = to.max(f32::from(v) / 255.0);
                }
            }
            x += m.advance_width;
        }
    }
    let pixels = ink.iter().enumerate().map(|(i, &ink)| {
        let (x, y) = ((i as i32 % wide) as f32 + 0.5, (i as i32 / wide) as f32 + 0.5);
        let far = |v: f32, whole: i32| (round - v).max(v - (whole as f32 - round)).max(0.0);
        let there = (round - far(x, wide).hypot(far(y, high)) + 0.5).clamp(0.0, 1.0);
        let cover = there * (COVER + (1.0 - COVER) * ink);
        let c = BACK.map(|b| ((b + (240.0 - b) * ink) * cover).round() as u8);
        [c[2], c[1], c[0], (cover * 255.0).round() as u8]
    });
    Some((wide, high, pixels.collect()))
}

/// Puts `text` in the window, at the top of the game's.
unsafe fn show(window: HWND, text: &str) -> windows::core::Result<()> {
    let game = HWND(GAME.load(Ordering::Acquire) as *mut c_void);
    unsafe {
        let (mut inside, mut corner) = (RECT::default(), POINT::default());
        GetClientRect(game, &mut inside)?;
        if IsIconic(game).as_bool() || !ClientToScreen(game, &mut corner).as_bool() {
            return Ok(());
        }
        let Some((wide, high, pixels)) = draw(text, (inside.bottom as f32 / 54.0).clamp(14.0, 48.0)) else { return Ok(()) };
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let about = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -high, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut data = std::ptr::null_mut();
        let made = CreateDIBSection(Some(screen), &about, DIB_RGB_COLORS, &mut data, None, 0).and_then(|bitmap| {
            std::ptr::copy_nonoverlapping(pixels.as_ptr().cast::<u8>(), data.cast(), pixels.len() * 4);
            let before = SelectObject(memory, bitmap.into());
            let at = POINT { x: corner.x + (inside.right - wide) / 2, y: corner.y + inside.bottom / 24 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let shown = UpdateLayeredWindow(
                window, Some(screen), Some(&at), Some(&SIZE { cx: wide, cy: high }), Some(memory), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA,
            );
            SelectObject(memory, before);
            let _ = DeleteObject(bitmap.into());
            shown
        });
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        made?;
        SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW)
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn window() -> windows::core::Result<HWND> {
    // SAFETY: a class and a window of this module's own, on this thread.
    unsafe {
        let module = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: module, lpszClassName: w!("car screen messages"), ..Default::default() };
        RegisterClassW(&class);
        let kind = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        CreateWindowExW(kind, class.lpszClassName, w!("Car screen"), WS_POPUP, 0, 0, 1, 1, None, None, Some(module), None)
    }
}

fn run(from: Receiver<Asked>) {
    let window = window().inspect_err(|e| tracing::warn!("no window for messages: {e}")).ok();
    let mut there = 0;
    loop {
        match from.recv_timeout(Duration::from_millis(if there == 0 { 1000 } else { 100 })) {
            Ok(Asked::Show(number, text)) => {
                tracing::info!("{text}");
                if let Some(window) = window {
                    match unsafe { show(window, &text) } {
                        Ok(()) => there = number,
                        Err(e) => tracing::warn!("the message could not be shown: {e}"),
                    }
                }
            }
            Ok(Asked::Hide(number)) if number == there => there = 0,
            Ok(Asked::Hide(_)) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some(window) = window else { continue };
        // SAFETY: this thread's window and messages.
        unsafe {
            // (Another program is before the game: not over that.)
            if there != 0 && GetForegroundWindow().0 as usize != GAME.load(Ordering::Acquire) {
                there = 0;
            }
            if there == 0 {
                let _ = ShowWindow(window, SW_HIDE);
            }
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }
}
