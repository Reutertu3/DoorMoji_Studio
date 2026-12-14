//! The Screen page: the stage (preview and modes), the editor of the mode, and the action bar with Send.

use std::time::Duration;

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, TextureOptions, Vec2, pos2, vec2};

use super::theme::{self, Icon};
use super::{
    Action, Drag, HISTORY_MAX, Mode, Placed, Platform, SCREEN_EXT, SeqItem, Studio, Tool, color, list_presets,
    preset_path, rgb, save_history,
};
use crate::effects::{self, Clock};
use crate::emotes::{self, EMOTES, PALETTE};
use crate::i18n::{tr, trf};
use crate::media::Fit;
use crate::proto::{self, Image, Rgb};
use crate::scene::{self, Content, Kind, Layer, Saved};
use crate::sequence::{self, Step, Transition};

const GRIDS: [(usize, usize, &str); 4] = [
    (16, 16, "16×16"),
    (32, 32, "32×32"),
    (20, 12, "20×12"),
    (40, 24, "40×24"),
];
const PRESETS: [&str; 4] = ["Come in", "Busy", "Back soon", "Do not disturb"];
const UNDO_MAX: usize = 30;

impl Placed {
    /// The size on the display, in display pixels.
    fn size(&self) -> Vec2 {
        self.tex.as_ref().map_or(Vec2::ZERO, |t| t.1)
    }

    fn rect(&self) -> Rect {
        Rect::from_min_size(pos2(self.layer.x as f32, self.layer.y as f32), self.size())
    }
}

impl Studio {
    /// The message for Send: the content of the mode.
    pub(super) fn message(&self) -> Option<Result<Vec<u8>, String>> {
        let content = match self.mode {
            Mode::Layers if !self.layers.is_empty() => self.composed.as_ref().map(|(_, _, m)| m.clone()),
            mode => self.frame_for(mode),
        };
        content.map(|r| r.and_then(|f| self.with_effect(f)))
    }

    pub(super) fn effect_list(&self) -> Vec<(u8, u8)> {
        self.effects.iter().flatten().copied().collect()
    }

    /// A preset of [`effects::PRESETS`] fills the effect slots.
    pub(super) fn set_effect_preset(&mut self, index: usize) {
        let list = effects::preset(index, 6);
        self.effects = std::array::from_fn(|i| list.get(i).copied());
    }

    /// The frame in an EFFECT frame when the effect layer is on.
    fn with_effect(&self, frame: Vec<u8>) -> Result<Vec<u8>, String> {
        let list = self.effect_list();
        if list.is_empty() {
            return Ok(frame);
        }
        proto::effect(&list, &frame).ok_or_else(|| "The screen is too large for an effect.".into())
    }

    /// Up to two effects above the screen, folded; the closed header names them.
    fn effect_editor(&mut self, ui: &mut egui::Ui) {
        let names: Vec<&str> = self
            .effect_list()
            .iter()
            .filter_map(|&(id, _)| effects::Kind::from_id(id).map(|k| tr(k.name())))
            .collect();
        let summary = if names.is_empty() {
            "None".into()
        } else {
            names.join(" + ")
        };
        theme::fold(ui, "effects", "Effects", &summary, |ui| self.effect_slots(ui));
    }

    /// Up to two effects, each in its own frame with its amount. A combination fills both.
    fn effect_slots(&mut self, ui: &mut egui::Ui) {
        let kinds = [
            effects::Kind::Snow,
            effects::Kind::Fireworks,
            effects::Kind::Sparkle,
            effects::Kind::Lights,
        ];
        ui.label(theme::caption(
            "Up to two effects above the screen. The display draws them live: more effects or a higher amount \
             can lower its frame rate.",
        ));
        for slot in 0..self.effects.len() {
            if slot > 0 && self.effects[slot - 1].is_none() {
                break;
            }
            let heading = if slot == 0 { "First effect" } else { "Second effect" };
            theme::group(ui, heading, |ui| {
                let mut id = self.effects[slot].map(|(id, _)| id);
                let mut options = vec![(None, "None")];
                options.extend(kinds.iter().map(|&k| (Some(k as u8), k.name())));
                theme::segmented(ui, &mut id, &options);
                let amount = self.effects[slot].map_or(6, |(_, a)| a);
                self.effects[slot] = id.map(|id| (id, amount));
                if let Some((id, amount)) = &mut self.effects[slot] {
                    let name = effects::Kind::from_id(*id).map_or("", |k| k.name());
                    theme::field(ui, &trf("Amount of {}: 1 little, 10 much", &[&tr(name)]), |ui| {
                        ui.spacing_mut().slider_width = (ui.available_width() - 72.0).max(80.0);
                        ui.add(egui::Slider::new(amount, proto::EFFECT_AMOUNT))
                    });
                }
            });
        }
        // An empty first slot takes the second effect.
        if self.effects[0].is_none() {
            self.effects.rotate_left(1);
        }
        theme::group(ui, "Combinations", |ui| {
            ui.label(theme::caption("Sets both effects at once."));
            ui.horizontal_wrapped(|ui| {
                for (i, (name, list)) in effects::PRESETS.iter().enumerate() {
                    if list.len() > 1 && ui.button(tr(name)).clicked() {
                        self.set_effect_preset(i);
                    }
                }
            });
        });
    }

