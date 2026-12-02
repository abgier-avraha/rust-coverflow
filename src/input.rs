//! Keyboard, mouse, wheel and gamepad, and what they do to the row.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::input::gamepad::{Gamepad, GamepadAxis, GamepadButton};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};

use crate::detail::*;
use crate::hud::*;
use crate::library::*;
use crate::popup::*;
use crate::prompts::*;
use crate::row::*;
use crate::theme::*;

/// A direction being held, and how long it has been held for.
///
/// Arrow keys, A/D, the d-pad and the left stick all scroll, and all of them
/// should speed up while they are held rather than moving one case per press.
/// One of these per input, so a keyboard and a pad cannot interfere with each
/// other's timers.
#[derive(Resource, Default)]
pub(crate) struct ScrollRepeat {
    /// Which way it is being held: -1, 0 or 1.
    pub(crate) direction: i32,
    /// How long it has been held, in seconds.
    pub(crate) held: f32,
    /// Steps earned but not yet taken, so the ramp is smooth rather than
    /// rounding down to nothing on a long frame and jumping on the next.
    pub(crate) carried: f32,
}

/// The ceiling on how fast the selection can move, on `Time`'s clock.
///
/// Keys, the wheel and the pad all funnel their steps through this, so no input — a key held
/// past its ramp, a wheel spun through a flick, a stick jammed to the edge — can move the
/// selection faster than one case every [`SCROLL_MIN_INTERVAL`].
#[derive(Resource, Default)]
pub(crate) struct ScrollPace {
    /// The moment of the last step, in seconds since startup, or `None` before the first, so
    /// the very first input never has to wait for the interval.
    pub(crate) last: Option<f32>,
}

/// Whether the selection may move now, given the moment it last moved.
///
/// One step per [`SCROLL_MIN_INTERVAL`]: a frame that asks for several gets the one, so a
/// burst cannot be banked up and spent afterwards. `None` means nothing has moved yet, so the
/// first step is always allowed. Pure, so the cap can be held by a test without a clock.
pub(crate) fn pace_allows(last: &mut Option<f32>, now: f32) -> bool {
    match *last {
        Some(at) if now - at < SCROLL_MIN_INTERVAL => false,
        _ => {
            *last = Some(now);
            true
        }
    }
}

/// How many steps a second a held direction moves, `held` seconds in.
///
/// Nothing at all for the first [`SCROLL_DELAY`], then a rate that climbs from
/// [`SCROLL_START_RATE`] to [`SCROLL_MAX_RATE`] over [`SCROLL_RAMP`] seconds.
/// Pure, so the shape of the ramp can be tested without a keyboard.
pub(crate) fn held_scroll_rate(held: f32) -> f32 {
    if held < SCROLL_DELAY {
        return 0.0;
    }
    let climb = ((held - SCROLL_DELAY) / SCROLL_RAMP).clamp(0.0, 1.0);
    SCROLL_START_RATE + (SCROLL_MAX_RATE - SCROLL_START_RATE) * climb
}

/// One frame of a held direction: the steps to move, and which way round.
///
/// The delay and the ramp are the whole point: a tap moves one case because the
/// rate is zero for the first [`SCROLL_DELAY`] seconds, and a hold crosses the
/// library because the rate climbs. Pure but for its own state, so a held key
/// can be simulated a frame at a time in a test.
pub(crate) fn held_scroll_steps(state: &mut ScrollRepeat, wanted: i32, dt: f32) -> i32 {
    if wanted == 0 {
        *state = ScrollRepeat::default();
        return 0;
    }
    if wanted != state.direction {
        // Turning round starts the delay again, and drops the part of a step
        // owed the other way rather than spending it in the new direction.
        state.direction = wanted;
        state.held = 0.0;
        state.carried = 0.0;
    }
    state.held += dt;

    state.carried += held_scroll_rate(state.held) * dt;
    let steps = state.carried.floor();
    state.carried -= steps;
    steps as i32 * wanted
}

/// One wheel event's delta as notches, whichever unit it arrived in.
///
/// The event says which unit it is in, and a notch is a different number in each: dividing
/// by what a notch is worth there is the whole of it. It matters because the two do not
/// agree — a browser's notch is 3 lines or 100 pixels, and taken for notches it moved three
/// cases. See the two constants.
pub(crate) fn wheel_notches(unit: MouseScrollUnit, delta: f32) -> f32 {
    match unit {
        MouseScrollUnit::Line => delta / WHEEL_LINES_PER_NOTCH,
        MouseScrollUnit::Pixel => delta / WHEEL_PIXELS_PER_NOTCH,
    }
}

