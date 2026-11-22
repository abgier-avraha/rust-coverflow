# rust-coverflow

A cross-platform 3D emulation launcher with a realistic coverflow interface.

**Current state: prototype 1.** A horizontal row of 20 *flat placeholder cases*
(thin cuboids) that you scroll through with the keyboard, laid out like a
coverflow — the selected case faces the camera, its neighbours slide back,
tilt and shrink. No artwork, no emulator integration and no database yet.

## Run

```bash
cargo run
```

First build compiles the whole Bevy tree and takes a few minutes; later builds
are incremental.

## Controls

| Key | Action |
| --- | --- |
| `→` / `D` | Scroll right (next game) |
| `←` / `A` | Scroll left (previous game) |

## Test / lint

```bash
cargo test        # pure scroll + layout maths
cargo clippy --all-targets
cargo fmt
```

## Layout of the code

Everything lives in `src/main.rs` for now:

- `setup` spawns the shared case mesh, per-case materials, ambient + directional
  lighting, a floor to catch shadows and the camera.
- `scroll_input` moves the `Selection` resource, using the pure `stepped_index`
  helper (clamped, unit-tested).
- `layout_cases` smooths each case towards its target transform, supplied by the
  pure `case_layout` helper (unit-tested).
- `update_hud` shows the current index and the controls.

Tunable knobs are the constants at the top of the file: `CASE_COUNT`, `SPACING`,
`DEPTH_PER_STEP`, `MAX_TILT`, `SCALE_FALLOFF` and the case dimensions.

## Toolchain

The toolchain is pinned to `1.100.0` in `rust-toolchain.toml` (project-scoped;
it does not change your global default). System `stable` on this machine was
1.84.1, which predates edition 2024 and therefore cannot build current crates
from crates.io.

Dependencies are resolved with Cargo's MSRV-aware resolver (`resolver = "3"`).

## Linux / WSL prerequisites

Bevy needs a windowing backend and a GPU driver:

- **X11**: `libxkbcommon-x11-0` must be installed, otherwise winit panics at
  startup (`Library libxkbcommon-x11.so could not be loaded`).
- **Wayland**: works without that package; the `wayland` feature is enabled.
- **GPU**: a working Vulkan driver (e.g. `mesa-vulkan-drivers`) is recommended.
  The GL backend is a fallback, but is known to be flaky on software Mesa
  (`llvmpipe`).

## Roadmap

See [`TODO.md`](TODO.md).
