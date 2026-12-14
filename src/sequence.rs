//! Sequences: screens (TEXT or IMAGE payloads) that the display shows one after the other, with a transition
//! between them. A preset file holds the encoded sequence. docs/SEQUENCES.md gives the format and the work for the
//! firmware. The transitions here are the reference for the firmware: the app preview uses them.

use std::f32::consts::PI;
use std::ops::RangeInclusive;

use image::imageops::{FilterType, resize};
use image::{Rgba, RgbaImage};

use crate::proto::{self, EFFECT, HEIGHT, IMAGE, MAX_PAYLOAD, TEXT, WIDTH};
use crate::scene;

pub const VERSION: u8 = 1;
pub const MAX_STEPS: usize = 64;
pub const MAX_NAME: usize = 64;
pub const HOLD_MS: RangeInclusive<u32> = 500..=86_400_000;
pub const TRANSITION_MS: RangeInclusive<u16> = 0..=5000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Transition {
    Cut,
    Fade,
    Slide,
    FlipClock,
    FlipDisc,
    Dissolve,
    Blinds,
}

impl Transition {
    pub const ALL: [Transition; 7] = [
        Transition::Cut,
        Transition::Fade,
        Transition::Slide,
        Transition::FlipClock,
        Transition::FlipDisc,
        Transition::Dissolve,
        Transition::Blinds,
    ];

    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(c: u8) -> Option<Self> {
        Self::ALL.get(usize::from(c)).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            Transition::Cut => "Cut",
            Transition::Fade => "Fade",
            Transition::Slide => "Slide",
            Transition::FlipClock => "Flip clock",
            Transition::FlipDisc => "Flip disc",
            Transition::Dissolve => "Dissolve",
            Transition::Blinds => "Blinds",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Step {
    /// [`TEXT`], [`IMAGE`] or [`EFFECT`].
    pub kind: u8,
    pub payload: Vec<u8>,
    /// The time on the screen after the transition.
    pub hold_ms: u32,
    /// The transition to this step.
    pub transition: Transition,
    pub transition_ms: u16,
}

impl AsRef<Step> for Step {
    fn as_ref(&self) -> &Step {
        self
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Sequence {
    pub name: String,
    pub random: bool,
    pub steps: Vec<Step>,
}

impl Sequence {
    pub fn encode(&self) -> Vec<u8> {
        let mut name = self.name.as_str();
        while name.len() > MAX_NAME {
            name = &name[..name.floor_char_boundary(MAX_NAME)];
        }
        let mut b = vec![VERSION, u8::from(self.random)];
        b.extend_from_slice(&(self.steps.len().min(MAX_STEPS) as u16).to_le_bytes());
        b.push(name.len() as u8);
        b.extend_from_slice(name.as_bytes());
        for s in self.steps.iter().take(MAX_STEPS) {
            b.extend_from_slice(&[s.kind, s.transition.code()]);
            b.extend_from_slice(&s.transition_ms.to_le_bytes());
            b.extend_from_slice(&s.hold_ms.to_le_bytes());
            b.extend_from_slice(&(s.payload.len() as u32).to_le_bytes());
            b.extend_from_slice(&s.payload);
        }
        b
    }

    /// The frames that send the sequence to the display: SEQ_BEGIN, one SEQ_STEP per step, SEQ_END. The display
    /// answers each one; send the next one only after a RESULT OK.
    pub fn frames(&self) -> Vec<Vec<u8>> {
        let data = self.encode();
        let head = 5 + usize::from(data[4]);
        let mut begin = (data.len() as u32).to_le_bytes().to_vec();
        begin.extend_from_slice(&data[..head]);
        let mut out = vec![proto::frame(proto::SEQ_BEGIN, &begin)];
        let mut at = head;
        for i in 0..self.steps.len().min(MAX_STEPS) {
            let len = 12 + u32::from_le_bytes(data[at + 8..at + 12].try_into().unwrap()) as usize;
            let mut step = (i as u16).to_le_bytes().to_vec();
            step.extend_from_slice(&data[at..at + len]);
            out.push(proto::frame(proto::SEQ_STEP, &step));
            at += len;
        }
        out.push(proto::frame(proto::SEQ_END, &proto::crc32(&data).to_le_bytes()));
        out
    }

    /// None when the data is not a valid sequence (a damaged file or a newer version).
    pub fn decode(b: &[u8]) -> Option<Sequence> {
        let mut r = Reader(b);
        if r.take(1)?[0] != VERSION {
            return None;
        }
        let random = r.take(1)?[0] & 1 != 0;
        let count = usize::from(r.u16()?);
        let name_len = usize::from(r.take(1)?[0]);
        if count > MAX_STEPS || name_len > MAX_NAME {
            return None;
        }
        let name = std::str::from_utf8(r.take(name_len)?).ok()?.to_string();
        let mut steps = Vec::with_capacity(count);
        for _ in 0..count {
            let head = r.take(2)?;
            let (kind, transition) = (head[0], Transition::from_code(head[1])?);
            let transition_ms = r.u16()?;
            let hold_ms = r.u32()?;
            let len = r.u32()? as usize;
            if !(kind == TEXT || kind == IMAGE || kind == EFFECT) || len > MAX_PAYLOAD {
                return None;
            }
            steps.push(Step {
                kind,
                payload: r.take(len)?.to_vec(),
                hold_ms,
                transition,
                transition_ms,
            });
        }
        r.0.is_empty().then_some(Sequence { name, random, steps })
    }
}

/// The step after `i` of `n`. Random: another step than `i`, from the xorshift state `seed` (not 0).
pub fn next(n: usize, random: bool, i: usize, seed: &mut u32) -> usize {
    if n < 2 {
        return 0;
    }
    if !random {
        return (i + 1) % n;
    }
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    // One of the n - 1 other steps.
    (i + 1 + *seed as usize % (n - 1)) % n
}

pub(crate) struct Reader<'a>(pub(crate) &'a [u8]);

impl<'a> Reader<'a> {
    pub(crate) fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }

    pub(crate) fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    pub(crate) fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
}

/// The content of a step, read back from its payload.
#[derive(Clone, Debug)]
pub enum Decoded {
    Text(proto::OwnedText),
    Image(proto::Image),
}

pub fn decode_step(kind: u8, payload: &[u8]) -> Option<Decoded> {
    match kind {
        TEXT => proto::parse_text(payload).map(Decoded::Text),
        IMAGE => proto::decode_image(payload).map(Decoded::Image),
        EFFECT => proto::parse_effect(payload).and_then(|(_, kind, inner)| decode_step(kind, inner)),
        _ => None,
    }
}

impl Decoded {
    /// The frame of an animation at `elapsed` seconds, as on the display (it plays without end).
    pub fn frame_at(&self, elapsed: f64) -> usize {
        let Decoded::Image(im) = self else { return 0 };
        let delays: Vec<u64> = im.frames.iter().map(|(d, _)| u64::from((*d).max(20))).collect();
        let total: u64 = delays.iter().sum();
        if delays.len() < 2 || total == 0 {
            return 0;
        }
        let mut t = (elapsed.max(0.0) * 1000.0) as u64 % total;
        for (i, d) in delays.iter().enumerate() {
            if t < *d {
                return i;
            }
            t -= d;
        }
        0
    }

    /// The time (s) from `elapsed` to the next frame of an animation. None for a still screen.
    pub fn next_frame_in(&self, elapsed: f64) -> Option<f64> {
        let Decoded::Image(im) = self else { return None };
        if im.frames.len() < 2 {
            return None;
        }
        let i = self.frame_at(elapsed);
        let mut end = 0.0;
        let total: f64 = im.frames.iter().map(|(d, _)| f64::from((*d).max(20)) / 1000.0).sum();
        for (d, _) in &im.frames[..=i] {
            end += f64::from((*d).max(20)) / 1000.0;
        }
        Some((end - elapsed.max(0.0) % total).max(0.005))
    }

    /// One frame of the screen at 800 x 480, as the display shows it.
    pub fn render(&self, frame: usize) -> RgbaImage {
        match self {
            Decoded::Text(t) => scene::text_screen(t),
            Decoded::Image(im) => {
                let bg = im.background;
                let mut c = RgbaImage::from_pixel(WIDTH, HEIGHT, Rgba([bg[0], bg[1], bg[2], 255]));
                let (iw, ih) = (u32::from(im.width), u32::from(im.height));
                // As the display: the largest whole number that fits, centred.
                let k = (WIDTH / iw).min(HEIGHT / ih).max(1);
                let (ox, oy) = ((WIDTH - iw * k) / 2, (HEIGHT - ih * k) / 2);
                let px = &im.frames[frame.min(im.frames.len() - 1)].1;
                for (i, &p) in px.iter().enumerate() {
                    let c3 = im.palette[usize::from(p)];
                    let (x, y) = (i as u32 % iw, i as u32 / iw);
                    for dy in 0..k {
                        for dx in 0..k {
                            c.put_pixel(ox + x * k + dx, oy + y * k + dy, Rgba([c3[0], c3[1], c3[2], 255]));
                        }
                    }
                }
                c
            }
        }
    }
}

/// A screen as the display shows it (the first frame of an animation), scaled to `w` x `h`.
pub fn screen(kind: u8, payload: &[u8], w: u32, h: u32) -> RgbaImage {
    let full = decode_step(kind, payload)
        .map(|d| d.render(0))
        .unwrap_or_else(|| RgbaImage::from_pixel(WIDTH, HEIGHT, Rgba([0, 0, 0, 255])));
    if (w, h) == (WIDTH, HEIGHT) {
        full
    } else {
        resize(&full, w, h, FilterType::Triangle)
    }
}

/// Quick mode of the preview: each screen this time at most.
pub const QUICK_HOLD_MS: u32 = 2000;

/// What the player shows now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    /// `elapsed` of `hold` seconds on the screen `step`.
    Hold { step: usize, elapsed: f64, hold: f64 },
    /// The transition `kind` from the screen `from` to the screen `to`, at `t` (0 to 1). `from_elapsed`: the time
    /// on `from` before the transition, for the last frame of an animation.
    Transition {
        from: usize,
        to: usize,
        kind: Transition,
        t: f32,
        from_elapsed: f64,
    },
}

/// Plays a sequence as the display does, with the time of the interface (s).
#[derive(Debug)]
pub struct Player {
    index: usize,
    next: usize,
    since: f64,
    seed: u32,
    paused: Option<f64>,
    /// The screens before, for Previous.
    history: Vec<usize>,
    going_back: bool,
    pub quick: bool,
    pub random: bool,
}

impl Player {
    pub fn new(n: usize, random: bool, quick: bool, now: f64) -> Self {
        let mut seed = 0x9E37_79B9;
        Player {
            index: 0,
            next: next(n, random, 0, &mut seed),
            since: now,
            seed,
            paused: None,
            history: Vec::new(),
            going_back: false,
            quick,
            random,
        }
    }

