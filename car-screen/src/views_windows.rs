//! WebView2 for `views`. One thread has all of it, as Windows wants; a thread for each website copies its pictures.

use std::cell::RefCell;
use std::io;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1, IDXGIOutput6};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HRESULT, HSTRING, IUnknown, Interface, PCWSTR, PWSTR, s, w};
use windows_numerics::Vector2;

use super::{Ask, Mouse, Picture, Say, Sound};
use crate::phone::SCREENS;

type Create = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut std::ffi::c_void, *mut std::ffi::c_void) -> HRESULT;
type Version = unsafe extern "system" fn(PCWSTR, *mut PWSTR) -> HRESULT;

pub struct Views {
    pub pictures: [Arc<Picture>; SCREENS],
    to: Sender<(usize, Ask)>,
    thread: u32,
}

impl Views {
    /// Fails when this PC has no WebView2, and then nothing of it was started.
    /// `sound` gets what a website plays: 48 kHz, stereo, 16 bits.
    pub fn start(data: &Path, hook: &str, chip: bool, sound: Sound) -> io::Result<Self> {
        let (to, from) = channel();
        let (ready, is_ready) = channel();
        let pictures: [Arc<Picture>; SCREENS] = Default::default();
        let (p, data, hook) = (pictures.clone(), data.join("webview"), hook.to_owned());
        std::thread::Builder::new().name("websites".into()).spawn(move || {
            // SAFETY: everything of WebView2 stays on this thread.
            if let Err(e) = unsafe { run(&data, hook, chip, sound, p, from, &ready) } {
                let _ = ready.send(Err(e.to_string()));
                println!("websites in WebView2: {e}");
            }
        })?;
        match is_ready.recv_timeout(Duration::from_secs(20)) {
            Ok(Ok((thread, version))) => {
                println!("websites run in WebView2 {version}");
                Ok(Self { pictures, to, thread })
            }
            Ok(Err(e)) => Err(io::Error::other(e)),
            Err(_) => Err(io::Error::other("no answer")),
        }
    }

    pub fn ask(&self, n: usize, what: Ask) {
        if self.to.send((n, what)).is_ok() {
            // SAFETY: it only wakes the thread.
            let _ = unsafe { PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0)) };
        }
    }
}

struct View {
    control: ICoreWebView2CompositionController,
    web: ICoreWebView2,
    visual: ContainerVisual,
    film: Arc<Film>,
    say: Sender<Say>,
}

enum Slot {
    Empty,
    /// What is asked of it before it is there. The number tells it from an older one.
    Coming(u64, Vec<Ask>),
    There(View),
}

struct State {
    environment: ICoreWebView2Environment3,
    compositor: Compositor,
    window: HWND,
    hook: HSTRING,
    sound: Rc<Sound>,
    pictures: [Arc<Picture>; SCREENS],
    slots: [Slot; SCREENS],
    count: u64,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn state<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with(|s| s.borrow_mut().as_mut().map(f))
}

type Ready = Sender<std::result::Result<(u32, String), String>>;

/// The two functions that start WebView2, and its version. Loaded by hand: without them the program still has to run.
unsafe fn loader() -> windows::core::Result<(Create, String)> {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("WebView2Loader.dll"))).unwrap_or_default();
        let dll = LoadLibraryW(&HSTRING::from(beside.as_path()))?;
        let missing = windows::core::Error::from_thread;
        let version: Version = std::mem::transmute(GetProcAddress(dll, s!("GetAvailableCoreWebView2BrowserVersionString")).ok_or_else(missing)?);
        let create: Create = std::mem::transmute(GetProcAddress(dll, s!("CreateCoreWebView2EnvironmentWithOptions")).ok_or_else(missing)?);
        let mut v = PWSTR::null();
        version(PCWSTR::null(), &mut v).ok()?;
        Ok((create, take_pwstr(v)))
    }
}

