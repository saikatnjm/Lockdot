#!/usr/bin/env python3
"""Headless UI test: drives the real Lockdot app off-screen.

Needs a build with `--features lockdot/headless`. Every scenario gets its own
throw-away config, engine and socket (LOCKDOT_SANDBOX=1: nothing on the real
system is touched). Screenshots go to $UI_SHOTS (default: a temp folder).

usage: tests/ui_test.py <target/debug>
"""
import json, os, shutil, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from e2e import rpc, build_fake_app, App, wait_for  # noqa: E402

BIN = os.path.abspath(sys.argv[1])
VERSION = next(l.split('"')[1] for l in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "Cargo.toml"))
               if l.startswith("version"))
UI = os.path.join(BIN, "lockdot")
ENGINE = os.path.join(BIN, "lockdotd")
SHOTS = os.environ.get("UI_SHOTS") or tempfile.mkdtemp(prefix="lockdot-shots-")
os.makedirs(SHOTS, exist_ok=True)

CONFIG = '''version = 1
lock_type = "{lock_type}"
secret_hash = "{hash}"
recovery_hash = "{rhash}"
pin_length = {pin_length}
active_profile = "Personal"
start_on_login = true

[relock]
on_app_exit = true
after_minutes = 0
on_screen_lock = false
close_on_relock = false

[security]
max_attempts = 3
lockout_seconds = 5
intruder_photo = false
protect_settings = true
biometrics = false

[[profiles]]
name = "Personal"
icon = "home"
apps = ["fakeapp"]

[[profiles]]
name = "Guest"
icon = "guest"
lock_everything = true

[[apps]]
id = "fakeapp"
name = "Fake App"
[apps.matcher]
exe_paths = ["{fake}"]
'''

class Sandbox:
    def __init__(self, name):
        self.name = name
        self.tmp = tempfile.mkdtemp(prefix=f"lockdot-ui-{name}-")
        self.env = dict(os.environ,
                        LOCKDOT_SANDBOX="1", LOCKDOT_NO_TRAY="1",
                        LOCKDOT_CONFIG_DIR=os.path.join(self.tmp, "cfg"),
                        LOCKDOT_DATA_DIR=os.path.join(self.tmp, "data"),
                        LOCKDOT_SOCKET=os.path.join(self.tmp, "e.sock"),
                        LOCKDOT_HEADLESS=os.path.join(SHOTS, name))
        os.makedirs(self.env["LOCKDOT_CONFIG_DIR"])
        # Links go to a fake opener that records them (the real path runs, no browser opens).
        self.opened = os.path.join(self.tmp, "opened.txt")
        self.env["LOCKDOT_OPENER"] = self.script("opener.sh", f'#!/bin/sh\necho "$1" >> "{self.opened}"\n', executable=True)
        # Login items go to a throw-away folder (the real code writes them).
        self.autostart = os.path.join(self.tmp, "autostart", "lockdotd.desktop")
        self.env["LOCKDOT_AUTOSTART_DIR"] = os.path.dirname(self.autostart)
        self.engine = None

    def configure(self, lock_type="pin", secret="2468", fake=""):
        h = subprocess.check_output([ENGINE, "hash", secret], env=self.env, text=True).strip()
        rh = subprocess.check_output([ENGINE, "hash", "AAAA-BBBB-CCCC-DDDD"], env=self.env, text=True).strip()
        with open(os.path.join(self.env["LOCKDOT_CONFIG_DIR"], "config.toml"), "w") as f:
            f.write(CONFIG.format(lock_type=lock_type, hash=h, rhash=rh, fake=fake,
                                  pin_length=len(secret) if lock_type == "pin" else 0))

    def start_engine(self):
        self.engine = subprocess.Popen([ENGINE], env=self.env, stderr=open(os.path.join(self.tmp, "engine.log"), "w"))
        assert wait_for(lambda: rpc(self.env["LOCKDOT_SOCKET"], {"t": "status"}, 1) is not None, 10), "engine did not start"

    def script(self, name, text, executable=False):
        p = os.path.join(self.tmp, name)
        with open(p, "w") as f:
            f.write(text)
        if executable:
            os.chmod(p, 0o755)
        return p

    def opened_links(self):
        return open(self.opened).read().split() if os.path.exists(self.opened) else []

    def run_ui(self, script, args=(), timeout=120):
        env = dict(self.env, LOCKDOT_SCRIPT=self.script("s.txt", script))
        r = subprocess.run([UI, *args], env=env, capture_output=True, text=True, timeout=timeout)
        out = "\n".join(l for l in r.stdout.splitlines() if l.startswith(("ok", "FAIL", "--", "RESULT")))
        return r.returncode, out

    def status(self):
        return rpc(self.env["LOCKDOT_SOCKET"], {"t": "status"}, 2)

    def close(self):
        rpc(self.env["LOCKDOT_SOCKET"], {"t": "quit", "secret": "2468"}, 2)
        for p in [self.engine]:
            if p and p.poll() is None:
                try:
                    p.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    p.kill()
        subprocess.run(["pkill", "-f", self.tmp], stderr=subprocess.DEVNULL)
        # Engines the app itself started (setup, restarts) don't carry the path
        # on their command line: find them by their environment.
        for pid in os.listdir("/proc"):
            if pid.isdigit():
                try:
                    env = open(f"/proc/{pid}/environ", "rb").read()
                except OSError:
                    continue
                if f"LOCKDOT_DATA_DIR={self.tmp}".encode() in env:
                    try:
                        os.kill(int(pid), 15)
                    except OSError:
                        pass
        shutil.rmtree(self.tmp, ignore_errors=True)

