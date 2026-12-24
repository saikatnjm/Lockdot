//! Linux: read `.desktop` launchers (system, user, Flatpak, Snap) and work
//! out how each app's processes can be recognised.

use super::{DiscoveredApp, Matcher, file_name, is_never_lock, which};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn data_dirs() -> Vec<PathBuf> {
    // Sandbox only (tests, website screenshots): read apps from one folder.
    if std::env::var_os("LOCKDOT_SANDBOX").is_some()
        && let Some(d) = std::env::var_os("LOCKDOT_APPS_DIR")
    {
        return vec![PathBuf::from(d)];
    }
    let mut v = Vec::new();
    if let Some(h) = dirs::data_dir() {
        v.push(h);
    }
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    v.extend(std::env::split_paths(&sys));
    for extra in [
        "/var/lib/flatpak/exports/share",
        "/var/lib/snapd/desktop",
        "/usr/share",
        "/usr/local/share",
    ] {
        v.push(PathBuf::from(extra));
    }
    if let Some(h) = dirs::home_dir() {
        v.push(h.join(".local/share/flatpak/exports/share"));
    }
    let mut seen = std::collections::HashSet::new();
    v.retain(|p| seen.insert(p.clone()));
    v
}

pub fn discover() -> Vec<DiscoveredApp> {
    let mut by_id: HashMap<String, DiscoveredApp> = HashMap::new();
    for dir in data_dirs() {
        let apps = dir.join("applications");
        scan(&apps, &apps, &mut by_id);
    }
    by_id.into_values().collect()
}

fn scan(root: &Path, dir: &Path, out: &mut HashMap<String, DiscoveredApp>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            scan(root, &p, out);
        } else if p.extension().is_some_and(|x| x == "desktop") {
            // Desktop file id: path relative to applications/, '/' -> '-'.
            let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('/', "-");
            if out.contains_key(&rel) {
                continue; // earlier dirs (user) win
            }
            if let Some(app) = parse_desktop(&p, &rel) {
                out.insert(rel, app);
            }
        }
    }
}

/// Minimal `.desktop` parser: reads the [Desktop Entry] group only.
fn parse_desktop(path: &Path, id: &str) -> Option<DiscoveredApp> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut in_main = false;
    let mut kv: HashMap<String, String> = HashMap::new();
    let lang = std::env::var("LANG").unwrap_or_default();
    let lang_short = lang.split(['_', '.']).next().unwrap_or("").to_string();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            // Prefer a translated name for the user's language.
            if k == format!("Name[{lang_short}]") {
                kv.insert("Name@local".into(), v.trim().to_string());
            }
            kv.entry(k.to_string()).or_insert_with(|| v.trim().to_string());
        }
    }
    if kv.get("Type").map(String::as_str) != Some("Application") {
        return None;
    }
    for flag in ["NoDisplay", "Hidden"] {
        if kv.get(flag).is_some_and(|v| v == "true") {
            return None;
        }
    }
    if let Some(only) = kv.get("OnlyShowIn") {
        let desk = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        if !only.split(';').any(|d| !d.is_empty() && desk.split(':').any(|x| x.eq_ignore_ascii_case(d))) {
            return None;
        }
    }
    let name = kv.get("Name@local").or_else(|| kv.get("Name"))?.clone();
    let exec = kv.get("Exec").cloned().unwrap_or_default();
    let stem = id.trim_end_matches(".desktop").to_string();
    let categories: Vec<&str> = kv.get("Categories").map(|c| c.split(';').collect()).unwrap_or_default();
    let mut matcher = build_matcher(&stem, &exec, kv.get("X-Flatpak").map(String::as_str), kv.get("TryExec").map(String::as_str));
    matcher.terminal = categories.contains(&"TerminalEmulator");
    if stem == "org.gnome.Terminal" {
        // Its windows belong to a background server, not to the launcher.
        matcher.exe_names.push("gnome-terminal-server".into());
    }
    let system = is_system(&categories);
    let icon = kv.get("Icon").and_then(|i| find_icon(i, path));
    Some(DiscoveredApp { id: id.to_string(), name, icon, matcher, system })
}

/// Settings, terminals, files, software and other parts of the system.
fn is_system(categories: &[&str]) -> bool {
    categories.iter().any(|c| matches!(*c, "Settings" | "System" | "TerminalEmulator" | "FileManager" | "PackageManager"))
}

/// systemd unit-name escaping used in app scope names ('-' becomes "\x2d").
fn unit_escape(s: &str) -> String {
    let mut out = String::new();
    for (i, b) in s.bytes().enumerate() {
        let ok = b.is_ascii_alphanumeric() || b == b':' || b == b'_' || (b == b'.' && i > 0);
        if ok {
            out.push(b as char);
        } else {
            out.push_str(&format!("\\x{b:02x}"));
        }
    }
    out
}

