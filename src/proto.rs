//! The DoorMoji wire protocol (PROTOCOL.md). The firmware side is `main/proto.c` of the DoorMoji project.
//!
//! Frame: `D` `M`, type, payload length (u32 LE), payload, CRC-32 (u32 LE) of type, length and payload.

pub const WIDTH: u32 = 800;
pub const HEIGHT: u32 = 480;
/// Largest payload the display accepts (`DM_MAX_PAYLOAD`).
pub const MAX_PAYLOAD: usize = 1024 * 1024;
/// Largest image after inflate on the display (`DM_MAX_DECODED`).
pub const MAX_DECODED: usize = 3 * 1024 * 1024;

pub const TEXT: u8 = 0x01;
pub const IMAGE: u8 = 0x02;
pub const BRIGHTNESS: u8 = 0x03;
pub const PIN: u8 = 0x04;
/// A sequence goes in three kinds of frames (docs/SEQUENCES.md, `sequence::Sequence::frames`).
pub const SEQ_BEGIN: u8 = 0x05;
pub const SEQ_STEP: u8 = 0x06;
pub const SEQ_END: u8 = 0x07;
/// A TEXT or IMAGE with animated effects above it (`effects.rs`).
pub const EFFECT: u8 = 0x08;
pub const RESULT: u8 = 0x80;

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

pub fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(payload.len() + 11);
    f.extend_from_slice(b"DM");
    f.push(kind);
    f.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    f.extend_from_slice(payload);
    let crc = crc32(&f[2..]);
    f.extend_from_slice(&crc.to_le_bytes());
    f
}

pub type Rgb = [u8; 3];

pub struct Text<'a> {
    pub text: &'a str,
    pub fg: Rgb,
    pub bg: Rgb,
    /// Pixel height of the font, 8 to 480.
    pub size: u16,
    /// Scroll as a marquee in one line, in place of wrapped lines.
    pub scroll: bool,
}

pub fn text(t: &Text) -> Vec<u8> {
    let mut p = Vec::with_capacity(9 + t.text.len());
    p.extend_from_slice(&t.fg);
    p.extend_from_slice(&t.bg);
    p.extend_from_slice(&t.size.clamp(8, 480).to_le_bytes());
    p.push(u8::from(t.scroll));
    p.extend_from_slice(t.text.as_bytes());
    frame(TEXT, &p)
}

/// Effects of one EFFECT payload: 1 or 2. The display cannot draw more at a good frame rate.
pub const MAX_EFFECTS: usize = 2;
pub const EFFECT_AMOUNT: std::ops::RangeInclusive<u8> = 1..=10;

/// The EFFECT frame: `effects` (id, amount) above the content of a TEXT or IMAGE frame. None when the frame is not a
/// TEXT or IMAGE, the effects are not valid, or the payload is too large.
pub fn effect(effects: &[(u8, u8)], content: &[u8]) -> Option<Vec<u8>> {
    let (kind, payload) = unframe(content)?;
    let valid =
        |&(id, amount): &(u8, u8)| crate::effects::Kind::from_id(id).is_some() && EFFECT_AMOUNT.contains(&amount);
    if !(kind == TEXT || kind == IMAGE)
        || effects.is_empty()
        || effects.len() > MAX_EFFECTS
        || !effects.iter().all(valid)
    {
        return None;
    }
    let mut p = vec![effects.len() as u8];
    for &(id, amount) in effects {
        p.extend_from_slice(&[id, amount]);
    }
    p.push(kind);
    p.extend_from_slice(payload);
    (p.len() <= MAX_PAYLOAD).then(|| frame(EFFECT, &p))
}

/// (id, amount) of each effect of an EFFECT payload.
pub type Effects = Vec<(u8, u8)>;

/// The effects and the content (type, payload) of an EFFECT payload.
pub fn parse_effect(p: &[u8]) -> Option<(Effects, u8, &[u8])> {
    let n = usize::from(*p.first()?);
    if n == 0 || n > MAX_EFFECTS {
        return None;
    }
    let list: Vec<(u8, u8)> = p.get(1..1 + 2 * n)?.chunks(2).map(|c| (c[0], c[1])).collect();
    let kind = *p.get(1 + 2 * n)?;
    let ok = list
        .iter()
        .all(|&(id, a)| crate::effects::Kind::from_id(id).is_some() && EFFECT_AMOUNT.contains(&a));
    (ok && (kind == TEXT || kind == IMAGE)).then(|| (list, kind, &p[2 + 2 * n..]))
}

/// An indexed image with one or more frames, as the display keeps it.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Image {
    pub width: u16,
    pub height: u16,
    pub palette: Vec<Rgb>,
    /// Delay in ms and `width * height` palette indices.
    pub frames: Vec<(u16, Vec<u8>)>,
    /// The colour around the image.
    pub background: Rgb,
}

