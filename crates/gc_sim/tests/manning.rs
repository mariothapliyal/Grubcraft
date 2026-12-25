//! Manning the walls (docs/26-fortifications.md, "Manning the walls"): a
//! regiment climbs onto its side's wall of level 2 or 3, holds the walkway
//! out of reach of melee from the ground, shoots further from it and is
//! covered by it, and comes down when ordered off or when the wall falls
//! under it.

use gc_fixed::Angle;
use gc_fixed::{Fx, FxVec2};
use gc_sim::nav::CELLS_PER_TILE;
use gc_sim::scenario::{DRILL_UNITS, NORTH};
use gc_sim::structures::{Armour, LINE, Refusal, Role, TowerAttack};
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, ConquestUnit, Cover, Formation, Ground,
    Growth, MAX_PARTIES, MatchSetup, Meter, PlayerCommand, PowerEffect, PowerStats, PowerTarget,
    RegimentHandle, RegimentView, StructureHandle, TICKS_PER_SECOND, UnitStats, World,
};

const WORKER: u16 = 0;
const FOOT: u16 = 1;
const ARCHERS: u16 = 2;
const PALISADE: u16 = 0;
const HALL: u16 = 1;
const STONE: u16 = 2;
const TOWER: u16 = 3;
const GATE: u16 = 4;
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
        units: &[worker, DRILL_UNITS[0], DRILL_UNITS[2]],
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
                depth: 2,
                hp: 625,
                flags: gc_sim::structures::GATE,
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

/// Hit points left in regiment `h`, every soldier together.
fn hp(w: &World, h: RegimentHandle) -> u32 {
    w.regiments
        .model_hp(h)
        .map_or(0, |hp| hp.iter().map(|&v| u32::from(v)).sum())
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

#[test]
fn only_foot_on_a_walkway_of_their_own_may_man_it() {
    let mut w = world();
    let foot = spawn(&mut w, 0, FOOT, 14, 20);
    let worker = spawn(&mut w, 0, WORKER, 14, 24);
    let theirs = spawn(&mut w, 1, FOOT, 30, 20);
    let stone = tile(&w, (WALL_X, 20));
    let palisade = tile(&w, (10, 50));
    assert_eq!(w.man_check(foot, palisade), Err(Refusal::NoWalkway));
    assert_eq!(w.man_check(worker, stone), Err(Refusal::Unknown));
    assert_eq!(w.man_check(theirs, stone), Err(Refusal::Unknown));
    assert_eq!(w.man_check(foot, stone), Ok(()));
    assert!(!man(&mut w, 0, worker, (WALL_X, 20)));
    assert!(!man(&mut w, 1, theirs, (WALL_X, 20)));
    assert!(man(&mut w, 0, foot, (WALL_X, 20)));
}

#[test]
fn a_regiment_climbs_and_holds_a_stretch_of_walkway_one_man_a_tile() {
    let mut w = world();
    let a = spawn(&mut w, 0, FOOT, 14, 24);
    let b = spawn(&mut w, 0, FOOT, 14, 34);
    assert!(man(&mut w, 0, a, (WALL_X, 24)));
    climb(&mut w, a);
    let held: Vec<_> = w.wall_tiles(a).to_vec();
    // Twenty-four soldiers, a tile each, starting where it was sent.
    assert_eq!(held.len(), 24);
    assert_eq!(held[0], tile(&w, (WALL_X, 24)));
    let p = view(&w, a).unwrap().position;
    assert!((p.x - Fx::from_ratio(41, 2)).abs() < Fx::ONE, "{p:?}");
    // The second takes the six tiles left, none of the first's.
    assert!(man(&mut w, 0, b, (WALL_X, 34)));
    climb(&mut w, b);
    let more = w.wall_tiles(b).to_vec();
    assert_eq!(more.len(), 6);
    assert!(more.iter().all(|t| !held.contains(t)));
    // Up there the wall holds them: neither drifts.
    for _ in 0..5 * TICKS_PER_SECOND {
        w.tick(&[]);
    }
    assert_eq!(view(&w, a).unwrap().position, p);
}

/// Phase Shift `r` to the tower at `to`; whether it was done.
fn shift(w: &mut World, r: RegimentHandle, to: StructureHandle) -> bool {
    let target = PowerTarget::Shift { regiment: r, to };
    order(w, 0, Command::UsePower { power: 0, target })
}

#[test]
fn a_regiment_shifted_off_the_wall_stands_on_the_ground_where_it_was_sent() {
    let mut w = world();
    spawn_structure(&mut w, 0, TOWER, (50, 30));
    let tower = tile(&w, (50, 30));
    let a = spawn(&mut w, 0, FOOT, 14, 24);
    let files = view(&w, a).unwrap().files;
    assert!(man(&mut w, 0, a, (WALL_X, 24)));
    climb(&mut w, a);
    assert!(shift(&mut w, a, tower));
    let near = |w: &World| {
        let d = view(w, a).unwrap().position - FxVec2::from_ints(51, 31);
        d.length() < Fx::from_int(12)
    };
    let r = view(&w, a).unwrap();
    assert!(!r.on_wall && near(&w), "{r:?}");
    assert_eq!(r.files, files, "in the shape it climbed in");
    assert!(w.wall_tiles(a).is_empty());
    // Its next order starts from there, and a foe can come to blows with it.
    assert!(move_to(&mut w, 0, a, 51, 40));
    assert!(near(&w));
    let foe = spawn(&mut w, 1, FOOT, 51, 50);
    let attack = Command::Attack {
        regiment: foe,
        target: a,
    };
    assert!(order(&mut w, 1, attack));
    for _ in 0..20 * TICKS_PER_SECOND {
        w.tick(&[]);
        if view(&w, a).is_some_and(|r| r.engaged) {
            return;
        }
    }
    panic!("no foe could strike it: {:?}", view(&w, a));
}

#[test]
fn a_regiment_shifted_on_its_way_up_stays_where_it_was_sent() {
    let mut w = world();
    let mut up = 0;
    let a = spawn(&mut w, 0, FOOT, 14, 24);
    assert!(man(&mut w, 0, a, (WALL_X, 24)));
    while !view(&w, a).unwrap().on_wall {
        w.tick(&[]);
        up += 1;
    }
    // On the way to the wall, and at every stage of the climb.
    for ticks in (0..up).step_by(8).chain([up - 1]) {
        let mut w = world();
        spawn_structure(&mut w, 0, TOWER, (50, 30));
        let tower = tile(&w, (50, 30));
        let a = spawn(&mut w, 0, FOOT, 14, 24);
        assert!(man(&mut w, 0, a, (WALL_X, 24)));
        for _ in 0..ticks {
            w.tick(&[]);
        }
        assert!(shift(&mut w, a, tower));
        for _ in 0..2 * up {
            w.tick(&[]);
        }
        let r = view(&w, a).unwrap();
        let off = (r.position - FxVec2::from_ints(51, 31)).length();
        assert!(!r.on_wall && off < Fx::from_int(12), "after {ticks}: {r:?}");
    }
}

#[test]
fn melee_from_the_ground_cant_reach_a_regiment_on_the_wall() {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 14, 24);
    assert!(man(&mut w, 0, ours, (WALL_X, 24)));
    climb(&mut w, ours);
    let models = view(&w, ours).unwrap().models;
    let theirs = spawn(&mut w, 1, FOOT, 24, 24);
    assert!(order(
        &mut w,
        1,
        Command::Attack {
            regiment: theirs,
            target: ours,
        }
    ));
    for _ in 0..20 * TICKS_PER_SECOND {
        w.tick(&[]);
        assert!(!view(&w, ours).unwrap().engaged);
        assert!(!view(&w, theirs).unwrap().engaged);
    }
    assert_eq!(view(&w, ours).unwrap().models, models);
}

