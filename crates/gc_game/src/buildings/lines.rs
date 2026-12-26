//! Walls, bridges, dams and field works without a model, tile by tile.

use gc_data::Faction;
use gc_render::BoxInstance;
use gc_sim::StructureView;
use gc_sim::structures::Role;
use glam::Vec2;

use crate::buildings::gates::Slab;
use crate::buildings::{
    BANK_HEIGHT, BARRICADE_HEIGHT, BRIDGE_THICK, CHANNEL_HEIGHT, COPING_HEIGHT, DECK_LIFT,
    DECK_TOP, LINE_JOINT, RAIL_HEIGHT, STAKE_HEIGHT, WALL_HEIGHT, block, centre_of, ground_range,
    tint,
};

/// How thick a drawn wall is, in tiles.
const LINE_THICK: f32 = 0.5;

/// Bone Fence: pale bone, a little lower than a palisade.
const BONE_COLOR: [u8; 3] = [214, 206, 180];
const BONE_HEIGHT: f32 = 1.2;

/// Light Curtain: thin and tall, glowing pale cyan. Dropped, it is a faint
/// low line on the ground.
const CURTAIN_COLOR: [u8; 3] = [150, 220, 255];
const CURTAIN_THICK: f32 = 0.16;
const CURTAIN_HEIGHT: f32 = 1.7;
const CURTAIN_GLOW: u8 = 200;
const CURTAIN_DROPPED_HEIGHT: f32 = 0.06;
const CURTAIN_DROPPED_GLOW: u8 = 60;

/// Resin Ridge: amber resin, lower and wider than a palisade.
const RESIN_COLOR: [u8; 3] = [196, 126, 40];
const RESIN_HEIGHT: f32 = 1.0;
const RESIN_THICK: f32 = 0.8;
const RESIN_GLOW: u8 = 30;
/// The railings of a finished bridge: a rail along each edge and a post at
/// the middle of each tile, this thin.
const RAIL_THIN: f32 = 0.07;
const POST_THIN: f32 = 0.12;

/// An unfinished bridge tile shows two posts, this high at the start and
/// taller as it goes up to the railing's height.
const FRAME_LOW: f32 = 0.2;

/// Deck colours: Ember timber, Concord bone, Choir glass, Brood chitin.
const TIMBER_DECK: [u8; 3] = [150, 106, 62];

/// A dam block drawn as a box: grey weathered stone.
const STONE_DAM: [u8; 3] = [132, 128, 120];
const BONE_DECK: [u8; 3] = [226, 218, 194];
const GLASS_DECK: [u8; 3] = [150, 226, 242];
const GLASS_DECK_GLOW: u8 = 90;
const CHITIN_DECK: [u8; 3] = [92, 62, 70];
/// A stake line is a row of thin stakes: this many to a tile, each a low
/// post and a tip leaning out across the line.
const STAKES_PER_TILE: usize = 4;
const STAKE_LOW: f32 = 0.38;
const STAKE_THIN: f32 = 0.09;

/// How far a stake's foot stands off the line, and how much further its
/// tip leans out, alternately to each side.
const STAKE_STAGGER: f32 = 0.13;
const STAKE_LEAN: f32 = 0.07;

/// The cord that binds a finished stake line, this high.
const STAKE_CORD: f32 = 0.22;
/// A barricade is a chunky slab with a beam and two posts.
const BARRICADE_BASE: f32 = 0.44;
const BARRICADE_THICK: f32 = 0.55;
/// A bank is a lower, wider barricade with no posts, a channel a flat strip
/// as wide as its tile, dark while dry and blue while full.
const BANK_THICK: f32 = 0.75;
const CHANNEL_THICK: f32 = 1.0;

/// A field work tile shares this much of the side's colour.
const FIELDWORK_TEAM_TINT: u32 = 25;

/// Each wall level past the first stands this much taller and thicker.
const LEVEL_RISE: f32 = 0.45;
const LEVEL_THICKEN: f32 = 0.1;
/// The merlons on a third level: how tall they stand, and how much of a
/// tile's length one takes.
const MERLON_HEIGHT: f32 = 0.3;
const MERLON_SHARE: f32 = 0.3;

