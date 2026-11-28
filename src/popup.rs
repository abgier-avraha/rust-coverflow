//! The debug popups: live knobs for the layout and the outline, and the config
//! they add up to, ready to copy.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::core_pipeline::dof::DepthOfField;
use bevy::prelude::*;
use std::path::PathBuf;

use crate::theme::*;

/// Which popup is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Popup {
    /// How the row is laid out: how many games, how big they are, how blurred.
    Layout,
    /// The stroke round the selected case.
    Outline,
}

impl Popup {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Layout => "LAYOUT  (F4 to hide)",
            Self::Outline => "OUTLINE  (F5 to hide)",
        }
    }
}

/// Every number the popups can move, and what the app is running with right now.
///
/// [`crate::theme`] holds what ships; this holds what is on screen. Everything
/// here is read by the systems that lay the row out, so a knob is a preview
/// rather than a form to fill in and restart — except the two stroke thicknesses
/// at the end, which are baked into textures and text nodes when the app starts.
/// Those are listed and copied anyway: arriving at a config worth shipping is
/// what the popup is for.
#[derive(Resource, Clone)]
pub(crate) struct Tuning {
    /// How many of the library's games are in the row.
    pub(crate) games: usize,
    /// Size of a case, as a fraction of a real one. [`CASE_SCALE`].
    pub(crate) art: f32,
    /// Depth of field: how wide the blur spreads, in pixels. [`BLUR_COC_PX`].
    pub(crate) blur: f32,
    /// Angle between neighbouring cases along the arc. [`ARC_STEP`].
    pub(crate) arc_step: f32,
    /// Radius of the arc the cases sit on. [`ARC_RADIUS`].
    pub(crate) arc_radius: f32,
    /// How far the selected case stands in front of the arc. [`SELECT_FORWARD`].
    pub(crate) select_forward: f32,
    /// Thickness of the case's outline, in metres. [`OUTLINE_METRES`].
    pub(crate) outline_metres: f32,
    /// How far past 1.0 the outline's accent burns. [`OUTLINE_GAIN`].
    pub(crate) outline_gain: f32,
    /// The outline's layer fades, outermost first. [`OUTLINE_LAYERS`].
    pub(crate) outline_fades: [f32; OUTLINE_LAYERS.len()],
    /// Thickness of a text stroke, in pixels. [`TEXT_OUTLINE_PX`]. Startup only.
    pub(crate) text_outline: f32,
    /// Thickness of an icon's stroke, in pixels. [`ICON_OUTLINE_PX`]. Startup only.
    pub(crate) icon_outline: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        let mut outline_fades = [0.0; OUTLINE_LAYERS.len()];
        for (slot, layer) in outline_fades.iter_mut().zip(OUTLINE_LAYERS) {
            *slot = layer.fade;
        }
        Self {
            games: CASE_COUNT,
            art: CASE_SCALE,
            blur: BLUR_COC_PX,
            arc_step: ARC_STEP,
            arc_radius: ARC_RADIUS,
            select_forward: SELECT_FORWARD,
            outline_metres: OUTLINE_METRES,
            outline_gain: OUTLINE_GAIN,
            outline_fades,
            text_outline: TEXT_OUTLINE_PX,
            icon_outline: ICON_OUTLINE_PX,
        }
    }
}

impl Tuning {
    /// One popup's knobs, as `(name, value)` pairs, in the order they are shown
    /// and in the order the arrows walk them.
    pub(crate) fn rows(&self, popup: Popup) -> Vec<(&'static str, String)> {
        match popup {
            Popup::Layout => vec![
                ("games", format!("{}", self.games)),
                ("art", format!("{:.2}", self.art)),
                ("blur", format!("{:.1}", self.blur)),
                ("arc_step", format!("{:.3}", self.arc_step)),
                ("arc_radius", format!("{:.1}", self.arc_radius)),
                ("select_forward", format!("{:.2}", self.select_forward)),
            ],
            Popup::Outline => vec![
                ("metres", format!("{:.3}", self.outline_metres)),
                ("gain", format!("{:.2}", self.outline_gain)),
                ("fade_1", format!("{:.2}", self.outline_fades[0])),
                ("fade_2", format!("{:.2}", self.outline_fades[1])),
                ("fade_3", format!("{:.2}", self.outline_fades[2])),
                ("fade_4", format!("{:.2}", self.outline_fades[3])),
                ("text_px", format!("{:.2}", self.text_outline)),
                ("icon_px", format!("{:.2}", self.icon_outline)),
            ],
        }
    }