/// How many of an enemy regiment of foot standing `gap` tiles east of
/// side 0's archers lose in `seconds`, the archers on the wall or not.
fn shot_at_from(on_wall: bool, gap: i32, seconds: u32) -> u16 {
    let mut w = world();
    let archers = spawn(&mut w, 0, ARCHERS, 16, 24);
    if on_wall {
        assert!(man(&mut w, 0, archers, (WALL_X, 24)));
        climb(&mut w, archers);
    } else {
        assert!(move_to(&mut w, 0, archers, WALL_X - 2, 24));
        for _ in 0..20 * TICKS_PER_SECOND {
            w.tick(&[]);
        }
    }
    let x = view(&w, archers).unwrap().position.x;
    let x = (x + Fx::from_int(gap)).floor_int();
    let theirs = spawn(&mut w, 1, FOOT, x, 24);
    let before = view(&w, theirs).unwrap().models;
    for _ in 0..seconds * TICKS_PER_SECOND {
        w.tick(&[]);
    }
    before - view(&w, theirs).map_or(0, |v| v.models)
}

#[test]
fn archers_on_a_wall_shoot_further() {
    // Range 25 on the ground; 30 up on the wall.
    assert_eq!(shot_at_from(false, 28, 20), 0);
    assert!(shot_at_from(true, 28, 20) > 0);
}

