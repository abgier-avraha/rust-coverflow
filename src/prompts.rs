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

use std::collections::HashMap;

use bevy::ecs::system::SystemParam;
use bevy::image::ImageLoaderSettings;
use bevy::input::gamepad::{
    Gamepad, GamepadAxis, GamepadButton, GamepadConnection, GamepadConnectionEvent,
};
use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseWheel};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

use crate::detail::*;
use crate::hud::*;
use crate::library::*;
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
/// Space, I, S and F. Space is the row's Play because it is the key that brings a game
/// forward in the first place: press it to pick a game up, press it again to start it,
/// which is the whole gesture. The other three are the mnemonics. None of them is a key
/// the rest of the interface already uses — the arrows, A/D, Tab, Enter, Escape, F3,
/// F4, F5 and F11 are all spoken for.
pub(crate) const KEYS: [KeyCode; 4] = [KeyCode::Space, KeyCode::KeyI, KeyCode::KeyS, KeyCode::KeyF];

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
const KEY_LETTERS: [&str; 4] = ["Space", "I", "S", "F"];

/// The pad prompts, per family, in the same order as [`KEYS`].
///
/// The `_Light` files, which are the white ones: see [`InputDevice::style`] for
/// what the default ones measure.
const PAD_PROMPTS: [(InputDevice, [&str; 4]); 4] = [
    (
        InputDevice::Xbox,
        [
            "T_X_A_White_Light.png",
            "T_X_X_White_Light.png",
            "T_X_Y_White_Light.png",
            "T_X_B_White_Light.png",
        ],
    ),
    (
        InputDevice::PlayStation4,
        [
            "T_P4_Cross_Light.png",
            "T_P4_Square_Light.png",
            "T_P4_Triangle_Light.png",
            "T_P4_Circle_Light.png",
        ],
    ),
    (
        InputDevice::PlayStation5,
        [
            "T_P5_Cross_Light.png",
            "T_P5_Square_Light.png",
            "T_P5_Triangle_Light.png",
            "T_P5_Circle_Light.png",
        ],
    ),
    (
        InputDevice::Switch,
        [
            "T_S_A_Light.png",
            "T_S_X_Light.png",
            "T_S_Y_Light.png",
            "T_S_B_Light.png",
        ],
    ),
];

/// Which way through the consoles a prompt is asking.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PlatformStep {
    /// Back through them: Q, or a pad's left shoulder.
    Back,
    /// Forward through them: E, or a pad's right shoulder.
    Forward,
}

impl PlatformStep {
    /// Both of them, back first, which is the order they are drawn in.
    pub(crate) const BOTH: [Self; 2] = [Self::Back, Self::Forward];

    /// Where this direction sits in the tables above.
    fn index(self) -> usize {
        match self {
            Self::Back => 0,
            Self::Forward => 1,
        }
    }

    /// Which way along the consoles this one moves: back is -1, forward +1.
    ///
    /// The sign the switch adds to the console index, and the reason a click on either prompt
    /// beside the badge does exactly what the key beside it does.
    pub(crate) fn step(self) -> i32 {
        match self {
            Self::Back => -1,
            Self::Forward => 1,
        }
    }

    /// The key that asks for this direction. Read by `switch_input`, so the key that changes
    /// the console is the key the prompt beside it draws.
    pub(crate) fn key(self) -> KeyCode {
        PLATFORM_KEYS[self.index()]
    }

    /// The pad button that asks for it, on the same terms.
    pub(crate) fn button(self) -> GamepadButton {
        PLATFORM_BUTTONS[self.index()]
    }
}

