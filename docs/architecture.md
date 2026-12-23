# Architecture

VanishBuster is a small Rust workspace with a strict separation between the
engine that knows Linux package ecosystems and the two user interfaces built on
top of it.

```text
vanish-buster (binary) ──► vanish-buster-core (library)
vanish-buster-gui (binary) ──► vanish-buster-core
                           └─► raven (vendored GUI library, FFI)
```

The engine has **no external crate dependencies**. The graphical interface
links the vendored Raven library, but the engine itself stays a plain Rust
library that can be built and tested on a machine with no desktop stack.

## Workspace layout

| Path | Crate | Purpose |
|---|---|---|
| `src/` | `vanish-buster-core` | Package discovery, backends, safety rules, removal, cleanup, history, CLI |
| `src/main.rs` | binary `vanish-buster` | Thin CLI front end |
| `gui/` | `vanish-buster-gui` | Raven interface; links the engine |
| `tests/rules.rs` | integration tests | Cross-module safety and rule tests |
| `vendor/raven/` | vendored | Raven GUI library and its Rust bindings |
| `packaging/` | scripts | Builders for deb, rpm, Arch, Alpine, snap, AppImage, tarball |
| `assets/` | data | Icons, desktop entry, AppStream metadata |

## Core modules

| Module | Responsibility |
|---|---|
| `backends/mod.rs` | `Backend` trait, registry, preview/removal pipeline, home-data commands |
| `backends/*.rs` | One package ecosystem each: apt, dnf, yum, pacman, zypper, apk, flatpak, snap, appimage, manual |
| `backends/rpmdb.rs` | Shared offline RPM inventory and native-frontend detection |
| `pkg.rs` | `Package`, `Protection`, `RemoveOpts`, `GlobalOpts` |
| `safety.rs` | Critical package lists, name validation, library/driver/dependency kind, warnings |
| `errors.rs` | Actionable cause and next step for the common failures of a package manager |
| `lock.rs` | One `flock` shared by the window and the terminal for the whole removal |
| `dependencies.rs` | Three dependency groups, library edges, freed-space numbers and backend gaps |
| `report.rs` | The dependency consequence as one JSON object for `--json` |
| `kernels.rs` | Kernel package parsing, running/newest protection, old-kernel groups |
| `leftovers.rs` | Home data folders of a package, running-process and mount-point checks |
| `orphans.rs` | File-only home leftover scanner and the set of names installed applications own |
| `ownership.rs` | Which package manager owns a path |
| `trash.rs` | freedesktop Trash writer with a `gio` fast path |
| `proc.rs` | `PATH` lookup, privilege elevation, command capture/streaming, removal deadline |
| `cli.rs` | Argument parsing and command dispatch |
| `ui.rs`, `term.rs` | CLI colours, tables, translations, terminal detection |
| `json.rs` | Small JSON writer shared by the CLI |
| `history.rs` | Append-only local removal/cleanup log |
| `disk.rs` | On-disk size for package rows |
| `picker.rs` | Interactive terminal picker |

The important direction of dependency is one-way: `backends` and `safety` never
import the GUI. A caller cannot bypass a safety rule by constructing a package
by hand, because the check lives in the backend pipeline, not in the window.

## Data model

`Package` is the common row every backend produces:

- `name`, `display`, `native_id` — the name the backend knows, the name shown
  to the user, and the exact argument that removes that installation;
- `arch`, `version`, `description`, `size_kb`, `origin`;
- `backend` — the stable backend id;
- `auto` — installed as a dependency rather than explicitly requested;
- `protection` and `protected_reason` — critical, library, or another warning;
- `path` and `meta` — the file of a file-based application, or the Flatpak
  installation scope.

`Package::identity()` combines the backend, name, architecture, removal
identifier, installation scope and path. Two rows with the same identity are the
same installation. Two rows that differ in any of those fields are two
installations: a Flatpak installed for the system and for the user, the same
program from RPM and from Snap, or two files with the same name in two folders.

