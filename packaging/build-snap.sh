#!/usr/bin/env bash
# Build the classic snap from a staged tree.
#
#   packaging/build-snap.sh <version> <stage-directory> [output-directory]
#
# snapcraft must be installed and the machine must allow its destructive
# mode (a container or a disposable build host). The staged tree is copied
# into a temporary project so that the snap never packs the build output of
# the repository.

set -euo pipefail

umask 022

if [[ $# -lt 2 || $# -gt 3 ]]; then
    echo "usage: $0 <version> <stage-directory> [output-directory]" >&2
    exit 2
fi
if ! command -v snapcraft >/dev/null 2>&1; then
    echo "snapcraft is needed: https://snapcraft.io/snapcraft" >&2
    exit 1
fi

version=$1
stage=$2
out=${3:-$(dirname "$stage")}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# snapcraft resolves every path of the project (`source`, `icon`) relative to
# the folder of snapcraft.yaml, so the file sits beside the tree and the icon
# it names.
sed "s/@VERSION@/$version/g" "$root/packaging/snap/snapcraft.yaml" \
    > "$work/snapcraft.yaml"
install -m644 "$root/assets/icons/vanishbuster-256.png" \
    "$work/io.github.vanishbuster.VanishBuster.png"
cp -a "$stage" "$work/stage"
# The desktop file of a snap cannot point at the theme of the host: the
# picture travels inside the snap, and snapcraft copies the top-level icon to
# meta/gui/icon.png. Only this copy of the file is changed; the package keeps
# the name of the icon of the system theme.
sed -i 's|^Icon=.*|Icon=${SNAP}/meta/gui/icon.png|' \
    "$work/stage/share/applications/io.github.vanishbuster.VanishBuster.desktop"

mkdir -p "$out"
out=$(cd "$out" && pwd)
target="$out/vanish-buster_${version}_amd64.snap"
# snapcraft refuses an output path outside the project tree, so it packs in
# the project and the file is moved afterwards.
(
    cd "$work"
    snapcraft pack --destructive-mode >/dev/null
)
built=$(find "$work" -maxdepth 1 -type f -name '*.snap' -print -quit)
if [[ -z $built ]]; then
    echo "snapcraft did not write a snap" >&2
    exit 1
fi
mv "$built" "$target"
printf '%s\n' "$target"
