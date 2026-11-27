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

use std::f32::consts::PI;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::bloom::Bloom;
use bevy::diagnostic::{
    DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin,
};
use bevy::ecs::entity::Entities;
use bevy::image::{ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::pbr::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::alpha::AlphaMode;
use bevy::render::camera::ClearColor;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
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

/// How many cases are laid out in the arc.
const CASE_COUNT: usize = GAMES.len();

/// Plausible metadata per game, for the subtitle line under the title. ASCII
/// only, because the default font has no bullet glyph.
const GAME_META: [&str; 12] = [
    "Real-Time Strategy | 1 Player | 2001",
    "Action Adventure | 1 Player | 2002",
    "First-Person Adventure | 1 Player | 2002",
    "Platformer | 1 Player | 2002",
    "Fighting | up to 4 Players | 2001",
    "Racing | up to 4 Players | 2003",
    "Action Adventure | 1 Player | 2001",
    "Life Simulation | 1 Player | 2002",
    "Action Adventure | 1 Player | 2002",
    "Racing | up to 4 Players | 2003",
    "RPG | 1 Player | 2004",
    "Survival Horror | 1 Player | 2005",
];

/// Angle between neighbouring cases along the arc, in radians.
const ARC_STEP: f32 = 0.30;
/// Radius of the arc the cases sit on.
const ARC_RADIUS: f32 = 4.6;
/// Beyond this angle cases stop fanning and simply recede into the distance, so
/// a long list never wraps around behind the camera.
const ARC_MAX_ANGLE: f32 = 1.15;
/// Extra depth per step once the fan has reached its limit.
const ARC_RECEDE: f32 = 1.6;
/// Scale falloff per step away from the selection.
const SCALE_FALLOFF: f32 = 0.045;
/// World Y of the mirror floor.
const FLOOR_Y: f32 = -CASE_H * 0.5 - 0.015;

/// The printed sleeve, laid flat as `back | spine | front`, relative to `assets/`.
const WRAP_ASSET: &str = "textures/gamecube/wrap.png";
/// The sidecar saying where each panel sits in the wrap, relative to `assets/`.
const WRAP_UV_ASSET: &str = "textures/gamecube/wrap.uv";

/// One case in the arc, or its reflection in the floor.
#[derive(Component)]
struct CaseItem {
    index: usize,
    title: &'static str,
    /// The sleeve material, lit up while this case is selected.
    art: Handle<StandardMaterial>,
    /// True for the mirrored copy that sits under the floor.
    reflection: bool,
}

/// Which case is currently centred / "selected".
#[derive(Resource, Default)]
struct Selection {
    index: usize,
}

/// The parts of the HUD that follow the selection.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum HudPart {
    /// The big game title.
    Title,
    /// Genre, players and year.
    Meta,
    /// "3 / 12" up in the corner.
    Counter,
}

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