## Request flow

### Loading the inventory

1. The front end calls `backends::detected()`, which returns only the backends
   whose tools exist on the machine.
2. Each backend reads its own inventory. RPM based systems share one offline
   `rpm -qa` query; Flatpak, Snap, AppImage and manual programs use their own
   discovery.
3. Each backend assigns protection while parsing, so a row is already marked
   when it reaches a table or a JSON document.
4. The GUI copies the result into `AppState` and rebuilds the visible rows and
   cell texts; the CLI groups and prints them.

A backend that fails to answer is reported as a warning; the other backends
still load. A failure is never treated as an empty inventory without saying so.

### Removal

1. A package is resolved to exactly one installation. Ambiguous names are
   refused with the exact identifiers the user can use.
2. The backend is asked for a preview (`RemovalPreview`). The preview names the
   command, the packages the transaction takes, the unused dependencies that
   belong to the chosen package, and the home folders that would move to the
   Trash.
3. A critical package stops the removal here, in the engine. `--yes` does not
   bypass that check.
4. After confirmation, the backend works the plan out again and returns the
   commands that really run. The apt plan is deliberately recomputed instead of
   trusting the preview cache, so a package installed while the dialog was open
   cannot enter an unconfirmed transaction.
5. The commands run without a shell, with `--` before user-supplied names and a
   30-minute deadline. The GUI streams their output into a progress panel.
6. The backend verifies the result where its tool can silently refuse (APK),
   then the history is written.

The full contract is described in [backends.md](backends.md).

## Graphical interface

The GUI is a single Raven window built from XML in `gui/src/layout.rs`.

```text
┌──────────────────────────────────────────────────────────────┐
│ header: brand, title, search, language, theme, close          │
├───────────────┬──────────────────────────────────────────────┤
│ side bar      │ package table                                │
│  sources      │  checkbox / name / kind / version / size     │
│  kinds        │                                              │
│  maintenance  ├──────────────────────────────────────────────┤
│  old kernels  │ details card of the selected package         │
│  clean orphan │                                              │
├───────────────┴──────────────────────────────────────────────┤
│ status bar                                                    │
└──────────────────────────────────────────────────────────────┘
```

The confirmation card, the old-kernel dialog, the orphan dialog, the language
grid and the theme menu are overlays inside the same window. They are built
once and hidden and shown as needed.

### State

`gui/src/state.rs` holds the whole model behind a mutex:

- `packages` — every row loaded from every backend;
- `rows`, `cells` — indexes and preformatted text for the table;
- `query`, `source`, `kind` — the active filters;
- `selected_view` — a real mode that shows every ticked package and ignores the
  other filters;
- `checked` — a set of package identities, not row indexes, so a tick survives
  a reload;
- `job` — `Idle`, `Loading` or `Busy`;
- `pending` — a removal, old-kernel removal or orphan move waiting for
  confirmation;
- `kernels`, `orphans` — the data of the two maintenance dialogs;
- `sort` — the current table sort.

The mutex is held for short state changes only. A package manager never runs
while the lock is held.

### Background work

Package managers are slow and may ask for authentication. They run in worker
threads:

- a worker takes a copy of what it needs from the state;
- it returns through `Rtask_post`, which runs the update on the UI thread;
- the window wakes every 100 ms while `job != Idle`, so a lost wake-up cannot
  leave the list on "Loading" forever;
- sequence counters (`REMOVAL_SEQ`, `ORPHAN_SEQ`) drop answers that belong to a
  dialog the user already closed or to an older question.

This keeps the window responsive while `apt`, `dnf`, `zypper`, `pacman` or
`flatpak` work.

### Close behaviour

Closing a window while Raven is still drawing can leave the library waiting for
a frame of a surface that is already gone. The program therefore does not rely
on the window manager alone:

- the close callback sets `CLOSING` and calls `Rquit(0)`;
- a guard thread starts before the first frame and, once `CLOSING` is set,
  exits the process after 5 seconds if the library has not let go;