/// A raised wall's colours per faction, level 2 then level 3: its body
/// and its coping (and merlons).
const EMBER_RAISED: [([u8; 3], [u8; 3]); 2] = [
    ([198, 190, 172], [128, 118, 104]),
    ([152, 148, 142], [66, 58, 64]),
];

const CONCORD_RAISED: [([u8; 3], [u8; 3]); 2] = [
    ([192, 188, 172], [108, 112, 120]),
    ([88, 86, 96], [218, 172, 72]),
];

const CHOIR_RAISED: [([u8; 3], [u8; 3]); 2] = [
    ([110, 222, 236], [170, 245, 255]),
    ([196, 240, 255], [255, 255, 255]),
];

const BROOD_RAISED: [([u8; 3], [u8; 3]); 2] = [
    ([104, 72, 90], [150, 112, 120]),
    ([62, 42, 66], [206, 176, 124]),
];

/// How much glow each wall level past the first adds.
const LEVEL_GLOW: u8 = 20;

/// How much of the owner's colour (out of 100) a raised wall's body keeps, so
/// it still reads as that side's.
const LEVEL_TEAM_TINT: u32 = 35;

/// A box over `slab`, `height` tall, on ground running from `lo` to `hi`
/// under it. The box drapes over the terrain, each corner on the ground
/// below it: sunk by the slope under it, so its top follows the ground at
/// `height`.
pub(super) fn draped(slab: Slab, height: f32, color: [u8; 4], (lo, hi): (f32, f32)) -> BoxInstance {
    BoxInstance {
        pos: slab.centre.to_array(),
        facing: [0.0, 1.0],
        size: [slab.size.x, height + (hi - lo), slab.size.y],
        color,
        lift: lo - hi,
    }
}

/// The part of a drawn wall one of its tiles shows: a straight piece
/// along the line, `len` long, centred on `centre`, pointing along `dir`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallPiece {
    pub centre: Vec2,
    pub dir: Vec2,
    pub len: f32,
}

/// The piece of the wall drawn along `line` (`[x0, y0, x1, y1]`, tile
/// coordinates) that its tile `tile` shows. The line runs from the middle
/// of its first tile to the middle of its last; each tile has the share of
/// it for its step along the longer axis, so neighbours meet end to end
/// with no gap however shallow the line is (a tile of a shallow line sits
/// up to half a tile off the line, as the walking grid's staircase does).
/// Each piece reaches a hair past its share so they overlap, and the two
/// ends of the line are capped out to the edge of their tiles. `None` for a line of one tile, which is
/// drawn as the usual block.
pub fn wall_piece(line: [i32; 4], tile: (i32, i32)) -> Option<WallPiece> {
    let [x0, y0, x1, y1] = line;
    let (dx, dy) = (x1 - x0, y1 - y0);
    let steps = dx.abs().max(dy.abs());
    if steps == 0 {
        return None;
    }
    let k = if dx.abs() >= dy.abs() {
        (tile.0 - x0).abs()
    } else {
        (tile.1 - y0).abs()
    }
    .min(steps);
    let from = Vec2::new(x0 as f32 + 0.5, y0 as f32 + 0.5);
    let along = Vec2::new(dx as f32, dy as f32);
    let (lo, hi) = (
        ((k as f32 - 0.5) / steps as f32).max(0.0),
        ((k as f32 + 0.5) / steps as f32).min(1.0),
    );
    let total = along.length();
    let cap = total / steps as f32 / 2.0;
    let reach = |end: bool| if end { cap } else { LINE_JOINT };
    let before = reach(k == 0);
    let after = reach(k == steps);
    let dir = along / total;
    // The middle of the piece including what it reaches past each side.
    let mid = (lo + hi) / 2.0 * total + (after - before) / 2.0;
    Some(WallPiece {
        centre: from + dir * mid,
        dir,
        len: (hi - lo) * total + before + after,
    })
}

/// How a wall tile is drawn: its height and thickness in tiles, a colour of
/// its own (else its owner's) and how much it glows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallLook {
    pub height: f32,
    pub thick: f32,
    pub colour: Option<[u8; 3]>,
    pub glow: u8,
    /// The colour of the coping on top of a raised wall, if it has one.
    pub cap: Option<[u8; 3]>,
    /// Whether a battlement of merlons stands on the coping.
    pub merlons: bool,
    /// How far its underside floats above the ground (a bridge's deck).
    pub lift: f32,
}

