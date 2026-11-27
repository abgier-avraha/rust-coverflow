"""Turn downloaded box scans into the wrap-around artwork the launcher expects.

    python3 prepare_test_art.py <scan_dir> <out_dir>

Every `<slug>.jpg` in `scan_dir` must be a *flattened case* scan: the front,
spine and back of an American GameCube case lying side by side in one image.
That is how the Internet Archive "…-gc-hiresscans" items store them, and the
aspect ratio gives it away - a flattened case is (135 + 14 + 135) mm across by
190 mm tall, so 1.495:1, and those scans measure 1.50:1.

For each scan it writes:

    <slug>/wrap.jpg - the sleeve laid flat as back | spine | front, with the
                      panels at their true relative widths
    <slug>/wrap.uv  - the normalised U boundaries of those panels, so the
                      renderer knows which part of the image belongs to which
                      face of the case

If a game comes out with its back cover on the front, add its slug to FLIP and
run it again: nothing is re-downloaded, the split is just re-applied. The
generated .uv file can also be nudged by hand - it is read at runtime.
"""

import pathlib
import sys

import numpy as np
from PIL import Image

# Printed size of a GameCube sleeve in millimetres. The image is only ever
# rescaled uniformly, so these just fix the relative panel widths.
FRONT_MM = 135.0
SPINE_MM = 14.0
BACK_MM = 135.0

SPINE_START = FRONT_MM / (FRONT_MM + SPINE_MM + BACK_MM)
FRONT_START = (FRONT_MM + SPINE_MM) / (FRONT_MM + SPINE_MM + BACK_MM)

# A flattened case is this shape. Scans differ by a percent or so from it - a
# sliver of background, a case not laid perfectly square - which moves the panel
# split by about as much and does not matter. Anything further out than
# TOLERANCE has been cropped badly (or is not a flattened case), and then the
# split below would be visibly wrong, so say so rather than quietly produce a
# misaligned wrap.
FLAT_ASPECT = (FRONT_MM + SPINE_MM + BACK_MM) / 190.0
TOLERANCE = 0.02

# Tall enough that a hero case still looks sharp on a 4K screen, small enough
# that twelve of them stay a sane download.
TARGET_HEIGHT = 1600

# Slugs whose front and back come out the wrong way round. The split is normally
# decided by the barcode on the back cover, which is a certainty; on a scan too
# poor to show one it falls back to how much fine detail a panel carries. If a
# game still lands the wrong way round, list its slug here to swap its two wide
# panels and run the script again.
FLIP: set[str] = set()


# A barcode is about 6% of a panel's height. Anything shorter than this is not
# one, and then the detail measure below has to decide instead.
BARCODE_ROWS = 12


