"""Screens for the visual guide (site/guide.html).

Each screen is a screenshot (460x820, from the app in sandbox mode with
made-up apps) plus numbered markers. Marker positions are in screenshot
pixels; `x, y` is where the numbered dot sits.
"""

W, H = 460, 820

SCREENS = [
    dict(id="apps", title="Apps: choose what to lock", img="apps", items=[
        (400, 95, "Status card", "Green means protection is on. It shows how many apps are locked and which profile is on. "
                                 "While locked apps you unlocked are still open, it lists them under <b>Unlocked right now</b>, "
                                 "and <b>Lock them now</b> locks them at once."),
        (330, 176, "Profiles: Personal, Work, Guest", "Each profile is its own list of locked apps. Tap one to switch. "
                                                      "<b>Guest</b> locks every app from every profile at once: use it before you hand your computer to someone. "
                                                      "Going into Guest needs no PIN; leaving it does."),
        (420, 262, "Search apps", "Type part of a name to find an app quickly. It looks in both sections."),
        (300, 305, "Other apps and System", "Two sections. <b>System</b> holds Settings, Terminal, Files, software tools and the like."),
        (345, 351, "Unlock all", "Unlocks every app in the Locked list (only the apps shown, if you searched)."),
        (365, 394, "Switch", "Turn the lock on or off for one app. An app that is already open locks at once and asks for your PIN when you go back to it (on macOS, right away). Locked apps move to the top list."),
        (185, 386, "Tap an app's name", "Opens that app's own settings (next screen)."),
        (360, 516, "Lock all", "Locks every app in the Not locked list at once (only the apps shown, if you searched)."),
    ]),
    dict(id="app-settings", title="One app's settings", img="app-detail", items=[
        (360, 460, "Lock this app", "Same as the switch in the list."),
        (360, 520, "Only lock at certain times", "Turn on and pick hours, for example 20:00 to 07:00 for games on school nights. Outside those hours the app opens freely."),
        (330, 580, "Lock again after unlocking", "How long this app stays open after you unlock it. <b>Default</b> follows the setting in Security."),
        (340, 714, "Own unlock method", "Give this app its own PIN, pattern or password, for example a PIN you share for one app only. Your main PIN still opens it too."),
        (300, 778, "Save", "Keeps your changes. The × at the top closes without saving."),
    ]),
    dict(id="lock-screen", title="The lock screen", img="lock-pin", items=[
        (230, 160, "The app you opened", "Lockdot has paused it. Nothing in it runs until you unlock."),
        (345, 298, "Enter your PIN", "Right PIN: the app carries on. A wrong one shakes the dots; after several, you have to wait (longer each time)."),
        (300, 742, "Forgot PIN?", "Use the recovery code you saved during setup to choose a new PIN."),
        (378, 42, "Close", "Leaves the app paused, or closes it if it had only just started."),
    ]),
    dict(id="lock-pattern", title="Pattern instead of PIN", img="lock-pattern", items=[
        (330, 480, "Draw your pattern", "Join at least 4 dots in your order. You choose PIN, pattern or password in Security."),
    ]),
    dict(id="decoy", title="Decoy screen", img="lock-decoy", items=[
        (396, 346, "Looks like a frozen app", "With <b>Decoy screen</b> on, a locked app first shows this harmless-looking message, with no sign of a lock."),
        (330, 364, "Press and hold the title", "Hold the title for a moment to get the real lock screen. <b>Close app</b> just closes it."),
    ]),
    dict(id="unlock", title="Security: unlock and lock again", img="security-1", items=[
        (300, 208, "Unlock method", "PIN, pattern or password. <b>Change</b> asks for the current one first."),
        (300, 274, "Fingerprint", "Unlock with your finger (or Windows Hello / Touch ID) where the computer has it set up."),
        (300, 340, "Recovery code", "Your way back in if you forget the PIN. <b>New code</b> makes a fresh one; the old one stops working."),
        (300, 442, "When the app is closed", "Close a locked app and it asks again next time."),
        (300, 496, "When the screen locks or sleeps", "Everything you unlocked locks again when the screen locks."),
        (330, 548, "Lock again after unlocking", "A timer for all apps: never, 1, 5, 15 minutes or an hour."),
        (300, 650, "Close instead of freezing", "When an open app is locked again, close it rather than pause it."),
    ]),
    dict(id="protection", title="Security: protection", img="security-2", items=[
        (300, 332, "Ask for PIN to open Lockdot", "Nobody can open these settings, pause protection or turn it off without your PIN."),
        (300, 392, "Wrong tries before a waiting time", "After 3, 5 or 10 wrong tries the lock screen makes you wait 30 seconds, then longer each time."),
        (300, 492, "Intruder photo", "Takes a webcam photo when that happens. Photos stay on this computer and show in Activity."),
        (300, 550, "Decoy screen", "Locked apps first look frozen (see above)."),
        (300, 618, "Start when I log in", "Protection turns on by itself every time you log in, so a restart never leaves your apps open."),
        (240, 660, "Pause protection", "Everything unlocks for 15 minutes or an hour, then locks again by itself. <b>Resume</b> on the green card ends it early."),
        (300, 726, "Strict mode (Linux)", "Optional: blocks locked apps before they even start. <b>Turn on</b> shows the one command to run in a terminal: <code>sudo lockdot-helper install</code>."),
    ]),
    dict(id="more", title="Security: shortcut, look, turn off", img="security-3", items=[
        (345, 516, "Keyboard shortcut", "<b>Add</b> sets Ctrl+Alt+K (GNOME) to lock your unlocked apps again, from anywhere. "
                                           "On other desktops, Windows and macOS it shows the command to copy into your keyboard settings."),
        (300, 630, "Appearance", "System follows your computer's light or dark mode. Or pick Light or Dark."),
        (300, 708, "Turn protection off", "Stops protection until you log in again or turn it on here. Asks for your PIN. Closing the window, or Quit in the top bar, does <b>not</b> stop protection."),
    ]),
    dict(id="activity", title="Activity", img="activity", items=[
        (330, 300, "What happened", "Unlocks, wrong tries, waiting times, profile changes, locks turned on or off, and if Lockdot was stopped. It never leaves your computer."),
        (372, 168, "Clear", "Deletes the list."),
    ]),
    dict(id="about", title="About", img="about-1", items=[
        (300, 470, "How Lockdot protects you", "The short version of how your PIN and apps are kept safe. <b>Under the hood</b> has the technical details."),
    ]),
    dict(id="updates", title="About: updates and links", img="about-2", items=[
        (300, 306, "Check now", "Looks for a new version and shows what's new. Nothing changes until you tap <b>Update now</b>."),
        (300, 362, "All versions", "Every version with its notes. <b>Go back</b> installs an earlier one."),
        (300, 446, "How Lockdot works", "Opens this guide."),
        (300, 624, "Report a problem", "Opens the issue page on GitHub."),
    ]),
]

TRAY = ("The top-bar icon", "While protection is on, Lockdot shows an icon in the top bar (on GNOME this needs the AppIndicator extension). "
        "Its menu: <b>Open Lockdot</b>, <b>Lock again now</b> (lock the apps you unlocked), <b>Unlock waiting apps</b>, "
        "<b>Guest mode</b> on or off, and <b>Quit</b>, which closes the window and the icon while your apps stay locked. Open Lockdot to bring the icon back.")
