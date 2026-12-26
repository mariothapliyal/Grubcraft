//! What the tests of walls and sieges share: player 0 attacks from the
//! south, and every other side faces it.

use gc_fixed::Angle;
use gc_sim::scenario::NORTH;
use gc_sim::{Command, RegimentHandle, StructureHandle, World};

use super::order;

/// Player `player` spawns a regiment of type `unit` at `(x, y)`, facing its
/// foe.
pub fn spawn(w: &mut World, player: u8, unit: u16, x: i32, y: i32) -> RegimentHandle {
    let facing = if player == 0 { NORTH } else { Angle(0x4000) };
    super::spawn(w, player, unit, x, y, facing)
}

/// The building on the tile `at`.
pub fn tile(w: &World, at: (i32, i32)) -> StructureHandle {
    super::at(w, at.0, at.1).unwrap()
}

/// Regiment `r` is sent up onto the wall at `at`.
pub fn man(w: &mut World, player: u8, r: RegimentHandle, at: (i32, i32)) -> bool {
    let structure = tile(w, at);
    order(
        w,
        player,
        Command::ManWall {
            regiment: r,
            structure,
        },
    )
}

/// Regiment `regiment` is sent to `(x, y)`.
pub fn move_to(w: &mut World, player: u8, regiment: RegimentHandle, x: i32, y: i32) -> bool {
    order(w, player, super::move_to(regiment, x, y))
}
