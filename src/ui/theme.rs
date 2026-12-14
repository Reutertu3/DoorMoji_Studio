//! Design tokens and shared widgets of the Oxide family, from OxideFPV (`src/ui/theme.rs`). DESIGN.md gives the
//! values and the changes for DoorMoji Studio.

use crate::i18n::tr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, RichText, Shadow,
    Stroke, TextStyle, Vec2,
};

/// The three themes of the Oxide family.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Dark,
    Bright,
    Glass,
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// The colour roles of one theme.
pub struct Palette {
    pub surface: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub hairline: Color32,
    pub control_stroke: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub command: Color32,
    pub command_fill: Color32,
    pub on_command: Color32,
    pub engaged: Color32,
    pub caution: Color32,
    pub warning: Color32,
    pub field: Color32,
}

pub const DARK: Palette = Palette {
    surface: Color32::from_rgba_premultiplied(39, 39, 32, 235),
    raised: hex(0x36352D),
    hover: hex(0x424137),
    pressed: hex(0x4E4C41),
    hairline: hex(0x3D3C33),
    control_stroke: hex(0x8C8778),
    text: hex(0xF7EDDC),
    muted: hex(0xB8AE9C),
    command: hex(0xF29C72),
    command_fill: hex(0xB34C2A),
    on_command: hex(0xF7EDDC),
    engaged: hex(0xABBD86),
    caution: hex(0xF0B24A),
    warning: hex(0xFF7370),
    field: hex(0x0B0F13),
};

pub const LIGHT: Palette = Palette {
    surface: Color32::from_rgba_premultiplied(227, 218, 203, 235),
    raised: hex(0xEDE1CA),
    hover: hex(0xE4D6BC),
    pressed: hex(0xD9C9AC),
    hairline: hex(0xDCCFB7),
    control_stroke: hex(0x7A7465),
    text: hex(0x2A2A23),
    muted: hex(0x5C574B),
    command: hex(0x9A3B1C),
    command_fill: hex(0xB34C2A),
    on_command: hex(0xF7EDDC),
    engaged: hex(0x4E5B33),
    caution: hex(0x8A5700),
    warning: hex(0xB0241D),
    field: hex(0xFFFAF1),
};

/// Glass: a cool tint at 84 % over the video, light edges, white overlays for controls.
pub const GLASS: Palette = Palette {
    surface: Color32::from_rgba_premultiplied(15, 21, 29, 214),
    raised: Color32::from_rgba_premultiplied(20, 20, 20, 20),
    hover: Color32::from_rgba_premultiplied(36, 36, 36, 36),
    pressed: Color32::from_rgba_premultiplied(56, 56, 56, 56),
    hairline: Color32::from_rgba_premultiplied(51, 51, 51, 51),
    control_stroke: Color32::from_rgba_premultiplied(140, 140, 140, 140),
    text: hex(0xF2F6FA),
    muted: hex(0xC9D3DE),
    command: hex(0xA8D1FF),
    command_fill: hex(0x2F6FD6),
    on_command: hex(0xFFFFFF),
    engaged: hex(0xA8E09A),
    caution: hex(0xF7CD66),
    warning: hex(0xFF9A9A),
    field: Color32::from_rgba_premultiplied(0, 0, 0, 77),
};

static LOOK: AtomicU8 = AtomicU8::new(0);

pub fn look() -> Look {
    match LOOK.load(Ordering::Relaxed) {
        0 => Look::Dark,
        1 => Look::Bright,
        _ => Look::Glass,
    }
}

pub fn palette() -> &'static Palette {
    match look() {
        Look::Dark => &DARK,
        Look::Bright => &LIGHT,
        Look::Glass => &GLASS,
    }
}

pub fn radius_panel() -> u8 {
    if look() == Look::Glass {
        GLASS_RADIUS_PANEL
    } else {
        RADIUS_PANEL
    }
}

