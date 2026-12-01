//! The row of cases: where each one stands, and which one is selected.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::prelude::*;
use std::f32::consts::PI;

use crate::detail::DetailView;
use crate::gamecube::*;
use crate::input::*;
use crate::library::*;
use crate::popup::*;
use crate::theme::*;

/// One case in the arc, or its reflection in the floor.
#[derive(Component)]
pub(crate) struct CaseItem {
    pub(crate) index: usize,
    /// The sleeve material, lit up while this case is selected.
    pub(crate) art: Handle<StandardMaterial>,
    /// True for the mirrored copy that sits under the floor.
    pub(crate) reflection: bool,
}

/// Which case is currently centred / "selected".
///
/// The first game in the library, rather than its middle. Starting in the middle is the shape
/// the row is designed to look like — cases either side of the selection, the way
/// concept-art/1.png shows them — but the row takes that shape as soon as it is scrolled at
/// all, and a list that opens somewhere in its middle is one you have to read to find the start
/// of. Which is why the index starts at zero rather than being chosen: there is nothing to
/// choose.
#[derive(Resource, Default)]
pub(crate) struct Selection {
    /// Which game in the current console's library. Zero is the first one, and where every
    /// console starts until it has been left at least once — see [`RememberedSelection`].
    pub(crate) index: usize,
}

/// Where the selection was left on each console.
///
/// Switching away and back should put you where you were rather than in the middle
/// of the library. Scrolling to a game, glancing at another console and coming back
/// is a thing people do constantly, and losing the place every time makes the two
/// consoles feel like one list that keeps resetting.
#[derive(Resource)]
pub(crate) struct RememberedSelection(pub(crate) Vec<usize>);

impl Default for RememberedSelection {
    fn default() -> Self {
        // Every console starts on its first game, and a console remembers nothing
        // until it has been left at least once.
        Self(vec![0; CONSOLES.len()])
    }
}

/// Where a console's row should land when it comes back: where the selection was
/// left, and inside the library that console has now.
///
/// Pure, so the clamping can be held by a test. The count is read live rather than
/// remembered, so a console whose library is shorter than the index that was left
/// on it cannot land past its own end.
pub(crate) fn remembered_index(left_at: usize, count: usize) -> usize {
    left_at.min(count.saturating_sub(1))
}

/// A console switch in progress: the row on screen leaving, then the next one
/// arriving.
///
/// Two phases of [`CONSOLE_SWITCH_SECONDS`] each — seventy milliseconds apiece. In
/// the first the row that is up travels [`CONSOLE_SWITCH_LIFT`] straight up, which
/// carries it clear of the middle of the frame as it fades; only then is it replaced,
/// and in the second the row
/// just built comes down that same distance into place. Rebuilding between the two
/// phases rather than at the keypress is what lets the outgoing row leave at all:
/// once it has been despawned there is nothing left to animate.
#[derive(Resource, Default)]
pub(crate) struct ConsoleSwitch {
    /// Which phase the move is in, and how far through it — 0 to 1. Starts
    /// settled, so nothing is lifted before the first switch.
    pub(crate) phase: SwitchPhase,
}

/// Where a console switch has got to.
#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) enum SwitchPhase {
    /// Nothing moving.
    #[default]
    Settled,
    /// The row on screen is on its way up and out, this far through.
    Leaving(f32),
    /// Nothing is on screen: the row has gone, and the next one has not started to
    /// arrive. This far through the pause.
    Holding(f32),
    /// The row that replaced it is on its way down, this far through.
    Arriving(f32),
}

impl ConsoleSwitch {
    /// Start the move, called when the console changes.
    pub(crate) fn start(&mut self) {
        self.phase = SwitchPhase::Leaving(0.0);
    }

