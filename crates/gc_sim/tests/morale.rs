//! Morale: wavering, routing, rallying and shattering.

use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::scenario::{DRILL_UNITS, NORTH};
use gc_sim::{
    Capacities, Command, MatchSetup, MoraleState, PlayerCommand, RegimentHandle, UnitStats, World,
};

const SOUTH: Angle = Angle(0x4000);
/// Drill unit 0: 24 spearmen, morale 60.
const SPEARS: u16 = 0;
/// Drill unit 1: 24 skitterlings, fragile, morale 45.
const SKITTERS: u16 = 1;

fn world_with(units: &[UnitStats]) -> World {
    world_on(units, &[])
}

/// The same, on `nav` (open plane if empty).
fn world_on(units: &[UnitStats], nav: &[u8]) -> World {
    World::new(&MatchSetup {
        seed: 23,
        capacities: Capacities::default(),
        units,
        map_tiles: 256,
        nav,
        teams: &[],
        ground: gc_sim::Ground::FLAT,
        champions: false,
        sky: gc_sim::Sky::STILL,
        // This rule on its own: generals have tests of their own.
        generals: false,
    })
}

fn world() -> World {
    world_with(&DRILL_UNITS)
}

fn spawn(w: &mut World, player: u8, unit: u16, x: i32, y: i32, facing: Angle) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    let stats = w.tick(&[PlayerCommand {
        player,
        command: Command::SpawnRegiment {
            unit,
            position: FxVec2::from_ints(x, y),
            facing,
        },
    }]);
    assert_eq!(stats.commands_applied, 1);
    w.regiments
        .iter()
        .map(|r| r.handle)
        .find(|h| !before.contains(h))
        .unwrap()
}

fn state(w: &World, h: RegimentHandle) -> Option<MoraleState> {
    w.regiments.get(h).map(|r| r.morale)
}

/// Tick until `h` is in `want` (or gone); returns the ticks it took.
fn until(w: &mut World, h: RegimentHandle, want: MoraleState, max_ticks: u32) -> Option<u32> {
    for t in 0..max_ticks {
        match state(w, h) {
            Some(s) if s == want => return Some(t),
            None => return None,
            _ => {}
        }
        w.tick(&[]);
    }
    None
}

fn order(w: &mut World, player: u8, regiment: RegimentHandle, x: i32, y: i32) -> bool {
    let stats = w.tick(&[PlayerCommand {
        player,
        command: Command::MoveTo {
            regiment,
            target: FxVec2::from_ints(x, y),
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            brigade: 0,
        },
    }]);
    stats.commands_applied == 1
}

/// Spearmen (player 0) fight skitterlings (player 1) face to face; the
/// skitterlings break first. Returns (spears, skitterlings).
fn losing_fight(w: &mut World) -> (RegimentHandle, RegimentHandle) {
    let spears = spawn(w, 0, SPEARS, 100, 100, NORTH);
    let skitters = spawn(w, 1, SKITTERS, 100, 97, SOUTH);
    (spears, skitters)
}

#[test]
fn losing_regiments_rout_before_they_are_destroyed() {
    let mut w = world();
    let (_, skitters) = losing_fight(&mut w);
    assert_eq!(state(&w, skitters), Some(MoraleState::Steady));
    let broke = until(&mut w, skitters, MoraleState::Routing, 20 * 120);
    assert!(broke.is_some(), "the skitterlings never broke");
    let r = w.regiments.get(skitters).unwrap();
    assert!(r.models > 0 && !r.engaged, "{r:?}");
    assert!(r.models < 24);
}

#[test]
fn shaken_regiments_waver_first() {
    let mut w = world();
    let (_, skitters) = losing_fight(&mut w);
    assert!(until(&mut w, skitters, MoraleState::Wavering, 20 * 120).is_some());
}

