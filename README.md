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
  behind to catch the case edges, and a small front light for a highlight on the
  artwork. The camera sits low and close, is HDR, and carries `Bloom::NATURAL`.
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
  enum, so one system updates all of it. The pills are decoration: nothing is
  wired up yet.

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
| Right stick | Turn the selected case, to the same limits as the drag (60% faster than a drag). Tilt is **inverted** against the mouse: pushing up leans the case back |
| D-pad left/right | Scroll (one step per press) |
| Left stick | Scroll (one step per push past the deadzone) |
| `F3` | Toggle the debug overlay |
| `--capture [secs]` | CLI flag: save a frame to `shot.png` (next to the exe) and print the frame rate once a second |
| `--assets <dir>` | CLI flag: use a different assets root |
| `--help` | CLI flag: print usage |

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
cargo test-host   # 31 tests: geometry, coverflow layout, drag and stick maths,
                  #            frame-rate independence, asset lookup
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
