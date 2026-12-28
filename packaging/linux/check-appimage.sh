#!/bin/sh
# Checks the update metadata of a built Dalil AppImage: the X-AppImage-*
# desktop keys and that no update information is embedded.
#
# Usage:
#   packaging/linux/check-appimage.sh [path/to/Dalil.AppImage]
#
# Without a path it checks the AppImage of the current version in
# packaging/linux/out/. It runs the AppImage runtime, but not the app.

set -eu

LINUX_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
. "$LINUX_DIR/common.sh"

VERSION=$(app_version)
ARCH=$(appimage_arch)
APPIMAGE=${1:-$LINUX_DIR/out/Dalil-$VERSION-$ARCH.AppImage}
[ -f "$APPIMAGE" ] || die "AppImage not found: $APPIMAGE"
APPIMAGE=$(CDPATH= cd -- "$(dirname -- "$APPIMAGE")" && pwd)/$(basename -- "$APPIMAGE")

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
(cd "$WORK" && "$APPIMAGE" --appimage-extract >/dev/null)

# Both copies: the one at the root may be a link to the other.
for file in "$APP_DESKTOP" "usr/share/applications/$APP_DESKTOP"; do
    for entry in \
        "X-AppImage-Homepage=$(project_url)" \
        "X-AppImage-Name=Dalil" \
        "X-AppImage-Version=$VERSION" \
        "X-AppImage-Arch=$ARCH" \
        "X-AppImage-UpdateURL=$(project_url)"; do
        grep -Fqx -- "$entry" "$WORK/squashfs-root/$file" || die "$file lacks: $entry"
    done
done

# No update feed is embedded (local only, not published).
actual=$("$APPIMAGE" --appimage-updateinformation || true)
[ -z "$actual" ] || die "unexpected update information: $actual"

note "AppImage metadata OK (no update feed): $APPIMAGE"
