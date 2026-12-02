# Android

```bash
scripts/package-android.sh                              # -> dist/rust-coverflow.apk
scripts/package-android.sh --debug                       # debuggable, signed with the debug key
scripts/package-android.sh --run                         # build, install on the attached device, launch it
scripts/package-android.sh --abi x86_64-linux-android     # just one ABI, e.g. for an emulator image
```

It builds two ABIs — 64-bit ARM and 32-bit ARM — and one APK carries both: Gradle packs every
`jniLibs/<abi>/` folder it finds and the project sets no `abiFilters`, so a phone of either kind
installs the same file. A device that is 64-bit only, which is most of them from Android 10 on,
ignores the 32-bit library rather than rejecting the APK.

What the second ABI costs is size: 58 MB of APK becomes 76 MB, the 32-bit library and its C++
runtime being 17 MB of that compressed. It is also a second copy of Bevy to compile the first
time, which is where the `--abi` flag earns its keep on the build side: it builds exactly the
targets named, so a one-architecture build is still one architecture.

An SDK and an NDK are all that is needed first, with `ANDROID_HOME` pointing at the SDK. The
script finds them and a JDK new enough for Gradle, points the Rust build at the NDK's
compiler for each target, and adds the Rust targets themselves.

## Two tools make it

Cargo builds the shared library, because it is Rust. Gradle — from the project in
`android/` — writes the manifest, compiles the one Java class, packs the artwork into the
APK's own `assets/` and signs the result.

