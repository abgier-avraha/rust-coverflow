# rust-coverflow

A cross-platform 3D emulation launcher with a realistic coverflow interface.

**Current state: prototype 1.** A horizontal row of 20 *flat placeholder cases*
(thin cuboids) that you scroll through with the keyboard, laid out like a
coverflow — the selected case faces the camera, its neighbours slide back,
tilt and shrink. No artwork, no emulator integration and no database yet.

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

### Running the exe outside WSL

The binary is self-contained — `x86_64-w64-mingw32-objdump -p` shows it imports
only Windows system DLLs (no `libgcc_s_seh-1.dll` / `libwinpthread-1.dll`) — so
it can be copied anywhere and double-clicked. Copying it off the WSL filesystem
first avoids the slow `\\wsl.localhost\...` round-trip:

```
\\wsl.localhost\Ubuntu\home\rgba\projects\rust-coverflow\target\x86_64-pc-windows-gnu\release\rust-coverflow.exe
```


## Controls

| Key | Action |
| --- | --- |
| `→` / `D` | Scroll right (next game) |
| `←` / `A` | Scroll left (previous game) |
| `F3` | Toggle the debug overlay |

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
cargo test-host   # 6 tests: scroll clamping, coverflow layout, overlay text
cargo lint        # clippy against the Windows target
cargo fmt
```

## Layout of the code

Everything lives in `src/main.rs` for now:

- `setup` spawns the shared case mesh, per-case materials, ambient + directional
  lighting, a floor to catch shadows, the camera, the HUD and the debug overlay.
- `scroll_input` moves the `Selection` resource, using the pure `stepped_index`
  helper (clamped, unit-tested).
- `layout_cases` smooths each case towards its target transform, supplied by the
  pure `case_layout` helper (unit-tested).
- `update_hud` shows the current index and the controls.
- `toggle_debug_overlay` / `update_debug_overlay` drive the F3 overlay, formatting
  its text through the pure, unit-tested `format_debug_text`.

Tunable knobs are the constants at the top of the file: `CASE_COUNT`, `SPACING`,
`DEPTH_PER_STEP`, `MAX_TILT`, `SCALE_FALLOFF` and the case dimensions.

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
