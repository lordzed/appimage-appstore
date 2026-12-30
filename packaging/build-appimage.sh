#!/usr/bin/env bash
# Build a self-contained x86_64 AppImage of AppImage Appstore.
#
# Requirements: Linux x86_64, Rust toolchain, curl, FUSE not required because
# the tools run with APPIMAGE_EXTRACT_AND_RUN=1. Intended for Ubuntu 22.04+
# (and the GitHub Actions `package-appimage` job).
#
# Usage:
#   packaging/build-appimage.sh            # build binary + AppImage
#   SKIP_BUILD=1 packaging/build-appimage.sh   # reuse target/release/appstore
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
DIST="$ROOT/dist"
APPDIR="$DIST/AppDir"
TOOLS="$DIST/tools"
mkdir -p "$DIST" "$TOOLS"

if [ "${SKIP_BUILD:-0}" != "1" ]; then
  cargo build --release -p appstore
fi

rm -rf "$APPDIR"
install -Dm755 target/release/appstore "$APPDIR/usr/bin/appstore"
install -Dm755 packaging/AppRun "$APPDIR/AppRun"
install -Dm644 packaging/appimage-appstore.desktop \
  "$APPDIR/usr/share/applications/appimage-appstore.desktop"
install -Dm644 packaging/appimage-appstore.metainfo.xml \
  "$APPDIR/usr/share/metainfo/appimage-appstore.metainfo.xml"
sed -i "s/^X-AppImage-Version=.*/X-AppImage-Version=${VERSION}/" \
  "$APPDIR/usr/share/applications/appimage-appstore.desktop"
for size in 32 64 128 256 512; do
  install -Dm644 "packaging/icons/${size}x${size}.png" \
    "$APPDIR/usr/share/icons/hicolor/${size}x${size}/apps/appimage-appstore.png"
done
install -Dm644 packaging/icons/256x256.png "$APPDIR/appimage-appstore.png"

fetch_tool() {
  local name="$1" url="$2"
  if [ ! -x "$TOOLS/$name" ]; then
    echo "Downloading $name ..."
    curl -fL --retry 3 --retry-delay 2 -o "$TOOLS/$name" "$url"
    chmod +x "$TOOLS/$name"
  fi
}

fetch_tool linuxdeploy \
  "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage"
fetch_tool linuxdeploy-plugin-appimage \
  "https://github.com/linuxdeploy/linuxdeploy-plugin-appimage/releases/download/continuous/linuxdeploy-plugin-appimage-x86_64.AppImage"
fetch_tool appimagetool \
  "https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-x86_64.AppImage"

export PATH="$TOOLS:$PATH"
export APPIMAGE_EXTRACT_AND_RUN=1
export ARCH=x86_64
export OUTPUT="appimage-appstore-${VERSION}-x86_64.AppImage"

cd "$DIST"
linuxdeploy \
  --appdir "$APPDIR" \
  --custom-apprun "$ROOT/packaging/AppRun" \
  --desktop-file "$APPDIR/usr/share/applications/appimage-appstore.desktop" \
  --icon-file "$APPDIR/usr/share/icons/hicolor/256x256/apps/appimage-appstore.png" \
  --output appimage

if [ ! -f "$DIST/$OUTPUT" ]; then
  # linuxdeploy derives the output name from the desktop file when OUTPUT is
  # ignored by older plugin builds; normalise it to our release name.
  found="$(ls -t "$DIST"/*.AppImage 2>/dev/null | head -n 1 || true)"
  if [ -n "$found" ] && [ "$found" != "$DIST/$OUTPUT" ]; then
    mv "$found" "$DIST/$OUTPUT"
  fi
fi
[ -f "$DIST/$OUTPUT" ] || { echo "AppImage was not produced" >&2; exit 1; }
chmod +x "$DIST/$OUTPUT"
echo "Built $DIST/$OUTPUT"