/// The two keys that change console, in the order the prompts are drawn in.
///
/// Q and E, either side of W, which is where a keyboard keeps "back" and "forward".
/// `switch_input` reads these rather than spelling the keys out, so the key that changes
/// the console and the key the prompt beside it names cannot drift apart.
pub(crate) const PLATFORM_KEYS: [KeyCode; 2] = [KeyCode::KeyQ, KeyCode::KeyE];
/// What those two keys are called in the icon set, which names a cap after its legend:
/// `T_Q_Key_White.png`.
pub(crate) const PLATFORM_LETTERS: [&str; 2] = ["Q", "E"];
/// The two pad buttons that change console, in the same order.
///
/// Bevy names a pad's shoulder buttons the way an Xbox pad's are named, so L1 and R1 are
/// [`GamepadButton::LeftTrigger`] and [`GamepadButton::RightTrigger`]. What that button is
/// *called* differs by family — LB, L1, L — which is what the table below is for.
pub(crate) const PLATFORM_BUTTONS: [GamepadButton; 2] =
    [GamepadButton::LeftTrigger, GamepadButton::RightTrigger];

/// The pad prompts for the platform switch, per family, in the same order as
/// [`PLATFORM_KEYS`]: the shoulder button that family wears.
const PAD_PLATFORM_PROMPTS: [(InputDevice, [&str; 2]); 4] = [
    (InputDevice::Xbox, ["T_X_LB_Light.png", "T_X_RB_Light.png"]),
    (
        InputDevice::PlayStation4,
        ["T_P4_L1_Light.png", "T_P4_R1_Light.png"],
    ),
    (
        InputDevice::PlayStation5,
        ["T_P5_L1_Light.png", "T_P5_R1_Light.png"],
    ),
    (InputDevice::Switch, ["T_S_L_Light.png", "T_S_R_Light.png"]),
];

