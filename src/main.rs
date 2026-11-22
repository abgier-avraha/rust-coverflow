//! rust-coverflow — prototype 1.
//!
//! A horizontal row of *flat placeholder geometry* (thin cuboids standing in for
//! game cases) that you can scroll through with the keyboard. No artwork, no
//! emulator integration, no database yet — just the core interaction:
//! pick an item, and the row fans out around it like a coverflow.
//!
//! Controls: Left/Right arrows or A/D to scroll, F3 toggles the debug overlay.
//!
//! Built and tested on Windows (`x86_64-pc-windows-gnu`); see `.cargo/config.toml`.

use bevy::diagnostic::{
    DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin,
};
use bevy::pbr::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use bevy::window::{PresentMode, PrimaryWindow};

/// How many placeholder cases to lay out in the row.
const CASE_COUNT: usize = 20;

/// Horizontal distance between adjacent cases, in world units.
const SPACING: f32 = 1.65;
/// How far a case is pushed back (into -Z) per step away from the selection.
const DEPTH_PER_STEP: f32 = 0.35;
/// Maximum Y rotation (radians) applied to the nearest neighbours.
const MAX_TILT: f32 = 0.55;
/// Per-step scale falloff for cases away from the selection.
const SCALE_FALLOFF: f32 = 0.05;

/// Footprint of a PS2-style DVD case (~13.5 x 19 x 1.4 cm), i.e. a flat plate
/// rather than a cube.
const CASE_W: f32 = 1.35;
const CASE_H: f32 = 1.90;
const CASE_D: f32 = 0.14;

/// Marker + payload for one spawned placeholder case.
#[derive(Component)]
struct CaseItem {
    index: usize,
    /// Each case owns its own material so the selection can be highlighted.
    material: Handle<StandardMaterial>,
}

/// Which case is currently centred / "selected".
#[derive(Resource, Default)]
struct Selection {
    index: usize,
}

/// Marker for the on-screen help text.
#[derive(Component)]
struct Hud;

/// Marker for the debug overlay (top-right).
#[derive(Component)]
struct DebugOverlay;

/// Whether the debug overlay is currently shown (toggled with F3).
#[derive(Resource)]
struct DebugOverlayVisible(bool);

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "rust-coverflow — flat placeholder row".into(),
                // Vsync on: hard-caps presentation to the display's refresh rate.
                // Swap for `PresentMode::AutoNoVsync` to uncap it while
                // profiling, or `AutoVsync` to let the backend choose.
                present_mode: PresentMode::Fifo,
                ..default()
            }),
            ..default()
        }))
        // FPS, frame time and entity count, drawn by `update_debug_overlay`.
        .add_plugins((FrameTimeDiagnosticsPlugin, EntityCountDiagnosticsPlugin))
        .init_resource::<Selection>()
        .insert_resource(DebugOverlayVisible(true))
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                scroll_input,
                layout_cases,
                update_hud,
                toggle_debug_overlay,
                update_debug_overlay,
            )
                .chain(),
        )
        .run();
}

/// Spawn the case row, lighting, a floor and the camera.
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // One shared mesh for every case (flat placeholder geometry).
    let case_mesh = meshes.add(Cuboid::new(CASE_W, CASE_H, CASE_D));

    // A palette so the placeholders are easy to tell apart while scrolling.
    let palette = [
        Color::srgb(0.85, 0.26, 0.24),
        Color::srgb(0.95, 0.62, 0.20),
        Color::srgb(0.95, 0.86, 0.30),
        Color::srgb(0.36, 0.72, 0.38),
        Color::srgb(0.25, 0.60, 0.85),
        Color::srgb(0.45, 0.40, 0.85),
        Color::srgb(0.78, 0.38, 0.76),
        Color::srgb(0.55, 0.55, 0.60),
    ];

    for i in 0..CASE_COUNT {
        let material = materials.add(StandardMaterial {
            base_color: palette[i % palette.len()],
            perceptual_roughness: 0.35,
            metallic: 0.1,
            ..default()
        });

        // Start in a straight line; the layout system fans them out (and does
        // a nice little settle animation on startup).
        commands.spawn((
            Mesh3d(case_mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(i as f32 * SPACING, 0.0, 0.0),
            CaseItem { index: i, material },
        ));
    }

    // Soft ambient fill so unlit faces aren't pure black.
    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.70, 0.75, 0.90),
        brightness: 260.0,
    });

    // Key light, with cascades tightened for a small (case-sized) scene.
    commands.spawn((
        DirectionalLight {
            illuminance: 9_000.0,
            shadows_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            first_cascade_far_bound: 6.0,
            maximum_distance: 30.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(4.0, 8.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    // Dark floor, so the cases cast visible contact shadows.
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(80.0, 26.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.10, 0.10, 0.13),
            perceptual_roughness: 1.0,
            ..default()
        })),
        Transform::from_xyz(0.0, -CASE_H / 2.0 - 0.05, -1.0),
    ));

    // Fixed camera looking down the row, so scrolling moves cases past it.
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 0.30, 4.60).looking_at(Vec3::new(0.0, 0.0, -0.25), Vec3::Y),
    ));

    // On-screen help.
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: 22.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(14.0),
            left: Val::Px(16.0),
            ..default()
        },
        Hud,
    ));

    // Debug overlay (top-right), filled in by `update_debug_overlay`.
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: 16.0,
            ..default()
        },
        TextColor(Color::srgb(0.65, 1.0, 0.65)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(14.0),
            right: Val::Px(16.0),
            ..default()
        },
        DebugOverlay,
    ));
}

