//! Which controller is in the player's hands, and the prompt the row shows for it.
//!
//! `assets/textures/input` holds a prompt for every button of every console whose
//! pad someone might plug in: five families (`Keyboard_Mouse`, `XGamepad`,
//! `P4Gamepad`, `P5Gamepad`, `SGamepad`), five or six styles each, every prompt a
//! 128 px square. The row shows one family at a time — whichever was last used —
//! which is how a console behaves, and it is what lets the interface say "press A"
//! without knowing what is in the player's hands.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::ecs::system::SystemParam;
use bevy::input::gamepad::{
    Gamepad, GamepadAxis, GamepadButton, GamepadConnection, GamepadConnectionEvent,
};
use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseWheel};
use bevy::prelude::*;

use crate::hud::*;
use crate::theme::*;

/// The families the icon set covers. A pad is one of these; anything else is a
/// keyboard as far as the prompts are concerned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum InputDevice {
    #[default]
    Keyboard,
    Xbox,
    PlayStation4,
    PlayStation5,
    Switch,
}

/// Which key presses each action, in the row's own order.
///
/// P, I, S and F: the mnemonics, and none of them a key the rest of the interface
/// already uses — the arrows, A/D, Tab, Enter, Space, F3, F4, F5 and F11 are all
/// spoken for.
pub(crate) const KEYS: [KeyCode; 4] = [
    KeyCode::KeyP,
    KeyCode::KeyI,
    KeyCode::KeyS,
    KeyCode::KeyF,
];

/// Which pad button presses each action, in the row's own order.
///
/// Bottom, left, top, right. Those are A, X, Y and B on an Xbox pad, and the same
/// four places on a PlayStation pad are cross, square, triangle and circle, so one
/// row of prompts reads correctly on both.
pub(crate) const BUTTONS: [GamepadButton; 4] = [
    GamepadButton::South,
    GamepadButton::West,
    GamepadButton::North,
    GamepadButton::East,
];

/// The keyboard's prompts are named after the key *and* the style, and the pads'
/// are not, so the two sets are looked up separately.
const KEY_LETTERS: [&str; 4] = ["P", "I", "S", "F"];

/// The pad prompts, per family, in the same order as [`KEYS`].
const PAD_PROMPTS: [(InputDevice, [&str; 4]); 4] = [
    (
        InputDevice::Xbox,
        [
            "T_X_A_White.png",
            "T_X_X_White.png",
            "T_X_Y_White.png",
            "T_X_B_White.png",
        ],
    ),
    (
        InputDevice::PlayStation4,
        [
            "T_P4_Cross.png",
            "T_P4_Square.png",
            "T_P4_Triangle.png",
            "T_P4_Circle.png",
        ],
    ),
    (
        InputDevice::PlayStation5,
        [
            "T_P5_Cross.png",
            "T_P5_Square.png",
            "T_P5_Triangle.png",
            "T_P5_Circle.png",
        ],
    ),
    (
        InputDevice::Switch,
        ["T_S_A.png", "T_S_X.png", "T_S_Y.png", "T_S_B.png"],
    ),
];

/// Which style of the keyboard's set the prompts are drawn in.
///
/// `Alt`: a dark keycap with a bright legend on it, measured across the set at a
/// mean luminance of 34 over the opaque pixels with the legend's own pixels at
/// 255. That is the one style that reads as a picture of a key rather than as a
/// line drawing of one, which is why its prompts are left untinted — see
/// `update_prompts`. The light styles (`White` at 216, `Retro` at 209) are for
/// tinting, and would disappear into a light interface's ink if they were not.
pub(crate) const KEYBOARD_STYLE: &str = "Alt";

impl InputDevice {
    /// The folder this family's prompts live in.
    pub(crate) fn folder(self) -> &'static str {
        match self {
            InputDevice::Keyboard => "Keyboard_Mouse",
            InputDevice::Xbox => "XGamepad",
            InputDevice::PlayStation4 => "P4Gamepad",
            InputDevice::PlayStation5 => "P5Gamepad",
            InputDevice::Switch => "SGamepad",
        }
    }

    /// The style within that folder: `Default` for a pad, the lightest of the
    /// keyboard's own set for the keyboard.
    pub(crate) fn style(self) -> &'static str {
        match self {
            InputDevice::Keyboard => KEYBOARD_STYLE,
            _ => "Default",
        }
    }
}

/// Where one action's prompt lives, relative to `assets/`.
///
/// Pure, so all twenty can be checked against the icon set without a running app:
/// a path that does not exist is not an error anywhere, it is a prompt that never
/// appears.
pub(crate) fn prompt_path(device: InputDevice, action: usize) -> Option<String> {
    let file = match device {
        InputDevice::Keyboard => format!("T_{}_Key_{KEYBOARD_STYLE}.png", KEY_LETTERS.get(action)?),
        pad => PAD_PROMPTS
            .iter()
            .find(|(family, _)| *family == pad)
            .and_then(|(_, files)| files.get(action))?
            .to_string(),
    };

    Some(format!(
        "textures/input/{}/{}/{file}",
        device.folder(),
        device.style()
    ))
}

