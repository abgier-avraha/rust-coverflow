//! The detail view: the selected case spun forward to take the left half of the
//! frame, with the game's own screen to its right.
//!
//! One number drives all of it — [`DetailView::progress`], from shut to open. The
//! case's move, the fade over the rest of the row and the panel all read it, so they
//! cannot drift apart, and shutting is the same animation run backwards.

use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::input::mouse::MouseButton;
use bevy::prelude::*;
use bevy::ui::widget::NodeImageMode;
use bevy::window::PrimaryWindow;

use crate::gamecube::*;
use crate::hud::*;
use crate::library::*;
use crate::outline::*;
use crate::popup::*;
use crate::prompts::*;
use crate::row::*;
use crate::theme::*;

/// Where the detail view has got to.
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub(crate) struct DetailView {
    pub(crate) phase: DetailPhase,
    /// The change of game in progress, if there is one.
    pub(crate) slide: DetailSlide,
    /// Which game the view is showing, so that a move of the selection can be told from
    /// the state it started in.
    pub(crate) shown: usize,
    /// How far into the idle sway the case is, in seconds.
    ///
    /// A phase rather than an angle, and it is only advanced while the hand is off the case:
    /// that way a turn in the middle of a sway holds it where it was rather than starting it
    /// again, and it carries on from there the moment the hand leaves.
    pub(crate) sway: f32,
    /// The hand-turned angles as they were on the last frame, so that a frame the hand moved
    /// the case can be told from one it did not.
    pub(crate) hand: (f32, f32),
    /// The case the view is waiting to open on, if a click has shifted the row to one.
    ///
    /// A click on a case that is not the one in the middle shifts the row to it first, and the
    /// view opens when it has arrived rather than pulling it forward from wherever it was
    /// standing. See `open_pending_detail`.
    pub(crate) pending: Option<usize>,
}

/// A change of game while the details are open: which game is on its way out, which way
/// the library moved, and how far through the change it is.
///
/// The outgoing game is kept here rather than inferred, because it is no longer the
/// selection: the moment the row steps, the arriving game is the selection and the one
/// leaving exists only as an animation.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub(crate) struct DetailSlide {
    /// The game that is leaving, if one is.
    pub(crate) leaving: Option<usize>,
    /// Which way the library moved: -1 back through it, +1 forward.
    pub(crate) way: f32,
    /// How far through, 0 to 1.
    pub(crate) done: f32,
}

/// What a step from one game to another does: which game leaves, and which way the two
/// of them travel. `None` when there is nothing to do. Pure, so a swipe can be checked
/// without a running app.
pub(crate) fn slide_step(shown: usize, next: usize) -> Option<(usize, f32)> {
    if shown == next {
        return None;
    }
    Some((shown, (next as f32 - shown as f32).signum()))
}

/// How opaque the game arriving is: nothing at the start of a swap, all of it at the end,
/// and everything whenever nothing is swapping.
///
/// The one number the swap's fades are all built on — the arriving case's materials, the
/// outline's glow, and the words in the panel — so that the sleeve and the words it belongs
/// to cannot come up at different rates, or one of them not at all.
pub(crate) fn arriving_fade(detail: &DetailView) -> f32 {
    if detail.slide.leaving.is_some() {
        ease(detail.slide.done)
    } else {
        1.0
    }
}

/// How much of the panel's ink shows: the view's own fade, times the swap's.
///
/// The glass the panel is made of is the *view's*, and only fades with the view. What this
/// measures is the game's own writing — its title, its meta line and blurb, its chips, and
/// the accent under its name — which belongs to the case and comes up with it.
pub(crate) fn panel_ink(detail: &DetailView) -> f32 {
    detail.along() * arriving_fade(detail)
}

/// The four places it can be.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub(crate) enum DetailPhase {
    #[default]
    Closed,
    Opening(f32),
    Open,
    Closing(f32),
}

impl DetailView {
    /// Start opening. A view on its way out turns round rather than starting again, so
    /// a second click while it shuts carries on from how far out it had got.
    pub(crate) fn open(&mut self) {
        if !self.is_open() {
            self.phase = DetailPhase::Opening(self.progress());
        }
    }

    /// Start shutting.
    pub(crate) fn close(&mut self) {
        if self.is_open() {
            self.phase = DetailPhase::Closing(1.0 - self.progress());
        }
    }

    /// Whether it is up, settled or still arriving.
    pub(crate) fn is_open(&self) -> bool {
        matches!(self.phase, DetailPhase::Opening(_) | DetailPhase::Open)
    }

    /// Whether it is moving: nothing scrolls the library out from under a case that
    /// is on its way somewhere.
    pub(crate) fn moving(&self) -> bool {
        matches!(
            self.phase,
            DetailPhase::Opening(_) | DetailPhase::Closing(_)
        )
    }

    /// How open it is: 0 shut, 1 open. The one number everything else reads.
    ///
    /// The phase's own counter runs the other way while the view is shutting, so this
    /// is where it is turned around: everything downstream — the case's move, the sway
    /// and the fades — only ever sees how open the view is.
    pub(crate) fn progress(&self) -> f32 {
        match self.phase {
            DetailPhase::Closed => 0.0,
            DetailPhase::Opening(done) => done,
            DetailPhase::Closing(done) => 1.0 - done,
            DetailPhase::Open => 1.0,
        }
    }

    /// How far along the move the case is: 0 where the row has it, 1 where its details put it.
    ///
    /// [`ease`] with the direction taken out of it. The point is that the case should leave
    /// quickly and arrive slowly *both ways* — [`ease`] does that for a journey measured from its
    /// own start, so a move being unwound gets the curve the other way up rather than the same one
    /// mirrored, which would have the case drift out of its details and then snap back into the
    /// row.
    pub(crate) fn along(&self) -> f32 {
        let progress = self.progress();
        match self.phase {
            DetailPhase::Closing(_) => 1.0 - ease(1.0 - progress),
            _ => ease(progress),
        }
    }

    /// Advance by one frame, in seconds.
    pub(crate) fn advance(&mut self, dt: f32) {
        let step = dt / DETAIL_SECONDS;
        self.phase = match self.phase {
            DetailPhase::Closed | DetailPhase::Open => self.phase,
            DetailPhase::Opening(done) if done + step >= 1.0 => DetailPhase::Open,
            DetailPhase::Opening(done) => DetailPhase::Opening(done + step),
            DetailPhase::Closing(done) if done + step >= 1.0 => DetailPhase::Closed,
            DetailPhase::Closing(done) => DetailPhase::Closing(done + step),
        };
    }
}

