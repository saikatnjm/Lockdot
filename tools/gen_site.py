#!/usr/bin/env python3
"""Build Lockdot's landing and comparison pages, sitemap.xml and llms.txt.

Run from the repo root:  python3 tools/gen_site.py
Pages share the header and footer of site/privacy.html. Competitor facts come
from public vendor/store pages (checked 2026-12); keep them factual and dated.
"""
import html, json, os, re

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "site")
BASE = "https://saikatnjm.github.io/Lockdot/"
DL = "https://github.com/saikatnjm/Lockdot/releases/latest"
CHECKED = "December 2026"
LASTMOD = "2026-12-18"

tpl = open(os.path.join(ROOT, "privacy.html"), encoding="utf-8").read()
HEAD_TOP = tpl[: tpl.index("<title>")]
HEAD_MID = tpl[tpl.index('<meta name="color-scheme"'): tpl.index("</head>")]
BODY_TOP = tpl[tpl.index("<body>"): tpl.index("<main")]
FOOT = tpl[tpl.index("<footer>"):]

e = html.escape

# What Lockdot does, stated once and reused everywhere (keep true to the app).
LOCKDOT = [
    ("Price", "Free forever. No trial, no Pro tier"),
    ("Licence", "Open source, GPL-3.0"),
    ("Platforms", "Linux, Windows, macOS"),
    ("Unlock methods", "PIN, pattern, password, fingerprint (fprintd, Windows Hello, Touch ID)"),
    ("Per-app unlock method", "Yes. Any app can have its own PIN, pattern or password"),
    ("Schedules", "Lock an app only at set times and days"),
    ("Relock", "On app exit, after a timer, per-app timer, on screen lock"),
    ("Intruder photo", "Webcam photo after wrong tries, kept on your computer"),
    ("Decoy screen", "Optional fake \"not responding\" box; press and hold its title to unlock"),
    ("Profiles", "Personal, Work, Guest (Guest locks everything)"),
    ("Lock all / Unlock all", "One click for a whole list; a shortcut locks open apps again"),
    ("Forgot PIN", "Recovery code from setup, right on the lock screen"),
    ("Account / ads / tracking", "None. Works fully offline"),
    ("Size", "6 to 13 MB download, about 5 MB memory for the engine"),
]

def table(rows, cols=("", "Lockdot")):
    head = "".join(f"<th{' class=\"us\"' if c == 'Lockdot' else ''}>{e(c)}</th>" for c in cols)
    body = ""
    for r in rows:
        body += "<tr>" + "".join(
            f"<td{' class=\"us\"' if cols[i] == 'Lockdot' else ''}>{e(v)}</td>" for i, v in enumerate(r)) + "</tr>"
    return f'<div class="tbl doc"><table><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table></div>'

def faq_html(faq):
    return '<div class="faq">' + "".join(
        f"<details><summary>{e(q)}</summary><p>{e(a)}</p></details>" for q, a in faq) + "</div>"

PAGES = []

def page(slug, title, desc, h1, lead, sections, faq=(), crumb=None, keywords=(), lang="en", cta="Download free",
         qa="Questions", more="More", name=""):
    PAGES.append(dict(slug=slug, title=title, desc=desc, h1=h1, lead=lead, lang=lang, cta=cta, qa=qa, more=more, name=name,
                      sections=sections, faq=list(faq), crumb=crumb, keywords=list(keywords)))

def steps(*items):
    return "<ol class=\"steps\">" + "".join(f"<li><span>{s}</span></li>" for s in items) + "</ol>"

def bullets(*items):
    return "<ul>" + "".join(f"<li>{s}</li>" for s in items) + "</ul>"

COMMON_FAQ = [
    ("Is Lockdot really free?", "Yes. It is open source under GPL-3.0. Every feature is free, with no trial, ads or account."),
    ("Does Lockdot send any data?", "No. It never connects to the internet on its own. Your PIN is stored only as a salted Argon2id hash on your computer."),
    ("What happens if I forget my PIN?", "Use the recovery code you saved during setup. Enter it on any lock screen to reset."),
    ("Can someone just kill Lockdot?", "Lockdot is a privacy lock for family, friends and coworkers. An admin can stop any app, and Lockdot shows you when it was stopped while apps were locked."),
]

HOW = steps("Download Lockdot and open it.", "Pick a PIN, pattern or password and save the recovery code.",
            "Tick the apps you want to lock. Done: opening one now asks for your PIN.")

# ---------------------------------------------------------------- platforms
for slug, os_name, extra, bio, kw in [
    ("app-lock-for-windows", "Windows", "Works on Windows 10 and 11. Unzip, run lockdot.exe. No installer, no admin rights needed.",
     "Windows Hello (fingerprint or face, where your PC supports it)",
     ["app lock for windows", "lock apps with password windows 11", "lock apps with password windows 10", "password protect exe", "applock for pc"]),
    ("app-lock-for-mac", "Mac", "Works on Intel and Apple silicon Macs. The first time, right-click the app and choose Open.",
     "Touch ID", ["lock apps with password mac", "applock for mac", "password protect an app on mac", "lock app with touch id mac"]),
    ("app-lock-for-linux", "Linux", "Works on Ubuntu, Fedora, Debian, Arch, openSUSE and others, on X11 and Wayland. Optional strict mode blocks locked apps before they even start.",
     "fprintd fingerprint readers", ["app lock for linux", "password protect application linux", "lock application ubuntu", "app locker linux"]),
]:
    page(slug, f"App Lock for {os_name}: Lock Any App with a PIN | Lockdot",
         f"Free app lock for {os_name}. Lock any app with a PIN, pattern, password or fingerprint, like on your phone. Open source, offline, no ads.",
         f"App lock for {os_name}.", f"Lock any {os_name} app with a PIN, pattern, password or {bio}. Free, open source and offline.",
         [("How it works on " + os_name, f"<p>{e(extra)}</p>" + HOW +
           "<p>When someone opens a locked app, Lockdot pauses it and shows a phone-style lock screen. The right PIN resumes it. Cancel closes it.</p>"),
          ("Everything included, free", table(LOCKDOT)),
          ("Why not a paid locker?", bullets(
              "Most desktop app lockers are paid or use one master password for everything.",
              "Lockdot gives every feature away, works on Linux, Windows and macOS, and lets each app have its own unlock method.",
              f'See the <a href="compare.html">full comparison</a>.'))],
         COMMON_FAQ, crumb="Platforms", keywords=kw)

page("app-lock-for-pc", "App Lock for PC: Free AppLock for Desktop | Lockdot",
     "The phone AppLock you know, for your PC. Lock apps with PIN, pattern, password or fingerprint on Windows, Mac and Linux. Free and open source.",
     "AppLock for PC.", "The app lock you use on your phone, now on your computer. Same PIN pad, same pattern, same fingerprint.",
     [("Familiar from your phone", bullets(
         "<b>Lock screen with a PIN pad and pattern grid</b>, like Android AppLock and iPhone Face ID lock.",
         "<b>Fingerprint</b>: Windows Hello, Touch ID or fprintd.",
         "<b>Intruder photo</b> after wrong tries.",
         "<b>Lock again</b> when the app closes or after a few minutes.",
         "<b>Guest mode</b> locks every app when you hand your computer to someone.")),
      ("Choose your system", '<div class="rel"><a href="app-lock-for-windows.html">Windows</a><a href="app-lock-for-mac.html">macOS</a><a href="app-lock-for-linux.html">Linux</a></div>'),
      ("Everything included, free", table(LOCKDOT))],
     COMMON_FAQ, crumb="Platforms", keywords=["applock for pc", "app lock for laptop", "app lock desktop", "phone style app lock computer"])

# ---------------------------------------------------------------- features
page("password-protect-apps", "How to Password Protect Any App (Free) | Lockdot",
     "Password protect any app on Windows, Mac or Linux in 30 seconds. Free, open source, works offline. PIN, pattern or password.",
     "Password protect any app.", "Put a password, PIN or pattern on any program in about 30 seconds. No account, no ads.",
     [("Steps", HOW),
      ("Give one app its own password", steps("Open Lockdot and tap the app.", "Under <b>Own unlock method</b>, tap <b>Set</b>.",
                                            "Pick PIN, pattern or password and enter it twice.") +
       "<p>That app now opens with its own secret. Your main PIN still works too, so you can never lock yourself out.</p>"),
      ("Good to know", bullets("Locked apps are paused, not killed, so nothing is lost.",
                               "A wrong try counts toward a lockout that grows longer each time.",
                               "Lockdot never stores your password, only a salted Argon2id hash."))],
     COMMON_FAQ, crumb="Guides", keywords=["password protect app", "lock program with password", "put password on application"])

