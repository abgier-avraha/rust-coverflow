"""Extract a numeric spec from a concept-art image.

    python3 measure_concept.py concept-art/1.png

Eyeballing a reference is how you end up guessing at fan angles and camera
heights. This prints what the renderer can actually be tuned against:

* an ASCII luminance profile, so the composition can be read as text;
* how wide the cases are, how far apart, and how fast they shrink;
* where the floor line sits and how strong the reflection under it is;
* the palette and the accent colour.

It is a rough instrument - concept art is a stylised render, not a
measurement - so treat the numbers as targets within a few percent.

Needs numpy and Pillow (see scripts/fetch_test_art.sh for the venv).
"""

import sys

import numpy as np
from PIL import Image

# One character per luminance bucket, dark to light.
RAMP = " .:-=+*#%@"


def runs(mask: np.ndarray) -> list[tuple[int, int]]:
    """(start, end) pairs for each run of True in a 1-D boolean mask."""
    edges = np.flatnonzero(np.diff(np.r_[False, mask, False].astype(np.int8)))
    return list(zip(edges[0::2], edges[1::2]))


def rgb(values: np.ndarray) -> str:
    return "(" + ", ".join(f"{v:3d}" for v in np.round(values).astype(int)) + ")"


def blocks(grey: np.ndarray, size: int) -> np.ndarray:
    """Coarse mean-brightness map: one value per `size` x `size` block."""
    h, w = grey.shape
    return grey[: h // size * size, : w // size * size].reshape(
        h // size, size, w // size, size
    ).mean(axis=(1, 3))


def ascii_row(row: np.ndarray, chars: int = 76) -> str:
    """A luminance profile for one row of block means, as text."""
    step = max(1, len(row) // chars)
    sampled = row[: len(row) // step * step].reshape(-1, step).mean(axis=1)
    return "".join(RAMP[min(9, int(v / 255.0 * 10))] for v in sampled)


def main() -> None:
    path = sys.argv[1]
    image = Image.open(path).convert("RGB")
    a = np.asarray(image).astype(np.float32)
    height, width, _ = a.shape
    grey = a.mean(axis=2)
    print(f"{path}: {width}x{height}, aspect {width / height:.3f}")

    # Work on a coarse brightness map, so pixel noise and HUD text cannot drive
    # the measurements.
    block = 8
    coarse = blocks(grey, block)
    rows, _ = coarse.shape

    # Three horizontal slices, as text. The cases should read as plateaus in the
    # middle one - which is also how the composition can be checked without
    # being able to see the image at all.
    print("\nluminance profile (' ' dark .. '@' bright, 76 characters wide)")
    for label, fraction in [("upper", 0.22), ("case band", 0.45), ("lower", 0.70)]:
        r = int(rows * fraction)
        print(f"  y={r * block:4d} {label:<10} |{ascii_row(coarse[r])}|")

    # Cases: runs brighter than the backdrop, across the row through their
    # middles. The cut is percentile based, because one specular highlight would
    # otherwise set the bar too high and reject everything.
    case_row = int(rows * 0.45)
    profile = coarse[case_row]
    dark = np.percentile(profile, 20)
    bright = np.percentile(profile, 90)
    cut = dark + 0.35 * (bright - dark)

    # Merge runs a few blocks apart: a dark case frame or a dim patch of artwork
    # should not split one case into two.
    found: list[list[int]] = []
    for start, end in runs(profile > cut):
        if found and start - found[-1][1] < 4:
            found[-1][1] = end
        else:
            found.append([start, end])
    found = [run for run in found if run[1] - run[0] > 3]

    centres = [((s + e) / 2) * block for s, e in found]
    widths = [(e - s) * block for s, e in found]
    print(f"\ncases on y={case_row * block}: {len(found)}")
    for (s, e), centre, size in zip(found, centres, widths):
        print(f"   x {s * block:5d}..{e * block:5d}   width {size:4d}   centre {centre:7.1f}")

    if len(centres) >= 2:
        gaps = np.diff(centres)
        step = np.asarray(widths[1:], dtype=float) / np.asarray(widths[:-1], dtype=float)
        print(f"centre spacing       {np.round(gaps, 1)}")
        print(f"spacing / width      {np.round(gaps / np.asarray(widths[:-1], float), 3)}")
        print(f"size step ratio      {np.round(step, 3)}")
        print("  (spacing/width near 1 means the cases nearly touch; a step ratio")
        print("   near 1 means neighbours barely shrink)")

    # The floor line is where the middle case stops standing, which says more
    # than a brightness gradient: these backdrops have no crisp horizon, only a
    # glow.
    floor = None
    if found:
        mid = found[len(found) // 2]
        column = coarse[:, mid[0] : mid[1] + 1].mean(axis=1)

        top = case_row
        while top > 1 and column[top] > cut:
            top -= 1
        floor = case_row
        while floor < rows - 2 and column[floor] > cut:
            floor += 1

        case_h = max(1, (floor - top) * block)
        case_w = widths[len(widths) // 2]
        print(f"\nfloor line           y={floor * block}  ({floor * block / height:.1%} down the frame)")
        print(f"middle case          {case_w}x{case_h} px   ratio {case_w / case_h:.3f}")
        print(f"  (a real case is {1.35 / 1.90:.3f} wide-to-tall; the concept is stylised, so expect drift)")

        # Reflection: how far below the floor the mirrored image stays clearly
        # brighter than the floor, and how bright it is.
        below = column[floor : min(rows, floor + (floor - top))]
        if below.size:
            case_level = column[max(0, top) : floor].mean()
            quiet = np.percentile(below, 20)
            lit = np.flatnonzero(below > quiet + (case_level - quiet) * 0.25)
            depth = (int(lit[-1]) + 1) * block if lit.size else 0
            print(f"reflection           {depth} px deep ({depth / case_h:.2f} of the case height)")
            if depth:
                level = below[: max(1, depth // block)].mean()
                print(f"reflection level     {level / max(1.0, case_level):.2f} of the case")

    # Palette, top to bottom, then the accent colour of the primary button.
    print("\npalette")
    marks = [("very top", int(height * 0.04)), ("case band", int(height * 0.32))]
    if floor is not None:
        marks.append(("just below floor", min(height - 1, floor * block + 24)))
    marks.append(("very bottom", int(height * 0.94)))
    for label, y in marks:
        print(f"   {label:<16} {rgb(a[y].mean(axis=0))}")

    foot = a[int(height * 0.78) :]
    purple = foot[:, :, 2] - foot[:, :, 1]
    py, px = np.unravel_index(int(np.argmax(purple)), purple.shape)
    patch = foot[max(0, py - 5) : py + 6, max(0, px - 5) : px + 6].reshape(-1, 3).mean(axis=0)
    print(f"accent               {rgb(patch)}  at ({px}, {py + int(height * 0.78)})")


if __name__ == "__main__":
    main()