    /// Save the screen of the Text, Pixel or Layers mode with its effects; load it again later.
    fn screen_presets(&mut self, ui: &mut egui::Ui) {
        let summary = match self.screen_presets.len() {
            0 => String::new(),
            n => n.to_string(),
        };
        theme::fold(ui, "saved-screens", "Saved screens", &summary, |ui| {
            self.saved_screens(ui)
        });
    }

    fn saved_screens(&mut self, ui: &mut egui::Ui) {
        let saved = self.saved_screen();
        theme::field(ui, "Save this screen as", |ui| {
            ui.horizontal(|ui| {
                theme::text_line(ui, &mut self.screen_name, |t, ui| {
                    t.hint_text(tr("Back soon"))
                        .desired_width(theme::room_beside(ui, tr("Save")))
                });
                let can = saved.is_some() && !self.screen_name.trim().is_empty();
                if ui.add_enabled(can, egui::Button::new(tr("Save"))).clicked()
                    && let Some(saved) = &saved
                {
                    self.save_screen(ui, saved);
                }
            });
        });
        if self.mode == Mode::Image {
            ui.label(theme::caption(
                "Images are not saved here. Add the image to a sequence and save the sequence.",
            ));
        }
        if let Some(name) = self.preset_list(ui, self.screen_presets.clone(), SCREEN_EXT) {
            self.load_screen(ui, &name);
        }
    }

    /// The screen of the mode as a preset; None in Image mode.
    fn saved_screen(&self) -> Option<Saved> {
        let content = match self.mode {
            Mode::Text => Content::Text {
                text: self.text.clone(),
                size: self.text_size,
                fg: rgb(self.fg),
                bg: rgb(self.bg),
                scroll: self.scroll,
            },
            Mode::Pixel => Content::Pixels {
                w: self.grid.0,
                h: self.grid.1,
                px: self.pixels.clone(),
                bg: self.pixel_bg,
            },
            Mode::Layers => Content::Layers {
                layers: self.layers.iter().map(|p| p.layer.clone()).collect(),
                bg: rgb(self.compose_bg),
            },
            Mode::Image => return None,
        };
        Some(Saved {
            content,
            effects: self.effect_list(),
        })
    }

    fn save_screen(&mut self, ui: &egui::Ui, saved: &Saved) {
        let name = self.screen_name.trim().to_string();
        let dir = self.presets_dir();
        match crate::store::write(&preset_path(&dir, &name, SCREEN_EXT), &saved.encode()) {
            Ok(()) => self.note(ui, true, trf("Saved the screen {}.", &[&name])),
            Err(e) => self.note(ui, false, trf("The screen is not saved: {}", &[&e])),
        }
        self.screen_presets = list_presets(&dir, SCREEN_EXT);
    }

    fn load_screen(&mut self, ui: &egui::Ui, name: &str) {
        let data = crate::store::read(&preset_path(&self.presets_dir(), name, SCREEN_EXT)).ok();
        let Some(saved) = data.as_deref().and_then(Saved::decode) else {
            return self.note(ui, false, trf("The screen {} cannot be read.", &[&name]));
        };
        self.apply_saved(saved);
        self.screen_name = name.into();
        self.note(ui, true, trf("Loaded the screen {}.", &[&name]));
    }