fn trace_perf(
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
    // Deep space blue behind the glow, rather than the default grey.
    .insert_resource(ClearColor(Color::srgb(0.015, 0.02, 0.05)))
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
    mut images: ResMut<Assets<Image>>,
    asset_server: Res<AssetServer>,
    wrap_layout: Res<WrapLayout>,
) {
    // One set of meshes, shared by every case; only the materials differ. The
    // sleeve mesh needs to know where each panel sits in the wrap texture.
    let case = CaseMeshes::build(&mut meshes, wrap_layout.0);
    commands.insert_resource(case.clone());

    let wrap_texture = load_art(&asset_server, WRAP_ASSET);

    // One set of materials per case, shared with that case's floor reflection.
    // Everything is double sided because the mirrored copy has a negative Y
    // scale, which flips the winding order.
    let mut per_case = Vec::with_capacity(CASE_COUNT);
    for _ in 0..CASE_COUNT {
        let plastic = materials.add(StandardMaterial {
            base_color: Color::srgb(0.22, 0.23, 0.26),
            perceptual_roughness: 0.18,
            reflectance: 0.7,
            cull_mode: None,
            double_sided: true,
            ..default()
        });
        let art_material = materials.add(StandardMaterial {
            base_color_texture: Some(wrap_texture.clone()),
            perceptual_roughness: 0.42,
            reflectance: 0.55,
            cull_mode: None,
            double_sided: true,
            ..default()
        });
        // Thin, glossy film: enough sheen to read as shrink-wrap without hiding
        // the artwork underneath.
        let film = materials.add(StandardMaterial {
            base_color: Color::srgba(0.92, 0.95, 1.0, 0.09),
            perceptual_roughness: 0.08,
            reflectance: 0.7,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            double_sided: true,
            ..default()
        });

        per_case.push((plastic, art_material, film));
    }

    // Each case, and then its mirror image in the floor.
    for reflection in [false, true] {
        for (index, &title) in GAMES.iter().enumerate() {
            spawn_case(
                &mut commands,
                &case,
                per_case[index].clone(),
                index,
                title,
                reflection,
            );
        }
    }

    // Bluish ambient, so the unlit sides pick up the room's colour.
    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.42, 0.52, 0.90),
        brightness: 80.0,
    });

    // Key light, with cascades tightened for a case-sized scene.
    commands.spawn((
        DirectionalLight {
            illuminance: 5_000.0,
            color: Color::srgb(1.0, 0.97, 0.93),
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

    // A cool rim from behind, which is what makes the case edges glow.
    commands.spawn((
        DirectionalLight {
            illuminance: 3_400.0,
            color: Color::srgb(0.55, 0.70, 1.0),
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(-4.0, 5.0, -7.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    // A small light in front of the row, so the film and the moulded grip
    // relief catch a specular highlight.
    commands.spawn((
        PointLight {
            intensity: 16_000.0,
            radius: 0.5,
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(0.8, 1.1, 2.1),
    ));

    // Mirror floor. The cases are opaque so they draw first; this translucent
    // dark sheet then blends over their reflections.
    //
    // Alpha 0.42 rather than a guess: scripts/measure_concept.py reads the
    // reflection in concept-art/1.png as about 0.58 of the case's brightness,
    // so the sheet should let roughly that much through.
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(140.0, 70.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(0.03, 0.04, 0.09, 0.42),
            perceptual_roughness: 0.12,
            reflectance: 0.8,
            alpha_mode: AlphaMode::Blend,
            ..default()
        })),
        Transform::from_xyz(0.0, FLOOR_Y, -6.0),
    ));

    // Backdrop: a big sphere wearing a generated glow, so the cases sit in lit
    // empty space the way they do in the concept art.
    let backdrop = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(backdrop_texture(1024, 512))),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(48.0).mesh().uv(48, 32))),
        MeshMaterial3d(backdrop),
        NotShadowCaster,
        NotShadowReceiver,
        Transform::from_xyz(0.0, 2.0, -6.0),
    ));

    // Camera low and fairly close, with bloom to make the glow bleed.
    commands.spawn((
        Camera3d::default(),
        Camera {
            hdr: true,
            ..default()
        },
        Bloom::NATURAL,
        Transform::from_xyz(0.0, -0.10, 3.15).looking_at(Vec3::new(0.0, 0.05, -0.45), Vec3::Y),
    ));

    // ---------------- HUD, laid out after the concept art ----------------

    // Platform badge, top-left.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(22.0),
                left: Val::Px(26.0),
                padding: UiRect::all(Val::Px(14.0)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
            BorderRadius::all(Val::Px(18.0)),
            BackgroundColor(Color::srgba(0.06, 0.07, 0.16, 0.75)),
        ))
        .with_children(|badge| {
            badge.spawn((
                Text::new("NINTENDO"),
                TextFont {
                    font_size: 12.0,
                    ..default()
                },
                TextColor(Color::srgb(0.72, 0.78, 1.0)),
            ));
            badge.spawn((
                Text::new("GameCube"),
                TextFont {
                    font_size: 25.0,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });

    // Position in the library, top-right.
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: 20.0,
            ..default()
        },
        TextColor(Color::srgb(0.85, 0.88, 1.0)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(30.0),
            right: Val::Px(30.0),
            ..default()
        },
        HudPart::Counter,
    ));

    // Title card and the action row, along the bottom.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(24.0),
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|panel| {
            panel.spawn((
                Text::new(""),
                TextFont {
                    font_size: 40.0,
                    ..default()
                },
                TextColor(Color::WHITE),
                HudPart::Title,
            ));
            panel.spawn((
                Text::new(""),
                TextFont {
                    font_size: 17.0,
                    ..default()
                },
                TextColor(Color::srgb(0.70, 0.75, 0.95)),
                HudPart::Meta,
            ));

            // The pills are decoration for now - nothing here is wired up.
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(12.0),
                    margin: UiRect::top(Val::Px(16.0)),
                    ..default()
                })
                .with_children(|row| {
                    for (label, accent) in [
                        ("Play", true),
                        ("Details", false),
                        ("Settings", false),
                        ("Add to Favorites", false),
                    ] {
                        let fill = if accent {
                            Color::srgba(0.42, 0.36, 0.92, 0.95)
                        } else {
                            Color::srgba(0.10, 0.11, 0.20, 0.80)
                        };
                        row.spawn((
                            Node {
                                padding: UiRect::all(Val::Px(12.0)),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                ..default()
                            },
                            BorderRadius::all(Val::Px(20.0)),
                            BackgroundColor(fill),
                        ))
                        .with_children(|pill| {
                            pill.spawn((
                                Text::new(label),
                                TextFont {
                                    font_size: 18.0,
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });
                    }
                });
        });

    // Controls reminder, bottom-left.
    commands.spawn((
        Text::new("Arrows / A D   scroll        F3   debug"),
        TextFont {
            font_size: 15.0,
            ..default()
        },
        TextColor(Color::srgb(0.58, 0.62, 0.78)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(26.0),
            left: Val::Px(26.0),
            ..default()
        },
    ));

    // Debug overlay, tucked under the counter so F3 can hide it.
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: 15.0,
            ..default()
        },
        TextColor(Color::srgb(0.65, 1.0, 0.65)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(62.0),
            right: Val::Px(30.0),
            ..default()
        },
        DebugOverlay,
    ));
}

