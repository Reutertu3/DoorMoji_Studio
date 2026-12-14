//! Effects above a screen: snow, fireworks, sparkle and fairy lights (EFFECT in PROTOCOL.md of the firmware). A
//! particle simulation with [`TICK_MS`] steps that gives rectangles to draw. The display draws the same rectangles:
//! `main/effect.c` of the firmware has the same simulation. Change the two together; the checksum test has the same
//! value in both.

use std::f32::consts::PI;

use crate::proto::{HEIGHT, WIDTH};

pub const TICK_MS: u64 = 33;
/// Particles of each effect, and rectangles of all effects (`DM_FX_PARTICLES`, `DM_FX_ITEMS`).
const PARTICLES: usize = 160;
pub const MAX_ITEMS: usize = 768;

const W: f32 = WIDTH as f32;
const H: f32 = HEIGHT as f32;
const SPARK_COLORS: [u32; 8] = [
    0xFF3B30, 0xFF9500, 0xFFD60A, 0x34C759, 0x30B0C7, 0x0A84FF, 0xBF5AF2, 0xFF6FAE,
];
const BULB_COLORS: [u32; 5] = [0xFF3B30, 0xFFD60A, 0x34C759, 0x0A84FF, 0xFF9500];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Snow = 1,
    Fireworks = 2,
    Sparkle = 3,
    Lights = 4,
}

impl Kind {
    pub fn from_id(id: u8) -> Option<Kind> {
        [Kind::Snow, Kind::Fireworks, Kind::Sparkle, Kind::Lights]
            .get(usize::from(id).wrapping_sub(1))
            .copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Snow => "Snow",
            Kind::Fireworks => "Fireworks",
            Kind::Sparkle => "Sparkle",
            Kind::Lights => "Fairy lights",
        }
    }
}

/// The prebuilt effects of the app: name and (id, amount) at the amount 6 of the slider.
pub const PRESETS: [(&str, &[(u8, u8)]); 6] = [
    ("Snow", &[(1, 6)]),
    ("Christmas", &[(1, 4), (4, 6)]),
    ("Fireworks", &[(2, 6)]),
    ("New Year", &[(2, 6), (3, 5)]),
    ("Sparkle", &[(3, 6)]),
    ("Fairy lights", &[(4, 6)]),
];

/// The effects of a preset at an amount from 1 to 10 (6: as in [`PRESETS`]).
pub fn preset(index: usize, amount: u8) -> Vec<(u8, u8)> {
    PRESETS.get(index).map_or(Vec::new(), |(_, list)| {
        list.iter()
            .map(|&(id, base)| (id, ((u16::from(base) * u16::from(amount) + 3) / 6).clamp(1, 10) as u8))
            .collect()
    })
}

/// A rectangle with round corners, RGB colour and opacity (0 to 255).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Item {
    pub x: i16,
    pub y: i16,
    pub w: u8,
    pub h: u8,
    pub radius: u8,
    pub opa: u8,
    pub color: u32,
}

#[derive(Clone, Copy, Default)]
struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    phase: f32,
    age: i16,
    life: i16,
    size: u8,
    kind: u8,
    color: u32,
}

struct Layer {
    kind: Kind,
    amount: u8,
    n: usize,
    seed: u32,
    p: Vec<Particle>,
}

impl Layer {
    fn rnd(&mut self) -> u32 {
        let s = &mut self.seed;
        *s ^= *s << 13;
        *s ^= *s >> 17;
        *s ^= *s << 5;
        *s
    }

    fn frand(&mut self) -> f32 {
        (self.rnd() >> 8) as f32 / 16_777_216.0
    }

    fn free_slot(&self) -> Option<usize> {
        self.p.iter().position(|p| p.life == 0)
    }

