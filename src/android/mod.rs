//! The Android part: JNI entry points of `io.github.reutertu3.doormoji.Native` and calls back to Java.
//!
//! Java only does what needs the Android framework: the activity and its surface, Bluetooth LE (`Ble.java`), the
//! file picker and the soft keyboard. All else runs here.

mod ffi;
mod render;

use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use jni::JNIEnv;
use jni::JavaVM;
use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jfloat, jint};

use crate::link::{Conn, Shared};
use crate::ui::{Action, Platform, Studio};
use ffi::Window;
use render::Msg;

struct Global {
    shared: Arc<Shared>,
    vm: JavaVM,
    class: GlobalRef,
    ui: Sender<Msg>,
}

static GLOBAL: OnceLock<Global> = OnceLock::new();

fn global() -> Option<&'static Global> {
    GLOBAL.get()
}

/// Calls a static `void` method of `Native` from any thread.
fn call_java(name: &str, sig: &str, args: &[JValue]) {
    let Some(g) = global() else { return };
    let Ok(mut env) = g.vm.attach_current_thread_permanently() else {
        return;
    };
    let class: &JClass = g.class.as_obj().into();
    if let Err(e) = env.call_static_method(class, name, sig, args) {
        log::error!("Java {name}: {e}");
        let _ = env.exception_clear();
    }
}

fn do_action(a: Action) {
    match a {
        Action::BleConnect => call_java("bleConnect", "()V", &[]),
        Action::BleDisconnect => call_java("bleDisconnect", "()V", &[]),
        Action::PickImage => call_java("pickImage", "()V", &[]),
        Action::WebConnect | Action::WebSend(_) => {}
        Action::BleSend(data) => {
            let Some(g) = global() else { return };
            let Ok(mut env) = g.vm.attach_current_thread_permanently() else {
                return;
            };
            let Ok(array) = env.byte_array_from_slice(&data) else {
                return;
            };
            let class: &JClass = g.class.as_obj().into();
            if env
                .call_static_method(class, "bleSend", "([B)V", &[JValue::Object(&array)])
                .is_err()
            {
                let _ = env.exception_clear();
            }
        }
    }
}

fn ime_state(text: &str, start: usize, end: usize, seq: i32, restart: bool) {
    let Some(g) = global() else { return };
    let Ok(mut env) = g.vm.attach_current_thread_permanently() else {
        return;
    };
    let Ok(s) = env.new_string(text) else { return };
    let class: &JClass = g.class.as_obj().into();
    let args = [
        JValue::Object(&s),
        JValue::Int(start as i32),
        JValue::Int(end as i32),
        JValue::Int(seq),
        JValue::Bool(u8::from(restart)),
    ];
    if env
        .call_static_method(class, "imeState", "(Ljava/lang/String;IIIZ)V", &args)
        .is_err()
    {
        let _ = env.exception_clear();
    }
}

fn keyboard(show: bool) {
    call_java("keyboard", "(Z)V", &[JValue::Bool(u8::from(show))]);
}

fn string(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_init(
    mut env: JNIEnv,
    class: JClass,
    files_dir: JString,
) {
    if GLOBAL.get().is_some() {
        // The activity was made again; the threads still run.
        return;
    }
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("doormoji"),
    );
    std::panic::set_hook(Box::new(|info| log::error!("panic: {info}")));
    let (Ok(vm), Ok(class)) = (env.get_java_vm(), env.new_global_ref(class)) else {
        return;
    };
    let files_dir = string(&mut env, &files_dir);
    log::info!(
        "DoorMoji Studio {} starting, files in {files_dir}",
        env!("CARGO_PKG_VERSION")
    );

    let shared = Arc::new(Shared::default());
    let (tx, rx) = channel();
    let wake = tx.clone();
    shared.set_wake(Box::new(move || {
        let _ = wake.send(Msg::Wake);
    }));
    // The emulator reaches the simulator on the computer at 10.0.2.2.
    let studio = Studio::new(
        shared.clone(),
        std::path::Path::new(&files_dir).join("settings"),
        Platform::Android,
        "10.0.2.2:7777",
    );
    let _ = std::thread::Builder::new()
        .name("interface".into())
        .spawn(move || render::run(studio, rx, do_action, keyboard, ime_state));
    let _ = GLOBAL.set(Global {
        shared,
        vm,
        class,
        ui: tx,
    });
}

