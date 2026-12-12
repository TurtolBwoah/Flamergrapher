#!/usr/bin/env bash
# Builds dist/flamegrapher_<version>_<arch>.deb, dist/Flamegrapher-<arch>.AppImage
# and dist/flamegrapher-linux-<arch>.tar.gz. Runs on Linux (CI).
#   installer/linux/package.sh <path/to/flamegrapher> <version> [amd64|arm64]
set -euo pipefail
BIN=${1:?binary}; VERSION=${2:?version}; ARCH=${3:-amd64}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
HERE=$ROOT/installer/linux
OUT=$ROOT/dist; mkdir -p "$OUT"
WORK=$(mktemp -d)

# --- tarball (used by scripts/install.sh) ---
T=$WORK/flamegrapher
mkdir -p "$T"
cp "$BIN" "$T/flamegrapher"; chmod +x "$T/flamegrapher"
cp "$HERE/flamegrapher.desktop" "$HERE/flamegrapher-mime.xml" "$T/"
cp "$ROOT/assets/icon.png" "$T/flamegrapher.png"
cp "$ROOT/sdk/c/flamegrapher.h" "$T/"
tar -C "$WORK" -czf "$OUT/flamegrapher-linux-$ARCH.tar.gz" flamegrapher

# --- .deb ---
D=$WORK/deb
install -Dm755 "$BIN" "$D/usr/bin/flamegrapher"
install -Dm644 "$HERE/flamegrapher.desktop" "$D/usr/share/applications/flamegrapher.desktop"
install -Dm644 "$HERE/flamegrapher-mime.xml" "$D/usr/share/mime/packages/flamegrapher.xml"
install -Dm644 "$ROOT/assets/icon.png" "$D/usr/share/icons/hicolor/256x256/apps/flamegrapher.png"
install -Dm644 "$ROOT/sdk/c/flamegrapher.h" "$D/usr/include/flamegrapher.h"
mkdir -p "$D/DEBIAN"
cat > "$D/DEBIAN/control" <<CTL
Package: flamegrapher
Version: $VERSION
Section: devel
Priority: optional
Architecture: $ARCH
Maintainer: Flamegrapher contributors <noreply@users.noreply.github.com>
Homepage: https://github.com/TurtolBwoah/Flamergrapher
Depends: libc6, libgl1, libxkbcommon0
Description: Fast flame graph viewer and converter
 Opens .flamegraph files in an interactive window and converts them to
 SVG, HTML, PNG and JSON.
CTL
cat > "$D/DEBIAN/postinst" <<'SH'
#!/bin/sh
set -e
command -v update-mime-database >/dev/null && update-mime-database /usr/share/mime || true
command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q /usr/share/icons/hicolor || true
SH
cp "$D/DEBIAN/postinst" "$D/DEBIAN/postrm"
chmod 755 "$D/DEBIAN/postinst" "$D/DEBIAN/postrm"
dpkg-deb --root-owner-group --build "$D" "$OUT/flamegrapher_${VERSION}_${ARCH}.deb"

# --- AppImage ---
A=$WORK/AppDir
install -Dm755 "$BIN" "$A/usr/bin/flamegrapher"
cp "$HERE/flamegrapher.desktop" "$A/flamegrapher.desktop"
cp "$ROOT/assets/icon.png" "$A/flamegrapher.png"
cat > "$A/AppRun" <<'SH'
#!/bin/sh
HERE=$(dirname "$(readlink -f "$0")")
exec "$HERE/usr/bin/flamegrapher" "$@"
SH
chmod +x "$A/AppRun"
case $ARCH in amd64) AI=x86_64 ;; arm64) AI=aarch64 ;; *) AI=$ARCH ;; esac
if [ ! -x "$WORK/appimagetool" ]; then
  curl -fsSL -o "$WORK/appimagetool" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$AI.AppImage"
  chmod +x "$WORK/appimagetool"
fi
ARCH=$AI APPIMAGE_EXTRACT_AND_RUN=1 "$WORK/appimagetool" "$A" "$OUT/Flamegrapher-$AI.AppImage"
echo "built packages in $OUT"
