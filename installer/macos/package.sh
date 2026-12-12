#!/usr/bin/env bash
# Builds dist/Flamegrapher.dmg and dist/flamegrapher-macos.tar.gz from a
# universal (or single-arch) binary. Runs on macOS (CI).
#   installer/macos/package.sh <path/to/flamegrapher> <version>
#
# macOS delivers double-clicked documents as an Apple Event, not argv, so the
# .app is a tiny AppleScript applet whose `on open` handler starts the real
# binary (bundled in Contents/Resources/bin) with the file path.
set -euo pipefail
BIN=${1:?binary}; VERSION=${2:?version}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT=$ROOT/dist; mkdir -p "$OUT"
WORK=$(mktemp -d); APP=$WORK/Flamegrapher.app

cat > "$WORK/launcher.applescript" <<'AS'
on run
	set bin to POSIX path of (path to me) & "Contents/Resources/bin/flamegrapher"
	display dialog "Open a .flamegraph file with Flamegrapher, or run `flamegrapher <file>` in a terminal." buttons {"OK"} default button 1 with title "Flamegrapher"
end run
on open theFiles
	set bin to POSIX path of (path to me) & "Contents/Resources/bin/flamegrapher"
	repeat with f in theFiles
		do shell script quoted form of bin & " open " & quoted form of (POSIX path of f) & " > /dev/null 2>&1 &"
	end repeat
end open
AS
osacompile -o "$APP" "$WORK/launcher.applescript"
mkdir -p "$APP/Contents/Resources/bin"
cp "$BIN" "$APP/Contents/Resources/bin/flamegrapher"
chmod +x "$APP/Contents/Resources/bin/flamegrapher"
cp "$ROOT/assets/icon.icns" "$APP/Contents/Resources/applet.icns"

PB=/usr/libexec/PlistBuddy
PL="$APP/Contents/Info.plist"
$PB -c "Set :CFBundleIdentifier io.github.turtolbwoah.flamegrapher" "$PL" 2>/dev/null || $PB -c "Add :CFBundleIdentifier string io.github.turtolbwoah.flamegrapher" "$PL"
$PB -c "Add :CFBundleShortVersionString string $VERSION" "$PL" 2>/dev/null || $PB -c "Set :CFBundleShortVersionString $VERSION" "$PL"
$PB -c "Set :CFBundleName Flamegrapher" "$PL" 2>/dev/null || true
$PB -c "Delete :CFBundleDocumentTypes" "$PL" 2>/dev/null || true
$PB -c "Add :CFBundleDocumentTypes array" "$PL"
$PB -c "Add :CFBundleDocumentTypes:0 dict" "$PL"
$PB -c "Add :CFBundleDocumentTypes:0:CFBundleTypeName string 'Flame graph'" "$PL"
$PB -c "Add :CFBundleDocumentTypes:0:CFBundleTypeRole string Viewer" "$PL"
$PB -c "Add :CFBundleDocumentTypes:0:LSHandlerRank string Owner" "$PL"
$PB -c "Add :CFBundleDocumentTypes:0:CFBundleTypeIconFile string applet" "$PL"
$PB -c "Add :CFBundleDocumentTypes:0:LSItemContentTypes array" "$PL"
$PB -c "Add :CFBundleDocumentTypes:0:LSItemContentTypes:0 string io.github.turtolbwoah.flamegraph" "$PL"
$PB -c "Add :UTExportedTypeDeclarations array" "$PL"
$PB -c "Add :UTExportedTypeDeclarations:0 dict" "$PL"
$PB -c "Add :UTExportedTypeDeclarations:0:UTTypeIdentifier string io.github.turtolbwoah.flamegraph" "$PL"
$PB -c "Add :UTExportedTypeDeclarations:0:UTTypeDescription string 'Flame graph'" "$PL"
$PB -c "Add :UTExportedTypeDeclarations:0:UTTypeConformsTo array" "$PL"
$PB -c "Add :UTExportedTypeDeclarations:0:UTTypeConformsTo:0 string public.data" "$PL"
$PB -c "Add :UTExportedTypeDeclarations:0:UTTypeTagSpecification dict" "$PL"
$PB -c "Add :UTExportedTypeDeclarations:0:UTTypeTagSpecification:public.filename-extension array" "$PL"
$PB -c "Add :UTExportedTypeDeclarations:0:UTTypeTagSpecification:public.filename-extension:0 string flamegraph" "$PL"
# Ad-hoc signature so Gatekeeper accepts the modified bundle locally (not notarized).
codesign --force --deep --sign - "$APP"

STAGE=$WORK/dmg; mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
cat > "$STAGE/Install command line tool.command" <<'SH'
#!/bin/sh
# Links the terminal command `flamegrapher` into /usr/local/bin.
APP="/Applications/Flamegrapher.app"
[ -d "$APP" ] || APP="$HOME/Applications/Flamegrapher.app"
sudo mkdir -p /usr/local/bin && sudo ln -sf "$APP/Contents/Resources/bin/flamegrapher" /usr/local/bin/flamegrapher && echo "Installed: flamegrapher"
SH
chmod +x "$STAGE/Install command line tool.command"
hdiutil create -volname Flamegrapher -srcfolder "$STAGE" -ov -format UDZO "$OUT/Flamegrapher.dmg"

# Archive used by scripts/install.sh.
tar -C "$WORK" -czf "$OUT/flamegrapher-macos.tar.gz" Flamegrapher.app
echo "built $OUT/Flamegrapher.dmg and $OUT/flamegrapher-macos.tar.gz"
