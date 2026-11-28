"""Measure the backdrop in a screenshot or a concept-art image.

    python3 scripts/measure_backdrop.py <image> [more images...]

What a backdrop has to get right is how much light it puts behind the cases: too
dark and they float in an unlit room, too bright and it stops reading as a
backdrop at all. The wave in `assets/shaders/wave_backdrop.wgsl` is tuned against
these numbers rather than against an eye, the same way the rest of the
presentation is.

Reports, for the strip across the top of the frame and for the frame as a whole:

* the **median luminance** — what the tuning is judged on. The concept art's sky
  measures 52 over the top of the frame, where the first attempt at the backdrop
  came out at 24: that difference is what "the cases are floating in a room half
  as lit as the one they were drawn in" means as a number;
* the **90th percentile**, which is a ribbon's own level rather than its peak;
* the **brightest 1%**, which is the peak itself: the concept art's band of light
  reaches 132, and the wave's brightest ribbon should land in the same place.

The top strip is the top 18% of the frame. The cases' tops sit at 20.4% (pinned
by `visible_cases` and the composition tests), so above that is backdrop and
nothing else, bar the badge and the counter — which is why the median is the
number to read and not the mean.

Needs numpy and Pillow (see scripts/fetch_test_art.sh for the venv).
"""

import sys

import numpy as np
from PIL import Image

# Luminance weights, Rec. 709.
LUMA = np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)

# How much of the top of the frame to measure: above the tops of the cases.
TOP_STRIP = 0.18


def measure(path):
    """The backdrop's numbers for one image, as a list of (label, value) rows."""
    image = Image.open(path).convert("RGB")
    pixels = np.asarray(image, dtype=np.float32)
    luminance = pixels @ LUMA

    rows = max(1, int(round(luminance.shape[0] * TOP_STRIP)))
    regions = [("top 18%", luminance[:rows]), ("frame", luminance)]

    results = []
    for label, region in regions:
        flat = region.reshape(-1)
        peak = np.sort(flat)[-max(1, flat.size // 100) :].mean()
        results.append(
            (
                label,
                float(np.median(flat)),
                float(np.percentile(flat, 90)),
                float(peak),
            )
        )
    return image.size, results


def main(argv):
    for path in argv:
        try:
            size, results = measure(path)
        except (OSError, ValueError) as error:
            print(f"{path}: {error}")
            continue

        print(f"\n{path}  ({size[0]}x{size[1]})")
        print(f"  {'':9} {'median':>8} {'p90':>8} {'brightest 1%':>13}")
        for label, median, p90, peak in results:
            print(f"  {label:9} {median:8.1f} {p90:8.1f} {peak:13.1f}")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__)
        raise SystemExit(2)
    main(sys.argv[1:])