page("lock-apps-with-fingerprint", "Lock Apps with Fingerprint on PC and Mac | Lockdot",
     "Unlock locked apps with Windows Hello, Touch ID or a Linux fingerprint reader. Free and open source app lock.",
     "Lock apps with your fingerprint.", "Touch to unlock, like on your phone. Windows Hello, Touch ID and fprintd are supported.",
     [("Set up", steps("Set up your fingerprint in your system settings first.", "In Lockdot, open <b>Security</b> and turn on <b>Fingerprint</b>.",
                       "Next time a locked app opens, the lock screen asks for your finger. Your PIN always works as a backup.")),
      ("Supported readers", bullets("<b>Windows</b>: Windows Hello fingerprint or face.", "<b>macOS</b>: Touch ID.",
                                    "<b>Linux</b>: any reader that works with fprintd (GNOME and KDE fingerprint settings use it)."))],
     COMMON_FAQ, crumb="Guides", keywords=["lock apps with fingerprint pc", "lock app touch id mac", "windows hello app lock"])

page("guest-mode-shared-computer", "Guest Mode for a Shared Computer: Lock Every App | Lockdot",
     "Lending your laptop? Guest mode locks every app at once. Leaving Guest needs your PIN. Free app lock for Windows, Mac and Linux.",
     "Guest mode for your computer.", "Hand your laptop to a friend or a child without worrying about your chats, mail or photos.",
     [("How it works", bullets("Switch to the <b>Guest</b> profile from the tray or the app. Every app is locked.",
                               "Switching to Guest needs no PIN. Leaving Guest does.",
                               "Use <b>Work</b> and <b>Personal</b> profiles to lock different sets of apps.")),
      ("Lock games on school nights", "<p>Give any app a schedule, for example lock games on weekdays 18:00 to 08:00. Outside that window it opens freely.</p>")],
     COMMON_FAQ, crumb="Guides", keywords=["guest mode laptop", "lock apps for kids pc", "shared computer privacy"])

# ---------------------------------------------------------------- install / update / uninstall
REPO = "https://github.com/saikatnjm/Lockdot"
REL = f"{REPO}/releases"
page("guide", "How Lockdot works: every feature explained | Lockdot",
     "A plain guide to every Lockdot feature: locking apps, profiles, unlock methods, lock-again rules, schedules, decoy screen, intruder photo, pause, strict mode and updates.",
     "How Lockdot works.", "Every feature in one place, in plain words. You don't need all of them: tick a few apps and Lockdot works.",
     [("The basics|basics", "<p>Lockdot runs quietly in the background. When you open an app you locked, Lockdot freezes it and asks for your PIN, pattern or password. "
       "Get it right and the app carries on. Close the lock screen and the app stays frozen, or closes if it had only just started.</p>"
       + steps("Open Lockdot and go to <b>Apps</b>.", "Switch on the apps you want to lock. They move to the <b>Locked</b> list.",
               "That's it. Open one of them to see the lock screen.")),
      ("Locking apps|apps", bullets(
          "<b>Switch</b> next to an app: lock or unlock that one app.",
          "<b>Lock all / Unlock all</b> next to a list heading: flip every app in that list at once. If you typed in the search box, only the apps you see are changed.",
          "<b>Search apps</b>: find an app quickly by name.",
          "Tap an app's name to open its own settings (below).")),
      ("Profiles: Personal, Work, Guest|profiles", "<p>A profile is a list of locked apps. Only one profile is on at a time; tap a chip at the top of <b>Apps</b> to switch.</p>" + bullets(
          "<b>Personal</b>: your everyday list, for example chats, photos and your browser.",
          "<b>Work</b>: a different list for work hours, for example lock personal chats while keeping work apps open.",
          "<b>Guest</b>: for when you hand your computer to someone. It locks every app you locked in any profile, all at once. "
          "Going into Guest needs no PIN, so it's quick. Leaving Guest needs your PIN, so the other person can't.")),
      ("One app's settings|app-settings", bullets(
          "<b>Only lock at certain times</b>: for example lock games from 20:00 to 07:00. Outside those hours the app opens freely.",
          "<b>Lock again after unlocking</b>: how long this app stays open after you unlock it. <b>Default</b> uses the general setting in Security.",
          "<b>Own unlock method</b>: give this app its own PIN, pattern or password. Your main one still works for it too.")),
      ("Unlock methods|unlock", bullets(
          "<b>Unlock method</b>: PIN, pattern or password. You can change it any time in <b>Security</b>; it asks for the current one first.",
          "<b>Fingerprint</b>: if your computer has a fingerprint reader set up, you can unlock with your finger instead.",
          "<b>Recovery code</b>: a long code you saved during setup. Forgot your PIN? Use the code on any lock screen to set a new one. "
          "<b>New code</b> makes a fresh code and the old one stops working.")),
      ("Lock again|lock-again", "<p>After you unlock an app, when should it lock again?</p>" + bullets(
          "<b>When the app is closed</b>: the next time you open it, it asks again.",
          "<b>When the screen locks or sleeps</b>: everything you unlocked locks again.",
          "<b>Lock again after unlocking</b>: a timer: never, 1 minute, 5, 15 or an hour.",
          "<b>Close the app instead of freezing it</b>: when an open app is locked again, close it rather than freeze it.",
          "<b>Lock again</b> on the green card (or Ctrl+Alt+K, or <code>lockdot lock-all</code>): lock every app you unlocked, right now. "
          "The button only shows while a locked app is open and unlocked.")),
      ("Protection|protection", bullets(
          "<b>Ask for PIN to open Lockdot</b>: nobody can open Lockdot's settings, pause or quit it without your PIN.",
          "<b>Wrong tries before a waiting time</b>: after 3, 5 or 10 wrong tries, the lock screen makes you wait. Each time it happens again, the wait doubles.",
          "<b>Intruder photo</b>: when that happens, Lockdot takes a webcam photo. Photos stay on this computer and show up in <b>Activity</b>.",
          "<b>Decoy screen</b>: a locked app first looks frozen, as if it crashed, with no sign of a lock. Press and hold the title to get the real lock screen.",
          "<b>Start when I log in</b>: protection turns on by itself every time you log in.",
          "<b>Pause protection</b>: everything unlocks for 15 minutes or an hour, then locks again by itself. <b>Resume</b> ends it early.",
          "<b>Strict mode</b> (Linux, optional): blocks locked apps before they even start, instead of freezing them a moment later. "
          "Turn it on once with <code>sudo lockdot-helper install</code>.")),
      ("The top-bar icon|tray", "<p>While protection is on, Lockdot shows a small icon in the top bar (on GNOME this needs the AppIndicator extension). "
       "Its menu opens Lockdot, locks your unlocked apps again (<b>Lock again now</b>), shows waiting lock screens, turns <b>Guest mode</b> on or off, or quits. "
       "Closing the Lockdot window does not stop protection; only <b>Quit Lockdot…</b> does, and it asks for your PIN.</p>"),
      ("Activity|activity", "<p>A list of what happened: apps unlocked, wrong tries, waiting times, intruder photos, profile changes, and if Lockdot was stopped. "
       "It never leaves your computer.</p>"),
      ("Updates|updates", "<p>In <b>About</b>, <b>Check now</b> looks for a new version and shows what's new. Nothing changes until you tap <b>Update now</b>. "
       f'<b>All versions</b> lets you go back to an earlier one. Full steps are on the <a href="install.html">install and update page</a>.</p>')],
     [("Do I need to use all of this?", "No. Lock a few apps and you're done. Everything else is optional."),
      ("What's the difference between Lock all and Lock again?", "Lock all switches every app in a list to locked, for good. Lock again only re-locks apps you unlocked a moment ago; your list doesn't change."),
      ("Does closing the window turn Lockdot off?", "No. Protection keeps running in the background. Only Quit Lockdot, with your PIN, stops it.")],
     keywords=["lockdot guide", "how to use lockdot", "app lock help"])

