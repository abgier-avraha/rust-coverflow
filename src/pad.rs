//! The pad, on Android.
//!
//! Bevy reads gamepads through `gilrs`, which has no Android backend, so on a phone
//! the app logs `Failed to start Gilrs` and every `Gamepad` query in the tree comes
//! back empty. This module is what fills that in, and the route it takes was not the
//! obvious one. It is worth writing down, because three of the four ways were tried
//! and each failed for a different reason.
//!
//! **The buttons and the d-pad ride winit's key events.** A pad button arrives as a
//! `KeyCode::Unidentified` carrying Android's own number, and the d-pad as the arrow
//! key winit's table makes of `KEYCODE_DPAD_*`. [`pad_key`] reads both; the arrows
//! have to be taken back off the keyboard afterwards, which is
//! [`suppress_arrow_keys`]'s job.
//!
//! **The sticks needed winit itself patched.** Android delivers a stick as a
//! `MotionEvent` axis, and winit's Android backend had never reported one — it
//! forwarded motion only along its touch path, where a stick becomes a *position* on
//! the screen and the readings are thrown away. `DeviceEvent::Motion` already existed
//! in winit for exactly this; it had simply never been emitted on Android. So
//! `vendor/winit` emits it now, and `vendor/bevy_winit` carries it the rest of the
//! way as `AndroidGamepadAxisChanged`, which [`android_axes`] reads. See the note on
//! `[patch.crates-io]` in `Cargo.toml`.
//!
//! The two paths that did *not* work, and why — since each looks like it should:
//!
//!   - **The activity's own callbacks.** `MainActivity` overrides
//!     `onGenericMotionEvent`, `onKeyDown`/`onKeyUp` and `dispatchKeyEvent`, and on a
//!     `NativeActivity` none of them is ever called. The native glue attaches the
//!     input queue and reads it itself, so the Java side of the activity is bypassed
//!     entirely. Injecting the BACK key into the app on a Retroid Pocket 4 Pro leaves
//!     it running, which is how that was finally established.
//!   - **Reading the NDK queue directly.** winit owns it and its event loop is *woken
//!     by* it: reading it per frame races winit and loses — one event in six, measured
//!     on the same device — and holding it stops winit's loop altogether, at which
//!     point the app freezes and Android kills it for not answering (`Waited 5003ms
//!     for MotionEvent`).
//!
//! Winit upstream is not going to grow this: `DeviceEvent::Motion` was deliberately
//! removed from its other backends (rust-windowing/winit#3819 — "gamepad support is
//! outside Winit's scope"), and the PR that would have re-added it for Android
//! (#4618) was closed unmerged by its own author, who wrote that the axes "belong in a
//! dedicated Android/gamepad input layer". That layer is this module, and it is why
//! the two crates are vendored rather than asked for.
//!
//! Nothing is decided in Java or in either patch: the axis numbers and key codes that
//! cross are Android's own, so the tables that turn them into Bevy's buttons and
//! sticks live here, where they can be tested without a phone.

use bevy::input::gamepad::{GamepadAxis, GamepadButton};
use bevy::input::keyboard::{KeyCode, NativeKeyCode};

/// The rest of Bevy, which only the Android half below needs: the tables above are
/// pure functions over two types and want nothing else.
#[cfg(target_os = "android")]
use bevy::prelude::*;

/// The rest of Bevy's gamepad vocabulary, which only the Android half below
/// speaks: on the desktop it is `bevy_gilrs` that does.
#[cfg(target_os = "android")]
use bevy::input::gamepad::{
    GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent,
    RawGamepadButtonChangedEvent, RawGamepadEvent,
};

/// The key events the buttons are read from — see [`pad_key`]. Not in the prelude,
/// and only the Android half wants it.
#[cfg(target_os = "android")]
use bevy::input::keyboard::KeyboardInput;