/// How many hit points side 0's foot, on the wall or by it, lose in
/// `seconds` to enemy archers 15 tiles east.
fn shot_from(on_wall: bool, seconds: u32) -> u32 {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 16, 24);
    if on_wall {
        assert!(man(&mut w, 0, ours, (WALL_X, 24)));
        climb(&mut w, ours);
    }
    let theirs = spawn(&mut w, 1, ARCHERS, 36, 24);
    let before = hp(&w, ours);
    for _ in 0..seconds * TICKS_PER_SECOND {
        w.tick(&[]);
    }
    assert!(view(&w, theirs).is_some());
    before - hp(&w, ours)
}

#[test]
fn the_wall_covers_those_on_it_from_arrows() {
    let (up, down) = (shot_from(true, 30), shot_from(false, 30));
    assert!(down > 0);
    assert!(up * 4 < down * 3, "on the wall {up}, on the ground {down}");
}

#[test]
fn any_other_order_brings_it_down_at_its_foot() {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 14, 24);
    assert!(man(&mut w, 0, ours, (WALL_X, 24)));
    climb(&mut w, ours);
    assert!(move_to(&mut w, 0, ours, 10, 24));
    let v = view(&w, ours).unwrap();
    assert!(!v.on_wall);
    assert!(w.wall_tiles(ours).is_empty());
    // Down on the side it climbed from, and walking away.
    assert!(v.position.x < Fx::from_int(WALL_X), "{:?}", v.position);
    for _ in 0..20 * TICKS_PER_SECOND {
        w.tick(&[]);
    }
    let p = view(&w, ours).unwrap().position;
    assert!(
        (p - FxVec2::from_ints(10, 24)).length() < Fx::from_int(2),
        "{p:?}"
    );
}

#[test]
fn when_a_tile_it_holds_falls_it_comes_down_into_the_breach() {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 14, 24);
    assert!(man(&mut w, 0, ours, (WALL_X, 24)));
    climb(&mut w, ours);
    let before = hp(&w, ours);
    let models = view(&w, ours).unwrap().models;
    let gone = tile(&w, (WALL_X, 26));
    assert!(order(
        &mut w,
        0,
        Command::RemoveStructure { structure: gone }
    ));
    let v = view(&w, ours).unwrap();
    assert!(!v.on_wall);
    assert!(v.disorder > 0);
    assert!(hp(&w, ours) < before);
    // Hurt by the fall, not killed.
    assert_eq!(v.models, models);
    // Down in the gap.
    assert!(
        (v.position.y - Fx::from_int(26)).abs() < Fx::from_int(3),
        "{:?}",
        v.position
    );
}

/// Ticks side 0's foot, standing at (14, 23), takes to get onto the wall
/// sent to tile (WALL_X, 30), with or without a tower joined to the wall
/// beside it.
fn time_to_climb(tower: bool) -> u32 {
    let mut w = world();
    if tower {
        spawn_structure(&mut w, 0, TOWER, ((WALL_X - 2) as i16, 22));
    }
    let ours = spawn(&mut w, 0, FOOT, 14, 23);
    assert!(man(&mut w, 0, ours, (WALL_X, 30)));
    for t in 0..60 * TICKS_PER_SECOND {
        if view(&w, ours).unwrap().on_wall {
            return t;
        }
        w.tick(&[]);
    }
    panic!("it never got onto the wall");
}

#[test]
fn a_tower_joined_to_the_wall_is_its_stair() {
    // Without the tower it walks to an end of the wall (13 tiles off);
    // with it, it climbs at the tower beside it.
    let (by_tower, by_end) = (time_to_climb(true), time_to_climb(false));
    assert!(
        by_tower + TICKS_PER_SECOND < by_end,
        "by the tower {by_tower} ticks, at the end {by_end}"
    );
}

#[test]
fn up_there_it_faces_out_away_from_where_it_was_sent_from() {
    let mut w = world();
    // Climbing at the tower on the wall's own line still faces it east.
    spawn_structure(&mut w, 0, TOWER, ((WALL_X - 2) as i16, 22));
    let ours = spawn(&mut w, 0, FOOT, 14, 23);
    assert!(man(&mut w, 0, ours, (WALL_X, 30)));
    climb(&mut w, ours);
    let east = Angle::of_vec(FxVec2::from_ints(1, 0));
    assert_eq!(view(&w, ours).unwrap().facing, east);
}

#[test]
fn it_comes_down_in_the_shape_it_climbed_in() {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 14, 24);
    let frontage = view(&w, ours).unwrap().frontage;
    assert!(man(&mut w, 0, ours, (WALL_X, 24)));
    climb(&mut w, ours);
    assert_ne!(view(&w, ours).unwrap().frontage, frontage);
    assert!(move_to(&mut w, 0, ours, 10, 24));
    assert_eq!(view(&w, ours).unwrap().frontage, frontage);
}

/// Side 0 sets regiment `ours` in `formation`: whether the order went
/// through.
fn set_formation(w: &mut World, ours: RegimentHandle, formation: Formation) -> bool {
    order(
        w,
        0,
        Command::SetFormation {
            regiment: ours,
            formation,
        },
    )
}

