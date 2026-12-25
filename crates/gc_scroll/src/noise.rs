//! Smooth random numbers over the plane, for paper grain and brush hairs.

/// A number in 0..1 for a whole-number place.
pub(crate) fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (y as u32).wrapping_mul(0x85eb_ca77)
        ^ seed.wrapping_mul(0xc2b2_ae3d);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.0
}

/// Noise in 0..1, about one bump to a unit of `x` and `y`.
pub(crate) fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - fx), ease(y - fy));
    let at = |dx, dy| hash(ix.wrapping_add(dx), iy.wrapping_add(dy), seed);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * u;
    let foot = at(0, 1) + (at(1, 1) - at(0, 1)) * u;
    top + (foot - top) * v
}

/// Noise with detail at `octaves` sizes, each half the last, in 0..1.
pub(crate) fn fbm(x: f32, y: f32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut weight, mut whole, mut k) = (0.0, 0.5, 0.0, 1.0);
    for o in 0..octaves {
        sum += weight * noise(x * k, y * k, seed.wrapping_add(o * 101));
        whole += weight;
        weight *= 0.5;
        k *= 2.03;
    }
    sum / whole
}

pub(crate) fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Do `work` on every row of `pixels` (`across` of them to a row), a band of
/// rows to a thread.
pub(crate) fn by_rows<T: Send>(
    pixels: &mut [T],
    across: usize,
    work: impl Fn(usize, &mut [T]) + Sync,
) {
    let rows = pixels.len() / across.max(1);
    // (Two at the most: the match may still be playing under the scroll.)
    let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 2));
    let band = rows.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (k, rows) in pixels.chunks_mut(band * across.max(1)).enumerate() {
            let work = &work;
            s.spawn(move || {
                for (j, row) in rows.chunks_exact_mut(across.max(1)).enumerate() {
                    work(k * band + j, row);
                }
            });
        }
    });
}
