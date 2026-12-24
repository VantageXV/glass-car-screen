//! Skins: folders beside the program, one for each, with a `skin.json` and its own pictures. They are only read, and
//! read anew each time they are asked for, so that an edit shows after a refresh. A skin may come from someone else,
//! so it is only data: nothing in it runs, and nothing in it reaches for the net or for files elsewhere.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const MOST: u64 = 20 << 20;
pub const KINDS: [(&str, &str); 11] = [
    ("png", "image/png"), ("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("webp", "image/webp"), ("gif", "image/gif"), ("svg", "image/svg+xml"),
    ("woff2", "font/woff2"), ("woff", "font/woff"), ("ttf", "font/ttf"), ("otf", "font/otf"), ("css", "text/css; charset=utf-8"),
];

pub fn plain(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.ends_with(['.', ' ']) && !name.chars().any(|c| c.is_control() || r#"/\:*?"<>|"#.contains(c))
}

/// All skins, by name: the folder, and what its `skin.json` says or what is wrong with it.
pub fn list(root: &Path) -> Value {
    let mut names: Vec<String> = std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()).filter(|n| plain(n)).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
        .into_iter()
        .take(200)
        .map(|n| match read(&root.join(&n)) {
            Ok((skin, css)) => json!({"id": n, "skin": skin, "css": css}),
            Err(e) => json!({"id": n, "error": e}),
        })
        .collect()
}

fn read(folder: &Path) -> Result<(Value, bool), String> {
    let f = folder.join("skin.json");
    if !f.is_file() {
        return Err("There is no skin.json in this folder".into());
    }
    let t = text(&f)?;
    let v: Value = serde_json::from_str(&bare(&t)).map_err(|e| format!("skin.json, line {}: {}", e.line(), e.to_string().split(" at line").next().unwrap_or("")))?;
    if !v.is_object() {
        return Err("skin.json has to start with { and end with }".into());
    }
    let css = folder.join("skin.css");
    if css.is_file() {
        safe(&text(&css)?).map_err(|e| format!("skin.css: {e}"))?;
    }
    Ok((v, css.is_file()))
}

pub fn text(f: &Path) -> Result<String, String> {
    let name = f.file_name().unwrap_or_default().to_string_lossy();
    if std::fs::metadata(f).map_or(0, |m| m.len()) > 1 << 20 {
        return Err(format!("{name} is too large"));
    }
    let b = std::fs::read(f).map_err(|e| format!("{name} can't be read: {e}"))?;
    let t = String::from_utf8(b).map_err(|_| format!("Save {name} as UTF-8"))?;
    Ok(t.trim_start_matches('\u{feff}').to_owned())
}

/// Lines that start with // are notes. They stay as empty lines, so that the line in an error is right.
pub fn bare(t: &str) -> String {
    t.lines().map(|l| if l.trim_start().starts_with("//") { "" } else { l }).collect::<Vec<_>>().join("\n")
}

/// Styles may only use files of the skin itself.
fn safe(t: &str) -> Result<(), String> {
    let mut rest = t;
    let mut s = String::new();
    while let Some(i) = rest.find("/*") {
        s.push_str(&rest[..i]);
        rest = rest[i + 2..].find("*/").map_or("", |j| &rest[i + 2 + j + 2..]);
    }
    s.push_str(rest);
    let s = s.to_lowercase();
    for (bad, why) in [("@import", "@import isn't allowed"), ("//", "it can only use files in the skin's own folder"), ("\\", "\\ isn't allowed"), ("..", "it can only use files in the skin's own folder"), ("</", "</ isn't allowed")] {
        if s.contains(bad) {
            return Err(why.into());
        }
    }
    Ok(())
}

/// One file of a skin, from `<skin>/<file>` as it stands in an address.
pub fn file(root: &Path, path: &str) -> Option<(&'static str, Vec<u8>)> {
    let (kind, b) = find(root, path, &KINDS)?;
    if kind.starts_with("text/css") {
        safe(std::str::from_utf8(&b).ok()?).ok()?;
    }
    Some((kind, b))
}

/// A file of one of these kinds (by how its name ends) in one of the folders in `root`.
pub fn find(root: &Path, path: &str, kinds: &[(&str, &'static str)]) -> Option<(&'static str, Vec<u8>)> {
    let path = decoded(path)?;
    let parts: Vec<&str> = path.split('/').collect();
    let end = path.rsplit('.').next()?.to_lowercase();
    let kind = kinds.iter().find(|k| k.0 == end)?.1;
    let f = inside(root, &parts)?;
    if std::fs::metadata(&f).ok()?.len() > MOST {
        return None;
    }
    Some((kind, std::fs::read(f).ok()?))
}

/// The file with this path in `root`, if it is really in the folder that the path begins with: a link could lead elsewhere.
pub fn inside(root: &Path, parts: &[&str]) -> Option<PathBuf> {
    if parts.len() < 2 || parts.len() > 6 || !parts.iter().all(|p| plain(p)) {
        return None;
    }
    let whole = root.canonicalize().ok()?;
    let f = root.join(parts.iter().collect::<PathBuf>()).canonicalize().ok()?;
    (f.starts_with(&whole) && f.starts_with(whole.join(parts[0]).canonicalize().ok()?)).then_some(f)
}

pub fn decoded(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(s.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("car-skins-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("My blue/pics")).unwrap();
        d
    }

    #[test]
    fn lists_with_errors() {
        let d = folder("list");
        std::fs::write(d.join("My blue/skin.json"), "\u{feff}{\n// a note\n\"name\": \"Blue\"\n}").unwrap();
        for (n, t) in [("bad", "{\n\"a\": 1,\n}"), ("css", "{}")] {
            std::fs::create_dir(d.join(n)).unwrap();
            std::fs::write(d.join(n).join("skin.json"), t).unwrap();
        }
        std::fs::create_dir(d.join("empty")).unwrap();
        std::fs::write(d.join("css/skin.css"), "a{background:url(https://example.com/x.png)}").unwrap();
        let l = list(&d);
        assert_eq!(l.as_array().unwrap().len(), 4);
        assert!(l[0]["error"].as_str().unwrap().starts_with("skin.json, line 3"));
        assert!(l[1]["error"].as_str().unwrap().starts_with("skin.css"));
        assert!(l[2]["error"].as_str().unwrap().contains("no skin.json"));
        assert_eq!((l[3]["id"].as_str(), l[3]["skin"]["name"].as_str()), (Some("My blue"), Some("Blue")));
        assert_eq!(list(&d.join("none")), json!([]));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn stays_in_its_folder() {
        let d = folder("file");
        std::fs::write(d.join("My blue/pics/a b.PNG"), "x").unwrap();
        std::fs::write(d.join("My blue/run.js"), "x").unwrap();
        std::fs::write(d.join("secret.png"), "x").unwrap();
        assert_eq!(file(&d, "My%20blue/pics/a%20b.PNG"), Some(("image/png", b"x".to_vec())));
        for p in ["secret.png", "My%20blue/../secret.png", "My%20blue/%2e%2e/secret.png", "My%20blue/..%2fsecret.png", "My%20blue/run.js", "My%20blue/no.png", "My%20blue/c:x.png", "..%5csecret.png", "%zz/a.png"] {
            assert_eq!(file(&d, p), None, "{p}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.join("secret.png"), d.join("My blue/link.png")).unwrap();
            assert_eq!(file(&d, "My%20blue/link.png"), None);
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}
