#!/usr/bin/env bash
# Build every package this machine has the tools for.
#
#   packaging/build-all.sh [version] [output-directory]
#
# The tarball, the Debian package, the AppImage and the snap are built here.
# The RPM is only built when rpmbuild exists, and is valid only for the
# distribution that built it. The Arch and Alpine packages are built on their
# own systems, where makepkg and abuild exist:
#
#   packaging/build-arch.sh
#   packaging/build-alpine.sh

set -euo pipefail

version=${1:-0.1.0}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
out=${2:-$root/dist}
mkdir -p "$out"

cd "$root"
cargo build --workspace --release --locked
stage=$("$root/packaging/stage.sh" "$version" "$out")

# The builders may print progress; only their last line is the file they
# made. pipefail keeps a failure of the builder, not of tail, visible.
last_line() {
    "$@" | tail -n 1
}

built=("$stage")
built+=("$(last_line "$root/packaging/build-tarball.sh" "$version" "$stage" "$out")")

if command -v dpkg-deb >/dev/null 2>&1; then
    built+=("$(last_line "$root/packaging/build-deb.sh" "$version" "$stage" "$out")")
else
    echo "skipping the deb: dpkg-deb is missing" >&2
fi

if command -v rpmbuild >/dev/null 2>&1; then
    built+=("$(last_line "$root/packaging/build-rpm.sh" "$version" "$stage" "$out")")
else
    echo "skipping the rpm: rpmbuild is missing" >&2
fi

if [[ -n ${APPIMAGETOOL:-} || -n $(command -v appimagetool || true) ]]; then
    built+=("$(last_line "$root/packaging/build-appimage.sh" "$version" "$stage" "$out")")
else
    echo "skipping the AppImage: appimagetool is missing" >&2
fi

if command -v snapcraft >/dev/null 2>&1; then
    built+=("$(last_line "$root/packaging/build-snap.sh" "$version" "$stage" "$out")")
else
    echo "skipping the snap: snapcraft is missing" >&2
fi

# One file of sums for the artifacts of this run only. Globbing the output
# folder would also sign a file left there by an older version.
sums="$out/SHA256SUMS"
: > "$sums"
for path in "${built[@]}"; do
    [[ -f $path ]] || continue
    ( cd "$out" && sha256sum "$(basename "$path")" ) >> "$sums"
done
if [[ -s $sums ]]; then
    built+=("$sums")
fi

printf '\nBuilt:\n'
printf '  %s\n' "${built[@]}"
