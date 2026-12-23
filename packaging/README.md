# Packaging VanishBuster

Every format installs the same files: the two binaries, the desktop entry, the
AppStream description, the documentation, the bundled fonts and the icons of
six sizes. The tarball, deb, both RPMs, snap and AppImage take the tree made
once by [`stage.sh`](stage.sh); the Arch and Alpine builders rebuild from the
source tree through their `PKGBUILD` and `APKBUILD`. Either way, a file that
appears in the tarball appears in the deb, the rpm, the Arch package, the
Alpine package, the snap and the AppImage too.

## Build everything this machine can build

```sh
cargo build --workspace --release --locked
packaging/build-all.sh 1.0.1
```

The output is written to `dist/`. A format whose tool is missing is reported
and skipped; the others are still built. The scripts never call `sudo`.

| Format | Tool | Script |
|---|---|---|
| tarball + `install.sh` | `tar` | `build-tarball.sh` |
| Debian `.deb` | `dpkg-deb` | `build-deb.sh` |
| RPM (Fedora, RHEL, openSUSE) | `rpmbuild` | `build-rpm.sh` |
| Arch package | `makepkg` | `build-arch.sh` |
| Alpine `.apk` | `abuild` | `build-alpine.sh` |
| Snap | `snapcraft` | `build-snap.sh` |
| AppImage | `appimagetool` | `build-appimage.sh` |

## Debian and Ubuntu

```sh
sudo apt install dpkg-dev
packaging/build-deb.sh 1.0.1 dist/vanish-buster-1.0.1-x86_64-linux dist/
sudo apt install ./dist/vanish-buster_1.0.1_amd64.deb
```

The package requires the glibc version its binaries need (2.39 for the
release built on Ubuntu 24.04) and `libX11`; it recommends
`libvulkan1` and `pkexec` (the system dialog) and suggests `sudo`. The Vulkan
loader is opened at run time, so a machine without it still installs the
program; the default window falls back to OpenGL automatically, and reports
what is missing only when both renderers fail.

## Fedora, RHEL and openSUSE

```sh
# Fedora / RHEL
sudo dnf install rpm-build
# openSUSE
sudo zypper install rpm-build

packaging/build-rpm.sh 1.0.1 dist/vanish-buster-1.0.1-x86_64-linux dist/
```

The spec [`vanish-buster.spec`](vanish-buster.spec) reads the staged `bin/`
and `share/` folders from the tarball. It chooses the SUSE names of the X11
and Vulkan packages with `%{?suse_version}`: on Fedora and RHEL it requires
`libX11` and recommends `vulkan-loader`; on openSUSE it requires `libX11-6`
and recommends `libvulkan1`. Run `build-rpm.sh` on the distribution whose
package names the result should carry. A Fedora build produces
`vanish-buster-1.0.1-1.fcXX.x86_64.rpm`; openSUSE produces
`vanish-buster-1.0.1-1.x86_64.rpm`, which the release publishes as
`vanish-buster-1.0.1-1.x86_64.opensuse.rpm`. The release workflow builds the
Fedora/RHEL-compatible RPM on the Ubuntu runner (where `%{?dist}` is empty and
the asset is named `vanish-buster-1.0.1-1.x86_64.rpm`), and a second job
builds the openSUSE RPM inside openSUSE Leap, so both dependency sets are
exercised and the openSUSE asset carries the openSUSE names.

For an OBS package, upload the spec and the staged source tarball; the service
files of OBS are not needed when the tarball is attached directly.

## Arch Linux and Manjaro

Run this on Arch, as a normal user:

```sh
sudo pacman -S --needed base-devel rust cmake libx11 vulkan-headers
packaging/build-arch.sh 1.0.1
sudo pacman -U dist/vanish-buster-1.0.1-1-x86_64.pkg.tar.zst
```

[`PKGBUILD`](PKGBUILD) builds from the `v<version>` archive of the repository.
Before publishing it to the AUR, replace `sha256sums=('SKIP')` with the hash
that `updpkgsums` writes. `build-arch.sh` makes a tarball of the working tree
and fills the hash itself, so a release can be tested before it is pushed.

## Alpine Linux

```sh
sudo apk add alpine-sdk cargo cmake gcc musl-dev libx11-dev vulkan-headers
sudo addgroup "$(id -un)" abuild   # once; start a new session afterwards
abuild-keygen -a -i -n
packaging/build-alpine.sh 1.0.1
sudo apk add --allow-untrusted dist/vanish-buster-1.0.1-r0.apk
```

[`APKBUILD`](APKBUILD) builds natively against musl. The GUI works on Alpine;
the engine has no glibc-specific code. The build script writes the checksum of
its tarball with the source file name, so `abuild` accepts it; the `SKIP` in
the template is only a placeholder for a manual build. `abuild` also requires
the builder to be in the `abuild` group, so the script stops with a clear
message when the group is missing from the session.

## Snap

The snap is **classic**. A strictly confined snap cannot reach the package
manager of the host or the polkit socket, so confinement would break every
removal the program offers. Classic snaps are installed with `--classic` and
are not accepted by the store without a manual review.

