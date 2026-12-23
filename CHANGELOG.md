# Changelog

All notable changes to VanishBuster are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed

- The README, packaging, architecture, dependencies and testing guides now say
  exactly which builders consume the staged tree (tarball, deb, RPM, snap,
  AppImage) and which build from the source tree (Arch, Alpine), and the
  backend command table names the real cleanup tools (`apt-get remove`,
  `dnf remove`, `pacman -R`).
- The Debian/Ubuntu build commands in the README and the testing guide
  match the dependencies page (`build-essential`, which provides `make`).
- The AppStream metadata lists the 1.0.1 and 1.0.0 releases instead of
  only 0.1.0.
- The Arch and Alpine build scripts set `umask 022` like the other
  builders, so the ownership and mode guarantee in the packaging guide
  holds for every format.
- The README, the testing guide and the roadmap name the 1.0.1 packages
  in the live-ISO results, and the roadmap lists the 1.0.1 release.
- The release job builds on Ubuntu 24.04 so the binaries keep the glibc
  2.39 floor, and `build-deb.sh` derives the `libc6` lower bound from the
  ELF version needs instead of hardcoding a value that a newer builder can
  contradict.

## [1.0.1] — 2026-12-23

### Added

- The default window falls back to OpenGL when Vulkan cannot start instead
  of failing to appear. An explicit `--gl` or `--vulkan` still forces one
  renderer, and a fallback that starts is remembered for the next run.
- The website is published in seven languages — English, Arabic, Spanish,
  French, German, Russian and Simplified Chinese — with the same pages,
  download cards and language menu in each, and install commands for all
  eight package formats.

### Fixed

- Package-manager queries now have a time limit and are stopped as a process
  group when they hang, so a starting or stuck snapd or flatpak daemon cannot
  freeze loading the list; Flatpak shares a 15-second budget across its two
  list attempts and Snap waits at most 30 seconds.
- The packages and the tarball keep root ownership and 0755 directories
  (`umask 022` in every builder and `0/0` in the tarball), and the deb
  declares `libc6 (>= 2.39)` so apt refuses an older glibc instead of
  installing binaries that cannot start.
- The RPM, Arch and Alpine recipes install the bundled Noto fonts under
  `share/fonts/vanish-buster` like the deb, tarball, AppImage and snap
  already did.
- The RPM owns its documentation, license and font directories, so
  removing it on Fedora, RHEL or openSUSE leaves no empty directory
  behind.
- The Arch package records the maintainer in its packager field instead
  of `Unknown Packager`, and the Alpine build script takes the apk from
  abuild's own repository directory and fails instead of ending silently
  when none was written.
- The packaging documentation describes the per-distribution build of each
  format and matches `build-all.sh`: a missing tool is skipped, while
  `VANISH_STRICT=1` turns a failing packager into an error.
- The website and the testing guide label the screenshots as the 0.5.0 theme
  reference instead of claiming they come from the current build.
- The removal tests no longer contend for the one session lock file: each
  takes a lock in its own folder, and the shared test mutex whose poisoning
  failed five tests in a cascade is gone.
- The three tests that ask the real package managers of the host are marked
  `#[ignore]` as host-integration tests; the isolated checks of the same
  rules still run by default.
- The window test waits for the drawn answer instead of a fixed number of
  frames, so a loaded machine cannot fail it by being slow; the lock test
  likewise waits a bounded moment for the release a forked child can delay.
- `trash::tag` no longer uses `Option::is_none_or` (stable since Rust 1.82),
  which the declared MSRV of 1.70 could not compile.
- The documentation again describes the current release: version examples,
  the default neon-violet look, the supported-version table and the
  privilege model of the window and the command line.
- Failure advice no longer treats every unrelated message containing "on
  hold", "conflict" or "repository" as a package hold, a solver conflict or an
  unreachable repository; the matching now follows the package-manager
  wording on the line.
- The history log no longer rereads itself after every audited path: audit
  lines are appended in one pass and rotation runs on the operation summary
  (or when the file passes a hard size ceiling). One operation keeps at most a
  thousand audit lines, newest first with its summary, and the whole file is
  capped at four thousand lines while still keeping a thousand ordinary
  operations. Cleaning a directory with many leftover folders no longer
  causes an ever-growing log.
- The window no longer remembers a missing icon for the rest of the run,
  so an icon that appears later is found; the home of the launcher, the
  settings file and the icon folders follow the account that started the
  program under sudo or pkexec; the removal capabilities follow the loaded
  package managers; and starting a new operation cancels a token that was
  still active instead of leaving the older operation running unnoticed.
