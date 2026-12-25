//! Siege (see [`crate::siege`]) in a small Conquest world: one attacker
//! against two defenders, so uneven sides are tried from the start.

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::FxVec2;

use crate::conquest::ConquestUnit;
use crate::council::{self, HostSetup, Move};
use crate::events::Event;
use crate::gates::GateMode;
use crate::nav::CELLS_PER_TILE;
use crate::scenario::DRILL_UNITS;
use crate::siege::{
    ADD_SECS, ATTACKER_PERCENT, BOUND_SUPPLY, BeaconSetup, CHEST_GRUB_PER_MIN,
    CHEST_MARROW_PER_MIN, EXTRA_SECS, HUT_HOLD_SECS, HoldingKind, HoldingSetup, KEEP_HOLD_SECS,
    LineSetup, PAY_SECS, ROAD_POINTS, ReliefSetup, STORES_LEAST_PERCENT, SUPPLY_BASE,
    SUPPLY_PER_HOLDING, SiegeSetup, TAKE_SECS, TOWER_CAP, WaySetup, WorkSetup,
};
use crate::structures::{Armour, BuildingStats, GATE, LINE, Role, StructureView, Trap, WallTwist};
use crate::test_util::{order, spawn};
use crate::verdict::{Victories, Win};
use crate::{
    Capacities, Command, ConquestSetup, MAX_PARTIES, MatchSetup, TICKS_PER_SECOND, UnitStats, World,
};

const MAP: u32 = 128;
const SOLDIERS: u16 = 0;
const WORKERS: u16 = 1;
const HALL: u16 = 0;
const TOWER: u16 = 1;
const GATEWAY: u16 = 2;
const WALL: u16 = 3;
const RAMP: u16 = 4;
/// The attacker.
const A: u8 = 0;
/// The defenders.
const D1: u8 = 1;
const D2: u8 = 2;
/// The holdings: one out in the field that adds time, and the keep.
const FIELD: (i32, i32) = (64, 64);
const KEEP: (i32, i32) = (100, 100);
const CLOCK_SECS: u32 = 600;

fn at(p: (i32, i32)) -> FxVec2 {
    FxVec2::from_ints(p.0, p.1)
}

fn building(role: Role, width: u8, depth: u8, flags: u16) -> BuildingStats {
    BuildingStats {
        role,
        tier: u8::from(role == Role::Main),
        upgrades_from: None,
        cost_grub: 100,
        cost_marrow: 0,
        build_ticks: 40,
        hp: 1000,
        armour: Armour::Fortified,
        width,
        depth,
        supply: 20,
        flags,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: WallTwist::None,
        trap: Trap::None,
    }
}

/// One attacker (player 0) against two defenders (players 1 and 2) who
/// share a hall, a gate and a tower laid by the map.
fn world() -> World {
    world_on(crate::Ground::FLAT)
}

/// [`world`] on `ground`.
fn world_on(ground: crate::Ground) -> World {
    world_with(ground, &Beats::default())
}

/// What a test adds to [`world`]'s Siege: more holdings (after the field
/// and the keep) and the beats.
#[derive(Default)]
struct Beats<'a> {
    holdings: &'a [HoldingSetup],
    beacons: &'a [BeaconSetup],
    relief: &'a [ReliefSetup],
    ways: &'a [WaySetup],
    ramps: &'a [crate::ramps::RampSetup],
    hosts: &'a [HostSetup],
}