/// The button a winit key event is, or `None` for a key that is not a pad's.
///
/// This is the route the buttons actually come by, and it is worth saying why.
/// `MainActivity`'s callbacks looked like the cleaner one — they see the pad's own
/// `KeyEvent`s and its `MotionEvent`s alike — but on a `NativeActivity` they are
/// never called at all. The native glue attaches the input queue and reads it
/// itself, so the events never reach the Java side of the activity: injecting the
/// BACK key into this app on a Retroid Pocket 4 Pro leaves it running, and neither
/// `dispatchKeyEvent` nor `onKeyDown` is asked. What does arrive is winit's key
/// events, because winit is reading that queue — a pad button as an `Unidentified`
/// carrying Android's own number, and the d-pad as the *arrow key* winit's table
/// maps it onto.
///
/// The arrows are here because the system reports a d-pad press as
/// `KEYCODE_DPAD_*` whether the pad underneath calls it a set of buttons or a hat,
/// and winit has no name for those but the arrow keys. They are also the one thing
/// two paths could both act on — `input.rs` scrolls on arrows as well as on
/// `GamepadButton::DPad*` — so [`suppress_arrow_keys`] takes the key back off the
/// keyboard once the pad has claimed it.
#[allow(dead_code)]
pub(crate) fn pad_key(key: KeyCode) -> Option<GamepadButton> {
    match key {
        KeyCode::Unidentified(NativeKeyCode::Android(code)) => button_for(code),
        KeyCode::ArrowUp => Some(GamepadButton::DPadUp),
        KeyCode::ArrowDown => Some(GamepadButton::DPadDown),
        KeyCode::ArrowLeft => Some(GamepadButton::DPadLeft),
        KeyCode::ArrowRight => Some(GamepadButton::DPadRight),
        _ => None,
    }
}

/// The arrow key a d-pad button wears, if it is one of the four.
#[allow(dead_code)]
pub(crate) fn arrow_for(button: GamepadButton) -> Option<KeyCode> {
    match button {
        GamepadButton::DPadUp => Some(KeyCode::ArrowUp),
        GamepadButton::DPadDown => Some(KeyCode::ArrowDown),
        GamepadButton::DPadLeft => Some(KeyCode::ArrowLeft),
        GamepadButton::DPadRight => Some(KeyCode::ArrowRight),
        _ => None,
    }
}

/// Android's own names for the keys a pad sends, as `android.view.KeyEvent` has
/// them: the four face buttons, the shoulders and their triggers, the sticks as
/// clicks, start, select and mode — and the d-pad, which the system reports as
/// `KEYCODE_DPAD_*` whether the pad underneath calls it a set of buttons or a hat.
mod android {
    pub(super) const DPAD_UP: u32 = 19;
    pub(super) const DPAD_DOWN: u32 = 20;
    pub(super) const DPAD_LEFT: u32 = 21;
    pub(super) const DPAD_RIGHT: u32 = 22;
    pub(super) const BUTTON_A: u32 = 96;
    pub(super) const BUTTON_B: u32 = 97;
    pub(super) const BUTTON_X: u32 = 99;
    pub(super) const BUTTON_Y: u32 = 100;
    pub(super) const BUTTON_L1: u32 = 102;
    pub(super) const BUTTON_R1: u32 = 103;
    pub(super) const BUTTON_L2: u32 = 104;
    pub(super) const BUTTON_R2: u32 = 105;
    pub(super) const BUTTON_THUMBL: u32 = 106;
    pub(super) const BUTTON_THUMBR: u32 = 107;
    pub(super) const BUTTON_START: u32 = 108;
    pub(super) const BUTTON_SELECT: u32 = 109;
    pub(super) const BUTTON_MODE: u32 = 110;
}

