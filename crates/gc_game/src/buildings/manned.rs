//! Men on the walls: where they stand, and the ladders against them.

use gc_sim::{StructureView, World};
use glam::Vec2;

use crate::buildings::gates::long_axis;
use crate::buildings::lines::WallLook;
use crate::buildings::looks::Looks;
use crate::buildings::sides::{WallSides, joined_piece, kit_piece};
use crate::buildings::table::Table;
use crate::buildings::{COPING_HEIGHT, centre_of};
use crate::wall_lines::WallLines;

/// How far a ladder's foot stands from the middle of the wall it leans on
/// (half a tile, and a hair more).
pub(super) const LADDER_STANDOFF: f32 = 0.52;

/// How far apart the three ladders against a wall tile stand, in tiles.
pub(super) const LADDER_APART: f32 = 0.9;

/// How high above the ground a man stands on a wall drawn with `look`:
/// its top, and the coping on it if it has one.
pub fn wall_stand_height(look: WallLook) -> f32 {
    look.lift + look.height + look.cap.map_or(0.0, |_| COPING_HEIGHT)
}

/// Where men stand on the wall piece `s`: the middle of its footprint, how
/// high its top is, and for a piece longer than a tile (a gatehouse) the
/// half of its length along it.
pub fn wall_slot(table: &Table, s: &StructureView) -> crate::puppets::WallSlot {
    let long = f32::from(s.width.max(s.depth));
    crate::puppets::WallSlot {
        centre: centre_of(s.tile, s.width, s.depth),
        lift: table.stand_height(s.building, s.open),
        half: if long > 1.0 {
            long_axis(s.width, s.depth) * (long / 2.0)
        } else {
            Vec2::ZERO
        },
    }
}

/// Where men manning wall tile `s` stand: on a kit wall with a walkway (the
/// Ember Stone Wall), on the walkway's deck behind it, inside the fort; on
/// another kit wall, on its runs' top; else as [`wall_slot`] has it, on
/// the tile's piece of the wall as `lines` joins it.
pub fn manned_slot(
    table: &Table,
    looks: Option<&Looks>,
    sides: &mut WallSides<'_>,
    lines: &WallLines,
    s: &StructureView,
) -> crate::puppets::WallSlot {
    let mut slot = wall_slot(table, s);
    let shape = joined_piece(table, lines, s).filter(|_| s.gate.is_none());
    if let Some(shape) = shape {
        slot.centre = (shape.from + shape.to) / 2.0;
    }
    let Some((looks, kit)) = looks.and_then(|l| l.wall_kit_for(s.building).map(|k| (l, k))) else {
        return slot;
    };
    if let Some((deck, back)) = kit.walk() {
        // As the kit is laid.
        let (centre, dir) = match shape {
            Some(shape) => (slot.centre, (shape.to - shape.from).normalize_or(Vec2::X)),
            None => {
                let (centre, dir, _) = kit_piece(s);
                (centre, dir)
            }
        };
        let front = crate::wall_kit::front(dir, sides.out(s, centre, dir));
        slot.centre = centre - front * back;
        slot.lift = deck;
    } else {
        slot.lift = looks.top(kit.run());
    }
    slot
}

/// The places regiment `h`'s soldiers stand on the wall it is manning
/// (see [`World::wall_tiles`]): piece centres, with how high each top is.
/// Empty unless it is on a wall.
pub fn wall_slots<'a>(
    world: &'a World,
    table: &'a Table,
    h: gc_sim::RegimentHandle,
) -> impl Iterator<Item = crate::puppets::WallSlot> + 'a {
    let structures = world.structures();
    world
        .wall_tiles(h)
        .iter()
        .filter_map(move |&t| structures?.get(t))
        .map(move |s| wall_slot(table, &s))
}

/// Where the three ladders against the wall piece regiment `h` climbs go:
/// centre, facing (into the wall) and across unit vector, with the height
/// of the wall there. `from` is where the regiment stands.
pub fn ladder_props(
    world: &World,
    table: &Table,
    h: gc_sim::RegimentHandle,
    from: Vec2,
) -> Option<([Vec2; 3], Vec2, f32)> {
    let slot = wall_slots(world, table, h).next()?;
    ladders_against(&slot, from)
}

/// The ladders for `slot` as `ladder_props` gives them. Against a gatehouse
/// they lean on its long side nearer `from`, spread along its length.
pub(super) fn ladders_against(
    slot: &crate::puppets::WallSlot,
    from: Vec2,
) -> Option<([Vec2; 3], Vec2, f32)> {
    let to_from = from - slot.centre;
    let len = slot.half.length();
    let (out, apart) = if len > 0.0 {
        let side = Vec2::new(-slot.half.y, slot.half.x) / len;
        (
            if side.dot(to_from) >= 0.0 {
                side
            } else {
                -side
            },
            len * 2.0 / 3.0,
        )
    } else {
        (to_from.try_normalize()?, LADDER_APART)
    };
    let facing = -out;
    let across = Vec2::new(-facing.y, facing.x);
    let at = slot.centre + out * LADDER_STANDOFF;
    Some((
        [at - across * apart, at, at + across * apart],
        facing,
        slot.lift,
    ))
}
