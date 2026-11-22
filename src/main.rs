//! rust-coverflow — prototype 3.
//!
//! A coverflow of twelve GameCube cases, with the case generated procedurally
//! (see [`gamecube`]): moulded plastic shell, a **wrap-around printed sleeve**
//! carrying the front, spine and back in a single texture, a moulded grip relief
//! along the opening edge, and a slightly warped transparent shrink-wrap film
//! over the top.
//!
//! Controls: Left/Right arrows or A/D to scroll, F3 toggles the debug overlay.
//!
//! Built and tested on Windows (`x86_64-pc-windows-gnu`); see `.cargo/config.toml`.

mod gamecube;

use std::path::{Path, PathBuf};

use bevy::diagnostic::{
    DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin,
};
use bevy::image::{ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::pbr::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use bevy::render::alpha::AlphaMode;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::{PresentMode, PrimaryWindow};

use gamecube::{CaseMeshes, WrapUv, CASE_H};

/// The GameCube library. Twelve fixed titles for now, and every case reuses the
/// same test scan until real per-game artwork is wired up.
const GAMES: [&str; 12] = [
    "Pikmin",
    "The Legend of Zelda: The Wind Waker",
    "Metroid Prime",
    "Super Mario Sunshine",
    "Super Smash Bros. Melee",
    "Mario Kart: Double Dash!!",
    "Luigi's Mansion",
    "Animal Crossing",
    "Star Fox Adventures",
    "F-Zero GX",
    "Paper Mario: The Thousand-Year Door",
    "Resident Evil 4",
];

/// How many cases are laid out in the row.
const CASE_COUNT: usize = GAMES.len();

/// Horizontal distance between adjacent cases, in world units.
const SPACING: f32 = 1.5;
/// How far a case is pushed back (into -Z) per step away from the selection.
const DEPTH_PER_STEP: f32 = 0.35;
/// Maximum Y rotation (radians) applied to the nearest neighbours.
const MAX_TILT: f32 = 0.55;
/// Per-step scale falloff for cases away from the selection.
const SCALE_FALLOFF: f32 = 0.05;

/// The printed sleeve, laid flat as `back | spine | front`, relative to `assets/`.
const WRAP_ASSET: &str = "textures/gamecube/wrap.png";
/// The sidecar saying where each panel sits in the wrap, relative to `assets/`.
const WRAP_UV_ASSET: &str = "textures/gamecube/wrap.uv";

/// One case in the row.
#[derive(Component)]
struct CaseItem {
    index: usize,
    title: &'static str,
    /// The sleeve material, lit up while this case is selected.
    art: Handle<StandardMaterial>,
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

const USAGE: &str = "\
rust-coverflow - GameCube case coverflow prototype

USAGE:
    rust-coverflow [--assets <dir>] [--capture [seconds]] [--help]

OPTIONS:
    --assets <dir>       Assets root: the directory holding `assets/`, or the
                         `assets` directory itself. Without this, the app looks
                         next to the executable, then up the directory tree,
                         then CARGO_MANIFEST_DIR.
    --capture [seconds]  Save a frame to shot.png after N seconds (default 4)
                         and print the frame rate once a second.
    -h, --help           Show this message.
";

/// Command-line options.
#[derive(Debug, Default, PartialEq)]
struct Args {
    /// Overrides where `assets/` is looked for.
    assets: Option<PathBuf>,
    /// Seconds to wait before writing `shot.png`.
    capture: Option<f32>,
}

impl Args {
    fn parse(argv: impl IntoIterator<Item = String>) -> Self {
        let mut args = Args::default();
        let mut argv = argv.into_iter();

        while let Some(arg) = argv.next() {
            match arg.as_str() {
                "--assets" => args.assets = argv.next().map(PathBuf::from).map(as_asset_root),
                "--capture" => {
                    args.capture = Some(
                        argv.next()
                            .and_then(|value| value.parse().ok())
                            .unwrap_or(4.0),
                    );
                }
                "-h" | "--help" => {
                    println!("{USAGE}");
                    std::process::exit(0);
                }
                other => warn!("ignoring unknown argument: {other}"),
            }
        }

        args
    }
}

/// Accept either the directory that holds `assets/` or the `assets` directory
/// itself, since both are natural things to type.
fn as_asset_root(path: PathBuf) -> PathBuf {
    if path.join("assets").is_dir() {
        return path;
    }
    if path.file_name().is_some_and(|name| name == "assets") {
        if let Some(parent) = path.parent() {
            return parent.to_path_buf();
        }
    }
    path
}

/// The file whose presence proves a directory really is the assets root.
fn artwork_marker(root: &Path) -> PathBuf {
    root.join("assets").join(WRAP_ASSET)
}

/// Parse the two normalised U boundaries written beside the wrap texture:
/// where the spine starts and where the front starts.
fn parse_wrap_uv(text: &str) -> Option<WrapUv> {
    let values: Vec<f32> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .flat_map(|line| line.split_whitespace())
        .filter_map(|field| field.parse().ok())
        .collect();

    match values.as_slice() {
        [spine_start, front_start] if spine_start < front_start => Some(WrapUv {
            spine_start: *spine_start,
            front_start: *front_start,
        }),
        _ => None,
    }
}

/// Read the wrap's panel boundaries, falling back to an even split so a missing
/// or malformed sidecar still renders something sensible.
fn load_wrap_uv(root: Option<&Path>) -> WrapUv {
    let Some(path) = root.map(|root| root.join("assets").join(WRAP_UV_ASSET)) else {
        return WrapUv::FALLBACK;
    };

    let parsed = std::fs::read_to_string(&path)
        .inspect_err(|error| {
            warn!("could not read {}: {error}", path.display());
        })
        .ok()
        .and_then(|text| parse_wrap_uv(&text));

    parsed.unwrap_or_else(|| {
        warn!(
            "no usable panel boundaries in {}; falling back to an even split",
            path.display()
        );
        WrapUv::FALLBACK
    })
}

/// Find the directory that contains `assets/`.
///
/// Bevy resolves `assets/` against the executable's own directory, so an exe
/// run straight out of `target/<triple>/release/` finds nothing. Probe the
/// plausible locations instead, preferring one that actually holds the cover
/// scan, and hand the winner to Bevy through `BEVY_ASSET_ROOT` — the one
/// variable Bevy checks before anything else.
fn locate_asset_root(
    override_root: Option<&Path>,
    exe_dir: Option<&Path>,
    manifest_dir: Option<&Path>,
    cwd: Option<&Path>,
) -> Option<PathBuf> {
    let mut candidates: Vec<&Path> = Vec::new();
    candidates.extend(override_root);
    candidates.extend(exe_dir);
    // The dev layout, where the exe sits in target/<triple>/release.
    if let Some(dir) = exe_dir {
        candidates.extend(dir.ancestors().skip(1).take(5));
    }
    candidates.extend(manifest_dir);
    candidates.extend(cwd);

    let has_art = |root: &Path| artwork_marker(root).is_file();
    let has_assets = |root: &Path| root.join("assets").is_dir();

    candidates
        .iter()
        .copied()
        .find(|root| has_art(root))
        .or_else(|| candidates.iter().copied().find(|root| has_assets(root)))
        .map(Path::to_path_buf)
}

/// Say where the artwork came from, and flag the common failure modes.
fn report_asset_root(root: Option<&Path>) {
    match root {
        Some(root) if artwork_marker(root).is_file() => {
            info!("assets: {}", root.display());
            if root.to_string_lossy().starts_with(r"\\") {
                warn!(
                    "assets live on a WSL share, which Windows reads slowly - run \
                     scripts/package-windows.sh to copy the build somewhere native"
                );
            }
        }
        Some(root) => warn!(
            "found assets at {} but {} is missing - run scripts/fetch_test_art.sh",
            root.display(),
            WRAP_ASSET
        ),
        None => warn!(
            "could not find an assets folder - run scripts/fetch_test_art.sh, \
             or point at one with --assets <dir>"
        ),
    }
}

/// Counts down, then a single frame is written to `shot.png`.
#[derive(Resource)]
struct CaptureTimer(Timer);

fn take_capture_screenshot(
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
struct PerfTrace(Timer);

fn trace_perf(time: Res<Time>, mut timer: ResMut<PerfTrace>, mut frames: Local<u32>) {
    *frames += 1;
    if !timer.0.tick(time.delta()).just_finished() {
        return;
    }

    // Ground truth: how many frames actually ran in the last window.
    info!(
        "perf: {} frames/s (last delta {:.2} ms)",
        *frames,
        time.delta_secs() * 1000.0
    );
    *frames = 0;
}

/// Whether the debug overlay is currently shown (toggled with F3).
#[derive(Resource)]
struct DebugOverlayVisible(bool);

/// Where each face of the case samples the wrap-around artwork, read from
/// `wrap.uv` before the app starts.
#[derive(Resource)]
struct WrapLayout(WrapUv);

fn main() {
    let args = Args::parse(std::env::args().skip(1));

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

    let mut app = App::new();

    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "rust-coverflow — GameCube cases".into(),
            // Vsync on: hard-caps presentation to the display's refresh rate.
            // Swap for `PresentMode::AutoNoVsync` to uncap it while profiling,
            // or `AutoVsync` to let the backend choose.
            present_mode: PresentMode::Fifo,
            ..default()
        }),
        ..default()
    }))
    // FPS, frame time and entity count, drawn by `update_debug_overlay`.
    .add_plugins((FrameTimeDiagnosticsPlugin, EntityCountDiagnosticsPlugin))
    .init_resource::<Selection>()
    .insert_resource(DebugOverlayVisible(true))
    .insert_resource(WrapLayout(load_wrap_uv(asset_root.as_deref())))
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
    );

    // Logged after `DefaultPlugins`, so the logger is already installed.
    report_asset_root(asset_root.as_deref());

    // `--capture [seconds]` saves a frame and prints the frame rate once a
    // second, so a build can be checked without a human at the keyboard.
    if let Some(seconds) = args.capture {
        app.insert_resource(CaptureTimer(Timer::from_seconds(seconds, TimerMode::Once)))
            .insert_resource(PerfTrace(Timer::from_seconds(1.0, TimerMode::Repeating)))
            .add_systems(Update, (take_capture_screenshot, trace_perf));
    }

    app.run();
}

