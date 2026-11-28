"""Make badge-sized copies of the platform logos.

    python3 scripts/prepare_badges.py

The files in `assets/textures/platforms/` are masters, and several times the size
the badge draws them at: the GameCube lockup is 478 px wide where the badge is 168,
the PlayStation 2 wordmark 1781 where the badge is 261.

That would be harmless if the textures carried mipmaps, but Bevy 0.15 loads an image
at a single mip level and builds no chain for it — `ImageLoaderSettings` has no
option for one — so a sampler that asks for mipmaps is handed mip 0. A logo drawn
that way is resampled from the full-resolution image every frame, and its
letterforms come out hard and stepped rather than smooth.

So each master gets a copy at twice the size the badge draws it: twice, because a
display at 2x scale draws the badge at twice its logical size, and a copy at 1x
would then be magnified and soft. `library.rs` names the copies, and a test holds
each one to within 1x-2x of the box it is drawn in.

Needs Pillow:

    python3 -m venv .venv && .venv/bin/pip install Pillow numpy
"""

import pathlib

from PIL import Image

HERE = pathlib.Path(__file__).resolve().parent
PLATFORMS = HERE.parent / "assets" / "textures" / "platforms"

# master: (the size the badge draws it at) — the copies come out at twice these, and
# each pair has to be the master's own aspect ratio: the script checks.
BADGES = {
    "gc": (168, 37),
    "ps2": (167, 31),
}


def main() -> None:
    for name, (width, height) in BADGES.items():
        master = PLATFORMS / f"{name}.png"
        copy = PLATFORMS / f"{name}-badge.png"

        image = Image.open(master).convert("RGBA")

        # A box of the wrong shape would stretch the logo, and swapping a master for
        # one of a different shape is exactly how that happens — so say so here,
        # where the box is written down beside the file it belongs to, rather than
        # leaving it to be noticed on screen.
        master_aspect = image.width / image.height
        box_aspect = width / height
        if abs(box_aspect / master_aspect - 1.0) > 0.01:
            raise SystemExit(
                f"{name}: the drawn box is {width}x{height} = {box_aspect:.3f}:1 but "
                f"{master.name} is {image.width}x{image.height} = {master_aspect:.3f}:1. "
                f"Set the box to the file's shape — in BADGES here and in the "
                f"console's badge in src/library.rs — and run this again."
            )

        # LANCZOS because this is the one resample that decides how the badge's
        # edges look for good; everything after it is a texture fetch.
        image = image.resize((width * 2, height * 2), Image.LANCZOS)
        image.save(copy)

        print(f"{name}: master {Image.open(master).size} -> {copy.name} {image.size}")


if __name__ == "__main__":
    main()
