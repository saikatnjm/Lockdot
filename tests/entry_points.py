#!/usr/bin/env python3
"""Every way a locked app can start must stop it and ask for the PIN.

Runs the real `lockdotd` (one fresh, sandboxed engine per case) against a
small fake app, and starts that app every way we know of: directly, by name,
through links, wrappers, launchers and detached helpers, like an app's own
command-line tool (`code .`), from menus and file/link handlers, during a
settings reload, and right after an unlocked copy was closed.

A case passes when every process of the fake app is stopped by the kernel
(state T on Linux; the counter stops elsewhere) and a lock screen was asked
for. Nothing on the real system is touched.

usage: tests/entry_points.py <dir with lockdotd>
"""
import json, os, shutil, signal, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from e2e import rpc, wait_for, make_prompt, toml_str  # noqa: E402

LINUX = sys.platform.startswith("linux")
WIN = os.name == "nt"
MAC = sys.platform == "darwin"
EXE = ".exe" if WIN else ""
BIN = os.path.abspath(sys.argv[1])
ENGINE = os.path.join(BIN, "lockdotd" + EXE)
TMP = tempfile.mkdtemp(prefix="lockdot-entry-")

FAKE_SRC = r"""
use std::process::Command;
fn detach(c: &mut Command) -> &mut Command {
    #[cfg(unix)] { use std::os::unix::process::CommandExt; c.process_group(0); }
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0000_0008 | 0x0000_0200); }
    c
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let me = std::env::current_exe().unwrap();
    match a[1].as_str() {
        // Like `code .`: the app's own program starts the real app and exits at once.
        "--launch" => { detach(Command::new(&me).arg(&a[2])).spawn().unwrap(); }
        // Daemon style: a launcher that starts a launcher.
        "--daemon" => { detach(Command::new(&me).args(["--launch", &a[2]])).spawn().unwrap(); }
        path => {
            let mut n: u64 = 0;
            for _ in 0..3000 {
                n += 1;
                let tmp = format!("{path}.t");
                if std::fs::write(&tmp, n.to_string()).is_ok() { let _ = std::fs::rename(&tmp, path); }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }
}
"""


def build(src, name):
    exe = os.path.join(TMP, name + EXE)
    p = os.path.join(TMP, name + ".rs")
    open(p, "w").write(src)
    subprocess.check_call(["rustc", "-O", "-o", exe, p])
    return exe


# A launcher that is not a shell: waits, then replaces itself with the app.
STARTER_SRC = r"""
fn main() {
    let a: Vec<String> = std::env::args().collect();
    std::thread::sleep(std::time::Duration::from_secs(4));
    #[cfg(unix)] { use std::os::unix::process::CommandExt; let err = std::process::Command::new(&a[1]).args(&a[2..]).exec(); panic!("{}", err); }
    #[cfg(windows)] { std::process::Command::new(&a[1]).args(&a[2..]).spawn().unwrap(); }
}
"""

FAKE = build(FAKE_SRC, "fakeapp")
STARTER = build(STARTER_SRC, "mystarter")
results = []


def check(name, ok, detail=""):
    results.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name, flush=True)
    if not ok and detail:
        print("     " + str(detail).replace("\n", "\n     "))


def pids_for(marker):
    """PIDs whose command line mentions `marker` (the counter file is unique per case)."""
    out = []
    if LINUX:
        for d in os.listdir("/proc"):
            if d.isdigit():
                try:
                    cmd = open(f"/proc/{d}/cmdline", "rb").read().decode(errors="replace")
                except OSError:
                    continue
                if marker in cmd and FAKE_NAME_IN(cmd):
                    out.append(int(d))
    elif WIN:
        ps = ("Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like '*" + marker +
              "*' -and $_.Name -match '^(fakeapp|fake-copy|fakelink|otherapp)' } | ForEach-Object { $_.ProcessId }")
        r = subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True, text=True)
        out = [int(x) for x in r.stdout.split() if x.isdigit()]
    else:
        r = subprocess.run(["pgrep", "-f", marker], capture_output=True, text=True)
        out = [int(x) for x in r.stdout.split() if int(x) != os.getpid()]
        if MAC:  # only the app itself, not a wrapper shell that mentions the file
            out = [p for p in out if FAKE_NAME_IN(subprocess.run(["ps", "-o", "comm=", "-p", str(p)],
                                                                capture_output=True, text=True).stdout.strip())]
    return out