#[test]
fn routing_regiments_ignore_orders_and_run() {
    let mut w = world();
    let (spears, skitters) = losing_fight(&mut w);
    until(&mut w, skitters, MoraleState::Routing, 20 * 120).unwrap();
    assert!(!order(&mut w, 1, skitters, 100, 100));
    // Keep the spearmen from chasing, then watch the skitterlings run.
    let start = w.regiments.get(skitters).unwrap().position;
    assert!(order(&mut w, 0, spears, 100, 120));
    for _ in 0..20 * 3 {
        w.tick(&[]);
    }
    let now = w.regiments.get(skitters).unwrap().position;
    assert!(
        (now - FxVec2::from_ints(100, 120)).length()
            > (start - FxVec2::from_ints(100, 120)).length(),
        "ran from {start:?} to {now:?}"
    );
}

#[test]
fn routers_rally_once_the_enemy_is_gone() {
    let mut w = world();
    let (spears, skitters) = losing_fight(&mut w);
    until(&mut w, skitters, MoraleState::Routing, 20 * 120).unwrap();
    // Send the spearmen far away.
    assert!(order(&mut w, 0, spears, 200, 200));
    let rallied = until(&mut w, skitters, MoraleState::Wavering, 20 * 60);
    assert!(rallied.is_some(), "{:?}", w.regiments.get(skitters));
    // They take orders again, and steady themselves out of the fight.
    assert!(order(&mut w, 1, skitters, 60, 60));
    assert!(until(&mut w, skitters, MoraleState::Steady, 20 * 30).is_some());
}

/// Skitterlings routed twice by spearmen in `w`: shattered.
fn shatter(w: &mut World) -> (RegimentHandle, RegimentHandle) {
    let (spears, skitters) = losing_fight(w);
    until(w, skitters, MoraleState::Routing, 20 * 120).unwrap();
    assert!(order(w, 0, spears, 200, 200));
    until(w, skitters, MoraleState::Wavering, 20 * 60).unwrap();
    // Straight back into the fight while still shaken.
    let stats = w.tick(&[PlayerCommand {
        player: 0,
        command: Command::Attack {
            regiment: spears,
            target: skitters,
        },
    }]);
    assert_eq!(stats.commands_applied, 1);
    assert!(until(w, skitters, MoraleState::Shattered, 20 * 90).is_some());
    (spears, skitters)
}

/// Tougher skitterlings, so the second fight lasts long enough to break
/// them again rather than wipe them out.
fn tough_skitters() -> [UnitStats; DRILL_UNITS.len()] {
    let mut units = DRILL_UNITS;
    units[SKITTERS as usize].hp_per_model = 24;
    units
}

#[test]
fn routing_twice_shatters_a_regiment() {
    let mut w = world_with(&tough_skitters());
    let (spears, skitters) = shatter(&mut w);
    assert!(!order(&mut w, 1, skitters, 60, 60));
    // No rally from shattered, even with the enemy gone; in a Field Battle
    // it stays on the field.
    assert!(order(&mut w, 0, spears, 20, 20) || w.regiments.get(spears).is_none());
    for _ in 0..20 * 30 {
        w.tick(&[]);
    }
    if let Some(r) = w.regiments.get(skitters) {
        assert_eq!(r.morale, MoraleState::Shattered);
    }
}

/// A plain main building.
const HALL: gc_sim::structures::BuildingStats = gc_sim::structures::BuildingStats {
    role: gc_sim::structures::Role::Main,
    tier: 1,
    upgrades_from: None,
    cost_grub: 400,
    cost_marrow: 0,
    build_ticks: 500,
    hp: 3000,
    armour: gc_sim::structures::Armour::Fortified,
    width: 5,
    depth: 5,
    supply: 15,
    flags: 0,
    attack: None,
    field: 0,
    tunes: None,
    links: 0,
    twist: gc_sim::structures::WallTwist::None,
    trap: gc_sim::structures::Trap::None,
};

/// In Conquest a shattered regiment leaves the field once the enemy is
/// gone, so it no longer takes up supply.
#[test]
fn in_conquest_a_shattered_regiment_leaves_the_field() {
    // Conquest wants a map: all open ground.
    let side = 256 * gc_sim::nav::CELLS_PER_TILE as usize;
    let mut w = world_on(&tough_skitters(), &vec![1; side * side]);
    assert!(w.conquest(&gc_sim::ConquestSetup {
        buildings: &[HALL],
        ..gc_sim::ConquestSetup::default()
    }));
    let (spears, skitters) = shatter(&mut w);
    assert!(order(&mut w, 0, spears, 20, 20) || w.regiments.get(spears).is_none());
    for _ in 0..20 * 30 {
        w.tick(&[]);
    }
    assert!(
        w.regiments.get(skitters).is_none(),
        "{:?}",
        state(&w, skitters)
    );
}

