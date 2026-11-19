# Packaging VanishBuster

One staged tree feeds every package format. `packaging/stage.sh` writes it,
and each builder copies from it, so the file list of a format is the file list
of every other format.

Build the binaries once:

```sh
cargo build --workspace --release --locked
```

Then build the formats this machine can build:

```sh
packaging/build-all.sh 0.1.0 dist
```

`build-all.sh` builds the tarball, the Debian package, the AppImage and the
snap when their tools are installed, and the RPM only when `rpmbuild` exists.
An RPM is only valid for the distribution that built it, so the release
workflow builds one on Fedora and one on openSUSE (problem 24). Always build
into an empty output directory: the sums do not include a package left there
by an older version, and a release must be built from a clean tree.

## Formats

| Format | Builder | Host and tool | Output |
|---|---|---|---|
| Tarball | `build-tarball.sh <version> <stage> [out]` | any host, `tar` | `vanish-buster-<version>-x86_64-linux.tar.gz` |
| Debian | `build-deb.sh <version> <stage> [out]` | Debian-like host, `dpkg-deb` | `vanish-buster_<version>_amd64.deb` |
| RPM | `build-rpm.sh <version> <stage> [out]` | Fedora/openSUSE, `rpmbuild` | `vanish-buster-<version>-1.<dist>.x86_64.rpm` |
| Arch | `build-arch.sh [version] [out]` | Arch, `makepkg`, non-root | `vanish-buster-<version>-1-x86_64.pkg.tar.zst` |
| Alpine | `build-alpine.sh [version] [out]` | Alpine, `abuild`, non-root | `vanish-buster-<version>-r0.apk` |
| Snap | `build-snap.sh <version> <stage> [out]` | Ubuntu 24.04 or `snapcraft` + LXD | `vanish-buster_<version>_amd64.snap` |
| AppImage | `build-appimage.sh <version> <stage> [out]` | `appimagetool` | `VanishBuster-<version>-x86_64.AppImage` |

The Arch and Alpine builders make a source tarball from the tree in front of
them, so a release can be tested before the tag is pushed. The release
workflow builds from the tag instead.

The RPM spec is shared by Fedora and openSUSE; `%if 0%{?suse_version}` selects
the openSUSE names of the X11 and Vulkan requirements.

## Build requirements

- Rust (edition 2021 workspace), `cargo`, `cmake`, `ninja`, a C compiler.
- X11 development headers (`libx11-dev`, `libX11-devel`, `libx11-dev` on
  Alpine) and Vulkan headers.
- Runtime: `libX11` and a Vulkan loader. The GUI loads Vulkan at run time, so
  a machine without a Vulkan driver starts the CLI but not the window.
- The vendored Raven library is built from source by its Rust build script
  with CMake and linked statically. `.cargo/config.toml` sets
  `RAVEN_STATIC=1` and a workspace-relative `RAVEN_LIB_DIR=target/raven/lib`.
- On Alpine, install the makedepends before `build-alpine.sh`:
  `apk add alpine-sdk cargo cmake ninja libx11-dev vulkan-headers`. The
  builder runs the abuild parts up to `rootpkg` and does not install
  dependencies itself (see problem 18).
- The snap is built with `snapcraft` on Ubuntu 24.04. On any other
  distribution snapcraft refuses a direct build and needs LXD:
  `snap install lxd && lxd init --auto` (see problem 22).

## Problems found and their fixes

These are real build failures seen while making the packages. Read this list
before changing a recipe; most of them return silently when the environment
changes.

Quick index of the error text:

| Error text | Section |
|---|---|
| `undefined symbol: Rwindow_set_icon` from `makepkg` | 1 |
| a GUI icon test fails only on another distribution | 2 |
| `env: can't execute 'bash'` on Alpine | 3 |
| `... is missing in checksums` from `abuild` | 4 |
| `is not a valid rfc822 address` | 5 |
| `User ... is not a member of group abuild` | 6 |
| `unable to find a build program corresponding to "Ninja"` | 7 |
| `install: cannot create regular file ... No such file or directory` | 8 |
| `libfuse.so.2` / AppImage will not start | 9 |
| a strict snap cannot reach `apt`/`dnf`/polkit | 10 |
| `cargo test --workspace` fails on a Raven doctest | 11 |
| `gdb-add-index ... No debugging symbols` | 12 |
| wrong RPM dependency name on Fedora or openSUSE | 13 |
| CI fails while `build-all.sh` passes | 14 |
| files or caches remain after `install.sh --uninstall` | 15 |
| `apk` reports `symlink target is owned by` | 16 |
| `SHA256SUMS` lists files that were not built in this run | 17 |
| `UNTRUSTED signature` from `abuild -r` | 18 |
| AppStream validation errors | 19 |
| an empty `*-debugsource.rpm` is built | 20 |
| `'architectures' key is not supported for base 'core24'` | 21 |
| `Ubuntu 24.04 builds cannot be performed on this ... system` | 22 |
| package name, contents and tag disagree | 23 |
| one RPM for Fedora and openSUSE | 24 |
| `SHA256SUMS` hashes itself | 25 |