/// Load artwork with anisotropic filtering and mipmaps, which is what keeps a
/// high-resolution cover crisp once a case is tilted away from the camera.
fn load_art(asset_server: &AssetServer, path: &str) -> Handle<Image> {
    asset_server.load_with_settings(path, |settings: &mut ImageLoaderSettings| {
        // Bevy's sampler descriptor defaults to nearest filtering, which is
        // invalid alongside anisotropy, so ask for linear filters explicitly.
        settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            mipmap_filter: ImageFilterMode::Linear,
            anisotropy_clamp: 16,
            ..default()
        });
    })
}

/// Spawn the case row, lighting, a floor and the camera.
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    wrap_layout: Res<WrapLayout>,
) {
    // One set of meshes, shared by every case; only the materials differ. The
    // sleeve mesh needs to know where each panel sits in the wrap texture.
    let case = CaseMeshes::build(&mut meshes, wrap_layout.0);
    commands.insert_resource(case.clone());

    let wrap_texture = load_art(&asset_server, WRAP_ASSET);

    for (index, &title) in GAMES.iter().enumerate() {
        let plastic = materials.add(StandardMaterial {
            base_color: Color::srgb(0.17, 0.17, 0.19),
            perceptual_roughness: 0.26,
            ..default()
        });
        let art_material = materials.add(StandardMaterial {
            base_color_texture: Some(wrap_texture.clone()),
            perceptual_roughness: 0.5,
            ..default()
        });
        // Thin, glossy film: visible enough to read as shrink-wrap without
        // hiding the artwork underneath.
        let film = materials.add(StandardMaterial {
            base_color: Color::srgba(0.92, 0.95, 1.0, 0.09),
            perceptual_roughness: 0.10,
            reflectance: 0.6,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            double_sided: true,
            ..default()
        });

        // Spawned in a straight line; the layout system fans them out and does
        // a little settle animation on startup.
        commands
            .spawn((
                Transform::from_xyz(index as f32 * SPACING, 0.0, 0.0),
                Visibility::default(),
                CaseItem {
                    index,
                    title,
                    art: art_material.clone(),
                },
            ))
            .with_children(|case_entity| {
                case_entity.spawn((
                    Mesh3d(case.shell.clone()),
                    MeshMaterial3d(plastic),
                    Transform::default(),
                ));
                case_entity.spawn((
                    Mesh3d(case.art.clone()),
                    MeshMaterial3d(art_material),
                    Transform::default(),
                ));
                case_entity.spawn((
                    Mesh3d(case.wrap.clone()),
                    MeshMaterial3d(film),
                    Transform::default(),
                ));
            });
    }

    // Soft ambient fill so unlit faces aren't pure black.
    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.70, 0.75, 0.90),
        brightness: 110.0,
    });

    // Key light, with cascades tightened for a small (case-sized) scene.
    commands.spawn((
        DirectionalLight {
            illuminance: 5_500.0,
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

    // A cool fill from the other side, so the plastic, the film and the moulded
    // grip relief all catch a highlight.
    commands.spawn((
        DirectionalLight {
            illuminance: 1_500.0,
            color: Color::srgb(0.85, 0.90, 1.0),
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(-5.0, 2.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    // A small light in front of the row, so the film and the moulded grip
    // relief catch a specular highlight.
    commands.spawn((
        PointLight {
            intensity: 18_000.0,
            radius: 0.5,
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(0.8, 1.1, 2.1),
    ));

    // Dark floor, so the cases cast visible contact shadows.
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(80.0, 26.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.08, 0.08, 0.10),
            perceptual_roughness: 0.9,
            ..default()
        })),
        Transform::from_xyz(0.0, -CASE_H * 0.5 - 0.002, -1.0),
    ));

    // Fixed camera: close enough to read the moulding, wide enough to show the
    // neighbouring spines.
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 0.10, 4.0).looking_at(Vec3::new(0.0, 0.0, -0.05), Vec3::Y),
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

        // Light up the sleeve of the selected case.
        if let Some(mat) = materials.get_mut(&case.art) {
            mat.emissive = if case.index == selection.index {
                LinearRgba::rgb(0.10, 0.11, 0.13)
            } else {
                LinearRgba::rgb(0.0, 0.0, 0.0)
            };
        }
    }
}

