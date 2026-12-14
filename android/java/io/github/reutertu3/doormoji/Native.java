package io.github.reutertu3.doormoji;

import java.lang.ref.WeakReference;

/** The boundary to the Rust library (libdoormojistudio.so). Rust calls the static methods at the end from its threads. */
final class Native {
    static {
        System.loadLibrary("doormojistudio");
    }

    private Native() {}

    static native void init(String filesDir);

    /** The surface for the interface, or null when it is gone. */
    static native void surface(Object surface);

    /** action: 0 down, 1 up, 2 move, 3 cancel. Position in pixels. */
    static native void touch(int action, float x, float y);

    /** Insets of the system bars, the cutout and the keyboard in pixels. */
    static native void metrics(float density, int left, int top, int right, int bottom, float refresh);

    /** Returns true when the interface used the back key (it closed a panel). */
    static native boolean back();

    /** 0 offline, 1 scanning, 2 connecting, 3 pairing, 4 ready. */
    static native void bleState(int state, String peer);

    static native void bleProgress(int sent, int total);

    static native void bleError(String text);

    /** Notifications of the TX characteristic: result frames. */
    static native void bleReceived(byte[] data);

    static native void imagePicked(byte[] data);

    /** Text from the soft keyboard. */
    static native void text(String text);

    /** A KeyEvent code: delete, enter, the arrows, home, end. */
    static native void key(int code);

    /** The text and the selection (UTF-16) of the copy of the focused field after an edit of the keyboard. */
    static native void edit(String text, int start, int end, int seq);

    // Calls from Rust.

    static WeakReference<MainActivity> activity = new WeakReference<>(null);

    static void bleConnect() {
        MainActivity a = activity.get();
        if (a != null) a.runOnUiThread(a::bleConnect);
    }

    static void bleDisconnect() {
        MainActivity a = activity.get();
        if (a != null) a.runOnUiThread(a.ble::disconnect);
    }

    static void bleSend(byte[] data) {
        MainActivity a = activity.get();
        if (a != null) a.runOnUiThread(() -> a.ble.send(data));
    }

    static void pickImage() {
        MainActivity a = activity.get();
        if (a != null) a.runOnUiThread(a::pickImage);
    }

    static void imeState(String text, int start, int end, int seq, boolean restart) {
        MainActivity a = activity.get();
        if (a != null) a.runOnUiThread(() -> a.imeState(text, start, end, seq, restart));
    }

    static void keyboard(boolean show) {
        MainActivity a = activity.get();
        if (a != null) a.runOnUiThread(() -> a.keyboard(show));
    }
}