- if a system-changing command is running, the guard waits for the 30-minute
  removal budget plus one minute instead of cutting a package database in half;
- `Removal` is an RAII marker around every system-changing command, so a
  failure or a panic cannot leave the guard waiting for a command that ended.

`--headless` and `--selftest` skip the single-instance socket and are used by
tests.

### Single instance

The first window takes `$XDG_RUNTIME_DIR/vanish-buster/window.sock`. A second
window that finds a live socket prints a message and exits. A stale socket left
by a crash is removed and taken again. When `XDG_RUNTIME_DIR` is empty, the
fallback is a per-uid directory under the temporary directory.

### Themes

`gui/src/theme.rs` has eleven entries:

- eight Raven looks: dark, light, glass dark, glass light, high-contrast dark,
  high-contrast light, system dark and system light;
- three wallpaper palettes: electric blue, neon violet/pink and deep teal.

The default is the neon violet wallpaper palette, laid over the glass dark
look. The three wallpaper themes are palettes laid over the glass look; they
change the field, surfaces, accent and row tint without shipping image files.
By default the glass frosts that field painted inside the window; the settings
popup can keep the real desktop behind a see-through Vulkan window instead. The theme menu names the product looks,
not the library that provides them, and marks the active entry.

The window opens on the theme of the last run. If the saved key no longer
exists, it falls back to neon violet.

### Languages

`gui/src/confirm.rs` builds the confirmation text; `gui/src/i18n.rs` registers every source string in Raven, and
`gui/src/i18n_data.rs` holds the generated 30-language table. The language menu
is one six-column, five-row grid; the active language carries a check mark;
Cancel and Escape close it. English is the fallback for any empty cell.

Arabic, Urdu and Persian switch the window to right-to-left. Western digits
`0`-`9` are used in every language. The same source string table is used by the
GUI and by the CLI for the two CLI languages (English and Arabic), so a message
cannot drift between the two interfaces.

## Files and environment

| Purpose | Path |
|---|---|
| Settings | `$XDG_CONFIG_HOME/vanish-buster/settings.conf` or `~/.config/vanish-buster/settings.conf` |
| History | `$XDG_STATE_HOME/vanish-buster/history.log` or `~/.local/state/vanish-buster/history.log` |
| Single-instance socket | `$XDG_RUNTIME_DIR/vanish-buster/window.sock` |
| Trash | `$XDG_DATA_HOME/Trash` or `~/.local/share/Trash` |

The settings file is a short `key = value` list (`language`, `theme`). It is
written to a neighbour file and renamed, so a close during a write cannot leave
half a setting. Unknown keys are ignored. The history is tab-separated, one
operation per line, UTC timestamps, and is written on success and on failure.
The History button in the header reads the same file through the engine, shows
the last 200 operations newest first, and can clear the log.

## Build and release shape

- `cargo build --workspace --release --locked` builds both binaries.
- The release profile uses `opt-level = "z"`, LTO, one codegen unit and
  `strip = true`; the engine has no runtime assets.
- `packaging/stage.sh` creates one tree with both binaries, the desktop entry,
  the AppStream file, the documentation, the bundled fonts and six icon sizes.
- The tarball, deb, RPM, snap and AppImage builders take that tree; the Arch
  and Alpine recipes install the same files from the source tree, so a file
  installed by one format is installed by all of them.
- The release workflow runs the tests, builds the distribution assets on a
  `v*` tag, publishes them, and writes `SHA256SUMS` in a final job after every
  asset exists.

## Design constraints

- The engine does not reimplement a package manager. It asks the real tool and
  reports what the tool says.
- The engine does not delete files owned by a distribution package behind the
  package manager's back.
- User files in the home move to the freedesktop Trash, not to `rm -rf`.
- There is no privilege bypass: `sudo` or `pkexec` is the only way to obtain
  root, and the graphical interface uses `pkexec` so the system dialog can ask
  for the password.
- The GUI is a Raven client, not a web view and not a second package manager.