/// Keep the HUD in sync with the current selection.
fn update_hud(
    selection: Res<Selection>,
    cases: Query<&CaseItem>,
    mut hud: Query<&mut Text, With<Hud>>,
) {
    if !selection.is_changed() {
        return;
    }

    let Ok(mut text) = hud.get_single_mut() else {
        return;
    };

    let title = cases
        .iter()
        .find(|case| case.index == selection.index)
        .map_or("?", |case| case.title);

    text.0 = format!(
        "{title}\nGame {} / {}\nScroll:  \u{2190} / \u{2192}  or  A / D\nF3: debug overlay",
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

    /// Throwaway tree containing `<root>/assets/textures/gamecube/cover.png`.
    fn scratch_art_tree(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("rust-coverflow-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let art = root.join("assets").join("textures").join("gamecube");
        std::fs::create_dir_all(&art).expect("create scratch tree");
        std::fs::write(art.join("cover.png"), b"stand-in for the scan").expect("write marker");
        root
    }

    fn scratch_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rust-coverflow-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        dir
    }

    #[test]
    fn asset_root_is_found_beside_the_executable() {
        let root = scratch_art_tree("beside");
        assert_eq!(
            locate_asset_root(None, Some(&root), None, None).as_deref(),
            Some(root.as_path())
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn asset_root_is_found_by_walking_up_from_the_executable() {
        let root = scratch_art_tree("walk");
        // Mimics target/x86_64-pc-windows-gnu/release/rust-coverflow.exe, which
        // is how the exe is reached during development.
        let exe_dir = root
            .join("target")
            .join("x86_64-pc-windows-gnu")
            .join("release");
        std::fs::create_dir_all(&exe_dir).expect("create exe dir");

        assert_eq!(
            locate_asset_root(None, Some(&exe_dir), None, None).as_deref(),
            Some(root.as_path())
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_explicit_assets_path_wins() {
        let root = scratch_art_tree("override");
        let elsewhere = scratch_dir("override-elsewhere");

        // Passing either the root or the `assets` directory itself is accepted.
        for given in [root.clone(), root.join("assets")] {
            let normalised = as_asset_root(given);
            assert_eq!(
                locate_asset_root(Some(&normalised), Some(&elsewhere), None, None).as_deref(),
                Some(root.as_path())
            );
        }

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    #[test]
    fn a_directory_without_art_is_not_mistaken_for_the_root() {
        let bare = scratch_dir("bare");
        assert_eq!(locate_asset_root(None, Some(&bare), None, None), None);
        let _ = std::fs::remove_dir_all(&bare);
    }

    #[test]
    fn parses_the_command_line() {
        assert_eq!(Args::parse(Vec::<String>::new()), Args::default());
        assert_eq!(
            Args::parse(["--capture".to_string()]),
            Args {
                assets: None,
                capture: Some(4.0),
            }
        );
        assert_eq!(
            Args::parse(["--capture".to_string(), "2.5".to_string()]),
            Args {
                assets: None,
                capture: Some(2.5),
            }
        );
        // Unknown flags are ignored rather than fatal.
        assert_eq!(Args::parse(["--nonsense".to_string()]), Args::default());
    }

    #[test]
    fn parses_the_wrap_panel_boundaries() {
        let text = "# where the panels start\n0.474383 0.525617\n";
        assert_eq!(
            parse_wrap_uv(text),
            Some(WrapUv {
                spine_start: 0.474383,
                front_start: 0.525617,
            })
        );

        // Malformed or out-of-order data is rejected rather than trusted.
        assert_eq!(parse_wrap_uv(""), None);
        assert_eq!(parse_wrap_uv("0.6 0.4"), None);
        assert_eq!(parse_wrap_uv("not a number"), None);
    }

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
