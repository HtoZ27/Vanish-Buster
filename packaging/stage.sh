#!/usr/bin/env bash
# Stage the binaries and the desktop files that every package installs.
#
#   packaging/stage.sh <version> [output-directory]
#
# Prints the folder of the staged tree on its last line. The release
# workflow, the tarball, the deb, the rpm, the snap and the AppImage all
# start from this one tree, so a file that is installed is installed by
# every format.

set -euo pipefail

umask 022

if [[ $# -lt 1 || $# -gt 2 ]]; then
    echo "usage: $0 <version> [output-directory]" >&2
    exit 2
fi

version=$1
if [[ ! $version =~ ^[0-9]+(\.[0-9]+){2}$ ]]; then
    echo "expected a version like 0.1.0, got: $version" >&2
    exit 2
fi

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
out=${2:-$root/dist}
stage="$out/vanish-buster-$version-x86_64-linux"
# The identifier of the application in the desktop and in AppStream: the
# reverse-DNS name is what the software centers expect, and it is also the
# name under which the icon is installed.
app_id="io.github.vanishbuster.VanishBuster"

for binary in vanish-buster vanish-buster-gui; do
    if [[ ! -x "$root/target/release/$binary" ]]; then
        echo "target/release/$binary is missing; run cargo build --release first" >&2
        exit 1
    fi
done

rm -rf "$stage"
mkdir -p \
    "$stage/bin" \
    "$stage/share/applications" \
    "$stage/share/metainfo" \
    "$stage/share/fonts/vanish-buster" \
    "$stage/share/doc/vanish-buster"

install -m755 "$root/target/release/vanish-buster" "$stage/bin/vanish-buster"
install -m755 "$root/target/release/vanish-buster-gui" "$stage/bin/vanish-buster-gui"
install -m644 "$root/assets/$app_id.desktop" \
    "$stage/share/applications/$app_id.desktop"
install -m644 "$root/assets/$app_id.metainfo.xml" \
    "$stage/share/metainfo/$app_id.metainfo.xml"
install -m644 "$root/README.md" "$stage/share/doc/vanish-buster/README.md"
install -m644 "$root/LICENSE" "$stage/share/doc/vanish-buster/LICENSE"
install -m644 "$root/NOTICE.md" "$stage/share/doc/vanish-buster/NOTICE.md"
install -m644 "$root/THIRD-PARTY-NOTICES.md" \
    "$stage/share/doc/vanish-buster/THIRD-PARTY-NOTICES.md"
# The licenses of Raven and of the components compiled into it must travel
# with the binaries. A release archive without this folder is not compliant.
mkdir -p "$stage/share/doc/vanish-buster/licenses"
for license in "$root/licenses/"*; do
    install -m644 "$license" \
        "$stage/share/doc/vanish-buster/licenses/${license##*/}"
done
install -m755 "$root/install.sh" "$stage/install.sh"
# The script fonts the window needs, in the exact file names the renderer
# searches for. A distribution may ship the same families only as variable
# fonts, whose names the search does not match, leaving whole languages
# unreadable: the program brings the faces it needs instead of trusting
# the packaging of every distribution. They are OFL fonts; the license
# text travels in the licenses folder above.
for font in "$root/assets/fonts/"*.ttf; do
    install -m644 "$font" "$stage/share/fonts/vanish-buster/${font##*/}"
done

for size in 32 48 64 128 256 512; do
    icon_dir="$stage/share/icons/hicolor/${size}x${size}/apps"
    mkdir -p "$icon_dir"
    install -m644 "$root/assets/icons/vanishbuster-${size}.png" \
        "$icon_dir/$app_id.png"
done

printf '%s\n' "$stage"
