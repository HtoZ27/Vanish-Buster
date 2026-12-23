# Roadmap to 1.0

This page records what each release delivered, starting from the `0.5.0`
baseline below: work that landed in a release is recorded as delivered, not
repeated as a future item. The original Arabic request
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
| Safe persistence | `settings::deps_for` restores a saved tick only for the same backend and only when no shared library is reported now. `removal::show` asks the real preview before restoring it. | `settings::tests`, `uitest::deps` |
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
| Audit | Every moved path gets its own history line, `history --json` exports the log, the rotation drops whole operations, caps one operation at a thousand audit lines and bounds the file at four thousand lines. | `history::tests`, `src/cli/cli_history.rs` |

## The road to 1.0.0 (closed)

Phases 3 to 6 below are closed in 1.0.0. Each item names what shipped and
the evidence that closes it.

### Phase 3 — Removal experience

- **Facts in the confirmation.** One fact line per selected package (exact
  name, version, manager, size) under the selected names. Evidence:
  `confirm::tests::the_facts_name_the_version_the_manager_and_the_size`,
  and the card photographed in the Fedora guest.
- **Result card.** Per-package outcomes (removed, failed with its reason,
  not started), the duration, the freed size and the paths moved, with
  retry of the failed packages, copy of the report and a jump to the
  history. Evidence: `result_view::tests`, the window test that drives
  Enter to a result card, and the successful Fedora removal.
- **Cancellation where it is safe.** A cooperative token checked between
  commands only; a transaction already running is never killed, and the
  button's tooltip says so. Evidence: `backends::execute::tests` counts
  the commands a scripted manager ran after a cancel.
- **Multi-backend progress.** The step names the running manager when a
  selection spans several, and a manager that prints nothing recognisable
  is named instead of looking frozen.
- **Keyboard and focus.** Enter answers the open dialog (never a refused
  removal), focus goes to the safe button and returns to the search, and
  the progress bar carries its role for a screen reader. Evidence: the
  window test and the Fedora run, where Enter confirmed the removal.
- **Bulk results.** Covered by the result card and its retry.

### Phase 4 — Leftover cleanup

- **Cache heuristics.** The known-cache list now covers Edge, VS Code,
  Discord, Element, JetBrains, Notion, Slack, Spotify and Telegram
  beside the browsers. Evidence: `orphans::cache::tests`. Unknown
  applications keep the `?` mark and stay unticked.

### Phase 5 — Interface and performance

- **Ten-thousand-row benchmark.** A window test rebuilds 10,000 rows
  (filter, sort, cells) in about 90 ms on the development machine.
- **Responsive layout.** The minimum window is now 1000x560 and the
  dialogs cap their scroll areas to the window height. Verified at
  1280x800 in the Fedora guest; an exact 1024x600 mode is not offered by
  this VM's virtual display, so that size is covered by the fit rules
  and the minimum size rather than a capture.
- **Icon coverage.** AppImage and manual programs take their icon from
  the desktop entry that starts them, and resolutions are cached.
  Evidence: `icons_extra::tests`.
- **Empty and error states.** A failed first read says so in the empty
  list, with how to retry; the search and selected-view states keep
  their actionable sentences.
- **Arabic and RTL polish.** Bidi isolation for paths and commands, and
  the static Noto faces installed by every package under
  `share/fonts/vanish-buster`: Fedora 45 ships only variable Arabic
  fonts, whose names the renderer's search does not match, so Arabic
  rendered as boxes there until the faces were bundled. Evidence: the
  Arabic window photographed in the Fedora guest from the bundled faces
  alone. The CJK faces stay with the system, whose CJK packages ship the
  statically named files.
- **One dialog language.** The dialogs share their headers, buttons and
  Escape behaviour through the same keys; the result card follows.

### Phase 6 — Tests and the 1.0 gate

- **Real package managers.** DNF removal end to end in a Fedora 45 KDE
  guest under QEMU (GUI, polkit dialog, password, verified removal);
  Snap install and removal in an Ubuntu 26.04 guest; a locally built
  Flatpak application installed, detected and removed on the host;
  manual programs on Fedora and Ubuntu, including `history restore`;
  and `file` installed and removed by the musl CLI on Alpine 3.25. APT,
  Zypper and Pacman run in the compatibility containers.
