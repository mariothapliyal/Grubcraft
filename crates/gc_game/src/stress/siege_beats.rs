//! A Siege's story beats played through (docs/48, "Story beats"): the
//! defender lights the beacon and its relief army comes in at the map's
//! edge and marches its road; the attackers hold the hut and the hidden
//! way opens; and the dam the map lays is worked by whoever holds the
//! holding by it: the defender opens its spillway on the ford below, and
//! once the attackers take the holding it is theirs to work.

use gc_fixed::FxVec2;
use gc_sim::events::Event;
use gc_sim::siege::{
    BeaconSetup, DamSetup, HUT_HOLD_SECS, HoldingKind, HoldingSetup, ROAD_POINTS, ReliefSetup,
    SiegeSetup, TAKE_SECS, WaySetup, WorkSetup,
};
use gc_sim::{Command, PlayerId, TICKS_PER_SECOND, World};

use super::arena::{Arena, Real, SOUTH, centre, of, order, spawn, until_ticks};
use super::{Report, Scenario, seconds};
use gc_sim::scenario::NORTH;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-beats",
    about: "a beacon lit and its relief arriving, a hidden way found, a held dam's spillway worked by its holder",
    budget_ms: 3_000,
    run,
};

const TILES: u32 = 128;
const SECOND: u32 = TICKS_PER_SECOND;
const ATTACKER: PlayerId = 0;
const DEFENDER: PlayerId = 1;
/// The river runs south in columns 46 to 49, with a ford above the dam in
/// its stretch and one far below it.
const RIVER: core::ops::Range<i32> = 46..50;
const FORD_ABOVE: core::ops::Range<i32> = 50..54;
const FORD_BELOW: core::ops::Range<i32> = 96..100;
/// The dam's walkway, three rows from row 56, across the river.
const DAM: ((i16, i16), (i16, i16)) = ((43, 57), (52, 57));
/// The holdings: the dam's yard, the beacon, the hut and the keep.
const DAM_YARD: (i32, i32) = (36, 50);
const BEACON: (i32, i32) = (100, 24);
const HUT: (i32, i32) = (20, 30);
const KEEP: (i32, i32) = (108, 12);
/// The hidden way: a track east to west across the map's west side.
const WAY: ((i16, i16), (i16, i16)) = ((0, 40), (40, 40));
const ON_WAY: (i32, i32) = (20, 40);
/// Where the relief comes in, and its road.
const EDGE: (i32, i32) = (116, 116);
const ROAD: [(i32, i32); 2] = [(100, 70), BEACON];
const RELIEF_DELAY_SECS: u32 = 30;
const RELIEF: usize = 3;
/// How long the relief is watched on its road.
const MARCH_SECS: u32 = 30;
/// The longest the reservoir is given to fill (setting up, untimed).
const FILL_LIMIT_SECS: u32 = 400;

fn at(t: (i32, i32)) -> FxVec2 {
    FxVec2::from_ints(t.0, t.1)
}

fn run(real: &Real, report: &mut Report) {
    let mut arena = Arena::new(TILES);
    arena.river(RIVER, 0..TILES as i32);
    arena.ford(RIVER, FORD_ABOVE);
    arena.ford(RIVER, FORD_BELOW);
    arena.flowing(SOUTH);
    let mut world = arena.world(real, 3, 1_000);
    let [yari, katana, _] = real.ember_line();
    let keep = real.building("Castle Keep");
    let holding = |t, kind, holder| HoldingSetup {
        at: at(t),
        act: 1,
        last: false,
        adds_time: false,
        holder,
        kind,
    };
    let holdings = [
        holding(DAM_YARD, HoldingKind::Dam { dam: 0 }, Some(DEFENDER)),
        holding(BEACON, HoldingKind::Beacon, Some(DEFENDER)),
        holding(HUT, HoldingKind::Hut { way: 0 }, None),
        HoldingSetup {
            last: true,
            ..holding(KEEP, HoldingKind::Ground, Some(DEFENDER))
        },
    ];
    let mut road = [FxVec2::ZERO; ROAD_POINTS];
    for (p, &t) in road.iter_mut().zip(&ROAD) {
        *p = at(t);
    }
    let relief: Vec<ReliefSetup> = (0..RELIEF)
        .map(|_| ReliefSetup {
            beacon: 0,
            owner: DEFENDER,
            unit: yari,
        })
        .collect();
    let laid = world.siege(&SiegeSetup {
        attackers: 1 << ATTACKER,
        clock_ticks: 0,
        attacker_percent: 130,
        holdings: &holdings,
        works: &[
            WorkSetup {
                building: keep,
                tile: (10, 110),
                turn: 0,
                owner: ATTACKER,
                hp_percent: 100,
            },
            WorkSetup {
                building: keep,
                tile: (112, 4),
                turn: 0,
                owner: DEFENDER,
                hp_percent: 100,
            },
        ],
        lines: &[],
        beacons: &[BeaconSetup {
            holding: 1,
            from: at(EDGE),
            road,
            road_len: ROAD.len() as u8,
            delay_ticks: RELIEF_DELAY_SECS * SECOND,
            hour: None,
        }],
        relief: &relief,
        ways: &[WaySetup {
            from: WAY.0,
            to: WAY.1,
            width: 3,
        }],
        dams: &[DamSetup {
            building: real.building("Stone Weir"),
            from: DAM.0,
            to: DAM.1,
            width: 3,
            owner: DEFENDER,
        }],
    });
    report.check("the Siege is laid with its beats", laid);
    report.check(
        "the map's dam is laid",
        world.flood().rivers().dams().len() == 1,
    );
    beacon(report, &mut world);
    hidden_way(report, &mut world, katana);
    dam(report, &mut world, katana);
}

