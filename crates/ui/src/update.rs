//! Updates: list Lockdot releases on GitHub, install a newer one, or go back
//! to an older one.
//!
//! Lockdot only goes online when asked, from the "Check for updates" button.
//! Updating is always the user's choice. It uses the system's own
//! `curl`, `tar` and `sha256sum`, so no HTTP or TLS library ships in the app.
//!
//! In-place installs are for the Linux user install (~/.local/bin, from the
//! tar.gz). Every download is checked against the SHA-256 digest GitHub
//! publishes for the asset before anything is replaced. Other installs (the
//! .deb, Windows, macOS) get the release page opened instead.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const API: &str = "https://api.github.com/repos/saikatnjm/Lockdot/releases?per_page=30";

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// "0.2.0", from the tag "v0.2.0".
    pub version: String,
    /// "2026-12-18".
    pub date: String,
    pub page: String,
    /// "What's new", from the release notes, as plain text.
    pub notes: String,
    /// The tar.gz for this computer and its "sha256:…" digest, if published.
    pub asset: Option<(String, String)>,
}

/// Newest first, drafts and pre-releases left out.
pub fn fetch() -> Result<Vec<Release>, String> {
    if crate::system::sandbox() {
        return Ok(sandbox_releases());
    }
    let out = quiet(Command::new("curl").args([
        "-fsSL",
        "--max-time",
        "20",
        "-H",
        "Accept: application/vnd.github+json",
        "-A",
        "Lockdot-updater",
        API,
    ]))
    .stdout(Stdio::piped())
    .output()
    .map_err(|_| "Couldn't run curl. Install curl to check for updates.".to_string())?;
    if !out.status.success() {
        return Err("Couldn't reach GitHub. Check your internet connection.".into());
    }
    parse(&String::from_utf8_lossy(&out.stdout))
}

fn parse(json: &str) -> Result<Vec<Release>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| "GitHub sent an unexpected answer.".to_string())?;
    let mut list = Vec::new();
    for r in v.as_array().into_iter().flatten() {
        if r["draft"].as_bool() == Some(true) || r["prerelease"].as_bool() == Some(true) {
            continue;
        }
        let Some(tag) = r["tag_name"].as_str() else { continue };
        let version = tag.trim_start_matches('v').to_string();
        if parse_version(&version).is_none() {
            continue;
        }
        let asset = r["assets"].as_array().into_iter().flatten().find_map(|a| {
            let name = a["name"].as_str()?;
            if !name.ends_with(ASSET_SUFFIX) {
                return None;
            }
            let digest = a["digest"].as_str()?.strip_prefix("sha256:")?.to_string();
            Some((a["browser_download_url"].as_str()?.to_string(), digest))
        });
        list.push(Release {
            date: r["published_at"].as_str().unwrap_or("").chars().take(10).collect(),
            page: r["html_url"].as_str().unwrap_or(lockdot_core::REPO_URL).to_string(),
            notes: plain_notes(r["body"].as_str().unwrap_or("")),
            version,
            asset,
        });
    }
    list.sort_by_key(|r| std::cmp::Reverse(parse_version(&r.version)));
    Ok(list)
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const ASSET_SUFFIX: &str = "-linux-x86_64.tar.gz";
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
const ASSET_SUFFIX: &str = "\u{0}none";

pub fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.split('.').map(|p| p.parse::<u32>().ok());
    Some((it.next()??, it.next()??, it.next()??))
}

