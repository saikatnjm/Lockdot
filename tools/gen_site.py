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
    ("Lock all now", "One click or keyboard shortcut"),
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

def page(slug, title, desc, h1, lead, sections, faq=(), crumb=None, keywords=(), lang="en", cta="Download free"):
    PAGES.append(dict(slug=slug, title=title, desc=desc, h1=h1, lead=lead, lang=lang, cta=cta,
                      sections=sections, faq=list(faq), crumb=crumb, keywords=list(keywords)))

def steps(*items):
    return "<ol class=\"steps\">" + "".join(f"<li>{s}</li>" for s in items) + "</ol>"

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

# ---------------------------------------------------------------- more keywords
page("app-lock-for-ubuntu", "App Lock for Ubuntu: Lock Apps with a PIN | Lockdot",
     "Lock apps on Ubuntu with a PIN, pattern, password or fingerprint. Free .deb, works on GNOME (X11 and Wayland). Open source, offline.",
     "App lock for Ubuntu.", "Install the .deb, pick a PIN, tick your apps. Works on Ubuntu 22.04, 24.04 and newer, on X11 and Wayland.",
     [("Install on Ubuntu", steps("Download <b>lockdot_amd64.deb</b> from the latest release.", "Open it with App Center, or run <code>sudo apt install ./lockdot_*.deb</code>.",
                                  "Open <b>Lockdot</b> from your app menu, set a PIN and tick the apps to lock.")),
      ("Ubuntu notes", bullets("The tray icon uses AppIndicator, which Ubuntu turns on by default.",
                               "Fingerprint unlock works with any reader set up in Settings, Users (fprintd).",
                               "Ctrl+Alt+K locks every app at once (Lockdot can add the GNOME shortcut for you).",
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
                                                     "You can confirm it never connects to the internet.",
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
     BN_FAQ, crumb=None, keywords=["কম্পিউটারে অ্যাপ লক", "পিসিতে অ্যাপ লক", "app lock bangla"], lang="bn", cta="ফ্রি ডাউনলোড")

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
    secs = "".join(f"<section><h2>{e(h)}</h2>{body}</section>" for h, body in p["sections"])
    related = [x for x in PAGES if x["slug"] != p["slug"]][:0]
    rel = '<div class="rel">' + "".join(
        f'<a href="{x["slug"]}.html">{e(x["h1"].rstrip("."))}</a>' for x in PAGES if x["slug"] != p["slug"]) + "</div>"
    top = HEAD_TOP.replace('lang="en"', f'lang="{p["lang"]}"')
    alt = ""
    if p["slug"] == "app-lock-bangla":
        alt = (f'<link rel="alternate" hreflang="bn" href="{url}"><link rel="alternate" hreflang="en" href="{BASE}">'
               f'<link rel="alternate" hreflang="x-default" href="{BASE}">\n')
    qa_title = "প্রশ্ন ও উত্তর" if p["lang"] == "bn" else "Questions"
    more_title = "আরও" if p["lang"] == "bn" else "More"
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
print(f"{len(PAGES)} pages, sitemap with {len(urls)} URLs, llms.txt")
