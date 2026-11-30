package com.abgieravraha.rustcoverflow;

import android.app.NativeActivity;
import android.hardware.input.InputManager;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;

/**
 * The app's Android entry point: the platform's own {@link NativeActivity}, with a
 * scan of the connected controllers on the way past.
 *
 * <p>Subclassing rather than using {@code android.app.NativeActivity} directly costs
 * nothing: the native glue runs exactly as it did — {@code android.app.lib_name}
 * still names the library, so {@code ANativeActivity_onCreate} is still what the
 * system looks up, and winit still gets its input queue untouched.
 *
 * <p><b>What this class is actually for, and what it is not.</b> The plan was that
 * the framework's own callbacks would be the route to the pad — the Java side sees a
 * controller's {@code KeyEvent}s and its {@code MotionEvent}s, and the NDK input
 * queue they also reach is one winit owns. On a {@code NativeActivity} it does not
 * work out that way: the native glue attaches the input queue and reads it itself,
 * so the events never reach this side of the activity at all. Injecting the BACK key
 * into this app on a Retroid Pocket 4 Pro leaves it running — {@code
 * dispatchKeyEvent} and {@code onKeyDown} are simply never called, and neither is
 * {@code onGenericMotionEvent}.
 *
 * <p>So the buttons come in through winit's key events instead — see {@code pad_key}
 * in {@code src/pad.rs} — and the callbacks below are kept because they are harmless
 * and cost nothing, and the day a device or a glue version behaves differently they
 * will start working rather than start being missed.
 *
 * <p>What this class <em>is</em> relied on for is the pad's identity: {@code
 * onCreate} runs, and the scan below is what tells Rust the pad's name and its
 * vendor and product ids, which is what the prompt artwork is chosen from. Nothing
 * is decided here — the axis numbers and key codes are Android's own and are passed
 * through as they are, so that the tables that turn them into Bevy's buttons and
 * sticks stay in Rust, where they can be tested without a phone.
 *
 * <p>It has one job that has nothing to do with input: {@code hideSystemBars} keeps
 * the navigation bar off the interface, and lets a swipe from the bottom edge bring
 * it back for a moment. The theme hides the status bar and cannot hide that one —
 * it is the window's business rather than the theme's.
 */
public class MainActivity extends NativeActivity {
    /** The tag the app's own lines land under, in logcat and in Rust alike. */
    private static final String TAG = "rust-coverflow";

    /** Whether the one-off motion log has been written. */
    private boolean loggedMotion = false;

    /** A controller appeared. Its ids are for the prompt family; see {@code classify_pad}. */
    private static native void nativeDeviceAdded(
            int deviceId, int vendorId, int productId, String name);

    /** A controller went away. */
    private static native void nativeDeviceRemoved(int deviceId);

    /** One axis of one controller moved. `axis` is Android's own `AXIS_*`. */
    private static native void nativeAxis(int deviceId, int axis, float value);

    /** One button of one controller changed. `keyCode` is Android's own `KEYCODE_*`. */
    private static native void nativeButton(int deviceId, int keyCode, boolean pressed);

    /**
     * The axes worth reading off a controller.
     *
     * <p>The two sticks, the d-pad as a hat, and the analog triggers. Android
     * names the sticks by position rather than by side — {@code X}/{@code Y} are
     * the left, {@code Z}/{@code RZ} the right — and a pad that reports its d-pad
     * as buttons rather than as a hat simply never sets the hat axes, which reads
     * as centred and costs nothing. {@code RX}/{@code RY} are here for pads that
     * put the right stick there instead of on {@code Z}/{@code RZ}.
     */
    private static final int[] AXES = {
        MotionEvent.AXIS_X,
        MotionEvent.AXIS_Y,
        MotionEvent.AXIS_Z,
        MotionEvent.AXIS_RZ,
        MotionEvent.AXIS_RX,
        MotionEvent.AXIS_RY,
        MotionEvent.AXIS_HAT_X,
        MotionEvent.AXIS_HAT_Y,
        MotionEvent.AXIS_LTRIGGER,
        MotionEvent.AXIS_RTRIGGER,
    };