/// Split an Exec line into words, honouring simple quotes.
fn split_exec(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut quote = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => quote = !quote,
            '\\' if quote => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            ' ' | '\t' if !quote => {
                if !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words.into_iter().filter(|w| !(w.starts_with('%') && w.len() == 2)).collect()
}

fn build_matcher(stem: &str, exec: &str, flatpak: Option<&str>, try_exec: Option<&str>) -> Matcher {
    let mut m = Matcher::default();
    let esc = unit_escape(stem);
    // How desktops name the cgroup of an app they launched.
    m.cgroup_tags.push(format!("app-gnome-{esc}-"));
    m.cgroup_tags.push(format!("app-{esc}@"));
    m.cgroup_tags.push(format!("app-{esc}-"));
    m.cgroup_tags.push(format!("app-kde-{esc}-"));

    let words = split_exec(exec);
    // Skip "env VAR=x" prefixes.
    let mut i = 0;
    while i < words.len() && (words[i] == "env" || (words[i].contains('=') && !words[i].starts_with('-'))) {
        i += 1;
    }
    let prog = words.get(i).cloned().or_else(|| try_exec.map(str::to_string)).unwrap_or_default();

    if let Some(fp) = flatpak {
        m.cgroup_tags.push(format!("app-flatpak-{}-", unit_escape(fp)));
    } else if file_name(&prog) == "flatpak" {
        // "flatpak run --branch=stable org.app.Id"
        if let Some(app_id) = words[i..].iter().skip(1).find(|w| !w.starts_with('-') && w.contains('.') && *w != "run") {
            m.cgroup_tags.push(format!("app-flatpak-{}-", unit_escape(app_id)));
        }
    }
    if prog.starts_with("/snap/bin/") || stem.contains('_') && Path::new("/snap").join(stem.split('_').next().unwrap_or("")).is_dir() {
        let snap = file_name(&prog).split('.').next().unwrap_or("").to_string();
        let snap_name = if prog.starts_with("/snap/bin/") { snap } else { stem.split('_').next().unwrap_or("").to_string() };
        if !snap_name.is_empty() {
            m.cgroup_tags.push(format!("snap.{snap_name}."));
        }
    }

    if !prog.is_empty() && file_name(&prog) != "flatpak" {
        let base = file_name(&prog);
        if let Some(path) = which(&prog) {
            let real = std::fs::canonicalize(&path).unwrap_or(path.clone());
            let real_s = real.to_string_lossy().to_string();
            let real_base = file_name(&real_s);
            let is_script = std::fs::read(&real).map(|b| b.starts_with(b"#!")).unwrap_or(false);
            if !is_script && !is_never_lock(&real_base) && real_base != "snap" {
                m.exe_paths.push(real_s);
            }
            // For scripts and symlinks, the running program usually keeps the launcher's name.
            if !is_never_lock(&base) && base != "snap" {
                m.exe_names.push(base.clone());
            }
            if real_base != base && !is_script && !is_never_lock(&real_base) && real_base != "snap" {
                m.exe_names.push(real_base);
            }
        } else if !is_never_lock(&base) {
            m.exe_names.push(base);
        }
    }
    m.exe_names.sort();
    m.exe_names.dedup();
    m
}

/// Resolve an icon name to a file using common theme folders.
fn find_icon(icon: &str, desktop_file: &Path) -> Option<String> {
    let p = Path::new(icon);
    if p.is_absolute() {
        return p.exists().then(|| icon.to_string());
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    for d in data_dirs() {
        roots.push(d.join("icons"));
    }
    if let Some(h) = dirs::home_dir() {
        roots.insert(0, h.join(".icons"));
    }
    // Flatpak/snap desktop files sit next to their icon exports.
    if let Some(share) = desktop_file.parent().and_then(Path::parent) {
        roots.push(share.join("icons"));
    }
    let themes = ["hicolor", "Yaru", "Adwaita", "breeze", "Papirus", "Mint-Y", "elementary"];
    let sizes = ["scalable", "256x256", "128x128", "96x96", "64x64", "48x48", "512x512", "32x32"];
    for root in &roots {
        for theme in themes {
            for size in sizes {
                for ext in ["svg", "png"] {
                    if size == "scalable" && ext == "png" {
                        continue;
                    }
                    let f = root.join(theme).join(size).join("apps").join(format!("{icon}.{ext}"));
                    if f.exists() {
                        return Some(f.to_string_lossy().into_owned());
                    }
                }
            }
        }
    }
    for ext in ["png", "svg", "xpm"] {
        let f = PathBuf::from("/usr/share/pixmaps").join(format!("{icon}.{ext}"));
        if f.exists() && ext != "xpm" {
            return Some(f.to_string_lossy().into_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_split() {
        assert_eq!(split_exec("env FOO=1 /usr/bin/app --x %U"), vec!["env", "FOO=1", "/usr/bin/app", "--x"]);
        assert_eq!(split_exec("\"/opt/My App/app\" %f"), vec!["/opt/My App/app"]);
    }

    #[test]
    fn escape() {
        assert_eq!(unit_escape("org.gnome-Foo"), "org.gnome\\x2dFoo");
    }
}
