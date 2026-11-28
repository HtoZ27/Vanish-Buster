# Backends

A backend is the adapter between VanishBuster and one package ecosystem. It
reads the installed packages, describes what a removal would do, and produces
the commands that really remove them. The engine never edits a package
database by itself.

Backends live in `src/backends/` and are registered in `src/backends/mod.rs`.

## The contract

```rust
pub trait Backend: Send {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn available(&self) -> bool;
    fn list(&self) -> Result<Vec<Package>, String>;

    fn remove_cmds(&self, pkg: &Package, opts: RemoveOpts) -> Vec<Cmd>;
    fn removal_cmds(&self, packages: &[Package], opts: RemoveOpts)
        -> Result<Vec<Cmd>, String>;

    fn removal_preview(&self, packages: &[Package], opts: RemoveOpts)
        -> Result<RemovalPreview, String>;

    fn cleanup_plan(&self) -> Result<CleanupPlan, String>;
    fn cleanup_cmds_for(&self, packages: &[String]) -> Vec<Cmd>;
    fn cleanup_actions(&self, packages: &[String]) -> Vec<Cmd>;

    fn supports_purge(&self) -> bool;
    fn purge_scope(&self) -> PurgeScope;
    fn handles_home_data(&self) -> bool;
    fn supports_clean_deps(&self) -> bool;
    fn verify_removal(&self, packages: &[Package]) -> Result<(), String>;
}
```

`Backend: Send` lets the GUI load packages in a worker thread.

The two removal methods have different jobs:

- `remove_cmds` describes one package. The default preview and the file-based
  backends use it.
- `removal_cmds` produces the real transaction for a selection. A package
  manager that takes several names at once overrides it, so five selected
  packages become one command, not five.

The pipeline in `backends/mod.rs` is the only public way to run a removal:

1. `check_removal` validates every name and refuses critical packages.
2. It asks the backend for the commands.
3. If the user requested a purge, it checks that no selected program is
   running, that no data folder is a mount point, and that every folder is
   under the home.
4. It appends `Cmd::to_trash` for the home folders the backend leaves behind.
5. It runs the commands without a shell and with a 30-minute deadline.
6. It calls `verify_removal`, which catches tools that exit 0 while refusing.

`--yes` skips the question, never the checks.

## Preview data

`RemovalPreview` has four kinds of information:

- `commands` — the exact command lines that would run;
- `affected` — packages this transaction takes because other programs depend on
  the chosen one, or because the tool needs them;
- `cleanup` — unused dependencies that become removable because of this
  removal, shown as an optional consequence, not as a dependency of the choice;
- `paths` — home folders that will move to the Trash;
- `complete` — false when the tool cannot name the whole transaction before it
  runs. The confirmation then says so instead of claiming that nothing else
  changes.

`CleanupPlan` is the equivalent for the CLI `clean` command: the commands, the
packages they take, and whether the list is complete. A cleanup that cannot be
shown is refused rather than run blind.

## Registry and order

| Id | Label | Tool |
|---|---|---|
| `apt` | APT / DPKG | `apt-get`, `dpkg-query` |
| `dnf` | DNF (Fedora / RHEL / Rocky) | `dnf`, `rpm` |
| `yum` | YUM (RHEL / CentOS legacy) | `yum`, `rpm` |
| `pacman` | Pacman (Arch / Manjaro) | `pacman` (or an AUR helper as a read-only front end) |
| `zypper` | Zypper (openSUSE / SLES) | `zypper`, `rpm` |
| `apk` | APK (Alpine) | `apk` |
| `flatpak` | Flatpak | `flatpak` |
| `snap` | Snap | `snap` |
| `appimage` | AppImage | file system |
| `manual` | Source / manual | file system |

Every backend has a stable id. The id is used by `--backend`, by the history,
by the GUI source filter and by the JSON output.

### RPM frontends

