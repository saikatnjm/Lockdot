#!/usr/bin/env python3
"""Headless end-to-end test of the Lockdot engine (Linux, Windows, macOS).

Runs the real `lockdotd` against a throw-away config, with a stand-in lock
screen (this script in --prompt mode) and a tiny fake "app" that bumps a
counter file. A frozen app stops counting, so the test works the same way on
every system. No windows, tray icons or notifications are shown.

usage: tests/e2e.py <path-to-lockdotd>
"""
import json, os, shutil, subprocess, sys, tempfile, time

WIN = os.name == "nt"
EXE = ".exe" if WIN else ""

# ------------------------------------------------------------------ ipc ---

def _connect(name, timeout):
    if WIN:
        end = time.time() + timeout
        while True:
            try:
                return open(r"\\.\pipe" + "\\" + name, "r+b", buffering=0)
            except OSError:
                if time.time() > end:
                    raise
                time.sleep(0.05)
    import socket
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    s.connect(name)
    return s.makefile("rwb", buffering=0)

def rpc(name, msg, timeout=5):
    try:
        f = _connect(name, timeout)
    except OSError:
        return None
    try:
        f.write((json.dumps(msg) + "\n").encode())
        line = f.readline()
        return json.loads(line) if line else None
    except OSError:
        return None
    finally:
        f.close()

# ---------------------------------------------------------- fake parts ---

def prompt_mode(gid):
    """Stand-in lock screen: say hello, then do what the test asked."""
    name = os.environ["LOCKDOT_SOCKET"]
    action_file = os.environ["FAKE_ACTION_FILE"]
    log = os.environ["FAKE_LOG"]
    conn = _connect(name, 5)
    conn.write((json.dumps({"t": "prompt_hello", "prompt": gid}) + "\n").encode())
    info = conn.readline().decode().strip()
    with open(log, "a") as f:
        f.write(f"hello {gid} {info}\n")
    action = open(action_file).read().strip() if os.path.exists(action_file) else "wait"
    if action.startswith("pin:"):
        time.sleep(1.5)  # like a person typing
        r = rpc(name, {"t": "verify", "prompt": gid, "secret": action[4:]})
        with open(log, "a") as f:
            f.write(f"verify {json.dumps(r)}\n")
        if not (r and r.get("ok")):
            time.sleep(30)  # a real lock screen stays open after a wrong try
    elif action == "cancel":
        rpc(name, {"t": "cancel", "prompt": gid})
    else:
        time.sleep(30)

class App:
    """The fake app: a counter that stops moving while it is frozen."""
    n = 0
    def __init__(self, exe, tmp):
        App.n += 1
        self.file = os.path.join(tmp, f"count{App.n}")
        self.p = subprocess.Popen([exe, self.file])
    def count(self):
        try:
            with open(self.file) as f:
                return int(f.read() or 0)
        except (OSError, ValueError):
            return -1
    def alive(self):
        return self.p.poll() is None
    def running(self):
        a = self.count(); time.sleep(0.25); return self.alive() and self.count() > a
    def frozen(self):
        a = self.count(); time.sleep(0.35); return self.alive() and self.count() == a
    def kill(self):
        if self.alive():
            self.p.kill()
        self.p.wait()

def wait_for(cond, timeout=5.0, step=0.05):
    end = time.time() + timeout
    while time.time() < end:
        if cond():
            return True
        time.sleep(step)
    return False

def build_fake_app(tmp):
    exe = os.path.join(tmp, "fakeapp" + EXE)
    src = os.path.join(tmp, "fakeapp.rs")
    with open(src, "w") as f:
        f.write("""
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let mut n: u64 = 0;
    for _ in 0..6000 {
        n += 1;
        let tmp = format!("{path}.t");
        if std::fs::write(&tmp, n.to_string()).is_ok() { let _ = std::fs::rename(&tmp, &path); }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
""")
    subprocess.check_call(["rustc", "-O", "-o", exe, src])
    return exe

