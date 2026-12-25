# Helpers shared by the Linux packaging scripts.
#
# Usage, from a script that lives in packaging/linux/:
#
#   LINUX_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
#   . "$LINUX_DIR/common.sh"
#
# The caller owns the shell options (set -eu) and the exit message.
# This file is POSIX sh and only runs on Linux/Unix-like hosts.

REPO_ROOT=$(CDPATH= cd -- "$LINUX_DIR/../.." && pwd)
PACKAGING_DIR=$LINUX_DIR
APP_ID=io.github.javicordero.Cacharrito
APP_NAME=cacharrito
CARGO_TOML=$REPO_ROOT/Cargo.toml
PROJECT_URL=https://github.com/javicordero/cacharrito

die() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

note() {
    printf '%s\n' "$*"
}

warn() {
    printf 'warning: %s\n' "$*" >&2
}

# The workspace package version, from the single source of truth:
# the [workspace.package] table of the root Cargo.toml.
app_version() {
    version=$(awk '
        /^\[workspace\.package\]/ { in_table = 1; next }
        /^\[/ { in_table = 0 }
        in_table && /^[[:space:]]*version[[:space:]]*=/ {
            sub(/[^"]*"/, ""); sub(/".*$/, ""); print; exit
        }' "$CARGO_TOML")
    [ -n "$version" ] || die "no [workspace.package] version in $CARGO_TOML"
    printf '%s\n' "$version"
}

# The project URL. The workspace manifest declares no repository field, so
# the canonical GitHub URL is kept here as the single source of truth.
project_url() {
    printf '%s\n' "$PROJECT_URL"
}

# Debian architecture for this machine (amd64 on x86_64, arm64 on aarch64...).
debian_arch() {
    if command -v dpkg >/dev/null 2>&1; then
        dpkg --print-architecture
        return
    fi
    case $(uname -m) in
        x86_64) echo amd64 ;;
        aarch64 | arm64) echo arm64 ;;
        armv7l | armv8l) echo armhf ;;
        i?86) echo i386 ;;
        riscv64) echo riscv64 ;;
        *) die "unknown machine $(uname -m); pass --arch" ;;
    esac
}

# AppImage architecture name.
appimage_arch() {
    case $(uname -m) in
        x86_64) echo x86_64 ;;
        aarch64 | arm64) echo aarch64 ;;
        armv7l | armv8l) echo armhf ;;
        i?86) echo i686 ;;
        *) die "unknown machine $(uname -m)" ;;
    esac
}

# Installs the desktop file, hicolor icons, compiled terminfo entry and the
# shell-integration snippets under ROOT/usr/share, mirroring scripts/install.sh.
# Args: staging root.
install_metadata() {
    root=$1
    install -Dm644 "$REPO_ROOT/assets/desktop/$APP_ID.desktop" \
        "$root/usr/share/applications/$APP_ID.desktop"
    install -Dm644 "$REPO_ROOT/assets/icons/$APP_ID.svg" \
        "$root/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg"
    if [ -f "$REPO_ROOT/assets/icons/$APP_ID-symbolic.svg" ]; then
        install -Dm644 "$REPO_ROOT/assets/icons/$APP_ID-symbolic.svg" \
            "$root/usr/share/icons/hicolor/symbolic/apps/$APP_ID-symbolic.svg"
    fi
    for size in 16 22 24 32 48 64 128 256 512; do
        png="$REPO_ROOT/assets/icons/${size}x${size}/$APP_ID.png"
        if [ -f "$png" ]; then
            install -Dm644 "$png" \
                "$root/usr/share/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
        fi
    done
    if command -v tic >/dev/null 2>&1; then
        mkdir -p "$root/usr/share/terminfo"
        tic -x -o "$root/usr/share/terminfo" \
            "$REPO_ROOT/assets/terminfo/cacharrito.terminfo"
    else
        warn "tic not found; shipping the terminfo source for install-time compilation"
        install -Dm644 "$REPO_ROOT/assets/terminfo/cacharrito.terminfo" \
            "$root/usr/share/cacharrito/terminfo-source/cacharrito.terminfo"
    fi
    for f in bash.sh zsh.sh fish.fish pwsh.ps1 README.md; do
        if [ -f "$REPO_ROOT/assets/shell-integration/$f" ]; then
            install -Dm644 "$REPO_ROOT/assets/shell-integration/$f" \
                "$root/usr/share/cacharrito/shell-integration/$f"
        fi
    done
}

