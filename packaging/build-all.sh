#!/usr/bin/env bash
# Build every package this machine can build.
#
#   packaging/build-all.sh [version]
#
# The binaries are built once and staged once. The tarball, deb, RPM, snap
# and AppImage take the staged tree; Arch and Alpine rebuild from the source
# tree and install the same files. A format whose tool is missing is reported
# and skipped; the same
# script runs on a workstation, in the release workflow and in the container
# jobs of the distributions.

set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
version=${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)}
out="$root/dist"

cd "$root"
cargo build --workspace --release --locked

stage=$("$root/packaging/stage.sh" "$version" "$out")
echo "staged: $stage"

"$root/packaging/build-tarball.sh" "$version" "$stage" "$out"

# A format whose tool exists must build. A workstation that lacks a tool
# skips it with a note; a release sets VANISH_STRICT=1, where a failure stops
# the run instead of publishing a release that misses an asset.
strict=${VANISH_STRICT:-0}
build() {
    local label=$1
    shift
    if "$@"; then
        return 0
    fi
    if [[ $strict == 1 ]]; then
        echo "error: $label failed" >&2
        exit 1
    fi
    echo "warning: $label failed" >&2
}

if command -v dpkg-deb >/dev/null 2>&1; then
    build "deb" "$root/packaging/build-deb.sh" "$version" "$stage" "$out"
else
    echo "skipped deb: dpkg-deb is not installed"
fi

if command -v rpmbuild >/dev/null 2>&1; then
    build "rpm" "$root/packaging/build-rpm.sh" "$version" "$stage" "$out"
else
    echo "skipped rpm: rpmbuild is not installed"
fi

if command -v appimagetool >/dev/null 2>&1 || [[ -n ${APPIMAGETOOL:-} ]]; then
    build "AppImage" "$root/packaging/build-appimage.sh" "$version" "$stage" "$out"
else
    echo "skipped AppImage: appimagetool is not installed"
fi

if command -v snapcraft >/dev/null 2>&1; then
    build "snap" "$root/packaging/build-snap.sh" "$version" "$stage" "$out"
else
    echo "skipped snap: snapcraft is not installed"
fi

if command -v makepkg >/dev/null 2>&1 && [[ $(id -u) -ne 0 ]]; then
    build "Arch package" "$root/packaging/build-arch.sh" "$version" "$out"
elif command -v makepkg >/dev/null 2>&1; then
    echo "skipped Arch package: makepkg refuses to run as root"
else
    echo "skipped Arch package: makepkg is not installed"
fi

if command -v abuild >/dev/null 2>&1 && [[ $(id -u) -ne 0 ]]; then
    build "Alpine package" "$root/packaging/build-alpine.sh" "$version" "$out"
elif command -v abuild >/dev/null 2>&1; then
    echo "skipped Alpine package: abuild expects a normal user"
else
    echo "skipped Alpine package: abuild is not installed"
fi

echo
echo "packages in $out:"
for pattern in '*.tar.gz' '*.deb' '*.rpm' '*.AppImage' '*.snap' '*.pkg.tar.*' '*.apk'; do
    for file in "$out"/$pattern; do
        # A pattern that matched nothing is a name, not a file: the summary
        # of a run that built some formats must still end well (the release
        # runs under `pipefail`).
        if [[ -f "$file" ]]; then
            printf '  %s\n' "${file##*/}"
        fi
    done
done | sort
