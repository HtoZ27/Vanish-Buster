#!/usr/bin/env bash
# Pack a staged tree as the portable tarball.
#
#   packaging/build-tarball.sh <version> <stage-directory> [output-directory]

set -euo pipefail

umask 022

if [[ $# -lt 2 || $# -gt 3 ]]; then
    echo "usage: $0 <version> <stage-directory> [output-directory]" >&2
    exit 2
fi

version=$1
stage=$2
out=${3:-$(dirname "$stage")}
name=$(basename "$stage")
mkdir -p "$out"
tar -C "$(dirname "$stage")" --owner=0 --group=0 --numeric-owner \
    -czf "$out/${name}.tar.gz" "$name"
printf '%s\n' "$out/${name}.tar.gz"
