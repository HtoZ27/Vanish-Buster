#!/usr/bin/env python3
"""Give the package-manager icons a transparent background.

The supplied pictures are fully opaque: every pixel has an alpha of 255 and
the artwork sits on a near-black rounded square. The window draws the icons
over cards of eight themes, light and dark, so that square is not part of the
program.

The background is removed from the border inward, through the pixels that are
close to the color of the border. A pixel that is dark but enclosed by the
artwork -- the screen of a terminal, the hole of a gear, the pupil of the
chameleon -- is kept: it belongs to the picture, not to the background. The
edge of the removed area is feathered and its color is un-premultiplied, so
the glow of the icon survives on a light card without a black fringe.

`original/` holds the pictures exactly as they were supplied. This script
reads them and writes the transparent copies next to itself, which are the
ones the binary embeds (`gui/src/source_icons.rs`).

Requires Pillow. Run from any directory:

    python3 assets/sources/make_transparent.py
"""

from collections import deque
from pathlib import Path
from statistics import median

from PIL import Image, ImageFilter

HERE = Path(__file__).resolve().parent
ORIGINAL = HERE / "original"

# How far a pixel may be from the background color and still count as
# background. The glow of the artwork is brighter than this and stays.
THRESHOLD = 45

# Flatpak's picture carries a dark purple panel behind the cube. The panel is
# part of the supplied artwork, not a shadow: on a light card it reads as a
# black square. A higher threshold reaches through it while the bright edges
# of the cube stop the fill.
THRESHOLDS = {"flatpak.png": 110}

# The width of the soft edge, in pixels of the 256x256 picture.
FEATHER = 1.0


def background(pixels, width, height):
    """The color of the frame around the picture."""
    border = [
        pixels[x, y]
        for y in range(height)
        for x in range(width)
        if x < 12 or y < 12 or x >= width - 12 or y >= height - 12
    ]
    return tuple(median(pixel[i] for pixel in border) for i in range(3))


def reachable(pixels, width, height, limit):
    """The pixels of the background, from the border inward.

    A pixel is part of the background when its brightest channel is less than
    `limit` above the same channel of the background color. The fill starts
    at the border, so a dark detail that the artwork encloses is never
    reached and never removed.
    """
    color = background(pixels, width, height)
    difference = [
        [
            max(
                pixels[x, y][0] - color[0],
                pixels[x, y][1] - color[1],
                pixels[x, y][2] - color[2],
            )
            for x in range(width)
        ]
        for y in range(height)
    ]
    candidate = [
        [difference[y][x] < limit for x in range(width)] for y in range(height)
    ]
    removed = [[False] * width for _ in range(height)]
    queue = deque()

    for x in range(width):
        for y in (0, height - 1):
            if candidate[y][x] and not removed[y][x]:
                removed[y][x] = True
                queue.append((x, y))
    for y in range(height):
        for x in (0, width - 1):
            if candidate[y][x] and not removed[y][x]:
                removed[y][x] = True
                queue.append((x, y))

    while queue:
        x, y = queue.popleft()
        for nx, ny in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
            if 0 <= nx < width and 0 <= ny < height:
                if candidate[ny][nx] and not removed[ny][nx]:
                    removed[ny][nx] = True
                    queue.append((nx, ny))
    return color, removed


def clear(path, destination):
    picture = Image.open(path).convert("RGB")
    width, height = picture.size
    pixels = picture.load()
    color, removed = reachable(pixels, width, height, THRESHOLDS.get(path.name, THRESHOLD))

    mask = Image.new("L", (width, height), 255)
    mask_pixels = mask.load()
    for y in range(height):
        for x in range(width):
            if removed[y][x]:
                mask_pixels[x, y] = 0
    mask = mask.filter(ImageFilter.GaussianBlur(FEATHER))
    mask_pixels = mask.load()

    result = Image.new("RGBA", (width, height))
    result_pixels = result.load()
    for y in range(height):
        for x in range(width):
            alpha = mask_pixels[x, y] / 255.0
            if alpha <= 0.001:
                result_pixels[x, y] = (0, 0, 0, 0)
                continue
            # The picture is the artwork over the background color. Dividing
            # the difference by the alpha gives the color the artwork has
            # when it is laid over another background.
            channels = [
                max(0, min(255, round(color[i] + (pixels[x, y][i] - color[i]) / alpha)))
                for i in range(3)
            ]
            result_pixels[x, y] = (*channels, round(alpha * 255))

    # The removed square leaves empty space around the artwork. Cropping to
    # the visible pixels and scaling back lets the logo itself fill the size
    # the window asks for, instead of drawing a small logo in a large tile.
    bounds = result.getchannel("A").getbbox()
    if bounds:
        left, top, right, bottom = bounds
        pad = round(max(right - left, bottom - top) * 0.06)
        left = max(0, left - pad)
        top = max(0, top - pad)
        right = min(width, right + pad)
        bottom = min(height, bottom + pad)
        result = result.crop((left, top, right, bottom)).resize(
            (width, height), Image.Resampling.LANCZOS
        )

    result.save(destination, optimize=True)
    kept = width * height - sum(sum(row) for row in removed)
    print(f"{path.name}: {kept} of {width * height} pixels kept")


def main():
    for path in sorted(ORIGINAL.glob("*.png")):
        clear(path, HERE / path.name)


if __name__ == "__main__":
    main()
