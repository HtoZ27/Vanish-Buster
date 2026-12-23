# Command line

The `vanish-buster` binary is the companion of the graphical interface. It
offers the same package inventory, previews, removals and cleanup for scripts
and for systems without a display. The window is the primary interface; the
command line is complete enough to use on its own.

```text
vanish-buster [global options] [command] [arguments]
```

With no command, an interactive picker opens on a terminal. A first argument
that is not a known command is treated as a package name, so
`vanish-buster firefox` removes Firefox.

## Commands

| Command | Aliases | What it does |
|---|---|---|
| *(none)* | | Interactive picker; shows applications, not libraries or dependencies |
| `list [filter]` | `ls` | List installed packages, grouped by backend |
| `search <query>` | `find` | Search name, display name, removal identifier and description |
| `info <name>` | `show` | Show the details and protection of one package |
| `remove <name>...` | `rm`, `uninstall` | Preview, confirm and remove packages |
| `purge <name>...` | | Same as `remove --purge` |
| `clean` | `autoremove` | Remove unused dependencies reported by the package manager |
| `history` | `log` | Show the last 200 recorded operations |
| `history clear` | | Empty the history file |
| `backends` | `env` | Show every supported backend and whether it is available |
| `help` | `-h`, `--help` | Show the help text |
| `version` | `-V`, `--version` | Show the version |

`purge` and `clean` are front ends for the same engine calls the window uses.
They are not separate implementations.

### `list`

```sh
vanish-buster list
vanish-buster list firefox
vanish-buster list --all
vanish-buster list --backend apt --json
```

`list` hides packages that were installed automatically as dependencies; use
`--all` to include them. The optional filter is a case-insensitive substring of
the name, display name, removal identifier or description. Every prefix of the
command line after `list` is joined with spaces, so a filter that contains a
space works when it is quoted:

```sh
vanish-buster list "nvidia driver"
```

A backend that fails to answer is reported as a warning; the other backends
still list their packages. In `--json` mode the warning goes to standard error
so that standard output remains one JSON document.

### `search`

`search` uses the same filter as `list`. It requires a query. Like `list`, it
hides dependencies unless `--all` is given.

### `info`

`info` resolves a name exactly as a removal would:

1. an exact name, display name or removal identifier;
2. the same comparison ignoring case;
3. a substring of any of them.

A name that matches packages in several backends is refused, and the message
names the identifiers and the `--backend` option that disambiguates it. A name
that matches two installed versions or architectures of one backend is refused
with the exact identifiers to use. `info` shows dependencies even without
`--all`, because its job is to describe the installation.

### `remove` and `purge`

```sh
vanish-buster remove firefox
vanish-buster remove --dry-run firefox
vanish-buster remove -y firefox thunderbird
vanish-buster purge firefox
vanish-buster remove --deps -y firefox
```

The steps are:

1. every name is resolved to exactly one installation;
2. a protected package stops the command before a preview is printed;
3. a library, driver or dependency produces a warning, not a refusal;
4. the preview of every backend is printed: the exact commands, the packages
   the transaction takes with it, the optional unused dependencies, the home
   folders that will move to the Trash, and an "incomplete" warning when the
   tool cannot name the whole transaction;
5. with `--dry-run`, the command stops here and changes nothing;
6. otherwise it asks once (unless `--yes`) and runs one transaction per
   backend.

`--yes` skips the question, never the checks. A protected package is refused
even with `-y`.

One backend is one transaction. Five packages from APT are passed to one
`apt-get` invocation; a package from APT and one from Flatpak are two
transactions, because they are two independent installations.

If a removal fails, the command continues with the other backends, records the
failure in the history and exits with status 1.

### `clean`

`clean` is the package-manager cleanup: unused dependencies that the package
manager itself reports. It is **not** the home-orphan scanner of the graphical
interface, and it is not the old-kernel dialog.

```sh
vanish-buster clean
vanish-buster clean --dry-run
vanish-buster clean --json --dry-run
vanish-buster clean --json --yes
```

The plan is read, shown, and read again immediately before execution. If the
list changed between the question and the answer, that backend is refused and
nothing is removed.

