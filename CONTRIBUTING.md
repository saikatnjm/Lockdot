# Contributing

Thanks for helping! Lockdot aims to stay small, fast and easy to use.

- Build: `cargo build`
- Test: `cargo test`
- Layout: `crates/core` (shared logic), `crates/daemon` (engine), `crates/ui` (Slint app), `crates/helper` (Linux root helper).

Guidelines:

- Keep it light: avoid new dependencies unless they clearly earn their place. No network code, no telemetry.
- Keep the UI simple for non-technical users.
- No emoji in the UI (some Linux systems show boxes). Use icons.
- Add a test for logic you change in `crates/core`.
- Open an issue before a big change. Small fixes can go straight to a pull request.

By contributing you agree your work is licensed under GPL-3.0-or-later.
