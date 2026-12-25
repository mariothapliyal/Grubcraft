//! The siege kit (docs/48-siege.md, "The siege kit"): engines an attacker
//! trains at its camp in a Siege, and the rules they bring. One attacker
//! (player 0) faces one defender (player 1) behind a raised stone wall
//! along y = [`WALL_Y`] with a gate in it.

use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::gates::GateMode;
use gc_sim::nav::CELLS_PER_TILE;
use gc_sim::scenario::DRILL_UNITS;
use gc_sim::siege::{HoldingKind, HoldingSetup, LineSetup, SiegeSetup, WorkSetup};
use gc_sim::siege_kit::{BREACH_RUBBLE_TILES, BREAKER_MIN_TILES, Engine, KitTwist, SPREAD_PERCENT};
use gc_sim::structures::{Armour, Breaker, GATE, LINE, Role};
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, ConquestUnit, Ground, MAX_PARTIES,
    MatchSetup, PlayerCommand, RegimentHandle, StructureHandle, TICKS_PER_SECOND, UnitStats, World,
    tricks,
};

const MAP: u32 = 96;
const WALL_Y: i32 = 50;
const A: u8 = 0;
const D: u8 = 1;

const FOOT: u16 = 0;
const RAM: u16 = 1;
const TOWER: u16 = 2;
const BREAKER: u16 = 3;
const FLINGER: u16 = 4;
const GORGE: u16 = 5;
const ARCHERS: u16 = 6;

const HALL: u16 = 0;
const PALISADE: u16 = 1;
const STONE: u16 = 2;
const GATEWAY: u16 = 3;

/// One engine model of `hp`.
fn engine_stats(hp: u16, damage: u16, speed: Fx) -> UnitStats {
    UnitStats {
        speed,
        models: 1,
        files: 1,
        hp_per_model: hp,
        melee_damage: damage,
        tricks: tricks::ENGINE,
        file_spacing: Fx::from_int(2),
        rank_spacing: Fx::from_int(3),
        ..DRILL_UNITS[0]
    }
}

fn units() -> [UnitStats; 7] {
    let breaker = UnitStats {
        range: Fx::from_int(44),
        missile_damage: 80,
        reload_ticks: 10 * TICKS_PER_SECOND as u16,
        accuracy: 60,
        ..engine_stats(250, 1, Fx::ONE)
    };
    [
        DRILL_UNITS[0],
        engine_stats(300, 40, Fx::from_int(2)),
        engine_stats(800, 1, Fx::from_ratio(5, 4)),
        breaker,
        breaker,
        breaker,
        DRILL_UNITS[2],
    ]
}

fn kinds() -> [ConquestUnit; 7] {
    let foot = ConquestUnit {
        supply: 2,
        mans_walls: true,
        ..ConquestUnit::default()
    };
    let kit = |engine, breaker, twist| ConquestUnit {
        supply: 4,
        cost_grub: 100,
        train_ticks: 20,
        tier: 1,
        breaker,
        engine: Some(engine),
        kit_twist: twist,
        camp: Some(HALL),
        ..ConquestUnit::default()
    };
    [
        foot,
        kit(Engine::Ram, Breaker::Siege, KitTwist::None),
        kit(Engine::Tower, Breaker::Siege, KitTwist::None),
        kit(Engine::Breaker, Breaker::Artillery, KitTwist::None),
        ConquestUnit {
            raises: Some(FOOT),
            ..kit(Engine::Breaker, Breaker::Artillery, KitTwist::Raises)
        },
        kit(Engine::Breaker, Breaker::Artillery, KitTwist::Acid),
        foot,
    ]
}

fn buildings() -> [BuildingStats; 4] {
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
    [
        BuildingStats {
            role: Role::Main,
            width: 4,
            depth: 4,
            flags: 0,
            hp: 2000,
            supply: 20,
            ..palisade
        },
        palisade,
        BuildingStats {
            upgrades_from: Some(PALISADE),
            hp: 625,
            ..palisade
        },
        BuildingStats {
            width: 3,
            depth: 1,
            flags: GATE,
            hp: 1000,
            ..palisade
        },
    ]
}

