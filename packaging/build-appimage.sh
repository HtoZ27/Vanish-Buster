#!/usr/bin/env bash
# Build the AppImage from a staged tree.
#
#   packaging/build-appimage.sh <version> <stage-directory> [output-directory]
#
# appimagetool is needed. When it is an AppImage itself and FUSE is not
# available, APPIMAGE_EXTRACT_AND_RUN=1 runs it from its own extraction.

set -euo pipefail

if [[ $# -lt 2 || $# -gt 3 ]]; then
    echo "usage: $0 <version> <stage-directory> [output-directory]" >&2
    exit 2
fi

version=$1
stage=$2
out=${3:-$(dirname "$stage")}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tool=${APPIMAGETOOL:-$(command -v appimagetool || true)}
if [[ -z $tool || ! -x $tool ]]; then
    echo "appimagetool was not found; set APPIMAGETOOL to its path" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
appdir="$work/VanishBuster.AppDir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share"

cp -a "$stage/bin/." "$appdir/usr/bin/"
cp -a "$stage/share/." "$appdir/usr/share/"
install -m755 "$root/packaging/appimage/AppRun" "$appdir/AppRun"
install -m644 "$stage/share/applications/vanishbuster.desktop" \
    "$appdir/vanishbuster.desktop"
install -m644 "$root/assets/icons/vanishbuster-256.png" \
    "$appdir/vanishbuster.png"
ln -s vanishbuster.png "$appdir/.DirIcon"

mkdir -p "$out"
target="$out/VanishBuster-${version}-x86_64.AppImage"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" "$appdir" "$target"
printf '%s\n' "$target"
