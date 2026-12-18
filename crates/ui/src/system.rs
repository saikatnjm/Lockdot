//! Small OS integrations: start the engine, start on login, open links,
//! copy text, add a keyboard shortcut, load icons.

use std::path::PathBuf;
use std::process::{Command, Stdio};

fn sibling(name: &str) -> PathBuf {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(&file)))
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from(file))
}

pub fn engine_path() -> PathBuf {
    sibling("lockdotd")
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn ui_path() -> PathBuf {
    sibling("lockdot")
}

/// Sandbox mode (tests, LOCKDOT_SANDBOX=1): never touch the real system
/// (autostart, systemd, shortcuts, browser, clipboard).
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

/// Start the protection engine if it isn't running.
pub fn start_engine() {
    if lockdot_core::ipc::status().is_some() {
        return;
    }
    #[cfg(target_os = "linux")]
    if !sandbox()
        && systemd_unit_available()
            && quiet(Command::new("systemctl").args(["--user", "start", "lockdotd.service"]))
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        {
            return;
        }
    let mut cmd = Command::new(engine_path());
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
    let _ = cmd.spawn();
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
    start_engine();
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

/// Start the engine automatically at login (or stop doing so).
pub fn set_autostart(on: bool) {
    if sandbox() {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        let desktop = dirs::config_dir().unwrap_or_default().join("autostart/lockdotd.desktop");
        if systemd_unit_available() {
            let verb = if on { "enable" } else { "disable" };
            let _ = quiet(Command::new("systemctl").args(["--user", verb, "lockdotd.service"])).status();
            let _ = std::fs::remove_file(&desktop);
            // The system-wide autostart entry (from the .deb) can be hidden per user.
            if !on {
                let _ = std::fs::create_dir_all(desktop.parent().unwrap());
                let _ = std::fs::write(&desktop, "[Desktop Entry]\nType=Application\nName=Lockdot engine\nHidden=true\n");
            }
            return;
        }
        if on {
            let _ = std::fs::create_dir_all(desktop.parent().unwrap());
            let text = format!(
                "[Desktop Entry]\nType=Application\nName=Lockdot engine\nComment=Lockdot app lock protection\nExec={}\nIcon=lockdot\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
                quote(&engine_path().display().to_string()).replace('%', "%%")
            );
            let _ = std::fs::write(&desktop, text);
        } else {
            let _ = std::fs::write(&desktop, "[Desktop Entry]\nType=Application\nName=Lockdot engine\nHidden=true\n");
        }
    }
    #[cfg(windows)]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if on {
            let val = format!("\"{}\"", engine_path().display());
            let _ = quiet(Command::new("reg").args(["add", key, "/v", "Lockdot", "/t", "REG_SZ", "/d", &val, "/f"])).status();
        } else {
            let _ = quiet(Command::new("reg").args(["delete", key, "/v", "Lockdot", "/f"])).status();
        }
    }
    #[cfg(target_os = "macos")]
    {
        let plist = dirs::home_dir().unwrap_or_default().join("Library/LaunchAgents/io.github.saikatnjm.lockdotd.plist");
        if on {
            let _ = std::fs::create_dir_all(plist.parent().unwrap());
            let text = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>io.github.saikatnjm.lockdotd</string>
<key>ProgramArguments</key><array><string>{}</string></array>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><true/>
<key>ProcessType</key><string>Background</string>
</dict></plist>
"#,
                engine_path().display()
            );
            let _ = std::fs::write(&plist, text);
        } else {
            let _ = quiet(Command::new("launchctl").arg("unload").arg(&plist)).status();
            let _ = std::fs::remove_file(&plist);
        }
    }
}

pub fn open_url(url: &str) {
    if sandbox() {
        return;
    }
    #[cfg(target_os = "linux")]
    let _ = quiet(Command::new("xdg-open").arg(url)).spawn();
    #[cfg(windows)]
    let _ = quiet(Command::new("explorer").arg(url)).spawn();
    #[cfg(target_os = "macos")]
    let _ = quiet(Command::new("open").arg(url)).spawn();
}

/// Copy text to the clipboard using the system's tools. Returns false if none worked.
pub fn copy_text(text: &str) -> bool {
    if sandbox() {
        return !text.is_empty();
    }
    use std::io::Write;
    let tools: &[(&str, &[&str])] = if cfg!(windows) {
        &[("clip", &[])]
    } else if cfg!(target_os = "macos") {
        &[("pbcopy", &[])]
    } else {
        &[("wl-copy", &[]), ("xclip", &["-selection", "clipboard"]), ("xsel", &["--clipboard", "--input"])]
    };
    for (prog, args) in tools {
        let mut cmd = Command::new(prog);
        cmd.args(*args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if let Ok(mut child) = cmd.spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().map(|s| s.success()).unwrap_or(false) {
                return true;
            }
        }
    }
    false
}

/// GNOME: add Ctrl+Alt+K running `lockdot lock-all`. Returns a message for the user.
pub fn add_shortcut() -> String {
    if sandbox() {
        return "Shortcut added: Ctrl+Alt+K locks all apps".into();
    }
    #[cfg(target_os = "linux")]
    {
        let schema = "org.gnome.settings-daemon.plugins.media-keys";
        let path = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/lockdot/";
        let Ok(out) = Command::new("gsettings").args(["get", schema, "custom-keybindings"]).output() else {
            return "Couldn't reach system settings. Make a shortcut that runs: lockdot lock-all".into();
        };
        if !out.status.success() {
            return "Not GNOME? Make a shortcut that runs: lockdot lock-all".into();
        }
        let cur = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let mut items: Vec<String> = cur
            .trim_start_matches("@as")
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(',')
            .map(|s| s.trim().trim_matches('\'').to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !items.iter().any(|s| s == path) {
            items.push(path.to_string());
        }
        let list = format!("[{}]", items.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(", "));
        let key = format!("{schema}.custom-keybinding:{path}");
        // gsettings wants a GVariant string literal; GNOME then splits it like a shell.
        let cmd = format!("{} lock-all", quote(&ui_path().display().to_string()));
        let cmd = format!("'{}'", cmd.replace('\\', "\\\\").replace('\'', "\\'"));
        let ok = [
            vec!["set".to_string(), schema.to_string(), "custom-keybindings".into(), list],
            vec!["set".into(), key.clone(), "name".into(), "Lockdot: lock all apps".into()],
            vec!["set".into(), key.clone(), "command".into(), cmd],
            vec!["set".into(), key, "binding".into(), "<Control><Alt>k".into()],
        ]
        .iter()
        .all(|args| quiet(Command::new("gsettings").args(args)).status().map(|s| s.success()).unwrap_or(false));
        if ok { "Shortcut added: Ctrl+Alt+K locks all apps".into() } else { "Couldn't add the shortcut".into() }
    }
    #[cfg(not(target_os = "linux"))]
    {
        "Make a shortcut that runs: lockdot lock-all".into()
    }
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
