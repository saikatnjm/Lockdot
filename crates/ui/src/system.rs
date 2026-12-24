//! Small OS integrations: start the engine, start on login, open links,
//! add a keyboard shortcut, load icons.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn sibling(name: &str) -> PathBuf {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(&file)))
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from(file))
}

pub fn engine_path() -> PathBuf {
    // Tests can point the sandbox at a stand-in engine.
    if let Some(p) = std::env::var_os("LOCKDOT_ENGINE").filter(|_| sandbox()) {
        return PathBuf::from(p);
    }
    sibling("lockdotd")
}

/// The command that turns strict mode on (`install`) or off (`uninstall`).
/// Uses the full path unless the helper is in a folder sudo always searches.
pub fn helper_command(verb: &str) -> String {
    let p = sibling("lockdot-helper");
    let on_root_path = ["/usr/bin/", "/usr/local/bin/", "/bin/"].iter().any(|d| p.starts_with(d));
    let prog = if p.is_absolute() && !on_root_path { quote(&p.display().to_string()) } else { "lockdot-helper".into() };
    format!("sudo {prog} {verb}")
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn ui_path() -> PathBuf {
    sibling("lockdot")
}

/// Sandbox mode (tests, LOCKDOT_SANDBOX=1): never touch the real system
/// (autostart, systemd, shortcuts, browser).
pub fn sandbox() -> bool {
    std::env::var_os("LOCKDOT_SANDBOX").is_some()
}

fn quiet(cmd: &mut Command) -> &mut Command {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

#[cfg(target_os = "linux")]
fn systemd_unit_available() -> bool {
    quiet(Command::new("systemctl").args(["--user", "cat", "lockdotd.service"]))
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Start the protection engine if it isn't running, and wait (up to 3 s) until
/// it answers. Blocks, so call it off the window's thread. `Err` says why not.
pub fn start_engine() -> Result<(), String> {
    use lockdot_core::ipc;
    if ipc::status().is_some() {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    let answers = |limit: Duration| {
        let until = Instant::now() + limit;
        while Instant::now() < until {
            if ipc::status().is_some() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    };
    // An update may have brought new service rules: load them first.
    #[cfg(target_os = "linux")]
    if !sandbox()
        && systemd_unit_available()
        && quiet(Command::new("systemctl").args(["--user", "daemon-reload"])).status().is_ok()
        && quiet(Command::new("systemctl").args(["--user", "start", "lockdotd.service"])).status().is_ok_and(|s| s.success())
        && answers(Duration::from_secs(3))
    {
        return Ok(());
    }
    let path = engine_path();
    let mut cmd = Command::new(&path);
    quiet(&mut cmd);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0008 | 0x0000_0200 | 0x0800_0000); // detached, new group, no window
    }
    let mut child = cmd.spawn().map_err(|e| format!("couldn't run {} ({e})", path.display()))?;
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        if ipc::status().is_some() {
            break;
        }
        if let Ok(Some(st)) = child.try_wait() {
            // A second engine exits at once when one is already running: fine.
            if ipc::status().is_some() {
                return Ok(());
            }
            return Err(match st.code() {
                Some(c) => format!("the engine stopped right away (exit code {c})"),
                None => "the engine stopped right away".into(),
            });
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Leave it running (or still starting); collect it when it exits.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// After protection was turned off with the PIN: on macOS, keep launchd from
/// starting the engine again before the next login.
pub fn engine_stopped() {
    #[cfg(target_os = "macos")]
    if !sandbox()
        && let Some(home) = dirs::home_dir()
    {
        let plist = home.join("Library/LaunchAgents/io.github.saikatnjm.lockdotd.plist");
        let _ = quiet(Command::new("launchctl").arg("unload").arg(&plist)).status();
    }
}

/// Restart the engine so a freshly installed version takes over.
pub fn restart_engine(secret: Option<&str>) {
    if sandbox() {
        return;
    }
    #[cfg(target_os = "linux")]
    if systemd_unit_available()
        && quiet(Command::new("systemctl").args(["--user", "restart", "lockdotd.service"]))
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    {
        return;
    }
    if let Some(secret) = secret {
        let _ = lockdot_core::ipc::request(&lockdot_core::ipc::Request::Quit { secret: secret.into() });
        std::thread::sleep(std::time::Duration::from_millis(600));
    }
    let _ = start_engine();
}

/// Start the (new) settings window, detached from this one.
pub fn relaunch_ui() {
    let mut cmd = Command::new(sibling("lockdot"));
    quiet(&mut cmd);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let _ = cmd.spawn();
}

#[cfg_attr(windows, allow(dead_code))]
fn write_file(path: &std::path::Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("couldn't create {} ({e})", dir.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("couldn't write {} ({e})", path.display()))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn remove_file(path: &std::path::Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("couldn't remove {} ({e})", path.display())),
        _ => Ok(()),
    }
}

/// Where per-user login items live. Tests set LOCKDOT_AUTOSTART_DIR; the
/// sandbox never touches the real one.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn autostart_dir() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("LOCKDOT_AUTOSTART_DIR") {
        return Ok(PathBuf::from(p));
    }
    if sandbox() {
        return Err("start at login is off in the sandbox".into());
    }
    dirs::config_dir().map(|d| d.join("autostart")).ok_or_else(|| "no settings folder found".into())
}

/// Start the engine automatically at login (or stop doing so). `Err` says why
/// it couldn't, so the window can keep the switch honest.
pub fn set_autostart(on: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let desktop = autostart_dir()?.join("lockdotd.desktop");
        // Hides the system-wide entry from the .deb for this user.
        let hidden = "[Desktop Entry]\nType=Application\nName=Lockdot engine\nHidden=true\n";
        if !sandbox() && systemd_unit_available() {
            let verb = if on { "enable" } else { "disable" };
            if quiet(Command::new("systemctl").args(["--user", verb, "lockdotd.service"])).status().is_ok_and(|s| s.success()) {
                remove_file(&desktop)?;
                return if on { Ok(()) } else { write_file(&desktop, hidden) };
            }
            // systemd said no: fall back to a login item.
        }
        if on {
            let text = format!(
                "[Desktop Entry]\nType=Application\nName=Lockdot engine\nComment=Lockdot app lock protection\nExec={}\nIcon=lockdot\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
                quote(&engine_path().display().to_string()).replace('%', "%%")
            );
            write_file(&desktop, &text)
        } else {
            write_file(&desktop, hidden)
        }
    }
    #[cfg(windows)]
    {
        if sandbox() {
            return Err("start at login is off in the sandbox".into());
        }
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if on {
            let val = format!("\"{}\"", engine_path().display());
            let _ = quiet(Command::new("reg").args(["add", key, "/v", "Lockdot", "/t", "REG_SZ", "/d", &val, "/f"])).status();
        } else {
            let _ = quiet(Command::new("reg").args(["delete", key, "/v", "Lockdot", "/f"])).status();
        }
        // Check the result rather than trusting reg's exit code ("not found" on delete is fine).
        let present = quiet(Command::new("reg").args(["query", key, "/v", "Lockdot"])).status().is_ok_and(|s| s.success());
        if present == on { Ok(()) } else { Err("Windows didn't save the startup setting".into()) }
    }
    #[cfg(target_os = "macos")]
    {
        if sandbox() {
            return Err("start at login is off in the sandbox".into());
        }
        let plist = dirs::home_dir().ok_or("no home folder found")?.join("Library/LaunchAgents/io.github.saikatnjm.lockdotd.plist");
        if on {
            let path = engine_path().display().to_string().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            let text = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>io.github.saikatnjm.lockdotd</string>
<key>ProgramArguments</key><array><string>{path}</string></array>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
<key>ProcessType</key><string>Background</string>
</dict></plist>
"#
            );
            write_file(&plist, &text)
        } else {
            let _ = quiet(Command::new("launchctl").arg("unload").arg(&plist)).status();
            remove_file(&plist)
        }
    }
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    {
        let _ = on;
        Err("not supported on this system".into())
    }
}