/// How the test world is made.
#[derive(Clone, Copy)]
struct Make {
    /// A Siege, or plain Conquest.
    siege: bool,
    /// Water across the approach to the wall, y = 45 to 47.
    moat: bool,
}

const SIEGE: Make = Make {
    siege: true,
    moat: false,
};

/// The wall runs along y = [`WALL_Y`] from x = 10 to 60 (the defender's
/// raised stone), then the gate at x = 61 to 63, then on to x = 80.
fn world(make: Make) -> World {
    let side = (MAP as i32 * CELLS_PER_TILE) as usize;
    let nav = vec![1u8; side * side];
    let n = MAP as usize;
    let heights: Vec<u16> = (0..n * n)
        .map(|i| if (45..48).contains(&(i / n)) { 0 } else { 1000 })
        .collect();
    let ground = Ground {
        heights: if make.moat { &heights } else { &[] },
        water_level: if make.moat { 500 } else { 0 },
        ..Ground::FLAT
    };
    let units = units();
    let mut w = World::new(&MatchSetup {
        seed: 11,
        capacities: Capacities { regiments: 32 },
        units: &units,
        map_tiles: MAP,
        nav: &nav,
        teams: &[0, 1],
        ground,
        champions: false,
        sky: gc_sim::Sky::STILL,
        generals: false,
    });
    let mut start = [(0, 0); MAX_PARTIES];
    start[0] = (5000, 1500);
    start[1] = (5000, 1500);
    let buildings = buildings();
    let kinds = kinds();
    assert!(w.conquest(&ConquestSetup {
        buildings: &buildings,
        units: &kinds,
        structures: 512,
        start,
        ..ConquestSetup::default()
    }));
    if !make.siege {
        for (player, tile) in [(A, (4, 4)), (D, (84, 84))] {
            assert!(order(
                &mut w,
                player,
                Command::SpawnStructure {
                    building: HALL,
                    tile,
                    turn: 0
                }
            ));
        }
        return w;
    }
    let work = |building, tile, owner| WorkSetup {
        building,
        tile,
        turn: 0,
        owner,
        hp_percent: 100,
    };
    let line = |from, to| LineSetup {
        building: STONE,
        from,
        to,
        owner: D,
        hp_percent: 100,
    };
    assert!(w.siege(&SiegeSetup {
        attackers: 1 << A,
        clock_ticks: 3600 * TICKS_PER_SECOND,
        attacker_percent: 130,
        holdings: &[HoldingSetup {
            at: FxVec2::from_ints(86, 86),
            act: 3,
            last: true,
            adds_time: false,
            holder: Some(D),
            kind: HoldingKind::Ground,
        }],
        works: &[
            work(HALL, (4, 4), A),
            work(HALL, (84, 84), D),
            work(GATEWAY, (61, WALL_Y as i16), D),
        ],
        lines: &[
            line((10, WALL_Y as i16), (60, WALL_Y as i16)),
            line((64, WALL_Y as i16), (80, WALL_Y as i16)),
        ],
        beacons: &[],
        relief: &[],
        ways: &[],
        dams: &[],
        ramps: &[],
        hosts: &[],
    }));
    w
}

fn order(w: &mut World, player: u8, command: Command) -> bool {
    w.tick(&[PlayerCommand { player, command }])
        .commands_applied
        == 1
}

fn spawn(w: &mut World, player: u8, unit: u16, x: i32, y: i32) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    let facing = if player == A {
        Angle(0x4000)
    } else {
        Angle(0xC000)
    };
    assert!(order(
        w,
        player,
        Command::SpawnRegiment {
            unit,
            position: FxVec2::from_ints(x, y),
            facing,
        }
    ));
    (w.regiments.iter().map(|r| r.handle))
        .find(|h| !before.contains(h))
        .unwrap()
}

fn structure_at(w: &World, at: (i32, i32)) -> Option<StructureHandle> {
    let s = w.structures().unwrap();
    s.iter().find(|v| v.tile == at).map(|v| v.handle)
}

fn hp_at(w: &World, at: (i32, i32)) -> u32 {
    let s = w.structures().unwrap();
    s.iter().find(|v| v.tile == at).map_or(0, |v| v.hp)
}

