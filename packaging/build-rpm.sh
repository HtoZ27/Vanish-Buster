#!/usr/bin/env bash
# Build the RPM from a staged tree. The same spec serves Fedora, RHEL and
# openSUSE: the runtime dependencies of the binaries are read from the ELF
# files by rpmbuild itself.
#
#   packaging/build-rpm.sh <version> <stage-directory> [output-directory]

set -euo pipefail

umask 022

if [[ $# -lt 2 || $# -gt 3 ]]; then
    echo "usage: $0 <version> <stage-directory> [output-directory]" >&2
    exit 2
fi
if ! command -v rpmbuild >/dev/null 2>&1; then
    echo "rpmbuild is needed; install rpm-build (Fedora/openSUSE) or rpm (Debian)" >&2
    exit 1
fi

version=$1
stage=$2
out=${3:-$(dirname "$stage")}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
top="$work/rpmbuild"
source_dir="$work/source/vanish-buster-$version"
mkdir -p "$top/BUILD" "$top/BUILDROOT" "$top/RPMS" "$top/SOURCES" \
    "$top/SPECS" "$top/SRPMS" "$source_dir"

cp -a "$stage/bin" "$stage/share" "$source_dir/"
tar -C "$work/source" -czf "$top/SOURCES/vanish-buster-$version.tar.gz" \
    "vanish-buster-$version"
sed "s/@VERSION@/$version/g" "$root/packaging/vanish-buster.spec" \
    > "$top/SPECS/vanish-buster.spec"

rpmbuild -bb --define "_topdir $top" "$top/SPECS/vanish-buster.spec"

mkdir -p "$out"
find "$top/RPMS" -type f -name '*.rpm' -exec cp {} "$out/" \;
find "$out" -maxdepth 1 -type f -name "vanish-buster-$version-*.rpm" -print -quit
