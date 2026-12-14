//! The browser version: the display serves it at `/studio/` (web.sh). The link is HTTP to the API of the display
//! (`POST /api/frame`, PROTOCOL.md of the firmware), with the session of the login on the web page of the display.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use crate::link::{Conn, Shared};
use crate::ui::{Action, Platform, Studio};

const LOGIN: &str = "Log in on the web page of the DoorMoji first, then open DoorMoji Studio again.";

/// An API request to the display: the HTTP status and the body.
async fn api(method: &str, path: &str, body: Option<&[u8]>) -> Result<(u16, Vec<u8>), JsValue> {
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    let headers = web_sys::Headers::new()?;
    headers.set("X-DoorMoji", "1")?;
    init.set_headers(&headers);
    if let Some(b) = body {
        init.set_body(&js_sys::Uint8Array::from(b));
    }
    let req = web_sys::Request::new_with_str_and_init(path, &init)?;
    let window = web_sys::window().ok_or("no window")?;
    let resp: web_sys::Response = JsFuture::from(window.fetch_with_request(&req)).await?.dyn_into()?;
    let data = JsFuture::from(resp.array_buffer()?).await?;
    Ok((resp.status(), js_sys::Uint8Array::new(&data).to_vec()))
}

fn host() -> String {
    web_sys::window()
        .and_then(|w| w.location().host().ok())
        .unwrap_or_default()
}

fn connect(shared: Arc<Shared>) {
    shared.set_conn(Conn::Connecting, &host());
    spawn_local(async move {
        match api("GET", "/api/status", None).await {
            Ok((200, _)) => shared.set_conn(Conn::Ready, &host()),
            r => {
                shared.set_conn(Conn::Offline, "");
                let text = match r {
                    Ok((401, _)) => LOGIN.to_string(),
                    _ => "No answer from the DoorMoji.".to_string(),
                };
                shared.update(|s| s.message = Some((false, text)));
            }
        }
    });
}

/// One frame; the answer is the RESULT frame, as on Bluetooth.
fn send(shared: Arc<Shared>, frame: Vec<u8>) {
    spawn_local(async move {
        let total = frame.len();
        match api("POST", "/api/frame", Some(&frame)).await {
            Ok((200, body)) => {
                shared.progress(total, total);
                shared.received(&body);
            }
            Ok((401, _)) => {
                shared.set_conn(Conn::Offline, "");
                shared.update(|s| s.message = Some((false, LOGIN.into())));
            }
            _ => shared.update(|s| s.stop(false, "No answer from the DoorMoji.".into())),
        }
    });
}

/// A file from the file picker of the browser. The click opens it: the browser allows that only shortly after a tap.
fn pick(picked: Rc<RefCell<Option<Vec<u8>>>>, ctx: egui::Context) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Some(input) = doc
        .create_element("input")
        .ok()
        .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
    else {
        return;
    };
    input.set_type("file");
    input.set_accept("image/*");
    let el = input.clone();
    let on_change = Closure::once_into_js(move || {
        let Some(file) = el.files().and_then(|f| f.get(0)) else {
            return;
        };
        spawn_local(async move {
            if let Ok(buf) = JsFuture::from(file.array_buffer()).await {
                *picked.borrow_mut() = Some(js_sys::Uint8Array::new(&buf).to_vec());
                ctx.request_repaint();
            }
        });
    });
    input.set_onchange(Some(on_change.unchecked_ref()));
    input.click();
}

struct App {
    studio: Studio,
    shared: Arc<Shared>,
    picked: Rc<RefCell<Option<Vec<u8>>>>,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if let Some(f) = ui.input(|i| i.raw.dropped_files.first().cloned()) {
            let (picked, ctx) = (self.picked.clone(), ui.ctx().clone());
            spawn_local(async move {
                if let Ok(bytes) = f.bytes_async().await {
                    *picked.borrow_mut() = Some(bytes);
                    ctx.request_repaint();
                }
            });
        }
        let picked = self.picked.borrow_mut().take();
        if let Some(bytes) = picked {
            self.studio.image_bytes(bytes);
        }
        for a in self.studio.show(ui) {
            match a {
                Action::WebConnect => connect(self.shared.clone()),
                Action::WebSend(frame) => send(self.shared.clone(), frame),
                Action::PickImage => pick(self.picked.clone(), ui.ctx().clone()),
                Action::BleConnect | Action::BleDisconnect | Action::BleSend(_) => {}
            }
        }
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    let canvas = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("studio"))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok());
    let Some(canvas) = canvas else {
        log::error!("no canvas #studio");
        return;
    };
    spawn_local(async move {
        let started = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| {
                    let shared = Arc::new(Shared::default());
                    let ctx = cc.egui_ctx.clone();
                    shared.set_wake(Box::new(move || ctx.request_repaint()));
                    connect(shared.clone());
                    // In the local storage of the browser (store.rs).
                    let studio = Studio::new(shared.clone(), PathBuf::from("doormoji/settings"), Platform::Web, "");
                    Ok(Box::new(App {
                        studio,
                        shared,
                        picked: Rc::default(),
                    }))
                }),
            )
            .await;
        if let Err(e) = started {
            log::error!("DoorMoji Studio did not start: {e:?}");
        }
    });
}
