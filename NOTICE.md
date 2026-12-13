# Notices

VanishBuster
Copyright (C) 2026 HtoZ27 and the VanishBuster contributors

VanishBuster is free software: you can redistribute it and/or modify it under
the terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version. See [LICENSE](LICENSE).

This file and [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) carry the
attribution notices that must travel with the program. A redistribution of a
binary, a package or a release archive must keep both files and the
[licenses](licenses/) folder next to them.

## The project

VanishBuster is an uninstaller for Linux. It is not affiliated with any
distribution, package manager, desktop environment or software vendor. The
name of a package manager is used only to say where a package came from.

The project contains no telemetry, no analytics and no network service. The
command line and the package-manager layer use no external Rust crates.

## Third-party components

The graphical interface links the vendored Raven library. Raven and the
components compiled into it keep their own copyright and license:

| Component | License | Notice |
|---|---|---|
| Raven 0.3.1 | Apache-2.0 | Copyright 2026 Oscar Soirey |
| Roboto (subset, embedded font) | Apache-2.0 | Copyright the Roboto authors |
| Roboto Mono (subset, embedded font) | SIL OFL 1.1 | Copyright 2015 The Roboto Mono Project Authors |
| Noto Sans families (bundled script fonts, installed under `share/fonts`) | SIL OFL 1.1 | Copyright the Noto Project Authors |
| stb_truetype 1.26 | MIT or public domain | Copyright 2017 Sean Barrett |
| stb_image 2.30 | MIT or public domain | Copyright 2017 Sean Barrett |
| nanosvg / nanosvgrast | zlib | Copyright 2013-14 Mikko Mononen |
| Wayland protocol descriptions | MIT | Copyright the Wayland and X.Org authors |
| Rust standard library | MIT or Apache-2.0 | Copyright the Rust Project Developers |

The complete inventory, the version of every component, the file that carries
its license text and the runtime libraries that are not bundled are listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Package-manager icons

The pictures under [assets/sources](assets/sources/) identify APT/DPKG,
DNF/RPM, openSUSE/Zypper, Arch/Pacman, Alpine/APK, Flatpak, Snap, AppImage and
programs installed by hand. The marks are the trademarks or registered
trademarks of their respective projects and are used only to identify which
package manager owns a package. Their use does not imply endorsement by those
projects. The artwork is not covered by the GPL of this program.

## The VanishBuster artwork

The VanishBuster name, the logo and the files under
[assets/icons](assets/icons/) are Copyright (C) 2026 HtoZ27 and are distributed
under the GNU General Public License version 3 or any later version, together
with the rest of the project.

The water background of the social card at
[site/assets/og.png](site/assets/og.png) is derived from a texture supplied by
the maintainer and is distributed under the same license as the rest of the
artwork. The source example images are not part of the repository and are not
shipped in any package.