/// Which style of the keyboard's set the prompts are drawn in.
///
/// `White`: a light keycap with a dark legend on it, measured across the set at a
/// mean luminance of 216 over the opaque pixels, against `Alt` at 34 and `Dark` at
/// 63. The light one, because the row hangs on the floor now: a dark cap on a dark
/// floor is a prompt nobody can read, where a light cap keeps its own edge against
/// the artwork behind it.
pub(crate) const KEYBOARD_STYLE: &str = "White";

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

    /// The style within that folder: `Light` for a pad, the lightest of the
    /// keyboard's own set for the keyboard.
    ///
    /// `Light` rather than `Default`, which is what these were first: the default
    /// pad prompts are *dark*. Measured across the opaque pixels of one button per
    /// family, the Xbox A comes out at a mean of 72 with 14% of its pixels near
    /// white, the PlayStation cross at 66 with 11%, the Switch A at 72 with 14% —
    /// button outlines with a legend on them, drawn to be seen on a light page.
    /// A tint multiplies, so no amount of `Color::WHITE` would ever have made one
    /// of them white. `Light` is the set that is: 214 to 219 across the four
    /// families, which is the keyboard's own 216.
    pub(crate) fn style(self) -> &'static str {
        match self {
            InputDevice::Keyboard => KEYBOARD_STYLE,
            _ => "Light",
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

/// Load one prompt, with the filtering its size needs.
///
/// The set is cut at 128 px squares and drawn at [`PROMPT_SIZE`], which is no longer a
/// whole number of them — 36 is 3.6:1 — and Bevy's default sampler is nearest, which on a
/// fractional ratio drops the odd hairline out of a cap's outline. Linear filtering is
/// what the sleeves and the icons ask for in the same position; this is the same idea for
/// the one picture that is neither. Every prompt in the interface is loaded through here,
/// because a picture is loaded once however many places ask for it: the Space cap the row
/// wears is the Play button's too, and a path loaded twice at two filters would be one
/// picture at whichever came first.
pub(crate) fn prompt_image(asset_server: &AssetServer, path: String) -> Handle<Image> {
    asset_server.load_with_settings(path, |settings: &mut ImageLoaderSettings| {
        settings.sampler = smooth_sampler();
    })
}

/// The pictures a prompt can be wearing: the row's four, the Play button's, and the two
/// beside the platform badge. Two of them can be the same file — the row's Space cap is the
/// Play button's too — and a picture's chain is built once however many prompts point at
/// it, because there is one asset behind the handle.
///
/// A type of its own rather than spelled out where it is used, where three `With` filters
/// inside an `Or` are long enough that clippy reads the parameter as a type nobody can
/// follow.
type PromptImage<'w, 's> = Query<
    'w,
    's,
    &'static ImageNode,
    Or<(With<ActionPrompt>, With<PlayPrompt>, With<PlatformPrompt>)>,
>;

/// Build each prompt's mip chain, once its picture has loaded.
///
/// Bevy 0.15 loads an image at one mip level and builds no chain for it —
/// `ImageLoaderSettings` has nothing to ask for one with — and this app's answer everywhere
/// else has been to ship art at the size it is drawn. See `library::load_art`, whose doc
/// says as much about the badges. A prompt cannot be shipped that way: the set is cut at
/// 128 px squares and drawn at [`PROMPT_SIZE`], 36, with the keyboard's Space cap at 54.
/// That is 3.6:1 of minification, and a linear sampler resamples that from a 2x2
/// neighbourhood and no more. Measured in a capture of the row: a keycap's edge went from
/// black to its full white inside a single pixel, and its legend — a couple of pixels of
/// type in the source — came out as a ragged mixture of greys.
///
/// So the chain is built here: half the size at a time down to 1 px, each texel the average
/// of four from the level above. Premultiplied, because the keycaps are drawn on
/// transparent *black* — 6327 of `T_F_Key_White.png`'s 16384 pixels are (0, 0, 0, 0) — and
/// an average that ignored alpha would pull a dark rim out of every edge of a white cap.
/// Averaged in linear light, because averaging sRGB-encoded numbers darkens everything
/// between the colours being averaged.
///
/// `smooth_sampler` already asks for `mipmap_filter: Linear`, so once the levels exist the
/// GPU blends between them as the picture shrinks — 36 px of prompt falls between the 64
/// and the 32 — which is where the smoothing comes from.
pub(crate) fn prompt_mipmaps(mut images: ResMut<Assets<Image>>, prompts: PromptImage) {
    for prompt in &prompts {
        // Read first, and only ask for `&mut` when there is something to write:
        // `Assets::get_mut` queues a `Modified` event whether or not anything is written
        // through it, and a modified image is re-extracted and re-uploaded to the GPU. With
        // `get_mut` unconditional this ran the whole chain every frame, for every prompt —
        // four to six textures rebuilt and sent across the bus, sixty times a second.
        let Some(image) = images.get(&prompt.image) else {
            // Not loaded yet. The next frame will have it.
            continue;
        };
        // One level deep means the chain has not been built. That is the whole of the
        // bookkeeping, and it is what makes this run once per picture.
        if image.texture_descriptor.mip_level_count > 1 {
            continue;
        }
        if let Some(mut image) = images.get_mut(&prompt.image) {
            add_mip_chain(&mut image);
        }
    }
}

/// Halve an image's data to 1 px, appending each level, and count the levels.
///
/// RGBA8 only, which is what the prompts are: anything else is left one level deep rather
/// than half converted. Pure, `&mut Image` in and out, so a test can drive it with a
/// picture small enough to check by hand — see `prompt_mipmaps_halve_and_keep_their_colour`.
pub(crate) fn add_mip_chain(image: &mut Image) {
    const CHANNELS: usize = 4;

    if !matches!(
        image.texture_descriptor.format,
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
    ) {
        return;
    }

    let mut width = image.texture_descriptor.size.width as usize;
    let mut height = image.texture_descriptor.size.height as usize;
    if width < 2 && height < 2 {
        return;
    }

    let mut levels = 1;
    let mut source = image.data.clone();

    while width > 1 || height > 1 {
        let (next_width, next_height) = ((width / 2).max(1), (height / 2).max(1));
        let mut level = Vec::with_capacity(next_width * next_height * CHANNELS);

        for y in 0..next_height {
            for x in 0..next_width {
                // Four texels of the level above, clamped into the picture: at an odd
                // size the last column and the last row are sampled twice.
                let mut sum = [0.0f32; CHANNELS];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let sx = (2 * x + dx).min(width - 1);
                    let sy = (2 * y + dy).min(height - 1);
                    let at = (sy * width + sx) * CHANNELS;
                    let alpha = source[at + 3] as f32 / 255.0;
                    for channel in 0..3 {
                        sum[channel] += to_linear(source[at + channel]) * alpha;
                    }
                    sum[3] += alpha;
                }

                for channel in 0..3 {
                    // Back out of the premultiplication. Four transparent texels leave a
                    // texel with no coverage, and no colour to divide by.
                    let covered = if sum[3] > 0.0 {
                        sum[channel] / sum[3]
                    } else {
                        0.0
                    };
                    level.push(to_srgb(covered));
                }
                level.push((sum[3] / 4.0 * 255.0).round().clamp(0.0, 255.0) as u8);
            }
        }

        image.data.extend_from_slice(&level);
        levels += 1;
        source = level;
        width = next_width;
        height = next_height;
    }

    image.texture_descriptor.mip_level_count = levels;
}

