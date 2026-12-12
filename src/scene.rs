//! The Compose tab: text and pixel art as layers on the 800 x 480 screen. The app draws the layers into one IMAGE,
//! so the display needs no new message type. The text uses B612 Bold, as the TEXT message on the display.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use image::{Rgba, RgbaImage};

use crate::emotes::PALETTE;
use crate::media;
use crate::proto::{HEIGHT, Image, Rgb, WIDTH};

static FONT: &[u8] = include_bytes!("../assets/fonts/B612-Bold.ttf");

/// Largest cell of a pixel layer: a 16 x 16 emote fills the height of the screen.
pub const MAX_SCALE: u16 = 30;
/// The largest side of a sprite: each OpenGL ES 3 device can make textures of this size.
pub const MAX_SIDE: usize = 2048;
/// Coverage steps of the text edge: few colours, so the palette stays exact.
const EDGE_STEPS: f32 = 7.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    /// Lines, centred on each other. size: the pixel height of the font, as in TEXT.
    Text { text: String, size: u16, color: Rgb },
    /// Indices into [`PALETTE`]; the index `clear` is transparent. scale: one cell in screen pixels.
    Pixels {
        w: usize,
        h: usize,
        px: Vec<u8>,
        clear: u8,
        scale: u16,
    },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Layer {
    pub kind: Kind,
    /// The top left corner on the screen. It can be off the screen.
    pub x: i32,
    pub y: i32,
}

/// A layer at its size on the screen, RGBA (not premultiplied).
pub struct Sprite {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<[u8; 4]>,
}

impl Kind {
    pub fn sprite(&self) -> Sprite {
        match self {
            Kind::Text { text, size, color } => text_sprite(text, *size, *color, None),
            Kind::Pixels { w, h, px, clear, scale } => {
                let s = usize::from(*scale).max(1);
                let (sw, sh) = (w * s, h * s);
                let mut rgba = vec![[0; 4]; sw * sh];
                for (i, out) in rgba.iter_mut().enumerate() {
                    let i = px.get((i / sw / s) * w + (i % sw) / s).copied().unwrap_or(*clear);
                    if i != *clear {
                        let c = PALETTE[usize::from(i) % PALETTE.len()];
                        *out = [c[0], c[1], c[2], 255];
                    }
                }
                Sprite { w: sw, h: sh, rgba }
            }
        }
    }

    /// Sets the size so that the layer is about `height` screen pixels high. `from`: the height at `self`.
    pub fn set_height(&mut self, height: f32, from: usize) {
        match self {
            Kind::Text { size, .. } => {
                *size = (f32::from(*size) * height / from.max(1) as f32)
                    .round()
                    .clamp(8.0, 480.0) as u16;
            }
            Kind::Pixels { h, scale, .. } => {
                *scale = (height / (*h).max(1) as f32).round().clamp(1.0, f32::from(MAX_SCALE)) as u16;
            }
        }
    }
}

