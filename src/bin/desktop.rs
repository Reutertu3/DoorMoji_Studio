//! The desktop test bench: the same interface as on the phone, connected to the DoorMoji simulator over TCP.
//!
//!   cargo run --features desktop
//!   DOORMOJI_VIEW=sequence DOORMOJI_SHOT=sequence.png cargo run --features desktop   # one screenshot
//!
//! Start the simulator first (`sim/build/doormoji-sim` of the DoorMoji firmware). Drop image files on the window.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use doormojistudio::link::Shared;
use doormojistudio::ui::{Platform, Studio};

/// The Studio; for a screenshot the target file, the frame count and "saved".
struct App(Studio, Option<String>, u32, Arc<AtomicBool>);

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        // The desktop has no Bluetooth and no picker: Studio does not ask for them (`bluetooth` false).
        let _ = self.0.show(ui);
        let Some(path) = self.1.clone() else { return };
        // A few frames for the fonts and the textures, then one screenshot, then close.
        self.2 += 1;
        ui.ctx().request_repaint();
        if self.2 == 10 {
            let done = self.3.clone();
            let shot = egui::ScreenshotCallback::new(move |img| {
                let [w, h] = img.size;
                let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                match image::RgbaImage::from_raw(w as u32, h as u32, rgba).map(|i| i.save(&path)) {
                    Some(Ok(())) => println!("screenshot: {path}"),
                    _ => eprintln!("screenshot failed: {path}"),
                }
                done.store(true, Ordering::Relaxed);
            });
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot(shot));
        }
        if self.3.load(Ordering::Relaxed) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn main() -> eframe::Result {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".config")))
        .unwrap_or_default()
        .join("doormoji-studio/settings");
    let shared = Arc::new(Shared::default());
    // DOORMOJI_SIZE=1100x700: another window size, for the wide layout.
    let size = std::env::var("DOORMOJI_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some([w.parse().ok()?, h.parse().ok()?])
        })
        .unwrap_or([420.0, 860.0]);
    let options = eframe::NativeOptions {
        // A phone in portrait, to see the layout as on the phone.
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_title("DoorMoji Studio"),
        ..Default::default()
    };
    eframe::run_native(
        "DoorMoji Studio",
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            shared.set_wake(Box::new(move || ctx.request_repaint()));
            let mut studio = Studio::new(shared, config, Platform::Desktop, "127.0.0.1:7777");
            // DOORMOJI_VIEW=pixel DOORMOJI_SHOT=pixel.png: open a view, save a screenshot and quit.
            if let Ok(view) = std::env::var("DOORMOJI_VIEW") {
                studio.bench_view(&view);
            }
            Ok(Box::new(App(
                studio,
                std::env::var("DOORMOJI_SHOT").ok(),
                0,
                Arc::default(),
            )))
        }),
    )
}