/// The same for the game and for signing in, as they share one folder.
fn options_for(chip: bool) -> ICoreWebView2EnvironmentOptions {
    let options = CoreWebView2EnvironmentOptions::default();
    let mut args = "--autoplay-policy=no-user-gesture-required --enable-spatial-navigation --auto-accept-this-tab-capture --disable-features=HardwareMediaKeyHandling".to_owned();
    if !chip {
        args.push_str(" --disable-gpu");
    }
    // SAFETY: nothing else has it yet.
    unsafe { options.set_additional_browser_arguments(args) };
    options.into()
}

/// Whether Windows has HDR on for the main screen, where the websites' window belongs. Asked often, so what it takes is kept.
pub fn screen_is_hdr() -> bool {
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut g = LAST.lock().unwrap();
    if let Some((t, on)) = *g
        && t.elapsed() < Duration::from_secs(3)
    {
        return on;
    }
    thread_local! {
        static FACTORY: RefCell<Option<IDXGIFactory1>> = const { RefCell::new(None) };
    }
    // SAFETY: only questions, and what answers them stays on this thread.
    let on = FACTORY.with(|f| unsafe {
        let mut f = f.borrow_mut();
        // It keeps the state of the moment it was made.
        if !f.as_ref().is_some_and(|f| f.IsCurrent().as_bool()) {
            *f = CreateDXGIFactory1().ok();
        }
        let factory = f.as_ref()?;
        let main = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        for a in (0..).map_while(|i| factory.EnumAdapters1(i).ok()) {
            for o in (0..).map_while(|i| a.EnumOutputs(i).ok()) {
                let d = o.cast::<IDXGIOutput6>().ok()?.GetDesc1().ok()?;
                if d.Monitor == main {
                    return Some(d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020);
                }
            }
        }
        None
    }) == Some(true);
    *g = Some((Instant::now(), on));
    on
}

pub fn available() -> bool {
    // SAFETY: it only asks which version is there.
    std::thread::spawn(|| unsafe { loader() }.is_ok()).join().unwrap_or(false)
}

/// How many windows to sign in are open.
static SIGNING: AtomicU32 = AtomicU32::new(0);

pub fn signing_in() -> u32 {
    SIGNING.load(Ordering::Relaxed)
}

/// Closes them as their own button does.
pub fn end_sign_in() {
    let mut last = None;
    // SAFETY: it only asks the windows to close.
    unsafe {
        while let Ok(h) = FindWindowExW(None, last, w!("GlassCarScreenSignIn"), None) {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            last = Some(h);
        }
    }
}

/// A plain window with a website, for signing in with a real keyboard. The game's websites use the same logins.
pub fn sign_in(data: &Path, url: String, chip: bool) {
    thread_local! {
        static CONTROL: RefCell<Option<ICoreWebView2Controller>> = const { RefCell::new(None) };
    }
    unsafe extern "system" fn on(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            match m {
                WM_SIZE => {
                    let mut r = RECT::default();
                    let _ = GetClientRect(h, &mut r);
                    if let Some(c) = CONTROL.with(|c| c.borrow().clone()) {
                        let _ = c.SetBounds(r);
                    }
                }
                WM_DESTROY => {
                    if let Some(c) = CONTROL.with(|c| c.borrow_mut().take()) {
                        let _ = c.Close();
                    }
                    PostQuitMessage(0);
                }
                _ => {}
            }
            DefWindowProcW(h, m, w, l)
        }
    }
    let data = data.join("webview");
    std::thread::spawn(move || {
        let go = || unsafe {
            let (create, _) = loader()?;
            let class = WNDCLASSW { lpfnWndProc: Some(on), lpszClassName: w!("GlassCarScreenSignIn"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            RegisterClassW(&class);
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), class.lpszClassName, w!("Glass car screen: sign in"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, CW_USEDEFAULT, CW_USEDEFAULT, 1100, 800, None, None, None, None)?;
            let options = options_for(chip);
            let made = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |r, e| {
                r?;
                let Some(e) = e else { return Ok(()) };
                e.CreateCoreWebView2Controller(
                    h,
                    &CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, c| {
                        r?;
                        let Some(c) = c else { return Ok(()) };
                        let mut area = RECT::default();
                        GetClientRect(h, &mut area)?;
                        c.SetBounds(area)?;
                        c.CoreWebView2()?.Navigate(&HSTRING::from(url))?;
                        CONTROL.with(|k| *k.borrow_mut() = Some(c));
                        Ok(())
                    })),
                )
            }));
            create(PCWSTR::null(), PCWSTR(HSTRING::from(data.as_path()).as_ptr()), options.as_raw(), made.as_raw()).ok()?;
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            windows::core::Result::Ok(())
        };
        SIGNING.fetch_add(1, Ordering::Relaxed);
        if let Err(e) = go() {
            println!("the window to sign in: {e}");
        }
        // The browser behind it writes the logins down as it ends.
        std::thread::sleep(Duration::from_millis(1500));
        SIGNING.fetch_sub(1, Ordering::Relaxed);
    });
}