pub fn radius_control() -> u8 {
    if look() == Look::Glass {
        GLASS_RADIUS_CONTROL
    } else {
        RADIUS_CONTROL
    }
}

macro_rules! roles {
    ($($role:ident),*) => {
        $(pub fn $role() -> Color32 {
            palette().$role
        })*
    };
}
roles!(
    surface,
    hairline,
    text,
    muted,
    command,
    command_fill,
    on_command,
    engaged,
    caution,
    warning
);

// Spacing.
pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_6: f32 = 24.0;
pub const EDGE: f32 = SPACE_3;
pub const ANIMATION_TIME: f32 = 0.08;
pub const BAR_HEIGHT: f32 = 48.0;

// Radii.
pub const RADIUS_CONTROL: u8 = 2;
pub const RADIUS_PANEL: u8 = 4;
pub const GLASS_RADIUS_CONTROL: u8 = 8;
pub const GLASS_RADIUS_PANEL: u8 = 14;

// Type scale.
pub const TYPE_TITLE: f32 = 18.0;
pub const TYPE_READOUT: f32 = 22.0;
pub const TYPE_BODY: f32 = 14.0;
pub const TYPE_DATA: f32 = 14.0;
pub const TYPE_CAPTION: f32 = 12.0;

/// Touch: a control is 40 high (OGC: 28 for a mouse). With the 4 of spacing, a finger has 44 points.
pub const CONTROL_HEIGHT: f32 = 40.0;
pub const CHIP_HEIGHT: f32 = 22.0;
/// Touch: a square button with a drawn symbol, 40 × 40 (OGC: 24).
pub const ICON_BUTTON: f32 = 40.0;
/// The bottom navigation: icon and label for each page.
pub const NAV_HEIGHT: f32 = 56.0;
/// From this content width, the stage (preview) is a column at the left of the editor.
pub const WIDE_LAYOUT: f32 = 760.0;
/// The maximum width of an editor column and of the Settings page.
pub const PAGE_MAX: f32 = 560.0;
/// The preview of the display (800 x 480) is never wider than this.
pub const PREVIEW_MAX: f32 = 720.0;
/// Above the editor, the stage takes this part of the free height at most. With the soft keyboard open, the editor
/// keeps room to show the text field.
pub const STAGE_SHARE: f32 = 0.45;
/// A colour swatch of the pixel editor.
pub const SWATCH: f32 = 36.0;
/// The touch area of the resize handle of a layer.
pub const HANDLE: f32 = 40.0;
/// An emote in a gallery.
pub const EMOTE_TILE: f32 = 64.0;
/// The thumbnail of a screen in the sequence list, 5 : 3.
pub const THUMB: Vec2 = Vec2::new(96.0, 58.0);
/// A destructive button asks "Confirm?" for this time (s).
pub const CONFIRM_TIME: f64 = 4.0;

/// The fill of a button in its confirm step, with black text, in all themes (OGC).
pub fn confirm_fill() -> Color32 {
    hex(0xF0B24A)
}

const BOLD: &str = "bold";

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add("b612", include_bytes!("../../assets/fonts/B612-Regular.ttf"));
    add("b612-bold", include_bytes!("../../assets/fonts/B612-Bold.ttf"));
    add("b612-mono", include_bytes!("../../assets/fonts/B612Mono-Regular.ttf"));
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "b612".into());
    let mut bold = proportional.clone();
    bold[0] = "b612-bold".into();
    fonts.families.insert(FontFamily::Name(BOLD.into()), bold);
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "b612-mono".into());
    ctx.set_fonts(fonts);
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn install(ctx: &egui::Context, l: Look) {
    install_fonts(ctx);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(TYPE_CAPTION)),
            (TextStyle::Body, FontId::proportional(TYPE_BODY)),
            (TextStyle::Button, FontId::proportional(TYPE_BODY)),
            (TextStyle::Heading, bold(TYPE_TITLE)),
            (TextStyle::Monospace, FontId::monospace(TYPE_DATA)),
        ]
        .into();
        style.animation_time = ANIMATION_TIME;
        // No text selection: a long press on a label must not start one.
        style.interaction.selectable_labels = false;

        let s = &mut style.spacing;
        s.item_spacing = Vec2::splat(SPACE_2);
        s.button_padding = Vec2::new(SPACE_4, SPACE_2);
        s.interact_size = Vec2::new(CONTROL_HEIGHT, CONTROL_HEIGHT);
        s.icon_width = 22.0;
        s.icon_width_inner = 12.0;
        s.icon_spacing = SPACE_2;
        s.slider_width = 220.0;
        s.combo_height = 320.0;
        s.window_margin = Margin::same(SPACE_4 as i8);
        s.menu_margin = Margin::same(SPACE_2 as i8);
        s.indent = SPACE_4;
        s.scroll = egui::style::ScrollStyle::thin();
    });
    set_look(ctx, l);
}