    /// Whether nothing should be on screen: the row on its way out, and the pause
    /// afterwards. The HUD holds its card back while this is true, so the words do
    /// not arrive over a row that has gone.
    pub(crate) fn leaving(&self) -> bool {
        matches!(
            self.phase,
            SwitchPhase::Leaving(_) | SwitchPhase::Holding(_)
        )
    }

    /// Advance by one frame's time. Returns true on the frame the leaving phase
    /// finishes, which is the moment to take the old row away and build the new
    /// one.
    pub(crate) fn advance(&mut self, dt: f32) -> bool {
        let step = dt / CONSOLE_SWITCH_SECONDS;
        match self.phase {
            SwitchPhase::Settled => false,
            SwitchPhase::Leaving(done) => {
                if done + step >= 1.0 {
                    // Out of frame: the moment to swap the library over, and nothing
                    // to see it happen through.
                    self.phase = SwitchPhase::Holding(0.0);
                    true
                } else {
                    self.phase = SwitchPhase::Leaving(done + step);
                    false
                }
            }
            SwitchPhase::Holding(done) => {
                let step = dt / CONSOLE_SWITCH_HOLD;
                if done + step >= 1.0 {
                    self.phase = SwitchPhase::Arriving(0.0);
                } else {
                    self.phase = SwitchPhase::Holding(done + step);
                }
                false
            }
            SwitchPhase::Arriving(done) => {
                self.phase = if done + step >= 1.0 {
                    SwitchPhase::Settled
                } else {
                    SwitchPhase::Arriving(done + step)
                };
                false
            }
        }
    }

    /// Whether a switch is in progress at all: the row is on its way out, away, or
    /// back. Nothing opens the detail view over a row that is moving.
    pub(crate) fn moving(&self) -> bool {
        self.phase != SwitchPhase::Settled
    }

    /// How much of the row shows, from 1 while it is settled, down to 0 as it leaves
    /// and back up as the next one arrives.
    ///
    /// This is the whole of the fade: one number for the row, which every material
    /// it is drawn with is scaled by. It is also what makes the leaving phase read
    /// as a change rather than as a row sliding off the top of the frame, which is
    /// what it was before there was a fade to go with it.
    pub(crate) fn row_alpha(&self) -> f32 {
        match self.phase {
            SwitchPhase::Settled => 1.0,
            SwitchPhase::Leaving(done) => 1.0 - done,
            // Nothing is on screen through the pause, and the row that arrives comes
            // up from nothing.
            SwitchPhase::Holding(_) => 0.0,
            SwitchPhase::Arriving(done) => done,
        }
    }

    /// How far above its place the row stands, in metres.
    ///
    /// The row that is leaving rises the whole way; the one arriving starts at that
    /// height and comes down. One direction for both, so the two read as a single
    /// movement rather than as two rows crossing — and the figures come from the
    /// switch, not from the console being switched to.
    pub(crate) fn lift(&self) -> f32 {
        match self.phase {
            SwitchPhase::Settled => 0.0,
            SwitchPhase::Leaving(done) => done * CONSOLE_SWITCH_LIFT,
            // Held clear of the frame through the pause, which is the whole point of
            // the pause: the library is swapped while nothing can be seen.
            SwitchPhase::Holding(_) => CONSOLE_SWITCH_LIFT,
            SwitchPhase::Arriving(done) => (1.0 - done) * CONSOLE_SWITCH_LIFT,
        }
    }
}