def FAKE_NAME_IN(cmd):
    first = cmd.split("\0", 1)[0]
    return "fakeapp" in os.path.basename(first) or "fake-copy" in first or "fakelink" in first or "otherapp" in first


def state(pid):
    """One-letter process state: T stopped, Z zombie, ? gone."""
    if MAC:
        r = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True)
        return (r.stdout.strip() or "?")[0]
    try:
        return open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()[0]
    except OSError:
        return "?"


def count(file):
    try:
        return int(open(file).read() or 0)
    except (OSError, ValueError):
        return -1


def all_frozen(file):
    """The app (every copy writing `file`) exists and is stopped. Read from the
    process state where we can: the engine may stop it before it writes."""
    if LINUX or MAC:
        ps = [p for p in pids_for(file) if state(p) not in ("Z", "?")]
        return bool(ps) and all(state(p) == "T" for p in ps)
    # Windows: the counter stops moving. A copy that exists but never wrote was
    # stopped before its first write, which counts too.
    a = count(file)
    time.sleep(0.4)
    return count(file) == a and (a > 0 or bool(pids_for(file)))


def running(file):
    a = count(file)
    time.sleep(0.3)
    return count(file) > a


def kill_all(file):
    for p in pids_for(file):
        if WIN:
            subprocess.run(["taskkill", "/F", "/PID", str(p)], capture_output=True)
            continue
        try:
            os.kill(p, signal.SIGCONT)
            os.kill(p, signal.SIGKILL)
        except OSError:
            pass


CONFIG = """version = 1
lock_type = "pin"
secret_hash = {h}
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
apps = [{locked}]

[[profiles]]
name = "Guest"
icon = "guest"
lock_everything = true

[[apps]]
id = "fakeapp"
name = "Fake App"
[apps.matcher]
exe_paths = [{exe}]
exe_names = [{name}]
cgroup_tags = ["app-lockdot-test-fakeapp-"]
"""


class Engine:
    n = 0

    def __init__(self, locked=True):
        Engine.n += 1
        self.dir = os.path.join(TMP, f"case{Engine.n}")
        os.makedirs(self.dir)
        self.sock = f"lockdot-entry-{os.getpid()}-{Engine.n}" if WIN else os.path.join(self.dir, "e.sock")
        self.log = os.path.join(self.dir, "prompt.log")
        self.env = dict(os.environ,
                        LOCKDOT_CONFIG_DIR=os.path.join(self.dir, "cfg"),
                        LOCKDOT_DATA_DIR=os.path.join(self.dir, "data"),
                        LOCKDOT_SOCKET=self.sock,
                        LOCKDOT_UI_BIN=make_prompt(self.dir),
                        LOCKDOT_NO_TRAY="1",
                        FAKE_ACTION_FILE=os.path.join(self.dir, "action"),
                        FAKE_LOG=self.log)
        os.makedirs(self.env["LOCKDOT_CONFIG_DIR"])
        self.h = subprocess.check_output([ENGINE, "hash", "2468"], env=self.env, text=True).strip()
        self.configure(locked)
        self.action("wait")
        self.p = subprocess.Popen([ENGINE], env=self.env, stderr=open(os.path.join(self.dir, "engine.log"), "w"))
        assert wait_for(lambda: rpc(self.sock, {"t": "status"}, 1) is not None, 10), "engine did not start"

    def configure(self, locked):
        with open(os.path.join(self.env["LOCKDOT_CONFIG_DIR"], "config.toml"), "w") as f:
            f.write(CONFIG.format(h=toml_str(self.h), locked='"fakeapp"' if locked else "",
                                  exe=toml_str(FAKE), name=toml_str("fakeapp" + EXE)))

    def action(self, a):
        open(self.env["FAKE_ACTION_FILE"], "w").write(a)

    def prompts(self):
        return [l for l in open(self.log).read().splitlines() if l.startswith("hello")] if os.path.exists(self.log) else []

    def unlock_last(self):
        wait_for(lambda: bool(self.prompts()), 5, 0.1)  # the stand-in lock screen takes a moment
        gid = int(self.prompts()[-1].split()[1])
        return (rpc(self.sock, {"t": "verify", "prompt": gid, "secret": "2468"}) or {}).get("ok")

    def close(self):
        self.p.terminate()
        try:
            self.p.wait(5)
        except subprocess.TimeoutExpired:
            self.p.kill()