    /// Nudge one knob by one step of its own size.
    ///
    /// Each knob has a step that suits it rather than a shared one: the size of a
    /// case moves in hundredths, the angle between cases in thousandths, and the
    /// count of games by one. Each is clamped to what is worth looking at, so a
    /// held key cannot walk the row off the end of the world.
    pub(crate) fn nudge(&mut self, popup: Popup, row: usize, direction: f32) {
        match (popup, row) {
            (Popup::Layout, 0) => {
                self.games = (self.games as i32 + direction.signum() as i32)
                    .clamp(1, CASE_COUNT as i32) as usize;
            }
            (Popup::Layout, 1) => self.art = (self.art + direction * 0.02).clamp(0.4, 1.6),
            (Popup::Layout, 2) => self.blur = (self.blur + direction * 0.5).clamp(0.0, 20.0),
            (Popup::Layout, 3) => {
                self.arc_step = (self.arc_step + direction * 0.005).clamp(0.02, 0.6)
            }
            (Popup::Layout, 4) => {
                self.arc_radius = (self.arc_radius + direction * 0.5).clamp(2.0, 40.0)
            }
            (Popup::Layout, 5) => {
                self.select_forward = (self.select_forward + direction * 0.05).clamp(0.0, 3.0)
            }
            (Popup::Outline, 0) => {
                self.outline_metres = (self.outline_metres + direction * 0.002).clamp(0.0, 0.08)
            }
            (Popup::Outline, 1) => {
                self.outline_gain = (self.outline_gain + direction * 0.1).clamp(0.0, 6.0)
            }
            (Popup::Outline, row @ 2..=5) => {
                let fade = &mut self.outline_fades[row - 2];
                *fade = (*fade + direction * 0.05).clamp(0.0, 1.0);
            }
            (Popup::Outline, 6) => {
                self.text_outline = (self.text_outline + direction * 0.25).clamp(0.0, 6.0)
            }
            (Popup::Outline, 7) => {
                self.icon_outline = (self.icon_outline + direction * 0.25).clamp(0.0, 6.0)
            }
            _ => {}
        }
    }

    /// The config as the constants in [`crate::theme`], ready to paste back.
    ///
    /// Written as Rust rather than as bare numbers, because that is what the
    /// answer to "this looks right" is: a diff against the file they came from.
    pub(crate) fn rust_snippet(&self) -> String {
        format!(
            "pub(crate) const CASE_COUNT: usize = {games};\n\
             pub(crate) const CASE_SCALE: f32 = {art:.2};\n\
             pub(crate) const BLUR_COC_PX: f32 = {blur:.1};\n\
             pub(crate) const ARC_STEP: f32 = {arc_step:.3};\n\
             pub(crate) const ARC_RADIUS: f32 = {arc_radius:.1};\n\
             pub(crate) const SELECT_FORWARD: f32 = {select_forward:.2};\n\
             pub(crate) const OUTLINE_METRES: f32 = {metres:.3};\n\
             pub(crate) const OUTLINE_GAIN: f32 = {gain:.2};\n\
             pub(crate) const OUTLINE_LAYERS: [OutlineLayer; {layers}] = [\n{fades}];\n\
             pub(crate) const TEXT_OUTLINE_PX: f32 = {text:.2};\n\
             pub(crate) const ICON_OUTLINE_PX: f32 = {icon:.2};\n",
            games = self.games,
            art = self.art,
            blur = self.blur,
            arc_step = self.arc_step,
            arc_radius = self.arc_radius,
            select_forward = self.select_forward,
            metres = self.outline_metres,
            gain = self.outline_gain,
            layers = OUTLINE_LAYERS.len(),
            fades = self
                .outline_fades
                .iter()
                .zip(OUTLINE_LAYERS)
                .map(|(fade, layer)| format!(
                    "    OutlineLayer {{ of: {:.2}, fade: {fade:.2} }},\n",
                    layer.of
                ))
                .collect::<String>(),
            text = self.text_outline,
            icon = self.icon_outline,
        )
    }
}

