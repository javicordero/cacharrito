#!/usr/bin/env bash
# Cacharrito installer: binary, desktop entry, icons, terminfo and shell snippets.
# Idempotent: running it twice installs the same files and nothing else.
# It never touches the user's Cacharrito configuration.
set -euo pipefail

APP_ID=io.github.javicordero.Cacharrito
ICON_SIZES=(16 22 24 32 48 64 128 256 512)
repo_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)

prefix=${PREFIX:-$HOME/.local}
destdir=${DESTDIR:-}
binary=${BINARY:-$repo_dir/target/release/cacharrito}
quiet=0

usage() {
  cat <<EOF
Usage: scripts/install.sh [options]

Install Cacharrito for the current user.

Options:
  --prefix DIR   Install root (default: \$HOME/.local, or \$PREFIX)
  --binary PATH  Cacharrito executable (default: target/release/cacharrito)
  --quiet        Only print warnings and errors
  -h, --help     Show this help

Environment:
  PREFIX         Same as --prefix
  BINARY         Same as --binary
  DESTDIR        Staging directory prepended to every path (packaging)
  XDG_DATA_HOME  Data root (default: \$PREFIX/share)
  TERMINFO       Terminfo root (default: \$XDG_DATA_HOME/terminfo)
EOF
}

while (( $# )); do
  case $1 in
    --prefix)   prefix=${2:?--prefix needs a directory}; shift 2 ;;
    --prefix=*) prefix=${1#*=}; shift ;;
    --binary)   binary=${2:?--binary needs a path}; shift 2 ;;
    --binary=*) binary=${1#*=}; shift ;;
    --quiet)    quiet=1; shift ;;
    -h|--help)  usage; exit 0 ;;
    *) printf 'install.sh: unknown option: %s\n' "$1" >&2; exit 2 ;;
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

if [[ ! -x $binary ]]; then
  printf 'install.sh: no executable at %s\n  build it first (cargo build --release) or pass --binary PATH\n' "$binary" >&2
  exit 1
fi

say "Installing Cacharrito"
say "  binary:   $bindir/cacharrito"
say "  desktop:  $appdir/$APP_ID.desktop"
say "  icons:    $icondir"
say "  terminfo: $terminfo_dir"
say "  shell:    $shelldir"

install -Dm755 "$binary" "$bindir/cacharrito"
install -Dm644 "$repo_dir/assets/desktop/$APP_ID.desktop" "$appdir/$APP_ID.desktop"
install -Dm644 "$repo_dir/assets/icons/$APP_ID.svg" "$icondir/scalable/apps/$APP_ID.svg"
if [[ -f $repo_dir/assets/icons/$APP_ID-symbolic.svg ]]; then
  install -Dm644 "$repo_dir/assets/icons/$APP_ID-symbolic.svg" "$icondir/symbolic/apps/$APP_ID-symbolic.svg"
fi
for size in "${ICON_SIZES[@]}"; do
  png="$repo_dir/assets/icons/${size}x${size}/$APP_ID.png"
  if [[ -f $png ]]; then
    install -Dm644 "$png" "$icondir/${size}x${size}/apps/$APP_ID.png"
  fi
done

if [[ -f $repo_dir/assets/terminfo/cacharrito.terminfo ]]; then
  if command -v tic >/dev/null 2>&1; then
    mkdir -p "$terminfo_dir"
    tic -x -o "$terminfo_dir" "$repo_dir/assets/terminfo/cacharrito.terminfo"
  else
    printf 'install.sh: warning: tic not found, terminfo not installed\n' >&2
  fi
fi

for f in bash.sh zsh.sh fish.fish pwsh.ps1 README.md; do
  if [[ -f $repo_dir/assets/shell-integration/$f ]]; then
    install -Dm644 "$repo_dir/assets/shell-integration/$f" "$shelldir/$f"
  fi
done

# Refresh desktop/icon caches when the tools exist. Failure is never fatal.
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

say "Done. Make sure $bindir is in PATH."
say "Shell integration is optional; see $shelldir/README.md"
