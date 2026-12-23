//! A small software rasteriser: triangles in view space (x right, y up, z
//! toward the viewer), looked at straight on, with a depth buffer, several
//! samples a pixel and three lights. The same input gives the same pixels.

use glam::{Vec2, Vec3};

/// Samples along each side of a pixel.
pub const SAMPLES: usize = 4;

/// One corner of a triangle.
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    pub pos: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    /// Linear colour.
    pub color: Vec3,
}

/// A material's maps, decoded.
pub struct Maps {
    pub side: usize,
    /// sRGB colour, the team share in alpha.
    pub albedo: Vec<[u8; 4]>,
    /// Normal x and y, occlusion, roughness (linear).
    pub shade: Vec<[u8; 4]>,
    /// sRGB emitted light, metalness in alpha.
    pub emit: Vec<[u8; 4]>,
}

/// What a triangle is painted with.
pub enum Paint<'a> {
    /// The corners' own colours.
    Plain,
    /// A material, the team's parts in `team` (linear), washed by `wash`.
    Textured {
        maps: &'a Maps,
        team: Vec3,
        wash: Vec3,
    },
    /// The corners' colours, glowing this much.
    Glow(f32),
}

pub fn linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_rgb(c: [u8; 3]) -> Vec3 {
    Vec3::new(linear(c[0]), linear(c[1]), linear(c[2]))
}

fn srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

fn sample(map: &[[u8; 4]], side: usize, uv: Vec2) -> [u8; 4] {
    let at = |v: f32| ((v.clamp(0.0, 1.0) * side as f32) as usize).min(side - 1);
    map[at(uv.y) * side + at(uv.x)]
}

/// A warm key light from the upper left, a cool fill from the right, sky and
/// ground around, and a little light along the rim.
fn light(albedo: Vec3, n: Vec3, ao: f32) -> Vec3 {
    let key = Vec3::new(-0.60, 0.62, 0.50).normalize();
    let fill = Vec3::new(0.85, 0.05, 0.45).normalize();
    let around = Vec3::new(0.20, 0.16, 0.13).lerp(Vec3::new(0.50, 0.57, 0.70), n.y * 0.5 + 0.5);
    let lit = Vec3::new(1.00, 0.88, 0.68) * (n.dot(key).max(0.0) * 1.9)
        + Vec3::new(0.45, 0.58, 0.90) * (n.dot(fill).max(0.0) * 0.45)
        + around * (1.05 * ao);
    let edge = (1.0 - n.z.max(0.0)).powi(3) * (0.6 + 0.4 * n.y);
    albedo * lit + Vec3::new(0.62, 0.70, 0.90) * (edge * 0.30) * (albedo + Vec3::splat(0.25))
}

/// A square picture being drawn: for each sample its depth and linear colour.
pub struct Canvas {
    side: usize,
    depth: Vec<f32>,
    color: Vec<Vec3>,
    /// The middle of the frame in view space and half its height and width.
    middle: Vec2,
    half: f32,
}

impl Canvas {
    /// A picture `pixels` a side, showing the square of `half` around
    /// `middle`.
    pub fn new(pixels: usize, middle: Vec2, half: f32) -> Canvas {
        let side = pixels * SAMPLES;
        Canvas {
            side,
            depth: vec![f32::NEG_INFINITY; side * side],
            color: vec![Vec3::ZERO; side * side],
            middle,
            half,
        }
    }

    fn place(&self, p: Vec3) -> Vec2 {
        let scale = self.side as f32 / (2.0 * self.half);
        Vec2::new(
            (p.x - self.middle.x + self.half) * scale,
            (self.middle.y + self.half - p.y) * scale,
        )
    }

    /// Draw a triangle, both of its sides.
    pub fn triangle(&mut self, c: &[Corner; 3], paint: &Paint<'_>) {
        let p = [
            self.place(c[0].pos),
            self.place(c[1].pos),
            self.place(c[2].pos),
        ];
        let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
        if area.abs() < 1e-6 {
            return;
        }
        let low = p[0].min(p[1]).min(p[2]).max(Vec2::ZERO);
        let high = p[0].max(p[1]).max(p[2]).min(Vec2::splat(self.side as f32));
        if low.x >= high.x || low.y >= high.y {
            return;
        }
        for y in low.y as usize..(high.y.ceil() as usize).min(self.side) {
            for x in low.x as usize..(high.x.ceil() as usize).min(self.side) {
                let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let w0 = (p[2] - p[1]).perp_dot(at - p[1]) / area;
                let w1 = (p[0] - p[2]).perp_dot(at - p[2]) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-5 || w1 < -1e-5 || w2 < -1e-5 {
                    continue;
                }
                let z = c[0].pos.z * w0 + c[1].pos.z * w1 + c[2].pos.z * w2;
                let k = y * self.side + x;
                if z <= self.depth[k] {
                    continue;
                }
                self.depth[k] = z;
                let mut n =
                    (c[0].normal * w0 + c[1].normal * w1 + c[2].normal * w2).normalize_or(Vec3::Z);
                // Thin parts light from whichever side shows.
                if n.z < -0.2 {
                    n = -n;
                }
                let plain = c[0].color * w0 + c[1].color * w1 + c[2].color * w2;
                self.color[k] = match paint {
                    Paint::Plain => light(plain, n, 1.0),
                    Paint::Glow(g) => light(plain, n, 1.0) + plain * *g,
                    Paint::Textured { maps, team, wash } => {
                        let uv = c[0].uv * w0 + c[1].uv * w1 + c[2].uv * w2;
                        let a = sample(&maps.albedo, maps.side, uv);
                        let b = sample(&maps.shade, maps.side, uv);
                        let e = sample(&maps.emit, maps.side, uv);
                        let paint = linear_rgb([a[0], a[1], a[2]]);
                        let grey = paint.dot(Vec3::new(0.3, 0.59, 0.11));
                        let albedo =
                            paint.lerp(*team * (grey * 1.25).min(1.2), f32::from(a[3]) / 255.0);
                        light(albedo * *wash, n, f32::from(b[2]) / 255.0)
                            + linear_rgb([e[0], e[1], e[2]])
                    }
                };
            }
        }
    }