    /**
     * Told when a controller is plugged in, unplugged or changes.
     *
     * <p>Not an `Activity` callback, which is worth knowing: there is no
     * `onInputDeviceAdded` to override on a `NativeActivity`, and this listener has
     * to be registered instead. A null handler means the callbacks arrive on the
     * main thread — the same one the input callbacks below arrive on, so nothing
     * about the handover to Rust changes.
     */
    private final InputManager.InputDeviceListener deviceListener =
            new InputManager.InputDeviceListener() {
                @Override
                public void onInputDeviceAdded(int deviceId) {
                    reportIfPad(deviceId);
                }

                @Override
                public void onInputDeviceRemoved(int deviceId) {
                    nativeDeviceRemoved(deviceId);
                }

                @Override
                public void onInputDeviceChanged(int deviceId) {
                    reportIfPad(deviceId);
                }
            };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        // The load-bearing line of the class, and it looks redundant.
        //
        // `NativeActivity` has already loaded this library by the time this runs —
        // but it does it from native code, and a library opened that way is not
        // registered with the class loader. Everything JNI looks up by name goes
        // through that registration: `JNI_OnLoad` is never called, and a native
        // method on this class is never found, however plainly its symbol is
        // exported. (There is a note on this in `pad.rs`, next to `JNI_OnLoad`:
        // the symbol was verified present in the APK's `.dynsym`, on the device,
        // while the runtime insisted it had no implementation.)
        //
        // This call is cheap and idempotent — the library is already mapped, so it
        // only takes another reference — and it is what puts it where the runtime
        // looks.
        System.loadLibrary("rust_coverflow");

        // The theme takes the status bar away; the navigation bar is this class's job,
        // and it is the one strip of Android that is still over the interface.
        hideSystemBars();

        // A handheld's controls are built in, so they are already connected by the
        // time the app starts and no `onInputDeviceAdded` ever fires for them.
        for (int id : InputDevice.getDeviceIds()) {
            reportIfPad(id);
        }