/// One 8-bit sRGB channel as linear light.
pub(crate) fn to_linear(value: u8) -> f32 {
    let encoded = value as f32 / 255.0;
    if encoded <= 0.040_45 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

/// The same, back again.
pub(crate) fn to_srgb(linear: f32) -> u8 {
    let encoded = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Where the prompt for the input that *confirms* a selection lives.
///
/// This is the one the detail view's Play button shows: the input that picked the game
/// out of the row is the input that starts it again. Space on the keyboard — the key
/// that brings a game forward and then plays it, so the cap on the button is the key
/// the player has just used — and the bottom button on a pad, which is the one the
/// action row's Play carries too, because it is the button a thumb reaches for either
/// way. Pure, like `prompt_path`.
pub(crate) fn confirm_prompt(device: InputDevice) -> Option<String> {
    let file = match device {
        InputDevice::Keyboard => "T_Space_Key_White.png".to_string(),
        pad => PAD_PROMPTS
            .iter()
            .find(|(family, _)| *family == pad)
            .and_then(|(_, files)| files.first())?
            .to_string(),
    };

    Some(format!(
        "textures/input/{}/{}/{file}",
        device.folder(),
        device.style()
    ))
}

/// Where one direction of the platform switch's prompt lives, relative to `assets/`.
///
/// Pure, like [`prompt_path`], so both of them can be checked against the icon set without
/// a running app or a pad to hand.
pub(crate) fn platform_prompt_path(device: InputDevice, step: PlatformStep) -> Option<String> {
    let index = step.index();
    let file = match device {
        InputDevice::Keyboard => format!(
            "T_{}_Key_{KEYBOARD_STYLE}.png",
            PLATFORM_LETTERS.get(index)?
        ),
        pad => PAD_PLATFORM_PROMPTS
            .iter()
            .find(|(family, _)| *family == pad)
            .and_then(|(_, files)| files.get(index))?
            .to_string(),
    };

    Some(format!(
        "textures/input/{}/{}/{file}",
        device.folder(),
        device.style()
    ))
}

/// One direction of the platform switch, as a prompt beside the platform badge.
///
/// A component rather than a position, because the two of them are rebuilt with the badge
/// every time the console changes — see `scene::spawn_badge` — and the picture on them
/// follows whatever is in the player's hands rather than whatever was at the time.
#[derive(Component, Clone, Copy)]
pub(crate) struct PlatformPrompt(pub(crate) PlatformStep);

/// How much taller than a letter key's prompt the Space cap is drawn.
///
/// A Space cap is a wide, short key, and it is drawn inside the same square as the
/// letter keys — so most of its square is empty and its cap comes out smaller than the
/// letters beside it. Half again as tall brings its cap up to their height.
pub(crate) const PROMPT_TALL_SCALE: f32 = 1.5;

/// How big an action's prompt is drawn, in pixels.
///
/// The keyboard's Space is the tall one; every other prompt — the keyboard's letters and
/// every pad button — is the square the set is drawn at. Pure, so the sizes can be
/// checked without a window or a device.
pub(crate) fn prompt_size(device: InputDevice, action: usize) -> Vec2 {
    let tall = device == InputDevice::Keyboard && KEYS.get(action) == Some(&KeyCode::Space);
    Vec2::splat(if tall {
        PROMPT_SIZE * PROMPT_TALL_SCALE
    } else {
        PROMPT_SIZE
    })
}

/// Which family a pad belongs to, from what the OS says about it.
///
/// The vendor IDs are the reliable part — Microsoft 0x045E, Sony 0x054C, Nintendo
/// 0x057E — and the name is the fallback, for pads that arrive with none, or with
/// the generic "HID-compliant game controller" Windows hands to one it has no
/// driver for. Anything unrecognised gets the Xbox prompts, which is what most
/// pads plugged into a Windows machine are. Pure, so every case can be checked
/// without a pad to hand.
pub(crate) fn classify_pad(
    name: &str,
    vendor_id: Option<u16>,
    product_id: Option<u16>,
) -> InputDevice {
    let name = name.to_ascii_lowercase();

    match vendor_id {
        Some(0x045E) => InputDevice::Xbox,
        Some(0x057E) => InputDevice::Switch,
        Some(0x054C) => playstation(&name, product_id),
        _ => {
            // "xbox" first: "Xbox Wireless Controller" contains "wireless
            // controller", which is the DualShock 4's own name over Bluetooth, and
            // reading that before this one turns an Xbox pad into a PlayStation.
            if name.contains("xbox") {
                InputDevice::Xbox
            } else if name.contains("dualsense") || name.contains("ps5") {
                InputDevice::PlayStation5
            } else if name.contains("dualshock")
                || name.contains("playstation")
                || name.contains("ps4")
                || name.contains("wireless controller")
            {
                InputDevice::PlayStation4
            } else if name.contains("switch")
                || name.contains("nintendo")
                || name.contains("joy-con")
                || name.contains("pro controller")
            {
                InputDevice::Switch
            } else {
                InputDevice::Xbox
            }
        }
    }
}

/// Which of Sony's two a Sony pad is.
///
/// It needs saying on its own because the two share a vendor ID *and*, over
/// Bluetooth, a name: a DualSense reports itself as "Wireless Controller", which
/// is what a DualShock 4 calls itself as well. The product IDs are what settle
/// that — 0x0CE6 is the DualSense, 0x05C4 and 0x09CC are the DualShock 4 — and
/// where the OS reports none, the name is read for "DualSense" and the older pad
/// assumed otherwise.
fn playstation(name: &str, product_id: Option<u16>) -> InputDevice {
    match product_id {
        Some(0x0CE6) => InputDevice::PlayStation5,
        Some(0x05C4) | Some(0x09CC) => InputDevice::PlayStation4,
        _ if name.contains("dualsense") || name.contains("ps5") => InputDevice::PlayStation5,
        _ => InputDevice::PlayStation4,
    }
}

/// Which device the prompts are drawn for, and what each connected pad is.
#[derive(Resource, Default)]
pub(crate) struct InputDeviceState {
    /// The family the row is showing.
    pub(crate) device: InputDevice,
    /// The family of every connected pad, by entity.
    ///
    /// Per pad rather than one "the pad", because more than one thing can present
    /// itself as a gamepad — a DualSense and a driver's virtual controller in its
    /// image are two of them — and which is in the player's hands is only knowable
    /// from which one they touched. Keyed by entity so the pad that was used is
    /// the pad whose prompts are shown, rather than whichever connected last.
    families: HashMap<Entity, InputDevice>,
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
    gamepads: Query<(Entity, &Gamepad)>,
    mut state: ResMut<InputDeviceState>,
) {
    if keyboard.used() && state.device != InputDevice::Keyboard {
        state.device = InputDevice::Keyboard;
    }

    // Every pad is classified as it arrives, and logged. The log is the only place
    // the name and the IDs that judgement was made on can be seen, and a pad read
    // as the wrong family is otherwise invisible: the prompts simply show the
    // wrong buttons and nothing says why.
    for event in connections.read() {
        match &event.connection {
            GamepadConnection::Connected {
                name,
                vendor_id,
                product_id,
            } => {
                let family = classify_pad(name, *vendor_id, *product_id);
                info!("pad {family:?}: {name:?}, vendor {vendor_id:?}, product {product_id:?}");
                state.families.insert(event.gamepad, family);
            }
            GamepadConnection::Disconnected => {
                state.families.remove(&event.gamepad);
            }
        }
    }

    for (entity, pad) in &gamepads {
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
            // The pad whose buttons these are, rather than the last one to
            // connect. A pad that never announced itself gets the Xbox prompts.
            let family = state
                .families
                .get(&entity)
                .copied()
                .unwrap_or(InputDevice::Xbox);
            // Written only when it really changes, and the same above: the prompts repaint on
            // `InputDeviceState` being *changed*, and writing the family it already holds marks
            // it changed — which had every prompt in the interface repainted, and its texture
            // looked up again, on every frame the mouse twitched or a stick drifted.
            if state.device != family {
                state.device = family;
            }
        }
    }
}

/// Show the prompts the device in the player's hands actually has: the row's four.
///
/// One system per set of prompts rather than one system with three queries. Two queries over
/// `ImageNode` in the same system need `Without` filters to prove they cannot touch the same
/// node, and those filters are what made the types unreadable; each of these three owns its own
/// set outright instead.
///
/// The prompt's own colour is left to [`crate::detail::fade_action_trim`], which is the only
/// writer of it: it is white in every state, and written every frame so the prompts fade with
/// the rest of the trim when the details are open.
pub(crate) fn update_prompts(
    state: Res<InputDeviceState>,
    asset_server: Res<AssetServer>,
    mut prompts: Query<(&ActionPrompt, &mut ImageNode, &mut Node)>,
) {
    if !state.is_changed() {
        return;
    }

    for (prompt, mut image, mut node) in &mut prompts {
        let Some(path) = prompt_path(state.device, prompt.0) else {
            continue;
        };
        image.image = prompt_image(&asset_server, path);
        // The size comes with the picture: the keyboard's Space cap is drawn half again
        // as tall as its letters, and a pad's buttons are all the same square.
        let size = prompt_size(state.device, prompt.0);
        node.width = Val::Px(size.x);
        node.height = Val::Px(size.y);
    }
}

/// The detail view's Play button wears the prompt for whatever confirms a selection, which is a
/// different key per device, so it follows the device like the row's do.
pub(crate) fn update_play_prompt(
    state: Res<InputDeviceState>,
    asset_server: Res<AssetServer>,
    mut play: Query<(&mut ImageNode, &mut Node), With<PlayPrompt>>,
) {
    if !state.is_changed() {
        return;
    }

    for (mut image, mut node) in &mut play {
        image.image = prompt_image(
            &asset_server,
            confirm_prompt(state.device).unwrap_or_default(),
        );
        let size = prompt_size(state.device, 0);
        node.width = Val::Px(size.x);
        node.height = Val::Px(size.y);
    }
}

/// The two beside the platform badge, and nothing else about them: every one of these is drawn
/// in the square the set is cut at — neither Q and E nor a shoulder button is the keyboard's
/// wide, short Space cap — so their box is the same on every device.
///
/// This is the one that also answers to a prompt that has just been *spawned*, because those two
/// are rebuilt with the badge every time the console changes and arrive wearing the keyboard's
/// prompts whatever the player is holding.
pub(crate) fn update_platform_prompts(
    state: Res<InputDeviceState>,
    asset_server: Res<AssetServer>,
    fresh: Query<(), Added<PlatformPrompt>>,
    mut prompts: Query<(&PlatformPrompt, &mut ImageNode)>,
) {
    if !state.is_changed() && fresh.is_empty() {
        return;
    }

    for (prompt, mut image) in &mut prompts {
        let Some(path) = platform_prompt_path(state.device, prompt.0) else {
            continue;
        };
        image.image = prompt_image(&asset_server, path);
    }
}