results = []
def check(name, ok, detail=""):
    results.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name, flush=True)
    if not ok and detail:
        print("     " + detail.replace("\n", "\n     "))

# Pattern pad points (dot centres at 42/132/222).
L_SHAPE = "42,42 42,132 42,222 132,222"
SHORT = "42,42 132,42"

def scenario_setup_pin():
    sb = Sandbox("setup-pin")
    try:
        code, out = sb.run_ui("""
shot 01-welcome
expect Welcome to Lockdot
tap Get started
expect How do you want to unlock?
shot 02-choose
tap PIN
expect Create a PIN
type 13
key Backspace
type 357
key Return
expect Confirm
shot 03-confirm
type 9999
expect That didn't match. Try again.
type 1357
wait 300
expect Save your recovery code
shot 04-recovery
tap Copy code
expect Copied
clipboard XXXX-XXXX-XXXX-XXXX
tap I saved it somewhere safe
tap Continue
expect Pick apps to lock
wait 800
shot 05-pick
tap Skip for now
wait 500
expect You're protected
shot 06-done
tap Open Lockdot
wait 1500
expect Apps
shot 07-main
tap Security
wait 300
shot 08-security
scroll 230 500 -3000
wait 300
tap Dark
wait 300
shot 09-dark
tap System
tap Activity
wait 300
shot 10-activity
tap About
wait 300
shot 11-about
expect Your PIN is never saved
tap Under the hood
wait 200
expect Opening in your browser
scroll 230 500 -3000
wait 300
shot 12-about-links
tap How Lockdot works
tap Website
wait 200
expect Opening in your browser
tap Source code
tap Report a problem
wait 300
tap Buy me a coffee
wait 200
expect Opening in your browser
""")
        check("first-run setup with PIN, keyboard, wrong confirm, recovery, finish", code == 0, out)
        entry = open(sb.autostart).read() if os.path.exists(sb.autostart) else ""
        check("setup adds the login item that starts the engine", "Exec=" in entry and "lockdotd" in entry
              and "Hidden=true" not in entry, entry)
        links = sb.opened_links()
        check("About links reach the opener", len(links) == 6 and any("under-the-hood" in l for l in links)
              and any("buymeacoffee" in l for l in links), str(links))
        cfg = open(os.path.join(sb.env["LOCKDOT_CONFIG_DIR"], "config.toml")).read()
        check("setup saved a PIN hash and recovery hash", "secret_hash" in cfg and "recovery_hash" in cfg and "pin_length = 4" in cfg, cfg[:300])
        check("setup started the engine", sb.status() is not None)
    finally:
        sb.close()

