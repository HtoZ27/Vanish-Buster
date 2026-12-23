# Testing

VanishBuster removes packages, so a test that only checks a parser is not
enough. The test strategy has four layers: the Rust tests, the headless GUI
self-test, the distribution containers, and a real desktop with a real
authentication agent.

## 1. Rust tests

From the root of the workspace:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked
cargo test --workspace --all-targets --locked
```

At the time of writing the suite defines 287 tests: 216 in the engine, 1 in
`tests/orphans_portable.rs`, 6 cross-module rules in `tests/rules.rs`, and 64
in the graphical interface. Three of the engine tests are host-integration
tests marked `#[ignore]` (they ask the real package managers of the machine),
so 284 run by default; the ignored three run with
`cargo test --workspace --all-targets --locked -- --ignored`.

`--all-targets` is deliberate. The vendored Raven binding has a doc comment
that is not a compilable example, so `cargo test --workspace` alone tries to
run it as a doctest and fails. `--all-targets` leaves doctests out.

What the tests cover:

- package-name validation, protection lists, library and driver rules;
- command shape of every backend (the argument vector, the `--` separator,
  one transaction for several names);
- preview data: affected packages, cleanup, home folders, incompleteness;
- the APT dependency-set proof and the cleanup re-validation;
- kernel grouping, running/newest protection and old-kernel selection;
- orphan ownership, boundary matching, guarded roots and `still_leftover`;
- the Trash writer and the mount-point check;
- settings parsing, language table shape, theme keys and the RAM-only state
  of the interface;
- JSON escaping and the shape of the CLI documents;
- renderer selection and fallback rules (`gui/src/backend.rs`), and the time
  limit and process-group cleanup of package-manager queries
  (`src/proc_capture.rs`).

The tests do not start a package manager and do not need root. A test that
would remove a real package belongs in a container or a VM, not in
`cargo test`.

### Building the GUI for the tests

The GUI needs the vendored Raven library and Vulkan headers:

```sh
# Debian / Ubuntu
sudo apt install build-essential cmake libx11-dev libvulkan-dev

# Fedora
sudo dnf install gcc make cmake libX11-devel vulkan-headers

# Arch
sudo pacman -S --needed base-devel cmake libx11 vulkan-headers
```

Without a GPU driver, Mesa's `lavapipe` / `vulkan-swrast` is enough. The
checks of the interface run in a child process of the test binary with a
scratch `HOME` and `XDG_*` folders, which are removed when they finish; they
never touch the history, settings, trash or lock files of the user.

## 2. Headless GUI self-test

The interface has a mode for CI and for a machine without a display:

```sh
XDG_RUNTIME_DIR=/tmp/vanish-runtime \
XDG_STATE_HOME=/tmp/vanish-state \
./target/release/vanish-buster-gui --headless --selftest
```

It loads the inventory, prints the package count, the row count, the active
filters, the direction, and the number of packages of every kind. It exits 0
when the window model is consistent and non-zero when it is not. It does not
open a window, take the single-instance socket, or write the settings.

`--headless` and `--selftest` are the only modes that skip the single-instance
guard. A normal launch takes
`$XDG_RUNTIME_DIR/vanish-buster/window.sock`; a second launch prints a message
and exits instead of allowing two windows to remove at the same time.

### Live ISO and rootfs smoke tests

On 2026-12-23 the final 1.0.0 packages were installed and removed in live
environments; every environment verified `SHA256SUMS` first and ended with no
leftover files. The desktop checks use a 6-second `timeout` around the
window, so exit code 124 means the window stayed open until the timeout:

| Environment | Package tested | Result |
|---|---|---|
| Ubuntu 26.04.1 | deb, snap, tarball, AppImage | All four installed and passed CLI and `--headless --selftest`; the deb window opened through Vulkan (`124`). |
| Fedora 45 KDE | RPM | Installed via dnf; the default, `--gl`, `--vulkan` and OpenGL fallback windows all opened (`124`). |
| Fedora 45 Sway | RPM | Installed via dnf; default and Vulkan opened (`124`); OpenGL/EGL was unavailable in the VM. |
| Arch 2026.12.01 | `pkg.tar.zst` | Installed via `pacman -U`, CLI and self-test passed; no desktop session. |
| Alpine 3.25 | APK | Installed after configuring live network/repositories, CLI and self-test passed; no desktop session. |
| openSUSE Leap Micro 6.2 | openSUSE RPM | Rootfs extracted and run under `bwrap`; zypper installed the binaries, `rpm -ivh` installed the full payload including documentation; CLI and self-test passed; no desktop session. |

