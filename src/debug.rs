//! The measurements overlay, the capture flag, and the popups.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::diagnostic::{
    DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin,
};
use bevy::ecs::entity::Entities;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::{Monitor, PrimaryMonitor, PrimaryWindow};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::theme::*;

/// Marker for the debug overlay (top-right).
#[derive(Component)]
pub(crate) struct DebugOverlay;

/// Counts down, then a single frame is written to `shot.png`.
#[derive(Resource)]
pub(crate) struct CaptureTimer(pub(crate) Timer);

pub(crate) fn take_capture_screenshot(
    time: Res<Time>,
    mut timer: ResMut<CaptureTimer>,
    mut commands: Commands,
) {
    if !timer.0.tick(time.delta()).just_finished() {
        return;
    }

    // Write next to the executable rather than to the working directory, which
    // may be a slow UNC path when the app is launched from WSL.
    let path = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("shot.png")))
        .unwrap_or_else(|| PathBuf::from("shot.png"));

    info!("saving frame to {}", path.display());
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
}

/// Prints the frame rate once a second, so a checklist run has real numbers.
#[derive(Resource)]
pub(crate) struct PerfTrace(pub(crate) Timer);

/// The worst frame time of the session so far, in milliseconds.
///
/// A smoothed frame rate hides the one thing that makes an animation look skippy: a frame in
/// fifty taking three times as long as the frames around it. This is what the overlay shows
/// instead — and the first frame is left out of it, because that one carries the startup rather
/// than anything that is being animated.
#[derive(Resource, Default)]
pub(crate) struct WorstFrame(pub(crate) f32);

/// Keep the worst frame time of the session, for the overlay to show.
pub(crate) fn track_worst_frame(
    time: Res<Time>,
    mut worst: ResMut<WorstFrame>,
    mut first: Local<bool>,
) {
    if !*first {
        *first = true;
        return;
    }
    let ms = time.delta_secs() * 1000.0;
    if ms > worst.0 {
        worst.0 = ms;
    }
}

/// Print the frame rate, the display's refresh rate, and the frame-time spread, every few seconds.
///
/// Not every second, which is what this did first: the line goes to the console over the WSL
/// pipe to Windows, and that write costs a frame or three — so an instrument firing once a second
/// was putting a 30 ms hitch into every second it measured, which is 3x the frame time and reads
/// as a skip. Five seconds is resolution enough for a checklist and cheap enough that what it
/// reports is what the app is doing.
///
/// The three frame times are the point of the rest: `min` is what the app costs when nothing
/// holds it back, `mean` is what it settles at, and `worst` is the hitch. A mean far above the
/// minimum means the app is being *paced* rather than limited by its own cost, and a frame rate
/// that is not a multiple of the display's refresh rate is what judder is.
pub(crate) fn trace_perf(
    time: Res<Time>,
    entities: &Entities,
    monitor: Query<&Monitor, With<PrimaryMonitor>>,
    mut timer: ResMut<PerfTrace>,
    mut frames: Local<u32>,
    mut sum: Local<f32>,
    mut min: Local<f32>,
    mut worst: Local<f32>,
) {
    *frames += 1;
    let ms = time.delta_secs() * 1000.0;
    *sum += ms;
    *worst = worst.max(ms);
    *min = if *frames == 1 { ms } else { min.min(ms) };
    if !timer.0.tick(time.delta()).just_finished() {
        return;
    }

    // The rate over the window it was counted in, never "per second": assuming the interval was
    // one second is how this came to report 476 frames/s for an app running at 95.
    let window_secs = timer.0.duration().as_secs_f32().max(1e-3);
    let rate = *frames as f32 / window_secs;
    let mean = *sum / *frames as f32;
    let refresh = monitor
        .get_single()
        .ok()
        .and_then(|monitor| monitor.refresh_rate_millihertz)
        .map_or("-".to_string(), |milli| {
            format!("{:.2} Hz", milli as f32 / 1000.0)
        });

    info!(
        "perf: {rate:.0} frames/s over {window_secs:.1} s, {} entities, display {refresh} \
         (frame ms: min {min:.2}, mean {mean:.2}, worst {worst:.2})",
        entities.len(),
        min = *min,
        worst = *worst,
    );
    *frames = 0;
    *sum = 0.0;
    *worst = 0.0;
}

/// Whether the debug overlay is currently shown (toggled with F3).
#[derive(Resource)]
pub(crate) struct DebugOverlayVisible(pub(crate) bool);

/// F3 toggles the debug overlay.
pub(crate) fn toggle_debug_overlay(
    keys: Res<ButtonInput<KeyCode>>,
    mut visible: ResMut<DebugOverlayVisible>,
) {
    if keys.just_pressed(KeyCode::F3) {
        visible.0 = !visible.0;
    }
}

/// Whether a touch that began `held` seconds ago and has travelled `moved` pixels is a tap.
///
/// A drag is not a tap, and on this screen a drag is how the case is turned: counting
/// finger-downs alone would open the overlay after three quick turns of a case. Pure, like
/// the rest of the gesture, so both halves can be checked without a screen.
pub(crate) fn is_tap(held: f32, moved: f32) -> bool {
    held <= TAP_SECONDS && moved <= TAP_MOVE
}

