# rust-coverflow

A cross-platform 3D emulation launcher with a realistic coverflow interface, in Rust and
Bevy 0.15 (wgpu).

**Web demo: <https://abgier-avraha.github.io/rust-coverflow/>**

## Requirements

- **Rust**, through `rustup`. The version is pinned in `rust-toolchain.toml`, and rustup
  installs it on first use.
- **A GPU with DX12 or Vulkan drivers**, which is what wgpu's defaults ask for. `wayland`
  is enabled, so Wayland works as it stands; on X11 the `libxkbcommon-x11-0` package is
  needed or winit panics at startup.
- **For the web build**: the `wasm32-unknown-unknown` target, and a `wasm-bindgen` CLI
  matching the version Cargo resolves.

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

## Web demo

The same app built for the browser, published to GitHub Pages:

**<https://abgier-avraha.github.io/rust-coverflow/>**

```bash
rustup target add wasm32-unknown-unknown            # once
scripts/build-wasm.sh                               # -> web/dist/
python3 -m http.server --directory web/dist 8080    # then http://localhost:8080/
```

`scripts/build-wasm.sh` does the three jobs: the wasm build, `wasm-bindgen` (which writes
the JavaScript that starts it), and the artwork. It checks the `wasm-bindgen` CLI against
the version in `Cargo.lock` and says what to install if the two differ, and it runs
`wasm-opt` when that is on the `PATH` — leaving the file as `wasm-bindgen` wrote it when it
is not.

`.github/workflows/pages.yml` runs that script on every push to `main` and publishes what
it makes, so the URL above is whatever `main` is. The one-time setup is
**Settings → Pages → Build and deployment → Source: GitHub Actions**.

The first load is heavy — about 83 MB, which is 45 MB of artwork (20 MB of it the input
prompt sets) and a 38 MB wasm — because the whole library ships with it. The `webgl2`
feature is on, so a browser without WebGPU — Firefox, and Safari's older releases — still
draws it.

## Android

```bash
scripts/package-android.sh                       # -> dist/rust-coverflow.apk
scripts/package-android.sh --run                 # build, install on the attached device, launch it
scripts/package-android.sh --abi x86_64-linux-android   # for an emulator image
```

It builds one ABI — 64-bit ARM, which is every current phone — because a second target is a
second copy of Bevy to compile and a second `.so` in the APK. `--abi` swaps the target, and the
first build is slow whatever it is building: it is all of Bevy, for a target nothing has
compiled for yet.

Two tools make it. Cargo builds the shared library, because it is Rust. Gradle — from the project in
`android/` — writes the manifest, compiles the one Java class, packs the artwork into the APK's own
`assets/` and signs the result. The script finds the SDK, the NDK and a JDK new enough for Gradle,
points the Rust build at the NDK's compiler for the target, and adds the Rust target itself; all you
need first is an SDK and an NDK, with `ANDROID_HOME` pointing at the SDK.

Gradle is here for exactly one reason, and it is a good one: the app's controller support needs a
Java class on the activity, shipping Java means a dex, and no amount of Cargo will make one. See
below for what the class does — it is `android/app/src/main/java/.../MainActivity.java`, it is sixty
lines, and it is the whole of the Java in this project.

It builds `--example rust_coverflow` — and that is not a demo. Android runs an app's native code
out of a shared library rather than an executable, so the crate has to be a `cdylib` for an APK
to exist at all; a `cdylib` declared as an *example* is one Cargo builds only when it is asked
for, which leaves `cargo run`, `cargo test-host` and the wasm build exactly as they were. The
example is the same `src/main.rs` as the binary, and the `#[bevy_main]` on its `main` is what
makes Android reach it through `android_main`.

The one place Android needs Bevy built differently is that entry point. Bevy 0.15 hands the app to
the GameActivity SDK by default, which would mean subclassing `com.google.androidgamesdk.GameActivity`
and shipping that SDK for a Java class this app has no use for, so `Cargo.toml` turns that default
off and uses the platform's own `NativeActivity` glue instead — which is the class `MainActivity`
extends. Without it the app installs, launches, and dies on `ANativeActivity_onCreate not found` —
there is a note on the feature list that does it, and why.

The artwork rides inside the APK's own `assets/`, which is where Bevy's Android asset reader
looks — there is no directory beside the binary for the probe in `cli.rs` to find, and the warning
it would otherwise print about one is suppressed there for that reason. The `wrap.uv` sidecars are
the one thing that cannot be read, being read with `std::fs` before the app starts, which leaves
every sleeve on its fallback panel split; that costs nothing today, because all twenty-four are cut
at the same even thirds and `WrapUv::FALLBACK` is that same split to three decimal places, but a
sleeve cut any other way would show it.

