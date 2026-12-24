//! Which browser draws the car screen: the PC's default one when it can, else Microsoft Edge or
//! Google Chrome. It has to be built on Chromium: the hidden picture for the game needs that.

use std::io;
use std::path::{Path, PathBuf};

/// Program names of the browsers that are known to be built on Chromium.
const FIT: [&str; 6] = ["msedge", "chrome", "brave", "vivaldi", "opera", "chromium"];

/// The browsers to try, best first.
pub fn list() -> io::Result<Vec<PathBuf>> {
    if let Some(p) = std::env::var_os("CAR_SCREEN_BROWSER") {
        return Ok(vec![p.into()]);
    }
    let default = default_browser();
    if let Some(d) = default.as_deref().filter(|d| !fits(d)) {
        println!("browser: {} can't draw the car screen, so another one does", name(d));
    }
    let installed = ["ProgramFiles(x86)", "ProgramFiles", "LocalAppData"].iter().filter_map(std::env::var_os).collect::<Vec<_>>();
    let known = [r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe"];
    let known = known.iter().flat_map(|k| installed.iter().map(move |p| Path::new(p).join(k)));
    let mut all: Vec<PathBuf> = Vec::new();
    for p in default.into_iter().filter(|d| fits(d)).chain(known) {
        if p.is_file() && !all.contains(&p) {
            all.push(p);
        }
    }
    if all.is_empty() { Err(io::Error::other("no fitting browser was found: install Microsoft Edge, Google Chrome or Brave")) } else { Ok(all) }
}

/// Tries each browser with a profile of its own, which another browser must not share.
pub fn first<T>(all: &[PathBuf], here: &Path, start: impl Fn(&Path, &Path) -> io::Result<T>) -> io::Result<T> {
    let mut last = io::Error::other("no browser");
    for b in all {
        let n = name(b);
        let profile = here.join(format!("profile-{n}"));
        match start(b, &profile) {
            Ok(t) => {
                println!("browser: {n}");
                return Ok(t);
            }
            Err(e) => {
                println!("browser: {n} did not start: {e}");
                last = e;
            }
        }
    }
    Err(last)
}

fn name(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
}

fn fits(p: &Path) -> bool {
    FIT.contains(&name(p).as_str())
}

/// The program that Windows opens https links with.
#[cfg(windows)]
fn default_browser() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    #[link(name = "shlwapi")]
    unsafe extern "system" {
        fn AssocQueryStringW(flags: u32, what: u32, of: *const u16, extra: *const u16, out: *mut u16, len: *mut u32) -> i32;
    }
    const IS_PROTOCOL: u32 = 0x1000;
    const EXECUTABLE: u32 = 2;
    let of: Vec<u16> = "https\0".encode_utf16().collect();
    let mut out = [0u16; 1024];
    let mut len = out.len() as u32;
    // SAFETY: `of` ends with a zero, and `len` is the size of `out` in characters.
    let r = unsafe { AssocQueryStringW(IS_PROTOCOL, EXECUTABLE, of.as_ptr(), std::ptr::null(), out.as_mut_ptr(), &raw mut len) };
    let end = out.iter().position(|c| *c == 0)?;
    (r == 0 && end > 0).then(|| std::ffi::OsString::from_wide(&out[..end]).into())
}

#[cfg(not(windows))]
fn default_browser() -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_chromium_fits() {
        for (p, ok) in [("/a b/Chrome.exe", true), ("/x/brave.exe", true), ("/x/firefox.exe", false), ("/x/launcher.exe", false)] {
            assert_eq!(fits(Path::new(p)), ok, "{p}");
        }
    }

    #[test]
    fn the_next_one_is_tried_with_its_own_profile() {
        let all = ["/x/chrome.exe", "/x/msedge.exe"].map(PathBuf::from);
        let r = first(&all, Path::new("/h"), |b, p| if name(b) == "chrome" { Err(io::Error::other("no")) } else { Ok(p.to_path_buf()) });
        assert_eq!(r.unwrap(), Path::new("/h/profile-msedge"));
        let r = first(&all, Path::new("/h"), |_, p| Ok(p.to_path_buf()));
        assert_eq!(r.unwrap(), Path::new("/h/profile-chrome"));
    }
}
