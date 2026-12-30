#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"
DEST="$ROOT/desktop/src-tauri/binaries"
mkdir -p "$DEST"
cargo build --release --features tinyasr -p naad-daemon
cp "$ROOT/target/release/naad-daemon" "$DEST/naad-daemon-$TRIPLE"
echo "Sidecar: $DEST/naad-daemon-$TRIPLE"