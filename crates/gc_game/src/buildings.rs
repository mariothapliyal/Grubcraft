//! Buildings in the sandbox (Conquest, docs/21-buildings.md): the baked
//! table as the simulation reads it, and how the field draws, places and
//! picks them. A building with models shows its construction stage
//! ([`Looks`]); one without is a placeholder box.

mod gates;
mod ghosts;
mod lines;
mod looks;
mod manned;
mod rings;
mod sides;
mod table;
mod veins;

use gc_data::conquest as record;
use gc_render::{BoxInstance, MAX_BOX_INSTANCES};
use gc_sim::structures::Role;
use gc_sim::{PlayerId, Refusal, StructureHandle, StructureView, World};
use std::collections::HashSet;

use crate::bridge_span::Decks;
use crate::wall_lines::{Shape, WallLines};
use glam::{Vec2, Vec3};

use gates::push_gate;
pub use gates::{GateSwings, Slab, leaf_spots};
pub use ghosts::{
    Fit, building_ghost_colour, footprint_view, push_blueprint, push_ghost, push_plate, push_rim,
    push_wall_ghost,
};
use lines::{
    Fieldwork, draped, fieldwork_colours, push_bridge_tile, push_fieldwork_tile, push_trap_tile,
    push_wall_top, wall_block, wall_colour,
};
pub use lines::{WallLook, WallPiece};
pub use looks::{Looks, crew_spots};
#[cfg(test)]
pub(crate) use manned::wall_slots;
pub use manned::{ladder_props, manned_slot};
pub use rings::{
    Aura, heart_color, push_aim_ring, push_fields, push_graves, push_haste, push_heart, push_rally,
    push_regiment_aura, push_reliquary_rings,
};
pub use sides::{WallSides, joined_piece, kit_piece, own_piece};
pub(crate) use table::places_of;
pub use table::{Table, shown_to};
pub use veins::{
    node_fill, node_look, push_chords, push_nodes, push_tuning, push_veins, vein_flows,
};

// The baked flag bits mean the same to the simulation.
const _: () = assert!(
    record::BUILDING_DROP_OFF_GRUB == gc_sim::structures::DROP_OFF_GRUB
        && record::BUILDING_DROP_OFF_MARROW == gc_sim::structures::DROP_OFF_MARROW
        && record::BUILDING_POWERS_FIELD == gc_sim::structures::POWERS_FIELD
        && record::BUILDING_ANTI_AIR == gc_sim::structures::ANTI_AIR
        && record::BUILDING_LARVAE == gc_sim::structures::LARVAE
        && record::BUILDING_VEINS == gc_sim::structures::VEINS
        && record::BUILDING_NEEDS_POWER == gc_sim::structures::NEEDS_POWER
        && record::BUILDING_HONOR == gc_sim::structures::HONOR
        && record::BUILDING_TRADE_POST == gc_sim::structures::TRADE_POST
        && record::BUILDING_TOLL == gc_sim::structures::TOLL
        && record::BUILDING_SILENCES == gc_sim::structures::SILENCES
        && record::BUILDING_GATE == gc_sim::structures::GATE
        && record::BUILDING_LINE == gc_sim::structures::LINE
        && record::BUILDING_PASS == gc_sim::structures::PASS
        && record::BUILDING_GROWN == gc_sim::structures::GROWN
        && record::MAX_REACH_TILES == gc_sim::structures::MAX_REACH
        && record::MAX_FOOTPRINT == gc_sim::structures::MAX_FOOTPRINT
);

