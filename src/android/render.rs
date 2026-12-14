//! The interface thread: egui on an EGL surface (from OxideFPV).
//!
//! It draws only when something changed (touch, link state, an animation): with a still picture of the interface
//! the GPU does no work for it. The EGL context and the egui textures stay when the surface goes away (app in the
//! background) and are used again with the next surface.

use std::ffi::{CStr, c_void};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use egui::{Event, PointerButton, Pos2, RawInput, Rect, ViewportId, vec2};

use super::ffi::*;
use crate::ui::{Action, Studio};

pub enum Msg {
    /// A new overlay surface, or none. The sender gets a message when EGL no longer uses the surface before.
    Surface(Option<Window>, Option<std::sync::mpsc::Sender<()>>),
    /// Android MotionEvent action (0 down, 1 up, 2 move, 3 cancel) and position in pixels.
    Touch(i32, f32, f32),
    /// Display density, the insets of the system bars and the cutout in pixels, and the refresh rate in Hz.
    Metrics {
        density: f32,
        insets: [f32; 4],
        refresh: f32,
    },
    Back(std::sync::mpsc::Sender<bool>),
    Wake,
    /// An image file from the picker.
    Image(Vec<u8>),
    /// Text from the soft keyboard.
    Text(String),
    /// A key of the soft keyboard: Android KeyEvent code.
    Key(i32),
    /// The copy of the focused field in Java after an edit of the keyboard: text, selection (UTF-16), edit number.
    Edit(String, usize, usize, i32),
}

/// A UTF-16 offset in `text` as a char index.
fn char_index(text: &str, utf16: usize) -> usize {
    let mut n = 0;
    text.chars()
        .take_while(|c| {
            n += c.len_utf16();
            n <= utf16
        })
        .count()
}

fn utf16_index(text: &str, chars: usize) -> usize {
    text.chars().take(chars).map(char::len_utf16).sum()
}

/// Link progress can arrive often; the interface draws at 30 Hz at most for it. Touch input and the animations of
/// egui (scrolling, fades) draw at the refresh rate of the display: vsync paces them.
const MIN_FRAME: Duration = Duration::from_millis(33);

struct Gl {
    display: EGLDisplay,
    config: EGLConfig,
    context: EGLContext,
    surface: EGLSurface,
    window: Option<Window>,
    painter: egui_glow::Painter,
}

