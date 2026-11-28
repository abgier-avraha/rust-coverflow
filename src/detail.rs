//! The detail view: the selected case spun forward to take the left half of the
//! frame, with the game's own screen to its right.
//!
//! One number drives all of it — [`DetailView::progress`], from shut to open. The
//! case's move, the fade over the rest of the row and the panel all read it, so they
//! cannot drift apart, and shutting is the same animation run backwards.

use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::input::mouse::MouseButton;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use std::f32::consts::TAU;

use crate::gamecube::*;
use crate::hud::*;
use crate::library::*;
use crate::prompts::*;
use crate::row::*;
use crate::theme::*;

/// Where the detail view has got to.
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub(crate) struct DetailView {
    pub(crate) phase: DetailPhase,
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
    /// is where it is turned around: everything downstream — the case's move, the spin
    /// and the fades — only ever sees how open the view is.
    pub(crate) fn progress(&self) -> f32 {
        match self.phase {
            DetailPhase::Closed => 0.0,
            DetailPhase::Opening(done) => done,
            DetailPhase::Closing(done) => 1.0 - done,
            DetailPhase::Open => 1.0,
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

    /// How far round the case's extra turn has got, in radians.
    ///
    /// A whole number of turns over the whole move — see [`DETAIL_TURNS`] — so it ends
    /// where it began and the case arrives the way up it started. Ending at any other
    /// angle would leave it showing its back.
    pub(crate) fn spin(&self) -> f32 {
        ease(self.progress()) * TAU * DETAIL_TURNS
    }
}

/// Smoothstep: slow at both ends, quick through the middle.
///
/// Exponential decay, which the row settles with, never arrives — right for a case
/// following the cursor, wrong for an animation with a duration.
pub(crate) fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where the selected case stands and how big it is while the details are open:
/// brought forward, standing on the floor, filling the left half of the frame.
///
/// Pure, so the arrangement can be checked against the frame without a camera. The
/// case may neither cross the middle of the frame nor reach past its left edge at any
/// aspect ratio: the height is what it would like to be and the width is what it may
/// be, and the smaller wins, so a narrow frame shrinks the case rather than pushing it
/// off the side.
pub(crate) fn detail_pose(aspect: f32, spec: CaseSpec) -> (Vec3, Quat, Vec3) {
    let visible_height = 2.0 * DETAIL_DISTANCE * (CAMERA_FOV * 0.5).tan();
    let visible_width = visible_height * aspect.max(0.05);

    let size = (DETAIL_HEIGHT * visible_height / CASE_H)
        .min(2.0 * (DETAIL_CENTRE - DETAIL_EDGE) * visible_width / CASE_W);

    // Standing on the floor line the row's own cases stand on, so its reflection
    // still meets its foot: only X and Z move, and only the size changes.
    let foot = FLOOR_Y + 0.015;
    let translation = Vec3::new(
        (DETAIL_CENTRE - 0.5) * visible_width,
        foot + 0.5 * spec.height * size,
        CAMERA_Z - DETAIL_DISTANCE,
    );

    (
        translation,
        Quat::from_rotation_y(DETAIL_YAW),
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

/// Run the animation, and the Play button's flash with it.
pub(crate) fn advance_detail(
    time: Res<Time>,
    mut detail: ResMut<DetailView>,
    mut play: ResMut<PlayFlash>,
) {
    play.0.tick(time.delta());
    if detail.moving() {
        detail.advance(time.delta_secs());
        // Told about the change either way: the step that finishes a move may not move
        // the number, and everything that reads it has to see the move end.
        detail.set_changed();
    }
}

/// The click that picks a case, and the keys that open and shut the view.
///
/// A click anywhere on a case brings that game forward: the row shifts it to the middle
/// if it was not there, and its details open either way, so picking a game and opening
/// it is one gesture rather than two. Space opens whatever is selected while the row is
/// up, and plays it once the details are open — the same key, doing the same job on the
/// far side of the transition, which is what makes it learnable. Escape, the right
/// button or a pad's east button shuts the view.
pub(crate) fn detail_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    gamepads: Query<&Gamepad>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    console: Res<CurrentConsole>,
    switching: Res<ConsoleSwitch>,
    pointer: Res<PointerOn>,
    mut detail: ResMut<DetailView>,
    mut selection: ResMut<Selection>,
    mut play: ResMut<PlayFlash>,
    cases: Query<(&CaseItem, &GlobalTransform)>,
) {
    let pad = gamepads.iter().next();

    if detail.is_open() {
        // Out: Escape, the right button, or a pad's east button.
        if keys.just_pressed(KeyCode::Escape)
            || mouse.just_pressed(MouseButton::Right)
            || pad.is_some_and(|pad| pad.just_pressed(GamepadButton::East))
        {
            detail.close();
            return;
        }

        // Play: Space, the key that brought the game forward in the first place — and
        // the pad's bottom button, and Enter, which do the same thing on their own
        // devices. The row's own P is deliberately absent: it means Play in the row,
        // and a key that means a different action on each screen is a key nobody can
        // learn.
        let confirm = keys.just_pressed(KeyCode::Space)
            || keys.just_pressed(KeyCode::Enter)
            || pad.is_some_and(|pad| pad.just_pressed(GamepadButton::South));
        let clicked_the_case = mouse.just_pressed(MouseButton::Left)
            && windows.get_single().is_ok_and(|window| {
                window
                    .cursor_position()
                    .is_some_and(|cursor| cursor.x < window.width() * 0.5)
            });
        if confirm || clicked_the_case {
            let title = console
                .console()
                .games
                .get(selection.index)
                .map_or("?", |game| game.title);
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
        if !switching.moving() {
            detail.open();
        }
        return;
    }

    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    // A click that landed on one of the action row's items belongs to that item: the
    // row is on screen whenever the details are shut, and both want the click. The
    // pointer's own hover is what tells them apart, and it is set the frame the
    // pointer arrives, so a click always follows a hover.
    if pointer.hovered.is_some() || pointer.pressed.is_some() {
        return;
    }
    let Ok(window) = windows.get_single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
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

    match case_at_cursor(cursor, &found) {
        // Any case the pointer lands on is brought forward. If it was not the one in
        // the middle the row shifts it there on the way, so the click picks the game
        // and opens it in one gesture rather than needing a second click on the case
        // once it has arrived.
        Some(index) => {
            if index != selection.index {
                selection.index = index;
            }
            if !switching.moving() {
                detail.open();
            }
        }
        None => {}
    }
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
    let (translation, pose_rotation, scale) = detail_pose(aspect, console.console().case);
    // Whatever the hand has done to it comes along: the case can be turned to read its
    // back while it is forward, exactly as it can in the row, and the drag and the stick
    // are not held back while the details are open.
    let rotation = cover.rotation() * pose_rotation;
    let eased = ease(progress);
    // The turn, applied after the blend. Slerping towards a rotation a whole turn away
    // would travel the short way round and lose it, so it is a rotation of its own.
    let spin = Quat::from_rotation_y(detail.spin());

    for (case, row, mut transform) in &mut cases {
        if case.index != selection.index {
            continue;
        }
        let (to_translation, to_rotation, to_scale) = if case.reflection {
            reflect_in_floor((translation, rotation, scale), FLOOR_Y)
        } else {
            (translation, rotation, scale)
        };

        transform.translation = row.translation.lerp(to_translation, eased);
        transform.rotation = row.rotation.slerp(to_rotation, eased) * spin;
        transform.scale = row.scale.lerp(to_scale, eased);
    }
}

/// Fade every case but the selected one.
///
/// The selected case keeps its own materials: it is what the view is about, and with
/// the badge and the backdrop it is what stays.
pub(crate) fn fade_detail(
    detail: Res<DetailView>,
    selection: Res<Selection>,
    cases: Res<RowMaterials>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut applied: Local<Option<f32>>,
) {
    let progress = detail.progress();
    // Nothing is written once the row is at the tint it should be: this would
    // otherwise dirty thirty materials every frame to no effect.
    if *applied == Some(progress) {
        return;
    }
    *applied = Some(progress);

    let hidden = 1.0 - ease(progress);
    for (index, case) in cases.0.iter().enumerate() {
        let alpha = if index == selection.index { 1.0 } else { hidden };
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
}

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
pub(crate) fn spawn_detail_panel(mut commands: Commands, asset_server: Res<AssetServer>) {
    let body = asset_server.load(FONT_REGULAR);
    let heading = asset_server.load(FONT_BOLD);
    let ink = DETAIL_INK;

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

            // The rule under the title, the way concept-art/3.png separates the name
            // from the rest of the panel.
            panel.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(1.0),
                    margin: UiRect::vertical(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(SEPARATOR_INK.into()),
                DetailPlate {
                    fill: SEPARATOR_INK,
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

            // Everything above the button, so the button sits on the panel's floor
            // however long the description turns out to be.
            panel.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });

            panel
                .spawn((
                    Button,
                    PlayButton,
                    Interaction::default(),
                    Node {
                        width: Val::Percent(74.0),
                        height: Val::Px(DETAIL_BUTTON_HEIGHT),
                        align_self: AlignSelf::Center,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        column_gap: Val::Px(14.0),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(DETAIL_BUTTON_INK.into()),
                    BorderColor(DETAIL_BUTTON_EDGE.into()),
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
                            image: asset_server.load(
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
        });
}

/// Fade the action row's trim: the hotkey prompts and the rules between the items.
///
/// The prompts are white pictures of buttons, and `update_prompts` owns which picture
/// each one is; this owns how much of each shows, and the rules are one fixed colour
/// that only ever needs scaling. Written every frame rather than only while the view
/// moves, because a device change can replace a prompt's image at any moment and it
/// would otherwise come back at full strength behind the details.
pub(crate) fn fade_action_trim(
    detail: Res<DetailView>,
    mut prompts: Query<&mut ImageNode, With<ActionPrompt>>,
    mut rules: Query<&mut BackgroundColor, With<ActionSeparator>>,
) {
    let visible = 1.0 - ease(detail.progress());

    for mut image in &mut prompts {
        image.color = PROMPT_INK.with_alpha(visible).into();
    }
    for mut rule in &mut rules {
        rule.0 = SEPARATOR_INK.with_alpha(SEPARATOR_INK.alpha * visible).into();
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
    mut lines: Query<(&DetailLine, &mut Text)>,
) {
    if !selection.is_changed() && !console.is_changed() {
        return;
    }

    let game = console.console().games.get(selection.index);
    for (line, mut text) in &mut lines {
        text.0 = match line {
            DetailLine::Title => game.map_or("?", |game| game.title).to_string(),
            DetailLine::Meta => game.map_or("", |game| game.meta).to_string(),
            DetailLine::Body => game.map_or("", |game| game.blurb).to_string(),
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
    mut plates: Query<(&DetailPlate, &mut BackgroundColor, &mut BorderColor)>,
    mut texts: Query<(&DetailInk, &mut TextColor)>,
    mut images: Query<(&DetailInk, &mut ImageNode)>,
) {
    let progress = detail.progress();
    let shown = ease(progress);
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
    for (plate, mut fill, mut edge) in &mut plates {
        fill.0 = plate.fill.with_alpha(plate.fill.alpha * shown).into();
        edge.0 = plate.edge.with_alpha(plate.edge.alpha * shown).into();
    }
    for (ink, mut colour) in &mut texts {
        colour.0 = ink.0.with_alpha(ink.0.alpha * shown).into();
    }
    for (ink, mut image) in &mut images {
        image.color = ink.0.with_alpha(ink.0.alpha * shown).into();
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
    selection: Res<Selection>,
    mut play: ResMut<PlayFlash>,
    mut was_pressed: Local<bool>,
    mut buttons: Query<(&Interaction, &mut BackgroundColor, &mut BorderColor), With<PlayButton>>,
) {
    let shown = ease(detail.progress());
    let flash = play.strength();
    let mut pressed_now = false;

    for (interaction, mut fill, mut edge) in &mut buttons {
        if *interaction == Interaction::Pressed {
            pressed_now = true;
        }
        // A pointer on it and a flash both read as lit; there is nothing else the
        // button can be doing while the details are open.
        let (ink, rim) = if *interaction != Interaction::None || flash > 0.0 {
            (DETAIL_BUTTON_INK_LIT, DETAIL_BUTTON_EDGE_LIT)
        } else {
            (DETAIL_BUTTON_INK, DETAIL_BUTTON_EDGE)
        };
        fill.0 = ink.with_alpha(ink.alpha * shown).into();
        edge.0 = rim.with_alpha(rim.alpha * shown).into();
    }

    if pressed_now && !*was_pressed && detail.is_open() {
        let title = console
            .console()
            .games
            .get(selection.index)
            .map_or("?", |game| game.title);
        play.start(title);
    }
    *was_pressed = pressed_now;
}
