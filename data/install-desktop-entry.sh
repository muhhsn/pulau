#!/usr/bin/env bash
# Registers Pulau with the desktop so the xdg-desktop-portal can attach the global
# shortcut (Ctrl+Space) to it. Run from the project folder AFTER `cargo build --release`:
#   bash data/install-desktop-entry.sh
set -euo pipefail
BIN="$(realpath "$(dirname "$0")/../target/release/pulau")"
[ -x "$BIN" ] || { echo "Build dulu: cargo build --release"; exit 1; }
DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
mkdir -p "$DIR"
cat > "$DIR/io.github.muhhsn.Pulau.desktop" <<D
[Desktop Entry]
Type=Application
Name=Pulau
Comment=Dynamic island overlay with search
Exec=$BIN
Icon=system-search
Terminal=false
NoDisplay=true
Categories=Utility;
D
update-desktop-database "$DIR" 2>/dev/null || true
echo "Terpasang: $DIR/io.github.muhhsn.Pulau.desktop -> $BIN"
