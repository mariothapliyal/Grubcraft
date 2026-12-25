//! What the ground's colour follows beyond height: where the water is, where
//! the land holds it, which way a slope faces and where trees shade it,
//! baked once a tile at `set_terrain` (docs/31-surface-detail.md, "Living
//! ground"). One RGBA8 texel a tile, in the shader's `ecology`:
//!
//! - r: moisture, 0 bone dry to 1 at the water's edge: the distance to
//!   water, and how much the ground lies in a hollow or on a rise;
//! - g: sun exposure, 0.5 on flat ground, up on slopes that face the sun and
//!   on ridges, down on slopes turned from it and in hollows;
//! - b: canopy, how thickly trees stand over the tile (`set_canopy`, from
//!   the game's own scatter; 0 until it is told). Its lowest bit says instead
//!   that a ditch is dug there, so that no grass stands in it (`DITCH`);
//! - a: how dry the grass is, in patches (`patches`).
//!
//! All of it is picture only. The ground's palette reads it (`ground_material`
//! in world.wgsl) under the habitat's and the lands' own colours, so a colour
//! that tells the player something is never imitated: this only shifts the
//! plain grass and soil.

use crate::Terrain;
use crate::water_data::{bilinear_height, chamfer, wet_tiles};

/// How far from water the ground still feels it, in tiles (the distance
/// term falls off with `exp(-d / REACH)`).
pub const REACH: f32 = 7.0;
/// The radius of the neighbourhood a tile is compared with for hollows and
/// rises, in tiles.
const NEIGHBOURHOOD: usize = 6;
/// Where the sun is on the average day, for which slopes are bright: due
/// south (heading 180, the way the Look presets run) and 40 degrees up.
/// Unit length; x east, y up, z south.
const SUN: [f32; 3] = [0.0, 0.642_787_6, 0.766_044_4];

/// The bake for `t`: a texel a tile, `tiles` a side. The canopy byte is 0.
pub fn bake(t: &Terrain<'_>, tiles: u32) -> Vec<[u8; 4]> {
    let side = tiles as usize;
    let n = side * side;
    let spt = t.samples_per_tile as f32;
    let mut height = Vec::with_capacity(n);
    for i in 0..n {
        let (x, z) = ((i % side) as f32 + 0.5, (i / side) as f32 + 0.5);
        height.push(bilinear_height(t, x * spt, z * spt));
    }
    let wet = wet_tiles(t, tiles);
    let any_water = wet.iter().any(|&w| w);
    let dist = chamfer(&wet, side);
    texels(&height, &wet, &dist, any_water, side)
}

/// The texels from the tiles' heights, which tiles are under water and how
/// far each is from the nearest (`water_data::chamfer`'s thirds of a tile).
pub(crate) fn texels(
    height: &[f32],
    wet: &[bool],
    dist: &[u32],
    any_water: bool,
    side: usize,
) -> Vec<[u8; 4]> {
    let around = box_mean(height, side, NEIGHBOURHOOD);
    let at = |x: i64, z: i64| {
        height[(z.clamp(0, side as i64 - 1) as usize) * side + x.clamp(0, side as i64 - 1) as usize]
    };
    let far = u32::MAX / 2;
    let raw: Vec<[f32; 2]> = (0..side * side)
        .map(|i| {
            let (x, z) = ((i % side) as i64, (i / side) as i64);
            if wet[i] {
                return [1.0, 0.5];
            }
            // Distance to water, tiles; none on a map with no water.
            let near = if any_water && dist[i] < far {
                (-(dist[i] as f32 / 3.0) / REACH).exp()
            } else {
                0.0
            };
            // Hollows (the neighbourhood's mean above the tile) hold water,
            // rises shed it: +1 for a tile a tile below its surroundings.
            let hollow = (around[i] - height[i]).clamp(-1.0, 1.0);
            let moisture = (0.34 + 0.66 * near + 1.4 * hollow).clamp(0.0, 1.0);
            // The slope's normal from central differences over two tiles.
            let dx = (at(x + 1, z) - at(x - 1, z)) * 0.5;
            let dz = (at(x, z + 1) - at(x, z - 1)) * 0.5;
            let len = (dx * dx + dz * dz + 1.0).sqrt();
            let facing = (-dx * SUN[0] + SUN[1] - dz * SUN[2]) / len;
            // Flat ground reads SUN[1]; scale the difference to a byte's
            // worth, and let ridges (rises) catch the wind and sun.
            let exposure = 0.5 + 1.8 * (facing - SUN[1]) - 0.3 * hollow;
            [moisture, exposure.clamp(0.0, 1.0)]
        })
        .collect();
    // A 3 by 3 blur, so the filtered texel does not show the tile grid.
    let soft = blur3(&raw, side);
    // (Nothing else reads the patches, and they take a while to work out.)
    let real = crate::real::on();
    soft.iter()
        .enumerate()
        .map(|(i, &[m, e])| {
            let at = [(i % side) as f32 + 0.5, (i / side) as f32 + 0.5];
            let dry = if real { byte(patches(at, m)) } else { 0 };
            [byte(m), byte(e), 0, dry]
        })
        .collect()
}