/// Where the idle sway is, at a given phase: how far the case turns left and right and how far
/// it leans up and down, in radians.
///
/// Two sines at two rates that share no short common period, so the path traced does not come
/// round on a beat the eye can find — which is as much randomness as a case being held needs.
/// Both are zero at phase zero: the sway belongs to the pose it is applied to, so the case
/// arrives at that pose and leaves it without a jolt. Pure, so the shape can be checked
/// without a clock.
pub(crate) fn idle_sway(phase: f32) -> (f32, f32) {
    (
        IDLE_YAW * (phase * IDLE_YAW_RATE).sin(),
        IDLE_PITCH * (phase * IDLE_PITCH_RATE).sin(),
    )
}

/// Whether a case has reached the place the row is putting it.
///
/// The row settles by exponential decay, which never quite arrives, so this is a threshold
/// rather than an equality — see [`DETAIL_ARRIVE_METRES`] for how it was chosen. Pure, so the
/// threshold can be held by a test.
pub(crate) fn arrived(standing: Vec3, wanted: Vec3) -> bool {
    standing.distance(wanted) <= DETAIL_ARRIVE_METRES
}

/// Where the brought-forward case is, part of the way between the row and its details: its
/// position and its size, from the two ends of that move.
///
/// Interpolated in what the camera *sees* rather than along a line through the world. The two
/// ends are 4.8 m and 1.3 m away and the case is nearly twice the size on screen at one as at
/// the other, so a line between them does almost nothing for the first third of the move and
/// then most of the visible work in the last: the case hangs, and then rushes. Interpolating
/// the share of the frame it fills, and where its middle sits on that frame, keeps both ends
/// exactly where they were and makes everything between them move at one rate.
///
/// `t` is the blend, already eased. Pure, so the evenness can be checked without a window.
pub(crate) fn blend_detail_pose(from: (Vec3, Vec3), to: (Vec3, Vec3), t: f32) -> (Vec3, Vec3) {
    let t = t.clamp(0.0, 1.0);

    // What the camera sees of one end of the move: where the middle of the case sits across the
    // frame and how big it is, both divided through by the distance — and the distance itself
    // inverted, because it is the inverse that runs evenly from one end of a move like this to
    // the other. The third place in the vector carries that inverse.
    let seen = |(position, scale): (Vec3, Vec3)| {
        let depth = (CAMERA_Z - position.z).max(1e-3);
        (
            Vec3::new(
                position.x / depth,
                (position.y - CAMERA_Y) / depth,
                1.0 / depth,
            ),
            scale / depth,
        )
    };
    let (from_where, from_how_big) = seen(from);
    let (to_where, to_how_big) = seen(to);

    let seen_where = from_where.lerp(to_where, t);
    let seen_how_big = from_how_big.lerp(to_how_big, t);

    // And back into the world: the distance from its inverse, the position from where the middle
    // sits at that distance, and the size from the share of the frame it covers. At `t` of 0 and
    // 1 this returns the ends themselves, exactly, so nothing about either pose changes.
    let depth = 1.0 / seen_where.z.max(1e-6);
    (
        Vec3::new(
            seen_where.x * depth,
            CAMERA_Y + seen_where.y * depth,
            CAMERA_Z - depth,
        ),
        seen_how_big * depth,
    )
}

/// Ease-out: quick away from one end, and slowing into the other.
///
/// `1 - (1 - t)²`. A quarter of the way through the time, nearly half the distance is covered;
/// the last tenth of the time covers about one per cent of it. That is the shape of a thing being
/// picked up — it leaves at speed and settles — and it is deliberately *not* the smoothstep this
/// was first, which started slowly, quickened through the middle and slowed again: a case that
/// hangs before it moves.
///
/// Exponential decay, which the row settles with, is neither of those: it never arrives, which is
/// right for a case following the cursor and wrong for an animation with a duration.
pub(crate) fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

/// How wide the frame is in world units at the distance the brought-forward case stands.
///
/// What the detail pose and a swipe's travel are both measured against: the same
/// fraction of the frame whatever shape the window is. Pure.
///
/// The app lays the case out through [`detail_visible_width_in`], because the distance
/// comes from the popup; this is that at the shipped values, and it is what the tests
/// hold the arrangement with.
#[allow(dead_code)]
pub(crate) fn detail_visible_width(aspect: f32) -> f32 {
    detail_visible_width_in(aspect, &Tuning::default())
}

/// The same, at the distance the debug popup asks for rather than the one that ships.
/// `detail_visible_width` is this at the shipped values, so what the tests hold is what
/// the app is built with — and a swipe's travel and the pose it belongs to are measured
/// against the same frame.
pub(crate) fn detail_visible_width_in(aspect: f32, tuning: &Tuning) -> f32 {
    2.0 * tuning.detail_distance * (CAMERA_FOV * 0.5).tan() * aspect.max(0.05)
}

/// Where the selected case stands and how big it is while the details are open:
/// brought forward, standing on the floor, filling the left half of the frame.
///
/// Pure, so the arrangement can be checked against the frame without a camera. The
/// case may neither cross the middle of the frame nor reach past its left edge at any
/// aspect ratio: the height is what it would like to be and the width is what it may
/// be, and the smaller wins, so a narrow frame shrinks the case rather than pushing it
/// off the side.
/// The same wrapper for the pose: what the app ships, which is what the tests pin the
/// brought-forward case down with. The app itself goes through [`detail_pose_in`].
#[allow(dead_code)]
pub(crate) fn detail_pose(aspect: f32, spec: CaseSpec) -> (Vec3, Quat, Vec3) {
    detail_pose_in(aspect, spec, &Tuning::default())
}

/// The same, with the numbers taken from the debug popup rather than from
/// [`crate::theme`]. `detail_pose` is this at the shipped values, so the tests that pin
/// the brought-forward case down are testing what the app is built with.
pub(crate) fn detail_pose_in(aspect: f32, spec: CaseSpec, tuning: &Tuning) -> (Vec3, Quat, Vec3) {
    let visible_width = detail_visible_width_in(aspect, tuning);
    let visible_height = visible_width / aspect.max(0.05);

    let size = (tuning.detail_height * visible_height / CASE_H)
        .min(2.0 * (tuning.detail_centre - tuning.detail_edge) * visible_width / CASE_W);
    // The last say on how big it is, and the only one that ignores the frame: what the
    // pose asked for, multiplied.
    let size = size * tuning.detail_scale;

    // Standing on the floor line the row's own cases stand on, so its reflection still
    // meets its foot: only X and Z move, and only the size changes — unless the lift knob
    // has been moved, which floats the case and takes its reflection with it.
    let foot = FLOOR_Y + 0.015 + tuning.detail_lift;
    let translation = Vec3::new(
        (tuning.detail_centre - 0.5) * visible_width,
        foot + 0.5 * spec.height * size,
        CAMERA_Z - tuning.detail_distance,
    );

    (
        translation,
        Quat::from_rotation_y(tuning.detail_yaw),
        Vec3::splat(size) * spec.scale(),
    )
}