impl Image {
    /// The byte count on the display after inflate.
    pub fn decoded_size(&self) -> usize {
        self.palette.len() * 3 + self.frames.len() * (2 + usize::from(self.width) * usize::from(self.height))
    }
}

#[derive(Debug, PartialEq)]
pub enum EncodeError {
    /// The decoded image is larger than the memory of the display.
    TooLarge,
    /// The compressed image is larger than one message.
    TooLargeCompressed,
    Invalid,
}

pub fn image(im: &Image) -> Result<Vec<u8>, EncodeError> {
    let pixels = usize::from(im.width) * usize::from(im.height);
    if im.width == 0
        || u32::from(im.width) > WIDTH
        || im.height == 0
        || u32::from(im.height) > HEIGHT
        || im.frames.is_empty()
        || im.frames.len() > usize::from(u16::MAX)
        || im.palette.is_empty()
        || im.palette.len() > 256
        || im
            .frames
            .iter()
            .any(|(_, px)| px.len() != pixels || px.iter().any(|&i| usize::from(i) >= im.palette.len()))
    {
        return Err(EncodeError::Invalid);
    }
    if im.decoded_size() > MAX_DECODED {
        return Err(EncodeError::TooLarge);
    }
    let mut raw = Vec::with_capacity(im.decoded_size());
    for c in &im.palette {
        raw.extend_from_slice(c);
    }
    for (delay, px) in &im.frames {
        raw.extend_from_slice(&delay.to_le_bytes());
        raw.extend_from_slice(px);
    }
    let mut p = Vec::new();
    for v in [im.width, im.height, im.frames.len() as u16, im.palette.len() as u16] {
        p.extend_from_slice(&v.to_le_bytes());
    }
    p.extend_from_slice(&im.background);
    p.extend_from_slice(&miniz_oxide::deflate::compress_to_vec_zlib(&raw, 9));
    if p.len() > MAX_PAYLOAD {
        return Err(EncodeError::TooLargeCompressed);
    }
    Ok(frame(IMAGE, &p))
}

/// The type and the payload of one complete frame. None when the length or the CRC is not correct.
pub fn unframe(f: &[u8]) -> Option<(u8, &[u8])> {
    let len = u32::from_le_bytes(f.get(3..7)?.try_into().ok()?) as usize;
    if f.get(..2)? != b"DM" || f.len() != 11 + len {
        return None;
    }
    let crc = u32::from_le_bytes(f[7 + len..].try_into().ok()?);
    (crc == crc32(&f[2..7 + len])).then(|| (f[2], &f[7..7 + len]))
}

/// A TEXT payload, read back (history, sequences).
#[derive(Clone, PartialEq, Debug)]
pub struct OwnedText {
    pub text: String,
    pub fg: Rgb,
    pub bg: Rgb,
    pub size: u16,
    pub scroll: bool,
}

pub fn parse_text(p: &[u8]) -> Option<OwnedText> {
    let head = p.get(..9)?;
    Some(OwnedText {
        fg: [head[0], head[1], head[2]],
        bg: [head[3], head[4], head[5]],
        size: u16::from_le_bytes([head[6], head[7]]),
        scroll: head[8] & 1 != 0,
        text: std::str::from_utf8(&p[9..]).ok()?.into(),
    })
}

/// An IMAGE payload, read back with the limits of the display.
pub fn decode_image(p: &[u8]) -> Option<Image> {
    let head = p.get(..11)?;
    let n = |i: usize| u16::from_le_bytes([head[i], head[i + 1]]);
    let (width, height, count, colors) = (n(0), n(2), usize::from(n(4)), usize::from(n(6)));
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&p[11..], MAX_DECODED).ok()?;
    let pixels = usize::from(width) * usize::from(height);
    if pixels == 0 || count == 0 || colors == 0 || colors > 256 || raw.len() != colors * 3 + count * (2 + pixels) {
        return None;
    }
    let palette = raw[..colors * 3].chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
    let frames = raw[colors * 3..]
        .chunks(2 + pixels)
        .map(|f| (u16::from_le_bytes([f[0], f[1]]), f[2..].to_vec()))
        .collect::<Vec<_>>();
    if frames
        .iter()
        .any(|(_, px)| px.iter().any(|&i| usize::from(i) >= colors))
    {
        return None;
    }
    Some(Image {
        width,
        height,
        palette,
        frames,
        background: [head[8], head[9], head[10]],
    })
}

pub fn brightness(level: u8) -> Vec<u8> {
    frame(BRIGHTNESS, &[level])
}