### 1. Arch: LTO breaks the static Raven archive

Symptom, from `makepkg` only:

```text
ld.lld: error: undefined symbol: Rwindow_set_icon
>>> referenced by main.rs
```

A direct `cargo build --workspace --release` succeeds on the same tree.
Cause: Arch's `/etc/makepkg.conf` adds `-flto=auto` to `CFLAGS`. The C archive
of Raven is then GCC LTO bitcode, but rustc performs the final link without
the matching LTO flags, so the Raven symbols never resolve.

Fix: the checked-in `PKGBUILD` has `options=('!lto')`. Keep it. Verify by
building the package, not by running `cargo build` alone.

### 2. GUI tests must not depend on a distribution

Two icon tests asserted that `/usr/share/pixmaps/debian-logo.png` exists. They
passed on Debian and failed in `makepkg`'s `check()` on Arch:

```text
icons::tests::a_name_with_an_extension_finds_the_picture ... FAILED
```

Fix: the tests create their own files in a temporary folder and call the
folder-parameterized search (`resolve_icon_in`, `look_for_picture_in`). Every
test must be hermetic: never assert on a file a distribution may not ship.

A second case: an ownership test asked only for `/usr/bin/ls`, which does not
exist on Alpine (Alpine has `/bin/ls`, a link to BusyBox). The test now probes
`/usr/bin/ls`, `/bin/ls`, `/usr/bin/cat`, `/bin/cat`, `/bin/busybox` and
`/sbin/apk`, and requires the package manager to know at least one of them.
Keep probes spread across distribution layouts.

### 3. Alpine: there is no bash

`build-alpine.sh` is run by the package builder on a fresh Alpine, where bash
is not installed:

```text
env: can't execute 'bash': No such file or directory
```

Fix: `build-alpine.sh` is plain `sh` and avoids bash arrays, `[[` and
`${BASH_SOURCE[0]}`. It also avoids GNU tar `--transform` (BusyBox tar does
not support it): it stages the tree in a temporary directory and tars that
directory. Keep this script POSIX-sh compatible.

### 4. Alpine: `sha512sums` is a checksum plus a file name

Symptom:

```text
>>> ERROR: vanish-buster: vanish-buster-0.1.0.tar.gz is missing in checksums
```

`abuild` expects pairs, not bare hashes:

```text
sha512sums="<hash>  vanish-buster-0.1.0.tar.gz"
```

`SKIP` is a `makepkg` convention and is not accepted by `abuild`.
`build-alpine.sh` writes the pair from the tarball it made. The checked-in
`APKBUILD` leaves the line empty; a release built from the GitHub tag must run
`abuild checksum` (or let the release workflow fill it) before `abuild -r`.

### 5. Alpine: the maintainer address must be RFC 822

```text
>>> ERROR: vanish-buster: 'VanishBuster <vanish-buster@localhost>' is not a valid rfc822 address
```

`@localhost` is rejected. Use a real address, or the repository noreply
address `vanish-buster@users.noreply.github.com`.

### 6. Alpine: the builder must be in the `abuild` group

```text
abuild-apk: User htoz is not a member of group abuild
```

Fix once, as root, before the first build:

```sh
addgroup <user> abuild
```

### 7. Alpine: Ninja is required by the Raven build

```text
CMake Error: CMake was unable to find a build program corresponding to "Ninja".
```

Fix: `ninja` is in `makedepends`. Alpine installs `samurai`, which provides
`/usr/bin/ninja`.

### 8. Staging: `install -m` does not create directories

```text
install: cannot create regular file '.../32x32/apps/vanishbuster.png': No such file or directory
```

`stage.sh` now runs `mkdir -p` for every icon directory before `install`.
Use `install -D` or `mkdir -p` in any new staging code.

### 9. AppImage: FUSE is not always available

