#!/usr/bin/env bash
# Usage: packaging/package.sh <version> [x86_64|aarch64]
# Packages target/release/lmux into dist/ as a .tar.gz and a .deb, plus SHA256SUMS.
set -euo pipefail

VERSION="${1:?usage: package.sh <version> [arch]}"
ARCH="${2:-x86_64}"
case "$ARCH" in
  x86_64) DEB_ARCH=amd64 ;;
  aarch64) DEB_ARCH=arm64 ;;
  *) echo "unsupported arch: $ARCH" >&2; exit 1 ;;
esac

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

BIN=target/release/lmux
[ -x "$BIN" ] || { echo "build first: cargo build --release" >&2; exit 1; }

OUT=dist
rm -rf "$OUT"
mkdir -p "$OUT"

STAGE="$OUT/lmux-$VERSION-linux-$ARCH"
mkdir -p "$STAGE/bin" "$STAGE/share/applications"
install -m755 "$BIN" "$STAGE/bin/lmux"
strip "$STAGE/bin/lmux" || true
install -m644 packaging/dev.lmux.app.desktop "$STAGE/share/applications/"
(cd packaging/icons && find hicolor -type f \( -name '*.png' -o -name '*.svg' \) -exec install -Dm644 {} "../../$STAGE/share/icons/{}" \;)
cp README.md "$STAGE/"
tar -C "$OUT" -czf "$OUT/lmux-$VERSION-linux-$ARCH.tar.gz" "lmux-$VERSION-linux-$ARCH"
rm -rf "$STAGE"

DEB="$OUT/deb"
mkdir -p "$DEB/DEBIAN" "$DEB/usr/bin" "$DEB/usr/share/applications"
install -m755 "$BIN" "$DEB/usr/bin/lmux"
strip "$DEB/usr/bin/lmux" || true
install -m644 packaging/dev.lmux.app.desktop "$DEB/usr/share/applications/"
(cd packaging/icons && find hicolor -type f \( -name '*.png' -o -name '*.svg' \) -exec install -Dm644 {} "../../$DEB/usr/share/icons/{}" \;)
SIZE_KB=$(du -sk "$DEB/usr" | cut -f1)
cat > "$DEB/DEBIAN/control" <<CONTROL
Package: lmux
Version: $VERSION
Section: utils
Priority: optional
Architecture: $DEB_ARCH
Installed-Size: $SIZE_KB
Depends: libgtk-4-1 (>= 4.10), libpango-1.0-0, libcairo2, libfontconfig1
Recommends: fonts-jetbrains-mono, fonts-inter
Maintainer: lmux <noreply@users.noreply.github.com>
Homepage: https://github.com/nikcich/lmux
Description: Terminal multiplexer with workspaces, tabs and splits
 GTK4 terminal multiplexer built on libghostty-vt. Vertical workspaces,
 draggable tabs, split panes, search, links and mouse support.
CONTROL
dpkg-deb --build --root-owner-group "$DEB" "$OUT/lmux_${VERSION}_${DEB_ARCH}.deb" >/dev/null
rm -rf "$DEB"

(cd "$OUT" && sha256sum ./*.tar.gz ./*.deb > SHA256SUMS)
ls -la "$OUT"