Gamepads work, and how they work is worth knowing, because the obvious route is a dead end. Bevy reads
pads through `gilrs`, which has no Android backend — the app still logs `Failed to start Gilrs` at
startup, and that line is expected, as is `pad.rs` being what fills the gap.

winit cannot be the route. It maps a pad's buttons onto key events with no name, never emits the axes
at all — it forwards a motion event only as a *touch*, and a touch is a position, not a pair of axes —
and it is not going to change. `DeviceEvent::Motion` was deliberately removed as "outside Winit's
scope", and the PR that would have re-added it for Android was closed unmerged by its own author,
who wrote that the axes belong in "a dedicated Android/gamepad input layer". The NDK input queue
those events also reach is no help either: winit owns it and its event loop is *woken* by it, so
reading it per frame races winit and loses — one event in six, measured — and holding it stops
winit's loop altogether, at which point the app freezes and Android kills it for not answering
(`Waited 5003ms for MotionEvent`).

So the layer is the one Android documents, with one correction that took a device to
find. `MainActivity.java` subclasses the platform's `NativeActivity` and overrides
`onGenericMotionEvent`, `onKeyDown`/`onKeyUp` and `dispatchKeyEvent` — and on a
`NativeActivity` **none of them are ever called**. The native glue attaches the input
queue and reads it itself; the Java side of the activity is bypassed entirely.
Injecting the BACK key into the app leaves it running, which is how that was finally
established after the symbols had been checked, the packagings compared and the
installed APK pulled off the phone and read.

What does arrive is winit's key events, because winit is the thing reading that queue.
Every pad button turns up as an `Unidentified` carrying Android's own number, and a
d-pad made of switches as the arrow key winit's table makes of `KEYCODE_DPAD_*`. That is
the path the face buttons, both shoulders, the triggers, start, select and the stick
clicks come by, and — once the arrows are recognised as the d-pad and taken back off the
keyboard, so one press does not scroll two cases — such a d-pad too.

`MainActivity` is still worth having: `onCreate` runs, and its scan of the connected
input devices is what tells Rust the pad's name and its vendor and product ids, which
is what the prompt artwork is chosen from. Its input callbacks are kept because they
are harmless, and the day a glue version behaves differently they will start working
rather than start being missed.

The **analog sticks** needed winit itself patched, and that is what `vendor/` is. A
stick is a `MotionEvent` axis, and winit's Android backend had never reported one: it
forwarded motion only along its touch path, where a stick becomes a *position* and the
readings are lost. `DeviceEvent::Motion` already existed in winit for exactly this — it
had simply never been emitted on Android — so `vendor/winit` emits it, and
`vendor/bevy_winit` carries it up as `AndroidGamepadAxisChanged` for `pad.rs` to map.
Both are the crates as published with one documented change each, wired in by
`[patch.crates-io]`, so an upgrade is a re-vendor and the same two edits. Winit will not
grow this upstream: `DeviceEvent::Motion` was deliberately removed from its other
backends and gamepad support is "outside Winit's scope", which is what `pad.rs` is about.

The **d-pad** has a second shape, and the Retroid Pocket 4 Pro uses that one. Its d-pad
is a hat — `ABS_HAT0X`/`ABS_HAT0Y`, two axes reading -1, 0 or 1 — and although its key
layout declares a `KEYCODE_DPAD_*` run, the hardware never sends one. A d-pad read only
as keys therefore does nothing on it whatsoever, which is what this did: `getevent -lp`
shows the hat, `input keyevent 22` still scrolled the row, and nothing on the pad moved
it. So the hat is read as the four buttons it is. Its readings are absolute positions
rather than steps, so only a *change* of one is a press — otherwise holding a direction
for a second would be a few hundred. A pad may report both shapes, and then the two
agree: the same button pressed twice in one frame is one `just_pressed` downstream.

An arrow key on a Bluetooth keyboard also reads as the d-pad, since Android gives no way to tell the
two apart.

## Tests

```bash
cargo test-host   # 85 tests, against the host target
cargo lint        # clippy
cargo fmt
```

`tests.rs` holds the tests for the whole crate, so that a test can see anything: the case
geometry, the coverflow layout and how much of it fits a window, the camera, the action
row's four states and its focus order, the scrim, the icons, drag and stick maths,
frame-rate independence, asset lookup, the backdrop's shader, which family a pad belongs
to, and the brought-forward pose. `cargo test-host` runs them against the host target,
because the executable the default target builds cannot be run as a test harness — the
alias in `.cargo/config.toml` passes `--target x86_64-unknown-linux-gnu`.

