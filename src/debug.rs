//! The measurements overlay, the capture flag, and the popups.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::diagnostic::{
    DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin,
};
use bevy::ecs::entity::Entities;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::PrimaryWindow;
use std::path::PathBuf;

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

pub(crate) fn trace_perf(
    time: Res<Time>,
    entities: &Entities,
    mut timer: ResMut<PerfTrace>,
    mut frames: Local<u32>,
) {
    *frames += 1;
    if !timer.0.tick(time.delta()).just_finished() {
        return;
    }

    // Ground truth: how many frames actually ran in the last window, plus the
    // live entity count so a checklist run can confirm what was spawned.
    info!(
        "perf: {} frames/s, {} entities (last delta {:.2} ms)",
        *frames,
        entities.len(),
        time.delta_secs() * 1000.0
    );
    *frames = 0;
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

/// Refresh the debug overlay from the diagnostics store each frame.
pub(crate) fn update_debug_overlay(
    diagnostics: Res<DiagnosticsStore>,
    visible: Res<DebugOverlayVisible>,
    window: Query<&Window, With<PrimaryWindow>>,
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
            format!(
                "{}x{}",
                w.resolution.physical_width(),
                w.resolution.physical_height()
            ),
        ),
        Err(_) => ("-".to_string(), "-".to_string()),
    };

    text.0 = format_debug_text(fps, frame_ms, entities, &present_mode, &size);
}

/// Build the debug overlay's text. Split out so it can be unit-tested without
/// starting an app or opening a window.
pub(crate) fn format_debug_text(
    fps: Option<f64>,
    frame_ms: Option<f64>,
    entities: Option<f64>,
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

    format!(
        "DEBUG  (F3 to hide)\n\
         FPS        {fps}\n\
         Frame time {frame_ms}\n\
         Entities   {entities}\n\
         Present    {present_mode}\n\
         Window     {size}"
    )
}