    /// A saved screen into its mode and the effect slots.
    pub(super) fn apply_saved(&mut self, saved: Saved) {
        match saved.content {
            Content::Text {
                text,
                size,
                fg,
                bg,
                scroll,
            } => {
                self.mode = Mode::Text;
                (self.text, self.text_size, self.scroll) = (text, size, scroll);
                (self.fg, self.bg) = (color(fg), color(bg));
            }
            Content::Pixels { w, h, px, bg } => {
                self.mode = Mode::Pixel;
                self.push_undo();
                (self.grid, self.pixels, self.pixel_bg) = ((w, h), px, bg);
            }
            Content::Layers { layers, bg } => {
                self.mode = Mode::Layers;
                self.layers = layers.into_iter().map(|layer| Placed { layer, tex: None }).collect();
                self.compose_bg = color(bg);
                (self.selected, self.drag, self.composed) = (None, None, None);
            }
        }
        self.effects = std::array::from_fn(|i| saved.effects.get(i).copied());
        self.picking_emote = false;
    }

    /// Step `i` of the sequence into the Screen page: Update screen then replaces it. A screen made in this session
    /// comes back with its layers or pixels; else a text comes back as text and an image as image.
    pub(super) fn edit_step(&mut self, i: usize) {
        let Some(item) = self.seq.get(i) else { return };
        let (mut kind, mut payload) = (item.step.kind, item.step.payload.clone());
        let mut fx = Vec::new();
        if kind == proto::EFFECT
            && let Some((list, k, p)) = proto::parse_effect(&payload)
        {
            (fx, kind, payload) = (list, k, p.to_vec());
        }
        let saved = item.saved.clone().or_else(|| {
            let t = proto::parse_text(&payload).filter(|_| kind == proto::TEXT)?;
            Some(Saved {
                content: Content::Text {
                    text: t.text,
                    size: t.size,
                    fg: t.fg,
                    bg: t.bg,
                    scroll: t.scroll,
                },
                effects: fx.clone(),
            })
        });
        if let Some(saved) = saved {
            self.apply_saved(saved);
        } else if let Some(image) = proto::decode_image(&payload).filter(|_| kind == proto::IMAGE) {
            self.mode = Mode::Image;
            self.effects = std::array::from_fn(|i| fx.get(i).copied());
            let (tx, rx) = std::sync::mpsc::channel();
            let note = trf("The image of screen {}.", &[&(i + 1)]);
            let _ = tx.send(Ok(crate::media::Loaded {
                image,
                message: proto::frame(proto::IMAGE, &payload),
                note,
            }));
            (self.loading, self.picked_bytes, self.image_error) = (Some(rx), None, None);
        } else {
            return;
        }
        self.editing = Some(i);
        self.page = super::Page::Screen;
    }

    /// The frame for the content of a mode. Layers draws the layers again (not the cached message).
    fn frame_for(&self, mode: Mode) -> Option<Result<Vec<u8>, String>> {
        let image = |im: Image| proto::image(&im).map_err(|e| format!("{e:?}"));
        match mode {
            Mode::Text if !self.text.trim().is_empty() => Some(Ok(proto::text(&proto::Text {
                text: &self.text,
                fg: rgb(self.fg),
                bg: rgb(self.bg),
                size: self.text_size,
                scroll: self.scroll,
            }))),
            Mode::Pixel => Some(image(Image {
                width: self.grid.0 as u16,
                height: self.grid.1 as u16,
                palette: PALETTE.to_vec(),
                frames: vec![(0, self.pixels.clone())],
                background: PALETTE[usize::from(self.pixel_bg)],
            })),
            Mode::Image => self.picked.as_ref().map(|l| Ok(l.message.clone())),
            Mode::Layers if !self.layers.is_empty() => {
                let layers: Vec<Layer> = self.layers.iter().map(|p| p.layer.clone()).collect();
                Some(image(scene::render(&layers, rgb(self.compose_bg))))
            }
            _ => None,
        }
    }