#[test]
fn a_column_down_off_the_wall_still_widens_to_its_old_line() {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 14, 24);
    let line = view(&w, ours).unwrap().frontage;
    assert!(set_formation(&mut w, ours, Formation::Column));
    let column = view(&w, ours).unwrap().frontage;
    assert!(column < line, "column {column}, line {line}");
    assert!(man(&mut w, 0, ours, (WALL_X, 24)));
    climb(&mut w, ours);
    assert!(move_to(&mut w, 0, ours, 10, 24));
    assert_eq!(view(&w, ours).unwrap().frontage, column);
    // Out of the column it forms the line it stood in before, not one as
    // narrow as the column.
    assert!(set_formation(&mut w, ours, Formation::Line));
    assert_eq!(view(&w, ours).unwrap().frontage, line);
}

/// Side 0 sends regiment `ours`, up on the wall, down to the ground
/// west of it with a width of `files` drawn for it.
fn come_down_wide(w: &mut World, ours: RegimentHandle, files: u16) -> bool {
    order(
        w,
        0,
        Command::MoveTo {
            regiment: ours,
            target: FxVec2::from_ints(10, 24),
            facing: None,
            files,
            pace: Fx::ZERO,
            brigade: 0,
        },
    )
}

/// A width drawn for it while it is up on the wall is the width it
/// comes down at, in Line.
#[test]
fn a_width_drawn_on_the_wall_is_kept_coming_down() {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 14, 24);
    let line = view(&w, ours).unwrap().frontage;
    assert!(man(&mut w, 0, ours, (WALL_X, 24)));
    climb(&mut w, ours);
    let files = line / 2;
    assert!(come_down_wide(&mut w, ours, files));
    w.tick(&[]);
    assert!(!view(&w, ours).unwrap().on_wall);
    assert_eq!(view(&w, ours).unwrap().frontage, files);
}

/// A width drawn for a column while it is up on the wall is the one it
/// widens out to once down.
#[test]
fn a_width_drawn_on_the_wall_is_the_one_a_column_widens_to() {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 14, 24);
    let files = view(&w, ours).unwrap().frontage / 2;
    assert!(set_formation(&mut w, ours, Formation::Column));
    let column = view(&w, ours).unwrap().frontage;
    assert!(man(&mut w, 0, ours, (WALL_X, 24)));
    climb(&mut w, ours);
    assert!(come_down_wide(&mut w, ours, files));
    w.tick(&[]);
    assert_eq!(view(&w, ours).unwrap().frontage, column);
    assert!(set_formation(&mut w, ours, Formation::Line));
    assert_eq!(view(&w, ours).unwrap().frontage, files);
}

/// Whether side 0's regiment of `unit` on the wall is still up there
/// after being sent to attack an enemy regiment on the ground east of it.
fn stays_up_to_attack(unit: u16) -> bool {
    let mut w = world();
    let ours = spawn(&mut w, 0, unit, 14, 24);
    assert!(man(&mut w, 0, ours, (WALL_X, 24)));
    climb(&mut w, ours);
    let theirs = spawn(&mut w, 1, FOOT, 30, 24);
    assert!(order(
        &mut w,
        0,
        Command::Attack {
            regiment: ours,
            target: theirs,
        }
    ));
    w.tick(&[]);
    view(&w, ours).unwrap().on_wall
}

#[test]
fn shooters_attack_from_the_wall_and_melee_comes_down_to() {
    assert!(stays_up_to_attack(ARCHERS));
    assert!(!stays_up_to_attack(FOOT));
}

fn climb_order(w: &mut World, player: u8, r: RegimentHandle, at: (i32, i32)) -> bool {
    let structure = tile(w, at);
    order(
        w,
        player,
        Command::Climb {
            regiment: r,
            structure,
        },
    )
}

#[test]
fn only_enemy_foot_may_climb_a_walkway_on_ladders() {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 14, 20);
    let theirs = spawn(&mut w, 1, FOOT, 30, 20);
    let worker = spawn(&mut w, 1, WORKER, 30, 26);
    let stone = tile(&w, (WALL_X, 20));
    let palisade = tile(&w, (10, 50));
    assert_eq!(w.climb_check(ours, stone), Err(Refusal::Unknown));
    assert_eq!(w.climb_check(worker, stone), Err(Refusal::Unknown));
    assert_eq!(w.climb_check(theirs, palisade), Err(Refusal::NoWalkway));
    assert_eq!(w.climb_check(theirs, stone), Ok(()));
    assert!(!climb_order(&mut w, 0, ours, (WALL_X, 20)));
    assert!(!climb_order(&mut w, 0, theirs, (WALL_X, 20)));
    assert!(climb_order(&mut w, 1, theirs, (WALL_X, 20)));
}

