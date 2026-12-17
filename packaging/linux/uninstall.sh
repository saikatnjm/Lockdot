#!/bin/sh
# Removes Lockdot. Settings in ~/.config/lockdot stay unless --purge is given.
bin="$HOME/.local/bin"
if command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1; then
  systemctl --user disable --now lockdotd.service 2>/dev/null || true
  rm -f "$HOME/.config/systemd/user/lockdotd.service"
  systemctl --user daemon-reload 2>/dev/null || true
fi
pkill -x lockdotd 2>/dev/null || true
rm -f "$HOME/.config/autostart/lockdotd.desktop"
rm -f "$bin/lockdot" "$bin/lockdotd" "$bin/lockdot-helper"
rm -f "$HOME/.local/share/applications/lockdot.desktop"
rm -f "$HOME/.local/share/icons/hicolor/scalable/apps/lockdot.svg"
if [ "$1" = "--purge" ]; then
  rm -rf "$HOME/.config/lockdot"
  echo "Lockdot removed, settings deleted."
else
  echo "Lockdot removed. Your settings remain in ~/.config/lockdot (use --purge to delete them)."
fi
