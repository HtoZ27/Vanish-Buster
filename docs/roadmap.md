# Roadmap to 1.0

This page starts from what `0.5.0` already ships. Work that is already in the
release is recorded as delivered, not repeated as a future item. The remaining
items are the gaps that a 1.0 release must close. The original Arabic request
is recorded in the project's planning ledger; this page is the maintained
version.

## What 0.5.0 already does

| Area | Delivered in 0.5.0 | Where |
|---|---|---|
| Inventory | One list for APT/DPKG, DNF, YUM, Zypper, Pacman, APK, Flatpak, Snap, AppImage and manual programs. | `src/backends/` |
| Identity | One row per package as its backend reports it. A command that names the same installation by name, display name and identifier resolves it once; independent installations (RPM + Snap, Flatpak system + user, two AppImages) stay separate on purpose. | `Package::identity`, `docs/backends.md` |
| Install source | Every package carries its backend, scope and origin; the source column, the source filter and the details card show them. | `gui/src/main.rs`, `gui/src/state.rs` |
| Removal | One transaction per package manager, several packages in one call, exact commands in the preview, `--dry-run`, and a command-line equivalent. | `src/backends/mod.rs`, `src/cli.rs` |
| Protection | Essential packages are refused even with `--yes`; libraries, drivers and dependencies are allowed after a warning; the running kernel is protected. | `src/safety.rs` |
| Preview | Commands, affected packages, dependents that would go, programs that stay broken, unused dependencies, home folders and a `complete` flag. | `RemovalPreview` |
| Dependencies | Remove/Keep options only where the backend supports them; the unused list is shown before confirmation; the text says what each option really removes. | `supports_clean_deps`, `PurgeScope` |
| Confirmation | Every selected program and version, the exact commands, the freed size, the home folders, the dependency note and the warnings. | `confirm_pending` |
| Progress | A phase bar driven by the package manager's own lines, with timing, and a status line for the result. | `gui/src/progress.rs` |
| Refresh | The list reloads after a removal, a kernel cleanup or an orphan move; ticks survive the reload. | `load_packages_quietly` |
| Leftovers | Configuration, data and cache folders in the home; Flatpak `~/.var/app`; Snap `~/snap`; the home folders an AppImage leaves; shared-folder refusal; `?` rows with the reason; the Trash instead of deletion. | `src/orphans.rs`, `src/leftovers.rs`, `src/trash.rs` |
| Interface | Instant search, source and kind filters, sorting by name, version, source, kind and size, icons, a details card, a virtual table for large inventories, eleven themes, thirty languages and RTL Arabic/Urdu/Persian. | `gui/src/` |
| Tests | 172 Rust tests, a headless GUI self-test, and compatibility containers for APT, DNF, Zypper, Pacman and AppImage. | `docs/testing.md` |
| Single window | A second GUI launch is refused, so two windows never remove at the same time. | `gui/src/instance.rs` |

## What remains

The phases below contain only work that is not complete in `0.5.0`. Each item
names the current gap and the evidence that closes it.

### Phase 1 — Removal engine hardening (0.6.0)

Goal: a removal either succeeds and is proven, or fails with an actionable
reason; two removals can never overlap.

- **Post-removal verification for every backend.** Today only the APK backend
  overrides `verify_removal`; the default returns `Ok(())`. Re-query each
  manager after the transaction (`dpkg-query`, `rpm -q`, `pacman -Q`,
  `apk info -e`, `flatpak info`, `snap list`, file existence) and make the
  default fail closed. A tool that exits 0 but keeps the package must be
  reported as a failure.
- **Error translation.** Keep the raw output, but add a short cause and a next
  step for the common failures: a locked package database, a held package, a
  dependency conflict, a denied polkit prompt, an unreachable repository, a
  full disk, and a Snap change already in progress.
- **Inter-process removal lock.** The GUI has a single-instance socket; the
  command line does not. Add one lock under
  `$XDG_RUNTIME_DIR/vanish-buster/` that the GUI and the CLI both take for the
  whole transaction, so a CLI removal cannot race a GUI removal.