/// How far the selected case has been turned by hand. Holding the left mouse
/// button and dragging spins the case, so its spine and back can be read; the
/// turn stays put until a different case is selected.
#[derive(Resource, Default)]
pub(crate) struct CoverRotation {
    /// Turn about the case's vertical axis, in radians.
    pub(crate) yaw: f32,
    /// Tilt about its horizontal axis, in radians.
    pub(crate) pitch: f32,
    /// Whether the button was held on the previous frame.
    pub(crate) dragging: bool,
    /// Whether the right stick was pushed past its deadzone this frame — the pad's version of
    /// [`Self::dragging`], and what keeps a coast from running over the top of a stick that is
    /// still turning the case. `gamepad_input` writes it before `rotate_selected_case` reads it.
    pub(crate) stick: bool,
    /// How fast the hand has been turning it, in radians per second, kept from the last drag
    /// so the case can carry on after the button comes up. See [`CoverRotation::coast`].
    pub(crate) yaw_rate: f32,
    pub(crate) pitch_rate: f32,
    /// Whether the case is on its way back to its default orientation.
    ///
    /// Set when the selection moves and cleared when the case gets there. The row used to
    /// snap upright on a selection change, which in the detail view is the game leaving
    /// flipping over in a single frame as it slides out.
    pub(crate) homing: bool,
    /// Last cursor position seen, so movement can be turned into a delta.
    pub(crate) cursor: Vec2,
}

impl CoverRotation {
    /// Fold one frame of cursor movement in.
    ///
    /// Sideways is unchanged: dragging right turns the case's right edge away
    /// from the viewer. Up and down now lean the case the same way the stick
    /// does — dragging up leans the case *back*, the top away from the viewer —
    /// which is the opposite of what this did first. It was the other way up on
    /// purpose, on the theory that two controls doing two different gestures was
    /// worth more than consistency, and it was not: the drag is the control people
    /// reach for first, and having it lean the other way from the stick reads as
    /// the case fighting the hand rather than answering it.
    pub(crate) fn drag_by(&mut self, delta: Vec2) {
        self.turn_by(delta.x * DRAG_YAW_PER_PIXEL, delta.y * DRAG_PITCH_PER_PIXEL);
    }

    /// Fold one frame of the right stick in, and report whether it was asking for anything.
    ///
    /// A stick is a hand on the case as well, and its one difference from the mouse matters
    /// here: a drag says how *far* to turn and a stick says how *fast*, so what the stick
    /// leaves behind when it springs back is the speed the case was turning at. It comes out
    /// the same as the mouse's because the turn goes through [`Self::turn_by`] and the speed is
    /// measured from what that allowed, against the same limits — a stick pushed against a
    /// case's own back banks nothing, exactly as a pinned drag does not.
    ///
    /// Centred is not a hand on it at all: nothing is applied and the speed banked on the frame
    /// before stands, which is what `rotate_selected_case` coasts from.
    pub(crate) fn stick_by(&mut self, yaw: f32, pitch: f32, dt: f32) -> bool {
        if yaw == 0.0 && pitch == 0.0 {
            return false;
        }
        // A hand on the case is the end of any trip back to upright, as with a drag.
        self.homing = false;
        let before = (self.yaw, self.pitch);
        self.turn_by(yaw, pitch);
        self.note_spin(before, dt);
        true
    }

    /// Remember how fast the hand was turning the case, for the coast after it lets go.
    ///
    /// `before` is the angles as they were before this frame's drag, so the speed is measured
    /// from what the clamp actually allowed: a drag pushed against a limit does not bank a
    /// speed it could never have had to spend on the way back.
    ///
    /// Leaned towards rather than taken whole, because a mouse reports in jumps and one fast
    /// frame is not a spin. With no movement at all it still runs, which is what drags the
    /// speed back to nothing when the hand stops still before letting go.
    pub(crate) fn note_spin(&mut self, before: (f32, f32), dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let moved = Vec2::new(self.yaw - before.0, self.pitch - before.1) / dt;
        let lean = (dt / SPIN_SMOOTHING_SECONDS).clamp(0.0, 1.0);
        self.yaw_rate += (moved.x.clamp(-SPIN_MAX_RATE, SPIN_MAX_RATE) - self.yaw_rate) * lean;
        self.pitch_rate += (moved.y.clamp(-SPIN_MAX_RATE, SPIN_MAX_RATE) - self.pitch_rate) * lean;
    }