The Ubuntu GNOME VM has no working EGL/Zink device, so `--gl` and the
OpenGL fallback exit 1 there, while the default Vulkan window opens; the
`--vulkan` flag with Vulkan disabled exits 1 with the Vulkan-only message
instead of falling back. Fedora KDE's virtual GPU supports both renderers.

## 3. Compatibility containers

`.github/workflows/compatibility.yml` runs on every push to `main`, on pull
requests, on demand, and every Monday at 03:17 UTC. The rolling distributions
change with no commit of this repository, so the scheduled run matters.

### Jobs

| Job | Environment | What it proves |
|---|---|---|
| `unit` | Ubuntu runner | The whole workspace builds with Raven; all Rust tests, including the three ignored host-integration tests, pass; the CLI answers; the GUI self-test runs without a desktop |
| `msrv` | Ubuntu runner with Rust 1.70.0 | The declared minimum toolchain builds and tests every workspace target |
| `alpine-gui` | `alpine:3.24` in Docker from the Ubuntu runner | The engine and the interface build against musl and the self-test passes |
| `backends` | Fedora 44, openSUSE Leap 16.1, Arch, Ubuntu 26.04 | The real package manager lists, previews and removes a real package |
| `appimage` | Ubuntu 26.04 | A file dropped in `~/Applications` is discovered and moved to the Trash |

The Alpine job builds in Docker because the JavaScript actions used by the
workflow (checkout, upload) need the glibc Node of the runner, which a musl
image cannot execute. The compiler still runs inside Alpine.

The `unit` job runs the three `#[ignore]` host-integration tests after the
default suite with `-- --ignored`. The `msrv` job installs Rust 1.70.0, the
minimum declared in `Cargo.toml`, and runs `cargo check --workspace
--all-targets --locked` and `cargo test --workspace --all-targets --locked`,
so a feature from a newer Rust release cannot enter the workspace unnoticed.

The `backends` job installs a small package (`sl`), then for each
distribution:

1. builds the engine;
2. lists the packages and asserts that `sl` is present with the expected
   backend id;
3. runs `info sl`;
4. runs `remove --dry-run -y sl` and asks the package manager again, proving
   that the dry run changed nothing;
5. runs `remove -y sl`;
6. asks the package manager again and lists again, proving that the package is
   gone from both the database and the output.

The AppImage job creates a small executable named `VanishBusterTest.AppImage`,
finds it, previews its removal, proves that the preview left it in place, then
removes it and proves that the file and the row are gone.

### What the containers cannot test

The workflow header says it explicitly:

- the polkit authentication dialog: it needs a session, a polkit agent and the
  password of the user;
- Snap and Flatpak: they need systemd, AppArmor and namespaces;
- the Vulkan/OpenGL window (including the automatic fallback), Arabic shaping
  and the right-to-left layout.

Those stay on a real desktop. A green container run is not a claim that the
window works.

## 4. Real desktop checklist

Run this on a disposable machine or a VM with a snapshot. Use a small package
that the machine does not need (`sl`, `cowsay`, a test Flatpak) and never
remove a critical package to "see what happens".

### The thirteen interface checks

1. **Launch.** The window opens under X11, uses the default neon-violet
   wallpaper look,
   and the first frame is drawn without a crash or a frozen surface. If
   Vulkan is unavailable, the default run falls back to OpenGL; `--gl` and
   `--vulkan` force one renderer.
2. **Inventory.** Every detected backend appears; the counts match
   `vanish-buster list --all --json`; the source filter shows one backend at a
   time.
3. **Search.** Copy a name from another application, paste it into the search
   field with the mouse and with `Ctrl+V`, and clear it again. The list is
   case-insensitive, matches the name, the display name and the removal
   identifier rather than the summary shown in the details, and keeps the
   source and kind filters.
4. **Kinds.** All, applications, drivers, libraries, dependencies and
   essential packages filter as named; the header sort still works.
5. **Selection.** Ticking a row survives a filter change and a reload; the
   selected view shows exactly the ticked packages; select all and deselect
   all affect every visible row.