/// Selects the palette, radii and shadows for all panels and widgets.
pub fn set_look(ctx: &egui::Context, l: Look) {
    LOOK.store(
        match l {
            Look::Dark => 0,
            Look::Bright => 1,
            Look::Glass => 2,
        },
        Ordering::Relaxed,
    );
    let p = palette();
    let (panel_radius, control_radius) = (radius_panel(), radius_control());
    ctx.all_styles_mut(|style| {
        style.visuals.dark_mode = l != Look::Bright;
        let v = &mut style.visuals;
        v.panel_fill = p.surface;
        v.window_fill = p.surface;
        v.window_stroke = Stroke::new(1.0, p.hairline);
        v.window_corner_radius = CornerRadius::same(panel_radius);
        v.menu_corner_radius = CornerRadius::same(panel_radius);
        v.window_shadow = panel_shadow();
        v.popup_shadow = Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: Color32::from_black_alpha(100),
        };
        v.extreme_bg_color = p.field;
        v.faint_bg_color = p.raised;
        v.selection.bg_fill = p.command_fill;
        v.selection.stroke = Stroke::new(1.0, p.on_command);
        v.hyperlink_color = p.command;

        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0, p.hairline);
        w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
        w.noninteractive.corner_radius = CornerRadius::same(control_radius);
        for (state, fill, stroke) in [
            (&mut w.inactive, p.raised, p.control_stroke),
            (&mut w.hovered, p.hover, p.muted),
            (&mut w.active, p.pressed, p.text),
            (&mut w.open, p.hover, p.muted),
        ] {
            state.corner_radius = CornerRadius::same(control_radius);
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, stroke);
            state.fg_stroke = Stroke::new(1.0, p.text);
            state.expansion = 0.0;
        }
    });
}

fn panel_shadow() -> Shadow {
    if look() == Look::Glass {
        Shadow {
            offset: [0, 10],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(90),
        }
    } else {
        Shadow {
            offset: [0, 6],
            blur: 20,
            spread: 0,
            color: Color32::from_black_alpha(102),
        }
    }
}

pub fn panel() -> Frame {
    Frame::new()
        .fill(surface())
        .stroke(Stroke::new(1.0, hairline()))
        .corner_radius(radius_panel())
        .inner_margin(Margin::same(SPACE_4 as i8))
        .shadow(panel_shadow())
}

pub fn title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(tr(text)).heading());
}

/// The heading of a section in a panel, 16 below the section above it.
pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(SPACE_4);
    ui.label(RichText::new(tr(text)).strong());
    ui.add_space(SPACE_1);
}

pub fn caption(text: impl Into<String>) -> RichText {
    let text: String = text.into();
    RichText::new(tr(&text)).size(TYPE_CAPTION).color(muted())
}

pub fn data(text: impl Into<String>) -> RichText {
    RichText::new(text).size(TYPE_DATA)
}

pub fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(tr(text)).color(on_command())).fill(command_fill())
}