/// Height of a wall, of most buildings and of a main building, in tiles.
const WALL_HEIGHT: f32 = 1.5;
const HEIGHT: f32 = 3.0;
const MAIN_HEIGHT: f32 = 5.0;
/// How far a piece of a drawn wall reaches past its share of the line at a
/// joint, in tiles. At an end of the line it reaches half a step, to the
/// edge of its tile.
pub(crate) const LINE_JOINT: f32 = 0.05;
/// A bridge deck: a flat slab a full tile wide, this thick, floating this
/// far above the ground the shader draws (the water's surface over a river),
/// so men crossing it stand on `DECK_LIFT + BRIDGE_THICK`.
pub const DECK_LIFT: f32 = 0.1;
const BRIDGE_THICK: f32 = 0.18;
/// How high a man crossing a bridge stands above the ground the shader
/// draws there.
pub const DECK_TOP: f32 = DECK_LIFT + BRIDGE_THICK;
/// How high above the deck the railings of a finished bridge stand.
const RAIL_HEIGHT: f32 = 0.42;
/// How high a stake line's tips stand, in tiles.
const STAKE_HEIGHT: f32 = 0.62;
/// A hidden trap lies nearly flush with the ground; its health bar floats
/// this high.
const TRAP_HEIGHT: f32 = 0.16;
/// How high a barricade stands: about the waist.
const BARRICADE_HEIGHT: f32 = 0.68;
/// An earth bank and a channel drawn as boxes: how high they stand, and a
/// full channel's blue.
const BANK_HEIGHT: f32 = 0.52;
const CHANNEL_HEIGHT: f32 = 0.06;
const CHANNEL_WATER: [u8; 3] = [62, 112, 150];
/// How tall the coping slab on a raised wall stands.
const COPING_HEIGHT: f32 = 0.12;
/// How high above the ground a gatehouse's deck is, in tiles: where men
/// stand on it, and where a gatehouse drawn as boxes is roofed. The
/// gatehouse models are built to this height.
pub const GATEHOUSE_DECK: f32 = 2.0;
/// A building at no hit points would be this much of its colour; at full
/// hit points, all of it (in percent).
const DARKEST: u32 = 40;
/// The hit bar floats this far above the roof; thickness, depth and the
/// frame round the fill, in tiles. It is never shorter than `BAR_MIN`.
const BAR_LIFT: f32 = 0.9;
const BAR_THICK: f32 = 0.2;
const BAR_DEPTH: f32 = 0.3;
const BAR_FRAME: f32 = 0.06;
const BAR_MIN: f32 = 2.0;
const BAR_BACK: [u8; 4] = [18, 18, 18, 0];
/// How wide the plinth under the Titan's Heart is, in tiles.
pub const HEART_BASE: f32 = 3.5;
/// Looks a building model has: three construction stages (foundation,
/// frame, nearly done) and the finished building.
pub const STAGES: usize = 4;
/// Workers shown on a main building while its tier upgrade goes up (no
/// builders are sent to one).
pub const UPGRADE_CREW: usize = 3;
/// The old one-tile bridge model, which the timber kit replaced: left in
/// the pack, dressing nothing.
#[cfg(test)]
const SHARED_BRIDGE: &str = "Timber Bridge";

/// How tall a building of this role is drawn, in tiles.
pub fn height_of(role: Role) -> f32 {
    match role {
        Role::Wall => WALL_HEIGHT,
        Role::Bridge => DECK_TOP + RAIL_HEIGHT,
        Role::Dam => crate::dam_kit::DAM_TOP + DAM_PARAPET,
        Role::Stakes => STAKE_HEIGHT,
        Role::Barricade => BARRICADE_HEIGHT,
        Role::Bank => BANK_HEIGHT,
        Role::Channel => CHANNEL_HEIGHT,
        Role::Trap => TRAP_HEIGHT,
        Role::Main => MAIN_HEIGHT,
        _ => HEIGHT,
    }
}

/// `color` as dim as a building with `hp` of `max_hp` hit points looks.
fn shade([r, g, b]: [u8; 3], hp: u32, max_hp: u32) -> [u8; 3] {
    let left = (DARKEST + (100 - DARKEST) * hp.min(max_hp) / max_hp.max(1)).min(100);
    [r, g, b].map(|c| (u32::from(c) * left / 100) as u8)
}