6. **Confirmation card.** Every selected program is named, the exact commands
   are shown, the "also removed" and "unused dependencies" lists are distinct,
   the home folders are listed, and the text is readable in every theme.
   Cancel changes nothing.
7. **Removal with polkit.** Removing a distribution package opens the system
   authentication dialog, not a terminal `sudo` prompt. A wrong password and
   Cancel leave the package installed; a correct password removes it. The
   history records the result.
8. **Purge and dependencies.** `--purge` does what the card says for that
   backend (APT configuration, Pacman `-n`, Flatpak data, the Snap note), and
   the dependency option is only offered where the backend supports it.
9. **Old kernels.** The dialog lists old kernels, never the running one or the
   newest of a flavour, offers a number to keep and individual ticks, and
   removes a whole kernel (image, headers, modules) as one choice.
10. **Clean orphans.** Proven leftovers are ticked; `?` rows carry their
    reason and stay unticked; "select all" includes them; "deselect all"
    clears them; an application installed while the dialog is open protects
    its folder; a chosen folder goes to the Trash and can be restored.
11. **Languages.** The popup is six columns by five rows, marks the active
    language, and closes with Cancel and Escape. Arabic, Urdu and Persian are
    right-to-left; Western digits `0`-`9` appear in every language; no visible
    string falls back to English unless the table has no translation.
12. **Themes.** Eleven entries; the menu never says "Raven"; the three
    wallpaper themes (electric blue, neon violet/pink, deep teal) match their
    reference; the choice is remembered after a restart. The settings popup
    offers the renderer and the glass backdrop; the wallpaper is the default.
13. **Close and single instance.** Closing the window ends the process. A
    second launch while the first is open is refused with a message. Closing
    during a simulated long removal lets the guard wait instead of cutting the
    package database in half.

### Polkit specifically

Use a normal user session with a working polkit agent (XFCE, GNOME or KDE).
Check:

- the dialog belongs to the desktop's authentication agent, not to a
  terminal;
- the command that runs is the one in the preview, with `pkexec` in front;
- cancel and a wrong password leave the system unchanged;
- a correct password completes the removal;
- a system Flatpak gets `XDG_RUNTIME_DIR` and reaches the session bus;
- no code path falls back to running the package manager unprivileged.

Do not test the polkit path on the machine that holds the only copy of
anything.

### Snap and Flatpak

On a machine with systemd, AppArmor and namespaces:

- a user Flatpak is removed without root and its `~/.var/app/<id>` moves to the
  Trash when purged;
- a system Flatpak is removed with the system privilege and its data is still
  taken from the user's home, not from root's home;
- a missing or unknown Flatpak scope is refused;
- a Snap is removed with all revisions and its data; the interface does not
  offer a purge checkbox that would pretend otherwise;
- the same application installed from RPM and from Snap remains two rows, and
  removing one leaves the other.

### Close during a removal

This is the one test that can damage a package database if it is wrong, so run
it in a VM snapshot:

1. start a removal large enough to take tens of seconds;
2. close the window while the package manager is running;
3. the process must not exit under the package manager: the guard waits for
   the removal budget;
4. when the command ends, the process exits;
5. after the restart, the package database is consistent
   (`dpkg --configure -a` or the distribution's equivalent reports nothing to
   repair), and the history has one line for the operation.

The guard also covers a close while the window is idle: the close callback
sets `CLOSING` and calls `Rquit(0)`; five seconds later the guard exits the
process if the library has not let go.

### Screenshots

A screenshot presented as the current build must come from the current build.
The images currently published in `docs/screenshots/` and `site/assets/shots/`
were captured on 28 November 2026 from the 0.5.0 build and are labelled as
the theme reference; recapturing them from 1.0.1 is part of this checklist.

- build the release binaries from the commit under test;
- capture the window at 1280×760 from a real X11 session. Use a dedicated
  Xvfb display when one is available, not a mockup;
- do not set a temporary `XDG_CONFIG_HOME` for a screenshot that is meant to
  show the real state of the machine; that changes the scan (a smaller package
  count, different leftovers);
- keep working copies in `review/shots/` (local only), then replace
  `docs/screenshots/` with the PNG files and `site/assets/shots/` with the
  WebP files and update every caption to name the new build.

## 5. Packaging tests

Each package is built with the tools of its own distribution, following the
commands in [`packaging/README.md`](../packaging/README.md). On a machine with
all of those tools installed:

