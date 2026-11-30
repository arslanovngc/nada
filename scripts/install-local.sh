#!/usr/bin/env bash
# Build Nada and install it for the current user (no sudo):
#   ~/.local/bin/nada, ~/.local/bin/nada-gtk
#   ~/.local/share/applications/io.github.arslanovngc.Nada.desktop
#   ~/.local/share/icons/hicolor/scalable/apps/io.github.arslanovngc.Nada.svg
# Override the location with PREFIX=/some/dir.
set -euo pipefail
cd "$(dirname "$0")/.."

APP_ID=io.github.arslanovngc.Nada
PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin"
APPS="$PREFIX/share/applications"
ICONS="$PREFIX/share/icons/hicolor"

echo ">> Building (release)"
cargo build --release -p nada-buds -p nada-gtk

echo ">> Installing to $PREFIX"
install -Dm755 target/release/nada "$BIN/nada"
install -Dm755 target/release/nada-gtk "$BIN/nada-gtk"
install -Dm644 "data/icons/$APP_ID.svg" "$ICONS/scalable/apps/$APP_ID.svg"
# Absolute Exec path, so it works even if $BIN isn't on the session PATH.
sed "s|^Exec=nada-gtk|Exec=$BIN/nada-gtk|" "data/$APP_ID.desktop" > "$APPS/$APP_ID.desktop.tmp"
install -Dm644 "$APPS/$APP_ID.desktop.tmp" "$APPS/$APP_ID.desktop"
rm -f "$APPS/$APP_ID.desktop.tmp"

gtk-update-icon-cache -q -t -f "$ICONS" 2>/dev/null || true
update-desktop-database -q "$APPS" 2>/dev/null || true

echo ">> Done. Find \"Nada\" in your app grid, or run: $BIN/nada-gtk"
