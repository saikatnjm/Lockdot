//! Finding installed apps (with names and icons) and recognising their
//! running processes.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How a running process is recognised as belonging to an app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Matcher {
    /// Full paths of the real program file (after following symlinks).
    #[serde(default)]
    pub exe_paths: Vec<String>,
    /// Program file names, e.g. "code" or "firefox.exe".
    #[serde(default)]
    pub exe_names: Vec<String>,
    /// Pieces of the Linux control-group name, e.g. "app-flatpak-org.telegram.desktop-".
    #[serde(default)]
    pub cgroup_tags: Vec<String>,
    /// macOS app bundle path prefix, e.g. "/Applications/Slack.app/Contents/".
    #[serde(default)]
    pub bundle_prefix: Option<String>,
}

/// What we know about one running process.
#[derive(Debug, Clone, Default)]
pub struct ProcInfo {
    pub pid: u32,
    pub ppid: u32,
    pub exe: Option<String>,
    pub name: String,
    pub cgroup: Option<String>,
}

impl Matcher {
    pub fn is_empty(&self) -> bool {
        self.exe_paths.is_empty()
            && self.exe_names.is_empty()
            && self.cgroup_tags.is_empty()
            && self.bundle_prefix.is_none()
    }

    pub fn matches(&self, p: &ProcInfo) -> bool {
        if let Some(cg) = &p.cgroup {
            if self.cgroup_tags.iter().any(|t| cg.contains(t.as_str())) {
                return true;
            }
        }
        if let Some(exe) = &p.exe {
            let exe_clean = exe.trim_end_matches(" (deleted)");
            if self.exe_paths.iter().any(|e| names_equal(e, exe_clean)) {
                return true;
            }
            if let Some(prefix) = &self.bundle_prefix {
                if exe_clean.starts_with(prefix.as_str()) {
                    return true;
                }
            }
            let base = file_name(exe_clean);
            if self.exe_names.iter().any(|n| names_equal(n, &base)) {
                return true;
            }
        }
        false
    }
}

fn names_equal(a: &str, b: &str) -> bool {
    if cfg!(windows) { a.eq_ignore_ascii_case(b) } else { a == b }
}

pub fn file_name(path: &str) -> String {
    let p = path.rsplit(['/', '\\']).next().unwrap_or(path);
    p.to_string()
}

/// Never lock these: the desktop itself, interpreters, and Lockdot.
pub const NEVER_LOCK: &[&str] = &[
    "sh", "bash", "dash", "zsh", "fish", "env", "python", "python3", "perl", "ruby", "node", "java",
    "flatpak", "snap", "bwrap", "xdg-open", "gio", "systemd", "dbus-daemon", "gnome-shell",
    "plasmashell", "kwin_wayland", "kwin_x11", "Xwayland", "Xorg", "explorer.exe", "dwm.exe",
    "winlogon.exe", "csrss.exe", "Finder", "Dock", "loginwindow", "lockdot", "lockdotd",
    "lockdot.exe", "lockdotd.exe", "lockdot-helper",
];

/// Interpreters and launchers: their versioned names (python3.12, electron28...)
/// are shared by many programs, so they are never used to match an app.
const SHARED_PREFIXES: &[&str] = &[
    "python", "ruby", "perl", "node", "java", "electron", "wine", "gjs", "pkexec", "gapplication",
    "lua", "php", "mono", "dotnet", "ld-linux", "busybox", "sudo", "lockdot",
];

/// True for programs that must never be frozen or used to recognise an app.
pub fn is_never_lock(name: &str) -> bool {
    let n = name.strip_suffix(".exe").unwrap_or(name);
    NEVER_LOCK.contains(&name)
        || NEVER_LOCK.contains(&n)
        || SHARED_PREFIXES.iter().any(|p| n.starts_with(p))
}

/// An app found on this computer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiscoveredApp {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub matcher: Matcher,
}

impl DiscoveredApp {
    pub fn to_rule(&self) -> crate::config::AppRule {
        crate::config::AppRule {
            id: self.id.clone(),
            name: self.name.clone(),
            icon: self.icon.clone(),
            matcher: self.matcher.clone(),
            schedule: None,
            relock_minutes: None,
        }
    }
}

/// List installed apps, sorted by name.
pub fn discover() -> Vec<DiscoveredApp> {
    let mut apps = platform::discover();
    apps.retain(|a| !a.matcher.is_empty() && !a.name.trim().is_empty());
    apps.retain(|a| !a.id.to_ascii_lowercase().contains("lockdot"));
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.id == b.id);
    apps
}

/// Look for a program in PATH.
pub fn which(prog: &str) -> Option<PathBuf> {
    if prog.contains('/') || prog.contains('\\') {
        let p = PathBuf::from(prog);
        return p.exists().then_some(p);
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join(prog);
        if cand.is_file() {
            return Some(cand);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{prog}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

#[allow(dead_code)]
fn exists(p: &Path) -> bool {
    p.exists()
}

#[cfg(target_os = "linux")]
#[path = "apps_linux.rs"]
mod platform;

#[cfg(windows)]
#[path = "apps_windows.rs"]
mod platform;

#[cfg(target_os = "macos")]
#[path = "apps_macos.rs"]
mod platform;

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod platform {
    pub fn discover() -> Vec<super::DiscoveredApp> {
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching() {
        let m = Matcher {
            exe_paths: vec!["/usr/lib/firefox/firefox".into()],
            exe_names: vec!["code".into()],
            cgroup_tags: vec!["app-flatpak-org.telegram.desktop-".into()],
            bundle_prefix: None,
        };
        let mut p = ProcInfo { exe: Some("/usr/lib/firefox/firefox".into()), ..Default::default() };
        assert!(m.matches(&p));
        p.exe = Some("/usr/share/code/code".into());
        assert!(m.matches(&p));
        p.exe = Some("/usr/bin/vim".into());
        assert!(!m.matches(&p));
        p.cgroup = Some("0::/user.slice/app-flatpak-org.telegram.desktop-1234.scope".into());
        assert!(m.matches(&p));
    }

    #[test]
    fn names() {
        assert_eq!(file_name("/usr/bin/firefox"), "firefox");
        assert_eq!(file_name(r"C:\Apps\x.exe"), "x.exe");
    }
}