/// Which popup is open, and which of its rows the arrows are on.
#[derive(Resource, Default)]
pub(crate) struct Popups {
    pub(crate) open: Option<Popup>,
    pub(crate) row: usize,
}

/// The panel of one popup, hidden until its key opens it.
#[derive(Component)]
pub(crate) struct PopupPanel(pub(crate) Popup);

/// One row of a popup: the name, and the value.
#[derive(Component)]
pub(crate) struct PopupRow(pub(crate) usize);

/// One of a popup's buttons.
#[derive(Component, Clone, Copy)]
pub(crate) enum PopupButton {
    /// Move the selected knob by one step of its own size.
    Nudge(f32),
    /// Write the config out, and put it on the clipboard.
    Copy,
}

/// The line under the buttons, which says what the last one did.
#[derive(Component)]
pub(crate) struct PopupStatus;

/// F4 and F5 open the two popups; Escape closes whichever is open.
pub(crate) fn toggle_popups(keys: Res<ButtonInput<KeyCode>>, mut popups: ResMut<Popups>) {
    let wanted = if keys.just_pressed(KeyCode::F4) {
        Some(Popup::Layout)
    } else if keys.just_pressed(KeyCode::F5) {
        Some(Popup::Outline)
    } else {
        None
    };

    if let Some(wanted) = wanted {
        // Pressing the key of the open popup closes it, the way F3 does.
        popups.open = if popups.open == Some(wanted) {
            None
        } else {
            Some(wanted)
        };
        popups.row = 0;
    } else if keys.just_pressed(KeyCode::Escape) {
        popups.open = None;
    }
}

/// Up and down walk the rows; left and right — or minus and equals — move the
/// one they are on.
pub(crate) fn popup_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut popups: ResMut<Popups>,
    mut tuning: ResMut<Tuning>,
) {
    let Some(popup) = popups.open else {
        return;
    };
    let rows = tuning.rows(popup).len();

    if keys.just_pressed(KeyCode::ArrowDown) {
        popups.row = (popups.row + 1) % rows;
    }
    if keys.just_pressed(KeyCode::ArrowUp) {
        popups.row = (popups.row + rows - 1) % rows;
    }

    let mut direction = 0.0;
    if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::Minus) {
        direction -= 1.0;
    }
    if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::Equal) {
        direction += 1.0;
    }
    if direction != 0.0 {
        tuning.nudge(popup, popups.row, direction);
    }
}

/// The buttons: two to move the selected knob, one to hand the config back.
pub(crate) fn popup_buttons(
    buttons: Query<(&Interaction, &PopupButton), Changed<Interaction>>,
    popups: Res<Popups>,
    mut tuning: ResMut<Tuning>,
    mut status: Query<&mut Text, With<PopupStatus>>,
) {
    for (interaction, button) in &buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match button {
            PopupButton::Nudge(direction) => {
                if let Some(popup) = popups.open {
                    tuning.nudge(popup, popups.row, *direction);
                }
            }
            PopupButton::Copy => {
                let said = copy_config(&tuning.rust_snippet());
                if let Ok(mut text) = status.get_single_mut() {
                    text.0 = said;
                }
            }
        }
    }
}

/// Keep the open popup's panel and its text in step with the tuning.
pub(crate) fn update_popups(
    popups: Res<Popups>,
    tuning: Res<Tuning>,
    mut panels: Query<(&PopupPanel, &mut Node)>,
    mut rows: Query<(&PopupRow, &mut Text)>,
) {
    for (panel, mut node) in &mut panels {
        let open = popups.open == Some(panel.0);
        node.display = if open { Display::Flex } else { Display::None };
    }

    let Some(popup) = popups.open else {
        return;
    };
    let values = tuning.rows(popup);
    for (row, mut text) in &mut rows {
        let Some((name, value)) = values.get(row.0) else {
            continue;
        };
        // A marker rather than a colour, so the row the arrows are on is legible
        // in a screenshot as well as on screen.
        let marker = if row.0 == popups.row { ">" } else { " " };
        text.0 = format!("{marker} {name:<16}{value}");
    }
}