/// Spawn one case, or the mirrored copy of it that sits under the floor.
///
/// The two share meshes and materials; the copy is flipped in Y, which is why
/// the materials are double sided, and it neither casts nor receives shadows.
fn spawn_case(
    commands: &mut Commands,
    meshes: &CaseMeshes,
    (plastic, art, film): (
        Handle<StandardMaterial>,
        Handle<StandardMaterial>,
        Handle<StandardMaterial>,
    ),
    index: usize,
    title: &'static str,
    reflection: bool,
) {
    let layout = case_layout(index as f32);
    let (position, rotation, scale) = if reflection {
        reflect_in_floor(layout, FLOOR_Y)
    } else {
        layout
    };

    let children = [
        (meshes.shell.clone(), plastic),
        (meshes.art.clone(), art.clone()),
        (meshes.wrap.clone(), film),
    ];

    commands
        .spawn((
            Transform::from_translation(position)
                .with_rotation(rotation)
                .with_scale(scale),
            Visibility::default(),
            CaseItem {
                index,
                title,
                art,
                reflection,
            },
        ))
        .with_children(|case_entity| {
            for (mesh, material) in children {
                let mut mesh_entity = case_entity.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    Transform::default(),
                ));
                if reflection {
                    mesh_entity.insert((NotShadowCaster, NotShadowReceiver));
                }
            }
        });
}