/// The lines of `text`, centred on each other. `wrap`: break lines at spaces to stay in this width.
fn text_sprite(text: &str, size: u16, color: Rgb, wrap: Option<f32>) -> Sprite {
    let empty = Sprite {
        w: 1,
        h: 1,
        rgba: vec![[0; 4]],
    };
    let Ok(font) = FontRef::try_from_slice(FONT) else {
        return empty;
    };
    let f = font.as_scaled(PxScale::from(f32::from(size)));
    let advance = |line: &str| {
        let (mut x, mut prev) = (0.0, None);
        for c in line.chars() {
            let id = f.glyph_id(c);
            if let Some(p) = prev {
                x += f.kern(p, id);
            }
            x += f.h_advance(id);
            prev = Some(id);
        }
        x
    };
    let mut lines: Vec<String> = Vec::new();
    for para in text.lines() {
        let Some(max) = wrap else {
            lines.push(para.into());
            continue;
        };
        let mut line = String::new();
        for word in para.split(' ') {
            let next = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && advance(&next) > max {
                lines.push(std::mem::replace(&mut line, word.into()));
            } else {
                line = next;
            }
        }
        lines.push(line);
    }
    let widths: Vec<f32> = lines.iter().map(|l| advance(l)).collect();
    let width = widths.iter().copied().fold(0.0, f32::max);
    let line_h = f.height() + f.line_gap();

    let mut glyphs = Vec::new();
    for (i, (line, lw)) in lines.iter().zip(&widths).enumerate() {
        let (mut x, mut prev) = ((width - lw) / 2.0, None);
        let y = i as f32 * line_h + f.ascent();
        for c in line.chars() {
            let id = f.glyph_id(c);
            if let Some(p) = prev {
                x += f.kern(p, id);
            }
            if let Some(o) = font.outline_glyph(id.with_scale_and_position(f.scale(), point(x, y))) {
                glyphs.push(o);
            }
            x += f.h_advance(id);
            prev = Some(id);
        }
    }
    // The box of the lines, and the parts of glyphs that are outside of it.
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f32, 0.0f32, width, lines.len() as f32 * line_h);
    for g in &glyphs {
        let b = g.px_bounds();
        (x0, y0, x1, y1) = (x0.min(b.min.x), y0.min(b.min.y), x1.max(b.max.x), y1.max(b.max.y));
    }
    let (x0, y0) = (x0.floor(), y0.floor());
    let (w, h) = ((x1 - x0).ceil() as usize, (y1 - y0).ceil() as usize);
    // A larger texture stops egui, and the screen shows only 800 x 480.
    let (w, h) = (w.min(MAX_SIDE), h.min(MAX_SIDE));
    if w == 0 || h == 0 {
        return empty;
    }
    let mut rgba = vec![[color[0], color[1], color[2], 0]; w * h];
    for g in &glyphs {
        let b = g.px_bounds();
        let (ox, oy) = ((b.min.x - x0).round() as usize, (b.min.y - y0).round() as usize);
        g.draw(|gx, gy, c| {
            let (x, y) = (ox + gx as usize, oy + gy as usize);
            if x < w && y < h {
                let a = ((c.clamp(0.0, 1.0) * EDGE_STEPS).round() * 255.0 / EDGE_STEPS) as u8;
                let p = &mut rgba[y * w + x][3];
                *p = (*p).max(a);
            }
        });
    }
    Sprite { w, h, rgba }
}

/// A TEXT screen as the display shows it: wrapped to 768 pixels (or one line) and centred.
pub fn text_screen(t: &crate::proto::OwnedText) -> RgbaImage {
    let wrap = (!t.scroll).then_some(WIDTH as f32 - 32.0);
    let text = if t.scroll {
        t.text.replace('\n', " ")
    } else {
        t.text.clone()
    };
    let sprite = text_sprite(&text, t.size.clamp(8, 480), t.fg, wrap);
    let mut canvas = RgbaImage::from_pixel(WIDTH, HEIGHT, Rgba([t.bg[0], t.bg[1], t.bg[2], 255]));
    let (x, y) = (
        (WIDTH as i32 - sprite.w as i32) / 2,
        (HEIGHT as i32 - sprite.h as i32) / 2,
    );
    blit(&mut canvas, &sprite, x, y);
    canvas
}

fn blit(canvas: &mut RgbaImage, s: &Sprite, x0: i32, y0: i32) {
    for sy in 0..s.h {
        let y = y0 + sy as i32;
        if !(0..HEIGHT as i32).contains(&y) {
            continue;
        }
        for sx in 0..s.w {
            let x = x0 + sx as i32;
            let src = s.rgba[sy * s.w + sx];
            if !(0..WIDTH as i32).contains(&x) || src[3] == 0 {
                continue;
            }
            let a = u32::from(src[3]);
            let d = canvas.get_pixel_mut(x as u32, y as u32);
            for i in 0..3 {
                d[i] = ((u32::from(src[i]) * a + u32::from(d[i]) * (255 - a) + 127) / 255) as u8;
            }
        }
    }
}

