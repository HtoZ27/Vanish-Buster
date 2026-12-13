# Third-party notices

VanishBuster is distributed under the GNU General Public License, version 3 or
any later version. See [LICENSE](LICENSE) and [NOTICE.md](NOTICE.md).

This page is the inventory of every third-party component that is compiled
into a VanishBuster binary or shipped in a release archive, the license that
covers it, and the file that carries the license text. It applies to the
`.deb`, the Fedora and openSUSE RPMs, the Arch package, the Alpine package,
the Snap, the AppImage and the portable tarball, because all of them are built
from the same staged tree.

## Inventory

| Component | Version | License | Copyright | Used in | Bundled |
|---|---|---|---|---|---|
| Raven | 0.3.1 | Apache-2.0 | 2026 Oscar Soirey | the graphical interface, statically linked | yes |
| Roboto Regular (subset) | Raven 0.3.1 copy | Apache-2.0 | the Roboto authors | default font of the window, embedded | yes |
| Roboto Mono Regular (subset) | Raven 0.3.1 copy | SIL OFL 1.1 | 2015 The Roboto Mono Project Authors | fixed-width font, embedded | yes |
| Noto Sans, Noto Sans Arabic, Noto Sans Bengali, Noto Sans Devanagari, Noto Sans Gujarati, Noto Sans Gurmukhi, Noto Sans Tamil, Noto Sans Telugu, Noto Sans Thai (Regular faces) | fonts-noto-core static faces, installed under `share/fonts/vanish-buster` | SIL OFL 1.1 | the Noto Project Authors | script faces the renderer searches for by file name | yes |
| stb_truetype | 1.26 | MIT or public domain | 2009-2021 Sean Barrett | glyph outlines and rasterization | yes |
| stb_image | 2.30 | MIT or public domain | 2017 Sean Barrett | PNG, JPEG, BMP and TGA decoding | yes |
| nanosvg and nanosvgrast | copy of November 2026 | zlib | 2013-14 Mikko Mononen | SVG parsing and rasterization | yes |
| Wayland protocol descriptions | Raven 0.3.1 copy | MIT | 2008-2012 Kristian Høgsberg, 2010-2012 Intel, 2011 Benjamin Franzke, 2012 Collabora | generated Wayland platform header | yes |
| Rust standard library | the toolchain that built the release | MIT or Apache-2.0 | the Rust Project Developers | statically linked into both binaries | yes |

The vendored Raven tree lives in [vendor/raven](vendor/raven/). It is the
Raven 0.3.1 source tree with four local changes, each marked with a
"Local addition" comment where it sits: the Rust binding builds the static
C library with CMake on a fresh checkout; a table cell and a list row can
carry an icon texture asked of the application (`Rtable_set_cell_icon_callback`,
`Rlist_view_set_item_icon_callback`), which 0.3.1 dropped; a check box in a
right-to-left layout puts its mark on the right, where reading starts; and
the header bar keeps its buttons on the platform side instead of being
mirrored a second time.
Raven documents its own modifications to stb and nanosvg in
[vendor/raven/THIRD_PARTY.md](vendor/raven/THIRD_PARTY.md).

The Roboto and Roboto Mono files are subsets: Basic Latin, Latin-1
Supplement, Latin Extended-A and a few punctuation marks, with hinting
removed. They are modified versions of the original fonts, redistributed
under the same licenses.

The Rust standard library is linked into every Rust binary. Its full
attribution file is copied from the release toolchain to
[licenses/Rust-COPYRIGHT-library.html](licenses/Rust-COPYRIGHT-library.html).

## Runtime libraries that are not bundled

These libraries are provided by the distribution and are opened at run time.
They are not part of a VanishBuster archive:

| Library | License | Why it is present |
|---|---|---|
| glibc | LGPL-2.1-or-later | the C runtime of the binaries |
| libgcc_s | GPL-3.0-or-later WITH GCC-exception-3.1 | the compiler runtime |
| libX11 | MIT | the X11 window of the interface |
| Vulkan loader | Apache-2.0 | finds the Vulkan driver of the window |
| libwayland-client, libxkbcommon, libdecor | MIT | opened when Raven runs on Wayland |
| the package managers | their own licenses | called as programs, never linked |