/// Hit from behind, a regiment's nerve goes faster than hit in front (it
/// then breaks the moment it is down to its breaking point).
#[test]
fn rear_attacks_spend_nerve_faster() {
    let nerve_after = |from_behind: bool| {
        let mut w = world();
        // Skitterlings face north; spearmen hit them from the front (north)
        // or from behind (south).
        let skitters = spawn(&mut w, 1, SKITTERS, 100, 100, NORTH);
        if from_behind {
            spawn(&mut w, 0, SPEARS, 100, 103, NORTH);
        } else {
            spawn(&mut w, 0, SPEARS, 100, 97, SOUTH);
        }
        for _ in 0..4 * 20 {
            w.tick(&[]);
        }
        w.regiments.get(skitters).unwrap().morale_points
    };
    let front = nerve_after(false);
    let rear = nerve_after(true);
    assert!(rear < front, "rear {rear} points, front {front} points");
}

#[test]
fn a_rout_shakes_friends_nearby() {
    let mut w = world();
    let (_, skitters) = losing_fight(&mut w);
    // A fresh friend of the skitterlings, watching from 10 tiles away.
    let friend = spawn(&mut w, 1, SKITTERS, 110, 90, SOUTH);
    let fresh = w.regiments.get(friend).unwrap().morale_points;
    until(&mut w, skitters, MoraleState::Routing, 20 * 120).unwrap();
    let after = w.regiments.get(friend).unwrap().morale_points;
    assert!(after < fresh, "friend morale {fresh} -> {after}");
}

#[test]
fn fearless_regiments_never_rout() {
    let mut units = DRILL_UNITS;
    units[SKITTERS as usize].morale = 0;
    let mut w = world_with(&units);
    let (_, skitters) = losing_fight(&mut w);
    for _ in 0..20 * 400 {
        match w.regiments.get(skitters) {
            Some(r) => assert!(!r.morale.broken()),
            None => return,
        }
        w.tick(&[]);
    }
    panic!("the fight never ended");
}

#[test]
fn routers_stay_on_the_map() {
    let mut w = world();
    // Skitterlings with their backs to the map's west edge.
    let skitters = spawn(&mut w, 1, SKITTERS, 6, 100, Angle(0));
    spawn(&mut w, 0, SPEARS, 9, 100, Angle(0x8000));
    until(&mut w, skitters, MoraleState::Routing, 20 * 120).unwrap();
    for _ in 0..20 * 20 {
        w.tick(&[]);
        if let Some(r) = w.regiments.get(skitters) {
            assert!(r.position.x >= Fx::ZERO, "{:?}", r.position);
        }
    }
}

/// How far regiment `h` is from (`x`, `y`), in tiles; `None` once gone.
fn off(w: &World, h: RegimentHandle, x: i32, y: i32) -> Option<i32> {
    let r = w.regiments.get(h)?;
    Some((r.position - FxVec2::from_ints(x, y)).length().floor_int())
}

/// An open Conquest map with a hall of player 1's by (`x`, `y`).
fn with_a_hall(x: i16, y: i16) -> World {
    let side = 256 * gc_sim::nav::CELLS_PER_TILE as usize;
    let mut w = world_on(&DRILL_UNITS, &vec![1; side * side]);
    assert!(w.conquest(&gc_sim::ConquestSetup {
        buildings: &[HALL],
        ..gc_sim::ConquestSetup::default()
    }));
    let stats = w.tick(&[PlayerCommand {
        player: 1,
        command: Command::SpawnStructure {
            building: 0,
            tile: (x, y),
            turn: 0,
        },
    }]);
    assert_eq!(stats.commands_applied, 1);
    w
}