/// One case as the pointer sees it: where its middle lands, how far it reaches from
/// there, and how far away it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CaseOnScreen {
    pub(crate) index: usize,
    pub(crate) centre: Vec2,
    /// Half its width and height on screen, in pixels of the same frame.
    pub(crate) half: Vec2,
    /// Distance from the camera, for picking the frontmost of an overlap.
    pub(crate) depth: f32,
}

/// The case under the pointer, or `None` for a click on the background.
///
/// The frontmost case covering the point wins, which is what a ray would hit: the row's
/// cases overlap, so a click in the gap between two belongs to whichever is drawn
/// there. Pure, so the picking can be checked without a window or a camera.
pub(crate) fn case_at_cursor(cursor: Vec2, cases: &[CaseOnScreen]) -> Option<usize> {
    cases
        .iter()
        .filter(|case| {
            (cursor.x - case.centre.x).abs() <= case.half.x
                && (cursor.y - case.centre.y).abs() <= case.half.y
        })
        .min_by(|a, b| a.depth.total_cmp(&b.depth))
        .map(|case| case.index)
}

/// Every case the pointer could be over, in screen terms.
///
/// The size on screen comes from the perspective the camera is drawing with: the
/// case's world size at its own depth against what the frame holds there. The world
/// height is the mesh's own height times the scale the case carries, which is where
/// the console's spec ended up when the case was spawned.
pub(crate) fn cases_on_screen(
    window: &Window,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    cases: impl Iterator<Item = (usize, Vec3, Vec3)>,
) -> Vec<CaseOnScreen> {
    let frame = Vec2::new(window.width(), window.height());
    let mut found = Vec::new();

    for (index, translation, scale) in cases {
        let Ok(centre) = camera.world_to_viewport(camera_transform, translation) else {
            continue;
        };
        let depth = (translation - camera_transform.translation()).length();
        let visible_height = 2.0 * depth * (CAMERA_FOV * 0.5).tan();
        let visible_width = visible_height * frame.x / frame.y.max(1.0);
        found.push(CaseOnScreen {
            index,
            centre,
            half: Vec2::new(
                0.5 * scale.x * CASE_W / visible_width * frame.x,
                0.5 * scale.y * CASE_H / visible_height * frame.y,
            ),
            depth,
        });
    }

    found
}

/// Run the animation, the idle sway and the Play button's flash with it.
pub(crate) fn advance_detail(
    time: Res<Time>,
    cover: Res<CoverRotation>,
    mut detail: ResMut<DetailView>,
    mut play: ResMut<PlayFlash>,
) {
    let dt = time.delta_secs();
    play.0.tick(time.delta());

    if detail.slide.leaving.is_some() {
        detail.slide.done += dt / DETAIL_SLIDE_SECONDS;
        if detail.slide.done >= 1.0 {
            detail.slide = DetailSlide::default();
        }
        detail.set_changed();
    }

    // The idle sway, while the case is forward and the hand is off it. The phase is held while
    // the case is being turned rather than reset to zero, so the sway carries on from where it
    // stopped: starting it again would make the case jump every time a drag ended.
    let hand = (cover.yaw, cover.pitch);
    if detail.is_open() && hand == detail.hand {
        detail.sway += dt;
    }
    detail.hand = hand;

    if detail.moving() {
        detail.advance(dt);
        // Told about the change either way: the step that finishes a move may not move
        // the number, and everything that reads it has to see the move end.
        detail.set_changed();
    }
}

/// Notice the selection moving while the details are open, and start the swipe.
///
/// A second step while one is still running replaces it rather than queueing: the game
/// that was arriving becomes the one leaving, which is what makes walking quickly
/// through the library feel continuous rather than stuttering.
pub(crate) fn track_detail_slide(selection: Res<Selection>, mut detail: ResMut<DetailView>) {
    if !detail.is_open() {
        return;
    }
    let Some((leaving, way)) = slide_step(detail.shown, selection.index) else {
        return;
    };

    detail.slide = DetailSlide {
        leaving: Some(leaving),
        way,
        done: 0.0,
    };
    detail.shown = selection.index;
    detail.set_changed();
}

/// Whether a press and a release are the same gesture: a click, rather than a drag that
/// began on a case and ended somewhere else.
///
/// Pure, so the tolerance can be checked without a mouse. `None` for either means there
/// is no press to compare with — a release with nothing behind it is nothing.
pub(crate) fn released_in_place(pressed: Option<Vec2>, released: Option<Vec2>) -> bool {
    match (pressed, released) {
        (Some(pressed), Some(released)) => pressed.distance(released) <= CLICK_SLOP,
        _ => false,
    }
}

/// Whether opening a popup should bring the case forward with it.
///
/// The F4 overlay is a set of knobs for the brought-forward case, so opening it brings the
/// case forward: a knob that moves something nobody can see reads as a broken knob. The
/// row's own popups do no such thing — the row is laid out whether or not the details are
/// open, and it is not what they are about.
///
/// Pure, so the rule can be held by a test without a popup or a view.
pub(crate) fn overlay_opens_the_view(popups: &Popups, detail: &DetailView) -> bool {
    popups.open == Some(Popup::Detail) && !detail.is_open()
}