/// The lowest and highest ground under a footprint, sampled at its corners
/// and middle.
fn ground_range(ground: &impl Fn(f32, f32) -> f32, s: &StructureView) -> (f32, f32) {
    let (x, y) = (s.tile.0 as f32, s.tile.1 as f32);
    let (w, d) = (f32::from(s.width), f32::from(s.depth));
    [(0.0, 0.0), (w, 0.0), (0.0, d), (w, d), (w / 2.0, d / 2.0)]
        .into_iter()
        .map(|(dx, dy)| ground(x + dx, y + dy))
        .fold((f32::MAX, f32::MIN), |(lo, hi), g| (lo.min(g), hi.max(g)))
}

/// The way a building's door faces when turned `turn` quarter turns: south
/// as drawn, then west, north and east (clockwise seen from above, with x
/// east and y south), as the facing a model instance takes.
pub fn facing_of(turn: u8) -> Vec2 {
    let (x, y) = gc_sim::structures::front(turn);
    Vec2::new(x as f32, y as f32)
}

/// Where a building's model stands: the middle of its footprint, the
/// height of its floor, and how far that is above the ground there. It stands on the highest ground
/// under it; the plinth every model has below its floor hides the slope.
pub fn model_spot(s: &StructureView, ground: &impl Fn(f32, f32) -> f32) -> (Vec2, f32, f32) {
    let centre = centre_of(s.tile, s.width, s.depth);
    let (_, hi) = ground_range(ground, s);
    (centre, hi, hi - ground(centre.x, centre.y))
}

/// Whether building `b` stands over `p`.
pub fn covers(b: &StructureView, p: Vec2) -> bool {
    let (x, y) = (b.tile.0 as f32, b.tile.1 as f32);
    (x..x + f32::from(b.width)).contains(&p.x) && (y..y + f32::from(b.depth)).contains(&p.y)
}

/// A price as "30 Grub", "5 Marrow" or "30 Grub, 5 Marrow" ("free" for none).
pub(crate) fn price_text(grub: u32, marrow: u32) -> String {
    match (grub, marrow) {
        (0, 0) => "free".into(),
        (g, 0) => format!("{g} Grub"),
        (0, m) => format!("{m} Marrow"),
        (g, m) => format!("{g} Grub, {m} Marrow"),
    }
}

/// `one` when `n` is 1, else `many`.
pub(crate) fn plural(n: usize, one: &'static str, many: &'static str) -> &'static str {
    if n == 1 { one } else { many }
}

/// The middle of a `width` by `depth` footprint whose north-west tile is
/// `tile`: the inverse of [`tile_for`].
pub fn centre_of(tile: (i32, i32), width: u8, depth: u8) -> Vec2 {
    Vec2::new(
        tile.0 as f32 + f32::from(width) / 2.0,
        tile.1 as f32 + f32::from(depth) / 2.0,
    )
}

/// One box over `s`'s footprint, standing on the lowest ground under it.
fn block(
    s: &StructureView,
    height: f32,
    color: [u8; 4],
    ground: &impl Fn(f32, f32) -> f32,
) -> BoxInstance {
    let slab = Slab {
        centre: centre_of(s.tile, s.width, s.depth),
        size: Vec2::new(f32::from(s.width), f32::from(s.depth)),
    };
    draped(slab, height, color, ground_range(ground, s))
}

/// How far a dam's parapets stand above its walkway.
const DAM_PARAPET: f32 = 0.44;