/// How dry the grass is at `at` (tiles) where the ground holds `moist`: 0
/// lush to 1 straw, in patches from a hundred tiles down to a few. The
/// realistic look's grass reads it (`shaders/real.wgsl`).
fn patches(at: [f32; 2], moist: f32) -> f32 {
    let of = |scale: f32, off: f32| fbm([at[0] / scale + off, at[1] / scale + off]);
    let d = 0.5 * of(95.0, 0.0) + 0.32 * of(23.0, 11.0) + 0.18 * of(6.0, 5.0);
    // The noise lies in the middle of its range: stretched to the byte's.
    ((d - (moist - 0.4) * 0.22) - 0.25) / 0.5
}

/// Four octaves of value noise, 0 to 1.
fn fbm(mut p: [f32; 2]) -> f32 {
    let hash = |x: f32, z: f32| {
        let mut h = (x as i32 as u32).wrapping_mul(0x8da6_b343)
            ^ (z as i32 as u32).wrapping_mul(0xd816_3841);
        h = (h ^ (h >> 13)).wrapping_mul(0x2c1b_3c6d);
        h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
        ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.0
    };
    let mut a = 0.5;
    let mut sum = 0.0;
    for _ in 0..4 {
        let (i, j) = (p[0].floor(), p[1].floor());
        let ease = |f: f32| f * f * (3.0 - 2.0 * f);
        let (u, v) = (ease(p[0] - i), ease(p[1] - j));
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        sum += a * mix(
            mix(hash(i, j), hash(i + 1.0, j), u),
            mix(hash(i, j + 1.0), hash(i + 1.0, j + 1.0), u),
            v,
        );
        p = [p[0] * 1.6 - p[1] * 1.2 + 7.3, p[0] * 1.2 + p[1] * 1.6 + 7.3];
        a *= 0.5;
    }
    sum / 0.9375
}

/// Write the trees' canopy into the blue byte: `canopy` is how many trees
/// (scaled to their crowns) stand on each tile, row by row; a tile with
/// `FULL_CANOPY` or more is full. The count is spread over a 5 by 5 window,
/// as a crown overhangs its neighbours.
pub fn set_canopy(texels: &mut [[u8; 4]], canopy: &[u8], side: usize) {
    if canopy.len() != side * side || texels.len() != side * side {
        return;
    }
    let share: Vec<f32> = canopy
        .iter()
        .map(|&c| (f32::from(c) / FULL_CANOPY).min(1.0))
        .collect();
    let spread = box_mean(&share, side, 2);
    for (t, s) in texels.iter_mut().zip(spread) {
        // The window averages, so a stand of trees reaches only so far;
        // stretch it to the top of the byte at a third of a full stand.
        t[2] = byte((s * 3.0).min(1.0)) & !DITCH;
    }
}

/// The bit of the canopy byte that says a ditch is dug through the tile
/// (`Renderer::set_ground_cuts`); `blade_growth` in grass.wgsl reads it.
pub const DITCH: u8 = 1;

/// The canopy count (`set_canopy`'s input) that makes a tile all canopy.
pub const FULL_CANOPY: f32 = 8.0;

