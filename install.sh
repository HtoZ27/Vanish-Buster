#!/bin/sh
# Install or remove VanishBuster from the folder this script is in.
#
# The script never calls sudo: a system install is done by running it with
# the rights of the administrator, and the message says so when a folder
# cannot be written.
#
#   sudo ./install.sh                 install under /usr/local
#   PREFIX="$HOME/.local" ./install.sh install for this user only
#   sudo ./install.sh --uninstall     remove the installed files
#
# DESTDIR is honoured for packaging.

set -eu

PREFIX="${PREFIX:-/usr/local}"
DESTDIR="${DESTDIR:-}"
SELF_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

BINARIES="vanish-buster vanish-buster-gui"
SIZES="32 48 64 128 256 512"
APP_ID="io.github.vanishbuster.VanishBuster"
DESKTOP="$APP_ID.desktop"
METAINFO="$APP_ID.metainfo.xml"

say() {
    printf '%s\n' "$*"
}

fail() {
    printf 'install.sh: %s\n' "$*" >&2
    exit 1
}

uninstall() {
    root="$DESTDIR$PREFIX"
    for binary in $BINARIES; do
        rm -f "$root/bin/$binary"
    done
    rm -f "$root/share/applications/$DESKTOP"
    rm -f "$root/share/metainfo/$METAINFO"
    rm -f "$root/share/doc/vanish-buster/README.md"
    rm -f "$root/share/doc/vanish-buster/LICENSE"
    rm -f "$root/share/doc/vanish-buster/NOTICE.md"
    rm -f "$root/share/doc/vanish-buster/THIRD-PARTY-NOTICES.md"
    for license in "$root/share/doc/vanish-buster/licenses/"*; do
        if [ -e "$license" ]; then
            rm -f "$license"
        fi
    done
    rmdir "$root/share/doc/vanish-buster/licenses" 2>/dev/null || true
    for size in $SIZES; do
        rm -f "$root/share/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
    done
    for font in "$root"/share/fonts/vanish-buster/*.ttf; do
        if [ -e "$font" ]; then
            rm -f "$font"
        fi
    done
    rmdir "$root/share/fonts/vanish-buster" 2>/dev/null || true
    rmdir "$root/share/fonts" 2>/dev/null || true
    refresh "$root"
    # Leave no empty theme behind. rmdir refuses a folder that still holds
    # the icons of another program, so this only removes what became empty.
    for size in $SIZES; do
        rmdir "$root/share/icons/hicolor/${size}x${size}/apps" 2>/dev/null || true
        rmdir "$root/share/icons/hicolor/${size}x${size}" 2>/dev/null || true
    done
    rmdir "$root/share/icons/hicolor" 2>/dev/null || true
    rmdir "$root/share/icons" 2>/dev/null || true
    rmdir "$root/share/applications" 2>/dev/null || true
    rmdir "$root/share/metainfo" 2>/dev/null || true
    rmdir "$root/share/doc/vanish-buster" 2>/dev/null || true
    rmdir "$root/share/doc" 2>/dev/null || true
    rmdir "$root/share" 2>/dev/null || true
    rmdir "$root/bin" 2>/dev/null || true
    say "VanishBuster was removed from $root"
}

refresh() {
    root=$1
    applications="$root/share/applications"
    # Like the cache of the icons: update the database only while another
    # desktop entry is left, and do not leave an empty mimeinfo.cache.
    entries=$(find "$applications" -type f -name '*.desktop' \
        2>/dev/null | head -n 1)
    if [ -n "$entries" ]; then
        if command -v update-desktop-database >/dev/null 2>&1; then
            update-desktop-database "$applications" >/dev/null 2>&1 || true
        fi
    else
        rm -f "$applications/mimeinfo.cache"
    fi
    icon_root="$root/share/icons/hicolor"
    # The cache is rebuilt only while some picture is left in the theme.
    # Rebuilding it after the last icon was removed would leave an empty
    # cache file behind and the uninstall would not be complete.
    pictures=$(find "$icon_root" -type f \
        \( -name '*.png' -o -name '*.svg' -o -name '*.xpm' \) 2>/dev/null |
        head -n 1)
    if [ -n "$pictures" ]; then
        if command -v gtk-update-icon-cache >/dev/null 2>&1; then
            gtk-update-icon-cache -q -t -f "$icon_root" >/dev/null 2>&1 || true
        fi
    else
        rm -f "$icon_root/icon-theme.cache"
    fi
}

# Copy one file, making the folders it needs. This is the portable form of
# `install -D`, which BusyBox and some BSD systems do not have.
put() {
    source=$1
    target=$2
    mode=$3
    mkdir -p "$(dirname -- "$target")"
    install -m "$mode" "$source" "$target"
}

install_files() {
    root="$DESTDIR$PREFIX"

    [ -f "$SELF_DIR/bin/vanish-buster" ] ||
        fail "bin/vanish-buster is missing; run this script from the unpacked release folder"
    [ -f "$SELF_DIR/bin/vanish-buster-gui" ] ||
        fail "bin/vanish-buster-gui is missing; run this script from the unpacked release folder"

    for binary in $BINARIES; do
        put "$SELF_DIR/bin/$binary" "$root/bin/$binary" 755 ||
            fail "cannot write to $root/bin; run with sudo, or set PREFIX=\$HOME/.local"
    done

    put "$SELF_DIR/share/applications/$DESKTOP" \
        "$root/share/applications/$DESKTOP" 644
    put "$SELF_DIR/share/metainfo/$METAINFO" \
        "$root/share/metainfo/$METAINFO" 644
    put "$SELF_DIR/share/doc/vanish-buster/README.md" \
        "$root/share/doc/vanish-buster/README.md" 644
    put "$SELF_DIR/share/doc/vanish-buster/LICENSE" \
        "$root/share/doc/vanish-buster/LICENSE" 644
    put "$SELF_DIR/share/doc/vanish-buster/NOTICE.md" \
        "$root/share/doc/vanish-buster/NOTICE.md" 644
    put "$SELF_DIR/share/doc/vanish-buster/THIRD-PARTY-NOTICES.md" \
        "$root/share/doc/vanish-buster/THIRD-PARTY-NOTICES.md" 644
    for license in "$SELF_DIR"/share/doc/vanish-buster/licenses/*; do
        [ -f "$license" ] || continue
        put "$license" \
            "$root/share/doc/vanish-buster/licenses/${license##*/}" 644
    done

    for size in $SIZES; do
        put "$SELF_DIR/share/icons/hicolor/${size}x${size}/apps/$APP_ID.png" \
            "$root/share/icons/hicolor/${size}x${size}/apps/$APP_ID.png" 644
    done
    # The script fonts of the window (see stage.sh): without them a whole
    # language of the interface is unreadable on a distribution that ships
    # only variable fonts.
    for font in "$SELF_DIR"/share/fonts/vanish-buster/*.ttf; do
        [ -f "$font" ] || continue
        put "$font" "$root/share/fonts/vanish-buster/${font##*/}" 644
    done

    refresh "$root"
    say "VanishBuster was installed in $root"
    say "Run 'vanish-buster-gui' for the window, or 'vanish-buster --help' for the command line."
    case ":$PATH:" in
        *":$PREFIX/bin:"*) ;;
        *) say "Add $PREFIX/bin to PATH if it is not there already." ;;
    esac
}

case "${1:-}" in
    "")
        install_files
        ;;
    --uninstall|uninstall)
        uninstall
        ;;
    -h|--help|help)
        say "Usage: ./install.sh [--uninstall]"
        say ""
        say "  PREFIX=/usr/local   where the files go (default)"
        say "  DESTDIR=...         staging root for packaging"
        ;;
    *)
        fail "unknown argument '$1'; try --help"
        ;;
esac