fn window(env: &JNIEnv, surface: &JObject) -> Option<Window> {
    if surface.is_null() {
        return None;
    }
    // SAFETY: env and surface are valid for this JNI call; the returned window holds its own reference.
    let w = unsafe { ffi::ANativeWindow_fromSurface(env.get_raw(), surface.as_raw()) };
    (!w.is_null()).then(|| Window(w))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_surface(env: JNIEnv, _: JClass, surface: JObject) {
    if let Some(g) = global() {
        let w = window(&env, &surface);
        let gone = w.is_none();
        let (ack, done) = channel();
        let _ = g.ui.send(Msg::Surface(w, Some(ack)));
        if gone {
            // Java destroys the surface after this returns: wait until EGL has let it go.
            let _ = done.recv_timeout(Duration::from_millis(500));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_touch(
    _: JNIEnv,
    _: JClass,
    action: jint,
    x: jfloat,
    y: jfloat,
) {
    if let Some(g) = global() {
        let _ = g.ui.send(Msg::Touch(action, x, y));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_metrics(
    _: JNIEnv,
    _: JClass,
    density: jfloat,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
    refresh: jfloat,
) {
    if let Some(g) = global() {
        let insets = [left as f32, top as f32, right as f32, bottom as f32];
        let _ = g.ui.send(Msg::Metrics {
            density,
            insets,
            refresh,
        });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_back(_: JNIEnv, _: JClass) -> jboolean {
    let Some(g) = global() else { return 0 };
    let (tx, rx) = channel();
    let _ = g.ui.send(Msg::Back(tx));
    jboolean::from(rx.recv_timeout(Duration::from_millis(300)).unwrap_or(false))
}

/// The state of the Bluetooth link: 0 offline, 1 scanning, 2 connecting, 3 pairing, 4 ready.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_bleState(
    mut env: JNIEnv,
    _: JClass,
    state: jint,
    peer: JString,
) {
    let peer = string(&mut env, &peer);
    let conn = match state {
        1 => Conn::Scanning,
        2 => Conn::Connecting,
        3 => Conn::Pairing,
        4 => Conn::Ready,
        _ => Conn::Offline,
    };
    log::info!("Bluetooth: {conn:?} {peer}");
    if let Some(g) = global() {
        g.shared.set_conn(conn, &peer);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_bleProgress(
    _: JNIEnv,
    _: JClass,
    sent: jint,
    total: jint,
) {
    if let Some(g) = global() {
        g.shared.progress(sent.max(0) as usize, total.max(0) as usize);
    }
}

/// A message for the user from the Java side (Bluetooth off, no permission).
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_bleError(mut env: JNIEnv, _: JClass, text: JString) {
    // Ble.java gives English, the key of the translation. A code in parentheses goes to the end.
    let text = string(&mut env, &text);
    let text = match (text.find(" ("), text.find(')')) {
        (Some(i), Some(j)) if j > i => {
            let key = format!("{}{}", &text[..i], &text[j + 1..]);
            format!("{} {}", crate::i18n::tr(&key), &text[i + 1..=j])
        }
        _ => crate::i18n::tr(&text).to_string(),
    };
    if let Some(g) = global() {
        g.shared.update(|s| {
            s.sending = None;
            s.message = Some((false, text));
        });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_bleReceived(env: JNIEnv, _: JClass, data: JByteArray) {
    let bytes = env.convert_byte_array(&data).unwrap_or_default();
    if let Some(g) = global() {
        g.shared.received(&bytes);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_imagePicked(env: JNIEnv, _: JClass, data: JByteArray) {
    let bytes = env.convert_byte_array(&data).unwrap_or_default();
    if let Some(g) = global() {
        let _ = g.ui.send(Msg::Image(bytes));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_text(mut env: JNIEnv, _: JClass, text: JString) {
    let text = string(&mut env, &text);
    if let Some(g) = global() {
        let _ = g.ui.send(Msg::Text(text));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_edit(
    mut env: JNIEnv,
    _: JClass,
    text: JString,
    start: jint,
    end: jint,
    seq: jint,
) {
    let text = string(&mut env, &text);
    if let Some(g) = global() {
        let _ =
            g.ui.send(Msg::Edit(text, start.max(0) as usize, end.max(0) as usize, seq));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_reutertu3_doormoji_Native_key(_: JNIEnv, _: JClass, code: jint) {
    if let Some(g) = global() {
        let _ = g.ui.send(Msg::Key(code));
    }
}
