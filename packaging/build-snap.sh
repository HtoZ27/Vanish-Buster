#!/usr/bin/env bash
# Build the snap from a staged tree.
#
#   packaging/build-snap.sh <version> <stage-directory> [output-directory]
#
# snapcraft is needed. The snap is classic: it runs the package manager of
# the host and opens the polkit dialog, which a confined snap cannot do.

set -euo pipefail

if [[ $# -lt 2 || $# -gt 3 ]]; then
    echo "usage: $0 <version> <stage-directory> [output-directory]" >&2
    exit 2
fi
if ! command -v snapcraft >/dev/null 2>&1; then
    echo "snapcraft is needed; install it with 'snap install snapcraft --classic'" >&2
    exit 1
fi

version=$1
stage=$2
out=${3:-$(dirname "$stage")}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/snap" "$work/stage"
cp -a "$stage/." "$work/stage/"
# The snap installs the files itself; the tarball installer is not part of it.
rm -f "$work/stage/install.sh"
install -m644 "$root/assets/icons/vanishbuster-256.png" "$work/icon.png"
sed "s/@VERSION@/$version/" "$root/packaging/snap/snapcraft.yaml" \
    > "$work/snap/snapcraft.yaml"

# snapcraft refuses to build a core24 snap directly on anything but Ubuntu
# 24.04. Everywhere else it must use its LXD provider (a managed build), so
# try the direct build first and fall back only for that specific refusal.
pack_direct() {
    cd "$work"
    if snapcraft pack --help >/dev/null 2>&1; then
        snapcraft pack --destructive-mode
    else
        snapcraft --destructive-mode
    fi
}

pack_managed() {
    cd "$work"
    if snapcraft pack --help >/dev/null 2>&1; then
        snapcraft pack
    else
        snapcraft
    fi
}

set +e
direct_output=$(pack_direct 2>&1)
direct_status=$?
set -e
if [[ $direct_status -eq 0 ]]; then
    printf '%s\n' "$direct_output"
elif grep -q "cannot be performed on this" <<<"$direct_output"; then
    echo "snapcraft cannot build on this distribution; using its LXD provider" >&2
    pack_managed
else
    printf '%s\n' "$direct_output" >&2
    exit "$direct_status"
fi

built=$(find "$work" -maxdepth 1 -type f -name '*.snap' | head -n 1)
if [[ -z $built ]]; then
    echo "snapcraft finished but no .snap file was written" >&2
    exit 1
fi

mkdir -p "$out"
target="$out/vanish-buster_${version}_amd64.snap"
cp "$built" "$target"
printf '%s\n' "$target"