def scenario_setup_pattern_password():
    sb = Sandbox("setup-pattern")
    try:
        code, out = sb.run_ui(f"""
tap Get started
tap Pattern
expect Draw a pattern
dragin Pattern pad; {SHORT}
expect Connect at least 4 dots
dragin Pattern pad; {L_SHAPE}
expect Draw the same pattern again
shot 01-confirm
dragin Pattern pad; {L_SHAPE}
wait 300
expect Save your recovery code
""")
        check("setup with pattern (too short, then confirm)", code == 0, out)
    finally:
        sb.close()
    sb = Sandbox("setup-password")
    try:
        code, out = sb.run_ui("""
tap Get started
tap Password
expect Create a password
type ab
key Return
expect Password must be at least 4 characters
type correct horse
key Return
expect Type the same password again
type correct horse
key Return
wait 300
expect Save your recovery code
""")
        check("setup with password (Enter key, too short, confirm)", code == 0, out)
    finally:
        sb.close()

def scenario_gate_and_settings():
    sb = Sandbox("gate")
    sb.configure()
    sb.start_engine()
    try:
        code, out = sb.run_ui("""
expect Lockdot is locked
shot 01-gate
absent Back
type 12
key Return
expect Enter at least 4 digits
key Backspace
key Backspace
type 1111
wait 200
expect Wrong. 2 tries left
shot 02-wrong
type 2468
wait 600
expect Apps
tap Security
wait 300
tap Change
expect New unlock method
tap Cancel
tap New code
expect Your new recovery code
tap Done
scroll 230 500 -600
wait 200
tap 15 min
wait 500
expect Paused for 15 more min
shot 03-paused
""")
        check("PIN gate: short PIN ignored, wrong count, unlock, change, new code, pause", code == 0, out)
        st = sb.status() or {}
        check("engine is paused after Pause", st.get("paused_secs", 0) > 0, json.dumps(st))
    finally:
        sb.close()

def scenario_gate_actions_need_pin():
    sb = Sandbox("gate-actions")
    sb.configure()
    # "Ask for PIN to open Lockdot" off: actions must still ask.
    p = os.path.join(sb.env["LOCKDOT_CONFIG_DIR"], "config.toml")
    text = open(p).read().replace("protect_settings = true", "protect_settings = false")
    with open(p, "w") as f:
        f.write(text)
    sb.start_engine()
    try:
        code, out = sb.run_ui("""
wait 500
shot 01-start
expect Apps
tap Security
wait 300
tap Change
expect Enter your current PIN to change it
expect Back
key Escape
wait 300
expect Apps
tap New code
expect Enter your PIN to make a new recovery code
type 2468
wait 500
expect Your new recovery code
tap Copy
expect Copied
clipboard XXXX-XXXX-XXXX-XXXX
tap Done
""")
        check("with PIN gate off: changing PIN or recovery code still asks; Escape goes back", code == 0, out)
    finally:
        sb.close()

def scenario_lock_screen(fake):
    for kind, secret, steps in [
        ("pin", "2468", "type 0000\nwait 120\nshot 02a-shake\nwait 480\nexpect Wrong PIN. 2 tries left\nshot 02-wrong\ntype 2468\nwait 400"),
        ("pattern", "1-4-7-8", f"dragin Pattern pad; 42,42 132,42\nexpect Connect at least 4 dots\ndragin Pattern pad; {L_SHAPE}\nwait 400"),
        ("password", "open sesame", "type open sesame\nkey Return\nwait 400"),
    ]:
        sb = Sandbox(f"lock-{kind}")
        sb.configure(lock_type=kind, secret=secret, fake=fake)
        sb.env["LOCKDOT_PROMPT_SCRIPT"] = sb.script("p.txt", f"wait 500\nshot 01-lock\nexpect Fake App\n{steps}\n")
        sb.start_engine()
        try:
            app = App(fake, sb.tmp)
            frozen = wait_for(app.frozen, 5)
            ran = wait_for(app.running, 25)
            check(f"lock screen ({kind}): app frozen, then unlocked from the lock screen", frozen and ran,
                  open(os.path.join(sb.tmp, "engine.log")).read()[-800:])
            if kind == "pin" and ran:
                # The status card names the unlocked app; its button locks it again.
                code, out = sb.run_ui(f"""
type {secret}
wait 1500
expect Lock them now
shot 03-unlocked-card
tap Lock them now
wait 1500
absent Lock them now
shot 04-locked-again
""")
                check("status card: lists the unlocked app, Lock them now freezes it again",
                      code == 0 and wait_for(app.frozen, 5), out)
            app.kill()
        finally:
            sb.close()