/// Draw every building of `shown`: a box in its owner's
/// colour, dimmer as its hit points fall, and a bar over it once it is
/// damaged, white for a moment as a blow lands (`flash`, 0 to 1).
/// `across` is the way the camera looks along the ground, so the bars face
/// it; `None` draws no bars.
#[allow(clippy::too_many_arguments)]
pub fn push(
    world: &World,
    table: &Table,
    ground: impl Fn(f32, f32) -> f32,
    team: impl Fn(PlayerId) -> [u8; 3],
    shown: impl Iterator<Item = StructureView>,
    modelled: impl Fn(&StructureView) -> Option<f32>,
    leaves_modelled: impl Fn(&StructureView) -> bool,
    flash: impl Fn(StructureHandle) -> f32,
    across: Option<Vec2>,
    decks: &Decks,
    lines: &WallLines,
    out: &mut Vec<BoxInstance>,
) {
    // The channel tiles that hold water, found once a channel is drawn.
    let mut full: Option<HashSet<(i32, i32)>> = None;
    for s in shown {
        if out.len() + 12 > MAX_BOX_INSTANCES {
            return;
        }
        let Some(stats) = table.stats.get(usize::from(s.building)) else {
            continue;
        };
        // A building with a model is drawn with the soldiers (its bar
        // floats over the model's roof).
        // A gate standing is drawn as posts and door leaves, not a block.
        let model = modelled(&s);
        let look = if s.line.is_some() {
            table.wall_look(s.building, s.open)
        } else {
            WallLook::PLAIN
        };
        let height = match (model, s.line) {
            (Some(h), _) => h,
            (None, Some(_)) => look.height,
            (None, None) => height_of(stats.role),
        };
        let [r, g, b] = shade(wall_colour(&look, team(s.owner)), s.hp, s.max_hp);
        if stats.role == Role::Bridge {
            let team = shade(team(s.owner), s.hp, s.max_hp);
            if model.is_none() {
                // A wide deck rails only its edges (where one drawing meets
                // another, as a mended gap does, too), level with its banks.
                let joined = |tile| decks.has(tile);
                let mid = centre_of(s.tile, 1, 1);
                let raise = decks
                    .floor(s.tile)
                    .map_or(0.0, |f| f - ground(mid.x, mid.y));
                push_bridge_tile(&s, [r, g, b, look.glow], team, &joined, raise, out);
            }
        } else if model.is_some()
            && matches!(
                stats.role,
                Role::Stakes | Role::Barricade | Role::Trap | Role::Bank | Role::Channel
            )
        {
            // Its models draw it all.
        } else if matches!(
            stats.role,
            Role::Stakes | Role::Barricade | Role::Bank | Role::Channel
        ) {
            let (_, trim, _) = fieldwork_colours(stats.role, table.faction(s.building));
            let team = shade(team(s.owner), s.hp, s.max_hp);
            let mut body = [r, g, b, look.glow];
            if stats.role == Role::Channel {
                let full = full.get_or_insert_with(|| {
                    (world.channels())
                        .filter(|&(_, wet, covered)| wet && !covered)
                        .map(|(t, ..)| t)
                        .collect()
                });
                if full.contains(&s.tile) {
                    let [r, g, b] = CHANNEL_WATER;
                    body = [r, g, b, 0];
                }
            }
            let works = Fieldwork {
                role: stats.role,
                body,
                trim: shade(trim, s.hp, s.max_hp),
                team,
            };
            let shape = joined_piece(table, lines, &s);
            let piece = shape.map(Shape::piece).or_else(|| own_piece(&s));
            push_fieldwork_tile(&s, works, piece, &ground, out);
            for arm in shape.into_iter().flat_map(Shape::arm_pieces) {
                push_fieldwork_tile(&s, works, Some(arm), &ground, out);
            }
        } else if stats.role == Role::Trap {
            let dim = |c: [u8; 3]| shade(c, s.hp, s.max_hp);
            push_trap_tile(&s, stats.trap, dim, out);
        } else {
            match (s.gate.is_some() && s.finished(), model) {
                // Its model and leaf models draw it all.
                (true, Some(_)) if leaves_modelled(&s) => {}
                (true, _) => push_gate(
                    &s,
                    model.is_none().then_some([r, g, b]),
                    table.is_gatehouse(s.building),
                    &ground,
                    out,
                ),
                (false, None) => {
                    let shape = joined_piece(table, lines, &s);
                    let piece = shape.map(Shape::piece).or_else(|| own_piece(&s));
                    let arms = shape.into_iter().flat_map(Shape::arm_pieces);
                    for piece in std::iter::once(piece).chain(arms.map(Some)) {
                        let colour = [r, g, b, look.glow];
                        let body = wall_block(&s, height, look.thick, colour, piece, &ground);
                        out.push(body);
                        if s.line.is_some() {
                            push_wall_top(&body, look, out);
                        }
                    }
                }
                (false, Some(_)) => {}
            }
        }
        let Some(across) = across.filter(|_| s.hp < s.max_hp) else {
            continue;
        };
        let right = Vec2::new(-across.y, across.x);
        let (lo, hi) = ground_range(&ground, &s);
        // A wall's tiles are side by side, so each bar is only a tile long.
        let len = if s.line.is_some() {
            1.0
        } else {
            f32::from(s.width.max(s.depth)).max(BAR_MIN)
        };
        let frac = s.hp as f32 / s.max_hp.max(1) as f32;
        let fill = len * frac;
        // Over a bridge's deck, which may stand above the ground.
        let raise = decks.floor(s.tile).map_or(0.0, |f| (f - hi).max(0.0));
        let lift = height + (hi - lo) + raise + BAR_LIFT;
        let centre = centre_of(s.tile, s.width, s.depth);
        out.push(BoxInstance {
            pos: centre.to_array(),
            facing: across.to_array(),
            // Below zero, as neither box may cast a shadow.
            size: [len + BAR_FRAME * 2.0, -BAR_THICK, BAR_DEPTH],
            color: BAR_BACK,
            lift,
        });
        out.push(BoxInstance {
            pos: (centre - right * ((len - fill) / 2.0)).to_array(),
            facing: across.to_array(),
            size: [fill, -(BAR_THICK + BAR_FRAME), BAR_DEPTH + BAR_FRAME],
            color: flashed(bar_colour(frac), flash(s.handle)),
            lift: lift - BAR_FRAME / 2.0,
        });
    }
}

