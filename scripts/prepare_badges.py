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

# master: (the size the badge draws it at) — the copies come out at twice these.
BADGES = {
    "gc": (168, 37),
    "ps2": (261, 24),
}


def main() -> None:
    for name, (width, height) in BADGES.items():
        master = PLATFORMS / f"{name}.png"
        copy = PLATFORMS / f"{name}-badge.png"

        image = Image.open(master).convert("RGBA")
        # LANCZOS because this is the one resample that decides how the badge's
        # edges look for good; everything after it is a texture fetch.
        image = image.resize((width * 2, height * 2), Image.LANCZOS)
        image.save(copy)

        print(f"{name}: {Image.open(master).size} -> {image.size}  {copy.name}")


if __name__ == "__main__":
    main()
