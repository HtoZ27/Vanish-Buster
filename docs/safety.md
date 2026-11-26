# Safety model

VanishBuster removes programs, so every destructive path is guarded in the
engine (`vanish-buster-core`) rather than in the window or in the command-line
front end. A script, the terminal picker and the graphical interface all pass
through the same checks; none of them can construct a package that skips them.

The model has four levels:

| Level | Meaning | What happens |
|---|---|---|
| Refused | The package is essential or invalid | The removal stops, even with `--yes` |
| Warned | A library, a driver, a dependency, or the running copy | The removal is allowed after a warning |
| Allowed | An ordinary application | The removal runs after confirmation |
| Re-checked | A home folder chosen in a dialog | The folder is validated again just before it moves |

Nothing is removed on the strength of a name alone: the package is first
resolved to one installed installation, and the package manager is asked what
the transaction would do.

## Package-name validation

Every name that reaches a command is checked by
`safety::validate_package_name`:

- it cannot be empty or longer than 200 characters;
- it cannot start with `-`, which a package manager would read as an option;
- it cannot contain a control character or any of
  `/ \ < > | & ; \` $ NUL " '`.

A space is allowed. An AppImage is named after its file and release files
often carry one. Commands are spawned as argument vectors, never through a
shell, and package managers that accept `--` get it before the names, so a
space stays part of one argument.

Distribution package names come from a local database, but they are validated
too: a compromised or unusual database must not be able to turn a removal into
an option or a path.

## Essential packages

`Protection::Critical` means "the machine cannot work without it". The lists
live in `src/safety.rs` and cover only the base system, not every package that
happens to be installed:

| Backend | Examples of what is protected |
|---|---|
| APT | `dpkg`, `apt`, `libc6`, `systemd`, `sudo`, `polkitd`, `base-files`, the desktop session, the X/Wayland stack, `linux-generic` metapackages, the running and newest kernels |
| RPM (DNF, YUM, Zypper) | `rpm`, `glibc`, `systemd`, `bash`, `coreutils`, `sudo`, `polkit`, the distribution release package, every kernel family and the boot chain (`grub2*`, `shim*`, `dracut*`, `efibootmgr`, `systemd-boot`) |
| Pacman | `pacman`, `glibc`, `systemd`, `bash`, `sudo`, `linux`, `linux-firmware`, the compiler toolchain, every `linux*`, `mkinitcpio*` and `systemd*` package |
| APK | `apk-tools`, `musl`, `busybox`, `alpine-baselayout`, `alpine-base`, `openrc`, every `linux-*` package |
| Snap | `snapd` and the base runtimes (`core`, `core18`, `core20`, `core22`, `core24`, `bare`, …) |
| AppImage / manual | No name is essential; the running copy of the program is refused |

The check is by package name, with the architecture suffix removed, so
`libc6:amd64` is still `libc6`. The lists are intentionally short. A package
that is merely important to the desktop is not automatically refused; if it is
a library or a driver, the user sees a warning and decides.

Flatpak applications are sandboxed and do not carry the system; no Flatpak
application is marked essential. The runtimes they need are cleaned by
Flatpak's own `--unused` query, never by name.

`--yes` and the GUI's confirmation skip the *question*, not the rule. The
command line refuses a protected package before it prints a preview, and the
backend pipeline refuses it again if a caller reaches the pipeline directly.

## Kernels

Kernels are the one place where a package name alone is not enough.

- **APT/DPKG.** `kernels.rs` groups `linux-image-*`, `linux-headers-*`,
  `linux-modules-*` and `linux-modules-extra-*` by version and flavour
  (`6.14.0-37-generic`). The running kernel and the newest kernel of every
  flavour are protected; an older one is a normal package. The metapackages
  (`linux-generic`, `linux-image-generic`, `linux-headers-generic`, and their
  versioned forms) are protected because removing one stops future kernel
  updates.
- **RPM.** The whole `kernel*` family is protected, including `kernel-core`,
  `kernel-modules-*`, `kernel-default`, `kernel-rt` and `kernel-firmware`.
  The boot chain is protected separately.
- **Pacman and APK.** Kernel packages are protected by prefix. There is no
  old-kernel dialog for these backends.

The old-kernel dialog is a separate maintenance feature, not a side effect of
`clean`:

- it lists one line per kernel (version + flavour), newest first;
- the running kernel and the newest kernel of each flavour are never listed;
- the user chooses how many to keep and can tick or untick individual kernels;
- "all" is never offered as a removal choice, so at least one kernel stays;
- a kernel goes with its image, headers and modules together.

If the program has not seen the kernel list, an unknown kernel name is kept.
`known_kernel` returns `None` and the rule refuses it; a missing answer is
never treated as permission.

## Libraries

`Protection::Library` means "another program may need it". The heuristic is
deliberately narrow:

