# rust-coverflow

A cross-platform 3D emulation launcher with a realistic coverflow interface.

**Current state: prototype 5.** Twelve American GameCube releases in a
coverflow, built to match `concept-art/1.png`. Every case carries its own
scanned sleeve, and the selected case can be turned by hand to read its spine
and back.

Each case is generated procedurally in code (see `src/gamecube.rs`): a
square-cornered moulded plastic shell with chamfered faces, and a **wrap-around
printed sleeve** carrying front, spine and back in a single texture and covering
the whole face. Nothing else is modelled into the case and nothing sits on top of
it — the pocket, lip, plastic border, grip relief and shrink-wrap film the
earlier prototypes carried all read as clutter at coverflow distance, and have
gone.

Around them: a **fanned arc** on a **mirror floor** that reflects every case, a
**glowing blue backdrop**, a low camera with bloom and a slight depth of field,
and a HUD with the platform badge, library position, game title, details and
action pills.

No emulator integration and no database yet, and the action pills are decoration.

## Build & run

**This project is built for Windows and tested there.** `.cargo/config.toml`
makes `x86_64-pc-windows-gnu` the default target, so plain `cargo build` and
`cargo run` produce and launch a Windows `.exe`:

```bash
cargo run --release
# builds target/x86_64-pc-windows-gnu/release/rust-coverflow.exe, then runs it
```

`cargo run` works from WSL because WSL's binfmt interop executes the `.exe` on
the Windows host: the window opens on your desktop and Bevy's console output is
piped back into the terminal.

One-time setup on a fresh machine:

```bash
rustup target add x86_64-pc-windows-gnu
```

No Windows SDK, MSVC toolchain or `sudo` is required — the mingw-w64 toolchain
already on the machine does the linking.

The first build compiles the whole Bevy tree and takes a few minutes; later
builds take seconds.

### Stack size

`.cargo/config.toml` passes the linker `--stack 16777216`, reserving 16 MiB of
main-thread stack rather than mingw's 2 MiB default.

A startup frame here runs winit → wgpu → the Vulkan loader → the GPU driver. It
is deep enough that 2 MiB is not always enough, and when it is not the process
dies with nothing but `thread 'main' has overflowed its stack` on stderr, before
any logging or panic handling has been installed — which makes it look like a
crash in your own code. The flag costs address space only, none of it committed
until the stack grows into it. Check what a build actually got with:

```bash
python3 scripts/pe_stack.py target/x86_64-pc-windows-gnu/release/rust-coverflow.exe
```

> Note: running an exe that lives on a WSL share can execute a **stale** copy if
> Windows has it cached. If a rebuild seems to have had no effect, copy the exe
> to a new path before running it.

### Running the exe outside WSL

The binary is self-contained — `x86_64-w64-mingw32-objdump -p` shows it imports
only Windows system DLLs (no `libgcc_s_seh-1.dll` / `libwinpthread-1.dll`) — so
it can be copied anywhere and double-clicked. Copying it off the WSL filesystem
first avoids the slow `\\wsl.localhost\...` round-trip:

```
\\wsl.localhost\Ubuntu\home\rgba\projects\rust-coverflow\target\x86_64-pc-windows-gnu\release\rust-coverflow.exe
```


## Packaging a runnable folder

`scripts/package-windows.sh` builds, assembles `dist/rust-coverflow-win/` (exe
plus `assets/` plus a readme), and copies it to a native Windows folder:

```bash
./scripts/package-windows.sh
# dist/rust-coverflow-win/  and  C:\Users\<you>\Downloads\rust-coverflow-win\
```

Set `RC_WINDOWS_DEST` to change the destination, or to an empty string to keep
the result in `./dist` only.

## Where the app looks for assets

Bevy resolves `assets/` against the executable's own directory by default, which
is why an exe run straight out of `target/<triple>/release/` finds nothing. At
startup the app probes, in order:

1. `--assets <dir>`
2. the executable's directory (the packaged layout)
3. its ancestors, up to five levels (the `target/<triple>/release` dev layout)
4. `CARGO_MANIFEST_DIR` (set by `cargo run`)
5. the working directory