impl WallLook {
    /// The plain wall: the owner's colour, no glow.
    pub const PLAIN: WallLook = WallLook {
        height: WALL_HEIGHT,
        thick: LINE_THICK,
        colour: None,
        glow: 0,
        cap: None,
        merlons: false,
        lift: 0.0,
    };
}

/// The look of a bridge deck of `faction`: a flat slab a tile wide.
pub fn bridge_look(faction: Option<Faction>) -> WallLook {
    let (colour, glow) = match faction {
        Some(Faction::CarrionConcord) => (BONE_DECK, 0),
        Some(Faction::Choir) => (GLASS_DECK, GLASS_DECK_GLOW),
        Some(Faction::Brood) => (CHITIN_DECK, 0),
        _ => (TIMBER_DECK, 0),
    };
    WallLook {
        height: BRIDGE_THICK,
        thick: 1.0,
        colour: Some(colour),
        glow,
        lift: DECK_LIFT,
        ..WallLook::PLAIN
    }
}

/// The look of a dam tile of `faction` drawn as a box (a dam without its
/// models): a block a tile wide whose top is the walkway.
pub fn dam_look(faction: Option<Faction>) -> WallLook {
    let (colour, glow) = match faction {
        Some(Faction::CarrionConcord) => (BONE_DECK, 0),
        Some(Faction::Choir) => (GLASS_DECK, GLASS_DECK_GLOW),
        Some(Faction::Brood) => (CHITIN_DECK, 0),
        _ => (STONE_DAM, 0),
    };
    WallLook {
        height: crate::dam_kit::DAM_TOP,
        thick: 1.0,
        colour: Some(colour),
        glow,
        ..WallLook::PLAIN
    }
}

/// What a field work of `role` is made of for `faction`: its body colour,
/// the trim (stake tips, the beam of a barricade) and how much it glows.
pub(super) fn fieldwork_colours(role: Role, faction: Option<Faction>) -> ([u8; 3], [u8; 3], u8) {
    match role {
        // Turned earth (crystal for the Choir); a dry ditch's bed.
        Role::Bank => {
            return match faction {
                Some(Faction::CarrionConcord) => ([96, 80, 66], [128, 112, 92], 0),
                Some(Faction::Choir) => ([118, 190, 212], [190, 236, 248], 50),
                Some(Faction::Brood) => ([84, 62, 52], [118, 90, 70], 0),
                _ => ([128, 100, 62], [156, 128, 80], 0),
            };
        }
        Role::Channel => return ([66, 52, 40], [156, 128, 80], 0),
        _ => {}
    }
    let stakes = role == Role::Stakes;
    match (faction, stakes) {
        (Some(Faction::CarrionConcord), true) => ([226, 218, 194], [246, 242, 226], 0),
        (Some(Faction::CarrionConcord), false) => ([92, 76, 70], [220, 212, 186], 0),
        (Some(Faction::Choir), true) => ([140, 222, 240], [214, 246, 255], 70),
        (Some(Faction::Choir), false) => ([128, 206, 226], [208, 244, 255], 60),
        (Some(Faction::Brood), true) => ([64, 44, 52], [120, 92, 80], 0),
        (Some(Faction::Brood), false) => ([78, 52, 60], [122, 88, 70], 0),
        (_, true) => ([140, 98, 58], [190, 150, 98], 0),
        (_, false) => ([118, 80, 48], [168, 124, 76], 0),
    }
}

/// The look of a field work of `faction`: low, in its material's colours. Used for the ghost; the finished work is drawn
/// by [`push_fieldwork_tile`].
pub fn fieldwork_look(role: Role, faction: Option<Faction>) -> WallLook {
    let (colour, _, glow) = fieldwork_colours(role, faction);
    let (height, thick) = match role {
        Role::Stakes => (STAKE_HEIGHT, 0.5),
        Role::Bank => (BANK_HEIGHT, BANK_THICK),
        Role::Channel => (CHANNEL_HEIGHT, CHANNEL_THICK),
        _ => (BARRICADE_HEIGHT, BARRICADE_THICK),
    };
    WallLook {
        height,
        thick,
        colour: Some(colour),
        glow,
        ..WallLook::PLAIN
    }
}

