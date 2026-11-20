# Package-manager icons

`original/` holds the icon of each package manager exactly as it was
supplied: a 256x256 PNG with an opaque, near-black rounded square behind the
artwork.

Everything the binary embeds lives one folder up. Those files are the same
pictures with that square removed; the edge is feathered and the color is
un-premultiplied, so the glow of an icon sits on a light card as well as on
the dark one. The artwork is then cropped to its visible pixels and scaled
back to 256x256, so the logo fills the size the window asks for. The screen
of a terminal, the hole of a gear and the pupil of the chameleon stay opaque
because they are enclosed by the artwork.

After replacing a file in `original/`, regenerate the embedded copies:

```sh
python3 assets/sources/make_transparent.py
```

The script needs Pillow. It is not part of the build: the PNGs are committed,
so a machine that builds VanishBuster needs no Python and no image library.