/// Horizontal scrolling: Left/Right arrows or A/D move the selection.
fn scroll_input(keys: Res<ButtonInput<KeyCode>>, mut selection: ResMut<Selection>) {
    let mut delta: i32 = 0;
    if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) {
        delta += 1;
    }
    if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) {
        delta -= 1;
    }

    if delta != 0 {
        selection.index = stepped_index(selection.index, delta, CASE_COUNT);
    }
}

/// Pure step function for horizontal navigation: move `current` by `delta`,
/// clamped to `0..CASE_COUNT`. Kept separate from the ECS system so it can be
/// unit-tested without spinning up an App (or a GPU).
fn stepped_index(current: usize, delta: i32, count: usize) -> usize {
    let last = count.saturating_sub(1) as i32;
    (current as i32 + delta).clamp(0, last) as usize
}

/// Target transform for a case `offset` whole steps away from the selection.
/// Returns `(translation, rotation, scale)`. Pure, so the coverflow layout can
/// be validated by tests rather than by eye.
fn case_layout(offset: f32) -> (Vec3, Quat, Vec3) {
    let dist = offset.abs().min(3.0);
    let translation = Vec3::new(offset * SPACING, 0.0, -dist * DEPTH_PER_STEP);
    let rotation = Quat::from_rotation_y(-offset.clamp(-1.0, 1.0) * MAX_TILT);
    let scale = Vec3::splat((1.0 - dist * SCALE_FALLOFF).max(0.6));
    (translation, rotation, scale)
}

/// Animate every case towards its fanned-out coverflow position.
fn layout_cases(
    time: Res<Time>,
    selection: Res<Selection>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut query: Query<(&CaseItem, &mut Transform)>,
) {
    // Frame-rate independent exponential smoothing.
    let t = 1.0 - (-10.0 * time.delta_secs()).exp();

    for (case, mut transform) in &mut query {
        let offset = case.index as f32 - selection.index as f32;
        let (target_pos, target_rot, target_scale) = case_layout(offset);

        transform.translation = transform.translation.lerp(target_pos, t);
        transform.rotation = transform.rotation.slerp(target_rot, t);
        transform.scale = transform.scale.lerp(target_scale, t);

        // Subtle glow on the selected case.
        if let Some(mat) = materials.get_mut(&case.material) {
            mat.emissive = if case.index == selection.index {
                let base = mat.base_color.to_linear();
                LinearRgba::rgb(base.red * 0.35, base.green * 0.35, base.blue * 0.35)
            } else {
                LinearRgba::rgb(0.0, 0.0, 0.0)
            };
        }
    }
}

/// Keep the HUD in sync with the current selection.
fn update_hud(selection: Res<Selection>, mut hud: Query<&mut Text, With<Hud>>) {
    if !selection.is_changed() {
        return;
    }

    let Ok(mut text) = hud.get_single_mut() else {
        return;
    };

    text.0 = format!(
        "Game {} / {}\nScroll:  \u{2190} / \u{2192}  or  A / D\nF3: debug overlay",
        selection.index + 1,
        CASE_COUNT
    );
}