pub fn run(
    mut studio: Studio,
    rx: Receiver<Msg>,
    actions: impl Fn(Action),
    keyboard: impl Fn(bool),
    ime: impl Fn(&str, usize, usize, i32, bool),
) {
    // The last edit of the keyboard that the interface has, and the field state that Java has.
    let mut ime_seq = 0;
    let mut ime_sent: Option<crate::ui::theme::Ime> = None;
    let ctx = egui::Context::default();
    let mut keyboard_shown = false;
    let mut gl: Option<Gl> = None;
    let mut window: Option<Window> = None;
    let mut events = Vec::new();
    let (mut density, mut insets, mut refresh) = (2.0f32, [0.0f32; 4], 60.0f32);
    // The repaint that egui asks for (animation), and a repaint for link values that waits for MIN_FRAME.
    let mut next: Option<Instant> = Some(Instant::now());
    let mut wake_at: Option<Instant> = None;
    let mut last_paint = Instant::now() - MIN_FRAME;
    let start = Instant::now();
    let mut touching = false;

    loop {
        let due = match (next, wake_at) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let timeout = due.map_or(Duration::from_secs(3600), |t| {
            t.saturating_duration_since(Instant::now())
        });
        let first = match rx.recv_timeout(timeout) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut input = first.is_none();
        let mut woke = false;
        let ppp = density;
        for msg in first.into_iter().chain(std::iter::from_fn(|| rx.try_recv().ok())) {
            match msg {
                Msg::Surface(w, ack) => {
                    if let Some(g) = &mut gl {
                        g.detach();
                    }
                    window = w;
                    if let Some(ack) = ack {
                        let _ = ack.send(());
                    }
                    input = true;
                }
                Msg::Touch(action, x, y) => {
                    let pos = Pos2::new(x / ppp, y / ppp);
                    let button = |pressed| Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    };
                    // The touch event tells egui that this is a touch screen: scroll areas then scroll by drag.
                    let phase = match action {
                        0 => Some(egui::TouchPhase::Start),
                        2 if touching => Some(egui::TouchPhase::Move),
                        1 => Some(egui::TouchPhase::End),
                        3 => Some(egui::TouchPhase::Cancel),
                        _ => None,
                    };
                    if let Some(phase) = phase {
                        events.push(Event::Touch {
                            device_id: egui::TouchDeviceId(0),
                            id: egui::TouchId(0),
                            phase,
                            pos,
                            force: None,
                        });
                    }
                    match action {
                        0 => {
                            touching = true;
                            events.extend([Event::PointerMoved(pos), button(true)]);
                        }
                        2 if touching => events.push(Event::PointerMoved(pos)),
                        1 | 3 => {
                            touching = false;
                            events.extend([Event::PointerMoved(pos), button(false), Event::PointerGone]);
                        }
                        _ => {}
                    }
                    input = true;
                }
                Msg::Metrics {
                    density: d,
                    insets: i,
                    refresh: r,
                } => {
                    (density, insets) = (d, i);
                    if r > 1.0 {
                        refresh = r;
                    }
                    input = true;
                }
                Msg::Back(reply) => {
                    let _ = reply.send(studio.back());
                    input = true;
                }
                Msg::Wake => woke = true,
                Msg::Image(bytes) => {
                    studio.image_bytes(bytes);
                    input = true;
                }
                Msg::Text(t) => {
                    events.push(Event::Text(t));
                    input = true;
                }
                Msg::Key(code) => {
                    let key = match code {
                        67 => Some(egui::Key::Backspace),
                        66 => Some(egui::Key::Enter),
                        112 => Some(egui::Key::Delete),
                        21 => Some(egui::Key::ArrowLeft),
                        22 => Some(egui::Key::ArrowRight),
                        19 => Some(egui::Key::ArrowUp),
                        20 => Some(egui::Key::ArrowDown),
                        122 => Some(egui::Key::Home),
                        123 => Some(egui::Key::End),
                        _ => None,
                    };
                    if let Some(key) = key {
                        for pressed in [true, false] {
                            events.push(Event::Key {
                                key,
                                physical_key: None,
                                pressed,
                                repeat: false,
                                modifiers: Default::default(),
                            });
                        }
                    }
                    input = true;
                }
                Msg::Edit(text, a, b, seq) => {
                    let sel = (char_index(&text, a), char_index(&text, b));
                    crate::ui::theme::ime_edit(&ctx, text, (sel.0.min(sel.1), sel.0.max(sel.1)));
                    ime_seq = seq;
                    input = true;
                }
            }
        }
        let Some(w) = &window else {
            (next, wake_at) = (None, None);
            continue;
        };
        // A timer (egui's repaint or a waiting wake) or input draws now. A wake from the link draws at most each
        // MIN_FRAME; an animation that runs draws anyway, with the new values.
        let now = Instant::now();
        let animating = next.is_some_and(|t| t <= now);
        if !input && !animating {
            if woke && last_paint.elapsed() < MIN_FRAME {
                wake_at = Some(last_paint + MIN_FRAME);
                continue;
            }
            if !woke {
                continue;
            }
        }
        wake_at = None;
        if gl.as_ref().is_none_or(|g| g.window.is_none()) {
            match attach(&mut gl, w) {
                Ok(()) => {}
                Err(e) => {
                    log::error!("EGL: {e}");
                    next = Some(Instant::now() + Duration::from_secs(1));
                    continue;
                }
            }
        }
        let Some(g) = &mut gl else { continue };
        let (wpx, hpx) = g.size();
        if wpx == 0 || hpx == 0 {
            next = Some(Instant::now() + Duration::from_millis(100));
            continue;
        }

        let ppp = density;
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(wpx as f32, hpx as f32) / ppp)),
            safe_area_insets: Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
                left: insets[0] / ppp,
                top: insets[1] / ppp,
                right: insets[2] / ppp,
                bottom: insets[3] / ppp,
            })),
            time: Some(start.elapsed().as_secs_f64()),
            predicted_dt: 1.0 / refresh,
            events: std::mem::take(&mut events),
            focused: true,
            max_texture_side: Some(g.painter.max_texture_side()),
            ..Default::default()
        };
        raw.viewports
            .entry(ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);

        let mut pending = Vec::new();
        let output = ctx.run_ui(raw, |ui| pending = studio.show(ui));
        for a in pending {
            actions(a);
        }
        // The focused field to the copy in Java: a new field starts the keyboard again.
        let now_ime = crate::ui::theme::ime_state(&ctx);
        if let Some(st) = &now_ime
            && ime_sent.as_ref() != Some(st)
        {
            let restart = ime_sent.as_ref().is_none_or(|p| p.id != st.id);
            let (a, b) = (utf16_index(&st.text, st.sel.0), utf16_index(&st.text, st.sel.1));
            ime(&st.text, a, b, ime_seq, restart);
        }
        ime_sent = now_ime;
        // A text field has the focus: the soft keyboard shows. A tap shows it again after the user closed it.
        let wants = ctx.text_edit_focused() || output.platform_output.ime.is_some();
        if wants != keyboard_shown || (wants && ctx.input(|i| i.pointer.any_click())) {
            keyboard_shown = wants;
            keyboard(wants);
        }
        let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
        let mut textures = output.textures_delta;
        // SAFETY: the context is current on this thread with the window surface (attach).
        unsafe {
            let glow = g.painter.gl().clone();
            use glow::HasContext;
            glow.viewport(0, 0, wpx, hpx);
            glow.clear_color(0.0, 0.0, 0.0, 0.0);
            glow.clear(glow::COLOR_BUFFER_BIT);
        }
        g.painter.paint_and_update_textures(
            [wpx as u32, hpx as u32],
            output.pixels_per_point,
            &primitives,
            &mut textures,
        );
        // SAFETY: display and surface are valid while attached.
        if unsafe { eglSwapBuffers(g.display, g.surface) } == 0 {
            log::warn!("eglSwapBuffers: 0x{:x}", unsafe { eglGetError() });
            g.detach();
        }
        last_paint = Instant::now();
        let delay = output
            .viewport_output
            .get(&ViewportId::ROOT)
            .map_or(Duration::MAX, |v| v.repaint_delay);
        // An animation asks for a repaint at once; eglSwapBuffers waits for vsync, so it draws at the display rate.
        next = (delay < Duration::from_secs(3600)).then(|| Instant::now() + delay);
    }
}