- **Detection edge cases.** Add fixtures for a Flatpak installed for the system
  and for the user, Snap parallel installs, an AppImage found by both the file
  scan and its desktop entry, a manual program whose path a package owns, and
  two programs with the same name in two folders. The duplicate policy stays
  as documented: independent installations are separate rows.
- **Stale-plan re-check.** Re-read the installed set just before a removal and
  compare it with the preview. If a selected package disappeared or changed
  identity, stop and ask again instead of sending a stale transaction.
- **Protection regression tests.** Prove for every backend that `--yes` and the
  GUI cannot remove an essential package, the running kernel or the boot chain.

### Phase 2 — Dependency management (0.7.0)

Goal: the confirmation shows the whole dependency consequence, in the terms of
the package manager that will run.

- **Shared, unused and removed.** Show three groups instead of two: packages
  that go with the choice, packages kept because another installed program
  needs them, and packages that are unused but were not requested for removal.
  The current `cleanup` and `kept_broken` lists cover the first two only
  partially.
- **Reverse dependencies per library.** The current lists name the programs
  that need the choice, but not which library each one needs. When several
  packages are selected, show the edge: program → library.
- **Freed size breakdown.** Today the confirmation counts the selected
  packages only. Add the unused dependencies that will go and the home folders
  that will move to the Trash, and show the three numbers separately.
- **Per-backend gaps.** APT, DNF, Zypper and Pacman have solver previews; APK
  exposes reverse dependencies; Flatpak, Snap, AppImage and manual programs
  have no dependency graph. Say so explicitly and never show a dependency
  checkbox that would do nothing.
- **Safe persistence.** The option is off by default today. If the last choice
  is remembered per backend, never restore a tick that the solver now reports
  as a shared library.
- **Tests.** A shared dependency needed by two applications, one needed by a
  single application, one already unused, and a solver that refuses the
  transaction.

### Phase 3 — Removal experience (0.9.0)

- **Facts in the confirmation.** The details card already shows source,
  version, size, scope and path. Repeat a compact fact line for each selected
  package in the confirmation, so the decision does not require closing it.
- **Result card.** After the transaction, show per-package success or failure,
  the duration, the freed size and the paths moved to the Trash, with "open
  history" and "copy log". The History dialog and the history file exist
  today; the per-package result and the jump from it do not.
- **Cancellation where it is safe.** Allow stopping the wait when the manager
  can abort without leaving a half-written database; never kill a transaction
  in the middle of a write. When the manager has no safe abort, disable the
  button and say why.
- **Multi-backend progress.** Label the phase with the backend that is running
  when a selection spans several managers, and show an indeterminate state
  when the manager prints nothing.
- **Keyboard and focus.** Enter, Escape and Space in every dialog, a visible
  focus ring, focus trapped in a dialog and restored to the list afterwards,
  and labels a screen reader can read.
- **Bulk results.** Keep the existing multi-selection, but report each row
  separately and offer a retry for the rows that failed.

### Phase 4 — Leftover cleanup (0.8.0)

- **Group by application.** One group per application with its configuration,
  data and cache folders, expandable, instead of one flat row per folder.
- **Restore from the Trash.** A "restore the last cleanup" action that reads
  the `.trashinfo` entry, and a button that opens the desktop Trash.
- **More sources, same safety.** The orphan scan covers configuration, data
  and cache; add XDG state (`~/.local/state`) and the data an AppImage leaves
  beside its file. Flatpak `~/.var/app` and Snap `~/snap` are already scanned.
  `/etc` configuration is removed only through the package manager's own
  purge. Shared or uncertain folders stay refused or marked `?`.
- **Sizes before ticking.** Measure in the background, show "measuring…" until
  the number is known, and allow sorting by size. The dialog already measures
  in the background; the group view and the sort do not exist yet.
- **Cache heuristics.** Expand the known-cache list, keep the `?` mark for a
  cache-only folder, and never tick an uncertain row by default.
- **Audit.** One history line per moved path, a JSON export, and the Trash as
  the undo step.

