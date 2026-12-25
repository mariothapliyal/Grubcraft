//! Walls that weaken in steps, and two ranks on a wide one
//! (docs/26-fortifications.md, "Walls weaken in steps" and "Two ranks on a
//! wide wall").

use gc_fixed::Angle;
use gc_fixed::{Fx, FxVec2};
use gc_sim::breaches::Wear;
use gc_sim::nav::CELLS_PER_TILE;
use gc_sim::scenario::{DRILL_UNITS, NORTH};
use gc_sim::structures::Breaker;
use gc_sim::structures::{Armour, LINE, Refusal, Role, TowerAttack};
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, ConquestUnit, Cover, Ground, Growth,
    MAX_PARTIES, MatchSetup, Meter, PlayerCommand, PowerEffect, PowerStats, RegimentHandle,
    RegimentView, StructureHandle, TICKS_PER_SECOND, UnitStats, World,
};

const WORKER: u16 = 0;
const FOOT: u16 = 1;
const ARCHERS: u16 = 2;
const PALISADE: u16 = 0;
const HALL: u16 = 1;
const STONE: u16 = 2;
const TOWER: u16 = 3;
const CASTLE: u16 = 4;
const HEAVY: u16 = 3;
const SAPPERS: u16 = 4;
const MAP: u32 = 64;
/// The wall's column: [`STONE`] tiles from y = 10 to 39, facing east.
const WALL_X: i32 = 20;

/// Phase Shift, to a tower and for nothing.
const SHIFT: PowerStats = PowerStats {
    tier: 1,
    cost: 0,
    meter: Meter::Resonance,
    cooldown_ticks: 0,
    duration_ticks: 0,
    effect: PowerEffect::Shift { to: TOWER },
};

/// Open ground; each side has a hall, and side 0 has a stone wall down
/// x = [`WALL_X`] from y = 10 to 39 and a palisade tile at (10, 50).
fn world() -> World {
    let side = (MAP as i32 * CELLS_PER_TILE) as usize;
    let nav = vec![1u8; side * side];
    let n = MAP as usize;
    let cover = vec![Cover::Open as u8; n * n];
    let growth = vec![Growth::Open as u8; n * n];
    let worker = UnitStats {
        models: 1,
        files: 1,
        ..DRILL_UNITS[0]
    };
    let mut w = World::new(&MatchSetup {
        seed: 7,
        capacities: Capacities { regiments: 16 },
        units: &[
            worker,
            DRILL_UNITS[0],
            DRILL_UNITS[2],
            UnitStats {
                mass: gc_sim::Mass::Heavy,
                ..DRILL_UNITS[0]
            },
            DRILL_UNITS[0],
        ],
        map_tiles: MAP,
        nav: &nav,
        teams: &[],
        ground: Ground {
            heights: &[],
            water_level: 0,
            cover: &cover,
            growth: &growth,
            footing: &[],
            flow: &[],
            water_levels: &[],
        },
        champions: false,
        sky: gc_sim::Sky::STILL,
        generals: false,
    });
    let palisade = BuildingStats {
        role: Role::Wall,
        tier: 1,
        upgrades_from: None,
        cost_grub: 10,
        cost_marrow: 0,
        build_ticks: 40,
        hp: 250,
        armour: Armour::Fortified,
        width: 1,
        depth: 1,
        supply: 0,
        flags: LINE,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: gc_sim::structures::WallTwist::None,
        trap: gc_sim::structures::Trap::None,
    };
    let soldier = ConquestUnit {
        mans_walls: true,
        ..ConquestUnit::default()
    };
    assert!(w.conquest(&ConquestSetup {
        buildings: &[
            palisade,
            BuildingStats {
                role: Role::Main,
                width: 3,
                depth: 3,
                flags: 0,
                ..palisade
            },
            BuildingStats {
                upgrades_from: Some(PALISADE),
                hp: 625,
                ..palisade
            },
            BuildingStats {
                role: Role::Defence,
                width: 2,
                depth: 2,
                flags: 0,
                attack: Some(TowerAttack {
                    range: Fx::from_int(1),
                    damage: 1,
                    reload_ticks: 20,
                    shots: 1,
                    shot: gc_sim::structures::TowerShot::Arrows,
                    quirk: gc_sim::structures::Quirk::None,
                }),
                ..palisade
            },
            BuildingStats {
                upgrades_from: Some(STONE),
                hp: 1000,
                ..palisade
            },
        ],
        units: &[
            ConquestUnit {
                worker: true,
                ..ConquestUnit::default()
            },
            soldier,
            soldier,
            ConquestUnit::default(),
            ConquestUnit {
                breaker: Breaker::Siege,
                ..ConquestUnit::default()
            },
        ],
        structures: 1024,
        powers: &[SHIFT],
        meters: [Meter::Resonance; MAX_PARTIES],
        ..ConquestSetup::default()
    }));
    for (player, tile) in [(0, (2, 2)), (1, (58, 58))] {
        spawn_structure(&mut w, player, HALL, tile);
    }
    for y in 10..40 {
        spawn_structure(&mut w, 0, STONE, (WALL_X as i16, y));
    }
    // The rest of the way across is shut.
    for y in (0..10).chain(40..64) {
        spawn_structure(&mut w, 0, CASTLE, (WALL_X as i16, y));
    }
    spawn_structure(&mut w, 0, PALISADE, (10, 50));
    w
}