/// The look of a drawn wall of `faction` with building `flags` at `level`
/// (1 to 3); `open` is true while its door is open to everyone (a dropped
/// Light Curtain).
pub fn wall_look(faction: Option<Faction>, flags: u16, level: u8, open: bool) -> WallLook {
    use gc_sim::structures::{GROWN, PASS};
    // A dropped curtain stays a faint line however high it was raised.
    let dropped = flags & PASS != 0 && open;
    let mut look = if flags & PASS != 0 {
        WallLook {
            height: if dropped {
                CURTAIN_DROPPED_HEIGHT
            } else {
                CURTAIN_HEIGHT
            },
            thick: CURTAIN_THICK,
            colour: Some(CURTAIN_COLOR),
            glow: if dropped {
                CURTAIN_DROPPED_GLOW
            } else {
                CURTAIN_GLOW
            },
            ..WallLook::PLAIN
        }
    } else if flags & GROWN != 0 {
        WallLook {
            height: RESIN_HEIGHT,
            thick: RESIN_THICK,
            colour: Some(RESIN_COLOR),
            glow: RESIN_GLOW,
            ..WallLook::PLAIN
        }
    } else if faction == Some(Faction::CarrionConcord) {
        WallLook {
            height: BONE_HEIGHT,
            colour: Some(BONE_COLOR),
            ..WallLook::PLAIN
        }
    } else {
        WallLook::PLAIN
    };
    let raised = usize::from(level.clamp(1, 3)) - 1;
    if raised == 0 || dropped {
        return look;
    }
    let palette = match faction {
        Some(Faction::CarrionConcord) => &CONCORD_RAISED,
        Some(Faction::Choir) => &CHOIR_RAISED,
        Some(Faction::Brood) => &BROOD_RAISED,
        _ => &EMBER_RAISED,
    };
    let (body, cap) = palette[raised - 1];
    let steps = raised as f32;
    look.height += LEVEL_RISE * steps;
    look.thick += LEVEL_THICKEN * steps;
    look.colour = Some(body);
    look.glow = look.glow.saturating_add(LEVEL_GLOW * raised as u8);
    look.cap = Some(cap);
    look.merlons = raised >= 2;
    look
}

/// The colour a wall of `look` is drawn in for a side of colour `team`: a
/// raised wall's level colour keeps a share of the side's own.
pub(super) fn wall_colour(look: &WallLook, team: [u8; 3]) -> [u8; 3] {
    match look.colour {
        None => team,
        Some(body) if look.cap.is_some() => tint(body, team, LEVEL_TEAM_TINT),
        Some(body) => body,
    }
}

/// One box for the wall tile `s`: a straight slab along `piece`, its piece
/// of the wall, or the usual block if it has none (no line, or a line of
/// one tile).
pub(super) fn wall_block(
    s: &StructureView,
    height: f32,
    thick: f32,
    color: [u8; 4],
    piece: Option<WallPiece>,
    ground: &impl Fn(f32, f32) -> f32,
) -> BoxInstance {
    let Some(piece) = piece else {
        return block(s, height, color, ground);
    };
    let slab = Slab {
        centre: piece.centre,
        size: Vec2::new(thick, piece.len),
    };
    BoxInstance {
        facing: piece.dir.to_array(),
        ..draped(slab, height, color, ground_range(ground, s))
    }
}