fn hall(w: &World, owner: u8) -> StructureHandle {
    let s = w.structures().unwrap();
    s.iter()
        .find(|v| v.owner == owner && v.building == HALL)
        .unwrap()
        .handle
}

fn regiment_hp(w: &World, h: RegimentHandle) -> u32 {
    w.regiments
        .model_hp(h)
        .map_or(0, |hp| hp.iter().map(|&v| u32::from(v)).sum())
}

fn position(w: &World, h: RegimentHandle) -> FxVec2 {
    w.regiments.iter().find(|r| r.handle == h).unwrap().position
}

fn on_wall(w: &World, h: RegimentHandle) -> bool {
    w.regiments.iter().any(|r| r.handle == h && r.on_wall)
}

fn run(w: &mut World, seconds: u32) {
    for _ in 0..seconds * TICKS_PER_SECOND {
        w.tick(&[]);
    }
}

fn attack(w: &mut World, r: RegimentHandle, at: (i32, i32)) {
    let structure = structure_at(w, at).unwrap();
    assert!(order(
        w,
        A,
        Command::AttackStructure {
            regiment: r,
            structure
        }
    ));
}

#[test]
fn an_attacker_s_camp_trains_the_kit_and_nothing_else_does() {
    let w = world(SIEGE);
    assert_eq!(w.can_train(A, hall(&w, A), RAM), Ok(()));
    assert_eq!(w.can_train(A, hall(&w, A), TOWER), Ok(()));
    // Not the defenders, nor anyone in plain Conquest.
    assert!(w.can_train(D, hall(&w, D), RAM).is_err());
    let conquest = world(Make {
        siege: false,
        moat: false,
    });
    assert!(conquest.can_train(A, hall(&conquest, A), RAM).is_err());
}

#[test]
fn engines_wound_no_regiment() {
    let mut w = world(SIEGE);
    let breaker = spawn(&mut w, A, BREAKER, 30, 20);
    let foe = spawn(&mut w, D, FOOT, 30, 40);
    let whole = regiment_hp(&w, foe);
    run(&mut w, 30);
    assert_eq!(
        regiment_hp(&w, foe),
        whole,
        "a wall-breaker shot a regiment"
    );
    let ram = spawn(&mut w, A, RAM, 30, 38);
    assert!(order(
        &mut w,
        A,
        Command::Attack {
            regiment: ram,
            target: foe
        }
    ));
    run(&mut w, 20);
    assert_eq!(regiment_hp(&w, foe), whole, "a ram wounded a regiment");
    let _ = breaker;
}

#[test]
fn arrows_barely_scratch_a_siege_weapon_and_its_crew_never_runs() {
    // The same archers shoot the same ram for a minute, as a siege weapon
    // and as plain timber, in a Siege and in plain Conquest.
    let lost = |tricks: u32, siege: bool| {
        let mut w = world(Make { siege, moat: false });
        let mut stats = w.units()[usize::from(RAM)];
        stats.tricks = tricks;
        assert!(order(&mut w, A, Command::TuneUnit { unit: RAM, stats }));
        let ram = spawn(&mut w, A, RAM, 30, 20);
        spawn(&mut w, D, ARCHERS, 30, 36);
        let whole = regiment_hp(&w, ram);
        run(&mut w, 60);
        whole - regiment_hp(&w, ram)
    };
    for siege in [true, false] {
        let (engine, bare) = (lost(tricks::ENGINE, siege), lost(0, siege));
        assert!(bare > 0, "the archers never hit");
        assert!(engine * 4 <= bare, "{engine} against {bare} bare");
    }
    // Cut at by foot from both sides, it stands till it is wrecked.
    let mut w = world(SIEGE);
    let ram = spawn(&mut w, A, RAM, 30, 20);
    for y in [16, 24] {
        let foe = spawn(&mut w, D, FOOT, 30, y);
        let attack = Command::Attack {
            regiment: foe,
            target: ram,
        };
        assert!(order(&mut w, D, attack));
    }
    for _ in 0..240 * TICKS_PER_SECOND {
        w.tick(&[]);
        let Some(v) = w.regiments.get(ram) else {
            return;
        };
        assert!(!v.morale.broken(), "the crew ran");
    }
    panic!("two regiments could not wreck it");
}