page("under-the-hood", "Under the hood: how Lockdot protects your apps | Lockdot",
     "Technical details of Lockdot: Argon2id PIN hashing, process freezing with SIGSTOP and NtSuspendProcess, fanotify strict mode, local-only IPC, lockout back-off, tamper detection and verified updates.",
     "Under the hood.", "How Lockdot actually protects your apps, for people who want the details. All of it is open source: every claim here can be checked in the code.",
     [("The pieces|pieces", bullets(
          "<b>lockdotd</b>: the engine. A small background process, written in Rust, that runs as you (not as root). It watches for locked apps, freezes them and opens the lock screen.",
          "<b>lockdot</b>: the window you see (settings and lock screen), built with the Slint toolkit. It never decides who gets in; it only asks the engine.",
          "<b>lockdot-helper</b> (Linux, optional): a tiny root service for <b>strict mode</b>. Off unless you install it.",
          "No server, no account, no telemetry. The only network request Lockdot ever makes is <b>Check now</b> in About, to GitHub.")),
      ("Your PIN is never stored|secret", "<p>Lockdot does not encrypt or save your PIN, pattern or password. It stores a one-way <b>Argon2id</b> hash "
       "(the winner of the Password Hashing Competition, recommended by OWASP) with a random 16-byte salt from the operating system's secure random source.</p>" + bullets(
          "Parameters: 19 MiB of memory, 2 passes, 1 lane (OWASP's minimum recommendation for Argon2id). Each guess costs real memory and time, which makes guessing in bulk slow and expensive.",
          "The hash is stored in PHC string format in <code>config.toml</code>. Checking a guess means hashing it again and comparing; the PIN itself is never written anywhere.",
          "The recovery code and each app's own PIN are hashed the same way.",
          "A PIN is short by nature, so the real defence against guessing is the back-off below, plus file permissions that keep other users out.")),
      ("How an app gets locked|freeze", "<p>The engine keeps a list of running processes and matches them against your locked apps by the real program file (path and name, after following links), by the Linux control group for Flatpak and Snap apps, and by the app bundle on macOS.</p>" + bullets(
          "<b>Detection</b>: when something is locked, the engine checks for new processes every 120 ms (once a second when nothing is locked). The first check is just the newest process ID, so an idle check costs almost nothing.",
          "<b>Freezing</b>: a matching process, and the processes it starts, are paused at once. Linux and macOS: <code>SIGSTOP</code>, later <code>SIGCONT</code>. Windows: <code>NtSuspendProcess</code> / <code>NtResumeProcess</code>. A frozen app can't draw, read files or send anything until you unlock it.",
          "<b>The lock screen</b> is a separate window that sends your entry to the engine. Right: the app resumes. Cancel: it stays frozen, or is closed if it had only just started.",
          "<b>Lock again</b>: on app exit, on screen lock or sleep (from the desktop's session signals), after a timer, or now from the tray, the button or <code>lockdot lock-all</code>.")),
      ("Strict mode: block before start|strict", "<p>Without the helper, an app may get a moment of CPU time before it is frozen. With strict mode on (Linux), "
       "<code>lockdot-helper</code> uses the kernel's <b>fanotify</b> with <code>FAN_OPEN_EXEC_PERM</code>: the kernel pauses every start of a locked program "
       "<i>before</i> it runs and waits for the helper's answer. The helper asks your engine to unlock, then lets the start go ahead or refuses it.</p>"
       "<p>The helper runs as a systemd service and only does this one job. Install it with <code>sudo lockdot-helper install</code>, remove it with <code>sudo lockdot-helper uninstall</code>.</p>"),
      ("Talking to the engine|ipc", bullets(
          "The window and the engine talk over a local socket only: a Unix socket in your runtime folder with mode <code>0600</code> (Linux, macOS), a named pipe on Windows. Nothing listens on the network.",
          "Messages are JSON lines. Anything that weakens protection (pause, quit, changing the PIN, leaving Guest) must carry your secret, which the engine checks against the hash.",
          "Settings live in <code>config.toml</code> (mode <code>0600</code>), in folders with mode <code>0700</code>, so other user accounts can't read or change them.")),
      ("Guessing is slowed down|lockout", bullets(
          "After 3, 5 or 10 wrong tries (your choice), the lock screen makes you wait 30 seconds.",
          "Each further lockout doubles the wait, up to 15 minutes. The engine enforces this, not the window, so closing and reopening the lock screen doesn't reset it.",
          "Optional <b>intruder photo</b>: one webcam frame at a lockout, saved only in Lockdot's local data folder.")),
      ("If someone stops Lockdot|tamper", "<p>Lockdot is a privacy lock, not a security boundary against the computer's owner: anyone with admin rights, or who can run commands as you, can end any process. "
       "What Lockdot does is make that visible.</p>" + bullets(
          "While running, the engine keeps a marker file with a timestamp. A normal stop removes it; a force-kill or crash leaves it behind.",
          "If the engine starts and finds a marker newer than the last boot, it was killed. You see <b>Protection was stopped</b> in Activity and a warning in the window.",
          "Quitting from the tray or the window always asks for your PIN.")),
      ("Updates are checked|updates", bullets(
          "<b>Check now</b> asks GitHub's releases API what's new. Nothing downloads until you tap <b>Update now</b>.",
          "On a Linux user install, the archive is checked against the SHA-256 digest GitHub publishes for it, and the new program must report the expected version, before anything is replaced. Files are swapped by atomic rename.",
          "Other installs open the release page and you update by hand. You can always go back to an older version.")),
      ("Why Rust|rust", "<p>The engine, helper and window are written in Rust, which rules out whole classes of memory bugs (buffer overflows, use-after-free) "
       "that often turn into security holes in C and C++ programs. The engine is about 2.4 MB, so it stays light in the background.</p>"),
      ("Check it yourself|source", f'<p>Everything above is in the <a href="{REPO}">source code</a> under GPL-3.0: hashing in <code>crates/core/src/secret.rs</code>, '
       "freezing in <code>crates/daemon/src/os/</code>, strict mode in <code>crates/helper/</code>. Found a problem? "
       f'<a href="{REPO}/issues">Open an issue</a>.</p>')],
     [("Is Lockdot encryption?", "No. Lockdot locks access to apps; it doesn't encrypt their files. For files at rest, use full-disk encryption (BitLocker, FileVault, LUKS) alongside Lockdot."),
      ("Can someone just kill Lockdot?", "Someone with admin rights, or who can run commands as you, can. Lockdot can't stop that, but it records it and warns you the next time it starts."),
      ("Does Lockdot need root?", "No. Only the optional strict mode helper on Linux runs as root, and only for blocking starts.")],
     keywords=["lockdot security", "argon2id", "how app lock works", "app locker under the hood"])

page("install", "Install, Update or Uninstall Lockdot (Windows, Mac, Linux) | Lockdot",
     "How to install Lockdot on Windows, macOS and Linux, update it when you choose, go back to an older version, and remove it completely.",
     "Install, update, uninstall.", "Everything in one place. Updates are always your choice: Lockdot never updates itself without asking.",
     [("Install", "<h3>Linux: Ubuntu, Debian, Mint</h3>" + steps(
          f'Download <b>lockdot_&lt;version&gt;_amd64.deb</b> from the <a href="{REL}/latest">latest release</a>.',
          "Open it with your software centre, or run <code>sudo apt install ./lockdot_*.deb</code>.",
          "Open <b>Lockdot</b> from your app menu and set a PIN.")
       + "<h3>Linux: any distro (Fedora, Arch, openSUSE…)</h3>" + steps(
          "Download <b>lockdot-&lt;version&gt;-linux-x86_64.tar.gz</b> and unpack it.",
          "In the folder, run <code>./install.sh</code>. No root needed: it installs to <code>~/.local/bin</code> and starts the engine at login.",
          "Open <b>Lockdot</b> from your app menu.")
       + "<h3>Windows 10 and 11</h3>" + steps(
          "Download <b>lockdot-&lt;version&gt;-windows-x86_64.zip</b> and unzip it.",
          "Right-click <b>install.ps1</b>, then <b>Run with PowerShell</b>. No admin rights needed.",
          "Open <b>Lockdot</b> from the Start menu.")
       + "<h3>macOS 11 and newer</h3>" + steps(
          "Download <b>lockdot-&lt;version&gt;-macos-universal.zip</b> and unzip it.",
          "Drag <b>Lockdot.app</b> into Applications.",
          "The first time, right-click it and choose <b>Open</b> (the app is not notarised yet).")),
      ("Update, when you want to", steps(
          "Open Lockdot, go to <b>About</b>, tap <b>Check now</b>.",
          "If a new version is out, you see what's new in it. Nothing changes yet.",
          "Tap <b>Update now</b> if you want it. Your PIN, settings and locked apps stay as they are.")
       + "<p>On a Linux install from the tar.gz, Lockdot downloads the update, checks it against GitHub's SHA-256 checksum, and restarts itself. "
         "On the .deb, Windows and macOS it opens the download page, and you install the new version the same way as above.</p>"
         "<p>Lockdot only goes online when you tap <b>Check now</b>. There is no background update check.</p>"),
      ("Go back to an older version", steps(
          "In <b>About</b>, tap <b>All versions</b>.",
          "Read what changed in each version and tap <b>Go back</b> on the one you want.",
          f'Or download any version by hand from the <a href="{REL}">releases page</a> and install it as above.')),
      ("Uninstall", "<h3>Linux (.deb)</h3><p><code>sudo apt remove lockdot</code></p>"
       "<h3>Linux (tar.gz)</h3><p>Run <code>./uninstall.sh</code> from the unpacked folder. Add <code>--purge</code> to also delete your settings. "
       "If you turned on strict mode, first run <code>sudo lockdot-helper uninstall</code>.</p>"
       "<h3>Windows</h3><p>Right-click <b>uninstall.ps1</b> in the unzipped folder, then <b>Run with PowerShell</b>. "
       "Settings stay in <code>%APPDATA%\\lockdot</code>; delete that folder to remove them too.</p>"
       "<h3>macOS</h3><p>Quit Lockdot, drag <b>Lockdot.app</b> to the Bin, and delete "
       "<code>~/Library/LaunchAgents/io.github.saikatnjm.lockdotd.plist</code>. Settings are in <code>~/Library/Application Support/lockdot</code>.</p>"
       "<p>To stop protection without removing anything, open Lockdot, go to Security and tap <b>Quit Lockdot</b> (it asks for your PIN).</p>")],
     [("Does Lockdot update itself?", "No. It checks only when you tap Check now, shows what's new, and installs only if you choose to."),
      ("Can I go back to an older version?", "Yes. About, All versions, then Go back. Or download any version from GitHub Releases."),
      ("Do I lose my settings when I update or uninstall?", "Updates keep everything. Uninstalling keeps your settings unless you delete the settings folder (or use --purge on Linux).")],
     crumb="Guides", keywords=["install lockdot", "uninstall app lock", "update lockdot"])