def counter():
    Engine.n  # keep names unique per case
    return os.path.join(TMP, f"count-{time.time_ns()}")


def case(name, start, prep=None, timeout=4.0, needs_desktop=False):
    """Start the app with `start(counter_file, engine)`; it must freeze and prompt.
    `needs_desktop`: the launcher may not work here (no desktop session, as on
    CI); if the app never started at all and nothing was prompted, skip it."""
    if os.environ.get("ENTRY_ONLY", "") not in name:
        return
    e = Engine()
    f = counter()
    try:
        if prep:
            prep(e, f)
        e.mark = 0
        start(f, e)
        frozen = wait_for(lambda: all_frozen(f), timeout, 0.1)
        prompted = wait_for(lambda: len(e.prompts()) > e.mark, 3, 0.1)
        procs = {p: state(p) for p in pids_for(f)} if LINUX or MAC else {}
        if needs_desktop and not prompted and not procs and count(f) == -1:
            print(f"SKIP {name} (the launcher didn't start anything here: no desktop session?)", flush=True)
            return
        check(name, frozen and prompted, f"frozen={frozen} prompted={prompted} procs={procs} count={count(f)}")
    finally:
        kill_all(f)
        e.close()


def sh(cmd, **kw):
    return subprocess.Popen(["/bin/sh", "-c", cmd], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, **kw)


def q(s):
    return "'" + s.replace("'", "'\\''") + "'"


# ------------------------------------------------------------ the cases ---

def direct_and_paths():
    case("started directly", lambda f, e: subprocess.Popen([FAKE, f]))
    bindir = os.path.join(TMP, "bin")
    os.makedirs(bindir, exist_ok=True)
    if not WIN:
        link = os.path.join(bindir, "fakelink")
        if not os.path.exists(link):
            os.symlink(FAKE, link)
        case("started through a symlink with another name", lambda f, e: subprocess.Popen([link, f]))
        shutil.copy(FAKE, os.path.join(bindir, "fakeapp"))
        env = dict(os.environ, PATH=os.path.dirname(FAKE) + os.pathsep + os.environ["PATH"])
        case("started by name from PATH", lambda f, e: subprocess.Popen(["fakeapp", f], env=env))


def launchers():
    if WIN:
        return
    case("wrapper script that execs the app", lambda f, e: sh(f"exec {q(FAKE)} {q(f)}"))
    case("wrapper script that runs the app and waits", lambda f, e: sh(f"{q(FAKE)} {q(f)}; true"))
    case("wrapper that starts it in the background and exits", lambda f, e: sh(f"{q(FAKE)} {q(f)} & exit 0"))
    sid = "setsid " if shutil.which("setsid") else ""
    case("double fork (daemonised)", lambda f, e: sh(f"( {sid}{q(FAKE)} {q(f)} & ) ; exit 0"))
    case("the app's own CLI starts it and exits at once (like `code .`)",
         lambda f, e: subprocess.Popen([FAKE, "--launch", f]))
    case("a launcher that starts a launcher", lambda f, e: subprocess.Popen([FAKE, "--daemon", f]))
    for tool in ["env", "nohup", "setsid", "nice", "timeout 60"]:
        if shutil.which(tool.split()[0]):
            case(f"through `{tool}`", lambda f, e, t=tool: sh(f"{t} {q(FAKE)} {q(f)}"))
    case("a non-shell launcher that becomes the app 4 s later",
         lambda f, e: subprocess.Popen([STARTER, FAKE, f]), timeout=8)
    case("a shell that execs into it 4 s later", lambda f, e: sh(f"sleep 4; exec {q(FAKE)} {q(f)}"), timeout=8)
    py = sys.executable
    case("Python that execs into it 4 s later",
         lambda f, e: subprocess.Popen([py, "-c", f"import os,time; time.sleep(4); os.execv({FAKE!r}, [{FAKE!r}, {f!r}])"]),
         timeout=8)