/// Which family a pad belongs to, from what the OS says about it.
///
/// The vendor IDs are the reliable part — Microsoft 0x045E, Sony 0x054C, Nintendo
/// 0x057E — and the name is the fallback, for pads that arrive with none, or with
/// the generic "HID-compliant game controller" Windows hands to one it has no
/// driver for. Sony's two share a vendor ID and are told apart by name, since a
/// DualSense says so and a DualShock does not. Anything unrecognised gets the Xbox
/// prompts, which is what most pads plugged into a Windows machine are.
pub(crate) fn classify_pad(name: &str, vendor_id: Option<u16>) -> InputDevice {
    let name = name.to_ascii_lowercase();
    let by_name = || {
        if name.contains("dualsense") {
            InputDevice::PlayStation5
        } else if name.contains("dualshock")
            || name.contains("playstation")
            || name.contains("wireless controller")
        {
            InputDevice::PlayStation4
        } else if name.contains("switch") || name.contains("nintendo") || name.contains("joy-con") {
            InputDevice::Switch
        } else {
            InputDevice::Xbox
        }
    };

    match vendor_id {
        Some(0x045E) => InputDevice::Xbox,
        Some(0x057E) => InputDevice::Switch,
        Some(0x054C) => by_name(),
        _ => by_name(),
    }
}

/// Which device the prompts are drawn for, and the family of the pad in play.
#[derive(Resource, Default)]
pub(crate) struct InputDeviceState {
    /// The family the row is showing.
    pub(crate) device: InputDevice,
    /// The family of the first pad seen, which is the pad the app reads: one
    /// player, one pad.
    pad: Option<InputDevice>,
}

/// Everything that says the player is at the keyboard or the mouse rather than on
/// a pad. Bundled into one parameter so the system below stays a readable size,
/// and because the five of them are only ever asked one question together.
#[derive(SystemParam)]
pub(crate) struct KeyboardUse<'w, 's> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    buttons: Res<'w, ButtonInput<MouseButton>>,
    motion: EventReader<'w, 's, MouseMotion>,
    clicks: EventReader<'w, 's, MouseButtonInput>,
    wheel: EventReader<'w, 's, MouseWheel>,
}

impl KeyboardUse<'_, '_> {
    /// Whether anything at all came from the keyboard or the mouse this frame.
    /// Reading the events is also what marks them handled, which is why this
    /// cannot be a query.
    fn used(&mut self) -> bool {
        self.keys.get_just_pressed().next().is_some()
            || self.buttons.get_just_pressed().next().is_some()
            || self.motion.read().next().is_some()
            || self.clicks.read().next().is_some()
            || self.wheel.read().next().is_some()
    }
}

/// Follow whatever the player last touched.
///
/// A key, a click, a wheel or a move takes the prompts back to the keyboard;
/// anything at all from a pad — a button, or a stick pushed past the deadzone —
/// moves them to that pad's family. Without this a player who picks up a pad is
/// still being told to press P, and one who puts a pad down is being told to
/// press A.
pub(crate) fn track_input_device(
    mut keyboard: KeyboardUse,
    mut connections: EventReader<GamepadConnectionEvent>,
    gamepads: Query<&Gamepad>,
    mut state: ResMut<InputDeviceState>,
) {
    if keyboard.used() {
        state.device = InputDevice::Keyboard;
    }

    // The pad's family, the first time it is plugged in. Nothing re-reads it after
    // that: a pad does not change family while it is connected.
    for event in connections.read() {
        if let GamepadConnection::Connected { name, vendor_id, .. } = &event.connection {
            state.pad = Some(classify_pad(name, *vendor_id));
        }
    }

    for pad in &gamepads {
        let moving = [
            GamepadAxis::LeftStickX,
            GamepadAxis::LeftStickY,
            GamepadAxis::RightStickX,
            GamepadAxis::RightStickY,
        ]
        .into_iter()
        .any(|axis| {
            pad.get(axis)
                .is_some_and(|value| value.abs() > STICK_DEADZONE)
        });

        if moving || pad.get_just_pressed().next().is_some() {
            if let Some(family) = state.pad {
                state.device = family;
            }
        }
    }
}

/// Show the prompts the device in the player's hands actually has.
///
/// Also sets the prompt's colour, which is why this owns it rather than
/// `apply_action_row`: the pads' prompts are monochrome line art and take the
/// item's own ink, so they light up with the label beside them, while the
/// keyboard's are pictures of keycaps and are left exactly as they were drawn —
/// tinting a dark cap with the interface's near-white ink would turn the cap the
/// colour of the ink and eat the letter on it, which is the one part of a prompt
/// that has to survive.
pub(crate) fn update_prompts(
    state: Res<InputDeviceState>,
    asset_server: Res<AssetServer>,
    mut prompts: Query<(&ActionPrompt, &mut ImageNode)>,
) {
    if !state.is_changed() {
        return;
    }

    for (prompt, mut image) in &mut prompts {
        let Some(path) = prompt_path(state.device, prompt.0) else {
            continue;
        };
        image.image = asset_server.load(path);
        image.color = match state.device {
            InputDevice::Keyboard => Color::WHITE,
            _ => item_look(prompt.0 == 0, false, false, false).ink.into(),
        };
    }
}
