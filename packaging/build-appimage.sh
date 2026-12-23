#!/usr/bin/env bash
# Build the AppImage from a staged tree.
#
#   packaging/build-appimage.sh <version> <stage-directory> [output-directory]
#
# appimagetool is used as it is; when FUSE is not available the caller can
# set APPIMAGE_EXTRACT_AND_RUN=1 (the script sets it already).

set -euo pipefail

umask 022

if [[ $# -lt 2 || $# -gt 3 ]]; then
    echo "usage: $0 <version> <stage-directory> [output-directory]" >&2
    exit 2
fi

version=$1
stage=$2
out=${3:-$(dirname "$stage")}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

tool=${APPIMAGETOOL:-}
if [[ -z $tool ]]; then
    tool=$(command -v appimagetool || true)
fi
if [[ -z $tool || ! -x $tool ]]; then
    echo "appimagetool is needed; set APPIMAGETOOL or put it in PATH" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
appdir="$work/VanishBuster.AppDir"
app_id="io.github.vanishbuster.VanishBuster"
mkdir -p "$appdir/usr"

cp -a "$stage/bin" "$appdir/usr/bin"
cp -a "$stage/share" "$appdir/usr/share"
install -m755 "$root/packaging/appimage/AppRun" "$appdir/AppRun"
install -m644 "$stage/share/applications/$app_id.desktop" \
    "$appdir/$app_id.desktop"
install -m644 "$root/assets/icons/vanishbuster-256.png" \
    "$appdir/$app_id.png"
install -m644 "$root/assets/icons/vanishbuster-256.png" "$appdir/.DirIcon"
# appimagetool of the continuous build still looks for the older name of the
# AppStream file; the contents are the same document.
mv "$appdir/usr/share/metainfo/$app_id.metainfo.xml" \
    "$appdir/usr/share/metainfo/$app_id.appdata.xml"

mkdir -p "$out"
target="$out/VanishBuster-${version}-x86_64.AppImage"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream "$appdir" "$target" >/dev/null
printf '%s\n' "$target"