/// One frame of wheel movement: how many cases the selection should move.
///
/// A positive delta is the wheel turning up, which goes back through the
/// library, so the steps come out negative — the same way the left arrow key
/// works. The fraction of a notch is kept, so a touchpad's smaller deltas add up
/// rather than being discarded one at a time.
pub(crate) fn wheel_steps(carried: &mut f32, delta: f32) -> i32 {
    if !delta.is_finite() {
        return 0;
    }
    *carried += delta;

    let steps = ((*carried / WHEEL_STEP).trunc() as i32).clamp(-WHEEL_MAX_STEPS, WHEEL_MAX_STEPS);
    *carried -= steps as f32 * WHEEL_STEP;
    // A flick that hit the cap must not leave the rest of itself banked up, or
    // the row would carry on moving after the wheel had stopped.
    if steps.abs() == WHEEL_MAX_STEPS {
        *carried = 0.0;
    }
    -steps
}

/// Which way the scroll keys are being held: -1, 0 or 1. Both at once is
/// nothing, rather than whichever happens to be tested first.
///
/// `arrows` is false while a popup is open, because the arrow keys are the popup's own:
/// they walk its rows and move the value on the row they are on — see `popup_keys`. A
/// and D still scroll the library, so the row does not have to be shut to be looked at.
pub(crate) fn held_key_direction(keys: &ButtonInput<KeyCode>, arrows: bool) -> i32 {
    let left = keys.pressed(KeyCode::KeyA) || (arrows && keys.pressed(KeyCode::ArrowLeft));
    let right = keys.pressed(KeyCode::KeyD) || (arrows && keys.pressed(KeyCode::ArrowRight));
    match (left, right) {
        (true, false) => -1,
        (false, true) => 1,
        _ => 0,
    }
}

/// Horizontal scrolling: the arrow keys or A/D, the mouse wheel, and a direction
/// held down long enough to speed up.
pub(crate) fn scroll_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut wheel: EventReader<MouseWheel>,
    mut repeat: ResMut<ScrollRepeat>,
    mut carried: Local<f32>,
    mut unit_seen: Local<Option<MouseScrollUnit>>,
    console: Res<CurrentConsole>,
    shelf: Res<Shelf>,
    popups: Res<Popups>,
    mut pace: ResMut<ScrollPace>,
    mut selection: ResMut<Selection>,
) {
    // This keeps working while the details are open: stepping moves the selection, and
    // the detail view answers that with its swipe — see `track_detail_slide`.
    let mut delta: i32 = 0;

    // While a popup is open the arrow keys are its own — see `popup_keys` — because they
    // are also the keys that move the value on the row they are on, and a knob that
    // scrolled the library behind the panel as it turned would be unusable. A and D, the
    // wheel and a pad all still scroll, because a popup of knobs is something you tune
    // while looking at the thing being tuned.
    let arrows = popups.open.is_none();

    // A tap moves exactly one case, on the frame it is pressed, rather than waiting out the
    // repeat's delay — and A and D move that way too, which is what makes them navigation
    // rather than a key you have to hold for a third of a second. They are not gated on
    // `arrows` the way the arrow keys are: a popup takes the arrows for its own rows but
    // leaves A and D scrolling the library, as `held_key_direction` does here. W and S are
    // deliberately not bound.
    if keys.just_pressed(KeyCode::KeyD) {
        delta += 1;
    }
    if keys.just_pressed(KeyCode::KeyA) {
        delta -= 1;
    }
    if arrows && keys.just_pressed(KeyCode::ArrowRight) {
        delta += 1;
    }
    if arrows && keys.just_pressed(KeyCode::ArrowLeft) {
        delta -= 1;
    }
    delta += held_scroll_steps(
        &mut repeat,
        held_key_direction(&keys, arrows),
        time.delta_secs(),
    );

    // The wheel scrolls the library too: up goes back through it, which is what
    // a wheel up does in every list anyone has ever used. One notch is one case, whichever
    // unit the platform reports it in — lines on the desktop, and either lines or pixels in
    // a browser, which is not the same number of either.
    for event in wheel.read() {
        // Said once per unit: a browser's wheel numbers are not the desktop's, and this line
        // is where the constants above are read rather than guessed at.
        if *unit_seen != Some(event.unit) {
            *unit_seen = Some(event.unit);
            info!(
                "wheel: unit {:?}, a delta of {} is {:.2} of a notch",
                event.unit,
                event.y,
                wheel_notches(event.unit, event.y)
            );
        }
        delta += wheel_steps(&mut carried, wheel_notches(event.unit, event.y));
    }

    // Paced, so neither the wheel nor a key held down to its ramp can move faster than one
    // case every `SCROLL_MIN_INTERVAL`. The frame's steps are collapsed to their direction:
    // one is all the pace will allow, and a second would only be the burst the cap is for.
    if delta != 0 && pace_allows(&mut pace.last, time.elapsed_secs()) {
        let step = delta.signum();
        selection.index = stepped_index(selection.index, step, shelf.count(console.0));
    }
}

