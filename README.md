<div align="center">

<img src="assets/vanishbuster-logo.png" alt="VanishBuster" width="880">

<h1>VanishBuster</h1>

<p><strong>Uninstaller app for Linux</strong></p>

<p><b>Ten backends · one transaction per manager · thirty languages · a Trash instead of rm -rf</b></p>

<p>
  <a href="https://github.com/HtoZ27/Vanish-Buster/actions/workflows/compatibility.yml"><img src="https://github.com/HtoZ27/Vanish-Buster/actions/workflows/compatibility.yml/badge.svg" alt="compatibility"></a>
  <a href="https://github.com/HtoZ27/Vanish-Buster/releases"><img src="https://img.shields.io/github/v/release/HtoZ27/Vanish-Buster?include_prereleases" alt="release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg" alt="license"></a>
  <a href="docs/dependencies.md"><img src="https://img.shields.io/badge/rust-1.70%2B-555" alt="Rust 1.70 or newer"></a>
</p>

<p>
  <a href="#install"><b>Install</b></a> ·
  <a href="https://htoz27.github.io/Vanish-Buster/">Website</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="packaging/README.md">Packaging</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

</div>

**Current release:** `1.0.1`.

VanishBuster lists the programs installed by the package managers of a Linux
system, shows what each one is, and removes the ones you choose. The removal
uses the package database of the distribution and asks the desktop
authentication agent for the privilege it needs; it never writes a password
of its own. A removal takes only the program you chose and the names it
provides. Programs that need it stay installed, are named before the removal,
and may stop working because their dependency is gone. The confirmation
explains that decision; it is yours to accept or to cancel.

**Status:** `1.0.1`, Linux x86_64. The release ships eight formats: deb,
Fedora and openSUSE RPM, Arch, Alpine (musl), Snap, AppImage and tarball. The
tarball, deb, both RPMs, Snap and AppImage share one staged tree of binaries,
desktop entry, icons and notices; Arch and Alpine rebuild the binaries from
the source tree (Alpine against musl) and install the same files. X11 is the
session behind the screenshots; the Wayland path is compiled and chosen at
run time. There is no Windows or macOS build.

## Features

- One list for APT/DPKG, DNF, YUM, Zypper, Pacman, APK, Flatpak, Snap,
  AppImage and programs built or installed by hand.
- One transaction per package manager, so a multi-selection is removed in one
  run instead of one command per package.
- Essential packages are protected. Libraries, drivers and dependencies can be
  removed, but the confirmation card says what that may cost.
- A confirmation card that names every selected program, lists the exact
  commands and the folders of the home that will move to the Trash.
- Purge, dependency cleanup and old-kernel actions only where the package
  manager really supports them. The text of each option says what it really
  removes for that backend.
- A cleanup that names every leftover folder it will move to the Trash before
  it runs: configuration, data and cache in the home, the private home of a
  Flatpak in `~/.var/app`, the data of a Snap in `~/snap`, and the data folders
  an AppImage leaves after its file is gone. A folder that became owned again
  is refused, and anything that may still hold data is left unticked and marked
  `?` with its reason beside it: a Flatpak sandbox, Snap data, or a cache
  folder only.
- A Raven interface with eleven themes (neon violet by default) and thirty
  languages, including right-to-left Arabic, Urdu and Persian. Western digits
  are used in every language. Texts a language does not translate fall back
  to English.
- The language and the theme are remembered between runs; a second window of
  the same user is refused, so two windows never remove at the same time.
- A local history of removals and cleanups, newest first in the History
  dialog of the window and in the terminal with `vanish-buster history`. The
  dialog can clear the log; the same file is shared by both interfaces.
- A zero-dependency Rust engine: the command line and the package-manager
  layer use no external crates.

## Languages and toolchain

Version 1.0.1 is written in these languages. The versions are the ones the
source declares, not the newest ones available.

| Language | Used for | Notes |
|---|---|---|
| Rust, 2021 edition, MSRV 1.70 | The engine (`src/`), the command line and the window (`gui/src/`) | The engine has no third-party crate. |
| C, C11 | The optional OpenGL backend (`gui/gl/`) and the vendored Raven renderer (`vendor/raven/`) | CMake builds Raven as a static archive. |
| GLSL, Vulkan | The shader sources of Raven (`vendor/raven/src/render/vulkan/shaders/`) | The compiled SPIR-V headers are committed; glslang runs only with `RAVEN_REBUILD_SHADERS=ON`. |
| POSIX shell | `install.sh`, which writes and removes the staged files | No Bash-only syntax. |
| Bash | The packaging scripts in `packaging/` | Build and release helpers, not installed. |
| HTML, CSS, JavaScript | The static website in `site/` | Not part of the program. |
| Python 3 | `assets/sources/make_transparent.py`, the icon helper | Not needed to build, install or run the program. |
| XML | The desktop entry and the AppStream metadata in `assets/` | Installed by every package. |