# ---------------------------------------------------------------- more keywords
page("app-lock-for-ubuntu", "App Lock for Ubuntu: Lock Apps with a PIN | Lockdot",
     "Lock apps on Ubuntu with a PIN, pattern, password or fingerprint. Free .deb, works on GNOME (X11 and Wayland). Open source, offline.",
     "App lock for Ubuntu.", "Install the .deb, pick a PIN, tick your apps. Works on Ubuntu 22.04, 24.04 and newer, on X11 and Wayland.",
     [("Install on Ubuntu", steps("Download <b>lockdot_amd64.deb</b> from the latest release.", "Open it with App Center, or run <code>sudo apt install ./lockdot_*.deb</code>.",
                                  "Open <b>Lockdot</b> from your app menu, set a PIN and tick the apps to lock.")),
      ("Ubuntu notes", bullets("The tray icon uses AppIndicator, which Ubuntu turns on by default.",
                               "Fingerprint unlock works with any reader set up in Settings, Users (fprintd).",
                               "Ctrl+Alt+K locks your unlocked apps again at once (Lockdot can add the GNOME shortcut for you).",
                               "Optional strict mode blocks locked apps before they start: <code>sudo lockdot-helper install</code>.")),
      ("Everything included, free", table(LOCKDOT))],
     COMMON_FAQ, crumb="Platforms", keywords=["app lock ubuntu", "lock application ubuntu", "password protect app ubuntu"])

page("app-lock-for-windows-11", "App Lock for Windows 11: Free Password Lock for Apps | Lockdot",
     "Lock any app on Windows 11 or 10 with a PIN, pattern, password or Windows Hello. Free, open source, no admin rights, no account.",
     "App lock for Windows 11.", "Put a PIN, pattern, password or Windows Hello on any Windows 11 app. No installer, no admin rights, no account.",
     [("Set up in a minute", steps("Download the Windows zip from the latest release and unzip it.", "Run <b>lockdot.exe</b>, pick a PIN and save the recovery code.",
                                   "Tick the apps to lock. Windows Hello works if your PC has a fingerprint reader or face camera.")),
      ("Why not Windows' own tools?", bullets("Microsoft Family Safety needs a Microsoft account and is made for parents and kids.",
                                              "AppLocker policies are IT admin rules, not a lock screen with a PIN.",
                                              'Lockdot asks for your PIN every time a locked app opens. <a href="family-safety-vs-lockdot.html">Full comparison</a>.')),
      ("Everything included, free", table(LOCKDOT))],
     COMMON_FAQ, crumb="Platforms", keywords=["app lock windows 11", "lock apps with password windows 11", "windows hello app lock"])

page("open-source-app-locker", "Open Source App Locker for Desktop (GPL-3.0) | Lockdot",
     "Lockdot is a fully open-source app locker for Linux, Windows and macOS, written in Rust. Read the code, build it yourself, no telemetry.",
     "An open-source app locker.", "Every line is public under GPL-3.0. Read it, build it, audit it. No telemetry, no account, no ads.",
     [("Why open source matters for a lock", bullets("You can check that your PIN is only stored as a salted Argon2id hash.",
                                                     "You can confirm it never goes online on its own: only when you tap Check for updates.",
                                                     "Anyone can fix bugs or port it. Nobody can lock features behind a paywall later.")),
      ("Built in Rust", bullets("A small engine (about 5 MB of memory) watches for locked apps and pauses them.",
                                "The interface uses Slint with software rendering, so it stays light.",
                                'Tested on Ubuntu, Debian, Fedora, Arch, openSUSE, Windows and macOS on every change. <a href="https://github.com/saikatnjm/Lockdot">Source on GitHub</a>.')),
      ("Everything included, free", table(LOCKDOT))],
     COMMON_FAQ, crumb="Guides", keywords=["open source app locker", "app locker github", "rust app locker"])

page("lock-apps-for-kids", "Lock Games and Apps for Kids on PC | Lockdot",
     "Lock games and apps on a shared PC by time and day, or hand it over in Guest mode. Free app lock for Windows, Mac and Linux.",
     "Lock games and apps for kids.", "Lock games on school nights, keep your mail and chats private, and hand the computer over without worry.",
     [("Lock by schedule", steps("Open Lockdot and tap the game or app.", "Turn on <b>Only lock at certain times</b>.",
                                 "Pick the days and hours, for example weekdays 18:00 to 08:00.") +
       "<p>Outside that window the app opens normally.</p>"),
      ("Lock everything at once", bullets("Switch to the <b>Guest</b> profile: every app you chose is locked.",
                                          "Leaving Guest needs your PIN.",
                                          "After a few wrong tries Lockdot waits longer each time, and can take an intruder photo.")),
      ("Good to know", "<p>Lockdot is a privacy lock, not full parental control: it does not block websites or count screen time. Pair it with your system's parental tools for that.</p>")],
     COMMON_FAQ, crumb="Guides", keywords=["lock games pc kids", "lock apps for kids windows", "schedule app lock"])

BN_FAQ = [
    ("Lockdot কি একদম ফ্রি?", "হ্যাঁ। এটা GPL-3.0 লাইসেন্সে ওপেন সোর্স। সব ফিচার ফ্রি, কোনো ট্রায়াল, বিজ্ঞাপন বা অ্যাকাউন্ট নেই।"),
    ("এটা কি ইন্টারনেটে কোনো ডেটা পাঠায়?", "না। এটা নিজে থেকে কখনো ইন্টারনেটে যায় না। আপনার PIN শুধু একটা নিরাপদ হ্যাশ হিসেবে আপনার কম্পিউটারেই থাকে।"),
    ("PIN ভুলে গেলে কী করব?", "সেটআপের সময় যে রিকভারি কোড দেওয়া হয়, সেটা লক স্ক্রিনে দিয়ে নতুন PIN বসাতে পারবেন।"),
    ("কোন কোন কম্পিউটারে চলে?", "Linux (Ubuntu, Fedora, Debian, Arch ইত্যাদি), Windows 10/11 এবং macOS-এ চলে।"),
]
page("app-lock-bangla", "কম্পিউটারে অ্যাপ লক: ফ্রি অ্যাপ লক Windows, Mac, Linux | Lockdot",
     "ফোনের মতো কম্পিউটারের যেকোনো অ্যাপ PIN, প্যাটার্ন, পাসওয়ার্ড বা ফিঙ্গারপ্রিন্ট দিয়ে লক করুন। Windows, Mac ও Linux-এর জন্য ফ্রি ও ওপেন সোর্স।",
     "কম্পিউটারে অ্যাপ লক।", "ফোনে যেমন অ্যাপ লক করেন, কম্পিউটারেও ঠিক তেমন। PIN, প্যাটার্ন, পাসওয়ার্ড বা ফিঙ্গারপ্রিন্ট দিয়ে যেকোনো অ্যাপ লক করুন। একদম ফ্রি।",
     [("কীভাবে কাজ করে", steps("Lockdot ডাউনলোড করে খুলুন।", "একটা PIN, প্যাটার্ন বা পাসওয়ার্ড বেছে নিন, রিকভারি কোড সংরক্ষণ করুন।",
                              "যে অ্যাপগুলো লক করতে চান সেগুলোতে টিক দিন। এখন কেউ সেই অ্যাপ খুললেই PIN চাইবে।")),
      ("যা যা পাবেন, সব ফ্রি", bullets("<b>প্রতিটা অ্যাপের আলাদা লক:</b> চাইলে কোনো অ্যাপে আলাদা PIN বা প্যাটার্ন দিন।",
                                     "<b>সময় ধরে লক:</b> যেমন স্কুলের দিনে সন্ধ্যার পর গেম লক।",
                                     "<b>গেস্ট মোড:</b> কম্পিউটার কাউকে দেওয়ার আগে এক ক্লিকে সব অ্যাপ লক।",
                                     "<b>ইনট্রুডার ছবি:</b> কয়েকবার ভুল PIN দিলে ওয়েবক্যামে ছবি, শুধু আপনার কম্পিউটারেই থাকে।",
                                     "<b>ডিকয় স্ক্রিন:</b> লক করা অ্যাপ প্রথমে ভুয়া \"not responding\" বক্স দেখায়।",
                                     "<b>অফলাইন:</b> কোনো অ্যাকাউন্ট, বিজ্ঞাপন বা ট্র্যাকিং নেই।")),
      ("Windows, Mac ও Linux", '<div class="rel"><a href="app-lock-for-windows.html">Windows</a><a href="app-lock-for-mac.html">macOS</a><a href="app-lock-for-linux.html">Linux</a><a href="app-lock-for-ubuntu.html">Ubuntu</a></div>')],
     BN_FAQ, crumb=None, keywords=["কম্পিউটারে অ্যাপ লক", "পিসিতে অ্যাপ লক", "app lock bangla"], lang="bn", cta="ফ্রি ডাউনলোড",
     qa="প্রশ্ন ও উত্তর", more="অন্য ভাষায়", name="বাংলা")

