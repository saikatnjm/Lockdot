# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.0] - 2026-12-18

### Added
- Give any app its own PIN, pattern or password. Your main one still works.
- `lockdot resume` turns protection back on after a pause.
- Decoy screen (optional): locked apps first show a fake "not responding" box. Press and hold its title to unlock.
- Lime brand colours in the app, logo and tray icon (light and dark).

### Security
- Settings are written private (owner-only) from the first byte.
- Stronger PIN hashing: Argon2id at 19 MiB, 2 passes (OWASP minimum). Old hashes still work.

### Changed
- Smaller, lighter UI: software rendering only, no OpenGL stack.
- Keyboard works everywhere a PIN is asked (digits, Backspace, Enter, Escape).
- Password mode puts the cursor in the box right away.
- "System" theme follows the desktop again.
- Turning protection back on no longer asks for the PIN.

### Fixed
- Switching profile through the PIN gate could crash the app.
- A failed settings save could crash instead of showing a message.
- The fingerprint switch could not be turned back on once off.
- Fingerprint on the gate could not finish Quit, Pause or profile switch.
- Leaving Guest from the tray did nothing.
- The PIN gate opened by an action had no way back.
- Short taps on the pattern pad counted as wrong tries.
- Settings could overwrite a PIN reset made from a lock screen.
- Changing the PIN or recovery code now asks for the current PIN first.
- Long messages were cut off.
- Paths with spaces broke autostart and the lock-all shortcut.

## [0.1.0] - 2026-12-17

First release: Linux, Windows and macOS. PIN, pattern, password and
fingerprint unlock; relock rules; schedules; profiles; intruder photo;
wrong-try lockout; recovery code; activity log; lock-all shortcut; optional
Linux root helper.

[Unreleased]: https://github.com/saikatnjm/Lockdot/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/saikatnjm/Lockdot/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/saikatnjm/Lockdot/releases/tag/v0.1.0
