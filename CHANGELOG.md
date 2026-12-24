# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.4.0] - 2026-12-24

### Added
- The app list has two sections: Other apps, and System for Settings, Terminal, Files, software tools and the like. Search looks in both.
- The status card has an Unlock button while a locked app is waiting for your PIN. Opening Lockdot no longer brings those lock screens up by itself.

### Changed
- Turning a lock on locks the app at once, even if it is already open, and asks for your PIN when you go back to it (on macOS, right away). Before, an open app stayed open until you closed it. The same goes for a schedule that starts, a profile switch and the end of a pause.
- Quit in the tray closes the window and the icon, and your apps stay locked. Open Lockdot to bring the icon back. To stop protection, use Turn protection off in Security (it needs your PIN).
- Turning protection off lasts until you log in again. It no longer switches off Start when I log in, which left apps unlocked after a restart. If Quit had switched it off for you, it is turned back on once.
- On Linux and macOS, an engine that is killed starts again by itself and locks your open apps.

### Fixed
- On Windows, changing a setting while a locked app was frozen could leave that app frozen even after the right PIN.
- Locking GNOME Terminal did not cover its open windows, because they belong to another program. They lock now, and commands running inside a locked terminal carry on.
- Apps written in Python or a similar language are recognised when started from a terminal too.
- At login on Linux the engine could start outside its service, so nothing restarted it if it stopped.
- "Unlocked right now" on the status card listed every open app. It now names only apps you locked and then opened, and stays short.
- The engine uses less CPU when many apps are open: it only keeps a close eye on the locked ones.
- Turning off one app's lock frees it even when it shares a lock screen with others.

## [0.3.2] - 2026-12-21

### Fixed
- On Windows, and on any busy computer, a locked app closed and reopened within a fraction of a second could skip the PIN: the engine saw both in the same check. It now counts that as a new start.
- A locked app always asks for the PIN when it starts, however it is started. Before, reopening it within two seconds of closing a copy that was open when the lock was turned on (or one unlocked with the PIN) skipped the PIN, as with `code .` right after closing VS Code. An app starting just as a setting was saved, or handed off to by a program after a few seconds, also got through.
- A closed app whose process wasn't cleaned up yet no longer counts as still running, so relock on exit works for it.
- Copy code works on every desktop, recovery codes can be selected, and versions, errors, notes and activity details can be copied.
- A settings file that can't be read is kept and backed up instead of being reset.
- Layout fits narrow windows; intruder photos work without ffmpeg; failures of links, the keyboard shortcut, start at login, starting protection and strict mode are shown instead of ignored.
- Opening Lockdot, or turning a lock on, starts protection again if it had been quit, so the top-bar icon comes back and new locks take effect at once.
- Updating from inside the app now also updates the app icon, so a new logo reaches the dock.

## [0.3.1] - 2026-12-18

### Added
- A wrong PIN, pattern or password shakes the entry, like a phone.
- The shield on the status card gives a small bounce when you lock something.
- Placeholder rows show while your apps are found, instead of blank text.
- Tabs fade in when you switch.
- About has "How Lockdot protects you" in plain words, plus links to a full feature guide and an "Under the hood" page with the technical details.
- A one-line explanation of profiles under the profile chips.
- Turning a lock on or off (one app or a whole list) now shows in Activity.

### Changed
- New icon: the dot grid now has a keyhole in the middle, everywhere (app, top bar, desktop, macOS, website).

### Fixed
- With the Lockdot window open, the tray's Quit and Leave Guest did nothing but show the window. They now work.
- Test runs no longer leave background engines behind.
- The tray item "Lock all apps now" is now "Lock again now": it re-locks apps you unlocked, it doesn't lock every app.

## [0.3.0] - 2026-12-18

### Added
- Check for updates in About: see what's new, then update only if you want to. Go back to any earlier version from All versions. Downloads are checked against GitHub's SHA-256 before anything changes.
- The app list is split into Locked and Not locked sections, each with Lock all / Unlock all (only the apps shown when you search).
- Small animations: a lock badge pops onto an app when you lock it, and the lock screen shows an "unlocked" moment.

### Fixed
- Opening Lockdot again brings the open window forward instead of opening a second one.
- The dock and taskbar now show Lockdot's own icon (Linux app ID, macOS app icon).
- Website, Source code and Report a problem in About now open.
- "Lock all now" did nothing visible when no locked app was open. It is now "Lock again", shows only when a locked app is open and unlocked, and names what it locked.
- The close button on sheets now has a screen-reader label.
- The search box text was hard to read when the desktop uses dark mode.
- "System" theme now follows the desktop's dark or light setting reliably.

### Removed
- The ASCII signature block in About (it stays in the terminal output only).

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

[Unreleased]: https://github.com/saikatnjm/Lockdot/compare/v0.4.0...HEAD
[0.4.0]: https://github.com/saikatnjm/Lockdot/compare/v0.3.2...v0.4.0
[0.3.2]: https://github.com/saikatnjm/Lockdot/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/saikatnjm/Lockdot/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/saikatnjm/Lockdot/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/saikatnjm/Lockdot/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/saikatnjm/Lockdot/releases/tag/v0.1.0
