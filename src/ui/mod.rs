//! The interface: the bar, the preview of the display, the four editors (Text, Pixel, Emotes, Image) and Send.
//! DESIGN.md gives the layout.

pub mod theme;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions, Vec2, pos2, vec2};

use crate::emotes::{self, EMOTES, PALETTE};
use crate::link::{Conn, Shared};
use crate::media::{self, Fit, Loaded};
use crate::proto::{self, Image, Rgb};
use crate::scene::{self, Kind, Layer};
use crate::sequence::{self, Decoded, Player, Sequence, Step, Transition, View};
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
    Compose,
    Sequence,
}

/// The thumbnails of the steps.
const THUMB: (u32, u32) = (160, 96);
const HISTORY_MAX: usize = 20;
/// Rendered screens that the sequence preview keeps (an animation needs one per frame).
const SEQ_CACHE: usize = 6;

/// A step of the sequence, its thumbnail and its decoded content (None in the option: damaged payload).
struct SeqItem {
    step: Step,
    thumb: Option<TextureHandle>,
    decoded: Option<Option<Arc<Decoded>>>,
}

impl SeqItem {
    fn new(step: Step) -> Self {
        SeqItem {
            step,
            thumb: None,
            decoded: None,
        }
    }
}

impl AsRef<Step> for SeqItem {
    fn as_ref(&self) -> &Step {
        &self.step
    }
}

/// A layer of the Compose tab and its texture for the preview, made from `kind`.
struct Placed {
    layer: Layer,
    tex: Option<(Kind, Vec2, TextureHandle)>,
}

impl Placed {
    /// The size on the display, in display pixels.
    fn size(&self) -> Vec2 {
        self.tex.as_ref().map_or(Vec2::ZERO, |t| t.1)
    }

    fn rect(&self) -> Rect {
        Rect::from_min_size(pos2(self.layer.x as f32, self.layer.y as f32), self.size())
    }
}

/// The layers, the background and the message for them.
type Composed = (Vec<Layer>, Rgb, Result<Vec<u8>, String>);

enum Drag {
    /// The point of the layer under the finger, from its top left corner.
    Move(Vec2),
    /// The layer when the drag started, its height and the start of the pointer, in display pixels.
    Resize { kind: Kind, from: usize, y: f32 },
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

    layers: Vec<Placed>,
    selected: Option<usize>,
    drag: Option<Drag>,
    compose_bg: Color32,
    /// The message of the Compose tab and the layers that it shows. It is made again only when no pointer is down.
    composed: Option<Composed>,

