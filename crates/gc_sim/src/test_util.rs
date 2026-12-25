//! Helpers the sim's unit tests share: a small open battlefield, orders
//! sent through a tick, and regiments raised on it.

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::FxVec2;

use crate::nav::CELLS_PER_TILE;
use crate::scenario::NORTH;
use crate::{
    Capacities, Command, Ground, MatchSetup, PlayerCommand, RegimentHandle, UnitStats, World,
};

/// The side of [`world`]'s map, in tiles.
pub(crate) const MAP: u32 = 128;

/// A flat, open [`MAP`]-tile battlefield with room for 16 regiments of
/// `units`.
pub(crate) fn world(units: &[UnitStats]) -> World {
    let side = (MAP as usize) * CELLS_PER_TILE as usize;
    let nav = vec![1u8; side * side];
    World::new(&MatchSetup {
        seed: 3,
        capacities: Capacities { regiments: 16 },
        units,
        map_tiles: MAP,
        nav: &nav,
        teams: &[],
        ground: Ground::FLAT,
        champions: false,
        sky: crate::Sky::STILL,
        generals: false,
    })
}

/// `player` gives `command` in a tick of its own: whether it was applied.
pub(crate) fn order(w: &mut World, player: u8, command: Command) -> bool {
    w.tick(&[PlayerCommand { player, command }])
        .commands_applied
        == 1
}

/// A regiment of `unit` raised for `player` at (`x`, `y`), facing north.
pub(crate) fn spawn(w: &mut World, player: u8, unit: u16, x: i32, y: i32) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    let command = Command::SpawnRegiment {
        unit,
        position: FxVec2::from_ints(x, y),
        facing: NORTH,
    };
    assert!(order(w, player, command));
    (w.regiments.iter().map(|r| r.handle))
        .find(|h| !before.contains(h))
        .unwrap()
}

/// The buildings of [`conquest`]: a main building, and a hall that trains.
pub(crate) const HALL: u16 = 0;
pub(crate) const BARRACKS: u16 = 1;

/// A flat, open Conquest match of `units`, for two players with plenty in
/// store. Each has a finished [`HALL`], player 0's at (10, 10) and player
/// 1's at (110, 110).
pub(crate) fn conquest(units: &[(UnitStats, crate::ConquestUnit)]) -> World {
    use crate::structures::{Armour, Role, Trap, WallTwist};
    let stats: Vec<_> = units.iter().map(|u| u.0).collect();
    let costs: Vec<_> = units.iter().map(|u| u.1).collect();
    let mut w = world(&stats);
    let hall = crate::BuildingStats {
        role: Role::Main,
        tier: 1,
        upgrades_from: None,
        cost_grub: 100,
        cost_marrow: 0,
        build_ticks: 40,
        hp: 3000,
        armour: Armour::Fortified,
        width: 4,
        depth: 4,
        supply: 60,
        flags: 0,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: WallTwist::None,
        trap: Trap::None,
    };
    let barracks = crate::BuildingStats {
        role: Role::Production,
        supply: 0,
        ..hall
    };
    let mut start = [(0, 0); crate::MAX_PARTIES];
    start[..2].fill((5000, 1000));
    assert!(w.conquest(&crate::ConquestSetup {
        buildings: &[hall, barracks],
        units: &costs,
        structures: 64,
        start,
        ..crate::ConquestSetup::default()
    }));
    for (player, tile) in [(0, (10, 10)), (1, (110, 110))] {
        let command = Command::SpawnStructure {
            building: HALL,
            tile,
            turn: 0,
        };
        assert!(order(&mut w, player, command));
    }
    w
}

/// Play `w` on for `s` seconds.
pub(crate) fn seconds(w: &mut World, s: u32) {
    for _ in 0..s * crate::TICKS_PER_SECOND {
        w.tick(&[]);
    }
}