    fn sparkle_spawn(&mut self, i: usize) {
        let x = 20.0 + self.frand() * 760.0;
        let y = 20.0 + self.frand() * 440.0;
        let life = (30 + self.rnd() % 40) as i16;
        let size = (6 + self.rnd() % 11) as u8;
        let color = if self.rnd() & 1 != 0 { 0xFFFFFF } else { 0xFFE9A8 };
        let p = &mut self.p[i];
        (p.x, p.y, p.life, p.size, p.color) = (x, y, life, size, color);
    }

    fn explode(&mut self, rocket: Particle) {
        let c = SPARK_COLORS[(self.rnd() % 8) as usize];
        for k in 0..32 {
            let Some(j) = self.free_slot() else { return };
            let angle = 2.0 * PI * k as f32 / 32.0 + self.frand() * 0.2;
            let speed = 2.5 + self.frand() * 2.5;
            let life = (40 + self.rnd() % 20) as i16;
            self.p[j] = Particle {
                kind: 1,
                x: rocket.x,
                y: rocket.y,
                vx: angle.cos() * speed,
                vy: angle.sin() * speed,
                life,
                size: 3,
                color: c,
                ..Particle::default()
            };
        }
    }

    fn fireworks_step(&mut self) {
        if self.frand() < 0.006 * f32::from(self.amount)
            && let Some(i) = self.free_slot()
        {
            let x = 100.0 + self.frand() * 600.0;
            let vx = (self.frand() - 0.5) * 1.0;
            let vy = -(11.0 + self.frand() * 4.0);
            self.p[i] = Particle {
                x,
                y: H,
                vx,
                vy,
                life: 1,
                size: 3,
                color: 0xFFE8B0,
                ..Particle::default()
            };
        }
        for i in 0..PARTICLES {
            let p = &mut self.p[i];
            if p.life == 0 {
                continue;
            }
            p.x += p.vx;
            p.y += p.vy;
            if p.kind == 0 {
                p.vy += 0.25;
                if p.vy >= -1.5 {
                    let rocket = *p;
                    p.life = 0;
                    self.explode(rocket);
                }
            } else {
                p.vx *= 0.96;
                p.vy = p.vy * 0.96 + 0.06;
                p.age += 1;
                if p.age >= p.life {
                    p.life = 0;
                }
            }
        }
    }
}

/// The wire of the fairy lights: four loops that hang from the top edge.
fn wire_y(x: f32) -> f32 {
    14.0 + 26.0 * (PI * x / 200.0).sin().abs()
}

/// The effects of one screen.
pub struct Fx {
    layers: Vec<Layer>,
}

impl Fx {
    /// `effects`: (id, amount) as in the EFFECT payload. Unknown ids are left out.
    pub fn new(effects: &[(u8, u8)]) -> Fx {
        let mut layers = Vec::new();
        for (k, &(id, amount)) in effects.iter().enumerate() {
            let Some(kind) = Kind::from_id(id) else { continue };
            let mut seed = 0x9E37_79B9u32 ^ (u32::from(id) * 16 + k as u32).wrapping_mul(0x85EB_CA6B);
            if seed == 0 {
                seed = 1;
            }
            let mut l = Layer {
                kind,
                amount,
                n: 0,
                seed,
                p: vec![Particle::default(); PARTICLES],
            };
            match kind {
                Kind::Snow => {
                    l.n = 12 * usize::from(amount);
                    for i in 0..l.n {
                        let x = l.frand() * W;
                        let y = l.frand() * H;
                        let (a, b) = (l.frand(), l.frand());
                        let size = (2 + (5.0 * a * b) as i32) as u8;
                        let phase = l.frand() * 2.0 * PI;
                        l.p[i] = Particle {
                            x,
                            y,
                            size,
                            phase,
                            vy: 0.4 + 0.15 * f32::from(size),
                            ..Particle::default()
                        };
                    }
                }
                Kind::Sparkle => {
                    l.n = 3 * usize::from(amount);
                    for i in 0..l.n {
                        l.sparkle_spawn(i);
                        l.p[i].age = -((l.rnd() % 60) as i16);
                    }
                }
                Kind::Lights => {
                    l.n = 8 + 2 * usize::from(amount);
                    for i in 0..l.n {
                        let x = (i as f32 + 0.5) * W / l.n as f32;
                        let phase = l.frand() * 2.0 * PI;
                        let vx = 0.03 + l.frand() * 0.06;
                        l.p[i] = Particle {
                            x,
                            y: wire_y(x) + 7.0,
                            color: BULB_COLORS[i % 5],
                            phase,
                            vx,
                            ..Particle::default()
                        };
                    }
                }
                Kind::Fireworks => l.n = PARTICLES,
            }
            layers.push(l);
        }
        Fx { layers }
    }