unsafe fn run(data: &Path, hook: String, chip: bool, sound: Sound, pictures: [Arc<Picture>; SCREENS], from: Receiver<(usize, Ask)>, ready: &Ready) -> windows::core::Result<()> {
    unsafe {
        let (create, version) = loader()?;
        let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE };
        let _queue = CreateDispatcherQueueController(options)?;
        let options = options_for(chip);
        let window = window()?;
        let compositor = Compositor::new()?;
        let me = GetCurrentThreadId();
        let ready = ready.clone();
        let made = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |r, e| {
            let e = r.and_then(|()| e.ok_or_else(|| windows::core::Error::from_hresult(HRESULT(-1)))?.cast::<ICoreWebView2Environment3>());
            let _ = ready.send(match e {
                Ok(environment) => {
                    STATE.with(|s| *s.borrow_mut() = Some(State { environment, compositor, window, hook: hook.into(), sound: sound.into(), pictures, slots: [const { Slot::Empty }; SCREENS], count: 0 }));
                    Ok((me, version))
                }
                Err(e) => Err(e.to_string()),
            });
            Ok(())
        }));
        create(PCWSTR::null(), PCWSTR(HSTRING::from(data).as_ptr()), options.as_raw(), made.as_raw()).ok()?;

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
            while let Ok((n, what)) = from.try_recv() {
                ask(n, what);
            }
        }
        Ok(())
    }
}

/// Nobody ever sees it, but WebView2 wants one to belong to.
unsafe fn window() -> windows::core::Result<HWND> {
    unsafe extern "system" fn on(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(on), lpszClassName: w!("GlassCarScreenSites"), ..Default::default() };
        RegisterClassW(&class);
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.lpszClassName, w!(""), WS_POPUP, 0, 0, 1280, 720, None, None, None, None)
    }
}

fn ask(n: usize, what: Ask) {
    let what = match what {
        Ask::Open { url, size, say } => {
            close(n);
            if let Err(e) = open(n, url, size, &say) {
                let _ = say.send(Say::Gone(e.to_string()));
            }
            return;
        }
        Ask::Close => return close(n),
        w => w,
    };
    // Taken out, so that what it calls may come back here.
    let Some(slot) = state(|s| std::mem::replace(&mut s.slots[n], Slot::Empty)) else { return };
    let slot = match slot {
        Slot::Empty => return,
        Slot::Coming(id, mut l) => {
            l.push(what);
            Slot::Coming(id, l)
        }
        Slot::There(v) => {
            // SAFETY: on the thread that made it.
            if let Err(e) = unsafe { v.ask(what) } {
                println!("built-in app {n}: {e}");
            }
            Slot::There(v)
        }
    };
    state(|s| s.slots[n] = slot);
}

fn close(n: usize) {
    let old = state(|s| std::mem::replace(&mut s.slots[n], Slot::Empty));
    if let Some(Slot::There(v)) = old {
        v.film.stop.store(true, Ordering::Relaxed);
        v.film.wake();
        // SAFETY: on the thread that made it.
        let _ = unsafe { v.control.cast::<ICoreWebView2Controller>().and_then(|c| c.Close()) };
        state(|s| s.pictures[n].put(None));
    }
}

