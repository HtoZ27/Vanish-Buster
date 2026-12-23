#!/usr/bin/env bash
# Build the Arch package from the working tree.
#
#   packaging/build-arch.sh [version] [output-directory]
#
# Run it as a normal user on Arch (makepkg refuses to run as root). The
# dependencies of the PKGBUILD must be installed; `pacman -S --needed` the
# list in makedepends and depends first.

set -euo pipefail
umask 022

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
version=${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)}
out=${2:-$root/dist}

# makepkg writes the `packager` field of .PKGINFO from this variable, not from
# PKGBUILD. A build started by the release workflow has no value in its
# environment, and the field used to say `Unknown Packager`.
export PACKAGER="${PACKAGER:-HtoZ27 <HtoZ27@users.noreply.github.com>}"

if ! command -v makepkg >/dev/null 2>&1; then
    echo "makepkg is needed; this script runs on Arch Linux" >&2
    exit 1
fi
if [[ $(id -u) -eq 0 ]]; then
    echo "makepkg refuses to run as root; run this script as a normal user" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
name="vanish-buster-$version"

# The tree as it is, without the folders that are not part of the sources.
# A copy is made first: `--transform` is a GNU extension and Alpine's tar is
# BusyBox, where the source recipe also has to work.
mkdir -p "$work/$name"
find "$root" -mindepth 1 -maxdepth 1 \
    ! -name .git \
    ! -name target \
    ! -name dist \
    ! -name comparison \
    ! -name Raven-main \
    ! -name opencode.json \
    ! -name .opencode \
    ! -name review \
    ! -name 'Duck-ai-image-*.jpeg' \
    -exec cp -a {} "$work/$name/" \;
tar -C "$work" -czf "$work/$name.tar.gz" "$name"

cp "$root/packaging/PKGBUILD" "$work/PKGBUILD"
hash=$(sha256sum "$work/$name.tar.gz" | cut -d' ' -f1)
sed -i \
    -e "s|^pkgver=.*|pkgver=$version|" \
    -e "s|^source=.*|source=(\"$name.tar.gz\")|" \
    -e "s|^sha256sums=.*|sha256sums=('$hash')|" \
    "$work/PKGBUILD"

(
    cd "$work"
    makepkg --force --noconfirm
)

mkdir -p "$out"
find "$work" -maxdepth 1 -type f -name '*.pkg.tar.*' -exec cp {} "$out/" \;
find "$out" -maxdepth 1 -type f -name "vanish-buster-$version-*.pkg.tar.*" -print -quit