The build configuration is written in CMake 3.16 or newer, TOML (`Cargo.toml`)
and YAML (the GitHub workflows and the snap recipe). A build needs Rust 1.70 or
newer, a C11 compiler (GCC or Clang), the X11 development headers, the Vulkan
1.1 headers and, on some distributions, `pkg-config`. The package formats add
`dpkg-deb`, `rpmbuild`, `makepkg`, `abuild`, `snapcraft` and `appimagetool`;
[docs/dependencies.md](docs/dependencies.md) names the distribution package of
each.

No TypeScript, Node.js, Go, Java, Qt, GTK or Electron is used. The window is
drawn by Raven on Vulkan or OpenGL and has no web view. The engine has no crate
from crates.io, and nothing is downloaded at run time.

The interface itself is translated into thirty human languages. Arabic, Urdu
and Persian read right to left, every language writes the digits 0–9 in the
Western form, and the settings popup chooses the language and remembers it.

## Themes

The window ships with eleven looks. Three of them are wallpaper themes; the
program opens on neon violet. Every screenshot below was captured from the
0.5.0 build and is kept as the theme reference; recapturing them from the
current build is part of the desktop checklist in `docs/testing.md`.

| Electric blue | Neon violet | Deep teal |
|---|---|---|
| <img src="docs/screenshots/main-blue.png" alt="The main window in the electric blue theme" width="360"> | <img src="docs/screenshots/main-violet.png" alt="The main window in the neon violet theme" width="360"> | <img src="docs/screenshots/main-teal.png" alt="The main window in the deep teal theme" width="360"> |

