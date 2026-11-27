//! rust-coverflow — prototype 3.
//!
//! A coverflow of twelve GameCube cases, with the case generated procedurally
//! (see [`gamecube`]): a square-cornered moulded plastic shell and a
//! **wrap-around printed sleeve** carrying the front, spine and back in a single
//! texture. Nothing else is modelled into the case and nothing sits on top of it.
//!
//! Controls: Left/Right arrows or A/D to scroll, hold the left mouse button and
//! drag to turn the selected case, F11 for fullscreen, F3 toggles the debug
//! overlay. The case opens on the middle of the library, so the frame starts with
//! cases either side of the selection the way the concept art shows them.
//!
//! Built and tested on Windows (`x86_64-pc-windows-gnu`); see `.cargo/config.toml`.

mod gamecube;

use std::f32::consts::PI;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::bloom::Bloom;
use bevy::core_pipeline::dof::DepthOfField;

use bevy::diagnostic::{
    DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin,
};
use bevy::ecs::entity::Entities;
use bevy::image::{ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::input::gamepad::{Gamepad, GamepadAxis, GamepadButton};
use bevy::pbr::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::alpha::AlphaMode;
use bevy::render::camera::{ClearColor, PerspectiveProjection, Projection};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::ui::widget::NodeImageMode;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode};

use gamecube::{CaseMeshes, WrapUv, CASE_H};

/// One entry in the GameCube library.
struct Game {
    /// Folder under `assets/textures/gamecube/` holding this game's sleeve.
    /// `scripts/fetch_test_art.sh` downloads the scan under the same name.
    slug: &'static str,
    title: &'static str,
    /// Genre, players and year, for the line under the title. ASCII only,
    /// because the default font has no bullet glyph.
    meta: &'static str,
}

/// The library: twelve American releases, each with its own scanned sleeve.
///
/// The titles follow the artwork rather than the other way round: these are the
/// ones whose flattened case scans are actually available, so the sleeve on the
/// case matches the title on screen.
const GAMES: [Game; 12] = [
    Game {
        slug: "star-fox-adventures",
        title: "Star Fox Adventures",
        meta: "Action Adventure | 1 Player | 2002",
    },
    Game {
        slug: "sonic-adventure-dx",
        title: "Sonic Adventure DX",
        meta: "Action Adventure | 1 Player | 2003",
    },
    Game {
        slug: "sonic-mega-collection",
        title: "Sonic Mega Collection",
        meta: "Compilation | up to 4 Players | 2002",
    },
    Game {
        slug: "donkey-konga-2",
        title: "Donkey Konga 2",
        meta: "Rhythm | up to 4 Players | 2004",
    },
    Game {
        slug: "spyro-a-heros-tail",
        title: "Spyro: A Hero's Tail",
        meta: "Platformer | 1 Player | 2004",
    },
    Game {
        slug: "second-sight",
        title: "Second Sight",
        meta: "Action Adventure | 1 Player | 2004",
    },
    Game {
        slug: "shrek-2",
        title: "Shrek 2",
        meta: "Action Adventure | up to 2 Players | 2004",
    },
    Game {
        slug: "beyblade-vforce",
        title: "Beyblade VForce",
        meta: "Fighting | up to 2 Players | 2003",
    },
    Game {
        slug: "nba-2k2",
        title: "NBA 2K2",
        meta: "Sports | up to 4 Players | 2002",
    },
    Game {
        slug: "fifa-soccer-2004",
        title: "FIFA Soccer 2004",
        meta: "Sports | up to 4 Players | 2003",
    },
    Game {
        slug: "tiger-woods-2003",
        title: "Tiger Woods PGA Tour 2003",
        meta: "Sports | up to 4 Players | 2002",
    },
    Game {
        slug: "nascar-thunder-2003",
        title: "NASCAR Thunder 2003",
        meta: "Racing | up to 2 Players | 2002",
    },
];

/// How many cases are laid out in the arc.
const CASE_COUNT: usize = GAMES.len();

/// Angle between neighbouring cases along the arc, in radians.
///
/// This is what sets how many cases fit on screen, and — because a case's size
/// in pixels and the spacing between cases both depend on the field of view
/// rather than on the window — the count then grows with the window's width on
/// its own, with no aspect arithmetic here.
///
/// Worked back from concept-art/1.png: its cases sit 0.18 and 0.29 of the frame
/// width either side of the selection, and these give 0.14 and 0.27, so the
/// whole row lands in the same places.
const ARC_STEP: f32 = 0.14;
/// Radius of the arc the cases sit on.
///
/// Nine metres, up from 4.6. The arc is what decides both how far the row
/// reaches and how fast it shrinks: a short radius curls the cases away and back
/// towards the middle, which piles them up against the selection — and, at 4.6,
/// put the first neighbour's inner edge 0.25 m from the middle of the selected
/// case, so turning that case drove its corner straight through it.
const ARC_RADIUS: f32 = 9.0;
/// Beyond this angle cases stop fanning and simply recede into the distance, so
/// a long list never wraps around behind the camera.
///
/// 69 degrees. Past a quarter turn a case is showing more edge than cover, and
/// past this limit the cases behind one another are hidden by it anyway, which
/// is what makes the visible count settle at eleven of the twelve.
const ARC_MAX_ANGLE: f32 = 1.2;
/// Extra depth per step once the fan has reached its limit.
const ARC_RECEDE: f32 = 0.6;

/// Vertical field of view of the camera, in radians. [`visible_cases`] needs it
/// to know how wide the window is in world terms.
const CAMERA_FOV: f32 = std::f32::consts::FRAC_PI_4;
/// Height of the camera above the floor.
///
/// Chosen so the bottoms of the cases — the floor line — land 58.7% of the way
/// down the frame, which is where they sit in concept-art/1.png.
const CAMERA_Y: f32 = -0.578;
/// The camera's Z. Its depth to the *selected* case is this minus
/// [`SELECT_FORWARD`], and that is the distance the case is sized against.
const CAMERA_Z: f32 = 5.82;
/// How far in front of the arc the selected case sits.
///
/// A turned case sweeps a circle of radius `sqrt((CASE_W / 2)^2 + (CASE_D / 2)^2)`
/// — 0.68 m — around its centre, and at 0.45 m forward that circle clears the
/// neighbours' front faces at every angle (swept in
/// `a_turned_case_never_cuts_into_its_neighbours`). At rest it also reads as the
/// selected case standing proud of the row, the way a coverflow selection does.
const SELECT_FORWARD: f32 = 0.45;
/// Scale falloff per step away from the selection.
const SCALE_FALLOFF: f32 = 0.045;
/// World Y of the mirror floor.
const FLOOR_Y: f32 = -CASE_H * 0.5 - 0.015;

/// Folder under `assets/` holding one directory per game's sleeve.
const SLEEVE_DIR: &str = "textures/gamecube";
/// The sleeve itself, laid flat as `back | spine | front`.
const SLEEVE_FILE: &str = "wrap.jpg";
/// The sidecar saying where each panel sits in that sleeve.
const SLEEVE_UV_FILE: &str = "wrap.uv";

/// The menu typeface, relative to `assets/`.
///
/// Poppins is a geometric sans whose circular letterforms sit closest to the
/// GameCube's rounded UI type of the free families that ship separate weights
/// (Quicksand is the nearest match in style, but only ships as a variable font,
/// which Bevy would render at one weight). Both files are SIL Open Font
/// License, so they live in the repository beside their licence text, and the
/// packaging script copies them out with the sleeves.
const FONT_REGULAR: &str = "fonts/Poppins-Regular.ttf";
const FONT_BOLD: &str = "fonts/Poppins-Bold.ttf";

/// Radians of turn per pixel of horizontal drag: half a turn takes about 420
/// pixels, roughly a third of the window.
const DRAG_YAW_PER_PIXEL: f32 = PI / 420.0;
/// Radians of tilt per pixel of vertical drag.
const DRAG_PITCH_PER_PIXEL: f32 = PI / 900.0;
/// How far a case may be tilted up or down, in radians.
const DRAG_PITCH_LIMIT: f32 = 0.9;

/// How quickly a case settles into place, in e-folds per second: the fraction of
/// the remaining distance covered each frame is `1 - e^(-rate * dt)`, so the
/// motion is identical at any frame rate.
const SETTLE_RATE: f32 = 10.0;
/// The same, while a case is being turned by hand. Faster than [`SETTLE_RATE`]
/// so the case does not trail the cursor, but still eased — snapping it exactly
/// onto every mouse delta made the turn feel notchy.
const DRAG_SETTLE_RATE: f32 = 20.0;

/// How far a stick must be pushed before it counts as a push at all.
const STICK_DEADZONE: f32 = 0.5;
/// Radians per second of turn **and** of tilt at full right-stick deflection.
///
/// One rate for both axes: turning the case and tipping it should feel the same,
/// and the tilt used to lag behind the turn because it had a lower rate of its
/// own. 60% up on the first pass, which felt sluggish for swinging a case round
/// to its back.
const STICK_RATE: f32 = 3.8;

/// Margin from the edge of the frame to the interface, on all four sides.
const HUD_MARGIN: f32 = 30.0;
/// Padding inside the platform badge.
const BADGE_PADDING: f32 = 14.0;
/// Where the first line of interface text starts, measured from the frame edge.
const HUD_TEXT_INSET: f32 = HUD_MARGIN + BADGE_PADDING;
/// Height of the scrim behind the title card.
const SCRIM_HEIGHT: f32 = 290.0;
/// How dark the scrim is at the bottom of the frame.
const SCRIM_DEPTH: f32 = 0.72;

