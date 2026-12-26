//! Standards, edges and marks drawn over the regiments, and where the
//! fallen lie.

use gc_render::BoxInstance;
use glam::Vec2;

use crate::art::Art;
use crate::puppets::Puppets;
use crate::{PLATE_HEIGHT, aftermath, props};

/// How far a general's colour is lightened towards white.
const GENERAL_LIGHT: f32 = 0.35;

/// The colour a general is drawn in: his side's, lightened, with his own
/// tone.
pub(super) fn general_colour([r, g, b]: [u8; 3], tone: u8) -> [u8; 4] {
    let light = |c: u8| (f32::from(c) + (255.0 - f32::from(c)) * GENERAL_LIGHT) as u8;
    [light(r), light(g), light(b), tone]
}

/// Control group `n`'s name, as the HUD shows it: key 0 is group 10.
pub(super) fn army_label(n: usize) -> usize {
    (n + 9) % 10 + 1
}

/// The middle of a flag of size `flag` flying from a pole at `pos`, to the
/// right of `facing`.
pub(super) fn mid_of(pos: Vec2, facing: Vec2, flag: [f32; 3]) -> Vec2 {
    pos + Vec2::new(facing.y, -facing.x) * (flag[0] / 2.0)
}

/// A standard at `pos`: a pole, and a flag of `color` flying from its
/// top to the right of `facing`; or `stand`'s model (with the art and the
/// ground's height there) in their place, its cloth where the flag flies.
/// Gives the flag's middle and how high its foot is lifted, to mark it.
pub(super) fn push_standard(
    instances: &mut Vec<BoxInstance>,
    stand: Option<(&mut Art, usize, f32, f32)>,
    pos: Vec2,
    facing: Vec2,
    pole: [f32; 3],
    flag: [f32; 3],
    color: [u8; 3],
) -> (Vec2, f32) {
    let mid = mid_of(pos, facing, flag);
    let lift = pole[1] - flag[1];
    if let Some((art, model, ground, lift)) = stand {
        let prop = props::Prop {
            facing,
            scale: pole[1] / props::STANDARD_POLE,
            color,
            lift,
            ..props::Prop::at(pos)
        };
        if props::put(art, model, prop, ground) {
            return (mid, pole[1] - flag[1]);
        }
    }
    instances.push(BoxInstance {
        pos: pos.to_array(),
        facing: facing.to_array(),
        size: pole,
        color: [60, 48, 36, 0],
        lift: 0.0,
    });
    instances.push(BoxInstance {
        pos: mid.to_array(),
        facing: facing.to_array(),
        size: flag,
        color: [color[0], color[1], color[2], 0],
        lift,
    });
    (mid, lift)
}

/// A high-contrast edge on a flag of size `flag` at `mid` and `lift`: a
/// white strip and an ink strip above it and below it.
pub(super) fn push_edges(
    instances: &mut Vec<BoxInstance>,
    mid: Vec2,
    facing: Vec2,
    flag: [f32; 3],
    lift: f32,
) {
    let strip = flag[1] * 0.12;
    let white = [245, 245, 240, 0];
    let ink = [20, 14, 8, 0];
    for (color, at) in [
        (white, lift + flag[1]),
        (ink, lift + flag[1] + strip),
        (white, lift - strip),
        (ink, lift - 2.0 * strip),
    ] {
        instances.push(BoxInstance {
            pos: mid.to_array(),
            facing: facing.to_array(),
            size: [flag[0], strip, flag[2] * 1.1],
            color,
            lift: at,
        });
    }
}

/// Where the bodies of the fallen lie on the field for a crow to stand on,
/// each where it comes to rest (a man still falling or thrown counts where
/// he will lie), leaving out those sinking to make room for newer dead.
pub(super) fn lying_bodies(puppets: &Puppets) -> impl Iterator<Item = Vec2> + '_ {
    (puppets.corpses())
        .filter(|c| c.sink == 0.0 && !c.yielded)
        .map(|c| aftermath::body_at(c.rest, c.rest_facing))
}

/// The mark round a chosen regiment of `size` (width, depth): a bracket at
/// each corner and a line along the front, on the ground.
pub(super) fn regiment_mark(
    pos: Vec2,
    facing: Vec2,
    size: Vec2,
    color: [u8; 4],
    lift: f32,
    out: &mut Vec<BoxInstance>,
) {
    const THICK: f32 = 0.14;
    let side = Vec2::new(-facing.y, facing.x);
    let half = size / 2.0;
    let arm = (size * 0.3).min(Vec2::splat(1.2));
    let mut piece = |x: f32, z: f32, w: f32, d: f32| {
        out.push(BoxInstance {
            pos: (pos + side * x + facing * z).to_array(),
            facing: facing.to_array(),
            size: [w, PLATE_HEIGHT, d],
            color,
            lift,
        });
    };
    for x in [-1.0, 1.0] {
        for z in [-1.0, 1.0] {
            // The front is one whole line, so only the back has arms across.
            if z < 0.0 {
                piece(x * (half.x - arm.x / 2.0), z * half.y, arm.x, THICK);
            }
            let along = half.y - arm.y / 2.0;
            piece(x * (half.x - THICK / 2.0), z * along, THICK, arm.y);
        }
    }
    piece(0.0, half.y, size.x, THICK);
}