The first candidate that actually contains the first game's sleeve wins, and it
is handed to Bevy through `BEVY_ASSET_ROOT`. The chosen directory is logged, and
a `\\wsl.localhost\...` root is called out explicitly, because Windows reads
those shares slowly.

## The case model

`src/gamecube.rs` builds the case procedurally — no modelling tool needed, and
every dimension is a constant at the top of the file. Real GameCube inserts are
135 x 190 mm in a 14 mm shell, which in world units (1.0 = 10 cm) is
`1.35 x 1.90 x 0.14`.

* **Shell** — a rounded-rectangle profile lofted in Z, with the corner radius
  set to zero and the front and back faces chamfered, so it is a plain box with a
  bevelled edge. Both faces are flat, with nothing moulded into them.
* **Artwork** — one wrap-around sleeve mesh holding all three printed faces,
  inset by the chamfer and nothing more, so the sleeve covers the whole face and
  no plastic shows around it. The front and back are plain grids: the artwork is
  mapped straight across the face, so the whole image is used and nothing is
  cropped or squeezed into the corners — which is why the case is squared off,
  since a rounded corner would cut the artwork off. The spine is a strip that
  follows the case's left-hand profile out over the chamfers, so the sleeve reads
  as continuous around the opening edge. A short sidecar, `wrap.uv`, says where
  each panel starts in the texture, so the renderer does not hard-code any pixel
  offsets.

Geometry is covered by unit tests (winding direction, inset-independent point
counts, the sleeve reaching the edge of the face with the plastic behind it flat,
the spine wrapping the chamfers, and every mesh having consistent attributes).

## Presentation

The look follows `concept-art/1.png`:

* **Arc** — cases sit on a circle around the viewer, each turned to face them
  (`case_layout`). The sideways offset and the turn both stop at
  `ARC_MAX_ANGLE`; past that a case only recedes, so a long library never wraps
  around behind the camera. `case_layout` is pure, so this is unit-tested.
* **Composition** — the row is sized so that the tallest case occupies the same
  band of the frame as it does in the concept art. Measured with
  `scripts/measure_coverflow.py`: the concept's cases start 13.8% down the frame
  and stand on a floor line at 58.7%, a band 44.8% of the frame tall; here they
  start at 13.5% and stand at 57.2%, a band 43.8% tall. The gap underneath is
  what the title card and the action row live in.
* **Selection stands forward** — the selected case sits `SELECT_FORWARD` (0.45 m)
  in front of the arc. A case turned by hand sweeps a circle of its own diagonal,
  0.68 m, which is wider than the gap between neighbours; on the arc its corners
  went straight through the case beside it as soon as it was turned. A sweep test
  (`a_turned_case_never_cuts_into_its_neighbours`) checks every angle from -180°
  to 180° against the first neighbour.
* **How many cases fit** — the fan is laid out in world units, and both a case's
  size in pixels and the spacing between cases come from the camera's field of
  view rather than from the window, so a wider window reveals more of the same
  fan at the same sizes. The fan's own limit caps it: past `ARC_MAX_ANGLE` cases
  stop moving outwards, recede, and hide behind the case in front of them, which
  is why the count stops there. `visible_cases` reports **11 of the 12** in a
  16:9 window — the selection, five either side, the outermost a sliver at the
  frame's edge, which is what concept-art/1.png shows — and 5 in a 4:3 one. The
  startup log prints the count for the window you actually have, and a test holds
  both ends.
* **Mirror floor** — every case has a second, mirrored copy sitting under a
  translucent dark sheet (`reflect_in_floor`, `spawn_case`). The copies are
  flipped in Y, which is why the case materials are double sided, and they
  neither cast nor receive shadows. Mirroring is applied to the orientation too,
  not just the position: in the rotation's Y-X-Z angles the yaw is left alone
  while the tilt and roll are negated, so a case leaning back in the floor leans
  forward, and one turned sideways stays turned that way. This is far cheaper and
  more predictable than screen-space reflections, and it needs no environment
  map.
* **Backdrop** — a large sphere wearing `backdrop_texture`, a sky generated in
  code: a soft band of light above the horizon plus long diagonal streaks. No
  HDR asset required.