    /// Keep turning, at the speed the last drag left behind, slowing all the way out.
    ///
    /// Exponential decay, which is what a heavy object does: it leaves at the speed the hand
    /// gave it and eases to a stop rather than stopping dead. It never quite arrives, so the
    /// spin is cut off under [`SPIN_STOP_RATE`] — a case creeping a thousandth of a degree a
    /// frame is a case that never settles.
    pub(crate) fn coast(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        if self.yaw_rate.abs() < SPIN_STOP_RATE && self.pitch_rate.abs() < SPIN_STOP_RATE {
            self.stop();
            return;
        }
        self.turn_by(self.yaw_rate * dt, self.pitch_rate * dt);
        let decay = (-dt / SPIN_DECAY_SECONDS).exp();
        self.yaw_rate *= decay;
        self.pitch_rate *= decay;
    }

    /// Forget whatever speed the case had. The row does this; the details do not.
    pub(crate) fn stop(&mut self) {
        self.yaw_rate = 0.0;
        self.pitch_rate = 0.0;
    }

    /// Spend a frame with nothing turning the case: coast at the speed it was given, or put that
    /// speed down when there is nothing to watch it on.
    ///
    /// `lookable` is whether the details are up. The row does not coast — a case coasting through
    /// the fan it belongs to would turn as it slid past its neighbours, and there is nothing to
    /// look at there anyway — so the speed from a throw in the row is dropped rather than kept.
    ///
    /// A stick still pushed is a hand on the case as well, and a hand turns it itself: coasting
    /// under one would turn the case faster than the stick asks for. What the stick has banked
    /// is for the frame it springs back, which is a frame this runs on.
    pub(crate) fn let_go(&mut self, dt: f32, lookable: bool) {
        if self.stick {
            return;
        }
        if lookable {
            self.coast(dt);
        } else {
            self.stop();
        }
    }

    /// Turn back towards the default orientation, slowing all the way in.
    ///
    /// Exponential, like the spin, and cut off at [`TURN_HOME_STOP`]: a case creeping towards
    /// upright a hundredth of a degree a frame is a case that never arrives. Clears
    /// [`Self::homing`] when it gets there.
    pub(crate) fn home(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let decay = (-dt / TURN_HOME_SECONDS).exp();
        self.yaw *= decay;
        self.pitch *= decay;
        if self.yaw.abs() < TURN_HOME_STOP && self.pitch.abs() < TURN_HOME_STOP {
            self.yaw = 0.0;
            self.pitch = 0.0;
            self.homing = false;
        }
    }

    /// Turn by an angle, whatever the input: a drag arrives as pixels, a stick
    /// as an angle per frame.
    pub(crate) fn turn_by(&mut self, yaw: f32, pitch: f32) {
        // Clamped to half a turn each way: enough to inspect any face, not
        // enough to spin the case past its own back and lose the front.
        self.yaw = (self.yaw + yaw).clamp(-PI, PI);
        self.pitch = (self.pitch + pitch).clamp(-DRAG_PITCH_LIMIT, DRAG_PITCH_LIMIT);
    }

    /// The rotation to add on top of the case's coverflow pose.
    pub(crate) fn rotation(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }

    pub(crate) fn reset(&mut self) {
        self.yaw = 0.0;
        self.pitch = 0.0;
        self.stop();
    }
}

/// A case's four materials: the pair the case itself is drawn with, and the same
/// pair set up for its reflection.
///
/// The reflection's pair differ in how they handle transparency: the fade needs
/// alpha, but blending would draw both faces of the mirrored box on top of each
/// other and you would see the back of the case through its front. Its materials use
/// alpha-to-coverage instead, which is an opaque mode — the depth buffer still
/// decides what is in front — with the alpha used as a coverage mask rather than a
/// blend. See `scene::setup` for the two lines that do it, and `mirror` for why the
/// floor is not a reflecting plane yet.
#[derive(Clone)]
pub(crate) struct CaseMaterials {
    pub(crate) plastic: Handle<StandardMaterial>,
    pub(crate) art: Handle<StandardMaterial>,
    pub(crate) plastic_reflection: Handle<StandardMaterial>,
    pub(crate) art_reflection: Handle<StandardMaterial>,
}