/// The symbols of [`icon_button`] and of the navigation, drawn as lines in a 16 × 16 area.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Close,
    Plus,
    Minus,
    Undo,
    Trash,
    Up,
    Down,
    Play,
    Pause,
    Previous,
    Next,
    Stop,
    /// Four corners: full screen.
    Expand,
    /// A screen frame: the Screen page.
    Screen,
    /// Two screen frames: the Sequence page.
    Sequence,
    /// Three sliders: the Settings page.
    Settings,
}

/// Draws `icon` centred in `rect` (16 × 16) in `color`.
pub fn paint_icon(painter: &egui::Painter, center: egui::Pos2, icon: Icon, color: Color32) {
    let a = egui::Rect::from_center_size(center, Vec2::splat(16.0));
    let p = |x: f32, y: f32| a.min + Vec2::new(x, y);
    let line = Stroke::new(2.0, color);
    let lines = |pts: &[(f32, f32)]| {
        painter.add(egui::Shape::line(pts.iter().map(|&(x, y)| p(x, y)).collect(), line));
    };
    let fill = |pts: &[(f32, f32)]| {
        painter.add(egui::Shape::convex_polygon(
            pts.iter().map(|&(x, y)| p(x, y)).collect(),
            color,
            Stroke::NONE,
        ));
    };
    let frame = |x0: f32, y0: f32, x1: f32, y1: f32| {
        painter.rect_stroke(
            egui::Rect::from_min_max(p(x0, y0), p(x1, y1)),
            1.0,
            Stroke::new(1.5, color),
            egui::StrokeKind::Middle,
        );
    };
    match icon {
        Icon::Close => {
            lines(&[(2.0, 2.0), (14.0, 14.0)]);
            lines(&[(14.0, 2.0), (2.0, 14.0)]);
        }
        Icon::Plus => {
            lines(&[(8.0, 2.0), (8.0, 14.0)]);
            lines(&[(2.0, 8.0), (14.0, 8.0)]);
        }
        Icon::Minus => lines(&[(2.0, 8.0), (14.0, 8.0)]),
        Icon::Undo => {
            lines(&[(13.0, 14.0), (13.0, 8.0), (11.0, 6.0), (3.0, 6.0)]);
            lines(&[(6.0, 3.0), (3.0, 6.0), (6.0, 9.0)]);
        }
        Icon::Trash => {
            lines(&[(2.0, 4.0), (14.0, 4.0)]);
            lines(&[(6.0, 4.0), (6.0, 2.0), (10.0, 2.0), (10.0, 4.0)]);
            lines(&[(4.0, 4.0), (5.0, 14.0), (11.0, 14.0), (12.0, 4.0)]);
        }
        Icon::Up => lines(&[(3.0, 11.0), (8.0, 5.0), (13.0, 11.0)]),
        Icon::Down => lines(&[(3.0, 5.0), (8.0, 11.0), (13.0, 5.0)]),
        Icon::Play => fill(&[(4.0, 2.0), (14.0, 8.0), (4.0, 14.0)]),
        Icon::Pause => {
            fill(&[(3.0, 2.0), (6.5, 2.0), (6.5, 14.0), (3.0, 14.0)]);
            fill(&[(9.5, 2.0), (13.0, 2.0), (13.0, 14.0), (9.5, 14.0)]);
        }
        Icon::Previous => {
            lines(&[(3.0, 2.0), (3.0, 14.0)]);
            fill(&[(14.0, 2.0), (5.0, 8.0), (14.0, 14.0)]);
        }
        Icon::Next => {
            lines(&[(13.0, 2.0), (13.0, 14.0)]);
            fill(&[(2.0, 2.0), (11.0, 8.0), (2.0, 14.0)]);
        }
        Icon::Stop => fill(&[(3.0, 3.0), (13.0, 3.0), (13.0, 13.0), (3.0, 13.0)]),
        Icon::Expand => {
            lines(&[(1.0, 6.0), (1.0, 1.0), (6.0, 1.0)]);
            lines(&[(10.0, 1.0), (15.0, 1.0), (15.0, 6.0)]);
            lines(&[(15.0, 10.0), (15.0, 15.0), (10.0, 15.0)]);
            lines(&[(6.0, 15.0), (1.0, 15.0), (1.0, 10.0)]);
        }
        Icon::Screen => {
            frame(1.0, 3.0, 15.0, 12.0);
            lines(&[(5.0, 15.0), (11.0, 15.0)]);
        }
        Icon::Sequence => {
            frame(5.0, 1.0, 15.0, 8.0);
            frame(1.0, 6.0, 11.0, 14.0);
        }
        Icon::Settings => {
            for (y, x) in [(3.0, 11.0), (8.0, 5.0), (13.0, 9.0)] {
                lines(&[(1.0, y), (15.0, y)]);
                painter.circle(p(x, y), 2.5, surface(), Stroke::new(1.5, color));
            }
        }
    }
}

