//! What the tests of the Conquest economy share.

use gc_fixed::FxVec2;
use gc_sim::economy::SEEP_GRUB;
use gc_sim::scenario::{DRILL_UNITS, NORTH};
use gc_sim::structures::{Armour, Role};
use gc_sim::{
    BuildingStats, Command, NodeSetup, RegimentHandle, Resource, StructureHandle, UnitStats, World,
};

use super::{at, order};

/// Player `player` spawns a regiment of type `unit` at `(x, y)`, facing
/// north.
pub fn spawn(w: &mut World, player: u8, unit: u16, x: i32, y: i32) -> RegimentHandle {
    super::spawn(w, player, unit, x, y, NORTH)
}

/// Two kinds of worker (each file says what they are) and the drill's first
/// unit.
pub fn units() -> [UnitStats; 3] {
    let worker = UnitStats {
        models: 1,
        files: 1,
        turn_rate: 180 * 65_536 / 360,
        ..DRILL_UNITS[0]
    };
    [worker, worker, DRILL_UNITS[0]]
}

/// A square building `side` tiles across, for 60 Grub.
pub fn building(role: Role, armour: Armour, side: u8, hp: u16, flags: u16) -> BuildingStats {
    BuildingStats {
        role,
        tier: 1,
        upgrades_from: None,
        cost_grub: 60,
        cost_marrow: 0,
        build_ticks: 300,
        hp,
        armour,
        width: side,
        depth: side,
        supply: 0,
        flags,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: gc_sim::structures::WallTwist::None,
        trap: gc_sim::structures::Trap::None,
    }
}

/// A full Grub seep at `(x, y)`.
pub fn seep(x: i32, y: i32) -> NodeSetup {
    NodeSetup {
        resource: Resource::Grub,
        at: FxVec2::from_ints(x, y),
        amount: SEEP_GRUB,
    }
}

/// Player 0's Grub.
pub fn grub(w: &World) -> u32 {
    w.bank(0).unwrap().grub
}

/// The building tuning node `node`, as of the last tick.
pub fn tuner_of_node(w: &World, node: u16) -> Option<StructureHandle> {
    w.economy()
        .unwrap()
        .nodes()
        .find(|n| n.index == node)
        .and_then(|n| n.tuner)
}

/// Player 0's regiments of type `unit`.
pub fn count(w: &World, unit: u16) -> usize {
    w.regiments
        .iter()
        .filter(|r| r.owner == 0 && r.unit == unit)
        .count()
}

/// Worker `r` lays a building of type `building` at `(x, y)`.
pub fn lay(
    w: &mut World,
    r: RegimentHandle,
    building: u16,
    x: i16,
    y: i16,
) -> Option<StructureHandle> {
    order(
        w,
        0,
        Command::Build {
            regiment: r,
            building,
            tile: (x, y),
            turn: 0,
        },
    )
    .then(|| at(w, i32::from(x), i32::from(y)).unwrap())
}
