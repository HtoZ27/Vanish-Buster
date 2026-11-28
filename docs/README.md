# Documentation

These files are the reference for the project. The README is the short
introduction; this page is the map.

## Start here

| Page | What it answers |
|---|---|
| [README](../README.md) | What VanishBuster is, how to build it, and how to install it. |
| [Architecture](architecture.md) | How the workspace is split, what each module owns, and how a removal travels from the window or the command line to a package manager. |
| [Command line](cli.md) | Every command, option, JSON document and exit status. |
| [Backends](backends.md) | The backend contract, the exact command of each package manager, and the duplicate rules. |
| [Safety model](safety.md) | What is protected, how drivers and kernels are classified, and why user files go to the Trash. |
| [Dependencies](dependencies.md) | What is needed at build time and at run time, and what is deliberately absent. |
| [Testing](testing.md) | The Rust tests, the headless self-test, the distribution containers and the real-desktop checklist. |
| [Roadmap](roadmap.md) | What 0.5.0 already ships, the gaps that remain to 1.0, and the release milestones. |

## Operate

| Page | What it answers |
|---|---|
| [Packaging](../packaging/README.md) | How the deb, RPMs, Arch package, Alpine package, snap, AppImage and tarball are built, and what the release workflow does. |
| [Security policy](../SECURITY.md) | How to report a vulnerability and what the project promises. |
| [Support](../SUPPORT.md) | Where to ask for help and which diagnostics to attach. |
| [Changelog](../CHANGELOG.md) | What changed in each version. |
| [Contributing](../CONTRIBUTING.md) | Build, style, the safety rules of the engine and the commit conventions. |

## Legal

| File | What it covers |
|---|---|
| [LICENSE](../LICENSE) | GNU General Public License version 3 or any later version. |
| [NOTICE.md](../NOTICE.md) | The copyright of the project and the attribution that must travel with it. |
| [THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md) | Every bundled component, its version, its license and the file that carries the license text. |
| [licenses/](../licenses/) | The verbatim license texts of Raven, Roboto, Roboto Mono, stb, nanosvg, Wayland and the Rust standard library. |

## The website

The static site in [site/](../site/) is published with GitHub Pages. It links
to these files on GitHub instead of rendering a second copy, so a page cannot
silently drift from the repository. [site/README.md](../site/README.md)
describes how to preview and deploy it.

## A note about the test evidence

The distribution containers prove that the engine talks to the real package
manager. They cannot prove that the polkit dialog appears, that a Snap is
removed with its data, or that Arabic shaping works in the window. Those
checks are manual and are described in [testing.md](testing.md). A green
container run is not a claim that the desktop part works.