/// How many taps in a row this one makes, given the run so far and when it last tapped.
///
/// Taps count while they come within [`TAP_WINDOW`] of each other; after a longer pause the
/// count starts again at one. Pure.
pub(crate) fn tap_run(counted: usize, last: Option<f32>, now: f32) -> usize {
    match last {
        Some(at) if now - at <= TAP_WINDOW => counted + 1,
        _ => 1,
    }
}

/// Three quick taps on the screen open the debug overlay.
///
/// The panel is `F3`'s, and a phone has no `F3`: this is the frame rate, the entity count
/// and the rest of it without a keyboard. It reads `Touches` rather than the pointer, so a
/// mouse click cannot count towards it — a mouse has no touch id — and on a desk, where
/// nothing sends touches, the system simply finds nothing and `F3` stays the way in.
pub(crate) fn debug_taps(
    time: Res<Time>,
    touches: Res<Touches>,
    mut visible: ResMut<DebugOverlayVisible>,
    // Where each finger still down started, and when, so a release can be told from a drag.
    mut down: Local<HashMap<u64, (f32, Vec2)>>,
    // The run of taps so far, and when the last one landed.
    mut run: Local<(usize, Option<f32>)>,
) {
    let now = time.elapsed_secs();

    for touch in touches.iter_just_pressed() {
        down.insert(touch.id(), (now, touch.position()));
    }

    for touch in touches.iter_just_released() {
        let Some((started, from)) = down.remove(&touch.id()) else {
            continue;
        };
        if !is_tap(now - started, touch.position().distance(from)) {
            continue;
        }

        run.0 = tap_run(run.0, run.1, now);
        run.1 = Some(now);
        if run.0 >= DEBUG_TAPS {
            visible.0 = !visible.0;
            *run = (0, None);
        }
    }

    // A finger that has been down longer than a tap can still be counted, and a touch the
    // system cancels never sends a release at all, so the map is swept rather than expected
    // to empty itself.
    down.retain(|_, (started, _)| now - *started <= TAP_SECONDS);
}

/// Refresh the debug overlay from the diagnostics store each frame.
pub(crate) fn update_debug_overlay(
    diagnostics: Res<DiagnosticsStore>,
    visible: Res<DebugOverlayVisible>,
    worst: Res<WorstFrame>,
    window: Query<&Window, With<PrimaryWindow>>,
    monitor: Query<&Monitor, With<PrimaryMonitor>>,
    mut overlay: Query<(&mut Text, &mut Node), With<DebugOverlay>>,
) {
    let Ok((mut text, mut node)) = overlay.get_single_mut() else {
        return;
    };

    // Hiding via `Display::None` also takes it out of the UI layout.
    if !visible.0 {
        node.display = Display::None;
        return;
    }
    node.display = Display::Flex;

    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed());
    let frame_ms = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
        .and_then(|d| d.smoothed());
    let entities = diagnostics
        .get(&EntityCountDiagnosticsPlugin::ENTITY_COUNT)
        .and_then(|d| d.value());

    let (present_mode, size) = match window.get_single() {
        Ok(w) => (
            format!("{:?}", w.present_mode),
            // What the display is running at, because a frame rate that is not a multiple of the
            // refresh rate is what judder is: the frames are even and the presenting is not.
            format!(
                "{}x{} @ {}",
                w.resolution.physical_width(),
                w.resolution.physical_height(),
                monitor
                    .get_single()
                    .ok()
                    .and_then(|monitor| monitor.refresh_rate_millihertz)
                    .map_or("-".to_string(), |milli| format!(
                        "{:.2} Hz",
                        milli as f32 / 1000.0
                    )),
            ),
        ),
        Err(_) => ("-".to_string(), "-".to_string()),
    };

    text.0 = format_debug_text(fps, frame_ms, entities, worst.0, &present_mode, &size);
}

/// Build the debug overlay's text. Split out so it can be unit-tested without
/// starting an app or opening a window.
pub(crate) fn format_debug_text(
    fps: Option<f64>,
    frame_ms: Option<f64>,
    entities: Option<f64>,
    worst_ms: f32,
    present_mode: &str,
    size: &str,
) -> String {
    let fps = match fps {
        Some(v) => format!("{v:6.1}"),
        None => "   ---".to_string(),
    };
    let frame_ms = match frame_ms {
        Some(v) => format!("{v:6.2} ms"),
        None => "     ---".to_string(),
    };
    let entities = match entities {
        Some(v) => format!("{v:6.0}"),
        None => "   ---".to_string(),
    };
    // The worst frame of the session, and never a placeholder: it is measured here rather than
    // from the diagnostics store, so it is zero only before the second frame of the app.
    let worst_ms = format!("{worst_ms:6.2} ms");

    format!(
        "DEBUG  (F3 to hide)\n\
         FPS        {fps}\n\
         Frame time {frame_ms}\n\
         Worst      {worst_ms}\n\
         Entities   {entities}\n\
         Present    {present_mode}\n\
         Window     {size}"
    )
}