fn byte(v: f32) -> u8 {
    (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// The mean of each tile's square neighbourhood of radius `r`, edges clamped.
fn box_mean(v: &[f32], side: usize, r: usize) -> Vec<f32> {
    let w = (2 * r + 1) as f32;
    let clamp = |i: i64| i.clamp(0, side as i64 - 1) as usize;
    let mut rows = vec![0.0f32; side * side];
    for z in 0..side {
        for x in 0..side {
            let mut sum = 0.0;
            for dx in -(r as i64)..=r as i64 {
                sum += v[z * side + clamp(x as i64 + dx)];
            }
            rows[z * side + x] = sum / w;
        }
    }
    let mut out = vec![0.0f32; side * side];
    for z in 0..side {
        for x in 0..side {
            let mut sum = 0.0;
            for dz in -(r as i64)..=r as i64 {
                sum += rows[clamp(z as i64 + dz) * side + x];
            }
            out[z * side + x] = sum / w;
        }
    }
    out
}

fn blur3(v: &[[f32; 2]], side: usize) -> Vec<[f32; 2]> {
    let clamp = |i: i64| i.clamp(0, side as i64 - 1) as usize;
    (0..side * side)
        .map(|i| {
            let (x, z) = ((i % side) as i64, (i / side) as i64);
            let mut sum = [0.0f32; 2];
            for dz in -1..=1i64 {
                for dx in -1..=1i64 {
                    let w = if dx == 0 && dz == 0 {
                        4.0
                    } else if dx == 0 || dz == 0 {
                        2.0
                    } else {
                        1.0
                    };
                    let p = v[clamp(z + dz) * side + clamp(x + dx)];
                    sum[0] += p[0] * w;
                    sum[1] += p[1] * w;
                }
            }
            [sum[0] / 16.0, sum[1] / 16.0]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: usize = 32;

    fn texels_of(
        height: impl Fn(usize, usize) -> f32,
        wet: impl Fn(usize, usize) -> bool,
    ) -> Vec<[u8; 4]> {
        let h: Vec<f32> = (0..SIDE * SIDE)
            .map(|i| height(i % SIDE, i / SIDE))
            .collect();
        let w: Vec<bool> = (0..SIDE * SIDE).map(|i| wet(i % SIDE, i / SIDE)).collect();
        let any = w.iter().any(|&b| b);
        let d = chamfer(&w, SIDE);
        texels(&h, &w, &d, any, SIDE)
    }

    fn at(t: &[[u8; 4]], x: usize, z: usize) -> [u8; 4] {
        t[z * SIDE + x]
    }

    #[test]
    fn moisture_falls_with_the_distance_from_water() {
        // A lake on the west edge, flat ground.
        let t = texels_of(|_, _| 3.0, |x, _| x < 3);
        let m = |x| at(&t, x, 16)[0];
        assert!(m(1) >= 250, "water is wet: {}", m(1));
        assert!(
            m(3) > m(8) && m(8) > m(16) && m(16) >= m(28),
            "{} {} {} {}",
            m(3),
            m(8),
            m(16),
            m(28)
        );
        assert!(m(3) > 150, "the bank is moist: {}", m(3));
        assert!(m(28) < 100, "far ground is dry: {}", m(28));
    }

    #[test]
    fn a_hollow_is_wetter_and_a_ridge_drier_than_flat_ground() {
        // No water anywhere: a dish and a hump on a plain.
        let t = texels_of(
            |x, z| {
                let (dx, dz) = (x as f32 - 8.0, z as f32 - 16.0);
                let (ex, ez) = (x as f32 - 24.0, z as f32 - 16.0);
                3.0 - 2.0 * (-(dx * dx + dz * dz) / 8.0).exp()
                    + 2.0 * (-(ex * ex + ez * ez) / 8.0).exp()
            },
            |_, _| false,
        );
        let flat = at(&t, 16, 3);
        let dish = at(&t, 8, 16);
        let hump = at(&t, 24, 16);
        assert!(
            dish[0] > flat[0] + 20,
            "hollow {} flat {}",
            dish[0],
            flat[0]
        );
        assert!(hump[0] + 20 < flat[0], "ridge {} flat {}", hump[0], flat[0]);
        assert!(
            hump[1] > flat[1],
            "a ridge is exposed: {} against {}",
            hump[1],
            flat[1]
        );
    }

    #[test]
    fn slopes_toward_the_sun_are_exposed_and_the_other_way_shaded() {
        // A ramp rising to the north (z falls): its face looks south, at the sun.
        let south_facing = texels_of(|_, z| 0.5 * (SIDE - z) as f32 * 0.4, |_, _| false);
        let north_facing = texels_of(|_, z| 0.5 * z as f32 * 0.4, |_, _| false);
        let (s, n) = (at(&south_facing, 16, 16)[1], at(&north_facing, 16, 16)[1]);
        assert!(s > 150 && n < 90, "south {s}, north {n}");
        let flat = texels_of(|_, _| 3.0, |_, _| false);
        assert!(
            (i32::from(at(&flat, 16, 16)[1]) - 128).abs() <= 3,
            "{}",
            at(&flat, 16, 16)[1]
        );
    }

    #[test]
    fn a_map_without_water_is_not_all_moist() {
        let t = texels_of(|_, _| 3.0, |_, _| false);
        assert!(t.iter().all(|p| p[0] < 100), "{:?}", at(&t, 5, 5));
    }

    #[test]
    fn canopy_fills_the_blue_byte_and_spreads_to_the_next_tile() {
        let mut t = vec![[0u8; 4]; SIDE * SIDE];
        let mut trees = vec![0u8; SIDE * SIDE];
        for z in 14..18 {
            for x in 14..18 {
                trees[z * SIDE + x] = 8;
            }
        }
        set_canopy(&mut t, &trees, SIDE);
        assert_eq!(at(&t, 15, 15)[2], !DITCH, "the middle of a stand");
        assert!(
            at(&t, 19, 15)[2] > 0 && at(&t, 19, 15)[2] < 255,
            "a crown overhangs: {}",
            at(&t, 19, 15)[2]
        );
        assert_eq!(at(&t, 2, 2)[2], 0);
        // The other channels are left as they were.
        assert_eq!(at(&t, 15, 15)[0], 0);
        // A canopy of the wrong size is ignored.
        let mut u = vec![[1u8; 4]; SIDE * SIDE];
        set_canopy(&mut u, &trees[..10], SIDE);
        assert!(u.iter().all(|p| *p == [1; 4]));
    }
}
