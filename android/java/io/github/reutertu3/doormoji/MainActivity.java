package io.github.reutertu3.doormoji;

import android.Manifest;
import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.os.Build;
import android.os.Bundle;
import android.text.InputType;
import android.view.Display;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.Window;
import android.view.WindowInsets;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.Toast;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;

/**
 * The only activity: one surface that Rust draws the interface on with EGL. Java does only what needs the framework:
 * Bluetooth (Ble), the permissions, the image picker and the soft keyboard.
 */
public final class MainActivity extends Activity {
    private static final int PICK_IMAGE = 1;
    private static final int PERMISSIONS = 2;
    /** Larger files are not images for a 800 x 480 display. */
    private static final int MAX_FILE = 32 * 1024 * 1024;

    Ble ble;
    private Screen screen;

    /** The surface; it is also the text editor for the soft keyboard. */
    private static final class Screen extends SurfaceView {
        Screen(Context c) {
            super(c);
            setFocusable(true);
            setFocusableInTouchMode(true);
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return true;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo info) {
            info.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE;
            info.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN;
            return new BaseInputConnection(this, false) {
                @Override
                public boolean commitText(CharSequence text, int cursor) {
                    String s = text.toString();
                    if (s.equals("\n")) {
                        Native.key(KeyEvent.KEYCODE_ENTER);
                    } else if (!s.isEmpty()) {
                        Native.text(s);
                    }
                    return true;
                }

                @Override
                public boolean deleteSurroundingText(int before, int after) {
                    for (int i = 0; i < before; i++) Native.key(KeyEvent.KEYCODE_DEL);
                    return true;
                }

                @Override
                public boolean sendKeyEvent(KeyEvent e) {
                    return MainActivity.key(e);
                }
            };
        }
    }

    static boolean key(KeyEvent e) {
        if (e.getAction() != KeyEvent.ACTION_DOWN) return true;
        int code = e.getKeyCode();
        if (code == KeyEvent.KEYCODE_DEL || code == KeyEvent.KEYCODE_ENTER) {
            Native.key(code);
            return true;
        }
        int c = e.getUnicodeChar();
        if (c != 0) {
            Native.text(new String(Character.toChars(c)));
            return true;
        }
        return false;
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        Window window = getWindow();
        // The app draws below the system bars and the keyboard; the insets go to the interface (sendMetrics).
        if (Build.VERSION.SDK_INT >= 30) window.setDecorFitsSystemWindows(false);
        window.setStatusBarColor(Color.TRANSPARENT);
        window.setNavigationBarColor(Color.TRANSPARENT);

        Native.init(getFilesDir().getAbsolutePath());
        Native.activity = new java.lang.ref.WeakReference<>(this);
        ble = new Ble(getApplicationContext());

        screen = new Screen(this);
        screen.getHolder().addCallback(new SurfaceHolder.Callback() {
            @Override public void surfaceCreated(SurfaceHolder h) { Native.surface(h.getSurface()); }
            @Override public void surfaceChanged(SurfaceHolder h, int f, int w, int ht) { sendMetrics(); }
            @Override public void surfaceDestroyed(SurfaceHolder h) { Native.surface(null); }
        });
        screen.setOnTouchListener((v, e) -> {
            int action;
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN: action = 0; break;
                case MotionEvent.ACTION_UP: action = 1; break;
                case MotionEvent.ACTION_MOVE: action = 2; break;
                case MotionEvent.ACTION_CANCEL: action = 3; break;
                default: return true;
            }
            Native.touch(action, e.getX(0), e.getY(0));
            return true;
        });
        screen.setOnKeyListener((v, code, e) -> code != KeyEvent.KEYCODE_BACK && key(e));
        screen.setOnApplyWindowInsetsListener((v, insets) -> {
            sendMetrics(insets);
            return insets;
        });
        setContentView(screen);
        screen.requestFocus();
    }

    @Override
    protected void onResume() {
        super.onResume();
        Native.activity = new java.lang.ref.WeakReference<>(this);
    }

    @Override
    protected void onDestroy() {
        if (isFinishing()) ble.disconnect();
        super.onDestroy();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (!Native.back()) super.onBackPressed();
    }

    @SuppressWarnings("deprecation")
    private Display display() {
        return Build.VERSION.SDK_INT >= 30 ? getDisplay() : getWindowManager().getDefaultDisplay();
    }

    private void sendMetrics() {
        WindowInsets insets = screen.getRootWindowInsets();
        if (insets != null) sendMetrics(insets);
    }

    /** The interface keeps out of the system bars, the cutout and the keyboard. */
    @SuppressWarnings("deprecation")
    private void sendMetrics(WindowInsets insets) {
        int l, t, r, b;
        if (Build.VERSION.SDK_INT >= 30) {
            android.graphics.Insets i = insets.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            l = i.left; t = i.top; r = i.right; b = i.bottom;
        } else {
            l = insets.getSystemWindowInsetLeft(); t = insets.getSystemWindowInsetTop();
            r = insets.getSystemWindowInsetRight(); b = insets.getSystemWindowInsetBottom();
        }
        Native.metrics(getResources().getDisplayMetrics().density, l, t, r, b, display().getRefreshRate());
    }

    void keyboard(boolean show) {
        InputMethodManager imm = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
        if (imm == null) return;
        if (show) {
            screen.requestFocus();
            imm.restartInput(screen);
            imm.showSoftInput(screen, 0);
        } else {
            imm.hideSoftInputFromWindow(screen.getWindowToken(), 0);
        }
    }

    // Bluetooth: Android 12 and later have their own permissions; before, a scan needs the location.

    private String[] blePermissions() {
        if (Build.VERSION.SDK_INT >= 31) {
            return new String[] {Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT};
        }
        return new String[] {Manifest.permission.ACCESS_FINE_LOCATION};
    }

    void bleConnect() {
        for (String p : blePermissions()) {
            if (checkSelfPermission(p) != PackageManager.PERMISSION_GRANTED) {
                requestPermissions(blePermissions(), PERMISSIONS);
                return;
            }
        }
        ble.connect();
    }

    @Override
    public void onRequestPermissionsResult(int request, String[] permissions, int[] results) {
        if (request != PERMISSIONS) return;
        for (int r : results) {
            if (r != PackageManager.PERMISSION_GRANTED) {
                Native.bleError("DoorMoji Studio needs the Bluetooth permission to find the display.");
                return;
            }
        }
        ble.connect();
    }

    // Image picker.

    void pickImage() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType("image/*");
        try {
            startActivityForResult(i, PICK_IMAGE);
        } catch (Exception e) {
            toast("No file picker on this device.");
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PICK_IMAGE || result != RESULT_OK || data == null || data.getData() == null) return;
        new Thread(() -> {
            try (InputStream in = getContentResolver().openInputStream(data.getData())) {
                if (in == null) return;
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                byte[] buf = new byte[1 << 16];
                int n;
                while ((n = in.read(buf)) > 0) {
                    out.write(buf, 0, n);
                    if (out.size() > MAX_FILE) {
                        runOnUiThread(() -> toast("The file is too large."));
                        return;
                    }
                }
                Native.imagePicked(out.toByteArray());
            } catch (Exception e) {
                runOnUiThread(() -> toast("The file cannot be read: " + e.getMessage()));
            }
        }, "read-image").start();
    }

    private void toast(String text) {
        Toast.makeText(this, text, Toast.LENGTH_LONG).show();
    }
}