- the name starts with `lib`, is longer than three characters and is not an
  application such as `libreoffice` or `librewolf`;
- the rest contains a dash or a digit (`libgtk-3-0`, `libc6`);
- packages that ship commands are not libraries (`libnotify-bin`,
  `libinput-bin`, `*-utils`, `*-tools`).

A library is removable after a warning. It is not refused: the user may be
removing the last program that needed it, and the package manager still has
the final word about dependencies.

## Drivers

Linux has no single field that says "driver". Drivers arrive as kernel
modules, Xorg video/input drivers, printer and scanner drivers, and user-space
graphics stacks, and every distribution names them differently. VanishBuster
therefore classifies by **package-name convention**, never by the translated
description (which often says "driver" for a tool that is not one).

A package is a driver when its name matches one of these families:

- `*-dkms`, `kmod-*`, `akmod-*`, `*-kmp-*` (kernel modules), except
  filesystem and packet-filter modules such as `zfs-dkms`, `spl-dkms`,
  `openafs-modules-dkms` and `xtables-addons-dkms`;
- `xserver-xorg-video-*`, `xserver-xorg-input-*`, `xorg-x11-drv-*`,
  `xf86-video-*`, `xf86-input-*`;
- `printer-driver-*`, `scanner-driver-*`, vendor printer/scanner stacks
  (`hplip`, `sane-airscan`, `epson-inkjet-printer-*`, `brscan*`, …);
- video acceleration: `*-va-driver`, `*-vdpau-driver`, `*-vulkan-drivers`,
  `*-vaapi-driver`, `*-dri`, `mesa-dri`, `intel-media-driver`, `amdvlk`,
  `libvdpau-va-gl`;
- names ending in `-driver`/`-drivers` whose prefix names hardware
  (`nvidia-driver-*`, `alsa-*-driver`, `wifi-driver`, …). A database or a
  browser backend called a "driver" does not pass: the prefix must contain a
  hardware word;
- backend-specific names: NVIDIA branches on Arch (`nvidia`, `nvidia-lts`,
  `nvidia-open`, `nvidia-390xx`), `broadcom-wl`, `mesa` on Arch, the Mesa
  Vulkan/DRI/VA/VDPAU packages on Alpine, and the NVIDIA module packages on
  APT and RPM.

Firmware is **not** a driver. It is data the driver loads, and removing it can
leave the hardware without a working driver. Kernel images and kernel module
collections are not drivers either: they carry every module, not one device.
A Flatpak, Snap, AppImage or manual program carries no driver of the machine;
the drivers live in the host, not inside the sandbox.

The result is a `Driver` kind and a warning, never a refusal. A hardware driver
that the user no longer needs (an old GPU, a printer that is gone) can be
removed.

## Warnings

`safety::removal_warning` produces the sentence shown before a removal:

- a driver: "'name' is a driver";
- a library: "'name' is a shared library";
- a dependency: "'name' was installed as a dependency";
- the running copy of an AppImage: a `Protection::Other` reason.

The confirmation card names every selected program, the exact commands, the
packages the transaction takes with them, the optional unused dependencies and
the home folders that will move to the Trash. When the package manager cannot
name the whole transaction in advance (Snap, YUM, APK, DNF without a stored
transaction), the card says so instead of claiming that nothing else changes.

## Home data and the Trash

A package manager removes the files it owns. The settings, data and cache a
program writes in the home belong to no package, so `apt purge` does not touch
`~/.config`. VanishBuster handles them separately, and only when the user asks
for a purge.

`leftovers::user_data_dirs` looks for a folder named after the program under:

- `~/.config`, `~/.local/share`, `~/.local/state`, `~/.cache`;
- `~/.var/app/<id>` for a Flatpak and `~/snap/<name>` for a Snap;
- `~/.mozilla` and `~/.thunderbird` for the browser profiles that live there.

A folder is returned only when it exists and is a real directory, not a
symbolic link. Nothing is guessed from a shared name.

Just before the move, `check_user_data` refuses when:

- the application is still running (the message names the process and its
  PID; an AppImage is matched by its command line, because it runs from a
  temporary mount);
- the folder is a mount point of another filesystem, according to
  `/proc/self/mountinfo` (a bind mount keeps the device number of its parent,
  so a device comparison alone is not enough);
- the folder is outside the home of the user.

The chosen folders are moved to the freedesktop Trash, never deleted with
`rm -rf`. `trash.rs` asks `gio` first and falls back to writing the
`.trashinfo` entry of the specification. The file manager can restore a
mistake.

Flatpak `--purge` does **not** pass `--delete-data` to `flatpak uninstall`. A
system Flatpak removed as root would look for the data in the home of root,
not in the home of the user who asked. The engine moves `~/.var/app/<id>`
itself, after the application is gone.

Snap is the exception: `snap remove` already removes all revisions and the
data of the snap. The backend reports `handles_home_data() == true`, so the
engine does not move `~/snap/<name>` a second time.