#[test]
fn two_rams_that_meet_fight_it_out_and_a_ram_wounds_no_foot() {
    for (siege, foe_unit) in [(false, RAM), (true, RAM), (false, FOOT)] {
        let mut w = world(Make { siege, moat: false });
        let mut stats = w.units()[usize::from(RAM)];
        stats.tricks = tricks::ENGINE;
        assert!(order(&mut w, A, Command::TuneUnit { unit: RAM, stats }));
        let ram = spawn(&mut w, A, RAM, 30, 20);
        let foe = spawn(&mut w, D, foe_unit, 30, 24);
        let whole = regiment_hp(&w, foe);
        let attack = Command::Attack {
            regiment: ram,
            target: foe,
        };
        assert!(order(&mut w, A, attack));
        run(&mut w, 60);
        let hurt = w.regiments.get(foe).is_none() || regiment_hp(&w, foe) < whole;
        assert_eq!(hurt, foe_unit == RAM);
    }
}

#[test]
fn a_ram_s_blows_spread_along_the_wall() {
    let mut w = world(SIEGE);
    let ram = spawn(&mut w, A, RAM, 30, 47);
    let whole = hp_at(&w, (30, WALL_Y));
    attack(&mut w, ram, (30, WALL_Y));
    let mut hit = 0;
    for _ in 0..20 * TICKS_PER_SECOND {
        w.tick(&[]);
        if hp_at(&w, (30, WALL_Y)) < whole {
            hit = whole - hp_at(&w, (30, WALL_Y));
            break;
        }
    }
    assert!(hit > 0, "the ram never struck");
    for x in [29, 31] {
        let spread = whole - hp_at(&w, (x, WALL_Y));
        assert_eq!(
            spread,
            (u64::from(hit) * SPREAD_PERCENT / 100) as u32,
            "tile {x}"
        );
    }
    assert_eq!(hp_at(&w, (28, WALL_Y)), whole, "the spread went two tiles");
}

#[test]
fn a_breach_leaves_rubble_round_it() {
    let mut w = world(SIEGE);
    let ram = spawn(&mut w, A, RAM, 30, 47);
    attack(&mut w, ram, (30, WALL_Y));
    for _ in 0..120 {
        run(&mut w, 1);
        if structure_at(&w, (30, WALL_Y)).is_none() {
            break;
        }
    }
    assert!(
        structure_at(&w, (30, WALL_Y)).is_none(),
        "the wall still stands"
    );
    let rubble: Vec<u32> = w.terrain().rubble().iter().map(|&(i, _)| i).collect();
    let n = BREACH_RUBBLE_TILES;
    for (x, y) in [(30, WALL_Y - n), (30, WALL_Y + n), (30, WALL_Y)] {
        let i = (y * MAP as i32 + x) as u32;
        assert!(rubble.contains(&i), "no rubble at ({x}, {y})");
    }
}

#[test]
fn a_braced_gate_takes_two_thirds_of_each_blow() {
    let first_blow = |braced: bool| {
        let mut w = world(SIEGE);
        let gate = structure_at(&w, (61, WALL_Y)).unwrap();
        assert!(order(
            &mut w,
            D,
            Command::SetGate {
                structure: gate,
                mode: GateMode::Locked
            }
        ));
        if braced {
            spawn(&mut w, D, FOOT, 62, WALL_Y + 2);
        }
        let ram = spawn(&mut w, A, RAM, 62, 47);
        let whole = hp_at(&w, (61, WALL_Y));
        attack(&mut w, ram, (61, WALL_Y));
        for _ in 0..20 * TICKS_PER_SECOND {
            w.tick(&[]);
            if hp_at(&w, (61, WALL_Y)) < whole {
                return whole - hp_at(&w, (61, WALL_Y));
            }
        }
        panic!("the ram never struck the gate");
    };
    let (plain, braced) = (first_blow(false), first_blow(true));
    assert_eq!(braced, plain * 67 / 100);
}

