//! The title card and the action row.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::prelude::*;

use crate::detail::*;
use crate::library::*;
use crate::prompts::*;
use crate::row::*;
use crate::theme::*;

/// The parts of the HUD that follow the selection.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HudPart {
    /// The big game title.
    Title,
    /// Genre, players and year.
    Meta,
    /// "3 / 12" up in the corner.
    Counter,
}

/// The colour a HUD text element fades towards.
///
/// Kept beside `TextColor` rather than read back out of it, so a fade can restore
/// the element's own ink instead of guessing at it.
#[derive(Component)]
pub(crate) struct HudInk(pub(crate) Color);

/// The soft shadow behind the title card — see `hud_scrim_texture`.
///
/// It carries no state of its own: `fade_hud` scales its alpha, and it is kept steady as
/// the selection moves, because it is ground for the words rather than something the card
/// says. Only the detail view takes it away.
#[derive(Component)]
pub(crate) struct HudScrim;

/// The box the action row sits in — see [`ACTION_BOX_INK`].
///
/// It carries its own two colours for the same reason [`HudScrim`] carries none and
/// `detail::DetailPlate` carries two: whatever fades them has to fade from the value the
/// theme chose rather than from a colour invented at the point of fading. The box is ground
/// for the row rather than part of what the row says, so it fades on the detail view and
/// not on a press or a console switch.
#[derive(Component)]
pub(crate) struct ActionRowBox {
    pub(crate) fill: Srgba,
    pub(crate) edge: Srgba,
}

/// How far the title card has faded in since the selection last changed: 0 the
/// frame after a change, 1 once it has settled.
///
/// `update_hud` replaces the strings instantly, so without this the words arrive
/// in one frame while the cases take about a tenth of a second to glide — two
/// different kinds of motion in the same gesture. Fading the card in makes the
/// text arrive with the row instead of ahead of it.
#[derive(Resource)]
pub(crate) struct HudFade(pub(crate) f32);

impl Default for HudFade {
    fn default() -> Self {
        Self(1.0)
    }
}

/// How long the title card takes to fade in, in seconds.
pub(crate) const HUD_FADE_SECONDS: f32 = 0.16;

/// The action row, in order.
///
/// All four are drawn alike — one prompt, one label, one width — and which of them wears an
/// icon is [`ACTION_ICONS`]. concept-art/1.png paints its first action in the accent, which is
/// the one thing about this row that has been left off: four bare labels read as one row, and a
/// single coloured one reads as the selected item of four rather than as the one that happens
/// to be first.
pub(crate) const ACTIONS: [(Icon, &str); 4] = [
    (Icon::Play, "Play"),
    (Icon::Details, "Details"),
    (Icon::Settings, "Settings"),
    (Icon::Favourite, "Add to Favorites"),
];

/// Which actions wear their icon, in the row's order.
///
/// Only the favourite. The other three are the prompt and the word alone, which is the clearer
/// row: the prompt already says which button it is, and a play triangle beside the word "Play"
/// says the same thing twice. The one icon left marks the one action whose name is not the whole
/// of it — the star is what the eye lands on before it reads "Add to Favorites".
pub(crate) const ACTION_ICONS: [bool; 4] = [false, false, false, true];

/// One of the actions in the row.
#[derive(Component, Clone, Copy)]
pub(crate) struct Action {
    pub(crate) index: usize,
}

/// An action's label. Carries the index so the row's state can be applied to it.
#[derive(Component)]
pub(crate) struct ActionLabel(pub(crate) usize);

/// An action's icon. Same.
#[derive(Component)]
pub(crate) struct ActionIcon(pub(crate) usize);

/// The hotkey prompt shown to the left of an action's icon: a keycap or a pad
/// button, out of `assets/textures/input`. Which one is `prompts`' business.
#[derive(Component)]
pub(crate) struct ActionPrompt(pub(crate) usize);