    /// TEXT payloads, the newest first.
    history: Vec<Vec<u8>>,
    seq: Vec<SeqItem>,
    seq_random: bool,
    seq_name: String,
    seq_selected: Option<usize>,
    seq_play: Option<Player>,
    /// The picture of the sequence preview, and the step and frame in it (None: a transition).
    seq_tex: Option<TextureHandle>,
    seq_shown: Option<(usize, usize)>,
    seq_cache: Vec<((usize, usize), Arc<image::RgbaImage>)>,
    /// The progress text and the part of the hold time, while the preview plays.
    seq_status: Option<(String, f32)>,
    /// Real hold times in the preview; else each screen 2 s at most.
    seq_real: bool,
    seq_full: bool,
    seq_error: Option<String>,
    presets: Vec<String>,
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
        let mut studio = Studio {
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
            layers: Vec::new(),
            selected: None,
            drag: None,
            compose_bg: Color32::from_rgb(0x10, 0x10, 0x0C),
            composed: None,
            history: Vec::new(),
            seq: Vec::new(),
            seq_random: false,
            seq_name: String::new(),
            seq_selected: None,
            seq_play: None,
            seq_tex: None,
            seq_shown: None,
            seq_cache: Vec::new(),
            seq_status: None,
            seq_real: false,
            seq_full: false,
            seq_error: None,
            presets: Vec::new(),
        };
        studio.history = load_history(&studio.history_path());
        studio.presets = list_presets(&studio.presets_dir());
        studio
    }

    fn history_path(&self) -> PathBuf {
        self.settings_path.with_file_name("history.bin")
    }

    fn presets_dir(&self) -> PathBuf {
        self.settings_path.with_file_name("presets")
    }

    /// Back key: true when it closed something.
    pub fn back(&mut self) -> bool {
        if self.seq_full {
            self.seq_full = false;
            return true;
        }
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
        match self.tab {
            Tab::Compose if !self.layers.is_empty() => self.composed.as_ref().map(|(_, _, m)| m.clone()),
            Tab::Sequence if !self.seq.is_empty() => Some(Err(
                "The DoorMoji firmware cannot play sequences yet. Save the sequence as a preset.".into(),
            )),
            tab => self.frame_for(tab),
        }
    }

    /// The frame for the content of a tab. Compose draws the layers again (not the cached message).
    fn frame_for(&self, tab: Tab) -> Option<Result<Vec<u8>, String>> {
        let image = |im: Image| proto::image(&im).map_err(|e| format!("{e:?}"));
        match tab {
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
            Tab::Compose if !self.layers.is_empty() => {
                let layers: Vec<Layer> = self.layers.iter().map(|p| p.layer.clone()).collect();
                Some(image(scene::render(&layers, rgb(self.compose_bg))))
            }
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
    pub fn show(&mut self, root: &mut egui::Ui) -> Vec<Action> {
        let ctx = &root.ctx().clone();
        // The root Ui includes the status bar and the camera cutout; the panels stay in the safe area.
        root.painter().rect_filled(root.max_rect(), 0.0, theme::surface());
        let ui = &mut root.new_child(egui::UiBuilder::new().max_rect(ctx.content_rect()));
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

        self.refresh_composed(ctx);
        if self.seq_full && self.tab == Tab::Sequence && !self.seq.is_empty() {
            self.sequence_full_screen(ui);
            return actions;
        }
        self.seq_full = false;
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
                                (Tab::Compose, "Compose"),
                                (Tab::Sequence, "Sequence"),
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
                            Tab::Compose => self.compose_editor(ui),
                            Tab::Sequence => self.sequence_editor(ui),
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
                        if self.tab == Tab::Text {
                            self.remember_text(&data);
                        }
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
        let sense = if matches!(self.tab, Tab::Pixel | Tab::Compose) {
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
            Tab::Compose => self.compose_preview(ui, &painter, rect, &response),
            Tab::Sequence => self.draw_sequence(ui, &painter, rect),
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
        if !self.history.is_empty() {
            ui.horizontal(|ui| {
                ui.label(theme::caption("Recent"));
                if ui.small_button("Clear").clicked() {
                    self.history.clear();
                    save_history(&self.history_path(), &self.history);
                }
            });
            let mut pick = None;
            ui.horizontal_wrapped(|ui| {
                for (i, p) in self.history.iter().enumerate() {
                    let Some(t) = proto::parse_text(p) else { continue };
                    let mut label: String = t.text.lines().next().unwrap_or_default().chars().take(24).collect();
                    if label.len() < t.text.len() {
                        label.push('…');
                    }
                    if ui.button(label).clicked() {
                        pick = Some(i);
                    }
                }
            });
            if let Some(t) = pick.and_then(|i| proto::parse_text(&self.history[i])) {
                self.text = t.text;
                self.fg = color(t.fg);
                self.bg = color(t.bg);
                self.text_size = t.size.clamp(24, 400);
                self.scroll = t.scroll;
            }
        }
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
            if ui.button("Add to Compose").clicked() {
                self.add_layer(emote_kind(self.emote));
                self.tab = Tab::Compose;
            }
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

    fn add_layer(&mut self, kind: Kind) {
        let s = kind.sprite();
        let layer = Layer {
            x: (proto::WIDTH as i32 - s.w as i32) / 2,
            y: (proto::HEIGHT as i32 - s.h as i32) / 2,
            kind,
        };
        self.layers.push(Placed { layer, tex: None });
        self.selected = Some(self.layers.len() - 1);
    }

    /// Makes the message again after a change, but not while a finger moves a layer or a slider.
    fn refresh_composed(&mut self, ctx: &egui::Context) {
        if self.tab != Tab::Compose || self.layers.is_empty() || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let layers: Vec<Layer> = self.layers.iter().map(|p| p.layer.clone()).collect();
        let bg = rgb(self.compose_bg);
        if self.composed.as_ref().is_some_and(|(l, b, _)| *l == layers && *b == bg) {
            return;
        }
        let msg = proto::image(&scene::render(&layers, bg)).map_err(|e| format!("{e:?}"));
        self.composed = Some((layers, bg, msg));
    }

    fn compose_preview(&mut self, ui: &egui::Ui, painter: &egui::Painter, rect: Rect, response: &egui::Response) {
        let s = rect.width() / proto::WIDTH as f32;
        for (i, p) in self.layers.iter_mut().enumerate() {
            if p.tex.as_ref().is_some_and(|t| t.0 == p.layer.kind) {
                continue;
            }
            let sp = p.layer.kind.sprite();
            let img = egui::ColorImage::from_rgba_unmultiplied([sp.w, sp.h], sp.rgba.as_flattened());
            let filter = if matches!(p.layer.kind, Kind::Pixels { .. }) {
                TextureOptions::NEAREST
            } else {
                TextureOptions::LINEAR
            };
            let size = vec2(sp.w as f32, sp.h as f32);
            p.tex = Some((
                p.layer.kind.clone(),
                size,
                ui.ctx().load_texture(format!("layer{i}"), img, filter),
            ));
        }
        let to_display = |p: Pos2| ((p - rect.min) / s).to_pos2();
        let to_screen = |r: Rect| Rect::from_min_max(rect.min + r.min.to_vec2() * s, rect.min + r.max.to_vec2() * s);
        // The handle stays on the preview, also when the layer is partly off the screen.
        let handle = |p: &Placed| {
            let c = to_screen(p.rect()).max.min(rect.max - Vec2::splat(theme::HANDLE / 2.0));
            Rect::from_center_size(c, Vec2::splat(theme::HANDLE))
        };

        if (response.drag_started() || response.clicked())
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            let sel = self.selected.and_then(|i| self.layers.get(i));
            if response.drag_started()
                && let Some(p) = sel.filter(|p| handle(p).contains(origin))
            {
                self.drag = Some(Drag::Resize {
                    kind: p.layer.kind.clone(),
                    from: p.size().y as usize,
                    y: to_display(origin).y,
                });
            } else {
                let at = to_display(origin);
                self.selected = self.layers.iter().rposition(|p| p.rect().contains(at));
                self.drag = None;
                if response.drag_started()
                    && let Some(i) = self.selected
                {
                    self.drag = Some(Drag::Move(at - self.layers[i].rect().min));
                }
            }
        }
        if response.dragged()
            && let (Some(i), Some(pointer)) = (self.selected, response.interact_pointer_pos())
            && let Some(p) = self.layers.get_mut(i)
        {
            let at = to_display(pointer);
            match &self.drag {
                Some(Drag::Move(grab)) => {
                    // A part of the layer stays on the screen, so that it can be moved back.
                    let (min, size) = (at - *grab, p.size());
                    let keep = 16.0;
                    p.layer.x = min.x.round().clamp(keep - size.x, proto::WIDTH as f32 - keep) as i32;
                    p.layer.y = min.y.round().clamp(keep - size.y, proto::HEIGHT as f32 - keep) as i32;
                }
                Some(Drag::Resize { kind, from, y }) => {
                    let mut k = kind.clone();
                    k.set_height(*from as f32 + at.y - y, *from);
                    p.layer.kind = k;
                }
                None => {}
            }
        }
        if response.drag_stopped() {
            self.drag = None;
        }

        painter.rect_filled(rect, 0.0, self.compose_bg);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        for p in &self.layers {
            if let Some((_, _, tex)) = &p.tex {
                painter.image(tex.id(), to_screen(p.rect()), uv, Color32::WHITE);
            }
        }
        if let Some(p) = self.selected.and_then(|i| self.layers.get(i)) {
            let stroke = Stroke::new(2.0, theme::command());
            painter.rect_stroke(to_screen(p.rect()), 0.0, stroke, egui::StrokeKind::Outside);
            painter.rect_filled(
                Rect::from_center_size(handle(p).center(), Vec2::splat(theme::SPACE_4)),
                theme::radius_control(),
                theme::command(),
            );
        }
        if self.layers.is_empty() {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Add text, an emote or your drawing below",
                egui::FontId::proportional(theme::TYPE_BODY),
                theme::muted(),
            );
        }
    }

    fn compose_editor(&mut self, ui: &mut egui::Ui) {
        row(ui, "Add", |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Text").clicked() {
                    self.add_layer(Kind::Text {
                        text: "Text".into(),
                        size: 96,
                        color: rgb(self.fg),
                    });
                }
                if ui.button(format!("Emote: {}", EMOTES[self.emote].name)).clicked() {
                    self.add_layer(emote_kind(self.emote));
                }
                if ui.button("Drawing").clicked() {
                    let (w, h) = self.grid;
                    self.add_layer(Kind::Pixels {
                        w,
                        h,
                        px: self.pixels.clone(),
                        clear: self.pixel_bg,
                        scale: (proto::HEIGHT as usize / 2 / h).max(1) as u16,
                    });
                }
            });
        });
        row(ui, "Background", |ui| {
            ui.color_edit_button_srgba(&mut self.compose_bg);
        });
        let Some(i) = self.selected.filter(|&i| i < self.layers.len()) else {
            ui.label(theme::caption(
                "Tap a layer on the preview to select it. Drag it to move it. Drag its corner to change the size.",
            ));
            return;
        };
        match &mut self.layers[i].layer.kind {
            Kind::Text { text, size, color: c } => {
                ui.add(
                    egui::TextEdit::multiline(text)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("Text"),
                );
                row(ui, "Size", |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 96.0).max(80.0);
                    ui.add(egui::Slider::new(size, 8..=480).suffix(" px"));
                });
                row(ui, "Colour", |ui| {
                    let mut c32 = color(*c);
                    if ui.color_edit_button_srgba(&mut c32).changed() {
                        *c = rgb(c32);
                    }
                });
            }
            Kind::Pixels { scale, .. } => {
                row(ui, "Size", |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 96.0).max(80.0);
                    ui.add(egui::Slider::new(scale, 1..=scene::MAX_SCALE).suffix(" ×"));
                });
            }
        }
        row(ui, "Layer", |ui| {
            if ui.button("To front").clicked() {
                let p = self.layers.remove(i);
                self.layers.push(p);
                self.selected = Some(self.layers.len() - 1);
            }
            if ui.button("Delete").clicked() {
                self.layers.remove(i);
                self.selected = None;
            }
        });
    }

    /// A sent TEXT goes to the front of the history; an equal older entry goes away.
    fn remember_text(&mut self, frame: &[u8]) {
        let Some((proto::TEXT, p)) = proto::unframe(frame) else {
            return;
        };
        self.history.retain(|h| h != p);
        self.history.insert(0, p.to_vec());
        self.history.truncate(HISTORY_MAX);
        save_history(&self.history_path(), &self.history);
    }

    fn add_step(&mut self, tab: Tab, label: &str) {
        self.seq_error = None;
        let frame = match self.frame_for(tab) {
            Some(Ok(f)) => f,
            Some(Err(e)) => return self.seq_error = Some(e),
            None => return self.seq_error = Some(format!("The {label} tab has nothing to add.")),
        };
        if self.seq.len() >= sequence::MAX_STEPS {
            return self.seq_error = Some(format!("A sequence has {} screens at most.", sequence::MAX_STEPS));
        }
        let Some((kind, payload)) = proto::unframe(&frame) else {
            return;
        };
        let step = Step {
            kind,
            payload: payload.to_vec(),
            hold_ms: 5000,
            transition: Transition::Fade,
            transition_ms: 600,
        };
        self.seq.push(SeqItem::new(step));
        self.seq_selected = Some(self.seq.len() - 1);
        self.seq_changed();
    }

    /// The steps changed: the preview starts again.
    fn seq_changed(&mut self) {
        self.seq_play = None;
        self.seq_shown = None;
        self.seq_cache.clear();
        self.seq_status = None;
    }

    fn decoded(&mut self, i: usize) -> Option<Arc<Decoded>> {
        let it = self.seq.get_mut(i)?;
        it.decoded
            .get_or_insert_with(|| sequence::decode_step(it.step.kind, &it.step.payload).map(Arc::new))
            .clone()
    }

    fn seq_frame(&mut self, step: usize, frame: usize) -> Option<Arc<image::RgbaImage>> {
        if let Some((_, img)) = self.seq_cache.iter().find(|(k, _)| *k == (step, frame)) {
            return Some(img.clone());
        }
        let img = Arc::new(self.decoded(step)?.render(frame));
        self.seq_cache.push(((step, frame), img.clone()));
        if self.seq_cache.len() > SEQ_CACHE {
            self.seq_cache.remove(0);
        }
        Some(img)
    }

    fn upload(&mut self, ctx: &egui::Context, img: &image::RgbaImage) {
        let ci = color_image(img);
        match &mut self.seq_tex {
            Some(t) => t.set(ci, TextureOptions::LINEAR),
            None => self.seq_tex = Some(ctx.load_texture("sequence", ci, TextureOptions::LINEAR)),
        }
    }

    /// The sequence in `rect`: the selected screen, or the playing sequence with its transitions and animations.
    fn draw_sequence(&mut self, ui: &egui::Ui, painter: &egui::Painter, rect: Rect) {
        let ctx = ui.ctx().clone();
        for (i, it) in self.seq.iter_mut().enumerate() {
            if it.thumb.is_none() {
                let img = sequence::screen(it.step.kind, &it.step.payload, THUMB.0, THUMB.1);
                it.thumb = Some(ctx.load_texture(format!("step{i}"), color_image(&img), TextureOptions::LINEAR));
            }
        }
        painter.rect_filled(rect, 0.0, Color32::BLACK);
        let n = self.seq.len();
        if n == 0 {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Add screens from the other tabs below",
                egui::FontId::proportional(theme::TYPE_BODY),
                theme::muted(),
            );
            return;
        }
        let now = ui.input(|i| i.time);
        let (view, paused) = match &mut self.seq_play {
            Some(p) => {
                p.quick = !self.seq_real;
                p.random = self.seq_random;
                (p.view(&self.seq, now), p.paused())
            }
            None => {
                let step = self.seq_selected.unwrap_or(0).min(n - 1);
                (
                    Some(View::Hold {
                        step,
                        elapsed: 0.0,
                        hold: 0.0,
                    }),
                    true,
                )
            }
        };
        match view {
            Some(View::Hold { step, elapsed, hold }) => {
                let d = self.decoded(step);
                let frame = d.as_ref().map_or(0, |d| d.frame_at(elapsed));
                if self.seq_shown != Some((step, frame))
                    && let Some(img) = self.seq_frame(step, frame)
                {
                    self.upload(&ctx, &img);
                    self.seq_shown = Some((step, frame));
                }
                if !paused {
                    let mut wait = hold - elapsed;
                    if let Some(next) = d.and_then(|d| d.next_frame_in(elapsed)) {
                        wait = wait.min(next);
                    }
                    ctx.request_repaint_after(Duration::from_secs_f64(wait.max(0.005)));
                }
                self.seq_status = self.seq_play.is_some().then(|| {
                    let part = if hold > 0.0 { (elapsed / hold) as f32 } else { 0.0 };
                    (format!("Screen {} of {n}", step + 1), part)
                });
            }
            Some(View::Transition {
                from,
                to,
                kind,
                t,
                from_elapsed,
            }) => {
                let last = self.decoded(from).map_or(0, |d| d.frame_at(from_elapsed));
                if let (Some(a), Some(b)) = (self.seq_frame(from, last), self.seq_frame(to, 0)) {
                    self.upload(&ctx, &sequence::transition(kind, &a, &b, t));
                    self.seq_shown = None;
                }
                if !paused {
                    ctx.request_repaint();
                }
                self.seq_status = Some((format!("{} to screen {}", kind.name(), to + 1), 1.0));
            }
            None => {}
        }
        if let Some(tex) = &self.seq_tex {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    fn start_preview(&mut self, now: f64) {
        self.seq_play = Some(Player::new(self.seq.len(), self.seq_random, !self.seq_real, now));
        self.seq_shown = None;
    }

    /// Play, Previous, Pause, Next, Stop, the time mode, Full screen and the progress.
    fn player_controls(&mut self, ui: &mut egui::Ui, full: bool) {
        let now = ui.input(|i| i.time);
        let empty = self.seq.is_empty();
        ui.horizontal_wrapped(|ui| {
            let mut stop = false;
            match &mut self.seq_play {
                None => {
                    if ui.add_enabled(!empty, egui::Button::new("▶ Play")).clicked() {
                        self.start_preview(now);
                    }
                }
                Some(p) => {
                    if ui.button("⏮").on_hover_text("Previous screen").clicked() {
                        p.back(&self.seq, now);
                    }
                    if p.paused() {
                        if ui.button("▶ Resume").clicked() {
                            p.resume(now);
                        }
                    } else if ui.button("⏸ Pause").clicked() {
                        p.pause(now);
                    }
                    if ui.button("⏭").on_hover_text("Next screen").clicked() {
                        p.skip(&self.seq, now);
                    }
                    stop = ui.button("⏹ Stop").clicked();
                }
            }
            if stop {
                self.seq_play = None;
                self.seq_shown = None;
                self.seq_status = None;
            }
            ui.checkbox(&mut self.seq_real, "Real times")
                .on_hover_text("Off: each screen 2 s at most, to see the transitions quickly.");
            if full {
                if ui.button("Close").clicked() {
                    self.seq_full = false;
                }
            } else if ui.add_enabled(!empty, egui::Button::new("Full screen")).clicked() {
                self.seq_full = true;
                if self.seq_play.is_none() {
                    self.start_preview(now);
                }
            }
        });
        if let Some((text, part)) = &self.seq_status {
            ui.add(egui::ProgressBar::new(*part).text(text.as_str()));
        }
    }

    /// The sequence as large as the window allows, with the controls below. Back or Close ends it.
    fn sequence_full_screen(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::BLACK).inner_margin(theme::EDGE))
            .show(ui, |ui| {
                let avail = ui.available_rect_before_wrap();
                let controls = 2.0 * theme::CONTROL_HEIGHT + theme::SPACE_6;
                let area = Rect::from_min_max(avail.min, pos2(avail.max.x, (avail.max.y - controls).max(avail.min.y)));
                let ratio = proto::HEIGHT as f32 / proto::WIDTH as f32;
                let w = area.width().min(area.height() / ratio);
                let rect = Rect::from_center_size(area.center(), vec2(w, w * ratio));
                self.draw_sequence(ui, &ui.painter_at(rect), rect);
                let below = Rect::from_min_max(pos2(avail.min.x, area.max.y + theme::SPACE_2), avail.max);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(below));
                self.player_controls(&mut c, true);
            });
    }

    fn sequence_editor(&mut self, ui: &mut egui::Ui) {
        row(ui, "Add", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in [
                    (Tab::Text, "Text"),
                    (Tab::Pixel, "Pixel"),
                    (Tab::Emotes, "Emote"),
                    (Tab::Image, "Image"),
                    (Tab::Compose, "Compose"),
                ] {
                    if ui.button(label).clicked() {
                        self.add_step(tab, label);
                    }
                }
            });
        });
        ui.label(theme::caption("Each button adds the content of that tab as it is now."));
        if let Some(e) = &self.seq_error {
            ui.label(RichText::new(format!("⚠ {e}")).color(theme::warning()));
        }
        row(ui, "Order", |ui| {
            theme::segmented(ui, &mut self.seq_random, &[(false, "In order"), (true, "Random")]);
        });
        self.player_controls(ui, false);

        enum Op {
            Up(usize),
            Down(usize),
            Remove(usize),
        }
        let mut op = None;
        let n = self.seq.len();
        for (i, it) in self.seq.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                let (r, resp) = ui.allocate_exact_size(vec2(80.0, 48.0), Sense::click());
                if let Some(tex) = &it.thumb {
                    ui.painter().image(
                        tex.id(),
                        r,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                let stroke = if self.seq_selected == Some(i) {
                    Stroke::new(3.0, theme::command())
                } else {
                    Stroke::new(1.0, theme::hairline())
                };
                ui.painter().rect_stroke(r, 0.0, stroke, egui::StrokeKind::Inside);
                if resp.clicked() {
                    self.seq_selected = Some(i);
                    self.seq_play = None;
                    self.seq_status = None;
                }
                let s = &mut it.step;
                let mut secs = f64::from(s.hold_ms) / 1000.0;
                let hold = egui::DragValue::new(&mut secs)
                    .range(0.5..=86_400.0)
                    .speed(0.1)
                    .max_decimals(1)
                    .suffix(" s");
                if ui.add(hold).on_hover_text("Time on the screen").changed() {
                    s.hold_ms = (secs * 1000.0) as u32;
                }
                egui::ComboBox::from_id_salt(("transition", i))
                    .selected_text(s.transition.name())
                    .show_ui(ui, |ui| {
                        for t in Transition::ALL {
                            ui.selectable_value(&mut s.transition, t, t.name());
                        }
                    });
                ui.add(
                    egui::DragValue::new(&mut s.transition_ms)
                        .range(sequence::TRANSITION_MS)
                        .speed(10)
                        .suffix(" ms"),
                )
                .on_hover_text("Time of the transition to this screen");
                if ui.add_enabled(i > 0, egui::Button::new("↑")).clicked() {
                    op = Some(Op::Up(i));
                }
                if ui.add_enabled(i + 1 < n, egui::Button::new("↓")).clicked() {
                    op = Some(Op::Down(i));
                }
                if ui.button("✕").clicked() {
                    op = Some(Op::Remove(i));
                }
            });
        }
        if let Some(op) = op {
            match op {
                Op::Up(i) => self.seq.swap(i, i - 1),
                Op::Down(i) => self.seq.swap(i, i + 1),
                Op::Remove(i) => {
                    self.seq.remove(i);
                }
            }
            self.seq_selected = None;
            self.seq_changed();
        }

        theme::section(ui, "Presets");
        row(ui, "Name", |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.seq_name).hint_text("Lunch break"));
            let can = !self.seq_name.trim().is_empty() && !self.seq.is_empty();
            if ui.add_enabled(can, egui::Button::new("Save")).clicked() {
                self.save_preset();
            }
        });
        let mut load = None;
        let mut delete = None;
        for name in &self.presets {
            ui.horizontal(|ui| {
                ui.label(name);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Delete").clicked() {
                        delete = Some(name.clone());
                    }
                    if ui.button("Load").clicked() {
                        load = Some(name.clone());
                    }
                });
            });
        }
        if let Some(name) = load {
            self.load_preset(&name);
        }
        if let Some(name) = delete {
            let _ = std::fs::remove_file(preset_path(&self.presets_dir(), &name));
            self.presets = list_presets(&self.presets_dir());
        }
        ui.label(theme::caption(
            "The presets stay on this device. The DoorMoji cannot play a sequence before a firmware update.",
        ));
    }

    fn save_preset(&mut self) {
        let seq = Sequence {
            name: self.seq_name.trim().into(),
            random: self.seq_random,
            steps: self.seq.iter().map(|i| i.step.clone()).collect(),
        };
        let dir = self.presets_dir();
        let r = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(preset_path(&dir, &seq.name), seq.encode()));
        self.seq_error = r.err().map(|e| format!("The preset is not saved: {e}"));
        self.presets = list_presets(&dir);
    }

    fn load_preset(&mut self, name: &str) {
        let data = std::fs::read(preset_path(&self.presets_dir(), name)).ok();
        let Some(seq) = data.as_deref().and_then(Sequence::decode) else {
            self.seq_error = Some(format!("The preset {name} cannot be read."));
            return;
        };
        self.seq = seq.steps.into_iter().map(SeqItem::new).collect();
        self.seq_random = seq.random;
        self.seq_name = seq.name;
        self.seq_selected = None;
        self.seq_changed();
        self.seq_error = None;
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

fn color_image(img: &image::RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

/// The file of a preset: the name with only letters, digits, space, `-` and `_`.
fn preset_path(dir: &std::path::Path, name: &str) -> PathBuf {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    dir.join(format!("{stem}.dmseq"))
}

fn list_presets(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            (p.extension()? == "dmseq").then(|| p.file_stem()?.to_str().map(String::from))?
        })
        .collect();
    names.sort();
    names
}