/// The screen with all layers, the first one at the back.
pub fn render(layers: &[Layer], bg: Rgb) -> Image {
    let mut canvas = RgbaImage::from_pixel(WIDTH, HEIGHT, Rgba([bg[0], bg[1], bg[2], 255]));
    for l in layers {
        blit(&mut canvas, &l.kind.sprite(), l.x, l.y);
    }
    media::quantize(&[(0, canvas)], bg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto;

    fn at(im: &Image, x: usize, y: usize) -> Rgb {
        im.palette[usize::from(im.frames[0].1[y * usize::from(im.width) + x])]
    }

    #[test]
    fn long_text_stays_a_texture() {
        let s = text_sprite(&"Back in five minutes ".repeat(10), 480, [255; 3], None);
        assert_eq!((s.w, s.rgba.len()), (MAX_SIDE, s.w * s.h));
    }

    #[test]
    fn pixel_layer_is_scaled_and_clear_is_transparent() {
        let bg = [0x10, 0x20, 0x30];
        let layer = Layer {
            kind: Kind::Pixels {
                w: 2,
                h: 1,
                px: vec![1, 0],
                clear: 0,
                scale: 3,
            },
            x: 10,
            y: 20,
        };
        let im = render(&[layer], bg);
        assert_eq!((im.width, im.height), (800, 480));
        assert_eq!(at(&im, 10, 20), PALETTE[1]);
        assert_eq!(at(&im, 12, 22), PALETTE[1]);
        assert_eq!(at(&im, 13, 20), bg);
        assert_eq!(at(&im, 9, 20), bg);
        assert_eq!(im.palette.len(), 2);
        assert!(proto::image(&im).is_ok());
    }

    #[test]
    fn text_has_few_exact_colours() {
        let fg = [0xF7, 0xED, 0xDC];
        let layer = Layer {
            kind: Kind::Text {
                text: "Come in\nBusy".into(),
                size: 96,
                color: fg,
            },
            x: 100,
            y: 100,
        };
        let s = layer.kind.sprite();
        assert!(s.w > 96 && s.h >= 2 * 96, "{} x {}", s.w, s.h);
        let im = render(&[layer], [0, 0, 0]);
        assert!(im.palette.contains(&fg));
        assert!(im.palette.len() <= EDGE_STEPS as usize + 1, "{}", im.palette.len());
        // Nothing outside of the sprite.
        assert_eq!(at(&im, 99, 99), [0, 0, 0]);
        assert_eq!(at(&im, 100 + s.w, 100 + s.h), [0, 0, 0]);
    }

    #[test]
    fn text_screen_wraps() {
        let t = crate::proto::OwnedText {
            text: "This text is too long for one line".into(),
            fg: [255; 3],
            bg: [0; 3],
            size: 96,
            scroll: false,
        };
        let rows_with_text = |im: &RgbaImage| {
            (0..HEIGHT)
                .filter(|&y| (0..WIDTH).any(|x| im.get_pixel(x, y)[0] > 128))
                .count()
        };
        let wrapped = rows_with_text(&text_screen(&t));
        let one_line = rows_with_text(&text_screen(&crate::proto::OwnedText { scroll: true, ..t }));
        assert!(2 * wrapped > 3 * one_line, "{wrapped} {one_line}");
    }

    #[test]
    fn layers_off_the_screen_are_cut() {
        let kind = Kind::Pixels {
            w: 16,
            h: 16,
            px: vec![1; 256],
            clear: 0,
            scale: 30,
        };
        let layers = [
            Layer {
                kind: kind.clone(),
                x: -5000,
                y: 0,
            },
            Layer { kind, x: 790, y: 470 },
        ];
        let im = render(&layers, [0, 0, 0]);
        assert_eq!(at(&im, 0, 0), [0, 0, 0]);
        assert_eq!(at(&im, 799, 479), PALETTE[1]);
    }

    #[test]
    fn set_height() {
        let mut t = Kind::Text {
            text: "A".into(),
            size: 100,
            color: [255; 3],
        };
        t.set_height(240.0, 120);
        assert!(matches!(t, Kind::Text { size: 200, .. }));
        t.set_height(1e6, 1);
        assert!(matches!(t, Kind::Text { size: 480, .. }));
        let mut p = Kind::Pixels {
            w: 16,
            h: 16,
            px: vec![0; 256],
            clear: 0,
            scale: 1,
        };
        p.set_height(130.0, 16);
        assert!(matches!(p, Kind::Pixels { scale: 8, .. }));
        p.set_height(0.0, 128);
        assert!(matches!(p, Kind::Pixels { scale: 1, .. }));
    }
}