### Phase 5 — Interface and performance (0.9.0)

- **Ten-thousand-row benchmark.** The table is already virtual. Add a test that
  loads 10,000 rows and measures filtering, sorting and scrolling, so a
  regression is caught before a release.
- **Responsive layout.** A 1024×600 window, HiDPI scaling, and dialogs that
  fit without cutting a button; the RTL column order must follow the same
  rules.
- **Icon coverage.** The theme, desktop-entry and first-letter fallback
  already exists. Extend it to AppImage and manual programs, which always show
  the letter today, and cache the resolved icon without using the network.
- **Empty and error states.** No backend, permission denied, a scan in
  progress, and no search results each need an actionable sentence instead of
  an empty panel.
- **Arabic and RTL polish.** Bidi isolation for paths and commands, mirrored
  controls where the meaning is directional, and correct Arabic plural forms.
- **One dialog language.** The same header, buttons, padding and Escape
  behaviour in the removal, kernel, orphan, settings and language dialogs.

### Phase 6 — Tests and the 1.0 gate (0.9.5)

- **Real package managers.** APT, DNF, Zypper, Pacman and AppImage already run
  in the compatibility containers. Add Flatpak and Snap on a systemd-capable
  runner or VM, and a manual-install fixture.
- **Failure injection.** A locked dpkg database, a held package, a missing
  polkit agent, a wrong password, an unreachable repository, a read-only file
  system, a full disk, and a package removed between preview and run.
- **Shared dependencies and essentials.** Real scenarios for a library needed
  by two applications, and proof that `--yes` cannot remove an essential
  package on every backend.
- **The interface on real distributions.** X11 and Wayland, Vulkan and
  `--gl`, Arabic RTL, 1024×600 and 10,000 rows. The Wayland EGL path is the
  one that still has no automated or recorded manual run.
- **Packaging smoke test.** Install and remove each of the eight formats in a
  clean container, verify `SHA256SUMS`, and check that the APK trust
  instructions match the key that signed it.
- **Release gate.** Every item above is green, no critical bug is open, and the
  README, the site and `CHANGELOG.md` name the same version and the same eight
  assets.

## Release order

| Release | Contents | Exit criterion |
|---|---|---|
| 0.5.0 | Baseline: the delivered table above | Eight packages and `SHA256SUMS` published and verified |
| 0.6.0 | Removal-engine hardening | Verification on every backend, translated failures, one removal lock, detection fixtures |
| 0.7.0 | Dependency management | Shared/unused/removed groups, reverse dependencies, a full freed-size breakdown |
| 0.8.0 | Leftover cleanup | Grouped folders, restore from the Trash, the extra sources with the same safety |
| 0.9.0 | Removal experience and interface | Result card, safe cancellation, keyboard access, 10,000-row benchmark |
| 0.9.5 | Tests and bug fixes | The full matrix, failure injection and the packaging smoke test pass |
| 1.0.0 | Stable release | The 0.9.5 gate is green and the documentation matches the build |

## Deliberate behaviour, not roadmap gaps

- **Independent installations stay separate.** An RPM and a Snap of the same
  program, a Flatpak installed for the system and for the user, and two
  AppImages with the same name are different installations with different
  removal commands and different data. VanishBuster does not merge them; a
  cleanup never offers a folder that any of them still claims.
- **No privilege bypass.** The program uses the desktop authentication agent
  and the distribution's package manager. It never writes a password, never
  calls `sudo` behind the user's back, and never edits a package database by
  itself.
- **No Windows or macOS build.** The removal model is the Linux package
  manager and the Linux desktop.
- **The website is Arabic and English.** The application ships thirty
  languages; a thirty-language website is not a 1.0 blocker and is tracked
  separately.

## References

- Ask Ubuntu: purging configuration files after a package has been removed.
- Stacer: <https://github.com/oguzhaninan/Stacer> and
  <https://oguzhaninan.github.io/Stacer-Web>.
- Manjaro forum: package-manager failure discussion.
- GNOME Shell Extensions: App Grid Uninstall.