#[test]
fn climbers_take_an_empty_wall_and_come_down_inside() {
    let mut w = world();
    let theirs = spawn(&mut w, 1, FOOT, 26, 24);
    assert!(climb_order(&mut w, 1, theirs, (WALL_X, 24)));
    let started = w.tick_count();
    climb(&mut w, theirs);
    // Ladders are slow: three times the stair.
    assert!(w.tick_count() - started >= 9 * TICKS_PER_SECOND);
    let v = view(&w, theirs).unwrap();
    assert!(!v.climber);
    assert!(!w.wall_tiles(theirs).is_empty());
    // Facing in, over the wall from where they came.
    assert_eq!(v.facing, Angle::of_vec(FxVec2::from_ints(-1, 0)));
    assert!(move_to(&mut w, 1, theirs, 10, 24));
    let v = view(&w, theirs).unwrap();
    assert!(!v.on_wall);
    assert!(v.position.x < Fx::from_int(WALL_X), "{:?}", v.position);
}

/// Hit points lost by side 0's foot manning the wall and by side 1's foot
/// climbing to it, in `seconds` after the climbers reach the top.
fn ladder_fight(seconds: u32) -> (u32, u32) {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 14, 24);
    assert!(man(&mut w, 0, ours, (WALL_X, 24)));
    climb(&mut w, ours);
    let theirs = spawn(&mut w, 1, FOOT, 26, 30);
    assert!(climb_order(&mut w, 1, theirs, (WALL_X, 30)));
    climb(&mut w, theirs);
    let v = view(&w, theirs).unwrap();
    assert!(v.climber);
    assert_eq!(v.frontage, 3);
    let (a, b) = (hp(&w, ours), hp(&w, theirs));
    let mut fought = false;
    for _ in 0..seconds * TICKS_PER_SECOND {
        w.tick(&[]);
        fought |= view(&w, theirs).is_some_and(|v| v.engaged);
    }
    assert!(fought, "they fought at the ladder head");
    (a - hp(&w, ours), b - hp(&w, theirs))
}

#[test]
fn climbers_fight_the_defenders_at_a_disadvantage() {
    let (defenders, climbers) = ladder_fight(20);
    assert!(climbers > 0);
    assert!(
        climbers * 4 > defenders * 5,
        "defenders lost {defenders}, climbers {climbers}"
    );
}

#[test]
fn climbers_who_beat_the_defenders_take_the_wall() {
    let mut w = world();
    // Two lone defenders, a regiment of climbers.
    let ours = spawn(&mut w, 0, FOOT, 14, 24);
    assert!(man(&mut w, 0, ours, (WALL_X, 24)));
    climb(&mut w, ours);
    let theirs = spawn(&mut w, 1, FOOT, 26, 30);
    assert!(climb_order(&mut w, 1, theirs, (WALL_X, 30)));
    climb(&mut w, theirs);
    assert!(view(&w, theirs).unwrap().climber);
    // The defenders are ordered off: the ladder head is free.
    assert!(move_to(&mut w, 0, ours, 10, 24));
    w.tick(&[]);
    w.tick(&[]);
    let v = view(&w, theirs).unwrap();
    assert!(v.on_wall && !v.climber);
    assert!(w.wall_tiles(theirs).len() > 1);
}

#[test]
fn friends_climbing_the_same_tile_both_take_the_wall() {
    let mut w = world();
    let a = spawn(&mut w, 1, FOOT, 26, 22);
    let b = spawn(&mut w, 1, FOOT, 26, 28);
    assert!(climb_order(&mut w, 1, a, (WALL_X, 25)));
    assert!(climb_order(&mut w, 1, b, (WALL_X, 25)));
    climb(&mut w, a);
    climb(&mut w, b);
    for _ in 0..TICKS_PER_SECOND {
        w.tick(&[]);
    }
    for r in [a, b] {
        let v = view(&w, r).unwrap();
        assert!(v.on_wall && !v.climber, "{r:?} stuck at the ladder head");
    }
}

#[test]
fn climbers_reach_a_defender_that_holds_their_tile_from_afar() {
    let mut w = world();
    // The defender spreads out from y = 10: its block's middle is far
    // from the last tile it holds.
    let ours = spawn(&mut w, 0, FOOT, 14, 12);
    assert!(man(&mut w, 0, ours, (WALL_X, 10)));
    climb(&mut w, ours);
    let last = *w.wall_tiles(ours).last().unwrap();
    let s = w.structures().unwrap();
    let at = s.iter().find(|v| v.handle == last).unwrap().tile;
    let theirs = spawn(&mut w, 1, FOOT, 26, at.1);
    assert!(climb_order(&mut w, 1, theirs, at));
    climb(&mut w, theirs);
    assert!(view(&w, theirs).unwrap().climber);
    let mut fought = false;
    for _ in 0..5 * TICKS_PER_SECOND {
        w.tick(&[]);
        fought |= view(&w, theirs).is_some_and(|v| v.engaged);
    }
    assert!(fought, "the climbers met the defender");
}

