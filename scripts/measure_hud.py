"""Measure the interface in a concept-art image or a screenshot.

    python3 scripts/measure_hud.py <image> [more images...]

The interface lives in the margins — the middle of the frame is the coverflow —
so this looks at the top and bottom bands, picks out the pixels clearly brighter
than the backdrop around them, and reports each element's bounding box, size,
number of text lines and colour.

Boxes are given as a fraction of the frame as well as in pixels, which is the
point: run it on the concept art and on a screenshot, and the differences are
the parts of the interface that have not been matched yet. The fractions convert
to pixels at any window size.
"""

import sys

import numpy as np
from PIL import Image

# Where to look, as fractions of the frame: badge and counter along the top,
# title and the rows beneath it along the bottom.
REGIONS = {
    "top-left": (0.00, 0.00, 0.35, 0.20),
    "top-right": (0.65, 0.00, 1.00, 0.20),
    "bottom-left": (0.00, 0.72, 0.30, 1.00),
    "bottom-centre": (0.30, 0.72, 0.70, 1.00),
    "bottom-right": (0.70, 0.72, 1.00, 1.00),
}


def analyse(path: str) -> None:
    image = Image.open(path).convert("RGB")
    width, height = image.size
    rgb = np.asarray(image, dtype=np.float32)
    grey = rgb.mean(axis=2)
    print(f"=== {path}  {width}x{height}  aspect {width / height:.3f}")

    for name, (x0, y0, x1, y1) in REGIONS.items():
        rows = slice(int(height * y0), int(height * y1))
        cols = slice(int(width * x0), int(width * x1))
        patch = grey[rows, cols]
        if not patch.size:
            continue

        # Text, not glow: bright *and* carrying edges. Brightness alone finds the
        # backdrop's own band of light, and around the bottom of the frame it
        # finds the cases' reflections as well, which are both bright and
        # detailed; requiring a local edge as well as brightness at least keeps
        # the smooth glow out of the answer.
        edges = np.zeros_like(patch)
        edges[:, :-1] += np.abs(np.diff(patch, axis=1))
        edges[:-1, :] += np.abs(np.diff(patch, axis=0))
        mask = (patch > patch.mean() + 0.8 * patch.std()) & (
            edges > edges.mean() + 0.5 * edges.std()
        )
        if mask.sum() < 20:
            print(f"  {name:14} no text-like detail "
                  f"(mean {patch.mean():.0f}, max {patch.max():.0f})")
            continue

        hit_rows = np.where(mask.any(axis=1))[0]
        hit_cols = np.where(mask.any(axis=0))[0]
        top, bottom = int(height * y0) + hit_rows[0], int(height * y0) + hit_rows[-1]
        left, right = int(width * x0) + hit_cols[0], int(width * x0) + hit_cols[-1]
        lines = 1 + int(np.sum(np.diff(hit_rows) > 3))
        colour = rgb[rows, cols][mask].mean(axis=0)

        print(f"  {name:14} x {left:4}-{right:<4} y {top:3}-{bottom:<4} "
              f"= {right - left + 1:4}x{bottom - top + 1:<3}px  "
              f"lines {lines}  colour {colour.round(0)}")
        print(f"  {'':14} fractions x {left / width:.3f}-{right / width:.3f} "
              f"y {top / height:.3f}-{bottom / height:.3f}"
              f"   -> 1280x720: x {left / width * 1280:.0f}-{right / width * 1280:.0f} "
              f"y {top / height * 720:.0f}-{bottom / height * 720:.0f}")


def main() -> None:
    for path in sys.argv[1:]:
        analyse(path)
        print()


if __name__ == "__main__":
    main()