/// One tile of a bridge: a flat deck slab filling the tile square,
/// floating just above the ground the shader draws (the water over a
/// river), so the tiles of a deck meet edge to edge whatever way it curves;
/// with a rail and a post along each of its sides that is an outer edge of
/// the deck; while it goes up, only posts there that grow with the work
/// done. A side is an outer edge where no tile of a bridge is beside it
/// (`joined` says whether the tile there is one) and it runs along the
/// way the bridge goes there (its line), not across it, so the ends
/// where the deck meets the bank stay open. `deck` is the deck's colour
/// (with its glow), `team` the owner's, which tints the posts and rails;
/// `raise` lifts the whole tile, so the deck runs level with its banks
/// (see [`crate::bridge_span`]).
pub(super) fn push_bridge_tile(
    s: &StructureView,
    deck: [u8; 4],
    team: [u8; 3],
    joined: &dyn Fn((i32, i32)) -> bool,
    raise: f32,
    out: &mut Vec<BoxInstance>,
) {
    let centre = centre_of(s.tile, 1, 1);
    let dir = (s.line.and_then(|line| wall_piece(line, s.tile))).map_or(Vec2::X, |p| p.dir);
    let [r, g, b, _] = deck;
    let [r, g, b] = tint([r, g, b].map(|c| (u32::from(c) * 3 / 4) as u8), team, 35);
    let wood = [r, g, b, 0];
    let top = DECK_TOP + raise;
    // Just outside the deck's edge, so the whole width stays clear.
    let edge = 0.5 + POST_THIN / 2.0;
    // The outer edges: (outward, along the edge).
    let sides = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
        .into_iter()
        .filter(|&n| n.dot(dir).abs() < RAIL_ACROSS)
        .filter(|&n| !joined((s.tile.0 + n.x as i32, s.tile.1 + n.y as i32)))
        .map(|n| (n, Vec2::new(-n.y, n.x)));
    let post = |height: f32, lift: f32, at: Vec2, along: Vec2| BoxInstance {
        pos: at.to_array(),
        facing: along.to_array(),
        size: [POST_THIN, height, POST_THIN],
        color: wood,
        lift,
    };
    if !s.finished() {
        let done = f32::from(s.built_percent) / 100.0;
        let height = FRAME_LOW + (top + RAIL_HEIGHT - FRAME_LOW) * done;
        for (n, along) in sides {
            out.push(post(height, 0.0, centre + n * edge, along));
        }
        return;
    }
    out.push(BoxInstance {
        pos: centre.to_array(),
        facing: Vec2::Y.to_array(),
        size: [1.0, BRIDGE_THICK, 1.0],
        color: deck,
        lift: DECK_LIFT + raise,
    });
    for (n, along) in sides {
        let at = centre + n * edge;
        out.push(post(RAIL_HEIGHT, top, at, along));
        out.push(BoxInstance {
            pos: at.to_array(),
            facing: along.to_array(),
            // A touch over a tile, so rails meet round a step.
            size: [RAIL_THIN, RAIL_THIN, 1.0 + RAIL_THIN],
            color: wood,
            lift: top + RAIL_HEIGHT - RAIL_THIN,
        });
    }
}

/// How square to the way a bridge runs a tile side must be to carry a
/// rail: the cosine of the widest angle between the side's outward
/// direction and the line (about 41 degrees).
const RAIL_ACROSS: f32 = 0.75;

/// What one tile of a field work is drawn in.
#[derive(Clone, Copy)]
pub(super) struct Fieldwork {
    /// Stakes, a barricade, a bank or a channel.
    pub(super) role: Role,
    /// The body colour with its glow, already dimmed with the hit points.
    pub(super) body: [u8; 4],
    /// The stake tips or the beam.
    pub(super) trim: [u8; 3],
    /// The owner's colour, dimmed too.
    pub(super) team: [u8; 3],
}