/// Is `v` newer than the running version?
pub fn is_newer(v: &str) -> bool {
    match (parse_version(v), parse_version(lockdot_core::VERSION)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Where an in-place install would go: the folder holding this program, when
/// it holds a user install we may replace. None means "open the download page".
pub fn install_dir() -> Option<PathBuf> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return None;
    }
    if crate::system::sandbox() {
        return std::env::var_os("LOCKDOT_UPDATE_DIR").map(PathBuf::from);
    }
    let dir = std::env::current_exe().ok()?.canonicalize().ok()?.parent()?.to_path_buf();
    // Leave package-manager installs to the package manager.
    if dir.starts_with("/usr") || dir.starts_with("/opt") || dir.starts_with("/snap") {
        return None;
    }
    writable(&dir).then_some(dir)
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(".lockdot-write-test");
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Download, verify and put `rel` in place of the running version.
/// Runs on a worker thread; the caller restarts the engine and the app.
pub fn install(rel: &Release, dir: &Path) -> Result<(), String> {
    let (url, digest) = rel.asset.as_ref().ok_or("This version has no verified download for this computer.")?;
    if crate::system::sandbox() {
        return std::fs::write(dir.join("installed-version"), &rel.version).map_err(|e| e.to_string());
    }
    let work = std::env::temp_dir().join(format!("lockdot-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("Couldn't make a temporary folder: {e}"))?;
    let result = install_from(url, digest, &rel.version, &work, dir);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn install_from(url: &str, digest: &str, version: &str, work: &Path, dir: &Path) -> Result<(), String> {
    let pkg = work.join("lockdot.tar.gz");
    let ok = quiet(Command::new("curl").args(["-fsSL", "--max-time", "600", "-A", "Lockdot-updater", "-o"]).arg(&pkg).arg(url))
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        return Err("The download failed. Try again later.".into());
    }
    let out = Command::new("sha256sum").arg(&pkg).stderr(Stdio::null()).output().map_err(|_| "Couldn't check the download.".to_string())?;
    let got = String::from_utf8_lossy(&out.stdout).split_whitespace().next().unwrap_or("").to_lowercase();
    if got.is_empty() || got != digest.to_lowercase() {
        return Err("The download didn't match GitHub's checksum, so nothing was changed.".into());
    }
    let ok = quiet(Command::new("tar").arg("-xzf").arg(&pkg).arg("-C").arg(work).arg("--no-same-owner"))
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        return Err("Couldn't unpack the download.".into());
    }
    let src = work.join(format!("lockdot-{version}-linux-x86_64"));
    let ui = src.join("lockdot");
    let ver = Command::new(&ui).arg("--version").stderr(Stdio::null()).output().map_err(|_| "The new version doesn't run on this computer.".to_string())?;
    if !String::from_utf8_lossy(&ver.stdout).contains(version) {
        return Err("The download holds a different version than expected.".into());
    }
    // Swap each program in with a rename, so a half-written file is never run.
    for name in ["lockdotd", "lockdot-helper", "lockdot"] {
        let from = src.join(name);
        let to = dir.join(name);
        if !from.exists() || (name == "lockdot-helper" && !to.exists()) {
            continue;
        }
        let tmp = dir.join(format!(".{name}.new"));
        std::fs::copy(&from, &tmp).map_err(|e| format!("Couldn't copy {name}: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
        }
        std::fs::rename(&tmp, &to).map_err(|e| format!("Couldn't replace {name}: {e}"))?;
    }
    refresh_icon(&src.join("lockdot.svg"));
    refresh_service(&src.join("lockdotd.service"));
    Ok(())
}

/// Same for the background service of a per-user install (best effort).
fn refresh_service(new_unit: &Path) {
    let Some(home) = std::env::var_os("HOME") else { return };
    let target = PathBuf::from(home).join(".config/systemd/user/lockdotd.service");
    if !new_unit.exists() || !target.exists() {
        return;
    }
    let tmp = target.with_extension("service.new");
    if std::fs::copy(new_unit, &tmp).is_err() || std::fs::rename(&tmp, &target).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return;
    }
    let _ = quiet(Command::new("systemctl").args(["--user", "daemon-reload"])).status();
}

/// Bring the app icon up to date too (a new logo would otherwise never reach
/// the dock), then tell the desktop to reload it. Best effort: an icon that
/// can't be written doesn't fail the update.
fn refresh_icon(new_icon: &Path) {
    let Some(home) = std::env::var_os("HOME") else { return };
    let theme = PathBuf::from(home).join(".local/share/icons/hicolor");
    let target = theme.join("scalable/apps/lockdot.svg");
    if !new_icon.exists() || !target.exists() {
        return;
    }
    let tmp = target.with_extension("svg.new");
    if std::fs::copy(new_icon, &tmp).is_err() || std::fs::rename(&tmp, &target).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return;
    }
    let _ = quiet(Command::new("gtk-update-icon-cache").arg("-q").arg("-f").arg("-t").arg(&theme)).status();
}

/// Markdown release notes to short plain text for the app.
fn plain_notes(md: &str) -> String {
    let mut out = Vec::new();
    for line in md.lines() {
        let l = line.trim();
        if l.is_empty() || l.contains("Full Changelog") || l.starts_with("[") {
            continue;
        }
        let l = l.replace("**", "").replace('`', "");
        let l = l.trim_start_matches('#').trim();
        let l = match l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            Some(rest) => format!("• {rest}"),
            None => l.to_string(),
        };
        out.push(l);
        if out.len() == 12 {
            break;
        }
    }
    if out.is_empty() { "No notes for this version.".into() } else { out.join("\n") }
}

fn quiet(cmd: &mut Command) -> &mut Command {
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Fixed answer for tests: one newer and one older release.
fn sandbox_releases() -> Vec<Release> {
    let r = |v: &str| Release {
        version: v.into(),
        date: "2026-12-18".into(),
        page: lockdot_core::REPO_URL.into(),
        notes: plain_notes("- Faster\n- Fixes"),
        asset: Some(("https://example.invalid/x.tar.gz".into(), "00".into())),
    };
    let next = parse_version(lockdot_core::VERSION).map(|(a, b, _)| format!("{a}.{}.0", b + 1)).unwrap_or_default();
    vec![r(&next), r(lockdot_core::VERSION), r("0.1.0")]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
        assert_eq!(parse_version("1.2"), None);
        assert!(!is_newer(lockdot_core::VERSION));
    }

    #[test]
    fn parses_github_answer() {
        let json = r#"[
          {"tag_name":"v0.3.0","draft":false,"prerelease":false,"published_at":"2027-01-02T00:00:00Z","html_url":"u3",
           "assets":[{"name":"lockdot-0.3.0-linux-x86_64.tar.gz","browser_download_url":"d3","digest":"sha256:ab"}]},
          {"tag_name":"v0.4.0-rc1","draft":false,"prerelease":true,"assets":[]},
          {"tag_name":"v0.1.0","draft":false,"prerelease":false,"published_at":"2026-12-01T00:00:00Z","html_url":"u1","assets":[]}
        ]"#;
        let l = parse(json).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].version, "0.3.0");
        assert_eq!(l[0].date, "2027-01-02");
        assert_eq!(l[1].asset, None);
        assert_eq!(plain_notes("### Added\n- **Decoy** screen\n\n**Full Changelog**: x"), "Added\n• Decoy screen");
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            assert_eq!(l[0].asset, Some(("d3".into(), "ab".into())));
        }
    }
}