The AppImage runtime needs `libfuse.so.2`; many current systems do not have
it. `build-appimage.sh` sets `APPIMAGE_EXTRACT_AND_RUN=1`, which also lets the
result run on such a host:

```sh
APPIMAGE_EXTRACT_AND_RUN=1 ./VanishBuster-<version>-x86_64.AppImage --cli --version
```

`appimagetool` downloads the type-2 runtime from GitHub, so the build needs
network access. A local `appimagetool` can be selected with
`APPIMAGETOOL=/path/to/appimagetool`.

### 10. Snap: classic confinement is deliberate

A strictly confined snap cannot run the host package manager (`apt`, `dnf`,
`zypper`, `pacman`, `apk`, `flatpak`, `snap`) or open the polkit dialog on the
system bus. The snap therefore uses `confinement: classic`. Local test:

```sh
sudo snap install --classic --dangerous ./vanish-buster_<version>_amd64.snap
```

Publishing a classic snap needs a manual store review. `snapcraft` is not
installed on the development host. Ubuntu 24.04 builds the snap directly;
other hosts need snapcraft's LXD provider (problem 22), for example
`snap install snapcraft --classic && snap install lxd && lxd init --auto`.

### 11. Tests: always pass `--all-targets`

`cargo test --workspace` fails on the vendored Raven doc comment
(`static RSpring size;`) that is not a compilable example. All recipes, CI
jobs and local runs use:

```sh
cargo test --workspace --all-targets
```

### 12. Arch: `gdb-add-index` warnings are harmless

```text
gdb-add-index: No index was created for ./usr/bin/vanish-buster-gui
```

The package was built without debug symbols. The package is still correct;
do not add debug options just to silence this message.

### 13. RPM: Fedora and openSUSE use different package names

The spec uses `%if 0%{?suse_version}` for `libX11`/`libX11-devel` and the
Vulkan loader. When a new distribution is added, check both branches with
`rpm -qpi` and a real install. `rpmbuild` is not installed on the Debian
development host, so the RPM must be built on Fedora or openSUSE.

### 14. The release workflow must not repeat the staging commands

The workflow used to build the staged tree itself. It missed `mkdir -p` for
the icon folders (problem 8) and used a different Debian control file, so a
release could fail in CI while `build-all.sh` passed locally. The workflow now
calls `packaging/stage.sh` and the `build-*.sh` scripts. When a format is
added, add a script and call it; do not copy the file list into YAML.

The Arch and Alpine packages are built inside their own containers in the
workflow: `actions/checkout` uses Node, which does not run on musl, so the
Alpine job runs `docker run ... alpine:3.24` from the Ubuntu runner. Both
container jobs create a non-root builder because `makepkg` and `abuild`
refuse to run as root.

### 15. Uninstall must not leave the caches it generated

`install.sh --uninstall` used to remove the files and then call
`gtk-update-icon-cache` and `update-desktop-database`. With no icon or desktop
entry left, those tools created an empty `icon-theme.cache` and
`mimeinfo.cache`, so the prefix was not empty. The script now refreshes a
cache only while another picture or desktop entry is present, deletes the
empty cache otherwise, and removes the empty folders bottom-up. Test the
uninstall with a fresh `PREFIX` and require no remaining file.

### 16. `apk` names the target of a link in its answer

`apk info --who-owns /bin/ls` answers:

```text
/bin/ls symlink target is owned by busybox-1.37.0-r31
```

A parser that splits at ` is owned by ` keeps `/bin/ls symlink target` as the
path. `ownership.rs` strips the ` symlink target` suffix and has a test for
both the plain and the link form. This matters on Alpine, where most of
`/bin` and `/usr/bin` are links to BusyBox.

### 17. `SHA256SUMS` covers this run, not the folder

`build-all.sh` used to write sums for every file matching the artifact
globs. A package left in `dist/` by an older version was silently signed and
could be uploaded with the new release. The script now sums the paths the
builders returned for this run, and skips the staged directory. Always build
into an empty directory anyway.

### 18. Alpine: `abuild -r` rejects its own signature

`abuild -r` builds the package and then a local repository index. The package
is signed with the key made by `abuild-keygen`, but until that public key is
installed in `/etc/apk/keys` the index step fails:

```text
ERROR: vanish-buster-0.1.0-r0.apk: UNTRUSTED signature
```

Dropping `-r` is not enough: the default command `all` also ends with
`update_abuildrepo_index()`. The builder therefore runs the parts explicitly
and stops at `rootpkg`:

