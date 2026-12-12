//! The interface: the bar, the preview of the display, the four editors (Text, Pixel, Emotes, Image) and Send.
//! DESIGN.md gives the layout.

pub mod theme;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use egui::{Color32, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions, Vec2, pos2, vec2};

use crate::emotes::{self, EMOTES, PALETTE};
use crate::link::{Conn, Shared};
use crate::media::{self, Fit, Loaded};
use crate::proto::{self, Image, Rgb};
use theme::{Icon, Look};

/// What the platform does for the interface.
pub enum Action {
    BleConnect,
    BleDisconnect,
    BleSend(Vec<u8>),
    /// Open the file picker; the bytes come back to [`Studio::image_bytes`].
    PickImage,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Transport {
    Bluetooth,
    Simulator,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub look: Look,
    pub transport: Transport,
    pub simulator: String,
    pub brightness: u8,
}

impl Settings {
    /// A small `key=value` file. Unknown or bad lines keep the default.
    fn load(path: &PathBuf, default: Settings) -> Settings {
        let mut s = default;
        for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            match (k, v) {
                ("look", "dark") => s.look = Look::Dark,
                ("look", "bright") => s.look = Look::Bright,
                ("look", "glass") => s.look = Look::Glass,
                ("transport", "bluetooth") => s.transport = Transport::Bluetooth,
                ("transport", "simulator") => s.transport = Transport::Simulator,
                ("simulator", a) if !a.is_empty() => s.simulator = a.into(),
                ("brightness", b) => s.brightness = b.parse().unwrap_or(s.brightness),
                _ => {}
            }
        }
        s
    }

