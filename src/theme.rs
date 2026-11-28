//! Every number that decides how this looks, in one place.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::prelude::*;
use std::f32::consts::PI;

use crate::gamecube::*;
use crate::library::*;

/// How many cases are laid out in the arc.
pub(crate) const CASE_COUNT: usize = GAMES.len();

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
pub(crate) const ARC_STEP: f32 = 0.16;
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
pub(crate) const ARC_RADIUS: f32 = 10.0;
/// Beyond this angle cases stop fanning and simply recede into the distance, so
/// a long list never wraps around behind the camera.
///
/// 69 degrees. Past a quarter turn a case is showing more edge than cover, and
/// past this limit the cases behind one another are hidden by it anyway. It
/// falls at 7.5 steps of [`ARC_STEP`], which is past the last case the window
/// shows, so it never cuts the visible row short.
pub(crate) const ARC_MAX_ANGLE: f32 = 1.2;
/// Extra depth per step once the fan has reached its limit.
pub(crate) const ARC_RECEDE: f32 = 0.6;

/// Vertical field of view of the camera, in radians. [`visible_cases`] needs it
/// to know how wide the window is in world terms.
pub(crate) const CAMERA_FOV: f32 = std::f32::consts::FRAC_PI_4;
/// Size of a case, as a fraction of a real one (1.35 x 1.90 x 0.14 m).
///
/// Nine tenths. concept-art/1.png draws its cases 0.383 of the frame tall where
/// a real case at this camera distance comes out at 0.427, and that difference
/// is the room the title and the action row get underneath: the cases are
/// shorter, the floor line stays where it is, and the row as a whole sits lower
/// in the frame. Only the case's world size changes; the mesh, and so the
/// artwork's proportions, are untouched.
pub(crate) const CASE_SCALE: f32 = 0.9;
/// Height of the camera above the floor.
///
/// A case is centred on the origin, so its middle sits at world Y 0 and the
/// camera is below it: the row is seen slightly from underneath, the way boxes
/// on a table are. Solved so the row lands where concept-art/1.png puts it —
/// its cases' bottoms 58.7% of the way down the frame and their tops at 20.4%,
/// which with [`CASE_SCALE`] and this camera distance is a band 0.383 of the
/// frame tall, against the concept art's own 360 px of 941.
pub(crate) const CAMERA_Y: f32 = -0.47;
/// The camera's Z. Its depth to the *selected* case is this minus
/// [`SELECT_FORWARD`], and that is the distance the case is sized against.
pub(crate) const CAMERA_Z: f32 = 5.82;
/// Depth of field: the widest blur a case can pick up, in pixels.
///
/// The focal distance is the selected case's own depth, so the row behind it
/// blurs with distance; this is the ceiling on that. Six pixels is a background
/// that reads as out of focus without the cases either side of the selection
/// turning to mush — and it is a number worth trying rather than a taste, which
/// is why the debug popup can move it.
pub(crate) const BLUR_COC_PX: f32 = 6.0;
/// How far in front of the arc the selected case sits.
///
/// The selected case standing proud of the row is what a coverflow looks like,
/// and it is also what keeps a case turned by hand off its neighbours. At
/// [`ARC_RADIUS`] the two cases separate on the X axis alone — 1.59 m of spacing
/// against 1.19 m of combined half widths — so this is no longer load-bearing
/// for that; it holds the selection in front of the row at rest, and leaves
/// 0.45 m of depth clearance on top of the room the fan already has.
pub(crate) const SELECT_FORWARD: f32 = 0.45;
/// Scale falloff per step away from the selection.
pub(crate) const SCALE_FALLOFF: f32 = 0.045;
/// World Y of the mirror floor: the bottom of a case at [`CASE_SCALE`], plus a
/// hair, so the reflection starts just below the case rather than at it.
pub(crate) const FLOOR_Y: f32 = -CASE_H * 0.5 * CASE_SCALE - 0.015;

