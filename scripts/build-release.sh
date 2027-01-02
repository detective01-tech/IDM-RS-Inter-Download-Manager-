#!/usr/bin/env bash
set -euo pipefail

SKIP_BUILD=0
WITH_DEBUG=0
BUNDLE_MEDIA=0
while [ $# -gt 0 ]; do
  case "$1" in
    --skip-build)
      SKIP_BUILD=1
      shift
      ;;
    --with-debug)
      WITH_DEBUG=1
      shift
      ;;
    --bundle-media)
      BUNDLE_MEDIA=1
      shift
      ;;
    *)
      echo "Unknown option: $1"
      echo "Usage: ./scripts/build-release.sh [--skip-build] [--with-debug] [--bundle-media]"
      exit 1
      ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(grep -m1 '^version = ' Cargo.toml | cut -d'"' -f2)"
REPO_URL="https://github.com/detective01-tech/IDM-RS-Inter-Download-Manager-"
DIST_DIR="$ROOT_DIR/dist"
WORK_DIR="$DIST_DIR/.staging"

if [ "$SKIP_BUILD" -eq 0 ]; then
  if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
  fi
  echo "Building release binaries..."
  cargo build --release --locked
  if [ "$WITH_DEBUG" -eq 1 ]; then
    echo "Building debug binaries..."
    cargo build --locked
  fi
fi

REL_BIN="$ROOT_DIR/target/release/idm-rs"
REL_HOST="$ROOT_DIR/target/release/idm-rs-host"
if [ ! -f "$REL_BIN" ] || [ ! -f "$REL_HOST" ]; then
  echo "Error: release binaries missing in target/release/."
  exit 1
fi

rm -rf "$DIST_DIR"
mkdir -p "$DIST_DIR" "$WORK_DIR"

# Optionally fetch static ffmpeg + latest yt-dlp for true all-in-one single-package installs
BUNDLE_DIR="$WORK_DIR/bundled-tools"
if [ "$BUNDLE_MEDIA" -eq 1 ]; then
  mkdir -p "$BUNDLE_DIR"
  echo "Downloading latest official yt-dlp (Linux x86_64)..."
  curl -4 -sSfL https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp -o "$BUNDLE_DIR/yt-dlp"
  chmod 755 "$BUNDLE_DIR/yt-dlp"

  echo "Downloading static ffmpeg (BtbN linux64-gpl)..."
  FF_ARCHIVE="$WORK_DIR/ffmpeg-linux64.tar.xz"
  curl -4 -sSfL https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz -o "$FF_ARCHIVE"
  FF_EXTRACT="$WORK_DIR/ffmpeg-extract"
  mkdir -p "$FF_EXTRACT"
  tar -xf "$FF_ARCHIVE" -C "$FF_EXTRACT" --wildcards '*/bin/ffmpeg'
  FF_BIN="$(find "$FF_EXTRACT" -type f -name ffmpeg | head -n1)"
  if [ -z "$FF_BIN" ]; then
    echo "Error: failed to extract ffmpeg from archive."
    exit 1
  fi
  install -m 755 "$FF_BIN" "$BUNDLE_DIR/ffmpeg"
  rm -rf "$FF_ARCHIVE" "$FF_EXTRACT"

  echo "Downloading QuickJS-ng JS runtime (qjs) for YouTube EJS challenges..."
  curl -4 -sSfL https://github.com/quickjs-ng/quickjs/releases/latest/download/qjs-linux-x86_64 -o "$BUNDLE_DIR/qjs"
  chmod 755 "$BUNDLE_DIR/qjs"
  echo "  Bundled tools ready: $(du -h "$BUNDLE_DIR/ffmpeg" "$BUNDLE_DIR/yt-dlp" "$BUNDLE_DIR/qjs" | tr '\n' ' ')"
fi

# Detect minimum glibc version required by the compiled binary
MIN_GLIBC="$(objdump -T "$REL_BIN" 2>/dev/null | grep -oE 'GLIBC_[0-9]+\.[0-9]+' | sed 's/GLIBC_//' | sort -Vu | tail -n1 || true)"
if [ -n "$MIN_GLIBC" ]; then
  LIBC_DEP="libc6 (>= $MIN_GLIBC)"
else
  LIBC_DEP="libc6"
fi
echo "Packaging IDM-RS v${VERSION} (detected min glibc: ${MIN_GLIBC:-unknown})"

