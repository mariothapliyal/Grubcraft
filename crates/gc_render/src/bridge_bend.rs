//! A bridge's pieces bent along their bridge. The bridge kits are straight
//! pieces a tile long; a bridge curves and arches, and pieces only turned and
//! tipped to it would leave a wedge open at every joint. So each piece
//! carries a [`Bend`], the stretch of the bridge it lies along, and the
//! skinning shader lays every vertex on it: neighbours meet edge to edge, at
//! one direction and one slope, however the bridge winds and climbs. Posed
//! once in `cs_skin`, a bent piece is the same to every pass after it (the
//! camera, the sun's map, the Ultra looks).
//!
//! The bend rides in the instance's pose layers, which a still model has no
//! use for: marked additive, the pose of a model without a skeleton skips
//! them ([`LAYER_ADDITIVE`]).

use crate::soldiers::{LAYER_ADDITIVE, PoseLayer, SoldierInstance};

/// [`PoseLayer::flags`]: the layers hold a [`Bend`].
const BENT: u8 = 2;

/// The stretch of its bridge a piece is laid along. The instance stands at
/// the middle of the stretch's chord and faces along it; the piece's own z
/// from -0.5 to 0.5 is the stretch from its start to its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    /// How far to the bridge's left (the model's +x) the piece's middle is
    /// from the bridge's middle line, in tiles.
    pub aside: f32,
    /// The chord's length, in tiles.
    pub long: f32,
    /// The height of the piece's floor (its y of 0) over the instance's feet
    /// at the stretch's start and end, in tiles.
    pub high: [f32; 2],
    /// How much wider than its model the piece is.
    pub wide: f32,
    /// How much further than its model's the part below the floor reaches
    /// down (a pier to the river's bed).
    pub deep: f32,
    /// Which way the bridge runs at the start and end, as tiles left for
    /// each tile along the chord.
    pub turn: [f32; 2],
    /// How it climbs there, as tiles up for each tile along the chord.
    pub climb: [f32; 2],
}

/// Straight, level and as modelled, a tile long.
impl Default for Bend {
    fn default() -> Bend {
        Bend {
            aside: 0.0,
            long: 1.0,
            high: [0.0; 2],
            wide: 1.0,
            deep: 1.0,
            turn: [0.0; 2],
            climb: [0.0; 2],
        }
    }
}

impl Bend {
    /// Lay `figure`'s model along this stretch. Only for a model without a
    /// skeleton, drawn moving (what is kept at rest is not posed again).
    pub fn put(&self, figure: &mut SoldierInstance) {
        let pair = |a: f32, b: f32| [a, b].map(|v| (v * 2048.0).round() as i16 as u16);
        let small = |[a, b]: [f32; 2]| {
            let [a, b] = [a, b].map(|v| (v * 1024.0).round().clamp(-2047.0, 2047.0) as i32 as u32);
            let bits = (a & 0xfff | (b & 0xfff) << 12).to_le_bytes();
            [bits[0], bits[1], bits[2]]
        };
        let layer = |frames, [blend, weight, mask]: [u8; 3]| PoseLayer {
            frames,
            blend,
            weight,
            mask,
            flags: LAYER_ADDITIVE | BENT,
        };
        figure.layers = [
            layer(pair(self.aside, self.long), small(self.turn)),
            layer(pair(self.high[0], self.high[1]), small(self.climb)),
            layer(pair(self.wide, self.deep), [0; 3]),
        ];
        // Its size is in the bend. Without one of its own it casts no
        // contact patch, which would lie on the water under the deck.
        figure.scale = 0.0;
    }
}

/// The line of `cs_skin` a bent piece leaves it at.
const PLACED: &str =
    "    let world = placed(posed, pos, facing, tip, ground_at(pos) + lift, scale);\n";
const BRANCH: &str =
    "    if bridge_bent(i) {\n        skin_bridge(n, i, sv, posed, m);\n        return;\n    }\n";

/// The world shader's text `body` with the bending of bridges in it. Spliced
/// in, as the weather is, so the world shader's own file stays as it is.
pub(crate) fn apply(body: &str) -> Result<String, String> {
    let body = body.replace("\r\n", "\n");
    match body.matches(PLACED).count() {
        1 => {}
        n => return Err(format!("world.wgsl has {n} of `{}`", PLACED.trim())),
    }
    let mut out = body.replace(PLACED, &format!("{BRANCH}{PLACED}"));
    out.push('\n');
    out.push_str(
        &crate::real::text("bridge_bend.wgsl", include_str!("shaders/bridge_bend.wgsl"))
            .replace("\r\n", "\n"),
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bend_is_no_pose_and_keeps_its_sign() {
        let mut figure = SoldierInstance::default();
        Bend {
            aside: -2.5,
            turn: [-0.25, 0.5],
            ..Bend::default()
        }
        .put(&mut figure);
        assert!(figure.layers.iter().all(|l| l.flags == 3));
        let first = figure.layers[0];
        assert_eq!(first.frames[0] as i16, -5120);
        assert_eq!(first.frames[1], 2048);
        let bits = u32::from_le_bytes([first.blend, first.weight, first.mask, 0]);
        assert_eq!((bits << 20) as i32 >> 20, -256);
        assert_eq!((bits << 8) as i32 >> 20, 512);
    }

    #[test]
    fn it_goes_into_both_of_the_world_shaders_texts() {
        for high in [false, true] {
            assert!(crate::rock::world_source_for(high).contains("skin_bridge(n, i"));
        }
    }
}
