//! The interface. Three pages in a bottom navigation: Screen (make one screen and send it), Sequence (screens one
//! after the other) and Settings. DESIGN.md gives the layout.

mod screen;
mod sequence_page;
pub mod theme;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use egui::{Color32, RichText, TextureHandle, TextureOptions, Vec2, vec2};

use crate::i18n::{self, Lang, tr, trf};
use crate::link::{Conn, Shared};
use crate::media::{self, Fit, Loaded};
use crate::proto::{self, Rgb};
use crate::scene::{Kind, Layer};
use crate::sequence::{Decoded, Player, Step};
use crate::store;
use theme::{Icon, Look};

/// What the platform does for the interface.
pub enum Action {
    BleConnect,
    BleDisconnect,
    BleSend(Vec<u8>),
    /// Open the file picker; the bytes come back to [`Studio::image_bytes`].
    PickImage,
    /// The browser version: connect to the display that served the page, and send a frame to it.
    WebConnect,
    WebSend(Vec<u8>),
}

/// The system that runs the interface.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Platform {
    /// Bluetooth and the file picker.
    Android,
    /// The test bench: the simulator, files by path or drop.
    Desktop,
    /// In the browser, from the web server of the display: HTTP and the file picker.
    Web,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Transport {
    Bluetooth,
    Simulator,
    Web,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub look: Look,
    pub transport: Transport,
    pub simulator: String,
    pub brightness: u8,
    pub lang: Lang,
    /// Connect again after a lost link, and at the start when a display was connected before (`known`).
    pub auto: bool,
    pub known: bool,
    /// The labels of the quick statuses that this app sent to the display; empty: the built-in one.
    pub labels: [String; proto::PRESETS],
    /// The last colour calibration that this app sent (`proto::calib`).
    pub calib: [u8; 6],
}

/// The built-in quick statuses of the firmware (`DM_QUICK_STATUSES`).
const BUILT_IN: [&str; proto::PRESETS] = ["Come in", "Busy", "Do not disturb", "Back soon", "Away", "In a meeting"];

/// The waits before each automatic connection attempt (s); the last one repeats.
const RECONNECT: [f64; 6] = [0.5, 2.0, 5.0, 10.0, 30.0, 60.0];

impl Settings {
    /// A small `key=value` file. Unknown or bad lines keep the default.
    fn load(path: &Path, default: Settings) -> Settings {
        let mut s = default;
        let text = store::read(path)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            match (k, v) {
                ("look", "dark") => s.look = Look::Dark,
                ("look", "bright") => s.look = Look::Bright,
                ("look", "glass") => s.look = Look::Glass,
                ("transport", "bluetooth") => s.transport = Transport::Bluetooth,
                ("transport", "simulator") => s.transport = Transport::Simulator,
                ("simulator", a) if !a.is_empty() => s.simulator = a.into(),
                ("brightness", b) => s.brightness = b.parse().unwrap_or(s.brightness),
                ("lang", "en") => s.lang = Lang::En,
                ("lang", "de") => s.lang = Lang::De,
                ("auto", v) => s.auto = v == "1",
                ("known", v) => s.known = v == "1",
                ("calib", v) => {
                    let n: Vec<u8> = v.split(',').filter_map(|x| x.parse().ok()).collect();
                    if let Ok(c) = <[u8; 6]>::try_from(n)
                        && proto::calib(c).is_some()
                    {
                        s.calib = c;
                    }
                }
                (k, v) if k.starts_with("label") => {
                    if let Some(l) = k[5..].parse::<usize>().ok().and_then(|i| s.labels.get_mut(i)) {
                        *l = v.chars().filter(|c| !c.is_control()).collect();
                    }
                }
                _ => {}
            }
        }
        s
    }

    fn save(&self, path: &Path) {
        let look = match self.look {
            Look::Dark => "dark",
            Look::Bright => "bright",
            Look::Glass => "glass",
        };
        let transport = match self.transport {
            Transport::Bluetooth => "bluetooth",
            Transport::Simulator => "simulator",
            Transport::Web => "web",
        };
        let lang = if self.lang == Lang::De { "de" } else { "en" };
        let mut text = format!(
            "look={look}\ntransport={transport}\nsimulator={}\nbrightness={}\nlang={lang}\nauto={}\nknown={}\n",
            self.simulator,
            self.brightness,
            u8::from(self.auto),
            u8::from(self.known)
        );
        let c = self.calib.map(|v| v.to_string()).join(",");
        text += &format!("calib={c}\n");
        for (i, l) in self.labels.iter().enumerate() {
            text += &format!("label{i}={l}\n");
        }
        if let Err(e) = store::write(path, text.as_bytes()) {
            log::warn!("settings not saved: {e}");
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Screen,
    Sequence,
    Settings,
}

/// The ways to make the screen of the Screen page.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Text,
    Pixel,
    Image,
    Layers,
}