VanishBuster calls `apt`, `dnf`, `yum`, `zypper`, `pacman`, `apk`, `flatpak`,
`snap`, `dpkg` and `rpm` as external commands. Those programs remain under
their own licenses and are not modified or redistributed by this project.

## Build-only components that are not distributed

| Component | License | Why it is present |
|---|---|---|
| Vulkan-Headers | Apache-2.0 or MIT | compiles the Vulkan backend of Raven |
| glslang, when the shaders are rebuilt | Apache-2.0 | compiles the SPIR-V shaders |
| CMake | BSD-3-Clause | builds the Raven archive |
| the C compiler and the Rust toolchain | their own licenses | build the binaries |

None of these files is placed in a release archive.

## License texts

Every text below is shipped in the release archives under
`share/doc/vanish-buster/licenses/`. In an installed system the folder is
usually `/usr/share/doc/vanish-buster/licenses/`, `/usr/share/licenses/vanish-buster/`
on Arch and Alpine, or the same tree inside the Snap and the AppImage.

| File | Covers |
|---|---|
| [Raven-Apache-2.0.txt](licenses/Raven-Apache-2.0.txt) | Raven |
| [Raven-NOTICE.txt](licenses/Raven-NOTICE.txt) | the NOTICE file of Raven |
| [Roboto-Apache-2.0.txt](licenses/Roboto-Apache-2.0.txt) | Roboto |
| [Roboto-Mono-OFL-1.1.txt](licenses/Roboto-Mono-OFL-1.1.txt) | Roboto Mono |
| [stb-MIT-public-domain.txt](licenses/stb-MIT-public-domain.txt) | stb_truetype and stb_image |
| [nanosvg-zlib.txt](licenses/nanosvg-zlib.txt) | nanosvg |
| [wayland-protocols-MIT.txt](licenses/wayland-protocols-MIT.txt) | the Wayland protocol descriptions |
| [Rust-MIT.txt](licenses/Rust-MIT.txt) and [Rust-Apache-2.0.txt](licenses/Rust-Apache-2.0.txt) | the Rust standard library |
| [Rust-COPYRIGHT-library.html](licenses/Rust-COPYRIGHT-library.html) | the complete attribution of the Rust standard library |
| [Noto-OFL-1.1.txt](licenses/Noto-OFL-1.1.txt) | the bundled Noto script fonts |

## What the licenses require

- **Apache-2.0 (Raven, Roboto).** A copy of the license must travel with the
  work, the NOTICE file of Raven must be kept, and modified files must be
  marked. The Raven NOTICE is copied verbatim; the local build-script change
  is described above and in the file itself.
- **SIL OFL 1.1 (Roboto Mono, the bundled Noto faces).** The license text
  must travel with the font, and the font may not be sold by itself.
  VanishBuster ships them inside the program, not as a separate font
  product. The bundled Noto faces cover the Latin, Arabic, Indic and Thai
  scripts of the thirty interface languages; the CJK faces are left to the
  system, whose CJK packages ship the statically named files the renderer
  searches for.
- **MIT and zlib (stb, nanosvg, Wayland).** The copyright notice and the
  permission notice must be included in copies of the software. They are in
  the files listed above and in the release archives.
- **MIT or Apache-2.0 (Rust standard library).** The Rust Project Developers
  are credited, and both license texts are included.
- **GPL-3.0-or-later (VanishBuster).** The complete corresponding source is
  the repository at <https://github.com/HtoZ27/vanish-buster>. A release is
  built from the tag named in its version.

## Keeping the inventory current

A change to the vendored Raven tree, to a font, or to the way a binary is
linked is a change to this page. When Raven is updated:

1. copy its `LICENSE`, `NOTICE`, `THIRD_PARTY.md` and the licenses of its
   `third_party/` folder again;
2. update the versions in the table above;
3. rebuild one package and check that `share/doc/vanish-buster/licenses/`
   still carries every file;
4. run `packaging/build-all.sh <version>` and inspect the tarball with
   `tar tzf` before publishing.

The release workflow runs `packaging/stage.sh`, so a file that is missing from
the staged tree is missing from every format at once.