    /// Mark `count` small pips along the bottom left, one an upgrade.
    pub fn pips(&mut self, count: u8) {
        let pixel = SAMPLES;
        let gold = linear_rgb([242, 196, 70]);
        let rim = linear_rgb([30, 22, 18]);
        for k in 0..usize::from(count) {
            // In cell pixels: diamonds five wide, side by side.
            let (cx, cy) = (10 + 13 * k as i32, (self.side / pixel) as i32 - 10);
            for y in (cy - 7) * pixel as i32..(cy + 7) * pixel as i32 {
                for x in (cx - 7) * pixel as i32..(cx + 7) * pixel as i32 {
                    let d = (x - cx * pixel as i32).abs() + (y - cy * pixel as i32).abs();
                    let at = y as usize * self.side + x as usize;
                    if d <= 6 * pixel as i32 {
                        self.depth[at] = f32::MAX;
                        self.color[at] = if d <= 4 * pixel as i32 { gold } else { rim };
                    }
                }
            }
        }
    }

    /// The picture as straight sRGB RGBA, a soft dark line round what is
    /// drawn so it stands off any ground.
    pub fn finish(&self) -> Vec<[u8; 4]> {
        let pixels = self.side / SAMPLES;
        let mut color = vec![Vec3::ZERO; pixels * pixels];
        let mut cover = vec![0.0f32; pixels * pixels];
        for y in 0..pixels {
            for x in 0..pixels {
                let mut sum = Vec3::ZERO;
                let mut n = 0;
                for sy in 0..SAMPLES {
                    for sx in 0..SAMPLES {
                        let k = (y * SAMPLES + sy) * self.side + x * SAMPLES + sx;
                        if self.depth[k] > f32::NEG_INFINITY {
                            // A soft shoulder, so lit metal keeps its shape.
                            let c = self.color[k];
                            sum += c * 1.35 / (Vec3::ONE + c * 0.40);
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    color[y * pixels + x] = sum / n as f32;
                    cover[y * pixels + x] = n as f32 / (SAMPLES * SAMPLES) as f32;
                }
            }
        }
        let ink = linear_rgb([30, 22, 18]);
        let mut out = vec![[0; 4]; pixels * pixels];
        for y in 0..pixels {
            for x in 0..pixels {
                let k = y * pixels + x;
                let mut near = 0.0f32;
                for (dx, dy) in [
                    (-2i32, 0),
                    (2, 0),
                    (0, -2),
                    (0, 2),
                    (-1, -1),
                    (1, -1),
                    (-1, 1),
                    (1, 1),
                    (-1, 0),
                    (1, 0),
                    (0, -1),
                    (0, 1),
                ] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx >= 0 && ny >= 0 && (nx as usize) < pixels && (ny as usize) < pixels {
                        near = near.max(cover[ny as usize * pixels + nx as usize]);
                    }
                }
                let own = cover[k];
                let line = near * 0.75 * (1.0 - own);
                let alpha = own + line;
                if alpha > 0.0 {
                    let c = (color[k] * own + ink * line) / alpha;
                    out[k] = [
                        srgb(c.x),
                        srgb(c.y),
                        srgb(c.z),
                        (alpha * 255.0).round() as u8,
                    ];
                }
            }
        }
        bleed(&mut out, pixels);
        out
    }
}

/// Spread colour into the clear pixels beside drawn ones, so that smooth
/// sampling doesn't draw a dark fringe.
fn bleed(rgba: &mut [[u8; 4]], side: usize) {
    for _ in 0..2 {
        let before = rgba.to_vec();
        for y in 0..side {
            for x in 0..side {
                let k = y * side + x;
                if before[k] != [0; 4] {
                    continue;
                }
                let near = [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ];
                if let Some(c) = near
                    .iter()
                    .filter(|&&(x, y)| x < side && y < side)
                    .map(|&(x, y)| before[y * side + x])
                    .find(|c| c[3] > 0 || c[..3] != [0, 0, 0])
                {
                    rgba[k] = [c[0], c[1], c[2], 0];
                }
            }
        }
    }
}