const HISTORY_MAX: usize = 20;
/// How long a notice ("Added as screen 3") stays in the action bar (s).
const NOTICE_TIME: f64 = 4.0;

/// A step of the sequence, its thumbnail and its decoded content (None in the option: damaged payload).
struct SeqItem {
    step: Step,
    /// The screen as the Screen page made it (layers, pixels), for Edit. None: from a preset file.
    saved: Option<crate::scene::Saved>,
    thumb: Option<TextureHandle>,
    decoded: Option<Option<Arc<Decoded>>>,
}

impl SeqItem {
    fn new(step: Step) -> Self {
        SeqItem {
            step,
            saved: None,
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

/// A layer of the Layers mode and its texture for the preview, made from `kind`.
struct Placed {
    layer: Layer,
    tex: Option<(Kind, Vec2, TextureHandle)>,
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

/// The pixel canvas before a change: grid, pixels and background index.
type Undo = ((usize, usize), Vec<u8>, u8);

pub struct Studio {
    shared: Arc<Shared>,
    settings: Settings,
    settings_path: PathBuf,
    platform: Platform,
    installed: Option<Look>,
    page: Page,
    mode: Mode,
    /// The button that waits for its second tap, and the time of the first tap.
    confirm: Option<(String, f64)>,
    /// A short message in the action bar: ok, text, time.
    notice: Option<(bool, String, f64)>,

    text: String,
    text_size: u16,
    fg: Color32,
    bg: Color32,
    scroll: bool,
    /// TEXT payloads, the newest first.
    history: Vec<Vec<u8>>,

    grid: (usize, usize),
    pixels: Vec<u8>,
    pen: u8,
    pixel_bg: u8,
    tool: Tool,
    undo: Vec<Undo>,

    picked_bytes: Option<Arc<Vec<u8>>>,
    picked: Option<Loaded>,
    frames: Vec<TextureHandle>,
    loading: Option<Receiver<Result<Loaded, String>>>,
    image_error: Option<String>,
    fit: Fit,
    image_bg: Color32,
    path: String,

    layers: Vec<Placed>,
    selected: Option<usize>,
    drag: Option<Drag>,
    compose_bg: Color32,
    /// The message of the layers and the layers that it shows. It is made again only when no pointer is down.
    composed: Option<Composed>,
    picking_emote: bool,
    /// The group that the emote gallery shows.
    emote_group: &'static str,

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
    presets: Vec<String>,
    /// The saved screens of the Screen page, and the name to save the screen as.
    screen_presets: Vec<String>,
    screen_name: String,

    /// The two effects above the screen: id and amount (1 to 10). The second is used only with the first.
    effects: [Option<(u8, u8)>; proto::MAX_EFFECTS],
    /// The effects of the screen preview and of the sequence preview (with its step).
    fx: Option<crate::effects::Clock>,
    seq_fx: Option<(usize, crate::effects::Clock)>,

    new_pin: String,
    new_name: String,
    /// The quick status that the Settings page edits, and the label for it.
    preset_slot: usize,
    preset_label: String,
    /// The step of the sequence that the Screen page edits: Update replaces it.
    editing: Option<usize>,

    /// The user ended the link: no automatic connection until Connect.
    user_offline: bool,
    /// The time of the next automatic connection attempt, and the attempts since the last link.
    retry: Option<f64>,
    attempts: usize,
}

fn rgb(c: Color32) -> Rgb {
    [c.r(), c.g(), c.b()]
}

fn color(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

impl Studio {
    /// `default_simulator`: the address of the simulator from this system (the Android emulator reaches the computer
    /// at 10.0.2.2).
    pub fn new(shared: Arc<Shared>, settings_path: PathBuf, platform: Platform, default_simulator: &str) -> Self {
        let default = Settings {
            look: Look::Dark,
            transport: match platform {
                Platform::Android => Transport::Bluetooth,
                Platform::Desktop => Transport::Simulator,
                Platform::Web => Transport::Web,
            },
            simulator: default_simulator.into(),
            brightness: 200,
            lang: if std::env::var("LANG").is_ok_and(|l| l.starts_with("de")) {
                Lang::De
            } else {
                Lang::En
            },
            auto: true,
            known: false,
            labels: Default::default(),
            calib: proto::CALIB_NEUTRAL,
        };
        let mut settings = Settings::load(&settings_path, default.clone());
        // The simulator is a test bench for the desktop build only.
        settings.transport = default.transport;
        i18n::set(settings.lang);
        let mut studio = Studio {
            shared,
            settings,
            settings_path,
            platform,
            installed: None,
            page: Page::Screen,
            mode: Mode::Text,
            confirm: None,
            notice: None,
            text: "Come in".into(),
            text_size: 96,
            fg: Color32::from_rgb(0xF7, 0xED, 0xDC),
            bg: Color32::from_rgb(0x10, 0x10, 0x0C),
            scroll: false,
            history: Vec::new(),
            grid: (16, 16),
            pixels: vec![0; 256],
            pen: 6,
            pixel_bg: 0,
            tool: Tool::Pen,
            undo: Vec::new(),
            picked_bytes: None,
            picked: None,
            frames: Vec::new(),
            loading: None,
            image_error: None,
            fit: Fit::Fit,
            image_bg: Color32::BLACK,
            path: String::new(),
            layers: Vec::new(),
            selected: None,
            drag: None,
            compose_bg: Color32::from_rgb(0x10, 0x10, 0x0C),
            composed: None,
            picking_emote: false,
            emote_group: crate::emotes::EMOTES[0].group,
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
            presets: Vec::new(),
            screen_presets: Vec::new(),
            screen_name: String::new(),
            effects: [None; proto::MAX_EFFECTS],
            fx: None,
            seq_fx: None,
            new_pin: String::new(),
            new_name: String::new(),
            preset_slot: 0,
            preset_label: String::new(),
            editing: None,
            user_offline: false,
            retry: None,
            attempts: 0,
        };
        studio.history = load_history(&studio.history_path());
        studio.presets = list_presets(&studio.presets_dir(), SEQ_EXT);
        studio.screen_presets = list_presets(&studio.presets_dir(), SCREEN_EXT);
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
        } else if self.picking_emote {
            self.picking_emote = false;
        } else if self.page != Page::Screen {
            self.page = Page::Screen;
        } else {
            return false;
        }
        true
    }

    /// The desktop test bench: opens a view by name (text, effect, pixel, image, layers, emotes, sequence, settings), for
    /// screenshots.
    pub fn bench_view(&mut self, view: &str) {
        self.page = Page::Screen;
        match view {
            "effect" => {
                self.text = "Merry Christmas".into();
                self.set_effect_preset(1);
            }
            "pixel" => self.mode = Mode::Pixel,
            "image" => self.mode = Mode::Image,
            "emotes" => {
                self.mode = Mode::Layers;
                self.picking_emote = true;
                self.emote_group = "Food & drinks";
            }
            "layers" => {
                self.mode = Mode::Layers;
                if self.layers.is_empty() {
                    self.add_layer(Kind::Text {
                        text: "Back soon".into(),
                        size: 110,
                        color: rgb(self.fg),
                    });
                    self.layers[0].layer.y = 60;
                    self.add_layer(screen::emote_kind(0));
                    self.layers[1].layer.y = 230;
                }
            }
            "sequence" => {
                self.page = Page::Sequence;
                if self.seq.is_empty() {
                    for (text, emote) in [(Some("Back soon"), None), (None, Some(0)), (Some("Busy"), None)] {
                        let frame = match (text, emote) {
                            (Some(t), _) => proto::text(&proto::Text {
                                text: t,
                                fg: rgb(self.fg),
                                bg: rgb(self.bg),
                                size: 120,
                                scroll: false,
                            }),
                            (_, Some(e)) => proto::image(&crate::emotes::EMOTES[e].image()).unwrap_or_default(),
                            _ => continue,
                        };
                        if let Some((kind, payload)) = proto::unframe(&frame) {
                            self.seq.push(SeqItem::new(Step {
                                kind,
                                payload: payload.to_vec(),
                                hold_ms: 5000,
                                transition: crate::sequence::Transition::FlipClock,
                                transition_ms: 800,
                            }));
                        }
                    }
                }
            }
            "settings" => self.page = Page::Settings,
            _ => self.mode = Mode::Text,
        }
    }

    /// An image file from the picker (Android) or a dropped file (desktop).
    pub fn image_bytes(&mut self, bytes: Vec<u8>) {
        self.picked_bytes = Some(Arc::new(bytes));
        self.page = Page::Screen;
        self.mode = Mode::Image;
        self.reload_image();
    }

    fn reload_image(&mut self) {
        let Some(bytes) = self.picked_bytes.clone() else { return };
        let (fit, bg) = (self.fit, rgb(self.image_bg));
        let (tx, rx) = channel();
        let shared = self.shared.clone();
        let load = move || {
            let _ = tx.send(media::load(&bytes, fit, bg));
            // Wakes the interface.
            shared.update(|_| {});
        };
        // The browser has no threads: there the interface waits for the image.
        if self.platform == Platform::Web {
            load();
        } else {
            std::thread::spawn(load);
        }
        self.loading = Some(rx);
        self.image_error = None;
    }

    fn send(&mut self, data: Vec<u8>, actions: &mut Vec<Action>) {
        if self.shared.begin_send(&data) {
            self.transmit(data, actions);
        }
    }

    /// The bytes of one frame to the display. `send` and `begin_frames` mark the send first.
    fn transmit(&mut self, data: Vec<u8>, actions: &mut Vec<Action>) {
        match self.settings.transport {
            Transport::Simulator => self.shared.tcp_send(data),
            Transport::Bluetooth => actions.push(Action::BleSend(data)),
            Transport::Web => actions.push(Action::WebSend(data)),
        }
    }

    fn connect(&mut self, actions: &mut Vec<Action>) {
        self.shared.update(|s| s.message = None);
        match self.settings.transport {
            Transport::Simulator => self.shared.tcp_connect(self.settings.simulator.trim().to_string()),
            Transport::Bluetooth => actions.push(Action::BleConnect),
            Transport::Web => actions.push(Action::WebConnect),
        }
    }

    fn disconnect(&mut self, actions: &mut Vec<Action>) {
        self.user_offline = true;
        self.retry = None;
        self.shared.tcp_disconnect();
        match self.platform {
            Platform::Android => actions.push(Action::BleDisconnect),
            Platform::Web => self.shared.set_conn(Conn::Offline, ""),
            Platform::Desktop => {}
        }
    }

    /// Connects again without a tap: after a lost link, and at the start if a display was connected before. The
    /// waits grow ([`RECONNECT`]), so a display that is off costs little.
    fn auto_connect(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let conn = self.shared.state().conn;
        if conn == Conn::Ready {
            (self.attempts, self.retry, self.user_offline) = (0, None, false);
            if !self.settings.known {
                self.settings.known = true;
                self.settings.save(&self.settings_path);
            }
            return;
        }
        if conn != Conn::Offline || !self.settings.auto || !self.settings.known || self.user_offline {
            self.retry = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        match self.retry {
            None => self.retry = Some(now + RECONNECT[self.attempts.min(RECONNECT.len() - 1)]),
            Some(t) if now >= t => {
                self.retry = None;
                self.attempts += 1;
                self.connect(actions);
            }
            Some(t) => ctx.request_repaint_after(Duration::from_secs_f64((t - now).min(1.0))),
        }
    }

    /// The presets `names` (files with the extension `ext`), each with Load and Delete. Returns the name to load.
    fn preset_list(&mut self, ui: &mut egui::Ui, names: Vec<String>, ext: &str) -> Option<String> {
        let dir = self.presets_dir();
        if names.is_empty() {
            ui.label(theme::caption("No presets yet. The presets stay on this device."));
        }
        let (mut load, mut delete) = (None, None);
        for name in names {
            ui.horizontal(|ui| {
                ui.label(&name);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let id = format!("delete-{ext}-{name}");
                    if self.confirm_button(ui, &id, "Delete the preset", Some(Icon::Trash)) {
                        delete = Some(name.clone());
                    }
                    if ui.button(tr("Load")).clicked() {
                        load = Some(name.clone());
                    }
                });
            });
        }
        if let Some(name) = delete {
            store::remove(&preset_path(&dir, &name, ext));
            self.presets = list_presets(&dir, SEQ_EXT);
            self.screen_presets = list_presets(&dir, SCREEN_EXT);
        }
        load
    }

    fn note(&mut self, ui: &egui::Ui, ok: bool, text: impl Into<String>) {
        self.notice = Some((ok, text.into(), ui.input(|i| i.time)));
    }

    /// True when the button `id` waits for its second tap.
    fn armed(&self, id: &str, now: f64) -> bool {
        self.confirm
            .as_ref()
            .is_some_and(|(c, t)| c == id && now - t < theme::CONFIRM_TIME)
    }

    /// A destructive button: the first tap shows "Confirm?" on the confirm fill, a second tap in 4 s returns true.
    /// `icon`: an icon button at rest, else a text button.
    fn confirm_button(&mut self, ui: &mut egui::Ui, id: &str, label: &str, icon: Option<Icon>) -> bool {
        let now = ui.input(|i| i.time);
        let armed = self.armed(id, now);
        let r = if armed {
            let b = egui::Button::new(RichText::new(tr("Confirm?")).color(Color32::BLACK))
                .fill(theme::confirm_fill())
                .min_size(vec2(0.0, theme::CONTROL_HEIGHT));
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(theme::CONFIRM_TIME));
            ui.add(b).on_hover_text(tr(label))
        } else if let Some(icon) = icon {
            theme::icon_button(ui, icon, label, None)
        } else {
            ui.button(tr(label))
        };
        if r.clicked() {
            if armed {
                self.confirm = None;
                return true;
            }
            self.confirm = Some((id.into(), now));
        }
        false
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
        // The next frame of a sequence, after the RESULT OK of the frame before.
        if let Some(next) = self.shared.take_outbox() {
            self.transmit(next, &mut actions);
        }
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
        // The browser reads a dropped file only asynchronously: web.rs gives it to `image_bytes`.
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(f) = ctx.input(|i| i.raw.dropped_files.first().cloned()) {
            let bytes = f.bytes().ok().or_else(|| std::fs::read(f.path()).ok());
            if let Some(b) = bytes {
                self.image_bytes(b);
            }
        }

        self.auto_connect(ctx, &mut actions);
        self.refresh_composed(ctx);
        if self.seq_full && self.page == Page::Sequence && !self.seq.is_empty() {
            self.sequence_full_screen(ui);
            return actions;
        }
        self.seq_full = false;
        self.bar(ui, &mut actions);
        self.nav(ui);
        match self.page {
            Page::Screen => {
                self.screen_actions(ui, &mut actions);
                self.screen_page(ui, &mut actions);
            }
            Page::Sequence => {
                self.sequence_actions(ui, &mut actions);
                self.sequence_page(ui);
            }
            Page::Settings => self.settings_page(ui, &mut actions),
        }
        if self.shared.state().sending.is_some() || self.loading.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        actions
    }

    /// The top bar: the link state and the name of the display at the left, Connect or Disconnect at the right.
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
                            (trf("Sending {} %", &[&(done * 100 / total.max(1))]), theme::command())
                        }
                        (Conn::Ready, None) => ("Connected".into(), theme::engaged()),
                        (Conn::Scanning, _) => ("Searching".into(), theme::caution()),
                        (Conn::Connecting, _) => ("Connecting".into(), theme::caution()),
                        (Conn::Pairing, _) => ("Pairing".into(), theme::caution()),
                        (Conn::Offline, _) if self.retry.is_some() => ("Reconnecting".into(), theme::caution()),
                        (Conn::Offline, _) => ("Offline".into(), theme::muted()),
                    };
                    theme::chip(ui, &word, c);
                    // The button first; the name of the display gets the remaining width.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if conn == Conn::Offline {
                            if ui.add(theme::primary("Connect")).clicked() {
                                (self.user_offline, self.attempts) = (false, 0);
                                self.connect(actions);
                            }
                        } else if ui.button(tr("Disconnect")).clicked() {
                            self.disconnect(actions);
                        }
                        let name = if peer.is_empty() {
                            match conn {
                                Conn::Offline => tr("No display").to_string(),
                                _ => String::new(),
                            }
                        } else {
                            peer
                        };
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(theme::caption(name)).truncate());
                        });
                    });
                });
            });
    }

    /// The bottom navigation: Screen, Sequence, Settings.
    fn nav(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("nav")
            .exact_size(theme::NAV_HEIGHT)
            .frame(egui::Frame::new().fill(theme::surface()))
            .show(ui, |ui| {
                let pages = [
                    (Page::Screen, Icon::Screen, "Screen"),
                    (Page::Sequence, Icon::Sequence, "Sequence"),
                    (Page::Settings, Icon::Settings, "Settings"),
                ];
                let w = (ui.available_width() / pages.len() as f32).floor();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for (page, icon, label) in pages {
                        if theme::nav_item(ui, w, icon, label, self.page == page).clicked() {
                            self.page = page;
                            self.picking_emote = false;
                        }
                    }
                });
            });
    }

    /// The primary button of an action bar, enabled with a link (Connect is at the top right). True: send now.
    fn send_button(&mut self, ui: &mut egui::Ui, label: &str, ready_to_send: bool) -> bool {
        let (ready, sending) = {
            let s = self.shared.state();
            (s.conn == Conn::Ready, s.sending.is_some())
        };
        let label = if sending { "Sending…" } else { label };
        let size = vec2(ui.available_width(), theme::CONTROL_HEIGHT);
        ui.add_enabled_ui(ready && ready_to_send && !sending, |ui| {
            ui.add_sized(size, theme::primary(label))
        })
        .inner
        .clicked()
    }

    /// The last result of the link, else a notice of the app. One line above the buttons of the action bar.
    fn status_line(&self, ui: &mut egui::Ui, problem: Option<&str>) {
        let now = ui.input(|i| i.time);
        // Automatic attempts do not show their errors: the bar says Reconnecting.
        let link = self
            .shared
            .state()
            .message
            .clone()
            .filter(|(ok, _)| *ok || self.retry.is_none());
        let notice = self
            .notice
            .as_ref()
            .filter(|(_, _, t)| now - t < NOTICE_TIME)
            .map(|(ok, text, t)| {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(NOTICE_TIME - (now - t)));
                (*ok, text.clone())
            });
        let line = problem.map(|p| (false, p.to_string())).or(notice).or(link);
        if let Some((ok, text)) = line {
            let (c, mark) = if ok {
                (theme::engaged(), "✔")
            } else {
                (theme::warning(), "⚠")
            };
            ui.add(egui::Label::new(RichText::new(format!("{mark} {text}")).color(c)).truncate());
        }
    }

    fn settings_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let before = self.settings.clone();
        let ready = self.shared.state().conn == Conn::Ready;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::surface()).inner_margin(theme::EDGE))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.set_max_width(ui.available_width().min(theme::PAGE_MAX));
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            theme::title(ui, "Settings");
                            theme::group(ui, "Display", |ui| self.display_settings(ui, ready, actions));
                            theme::group(ui, "Screen colours", |ui| self.colour_settings(ui, ready, actions));
                            theme::group(ui, "Quick statuses", |ui| self.quick_statuses(ui, ready, actions));
                            theme::group(ui, "Connection", |ui| {
                                ui.checkbox(&mut self.settings.auto, tr("Connect automatically"));
                                ui.label(theme::caption(
                                    "Connects again when the link is lost, and at the start of the app.",
                                ));
                                if self.settings.transport == Transport::Simulator {
                                    theme::field(ui, "Simulator address", |ui| {
                                        theme::text_line(ui, &mut self.settings.simulator, |t, _| {
                                            t.desired_width(f32::INFINITY)
                                        });
                                    });
                                    ui.label(theme::caption(
                                        "Start sim/build/doormoji-sim of the DoorMoji firmware on the computer.",
                                    ));
                                }
                            });
                            theme::group(ui, "Appearance", |ui| {
                                theme::field(ui, "Theme", |ui| {
                                    theme::tabs(
                                        ui,
                                        &mut self.settings.look,
                                        &[(Look::Dark, "Dark"), (Look::Bright, "Bright"), (Look::Glass, "Glass")],
                                    );
                                });
                                theme::field(ui, "Language", |ui| {
                                    theme::tabs(
                                        ui,
                                        &mut self.settings.lang,
                                        &[(Lang::En, "English"), (Lang::De, "Deutsch")],
                                    );
                                });
                            });
                            theme::group(ui, "About", |ui| {
                                ui.label(theme::caption(trf(
                                    "DoorMoji Studio {} · display {} × {}",
                                    &[&env!("CARGO_PKG_VERSION"), &proto::WIDTH, &proto::HEIGHT],
                                )));
                            });
                        });
                    });
                });
            });
        if before.lang != self.settings.lang {
            i18n::set(self.settings.lang);
        }
        if before != self.settings {
            self.settings.save(&self.settings_path);
        }
    }

    /// The colour calibration of the panel. The display shows each change when the slider is released.
    fn colour_settings(&mut self, ui: &mut egui::Ui, ready: bool, actions: &mut Vec<Action>) {
        ui.label(theme::caption(
            "Each panel drifts in its own way. If grey is not grey, decrease the gain of the colour that is too strong.",
        ));
        const NAMES: [&str; 6] = ["Saturation", "Contrast", "Gamma", "Red", "Green", "Blue"];
        let mut send = false;
        let width = (ui.available_width() - 96.0).max(80.0);
        for (i, name) in NAMES.iter().enumerate() {
            theme::field(ui, name, |ui| {
                ui.spacing_mut().slider_width = width;
                let r = ui.add_enabled(
                    ready,
                    egui::Slider::new(&mut self.settings.calib[i], proto::CALIB_MIN[i]..=proto::CALIB_MAX[i])
                        .suffix(" %"),
                );
                send |= r.drag_stopped() || (r.changed() && !r.dragged());
            });
        }
        if ui
            .add_enabled(
                ready && self.settings.calib != proto::CALIB_NEUTRAL,
                egui::Button::new(tr("Reset")),
            )
            .clicked()
        {
            self.settings.calib = proto::CALIB_NEUTRAL;
            send = true;
        }
        if send
            && ready
            && let Some(f) = proto::calib(self.settings.calib)
        {
            self.send(f, actions);
        }
    }

    /// Name, brightness and PIN of the display.
    fn display_settings(&mut self, ui: &mut egui::Ui, ready: bool, actions: &mut Vec<Action>) {
        if !ready {
            ui.label(theme::caption("Connect to a DoorMoji to change these values."));
        }
        theme::field(ui, "Name", |ui| {
            ui.horizontal(|ui| {
                let peer = self.shared.state().peer.clone();
                theme::text_line(ui, &mut self.new_name, |t, ui| {
                    t.char_limit(proto::NAME_MAX)
                        .hint_text(if peer.is_empty() { "DoorMoji".to_string() } else { peer })
                        .desired_width(theme::room_beside(ui, tr("Rename")))
                });
                let frame = proto::rename(self.new_name.trim());
                if ui
                    .add_enabled(ready && frame.is_some(), egui::Button::new(tr("Rename")))
                    .clicked()
                    && let Some(f) = frame
                {
                    self.new_name.clear();
                    self.send(f, actions);
                }
            });
        });
        ui.label(theme::caption(
            "The name in the Bluetooth list and on the network: 1 to 24 bytes. The app finds the display also with a new name.",
        ));
        theme::field(ui, "Brightness", |ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 72.0).max(80.0);
            let r = ui.add(egui::Slider::new(&mut self.settings.brightness, 0..=255));
            if (r.drag_stopped() || (r.changed() && !r.dragged())) && ready {
                self.send(proto::brightness(self.settings.brightness), actions);
            }
        });
        theme::field(ui, "New PIN of the display", |ui| {
            ui.horizontal(|ui| {
                theme::text_line(ui, &mut self.new_pin, |t, ui| {
                    t.password(true)
                        .char_limit(*proto::PIN_LEN.end())
                        .hint_text(tr("4 to 8 digits"))
                        .desired_width(theme::room_beside(ui, tr("Set")))
                });
                let frame = proto::pin(&self.new_pin);
                if ui
                    .add_enabled(ready && frame.is_some(), egui::Button::new(tr("Set")))
                    .clicked()
                    && let Some(f) = frame
                {
                    self.new_pin.clear();
                    self.send(f, actions);
                }
            });
        });
        ui.label(theme::caption(
            "The PIN protects the Settings page of the touch menu and the web page of the DoorMoji. The old PIN is \
             not necessary.",
        ));
    }

    fn preset_name(&self, i: usize) -> String {
        match self.settings.labels[i].as_str() {
            "" => BUILT_IN[i].into(),
            l => l.into(),
        }
    }

    /// The 6 buttons of the Show page of the touch menu: each one gets the screen of the Screen page and a label.
    fn quick_statuses(&mut self, ui: &mut egui::Ui, ready: bool, actions: &mut Vec<Action>) {
        ui.label(theme::caption(
            "The six buttons of the touch menu and of the web page. Make a screen on the Screen page, then save it \
             here as a quick status.",
        ));
        let names: Vec<String> = (0..proto::PRESETS)
            .map(|i| format!("{}  {}", i + 1, self.preset_name(i)))
            .collect();
        let options: Vec<(usize, &str)> = names.iter().enumerate().map(|(i, n)| (i, n.as_str())).collect();
        let before = self.preset_slot;
        theme::segmented(ui, &mut self.preset_slot, &options);
        if before != self.preset_slot || (self.preset_label.is_empty() && !ui.ctx().text_edit_focused()) {
            self.preset_label = self.settings.labels[self.preset_slot].clone();
        }
        theme::field(ui, "Label", |ui| {
            theme::text_line(ui, &mut self.preset_label, |t, _| {
                t.char_limit(proto::NAME_MAX)
                    .hint_text(BUILT_IN[self.preset_slot])
                    .desired_width(f32::INFINITY)
            });
        });
        let msg = self.message();
        let label = self.preset_label.trim().to_string();
        let frame = match &msg {
            Some(Ok(f)) => proto::unframe(f).and_then(|(kind, p)| proto::preset(self.preset_slot, &label, kind, p)),
            _ => None,
        };
        let too_large = matches!(&msg, Some(Ok(f)) if f.len() > proto::PRESET_MAX + 11);
        ui.add_space(theme::SPACE_2);
        ui.horizontal_wrapped(|ui| {
            let save = ui.add_enabled(
                ready && frame.is_some(),
                theme::primary("Save the Screen page here").min_size(vec2(0.0, theme::CONTROL_HEIGHT)),
            );
            if save.clicked()
                && let Some(f) = frame
            {
                self.settings.labels[self.preset_slot] = label.clone();
                self.send(f, actions);
            }
            let id = format!("preset-reset-{}", self.preset_slot);
            if ui
                .add_enabled_ui(ready, |ui| {
                    self.confirm_button(ui, &id, "Back to the built-in one", None)
                })
                .inner
                && let Some(f) = proto::preset_reset(self.preset_slot)
            {
                self.settings.labels[self.preset_slot].clear();
                self.preset_label.clear();
                self.send(f, actions);
            }
        });
        let hint = if too_large {
            "The screen is too large for a quick status (164 KB). Use a smaller image or fewer colours."
        } else if label.is_empty() {
            "Type a label for the button."
        } else if !matches!(msg, Some(Ok(_))) {
            "The Screen page has no screen yet."
        } else {
            "A tap on the button shows the screen: text, image or layers, with its effects."
        };
        ui.label(theme::caption(hint));
    }
}

