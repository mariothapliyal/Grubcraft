//! The particle atlas of High and Ultra: sixteen pictures of four channels.
//!
//! Standard keeps the small single-channel atlas of `particles.rs` (four
//! columns by two rows). High and Ultra draw from this one instead, a 4 by 4
//! grid of RGBA8 pictures, so that smoke can be eroded and shaded and fire can
//! be drawn from flame tongues:
//!
//! - the four puffs (cells 0 to 3): R the density (the Standard picture), G
//!   the thickness (how much smoke the light has to get through), B a second
//!   noise that tiles inside its cell (what erodes a puff into wisps, and what
//!   Ultra scrolls to churn its inside), A the thin fringe where a puff is
//!   neither clear nor solid (it glows when the sun is behind it);
//! - the glow, streak, shard and ring (cells 4 to 7): R the density, G a copy
//!   of it, B the noise, A the fringe;
//! - four flame tongues (cells 8 to 11): R the density, G how far along the
//!   tongue (0 at the foot, 1 at the tip), B the noise, A the hot core;
//! - two fireballs (cells 12 and 13): R the density, G how near the middle
//!   (the heat), B the noise, A the fringe.
//!
//! The picture is `HIGH_CELL` texels on a side for High and `ULTRA_CELL` for
//! Ultra (built on a worker thread, `particles.rs`); every cell has the same
//! place in both, so the shader does not know which it has.

use crate::particles::{Shape, density, fbm, hash, smoothstep};

/// Pictures across and down.
pub(crate) const CELLS: [usize; 2] = [4, 4];
/// Mip levels (the pictures fade to nothing before their edges).
pub(crate) const MIPS: usize = 5;
/// Texels on a side of one picture.
pub(crate) const HIGH_CELL: usize = 128;
pub(crate) const ULTRA_CELL: usize = 256;

/// Value noise that repeats every `period` cells, so a picture's second noise
/// can scroll round inside its cell.
fn tiled(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (ux, uy) = (smoothstep(0.0, 1.0, fx), smoothstep(0.0, 1.0, fy));
    let wrap = |v: f32| (v as i32).rem_euclid(period);
    let (x0, y0) = (wrap(ix), wrap(iy));
    let (x1, y1) = ((x0 + 1) % period, (y0 + 1) % period);
    let a = hash(x0, y0, seed);
    let b = hash(x1, y0, seed);
    let c = hash(x0, y1, seed);
    let d = hash(x1, y1, seed);
    let top = a + (b - a) * ux;
    top + ((c + (d - c) * ux) - top) * uy
}

/// Four octaves of [`tiled`] over a cell's own coordinates (0 to 1), from
/// `base` repeats across.
fn tiled_fbm(u: f32, v: f32, base: i32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut period = base;
    for octave in 0..4 {
        sum += amp * tiled(u * period as f32, v * period as f32, period, seed + octave);
        amp *= 0.5;
        period *= 2;
    }
    sum / 0.9375
}

/// How much of a box-shaped picture shows at (x, y): all of it inside, none
/// at the border.
fn frame(x: f32, y: f32) -> f32 {
    1.0 - smoothstep(0.86, 0.99, x.abs().max(y.abs()))
}

/// One flame tongue's four channels at (x, y), each from -1 to 1 with the
/// foot at the bottom (y = -1 is the picture's first row, which the shader
/// draws lowest).
fn tongue(variant: u32, x: f32, y: f32) -> [f32; 4] {
    let t = (y + 0.85) / 1.7;
    let phase = variant as f32 * 1.7;
    let tc = t.clamp(0.0, 1.0);
    // A lick that leans and wavers more toward the tip.
    let bend = 0.2 * tc * (tc * 4.2 + phase).sin() + 0.09 * tc * (tc * 11.0 + phase * 2.3).sin();
    let width = 0.44 * (1.0 - tc).powf(0.8) * (0.55 + 0.45 * smoothstep(0.0, 0.2, tc)) + 0.015;
    let dx = (x - bend) / width;
    let n = fbm(x * 2.4 + phase * 3.0, y * 2.4 + phase, 90 + variant);
    let core = (-dx * dx * 1.5).exp();
    let along = smoothstep(0.0, 0.06, t) * (1.0 - smoothstep(0.8, 1.0, t));
    let r = (core * along * (0.62 + 0.62 * n) * frame(x, y)).clamp(0.0, 1.0);
    [r, tc, 0.0, (core * (1.0 - tc)).clamp(0.0, 1.0)]
}

/// A fireball's density and heat at (x, y): a lumpy round body, hottest at
/// the middle.
fn fireball(variant: u32, x: f32, y: f32) -> [f32; 4] {
    let r = x.hypot(y);
    let seed = 200 + variant * 11;
    let warp = fbm(x * 2.1 + 7.0 * variant as f32, y * 2.1 - 3.0, seed);
    let warp2 = fbm(x * 4.7 - 2.0, y * 4.7 + 5.0 * variant as f32, seed + 5);
    let d = r + (warp - 0.5) * 0.9 + (warp2 - 0.5) * 0.3;
    let body = 1.0 - smoothstep(0.15, 0.85, d);
    let r_out = (body * (0.8 + 0.4 * warp2) * (1.0 - smoothstep(0.8, 0.98, r))).clamp(0.0, 1.0);
    [
        r_out,
        (1.0 - r * 1.1).clamp(0.0, 1.0),
        0.0,
        (4.0 * r_out * (1.0 - r_out)).clamp(0.0, 1.0),
    ]
}