/// Broken men make for their nearest hall, however far it is, and rally
/// sooner beside it than out in the open.
#[test]
fn routers_run_home() {
    for (x, y) in [(160, 90), (40, 90), (100, 40)] {
        let mut w = with_a_hall(x, y);
        let (spears, skitters) = losing_fight(&mut w);
        until(&mut w, skitters, MoraleState::Routing, 20 * 120).unwrap();
        let (x, y) = (i32::from(x), i32::from(y));
        let before = off(&w, skitters, x, y).unwrap();
        assert!(order(&mut w, 0, spears, 100, 160));
        let rallied = until(&mut w, skitters, MoraleState::Wavering, 20 * 60);
        assert!(rallied.is_some(), "{:?}", w.regiments.get(skitters));
        let after = off(&w, skitters, x, y).unwrap();
        assert!(
            after + 15 < before,
            "ran from {before} to {after} tiles off"
        );
    }
}

/// With the enemy between them and home they go round him, not into him.
#[test]
fn routers_do_not_run_home_through_the_enemy() {
    let mut w = with_a_hall(98, 170);
    let (spears, skitters) = losing_fight(&mut w);
    until(&mut w, skitters, MoraleState::Routing, 20 * 120).unwrap();
    let from = w.regiments.get(spears).unwrap().position;
    let start = (w.regiments.get(skitters).unwrap().position - from).length();
    assert!(order(&mut w, 0, spears, 100, 100));
    let mut last = start;
    for second in 1..=5 {
        for _ in 0..20 {
            w.tick(&[]);
        }
        let now = (w.regiments.get(skitters).unwrap().position - from).length();
        assert!(now > last, "second {second}: {last:?} to {now:?} off");
        last = now;
    }
}

/// An enemy who stands his ground on their way home does not keep them
/// running for ever: they stay clear of him and rally there.
#[test]
fn routers_rally_with_the_enemy_standing_between_them_and_home() {
    for y in [130, 170] {
        let mut w = with_a_hall(98, y);
        let (spears, skitters) = losing_fight(&mut w);
        until(&mut w, skitters, MoraleState::Routing, 20 * 120).unwrap();
        assert!(order(&mut w, 0, spears, 100, 100));
        let rallied = until(&mut w, skitters, MoraleState::Wavering, 20 * 40);
        assert!(rallied.is_some(), "{:?}", w.regiments.get(skitters));
    }
}

/// In a Field Battle they make for the ground they deployed on.
#[test]
fn routers_in_a_field_battle_run_for_their_own_ground() {
    let mut w = world();
    let zone = |x, y| Command::DeployZone {
        center: FxVec2::from_ints(x, y),
        radius: Fx::from_int(12),
    };
    let pc = |player, command| PlayerCommand { player, command };
    w.tick(&[pc(0, zone(100, 160)), pc(1, zone(160, 97))]);
    w.tick(&[pc(0, Command::Ready), pc(1, Command::Ready)]);
    let (spears, skitters) = losing_fight(&mut w);
    until(&mut w, skitters, MoraleState::Routing, 20 * 120).unwrap();
    let before = off(&w, skitters, 160, 97).unwrap();
    assert!(order(&mut w, 0, spears, 100, 160));
    until(&mut w, skitters, MoraleState::Wavering, 20 * 60).unwrap();
    let after = off(&w, skitters, 160, 97).unwrap();
    assert!(
        after + 15 < before,
        "ran from {before} to {after} tiles off"
    );
}

/// Out of the enemy's reach, men beside their hall rally twice as fast as
/// men in the open.
#[test]
fn routers_rally_sooner_by_their_hall() {
    let wait = |x, y| {
        let mut w = with_a_hall(x, y);
        let (spears, skitters) = losing_fight(&mut w);
        until(&mut w, skitters, MoraleState::Routing, 20 * 120).unwrap();
        assert!(order(&mut w, 0, spears, 100, 200));
        until(&mut w, skitters, MoraleState::Wavering, 20 * 60).unwrap()
    };
    let (by_it, far) = (wait(98, 88), wait(98, 4));
    assert!(by_it + 20 * 3 < far, "{by_it} ticks by it, {far} far off");
}
