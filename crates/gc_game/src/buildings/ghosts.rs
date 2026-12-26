//! Placing a building: its ghost, its outline and its blueprint.

use gc_render::{BoxInstance, MAX_BOX_INSTANCES};
use gc_sim::{BuildingStats, StructureHandle, StructureView, World};
use glam::Vec2;

use crate::buildings::gates::Slab;
use crate::buildings::lines::{WallLook, WallPiece, draped, wall_block, wall_piece};
use crate::buildings::{block, centre_of, facing_of, height_of};

/// A ghost with nowhere to stand.
pub(super) const REFUSED: [u8; 4] = [210, 40, 30, 110];

/// A ghost on overgrown ground, which the worker clears first (amber).
const OVERGROWN: [u8; 4] = [235, 170, 40, 120];

/// A wall being planned as a blueprint (pale blue), and a planned tile
/// already down (the same, fainter).
const PLAN_GHOST: [u8; 4] = [130, 185, 245, 120];
const PLANNED: [u8; 4] = [120, 165, 225, 20];

/// A gate the ring tool suggests (pale gold).
const SUGGESTED: [u8; 4] = [240, 214, 110, 150];

/// The glow of a blueprint waiting on clearing.
const BLUEPRINT_GLOW: u8 = 70;

/// How much of its full height a blueprint stands.
const BLUEPRINT_HEIGHT: f32 = 0.25;

/// Flat marks on the ground (the selection ring, a ghost's dashed footprint)
/// stand this thick (tiles).
pub(super) const PLATE: f32 = 0.08;

/// The selected building's ring: a thin white line this far outside its
/// footprint, this wide, laid in pieces of about a tile so it follows the
/// ground.
pub(super) const RIM_COLOR: [u8; 4] = [240, 240, 240, 120];
const RIM_OUT: f32 = 0.35;
pub(super) const RIM_LINE: f32 = 0.12;

/// A ghost's footprint is outlined in dashes about this far apart (tiles),
/// each this much of the way and this wide, just inside its edge.
const DASH_EVERY: f32 = 0.8;
const DASH_SHARE: f32 = 0.55;
const DASH_LINE: f32 = 0.14;

/// The colour of a ghost that fits: green.
const FITS: [u8; 4] = [80, 225, 105, 140];

/// The glow on a wall's ghost that fits (in its side's colour).
const GHOST_GLOW: u8 = 110;

/// A white rim round building `h`'s footprint, to show it is selected.
pub fn push_rim(
    world: &World,
    h: StructureHandle,
    ground: impl Fn(f32, f32) -> f32,
    out: &mut Vec<BoxInstance>,
) {
    let Some(s) = world.structures().and_then(|s| s.get(h)) else {
        return;
    };
    let (x, y) = (s.tile.0 as f32 - RIM_OUT, s.tile.1 as f32 - RIM_OUT);
    let (w, d) = (
        f32::from(s.width) + 2.0 * RIM_OUT,
        f32::from(s.depth) + 2.0 * RIM_OUT,
    );
    push_outline([x, y, w, d], RIM_LINE, 1.0, RIM_COLOR, &ground, out);
}