/// Makes the EGL context (once) and a surface on the window.
fn attach(gl: &mut Option<Gl>, window: &Window) -> Result<(), String> {
    // SAFETY: EGL calls with values that EGL gave; the window stays alive in the caller while the surface exists
    // (the surface is destroyed in `detach` before the window is dropped).
    unsafe {
        if gl.is_none() {
            let display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
            if display == EGL_NO_DISPLAY || eglInitialize(display, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
                return Err("no display".into());
            }
            let attribs = [
                EGL_RENDERABLE_TYPE,
                EGL_OPENGL_ES2_BIT,
                EGL_SURFACE_TYPE,
                EGL_WINDOW_BIT,
                EGL_RED_SIZE,
                8,
                EGL_GREEN_SIZE,
                8,
                EGL_BLUE_SIZE,
                8,
                EGL_ALPHA_SIZE,
                8,
                EGL_DEPTH_SIZE,
                0,
                EGL_NONE,
            ];
            let mut configs = [std::ptr::null_mut(); 32];
            let mut n = 0;
            eglChooseConfig(display, attribs.as_ptr(), configs.as_mut_ptr(), 32, &mut n);
            // The first config with exactly 8 bits each: the overlay must be RGBA8888 to be translucent.
            let config = configs[..n.max(0) as usize]
                .iter()
                .copied()
                .find(|&c| {
                    [EGL_RED_SIZE, EGL_GREEN_SIZE, EGL_BLUE_SIZE, EGL_ALPHA_SIZE]
                        .iter()
                        .all(|&a| {
                            let mut v = 0;
                            eglGetConfigAttrib(display, c, a, &mut v) != 0 && v == 8
                        })
                })
                .ok_or("no RGBA8888 config")?;
            let mut context = EGL_NO_CONTEXT;
            for version in [3, 2] {
                let attrs = [EGL_CONTEXT_CLIENT_VERSION, version, EGL_NONE];
                context = eglCreateContext(display, config, EGL_NO_CONTEXT, attrs.as_ptr());
                if context != EGL_NO_CONTEXT {
                    break;
                }
            }
            if context == EGL_NO_CONTEXT {
                return Err(format!("no GLES context: 0x{:x}", eglGetError()));
            }
            let surface = create_surface(display, config, window)?;
            if eglMakeCurrent(display, surface, surface, context) == 0 {
                return Err(format!("eglMakeCurrent: 0x{:x}", eglGetError()));
            }
            let glow = Arc::new(glow::Context::from_loader_function_cstr(proc_address));
            let painter = egui_glow::Painter::new(glow, "", None, false).map_err(|e| e.to_string())?;
            *gl = Some(Gl {
                display,
                config,
                context,
                surface,
                window: Some(Window(window.0)),
                painter,
            });
            acquire(window);
            eglSwapInterval(display, 1);
            log::info!("EGL ready");
            return Ok(());
        }
        let Some(g) = gl else { return Ok(()) };
        g.surface = create_surface(g.display, g.config, window)?;
        if eglMakeCurrent(g.display, g.surface, g.surface, g.context) == 0 {
            return Err(format!("eglMakeCurrent: 0x{:x}", eglGetError()));
        }
        acquire(window);
        g.window = Some(Window(window.0));
        eglSwapInterval(g.display, 1);
        Ok(())
    }
}

