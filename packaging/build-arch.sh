#!/usr/bin/env bash
# Build the Arch package from the current tree.
#
#   packaging/build-arch.sh [version] [output-directory]
#
# makepkg is needed and must not run as root. The checked-in PKGBUILD points
# at the GitHub tag; this script makes a source tarball from the tree in
# front of it, so a release can be tested before it is pushed.

set -euo pipefail

version=${1:-0.1.0}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
out=${2:-$root/dist}
if ! command -v makepkg >/dev/null 2>&1; then
    echo "makepkg is needed; this script runs on Arch Linux" >&2
    exit 1
fi
if [[ $(id -u) -eq 0 ]]; then
    echo "makepkg refuses to run as root; run this script as the package builder" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tarball="$work/vanish-buster-$version.tar.gz"
tar -C "$root" \
    --exclude='./target' \
    --exclude='./.git' \
    --exclude='./comparison' \
    --exclude='./dist' \
    --exclude='./.opencode' \
    --exclude='./opencode.json' \
    --transform "s,^\./,vanish-buster-$version/," \
    -czf "$tarball" .

sum=$(sha256sum "$tarball" | cut -d' ' -f1)
cp "$root/packaging/PKGBUILD" "$work/PKGBUILD"
sed -i \
    -e "s/^pkgver=.*/pkgver=$version/" \
    -e "s|^source=.*|source=(\"vanish-buster-$version.tar.gz\")|" \
    -e "s/^sha256sums=.*/sha256sums=('$sum')/" \
    "$work/PKGBUILD"

(
    cd "$work"
    SRCDEST="$work" makepkg -sf --noconfirm
)

mkdir -p "$out"
find "$work" -maxdepth 1 -type f -name '*.pkg.tar.*' -exec cp {} "$out/" \;
find "$out" -maxdepth 1 -type f -name "vanish-buster-$version-*.pkg.tar.*" | head -n 1