/// Where the row wants a case to stand, before anything the detail view does to it.
///
/// Kept beside the transform rather than read back out of it, because the detail view's
/// turn ends up in the transform too. Blending towards the detail pose from the case's
/// *current* rotation — the eased one, still carrying last frame's turn — slerps the
/// turn away and then adds it again, which is what made the case appear to spin more
/// than once on its way forward. From the row's own target pose there is nothing to
/// undo: the turn is applied to a rotation that never contains one.
#[derive(Component, Default, Clone, Copy)]
pub(crate) struct RowPose {
    pub(crate) translation: Vec3,
    pub(crate) rotation: Quat,
    pub(crate) scale: Vec3,
}

/// Every case's four materials, in the row's own order.
///
/// Kept whole rather than flattened into the fade's list because the detail view
/// fades *one* case out of the row: which case a material belongs to is the one
/// thing the fade's own list throws away. Built with the row and thrown away with
/// it, so a console switch cannot leave the previous library's handles behind.
#[derive(Resource, Default)]
pub(crate) struct RowMaterials(pub(crate) Vec<CaseMaterials>);

/// Spawn one case, or the mirrored copy of it that sits under the floor.
///
/// The two share a shape. The copy wears the faded meshes and the reflection's
/// materials, and it neither casts nor receives a shadow.
pub(crate) fn spawn_case(
    commands: &mut Commands,
    meshes: &CaseMeshes,
    materials: &CaseMaterials,
    console: usize,
    spec: CaseSpec,
    selection: usize,
    index: usize,
    reflection: bool,
    lift: f32,
) {
    // Laid out where the case actually belongs. `case_layout` takes its distance
    // from the selection, and spawning from the bare index put the whole row
    // wherever it would sit if the *first* game were selected — so the easing then
    // dragged every case sideways to where it should have started, which is what
    // the row sliding left on a switch was.
    let (position, rotation, size) = case_layout(index as f32 - selection as f32);
    // A row that has just been built stands where the switch's lift says: the
    // easing in `layout_cases` then brings it down into place over the next
    // fraction of a second. Spawning it already in place would mean the row
    // arrived with nothing to show for the switch.
    let position = position + Vec3::Y * lift;
    // The case is the shape the meshes are built as, scaled to this console's
    // measurements. The scale has to be applied *before* the mirror: the
    // reflection reflects the case's own Y scale, so scaling a mirrored copy would
    // flip the case over instead of sizing it.
    let scale = size * spec.scale();
    let (position, rotation, scale) = if reflection {
        reflect_in_floor((position, rotation, scale), reflection_floor(scale.y))
    } else {
        (position, rotation, scale)
    };

    let children = if reflection {
        [
            (
                meshes.reflection_shell.clone(),
                materials.plastic_reflection.clone(),
            ),
            (
                meshes.reflection_art[index].clone(),
                materials.art_reflection.clone(),
            ),
        ]
    } else {
        [
            (meshes.shell.clone(), materials.plastic.clone()),
            // The sleeve is per game, because its panel boundaries are baked in.
            (meshes.art[index].clone(), materials.art.clone()),
        ]
    };

    commands
        .spawn((
            Transform::from_translation(position)
                .with_rotation(rotation)
                .with_scale(scale),
            Visibility::default(),
            CaseItem {
                index,
                art: materials.art.clone(),
                reflection,
            },
            // Where the row wants it, before the detail view gets a say: see `RowPose`.
            RowPose {
                translation: position,
                rotation,
                scale,
            },
            OfConsole(console),
        ))
        .with_children(|case_entity| {
            for (mesh, material) in children {
                // The reflections take part in the shadowing rather than being shut out of
                // it — a reflection throws its own soft shadow onto the reflections behind
                // it, the way a case does onto the cases behind it.
                case_entity.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::default()));
            }
        });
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
pub(crate) fn case_layout(offset: f32) -> (Vec3, Quat, Vec3) {
    case_layout_in(offset, &Tuning::default())
}