/// F3 toggles the debug overlay.
fn toggle_debug_overlay(keys: Res<ButtonInput<KeyCode>>, mut visible: ResMut<DebugOverlayVisible>) {
    if keys.just_pressed(KeyCode::F3) {
        visible.0 = !visible.0;
    }
}

/// Refresh the debug overlay from the diagnostics store each frame.
fn update_debug_overlay(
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
fn format_debug_text(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepped_index_advances_and_clamps() {
        assert_eq!(stepped_index(0, 1, 20), 1);
        assert_eq!(stepped_index(5, -1, 20), 4);
        // Clamped at the ends rather than wrapping or panicking.
        assert_eq!(stepped_index(0, -1, 20), 0);
        assert_eq!(stepped_index(19, 1, 20), 19);
        assert_eq!(stepped_index(0, 100, 20), 19);
        // Degenerate input must not underflow.
        assert_eq!(stepped_index(0, 1, 0), 0);
    }

    #[test]
    fn selected_case_faces_the_camera() {
        let (pos, rot, scale) = case_layout(0.0);
        assert_eq!(pos, Vec3::ZERO);
        assert_eq!(rot, Quat::IDENTITY);
        assert_eq!(scale, Vec3::ONE);
    }

    #[test]
    fn neighbours_fan_out_symmetrically() {
        let (left_pos, left_rot, left_scale) = case_layout(-1.0);
        let (right_pos, right_rot, right_scale) = case_layout(1.0);

        // Equal spacing either side, mirrored.
        assert!((right_pos.x - SPACING).abs() < 1e-6);
        assert!((left_pos.x + SPACING).abs() < 1e-6);
        assert!((right_pos.z - left_pos.z).abs() < 1e-6);
        assert!((right_pos.z + DEPTH_PER_STEP).abs() < 1e-6);

        // Tilted away from the camera in opposite directions.
        assert_eq!(right_rot, Quat::from_rotation_y(-MAX_TILT));
        assert_eq!(left_rot, Quat::from_rotation_y(MAX_TILT));

        assert_eq!(right_scale, left_scale);
        assert!((right_scale.x - (1.0 - SCALE_FALLOFF)).abs() < 1e-6);
    }

    #[test]
    fn depth_and_scale_cap_out_but_tilt_clamps_first() {
        // Rotation stops growing at +/- MAX_TILT.
        assert_eq!(case_layout(5.0).1, Quat::from_rotation_y(-MAX_TILT));
        assert_eq!(case_layout(50.0).1, Quat::from_rotation_y(-MAX_TILT));

        // Depth and scale progress for 3 steps, then hold steady.
        let (near_pos, _, near_scale) = case_layout(2.0);
        let (cap_pos, _, cap_scale) = case_layout(3.0);
        let (beyond_pos, _, beyond_scale) = case_layout(9.0);

        assert!((near_pos.z + 2.0 * DEPTH_PER_STEP).abs() < 1e-6);
        assert!((cap_pos.z + 3.0 * DEPTH_PER_STEP).abs() < 1e-6);
        assert!((beyond_pos.z + 3.0 * DEPTH_PER_STEP).abs() < 1e-6);

        assert_eq!(cap_scale, beyond_scale);
        assert!(near_scale.x > cap_scale.x);
        // Scale floor is respected however long the row is.
        assert!(beyond_scale.x >= 0.6);
    }

    #[test]
    fn debug_text_shows_placeholders_before_measurements_exist() {
        let text = format_debug_text(None, None, None, "Fifo", "1280x720");
        assert_eq!(text.lines().count(), 6, "got: {text}");
        assert!(text.contains("---"), "got: {text}");
        assert!(text.contains("Fifo"), "got: {text}");
        assert!(text.contains("1280x720"), "got: {text}");
        // No FPS/frame-time/entity numbers should be rendered yet.
        assert!(!text.contains("0.0"), "got: {text}");
    }

    #[test]
    fn debug_text_formats_measurements() {
        let text = format_debug_text(Some(59.94), Some(16.68), Some(27.0), "Fifo", "2560x1440");
        assert_eq!(text.lines().count(), 6, "got: {text}");
        assert!(text.contains("59.9"), "got: {text}");
        assert!(text.contains("16.68 ms"), "got: {text}");
        assert!(text.contains("27"), "got: {text}");
        assert!(text.contains("Fifo"), "got: {text}");
        assert!(text.contains("2560x1440"), "got: {text}");
    }
}