/// The click that picks a case, and the keys that open and shut the view.
///
/// A click anywhere on a case brings that game forward: the row shifts it to the middle
/// if it was not there, and its details open either way, so picking a game and opening
/// it is one gesture rather than two. Space opens whatever is selected while the row is
/// up, and plays it once the details are open — the same key, doing the same job on the
/// far side of the transition, which is what makes it learnable. Escape, the right
/// button or a pad's east button shuts the view.
///
/// While a popup is open this stands down altogether: the F4 overlay is for the case that
/// is forward, so it hands it the keyboard and the pointer rather than fighting it for
/// them.
pub(crate) fn detail_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    gamepads: Query<&Gamepad>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    console: Res<CurrentConsole>,
    shelf: Res<Shelf>,
    switching: Res<ConsoleSwitch>,
    pointer: Res<PointerOn>,
    popups: Res<Popups>,
    mut detail: ResMut<DetailView>,
    mut selection: ResMut<Selection>,
    mut play: ResMut<PlayFlash>,
    cases: Query<(&CaseItem, &GlobalTransform)>,
    mut pressed_at: Local<Option<Vec2>>,
) {
    let pad = gamepads.iter().next();

    // The F4 overlay is a set of knobs for the brought-forward case, so opening it brings
    // the case forward: see `overlay_opens_the_view`.
    if overlay_opens_the_view(&popups, &detail) && !switching.moving() {
        detail.pending = None;
        detail.shown = selection.index;
        detail.slide = DetailSlide::default();
        detail.open();
    }

    // While a popup is open it has the keyboard and the pointer: Escape closes the popup
    // rather than the view behind it, and a click on one of its buttons is a click on the
    // button rather than a press of the case underneath.
    if popups.open.is_some() {
        return;
    }

    let window = windows.get_single().ok();
    let cursor = window.and_then(|window| window.cursor_position());

    // A click is a press and a release in the same place. The left button does two jobs
    // — a click brings a game forward, a drag turns the case it started on — so which
    // one this is can only be known on release, when the pointer has either stayed put
    // or gone somewhere. Until then the press is only remembered.
    if mouse.just_pressed(MouseButton::Left) {
        *pressed_at = cursor;
    }
    let clicked_in_place =
        mouse.just_released(MouseButton::Left) && released_in_place(pressed_at.take(), cursor);

    if detail.is_open() {
        // Out: Escape, either Shift, the right button, or a pad's east button. Shift is the
        // modifier the action row already reads for Shift+Tab, and it does nothing else while
        // the details are open, so it is free to mean "back out" beside Escape.
        if keys.just_pressed(KeyCode::Escape)
            || keys.just_pressed(KeyCode::ShiftLeft)
            || keys.just_pressed(KeyCode::ShiftRight)
            || mouse.just_pressed(MouseButton::Right)
            || pad.is_some_and(|pad| pad.just_pressed(GamepadButton::East))
        {
            detail.close();
            // Whatever the swipe was doing ends with the view. The game it was showing
            // is the selection, so the row and the details agree when it comes back.
            detail.slide = DetailSlide::default();
            return;
        }

        // Play: Space, the key that brought the game forward in the first place — and
        // the pad's bottom button, and Enter, which do the same thing on their own
        // devices. The row's own P is deliberately absent: it means Play in the row,
        // and a key that means a different action on each screen is a key nobody can
        // learn. A click in the left half plays too, so long as it was a click rather
        // than the end of a drag — turning the case is what a drag is for, and it is the
        // same gesture here as it is in the row.
        let confirm = keys.just_pressed(KeyCode::Space)
            || keys.just_pressed(KeyCode::Enter)
            || pad.is_some_and(|pad| pad.just_pressed(GamepadButton::South));
        let clicked_the_case = clicked_in_place
            && window
                .is_some_and(|window| cursor.is_some_and(|cursor| cursor.x < window.width() * 0.5));
        if confirm || clicked_the_case {
            let title = shelf
                .game(console.0, selection.index)
                .map_or("?", |game| game.title.as_str());
            play.start(title);
        }
        return;
    }

    // Shut: Space opens whatever is selected, and so do Enter and the pad's bottom
    // button — which is what a PlayStation player reads as X, and what a GameCube
    // player reads as A. Space is the one the play button wears too, so the key that
    // brings a game forward is the key that starts it once it is forward: one key,
    // one meaning, either side of the transition.
    let confirm = keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::Enter)
        || pad.is_some_and(|pad| pad.just_pressed(GamepadButton::South));
    if confirm {
        if !switching.moving() && shelf.count(console.0) > 0 {
            // The same wait a click goes through, rather than opening at once: the view opens on
            // the selected case once the row has it in the middle — see `open_pending_detail` —
            // so the move forward always starts from where the case is standing rather than from
            // where the row is aiming. With the row settled, that is the frame it was pressed on.
            detail.pending = Some(selection.index);
        }
        return;
    }

    // The click, not the press: a press that turns into a drag is a turn, and the case
    // it started on is not the one a drag is for.
    if !clicked_in_place {
        return;
    }
    // And a click that landed on a piece of the interface belongs to that piece: the row is
    // on screen whenever the details are shut, and so are the two prompts beside the badge,
    // which change console rather than opening a game. The pointer's own hover is what tells
    // them apart, and it is set the frame the pointer arrives, so a click follows a hover.
    if pointer.hovered.is_some() || pointer.pressed.is_some() || pointer.platform.is_some() {
        return;
    }
    let Some(window) = window else {
        return;
    };
    let Some(cursor) = cursor else {
        return;
    };
    // The whole frame, not only the left half: while the details are shut the row has
    // the screen to itself, and its cases reach well past the middle of it. The left
    // half is only the rule while the panel is up, where the two would overlap.
    let Ok((camera, camera_transform)) = cameras.get_single() else {
        return;
    };

    let found = cases_on_screen(
        window,
        camera,
        camera_transform,
        cases
            .iter()
            .filter(|(case, _)| !case.reflection)
            .map(|(case, transform)| (case.index, transform.translation(), transform.scale())),
    );

    // Any case the pointer lands on is picked: the row shifts it to the middle first, and the
    // view opens once it has arrived there — see `open_pending_detail`. A click on the case
    // already in the middle is the same gesture with nothing to shift.
    if let Some(index) = case_at_cursor(cursor, &found) {
        if !switching.moving() {
            if index != selection.index {
                selection.index = index;
            }
            detail.pending = Some(index);
        }
    }
}

/// Open the details once the row has shifted the clicked case into the middle.
///
/// A click on a case that is not the one in the middle moves the selection and leaves this to
/// watch: the row slides, and the view opens on the case when it has arrived. Without it the
/// case was pulled forward from wherever it happened to be standing, which read as the click
/// dragging it out of the row rather than as the row handing it over.
///
/// Runs after `layout_cases`, so what it measures is where the case has got to this frame.
pub(crate) fn open_pending_detail(
    mut detail: ResMut<DetailView>,
    switching: Res<ConsoleSwitch>,
    cases: Query<(&CaseItem, &Transform, &RowPose)>,
) {
    let Some(index) = detail.pending else {
        return;
    };

    // A console switch takes the row away, and the same index means a different game on the
    // console arriving, so the click is dropped rather than opening the wrong thing.
    if switching.moving() {
        detail.pending = None;
        return;
    }

    let Some((_, transform, row)) = cases
        .iter()
        .find(|(case, _, _)| case.index == index && !case.reflection)
    else {
        // The row this was waiting on has gone.
        detail.pending = None;
        return;
    };
    if !arrived(transform.translation, row.translation) {
        return;
    }

    detail.pending = None;
    detail.shown = index;
    detail.slide = DetailSlide::default();
    detail.open();
}

