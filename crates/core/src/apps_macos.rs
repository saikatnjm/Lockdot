//! macOS: scan .app bundles in the Applications folders.

use super::{DiscoveredApp, Matcher, NEVER_LOCK};
use std::path::{Path, PathBuf};

pub fn discover() -> Vec<DiscoveredApp> {
    let mut roots = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/Applications/Utilities"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Applications/Utilities"),
    ];
    if let Some(h) = dirs::home_dir() {
        roots.push(h.join("Applications"));
    }
    let mut out = Vec::new();
    for r in roots {
        let Ok(rd) = std::fs::read_dir(&r) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "app")
                && let Some(a) = read_bundle(&p)
            {
                out.push(a);
            }
        }
    }
    out
}

fn read_bundle(app: &Path) -> Option<DiscoveredApp> {
    let info: plist::Dictionary = plist::from_file(app.join("Contents/Info.plist")).ok()?;
    let get = |k: &str| info.get(k).and_then(|v| v.as_string()).map(str::to_string);
    let exec = get("CFBundleExecutable")?;
    if NEVER_LOCK.contains(&exec.as_str()) {
        return None;
    }
    let id = get("CFBundleIdentifier").unwrap_or_else(|| app.to_string_lossy().into_owned());
    let name = get("CFBundleDisplayName")
        .or_else(|| get("CFBundleName"))
        .unwrap_or_else(|| app.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let exe = app.join("Contents/MacOS").join(&exec);
    let icon = get("CFBundleIconFile").and_then(|f| icon_png(app, &f, &id));
    let terminal = ["com.apple.Terminal", "com.googlecode.iterm2", "org.alacritty", "net.kovidgoyal.kitty", "com.github.wez.wezterm", "com.mitchellh.ghostty"]
        .contains(&id.as_str());
    let system = terminal
        || app.starts_with("/System/Applications/Utilities")
        || ["com.apple.systempreferences", "com.apple.AppStore"].contains(&id.as_str());
    Some(DiscoveredApp {
        system,
        id,
        name,
        icon,
        matcher: Matcher {
            exe_paths: vec![exe.to_string_lossy().into_owned()],
            exe_names: vec![],
            cgroup_tags: vec![],
            bundle_prefix: Some(format!("{}/Contents/", app.to_string_lossy())),
            terminal,
        },
    })
}

/// Convert the bundle's .icns to a cached 64px PNG with the built-in `sips` tool.
fn icon_png(app: &Path, file: &str, id: &str) -> Option<String> {
    let file = if file.ends_with(".icns") { file.to_string() } else { format!("{file}.icns") };
    let src = app.join("Contents/Resources").join(file);
    if !src.exists() {
        return None;
    }
    let dir = crate::paths::data_dir().join("icons");
    std::fs::create_dir_all(&dir).ok()?;
    let out = dir.join(format!("{}.png", id.replace(['/', ' '], "_")));
    if !out.exists() {
        let ok = std::process::Command::new("sips")
            .args(["-s", "format", "png", "-Z", "64"])
            .arg(&src)
            .arg("--out")
            .arg(&out)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            return None;
        }
    }
    Some(out.to_string_lossy().into_owned())
}
