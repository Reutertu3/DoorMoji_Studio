//! Image files (PNG, JPEG, WebP, BMP, GIF with animation) to an indexed [`Image`] that fits the display: the
//! screen size, its memory (`MAX_DECODED`) and one message (`MAX_PAYLOAD`).

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::Cursor;

use image::imageops::FilterType;
use image::{AnimationDecoder, ImageFormat, RgbaImage};

use crate::proto::{self, EncodeError, HEIGHT, Image, Rgb, WIDTH};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fit {
    /// The whole picture, with a border.
    Fit,
    /// The full screen; the picture is cut at two edges.
    Fill,
}

/// A loaded image and the encoded message for it.
pub struct Loaded {
    pub image: Image,
    pub message: Vec<u8>,
    pub note: String,
}

fn decode(bytes: &[u8]) -> Result<Vec<(u16, RgbaImage)>, String> {
    let format = image::guess_format(bytes).map_err(|_| "This file is not an image that DoorMoji Studio knows.")?;
    let frames = match format {
        ImageFormat::Gif => {
            image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).and_then(|d| d.into_frames().collect_frames())
        }
        ImageFormat::WebP => {
            image::codecs::webp::WebPDecoder::new(Cursor::new(bytes)).and_then(|d| d.into_frames().collect_frames())
        }
        _ => image::load_from_memory_with_format(bytes, format).map(|i| vec![image::Frame::new(i.into_rgba8())]),
    }
    .map_err(|e| format!("The image cannot be read: {e}"))?;
    if frames.is_empty() {
        return Err("The image has no frames.".into());
    }
    Ok(frames
        .into_iter()
        .map(|f| {
            let (n, d) = f.delay().numer_denom_ms();
            let ms = n.checked_div(d).map_or(100, |ms| ms.clamp(20, 60_000) as u16);
            (ms, f.into_buffer())
        })
        .collect())
}