/// The action row's fill at rest: dark, and translucent enough that the
/// backdrop still reads through it. Measured over the frame's own background it
/// is a 15% step rather than the 8% it used to be, which was invisible.
const PILL_REST: Srgba = Srgba::new(0.10, 0.12, 0.26, 0.75);
/// The primary action's fill. Darkened from (0.30, 0.42, 0.90): white on that
/// measured 4.46:1, two hundredths under the 4.5:1 that AA asks of 16 px text.
const PILL_ACCENT: Srgba = Srgba::new(0.24, 0.35, 0.80, 0.98);
/// What a pill's fill moves to while the pointer is over it.
const PILL_HOVER: Srgba = Srgba::new(0.24, 0.30, 0.50, 0.88);
/// What it moves to while it is being pressed, whatever its usual fill.
const PILL_PRESS: Srgba = Srgba::new(0.16, 0.24, 0.62, 1.0);
/// Label and icon colour on the dark pills.
const PILL_INK: Srgba = Srgba::new(0.86, 0.90, 0.99, 1.0);
/// Label and icon colour on the primary pill, and on anything being pressed.
const PILL_INK_STRONG: Srgba = Srgba::new(0.97, 0.98, 1.0, 1.0);
/// The focus ring, which is the only cue a gamepad player gets.
const PILL_RING: Srgba = Srgba::new(0.55, 0.72, 1.0, 0.95);

/// Asset-server path of one game's sleeve.
fn sleeve_asset(game: &Game) -> String {
    format!("{SLEEVE_DIR}/{}/{SLEEVE_FILE}", game.slug)
}

/// Filesystem path of one game's panel-boundary sidecar.
fn sleeve_uv_path(root: &Path, game: &Game) -> PathBuf {
    root.join("assets")
        .join(SLEEVE_DIR)
        .join(game.slug)
        .join(SLEEVE_UV_FILE)
}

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
#[derive(Resource)]
struct Selection {
    index: usize,
}

impl Default for Selection {
    fn default() -> Self {
        // The middle of the library, rather than the first game. It is what the
        // row is designed to look like — cases either side of the selection,
        // the way concept-art/1.png shows them — and the first thing anyone
        // sees should not be a half-empty row with everything piled up to the
        // right of the one case on offer.
        Self {
            index: CASE_COUNT / 2,
        }
    }
}

/// How far the selected case has been turned by hand. Holding the left mouse
/// button and dragging spins the case, so its spine and back can be read; the
/// turn stays put until a different case is selected.
#[derive(Resource, Default)]
struct CoverRotation {
    /// Turn about the case's vertical axis, in radians.
    yaw: f32,
    /// Tilt about its horizontal axis, in radians.
    pitch: f32,
    /// Whether the button was held on the previous frame.
    dragging: bool,
    /// Last cursor position seen, so movement can be turned into a delta.
    cursor: Vec2,
}

impl CoverRotation {
    /// Fold one frame of cursor movement in.
    fn drag_by(&mut self, delta: Vec2) {
        self.turn_by(
            delta.x * DRAG_YAW_PER_PIXEL,
            // Screen Y grows downwards, so dragging up gives a negative delta and
            // has to lean the case *back* (a negative tilt) — dragging up and
            // pushing the right stick up lean it the same way, which is how a
            // coverflow is expected to answer.
            delta.y * DRAG_PITCH_PER_PIXEL,
        );
    }

    /// Turn by an angle, whatever the input: a drag arrives as pixels, a stick
    /// as an angle per frame.
    fn turn_by(&mut self, yaw: f32, pitch: f32) {
        // Clamped to half a turn each way: enough to inspect any face, not
        // enough to spin the case past its own back and lose the front.
        self.yaw = (self.yaw + yaw).clamp(-PI, PI);
        self.pitch = (self.pitch + pitch).clamp(-DRAG_PITCH_LIMIT, DRAG_PITCH_LIMIT);
    }

    /// The rotation to add on top of the case's coverflow pose.
    fn rotation(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }

