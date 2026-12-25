//! The map of the campaign, drawn as an old surveyor would: hills in short
//! strokes down their slopes, rivers in washes lined along their banks,
//! woods in dabs of the brush, and over it the way each army went and a
//! numbered seal at every battle.

use gc_type::Face;
use glam::Vec2;

use crate::canvas::{Area, CINNABAR, Canvas, Hand, Ink, SUMI, Side, pigment};
use crate::noise::{fbm, hash, mix, noise, smoothstep};
use crate::{Land, Tale};

/// The river's blue-grey, and the woods' green-black.
const WATER: Ink = [0.40, 0.53, 0.60];
const LEAVES: Ink = [0.26, 0.31, 0.21];
const EARTH: Ink = [0.62, 0.50, 0.36];

impl Land {
    /// `field` read between its samples at `x`, `y` in 0 to 1.
    fn read(&self, field: &[f32], x: f32, y: f32) -> f32 {
        let n = self.side as f32;
        let fx = (x * n - 0.5).clamp(0.0, n - 1.0);
        let fy = (y * n - 0.5).clamp(0.0, n - 1.0);
        let (ix, iy) = (fx as usize, fy as usize);
        let (jx, jy) = ((ix + 1).min(self.side - 1), (iy + 1).min(self.side - 1));
        let at = |x: usize, y: usize| field[y * self.side + x];
        let (s, t) = (fx - ix as f32, fy - iy as f32);
        mix(
            mix(at(ix, iy), at(jx, iy), s),
            mix(at(ix, jy), at(jx, jy), s),
            t,
        )
    }

    fn sound(&self) -> bool {
        let n = self.side * self.side;
        self.side >= 2 && self.height.len() == n && self.water.len() == n && self.wood.len() == n
    }

    fn wooded(&self, x: f32, y: f32) -> bool {
        let cell = |v: f32| ((v * self.side as f32) as usize).min(self.side - 1);
        self.wood[cell(y) * self.side + cell(x)] != 0
    }
}

