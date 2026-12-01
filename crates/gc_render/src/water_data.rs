//! What the water's looks need from the map and cannot work out per pixel,
//! baked once a tile at `set_terrain` (docs/31-surface-detail.md, "Water,
//! stage 1"). One RGBA8 texel a tile, in the shader's `water_data`:
//!
//! - r: how steeply the water's own level falls there (the white water of a
//!   highland river's falls), `FALL_SCALE` of a tile a tile per 255. It
//!   replaces a function that took 32 texture loads a water pixel;
//! - g, b: the current there, smoothed, as a vector along x and z
//!   (`FLOW_SCALE` tiles a second per half range, 128 for none);
//! - a: the distance to the nearest dry tile, in eighths of a tile.
//!
//! All of it is picture only. The current comes from the map's flow layer,
//! the byte `gc_sim::Flow` makes (the simulation moves troops by it; the
//! drawn water moves by the same numbers).

use crate::Terrain;

/// A water tile's fall that fills the red byte (see the module's note).
pub const FALL_SCALE: f32 = 0.5;
/// Tiles a second the fastest current runs: the green and blue bytes span
/// minus to plus this. The same as `gc_sim`'s `DRIFT_PERCENT` of 40.
pub const FLOW_SCALE: f32 = 0.4;
/// Tiles a second by `gc_sim::Flow`'s speed 0 to 3 (`DRIFT_PERCENT`).
const SPEEDS: [f32; 4] = [0.0, 0.10, 0.25, 0.40];
/// The shore distance the alpha byte holds, in tiles.
pub const SHORE_REACH: f32 = 32.0;

/// The current a `gc_sim::Flow` byte stands for, in tiles a second along x
/// and z: the way is one of eight, an eighth of a turn each from east (to
/// south, as the simulation's angles turn), the speed 0 to 3.
pub fn flow_vector(byte: u8) -> [f32; 2] {
    let speed = SPEEDS[usize::from((byte >> 3) & 3)];
    let angle = f32::from(byte & 7) * std::f32::consts::FRAC_PI_4;
    [angle.cos() * speed, angle.sin() * speed]
}

