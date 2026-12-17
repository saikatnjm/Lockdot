//! Where Lockdot keeps its files. Everything is local to the user.

use std::path::PathBuf;

fn base(dir: Option<PathBuf>) -> PathBuf {
    dir.unwrap_or_else(std::env::temp_dir).join("lockdot")
}

/// Settings: `~/.config/lockdot` (Linux), `%APPDATA%\lockdot`, `~/Library/Application Support/lockdot`.
pub fn config_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("LOCKDOT_CONFIG_DIR") {
        return PathBuf::from(p);
    }
    base(dirs::config_dir())
}

/// Data (activity log, intruder photos, state).
pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("LOCKDOT_DATA_DIR") {
        return PathBuf::from(p);
    }
    base(dirs::data_local_dir())
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn audit_file() -> PathBuf {
    data_dir().join("activity.jsonl")
}

pub fn intruder_dir() -> PathBuf {
    data_dir().join("intruders")
}

/// Marker the engine writes on start and removes on a clean stop, so the
/// next start can warn the user if protection was killed.
pub fn running_marker() -> PathBuf {
    data_dir().join("engine.running")
}

/// Name of the local socket (Unix socket path or Windows named pipe name).
pub fn socket_name() -> String {
    if let Some(p) = std::env::var_os("LOCKDOT_SOCKET") {
        return p.to_string_lossy().into_owned();
    }
    #[cfg(unix)]
    {
        let dir = dirs::runtime_dir().unwrap_or_else(std::env::temp_dir);
        dir.join(format!("lockdot-{}.sock", user_tag()))
            .to_string_lossy()
            .into_owned()
    }
    #[cfg(windows)]
    {
        format!("lockdot-{}", user_tag())
    }
}

/// Socket of the optional Linux root helper.
pub const HELPER_SOCKET: &str = "/run/lockdot-helper.sock";

#[cfg(unix)]
pub fn uid() -> u32 {
    unsafe extern "C" {
        fn getuid() -> u32;
    }
    // SAFETY: getuid has no preconditions and never fails.
    unsafe { getuid() }
}

fn user_tag() -> String {
    #[cfg(unix)]
    {
        uid().to_string()
    }
    #[cfg(windows)]
    {
        std::env::var("USERNAME").unwrap_or_else(|_| "user".into())
    }
}

pub fn ensure_dirs() -> std::io::Result<()> {
    std::fs::create_dir_all(config_dir())?;
    std::fs::create_dir_all(data_dir())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(config_dir(), std::fs::Permissions::from_mode(0o700));
        let _ = std::fs::set_permissions(data_dir(), std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}