# Local-language landing pages. Facts match LOCKDOT; no claim of "encryption".
LANGS = [
 dict(code="es", slug="bloquear-aplicaciones-con-contrasena", name="Español",
  title="Bloquear aplicaciones con contraseña en PC: gratis, Windows, Mac y Linux | Lockdot",
  desc="Bloquea cualquier aplicación del ordenador con PIN, patrón, contraseña o huella, como en el móvil. Hecho en Rust, gratis, de código abierto y muy ligero.",
  h1="Bloquea cualquier aplicación del ordenador.", cta="Descargar gratis",
  lead="Como el bloqueo de apps del móvil, pero en tu PC. PIN, patrón, contraseña o huella. Hecho en Rust, gratis y sin conexión.",
  how="Cómo funciona", steps=["Descarga Lockdot y ábrelo.", "Elige un PIN, un patrón o una contraseña, y guarda el código de recuperación.", "Marca las apps que quieres proteger. Cuando alguien abra una, Lockdot pedirá tu PIN."],
  why="Por qué Lockdot", whys=["<b>Hecho en Rust:</b> un lenguaje con seguridad de memoria, sin la clase de fallos que suelen aprovechar los atacantes.", "<b>Tu PIN nunca se guarda:</b> solo se guarda un hash Argon2id con sal, el estándar actual para contraseñas.", "<b>Muy ligero:</b> unos 5 MB de memoria para el motor y una descarga de 6 a 13 MB.", "<b>Código abierto (GPL-3.0):</b> cualquiera puede revisar el código.", "<b>Sin conexión:</b> sin cuenta, sin nube, sin anuncios, sin rastreo."],
  feat="Todo incluido, gratis", feats=["Un método de desbloqueo distinto para cada app", "Bloqueo por horario, por ejemplo los juegos entre semana", "Modo invitado: bloquea todo con un clic", "Foto del intruso tras varios intentos fallidos", "Pantalla señuelo de \"no responde\"", "Windows Hello, Touch ID y lector de huellas en Linux"],
  qa="Preguntas frecuentes", more="Otros idiomas",
  faq=[("¿Lockdot es gratis?", "Sí, completamente. Es código abierto (GPL-3.0): sin pruebas, anuncios ni cuentas."), ("¿Envía mis datos a internet?", "No. Nunca se conecta por su cuenta; solo cuando pulsas Buscar actualizaciones."), ("¿Y si olvido el PIN?", "Usa el código de recuperación que te dio la instalación, en la propia pantalla de bloqueo."), ("¿En qué sistemas funciona?", "Windows 10 y 11, macOS 11 o posterior, y Linux (Ubuntu, Fedora, Debian, Arch y más).")]),
 dict(code="pt", slug="bloquear-aplicativos-com-senha", name="Português",
  title="Bloquear aplicativos com senha no PC: grátis para Windows, Mac e Linux | Lockdot",
  desc="Bloqueie qualquer aplicativo do computador com PIN, padrão, senha ou digital, como no celular. Feito em Rust, grátis, de código aberto e muito leve.",
  h1="Bloqueie qualquer aplicativo do computador.", cta="Baixar grátis",
  lead="Igual ao bloqueio de apps do celular, só que no PC. PIN, padrão, senha ou digital. Feito em Rust, grátis e offline.",
  how="Como funciona", steps=["Baixe o Lockdot e abra.", "Escolha um PIN, padrão ou senha e guarde o código de recuperação.", "Marque os apps que quer proteger. Quando alguém abrir um deles, o Lockdot pede o seu PIN."],
  why="Por que o Lockdot", whys=["<b>Feito em Rust:</b> uma linguagem com segurança de memória, sem a classe de falhas que atacantes costumam explorar.", "<b>Seu PIN nunca é guardado:</b> só fica um hash Argon2id com sal, o padrão atual para senhas.", "<b>Muito leve:</b> cerca de 5 MB de memória para o motor e download de 6 a 13 MB.", "<b>Código aberto (GPL-3.0):</b> qualquer pessoa pode conferir o código.", "<b>Offline:</b> sem conta, sem nuvem, sem anúncios, sem rastreamento."],
  feat="Tudo incluído, grátis", feats=["Um método de desbloqueio diferente para cada app", "Bloqueio por horário, por exemplo jogos em dias de aula", "Modo convidado: bloqueia tudo com um clique", "Foto do intruso após tentativas erradas", "Tela falsa de \"não está respondendo\"", "Windows Hello, Touch ID e leitor de digital no Linux"],
  qa="Perguntas frequentes", more="Outros idiomas",
  faq=[("O Lockdot é grátis?", "Sim, totalmente. É código aberto (GPL-3.0): sem teste, anúncios ou conta."), ("Ele envia meus dados para a internet?", "Não. Ele nunca se conecta sozinho; só quando você toca em Procurar atualizações."), ("E se eu esquecer o PIN?", "Use o código de recuperação da instalação, na própria tela de bloqueio."), ("Em quais sistemas funciona?", "Windows 10 e 11, macOS 11 ou mais novo e Linux (Ubuntu, Fedora, Debian, Arch e outros).")]),
 dict(code="zh-CN", slug="diannao-ruanjian-suo", name="简体中文",
  title="电脑软件加锁：免费给 Windows、Mac、Linux 应用设置密码 | Lockdot",
  desc="像手机应用锁一样，用 PIN、图案、密码或指纹锁住电脑上的任何软件。Rust 编写，免费开源，极其轻量，完全离线。",
  h1="给电脑上的任何软件加锁。", cta="免费下载",
  lead="手机上的应用锁，现在用在电脑上。PIN、图案、密码或指纹解锁。Rust 编写，免费，离线可用。",
  how="使用方法", steps=["下载并打开 Lockdot。", "选择 PIN、图案或密码，并保存恢复码。", "勾选要保护的软件。有人打开时，Lockdot 会要求输入你的 PIN。"],
  why="为什么选择 Lockdot", whys=["<b>Rust 编写：</b>内存安全的语言，从根本上避免攻击者常利用的一类漏洞。", "<b>从不保存你的 PIN：</b>只保存加盐的 Argon2id 哈希，这是当前的密码存储标准。", "<b>极其轻量：</b>后台引擎约占 5 MB 内存，下载仅 6–13 MB。", "<b>开源（GPL-3.0）：</b>任何人都可以审查代码。", "<b>完全离线：</b>无需账号，没有云端、广告或追踪。"],
  feat="全部功能，永久免费", feats=["每个软件可设置不同的解锁方式", "按时间段加锁，例如上学日锁住游戏", "访客模式：一键锁住全部软件", "多次输错后拍下入侵者照片", "伪装成“未响应”的诱饵界面", "支持 Windows Hello、Touch ID 和 Linux 指纹"],
  qa="常见问题", more="其他语言",
  faq=[("Lockdot 免费吗？", "完全免费。它以 GPL-3.0 开源，没有试用期、广告或账号。"), ("会把我的数据传到网上吗？", "不会。它从不自行联网，只有在你点击“检查更新”时才会访问 GitHub。"), ("忘记 PIN 怎么办？", "在锁屏界面输入安装时得到的恢复码即可重设。"), ("支持哪些系统？", "Windows 10/11、macOS 11 及以上，以及 Linux（Ubuntu、Fedora、Debian、Arch 等）。")]),
 dict(code="ru", slug="parol-na-programmu", name="Русский",
  title="Пароль на программу: бесплатная блокировка приложений Windows, Mac, Linux | Lockdot",
  desc="Поставьте PIN, графический ключ, пароль или отпечаток на любую программу компьютера, как на телефоне. Написано на Rust, бесплатно, с открытым кодом, очень легкое.",
  h1="Пароль на любую программу.", cta="Скачать бесплатно",
  lead="Блокировка приложений как на телефоне, но на компьютере. PIN, графический ключ, пароль или отпечаток. Написано на Rust, бесплатно и без интернета.",
  how="Как это работает", steps=["Скачайте и откройте Lockdot.", "Выберите PIN, графический ключ или пароль и сохраните код восстановления.", "Отметьте программы, которые нужно защитить. Когда кто-то откроет одну из них, Lockdot попросит ваш PIN."],
  why="Почему Lockdot", whys=["<b>Написано на Rust:</b> язык с безопасной работой с памятью, без целого класса уязвимостей, которыми обычно пользуются атакующие.", "<b>PIN нигде не хранится:</b> хранится только соленый хеш Argon2id, современный стандарт для паролей.", "<b>Очень легкое:</b> около 5 МБ памяти для движка и загрузка 6–13 МБ.", "<b>Открытый код (GPL-3.0):</b> код может проверить любой.", "<b>Без интернета:</b> без аккаунта, облака, рекламы и слежки."],
  feat="Все включено, бесплатно", feats=["Свой способ разблокировки для каждой программы", "Блокировка по расписанию, например игр в будни", "Гостевой режим: заблокировать все одним нажатием", "Фото злоумышленника после неверных попыток", "Экран-приманка «не отвечает»", "Windows Hello, Touch ID и сканер отпечатков в Linux"],
  qa="Частые вопросы", more="Другие языки",
  faq=[("Lockdot бесплатный?", "Да, полностью. Открытый код (GPL-3.0): без пробного периода, рекламы и аккаунта."), ("Отправляет ли он мои данные в интернет?", "Нет. Он никогда не выходит в сеть сам, только когда вы нажимаете «Проверить обновления»."), ("Что если я забуду PIN?", "Введите код восстановления, полученный при установке, прямо на экране блокировки."), ("На каких системах работает?", "Windows 10 и 11, macOS 11 и новее, Linux (Ubuntu, Fedora, Debian, Arch и другие).")]),
 dict(code="de", slug="programme-mit-passwort-sperren", name="Deutsch",
  title="Programme mit Passwort sperren: kostenlos für Windows, Mac, Linux | Lockdot",
  desc="Sperre jedes Programm am Computer mit PIN, Muster, Passwort oder Fingerabdruck, wie am Handy. In Rust geschrieben, kostenlos, Open Source und sehr leicht.",
  h1="Jedes Programm mit Passwort sperren.", cta="Kostenlos herunterladen",
  lead="Die App-Sperre vom Handy, jetzt am Computer. PIN, Muster, Passwort oder Fingerabdruck. In Rust geschrieben, kostenlos und offline.",
  how="So funktioniert es", steps=["Lade Lockdot herunter und öffne es.", "Wähle PIN, Muster oder Passwort und speichere den Wiederherstellungscode.", "Hake die Programme an, die du schützen willst. Öffnet jemand eines, fragt Lockdot nach deiner PIN."],
  why="Warum Lockdot", whys=["<b>In Rust geschrieben:</b> eine speichersichere Sprache, ohne die Fehlerklasse, die Angreifer am häufigsten ausnutzen.", "<b>Deine PIN wird nie gespeichert:</b> nur ein gesalzener Argon2id-Hash, der heutige Standard für Passwörter.", "<b>Sehr leicht:</b> etwa 5 MB Arbeitsspeicher für die Engine, 6–13 MB Download.", "<b>Open Source (GPL-3.0):</b> jeder kann den Code prüfen.", "<b>Offline:</b> kein Konto, keine Cloud, keine Werbung, kein Tracking."],
  feat="Alles inklusive, kostenlos", feats=["Eigene Entsperrmethode pro Programm", "Sperre nach Zeitplan, z. B. Spiele an Schultagen", "Gastmodus: alles mit einem Klick sperren", "Foto vom Eindringling nach Fehlversuchen", "Täuschungsbildschirm „reagiert nicht“", "Windows Hello, Touch ID und Fingerabdruck unter Linux"],
  qa="Häufige Fragen", more="Andere Sprachen",
  faq=[("Ist Lockdot kostenlos?", "Ja, vollständig. Open Source (GPL-3.0): keine Testphase, keine Werbung, kein Konto."), ("Sendet es Daten ins Internet?", "Nein. Es geht nie von selbst online, nur wenn du auf „Nach Updates suchen“ tippst."), ("Was, wenn ich die PIN vergesse?", "Gib den Wiederherstellungscode aus der Einrichtung direkt auf dem Sperrbildschirm ein."), ("Auf welchen Systemen läuft es?", "Windows 10 und 11, macOS 11 und neuer sowie Linux (Ubuntu, Fedora, Debian, Arch und mehr).")]),
 dict(code="fr", slug="verrouiller-application-mot-de-passe", name="Français",
  title="Verrouiller une application avec un mot de passe sur PC : gratuit | Lockdot",
  desc="Verrouillez n'importe quelle application de l'ordinateur avec un code, un schéma, un mot de passe ou une empreinte, comme sur mobile. Écrit en Rust, gratuit, open source et très léger.",
  h1="Verrouillez n'importe quelle application.", cta="Télécharger gratuitement",
  lead="Le verrouillage d'apps du téléphone, sur votre ordinateur. Code, schéma, mot de passe ou empreinte. Écrit en Rust, gratuit et hors ligne.",
  how="Comment ça marche", steps=["Téléchargez Lockdot et ouvrez-le.", "Choisissez un code, un schéma ou un mot de passe, et gardez le code de récupération.", "Cochez les applications à protéger. Quand quelqu'un en ouvre une, Lockdot demande votre code."],
  why="Pourquoi Lockdot", whys=["<b>Écrit en Rust :</b> un langage sûr pour la mémoire, sans la catégorie de failles que les attaquants exploitent le plus.", "<b>Votre code n'est jamais enregistré :</b> seul un hachage Argon2id salé l'est, la norme actuelle pour les mots de passe.", "<b>Très léger :</b> environ 5 Mo de mémoire pour le moteur, 6 à 13 Mo à télécharger.", "<b>Open source (GPL-3.0) :</b> tout le monde peut vérifier le code.", "<b>Hors ligne :</b> pas de compte, pas de cloud, pas de pub, pas de pistage."],
  feat="Tout est inclus, gratuitement", feats=["Une méthode de déverrouillage différente par application", "Verrouillage par horaire, par ex. les jeux en semaine", "Mode invité : tout verrouiller en un clic", "Photo de l'intrus après plusieurs erreurs", "Écran leurre « ne répond pas »", "Windows Hello, Touch ID et lecteur d'empreintes sous Linux"],
  qa="Questions fréquentes", more="Autres langues",
  faq=[("Lockdot est-il gratuit ?", "Oui, entièrement. Open source (GPL-3.0) : pas d'essai, pas de pub, pas de compte."), ("Envoie-t-il mes données sur internet ?", "Non. Il ne se connecte jamais de lui-même, seulement quand vous touchez Rechercher des mises à jour."), ("Et si j'oublie mon code ?", "Saisissez le code de récupération reçu à l'installation, directement sur l'écran de verrouillage."), ("Sur quels systèmes fonctionne-t-il ?", "Windows 10 et 11, macOS 11 et plus, et Linux (Ubuntu, Fedora, Debian, Arch, etc.).")]),
 dict(code="id", slug="kunci-aplikasi-di-laptop", name="Bahasa Indonesia",
  title="Kunci Aplikasi di Laptop dengan Sandi: Gratis untuk Windows, Mac, Linux | Lockdot",
  desc="Kunci aplikasi apa pun di laptop atau PC dengan PIN, pola, kata sandi, atau sidik jari, seperti di HP. Dibuat dengan Rust, gratis, open source, dan sangat ringan.",
  h1="Kunci aplikasi apa pun di laptop.", cta="Unduh gratis",
  lead="Seperti kunci aplikasi di HP, tapi untuk laptop. PIN, pola, kata sandi, atau sidik jari. Dibuat dengan Rust, gratis, dan offline.",
  how="Cara kerjanya", steps=["Unduh Lockdot lalu buka.", "Pilih PIN, pola, atau kata sandi, dan simpan kode pemulihan.", "Centang aplikasi yang ingin dilindungi. Saat seseorang membukanya, Lockdot meminta PIN Anda."],
  why="Kenapa Lockdot", whys=["<b>Dibuat dengan Rust:</b> bahasa yang aman memori, tanpa jenis celah yang paling sering dipakai penyerang.", "<b>PIN Anda tidak pernah disimpan:</b> hanya hash Argon2id dengan salt, standar terkini untuk kata sandi.", "<b>Sangat ringan:</b> sekitar 5 MB memori untuk mesinnya, unduhan 6–13 MB.", "<b>Open source (GPL-3.0):</b> siapa pun bisa memeriksa kodenya.", "<b>Offline:</b> tanpa akun, tanpa cloud, tanpa iklan, tanpa pelacakan."],
  feat="Semua fitur, gratis", feats=["Metode buka kunci berbeda untuk tiap aplikasi", "Kunci terjadwal, misalnya game di hari sekolah", "Mode tamu: kunci semuanya dengan satu klik", "Foto penyusup setelah salah memasukkan PIN", "Layar umpan \"not responding\"", "Windows Hello, Touch ID, dan sidik jari di Linux"],
  qa="Pertanyaan umum", more="Bahasa lain",
  faq=[("Apakah Lockdot gratis?", "Ya, sepenuhnya. Open source (GPL-3.0): tanpa masa uji coba, iklan, atau akun."), ("Apakah data saya dikirim ke internet?", "Tidak. Lockdot tidak pernah online sendiri, hanya saat Anda menekan Periksa pembaruan."), ("Bagaimana jika lupa PIN?", "Masukkan kode pemulihan dari saat pemasangan, langsung di layar kunci."), ("Berjalan di sistem apa saja?", "Windows 10 dan 11, macOS 11 ke atas, dan Linux (Ubuntu, Fedora, Debian, Arch, dan lainnya).")]),
 dict(code="ja", slug="pc-app-lock-ja", name="日本語",
  title="PCのアプリにパスワードでロック：Windows・Mac・Linux対応の無料アプリロック | Lockdot",
  desc="スマホのアプリロックのように、PCのあらゆるアプリをPIN・パターン・パスワード・指紋でロック。Rust製、無料、オープンソース、とても軽量です。",
  h1="PCのアプリにロックをかける。", cta="無料ダウンロード",
  lead="スマホのアプリロックを、パソコンでも。PIN、パターン、パスワード、指紋に対応。Rust製で無料、オフラインで動きます。",
  how="使い方", steps=["Lockdot をダウンロードして開きます。", "PIN・パターン・パスワードを選び、リカバリーコードを保存します。", "守りたいアプリにチェックを入れます。誰かが開くと、Lockdot が PIN を求めます。"],
  why="Lockdot が選ばれる理由", whys=["<b>Rust製：</b>メモリ安全な言語で、攻撃者がよく狙う種類の脆弱性を根本から防ぎます。", "<b>PIN は保存しません：</b>保存するのはソルト付きの Argon2id ハッシュだけ。現在のパスワード保存の標準です。", "<b>とても軽量：</b>常駐エンジンのメモリは約 5 MB、ダウンロードは 6〜13 MB。", "<b>オープンソース（GPL-3.0）：</b>誰でもコードを確認できます。", "<b>オフライン：</b>アカウント不要、クラウド・広告・追跡なし。"],
  feat="すべての機能が無料", feats=["アプリごとに別のロック方法", "時間帯でロック（例：平日はゲームをロック）", "ゲストモード：ワンクリックで全部ロック", "失敗が続くと侵入者を撮影", "「応答なし」に見せかけるおとり画面", "Windows Hello・Touch ID・Linux の指紋認証に対応"],
  qa="よくある質問", more="ほかの言語",
  faq=[("Lockdot は無料ですか？", "はい、完全に無料です。GPL-3.0 のオープンソースで、試用期間・広告・アカウントはありません。"), ("データをネットに送りますか？", "いいえ。自分からネットに接続することはなく、「アップデートを確認」を押したときだけ GitHub に問い合わせます。"), ("PIN を忘れたら？", "セットアップ時のリカバリーコードをロック画面に入力すれば再設定できます。"), ("対応OSは？", "Windows 10/11、macOS 11 以降、Linux（Ubuntu、Fedora、Debian、Arch など）。")]),
]