/// Thickness of the outline around the selected case, in metres.
///
/// Two and a half pixels at the depth the selection stands at, which is where it
/// is measured from: a metre is 162 px there, so 0.016 m is 2.6 of them. It was
/// four pixels, and four pixels of a saturated accent round a case reads as a
/// line drawn on the picture rather than as light catching its edge. Held in
/// world units rather than pixels so that the stroke is the same width all the
/// way round a case that is taller than it is wide, and so that it stays put
/// when the fan scales a case down.
pub(crate) const OUTLINE_METRES: f32 = 0.016;
/// The accent: the colour the concept art gives the thing it is pointing at.
///
/// One colour for all of it — the outline round the selected case, the stroke
/// round a focused action's label and icon, and the primary action's own label —
/// so that "this is the one" reads the same everywhere in the frame.
pub(crate) const OUTLINE_INK: Srgba = Srgba::new(0.45, 0.66, 1.0, 1.0);
/// How much brighter than the accent the case's outline burns on screen.
///
/// Above 1.0 on purpose: the camera is HDR and carries `Bloom::NATURAL`, and an
/// edge that never clears 1.0 stays a hard blue line instead of glowing. 2.2 puts
/// the blue channel a little past 2 where the outline is, which is where the bloom
/// pass starts to take an interest — and with [`OUTLINE_FADE`] laid over it the
/// screen sees about half of that, so the rim breathes rather than glows.
pub(crate) const OUTLINE_GAIN: f32 = 2.2;
/// The case outline's own colour and brightness: the accent, turned up.
pub(crate) const OUTLINE_EMISSIVE: LinearRgba = LinearRgba::new(
    OUTLINE_INK.red * OUTLINE_GAIN,
    OUTLINE_INK.green * OUTLINE_GAIN,
    OUTLINE_INK.blue * OUTLINE_GAIN,
    OUTLINE_INK.alpha,
);
/// One layer of the case's outline: how far out it reaches, and how much of the
/// accent it lays down along the way.
#[derive(Clone, Copy)]
pub(crate) struct OutlineLayer {
    /// How much of [`OUTLINE_METRES`] this layer reaches, as a fraction of it.
    pub(crate) of: f32,
    /// How much of the accent it puts on the screen there, where 1.0 is opaque.
    pub(crate) fade: f32,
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
pub(crate) const OUTLINE_LAYERS: [OutlineLayer; 4] = [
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
pub(crate) const TEXT_OUTLINE_PX: f32 = 1.5;
/// The eight ways a text outline is drawn out from its words, as fractions of
/// [`TEXT_OUTLINE_PX`].
///
/// Eight rather than four, so the stroke has no gaps where a glyph runs
/// diagonally: Bevy 0.15 has no text stroke, and copies of the same words pushed
/// out in a ring are what it has instead.
pub(crate) const TEXT_OUTLINE_OFFSETS: [(f32, f32); 8] = [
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
pub(crate) const ICON_SIZE: f32 = 18.0;
/// Thickness of an icon's outline, in pixels. An icon grows by this on every
/// side, so an 18 px icon is drawn inside a 22 px box.
pub(crate) const ICON_OUTLINE_PX: f32 = 2.0;

/// Folder under `assets/` holding one directory per game's sleeve.
pub(crate) const SLEEVE_DIR: &str = "textures/gamecube";
/// The sleeve itself, laid flat as `back | spine | front`.
pub(crate) const SLEEVE_FILE: &str = "wrap.jpg";
/// The sidecar saying where each panel sits in that sleeve.
pub(crate) const SLEEVE_UV_FILE: &str = "wrap.uv";

/// The menu typeface, relative to `assets/`.
///
/// Poppins is a geometric sans whose circular letterforms sit closest to the
/// GameCube's rounded UI type of the free families that ship separate weights
/// (Quicksand is the nearest match in style, but only ships as a variable font,
/// which Bevy would render at one weight). Both files are SIL Open Font
/// License, so they live in the repository beside their licence text, and the
/// packaging script copies them out with the sleeves.
pub(crate) const FONT_REGULAR: &str = "fonts/Poppins-Regular.ttf";
pub(crate) const FONT_BOLD: &str = "fonts/Poppins-Bold.ttf";

/// Radians of turn per pixel of horizontal drag: half a turn takes about 420
/// pixels, roughly a third of the window.
pub(crate) const DRAG_YAW_PER_PIXEL: f32 = PI / 420.0;
/// Radians of tilt per pixel of vertical drag.
pub(crate) const DRAG_PITCH_PER_PIXEL: f32 = PI / 900.0;
/// How far a case may be tilted up or down, in radians.
pub(crate) const DRAG_PITCH_LIMIT: f32 = 0.9;

/// How quickly a case settles into place, in e-folds per second: the fraction of
/// the remaining distance covered each frame is `1 - e^(-rate * dt)`, so the
/// motion is identical at any frame rate.
pub(crate) const SETTLE_RATE: f32 = 10.0;
/// The same, while a case is being turned by hand. Faster than [`SETTLE_RATE`]
/// so the case does not trail the cursor, but still eased — snapping it exactly
/// onto every mouse delta made the turn feel notchy.
pub(crate) const DRAG_SETTLE_RATE: f32 = 20.0;

/// How far a stick must be pushed before it counts as a push at all.
pub(crate) const STICK_DEADZONE: f32 = 0.5;
/// Radians per second of turn **and** of tilt at full right-stick deflection.
///
/// One rate for both axes: turning the case and tipping it should feel the same,
/// and the tilt used to lag behind the turn because it had a lower rate of its
/// own. 60% up on the first pass, which felt sluggish for swinging a case round
/// to its back.
pub(crate) const STICK_RATE: f32 = 3.8;

/// How long a direction has to be held before it starts repeating, in seconds.
///
/// Without a delay a held key would run away the instant it was touched; with
/// one, a tap moves exactly one case and holding still means "keep going".
pub(crate) const SCROLL_DELAY: f32 = 0.35;
/// Steps a second a held direction moves when it starts repeating, and the rate
/// it climbs to.
///
/// Crossing a twelve-case library a case at a time is eleven presses, so holding
/// left or right has to get somewhere: this crosses the whole library in under a
/// second once it is up to speed, from a start slow enough to stop on a case.
pub(crate) const SCROLL_START_RATE: f32 = 7.0;
pub(crate) const SCROLL_MAX_RATE: f32 = 26.0;
/// How long the climb from the first rate to the second takes, in seconds.
pub(crate) const SCROLL_RAMP: f32 = 1.1;
/// How far the wheel has to turn to move one case: one notch, which is what a
/// mouse wheel reports as a line. A touchpad reports fractions of that, and they
/// add up to a step rather than being thrown away.
pub(crate) const WHEEL_STEP: f32 = 1.0;
/// The most cases one frame of wheel movement can cross, however hard the wheel
/// is spun, so a jumpy driver cannot teleport the row.
pub(crate) const WHEEL_MAX_STEPS: i32 = 3;

/// Margin from the edge of the frame to the interface, on all four sides.
pub(crate) const HUD_MARGIN: f32 = 30.0;
/// Padding inside the platform badge.
pub(crate) const BADGE_PADDING: f32 = 14.0;
/// Where the first line of interface text starts, measured from the frame edge.
pub(crate) const HUD_TEXT_INSET: f32 = HUD_MARGIN + BADGE_PADDING;
/// Height of the scrim behind the title card.
pub(crate) const SCRIM_HEIGHT: f32 = 290.0;
/// How dark the scrim is at the bottom of the frame.
pub(crate) const SCRIM_DEPTH: f32 = 0.72;

/// Colour of the scrim behind the title card, and so the darkest ground any of
/// the interface's ink sits on. Named, because the contrast checks are made
/// against a known colour rather than a guess.
pub(crate) const SCRIM_INK: Srgba = Srgba::new(2.0 / 255.0, 3.0 / 255.0, 10.0 / 255.0, 1.0);

/// An action's label and icon at rest.
///
/// There is no fill behind them any more: concept-art/1.png draws the actions as
/// bare icon-and-label pairs sitting on the scrim, with a hairline rule between
/// them, and a filled rounded action around each one read as a button floating
/// over the artwork rather than as part of the interface.
pub(crate) const ITEM_INK: Srgba = Srgba::new(0.86, 0.90, 0.99, 1.0);
/// The same, while the pointer, a key or a pad is on it.
pub(crate) const ITEM_INK_STRONG: Srgba = Srgba::new(0.97, 0.98, 1.0, 1.0);
/// The rule under an item with the focus, which is the only cue a player with a
/// pad and no pointer gets.
pub(crate) const ITEM_RING: Srgba = Srgba::new(0.60, 0.76, 1.0, 0.95);
/// The hairline rule between two actions.
pub(crate) const SEPARATOR_INK: Srgba = Srgba::new(0.72, 0.79, 0.95, 0.22);