fn open(n: usize, url: String, size: (u32, u32), say: &Sender<Say>) -> windows::core::Result<()> {
    let Some((environment, window, id)) = state(|s| {
        s.count += 1;
        s.slots[n] = Slot::Coming(s.count, Vec::new());
        (s.environment.clone(), s.window, s.count)
    }) else {
        return Ok(());
    };
    let say = say.clone();
    let done = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(move |r, c| {
        let ours = state(|s| matches!(s.slots[n], Slot::Coming(i, _) if i == id)) == Some(true);
        let c = match r.and_then(|()| c.ok_or_else(|| windows::core::Error::from_hresult(HRESULT(-1)))) {
            Ok(c) => c,
            Err(e) => {
                if ours {
                    state(|s| s.slots[n] = Slot::Empty);
                    let _ = say.send(Say::Gone(e.to_string()));
                }
                return Ok(());
            }
        };
        if !ours {
            // It was closed before it was there.
            return unsafe { c.cast::<ICoreWebView2Controller>()?.Close() };
        }
        match unsafe { View::new(n, c, size, say.clone()) } {
            Ok(v) => {
                let _ = say.send(Say::Open);
                let old = state(|s| std::mem::replace(&mut s.slots[n], Slot::There(v)));
                ask(n, Ask::Go(url));
                if let Some(Slot::Coming(_, l)) = old {
                    l.into_iter().for_each(|w| ask(n, w));
                }
            }
            Err(e) => {
                state(|s| s.slots[n] = Slot::Empty);
                let _ = say.send(Say::Gone(e.to_string()));
            }
        }
        Ok(())
    }));
    unsafe { environment.CreateCoreWebView2CompositionController(window, &done) }
}