Fedora ships a `yum` command that is only another name for DNF, and openSUSE
can have DNF installed beside Zypper. Listing every RPM package once per
command would duplicate the whole list. `backends/rpmdb.rs` reads
`/etc/os-release` and the resolved binaries to select the **native frontend**
for the distribution:

- openSUSE family: Zypper, then DNF, then YUM;
- Fedora / RHEL family: DNF, then YUM, then Zypper;
- unknown family: DNF, then Zypper, then YUM.

Only that frontend is `available()`; the others report "not found", even when
their binary exists. This is what keeps a Fedora RPM from appearing twice.

## Inventory

| Backend | How packages are listed | Dependency flag |
|---|---|---|
| APT | `dpkg-query` with status, name, version, size, origin, description | `apt-mark showmanual` |
| DNF / YUM | one offline `rpm -qa` query | `dnf repoquery --userinstalled` / `yum` equivalent |
| Zypper | one offline `rpm -qa` query | `zypper pa --userinstalled` |
| Pacman | `pacman -Q`, plus `-Qe` for explicit packages | explicit set |
| APK | `apk info -v`, plus `/etc/apk/world` | world file |
| Flatpak | `flatpak list --app` with application, version, description, origin, installation and size | applications are never marked auto |
| Snap | `snap list` | never marked auto |
| AppImage | app files in the usual folders and desktop entries that launch them | never marked auto |
| Manual | desktop entries, local program folders and `/opt` applications that no package owns | never marked auto |

The inventory is read without network access. A package manager that needs a
refresh for a *removal* may still refresh at that point; listing does not.

## Commands by backend

The placeholders below are package identifiers, not shell fragments. Every
command is spawned directly with an argument vector; there is no shell.

| Backend | Removal command | Purge option | Cleanup |
|---|---|---|---|
| APT | `dpkg --remove --force-depends -- <chosen names and the names they provide>` | `--purge` and home data | `apt-get autoremove` list, then the same `dpkg` command with the chosen subset added |
| DNF | `rpm -e --nodeps -- <chosen names>` | no package-manager purge; home data with `--purge` | `dnf repoquery --unneeded`, then `rpm -e --nodeps` with the chosen subset added |
| YUM | same shape with `rpm -e --nodeps` | no package-manager purge; home data with `--purge` | refused: yum cannot show an autoremove list first |
| Pacman | `pacman -Rdd --noconfirm -- <ids>` | `-Rddn` and home data | `pacman -Qdtq`, then `-Rdd` of the chosen subset |
| Zypper | `rpm -e --nodeps -- <chosen names>` | no package-manager purge; home data with `--purge` | `zypper packages --unneeded`, then `remove` of the chosen subset |
| APK | `apk del <names>` | `--purge` and home data | `apk del --simulate` list, then `apk del` of the chosen subset; `clean` finds unused packages by reachability |
| Flatpak | `flatpak uninstall -y --noninteractive --system|--user <ids>` | application data moved to Trash | `flatpak uninstall --unused` per installation scope |
| Snap | `snap remove <names>` | `--purge` only skips the automatic snapshot; revisions and data are removed by snap | none |
| AppImage | `gio trash` / freedesktop Trash for a file in the home, `rm` for a system location; launcher and icons too | home data only | none |
| Manual | Trash for a file in the home, `rm` for a system location; desktop entry too | home data only | none |

The dependency checks are disabled on purpose: a resolver would remove the
applications that depend on the choice, and the user chose only one program.
Those applications stay installed, are named in the confirmation with the
program they need, and may stop working. Essential packages are still
protected before any command is built.

With `--deps`, the unused packages that a backend can name are added to the
same force-removal command: Pacman uses `-Rdds`, DNF and Zypper add the
packages from `repoquery --unneeded` / `packages --unneeded`. APT decides its
scoped dependency set itself (see below). APK runs `apk del --simulate` first:
with `--deps` the solver takes the unused packages, and without it the
difference is added to `/etc/apk/world` so the solver keeps them.