/// `Gl` keeps its own reference to the window: one more acquire for the `Window` it holds.
fn acquire(window: &Window) {
    #[link(name = "android")]
    unsafe extern "C" {
        fn ANativeWindow_acquire(window: *mut ANativeWindow);
    }
    // SAFETY: the window pointer is valid (held by the caller).
    unsafe { ANativeWindow_acquire(window.0) }
}

unsafe fn create_surface(display: EGLDisplay, config: EGLConfig, window: &Window) -> Result<EGLSurface, String> {
    // SAFETY: valid display, config and window from the caller.
    let surface = unsafe { eglCreateWindowSurface(display, config, window.0, [EGL_NONE].as_ptr()) };
    if surface == EGL_NO_SURFACE {
        return Err(format!("eglCreateWindowSurface: 0x{:x}", unsafe { eglGetError() }));
    }
    Ok(surface)
}

impl Gl {
    fn size(&self) -> (i32, i32) {
        let (mut w, mut h) = (0, 0);
        // SAFETY: valid display and surface.
        unsafe {
            eglQuerySurface(self.display, self.surface, EGL_WIDTH, &mut w);
            eglQuerySurface(self.display, self.surface, EGL_HEIGHT, &mut h);
        }
        (w, h)
    }

    /// Lets the surface go; the context and the textures stay.
    fn detach(&mut self) {
        if self.window.is_none() {
            return;
        }
        // SAFETY: unbinding is always allowed; the surface is not used after this.
        unsafe {
            eglMakeCurrent(self.display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
            eglDestroySurface(self.display, self.surface);
        }
        self.surface = EGL_NO_SURFACE;
        self.window = None;
    }
}

/// GLES functions: core functions from the library (older drivers give only extensions through EGL).
fn proc_address(name: &CStr) -> *const c_void {
    static LIB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let lib = *LIB.get_or_init(|| {
        // SAFETY: dlopen of a system library by a constant name.
        unsafe {
            let mut h = libc::dlopen(c"libGLESv3.so".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if h.is_null() {
                h = libc::dlopen(c"libGLESv2.so".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            }
            h as usize
        }
    });
    // SAFETY: dlsym and eglGetProcAddress with a valid C string.
    unsafe {
        if lib != 0 {
            let p = libc::dlsym(lib as *mut c_void, name.as_ptr());
            if !p.is_null() {
                return p;
            }
        }
        eglGetProcAddress(name.as_ptr())
    }
}
