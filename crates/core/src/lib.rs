//! Lockdot core: everything the background engine (`lockdotd`) and the
//! app (`lockdot`) share: config, app rules, secret hashing, schedules,
//! app discovery, the IPC protocol and the local activity log.

pub mod apps;
pub mod audit;
pub mod config;
pub mod ipc;
pub mod paths;
pub mod schedule;
pub mod secret;

pub const APP_NAME: &str = "Lockdot";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_URL: &str = "https://github.com/saikatnjm/Lockdot";
pub const SITE_URL: &str = "https://saikatnjm.github.io/Lockdot/";
pub const COFFEE_URL: &str = "https://buymeacoffee.com/njmsaikat";
pub const AUTHOR_URL: &str = "https://saikatroy.netlify.app/";

/// Author signature printed by `--version` and shown in About.
pub const SIGNATURE: &str = r#"
  ___      _ _         _
 / __| __ _(_) |____ _| |_
 \__ \/ _` | | / / _` |  _|
 |___/\__,_|_|_\_\__,_|\__|   made Lockdot

      .---.
     ( o o )   "I lock apps slowly,
   __/  -  \__   but I never forget."
  (  `-----'  )
   `-.,___,.-'   ~ the Lockdot sloth

  Portfolio : https://saikatroy.netlify.app/
  Coffee    : https://buymeacoffee.com/njmsaikat
  Source    : https://github.com/saikatnjm/Lockdot
"#;