#[test]
fn a_wall_breaker_backs_off_to_shoot() {
    let mut w = world(SIEGE);
    let breaker = spawn(&mut w, A, BREAKER, 30, 45);
    let whole = hp_at(&w, (30, WALL_Y));
    attack(&mut w, breaker, (30, WALL_Y));
    run(&mut w, 30);
    let gap = Fx::from_int(WALL_Y) - position(&w, breaker).y;
    assert!(
        gap >= Fx::from_int(BREAKER_MIN_TILES),
        "it stayed {gap:?} off"
    );
    assert!(hp_at(&w, (30, WALL_Y)) < whole, "it never shot");
}

/// Tick until tower `t` has docked, failing after `seconds`.
fn docks(w: &mut World, t: RegimentHandle, seconds: u32) -> bool {
    for _ in 0..seconds * TICKS_PER_SECOND {
        w.tick(&[]);
        if w.dock_of(t).is_some_and(|(_, docked)| docked) {
            return true;
        }
    }
    false
}

#[test]
fn a_siege_tower_docks_and_two_regiments_go_over_it() {
    let mut w = world(SIEGE);
    let tower = spawn(&mut w, A, TOWER, 30, 40);
    let wall = structure_at(&w, (30, WALL_Y)).unwrap();
    assert!(order(
        &mut w,
        A,
        Command::Climb {
            regiment: tower,
            structure: wall
        }
    ));
    assert!(docks(&mut w, tower, 30), "the tower never docked");
    let foot: Vec<RegimentHandle> = (0..2)
        .map(|k| spawn(&mut w, A, FOOT, 26 + 8 * k, 44))
        .collect();
    for &f in &foot {
        assert!(order(
            &mut w,
            A,
            Command::Climb {
                regiment: f,
                structure: wall
            }
        ));
    }
    // Over the tower they climb as up a stair, not the slow ladders.
    run(&mut w, 12);
    for &f in &foot {
        assert!(on_wall(&w, f), "a regiment didn't go over the tower");
    }
}

#[test]
fn a_siege_tower_won_t_dock_over_water() {
    let mut w = world(Make {
        siege: true,
        moat: true,
    });
    let tower = spawn(&mut w, A, TOWER, 30, 40);
    let wall = structure_at(&w, (30, WALL_Y)).unwrap();
    assert!(order(
        &mut w,
        A,
        Command::Climb {
            regiment: tower,
            structure: wall
        }
    ));
    assert!(!docks(&mut w, tower, 40), "it docked over the moat");
}

#[test]
fn a_corpse_flinger_kills_on_the_wall_and_raises_the_dead() {
    let mut w = world(SIEGE);
    let defenders = spawn(&mut w, D, FOOT, 30, 54);
    let wall = structure_at(&w, (30, WALL_Y)).unwrap();
    assert!(order(
        &mut w,
        D,
        Command::ManWall {
            regiment: defenders,
            structure: wall
        }
    ));
    run(&mut w, 15);
    assert!(
        on_wall(&w, defenders),
        "the defenders never manned the wall"
    );
    let flinger = spawn(&mut w, A, FLINGER, 30, 25);
    let ours_before = w.regiments.iter().filter(|r| r.owner == A).count();
    let whole = regiment_hp(&w, defenders);
    attack(&mut w, flinger, (30, WALL_Y));
    // The raised crumble after a while: watch for them all along.
    let mut rose = false;
    for _ in 0..60 * TICKS_PER_SECOND {
        w.tick(&[]);
        rose |= w.regiments.iter().filter(|r| r.owner == A).count() > ours_before;
    }
    assert!(
        regiment_hp(&w, defenders) < whole,
        "the shots hurt no one on the wall"
    );
    assert!(rose, "no dead rose");
}

#[test]
fn a_spitting_gorge_leaves_acid_where_it_hits() {
    let mut w = world(SIEGE);
    let gorge = spawn(&mut w, A, GORGE, 30, 25);
    attack(&mut w, gorge, (30, WALL_Y));
    let mut acid = false;
    for _ in 0..40 * TICKS_PER_SECOND {
        w.tick(&[]);
        if w.structures()
            .unwrap()
            .pools()
            .iter()
            .any(|p| p.acid && p.owner == A)
        {
            acid = true;
            break;
        }
    }
    assert!(acid, "no acid");
}
