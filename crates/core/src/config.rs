//! User settings, stored as TOML in the config dir (readable only by the user).

use crate::apps::Matcher;
use crate::schedule::Schedule;
use crate::secret::LockType;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Relock {
    /// Lock again when every window/process of the app has closed.
    pub on_app_exit: bool,
    /// Lock again this many minutes after unlocking (0 = never).
    pub after_minutes: u32,
    /// Lock again when the screen locks or the computer sleeps.
    pub on_screen_lock: bool,
    /// When re-locking an app that is still open: close it instead of freezing it.
    pub close_on_relock: bool,
}

impl Default for Relock {
    fn default() -> Self {
        Self { on_app_exit: true, after_minutes: 0, on_screen_lock: true, close_on_relock: false }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Security {
    /// Wrong tries before a waiting period starts.
    pub max_attempts: u32,
    /// First waiting period in seconds; doubles each time (capped at 15 min).
    pub lockout_seconds: u32,
    /// Take a webcam photo after wrong tries (stays on this computer).
    pub intruder_photo: bool,
    /// Ask for the PIN before opening Lockdot settings or quitting.
    pub protect_settings: bool,
    /// Use fingerprint / Windows Hello / Touch ID when available.
    pub biometrics: bool,
    /// Show a fake "not responding" box first; press and hold its title to unlock.
    pub decoy: bool,
}

impl Default for Security {
    fn default() -> Self {
        Self { max_attempts: 5, lockout_seconds: 30, intruder_photo: false, protect_settings: true, biometrics: true, decoy: false }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub name: String,
    /// Icon key used by the UI: "home", "work", "guest", "star".
    #[serde(default = "default_icon")]
    pub icon: String,
    /// Guest-style profile: lock every app Lockdot knows about.
    #[serde(default)]
    pub lock_everything: bool,
    /// App ids locked in this profile.
    #[serde(default)]
    pub apps: Vec<String>,
}

fn default_icon() -> String {
    "star".into()
}

/// An app Lockdot knows how to recognise, plus its own rules.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppRule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub matcher: Matcher,
    /// Only lock inside this time window (None = always).
    #[serde(default)]
    pub schedule: Option<Schedule>,
    /// Per-app override of the relock timer in minutes.
    #[serde(default)]
    pub relock_minutes: Option<u32>,
    /// Its own PIN/pattern/password (the main secret works too).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock: Option<AppLock>,
}

/// An app's own unlock method.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppLock {
    pub lock_type: LockType,
    pub secret_hash: String,
    #[serde(default)]
    pub pin_length: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub lock_type: LockType,
    pub secret_hash: Option<String>,
    pub recovery_hash: Option<String>,
    /// PIN length, so the lock screen can unlock as soon as the last digit is typed.
    pub pin_length: u32,
    pub theme: Theme,
    pub start_on_login: bool,
    pub active_profile: String,
    pub relock: Relock,
    pub security: Security,
    pub profiles: Vec<Profile>,
    pub apps: Vec<AppRule>,
}

/// 2: quitting no longer turns "start when I log in" off (see the app's
/// `upgrade_settings`, which turns it back on once).
pub const CONFIG_VERSION: u32 = 2;

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            lock_type: LockType::Pin,
            secret_hash: None,
            recovery_hash: None,
            pin_length: 0,
            theme: Theme::System,
            start_on_login: true,
            active_profile: "Personal".into(),
            relock: Relock::default(),
            security: Security::default(),
            profiles: vec![
                Profile { name: "Personal".into(), icon: "home".into(), lock_everything: false, apps: vec![] },
                Profile { name: "Work".into(), icon: "work".into(), lock_everything: false, apps: vec![] },
                Profile { name: "Guest".into(), icon: "guest".into(), lock_everything: true, apps: vec![] },
            ],
            apps: vec![],
        }
    }
}