/// [`world`] on `ground`, with `beats`.
fn world_with(ground: crate::Ground, beats: &Beats) -> World {
    let side = (MAP as i32 * CELLS_PER_TILE) as usize;
    let nav = vec![1u8; side * side];
    let units: [UnitStats; 2] = [DRILL_UNITS[0], DRILL_UNITS[0]];
    let mut w = World::new(&MatchSetup {
        seed: 7,
        capacities: Capacities { regiments: 32 },
        units: &units,
        map_tiles: MAP,
        nav: &nav,
        teams: &[0, 1, 1],
        ground,
        champions: false,
        sky: crate::Sky::STILL,
        generals: false,
    });
    let mut start = [(0, 0); MAX_PARTIES];
    for s in start.iter_mut().take(3) {
        *s = crate::siege::START_STORE;
    }
    let buildings = [
        building(Role::Main, 4, 4, 0),
        building(Role::Defence, 2, 2, 0),
        building(Role::Wall, 3, 1, GATE),
        building(Role::Wall, 1, 1, LINE),
        BuildingStats {
            cost_grub: 10,
            ..building(Role::Ramp, 1, 1, LINE)
        },
    ];
    let worker = ConquestUnit {
        worker: true,
        supply: 1,
        ..ConquestUnit::default()
    };
    let soldier = ConquestUnit {
        supply: 2,
        mans_walls: true,
        ..ConquestUnit::default()
    };
    assert!(w.conquest(&ConquestSetup {
        buildings: &buildings,
        units: &[soldier, worker],
        structures: 256,
        start,
        victories: Victories {
            annihilation: true,
            heart: false,
        },
        ..ConquestSetup::default()
    }));
    let holdings = [
        HoldingSetup {
            at: at(FIELD),
            act: 1,
            last: false,
            adds_time: true,
            holder: Some(D1),
            kind: HoldingKind::Ground,
        },
        HoldingSetup {
            at: at(KEEP),
            act: 3,
            last: true,
            adds_time: false,
            holder: Some(D2),
            kind: HoldingKind::Ground,
        },
    ];
    let holdings: Vec<HoldingSetup> = holdings.iter().chain(beats.holdings).copied().collect();
    let work = |building, tile, owner, hp_percent| WorkSetup {
        building,
        tile,
        turn: 0,
        owner,
        hp_percent,
    };
    let works = [
        work(HALL, (10, 10), A, 100),
        work(HALL, (110, 110), D1, 100),
        work(HALL, (110, 100), D2, 100),
        work(GATEWAY, (90, 90), D1, 100),
        work(TOWER, (94, 94), D1, 40),
    ];
    assert!(w.siege(&SiegeSetup {
        attackers: 1 << A,
        clock_ticks: CLOCK_SECS * TICKS_PER_SECOND,
        attacker_percent: ATTACKER_PERCENT,
        holdings: &holdings,
        works: &works,
        lines: &[
            // Up to the gate's west end and on from its east end.
            LineSetup {
                building: WALL,
                from: (60, 90),
                to: (89, 90),
                owner: D1,
                hp_percent: 100,
            },
            LineSetup {
                building: WALL,
                from: (93, 90),
                to: (127, 90),
                owner: D2,
                hp_percent: 50,
            },
        ],
        beacons: beats.beacons,
        relief: beats.relief,
        ways: beats.ways,
        dams: &[],
        ramps: beats.ramps,
        hosts: beats.hosts,
    }));
    w
}

fn run(w: &mut World, secs: u32, log: &mut Vec<Event>) {
    for _ in 0..secs * TICKS_PER_SECOND {
        w.tick(&[]);
        log.extend_from_slice(w.events());
    }
}

fn grub(w: &World, p: u8) -> u32 {
    w.bank(p).unwrap().grub
}

fn structure_at(w: &World, tile: (i32, i32)) -> crate::structures::StructureView {
    (w.structures().unwrap().iter())
        .find(|s| s.tile == tile)
        .expect("a building there")
}

#[test]
fn the_maps_works_are_laid_finished_at_their_hit_points() {
    let mut w = world();
    let tower = structure_at(&w, (94, 94));
    assert!(tower.finished());
    assert_eq!(tower.owner, D1);
    assert_eq!(
        tower.hp * 100 / tower.max_hp,
        40,
        "a weak piece, as the map says"
    );
    assert_eq!(structure_at(&w, (110, 100)).owner, D2);
    assert_eq!(w.siege_view().unwrap().defenders, 0b110);
    let again = SiegeSetup {
        attackers: 1 << D1,
        clock_ticks: 0,
        attacker_percent: 100,
        holdings: &[],
        works: &[],
        lines: &[],
        beacons: &[],
        relief: &[],
        ways: &[],
        dams: &[],
        ramps: &[],
        hosts: &[],
    };
    assert!(!w.siege(&again), "only once");
}

#[test]
fn the_war_chest_pays_every_five_seconds_the_attackers_more() {
    let mut w = world();
    let (a, d) = (grub(&w, A), grub(&w, D1));
    let mut log = Vec::new();
    run(&mut w, PAY_SECS, &mut log);
    let paid = |share: u32, held: u32| {
        (CHEST_GRUB_PER_MIN * share / 100 + crate::siege::HOLDING_GRUB_PER_MIN * held) * PAY_SECS
            / 60
    };
    assert_eq!(grub(&w, A) - a, paid(130, 0));
    assert_eq!(grub(&w, D1) - d, paid(100, 1), "and its holding pays");
    let marrow = w.bank(D2).unwrap().marrow;
    run(&mut w, PAY_SECS, &mut log);
    assert_eq!(
        w.bank(D2).unwrap().marrow - marrow,
        (CHEST_MARROW_PER_MIN + crate::siege::HOLDING_MARROW_PER_MIN) * PAY_SECS / 60
    );
}

#[test]
fn the_defenders_stores_run_down_over_the_clock() {
    let mut w = world();
    let mut log = Vec::new();
    let stores = |w: &World| w.siege_view().unwrap().stores;
    let before = w.bank(A).unwrap().supply_cap;
    assert_eq!(stores(&w), 100);
    run(&mut w, CLOCK_SECS / 2, &mut log);
    let half = stores(&w);
    assert!(half.abs_diff(100 - (100 - STORES_LEAST_PERCENT) / 2) <= 1);
    assert_eq!(w.bank(A).unwrap().supply_cap, before, "not the attackers'");
    assert_eq!(
        w.bank(D1).unwrap().supply_cap,
        (SUPPLY_BASE + SUPPLY_PER_HOLDING) * half / 100
    );
    // Time put on the clock doesn't fill them, and they stop at the least.
    run(&mut w, CLOCK_SECS / 2 - 1, &mut log);
    w.siege.as_mut().unwrap().clock_end += 600 * TICKS_PER_SECOND;
    run(&mut w, 60, &mut log);
    assert_eq!(stores(&w), STORES_LEAST_PERCENT);
}