- APT: `apt-get -s autoremove -y`, then `apt-get remove` of the chosen names.
- DNF: `dnf repoquery --unneeded`, then `remove` of the chosen names.
- Pacman: `pacman -Qdtq`, then `-R` of the chosen names.
- Zypper: `zypper packages --unneeded`, then `remove` of the chosen names.
- Flatpak: `flatpak uninstall --unused` in each installation scope.
- YUM: refused. YUM cannot show the list before it removes, and the command
  does not autoremove blind.
- APK and Snap: no cleanup plan; they are skipped.

`--json` runs without a question, so it requires `--yes` unless `--dry-run` is
also given. A JSON caller gets one document and the package-manager output is
captured instead of being mixed into it.

### `history` and `history clear`

```sh
vanish-buster history
vanish-buster history --json
vanish-buster history clear
vanish-buster history clear --json
```

The history is a tab-separated file at
`$XDG_STATE_HOME/vanish-buster/history.log` (or
`~/.local/state/vanish-buster/history.log`). Each line holds a UTC timestamp,
the action (`remove` or `clean`), the backend, the package names, the result
(`ok` or `failed`) and a detail message. Successes and failures are both
recorded. `history` shows the last 200 entries, oldest first. `history clear`
removes the file; `--json` prints `{"cleared":true}`.

### `backends`

```sh
vanish-buster backends
vanish-buster backends --json
```

The text form prints every backend id, its label and whether its tool exists.
The JSON form is:

```json
{"backends":[{"id":"apt","label":"APT / DPKG (Debian, Ubuntu, Mint)","available":true}]}
```

A backend can be present but not the native RPM frontend of the distribution.
`available` is the answer that matters: it is the same answer `--backend`
uses.

## Options

| Option | Meaning |
|---|---|
| `-b, --backend <id>` | Limit the work to one ecosystem. Repeatable. |
| `-a, --all` | Include packages installed as dependencies. |
| `-p, --purge` | Also remove configuration and home data where the backend supports it. |
| `--deps` | Remove dependencies that become unused, where the backend supports it. |
| `-y, --yes` | Do not ask for confirmation. |
| `--dry-run` | Show the plan and change nothing. |
| `--json` | Machine-readable output for the commands that have one. |
| `--no-color` | Disable colours. |
| `--lang <code>` | Interface language. The command line has English and Arabic; the window has thirty. |
| `-h, --help` | Help. |
| `-V, --version` | Version. |

Options may appear before or after the command. `--lang=ar` and
`--backend=apt` are accepted as well. An unknown option is an error.

`--backend` accepts `apt`, `dnf`, `yum`, `pacman`, `zypper`, `apk`, `flatpak`,
`snap`, `appimage` and `manual`. An id that is not detected on the machine is
an error, not an empty result. `manual` is always available, because it reads
the file system.

`--deps` is meaningful for `remove` and `purge`. `clean` always removes the
unused-dependency set; it does not need the flag.

`--purge` means different things by backend, and the preview says which:

| Backend | What `--purge` adds |
|---|---|
| APT | `apt-get purge` (configuration in `/etc`) and home data moved to the Trash |
| Pacman | `-n` (do not save configuration files) and home data |
| APK | `--purge` (modified configuration files) and home data |
| Flatpak | `~/.var/app/<id>` moved to the Trash after the application is gone |
| Snap | only suppresses the automatic snapshot; snap removes revisions and data anyway |
| DNF, YUM, Zypper | the package manager has no separate purge; home data moves to the Trash |
| AppImage, manual | home data and the launcher |

## JSON output

The JSON writer is small and deliberate: no dependency, no pretty printing,
one line, and every string escaped. The commands with a JSON form are `list`,
`search`, `info`, `backends`, `clean`, `history` and `history clear`.

### Packages

`list`, `search` and `info` print:

```json
{
  "packages": [
    {
      "name": "firefox",
      "display": "firefox",
      "native_id": "firefox",
      "arch": "amd64",
      "version": "128.0",
      "backend": "apt",
      "description": "Mozilla Firefox web browser",
      "size_kb": 245760,
      "auto": false,
      "protected": false,
      "warning": false,
      "kind": "application",
      "protected_reason": null,
      "warning_reason": null,
      "origin": "ubuntu",
      "path": null
    }
  ]
}
```