/// Tick `w` for `seconds`, or until `done`; whether it was.
fn until(w: &mut World, seconds: u32, done: impl Fn(&World) -> bool) -> bool {
    for _ in 0..seconds * TICKS_PER_SECOND {
        if done(w) {
            return true;
        }
        w.tick(&[]);
    }
    done(w)
}

#[test]
fn climbers_go_along_the_wall_and_open_the_gate_from_inside() {
    let mut w = world();
    spawn_structure(&mut w, 0, GATE, (WALL_X as i16, 40));
    let gate = tile(&w, (WALL_X, 40));
    let order_gate = Command::SetGate {
        structure: gate,
        mode: gc_sim::gates::GateMode::Locked,
    };
    assert!(order(&mut w, 0, order_gate));
    let theirs = spawn(&mut w, 1, FOOT, 26, 13);
    let at_gate = FxVec2::new(Fx::from_ratio(41, 2), Fx::from_int(41));
    assert!(climb_order(&mut w, 1, theirs, (WALL_X, 13)));
    climb(&mut w, theirs);
    assert!(!w.nav().walkable(1, at_gate));
    let up = w.tick_count();
    let mut seized = 0;
    while !w.nav().walkable(1, at_gate) && w.tick_count() - up < 40 * TICKS_PER_SECOND {
        w.tick(&[]);
        let told = |e: &&gc_sim::events::Event| matches!(e, gc_sim::events::Event::GateSeized { structure } if *structure == gate);
        seized += w.events().iter().filter(told).count();
    }
    assert!(w.nav().walkable(1, at_gate), "winched open");
    assert!(w.tick_count() - up > 6 * TICKS_PER_SECOND, "not at once");
    assert_eq!(seized, 1);
    assert!(view(&w, theirs).unwrap().on_wall);
    // Off the wall, the gate is its owner's again.
    assert!(move_to(&mut w, 1, theirs, 30, 30));
    assert!(until(&mut w, 3, |w| !w.nav().walkable(1, at_gate)));
}

#[test]
fn a_wall_is_taken_from_its_defenders_section_by_section() {
    let mut w = world();
    for y in 40..58 {
        spawn_structure(&mut w, 0, STONE, (WALL_X as i16, y));
    }
    let ours = spawn(&mut w, 0, FOOT, 14, 55);
    assert!(man(&mut w, 0, ours, (WALL_X, 57)));
    climb(&mut w, ours);
    // (Told to hold, or it would go along to meet them.)
    let hold = Command::Hold {
        regiment: ours,
        on: true,
    };
    assert!(order(&mut w, 0, hold));
    let held = w.wall_tiles(ours).len();
    let mut theirs = Vec::new();
    for x in [26, 30, 34] {
        let r = spawn(&mut w, 1, FOOT, x, 11);
        assert!(climb_order(&mut w, 1, r, (WALL_X, 11)));
        theirs.push(r);
    }
    // They meet along the wall and fight there, on the wall.
    let fought = until(&mut w, 60, |w| view(w, ours).is_some_and(|v| v.engaged));
    assert!(fought);
    assert!(view(&w, ours).unwrap().on_wall);
    // Pieces change hands one at a time, and three regiments one after the
    // other clear one off.
    let gave = until(&mut w, 200, |w| w.wall_tiles(ours).len() < held);
    assert!(gave && view(&w, ours).unwrap().on_wall);
    let cleared = until(&mut w, 400, |w| view(w, ours).is_none_or(|v| !v.on_wall));
    assert!(cleared, "{:?}", view(&w, ours));
}

fn gate_mode(w: &World, at: (i32, i32)) -> gc_sim::gates::GateMode {
    let s = w.structures().unwrap();
    s.iter().find(|v| v.tile == at).unwrap().gate.unwrap()
}