```sh
sudo snap install snapcraft --classic
packaging/build-snap.sh 1.0.1 dist/vanish-buster-1.0.1-x86_64-linux dist/
sudo snap install --classic --dangerous dist/vanish-buster_1.0.1_amd64.snap
```

The builder copies the staged tree into a temporary project, so snapcraft
never packs `target/` or the files of the working tree. [`snapcraft.yaml`](snap/snapcraft.yaml)
packs the prebuilt tree with the `dump` plugin; the binaries are built by
Cargo before the snap is made.

## AppImage

```sh
packaging/build-appimage.sh 1.0.1 dist/vanish-buster-1.0.1-x86_64-linux dist/
./dist/VanishBuster-1.0.1-x86_64.AppImage
./dist/VanishBuster-1.0.1-x86_64.AppImage --cli backends
```

`appimagetool` is used if it is in `PATH` or if `APPIMAGETOOL` names it. The
AppImage does not bundle X11 or the Vulkan loader: both are system libraries
of every desktop that can show the window, and bundling X11 is known to break
the input methods of the host.

## Release checklist

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets --locked`
3. `cargo test --workspace --all-targets --locked`
4. `packaging/build-all.sh <version>` on a machine with all the tools.
5. Check that the staged tree carries `NOTICE.md`, `THIRD-PARTY-NOTICES.md`
   and `licenses/`, and that the deb's `copyright` is not empty.
6. Install each package in its distribution and start the window from the
   desktop session, not over SSH: `pkexec` needs the session bus.
7. Tag `v<version>` and push the tag; the release workflow tests, builds,
   attaches every asset and writes `SHA256SUMS`. Its main job runs on
   Ubuntu 24.04 so the published binaries keep the glibc 2.39 floor, and
   its cache key names that image so a newer runner's binaries are never
   reused.

The builders other than Arch and Alpine take the tree from `stage.sh`; the
Arch and Alpine recipes install the same files from the source tree. A legal
file is therefore present in the tarball, the deb, both RPMs, the Arch
package, the Alpine package, the snap and the AppImage.

## Known problems and their fixes

- **`install -D` is missing on BusyBox.** `install.sh` uses `mkdir -p` and
  `install`, so the tarball works on Alpine and on minimal containers.
- **AppImage tool looks for `*.appdata.xml`.** The AppImage builder keeps the
  AppStream document under that older name inside the AppDir; the packages
  keep the current `*.metainfo.xml`.
- **The same program in RPM and Snap is not a duplicate.** The two
  installations are independent; the snap and the RPM both appear in the list
  with their own identity and their own removal.
- **Vulkan is loaded at run time.** It is a recommendation, never a hard
  dependency of the packages, so a headless server can install the command
  line without a GPU stack.
- **The RPM spec contains `@VERSION@`.** The release workflow and
  `build-rpm.sh` replace it; a hand build must do the same before `rpmbuild`.
- **Live ISOs carry no repository setup.** The Alpine live ISO starts without
  `/etc/apk/repositories` or `/etc/resolv.conf` and without `libx11`; after
  configuring the network and the release repositories, pass
  `--force-non-repository` as well as `--allow-untrusted` because the live
  root is a tmpfs. `apk add --allow-untrusted` is enough on installed Alpine.
  The Arch live ISO has no synced `core`/`extra` databases, so `pacman -U`
  warns that they are missing, but it still installs from the ISO's `libx11`.
- **A local unsigned RPM needs trust on the command line.** openSUSE accepts
  the file with `zypper install --allow-unsigned-rpm <file>` (or
  `--no-gpg-checks`) and may exit with code 106 even when the package was
  installed; Fedora accepts it with `dnf install <file>`. Leap Micro also
  sets `rpm.install.excludedocs = yes`, so zypper omits the documentation
  directory while `rpm -ivh` installs the complete payload.
- **Packages keep root ownership and 0755 directories.** Every builder sets
  `umask 022`; the tarball records `0/0`, and the deb, RPMs, Arch, Alpine,
  Snap and AppImage trees are owned by `root:root`.
- **The deb declares the glibc bound.** `build-deb.sh` reads the highest
  GLIBC symbol version required by the two binaries and writes it into
  `Depends: libc6 (>= ...)`, so apt refuses an older system instead of
  installing binaries that cannot start. The release workflow builds on
  Ubuntu 24.04, giving the published deb a 2.39 floor.
- **Arch and Alpine separate licences from documentation.** Those packages
  put `README.md` under `/usr/share/doc/vanish-buster/` and `LICENSE`,
  `NOTICE.md`, `THIRD-PARTY-NOTICES.md` and `licenses/` under
  `/usr/share/licenses/vanish-buster/`; the RPM, deb, snap and tarball keep
  all of them under the documentation directory.
- **A multi-app Snap namespaces its commands.** `snap install --dangerous
  --classic` exposes `/snap/bin/vanish-buster` for the CLI and
  `/snap/bin/vanish-buster.vanish-buster-gui` for the GUI; the desktop entry
  inside the snap already uses that full command.
- **The AppImage needs FUSE or extraction.** Without `/dev/fuse`, run it with
  `APPIMAGE_EXTRACT_AND_RUN=1`.