fn order(w: &mut World, player: u8, command: Command) -> bool {
    w.tick(&[PlayerCommand { player, command }])
        .commands_applied
        == 1
}

fn spawn_structure(w: &mut World, player: u8, building: u16, tile: (i16, i16)) {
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

fn spawn(w: &mut World, player: u8, unit: u16, x: i32, y: i32) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    assert!(order(
        w,
        player,
        Command::SpawnRegiment {
            unit,
            position: FxVec2::from_ints(x, y),
            facing: if player == 0 { NORTH } else { Angle(0x4000) },
        }
    ));
    (w.regiments.iter().map(|r| r.handle))
        .find(|h| !before.contains(h))
        .unwrap()
}

fn tile(w: &World, at: (i32, i32)) -> StructureHandle {
    let s = w.structures().unwrap();
    s.iter().find(|v| v.tile == at).unwrap().handle
}

fn view(w: &World, h: RegimentHandle) -> Option<RegimentView> {
    w.regiments.iter().find(|r| r.handle == h)
}

fn man(w: &mut World, player: u8, r: RegimentHandle, at: (i32, i32)) -> bool {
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

/// Tick until `r` is on the wall, failing after a minute.
fn climb(w: &mut World, r: RegimentHandle) {
    for _ in 0..60 * TICKS_PER_SECOND {
        if view(w, r).unwrap().on_wall {
            return;
        }
        w.tick(&[]);
    }
    panic!("it never got onto the wall");
}

fn move_to(w: &mut World, player: u8, r: RegimentHandle, x: i32, y: i32) -> bool {
    order(
        w,
        player,
        Command::MoveTo {
            regiment: r,
            target: FxVec2::from_ints(x, y),
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            brigade: 0,
        },
    )
}

fn wear(w: &World, at: (i32, i32)) -> Wear {
    let s = w.structures().unwrap();
    s.iter().find(|v| v.tile == at).map(|v| v.wear).unwrap()
}

/// Sappers of side 1 beat wall tile `at` until it is worn to `to`, then
/// stop and are gone.
fn wear_to(w: &mut World, at: (i32, i32), to: Wear) {
    let r = spawn(w, 1, SAPPERS, WALL_X + 3, at.1);
    let target = tile(w, at);
    assert!(order(
        w,
        1,
        Command::AttackStructure {
            regiment: r,
            structure: target,
        }
    ));
    for _ in 0..200 * TICKS_PER_SECOND {
        if wear(w, at) == to {
            assert!(order(w, 1, Command::RemoveRegiment { regiment: r }));
            return;
        }
        w.tick(&[]);
    }
    panic!("never {to:?}: {:?}", wear(w, at));
}

fn run(w: &mut World, seconds: u32) {
    for _ in 0..seconds * TICKS_PER_SECOND {
        w.tick(&[]);
    }
}

#[test]
fn foot_squeeze_through_a_gap_that_the_heavy_cant() {
    let mut w = world();
    let at = (WALL_X, 24);
    let middle = FxVec2::new(Fx::from_ratio(2 * WALL_X + 1, 2), Fx::from_ratio(49, 2));
    wear_to(&mut w, at, Wear::Cracked);
    assert!(!w.nav().walkable(1, middle));
    wear_to(&mut w, at, Wear::Bare);
    assert!(!w.nav().walkable(1, middle));
    wear_to(&mut w, at, Wear::Gap);
    assert!(w.nav().walkable(1, middle), "open to foot");
    let foot = spawn(&mut w, 1, FOOT, 26, 24);
    let heavy = spawn(&mut w, 1, HEAVY, 26, 32);
    assert!(move_to(&mut w, 1, foot, 10, 24));
    assert!(move_to(&mut w, 1, heavy, 10, 30));
    run(&mut w, 40);
    let x = |w: &World, r| view(w, r).unwrap().position.x;
    assert!(x(&w, foot) < Fx::from_int(WALL_X - 2), "{:?}", x(&w, foot));
    assert!(x(&w, heavy) > Fx::from_int(WALL_X), "{:?}", x(&w, heavy));
    // Down altogether, it is open to all.
    let last = tile(&w, at);
    assert!(order(
        &mut w,
        0,
        Command::RemoveStructure { structure: last }
    ));
    assert!(move_to(&mut w, 1, heavy, 10, 30));
    run(&mut w, 40);
    assert!(x(&w, heavy) < Fx::from_int(WALL_X), "{:?}", x(&w, heavy));
}

#[test]
fn a_gap_mended_is_a_wall_again() {
    let mut w = world();
    let at = (WALL_X, 24);
    let middle = FxVec2::new(Fx::from_ratio(2 * WALL_X + 1, 2), Fx::from_ratio(49, 2));
    // How long a worker takes, with an enemy close by or none.
    let mut took = [0, 0];
    for (n, foe) in [(0, false), (1, true)] {
        wear_to(&mut w, at, Wear::Gap);
        let worker = spawn(&mut w, 0, WORKER, 17, 24);
        if foe {
            // (One that leaves it be.)
            spawn(&mut w, 1, WORKER, 27, 24);
        }
        let structure = tile(&w, at);
        assert!(order(
            &mut w,
            0,
            Command::Construct {
                regiment: worker,
                structure,
            }
        ));
        let from = w.tick_count();
        while w.nav().walkable(1, middle) {
            w.tick(&[]);
            assert!(w.tick_count() - from < 200 * TICKS_PER_SECOND);
        }
        took[n] = w.tick_count() - from;
        assert_eq!(wear(&w, at), Wear::Bare);
        assert!(order(
            &mut w,
            0,
            Command::RemoveRegiment { regiment: worker }
        ));
    }
    assert!(took[1] > took[0] + 80, "slowly under fire: {took:?}");
}

#[test]
fn those_on_a_wall_draw_in_from_a_gap_and_a_bare_one_covers_them_less() {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 14, 24);
    assert!(man(&mut w, 0, ours, (WALL_X, 24)));
    climb(&mut w, ours);
    let hold = Command::Hold {
        regiment: ours,
        on: true,
    };
    assert!(order(&mut w, 0, hold));
    let held = w.wall_tiles(ours).len();
    wear_to(&mut w, (WALL_X, 24), Wear::Gap);
    run(&mut w, 1);
    let v = view(&w, ours).unwrap();
    assert!(v.on_wall, "it stays up on the longer side");
    assert!(v.hold, "and goes on holding");
    let now = w.wall_tiles(ours);
    assert!(!now.contains(&tile(&w, (WALL_X, 24))));
    assert!(
        now.len() < held && now.len() >= held / 2 - 1,
        "{}",
        now.len()
    );
    assert_eq!(
        w.man_check(ours, tile(&w, (WALL_X, 24))),
        Err(Refusal::NoWalkway)
    );
}

#[test]
fn on_a_wide_wall_shooters_stand_behind_the_front_rank() {
    let mut w = world();
    let front = spawn(&mut w, 0, FOOT, 14, 45);
    let rear = spawn(&mut w, 0, ARCHERS, 14, 50);
    assert!(man(&mut w, 0, front, (WALL_X, 50)));
    climb(&mut w, front);
    assert!(man(&mut w, 0, rear, (WALL_X, 50)));
    climb(&mut w, rear);
    let theirs = w.wall_tiles(front).to_vec();
    let shared = (w.wall_tiles(rear).iter()).filter(|t| theirs.contains(t));
    assert_eq!(
        shared.count(),
        w.wall_tiles(rear).len(),
        "on the same tiles"
    );
    let x = |r| view(&w, r).unwrap().position.x;
    assert!(x(front) > x(rear), "spears at the parapet");
    // A second of the same kind finds no room among them.
    let more = spawn(&mut w, 0, FOOT, 14, 52);
    assert!(man(&mut w, 0, more, (WALL_X, 50)));
    climb(&mut w, more);
    assert!(w.wall_tiles(more).iter().all(|t| !theirs.contains(t)));
}