* **Lighting** — cool blue ambient, a warm key with cascades, a blue rim from
  behind to catch the case edges. The camera sits low, is HDR, and carries
  `Bloom::NATURAL`. The artwork is lit like printed paper — a low reflectance and
  a rough surface — and the ambient is kept low and *nearly neutral*, because
  ambient light multiplies the albedo: a saturated blue ambient and the blue rim
  were filtering the sleeves, and the selected case measured as carrying only 19%
  of its own scan's chroma, reading warm grey where the scan is vivid orange.
  With the tint taken out of the ambient (0.72/0.78/0.94 at 40), the reflectances
  lowered (0.12 at roughness 0.68) and the selection's emissive lift halved, the
  same measurement gives 56% of the chroma and 94% of the brightness.
* **Background** — one lit sphere behind the row. Measured over the top of the
  frame its luminance is a median of 46 against the concept art's 52, where it
  used to be 24: the cases were floating in a room half as lit as the one they
  were drawn in, and the glow that is supposed to silhouette the case edges was
  underexposed.
* **Depth of field** — the camera also carries a `DepthOfField` focused on the
  selected case, so the cases either side fall slightly soft. Measured against
  the same frame with the effect switched off, the selection keeps all of its
  detail while its neighbours lose 20-35% of theirs. The aperture is a strength
  knob rather than a physical one — the scene is metre-scale, so a real f-stop
  would show nothing at all; the comment in `setup` explains it.
* **Interface** — set in Poppins (see below) in the blue-white the concept art
  measures, with the top of the screen a touch brighter than the bottom, and the
  panels barely visible so it reads as light on the backdrop rather than as a row
  of boxes. F3 drops a debug readout in underneath, in monospace.
* **HUD** — platform badge top-left, `n / 12` top-right, then a centred title
  card with the game title, its genre/players/year (the `meta` field of each
  `Game`) and four action pills. Every dynamic piece goes through the `HudPart`
  enum, so one system updates all of it.
* **Margins and rhythm** — one margin, `HUD_MARGIN` (30 px), for the badge, the
  counter, the title card and the controls hint, and one text inset that the
  badge's padding produces. Gaps inside the card are 6 px (title to meta) and
  22 px (meta to the action row).
* **The title card sits on a scrim** — a vertical gradient, transparent at the
  top and dark at the bottom, behind the whole bottom block. The reflection of
  the selected case runs straight through that block, and measured over the
  brightest part of it the meta line fell to 1.99:1 — unreadable — with the
  controls hint at 2.03:1. With the scrim, and the two dimmest inks lifted, the
  worst case over each element's own row is 5.70:1 (title), 4.98:1 (meta),
  5.43:1 (hint) and 7.53:1 (pill labels), so every one of them clears AA against
  whatever game happens to be selected. The scrim's ramp starts at zero alpha on
  purpose: a hard top edge would show as a seam across the floor.
* **Text fades with the row** — `update_hud` still swaps the strings in one
  frame, but `HudFade` starts the card at zero and brings it back over 0.16 s, so
  the words arrive with the cases instead of ahead of them. Each element keeps
  its own colour in `HudInk`, so the fade restores that rather than guessing.
* **Action row** — Play, Details, Settings and Add to Favorites are built to one
  set of measurements: one width, one height, one 20 px icon slot, one gap
  between icon and label, and one gap between pills, packed to the left so the
  four icons line up in a column of even spacing rather than drifting with the
  length of each label. That is the arrangement concept-art/1.png uses — its
  icons sit evenly 0.122 of the frame width apart — so this is the same idea at
  the width the longest label needs.
