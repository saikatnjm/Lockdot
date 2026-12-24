<p align="center"><img src="site/assets/logo.svg" width="72" alt="Lockdot logo"></p>
<h1 align="center">Lockdot</h1>
<p align="center"><b>Lock any app on your computer, just like on your phone.</b></p>
<p align="center">
<a href="LICENSE"><img alt="License: GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue"></a>
<a href="https://github.com/saikatnjm/Lockdot/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/saikatnjm/Lockdot/actions/workflows/ci.yml/badge.svg"></a>
<a href="https://rustyard.store/apps/lockdot/"><img alt="Listed on Rustyard" src="https://rustyard.store/badge.svg"></a>
</p>

Lockdot is a free, open-source app locker for the desktop (Linux first, Windows and macOS also built). Pick the apps you want to protect. When someone opens one, Lockdot freezes it instantly and shows a full-screen lock screen. Unlock and the app continues; cancel and it is closed. It is 100% offline and very light: a tiny Rust engine plus a native Slint interface, no Electron.

Website: https://saikatnjm.github.io/Lockdot/

## Features

- Unlock with PIN, Android-style 3x3 pattern, password, fingerprint (fprintd on Linux), Windows Hello or Touch ID.
- Per-app unlock method: give any app its own PIN, pattern or password. Your main one still opens it too.
- Decoy screen (optional): a locked app first shows a fake "not responding" box. Press and hold its title to reach the lock screen.
- Re-lock when the app closes, after X minutes, or when the screen locks or the computer sleeps. Option to close the app instead of freezing it.
- Profiles: Personal, Work and Guest (Guest locks every app you chose in any profile, for lending your computer). Switch from the tray.
- Schedules: lock some apps only at certain times.
- Two sections, Other apps and System (Settings, Terminal, Files, software tools), each with Lock all / Unlock all.
- Turning a lock on locks the app at once, even if it is already open, and asks when you go back to it (on macOS, right away). Nothing is closed.
- Lock again: tray or `lockdot lock-all` (bind it to a keyboard shortcut) re-locks apps you unlocked.
- Wrong-attempt protection: after 5 wrong tries a waiting period that doubles each time, plus an optional intruder photo from the webcam (stays on your computer).
- Lock the locker: settings, pausing, switching to a less protective profile and turning protection off all need your PIN.
- Always on: closing the window or choosing Quit in the tray keeps your apps locked, and protection comes back after a restart, a shutdown or a killed engine (Linux with systemd, macOS).
- Protection health: clear on/off status. If the engine is killed, the next start warns "Protection stopped unexpectedly".
- Recovery code, shown once at setup, to reset a forgotten PIN.
- Local activity log: unlocks, failed attempts, relocks.
- No account, no cloud, no telemetry.

## Install

Download from [GitHub Releases](https://github.com/saikatnjm/Lockdot/releases/latest).

- **Linux (Ubuntu/Debian/Mint):** install the `.deb`.
- **Linux (any distro):** unpack the `.tar.gz` and run `./install.sh`. It installs to `~/.local/bin` and sets up autostart.
- **Windows:** unpack the `.zip` and run Lockdot.
- **macOS:** unpack the `.zip`. It is unsigned for now: right-click, then Open, the first time.

## First run

The setup wizard asks you to:

1. Choose how to unlock: PIN, pattern or password.
2. Save your recovery code. It is shown once.
3. Pick the apps to lock.

The engine then starts in the background and runs at every login.

## Usage

| Command | What it does |
|---|---|
| `lockdot` | Open the app and settings |
| `lockdot lock-all` | Lock unlocked apps again right now |
| `lockdot status` | Show whether protection is on |
| `lockdotd` | The engine (started for you) |
| `lockdot --version` | Show the version |

### Profiles and schedules

Switch between Personal, Work and Guest from the tray icon. Switching to a less protective profile needs your PIN. In Schedules, give an app times when it is locked, for example games on school nights.

## Optional root helper (Linux)

By default Lockdot needs no root. If you want strict, flash-free locking, the helper blocks a locked program before it starts (using fanotify) through a systemd service:

```
sudo lockdot-helper install
sudo lockdot-helper uninstall
```

## Limitations

Lockdot is a privacy lock, not a security boundary. Be aware:

- An administrator or root user, or anyone who can run commands as you, can stop it. The next start warns you.
- Locking a terminal locks its window. Commands already running inside it carry on.
- App data on disk is not encrypted. Use disk encryption for that.
- On GNOME Wayland, apps cannot force windows on top, so a frozen app's window may stay visible behind the lock screen, and GNOME may offer "Force quit" if you click it.
- The tray icon on GNOME needs the AppIndicator extension (on by default in Ubuntu).
- "Lock on minimize" is not possible on GNOME Wayland.
- Windows and macOS builds are newer and less tested than Linux, and have no tray or menu-bar icon yet.

See [SECURITY.md](SECURITY.md).

## Privacy

Everything stays on your computer. No account, no cloud, no telemetry. See [PRIVACY.md](PRIVACY.md).

## Building from source

Needs Rust 1.85 or newer. On most distros there are no other build dependencies.

```
cargo build --release
cargo test
```

## Project layout

- `crates/core` - shared logic
- `crates/daemon` - `lockdotd`, the engine
- `crates/ui` - `lockdot`, the app with the Slint interface
- `crates/helper` - `lockdot-helper`, the optional Linux root helper
- `site/` - the project website (GitHub Pages)

## Roadmap

- Tray / menu-bar icon on Windows and macOS
- Lock on minimize on X11 and Windows
- Signed Windows and macOS builds
- Flathub is not possible because the sandbox prevents controlling other apps

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).
Changes are listed in [CHANGELOG.md](CHANGELOG.md). Security issues: [SECURITY.md](SECURITY.md).

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).

## Support

If Lockdot is useful, give it a star on GitHub or [buy me a coffee](https://buymeacoffee.com/njmsaikat).
