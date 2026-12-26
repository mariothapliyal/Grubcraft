//! Gates: their leaves, and how they swing.

use gc_render::BoxInstance;
use gc_sim::{StructureHandle, StructureView};
use glam::Vec2;

use crate::buildings::lines::draped;
use crate::buildings::{GATEHOUSE_DECK, WALL_HEIGHT, block, centre_of, ground_range};

/// A gate's jamb posts stand a little over its walls' height.
const POST_RISE: f32 = 0.3;

/// How thick the deck slab of a gatehouse drawn as boxes is, in tiles.
const DECK_THICK: f32 = 0.25;

/// How far along the wall a gate's jamb post reaches, in tiles.
const POST_LEN: f32 = 0.5;

/// How thick a gate's door leaves are, in tiles.
pub(super) const LEAF_THICK: f32 = 0.15;

/// How tall a gate's door leaves are drawn (a bit under the posts).
const LEAF_HEIGHT: f32 = WALL_HEIGHT * 0.85;
const LEAF_COLOR: [u8; 4] = [112, 78, 46, 0];

/// A flat box seen from above: its middle and its extent along x and y.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slab {
    pub centre: Vec2,
    pub size: Vec2,
}

/// The pieces a gate is drawn from: a jamb post at each end of its wall
/// line and two door leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateParts {
    pub posts: [Slab; 2],
    pub leaves: [Slab; 2],
}

/// The way a `width` by `depth` footprint runs: along y if it is at least
/// as deep as wide, else along x.
pub fn long_axis(width: u8, depth: u8) -> Vec2 {
    if depth >= width { Vec2::Y } else { Vec2::X }
}

/// Lay out a gate whose turned footprint is `width` by `depth` tiles and
/// centred on `centre`. Its wall line runs along the longer side and troops
/// pass across the shorter. Shut, the leaves meet in the middle across the
/// doorway between the posts; open, each is swung back to lie along the
/// passage against the inner side of its post.
pub fn gate_parts(centre: Vec2, width: u8, depth: u8, open: bool) -> GateParts {
    let (w, d) = (f32::from(width), f32::from(depth));
    // Work with the wall line along "long" and the passage along "thin",
    // then turn the pieces back onto x and y.
    let along_y = depth >= width;
    let (long, thin) = if along_y { (d, w) } else { (w, d) };
    let post = POST_LEN.min(long / 2.0);
    let door = long - 2.0 * post;
    let slab = |long_at: f32, thin_at: f32, long_len: f32, thin_len: f32| {
        let (at, size) = if along_y {
            (Vec2::new(thin_at, long_at), Vec2::new(thin_len, long_len))
        } else {
            (Vec2::new(long_at, thin_at), Vec2::new(long_len, thin_len))
        };
        Slab {
            centre: centre + at,
            size,
        }
    };
    let end = (long - post) / 2.0;
    let posts = [-end, end].map(|at| slab(at, 0.0, post, thin));
    let leaves = [-1.0, 1.0].map(|side| {
        if open {
            // Lying along the passage, tight against the post.
            let len = (door / 2.0).min(thin);
            slab(
                side * (door / 2.0 - LEAF_THICK / 2.0),
                (len - thin) / 2.0,
                LEAF_THICK,
                len,
            )
        } else {
            slab(side * door / 4.0, 0.0, door / 2.0, LEAF_THICK)
        }
    });
    GateParts { posts, leaves }
}

/// How far from a gate's middle along its wall line each door leaf hangs,
/// in tiles: just outside the 2.84-tile doorway, so an open leaf lies clear
/// of it. Each leaf is this long, so shut they meet in the middle.
pub const LEAF_REACH: f32 = 1.47;

/// How long a gate's leaves take to swing fully open or shut, in seconds.
const SWING_SECONDS: f32 = 0.9;

/// How far behind its wall line each gate model hangs its leaves (on its
/// model's -x side, behind the jambs), in tiles, by gate name; the art
/// writes it as `leaf_hinge_x` in the gate's facts.json.
const LEAF_HINGES: &[(&str, f32)] = &[
    ("Gate", -0.31),
    ("Yagura Gatehouse", -0.49),
    ("Iron Gate", -0.27),
    ("Gate of Debts", -0.49),
    ("Maw Gate", -0.29),
    ("Chitin Maw", -0.53),
];

/// Behind the wall line of a gate not in [`LEAF_HINGES`].
const LEAF_HINGE: f32 = -0.25;

/// A gate type's door leaf: its model, and how far behind the gate's wall
/// line it hangs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaf {
    pub model: usize,
    pub hinge: f32,
}

