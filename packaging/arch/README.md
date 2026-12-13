# Arch packaging

`PKGBUILD` is a template for an Arch package and a future AUR submission.
Nothing has been published.

## Build and inspect (on Arch / WSL Arch)

```sh
cd packaging/arch
makepkg --printsrcinfo > .SRCINFO   # regenerate after every PKGBUILD change
makepkg -si                        # build and install locally
namcap PKGBUILD cacharrito-*.pkg.tar.zst
pacman -U cacharrito-*.pkg.tar.zst      # install an already built package
```

A clean-chroot build (`devtools`, e.g. `extra-x86_64-build`) is required
before publishing because Rune is pinned to a git revision.

## Before publishing

1. Fill `depends` from `ldd target/release/cacharrito`; do not guess.
2. Replace `sha256sums=('SKIP')` with `updpkgsums` output.
3. Confirm the license (ARCHITECTURE D17) and ship a `LICENSE` file.
4. Run `namcap` on the PKGBUILD and the package; fix warnings.
5. Build in a clean chroot with the pinned Rune revision reachable.
6. `git clone ssh://aur@aur.archlinux.org/cacharrito.git`, copy
   `PKGBUILD` + `.SRCINFO`, commit and push. Optionally add a
   `cacharrito-bin` package later.

## Notes

- `prepare()` uses `cargo fetch --locked` and `build()` uses
  `cargo build --release --frozen` so the committed `Cargo.lock` is
  authoritative and the build never touches the network.
- Arch hooks from `desktop-file-utils` and `gtk-update-icon-cache`
  refresh the desktop and icon caches on install.
- Keep LF line endings: `makepkg` rejects CRLF.