## Controls

| Input | Action |
| --- | --- |
| `→` / `D`, `←` / `A` | Next / previous game. Held, it repeats: nothing for a third of a second, then a rate that climbs |
| Mouse wheel | Through the library, one game per notch |
| Left click on a case | Bring it forward: the row shifts it to the middle first, then the detail view opens |
| Left drag on the selected case | Turn it: sideways to swing its spine and back into view, up and down to tilt it. Up leans the case forward, and the turn is kept until another case is selected |
| `Tab` / `Shift+Tab` | Move between the four actions, and give the row the focus |
| `Enter` / `Space` | Press the focused action, or bring the case in the middle forward |
| `Space` / `I` / `S` / `F` | Play, Details, Settings, Add to Favorites — each action's own hotkey, whatever has the focus |
| `Esc` / right click | Close the detail view |
| `Q` / `E`, `L1` / `R1` | Back / forward through the consoles, wrapping at the ends. Each console keeps its place, and the prompts either side of the badge are clickable |
| D-pad / left stick | Scroll, one step per push, repeating while held. D-pad down takes the focus into the action row |
| Right stick | Turn the selected case, to the same limits as the drag — but pushing it up leans the case back, deliberately the other way up |
| Pad face buttons | The row's three, in the order the prompts draw them: left Details, top Settings, right Add to Favorites. The bottom one belongs to the detail view |
| `F3` | The debug overlay |
| `F4` / `F5` / `F6` | The detail-case, outline and row tuning popups, each with a **Copy** button that puts the numbers on the clipboard as Rust |
| `F11` | Borderless fullscreen |
| `--capture [secs]` | Save a frame to `shot.png` and report the frame count and worst frame time every five seconds |
| `--popup <name>` | Open a tuning popup at startup: `detail`, `outline` or `layout` |
| `--console <slug>` | Open on another console: `gamecube` or `ps2` |
| `--detail` | Open the details on the game the row opens on, as if its case had been clicked |
| `--assets <dir>` / `--help` | Use a different assets root / print usage |

The row opens on the first game in the library rather than in the middle of it: it takes
that shape as soon as it is scrolled at all, and a list that opens somewhere in its middle
is one you have to read to find the start of.

## Layout

| `src/` | What is in it |
| --- | --- |
| `main.rs` | The app: module wiring and plugins. Everything else is split out of it |
| `library.rs` | The consoles, the games on each shelf, and loading their sleeves |
| `gamecube.rs` | The case, generated procedurally, and every dimension it uses |
| `row.rs` | The fan of cases: where each one stands, which is selected, how it eases |
| `scene.rs` | The camera, the lights and the floor, and the interface over them |
| `backdrop.rs` | The wave the row sits in front of |
| `outline.rs` | The stroke round the selected case, drawn as stacked shells |
| `detail.rs` | The brought-forward view |
| `hud.rs` | The title card and the action row |
| `prompts.rs` | Which controller is in the player's hands, and the prompt for it |
| `input.rs` | Keyboard, mouse, wheel and gamepad, and what they do to the row |
| `pad.rs` | The pad on Android, which Bevy's own gamepad support cannot see |
| `popup.rs` | The tuning panels, and the config they add up to |
| `debug.rs` | The measurements overlay and the capture flag |
| `cli.rs` | The command line, and finding the assets beside the binary |
| `theme.rs` | Every number that decides how the interface looks |
| `tests.rs` | The tests for the whole crate |

`scripts/` is the tooling around it: `build-wasm.sh` (the web build), `package-windows.sh`
(a runnable folder: the exe, its assets and a readme), `package-android.sh` (an APK, through
Gradle), `fetch_test_art.sh` and
`prepare_test_art.py` (the sleeves), `prepare_badges.py` (the console badges),
`rasterise_icons.py` (the action icons), `pe_stack.py` (the stack the linker got), and the
`measure_*.py` scripts, which read the concept art and a screenshot and report the same
layout numbers from each, so the two can be compared.

## Assets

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
- **The typeface** — Poppins, in `assets/fonts/`, SIL Open Font License, committed with
  its licence text. Drop another font in and point `FONT_REGULAR` / `FONT_BOLD` at it.

`concept-art/` holds the reference the look is honed against.

## Toolchain

The toolchain is pinned to `1.100.0` in `rust-toolchain.toml` — project-scoped, so it does
not change a global default. Dependencies are resolved with Cargo's MSRV-aware resolver
(`resolver = "3"`).