    fn reset(&mut self) {
        self.yaw = 0.0;
        self.pitch = 0.0;
    }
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

/// The colour a HUD text element fades towards.
///
/// Kept beside `TextColor` rather than read back out of it, so a fade can restore
/// the element's own ink instead of guessing at it.
#[derive(Component)]
struct HudInk(Color);

/// How far the title card has faded in since the selection last changed: 0 the
/// frame after a change, 1 once it has settled.
///
/// `update_hud` replaces the strings instantly, so without this the words arrive
/// in one frame while the cases take about a tenth of a second to glide — two
/// different kinds of motion in the same gesture. Fading the card in makes the
/// text arrive with the row instead of ahead of it.
#[derive(Resource)]
struct HudFade(f32);

impl Default for HudFade {
    fn default() -> Self {
        Self(1.0)
    }
}

/// How long the title card takes to fade in, in seconds.
const HUD_FADE_SECONDS: f32 = 0.16;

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

CONTROLS:
    Left / A, Right / D  Scroll through the library.
    D-pad / left stick   Scroll through the library, on a gamepad.
    Left mouse + drag    Turn the selected case: sideways to swing its spine and
                         back into view, up and down to tilt it. The turn is kept
                         until another case is selected.
    Right stick          Turn the selected case, the same way and to the same
                         limits as the drag.
    F3                   Toggle the debug overlay.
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

/// The file whose presence proves a directory really is the assets root: the
/// first game's sleeve.
fn artwork_marker(root: &Path) -> PathBuf {
    root.join("assets").join(sleeve_asset(&GAMES[0]))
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

/// Read one sleeve's panel boundaries, falling back to an even split so a
/// missing or malformed sidecar still renders something sensible.
fn load_wrap_uv(path: &Path) -> WrapUv {
    let parsed = std::fs::read_to_string(path)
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

/// Panel boundaries for every game, in library order, so the sleeve meshes can
/// be built before the app starts.
fn load_wrap_layout(root: Option<&Path>) -> Vec<WrapUv> {
    GAMES
        .iter()
        .map(|game| match root {
            Some(root) => load_wrap_uv(&sleeve_uv_path(root, game)),
            None => WrapUv::FALLBACK,
        })
        .collect()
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
            sleeve_asset(&GAMES[0])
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

/// Where each face of each case samples its sleeve, read from the games'
/// `wrap.uv` sidecars before the app starts. In library order.
#[derive(Resource)]
struct WrapLayout(Vec<WrapUv>);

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
    .init_resource::<CoverRotation>()
    .init_resource::<ActionRow>()
    .init_resource::<PointerOn>()
    .init_resource::<HudFade>()
    // Deep space blue behind the glow, rather than the default grey.
    .insert_resource(ClearColor(Color::srgb(0.015, 0.02, 0.05)))
    // Hidden to begin with: F3 is a development readout, not part of the
    // interface, and it should not be in the way of one.
    .insert_resource(DebugOverlayVisible(false))
    .insert_resource(WrapLayout(load_wrap_layout(asset_root.as_deref())))
    .add_systems(Startup, setup)
    .add_systems(
        Update,
        (
            scroll_input,
            // The row's focus has to be settled before the pad is read, so the
            // d-pad knows whether it is scrolling the library or moving between
            // the pills this frame.
            action_row_input,
            gamepad_input,
            toggle_fullscreen,
            // Both turn the selected case, and `layout_cases` has to see the
            // result in the same frame or the drag lags a frame behind.
            rotate_selected_case,
            layout_cases,
            update_hud,
            fade_hud,
            track_pointer,
            apply_action_row,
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

/// The icons on the action row.
///
/// Drawn from maths rather than loaded, so the pills need no image assets and
/// all four are guaranteed to share one frame and one visual weight. Each is
/// described inside a -1..1 square.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Icon {
    Play,
    Details,
    Settings,
    Favourite,
}

impl Icon {
    /// Whether the icon covers a point of its -1..1 square.
    fn contains(self, u: f32, v: f32) -> bool {
        match self {
            // A right-pointing triangle, centred on its own area.
            Icon::Play => in_polygon(u, v, &[(-0.52, -0.74), (0.72, 0.0), (-0.52, 0.74)]),
            Icon::Details => {
                // An info mark: a ring with a dot and a stem inside it. The dot
                // and the stem are deliberately fat: at 20 px on screen a 2.4 px
                // dot is a smudge, and these shapes have to survive that.
                let radius = (u * u + v * v).sqrt();
                let dot = u * u + (v + 0.36) * (v + 0.36) <= 0.028;
                let stem = u.abs() <= 0.14 && (-0.06..=0.46).contains(&v);
                (0.64..=0.88).contains(&radius) || dot || stem
            }
            Icon::Settings => {
                // A gear, four teeth rather than eight. Eight teeth around a
                // 20 px icon is four pixels per tooth and gap together, which
                // reads as a knobbly ring rather than a gear; four of them land
                // at about eight pixels each and survive the downscale.
                let radius = (u * u + v * v).sqrt();
                let tooth = (v.atan2(u) * 4.0).sin().abs() > 0.42;
                radius <= 0.40 || (tooth && (0.54..=0.88).contains(&radius))
            }
            // A five-pointed star.
            Icon::Favourite => in_polygon(u, v, &star_points(0.95, 0.42)),
        }
    }
}

/// The even-odd rule: a point is inside a polygon if a ray from it crosses the
/// outline an odd number of times. Used for the triangle and the star, whose
/// shapes are a list of corners rather than a distance from the middle.
fn in_polygon(u: f32, v: f32, corners: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut previous = corners[corners.len() - 1];
    for &corner in corners {
        let (x0, y0) = previous;
        let (x1, y1) = corner;
        if (y0 > v) != (y1 > v) && u < (x1 - x0) * (v - y0) / (y1 - y0) + x0 {
            inside = !inside;
        }
        previous = corner;
    }
    inside
}

/// The ten corners of a five-pointed star, point upwards.
fn star_points(outer: f32, inner: f32) -> [(f32, f32); 10] {
    let mut corners = [(0.0, 0.0); 10];
    for (corner_number, corner) in corners.iter_mut().enumerate() {
        let radius = if corner_number % 2 == 0 { outer } else { inner };
        let angle = -PI / 2.0 + corner_number as f32 * PI / 5.0;
        *corner = (radius * angle.cos(), radius * angle.sin());
    }
    corners
}

/// The action row, in order. The first is the primary action, which is the one
/// the concept art draws filled.
const ACTIONS: [(Icon, &str); 4] = [
    (Icon::Play, "Play"),
    (Icon::Details, "Details"),
    (Icon::Settings, "Settings"),
    (Icon::Favourite, "Add to Favorites"),
];

/// One of the action pills.
#[derive(Component, Clone, Copy)]
struct Pill {
    index: usize,
}

/// A pill's label. Carries the index so the row's state can be applied to it.
#[derive(Component)]
struct PillLabel(usize);

/// A pill's icon. Same.
#[derive(Component)]
struct PillIcon(usize);

/// Where the keyboard or gamepad is in the action row.
///
/// The pointer needs none of this — `Interaction` reports hover and press on
/// each pill by itself — but a player with a pad in their hands has no pointer
/// to move, and until this existed there was no way to reach the buttons at all.
#[derive(Resource, Default)]
struct ActionRow {
    /// Which pill the focus ring is on.
    focused: usize,
    /// Whether the keyboard or pad is in the row. While it is, the d-pad moves
    /// between pills instead of scrolling the library.
    engaged: bool,
    /// A pill pressed from the keyboard or pad, and how long the flash has left.
    flash: Option<(usize, f32)>,
}

/// Which pill the pointer is over, and which it is holding down.
#[derive(Resource, Default)]
struct PointerOn {
    hovered: Option<usize>,
    pressed: Option<usize>,
}

/// How long a press from the keyboard or pad flashes for, in seconds.
const PILL_FLASH: f32 = 0.14;

/// What a pill looks like in one state.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PillLook {
    fill: Srgba,
    ink: Srgba,
    ring: Srgba,
    ring_width: f32,
}

/// Resolve one pill's state into a fill, an ink colour and a focus ring.
///
/// Four states, in order of precedence: pressed, hovered, focused, at rest. The
/// ring is what carries "focus" for a player who has no pointer, and it doubles
/// as the hover cue — before this, a pill at rest was an 8% step away from the
/// frame behind it, which is to say invisible. Pure, so every state can be
/// checked without a running interface.
fn pill_look(primary: bool, hovered: bool, focused: bool, pressed: bool) -> PillLook {
    let (fill, ink) = if pressed {
        (PILL_PRESS, PILL_INK_STRONG)
    } else if hovered {
        (PILL_HOVER, PILL_INK_STRONG)
    } else if primary {
        (PILL_ACCENT, PILL_INK_STRONG)
    } else {
        (PILL_REST, PILL_INK)
    };

    let (ring, ring_width) = if pressed || focused {
        (PILL_RING, 2.0)
    } else if hovered {
        (PILL_RING.with_alpha(0.45), 1.0)
    } else {
        (PILL_RING.with_alpha(0.0), 0.0)
    };

    PillLook {
        fill,
        ink,
        ring,
        ring_width,
    }
}

/// The next pill in the row, wrapping at both ends. Pure, so the wrap can be
/// tested.
fn next_focus(current: usize, count: usize, backwards: bool) -> usize {
    if count == 0 {
        return 0;
    }
    if backwards {
        (current + count - 1) % count
    } else {
        (current + 1) % count
    }
}

/// A sampler that filters smoothly, for every texture drawn at one size and
/// shown at another.
///
/// Bevy's default sampler is *nearest*, which throws away the anti-aliasing
/// `icon_texture` pays for (four samples per pixel) and bands a gradient. The
/// sleeves already ask for linear filtering for the same reason.
fn smooth_sampler() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    })
}

/// A vertical scrim: transparent at the top, dark at the bottom.
///
/// It sits behind the title card, because the reflection of the selected case
/// runs straight through that block and text over artwork cannot be relied on to
/// stay legible: measured on the frame, the meta line fell to 1.99:1 against the
/// brightest part of the reflection and the 20 px counter would have gone the
/// same way on a brighter sleeve. A scrim fixes it for every sleeve at once,
/// where brightening the text would only fix this one.
fn scrim_texture(height: u32) -> Image {
    const WIDTH: u32 = 4;
    let mut data = vec![0u8; (WIDTH * height * 4) as usize];

    for y in 0..height {
        // Near-linear, and starting from nothing: a squared ramp left the meta
        // line — which sits over the brightest part of the reflection — at only
        // 9% coverage, which was no coverage at all. Starting from zero is also
        // what stops the scrim's top edge showing as a seam across the floor.
        let v = y as f32 / (height - 1).max(1) as f32;
        let alpha = (v.powf(1.2) * SCRIM_DEPTH * 255.0).round() as u8;
        for x in 0..WIDTH {
            let pixel = ((y * WIDTH + x) * 4) as usize;
            data[pixel] = 2;
            data[pixel + 1] = 3;
            data[pixel + 2] = 10;
            data[pixel + 3] = alpha;
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: WIDTH,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = smooth_sampler();
    image
}

/// One icon as a square white mask with an alpha channel.
///
/// Drawn at 32 px because that is what it is shown at, near enough: 64 px down
/// to 20 threw away most of the anti-aliasing, and a smooth sampler now carries
/// the rest.
fn icon_texture(icon: Icon) -> Image {
    const SIZE: u32 = 32;
    let mut data = vec![0u8; (SIZE * SIZE * 4) as usize];

    for y in 0..SIZE {
        for x in 0..SIZE {
            // Four samples per pixel: the shapes are drawn from maths, so this
            // is what keeps their edges from looking like staircases.
            let mut covered = 0.0f32;
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let u = (x as f32 + ox) / SIZE as f32 * 2.0 - 1.0;
                let v = (y as f32 + oy) / SIZE as f32 * 2.0 - 1.0;
                if icon.contains(u, v) {
                    covered += 0.25;
                }
            }
            let pixel = ((y * SIZE + x) * 4) as usize;
            data[pixel..pixel + 3].fill(255);
            data[pixel + 3] = (covered * 255.0).round() as u8;
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = smooth_sampler();
    image
}

/// Spawn the case row, lighting, a floor and the camera.
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    asset_server: Res<AssetServer>,
    windows: Query<&Window, With<PrimaryWindow>>,
    wrap_layout: Res<WrapLayout>,
) {
    // The shell and film meshes are shared by every case; the sleeve meshes are
    // one per game, because a sleeve's panel boundaries are baked into its UVs.
    let case = CaseMeshes::build(&mut meshes, &wrap_layout.0);
    commands.insert_resource(case.clone());

    // How much of the library this window can show. The fan is laid out in world
    // units, so the camera's field of view and the window's aspect decide, not
    // the layout — worth saying out loud, because it is what people expect to
    // change when they resize the window.
    if let Ok(window) = windows.get_single() {
        let aspect = window.width() / window.height().max(1.0);
        info!(
            "a {}x{} window shows {} of the {CASE_COUNT} cases around the selection (aspect {aspect:.2})",
            window.width(),
            window.height(),
            visible_cases(aspect)
        );
    }

    // One set of materials per case, shared with that case's floor reflection.
    // Everything is double sided because the mirrored copy has a negative Y
    // scale, which flips the winding order.
    let mut per_case = Vec::with_capacity(CASE_COUNT);
    for game in &GAMES {
        let plastic = materials.add(StandardMaterial {
            base_color: Color::srgb(0.22, 0.23, 0.26),
            perceptual_roughness: 0.18,
            reflectance: 0.7,
            cull_mode: None,
            double_sided: true,
            ..default()
        });
        // Every case carries its own scanned sleeve. Rendered as printed paper:
        // a low reflectance and a rough surface, so the specular does not lay a
        // veil of white over the artwork in the middle of the row. Both numbers
        // were pushed further after measuring the result: a white specular lobe
        // over saturated ink is a desaturating filter, and at 0.30 reflectance the
        // selected case was carrying half the chroma of its own scan.
        let art_material = materials.add(StandardMaterial {
            base_color_texture: Some(load_art(&asset_server, &sleeve_asset(game))),
            perceptual_roughness: 0.68,
            reflectance: 0.12,
            cull_mode: None,
            double_sided: true,
            ..default()
        });
        per_case.push((plastic, art_material));
    }

    // Each case, and then its mirror image in the floor.
    for reflection in [false, true] {
        for (index, game) in GAMES.iter().enumerate() {
            spawn_case(
                &mut commands,
                &case,
                per_case[index].clone(),
                index,
                game.title,
                reflection,
            );
        }
    }

    // Ambient, high and cool but almost neutral. It used to be a saturated blue
    // at (0.42, 0.52, 0.90), and ambient light multiplies the albedo, so a blue
    // that strong was strangling the artwork: measured against its own scan, the
    // selected case carried only 19% of the source's chroma and read as warm grey
    // where the scan is vivid orange. Chroma is the whole point of a printed
    // sleeve, so the tint is now a pale one — still cooler than white, so the
    // unlit sides pick up the room's colour, but no longer a filter over the art.
    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.78, 0.82, 0.94),
        brightness: 40.0,
    });

