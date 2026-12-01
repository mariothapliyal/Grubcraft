//! The colour grade as a lookup table (docs/30-cinematic-lighting.md, "Air,
//! light and colour"). After the film curve the composite does the same
//! little sum on every pixel: split toning (cool shade, warm light), saturation
//! and contrast round mid grey. It depends on the colour alone, so High and
//! Ultra work it out once per look here, as a 32 x 32 x 32 table, and the
//! composite reads it with two filtered taps instead of the sum.
//!
//! The table is indexed by the curve's output in display encoding (gamma 2.2:
//! the grade's dark end gets the table's finest steps, as the eye wants) and
//! holds the graded display colour. It is laid out as a strip of 32 slices
//! of 32 x 32 (x = red + 32 * blue, y = green): 1024 x 32 texels of RGBA8,
//! 128 KB. The shader blends the two slices a blue falls between by hand, and
//! [`sample`] does the same sum on the CPU, which is what the tests check the
//! table against (an identity grade must give the plain curve back).

use crate::look::Look;

/// Nodes along each axis of the table.
pub const SIZE: usize = 32;
/// The strip's width in texels (the slices side by side).
pub const WIDTH: usize = SIZE * SIZE;
/// Bytes in the table (RGBA8).
pub const BYTES: usize = WIDTH * SIZE * 4;

/// What the table is made from: the numbers of a [`Look`]'s grade that act on
/// a colour alone (the vignette and the grain are per pixel, so they stay in
/// the shader).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradeKey {
    pub contrast: f32,
    pub saturation: f32,
    pub shadow_tint: [f32; 3],
    pub light_tint: [f32; 3],
}

impl GradeKey {
    pub fn of(look: &Look) -> GradeKey {
        GradeKey {
            contrast: look.contrast,
            saturation: look.saturation,
            shadow_tint: look.shadow_tint,
            light_tint: look.light_tint,
        }
    }

    /// The grade that changes nothing.
    #[cfg(test)]
    pub fn identity() -> GradeKey {
        GradeKey {
            contrast: 1.0,
            saturation: 1.0,
            shadow_tint: [1.0; 3],
            light_tint: [1.0; 3],
        }
    }
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What the composite does after the curve to a colour `t` (linear, 0 to 1),
/// as display values: the sum the table stands for (split toning in linear
/// light, then the display encoding, saturation and contrast).
pub fn grade_linear(key: &GradeKey, t: [f32; 3]) -> [f32; 3] {
    let k = smoothstep(0.05, 0.7, luma(t));
    let tinted: [f32; 3] = std::array::from_fn(|i| {
        t[i] * (key.shadow_tint[i] + (key.light_tint[i] - key.shadow_tint[i]) * k)
    });
    // Saturation is worked in display values, where a channel's low end is
    // not a cliff (in linear light the encoding is infinitely steep at zero,
    // and a table of 32 steps cannot follow a saturated colour there).
    let d = tinted.map(|v| v.max(0.0).powf(1.0 / 2.2));
    let grey = luma(d);
    d.map(|v| {
        let v = (grey + (v - grey) * key.saturation).max(0.0);
        ((v - 0.45) * key.contrast + 0.45).clamp(0.0, 1.0)
    })
}

/// The table: for each node, the grade of the colour whose display encoding
/// is the node's coordinates.
pub fn build(key: &GradeKey) -> Vec<u8> {
    let mut out = vec![0u8; BYTES];
    let step = 1.0 / (SIZE - 1) as f32;
    for b in 0..SIZE {
        for g in 0..SIZE {
            for r in 0..SIZE {
                let u = [r as f32 * step, g as f32 * step, b as f32 * step];
                let t = u.map(|v| v.powf(2.2));
                let p = grade_linear(key, t);
                let at = ((g * WIDTH) + b * SIZE + r) * 4;
                for c in 0..3 {
                    out[at + c] = (p[c] * 255.0 + 0.5) as u8;
                }
                out[at + 3] = 255;
            }
        }
    }
    out
}

/// The table read at the display colour `u` as the shader reads it: a
/// bilinear tap on each of the two slices `u`'s blue lies between, blended
/// by its fraction.
pub fn sample(lut: &[u8], u: [f32; 3]) -> [f32; 3] {
    let max = (SIZE - 1) as f32;
    let u = u.map(|v| v.clamp(0.0, 1.0));
    let texel = |x: usize, y: usize| -> [f32; 3] {
        let at = (y * WIDTH + x) * 4;
        [
            f32::from(lut[at]) / 255.0,
            f32::from(lut[at + 1]) / 255.0,
            f32::from(lut[at + 2]) / 255.0,
        ]
    };
    // Bilinear inside one slice (never across two: the taps stay inside it).
    let slice = |s: usize| -> [f32; 3] {
        let (fx, fy) = (u[0] * max, u[1] * max);
        let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(SIZE - 1), (y0 + 1).min(SIZE - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let at = |x: usize, y: usize| texel(s * SIZE + x, y);
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * tx;
            let bottom = c[i] + (d[i] - c[i]) * tx;
            top + (bottom - top) * ty
        })
    };
    let fz = u[2] * max;
    let s0 = fz.floor() as usize;
    let s1 = (s0 + 1).min(SIZE - 1);
    let t = fz - s0 as f32;
    let (a, b) = (slice(s0), slice(s1));
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{LookPreset, film};