for L in LANGS:
    page(L["slug"], L["title"], L["desc"], L["h1"], L["lead"],
         [(L["how"], steps(*L["steps"])), (L["why"], bullets(*L["whys"])), (L["feat"], bullets(*L["feats"]))],
         L["faq"], crumb=None, lang=L["code"], cta=L["cta"], qa=L["qa"], more=L["more"], name=L["name"])


# ---------------------------------------------------------------- comparisons
COMP = []  # (slug, name, platforms, price, short)

def alt(slug, name, maker, platforms, price, what, source, rows, notes, kw):
    COMP.append((slug, name, platforms, price))
    cols = ("", "Lockdot", name)
    page(slug, f"Free {name} Alternative: Lockdot (Open Source)",
         f"Looking for a free {name} alternative? Lockdot locks any app with PIN, pattern, password or fingerprint on Linux, Windows and macOS. Open source, no ads.",
         f"A free {name} alternative.", f"{name} by {maker} {what} Lockdot is a free, open-source app lock for Linux, Windows and macOS.",
         [("At a glance", table([("Price", "Free", price), ("Platforms", "Linux, Windows, macOS", platforms)] + rows, cols) +
           f'<p class="src">{e(name)} details from <a href="{e(source)}" rel="nofollow noopener">its public page</a>, checked {CHECKED}. Prices change; check the vendor for current pricing.</p>'),
          ("Where Lockdot fits", bullets(*notes)),
          ("Everything in Lockdot, free", table(LOCKDOT))],
         COMMON_FAQ, crumb="Compare", keywords=kw)