## Per-backend notes

### APT / DPKG

APT is the most careful backend because `apt-get` is willing to remove more
than it was asked to.

The plan is built from simulations:

- `M` — what APT removes for the request itself;
- `W` — what it would remove if automatic cleanup were allowed;
- `B` — what was already unused before this removal.

Only packages in `W - M - B` that APT marks automatic **and** that belong to the
dependency tree of the chosen package are eligible for the optional cleanup.
A second simulation must prove that naming those packages removes exactly them.
A package that another program brought is never taken.

The real command always passes `APT::Get::AutomaticRemove=false` and names only
the chosen packages plus the proven scoped dependencies. A program that depends
on the chosen package is a **dependent**, not a dependency: it is shown in the
"also removed" part of the card, but it is not named as a dependency and is not
presented as part of the cleanup.

`--purge` uses `apt-get purge` and then moves the package's folders in the home
to the Trash. The plan is recomputed before execution; the preview cache is
never used for the commands that actually run.

### DNF / YUM

Both read the same offline RPM inventory. The native frontend decides which of
the two is offered.

DNF 5 can resolve a removal into a stored transaction (`dnf5 remove
--store=DIR`) without root or a real change. VanishBuster parses that stored
transaction for an exact preview. When the installed DNF does not support the
option, the preview is marked incomplete. YUM has no stored-transaction mode,
so its preview is always incomplete.

The removal is one command for the whole selection. `clean_requirements_on_remove`
is the only dependency switch; a dependent that the solver must remove to keep
the system consistent is shown by the preview and by the solver, not by the
cleanup flag.

### Zypper

The inventory is the same RPM database; only the explicit-package query differs.
The preview is a real `zypper remove --dry-run` with `--no-refresh`, so it does
not contact a repository. The removal uses the same flags, adds `--clean-deps`
only with `--deps`, and takes one transaction.

### Pacman

`pacman -Q` provides the inventory. `-Qe` provides the explicit set. AUR helpers
are accepted as a front end for **listing** when pacman is not directly
available, but a removal always uses the package manager itself.

`-R` removes the package, `-n` does not save configuration files, and `-s` also
removes dependencies that nothing needs. The preview uses
`pacman -R --print --print-format %n`, with the same recursive flag but without
`-n`, because configuration files do not change the list of packages.

Pacman refuses to remove a package that another installed program needs; it
does not silently take the dependent. With `-s`, every name in the preview that
is not a chosen name is therefore an unused dependency, and the card labels it
that way.

### APK

`apk info -v` lists the packages and `/etc/apk/world` marks the explicit ones.
`apk del` takes several names in one transaction. `--purge` also removes the
modified configuration files that a plain `del` leaves in `/etc`.

APK exits with status 0 even when it keeps a package because another package
depends on it. `verify_removal` asks `apk info -e` for every chosen name after
the command and reports the packages that are still installed; a silent refusal
is never shown as a success.

`apk del --simulate` prints one `Purging <name>` line for every package of the
transaction, so the confirmation names the chosen packages and the dependencies
the solver would take. With `--deps`, those dependencies go with the removal;
without it, they are added to `/etc/apk/world` first, which tells the solver to
keep them. `clean` uses `apk query --installed` with `reverse-depends` and
`install-if`, and removes only the packages that no wanted package reaches.

### Flatpak

`flatpak list --app` is asked for explicit columns; a fallback table is used on
older versions. The **installation scope** (`system` or `user`) is part of the
package identity:

- `user` is removed by the user, without root;
- `system` is removed with the privilege of the system installation;
- an unknown or missing scope is refused, never guessed.

A system Flatpak removal needs the session bus even under `pkexec` or `sudo`;
`XDG_RUNTIME_DIR` is forwarded.

A selection is removed in one command per scope, then (with `--deps`)
`flatpak uninstall --unused` is run in the same scope. Flatpak decides which
runtimes, extensions and locales are actually unused; VanishBuster does not
reimplement that graph.

