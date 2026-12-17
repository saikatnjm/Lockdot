//! lockdot-helper — optional root helper for Lockdot on Linux ("strict mode").
//!
//! It asks the kernel (fanotify) to pause any start of a locked program
//! *before* it runs, asks that user's Lockdot engine for an unlock, then
//! lets the start continue (unlocked) or refuses it (cancelled).
//!
//!   sudo lockdot-helper install     install and start the system service
//!   sudo lockdot-helper uninstall   stop and remove it
//!   lockdot-helper status           is it running?
//!   lockdot-helper run              (used by systemd)

#[cfg(target_os = "linux")]
mod linux;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(target_os = "linux")]
    {
        let code = linux::main(&args);
        std::process::exit(code);
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = args;
        eprintln!("lockdot-helper is only needed on Linux.");
    }
}