* **Action states** — the pills are real `Button`s, and one system
  (`apply_action_row`) decides what all four look like, so they cannot drift
  apart. A pill at rest, hovered, focused and pressed each has its own fill, and
  hover and focus add an `Outline` ring — the ring is the whole cue for a player
  holding a pad, who has no pointer to follow. Tab and Shift+Tab walk the row and
  engage it, Enter or Space flashes the focused pill, and on a pad d-pad down
  engages the row so left and right move between pills instead of scrolling the
  library. The state table is pure (`pill_look`) and tested: no two states share
  a fill, pressing wins over everything, and every label clears AA against its
  own fill — the primary pill's fill is darker than the concept art's blue for
  exactly that reason, since white on the original measured 4.46:1.
  Bevy 0.15 cannot change the pointer icon (`CursorOptions` gained an icon field
  in 0.16), so the hover cue is the fill and the ring rather than a hand cursor.
* **Icons** — a play triangle, an info mark, a four-toothed gear and a star,
  drawn procedurally into 32 px masks (`icon_texture`) the way the backdrop is
  drawn, so they need no image assets and no glyphs the font might not carry.
  They are 32 px rather than 64 because they are shown at 20: at 64 the
  downscale threw away the four-sample anti-aliasing, and eight gear teeth came
  out four pixels apart, which reads as a knobbly ring. A smooth sampler
  (`smooth_sampler`) replaces Bevy's default nearest filter, and a test checks
  all four fill a similar area and keep their corners clear, because four icons
  drawn from four different bits of maths is exactly the sort of thing that
  silently comes out as a blob.

### Menu typeface

The HUD is set in **Poppins**, in `assets/fonts/`. It is a geometric sans whose
circular letterforms sit closest to the GameCube's rounded UI type among the
free families that ship separate regular and bold weights — Quicksand is the
nearer match in style, but it only ships as a variable font, which Bevy would
render at a single weight. Both files are SIL Open Font License, so they are
committed beside their licence text rather than fetched, and
`scripts/package-windows.sh` copies them out with the sleeves. To use another
typeface, drop a TTF or OTF into `assets/fonts/` and point `FONT_REGULAR` /
`FONT_BOLD` at it.

Text is not the only thing that moves smoothly: a case eases towards wherever
the drag or the stick puts it (`SETTLE_RATE`, raised to `DRAG_SETTLE_RATE` while
the mouse button is held), so the turn glides instead of snapping onto every
input event.

The debug overlay is the one exception to the typeface: it sets no `font` at
all, which selects the monospace FiraMono that Bevy compiles into the binary, so
its columns of numbers line up the way the padding in `format_debug_text`
assumes.

### Measuring the interface

`scripts/measure_hud.py` reports where an image's interface elements are: it
looks in the margins for pixels that are both bright *and* edged, then prints
each element's bounding box, its size, how many text lines it holds and its
colour — as fractions of the frame as well as in pixels.

Run it on `concept-art/1.png` and on a screenshot, and the fractions are
directly comparable whatever the two sizes, which is how this HUD was set: the
badge occupies x 0.03-0.14, y 0.05-0.10 of the frame against the concept art's
0.04-0.16, 0.05-0.10, the title came down from 40 px to 28 px to match a title
block measured at 259x28 px of a 1280x720 frame, and the counter dropped to 6-9%
down the frame where the concept art puts it.

It is a blunt tool with one real limitation worth knowing before trusting a
number: the cases themselves reach into the margins and are both bright and
detailed, so on a screenshot it reports the coverflow along with the interface,
and on the concept art it also picks up the backdrop's own band of light. Read
the numbers with that in mind and it still beats guessing.

### Measuring the row

`scripts/measure_coverflow.py` does the same for the 3D half of the frame: the
top of the tallest case, the floor line it stands on, how much of the frame's
width the row occupies, and how wide the selection is — again as fractions, so a
1672x941 concept art and a 1280x720 screenshot compare directly.

The floor line is found as the steepest drop in the middle column's brightness
after the case's peak, which is the boundary between the case and its dimmer
reflection; the row's extent comes from how much brighter each column's case band
is than the empty backdrop above it, which is far steadier than looking for
edges — the artwork is full of edges and the thin end of the row is not.

What it deliberately does not do is count the cases. Packed in a coverflow their
edges touch and their far ends sit within a few pixels of each other, so the
count comes from `visible_cases` — logged at startup and pinned by a test —
rather than from the pixels.

## Box art

The scans are **third-party copyrighted material**, used here only as a local
test asset, so they are **not committed** — `.gitignore` excludes
`assets/textures/gamecube/`.