#[test]
fn nobody_gathers_or_lays_a_new_hall_and_towers_are_capped() {
    let mut w = world();
    let worker = spawn(&mut w, D1, WORKERS, 60, 100);
    let attacker = spawn(&mut w, A, WORKERS, 20, 20);
    let build = |regiment, building, tile| Command::Build {
        regiment,
        building,
        tile,
        turn: 0,
    };
    assert!(!order(&mut w, D1, build(worker, HALL, (60, 110))));
    assert!(
        !order(&mut w, A, build(attacker, HALL, (30, 30))),
        "no camp yet"
    );
    for k in 0..TOWER_CAP {
        let tile = (20 + 3 * i16::from(k), 40);
        assert!(order(&mut w, D1, build(worker, TOWER, tile)), "tower {k}");
    }
    assert!(!order(&mut w, D1, build(worker, TOWER, (20, 50))), "capped");
    assert!(
        !order(
            &mut w,
            D1,
            Command::Gather {
                regiment: worker,
                node: 0
            }
        ),
        "no gathering"
    );
}

#[test]
fn an_attacker_may_lay_a_forward_camp_by_a_holding_it_holds() {
    let mut w = world();
    let mut log = Vec::new();
    spawn(&mut w, A, SOLDIERS, FIELD.0 + 2, FIELD.1);
    run(&mut w, u32::from(TAKE_SECS) + 1, &mut log);
    assert_eq!(w.holdings()[0].holder, Some(A));
    let worker = spawn(&mut w, A, WORKERS, FIELD.0 - 20, FIELD.1);
    let build = Command::Build {
        regiment: worker,
        building: HALL,
        tile: (FIELD.0 as i16 - 10, FIELD.1 as i16),
        turn: 0,
    };
    assert!(order(&mut w, A, build));
}

/// An attacker's supply cap for a defender's `cap`: the test worlds'
/// attackers take the mode's share (Mario, 2026-12-06: the cap matches the
/// chest).
fn attackers(cap: u32) -> u32 {
    cap * ATTACKER_PERCENT / 100
}

#[test]
fn taking_a_holding_shakes_the_defenders_adds_time_and_raises_supply() {
    let mut w = world();
    let mut log = Vec::new();
    let defender = spawn(&mut w, D2, SOLDIERS, 30, 100);
    let morale = |w: &World| w.regiments.get(defender).unwrap().morale_points;
    let clock = w.siege_view().unwrap().clock_end.unwrap();
    assert_eq!(w.bank(A).unwrap().supply_cap, attackers(SUPPLY_BASE));
    assert_eq!(
        w.bank(D1).unwrap().supply_cap,
        SUPPLY_BASE + SUPPLY_PER_HOLDING
    );
    spawn(&mut w, A, SOLDIERS, FIELD.0 + 2, FIELD.1);
    run(&mut w, u32::from(TAKE_SECS) - 2, &mut log);
    assert_eq!(w.holdings()[0].holder, Some(D1), "not yet");
    let before = morale(&w);
    run(&mut w, 3, &mut log);
    assert_eq!(w.holdings()[0].holder, Some(A));
    assert!(log.iter().any(|e| matches!(
        e,
        Event::HoldingTaken {
            holding: 0,
            by: A,
            from: Some(D1)
        }
    )));
    assert!(morale(&w) < before, "ground lost");
    assert_eq!(
        w.siege_view().unwrap().clock_end,
        Some(clock + ADD_SECS * TICKS_PER_SECOND)
    );
    assert_eq!(
        w.bank(A).unwrap().supply_cap,
        attackers(SUPPLY_BASE + SUPPLY_PER_HOLDING)
    );
    let stores = w.siege_view().unwrap().stores;
    assert_eq!(w.bank(D1).unwrap().supply_cap, SUPPLY_BASE * stores / 100);
}

#[test]
fn regiments_up_on_a_walkway_neither_take_nor_hold_a_holding() {
    let mut w = world();
    let mut log = Vec::new();
    let r = spawn(&mut w, A, SOLDIERS, FIELD.0 + 1, FIELD.1);
    let i = w.regiments.resolve(r).unwrap();
    w.regiments.on_wall[i] = true;
    run(&mut w, u32::from(TAKE_SECS) + 2, &mut log);
    assert_eq!(w.holdings()[0].holder, Some(D1));
}

