//! How wide a gate's doorway is, measured as the game's own clearance check
//! does (`gc_game::clearance`, docs/40-real-play-checks.md), on triangles
//! not yet baked.

use glam::Vec3;

/// Room kept free each side of the widest body, in tiles.
pub const MARGIN: f32 = 0.1;
/// Line troops must pass this many abreast.
pub const COLUMN_FILES: f32 = 2.0;
/// Line troops are foot regiments of at least this many soldiers.
pub const LINE_MODELS: u16 = 9;
/// The height band a doorway must be open in, above its threshold: from the
/// ankles to the chest of a man.
const BAND: (f32, f32) = (0.1, 1.2);
/// A threshold lies below this height.
const FLOOR_BELOW: f32 = 0.6;

type Triangle = [Vec3; 3];

/// Where along `axis` a triangle stands between heights `lo` and `hi`.
fn blocked(t: &Triangle, axis: usize, lo: f32, hi: f32) -> Option<(f32, f32)> {
    let mut span: Option<(f32, f32)> = None;
    let mut add = |v: f32| span = Some(span.map_or((v, v), |(a, b)| (a.min(v), b.max(v))));
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        if (lo..=hi).contains(&a.y) {
            add(a[axis]);
        }
        for plane in [lo, hi] {
            if (a.y - plane) * (b.y - plane) < 0.0 {
                add(a[axis] + (plane - a.y) / (b.y - a.y) * (b[axis] - a[axis]));
            }
        }
    }
    span
}

/// The top of the threshold: the highest level face over the middle, below
/// [`FLOOR_BELOW`]; 0 if there is none.
fn floor(tris: &[Triangle]) -> f32 {
    tris.iter()
        .filter(|t| {
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            // Over the middle (x, z) = (0, 0), seen from above.
            let side = |a: Vec3, b: Vec3| a.x * b.z - a.z * b.x;
            let d = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
            let over = d.iter().all(|&e| e >= 0.0) || d.iter().all(|&e| e <= 0.0);
            n.y.abs() >= 0.9 * n.length() && over && n.y != 0.0
        })
        .map(|t| (t[0].y + t[1].y + t[2].y) / 3.0)
        .filter(|&y| y < FLOOR_BELOW)
        .fold(0.0, f32::max)
}

/// The widest free doorway across a gate's longer side, within `half` of its
/// middle.
pub fn doorway(tris: &[Triangle], half: f32) -> f32 {
    let far = (tris.iter().flatten()).fold(Vec3::ZERO, |m, v| m.max(v.abs()));
    let axis = if far.x >= far.z { 0 } else { 2 };
    let half = far[axis].min(half);
    let top = floor(tris);
    let mut blocks: Vec<(f32, f32)> = (tris.iter())
        .filter_map(|t| blocked(t, axis, top + BAND.0, top + BAND.1))
        .collect();
    blocks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut reach, mut widest) = (-half, 0.0f32);
    for (a, b) in blocks.into_iter().chain([(half, half)]) {
        widest = widest.max(a.min(half) - reach);
        reach = reach.max(b);
    }
    widest
}