fn color_image(img: &image::RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

/// The file extensions of the sequence presets and of the screen presets.
const SEQ_EXT: &str = "dmseq";
const SCREEN_EXT: &str = "dmscr";

/// The file of a preset: the name with only letters, digits, space, `-` and `_`.
fn preset_path(dir: &std::path::Path, name: &str, ext: &str) -> PathBuf {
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
    dir.join(format!("{stem}.{ext}"))
}

fn list_presets(dir: &std::path::Path, ext: &str) -> Vec<String> {
    let mut names: Vec<String> = store::list(dir)
        .into_iter()
        .filter_map(|n| n.strip_suffix(&format!(".{ext}")).map(String::from))
        .collect();
    names.sort();
    names
}

/// The history file: for each entry the length (u32 LE), then the TEXT payload.
fn load_history(path: &std::path::Path) -> Vec<Vec<u8>> {
    let data = store::read(path).unwrap_or_default();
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
    if let Err(e) = store::write(path, &data) {
        log::warn!("history not saved: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Rect, pos2};

    #[test]
    fn a_tap_selects_a_layer() {
        let path = std::env::temp_dir().join(format!("doormoji-tap-{}", std::process::id()));
        let mut studio = Studio::new(Arc::new(Shared::default()), path, Platform::Desktop, "");
        studio.bench_view("layers");
        studio.selected = None;
        let ctx = egui::Context::default();
        // The emote layer is in the middle of the preview of a 420 x 860 phone.
        let at = pos2(210.0, 205.0);
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let frames = [
            vec![egui::Event::PointerMoved(at)],
            vec![],
            vec![],
            vec![press(true)],
            vec![press(false)],
            vec![],
        ];
        for (i, events) in frames.into_iter().enumerate() {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(420.0, 860.0))),
                time: Some(i as f64 * 0.05),
                events,
                ..Default::default()
            };
            ctx.run_ui(raw, |ui| {
                studio.show(ui);
            })
            .textures_delta
            .clear();
        }
        assert_eq!(studio.selected, Some(1));
    }

    #[test]
    fn flood_fills_only_the_connected_area() {
        use screen::flood;
        // 3 x 3 with a wall in the middle column.
        let mut px = vec![0, 1, 0, 0, 1, 0, 0, 1, 0];
        flood(&mut px, (3, 3), 0, 0, 2);
        assert_eq!(px, vec![2, 1, 0, 2, 1, 0, 2, 1, 0]);
    }

    #[test]
    fn effect_slots_make_the_effect_frame() {
        let path = std::env::temp_dir().join(format!("doormoji-fx-{}", std::process::id()));
        let mut studio = Studio::new(Arc::new(Shared::default()), path, Platform::Desktop, "");
        assert!(studio.effect_list().is_empty());
        studio.set_effect_preset(1);
        assert_eq!(studio.effect_list(), vec![(1, 4), (4, 6)]);
        let frame = studio.message().unwrap().unwrap();
        let (kind, p) = proto::unframe(&frame).unwrap();
        assert_eq!(
            (kind, proto::parse_effect(p).unwrap().0),
            (proto::EFFECT, vec![(1, 4), (4, 6)])
        );
        studio.set_effect_preset(0);
        assert_eq!(studio.effect_list(), vec![(1, 6)]);
    }

    #[test]
    fn settings_round_trip() {
        let path = std::env::temp_dir().join(format!("doormoji-settings-{}", std::process::id()));
        let s = Settings {
            look: Look::Glass,
            transport: Transport::Bluetooth,
            simulator: "1.2.3.4:5".into(),
            brightness: 7,
            lang: Lang::De,
            auto: false,
            known: true,
            labels: [
                "Lunch".into(),
                String::new(),
                "Zurück 😀".into(),
                String::new(),
                String::new(),
                "x=y".into(),
            ],
            calib: [0, 150, 200, 50, 80, 150],
        };
        s.save(&path);
        let d = Settings {
            look: Look::Dark,
            transport: Transport::Simulator,
            simulator: String::new(),
            brightness: 0,
            lang: Lang::En,
            auto: true,
            known: false,
            labels: Default::default(),
            calib: proto::CALIB_NEUTRAL,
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

        assert_eq!(preset_path(&dir, "Lunch/../x?", SEQ_EXT), dir.join("Lunch____x_.dmseq"));
        assert_eq!(
            preset_path(&dir, "Mittag Pause-2", SCREEN_EXT),
            dir.join("Mittag Pause-2.dmscr")
        );
    }
}
