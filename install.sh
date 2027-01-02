#!/usr/bin/env bash
set -euo pipefail

CHROME_EXT_ID=""
while [ $# -gt 0 ]; do
  case "$1" in
    --chrome-ext-id)
      CHROME_EXT_ID="${2:-}"
      shift 2
      ;;
    *)
      echo "Unknown option: $1"
      echo "Usage: ./install.sh [--chrome-ext-id <EXTENSION_ID>]"
      exit 1
      ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# Prefer prebuilt binaries when running from a downloaded release tarball
if [ -f "$SCRIPT_DIR/bin/idm-rs" ] && [ -f "$SCRIPT_DIR/bin/idm-rs-host" ]; then
  BIN_SRC="$SCRIPT_DIR/bin/idm-rs"
  HOST_SRC="$SCRIPT_DIR/bin/idm-rs-host"
else
  BIN_SRC="$SCRIPT_DIR/target/release/idm-rs"
  HOST_SRC="$SCRIPT_DIR/target/release/idm-rs-host"
fi
ICON_SRC="$SCRIPT_DIR/assets/idm-rs.svg"
ICON_PNG_SRC="$SCRIPT_DIR/assets/idm-rs.png"

BIN_DIR="$HOME/.local/bin"
BUNDLED_BIN_DIR="$HOME/.local/lib/idm-rs/bin"
EXT_INSTALL_DIR="$HOME/.local/share/idm-rs/extension"
ICON_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"
ICON_PNG_DIR="$HOME/.local/share/icons/hicolor/256x256/apps"
APP_DIR="$HOME/.local/share/applications"

if [ ! -f "$BIN_SRC" ] || [ ! -f "$HOST_SRC" ]; then
  echo "Building release binaries (idm-rs & idm-rs-host)..."
  if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
  fi
  cargo build --release --manifest-path "$SCRIPT_DIR/Cargo.toml"
fi

mkdir -p "$BIN_DIR" "$BUNDLED_BIN_DIR" "$EXT_INSTALL_DIR" "$ICON_DIR" "$ICON_PNG_DIR" "$APP_DIR"

install -m 755 "$BIN_SRC" "$BIN_DIR/idm-rs"
install -m 755 "$HOST_SRC" "$BIN_DIR/idm-rs-host"
install -m 644 "$ICON_SRC" "$ICON_DIR/idm-rs.svg"
if [ -f "$ICON_PNG_SRC" ]; then
  install -m 644 "$ICON_PNG_SRC" "$ICON_PNG_DIR/idm-rs.png"
fi

# Install bundled ffmpeg / yt-dlp / qjs from all-in-one tarball (isolated under ~/.local/lib/idm-rs/bin)
for TOOL in ffmpeg yt-dlp qjs; do
  if [ -f "$SCRIPT_DIR/bin/$TOOL" ]; then
    install -m 755 "$SCRIPT_DIR/bin/$TOOL" "$BUNDLED_BIN_DIR/$TOOL"
    echo "  Bundled $TOOL installed to $BUNDLED_BIN_DIR/$TOOL"
  fi
done

# Copy unpacked browser extension to a permanent location so deleting the tarball won't break it
if [ -d "$SCRIPT_DIR/extension" ]; then
  rm -rf "$EXT_INSTALL_DIR"
  mkdir -p "$EXT_INSTALL_DIR"
  cp -a "$SCRIPT_DIR/extension/." "$EXT_INSTALL_DIR/"
fi

# Install/update official latest yt-dlp in ~/.local/bin (overrides bundled copy automatically!)
if command -v curl >/dev/null 2>&1; then
  echo "Checking/updating yt-dlp in $BIN_DIR/yt-dlp..."
  if curl -4 -sSfL https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp -o "$BIN_DIR/yt-dlp.tmp"; then
    chmod 755 "$BIN_DIR/yt-dlp.tmp"
    mv "$BIN_DIR/yt-dlp.tmp" "$BIN_DIR/yt-dlp"
    echo "  yt-dlp updated to $("$BIN_DIR/yt-dlp" --version)"
  else
    rm -f "$BIN_DIR/yt-dlp.tmp"
    echo "  Note: could not fetch newer yt-dlp (offline?). Bundled/existing copy will be used."
  fi