/// One tile of a hidden trap, low and subtle (its owner is the only one
/// who is shown it): a dug patch while it goes up, then by kind a woven
/// lid over a pit with a few stake tips, a disturbed grave mound with bone
/// fingers, a glinting half-buried shard, or a resin-crusted burrow mound.
/// `dim` shades a colour with the hit points.
pub(super) fn push_trap_tile(
    s: &StructureView,
    trap: gc_sim::structures::Trap,
    dim: impl Fn([u8; 3]) -> [u8; 3],
    out: &mut Vec<BoxInstance>,
) {
    use gc_sim::structures::Trap;
    let centre = centre_of(s.tile, s.width, s.depth);
    let facing = Vec2::new(0.8, 0.6);
    let part = |at: Vec2, size: [f32; 3], c: [u8; 3], glow: u8, lift: f32| BoxInstance {
        pos: (centre + at).to_array(),
        facing: facing.to_array(),
        size,
        color: {
            let c = dim(c);
            [c[0], c[1], c[2], glow]
        },
        lift,
    };
    if !s.finished() {
        // Freshly dug earth.
        out.push(part(Vec2::ZERO, [0.7, 0.05, 0.7], [96, 72, 52], 0, 0.0));
        out.push(part(
            Vec2::new(0.22, 0.2),
            [0.2, 0.08, 0.16],
            [84, 62, 44],
            0,
            0.0,
        ));
        return;
    }
    match trap {
        Trap::Pit | Trap::None => {
            out.push(part(Vec2::ZERO, [0.76, 0.04, 0.76], [74, 54, 38], 0, 0.0));
            // The woven lid, laid in two crossing layers.
            out.push(part(Vec2::ZERO, [0.7, 0.03, 0.14], [156, 120, 70], 0, 0.04));
            out.push(part(
                Vec2::new(0.0, 0.18),
                [0.7, 0.03, 0.14],
                [148, 112, 64],
                0,
                0.04,
            ));
            out.push(part(
                Vec2::new(0.0, -0.18),
                [0.7, 0.03, 0.14],
                [148, 112, 64],
                0,
                0.04,
            ));
            out.push(part(Vec2::ZERO, [0.12, 0.03, 0.7], [132, 98, 56], 0, 0.07));
            for (x, z) in [(-0.2, -0.12), (0.18, 0.1), (0.02, 0.26)] {
                out.push(part(
                    Vec2::new(x, z),
                    [0.06, 0.13, 0.06],
                    [196, 160, 104],
                    0,
                    0.07,
                ));
            }
        }
        Trap::Hands => {
            out.push(part(Vec2::ZERO, [0.72, 0.11, 0.6], [74, 60, 54], 0, 0.0));
            out.push(part(
                Vec2::new(-0.05, 0.04),
                [0.46, 0.08, 0.38],
                [88, 72, 64],
                0,
                0.11,
            ));
            for (x, z, h) in [
                (-0.2, -0.18, 0.22),
                (0.0, -0.22, 0.28),
                (0.2, -0.16, 0.2),
                (0.26, 0.1, 0.16),
            ] {
                out.push(part(
                    Vec2::new(x, z),
                    [0.05, h, 0.05],
                    [226, 218, 194],
                    0,
                    0.06,
                ));
            }
        }
        Trap::Mine => {
            out.push(part(Vec2::ZERO, [0.62, 0.04, 0.62], [92, 96, 104], 0, 0.0));
            out.push(part(
                Vec2::new(-0.04, 0.0),
                [0.1, 0.3, 0.1],
                [150, 226, 244],
                90,
                0.0,
            ));
            out.push(part(
                Vec2::new(0.12, 0.08),
                [0.07, 0.2, 0.07],
                [214, 246, 255],
                120,
                0.0,
            ));
            out.push(part(
                Vec2::new(-0.18, -0.12),
                [0.07, 0.15, 0.07],
                [128, 206, 226],
                70,
                0.0,
            ));
        }
        Trap::Nest(_) => {
            out.push(part(Vec2::ZERO, [0.78, 0.12, 0.78], [84, 54, 52], 0, 0.0));
            out.push(part(Vec2::ZERO, [0.5, 0.1, 0.5], [112, 78, 62], 8, 0.12));
            // The mouth of the burrow, dark and ringed with crusted resin.
            out.push(part(Vec2::ZERO, [0.2, 0.04, 0.2], [20, 12, 16], 0, 0.22));
            out.push(part(
                Vec2::new(0.2, -0.2),
                [0.14, 0.14, 0.14],
                [168, 120, 70],
                20,
                0.1,
            ));
        }
    }
}