impl View {
    unsafe fn new(n: usize, control: ICoreWebView2CompositionController, size: (u32, u32), say: Sender<Say>) -> windows::core::Result<Self> {
        unsafe {
            let (compositor, hook, picture, sound) = state(|s| (s.compositor.clone(), s.hook.clone(), s.pictures[n].clone(), s.sound.clone())).ok_or_else(windows::core::Error::from_thread)?;
            let c: ICoreWebView2Controller = control.cast()?;
            let visual = compositor.CreateContainerVisual()?;
            visual.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 })?;
            control.SetRootVisualTarget(&visual.cast::<IUnknown>()?)?;
            // One point of the site is one of the picture, whatever the PC's screen is set to.
            let c3: ICoreWebView2Controller3 = c.cast()?;
            c3.SetShouldDetectMonitorScaleChanges(false)?;
            c3.SetRasterizationScale(1.0)?;
            c3.SetBoundsMode(COREWEBVIEW2_BOUNDS_MODE_USE_RAW_PIXELS)?;
            c.SetBounds(RECT { left: 0, top: 0, right: size.0 as i32, bottom: size.1 as i32 })?;
            c.SetIsVisible(true)?;
            let web = c.CoreWebView2()?;
            let set = web.Settings()?;
            set.SetAreDevToolsEnabled(false)?;
            set.SetIsStatusBarEnabled(false)?;
            set.SetAreDefaultContextMenusEnabled(false)?;
            set.SetAreDefaultScriptDialogsEnabled(false)?;
            set.SetIsZoomControlEnabled(false)?;
            web.AddScriptToExecuteOnDocumentCreated(&hook, None)?;
            // Never heard from the PC itself: its sound only leaves through the page's own capture, for the car.
            web.cast::<ICoreWebView2_8>()?.SetIsMuted(true)?;
            let mut token = 0;
            web.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_, e| {
                    let Some(e) = e else { return Ok(()) };
                    let mut m = PWSTR::null();
                    if e.TryGetWebMessageAsString(&mut m).is_ok()
                        && let Some(b) = take_pwstr(m).strip_prefix("car-sound:").and_then(super::samples)
                    {
                        sound(n, b);
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            // There is one window for each website, so what asks for another opens here.
            web.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(|w, e| {
                    let (Some(w), Some(e)) = (w, e) else { return Ok(()) };
                    let mut u = PWSTR::null();
                    e.Uri(&mut u)?;
                    e.SetHandled(true)?;
                    let u = take_pwstr(u);
                    if u.starts_with("http") { w.Navigate(&HSTRING::from(u)) } else { Ok(()) }
                })),
                &mut token,
            )?;
            // Nobody could see the question. Leaving a page is always allowed.
            web.add_ScriptDialogOpening(
                &ScriptDialogOpeningEventHandler::create(Box::new(|_, e| {
                    let Some(e) = e else { return Ok(()) };
                    let mut k = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
                    e.Kind(&mut k)?;
                    if k == COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD { e.Accept() } else { Ok(()) }
                })),
                &mut token,
            )?;
            web.add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(|_, e| {
                    let Some(e) = e else { return Ok(()) };
                    let mut k = COREWEBVIEW2_PERMISSION_KIND::default();
                    e.PermissionKind(&mut k)?;
                    // Playing by itself, for a play button that is pressed from the panel. The rest has nobody to ask.
                    e.SetState(if k == COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })
                })),
                &mut token,
            )?;
            if let Ok(w4) = web.cast::<ICoreWebView2_4>() {
                w4.add_DownloadStarting(
                    &DownloadStartingEventHandler::create(Box::new(|_, e| {
                        let Some(e) = e else { return Ok(()) };
                        e.SetCancel(true)?;
                        e.SetHandled(true)
                    })),
                    &mut token,
                )?;
            }
            let gone = say.clone();
            web.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, e| {
                    let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    if let Some(e) = e {
                        e.ProcessFailedKind(&mut k)?;
                    }
                    // The other kinds start again by themselves.
                    if [COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED].contains(&k) {
                        let _ = gone.send(Say::Gone("the website stopped".into()));
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let film = Arc::new(Film { stop: AtomicBool::new(false), rate: AtomicU32::new(30), size: Mutex::new(size), news: Mutex::new(false), arrived: Condvar::new() });
            let (f, item) = (film.clone(), GraphicsCaptureItem::CreateFromVisual(&visual)?);
            std::thread::spawn(move || {
                if let Err(e) = f.run(&item, &picture) {
                    println!("built-in app {n}: no picture: {e}");
                }
            });
            Ok(Self { control, web, visual, film, say })
        }
    }

    unsafe fn ask(&self, what: Ask) -> windows::core::Result<()> {
        unsafe {
            let c: ICoreWebView2Controller = self.control.cast()?;
            match what {
                Ask::Go(u) => self.web.Navigate(&HSTRING::from(u)),
                Ask::Size(w, h, k) => {
                    c.cast::<ICoreWebView2Controller3>()?.SetRasterizationScale(f64::from(k) / 100.0)?;
                    self.visual.SetSize(Vector2 { X: w as f32, Y: h as f32 })?;
                    c.SetBounds(RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 })?;
                    *self.film.size.lock().unwrap() = (w, h);
                    self.film.wake();
                    Ok(())
                }
                Ask::Rate(n) => {
                    self.film.rate.store(n.clamp(1, 60), Ordering::Relaxed);
                    Ok(())
                }
                Ask::Script(code, tell) => {
                    let say = self.say.clone();
                    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, out| {
                        if tell {
                            let _ = say.send(Say::Script(serde_json::from_str(&out).unwrap_or(Value::Null)));
                        }
                        Ok(())
                    }));
                    self.web.ExecuteScript(&HSTRING::from(code), &done)
                }
                Ask::Tool(m, p) => self.web.CallDevToolsProtocolMethod(&HSTRING::from(m), &HSTRING::from(p.to_string()), None),
                Ask::Mouse(m, x, y) => {
                    use {COREWEBVIEW2_MOUSE_EVENT_KIND as K, COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_LEFT_BUTTON as LEFT, COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_NONE as NONE};
                    let (kind, keys, by): (K, _, i32) = match m {
                        Mouse::Down => (COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOWN, LEFT, 0),
                        Mouse::Up => (COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_UP, NONE, 0),
                        Mouse::Drag => (COREWEBVIEW2_MOUSE_EVENT_KIND_MOVE, LEFT, 0),
                        Mouse::Move => (COREWEBVIEW2_MOUSE_EVENT_KIND_MOVE, NONE, 0),
                        Mouse::Wheel(by) => (COREWEBVIEW2_MOUSE_EVENT_KIND_WHEEL, NONE, by),
                    };
                    if m == Mouse::Down {
                        let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                    }
                    self.control.SendMouseInput(kind, keys, by as u32, POINT { x, y })
                }
                Ask::Rest(on) => {
                    let w3: ICoreWebView2_3 = self.web.cast()?;
                    if on {
                        c.SetIsVisible(false)?;
                        w3.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))))
                    } else {
                        w3.Resume()?;
                        c.SetIsVisible(true)
                    }
                }
                Ask::Open { .. } | Ask::Close => Ok(()),
            }
        }
    }
}

