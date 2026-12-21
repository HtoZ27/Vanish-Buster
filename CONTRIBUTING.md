# Contributing to VanishBuster

VanishBuster removes software. A careless change can break a machine, so the
project values a small, well-checked diff over a large, clever one. This guide
describes the rules that keep the engine trustworthy.

By contributing you agree that your work is released under the GNU General
Public License version 3 or any later version, the licence of the project.

## Build

The engine is plain Rust with no external crate dependencies. The graphical
interface adds the vendored Raven library and the Vulkan headers:

```sh
# Debian / Ubuntu
sudo apt install cmake gcc libx11-dev libvulkan-dev

# Fedora
sudo dnf install cmake gcc libX11-devel vulkan-headers

# Arch
sudo pacman -S --needed base-devel cmake libx11 vulkan-headers

cargo build --workspace --release --locked
```

The binaries are written to `target/release/`:

- `vanish-buster` — command line;
- `vanish-buster-gui` — Raven window.

`Cargo.lock` is committed. Do not add a dependency to the engine without a
discussion; the zero-crate core is a feature, not an accident. The interface
already depends on the vendored Raven binding, and that is the only GUI
dependency.

## Before you open a pull request

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked
cargo test --workspace --all-targets --locked
```

`--all-targets` is required: the vendored Raven binding has a doc comment that
is not a compilable example, so a plain `cargo test --workspace` fails on a
doctest that is not ours to fix.

If you changed the interface, also run:

```sh
XDG_RUNTIME_DIR=/tmp/vanish-runtime \
XDG_STATE_HOME=/tmp/vanish-state \
./target/release/vanish-buster-gui --headless --selftest
```

If you changed a backend, run its container test locally when Docker is
available, or describe in the pull request which distribution you tested and
what the package manager reported. A parser unit test is not a substitute for
one real removal in a disposable VM.

## Rules of the engine

These are not style preferences. A change that breaks one of them is not
accepted.

1. **Safety lives in the engine.** Protection is applied while a backend parses
   a package, and it is checked again in the removal pipeline. Never move a
   check into the window or the command line: a script must not be able to
   bypass it.
2. **No shell.** Commands are argument vectors (`Cmd`). Never build a command
   string and never pass user input through a shell. Put `--` before the names
   when the tool supports it.
3. **Validate every name.** `safety::validate_package_name` runs before a name
   reaches a command. Spaces are data; path separators, control characters,
   quotes and shell metacharacters are not.
4. **Ask the real package manager.** Do not edit a package database, and do not
   delete a file that a distribution package owns behind the package manager's
   back.
5. **Preview first.** A removal or cleanup must be able to say what it will do
   before it does it. If the tool cannot name the whole transaction, mark the
   preview incomplete. Do not invent a list.
6. **One transaction per backend.** Several names from one package manager go
   into one command when that tool accepts several names. Two backends are two
   transactions.
7. **User files go to the Trash.** Never `rm -rf` a folder in the home. Use
   `Cmd::to_trash`, which writes a freedesktop trash entry. Re-check the folder
   immediately before the move: it may have been claimed by a new installation,
   replaced by a link, or become a mount point.
8. **Refuse rather than guess.** An ambiguous name, an unknown Flatpak scope, a
   missing preview and a changed cleanup list are all refusals, not reasons to
   pick a default.
9. **No privilege bypass.** `sudo` on the command line and `pkexec` in the
   window are the only ways to obtain root. A missing tool is an error, not a
   reason to run unprivileged.
10. **Bound the wait.** A system-changing command has the 30-minute removal
    deadline. A change that adds a new long-running command must use the same
    helper, not a bare `wait`.
11. **A file stays under 400 lines.** No new file may reach 400 lines. A file
    that is already longer is grandfathered, but a change must not make it
    longer: extract the part being changed into a small module instead. Split
    along a real boundary (a parser, a classifier, a dialog), never at an
    arbitrary line number. `cargo test --test rules` checks the limit: new
    files must stay under 400 lines, and grandfathered files may only shrink.
12. **Test in an isolated worktree.** Nothing is accepted on the strength
    of a test run next to the edit. Put every change — repair, feature or
    documentation rule — in its own worktree, run the checks of the previous
    section there, and merge only after they are green. A change to the
    interface also runs the headless self-test in that worktree.

## Adding a backend

See [docs/backends.md](docs/backends.md) for the full contract. In short:

1. implement `Backend` and register it in `src/backends/mod.rs`;
2. read the inventory without the network where possible;
3. derive `auto` from the tool's own explicit-package data, never from a
   description;
4. apply protection while parsing;
5. produce an exact preview when the tool can, and `complete: false` when it
   cannot;
6. implement cleanup only when the tool can list the packages first;
7. add the source icon and the translated label;
8. add parser, command-shape, protection and cleanup tests.

Do not add a backend that calls a web API, a proprietary store, or a helper
that needs a daemon the user did not install.

## The interface

- The layout is one Raven window built from XML. Use the existing components
  and the existing state rather than a new window.
- The state mutex is held for short changes only. A package manager runs in a
  worker thread and returns through `Rtask_post`; never block the UI thread on
  a child process.
- A worker answer carries a sequence number. Drop an answer that belongs to a
  dialog the user already closed.
- Closing the window must end the process in every freedesktop environment. Do
  not remove the `CLOSING` flag, the exit guard, or the `Removal` RAII marker
  around a system-changing command.
- A screenshot in a pull request must come from the current build. Use Xvfb
  `:99`; never use or disturb `:0.0`.

## Translations

The window has thirty languages in `gui/src/i18n_data.rs`, generated from one
table. `gui/src/i18n.rs` holds the source strings and their keys.

- Keep the key and the English source string stable; a changed source string
  invalidates every translation of it.
- Do not insert right-to-left or bidirectional control characters into a
  translation. The layout direction is a property of the language, not of the
  text.
- Use Western digits `0`-`9` in every language.
- Keep placeholders (`{}`, `{total}`) exactly as they are, and in a form that
  reads correctly in the target language.
- A missing cell falls back to English; an empty cell is not a translation.
- Arabic, Urdu and Persian switch the window to right-to-left. Test the
  dialog, the table and the header in that direction.

The command line has English and Arabic only; it shares the source strings with
the window so that a message cannot drift between the two.

## Documentation

Update the relevant document with the code:

- [docs/architecture.md](docs/architecture.md) — module boundaries and flow;
- [docs/backends.md](docs/backends.md) — backend contract and per-backend
  behaviour;
- [docs/safety.md](docs/safety.md) — protection, drivers, kernels, Trash,
  orphans;
- [docs/cli.md](docs/cli.md) — commands, options, JSON, exit status;
- [docs/testing.md](docs/testing.md) — test layers and the desktop checklist;
- [docs/dependencies.md](docs/dependencies.md) — build and runtime
  requirements;
- [packaging/README.md](packaging/README.md) — build and release packaging;
- `README.md` — the user-facing summary;
- `SECURITY.md`, `SUPPORT.md` and `CHANGELOG.md` — the policy pages.

A change to a command, an option, a JSON field, a settings key or a file path
is a documentation change too.

## Commits

- One subject line in the imperative mood: `Fix the Flatpak scope check`, not
  `Fixed` or `Fixes`.
- The body says why, and names the behaviour that changed. A diff that fixes a
  bug should name the reproduction.
- Keep a safety fix separate from a refactor when possible, so the fix can be
  reviewed and reverted on its own.
- Do not commit build output (`target/`, `dist/`), temporary screenshots, or
  the local reference material (`comparison/`, `review/`, `unin`,
  `opencode.json`, `.opencode/`).

## Packaging changes

Packaging is part of the product: every format installs the same staged tree.
If you add a file to `packaging/stage.sh`, check that the deb, RPM, Arch,
Alpine, snap, AppImage and tarball all carry it.

The release workflow runs only on a `v*` tag and checks that the tag matches
`Cargo.toml`. `VANISH_STRICT=1` turns a packager that runs and fails into an
error instead of a warning; a missing tool is still skipped on a workstation,
and the release workflow builds the other formats in their distribution
containers. The checksum job runs after every distribution job, so
`SHA256SUMS` covers the published bytes.

Test a package in the distribution it belongs to, not only on the machine that
built it. A `.deb` that installs on Ubuntu can still carry a wrong dependency
name for Fedora; that is why the openSUSE RPM is built in openSUSE.

## Reporting a security problem

Do not open a public issue with a working exploit. Use the private security
advisory of the repository when it is available, or contact the maintainer
directly. Include the version, the distribution, the backend, the exact
command and what happened. A proof of concept that removes a protected package
or escapes the name validation is the most valuable report.

## Licence

VanishBuster is free software under the GNU General Public License, version 3
or any later version. See [LICENSE](LICENSE).