    // Key light, with cascades tightened for a case-sized scene. Nearly white:
    // this is what carries the artwork's colour and brightness.
    commands.spawn((
        DirectionalLight {
            illuminance: 4_800.0,
            color: Color::srgb(1.0, 0.98, 0.95),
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

    // A cool rim from behind, which is what makes the case edges glow. Pale
    // rather than saturated, for the same reason as the ambient.
    commands.spawn((
        DirectionalLight {
            illuminance: 3_000.0,
            color: Color::srgb(0.66, 0.78, 1.0),
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(-4.0, 5.0, -7.0).looking_at(Vec3::ZERO, Vec3::Y),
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

    // Camera low and fairly close, with bloom to make the glow bleed and a
    // shallow depth of field so the cases either side of the selection fall
    // slightly out of focus.
    //
    // The aperture looks absurd because the scene is metre-scale: a 1.9 m case
    // just over 5 m away on a 22.5 mm lens, where a physically sensible f-stop
    // puts the circle of confusion far below one pixel and shows nothing at all.
    // It is really just the strength knob. Measured against the same frame with
    // the effect switched off, 0.35 with the focus on the selected case leaves
    // that case exactly as sharp as before while costing the cases either side
    // 20-35% of their fine detail — the effect lands on the sides, not on the
    // selection. Raise the f-stop for less, lower it for more.
    //
    // `max_depth` reaches past the fan's limit rather than stopping at the row,
    // because the cases past it recede several metres further back.
    commands.spawn((
        Camera3d::default(),
        // Set explicitly, rather than relying on Camera3d's default being the
        // same value: `visible_cases` reads the constant to work out how many
        // cases the window can show, and the two must not drift apart.
        Projection::Perspective(PerspectiveProjection {
            fov: CAMERA_FOV,
            ..default()
        }),
        Camera {
            hdr: true,
            ..default()
        },
        Bloom::NATURAL,
        DepthOfField {
            // The selected case, which sits `SELECT_FORWARD` nearer than the arc.
            focal_distance: CAMERA_Z - SELECT_FORWARD,
            aperture_f_stops: 0.35,
            max_circle_of_confusion_diameter: 6.0,
            max_depth: 20.0,
            ..default()
        },
        // Level, looking straight down -Z. Level is what puts the floor line at
        // the height `CAMERA_Y` was solved for; tilting the camera would move it.
        Transform::from_xyz(0.0, CAMERA_Y, CAMERA_Z),
    ));

    // ---------------- HUD, laid out after the concept art ----------------

    // The menu typeface, loaded once and cloned into every text bundle below.
    let body = asset_server.load(FONT_REGULAR);
    let heading = asset_server.load(FONT_BOLD);

    // Platform badge, top-left. The panel sits on the interface's one margin,
    // so its text starts `HUD_TEXT_INSET` in — the same line as the counter on
    // the other side.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(HUD_MARGIN),
                left: Val::Px(HUD_MARGIN),
                padding: UiRect::all(Val::Px(BADGE_PADDING)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
            BorderRadius::all(Val::Px(18.0)),
            // Barely there. In the concept art the interface sits almost
            // directly on the backdrop: the badge's own pixels come out at about
            // (204, 213, 245) with no fill behind them to speak of.
            BackgroundColor(Color::srgba(0.05, 0.06, 0.14, 0.55)),
        ))
        .with_children(|badge| {
            badge.spawn((
                Text::new("NINTENDO"),
                TextFont {
                    font: body.clone(),
                    font_size: 12.0,
                    ..default()
                },
                TextColor(Color::srgb(0.74, 0.79, 0.94)),
            ));
            badge.spawn((
                Text::new("GameCube"),
                TextFont {
                    font: body.clone(),
                    font_size: 25.0,
                    ..default()
                },
                TextColor(Color::srgb(0.90, 0.93, 1.0)),
            ));
        });

    // Position in the library, top-right, on the badge's text line.
    commands.spawn((
        Text::new(""),
        TextFont {
            font: body.clone(),
            font_size: 20.0,
            ..default()
        },
        // Dimmer than the badge, the way it measures in the concept art
        // (about 178, 193, 227 against the badge's 204, 213, 245).
        TextColor(Color::srgb(0.70, 0.76, 0.89)),
        HudInk(Color::srgb(0.70, 0.76, 0.89)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(HUD_TEXT_INSET),
            right: Val::Px(HUD_MARGIN),
            ..default()
        },
        HudPart::Counter,
    ));

    // The scrim the title card sits on. Spawned before the card so it stays
    // behind it, and tall enough to cover the block plus the reflection that
    // runs through it.
    commands.spawn((
        ImageNode {
            image: images.add(scrim_texture(256)),
            image_mode: NodeImageMode::Stretch,
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(0.0),
            height: Val::Px(SCRIM_HEIGHT),
            ..default()
        },
    ));

    // Title card and the action row, along the bottom, on the scrim and on the
    // same margin as the rest of the interface.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(HUD_MARGIN),
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|panel| {
            panel.spawn((
                Text::new(""),
                TextFont {
                    font: heading.clone(),
                    // Measured off the concept art: its title occupies about
                    // 259x28 px of a 1280x720 frame.
                    font_size: 30.0,
                    ..default()
                },
                // A hair off white, so it sits in the concept art's blue cast.
                TextColor(Color::srgb(0.94, 0.96, 1.0)),
                HudInk(Color::srgb(0.94, 0.96, 1.0)),
                HudPart::Title,
            ));
            panel.spawn((
                Text::new(""),
                TextFont {
                    font: body.clone(),
                    font_size: 17.0,
                    ..default()
                },
                // The bottom of the interface is dimmer than the top in the
                // concept art, which reads as the selection leading the eye —
                // but not so dim that it disappears over artwork. This line sits
                // straight on top of the selected case's reflection, so it is
                // bright enough to clear AA even against that.
                TextColor(Color::srgb(0.78, 0.83, 0.97)),
                HudInk(Color::srgb(0.78, 0.83, 0.97)),
                HudPart::Meta,
            ));

            // The action row. Every pill is built to the same measurements — one
            // height, one width, one icon slot, one gap before the label — and the
            // icon and label are packed to the left, so the four icons line up at
            // an even spacing instead of drifting with the length of each label.
            // That is how concept-art/1.png lays them out: its icons sit 0.122 of
            // the frame width apart, evenly.
            //
            // They are real `Button`s now, so the pointer can report hover and
            // press through `Interaction`, and each carries an `Outline` for the
            // focus ring that a player without a pointer needs. The colours are
            // not set here: `apply_action_row` resolves them from the state every
            // frame, so there is one place that decides what a pill looks like.
            const PILL_WIDTH: f32 = 204.0;
            const PILL_HEIGHT: f32 = 48.0;
            const ICON_SIZE: f32 = 20.0;
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(12.0),
                    margin: UiRect::top(Val::Px(22.0)),
                    ..default()
                })
                .with_children(|row| {
                    for (index, (icon, label)) in ACTIONS.iter().enumerate() {
                        let look = pill_look(index == 0, false, false, false);
                        row.spawn((
                            Button,
                            Pill { index },
                            Interaction::default(),
                            Node {
                                width: Val::Px(PILL_WIDTH),
                                height: Val::Px(PILL_HEIGHT),
                                padding: UiRect::horizontal(Val::Px(18.0)),
                                column_gap: Val::Px(12.0),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::FlexStart,
                                ..default()
                            },
                            BorderRadius::all(Val::Px(PILL_HEIGHT * 0.5)),
                            BackgroundColor(look.fill.into()),
                            Outline {
                                width: Val::Px(look.ring_width),
                                offset: Val::Px(2.0),
                                color: look.ring.into(),
                            },
                        ))
                        .with_children(|pill| {
                            // The icon is a white mask tinted to the label's
                            // colour, so the pair reads as one piece of type.
                            pill.spawn((
                                ImageNode {
                                    image: images.add(icon_texture(*icon)),
                                    color: look.ink.into(),
                                    ..default()
                                },
                                Node {
                                    width: Val::Px(ICON_SIZE),
                                    height: Val::Px(ICON_SIZE),
                                    ..default()
                                },
                                PillIcon(index),
                            ));
                            pill.spawn((
                                Text::new(*label),
                                TextFont {
                                    font: body.clone(),
                                    font_size: 16.0,
                                    ..default()
                                },
                                TextColor(look.ink.into()),
                                PillLabel(index),
                            ));
                        });
                    }
                });
        });

    // Controls reminder. It used to sit in the bottom-left corner, on the same
    // lines as the action row, which at 1280 wide put 169 x 14 px of it straight
    // through the Play pill. It now sits on its own line above the row, at 12 px
    // rather than 15 — it is documentation, not interface, and it should not
    // compete with the pill labels it used to be one pixel off.
    commands.spawn((
        Text::new("Arrows / left stick  scroll     Drag / right stick  turn     F3  debug"),
        TextFont {
            font: body.clone(),
            font_size: 12.0,
            ..default()
        },
        TextColor(Color::srgb(0.80, 0.84, 0.95)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(96.0),
            left: Val::Px(HUD_MARGIN),
            ..default()
        },
    ));

    // Debug overlay, tucked under the counter so F3 can hide it.
    //
    // Setting no `font` at all selects the FiraMono that Bevy compiles in, which
    // is what a debug readout wants: the columns of numbers line up, the way the
    // padding in `format_debug_text` assumes they will.
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: 15.0,
            ..default()
        },
        TextColor(Color::srgb(0.65, 1.0, 0.65)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(HUD_TEXT_INSET + 32.0),
            right: Val::Px(HUD_MARGIN),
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
    (plastic, art): (Handle<StandardMaterial>, Handle<StandardMaterial>),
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
        // The sleeve is per game, because its panel boundaries are baked in.
        (meshes.art[index].clone(), art.clone()),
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
            let band = (1.0 - (v - 0.42).abs() * 2.0).max(0.0).powi(2);

            // Long diagonal streaks, so it is not just a gradient.
            let a = ((u * 4.0 - v * 1.2) * PI).sin().abs();
            let b = ((u * 9.0 + v * 2.0) * PI * 0.5).sin().abs();
            let streak = (a * b).powf(6.0);

            let glow = band * 1.0 + streak * 0.9;
            // Lifted from (0.02, 0.03, 0.08) and (0.28, 0.34, 0.85) with a wider
            // band: measured over the same region, the concept art's backdrop has
            // a median luminance of 52 where this had 24, so the cases were
            // floating in a room half as lit as the one they were drawn in.
            let base = Vec3::new(0.05, 0.07, 0.16);
            let lit = Vec3::new(0.34, 0.42, 0.95);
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

/// F11 toggles borderless fullscreen.
///
/// Borderless rather than exclusive: it is instant, it does not change display
/// mode, and the window can be sized back exactly. The windowed size is
/// remembered on the way out, because leaving fullscreen otherwise leaves the
/// window the size of the monitor.
fn toggle_fullscreen(
    keys: Res<ButtonInput<KeyCode>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut windowed_size: Local<Option<Vec2>>,
) {
    if !keys.just_pressed(KeyCode::F11) {
        return;
    }
    let Ok(mut window) = windows.get_single_mut() else {
        return;
    };

    match window.mode {
        WindowMode::Windowed => {
            *windowed_size = Some(window.resolution.size());
            window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);
        }
        _ => {
            window.mode = WindowMode::Windowed;
            if let Some(size) = *windowed_size {
                window.resolution.set(size.x, size.y);
            }
        }
    }
}

/// Gamepad input: the d-pad and left stick scroll the library, the right stick
/// turns the selected case.
///
/// The first connected pad wins — merging two players into one coverflow has no
/// sensible meaning.
fn gamepad_input(
    time: Res<Time>,
    gamepads: Query<&Gamepad>,
    row: Res<ActionRow>,
    mut selection: ResMut<Selection>,
    mut cover: ResMut<CoverRotation>,
    mut pushed: Local<i32>,
) {
    let Some(pad) = gamepads.iter().next() else {
        return;
    };

    // One step per push, like the arrow keys, rather than a repeat: the stick
    // has to come back through the deadzone before it steps again.
    let direction = stick_direction(
        pad.get(GamepadAxis::LeftStickX).unwrap_or(0.0),
        STICK_DEADZONE,
    );
    let mut step = 0;
    if direction != 0 && direction != *pushed {
        step += direction;
    }
    *pushed = direction;

    // The d-pad scrolls the library, unless the action row has the focus — then
    // left and right move between the pills instead, so one control does not do
    // two things at once. The left stick always scrolls.
    if !row.engaged {
        if pad.just_pressed(GamepadButton::DPadRight) {
            step += 1;
        }
        if pad.just_pressed(GamepadButton::DPadLeft) {
            step -= 1;
        }
    }
    if step != 0 {
        selection.index = stepped_index(selection.index, step, CASE_COUNT);
    }

    // The right stick turns the case continuously, in radians per second.
    let (yaw, pitch) = stick_turn(
        pad.get(GamepadAxis::RightStickX).unwrap_or(0.0),
        pad.get(GamepadAxis::RightStickY).unwrap_or(0.0),
        time.delta_secs(),
    );
    cover.turn_by(yaw, pitch);
}

/// A stick axis with its centre slop removed.
///
/// The leftover travel is rescaled, so the response still starts from zero:
/// without that the case would jump into motion the moment the stick left the
/// deadzone.
fn stick_axis(value: f32, deadzone: f32) -> f32 {
    let magnitude = value.abs();
    if magnitude <= deadzone || deadzone >= 1.0 {
        0.0
    } else {
        (magnitude - deadzone) / (1.0 - deadzone) * value.signum()
    }
}

/// How far the right stick asks the selected case to turn this frame, in
/// radians.
///
/// Y is negated so that pushing the stick up leans the case back, which is what
/// dragging up does too. Pure, so both the direction and the deadzone can be
/// tested without a gamepad to hand.
fn stick_turn(x: f32, y: f32, dt: f32) -> (f32, f32) {
    (
        stick_axis(x, STICK_DEADZONE) * STICK_RATE * dt,
        -stick_axis(y, STICK_DEADZONE) * STICK_RATE * dt,
    )
}

/// Which way a stick is being pushed once it is past the deadzone: -1, 0 or 1.
/// Pure, so the deadzone can be tested without a gamepad to hand.
fn stick_direction(value: f32, deadzone: f32) -> i32 {
    let pushed = stick_axis(value, deadzone);
    if pushed > 0.0 {
        1
    } else if pushed < 0.0 {
        -1
    } else {
        0
    }
}

/// Frame-rate independent factor for easing towards a target.
///
/// Exponential decay composes: easing by `f(rate, dt / 2)` twice lands exactly
/// where easing by `f(rate, dt)` once does, so an animation looks the same at
/// 30, 60 or 240 fps. Pure, so the property can be tested.
fn smoothing_factor(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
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
/// The selection itself is pulled [`SELECT_FORWARD`] towards the viewer, out of
/// the arc: a case turned by hand sweeps a circle wider than the space between
/// neighbours, and at the arc's own depth its corners would pass through them.
///
/// Returns `(translation, rotation, scale)` and is pure, so the coverflow can be
/// validated by tests rather than by eye.
fn case_layout(offset: f32) -> (Vec3, Quat, Vec3) {
    let wanted = offset * ARC_STEP;
    let theta = wanted.clamp(-ARC_MAX_ANGLE, ARC_MAX_ANGLE);
    let over = (wanted.abs() - ARC_MAX_ANGLE).max(0.0);

    // Only the selection comes forward; everything else holds the arc, so the
    // row keeps its shape as the selection moves along it.
    let forward = if offset == 0.0 { SELECT_FORWARD } else { 0.0 };

    let translation = Vec3::new(
        ARC_RADIUS * theta.sin(),
        0.0,
        -ARC_RADIUS * (1.0 - theta.cos()) - over * ARC_RECEDE + forward,
    );
    let rotation = Quat::from_rotation_y(-theta);
    let scale = Vec3::splat((1.0 - offset.abs() * SCALE_FALLOFF).max(0.55));

    (translation, rotation, scale)
}

/// The floor reflection of a case: same X and Z, dropped below the floor, with
/// the Y scale inverted so the geometry really is mirrored.
///
/// Mirroring also has to be applied to the orientation. Seen in the floor, a
/// case turned away from the viewer turns *towards* them instead, and a case
/// tilted back tilts forward: in the rotation's Y-X-Z angles that leaves the
/// yaw alone and negates the tilt and roll.
fn reflect_in_floor(
    (position, rotation, scale): (Vec3, Quat, Vec3),
    floor_y: f32,
) -> (Vec3, Quat, Vec3) {
    let (yaw, pitch, roll) = rotation.to_euler(EulerRot::YXZ);
    (
        Vec3::new(position.x, 2.0 * floor_y - position.y, position.z),
        Quat::from_euler(EulerRot::YXZ, yaw, -pitch, -roll),
        Vec3::new(scale.x, -scale.y, scale.z),
    )
}

/// Hold the left mouse button and drag to turn the selected case: sideways to
/// swing its spine and back into view, up and down to tilt it. The turn stays
/// put afterwards, and is dropped when a different case is selected.
fn rotate_selected_case(
    buttons: Res<ButtonInput<MouseButton>>,
    mut motion: EventReader<CursorMoved>,
    selection: Res<Selection>,
    mut cover: ResMut<CoverRotation>,
) {
    // Selecting another case puts the cover back the way it was.
    if selection.is_changed() {
        cover.reset();
    }

    // Follow the cursor every frame, dragging or not, so the first frame of a
    // drag measures movement from where the cursor actually is.
    let mut delta = Vec2::ZERO;
    for event in motion.read() {
        delta += event.position - cover.cursor;
        cover.cursor = event.position;
    }

    cover.dragging = buttons.pressed(MouseButton::Left);
    if cover.dragging && delta != Vec2::ZERO {
        cover.drag_by(delta);
    }
}

/// How many of the library land inside a window of the given aspect ratio,
/// counting outwards from the selection.
///
/// A case's size in pixels and the spacing between cases both come from the
/// camera's field of view rather than from the window, so widening the window
/// reveals more of the same fan at the same sizes — which is what "as many games
/// as fit on screen" means.
///
/// The walk stops at the first neighbour that is off the edge of the window, or
/// at the fan's own limit, whichever comes first. The limit matters: past
/// [`ARC_MAX_ANGLE`] cases stop moving outwards and only recede, so they sit
/// directly behind the case in front of them and are not separately visible.
/// Counting stops there rather than counting them twice.
///
/// This is pure, so the arrangement is pinned down by tests rather than by
/// looking: 11 of the 12 show in a 16:9 window, which is what concept-art/1.png
/// shows, and 7 in a 4:3 one.
fn visible_cases(aspect: f32) -> usize {
    // Bevy's camera takes a *vertical* fov, so the horizontal half-extent at
    // depth `d` is tan(fov / 2) * aspect * d.
    let half_width_per_depth = (CAMERA_FOV * 0.5).tan() * aspect;
    let spread_until = (ARC_MAX_ANGLE / ARC_STEP).floor() as usize;

    let mut steps_each_side = 0;
    for step in 1..=spread_until {
        let (position, _, _) = case_layout(step as f32);
        let depth = CAMERA_Z - position.z;
        if position.x.abs() > half_width_per_depth * depth {
            break;
        }
        steps_each_side = step;
    }

    (1 + 2 * steps_each_side).min(CASE_COUNT)
}

/// Animate every case towards its fanned-out coverflow position.
fn layout_cases(
    time: Res<Time>,
    selection: Res<Selection>,
    cover: Res<CoverRotation>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut query: Query<(&CaseItem, &mut Transform)>,
) {
    for (case, mut transform) in &mut query {
        let chosen = case.index == selection.index;
        let offset = case.index as f32 - selection.index as f32;
        let (position, mut rotation, scale) = case_layout(offset);

        // The selected case carries the hand-turned rotation on top of its
        // coverflow pose; its reflection mirrors that like any other.
        if chosen {
            rotation = cover.rotation() * rotation;
        }
        let (target_pos, target_rot, target_scale) = if case.reflection {
            reflect_in_floor((position, rotation, scale), FLOOR_Y)
        } else {
            (position, rotation, scale)
        };

        // A case being turned by hand still eases, just faster: this is what
        // keeps the turn smooth instead of tracking every mouse delta exactly.
        let rate = if chosen && cover.dragging {
            DRAG_SETTLE_RATE
        } else {
            SETTLE_RATE
        };
        let t = smoothing_factor(rate, time.delta_secs());

        transform.translation = transform.translation.lerp(target_pos, t);
        transform.rotation = transform.rotation.slerp(target_rot, t);
        transform.scale = transform.scale.lerp(target_scale, t);

        // Light up the sleeve of the selected case, gently. This adds flat
        // brightness to the artwork in a nearly neutral colour, which is also a
        // desaturating filter over it, so the lift is small and now carries only
        // the difference in brightness between the selection and its neighbours —
        // they are dimmer because they are further away, not because they are
        // painted differently.
        if let Some(mat) = materials.get_mut(&case.art) {
            mat.emissive = if chosen {
                LinearRgba::rgb(0.022, 0.024, 0.028)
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
    mut fade: ResMut<HudFade>,
    mut parts: Query<(&mut Text, &HudPart)>,
) {
    if !selection.is_changed() {
        return;
    }

    // Start the card's fade from nothing, so the new words arrive with the row
    // instead of snapping in ahead of it.
    fade.0 = 0.0;

    // Reflections share their case's index, so pick the real one.
    let title = cases
        .iter()
        .find(|case| case.index == selection.index && !case.reflection)
        .map_or("?", |case| case.title);
    let meta = GAMES.get(selection.index).map_or("", |game| game.meta);
    let counter = format!("{} / {CASE_COUNT}", selection.index + 1);

    for (mut text, part) in &mut parts {
        text.0 = match part {
            HudPart::Title => title.to_string(),
            HudPart::Meta => meta.to_string(),
            HudPart::Counter => counter.clone(),
        };
    }
}

/// Track what the pointer is doing over the action row.
///
/// `Interaction` lives on the pills themselves, but their appearance is resolved
/// in one place, so this funnels it into a resource. `bevy_ui`'s picking backend
/// keeps `Interaction` up to date for every `Button`; nothing else here needs to
/// know the pointer exists.
fn track_pointer(interactions: Query<(&Pill, &Interaction)>, mut pointer: ResMut<PointerOn>) {
    pointer.hovered = None;
    pointer.pressed = None;
    for (pill, interaction) in &interactions {
        match interaction {
            Interaction::Hovered => pointer.hovered = Some(pill.index),
            Interaction::Pressed => {
                pointer.hovered = Some(pill.index);
                pointer.pressed = Some(pill.index);
            }
            Interaction::None => {}
        }
    }
}

/// Keyboard and gamepad navigation of the action row.
///
/// Tab and Shift+Tab move between the pills and engage the row; Enter, Space or
/// the pad's bottom button presses the focused one, which flashes its press
/// colour. The row is decoration — nothing is wired to it yet — so a flash is the
/// honest amount of feedback to give rather than pretending something happened.
///
/// On a pad the d-pad moves the focus while the row is engaged and scrolls the
/// library while it is not, so one control does both without a modifier key. The
/// left stick always scrolls.
fn action_row_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut row: ResMut<ActionRow>,
) {
    // Count the flash down first, so a press from the previous frame is cleared.
    if let Some((_, left)) = &mut row.flash {
        *left -= time.delta_secs();
    }

    let mut steps: i32 = 0;
    if keys.just_pressed(KeyCode::Tab) {
        row.engaged = true;
        let backwards = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        steps += if backwards { -1 } else { 1 };
    }
    let mut press = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);

    if let Some(pad) = gamepads.iter().next() {
        if pad.just_pressed(GamepadButton::DPadDown) {
            row.engaged = true;
        }
        if pad.just_pressed(GamepadButton::DPadUp) {
            row.engaged = false;
        }
        if row.engaged {
            if pad.just_pressed(GamepadButton::DPadRight) {
                steps += 1;
            }
            if pad.just_pressed(GamepadButton::DPadLeft) {
                steps -= 1;
            }
            press |= pad.just_pressed(GamepadButton::South);
        }
    }

    for _ in 0..steps.unsigned_abs() {
        row.focused = next_focus(row.focused, ACTIONS.len(), steps < 0);
    }
    if press {
        row.flash = Some((row.focused, PILL_FLASH));
    }
}

/// Paint the action row from its state.
///
/// One system owns what a pill looks like, so the four of them cannot drift apart,
/// and the pointer and the pad are resolved through the same function.
fn apply_action_row(
    row: Res<ActionRow>,
    pointer: Res<PointerOn>,
    mut pills: Query<(&Pill, &mut BackgroundColor, &mut Outline)>,
    mut labels: Query<(&PillLabel, &mut TextColor)>,
    mut icons: Query<(&PillIcon, &mut ImageNode)>,
) {
    let look = |index: usize| -> PillLook {
        let pressed = pointer.pressed == Some(index)
            || row
                .flash
                .is_some_and(|(flash, left)| flash == index && left > 0.0);
        let hovered = pointer.hovered == Some(index);
        let focused = row.engaged && row.focused == index;
        pill_look(index == 0, hovered, focused, pressed)
    };

    for (pill, mut fill, mut outline) in &mut pills {
        let look = look(pill.index);
        fill.0 = look.fill.into();
        outline.width = Val::Px(look.ring_width);
        outline.color = look.ring.into();
    }
    for (label, mut text) in &mut labels {
        text.0 = look(label.0).ink.into();
    }
    for (icon, mut image) in &mut icons {
        image.color = look(icon.0).ink.into();
    }
}

/// Fade the title card in after the selection changes.
fn fade_hud(
    time: Res<Time>,
    mut fade: ResMut<HudFade>,
    mut texts: Query<(&HudInk, &mut TextColor), With<HudPart>>,
) {
    fade.0 = (fade.0 + time.delta_secs() / HUD_FADE_SECONDS).min(1.0);
    for (ink, mut colour) in &mut texts {
        colour.0 = ink.0.with_alpha(fade.0);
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
    // Only the layout tests need the case's dimensions: everything else in the
    // binary works through `CaseMeshes`.
    use crate::gamecube::{CASE_D, CASE_W};

    /// Throwaway tree containing the marker file that proves a directory is the
    /// assets root: `<root>/assets/textures/gamecube/<first game>/wrap.jpg`.
    ///
    /// Built through `artwork_marker` itself, so the fixture cannot drift out of
    /// step with what the lookup actually probes for.
    fn scratch_art_tree(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("rust-coverflow-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let sleeve = artwork_marker(&root);
        std::fs::create_dir_all(sleeve.parent().expect("sleeve folder"))
            .expect("create scratch tree");
        std::fs::write(&sleeve, b"stand-in for the scan").expect("write marker");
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
    fn every_game_has_a_title_metadata_and_its_own_sleeve() {
        let mut slugs = std::collections::HashSet::new();
        for game in &GAMES {
            assert!(!game.title.is_empty(), "a case with no title");
            assert!(
                game.meta.is_ascii(),
                "the default font needs ASCII: {}",
                game.meta
            );
            assert!(!game.slug.is_empty(), "{} has no sleeve folder", game.title);
            assert!(
                slugs.insert(game.slug),
                "two games would share the sleeve folder {}",
                game.slug
            );
        }
        assert_eq!(slugs.len(), CASE_COUNT, "every case needs its own sleeve");
    }

    #[test]
    fn a_sleeve_is_loaded_from_the_games_own_folder() {
        assert_eq!(
            sleeve_asset(&GAMES[0]),
            "textures/gamecube/star-fox-adventures/wrap.jpg"
        );
        assert!(sleeve_uv_path(Path::new("/tmp/root"), &GAMES[3])
            .ends_with("assets/textures/gamecube/donkey-konga-2/wrap.uv"));
    }

    #[test]
    fn dragging_turns_the_case_and_stops_at_a_half_turn() {
        let mut cover = CoverRotation::default();

        // Half a turn is 210 pixels of travel, and dragging up leans the case
        // back — negative, now that the vertical drag is no longer inverted.
        cover.drag_by(Vec2::new(210.0, 0.0));
        assert!((cover.yaw - PI / 2.0).abs() < 1e-5, "got {}", cover.yaw);
        cover.drag_by(Vec2::new(0.0, -300.0));
        assert_eq!(cover.pitch, -DRAG_PITCH_LIMIT);

        // Both axes are clamped, so a wild drag cannot spin the case endlessly
        // past its own back.
        cover.drag_by(Vec2::new(10_000.0, 10_000.0));
        assert_eq!(cover.yaw, PI);
        assert_eq!(cover.pitch, DRAG_PITCH_LIMIT);

        cover.reset();
        assert_eq!((cover.yaw, cover.pitch), (0.0, 0.0));
    }

    #[test]
    fn a_stick_ignores_its_centre_slop_and_scales_what_is_left() {
        // Inside the deadzone is nothing at all, on either side.
        for value in [0.0, 0.2, -0.49, STICK_DEADZONE, -STICK_DEADZONE] {
            assert_eq!(stick_axis(value, STICK_DEADZONE), 0.0, "at {value}");
        }

        // Past it the response starts from zero and only reaches full at the
        // stop, so nothing jumps the moment the stick leaves the deadzone.
        assert!(stick_axis(0.51, STICK_DEADZONE) < 0.05);
        assert!(stick_axis(1.0, STICK_DEADZONE) > 0.99);
        assert!(stick_axis(-1.0, STICK_DEADZONE) < -0.99);

        // A degenerate deadzone cannot divide by zero, or pass anything on.
        assert_eq!(stick_axis(1.0, 1.0), 0.0);
    }

    #[test]
    fn a_stick_only_counts_as_a_push_past_the_deadzone() {
        assert_eq!(stick_direction(0.0, STICK_DEADZONE), 0);
        assert_eq!(stick_direction(0.4, STICK_DEADZONE), 0);
        assert_eq!(stick_direction(-0.4, STICK_DEADZONE), 0);
        assert_eq!(stick_direction(0.9, STICK_DEADZONE), 1);
        assert_eq!(stick_direction(-0.9, STICK_DEADZONE), -1);
    }

    #[test]
    fn dragging_up_leans_the_case_back() {
        // Screen Y grows downwards, so an upward drag arrives as a negative Y
        // delta and must still lean the case back — the top away from the
        // viewer, which is a negative tilt about the case's own X axis.
        let mut cover = CoverRotation::default();
        cover.drag_by(Vec2::new(0.0, -40.0));
        assert!(cover.pitch < 0.0, "dragging up gave pitch {}", cover.pitch);

        // Dragging down leans it the other way.
        let mut cover = CoverRotation::default();
        cover.drag_by(Vec2::new(0.0, 40.0));
        assert!(
            cover.pitch > 0.0,
            "dragging down gave pitch {}",
            cover.pitch
        );

        // The stick and the mouse agree, so switching between them mid-turn does
        // not flip the case over.
        let (_, stick_pitch) = stick_turn(0.0, 1.0, 0.1);
        assert!(stick_pitch < 0.0, "pushing the stick up gave {stick_pitch}");

        // Sideways is unaffected: dragging right still turns the case's right
        // edge away from the viewer.
        let mut cover = CoverRotation::default();
        cover.drag_by(Vec2::new(40.0, 0.0));
        assert!(cover.yaw > 0.0, "dragging right gave yaw {}", cover.yaw);
    }

    #[test]
    fn the_right_stick_turns_the_case_and_leans_it_back() {
        // A full push held for a second turns it by the whole rate.
        let (yaw, pitch) = stick_turn(1.0, 1.0, 1.0);
        assert!((yaw - STICK_RATE).abs() < 1e-5, "got {yaw}");
        // Up on the stick leans the case back, so the tilt comes out negative —
        // the same way dragging up does.
        assert!((pitch + STICK_RATE).abs() < 1e-5, "got {pitch}");
        // And the two axes run at the same speed, so a diagonal push feels
        // even rather than turning faster than it tips.
        assert!((yaw.abs() - pitch.abs()).abs() < 1e-6, "axes should match");

        // A light touch is ignored entirely.
        assert_eq!(stick_turn(0.2, -0.2, 1.0), (0.0, 0.0));

        // And what it asks for stops at the same limits the mouse uses.
        let mut cover = CoverRotation::default();
        let (yaw, pitch) = stick_turn(1.0, 1.0, 100.0);
        cover.turn_by(yaw, pitch);
        assert_eq!(cover.yaw, PI);
        assert_eq!(cover.pitch, -DRAG_PITCH_LIMIT);
    }

    #[test]
    fn the_fan_fills_a_wide_window_and_shows_less_in_a_narrow_one() {
        // A case's size in pixels and the spacing between cases both come from
        // the field of view rather than from the window, so widening the window
        // reveals more of the same fan, at the same sizes.
        let narrow = visible_cases(4.0 / 3.0);
        let wide = visible_cases(16.0 / 9.0);
        assert!(narrow < wide, "4:3 showed {narrow}, 16:9 showed {wide}");

        // Eleven of the twelve in a 16:9 window: that is what concept-art/1.png
        // shows — the selection, five cases either side, the last of them a
        // sliver at the edge of the frame — and it is the number this layout was
        // tuned for.
        assert_eq!(wide, 11, "16:9 showed {wide} of {CASE_COUNT}");
        assert_eq!(narrow, 5, "4:3 showed {narrow} of {CASE_COUNT}");

        // The count stops at the fan's limit rather than at the window's edge, so
        // the limit has to fall inside the library: cases past it only recede and
        // are hidden behind their neighbours, and counting them again would
        // report more cases than a 16:9 window can actually show.
        let spread_until = (ARC_MAX_ANGLE / ARC_STEP).floor() as usize;
        assert!(
            spread_until < CASE_COUNT,
            "the fan spreads all {CASE_COUNT} cases out, so the limit never bites"
        );
        assert!(spread_until >= 5, "the fan stops spreading too early");
    }

    #[test]
    fn the_same_time_settles_the_same_amount_at_any_frame_rate() {
        let dt = 0.02;
        let once = smoothing_factor(SETTLE_RATE, dt);
        // Two half-length frames land exactly where one whole frame does: that
        // is what makes the motion frame-rate independent.
        let twice = 1.0 - (1.0 - smoothing_factor(SETTLE_RATE, dt / 2.0)).powi(2);
        assert!((once - twice).abs() < 1e-6, "{once} vs {twice}");

        // A zero-length frame moves nothing; a long one nearly catches up.
        assert_eq!(smoothing_factor(SETTLE_RATE, 0.0), 0.0);
        assert!(smoothing_factor(SETTLE_RATE, 1.0) > 0.99);
        // A case turned by hand settles faster than the fan does, so it keeps up
        // with the cursor without snapping to it.
        assert!(smoothing_factor(DRAG_SETTLE_RATE, dt) > once);
    }

    #[test]
    fn a_turn_becomes_a_rotation_about_the_cases_own_axes() {
        let cover = CoverRotation {
            yaw: 0.4,
            pitch: -0.25,
            ..default()
        };
        let (yaw, pitch, roll) = cover.rotation().to_euler(EulerRot::YXZ);
        assert!((yaw - 0.4).abs() < 1e-5, "got yaw {yaw}");
        assert!((pitch + 0.25).abs() < 1e-5, "got pitch {pitch}");
        assert!(roll.abs() < 1e-5, "the cover must not roll: {roll}");
    }

    #[test]
    fn a_tilted_case_is_mirrored_the_other_way_up() {
        let turned = Quat::from_euler(EulerRot::YXZ, 0.4, 0.5, 0.0);
        let (_, rot, _) = reflect_in_floor((Vec3::ZERO, turned, Vec3::ONE), FLOOR_Y);
        let (yaw, pitch, roll) = rot.to_euler(EulerRot::YXZ);

        // The turn survives and the tilt flips: a case leaning back shows up in
        // the floor leaning forward, the way a real reflection would.
        assert!((yaw - 0.4).abs() < 1e-5, "got yaw {yaw}");
        assert!((pitch + 0.5).abs() < 1e-5, "got pitch {pitch}");
        assert!(roll.abs() < 1e-5, "got roll {roll}");
    }

    #[test]
    fn the_backdrop_is_the_requested_size() {
        let image = backdrop_texture(16, 8);
        assert_eq!(image.texture_descriptor.size.width, 16);
        assert_eq!(image.texture_descriptor.size.height, 8);
        // Four bytes per pixel, and nothing left transparent.
        assert_eq!(image.data.len(), 16 * 8 * 4);
        assert!(image
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255));
    }

    #[test]
    fn every_icon_fills_about_the_same_area_and_keeps_its_corners_clear() {
        // Four icons drawn from four different bits of maths, so nothing but a
        // test will notice if one of them comes out as a blob or disappears.
        const SIZE: u32 = 32;
        let areas: Vec<usize> = [Icon::Play, Icon::Details, Icon::Settings, Icon::Favourite]
            .into_iter()
            .map(|icon| {
                let image = icon_texture(icon);
                assert_eq!(image.texture_descriptor.size.width, SIZE);
                assert_eq!(image.texture_descriptor.size.height, SIZE);
                assert_eq!(image.data.len() as u32, SIZE * SIZE * 4);
                let pixels = image.data.as_chunks::<4>().0;
                // White mask, alpha carrying the shape.
                assert!(pixels.iter().all(|pixel| pixel[..3] == [255, 255, 255]));

                // Square corners stay clear, so all four icons occupy the same
                // frame instead of one of them being wider than the others.
                let last = (SIZE - 1) as usize;
                for corner in [0, last, last * SIZE as usize, last * SIZE as usize + last] {
                    assert_eq!(pixels[corner][3], 0, "{icon:?} reaches a corner");
                }
                pixels.iter().filter(|pixel| pixel[3] > 0).count()
            })
            .collect();

        let total = (SIZE * SIZE) as usize;
        for area in &areas {
            // At least a tenth of the square and no more than half of it: the
            // icons are 20 px on screen, so anything thinner vanishes and
            // anything fatter closes up.
            assert!(
                *area > total / 10,
                "an icon covers only {area} of {total} pixels: {areas:?}"
            );
            assert!(
                *area < total / 2,
                "an icon covers {area} of {total} pixels: {areas:?}"
            );
        }
        // And they read as a set: no icon is more than twice another's weight.
        let lightest = *areas.iter().min().unwrap() as f32;
        let heaviest = *areas.iter().max().unwrap() as f32;
        assert!(
            heaviest < lightest * 2.0,
            "icon weights are too uneven: {areas:?}"
        );
    }

    /// WCAG 2.x relative luminance of a colour, for the contrast checks below.
    fn relative_luminance(colour: Srgba) -> f32 {
        let channel = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(colour.red)
            + 0.7152 * channel(colour.green)
            + 0.0722 * channel(colour.blue)
    }

    fn contrast_ratio(a: Srgba, b: Srgba) -> f32 {
        let (x, y) = (relative_luminance(a), relative_luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn every_action_pill_state_is_distinguishable_and_legible() {
        let rest = pill_look(false, false, false, false);
        let hovered = pill_look(false, true, false, false);
        let focused = pill_look(false, false, true, false);
        let pressed = pill_look(false, false, false, true);
        let primary = pill_look(true, false, false, false);

        // No two states share a fill, or a player cannot tell what the pointer
        // or the pad is doing.
        assert_ne!(rest.fill, hovered.fill, "hover must change the fill");
        assert_ne!(rest.fill, pressed.fill, "a press must change the fill");
        assert_ne!(rest.ink, hovered.ink, "hover must lift the label");

        // Pressing wins over everything, whichever pill it happens to be.
        assert_eq!(pressed.fill, PILL_PRESS);
        assert_eq!(pill_look(true, true, true, true).fill, PILL_PRESS);

        // The ring is what a player without a pointer has to see, so focus and
        // press get the full one and hover a thinner one.
        assert_eq!(rest.ring_width, 0.0);
        assert_eq!(hovered.ring_width, 1.0);
        assert_eq!(focused.ring_width, 2.0);
        assert_eq!(pressed.ring_width, 2.0);
        assert!(focused.ring.alpha > hovered.ring.alpha);

        // Legibility: every label clears AA (4.5:1) against its own fill. The
        // primary pill used to sit at 4.46:1, which is why its fill is darker
        // than the blue in the concept art.
        for look in [rest, hovered, focused, pressed, primary] {
            let ratio = contrast_ratio(look.ink, look.fill);
            assert!(
                ratio >= 4.5,
                "{look:?} only reaches {ratio:.2}:1 between its label and its fill"
            );
        }
    }

    #[test]
    fn focus_walks_the_row_and_wraps_at_both_ends() {
        assert_eq!(next_focus(0, 4, false), 1);
        assert_eq!(next_focus(3, 4, false), 0);
        assert_eq!(next_focus(0, 4, true), 3);
        assert_eq!(next_focus(2, 4, true), 1);
        // Degenerate: an empty row must not divide by zero or panic.
        assert_eq!(next_focus(0, 0, false), 0);
    }

    #[test]
    fn the_scrim_is_clear_at_the_top_and_dark_at_the_bottom() {
        let image = scrim_texture(64);
        assert_eq!(image.texture_descriptor.size.height, 64);
        let pixels = image.data.as_chunks::<4>().0;
        let alpha = |row: usize| pixels[row * 4][3];

        // Nothing at the top, where it meets the cases; dense at the bottom,
        // where the text is.
        assert_eq!(alpha(0), 0, "the scrim starts opaque");
        assert!(alpha(63) > 140, "the scrim ends too clear: {}", alpha(63));
        // And it only ever gets darker on the way down, or the ramp would show
        // as a seam across the title.
        for row in 1..64 {
            assert!(
                alpha(row) >= alpha(row - 1),
                "alpha fell at row {row}: {} then {}",
                alpha(row - 1),
                alpha(row)
            );
        }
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
    fn selected_case_faces_the_camera_from_in_front_of_the_row() {
        let (pos, rot, scale) = case_layout(0.0);
        // Forward of the arc, facing the viewer, at full size.
        assert_eq!(pos, Vec3::new(0.0, 0.0, SELECT_FORWARD));
        assert_eq!(rot, Quat::IDENTITY);
        assert_eq!(scale, Vec3::ONE);

        // Every other case stays on the arc: the row must not shift when the
        // selection moves, only the one case that stands out of it.
        for offset in [-1.0, 1.0, 2.0, -3.0] {
            let (pos, _, _) = case_layout(offset);
            assert!(pos.z < 0.0, "offset {offset} came forward too: {pos:?}");
        }
    }

    /// Two boxes on the XZ plane, each given as `(centre, half extents, turn
    /// about Y)`. The separating axis test: they overlap unless some axis
    /// separates them.
    fn boxes_overlap(a: (Vec2, Vec2, f32), b: (Vec2, Vec2, f32)) -> bool {
        let radius = |(_, half, turn): (Vec2, Vec2, f32), axis: Vec2| {
            // Local +X maps to (cos, -sin) and local +Z to (sin, cos) under a
            // rotation about Y, which is how the scene turns a case.
            let x_axis = Vec2::new(turn.cos(), -turn.sin());
            let z_axis = Vec2::new(turn.sin(), turn.cos());
            half.x * x_axis.dot(axis).abs() + half.y * z_axis.dot(axis).abs()
        };
        let mut candidates = Vec::new();
        for (_, _, turn) in [a, b] {
            candidates.push(Vec2::new(turn.cos(), -turn.sin()));
            candidates.push(Vec2::new(turn.sin(), turn.cos()));
        }
        candidates
            .iter()
            .all(|axis| (b.0 - a.0).dot(*axis).abs() <= radius(a, *axis) + radius(b, *axis))
    }

    #[test]
    fn a_turned_case_never_cuts_into_its_neighbours() {
        // A case turned by hand sweeps a circle of its own diagonal around its
        // centre — wider than the gap between two cases on the arc — so the
        // selection has to stand in front of the row. At the arc's own depth the
        // first neighbour's inner corner sat inside that circle and the two
        // interpenetrated as soon as the case was turned.
        let (hero, _, hero_scale) = case_layout(0.0);
        let (neighbour, neighbour_rot, neighbour_scale) = case_layout(1.0);
        let neighbour_turn = neighbour_rot.to_euler(EulerRot::YXZ).0;

        for step in -180..=180 {
            let yaw = step as f32 * PI / 180.0;
            let hero_box = (
                Vec2::new(hero.x, hero.z),
                Vec2::new(CASE_W, CASE_D) * 0.5 * hero_scale.x,
                yaw,
            );
            let neighbour_box = (
                Vec2::new(neighbour.x, neighbour.z),
                Vec2::new(CASE_W, CASE_D) * 0.5 * neighbour_scale.x,
                neighbour_turn,
            );
            assert!(
                !boxes_overlap(hero_box, neighbour_box),
                "turned {:+.0} degrees, the case cuts into its neighbour",
                yaw.to_degrees()
            );
        }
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
        // The limit falls at ARC_MAX_ANGLE / ARC_STEP steps out; take offsets
        // past it in those terms so re-tuning the fan cannot quietly turn this
        // test into a no-op.
        let limit = (ARC_MAX_ANGLE / ARC_STEP).ceil();
        let at_limit = case_layout(limit + 1.0);
        let beyond = case_layout(limit + 6.0);

        // The turn stops at the limit...
        assert_eq!(at_limit.1, Quat::from_rotation_y(-ARC_MAX_ANGLE));
        assert_eq!(beyond.1, Quat::from_rotation_y(-ARC_MAX_ANGLE));

        // ...the sideways offset saturates...
        assert!((at_limit.0.x - beyond.0.x).abs() < 1e-5);

        // ...and everything past that just goes further back.
        assert!(
            beyond.0.z < at_limit.0.z - ARC_RECEDE * 0.5,
            "expected to recede: {} then {}",
            at_limit.0.z,
            beyond.0.z
        );

        // Wherever we are in a long list, we stay behind the selection (which stands
        // `SELECT_FORWARD` in front of the row) and in front of the camera.
        for offset in -6..=6 {
            let (pos, _, scale) = case_layout(offset as f32);
            assert!(
                pos.z <= SELECT_FORWARD,
                "offset {offset} wrapped forward: {pos:?}"
            );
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

        // Orientation matches (a pure turn is unaffected by the mirror); the
        // geometry itself is flipped in Y.
        assert!(
            rot.dot(layout.1).abs() > 1.0 - 1e-6,
            "expected {layout:?}, got {rot:?}"
        );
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
