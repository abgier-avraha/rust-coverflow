# rust-coverflow

A cross-platform 3D emulation launcher with a realistic coverflow interface, in Rust and
Bevy 0.15 (wgpu).

**Web demo: <https://abgier-avraha.github.io/rust-coverflow/>**

![Screenshot](./screenshot.png)

## Quick start

```bash
cargo run --release                                 # the games in settings.json
cargo run --release --features demo                 # the hardcoded demo shelf
cargo run --release --target aarch64-apple-darwin   # ARM Mac
scripts/build-wasm.sh                               # Web (web/dist/)
scripts/package-android.sh --run                    # Android APK (installed on the attached device)
```

The first build compiles the whole Bevy tree and takes a few minutes; the ones after it are
seconds. `.cargo/config.toml` builds a Windows `.exe` by default — name
`--target x86_64-unknown-linux-gnu` to build for the host instead. What each build needs
installed first is in [Getting started](docs/getting-started.md).

## What it is

A row of game cases, each one generated rather than modelled: a moulded plastic shell
carrying a printed sleeve — a flattened case on GameCube, its front alone on PlayStation 2,
and the blank cover until either arrives. A desktop run opens at once, on the shelf from
before the app was closed, alphabetised by title — the GameCube header's own name, or the
PlayStation 2 name looked up by serial in `assets/title-db/ps2-titles.csv` — and drawn as each
game's cover is fetched. The scan then runs behind it and rebuilds the row if the folder changed.
The web demo and the APK open on a built-in set — twelve GameCube games and nine PlayStation 2
ones, each printed with its own scan. The row stands in 3D in front of a wave, and a case brought
forward opens a detail view with the game's own screen beside it. There are two consoles —
GameCube and PlayStation 2 — and each keeps its place when you leave it.

Keyboard, mouse and gamepad all drive it: on the desktop, in a browser, and on an Android
handheld, where a controller took a patched winit to work at all — see
[Android](docs/android.md).

## At a glance

| Input | Action |
| --- | --- |
| `→` / `←`, mouse wheel | Through the library, one case at a time |
| Click a case | Bring it forward, then open its details |
| Drag the selected case | Turn it |
| `Tab` / `Enter` | The action row, and the action it has the focus on |
| `Q` / `E`, `L1` / `R1` | Between the two consoles |
| `F11` / `F3` | Borderless fullscreen / the debug overlay |

Every input, the gamepad's included, is in [Controls](docs/controls.md).

## Documentation

| Page | What is in it |
| --- | --- |
| [Getting started](docs/getting-started.md) | Requirements, building, the toolchain, and how `assets/` is found |
| [Controls](docs/controls.md) | Every keyboard, mouse and gamepad input |
| [Command line](docs/command-line.md) | The flags, and what a capture run is for |
| [Android](docs/android.md) | The APK, and how the controller gets read |
| [Web](docs/web.md) | The wasm build, and the published demo |
| [Tests](docs/tests.md) | What is held, and how to run it |
| [Layout](docs/layout.md) | The modules, the scripts, and the rest of the tree |
| [Assets](docs/assets.md) | The artwork, and what may not be redistributed |

## Licensing

The code is this project's. The box art is not: the sleeves under `assets/textures/` are
scans of third-party copyrighted material, committed so that a clone has something to render
and the demo something to serve. Replace them before distributing anything — the detail, and
the licence of everything else in `assets/`, is in [Assets](docs/assets.md).

The settings and its schema, the covers and the scanned shelf are all the user's, and sit
together in one place: the platform's data directory — `%LOCALAPPDATA%\rust-coverflow` on
Windows, `~/Library/Application Support/rust-coverflow` on macOS,
`$XDG_DATA_HOME/rust-coverflow` (or `~/.local/share/rust-coverflow`) elsewhere — rather than
under `assets/`, which is a source folder and may be read-only. A start from an older build
moves its `settings.json`, `settings.schema.json` and `assets/covers/` over on the first run.
The covers are third-party copyrighted material and are never committed. See
[Getting started](docs/getting-started.md#covers-and-the-shelf-cache).