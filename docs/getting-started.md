# Getting started

## Requirements

- **Rust**, through `rustup`. The version is pinned in `rust-toolchain.toml`, and rustup
  installs it on first use.
- **A GPU with DX12 or Vulkan drivers**, which is what wgpu's defaults ask for. `wayland`
  is enabled, so Wayland works as it stands; on X11 the `libxkbcommon-x11-0` package is
  needed or winit panics at startup.
- **For the web build**: the `wasm32-unknown-unknown` target, and a `wasm-bindgen` CLI
  matching the version Cargo resolves. See [the web build](web.md).
- **For Android**: an SDK and an NDK, with `ANDROID_HOME` pointing at the SDK. See
  [Android](android.md).

## Build & run

```bash
cargo run --release
```

The first build compiles the whole Bevy tree and takes a few minutes; the ones after it are
seconds.

`.cargo/config.toml` sets the default target to `x86_64-pc-windows-gnu`, so this builds a
Windows `.exe`. Add the target once and let `mingw-w64` supply the linker:

```bash
rustup target add x86_64-pc-windows-gnu
```

To build for the host instead, name its triple — or take the `[build]` section out of
`.cargo/config.toml`:

```bash
cargo run --release --target x86_64-unknown-linux-gnu
```

That file also passes the linker a 16 MiB main-thread stack. A Bevy startup frame runs
winit → wgpu → the Vulkan loader → the GPU driver, and is deep enough that the 2 MiB
default is not always enough: the process then dies with `thread 'main' has overflowed its
stack` before any logging or panic handling is installed, which reads as a crash in your
own code. `scripts/pe_stack.py` prints what a built `.exe` actually got.

At startup the app finds `assets/` by probing, in order: `--assets <dir>`, the executable's
own directory, its ancestors up to five levels, `CARGO_MANIFEST_DIR` and the working
directory. The first that holds the first game's sleeve wins, and the one chosen is logged.

## Settings

Beside that root sits `settings.json` — the repository root in a development checkout, and
the folder the executable was unpacked into when packaged. If it is not there the app
creates it with the defaults; if it is there it is read exactly as written. A file that
does not parse is reported and left alone, so an edit in progress is never overwritten, and
the app runs on the defaults for that start.

```json
{
  "$schema": "./settings.schema.json",
  "library": {
    "folders": [
      {
        "path": "H:/Roms/GameCube",
        "platform": "gamecube"
      },
      {
        "path": "H:/Roms/PS2",
        "platform": "ps2"
      }
    ],
    "nested": true
  }
}
```

`library.folders` lists the folders the games live in, each an object with the folder's
`path` and the `platform` its games are for — one of the console slugs in `src/library.rs`,
`gamecube` or `ps2`. Any number can be listed, and they are scanned in the order they are
written. A relative path is taken from beside `settings.json` rather than from wherever the
app was started, so `"games"` means the folder next to the settings file; an entry with an
empty path is skipped. `library.nested` says whether the folders inside each of them are
searched as well, and defaults to `true`. A field left out falls back to its default.

The app also writes `settings.schema.json` beside the settings file and points the file at it
with `$schema`. An editor checks a hand edit as it is made and offers the platforms as
completions, and the schema's `platform` enum is built from the consoles themselves, so it can
only name a console the app knows how to draw.

Nothing scans the folders yet: the row still comes from the list in `src/library.rs`.

## The toolchain

The toolchain is pinned to `1.100.0` in `rust-toolchain.toml` — project-scoped, so it does
not change a global default. Dependencies are resolved with Cargo's MSRV-aware resolver
(`resolver = "3"`).

---

[← Back to the README](../README.md)