/// One tile of a field work, from boxes (no model).
///
/// Stakes: a row of thin posts, each with a tip stepped out across the
/// line, to one side and the other in turn, bound by a cord when finished.
/// Barricade: a chunky slab along the line with a lighter beam on top and
/// two posts standing proud, as of carts or coffins piled up. Either grows
/// with `built_percent`: the stakes shorter and fewer, the barricade lower
/// and bare.
pub(super) fn push_fieldwork_tile(
    s: &StructureView,
    works: Fieldwork,
    piece: Option<WallPiece>,
    ground: &impl Fn(f32, f32) -> f32,
    out: &mut Vec<BoxInstance>,
) {
    let (centre, dir, len) = match piece {
        Some(p) => (p.centre, p.dir, p.len),
        None => (centre_of(s.tile, s.width, s.depth), Vec2::X, 1.0),
    };
    let side = Vec2::new(-dir.y, dir.x);
    let done = f32::from(s.built_percent.min(100)) / 100.0;
    let grow = 0.35 + 0.65 * done;
    let [r, g, b, glow] = works.body;
    let wood = tint([r, g, b], works.team, FIELDWORK_TEAM_TINT);
    let tip = tint(works.trim, works.team, FIELDWORK_TEAM_TINT);
    let wood = [wood[0], wood[1], wood[2], glow];
    let tip = [tip[0], tip[1], tip[2], glow];
    if works.role == Role::Channel {
        // Flat, so it is all there from the first spadeful.
        out.push(wall_block(
            s,
            CHANNEL_HEIGHT,
            CHANNEL_THICK,
            wood,
            piece,
            ground,
        ));
        return;
    }
    if works.role == Role::Bank {
        let height = BANK_HEIGHT * grow;
        out.push(wall_block(s, height, BANK_THICK, wood, piece, ground));
        return;
    }
    if works.role == Role::Stakes {
        let shown = if s.finished() {
            STAKES_PER_TILE
        } else {
            ((STAKES_PER_TILE as f32 * done).ceil() as usize).clamp(1, STAKES_PER_TILE)
        };
        for i in 0..shown {
            let along = (i as f32 + 0.5) / STAKES_PER_TILE as f32 - 0.5;
            let lean = if i % 2 == 0 { 1.0 } else { -1.0 };
            let foot = centre + dir * (along * len) + side * (lean * STAKE_STAGGER);
            let low = STAKE_LOW * grow;
            out.push(BoxInstance {
                pos: foot.to_array(),
                facing: dir.to_array(),
                size: [STAKE_THIN, low, STAKE_THIN],
                color: wood,
                lift: 0.0,
            });
            out.push(BoxInstance {
                pos: (foot + side * (lean * STAKE_LEAN)).to_array(),
                facing: dir.to_array(),
                size: [
                    STAKE_THIN * 0.7,
                    (STAKE_HEIGHT - STAKE_LOW) * grow,
                    STAKE_THIN * 0.7,
                ],
                color: tip,
                lift: low,
            });
        }
        if s.finished() {
            out.push(BoxInstance {
                pos: centre.to_array(),
                facing: dir.to_array(),
                size: [0.05, 0.05, len],
                color: wood,
                lift: STAKE_CORD,
            });
        }
        return;
    }
    let base_height = BARRICADE_BASE * grow;
    let base = wall_block(s, base_height, BARRICADE_THICK, wood, piece, ground);
    out.push(base);
    if !s.finished() {
        return;
    }
    let top = base.lift + base.size[1];
    out.push(BoxInstance {
        size: [
            BARRICADE_THICK * 0.7,
            BARRICADE_HEIGHT - BARRICADE_BASE,
            base.size[2],
        ],
        color: tip,
        lift: top,
        ..base
    });
    for sign in [-1.0, 1.0] {
        out.push(BoxInstance {
            pos: (centre + dir * (sign * len * 0.3)).to_array(),
            facing: dir.to_array(),
            size: [0.14, BARRICADE_HEIGHT + 0.08 - BARRICADE_BASE, 0.14],
            color: wood,
            lift: top,
        });
    }
}

/// The top of a raised wall tile drawn as `body`: a coping slab along it
/// in `cap`, and on a third level a pair of merlons standing on that.
pub(super) fn push_wall_top(body: &BoxInstance, look: WallLook, out: &mut Vec<BoxInstance>) {
    let Some(cap) = look.cap else {
        return;
    };
    let [x, height, z] = body.size;
    let top = body.lift + height;
    let color = [cap[0], cap[1], cap[2], look.glow];
    out.push(BoxInstance {
        size: [x + 0.08, COPING_HEIGHT, z],
        color,
        lift: top,
        ..*body
    });
    if !look.merlons {
        return;
    }
    let along = Vec2::from_array(body.facing);
    let at = Vec2::from_array(body.pos);
    for side in [-1.0, 1.0] {
        out.push(BoxInstance {
            pos: (at + along * (side * z * 0.25)).to_array(),
            size: [x + 0.08, MERLON_HEIGHT, z * MERLON_SHARE],
            color,
            lift: top + COPING_HEIGHT,
            ..*body
        });
    }
}