alt("cisdem-appcrypt-alternative", "Cisdem AppCrypt", "Cisdem", "macOS, Windows",
    "From $19.99/year or $39.99 one-time (1 Mac)",
    "is a paid app and website blocker.", "https://www.cisdem.com/appcrypt-mac/buy.html",
    [("Linux", "Yes", "Not listed"), ("Per-app unlock method", "Yes", "Not listed"), ("Website blocking", "No", "Yes"),
     ("Open source", "Yes", "No")],
    ["Choose Lockdot if you want every feature free, Linux support, or a different PIN for some apps.",
     "Choose AppCrypt if you also need website blocking, which Lockdot does not do."],
    ["cisdem appcrypt alternative", "free alternative to appcrypt", "appcrypt free"])

alt("gilisoft-exe-lock-alternative", "GiliSoft EXE Lock", "GiliSoft", "Windows",
    "Paid, with a limited trial", "password-protects .exe programs on Windows.", "https://www.gilisoft.com/free-exe-lock.htm",
    [("macOS and Linux", "Yes", "No"), ("Phone-style PIN pad and pattern", "Yes", "Not listed"), ("Fingerprint", "Yes", "Not listed"),
     ("Open source", "Yes", "No")],
    ["Lockdot pauses a locked app and shows a phone-style lock screen instead of blocking the file.",
     "It is free on every platform and needs no recovery email: your recovery code works offline."],
    ["gilisoft exe lock alternative", "exe lock free", "password protect exe free"])

alt("folder-guard-alternative", "Folder Guard", "WinAbility", "Windows",
    "$29.95 (list $49.95), 30-day trial", "restricts access to folders, drives and programs on Windows.", "https://www.winability.com/folderguard/",
    [("Locks apps behind a PIN", "Yes", "Blocks programs"), ("Locks folders and drives", "No", "Yes"), ("macOS and Linux", "Yes", "No"),
     ("Open source", "Yes", "No")],
    ["Folder Guard is a folder and policy tool. Lockdot is an app lock: each app asks for a PIN, pattern, password or fingerprint.",
     "Need folders hidden or encrypted? Folder Guard or an encrypted vault fits better."],
    ["folder guard alternative", "folder guard free", "lock program windows free"])

alt("my-lockbox-alternative", "My Lockbox", "FSPro Labs", "Windows 10/11",
    "Free edition; Pro $29.95 lifetime or $5.99/month", "is mainly a folder locker for Windows.", "https://fspro.net/my-lockbox/",
    [("Locks apps", "Yes", "Mainly folders"), ("macOS and Linux", "Yes", "No"), ("Open source", "Yes", "No")],
    ["Use Lockdot to lock apps. Use a folder locker or encrypted vault to hide files. They work well together."],
    ["my lockbox alternative", "my lockbox app lock"])

alt("mac-app-locker-alternative", "AppLocker for Mac", "Denk Alexandru (Mac App Store)", "macOS",
    "Free with in-app purchases ($19.99 lifetime on the US store)", "is a Mac App Store app locker.", "https://apps.apple.com/us/app/id1132845904",
    [("Windows and Linux", "Yes", "No"), ("All features free", "Yes", "In-app purchases"), ("Open source", "Yes", "No")],
    ["Lockdot gives Touch ID, schedules and intruder photos with no purchase.",
     "Also see <b>Lock Pro</b> ($5.99) and <b>Easy App Locker</b> on the Mac App Store, both paid for their full features."],
    ["applocker mac alternative", "app locker mac free", "lock pro mac alternative"])

page("screen-time-vs-lockdot", "Screen Time vs an App Lock on Mac | Lockdot",
     "Screen Time limits apps for kids. Lockdot locks apps with a PIN or Touch ID for privacy. See the difference.",
     "Screen Time vs an app lock.", "Screen Time is for limits. An app lock is for privacy. They solve different problems.",
     [("Comparison", table([("Purpose", "Keep apps private", "Limit time, mostly for kids"),
                            ("Asks for a PIN to open an app", "Yes, every time it's locked", "Only after a limit or Downtime"),
                            ("Touch ID", "Yes", "No (passcode only)"), ("Windows and Linux", "Yes", "No"), ("Price", "Free", "Free, built in")],
                           ("", "Lockdot", "Screen Time")) +
       f'<p class="src">Based on <a href="https://support.apple.com/en-au/guide/mac-help/d8v18pyzytmr/mac" rel="nofollow noopener">Apple support</a>, checked {CHECKED}.</p>'),
      ("Use both", "<p>Keep Screen Time for time limits and use Lockdot to keep chat, mail or photo apps private.</p>")],
     COMMON_FAQ, crumb="Compare", keywords=["screen time lock app mac", "lock apps on mac without screen time"])
COMP.append(("screen-time-vs-lockdot", "Apple Screen Time", "macOS, iOS", "Free, built in"))

page("family-safety-vs-lockdot", "Microsoft Family Safety vs an App Lock | Lockdot",
     "Family Safety blocks apps for children with a Microsoft account. Lockdot locks apps with a PIN for anyone, offline.",
     "Family Safety vs an app lock.", "Family Safety is parental control. Lockdot is a personal app lock.",
     [("Comparison", table([("Purpose", "Keep your apps private", "Parents block or limit apps for kids"),
                            ("Needs a Microsoft account", "No", "Yes"), ("Unlock with a PIN or fingerprint", "Yes", "No, a parent approves"),
                            ("Works offline", "Yes", "Needs sign-in"), ("Price", "Free", "Free")],
                           ("", "Lockdot", "Family Safety")) +
       f'<p class="src">Based on <a href="https://support.microsoft.com/en-us/family-safety/block-or-unblock-apps-with-microsoft-family-safety" rel="nofollow noopener">Microsoft support</a>, checked {CHECKED}.</p>')],
     COMMON_FAQ, crumb="Compare", keywords=["family safety block apps alternative", "lock apps windows without microsoft account"])