## Clean orphans

The orphan scanner is a file-only view of the home. It is separate from the
package-manager cleanup (`clean`), and the two have separate buttons and
dialogs.

### Roots

`orphans::roots` scans the XDG directories:

- `$XDG_CONFIG_HOME` (or `~/.config`);
- `$XDG_DATA_HOME` (or `~/.local/share`);
- `$XDG_CACHE_HOME` (or `~/.cache`);
- `~/.var/app`, the private home of Flatpak applications;
- `~/snap`, the data of snaps.

Only direct children are considered. Hidden names, files, symbolic links and
mount points are skipped.

### Ownership

A folder is offered only when **no installed application claims its name**.
`Installed` is the union of:

- every package name from every backend, including the names of the packages
  that are installed but filtered out of the current view;
- the Flatpak installations (`flatpak list --app`) and the snap files under
  `/var/lib/snapd/snaps` (the files are the ground truth when the `snap`
  command is missing or fails);
- every live desktop entry, including hidden entries whose program still
  exists;
- the programs on `PATH` and in the usual binary folders;
- the portable applications the user keeps in the home (AppImages and local
  program folders).

A folder whose name is shared by several applications is never offered:
`shared_name` holds the desktop, toolkit, font, browser and Electron names
that are not one program's folder. Vendor umbrellas such as `Microsoft`,
`BraveSoftware` and `JetBrains` keep their unbounded prefix protection, so a
folder of the vendor is not offered while any of its applications is
installed. Other names match at a word boundary (`-`, `_`, `.`) and only from
four characters, so `code` does not hide `codeblocks`, while
`libreoffice-writer` protects `libreoffice`.

### The `?` mark

A proven leftover is ticked by default. Three kinds of folder are shown but
left unticked, with the reason written beside the row:

| Mark | Reason | Why it is uncertain |
|---|---|---|
| `?` | Flatpak sandbox | the private home of a Flatpak that is not installed may still hold saves or sign-ins |
| `?` | Snap data | the data of a snap may still hold saves or sign-ins |
| `?` | Cache only | a cache folder with no configuration or data folder of the same name can be a work folder of another program |

The user can still tick a `?` row. The warning is information, not a lock.
"Select all" ticks every row, including the `?` rows; "Deselect all" clears
every row. The dialog states exactly what it will move and lets the user keep
anything by leaving it unticked.

### Re-validation

The list the user sees is not trusted at execution time. Just before each
move, `still_leftover` checks again:

- the path is still directly inside one of the scanned roots;
- the path is still a real directory, not a link that replaced it;
- the canonical parent is still the scanned root;
- no installed application claims the name now;
- no filesystem is mounted there now.

A folder that fails any check is refused and reported; nothing is removed
"because it was on the list". The scan itself is repeated when the dialog is
opened; an application installed while the dialog is open protects its folder.

## Privilege

There is no privilege bypass.

- The command line uses `sudo` when a command needs root. `sudo` keeps the
  terminal and asks for the password there.
- The graphical interface uses `pkexec`, because a window has no terminal
  where `sudo` could ask. `pkexec` shows the system authentication dialog and
  sanitizes the environment, so the session variables a system Flatpak needs
  (`XDG_RUNTIME_DIR`, the session bus) are forwarded explicitly.
- If neither tool exists, the command fails with a clear message. It is never
  run unprivileged in the hope that it works.
- A user-scope Flatpak is removed without root. A system-scope Flatpak is
  removed with the privilege of the system installation. A missing or unknown
  scope is refused; it is never guessed as `system`.

Commands that change the system run with a 30-minute deadline. A tool that
waits for a lock, a mirror or a question it cannot ask is stopped instead of
leaving the window busy for ever. The GUI wraps each such command in a
`Removal` marker so the exit guard knows a package database is being changed
and waits instead of cutting it in half.

## Failure behaviour

The program prefers to refuse over to guess:

- an ambiguous name (two backends, two versions, two architectures) is
  refused with the exact identifiers that work;
- a preview that the tool cannot produce marks the transaction incomplete,
  not empty;
- a cleanup whose list changed between the question and the answer is
  refused;
- YUM is not asked to autoremove blind, because it cannot show the list
  first;
- APK is checked after the removal with `apk info -e`, because `apk del` can
  exit 0 while keeping a package that another package needs;
- a failed backend is reported as a warning, not hidden as an empty list.

## Limits

VanishBuster is an uninstaller, not a sandbox or an antivirus. It does not:

- scan for malware or verify upstream signatures beyond what the package
  manager verifies;
- edit a package database directly;
- remove files owned by a distribution package behind the package manager;
- offer a general "delete everything in the home" button;
- replace a backup. The Trash protects a mistaken purge of user data, but a
  package-manager removal is not rolled back automatically.