def desktop_launches():
    """Menu, taskbar, shortcuts, "Open with", links: the desktop starts the app
    from its .desktop entry or a file/link handler."""
    if not LINUX:
        return
    xdg = os.path.join(TMP, "xdg")
    apps = os.path.join(xdg, "data", "applications")
    os.makedirs(apps, exist_ok=True)
    os.makedirs(os.path.join(xdg, "config"), exist_ok=True)
    env = dict(os.environ, XDG_DATA_HOME=os.path.join(xdg, "data"), XDG_CONFIG_HOME=os.path.join(xdg, "config"),
               XDG_DATA_DIRS=os.path.join(xdg, "data") + ":/usr/share")

    def entry(f):
        d = os.path.join(apps, "lockdot-fake.desktop")
        open(d, "w").write("[Desktop Entry]\nType=Application\nName=Lockdot Fake\n"
                           f"Exec={FAKE} {f} %u\nMimeType=x-scheme-handler/lockdotfake;text/x-lockdotfake;\n")
        open(os.path.join(xdg, "config", "mimeapps.list"), "w").write(
            "[Default Applications]\nx-scheme-handler/lockdotfake=lockdot-fake.desktop\n")
        return d

    if shutil.which("gio"):
        case("menu / taskbar / shortcut: .desktop entry via `gio launch`",
             lambda f, e: subprocess.Popen(["gio", "launch", entry(f)], env=env,
                                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL), needs_desktop=True)
        case("link handler via `gio open lockdotfake://`",
             lambda f, e: (entry(f), subprocess.Popen(["gio", "open", "lockdotfake://x"], env=env,
                                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)), needs_desktop=True)
    if shutil.which("xdg-open"):
        case("link handler via `xdg-open lockdotfake://`",
             lambda f, e: (entry(f), subprocess.Popen(["xdg-open", "lockdotfake://x"], env=env,
                                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)), needs_desktop=True)
    if shutil.which("systemd-run") and subprocess.run(["systemctl", "--user", "is-system-running"],
                                                      capture_output=True).returncode in (0, 1):
        # How GNOME/KDE launch apps: a transient scope named after the app. A
        # different program in that scope (like a Flatpak's) must match too.
        other = os.path.join(TMP, "bin", "otherapp")
        shutil.copy(FAKE, other)
        case("app in its desktop scope (menu launch, Flatpak/Snap style)",
             lambda f, e: subprocess.Popen(["systemd-run", "--user", "--scope", "--quiet",
                                            f"--unit=app-lockdot-test-fakeapp-{os.getpid()}-{time.time_ns()}.scope",
                                            other, f], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL), needs_desktop=True)


def windows_launches():
    """Start menu, taskbar, desktop shortcuts, "Open with" and links all go
    through the Windows shell (ShellExecute)."""
    if not WIN:
        return
    case("`start` from cmd", lambda f, e: subprocess.Popen(f'cmd /c start "" "{FAKE}" "{f}"'))
    case("PowerShell Start-Process (shell launch)",
         lambda f, e: subprocess.Popen(["powershell", "-NoProfile", "-Command",
                                        f"Start-Process -FilePath '{FAKE}' -ArgumentList '{f}'"]))

    def lnk(f, e):
        link = os.path.join(TMP, f"fake{time.time_ns()}.lnk")
        subprocess.check_call(["powershell", "-NoProfile", "-Command",
                               f"$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{link}');"
                               f"$s.TargetPath='{FAKE}';$s.Arguments='{f}';$s.Save()"])
        subprocess.Popen(f'cmd /c start "" "{link}"')
    case("desktop / Start menu shortcut (.lnk)", lnk)
    case("a launcher that starts it 4 s later", lambda f, e: subprocess.Popen([STARTER, FAKE, f]), timeout=8)
    case("the app's own CLI starts it and exits at once (like `code .`)",
         lambda f, e: subprocess.Popen([FAKE, "--launch", f]))


def mac_launches():
    """Dock, Launchpad, Spotlight, Finder, "Open with" and links all start
    apps through LaunchServices, like `open`."""
    global FAKE
    if not MAC:
        return
    app = os.path.join(TMP, "Fake.app")
    os.makedirs(os.path.join(app, "Contents", "MacOS"), exist_ok=True)
    shutil.copy(FAKE, os.path.join(app, "Contents", "MacOS", "fakeapp"))
    open(os.path.join(app, "Contents", "Info.plist"), "w").write(
        '<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>'
        "<key>CFBundleExecutable</key><string>fakeapp</string>"
        "<key>CFBundleIdentifier</key><string>dev.lockdot.fake</string>"
        "<key>CFBundlePackageType</key><string>APPL</string></dict></plist>")
    bundled, FAKE = FAKE, os.path.join(app, "Contents", "MacOS", "fakeapp")
    try:
        case("LaunchServices `open` (Dock, Spotlight, Finder)",
             lambda f, e: subprocess.Popen(["open", "-n", app, "--args", f]), timeout=8)
    finally:
        FAKE = bundled