#[test]
fn holding_the_keep_two_minutes_wins_and_a_contest_only_pauses_it() {
    let mut w = world();
    let mut log = Vec::new();
    spawn(&mut w, A, SOLDIERS, KEEP.0 - 2, KEEP.1);
    run(&mut w, u32::from(TAKE_SECS) + 1, &mut log);
    assert_eq!(w.holdings()[1].holder, Some(A));
    run(&mut w, 30, &mut log);
    let held = w.siege_view().unwrap().keep_held;
    assert!(held >= 29 * TICKS_PER_SECOND);
    // A defender slips in: the hold waits, but isn't lost.
    let foe = spawn(&mut w, D1, SOLDIERS, KEEP.0 + 2, KEEP.1 + 1);
    run(&mut w, 5, &mut log);
    let paused = w.siege_view().unwrap().keep_held;
    assert!(
        paused <= held + TICKS_PER_SECOND,
        "paused: {paused} vs {held}"
    );
    assert!(paused >= held, "not started again");
    w.regiments
        .take_damage(w.regiments.resolve(foe).unwrap(), 100_000);
    run(&mut w, KEEP_HOLD_SECS, &mut log);
    let v = w.verdict().expect("decided");
    assert_eq!((v.holder, v.by), (A, Win::Keep));
}

#[test]
fn the_defenders_win_when_the_clock_runs_out() {
    let mut w = world();
    let mut log = Vec::new();
    run(&mut w, CLOCK_SECS - 2, &mut log);
    assert!(w.verdict().is_none());
    run(&mut w, 3, &mut log);
    let v = w.verdict().expect("decided");
    assert_eq!((v.holder, v.by), (D1, Win::Clock));
}

#[test]
fn defenders_share_their_works() {
    let mut w = world();
    let gate = structure_at(&w, (90, 90)).handle;
    assert!(
        order(
            &mut w,
            D2,
            Command::SetGate {
                structure: gate,
                mode: GateMode::Locked
            }
        ),
        "a fellow defender sets the gate"
    );
    assert!(!order(
        &mut w,
        A,
        Command::SetGate {
            structure: gate,
            mode: GateMode::Open
        }
    ));
}

#[test]
fn a_permanent_regiment_that_takes_no_supply_takes_some_in_a_siege() {
    let mut w = world();
    // A type past the roster's two takes nothing anywhere; one whose
    // roster entry takes nothing (as the Concord's Indentured) takes some.
    w.conquest.as_mut().unwrap().units[usize::from(SOLDIERS)].supply = 0;
    spawn(&mut w, A, SOLDIERS, 30, 30);
    assert_eq!(w.bank(A).unwrap().supply_used, BOUND_SUPPLY);
}

#[test]
fn the_maps_wall_lines_are_laid_finished_in_lengths() {
    let w = world();
    let walls: Vec<_> = (w.structures().unwrap().iter())
        .filter(|s| s.building == WALL)
        .collect();
    let row = |owner| {
        walls
            .iter()
            .filter(|s| s.owner == owner && s.tile.1 == 90)
            .count()
    };
    assert_eq!(row(D1), 30, "60 to 89");
    assert_eq!(row(D2), 128 - 93, "93 to the edge, laid in lengths");
    assert!(walls.iter().all(super::structures::StructureView::finished));
    let weak = walls.iter().find(|s| s.owner == D2).unwrap();
    assert_eq!(weak.hp * 100 / weak.max_hp, 50);
}

#[test]
fn the_maps_works_and_walls_go_up_through_woods() {
    let wood = vec![crate::terrain::Cover::Wood as u8; (MAP * MAP) as usize];
    let w = world_on(crate::Ground {
        cover: &wood,
        ..crate::Ground::FLAT
    });
    // Every work stands, the woods under it cleared.
    for tile in [(10, 10), (110, 110), (110, 100), (90, 90), (94, 94)] {
        assert!(structure_at(&w, tile).finished(), "{tile:?}");
    }
    let walls = (w.structures().unwrap().iter())
        .filter(|s| s.building == WALL && s.tile.1 == 90)
        .count();
    assert_eq!(walls, 30 + (128 - 93), "no gaps where the woods stood");
    let open = |x, y| w.terrain.growth(x, y) == crate::terrain::Growth::Open;
    assert!(open(70, 90) && open(11, 11), "cleared under the works");
    assert!(!open(70, 60), "woods away from them stand");
}

/// A beacon on the defenders' ground and a hidden way through the north
/// with its hut, each a holding after the field and the keep.
const BEACON: (i32, i32) = (40, 110);
const HUT: (i32, i32) = (30, 20);
const EDGE: (i32, i32) = (120, 8);
const WAY_X: i32 = 50;