/// The button Bevy calls each of those keys, or `None` for a key that is not a
/// pad's — every other thing on a phone sends keys too, and most of them are not
/// this.
///
/// Bevy names a pad's face buttons by *position* rather than by letter — `South`
/// is the bottom one, whatever is printed on it — which is what makes one table
/// right for every family. Pure, so all of it can be held by a test without a
/// phone to hand.
#[allow(dead_code)]
pub(crate) fn button_for(keycode: u32) -> Option<GamepadButton> {
    use android::*;
    Some(match keycode {
        DPAD_UP => GamepadButton::DPadUp,
        DPAD_DOWN => GamepadButton::DPadDown,
        DPAD_LEFT => GamepadButton::DPadLeft,
        DPAD_RIGHT => GamepadButton::DPadRight,
        BUTTON_A => GamepadButton::South,
        BUTTON_B => GamepadButton::East,
        BUTTON_X => GamepadButton::West,
        BUTTON_Y => GamepadButton::North,
        BUTTON_L1 => GamepadButton::LeftTrigger,
        BUTTON_R1 => GamepadButton::RightTrigger,
        BUTTON_L2 => GamepadButton::LeftTrigger2,
        BUTTON_R2 => GamepadButton::RightTrigger2,
        BUTTON_THUMBL => GamepadButton::LeftThumb,
        BUTTON_THUMBR => GamepadButton::RightThumb,
        BUTTON_START => GamepadButton::Start,
        BUTTON_SELECT => GamepadButton::Select,
        BUTTON_MODE => GamepadButton::Mode,
        _ => return None,
    })
}

/// Android's axis numbers, from `android.view.MotionEvent`: `AXIS_X` is 0 and the
/// list runs on from there, with the two sticks and the two triggers a long way
/// down it. Spelled out rather than taken from the NDK's constants so the table
/// below can be read, and tested, without a phone in the way — they are fixed by
/// the platform's ABI, not by the version of the NDK that happens to be installed.
mod motion_axis {
    pub(super) const X: u32 = 0;
    pub(super) const Y: u32 = 1;
    pub(super) const Z: u32 = 11;
    pub(super) const RZ: u32 = 14;
    pub(super) const HAT_X: u32 = 15;
    pub(super) const HAT_Y: u32 = 16;
    pub(super) const LTRIGGER: u32 = 17;
    pub(super) const RTRIGGER: u32 = 18;
}

/// The Bevy axis an Android axis is, and which way round it counts — or `None` for
/// the many axes that are not a pad's.
///
/// Android names a pad's sticks by position rather than by side: `X` and `Y` are
/// the left stick, `Z` and `Rz` the right — the names a Linux pad uses, and what
/// the handheld reports. `Rx`/`Ry` are deliberately left alone: a pad that keeps
/// its right stick there tends to put something else on `Z`/`Rz`, and the wrong
/// guess is a stick that fights itself.
///
/// The hat — the d-pad reported as axes rather than as buttons — is deliberately
/// *not* here. The system turns a hat into `KEYCODE_DPAD_*` keys as well, which
/// [`button_for`] already reads, and reading the hat as well would count every
/// press of it twice.
///
/// Y comes back **negated**, because the platforms disagree about which way is up.
/// Android reports a stick pushed up as a negative Y, the way a screen counts down
/// the page; `input.rs` was written against a driver that reports it the other way
/// round — see the note on `stick_turn`. Left unnegated, the right stick would lean
/// the case the opposite way from every other platform.
#[allow(dead_code)]
pub(crate) fn axis_for(axis: u32) -> Option<(GamepadAxis, f32)> {
    use motion_axis::*;
    Some(match axis {
        X => (GamepadAxis::LeftStickX, 1.0),
        Y => (GamepadAxis::LeftStickY, -1.0),
        Z => (GamepadAxis::RightStickX, 1.0),
        RZ => (GamepadAxis::RightStickY, -1.0),
        LTRIGGER => (GamepadAxis::LeftZ, 1.0),
        RTRIGGER => (GamepadAxis::RightZ, 1.0),
        // Named and rejected rather than left to the catch-all, because it is the
        // one axis on the pad that looks mappable and must not be: the d-pad
        // reaches us as buttons, and reading the hat as well would count every
        // press of it twice.
        HAT_X | HAT_Y => return None,
        _ => return None,
    })
}

/// An axis reading as a fraction of full travel, the way the rest of the app
/// expects one.
///
/// Android is supposed to report a pad's axes that way, and most do — but the NDK
/// hands through whatever the driver said, and a driver reporting raw evdev units
/// reports them in the thousands. Anything past full travel is read as full travel,
/// which is what a stick held against its stop means anyway.
#[allow(dead_code)]
pub(crate) fn normalise_axis(value: f32) -> f32 {
    if !value.is_finite() {
        return 0.0;
    }
    let scaled = if value.abs() > 1.0 {
        value / 32767.0
    } else {
        value
    };
    scaled.clamp(-1.0, 1.0)
}

