//! Paper, and what a brush does to it.
//!
//! Ink and pigment are glazes: they multiply the light the paper gives back,
//! so its fibres and stains show through every stroke, and white is only bare
//! paper.

use gc_type::Face;
use glam::Vec2;

use crate::Dye;
use crate::noise::{by_rows, fbm, hash, mix, noise, smoothstep};

/// How much of each colour a pigment lets the paper give back.
pub type Ink = [f32; 3];

/// Lamp black.
pub const SUMI: Ink = [0.11, 0.095, 0.09];
/// Cinnabar, for seals.
pub const CINNABAR: Ink = [0.80, 0.13, 0.09];
/// The brown of old writing.
pub const SEPIA: Ink = [0.36, 0.26, 0.18];

/// A team's colour ground into a pigment: never so pale it is lost on paper.
pub fn pigment(dye: Dye) -> Ink {
    let c = dye.map(|v| f32::from(v) / 255.0);
    let most = c[0].max(c[1]).max(c[2]).max(0.05);
    let least = c[0].min(c[1]).min(c[2]);
    if most - least < 0.12 {
        // A grey, black or white side: ink of that depth.
        return [mix(0.12, 0.62, most); 3];
    }
    c.map(|v| (v / most * 0.86).powf(1.35).clamp(0.05, 0.92))
}

/// Three bytes a pixel, row by row.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<[u8; 3]>,
}

/// A part of the canvas: left, top, right and foot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Area {
        Area { x, y, w, h }
    }
}

/// How a line of writing is placed on its `x`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Middle,
    Right,
}

/// A run of writing: face, pixels to the em and ink.
#[derive(Clone, Copy)]
pub struct Hand {
    pub face: Face,
    pub size: f32,
    pub ink: Ink,
}

impl Hand {
    pub fn new(face: Face, size: f32, ink: Ink) -> Hand {
        Hand { face, size, ink }
    }

    /// The width of `text`, in pixels.
    pub fn width(&self, text: &str) -> f32 {
        // (Measured at 100 pixels to the em and scaled: finer than whole
        // steps at the size itself.)
        let steps: i32 = gc_type::width(self.face, 100, text);
        steps as f32 * gc_type::STEP * self.size / 100.0
    }

    /// `text` broken into lines no wider than `room`, the first ones narrower
    /// by `inset` for `inset_lines` of them (round a tall first letter).
    pub fn wrap(&self, text: &str, room: f32, inset: f32, inset_lines: usize) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in text.split_whitespace() {
            let room = room
                - if lines.len() < inset_lines {
                    inset
                } else {
                    0.0
                };
            let longer = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if line.is_empty() || self.width(&longer) <= room {
                line = longer;
            } else {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }
}

impl Canvas {
    /// A plain sheet of `colour`.
    pub fn new(width: usize, height: usize, colour: [u8; 3]) -> Canvas {
        Canvas {
            width,
            height,
            rgb: vec![colour; width * height],
        }
    }

    /// The part of `a` on the canvas, as ranges.
    fn clip(&self, a: Area) -> (usize, usize, usize, usize) {
        let x0 = a.x.clamp(0, self.width as i32) as usize;
        let y0 = a.y.clamp(0, self.height as i32) as usize;
        let x1 = (a.x + a.w).clamp(0, self.width as i32) as usize;
        let y1 = (a.y + a.h).clamp(0, self.height as i32) as usize;
        (x0, y0, x1.max(x0), y1.max(y0))
    }

    /// Give every pixel of `a` a colour of its own.
    pub fn fill(&mut self, a: Area, colour: impl Fn(i32, i32) -> [f32; 3] + Sync) {
        let (x0, y0, x1, y1) = self.clip(a);
        let w = self.width;
        by_rows(&mut self.rgb[y0 * w..y1 * w], w, |j, row| {
            for (x, px) in row.iter_mut().enumerate().take(x1).skip(x0) {
                *px = colour(x as i32, (y0 + j) as i32).map(byte);
            }
        });
    }

    /// Lay a glaze over `a`: how much of it (0 to 1), and what ink.
    pub fn glaze(&mut self, a: Area, ink: impl Fn(i32, i32) -> (f32, Ink) + Sync) {
        let (x0, y0, x1, y1) = self.clip(a);
        let w = self.width;
        by_rows(&mut self.rgb[y0 * w..y1 * w], w, |j, row| {
            for (x, px) in row.iter_mut().enumerate().take(x1).skip(x0) {
                let (much, ink) = ink(x as i32, (y0 + j) as i32);
                if much > 0.0 {
                    *px = glazed(*px, much, ink);
                }
            }
        });
    }

    fn dab(&mut self, x: i32, y: i32, much: f32, ink: Ink) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let px = &mut self.rgb[y as usize * self.width + x as usize];
        *px = glazed(*px, much, ink);
    }