/// The history file: for each entry the length (u32 LE), then the TEXT payload.
fn load_history(path: &std::path::Path) -> Vec<Vec<u8>> {
    let data = std::fs::read(path).unwrap_or_default();
    let mut rest = data.as_slice();
    let mut out = Vec::new();
    while let Some((len, tail)) = rest.split_first_chunk::<4>() {
        let len = u32::from_le_bytes(*len) as usize;
        let Some(p) = tail.get(..len) else { break };
        if proto::parse_text(p).is_some() && out.len() < HISTORY_MAX {
            out.push(p.to_vec());
        }
        rest = &tail[len..];
    }
    out
}

fn save_history(path: &std::path::Path, history: &[Vec<u8>]) {
    let mut data = Vec::new();
    for p in history {
        data.extend_from_slice(&(p.len() as u32).to_le_bytes());
        data.extend_from_slice(p);
    }
    let dir = path.parent().unwrap_or(path);
    if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(path, data)) {
        log::warn!("history not saved: {e}");
    }
}

fn emote_kind(i: usize) -> Kind {
    Kind::Pixels {
        w: emotes::SIZE,
        h: emotes::SIZE,
        px: EMOTES[i].pixels(),
        clear: 0,
        scale: 8,
    }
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

    #[test]
    fn history_file_and_preset_names() {
        let dir = std::env::temp_dir().join(format!("doormoji-test-{}", std::process::id()));
        let path = dir.join("history.bin");
        let text = |t: &str| {
            let f = proto::text(&proto::Text {
                text: t,
                fg: [1; 3],
                bg: [2; 3],
                size: 96,
                scroll: false,
            });
            proto::unframe(&f).unwrap().1.to_vec()
        };
        let h = vec![text("Back soon"), text("Busy\nreally")];
        save_history(&path, &h);
        assert_eq!(load_history(&path), h);
        // A cut file keeps the complete entries.
        let data = std::fs::read(&path).unwrap();
        std::fs::write(&path, &data[..data.len() - 2]).unwrap();
        assert_eq!(load_history(&path), h[..1]);
        assert!(load_history(&dir.join("missing")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(preset_path(&dir, "Lunch/../x?"), dir.join("Lunch____x_.dmseq"));
        assert_eq!(preset_path(&dir, "Mittag Pause-2"), dir.join("Mittag Pause-2.dmseq"));
    }
}