    fn hold(&self, s: &Step) -> f64 {
        let ms = if self.quick {
            s.hold_ms.min(QUICK_HOLD_MS)
        } else {
            s.hold_ms
        };
        // A damaged preset can have 0: the loop in `view` must advance.
        f64::from(ms.max(50)) / 1000.0
    }

    fn time(&self, now: f64) -> f64 {
        self.paused.unwrap_or(now)
    }

    pub fn paused(&self) -> bool {
        self.paused.is_some()
    }

    pub fn pause(&mut self, now: f64) {
        self.paused.get_or_insert(now);
    }

    pub fn resume(&mut self, now: f64) {
        if let Some(p) = self.paused.take() {
            self.since += now - p;
        }
    }

    /// The view at `now`. It goes on to the next screens when their time came.
    pub fn view<S: AsRef<Step>>(&mut self, steps: &[S], now: f64) -> Option<View> {
        let n = steps.len();
        if n == 0 {
            return None;
        }
        if self.index >= n || self.next >= n {
            *self = Player::new(n, self.random, self.quick, now);
        }
        let now = self.time(now);
        // After a long time in the background, start the screen again.
        if now - self.since > 3600.0 {
            self.since = now;
        }
        loop {
            let hold = self.hold(steps[self.index].as_ref());
            let into = steps[self.next].as_ref();
            let tr = f64::from(into.transition_ms) / 1000.0;
            let t = now - self.since;
            if t < hold {
                return Some(View::Hold {
                    step: self.index,
                    elapsed: t,
                    hold,
                });
            }
            if t < hold + tr {
                return Some(View::Transition {
                    from: self.index,
                    to: self.next,
                    kind: into.transition,
                    t: ((t - hold) / tr) as f32,
                    from_elapsed: hold,
                });
            }
            self.since += hold + tr;
            if !self.going_back {
                self.history.push(self.index);
                if self.history.len() > MAX_STEPS {
                    self.history.remove(0);
                }
            }
            self.going_back = false;
            self.index = self.next;
            self.next = next(n, self.random, self.index, &mut self.seed);
        }
    }