/// A line `thick` wide around the rectangle `[x, y, width, depth]` (tiles),
/// lying on the ground: dashed about every `DASH_EVERY` with `share` of
/// each stretch drawn, or whole for a `share` of 1 (then in pieces of about
/// a tile, each on the ground under it).
pub(super) fn push_outline(
    [x, y, w, d]: [f32; 4],
    thick: f32,
    share: f32,
    colour: [u8; 4],
    ground: &impl Fn(f32, f32) -> f32,
    out: &mut Vec<BoxInstance>,
) {
    let half = thick / 2.0;
    // Each edge runs between two corners, along its centre line.
    let edges = [
        (Vec2::new(x, y + half), Vec2::new(x + w, y + half)),
        (Vec2::new(x, y + d - half), Vec2::new(x + w, y + d - half)),
        (
            Vec2::new(x + half, y + thick),
            Vec2::new(x + half, y + d - thick),
        ),
        (
            Vec2::new(x + w - half, y + thick),
            Vec2::new(x + w - half, y + d - thick),
        ),
    ];
    let every = if share >= 1.0 { 1.0 } else { DASH_EVERY };
    for (from, to) in edges {
        // A side edge of a rectangle under two lines thick runs backwards.
        let way = to - from;
        let len = way.length();
        if to.x < from.x || to.y < from.y || len <= 0.0 {
            continue;
        }
        let along = way / len;
        // Dashes from corner to corner, so the corners are always marked.
        let pieces = (len / every).round().max(1.0);
        let long = len / pieces * share.min(1.0);
        let gap = if pieces > 1.0 {
            (len - pieces * long) / (pieces - 1.0)
        } else {
            0.0
        };
        for k in 0..pieces as usize {
            if out.len() >= MAX_BOX_INSTANCES {
                return;
            }
            let start = if pieces > 1.0 {
                k as f32 * (long + gap)
            } else {
                (len - long) / 2.0
            };
            let centre = from + along * (start + long / 2.0);
            out.push(bar(centre, along, long, thick, colour, ground));
        }
    }
}

/// A flat bar on the ground, `long` along `along` (x or y) and `thick`
/// across, centred on `centre` and standing on the ground under its ends.
fn bar(
    centre: Vec2,
    along: Vec2,
    long: f32,
    thick: f32,
    colour: [u8; 4],
    ground: &impl Fn(f32, f32) -> f32,
) -> BoxInstance {
    let size = if along.x.abs() > along.y.abs() {
        Vec2::new(long, thick)
    } else {
        Vec2::new(thick, long)
    };
    let ends = [centre - along * long / 2.0, centre + along * long / 2.0];
    let (lo, hi) = (ends.iter().map(|e| ground(e.x, e.y)))
        .fold((f32::MAX, f32::MIN), |(lo, hi), g| (lo.min(g), hi.max(g)));
    draped(Slab { centre, size }, PLATE, colour, (lo, hi))
}

/// How a building about to be placed sits on the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// Open ground: it goes up as it is.
    Open,
    /// Overgrown: the worker clears the footprint first.
    Overgrown,
    /// It won't go here.
    Refused,
    /// A wall tile being planned as a blueprint (pale blue).
    Blueprint,
    /// A tile already planned, waiting for a worker (faint pale blue).
    Planned,
    /// A gate the ring tool suggests (pale gold).
    Suggested,
}

/// A footprint of `width` × `depth` tiles from `tile`, turned `turn`
/// quarter turns, as a view, for the flat shapes drawn over the ground.
pub fn footprint_view(tile: (i32, i32), width: u8, depth: u8, turn: u8) -> StructureView {
    StructureView {
        handle: StructureHandle {
            index: 0,
            generation: 0,
        },
        owner: 0,
        building: 0,
        tile,
        width,
        depth,
        turn,
        hp: 1,
        max_hp: 1,
        built_percent: 100,
        upgrading: None,
        growing: false,
        seen: u8::MAX,
        gate: None,
        open: false,
        wear: Default::default(),
        line: None,
        drawing: None,
    }
}

/// The colour of a ghost: the side's own where it fits, amber where the
/// ground must be cleared first, red where it won't go.
fn ghost_colour(fit: Fit, [r, g, b]: [u8; 3]) -> [u8; 4] {
    match fit {
        Fit::Open => [r, g, b, GHOST_GLOW],
        Fit::Overgrown => OVERGROWN,
        Fit::Refused => REFUSED,
        Fit::Blueprint => PLAN_GHOST,
        Fit::Planned => PLANNED,
        Fit::Suggested => SUGGESTED,
    }
}

/// The colour of a building's ghost: green where it fits, amber where the
/// ground must be cleared first, red where it won't go (a gate the ring
/// tool suggests keeps its own, and the side's `colour` is for the rest).
pub fn building_ghost_colour(fit: Fit, colour: [u8; 3]) -> [u8; 4] {
    match fit {
        Fit::Open => FITS,
        fit => ghost_colour(fit, colour),
    }
}