impl Config {
    /// The config on disk: `Ok(None)` if there is no file yet, `Err` if a file
    /// exists but can't be read or parsed.
    fn read_disk() -> Result<Option<Config>, String> {
        let path = crate::paths::config_file();
        let s = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Couldn't read your settings file {}: {e}", path.display())),
        };
        match toml::from_str::<Config>(&s) {
            Ok(mut c) => {
                c.fix_up();
                Ok(Some(c))
            }
            Err(e) => {
                // One backup per distinct broken file, so a later failure never
                // overwrites the copy of an earlier one.
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                s.hash(&mut h);
                let backup = path.with_extension(format!("broken-{:08x}.toml", h.finish() as u32));
                if !backup.exists() {
                    let _ = std::fs::copy(&path, &backup);
                }
                let why = e.to_string();
                let why = why.lines().next().unwrap_or("unreadable");
                Err(format!("Your settings file is damaged ({why}). A copy is at {}", backup.display()))
            }
        }
    }

    /// Defaults if the file is missing or unusable. An unusable file is left
    /// alone: `save()` refuses to overwrite it (see `load_problem`).
    pub fn load() -> Config {
        match Self::read_disk() {
            Ok(c) => c.unwrap_or_default(),
            Err(e) => {
                log::error!("{e}");
                Config::default()
            }
        }
    }

    /// Why the settings file on disk can't be used, if it exists but is unreadable.
    pub fn load_problem() -> Option<String> {
        Self::read_disk().err()
    }

    /// Atomic save with owner-only permissions.
    /// Never replaces a settings file that exists but can't be read: that would
    /// wipe the user's PIN, locked apps and profiles.
    pub fn save(&self) -> std::io::Result<()> {
        if let Err(e) = Self::read_disk() {
            return Err(std::io::Error::other(format!(
                "{e}. Lockdot won't overwrite it. Fix the file, or delete it to start over."
            )));
        }
        crate::paths::ensure_dirs()?;
        let path = crate::paths::config_file();
        let tmp = path.with_extension("toml.tmp");
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        // Private from the first byte (never briefly readable by others).
        let _ = std::fs::remove_file(&tmp);
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        {
            use std::io::Write;
            let mut f = opts.open(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
        }
        std::fs::rename(tmp, path)
    }

    fn fix_up(&mut self) {
        if self.profiles.is_empty() {
            self.profiles = Config::default().profiles;
        }
        if !self.profiles.iter().any(|p| p.name == self.active_profile) {
            self.active_profile = self.profiles[0].name.clone();
        }
    }

    pub fn is_set_up(&self) -> bool {
        self.secret_hash.is_some()
    }

    pub fn profile(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.name == self.active_profile)
            .unwrap_or(&self.profiles[0])
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        let name = self.active_profile.clone();
        let idx = self.profiles.iter().position(|p| p.name == name).unwrap_or(0);
        &mut self.profiles[idx]
    }

    pub fn app(&self, id: &str) -> Option<&AppRule> {
        self.apps.iter().find(|a| a.id == id)
    }

    /// Apps locked by the active profile (ignoring schedules).
    pub fn locked_apps(&self) -> Vec<&AppRule> {
        let p = self.profile();
        if p.lock_everything {
            // Every app selected in any profile.
            let mut ids: Vec<&String> = self.profiles.iter().flat_map(|p| p.apps.iter()).collect();
            ids.sort();
            ids.dedup();
            ids.into_iter().filter_map(|id| self.app(id)).collect()
        } else {
            p.apps.iter().filter_map(|id| self.app(id)).collect()
        }
    }

    /// Apps that must be locked right now (schedules applied).
    pub fn locked_now(&self) -> Vec<&AppRule> {
        self.locked_apps()
            .into_iter()
            .filter(|a| a.schedule.as_ref().is_none_or(|s| s.active_now()))
            .collect()
    }

    pub fn is_app_locked_in_profile(&self, id: &str) -> bool {
        let p = self.profile();
        p.lock_everything && self.profiles.iter().any(|q| q.apps.iter().any(|a| a == id))
            || p.apps.iter().any(|a| a == id)
    }

    /// Lock or unlock an app in the active profile, remembering its rule.
    pub fn set_app_locked(&mut self, rule: AppRule, locked: bool) {
        let id = rule.id.clone();
        if let Some(existing) = self.apps.iter_mut().find(|a| a.id == id) {
            // Keep user rules (schedule, relock) but refresh how we recognise it.
            existing.name = rule.name;
            existing.icon = rule.icon;
            existing.matcher = rule.matcher;
        } else {
            self.apps.push(rule);
        }
        if self.profile().lock_everything {
            // In a lock-everything profile: locking adds the app to the first
            // normal profile, unlocking removes it from every profile.
            if locked {
                if let Some(first) = self.profiles.iter_mut().find(|p| !p.lock_everything) {
                    toggle(&mut first.apps, &id, true);
                }
            } else {
                for p in self.profiles.iter_mut() {
                    toggle(&mut p.apps, &id, false);
                }
            }
        } else {
            toggle(&mut self.profile_mut().apps, &id, locked);
        }
    }
}

fn toggle(list: &mut Vec<String>, id: &str, on: bool) {
    let has = list.iter().any(|a| a == id);
    if on && !has {
        list.push(id.to_string());
    } else if !on && has {
        list.retain(|a| a != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The only test that touches the config file, so setting the env var is safe.
    #[test]
    fn unreadable_file_is_never_overwritten() {
        let dir = std::env::temp_dir().join(format!("lockdot-cfg-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        unsafe { std::env::set_var("LOCKDOT_CONFIG_DIR", &dir) };
        let path = crate::paths::config_file();

        // No file yet: defaults, and saving works.
        assert!(Config::load_problem().is_none());
        let good = Config { secret_hash: Some("hash".into()), ..Default::default() };
        good.save().unwrap();
        assert!(Config::load().is_set_up());

        // Damaged file: defaults in memory, but the file and a backup stay put.
        std::fs::write(&path, "secret_hash = [oops").unwrap();
        assert!(!Config::load().is_set_up());
        assert!(Config::load_problem().unwrap().contains("damaged"));
        assert!(Config::default().save().is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "secret_hash = [oops");
        let backups = || std::fs::read_dir(&dir).unwrap().flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("broken-")).count();
        assert_eq!(backups(), 1);
        Config::load();
        assert_eq!(backups(), 1, "same broken file: no extra backup");

        // Unreadable file (a directory in its place stands in for EACCES/EIO).
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(Config::load_problem().unwrap().contains("Couldn't read"));
        assert!(Config::default().save().is_err());
        assert!(path.is_dir());

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn rule(id: &str) -> AppRule {
        AppRule { id: id.into(), name: id.into(), icon: None, matcher: Matcher::default(), schedule: None, relock_minutes: None, lock: None }
    }

    #[test]
    fn profiles_and_guest() {
        let mut c = Config::default();
        c.set_app_locked(rule("a"), true);
        c.active_profile = "Work".into();
        c.set_app_locked(rule("b"), true);
        assert_eq!(c.locked_apps().len(), 1);
        c.active_profile = "Guest".into();
        assert_eq!(c.locked_apps().len(), 2);
        let text = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.apps.len(), 2);
    }
}
