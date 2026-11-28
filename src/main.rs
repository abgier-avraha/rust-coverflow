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
use bevy::input::mouse::MouseWheel;
use bevy::pbr::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::alpha::AlphaMode;
use bevy::render::camera::{ClearColor, PerspectiveProjection, Projection};
use bevy::render::render_resource::{Extent3d, Face, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::ui::widget::NodeImageMode;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode};

use gamecube::{CaseMeshes, WrapUv, CASE_D, CASE_H, CASE_W};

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
/// Worked back from concept-art/1.png: its cases sit 0.18 of the frame width
/// either side of the selection, which is what this step gives. Eleven cases at
/// that spacing would need a window half as wide again as the concept art is —
/// the row simply is not that dense, and the count that falls out of this step
/// is the seven the concept art actually shows.
const ARC_STEP: f32 = 0.16;
/// Radius of the arc the cases sit on.
///
/// Ten metres, up from 4.6 first and 9 after that. The arc decides both how far
/// the row reaches and how fast it shrinks: a short radius curls the cases away
/// and back towards the middle, which piles them up against the selection — and,
/// at 4.6, put the first neighbour's inner edge 0.25 m from the middle of the
/// selected case, so turning that case drove its corner straight through it.
///
/// At ten metres with [`ARC_STEP`] the first neighbour's centre is 1.59 m out,
/// which is further than the two cases' half widths add up to (1.19 m) — so the
/// two separate on the X axis alone, at any tilt. That is what stops a case
/// turned by hand from cutting into its neighbour: at nine metres the two only
/// separated front-to-back, and a case tilted 0.9 rad sweeps a circle of 1.04 m
/// — wider than the 0.45 m of clearance that axis had.
const ARC_RADIUS: f32 = 10.0;
/// Beyond this angle cases stop fanning and simply recede into the distance, so
/// a long list never wraps around behind the camera.
///
/// 69 degrees. Past a quarter turn a case is showing more edge than cover, and
/// past this limit the cases behind one another are hidden by it anyway. It
/// falls at 7.5 steps of [`ARC_STEP`], which is past the last case the window
/// shows, so it never cuts the visible row short.
const ARC_MAX_ANGLE: f32 = 1.2;
/// Extra depth per step once the fan has reached its limit.
const ARC_RECEDE: f32 = 0.6;

/// Vertical field of view of the camera, in radians. [`visible_cases`] needs it
/// to know how wide the window is in world terms.
const CAMERA_FOV: f32 = std::f32::consts::FRAC_PI_4;
/// Size of a case, as a fraction of a real one (1.35 x 1.90 x 0.14 m).
///
/// Nine tenths. concept-art/1.png draws its cases 0.383 of the frame tall where
/// a real case at this camera distance comes out at 0.427, and that difference
/// is the room the title and the action row get underneath: the cases are
/// shorter, the floor line stays where it is, and the row as a whole sits lower
/// in the frame. Only the case's world size changes; the mesh, and so the
/// artwork's proportions, are untouched.
const CASE_SCALE: f32 = 0.9;
/// Height of the camera above the floor.
///
/// A case is centred on the origin, so its middle sits at world Y 0 and the
/// camera is below it: the row is seen slightly from underneath, the way boxes
/// on a table are. Solved so the row lands where concept-art/1.png puts it —
/// its cases' bottoms 58.7% of the way down the frame and their tops at 20.4%,
/// which with [`CASE_SCALE`] and this camera distance is a band 0.383 of the
/// frame tall, against the concept art's own 360 px of 941.
const CAMERA_Y: f32 = -0.47;
/// The camera's Z. Its depth to the *selected* case is this minus
/// [`SELECT_FORWARD`], and that is the distance the case is sized against.
const CAMERA_Z: f32 = 5.82;
/// How far in front of the arc the selected case sits.
///
/// The selected case standing proud of the row is what a coverflow looks like,
/// and it is also what keeps a case turned by hand off its neighbours. At
/// [`ARC_RADIUS`] the two cases separate on the X axis alone — 1.59 m of spacing
/// against 1.19 m of combined half widths — so this is no longer load-bearing
/// for that; it holds the selection in front of the row at rest, and leaves
/// 0.45 m of depth clearance on top of the room the fan already has.
const SELECT_FORWARD: f32 = 0.45;
/// Scale falloff per step away from the selection.
const SCALE_FALLOFF: f32 = 0.045;
/// World Y of the mirror floor: the bottom of a case at [`CASE_SCALE`], plus a
/// hair, so the reflection starts just below the case rather than at it.
const FLOOR_Y: f32 = -CASE_H * 0.5 * CASE_SCALE - 0.015;

/// Thickness of the outline around the selected case, in metres.
///
/// Two and a half pixels at the depth the selection stands at, which is where it
/// is measured from: a metre is 162 px there, so 0.016 m is 2.6 of them. It was
/// four pixels, and four pixels of a saturated accent round a case reads as a
/// line drawn on the picture rather than as light catching its edge. Held in
/// world units rather than pixels so that the stroke is the same width all the
/// way round a case that is taller than it is wide, and so that it stays put
/// when the fan scales a case down.
const OUTLINE_METRES: f32 = 0.016;
/// The accent: the colour the concept art gives the thing it is pointing at.
///
/// One colour for all of it — the outline round the selected case, the stroke
/// round a focused action's label and icon, and the primary action's own label —
/// so that "this is the one" reads the same everywhere in the frame.
const OUTLINE_INK: Srgba = Srgba::new(0.45, 0.66, 1.0, 1.0);
/// How much brighter than the accent the case's outline burns on screen.
///
/// Above 1.0 on purpose: the camera is HDR and carries `Bloom::NATURAL`, and an
/// edge that never clears 1.0 stays a hard blue line instead of glowing. 2.2 puts
/// the blue channel a little past 2 where the outline is, which is where the bloom
/// pass starts to take an interest — and with [`OUTLINE_FADE`] laid over it the
/// screen sees about half of that, so the rim breathes rather than glows.
const OUTLINE_GAIN: f32 = 2.2;
/// The case outline's own colour and brightness: the accent, turned up.
const OUTLINE_EMISSIVE: LinearRgba = LinearRgba::new(
    OUTLINE_INK.red * OUTLINE_GAIN,
    OUTLINE_INK.green * OUTLINE_GAIN,
    OUTLINE_INK.blue * OUTLINE_GAIN,
    OUTLINE_INK.alpha,
);
/// One layer of the case's outline: how far out it reaches, and how much of the
/// accent it lays down along the way.
#[derive(Clone, Copy)]
struct OutlineLayer {
    /// How much of [`OUTLINE_METRES`] this layer reaches, as a fraction of it.
    of: f32,
    /// How much of the accent it puts on the screen there, where 1.0 is opaque.
    fade: f32,
}
/// The layers the case's outline is drawn in, from its outer edge inwards.
///
/// A grown shell on its own is one flat band, so its stroke stops dead at its own
/// edge and reads as a line drawn on the picture. Stacking shells that reach
/// different distances outward turns that band into a ramp: every layer spans the
/// whole distance from the case's silhouette out to its own edge, so the light
/// piles up against the case and thins towards the outer edge, which is what a
/// fade is. It is also what makes the stroke heaviest where it meets the case and
/// faintest where it lets go of it.
///
/// Four layers across a stroke this thin is a step every half pixel, and half a
/// pixel of step reads as a fade rather than as a step — the same reason an
/// anti-aliased edge does. Between them they put 0.82 of the accent at the case
/// and 0.18 at the edge, so the stroke starts more than four times as heavy as it
/// ends. The outermost reaches exactly [`OUTLINE_METRES`], so none of this makes
/// the outline any thicker than it was.
const OUTLINE_LAYERS: [OutlineLayer; 4] = [
    OutlineLayer {
        of: 1.0,
        fade: 0.18,
    },
    OutlineLayer {
        of: 0.75,
        fade: 0.25,
    },
    OutlineLayer {
        of: 0.5,
        fade: 0.35,
    },
    OutlineLayer {
        of: 0.25,
        fade: 0.55,
    },
];
/// How far a text outline's copies are pushed out from the words they outline,
/// in pixels.
const TEXT_OUTLINE_PX: f32 = 1.5;
/// The eight ways a text outline is drawn out from its words, as fractions of
/// [`TEXT_OUTLINE_PX`].
///
/// Eight rather than four, so the stroke has no gaps where a glyph runs
/// diagonally: Bevy 0.15 has no text stroke, and copies of the same words pushed
/// out in a ring are what it has instead.
const TEXT_OUTLINE_OFFSETS: [(f32, f32); 8] = [
    (-1.0, 0.0),
    (1.0, 0.0),
    (0.0, -1.0),
    (0.0, 1.0),
    (-0.7, -0.7),
    (0.7, -0.7),
    (-0.7, 0.7),
    (0.7, 0.7),
];
/// How big an icon is drawn, in pixels, and — since an icon's outline is grown
/// from its own shape — the size its outline texture is built around.
const ICON_SIZE: f32 = 18.0;
/// Thickness of an icon's outline, in pixels. An icon grows by this on every
/// side, so an 18 px icon is drawn inside a 22 px box.
const ICON_OUTLINE_PX: f32 = 2.0;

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

