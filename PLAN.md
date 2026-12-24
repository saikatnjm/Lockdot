# Plan

What is done, what is left, and how to carry on from another computer.
Last updated: 2026-12-24.

## Now: release v0.4.0

The version, changelog, guide and site are ready. Only the tag is missing.

1. Open [Actions](https://github.com/saikatnjm/Lockdot/actions) and check that **CI** passed on the newest commit, on every system.
   The first v0.4.0 build failed on Windows: an app frozen twice stayed frozen after the PIN. The fix is in this commit; only the Windows build can confirm it.
2. Check whether the [v0.4.0 release](https://github.com/saikatnjm/Lockdot/releases) is out already. If not, and CI is green:
   `git tag v0.4.0 && git push origin v0.4.0`
   (If it is a later day, change the date in `CHANGELOG.md` first.)
3. When the Release workflow ends, check that the release has the Linux `.deb` and `.tar.gz`, the Windows `.zip`, the macOS file and the checksums, and that the site's download buttons give 0.4.0.

## Check by hand

- **Windows:** lock an open app, minimise it, open it again. The PIN screen should come up then, not before.
- **macOS:** the PIN screen comes up right away (there is no cheap way yet to notice you going back to an app). Try locking Terminal.
- **Linux:** restart the computer; locked apps must ask from the first start. Lock the real Terminal with a command running: the command should carry on.

## Next

- After an update, the old engine keeps running until the next login. Decide: should Lockdot restart it by itself?
- Windows: the System section only has programs with a Start menu shortcut, so Windows Settings is missing. Programs run as administrator probably can't be locked; confirm it and say so in the guide.
- macOS: ask for the PIN when you go back to the app, as on Linux and Windows.
- Add the hidden-desktop GNOME test (lock while minimised, go back, close, go back again) to `tests/`. It has only run on one computer so far.
- The engine is busy for a few seconds after it starts (about 1.7 s of CPU in total), because it reads every running program many times. Read each one less often.

## Working on it

```bash
cargo build --workspace --features lockdot/headless
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
python3 tests/e2e.py target/debug/lockdotd
python3 tests/entry_points.py target/debug
python3 tests/ui_test.py target/debug
python3 tools/gen_site.py    # after changing tools/*.py; needs Python 3.12
```

Run `e2e.py` and `entry_points.py` one after the other: both use a test app named `fakeapp`, so together each engine freezes the other one's app and checks fail.

Every push to `main` that changes `site/` updates the website. Pushing a tag like `v0.4.0` builds and publishes a release.