fi

cat > "$APP_DIR/idm-rs.desktop" <<EOF
[Desktop Entry]
Name=Internet Download Manager (IDM-RS)
GenericName=Download Manager
Comment=Classic IDM-style multi-connection download manager for Linux
Exec=$BIN_DIR/idm-rs %u
Icon=idm-rs
Terminal=false
Type=Application
Categories=Network;FileTransfer;
StartupWMClass=idm-rs
Actions=OpenHome;

[Desktop Action OpenHome]
Name=Open IDM Home
Exec=$BIN_DIR/idm-rs
EOF

# Register Native Messaging Host for Chromium-based browsers
HOST_PATH="$BIN_DIR/idm-rs-host"
if [ -n "$CHROME_EXT_ID" ]; then
  ALLOWED_ORIGINS="\"chrome-extension://$CHROME_EXT_ID/\""
else
  ALLOWED_ORIGINS=""
fi

for NM_DIR in \
  "$HOME/.config/google-chrome/NativeMessagingHosts" \
  "$HOME/.config/chromium/NativeMessagingHosts" \
  "$HOME/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts" \
  "$HOME/.config/microsoft-edge/NativeMessagingHosts" \
  "$HOME/.config/vivaldi/NativeMessagingHosts"; do
  mkdir -p "$NM_DIR"
  cat > "$NM_DIR/com.idmrs.host.json" <<EOF
{
  "name": "com.idmrs.host",
  "description": "IDM-RS Native Messaging Host",
  "path": "$HOST_PATH",
  "type": "stdio",
  "allowed_origins": [
    $ALLOWED_ORIGINS
  ]
}
EOF
done

# Register Native Messaging Host for Firefox
FF_NM_DIR="$HOME/.mozilla/native-messaging-hosts"
mkdir -p "$FF_NM_DIR"
cat > "$FF_NM_DIR/com.idmrs.host.json" <<EOF
{
  "name": "com.idmrs.host",
  "description": "IDM-RS Native Messaging Host",
  "path": "$HOST_PATH",
  "type": "stdio",
  "allowed_extensions": [
    "idm-rs@local"
  ]
}
EOF

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
fi

APP_VERSION="$(grep -m1 '^version = ' "$SCRIPT_DIR/Cargo.toml" | cut -d'"' -f2)"
echo "IDM-RS v${APP_VERSION:-0.6.0} installed successfully!"
echo "  App binary:  $BIN_DIR/idm-rs"
echo "  Host binary: $BIN_DIR/idm-rs-host"
echo "  Icon:        $ICON_DIR/idm-rs.svg"
echo "  Launcher:    $APP_DIR/idm-rs.desktop"
echo "  Extension:   $EXT_INSTALL_DIR"
echo ""
if [ -z "$CHROME_EXT_ID" ]; then
  echo "Manual Browser Extension Setup (IDM-RS will also guide you with a popup on first launch!):"
  echo "  1. Open chrome://extensions -> enable Developer mode -> Load unpacked -> select:"
  echo "     $EXT_INSTALL_DIR"
  echo "  2. Copy the Extension ID and paste it inside the IDM-RS popup (or run):"
  echo "     ./install.sh --chrome-ext-id <YOUR_EXTENSION_ID>"
else
  echo "Registered Chrome/Chromium/Brave/Edge extension ID: $CHROME_EXT_ID"
fi
echo ""
echo "Firefox:"
echo "  Open about:debugging -> This Firefox -> Load Temporary Add-on -> select:"
echo "  $EXT_INSTALL_DIR/manifest.firefox.json"
echo ""
if ! command -v yt-dlp >/dev/null 2>&1 || ! command -v ffmpeg >/dev/null 2>&1; then
  echo "Tip (for YouTube video/audio + MP3 conversion):"
  echo "  sudo apt install -y yt-dlp ffmpeg"
fi