/// Shortest and longest PIN of the menu of the display (`DM_PIN_MIN`, `DM_PIN_MAX` in `config.h`).
pub const PIN_LEN: std::ops::RangeInclusive<usize> = 4..=8;

/// A new PIN for the Settings page of the touch menu and the web page: 4 to 8 digits. None for any other text.
pub fn pin(pin: &str) -> Option<Vec<u8>> {
    (PIN_LEN.contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())).then(|| frame(PIN, pin.as_bytes()))
}

/// The answer of the display to one message.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    Ok,
    Crc,
    Format,
    Size,
    Memory,
    Busy,
    Unknown(u8),
}

impl Status {
    fn from_code(c: u8) -> Self {
        match c {
            0 => Status::Ok,
            1 => Status::Crc,
            2 => Status::Format,
            3 => Status::Size,
            4 => Status::Memory,
            5 => Status::Busy,
            n => Status::Unknown(n),
        }
    }

    /// The text for the user. kind: the type of the message that the status answers.
    pub fn text(self, kind: u8) -> String {
        match self {
            Status::Ok if kind == BRIGHTNESS => "The brightness is set.".into(),
            Status::Ok if kind == PIN => "The PIN of the DoorMoji is changed.".into(),
            Status::Format if kind == PIN => "The DoorMoji refused the PIN. Use 4 to 8 digits.".into(),
            Status::Ok if kind == SEQ_END => "The DoorMoji plays the sequence.".into(),
            Status::Ok if kind == SEQ_BEGIN || kind == SEQ_STEP => {
                "The DoorMoji received a part of the sequence.".into()
            }
            Status::Format if kind == SEQ_BEGIN => "Update the DoorMoji firmware to play sequences.".into(),
            Status::Format if kind == EFFECT => "Update the DoorMoji firmware to show effects.".into(),
            Status::Size if kind == SEQ_BEGIN => "The sequence is too large for the DoorMoji (8 MB).".into(),
            Status::Ok => "Shown on the DoorMoji.".into(),
            Status::Crc => "Transfer error. Send again.".into(),
            Status::Format => "The DoorMoji cannot read this message. Update the firmware.".into(),
            Status::Size => "Too large for the DoorMoji.".into(),
            Status::Memory => "The DoorMoji has not enough memory for this.".into(),
            Status::Busy => "The DoorMoji is busy. Send again.".into(),
            Status::Unknown(n) => format!("The DoorMoji gave the unknown status {n}."),
        }
    }
}

/// Finds RESULT frames in the bytes from the display. Keeps an incomplete frame for the next call.
#[derive(Default)]
pub struct ResultReader {
    buf: Vec<u8>,
}

