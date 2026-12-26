//! What the tests of the rules share: giving an order, putting a regiment or
//! a building on the field, running the clock and reading a regiment back.
//! Each test file takes the ones it needs.

#![allow(dead_code, reason = "each test file uses its own few")]

pub mod conquest;
pub mod walls;

use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::scenario::DRILL_UNITS;
use gc_sim::{
    Command, PlayerCommand, RegimentHandle, RegimentView, StructureHandle, TICKS_PER_SECOND,
    UnitStats, World,
};

/// Player `player` gives `command`; whether it was carried out.
pub fn order(w: &mut World, player: u8, command: Command) -> bool {
    w.tick(&[PlayerCommand { player, command }])
        .commands_applied
        == 1
}

/// An order for `regiment` to go to `(x, y)`.
pub fn move_to(regiment: RegimentHandle, x: i32, y: i32) -> Command {
    Command::MoveTo {
        regiment,
        target: FxVec2::from_ints(x, y),
        facing: None,
        files: 0,
        pace: Fx::ZERO,
        brigade: 0,
    }
}

/// Runs `w` for `ticks`.
pub fn run(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.tick(&[]);
    }
}

/// Ticks until `done`, up to `most`.
pub fn until(w: &mut World, most: u32, done: impl Fn(&World) -> bool) -> u32 {
    for t in 1..=most {
        w.tick(&[]);
        if done(w) {
            return t;
        }
    }
    panic!("not done in {most} ticks");
}

/// Runs `w` for `s` seconds.
pub fn seconds(w: &mut World, s: u32) {
    run(w, s * TICKS_PER_SECOND);
}

/// Player `player` spawns a regiment of type `unit` at `(x, y)`.
pub fn spawn(
    w: &mut World,
    player: u8,
    unit: u16,
    x: i32,
    y: i32,
    facing: Angle,
) -> RegimentHandle {
    spawn_at(w, player, unit, FxVec2::from_ints(x, y), facing)
}

/// Player `player` spawns a regiment of type `unit` at `position`.
pub fn spawn_at(
    w: &mut World,
    player: u8,
    unit: u16,
    position: FxVec2,
    facing: Angle,
) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    assert!(order(
        w,
        player,
        Command::SpawnRegiment {
            unit,
            position,
            facing,
        }
    ));
    (w.regiments.iter().map(|r| r.handle))
        .find(|h| !before.contains(h))
        .unwrap()
}

/// Sends `regiment` to `(x, y)` at `pace` (zero for its own speed); whether
/// the order was taken.
pub fn march(
    w: &mut World,
    player: u8,
    regiment: RegimentHandle,
    x: i32,
    y: i32,
    pace: Fx,
) -> bool {
    order(
        w,
        player,
        Command::MoveTo {
            regiment,
            target: FxVec2::from_ints(x, y),
            facing: None,
            files: 0,
            pace,
            brigade: 0,
        },
    )
}

/// Hit points a regiment has left.
pub fn hp(w: &World, h: RegimentHandle) -> u32 {
    w.regiments
        .model_hp(h)
        .map_or(0, |hp| hp.iter().copied().map(u32::from).sum())
}

/// The regiment `h`, as it is now.
pub fn view(w: &World, h: RegimentHandle) -> RegimentView {
    w.regiments.get(h).unwrap()
}

/// Where regiment `h` stands.
pub fn position(w: &World, h: RegimentHandle) -> FxVec2 {
    view(w, h).position
}

/// The middle of the `n`th tile, along one side of the map.
pub fn tile(n: i32) -> Fx {
    Fx::from_int(n) + Fx::HALF
}

/// The drill's units with morale switched off (they never rout), so a test
/// measures the fighting alone; tests/morale.rs covers breaking.
pub fn fearless() -> [UnitStats; 4] {
    DRILL_UNITS.map(|u| UnitStats { morale: 0, ..u })
}

/// Player `player` puts up a finished building with its north-west tile at
/// `tile`.
pub fn spawn_structure(w: &mut World, player: u8, building: u16, tile: (i16, i16)) {
    assert!(order(
        w,
        player,
        Command::SpawnStructure {
            building,
            tile,
            turn: 0,
        }
    ));
}

/// The building with its north-west tile at `(x, y)`.
pub fn at(w: &World, x: i32, y: i32) -> Option<StructureHandle> {
    w.structures()?
        .iter()
        .find(|v| v.tile == (x, y))
        .map(|v| v.handle)
}

/// As [`spawn_structure`], giving the building's handle.
pub fn put_up(w: &mut World, player: u8, building: u16, x: i16, y: i16) -> StructureHandle {
    spawn_structure(w, player, building, (x, y));
    at(w, i32::from(x), i32::from(y)).unwrap()
}