/// The defender lights the beacon, and its relief army comes and marches.
fn beacon(report: &mut Report, world: &mut World) {
    let lit = report.tick(
        world,
        &[order(DEFENDER, Command::LightBeacon { beacon: 0 })],
    );
    report.check("the defender lights the beacon", lit.commands_applied == 1);
    let again = report.tick(
        world,
        &[order(ATTACKER, Command::LightBeacon { beacon: 0 })],
    );
    report.check("the attackers can't", again.commands_applied == 0);
    let comes = world.siege_beacons()[0].lit.map_or(0, |l| l.1);
    let mut came = None;
    while world.tick_count() <= comes + SECOND {
        report.tick(world, &[]);
        for e in world.events() {
            if let Event::ReliefCame { regiments, .. } = *e {
                came = Some(regiments);
            }
        }
    }
    report.metric("relief regiments come", came.unwrap_or(0));
    report.check(
        "its relief army comes, every regiment of it",
        came == Some(RELIEF as u8),
    );
    // How far the nearest of them still has to go: to the road's end.
    let road = at(ROAD[ROAD.len() - 1]);
    let gap = |w: &World| {
        (w.regiments.iter())
            .filter(|r| r.owner == DEFENDER)
            .map(|r| (r.position - road).length().floor_int())
            .min()
            .unwrap_or(i32::MAX)
    };
    let start = gap(world);
    for _ in 0..MARCH_SECS * SECOND {
        report.tick(world, &[]);
    }
    let end = gap(world);
    report.metric("relief's way still to go on its road, tiles", end);
    report.check("the relief marches its road", end + 10 < start);
}

/// The attackers hold the hut, and the hidden way opens.
fn hidden_way(report: &mut Report, world: &mut World, unit: u16) {
    let way = at(ON_WAY);
    report.check(
        "the hidden way is shut before it is found",
        !world.nav().standable(ATTACKER, way),
    );
    spawn(world, ATTACKER, &[(unit, centre(HUT.0 + 2, HUT.1))], NORTH);
    let mut found = None;
    for t in 0..(u32::from(TAKE_SECS) + HUT_HOLD_SECS + 5) * SECOND {
        report.tick(world, &[]);
        if world
            .events()
            .iter()
            .any(|e| matches!(e, Event::WayFound { way: 0 }))
        {
            found = Some(t);
            break;
        }
    }
    report.metric("hidden way found after", seconds(found));
    report.check("holding the hut finds the hidden way", found.is_some());
    report.check(
        "and it is open to all",
        world.nav().standable(ATTACKER, way) && world.nav().standable(DEFENDER, way),
    );
}

/// The dam's holder works its spillway: first the defender, then the
/// attackers once they take its holding.
fn dam(report: &mut Report, world: &mut World, unit: u16) {
    let full = until_ticks(world, FILL_LIMIT_SECS, |w| w.flood().rivers().dam_loaded(0));
    report.check("the reservoir fills", full.is_some());
    let tile = world.flood().rivers().dams()[0].tiles()[0];
    let spill = |report: &mut Report, world: &mut World, player, open| {
        let r = report.tick(
            world,
            &[order(
                player,
                Command::Spillway {
                    structure: tile,
                    open,
                },
            )],
        );
        r.commands_applied == 1
    };
    let theirs = spill(report, world, ATTACKER, true);
    report.check("the attackers can't work the defender's dam", !theirs);
    let opened = spill(report, world, DEFENDER, true);
    let front = world
        .flood()
        .rivers()
        .fronts()
        .any(gc_sim::rivers::Front::from_dam);
    report.check("its holder opens the spillway", opened && front);
    let shut = spill(report, world, DEFENDER, false);
    report.check("and shuts it again", shut);
    // The attackers take the dam's holding.
    let takers = spawn(
        world,
        ATTACKER,
        &[(unit, centre(DAM_YARD.0 + 2, DAM_YARD.1))],
        NORTH,
    );
    for _ in 0..(u32::from(TAKE_SECS) + 3) * SECOND {
        report.tick(world, &[]);
    }
    let taken = world.holdings()[0].holder == Some(ATTACKER);
    report.check("the attackers take the dam's holding", taken);
    report.check(
        "now its owner can't work it",
        world.spillway_refusal(DEFENDER, tile, false).is_some()
            && world.spillway_refusal(DEFENDER, tile, true).is_some(),
    );
    report.check(
        "and they, its holders, can",
        world.works_dam(ATTACKER, 0) && !world.works_dam(DEFENDER, 0),
    );
    report.metric("dam takers standing", of(world, &takers).count());
}