        InputManager inputManager = getSystemService(InputManager.class);
        if (inputManager != null) {
            inputManager.registerInputDeviceListener(deviceListener, null);
        }
    }

    /**
     * Take the system bars away, and let a swipe bring them back for a moment.
     *
     * <p>The theme hides the status bar but not the navigation bar, and on a handheld
     * that bar is a strip of buttons across the bottom of a landscape screen, drawn over
     * the interface. {@code BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE} is what makes it a
     * thing that comes back when the bottom edge is dragged up and goes away again a
     * moment later, rather than one that stays until something else hides it.
     *
     * <p>Called more than once on purpose. The bars return on their own after a swipe —
     * that is the "transient" — and again whenever the window loses and regains focus, so
     * hiding them is something to redo rather than something to set once. Before API 30
     * the same behaviour is spelled {@code SYSTEM_UI_FLAG_IMMERSIVE_STICKY}, which is the
     * flag whose whole documented meaning is "transient bars, by swipe".
     */
    @SuppressWarnings("deprecation")
    private void hideSystemBars() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            WindowInsetsController controller = getWindow().getInsetsController();
            if (controller != null) {
                controller.hide(WindowInsets.Type.systemBars());
                controller.setSystemBarsBehavior(
                        WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            }
        } else {
            getWindow()
                    .getDecorView()
                    .setSystemUiVisibility(
                            View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                                    | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                                    | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                                    | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                                    | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        hideSystemBars();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        // Coming back from a swipe, from the app switcher or from a screen lock: the bars
        // are visible again by then, and this is the point at which they can be told to
        // go. `super` first, so the native glue sees the focus change it is waiting for.
        if (hasFocus) {
            hideSystemBars();
        }
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        // Logged here rather than in `onKeyDown` because this is the first thing the
        // framework calls with a key. The difference between "the activity never saw
        // it" and "it saw it and decided not to forward it" is the whole diagnosis,
        // and there is no other way to tell them apart from a log.
        if (isPadKey(event.getKeyCode())) {
            Log.i(
                    TAG,
                    "dispatchKeyEvent "
                            + event.getKeyCode()
                            + " action="
                            + event.getAction()
                            + " device="
                            + describe(event.getDevice()));
        }
        return super.dispatchKeyEvent(event);
    }

    @Override
    public boolean dispatchGenericMotionEvent(MotionEvent event) {
        // Once only: a stick sends dozens of these a second and the first is the
        // interesting one. What it is for is confirming that controller motion
        // reaches the activity at all.
        if (!loggedMotion && isPadSource(event.getSource())) {
            loggedMotion = true;
            Log.i(
                    TAG,
                    "dispatchGenericMotionEvent source=0x"
                            + Integer.toHexString(event.getSource())
                            + " device="
                            + describe(event.getDevice()));
        }
        return super.dispatchGenericMotionEvent(event);
    }

    @Override
    public boolean onGenericMotionEvent(MotionEvent event) {
        // Gated on the event's own source rather than on the device, which is the
        // more dependable of the two: a `MotionEvent` always carries its source, and
        // `getDevice()` can be null for an event that was synthesised — by `adb
        // shell input`, for one, which is how this is tested without a controller in
        // hand.
        if (isPadSource(event.getSource())) {
            InputDevice device = event.getDevice();
            int id = device == null ? 0 : device.getId();
            for (int axis : AXES) {
                // Read every axis the pad has, zeros included: a stick returning to
                // the middle is a reading too, and skipping it would leave the app
                // holding the last value it was given.
                if (device != null && device.getMotionRange(axis) == null) {
                    continue;
                }
                nativeAxis(id, axis, event.getAxisValue(axis));
            }
        }
        // `super` and not `true`: the native glue keeps the events it has always
        // had, and this is a second reading of them rather than a replacement.
        return super.onGenericMotionEvent(event);
    }

    @Override
    public boolean onKeyDown(int keyCode, KeyEvent event) {
        forwardKey(keyCode, event, true);
        return super.onKeyDown(keyCode, event);
    }

    @Override
    public boolean onKeyUp(int keyCode, KeyEvent event) {
        forwardKey(keyCode, event, false);
        return super.onKeyUp(keyCode, event);
    }

    /**
     * Hand a key to Rust, if it is one a pad sends.
     *
     * <p>Gated on the key code alone, and not on the device. A controller can report
     * itself in more than one way — this handheld's own does, as a gamepad and a
     * keyboard and a d-pad all at once — and a key code is unambiguous in a way a
     * device is not. The d-pad's four codes are deliberately *not* included: the
     * system reports a d-pad press as those whether the pad under it calls it a set
     * of buttons or a hat, the app already reads them through its keyboard path, and
     * forwarding them here as well would count every press twice.
     */
    private static void forwardKey(int keyCode, KeyEvent event, boolean pressed) {
        if (isPadKey(keyCode)) {
            InputDevice device = event.getDevice();
            nativeButton(device == null ? 0 : device.getId(), keyCode, pressed);
        }
    }

    /** Whether a device is a controller, by the classes the system files it under. */
    private static boolean isPad(InputDevice device) {
        if (device == null) {
            return false;
        }
        return isPadSource(device.getSources());
    }

    /** Whether an event came from a controller, by the classes it is filed under. */
    private static boolean isPadSource(int source) {
        return (source & InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD
                || (source & InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK;
    }

    /**
     * Whether a key code is one a pad's buttons send.
     *
     * <p>Android's own numbers, laid out in two runs: the face buttons, shoulders,
     * triggers, stick clicks, start, select and mode. The d-pad is deliberately not
     * here — see {@link #forwardKey} — and neither is anything else, since every
     * phone sends keys for a dozen other reasons.
     */
    private static boolean isPadKey(int keyCode) {
        return keyCode >= KeyEvent.KEYCODE_BUTTON_A && keyCode <= KeyEvent.KEYCODE_BUTTON_MODE;
    }

    /** A device for a log line, without the risk of a null one. */
    private static String describe(InputDevice device) {
        if (device == null) {
            return "null";
        }
        return device.getName() + "/0x" + Integer.toHexString(device.getSources());
    }

    private static void reportIfPad(int deviceId) {
        InputDevice device = InputDevice.getDevice(deviceId);
        if (isPad(device)) {
            nativeDeviceAdded(
                    device.getId(), device.getVendorId(), device.getProductId(), device.getName());
        }
    }
}