Gradle is here for exactly one reason, and it is a good one: the app ships a Java class on
the activity, shipping Java means a dex, and no amount of Cargo will make one. The class is
`android/app/src/main/java/.../MainActivity.java`, it is the whole of the Java in this
project, and [the controller](#the-controller) is what it is for.

## Why the library is built from an example

It builds `--example rust_coverflow` — and that is not a demo. Android runs an app's native
code out of a shared library rather than an executable, so the crate has to be a `cdylib`
for an APK to exist at all; a `cdylib` declared as an *example* is one Cargo builds only
when it is asked for, which leaves `cargo run`, `cargo test-host` and the wasm build exactly
as they were. The example is the same `src/main.rs` as the binary, and the `#[bevy_main]` on
its `main` is what makes Android reach it through `android_main`.

## NativeActivity, not GameActivity

The one place Android needs Bevy built differently is that entry point. Bevy 0.15 hands the
app to the GameActivity SDK by default, which would mean subclassing
`com.google.androidgamesdk.GameActivity` and shipping that SDK for a Java class this app has
no use for, so `Cargo.toml` turns that default off and uses the platform's own
`NativeActivity` glue instead — which is the class `MainActivity` extends. Without it the
app installs, launches, and dies on `ANativeActivity_onCreate not found`; there is a note on
the feature list that does it, and why.

## The artwork

The artwork rides inside the APK's own `assets/`, which is where Bevy's Android asset reader
looks — there is no directory beside the binary for the probe in `cli.rs` to find, and the
warning it would otherwise print about one is suppressed there for that reason. The
`wrap.uv` sidecars are the one thing that cannot be read, being read with `std::fs` before
the app starts, which leaves every sleeve on its fallback panel split; that costs nothing
today, because all twenty-four are cut at the same even thirds and `WrapUv::FALLBACK` is
that same split to three decimal places, but a sleeve cut any other way would show it.

## The interface on a phone

Two things have to be told about the device rather than left to it.

**The scale.** A phone has no DPI setting, only a density, and Bevy reads it the same way.
This handheld is 1334×750 at 320 dpi, which is a scale factor of 2.0 — and every number the
interface is written in, a font size or an icon or a margin, then covers *two* of the pixels
it covers in a 1280×720 desktop window. The whole interface came out at twice the size,
which is exactly what it looked like. `main.rs` pins the factor to 1 on Android, so a
logical pixel is a physical one and the phone draws what a desktop window of the same pixel
size draws. `ANDROID_UI_SCALE` there is the whole of the knob, should a denser panel want
its type back.

**The system bars.** The theme hides the status bar; the navigation bar is the window's
rather than the theme's, and on a handheld it is a strip of buttons across the bottom of a
landscape screen, over the interface. `MainActivity.hideSystemBars` takes it away with
`BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE` — a drag up from the bottom edge brings it back for a
moment, and it goes again — and below API 30 with `SYSTEM_UI_FLAG_IMMERSIVE_STICKY`, which
is the flag whose whole meaning is that same behaviour. It is re-applied whenever the window
regains focus, because the bars have come back by then.

## The controller

Gamepads work, and how they work is worth knowing, because the obvious route is a dead end.
Bevy reads pads through `gilrs`, which has no Android backend — the app still logs `Failed
to start Gilrs` at startup, and that line is expected, as is `pad.rs` being what fills the
gap.

### winit as it ships cannot be the route

A pad's buttons reach winit as key events with no name, its axes are never reported at all —
it forwards a motion event only as a *touch*, and a touch is a position, not a pair of axes
— and it is not going to grow this. `DeviceEvent::Motion` was deliberately removed as
"outside Winit's scope", and the PR that would have re-added it for Android was closed
unmerged by its own author, who wrote that the axes belong in "a dedicated Android/gamepad
input layer".

The NDK input queue those events also reach is no help either: winit owns it and its event
loop is *woken* by it, so reading it per frame races winit and loses — one event in six,
measured — and holding it stops winit's loop altogether, at which point the app freezes and
Android kills it for not answering (`Waited 5003ms for MotionEvent`).

So the app reads that queue the way winit does, and patches the two crates that throw the
readings away. What follows is what each part of it turned out to be.

### The activity's callbacks are never called

The layer is the one Android documents, with one correction that took a device to find.
`MainActivity.java` subclasses the platform's `NativeActivity` and overrides
`onGenericMotionEvent`, `onKeyDown`/`onKeyUp` and `dispatchKeyEvent` — and on a
`NativeActivity` **none of them are ever called**. The native glue attaches the input queue
and reads it itself; the Java side of the activity is bypassed entirely. Injecting the BACK
key into the app leaves it running, which is how that was finally established, after the
symbols had been checked, the packagings compared and the installed APK pulled off the phone
and read.

### The buttons come through winit's keys

What does arrive is winit's key events, because winit is the thing reading that queue. Every
pad button turns up as an `Unidentified` carrying Android's own number, and a d-pad made of
switches as the arrow key winit's table makes of `KEYCODE_DPAD_*`. That is the path the face
buttons, both shoulders, the triggers, start, select and the stick clicks come by, and —
once the arrows are recognised as the d-pad and taken back off the keyboard, so one press
does not scroll two cases — such a d-pad too.

`MainActivity` is still worth having: `onCreate` runs, and its scan of the connected input
devices is what tells Rust the pad's name and its vendor and product ids, which is what the
prompt artwork is chosen from. Its input callbacks are kept because they are harmless, and
the day a glue version behaves differently they will start working rather than start being
missed.

### The sticks needed winit patched

A stick is a `MotionEvent` axis, and winit's Android backend had never reported one: it
forwarded motion only along its touch path, where a stick becomes a *position* and the
readings are lost. `DeviceEvent::Motion` already existed in winit for exactly this — it had
simply never been emitted on Android — so `vendor/winit` emits it, and `vendor/bevy_winit`
carries it up as `AndroidGamepadAxisChanged` for `pad.rs` to map. Both are the crates as
published with one documented change each, wired in by `[patch.crates-io]`, so an upgrade is
a re-vendor and the same two edits.

### The d-pad has a second shape

The Retroid Pocket 4 Pro uses it. Its d-pad is a hat — `ABS_HAT0X`/`ABS_HAT0Y`, two axes
reading -1, 0 or 1 — and although its key layout declares a `KEYCODE_DPAD_*` run, the
hardware never sends one. A d-pad read only as keys therefore does nothing on it whatsoever,
which is what this did: `getevent -lp` shows the hat, `input keyevent 22` still scrolled the
row, and nothing on the pad moved it. So the hat is read as the four buttons it is. Its
readings are absolute positions rather than steps, so only a *change* of one is a press —
otherwise holding a direction for a second would be a few hundred. A pad may report both
shapes, and then the two agree: the same button pressed twice in one frame is one
`just_pressed` downstream.

An arrow key on a Bluetooth keyboard also reads as the d-pad, since Android gives no way to
tell the two apart.

### What the log says

Every button is logged the first time it is pressed, every stick axis the first time it
reads, and every d-pad change as it happens — so a pad that does nothing can be told apart
from a pad that is not there:

```bash
adb logcat -d | grep -E 'src/pad.rs|pad:'
```

```
pad: 'Retroid Pocket Controller' arrived (vendor Some(8226), product Some(12289))
pad: axis 0 reads 0.000 -> LeftStickX
pad: hat axis 16 -> DPadUp
pad: South pressed
```

---

[← Back to the README](../README.md)