/// An action's icon shadow: the dim copies drawn behind the icon.
///
/// The index is kept and no longer read: every copy is one colour in every state
/// now, so nothing needs to know which action it belongs to. It is what you would
/// want back if the copies ever went back to being a state-coloured stroke.
#[derive(Component)]
pub(crate) struct ActionIconOutline(#[allow(dead_code)] pub(crate) usize);

/// An action's label shadow: the dim copies of the words drawn behind them. The
/// index is kept and no longer read, for the same reason as the icon's.
#[derive(Component)]
pub(crate) struct ActionLabelOutline(#[allow(dead_code)] pub(crate) usize);

/// Where the keyboard or gamepad is in the action row.
///
/// The pointer needs none of this — `Interaction` reports hover and press on
/// each action by itself — but a player with a pad in their hands has no pointer
/// to move, and until this existed there was no way to reach the buttons at all.
#[derive(Resource, Default)]
pub(crate) struct ActionRow {
    /// Which action the focus ring is on.
    pub(crate) focused: usize,
    /// Whether the keyboard or pad is in the row. While it is, the d-pad moves
    /// between actions instead of scrolling the library.
    pub(crate) engaged: bool,
    /// A action pressed from the keyboard or pad, and how long the flash has left.
    pub(crate) flash: Option<(usize, f32)>,
}

/// Which action the pointer is over, and which it is holding down.
#[derive(Resource, Default)]
pub(crate) struct PointerOn {
    pub(crate) hovered: Option<usize>,
    pub(crate) pressed: Option<usize>,
    /// The platform prompt the pointer is over, if it is over one of those instead.
    ///
    /// The two beside the badge are buttons as surely as the row's items are, but they are
    /// not actions and have no index: what anything downstream needs to know is whether the
    /// pointer is on one, so that a click there belongs to the prompt rather than to whatever
    /// the 3D scene has underneath it.
    pub(crate) platform: Option<PlatformStep>,
}

/// How long a press from the keyboard or pad flashes for, in seconds.
pub(crate) const ACTION_FLASH: f32 = 0.14;

/// What an action looks like in one state.
///
/// There is no fill: a state shows in the colour of the label and the icon. There
/// used to be a stroke round both of them as well, which is what the concept art
/// offers — type and icons with a stroke rather than boxes to sit in — and a soft
/// shadow has taken its place. The shadow is one colour in every state, so the ink
/// is what is left to say what is happening.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ItemLook {
    /// Colour of the label and the icon.
    pub(crate) ink: Srgba,
    /// The stroke that used to be drawn round the label and the icon, now kept and
    /// no longer drawn: the soft shadow that replaced it is one fixed colour in
    /// every state, so nothing in the scene reads this. The tests still do — it is
    /// what keeps the three states distinguishable — and it is the value to hand
    /// back if the stroke ever comes back.
    #[allow(dead_code)]
    pub(crate) outline: Srgba,
}

/// Resolve one action's state into an ink colour and an outline colour.
///
/// Three states, in order of precedence: pressed, focused, hovered — and at rest,
/// which all four actions share, because nothing in the row is more important than
/// the rest of the row. Pressed wins over everything, so clicking the item that
/// already has the focus still reads as a press. The outline is what a player with
/// a pad and no pointer has to go by, so focus gets the ring's own colour, a press
/// gets the accent, and hover gets a paler version of the ring. Pure, so every
/// state can be checked without a running interface.
pub(crate) fn item_look(hovered: bool, focused: bool, pressed: bool) -> ItemLook {
    let (ink, outline) = if pressed {
        (ITEM_INK_STRONG, OUTLINE_INK)
    } else if focused {
        (ITEM_INK_STRONG, ITEM_RING)
    } else if hovered {
        (ITEM_INK_STRONG, ITEM_RING.with_alpha(0.55))
    } else {
        (ITEM_INK, ITEM_RING.with_alpha(0.0))
    };

    ItemLook { ink, outline }
}

/// The next action in the row, wrapping at both ends. Pure, so the wrap can be
/// tested.
pub(crate) fn next_focus(current: usize, count: usize, backwards: bool) -> usize {
    if count == 0 {
        return 0;
    }
    if backwards {
        (current + count - 1) % count
    } else {
        (current + 1) % count
    }
}

/// A line of the title card: the words, and a soft shadow behind them.
///
/// The shadow is eight copies of the same words at low alpha, spread down and to
/// the right — see [`TEXT_SHADOW_OFFSETS`]. There is no blur to be had in Bevy
/// 0.15, so a cluster of dim copies is what a soft edge is; they carry the same
/// [`HudPart`] as the words so the systems that swap the card's text and fade it
/// in reach them without knowing they exist.
pub(crate) fn spawn_card_line(
    parent: &mut ChildBuilder<'_>,
    font: Handle<Font>,
    size: f32,
    ink: Srgba,
    shadow: Srgba,
    part: HudPart,
) {
    parent.spawn(Node::default()).with_children(|words| {
        let shadow = shadow.with_alpha(shadow.alpha * TEXT_SHADOW_ALPHA);
        for (ox, oy) in TEXT_SHADOW_OFFSETS {
            words.spawn((
                Text::new(""),
                TextFont {
                    font: font.clone(),
                    font_size: size,
                    ..default()
                },
                TextColor(shadow.into()),
                HudInk(shadow.into()),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(ox * TEXT_SHADOW_PX),
                    top: Val::Px(oy * TEXT_SHADOW_PX),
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

/// Keep the HUD in sync with the current selection.
pub(crate) fn update_hud(
    selection: Res<Selection>,
    console: Res<CurrentConsole>,
    shelf: Res<Shelf>,
    mut fade: ResMut<HudFade>,
    mut parts: Query<(&mut Text, &HudPart)>,
) {
    // A console switch changes the library, the titles and the counter at once, so
    // it has to bring the card back the same way selecting a case does.
    if !selection.is_changed() && !console.is_changed() {
        return;
    }

    // Start the card's fade from nothing, so the new words arrive with the row
    // instead of snapping in ahead of it.
    fade.0 = 0.0;

    // The words come from the console's library rather than from the row. The row
    // is rebuilt a frame after the console changes — the one on screen has to leave
    // first — so asking it for the title gave a moment of the previous console's
    // game under the new console's badge, and since the card only redraws when the
    // selection or the console changes, that wrong name then stayed put.
    let games = shelf.games(console.0);
    let game = games.get(selection.index);
    let title = game.map_or("?", |game| game.title.as_str());
    let meta = game.map_or("", |game| game.meta.as_str());
    // Nothing scanned on this console is a shelf with no cases, and the counter
    // says so rather than reading "1 / 0" under an empty row.
    let counter = if games.is_empty() {
        "0 / 0".to_string()
    } else {
        format!("{} / {}", selection.index + 1, games.len())
    };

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
pub(crate) fn track_pointer(
    interactions: Query<(&Action, &Interaction)>,
    platform: Query<(&PlatformPrompt, &Interaction)>,
    mut pointer: ResMut<PointerOn>,
) {
    pointer.hovered = None;
    pointer.pressed = None;
    // The two prompts beside the badge first: they are not actions, so the only thing the
    // pointer's state can say about them is that it is on one of them.
    pointer.platform = platform
        .iter()
        .find(|(_, interaction)| **interaction != Interaction::None)
        .map(|(prompt, _)| prompt.0);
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
/// Tab and Shift+Tab move between the actions and engage the row; Enter or Space
/// presses the focused one, which flashes its press colour. The row is decoration
/// — nothing is wired to it yet — so a flash is the honest amount of feedback to
/// give rather than pretending something happened.
///
/// Each action also has a hotkey of its own, and that one does not care where the
/// focus is: Space, I, S and F on the keyboard, and the face buttons on a pad. They are
/// what the prompts beside the labels promise, so they have to mean the action beside
/// them and not "whichever one happens to be focused".
///
/// The pad's bottom button is the exception, and has been since the detail view
/// arrived: it brings the selected game forward, which is what the same button does
/// once the details are open. It is not a fourth hotkey for the row, so it is left out
/// of the scan below.
///
/// Space is Play on both screens for the same reason: it is the key that picks a game
/// up, so it is the key that starts it.
///
/// Tab still walks the row, and the d-pad still moves between the actions while the row
/// is engaged, so nothing has been lost by it.
///
/// On a pad the d-pad moves the focus while the row is engaged and scrolls the
/// library while it is not, so one control does both without a modifier key. The
/// left stick always scrolls.
pub(crate) fn action_row_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    detail: Res<DetailView>,
    mut row: ResMut<ActionRow>,
) {
    // Faded out behind the detail view, so nothing in it answers: a hotkey pressed
    // there belongs to the case on screen rather than to an invisible row.
    if detail.is_open() {
        return;
    }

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
    let press = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);

    // The keyboard's own four, whatever has the focus. On a pad the bottom button is
    // left out: it brings the selected game forward now, so it is not also a flash of
    // the row's Play — see `detail_input`.
    let mut hotkey = KEYS
        .iter()
        .position(|key| keys.just_pressed(*key))
        .or_else(|| {
            gamepads.iter().next().and_then(|pad| {
                BUTTONS
                    .iter()
                    .skip(1)
                    .position(|button| pad.just_pressed(*button))
                    .map(|index| index + 1)
            })
        });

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
        }
    }

    for _ in 0..steps.unsigned_abs() {
        row.focused = next_focus(row.focused, ACTIONS.len(), steps < 0);
    }

    if let Some(index) = hotkey.take() {
        row.flash = Some((index, ACTION_FLASH));
    } else if press {
        row.flash = Some((row.focused, ACTION_FLASH));
    }
}

/// Paint the action row from its state.
///
/// One system owns what an action looks like, so the four of them cannot drift
/// apart, and the pointer and the pad are resolved through the same function.
pub(crate) fn apply_action_row(
    row: Res<ActionRow>,
    pointer: Res<PointerOn>,
    detail: Res<DetailView>,
    mut labels: Query<(&ActionLabel, &mut TextColor), Without<ActionLabelOutline>>,
    mut icons: Query<(&ActionIcon, &mut ImageNode), Without<ActionIconOutline>>,
    mut label_outlines: Query<(&ActionLabelOutline, &mut TextColor), Without<ActionLabel>>,
    mut icon_outlines: Query<(&ActionIconOutline, &mut ImageNode), Without<ActionIcon>>,
) {
    // The row fades with everything else the detail view is not about.
    let visible = 1.0 - detail.along();
    let look = |index: usize| -> ItemLook {
        let pressed = pointer.pressed == Some(index)
            || row
                .flash
                .is_some_and(|(flash, left)| flash == index && left > 0.0);
        let hovered = pointer.hovered == Some(index);
        let focused = row.engaged && row.focused == index;
        item_look(hovered, focused, pressed)
    };

    for (label, mut text) in &mut labels {
        let ink = look(label.0).ink;
        text.0 = ink.with_alpha(ink.alpha * visible).into();
    }
    for (icon, mut image) in &mut icons {
        let ink = look(icon.0).ink;
        image.color = ink.with_alpha(ink.alpha * visible).into();
    }
    // The shadow copies are one colour in every state. A shadow that changed colour
    // when the pointer arrived would be a highlight, and its job is to hold the
    // words and the icons off the artwork rather than to say what is happening —
    // that is what the ink of the words themselves is for.
    let shadow = SCRIM_INK.with_alpha(SCRIM_INK.alpha * TEXT_SHADOW_ALPHA * visible);
    for (_, mut text) in &mut label_outlines {
        text.0 = shadow.into();
    }
    for (_, mut image) in &mut icon_outlines {
        image.color = shadow.into();
    }
}

/// Fade the title card in after the selection changes.
pub(crate) fn fade_hud(
    time: Res<Time>,
    switching: Res<ConsoleSwitch>,
    detail: Res<DetailView>,
    mut fade: ResMut<HudFade>,
    mut texts: Query<(&HudInk, &mut TextColor), With<HudPart>>,
    mut scrims: Query<&mut ImageNode, With<HudScrim>>,
    mut boxes: Query<(&ActionRowBox, &mut BackgroundColor, &mut BorderColor)>,
) {
    // While a row is on its way out the card stays hidden. It would otherwise fade
    // in over a row that has already gone, and the point of the switch's two phases
    // is that the words arrive with the row they describe.
    if switching.leaving() {
        fade.0 = 0.0;
    } else {
        fade.0 = (fade.0 + time.delta_secs() / HUD_FADE_SECONDS).min(1.0);
    }
    for (ink, mut colour) in &mut texts {
        // Each element's own alpha is scaled by the fade rather than replaced by
        // it: a soft shadow is drawn at a fraction of its ink's alpha, and setting
        // the alpha to the fade alone would bring it back at full strength and undo
        // the softness the moment the card finished fading in. The detail view's own
        // progress scales it again, because the card is not what that screen is about.
        colour.0 = ink
            .0
            .with_alpha(ink.0.alpha() * fade.0 * (1.0 - detail.along()));
    }

    // The shadow behind the card, held steady as the selection moves rather than faded
    // with the words: a dark field pulsing on every step would be worse than the
    // reflection it hides. Only the detail view takes it away, with the rest of the
    // interface. Its shape and its ink are in the texture; this is the opacity over them.
    let visible = 1.0 - detail.along();
    for mut image in &mut scrims {
        image.color = Color::srgba(1.0, 1.0, 1.0, SCRIM_ALPHA * visible);
    }

    // The row's box goes the same way, and for the same reason: it is the ground the
    // actions sit on rather than anything they say. Each colour keeps its own alpha and is
    // scaled by the fade — an opaque fill set to `visible` would come back at full strength
    // the moment the detail view closed, and its semi-transparency is most of what it is.
    for (style, mut fill, mut edge) in &mut boxes {
        fill.0 = style.fill.with_alpha(style.fill.alpha * visible).into();
        edge.0 = style.edge.with_alpha(style.edge.alpha * visible).into();
    }
}