impl ResultReader {
    pub fn push(&mut self, data: &[u8]) -> Vec<Status> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            // Drop bytes before the magic.
            let start = self
                .buf
                .windows(2)
                .position(|w| w == b"DM")
                .unwrap_or(self.buf.len().saturating_sub(1));
            self.buf.drain(..start);
            if self.buf.len() < 7 {
                return out;
            }
            let len = u32::from_le_bytes([self.buf[3], self.buf[4], self.buf[5], self.buf[6]]) as usize;
            if len > 64 {
                self.buf.drain(..2);
                continue;
            }
            if self.buf.len() < 11 + len {
                return out;
            }
            let crc = u32::from_le_bytes([
                self.buf[7 + len],
                self.buf[8 + len],
                self.buf[9 + len],
                self.buf[10 + len],
            ]);
            if crc == crc32(&self.buf[2..7 + len]) && self.buf[2] == RESULT && len == 1 {
                out.push(Status::from_code(self.buf[7]));
                self.buf.drain(..11 + len);
            } else {
                self.buf.drain(..2);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_frame() {
        let f = pin("2580").expect("valid");
        assert_eq!(&f[..7], &[b'D', b'M', PIN, 4, 0, 0, 0]);
        assert_eq!(&f[7..11], b"2580");
        assert!(pin("12345678").is_some());
        for bad in ["123", "123456789", "12a4", "", "١٢٣٤"] {
            assert!(pin(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn crc_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn text_frame_matches_firmware_layout() {
        let f = text(&Text {
            text: "Hi",
            fg: [255, 255, 255],
            bg: [0, 0, 0],
            size: 64,
            scroll: true,
        });
        assert_eq!(&f[..7], b"DM\x01\x0b\x00\x00\x00");
        assert_eq!(&f[7..16], &[255, 255, 255, 0, 0, 0, 64, 0, 1]);
        assert_eq!(&f[16..18], b"Hi");
        assert_eq!(f.len(), 7 + 11 + 4);
    }

    #[test]
    fn effect_frame_wraps_the_content() {
        let inner = text(&Text {
            text: "Hi",
            fg: [255, 255, 255],
            bg: [0, 0, 0],
            size: 64,
            scroll: false,
        });
        let f = effect(&[(1, 4), (4, 6)], &inner).unwrap();
        let (kind, p) = unframe(&f).unwrap();
        assert_eq!(kind, EFFECT);
        assert_eq!(&p[..6], &[2, 1, 4, 4, 6, TEXT]);
        let (list, k, payload) = parse_effect(p).unwrap();
        assert_eq!((list, k), (vec![(1, 4), (4, 6)], TEXT));
        assert_eq!(payload, unframe(&inner).unwrap().1);
        for bad in [&[][..], &[(0, 5)], &[(5, 5)], &[(1, 0)], &[(1, 11)], &[(1, 5); 3]] {
            assert!(effect(bad, &inner).is_none(), "{bad:?}");
        }
        assert!(effect(&[(1, 5)], &pin("1234").unwrap()).is_none());
        assert!(parse_effect(&p[..5]).is_none());
    }

    #[test]
    fn image_round_trip() {
        let im = Image {
            width: 2,
            height: 1,
            palette: vec![[255, 0, 0], [0, 0, 255]],
            frames: vec![(100, vec![0, 1]), (200, vec![1, 0])],
            background: [9, 9, 9],
        };
        let f = image(&im).unwrap();
        let p = &f[7..f.len() - 4];
        assert_eq!(&p[..11], &[2, 0, 1, 0, 2, 0, 2, 0, 9, 9, 9]);
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&p[11..]).unwrap();
        assert_eq!(raw, [255, 0, 0, 0, 0, 255, 100, 0, 0, 1, 200, 0, 1, 0]);
    }

    #[test]
    fn frames_read_back() {
        let t = Text {
            text: "Hi\nthere",
            fg: [1, 2, 3],
            bg: [4, 5, 6],
            size: 300,
            scroll: true,
        };
        let f = text(&t);
        let (kind, p) = unframe(&f).expect("frame");
        assert_eq!(kind, TEXT);
        let back = parse_text(p).expect("text");
        assert_eq!(
            (back.text.as_str(), back.fg, back.bg, back.size, back.scroll),
            ("Hi\nthere", [1, 2, 3], [4, 5, 6], 300, true)
        );

        let im = Image {
            width: 2,
            height: 1,
            palette: vec![[255, 0, 0], [0, 0, 255]],
            frames: vec![(100, vec![0, 1]), (200, vec![1, 0])],
            background: [9, 9, 9],
        };
        let f = image(&im).unwrap();
        let (kind, p) = unframe(&f).expect("frame");
        assert_eq!(kind, IMAGE);
        assert_eq!(decode_image(p), Some(im));

        let mut bad = f.clone();
        bad[20] ^= 1;
        assert!(unframe(&bad).is_none());
        assert!(unframe(&f[..f.len() - 1]).is_none());
        assert!(parse_text(&[0; 8]).is_none());
        assert!(decode_image(&p[..p.len() - 3]).is_none());
        assert!(decode_image(&[0; 5]).is_none());
    }

    #[test]
    fn image_refuses_bad_index_and_size() {
        let mut im = Image {
            width: 1,
            height: 1,
            palette: vec![[0; 3]],
            frames: vec![(0, vec![1])],
            ..Default::default()
        };
        assert_eq!(image(&im), Err(EncodeError::Invalid));
        im.frames[0].1[0] = 0;
        im.width = 801;
        assert_eq!(image(&im), Err(EncodeError::Invalid));
        let big = Image {
            width: 800,
            height: 480,
            palette: vec![[0; 3]],
            frames: vec![(0, vec![0; 800 * 480]); 9],
            ..Default::default()
        };
        assert_eq!(image(&big), Err(EncodeError::TooLarge));
    }

    #[test]
    fn result_reader_splits_and_resyncs() {
        // The bytes of dm_result_frame(DM_ERR_BUSY) from the firmware test.
        let ok = frame(RESULT, &[0]);
        let busy = frame(RESULT, &[5]);
        let mut r = ResultReader::default();
        let mut stream = vec![0x44, 0x00, 0x13];
        stream.extend_from_slice(&ok);
        stream.extend_from_slice(&busy[..5]);
        assert_eq!(r.push(&stream), vec![Status::Ok]);
        assert_eq!(r.push(&busy[5..]), vec![Status::Busy]);
        let mut bad = frame(RESULT, &[0]);
        bad[7] = 1;
        assert!(r.push(&bad).is_empty());
        assert_eq!(r.push(&ok), vec![Status::Ok]);
    }
}
