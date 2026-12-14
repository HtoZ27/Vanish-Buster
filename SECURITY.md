# Security policy

VanishBuster removes packages with the privileges of the system. A bug that
crosses the boundary between "what the user selected" and "what the package
manager runs" is a security bug, not only a correctness bug.

## Supported versions

| Version | Supported |
|---|---|
| 1.0.x (latest release) | yes |
| older releases | no |

Only the latest release receives fixes. A report against an older
build is still useful; the fix will land on the current tree.

## Reporting a vulnerability

Do **not** open a public issue with a working exploit.

Use the repository's private vulnerability reporting:

<https://github.com/HtoZ27/Vanish-Buster/security/advisories/new>

If that page is unavailable, open a minimal public issue that asks for a
private channel and contains no exploit, no package name and no command.

Include:

- the version (`vanish-buster --version`) and the distribution;
- the backend involved (APT, DNF, Zypper, Pacman, APK, Flatpak, Snap,
  AppImage or manual);
- the exact command or the sequence of clicks, with secrets removed;
- what happened and what should have happened;
- whether root, `sudo` or polkit was involved;
- a proof of concept when you have one.

A proof of concept that removes a protected package, escapes the package-name
validation, or makes the orphan cleaner move a path outside the home directory
is the most valuable report.

## What the project promises

- The window never runs `sudo` itself: it asks `pkexec`, and the desktop
  authentication agent handles the request. The command line uses `sudo` in
  the user's terminal. Neither path bypasses polkit, and the program never
  asks for or stores a password.
- Package names and AppImage paths are validated; shell metacharacters are
  rejected, and each backend receives one argument vector, not a shell string.
- One transaction is built per backend. A failure in one backend does not
  cause a blind retry in another.
- User files, settings, Flatpak data and orphan leftovers are moved to the
  freedesktop Trash, never deleted with `rm -rf`.
- The orphan list is revalidated before it runs; a changed list is refused.
- The program makes no network request, sends no telemetry and has no
  auto-update channel.
- The release workflow publishes `SHA256SUMS` after every asset, so the
  checksum file covers the published bytes.

## In scope

- privilege escalation, `sudo`/polkit bypass, or running a command as root
  that the user did not confirm;
- command injection through a package name, an AppImage path, a desktop
  entry, a Flatpak ID, a Snap name or a locale string;
- path traversal or symlink attacks in the Trash helper, the orphan scanner
  or the history/settings files;
- a time-of-check/time-of-use gap between the confirmation card and the
  command that runs;
- removal of an essential package, the running kernel or the newest kernel;
- disclosure of local data through the JSON output, logs or the window;
- a package or release artifact that does not match its published checksum.

## Out of scope

- the package manager removing something the user confirmed, when the card
  named it and the command was correct;
- the behaviour of a third-party package manager, a distribution repository
  or a Snap/Flatpak remote;
- missing translations, theme colours or documentation typos;
- social engineering, physical access or an already-root shell;
- a build that was modified locally and not produced by the release workflow.

## Response

The maintainer aims to acknowledge a report within 7 days and to give an
assessment within 14 days. A fix and a coordinated disclosure date are agreed
with the reporter; 90 days is the default upper bound. There is no bug bounty.

## Building and verifying

The engine has no crates.io dependency. `Cargo.lock` lists the three workspace
packages, and the Raven source is vendored in `vendor/raven/`. To audit a
checkout:

```sh
cargo tree --workspace --all-targets
cargo metadata --locked --format-version 1 --no-deps
sha256sum -c SHA256SUMS
```

The third-party inventory and the license texts are in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) and [licenses/](licenses/).
