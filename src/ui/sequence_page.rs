//! The Sequence page: the player (preview with transitions), the list of screens, the playback options and the
//! presets.

use std::sync::Arc;
use std::time::Duration;

use egui::{Color32, Rect, RichText, Sense, Stroke, TextureOptions, pos2, vec2};

use super::screen::paint_effects;
use super::theme::{self, Icon};
use super::{Action, Page, SEQ_EXT, SeqItem, Studio, color_image, list_presets, preset_path};
use crate::effects;
use crate::i18n::{tr, trf};
use crate::proto;
use crate::sequence::{self, Decoded, Player, Sequence, Transition, View};

/// The thumbnails of the steps, in pixels.
const THUMB_PX: (u32, u32) = (160, 96);
/// Rendered screens that the sequence preview keeps (an animation needs one per frame).
const SEQ_CACHE: usize = 6;

impl Studio {
    /// The steps changed: the preview starts again.
    pub(super) fn seq_changed(&mut self) {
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
                let img = sequence::screen(it.step.kind, &it.step.payload, THUMB_PX.0, THUMB_PX.1);
                it.thumb = Some(ctx.load_texture(format!("step{i}"), color_image(&img), TextureOptions::LINEAR));
            }
        }
        painter.rect_filled(rect, 0.0, Color32::BLACK);
        let n = self.seq.len();
        if n == 0 {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                tr("No screens yet"),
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
                    (trf("Screen {} of {}", &[&(step + 1), &n]), part)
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
                self.seq_status = Some((trf("{} to screen {}", &[&tr(kind.name()), &(to + 1)]), 1.0));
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
        // The display starts the effects of a screen again on each new screen, and draws none in a transition.
        let step = match view {
            Some(View::Hold { step, .. }) => Some(step),
            _ => None,
        };
        let list = step.and_then(|i| self.effects_of(i)).unwrap_or_default();
        let mut clock = self.seq_fx.take().filter(|(i, _)| Some(*i) == step).map(|(_, c)| c);
        paint_effects(ui, painter, rect, &mut clock, &list);
        self.seq_fx = step.zip(clock);
    }

    fn effects_of(&self, i: usize) -> Option<Vec<(u8, u8)>> {
        let s = &self.seq.get(i)?.step;
        if s.kind != proto::EFFECT {
            return None;
        }
        proto::parse_effect(&s.payload).map(|e| e.0)
    }

    fn start_preview(&mut self, now: f64) {
        self.seq_play = Some(Player::new(self.seq.len(), self.seq_random, !self.seq_real, now));
        self.seq_shown = None;
    }

    /// Previous, Play or Pause, Next, Stop, and Full screen or Close; the progress below.
    fn transport(&mut self, ui: &mut egui::Ui, full: bool) {
        let now = ui.input(|i| i.time);
        let empty = self.seq.is_empty();
        let playing = self.seq_play.is_some();
        let buttons = 5.0;
        let gap = theme::SPACE_2;
        let width = buttons * theme::ICON_BUTTON + (buttons - 1.0) * gap;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
            ui.add_enabled_ui(playing, |ui| {
                if theme::icon_button(ui, Icon::Previous, "Previous screen", None).clicked()
                    && let Some(p) = &mut self.seq_play
                {
                    p.back(&self.seq, now);
                }
            });
            let paused = self.seq_play.as_ref().is_none_or(|p| p.paused());
            let (icon, name) = if paused {
                (Icon::Play, "Play")
            } else {
                (Icon::Pause, "Pause")
            };
            ui.add_enabled_ui(!empty, |ui| {
                if theme::icon_button(ui, icon, name, Some(theme::command())).clicked() {
                    match &mut self.seq_play {
                        None => self.start_preview(now),
                        Some(p) if p.paused() => p.resume(now),
                        Some(p) => p.pause(now),
                    }
                }
            });
            ui.add_enabled_ui(playing, |ui| {
                if theme::icon_button(ui, Icon::Next, "Next screen", None).clicked()
                    && let Some(p) = &mut self.seq_play
                {
                    p.skip(&self.seq, now);
                }
                if theme::icon_button(ui, Icon::Stop, "Stop", None).clicked() {
                    self.seq_play = None;
                    self.seq_shown = None;
                    self.seq_status = None;
                }
            });
            if full {
                if theme::icon_button(ui, Icon::Close, "Close the full screen", None).clicked() {
                    self.seq_full = false;
                }
            } else {
                ui.add_enabled_ui(!empty, |ui| {
                    if theme::icon_button(ui, Icon::Expand, "Full screen", None).clicked() {
                        self.seq_full = true;
                        if self.seq_play.is_none() {
                            self.start_preview(now);
                        }
                    }
                });
            }
        });
        let (text, part) = self.seq_status.clone().unwrap_or_else(|| {
            let text = if empty {
                String::new()
            } else {
                trf("{} screens, stopped", &[&self.seq.len()])
            };
            (text, 0.0)
        });
        ui.add_space(theme::SPACE_1);
        ui.add(
            egui::ProgressBar::new(part)
                .desired_height(8.0)
                .corner_radius(theme::RADIUS_CONTROL),
        );
        ui.label(theme::caption(text));
    }

    /// The sequence as large as the window allows, with the controls below. Back or Close ends it.
    pub(super) fn sequence_full_screen(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::BLACK).inner_margin(theme::EDGE))
            .show(ui, |ui| {
                let avail = ui.available_rect_before_wrap();
                let controls = theme::ICON_BUTTON + 8.0 + 2.0 * theme::SPACE_4 + theme::TYPE_CAPTION;
                let area = Rect::from_min_max(avail.min, pos2(avail.max.x, (avail.max.y - controls).max(avail.min.y)));
                let ratio = proto::HEIGHT as f32 / proto::WIDTH as f32;
                let w = area.width().min(area.height() / ratio);
                let rect = Rect::from_center_size(area.center(), vec2(w, w * ratio));
                self.draw_sequence(ui, &ui.painter_at(rect), rect);
                let below = Rect::from_min_max(pos2(avail.min.x, area.max.y + theme::SPACE_2), avail.max);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(below));
                self.transport(&mut c, true);
            });
    }

    pub(super) fn sequence_page(&mut self, ui: &mut egui::Ui) {
        let frame = egui::Frame::new().fill(theme::surface()).inner_margin(theme::EDGE);
        if ui.available_width() >= theme::WIDE_LAYOUT {
            let w = (ui.available_width() * 0.55).min(theme::PREVIEW_MAX + 2.0 * theme::EDGE);
            egui::Panel::left("seq-stage")
                .exact_size(w)
                .resizable(false)
                .frame(frame)
                .show(ui, |ui| self.sequence_stage(ui, f32::INFINITY));
        } else {
            let max_h = theme::STAGE_SHARE * ui.available_height();
            egui::Panel::top("seq-stage")
                .frame(frame)
                .show(ui, |ui| self.sequence_stage(ui, max_h));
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
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| self.sequence_editor(ui));
                    });
                });
            });
    }

    fn sequence_stage(&mut self, ui: &mut egui::Ui, max_h: f32) {
        ui.vertical_centered(|ui| {
            let ratio = proto::HEIGHT as f32 / proto::WIDTH as f32;
            let below = theme::ICON_BUTTON + 8.0 + 3.0 * theme::SPACE_2 + theme::TYPE_CAPTION;
            let mut w = ui.available_width().min(theme::PREVIEW_MAX);
            let h = ui.available_height().min(max_h);
            if h.is_finite() && h > below {
                w = w.min((h - below) / ratio);
            }
            ui.set_max_width(ui.available_width().min(theme::PREVIEW_MAX));
            let (rect, _) = ui.allocate_exact_size(vec2(w, w * ratio), Sense::hover());
            self.draw_sequence(ui, &ui.painter_at(rect), rect);
            ui.painter()
                .rect_stroke(rect, 0.0, Stroke::new(1.0, theme::hairline()), egui::StrokeKind::Inside);
            ui.add_space(theme::SPACE_2);
            self.transport(ui, false);
        });
    }

    /// A short name of a step: the first line of a text, or the size of an image.
    fn describe(&mut self, i: usize) -> String {
        let mut text = self.describe_content(i);
        if let Some(list) = self.effects_of(i) {
            let names: Vec<&str> = list
                .iter()
                .filter_map(|&(id, _)| effects::Kind::from_id(id))
                .map(|k| tr(k.name()))
                .collect();
            text = format!("{text} · {}", names.join(" + "));
        }
        text
    }

    fn describe_content(&mut self, i: usize) -> String {
        match self.decoded(i).as_deref() {
            Some(Decoded::Text(t)) => {
                let line = t.text.lines().next().unwrap_or_default();
                let mut s: String = line.chars().take(22).collect();
                if s.len() < t.text.len() {
                    s.push('…');
                }
                trf("Text: {}", &[&s])
            }
            Some(Decoded::Image(im)) if im.frames.len() > 1 => trf(
                "Animation: {} × {}, {} frames",
                &[&im.width, &im.height, &im.frames.len()],
            ),
            Some(Decoded::Image(im)) => trf("Image: {} × {}", &[&im.width, &im.height]),
            None => tr("Damaged screen").into(),
        }
    }

    fn sequence_editor(&mut self, ui: &mut egui::Ui) {
        theme::section(ui, "Screens");
        if self.seq.is_empty() {
            ui.label(theme::caption(
                "Make a screen on the Screen page, then tap Add to sequence. Each screen shows for its time, then \
                 the next screen comes with its transition.",
            ));
            if ui.button(tr("Go to the Screen page")).clicked() {
                self.page = Page::Screen;
            }
        }
        let titles: Vec<String> = (0..self.seq.len()).map(|i| self.describe(i)).collect();
        enum Op {
            Up(usize),
            Down(usize),
            Remove(usize),
            Edit(usize),
        }
        let mut op = None;
        let n = self.seq.len();
        for i in 0..n {
            let selected = self.seq_selected == Some(i);
            let stroke = if selected {
                Stroke::new(2.0, theme::command())
            } else {
                Stroke::new(1.0, theme::hairline())
            };
            egui::Frame::new()
                .stroke(stroke)
                .corner_radius(theme::radius_control())
                .inner_margin(theme::SPACE_2)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, resp) = ui.allocate_exact_size(theme::THUMB, Sense::click());
                        let resp = resp.on_hover_text(tr("Show this screen in the preview"));
                        if let Some(tex) = &self.seq[i].thumb {
                            ui.painter().image(
                                tex.id(),
                                r,
                                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                        ui.painter()
                            .rect_stroke(r, 0.0, Stroke::new(1.0, theme::hairline()), egui::StrokeKind::Inside);
                        if resp.clicked() {
                            self.seq_selected = Some(i);
                            self.seq_play = None;
                            self.seq_status = None;
                        }
                        ui.vertical(|ui| {
                            let title = RichText::new(format!("{}  {}", i + 1, titles[i])).strong();
                            ui.add(egui::Label::new(title).truncate());
                            ui.horizontal(|ui| {
                                let s = &mut self.seq[i].step;
                                ui.label(theme::caption("Show for"));
                                let text = hold_text(s.hold_ms);
                                theme::stepper(ui, &mut s.hold_ms, sequence::HOLD_MS, hold_step, &text);
                            });
                        });
                    });
                    ui.add_space(theme::SPACE_1);
                    ui.horizontal(|ui| {
                        let s = &mut self.seq[i].step;
                        egui::ComboBox::from_id_salt(("transition", i))
                            .selected_text(tr(s.transition.name()))
                            .width(120.0)
                            .show_ui(ui, |ui| {
                                for t in Transition::ALL {
                                    ui.selectable_value(&mut s.transition, t, tr(t.name()));
                                }
                            })
                            .response
                            .on_hover_text(tr("The transition to this screen"));
                        if s.transition != Transition::Cut {
                            let mut ms = u32::from(s.transition_ms);
                            let range =
                                u32::from(*sequence::TRANSITION_MS.start())..=u32::from(*sequence::TRANSITION_MS.end());
                            let text = format!("{ms} ms");
                            if theme::stepper(ui, &mut ms, range, |_| 100, &text) {
                                s.transition_ms = ms as u16;
                            }
                        }
                    });
                    // The actions in a row of their own: on a phone, the steppers need the full width.
                    ui.horizontal(|ui| {
                        if ui
                            .button(tr("Edit"))
                            .on_hover_text(tr("Change this screen on the Screen page"))
                            .clicked()
                        {
                            op = Some(Op::Edit(i));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = theme::SPACE_1;
                            let id = format!("remove-step-{i}");
                            if self.confirm_button(ui, &id, "Remove this screen", Some(Icon::Trash)) {
                                op = Some(Op::Remove(i));
                            }
                            ui.add_enabled_ui(i + 1 < n, |ui| {
                                if theme::icon_button(ui, Icon::Down, "Later in the sequence", None).clicked() {
                                    op = Some(Op::Down(i));
                                }
                            });
                            ui.add_enabled_ui(i > 0, |ui| {
                                if theme::icon_button(ui, Icon::Up, "Earlier in the sequence", None).clicked() {
                                    op = Some(Op::Up(i));
                                }
                            });
                        });
                    });
                });
            ui.add_space(theme::SPACE_1);
        }
        if let Some(Op::Edit(i)) = op {
            self.edit_step(i);
        } else if let Some(op) = op {
            self.editing = None;
            match op {
                Op::Edit(_) => {}
                Op::Up(i) => self.seq.swap(i, i - 1),
                Op::Down(i) => self.seq.swap(i, i + 1),
                Op::Remove(i) => {
                    self.seq.remove(i);
                }
            }
            self.seq_selected = None;
            self.seq_changed();
        }

        theme::section(ui, "Playback");
        theme::field(ui, "Order", |ui| {
            theme::tabs(ui, &mut self.seq_random, &[(false, "In order"), (true, "Random")]);
        });
        ui.add_space(theme::SPACE_2);
        ui.checkbox(&mut self.seq_real, tr("Real times in the preview"));
        ui.label(theme::caption(
            "Off: the preview shows each screen 2 s at most, so that you see the transitions.",
        ));

        theme::section(ui, "Presets");
        theme::field(ui, "Save this sequence as", |ui| {
            ui.horizontal(|ui| {
                theme::text_line(ui, &mut self.seq_name, |t, ui| {
                    t.hint_text(tr("Lunch break"))
                        .desired_width(theme::room_beside(ui, tr("Save")))
                });
                let can = !self.seq_name.trim().is_empty() && !self.seq.is_empty();
                if ui.add_enabled(can, egui::Button::new(tr("Save"))).clicked() {
                    self.save_preset(ui);
                }
            });
        });
        if let Some(name) = self.preset_list(ui, self.presets.clone(), SEQ_EXT) {
            self.load_preset(ui, &name);
        }
    }

    fn current_sequence(&self) -> Sequence {
        Sequence {
            name: self.seq_name.trim().into(),
            random: self.seq_random,
            steps: self.seq.iter().map(|i| i.step.clone()).collect(),
        }
    }

    /// The action bar of the Sequence page: the status line and Send.
    pub(super) fn sequence_actions(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        egui::Panel::bottom("seq-actions")
            .frame(egui::Frame::new().fill(theme::surface()).inner_margin(theme::EDGE))
            .show(ui, |ui| {
                self.status_line(ui, None);
                let can = !self.seq.is_empty();
                if self.send_button(ui, "Send sequence", can)
                    && let Some(first) = self.shared.begin_frames(self.current_sequence().frames())
                {
                    self.notice = None;
                    self.transmit(first, actions);
                }
            });
    }

    fn save_preset(&mut self, ui: &egui::Ui) {
        let seq = self.current_sequence();
        let dir = self.presets_dir();
        let r = crate::store::write(&preset_path(&dir, &seq.name, SEQ_EXT), &seq.encode());
        match r {
            Ok(()) => self.note(ui, true, trf("Saved the preset {}.", &[&seq.name])),
            Err(e) => self.note(ui, false, trf("The preset is not saved: {}", &[&e])),
        }
        self.presets = list_presets(&dir, SEQ_EXT);
    }

    fn load_preset(&mut self, ui: &egui::Ui, name: &str) {
        let data = crate::store::read(&preset_path(&self.presets_dir(), name, SEQ_EXT)).ok();
        let Some(seq) = data.as_deref().and_then(Sequence::decode) else {
            return self.note(ui, false, trf("The preset {} cannot be read.", &[&name]));
        };
        self.seq = seq.steps.into_iter().map(SeqItem::new).collect();
        self.seq_random = seq.random;
        self.seq_name = seq.name;
        (self.seq_selected, self.editing) = (None, None);
        self.seq_changed();
        self.note(ui, true, trf("Loaded the preset {}.", &[&name]));
    }
}

/// The step of the hold time: finer for short times.
fn hold_step(ms: u32) -> u32 {
    if ms < 10_000 {
        500
    } else if ms < 60_000 {
        1000
    } else if ms < 600_000 {
        10_000
    } else {
        60_000
    }
}

/// A hold time as the stepper shows it: "4.5 s", "12 s" or "5 min 30 s".
fn hold_text(ms: u32) -> String {
    if ms < 10_000 {
        format!("{:.1} s", f64::from(ms) / 1000.0)
    } else if ms < 60_000 {
        format!("{} s", ms / 1000)
    } else if ms.is_multiple_of(60_000) {
        format!("{} min", ms / 60_000)
    } else {
        format!("{} min {} s", ms / 60_000, ms % 60_000 / 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_steps_and_text() {
        assert_eq!(
            (hold_step(500), hold_step(10_000), hold_step(60_000), hold_step(600_000)),
            (500, 1000, 10_000, 60_000)
        );
        assert_eq!(hold_text(4500), "4.5 s");
        assert_eq!(hold_text(12_000), "12 s");
        assert_eq!(hold_text(330_000), "5 min 30 s");
        assert_eq!(hold_text(3_600_000), "60 min");
    }
}
