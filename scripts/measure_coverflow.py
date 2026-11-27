"""Measure the coverflow row in a screenshot or a concept-art image.

    python3 scripts/measure_coverflow.py <image> [more images...]

Reports the numbers the composition is tuned against, so a change can be checked
without being able to look at the frame:

* the **case band** — where the tallest case starts and where the floor line it
  stands on sits, as fractions of the frame height. That is what decides how much
  room is left underneath for the title and the action row;
* the **row span** — how much of the frame's width the row occupies, which is
  what "the row fills the window" means;
* the **selection's width**, from the run of columns that all start at the top of
  the band.

Everything is reported as a fraction of the frame, so a 1672x941 concept art and
a 1280x720 screenshot can be compared directly.

What it cannot do is count the cases: packed in a coverflow their edges touch and
their far ends sit within a few pixels of each other, so the count comes from
`visible_cases` — logged at startup and pinned by a test — rather than from the
pixels.

Needs numpy and Pillow (see scripts/fetch_test_art.sh for the venv).
"""

import sys

import numpy as np
from PIL import Image


def edge_profile(grey: np.ndarray) -> np.ndarray:
    """Absolute brightness change between neighbouring rows, per pixel."""
    dy = np.zeros_like(grey)
    dy[:-1, :] = np.abs(np.diff(grey, axis=0))
    return dy


def case_band(grey: np.ndarray) -> tuple[int, int]:
    """(top of the tallest case, floor line) in rows.

    Read from the middle of the frame, where the selected case stands. Its body
    is much brighter than the backdrop above it, and the floor is where the body
    stops and the (dimmer) reflection begins — the steepest drop in the column's
    brightness after the case's own peak.
    """
    height, width = grey.shape
    middle = grey[:, int(width * 0.42) : int(width * 0.58)].mean(axis=1)

    # Smooth over about 2% of the height, so one dark patch of artwork cannot be
    # mistaken for the end of the case.
    window = max(3, int(height * 0.02))
    smoothed = np.convolve(middle, np.ones(window) / window, mode="same")

    backdrop = smoothed[: int(height * 0.10)].mean()
    lit = np.flatnonzero(smoothed > backdrop * 1.35)
    if not lit.size:
        return 0, height - 1
    top = int(lit[0])

    # The floor: the steepest drop below the case's peak, in the stretch where a
    # floor line can plausibly be — above the title card's own dark band.
    search_from = top + int(height * 0.10)
    search_to = int(height * 0.66)
    drop = -np.diff(smoothed[search_from:search_to])
    if not drop.size:
        return top, height - 1
    floor = search_from + int(np.argmax(drop))
    return top, floor


def silhouette(grey: np.ndarray, top: int, floor: int) -> np.ndarray:
    """Top edge of the row, one value per column, in rows.

    For each column, the top edge is the first strong *upward* brightness step
    between a little above the tallest case and the floor line. Reading the
    first one rather than the strongest one is what keeps the artwork's own
    detail out of the answer.
    """
    height, width = grey.shape
    start = max(1, int(top - height * 0.06))
    edge = edge_profile(grey)
    threshold = np.percentile(edge[start:floor], 99.0)

    ys = np.full(width, -1)
    for x in range(width):
        column = edge[start:floor, max(0, x - 1) : x + 2].mean(axis=1)
        hits = np.flatnonzero(column > threshold)
        if hits.size:
            ys[x] = start + int(hits[0])
    return ys


def row_columns(grey: np.ndarray, top: int, floor: int) -> np.ndarray:
    """Brightness lift per column: the case band against the backdrop above it.

    A column belongs to the row if its band is clearly brighter than the empty
    backdrop higher up the frame, which is far steadier than looking for edges —
    the artwork is full of edges, and the thin end of the row is not.
    """
    height, width = grey.shape
    band = grey[top:floor].mean(axis=0)
    backdrop = grey[: max(4, int(height * 0.10))].mean(axis=0)
    return band - backdrop


def main() -> None:
    for path in sys.argv[1:]:
        grey = np.asarray(Image.open(path).convert("RGB")).astype(np.float32).mean(axis=2)
        height, width = grey.shape
        print(f"=== {path}  {width}x{height}  aspect {width / height:.3f}")

        top, floor = case_band(grey)
        print(
            f"  case band      top {top:4d} ({top / height:.3f})"
            f"   floor {floor:4d} ({floor / height:.3f})"
            f"   height {(floor - top) / height:.3f} of the frame"
        )

        lift = row_columns(grey, top, floor)
        is_case = lift > 6.0
        columns = np.flatnonzero(is_case)
        if not columns.size:
            print("  no row found")
            continue

        print(
            f"  row spans      x {columns[0] / width:.3f}..{columns[-1] / width:.3f}"
            f"  ({columns.size / width:.1%} of the columns carry a case)"
        )

        # The selection: the widest run of columns within 60% of the row's
        # strongest lift. The rows of cases either side are dimmer and turned
        # away, so this finds the case standing in front of the row.
        strong = lift > lift.max() * 0.6
        longest, current = 0, 0
        for filled in strong:
            current = current + 1 if filled else 0
            longest = max(longest, current)
        print(
            f"  selection      {longest} px wide = {longest / width:.3f} of the"
            f" frame"
        )


if __name__ == "__main__":
    main()