def timing_gaps():
    # The reported bug: an app open when its lock was turned on, closed, and
    # opened again within a second, started without the PIN.
    def adopted_then_relaunch(f, e):
        old = counter()
        subprocess.Popen([FAKE, old])
        wait_for(lambda: running(old), 3)
        e.configure(True)
        rpc(e.sock, {"t": "reload"})
        time.sleep(0.6)
        kill_all(old)
        time.sleep(0.4)
        e.mark = 0  # the open copy was locked too: its lock screen is still up
        subprocess.Popen([FAKE, f])

    def prep_unlocked(e, f):
        e.configure(False)
        rpc(e.sock, {"t": "reload"})
    case("reopened 0.4 s after closing a copy that was open when the lock was turned on",
         adopted_then_relaunch, prep=prep_unlocked)

    def unlocked_then_relaunch(f, e):
        old = counter()
        subprocess.Popen([FAKE, old])
        wait_for(lambda: all_frozen(old), 4, 0.1)
        e.unlock_last()
        wait_for(lambda: running(old), 3)
        kill_all(old)
        time.sleep(0.4)
        e.mark = len(e.prompts())
        subprocess.Popen([FAKE, f])
    case("reopened 0.4 s after closing a copy unlocked with the PIN", unlocked_then_relaunch)

    def quick_relaunch(f, e):
        # Closed and reopened between two scans: the engine sees both at once.
        old = counter()
        subprocess.Popen([FAKE, old])
        wait_for(lambda: all_frozen(old), 4, 0.1)
        e.unlock_last()
        wait_for(lambda: running(old), 3)
        kill_all(old)
        time.sleep(0.05)
        e.mark = len(e.prompts())
        subprocess.Popen([FAKE, f])
    case("reopened 0.05 s after closing a copy unlocked with the PIN", quick_relaunch)

    case("started at the same moment as a settings reload",
         lambda f, e: (subprocess.Popen([FAKE, f]), rpc(e.sock, {"t": "reload"})))

    def while_prompt_open(f, e):
        first = counter()
        subprocess.Popen([FAKE, first])
        wait_for(lambda: all_frozen(first), 4, 0.1)
        e.mark = 0  # joins the lock screen that is already open
        subprocess.Popen([FAKE, f])
    case("a second copy while the lock screen is already open", while_prompt_open)

    def from_inside_unlocked_app(f, e):
        # A terminal inside another (unlocked) app starting the locked one.
        sh(f"{q(FAKE)} {q(f)}")
    if not WIN:  # needs a POSIX shell; Windows shells are covered in windows_launches
        case("started from a shell inside another app", from_inside_unlocked_app)


def known_limits():
    """Matching is by the app's program file. A renamed copy or a hard link
    under another name is a different program; listed so it's a choice."""
    if WIN:
        return
    copy = os.path.join(TMP, "bin", "fake-copy")
    shutil.copy(FAKE, copy)
    e = Engine()
    f = counter()
    try:
        subprocess.Popen([copy, f])
        time.sleep(1.5)
        print(f"INFO a renamed copy of the program: {'stopped' if all_frozen(f) else 'runs (not the same program file)'}")
    finally:
        kill_all(f)
        e.close()
    # A script that kills an unlocked app and restarts it in the same instant
    # (the new copy starts before the old one is gone) looks like a second window.
    e = Engine()
    f, old = counter(), counter()
    try:
        subprocess.Popen([FAKE, old])
        wait_for(lambda: all_frozen(old), 4, 0.1)
        e.unlock_last()
        wait_for(lambda: running(old), 3)
        n = len(e.prompts())
        kill_all(old)
        subprocess.Popen([FAKE, f])
        time.sleep(1.5)
        print(f"INFO killed and restarted in the same instant: {'stopped' if all_frozen(f) and len(e.prompts()) > n else 'runs'}")
    finally:
        kill_all(f); kill_all(old)
        e.close()


def main():
    direct_and_paths()
    launchers()
    desktop_launches()
    windows_launches()
    mac_launches()
    timing_gaps()
    known_limits()
    if not os.environ.get("ENTRY_KEEP"):
        shutil.rmtree(TMP, ignore_errors=True)
    else:
        print("kept", TMP)
    failed = [n for n, ok in results if not ok]
    print(f"\n{len(results) - len(failed)}/{len(results)} entry points stopped the app and asked for the PIN.")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