def scenario_decoy(fake):
    for name, steps, want_run in [
        # The decoy hides the PIN pad; digits typed behind it do nothing; hold the title to reveal.
        ("reveal", "expect Decoy title\nshot 01-decoy\ntype 2468\nwait 400\nexpect Decoy title\n"
                   "press Decoy title\nwait 1500\nrelease\nwait 300\nabsent Decoy title\nshot 02-revealed\ntype 2468\nwait 400", True),
        # "Close app" works like Cancel: a just-started app is closed.
        ("close", "expect Decoy title\ntap Close app\nwait 400", False),
    ]:
        sb = Sandbox(f"decoy-{name}")
        sb.configure(fake=fake)
        path = os.path.join(sb.env["LOCKDOT_CONFIG_DIR"], "config.toml")
        cfg = open(path).read().replace("biometrics = false", "biometrics = false\ndecoy = true")
        open(path, "w").write(cfg)
        sb.env["LOCKDOT_PROMPT_SCRIPT"] = sb.script("p.txt", f"wait 500\n{steps}\n")
        sb.start_engine()
        try:
            app = App(fake, sb.tmp)
            frozen = wait_for(app.frozen, 5)
            if want_run:
                ok = frozen and wait_for(app.running, 25)
                check("decoy: hides the lock, digits ignored, hold title reveals it", ok, open(os.path.join(sb.tmp, "engine.log")).read()[-600:])
            else:
                ok = frozen and wait_for(lambda: not app.alive(), 25)
                check("decoy: Close app closes a just-started app", ok, open(os.path.join(sb.tmp, "engine.log")).read()[-600:])
            app.kill()
        finally:
            sb.close()

def scenario_loading():
    sb = Sandbox("loading")
    sb.configure()
    sb.start_engine()
    sb.env["LOCKDOT_TEST_SLOW_APPS"] = "1"
    try:
        code, out = sb.run_ui("""
expect Lockdot is locked
type 2468
wait 400
expect Finding your apps…
absent LOCKED · 1
shot 01-placeholder
wait 2600
expect LOCKED · 1
absent Finding your apps…
""")
        check("placeholder rows while apps load, then the list", code == 0, out)
    finally:
        sb.close()

def scenario_app_own_lock():
    sb = Sandbox("own-lock")
    sb.configure()
    sb.start_engine()
    try:
        code, out = sb.run_ui("""
expect Lockdot is locked
type 2468
wait 600
expect Apps
expect LOCKED · 1
shot 00-list
tap Fake App
wait 300
expect Own unlock method
expect Uses your main unlock method
shot 01-detail
tap Set
wait 200
expect Unlock method for Fake App
tap PIN
wait 200
type 1357
key Return
wait 300
type 1357
key Return
wait 600
expect Fake App now has its own PIN
shot 02-own-pin
tap Unlock all
wait 400
expect Unlocked 1 app
expect Lock all
absent Unlock all
shot 03-unlock-all
""")
        check("app detail: set its own PIN", code == 0, out)
        cfg = open(os.path.join(sb.env["LOCKDOT_CONFIG_DIR"], "config.toml")).read()
        check("own PIN saved in config", "[apps.lock]" in cfg and 'lock_type = "pin"' in cfg.split("[apps.lock]")[-1], cfg[-400:])
        act = open(os.path.join(sb.env["LOCKDOT_DATA_DIR"], "activity.jsonl")).read()
        check("Unlock all is written to Activity", '"lock-off"' in act and "1 app at once" in act, act[-300:])
        check("Unlock all cleared the Personal list", 'name = "Personal"\nicon = "home"\nlock_everything = false\napps = []' in cfg, cfg[:600])
    finally:
        sb.close()

