#!/bin/sh
# Build and install UR824 Mixer for the current user (~/.local).
set -eu
cd "$(dirname "$0")"
PREFIX="${PREFIX:-$HOME/.local}"
APP_ID=io.github.ur824_mixer.UR824Mixer

cargo build --release
install -Dm755 target/release/ur824-mixer "$PREFIX/bin/ur824-mixer"
install -Dm755 target/release/ur824ctl "$PREFIX/bin/ur824ctl"
install -Dm644 data/$APP_ID.desktop "$PREFIX/share/applications/$APP_ID.desktop"
install -Dm644 data/$APP_ID.metainfo.xml "$PREFIX/share/metainfo/$APP_ID.metainfo.xml"
install -Dm644 data/$APP_ID.svg "$PREFIX/share/icons/hicolor/scalable/apps/$APP_ID.svg"
install -Dm644 data/$APP_ID-symbolic.svg "$PREFIX/share/icons/hicolor/symbolic/apps/$APP_ID-symbolic.svg"
command -v update-desktop-database >/dev/null && update-desktop-database "$PREFIX/share/applications" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" || true
echo "Installed to $PREFIX. Start \"UR824 Mixer\" from the app grid or run: ur824-mixer"
