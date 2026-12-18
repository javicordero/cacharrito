#!/usr/bin/env bash
# Cacharrito uninstaller: removes exactly the files installed by install.sh.
# Idempotent. It never deletes the user's configuration or rc files.
set -euo pipefail

APP_ID=io.github.javicordero.Cacharrito
ICON_SIZES=(16 22 24 32 48 64 128 256 512)

prefix=${PREFIX:-$HOME/.local}
destdir=${DESTDIR:-}
quiet=0

usage() {
  cat <<EOF
Usage: scripts/uninstall.sh [options]

Remove the files installed by scripts/install.sh. Use the same --prefix you
used to install. User configuration (~/.config/cacharrito) is never removed.

Options:
  --prefix DIR   Install root (default: \$HOME/.local, or \$PREFIX)
  --quiet        Only print warnings and errors
  -h, --help     Show this help

Environment:
  PREFIX         Same as --prefix
  DESTDIR        Staging directory prepended to every path (packaging)
  XDG_DATA_HOME  Data root (default: \$PREFIX/share)
  TERMINFO       Terminfo root (default: \$XDG_DATA_HOME/terminfo)
EOF
}

while (( $# )); do
  case $1 in
    --prefix)   prefix=${2:?--prefix needs a directory}; shift 2 ;;
    --prefix=*) prefix=${1#*=}; shift ;;
    --quiet)    quiet=1; shift ;;
    -h|--help)  usage; exit 0 ;;
    *) printf 'uninstall.sh: unknown option: %s\n' "$1" >&2; exit 2 ;;
  esac
done

prefix=${prefix%/}
destdir=${destdir%/}
bindir="$destdir$prefix/bin"
datadir="$destdir${XDG_DATA_HOME:-$prefix/share}"
appdir="$datadir/applications"
icondir="$datadir/icons/hicolor"
terminfo_dir="$destdir${TERMINFO:-${XDG_DATA_HOME:-$prefix/share}/terminfo}"
shelldir="$datadir/cacharrito/shell-integration"

say() { (( quiet )) || printf '%s\n' "$*"; }

say "Removing Cacharrito files"
rm -f "$bindir/cacharrito"
updates="$bindir/.cacharrito-updates"
if [[ -d "$updates" && ! -L "$updates" ]]; then
    for item in apply booted download error host.tmp instances manifest manifest.tmp manual next on-quit payload previous worker; do
        rm -f -- "$updates/$item"
    done
    rmdir --ignore-fail-on-non-empty -- "$updates"
fi
rm -f "$appdir/$APP_ID.desktop"
rm -f "$icondir/scalable/apps/$APP_ID.svg"
rm -f "$icondir/symbolic/apps/$APP_ID-symbolic.svg"
for size in "${ICON_SIZES[@]}"; do
  rm -f "$icondir/${size}x${size}/apps/$APP_ID.png"
done
rm -f "$terminfo_dir/c/cacharrito"
rm -f "$shelldir/bash.sh" "$shelldir/zsh.sh" "$shelldir/fish.fish" "$shelldir/pwsh.ps1" "$shelldir/README.md"

# Remove only directories that this uninstall left empty.
rmdir "$shelldir" 2>/dev/null || true
rmdir "$datadir/cacharrito" 2>/dev/null || true
rmdir "$terminfo_dir/c" 2>/dev/null || true
for size in "${ICON_SIZES[@]}"; do
  rmdir "$icondir/${size}x${size}/apps" 2>/dev/null || true
  rmdir "$icondir/${size}x${size}" 2>/dev/null || true
done
rmdir "$icondir/symbolic/apps" 2>/dev/null || true
rmdir "$icondir/symbolic" 2>/dev/null || true
rmdir "$icondir/scalable/apps" 2>/dev/null || true
rmdir "$icondir/scalable" 2>/dev/null || true

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$appdir" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$icondir" >/dev/null 2>&1 || true
fi
for k in kbuildsycoca6 kbuildsycoca5; do
  if command -v "$k" >/dev/null 2>&1; then
    "$k" >/dev/null 2>&1 || true
    break
  fi
done

say "Done. Configuration in ${XDG_CONFIG_HOME:-$HOME/.config}/cacharrito was left untouched."
