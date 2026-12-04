# Assets

The box art is the one thing not to redistribute:

- **The sleeves** — `assets/textures/gamecube/<slug>/` and `assets/textures/ps2/<slug>/`,
  one `wrap.jpg` per game (a flattened case: front, spine and back side by side) with a
  `wrap.uv` sidecar saying which part of it each face uses. They are scans of **third-party
  copyrighted material**, used as test assets, and committed on purpose: a clone has
  nothing to render without them and the web demo has nothing to serve. Replace them with
  your own scans, or a properly licensed source, before distributing anything.
  `scripts/fetch_test_art.sh [gamecube|ps2]` downloads and composes them (it needs Pillow
  and numpy), and the library in `src/library.rs` follows the artwork — the folder name is
  what links the two.
- **The console badges** — `assets/textures/platforms/`, the consoles' own marks, with
  their own note beside them. A console with no badge is drawn with its name in the menu
  typeface instead. `scripts/prepare_badges.py` writes the badge-sized copies the app
  loads, from the masters beside them.
- **The action icons** — `assets/textures/icons/`: Feather, MIT, with the licence beside
  them. The SVGs are the originals and the app loads the PNGs, because Bevy has no SVG
  loader — `scripts/rasterise_icons.py` is what rasterises one into the other.
- **The input prompts** — `assets/textures/input/`: a prompt for every button of every pad
  someone might plug in, five families and several styles each, one 128 px square apiece.
- **The covers** — `covers/gametdb/` and `covers/libretro/` under the user's data directory,
  fetched from GameTDB and libretro-thumbnails by the app, keyed by console, region and title id
  (or name), with the scanned shelf cached beside them as `library.json` and the libretro index
  under `covers/libretro/index/`. GameTDB's are flattened cases and wrap around the case;
  libretro-thumbnails' are the front alone and cover only its front face. Like the sleeves they
  are third-party copyrighted material; unlike them they are never committed and are filled per
  user on a start. See [Getting started](getting-started.md#covers-and-the-shelf-cache).
- **The settings** — `settings.json` and the generated `settings.schema.json`, under the user's
  data directory beside the covers and the scanned shelf. A file an older build left in `assets/`
  is moved over on the first start.
- **The titles** — `assets/title-db/ps2-titles.csv`, the names of every PlayStation 2 disc by
  serial, `GameID;Name;Region;…`. A list of names rather than artwork, so it is committed with
  the source and read from beside `assets/`; a serial it does not have keeps its title id.
- **The typeface** — Poppins, in `assets/fonts/`, SIL Open Font License, committed with
  its licence text. Drop another font in and point `FONT_REGULAR` / `FONT_BOLD` at it.

`concept-art/` holds the reference the look is honed against.

---

[← Back to the README](../README.md)