- **Failure injection.** A scripted manager that exits with errors, one
  killed hard, and the pkexec 126/127 mapping are pinned in
  `backends::execute::tests`. The Fedora guest also produced a real
  full-disk failure, reported per package with its reason.
- **Shared dependencies and essentials.** The two-applications-one-
  library scenario is pinned in `dependencies::tests`; essential
  protection is rechecked before every run and cannot be passed by
  `--yes`.
- **The interface on real distributions.** Wayland and Vulkan on Fedora
  KDE, Arabic RTL, and the headless self-test on Ubuntu and Alpine are
  recorded. In the final 1.0.1 live-ISO pass (2026-12-23) the Ubuntu
  26.04.1 GNOME guest opens the default window through Vulkan; `--gl`
  still fails in the VM because EGL/Zink has no device, so the OpenGL
  fallback also fails there, while `--vulkan` with Vulkan disabled
  reports the Vulkan failure without falling back. On Fedora 45 KDE the
  default, `--gl`, `--vulkan` and the OpenGL fallback all open a window;
  on Fedora 45 Sway the default and Vulkan open while EGL is unavailable.
  Known limits of the test rigs, not of the default path: the OpenGL
  (GLX) backend segfaults inside libGLX on XWayland with a software
  renderer, and EGL cannot start on the virtual GPU (no GBM device is
  offered to it).
- **Packaging smoke test.** All eight formats were built and checked. The
  tarball was installed with `install.sh` and removed with `--uninstall`;
  the deb in Ubuntu 24.04, both RPMs in Fedora 45 and openSUSE Leap 16.1,
  the Arch package and the Alpine package were installed with the
  distribution's package
  manager, started, passed the headless self-test and were removed
  without leftovers. The AppImage was extracted and run with the same
  self-test, and the Snap was packed with snapcraft and its tree passed
  the snapshot skeleton check and self-test. Every format carries the
  two binaries, the desktop entry, the AppStream file, the bundled
  fonts, the six icon sizes and the notice and license files. The Snap
  install and window checks in their guests are recorded above. A final
  live pass on the root-owned packages (2026-12-23) covered Ubuntu
  26.04.1, Fedora 45 KDE/Sway, Arch 2026.12.01, Alpine 3.25 and openSUSE
  Leap Micro 6.2; see `docs/testing.md`.
- **Release gate.** The suite is green (284 tests run by default and 3
  host-integration tests pass with `-- --ignored`), the README, the
  roadmap and this changelog name the release, and the tag matches the
  version in `Cargo.toml`.

## Release order

| Release | Contents | Exit criterion |
|---|---|---|
| 0.5.0 | Baseline: the delivered table above | Eight packages and `SHA256SUMS` published and verified |
| 0.6.0 | Removal-engine hardening | Delivered on `main`: verification, translated failures, one removal lock, detection fixtures — packaging pending |
| 0.7.0 | Dependency management | Delivered on `main`: three groups, library edges, freed-size breakdown, per-backend notes, safe persistence — packaging pending |
| 0.8.0 | Leftover cleanup | Delivered: grouped folders, restore from the Trash, the extra sources with the same safety |
| 0.9.0 | Removal experience and interface | Delivered: result card, safe cancellation, keyboard access, 10,000-row benchmark |
| 0.9.5 | Tests and bug fixes | Delivered: Fedora/Ubuntu/Alpine guests, failure injection, packaging smoke test |
| 1.0.0 | Stable release | Delivered: the 0.9.5 gate is green and the documentation matches the build |
| 1.0.1 | Patch release | Delivered: OpenGL fallback, bounded package queries, root-owned packages, bundled fonts and the seven-language website |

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
- **The website is published in seven languages.** English, Arabic, Spanish,
  French, German, Russian and Simplified Chinese mirror each other; the
  application ships thirty languages, and translating the site into the
  remaining ones is tracked separately.

## References

- Ask Ubuntu: purging configuration files after a package has been removed.
- Stacer: <https://github.com/oguzhaninan/Stacer> and
  <https://oguzhaninan.github.io/Stacer-Web>.
- Manjaro forum: package-manager failure discussion.
- GNOME Shell Extensions: App Grid Uninstall.