/// How far behind its wall line gate type `name` hangs its leaves.
pub(super) fn leaf_hinge(name: &str) -> f32 {
    (LEAF_HINGES.iter())
        .find(|(n, _)| *n == name)
        .map_or(LEAF_HINGE, |&(_, x)| x)
}

/// Where a gate's two door leaf models stand and the way each faces, for a
/// gate model at `centre` facing `facing` that hangs them `hinge` behind
/// its wall line, swung `swing` open (0 shut, 1 open). A leaf model has its
/// hinge at its origin and reaches [`LEAF_REACH`] along its -z; shut, the
/// two reach from either end of the doorway to its middle, and open, both
/// are swung a quarter turn to lie along the passage behind the jambs.
/// Model axes are as the soldier shader lays them: z along `facing`, x to
/// its left, `(facing.y, -facing.x)`.
pub fn leaf_spots(centre: Vec2, facing: Vec2, hinge: f32, swing: f32) -> [(Vec2, Vec2); 2] {
    let left = Vec2::new(facing.y, -facing.x);
    // Eased, so the leaves start and stop gently.
    let angle = crate::land::smooth(0.0, 1.0, swing) * std::f32::consts::FRAC_PI_2;
    let (sin, cos) = angle.sin_cos();
    [1.0, -1.0].map(|side: f32| {
        let at = centre + left * hinge + facing * (LEAF_REACH * side);
        (at, facing * (side * cos) + left * sin)
    })
}

/// How far open each gate's leaves are drawn, easing towards whether the
/// simulation has it open, so they swing rather than snap.
#[derive(Default)]
pub struct GateSwings {
    /// By gate, how far open, and the update that last saw it.
    pub(super) swings: std::collections::HashMap<StructureHandle, (f32, u32)>,
    time: Option<f32>,
    update: u32,
}

impl GateSwings {
    /// Move every gate's leaves on to `time` (seconds), and forget gates
    /// that are gone. A gate first seen starts as it is, open or shut.
    pub fn update(&mut self, gates: impl Iterator<Item = StructureView>, time: f32) {
        let step = self.time.map_or(0.0, |t| (time - t).clamp(0.0, 0.25)) / SWING_SECONDS;
        self.time = Some(time);
        self.update = self.update.wrapping_add(1);
        let update = self.update;
        for s in gates.filter(|s| s.gate.is_some()) {
            let target = if s.open { 1.0 } else { 0.0 };
            (self.swings.entry(s.handle))
                .and_modify(|(v, seen)| {
                    *v += (target - *v).clamp(-step, step);
                    *seen = update;
                })
                .or_insert((target, update));
        }
        self.swings.retain(|_, &mut (_, seen)| seen == update);
    }

    /// How far open gate `h` is drawn: 0 shut, 1 open.
    pub fn swing(&self, h: StructureHandle) -> f32 {
        self.swings.get(&h).map_or(0.0, |&(v, _)| v)
    }

    /// Whether gate `h`'s leaves are on their way, neither open nor shut.
    pub fn moving(&self, h: StructureHandle) -> bool {
        let v = self.swing(h);
        v.min(1.0 - v) > 1e-4
    }
}

/// A gate as boxes: jamb posts in its owner's colour (unless a model
/// stands for them) and door leaves, open or shut as it is. A gatehouse
/// (`deck`) has its posts up to the deck and a slab across them.
pub(super) fn push_gate(
    s: &StructureView,
    posts: Option<[u8; 3]>,
    deck: bool,
    ground: &impl Fn(f32, f32) -> f32,
    out: &mut Vec<BoxInstance>,
) {
    let range = ground_range(ground, s);
    let centre = centre_of(s.tile, s.width, s.depth);
    let parts = gate_parts(centre, s.width, s.depth, s.open);
    let slab = |slab: Slab, height: f32, color: [u8; 4]| draped(slab, height, color, range);
    if let Some([r, g, b]) = posts {
        let top = if deck {
            GATEHOUSE_DECK
        } else {
            WALL_HEIGHT + POST_RISE
        };
        for post in parts.posts {
            out.push(slab(post, top, [r, g, b, 0]));
        }
        if deck {
            let roof = block(s, GATEHOUSE_DECK, [r, g, b, 0], ground);
            out.push(BoxInstance {
                lift: roof.lift + roof.size[1] - DECK_THICK,
                size: [roof.size[0], DECK_THICK, roof.size[2]],
                ..roof
            });
        }
    }
    for leaf in parts.leaves {
        out.push(slab(leaf, LEAF_HEIGHT, LEAF_COLOR));
    }
}
