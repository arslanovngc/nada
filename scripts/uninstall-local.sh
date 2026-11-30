#!/usr/bin/env bash
# Remove what install-local.sh installed.
set -euo pipefail
APP_ID=io.github.arslanovngc.Nada
PREFIX="${PREFIX:-$HOME/.local}"
rm -fv "$PREFIX/bin/nada" "$PREFIX/bin/nada-gtk" \
  "$PREFIX/share/applications/$APP_ID.desktop" \
  "$PREFIX/share/icons/hicolor/scalable/apps/$APP_ID.svg"
gtk-update-icon-cache -q -t -f "$PREFIX/share/icons/hicolor" 2>/dev/null || true
update-desktop-database -q "$PREFIX/share/applications" 2>/dev/null || true
