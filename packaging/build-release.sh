#!/usr/bin/env bash
# Build Naad release binaries + UI bundle layout for installers / GitHub Releases.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
VERSION="${NAAD_VERSION:-0.1.0}"
OUT="$ROOT/dist/naad-${VERSION}"

echo "Building release (tinyasr)…"
cargo build --release --features tinyasr -p naad-daemon -p naad-cli

rm -rf "$OUT"
mkdir -p "$OUT/bin" "$OUT/resources/ui" "$OUT/resources/models"

cp target/release/naad-daemon target/release/naad "$OUT/bin/"
cp -r ui/dist/* "$OUT/resources/ui/"
cp LICENSE README.md "$OUT/" 2>/dev/null || true

cat >"$OUT/install.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
PREFIX="${NAAD_PREFIX:-$HOME/.local/share/naad-app}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$PREFIX/bin" "$PREFIX/resources"
cp -a "$SCRIPT_DIR/bin/"* "$PREFIX/bin/"
cp -a "$SCRIPT_DIR/resources/." "$PREFIX/resources/"
DESKTOP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
mkdir -p "$DESKTOP_DIR"
cat >"$DESKTOP_DIR/naad.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=Naad
Comment=Local-first ambient assistant
Exec=env NAAD_RESOURCE_DIR=$PREFIX/resources $PREFIX/bin/naad ui
Icon=audio-input-microphone
Terminal=false
Categories=Utility;
DESK
echo "Installed to $PREFIX"
echo "Run: NAAD_RESOURCE_DIR=$PREFIX/resources $PREFIX/bin/naad-daemon &"
echo "Then: $PREFIX/bin/naad ui"
EOF
chmod +x "$OUT/install.sh"

ARCHIVE="dist/naad-${VERSION}-$(uname -s | tr '[:upper:]' '[:lower:]')-$(uname -m).tar.gz"
tar -C dist -czf "$ARCHIVE" "naad-${VERSION}"
echo "Created $ARCHIVE"