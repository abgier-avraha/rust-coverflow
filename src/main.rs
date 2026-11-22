//! rust-coverflow — prototype 1.
//!
//! A horizontal row of *flat placeholder geometry* (thin cuboids standing in for
//! game cases) that you can scroll through with the keyboard. No artwork, no
//! emulator integration, no database yet — just the core interaction:
//! pick an item, and the row fans out around it like a coverflow.
//!
//! Controls: Left/Right arrows or A/D to scroll.

use bevy::pbr::CascadeShadowConfigBuilder;
use bevy::prelude::*;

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

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "rust-coverflow — flat placeholder row".into(),
                ..default()
            }),
            ..default()
        }))
        .init_resource::<Selection>()
        .add_systems(Startup, setup)
        .add_systems(Update, (scroll_input, layout_cases, update_hud).chain())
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
            CaseItem {
                index: i,
                material,
            },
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
        let last = CASE_COUNT.saturating_sub(1) as i32;
        let next = (selection.index as i32 + delta).clamp(0, last);
        selection.index = next as usize;
    }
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
        let dist = offset.abs().min(3.0);

        let target_pos = Vec3::new(offset * SPACING, 0.0, -dist * DEPTH_PER_STEP);
        let target_rot = Quat::from_rotation_y(-offset.clamp(-1.0, 1.0) * MAX_TILT);
        let target_scale = Vec3::splat((1.0 - dist * SCALE_FALLOFF).max(0.6));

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
        "Game {} / {}\nScroll:  \u{2190} / \u{2192}  or  A / D",
        selection.index + 1,
        CASE_COUNT
    );
}

