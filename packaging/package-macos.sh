#!/usr/bin/env bash
# Usage: packaging/package-macos.sh <version> [arm64|x86_64]
# Packages target/release/lmux into dist/lmux-<version>-macos-<arch>.dmg as a self-contained lmux.app: GTK and its
# libraries are copied into the bundle and re-linked, so users do not need Homebrew.
#
# Needs (brew): gtk4 dylibbundler. Signing: set MACOS_SIGN_IDENTITY to a "Developer ID Application: ..." identity for
# a real signature (hardened runtime); otherwise the app is ad-hoc signed and Gatekeeper asks users to approve it.
set -euo pipefail

VERSION="${1:?usage: package-macos.sh <version> [arch]}"
ARCH="${2:-$(uname -m)}"
[ "$ARCH" = "aarch64" ] && ARCH=arm64
IDENTITY="${MACOS_SIGN_IDENTITY:--}"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
BIN=target/release/lmux
[ -x "$BIN" ] || { echo "build first: cargo build --release" >&2; exit 1; }
command -v dylibbundler >/dev/null || { echo "install dylibbundler: brew install dylibbundler" >&2; exit 1; }
PREFIX="$(brew --prefix)"

OUT=dist
APP="$OUT/lmux.app"
mkdir -p "$OUT"
rm -rf "$APP" "$OUT"/lmux-*-macos-*.dmg
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Frameworks" "$APP/Contents/Resources/share/glib-2.0/schemas"

# The real binary keeps the name `lmux`: child terminals get its directory on PATH so `lmux notify` works.
install -m755 "$BIN" "$APP/Contents/MacOS/lmux"
strip -x "$APP/Contents/MacOS/lmux" || true
dylibbundler -od -b -cd -x "$APP/Contents/MacOS/lmux" -d "$APP/Contents/Frameworks/" -p @executable_path/../Frameworks/ >/dev/null 2>"$OUT/dylibbundler.log" || { cat "$OUT/dylibbundler.log" >&2; exit 1; }
rm -f "$OUT/dylibbundler.log"

# GTK needs its GSettings schemas at run time.
cp "$PREFIX"/share/glib-2.0/schemas/org.gtk.*.gschema.xml "$APP/Contents/Resources/share/glib-2.0/schemas/"
"$PREFIX/bin/glib-compile-schemas" "$APP/Contents/Resources/share/glib-2.0/schemas"

cat > "$APP/Contents/MacOS/lmux-launcher" <<'LAUNCH'
#!/bin/bash
DIR="$(cd "$(dirname "$0")" && pwd)"
RES="$DIR/../Resources"
export LMUX_BUNDLED=1
export LMUX_ORIG_XDG_DATA_DIRS="${XDG_DATA_DIRS:-}"
export XDG_DATA_DIRS="$RES/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export GSETTINGS_SCHEMA_DIR="$RES/share/glib-2.0/schemas"
exec "$DIR/lmux" "$@"
LAUNCH
chmod 755 "$APP/Contents/MacOS/lmux-launcher"

# Icon: build an .icns from the packaged PNGs.
ICONSET="$OUT/lmux.iconset"
rm -rf "$ICONSET"; mkdir -p "$ICONSET"
SRC=packaging/icons/hicolor
for pair in "16:icon_16x16" "32:icon_16x16@2x" "32:icon_32x32" "64:icon_32x32@2x" "128:icon_128x128" "256:icon_128x128@2x" "256:icon_256x256" "512:icon_256x256@2x" "512:icon_512x512"; do
  size="${pair%%:*}"; name="${pair#*:}"
  cp "$SRC/${size}x${size}/apps/dev.lmux.app.png" "$ICONSET/$name.png"
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/lmux.icns"
rm -rf "$ICONSET"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>lmux</string>
  <key>CFBundleDisplayName</key><string>lmux</string>
  <key>CFBundleIdentifier</key><string>dev.lmux.app</string>
  <key>CFBundleExecutable</key><string>lmux-launcher</string>
  <key>CFBundleIconFile</key><string>lmux</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Sign inside-out: libraries first, then the executables, then the bundle.
SIGN=(codesign --force --sign "$IDENTITY" --timestamp=none)
[ "$IDENTITY" != "-" ] && SIGN=(codesign --force --sign "$IDENTITY" --timestamp --options runtime)
find "$APP/Contents/Frameworks" -name '*.dylib' -exec "${SIGN[@]}" {} \; >/dev/null 2>&1
"${SIGN[@]}" "$APP/Contents/MacOS/lmux" >/dev/null 2>&1
"${SIGN[@]}" "$APP" >/dev/null 2>&1
codesign --verify --deep --strict "$APP"

# No Homebrew paths may remain.
if find "$APP" -type f \( -perm -u+x -o -name '*.dylib' \) -exec otool -L {} + 2>/dev/null | grep -E '/opt/homebrew|/usr/local/(opt|Cellar)'; then
  echo "bundle still links against Homebrew libraries" >&2
  exit 1
fi

DMG="$OUT/lmux-$VERSION-macos-$ARCH.dmg"
STAGE="$OUT/dmg"
rm -rf "$STAGE"; mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
hdiutil create -quiet -volname "lmux $VERSION" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
rm -rf "$STAGE"
[ "$IDENTITY" != "-" ] && codesign --force --sign "$IDENTITY" --timestamp "$DMG"
(cd "$OUT" && shasum -a 256 "$(basename "$DMG")" > "$(basename "$DMG").sha256")
ls -la "$OUT"
