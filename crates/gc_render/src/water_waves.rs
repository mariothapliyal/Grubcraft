//! The picture of waves the water's surface is made of (`shaders/water.wgsl`):
//! a square that repeats, made once when the renderer first draws that water.
//!
//! RGBA8, with its smaller copies: red and green the slope along x and y (a
//! half is flat, `SLOPE_FULL` of them the largest), blue the height, alpha a
//! lace of foam. The waves run mostly along +x.

/// Texels a side.
pub(crate) const SIDE: usize = 512;
/// Its copies, down to 4 texels.
pub(crate) const MIPS: u32 = 8;
/// The slope a full red or green stands for, in standard deviations.
const SLOPE_FULL: f32 = 3.2;

/// A small generator, so the picture is the same on every machine.
struct Dice(u32);

impl Dice {
    /// 0 to 1.
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// The waves' heights: about a hundred trains of waves that each fit the
/// square a whole number of times, longer ones higher, with the crests drawn
/// up sharp and the troughs left wide, as water's are.
fn heights() -> Vec<f32> {
    let mut dice = Dice(0x9e37_79b9);
    let wave: Vec<f32> = (0..SIDE)
        .map(|i| (i as f32 / SIDE as f32 * std::f32::consts::TAU).cos())
        .collect();
    let mut h = vec![0.0f32; SIDE * SIDE];
    for i in 0..110 {
        // From 3 waves across the square to 48, evenly by octave.
        let k = 3.0 * 16f32.powf((i as f32 + dice.roll()) / 110.0);
        // Mostly down the wind, some well across it.
        let turn = (dice.roll() + dice.roll() - 1.0) * 1.5;
        let (kx, ky) = ((k * turn.cos()).round(), (k * turn.sin()).round());
        let len = kx.hypot(ky);
        if len < 2.0 {
            continue;
        }
        let high = len.powf(-1.25);
        let (kx, ky) = (
            kx.rem_euclid(SIDE as f32) as usize,
            ky.rem_euclid(SIDE as f32) as usize,
        );
        let start = (dice.roll() * SIDE as f32) as usize;
        for (y, row) in h.chunks_exact_mut(SIDE).enumerate() {
            let mut at = (start + ky * y) % SIDE;
            for v in row {
                *v += high * wave[at];
                at = (at + kx) % SIDE;
            }
        }
    }
    let spread = deviation(&h);
    for v in &mut h {
        *v = (0.55 * *v / spread).exp();
    }
    h
}

fn deviation(v: &[f32]) -> f32 {
    let n = v.len() as f32;
    let mean = v.iter().sum::<f32>() / n;
    (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / n)
        .sqrt()
        .max(1e-6)
}

/// Foam's lace: the walls between bubbles, large ones broken by small ones,
/// thick in some places and gone in others. 0 to 1.
fn lace() -> Vec<f32> {
    let mut dice = Dice(0x2545_f491);
    let mut out = vec![0.0f32; SIDE * SIDE];
    for (cells, share, wall) in [
        (9usize, 0.5f32, 0.30f32),
        (23, 0.32, 0.36),
        (47, 0.18, 0.42),
    ] {
        let seeds: Vec<[f32; 2]> = (0..cells * cells)
            .map(|_| [dice.roll(), dice.roll()])
            .collect();
        for (i, v) in out.iter_mut().enumerate() {
            let p = [i % SIDE, i / SIDE].map(|c| (c as f32 + 0.5) / SIDE as f32 * cells as f32);
            let cell = p.map(|c| c as i32);
            let (mut near, mut next) = (f32::MAX, f32::MAX);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (cx, cy) = (cell[0] + dx, cell[1] + dy);
                    let n = cells as i32;
                    let s = seeds[(cy.rem_euclid(n) * n + cx.rem_euclid(n)) as usize];
                    let d = (cx as f32 + s[0] - p[0]).hypot(cy as f32 + s[1] - p[1]);
                    if d < near {
                        (near, next) = (d, near);
                    } else if d < next {
                        next = d;
                    }
                }
            }
            *v += share * (1.0 - ((next - near) / wall).min(1.0));
        }
    }
    out
}

/// Every copy's texels, the largest first.
pub(crate) fn copies() -> Vec<Vec<[u8; 4]>> {
    let h = heights();
    let foam = lace();
    let at = |x: usize, y: usize| h[(y % SIDE) * SIDE + x % SIDE];
    let slopes: Vec<[f32; 2]> = (0..SIDE * SIDE)
        .map(|i| {
            let (x, y) = (i % SIDE, i / SIDE);
            [
                at(x + 1, y) - at(x + SIDE - 1, y),
                at(x, y + 1) - at(x, y + SIDE - 1),
            ]
        })
        .collect();
    let steep: Vec<f32> = slopes.iter().map(|s| s[0]).collect();
    let steep = deviation(&steep) * SLOPE_FULL;
    let (low, high) = h
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let mut level: Vec<[f32; 4]> = (0..SIDE * SIDE)
        .map(|i| {
            let half = |v: f32| 0.5 + 0.5 * (v / steep).clamp(-1.0, 1.0);
            [
                half(slopes[i][0]),
                half(slopes[i][1]),
                // Most of the range for the common heights.
                ((h[i] - low) / (high - low)).powf(0.55),
                foam[i],
            ]
        })
        .collect();
    let mut out = Vec::new();
    let mut side = SIDE;
    for _ in 0..MIPS {
        out.push(
            level
                .iter()
                .map(|t| t.map(|v| (v * 255.0 + 0.5) as u8))
                .collect(),
        );
        let half = side / 2;
        level = (0..half * half)
            .map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                let four = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .map(|(dx, dy)| level[(y + dy) * side + x + dx]);
                std::array::from_fn(|c| four.iter().map(|t| t[c]).sum::<f32>() / 4.0)
            })
            .collect();
        side = half;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_waves_repeat_and_lie_level() {
        let all = copies();
        assert_eq!(all.len(), MIPS as usize);
        let top = &all[0];
        assert_eq!(top.len(), SIDE * SIDE);
        // Level on the whole, in every copy.
        for copy in &all {
            for c in 0..2 {
                let mean = copy.iter().map(|t| f32::from(t[c])).sum::<f32>() / copy.len() as f32;
                assert!((mean - 127.5).abs() < 3.0, "slope {c} leans: {mean}");
            }
        }
        // No seam: across the edge the height moves no more than inside.
        let step = |a: usize, b: usize| {
            (0..SIDE)
                .map(|y| (i32::from(top[y * SIDE + a][2]) - i32::from(top[y * SIDE + b][2])).abs())
                .max()
                .unwrap()
        };
        assert!(step(SIDE - 1, 0) <= 2 * step(100, 101).max(4));
    }
}