    /// The plain shader path after the curve, in display values.
    fn plain(key: &GradeKey, t: [f32; 3]) -> [f32; 3] {
        grade_linear(key, t)
    }

    fn worst(a: [f32; 3], b: [f32; 3]) -> f32 {
        (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn the_table_is_128_kilobytes() {
        assert_eq!(BYTES, 128 * 1024);
        assert_eq!(build(&GradeKey::identity()).len(), BYTES);
    }

    /// An identity grade through the table gives the plain curve back, to
    /// within the table's own byte steps: no colour is moved by the lookup.
    #[test]
    fn an_identity_grade_through_the_table_is_the_plain_curve() {
        let key = GradeKey::identity();
        let lut = build(&key);
        let mut seed = 12345u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        let mut most = 0.0f32;
        for _ in 0..2000 {
            // A random HDR colour, curved as the shader curves it.
            let c = [rnd() * 3.0, rnd() * 3.0, rnd() * 3.0];
            let t = c.map(film);
            let u = t.map(|v| v.powf(1.0 / 2.2));
            let looked = sample(&lut, u);
            // With nothing to grade the plain path is the curve's own
            // display encoding.
            let want = plain(&key, t);
            for i in 0..3 {
                assert!((want[i] - u[i]).abs() < 1e-4, "{want:?} {u:?}");
            }
            most = most.max(worst(looked, want));
        }
        // Two byte steps: 8-bit nodes, then a linear blend of them.
        assert!(most < 2.0 / 255.0, "worst {most}");
    }

    #[test]
    fn the_six_looks_through_the_table_match_the_plain_grade() {
        for preset in LookPreset::ALL {
            let look = preset.look();
            let key = GradeKey::of(&look);
            let lut = build(&key);
            let mut most = 0.0f32;
            for r in 0..12 {
                for g in 0..12 {
                    for b in 0..12 {
                        let u = [r as f32 / 11.0, g as f32 / 11.0, b as f32 / 11.0];
                        let t = u.map(|v| v.powf(2.2));
                        let w = worst(sample(&lut, u), plain(&key, t));
                        most = most.max(w);
                    }
                }
            }
            // The tint's ramp and the contrast bend between nodes: about two
            // steps of 255 at the very worst, none of it a visible band.
            assert!(most < 3.0 / 255.0, "{}: worst {most}", preset.name());
        }
    }

    #[test]
    fn the_table_keeps_black_and_white_where_the_grade_puts_them() {
        let key = GradeKey::of(&LookPreset::default().look());
        let lut = build(&key);
        let black = sample(&lut, [0.0; 3]);
        let white = sample(&lut, [1.0; 3]);
        assert!(black.iter().all(|&v| v < 0.2), "{black:?}");
        assert!(white.iter().all(|&v| v > 0.75), "{white:?}");
        // Greys stay grey-ish and brighten with the input.
        let mut last = -1.0;
        for i in 0..=10 {
            let v = i as f32 / 10.0;
            let p = sample(&lut, [v; 3]);
            assert!(luma(p) >= last - 1e-3);
            last = luma(p);
        }
    }
}