/// How long a direction has to be held before it starts repeating, in seconds.
///
/// Without a delay a held key would run away the instant it was touched; with
/// one, a tap moves exactly one case and holding still means "keep going".
const SCROLL_DELAY: f32 = 0.35;
/// Steps a second a held direction moves when it starts repeating, and the rate
/// it climbs to.
///
/// Crossing a twelve-case library a case at a time is eleven presses, so holding
/// left or right has to get somewhere: this crosses the whole library in under a
/// second once it is up to speed, from a start slow enough to stop on a case.
const SCROLL_START_RATE: f32 = 7.0;
const SCROLL_MAX_RATE: f32 = 26.0;
/// How long the climb from the first rate to the second takes, in seconds.
const SCROLL_RAMP: f32 = 1.1;
/// How far the wheel has to turn to move one case: one notch, which is what a
/// mouse wheel reports as a line. A touchpad reports fractions of that, and they
/// add up to a step rather than being thrown away.
const WHEEL_STEP: f32 = 1.0;
/// The most cases one frame of wheel movement can cross, however hard the wheel
/// is spun, so a jumpy driver cannot teleport the row.
const WHEEL_MAX_STEPS: i32 = 3;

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

/// Colour of the scrim behind the title card, and so the darkest ground any of
/// the interface's ink sits on. Named, because the contrast checks are made
/// against a known colour rather than a guess.
const SCRIM_INK: Srgba = Srgba::new(2.0 / 255.0, 3.0 / 255.0, 10.0 / 255.0, 1.0);

/// An action's label and icon at rest.
///
/// There is no fill behind them any more: concept-art/1.png draws the actions as
/// bare icon-and-label pairs sitting on the scrim, with a hairline rule between
/// them, and a filled rounded action around each one read as a button floating
/// over the artwork rather than as part of the interface.
const ITEM_INK: Srgba = Srgba::new(0.86, 0.90, 0.99, 1.0);
/// The same, while the pointer, a key or a pad is on it.
const ITEM_INK_STRONG: Srgba = Srgba::new(0.97, 0.98, 1.0, 1.0);
/// The rule under an item with the focus, which is the only cue a player with a
/// pad and no pointer gets.
const ITEM_RING: Srgba = Srgba::new(0.60, 0.76, 1.0, 0.95);
/// The hairline rule between two actions.
const SEPARATOR_INK: Srgba = Srgba::new(0.72, 0.79, 0.95, 0.22);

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