- The scripted-removal tests run their generated scripts through `/bin/sh`;
  executing the script file directly raced with sibling tests that forked
  while the file was still open for writing, which made the test fail
  occasionally with "Text file busy".
- The search bar matches only what the table shows (the name, the display
  name and the removal identifier), instead of also matching the hidden
  summary; a query such as `code` no longer brings up packages whose row
  shows nothing of the query.
- The window tests run in a child process of the test binary under a
  scratch home and XDG folders, removed when the checks finish. Running the
  tests no longer writes history, settings, trash or lock files into the home
  of the user, nor appends fake removals and cleanups to the real
  `history.log`, which made a history cleared in the window look restored on
  the next open, and no scratch folder is left behind.

## [1.0.0] — 2026-12-12

### Added

- The cleanup dialog groups leftover folders under the application that left
  them, instead of showing one flat row per folder. The groups open and
  close, and a button sorts the folders by size, largest first.
- The history dialog has a restore button that brings back the last cleanup
  from the Trash, and a button that opens the Trash in the file manager.
- The orphan scan also reads `~/.local/state` (`XDG_STATE_HOME`), so the state
  folders an application leaves behind are offered with its configuration,
  data and cache.
- The orphan scan offers the private home and configuration folder an
  AppImage keeps beside its file (`Name.AppImage.home`, `Name.AppImage.config`)
  once the AppImage itself is gone. A folder whose AppImage is still there is
  left alone.
- Every path moved to the Trash gets its own history line, so a cleanup can
  be audited one folder at a time.
- `history restore` brings back the folders of the last cleanup from the
  Trash. A cleanup marks its paths as one batch — also when `gio trash` wrote
  the entry itself — and files the user trashed from the desktop are never
  touched. The window offers the same restore, and a button that opens the
  Trash, in the history dialog.
- The known-cache list of the orphan scan now covers Edge, VS Code,
  Discord, Element, JetBrains, Notion, Slack, Spotify and Telegram beside
  the browsers, so their cache folders are offered without the question
  mark; an unknown application keeps its `?`.
- AppImage and manually installed programs now take their icon from the
  desktop entry that starts them, and every resolved icon is cached.
- Every package format installs the script fonts the window needs (Noto
  Sans Regular faces for the Latin, Arabic, Indic and Thai scripts) under
  `share/fonts/vanish-buster`. The renderer searches for them by file
  name, and a distribution that ships only variable fonts does not match
  that search, which left whole languages unreadable on such a system.
- A removal can now be stopped at its next step, ends on a card that
  reports each package on its own (removed, failed with its reason, or
  not started; failed packages can be ticked again from there), and the
  confirmation card carries one fact line per package — name, version,
  manager and size. Enter answers an open dialog, and the progress bar
  names the manager that is running when several are involved.

### Fixed

- A cleanup and a removal now share one batch of the Trash: every path the
  operation moves is marked, including the AppImage and the launcher a
  removal moves, so `history restore` brings back the whole operation and
  not only a cleanup of leftover folders. The restore refuses to run while
  another operation is busy, and takes the same removal lock as the operation
  it undoes.
- A `.trashinfo` entry that `gio` wrote but that could not be marked is
  recorded in the history with the reason instead of failing silently, so an
  undo that cannot see the path leaves a trace.
- The history rotation drops whole operations and their audited paths, not a
  fixed number of lines: a cleanup of more than a thousand folders no longer
  erases every operation before it.
- The button that opens the Trash no longer passes an extra `open` argument
  to `xdg-open`, and opens the desktop Trash view instead of the internal
  `files` and `info` folders.
- The sort button of the cleanup dialog shows that the size order is on, so
  the choice is visible while the dialog is open.
- A double click on a row no longer freezes the window. The first activation
  owns the removal question; a second one while the answer is being prepared
  is ignored instead of starting another worker over the same pending answer.
- A click that reaches the confirm button before the question has been drawn
  (or while a removal is still running) no longer consumes the question and
  starts a transaction too early.
- The removal question is drawn at once, before the package managers have
  answered, and says that the commands are being prepared. The reason a
  program stays installed is now read from the dependency fields of every
  installed package in one `dpkg-query` call instead of one `apt-cache
  depends` call per program: a package with 220 dependents used to hold the
  window for 86 seconds and now answers in about 4. The two simulations of
  the cleanup run together.