/// Run the case forward, and leave the rest of the row where it is.
///
/// The blend starts from the row's own target pose — [`RowPose`] — rather than from the
/// transform, which by then still carries last frame's turn. Blending from the transform
/// would slerp that turn away on the way towards a pose that has none, and then this
/// frame's turn would be laid on top of the result: the case would turn further and more
/// raggedly than the one turn it is meant to make.
///
/// Its reflection comes along, mirrored from the same detail pose; the row pose it
/// starts from was already mirrored when the row laid it out.
pub(crate) fn layout_detail_case(
    detail: Res<DetailView>,
    console: Res<CurrentConsole>,
    selection: Res<Selection>,
    cover: Res<CoverRotation>,
    tuning: Res<Tuning>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cases: Query<(&CaseItem, &RowPose, &mut Transform)>,
) {
    let progress = detail.progress();
    if progress <= 0.0 {
        return;
    }
    let Ok(window) = windows.get_single() else {
        return;
    };
    let aspect = window.width() / window.height().max(1.0);
    let (translation, pose_rotation, scale) =
        detail_pose_in(aspect, console.console().case, &tuning);
    // Whatever the hand has done to it comes along: the case can be turned to read its
    // back while it is forward, exactly as it can in the row, and the drag and the stick
    // are not held back while the details are open.
    let rotation = cover.rotation() * pose_rotation;
    let eased = detail.along();
    // The idle sway, and where it goes in the order: on top of the hand-turned rotation and
    // *before* the floor mirrors it, so a case leaning up in the frame leans down in the
    // floor, the same way the hand-turned tilt does. Scaled by the same ease as the move, so
    // there is nothing of it at the moment the case arrives or leaves — it is only ever
    // swaying while it is standing there being looked at.
    let (sway_yaw, sway_pitch) = idle_sway(detail.sway);
    let sway = Quat::from_euler(EulerRot::YXZ, sway_yaw * eased, sway_pitch * eased, 0.0);
    let idling = sway * rotation;

    // The swipe, if one is running. Both games travel the same distance in opposite
    // directions, so the change reads as one movement rather than as two: the game
    // arriving comes in from the side it is coming from, and the one leaving sets off
    // the other way.
    let slide = detail.slide;
    let sliding = slide.leaving.is_some();
    let slide_eased = ease(slide.done);
    let travel = DETAIL_SLIDE * detail_visible_width_in(aspect, &tuning);
    let arriving_shift = if sliding {
        slide.way * travel * (1.0 - slide_eased)
    } else {
        0.0
    };
    let leaving_shift = -slide.way * travel * slide_eased;

    for (case, row, mut transform) in &mut cases {
        let arriving = case.index == selection.index;
        let departing = slide.leaving == Some(case.index);
        if !arriving && !departing {
            continue;
        }
        // A game on its way out is already standing where the details put it: it has
        // nowhere left to blend from, only somewhere to slide to.
        let blend = if departing { 1.0 } else { eased };
        let shift = if departing {
            leaving_shift
        } else {
            arriving_shift
        };

        let (to_translation, to_rotation, to_scale) = if case.reflection {
            reflect_in_floor((translation, idling, scale), FLOOR_Y)
        } else {
            (translation, idling, scale)
        };
        // Sideways is the frame's own X. A mirrored copy is mirrored in Y, so it travels
        // the same way along X as the case it belongs to.
        let to_translation = to_translation + Vec3::X * shift;

        // Position and size as the camera sees them, rotation as a rotation: see
        // `blend_detail_pose` for why this move is not a straight line through the world.
        let (where_to, how_big) = blend_detail_pose(
            (row.translation, row.scale),
            (to_translation, to_scale),
            blend,
        );
        transform.translation = where_to;
        transform.rotation = row.rotation.slerp(to_rotation, blend);
        transform.scale = how_big;
    }
}

/// Fade every case but the selected one, and the swipe's two games as they trade places.
///
/// The selected case keeps its own materials: it is what the view is about, and with
/// the badge and the backdrop it is what stays.
pub(crate) fn fade_detail(
    detail: Res<DetailView>,
    selection: Res<Selection>,
    cases: Res<RowMaterials>,
    // The glow round the selection, which belongs to the case and has to fade with it: see below.
    outline: Query<&MeshMaterial3d<StandardMaterial>, With<CaseOutline>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    // The cases themselves, so a case faded to nothing can be taken out of the frame rather
    // than drawn at an alpha nobody can see. See the note on the fade below.
    mut cases_visible: Query<(&CaseItem, &mut Visibility)>,
    // Everything the alphas depend on, so nothing is written twice for the same state:
    // the view's progress, the swipe's progress and direction, and which game is
    // leaving (-1 for none).
    mut applied: Local<[f32; 4]>,
) {
    let progress = detail.progress();
    let leaving = detail.slide.leaving.map_or(-1.0, |index| index as f32);
    let key = [progress, detail.slide.done, detail.slide.way, leaving];
    if *applied == key {
        return;
    }
    *applied = key;

    let hidden = 1.0 - detail.along();
    let slide_eased = ease(detail.slide.done);
    for (index, case) in cases.0.iter().enumerate() {
        let alpha = if index == selection.index {
            // Arriving, or simply there: it fades up as it slides in, and stands at
            // full strength once nothing is moving.
            arriving_fade(&detail)
        } else if detail.slide.leaving == Some(index) {
            1.0 - slide_eased
        } else {
            hidden
        };
        for handle in [
            &case.plastic,
            &case.art,
            &case.plastic_reflection,
            &case.art_reflection,
        ] {
            if let Some(material) = materials.get_mut(handle) {
                material.base_color = material.base_color.with_alpha(alpha);
            }
        }

        // And out of the frame entirely when there is nothing of it to see.
        //
        // This is the detail view's frame, more than anything else in it. Eleven cases and
        // their eleven reflections sit at alpha zero while the view is open, and an alpha of
        // zero costs a blender exactly the same as an alpha of one: the box is still
        // rasterised, the sleeve still sampled, the whole thing still shaded, and then
        // multiplied by nothing. Hidden, they are not in a draw at all.
        for (item, mut visibility) in &mut cases_visible {
            if item.index == index {
                let wanted = if alpha > 0.0 {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                if *visibility != wanted {
                    *visibility = wanted;
                }
            }
        }
    }

    // And the glow round the selection, which is part of the case it belongs to. A case on its way
    // in is transparent, and there is only one outline — it follows the selection, so during a swipe
    // it is on the *arriving* case. The outline's light is its emissive and an emissive term is not
    // scaled by the material's alpha, which is the same thing `fade_row` carries a note about: left
    // alone, the glow arrives at full brightness around a case nobody can see yet, and what that
    // looks like is a white box with the artwork fading in over it.
    let glow = arriving_fade(&detail);
    for handle in &outline {
        if let Some(material) = materials.get_mut(&handle.0) {
            material.emissive = OUTLINE_EMISSIVE * glow;
        }
    }
}

/// The Play button's flash, and the reason there is nothing behind it yet.
///
/// Nothing here starts a game: no emulator is wired up, and the honest amount of
/// feedback for a button with nothing behind it is the press it shows and a line in
/// the log — the same answer the action row gives.
#[derive(Resource)]
pub(crate) struct PlayFlash(pub(crate) Timer);

impl Default for PlayFlash {
    fn default() -> Self {
        Self(Timer::from_seconds(ACTION_FLASH, TimerMode::Once))
    }
}

impl PlayFlash {
    /// Flash the button, and say what would have happened.
    pub(crate) fn start(&mut self, title: &str) {
        info!("would start {title} — nothing is wired to an emulator yet");
        self.0.reset();
    }

    /// How much of the flash is left: 1 at the press, 0 once it is over.
    pub(crate) fn strength(&self) -> f32 {
        (self.0.remaining_secs() / ACTION_FLASH).clamp(0.0, 1.0)
    }
}

/// The panel the details are drawn in, built once and filled in per selection.
#[derive(Component)]
pub(crate) struct DetailPanel;

/// A node with a fill and an edge, both faded by the view's progress.
#[derive(Component, Clone, Copy)]
pub(crate) struct DetailPlate {
    pub(crate) fill: Srgba,
    pub(crate) edge: Srgba,
}

/// A colour an element was built with, kept beside its `TextColor`/`ImageNode` so the
/// fade can scale the element's own ink rather than replace it.
#[derive(Component)]
pub(crate) struct DetailInk(pub(crate) Srgba);

/// Which line of the panel a text node is, so one system can fill them all in.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetailLine {
    Title,
    Meta,
    Body,
    /// One part of the meta line, shown as a chip: "Action Adventure | 1 Player | 2002" has
    /// three, and `Chip(1)` is the players.
    Chip(usize),
}

