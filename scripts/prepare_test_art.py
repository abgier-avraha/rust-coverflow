"""Turn the downloaded scans into the wrap-around artwork the launcher expects.

    python3 prepare_test_art.py <scan_dir> <out_dir>

`scan_dir` must contain `front.jpg`, `back.jpg` and `spine.jpg`.

Produces:
    wrap.png  - the printed sleeve laid flat as back | spine | front, with the
                panels at their true relative widths
    wrap.uv   - the normalised U boundaries of those panels, so the renderer can
                map each face of the case onto the right part of the image
"""

import pathlib
import sys

from PIL import Image

# Printed size of a GameCube sleeve, in millimetres. The front scan is used at
# its native resolution, so these only set the relative widths.
FRONT_MM = 130.0
SPINE_MM = 14.0
BACK_MM = 130.0


def main() -> None:
    scans = pathlib.Path(sys.argv[1])
    out = pathlib.Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)

    front = Image.open(scans / "front.jpg").convert("RGB")
    back = Image.open(scans / "back.jpg").convert("RGB")
    spine = Image.open(scans / "spine.jpg").convert("RGB")

    # The front panel is the measuring stick: keep it as-is and scale the others
    # to the same millimetres-per-pixel.
    px_per_mm = front.width / FRONT_MM
    height = front.height
    front_px = front.width
    spine_px = round(SPINE_MM * px_per_mm)
    back_px = round(BACK_MM * px_per_mm)
    size = (back_px + spine_px + front_px, height)

    wrap = Image.new("RGB", size)
    wrap.paste(back.resize((back_px, height), Image.LANCZOS), (0, 0))
    wrap.paste(spine.resize((spine_px, height), Image.LANCZOS), (back_px, 0))
    wrap.paste(front.resize((front_px, height), Image.LANCZOS), (back_px + spine_px, 0))
    wrap.save(out / "wrap.png")

    spine_start = back_px / size[0]
    front_start = (back_px + spine_px) / size[0]
    (out / "wrap.uv").write_text(
        "# Normalised U boundaries of the back | spine | front panels in wrap.png.\n"
        "# Written by scripts/prepare_test_art.py - keep the two in sync.\n"
        f"{spine_start:.6f} {front_start:.6f}\n"
    )

    print(f"wrap.png  {size[0]}x{size[1]}  (back {back_px} | spine {spine_px} | front {front_px})")
    print(f"wrap.uv   spine starts at u={spine_start:.4f}, front at u={front_start:.4f}")


if __name__ == "__main__":
    main()