/// A square button with a symbol. `name` is the accessible name and the tooltip.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, name: &str, tint: Option<Color32>) -> egui::Response {
    let name = tr(name);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(ICON_BUTTON), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
    let v = ui.style().interact(&response);
    ui.painter().rect(
        rect,
        radius_control(),
        v.weak_bg_fill,
        v.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let color = if ui.is_enabled() {
        tint.unwrap_or(v.fg_stroke.color)
    } else {
        muted().gamma_multiply(0.5)
    };
    paint_icon(ui.painter(), rect.center(), icon, color);
    response.on_hover_text(name)
}

/// An icon button that acts once when pressed, and again every 0.1 s after 0.4 s while it stays pressed.
fn repeat_button(ui: &mut egui::Ui, icon: Icon, name: &str) -> bool {
    let r = icon_button(ui, icon, name, None);
    let now = ui.input(|i| i.time);
    let held: Option<(f64, f64)> = ui.data(|d| d.get_temp(r.id)); // (pressed at, last step at)
    if r.is_pointer_button_down_on() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        let (fire, state) = match held {
            None => (true, (now, now)),
            Some((at, last)) if now - at > 0.4 && now - last > 0.1 => (true, (at, now)),
            Some(s) => (false, s),
        };
        ui.data_mut(|d| d.insert_temp(r.id, state));
        return fire;
    }
    if held.is_some() {
        ui.data_mut(|d| d.remove::<(f64, f64)>(r.id));
        return false;
    }
    r.clicked() // the keyboard
}

/// A value with − and + buttons, between the limits of `range`. `step` gives the step from the value; `text` shows the
/// value. No number field: it needs the system keyboard, and steps are enough here. Returns true on a change.
pub fn stepper(
    ui: &mut egui::Ui,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    step: impl Fn(u32) -> u32,
    text: &str,
) -> bool {
    let old = *value;
    ui.spacing_mut().item_spacing.x = SPACE_1;
    ui.add_enabled_ui(old > *range.start(), |ui| {
        if repeat_button(ui, Icon::Minus, "Less") {
            let s = step(old.saturating_sub(1));
            *value = (old.saturating_sub(1) / s * s).max(*range.start());
        }
    });
    ui.add(egui::Label::new(text).selectable(false));
    ui.add_enabled_ui(old < *range.end(), |ui| {
        if repeat_button(ui, Icon::Plus, "More") {
            let s = step(old);
            *value = ((old / s + 1) * s).min(*range.end());
        }
    });
    *value != old
}