#[test]
fn one_order_sends_a_wall_back_to_the_next_and_shuts_the_gate() {
    use gc_sim::gates::GateMode;
    use gc_sim::manning::withdraw::Refuge;
    let mut w = world();
    for y in 10..40 {
        spawn_structure(&mut w, 0, STONE, (10, y));
    }
    spawn_structure(&mut w, 0, GATE, (10, 40));
    let a = spawn(&mut w, 0, FOOT, 14, 20);
    let b = spawn(&mut w, 0, ARCHERS, 14, 34);
    let ground = spawn(&mut w, 0, FOOT, 24, 50);
    for (r, y) in [(a, 20), (b, 36)] {
        assert!(man(&mut w, 0, r, (WALL_X, y)));
        climb(&mut w, r);
    }
    let from = tile(&w, (WALL_X, 24));
    let (men, refuge) = w.fall_back_from(0, from).unwrap();
    assert_eq!(men, [a, b]);
    assert!(matches!(refuge, Refuge::Wall(_)), "{refuge:?}");
    let leave = Command::LeaveWall { structure: from };
    assert!(!order(&mut w, 1, leave), "only its owner's");
    assert!(order(&mut w, 0, leave));
    let inner = |w: &World, r| {
        view(w, r).unwrap().on_wall && view(w, r).unwrap().position.x < Fx::from_int(12)
    };
    let mut open = true;
    let both = until(&mut w, 60, |w| inner(w, a) && inner(w, b));
    open &= gate_mode(&w, (10, 40)) == GateMode::Auto;
    assert!(both, "{:?} {:?}", view(&w, a), view(&w, b));
    assert!(open, "not shut on the last man");
    assert!(until(&mut w, 3, |w| gate_mode(w, (10, 40)) == GateMode::Locked));
    assert!(!view(&w, ground).unwrap().on_wall);
    // No one is left up there to send.
    assert!(!order(&mut w, 0, leave));
    // From the last wall it is back to the keep.
    let last = tile(&w, (10, 20));
    let (_, refuge) = w.fall_back_from(0, last).unwrap();
    assert!(matches!(refuge, Refuge::Keep(_)), "{refuge:?}");
    assert!(order(&mut w, 0, Command::LeaveWall { structure: last }));
    let home = FxVec2::from_ints(3, 3);
    let near = |w: &World, r| {
        let v = view(w, r).unwrap();
        !v.on_wall && (v.position - home).length() < Fx::from_int(14)
    };
    let back = until(&mut w, 60, |w| near(w, a) && near(w, b));
    assert!(back, "{:?} {:?}", view(&w, a), view(&w, b));
}

/// `n` regiments of side 1 sent up side 0's wall, from tile (20, 11).
fn storm(w: &mut World, n: i32) -> Vec<RegimentHandle> {
    (0..n)
        .map(|k| {
            let r = spawn(w, 1, FOOT, 26 + 4 * k, 11);
            assert!(climb_order(w, 1, r, (WALL_X, 11)));
            r
        })
        .collect()
}

/// Those already up when the defenders man the wall push them off it all
/// the same (their holds come first in the list).
#[test]
fn defenders_who_come_after_the_climbers_are_pushed_off_too() {
    let mut w = world();
    let theirs = storm(&mut w, 1);
    climb(&mut w, theirs[0]);
    let more = storm(&mut w, 2);
    let ours = spawn(&mut w, 0, ARCHERS, 14, 38);
    assert!(man(&mut w, 0, ours, (WALL_X, 39)));
    climb(&mut w, ours);
    let cleared = until(&mut w, 400, |w| view(w, ours).is_none_or(|v| !v.on_wall));
    assert!(cleared, "{:?} {more:?}", view(&w, ours));
}

/// A regiment that went along the wall comes down where it is, inside.
#[test]
fn one_gone_along_the_wall_comes_down_beside_where_it_is() {
    let mut w = world();
    let theirs = storm(&mut w, 1)[0];
    climb(&mut w, theirs);
    let far = Command::Climb {
        regiment: theirs,
        structure: tile(&w, (WALL_X, 39)),
    };
    assert!(order(&mut w, 1, far));
    let last = tile(&w, (WALL_X, 39));
    assert!(until(&mut w, 60, |w| w.wall_tiles(theirs).contains(&last)));
    let up = view(&w, theirs).unwrap().position;
    assert!(move_to(&mut w, 1, theirs, 5, 38));
    w.tick(&[]);
    let down = view(&w, theirs).unwrap();
    assert!(!down.on_wall);
    let from = down.position - up;
    assert!(from.x < Fx::ZERO, "inside: {from:?}");
    assert!(from.length() < Fx::from_int(16), "{from:?}");
}

/// Climbers whose goal along the wall is gone go on by themselves.
#[test]
fn climbers_sent_to_a_piece_that_falls_go_on() {
    let mut w = world();
    let theirs = storm(&mut w, 1)[0];
    climb(&mut w, theirs);
    let structure = tile(&w, (WALL_X, 38));
    let far = Command::Climb {
        regiment: theirs,
        structure,
    };
    assert!(order(&mut w, 1, far));
    until(&mut w, 2, |_| false);
    assert!(order(&mut w, 0, Command::RemoveStructure { structure }));
    spawn_structure(&mut w, 0, GATE, (WALL_X as i16, 8));
    let first = tile(&w, (WALL_X, 10));
    let back = until(&mut w, 60, |w| w.wall_tiles(theirs).contains(&first));
    assert!(back, "to the gate: {:?}", w.wall_tiles(theirs).len());
}