/// The atlas as mip levels of RGBA8 texels, finest first, with each level's
/// width and height. `cell` is the texels on a side of one picture.
pub(crate) fn atlas(cell: usize) -> Vec<(u32, u32, Vec<u8>)> {
    let (w, h) = (cell * CELLS[0], cell * CELLS[1]);
    let mut level = vec![0u8; w * h * 4];
    let mut put = |ox: usize, oy: usize, tx: usize, ty: usize, rgba: [f32; 4]| {
        let at = ((oy + ty) * w + ox + tx) * 4;
        for (k, v) in rgba.iter().enumerate() {
            level[at + k] = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    };
    for index in 0..CELLS[0] * CELLS[1] {
        let (ox, oy) = ((index % CELLS[0]) * cell, (index / CELLS[0]) * cell);
        for ty in 0..cell {
            for tx in 0..cell {
                let u = (tx as f32 + 0.5) / cell as f32;
                let v = (ty as f32 + 0.5) / cell as f32;
                let (x, y) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
                let seed = index as u32 * 7 + 1;
                // The last two pictures are blank: no noise for them.
                let noise = if index < 14 {
                    tiled_fbm(u, v, 4, seed)
                } else {
                    0.0
                };
                let pixel = match index {
                    0..=7 => {
                        let shape = Shape::STANDARD[index];
                        let d = density(shape, x, y);
                        let thick = d.powf(1.4);
                        let fringe = 4.0 * d * (1.0 - d);
                        [d, if index < 4 { thick } else { d }, noise, fringe]
                    }
                    8..=11 => {
                        let mut t = tongue((index - 8) as u32, x, y);
                        t[2] = noise;
                        t
                    }
                    12..=13 => {
                        let mut f = fireball((index - 12) as u32, x, y);
                        f[2] = noise;
                        f
                    }
                    _ => [0.0; 4],
                };
                put(ox, oy, tx, ty, pixel);
            }
        }
    }
    let mut levels = vec![(w as u32, h as u32, level)];
    for _ in 1..MIPS {
        let (pw, ph, prev) = levels.last().expect("a first level");
        let (pw, ph) = (*pw as usize, *ph as usize);
        let next = halve(prev, pw, ph);
        levels.push((pw as u32 / 2, ph as u32 / 2, next));
    }
    levels
}

/// The next smaller copy of an RGBA picture `w` by `h`.
pub(crate) fn halve(from: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut to = Vec::with_capacity((w / 2) * (h / 2) * 4);
    for y in 0..h / 2 {
        for x in 0..w / 2 {
            for k in 0..4 {
                let at = |dx, dy| u32::from(from[((2 * y + dy) * w + 2 * x + dx) * 4 + k]);
                to.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
            }
        }
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_noise_tiles() {
        // The same value a whole period on, so a scroll wraps without a seam.
        for (u, v) in [(0.1, 0.2), (0.77, 0.4), (0.5, 0.93)] {
            let a = tiled(u * 4.0, v * 4.0, 4, 3);
            let b = tiled(u * 4.0 + 4.0, v * 4.0 + 8.0, 4, 3);
            assert!((a - b).abs() < 1e-5);
        }
    }

    #[test]
    fn every_picture_fades_to_nothing_before_its_border() {
        let levels = atlas(HIGH_CELL);
        let (w, texels) = (levels[0].0 as usize, &levels[0].2);
        for cell in 0..14 {
            let (ox, oy) = ((cell % CELLS[0]) * HIGH_CELL, (cell / CELLS[0]) * HIGH_CELL);
            let mut edge = 0;
            let mut most = 0;
            for i in 0..HIGH_CELL {
                for (x, y) in [(i, 0), (i, HIGH_CELL - 1), (0, i), (HIGH_CELL - 1, i)] {
                    edge = edge.max(texels[((oy + y) * w + ox + x) * 4]);
                }
            }
            for y in 0..HIGH_CELL {
                for x in 0..HIGH_CELL {
                    most = most.max(texels[((oy + y) * w + ox + x) * 4]);
                }
            }
            assert_eq!(edge, 0, "picture {cell} reaches its border");
            assert!(most > 150, "picture {cell} is empty");
        }
    }

    #[test]
    fn the_red_channel_of_the_old_pictures_is_the_old_density() {
        let levels = atlas(HIGH_CELL);
        let (w, texels) = (levels[0].0 as usize, &levels[0].2);
        for cell in 0..8 {
            let (ox, oy) = ((cell % CELLS[0]) * HIGH_CELL, (cell / CELLS[0]) * HIGH_CELL);
            for (tx, ty) in [(64, 64), (30, 90), (100, 20)] {
                let x = (tx as f32 + 0.5) / HIGH_CELL as f32 * 2.0 - 1.0;
                let y = (ty as f32 + 0.5) / HIGH_CELL as f32 * 2.0 - 1.0;
                let want = (density(Shape::STANDARD[cell], x, y) * 255.0 + 0.5) as u8;
                assert_eq!(texels[((oy + ty) * w + ox + tx) * 4], want);
            }
        }
    }

    #[test]
    fn a_tongue_stands_with_its_foot_down_and_narrows_to_a_tip() {
        let levels = atlas(HIGH_CELL);
        let (w, texels) = (levels[0].0 as usize, &levels[0].2);
        let (ox, oy) = (0, 2 * HIGH_CELL);
        let width_at = |row: usize| {
            (0..HIGH_CELL)
                .filter(|&x| texels[((oy + row) * w + ox + x) * 4] > 60)
                .count()
        };
        assert!(width_at(HIGH_CELL / 6) > width_at(HIGH_CELL * 3 / 4));
        assert!(width_at(HIGH_CELL * 3 / 4) > 0);
    }

    #[test]
    fn the_mips_are_whole_halves() {
        let levels = atlas(HIGH_CELL);
        assert_eq!(levels.len(), MIPS);
        for pair in levels.windows(2) {
            assert_eq!((pair[1].0, pair[1].1), (pair[0].0 / 2, pair[0].1 / 2));
        }
    }
}
