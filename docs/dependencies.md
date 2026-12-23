# Dependencies

VanishBuster is deliberately small. The engine has no third-party Rust crate,
the window has exactly one library dependency, and nothing is fetched at run
time. This page lists what a build needs, what a running system needs, and what
is intentionally absent.

## The Rust workspace

| Crate | Depends on | Purpose |
|---|---|---|
| `vanish-buster-core` | nothing | package-manager backends, safety rules, kernels, orphans, history, Trash, the `vanish-buster` binary |
| `vanish-buster-gui` | `vanish-buster-core`, `raven-gui` | the window, dialogs, keyboard and pointer handling |
| `raven-gui` | the vendored Raven C library | the immediate-mode widget library |

`Cargo.lock` contains only those three packages. There is no crate from
crates.io in the graph. A dependency added to the engine is a design change,
not a routine upgrade; see [CONTRIBUTING.md](../CONTRIBUTING.md).

The Raven source tree is vendored in [vendor/raven](../vendor/raven/). Its
build script links a static archive built by CMake the first time the
workspace is compiled. Raven and the components compiled into it are listed in
[THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md); their license texts are in
[licenses/](../licenses/).

## Build requirements

| Requirement | Minimum | Why |
|---|---|---|
| Rust | 1.70 | the edition and the language features of the workspace |
| A C compiler | GCC or Clang | compiles Raven |
| CMake | 3.16 | builds the Raven archive |
| X11 development headers | — | Raven's X11 platform |
| Vulkan headers | 1.1 | Raven's Vulkan backend (the loader is opened at run time) |
| `pkg-config` | — | found by the CMake checks on some distributions |

Distribution package names:

| Distribution | Command |
|---|---|
| Debian / Ubuntu | `sudo apt install build-essential cmake libx11-dev libvulkan-dev` |
| Fedora | `sudo dnf install gcc make cmake libX11-devel vulkan-headers` |
| openSUSE | `sudo zypper install gcc make cmake libX11-devel vulkan-headers` |
| Arch | `sudo pacman -S --needed base-devel cmake libx11 vulkan-headers` |
| Alpine | `sudo apk add build-base cmake libx11-dev vulkan-headers` |

Packaging adds a few tools, all optional on a workstation:
`dpkg-deb`, `rpmbuild`, `makepkg`, `abuild`, `snapcraft` and `appimagetool`.
[packaging/README.md](../packaging/README.md) names the distribution of each.

## Runtime requirements

| Requirement | Needed for | Consequence when missing |
|---|---|---|
| glibc 2.39 or newer (the release build), or musl on Alpine | the binaries | the program cannot start; the deb declares the bound of its binaries so the install refuses instead |
| libX11 | the window | the window cannot open; the command line still works |
| a Vulkan 1.1 loader and a driver | drawing the window by default | the window falls back to OpenGL by itself; `--gl` forces GLX/EGL from the start; the command line still works |
| `libGL` on X11 or `libEGL` on Wayland | drawing with OpenGL | a forced `--gl` reports the missing library and exits; without the flag the window tries Vulkan first and falls back to OpenGL, and it exits only when both renderers fail |
| a polkit authentication agent | a graphical removal | the window cannot obtain the privilege; the command line can use `sudo` |
| `sudo` | a terminal removal | `vanish-buster remove` explains that it needs root |
| the package manager of the distribution | listing and removing its packages | that backend is absent; the others still work |
| Flatpak, Snap | their backends | those sources are absent |
| a desktop session | the window | `--headless --selftest` and the command line still work |

Vulkan is a recommendation rather than a dependency of the packages: a machine
without a GPU driver can use Mesa's `lavapipe` / `vulkan-swrast`, a machine
without any Vulkan implementation gets the OpenGL renderer automatically, and
the full command line works either way. An explicit `--vulkan` keeps the old
behaviour and reports the failure instead of falling back.

System libraries that are linked or opened at run time — glibc, libgcc_s,
libX11, the Vulkan loader and, on Wayland, libwayland-client, libxkbcommon and
libdecor — are not bundled. Their licenses are listed in
[THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md).

## What is not a dependency

- **No network.** The program never contacts a server. It does not check for
  updates, does not send statistics and does not resolve a package name on the
  internet. The package managers themselves may use the network when the user
  asks them to refresh a cache, which is their behaviour, not the program's.
- **No daemon and no service.** Nothing is installed in the init system, no
  socket is opened outside `$XDG_RUNTIME_DIR`, and closing the window ends the
  process.
- **No database of its own.** The package manager is the database. VanishBuster
  keeps a plain-text history and a small settings file.
- **No embedded web view.** The window is drawn with Raven and Vulkan or OpenGL; the
  documentation and the website are separate.
- **No telemetry library, crash reporter or analytics SDK.**

## Auditing a build

From a checkout:

```sh
cargo build --workspace --release --locked
cargo tree --workspace --all-targets
cargo metadata --locked --format-version 1 --no-deps
ldd target/release/vanish-buster
ldd target/release/vanish-buster-gui
```

`cargo tree` shows the three workspace packages and nothing else. `ldd` shows
the system libraries the linker recorded; the Vulkan loader and the Wayland
libraries are opened with `dlopen` and may not appear there.

To verify that a package carries the notices:

```sh
tar tzf dist/vanish-buster-1.0.1-x86_64-linux.tar.gz |
    grep -E 'NOTICE|THIRD-PARTY|licenses/'
dpkg-deb -c dist/vanish-buster_1.0.1_amd64.deb |
    grep -E 'NOTICE|THIRD-PARTY|licenses/'
```

The same files are installed by the RPM, Snap and AppImage formats from
`packaging/stage.sh`, and by the Arch and Alpine formats from the source
tree through their `PKGBUILD` and `APKBUILD` recipes.

## Updating a dependency

Raven is the only vendored library. To update it:

1. replace `vendor/raven` with the new release;
2. copy its `LICENSE`, `NOTICE`, `THIRD_PARTY.md` and `third_party/*/LICENSE*`
   into [licenses/](../licenses/), keeping the file names;
3. update the versions and file names in
   [THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md);
4. build and run the whole test suite;
5. rebuild one package and confirm that the staged tree still contains
   `share/doc/vanish-buster/licenses/`.

A Rust toolchain upgrade can change the attribution of the standard library.
Copy `COPYRIGHT-library.html` and the MIT and Apache-2.0 texts from the new
toolchain in the same change.
