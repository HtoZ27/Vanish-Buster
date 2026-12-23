#!/usr/bin/env bash
# Build the Debian package from a staged tree.
#
#   packaging/build-deb.sh <version> <stage-directory> [output-directory]

set -euo pipefail

umask 022

if [[ $# -lt 2 || $# -gt 3 ]]; then
    echo "usage: $0 <version> <stage-directory> [output-directory]" >&2
    exit 2
fi
if ! command -v dpkg-deb >/dev/null 2>&1; then
    echo "dpkg-deb is needed; install dpkg-dev" >&2
    exit 1
fi
if ! command -v objdump >/dev/null 2>&1; then
    echo "objdump is needed; install binutils" >&2
    exit 1
fi

version=$1
stage=$2
out=${3:-$(dirname "$stage")}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
deb="$work/root"
mkdir -p "$deb/DEBIAN" "$deb/usr"

cp -a "$stage/bin" "$deb/usr/bin"
mkdir -p "$deb/usr/share"
cp -a "$stage/share/." "$deb/usr/share/"
# Debian looks for the copyright and the distribution license of the package
# under this name. The per-component texts stay in the licenses folder next
# to it, because a single file would make them impossible to find.
{
    printf '%s\n' \
        "VanishBuster" \
        "Copyright (C) 2026 HtoZ27 and the VanishBuster contributors" \
        "" \
        "The complete license of VanishBuster and its third-party notices are" \
        "in this directory; the license text of every bundled component is in" \
        "the licenses/ folder." \
        ""
    cat "$stage/share/doc/vanish-buster/LICENSE"
    printf '\n'
    cat "$stage/share/doc/vanish-buster/NOTICE.md"
    printf '\n'
    cat "$stage/share/doc/vanish-buster/THIRD-PARTY-NOTICES.md"
} > "$deb/usr/share/doc/vanish-buster/copyright"

installed_size=$(du -sk "$deb/usr" | cut -f1)
# Read the glibc floor from the dynamic version needs of both binaries instead
# of hardcoding it: a binary built on a newer glibc needs that newer symbol
# version, and the loader refuses to start it on an older system. Without the
# bound apt would install the package on an older glibc and both binaries
# would then fail to start instead of the install refusing. The release
# workflow builds on Ubuntu 24.04, so the published deb carries 2.39.
glibc_required=$(
    for binary in "$stage/bin/vanish-buster" "$stage/bin/vanish-buster-gui"; do
        objdump -T "$binary" |
            grep -oE 'GLIBC_[0-9]+\.[0-9]+(\.[0-9]+)?' |
            sed 's/^GLIBC_//'
    done | sort -Vu | tail -n 1
)
if [[ -z $glibc_required ]]; then
    echo "could not read the glibc version requirements of the binaries" >&2
    exit 1
fi
cat > "$deb/DEBIAN/control" <<EOF
Package: vanish-buster
Version: $version
Section: admin
Priority: optional
Architecture: amd64
Installed-Size: $installed_size
Depends: libc6 (>= $glibc_required), libgcc-s1, libx11-6
Recommends: libvulkan1, pkexec | policykit-1
Suggests: sudo
Maintainer: HtoZ27 <HtoZ27@users.noreply.github.com>
Homepage: https://github.com/HtoZ27/Vanish-Buster
Description: Uninstaller app for Linux
 VanishBuster lists the programs installed by the package managers of a
 Linux system and removes the ones you choose through the real package
 manager of the distribution. It does not delete files behind the back of
 the package manager and does not bypass polkit.
EOF

cat > "$deb/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF
cp "$deb/DEBIAN/postinst" "$deb/DEBIAN/postrm"
chmod 755 "$deb/DEBIAN/postinst" "$deb/DEBIAN/postrm"

mkdir -p "$out"
target="$out/vanish-buster_${version}_amd64.deb"
dpkg-deb --build --root-owner-group "$deb" "$target" >/dev/null
printf '%s\n' "$target"