/// Draw the map of `tale` into the square `a`.
pub fn draw(canvas: &mut Canvas, a: Area, land: &Land, tale: &Tale) {
    if !land.sound() {
        return;
    }
    let seed = tale.seed;
    let size = a.w as f32;
    let step = 1.0 / land.side as f32;
    let place = |p: Vec2| Vec2::new(a.x as f32, a.y as f32) + p * size;
    let slope = |u: f32, v: f32| {
        let h = |u, v| land.read(&land.height, u, v);
        let span = 2.0 * step * land.tiles;
        Vec2::new(
            (h(u + step, v) - h(u - step, v)) / span,
            (h(u, v + step) - h(u, v - step)) / span,
        )
    };
    // Where the drawing frays out into the bare sheet, 0 to 1.
    let edge = |u: f32, v: f32| {
        let rim = u.min(1.0 - u).min(v).min(1.0 - v);
        let wob = fbm(u * 9.0, v * 9.0, 4, seed ^ 91);
        smoothstep(0.004, 0.032, rim - 0.034 * (wob - 0.2))
    };
    let top = land.height.iter().copied().fold(0.0, f32::max).max(0.5);
    // Water softened to how near the bank is, for the lines along it.
    let wet: Vec<f32> = (land.water.iter())
        .map(|&d| f32::from(u8::from(d > 0.0)))
        .collect();
    let shore = soften(&wet, land.side, 2);
    let broad = soften(&wet, land.side, 5);

    // The washes: high ground, the shaded sides of hills, and water.
    canvas.glaze(a, |x, y| {
        let u = (x as f32 + 0.5 - a.x as f32) / size;
        let v = (y as f32 + 0.5 - a.y as f32) / size;
        let on = edge(u, v);
        if on <= 0.0 {
            return (0.0, SUMI);
        }
        let (fx, fy) = (x as f32, y as f32);
        let w = land.read(&shore, u, v) + (noise(fx * 0.14, fy * 0.14, seed ^ 5) - 0.5) * 0.10;
        if w > 0.5 {
            // Darker along the bank, with one ripple line inside it.
            let far = land.read(&broad, u, v);
            let bank = smoothstep(0.80, 0.50, w);
            let ripple = smoothstep(0.03, 0.0, (far - 0.72).abs());
            let much = 0.34
                + 0.36 * bank
                + 0.18 * ripple
                + 0.16 * (fbm(fx * 0.02, fy * 0.02, 3, seed ^ 6) - 0.5);
            return (much * on, WATER);
        }
        let g = slope(u, v);
        // Lit from the top left corner.
        let shade = smoothstep(0.02, 0.8, g.x + g.y);
        let high = land.read(&land.height, u, v) / top;
        let wash = fbm(fx * 0.013, fy * 0.013, 4, seed ^ 8);
        let much = 0.10 + 0.20 * smoothstep(0.35, 1.0, high) + 0.46 * shade + 0.16 * (wash - 0.5);
        let bank = smoothstep(0.24, 0.48, w) * 0.42;
        let ink = std::array::from_fn(|i| mix(EARTH[i], SUMI[i], (shade * 0.55).max(bank)));
        ((much + bank).clamp(0.0, 0.9) * on, ink)
    });

    // Hills: strokes down the slope, longer and blacker the steeper it is.
    let cells = 118;
    for k in 0..cells * cells {
        let (i, j) = (k % cells, k / cells);
        let r = |n| hash(i, j, seed ^ (100u32 + n));
        let p = Vec2::new(i as f32 + r(1), j as f32 + r(2)) / cells as f32;
        let g = slope(p.x, p.y);
        let steep = g.length();
        if steep < 0.30 || land.read(&shore, p.x, p.y) > 0.35 || edge(p.x, p.y) < 0.6 {
            continue;
        }
        let force = smoothstep(0.30, 1.6, steep);
        let down = -g / steep;
        let long = (0.006 + 0.012 * force) * (0.7 + 0.6 * r(3));
        let bend = down.perp() * (r(4) - 0.5) * 0.3;
        let way = [p, p + (down + bend) * long * 0.5, p + (down - bend) * long].map(place);
        // The brush lands heavy at the top of the hill and lifts.
        canvas.stroke(
            &way,
            |t| (0.9 + 1.5 * force) * (1.0 - 0.75 * t),
            SUMI,
            0.34 + 0.46 * force,
            0.25,
            seed ^ k as u32,
        );
    }

    // Woods: tufts of three dabs, back to front.
    let cells = 84;
    for k in 0..cells * cells {
        let (i, j) = (k % cells, k / cells);
        let r = |n| hash(i, j, seed ^ (200u32 + n));
        let p = Vec2::new(i as f32 + r(1), j as f32 + r(2)) / cells as f32;
        if !land.wooded(p.x, p.y) || edge(p.x, p.y) < 0.7 || r(3) < 0.18 {
            continue;
        }
        let at = place(p);
        let big = size / 1000.0 * (4.0 + 2.6 * r(4));
        let trunk = [at, at + Vec2::new(0.0, big * 1.5)];
        canvas.stroke(&trunk, |_| 0.8, SUMI, 0.55, 0.0, k as u32);
        for (n, off) in [(-0.62, 0.1), (0.62, 0.05), (0.0, -0.72)]
            .iter()
            .enumerate()
        {
            let at = at + Vec2::new(off.0, off.1) * big;
            canvas.blot(at, big * 0.74, LEAVES, 0.50, (k * 3 + n as i32) as u32);
        }
    }

    // The armies' marches, each in its side's dye, drying as they go.
    for (k, march) in (0..).zip(&tale.marches) {
        // A little aside of each other, where two went one road.
        let aside = Vec2::splat((k as f32 - 1.5) * 0.003);
        let way: Vec<Vec2> = curve(&march.way)
            .into_iter()
            .map(|p| place(p + aside))
            .collect();
        let ink = pigment(march.dye);
        let wide = size * 0.0046;
        canvas.stroke(
            &way,
            |t| wide * (0.65 + 0.5 * t),
            ink,
            0.80,
            0.42,
            seed ^ (k + 300),
        );
        if let [.., was, end] = way[..] {
            // The head of an arrow, in two flicks.
            let back = (way[way.len().saturating_sub(6)] - end).normalize_or(was - end);
            for turn in [0.5f32, -0.5] {
                let flick = [end, end + Vec2::from_angle(turn).rotate(back) * wide * 6.5];
                canvas.stroke(&flick, |t| wide * (1.0 - 0.7 * t), ink, 0.85, 0.1, seed ^ k);
            }
        }
    }

    // Towns: a walled square with a roof line and a banner in the dye.
    for (k, town) in (0..).zip(&tale.towns) {
        let at = place(town.at);
        let ink = pigment(town.dye);
        let r = size * 0.0135;
        canvas.blot(at, r * 1.9, ink, 0.55, seed ^ (400 + k));
        let c = [
            (-1.0, -0.7),
            (1.0, -0.7),
            (1.0, 0.8),
            (-1.0, 0.8),
            (-1.0, -0.7),
        ];
        let walls = c.map(|(x, y)| at + Vec2::new(x, y) * r);
        canvas.stroke(&walls, |_| 1.7, SUMI, 0.92, 0.1, seed ^ k);
        let roof = [(-1.45, -0.62), (0.0, -1.55), (1.45, -0.62)];
        let roof = roof.map(|(x, y)| at + Vec2::new(x, y) * r);
        canvas.stroke(&roof, |_| 2.4, SUMI, 0.95, 0.1, seed ^ (k + 9));
        if !town.name.is_empty() {
            let hand = Hand::new(Face::Book, size * 0.024, SUMI);
            let half = hand.width(&town.name) * 0.5 + 6.0;
            let x = at.x.clamp(a.x as f32 + half, (a.x + a.w) as f32 - half);
            let low = town.at.y < 0.93;
            let y = at.y + if low { r * 2.0 + 14.0 } else { -r * 2.6 };
            canvas.write(hand, x, y, Side::Middle, &town.name);
        }
    }

    // A numbered seal at every battle, over all the rest.
    for (k, battle) in (0u32..).zip(&tale.battles) {
        let r = size * 0.021;
        let at = place(battle.at.clamp(Vec2::splat(0.03), Vec2::splat(0.97)));
        // Crossed strokes behind it, for swords.
        for turn in [0.75f32, 2.4] {
            let v = Vec2::from_angle(turn) * r * 1.9;
            canvas.stroke(
                &[at - v, at + v],
                |t| 3.2 - 1.6 * t,
                SUMI,
                0.9,
                0.2,
                seed ^ k,
            );
        }
        canvas.blot(at, r * 1.05, CINNABAR, 0.55, seed ^ k);
        let d = (2.0 * r) as i32;
        let a = Area::new((at.x - r) as i32, (at.y - r) as i32, d, d);
        canvas.seal(a, &[&(k + 1).to_string()], r * 1.35, true, seed ^ (500 + k));
    }
}