```bash
./scripts/fetch_test_art.sh        # downloads and composes all twelve sleeves
```

It needs Pillow and numpy, once:

```bash
python3 -m venv .venv && .venv/bin/pip install Pillow numpy
```

The source is the set of Internet Archive "…-gc-hiresscans" items, whose scans
are of a **case flattened with its front, spine and back lying side by side** in
one image. That layout is recognisable without being told: a flattened case is
(135 + 14 + 135) mm across by 190 mm tall, so 1.50:1, and the scans measure
1.50–1.52. `scripts/prepare_test_art.py` cuts each one at those proportions and
writes, per game:

```
assets/textures/gamecube/<slug>/wrap.jpg   the sleeve laid flat: back | spine | front
assets/textures/gamecube/<slug>/wrap.uv    which part of it each face uses
```

Twelve 2400 x 1600 JPEGs come to about 28 MB, against roughly 180 MB for the
same scans as PNG. JPEG needs Bevy's `jpeg` feature, enabled in `Cargo.toml`.

**Which wide panel is the back** is decided by the barcode, since a barcode is
printed on a back cover and nowhere else. Bars read as rows with a strong
horizontal gradient *inside a 40%-wide window* but almost no vertical gradient,
because every row repeats the same bars. That finds a barcode on all twelve
scans, in the bottom fifth of the panel, which also shows the scans are stored
the right way up. On a scan too poor to show a barcode, the fallback is fine
detail: a back cover is dense with screenshots, bullets and legal text where a
front is one big illustration. Every run prints which panel won and how:

```
sonic-adventure-dx  6505x4293  1.515 (1.4% out)  2424x1600  back is left  by barcode
                    barcode  17/2   at 0.95
```

If a game still comes out with its back on the front, add its slug to `FLIP` at
the top of `prepare_test_art.py` and re-run — nothing is re-downloaded, and the
`wrap.uv` sidecar can also be nudged by hand, since it is read at runtime.

The library in `GAMES` follows the artwork rather than the other way round: these
are the twelve American releases whose flattened-case scans are actually
available. To use different games, add scans plus slugs there; the folder name
is the link between the two.

Before distributing anything, replace this with your own scans or a properly
licensed source, and review the provider terms (see `TODO.md`, Phase 4).

## Controls

| Key | Action |
| --- | --- |
| `→` / `D` | Scroll right (next game) |
| `←` / `A` | Scroll left (previous game) |
| Left mouse + drag | Turn the selected case: sideways to swing its spine and back into view, up and down to tilt it. The turn is kept until another case is selected, and is clamped to half a turn each way |
| Right stick | Turn the selected case, to the same limits as the drag. Turning and tilting run at the **same rate**, and pushing up leans the case back the same way dragging up does |
| D-pad left/right | Scroll (one step per press) — or move between the action pills while the row has the focus |
| `Tab` / `Shift+Tab` | Move between the action pills, and give the row the focus |
| `Enter` / `Space` | Press the focused pill (a flash: nothing is wired up yet) |
| Left stick | Scroll (one step per push past the deadzone) |
| D-pad down / up | Take the focus into the action row / hand it back to the library |
| `F11` | Toggle borderless fullscreen |
| `F3` | Toggle the debug overlay (hidden to begin with) |
| `--capture [secs]` | CLI flag: save a frame to `shot.png` (next to the exe) and print the frame rate once a second |
| `--assets <dir>` | CLI flag: use a different assets root |
| `--help` | CLI flag: print usage |

The app opens on the **middle** of the library rather than the first game, so the
first frame shows the row the way it is designed to look — cases either side of
the selection. `Selection`'s `Default` is where that is set.

## Debug overlay & vsync

The overlay sits in the top-right corner and shows live values:

| Line | Meaning |
| --- | --- |
| `FPS` | Smoothed frames per second |
| `Frame time` | Smoothed milliseconds per frame |
| `Entities` | Live ECS entity count (catches entity leaks) |
| `Present` | The window's `PresentMode` — `Fifo` means vsync is on |
| `Window` | Physical framebuffer size |

