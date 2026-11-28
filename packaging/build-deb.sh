#!/bin/sh
# Build a Debian/Ubuntu package of UR824 Mixer into target/debian/.
set -eu
umask 022
cd "$(dirname "$0")/.."

NAME=ur824-mixer
APP_ID=io.github.ur824_mixer.UR824Mixer
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
ARCH=$(dpkg --print-architecture)
MAINTAINER="andeedotnet <andee@andee.net>"

# Build in a separate target directory (so that normal builds are not
# invalidated) with the build machine's paths removed from the binaries: the
# panic messages of dependencies contain their source paths under ~/.cargo.
TOP=$(pwd)
BUILD=target/deb-build
CARGO_ENCODED_RUSTFLAGS=$(printf '%s\037%s' \
    "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo" "--remap-path-prefix=$TOP=/build")
export CARGO_ENCODED_RUSTFLAGS
CARGO_TARGET_DIR=$BUILD cargo build --release --locked

ROOT=target/debian/${NAME}_${VERSION}_${ARCH}
rm -rf "$ROOT"
install -Dm755 $BUILD/release/ur824-mixer "$ROOT/usr/bin/ur824-mixer"
install -Dm755 $BUILD/release/ur824ctl "$ROOT/usr/bin/ur824ctl"
strip --strip-unneeded "$ROOT/usr/bin/ur824-mixer" "$ROOT/usr/bin/ur824ctl"
install -Dm644 data/$APP_ID.desktop "$ROOT/usr/share/applications/$APP_ID.desktop"
install -Dm644 data/$APP_ID.metainfo.xml "$ROOT/usr/share/metainfo/$APP_ID.metainfo.xml"
install -Dm644 data/$APP_ID.svg "$ROOT/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg"
install -Dm644 data/$APP_ID-symbolic.svg "$ROOT/usr/share/icons/hicolor/symbolic/apps/$APP_ID-symbolic.svg"
DOC="$ROOT/usr/share/doc/$NAME"
install -Dm644 README.md "$DOC/README.md"
install -Dm644 docs/PROTOCOL.md "$DOC/PROTOCOL.md"
install -Dm644 docs/PARAMETERS.md "$DOC/PARAMETERS.md"
install -Dm644 docs/REVERSE_ENGINEERING.md "$DOC/REVERSE_ENGINEERING.md"
{
    echo "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/"
    echo "Upstream-Name: UR824 Mixer"
    echo
    echo "Files: *"
    echo "Copyright: 2026 UR824 Mixer contributors"
    echo "License: MIT"
    sed 's/^/ /; s/^ $/ ./' LICENSE
} > "$DOC/copyright"

# Shared library dependencies, computed by dpkg-shlibdeps.
TMP=$(mktemp -d)
mkdir -p "$TMP/debian"
printf 'Source: %s\n\nPackage: %s\nArchitecture: any\n' "$NAME" "$NAME" > "$TMP/debian/control"
if ! SHLIBS=$(cd "$TMP" && dpkg-shlibdeps -O "$TOP/$ROOT/usr/bin/ur824-mixer" "$TOP/$ROOT/usr/bin/ur824ctl"); then
    rm -rf "$TMP"
    echo "dpkg-shlibdeps failed (install dpkg-dev)" >&2
    exit 1
fi
rm -rf "$TMP"
DEPENDS=$(printf '%s\n' "$SHLIBS" | sed -n 's/^shlibs:Depends=//p')
if [ -z "$DEPENDS" ]; then
    echo "Could not determine the package dependencies" >&2
    exit 1
fi
SIZE=$(du -sk --exclude=DEBIAN "$ROOT" | cut -f1)

mkdir -p "$ROOT/DEBIAN"
cat > "$ROOT/DEBIAN/control" <<CONTROL
Package: $NAME
Version: $VERSION
Architecture: $ARCH
Maintainer: $MAINTAINER
Installed-Size: $SIZE
Depends: $DEPENDS
Recommends: gnome-shell-extension-appindicator, pipewire-bin
Homepage: https://github.com/andeedotnet/UR824-Mixer
Section: sound
Priority: optional
Description: Control panel for the Steinberg UR824 DSP mixer
 A native GNOME replacement for Steinberg's dspMixFx on Linux. It controls the
 UR824's built-in DSP mixer over the device's USB MIDI port: four monitor
 mixes with faders, pan, mute and solo, live level meters, headphone and
 output routing, the Sweet Spot Morphing Channel Strips, Guitar Amp Classics
 and the REV-X reverb. Settings are saved and restored after the device is
 switched off; the app can keep running in the background with an icon in
 the top bar.
 .
 Also contains ur824ctl, a command line tool for scripting the mixer.
CONTROL

dpkg-deb --build --root-owner-group "$ROOT" "target/debian/${NAME}_${VERSION}_${ARCH}.deb"
echo "Built target/debian/${NAME}_${VERSION}_${ARCH}.deb"
