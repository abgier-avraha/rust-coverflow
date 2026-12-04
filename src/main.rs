//! rust-coverflow — prototype 3.
//!
//! A coverflow of twelve GameCube cases, with the case generated procedurally
//! (see [`gamecube`]): a square-cornered moulded plastic shell and a
//! **wrap-around printed sleeve** carrying the front, spine and back in a single
//! texture. Nothing else is modelled into the case and nothing sits on top of it.
//!
//! Controls: Left/Right arrows or A/D to scroll, hold the left mouse button and
//! drag to turn the selected case, F11 for fullscreen, F3 toggles the debug
//! overlay. The row opens on the first game in the library, and each console keeps
//! its own place once it has been left.
//!
//! Built and tested on Windows (`x86_64-pc-windows-gnu`); see `.cargo/config.toml`.

mod backdrop;
mod cli;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod covers;
mod debug;
mod detail;
mod gamecube;
mod hud;
mod input;
mod library;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod libretro;
mod outline;
mod pad;
mod popup;
mod prompts;
mod row;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod scanner;
mod scene;
mod settings;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod storage;
mod theme;

#[cfg(test)]
mod tests;

use bevy::asset::{AssetMetaCheck, AssetPlugin};
use bevy::diagnostic::{EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::render::camera::ClearColor;
use bevy::window::{PresentMode, WindowResolution};
use std::path::{Path, PathBuf};

use crate::backdrop::*;
use crate::cli::*;
use crate::debug::*;
use crate::detail::*;
use crate::hud::*;
use crate::input::*;
use crate::library::*;
use crate::outline::*;
use crate::popup::*;
use crate::prompts::*;
use crate::row::*;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use crate::scanner::*;
use crate::scene::*;
use crate::settings::*;

/// Whether the shelf is the hardcoded demo list rather than the settings' folders.
///
/// Off by default: `cargo run` shows the images found in `settings.json`. The `demo`
/// feature puts the hardcoded list for each console back, which is what the web build
/// enables for the published demo (`scripts/build-wasm.sh`) and the Android build does
/// too, since a phone has no settings file to read.
const DEMO: bool = cfg!(feature = "demo");

/// The scale the interface is laid out at on Android, over what the panel reports.
///
/// A phone has no DPI setting, only a density, and Bevy reads it the same way: the
/// handheld this is tuned against reports 320 dpi for a 1334×750 panel, which is a scale
/// factor of 2.0. Every number the interface is written in — a font size, an icon, a
/// margin — therefore covers *two* of the pixels it covers in a 1280×720 desktop window,
/// and the whole interface comes out at twice the size. Pinning the factor to 1 puts a
/// logical pixel back on a physical one, which is the desktop window's arithmetic, so the
/// phone draws what a window of the same pixel size draws.
///
/// 1.0 turned out to be too small to read on the handheld: the type and the icons were
/// written for a desk. So the factor is 1.3 — the words and the pictures a third bigger
/// than the desktop's, and every margin and gap with them, so the layout keeps its
/// proportions rather than only part of it growing.
///
/// This is the whole of the knob, and the price is the note above's: the interface is laid
/// out in a viewport 1/1.3 the size, so a phone shows less of the row than a window of the
/// same pixels would. Lower it towards 1.0 to get that width back.
#[cfg(target_os = "android")]
const ANDROID_UI_SCALE: f32 = 1.3;

/// The primary window's resolution — and, on Android, the scale its interface is laid
/// out at.
///
/// Unchanged on the desktop and the web, where the scale factor is the one the window
/// system reports and the interface was tuned against exactly that.
fn ui_resolution() -> WindowResolution {
    let resolution = WindowResolution::default();
    #[cfg(target_os = "android")]
    let resolution = resolution.with_scale_factor_override(ANDROID_UI_SCALE);
    resolution
}

/// The app, and — through `#[bevy_main]` — Android's entry point as well.
///
/// `bevy_main` re-emits `main` untouched on the desktop and the web, and on
/// Android additionally defines the `android_main` symbol the system looks up
/// once it has loaded the shared library. It is what lets the same file be both
/// the binary and the cdylib the APK is built from: see the `[[example]]`
/// entry in `Cargo.toml` and `scripts/package-android.sh`.
#[bevy_main]
pub(crate) fn main() {
    // On the web there are no arguments to parse — `std::env::args` is not something the browser
    // has — and nowhere to look for `assets/` either: the page fetches them from beside itself. See
    // `scripts/build-wasm.sh`.
    #[cfg(not(target_arch = "wasm32"))]
    let args = Args::parse(std::env::args().skip(1));
    #[cfg(target_arch = "wasm32")]
    let args = Args::default();

    // Bevy resolves `assets/` against the executable's own directory, which is
    // not where they live when the exe is run straight out of `target/`. Locate
    // the real directory and tell Bevy via `BEVY_ASSET_ROOT`.
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
    let cwd = std::env::current_dir().ok();
    let asset_root = locate_asset_root(
        args.assets.as_deref(),
        exe_dir.as_deref(),
        manifest_dir.as_deref(),
        cwd.as_deref(),
    );

    // Has to happen before `DefaultPlugins` builds the asset source.
    if let Some(root) = &asset_root {
        std::env::set_var("BEVY_ASSET_ROOT", root);
    }

    // Where the settings file is: under the user's data directory, with the covers and
    // the scanned shelf rather than beside `assets/`. It is read below, once
    // `DefaultPlugins` has installed the logger, so that a file that cannot be parsed
    // has somewhere to complain. Desktop only — a browser has no directory to keep one
    // in, and on Android the system starts the app with no working directory of its
    // own. See `settings.rs` and `storage.rs`.

    let mut app = App::new();

    // Covers and the scanned library live in the user's data directory, not under
    // `assets/`: that is a source folder and may be read-only. Registering it as an
    // asset source beside `assets` is what lets a cover be loaded as `user://…`
    // without anything being written into the repository.
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let user_root = storage::user_root();
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    if let Some(root) = user_root.as_deref().and_then(Path::to_str) {
        app.register_asset_source(
            storage::USER_SOURCE,
            bevy::asset::io::AssetSourceBuilder::platform_default(root, None),
        );
    }

    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "rust-coverflow — GameCube cases".into(),
                    // The web build draws into the canvas the page declares rather than one of its
                    // own, which is what lets CSS decide how much of the browser the app gets: this
                    // is the selector `web/index.html` puts on it. A canvas made by the app would be
                    // the size below and stay there, since winit has no "fit to parent" left. No
                    // effect on the desktop, where there is no canvas to find.
                    canvas: Some("#bevy".into()),
                    // Vsync on: hard-caps presentation to the display's refresh rate.
                    // Swap for `PresentMode::AutoNoVsync` to uncap it while profiling,
                    // or `AutoVsync` to let the backend choose.
                    present_mode: PresentMode::Fifo,
                    // A logical pixel is a physical one on Android — see `ui_resolution`.
                    resolution: ui_resolution(),
                    ..default()
                }),
                ..default()
            })
            // Nothing here has `.meta` sidecars: the sleeves ship as they were scanned, and nothing
            // is processed. So the asset server's probe for one beside every asset is a request per
            // asset that can only end in a 404 — a wasted `stat` on the desktop, and a round trip
            // plus a red line in the console for each of the twenty-four sleeves on the web.
            .set(AssetPlugin {
                meta_check: AssetMetaCheck::Never,
                ..default()
            }),
    )
    // FPS, frame time and entity count, drawn by `update_debug_overlay`.
    .add_plugins((
        FrameTimeDiagnosticsPlugin,
        EntityCountDiagnosticsPlugin,
        // The wave behind the row: `assets/shaders/wave_backdrop.wgsl` — drawn every frame on
        // a desk, and painted once into a texture on a phone, where `backdrop_screen.wgsl`
        // puts it back on the screen.
        wave_backdrop_plugin(),
        backdrop_screen_plugin(),
    ))
    .init_resource::<Selection>()
    .init_resource::<RememberedSelection>()
    .init_resource::<CoverRotation>()
    // The detail view: the selected case brought forward to the left of the frame,
    // with the game's own screen beside it. Starts shut.
    // The detail view, shut until a case is clicked. `--detail` opens it on the game the row
    // opens on: the row is already standing there, so `open_pending_detail` opens it on the
    // first frame. A capture has nobody to click a case, and the view is half of what there
    // is to look at.
    .insert_resource(if args.detail {
        DetailView {
            pending: Some(0),
            ..default()
        }
    } else {
        DetailView::default()
    })
    .init_resource::<PlayFlash>()
    .init_resource::<ActionRow>()
    .init_resource::<PointerOn>()
    .init_resource::<ScrollRepeat>()
    .init_resource::<ScrollPace>()
    .init_resource::<HudFade>()
    // Which console is showing, the row built for it, and the move between one
    // console and the next.
    // Which console it opens on, which is the first unless `--console <slug>` says otherwise:
    // a capture has no way to press Q, and the other console is the other half of what there
    // is to look at.
    .insert_resource(CurrentConsole(args.console.as_deref().map_or(0, |slug| {
        let index = console_by_slug(slug);
        if index.is_none() {
            warn!("no console called {slug:?}: expected gamecube or ps2");
        }
        index.unwrap_or(0)
    })))
    .init_resource::<Row>()
    .init_resource::<ConsoleSwitch>()
    // Empty until `setup` has built the first row: `fade_row` runs from the first
    // frame, and a missing resource would be a panic rather than an empty fade.
    .init_resource::<RowFade>()
    // The popups' numbers, starting at what `theme` ships, and which of them is
    // open — F4 the brought-forward case, F5 the outline, F6 the row. `--popup <name>`
    // opens one at startup, which is how a capture gets a picture of a panel.
    .init_resource::<Tuning>()
    .insert_resource(args.popup.as_deref().map_or_else(Popups::default, |name| {
        let open = popup_by_name(name);
        if open.is_none() {
            warn!("no popup called {name:?}: expected detail, outline or layout");
        }
        Popups { open, row: 0 }
    }))
    // Which device the action row's hotkey prompts are drawn for, starting on the
    // keyboard: that is what a window opens with.
    .init_resource::<InputDeviceState>()
    // Deep space blue behind the glow, rather than the default grey.
    .insert_resource(ClearColor(Color::srgb(0.015, 0.02, 0.05)))
    // Hidden to begin with: F3 is a development readout, not part of the
    // interface, and it should not be in the way of one.
    .insert_resource(DebugOverlayVisible(false))
    // The worst frame of the session, which the overlay shows: a smoothed frame rate hides the
    // single slow frame that makes an animation look skippy.
    .init_resource::<WorstFrame>()
    .add_systems(
        Startup,
        (setup, spawn_backdrop, spawn_popups, spawn_detail_panel),
    )
    // Paints the backdrop on a phone — at the frame's size, and once — then keeps the picture.
    .add_systems(Update, keep_backdrop)
    // A switch reads the keys and the pad, changes the console, and rebuilds the
    // row before anything lays it out. Registered on its own because the tuple
    // below is already at the twenty systems Bevy's tuples stop at — and the
    // worst-frame record rides with it for that reason alone: it reads the clock and
    // writes one resource, so where it runs makes no difference to anything.
    .add_systems(
        Update,
        (switch_input, switch_console, fade_row, track_worst_frame).chain(),
    )
    .add_systems(
        Update,
        (
            // Which device is in the player's hands, so the prompts can follow it.
            track_input_device,
            // The detail view's own clock, then everything that reads or changes it —
            // before the row is laid out, because opening it moves the selection and
            // the case that is brought forward is laid out afterwards.
            advance_detail,
            detail_input,
            // After the input, so a step taken this frame becomes the swipe that runs
            // through it rather than being a frame late.
            track_detail_slide,
            scroll_input,
            // The row's focus has to be settled before the pad is read, so the
            // d-pad knows whether it is scrolling the library or moving between
            // the actions this frame.
            action_row_input,
            gamepad_input,
            toggle_fullscreen,
            // Both turn the selected case, and `layout_cases` has to see the
            // result in the same frame or the drag lags a frame behind.
            rotate_selected_case,
            layout_cases,
            // After the row has been laid out, so what it measures is where the case has got
            // to: a click shifts the row first, and this opens the view once it has arrived.
            open_pending_detail,
            // After the row, because it blends in from where the row just put the
            // case: the two never argue about where it started.
            layout_detail_case,
            // After the row has been laid out, so the outline sits on where the
            // selected case has actually reached rather than where it is going.
            track_case_outline,
            update_hud,
            fade_hud,
            track_pointer,
            apply_action_row,
            // After the row is painted, so the case the detail view is about keeps its
            // own materials while every other one goes.
            fade_detail,
            // After the row has been painted, and only when the device changes. The prompts are
            // a group of their own because the tuple here is at the twenty systems Bevy's
            // tuples stop at: a group counts as one, and it keeps this lot in the order they
            // need anyway — the fade goes last, since it is what decides how much of the
            // pictures the three of them put there shows.
            (
                update_prompts,
                update_play_prompt,
                update_platform_prompts,
                // The mip chains for whatever pictures those three have just put on the
                // prompts: one chain per picture, built the frame after it loads. Bevy
                // builds none, and a 128 px prompt drawn at 36 is 3.6:1 of minification
                // for a linear sampler to resample out of a 2x2 neighbourhood.
                prompt_textures,
                // Last of the row, because a device change replaces the prompts' pictures
                // and this is what decides how much of them shows.
                fade_action_trim,
            )
                .chain(),
        )
            .chain(),
    )
    .add_systems(
        Update,
        (
            // The panel: filled in from the selection, faded with the view, and lit
            // while the pointer is on its button.
            update_detail_panel,
            fade_detail_panel,
            detail_button,
            // Three quick taps on the screen open the overlay, which is `F3`'s gesture and
            // which a phone has no key for. Ahead of the key, so a hand on both is not a
            // fight: the tap has already been counted by the time the key is read.
            debug_taps,
            toggle_debug_overlay,
            update_debug_overlay,
            // The popups run last: the systems above read their numbers on the
            // next frame, so a knob lands in one piece rather than halfway
            // through a frame's layout.
            toggle_popups,
            popup_keys,
            popup_buttons,
            update_popups,
        )
            .chain(),
    );

    // Bevy's gamepad support has no Android backend — `bevy_gilrs` logs that it
    // cannot start — so on a phone the pad arrives over JNI instead, from
    // `MainActivity`, which taps the events the framework hands the activity. See
    // `pad.rs` for the whole of it and the reasons winit could not be it.
    #[cfg(target_os = "android")]
    app.add_plugins(pad::AndroidPadPlugin);

    // Logged after `DefaultPlugins`, so the logger is already installed. Not on the web or on
    // Android: neither has a directory of artwork beside the binary to have searched — the page
    // fetches it from beside itself, and the app reads it out of the APK's own `assets/` — so a
    // warning about not having found one would be both wrong and alarming. See `cli.rs`.
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    report_asset_root(asset_root.as_deref());

    // The shelf: the demo list at once, or an empty one the background scan fills.
    // Either way the window opens now rather than after a folder has been read and its
    // covers fetched — see `scanner::load_in_background`.
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        // A start from an older build has its settings and covers beside `assets/`;
        // move them under the user's data directory before anything reads them.
        if let (Some(asset_root), Some(user_root)) = (asset_root.as_deref(), user_root.as_deref()) {
            storage::migrate(asset_root, user_root);
        }

        let shelf = if DEMO {
            Shelf::demo()
        } else {
            // The shelf from before the app was closed, read at once rather than after
            // a folder has been walked: the row is up on the first frame and the scan
            // fills in anything that changed behind it.
            user_root
                .as_deref()
                .map(load_cached_library)
                .unwrap_or_default()
                .shelf()
        };
        app.insert_resource(AssetRoot(asset_root.clone()));
        app.insert_resource(CoverLayout(load_cover_layout(
            asset_root.as_deref(),
            &shelf,
        )));
        app.insert_resource(shelf);
        app.insert_resource(Settings::default());
        app.insert_resource(ShelfGeneration::default());

        if !DEMO {
            if let Some(root) = user_root.clone() {
                // The settings file, the scan and the covers, off the main thread. Their
                // messages are drained once a frame — see `scene::receive_library_loads` —
                // so each cover is used as soon as it is on disk.
                let (sender, receiver) = std::sync::mpsc::channel();
                let settings_file = settings_path(&root);
                let asset_root = asset_root.clone();
                std::thread::spawn(move || {
                    load_in_background(settings_file, asset_root, Some(root), sender)
                });
                app.insert_resource(LibraryLoads(std::sync::Mutex::new(receiver)));
                app.add_systems(
                    Update,
                    (receive_library_loads, rebuild_scanned_shelf).chain(),
                );
            }
        }
    }

    // No settings file on the page or on the phone, so `demo` is what fills their
    // shelf: their build scripts turn it on.
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    {
        let shelf = if DEMO {
            Shelf::demo()
        } else {
            Shelf::default()
        };
        app.insert_resource(CoverLayout(load_cover_layout(
            asset_root.as_deref(),
            &shelf,
        )));
        app.insert_resource(shelf);
        app.insert_resource(Settings::default());
    }

    // `--capture [seconds]` saves a frame and prints the frame rate once a
    // second, so a build can be checked without a human at the keyboard.
    if let Some(seconds) = args.capture {
        app.insert_resource(CaptureTimer(Timer::from_seconds(seconds, TimerMode::Once)))
            // Five seconds between readings rather than one: the line is a write to the console
            // over the WSL pipe, and that costs a frame or three — an instrument that fires once
            // a second puts a hitch in every second it measures.
            .insert_resource(PerfTrace(Timer::from_seconds(5.0, TimerMode::Repeating)))
            .add_systems(Update, (take_capture_screenshot, trace_perf));
    }

    app.run();
}
