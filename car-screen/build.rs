//! Gives both programs their icon, on Windows.
use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=art/car-screen.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::env::var("OUT_DIR").unwrap();
    let (script, object) = (Path::new(&out).join("icon.rc"), Path::new(&out).join("icon.o"));
    let icon = std::env::current_dir().unwrap().join("art/car-screen.ico");
    std::fs::write(&script, format!("1 ICON \"{}\"\n", icon.display().to_string().replace('\\', "/"))).unwrap();
    // Without the tool the programs only lack their icon.
    if ["x86_64-w64-mingw32-windres", "windres"].iter().any(|t| Command::new(t).arg(&script).arg(&object).status().is_ok_and(|s| s.success())) {
        println!("cargo:rustc-link-arg-bins={}", object.display());
    }
}