/// A generated sky for the backdrop: a deep blue field with a soft band of light
/// above the horizon and a few long diagonal streaks, in the spirit of the
/// concept art. Kept in code so the repo needs no HDR environment asset.
fn backdrop_texture(width: u32, height: u32) -> Image {
    let mut data = vec![0u8; (width * height * 4) as usize];

    for y in 0..height {
        let v = y as f32 / (height - 1).max(1) as f32;
        for x in 0..width {
            let u = x as f32 / (width - 1).max(1) as f32;

            // A broad band of light just above the horizon the cases sit on.
            let band = (1.0 - (v - 0.42).abs() * 2.4).max(0.0).powi(2);

            // Long diagonal streaks, so it is not just a gradient.
            let a = ((u * 4.0 - v * 1.2) * PI).sin().abs();
            let b = ((u * 9.0 + v * 2.0) * PI * 0.5).sin().abs();
            let streak = (a * b).powf(6.0);

            let glow = band * 0.9 + streak * 0.8;
            let base = Vec3::new(0.02, 0.03, 0.08);
            let lit = Vec3::new(0.28, 0.34, 0.85);
            let colour = (base + lit * glow).clamp(Vec3::ZERO, Vec3::ONE);

            let index = ((y * width + x) * 4) as usize;
            data[index] = (colour.x * 255.0) as u8;
            data[index + 1] = (colour.y * 255.0) as u8;
            data[index + 2] = (colour.z * 255.0) as u8;
            data[index + 3] = 255;
        }
    }

    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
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
///
/// Cases sit on an arc around the viewer and turn to face it, so the row curves
/// away into the distance the way the concept art does. Past [`ARC_MAX_ANGLE`]
/// they stop turning and simply recede, which stops a long list from wrapping
/// round behind the camera.
///
/// Returns `(translation, rotation, scale)` and is pure, so the coverflow can be
/// validated by tests rather than by eye.
fn case_layout(offset: f32) -> (Vec3, Quat, Vec3) {
    let wanted = offset * ARC_STEP;
    let theta = wanted.clamp(-ARC_MAX_ANGLE, ARC_MAX_ANGLE);
    let over = (wanted.abs() - ARC_MAX_ANGLE).max(0.0);

    let translation = Vec3::new(
        ARC_RADIUS * theta.sin(),
        0.0,
        -ARC_RADIUS * (1.0 - theta.cos()) - over * ARC_RECEDE,
    );
    let rotation = Quat::from_rotation_y(-theta);
    let scale = Vec3::splat((1.0 - offset.abs() * SCALE_FALLOFF).max(0.55));

    (translation, rotation, scale)
}

/// The floor reflection of a case: same X and Z, dropped below the floor, with
/// the Y scale inverted so the geometry really is mirrored.
fn reflect_in_floor(
    (position, rotation, scale): (Vec3, Quat, Vec3),
    floor_y: f32,
) -> (Vec3, Quat, Vec3) {
    (
        Vec3::new(position.x, 2.0 * floor_y - position.y, position.z),
        rotation,
        Vec3::new(scale.x, -scale.y, scale.z),
    )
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
        let layout = case_layout(offset);
        let (target_pos, target_rot, target_scale) = if case.reflection {
            reflect_in_floor(layout, FLOOR_Y)
        } else {
            layout
        };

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
    mut parts: Query<(&mut Text, &HudPart)>,
) {
    if !selection.is_changed() {
        return;
    }

    // Reflections share their case's index, so pick the real one.
    let title = cases
        .iter()
        .find(|case| case.index == selection.index && !case.reflection)
        .map_or("?", |case| case.title);
    let meta = GAME_META.get(selection.index).copied().unwrap_or("");
    let counter = format!("{} / {CASE_COUNT}", selection.index + 1);

    for (mut text, part) in &mut parts {
        text.0 = match part {
            HudPart::Title => title.to_string(),
            HudPart::Meta => meta.to_string(),
            HudPart::Counter => counter.clone(),
        };
    }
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
    fn every_game_has_metadata() {
        assert_eq!(GAME_META.len(), GAMES.len());
        for meta in GAME_META {
            assert!(meta.is_ascii(), "the default font needs ASCII: {meta}");
        }
    }

    #[test]
    fn the_backdrop_is_the_requested_size() {
        let image = backdrop_texture(16, 8);
        assert_eq!(image.texture_descriptor.size.width, 16);
        assert_eq!(image.texture_descriptor.size.height, 8);
        // Four bytes per pixel, and nothing left transparent.
        assert_eq!(image.data.len(), 16 * 8 * 4);
        assert!(image.data.chunks_exact(4).all(|pixel| pixel[3] == 255));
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
    fn the_row_curves_away_symmetrically() {
        let (left_pos, left_rot, left_scale) = case_layout(-1.0);
        let (right_pos, right_rot, right_scale) = case_layout(1.0);

        // Mirrored in X, and both sit behind the selection.
        assert!((right_pos.x + left_pos.x).abs() < 1e-6);
        assert!((right_pos.z - left_pos.z).abs() < 1e-6);
        assert!(right_pos.x > 0.0, "the right neighbour sits to the right");
        assert!(right_pos.z < 0.0, "neighbours curve away from the viewer");

        // Turned to face the viewer along the arc.
        assert_eq!(right_rot, Quat::from_rotation_y(-ARC_STEP));
        assert_eq!(left_rot, Quat::from_rotation_y(ARC_STEP));

        assert_eq!(right_scale, left_scale);
        assert!((right_scale.x - (1.0 - SCALE_FALLOFF)).abs() < 1e-6);
    }

    #[test]
    fn the_fan_flattens_out_and_then_recedes() {
        // Both well past the limit, so the clamp is definitely in play.
        let at_limit = case_layout(4.5);
        let beyond = case_layout(7.5);

        // The turn stops at the limit...
        assert_eq!(at_limit.1, Quat::from_rotation_y(-ARC_MAX_ANGLE));
        assert_eq!(beyond.1, Quat::from_rotation_y(-ARC_MAX_ANGLE));

        // ...the sideways offset saturates...
        assert!((at_limit.0.x - beyond.0.x).abs() < 1e-5);

        // ...and everything past that just goes further back.
        assert!(beyond.0.z < at_limit.0.z - 1.0);

        // Wherever we are in a long list, we stay behind the selection (the
        // selected case itself sits at exactly z = 0) and in front of the camera.
        for offset in -6..=6 {
            let (pos, _, scale) = case_layout(offset as f32);
            assert!(pos.z <= 0.0, "offset {offset} wrapped forward: {pos:?}");
            assert!(pos.x.abs() < ARC_RADIUS);
            assert!(scale.x >= 0.55);
        }
    }

    #[test]
    fn a_reflection_lands_below_the_floor_and_is_mirrored() {
        let layout = case_layout(2.0);
        let (pos, rot, scale) = reflect_in_floor(layout, FLOOR_Y);

        // Same footprint, dropped to the far side of the floor.
        assert_eq!(pos.x, layout.0.x);
        assert_eq!(pos.z, layout.0.z);
        assert!((pos.y - (2.0 * FLOOR_Y - layout.0.y)).abs() < 1e-6);
        assert!(pos.y < FLOOR_Y, "the reflection must be under the floor");

        // Orientation matches; the geometry itself is flipped in Y.
        assert_eq!(rot, layout.1);
        assert_eq!(scale.x, layout.2.x);
        assert_eq!(scale.y, -layout.2.y);
        assert_eq!(scale.z, layout.2.z);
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
