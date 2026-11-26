# Support

## Where to ask

- **Questions and bug reports:** <https://github.com/HtoZ27/vanish-buster/issues>
- **Security problems:** do not open a public issue; follow
  [SECURITY.md](SECURITY.md).
- **Documentation:** start at [docs/README.md](docs/README.md) or the
  [website](https://htoz27.github.io/Vanish-Buster/docs.html).

The project is maintained by one person. Answers are best effort; there is no
service-level agreement.

## Before opening an issue

1. Read the page that matches the problem: [command line](docs/cli.md),
   [backends](docs/backends.md), [safety](docs/safety.md) or
   [testing](docs/testing.md).
2. Check that the release is the latest one.
3. Run the self-test and keep the output:

   ```sh
   vanish-buster --version
   vanish-buster --headless --selftest
   ```

4. Reproduce the problem with the command line when possible. A CLI
   reproduction is easier to diagnose than a screenshot.

## What to attach

| Item | How |
|---|---|
| Version | `vanish-buster --version` |
| Distribution | `cat /etc/os-release` |
| Desktop | `printf '%s\n' "$XDG_CURRENT_DESKTOP" "$XDG_SESSION_TYPE"` |
| Backend | the package manager named in the window or `--backend` |
| Command | the exact command, or the clicks that led to the card |
| Output | the full message, with tokens and passwords removed |
| Self-test | the counts from `--headless --selftest` |
| Language and theme | only when the problem is visual |

Do not attach `~/.config/vanish-buster/settings.conf` if it contains a path you
consider private; the language and the theme are the only relevant values.

## What support cannot do

- Recover a package that was removed after the user confirmed it. Reinstall it
  with the package manager that owned it.
- Bypass polkit or run a removal as root on the user's behalf.
- Support a build that was modified locally or produced outside the release
  workflow.
- Promise that a distribution's package manager will keep working after its
  own repositories change.

## A useful bug report

A good report answers four questions: what did you select, what did the card
say would be removed, what command ran, and what happened instead. If the
answer is "the card named the package but I did not expect the dependency", the
report belongs in the documentation or the issue tracker, not in the security
process. If the answer is "the card did not name the package but it was
removed", that is a security report.
