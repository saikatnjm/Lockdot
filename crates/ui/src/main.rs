//! `lockdot` — the Lockdot app: setup, settings and the lock screen.
//!
//!   lockdot              open Lockdot (setup on first run)
//!   lockdot lock-all     lock unlocked apps again right now
//!   lockdot status       show protection status
//!   lockdot quit         stop protection (asks for your PIN)
//!   lockdot prompt <id>  (used by the engine) show the lock screen

#![cfg_attr(windows, windows_subsystem = "windows")]

slint::include_modules!();

#[cfg(feature = "headless")]
pub mod headless;
mod lock;
mod pattern;
mod settings;
mod single;
mod system;
mod update;

use lockdot_core::ipc::{self, Request, Response};

pub fn ui_error(e: impl std::fmt::Display) -> slint::PlatformError {
    slint::PlatformError::Other(e.to_string())
}

fn print_status() {
    match ipc::status() {
        None => println!("Lockdot protection is OFF (engine not running). Start it with: lockdotd"),
        Some(s) => {
            let state = if !s.setup_done {
                "not set up yet (run: lockdot)".to_string()
            } else if s.paused_secs > 0 {
                format!("PAUSED ({} min left)", s.paused_secs.div_ceil(60))
            } else {
                "ON".to_string()
            };
            println!("Lockdot {} — protection {state}", s.version);
            println!("Profile: {} · {} apps locked", s.active_profile, s.protected_apps);
            if !s.waiting.is_empty() {
                println!("Waiting for unlock: {}", s.waiting.join(", "));
            }
            if !s.unlocked.is_empty() {
                println!("Unlocked now: {}", s.unlocked.join(", "));
            }
            if let Some(b) = s.biometric {
                println!("Biometric: {b}");
            }
            println!("Strict mode (root helper): {}", if s.helper_active { "on" } else { "off" });
            if let Some(w) = s.tamper_warning {
                println!("Warning: {w}");
            }
        }
    }
}

/// Name our windows "lockdot" so the dock shows Lockdot's own icon and groups
/// its windows with lockdot.desktop (Wayland app_id, X11 WM_CLASS).
fn set_app_id() {
    #[cfg(target_os = "linux")]
    {
        use slint::winit_030::winit::platform::{wayland::WindowAttributesExtWayland, x11::WindowAttributesExtX11};
        let _ = slint::BackendSelector::new()
            .backend_name("winit".into())
            .with_winit_window_attributes_hook(|a| {
                let a = WindowAttributesExtWayland::with_name(a, "lockdot", "lockdot");
                WindowAttributesExtX11::with_name(a, "lockdot", "Lockdot")
            })
            .select();
    }
}

fn main() {
    #[cfg(feature = "headless")]
    let headless = std::env::var_os("LOCKDOT_HEADLESS").is_some();
    #[cfg(not(feature = "headless"))]
    let headless = false;
    #[cfg(feature = "headless")]
    if headless {
        headless::install();
    }
    if !headless {
        set_app_id();
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let result = match cmd {
        "--version" | "-V" | "version" => {
            println!("lockdot {}", lockdot_core::VERSION);
            println!("{}", lockdot_core::SIGNATURE);
            Ok(())
        }
        "--help" | "-h" | "help" => {
            println!(
                "Lockdot {} — phone-style app lock\n\n  lockdot              open Lockdot\n  lockdot lock-all     lock unlocked apps again right now\n  lockdot resume       turn protection back on after a pause\n  lockdot status       show protection status\n  lockdot quit         stop protection (asks for your PIN)\n  lockdot --version    version and credits",
                lockdot_core::VERSION
            );
            Ok(())
        }
        "lock-all" => {
            match ipc::request(&Request::LockAll) {
                Ok(Response::Ok) => println!("Locked."),
                _ => {
                    eprintln!("Lockdot engine is not running.");
                    std::process::exit(1);
                }
            }
            Ok(())
        }
        "resume" => {
            match ipc::request(&Request::Pause { secret: String::new(), minutes: 0 }) {
                Ok(Response::Verified { ok: true, .. }) => println!("Protection is on."),
                _ => {
                    eprintln!("Lockdot engine is not running.");
                    std::process::exit(1);
                }
            }
            Ok(())
        }
        "status" => {
            print_status();
            Ok(())
        }
        "prompt" => {
            let id: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            lock::run(id)
        }
        "quit" => settings::run(settings::After::Quit),
        "profile" => settings::run(settings::After::Profile),
        _ => {
            // If apps are frozen waiting for an unlock, show their lock screen too.
            if let Some(s) = ipc::status()
                && !s.waiting.is_empty() {
                    let _ = ipc::request(&Request::ShowWaiting);
                }
            settings::run(settings::After::Open)
        }
    };
    if let Err(e) = result {
        eprintln!("lockdot: {e}");
        std::process::exit(1);
    }
}
