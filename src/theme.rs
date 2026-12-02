//! Every number that decides how this looks, in one place.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::prelude::*;
use std::f32::consts::PI;

use crate::gamecube::*;

// How many cases are laid out in the arc is not a constant any more: the row
// holds one console's library, and how many cases that is depends on which
// console is showing. Everything that needs the count reads it from
// `CurrentConsole` in `library`.

/// Angle between neighbouring cases along the arc, in radians.
///
/// This is what sets how many cases fit on screen, and — because a case's size
/// in pixels and the spacing between cases both depend on the field of view
/// rather than on the window — the count then grows with the window's width on
/// its own, with no aspect arithmetic here.
///
/// 0.065 rad, which is 3.7 degrees between neighbours: dense enough that the
/// whole library fits in the frame at 16:9 and at 4:3, so the row is never
/// cut short by the window. At this spacing neighbouring cases overlap on
/// screen the way a coverflow's do, and what keeps the selection clear of its
/// neighbours is [`SELECT_FORWARD`] standing it out of the arc, not the
/// spacing.
pub(crate) const ARC_STEP: f32 = 0.065;
/// Radius of the arc the cases sit on.
///
/// Eighteen metres. The arc decides both how far the row reaches and how fast it
/// shrinks: a short radius curls the cases away and back towards the middle,
/// which piles them up against the selection. At eighteen metres with
/// [`ARC_STEP`] the row is nearly a straight line seen from the middle — the
/// first neighbour's centre is 1.17 m out and only 0.04 m deeper — which is what
/// a shelf of cases side by side looks like, and it is what lets the whole
/// library sit in the frame at a spacing this tight.
///
/// The clearance a case turned by hand needs comes from [`SELECT_FORWARD`]
/// instead: the selection stands a metre in front of the arc, which is more than
/// the 1.04 m circle a case laid over by the full [`DRAG_PITCH_LIMIT`] sweeps.
pub(crate) const ARC_RADIUS: f32 = 18.0;
/// Beyond this angle cases stop fanning and simply recede into the distance, so
/// a long list never wraps around behind the camera.
///
/// 69 degrees. Past a quarter turn a case is showing more edge than cover, and
/// past this limit the cases behind one another are hidden by it anyway. It
/// falls at 7.5 steps of [`ARC_STEP`], which is past the last case the window
/// shows, so it never cuts the visible row short.
pub(crate) const ARC_MAX_ANGLE: f32 = 1.2;
/// How much of the arc's own angle a case is turned by.
///
/// The turn and the spacing are normally the same number: a case one step along the
/// arc is turned by exactly one step's worth of angle, which is what a fan drawn on
/// a circle does. This leans on that without touching it — the positions still come
/// from [`ARC_STEP`] alone, so the row is no wider and no case moves, and only the
/// facing changes. At 1.5 a case three steps out is turned 16.7 degrees rather than
/// 11.2, and the neighbours are turned enough to read as angled rather than as flat.
pub(crate) const ARC_YAW_GAIN: f32 = 6.0;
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
/// How far in front of the arc the selected case sits.
///
/// The selected case standing proud of the row is what a coverflow looks like,
/// and with the row as tight as [`ARC_STEP`] makes it, it is also the only thing
/// keeping a case turned by hand off its neighbours: a case laid over by the full
/// [`DRAG_PITCH_LIMIT`] sweeps a circle of 1.04 m, and this puts the selection a
/// metre clear of the arc in front of it.
pub(crate) const SELECT_FORWARD: f32 = 1.0;
/// Scale falloff per step away from the selection.
pub(crate) const SCALE_FALLOFF: f32 = 0.045;
/// World Y of the mirror floor: the bottom of a case at [`CASE_SCALE`], plus a
/// hair, so the reflection starts just below the case rather than at it.
///
/// It is the plane the *centred* case is reflected in. The fan's cases are scaled down and
/// so stand higher, and are reflected in `reflection_floor` instead — the same plane lifted
/// to meet each of their own feet.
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
/// The *interface's* accent — the stroke round an action while it is being
/// pressed, which is the only time the interface raises its voice — and the glow
/// round the selected case, below: one blue, because the case is meant to read as
/// part of the interface rather than as something lit by a lamp of its own.
pub(crate) const OUTLINE_INK: Srgba = Srgba::new(0.22, 0.55, 1.0, 1.0);
/// The colour of the glow round the selected case: plain white.
pub(crate) const GLOW_INK: Srgba = Srgba::new(0.42, 0.70, 1.0, 1.0);
/// How much brighter than the ink the case's glow burns on screen.
///
/// Above 1.0 on purpose: the camera is HDR and carries a thresholded bloom, and a
/// glow that never clears 1.0 stays a hard line instead of spilling. 2.2 puts green
/// and blue past 1 where the glow is, which blooms as blue light rather than as white.
pub(crate) const OUTLINE_GAIN: f32 = 1.1;
/// The glow's own colour and brightness: white, turned up.
pub(crate) const OUTLINE_EMISSIVE: LinearRgba = LinearRgba::new(
    GLOW_INK.red * OUTLINE_GAIN,
    GLOW_INK.green * OUTLINE_GAIN,
    GLOW_INK.blue * OUTLINE_GAIN,
    GLOW_INK.alpha,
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
/// How many layers the glow round the selection is drawn with.
///
/// The stroke is [`OUTLINE_METRES`] wide in the world, which is only a couple of pixels at the row's
/// distance but many times that where the details put a case: four layers there was a step every
/// few pixels, and a step every few pixels is a step — the glow read as a handful of rings round a
/// box. Twelve puts a layer under the pixel it covers, which is what makes the falloff a gradient.
///
/// Six on a phone. Each layer is a blended copy of the whole case at whatever size the view has
/// drawn it, so in the detail view — where the case fills half the frame — twelve of them is twelve
/// near-fullscreen blends, and that is where that view's frames were going. Six is still a falloff
/// rather than rings; eight would be better and is worth trying on a device that can hold sixty.
pub(crate) const OUTLINE_LAYERS_COUNT: usize = if MOBILE { 6 } else { 12 };

/// How much of the accent the layers put down between them right at the case.
///
/// The light piles up against the case and thins towards the outer edge, and this is the pile: what
/// every layer reaching that far leaves showing, one minus the product of what they leave.
///
/// 0.95 rather than the 0.82 the four-layer glow came to, because finer layers cost light: twelve
/// layers carrying a seventh of the accent each step the same way four carrying a fifth did, and
/// the peak measured a third dimmer for it — which is the difference between a glow and a grey
/// band, and what it looked like. Raising the *emissive* to compensate was tried and measured
/// worse, so the pile is where the brightness belongs: what the layers add up to, not how hot each
/// one burns.
pub(crate) const OUTLINE_INNER_ALPHA: f32 = 0.95;

/// The layers the glow is drawn in, from its outer edge inwards — worked out rather than written
/// down.
///
/// A grown shell on its own is one flat band, so its stroke stops dead at its own edge and reads as
/// a line drawn on the picture. Stacking shells that reach different distances outward turns that
/// band into a ramp: every layer spans the whole distance from the case's silhouette out to its own
/// edge, so the light piles up against the case and thins towards the outer edge. The layer whose
/// shell reaches `k` twelfths of the stroke covers everything from the case out to there, and the
/// layers stack, so what the eye sees at any distance is whatever the layers reaching that far have
/// put down between them — and it is *that* running total which has to be smooth, not the
/// individual fades.
///
/// So the layers are chosen from the total rather than the other way round: the total runs from
/// [`OUTLINE_INNER_ALPHA`] at the case down to its twelfth part at the stroke's edge, in equal
/// steps, and each layer carries the alpha that takes the total there from what the layers inside it
/// already put down. Equal steps of a total is a step of about seven per cent of the accent per
/// layer; the four layers this used to be stepped by a fifth each, which is what the rings were.
pub(crate) const fn outline_layers() -> [OutlineLayer; OUTLINE_LAYERS_COUNT] {
    let mut layers = [OutlineLayer { of: 0.0, fade: 0.0 }; OUTLINE_LAYERS_COUNT];
    let mut inside = 0.0;
    let mut index = 0;
    while index < OUTLINE_LAYERS_COUNT {
        // The first layer reaches the whole stroke and the last only its own twelfth of it, so the
        // shells nest from the edge inwards.
        let of = 1.0 - index as f32 / OUTLINE_LAYERS_COUNT as f32;
        // Where the running total should be by the time this layer has been laid over the ones
        // inside it: equal steps from the edge in to the case.
        let total = OUTLINE_INNER_ALPHA * (index + 1) as f32 / OUTLINE_LAYERS_COUNT as f32;
        // And the alpha that gets it there from where it was.
        layers[index] = OutlineLayer {
            of,
            fade: 1.0 - (1.0 - total) / (1.0 - inside),
        };
        inside = total;
        index += 1;
    }
    layers
}

/// The layers the case's outline is drawn in, from its outer edge inwards. See [`outline_layers`].
pub(crate) const OUTLINE_LAYERS: [OutlineLayer; OUTLINE_LAYERS_COUNT] = outline_layers();
/// How far a text shadow's copies sit from the words they shadow, in pixels.
pub(crate) const TEXT_SHADOW_PX: f32 = 1.1;
/// How much of the shadow's ink each of the eight copies lays down.
///
/// Eight copies at this alpha overlap into something that reads as a soft edge
/// rather than as eight copies of the words: the core of the shadow comes out
/// around 0.7 where they all land together, and the outside of the cluster fades
/// as fewer of them cover it. Bevy 0.15 has no blur, so a cluster of copies is
/// what a soft shadow is here — the same trick the text stroke used, spread out
/// and dimmed instead of tight and solid.
pub(crate) const TEXT_SHADOW_ALPHA: f32 = 0.14;
/// Where a text shadow's eight copies sit, as fractions of [`TEXT_SHADOW_PX`].
///
/// Low and to the right, the way a shadow falls, and spread wide enough that the
/// eight of them together are a halo rather than a rim.
pub(crate) const TEXT_SHADOW_OFFSETS: [(f32, f32); 8] = [
    (-1.5, -0.4),
    (-0.6, -1.0),
    (0.6, -0.6),
    (-1.0, 0.5),
    (0.0, 1.0),
    (1.0, 1.6),
    (1.6, 1.0),
    (2.1, 2.1),
];
/// How big an icon is drawn, in pixels, and — since an icon's outline is grown
/// from its own shape — the size its outline texture is built around.
///
/// 32 px, and it was [`PROMPT_SIZE`] too until the prompts went up a step: a prompt and
/// the icon beside it are read as one pair, and a row where one is twice the other reads
/// as two rows. What keeps the pair together now is that they are within a few pixels of
/// each other rather than equal — and an icon cannot simply follow the prompts up, because
/// an icon is a 32 px file shown at its own size, where a prompt is a 128 px square that
/// can be cut down to anything. The masks are drawn at 64 px and resampled down, so there
/// are texels to spare if the icons are ever redrawn larger.
pub(crate) const ICON_SIZE: f32 = 32.0;
/// Thickness of an icon's outline, in pixels. An icon grows by this on every
/// side, so a 32 px icon is drawn inside a 36 px box.
pub(crate) const ICON_OUTLINE_PX: f32 = 2.0;
/// Size of a hotkey prompt on screen, in pixels.
///
/// The prompts ship as 128 px squares. It was 32 — a 4:1 downscale, which is a clean one —
/// and it is 36, because beside `LABEL_SIZE` words the caps came out smaller than the text
/// they sit next to. 128/36 is 3.6:1, which is *not* a clean one, and that is the whole of
/// why prompts are resampled on the way in rather than simply loaded: 3.6 is not a mip
/// level, so a sampler can only blend the levels either side of it, and the caps came out
/// soft however that blend was built. `prompts::downscale_to` cuts each picture to the size
/// this constant asks for instead — a logical size, so a window at 200% gets 72 — which puts
/// one texel under one pixel and needs no filtering at all.
pub(crate) const PROMPT_SIZE: f32 = 36.0;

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
pub(crate) const FONT_REGULAR: &str = "fonts/Nunito-Regular.ttf";
pub(crate) const FONT_BOLD: &str = "fonts/Nunito-Bold.ttf";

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
/// The rate the climb tops out at: forty cases a second. It is also the ceiling every
/// input is held to — [`SCROLL_MIN_INTERVAL`] is this rate written as a period.
pub(crate) const SCROLL_MAX_RATE: f32 = 40.0;
/// How long the climb from the first rate to the second takes, in seconds.
pub(crate) const SCROLL_RAMP: f32 = 1.1;
/// The fastest the selection may move, whatever the input: the gap between steps at
/// [`SCROLL_MAX_RATE`], about one case every 25 ms. Derived from the rate so the two cannot
/// drift apart.
///
/// A key held past its ramp, a wheel spun through a flick and a stick jammed to the edge all
/// ask to move faster than this, and none of them should cross the library faster than the
/// eye can follow it. Every step is paced against this — see `pace_allows` — so it is a hard
/// ceiling on both the repeat ramp and the wheel, not just a target the ramp aims at.
pub(crate) const SCROLL_MIN_INTERVAL: f32 = 1.0 / SCROLL_MAX_RATE;
/// How far the wheel has to turn to move one case: one notch. A touchpad reports
/// fractions of that, and they add up to a step rather than being thrown away.
pub(crate) const WHEEL_STEP: f32 = 1.0;
/// What one notch is worth in each of the two units a wheel reports in.
///
/// A notch is not one line everywhere, and the two units do not agree, so each is folded to
/// notches before `wheel_steps` sees it — reading a raw delta as notches, which is what this
/// did before it looked at the unit, asks for the wrong number of cases. Three senders, three
/// figures: a desktop wheel sends 1 line for a notch; a browser sends the DOM event itself —
/// 3 lines in Firefox, 100 pixels in Chrome; and macOS sends the same notch as a tenth of a
/// line, or four pixels from a precise device. Read as a whole notch, a macOS notch was a
/// tenth of a case, so nothing moved until ten of them had gone by and then the row crossed
/// several at once. The wheel's unit and delta are logged in `input.rs` when the unit changes,
/// so these stay one edit away from whatever that log says.
pub(crate) const WHEEL_LINES_PER_NOTCH: f32 = if cfg!(target_arch = "wasm32") {
    3.0
} else if cfg!(target_os = "macos") {
    0.1
} else {
    1.0
};
pub(crate) const WHEEL_PIXELS_PER_NOTCH: f32 = if cfg!(target_os = "macos") {
    4.0
} else {
    100.0
};
/// The most cases one frame of wheel movement can cross, however hard the wheel
/// is spun, so a jumpy driver cannot teleport the row.
pub(crate) const WHEEL_MAX_STEPS: i32 = 3;

/// Whether this build is the phone one, for the handful of things tuned down for it.
///
/// `cfg!` rather than `#[cfg]` so both sets of numbers are compiled — and therefore
/// type-checked — on every build: the phone's cannot be run on a desk, and a setting that
/// exists on one platform only is a setting nobody watches break.
pub(crate) const MOBILE: bool = cfg!(target_os = "android");

/// How long the case takes to turn back to its default orientation, in seconds.
///
/// The time constant of an exponential, so it is roughly settled in three of them — a quarter
/// of a second, about the length of a swipe's own slide, so the game going out turns upright
/// over the same beat it slides out on rather than flipping over in one frame.
pub(crate) const TURN_HOME_SECONDS: f32 = 0.08;
/// How close to upright a case has to get before it is put down at upright, in radians.
///
/// A twentieth of a degree. An exponential never arrives, and a case a hundredth of a degree
/// off square is a case nobody can tell from a square one.
pub(crate) const TURN_HOME_STOP: f32 = 0.001;

/// How long a spin takes to fall to a third of the speed the hand gave it, in seconds.
///
/// An exponential's time constant: about a second and a bit to come to rest, which is long
/// enough to read as the case carrying on and short enough not to feel like it is running
/// away. Raise it for a heavier, longer spin.
pub(crate) const SPIN_DECAY_SECONDS: f32 = 0.45;
/// The speed a spin is cut off at, in radians per second — about a hundredth of a turn.
///
/// Exponential decay never arrives, and a case creeping a thousandth of a degree a frame is
/// a case that never settles: this is where the coasting stops and the case is put down.
pub(crate) const SPIN_STOP_RATE: f32 = 0.06;
/// How quickly the measured speed follows the hand, in seconds.
///
/// A mouse reports in jumps, so the speed of one frame is noise; a stick is smooth, but the
/// frame it goes from centre to the edge in is the same kind of jump. Leaning towards each new
/// measurement rather than taking it whole is what makes the throw smooth. It also means a hand
/// that stops still and then lets go throws nothing.
pub(crate) const SPIN_SMOOTHING_SECONDS: f32 = 0.06;
/// The fastest a throw can be, in radians per second — a little under two turns a second.
///
/// A flick across the screen in one frame is not a speed the case could survive showing.
pub(crate) const SPIN_MAX_RATE: f32 = 11.0;

/// How many quick taps on the screen open the debug panel on a phone.
///
/// The panel is `F3`'s, and a phone has no `F3`. Three rather than two: the row is turned
/// by dragging and a case is picked by tapping, so the gesture wants to be one nobody makes
/// by accident, and [`is_tap`] is what keeps the drags out of it.
pub(crate) const DEBUG_TAPS: usize = 3;
/// How long a finger may be down and still count as a tap, in seconds.
pub(crate) const TAP_SECONDS: f32 = 0.25;
/// How far a finger may travel and still count as a tap, in pixels of the window.
///
/// A drag across the case turns it, and a turn is tens of pixels; this is well inside one.
pub(crate) const TAP_MOVE: f32 = 12.0;
/// How long a run of taps lasts: a tap more than this after the one before it starts the
/// count again at one, so three taps spread across a minute are not a gesture.
pub(crate) const TAP_WINDOW: f32 = 0.45;

/// Margin from the edge of the frame to the interface, on all four sides.
pub(crate) const HUD_MARGIN: f32 = 30.0;
/// Padding inside the platform badge.
pub(crate) const BADGE_PADDING: f32 = 14.0;
/// The gap between the platform badge's box and the prompt either side of it.
pub(crate) const BADGE_PROMPT_GAP: f32 = 12.0;
/// Where the first line of interface text starts, measured from the frame edge.
pub(crate) const HUD_TEXT_INSET: f32 = HUD_MARGIN + BADGE_PADDING;

// The badge's box for each console lives with the console, in `library`, where the file it
// names does: the two have to agree, and a test holds them to it.

/// What the fallback badge — the console's name, where a console has no artwork of
/// its own — is set in. It is about the size a one-line badge wants, so a console
/// without a logo still reads as a badge rather than as a line of text that happens
/// to be in the corner.
pub(crate) const BADGE_NAME_SIZE: f32 = 24.0;
/// Colour of the scrim behind the title card, and so the darkest ground any of
/// the interface's ink sits on. Named, because the contrast checks are made
/// against a known colour rather than a guess.
pub(crate) const SCRIM_INK: Srgba = Srgba::new(2.0 / 255.0, 3.0 / 255.0, 10.0 / 255.0, 1.0);

/// How opaque the shadow behind the title card is at its solid middle.
///
/// The card sits over the selected case's reflection, which is the brightest thing in
/// the lower half of the frame; this is what holds the title, the description and the
/// action row off it. Named beside [`SCRIM_INK`] because it is the same curtain, and the
/// contrast the card's ink is measured at is measured against the two together.
pub(crate) const SCRIM_ALPHA: f32 = 0.82;
/// The shadow's size, in pixels.
///
/// Fixed rather than a fraction of the frame, so the shadow is the same blob at any window
/// shape instead of stretching with the window. The height runs well past a card's own,
/// because most of it is the fade. The width is wider than the frame, which runs the
/// ellipse's own fade off the sides — so the shadow covers the action row from end to end
/// rather than leaving its outer items on the pale shoulder. It is centred on the card —
/// half the panel either way, less half of these.
pub(crate) const HUD_SCRIM_WIDTH: f32 = 2000.0;
pub(crate) const HUD_SCRIM_HEIGHT: f32 = 440.0;

/// An action's label and icon at rest.
///
/// There is no fill behind an *individual* action: concept-art/1.png draws the actions as
/// bare icon-and-label pairs, and a filled rounded box round each one read as four buttons
/// floating over the artwork rather than as part of the interface. The row as a whole sits
/// in one box now — see [`ACTION_BOX_INK`] — which is a different thing: a tray the four of
/// them share, rather than a button under each.
pub(crate) const ITEM_INK: Srgba = Srgba::new(0.86, 0.90, 0.99, 1.0);
/// The same, while the pointer, a key or a pad is on it.
pub(crate) const ITEM_INK_STRONG: Srgba = Srgba::new(0.97, 0.98, 1.0, 1.0);
/// The rule under an item with the focus, which is the only cue a player with a
/// pad and no pointer gets.
pub(crate) const ITEM_RING: Srgba = Srgba::new(0.60, 0.76, 1.0, 0.95);

/// The box the four actions share: one rounded rectangle behind the whole row.
///
/// Behind each action a box is four buttons; behind all four it is a tray, and the row
/// still reads as a run of words with one thing around the lot. The fill is the detail
/// panel's glass at a lighter weight — dark enough to hold the words off the reflection
/// underneath, transparent enough that the artwork still shows through, which is what makes
/// it a box drawn over the scene rather than a bar cut out of it. The edge is the same pale
/// blue hairline: thin enough at 720 that it reads as a lit rim rather than as a border, and
/// drawn inside the box's own width rather than added to it.
///
/// The padding is the air between the first prompt and the corner, and it is what the box
/// is *for* beyond the edge — without it the row would be flush against a line drawn round
/// it, which looks like a clipping rather than a container.
pub(crate) const ACTION_BOX_RADIUS: f32 = 100.0;
pub(crate) const ACTION_BOX_PAD_X: f32 = 30.0;
pub(crate) const ACTION_BOX_PAD_Y: f32 = 8.0;
pub(crate) const ACTION_BOX_EDGE_PX: f32 = 1.0;
pub(crate) const ACTION_BOX_INK: Srgba = Srgba::new(0.008, 0.022, 0.070, 0.95);
pub(crate) const ACTION_BOX_EDGE: Srgba = Srgba::new(0.50, 0.42, 0.95, 0.60);

/// How far the pointer may travel between pressing and releasing and still count as a
/// click, in pixels.
///
/// A hand's worth of jitter. Beyond it the gesture is a drag, and a drag turns the case
/// it started on rather than opening it — the two share the left button, so this is what
/// tells them apart.
pub(crate) const CLICK_SLOP: f32 = 6.0;

/// How long a change of game takes while the details are open, in seconds.
///
/// Shorter than the move that opens the view: stepping through a library is a repeated
/// gesture, and a swipe that takes as long as the opening flourish would make each step
/// feel like a decision.
pub(crate) const DETAIL_SLIDE_SECONDS: f32 = 0.30;
/// How far a game slides, as a fraction of the frame's width.
///
/// Both games travel this: the one arriving starts here and comes to rest, and the one
/// leaving sets off from rest and ends here. Small enough that the arriving game's edge
/// is still recognisable as it comes in.
pub(crate) const DETAIL_SLIDE: f32 = 0.28;
/// How close to the middle of the row a case has to get before its details open, in metres.
///
/// A click on a case that is not the one in the middle shifts the row to it first, and this is
/// what "arrived" means: the row settles by exponential decay, which never quite arrives, so
/// it has to be a threshold rather than an equality. A fiftieth of a metre is a few pixels at
/// the row's distance — near enough that the case reads as standing in the middle to anyone
/// watching, and far enough that a case already a step or two out is not mistaken for one that
/// has got there.
pub(crate) const DETAIL_ARRIVE_METRES: f32 = 0.02;

/// How far the brought-forward case leans up and down on its own, in radians.
///
/// A slow sway rather than a turn. A case that has been brought forward is being held rather
/// than photographed, and this is the difference between the two: 0.045 rad is about two and
/// a half degrees.
///
/// Sized by what it looks like rather than by the number: the case stands a metre and a third
/// away and fills two thirds of the frame, and a rotation of a degree moves its top edge by
/// about a pixel there. This is near the smallest lean that reads as movement at all, which
/// is what "very slightly" means when the thing being moved is that close.
pub(crate) const IDLE_PITCH: f32 = 0.045;
/// How far it turns left and right on its own, in radians: half of the lean, which is the
/// "up and down very slightly, and left and right even more slightly" it was asked for.
///
/// It reads as more movement than the lean does, all the same: a turn swings the case's own
/// edges in and out of the frame, where a lean mostly foreshortens it.
pub(crate) const IDLE_YAW: f32 = 0.022;
/// How fast the lean up and down runs, in radians a second: 0.70 is a period of about nine
/// seconds, slow enough to read as a case being held and not as a wobble.
pub(crate) const IDLE_PITCH_RATE: f32 = 0.70;
/// How fast the turn left and right runs, in radians a second: 1.13 is a period of about five
/// and a half seconds.
///
/// The two rates are deliberately not multiples of one another — 0.70 against 1.13 is close
/// to the golden ratio, which is the least repeatable pair there is — so the case traces a
/// path that does not come round again on any beat a person can find. That is the whole of
/// the randomness here: two slow sines whose periods do not line up, rather than a random
/// walk, which would need state and would jitter where this drifts.
pub(crate) const IDLE_YAW_RATE: f32 = 1.13;
/// How long the case takes to come forward and open the details, in seconds.
///
/// One animation for the whole gesture: the case travels forward and the panel fades in with
/// it, so the move reads as one thing rather than as a move followed by a screen of text. It
/// leaves the row at speed and eases into place — see `detail::ease` — so most of the travel
/// happens in the first third of this and the last of it is where the eye is.
pub(crate) const DETAIL_SECONDS: f32 = 0.25;
/// How far in front of the camera the case stands while its details are open, in metres.
///
/// Well in front of the row's own 4.82 m — a little over a quarter of it, which is what
/// makes the case read as brought forward rather than merely scaled up. It is also what
/// puts the floor line low in the frame: the case's foot is on that line at any distance,
/// but a foot a metre and a third from the camera projects far lower down the frame than
/// one nearly five metres away — 84% of the height rather than 63% — and that is the room
/// the case's top needs to clear the frame's edge.
pub(crate) const DETAIL_DISTANCE: f32 = 1.30;
/// How much of the frame's height the case fills there.
///
/// The rest is breathing room: the case stands on the floor line with its top clear of the
/// frame's edge, the way concept-art/3.png has it. What makes that true is mostly
/// [`DETAIL_DISTANCE`] rather than this — see there — with [`DETAIL_SCALE`] taking the last
/// of it off.
pub(crate) const DETAIL_HEIGHT: f32 = 0.76;
/// Where the case is centred across the frame, as a fraction of its width: the middle
/// of the left half, which is the half it takes.
pub(crate) const DETAIL_CENTRE: f32 = 0.25;
/// The margin the case keeps from the frame's left edge, as a fraction of its width.
/// The case is clamped by this rather than by the height alone, so a narrow frame
/// shrinks it instead of pushing it off the side.
pub(crate) const DETAIL_EDGE: f32 = 0.03;
/// How far the case is turned at the end of the move, in radians.
///
/// Squarely facing the viewer, less a little: the spine is on the case's left, and
/// this is the angle that shows a sliver of it the way concept-art/3.png does.
pub(crate) const DETAIL_YAW: f32 = 0.20;
/// How far above the floor line the brought-forward case stands, in metres.
///
/// Zero ships: its foot is on the line the row's own cases stand on, so its reflection
/// meets it. Lifting it is not a cheat — the reflection is the pose mirrored in the
/// floor, so a case standing `lift` above the line and its image part by twice that,
/// which is exactly what something held above a mirror looks like.
pub(crate) const DETAIL_LIFT: f32 = 0.0;
/// How much bigger the brought-forward case is than its pose asks for.
///
/// The pose already sizes the case to the frame — [`DETAIL_HEIGHT`] of the height,
/// clamped by [`DETAIL_EDGE`] at the sides — and this is the one knob on top of that.
/// 0.88 ships: a little under the whole of what the pose asks for, which leaves the case's
/// top at 17% of the frame's height rather than at 8% of it. It is also the knob that can
/// ignore the frame altogether — a case asked for twice this size is twice the size the
/// frame would have given it, and may well reach past the edges.
pub(crate) const DETAIL_SCALE: f32 = 0.88;

/// The panel's own ink: the title and the description. The two values are the title
/// card's, so the screen reads as the same interface rather than as a second one.
pub(crate) const DETAIL_INK: Srgba = Srgba::new(0.94, 0.96, 1.0, 1.0);
/// The dimmer line under the title, also the card's.
pub(crate) const DETAIL_META_INK: Srgba = Srgba::new(0.78, 0.83, 0.97, 1.0);

/// The colour the hotkey prompts are drawn in: white, which draws every style exactly
/// as it was made. They took the item's own ink before, so that a prompt lit up with
/// the label beside it, but a prompt is a picture of a button rather than a shape the
/// interface draws — the keyboard's is a keycap with a legend on it, the pads' are
/// button outlines — and a tint only ever dulled half of one.
///
/// Named here because the detail view fades the prompts by scaling this, rather than
/// by inventing a colour of its own, and the two have to agree.
pub(crate) const PROMPT_INK: Srgba = Srgba::new(1.0, 1.0, 1.0, 1.0);

/// Where the details panel sits: its left edge, and how far it reaches.
///
/// Concept-art/3.png puts it from just past the middle to near the frame's right edge, and
/// from above the middle down past the case's foot. It has been widened since: the title is
/// the largest type in the app, and a name that runs long — "Hot Wheels: Stunt Track
/// Challenge" does — needs the width or a second line.
pub(crate) const DETAIL_PANEL_LEFT: f32 = 46.0;
pub(crate) const DETAIL_PANEL_WIDTH: f32 = 52.0;
pub(crate) const DETAIL_PANEL_TOP: f32 = 13.0;
pub(crate) const DETAIL_PANEL_HEIGHT: f32 = 74.0;
/// Padding inside the panel, and the gap between its lines.
pub(crate) const DETAIL_PANEL_PAD: f32 = 36.0;
pub(crate) const DETAIL_PANEL_GAP: f32 = 12.0;
/// The panel's corner radius.
pub(crate) const DETAIL_PANEL_RADIUS: f32 = 20.0;
/// Its fill and its edge: dark glass over the light, and *darker than what is behind it*.
/// The light showing through the fill is what makes it read as glass, but the panel has to
/// stay the darkest large thing on the screen or the light behind it reads as fog instead.
pub(crate) const DETAIL_PANEL_INK: Srgba = Srgba::new(0.008, 0.022, 0.070, 0.80);
pub(crate) const DETAIL_PANEL_EDGE: Srgba = Srgba::new(0.40, 0.60, 1.0, 0.40);

/// The panel's type: the title, the meta line under it, and the description.
pub(crate) const DETAIL_TITLE_SIZE: f32 = 40.0;
pub(crate) const DETAIL_META_SIZE: f32 = 17.0;
pub(crate) const DETAIL_BODY_SIZE: f32 = 18.0;
/// How wide the description is allowed to run, as a fraction of the panel.
pub(crate) const DETAIL_BODY_WIDTH: f32 = 100.0;

/// The bar under the title: the accent, short and thick rather than a hairline across the
/// whole panel. It reads as a mark under the name rather than as a divider between two
/// halves of a form, which is what the reference draws.
pub(crate) const DETAIL_RULE_WIDTH: f32 = 34.0;
pub(crate) const DETAIL_RULE_HEIGHT: f32 = 3.0;
pub(crate) const DETAIL_RULE_INK: Srgba = Srgba::new(0.36, 0.66, 1.0, 1.0);

/// The chips: pills under the description carrying what the meta line says, one part each,
/// drawn the way the reference draws them — a small mark and a label in a rounded box.
pub(crate) const DETAIL_CHIPS: usize = 2;
pub(crate) const CHIP_HEIGHT: f32 = 34.0;
pub(crate) const CHIP_RADIUS: f32 = 17.0;
pub(crate) const CHIP_PAD_X: f32 = 14.0;
pub(crate) const CHIP_GAP: f32 = 10.0;
pub(crate) const CHIP_SIZE: f32 = 15.0;
pub(crate) const CHIP_GLYPH: f32 = 13.0;
pub(crate) const CHIP_INK: Srgba = Srgba::new(0.100, 0.220, 0.460, 0.55);
pub(crate) const CHIP_EDGE: Srgba = Srgba::new(0.460, 0.660, 1.0, 0.38);
pub(crate) const CHIP_TEXT_INK: Srgba = Srgba::new(0.880, 0.930, 1.0, 1.0);

/// The Play button: a *filled* pill under the description, with the prompt for the key that
/// selected the game beside its label.
///
/// Filled rather than the outline it was: in the reference it is the brightest single thing
/// on the panel and the one the eye is meant to land on. The face is a *picture* — a radial
/// gradient with its rim baked in, from `library::play_face_texture` — because Bevy's UI has no
/// gradient of its own, and a border the layout draws is a rectangle round a pill.
pub(crate) const DETAIL_BUTTON_HEIGHT: f32 = 64.0;
pub(crate) const DETAIL_BUTTON_RADIUS: f32 = 32.0;
/// The face's tint. The picture is already blue, so this multiplies it: white leaves it as
/// drawn, and past 1.0 brightens it without changing its hue.
pub(crate) const DETAIL_BUTTON_INK: Srgba = Srgba::new(1.0, 1.0, 1.0, 1.0);
/// The same, while the pointer is on it or just after it is pressed: past 1.0, which brightens
/// the picture rather than merely tinting it.
pub(crate) const DETAIL_BUTTON_INK_LIT: Srgba = Srgba::new(1.22, 1.24, 1.34, 1.0);
/// The star's rim while the pointer is on it, which is the brightness Play's own rim reaches.
pub(crate) const DETAIL_BUTTON_EDGE_LIT: Srgba = Srgba::new(0.920, 0.970, 1.0, 1.0);
/// The glow behind the button, and how far past its edge that glow reaches.
///
/// Faint on purpose. Its alpha is most of what it is worth: the bloom finds the bright face and
/// the rim already, and this only has to soften the step from the button to the panel. It is a
/// picture of one smooth falloff — `library::play_glow_texture` — rather than a stack of rings,
/// because a stepped glow bands, and a faint stepped glow reads as dirt rather than as light.
pub(crate) const DETAIL_BUTTON_GLOW: Srgba = Srgba::new(0.40, 0.66, 1.0, 0.20);
pub(crate) const DETAIL_BUTTON_GLOW_INSET: f32 = 30.0;
/// The Play label's size.
pub(crate) const DETAIL_BUTTON_SIZE: f32 = 26.0;

/// The star beside Play: the same height, round rather than a pill, and quieter than Play
/// because it is the second thing to press.
pub(crate) const STAR_SIZE: f32 = DETAIL_BUTTON_HEIGHT;
pub(crate) const STAR_RADIUS: f32 = STAR_SIZE * 0.5;
pub(crate) const STAR_INK: Srgba = Srgba::new(0.120, 0.240, 0.480, 0.55);
pub(crate) const STAR_EDGE: Srgba = Srgba::new(0.520, 0.720, 1.0, 0.70);
pub(crate) const STAR_INK_LIT: Srgba = Srgba::new(0.220, 0.420, 0.820, 0.75);
pub(crate) const STAR_ICON_SIZE: f32 = 26.0;