/// Commands that can open a link, in the order to try. Tests set
/// LOCKDOT_OPENER to their own command; the sandbox never opens a real browser.
fn openers() -> Vec<Vec<String>> {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    if let Some(cmd) = std::env::var_os("LOCKDOT_OPENER") {
        return vec![vec![cmd.to_string_lossy().into_owned()]];
    }
    if sandbox() {
        return vec![];
    }
    if cfg!(windows) {
        vec![v(&["rundll32", "url.dll,FileProtocolHandler"])]
    } else if cfg!(target_os = "macos") {
        vec![v(&["open"])]
    } else {
        vec![v(&["xdg-open"]), v(&["gio", "open"]), v(&["kde-open"])]
    }
}

/// Open `url` in the browser without blocking the window; `done(false)` when
/// no opener worked, so the caller can offer the link to copy instead.
pub fn open_url(url: &str, done: impl FnOnce(bool) + Send + 'static) {
    let url = url.to_string();
    std::thread::spawn(move || done(openers().iter().any(|cmd| launched(cmd, &url))));
}

/// The opener started and didn't report failure within 3 s. (xdg-open exits
/// non-zero when nothing handles links; Windows openers' exit codes mean nothing.)
fn launched(cmd: &[String], url: &str) -> bool {
    let Some((prog, args)) = cmd.split_first() else { return false };
    let Ok(mut child) = quiet(Command::new(prog).args(args).arg(url)).spawn() else { return false };
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        match child.try_wait() {
            Ok(Some(s)) => return s.success() || cfg!(windows),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return false,
        }
    }
    // Still running (some openers stay with the browser): reap it later.
    std::thread::spawn(move || child.wait());
    true
}

/// Whether a webcam is plugged in, for the intruder photo hint. Only Linux can
/// tell cheaply (a /dev/video node); elsewhere assume yes.
pub fn has_webcam() -> bool {
    if cfg!(target_os = "linux") {
        (0..10).any(|i| std::path::Path::new(&format!("/dev/video{i}")).exists())
    } else {
        true
    }
}

/// The command a keyboard shortcut should run to lock every unlocked app.
pub fn lock_all_command() -> String {
    let path = ui_path().display().to_string();
    if cfg!(windows) { format!("\"{path}\" lock-all") } else { format!("{} lock-all", quote(&path)) }
}