    pub fn step(&mut self) {
        for l in &mut self.layers {
            if l.kind == Kind::Fireworks {
                l.fireworks_step();
                continue;
            }
            for i in 0..l.n {
                match l.kind {
                    Kind::Snow => {
                        let p = &mut l.p[i];
                        p.phase += 0.05;
                        p.x += p.phase.sin() * 0.4;
                        p.y += p.vy;
                        if p.y > H {
                            p.y = -f32::from(p.size);
                            let x = l.frand() * W;
                            l.p[i].x = x;
                        }
                        let p = &mut l.p[i];
                        let s = f32::from(p.size);
                        if p.x < -s {
                            p.x += W + s;
                        } else if p.x > W {
                            p.x -= W + s;
                        }
                    }
                    Kind::Sparkle => {
                        l.p[i].age += 1;
                        if l.p[i].age >= l.p[i].life {
                            l.sparkle_spawn(i);
                            l.p[i].age = -((l.rnd() % 40) as i16);
                        }
                    }
                    _ => l.p[i].phase += l.p[i].vx,
                }
            }
        }
    }

    /// The rectangles to draw now, back to front, at most [`MAX_ITEMS`].
    pub fn items(&self) -> Vec<Item> {
        let mut out = Vec::new();
        let mut put = |x: i32, y: i32, w: i32, h: i32, radius: i32, color: u32, opa: i32| {
            if out.len() < MAX_ITEMS {
                out.push(Item {
                    x: x as i16,
                    y: y as i16,
                    w: w as u8,
                    h: h as u8,
                    radius: radius as u8,
                    opa: opa as u8,
                    color,
                });
            }
        };
        for l in &self.layers {
            if l.kind == Kind::Lights {
                for x in (0..WIDTH as i32).step_by(4) {
                    put(x, wire_y(x as f32) as i32, 4, 2, 0, 0x2E4A2A, 255);
                }
            }
            let count = if l.kind == Kind::Fireworks { PARTICLES } else { l.n };
            for p in &l.p[..count] {
                let (x, y) = (p.x as i32, p.y as i32);
                let size = i32::from(p.size);
                match l.kind {
                    Kind::Snow => put(x, y, size, size, i32::from(size >= 5), 0xFFFFFF, 120 + 22 * size),
                    Kind::Fireworks if p.life == 0 => {}
                    Kind::Fireworks if p.kind == 0 => put(x - 1, y - 1, 3, 3, 1, p.color, 255),
                    Kind::Fireworks => {
                        let (age, life) = (i32::from(p.age), i32::from(p.life));
                        let s = if age < life / 2 { 3 } else { 2 };
                        put(x - 1, y - 1, s, s, 1, p.color, 255 * (life - age) / life);
                    }
                    Kind::Sparkle if p.age <= 0 => {}
                    Kind::Sparkle => {
                        let b = (PI * f32::from(p.age) / f32::from(p.life)).sin();
                        let len = ((size as f32 * b + 0.5) as i32).max(1);
                        let opa = (255.0 * b) as i32;
                        put(x - len, y - 1, 2 * len, 2, 0, p.color, opa);
                        put(x - 1, y - len, 2, 2 * len, 0, p.color, opa);
                        put(x - 2, y - 2, 4, 4, 1, p.color, opa);
                    }
                    Kind::Lights => {
                        let b = 0.55 + 0.45 * p.phase.sin();
                        put(x - 12, y - 12, 24, 24, 12, p.color, (70.0 * b) as i32);
                        put(x - 3, y - 9, 6, 4, 1, 0x555555, 255);
                        put(x - 5, y - 7, 10, 14, 5, p.color, (140.0 + 115.0 * b) as i32);
                    }
                }
            }
        }
        out
    }
}