/// Colour `c` with `share` percent of `towards` mixed in.
fn tint(c: [u8; 3], towards: [u8; 3], share: u32) -> [u8; 3] {
    let mix = |a: u8, b: u8| ((u32::from(a) * (100 - share) + u32::from(b) * share) / 100) as u8;
    [
        mix(c[0], towards[0]),
        mix(c[1], towards[1]),
        mix(c[2], towards[2]),
    ]
}

/// The corners of a regiment's block round `centre`, `half` its width
/// across its `facing` and its depth along it: in order round the block,
/// front left first.
pub fn block_corners(centre: Vec2, facing: Vec2, (hw, hd): (f32, f32)) -> [Vec2; 4] {
    let right = Vec2::new(-facing.y, facing.x);
    [
        centre + facing * hd - right * hw,
        centre + facing * hd + right * hw,
        centre - facing * hd + right * hw,
        centre - facing * hd - right * hw,
    ]
}

fn bar_colour(frac: f32) -> [u8; 4] {
    if frac > 0.5 {
        [90, 200, 70, 40]
    } else if frac > 0.25 {
        [230, 180, 50, 40]
    } else {
        [225, 60, 40, 40]
    }
}

/// `colour` lit toward white by `flash` (0 to 1), glowing as it goes.
fn flashed([r, g, b, a]: [u8; 4], flash: f32) -> [u8; 4] {
    let up = |c: u8| (f32::from(c) + (255.0 - f32::from(c)) * flash.clamp(0.0, 1.0)) as u8;
    [up(r), up(g), up(b), up(a)]
}

/// The nearest building of `shown` that `accept` allows and that the ray from `origin` along
/// `dir` passes through.
pub fn pick(
    shown: impl Iterator<Item = StructureView>,
    table: &Table,
    ground: impl Fn(f32, f32) -> f32,
    (origin, dir): (Vec3, Vec3),
    accept: impl Fn(&StructureView) -> bool,
    decks: &Decks,
) -> Option<StructureHandle> {
    let mut best: Option<(f32, StructureHandle)> = None;
    for s in shown.filter(|s| accept(s)) {
        let role = table.stats.get(usize::from(s.building))?.role;
        let (lo, _) = ground_range(&ground, &s);
        // A bridge's deck may stand above the ground under it.
        let raise = decks.floor(s.tile).map_or(0.0, |f| (f - lo).max(0.0));
        let min = Vec3::new(s.tile.0 as f32, lo, s.tile.1 as f32);
        let max = min
            + Vec3::new(
                f32::from(s.width),
                height_of(role) + raise,
                f32::from(s.depth),
            );
        if let Some(t) = ray_box(origin, dir, min, max)
            && best.is_none_or(|(b, _)| t < b)
        {
            best = Some((t, s.handle));
        }
    }
    best.map(|(_, h)| h)
}

