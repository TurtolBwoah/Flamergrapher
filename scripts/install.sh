#!/bin/sh
# Installs the latest Flamegrapher release for this user.
#   curl -fsSL https://raw.githubusercontent.com/TurtolBwoah/Flamergrapher/main/scripts/install.sh | sh
# Env: FLAMEGRAPHER_VERSION=v0.1.0 (default: latest), FLAMEGRAPHER_BIN_DIR (default: ~/.local/bin)
set -eu
REPO=TurtolBwoah/Flamergrapher
VERSION=${FLAMEGRAPHER_VERSION:-latest}
BIN_DIR=${FLAMEGRAPHER_BIN_DIR:-$HOME/.local/bin}
if [ "$VERSION" = latest ]; then BASE="https://github.com/$REPO/releases/latest/download"; else BASE="https://github.com/$REPO/releases/download/$VERSION"; fi

say() { printf 'flamegrapher: %s\n' "$*"; }
fetch() {
  if command -v curl >/dev/null 2>&1; then curl -fsSL "$1" -o "$2"; else wget -qO "$2" "$1"; fi
}
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
mkdir -p "$BIN_DIR"

case "$(uname -s)" in
  Linux)
    case "$(uname -m)" in x86_64|amd64) ARCH=amd64 ;; aarch64|arm64) ARCH=arm64 ;; *) say "unsupported CPU $(uname -m)"; exit 1 ;; esac
    say "downloading flamegrapher-linux-$ARCH.tar.gz"
    fetch "$BASE/flamegrapher-linux-$ARCH.tar.gz" "$TMP/fg.tgz"
    tar -xzf "$TMP/fg.tgz" -C "$TMP"
    install -m755 "$TMP/flamegrapher/flamegrapher" "$BIN_DIR/flamegrapher"
    DATA=${XDG_DATA_HOME:-$HOME/.local/share}
    mkdir -p "$DATA/applications" "$DATA/mime/packages" "$DATA/icons/hicolor/256x256/apps"
    sed "s|^Exec=flamegrapher|Exec=$BIN_DIR/flamegrapher|" "$TMP/flamegrapher/flamegrapher.desktop" > "$DATA/applications/flamegrapher.desktop"
    cp "$TMP/flamegrapher/flamegrapher-mime.xml" "$DATA/mime/packages/flamegrapher.xml"
    cp "$TMP/flamegrapher/flamegrapher.png" "$DATA/icons/hicolor/256x256/apps/flamegrapher.png"
    command -v update-mime-database >/dev/null 2>&1 && update-mime-database "$DATA/mime" >/dev/null 2>&1 || true
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q "$DATA/applications" || true
    command -v xdg-mime >/dev/null 2>&1 && xdg-mime default flamegrapher.desktop application/x-flamegraph || true
    ;;
  Darwin)
    say "downloading flamegrapher-macos.tar.gz"
    fetch "$BASE/flamegrapher-macos.tar.gz" "$TMP/fg.tgz"
    mkdir -p "$HOME/Applications"
    rm -rf "$HOME/Applications/Flamegrapher.app"
    tar -xzf "$TMP/fg.tgz" -C "$HOME/Applications"
    xattr -dr com.apple.quarantine "$HOME/Applications/Flamegrapher.app" 2>/dev/null || true
    ln -sf "$HOME/Applications/Flamegrapher.app/Contents/Resources/bin/flamegrapher" "$BIN_DIR/flamegrapher"
    /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$HOME/Applications/Flamegrapher.app" 2>/dev/null || true
    ;;
  *) say "unsupported OS $(uname -s); on Windows use install.ps1"; exit 1 ;;
esac

say "installed $("$BIN_DIR/flamegrapher" --version 2>/dev/null || echo flamegrapher) to $BIN_DIR"
case ":$PATH:" in *":$BIN_DIR:"*) ;; *) say "add $BIN_DIR to your PATH (e.g. in ~/.profile): export PATH=\"$BIN_DIR:\$PATH\"" ;; esac
