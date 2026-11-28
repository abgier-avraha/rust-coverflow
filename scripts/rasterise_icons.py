"""Rasterise the action icons from SVG into the PNGs the app loads.

    python3 scripts/rasterise_icons.py

Bevy has no SVG loader — its image loaders are the raster formats — so the icons in
`assets/textures/icons/` are converted here and the app loads the PNGs written
beside them.

They are drawn at four times the size they are shown at and then resampled down,
which is the same idea as the four samples per pixel the procedural icons used to
take: the SVG renderer anti-aliases, and the extra texels are that anti-aliasing
carried into the smaller image. Drawn at the display size directly they would come
out coarser, and drawn larger and left larger they would be resampled by Bevy —
whose default sampler is nearest, which is a decimation rather than a blur.

`currentColor` — which means "whatever colour the surrounding text is", and a file
on disk has no surrounding text — is replaced with white, so each icon is a white
mask and the row can tint it the way it tints everything else.

The icons are from Feather (https://feathericons.com), which is MIT licensed; see
`assets/textures/icons/LICENCE.txt`.

Needs svglib and reportlab, in the same venv as the other scripts:

    python3 -m venv .venv && .venv/bin/pip install Pillow numpy svglib
"""

import io
import pathlib

from PIL import Image
from reportlab.graphics import renderPM
from svglib.svglib import svg2rlg

# How big the icons are shown, in pixels. Kept in step with `ICON_SIZE` in
# `src/theme.rs` by hand, because one is Rust and one is Python.
SIZE = 32
# The icons' own viewBox, in its units, and the supersampling factor.
VIEWBOX = 24.0
OVERSAMPLE = 4


def rasterise(path):
    """One SVG as a white mask at SIZE, written beside it."""
    source = path.read_text().replace("currentColor", "white")

    drawing = svg2rlg(io.StringIO(source))
    scale = SIZE * OVERSAMPLE / VIEWBOX
    drawing.scale(scale, scale)
    drawing.width *= scale
    drawing.height *= scale

    # On black, so the alpha comes out of the render's own brightness: a white
    # stroke on black anti-aliases to grey, and grey is exactly the coverage a mask
    # wants. Asking the renderer for a transparent background instead leaves it to
    # reportlab, which is less predictable than measuring the coverage directly.
    buffer = io.BytesIO()
    renderPM.drawToFile(drawing, buffer, fmt="PNG", bg=0x000000, dpi=72)
    buffer.seek(0)

    big = Image.open(buffer).convert("L")
    mask = big.resize((SIZE, SIZE), Image.LANCZOS)

    icon = Image.new("RGBA", (SIZE, SIZE), (255, 255, 255, 0))
    icon.putalpha(mask)
    png = path.with_suffix(".png")
    icon.save(png)
    return png


def main():
    icons = pathlib.Path(__file__).resolve().parent.parent / "assets" / "textures" / "icons"
    for path in sorted(icons.glob("*.svg")):
        print(f"{path.name} -> {rasterise(path).name}")


if __name__ == "__main__":
    main()