    /// Next: the transition starts now; in a transition, it ends now.
    pub fn skip<S: AsRef<Step>>(&mut self, steps: &[S], now: f64) {
        let Some(s) = steps.get(self.index) else { return };
        let now = self.time(now);
        let hold = self.hold(s.as_ref());
        if now - self.since < hold {
            self.since = now - hold;
        } else if let Some(into) = steps.get(self.next) {
            self.since = now - hold - f64::from(into.as_ref().transition_ms) / 1000.0;
        }
    }

    /// Previous: the transition to the screen before starts now.
    pub fn back<S: AsRef<Step>>(&mut self, steps: &[S], now: f64) {
        let n = steps.len();
        let Some(s) = steps.get(self.index) else { return };
        self.next = self
            .history
            .pop()
            .filter(|&i| i < n)
            .unwrap_or((self.index + n - 1) % n);
        self.going_back = true;
        self.since = self.time(now) - self.hold(s.as_ref());
    }
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ (x >> 16)
}

fn shade(p: Rgba<u8>, k: f32) -> Rgba<u8> {
    let f = |c: u8| (f32::from(c) * k) as u8;
    Rgba([f(p[0]), f(p[1]), f(p[2]), 255])
}

/// The picture at the time `t` (0 to 1) of the transition from `from` to `to`. The two images have the same size.
pub fn transition(kind: Transition, from: &RgbaImage, to: &RgbaImage, t: f32) -> RgbaImage {
    if t <= 0.0 {
        return from.clone();
    }
    if t >= 1.0 || kind == Transition::Cut {
        return to.clone();
    }
    let (w, h) = from.dimensions();
    // The cells of Flip disc and Dissolve: 16 pixels on the 800 pixel screen.
    let cell = (w / 50).max(1);
    let cols = w.div_ceil(cell);
    let gap = Rgba([0, 0, 0, 255]);
    RgbaImage::from_fn(w, h, |x, y| match kind {
        Transition::Cut => *to.get_pixel(x, y),
        Transition::Fade => {
            let (a, b) = (from.get_pixel(x, y), to.get_pixel(x, y));
            let m = |i: usize| (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t) as u8;
            Rgba([m(0), m(1), m(2), 255])
        }
        // The new screen pushes the old one out to the left.
        // Ease in and out (smoothstep), as in main/seq.c of the firmware.
        Transition::Slide => {
            let off = (t * t * (3.0 - 2.0 * t) * w as f32) as u32;
            if x + off < w {
                *from.get_pixel(x + off, y)
            } else {
                *to.get_pixel(x + off - w, y)
            }
        }
        // 12 slats; each one shows the new screen from its top edge.
        Transition::Blinds => {
            let slat = (h / 12).max(1);
            if ((y % slat) as f32) < t * slat as f32 {
                *to.get_pixel(x, y)
            } else {
                *from.get_pixel(x, y)
            }
        }
        Transition::Dissolve => {
            let c = (y / cell) * cols + x / cell;
            if (hash(c) as f32) < t * u32::MAX as f32 {
                *to.get_pixel(x, y)
            } else {
                *from.get_pixel(x, y)
            }
        }
        // Each cell is a disc that turns about its vertical axis. A wave goes from left to right, with a small
        // random delay per disc.
        Transition::FlipDisc => {
            let (cx, cy) = (x / cell, y / cell);
            let delay = cx as f32 / cols as f32 * 0.6 + (hash(cy * cols + cx) % 100) as f32 / 1000.0;
            let lt = ((t - delay) / 0.3).clamp(0.0, 1.0);
            let k = (PI * lt).cos().abs();
            let half = cell as f32 / 2.0;
            let d = x as f32 - (cx * cell) as f32 - half + 0.5;
            if d.abs() > k * half {
                return gap;
            }
            let sx = ((cx * cell) as f32 + half + d / k.max(1e-3)).clamp(0.0, (w - 1) as f32) as u32;
            let src = if lt < 0.5 { from } else { to };
            shade(*src.get_pixel(sx, y), 0.6 + 0.4 * k)
        }
        // 8 cards, split in the middle. The top half of the old card falls down over the bottom half, as the
        // flaps of a split-flap clock. The cards start one after the other.
        Transition::FlipClock => {
            let cards = 8;
            let card = (w / cards).max(1);
            if x % card == 0 && x > 0 {
                return gap;
            }
            let delay = (x / card) as f32 / cards as f32 * 0.3;
            let lt = ((t - delay) / 0.7).clamp(0.0, 1.0);
            let mid = h / 2;
            if y == mid && lt > 0.0 && lt < 1.0 {
                return gap;
            }
            let (yf, midf) = (y as f32, mid as f32);
            if y < mid {
                let k = (PI * lt).cos();
                if lt < 0.5 && k > 1e-3 && yf >= midf - midf * k {
                    let sy = (midf - (midf - yf) / k).clamp(0.0, midf - 1.0) as u32;
                    shade(*from.get_pixel(x, sy), 0.55 + 0.45 * k)
                } else {
                    *to.get_pixel(x, y)
                }
            } else {
                let k = -(PI * lt).cos();
                let bottom = (h - mid) as f32;
                if lt >= 0.5 && k > 1e-3 && yf < midf + bottom * k {
                    let sy = (midf + (yf - midf) / k).clamp(midf, (h - 1) as f32) as u32;
                    shade(*to.get_pixel(x, sy), 0.55 + 0.45 * k)
                } else {
                    *from.get_pixel(x, y)
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emotes;

    fn sample() -> Sequence {
        let text = proto::text(&proto::Text {
            text: "Back soon",
            fg: [255; 3],
            bg: [0; 3],
            size: 96,
            scroll: false,
        });
        let emote = proto::image(&emotes::EMOTES[0].image()).unwrap();
        let step = |f: &[u8], tr| {
            let (kind, p) = proto::unframe(f).unwrap();
            Step {
                kind,
                payload: p.to_vec(),
                hold_ms: 5000,
                transition: tr,
                transition_ms: 600,
            }
        };
        Sequence {
            name: "Lunch".into(),
            random: true,
            steps: vec![step(&text, Transition::Fade), step(&emote, Transition::FlipClock)],
        }
    }

    #[test]
    fn round_trip_and_damage() {
        let s = sample();
        let b = s.encode();
        assert_eq!(&b[..5], &[VERSION, 1, 2, 0, 5]);
        assert_eq!(Sequence::decode(&b), Some(s));
        for n in 0..b.len() {
            assert!(Sequence::decode(&b[..n]).is_none(), "{n}");
        }
        let mut extra = b.clone();
        extra.push(0);
        assert!(Sequence::decode(&extra).is_none());
        let mut version = b.clone();
        version[0] = 2;
        assert!(Sequence::decode(&version).is_none());
        let mut kind = b.clone();
        kind[10] = proto::BRIGHTNESS;
        assert!(Sequence::decode(&kind).is_none());
        let mut tr = b;
        tr[11] = 99;
        assert!(Sequence::decode(&tr).is_none());
    }

    #[test]
    fn frames_carry_the_encoded_sequence() {
        let s = sample();
        let data = s.encode();
        let frames = s.frames();
        assert_eq!(frames.len(), 4);
        let parts: Vec<(u8, Vec<u8>)> = frames
            .iter()
            .map(|f| proto::unframe(f).map(|(k, p)| (k, p.to_vec())).unwrap())
            .collect();
        assert_eq!(parts[0].0, proto::SEQ_BEGIN);
        assert_eq!(parts[0].1[..4], (data.len() as u32).to_le_bytes());
        // The header, then each step without its index: the encoded sequence.
        let mut joined = parts[0].1[4..].to_vec();
        for (i, (kind, p)) in parts[1..3].iter().enumerate() {
            assert_eq!(
                (*kind, p[..2].to_vec()),
                (proto::SEQ_STEP, (i as u16).to_le_bytes().to_vec())
            );
            joined.extend_from_slice(&p[2..]);
        }
        assert_eq!(joined, data);
        assert_eq!(parts[3], (proto::SEQ_END, proto::crc32(&data).to_le_bytes().to_vec()));
    }

    #[test]
    fn long_name_is_cut_at_a_char() {
        let s = Sequence {
            name: "ä".repeat(40),
            ..Default::default()
        };
        let back = Sequence::decode(&s.encode()).unwrap();
        assert_eq!(back.name, "ä".repeat(32));
    }

    #[test]
    fn order() {
        let mut seed = 1;
        let mut seen = [0; 3];
        let mut i = 0;
        for _ in 0..300 {
            let n = next(3, true, i, &mut seed);
            assert_ne!(n, i);
            seen[n] += 1;
            i = n;
        }
        assert!(seen.iter().all(|&c| c > 50), "{seen:?}");
        assert_eq!((next(3, false, 0, &mut seed), next(3, false, 2, &mut seed)), (1, 0));
        assert_eq!(next(1, true, 0, &mut seed), 0);
    }

    #[test]
    fn transitions_go_from_old_to_new() {
        let (red, blue) = (Rgba([255, 0, 0, 255]), Rgba([0, 0, 255, 255]));
        let a = RgbaImage::from_pixel(400, 240, red);
        let b = RgbaImage::from_pixel(400, 240, blue);
        for kind in Transition::ALL {
            assert_eq!(transition(kind, &a, &b, 0.0), a, "{kind:?}");
            assert_eq!(transition(kind, &a, &b, 1.0), b, "{kind:?}");
            if kind == Transition::Cut || kind == Transition::Fade {
                continue;
            }
            let mid = transition(kind, &a, &b, 0.5);
            assert!(mid.pixels().any(|p| p[2] > p[0]), "{kind:?}: no new pixels");
            assert!(mid.pixels().any(|p| p[0] > p[2]), "{kind:?}: no old pixels");
        }
        assert_eq!(
            *transition(Transition::Fade, &a, &b, 0.5).get_pixel(0, 0),
            Rgba([127, 0, 127, 255])
        );
    }

    fn timed(hold_ms: u32, transition_ms: u16) -> Step {
        Step {
            kind: TEXT,
            payload: Vec::new(),
            hold_ms,
            transition: Transition::Fade,
            transition_ms,
        }
    }

    #[test]
    fn player_times_and_controls() {
        let steps = [timed(1000, 500), timed(3000, 500), timed(1000, 0)];
        let mut p = Player::new(3, false, false, 10.0);
        assert!(matches!(p.view(&steps, 10.5), Some(View::Hold { step: 0, .. })));
        match p.view(&steps, 11.25) {
            Some(View::Transition { from: 0, to: 1, t, .. }) => assert!((t - 0.5).abs() < 1e-3),
            v => panic!("{v:?}"),
        }
        assert!(matches!(p.view(&steps, 11.6), Some(View::Hold { step: 1, .. })));
        // Quick mode cuts the 3 s of step 1 to 2 s.
        p.quick = true;
        assert!(matches!(p.view(&steps, 13.6), Some(View::Hold { step: 2, .. })));
        p.quick = false;

        // Pause: the time stops.
        p.pause(13.7);
        assert_eq!(p.view(&steps, 100.0), p.view(&steps, 13.7));
        p.resume(100.0);
        assert!(matches!(p.view(&steps, 100.0), Some(View::Hold { step: 2, .. })));

        // Next starts the transition, a second Next ends it. Previous goes back to step 2.
        p.skip(&steps, 100.1);
        assert!(matches!(
            p.view(&steps, 100.1),
            Some(View::Transition { from: 2, to: 0, .. })
        ));
        p.skip(&steps, 100.1);
        assert!(matches!(p.view(&steps, 100.1), Some(View::Hold { step: 0, .. })));
        p.back(&steps, 100.2);
        // Step 2 has a transition of 0 ms.
        assert!(matches!(p.view(&steps, 100.2), Some(View::Hold { step: 2, .. })));
        // A zero hold time cannot stop the player.
        let zero = [timed(0, 0), timed(0, 0)];
        let mut p = Player::new(2, false, false, 0.0);
        assert!(p.view(&zero, 1000.0).is_some());
    }

    #[test]
    fn animation_frames() {
        let im = proto::Image {
            width: 1,
            height: 1,
            palette: vec![[0; 3], [255; 3]],
            frames: vec![(100, vec![0]), (300, vec![1])],
            background: [0; 3],
        };
        let d = Decoded::Image(im);
        assert_eq!(d.frame_at(0.05), 0);
        assert_eq!(d.frame_at(0.15), 1);
        assert_eq!(d.frame_at(0.45), 0);
        assert!((d.next_frame_in(0.15).unwrap() - 0.25).abs() < 1e-9);
        assert_eq!(*d.render(1).get_pixel(400, 240), Rgba([255, 255, 255, 255]));
        assert!(
            Decoded::Text(proto::parse_text(&[0; 9]).unwrap())
                .next_frame_in(1.0)
                .is_none()
        );
    }

    #[test]
    fn screens() {
        let s = sample();
        let text = screen(s.steps[0].kind, &s.steps[0].payload, 400, 240);
        assert_eq!(text.dimensions(), (400, 240));
        assert!(text.pixels().any(|p| p[0] > 200));
        // The 16 x 16 emote fills the height: 30 x 30 cells, centred.
        let emote = screen(s.steps[1].kind, &s.steps[1].payload, WIDTH, HEIGHT);
        assert_eq!(*emote.get_pixel(0, 0), Rgba([0, 0, 0, 255]));
        assert_ne!(*emote.get_pixel(400, 240), Rgba([0, 0, 0, 255]));
    }
}
