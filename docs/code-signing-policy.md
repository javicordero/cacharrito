# Code signing policy

**Status:** Windows releases are not signed yet. Cacharrito is applying to the
SignPath Foundation program for open source projects. This page describes how
signing works from the first signed release, and the release notes will say
which one that is.

Free code signing provided by [SignPath.io](https://signpath.io), certificate
by [SignPath Foundation](https://signpath.org).

## What is signed

- `cacharrito.exe`, in the installer, the Linux tarball channel and the update
  channel.
- The Windows installer, `Cacharrito-<version>-x64-setup.exe`.

Only files built from this repository by its
[release workflow](../.github/workflows/release.yml) on GitHub-hosted runners
are submitted for signing. Windows shows SignPath Foundation as the publisher
of signed files. Linux packages are outside this policy.

Every release also includes `SHA256SUMS`. The built-in updater separately
checks an Ed25519 signature before it installs a version.

## Team roles

- **Committers and reviewers:** [Javier Cordero](https://github.com/javicordero).
  Changes from other contributors arrive as pull requests and are reviewed
  before they are merged.
- **Approvers:** [Javier Cordero](https://github.com/javicordero). Each release
  is approved by hand before it is signed.

## Privacy policy

Cacharrito has no accounts, telemetry or crash reporting, and its author runs
no server that receives data from it. Configuration and the last working
directory stay on the computer. It connects to other systems only for this:

- **Updates.** Copies installed with the Windows installer, or per user from
  the Linux tarball, ask GitHub for a new version and download it when there
  is one. Other packages update by installing the new file. Source builds do
  not check for updates.
- **What you open.** Ctrl+click opens an `http://`, `https://` or `file://`
  link, or a local path, when you ask. The shell running inside the terminal
  can make its own network connections.

These requests carry no commands, folder names or identifiers created by
Cacharrito. As with any connection, the other side sees your IP address.
GitHub handles its part under the
[GitHub Privacy Statement](https://docs.github.com/site-policy/privacy-policies/github-privacy-statement).

## Changes to your system

The Windows installer works per user, without administrator rights. Uninstall
Cacharrito from **Settings → Apps → Installed apps**. On Linux, the per-user
tarball uninstall script removes the files it installed and leaves
configuration in place.

## Report a problem

If a signed file looks wrong or behaves unexpectedly, open an
[issue](https://github.com/javicordero/cacharrito/issues).