- The cleanup options and the two buttons of the removal question stay
  inside the window when the list of warnings is long: the list scrolls,
  and its height follows the window, so the footer stays reachable in a
  short window too.
- `history.log` is rotated after a thousand entries, so it cannot grow for
  ever. `history` still shows the last operations and `history clear` still
  empties the log.
- A timed check names 220 dependents from one dependency read, so the reason
  of each one cannot grow back into a command of its own.

## [0.7.0] — 2026-11-28

Phase 2 of the roadmap is closed: the confirmation shows the whole
dependency consequence in the terms of the manager that will run.

### Added

- Three dependency groups in the window and in `--json`: what goes with the
  choice, what stays installed because another program needs it, and what is
  unused but was not requested. The cleanup box moves the unused group into
  the removed group; a solver refusal is never hidden by that box.
- Library edges: when the solver names the library behind a warning, the
  confirmation shows `program → needs library`, grouped by library.
- A freed-space breakdown with three separate numbers: selected packages,
  dependencies that go, and home folders that move to the Trash.
- An explicit honesty note for every backend: a full solver preview, Alpine's
  reverse-dependency view, or no dependency graph at all. A checkbox that
  would do nothing is never offered.
- A saved cleanup choice per backend. A tick is never restored when the
  solver now reports a shared library in the current plan.

### Changed

- The confirmation text and the dependency rules moved into
  `gui/src/confirm.rs` and `src/dependencies.rs`, both inside the 400-line
  ceiling; the window module shrank by 88 lines and remains grandfathered.
- The 400-line ceiling is checked by `cargo test --test rules` instead of in
  review alone: a new source file must stay under 400 lines, and a file that
  was already longer may only shrink towards its recorded ceiling.

## [0.6.0] — 2026-11-28

The removal engine now proves its own work. Phase 1 of the roadmap is closed.

### Added

- A History button in the header that opens the removal and cleanup log,
  newest first, with the exact packages and the reason of a failure. The
  dialog can clear the log; the window and `vanish-buster history` share the
  same file.
- Post-removal verification for every backend. After the commands run, the
  engine reads the installed set again and fails when a selected installation
  is still there. The launcher of an AppImage is not part of that identity,
  while the scope of a Flatpak installation is, so removing one copy never
  hides the other.
- An actionable explanation for eight common failures: a locked package
  database, a held package, a dependency conflict, a refused privilege
  prompt, an unreachable repository, a full disk, a Snap change in progress
  and another removal already running. The raw output of the manager is kept;
  the cause and the next step are translated into all thirty languages.
- A shared removal lock under `$XDG_RUNTIME_DIR/vanish-buster/removal.lock`.
  The window and the command line take it for a whole answer, including
  cleanups and old-kernel removals, so two removals cannot overlap. The
  kernel releases it on exit, even after a crash.
- A stale-plan check just before the commands run. A package that disappeared
  or changed identity while the question was open stops the transaction;
  nothing is removed and the list can be refreshed and chosen again.
- Fixtures for a Flatpak installed for the system and for the user, Snap
  parallel installs, an AppImage found by both its file and its desktop
  entry, a manual program whose file a package owns, and two programs with
  the same name in two folders. Essential packages, kernels and the boot
  chain are now covered by regression tests for every backend.

### Changed

- The engine refuses a removal through one public check that both interfaces
  use, after the confirmation and whatever `--yes` said.

## [0.5.0] — 2026-11-28

### Added

- An about section at the bottom of the settings popup with the developer
  (HtoZ), the version, the website, the GitHub repository and the license.
  The version is read from the crate at build time, so the window and the
  packages always show the same number.
- A settings button (the gear in the header) that opens the popup with all
  thirty languages and the choice of display renderer. The old language button
  is gone; the renderer choice is remembered and applied at the next start.
- A glass backdrop choice in the settings popup: the wallpaper of the theme
  (the default) or the real desktop behind a see-through Vulkan window. The
  desktop veil carries a quarter of the accent of the theme, so the colors of
  a theme still show; OpenGL always paints the wallpaper. The choice is kept
  as `backdrop = wallpaper|desktop` and applies after a restart.
- An optional OpenGL renderer for the window, selected with
  `vanish-buster-gui --gl`. It registers a custom Raven backend that uses GLX
  on X11 and EGL on Wayland, loads only the libraries of the session at run
  time, and needs no new build-time library. Vulkan remains the default.
- A test that scrolls a short sidebar to its maintenance buttons, and a test
  that scrolls the package table to the rows below the visible ones.