def scenario_updates():
    sb = Sandbox("updates")
    sb.configure()
    sb.start_engine()
    upd = os.path.join(sb.tmp, "install")
    os.makedirs(upd, exist_ok=True)
    sb.env["LOCKDOT_UPDATE_DIR"] = upd
    try:
        # The sandbox offers the next minor version above the workspace's.
        import re
        cur = re.search(r'^version = "(\d+)\.(\d+)', open(os.path.join(os.path.dirname(__file__), "..", "Cargo.toml")).read(), re.M)
        nxt = f"{cur.group(1)}.{int(cur.group(2)) + 1}.0"
        code, out = sb.run_ui("""
expect Lockdot is locked
type 2468
wait 600
tap About
wait 300
scroll 230 500 -600
wait 300
tap Check now
wait 800
expect Update now
expect What's new
shot 01-available
tap Update now
wait 800
expect Lockdot NEXT installed
tap All versions
wait 300
expect Go back
shot 02-versions
tap Go back
wait 800
expect Lockdot 0.1.0 installed
""".replace("NEXT", nxt))
        check("updates: check, install newer, go back to older", code == 0, out)
        got = open(os.path.join(upd, "installed-version")).read() if os.path.exists(os.path.join(upd, "installed-version")) else ""
        check("rollback installed the older version", got == "0.1.0", got)
    finally:
        sb.close()