`--purge` does not pass `--delete-data`. The engine moves `~/.var/app/<id>` to
the Trash after the application is gone. This is deliberate: a system Flatpak
removed as root would otherwise look for the data in the home of root, not in
the home of the user who asked.

A missing or unknown scope is an error, not a reason to default to `system`.

### Snap

`snap list` gives the name, version, revision, publisher and notes. The size is
read from the `.snap` file of the revision.

`snap remove` removes every named snap, all of its revisions and its data in
one operation. There is therefore no purge checkbox: `--purge` on the command
line only suppresses the automatic snapshot. `handles_home_data()` is true, so
the engine does not move `~/snap/<name>` a second time.

Snap has no dry-run. The command is exact, but what snapd deletes with it
cannot be enumerated without doing it, so the preview is marked incomplete.
Snap has no autoremove or dependency cleanup.

### AppImage

An AppImage is discovered as:

1. a file ending in `.AppImage` in `~/Applications`, `~/AppImages`, `~/apps`,
   `~/bin`, `~/.local/bin`, `~/Desktop`, `/opt`, `/usr/local/bin` or
   `/usr/local/games`; or
2. a desktop entry that launches an AppImage by absolute path.

A file or launcher that a distribution package owns is skipped: it belongs to
that package manager, not to the AppImage backend. When a file scan and a
desktop-entry scan find the same application, one row remains and the launcher
is attached to it.

A file in the home goes to the Trash with its launcher and the launcher's icons.
A file in `/opt` or `/usr/local` is removed with the privilege of its folder.
The desktop database of the folder that held the launcher is refreshed, so the
entry disappears from the menu at once. `~/.local/share/applications` is
refreshed without root; `/usr/share/applications` is not touched when the
launcher was not there.

An AppImage carries no dependency graph and no package-manager purge.

### Manual programs

The manual backend finds programs that no package manager owns:

- a desktop entry whose `Exec` target exists and is not an AppImage, a Flatpak
  or a Snap;
- an executable or application folder in the user's local program folders;
- an application folder in `/opt`.

A path that any package manager owns is excluded with the same ownership query
used by the AppImage backend. Two programs with the same name in two folders
remain two rows; the path tells them apart. A program in the home moves to the
Trash with its launcher; a system-wide program is removed with the privilege of
its folder. The manual backend has no package-manager configuration or
dependency cleanup.

## Identity and duplicate rules

The same program can legitimately appear more than once:

- RPM + Snap: two independent installations;
- Flatpak `system` + Flatpak `user`: two scopes with separate data;
- two AppImages with the same file name in two folders: two files;
- a distribution package + a manual build of the same program: two owners.

They differ in backend, removal identifier, scope or path, so each has its own
row and its own removal. VanishBuster does not merge them, and a cleanup never
offers a folder that any of them still claims.

One transaction is used for a selection only when the package manager supports
several names in one call. Flatpak uses one transaction per installation scope;
AppImage and manual programs are file operations and are handled one item at a
time.

## Adding a backend

1. Implement `Backend` in a new module and add it to `all()` in
   `src/backends/mod.rs`.
2. Read the inventory without network access where possible.
3. Set `auto` from the tool's own explicit-package data, not from a guess.
4. Apply `safety::protection_of` while parsing.
5. Produce commands as argument vectors. Never build a shell string. Put `--`
   before names when the tool supports it.
6. Implement an exact preview when the tool can provide one. If it cannot, set
   `complete = false`; do not invent a list.
7. Implement cleanup only when the tool can name the packages first. A cleanup
   that cannot be shown is refused.
8. Add a backend label to the GUI source list and, if it has an icon, to
   `gui/src/source_icons.rs`.
9. Add tests for the parser, the command shape, protection and cleanup. Test
   the real tool in a distribution container rather than mocking a package
   manager in a unit test.