/// A button with a symbol before its label.
pub fn tool_button(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    let label = tr(label);
    let galley = egui::WidgetText::from(label).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Button,
    );
    let size = Vec2::new(SPACE_3 + 16.0 + SPACE_2 + galley.size().x + SPACE_4, CONTROL_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let v = ui.style().interact(&response);
    let painter = ui.painter();
    painter.rect(
        rect,
        radius_control(),
        v.weak_bg_fill,
        v.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let color = if ui.is_enabled() { v.fg_stroke.color } else { muted() };
    paint_icon(
        painter,
        egui::pos2(rect.left() + SPACE_3 + 8.0, rect.center().y),
        icon,
        color,
    );
    painter.galley(
        egui::pos2(
            rect.left() + SPACE_3 + 16.0 + SPACE_2,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
    response
}

/// One page of the bottom navigation. The selected page has its icon and label in `command` and a rust line at
/// the top edge.
pub fn nav_item(ui: &mut egui::Ui, width: f32, icon: Icon, label: &str, selected: bool) -> egui::Response {
    let label = tr(label);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, NAV_HEIGHT), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, 0.0, palette().hover);
    }
    let color = if selected { command() } else { muted() };
    if selected {
        painter.rect_filled(
            egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), 3.0)),
            0.0,
            command_fill(),
        );
    }
    paint_icon(painter, egui::pos2(rect.center().x, rect.top() + 18.0), icon, color);
    painter.text(
        egui::pos2(rect.center().x, rect.top() + 40.0),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(TYPE_CAPTION),
        color,
    );
    response
}

/// Equal parts across the full width, one selected: a choice between a few values. One frame with a raised part for
/// the selected value; the command colour stays for actions and the page navigation.
pub fn tabs<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    let (rect, frame) = ui.allocate_exact_size(Vec2::new(ui.available_width(), CONTROL_HEIGHT), egui::Sense::hover());
    let radius = radius_control();
    let p = palette();
    ui.painter().rect(
        rect,
        radius,
        p.field,
        egui::Stroke::new(1.0, p.hairline),
        egui::StrokeKind::Inside,
    );
    let w = rect.width() / options.len() as f32;
    for (i, &(v, label)) in options.iter().enumerate() {
        let label = tr(label);
        let part = egui::Rect::from_min_size(rect.min + Vec2::new(w * i as f32, 0.0), Vec2::new(w, rect.height()));
        let response = ui.interact(part, frame.id.with(i), egui::Sense::click());
        let selected = *value == v;
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, label));
        let fill = if selected {
            p.pressed
        } else if response.hovered() {
            p.raised
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(part.shrink(3.0), radius, fill);
        let font = if selected {
            bold(TYPE_BODY)
        } else {
            FontId::proportional(TYPE_BODY)
        };
        let color = if selected { p.text } else { p.muted };
        ui.painter()
            .text(part.center(), egui::Align2::CENTER_CENTER, label, font, color);
        if response.clicked() && !selected {
            *value = v;
            changed = true;
        }
    }
    changed
}

/// A section that opens with a tap. `summary`: its state in one line, at the right of the closed header.
pub fn fold<R>(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    summary: &str,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let (title, summary) = (tr(title), tr(summary));
    ui.add_space(SPACE_2);
    let id = ui.make_persistent_id(id);
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    let open = state.is_open();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), CONTROL_HEIGHT), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    if response.hovered() {
        ui.painter().rect_filled(rect, radius_control(), palette().raised);
    }
    let painter = ui.painter();
    painter.line_segment([rect.left_top(), rect.right_top()], egui::Stroke::new(1.0, hairline()));
    let y = rect.center().y;
    painter.text(
        egui::pos2(rect.left(), y),
        egui::Align2::LEFT_CENTER,
        title,
        bold(TYPE_BODY),
        text(),
    );
    let mark = if open { "−" } else { "+" };
    painter.text(
        egui::pos2(rect.right() - SPACE_2, y),
        egui::Align2::RIGHT_CENTER,
        mark,
        bold(TYPE_TITLE),
        muted(),
    );
    if !open && !summary.is_empty() {
        let galley = painter.layout_no_wrap(summary.into(), FontId::proportional(TYPE_CAPTION), muted());
        let x = (rect.right() - SPACE_6 - galley.size().x).max(rect.left() + rect.width() / 2.0);
        let clip = egui::Rect::from_x_y_ranges(x..=rect.right() - SPACE_6, rect.y_range());
        painter
            .with_clip_rect(clip)
            .galley(egui::pos2(x, y - galley.size().y / 2.0), galley, muted());
    }
    if response.clicked() {
        state.toggle(ui);
    }
    state.store(ui.ctx());
    state.show_body_unindented(ui, |ui| add(ui)).map(|r| r.inner)
}