def scenario_single_window():
    sb = Sandbox("single")
    sb.configure()
    sb.start_engine()
    try:
        env = dict(sb.env, LOCKDOT_SCRIPT=sb.script("first.txt", "expect Lockdot is locked\nwait 6000\n"))
        first = subprocess.Popen([UI], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        port = os.path.join(sb.env["LOCKDOT_DATA_DIR"], "ui.port")
        for _ in range(50):
            if os.path.exists(port):
                break
            time.sleep(0.1)
        t0 = time.time()
        env2 = dict(sb.env, LOCKDOT_SCRIPT=sb.script("second.txt", "wait 3000\n"))
        r = subprocess.run([UI], env=env2, capture_output=True, text=True, timeout=30)
        quick = time.time() - t0 < 2.5
        check("opening Lockdot again reuses the open window", r.returncode == 0 and quick and first.poll() is None,
              f"code={r.returncode} quick={quick} first_alive={first.poll() is None}")
        first.wait(timeout=30)
        check("window closed: the port file is removed", not os.path.exists(port))
    finally:
        sb.close()

def scenario_tray_quit_with_window_open():
    sb = Sandbox("tray-quit")
    sb.configure()
    sb.start_engine()
    try:
        env = dict(sb.env, LOCKDOT_SCRIPT=sb.script("first.txt",
            "expect Lockdot is locked\ntype 2468\nwait 1200\nexpect Apps\nwait 6000\n"))
        first = subprocess.Popen([UI], env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        port = os.path.join(sb.env["LOCKDOT_DATA_DIR"], "ui.port")
        for _ in range(50):
            if os.path.exists(port):
                break
            time.sleep(0.1)
        time.sleep(3.0)
        # What `lockdot quit` runs (turn protection off).
        r = subprocess.run([UI, "quit"], env=dict(sb.env, LOCKDOT_SCRIPT=sb.script("q.txt", "wait 2000\n")),
                           capture_output=True, text=True, timeout=30)
        out, _ = first.communicate(timeout=30)
        check("`lockdot quit` with the window open turns protection off", r.returncode == 0 and first.returncode == 0 and sb.status() is None,
              f"second={r.returncode} first={first.returncode} engine={sb.status()}\n{out[-400:]}")
    finally:
        sb.close()

def scenario_failed_intruder_photo():
    """A photo that couldn't be taken shows as such, with the reason (new and old log format)."""
    sb = Sandbox("intruder-failed")
    sb.configure()
    data = sb.env["LOCKDOT_DATA_DIR"]
    os.makedirs(data, exist_ok=True)
    with open(os.path.join(data, "activity.jsonl"), "w") as f:
        f.write(json.dumps({"ts": "2026-01-02 10:00:00", "kind": "intruder", "app": "Old App",
                            "detail": "no photo: install ffmpeg or fswebcam for intruder photos"}) + "\n")
        f.write(json.dumps({"ts": "2026-01-02 10:05:00", "kind": "intruder-failed", "app": "New App",
                            "detail": "no webcam found"}) + "\n")
    sb.start_engine()
    try:
        code, out = sb.run_ui("""
type 2468
wait 600
tap Activity
wait 400
expect No intruder photo
expect New App · no webcam found
expect Old App · install ffmpeg or fswebcam for intruder photos
absent Intruder photo
shot 01-activity
dragin New App · no webcam found; 2,7 260,7
key Ctrl+C
clipboardhas no webcam found
""")
        check("Activity: a photo that wasn't taken says why (and the reason can be selected and copied)", code == 0, out)
    finally:
        sb.close()

def scenario_link_and_shortcut_fallbacks():
    """No browser opener / no GNOME: say so and offer the link or command to copy."""
    sb = Sandbox("fallbacks")
    sb.configure()
    sb.env["LOCKDOT_OPENER"] = "/nonexistent/opener"
    sb.env["LOCKDOT_GSETTINGS"] = "/nonexistent/gsettings"
    sb.start_engine()
    try:
        code, out = sb.run_ui(f"""
type 2468
wait 600
tap About
wait 300
dragin Version {VERSION}; 0,8 420,8
key Ctrl+C
clipboardhas Version {VERSION}
scroll 230 500 -3000
wait 300
tap Website
wait 800
expect Couldn't open your browser
expect Copy the link and paste it into your browser.
shot 01-link-fallback
tap Copy
expect Copied
clipboardhas https://saikatnjm.github.io/Lockdot/
tap Done
wait 300
tap Security
wait 300
scroll 230 500 -3000
wait 300
tap Add
wait 300
expect Add the shortcut yourself
expect Your desktop doesn't have GNOME's settings tool. In your system's keyboard settings, make a shortcut that runs this command:
shot 02-shortcut-fallback
tap Copy
clipboardhas lock-all
tap Done
""")
        check("no opener / no GNOME: the link and the shortcut command are offered to copy", code == 0, out)
    finally:
        sb.close()

def scenario_shortcut_added():
    """With GNOME's settings tool, the shortcut is written (to a fake gsettings here)."""
    sb = Sandbox("shortcut")
    sb.configure()
    log = os.path.join(sb.tmp, "gsettings.log")
    sb.env["LOCKDOT_GSETTINGS"] = sb.script("gsettings.sh", f"""#!/bin/sh
printf '%s|' "$@" >> "{log}"; echo >> "{log}"
[ "$1" = get ] && echo "['/org/x/custom0/']"
exit 0
""", executable=True)
    sb.start_engine()
    try:
        code, out = sb.run_ui("""
type 2468
wait 600
tap Security
wait 300
scroll 230 500 -3000
wait 300
tap Add
wait 300
expect Shortcut added: Ctrl+Alt+K locks all apps
""")
        calls = open(log).read() if os.path.exists(log) else ""
        check("Add shortcut writes the GNOME keybinding", code == 0
              and "custom-keybindings|['/org/x/custom0/', '/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/lockdot/']" in calls
              and "binding|<Control><Alt>k|" in calls and "lock-all" in calls, out + "\n" + calls)
    finally:
        sb.close()

def scenario_start_at_login():
    """The switch changes the real login item, and stays put (with a reason) when that fails."""
    sb = Sandbox("autostart")
    sb.configure()
    sb.start_engine()
    cfg = os.path.join(sb.env["LOCKDOT_CONFIG_DIR"], "config.toml")
    try:
        code, out = sb.run_ui("""
type 2468
wait 600
tap Security
wait 300
scroll 230 500 -900
wait 300
tap Start when I log in
wait 400
shot 01-off
""")
        entry = open(sb.autostart).read() if os.path.exists(sb.autostart) else ""
        check("turning off start at login hides the login item", code == 0 and "Hidden=true" in entry
              and "start_on_login = false" in open(cfg).read(), out + entry)
        # Now make the folder impossible to write: the switch must not claim success.
        blocker = os.path.join(sb.tmp, "blocker")
        open(blocker, "w").close()
        sb.env["LOCKDOT_AUTOSTART_DIR"] = os.path.join(blocker, "autostart")
        code, out = sb.run_ui("""
type 2468
wait 600
tap Security
wait 300
scroll 230 500 -900
wait 300
tap Start when I log in
wait 400
shot 02-failed
""")
        check("when the login item can't be written, start at login stays off", code == 0
              and "start_on_login = false" in open(cfg).read(), out)
    finally:
        sb.close()

def scenario_tray_quit_keeps_protection():
    """The tray's Quit closes the window; the engine and start at login stay on."""
    sb = Sandbox("tray-close")
    sb.configure()
    sb.start_engine()
    try:
        env = dict(sb.env, LOCKDOT_SCRIPT=sb.script("first.txt", "expect Lockdot is locked\ntype 2468\nwait 20000\n"))
        t0 = time.time()
        first = subprocess.Popen([UI], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        port = os.path.join(sb.env["LOCKDOT_DATA_DIR"], "ui.port")
        wait_for(lambda: os.path.exists(port), 5)
        time.sleep(1.5)
        r = subprocess.run([UI, "close"], env=sb.env, capture_output=True, timeout=30)
        first.wait(timeout=30)
        st = sb.status() or {}
        check("tray Quit closes the window", r.returncode == 0 and time.time() - t0 < 12, f"{time.time() - t0:.1f}s")
        check("and protection stays on", st.get("protecting") is True, json.dumps(st))
    finally:
        sb.close()

def scenario_turn_off_keeps_login():
    """Turning protection off lasts until the next login: start at login stays on."""
    sb = Sandbox("turn-off")
    sb.configure()
    sb.start_engine()
    cfg = os.path.join(sb.env["LOCKDOT_CONFIG_DIR"], "config.toml")
    try:
        code, out = sb.run_ui("""
type 2468
wait 600
tap Security
wait 300
scroll 230 500 -2000
wait 300
shot 01-button
tap Turn protection off
wait 600
expect Protection is off until you log in again or turn it on here.
shot 02-off
""")
        check("turning protection off stops the engine", code == 0 and sb.status() is None, out)
        entry = open(sb.autostart).read() if os.path.exists(sb.autostart) else ""
        check("and a restart still protects", "start_on_login = true" in open(cfg).read() and "Hidden=true" not in entry, entry)
    finally:
        sb.close()

def scenario_old_quit_is_repaired():
    """Before 0.4, Quit turned start at login off. That is undone once, and only once."""
    sb = Sandbox("upgrade")
    sb.configure()
    cfg = os.path.join(sb.env["LOCKDOT_CONFIG_DIR"], "config.toml")
    text = open(cfg).read().replace("start_on_login = true", "start_on_login = false")
    open(cfg, "w").write(text)
    sb.start_engine()
    try:
        code, out = sb.run_ui("type 2468\nwait 600\nexpect Lockdot starts when you log in again, so a restart keeps your apps locked. You can change this in Security.\nshot 01\n")
        entry = open(sb.autostart).read() if os.path.exists(sb.autostart) else ""
        check("start at login is back on after the update", code == 0 and "start_on_login = true" in open(cfg).read()
              and "Exec=" in entry, out + entry)
        open(cfg, "a").close()
        text = open(cfg).read().replace("start_on_login = true", "start_on_login = false")
        open(cfg, "w").write(text)
        sb.run_ui("type 2468\nwait 600\n")
        check("turning it off yourself is respected", "start_on_login = false" in open(cfg).read())
    finally:
        sb.close()

def scenario_sections_and_instant_lock(fake):
    """Apps and System sections; an open app locks the moment its switch is turned on."""
    sb = Sandbox("sections")
    sb.configure(fake=fake)
    d = os.path.join(sb.tmp, "apps", "applications")
    os.makedirs(d)
    sb.env["LOCKDOT_APPS_DIR"] = os.path.join(sb.tmp, "apps")
    def entry(name, cats, exe):
        with open(os.path.join(d, name.lower() + ".desktop"), "w") as f:
            f.write(f"[Desktop Entry]\nType=Application\nName={name}\nExec={exe}\nCategories={cats}\n")
    entry("Chat", "Network;", fake)
    for n, c in (("Terminal", "GNOME;System;TerminalEmulator;"), ("Settings", "GNOME;Settings;"), ("Files", "Utility;FileManager;")):
        entry(n, c, "lockdot-test-" + n.lower())
    for n in ("Browser", "Photos", "Music"):
        entry(n, "Utility;", "lockdot-test-" + n.lower())
    cfg = os.path.join(sb.env["LOCKDOT_CONFIG_DIR"], "config.toml")
    text = open(cfg).read().replace('apps = ["fakeapp"]', "apps = []").split("[[apps]]")[0]
    open(cfg, "w").write(text)
    sb.env["LOCKDOT_PROMPT_SCRIPT"] = sb.script("p.txt", "wait 60000\n")
    sb.start_engine()
    app = App(fake, sb.tmp)
    try:
        code, out = sb.run_ui("""
type 2468
wait 600
expect NOT LOCKED · 4
expect Chat
absent Terminal
shot 01-apps
tap System
wait 200
expect NOT LOCKED · 3
expect Terminal
expect Settings
expect Files
absent Chat
tap Lock all
wait 800
expect System · 3 locked
shot 02-system
tap Other apps
wait 200
expect NOT LOCKED · 4
""")
        check("apps are split into Other apps and System", code == 0, out)
        check("an app with no lock keeps running", app.running())
        code, out = sb.run_ui("""
type 2468
wait 600
tap Lock all
wait 900
expect Other apps · 4 locked
expect Unlock
shot 03-waiting
""")
        check("locking an open app offers Unlock on the status card", code == 0, out)
        check("the open app is frozen at once, not closed", app.frozen())
        check("the lock screen is waiting for it", "Chat" in (sb.status() or {}).get("waiting", []), json.dumps(sb.status()))
    finally:
        app.kill()
        sb.close()

def scenario_engine_fails_to_start():
    """An engine that exits at once is reported, not silently ignored."""
    sb = Sandbox("engine-fails")
    sb.configure()
    sb.env["LOCKDOT_ENGINE"] = shutil.which("false")
    try:
        code, out = sb.run_ui("""
wait 1500
expect Protection didn't start: the engine stopped right away (exit code 1).
shot 01-engine-failed
""")
        check("an engine that won't start is reported", code == 0, out)
    finally:
        sb.close()

def scenario_strict_mode_command():
    """Strict mode's command is offered to copy (it needs a terminal for sudo)."""
    sb = Sandbox("strict")
    sb.configure()
    sb.start_engine()
    try:
        code, out = sb.run_ui("""
type 2468
wait 600
tap Security
wait 300
scroll 230 500 -900
wait 300
tap Turn on
wait 300
expect Turn on strict mode
shot 01-strict
tap Copy
clipboardhas sudo
clipboardhas lockdot-helper
clipboardhas install
""")
        check("strict mode: Turn on shows the sudo command to copy", code == 0, out)
    finally:
        sb.close()

def main():
    tmp = tempfile.mkdtemp(prefix="lockdot-ui-fake-")
    fake = build_fake_app(tmp)
    scenario_setup_pin()
    scenario_setup_pattern_password()
    scenario_gate_and_settings()
    scenario_gate_actions_need_pin()
    scenario_lock_screen(fake)
    scenario_app_own_lock()
    scenario_loading()
    scenario_decoy(fake)
    scenario_updates()
    scenario_single_window()
    scenario_tray_quit_with_window_open()
    scenario_failed_intruder_photo()
    scenario_link_and_shortcut_fallbacks()
    scenario_shortcut_added()
    scenario_start_at_login()
    scenario_tray_quit_keeps_protection()
    scenario_turn_off_keeps_login()
    scenario_old_quit_is_repaired()
    scenario_sections_and_instant_lock(fake)
    scenario_engine_fails_to_start()
    scenario_strict_mode_command()
    shutil.rmtree(tmp, ignore_errors=True)
    failed = [n for n, ok in results if not ok]
    print(f"\n{len(results) - len(failed)}/{len(results)} passed. Screenshots: {SHOTS}")
    sys.exit(1 if failed else 0)

if __name__ == "__main__":
    main()