/// A smooth way through `way`, some steps between each two places.
fn curve(way: &[Vec2]) -> Vec<Vec2> {
    let at = |k: isize| way[k.clamp(0, way.len() as isize - 1) as usize];
    let mut out = Vec::new();
    for k in 0..way.len().saturating_sub(1) as isize {
        for s in 0..8 {
            let t = s as f32 / 8.0;
            out.push(at(k - 1).catmull(at(k), at(k + 1), at(k + 2), t));
        }
    }
    out.extend(way.last());
    out
}

trait Catmull {
    fn catmull(self, b: Vec2, c: Vec2, d: Vec2, t: f32) -> Vec2;
}

impl Catmull for Vec2 {
    /// Between `b` and `c`, with `self` before them and `d` after.
    fn catmull(self, b: Vec2, c: Vec2, d: Vec2, t: f32) -> Vec2 {
        let a = self;
        0.5 * (2.0 * b
            + (c - a) * t
            + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
            + (3.0 * b - a - 3.0 * c + d) * t * t * t)
    }
}

/// Each cell as the mean of those within `r` of it, twice over.
fn soften(field: &[f32], side: usize, r: usize) -> Vec<f32> {
    let mut from = field.to_vec();
    for _ in 0..2 {
        for along in [true, false] {
            let mut to = vec![0.0; from.len()];
            for a in 0..side {
                for b in 0..side {
                    let (lo, hi) = (b.saturating_sub(r), (b + r).min(side - 1));
                    let sum: f32 = (lo..=hi)
                        .map(|c| {
                            if along {
                                from[a * side + c]
                            } else {
                                from[c * side + a]
                            }
                        })
                        .sum();
                    let k = if along { a * side + b } else { b * side + a };
                    to[k] = sum / (hi - lo + 1) as f32;
                }
            }
            from = to;
        }
    }
    from
}