/// The outline drawn round the selected case.
///
/// One entity per layer of [`OUTLINE_LAYERS`], moved onto whichever case is
/// selected each frame, rather than a set per case: only one case is ever
/// outlined, and these round every case would be eleven times the objects to draw
/// for nothing. Each wears the shell's own mesh grown by its layer's share of
/// [`OUTLINE_METRES`] on every side, drawn with its front faces culled, so what
/// shows is the rim of it that pokes out past the case — a stroke that follows the
/// case's silhouette from wherever the viewer is standing, and so follows the case
/// as it is turned and tilted rather than being painted on it.
#[derive(Component)]
struct CaseOutline {
    /// How much of [`OUTLINE_METRES`] this layer reaches, from
    /// [`OUTLINE_LAYERS`].
    of: f32,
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
    ///
    /// Sideways is unchanged: dragging right turns the case's right edge away
    /// from the viewer. The tilt is the other way up from the stick's, on
    /// purpose. Dragging up now leans the case *forward*, so the top of the
    /// cover comes towards the viewer as the pointer rises — which is how a
    /// surface answers a finger dragged up it, and how this control felt before
    /// the two were made to agree. The right stick goes on leaning the case back
    /// when pushed up (see [`stick_turn`]), so the two controls are two
    /// different gestures rather than one repeated in two places.
    fn drag_by(&mut self, delta: Vec2) {
        self.turn_by(
            delta.x * DRAG_YAW_PER_PIXEL,
            -delta.y * DRAG_PITCH_PER_PIXEL,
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
    .init_resource::<ScrollRepeat>()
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
            // the actions this frame.
            action_row_input,
            gamepad_input,
            toggle_fullscreen,
            // Both turn the selected case, and `layout_cases` has to see the
            // result in the same frame or the drag lags a frame behind.
            rotate_selected_case,
            layout_cases,
            // After the row has been laid out, so the outline sits on where the
            // selected case has actually reached rather than where it is going.
            track_case_outline,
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
/// Drawn from maths rather than loaded, so the actions need no image assets and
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

/// One of the actions in the row.
#[derive(Component, Clone, Copy)]
struct Action {
    index: usize,
}

/// An action's label. Carries the index so the row's state can be applied to it.
#[derive(Component)]
struct ActionLabel(usize);

/// An action's icon. Same.
#[derive(Component)]
struct ActionIcon(usize);

/// An action's icon outline: the same shape grown, drawn behind the icon, and
/// tinted by the same system that tints the icon itself, so a state cannot reach
/// one of them and miss the other.
#[derive(Component)]
struct ActionIconOutline(usize);

/// One of the eight copies of an action's label, pushed out from it to make its
/// stroke. Same deal: the system that paints a label paints these too.
#[derive(Component)]
struct ActionLabelOutline(usize);

/// Where the keyboard or gamepad is in the action row.
///
/// The pointer needs none of this — `Interaction` reports hover and press on
/// each action by itself — but a player with a pad in their hands has no pointer
/// to move, and until this existed there was no way to reach the buttons at all.
#[derive(Resource, Default)]
struct ActionRow {
    /// Which action the focus ring is on.
    focused: usize,
    /// Whether the keyboard or pad is in the row. While it is, the d-pad moves
    /// between actions instead of scrolling the library.
    engaged: bool,
    /// A action pressed from the keyboard or pad, and how long the flash has left.
    flash: Option<(usize, f32)>,
}

/// Which action the pointer is over, and which it is holding down.
#[derive(Resource, Default)]
struct PointerOn {
    hovered: Option<usize>,
    pressed: Option<usize>,
}

/// How long a press from the keyboard or pad flashes for, in seconds.
const ACTION_FLASH: f32 = 0.14;

/// What an action looks like in one state.
///
/// There is no fill: a state shows in the colour of the label and icon, and in
/// the colour of the outline drawn round both of them. That is what the concept
/// art offers — type and icons with a stroke round them rather than boxes to sit
/// in — and it is also what lets four bare items read as one row.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ItemLook {
    /// Colour of the label and the icon.
    ink: Srgba,
    /// Colour of the stroke round the label and the icon. Fully transparent at
    /// rest, which is what "no outline" means here.
    outline: Srgba,
}

/// Resolve one action's state into an ink colour and an outline colour.
///
/// Four states, in order of precedence: pressed, focused, hovered, at rest — and
/// the primary action, which wears the accent at rest. Pressed wins over
/// everything, so clicking the item that already has the focus still reads as a
/// press. The outline is what a player with a pad and no pointer has to go by,
/// so focus gets the ring's own colour, a press gets the accent, and hover gets a
/// paler version of the ring. Pure, so every state can be checked without a
/// running interface.
fn item_look(primary: bool, hovered: bool, focused: bool, pressed: bool) -> ItemLook {
    let (ink, outline) = if pressed {
        (ITEM_INK_STRONG, OUTLINE_INK)
    } else if focused {
        (ITEM_INK_STRONG, ITEM_RING)
    } else if hovered {
        (ITEM_INK_STRONG, ITEM_RING.with_alpha(0.55))
    } else if primary {
        // The primary action is the one the concept art draws in the accent, so
        // its label wears that colour and the stroke round it is the same blue at
        // low opacity: brighter than nothing, dimmer than a press.
        (OUTLINE_INK, OUTLINE_INK.with_alpha(0.35))
    } else {
        (ITEM_INK, ITEM_RING.with_alpha(0.0))
    };

    ItemLook { ink, outline }
}

/// The next action in the row, wrapping at both ends. Pure, so the wrap can be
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
            data[pixel] = (SCRIM_INK.red * 255.0).round() as u8;
            data[pixel + 1] = (SCRIM_INK.green * 255.0).round() as u8;
            data[pixel + 2] = (SCRIM_INK.blue * 255.0).round() as u8;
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

/// How much a case has to grow for its outline to reach `metres` past it, as a
/// multiplier on that case's own scale.
///
/// Per axis rather than one number for all three. A case is 1.35 x 1.90 x 0.14 m,
/// so growing all three by the same 6% would lay eight centimetres of outline
/// across the front and back and five millimetres along the edges. Adding a fixed
/// distance to each half extent means multiplying each axis by
/// `1 + 2 * metres / extent`, which is what this works out — once per layer of
/// [`OUTLINE_LAYERS`], at that layer's own distance. Pure, so the arithmetic can
/// be checked without a renderer to look at.
fn outline_scale(case_scale: Vec3, metres: f32) -> Vec3 {
    Vec3::new(
        1.0 + 2.0 * metres / (CASE_W * case_scale.x),
        1.0 + 2.0 * metres / (CASE_H * case_scale.y),
        1.0 + 2.0 * metres / (CASE_D * case_scale.z),
    )
}

/// The material one layer of the case outline is drawn with.
///
/// Black, so that the only thing this surface can contribute is its own light:
/// it carries no reflectance and a flat roughness, and the accent goes on the
/// emissive term. Emissive rather than unlit, because the emissive term is the
/// one that can pass 1.0 and so the one the bloom pass can catch.
///
/// Blended, laying `fade` of itself over the space around the case, which is what
/// lets the layers stack into a ramp instead of a flat band: every layer is drawn,
/// and what is left of each one at a given distance out from the case is what
/// makes the stroke heaviest at the case and faintest at its edge.
///
/// Culling the *front* faces is the trick that makes any of this an outline: the
/// grown shell's front faces would hide the case behind a sheet of blue, and what
/// is left showing, round the outside, is its back faces. That is also why this
/// is not double sided. Pure, so what it decides can be checked without a
/// renderer.
fn outline_material(fade: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgba(0.0, 0.0, 0.0, fade),
        reflectance: 0.0,
        perceptual_roughness: 1.0,
        emissive: OUTLINE_EMISSIVE,
        alpha_mode: AlphaMode::Blend,
        cull_mode: Some(Face::Front),
        double_sided: false,
        ..default()
    }
}

/// How much of the accent the layers put down `across` of the way out from the
/// case's silhouette: 0.0 is the case's own edge, 1.0 is the outline's outer edge.
///
/// The layers reach further out the wider they are, so a layer covers every part
/// of the stroke inside its own edge. They are drawn back to front, so what this
/// comes to is one minus the product of what each layer reaching this far leaves
/// showing.
///
/// The outline itself is whatever the GPU makes of the stack; this is the model of
/// it that the tests hold [`OUTLINE_LAYERS`] to, which is why it is only built for
/// them: heaviest at the case, never lighter as it goes out, and faint by the time
/// it reaches its edge.
#[cfg(test)]
fn outline_coverage(across: f32) -> f32 {
    let mut clear = 1.0;
    for layer in OUTLINE_LAYERS {
        if layer.of > across {
            clear *= 1.0 - layer.fade;
        }
    }
    1.0 - clear
}

/// The outline round one icon: the same shape as [`icon_texture`], grown by
/// [`ICON_OUTLINE_PX`] on every side.
///
/// Drawn into a texture the size of the box the icon will be shown in, with the
/// shape shrunk to the icon's own size inside it, so the outline reaches the edge
/// of its texture and no further. The icons are masks drawn from maths, which is
/// what makes this cheap: no second render pass and no shader, just the same
/// `contains` asked about nine points — the pixel and eight around it — instead
/// of one.
fn icon_outline_texture(icon: Icon) -> Image {
    const SIZE: u32 = 32;
    // The box the outline is shown in, and so how much smaller the shape has to
    // be drawn inside it to leave room for the growth.
    let shown = ICON_SIZE + 2.0 * ICON_OUTLINE_PX;
    let shrunk = shown / ICON_SIZE;
    // The radius of the disc of samples, in this texture's -1..1 units.
    let radius = ICON_OUTLINE_PX * 2.0 / shown;
    let mut data = vec![0u8; (SIZE * SIZE * 4) as usize];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let u = (x as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let v = (y as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;

            // This pixel, and eight more on a ring round it: the outline is the
            // union of the shape and those eight copies of it, which is what
            // grows it. A union rather than an average — averaging the samples
            // gave a rim that faded out instead of a stroke, and it is the shape's
            // own anti-aliased edge, drawn on top of this, that keeps the inner
            // boundary smooth.
            let mut covered = icon.contains(u * shrunk, v * shrunk);
            for (ox, oy) in TEXT_OUTLINE_OFFSETS {
                covered |= icon.contains((u + ox * radius) * shrunk, (v + oy * radius) * shrunk);
            }

            let index = ((y * SIZE + x) * 4) as usize;
            // White, like the icon: the colour comes from the node's tint.
            data[index..index + 3].fill(255);
            data[index + 3] = if covered { 255 } else { 0 };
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

/// Spawn one line of the title card: the words, and a copy of them pushed out in
/// each of eight directions behind them, which is the stroke round the glyphs.
///
/// The copies carry the same [`HudPart`] as the words and their own [`HudInk`],
/// so the systems that swap the card's text and fade it in reach them without
/// having to know they exist.
fn spawn_card_line(
    parent: &mut ChildBuilder<'_>,
    font: Handle<Font>,
    size: f32,
    ink: Srgba,
    outline: Srgba,
    part: HudPart,
) {
    parent.spawn(Node::default()).with_children(|words| {
        for (ox, oy) in TEXT_OUTLINE_OFFSETS {
            words.spawn((
                Text::new(""),
                TextFont {
                    font: font.clone(),
                    font_size: size,
                    ..default()
                },
                TextColor(outline.into()),
                HudInk(outline.into()),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(ox * TEXT_OUTLINE_PX),
                    top: Val::Px(oy * TEXT_OUTLINE_PX),
                    ..default()
                },
                part,
            ));
        }
        words.spawn((
            Text::new(""),
            TextFont {
                font,
                font_size: size,
                ..default()
            },
            TextColor(ink.into()),
            HudInk(ink.into()),
            part,
        ));
    });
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

    // The outline round the selection, a layer at a time: each one is the shell's
    // own mesh grown by its own share of the outline's width and drawn with its
    // front faces culled, so the only part of it that survives is the rim poking
    // out past the case. Together they are moved onto whichever case is selected
    // each frame (see `track_case_outline`), and it is the case's own silhouette
    // the rims follow — which is what makes the outline look right as the case is
    // turned and tilted, rather than being a border painted on the front of the
    // artwork. [`OUTLINE_LAYERS`] is where the width and the fade are decided.
    for layer in OUTLINE_LAYERS {
        commands.spawn((
            Mesh3d(case.shell.clone()),
            MeshMaterial3d(materials.add(outline_material(layer.fade))),
            Transform::default(),
            CaseOutline { of: layer.of },
            NotShadowCaster,
            NotShadowReceiver,
        ));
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

    // Title card and the action row, along the bottom, on the scrim.
    //
    // The card is anchored near the bottom edge rather than on the corners' own
    // margin of 30 px. Measured off concept-art/1.png, its action row sits at
    // 0.89 to 0.93 of the frame height, and its four items span 0.25 to 0.73 of
    // the width; the block here is 0.16 of the frame tall, so anchoring its
    // bottom 8% up puts the row at 0.88 to 0.92 and the title at about 0.76. With
    // the cases' floor line at 0.58, that leaves a fifth of the frame clear
    // between the row and the words underneath it — which is the room the row's
    // smaller size is for.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Percent(8.0),
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|panel| {
            // The title and the line under it, each with the scrim's own colour
            // as the stroke round the glyphs: this card sits over the reflection
            // of the selected case, and a dark rim round the letters is what
            // separates the two where the reflection is bright.
            //
            // The title's size is measured twice over: concept-art/1.png gives a
            // title block 259 x 28 px of a 1280x720 frame, and "Star Fox
            // Adventures" in Poppins Bold at 25 px measures 258.5 px. At the 30 px
            // this used to be it came out 310 px — 20% wide, and the widest title
            // ("Tiger Woods PGA Tour 2003") 419 px.
            const TITLE_INK: Srgba = Srgba::new(0.94, 0.96, 1.0, 1.0);
            // Dimmer than the title, the way the bottom of the interface measures
            // in the concept art, but still clear of AA over the reflection.
            const META_INK: Srgba = Srgba::new(0.78, 0.83, 0.97, 1.0);
            spawn_card_line(
                panel,
                heading.clone(),
                25.0,
                TITLE_INK,
                SCRIM_INK,
                HudPart::Title,
            );
            spawn_card_line(
                panel,
                body.clone(),
                17.0,
                META_INK,
                SCRIM_INK,
                HudPart::Meta,
            );

            // The action row: four items of one size, evenly spaced, with a
            // hairline rule between each pair. No fill and no rounded box —
            // concept-art/1.png draws the actions as bare icon-and-label pairs on
            // the scrim, divided by vertical rules, and a pill around each one
            // read as four buttons floating over the artwork.
            //
            // One width for all four, with the contents packed to the left, so
            // the icons land at an even spacing instead of drifting with the
            // length of each label. The pitch is what concept-art/1.png uses:
            // 0.122 of the frame width, which is 156 px at 1280 and is what
            // 140 + 7.5 + 1 + 7.5 comes to. The widths are not guesses — 13 px
            // Poppins renders the longest label, "Add to Favorites", at 104.9 px,
            // so 140 px has room for it after the 6 px of padding, the 22 px
            // icon box and the 7 px gap.
            const ITEM_WIDTH: f32 = 140.0;
            const ITEM_HEIGHT: f32 = 26.0;
            const ITEM_GAP: f32 = 7.5;
            const LABEL_SIZE: f32 = 13.0;
            const SEPARATOR_WIDTH: f32 = 1.0;
            const SEPARATOR_HEIGHT: f32 = 20.0;
            // The box an icon and its outline are drawn in: 18 px of icon with
            // `ICON_OUTLINE_PX` of outline on each side of it.
            const ICON_BOX: f32 = ICON_SIZE + 2.0 * ICON_OUTLINE_PX;
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(ITEM_GAP),
                    margin: UiRect::top(Val::Px(22.0)),
                    ..default()
                })
                .with_children(|row| {
                    for (index, (icon, label)) in ACTIONS.iter().enumerate() {
                        if index > 0 {
                            // The rule between two actions: taller than the
                            // labels and much taller than it is wide, so it
                            // reads as a divider rather than a border.
                            row.spawn((
                                Node {
                                    width: Val::Px(SEPARATOR_WIDTH),
                                    height: Val::Px(SEPARATOR_HEIGHT),
                                    ..default()
                                },
                                BackgroundColor(SEPARATOR_INK.into()),
                            ));
                        }

                        let look = item_look(index == 0, false, false, false);
                        row.spawn((
                            Button,
                            Action { index },
                            Interaction::default(),
                            Node {
                                width: Val::Px(ITEM_WIDTH),
                                height: Val::Px(ITEM_HEIGHT),
                                padding: UiRect::left(Val::Px(6.0)),
                                column_gap: Val::Px(7.0),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::FlexStart,
                                ..default()
                            },
                        ))
                        .with_children(|item| {
                            // The icon, with its outline drawn behind it: the
                            // outline is the same shape grown by
                            // `ICON_OUTLINE_PX`, and the icon sits inside the box
                            // that growth needs.
                            item.spawn(Node {
                                width: Val::Px(ICON_BOX),
                                height: Val::Px(ICON_BOX),
                                ..default()
                            })
                            .with_children(|icon_box| {
                                icon_box.spawn((
                                    ImageNode {
                                        image: images.add(icon_outline_texture(*icon)),
                                        color: look.outline.into(),
                                        ..default()
                                    },
                                    Node {
                                        position_type: PositionType::Absolute,
                                        left: Val::Px(0.0),
                                        top: Val::Px(0.0),
                                        width: Val::Px(ICON_BOX),
                                        height: Val::Px(ICON_BOX),
                                        ..default()
                                    },
                                    ActionIconOutline(index),
                                ));
                                icon_box.spawn((
                                    ImageNode {
                                        image: images.add(icon_texture(*icon)),
                                        color: look.ink.into(),
                                        ..default()
                                    },
                                    Node {
                                        position_type: PositionType::Absolute,
                                        left: Val::Px(ICON_OUTLINE_PX),
                                        top: Val::Px(ICON_OUTLINE_PX),
                                        width: Val::Px(ICON_SIZE),
                                        height: Val::Px(ICON_SIZE),
                                        ..default()
                                    },
                                    ActionIcon(index),
                                ));
                            });

                            // The label, and a copy of it pushed out in each of
                            // eight directions behind it. Bevy 0.15 has no text
                            // stroke, so that ring of copies is the stroke — which
                            // is why one label is nine text nodes.
                            item.spawn(Node::default()).with_children(|words| {
                                for (ox, oy) in TEXT_OUTLINE_OFFSETS {
                                    words.spawn((
                                        Text::new(*label),
                                        TextFont {
                                            font: body.clone(),
                                            font_size: LABEL_SIZE,
                                            ..default()
                                        },
                                        TextColor(look.outline.into()),
                                        Node {
                                            position_type: PositionType::Absolute,
                                            left: Val::Px(ox * TEXT_OUTLINE_PX),
                                            top: Val::Px(oy * TEXT_OUTLINE_PX),
                                            ..default()
                                        },
                                        ActionLabelOutline(index),
                                    ));
                                }
                                words.spawn((
                                    Text::new(*label),
                                    TextFont {
                                        font: body.clone(),
                                        font_size: LABEL_SIZE,
                                        ..default()
                                    },
                                    TextColor(look.ink.into()),
                                    ActionLabel(index),
                                ));
                            });
                        });
                    }
                });
        });

    // Controls reminder, in the bottom-left corner. It has been here before: it
    // used to run straight through the Play action, which is why it was moved up
    // onto its own line — and now that the action row has gone up to where the
    // concept art puts it, the corner is clear again. 12 px rather than 15: it is
    // documentation, not interface, and the action labels are 13.
    commands.spawn((
        Text::new(
            "Arrows / stick  scroll, hold to speed up     Wheel  scroll     \
             Drag / right stick  turn     F11  fullscreen     F3  debug",
        ),
        TextFont {
            font: body.clone(),
            font_size: 12.0,
            ..default()
        },
        TextColor(Color::srgb(0.80, 0.84, 0.95)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(HUD_MARGIN),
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

/// A direction being held, and how long it has been held for.
///
/// Arrow keys, A/D, the d-pad and the left stick all scroll, and all of them
/// should speed up while they are held rather than moving one case per press.
/// One of these per input, so a keyboard and a pad cannot interfere with each
/// other's timers.
#[derive(Resource, Default)]
struct ScrollRepeat {
    /// Which way it is being held: -1, 0 or 1.
    direction: i32,
    /// How long it has been held, in seconds.
    held: f32,
    /// Steps earned but not yet taken, so the ramp is smooth rather than
    /// rounding down to nothing on a long frame and jumping on the next.
    carried: f32,
}

/// How many steps a second a held direction moves, `held` seconds in.
///
/// Nothing at all for the first [`SCROLL_DELAY`], then a rate that climbs from
/// [`SCROLL_START_RATE`] to [`SCROLL_MAX_RATE`] over [`SCROLL_RAMP`] seconds.
/// Pure, so the shape of the ramp can be tested without a keyboard.
fn held_scroll_rate(held: f32) -> f32 {
    if held < SCROLL_DELAY {
        return 0.0;
    }
    let climb = ((held - SCROLL_DELAY) / SCROLL_RAMP).clamp(0.0, 1.0);
    SCROLL_START_RATE + (SCROLL_MAX_RATE - SCROLL_START_RATE) * climb
}

/// One frame of a held direction: the steps to move, and which way round.
///
/// The delay and the ramp are the whole point: a tap moves one case because the
/// rate is zero for the first [`SCROLL_DELAY`] seconds, and a hold crosses the
/// library because the rate climbs. Pure but for its own state, so a held key
/// can be simulated a frame at a time in a test.
fn held_scroll_steps(state: &mut ScrollRepeat, wanted: i32, dt: f32) -> i32 {
    if wanted == 0 {
        *state = ScrollRepeat::default();
        return 0;
    }
    if wanted != state.direction {
        // Turning round starts the delay again, and drops the part of a step
        // owed the other way rather than spending it in the new direction.
        state.direction = wanted;
        state.held = 0.0;
        state.carried = 0.0;
    }
    state.held += dt;

    state.carried += held_scroll_rate(state.held) * dt;
    let steps = state.carried.floor();
    state.carried -= steps;
    steps as i32 * wanted
}

/// One frame of wheel movement: how many cases the selection should move.
///
/// A positive delta is the wheel turning up, which goes back through the
/// library, so the steps come out negative — the same way the left arrow key
/// works. The fraction of a notch is kept, so a touchpad's smaller deltas add up
/// rather than being discarded one at a time.
fn wheel_steps(carried: &mut f32, delta: f32) -> i32 {
    if !delta.is_finite() {
        return 0;
    }
    *carried += delta;

    let steps = ((*carried / WHEEL_STEP).trunc() as i32).clamp(-WHEEL_MAX_STEPS, WHEEL_MAX_STEPS);
    *carried -= steps as f32 * WHEEL_STEP;
    // A flick that hit the cap must not leave the rest of itself banked up, or
    // the row would carry on moving after the wheel had stopped.
    if steps.abs() == WHEEL_MAX_STEPS {
        *carried = 0.0;
    }
    -steps
}

/// Which way the scroll keys are being held: -1, 0 or 1. Both at once is
/// nothing, rather than whichever happens to be tested first.
fn held_key_direction(keys: &ButtonInput<KeyCode>) -> i32 {
    let left = keys.pressed(KeyCode::ArrowLeft) || keys.pressed(KeyCode::KeyA);
    let right = keys.pressed(KeyCode::ArrowRight) || keys.pressed(KeyCode::KeyD);
    match (left, right) {
        (true, false) => -1,
        (false, true) => 1,
        _ => 0,
    }
}

/// Horizontal scrolling: the arrow keys or A/D, the mouse wheel, and a direction
/// held down long enough to speed up.
fn scroll_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut wheel: EventReader<MouseWheel>,
    mut repeat: ResMut<ScrollRepeat>,
    mut carried: Local<f32>,
    mut selection: ResMut<Selection>,
) {
    let mut delta: i32 = 0;

    // A tap moves exactly one case, on the frame it is pressed, rather than
    // waiting out the repeat's delay.
    if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) {
        delta += 1;
    }
    if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) {
        delta -= 1;
    }
    delta += held_scroll_steps(&mut repeat, held_key_direction(&keys), time.delta_secs());

    // The wheel scrolls the library too: up goes back through it, which is what
    // a wheel up does in every list anyone has ever used.
    for event in wheel.read() {
        delta += wheel_steps(&mut carried, event.y);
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
    mut repeat: Local<ScrollRepeat>,
) {
    let Some(pad) = gamepads.iter().next() else {
        return;
    };

    // One step per push, like the arrow keys, so a flick of the stick moves one
    // case rather than slipping past the one that was wanted. Holding it is a
    // different matter, and is handled with the d-pad below.
    let stick = stick_direction(
        pad.get(GamepadAxis::LeftStickX).unwrap_or(0.0),
        STICK_DEADZONE,
    );
    let mut step = 0;
    if stick != 0 && stick != *pushed {
        step += stick;
    }
    *pushed = stick;

    // The d-pad scrolls the library, unless the action row has the focus — then
    // left and right move between the items instead, so one control does not do
    // two things at once. The left stick always scrolls.
    let mut held = 0;
    if !row.engaged {
        if pad.just_pressed(GamepadButton::DPadRight) {
            step += 1;
        }
        if pad.just_pressed(GamepadButton::DPadLeft) {
            step -= 1;
        }
        held = match (
            pad.pressed(GamepadButton::DPadLeft),
            pad.pressed(GamepadButton::DPadRight),
        ) {
            (true, false) => -1,
            (false, true) => 1,
            _ => 0,
        };
    }
    // Either control, held, speeds up exactly as a held arrow key does — the
    // same delay and the same ramp, through the same function. A stick that has
    // not been pushed past the deadzone counts for nothing.
    let held = if held == 0 { stick } else { held };
    step += held_scroll_steps(&mut repeat, held, time.delta_secs());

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
    // Every case is [`CASE_SCALE`] of a real one, which is what makes the row
    // shorter in the frame and leaves the title card its room underneath.
    let scale = Vec3::splat((1.0 - offset.abs() * SCALE_FALLOFF).max(0.55) * CASE_SCALE);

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

/// Put the outline on whichever case is selected, one layer at a time.
///
/// Each layer follows the case's *eased* transform rather than its target, so the
/// outline travels with the row instead of arriving ahead of it, and each borrows
/// the case's scale so that its band stays the width its share of
/// [`OUTLINE_METRES`] asks for whatever the fan has done to the size of that case.
fn track_case_outline(
    selection: Res<Selection>,
    cases: Query<(&CaseItem, &Transform)>,
    mut outline: Query<(&CaseOutline, &mut Transform), Without<CaseItem>>,
) {
    let Some((_, case)) = cases
        .iter()
        .find(|(case, _)| case.index == selection.index && !case.reflection)
    else {
        return;
    };

    for (layer, mut transform) in &mut outline {
        transform.translation = case.translation;
        transform.rotation = case.rotation;
        transform.scale = case.scale * outline_scale(case.scale, OUTLINE_METRES * layer.of);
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
/// `Interaction` lives on the actions themselves, but their appearance is resolved
/// in one place, so this funnels it into a resource. `bevy_ui`'s picking backend
/// keeps `Interaction` up to date for every `Button`; nothing else here needs to
/// know the pointer exists.
fn track_pointer(interactions: Query<(&Action, &Interaction)>, mut pointer: ResMut<PointerOn>) {
    pointer.hovered = None;
    pointer.pressed = None;
    for (action, interaction) in &interactions {
        match interaction {
            Interaction::Hovered => pointer.hovered = Some(action.index),
            Interaction::Pressed => {
                pointer.hovered = Some(action.index);
                pointer.pressed = Some(action.index);
            }
            Interaction::None => {}
        }
    }
}

/// Keyboard and gamepad navigation of the action row.
///
/// Tab and Shift+Tab move between the actions and engage the row; Enter, Space or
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
        row.flash = Some((row.focused, ACTION_FLASH));
    }
}

/// Paint the action row from its state.
///
/// One system owns what an action looks like, so the four of them cannot drift
/// apart, and the pointer and the pad are resolved through the same function.
fn apply_action_row(
    row: Res<ActionRow>,
    pointer: Res<PointerOn>,
    mut labels: Query<(&ActionLabel, &mut TextColor), Without<ActionLabelOutline>>,
    mut icons: Query<(&ActionIcon, &mut ImageNode), Without<ActionIconOutline>>,
    mut label_outlines: Query<(&ActionLabelOutline, &mut TextColor), Without<ActionLabel>>,
    mut icon_outlines: Query<(&ActionIconOutline, &mut ImageNode), Without<ActionIcon>>,
) {
    let look = |index: usize| -> ItemLook {
        let pressed = pointer.pressed == Some(index)
            || row
                .flash
                .is_some_and(|(flash, left)| flash == index && left > 0.0);
        let hovered = pointer.hovered == Some(index);
        let focused = row.engaged && row.focused == index;
        item_look(index == 0, hovered, focused, pressed)
    };

    for (label, mut text) in &mut labels {
        text.0 = look(label.0).ink.into();
    }
    for (icon, mut image) in &mut icons {
        image.color = look(icon.0).ink.into();
    }
    for (outline, mut text) in &mut label_outlines {
        text.0 = look(outline.0).outline.into();
    }
    for (outline, mut image) in &mut icon_outlines {
        image.color = look(outline.0).outline.into();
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
        // forward — a positive tilt, now that the vertical drag is the other way
        // round from the stick's.
        cover.drag_by(Vec2::new(210.0, 0.0));
        assert!((cover.yaw - PI / 2.0).abs() < 1e-5, "got {}", cover.yaw);
        cover.drag_by(Vec2::new(0.0, -300.0));
        assert_eq!(cover.pitch, DRAG_PITCH_LIMIT);

        // Both axes are clamped, so a wild drag cannot spin the case endlessly
        // past its own back.
        cover.drag_by(Vec2::new(10_000.0, 10_000.0));
        assert_eq!(cover.yaw, PI);
        assert_eq!(cover.pitch, -DRAG_PITCH_LIMIT);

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
    fn dragging_up_leans_the_case_forward() {
        // Screen Y grows downwards, so an upward drag arrives as a negative Y
        // delta. "Forward" means the top of the cover coming towards the viewer,
        // who sits at +Z, so this asks the rotation where the case's own up axis
        // ends up rather than trusting a sign.
        let mut cover = CoverRotation::default();
        cover.drag_by(Vec2::new(0.0, -40.0));
        let top = cover.rotation() * Vec3::Y;
        assert!(top.z > 0.0, "dragging up sent the top to {top:?}");

        // Dragging down leans it the other way, and the top goes away.
        let mut cover = CoverRotation::default();
        cover.drag_by(Vec2::new(0.0, 40.0));
        let top = cover.rotation() * Vec3::Y;
        assert!(top.z < 0.0, "dragging down sent the top to {top:?}");

        // The right stick is deliberately the other way up: pushing it up leans
        // the case back, which is what it did before the two were made to match
        // and is what was asked for. A drag and a stick push are two gestures.
        let (_, stick_pitch) = stick_turn(0.0, 1.0, 0.1);
        assert!(stick_pitch < 0.0, "pushing the stick up gave {stick_pitch}");
        let mut cover = CoverRotation::default();
        cover.turn_by(0.0, stick_pitch);
        let top = cover.rotation() * Vec3::Y;
        assert!(top.z < 0.0, "pushing the stick up sent the top to {top:?}");

        // Sideways is unaffected: dragging right still turns the case's right
        // edge away from the viewer.
        let mut cover = CoverRotation::default();
        cover.drag_by(Vec2::new(40.0, 0.0));
        let right = cover.rotation() * Vec3::X;
        assert!(
            right.z < 0.0,
            "dragging right sent the right edge to {right:?}"
        );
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

        // Seven in a 16:9 window — the selection and three either side — which is
        // what concept-art/1.png shows: its cases sit 0.18 of the frame width
        // apart, so a fourth neighbour would be off the edge of the drawing too.
        assert_eq!(wide, 7, "16:9 showed {wide} of {CASE_COUNT}");
        assert_eq!(narrow, 5, "4:3 showed {narrow} of {CASE_COUNT}");

        // And the count is decided by the window rather than by the fan's own
        // limit: if the limit fell inside the row it would cap the count, and
        // cases past it only recede and hide behind their neighbours.
        let spread_until = (ARC_MAX_ANGLE / ARC_STEP).floor() as usize;
        assert!(
            visible_cases(16.0 / 9.0) < 1 + 2 * spread_until,
            "the fan stops spreading inside the window, at {spread_until} steps"
        );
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
    fn every_action_state_is_distinguishable_and_legible() {
        let rest = item_look(false, false, false, false);
        let hovered = item_look(false, true, false, false);
        let focused = item_look(false, false, true, false);
        let pressed = item_look(false, false, false, true);
        let primary = item_look(true, false, false, false);
        let looks = [rest, hovered, focused, pressed, primary];

        // With no fill to change, the ink and the outline round it together have
        // to say what the pointer and the pad are doing, and no two states may
        // look alike.
        for (first, a) in looks.iter().enumerate() {
            for (second, b) in looks.iter().enumerate() {
                assert!(
                    first == second || a.ink != b.ink || a.outline != b.outline,
                    "states {first} and {second} look the same: {a:?} and {b:?}"
                );
            }
        }

        // Pressing wins over everything, so clicking the item that already has
        // the focus still reads as a press.
        assert_eq!(pressed.ink, ITEM_INK_STRONG);
        assert_eq!(pressed.outline, OUTLINE_INK);
        assert_eq!(item_look(true, true, true, true).outline, OUTLINE_INK);

        // Nothing at all is drawn round an item at rest, which is what "no
        // bubbles" comes to; the primary action wears the accent, faintly; and
        // the three states a player needs feedback for are all more definite
        // than that, in the order a player would expect them.
        assert_eq!(rest.outline.alpha, 0.0);
        assert!(primary.outline.alpha > 0.0, "the primary has no outline");
        assert!(hovered.outline.alpha > 0.0 && hovered.outline.alpha < focused.outline.alpha);
        assert!(focused.outline.alpha > primary.outline.alpha);
        assert!(pressed.outline.alpha > primary.outline.alpha);

        // Legibility: every ink clears AA (4.5:1) against the scrim, which is
        // what a label sits on now that the fills are gone. That is the scrim's
        // own colour — the darkest ground the interface has, and where the
        // reflection behind it is dark. Over the brighter parts of a reflection
        // the scrim is a curtain of about half opacity or more, and the frame
        // measurements in the README are taken over a real one.
        for look in looks {
            let ratio = contrast_ratio(look.ink, SCRIM_INK);
            assert!(
                ratio >= 4.5,
                "{look:?} only reaches {ratio:.2}:1 against the scrim"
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
        assert_eq!(scale, Vec3::splat(CASE_SCALE));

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
        // A case turned by hand sweeps a circle around its centre, and tilting it
        // makes that circle much bigger — a case laid over by the full
        // `DRAG_PITCH_LIMIT` reaches 1.04 m, against the 0.68 m of a case merely
        // turned — so the turn alone is not enough to test. This sweeps both, a
        // degree at a time.
        let (hero, _, hero_scale) = case_layout(0.0);
        let (neighbour, neighbour_rot, neighbour_scale) = case_layout(1.0);
        let neighbour_turn = neighbour_rot.to_euler(EulerRot::YXZ).0;
        let neighbour_half = Vec2::new(CASE_W, CASE_D) * 0.5 * neighbour_scale.x;
        let neighbour_box = (
            Vec2::new(neighbour.x, neighbour.z),
            neighbour_half,
            neighbour_turn,
        );

        for yaw_step in -180..=180 {
            let yaw = yaw_step as f32 * PI / 180.0;
            for pitch_step in -18..=18 {
                let pitch = pitch_step as f32 / 18.0 * DRAG_PITCH_LIMIT;
                // A tilt about a horizontal axis swings the case's height into
                // its depth, so the footprint spreads front-to-back and not
                // sideways.
                let (sin, cos) = pitch.sin_cos();
                let half = Vec2::new(
                    CASE_W * 0.5,
                    CASE_H * 0.5 * sin.abs() + CASE_D * 0.5 * cos.abs(),
                ) * hero_scale.x;
                let hero_box = (Vec2::new(hero.x, hero.z), half, yaw);

                assert!(
                    !boxes_overlap(hero_box, neighbour_box),
                    "turned {:+.0} degrees and tilted {:+.0}, the case cuts into its neighbour",
                    yaw.to_degrees(),
                    pitch.to_degrees()
                );
            }
        }

        // Why that holds at every angle: the two cases are further apart than
        // their half widths add up to, so the X axis separates them whatever the
        // other axes are doing. It is the ten-metre arc that buys this — at nine
        // metres the two only separated front-to-back, and the tilt ate that.
        let neighbour_half_x = neighbour_half.x * neighbour_turn.cos().abs()
            + neighbour_half.y * neighbour_turn.sin().abs();
        let gap = (neighbour.x - hero.x).abs() - (CASE_W * 0.5 * hero_scale.x + neighbour_half_x);
        assert!(
            gap > 0.25,
            "only {gap:.2} m of clearance between the selection and its neighbour"
        );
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
        assert!((right_scale.x - (1.0 - SCALE_FALLOFF) * CASE_SCALE).abs() < 1e-6);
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
            assert!(scale.x >= 0.55 * CASE_SCALE);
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

    #[test]
    fn every_layer_of_the_outline_is_lit_and_faded() {
        for layer in OUTLINE_LAYERS {
            let material = outline_material(layer.fade);

            // Front faces culled, and not double sided: this is what turns a grown
            // shell into a rim, and what keeps it from covering the case it is round.
            assert_eq!(material.cull_mode, Some(Face::Front));
            assert!(!material.double_sided);

            // It carries its own light and nothing else, and that light is the accent
            // turned up far enough for the bloom pass to see once the layers have
            // stacked — which the test below asks about.
            assert_eq!(material.reflectance, 0.0);
            assert_eq!(material.emissive, OUTLINE_EMISSIVE);

            // Laid over the space around the case rather than painted on it, which is
            // what lets the layers stack into a fade rather than a flat band.
            assert_eq!(material.alpha_mode, AlphaMode::Blend);
            assert_eq!(material.base_color, Color::srgba(0.0, 0.0, 0.0, layer.fade));
            assert!(
                material.base_color.alpha() < 1.0,
                "a layer that does not fade is an opaque one"
            );
            assert!(
                layer.of > 0.0 && layer.of <= 1.0,
                "a layer reaches {:.2} of the outline's width",
                layer.of
            );
        }
        // Thinner than the four pixels it was — a metre is 162 px at the depth the
        // selection stands at — but not so thin it disappears between two pixels.
        let px = OUTLINE_METRES * 162.0;
        assert!(
            (2.0..3.0).contains(&px),
            "the stroke is {px:.1} px across, which is not thinner"
        );
    }

    #[test]
    fn the_outline_is_heaviest_at_the_case_and_faintest_at_its_edge() {
        // None of this makes the outline thicker than it was: the widest layer
        // reaches exactly OUTLINE_METRES out and nothing reaches further.
        let farthest = OUTLINE_LAYERS.iter().fold(0.0f32, |far, l| far.max(l.of));
        assert!(
            (farthest - 1.0).abs() < 1e-6,
            "the outline reaches {farthest} of the width it is allowed"
        );

        // And it fades the way round it is meant to: never lighter on the way out.
        // Steps of an eighth, because the layers land on quarters. The first step
        // is measured against 1.0, which the stroke can only ever be lighter than.
        let mut previous = 1.0;
        for step in 0..=8 {
            let across = step as f32 / 8.0;
            let coverage = outline_coverage(across);
            assert!(
                coverage <= previous + 1e-6,
                "the outline lightens at {across:.3} of the way out"
            );
            previous = coverage;
        }

        // Heavy where it meets the case and faint where it lets go of it: an
        // outline that ended as strongly as it started is the flat band this was.
        let at_the_case = outline_coverage(0.0);
        let at_the_edge = outline_coverage(0.99);
        assert!(
            at_the_case > 0.7,
            "the stroke starts at {at_the_case:.2} of the accent, which is thin"
        );
        assert!(
            at_the_edge < 0.3,
            "the stroke ends at {at_the_edge:.2} of the accent, which is not faint"
        );
        assert!(
            at_the_case > at_the_edge * 2.0,
            "the fade is only {:.1} times over the stroke",
            at_the_case / at_the_edge
        );

        // The heavy end still has to clear 1.0 of blue, or the bloom pass never
        // sees the outline at all — which is the brightness the flat stroke had,
        // at the place along it that matters.
        let lit = OUTLINE_EMISSIVE.blue * at_the_case;
        assert!(
            lit > 1.0,
            "the stroke puts only {lit:.2} of blue against the case"
        );
    }

    #[test]
    fn the_outline_is_the_same_width_all_the_way_round() {
        // What the grown shell adds to the case, in metres: it has to come out at
        // twice OUTLINE_METRES — that much on each half extent — on every axis,
        // which is the whole reason the scale is worked out one axis at a time. A
        // single number for all three would lay centimetres of outline across the
        // front and back of a case and millimetres along its edges.
        for scale in [Vec3::splat(CASE_SCALE), Vec3::splat(CASE_SCALE * 0.6)] {
            let grown = scale * outline_scale(scale, OUTLINE_METRES);
            // Each axis in turn: the case's own extent, the scale the fan gave it,
            // and the scale its outline wears.
            for (extent, plain, outlined) in [
                (CASE_W, scale.x, grown.x),
                (CASE_H, scale.y, grown.y),
                (CASE_D, scale.z, grown.z),
            ] {
                let added = extent * outlined - extent * plain;
                assert!(
                    (added - 2.0 * OUTLINE_METRES).abs() < 1e-5,
                    "the outline is {added:.5} m across, not {}",
                    2.0 * OUTLINE_METRES
                );
            }
        }

        // And the three axes are the right way round: the thin one needs the most
        // growth to gain the same millimetres, and the wide one the least.
        let scale = Vec3::splat(CASE_SCALE);
        let grown = scale * outline_scale(scale, OUTLINE_METRES);
        assert!(grown.z > grown.x, "the thin axis should grow the most");
        assert!(grown.x > grown.y, "and the wide one more than the tall one");
    }

    #[test]
    fn an_icon_outline_grows_the_icon_by_its_own_thickness() {
        const SIDE: usize = 32;
        const BOX: f32 = ICON_SIZE + 2.0 * ICON_OUTLINE_PX;
        let fill = icon_texture(Icon::Details);
        let outline = icon_outline_texture(Icon::Details);
        let fill = fill.data.as_chunks::<4>().0;
        let outline = outline.data.as_chunks::<4>().0;

        // How far the shape reaches from the middle of its texture, in texture
        // pixels. Both textures are 32 px across, but they are shown over boxes of
        // different sizes, so the two have to be brought onto the screen before
        // they can be compared: a texture pixel is 18/32 of a screen pixel on the
        // icon and 22/32 on its outline.
        let middle = SIDE as f32 / 2.0;
        let reach = |pixels: &[[u8; 4]]| {
            let mut farthest = 0.0f32;
            for (i, pixel) in pixels.iter().enumerate() {
                if pixel[3] > 8 {
                    let (x, y) = (i % SIDE, i / SIDE);
                    farthest = farthest
                        .max((x as f32 + 0.5 - middle).abs())
                        .max((y as f32 + 0.5 - middle).abs());
                }
            }
            farthest
        };
        let grown = reach(outline) / SIDE as f32 * BOX - reach(fill) / SIDE as f32 * ICON_SIZE;
        assert!(
            (grown - ICON_OUTLINE_PX).abs() < 0.5,
            "the outline grew the icon by {grown:.2} px, not {ICON_OUTLINE_PX}"
        );

        // Growing a shape can only cover more of it, and the corners stay clear:
        // the grown shape just reaches the edge of its own texture, which is what
        // stops the outline being cropped.
        let covered = |pixels: &[[u8; 4]]| pixels.iter().filter(|pixel| pixel[3] > 128).count();
        assert!(covered(outline) > covered(fill));
        for corner in [0, SIDE - 1, (SIDE - 1) * SIDE, SIDE * SIDE - 1] {
            assert_eq!(outline[corner][3], 0, "the outline reaches a corner");
        }
    }

    #[test]
    fn a_held_direction_waits_then_speeds_up() {
        // Nothing at all for the first moment, so a tap is one case and no more.
        assert_eq!(held_scroll_rate(0.0), 0.0);
        assert_eq!(held_scroll_rate(SCROLL_DELAY - 0.01), 0.0);
        assert_eq!(held_scroll_rate(SCROLL_DELAY), SCROLL_START_RATE);

        // Then it climbs, never dipping, up to the full rate and no further.
        let mut previous = SCROLL_START_RATE;
        for step in 0..=200 {
            let rate = held_scroll_rate(SCROLL_DELAY + SCROLL_RAMP * step as f32 / 100.0);
            assert!(rate >= previous - 1e-6, "the ramp dips at step {step}");
            previous = rate;
        }
        assert_eq!(
            held_scroll_rate(SCROLL_DELAY + SCROLL_RAMP),
            SCROLL_MAX_RATE
        );
        assert_eq!(held_scroll_rate(60.0), SCROLL_MAX_RATE);

        // A direction held for one frame moves nothing through the repeat: the
        // arrow key's own press is what moves that one case.
        let mut state = ScrollRepeat::default();
        assert_eq!(held_scroll_steps(&mut state, 1, 1.0 / 60.0), 0);

        // Held, it moves — and the longer it is held the further it gets, which
        // is the whole point of the ramp.
        let frames = |seconds: f32| {
            let mut state = ScrollRepeat::default();
            let mut moved = 0;
            for _ in 0..(seconds * 60.0) as i32 {
                moved += held_scroll_steps(&mut state, 1, 1.0 / 60.0);
            }
            moved
        };
        let short = frames(0.6);
        let long = frames(2.0);
        assert!(short >= 1, "holding for 0.6 s moved nothing");
        assert!(long > short * 4, "2 s moved {long}, 0.6 s moved {short}");
        // Two seconds crosses a twelve-case library at least twice over: 0.35 s
        // of nothing, then 1.1 s of ramp averaging 16.5/s, then 0.55 s at 26/s.
        assert!(long >= 25, "two seconds only moved {long} cases");

        // The other way moves the other way, and letting go forgets the timer
        // rather than banking the ramp up for the next press.
        let mut state = ScrollRepeat::default();
        assert!(held_scroll_steps(&mut state, -1, 0.5) < 0);
        assert_eq!(held_scroll_steps(&mut state, 0, 0.5), 0);
        assert_eq!(state.held, 0.0);
        assert_eq!(state.direction, 0);
    }

    #[test]
    fn the_wheel_moves_one_case_per_notch() {
        // A wheel reports lines: one notch up is 1.0, and it goes back through
        // the library, the way a wheel up does everywhere else.
        let mut carried = 0.0;
        assert_eq!(wheel_steps(&mut carried, 1.0), -1);
        assert_eq!(wheel_steps(&mut carried, -1.0), 1);
        assert_eq!(carried, 0.0);

        // A touchpad's fractions of a notch add up instead of being discarded.
        let mut carried = 0.0;
        assert_eq!(wheel_steps(&mut carried, 0.4), 0);
        assert_eq!(wheel_steps(&mut carried, 0.4), 0);
        assert_eq!(wheel_steps(&mut carried, 0.4), -1);
        assert!(
            carried > 0.0 && carried < WHEEL_STEP,
            "the leftover should be kept: {carried}"
        );

        // However hard the wheel is spun, one frame cannot cross more than a few
        // cases, and nothing is left banked up to keep the row moving after it.
        let mut carried = 0.0;
        assert_eq!(wheel_steps(&mut carried, 500.0), -WHEEL_MAX_STEPS);
        assert_eq!(carried, 0.0);

        // Nonsense from a driver is ignored rather than panicking on the cast.
        let mut carried = 0.0;
        assert_eq!(wheel_steps(&mut carried, f32::NAN), 0);
        assert_eq!(wheel_steps(&mut carried, f32::INFINITY), 0);
        assert_eq!(carried, 0.0);
    }
}
