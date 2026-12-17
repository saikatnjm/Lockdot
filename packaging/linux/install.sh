#!/bin/sh
# Lockdot user-level installer (no root needed).
set -e
here=$(cd "$(dirname "$0")" && pwd)
bin="$HOME/.local/bin"
apps="$HOME/.local/share/applications"
icons="$HOME/.local/share/icons/hicolor/scalable/apps"
units="$HOME/.config/systemd/user"
auto="$HOME/.config/autostart"

mkdir -p "$bin" "$apps" "$icons"
for b in lockdot lockdotd lockdot-helper; do
  [ -f "$here/$b" ] && install -m 755 "$here/$b" "$bin/$b"
done
install -m 644 "$here/lockdot.desktop" "$apps/lockdot.desktop"
install -m 644 "$here/lockdot.svg" "$icons/lockdot.svg"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q "$HOME/.local/share/icons/hicolor" 2>/dev/null || true

if command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1; then
  mkdir -p "$units"
  install -m 644 "$here/lockdotd.service" "$units/lockdotd.service"
  systemctl --user daemon-reload
  systemctl --user enable --now lockdotd.service
  echo "Engine started via systemd user service."
else
  mkdir -p "$auto"
  install -m 644 "$here/lockdot-autostart.desktop" "$auto/lockdotd.desktop"
  nohup "$bin/lockdotd" >/dev/null 2>&1 &
  echo "Engine started; it will autostart at login."
fi

case ":$PATH:" in *":$bin:"*) ;; *) echo "Note: add $bin to your PATH." ;; esac
echo
echo "Lockdot installed. Open Lockdot from your app menu to set your PIN."