def make_prompt(tmp):
    me = os.path.abspath(__file__)
    if WIN:
        p = os.path.join(tmp, "prompt.cmd")
        with open(p, "w") as f:
            f.write(f'@"{sys.executable}" "{me}" --prompt %2\r\n')
    else:
        p = os.path.join(tmp, "prompt.sh")
        with open(p, "w") as f:
            f.write(f"#!/bin/sh\nexec '{sys.executable}' '{me}' --prompt \"$2\"\n")
        os.chmod(p, 0o755)
    return p

def toml_str(s):
    return json.dumps(s)  # JSON strings are valid TOML basic strings

# ----------------------------------------------------------------- main ---

def main():
    if len(sys.argv) > 2 and sys.argv[1] == "--prompt":
        prompt_mode(int(sys.argv[2]))
        return
    engine = os.path.abspath(sys.argv[1])
    tmp = tempfile.mkdtemp(prefix="lockdot-e2e-")
    fake = build_fake_app(tmp)
    sock = (f"lockdot-e2e-{os.getpid()}" if WIN else os.path.join(tmp, "engine.sock"))
    env = dict(os.environ,
               LOCKDOT_CONFIG_DIR=os.path.join(tmp, "cfg"),
               LOCKDOT_DATA_DIR=os.path.join(tmp, "data"),
               LOCKDOT_SOCKET=sock,
               LOCKDOT_UI_BIN=make_prompt(tmp),
               LOCKDOT_NO_TRAY="1",
               FAKE_ACTION_FILE=os.path.join(tmp, "action"),
               FAKE_LOG=os.path.join(tmp, "prompt.log"))
    os.environ.update({k: env[k] for k in ("LOCKDOT_SOCKET", "FAKE_ACTION_FILE", "FAKE_LOG")})
    os.makedirs(env["LOCKDOT_CONFIG_DIR"])
    h = subprocess.check_output([engine, "hash", "2468"], env=env, text=True).strip()
    own = subprocess.check_output([engine, "hash", "1357"], env=env, text=True).strip()
    with open(os.path.join(env["LOCKDOT_CONFIG_DIR"], "config.toml"), "w") as f:
        f.write(f'''version = 1
lock_type = "pin"
secret_hash = {toml_str(h)}
pin_length = 4
active_profile = "Personal"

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
exe_paths = [{toml_str(fake)}]
exe_names = [{toml_str("fakeapp" + EXE)}]
[apps.lock]
lock_type = "pin"
secret_hash = {toml_str(own)}
pin_length = 4
''')
    results = []
    def check(name, ok):
        results.append((name, bool(ok)))
        print(("PASS " if ok else "FAIL ") + name, flush=True)
    def action(a):
        with open(env["FAKE_ACTION_FILE"], "w") as f:
            f.write(a)
    def last_prompt():
        lines = [l for l in open(env["FAKE_LOG"]).read().splitlines() if l.startswith("hello")] if os.path.exists(env["FAKE_LOG"]) else []
        return int(lines[-1].split()[1]) if lines else None

    apps = []
    def app():
        a = App(fake, tmp); apps.append(a); return a

    log_dir = os.environ.get("E2E_LOG_DIR", tmp)
    os.makedirs(log_dir, exist_ok=True)
    # 0. A locked app that is already open when the engine starts gets locked too.
    action("cancel")
    early = app()
    time.sleep(0.4)
    eng = subprocess.Popen([engine], env=env, stderr=open(os.path.join(log_dir, "engine.log"), "w"))
    try:
        check("engine starts", wait_for(lambda: rpc(sock, {"t": "status"}, 1) is not None, 10))
        st = rpc(sock, {"t": "status"})
        check("status ok", st and st.get("t") == "status" and st["protecting"] and st["protected_apps"] == 1)
        check("app open before start is locked", wait_for(early.frozen, 4))

        # 1. Closing that lock screen keeps it frozen (never closes an app you had open).
        time.sleep(1.5)
        check("cancel keeps an already-open app frozen, not closed", early.frozen())
        gid = last_prompt()
        r = rpc(sock, {"t": "verify", "prompt": gid, "secret": "2468"})
        check("unlock from the API works", r and r.get("ok") is True)
        check("app runs again after unlock", wait_for(early.running, 4))
        rpc(sock, {"t": "lock_all"})
        check("lock all freezes an open app", wait_for(early.frozen, 4))
        r = rpc(sock, {"t": "verify", "prompt": last_prompt(), "secret": "2468"})
        check("and unlocks again", r and r.get("ok") is True and wait_for(early.running, 4))
        early.kill()
        time.sleep(2.8)

        # 2. A new start is frozen; the right PIN lets it run.
        action("pin:2468")
        a1 = app()
        check("app frozen at start", wait_for(a1.frozen, 4))
        check("app runs after correct PIN", wait_for(a1.running, 6))
        st = rpc(sock, {"t": "status"})
        check("app listed as unlocked", "Fake App" in (st or {}).get("unlocked", []))

        # 3. A second copy while unlocked starts freely.
        a2 = app()
        time.sleep(0.8)
        check("second copy runs while unlocked", a2.running())

        # 4. Lock all; a wrong PIN keeps it frozen; the right one resumes all copies.
        action("pin:0000")
        rpc(sock, {"t": "lock_all"})
        check("lock all freezes open copies", wait_for(lambda: a1.frozen() and a2.frozen(), 4))
        time.sleep(1.0)
        check("wrong PIN keeps it frozen", a1.frozen())
        r = rpc(sock, {"t": "verify", "prompt": last_prompt(), "secret": "2468"})
        check("verify reply ok", r and r.get("ok") is True)
        check("unlock resumes all copies", wait_for(lambda: a1.running() and a2.running(), 4))

        # 5. Closing the app relocks; next start + cancel closes it.
        a1.kill(); a2.kill()
        time.sleep(2.8)
        action("cancel")
        a3 = app()
        check("relocked after the app closed", wait_for(lambda: not a3.alive() or a3.frozen(), 4))
        check("cancel closes a just-started app", wait_for(lambda: not a3.alive(), 6))

        # 6. Too short PINs never count; 3 wrong tries lock out.
        for _ in range(3):
            r = rpc(sock, {"t": "verify", "prompt": None, "secret": "1111"})
        check("lockout after max tries", r and r.get("wait_secs", 0) > 0)
        r = rpc(sock, {"t": "verify", "prompt": None, "secret": "2468"})
        check("correct PIN refused during lockout", r and r.get("ok") is False and r.get("wait_secs", 0) > 0)
        time.sleep(5.5)
        r = rpc(sock, {"t": "verify", "prompt": None, "secret": "2468"})
        check("correct PIN works after the wait", r and r.get("ok") is True)

        # 7. Pause needs the PIN; resuming does not.
        r = rpc(sock, {"t": "pause", "secret": "9999", "minutes": 5})
        check("pause refused with wrong PIN", r and r.get("ok") is False)
        r = rpc(sock, {"t": "pause", "secret": "2468", "minutes": 5})
        check("pause accepted with PIN", r and r.get("ok") is True)
        a4 = app()
        time.sleep(1.2)
        check("apps run while paused", a4.running())
        r = rpc(sock, {"t": "pause", "secret": "", "minutes": 0})
        check("resume needs no PIN", r and r.get("ok") is True)
        check("an app opened during the pause locks when it ends", wait_for(a4.frozen, 3))
        a4.kill()

        # 7b. Turning a lock on locks an app that is already open, at once; turning
        # it off frees it. Nothing is closed.
        action("wait")
        cfg_file = os.path.join(env["LOCKDOT_CONFIG_DIR"], "config.toml")
        with open(cfg_file) as fh:
            locked_cfg = fh.read()
        def set_locked(on):
            with open(cfg_file, "w") as fh:
                fh.write(locked_cfg if on else locked_cfg.replace('apps = ["fakeapp"]', "apps = []"))
            rpc(sock, {"t": "reload"})
        set_locked(False)
        b1, b2 = app(), app()
        time.sleep(1.0)
        check("apps with no lock run", b1.running() and b2.running())
        check("and aren't listed as unlocked", rpc(sock, {"t": "status"})["unlocked"] == [])
        before = last_prompt()
        t0 = time.time()
        set_locked(True)
        check("turning a lock on freezes the open app at once", b1.frozen() and b2.frozen() and time.time() - t0 < 1.5)
        time.sleep(1.0)
        if sys.platform != "darwin":  # macOS can't tell when you go back to it
            check("without a lock screen until you go back to it", last_prompt() == before)
        check("it is listed as waiting", rpc(sock, {"t": "status"})["waiting"] == ["Fake App"])
        rpc(sock, {"t": "reload"})
        rpc(sock, {"t": "show_waiting"})
        check("Unlock shows one lock screen for all its copies", wait_for(lambda: last_prompt() != before, 4))
        set_locked(False)
        check("turning the lock off frees it", wait_for(lambda: b1.running() and b2.running(), 4))
        before = last_prompt()
        set_locked(True)
        rpc(sock, {"t": "show_waiting"})
        wait_for(lambda: last_prompt() != before, 4)
        r = rpc(sock, {"t": "verify", "prompt": last_prompt(), "secret": "2468"})
        check("the PIN opens it again", r and r.get("ok") is True and wait_for(lambda: b1.running() and b2.running(), 4))
        rpc(sock, {"t": "reload"})
        check("saving other settings leaves an unlocked app open", b1.running() and b2.running())
        if not WIN:
            # Killed by a signal (not the PIN): the exit code asks systemd or
            # launchd to start it again, and a new start locks open apps.
            eng.terminate()
            check("a killed engine asks to be restarted", eng.wait(timeout=8) == 143)
            eng = subprocess.Popen([engine], env=env, stderr=open(os.path.join(log_dir, "engine2.log"), "w"))
            check("a restarted engine locks open apps", wait_for(lambda: b1.frozen() and b2.frozen(), 6))
        b1.kill(); b2.kill()
        time.sleep(2.8)

        # 8. Profiles: Guest needs no PIN, leaving Guest does.
        r = rpc(sock, {"t": "set_profile", "name": "Guest", "secret": None})
        check("switch to Guest without PIN", r and r.get("t") == "ok")
        r = rpc(sock, {"t": "set_profile", "name": "Personal", "secret": "0000"})
        check("leaving Guest refused with wrong PIN", r and r.get("t") != "ok")
        r = rpc(sock, {"t": "set_profile", "name": "Personal", "secret": "2468"})
        check("leaving Guest with PIN", r and r.get("t") == "ok")
        st = rpc(sock, {"t": "status"})
        check("profile is Personal again", st and st.get("active_profile") == "Personal")
        time.sleep(1.5)

        # 9. Quit needs the PIN and releases frozen apps.
        action("wait")
        time.sleep(1.5)
        a5 = app()
        check("frozen again after resume", wait_for(a5.frozen, 4))

        # 10. An app's own PIN opens that app only; the main PIN still works.
        r = rpc(sock, {"t": "verify", "prompt": None, "secret": "1357"})
        check("app's own PIN does not open settings", r and r.get("ok") is False)
        r = rpc(sock, {"t": "verify", "prompt": last_prompt(), "secret": "1357"})
        check("app's own PIN unlocks that app", r and r.get("ok") is True and wait_for(a5.running, 4))
        rpc(sock, {"t": "lock_all"})
        check("locked again for quit test", wait_for(a5.frozen, 4))
        r = rpc(sock, {"t": "quit", "secret": "0000"})
        check("quit refused with wrong PIN", r and r.get("ok") is False)
        r = rpc(sock, {"t": "quit", "secret": "2468"})
        check("quit accepted with PIN", r and r.get("ok") is True)
        try:
            eng.wait(timeout=8)
        except subprocess.TimeoutExpired:
            pass
        check("engine exits after quit, and says not to restart it", eng.poll() == 0)
        check("engine stop un-freezes apps", wait_for(a5.running, 4))
        check("clean stop removes tamper marker", not os.path.exists(os.path.join(env["LOCKDOT_DATA_DIR"], "engine.running")))
    finally:
        if eng.poll() is None:
            eng.kill()
        for a in apps:
            try:
                a.kill()
            except Exception:
                pass
        time.sleep(0.3)
        shutil.rmtree(tmp, ignore_errors=True)
    failed = [n for n, ok in results if not ok]
    print(f"\n{len(results) - len(failed)}/{len(results)} passed")
    sys.exit(1 if failed else 0)

if __name__ == "__main__":
    main()