/// The star beside the Play button.
#[derive(Component)]
pub(crate) struct FavouriteButton;

#[derive(Component)]
pub(crate) struct StarIcon;

/// The Play button, its label, its icon and the prompt beside them.
#[derive(Component)]
pub(crate) struct PlayButton;

#[derive(Component)]
pub(crate) struct PlayLabel;

#[derive(Component)]
pub(crate) struct PlayIcon;

#[derive(Component)]
pub(crate) struct PlayPrompt;

/// How big the Play button's triangle is drawn, in pixels.
pub(crate) const PLAY_ICON_SIZE: f32 = 26.0;

/// Build the panel, hidden: the first frame of the view's opening shows it.
pub(crate) fn spawn_detail_panel(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
) {
    let body = asset_server.load(FONT_REGULAR);
    let heading = asset_server.load(FONT_BOLD);
    let ink = DETAIL_INK;
    // One diamond for every chip: the shape is a mask drawn from maths, so it is made here
    // once and cloned into each chip rather than loaded from a file.
    let glyph = images.add(diamond_texture());
    // The Play button's face and its glow, likewise drawn from maths rather than loaded: a
    // radial gradient with its rim baked in, and a soft falloff to sit behind it.
    let face = images.add(play_face_texture());
    let glow = images.add(play_glow_texture());

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(DETAIL_PANEL_LEFT),
                top: Val::Percent(DETAIL_PANEL_TOP),
                width: Val::Percent(DETAIL_PANEL_WIDTH),
                height: Val::Percent(DETAIL_PANEL_HEIGHT),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(DETAIL_PANEL_PAD)),
                row_gap: Val::Px(DETAIL_PANEL_GAP),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(DETAIL_PANEL_INK.into()),
            BorderColor(DETAIL_PANEL_EDGE.into()),
            BorderRadius::all(Val::Px(DETAIL_PANEL_RADIUS)),
            DetailPlate {
                fill: DETAIL_PANEL_INK,
                edge: DETAIL_PANEL_EDGE,
            },
            // Hidden until the view opens: a panel nobody can see should not be
            // answering the pointer either.
            Visibility::Hidden,
            DetailPanel,
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new(""),
                TextFont {
                    font: heading.clone(),
                    font_size: DETAIL_TITLE_SIZE,
                    ..default()
                },
                TextColor(ink.into()),
                DetailInk(ink),
                Node {
                    width: Val::Percent(100.0),
                    ..default()
                },
                DetailLine::Title,
            ));

            // The bar under the title: the accent, short and thick, which is the reference's
            // mark under a name rather than a hairline dividing one from what follows.
            panel.spawn((
                Node {
                    width: Val::Percent(DETAIL_RULE_WIDTH),
                    height: Val::Px(DETAIL_RULE_HEIGHT),
                    align_self: AlignSelf::FlexStart,
                    margin: UiRect::vertical(Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(DETAIL_RULE_INK.into()),
                BorderRadius::all(Val::Px(DETAIL_RULE_HEIGHT * 0.5)),
                DetailPlate {
                    fill: DETAIL_RULE_INK,
                    edge: Srgba::new(0.0, 0.0, 0.0, 0.0),
                },
            ));

            panel.spawn((
                Text::new(""),
                TextFont {
                    font: body.clone(),
                    font_size: DETAIL_META_SIZE,
                    ..default()
                },
                TextColor(DETAIL_META_INK.into()),
                DetailInk(DETAIL_META_INK),
                Node {
                    width: Val::Percent(100.0),
                    ..default()
                },
                DetailLine::Meta,
            ));
            panel.spawn((
                Text::new(""),
                TextFont {
                    font: body.clone(),
                    font_size: DETAIL_BODY_SIZE,
                    ..default()
                },
                TextColor(ink.into()),
                DetailInk(ink),
                // The description is the one thing here that wraps: it is given the
                // panel's width and left to take as many lines as it needs.
                Node {
                    width: Val::Percent(DETAIL_BODY_WIDTH),
                    margin: UiRect::top(Val::Px(6.0)),
                    ..default()
                },
                DetailLine::Body,
            ));

            // The chips: the genre and the players, cut from the same meta line the text above
            // shows, drawn as the reference draws them. They cannot say anything the line does
            // not; they are here because the panel wants the shape of a row of tags under the
            // description, rather than two paragraphs of prose and then nothing.
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(CHIP_GAP),
                    height: Val::Px(CHIP_HEIGHT),
                    margin: UiRect::top(Val::Px(10.0)),
                    ..default()
                })
                .with_children(|chips| {
                    for part in 0..DETAIL_CHIPS {
                        chips
                            .spawn((
                                Node {
                                    height: Val::Percent(100.0),
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(8.0),
                                    padding: UiRect::horizontal(Val::Px(CHIP_PAD_X)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    ..default()
                                },
                                BackgroundColor(CHIP_INK.into()),
                                BorderColor(CHIP_EDGE.into()),
                                BorderRadius::all(Val::Px(CHIP_RADIUS)),
                                DetailPlate {
                                    fill: CHIP_INK,
                                    edge: CHIP_EDGE,
                                },
                            ))
                            .with_children(|chip| {
                                chip.spawn((
                                    ImageNode {
                                        image: glyph.clone(),
                                        ..default()
                                    },
                                    Node {
                                        width: Val::Px(CHIP_GLYPH),
                                        height: Val::Px(CHIP_GLYPH),
                                        ..default()
                                    },
                                    DetailInk(Srgba::new(1.0, 1.0, 1.0, 1.0)),
                                ));
                                chip.spawn((
                                    Text::new(""),
                                    TextFont {
                                        font: heading.clone(),
                                        font_size: CHIP_SIZE,
                                        ..default()
                                    },
                                    TextColor(CHIP_TEXT_INK.into()),
                                    DetailInk(CHIP_TEXT_INK),
                                    DetailLine::Chip(part),
                                ));
                            });
                    }
                });

            // Everything above the button, so the button sits on the panel's floor
            // however long the description turns out to be.
            panel.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });

            // The buttons: Play as a filled pill with a halo behind it, and the star beside it,
            // in a row of their own so that the star's circle matches Play's height exactly.
            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(DETAIL_BUTTON_HEIGHT),
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(DETAIL_PANEL_GAP),
                    ..default()
                })
                .with_children(|row| {
                    // The glow is a sibling *behind* the button rather than a glow on it:
                    // spawned first, so the button draws over it, reaching past the button's own
                    // edge on every side. It is a picture of a falloff rather than rings, because
                    // a ring of any strength reads as a thick border and a step between rings
                    // reads as a band: the falloff is smooth, so it reads as light. Faint, and
                    // the bloom takes it from there.
                    row.spawn((
                        ImageNode {
                            image: glow.clone(),
                            color: DETAIL_BUTTON_GLOW.into(),
                            image_mode: NodeImageMode::Stretch,
                            ..default()
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(-DETAIL_BUTTON_GLOW_INSET),
                            right: Val::Px(STAR_SIZE + DETAIL_PANEL_GAP - DETAIL_BUTTON_GLOW_INSET),
                            top: Val::Px(-DETAIL_BUTTON_GLOW_INSET),
                            bottom: Val::Px(-DETAIL_BUTTON_GLOW_INSET),
                            ..default()
                        },
                        DetailInk(DETAIL_BUTTON_GLOW),
                    ));

                    row.spawn((
                        Button,
                        PlayButton,
                        Interaction::default(),
                        Node {
                            flex_grow: 1.0,
                            height: Val::Percent(100.0),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            column_gap: Val::Px(14.0),
                            ..default()
                        },
                        // The face: a picture of a pill with a radial gradient and its rim
                        // baked in. Sliced at its round ends, so they stay round however wide
                        // the panel makes the button — a stretched picture would flatten them
                        // into a lozenge.
                        ImageNode {
                            image: face.clone(),
                            color: DETAIL_BUTTON_INK.into(),
                            image_mode: NodeImageMode::Sliced(TextureSlicer {
                                border: BorderRect {
                                    left: PLAY_FACE_RADIUS,
                                    right: PLAY_FACE_RADIUS,
                                    ..default()
                                },
                                ..default()
                            }),
                            ..default()
                        },
                        BorderRadius::all(Val::Px(DETAIL_BUTTON_RADIUS)),
                    ))
                    .with_children(|button| {
                        let lit = ITEM_INK_STRONG;
                        button.spawn((
                            ImageNode {
                                image: asset_server.load(icon_asset(Icon::Play)),
                                color: lit.into(),
                                ..default()
                            },
                            Node {
                                width: Val::Px(PLAY_ICON_SIZE),
                                height: Val::Px(PLAY_ICON_SIZE),
                                ..default()
                            },
                            DetailInk(lit),
                            PlayIcon,
                        ));
                        button.spawn((
                            Text::new("Play"),
                            TextFont {
                                font: heading.clone(),
                                font_size: DETAIL_BUTTON_SIZE,
                                ..default()
                            },
                            TextColor(lit.into()),
                            DetailInk(lit),
                            PlayLabel,
                        ));
                        // The prompt for the input that picked the game out of the row:
                        // the same one starts it again from here. Its size follows the
                        // device — the keyboard's Space cap is the tall one — and
                        // `update_prompts` keeps both up to date if a pad is picked up.
                        button.spawn((
                            ImageNode {
                                image: prompt_image(
                                    &asset_server,
                                    confirm_prompt(InputDevice::default()).unwrap_or_default(),
                                ),
                                ..default()
                            },
                            Node {
                                width: Val::Px(prompt_size(InputDevice::default(), 0).x),
                                height: Val::Px(prompt_size(InputDevice::default(), 0).y),
                                ..default()
                            },
                            PlayPrompt,
                        ));
                    });

                    // The star: round, the height of Play, and quieter than it, because it is
                    // the second thing to press. It has no `DetailPlate` of its own — the hover
                    // and the fade are both `detail_button`'s business, as Play's are.
                    row.spawn((
                        Button,
                        FavouriteButton,
                        Interaction::default(),
                        Node {
                            width: Val::Px(STAR_SIZE),
                            height: Val::Px(STAR_SIZE),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            border: UiRect::all(Val::Px(2.0)),
                            ..default()
                        },
                        BackgroundColor(STAR_INK.into()),
                        BorderColor(STAR_EDGE.into()),
                        BorderRadius::all(Val::Px(STAR_RADIUS)),
                    ))
                    .with_children(|star| {
                        star.spawn((
                            ImageNode {
                                image: asset_server.load(icon_asset(Icon::Favourite)),
                                color: ITEM_INK_STRONG.into(),
                                ..default()
                            },
                            Node {
                                width: Val::Px(STAR_ICON_SIZE),
                                height: Val::Px(STAR_ICON_SIZE),
                                ..default()
                            },
                            DetailInk(ITEM_INK_STRONG),
                            StarIcon,
                        ));
                    });
                });
        });
}