/// Copies the pictures of one website.
struct Film {
    stop: AtomicBool,
    rate: AtomicU32,
    size: Mutex<(u32, u32)>,
    news: Mutex<bool>,
    arrived: Condvar,
}

impl Film {
    fn wake(&self) {
        *self.news.lock().unwrap() = true;
        self.arrived.notify_all();
    }

    unsafe fn run(self: Arc<Self>, item: &GraphicsCaptureItem, to: &Picture) -> windows::core::Result<()> {
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let (device, context) = (device.unwrap(), context.unwrap());
            let shared: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            let mut size = *self.size.lock().unwrap();
            let sized = |(w, h): (u32, u32)| SizeInt32 { Width: w as i32, Height: h as i32 };
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&shared, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, sized(size))?;
            let me = self.clone();
            pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
                me.wake();
                Ok(())
            }))?;
            let session = pool.CreateCaptureSession(item)?;
            let _ = session.SetIsCursorCaptureEnabled(false);
            let _ = session.SetIsBorderRequired(false);
            session.StartCapture()?;
            let mut copy: Option<ID3D11Texture2D> = None;
            let mut last = Instant::now() - Duration::from_secs(1);
            loop {
                drop(self.arrived.wait_while(self.news.lock().unwrap(), |n| !*n).unwrap());
                // Until the next one is due; what comes meanwhile takes its place.
                let due = Duration::from_micros(960_000 / u64::from(self.rate.load(Ordering::Relaxed)));
                std::thread::sleep(due.saturating_sub(last.elapsed()));
                if self.stop.load(Ordering::Relaxed) {
                    let _ = session.Close();
                    return pool.Close();
                }
                *self.news.lock().unwrap() = false;
                let mut newest = None;
                while let Ok(f) = pool.TryGetNextFrame() {
                    if let Some(old) = newest.replace(f) {
                        let _ = windows::Graphics::Capture::Direct3D11CaptureFrame::Close(&old);
                    }
                }
                let wanted = *self.size.lock().unwrap();
                if wanted != size {
                    size = wanted;
                    copy = None;
                    drop(newest);
                    pool.Recreate(&shared, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, sized(size))?;
                    continue;
                }
                let Some(f) = newest else { continue };
                last = Instant::now();
                let got = f.ContentSize()?;
                if (got.Width as u32, got.Height as u32) == size {
                    let texture: ID3D11Texture2D = f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
                    let mut d = D3D11_TEXTURE2D_DESC::default();
                    texture.GetDesc(&mut d);
                    if copy.is_none() {
                        (d.Usage, d.BindFlags, d.CPUAccessFlags, d.MiscFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0);
                        device.CreateTexture2D(&d, None, Some(&mut copy))?;
                    }
                    let c = copy.as_ref().unwrap();
                    context.CopyResource(c, &texture);
                    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                    context.Map(c, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                    let bytes = std::slice::from_raw_parts(m.pData.cast::<u8>(), m.RowPitch as usize * d.Height as usize);
                    let p = super::film(bytes, m.RowPitch as usize, size.0 as usize, size.1 as usize);
                    context.Unmap(c, 0);
                    to.put(Some(p));
                }
                f.Close()?;
            }
        }
    }
}