/// Everything below is the Android half, and nothing on the desktop needs any of
/// it: the tables above are the part a test can reach.
#[cfg(target_os = "android")]
mod bridge {
    use std::ffi::{c_void, CString};
    use std::os::raw::{c_char, c_int};
    use std::sync::Mutex;

    extern "C" {
        fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    /// A line to logcat, written by hand.
    ///
    /// Bevy installs the app's logger, and on Android that means logcat — but not
    /// yet: `JNI_OnLoad` below runs while the library is being loaded, before any
    /// of the app exists. So this is the one place that talks to logcat directly.
    pub(super) fn logcat(message: &str) {
        let (Ok(tag), Ok(text)) = (
            CString::new("rust-coverflow"),
            CString::new(message.to_owned()),
        ) else {
            return;
        };
        // 4 is `ANDROID_LOG_INFO`; the value is fixed by the NDK's ABI.
        unsafe { __android_log_write(4, tag.as_ptr(), text.as_ptr()) };
    }

    /// One thing `MainActivity` saw, waiting to be turned into a Bevy gamepad
    /// event.
    ///
    /// Queued rather than delivered directly because the two sides run in
    /// different places: Java's callbacks arrive on the Android main thread, and a
    /// Bevy system may be on any of the task pool's threads by the time it looks.
    pub(super) enum PadMessage {
        Added {
            name: String,
            vendor_id: Option<u16>,
            product_id: Option<u16>,
        },
        Removed,
        Axis {
            axis: u32,
            value: f32,
        },
        Button {
            keycode: u32,
            pressed: bool,
        },
    }

    /// Where the callbacks below leave what they saw.
    ///
    /// A lock and a vector, which is enough: a pad sends a few of these per frame
    /// at most, and contention is nil because the only writer is the thread the app
    /// is running on. A channel would be a dependency for no gain.
    static QUEUE: Mutex<Vec<PadMessage>> = Mutex::new(Vec::new());

    pub(super) fn push(message: PadMessage) {
        if let Ok(mut queue) = QUEUE.lock() {
            queue.push(message);
        }
    }

    pub(super) fn take() -> Vec<PadMessage> {
        QUEUE
            .lock()
            .map(|mut queue| std::mem::take(&mut *queue))
            .unwrap_or_default()
    }

    /// A USB id, or nothing: an id of zero is how the system says it did not
    /// report one.
    fn id(value: jni::sys::jint) -> Option<u16> {
        u16::try_from(value).ok().filter(|id| *id != 0)
    }

    use jni::objects::{JClass, JString};
    use jni::sys::{jboolean, jfloat, jint, JNI_VERSION_1_6};
    use jni::{JNIEnv, NativeMethod};

    /// The four entry points `MainActivity` calls, one per shape of thing a pad
    /// does.
    ///
    /// These were written the usual way first — `#[no_mangle]` with a symbol named
    /// after the Java convention — and the device disagreed: `No implementation
    /// found for void ...MainActivity.nativeDeviceAdded`, with the symbol
    /// demonstrably present in the *installed* APK's `.dynsym` (pulled off the
    /// phone and read). The cause was neither the name nor the export, and it is
    /// worth knowing: `NativeActivity` opens the library from native code, so it is
    /// never registered with the class loader, and nothing JNI looks up by name can
    /// be found — not these, and not even `JNI_OnLoad`, which was never called
    /// either. One `System.loadLibrary` in `MainActivity.onCreate` fixes all of it;
    /// see the note there.
    ///
    /// Both ways of binding are kept. `JNI_OnLoad` below registers the four by
    /// hand, which checks their signatures at load time — a mistake in one is then a
    /// line in logcat rather than a crash on the first button press — and
    /// `#[export_name]` puts the conventional names in `.dynsym` as well, so the
    /// by-name route works for a runtime that never calls `JNI_OnLoad`. Either is
    /// enough on its own.
    #[export_name = "Java_com_abgieravraha_rustcoverflow_MainActivity_nativeDeviceAdded"]
    pub(super) extern "system" fn native_device_added(
        mut env: JNIEnv,
        _class: JClass,
        _device_id: jint,
        vendor_id: jint,
        product_id: jint,
        name: JString,
    ) {
        push(PadMessage::Added {
            name: env
                .get_string(&name)
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            vendor_id: id(vendor_id),
            product_id: id(product_id),
        });
    }

    #[export_name = "Java_com_abgieravraha_rustcoverflow_MainActivity_nativeDeviceRemoved"]
    pub(super) extern "system" fn native_device_removed(
        _env: JNIEnv,
        _class: JClass,
        _device_id: jint,
    ) {
        push(PadMessage::Removed);
    }

    #[export_name = "Java_com_abgieravraha_rustcoverflow_MainActivity_nativeAxis"]
    pub(super) extern "system" fn native_axis(
        _env: JNIEnv,
        _class: JClass,
        _device_id: jint,
        axis: jint,
        value: jfloat,
    ) {
        push(PadMessage::Axis {
            axis: axis.max(0) as u32,
            value,
        });
    }

    #[export_name = "Java_com_abgieravraha_rustcoverflow_MainActivity_nativeButton"]
    pub(super) extern "system" fn native_button(
        _env: JNIEnv,
        _class: JClass,
        _device_id: jint,
        keycode: jint,
        pressed: jboolean,
    ) {
        push(PadMessage::Button {
            keycode: keycode.max(0) as u32,
            pressed: pressed != 0,
        });
    }

    /// Bind the four above to `MainActivity`, by hand.
    ///
    /// The runtime calls this as soon as the library is loaded — before any of the
    /// app exists — and the return value says which JNI version is being spoken.
    /// A failure is logged and swallowed rather than thrown: a library that cannot
    /// bind its methods should still load, and say so in logcat.
    ///
    /// # Safety
    ///
    /// `vm` is the `JavaVM*` the runtime passes, which is valid for the life of the
    /// process. `_reserved` is reserved by the specification and ignored.
    #[no_mangle]
    pub unsafe extern "system" fn JNI_OnLoad(
        vm: *mut jni::sys::JavaVM,
        _reserved: *mut c_void,
    ) -> jint {
        bind_natives(vm);
        JNI_VERSION_1_6
    }

    fn bind_natives(vm: *mut jni::sys::JavaVM) {
        let methods = [
            NativeMethod {
                name: "nativeDeviceAdded".into(),
                sig: "(IIILjava/lang/String;)V".into(),
                fn_ptr: native_device_added
                    as extern "system" fn(JNIEnv, JClass, jint, jint, jint, JString)
                    as *mut c_void,
            },
            NativeMethod {
                name: "nativeDeviceRemoved".into(),
                sig: "(I)V".into(),
                fn_ptr: native_device_removed as extern "system" fn(JNIEnv, JClass, jint)
                    as *mut c_void,
            },
            NativeMethod {
                name: "nativeAxis".into(),
                sig: "(IIF)V".into(),
                fn_ptr: native_axis as extern "system" fn(JNIEnv, JClass, jint, jint, jfloat)
                    as *mut c_void,
            },
            NativeMethod {
                name: "nativeButton".into(),
                sig: "(IIZ)V".into(),
                fn_ptr: native_button as extern "system" fn(JNIEnv, JClass, jint, jint, jboolean)
                    as *mut c_void,
            },
        ];

        // Every call below is a JNI call, which is what makes this unsafe. The
        // `vm` came from the runtime and is good for the process's life.
        unsafe {
            let Ok(vm) = jni::JavaVM::from_raw(vm) else {
                logcat("pad: JNI_OnLoad was handed a null JavaVM");
                return;
            };
            let Ok(mut env) = vm.get_env() else {
                logcat("pad: no JNIEnv on the loading thread");
                return;
            };
            match env.find_class("com/abgieravraha/rustcoverflow/MainActivity") {
                Ok(class) => match env.register_native_methods(class, &methods) {
                    Ok(()) => logcat("pad: four native methods registered on MainActivity"),
                    Err(error) => logcat(&format!("pad: RegisterNatives failed: {error:?}")),
                },
                Err(error) => logcat(&format!("pad: MainActivity not found: {error:?}")),
            }
        }
    }
}

/// The pad this module has told Bevy about.
///
/// One, because the app reads one — `gamepad_input` takes the first pad it finds
/// and merging two players into one coverflow has no sensible meaning — and a
/// handheld's controls are built in, so there is nothing to choose between.
#[cfg(target_os = "android")]
#[derive(Resource, Default)]
pub(crate) struct AndroidPad(Option<Entity>);

/// What the pad has been seen to do, for the log.
///
/// Every axis and every button is worth a line the first time and noise after it —
/// a stick sends its value dozens of times a second — so each one is reported once.
/// This is the instrument for a device in someone's hands: the app logs what it
/// received, and `adb logcat -s rust-coverflow` says whether the sticks arrived and
/// which of Bevy's names each button came out as. Without it the only way to check
/// a mapping is to look at the screen.
#[cfg(target_os = "android")]
#[derive(Resource, Default)]
struct SeenPad {
    axes: std::collections::HashSet<u32>,
    buttons: std::collections::HashSet<GamepadButton>,
}

/// The sticks, from the patched `winit` — see `AndroidGamepadAxisChanged`.
///
/// This is the route the analog sticks take, and the reason `vendor/` exists. The
/// Android backend of winit reports each axis as a `DeviceEvent::Motion`, the
/// patched `bevy_winit` hands it up as a Bevy event, and the mapping onto Bevy's
/// sticks — including which way up Y counts — is the same `axis_for` table the Java
/// side would have used had it ever been called.
#[cfg(target_os = "android")]
fn android_axes(
    pad: Res<AndroidPad>,
    mut seen: ResMut<SeenPad>,
    mut changes: EventReader<bevy::winit::AndroidGamepadAxisChanged>,
    mut raw: EventWriter<RawGamepadEvent>,
) {
    let Some(device) = pad.0 else {
        // No `Gamepad` to attribute a reading to yet. It arrives from
        // `MainActivity`'s scan, which runs before the app's first frame.
        changes.clear();
        return;
    };

    for change in changes.read() {
        let Some((axis, sign)) = axis_for(change.axis) else {
            continue;
        };
        if seen.axes.insert(change.axis) {
            info!(
                "pad: axis {} reads {:.3} -> {axis:?}",
                change.axis, change.value
            );
        }
        raw.send(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
            device,
            axis,
            normalise_axis(change.value) * sign,
        )));
    }
}