fn beats_world() -> World {
    let holding = |at: (i32, i32), kind, holder| HoldingSetup {
        at: crate::FxVec2::from_ints(at.0, at.1),
        act: 1,
        last: false,
        adds_time: false,
        holder,
        kind,
    };
    let holdings = [
        holding(BEACON, HoldingKind::Beacon, Some(D1)),
        holding(HUT, HoldingKind::Hut { way: 0 }, None),
    ];
    let mut road = [crate::FxVec2::ZERO; ROAD_POINTS];
    road[0] = at((110, 30));
    road[1] = at(KEEP);
    let beacons = [BeaconSetup {
        holding: 2,
        from: at(EDGE),
        road,
        road_len: 2,
        delay_ticks: 60 * TICKS_PER_SECOND,
        hour: None,
    }];
    let relief = [
        ReliefSetup {
            beacon: 0,
            owner: D1,
            unit: SOLDIERS,
        },
        ReliefSetup {
            beacon: 0,
            owner: D1,
            unit: SOLDIERS,
        },
        ReliefSetup {
            beacon: 0,
            owner: D2,
            unit: SOLDIERS,
        },
    ];
    // A way across the whole map, so the north is cut off from the south
    // until it is found.
    let ways = [WaySetup::straight(
        (WAY_X as i16, 0),
        (WAY_X as i16, MAP as i16 - 1),
        3,
    )];
    world_with(
        crate::Ground::FLAT,
        &Beats {
            holdings: &holdings,
            beacons: &beacons,
            relief: &relief,
            ways: &ways,
            ramps: &[],
            hosts: &[],
        },
    )
}

#[test]
fn a_hut_pays_nothing_and_its_way_stays_shut_until_the_attackers_hold_it() {
    let mut w = beats_world();
    let mut log = Vec::new();
    let way = crate::FxVec2::from_ints(WAY_X, 64);
    assert!(!w.nav.standable(A, way), "shut to the attackers");
    assert!(!w.nav.standable(D1, way), "and to everyone");
    assert_eq!(
        w.bank(A).unwrap().supply_cap,
        attackers(SUPPLY_BASE),
        "nobody holds the hut yet"
    );
    spawn(&mut w, A, SOLDIERS, HUT.0 + 2, HUT.1);
    run(&mut w, u32::from(TAKE_SECS) + 2, &mut log);
    assert_eq!(w.holdings()[3].holder, Some(A));
    assert_eq!(
        w.bank(A).unwrap().supply_cap,
        attackers(SUPPLY_BASE),
        "a hut raises no supply"
    );
    assert_eq!(
        w.siege_view().unwrap().clock_end,
        Some(CLOCK_SECS * TICKS_PER_SECOND),
        "nor adds time"
    );
    assert!(!w.siege_ways()[0].open, "held, not yet long enough");
    run(&mut w, HUT_HOLD_SECS, &mut log);
    assert!(w.siege_ways()[0].open);
    assert!(log.iter().any(|e| matches!(e, Event::WayFound { way: 0 })));
    assert!(w.nav.standable(A, way), "open to all");
}

#[test]
fn a_lit_beacon_brings_its_lighters_relief_army_along_its_road() {
    let mut w = beats_world();
    let mut log = Vec::new();
    run(&mut w, 1, &mut log);
    let light = |w: &mut World, p| order(w, p, Command::LightBeacon { beacon: 0 });
    assert!(!light(&mut w, A), "the attackers can't light it");
    assert!(w.may_light(D1, 0));
    assert!(light(&mut w, D1));
    assert!(!light(&mut w, D2), "lit once");
    let (by, comes) = w.siege_beacons()[0].lit.unwrap();
    assert_eq!(by, D1);
    let before = w.regiments.alive.iter().filter(|&&a| a).count();
    while w.tick < comes {
        w.tick(&[]);
        log.extend_from_slice(w.events());
    }
    run(&mut w, 1, &mut log);
    let after = w.regiments.alive.iter().filter(|&&a| a).count();
    assert_eq!(after, before + 2, "D1's two regiments, not D2's");
    assert!(log.iter().any(|e| matches!(
        e,
        Event::ReliefCame {
            beacon: 0,
            owner: D1,
            regiments: 2
        }
    )));
    // They march their road, away from the edge.
    let farthest = |w: &World| {
        (w.regiments.iter())
            .filter(|r| r.owner == D1)
            .map(|r| (r.position - at(EDGE)).length().floor_int())
            .max()
            .unwrap()
    };
    let start = farthest(&w);
    run(&mut w, 20, &mut log);
    assert!(farthest(&w) > start + 10, "on the road");
}

#[test]
fn an_unlit_beacon_whose_ground_the_attackers_hold_cant_be_lit() {
    let mut w = beats_world();
    let mut log = Vec::new();
    spawn(&mut w, A, SOLDIERS, BEACON.0 + 2, BEACON.1);
    run(&mut w, u32::from(TAKE_SECS) + 2, &mut log);
    assert_eq!(w.holdings()[2].holder, Some(A));
    assert!(!w.may_light(D1, 0));
    assert!(!order(&mut w, D1, Command::LightBeacon { beacon: 0 }));
}

/// A ramp site west to east across open ground, clear of the works.
const RAMP_SITE: crate::ramps::RampSetup = crate::ramps::RampSetup {
    foot: (30, 40),
    top: (40, 40),
};

fn ramp_world() -> World {
    world_with(
        crate::Ground::FLAT,
        &Beats {
            ramps: &[RAMP_SITE],
            ..Beats::default()
        },
    )
}