/// Fade the hotkey prompts.
///
/// Three sets of prompts answer to the same number: the row's four, the Play button's, and
/// the two beside the platform badge. The badge's are there because nothing switches consoles
/// while the details are open — `switch_input` stands down — so a prompt asking you to press Q
/// would be asking for something that does nothing.
///
/// The prompts are white pictures of buttons, and `update_prompts` owns which picture
/// each one is; this owns how much of each shows. Written every frame rather than only
/// while the view moves, because a device change or a console switch can replace a
/// prompt's image at any moment and it would otherwise come back at full strength behind
/// the details.
pub(crate) fn fade_action_trim(
    detail: Res<DetailView>,
    mut prompts: Query<&mut ImageNode, (With<ActionPrompt>, Without<PlatformPrompt>)>,
    mut platform: Query<&mut ImageNode, (With<PlatformPrompt>, Without<ActionPrompt>)>,
) {
    let visible = 1.0 - detail.along();

    for mut image in &mut prompts {
        image.color = PROMPT_INK.with_alpha(visible).into();
    }
    for mut image in &mut platform {
        image.color = PROMPT_INK.with_alpha(visible).into();
    }
}

/// Fill the panel in from the selection.
///
/// The same shape as `update_hud`: the strings are replaced when the selection or the
/// console changes, and the words come from the console's library rather than from the
/// row, so a switch cannot leave the previous console's game under the new badge.
pub(crate) fn update_detail_panel(
    selection: Res<Selection>,
    console: Res<CurrentConsole>,
    shelf: Res<Shelf>,
    mut lines: Query<(&DetailLine, &mut Text)>,
) {
    if !selection.is_changed() && !console.is_changed() {
        return;
    }

    let game = shelf.game(console.0, selection.index);
    for (line, mut text) in &mut lines {
        text.0 = match *line {
            DetailLine::Title => game.map_or("?", |game| game.title.as_str()).to_string(),
            DetailLine::Meta => game.map_or("", |game| game.meta.as_str()).to_string(),
            DetailLine::Body => game.map_or("", |game| game.blurb.as_str()).to_string(),
            // A chip is one part of the meta line — "Action Adventure | 1 Player | 2002" split
            // on its pipes — so the row of tags cannot say anything the line above it does not.
            DetailLine::Chip(part) => game
                .and_then(|game| game.meta.split('|').nth(part))
                .map_or(String::new(), |field| field.trim().to_string()),
        };
    }
}