/// How far along the ray it enters the box (0 when it starts inside), if it
/// does at all.
pub(crate) fn ray_box(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, f32::MAX);
    for k in 0..3 {
        if dir[k].abs() < 1e-9 {
            if origin[k] < min[k] || origin[k] > max[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((min[k] - origin[k]) / dir[k], (max[k] - origin[k]) / dir[k]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (near <= far).then_some(near)
}

/// The north-west tile of a `width` × `depth` footprint centred on `at` as
/// near as whole tiles allow (pass the turned size for a turned building).
pub fn tile_for(at: Vec2, width: u8, depth: u8) -> (i32, i32) {
    (
        (at.x - f32::from(width) / 2.0).round() as i32,
        (at.y - f32::from(depth) / 2.0).round() as i32,
    )
}

/// A refusal in the panel's words.
pub fn why(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::NoBuildings => "There are no buildings here.",
        Refusal::Unknown => "That can't be done here.",
        Refusal::OffMap => "That would hang over the edge of the map.",
        Refusal::Rough => "The ground there is too rough to build on.",
        Refusal::Built => "Another building is in the way.",
        Refusal::Crowded => "A regiment is standing in the way.",
        Refusal::Node => "Workers need room at a seep or vein.",
        Refusal::Tier => "Your tier is too low for that.",
        Refusal::Price => "You can't afford that.",
        Refusal::Busy => "That building is busy.",
        Refusal::Larva => "No larvae are ready.",
        Refusal::Unpowered => "It must stand inside a field of power.",
        Refusal::Cooling => "That power isn't ready again yet.",
        Refusal::NoShrine => "Edicts are cast from a finished Ancestor Shrine.",
        Refusal::Overgrown => "Clear the ground there first.",
        Refusal::NoRoom => "There's no room on the map for more buildings.",
        Refusal::NoVeins => "It grows only where your root-veins reach.",
        Refusal::NoWalkway => {
            "Raise the wall a level (or a gate to a gatehouse) first: only a walkway can be manned."
        }
        Refusal::Crooked => {
            "Too sharp a bend: drawn walls and bridges bend gently, with no corners."
        }
        Refusal::Supply => "You need more supply for that.",
        Refusal::NoChamber => "Evolutions need a finished Chrysalis Chamber.",
        Refusal::NoCorpses => "Too few corpses lie there to raise.",
        Refusal::NoHamlet => "No hamlet near there will hire out: none, or an enemy holds it.",
        Refusal::HeroTaken => "You already have that hero.",
        Refusal::HeroLimit => "One hero a tier: raise your tier for another.",
        Refusal::Locked => "The hero's level hasn't opened that ability yet.",
        Refusal::Stunned => "The hero can't cast while stunned or in a cocoon.",
        Refusal::Unseen => "Aim it at an enemy regiment you can see.",
        Refusal::Sturdy => "Only a regiment below half strength can be foreclosed on.",
        Refusal::Guarded => "Titan-spawn guard this ground: clear their camp first.",
        Refusal::Undammable => {
            "A dam goes straight across one stretch of a river with a ford, no wider than 16 tiles and not near another dam."
        }
        Refusal::Drowns => {
            "Its reservoir would drown a main hall, the Heart, a Shrine or a hamlet."
        }
        Refusal::DamLimit => "No more dams: two each, six on the map.",
        Refusal::Low => "The reservoir must be a third full to open the spillway.",
    }
}

#[cfg(test)]
mod tests;