    fn save(&self, path: &PathBuf) {
        let look = match self.look {
            Look::Dark => "dark",
            Look::Bright => "bright",
            Look::Glass => "glass",
        };
        let transport = if self.transport == Transport::Bluetooth {
            "bluetooth"
        } else {
            "simulator"
        };
        let text = format!(
            "look={look}\ntransport={transport}\nsimulator={}\nbrightness={}\n",
            self.simulator, self.brightness
        );
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(path, text) {
            log::warn!("settings not saved: {e}");
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Text,
    Pixel,
    Emotes,
    Image,
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pen,
    Fill,
    Erase,
}

const GRIDS: [(usize, usize, &str); 4] = [
    (16, 16, "16×16"),
    (32, 32, "32×32"),
    (20, 12, "20×12"),
    (40, 24, "40×24"),
];
const PRESETS: [&str; 4] = ["Come in", "Busy", "Back soon", "Do not disturb"];

pub struct Studio {
    shared: Arc<Shared>,
    settings: Settings,
    settings_path: PathBuf,
    settings_open: bool,
    bluetooth: bool,
    installed: Option<Look>,
    tab: Tab,

    text: String,
    text_size: u16,
    fg: Color32,
    bg: Color32,
    scroll: bool,

    grid: (usize, usize),
    pixels: Vec<u8>,
    pen: u8,
    pixel_bg: u8,
    tool: Tool,

    emote: usize,

    picked_bytes: Option<Arc<Vec<u8>>>,
    picked: Option<Loaded>,
    frames: Vec<TextureHandle>,
    loading: Option<Receiver<Result<Loaded, String>>>,
    image_error: Option<String>,
    fit: Fit,
    image_bg: Color32,
    path: String,
    new_pin: String,
}

fn rgb(c: Color32) -> Rgb {
    [c.r(), c.g(), c.b()]
}

fn color(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

impl Studio {
    /// `bluetooth`: the platform has Bluetooth (Android). `default_simulator`: the address of the simulator from
    /// this system (the Android emulator reaches the computer at 10.0.2.2).
    pub fn new(shared: Arc<Shared>, settings_path: PathBuf, bluetooth: bool, default_simulator: &str) -> Self {
        let default = Settings {
            look: Look::Dark,
            transport: if bluetooth {
                Transport::Bluetooth
            } else {
                Transport::Simulator
            },
            simulator: default_simulator.into(),
            brightness: 200,
        };
        let mut settings = Settings::load(&settings_path, default);
        if !bluetooth {
            settings.transport = Transport::Simulator;
        }
        Studio {
            shared,
            settings,
            settings_path,
            settings_open: false,
            bluetooth,
            installed: None,
            tab: Tab::Text,
            text: "Come in".into(),
            text_size: 96,
            fg: Color32::from_rgb(0xF7, 0xED, 0xDC),
            bg: Color32::from_rgb(0x10, 0x10, 0x0C),
            scroll: false,
            grid: (16, 16),
            pixels: vec![0; 256],
            pen: 6,
            pixel_bg: 0,
            tool: Tool::Pen,
            emote: 0,
            picked_bytes: None,
            picked: None,
            frames: Vec::new(),
            loading: None,
            image_error: None,
            fit: Fit::Fit,
            image_bg: Color32::BLACK,
            path: String::new(),
            new_pin: String::new(),
        }
    }

    /// Back key: true when it closed something.
    pub fn back(&mut self) -> bool {
        std::mem::take(&mut self.settings_open)
    }

    /// An image file from the picker (Android) or a dropped file (desktop).
    pub fn image_bytes(&mut self, bytes: Vec<u8>) {
        self.picked_bytes = Some(Arc::new(bytes));
        self.tab = Tab::Image;
        self.reload_image();
    }

    fn reload_image(&mut self) {
        let Some(bytes) = self.picked_bytes.clone() else { return };
        let (fit, bg) = (self.fit, rgb(self.image_bg));
        let (tx, rx) = channel();
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let _ = tx.send(media::load(&bytes, fit, bg));
            // Wakes the interface.
            shared.update(|_| {});
        });
        self.loading = Some(rx);
        self.image_error = None;
    }

    fn message(&self) -> Option<Result<Vec<u8>, String>> {
        let image = |im: Image| proto::image(&im).map_err(|e| format!("{e:?}"));
        match self.tab {
            Tab::Text if !self.text.trim().is_empty() => Some(Ok(proto::text(&proto::Text {
                text: &self.text,
                fg: rgb(self.fg),
                bg: rgb(self.bg),
                size: self.text_size,
                scroll: self.scroll,
            }))),
            Tab::Pixel => Some(image(Image {
                width: self.grid.0 as u16,
                height: self.grid.1 as u16,
                palette: PALETTE.to_vec(),
                frames: vec![(0, self.pixels.clone())],
                background: PALETTE[usize::from(self.pixel_bg)],
            })),
            Tab::Emotes => Some(image(EMOTES[self.emote].image())),
            Tab::Image => self.picked.as_ref().map(|l| Ok(l.message.clone())),
            _ => None,
        }
    }

    fn send(&mut self, data: Vec<u8>, actions: &mut Vec<Action>) {
        if !self.shared.begin_send(&data) {
            return;
        }
        match self.settings.transport {
            Transport::Simulator => self.shared.tcp_send(data),
            Transport::Bluetooth => actions.push(Action::BleSend(data)),
        }
    }

    fn connect(&mut self, actions: &mut Vec<Action>) {
        match self.settings.transport {
            Transport::Simulator => self.shared.tcp_connect(self.settings.simulator.trim().to_string()),
            Transport::Bluetooth => actions.push(Action::BleConnect),
        }
    }

    fn disconnect(&mut self, actions: &mut Vec<Action>) {
        self.shared.tcp_disconnect();
        if self.bluetooth {
            actions.push(Action::BleDisconnect);
        }
    }

    /// The whole interface, in the root `Ui` of the window.
    pub fn show(&mut self, ui: &mut egui::Ui) -> Vec<Action> {
        let ctx = &ui.ctx().clone();
        if self.installed.is_none() {
            theme::install(ctx, self.settings.look);
            self.installed = Some(self.settings.look);
        } else if self.installed != Some(self.settings.look) {
            theme::set_look(ctx, self.settings.look);
            self.installed = Some(self.settings.look);
        }
        let mut actions = Vec::new();
        self.shared.check_timeout();
        if let Some(rx) = &self.loading
            && let Ok(result) = rx.try_recv()
        {
            self.loading = None;
            self.frames.clear();
            match result {
                Ok(l) => {
                    for (i, (_, px)) in l.image.frames.iter().enumerate() {
                        let rgb: Vec<u8> = px.iter().flat_map(|&p| l.image.palette[usize::from(p)]).collect();
                        let img = egui::ColorImage::from_rgb([l.image.width.into(), l.image.height.into()], &rgb);
                        self.frames
                            .push(ctx.load_texture(format!("frame{i}"), img, TextureOptions::NEAREST));
                    }
                    self.picked = Some(l);
                }
                Err(e) => self.image_error = Some(e),
            }
        }
        let dropped: Vec<_> = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(f) = dropped.into_iter().next() {
            let bytes = f.bytes().ok().or_else(|| std::fs::read(f.path()).ok());
            if let Some(b) = bytes {
                self.image_bytes(b);
            }
        }

        self.bar(ui, &mut actions);
        self.bottom(ui, &mut actions);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::surface()).inner_margin(theme::EDGE))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.set_max_width(ui.available_width().min(theme::PREVIEW_MAX));
                        self.preview(ui);
                        ui.add_space(theme::SPACE_3);
                        theme::segmented(
                            ui,
                            &mut self.tab,
                            &[
                                (Tab::Text, "Text"),
                                (Tab::Pixel, "Pixel"),
                                (Tab::Emotes, "Emotes"),
                                (Tab::Image, "Image"),
                            ],
                        );
                    });
                    ui.add_space(theme::SPACE_2);
                    ui.vertical(|ui| {
                        ui.set_max_width(ui.available_width().min(theme::PREVIEW_MAX));
                        match self.tab {
                            Tab::Text => self.text_editor(ui),
                            Tab::Pixel => self.pixel_editor(ui),
                            Tab::Emotes => self.emote_picker(ui),
                            Tab::Image => self.image_picker(ui, &mut actions),
                        }
                    });
                });
            });
        if self.settings_open {
            self.settings_panel(ctx, &mut actions);
        }
        if self.shared.state().sending.is_some() || self.loading.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        actions
    }

    fn bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        egui::Panel::top("bar")
            .exact_size(theme::BAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(theme::surface())
                    .inner_margin(egui::Margin::symmetric(theme::EDGE as i8, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let (conn, peer, sending) = {
                        let s = self.shared.state();
                        (s.conn, s.peer.clone(), s.sending)
                    };
                    let (word, c) = match (conn, sending) {
                        (Conn::Ready, Some((done, total, _))) => {
                            (format!("SENDING {} %", done * 100 / total.max(1)), theme::command())
                        }
                        (Conn::Ready, None) => ("CONNECTED".into(), theme::engaged()),
                        (Conn::Scanning, _) => ("SEARCHING".into(), theme::caution()),
                        (Conn::Connecting, _) => ("CONNECTING".into(), theme::caution()),
                        (Conn::Pairing, _) => ("PAIRING".into(), theme::caution()),
                        (Conn::Offline, _) => ("OFFLINE".into(), theme::muted()),
                    };
                    theme::chip(ui, &word, c);
                    // The buttons first; the name of the display gets the remaining width.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::icon_button(ui, Icon::Menu, "Settings", None).clicked() {
                            self.settings_open = !self.settings_open;
                        }
                        if conn == Conn::Offline {
                            if ui.add(theme::primary("Connect")).clicked() {
                                self.connect(actions);
                            }
                        } else if ui.button("Disconnect").clicked() {
                            self.disconnect(actions);
                        }
                        if !peer.is_empty() {
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.add(egui::Label::new(theme::caption(peer)).truncate());
                            });
                        }
                    });
                });
            });
    }

    fn bottom(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        egui::Panel::bottom("send")
            .frame(egui::Frame::new().fill(theme::surface()).inner_margin(theme::EDGE))
            .show(ui, |ui| {
                let (ready, sending, message) = {
                    let s = self.shared.state();
                    (s.conn == Conn::Ready, s.sending.is_some(), s.message.clone())
                };
                let msg = self.message();
                ui.vertical_centered_justified(|ui| {
                    if let Some((ok, text)) = &message {
                        let c = if *ok { theme::engaged() } else { theme::warning() };
                        let mark = if *ok { "✔" } else { "⚠" };
                        ui.label(RichText::new(format!("{mark} {text}")).color(c));
                    } else if let Some(Err(e)) = &msg {
                        ui.label(RichText::new(format!("⚠ {e}")).color(theme::warning()));
                    }
                    let can = ready && !sending && matches!(msg, Some(Ok(_)));
                    let label = if sending { "Sending…" } else { "Send to DoorMoji" };
                    let b = ui.add_enabled(can, theme::primary(label).min_size(vec2(0.0, theme::CONTROL_HEIGHT)));
                    if b.clicked()
                        && let Some(Ok(data)) = msg
                    {
                        self.send(data, actions);
                    }
                    if !ready {
                        ui.label(theme::caption("Connect to a DoorMoji to send."));
                    }
                });
            });
    }

    /// The 800 x 480 screen, scaled to the width. In the Pixel tab it is the drawing area.
    fn preview(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width().min(theme::PREVIEW_MAX);
        let size = vec2(w, w * proto::HEIGHT as f32 / proto::WIDTH as f32);
        let sense = if self.tab == Tab::Pixel {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        let s = w / proto::WIDTH as f32;
        let painter = ui.painter_at(rect);
        match self.tab {
            Tab::Text => {
                painter.rect_filled(rect, 0.0, self.bg);
                let font = theme::bold(f32::from(self.text_size) * s);
                let galley = if self.scroll {
                    painter.layout_no_wrap(self.text.replace('\n', " "), font, self.fg)
                } else {
                    painter.layout(self.text.clone(), font, self.fg, rect.width() - 32.0 * s)
                };
                let mut pos = rect.center() - galley.size() / 2.0;
                if self.scroll && galley.size().x > rect.width() {
                    // A marquee, as on the display.
                    let t = ui.input(|i| i.time) as f32;
                    let span = galley.size().x + rect.width() / 2.0;
                    pos.x = rect.left() + rect.width() / 4.0 - (t * 60.0 * s) % span;
                    ui.ctx().request_repaint();
                }
                painter.galley(pos, galley, self.fg);
            }
            Tab::Pixel => {
                let (gw, gh) = self.grid;
                let area = indexed(
                    &painter,
                    rect,
                    gw,
                    gh,
                    &self.pixels,
                    &PALETTE,
                    PALETTE[usize::from(self.pixel_bg)],
                );
                // A light grid so that single cells are visible.
                let cell = area.width() / gw as f32;
                if cell >= 6.0 {
                    let line = Stroke::new(1.0, Color32::from_white_alpha(18));
                    for x in 0..=gw {
                        let px = area.left() + x as f32 * cell;
                        painter.line_segment([pos2(px, area.top()), pos2(px, area.bottom())], line);
                    }
                    for y in 0..=gh {
                        let py = area.top() + y as f32 * cell;
                        painter.line_segment([pos2(area.left(), py), pos2(area.right(), py)], line);
                    }
                }
                if let Some(p) = response.interact_pointer_pos()
                    && area.contains(p)
                    && (response.dragged() || response.clicked() || response.is_pointer_button_down_on())
                {
                    let x = ((p.x - area.left()) / cell) as usize;
                    let y = ((p.y - area.top()) / cell) as usize;
                    self.paint(
                        x.min(gw - 1),
                        y.min(gh - 1),
                        response.drag_started() || response.clicked(),
                    );
                }
            }
            Tab::Emotes => {
                let e = &EMOTES[self.emote];
                indexed(
                    &painter,
                    rect,
                    emotes::SIZE,
                    emotes::SIZE,
                    &e.pixels(),
                    &PALETTE,
                    PALETTE[0],
                );
            }
            Tab::Image => {
                painter.rect_filled(rect, 0.0, self.image_bg);
                if let Some(l) = &self.picked
                    && !self.frames.is_empty()
                {
                    let (iw, ih) = (f32::from(l.image.width), f32::from(l.image.height));
                    let k = (proto::WIDTH as f32 / iw)
                        .min(proto::HEIGHT as f32 / ih)
                        .floor()
                        .max(1.0);
                    let dst = Rect::from_center_size(rect.center(), vec2(iw, ih) * k * s);
                    let i = current_frame(ui, &l.image);
                    painter.image(
                        self.frames[i].id(),
                        dst,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    let text = if self.loading.is_some() {
                        "Loading…"
                    } else {
                        "No image"
                    };
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        text,
                        egui::FontId::proportional(theme::TYPE_BODY),
                        theme::muted(),
                    );
                }
            }
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::hairline()), egui::StrokeKind::Inside);
    }

    fn paint(&mut self, x: usize, y: usize, start: bool) {
        let w = self.grid.0;
        match self.tool {
            Tool::Pen => self.pixels[y * w + x] = self.pen,
            Tool::Erase => self.pixels[y * w + x] = self.pixel_bg,
            Tool::Fill if start => flood(&mut self.pixels, self.grid, x, y, self.pen),
            Tool::Fill => {}
        }
    }

    fn text_editor(&mut self, ui: &mut egui::Ui) {
        ui.add(
            egui::TextEdit::multiline(&mut self.text)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("Text"),
        );
        ui.horizontal_wrapped(|ui| {
            for p in PRESETS {
                if ui.button(p).clicked() {
                    self.text = p.into();
                }
            }
        });
        row(ui, "Size", |ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 96.0).max(80.0);
            ui.add(egui::Slider::new(&mut self.text_size, 24..=400).suffix(" px"));
        });
        row(ui, "Colours", |ui| {
            ui.label(theme::caption("Text"));
            ui.color_edit_button_srgba(&mut self.fg);
            ui.label(theme::caption("Background"));
            ui.color_edit_button_srgba(&mut self.bg);
        });
        row(ui, "Long text", |ui| {
            ui.checkbox(&mut self.scroll, "Scroll in one line");
        });
    }

    fn pixel_editor(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(theme::SPACE_1);
            for (i, c) in PALETTE.iter().enumerate() {
                let (rect, r) = ui.allocate_exact_size(Vec2::splat(theme::SWATCH), Sense::click());
                let selected = usize::from(self.pen) == i;
                ui.painter()
                    .rect_filled(rect.shrink(2.0), theme::radius_control(), color(*c));
                let stroke = if selected {
                    Stroke::new(3.0, theme::command())
                } else {
                    Stroke::new(1.0, theme::hairline())
                };
                ui.painter()
                    .rect_stroke(rect, theme::radius_control(), stroke, egui::StrokeKind::Inside);
                if r.clicked() {
                    self.pen = i as u8;
                    if self.tool == Tool::Erase {
                        self.tool = Tool::Pen;
                    }
                }
            }
        });
        row(ui, "Tool", |ui| {
            theme::segmented(
                ui,
                &mut self.tool,
                &[(Tool::Pen, "Pen"), (Tool::Fill, "Fill"), (Tool::Erase, "Erase")],
            );
        });
        row(ui, "Grid", |ui| {
            let mut g = self.grid;
            let options: Vec<_> = GRIDS.iter().map(|&(w, h, l)| ((w, h), l)).collect();
            if theme::segmented(ui, &mut g, &options) {
                self.resize_grid(g);
            }
        });
        row(ui, "Canvas", |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Pen → background").clicked() {
                    let old = self.pixel_bg;
                    self.pixel_bg = self.pen;
                    for p in &mut self.pixels {
                        if *p == old {
                            *p = self.pen;
                        }
                    }
                }
                if ui.button("Clear").clicked() {
                    self.pixels.fill(self.pixel_bg);
                }
            });
        });
    }

    fn resize_grid(&mut self, (w, h): (usize, usize)) {
        let (ow, oh) = self.grid;
        let mut next = vec![self.pixel_bg; w * h];
        for y in 0..h.min(oh) {
            for x in 0..w.min(ow) {
                next[y * w + x] = self.pixels[y * ow + x];
            }
        }
        self.grid = (w, h);
        self.pixels = next;
    }

    fn emote_picker(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(EMOTES[self.emote].name).strong());
            if ui.button("Edit in Pixel").clicked() {
                self.grid = (emotes::SIZE, emotes::SIZE);
                self.pixels = EMOTES[self.emote].pixels();
                self.pixel_bg = 0;
                self.tab = Tab::Pixel;
            }
        });
        // EMOTES keeps the emotes of a group together: a heading at each change of group.
        let mut start = 0;
        while start < EMOTES.len() {
            let group = EMOTES[start].group;
            let end = EMOTES[start..]
                .iter()
                .position(|e| e.group != group)
                .map_or(EMOTES.len(), |n| start + n);
            ui.label(theme::caption(group));
            self.emote_grid(ui, start..end);
            start = end;
        }
    }

    fn emote_grid(&mut self, ui: &mut egui::Ui, range: std::ops::Range<usize>) {
        ui.horizontal_wrapped(|ui| {
            for (i, e) in EMOTES.iter().enumerate().take(range.end).skip(range.start) {
                let (rect, r) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::click());
                let r = r.on_hover_text(e.name);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, e.name));
                ui.painter()
                    .rect_filled(rect, theme::radius_control(), color(PALETTE[0]));
                indexed(
                    &ui.painter_at(rect),
                    rect.shrink(8.0),
                    emotes::SIZE,
                    emotes::SIZE,
                    &e.pixels(),
                    &PALETTE,
                    PALETTE[0],
                );
                let stroke = if self.emote == i {
                    Stroke::new(3.0, theme::command())
                } else {
                    Stroke::new(1.0, theme::hairline())
                };
                ui.painter()
                    .rect_stroke(rect, theme::radius_control(), stroke, egui::StrokeKind::Inside);
                if r.clicked() {
                    self.emote = i;
                }
            }
        });
    }

    fn image_picker(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if self.bluetooth {
            if ui.add(theme::primary("Choose image…")).clicked() {
                actions.push(Action::PickImage);
            }
        } else {
            row(ui, "File", |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.path).hint_text("Path, or drop a file here"));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("Load").clicked() || enter) && !self.path.trim().is_empty() {
                    match std::fs::read(self.path.trim()) {
                        Ok(b) => self.image_bytes(b),
                        Err(e) => self.image_error = Some(format!("The file cannot be read: {e}")),
                    }
                }
            });
        }
        let mut reload = false;
        row(ui, "Size", |ui| {
            reload |= theme::segmented(ui, &mut self.fit, &[(Fit::Fit, "Fit"), (Fit::Fill, "Fill")]);
        });
        row(ui, "Background", |ui| {
            let r = ui.color_edit_button_srgba(&mut self.image_bg);
            // Transparent pixels take this colour: encode again when the picker closes.
            reload |= r.changed() && !ui.ctx().any_popup_open();
        });
        if reload {
            self.reload_image();
        }
        if let Some(e) = &self.image_error {
            ui.label(RichText::new(format!("⚠ {e}")).color(theme::warning()));
        } else if let Some(l) = &self.picked {
            ui.label(theme::caption(l.note.clone()));
        }
        ui.label(theme::caption(
            "Small images and pixel art are enlarged by whole numbers: the pixels stay sharp.",
        ));
    }

    fn settings_panel(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let before = self.settings.clone();
        let mut open = true;
        egui::Window::new("Settings")
            .frame(theme::panel())
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(vec2(
                theme::SETTINGS_WIDTH.min(ctx.content_rect().width() - 2.0 * theme::EDGE),
                0.0,
            ))
            .anchor(egui::Align2::CENTER_TOP, vec2(0.0, theme::BAR_HEIGHT + theme::EDGE))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    theme::title(ui, "Settings");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::icon_button(ui, Icon::Close, "Close", None).clicked() {
                            open = false;
                        }
                    });
                });
                theme::section(ui, "Display");
                row(ui, "Brightness", |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 72.0).max(80.0);
                    let r = ui.add(egui::Slider::new(&mut self.settings.brightness, 0..=255));
                    let ready = self.shared.state().conn == Conn::Ready;
                    if (r.drag_stopped() || (r.changed() && !r.dragged())) && ready {
                        self.send(proto::brightness(self.settings.brightness), actions);
                    }
                });
                row(ui, "PIN", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_pin)
                            .password(true)
                            .char_limit(*proto::PIN_LEN.end())
                            .hint_text("New PIN")
                            .desired_width((ui.available_width() - 72.0).max(80.0)),
                    );
                    let frame = proto::pin(&self.new_pin);
                    let ready = self.shared.state().conn == Conn::Ready;
                    let set = ui.add_enabled(ready && frame.is_some(), egui::Button::new("Set"));
                    if let (true, Some(f)) = (set.clicked(), frame) {
                        self.new_pin.clear();
                        self.send(f, actions);
                    }
                });
                ui.label(theme::caption(
                    "The PIN of the Settings page of the touch menu and of the web page of the DoorMoji: 4 to 8 digits. \
                     The old PIN is not necessary.",
                ));
                theme::section(ui, "Connection");
                if self.bluetooth {
                    row(ui, "Link", |ui| {
                        theme::segmented(
                            ui,
                            &mut self.settings.transport,
                            &[(Transport::Bluetooth, "Bluetooth"), (Transport::Simulator, "Simulator")],
                        );
                    });
                }
                if self.settings.transport == Transport::Simulator {
                    row(ui, "Simulator", |ui| {
                        ui.text_edit_singleline(&mut self.settings.simulator);
                    });
                    ui.label(theme::caption(
                        "Start sim/build/doormoji-sim on the computer (DoorMoji firmware).",
                    ));
                }
                theme::section(ui, "Appearance");
                row(ui, "Theme", |ui| {
                    theme::segmented(
                        ui,
                        &mut self.settings.look,
                        &[(Look::Dark, "Dark"), (Look::Bright, "Bright"), (Look::Glass, "Glass")],
                    );
                });
                theme::section(ui, "About");
                ui.label(theme::caption(format!(
                    "DoorMoji Studio {} · display {} × {}",
                    env!("CARGO_PKG_VERSION"),
                    proto::WIDTH,
                    proto::HEIGHT
                )));
            });
        if before.transport != self.settings.transport {
            self.disconnect(actions);
        }
        if before != self.settings {
            self.settings.save(&self.settings_path);
        }
        self.settings_open = open;
    }
}

