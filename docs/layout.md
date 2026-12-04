# Layout

## `src/`

| Module | What is in it |
| --- | --- |
| `main.rs` | The app: module wiring and plugins. Everything else is split out of it |
| `library.rs` | The consoles, the shelf, the demo list, and loading the sleeves |
| `gamecube.rs` | The case, generated procedurally, and every dimension it uses — the shell, the printed sleeve's panels and the two shapes a cover can have: the whole case flattened, or its front alone |
| `row.rs` | The fan of cases: where each one stands, which is selected, how it eases |
| `scene.rs` | The camera, the lights and the floor, and the interface over them |
| `scanner.rs` | The game scanner: the folders walked in the background, the extensions accepted, and each image's title id and name — the PS2 names read from `assets/title-db/ps2-titles.csv` |
| `covers.rs` | GameTDB covers: the game's page and art URLs, the `US` then `EN` lookup, the cache under the user data directory, and the batches that fill it |
| `libretro.rs` | libretro-thumbnails covers: the repository per console, the index of every file it has, the region and release a title resolves to, and the cache under the user data directory |
| `storage.rs` | The user's data directory and the atomic write everything outside `assets/` goes through |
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
| `settings.rs` | The settings file and its schema: the library folders, their platforms, and how far down they are searched |
| `theme.rs` | Every number that decides how the interface looks |
| `tests.rs` | The tests for the whole crate |

## `scripts/`

The tooling around it: `build-wasm.sh` (the web build), `package-windows.sh` (a runnable
folder: the exe, its assets and a readme), `package-android.sh` (an APK, through Gradle),
`fetch_test_art.sh` and `prepare_test_art.py` (the sleeves), `prepare_badges.py` (the
console badges), `rasterise_icons.py` (the action icons), `pe_stack.py` (the stack the
linker got), and the `measure_*.py` scripts, which read the concept art and a screenshot and
report the same layout numbers from each, so the two can be compared.

## The rest of the tree

| Directory | What is in it |
| --- | --- |
| `android/` | The Gradle project the APK is built from — see [Android](android.md) |
| `vendor/` | The two crates patched for Android gamepad input — see [Android](android.md) |
| `web/` | The page the wasm build is served from — see [Web](web.md) |
| `assets/` | The artwork and the typeface — see [Assets](assets.md) |
| `concept-art/` | The reference the look is honed against |
| `packaging/` | The readme that goes into a packaged Windows folder |
| `docs/` | This documentation |
| `dist/` | Build output: the APK, or the packaged folder |

---

[← Back to the README](../README.md)