fn ramp_tiles(w: &World) -> Vec<crate::structures::StructureView> {
    (w.structures().unwrap().iter())
        .filter(|v| v.building == RAMP)
        .collect()
}

fn draw_ramp(w: &mut World, player: u8, worker: crate::RegimentHandle) -> bool {
    order(
        w,
        player,
        Command::BuildWall {
            regiment: Some(worker),
            building: RAMP,
            from: (31, 41),
            to: (39, 39),
        },
    )
}

#[test]
fn a_ramp_site_is_shut_until_the_attackers_build_a_ramp_up_it_from_the_foot() {
    let mut w = ramp_world();
    let mut log = Vec::new();
    let middle = at((35, 40)) + FxVec2::new(gc_fixed::Fx::HALF, gc_fixed::Fx::HALF);
    assert!(!w.nav.standable(A, middle), "shut to the attackers");
    assert!(!w.nav.standable(D1, middle), "and to everyone");
    let theirs = spawn(&mut w, D1, WORKERS, 28, 46);
    assert!(!draw_ramp(&mut w, D1, theirs), "only attackers build ramps");
    let worker = spawn(&mut w, A, WORKERS, 28, 40);
    let paid = grub(&w, A);
    assert!(
        !order(
            &mut w,
            A,
            Command::BuildWall {
                regiment: Some(worker),
                building: RAMP,
                from: (31, 50),
                to: (39, 50),
            },
        ),
        "only at a ramp site"
    );
    assert!(draw_ramp(&mut w, A, worker), "drawn near its foot and top");
    let tiles = ramp_tiles(&w);
    let band = RAMP_SITE.tiles();
    assert_eq!(tiles.len(), band.len(), "laid whole");
    assert!(band.iter().all(|&(_, y)| (38..=42).contains(&y)), "5 wide");
    assert_eq!(paid - grub(&w, A), 10 * band.len() as u32);
    // It goes up from the foot: the first tile finished is on the foot row.
    let foot = RAMP_SITE.foot_row(&band);
    let mut first = None;
    for _ in 0..60 * TICKS_PER_SECOND {
        w.tick(&[]);
        if let Some(v) = ramp_tiles(&w).into_iter().find(StructureView::finished) {
            first = Some(v.tile);
            break;
        }
    }
    assert!(foot.contains(&first.expect("a tile finished")), "{first:?}");
    run(&mut w, 300, &mut log);
    assert!(
        ramp_tiles(&w).iter().all(StructureView::finished),
        "built up"
    );
    assert!(w.nav.standable(A, middle), "open now");
    assert!(w.nav.standable(D1, middle), "to everyone");
}

#[test]
fn those_on_a_ramp_tile_that_falls_drop_to_its_foot_hurt() {
    let mut w = ramp_world();
    let mut log = Vec::new();
    let worker = spawn(&mut w, A, WORKERS, 28, 40);
    assert!(draw_ramp(&mut w, A, worker));
    run(&mut w, 360, &mut log);
    assert!(ramp_tiles(&w).iter().all(StructureView::finished));
    let on = spawn(&mut w, A, SOLDIERS, 37, 40);
    let v = |w: &World| w.regiments.iter().find(|r| r.handle == on).unwrap();
    let hp = |w: &World| -> u32 {
        (w.regiments.model_hp(on).unwrap().iter())
            .map(|&h| u32::from(h))
            .sum()
    };
    let before = hp(&w);
    let under = (v(&w).position.x.floor_int(), v(&w).position.y.floor_int());
    let gone = (ramp_tiles(&w).into_iter())
        .find(|t| t.tile == under)
        .expect("standing on the ramp");
    assert!(order(
        &mut w,
        A,
        Command::RemoveStructure {
            structure: gone.handle
        }
    ));
    let r = v(&w);
    assert!(hp(&w) < before, "hurt");
    assert!(r.disorder > 0);
    assert!(
        (r.position - RAMP_SITE.foot_point()).length() < gc_fixed::Fx::from_int(6),
        "at the foot: {:?}",
        r.position
    );
    let shut = at(under) + FxVec2::new(gc_fixed::Fx::HALF, gc_fixed::Fx::HALF);
    assert!(!w.nav.standable(A, shut), "its ground shut again");
}

fn call(w: &mut World, player: u8, what: Move, to: (i32, i32)) -> bool {
    order(
        w,
        player,
        Command::Council {
            what: what as u8,
            at: at(to),
        },
    )
}

/// Banks topped up, so prices don't get in the way.
fn rich(w: &mut World) {
    for p in 0..3 {
        w.conquest
            .as_mut()
            .unwrap()
            .economy
            .refund(p, 40_000, 8_000);
    }
}

fn hp_of(w: &World, r: crate::RegimentHandle) -> u32 {
    let i = w.regiments.resolve(r).expect("still there");
    u32::from(w.regiments.models[i])
}

