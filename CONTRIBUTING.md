# Contributing

Thanks for helping! Lockdot aims to stay small, fast and easy to use.

- Build: `cargo build`
- Unit tests: `cargo test --workspace`
- Lint: `cargo clippy --workspace -- -D warnings`
- Engine end-to-end test (Linux, Windows, macOS; no windows appear):
  `python3 tests/e2e.py target/debug/lockdotd`
- UI test (Linux; the real app, rendered off-screen and driven by scripts):
  `cargo build --workspace --features lockdot/headless` then
  `python3 tests/ui_test.py target/debug` (screenshots land in `$UI_SHOTS`)

Both end-to-end tests use a throw-away config and never touch your real
settings, autostart or running engine (`LOCKDOT_SANDBOX=1`).
- Layout: `crates/core` (shared logic), `crates/daemon` (engine), `crates/ui` (Slint app), `crates/helper` (Linux root helper).

Guidelines:

- Keep it light: avoid new dependencies unless they clearly earn their place. No network code, no telemetry.
- Keep the UI simple for non-technical users.
- No emoji in the UI (some Linux systems show boxes). Use icons.
- Add a test for logic you change in `crates/core`.
- Open an issue before a big change. Small fixes can go straight to a pull request.

By contributing you agree your work is licensed under GPL-3.0-or-later.
