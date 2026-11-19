<p align="center">
  <img src="assets/vanishbuster-logo.jpeg" alt="VanishBuster" width="760">
</p>

<h1 align="center">VanishBuster</h1>

<p align="center"><strong>Uninstaller app for Linux</strong></p>

VanishBuster lists the programs installed by the package managers of a Linux
system, shows what each one is, and removes the ones you choose. The removal
always goes through the real package manager of the distribution: VanishBuster
does not delete files behind its back, and it does not bypass polkit.

## Features

- One list for APT/DPKG, DNF, YUM, Zypper, Pacman, APK, Flatpak, Snap,
  AppImage and programs built or installed by hand.
- One transaction per package manager, so a multi-selection is removed in one
  run instead of one command per package.
- Essential packages are protected. Libraries, drivers and dependencies can be
  removed, but the confirmation card says what that may cost.
- A confirmation card that names every selected program and shows the exact
  commands before anything runs.
- Purge, dependency cleanup and old-kernel actions only where the package
  manager really supports them.
- A Raven interface with eight themes (glass dark by default), Arabic and
  English with right-to-left layout, and Western digits in both languages.
- A zero-dependency Rust engine: the command line and the package-manager
  layer use no external crates.

## Supported package managers

| Ecosystem | Backend | Purge | Clean unused dependencies |
|---|---|:---:|:---:|
| Debian / Ubuntu (APT, DPKG) | `apt` | yes | yes |
| Fedora / RHEL (DNF, YUM) | `dnf`, `yum` | no | yes |
| openSUSE / SLES (Zypper) | `zypper` | no | yes |
| Arch / Manjaro (Pacman) | `pacman` | yes | yes |
| Alpine (APK) | `apk` | yes | no |
| Flatpak | `flatpak` | yes | yes |
| Snap | `snap` | default | no |
| AppImage | `appimage` | — | no |
| Built / installed by hand | `manual` | — | no |

A program installed both as a distribution package and as a Snap is listed as
two separate entries: the two installations are independent.

## Build

The engine is plain Rust. The graphical interface also needs the tools of the
vendored Raven library and the Vulkan headers:

```sh
sudo apt install cmake gcc libx11-dev libvulkan-dev   # Debian / Ubuntu
cargo build --release
```

The two binaries are written to `target/release/`:

```sh
./target/release/vanish-buster --help
./target/release/vanish-buster-gui
```

The graphical interface needs an X11 session and a Vulkan driver. On a machine
without a GPU driver, a software Vulkan implementation such as Mesa's
`lavapipe` / `vulkan-swrast` is enough.

## Install

```sh
install -Dm755 target/release/vanish-buster      ~/.local/bin/vanish-buster
install -Dm755 target/release/vanish-buster-gui  ~/.local/bin/vanish-buster-gui
install -Dm644 assets/icons/vanishbuster-256.png \
    ~/.local/share/icons/hicolor/256x256/apps/vanishbuster.png
install -Dm644 assets/vanishbuster.desktop \
    ~/.local/share/applications/vanishbuster.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

The desktop entry starts the graphical interface. The command line offers the
same operations for scripts and for systems without a display:

```sh
vanish-buster list
vanish-buster search firefox
vanish-buster info firefox
vanish-buster remove firefox
vanish-buster purge firefox
vanish-buster clean
```

## Tests

```sh
cargo test --workspace --all-targets
```

The compatibility workflow in `.github/workflows/compatibility.yml` builds the
workspace and runs the backend tests inside Fedora, openSUSE, Arch and Ubuntu
containers. The polkit dialog, Snap, Flatpak, the Vulkan window, Arabic shaping
and the right-to-left layout are tested on real desktops.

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
| Alpine Linux 3.24 | APK | Backend pass (the Raven interface is glibc-only) |

## License

MIT. See [LICENSE](LICENSE).