/// The same, with the arc's numbers taken from the debug popup rather than from
/// [`crate::theme`]. `case_layout` is this at the shipped values, so the tests
/// that pin the row down are testing what the app is built with.
pub(crate) fn case_layout_in(offset: f32, tuning: &Tuning) -> (Vec3, Quat, Vec3) {
    let wanted = offset * tuning.arc_step;
    let theta = wanted.clamp(-ARC_MAX_ANGLE, ARC_MAX_ANGLE);
    let over = (wanted.abs() - ARC_MAX_ANGLE).max(0.0);

    // Only the selection comes forward; everything else holds the arc, so the
    // row keeps its shape as the selection moves along it.
    let forward = if offset == 0.0 {
        tuning.select_forward
    } else {
        0.0
    };

    let translation = Vec3::new(
        tuning.arc_radius * theta.sin(),
        0.0,
        -tuning.arc_radius * (1.0 - theta.cos()) - over * ARC_RECEDE + forward,
    );
    // Left of the selection, a case is turned to the right; right of it, to the
    // left. `ARC_YAW_GAIN` leans on that without moving anything: the positions come
    // from the arc alone, so only the facing changes.
    //
    // The gained turn is clamped by the same limit the arc is. `ARC_MAX_ANGLE` is
    // what keeps a case from turning past a quarter turn and showing more edge than
    // cover; leaning on the turn must not sneak past it, so past the limit the gain
    // does nothing at all.
    let yaw = (theta * ARC_YAW_GAIN).clamp(-ARC_MAX_ANGLE, ARC_MAX_ANGLE);
    let rotation = Quat::from_rotation_y(-yaw);
    // Every case is [`CASE_SCALE`] of a real one, which is what makes the row
    // shorter in the frame and leaves the title card its room underneath.
    let scale = Vec3::splat((1.0 - offset.abs() * SCALE_FALLOFF).max(0.55) * tuning.art);

    (translation, rotation, scale)
}

