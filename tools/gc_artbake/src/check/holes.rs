//! Holes in a mesh, found as a player would: textured models are drawn
//! without their back faces, so wherever the nearest surface seen from
//! outside is the back of one, the picture has a hole.

use glam::{Vec2, Vec3};

use super::{Findings, Level};

/// Pixels a side of the pictures looked for holes in.
const SIDE: usize = 320;
/// Turns about the vertical, and heights above the horizon (degrees), the
/// model is seen from. Never from below: nobody looks up from underground.
const TURNS: usize = 8;
const PITCHES: [f32; 3] = [5.0, 30.0, 60.0];
/// A back face this close behind a front one (against the picture's size) is
/// the inside of a thin sheet, not a hole.
const THIN: f32 = 2e-3;
/// The share of a model's pixels, in its worst picture, that may be holes at
/// each level, before it fails. Today's soldiers reach 1%, in the gaps of a
/// collar or a sleeve.
const MOST: [f32; 4] = [0.015, 0.02, 0.04, 0.08];
/// A share worth a word to the model's maker.
const SOME: f32 = 0.003;

/// The worst picture of a model.
#[derive(Default, Clone, Copy)]
pub struct Worst {
    /// Its share of pixels that are holes.
    pub share: f32,
    turn: f32,
    pitch: f32,
    /// A place in the biggest cluster of them.
    at: Vec3,
}

fn view(turn: f32, pitch: f32) -> [Vec3; 3] {
    let (s, c) = turn.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    let toward = Vec3::new(s * cp, sp, c * cp);
    let right = Vec3::new(c, 0.0, -s);
    [right, toward.cross(right), toward]
}

/// The picture of `tris` with the biggest share of holes.
pub fn worst(tris: &[[Vec3; 3]]) -> Worst {
    let (lo, hi) = (tris.iter().flatten()).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| {
        (lo.min(p), hi.max(p))
    });
    let (middle, half) = ((lo + hi) / 2.0, ((hi - lo).length() / 2.0).max(1e-6));
    let views: Vec<(f32, f32)> = (PITCHES.iter())
        .flat_map(|&p| (0..TURNS).map(move |k| (k as f32 * 360.0 / TURNS as f32, p)))
        .chain([(0.0, 90.0)])
        .collect();
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut all: Vec<Worst> = Vec::new();
    std::thread::scope(|s| {
        let threads: Vec<_> = (views.chunks(views.len().div_ceil(workers)))
            .map(|views| {
                s.spawn(move || {
                    (views.iter())
                        .map(|&(turn, pitch)| picture(tris, middle, half, turn, pitch))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for t in threads {
            all.extend(t.join().expect("a picture"));
        }
    });
    (all.into_iter())
        .max_by(|a, b| a.share.total_cmp(&b.share))
        .unwrap_or_default()
}

fn picture(tris: &[[Vec3; 3]], middle: Vec3, half: f32, turn: f32, pitch: f32) -> Worst {
    let axes = view(turn, pitch);
    let scale = SIDE as f32 / (2.0 * half);
    // The nearest front face and the nearest back face of each pixel.
    let mut near = vec![[f32::NEG_INFINITY; 2]; SIDE * SIDE];
    for t in tris {
        let p = t.map(|v| axes.map(|a| (v - middle).dot(a)));
        let flat = p.map(|[x, y, _]| Vec2::new(x + half, y + half) * scale);
        let area = (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]);
        if area.abs() < 1e-9 {
            continue;
        }
        let face = usize::from(area < 0.0);
        let lo = flat[0].min(flat[1]).min(flat[2]).max(Vec2::ZERO);
        let hi = flat[0].max(flat[1]).max(flat[2]);
        for y in lo.y as usize..(hi.y.ceil() as usize).min(SIDE) {
            for x in lo.x as usize..(hi.x.ceil() as usize).min(SIDE) {
                let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let w0 = (flat[2] - flat[1]).perp_dot(at - flat[1]) / area;
                let w1 = (flat[0] - flat[2]).perp_dot(at - flat[2]) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-5 || w1 < -1e-5 || w2 < -1e-5 {
                    continue;
                }
                let z = p[0][2] * w0 + p[1][2] * w1 + p[2][2] * w2;
                let d = &mut near[y * SIDE + x][face];
                *d = d.max(z);
            }
        }
    }
    let (mut seen, mut open) = (0usize, vec![false; SIDE * SIDE]);
    for (k, [front, back]) in near.iter().enumerate() {
        seen += usize::from(front.max(*back) > f32::NEG_INFINITY);
        open[k] = *back > front + THIN * 2.0 * half;
    }
    // Only holes a pixel wider than a crack: one whose neighbours are open
    // too. A closed model's edges leave lone pixels.
    let mut at = Vec::new();
    for y in 1..SIDE - 1 {
        for x in 1..SIDE - 1 {
            let k = y * SIDE + x;
            if open[k] && open[k - 1] && open[k + 1] && open[k - SIDE] && open[k + SIDE] {
                at.push(k);
            }
        }
    }
    let place = |k: usize| {
        let (x, y) = ((k % SIDE) as f32 + 0.5, (k / SIDE) as f32 + 0.5);
        middle + axes[0] * (x / scale - half) + axes[1] * (y / scale - half) + axes[2] * near[k][1]
    };
    // Where most of them are: the open pixel with the most others near it.
    let crowded = (at.iter().step_by(at.len() / 64 + 1)).max_by_key(|&&k| {
        let (x, y) = (k % SIDE, k / SIDE);
        at.iter()
            .filter(|&&o| (o % SIDE).abs_diff(x) < 8 && (o / SIDE).abs_diff(y) < 8)
            .count()
    });
    let count = open.iter().filter(|&&o| o).count();
    Worst {
        share: if at.is_empty() {
            0.0
        } else {
            count as f32 / seen.max(1) as f32
        },
        turn,
        pitch,
        at: crowded.map_or(Vec3::ZERO, |&k| place(k)),
    }
}

pub fn check(name: &str, n: usize, level: &Level, scale: f32, found: &mut Findings) {
    let w = worst(&level.triangles());
    if w.share <= SOME {
        return;
    }
    let at = w.at * scale;
    let words = format!(
        "{name}: {:.1}% of it is see-through (faces turned away or missing), worst from {:.0} \
         degrees round and {:.0} up, near x {:.2}, y {:.2}, z {:.2}",
        w.share * 100.0,
        w.turn,
        w.pitch,
        at.x,
        at.y,
        at.z
    );
    if w.share > MOST[n] {
        found.wrong(words);
    } else {
        found.note(words);
    }
}