/// A settings row: the label on the keyline, the control after it.
fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(theme::LABEL_COLUMN, theme::CONTROL_HEIGHT), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(theme::TYPE_BODY),
            theme::muted(),
        );
        add(ui);
    });
}

/// Draws an indexed image as the display does: whole-number scale, centred, background around it. Returns the
/// area of the image.
fn indexed(painter: &egui::Painter, rect: Rect, w: usize, h: usize, px: &[u8], palette: &[Rgb], bg: Rgb) -> Rect {
    painter.rect_filled(rect, 0.0, color(bg));
    let (dw, dh) = (proto::WIDTH as usize, proto::HEIGHT as usize);
    let k = (dw / w).min(dh / h).max(1) as f32;
    let cell = k * rect.width() / dw as f32;
    let area = Rect::from_center_size(rect.center(), vec2(w as f32, h as f32) * cell);
    for y in 0..h {
        for x in 0..w {
            let c = palette[usize::from(px[y * w + x])];
            if c != bg {
                let min = area.min + vec2(x as f32, y as f32) * cell;
                // Half a point more on each cell: no hairline gaps between cells.
                painter.rect_filled(Rect::from_min_size(min, Vec2::splat(cell + 0.5)), 0.0, color(c));
            }
        }
    }
    area
}

fn current_frame(ui: &egui::Ui, im: &Image) -> usize {
    if im.frames.len() < 2 {
        return 0;
    }
    let total: u64 = im.frames.iter().map(|(d, _)| u64::from((*d).max(20))).sum();
    let mut t = (ui.input(|i| i.time) * 1000.0) as u64 % total.max(1);
    for (i, (d, _)) in im.frames.iter().enumerate() {
        let d = u64::from((*d).max(20));
        if t < d {
            ui.ctx().request_repaint_after(Duration::from_millis(d - t));
            return i;
        }
        t -= d;
    }
    0
}