/// F11 toggles borderless fullscreen.
///
/// Borderless rather than exclusive: it is instant, it does not change display
/// mode, and the window can be sized back exactly. The windowed size is
/// remembered on the way out, because leaving fullscreen otherwise leaves the
/// window the size of the monitor.
pub(crate) fn toggle_fullscreen(
    keys: Res<ButtonInput<KeyCode>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut windowed_size: Local<Option<Vec2>>,
) {
    if !keys.just_pressed(KeyCode::F11) {
        return;
    }
    let Ok(mut window) = windows.get_single_mut() else {
        return;
    };

    match window.mode {
        WindowMode::Windowed => {
            *windowed_size = Some(window.resolution.size());
            window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);
        }
        _ => {
            window.mode = WindowMode::Windowed;
            if let Some(size) = *windowed_size {
                window.resolution.set(size.x, size.y);
            }
        }
    }
}

/// Gamepad input: the d-pad and left stick scroll the library, the right stick
/// turns the selected case.
///
/// The first connected pad wins — merging two players into one coverflow has no
/// sensible meaning.
pub(crate) fn gamepad_input(
    time: Res<Time>,
    gamepads: Query<&Gamepad>,
    row: Res<ActionRow>,
    console: Res<CurrentConsole>,
    shelf: Res<Shelf>,
    mut selection: ResMut<Selection>,
    mut cover: ResMut<CoverRotation>,
    mut pushed: Local<i32>,
    mut repeat: Local<ScrollRepeat>,
    mut pace: ResMut<ScrollPace>,
) {
    // Written before the pad is looked for, so a pad that goes away mid-turn stops counting as
    // a hand on the case rather than holding it forever: see `rotate_selected_case`.
    cover.stick = false;
    let Some(pad) = gamepads.iter().next() else {
        return;
    };

    // One step per push, like the arrow keys, so a flick of the stick moves one
    // case rather than slipping past the one that was wanted. Holding it is a
    // different matter, and is handled with the d-pad below.
    let stick = stick_direction(
        pad.get(GamepadAxis::LeftStickX).unwrap_or(0.0),
        STICK_DEADZONE,
    );
    let mut step = 0;
    if stick != 0 && stick != *pushed {
        step += stick;
    }
    *pushed = stick;

    // The d-pad scrolls the library, unless the action row has the focus — then
    // left and right move between the items instead, so one control does not do
    // two things at once. The left stick always scrolls.
    let mut held = 0;
    if !row.engaged {
        if pad.just_pressed(GamepadButton::DPadRight) {
            step += 1;
        }
        if pad.just_pressed(GamepadButton::DPadLeft) {
            step -= 1;
        }
        held = match (
            pad.pressed(GamepadButton::DPadLeft),
            pad.pressed(GamepadButton::DPadRight),
        ) {
            (true, false) => -1,
            (false, true) => 1,
            _ => 0,
        };
    }
    // Either control, held, speeds up exactly as a held arrow key does — the
    // same delay and the same ramp, through the same function. A stick that has
    // not been pushed past the deadzone counts for nothing.
    let held = if held == 0 { stick } else { held };
    step += held_scroll_steps(&mut repeat, held, time.delta_secs());

    // Stepping works while the details are open too: the row is not on screen to show
    // it, but the detail view swipes from one game to the next instead. The stick and the
    // d-pad keep turning the case as well — a case that is forward is yours to handle.
    // The same pace the keys and the wheel answer to, so a flicked stick cannot cross faster
    // than a spun wheel can.
    if step != 0 && pace_allows(&mut pace.last, time.elapsed_secs()) {
        let step = step.signum();
        selection.index = stepped_index(selection.index, step, shelf.count(console.0));
    }
    // The right stick turns the case, and is a hand on it like the mouse: it banks the speed it
    // is turning at, and `rotate_selected_case` coasts from that once the stick springs back.
    // Centred asks for nothing, which is what makes it the let-go.
    let (yaw, pitch) = stick_turn(
        pad.get(GamepadAxis::RightStickX).unwrap_or(0.0),
        pad.get(GamepadAxis::RightStickY).unwrap_or(0.0),
        time.delta_secs(),
    );
    cover.stick = cover.stick_by(yaw, pitch, time.delta_secs());
}