# Installs the compiled binary as usr/bin/cacharrito.
# Args: staging root, binary path.
install_binary() {
    root=$1
    binary=$2
    [ -f "$binary" ] || die "binary not found: $binary"
    install -Dm755 "$binary" "$root/usr/bin/$APP_NAME"
}

# Rejects anything that is not an ELF executable: a Windows .exe must never be
# packaged as if it were the Linux binary.
check_elf() {
    binary=$1
    magic=$(od -An -tx1 -N4 "$binary" | tr -d ' \n')
    [ "$magic" = 7f454c46 ] ||
        die "$binary is not an ELF executable (magic: $magic); build it on Linux"
}

# Creates a tar.gz with stable metadata (GNU tar when available).
# Args: directory, output, paths...
make_tar() {
    dir=$1
    out=$2
    shift 2
    epoch=${SOURCE_DATE_EPOCH:-$(date +%s)}
    if tar --version 2>/dev/null | grep -q 'GNU tar'; then
        (cd "$dir" && GZIP=-n tar --sort=name --mtime="@$epoch" --owner=0 --group=0 \
            --numeric-owner -czf "$out" "$@")
    else
        (cd "$dir" && GZIP=-n tar -czf "$out" "$@")
    fi
}

# Installed size in KiB, as the Debian Installed-Size field expects.
installed_size_kib() {
    du -sk "$1" | cut -f1
}

# Runtime Depends: the highest GLIBC floor of the binary plus the shared
# libraries Rune needs, including the ones it loads with dlopen (keyboard,
# Wayland/X11 clients and Vulkan), which never appear in DT_NEEDED.
# Args: binary path.
runtime_depends() {
    binary=$1
    packages="libfontconfig1,libgcc-s1,libwayland-client0,libvulkan1,libx11-6,libx11-xcb1,libxcb1,libxcursor1,libxi6,libxkbcommon0,libxkbcommon-x11-0"
    libc=libc6
    if command -v readelf >/dev/null 2>&1; then
        minimum=$(LC_ALL=C readelf --version-info "$binary" 2>/dev/null |
            sed -n 's/.*Name: GLIBC_\([0-9][0-9.]*\) .*/\1/p' | sort -V | tail -1)
        if [ -n "$minimum" ]; then libc="libc6 (>= $minimum)"; fi
    fi
    packages="$packages,$libc"
    printf '%s\n' "$packages" |
        tr ',' '\n' |
        sed 's/^[[:space:]]*//;s/[[:space:]]*$//' |
        grep -v '^$' |
        sort -u |
        paste -sd, - |
        sed 's/,/, /g'
}

# Writes the Debian copyright file and copies the upstream README into the
# doc dir. The project license is still undecided (upstream Q2), so the file
# declares that instead of inventing a license.
# Args: staging root.
install_docs() {
    root=$1
    docdir="$root/usr/share/doc/$APP_NAME"
    install -d "$docdir"
    install -Dm644 "$REPO_ROOT/README.md" "$docdir/README.md"
    url=$(project_url)
    {
        printf 'Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/\n'
        printf 'Upstream-Name: Cacharrito\n'
        if [ -n "$url" ]; then printf 'Source: %s\n' "$url"; fi
        printf 'Files: *\n'
        printf 'Copyright: 2026 Javier Cordero\n'
        printf 'License: custom\n'
        printf ' The Cacharrito license has not been decided yet (upstream open\n'
        printf ' question Q2) and no LICENSE file is shipped with this package, so\n'
        printf ' this package grants no permission to copy, modify or redistribute.\n'
        printf ' See the upstream repository for the current licensing status.\n'
        printf ' .\n'
        printf ' Third-party components keep their own licenses; the upstream\n'
        printf ' documentation lists the Rust libraries and references used.\n'
    } > "$docdir/copyright"
}

# Runs the desktop validator when the host has it.
# Args: staging root.
validate_metadata() {
    root=$1
    if command -v desktop-file-validate >/dev/null 2>&1; then
        desktop-file-validate "$root/usr/share/applications/$APP_ID.desktop"
    else
        warn "desktop-file-validate not found; desktop entry not validated"
    fi
}