    /// Narrow: the stage above the editor. Wide: the stage in a column at the left.
    pub(super) fn screen_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let frame = egui::Frame::new().fill(theme::surface()).inner_margin(theme::EDGE);
        if ui.available_width() >= theme::WIDE_LAYOUT {
            let w = (ui.available_width() * 0.55).min(theme::PREVIEW_MAX + 2.0 * theme::EDGE);
            egui::Panel::left("stage")
                .exact_size(w)
                .resizable(false)
                .frame(frame)
                .show(ui, |ui| self.stage(ui, f32::INFINITY));
        } else {
            let max_h = theme::STAGE_SHARE * ui.available_height();
            egui::Panel::top("stage")
                .frame(frame)
                .show(ui, |ui| self.stage(ui, max_h));
        }
        egui::CentralPanel::default()
            .frame(frame.inner_margin(egui::Margin {
                left: theme::EDGE as i8,
                right: theme::EDGE as i8,
                top: 0,
                bottom: theme::EDGE as i8,
            }))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.set_max_width(ui.available_width().min(theme::PAGE_MAX));
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| match self.mode {
                            Mode::Text => self.text_editor(ui),
                            Mode::Pixel => self.pixel_editor(ui),
                            Mode::Image => self.image_editor(ui, actions),
                            Mode::Layers => self.layers_editor(ui),
                        });
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| self.effect_editor(ui));
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| self.screen_presets(ui));
                    });
                });
            });
    }

    /// The preview and the modes below it. The preview keeps its place while the editor scrolls.
    fn stage(&mut self, ui: &mut egui::Ui, max_h: f32) {
        ui.vertical_centered(|ui| {
            let ratio = proto::HEIGHT as f32 / proto::WIDTH as f32;
            let below = theme::SPACE_3 + theme::CONTROL_HEIGHT;
            let mut w = ui.available_width().min(theme::PREVIEW_MAX);
            let h = ui.available_height().min(max_h);
            if h.is_finite() && h > below {
                w = w.min((h - below) / ratio);
            }
            ui.set_max_width(ui.available_width().min(theme::PREVIEW_MAX));
            self.preview(ui, w);
            ui.add_space(theme::SPACE_3);
            let modes = [
                (Mode::Text, "Text"),
                (Mode::Pixel, "Pixel"),
                (Mode::Image, "Image"),
                (Mode::Layers, "Layers"),
            ];
            if theme::tabs(ui, &mut self.mode, &modes) {
                self.picking_emote = false;
            }
        });
    }

    /// The action bar: the status line, Add to sequence and Send.
    pub(super) fn screen_actions(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        egui::Panel::bottom("actions")
            .frame(egui::Frame::new().fill(theme::surface()).inner_margin(theme::EDGE))
            .show(ui, |ui| {
                let msg = self.message();
                let problem = match &msg {
                    Some(Err(e)) => Some(e.as_str()),
                    _ => None,
                };
                self.status_line(ui, problem);
                ui.horizontal(|ui| {
                    let size = vec2(0.0, theme::CONTROL_HEIGHT);
                    match self.editing.filter(|&i| i < self.seq.len()) {
                        Some(i) => {
                            if ui.add(egui::Button::new(tr("Cancel")).min_size(size)).clicked() {
                                self.editing = None;
                            }
                            let label = trf("Update screen {}", &[&(i + 1)]);
                            let update =
                                ui.add_enabled(matches!(msg, Some(Ok(_))), egui::Button::new(label).min_size(size));
                            if update.clicked() {
                                self.update_step(ui, i);
                            }
                        }
                        None => {
                            let add = ui.add_enabled(
                                matches!(msg, Some(Ok(_))),
                                egui::Button::new(tr("Add to sequence")).min_size(size),
                            );
                            if add.clicked() {
                                self.add_to_sequence(ui);
                            }
                        }
                    }
                    if self.send_button(ui, "Send", matches!(msg, Some(Ok(_))))
                        && let Some(Ok(data)) = msg
                    {
                        if self.mode == Mode::Text {
                            self.remember_text(&data);
                        }
                        self.notice = None;
                        self.send(data, actions);
                    }
                });
            });
    }

    /// The kind and payload of the screen of the mode, with its effects. None after a note.
    fn step_content(&mut self, ui: &egui::Ui) -> Option<(u8, Vec<u8>)> {
        let frame = match self.frame_for(self.mode).map(|r| r.and_then(|f| self.with_effect(f))) {
            Some(Ok(frame)) => frame,
            Some(Err(e)) => {
                self.note(ui, false, e);
                return None;
            }
            None => return None,
        };
        proto::unframe(&frame).map(|(kind, p)| (kind, p.to_vec()))
    }

    /// The screen of the mode becomes the last screen of the sequence.
    fn add_to_sequence(&mut self, ui: &egui::Ui) {
        if self.seq.len() >= sequence::MAX_STEPS {
            let text = trf("A sequence has {} screens at most.", &[&sequence::MAX_STEPS]);
            return self.note(ui, false, text);
        }
        let Some((kind, payload)) = self.step_content(ui) else {
            return;
        };
        let mut item = SeqItem::new(Step {
            kind,
            payload,
            hold_ms: 5000,
            transition: Transition::Fade,
            transition_ms: 600,
        });
        item.saved = self.saved_screen();
        self.seq.push(item);
        self.seq_selected = Some(self.seq.len() - 1);
        self.seq_changed();
        let text = trf("Added as screen {} of the sequence.", &[&self.seq.len()]);
        self.note(ui, true, text);
    }

    /// The screen of the mode replaces step `i`; its time and transition stay.
    fn update_step(&mut self, ui: &egui::Ui, i: usize) {
        let Some((kind, payload)) = self.step_content(ui) else {
            return;
        };
        let saved = self.saved_screen();
        let Some(item) = self.seq.get_mut(i) else { return };
        let mut next = SeqItem::new(Step {
            kind,
            payload,
            ..item.step.clone()
        });
        next.saved = saved;
        *item = next;
        self.editing = None;
        self.seq_selected = Some(i);
        self.seq_changed();
        self.page = super::Page::Sequence;
        self.note(ui, true, trf("Screen {} is updated.", &[&(i + 1)]));
    }

    /// The 800 x 480 screen at the width `w`. In Pixel mode it is the drawing area, in Layers mode the canvas.
    fn preview(&mut self, ui: &mut egui::Ui, w: f32) {
        let size = vec2(w, w * proto::HEIGHT as f32 / proto::WIDTH as f32);
        let sense = if matches!(self.mode, Mode::Pixel | Mode::Layers) {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        let s = w / proto::WIDTH as f32;
        let painter = ui.painter_at(rect);
        let empty = |painter: &egui::Painter, text: &str| {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                tr(text),
                egui::FontId::proportional(theme::TYPE_BODY),
                theme::muted(),
            );
        };
        match self.mode {
            Mode::Text => {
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
                if self.text.trim().is_empty() {
                    empty(&painter, "Type a text below");
                }
            }
            Mode::Pixel => {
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
            Mode::Layers => self.compose_preview(ui, &painter, rect, &response),
            Mode::Image => {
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
                } else if self.loading.is_some() {
                    empty(&painter, "Loading…");
                } else {
                    empty(&painter, "Choose an image below");
                }
            }
        }
        let list = self.effect_list();
        paint_effects(ui, &painter, rect, &mut self.fx, &list);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::hairline()), egui::StrokeKind::Inside);
    }

    fn push_undo(&mut self) {
        self.undo.push((self.grid, self.pixels.clone(), self.pixel_bg));
        if self.undo.len() > UNDO_MAX {
            self.undo.remove(0);
        }
    }

    fn paint(&mut self, x: usize, y: usize, start: bool) {
        if start {
            self.push_undo();
        }
        let w = self.grid.0;
        match self.tool {
            Tool::Pen => self.pixels[y * w + x] = self.pen,
            Tool::Erase => self.pixels[y * w + x] = self.pixel_bg,
            Tool::Fill if start => flood(&mut self.pixels, self.grid, x, y, self.pen),
            Tool::Fill => {}
        }
    }

    fn text_editor(&mut self, ui: &mut egui::Ui) {
        ui.add_space(theme::SPACE_2);
        theme::text_area(ui, &mut self.text, |t, _| {
            t.desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text(tr("What should the door say?"))
        });

        theme::section(ui, "Quick texts");
        // The texts that you sent, with their style; then the presets that are not in the history.
        let mut pick = None;
        let mut preset = None;
        let recent: Vec<_> = self.history.iter().filter_map(|p| proto::parse_text(p)).collect();
        ui.horizontal_wrapped(|ui| {
            for (i, t) in recent.iter().enumerate() {
                let mut label: String = t.text.lines().next().unwrap_or_default().chars().take(24).collect();
                if label.len() < t.text.len() {
                    label.push('…');
                }
                if ui
                    .button(label)
                    .on_hover_text(tr("Sent before: text, size and colours"))
                    .clicked()
                {
                    pick = Some(i);
                }
            }
            for p in PRESETS.iter().filter(|p| !recent.iter().any(|t| t.text == **p)) {
                if ui.button(tr(p)).clicked() {
                    preset = Some(tr(p));
                }
            }
        });
        if let Some(t) = pick.and_then(|i| recent.get(i)) {
            self.text = t.text.clone();
            self.fg = color(t.fg);
            self.bg = color(t.bg);
            self.text_size = t.size.clamp(24, 400);
            self.scroll = t.scroll;
        }
        if let Some(p) = preset {
            self.text = p.into();
        }
        if !self.history.is_empty() && self.confirm_button(ui, "clear-recent", "Clear the sent texts", None) {
            self.history.clear();
            save_history(&self.history_path(), &self.history);
        }

        theme::section(ui, "Style");
        theme::field(ui, "Size", |ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 96.0).max(80.0);
            ui.add(egui::Slider::new(&mut self.text_size, 24..=400).suffix(" px"));
        });
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                theme::field(ui, "Text colour", |ui| ui.color_edit_button_srgba(&mut self.fg));
            });
            ui.add_space(theme::SPACE_6);
            ui.vertical(|ui| {
                theme::field(ui, "Background", |ui| ui.color_edit_button_srgba(&mut self.bg));
            });
        });
        ui.add_space(theme::SPACE_2);
        ui.checkbox(&mut self.scroll, tr("Scroll a long text in one line"));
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

    fn pixel_editor(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            theme::segmented(
                ui,
                &mut self.tool,
                &[(Tool::Pen, "Pen"), (Tool::Fill, "Fill"), (Tool::Erase, "Erase")],
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = theme::SPACE_1;
                if self.confirm_button(ui, "clear-canvas", "Clear the canvas", Some(Icon::Trash)) {
                    self.push_undo();
                    self.pixels.fill(self.pixel_bg);
                }
                let undo = ui.add_enabled_ui(!self.undo.is_empty(), |ui| {
                    theme::icon_button(ui, Icon::Undo, "Undo", None)
                });
                if undo.inner.clicked()
                    && let Some((grid, px, bg)) = self.undo.pop()
                {
                    (self.grid, self.pixels, self.pixel_bg) = (grid, px, bg);
                }
            });
        });
        ui.add_space(theme::SPACE_2);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(theme::SPACE_1);
            for (i, c) in PALETTE.iter().enumerate() {
                let (rect, r) = ui.allocate_exact_size(Vec2::splat(theme::SWATCH), Sense::click());
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, trf("Colour {}", &[&(i + 1)])));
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

        theme::section(ui, "Start from an emote");
        ui.label(theme::caption(
            "An emote replaces the canvas. Undo brings your drawing back.",
        ));
        if let Some(i) = emote_gallery(ui, &mut self.emote_group) {
            self.push_undo();
            self.grid = (emotes::SIZE, emotes::SIZE);
            self.pixels = EMOTES[i].pixels();
            self.pixel_bg = 0;
        }

        theme::section(ui, "Canvas");
        theme::field(ui, "Grid", |ui| {
            let mut g = self.grid;
            let options: Vec<_> = GRIDS.iter().map(|&(w, h, l)| ((w, h), l)).collect();
            if theme::segmented(ui, &mut g, &options) {
                self.push_undo();
                self.resize_grid(g);
            }
        });
        ui.add_space(theme::SPACE_2);
        if ui
            .button(tr("Use the pen colour as background"))
            .on_hover_text(tr("The cells in the old background colour change too."))
            .clicked()
        {
            self.push_undo();
            let old = self.pixel_bg;
            self.pixel_bg = self.pen;
            for p in &mut self.pixels {
                if *p == old {
                    *p = self.pen;
                }
            }
        }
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

    fn image_editor(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if self.platform != Platform::Desktop {
            let b =
                egui::Button::new(tr("Choose an image…")).min_size(vec2(ui.available_width(), theme::CONTROL_HEIGHT));
            if ui.add(b).clicked() {
                actions.push(Action::PickImage);
            }
        } else {
            theme::field(ui, "File", |ui| {
                ui.horizontal(|ui| {
                    let r = theme::text_line(ui, &mut self.path, |t, ui| {
                        t.hint_text(tr("Path of an image"))
                            .desired_width(theme::room_beside(ui, tr("Load")))
                    });
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.button(tr("Load")).clicked() || enter) && !self.path.trim().is_empty() {
                        match std::fs::read(self.path.trim()) {
                            Ok(b) => self.image_bytes(b),
                            Err(e) => self.image_error = Some(trf("The file cannot be read: {}", &[&e])),
                        }
                    }
                });
            });
            ui.label(theme::caption("Or drop a file on the window."));
        }
        ui.label(theme::caption("PNG, JPEG, WebP, BMP or GIF (with animation)."));
        if let Some(e) = &self.image_error {
            ui.label(RichText::new(format!("⚠ {e}")).color(theme::warning()));
        } else if let Some(l) = &self.picked {
            ui.label(RichText::new(format!("✔ {}", l.note)).color(theme::engaged()));
        }

        theme::section(ui, "Placement");
        let mut reload = theme::tabs(ui, &mut self.fit, &[(Fit::Fit, "Fit"), (Fit::Fill, "Fill")]);
        ui.label(theme::caption(match self.fit {
            Fit::Fit => "The full image, with a border in the background colour.",
            Fit::Fill => "The image fills the screen. Two edges are cut.",
        }));
        theme::field(ui, "Background", |ui| {
            let r = ui.color_edit_button_srgba(&mut self.image_bg);
            // Transparent pixels take this colour: encode again when the picker closes.
            reload |= r.changed() && !ui.ctx().any_popup_open();
        });
        if reload {
            self.reload_image();
        }
        ui.add_space(theme::SPACE_2);
        ui.label(theme::caption(
            "Small images and pixel art are enlarged by whole numbers: the pixels stay sharp.",
        ));
    }

    fn layers_editor(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if theme::tool_button(ui, Icon::Plus, "Text").clicked() {
                self.picking_emote = false;
                self.add_layer(Kind::Text {
                    text: "Text".into(),
                    size: 96,
                    color: rgb(self.fg),
                });
            }
            if theme::tool_button(ui, Icon::Plus, "Emote").clicked() {
                self.picking_emote = !self.picking_emote;
            }
            let drawing = theme::tool_button(ui, Icon::Plus, "Drawing")
                .on_hover_text(tr("The canvas of the Pixel mode, without its background."));
            if drawing.clicked() {
                self.picking_emote = false;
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
        if self.picking_emote {
            ui.label(theme::caption("Tap an emote to add it."));
            if let Some(i) = emote_gallery(ui, &mut self.emote_group) {
                self.add_layer(emote_kind(i));
                self.picking_emote = false;
            }
        }

        match self.selected.filter(|&i| i < self.layers.len()) {
            Some(i) => self.layer_properties(ui, i),
            None if self.layers.is_empty() => {
                ui.label(theme::caption(
                    "Add text, emotes or your drawing. Then drag them on the preview to place them.",
                ));
            }
            None => {
                ui.label(theme::caption(
                    "Tap a layer on the preview to select it. Drag it to move it. Drag its corner to change the size.",
                ));
            }
        }

        theme::section(ui, "Screen");
        theme::field(ui, "Background", |ui| ui.color_edit_button_srgba(&mut self.compose_bg));
        if !self.layers.is_empty() && self.confirm_button(ui, "remove-layers", "Remove all layers", None) {
            self.layers.clear();
            self.selected = None;
        }
    }

    fn layer_properties(&mut self, ui: &mut egui::Ui, i: usize) {
        theme::section(ui, "Selected layer");
        match &mut self.layers[i].layer.kind {
            Kind::Text { text, size, color: c } => {
                theme::text_area(ui, text, |t, _| {
                    t.desired_rows(2).desired_width(f32::INFINITY).hint_text(tr("Text"))
                });
                theme::field(ui, "Size", |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 96.0).max(80.0);
                    ui.add(egui::Slider::new(size, 8..=480).suffix(" px"));
                });
                theme::field(ui, "Colour", |ui| {
                    let mut c32 = color(*c);
                    if ui.color_edit_button_srgba(&mut c32).changed() {
                        *c = rgb(c32);
                    }
                });
            }
            Kind::Pixels { scale, .. } => {
                theme::field(ui, "Size", |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 96.0).max(80.0);
                    ui.add(egui::Slider::new(scale, 1..=scene::MAX_SCALE).suffix(" ×"));
                });
            }
        }
        ui.add_space(theme::SPACE_2);
        ui.horizontal(|ui| {
            if theme::tool_button(ui, Icon::Up, "To front").clicked() {
                let p = self.layers.remove(i);
                self.layers.push(p);
                self.selected = Some(self.layers.len() - 1);
            }
            if theme::tool_button(ui, Icon::Trash, "Delete").clicked() {
                self.layers.remove(i);
                self.selected = None;
            }
        });
    }

    pub(super) fn add_layer(&mut self, kind: Kind) {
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
    pub(super) fn refresh_composed(&mut self, ctx: &egui::Context) {
        if self.mode != Mode::Layers
            || self.layers.is_empty()
            || ctx.input(|i| i.pointer.any_down())
            || ctx.text_edit_focused()
        {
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
            // On the frame of a tap, egui has already cleared the press origin.
            && let Some(origin) = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos())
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
                tr("Add text, an emote or your drawing below"),
                egui::FontId::proportional(theme::TYPE_BODY),
                theme::muted(),
            );
        }
    }
}