/// Runs an [`Fx`] with the clock of the interface (s). The steps follow the clock, as on the display.
pub struct Clock {
    pub fx: Fx,
    effects: Vec<(u8, u8)>,
    start: f64,
    steps: u64,
}

impl Clock {
    pub fn new(effects: &[(u8, u8)], now: f64) -> Clock {
        Clock {
            fx: Fx::new(effects),
            effects: effects.to_vec(),
            start: now,
            steps: 0,
        }
    }

    pub fn effects(&self) -> &[(u8, u8)] {
        &self.effects
    }

    /// Steps to `now`; at most 4 steps at a time, as on the display.
    pub fn advance(&mut self, now: f64) {
        let due = ((now - self.start).max(0.0) * 1000.0) as u64 / TICK_MS;
        let mut k = 0;
        while self.steps < due && k < 4 {
            self.fx.step();
            self.steps += 1;
            k += 1;
        }
        self.steps = due;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same test as `effect_checksum` in `sim/test.c` of the firmware, with the same value.
    #[test]
    fn same_rectangles_as_the_display() {
        let runs: [&[(u8, u8)]; 2] = [&[(1, 5), (2, 10)], &[(3, 5), (4, 5)]];
        let mut fx = Fx::new(runs[0]);
        let mut sum = 0u32;
        for t in 0..600 {
            if t == 300 {
                fx = Fx::new(runs[1]);
            }
            fx.step();
            for it in fx.items() {
                let v = i32::from(it.x) * 7
                    + i32::from(it.y) * 13
                    + i32::from(it.w)
                    + i32::from(it.h) * 3
                    + i32::from(it.radius) * 5
                    + i32::from(it.opa) * 11;
                sum = sum.wrapping_mul(31).wrapping_add(v as u32).wrapping_add(it.color);
            }
        }
        assert_eq!(sum, 0xCE7B_EAA8, "{sum:#010X}");
    }

    #[test]
    fn counts_and_limits() {
        let mut snow = Fx::new(&[(1, 5)]);
        for _ in 0..1000 {
            snow.step();
        }
        let items = snow.items();
        assert_eq!(items.len(), 60);
        assert!(
            items
                .iter()
                .all(|i| (-6..=800).contains(&i.x) && (-6..=480).contains(&i.y))
        );
        assert_eq!(Fx::new(&[(4, 1)]).items().len(), 200 + 3 * 10);
        assert!(Fx::new(&[(4, 10); 2]).items().len() <= MAX_ITEMS);
        assert!(Fx::new(&[(9, 5)]).items().is_empty());
    }

    #[test]
    fn presets_scale_with_the_amount() {
        assert_eq!(preset(1, 6), vec![(1, 4), (4, 6)]);
        assert_eq!(preset(1, 10), vec![(1, 7), (4, 10)]);
        assert_eq!(preset(0, 1), vec![(1, 1)]);
        assert!(preset(99, 6).is_empty());
    }

    #[test]
    fn clock_keeps_the_speed() {
        let mut c = Clock::new(&[(1, 5)], 10.0);
        c.advance(10.0 + 0.033 * 3.0 + 0.001);
        assert_eq!(c.steps, 3);
        c.advance(100.0); // a long pause: no fast forward
        assert_eq!(c.steps, 90_000 / 33);
    }
}
