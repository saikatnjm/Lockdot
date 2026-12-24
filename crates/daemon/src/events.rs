//! Screen-lock / sleep detection and desktop notifications.

use crate::engine::Msg;
use std::sync::mpsc::Sender;

#[cfg(target_os = "linux")]
pub fn start(tx: Sender<Msg>) {
    // (bus, interface, member) signals that mean "screen locked or going to sleep".
    let watches: [(bool, &str, &str); 4] = [
        (false, "org.gnome.ScreenSaver", "ActiveChanged"),
        (false, "org.freedesktop.ScreenSaver", "ActiveChanged"),
        (true, "org.freedesktop.login1.Session", "Lock"),
        (true, "org.freedesktop.login1.Manager", "PrepareForSleep"),
    ];
    std::thread::Builder::new()
        .name("watch-switches".into())
        .stack_size(256 * 1024)
        .spawn(|| {
            if let Err(e) = watch_app_switches() {
                crate::log(&format!("app switches unavailable: {e}"));
            }
        })
        .ok();
    for (system, iface, member) in watches {
        let tx = tx.clone();
        std::thread::Builder::new()
            .name(format!("watch-{member}"))
            .stack_size(256 * 1024)
            .spawn(move || {
                if let Err(e) = watch(system, iface, member, &tx) {
                    crate::log(&format!("signal watch {iface}.{member} unavailable: {e}"));
                }
            })
            .ok();
    }
}

/// GNOME tells everyone when the active app changes (not which one).
#[cfg(target_os = "linux")]
fn watch_app_switches() -> zbus::Result<()> {
    let conn = zbus::blocking::Connection::session()?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.gnome.Shell.Introspect")?
        .member("RunningApplicationsChanged")?
        .build();
    for _ in zbus::blocking::MessageIterator::for_match_rule(rule, &conn, Some(8))? {
        crate::focus::APP_SWITCHES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn watch(system: bool, iface: &str, member: &str, tx: &Sender<Msg>) -> zbus::Result<()> {
    let conn = if system { zbus::blocking::Connection::system()? } else { zbus::blocking::Connection::session()? };
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(iface)?
        .member(member)?
        .build();
    let it = zbus::blocking::MessageIterator::for_match_rule(rule, &conn, Some(8))?;
    for msg in it {
        let Ok(msg) = msg else { continue };
        let locked = if member == "Lock" {
            true
        } else {
            msg.body().deserialize::<bool>().unwrap_or(false)
        };
        if locked && tx.send(Msg::ScreenLocked).is_err() {
            break;
        }
    }
    Ok(())
}

#[cfg(windows)]
pub fn start(tx: Sender<Msg>) {
    std::thread::spawn(move || {
        let mut was = false;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now = crate::os::screen_locked();
            if now && !was && tx.send(Msg::ScreenLocked).is_err() {
                break;
            }
            was = now;
        }
    });
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn start(_tx: Sender<Msg>) {}

/// Show a desktop notification (best effort, never blocks the engine).
pub fn notify(summary: &str, body: &str) {
    let (s, b) = (summary.to_string(), body.to_string());
    std::thread::spawn(move || {
        #[cfg(target_os = "linux")]
        {
            let _ = (|| -> zbus::Result<()> {
                use std::collections::HashMap;
                let conn = zbus::blocking::Connection::session()?;
                let hints: HashMap<&str, zbus::zvariant::Value> = HashMap::new();
                conn.call_method(
                    Some("org.freedesktop.Notifications"),
                    "/org/freedesktop/Notifications",
                    Some("org.freedesktop.Notifications"),
                    "Notify",
                    &("Lockdot", 0u32, "system-lock-screen", s.as_str(), b.as_str(), Vec::<&str>::new(), hints, 6000i32),
                )?;
                Ok(())
            })();
        }
        #[cfg(not(target_os = "linux"))]
        {
            crate::log(&format!("notice: {s}: {b}"));
        }
    });
}