/// The group chips and the emotes of the selected group. Returns the emote that was tapped.
fn emote_gallery(ui: &mut egui::Ui, group: &mut &'static str) -> Option<usize> {
    let mut picked = None;
    let mut groups: Vec<(&str, &str)> = Vec::new();
    for e in EMOTES {
        if groups.last().is_none_or(|g| g.0 != e.group) {
            groups.push((e.group, e.group));
        }
    }
    theme::segmented(ui, group, &groups);
    ui.add_space(theme::SPACE_2);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(theme::SPACE_1);
        for (i, e) in EMOTES.iter().enumerate().filter(|(_, e)| e.group == *group) {
            let (rect, r) = ui.allocate_exact_size(Vec2::splat(theme::EMOTE_TILE), Sense::click());
            let r = r.on_hover_text(tr(e.name));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, e.name));
            ui.painter()
                .rect_filled(rect, theme::radius_control(), color(PALETTE[0]));
            let cell = (rect.width() - 2.0 * theme::SPACE_2) / emotes::SIZE as f32;
            let origin = rect.min + Vec2::splat(theme::SPACE_2);
            for (j, &c) in e.pixels().iter().enumerate() {
                if c != 0 {
                    let at = origin + vec2((j % emotes::SIZE) as f32, (j / emotes::SIZE) as f32) * cell;
                    let px = Rect::from_min_size(at, Vec2::splat(cell));
                    ui.painter().rect_filled(px, 0.0, color(PALETTE[usize::from(c)]));
                }
            }
            let stroke = if r.hovered() {
                Stroke::new(1.0, theme::text())
            } else {
                Stroke::new(1.0, theme::hairline())
            };
            ui.painter()
                .rect_stroke(rect, theme::radius_control(), stroke, egui::StrokeKind::Inside);
            if r.clicked() {
                picked = Some(i);
            }
        }
    });
    picked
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