# ------------------------------------------------------------------
# 1. Universal Linux Release Tarball (Arch, Fedora, openSUSE, ALL)
# ------------------------------------------------------------------
UNI_NAME="idm-rs-${VERSION}-linux-x86_64"
UNI_DIR="$WORK_DIR/$UNI_NAME"
mkdir -p "$UNI_DIR/bin"
install -m 755 "$REL_BIN" "$UNI_DIR/bin/idm-rs"
install -m 755 "$REL_HOST" "$UNI_DIR/bin/idm-rs-host"
if command -v strip >/dev/null 2>&1; then
  strip "$UNI_DIR/bin/idm-rs" "$UNI_DIR/bin/idm-rs-host" || true
fi
if [ -f "$BUNDLE_DIR/ffmpeg" ]; then
  install -m 755 "$BUNDLE_DIR/ffmpeg" "$UNI_DIR/bin/ffmpeg"
fi
if [ -f "$BUNDLE_DIR/yt-dlp" ]; then
  install -m 755 "$BUNDLE_DIR/yt-dlp" "$UNI_DIR/bin/yt-dlp"
fi
if [ -f "$BUNDLE_DIR/qjs" ]; then
  install -m 755 "$BUNDLE_DIR/qjs" "$UNI_DIR/bin/qjs"
fi
cp -a "$ROOT_DIR/assets" "$UNI_DIR/assets"
cp -a "$ROOT_DIR/extension" "$UNI_DIR/extension"
install -m 755 "$ROOT_DIR/install.sh" "$UNI_DIR/install.sh"
install -m 755 "$ROOT_DIR/uninstall.sh" "$UNI_DIR/uninstall.sh"
cp -a "$ROOT_DIR/README.md" "$UNI_DIR/README.md"
cp -a "$ROOT_DIR/Cargo.toml" "$UNI_DIR/Cargo.toml"
cp -a "$ROOT_DIR/THIRD_PARTY_NOTICES.txt" "$UNI_DIR/THIRD_PARTY_NOTICES.txt"
find "$UNI_DIR" -type d -exec chmod 755 {} +

GZIP=-9 tar -C "$WORK_DIR" -czf "$DIST_DIR/${UNI_NAME}.tar.gz" "$UNI_NAME"
echo "  Created dist/${UNI_NAME}.tar.gz"

# ------------------------------------------------------------------
# 2. Debian / Ubuntu / Zorin OS / Linux Mint / Pop!_OS / Kali (.deb)
# ------------------------------------------------------------------
if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_NAME="idm-rs_${VERSION}_amd64"
  DEB_DIR="$WORK_DIR/$DEB_NAME"
  mkdir -p \
    "$DEB_DIR/DEBIAN" \
    "$DEB_DIR/usr/bin" \
    "$DEB_DIR/usr/share/applications" \
    "$DEB_DIR/usr/share/icons/hicolor/scalable/apps" \
    "$DEB_DIR/usr/share/icons/hicolor/256x256/apps" \
    "$DEB_DIR/usr/share/idm-rs" \
    "$DEB_DIR/usr/lib/mozilla/native-messaging-hosts"

  install -m 755 "$UNI_DIR/bin/idm-rs" "$DEB_DIR/usr/bin/idm-rs"
  install -m 755 "$UNI_DIR/bin/idm-rs-host" "$DEB_DIR/usr/bin/idm-rs-host"
  if [ -f "$BUNDLE_DIR/ffmpeg" ] || [ -f "$BUNDLE_DIR/yt-dlp" ] || [ -f "$BUNDLE_DIR/qjs" ]; then
    mkdir -p "$DEB_DIR/usr/lib/idm-rs/bin"
    if [ -f "$BUNDLE_DIR/ffmpeg" ]; then
      install -m 755 "$BUNDLE_DIR/ffmpeg" "$DEB_DIR/usr/lib/idm-rs/bin/ffmpeg"
    fi
    if [ -f "$BUNDLE_DIR/yt-dlp" ]; then
      install -m 755 "$BUNDLE_DIR/yt-dlp" "$DEB_DIR/usr/lib/idm-rs/bin/yt-dlp"
    fi
    if [ -f "$BUNDLE_DIR/qjs" ]; then
      install -m 755 "$BUNDLE_DIR/qjs" "$DEB_DIR/usr/lib/idm-rs/bin/qjs"
    fi
  fi
  mkdir -p "$DEB_DIR/usr/share/doc/idm-rs"
  install -m 644 "$ROOT_DIR/THIRD_PARTY_NOTICES.txt" "$DEB_DIR/usr/share/doc/idm-rs/THIRD_PARTY_NOTICES.txt"
  install -m 644 "$ROOT_DIR/assets/idm-rs.svg" "$DEB_DIR/usr/share/icons/hicolor/scalable/apps/idm-rs.svg"
  install -m 644 "$ROOT_DIR/assets/idm-rs.png" "$DEB_DIR/usr/share/icons/hicolor/256x256/apps/idm-rs.png"
  cp -a "$ROOT_DIR/extension" "$DEB_DIR/usr/share/idm-rs/extension"

  # Helper command to register a Chromium/Brave/Edge/Vivaldi extension ID & update yt-dlp
  cat > "$DEB_DIR/usr/bin/idm-rs-setup-browser" <<'HELPER'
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
      echo "Usage: idm-rs-setup-browser [--chrome-ext-id <EXTENSION_ID>]"
      exit 1
      ;;
  esac
