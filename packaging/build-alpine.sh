#!/usr/bin/env bash
# Build the Alpine package from the working tree.
#
#   packaging/build-alpine.sh [version] [output-directory]
#
# Run it as a normal user on Alpine after `apk add alpine-sdk cargo cmake
# libx11-dev vulkan-headers`. The first build needs a signing key:
#
#   abuild-keygen -a -i -n

set -euo pipefail
umask 022

# abuild writes the `packager` field of .PKGINFO from this variable, not from
# APKBUILD. A build started by the release workflow has no value in its
# environment, and the field used to say `Unknown`.
export PACKAGER="${PACKAGER:-HtoZ27 <HtoZ27@users.noreply.github.com>}"

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
version=${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)}
out=${2:-$root/dist}

if ! command -v abuild >/dev/null 2>&1; then
    echo "abuild is needed; install alpine-sdk" >&2
    exit 1
fi
if [[ $(id -u) -eq 0 ]]; then
    echo "abuild expects a normal user; run this script as one" >&2
    exit 1
fi
if ! id -nG | tr ' ' '\n' | grep -qx abuild; then
    echo "the user must be in the abuild group: addgroup $(id -un) abuild, then start a new session" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
name="vanish-buster-$version"

# A copy is made first: `--transform` is a GNU extension and Alpine's tar is
# BusyBox, where this recipe is built.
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

cp "$root/packaging/APKBUILD" "$work/APKBUILD"
hash=$(sha512sum "$work/$name.tar.gz" | cut -d' ' -f1)
sed -i \
    -e "s|^pkgver=.*|pkgver=$version|" \
    -e "s|^source=.*|source=\"$name.tar.gz\"|" \
    -e "s|^sha512sums=.*|sha512sums=\"$hash  $name.tar.gz\"|" \
    "$work/APKBUILD"

if [[ ! -f "$HOME/.abuild/abuild.conf" ]]; then
    echo "no abuild key yet; run: abuild-keygen -a -i -n" >&2
    exit 1
fi

mkdir -p "$out"
out=$(cd "$out" && pwd)
(
    cd "$work"
    REPODEST="$work/repo" SRCDEST="$work" abuild -r
)

apk=$(find "$work/repo" -type f -name "vanish-buster-$version-r*.apk" -print -quit)
if [[ -z $apk ]]; then
    echo "abuild did not write vanish-buster-$version-r*.apk" >&2
    exit 1
fi
cp "$apk" "$out/"
printf '%s\n' "$out/$(basename "$apk")"
