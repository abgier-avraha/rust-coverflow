"""Turn the downloaded scan into the textures the launcher expects.

    python3 prepare_test_art.py <front.jpg> <out_dir>

Produces:
    cover.png  - the front cover at native scan resolution (used for the front
                 panel, and mirrored on the back as a placeholder)
    spine.png  - a narrow gradient spine derived from the cover's left edge,
                 standing in until a real spine scan is wired up
"""

import pathlib
import sys

from PIL import Image

SPINE_W = 48
SPINE_H = 1024


def main() -> None:
    src = pathlib.Path(sys.argv[1])
    out = pathlib.Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)

    cover = Image.open(src).convert("RGB")
    cover.save(out / "cover.png")
    print(f"cover.png  {cover.width}x{cover.height}")

    # Average the cover's leftmost sliver per row, then stretch it into a spine.
    band = cover.crop((0, 0, max(1, cover.width // 25), cover.height))
    column = band.resize((1, SPINE_H), Image.BILINEAR)
    spine = column.resize((SPINE_W, SPINE_H), Image.NEAREST)
    spine.save(out / "spine.png")
    print(f"spine.png  {spine.width}x{spine.height}  (derived placeholder)")


if __name__ == "__main__":
    main()