    /// Old mulberry paper: cream, stained in broad patches, with grain and
    /// long fibres.
    pub fn paper(&mut self, a: Area, seed: u32) {
        self.fill(a, |x, y| paper_at(x, y, seed));
        // Fibres: short bent hairs, a little darker or paler than the sheet.
        let count = (i64::from(a.w) * i64::from(a.h) / 5200) as i32;
        for k in 0..count {
            let r = |n| hash(k, n, seed ^ 0x51);
            let mut at = Vec2::new(
                a.x as f32 + r(0) * a.w as f32,
                a.y as f32 + r(1) * a.h as f32,
            );
            let mut turn = r(2) * std::f32::consts::TAU;
            let bend = (r(3) - 0.5) * 0.09;
            let much = 0.05 + 0.11 * r(4);
            for _ in 0..(14.0 + 46.0 * r(5)) as i32 {
                self.dab(at.x as i32, at.y as i32, much, [0.74, 0.62, 0.45]);
                turn += bend;
                at += Vec2::from_angle(turn);
            }
        }
    }

    /// One stroke of a brush along `way`. `width` is the brush's half width
    /// from its start (0) to its end (1); `dry` (0 to 1) how soon the hairs
    /// part and show paper.
    pub fn stroke(
        &mut self,
        way: &[Vec2],
        width: impl Fn(f32) -> f32,
        ink: Ink,
        much: f32,
        dry: f32,
        seed: u32,
    ) {
        let whole: f32 = way.windows(2).map(|w| w[0].distance(w[1])).sum();
        if way.len() < 2 || whole < 0.5 {
            return;
        }
        let widest = (0..=8).map(|k| width(k as f32 / 8.0)).fold(0.0, f32::max) + 2.0;
        let (mut lo, mut hi) = (way[0], way[0]);
        for &p in way {
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        let x0 = ((lo.x - widest) as i32 - 1).max(0);
        let y0 = ((lo.y - widest) as i32 - 1).max(0);
        let x1 = ((hi.x + widest) as i32 + 2).min(self.width as i32);
        let y1 = ((hi.y + widest) as i32 + 2).min(self.height as i32);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let w = (x1 - x0) as usize;
        let mut mask = vec![0.0f32; w * (y1 - y0) as usize];
        let mut gone = 0.0;
        for pair in way.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let len = a.distance(b);
            if len < 0.01 {
                continue;
            }
            let dir = (b - a) / len;
            let reach = widest;
            let (sx0, sx1) = (a.x.min(b.x) - reach, a.x.max(b.x) + reach);
            let (sy0, sy1) = (a.y.min(b.y) - reach, a.y.max(b.y) + reach);
            for y in (sy0 as i32).max(y0)..(sy1 as i32 + 1).min(y1) {
                for x in (sx0 as i32).max(x0)..(sx1 as i32 + 1).min(x1) {
                    let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
                    let along = p.dot(dir).clamp(0.0, len);
                    let off = p - dir * along;
                    let s = gone + along;
                    let t = s / whole;
                    let half = width(t) * (0.86 + 0.28 * noise(s * 0.11, 3.7, seed));
                    if half <= 0.05 {
                        continue;
                    }
                    let d = off.length();
                    if d > half + 0.8 {
                        continue;
                    }
                    let edge = (half + 0.5 - d).clamp(0.0, 1.0);
                    let across = dir.perp_dot(off) / half;
                    // Hairs run along the stroke: fine across it, long down it.
                    let hair = noise(across * half.max(3.0) * 0.8 + 40.0, s * 0.018, seed ^ 7);
                    let worn = dry * (0.25 + 0.75 * t);
                    let cover = smoothstep(worn - 0.12, worn + 0.16, hair + 0.04);
                    // The rim holds more ink than the middle.
                    let rim = 0.82 + 0.18 * smoothstep(0.55, 0.95, d / half);
                    let m = &mut mask[(y - y0) as usize * w + (x - x0) as usize];
                    *m = m.max(edge * cover * rim);
                }
            }
            gone += len;
        }
        for (k, &m) in mask.iter().enumerate() {
            if m > 0.004 {
                self.dab(x0 + (k % w) as i32, y0 + (k / w) as i32, m * much, ink);
            }
        }
    }

    /// A round wash of ink, ragged and darker at its rim, as a full brush
    /// pressed down leaves.
    pub fn blot(&mut self, at: Vec2, radius: f32, ink: Ink, much: f32, seed: u32) {
        let r = (radius * 1.4) as i32 + 2;
        let a = Area::new(at.x as i32 - r, at.y as i32 - r, 2 * r, 2 * r);
        self.glaze(a, |x, y| {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - at;
            let k = 5.0 / radius.max(1.0);
            let wob = 0.78 + 0.44 * fbm(p.x * k + 9.0, p.y * k + 9.0, 3, seed);
            let d = p.length() / (radius * wob);
            let body = smoothstep(1.0, 0.93, d);
            let rim = 0.72 + 0.28 * smoothstep(0.6, 0.95, d);
            (much * body * rim, ink)
        });
    }