```sh
SRCDEST="$work" REPODEST="$work/packages" abuild -F \
    validate builddeps clean fetch unpack prepare mkusers build check rootpkg
```

The caller installs the makedepends first (`alpine-sdk`, `cargo`, `cmake`,
`ninja`, `libx11-dev`, `vulkan-headers`); the release workflow does this in
the container. Installing the package on another machine needs either the
signer's public key in `/etc/apk/keys` or `apk add --allow-untrusted`.

### 19. AppStream metadata must validate

`appstreamcli validate --no-net assets/vanishbuster.metainfo.xml` reported a
missing `metadata_license` and a localized `<keywords xml:lang="ar">` tag that
the specification does not allow. The file now carries
`<metadata_license>MIT</metadata_license>`, a homepage URL and a developer
name, and keeps only one keywords block. The two remaining warnings are the
non-reverse-DNS component id (the desktop file is `vanishbuster.desktop`) and
the missing developer id; they do not block a package. Run the validator
before a release if the metainfo file changes.

### 20. RPM: an empty `-debugsource` subpackage

On openSUSE and Fedora, `rpmbuild` adds `%debug_package` automatically.
Cargo already strips the binaries and produces no debug information, so the
build writes an empty
`vanish-buster-debugsource-<version>-1.x86_64.rpm` next to the real package.
`build-rpm.sh` copies every `*.rpm` from the build root, so a release would
carry an empty package and its checksum.

Fix: `%define debug_package %{nil}` at the top of
`packaging/vanish-buster.spec`. The build then writes only
`vanish-buster-<version>-1.x86_64.rpm`. Build the RPM on the distribution that
will ship it: Ubuntu's `rpmbuild` and openSUSE's do not use the same default
macros.

### 21. Snap: `core24` uses `platforms`, not `architectures`

Snapcraft 9 rejects the old key with:

```text
Bad snapcraft.yaml content:
- 'architectures' key is not supported for base 'core24'. Use 'platforms' key instead.
```

`packaging/snap/snapcraft.yaml` therefore says:

```yaml
platforms:
  amd64:
```

The old `architectures: [amd64]` list is only for bases before `core24`.

### 22. Snapcraft builds `core24` only on Ubuntu 24.04

On Fedora, `snapcraft pack --destructive-mode` stops with:

```text
Ubuntu 24.04 builds cannot be performed on this Fedora 44 system.
Detailed information: Builds must be performed on a specific system to ensure
that the final artifact's binaries are compatible with the intended execution
environment.
Recommended resolution: Run a managed build, or run on a compatible host.
```

`build-snap.sh` keeps the direct build for Ubuntu 24.04 and retries without
`--destructive-mode` only for this error. Snapcraft then creates an Ubuntu
24.04 container through LXD. A non-Ubuntu build host therefore needs
`snap install lxd` and `lxd init --auto`.

If the container gets an IPv6 address but no IPv4 address and snapcraft stops
with `Timed out waiting for networking to be ready.`, firewalld is dropping
DHCP on the LXD bridge. Put the bridge in the trusted zone and retry:

```sh
firewall-cmd --zone=trusted --add-interface=lxdbr0 --permanent
firewall-cmd --reload
```

The snap itself is unaffected; this only fixes the build host. The release
workflow pins the job that builds the snap to `ubuntu-24.04` for the same
reason.

### 23. Keep the version in one place per file

A release touches all of these; a stale one produces a package whose name and
contents disagree:

- `Cargo.toml` (workspace version), `gui/Cargo.toml`;
- `packaging/PKGBUILD` (`pkgver`), `packaging/APKBUILD` (`pkgver`),
  `packaging/vanish-buster.spec` (`Version`);
- `assets/vanishbuster.metainfo.xml` (release entry);
- the version passed to `build-all.sh` and the artifact names in the release
  workflow and `README.md`.

The repository URL `https://github.com/vanish-buster/vanish-buster` is a
placeholder until the real owner creates the repository. It appears in the
PKGBUILD, the APKBUILD, the RPM spec, the Debian control file, the metainfo,
the README and the release workflow; change all of them together, or the
source URL of a package will point at a repository that does not exist.

### 24. One RPM cannot serve Fedora and openSUSE

The spec reads `%if 0%{?suse_version}` to require `libX11-6` and recommend
`libvulkan1` on SUSE, and `libX11`/`vulkan-loader` elsewhere. An RPM built on
Ubuntu leaves `%{?suse_version}` undefined, so it carries the Fedora names;
`zypper` on openSUSE then cannot satisfy `libX11` and refuses the install.

