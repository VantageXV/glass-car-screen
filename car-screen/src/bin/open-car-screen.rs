//! "Open car screen": the car screen in a window of its own on the desktop, without a console. Mostly for signing in to
//! apps before the game: the game uses the same logins.
#![windows_subsystem = "windows"]

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    if let Err(why) = windows_only::open() {
        windows_only::tell(&why, false);
    }
}

#[cfg(windows)]
mod windows_only {
    use std::fs::File;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile};
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink};
    use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO, MessageBoxW};
    use windows::core::{HSTRING, Interface, h};

    const NO_CONSOLE: u32 = 0x0800_0000;

    /// Shows a message; whether the answer to a question is yes.
    pub fn tell(text: &str, asks: bool) -> bool {
        let kind = if asks { MB_YESNO | MB_ICONQUESTION } else { MB_ICONINFORMATION };
        // SAFETY: both texts live until it is closed.
        unsafe { MessageBoxW(None, &HSTRING::from(text), h!("Glass car screen"), kind | MB_SETFOREGROUND) == IDYES }
    }

    pub fn open() -> Result<(), String> {
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        let here = me.parent().map(Path::to_path_buf).unwrap_or_default();
        let program = here.join("car-screen.exe");
        if !program.is_file() {
            return Err("car-screen.exe is not here. This program has to stay in the car-screen folder, with everything that came with it.".into());
        }
        let data = std::env::var_os("LOCALAPPDATA").map(|p| Path::new(&p).join("Glass car screen")).ok_or("Windows has no folder for the settings")?;
        std::fs::create_dir_all(&data).map_err(|e| e.to_string())?;
        // Only of the last time.
        let said = data.join("desktop.log");
        let log = || File::options().append(true).open(&said).map_err(|e| e.to_string());
        File::create(&said).map_err(|e| e.to_string())?;
        let mut child = Command::new(&program)
            .current_dir(&here)
            .stdin(Stdio::null())
            .stdout(log()?)
            .stderr(log()?)
            .creation_flags(NO_CONSOLE)
            .spawn()
            .map_err(|e| format!("The car screen did not start: {e}"))?;
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(5) {
            if let Ok(Some(end)) = child.try_wait() {
                let text = std::fs::read_to_string(&said).unwrap_or_default();
                return if end.success() { Ok(()) } else { Err(text.lines().last().unwrap_or("The car screen stopped by itself").to_owned()) };
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        shortcut(&me, &here, &data.join("shortcut-asked"));
        Ok(())
    }

    /// Offers one on the desktop, once.
    fn shortcut(me: &Path, here: &Path, asked: &Path) {
        let Some(link) = desktop().map(|d| d.join("Car screen.lnk")) else { return };
        if asked.exists() || link.exists() || std::fs::write(asked, "").is_err() {
            return;
        }
        if tell("Put a shortcut to the car screen on your desktop?\n\nIt opens this window, to sign in to your apps before you start the game.", true)
            && let Err(e) = make(&link, me, here)
        {
            tell(&format!("The shortcut was not made: {e}"), false);
        }
    }

    fn desktop() -> Option<PathBuf> {
        // SAFETY: a plain question; what comes back is freed after it was copied.
        unsafe {
            let p = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
            let text = p.to_string().ok();
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0.cast()));
            text.map(PathBuf::from)
        }
    }

    fn make(link: &Path, to: &Path, here: &Path) -> windows::core::Result<()> {
        // SAFETY: one thread, which ends soon after.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(to))?;
            l.SetWorkingDirectory(&HSTRING::from(here))?;
            l.SetDescription(h!("Glass car screen: sign in to your apps"))?;
            l.cast::<IPersistFile>()?.Save(&HSTRING::from(link), true)
        }
    }
}