const GNOME_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const GNOME_PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/lockdot/";

/// GNOME's custom-keybindings list (GVariant text like `@as []` or
/// `['/a/', '/b/']`) with Lockdot's entry added once.
fn with_lockdot_binding(current: &str) -> String {
    let mut items: Vec<String> = current
        .trim()
        .trim_start_matches("@as")
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|s| s.trim().trim_matches('\'').to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if !items.iter().any(|s| s == GNOME_PATH) {
        items.push(GNOME_PATH.to_string());
    }
    format!("[{}]", items.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(", "))
}

/// Add Ctrl+Alt+K running `lockdot lock-all` (GNOME). `Err` says why it
/// couldn't, so the window can show the command to set up by hand.
pub fn add_shortcut() -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Err("Lockdot can't add shortcuts on this system by itself.".into());
    }
    // Tests set LOCKDOT_GSETTINGS; the sandbox never touches real settings.
    let gsettings = match std::env::var_os("LOCKDOT_GSETTINGS") {
        Some(p) => PathBuf::from(p),
        None if sandbox() => return Err("Shortcuts are off in the sandbox.".into()),
        None => PathBuf::from("gsettings"),
    };
    let out = Command::new(&gsettings)
        .args(["get", GNOME_KEYS, "custom-keybindings"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "Your desktop doesn't have GNOME's settings tool.".to_string())?;
    if !out.status.success() {
        return Err("Your desktop doesn't look like GNOME.".into());
    }
    let list = with_lockdot_binding(&String::from_utf8_lossy(&out.stdout));
    let key = format!("{GNOME_KEYS}.custom-keybinding:{GNOME_PATH}");
    // gsettings wants a GVariant string literal; GNOME then splits it like a shell.
    let cmd = format!("'{}'", lock_all_command().replace('\\', "\\\\").replace('\'', "\\'"));
    let ok = [
        vec!["set".to_string(), GNOME_KEYS.to_string(), "custom-keybindings".into(), list],
        vec!["set".into(), key.clone(), "name".into(), "Lockdot: lock all apps".into()],
        vec!["set".into(), key.clone(), "command".into(), cmd],
        vec!["set".into(), key, "binding".into(), "<Control><Alt>k".into()],
    ]
    .iter()
    .all(|args| quiet(Command::new(&gsettings).args(args)).status().is_ok_and(|s| s.success()));
    if ok { Ok(()) } else { Err("GNOME didn't accept the shortcut.".into()) }
}

/// Stable colour for an app's letter tile.
pub fn tint_for(name: &str) -> slint::Color {
    const COLORS: [(u8, u8, u8); 8] = [
        (79, 70, 229), (124, 58, 237), (219, 39, 119), (234, 88, 12),
        (22, 163, 74), (8, 145, 178), (37, 99, 235), (202, 138, 4),
    ];
    let h = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let (r, g, b) = COLORS[(h as usize) % COLORS.len()];
    slint::Color::from_rgb_u8(r, g, b)
}

pub fn letter_for(name: &str) -> String {
    name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into())
}

thread_local! {
    static ICONS: std::cell::RefCell<std::collections::HashMap<String, Option<slint::Image>>> = Default::default();
}

/// Load (and cache) an app icon image.
pub fn icon(path: Option<&str>) -> Option<slint::Image> {
    let p = path?;
    ICONS.with(|c| {
        c.borrow_mut()
            .entry(p.to_string())
            .or_insert_with(|| slint::Image::load_from_path(std::path::Path::new(p)).ok())
            .clone()
    })
}

/// Quote a path for a .desktop Exec line or a shell-like command.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn quote(path: &str) -> String {
    let plain = path.chars().all(|c| c.is_ascii_alphanumeric() || "/_.+:@-".contains(c));
    if !plain {
        format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`"))
    } else {
        path.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lockdot_binding_is_added_once() {
        let ours = format!("['{GNOME_PATH}']");
        assert_eq!(with_lockdot_binding("@as []\n"), ours);
        assert_eq!(with_lockdot_binding("[]"), ours);
        assert_eq!(with_lockdot_binding(&ours), ours);
        assert_eq!(
            with_lockdot_binding("['/x/custom0/', '/x/custom1/']"),
            format!("['/x/custom0/', '/x/custom1/', '{GNOME_PATH}']")
        );
        assert_eq!(
            with_lockdot_binding(&format!("['/x/custom0/', '{GNOME_PATH}']")),
            format!("['/x/custom0/', '{GNOME_PATH}']")
        );
    }

    #[test]
    fn opener_failure_is_reported() {
        assert!(!launched(&["/nonexistent/opener".into()], "https://example.com"));
        // Windows openers (`start`, Explorer) report odd exit codes, so there a
        // finished opener counts as launched; elsewhere a failing one must not.
        if cfg!(not(windows)) {
            assert!(!launched(&["false".into()], "https://example.com"));
        }
        assert!(launched(&["true".into()], "https://example.com"));
        assert!(!launched(&[], "https://example.com"));
    }
}
