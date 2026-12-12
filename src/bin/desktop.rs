//! The desktop test bench: the same interface as on the phone, connected to the DoorMoji simulator over TCP.
//!
//!   cargo run --features desktop
//!
//! Start the simulator first (`sim/build/doormoji-sim` of the DoorMoji firmware). Drop image files on the window.

use std::sync::Arc;

use doormojistudio::link::Shared;
use doormojistudio::ui::Studio;

struct App(Studio);

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        // The desktop has no Bluetooth and no picker: Studio does not ask for them (`bluetooth` false).
        let _ = self.0.show(ui);
    }
}

fn main() -> eframe::Result {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".config")))
        .unwrap_or_default()
        .join("doormoji-studio/settings");
    let shared = Arc::new(Shared::default());
    let options = eframe::NativeOptions {
        // A phone in portrait, to see the layout as on the phone.
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([420.0, 860.0])
            .with_title("DoorMoji Studio"),
        ..Default::default()
    };
    eframe::run_native(
        "DoorMoji Studio",
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            shared.set_wake(Box::new(move || ctx.request_repaint()));
            Ok(Box::new(App(Studio::new(shared, config, false, "127.0.0.1:7777"))))
        }),
    )
}