/// A stick axis with its centre slop removed.
///
/// The leftover travel is rescaled, so the response still starts from zero:
/// without that the case would jump into motion the moment the stick left the
/// deadzone.
pub(crate) fn stick_axis(value: f32, deadzone: f32) -> f32 {
    let magnitude = value.abs();
    if magnitude <= deadzone || deadzone >= 1.0 {
        0.0
    } else {
        (magnitude - deadzone) / (1.0 - deadzone) * value.signum()
    }
}

/// How far the right stick asks the selected case to turn this frame, in
/// radians.
///
/// Y is negated so that pushing the stick up leans the case back, which is what
/// dragging up does too. Pure, so both the direction and the deadzone can be
/// tested without a gamepad to hand.
pub(crate) fn stick_turn(x: f32, y: f32, dt: f32) -> (f32, f32) {
    (
        stick_axis(x, STICK_DEADZONE) * STICK_RATE * dt,
        -stick_axis(y, STICK_DEADZONE) * STICK_RATE * dt,
    )
}

/// Which way a stick is being pushed once it is past the deadzone: -1, 0 or 1.
/// Pure, so the deadzone can be tested without a gamepad to hand.
pub(crate) fn stick_direction(value: f32, deadzone: f32) -> i32 {
    let pushed = stick_axis(value, deadzone);
    if pushed > 0.0 {
        1
    } else if pushed < 0.0 {
        -1
    } else {
        0
    }
}

/// Frame-rate independent factor for easing towards a target.
///
/// Exponential decay composes: easing by `f(rate, dt / 2)` twice lands exactly
/// where easing by `f(rate, dt)` once does, so an animation looks the same at
/// 30, 60 or 240 fps. Pure, so the property can be tested.
pub(crate) fn smoothing_factor(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

/// Pure step function for horizontal navigation: move `current` by `delta`,
/// clamped to `0..CASE_COUNT`. Kept separate from the ECS system so it can be
/// unit-tested without spinning up an App (or a GPU).
/// Q and E step through the consoles, and so do L1 and R1 on a pad.
///
/// Bevy names the shoulder buttons the way an Xbox pad's are named, so L1 and R1
/// are [`GamepadButton::LeftTrigger`] and [`GamepadButton::RightTrigger`].
///
/// A switch takes the row away and builds the next console's in its place. The
/// selection goes back to wherever that console was left — see
/// [`RememberedSelection`] — and the cover returns to the way it was.
pub(crate) fn switch_input(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    detail: Res<DetailView>,
    clicks: Query<(&PlatformPrompt, &Interaction), Changed<Interaction>>,
    mut console: ResMut<CurrentConsole>,
    mut switching: ResMut<ConsoleSwitch>,
) {
    // Nothing switches consoles behind an open detail screen: the row it describes is
    // the one on screen, and a switch would take it away underneath.
    if detail.is_open() {
        return;
    }

    // Three ways in, one table: the key, the pad's own button, and a click on the prompt
    // beside the badge that draws the other two. Back is Q and the left shoulder, forward is
    // E and the right one — and a prompt and its key are the same gesture, which is the point
    // of drawing it.
    let pad = gamepads.iter().next();
    let mut step = 0;
    for direction in PlatformStep::BOTH {
        if keys.just_pressed(direction.key())
            || pad.is_some_and(|pad| pad.just_pressed(direction.button()))
        {
            step += direction.step();
        }
    }
    // The click is edge-triggered, the way the popups' buttons are: `Interaction::Pressed`
    // stays pressed for as long as the button is held, and reading it without `Changed` would
    // walk the whole library one console per frame.
    for (prompt, interaction) in &clicks {
        if *interaction == Interaction::Pressed {
            step += prompt.0.step();
        }
    }

    // Nothing to switch to, and no switch to start.
    if step == 0 || CONSOLES.len() < 2 {
        return;
    }

    // Only the console changes here, and the move starts. The *selection* is left
    // alone until the new row is built — see `switch_console` — because the row on
    // screen is laid out around it: moving it now would slide the row that is on its
    // way out sideways as it goes, which is what switching between two consoles at
    // different places in their libraries used to look like.
    console.0 = next_console(console.0, CONSOLES.len(), step);
    switching.start();
}

/// The console `step` places along from `current`, wrapping at both ends.
///
/// Pure, so the wrap can be held by a test: the two consoles are meant to go round
/// rather than stopping at the last one.
pub(crate) fn next_console(current: usize, count: usize, step: i32) -> usize {
    (current as i32 + step).rem_euclid(count as i32) as usize
}

pub(crate) fn stepped_index(current: usize, delta: i32, count: usize) -> usize {
    let last = count.saturating_sub(1) as i32;
    (current as i32 + delta).clamp(0, last) as usize
}
