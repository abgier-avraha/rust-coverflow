//! The title card, the action row, and the scrim they sit on.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::asset::RenderAssetUsages;
use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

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

/// The action row, in order. The first is the primary action, which is the one
/// the concept art draws filled.
pub(crate) const ACTIONS: [(Icon, &str); 4] = [
    (Icon::Play, "Play"),
    (Icon::Details, "Details"),
    (Icon::Settings, "Settings"),
    (Icon::Favourite, "Add to Favorites"),
];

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

/// An action's icon outline: the same shape grown, drawn behind the icon, and
/// tinted by the same system that tints the icon itself, so a state cannot reach
/// one of them and miss the other.
#[derive(Component)]
pub(crate) struct ActionIconOutline(pub(crate) usize);

/// One of the eight copies of an action's label, pushed out from it to make its
/// stroke. Same deal: the system that paints a label paints these too.
#[derive(Component)]
pub(crate) struct ActionLabelOutline(pub(crate) usize);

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
}

/// How long a press from the keyboard or pad flashes for, in seconds.
pub(crate) const ACTION_FLASH: f32 = 0.14;

/// What an action looks like in one state.
///
/// There is no fill: a state shows in the colour of the label and icon, and in
/// the colour of the outline drawn round both of them. That is what the concept
/// art offers — type and icons with a stroke round them rather than boxes to sit
/// in — and it is also what lets four bare items read as one row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ItemLook {
    /// Colour of the label and the icon.
    pub(crate) ink: Srgba,
    /// Colour of the stroke round the label and the icon. Fully transparent at
    /// rest, which is what "no outline" means here.
    pub(crate) outline: Srgba,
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
pub(crate) fn item_look(primary: bool, hovered: bool, focused: bool, pressed: bool) -> ItemLook {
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

/// A vertical scrim: transparent at the top, dark at the bottom.
///
/// It sits behind the title card, because the reflection of the selected case
/// runs straight through that block and text over artwork cannot be relied on to
/// stay legible: measured on the frame, the meta line fell to 1.99:1 against the
/// brightest part of the reflection and the 20 px counter would have gone the
/// same way on a brighter sleeve. A scrim fixes it for every sleeve at once,
/// where brightening the text would only fix this one.
pub(crate) fn scrim_texture(height: u32) -> Image {
    pub(crate) const WIDTH: u32 = 4;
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

/// Spawn one line of the title card: the words, and a copy of them pushed out in
/// each of eight directions behind them, which is the stroke round the glyphs.
///
/// The copies carry the same [`HudPart`] as the words and their own [`HudInk`],
/// so the systems that swap the card's text and fade it in reach them without
/// having to know they exist.
pub(crate) fn spawn_card_line(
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

/// Keep the HUD in sync with the current selection.
pub(crate) fn update_hud(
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
pub(crate) fn track_pointer(
    interactions: Query<(&Action, &Interaction)>,
    mut pointer: ResMut<PointerOn>,
) {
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
/// Tab and Shift+Tab move between the actions and engage the row; Enter or Space
/// presses the focused one, which flashes its press colour. The row is decoration
/// — nothing is wired to it yet — so a flash is the honest amount of feedback to
/// give rather than pretending something happened.
///
/// Each action also has a hotkey of its own, and that one does not care where the
/// focus is: P, I, S and F on the keyboard, and the four face buttons on a pad.
/// They are what the prompts beside the labels promise, so they have to mean the
/// action beside them and not "whichever one happens to be focused" — which is
/// why the pad's bottom button presses Play now rather than confirming the row.
/// Tab still walks the row, and the d-pad still moves between the actions while
/// the row is engaged, so nothing has been lost by it.
///
/// On a pad the d-pad moves the focus while the row is engaged and scrolls the
/// library while it is not, so one control does both without a modifier key. The
/// left stick always scrolls.
pub(crate) fn action_row_input(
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
    let press = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);

    // The keyboard's own four, whatever has the focus.
    let mut hotkey = KEYS
        .iter()
        .position(|key| keys.just_pressed(*key))
        .or_else(|| {
            gamepads.iter().next().and_then(|pad| {
                BUTTONS
                    .iter()
                    .position(|button| pad.just_pressed(*button))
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
pub(crate) fn fade_hud(
    time: Res<Time>,
    mut fade: ResMut<HudFade>,
    mut texts: Query<(&HudInk, &mut TextColor), With<HudPart>>,
) {
    fade.0 = (fade.0 + time.delta_secs() / HUD_FADE_SECONDS).min(1.0);
    for (ink, mut colour) in &mut texts {
        colour.0 = ink.0.with_alpha(fade.0);
    }
}