/// Take the arrow keys back off the keyboard once the d-pad has claimed them.
///
/// The d-pad arrives as the arrow keys, and `input.rs` scrolls on arrows as well as
/// on `GamepadButton::DPad*` — deliberately, because a keyboard should scroll too.
/// Both acting on one press moves the row two cases, so the arrow is reset for the
/// frame. It runs *after* `InputSystem` because that is what fills
/// `ButtonInput<KeyCode>`; before it there is nothing to take back.
#[cfg(target_os = "android")]
fn suppress_arrow_keys(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut raw: EventReader<RawGamepadEvent>,
) {
    for event in raw.read() {
        let RawGamepadEvent::Button(event) = event else {
            continue;
        };
        if event.value > 0.0 {
            if let Some(arrow) = arrow_for(event.button) {
                keys.reset(arrow);
            }
        }
    }
}

/// The buttons, off winit's key events.
///
/// See [`pad_key`] for why this is the route rather than `MainActivity`: on a
/// `NativeActivity` the Java callbacks are never called, and winit's keys are.
#[cfg(target_os = "android")]
fn android_keys(
    mut keys: EventReader<KeyboardInput>,
    pad: Res<AndroidPad>,
    mut seen: ResMut<SeenPad>,
    mut raw: EventWriter<RawGamepadEvent>,
) {
    let Some(device) = pad.0 else {
        // Nothing to attribute a press to yet. The pad's arrival does come from
        // `MainActivity` — from `onCreate`, which is the one part of that side the
        // framework does call — and until it lands there is no `Gamepad` to send
        // events for.
        keys.clear();
        return;
    };

    for event in keys.read() {
        let Some(button) = pad_key(event.key_code) else {
            continue;
        };
        let pressed = event.state.is_pressed();
        if pressed && seen.buttons.insert(button) {
            info!("pad: {} pressed", format!("{button:?}"));
        }
        raw.send(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
            device,
            button,
            if pressed { 1.0 } else { 0.0 },
        )));
    }
}

