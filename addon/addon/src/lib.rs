//! The car screen as an add-on: a DLL that is `plugins\\car_screen.asi` for VISE,
//! in any build that VISE works with, or `mods\\car_screen.dll` for
//! LarpMoreBetter by itself. No file of theirs and none of the game's is changed.
//!
//! - LarpMoreBetter loads it when the game's image is ready and before any of
//!   its code runs, and waits for it ([`install`]).
//! - VISE, or another loader, does so at any time and on a thread of its own:
//!   then a thread of ours waits for the image ([`title::ready`]). The game may
//!   run by then, so its code is only changed in steps a running thread can
//!   take (`larp_loader::callhook`).
//! - The car screen's modules (`larp-hle`) are those of the built-in one; the
//!   picture reaches the car through `larp_gpu::d3d`.
//! - `car_screen.txt` beside it has the settings ([`settings`]), and
//!   `car_screen.log` is its log.

#![cfg(windows)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleFileNameW, GetModuleHandleExW,
};
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows_sys::Win32::System::Threading::CreateMutexW;

mod blur;
mod camera;
mod imports;
mod input;
mod settings;
mod title;
mod views;

/// Whether this is the first of us in this process: it may be there both ways.
fn first() -> bool {
    let name: Vec<u16> = format!("Local\\car screen add-on {}\0", std::process::id()).encode_utf16().collect();
    // SAFETY: a name that ends; the handle is kept as long as the process runs.
    unsafe { !CreateMutexW(std::ptr::null(), 0, name.as_ptr()).is_null() && GetLastError() != ERROR_ALREADY_EXISTS }
}

fn begin(module: HMODULE) {
    // Stays loaded: the game's code and D3D12's tables lead here from now on.
    let mut pinned = std::ptr::null_mut();
    // SAFETY: an address in this module, and a place for the handle.
    unsafe {
        GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN, DllMain as *const () as *const u16, &mut pinned)
    };
    let mut name = [0u16; 1024];
    // SAFETY: this module, and the length of `name`.
    let long = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
    let addon = PathBuf::from(String::from_utf16_lossy(&name[..long]));
    if !first() {
        return;
    }
    let _ = larp_core::ADDON.set(addon.clone());
    let read = settings::apply(&addon.with_extension("txt"));
    if !std::env::var("LARP_LOG").is_ok_and(|v| v.trim().eq_ignore_ascii_case("off")) && settings::on("LOG") {
        log(&addon.with_extension("log"));
    }
    tracing::info!("car screen add-on {}", env!("CARGO_PKG_VERSION"));
    match read {
        Ok(lines) => lines.iter().for_each(|l| tracing::info!("settings: {l}")),
        Err(e) => tracing::info!("settings: none, all as usual ({e})"),
    }
    if !settings::on("ADDON") {
        tracing::info!("turned off in its settings");
        return;
    }
    if std::env::var("LARP_DASH_SCREEN").is_ok_and(|v| !matches!(v.trim(), "" | "0" | "off" | "false")) {
        tracing::warn!("this LarpMoreBetter has the car screen built in and turned on (LARP_DASH_SCREEN): nothing to do");
        return;
    }
    // (The picture test before this add-on, should it still be there.)
    // SAFETY: Windows guards its environment itself.
    unsafe { std::env::set_var("CAR_SCREEN_TEST", "0") };
    if !addon.extension().is_some_and(|e| e.eq_ignore_ascii_case("asi")) {
        match title::find() {
            Some(base) => install(base, false),
            None => tracing::warn!("the game's image was not found, or it is not version 1.0.2.1: nothing to do"),
        }
        return;
    }
    // (It starts when Windows has loaded us.)
    let waits = std::thread::Builder::new().name("car screen: start".into()).spawn(|| {
        let done = std::panic::catch_unwind(|| match title::ready() {
            Some(base) => install(base, true),
            None => tracing::warn!("the game did not start, or it is not version 1.0.2.1: nothing to do"),
        });
        if done.is_err() {
            tracing::warn!("a fault of ours: stopped");
        }
    });
    if let Err(e) = waits {
        tracing::warn!("no thread to wait for the game with: {e}");
    }
}

fn install(base: usize, late: bool) {
    tracing::info!("the game is at {base:#x}");
    // (The pictures' modules are those of a LarpMoreBetter with this on.)
    if std::env::var("LARP_CAR_SCREEN_TEST").is_ok_and(|v| v.trim() == "clock") {
        // SAFETY: as above.
        unsafe { std::env::set_var("LARP_DASH_SCREEN", "clock") };
    } else {
        // SAFETY: as above.
        unsafe { std::env::set_var("LARP_DASH_SCREEN", "1") };
    }
    if let Err(e) = larp_gpu::d3d::start() {
        tracing::warn!("no thread to find the car's texture with: {e}");
        return;
    }
    // SAFETY: the image found.
    match unsafe { camera::install(base) } {
        Ok(()) => tracing::info!("called once a frame by the game"),
        Err(e) => tracing::warn!("not called by the game: {e}; no radio, sound, car data or car controls"),
    }
    if settings::on("BLUR") {
        // SAFETY: as above.
        match unsafe { blur::install(base) } {
            Ok(()) => tracing::info!("the game's depth of field can be left out"),
            Err(e) => tracing::warn!("the game's depth of field stays on while the camera is at the screen: {e}"),
        }
    }
    // SAFETY: as above.
    if let Err(e) = unsafe { views::install(base) } {
        tracing::warn!("no pictures of the radio's stations: {e}");
    }
    if settings::on("CONTROLS") {
        input::install(base, late);
    }
    larp_hle::car::install(title::BUILD, base);
    larp_hle::carmap::install(base);
}

fn log(path: &Path) {
    let Ok(file) = std::fs::File::create(path) else { return };
    let lines = tracing_subscriber::fmt().with_ansi(false).with_target(false).with_timer(tracing_subscriber::fmt::time::uptime());
    let _ = lines.with_writer(Mutex::new(file)).try_init();
}

/// # Safety
/// For Windows to call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(module: HMODULE, reason: u32, _: *mut c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH && std::panic::catch_unwind(|| begin(module)).is_err() {
        tracing::warn!("a fault of ours: stopped");
    }
    1
}