Vsync is on: the window is created with `PresentMode::Fifo`, which hard-caps
presentation to the display refresh rate. An FPS reading that settles at ~60
(or 144, …) is therefore the cap working, not a performance ceiling. Switch to
`PresentMode::AutoNoVsync` in `main.rs` for uncapped frames while profiling.

## Test / lint

Tests run natively on Linux, because a Windows `.exe` cannot serve as a test
harness from WSL:

```bash
cargo test-host   # 38 tests: geometry, coverflow layout and how much of it fits,
                  #            how much of it the camera can see, the action row's
                  #            four states and its focus order, the scrim, the
                  #            icons, drag and stick maths, frame-rate
                  #            independence, asset lookup
cargo lint        # clippy against the Windows target, and it is expected to be clean
cargo fmt
```

## Layout of the code

Two modules:

`src/main.rs` — the app:

- `setup` builds the case meshes — one sleeve mesh per game, because each
  game's panel boundaries are baked into its UVs — plus one material set per
  case, lighting, a floor to catch shadows, the camera, the HUD and the debug
  overlay.
- `scroll_input` moves the `Selection` resource, using the pure `stepped_index`
  helper (clamped, unit-tested).
- `rotate_selected_case` turns the selected case from cursor movement while the
  left button is held, folding it into the `CoverRotation` resource. `drag_by`
  and `rotation` are pure and unit-tested, clamps included.
- `gamepad_input` reads the first connected pad: the d-pad and left stick scroll
  the library, the right stick turns the selected case. Its deadzone and
  rescaling live in the pure `stick_axis` / `stick_direction`.
- `layout_cases` smooths each case towards its target transform, supplied by the
  pure `case_layout` helper (unit-tested), adding the hand-turned rotation on top
  for the selected case. The easing goes through the pure `smoothing_factor`,
  which is frame-rate independent by construction.
- `update_hud` shows the current title and index.
- `toggle_debug_overlay` / `update_debug_overlay` drive the F3 overlay, formatting
  its text through the pure, unit-tested `format_debug_text`.
- `load_art` loads a texture with anisotropic filtering and mipmaps;
  `sleeve_asset` / `sleeve_uv_path` are the single place that knows a game's slug
  becomes a folder name.

`src/gamecube.rs` — the procedural case geometry (see above), plus `CaseMeshes`,
which builds the shell mesh once and one sleeve mesh per game.

Tunable knobs: the constants at the top of both files — `GAMES`, `ARC_STEP`,
`ARC_RADIUS`, `ARC_MAX_ANGLE`, `ARC_RECEDE`, `SCALE_FALLOFF`, the `DRAG_*`
sensitivities, `SETTLE_RATE` / `DRAG_SETTLE_RATE` and the `STICK_*` values in
`main.rs`, plus the `DepthOfField` on the camera; `CASE_W/H/D`, `CORNER_R`,
`EDGE_BEVEL`, `ART_INSET` and the panel grid resolution in `gamecube.rs`.

## Toolchain

The toolchain is pinned to `1.100.0` in `rust-toolchain.toml` (project-scoped;
it does not change your global default). System `stable` on this machine was
1.84.1, which predates edition 2024 and therefore cannot build current crates
from crates.io.

Dependencies are resolved with Cargo's MSRV-aware resolver (`resolver = "3"`).

## Platform prerequisites

**Windows (the target platform):** Windows 10/11 x64 with DX12 or Vulkan
drivers. A normal gaming PC needs nothing extra — the exe is self-contained.

**Native Linux runs (not the main workflow):** a windowing backend and GPU
driver are required, which is why the Linux-only attempts were fiddly:

- **X11**: `libxkbcommon-x11-0` must be installed, otherwise winit panics at
  startup (`Library libxkbcommon-x11.so could not be loaded`).
- **Wayland**: works without that package; the `wayland` feature is enabled.
- **GPU**: install a Vulkan driver (`mesa-vulkan-drivers`). The GL fallback is
  flaky on software Mesa (`llvmpipe`), and SwiftShader has no present support.

## Roadmap

See [`TODO.md`](TODO.md).