The same images, with the confirmation card, the kernel dialog, the driver
filter and the Arabic layout, are on the
[website](https://htoz27.github.io/Vanish-Buster/#themes).

## Supported package managers

| | Ecosystem | Backend | Purge option | Clean unused dependencies |
|---|---|---|:---:|:---:|
| <img src="assets/sources/apt.png" width="28" alt="APT"> | Debian / Ubuntu (APT, DPKG) | `apt` | configuration + home data | yes |
| <img src="assets/sources/rpm.png" width="28" alt="RPM"> | Fedora / RHEL (DNF, YUM) | `dnf`, `yum` | no checkbox; `--purge` moves home data | yes (DNF only; YUM cannot show the list) |
| <img src="assets/sources/opensuse.png" width="28" alt="openSUSE"> | openSUSE / SLES (Zypper) | `zypper` | no checkbox; `--purge` moves home data | yes |
| <img src="assets/sources/arch.png" width="28" alt="Arch Linux"> | Arch / Manjaro (Pacman) | `pacman` | configuration + home data | yes |
| <img src="assets/sources/apk.png" width="28" alt="Alpine Linux"> | Alpine (APK) | `apk` | configuration + home data | yes |
| <img src="assets/sources/flatpak.png" width="28" alt="Flatpak"> | Flatpak | `flatpak` | application data | yes |
| <img src="assets/sources/snap.png" width="28" alt="Snap"> | Snap | `snap` | no checkbox; removal deletes revisions + data | no |
| <img src="assets/sources/appimage.png" width="28" alt="AppImage"> | AppImage | `appimage` | home data only | no |
| <img src="assets/sources/manual.png" width="28" alt="Built by hand"> | Built / installed by hand | `manual` | home data only | no |

The purge column describes the checkbox in the confirmation card. DNF, YUM and
Zypper do not own the configuration of a package, so they offer no purge
checkbox; `vanish-buster purge` on the command line still moves the folders of
the program in the home to the Trash. Snap always removes every revision and
the data of the snap, so it has no checkbox either; `--purge` on the command
line only suppresses the automatic snapshot. APK cleans the packages its
solver would purge, and `clean` finds unused Alpine packages by reachability
from `/etc/apk/world`.

The same marks are drawn in the card of a package that has no icon of its
own, so a dependency still shows which package manager it came from.

Because a package manager would otherwise remove the applications that depend
on the choice, the removal tools run with their dependency checks disabled:
`dpkg --remove --force-depends` on APT/DPKG, `rpm -e --nodeps` on DNF/YUM and
openSUSE, and `pacman -Rdd` on Arch. This is what keeps those applications on
the machine; the question names each of them and the program it needs before
anything runs. Only essential packages are protected and cannot be removed.

The folders of the home are never deleted with `rm -rf`: they are moved to the
freedesktop Trash, so a mistaken purge can be undone from the file manager.
A folder that belongs to a program that is still running, a mount point and a
folder outside the home are refused, not removed.

A program installed both as a distribution package and as a Snap is listed as
two separate entries: the two installations are independent. The same is true
for the `system` and `user` installations of Flatpak.

## Build

The engine is plain Rust. The graphical interface also needs the tools of the
vendored Raven library and the Vulkan headers:

```sh
sudo apt install build-essential cmake libx11-dev libvulkan-dev   # Debian / Ubuntu
cargo build --release
```

The two binaries are written to `target/release/`:

```sh
./target/release/vanish-buster --help
./target/release/vanish-buster-gui
```

The graphical interface needs an X11 or Wayland session. It draws with Vulkan by default; on a
machine without a GPU driver, a software Vulkan implementation such as Mesa's
`lavapipe` / `vulkan-swrast` is enough. If Vulkan cannot start (a fresh live
session, a virtual machine without a driver, or no Vulkan loader), the window
falls back to OpenGL by itself instead of failing to appear; `--gl` and
`--vulkan` still force one renderer for a single run:

```sh
./target/release/vanish-buster-gui --gl
```

The gear button in the header opens the settings popup: it holds the thirty
languages, the Vulkan/OpenGL choice and the glass backdrop. The renderer and
the backdrop are remembered and applied the next time the window opens;
`--gl` and `--vulkan` force a renderer for a single run.

The glass backdrop has two choices. **Theme wallpaper** (the default) paints
the field of the theme inside the window, so the same theme reads the same
with Vulkan and OpenGL. **Desktop blur** keeps the Vulkan window see-through
and frosts the real desktop behind it; the veil carries a quarter of the
accent of the theme so its colors still show. OpenGL always paints the
wallpaper: it cannot read what is behind the window.

The OpenGL renderer uses GLX on X11 and EGL on Wayland. On X11 it loads
`libGL` and `libX11`; on Wayland it loads `libEGL`. EGL is not opened on X11,
so Mesa's EGL and its LLVM are not mapped for a session that never calls it.
No extra development packages are needed to build it; on a machine without the
session's libraries the flag reports the problem and exits instead of falling
back silently. Vulkan stays the default without the flag.

The Vulkan window asks the loader for the drivers of the GPUs that are
present. The loader otherwise opens every installed driver, and the software
and Radeon drivers both link LLVM: on a typical NVIDIA machine that is about
45 MB of unused shared libraries. If the selected drivers cannot open a
window, the program retries with the full list. Set `VK_ICD_FILENAMES`,
`VK_DRIVER_FILES`, `VK_LOADER_DRIVERS_SELECT` or `VK_LOADER_DRIVERS_DISABLE`
yourself to take control; the program leaves the loader alone when any of them
is already set.

## Install

### From a release tarball

```sh
tar xzf vanish-buster-<version>-x86_64-linux.tar.gz
cd vanish-buster-<version>-x86_64-linux
sudo ./install.sh                 # /usr/local
# or, without administrator rights:
PREFIX="$HOME/.local" ./install.sh
```

The installer writes the two binaries, the desktop entry, the AppStream
description and the icons of six sizes. `./install.sh --uninstall` removes
exactly those files.

### From a package

Every format installs the same files (the tarball, deb, RPMs, snap and
AppImage from the staged tree; Arch and Alpine from the source tree):

```sh
# Debian / Ubuntu
sudo apt install ./vanish-buster_<version>_amd64.deb

# Fedora / RHEL 10 (the release file; a local Fedora build adds .fcXX)
sudo dnf install ./vanish-buster-<version>-1.x86_64.rpm

# openSUSE
sudo zypper install ./vanish-buster-<version>-1.x86_64.opensuse.rpm

# Arch / Manjaro
sudo pacman -U vanish-buster-<version>-1-x86_64.pkg.tar.zst

# Alpine
sudo apk add --allow-untrusted ./vanish-buster-<version>-r0.apk

# Snap (classic: it must run the package manager of the host)
sudo snap install --classic --dangerous ./vanish-buster_<version>_amd64.snap

# AppImage
chmod +x VanishBuster-<version>-x86_64.AppImage
./VanishBuster-<version>-x86_64.AppImage
```

See [packaging/README.md](packaging/README.md) for the build commands, the
known packaging problems and their fixes, and the release checklist.

### From the source tree

```sh
install -Dm755 target/release/vanish-buster      ~/.local/bin/vanish-buster
install -Dm755 target/release/vanish-buster-gui  ~/.local/bin/vanish-buster-gui
install -Dm644 assets/icons/vanishbuster-256.png \
    ~/.local/share/icons/hicolor/256x256/apps/io.github.vanishbuster.VanishBuster.png
install -Dm644 assets/io.github.vanishbuster.VanishBuster.metainfo.xml \
    ~/.local/share/metainfo/io.github.vanishbuster.VanishBuster.metainfo.xml
install -Dm644 assets/io.github.vanishbuster.VanishBuster.desktop \
    ~/.local/share/applications/io.github.vanishbuster.VanishBuster.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

## Command line

The desktop entry starts the graphical interface. The command line offers the
same operations for scripts and for systems without a display:

```sh
vanish-buster list
vanish-buster search firefox
vanish-buster info firefox
vanish-buster remove firefox
vanish-buster purge firefox
vanish-buster clean --dry-run
vanish-buster clean --json --yes
vanish-buster history
vanish-buster history clear
```

Every command accepts `--json` and `--dry-run` where they make sense, and
`--backend <id>` limits the work to one package manager. `clean --json` runs
without a question, so it also needs `--yes`; `--json --dry-run` prints the
plan as one JSON document and changes nothing. The history file is
`$XDG_STATE_HOME/vanish-buster/history.log` (or
`~/.local/state/vanish-buster/history.log`); the settings file is
`$XDG_CONFIG_HOME/vanish-buster/settings.conf` (or
`~/.config/vanish-buster/settings.conf`).

## Documentation

The [documentation index](docs/README.md) is the map; these are the pages it
points to.

- [Architecture](docs/architecture.md) — the workspace, the engine modules and
  the request flow.
- [Backends](docs/backends.md) — the backend contract, the commands of every
  package manager and the duplicate rules.
- [Safety model](docs/safety.md) — protected packages, drivers, kernels, the
  Trash and the orphan scanner.
- [Command line](docs/cli.md) — commands, options, JSON output and exit
  status.
- [Dependencies](docs/dependencies.md) — what a build and a running system
  need, and what is deliberately absent.
- [Testing](docs/testing.md) — the test layers, the desktop checklist and the
  packaging checks.
- [Packaging](packaging/README.md) — how each format is built and what the
  release workflow does.
- [Contributing](CONTRIBUTING.md) — build, style, safety rules and commits.
- [Security policy](SECURITY.md) — private reporting and the security model.
- [Support](SUPPORT.md) — where to ask and which diagnostics to attach.
- [Changelog](CHANGELOG.md) — what changed in each version.

## Tests

```sh
cargo test --workspace --all-targets
```

The suite defines 287 tests: 216 in the engine, 1 in
`tests/orphans_portable.rs`, 6 cross-module rules in `tests/rules.rs`, and 64
in the graphical interface. Three engine tests are host-integration checks
marked `#[ignore]`, so 284 run by default.
`--all-targets` is deliberate: the vendored Raven binding has a doc comment
that is not a compilable example, so doctests are left out. See
[docs/testing.md](docs/testing.md) for the full test strategy and the manual
desktop checklist.

The compatibility workflow in `.github/workflows/compatibility.yml` checks the
declared Rust 1.70 minimum, builds the workspace and runs all Rust tests
(including the ignored host-integration checks), then runs the backend tests
inside Fedora, openSUSE, Arch, Ubuntu and Alpine containers. The polkit dialog,
Snap, Flatpak, the Vulkan/OpenGL window, Arabic shaping and the right-to-left layout
are tested on real desktops. The release
workflow in `.github/workflows/release.yml` runs the same tests on a `v*` tag
before it packs the tarball, the `.deb`, the RPMs for Fedora and openSUSE, the
Arch package, the Alpine package, the snap and the AppImage. See
[packaging/README.md](packaging/README.md) for the build requirements and the
known packaging problems.

## Tested distributions

| Distribution | Package manager | Result |
|---|---|---|
| Fedora 44 KDE | DNF / DNF5 | GUI 13/13 |
| openSUSE Leap 16.1 | Zypper | GUI 13/13 |
| Arch Linux | Pacman | GUI 13/13 |
| Debian 13 | APT | Backend pass |
| Ubuntu 26.04 | APT + Snap | Backend pass |
| Fedora 45 | DNF5 | Backend pass |
| EndeavourOS | Pacman | Backend pass |
| Alpine Linux 3.24 (musl) | APK | GUI 13/13, CLI 11/11 |

The 1.0.1 packages were also smoke-tested on the live images of Ubuntu 26.04.1
(deb, snap, tarball, AppImage), Fedora 45 KDE and Sway (RPM), Arch 2026.12.01,
Alpine 3.25 and the extracted openSUSE Leap Micro 6.2 rootfs; see
[docs/testing.md](docs/testing.md) for what opened and what the virtual
machines could not provide.

## License

VanishBuster is free software, released under the GNU General Public
License version 3 or any later version. See [LICENSE](LICENSE).

The attribution that must travel with the program is in [NOTICE.md](NOTICE.md).
Every bundled component and its license is listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md), and the verbatim texts are in
[licenses/](licenses/). The package-manager names and logos are trademarks of
their owners, used to identify the backend that owns a package; the artwork is
not covered by the GPL. See [NOTICE.md](NOTICE.md) for the full statement.
