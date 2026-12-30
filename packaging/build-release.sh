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

cat >"$OUT/bin/naad-launch" <<'LAUNCH'
#!/usr/bin/env bash
set -euo pipefail
DIR="$(cd "$(dirname "$0")" && pwd)"
export NAAD_RESOURCE_DIR="$(cd "$DIR/../resources" && pwd)"
PID_FILE="${NAAD_DATA_DIR:-$HOME/.local/share/naad}/daemon.pid"
mkdir -p "$(dirname "$PID_FILE")"
if [[ -f "$PID_FILE" ]] && kill -0 "$(cat "$PID_FILE")" 2>/dev/null; then
  :
else
  "$DIR/naad-daemon" >>"${NAAD_DATA_DIR:-$HOME/.local/share/naad}/daemon.log" 2>&1 &
  echo $! >"$PID_FILE"
fi
for _ in $(seq 1 40); do
  if curl -sf http://127.0.0.1:9473/api/health >/dev/null; then
    exec "$DIR/naad" ui
  fi
  sleep 0.25
done
echo "naad-daemon did not become healthy on http://127.0.0.1:9473" >&2
exit 1
LAUNCH
chmod +x "$OUT/bin/naad-launch"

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
Exec="$PREFIX/bin/naad-launch"
Icon=audio-input-microphone
Terminal=false
Categories=Utility;
DESK
echo "Installed to $PREFIX"
echo "Launch: $PREFIX/bin/naad-launch"
EOF
chmod +x "$OUT/install.sh"

ARCHIVE="dist/naad-${VERSION}-$(uname -s | tr '[:upper:]' '[:lower:]')-$(uname -m).tar.gz"
tar -C dist -czf "$ARCHIVE" "naad-${VERSION}"
echo "Created $ARCHIVE"