/// The effects `list` above the 800 x 480 screen in `rect`, as the display draws them. A new list starts again.
pub(super) fn paint_effects(
    ui: &egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    clock: &mut Option<Clock>,
    list: &[(u8, u8)],
) {
    if list.is_empty() {
        *clock = None;
        return;
    }
    let now = ui.input(|i| i.time);
    let c = match clock {
        Some(c) if c.effects() == list => c,
        _ => clock.insert(Clock::new(list, now)),
    };
    c.advance(now);
    let s = rect.width() / proto::WIDTH as f32;
    for it in c.fx.items() {
        let r = Rect::from_min_size(
            rect.min + vec2(f32::from(it.x), f32::from(it.y)) * s,
            vec2(f32::from(it.w), f32::from(it.h)) * s,
        );
        let [_, red, green, blue] = it.color.to_be_bytes();
        painter.rect_filled(
            r,
            f32::from(it.radius) * s,
            Color32::from_rgba_unmultiplied(red, green, blue, it.opa),
        );
    }
    ui.ctx().request_repaint_after(Duration::from_millis(effects::TICK_MS));
}

pub(super) fn emote_kind(i: usize) -> Kind {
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
pub(super) fn flood(px: &mut [u8], (w, h): (usize, usize), x: usize, y: usize, to: u8) {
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