Fix: build the RPM on the distribution that will install it. The release
workflow has a matrix job that runs `build-rpm.sh` in a Fedora container and
in an openSUSE container. The openSUSE file is renamed to
`vanish-buster-<version>-1.suse.x86_64.rpm`; the Fedora file keeps the
`.fc<release>` tag that rpmbuild adds. Both package the same staged binaries,
but their dependency metadata is correct for their own distribution.

### 25. A checksum file must not hash itself

The publish job used to run:

```sh
find . -maxdepth 1 -type f -printf '%f\n' | sort | xargs sha256sum > SHA256SUMS
```

The redirection creates `SHA256SUMS` before `find` runs, so `find` lists it,
`sha256sum` reads an empty file, and the published file contains a checksum
of the empty file instead of its own contents.

Fix: exclude the output and the staged-tree archive:

```sh
rm -f SHA256SUMS stage.tar.gz
find . -maxdepth 1 -type f ! -name SHA256SUMS -printf '%f\n' | sort |
  xargs -r sha256sum > SHA256SUMS
```

Check a release with `cd dist && sha256sum -c SHA256SUMS` in a clean copy.

## Verify a package before deleting the test system

Build, then inspect the file list, install, run the CLI and the GUI selftest,
and remove a small package through the real package manager. Keep the evidence
outside the virtual machine.

```sh
# Debian
dpkg-deb -I vanish-buster_<version>_amd64.deb
dpkg-deb -c vanish-buster_<version>_amd64.deb
sudo apt install ./vanish-buster_<version>_amd64.deb
vanish-buster --version
vanish-buster backends --json
DISPLAY=:0 vanish-buster-gui --selftest
vanish-buster remove cowsay --yes          # after installing cowsay
sudo apt remove vanish-buster

# RPM (run on the distribution that built it)
rpm -qpi vanish-buster-<version>-1.*.x86_64.rpm
rpm -qpl vanish-buster-<version>-1.*.x86_64.rpm
sudo dnf install ./vanish-buster-<version>-1.fc44.x86_64.rpm      # Fedora
sudo zypper install ./vanish-buster-<version>-1.suse.x86_64.rpm  # openSUSE
vanish-buster backends --json
DISPLAY=:0 vanish-buster-gui --selftest

# Arch
pacman -Qlp vanish-buster-<version>-1-x86_64.pkg.tar.zst
sudo pacman -U --noconfirm vanish-buster-<version>-1-x86_64.pkg.tar.zst
vanish-buster backends --json
DISPLAY=:0 vanish-buster-gui --selftest
sudo pacman -R --noconfirm vanish-buster

# Alpine
apk manifest --allow-untrusted vanish-buster-<version>-r0.apk
sudo apk add --allow-untrusted ./vanish-buster-<version>-r0.apk
vanish-buster backends --json
DISPLAY=:0 vanish-buster-gui --selftest
sudo apk del vanish-buster

# Snap
unsquashfs -l vanish-buster_<version>_amd64.snap | head
sudo snap install --classic --dangerous ./vanish-buster_<version>_amd64.snap
snap run vanish-buster --version
sudo snap remove vanish-buster

# AppImage
./VanishBuster-<version>-x86_64.AppImage --appimage-extract
APPIMAGE_EXTRACT_AND_RUN=1 ./VanishBuster-<version>-x86_64.AppImage --cli --version
APPIMAGE_EXTRACT_AND_RUN=1 ./VanishBuster-<version>-x86_64.AppImage --selftest

# Tarball
tar tzf vanish-buster-<version>-x86_64-linux.tar.gz | head
tar xzf vanish-buster-<version>-x86_64-linux.tar.gz
PREFIX="$PWD/prefix" ./vanish-buster-<version>-x86_64-linux/install.sh
PREFIX="$PWD/prefix" ./vanish-buster-<version>-x86_64-linux/install.sh --uninstall
```

The GUI selftest needs a real X display and a Vulkan driver; run it inside the
desktop session, not over a bare SSH connection. Alpine's `xvfb` package ships
only `Xvfb` (no `xvfb-run`), so start it yourself and point `DISPLAY` at it:

```sh
Xvfb :99 -screen 0 1280x800x24 -nolisten tcp &
DISPLAY=:99 vanish-buster-gui --selftest
```

## Release checklist