/// The ghost of a building about to be placed with its north-west tile at
/// `tile`, turned `turn` quarter turns: its footprint dashed out on the
/// ground in [`building_ghost_colour`], with a short mark out of its front so
/// the player sees which way it faces. A building drawn as a model has its
/// model ghosted over this (see `GHOST_HIGHLIGHT`); one without a model
/// (`modelled` false) gets its full-size block, as before.
#[allow(clippy::too_many_arguments)]
pub fn push_ghost(
    stats: &BuildingStats,
    tile: (i32, i32),
    turn: u8,
    fit: Fit,
    colour: [u8; 3],
    modelled: bool,
    ground: impl Fn(f32, f32) -> f32,
    out: &mut Vec<BoxInstance>,
) {
    let (width, depth) = stats.size(turn);
    let view = footprint_view(tile, width, depth, turn);
    let colour = building_ghost_colour(fit, colour);
    if !modelled {
        out.push(block(&view, height_of(stats.role), colour, &ground));
    }
    let (x, y) = (tile.0 as f32, tile.1 as f32);
    let area = [x, y, f32::from(width), f32::from(depth)];
    push_outline(area, DASH_LINE, DASH_SHARE, colour, &ground, out);
    // A short bar just out of its front edge.
    let facing = facing_of(turn);
    let reach = if facing.x == 0.0 { depth } else { width };
    let centre = centre_of(tile, width, depth) + facing * (f32::from(reach) / 2.0 + 0.35);
    if out.len() < MAX_BOX_INSTANCES {
        let across = Vec2::new(facing.y, facing.x).abs();
        out.push(bar(centre, across, 1.0, DASH_LINE * 2.0, colour, &ground));
    }
}

/// The ghost of a wall about to be drawn along `line`: each of `tiles` in
/// the colour its `Fit` gives, as a slab along the line like the finished
/// wall (a line of one tile is a plain block).
pub fn push_wall_ghost(
    line: [i32; 4],
    look: WallLook,
    tiles: impl Iterator<Item = ((i32, i32), Fit, Option<WallPiece>)>,
    colour: [u8; 3],
    ground: impl Fn(f32, f32) -> f32,
    out: &mut Vec<BoxInstance>,
) {
    for (tile, fit, piece) in tiles {
        if out.len() >= MAX_BOX_INSTANCES {
            return;
        }
        let colour = ghost_colour(fit, colour);
        let view = footprint_view(tile, 1, 1, 0);
        let piece = piece.or_else(|| wall_piece(line, tile));
        let mut slab = wall_block(&view, look.height, look.thick, colour, piece, &ground);
        slab.lift += look.lift;
        out.push(slab);
    }
}

/// A flat plate over the tiles `[x, y, width, depth]`, lying on the ground
/// in `colour` (the last number is how much it glows).
pub fn push_plate(
    area: [i32; 4],
    colour: [u8; 4],
    ground: impl Fn(f32, f32) -> f32,
    out: &mut Vec<BoxInstance>,
) {
    let [x, y, w, d] = area;
    let (Ok(w), Ok(d)) = (u8::try_from(w), u8::try_from(d)) else {
        return;
    };
    if out.len() >= MAX_BOX_INSTANCES {
        return;
    }
    out.push(block(
        &footprint_view((x, y), w, d, 0),
        PLATE,
        colour,
        &ground,
    ));
}

/// The faint blueprint of a building paid for and waiting on its ground
/// being cleared: its footprint, in its owner's colour.
pub fn push_blueprint(
    stats: &BuildingStats,
    tile: (i32, i32),
    turn: u8,
    colour: [u8; 3],
    ground: impl Fn(f32, f32) -> f32,
    out: &mut Vec<BoxInstance>,
) {
    if out.len() >= MAX_BOX_INSTANCES {
        return;
    }
    let (width, depth) = stats.size(turn);
    let view = footprint_view(tile, width, depth, turn);
    let [r, g, b] = colour;
    // Low and faint, so the cleared ground still shows through.
    let height = height_of(stats.role) * BLUEPRINT_HEIGHT;
    out.push(block(&view, height, [r, g, b, BLUEPRINT_GLOW], &ground));
}
