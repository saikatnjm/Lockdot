#!/usr/bin/env python3
"""Headless end-to-end test of the Lockdot engine on Linux.

Runs the real `lockdotd` against a throw-away config, with a stand-in
lock screen (this script in --prompt mode) and a fake "app" (a copy of
/bin/sleep). No windows, tray icons or notifications are shown.

usage: tests/e2e_linux.py <path-to-lockdotd>
"""
import json, os, shutil, signal, socket, subprocess, sys, tempfile, time

def state(pid):
    try:
        with open(f"/proc/{pid}/stat") as f:
            return f.read().rsplit(")", 1)[1].split()[0]
    except FileNotFoundError:
        return "gone"

def wait_for(cond, timeout=5.0, step=0.05):
    end = time.time() + timeout
    while time.time() < end:
        if cond():
            return True
        time.sleep(step)
    return False

def rpc(sock_path, msg, timeout=5):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    s.connect(sock_path)
    s.sendall((json.dumps(msg) + "\n").encode())
    data = b""
    while not data.endswith(b"\n"):
        chunk = s.recv(4096)
        if not chunk:
            break
        data += chunk
    s.close()
    return json.loads(data) if data else None

def prompt_mode(gid):
    """Stand-in lock screen: say hello, then do what the test asked."""
    sock_path = os.environ["LOCKDOT_SOCKET"]
    action_file = os.environ["FAKE_ACTION_FILE"]
    log = os.environ["FAKE_LOG"]
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(sock_path)
    s.sendall((json.dumps({"t": "prompt_hello", "prompt": gid}) + "\n").encode())
    info = s.makefile().readline()
    with open(log, "a") as f:
        f.write(f"hello {gid} {info.strip()}\n")
    action = open(action_file).read().strip() if os.path.exists(action_file) else "wait"
    if action.startswith("pin:"):
        r = rpc(sock_path, {"t": "verify", "prompt": gid, "secret": action[4:]})
        with open(log, "a") as f:
            f.write(f"verify {json.dumps(r)}\n")
        if not (r and r.get("ok")):
            time.sleep(30)  # a real lock screen stays open after a wrong try
    elif action == "cancel":
        rpc(sock_path, {"t": "cancel", "prompt": gid})
    else:
        time.sleep(30)