/// Show the panel with the view, and fade everything in it.
///
/// Every element keeps its own alpha and is scaled by the fade rather than set to it,
/// which is how the soft shadows elsewhere in the interface survive the same treatment.
/// The panel is hidden outright while the view is shut: a panel nobody can see should
/// not be answering the pointer.
pub(crate) fn fade_detail_panel(
    detail: Res<DetailView>,
    mut panels: Query<&mut Visibility, With<DetailPanel>>,
    // The glass the panel is made of, which belongs to the view rather than to the game
    // on it: it stays put while a swipe goes on behind the words.
    mut glass: Query<(&DetailPlate, &mut BackgroundColor, &mut BorderColor), With<DetailPanel>>,
    // Everything else that is a plate: the accent under the title and the chips, which
    // are part of what the game says and fade with it.
    mut plates: Query<(&DetailPlate, &mut BackgroundColor, &mut BorderColor), Without<DetailPanel>>,
    mut texts: Query<(&DetailInk, &mut TextColor)>,
    mut images: Query<(&DetailInk, &mut ImageNode)>,
) {
    let progress = detail.progress();
    let shown = detail.along();
    // The game's writing comes up with the case it belongs to, so a swipe starts it at
    // nothing: `panel_ink` is the view's fade times the swap's, which is the same number
    // the arriving case's materials fade on.
    let writing = panel_ink(&detail);
    let wanted = if progress > 0.0 {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut panel in &mut panels {
        if *panel != wanted {
            *panel = wanted;
        }
    }
    for (plate, mut fill, mut edge) in &mut glass {
        fill.0 = plate.fill.with_alpha(plate.fill.alpha * shown).into();
        edge.0 = plate.edge.with_alpha(plate.edge.alpha * shown).into();
    }
    for (plate, mut fill, mut edge) in &mut plates {
        fill.0 = plate.fill.with_alpha(plate.fill.alpha * writing).into();
        edge.0 = plate.edge.with_alpha(plate.edge.alpha * writing).into();
    }
    for (ink, mut colour) in &mut texts {
        colour.0 = ink.0.with_alpha(ink.0.alpha * writing).into();
    }
    for (ink, mut image) in &mut images {
        image.color = ink.0.with_alpha(ink.0.alpha * writing).into();
    }
}

/// The Play button: the pointer on it, the flash after a press, and the press itself.
///
/// Nothing starts a game — see [`PlayFlash`] — so what a press leaves behind is the
/// button lit for a moment and a line in the log. The click is edge-triggered rather
/// than read from `Interaction::Pressed`, which stays pressed for as long as the button
/// is held and would otherwise fire on every frame of the hold.
pub(crate) fn detail_button(
    detail: Res<DetailView>,
    console: Res<CurrentConsole>,
    shelf: Res<Shelf>,
    selection: Res<Selection>,
    mut play: ResMut<PlayFlash>,
    mut was_pressed: Local<bool>,
    mut buttons: Query<
        (&Interaction, &mut ImageNode),
        (With<PlayButton>, Without<FavouriteButton>),
    >,
    mut stars: Query<
        (&Interaction, &mut BackgroundColor, &mut BorderColor),
        (With<FavouriteButton>, Without<PlayButton>),
    >,
) {
    let shown = detail.along();
    let flash = play.strength();
    let mut pressed_now = false;

    for (interaction, mut face) in &mut buttons {
        if *interaction == Interaction::Pressed {
            pressed_now = true;
        }
        // A pointer on it and a flash both read as lit; there is nothing else the
        // button can be doing while the details are open. The face is a picture, so the
        // state changes its tint: the base tint leaves it as drawn, the lit one brightens it.
        let ink = if *interaction != Interaction::None || flash > 0.0 {
            DETAIL_BUTTON_INK_LIT
        } else {
            DETAIL_BUTTON_INK
        };
        face.color = ink.with_alpha(ink.alpha * shown).into();
    }

    // The star lights under the pointer the way Play does, and is decoration in the same
    // way the row's four actions are: nothing is stored, so nothing else happens.
    for (interaction, mut fill, mut edge) in &mut stars {
        let (ink, rim) = if *interaction != Interaction::None {
            (STAR_INK_LIT, DETAIL_BUTTON_EDGE_LIT)
        } else {
            (STAR_INK, STAR_EDGE)
        };
        fill.0 = ink.with_alpha(ink.alpha * shown).into();
        edge.0 = rim.with_alpha(rim.alpha * shown).into();
    }

    if pressed_now && !*was_pressed && detail.is_open() {
        let title = shelf
            .game(console.0, selection.index)
            .map_or("?", |game| game.title.as_str());
        play.start(title);
    }
    *was_pressed = pressed_now;
}
