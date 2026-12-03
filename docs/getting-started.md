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

`settings.json` sits in the user's data directory — `%LOCALAPPDATA%\rust-coverflow` on
Windows, `~/Library/Application Support/rust-coverflow` on macOS, and
`$XDG_DATA_HOME/rust-coverflow` (or `~/.local/share/rust-coverflow`) elsewhere — beside the
covers and the scanned shelf, rather than in `assets/`, which is a source folder and may be
read-only. If it is not there the app creates it with the defaults; if it is there it is read
exactly as written. A file that does not parse is reported and left alone, so an edit in
progress is never overwritten, and the app runs on the defaults for that start.

A start from an older build, whose `settings.json` and `settings.schema.json` sat beside
`assets/` and whose covers sat under `assets/covers/`, moves both over to the user data
directory on its first run. Only what is missing at the destination is moved, so the second
start has nothing to do and a file someone has since edited under the new root is never
overwritten.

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

## The scan

The window opens at once, on an empty shelf: the listed folders are then scanned in the
background — their subfolders too when `nested` is `true`, and in the order they are written —
for files the platform accepts: `iso` and `gcm` for GameCube, `iso` for PlayStation 2. Only raw
disc images are accepted: the compressed formats (`rvz`, `ciso`, `chd`) and PlayStation 2 `bin`
dumps keep their header somewhere the scanner cannot read it from, so they are skipped rather
than added without a title.

Each image's title id is read where its platform keeps it:

| Platform | Where the title id is | Example |
| --- | --- | --- |
| GameCube | The six bytes at offset `0x0000` of the disc header — game code and maker code | `GALE01` |
| PlayStation 2 | Not in the image at all: `SYSTEM.CNF` on the disc's ISO 9660 filesystem, in the `BOOT2` line | `SLUS-20413` |

A GameCube disc also carries the game's name at offset `0x0020` of the header: `0x03E0` bytes,
NUL-terminated and NUL-padded. That is what is drawn under the box — `Super Smash Bros. Melee`
for `GALE01` — while the title id is what the covers are keyed by. A PlayStation 2 image carries
no name in the image itself (it is in `TITLE` in `SYSTEM.CNF`, which is not read yet), so a PS2
game keeps its title id under the box. A GameCube header whose name is empty or not text falls
back to the title id, and an image with neither falls back to its file's own name.

A file with an accepted extension is always listed, even when its title id cannot be read
(the id is then shown as `?`, or the file's own name when there is only a stem). What the scan
finds becomes the shelf: one case per image, under the console its folder named, titled with the
title id and drawn with whatever cover is already cached — see below — or the blank cover until
one is. The row is built when the scan lands rather than before it; the title and description
are the next step.

## Covers and the shelf cache

GameTDB publishes flattened cases — back, spine and front side by side — for GameCube and Wii
discs. The game's page is `https://www.gametdb.com/Wii/{GAMEID}` — GameTDB routes GameCube discs
through `Wii` as well — and it links the art at
`https://art.gametdb.com/wii/coverfullHQ/US/{GAMEID}.png`, which is the URL actually fetched: the
page is HTML, and names the disc rather than being the picture. Both consoles' art is served from
`wii` on the art host; there is no `gc` folder there.

Covers are kept in the **user's data directory**, not under `assets/`, which is a source folder
and may be read-only:

| Platform | Directory |
| --- | --- |
| Windows | `%LOCALAPPDATA%\rust-coverflow`, or `%APPDATA%` where that is unset |
| macOS | `~/Library/Application Support/rust-coverflow` |
| Elsewhere | `$XDG_DATA_HOME/rust-coverflow`, or `~/.local/share/rust-coverflow` |

Under it, `covers/gametdb/{gc|wii}/{REGION}/{GAMEID}.png` holds one sleeve per game and
`library.json` holds the scanned shelf. A game with a title id has its cover fetched in the
background on a start and kept there. The American release is looked for first, then the English
one — `coverfullHQ/US/{GAMEID}.png`, then `.../EN/{GAMEID}.png` — and the first that answers is the
one cached, so a disc with no American art is not asked for it again.

Covers are fetched **ten at a time**, each batch joined before the next begins, and each one logs
where it stands — already cached, needs downloading, downloaded, not in that region, or failed —
with the run ending on one line counting them. The cache is read before any request is made, so
the network is touched once per game and never again; a start that hit the per-run cap or the
network going out picks up the rest next time. Each cover is swapped into its case as it is
written — the row does not wait for the whole folder to be scraped.

`library.json` is written once the scan is done and again as each cover lands, so the next start
reads it and has the coverflow from before the app was closed on the first frame, while the scan
catches up behind it. The walk itself runs in the background and the row is rebuilt only when the
scan finishes, not once per cover. Games are sorted **alphabetically by title** — the GameCube
header's name at `0x0020`, then the title id, then the file's own name — with the path breaking
ties, so the row reads in title order rather than in the order the folders happened to be walked.

## The demo shelf

The hardcoded lists in `src/library.rs` — twelve GameCube games and twelve PlayStation 2 ones,
each with its scanned sleeve — are behind the `demo` Cargo feature, which is off by default:

```bash
cargo run --release                 # the games found in settings.json
cargo run --release --features demo # the hardcoded demo list
```

The web build turns it on (`scripts/build-wasm.sh`, which the GitHub Pages action runs), as does
the Android build (`scripts/package-android.sh`): neither has a settings file beside it to read,
so the demo list is the only shelf those builds have.

## The toolchain

The toolchain is pinned to `1.100.0` in `rust-toolchain.toml` — project-scoped, so it does
not change a global default. Dependencies are resolved with Cargo's MSRV-aware resolver
(`resolver = "3"`).

---

[← Back to the README](../README.md)