```sh
packaging/build-all.sh 1.0.1
```

The script builds the workspace, stages one tree with
`packaging/stage.sh`, and then builds every format whose tool is present:

- `vanish-buster-1.0.1-x86_64-linux.tar.gz`
- `vanish-buster_1.0.1_amd64.deb`
- `vanish-buster-1.0.1-1.*.x86_64.rpm` (Fedora/RHEL names, or the release
  file `vanish-buster-1.0.1-1.x86_64.rpm`)
- `vanish-buster-1.0.1-1.x86_64.opensuse.rpm` (openSUSE names, built on
  openSUSE and named with the `.opensuse.rpm` suffix for the release)
- `vanish-buster-1.0.1-1-x86_64.pkg.tar.zst` (Arch)
- `vanish-buster-1.0.1-r0.apk` (Alpine)
- `vanish-buster_1.0.1_amd64.snap`
- `VanishBuster-1.0.1-x86_64.AppImage`

The deb, AppImage and tarball are built on the host. The openSUSE RPM, the
Arch package and the Alpine package are built inside their distributions,
and the snap is packed with `snapcraft`. The release workflow builds the
Fedora/RHEL-named RPM on its Ubuntu runner, where `%{?dist}` is empty, so
the asset keeps the plain `1.x86_64` name — see `packaging/README.md`. A
missing tool is skipped with a note on a workstation. `VANISH_STRICT=1` turns
a packager that runs and fails into a hard error, so a release job cannot
publish a broken asset; the release jobs build the missing formats in their
own containers.

For every format, in the distribution it belongs to:

1. install it with the real package manager;
2. check the two binaries, the desktop entry, the AppStream file, the bundled
   fonts under `share/fonts/vanish-buster` and all six icon sizes;
3. check the legal files: `NOTICE.md`, `THIRD-PARTY-NOTICES.md` and
   `licenses/` under the documentation directory (Arch and Alpine put them
   under `/usr/share/licenses/vanish-buster/` instead), and the Debian
   `copyright` file that `build-deb.sh` generates from the same sources;
4. run `vanish-buster --version` and
   `vanish-buster-gui --headless --selftest`;
5. launch the desktop entry and close the window;
6. remove the package and verify that the files are gone, the menu entry
   disappeared, and the notice and license files were removed with it;
7. validate the AppStream file with `appstreamcli validate` when the tool is
   available.

The tarball is also tested without root:

```sh
tar xzf vanish-buster-1.0.1-x86_64-linux.tar.gz
cd vanish-buster-1.0.1-x86_64-linux
PREFIX="$HOME/.local" ./install.sh
test -f "$HOME/.local/share/doc/vanish-buster/NOTICE.md"
test -f "$HOME/.local/share/doc/vanish-buster/THIRD-PARTY-NOTICES.md"
test -d "$HOME/.local/share/doc/vanish-buster/licenses"
./install.sh --uninstall
test ! -e "$HOME/.local/share/doc/vanish-buster"
```

The same files must appear in the staged tree, the deb, the RPM, the Arch
package, the Alpine package, the snap and the AppImage. The tarball, deb,
RPM, snap and AppImage take the staged tree from `packaging/stage.sh`; the
Arch and Alpine recipes install the same files from the source tree.

### Release workflow

`.github/workflows/release.yml` runs only on a `v*` tag. It:

1. checks that the tag matches the version in `Cargo.toml`;
2. builds the workspace and runs the whole test suite;
3. builds the tarball, deb, RPM and AppImage on the Ubuntu runner;
4. builds the Arch package in Arch, the Alpine package in Alpine and the
   openSUSE RPM in openSUSE, each in Docker;
5. builds the Snap on Ubuntu 24.04 with `snapcraft`;
6. nothing is published until every format exists: the publish job gathers
   the artifacts of all build jobs, writes `SHA256SUMS` over exactly those
   bytes, and publishes the complete set in one step, so a failed format
   leaves no half-finished release behind.

The release body says "Uninstaller app for Linux."

## Evidence

- Keep the console output, the test summary, the screenshots and the package
  hashes outside the VM, in a folder that is not committed.
- `comparison/`, `review/` and `unin` are local reference material. They are
  gitignored and must not be committed.
- A failing test is not deleted to make the suite green. Fix the code, or
  document why the test describes a different distribution.
