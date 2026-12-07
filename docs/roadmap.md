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

## What 0.6.0 already does

Phase 1 of the roadmap is closed. The six items below are in the release;
their evidence is in the tests named beside them.

| Item | Delivered in 0.6.0 | Evidence |
|---|---|---|
| Post-removal verification | The default `Backend::verify_removal` reads the installed set again and fails closed; APK keeps its targeted `apk info -e` query. File backends compare the file, not the launcher; Flatpak compares the installation scope. | `backends::tests` in `src/backends/mod.rs` |
| Actionable failures | Raw manager output is kept and a cause and next step are added for eight common failures, in both languages of the command line and in all thirty languages of the window. | `errors::tests`, `i18n::tests` |
| Shared removal lock | One `flock` under `$XDG_RUNTIME_DIR/vanish-buster/`; the window and the terminal hold it for a whole answer, including cleanups and kernel removals. | `lock::tests` |
| Stale-plan re-check | The installed set is read again just before the commands run; a package that vanished or changed identity stops the transaction. | `backends::tests` |
| Detection edge cases | Fixtures for Flatpak system/user, Snap parallel instances, a file and its desktop entry, a path a package owns, and two files of the same name. | Tests in `flatpak.rs`, `snap.rs`, `appimage.rs`, `manual.rs` |
| Protection regression | One engine check refuses essential packages, kernels and the boot chain for every backend after the answer, whatever `--yes` said. | `tests/rules.rs` |

## What 0.7.0 already does

Phase 2 of the roadmap is closed. The confirmation — in the window and in
`--json` — shows the three groups, the library edges, the three freed numbers
and the honesty note of the manager that will run.

| Item | Delivered in 0.7.0 | Evidence |
|---|---|---|
| Shared, unused and removed | `dependencies::Impact` groups a preview; the checkbox moves the unused list into the removed list; a refusal stays visible. | `dependencies::tests`, `confirm::tests`, `report::tests` |
| Reverse dependencies per library | `dependencies::library_users` turns the solver's `program — needs library` warning into grouped edges. | `dependencies::tests`, `confirm::tests` |
| Freed size breakdown | `dependencies::Freed` reports selected, dependency and home sizes separately. | `dependencies::tests`, `confirm::tests`, `report::tests` |
| Per-backend gaps | `dependencies::Gap` names solver / reverse-only / none; the window says which one applies and hides an option that would do nothing. | `dependencies::tests`, `confirm::tests` |
| Safe persistence | `settings::deps_for` restores a saved tick only for the same backend and only when no shared library is reported now. | `settings::tests`, and the re-check in `show_removal` |
| Tests | Fixtures for a shared dependency, a single-user dependency, an unused dependency and a solver refusal. | `src/dependencies.rs`, `src/report.rs`, `gui/src/confirm.rs` |

## What 0.8.0 already does

Phase 4 of the roadmap is closed, with the cache list left for a later phase.
The cleanup of leftover folders is grouped, measured, sorted, undone and
audited.

| Item | Delivered in 0.8.0 | Evidence |
|---|---|---|
| Group by application | The cleanup dialog draws one expandable heading per application, and the header keeps the number of folders and their size. | `uitest/orphans.rs` |
| Restore from the Trash | One action brings back the paths of the last operation, and another opens the desktop Trash. The restore holds the removal lock and refuses while the window is busy. | `trash::restore::tests`, `history_view.rs` |
| More sources, same safety | XDG state (`~/.local/state`) is scanned, and so are the `Name.AppImage.home` and `Name.AppImage.config` folders of an AppImage that is gone. A folder whose AppImage is still there is not offered. | `orphans::tests`, `orphans::portable::tests` |
| Sizes before ticking | Sizes are measured in the background, the dialog shows "measuring…" until the number is known, and the sort button shows that the size order is on. | `orphans_view::tests`, `uitest/orphans.rs` |
| One batch per operation | Every path an operation moves carries the same mark, including the AppImage and the launcher of a removal, so the undo reads exactly that operation. A `.trashinfo` that cannot be marked is recorded with its reason. | `trash::batch`, `trash::tag::tests` |
| Audit | Every moved path gets its own history line, `history --json` exports the log, and the rotation drops whole operations instead of a fixed number of lines. | `history::tests`, `src/cli/cli_history.rs` |

## What remains

The phases below contain only work that is not complete in `0.8.0`. Each item
names the current gap and the evidence that closes it.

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

### Phase 4 — Leftover cleanup (0.9.0)

- **Cache heuristics.** Expand the known-cache list beyond the browsers, keep
  the `?` mark for a cache-only folder, and never tick an uncertain row by
  default.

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
| 0.6.0 | Removal-engine hardening | Delivered on `main`: verification, translated failures, one removal lock, detection fixtures — packaging pending |
| 0.7.0 | Dependency management | Delivered on `main`: three groups, library edges, freed-size breakdown, per-backend notes, safe persistence — packaging pending |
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