#[test]
fn an_act_that_falls_is_the_attackers_for_good_and_the_keep_never_is() {
    let mut w = world();
    let mut log = Vec::new();
    let a = spawn(&mut w, A, SOLDIERS, FIELD.0 + 2, FIELD.1);
    run(&mut w, u32::from(TAKE_SECS) + 1, &mut log);
    let falls = |log: &[Event]| {
        (log.iter())
            .filter(|e| matches!(e, Event::ActFallen { .. }))
            .count()
    };
    assert_eq!(falls(&log), 1, "act 2 has no ground, so nobody hears of it");
    assert_eq!(w.siege_view().unwrap().acts_fallen, 2);
    assert!(w.holdings()[0].locked);
    // The defenders walk in unopposed, and get nothing.
    order(
        &mut w,
        A,
        Command::MoveTo {
            regiment: a,
            target: at((20, 64)),
            facing: None,
            files: 0,
            brigade: 0,
            pace: gc_fixed::Fx::ZERO,
        },
    );
    run(&mut w, 30, &mut log);
    spawn(&mut w, D1, SOLDIERS, FIELD.0, FIELD.1);
    run(&mut w, u32::from(TAKE_SECS) + 5, &mut log);
    assert_eq!(w.holdings()[0].holder, Some(A));
    // The keep, once taken, can still be taken back.
    spawn(&mut w, A, SOLDIERS, KEEP.0, KEEP.1);
    run(&mut w, u32::from(TAKE_SECS) + 1, &mut log);
    assert_eq!(w.holdings()[1].holder, Some(A));
    assert!(!w.holdings()[1].locked);
}

#[test]
fn the_clock_waits_while_the_attackers_are_in_the_keep() {
    let mut w = world();
    let mut log = Vec::new();
    run(&mut w, CLOCK_SECS - 3, &mut log);
    let a = spawn(&mut w, A, SOLDIERS, KEEP.0, KEEP.1);
    spawn(&mut w, D1, SOLDIERS, KEEP.0 + 5, KEEP.1);
    run(&mut w, 5, &mut log);
    assert!(w.verdict().is_none(), "they fight on in the keep");
    assert!(w.siege_view().unwrap().extra_time);
    let told = (log.iter()).filter(|e| **e == Event::LastMinute).count();
    assert_eq!(told, 1);
    // Whoever is left standing decides it, well within the most there is.
    let i = w.regiments.resolve(a).unwrap();
    w.hurt(i, 100_000);
    run(&mut w, 1, &mut log);
    assert_eq!(w.verdict().map(|v| v.by), Some(Win::Clock));
    const {
        assert!(
            EXTRA_SECS > KEEP_HOLD_SECS,
            "room for a hold begun at the end"
        );
    }
}

#[test]
fn a_bombardment_gives_warning_then_breaks_men_and_walls_but_no_hall() {
    let mut w = world();
    rich(&mut w);
    spawn(&mut w, A, SOLDIERS, 70, 70);
    let caught = spawn(&mut w, D1, SOLDIERS, 72, 92);
    let mut log = Vec::new();
    let before = grub(&w, A);
    assert!(!call(&mut w, D1, Move::Bombardment, (72, 90)), "not theirs");
    assert!(
        !call(&mut w, A, Move::Bombardment, (72, 10)),
        "out of reach"
    );
    assert_eq!(grub(&w, A), before, "a refusal costs nothing");
    assert!(call(&mut w, A, Move::Bombardment, (72, 90)));
    assert_eq!(before - grub(&w, A), Move::Bombardment.cost().0);
    assert!(!call(&mut w, A, Move::Bombardment, (72, 90)), "resting");
    let men = hp_of(&w, caught);
    let hp = |w: &World| -> u32 {
        (w.structures().unwrap().iter())
            .filter(|s| s.building == WALL && (65..80).contains(&s.tile.0))
            .map(|s| s.hp)
            .sum()
    };
    let wall = hp(&w);
    run(&mut w, council::WARN_SECS - 1, &mut log);
    assert_eq!(
        (hp_of(&w, caught), hp(&w)),
        (men, wall),
        "time to walk clear"
    );
    run(&mut w, council::BARRAGE_SECS + 2, &mut log);
    assert!(hp_of(&w, caught) < men);
    assert!(hp(&w) < wall);
    assert!(w.council_under_way().is_empty());

    let hall = structure_at(&w, (110, 100)).hp;
    spawn(&mut w, A, SOLDIERS, 100, 118);
    run(&mut w, Move::Bombardment.cooldown_secs(), &mut log);
    assert!(call(&mut w, A, Move::Bombardment, (111, 101)));
    run(&mut w, 20, &mut log);
    assert_eq!(structure_at(&w, (110, 100)).hp, hall);
}

