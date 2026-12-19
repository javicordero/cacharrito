#!/bin/sh
# Builds the portable Cacharrito tarball (.tar.gz) on Linux.
#
# Layout of Cacharrito-<version>-<uname -m>.tar.gz:
#   cacharrito      release binary
#   install.sh      per-user install into ~/.local (no root)
#   README.txt
#   usr/share/...   desktop entry, hicolor icons, terminfo, shell snippets
#
# Usage:
#   packaging/linux/build-tarball.sh
#   packaging/linux/build-tarball.sh --skip-build
#   packaging/linux/build-tarball.sh --binary path/to/cacharrito
#   packaging/linux/build-tarball.sh --output dir
#
# Linux-only for the real binary; the archive layout can be staged anywhere.

set -eu

LINUX_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
. "$LINUX_DIR/common.sh"

usage() {
    awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"
}

OUTPUT_DIR=$LINUX_DIR/out
BINARY=
SKIP_BUILD=0

while [ $# -gt 0 ]; do
    case $1 in
        --binary)
            [ $# -ge 2 ] || die "--binary needs a path"
            BINARY=$2
            shift 2
            ;;
        --output)
            [ $# -ge 2 ] || die "--output needs a directory"
            OUTPUT_DIR=$2
            shift 2
            ;;
        --skip-build)
            SKIP_BUILD=1
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *) die "unknown option: $1 (see --help)" ;;
    esac
done

VERSION=$(app_version)
MACHINE=$(uname -m)
TARGET_DIR=${CARGO_TARGET_DIR:-$REPO_ROOT/target}
if [ -z "$BINARY" ]; then
    BINARY=$TARGET_DIR/release/$APP_NAME
    if [ "$SKIP_BUILD" -eq 0 ]; then
        note "Building $APP_NAME $VERSION: cargo build --release --locked -p cacharrito"
        (cd "$REPO_ROOT" && cargo build --release --locked -p cacharrito)
    elif [ ! -f "$BINARY" ]; then
        die "--skip-build: $BINARY does not exist"
    fi
fi
[ -f "$BINARY" ] || die "binary not found: $BINARY"
check_elf "$BINARY"

mkdir -p "$OUTPUT_DIR"
STAGE=$(mktemp -d "${TMPDIR:-/tmp}/cacharrito-tarball.XXXXXX")
trap 'rm -rf "$STAGE"' EXIT INT TERM HUP
NAME=Cacharrito-${VERSION}-${MACHINE}
ROOT=$STAGE/$NAME

install -Dm755 "$BINARY" "$ROOT/$APP_NAME"
install_metadata "$ROOT"
install_docs "$ROOT"

cat > "$ROOT/install.sh" <<'INSTALL'
#!/bin/sh
# Installs Cacharrito for the current user under ${PREFIX:-$HOME/.local}.
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
install -Dm755 "$here/cacharrito" "$prefix/bin/cacharrito"
cp -R "$here/usr/." "$prefix/"
# When the package was built without tic, compile the shipped terminfo
# source now if the tools are available on this machine.
terminfo_src="$here/usr/share/cacharrito/terminfo-source/cacharrito.terminfo"
if [ -f "$terminfo_src" ] && command -v tic >/dev/null 2>&1; then
    mkdir -p "$prefix/share/terminfo"
    tic -x -o "$prefix/share/terminfo" "$terminfo_src" || true
fi
# xdg-desktop-portal resolves the desktop entry while registering the app id;
# its service PATH may not include ~/.local/bin. Use the absolute installed
# path so GDesktopAppInfo always finds it.
exec_path="$prefix/bin/cacharrito"
case "$exec_path" in
    *[!A-Za-z0-9_./-]*)
        escaped=$(printf '%s' "$exec_path" | sed 's/[\\"`$]/\\&/g')
        exec_field="\"$escaped\""
        ;;
    *) exec_field=$exec_path ;;
esac
exec_field=$(printf '%s' "$exec_field" | sed 's/%/%%/g')
desktop="$prefix/share/applications/io.github.javicordero.Cacharrito.desktop"
if [ -f "$desktop" ]; then
    EXEC_LINE=$exec_field awk '
        BEGIN { done = 0 }
        /^Exec=/ { print "Exec=" ENVIRON["EXEC_LINE"]; done = 1; next }
        { print }
        END { if (!done) print "Exec=" ENVIRON["EXEC_LINE"] }
    ' "$desktop" > "$desktop.tmp"
    mv "$desktop.tmp" "$desktop"
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q "$prefix/share/applications" 2>/dev/null || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t "$prefix/share/icons/hicolor" 2>/dev/null || true
fi
printf 'Installed under %s\n' "$prefix"
case :$PATH: in
    *:$prefix/bin:*) ;;
    *) printf 'Add %s/bin to PATH to run cacharrito.\n' "$prefix" ;;
esac
INSTALL
chmod 755 "$ROOT/install.sh"

{
    printf 'Cacharrito %s (%s)\n' "$VERSION" "$MACHINE"
    printf '\n'
    printf 'Portable tarball for Linux.\n'
    printf '\n'
    printf 'Install for the current user (no root):\n'
    printf '  ./install.sh\n'
    printf '\n'
    printf 'Or manually:\n'
    printf '  install -Dm755 cacharrito ~/.local/bin/cacharrito\n'
    printf '  cp -R usr/. ~/.local/\n'
    printf '\n'
    printf 'Requires a Vulkan driver and libxkbcommon, libwayland-client,\n'
    printf 'libxcb and libfontconfig at run time. The product target is\n'
    printf 'Arch Linux + KDE Plasma 6 + Wayland.\n'
    printf '\n'
    printf 'Source: %s\n' "$(project_url)"
    printf 'License: yet to be decided upstream (no LICENSE file is shipped).\n'
} > "$ROOT/README.txt"

ARCHIVE=$OUTPUT_DIR/$NAME.tar.gz
rm -f "$ARCHIVE" "$ARCHIVE.sha256"
make_tar "$STAGE" "$ARCHIVE" "$NAME"
( cd "$OUTPUT_DIR" && sha256sum "$(basename "$ARCHIVE")" > "$(basename "$ARCHIVE").sha256" )

note ""
note "Tarball: $ARCHIVE"
note "  bytes:  $(wc -c < "$ARCHIVE" | tr -d ' ')"
note "  sha256: $(cut -d' ' -f1 "$ARCHIVE.sha256")"
exit 0
