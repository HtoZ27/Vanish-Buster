#!/bin/sh
# Build the Alpine package from the current tree.
#
#   packaging/build-alpine.sh [version] [output-directory]
#
# abuild and the Alpine SDK are needed; the script runs on Alpine and must
# not run as root. It makes a source tarball from the tree in front of it and
# fills the checksum of the checked-in APKBUILD.
#
# The script itself is plain sh, because a fresh Alpine has no bash.

set -eu

version=${1:-0.1.0}
root=$(cd "$(dirname "$0")/.." && pwd)
out=${2:-$root/dist}
if ! command -v abuild >/dev/null 2>&1; then
    echo "abuild is needed; install alpine-sdk" >&2
    exit 1
fi
if [ "$(id -u)" -eq 0 ]; then
    echo "abuild refuses to run as root; run this script as the package builder" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
srcdir="$work/vanish-buster-$version"
mkdir -p "$srcdir"
tar -C "$root" \
    --exclude='./target' \
    --exclude='./.git' \
    --exclude='./comparison' \
    --exclude='./dist' \
    --exclude='./.opencode' \
    --exclude='./opencode.json' \
    -cf - . | tar -C "$srcdir" -xf -
tarball="$work/vanish-buster-$version.tar.gz"
tar -C "$work" -czf "$tarball" "vanish-buster-$version"
rm -rf "$srcdir"

sum=$(sha512sum "$tarball" | cut -d' ' -f1)
sums="$sum  vanish-buster-$version.tar.gz"
cp "$root/packaging/APKBUILD" "$work/APKBUILD"
sed -i \
    -e "s/^pkgver=.*/pkgver=$version/" \
    -e "s|^source=.*|source=\"vanish-buster-$version.tar.gz\"|" \
    -e "s|^sha512sums=.*|sha512sums=\"$sums\"|" \
    "$work/APKBUILD"
if ! grep -q '^sha512sums=' "$work/APKBUILD"; then
    printf 'sha512sums="%s"\n' "$sums" >> "$work/APKBUILD"
fi
if [ ! -f "$HOME/.abuild/abuild.conf" ]; then
    abuild-keygen -a -n
fi

# The default command (`all`) ends with update_abuildrepo_index(), which
# rejects the freshly signed package as UNTRUSTED until the generated public
# key is installed in /etc/apk/keys. A build script that only wants the .apk
# runs the same parts up to rootpkg and stops before the index. The
# makedepends are installed by the caller (alpine-sdk plus the packages
# listed in APKBUILD); the release workflow does the same.
(
    cd "$work"
    # REPODEST keeps the package beside this work instead of ~/packages.
    SRCDEST="$work" REPODEST="$work/packages" abuild -F \
        validate builddeps clean fetch unpack prepare mkusers build check rootpkg
)

mkdir -p "$out"
find "$work/packages" -type f -name '*.apk' -exec cp {} "$out/" \; 2>/dev/null || true
find "$out" -maxdepth 1 -type f -name "vanish-buster-$version-*.apk" | head -n 1