/// Fills the area of one colour around (x, y).
fn flood(px: &mut [u8], (w, h): (usize, usize), x: usize, y: usize, to: u8) {
    let from = px[y * w + x];
    if from == to {
        return;
    }
    let mut stack = vec![(x, y)];
    while let Some((x, y)) = stack.pop() {
        if px[y * w + x] != from {
            continue;
        }
        px[y * w + x] = to;
        if x > 0 {
            stack.push((x - 1, y));
        }
        if x + 1 < w {
            stack.push((x + 1, y));
        }
        if y > 0 {
            stack.push((x, y - 1));
        }
        if y + 1 < h {
            stack.push((x, y + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flood_fills_only_the_connected_area() {
        // 3 x 3 with a wall in the middle column.
        let mut px = vec![0, 1, 0, 0, 1, 0, 0, 1, 0];
        flood(&mut px, (3, 3), 0, 0, 2);
        assert_eq!(px, vec![2, 1, 0, 2, 1, 0, 2, 1, 0]);
    }

    #[test]
    fn settings_round_trip() {
        let path = std::env::temp_dir().join(format!("doormoji-settings-{}", std::process::id()));
        let s = Settings {
            look: Look::Glass,
            transport: Transport::Bluetooth,
            simulator: "1.2.3.4:5".into(),
            brightness: 7,
        };
        s.save(&path);
        let d = Settings {
            look: Look::Dark,
            transport: Transport::Simulator,
            simulator: String::new(),
            brightness: 0,
        };
        assert_eq!(Settings::load(&path, d), s);
        let _ = std::fs::remove_file(path);
    }
}