/// A control with its label above it, as a caption.
pub fn field<R>(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(SPACE_1);
    ui.label(RichText::new(tr(label)).size(TYPE_CAPTION).color(muted()));
    add(ui)
}

/// A state annunciator: coloured text in a frame of the same colour, sized to its text.
pub fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    let text = tr(text);
    let galley = egui::WidgetText::from(RichText::new(text).color(color)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Body,
    );
    let size = Vec2::new(galley.size().x + 2.0 * SPACE_2, CHIP_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        RADIUS_CONTROL,
        color.gamma_multiply(0.10),
        Stroke::new(1.0, color),
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
}

/// A chip in a narrow column: a text that is too wide goes on more lines, at its spaces.
pub fn chip_fitted(ui: &mut egui::Ui, text: &str, color: Color32, width: f32) {
    let one_line = egui::WidgetText::from(RichText::new(text)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Body,
    );
    if one_line.size().x + 2.0 * SPACE_2 <= width {
        chip(ui, text, color);
        return;
    }
    let galley = egui::WidgetText::from(RichText::new(text.replace(' ', "\n")).color(color)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Body,
    );
    let size = Vec2::new(galley.size().x + 2.0 * SPACE_2, galley.size().y + 2.0 * SPACE_1);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        RADIUS_CONTROL,
        color.gamma_multiply(0.10),
        Stroke::new(1.0, color),
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
}

/// A caption above its value, as one label: it centres in a row like any other widget.
pub fn readout(ui: &mut egui::Ui, caption_text: &str, value: &str, color: Color32) {
    readout_parts(ui, caption_text, &[(value, color)]);
}

/// A readout whose value has parts in different colours.
pub fn readout_parts(ui: &mut egui::Ui, caption_text: &str, parts: &[(&str, Color32)]) {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &format!("{caption_text}\n"),
        0.0,
        egui::TextFormat::simple(FontId::proportional(TYPE_CAPTION), muted()),
    );
    for (text, color) in parts {
        job.append(
            text,
            0.0,
            egui::TextFormat::simple(FontId::proportional(TYPE_DATA), *color),
        );
    }
    ui.add(egui::Label::new(job).extend());
}

/// An entry of a navigation rail: full width, no frame, `command_fill` when selected.
pub fn nav_button(ui: &mut egui::Ui, selected: bool, label: &str, width: f32) -> egui::Response {
    let text = if selected {
        RichText::new(label).color(on_command())
    } else {
        RichText::new(label)
    };
    let mut button = egui::Button::new(text).min_size(Vec2::new(width, CONTROL_HEIGHT));
    // Without a fill and a frame, but with the padding of a button, so all labels align.
    button = if selected {
        button.fill(command_fill())
    } else {
        button.fill(Color32::TRANSPARENT).stroke(Stroke::NONE)
    };
    ui.add(button)
}

/// A row of options of which one is selected (theme, channel width).
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_1;
        for &(v, label) in options {
            let label = tr(label);
            let selected = *value == v;
            let text = if selected {
                RichText::new(label).color(on_command())
            } else {
                RichText::new(label)
            };
            let mut button = egui::Button::new(text).min_size(Vec2::new(72.0, CONTROL_HEIGHT));
            if selected {
                button = button.fill(command_fill());
            }
            if ui.add(button).clicked() && !selected {
                *value = v;
                changed = true;
            }
        }
    });
    changed
}