def main():
    if len(sys.argv) > 2 and sys.argv[1] == "--prompt":
        prompt_mode(int(sys.argv[2]))
        return
    engine = os.path.abspath(sys.argv[1])
    tmp = tempfile.mkdtemp(prefix="lockdot-e2e-")
    fake_app = os.path.join(tmp, "fakeapp")
    # A tiny real program (coreutils may be one multi-call binary, so no copy of sleep).
    src = os.path.join(tmp, "fakeapp.rs")
    with open(src, "w") as f:
        f.write("fn main(){let s=std::env::args().nth(1).and_then(|a|a.parse().ok()).unwrap_or(60);"
                "std::thread::sleep(std::time::Duration::from_secs(s));}")
    subprocess.check_call(["rustc", "-O", "-o", fake_app, src])
    prompt = os.path.join(tmp, "prompt.sh")
    with open(prompt, "w") as f:
        f.write(f"#!/bin/sh\nexec '{sys.executable}' '{os.path.abspath(__file__)}' --prompt \"$2\"\n")
    os.chmod(prompt, 0o755)

    env = dict(os.environ,
               LOCKDOT_CONFIG_DIR=os.path.join(tmp, "cfg"),
               LOCKDOT_DATA_DIR=os.path.join(tmp, "data"),
               LOCKDOT_SOCKET=os.path.join(tmp, "engine.sock"),
               LOCKDOT_UI_BIN=prompt,
               LOCKDOT_NO_TRAY="1",
               FAKE_ACTION_FILE=os.path.join(tmp, "action"),
               FAKE_LOG=os.path.join(tmp, "prompt.log"))
    os.makedirs(env["LOCKDOT_CONFIG_DIR"])
    h = subprocess.check_output([engine, "hash", "2468"], env=env, text=True).strip()
    with open(os.path.join(env["LOCKDOT_CONFIG_DIR"], "config.toml"), "w") as f:
        f.write(f'''version = 1
lock_type = "pin"
secret_hash = "{h}"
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
exe_paths = ["{fake_app}"]
''')
    sock = env["LOCKDOT_SOCKET"]
    results = []
    def check(name, ok):
        results.append((name, ok))
        print(("PASS " if ok else "FAIL ") + name, flush=True)

    eng = subprocess.Popen([engine], env=env, stderr=open(os.path.join(os.environ.get("E2E_LOG_DIR", tmp), "engine.log"), "w"))
    try:
        check("engine starts", wait_for(lambda: os.path.exists(sock)))
        st = rpc(sock, {"t": "status"})
        check("status ok", st and st.get("t") == "status" and st["protecting"] and st["protected_apps"] == 1)

        def action(a):
            with open(env["FAKE_ACTION_FILE"], "w") as f:
                f.write(a)

        # 1. Correct PIN unlocks.
        action("pin:2468")
        app = subprocess.Popen([fake_app, "60"])
        check("app frozen at start", wait_for(lambda: state(app.pid) == "T", 3))
        check("app resumed after correct PIN", wait_for(lambda: state(app.pid) in ("S", "R"), 5))
        st = rpc(sock, {"t": "status"})
        check("app listed as unlocked", "Fake App" in st.get("unlocked", []))

        # 2. A second copy while unlocked starts freely.
        app2 = subprocess.Popen([fake_app, "60"])
        time.sleep(0.6)
        check("second copy runs while unlocked", state(app2.pid) in ("S", "R"))

        # 3. Lock all freezes the open app; wrong PIN keeps it frozen.
        action("pin:0000")
        rpc(sock, {"t": "lock_all"})
        check("lock all freezes open app", wait_for(lambda: state(app.pid) == "T", 3))
        time.sleep(1.0)
        check("wrong PIN keeps it frozen", state(app.pid) == "T")
        # Unlock it through the API like the lock screen would.
        gid_line = [l for l in open(env["FAKE_LOG"]).read().splitlines() if l.startswith("hello")][-1]
        gid = int(gid_line.split()[1])
        r = rpc(sock, {"t": "verify", "prompt": gid, "secret": "2468"})
        check("verify reply ok", r and r.get("ok") is True)
        check("unlock resumes all copies", wait_for(lambda: state(app.pid) in ("S", "R") and state(app2.pid) in ("S", "R"), 3))

        # 4. Closing the app relocks; next start + cancel closes it.
        app.kill(); app2.kill(); app.wait(); app2.wait()
        time.sleep(2.8)
        action("cancel")
        app3 = subprocess.Popen([fake_app, "60"])
        check("relocked after app closed", wait_for(lambda: state(app3.pid) in ("T", "Z", "gone"), 3))
        check("cancel closes the app", wait_for(lambda: app3.poll() is not None, 5))

        # 5. Lockout after 3 wrong tries.
        for _ in range(3):
            r = rpc(sock, {"t": "verify", "prompt": None, "secret": "1111"})
        check("lockout after max tries", r and r.get("wait_secs", 0) > 0)
        r = rpc(sock, {"t": "verify", "prompt": None, "secret": "2468"})
        check("correct PIN refused during lockout", r and r.get("ok") is False and r.get("wait_secs", 0) > 0)
        time.sleep(5.5)
        r = rpc(sock, {"t": "verify", "prompt": None, "secret": "2468"})
        check("correct PIN works after the wait", r and r.get("ok") is True)

        # 6. Pause needs the PIN and lets apps run.
        r = rpc(sock, {"t": "pause", "secret": "9999", "minutes": 5})
        check("pause refused with wrong PIN", r and r.get("ok") is False)
        r = rpc(sock, {"t": "pause", "secret": "2468", "minutes": 5})
        check("pause accepted with PIN", r and r.get("ok") is True)
        app4 = subprocess.Popen([fake_app, "60"])
        time.sleep(1.2)
        check("apps run while paused", state(app4.pid) in ("S", "R"))
        rpc(sock, {"t": "pause", "secret": "2468", "minutes": 0})
        app4.kill(); app4.wait()

        # 7. Engine stop releases frozen apps.
        action("wait")
        time.sleep(2.8)
        app5 = subprocess.Popen([fake_app, "60"])
        check("frozen again after resume", wait_for(lambda: state(app5.pid) == "T", 3))
        eng.send_signal(signal.SIGTERM)
        eng.wait(timeout=5)
        check("engine stop un-freezes apps", wait_for(lambda: state(app5.pid) in ("S", "R"), 3))
        check("clean stop removes tamper marker", not os.path.exists(os.path.join(env["LOCKDOT_DATA_DIR"], "engine.running")))
        app5.kill()
    finally:
        if eng.poll() is None:
            eng.kill()
        subprocess.run(["pkill", "-f", fake_app], stderr=subprocess.DEVNULL)
        subprocess.run(["pkill", "-f", "prompt.sh"], stderr=subprocess.DEVNULL)
        shutil.rmtree(tmp, ignore_errors=True)
    failed = [n for n, ok in results if not ok]
    print(f"\n{len(results) - len(failed)}/{len(results)} passed")
    sys.exit(1 if failed else 0)

if __name__ == "__main__":
    main()