#[test]
fn a_mine_fells_the_wall_unless_the_defenders_dig_down_to_it() {
    for dug in [false, true] {
        let mut w = world();
        rich(&mut w);
        spawn(&mut w, A, SOLDIERS, 70, 70);
        let mut log = Vec::new();
        assert!(!call(&mut w, A, Move::Mine, (70, 80)), "no wall there");
        assert!(call(&mut w, A, Move::Mine, (75, 91)));
        if dug {
            spawn(&mut w, D1, SOLDIERS, 75, 93);
        }
        run(&mut w, council::MINE_SECS + 1, &mut log);
        let sprang = (log.iter()).find_map(|e| match *e {
            Event::MineSprung { fell, .. } => Some(fell),
            _ => None,
        });
        let foiled = log.iter().any(|e| matches!(e, Event::MineFoiled { .. }));
        assert_eq!(foiled, dug);
        assert_eq!(sprang.is_some_and(|n| n > 0), !dug, "{sprang:?}");
    }
}

#[test]
fn hosts_come_where_their_side_stands() {
    let host = |owner| HostSetup {
        owner,
        unit: SOLDIERS,
    };
    let hosts = [host(A), host(A), host(D1)];
    let mut w = world_with(
        crate::Ground::FLAT,
        &Beats {
            hosts: &hosts,
            ..Beats::default()
        },
    );
    rich(&mut w);
    assert!(!call(&mut w, D2, Move::Townsfolk, (0, 0)), "none listed");
    assert!(call(&mut w, A, Move::FreshHost, (0, 0)));
    assert!(call(&mut w, D1, Move::Townsfolk, (0, 0)));
    let near = |w: &World, p: u8, to: (i32, i32)| {
        (w.regiments.iter())
            .filter(|r| r.owner == p && crate::generals::near(r.position, at(to), 20))
            .count()
    };
    assert_eq!(near(&w, A, (12, 12)), 2, "by their hall: no holding yet");
    assert_eq!(near(&w, D1, KEEP), 1);
}

#[test]
fn arrows_masons_and_resolve_do_their_work() {
    let mut w = world();
    rich(&mut w);
    let mut log = Vec::new();
    let a = spawn(&mut w, A, SOLDIERS, 70, 70);
    let d = spawn(&mut w, D1, SOLDIERS, 72, 94);
    let (men, ours) = (hp_of(&w, a), hp_of(&w, d));
    assert!(call(&mut w, D1, Move::ArrowStorm, (70, 70)));
    run(&mut w, 20, &mut log);
    assert!(hp_of(&w, a) < men);
    assert_eq!(hp_of(&w, d), ours);
    // Masons mend the weak tower (40%), and the half-whole wall by it.
    let tower = structure_at(&w, (94, 94)).hp;
    assert!(call(&mut w, D1, Move::Masons, (94, 94)));
    run(&mut w, council::MASONS_SECS + 1, &mut log);
    assert!(structure_at(&w, (94, 94)).hp > tower);
    // (The first of them may have broken under the arrows.)
    let a = spawn(&mut w, A, SOLDIERS, 60, 70);
    assert!(call(&mut w, A, Move::GreatAssault, (70, 70)));
    assert!(call(&mut w, D1, Move::StandFast, (72, 94)));
    for r in [a, d] {
        let i = w.regiments.resolve(r).unwrap();
        assert!(w.regiments.steadfast_left[i] > 0);
    }
}

#[test]
fn ground_nobody_holds_goes_with_the_act_and_adds_its_time() {
    let open = HoldingSetup {
        at: at((20, 100)),
        act: 1,
        last: false,
        adds_time: true,
        holder: None,
        kind: HoldingKind::Ground,
    };
    let mut w = world_with(
        crate::Ground::FLAT,
        &Beats {
            holdings: &[open],
            ..Beats::default()
        },
    );
    let mut log = Vec::new();
    let end = w.siege_view().unwrap().clock_end.unwrap();
    spawn(&mut w, A, SOLDIERS, FIELD.0 + 2, FIELD.1);
    run(&mut w, u32::from(TAKE_SECS) + 1, &mut log);
    let ground = w.holdings()[2];
    assert_eq!((ground.holder, ground.locked), (Some(A), true));
    let added = w.siege_view().unwrap().clock_end.unwrap() - end;
    assert_eq!(added, 2 * ADD_SECS * TICKS_PER_SECOND);
}

#[test]
fn an_act_stands_until_the_attackers_hold_half_its_ground() {
    let open = |x| HoldingSetup {
        at: at((x, 100)),
        act: 1,
        last: false,
        adds_time: false,
        holder: None,
        kind: HoldingKind::Ground,
    };
    let holdings = [open(20), open(32)];
    let mut w = world_with(
        crate::Ground::FLAT,
        &Beats {
            holdings: &holdings,
            ..Beats::default()
        },
    );
    let mut log = Vec::new();
    spawn(&mut w, A, SOLDIERS, FIELD.0 + 2, FIELD.1);
    run(&mut w, u32::from(TAKE_SECS) + 1, &mut log);
    assert_eq!(w.siege_view().unwrap().acts_fallen, 0, "one of three");
    spawn(&mut w, A, SOLDIERS, 21, 100);
    run(&mut w, u32::from(TAKE_SECS) + 1, &mut log);
    let locked = w.holdings().iter().filter(|h| h.locked).count();
    assert_eq!(locked, 3, "two of three taken: all of it falls");
}