/// Turn what `MainActivity` saw into the gamepad events the rest of the app reads.
///
/// This is what `bevy_gilrs` would have done with a driver underneath it, and the
/// shapes match it line for line: a connection goes out twice — the plain event is
/// what `gamepad_connection_system` builds the [`Gamepad`] component from, and the
/// raw one is what carries it through to the ordered event stream — and a button or
/// an axis is one raw event each. Everything downstream — `input.rs`, `hud.rs`,
/// `detail.rs`, `prompts.rs` — is untouched, and cannot tell the difference.
#[cfg(target_os = "android")]
fn android_pad(
    mut commands: Commands,
    mut pad: ResMut<AndroidPad>,
    mut seen: ResMut<SeenPad>,
    mut raw: EventWriter<RawGamepadEvent>,
    mut connections: EventWriter<GamepadConnectionEvent>,
) {
    for message in bridge::take() {
        match message {
            bridge::PadMessage::Added {
                name,
                vendor_id,
                product_id,
            } => {
                info!("pad: '{name}' arrived (vendor {vendor_id:?}, product {product_id:?})");
                let device = commands.spawn_empty().id();
                pad.0 = Some(device);
                let event = GamepadConnectionEvent::new(
                    device,
                    GamepadConnection::Connected {
                        name,
                        vendor_id,
                        product_id,
                    },
                );
                raw.send(event.clone().into());
                connections.send(event);
            }
            bridge::PadMessage::Removed => {
                info!("pad: disconnected");
                if let Some(device) = pad.0.take() {
                    let event =
                        GamepadConnectionEvent::new(device, GamepadConnection::Disconnected);
                    raw.send(event.clone().into());
                    connections.send(event);
                }
            }
            bridge::PadMessage::Axis { axis, value } => {
                if seen.axes.insert(axis) {
                    info!(
                        "pad: axis {axis} reads {value:.3} -> {:?}",
                        axis_for(axis).map(|(axis, _)| axis)
                    );
                }
                if let (Some(device), Some((axis, sign))) = (pad.0, axis_for(axis)) {
                    raw.send(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
                        device,
                        axis,
                        normalise_axis(value) * sign,
                    )));
                }
            }
            bridge::PadMessage::Button { keycode, pressed } => {
                // No log here, unlike the axes: this arm is only reached if the
                // framework ever calls `MainActivity`'s key callbacks, and on a
                // `NativeActivity` it does not — see `pad_key` for what happens
                // instead. The arm is kept because the day that changes, the buttons
                // start working rather than start being dropped.
                if let (Some(device), Some(button)) = (pad.0, button_for(keycode)) {
                    raw.send(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
                        device,
                        button,
                        if pressed { 1.0 } else { 0.0 },
                    )));
                }
            }
        }
    }
}

/// Bevy's gamepad support, on Android: see the module documentation.
#[cfg(target_os = "android")]
pub(crate) struct AndroidPadPlugin;

#[cfg(target_os = "android")]
impl Plugin for AndroidPadPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AndroidPad>()
            .init_resource::<SeenPad>()
            // Before `InputSystem`, so a frame's events are in Bevy's hands before
            // the pipeline turns them into components, and long before anything in
            // `Update` reads them. `android_pad` drains what came over JNI and
            // `android_keys` reads winit's keys; the order between them does not
            // matter, but both have to precede `InputSystem`.
            .add_systems(
                PreUpdate,
                (android_keys, android_pad, android_axes).before(bevy::input::InputSystem),
            )
            // And one after it, for the arrow keys the d-pad wears.
            .add_systems(
                PreUpdate,
                suppress_arrow_keys.after(bevy::input::InputSystem),
            );
    }
}
