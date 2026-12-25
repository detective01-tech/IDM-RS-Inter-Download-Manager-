#!/usr/bin/env bash
set -euo pipefail

rm -f "$HOME/.local/bin/idm-rs"
rm -f "$HOME/.local/bin/idm-rs-host"
rm -f "$HOME/.local/share/icons/hicolor/scalable/apps/idm-rs.svg"
rm -f "$HOME/.local/share/applications/idm-rs.desktop"

for NM_DIR in \
  "$HOME/.config/google-chrome/NativeMessagingHosts" \
  "$HOME/.config/chromium/NativeMessagingHosts" \
  "$HOME/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts" \
  "$HOME/.config/microsoft-edge/NativeMessagingHosts" \
  "$HOME/.config/vivaldi/NativeMessagingHosts" \
  "$HOME/.mozilla/native-messaging-hosts"; do
  rm -f "$NM_DIR/com.idmrs.host.json"
done

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
fi

echo "IDM-RS uninstalled."
echo "Note: Your saved download history/settings remain at $HOME/.local/share/idm-rs/state.json (remove manually if desired)."