COMP.append(("family-safety-vs-lockdot", "Microsoft Family Safety", "Windows", "Free, needs account"))

page("phone-app-lock-on-computer", "iPhone & Android App Lock, Now on Your Computer | Lockdot",
     "Love the app lock on your iPhone (Face ID) or Android (AppLock, Secure Folder, Private Space)? Lockdot brings the same to Windows, Mac and Linux.",
     "Your phone's app lock, on your computer.", "iPhone, Android and Samsung phones can lock apps. Lockdot brings the same feel to the desktop.",
     [("What you already know", table([
         ("iPhone (iOS 18+)", "Long-press an app, Require Face ID", "Free, built in"),
         ("Android 15", "Private Space with its own PIN", "Free, built in"),
         ("Samsung", "Secure Folder (needs a Samsung account)", "Free, built in"),
         ("Android apps", "AppLock apps from the Play Store", "Often free with ads"),
         ("Your computer", "Lockdot: PIN, pattern, password, fingerprint", "Free, no ads")], ("Phone", "How it locks", "Cost"))),
      ("Same habits, same feel", bullets("PIN pad with letters, pattern grid, fingerprint.", "Shake on a wrong try, lockout after several.",
                                         "Lock again when you leave the app.", "Recovery code if you forget."))],
     COMMON_FAQ, crumb="Compare", keywords=["iphone lock app with face id on mac", "android applock for pc", "secure folder for pc", "private space windows"])

rows = "".join(f'<tr><td><a href="{s}.html">{e(n)}</a></td><td>{e(p)}</td><td>{e(pr)}</td></tr>' for s, n, p, pr in COMP)
page("compare", "App Lock Comparison: Free vs Paid Lockers (2026) | Lockdot",
     "Compare app lockers for Windows, Mac, Linux and phones: Cisdem AppCrypt, GiliSoft EXE Lock, Folder Guard, My Lockbox, Screen Time, Family Safety and Lockdot.",
     "App lockers, compared.", "Honest, sourced comparisons with the app lockers people use most.",
     [("All comparisons", '<div class="tbl doc"><table><thead><tr><th>Product</th><th>Platforms</th><th>Price</th></tr></thead><tbody>'
       '<tr><td class="us"><b>Lockdot</b></td><td class="us">Linux, Windows, macOS</td><td class="us">Free, open source</td></tr>' + rows + "</tbody></table></div>" +
       f'<p class="src">Facts from each vendor\'s public page, checked {CHECKED}. Spot an error? <a href="https://github.com/saikatnjm/Lockdot/issues">Tell us</a>.</p>'),
      ("On Linux", "<p>We found no mainstream per-app password locker for Linux. Most options lock the whole session or only hide windows. Lockdot was built to fill that gap.</p>")],
     COMMON_FAQ, crumb=None, keywords=["app locker comparison", "best app lock for pc", "open source app locker", "app locker no ads"])

# ---------------------------------------------------------------- render
def render(p):
    url = BASE + p["slug"] + ".html"
    ld = [{"@context": "https://schema.org", "@type": "SoftwareApplication", "name": "Lockdot",
           "operatingSystem": "Linux, Windows, macOS", "applicationCategory": "SecurityApplication",
           "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
           "license": "https://www.gnu.org/licenses/gpl-3.0.html", "url": BASE, "downloadUrl": DL}]
    crumbs = [{"@type": "ListItem", "position": 1, "name": "Lockdot", "item": BASE}]
    if p["crumb"]:
        crumbs.append({"@type": "ListItem", "position": 2, "name": p["crumb"], "item": BASE + "compare.html" if p["crumb"] == "Compare" else BASE})
    crumbs.append({"@type": "ListItem", "position": len(crumbs) + 1, "name": p["h1"].rstrip("."), "item": url})
    ld.append({"@context": "https://schema.org", "@type": "BreadcrumbList", "itemListElement": crumbs})
    if p["faq"]:
        ld.append({"@context": "https://schema.org", "@type": "FAQPage", "mainEntity": [
            {"@type": "Question", "name": q, "acceptedAnswer": {"@type": "Answer", "text": a}} for q, a in p["faq"]]})
    def sec(h, body):
        h, _, anchor = h.partition("|")
        return f'<section{f' id="{anchor}"' if anchor else ""}><h2>{e(h)}</h2>{body}</section>'
    secs = "".join(sec(h, body) for h, body in p["sections"])
    related = [x for x in PAGES if x["slug"] != p["slug"]][:0]
    rel = '<div class="rel">' + "".join(
        f'<a href="{x["slug"]}.html">{e(x["h1"].rstrip("."))}</a>' for x in PAGES if x["slug"] != p["slug"] and x["lang"] == "en") + "</div>"
    top = HEAD_TOP.replace('lang="en"', f'lang="{p["lang"]}"')
    local = p["lang"] != "en"
    alt = HREFLANG if local else ""
    qa_title, more_title = p["qa"], p["more"]
    if local:
        # Other language versions, in their own names.
        rel = '<div class="rel"><a href="./" lang="en">English</a>' + "".join(
            f'<a href="{x["slug"]}.html" lang="{x["lang"]}">{e(x["name"])}</a>' for x in PAGES
            if x["lang"] != "en" and x["slug"] != p["slug"]) + "</div>"
    return (top + f"<title>{e(p['title'])}</title>\n<meta name=\"description\" content=\"{e(p['desc'])}\">\n"
            + '<meta name="robots" content="index,follow,max-image-preview:large">\n' + alt + HEAD_MID
            + f'<link rel="canonical" href="{url}">\n<meta property="og:type" content="article"><meta property="og:title" content="{e(p["title"])}">'
            + f'<meta property="og:description" content="{e(p["desc"])}"><meta property="og:url" content="{url}">'
            + f'<meta property="og:image" content="{BASE}assets/og.png"><meta name="twitter:card" content="summary_large_image">\n'
            + "".join(f'<script type="application/ld+json">{json.dumps(x, separators=(",", ":"))}</script>' for x in ld)
            + "\n</head>" + BODY_TOP
            + f'<main class="w page doc"><nav class="crumbs" aria-label="Breadcrumb"><a href="./">Lockdot</a>'
            + (f' / <a href="compare.html">Compare</a>' if p["crumb"] == "Compare" else (f" / {e(p['crumb'])}" if p["crumb"] else ""))
            + f'</nav><h1>{e(p["h1"])}</h1><p class="lead">{e(p["lead"])}</p>'
            + f'<p><a class="btn" href="{DL}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11m-5-5 5 5 5-5M5 20h14"/></svg>{e(p["cta"])}</a></p>'
            + secs
            + (f"<section><h2>{qa_title}</h2>{faq_html(p['faq'])}</section>" if p["faq"] else "")
            + f"<section><h2>{more_title}</h2>{rel}</section></main>\n" + FOOT)

LOCAL = [x for x in PAGES if x["lang"] != "en"]
HREFLANG = (f'<link rel="alternate" hreflang="en" href="{BASE}"><link rel="alternate" hreflang="x-default" href="{BASE}">'
            + "".join(f'<link rel="alternate" hreflang="{x["lang"]}" href="{BASE}{x["slug"]}.html">' for x in LOCAL) + "\n")

for p in PAGES:
    with open(os.path.join(ROOT, p["slug"] + ".html"), "w", encoding="utf-8") as f:
        f.write(render(p))

urls = [BASE, BASE + "privacy.html"] + [BASE + p["slug"] + ".html" for p in PAGES]
with open(os.path.join(ROOT, "sitemap.xml"), "w") as f:
    f.write('<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
            + "".join(f"<url><loc>{u}</loc><lastmod>{LASTMOD}</lastmod></url>\n" for u in urls) + "</urlset>\n")

# llms.txt: a plain summary for AI search and assistants (llmstxt.org format).
strip = lambda s: re.sub(r"<[^>]+>", "", s)
lines = ["# Lockdot", "",
         "> Free, open-source (GPL-3.0) app lock for Linux, Windows and macOS. Lock any app with a PIN, pattern, password or fingerprint, like on a phone. Offline, no account, no ads.", "",
         "## Facts"] + [f"- {k}: {v}" for k, v in LOCKDOT] + [
         f"- Download: {DL}", "- Source: https://github.com/saikatnjm/Lockdot", "",
         "## Pages"] + [f"- [{p['h1'].rstrip('.')}]({BASE}{p['slug']}.html): {p['desc']}" for p in PAGES] + [
         "", "## Comparisons (facts checked " + CHECKED + ")"] + [f"- {n}: {pl}; {pr}" for _, n, pl, pr in COMP] + [
         "", "## FAQ"] + [f"- Q: {q} A: {a}" for q, a in COMMON_FAQ]
with open(os.path.join(ROOT, "llms.txt"), "w") as f:
    f.write("\n".join(strip(l) for l in lines) + "\n")
idx = os.path.join(ROOT, "index.html")
h = open(idx, encoding="utf-8").read()
h = re.sub(r'<link rel="alternate" hreflang=.*?\n', HREFLANG, h, count=1)
open(idx, "w", encoding="utf-8").write(h)
print(f"{len(PAGES)} pages, sitemap with {len(urls)} URLs, llms.txt")