done

BIN_DIR="$HOME/.local/bin"
mkdir -p "$BIN_DIR"
if command -v curl >/dev/null 2>&1; then
  echo "Checking/updating latest yt-dlp in $BIN_DIR/yt-dlp..."
  if curl -4 -sSfL https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp -o "$BIN_DIR/yt-dlp.tmp"; then
    chmod 755 "$BIN_DIR/yt-dlp.tmp"
    mv "$BIN_DIR/yt-dlp.tmp" "$BIN_DIR/yt-dlp"
    echo "  yt-dlp updated to $("$BIN_DIR/yt-dlp" --version)"
  else
    rm -f "$BIN_DIR/yt-dlp.tmp"
    echo "  Warning: could not fetch latest yt-dlp (offline?)."
  fi
fi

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
  "path": "/usr/bin/idm-rs-host",
  "type": "stdio",
  "allowed_origins": [
    $ALLOWED_ORIGINS
  ]
}
EOF
done

FF_NM_DIR="$HOME/.mozilla/native-messaging-hosts"
mkdir -p "$FF_NM_DIR"
cat > "$FF_NM_DIR/com.idmrs.host.json" <<EOF
{
  "name": "com.idmrs.host",
  "description": "IDM-RS Native Messaging Host",
  "path": "/usr/bin/idm-rs-host",
  "type": "stdio",
  "allowed_extensions": [
    "idm-rs@local"
  ]
}
EOF

echo "IDM-RS browser integration configured!"
echo "Unpacked extension folder: /usr/share/idm-rs/extension"
if [ -z "$CHROME_EXT_ID" ]; then
  echo "  1. Open chrome://extensions -> enable Developer mode -> Load unpacked -> /usr/share/idm-rs/extension"
  echo "  2. Copy the Extension ID and run: idm-rs-setup-browser --chrome-ext-id <YOUR_EXTENSION_ID>"
else
  echo "Registered Chrome/Chromium/Brave/Edge/Vivaldi extension ID: $CHROME_EXT_ID"
fi
echo "Firefox: about:debugging -> This Firefox -> Load Temporary Add-on -> /usr/share/idm-rs/extension/manifest.firefox.json"
HELPER
  chmod 755 "$DEB_DIR/usr/bin/idm-rs-setup-browser"

  cat > "$DEB_DIR/usr/share/applications/idm-rs.desktop" <<'EOF'
[Desktop Entry]
Name=Internet Download Manager (IDM-RS)
GenericName=Download Manager
Comment=Classic IDM-style multi-connection download manager for Linux
Exec=/usr/bin/idm-rs %u
Icon=idm-rs
Terminal=false
Type=Application
Categories=Network;FileTransfer;
StartupWMClass=idm-rs
Actions=OpenHome;

[Desktop Action OpenHome]
Name=Open IDM Home
Exec=/usr/bin/idm-rs
EOF

  # Firefox works system-wide immediately
  cat > "$DEB_DIR/usr/lib/mozilla/native-messaging-hosts/com.idmrs.host.json" <<'EOF'
{
  "name": "com.idmrs.host",
  "description": "IDM-RS Native Messaging Host",
  "path": "/usr/bin/idm-rs-host",
  "type": "stdio",
  "allowed_extensions": [
    "idm-rs@local"
  ]
}
EOF

  # Do NOT ship empty /etc/*/native-messaging-hosts manifests for Chromium browsers:
  # an empty allowed_origins: [] file causes Chrome/Brave to reject the host with
  # "Access to the specified native messaging host is forbidden."
  # Users register their explicit Extension ID per-user via the first-run popup or idm-rs-setup-browser.

  INSTALLED_KB="$(du -sk "$DEB_DIR/usr" | awk '{s+=$1} END {print s}')"
  cat > "$DEB_DIR/DEBIAN/control" <<EOF