def detail(panel: Image.Image) -> float:
    """Mean gradient magnitude: how much small print the panel carries."""
    grey = panel.convert("L")
    wide, tall = grey.size
    # Quarter resolution is plenty for a density estimate and keeps this quick.
    grey = np.asarray(grey.resize((wide // 4, tall // 4), Image.BOX), dtype=np.float32)
    across = np.abs(np.diff(grey, axis=1)).mean()
    down = np.abs(np.diff(grey, axis=0)).mean()
    return float(across + down)


def barcode_band(panel: Image.Image) -> tuple[int, float]:
    """Height and vertical position of the barcode-like band in a panel.

    A barcode is the one mark printed on a back cover and nowhere else, so it
    settles which of the two wide panels is the back - and, because it sits near
    the bottom of the case, it also catches a scan stored upside down.

    Bars are vertical and about 40% of the panel wide, so along a barcode row
    the horizontal gradient is high *within a window that width* while the
    vertical gradient stays low, because every row repeats the same bars.
    Measuring the window rather than the whole row is the whole trick: averaged
    across the panel the bars drown in the flat artwork beside them.
    """
    # Full resolution: halving it merges neighbouring bars, which halves the
    # horizontal gradient the test looks for and makes BARCODE_ROWS meaningless.
    pixels = np.asarray(panel.convert("L"), dtype=np.float32)

    def windowed(gradient: np.ndarray) -> np.ndarray:
        """Per row, the strongest mean gradient across a 40% wide window."""
        span = max(8, int(gradient.shape[1] * 0.4))
        cumsum = np.cumsum(np.pad(gradient, ((0, 0), (1, 0))), axis=1)
        return (cumsum[:, span:] - cumsum[:, :-span]).max(axis=1) / span

    horizontal = windowed(np.abs(np.diff(pixels, axis=1)))
    vertical = windowed(np.abs(np.diff(pixels, axis=0)))
    horizontal = horizontal[: len(vertical)]

    bars = (horizontal > 1.6 * np.median(horizontal)) & (vertical < 0.7 * np.median(vertical))
    longest = current = end = 0
    for index, hit in enumerate(bars):
        current = current + 1 if hit else 0
        if current > longest:
            longest, end = current, index
    return longest, end / max(1, len(bars))


def main() -> None:
    scans = pathlib.Path(sys.argv[1])
    out = pathlib.Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)

    found = sorted(scans.glob("*.jpg"))
    if not found:
        print(f"error: no scans in {scans}", file=sys.stderr)
        raise SystemExit(1)

    print(f"{'slug':24} {'scan':>11}  {'aspect':>6} {'wrap':>9}  back is")
    for scan in found:
        slug = scan.stem
        image = Image.open(scan).convert("RGB")
        width, height = image.size

        aspect = width / height
        deviation = abs(aspect - FLAT_ASPECT) / FLAT_ASPECT
        if deviation > TOLERANCE:
            print(f"error: {slug} is {width}x{height}, aspect {aspect:.3f} against "
                  f"{FLAT_ASPECT:.3f} for a flattened case, {deviation * 100:.1f}% out "
                  f"- crop it to the case first")
            raise SystemExit(1)

        # Cut the flattened case into its three panels.
        spine_a = round(width * SPINE_START)
        spine_b = round(width * FRONT_START)
        left = image.crop((0, 0, spine_a, height))
        spine = image.crop((spine_a, 0, spine_b, height))
        right = image.crop((spine_b, 0, width, height))

        # Which wide panel is the back? A barcode on it settles the question;
        # failing that, the busier panel is the back, since a back cover is
        # dense with screenshots, bullets and legal text while a front is one
        # big illustration.
        left_detail, right_detail = detail(left), detail(right)
        left_bars, left_at = barcode_band(left)
        right_bars, right_at = barcode_band(right)
        by_barcode = max(left_bars, right_bars) >= BARCODE_ROWS
        if by_barcode:
            left_is_back = left_bars > right_bars
        else:
            left_is_back = left_detail > right_detail
        if slug in FLIP:
            left_is_back = not left_is_back
        back = left if left_is_back else right
        front = right if left_is_back else left
        at = left_at if left_is_back else right_at

        # Lay the sleeve out as back | spine | front.
        flat = Image.new("RGB", (width, height))
        flat.paste(back, (0, 0))
        flat.paste(spine, (back.width, 0))
        flat.paste(front, (back.width + spine.width, 0))
        wrap = flat.resize(
            (round(width * TARGET_HEIGHT / height), TARGET_HEIGHT), Image.LANCZOS
        )

        target = out / slug
        target.mkdir(parents=True, exist_ok=True)
        wrap.save(target / "wrap.jpg", quality=88, optimize=True)
        (target / "wrap.uv").write_text(
            "# Normalised U boundaries of the back | spine | front panels in wrap.jpg.\n"
            "# Written by scripts/prepare_test_art.py - keep the two in sync.\n"
            f"{SPINE_START:.6f} {FRONT_START:.6f}\n"
        )

        where = "left" if left_is_back else "right"
        how = "barcode" if by_barcode else "detail"
        note = ""
        if by_barcode and at < 0.5:
            note = "  <- barcode at the top: is this scan upside down?"
        elif not by_barcode:
            note = "  <- no barcode found, went by detail instead"
        off = f" ({deviation * 100:.1f}% out)" if deviation > 0.01 else ""
        print(f"{slug:24} {width:5}x{height:<5} {aspect:7.3f}{off:11} "
              f"{wrap.width:4}x{wrap.height:<4}  back is {where:5} by {how:7} "
              f"barcode {left_bars:3}/{right_bars:<3} at {at:4.2f}{note}")

    print(f"\n{len(found)} sleeves written to {out}")


if __name__ == "__main__":
    main()