/// Put the config where it can be pasted: the system clipboard where there is
/// one, and a file beside the executable where there is not.
///
/// Windows ships `clip.exe`, so a build for Windows reaches the clipboard without
/// a crate and without a window of its own. Everywhere else — and if that fails —
/// the config goes to `coverflow-config.txt` beside the binary, the same place a
/// capture is written to, and the log carries it either way.
pub(crate) fn copy_config(config: &str) -> String {
    info!("config:\n{config}");

    #[cfg(target_os = "windows")]
    {
        use std::io::Write;
        if let Ok(mut child) = std::process::Command::new("clip")
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(stdin) = child.stdin.as_mut() {
                if stdin.write_all(config.as_bytes()).is_ok() {
                    let _ = child.wait();
                    return "copied to the clipboard".to_string();
                }
            }
        }
    }

    let path = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("coverflow-config.txt")))
        .unwrap_or_else(|| PathBuf::from("coverflow-config.txt"));
    match std::fs::write(&path, config) {
        Ok(()) => format!("written to {}", path.display()),
        Err(error) => format!("could not write the config: {error}"),
    }
}

/// Spawn both popups, hidden, along the left edge of the frame.
///
/// One panel per popup rather than one panel in two modes: the rows differ, and
/// hiding the one that is not open is what `Display::None` is for. The panel is
/// dark and nearly opaque, so its own text stays legible over the row behind it.
pub(crate) fn spawn_popups(mut commands: Commands, asset_server: Res<AssetServer>) {
    let font = asset_server.load(FONT_REGULAR);

    for popup in [Popup::Layout, Popup::Outline] {
        let rows = Tuning::default().rows(popup).len();
        commands
            .spawn((
                PopupPanel(popup),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(HUD_MARGIN),
                    top: Val::Px(HUD_MARGIN),
                    width: Val::Px(340.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(12.0)),
                    row_gap: Val::Px(4.0),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.03, 0.06, 0.9)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new(popup.title()),
                    TextFont {
                        font: font.clone(),
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
                for row in 0..rows {
                    panel.spawn((
                        PopupRow(row),
                        Text::new(""),
                        TextFont {
                            font: font.clone(),
                            font_size: 14.0,
                            ..default()
                        },
                        TextColor(ITEM_INK.into()),
                    ));
                }
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(6.0),
                        margin: UiRect::top(Val::Px(6.0)),
                        ..default()
                    })
                    .with_children(|row| {
                        for (label, button) in [
                            ("-", PopupButton::Nudge(-1.0)),
                            ("+", PopupButton::Nudge(1.0)),
                            ("Copy", PopupButton::Copy),
                        ] {
                            row.spawn((
                                Button,
                                button,
                                Node {
                                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.16, 0.20, 0.30, 0.9)),
                            ))
                            .with_children(|button| {
                                button.spawn((
                                    Text::new(label),
                                    TextFont {
                                        font: font.clone(),
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                ));
                            });
                        }
                    });
                panel.spawn((
                    PopupStatus,
                    Text::new("up/down walk, left/right move, Esc closes — * needs a restart"),
                    TextFont {
                        font: font.clone(),
                        font_size: 12.0,
                        ..default()
                    },
                    TextColor(ITEM_RING.into()),
                ));
            });
    }
}

/// Blur the row by the popup's depth of field.
///
/// The camera's focal distance is left alone: it is the selected case's depth,
/// and that is the thing being kept sharp. How far the blur spreads past it is
/// the knob's business, and the point of the popup is that the number can be
/// tried rather than argued about.
pub(crate) fn sync_blur(tuning: Res<Tuning>, mut dof: Query<&mut DepthOfField>) {
    if !tuning.is_changed() {
        return;
    }
    for mut dof in &mut dof {
        dof.max_circle_of_confusion_diameter = tuning.blur;
    }
}