/// The bake for `t`: a texel a tile, `tiles` a side.
pub fn bake(t: &Terrain<'_>, tiles: u32) -> Vec<[u8; 4]> {
    let side = tiles as usize;
    let n = side * side;
    let spt = t.samples_per_tile as f32;
    let heights = |x: f32, z: f32| bilinear_height(t, x * spt, z * spt);
    let level = |i: usize| -> f32 {
        if t.water_levels.len() == n {
            t.water_levels[i]
        } else {
            t.water_level
        }
    };
    let at = |x: i64, z: i64| {
        (z.clamp(0, side as i64 - 1) as usize) * side + x.clamp(0, side as i64 - 1) as usize
    };
    // Each tile's water above the line, and whether the water covers it.
    let base: Vec<f32> = (0..n)
        .map(|i| (level(i) - t.water_level).max(0.0))
        .collect();
    let wet: Vec<bool> = (0..n)
        .map(|i| {
            let (x, z) = ((i % side) as f32 + 0.5, (i / side) as f32 + 0.5);
            level(i) > heights(x, z)
        })
        .collect();

    // The fall: how far the water's own level changes across a tile, along
    // each axis, between points a half tile either side (where it covers
    // the ground at both). This is the function the shader used to work out
    // for every pixel (`water_fall` in world.wgsl: the river map eased
    // between tile centres, a half tile either side), taken at the tile's
    // centre and at the middle of each of its four edges, whichever is
    // steepest: a step in the level between two tiles peaks on their edge, and
    // read at the centres alone it would come out half as high, and the
    // filtered texel would lose half of the white water.
    let level_at = |x: f32, z: f32| -> f32 {
        let (sx, sz) = (x - 0.5, z - 0.5);
        let (ix, iz) = (sx.floor(), sz.floor());
        let (fx, fz) = (sx - ix, sz - iz);
        let (ix, iz) = (ix as i64, iz as i64);
        let top = base[at(ix, iz)] * (1.0 - fx) + base[at(ix + 1, iz)] * fx;
        let bottom = base[at(ix, iz + 1)] * (1.0 - fx) + base[at(ix + 1, iz + 1)] * fx;
        top * (1.0 - fz) + bottom * fz
    };
    let fall_at = |x: f32, z: f32| -> f32 {
        let mut sum = 0.0;
        for (dx, dz) in [(0.5, 0.0), (0.0, 0.5)] {
            let (a, b) = (level_at(x + dx, z + dz), level_at(x - dx, z - dz));
            let covers = |level_over_line: f32, px: f32, pz: f32| {
                t.water_level + level_over_line > heights(px, pz)
            };
            if covers(a, x + dx, z + dz) && covers(b, x - dx, z - dz) {
                sum += (a - b).abs();
            }
        }
        sum
    };
    let fall: Vec<f32> = (0..n)
        .map(|i| {
            let (x, z) = ((i % side) as f32 + 0.5, (i / side) as f32 + 0.5);
            [(0.0, 0.0), (0.5, 0.0), (-0.5, 0.0), (0.0, 0.5), (0.0, -0.5)]
                .into_iter()
                .map(|(dx, dz)| fall_at(x + dx, z + dz))
                .fold(0.0, f32::max)
        })
        .collect();

    // The current: the flowing water tiles' vectors, blurred over a 5 by 5
    // window of the flowing tiles only, so a bend or a fork runs through
    // its middle and a still lake beside a river does not slow it. The
    // blurred way is kept, with the speed the window's tiles had on
    // average: eight ways blurred would otherwise make a river's current
    // slower at every bend.
    let flows: Vec<[f32; 2]> = (0..n)
        .map(|i| match t.flow.get(i) {
            Some(&b) if wet[i] => flow_vector(b),
            _ => [0.0; 2],
        })
        .collect();
    let smoothed: Vec<[f32; 2]> = (0..n)
        .map(|i| {
            let (x, z) = ((i % side) as i64, (i / side) as i64);
            let (mut sum, mut speed, mut weight) = ([0.0f32; 2], 0.0f32, 0.0f32);
            for dz in -2..=2i64 {
                for dx in -2..=2i64 {
                    let (px, pz) = (x + dx, z + dz);
                    if px < 0 || pz < 0 || px >= side as i64 || pz >= side as i64 {
                        continue;
                    }
                    let f = flows[(pz as usize) * side + px as usize];
                    let len = (f[0] * f[0] + f[1] * f[1]).sqrt();
                    if len == 0.0 {
                        continue;
                    }
                    let w = 1.0 / (1.0 + (dx * dx + dz * dz) as f32 * 0.5);
                    sum[0] += f[0] * w;
                    sum[1] += f[1] * w;
                    speed += len * w;
                    weight += w;
                }
            }
            let len = (sum[0] * sum[0] + sum[1] * sum[1]).sqrt();
            if weight == 0.0 || len < 1e-4 {
                return flows[i];
            }
            let speed = speed / weight;
            [sum[0] / len * speed, sum[1] / len * speed]
        })
        .collect();

    // The distance to the nearest dry tile, in tiles (see `chamfer`).
    let far = u32::MAX / 2;
    let dry: Vec<bool> = wet.iter().map(|&w| !w).collect();
    let dist = chamfer(&dry, side);

    (0..n)
        .map(|i| {
            let byte = |v: f32| (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            let tiles_away = if dist[i] >= far {
                SHORE_REACH
            } else {
                dist[i] as f32 / 3.0
            };
            [
                byte(fall[i] / FALL_SCALE),
                byte(0.5 + 0.5 * (smoothed[i][0] / FLOW_SCALE).clamp(-1.0, 1.0)),
                byte(0.5 + 0.5 * (smoothed[i][1] / FLOW_SCALE).clamp(-1.0, 1.0)),
                byte(tiles_away / SHORE_REACH),
            ]
        })
        .collect()
}

/// The distance from each tile of a `side` by `side` map to the nearest
/// `source` tile, a two-pass chamfer (3 for a step, 4 for a diagonal, so a
/// third of a tile per unit); `u32::MAX / 2` where there is none.
pub(crate) fn chamfer(source: &[bool], side: usize) -> Vec<u32> {
    let far = u32::MAX / 2;
    let mut dist: Vec<u32> = source.iter().map(|&s| if s { 0 } else { far }).collect();
    for z in 0..side {
        for x in 0..side {
            let i = z * side + x;
            let mut d = dist[i];
            if x > 0 {
                d = d.min(dist[i - 1].saturating_add(3));
            }
            if z > 0 {
                d = d.min(dist[i - side].saturating_add(3));
                if x > 0 {
                    d = d.min(dist[i - side - 1].saturating_add(4));
                }
                if x + 1 < side {
                    d = d.min(dist[i - side + 1].saturating_add(4));
                }
            }
            dist[i] = d;
        }
    }
    for z in (0..side).rev() {
        for x in (0..side).rev() {
            let i = z * side + x;
            let mut d = dist[i];
            if x + 1 < side {
                d = d.min(dist[i + 1].saturating_add(3));
            }
            if z + 1 < side {
                d = d.min(dist[i + side].saturating_add(3));
                if x + 1 < side {
                    d = d.min(dist[i + side + 1].saturating_add(4));
                }
                if x > 0 {
                    d = d.min(dist[i + side - 1].saturating_add(4));
                }
            }
            dist[i] = d;
        }
    }
    dist
}

/// Which tiles the water covers (its level over the ground at the tile's
/// centre), row by row, `tiles` a side.
pub(crate) fn wet_tiles(t: &Terrain<'_>, tiles: u32) -> Vec<bool> {
    let side = tiles as usize;
    let spt = t.samples_per_tile as f32;
    (0..side * side)
        .map(|i| {
            let level = if t.water_levels.len() == side * side {
                t.water_levels[i]
            } else {
                t.water_level
            };
            let (x, z) = ((i % side) as f32 + 0.5, (i / side) as f32 + 0.5);
            level > bilinear_height(t, x * spt, z * spt)
        })
        .collect()
}

/// The ground's height at sample coordinates `(sx, sz)`, in tiles, as the
/// shader's `height_at` finds it.
pub(crate) fn bilinear_height(t: &Terrain<'_>, sx: f32, sz: f32) -> f32 {
    let size = i64::from(t.size);
    let sample = |x: i64, z: i64| {
        let (x, z) = (x.clamp(0, size - 1), z.clamp(0, size - 1));
        f32::from(t.heights[(z * size + x) as usize]) * (t.max_height / 65535.0)
    };
    let (ix, iz) = (sx.floor(), sz.floor());
    let (fx, fz) = (sx - ix, sz - iz);
    let (ix, iz) = (ix as i64, iz as i64);
    let top = sample(ix, iz) * (1.0 - fx) + sample(ix + 1, iz) * fx;
    let bottom = sample(ix, iz + 1) * (1.0 - fx) + sample(ix + 1, iz + 1) * fx;
    top * (1.0 - fz) + bottom * fz
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILES: u32 = 24;
    const SPT: u32 = 2;

    /// A flat map with a river along x (rows `z0..z1` below the line, tiles)
    /// at `flow`, and a lake level on the tiles `levels` says.
    fn river(
        flow: u8,
        lake_level: impl Fn(usize, usize) -> Option<f32>,
    ) -> (Vec<u16>, Vec<f32>, Vec<u8>) {
        let size = (TILES * SPT + 1) as usize;
        let max_height = 10.0;
        let mut heights = vec![(5.0 / max_height * 65535.0) as u16; size * size];
        let mut levels = vec![2.0; (TILES * TILES) as usize];
        let mut flows = vec![0u8; (TILES * TILES) as usize];
        for z in 0..TILES as usize {
            for x in 0..TILES as usize {
                let in_river = (10..14).contains(&z);
                if in_river {
                    flows[z * TILES as usize + x] = flow;
                    for sz in 0..=SPT as usize {
                        for sx in 0..=SPT as usize {
                            let (hx, hz) = (x * SPT as usize + sx, z * SPT as usize + sz);
                            heights[hz * size + hx] = (1.0 / max_height * 65535.0) as u16;
                        }
                    }
                }
                if let Some(l) = lake_level(x, z) {
                    levels[z * TILES as usize + x] = l;
                }
            }
        }
        (heights, levels, flows)
    }

    fn bake_of(heights: &[u16], levels: &[f32], flow: &[u8]) -> Vec<[u8; 4]> {
        let t = Terrain {
            size: TILES * SPT + 1,
            samples_per_tile: SPT,
            max_height: 10.0,
            water_level: 2.0,
            water_levels: levels,
            heights,
            cliff: &[],
            tint: &[],
            tint_side: 0,
            look: &[],
            flow,
        };
        bake(&t, TILES)
    }

    fn decode(texel: [u8; 4]) -> ([f32; 2], f32) {
        let v = |b: u8| (f32::from(b) / 255.0 * 2.0 - 1.0) * FLOW_SCALE;
        (
            [v(texel[1]), v(texel[2])],
            f32::from(texel[3]) / 255.0 * SHORE_REACH,
        )
    }

    #[test]
    fn flow_bytes_decode_like_the_simulations() {
        // East, slow: byte (1 << 3) | 0.
        let [x, z] = flow_vector(1 << 3);
        assert!((x - 0.10).abs() < 1e-6 && z.abs() < 1e-6);
        // South (two eighths), fast: down the map's z.
        let [x, z] = flow_vector((3 << 3) | 2);
        assert!(x.abs() < 1e-5 && (z - 0.40).abs() < 1e-6);
        assert_eq!(flow_vector(0), [0.0, 0.0]);
    }

    #[test]
    fn a_river_keeps_its_way_and_its_speed_through_the_blur() {
        // West (four eighths), steady.
        let (heights, levels, flows) = river((2 << 3) | 4, |_, _| None);
        let texels = bake_of(&heights, &levels, &flows);
        for x in [3usize, 12, 20] {
            let (v, _) = decode(texels[11 * TILES as usize + x]);
            assert!((v[0] + 0.25).abs() < 0.01, "{v:?} at {x}");
            assert!(v[1].abs() < 0.01, "{v:?} at {x}");
        }
        // Dry ground far from the river has none.
        let (v, _) = decode(texels[2 * TILES as usize + 5]);
        assert!(v[0].abs() < 0.005 && v[1].abs() < 0.005, "{v:?}");
    }

    #[test]
    fn water_that_does_not_flow_has_no_current() {
        let (heights, levels, flows) = river(0, |_, _| None);
        let texels = bake_of(&heights, &levels, &flows);
        let (v, _) = decode(texels[11 * TILES as usize + 12]);
        assert!(v[0].abs() < 0.005 && v[1].abs() < 0.005, "{v:?}");
    }

    #[test]
    fn distance_to_the_shore_grows_into_the_water() {
        let (heights, levels, flows) = river(0, |_, _| None);
        let texels = bake_of(&heights, &levels, &flows);
        let row = |z: usize| decode(texels[z * TILES as usize + 12]).1;
        assert_eq!(row(9), 0.0);
        assert!(row(10) > 0.9 && row(10) < 1.1, "{}", row(10));
        assert!(row(11) > 1.9 && row(11) < 2.1, "{}", row(11));
        assert!(row(12) > 1.9 && row(12) < 2.1, "{}", row(12));
    }

    #[test]
    fn the_falls_are_where_the_water_steps_down() {
        // The river's own level is 2.6 above x = 12 and the line (2.0)
        // below it.
        let (heights, levels, flows) =
            river(0, |x, z| ((10..14).contains(&z) && x < 12).then_some(2.6));
        let texels = bake_of(&heights, &levels, &flows);
        let fall = |x: usize| f32::from(texels[11 * TILES as usize + x][0]) / 255.0 * FALL_SCALE;
        // The whole step (0.6, which fills the byte at FALL_SCALE), as the
        // shader's own per-pixel function found it on the tiles' edge, not
        // half of it.
        assert!(fall(11) > 0.49, "{}", fall(11));
        assert!(fall(12) > 0.49, "{}", fall(12));
        assert!(fall(4) < 0.01 && fall(20) < 0.01);
        // A step on dry ground (the bank, no water over it) is not a fall.
        let (heights, levels, flows) = river(0, |x, z| (z < 6 && x < 12).then_some(2.6));
        let texels = bake_of(&heights, &levels, &flows);
        assert!(texels.iter().all(|t| t[0] == 0));
    }
}