Package: idm-rs
Version: ${VERSION}
Section: net
Priority: optional
Architecture: amd64
Installed-Size: ${INSTALLED_KB}
Depends: ${LIBC_DEP}, libgcc-s1, ca-certificates
Recommends: ffmpeg, yt-dlp, curl
Maintainer: IDM-RS <https://github.com/detective01-tech/IDM-RS-Inter-Download-Manager->
Homepage: ${REPO_URL}
Description: Classic Internet Download Manager (IDM) recreation for Linux
 Pure-Rust multi-connection HTTP/HTTPS download manager with classic Windows
 IDM UI/UX, segmented acceleration, pause/resume persistence, speed limiter,
 queue scheduler, site grabber, batch downloads, duplicate detection, and
 YouTube/streaming video & audio support with browser integration.
EOF

  cat > "$DEB_DIR/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
# Clean up empty placeholder manifests shipped by v0.8.0-v0.8.2 if present
for stale in \
  /etc/opt/chrome/native-messaging-hosts/com.idmrs.host.json \
  /etc/chromium/native-messaging-hosts/com.idmrs.host.json \
  /etc/brave/native-messaging-hosts/com.idmrs.host.json; do
  if [ -f "$stale" ] && grep -q '"allowed_origins": \[\]' "$stale" 2>/dev/null; then
    rm -f "$stale"
  fi
done
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
if pgrep -x idm-rs >/dev/null 2>&1; then
  echo "Note: An older IDM-RS process is still running in memory."
  echo "      Close it (or run: pkill -x idm-rs) so the updated version starts cleanly."
fi
exit 0
EOF
  chmod 755 "$DEB_DIR/DEBIAN/postinst"

  cat > "$DEB_DIR/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
exit 0
EOF
  chmod 755 "$DEB_DIR/DEBIAN/postrm"

  find "$DEB_DIR" -type d -exec chmod 755 {} +
  find "$DEB_DIR/usr/share/idm-rs/extension" -type f -exec chmod 644 {} +
  chmod 644 "$DEB_DIR/DEBIAN/control" "$DEB_DIR/usr/share/applications/idm-rs.desktop" \
    "$DEB_DIR/usr/lib/mozilla/native-messaging-hosts/com.idmrs.host.json"
  chmod 755 "$DEB_DIR/DEBIAN" "$DEB_DIR/DEBIAN/postinst" "$DEB_DIR/DEBIAN/postrm"
  dpkg-deb --build -Zxz -z9 --root-owner-group "$DEB_DIR" "$DIST_DIR/${DEB_NAME}.deb" >/dev/null
  echo "  Created dist/${DEB_NAME}.deb"
fi

# ------------------------------------------------------------------
# 3. Optional Debug Build Tarball (unstripped symbols for debugging)
# ------------------------------------------------------------------
if [ "$WITH_DEBUG" -eq 1 ]; then
  DBG_BIN="$ROOT_DIR/target/debug/idm-rs"
  DBG_HOST="$ROOT_DIR/target/debug/idm-rs-host"
  if [ -f "$DBG_BIN" ] && [ -f "$DBG_HOST" ]; then
    DBG_NAME="idm-rs-${VERSION}-linux-x86_64-debug"
    DBG_DIR="$WORK_DIR/$DBG_NAME"
    mkdir -p "$DBG_DIR/bin"
    install -m 755 "$DBG_BIN" "$DBG_DIR/bin/idm-rs"
    install -m 755 "$DBG_HOST" "$DBG_DIR/bin/idm-rs-host"
    cp -a "$ROOT_DIR/assets" "$DBG_DIR/assets"
    cp -a "$ROOT_DIR/extension" "$DBG_DIR/extension"
    install -m 755 "$ROOT_DIR/install.sh" "$DBG_DIR/install.sh"
    install -m 755 "$ROOT_DIR/uninstall.sh" "$DBG_DIR/uninstall.sh"
    cp -a "$ROOT_DIR/README.md" "$DBG_DIR/README.md"
    cp -a "$ROOT_DIR/Cargo.toml" "$DBG_DIR/Cargo.toml"
    find "$DBG_DIR" -type d -exec chmod 755 {} +
    tar -C "$WORK_DIR" -czf "$DIST_DIR/${DBG_NAME}.tar.gz" "$DBG_NAME"
    echo "  Created dist/${DBG_NAME}.tar.gz"
  else
    echo "  Warning: debug binaries not found; skipping debug tarball."
  fi