    /// A line of writing with its letters' feet on `y`. Gives back its width.
    pub fn write(&mut self, hand: Hand, x: f32, y: f32, side: Side, text: &str) -> f32 {
        let wide = hand.width(text);
        let mut pen = match side {
            Side::Left => x,
            Side::Middle => x - wide * 0.5,
            Side::Right => x - wide,
        };
        for ch in text.chars() {
            if let Some(g) = gc_type::rasterize(hand.face, ch, hand.size, pen.fract()) {
                let (left, top) = (pen.floor() as i32 + g.left, y as i32 + g.top);
                for (k, &c) in g.coverage.iter().enumerate() {
                    if c == 0 {
                        continue;
                    }
                    let px = left + (k as u32 % g.width) as i32;
                    let py = top + (k as u32 / g.width) as i32;
                    // Ink soaks unevenly into the paper.
                    let soak = 0.80 + 0.20 * noise(px as f32 * 0.3, py as f32 * 0.3, 77);
                    self.dab(px, py, f32::from(c) / 255.0 * soak, hand.ink);
                }
            }
            pen += hand.width(ch.encode_utf8(&mut [0; 4]));
        }
        wide
    }

    /// Writing in paper colour, cut out of a seal: gives back light instead
    /// of taking it.
    fn cut(&mut self, hand: Hand, x: f32, y: f32, text: &str) {
        let mut pen = x - hand.width(text) * 0.5;
        for ch in text.chars() {
            if let Some(g) = gc_type::rasterize(hand.face, ch, hand.size, pen.fract()) {
                for (k, &c) in g.coverage.iter().enumerate() {
                    let px = pen.floor() as i32 + g.left + (k as u32 % g.width) as i32;
                    let py = y as i32 + g.top + (k as u32 / g.width) as i32;
                    if c == 0
                        || px < 0
                        || py < 0
                        || px >= self.width as i32
                        || py >= self.height as i32
                    {
                        continue;
                    }
                    let at = &mut self.rgb[py as usize * self.width + px as usize];
                    let t = f32::from(c) / 255.0 * 0.94;
                    let paper = [240.0, 226.0, 196.0];
                    *at = std::array::from_fn(|i| mix(f32::from(at[i]), paper[i], t) as u8);
                }
            }
            pen += hand.width(ch.encode_utf8(&mut [0; 4]));
        }
    }

    /// A seal pressed in cinnabar: `words` one under the other, cut out of a
    /// worn block of red.
    pub fn seal(&mut self, a: Area, words: &[&str], size: f32, round: bool, seed: u32) {
        let (cx, cy) = (a.x as f32 + a.w as f32 * 0.5, a.y as f32 + a.h as f32 * 0.5);
        let half = Vec2::new(a.w as f32, a.h as f32) * 0.5;
        let edge = Area::new(a.x - 4, a.y - 4, a.w + 8, a.h + 8);
        self.glaze(edge, |x, y| {
            let p = Vec2::new(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let wob = 3.2 * (fbm(x as f32 * 0.09, y as f32 * 0.09, 3, seed) - 0.5);
            // How far inside the block's edge, in pixels.
            let inside = if round {
                half.x - p.length()
            } else {
                let corner = 9.0;
                let q = p.abs() - half + Vec2::splat(corner);
                corner - q.max(Vec2::ZERO).length() - q.x.max(q.y).min(0.0)
            } + wob;
            let body = smoothstep(-0.6, 0.9, inside);
            // Paste misses the hollows of the paper.
            let worn = smoothstep(
                0.24,
                0.42,
                fbm(x as f32 * 0.16, y as f32 * 0.16, 3, seed ^ 3),
            );
            let ring = smoothstep(3.0, 4.0, inside) * smoothstep(6.4, 5.4, inside);
            (body * (0.70 + 0.27 * worn) * (1.0 - 0.8 * ring), CINNABAR)
        });
        let line = size * 0.94;
        let first = cy + size * 0.33 - line * (words.len() as f32 - 1.0) * 0.5;
        for (k, word) in words.iter().enumerate() {
            let hand = Hand::new(Face::Title, size, SUMI);
            self.cut(hand, cx, first + line * k as f32, word);
        }
    }
}

/// The bare sheet's colour at a place.
pub(crate) fn paper_at(x: i32, y: i32, seed: u32) -> [f32; 3] {
    let (fx, fy) = (x as f32, y as f32);
    let stain = fbm(fx * 0.0042, fy * 0.0042, 4, seed) - 0.5;
    let cloud = fbm(fx * 0.021, fy * 0.021, 3, seed ^ 11) - 0.5;
    let grain = hash(x, y, seed ^ 5) - 0.5;
    let laid = noise(fx * 0.9, fy * 0.06, seed ^ 13) - 0.5;
    let light = 1.0 + stain * 0.13 + cloud * 0.045 + grain * 0.026 + laid * 0.022;
    let warm = stain * 0.05;
    [
        238.0 * light,
        224.0 * (light - warm * 0.3),
        193.0 * (light - warm),
    ]
}

pub(crate) fn byte(v: f32) -> u8 {
    v.clamp(0.0, 255.0) as u8
}

pub(crate) fn glazed(px: [u8; 3], much: f32, ink: Ink) -> [u8; 3] {
    std::array::from_fn(|i| byte(f32::from(px[i]) * mix(1.0, ink[i], much.min(1.0)) + 0.5))
}
