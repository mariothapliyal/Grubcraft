//! The land: one height function for the battlefield, its valley sides and the
//! mountains behind, with a stream, a road and terraced paddies cut into it.
use glam::{Vec2, Vec3, vec2, vec3};
use rayon::prelude::*;

pub const NEAR: usize = 2048;
pub const NEAR_M: f32 = 1024.0;
pub const FAR: usize = 1024;
pub const FAR_M: f32 = 10240.0;

pub fn hash(x: i32, y: i32, s: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841) ^ s.wrapping_mul(0xcb1ab31f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a2d39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16777216.0
}
pub fn noise(p: Vec2, s: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let g = |dx: i32, dy: i32| {
        let a = hash(i.x as i32 + dx, i.y as i32 + dy, s) * std::f32::consts::TAU;
        vec2(a.cos(), a.sin()).dot(f - vec2(dx as f32, dy as f32))
    };
    let (a, b, c, d) = (g(0, 0), g(1, 0), g(0, 1), g(1, 1));
    (a + (b - a) * u.x + (c - a) * u.y + (a - b - c + d) * u.x * u.y) * 1.5
}
pub fn fbm(mut p: Vec2, oct: u32, s: u32) -> f32 {
    let (mut a, mut t) = (0.5, 0.0);
    for o in 0..oct {
        t += a * noise(p, s + o);
        p = vec2(p.x * 1.6 - p.y * 1.2, p.x * 1.2 + p.y * 1.6);
        a *= 0.5;
    }
    t
}
fn ridged(mut p: Vec2, oct: u32, s: u32) -> f32 {
    let (mut a, mut t, mut w) = (0.5, 0.0, 1.0f32);
    for o in 0..oct {
        let n = 1.0 - noise(p, s + o).abs() * 1.6;
        let n = n.max(0.0).powi(2) * w;
        w = (n * 1.6).clamp(0.0, 1.0);
        t += a * n;
        p = vec2(p.x * 1.6 - p.y * 1.2, p.x * 1.2 + p.y * 1.6);
        a *= 0.5;
    }
    t
}
/// Mountains: noise whose fine detail fades on steep ground, as if worn by water.
fn eroded(mut p: Vec2, oct: u32, s: u32) -> f32 {
    let (mut a, mut t, mut d) = (0.5, 0.0, Vec2::ZERO);
    for o in 0..oct {
        let e = 0.02;
        let n = noise(p, s + o);
        d += vec2(noise(p + vec2(e, 0.0), s + o) - n, noise(p + vec2(0.0, e), s + o) - n) / e * 0.55;
        t += a * (n * 0.5 + 0.5) / (1.0 + d.length_squared());
        p = vec2(p.x * 1.6 - p.y * 1.2, p.x * 1.2 + p.y * 1.6);
        a *= 0.5;
    }
    t
}
pub fn ss(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn stream_x(z: f32) -> f32 {
    92.0 + 26.0 * (z / 62.0).sin() + 14.0 * (z / 27.0 + 1.0).sin() - 0.10 * z
}
pub fn stream_level(z: f32) -> f32 {
    -z * 0.012 - 1.9
}
pub fn road_x(z: f32) -> f32 {
    -38.0 + 26.0 * (z / 95.0 + 0.6).sin() + 5.0 * (z / 31.0).sin()
}
/// Distance to a curve given as x(z), corrected for its slope.
fn dist(f: impl Fn(f32) -> f32, x: f32, z: f32) -> f32 {
    let d = (f(z + 0.5) - f(z - 0.5)).abs();
    (x - f(z)).abs() / (1.0 + d * d).sqrt()
}

pub struct Ground {
    pub h: f32,
    pub road: f32,
    pub bank: f32,
    pub paddy: f32,
    pub forest: f32,
    pub flood: f32,
    pub crop: f32,
    pub bund: f32,
    pub worn: f32,
}

pub fn ground(x: f32, z: f32) -> Ground {
    let p = vec2(x, z);
    let r = p.length();
    let wx = x + 34.0 * fbm(p / 170.0, 3, 11);
    let v = wx - 40.0 * (z / 260.0).sin();
    let hill = ss(125.0, 520.0, v).max(ss(205.0, 640.0, -v)).max(ss(420.0, 900.0, -z + 0.25 * v.abs()));
    let mut h = -z.max(-900.0) * 0.012 + 3.4 * fbm(p / 105.0, 3, 21) + 0.7 * fbm(p / 24.0, 3, 31);
    h += 5.5 * (-((z + 128.0) / 46.0).powi(2) - ((x - 8.0) / 110.0).powi(2)).exp();
    // The valley runs on ahead, so the mountains show beyond the woods.
    let open = 1.0 - 0.80 * ss(330.0, 620.0, -z) * (1.0 - ss(170.0, 620.0, (v + 60.0).abs()));
    h += open * hill.powf(1.25) * 135.0 * (0.62 + 0.95 * fbm(p / 290.0, 4, 41)) + open * hill * 26.0 * ridged(p / 150.0, 4, 51);
    let far = ss(1100.0, 4300.0, r) * (0.35 + 0.65 * ss(-0.2, 0.8, -z / r.max(1.0)));
    h += far * (30.0 + 1250.0 * eroded(p / 2700.0 + 0.10 * vec2(fbm(p / 900.0, 2, 66), fbm(p / 900.0, 2, 67)), 9, 63));

    // Terraced paddies on the gentle left side.
    let e = vec2((x + 148.0) / 78.0, (z + 50.0) / 128.0) + 0.22 * vec2(fbm(p / 40.0, 2, 71), fbm(p / 40.0, 2, 72));
    let inside = 1.0 - ss(0.86, 1.0, e.length());
    let (mut paddy, mut flood, mut crop, mut bund) = (0.0, 0.0, 0.0, 0.0);
    if inside > 0.0 {
        let hb = -z * 0.022 + 0.075 * (-x - 75.0).max(-10.0) + 1.3 * fbm(p / 62.0, 2, 81);
        let step = 1.15;
        let t = hb / step;
        let c = t.floor();
        let f = t - c;
        let cut = 34.0 + 10.0 * hash(c as i32, 3, 5);
        let q = (z + 6.0 * fbm(p / 45.0, 2, 91) + c * 13.7) / cut;
        let k = q.floor();
        let edge = ((q - k).min(1.0 - (q - k))) * cut;
        let wall = ss(0.90, 0.985, f);
        let rim = ss(0.80, 0.86, f) * (1.0 - ss(0.90, 0.95, f)) + (1.0 - ss(0.35, 0.8, edge)) * (1.0 - wall);
        let rim = rim.min(1.0);
        let terr = (c + wall) * step + rim * 0.38;
        h = mix(h, terr, inside);
        crop = hash(c as i32, k as i32, 17);
        flood = if crop < 0.38 { (1.0 - rim) * (1.0 - ss(0.0, 0.08, wall)) * ss(0.93, 1.0, inside) } else { 0.0 };
        bund = rim.max(ss(0.02, 0.3, wall) * (1.0 - ss(0.97, 1.0, wall)));
        paddy = inside;
    }
    // The road: levelled across, a little sunken, with two ruts.
    let dr = dist(road_x, x, z);
    let on = 1.0 - ss(2.0, 3.6, dr + 0.7 * fbm(p / 5.0, 2, 101));
    let near_road = 1.0 - ss(2.5, 7.0, dr);
    let valley = 1.0 - ss(0.0, 0.10, hill);
    h -= near_road * 0.32 * valley;
    // The stream: a cut bank either side of a gravel bed.
    let ds = dist(stream_x, x, z) + 1.3 * fbm(p / 11.0, 3, 111);
    let level = stream_level(z);
    let blend = 1.0 - ss(7.0, 26.0, ds);
    h = mix(h, level + 1.75 + 0.35 * fbm(p / 14.0, 2, 121), blend * valley.max(1.0 - ss(300.0, 520.0, r)));
    let cut = 1.0 - ss(3.6, 6.8, ds);
    h = mix(h, level - 0.75 + 0.12 * fbm(p / 2.0, 2, 131), cut);
    let bank = 1.0 - ss(5.4, 8.6, ds + 1.6 * fbm(p / 4.0, 2, 141));
    let edge = 70.0 * fbm(p / 90.0, 4, 151);
    let mut forest = ss(92.0, 150.0, v + edge).max(ss(232.0, 290.0, -v + edge)).max(ss(250.0, 330.0, -z + edge * 1.5));
    let clump = ss(0.24, 0.40, fbm(p / 46.0, 3, 161)) * (1.0 - ss(0.0, 1.0, 90.0 - r)).clamp(0.0, 1.0);
    forest = forest.max(clump * 0.55 * ss(-135.0, -165.0, z).max(ss(60.0, 90.0, z)));
    forest *= (1.0 - ss(0.0, 0.2, inside)) * (1.0 - blend * 0.9) * ss(4.0, 10.0, dr);
    // Clearings high up, and none on the bare tops.
    forest *= ss(-0.42, -0.22, fbm(p / 210.0, 3, 171)) * (1.0 - ss(620.0, 780.0, h));
    let worn = (1.0 - ss(3.0, 11.0, dr + 6.0 * fbm(p / 13.0, 3, 181))) * 0.8;
    Ground { h, road: on * valley, bank: bank * ss(560.0, 480.0, r), paddy, forest, flood, crop, bund, worn }
}

pub struct Land {
    pub near_h: Vec<f32>,
    pub near_a: Vec<[u8; 4]>,
    pub near_b: Vec<[u8; 4]>,
    pub far_h: Vec<f32>,
    pub far_a: Vec<[u8; 4]>,
}
fn b(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0) as u8
}
impl Land {
    pub fn new() -> Self {
        let grid = |n: usize, m: f32| -> Vec<Ground> {
            (0..n * n)
                .into_par_iter()
                .map(|i| {
                    let c = |k: usize| ((k as f32 + 0.5) / n as f32 - 0.5) * m;
                    ground(c(i % n), c(i / n))
                })
                .collect()
        };
        let (n, f) = (grid(NEAR, NEAR_M), grid(FAR, FAR_M));
        Land {
            near_h: n.iter().map(|g| g.h).collect(),
            near_a: n.iter().map(|g| [b(g.road), b(g.bank), b(g.paddy), b(g.forest)]).collect(),
            near_b: n.iter().map(|g| [b(g.flood), b(g.crop), b(g.bund), b(g.worn)]).collect(),
            far_h: f.iter().map(|g| g.h).collect(),
            far_a: f.iter().map(|g| [0, 0, 0, b(g.forest)]).collect(),
        }
    }
    fn at(v: &[f32], n: usize, m: f32, x: f32, z: f32) -> f32 {
        let c = |k: f32| ((k / m + 0.5) * n as f32 - 0.5).clamp(0.0, n as f32 - 1.001);
        let (u, w) = (c(x), c(z));
        let (i, j) = (u as usize, w as usize);
        let (a, d) = (u - i as f32, w - j as f32);
        let g = |i: usize, j: usize| v[j * n + i];
        mix(mix(g(i, j), g(i + 1, j), a), mix(g(i, j + 1), g(i + 1, j + 1), a), d)
    }
    pub fn height(&self, x: f32, z: f32) -> f32 {
        if x.abs().max(z.abs()) < NEAR_M * 0.5 - 1.0 {
            Self::at(&self.near_h, NEAR, NEAR_M, x, z)
        } else {
            Self::at(&self.far_h, FAR, FAR_M, x, z)
        }
    }
    pub fn normal(&self, x: f32, z: f32) -> Vec3 {
        let e = if x.abs().max(z.abs()) < NEAR_M * 0.5 - 3.0 { 1.0 } else { 10.0 };
        vec3(self.height(x - e, z) - self.height(x + e, z), 2.0 * e, self.height(x, z - e) - self.height(x, z + e)).normalize()
    }
    pub fn masks(&self, x: f32, z: f32) -> ([u8; 4], [u8; 4]) {
        let c = |k: f32, n: usize, m: f32| (((k / m + 0.5) * n as f32) as isize).clamp(0, n as isize - 1) as usize;
        if x.abs().max(z.abs()) < NEAR_M * 0.5 {
            let i = c(z, NEAR, NEAR_M) * NEAR + c(x, NEAR, NEAR_M);
            (self.near_a[i], self.near_b[i])
        } else {
            (self.far_a[c(z, FAR, FAR_M) * FAR + c(x, FAR, FAR_M)], [0; 4])
        }
    }
}