- `native_id` is the exact argument that removes this installation; for RPM it
  can be a NEVRA or `name.arch`.
- `auto` is true for a package installed as a dependency.
- `protected` is the hard refusal; `warning` is the soft warning.
- `kind` is `essential`, `driver`, `library`, `dependency` or `application`.
- `path` is set for a file-based application.

`info` can return more than one package when a name is a substring; the array
shape is the same. A name that exists in two backends is refused before the
JSON is printed.

### Clean

`clean --json --dry-run` prints the plan:

```json
{
  "clean": [
    {
      "backend": "apt",
      "label": "APT / DPKG",
      "commands": ["apt-get remove -y -- libfoo1"],
      "packages": ["libfoo1"],
      "complete": true
    }
  ],
  "errors": []
}
```

`clean --json --yes` prints the same preview plus the result of every backend:

```json
{
  "clean": [],
  "errors": [],
  "results": [
    {"backend": "apt", "success": true, "detail": ""}
  ]
}
```

A backend that could not produce a plan appears in `errors`; its reason is not
hidden. A failed command appears in `results` with `"success":false` and the
captured detail.

### History

`history --json` prints an array:

```json
[
  {
    "time": "2026-11-26T09:14:03Z",
    "action": "remove",
    "backend": "apt",
    "packages": ["firefox"],
    "result": "ok",
    "detail": ""
  }
]
```

`history clear --json` prints `{"cleared":true}`.

## Exit status

| Status | Meaning |
|---|---|
| `0` | Success; a dry run; a cancellation; `list`/`search` found nothing; help or version |
| `1` | Usage error, unknown backend/option, package not found, ambiguous name, protected package, package-manager failure, cleanup failure, history I/O error |

A cancellation is not a failure: the user said no, and the program did what was
asked. A partial removal (one backend succeeded, another failed) exits 1 and
the history records both.

`confirm` reads standard input. When standard input is not a terminal, it
returns "no" instead of waiting, so a script that forgets `--yes` cancels
safely rather than hanging.

## Environment

| Variable | Used for |
|---|---|
| `XDG_CONFIG_HOME` | Settings directory (default `~/.config`) |
| `XDG_STATE_HOME` | History directory (default `~/.local/state`) |
| `XDG_RUNTIME_DIR` | Single-instance socket of the window; forwarded to a system Flatpak |
| `XDG_DATA_HOME` | Trash directory |
| `HOME` | Home data folders and file-based backends |
| `APPIMAGE` | The running AppImage, which is never removed by itself |
| `LANG`, `LC_*` | Not used for parsing; the package managers are asked with `LC_ALL=C` where a table is parsed |

The command line has no configuration file of its own and does not read
`settings.conf`; the window owns the settings. The history is shared by both
interfaces.

## Examples

```sh
# What is installed, without the dependency noise
vanish-buster list

# All NVIDIA packages, including dependencies
vanish-buster list --all nvidia

# Is Firefox installed, and from where?
vanish-buster info firefox

# What would a purge do?
vanish-buster purge --dry-run firefox

# Remove one package without a question
vanish-buster remove -y sl

# Remove two packages from the same backend in one transaction
vanish-buster remove -y sl cowsay

# Only the Flatpak installation of an application
vanish-buster remove --backend flatpak -y org.mozilla.firefox

# The package manager's unused dependencies, shown first
vanish-buster clean --dry-run

# A JSON inventory for a script
vanish-buster list --json | jq '.packages[] | select(.kind == "driver") | .name'
```

## Differences from the window

- The window has the old-kernel dialog and the home-orphan scanner. The command
  line has neither: `clean` is the package-manager cleanup only.
- The window has thirty languages and right-to-left layout. The command line
  has English and Arabic, selected with `--lang`.
- The window remembers the language and theme. The command line does not.
- The window removes several packages after one confirmation card that names
  all of them. The command line prints one preview per backend and asks once.
- The window streams the output of the package manager into a panel. The
  command line inherits the terminal, except in `clean --json`, where the
  output is captured to keep the document valid.