/// Those fighting on the wall fall back to the next one with the rest.
#[test]
fn men_fighting_on_the_wall_fall_back_to_the_next() {
    let mut w = world();
    for y in 10..40 {
        spawn_structure(&mut w, 0, STONE, (8, y));
    }
    let ours = spawn(&mut w, 0, FOOT, 14, 34);
    assert!(man(&mut w, 0, ours, (WALL_X, 34)));
    climb(&mut w, ours);
    storm(&mut w, 1);
    assert!(until(&mut w, 60, |w| view(w, ours).unwrap().engaged));
    let leave = Command::LeaveWall {
        structure: tile(&w, (WALL_X, 34)),
    };
    assert!(order(&mut w, 0, leave));
    let inner =
        |w: &World| view(w, ours).is_some_and(|v| v.on_wall && v.position.x < Fx::from_int(10));
    assert!(until(&mut w, 60, inner), "{:?}", view(&w, ours));
}

#[test]
fn men_on_a_wall_throw_stones_on_whoever_is_at_its_foot() {
    // A foot regiment 11 tiles out, or hacking at the wall, for 40 seconds,
    // with foot of the owner's on the wall over it or nobody.
    let lost = |held: bool, hacks: bool| {
        let mut w = world();
        if held {
            let ours = spawn(&mut w, 0, FOOT, 14, 25);
            assert!(man(&mut w, 0, ours, (WALL_X, 25)));
            climb(&mut w, ours);
        }
        let foe = spawn(&mut w, 1, FOOT, if hacks { 26 } else { 32 }, 25);
        let whole = hp(&w, foe);
        if hacks {
            let structure = tile(&w, (WALL_X, 25));
            let regiment = foe;
            assert!(order(
                &mut w,
                1,
                Command::AttackStructure {
                    regiment,
                    structure
                }
            ));
        }
        for _ in 0..40 * TICKS_PER_SECOND {
            w.tick(&[]);
        }
        whole - hp(&w, foe)
    };
    assert_eq!(lost(false, true), 0, "nobody up there");
    assert_eq!(lost(true, false), 0, "out of a stone's reach");
    let stoned = lost(true, true);
    assert!((60..200).contains(&stoned), "{stoned} hit points");
}

#[test]
fn foot_on_a_wall_go_along_it_to_where_it_is_climbed_unless_told_to_hold() {
    // Ours hold the south end of the wall; the ladders go up at the north.
    let goes = |hold: bool| {
        let mut w = world();
        let ours = spawn(&mut w, 0, FOOT, 14, 36);
        assert!(man(&mut w, 0, ours, (WALL_X, 38)));
        climb(&mut w, ours);
        if hold {
            assert!(order(
                &mut w,
                0,
                Command::Hold {
                    regiment: ours,
                    on: true
                }
            ));
        }
        let before = w.wall_tiles(ours).to_vec();
        for _ in 0..5 * TICKS_PER_SECOND {
            w.tick(&[]);
        }
        assert_eq!(w.wall_tiles(ours), before, "nobody comes: it stays put");
        storm(&mut w, 1);
        assert!(until(&mut w, 40, |w| view(w, ours).is_some_and(|v| v.engaged)));
        w.wall_tiles(ours) != before
    };
    assert!(goes(false), "it went to meet them");
    assert!(!goes(true), "told to hold, it kept its place");
}

#[test]
fn hold_stops_a_regiment_going_along_a_wall_and_lasts_till_its_next_order() {
    let mut w = world();
    let ours = spawn(&mut w, 0, FOOT, 14, 36);
    assert!(man(&mut w, 0, ours, (WALL_X, 38)));
    climb(&mut w, ours);
    let start = w.wall_tiles(ours).to_vec();
    // Sent to the far end, it is told to hold on the way.
    assert!(man(&mut w, 0, ours, (WALL_X, 10)));
    for _ in 0..2 * TICKS_PER_SECOND {
        w.tick(&[]);
    }
    let on = Command::Hold {
        regiment: ours,
        on: true,
    };
    assert!(order(&mut w, 0, on));
    let there = w.wall_tiles(ours).to_vec();
    assert_ne!(there, start, "it was on its way");
    for _ in 0..5 * TICKS_PER_SECOND {
        w.tick(&[]);
    }
    assert_eq!(w.wall_tiles(ours), there, "it holds where it was told to");
    assert!(view(&w, ours).is_some_and(|v| v.hold));
    assert!(man(&mut w, 0, ours, (WALL_X, 10)));
    assert!(!view(&w, ours).is_some_and(|v| v.hold), "an order lifts it");
}
