#!/usr/bin/env bash
set -euo pipefail
# Build Ghostbook .deb (x86_64)
# Usage: ./packaging/build-deb.sh [debug|release]
MODE="${1:-release}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "==> Building ghostbook-app ($MODE)…"
if [ "$MODE" = "release" ]; then
  cargo build --release -p ghostbook-app
  BIN="target/release/ghostbook-app"
else
  cargo build -p ghostbook-app
  BIN="target/debug/ghostbook-app"
fi

echo "==> Staging .deb…"
STAGE="packaging/deb"
mkdir -p "$STAGE/usr/bin" "$STAGE/usr/share/applications" "$STAGE/usr/share/icons/hicolor/256x256/apps" "$STAGE/usr/share/doc/ghostbook"
install -m 755 "$BIN" "$STAGE/usr/bin/ghostbook-app"
install -m 644 packaging/deb/usr/share/applications/ghostbook.desktop "$STAGE/usr/share/applications/ghostbook.desktop"
# Icon: use SVG placeholder if PNG not present
if [ -f packaging/ghostbook.png ]; then
  install -m 644 packaging/ghostbook.png "$STAGE/usr/share/icons/hicolor/256x256/apps/ghostbook.png"
else
  # Minimal 1x1 PNG placeholder (replaced by real icon in repo)
  python3 -c "import base64;open('$STAGE/usr/share/icons/hicolor/256x256/apps/ghostbook.png','wb').write(base64.b64decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+ip1sAAAAASUVORK5CYII='))"
fi
install -m 644 README.md "$STAGE/usr/share/doc/ghostbook/README.md"
install -m 644 LICENSE "$STAGE/usr/share/doc/ghostbook/LICENSE"
install -m 644 packaging/deb/DEBIAN/control "$STAGE/DEBIAN/control"
chmod 755 "$STAGE/DEBIAN"

echo "==> Building .deb…"
dpkg-deb --build --root-owner-group "$STAGE" ghostbook_0.1.0_amd64.deb
echo "Done: ghostbook_0.1.0_amd64.deb"
ls -lh ghostbook_0.1.0_amd64.deb