### Changed

- The documentation and the website now describe this build: ten backends,
  the six-column language popup, the neon violet default, the glass backdrop
  choice and the current renderer notes. All eight screenshots were retaken
  from the release binary and replaced in the repository and on the site.
- The README now states the current version, carries the project badges and
  the quick links, and lists the languages and the toolchain of the project
  with the edition, the minimum Rust version and the build tools: Rust for the
  engine and the window, C11 for the renderer, shell for the installer and the
  packages, and the web languages of the site. The testing page now reports
  the current 172 tests.
- The three wallpaper themes now paint their wallpaper inside the window by
  default in both renderers. Vulkan used to leave the window see-through and
  put only a faint veil over the desktop, which muted the colors of a theme;
  OpenGL painted the wallpaper instead. The window is now opaque with either
  renderer unless the desktop backdrop is chosen, the glass still frosts the
  wallpaper, and a theme reads the same in both.
- The language popup lays the thirty languages out in six columns instead of
  four, five languages in each column.
- The version is now 0.5.0 in the crate, the packages and the site.
- The theme and settings marks in the header carry fixed violet and amber
  colors. They keep those colors under every look, including the light and
  high-contrast ones, so the two buttons are found at a glance.
- The program opens on the violet wallpaper theme instead of the dark glass.
  The theme menu still lists every look, and a saved choice still wins.

### Fixed

- Every text of the settings popup and the about section is now translated
  in all thirty languages. The glass-backdrop labels were only in Arabic and
  English, and the restart hint still carried the old English sentence after
  its wording changed. A test rejects retired English text in any column so
  that editing a source string cannot leave stale translations behind.
- The Vulkan window no longer maps the drivers of GPUs the machine does not
  have. The loader opens every installed driver, and the software and Radeon
  drivers both link LLVM: about 45 MB of unused shared libraries on an NVIDIA
  machine. The program names the absent drivers in
  `VK_LOADER_DRIVERS_DISABLE`, retries with the full list if the window cannot
  start, and removes the variable after start so that the package managers and
  the browser do not inherit it.
- The OpenGL window on X11 no longer loads Mesa's EGL. GLX supplies the GL
  entry points and EGL is loaded only on Wayland. On an NVIDIA machine this
  removes the same LLVM and Mesa libraries from the process.
- The Alpine package now writes the checksum with the source file name, so
  `abuild` accepts the local tarball instead of reporting it missing from the
  checksums. The Alpine job refreshes the package index, installs the
  generated public key into `/etc/apk/keys`, and puts the builder in the
  `abuild` group before it runs, because `abuild` resolves the build
  dependencies with a simulate pass that reads the indexes from the cache and
  signs the repository index at the end.
  The snap recipe uses the `platforms` key that snapcraft requires for
  `core24` instead of the unsupported `architectures` key, and the snap
  script packs inside the project before moving the file, because snapcraft
  refuses an output path outside the project tree. The release workflow can
  build both formats now.
- The supported package managers table now matches the backends: Alpine lists
  and removes unused dependencies, DNF, YUM and Zypper show no purge checkbox
  (the command line `--purge` still moves home data), Snap describes the
  removal it always performs, and the Fedora RPM example uses the release file
  name. The sidebar test no longer assumes that the filter card is taller than
  a 640-pixel window; it checks that the maintenance button is reachable with
  the font metrics of the machine.
- The Arch recipe disables the debug split, so the release carries exactly
  one package per format and every asset has a download card; the binaries
  stay stripped in the main package.
- The Alpine recipe no longer overwrites its `license` metadata while it
  installs the third-party license files, so `.PKGINFO` reports
  `GPL-3.0-or-later`.
- The cleanup dialog no longer waits for every folder size before it shows
  the folders. It lists them at once with «measuring…», and a few workers
  fill the sizes in row by row; closing the dialog stops them. On a home with
  hundreds of folders and multi-gigabyte caches the list now appears in
  seconds instead of minutes.
- The translations were reviewed for changes of meaning, not only spelling.
  French called a software package a subscription (`forfait`) or a parcel
  (`colis`), and several languages translated the names of the package
  managers and the application themselves (`APTE`, `MIAM`, `Flatpack`,
  `DisparaîtreBuster`); these are now the real names in every language.
  «Kind» as a category is a type in every language, not a friendly person.
  Two tests guard the proper names and the French wording from regressions.
