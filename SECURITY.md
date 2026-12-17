# Security

## What Lockdot is (and is not)

Lockdot is a **privacy lock**, not a security boundary. It stops casual access: a family member, a friend, a coworker, a child. It is not built to stop a determined attacker with control of your computer.

In plain words:

- An administrator or root user, or anyone who can end processes as you, can stop Lockdot. The next start shows "Protection stopped unexpectedly".
- App data on disk is not encrypted. Use full-disk encryption for that.
- On GNOME Wayland, a frozen app's window may stay visible behind the lock screen.
- Wrong-attempt protection (a waiting period that doubles after 5 wrong tries) slows guessing, but a short PIN is still short.
- The optional Linux helper (`lockdot-helper`) runs as root. It does one narrow job (blocking a locked program from starting) and is opt-in.

Nothing is sent over the network, so there is no remote attack surface.

## Reporting a problem

Please do not post vulnerabilities in public issues. Open a private report with a GitHub security advisory:
https://github.com/saikatnjm/Lockdot/security/advisories/new

Include the version (`lockdot --version`), your system, and the steps to reproduce. I will reply as soon as I can.