/// The floor reflection of a case: same X and Z, dropped below the floor, with
/// the Y scale inverted so the geometry really is mirrored.
///
/// Mirroring also has to be applied to the orientation. Seen in the floor, a
/// case turned away from the viewer turns *towards* them instead, and a case
/// tilted back tilts forward: in the rotation's Y-X-Z angles that leaves the
/// yaw alone and negates the tilt and roll.
pub(crate) fn reflect_in_floor(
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

/// The mirror plane a case of scale `scale_y` is reflected in.
///
/// A case is centred on the origin, so one a step or two off the selection — scaled down
/// by [`SCALE_FALLOFF`] — has its foot *higher* than a full-size case's does. Reflecting
/// every case in the one [`FLOOR_Y`], which is the bottom of a full-size case, then left
/// the fanned-out cases hanging well above their own reflections, and the row's reflections
/// spread out from the one under the selection. Raising the plane by the height the case has
/// lost to its scale puts every reflection the same 0.015 under its own foot — so they meet
/// the cases alike — while the lift a console switch raises a case by still parts it from
/// its image by twice the lift.
pub(crate) fn reflection_floor(scale_y: f32) -> f32 {
    FLOOR_Y + 0.5 * CASE_H * (CASE_SCALE - scale_y)
}

/// Hold the left mouse button and drag to turn the selected case: sideways to
/// swing its spine and back into view, up and down to tilt it. The turn stays
/// put afterwards, and is dropped when a different case is selected.
pub(crate) fn rotate_selected_case(
    time: Res<Time>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut motion: EventReader<CursorMoved>,
    selection: Res<Selection>,
    detail: Res<DetailView>,
    mut cover: ResMut<CoverRotation>,
) {
    // Selecting another case turns the cover back to its default orientation — eased over a
    // few frames rather than snapped. In the detail view the game leaving is drawn with this
    // same turn, so a snap is the old boxart flipping over in one frame as it slides out.
    let dt = time.delta_secs();
    if selection.is_changed() {
        cover.stop();
        cover.homing = true;
    }
    if cover.homing && !cover.dragging {
        cover.home(dt);
    }

    // The drag keeps working while the details are open: the case is yours to handle
    // there too, and the detail view's pose is built on top of whatever this leaves —
    // see `layout_detail_case`.

    // Follow the cursor every frame, dragging or not, so the first frame of a
    // drag measures movement from where the cursor actually is.
    let mut delta = Vec2::ZERO;
    for event in motion.read() {
        delta += event.position - cover.cursor;
        cover.cursor = event.position;
    }

    cover.dragging = buttons.pressed(MouseButton::Left);
    if cover.dragging {
        // A hand on the case is the end of any trip back to upright.
        cover.homing = false;
        // Every frame, moved or not: a frame with no movement is what drags the speed back
        // to nothing, so a hand that stops still before letting go throws nothing.
        let before = (cover.yaw, cover.pitch);
        cover.drag_by(delta);
        cover.note_spin(before, dt);
    } else {
        cover.let_go(dt, detail.is_open());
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
pub(crate) fn visible_cases(aspect: f32, count: usize) -> usize {
    visible_cases_in(aspect, &Tuning::default(), count)
}

/// The same, with the arc's numbers taken from the debug popup rather than from
/// [`crate::theme`]: widen the step or shorten the radius and more of the library
/// lands inside the window.
pub(crate) fn visible_cases_in(aspect: f32, tuning: &Tuning, count: usize) -> usize {
    // Bevy's camera takes a *vertical* fov, so the horizontal half-extent at
    // depth `d` is tan(fov / 2) * aspect * d.
    let half_width_per_depth = (CAMERA_FOV * 0.5).tan() * aspect;
    let spread_until = (ARC_MAX_ANGLE / tuning.arc_step).floor() as usize;

    let mut steps_each_side = 0;
    for step in 1..=spread_until {
        let (position, _, _) = case_layout_in(step as f32, tuning);
        let depth = CAMERA_Z - position.z;
        if position.x.abs() > half_width_per_depth * depth {
            break;
        }
        steps_each_side = step;
    }

    (1 + 2 * steps_each_side).min(count)
}

/// Animate every case towards its fanned-out coverflow position.
pub(crate) fn layout_cases(
    time: Res<Time>,
    selection: Res<Selection>,
    cover: Res<CoverRotation>,
    tuning: Res<Tuning>,
    switching: Res<ConsoleSwitch>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut query: Query<(&CaseItem, &mut Transform, &mut RowPose)>,
) {
    for (case, mut transform, mut pose) in &mut query {
        let chosen = case.index == selection.index;
        let offset = case.index as f32 - selection.index as f32;
        let (position, mut rotation, scale) = case_layout_in(offset, &tuning);
        // A switch brings the whole row down from above. One lift for the row
        // rather than one per case, so it arrives together, and it is eased by the
        // same smoothing everything else here is.
        let position = position + Vec3::Y * switching.lift();

        // The selected case carries the hand-turned rotation on top of its
        // coverflow pose; its reflection mirrors that like any other.
        if chosen {
            rotation = cover.rotation() * rotation;
        }
        let (target_pos, target_rot, target_scale) = if case.reflection {
            reflect_in_floor((position, rotation, scale), reflection_floor(scale.y))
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

        // Where the row is aiming, kept whole and unspun for the detail view to blend
        // from — see `RowPose`.
        pose.translation = target_pos;
        pose.rotation = target_rot;
        pose.scale = target_scale;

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
