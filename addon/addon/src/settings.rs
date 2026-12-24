//! `car_screen.txt`: lines like `sound = off`. Each is one of the car screen's
//! `LARP_CAR_SCREEN_*` settings by its last words in any case, and wins over
//! what LarpMoreBetter was started with.

use std::path::{Path, PathBuf};

/// Where the program is unless a line says otherwise ([`program`]).
const PROGRAM: &str = r"car-screen\car-screen.exe";

/// The first of the places it may be: beside the folder the add-on is in, in
/// that folder, beside the program that runs the game, and in the folder above
/// (where `larp-launcher.exe` is). The first of all if it is nowhere.
fn program(addon: &Path) -> PathBuf {
    let own = addon.parent();
    let exe = std::env::current_exe().unwrap_or_default();
    let near = exe.parent();
    let all = [own.and_then(Path::parent), own, near, near.and_then(Path::parent)];
    let mut all = all.into_iter().flatten().map(|f| f.join(PROGRAM));
    let first = all.next().unwrap_or_default();
    if first.is_file() { first } else { all.find(|p| p.is_file()).unwrap_or(first) }
}

fn variable(name: &str) -> String {
    let name: String = name.trim().chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect();
    format!("LARP_CAR_SCREEN_{}", if name == "PROGRAM" { "APP" } else { &name })
}

/// A line's setting and value; none for an empty one or a remark.
fn parse(line: &str) -> Option<(String, String)> {
    let line = line.trim_start_matches('\u{feff}').trim();
    let (name, value) = line.split_once('=').filter(|_| !line.starts_with(['#', ';']))?;
    let value = value.trim().trim_matches('"');
    let value = match value.to_ascii_lowercase().as_str() {
        "off" | "no" | "false" => "0",
        "on" | "yes" | "true" => "1",
        _ => value,
    };
    (!name.trim().is_empty() && !value.is_empty() && !value.contains('\0')).then(|| (variable(name), value.to_owned()))
}

/// Puts the file's settings in place: what was set.
pub fn apply(file: &Path) -> std::io::Result<Vec<String>> {
    let app = variable("program");
    if std::env::var_os(&app).is_none_or(|v| v.is_empty()) {
        // SAFETY: Windows guards its environment itself.
        unsafe { std::env::set_var(&app, program(file)) };
    }
    let text = String::from_utf8_lossy(&std::fs::read(file)?).into_owned();
    let all: Vec<_> = text.lines().filter_map(parse).collect();
    for (name, value) in &all {
        // SAFETY: as above.
        unsafe { std::env::set_var(name, value) };
    }
    Ok(all.into_iter().map(|(n, v)| format!("{n}={v}")).collect())
}

/// Whether a setting of the add-on's own is not turned off.
pub fn on(name: &str) -> bool {
    std::env::var(variable(name)).as_deref().map(str::trim) != Ok("0")
}