fi

# ------------------------------------------------------------------
# 4. Arch Linux / Manjaro / EndeavourOS PKGBUILD
# ------------------------------------------------------------------
UNI_SHA256="$(sha256sum "$DIST_DIR/${UNI_NAME}.tar.gz" | awk '{print $1}')"
cat > "$DIST_DIR/PKGBUILD" <<EOF
# Maintainer: IDM-RS <${REPO_URL}>
pkgname=idm-rs-bin
pkgver=${VERSION}
pkgrel=1
pkgdesc="Classic Internet Download Manager (IDM) recreation for Linux (pre-built binary)"
arch=('x86_64')
url="${REPO_URL}"
license=('MIT')
depends=('glibc' 'gcc-libs' 'ca-certificates')
optdepends=('yt-dlp: YouTube and streaming video/audio downloads'
            'ffmpeg: Merging video+audio streams and MP3 conversion'
            'curl: Auto-updating yt-dlp via idm-rs-setup-browser')
provides=('idm-rs')
conflicts=('idm-rs')
source=("${REPO_URL}/releases/download/v\${pkgver}/idm-rs-\${pkgver}-linux-x86_64.tar.gz")
sha256sums=('${UNI_SHA256}')

package() {
  cd "\$srcdir/idm-rs-\${pkgver}-linux-x86_64"
  install -Dm755 bin/idm-rs "\$pkgdir/usr/bin/idm-rs"
  install -Dm755 bin/idm-rs-host "\$pkgdir/usr/bin/idm-rs-host"
  if [ -f bin/ffmpeg ]; then
    install -Dm755 bin/ffmpeg "\$pkgdir/usr/lib/idm-rs/bin/ffmpeg"
  fi
  if [ -f bin/yt-dlp ]; then
    install -Dm755 bin/yt-dlp "\$pkgdir/usr/lib/idm-rs/bin/yt-dlp"
  fi
  if [ -f bin/qjs ]; then
    install -Dm755 bin/qjs "\$pkgdir/usr/lib/idm-rs/bin/qjs"
  fi
  install -Dm644 THIRD_PARTY_NOTICES.txt "\$pkgdir/usr/share/doc/idm-rs/THIRD_PARTY_NOTICES.txt"
  install -Dm644 assets/idm-rs.svg "\$pkgdir/usr/share/icons/hicolor/scalable/apps/idm-rs.svg"
  install -Dm644 assets/idm-rs.png "\$pkgdir/usr/share/icons/hicolor/256x256/apps/idm-rs.png"
  install -d "\$pkgdir/usr/share/idm-rs/extension"
  cp -a extension/. "\$pkgdir/usr/share/idm-rs/extension/"
  install -Dm644 /dev/stdin "\$pkgdir/usr/share/applications/idm-rs.desktop" <<DESKTOP
[Desktop Entry]
Name=Internet Download Manager (IDM-RS)
GenericName=Download Manager
Comment=Classic IDM-style multi-connection download manager for Linux
Exec=/usr/bin/idm-rs %u
Icon=idm-rs
Terminal=false
Type=Application
Categories=Network;FileTransfer;
StartupWMClass=idm-rs
Actions=OpenHome;

[Desktop Action OpenHome]
Name=Open IDM Home
Exec=/usr/bin/idm-rs
DESKTOP
  install -Dm644 /dev/stdin "\$pkgdir/usr/lib/mozilla/native-messaging-hosts/com.idmrs.host.json" <<FFJSON
{
  "name": "com.idmrs.host",
  "description": "IDM-RS Native Messaging Host",
  "path": "/usr/bin/idm-rs-host",
  "type": "stdio",
  "allowed_extensions": [
    "idm-rs@local"
  ]
}
FFJSON
}
EOF
echo "  Created dist/PKGBUILD"

# ------------------------------------------------------------------
# 5. SHA-256 Checksums
# ------------------------------------------------------------------
rm -rf "$WORK_DIR"
(
  cd "$DIST_DIR"
  sha256sum ./* > SHA256SUMS.txt
)
echo "  Created dist/SHA256SUMS.txt"
ls -lh "$DIST_DIR"