/// The palette: the exact colours if there are 256 or fewer (pixel art, most GIFs), else NeuQuant.
pub fn quantize(frames: &[(u16, RgbaImage)], background: Rgb) -> Image {
    let rgb = |p: &image::Rgba<u8>| -> Rgb {
        // Transparent pixels show the background.
        if p[3] < 128 { background } else { [p[0], p[1], p[2]] }
    };
    let (w, h) = frames[0].1.dimensions();
    let mut exact: HashMap<Rgb, u8> = HashMap::new();
    let mut palette = Vec::new();
    'scan: for (_, f) in frames {
        for p in f.pixels() {
            let c = rgb(p);
            if let Entry::Vacant(e) = exact.entry(c) {
                if palette.len() == 256 {
                    palette.clear();
                    break 'scan;
                }
                e.insert(palette.len() as u8);
                palette.push(c);
            }
        }
    }
    let out_frames = if !palette.is_empty() {
        frames
            .iter()
            .map(|(d, f)| (*d, f.pixels().map(|p| exact[&rgb(p)]).collect()))
            .collect()
    } else {
        // Train on a sample of at most ~1 M pixels of all frames.
        let step = (frames.len() * (w * h) as usize / 1_000_000).max(1);
        let mut sample = Vec::new();
        for (_, f) in frames {
            for p in f.pixels().step_by(step) {
                let c = rgb(p);
                sample.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        let nq = color_quant::NeuQuant::new(10, 256, &sample);
        palette = nq.color_map_rgb().chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
        frames
            .iter()
            .map(|(d, f)| {
                (
                    *d,
                    f.pixels()
                        .map(|p| {
                            let c = rgb(p);
                            nq.index_of(&[c[0], c[1], c[2], 255]) as u8
                        })
                        .collect(),
                )
            })
            .collect()
    };
    Image {
        width: w as u16,
        height: h as u16,
        palette,
        frames: out_frames,
        background,
    }
}

/// Crops to the aspect of the screen (Fill), then scales down by `scale` at most to the screen. Small images keep
/// their size: the display enlarges them by whole numbers, so pixel art stays sharp.
fn fit(frames: &[(u16, RgbaImage)], mode: Fit, scale: f32) -> Vec<(u16, RgbaImage)> {
    frames
        .iter()
        .map(|(d, f)| {
            let mut img = f.clone();
            let (w, h) = img.dimensions();
            if mode == Fit::Fill && w * HEIGHT != h * WIDTH {
                let (cw, ch) = if w * HEIGHT > h * WIDTH {
                    (h * WIDTH / HEIGHT, h)
                } else {
                    (w, w * HEIGHT / WIDTH)
                };
                img = image::imageops::crop_imm(&img, (w - cw) / 2, (h - ch) / 2, cw.max(1), ch.max(1)).to_image();
            }
            let (w, h) = img.dimensions();
            let s = (WIDTH as f32 / w as f32).min(HEIGHT as f32 / h as f32).min(1.0) * scale;
            if s < 1.0 {
                let (nw, nh) = (((w as f32 * s) as u32).max(1), ((h as f32 * s) as u32).max(1));
                img = image::imageops::resize(&img, nw, nh, FilterType::Triangle);
            }
            (*d, img)
        })
        .collect()
}

pub fn load(bytes: &[u8], mode: Fit, background: Rgb) -> Result<Loaded, String> {
    let frames = decode(bytes)?;
    let (w0, h0) = frames[0].1.dimensions();
    let mut scale = 1.0f32;
    // The first size from the memory budget, then smaller until the compressed message fits.
    let first = fit(&frames, mode, 1.0);
    let (w, h) = first[0].1.dimensions();
    let decoded = frames.len() * (2 + (w * h) as usize) + 768;
    if decoded > proto::MAX_DECODED {
        scale = (proto::MAX_DECODED as f32 / decoded as f32).sqrt() * 0.98;
    }
    for _ in 0..8 {
        let image = quantize(&fit(&frames, mode, scale), background);
        match proto::image(&image) {
            Ok(message) => {
                let mut note = format!("{} × {}", image.width, image.height);
                if image.frames.len() > 1 {
                    note += &format!(", {} frames", image.frames.len());
                }
                if scale < 1.0 {
                    note += &format!(" (made smaller from {w0} × {h0} to fit the DoorMoji)");
                }
                note += &format!(", {} kB", message.len().div_ceil(1024));
                return Ok(Loaded { image, message, note });
            }
            Err(EncodeError::Invalid) => return Err("The image cannot be encoded.".into()),
            Err(_) => scale *= 0.8,
        }
    }
    Err("The animation is too long for the DoorMoji.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let img = RgbaImage::from_fn(w, h, |x, y| image::Rgba(f(x, y)));
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn pixel_art_keeps_size_and_exact_colours() {
        let bytes = png(16, 16, |x, y| {
            if (x + y) % 2 == 0 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 0, 0]
            }
        });
        let l = load(&bytes, Fit::Fit, [1, 2, 3]).unwrap();
        assert_eq!((l.image.width, l.image.height), (16, 16));
        assert_eq!(l.image.palette.len(), 2);
        assert!(
            l.image.palette.contains(&[1, 2, 3]),
            "transparent pixels take the background"
        );
    }

    #[test]
    fn photo_is_scaled_and_quantized() {
        let bytes = png(1600, 1200, |x, y| {
            [(x % 256) as u8, (y % 256) as u8, ((x ^ y) % 256) as u8, 255]
        });
        let l = load(&bytes, Fit::Fill, [0; 3]).unwrap();
        assert_eq!((l.image.width, l.image.height), (800, 480));
        assert!(l.image.palette.len() <= 256);
        assert!(l.message.len() <= proto::MAX_PAYLOAD);
    }

    #[test]
    fn not_an_image() {
        assert!(load(b"hello", Fit::Fit, [0; 3]).is_err());
    }
}