/// A framed part of a page with its heading: the controls in it belong together.
pub fn group<R>(ui: &mut egui::Ui, heading: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(SPACE_4);
    Frame::new()
        .stroke(Stroke::new(1.0, hairline()))
        .corner_radius(radius_control())
        .inner_margin(Margin::same(SPACE_3 as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr(heading)).strong());
            add(ui)
        })
        .inner
}

/// The focused text field for the soft keyboard of Android: its text and selection (char indices, start ≤ end).
#[derive(Clone, PartialEq, Debug)]
pub struct Ime {
    pub id: egui::Id,
    pub text: String,
    pub sel: (usize, usize),
}

fn ime_in() -> egui::Id {
    egui::Id::unique("doormoji-ime-in")
}

fn ime_out() -> egui::Id {
    egui::Id::unique("doormoji-ime-out")
}

/// The platform: the soft keyboard changed the text of the focused field. The field takes it in the next frame.
pub fn ime_edit(ctx: &egui::Context, text: String, sel: (usize, usize)) {
    ctx.data_mut(|d| d.insert_temp(ime_in(), (text, sel)));
}

/// The platform, after a frame: the focused field, None without one.
pub fn ime_state(ctx: &egui::Context) -> Option<Ime> {
    ctx.data_mut(|d| {
        d.remove::<(String, (usize, usize))>(ime_in());
        let ime = d.get_temp(ime_out());
        d.remove::<Ime>(ime_out());
        ime
    })
}

/// A one-line text field. `style` sets hint, width and limits.
pub fn text_line(
    ui: &mut egui::Ui,
    text: &mut String,
    style: impl for<'t> FnOnce(egui::TextEdit<'t>, &egui::Ui) -> egui::TextEdit<'t>,
) -> egui::Response {
    let out = style(egui::TextEdit::singleline(text), ui).show(ui);
    text_field(ui, text, out, false)
}

/// A text field with more lines.
pub fn text_area(
    ui: &mut egui::Ui,
    text: &mut String,
    style: impl for<'t> FnOnce(egui::TextEdit<'t>, &egui::Ui) -> egui::TextEdit<'t>,
) -> egui::Response {
    let out = style(egui::TextEdit::multiline(text), ui).show(ui);
    text_field(ui, text, out, true)
}

fn text_field(
    ui: &mut egui::Ui,
    text: &mut String,
    out: egui::text_edit::TextEditOutput,
    multiline: bool,
) -> egui::Response {
    use egui::text::CCursor;
    use egui::text_selection::CCursorRange;
    let mut response = out.response.response;
    if !response.has_focus() {
        return response;
    }
    let mut state = out.state;
    let edit = ui.ctx().data_mut(|d| {
        let e = d.get_temp::<(String, (usize, usize))>(ime_in());
        d.remove::<(String, (usize, usize))>(ime_in());
        e
    });
    if let Some((new, (a, b))) = edit {
        *text = if multiline { new } else { new.replace(['\n', '\r'], "") };
        let n = text.chars().count();
        state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(a.min(n)), CCursor::new(b.min(n)))));
        state.clone().store(ui.ctx(), response.id);
        response.mark_changed();
        ui.ctx().request_repaint();
    }
    let n = text.chars().count();
    let sel = state.cursor.char_range().map_or((n, n), |r| {
        let (a, b) = (r.primary.index.0.min(n), r.secondary.index.0.min(n));
        (a.min(b), a.max(b))
    });
    let ime = Ime {
        id: response.id,
        text: text.clone(),
        sel,
    };
    ui.ctx().data_mut(|d| d.insert_temp(ime_out(), ime));
    response
}

/// The width that a text field can take in a row with a button `label` at its right.
pub fn room_beside(ui: &egui::Ui, label: &str) -> f32 {
    let galley = egui::WidgetText::from(label).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Button,
    );
    let button = galley.size().x + 2.0 * ui.spacing().button_padding.x;
    (ui.available_width() - button - ui.spacing().item_spacing.x - 2.0).max(80.0)
}