- The scanning mark in Clean orphans is now large circular braille dots instead of
  a tiny mark. When the scan finds many folders, or the window is
  small, the whole dialog scrolls above its footer: Cancel and Clean stay in
  view instead of being pushed out of the window.
- The apt mark no longer carries the dark drop shadow that read as a black
  ring around the icon on dark themes. Its new picture has a true transparent
  background and no outer shadow. A custom backend was also given every image
  without its mip chain, which made icons sampled at row size harsh; the
  OpenGL backend now declares that it builds mipmaps, as Vulkan does.
- The window is now created opaque instead of with a transparent backdrop.
  The window XML asked for `Backdrop="Transparent"`, which gives an ARGB
  window; Vulkan could blur the real desktop behind it, but OpenGL could not,
  so the desktop showed through and the words washed out. Both renderers now
  paint the theme's wallpaper inside the window, so the glass cards still
  frost a field of light and every card stays readable; the three wallpaper
  themes show the effect most. The same rule applies when a glass theme is
  chosen at run time.
- The filter card no longer hides its lower buttons when the window is short:
  it scrolls as one piece, with a thumb that stays in view.
- The bottom edge of the package table now lines up with the other panels.

## [0.1.0] — 2026-11-26

The first public release.

### Added

- **Nine backends:** APT, DNF/YUM, Zypper, Pacman, APK, Flatpak, Snap,
  AppImage and manual installs. Each backend owns one transaction; a package
  that exists in both RPM and Snap is not treated as a duplicate.
- **A Raven/Vulkan window** with a glass dark default, high-contrast and
  system looks, and three wallpaper themes: electric blue, neon violet and
  deep teal.
- **Thirty languages** in one four-column chooser, with the active language
  marked, Arabic and other right-to-left layouts, and 0-9 digits everywhere.
- **A confirmation card** that names every selected program, the dependencies
  the manager will also take, the cleanup options and the exact command. The
  text is readable in every theme.
- **A safety model** that protects essential packages only. Libraries,
  drivers and dependencies stay removable after a warning; the driver filter
  lists all 53 hardware packages on the reference machine.
- **Old kernels** grouped by version and flavour, with a keep count. The
  running kernel and the newest kernel of each flavour are never offered.
- **A home orphan scanner** for `~/.local/share`, `~/.config` and `~/.cache`.
  Ownership is the union of installed packages, Flatpak and Snap apps, desktop
  entries and portable binaries. Uncertain rows are unticked and carry a
  reason. The list is shown before it runs, revalidated, and moved to the
  freedesktop Trash.
- **Flatpak data handling:** the installation scope is the source of truth;
  a missing or unknown scope refuses removal. The app data under
  `~/.var/app/<id>` is moved to the Trash with the app.
- **A command line** with `list`, `remove`, `clean`, `kernels`, `orphans`,
  `history`, `--json`, `--dry-run`, `--backend` and `--purge`, sharing the
  engine and the warnings with the window.
- **Packaging** for deb, RPM (Fedora and openSUSE), Arch, Alpine, Snap,
  AppImage and tarball, all staged from one tree.
- **Legal notices:** `NOTICE.md`, `THIRD-PARTY-NOTICES.md` and the verbatim
  license texts in `licenses/`, installed by every format.
- **A bilingual website** in English and Arabic, with current-build
  screenshots, a documentation hub and a release list.

### Fixed during the review before the release

- The driver filter no longer omits hardware packages; the reference machine
  reports 53 instead of 0.
- The confirmation card and its warnings are readable in the light,
  high-contrast and wallpaper themes.
- Closing the window ends the process in the freedesktop environments that
  send `DestroyNotify` without a close request.
- The release checksum job runs after every asset, so `SHA256SUMS` covers the
  published bytes.
- The CLI help lists `-p` as the short form of `--purge` and documents
  `list [filter]`.
- The release metadata points at `HtoZ27/vanish-buster`.

### Known limitations

- The polkit dialog, Snap data removal, Flatpak scope handling and Arabic
  shaping are verified manually on real desktops, not in the distribution
  containers.
- The Snap backend does not yet offer disabled revisions or a cleanup command.
- The orphan scanner covers home directories only; it does not vacuum the
  journal, remove thumbnails older than 30 days or purge `rc` packages.
- The window needs a Vulkan 1.1 implementation; the command line works
  without one.

[0.5.0]: https://github.com/HtoZ27/Vanish-Buster/releases/tag/v0.5.0
[0.1.0]: https://github.com/HtoZ27/vanish-buster/releases/tag/v0.1.0