1. Bump the version everywhere listed in problem 23.
2. `cargo fmt --all -- --check`.
3. `cargo check --workspace --all-targets`.
4. `cargo test --workspace --all-targets`.
5. Build into an empty directory: `rm -rf dist && packaging/build-all.sh <version> dist`.
6. Inspect every archive: no `target/`, `.git/`, `comparison/`, `.opencode/` or
   `opencode.json`; both binaries, desktop entry, metainfo and six icon sizes.
7. Build the Arch package with `build-arch.sh` on Arch and run `check()`.
8. Build the Alpine package with `build-alpine.sh` on Alpine; add the builder
   to the `abuild` group and keep `ninja` in `makedepends`.
9. Build the RPM on Fedora and on openSUSE and install each on its own
   distribution; the release must carry both files.
10. Build the snap on Ubuntu 24.04 or with LXD; test
    `snap install --classic --dangerous`, the exported desktop entry, one real
    removal and `snap remove`.
11. Build the AppImage and run it with `APPIMAGE_EXTRACT_AND_RUN=1`.
12. Run the GUI selftest and one real removal per distribution.
13. Write `SHA256SUMS` for the exact files that will be attached.
14. Tag `v<version>` and let the release workflow build from the tag; do not
    publish artifacts built from a dirty tree.
15. Attach the tarball, deb, both RPMs, Arch package, apk, snap, AppImage and
    `SHA256SUMS` to the release.
16. In a clean copy of the downloaded files, run `sha256sum -c SHA256SUMS`.

## Evidence log

| Date | System | What was verified |
|---|---|---|
| 2026-11-19 | Debian host | `build-all.sh` produced tarball, deb and AppImage; AppImage reported `vanish-buster 0.1.0` and the APT backend; `clean --json --dry-run` was valid JSON; `history --json` now prints `[]` on an empty history. |
| 2026-11-19 | Arch VM, rustc 1.100.0, pacman | Rebuilt the `PKGBUILD` from the final tree with `check()`; `pacman -U` installed it; `backends --json` showed 10 backends; GUI selftest under Xvfb listed 451 rows; `vanish-buster remove cowsay --yes` removed a real package; `pacman -R` left no file. |
| 2026-11-19 | Alpine 3.24.4, abuild 3.17.0 | `build-alpine.sh` built the `.apk` with the test suite; `apk add --allow-untrusted` installed it; `--version`, `backends --json` (10 backends), and the GUI selftest under Xvfb passed; `vanish-buster remove nano --yes` removed a real package; `apk del vanish-buster` left no file. |
| 2026-11-19 | openSUSE Leap 16.1, rpmbuild | `build-rpm.sh` built the RPM on openSUSE; `zypper install` installed it; `backends --json` showed 10 backends; GUI selftest under Xvfb listed 1795 rows; `vanish-buster remove cowsay --yes` removed a real package; `zypper remove vanish-buster` left no file. After `%define debug_package %{nil}`, only the main RPM is written. |
| 2026-11-19 | Fedora 44 KDE, rpmbuild | `build-rpm.sh` wrote the `.fc44` RPM; `dnf install` installed it; `backends --json` showed 10 backends; GUI selftest under Xvfb listed 2296 rows; `vanish-buster remove cowsay --yes` removed a real package; `dnf remove vanish-buster` left no file. The same AppImage also passed `--cli --version`, `backends --json` and the GUI selftest on this system. |
| 2026-11-19 | Fedora 44 KDE, snapcraft 9.2.1 | `build-snap.sh` fell back to an LXD-managed Ubuntu 24.04 build; `snap install --classic --dangerous` installed it; CLI and 10 backends; GUI selftest under Xvfb (2293 rows); the exported desktop entry runs `/var/lib/snapd/snap/bin/vanish-buster.vanish-buster-gui`; `vanish-buster remove cowsay --yes` removed a real package; `snap remove` left no file. |
| 2026-11-19 | Fedora 44 KDE, tarball | Extracted `vanish-buster-0.1.0-x86_64-linux.tar.gz`; `PREFIX=... install.sh`; `--version` and 10 backends; GUI selftest under Xvfb; `install.sh --uninstall` left zero entries. |
| 2026-11-19 | Debian host | Icon tests were made hermetic; `cargo test -p vanish-buster-gui --all-targets` passed 16 tests. |

The release workflow has not run on GitHub from this environment: there is no
remote yet. Every builder it calls was run on the distributions above; the two
RPM jobs use the same `build-rpm.sh` that was tested on Fedora 44 and
openSUSE Leap 16.1.
