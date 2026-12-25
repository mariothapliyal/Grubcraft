//! Titan Events, Shrines and Gut Fog (see [`crate::titan`],
//! [`crate::shrines`] and [`crate::gut_fog`]) in small Conquest worlds.

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::FxVec2;

use crate::conquest::ConquestUnit;
use crate::economy::{NodeSetup, Resource};
use crate::events::Event;
use crate::gut_fog::{BANK_TILES, GutFogLevel, GutFogSetup};
use crate::nav::CELLS_PER_TILE;
use crate::powers::Meter;
use crate::scenario::DRILL_UNITS;
use crate::shrines::CAPTURE_SECS;
use crate::structures::{Armour, Role, Trap, WallTwist};
use crate::test_util::spawn;
use crate::titan::{BEACON_SECS, BLOODSEEP_GRUB, HEARTBEAT_TILES, TitanSetup};
use crate::{
    BuildingStats, Capacities, ConquestSetup, MAX_PARTIES, MatchSetup, TICKS_PER_SECOND, UnitStats,
    Victories, Win, World,
};

const MAP: u32 = 128;
const SOLDIERS: u16 = 0;
/// The fastest tempo: the first Tremor at 72 s, the Heart's beat at 60 s.
const QUICK: u32 = 10;
const SEEP: (i32, i32) = (64, 64);
const VEIN: (i32, i32) = (30, 90);
const HEART: (i32, i32) = (96, 32);

fn at(p: (i32, i32)) -> FxVec2 {
    FxVec2::from_ints(p.0, p.1)
}

/// A small Conquest world with one map seep and one guarded vein, the
/// Bloodseep at `SEEP`, the Heart at `HEART` and a Shrine at `shrine`;
/// Titan Events only if `titan`.
fn world(titan: bool, shrine: Option<(i32, i32)>, fog: GutFogLevel) -> World {
    world_for(titan, shrine, fog, Victories::default())
}

/// [`world`], played for `victories` (in fog of war, if for any).
fn world_for(
    titan: bool,
    shrine: Option<(i32, i32)>,
    fog: GutFogLevel,
    victories: Victories,
) -> World {
    let side = (MAP as i32 * CELLS_PER_TILE) as usize;
    let nav = vec![1u8; side * side];
    let units: [UnitStats; 1] = [DRILL_UNITS[0]];
    let mut w = World::new(&MatchSetup {
        seed: 11,
        capacities: Capacities { regiments: 32 },
        units: &units,
        map_tiles: MAP,
        nav: &nav,
        teams: &[0, 1],
        ground: crate::Ground::FLAT,
        champions: false,
        sky: crate::Sky::STILL,
        generals: false,
    });
    let nodes = [
        NodeSetup {
            resource: Resource::Grub,
            at: at((20, 20)),
            amount: 2000,
        },
        NodeSetup {
            resource: Resource::Marrow,
            at: at(VEIN),
            amount: 900,
        },
    ];
    let seeps = [at(SEEP)];
    let blooms = [1u16];
    let shrines: Vec<FxVec2> = shrine.into_iter().map(at).collect();
    let low = [at((40, 40)), at((80, 80))];
    let mut start = [(0, 0); MAX_PARTIES];
    start[0] = (1000, 1000);
    start[1] = (1000, 1000);
    let mut meters = [Meter::NotBuilt; MAX_PARTIES];
    meters[0] = Meter::Honor;
    let hall = BuildingStats {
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
        supply: 20,
        flags: 0,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: WallTwist::None,
        trap: Trap::None,
    };
    assert!(w.conquest(&ConquestSetup {
        buildings: &[hall],
        units: &[ConquestUnit::default()],
        structures: 16,
        nodes: &nodes,
        start,
        build_percent: QUICK,
        heart: Some(at(HEART)),
        victories,
        meters,
        titan: titan.then_some(TitanSetup {
            bloodseeps: &seeps,
            blooms: &blooms,
        }),
        shrines: &shrines,
        gut_fog: GutFogSetup {
            level: fog,
            low: &low
        },
        ..ConquestSetup::default()
    }));
    w
}

fn run(w: &mut World, secs: u32, log: &mut Vec<Event>) {
    for _ in 0..secs * TICKS_PER_SECOND {
        w.tick(&[]);
        log.extend_from_slice(w.events());
    }
}

/// Whether the economy lists node `n` (a sealed Bloodseep isn't).
fn listed(w: &World, n: u16) -> bool {
    w.economy().unwrap().nodes().any(|v| v.index == n)
}

/// The first Tremor's tick at the quick tempo.
fn first_tremor() -> u32 {
    crate::conquest::at_tempo(12 * 60 * TICKS_PER_SECOND, QUICK)
}

#[test]
fn a_tremor_raises_a_beacon_then_opens_a_sealed_bloodseep() {
    let mut w = world(true, None, GutFogLevel::Off);
    let seep = w.titan().seeps().next().unwrap();
    assert_eq!(seep.node, 2, "after the map's nodes");
    assert!(!listed(&w, seep.node), "sealed: not listed, not gathered");
    let open = first_tremor() / TICKS_PER_SECOND;
    let mut log = Vec::new();
    run(&mut w, open - BEACON_SECS - 1, &mut log);
    assert!(w.beacon_at(w.tick_count()).is_none());
    run(&mut w, 2, &mut log);
    assert!(
        log.iter()
            .any(|e| matches!(e, Event::TremorBeacon { seep: 0, .. }))
    );
    assert!(w.beacon_at(w.tick_count()).is_some());
    assert!(!listed(&w, seep.node));
    run(&mut w, BEACON_SECS, &mut log);
    assert!(
        log.iter()
            .any(|e| matches!(e, Event::BloodseepOpened { node: 2, .. }))
    );
    let v = (w.economy().unwrap().nodes())
        .find(|v| v.index == 2)
        .unwrap();
    assert_eq!((v.resource, v.left), (Resource::Grub, BLOODSEEP_GRUB));
    assert!(w.titan().seeps().next().unwrap().open);
    assert!(w.beacon_at(w.tick_count()).is_none());
}

#[test]
fn a_bloodseep_is_gathered_at_twice_a_seeps_rate() {
    let w = world(true, None, GutFogLevel::Off);
    let e = w.economy().unwrap();
    assert_eq!(e.rate_percent(0), 100);
    assert_eq!(e.rate_percent(2), crate::titan::BLOODSEEP_PERCENT);
}

#[test]
fn regiments_on_a_bloodseeps_ground_step_off_before_it_opens() {
    let mut w = world(true, None, GutFogLevel::Off);
    let r = spawn(&mut w, 0, SOLDIERS, SEEP.0, SEEP.1);
    let mut log = Vec::new();
    run(&mut w, first_tremor() / TICKS_PER_SECOND + 1, &mut log);
    let p = w.regiments.position(r).unwrap();
    assert!(
        (p - at(SEEP)).length() > gc_fixed::Fx::from_int(crate::titan::SEEP_TILES),
        "stepped off: {p:?}"
    );
}

#[test]
fn a_marrow_bloom_fills_a_guarded_vein_again() {
    let mut w = world(true, None, GutFogLevel::Off);
    w.conquest.as_mut().unwrap().economy.drain(1, 500);
    let mut log = Vec::new();
    // Blooms come from minute 15 plus 4 to 7 minutes, at the quick tempo.
    run(&mut w, 23 * 60 / 10 + 2, &mut log);
    assert!(
        log.iter()
            .any(|e| matches!(e, Event::MarrowBloom { node: 1, .. }))
    );
    let v = (w.economy().unwrap().nodes())
        .find(|v| v.index == 1)
        .unwrap();
    assert_eq!(v.left, v.full);
}

#[test]
fn the_heartbeat_heals_and_steadies_only_those_near_the_heart() {
    let mut w = world(true, None, GutFogLevel::Off);
    let near = spawn(&mut w, 0, SOLDIERS, HEART.0 + 4, HEART.1);
    let far = spawn(&mut w, 1, SOLDIERS, HEART.0 - HEARTBEAT_TILES - 10, HEART.1);
    for h in [near, far] {
        let i = w.regiments.resolve(h).unwrap();
        // Half a soldier's hit points: one wounded, none killed.
        w.regiments
            .take_damage(i, u32::from(DRILL_UNITS[0].hp_per_model / 2));
    }
    let hurt = |w: &World, h| {
        w.regiments
            .model_hp(h)
            .unwrap()
            .iter()
            .map(|&x| u32::from(x))
            .sum::<u32>()
    };
    let (near0, far0) = (hurt(&w, near), hurt(&w, far));
    let mut log = Vec::new();
    // The Heart beats from 60 s at the quick tempo, for 30 s.
    run(&mut w, 70, &mut log);
    assert!(log.iter().any(|e| matches!(e, Event::Heartbeat { .. })));
    assert!(hurt(&w, near) > near0, "healed");
    assert_eq!(hurt(&w, far), far0, "too far");
}

/// At the quick tempo the Heart opens at 120 s and the Titan stirs at 180 s
/// and 216 s. A hold from the start is cut short each time, but never won
/// at the very moment.
#[test]
fn the_titan_wakes_and_a_shorter_hold_wins() {
    let won = |titan: bool| {
        let mut w = world_for(titan, None, GutFogLevel::Off, Victories::BOTH);
        spawn(&mut w, 0, SOLDIERS, HEART.0 + 2, HEART.1);
        let mut holds = Vec::new();
        while w.verdict().is_none() {
            run(&mut w, 1, &mut Vec::new());
            holds.push(w.heart().unwrap().hold / TICKS_PER_SECOND);
        }
        holds.dedup();
        let v = w.verdict().unwrap();
        assert_eq!((v.holder, v.by), (0, Win::Heart));
        (v.tick.div_ceil(TICKS_PER_SECOND), holds)
    };
    let (asleep, holds) = won(false);
    assert!((299..=302).contains(&asleep), "{asleep}");
    assert_eq!(holds, [180]);
    let (woken, holds) = won(true);
    assert!((274..=278).contains(&woken), "{woken}");
    assert_eq!(holds, [180, 120, 60]);
}

#[test]
fn a_woken_titans_beat_shows_everyone_who_stands_at_the_heart() {
    let mut w = world_for(true, None, GutFogLevel::Off, Victories::BOTH);
    let mine = spawn(&mut w, 0, SOLDIERS, HEART.0 + 2, HEART.1);
    let waiting = spawn(&mut w, 0, SOLDIERS, HEART.0 + HEARTBEAT_TILES + 5, HEART.1);
    spawn(&mut w, 1, SOLDIERS, 20, 100);
    let mut log = Vec::new();
    // It beats at 120 s too, but sleeps still.
    run(&mut w, 125, &mut log);
    assert!(w.titan().beating(w.tick_count()) && !w.sees(1, mine));
    run(&mut w, 50, &mut log);
    assert!(!w.sees(1, mine));
    run(&mut w, 10, &mut log);
    assert!(w.sees(1, mine), "the beat at 180 s shows it");
    assert!(!w.sees(1, waiting), "but not who waits further off");
    run(&mut w, 40, &mut log);
    assert!(!w.sees(1, mine), "and it is hidden again after");
}

#[test]
fn with_titan_events_off_nothing_happens() {
    let mut w = world(false, None, GutFogLevel::Off);
    assert!(!w.titan().on());
    let mut log = Vec::new();
    run(&mut w, first_tremor() / TICKS_PER_SECOND + 5, &mut log);
    assert!(!log.iter().any(|e| matches!(
        e,
        Event::TremorBeacon { .. }
            | Event::BloodseepOpened { .. }
            | Event::Heartbeat { .. }
            | Event::MarrowBloom { .. }
    )));
}

#[test]
fn a_shrine_is_taken_in_twenty_seconds_unless_contested_and_earns_honor() {
    let shrine = (64, 20);
    let mut w = world(false, Some(shrine), GutFogLevel::Off);
    let mine = spawn(&mut w, 0, SOLDIERS, shrine.0 + 2, shrine.1);
    let mut log = Vec::new();
    run(&mut w, u32::from(CAPTURE_SECS) - 3, &mut log);
    assert_eq!(w.shrines()[0].holder, None, "not yet");
    // A foe comes: contested, the clock waits.
    let foe = spawn(&mut w, 1, SOLDIERS, shrine.0 - 2, shrine.1 + 3);
    run(&mut w, 10, &mut log);
    assert_eq!(w.shrines()[0].holder, None, "contested");
    w.regiments
        .take_damage(w.regiments.resolve(foe).unwrap(), 100_000);
    run(&mut w, 6, &mut log);
    assert_eq!(w.shrines()[0].holder, Some(0));
    assert!(log.iter().any(|e| matches!(
        e,
        Event::ShrineTaken {
            shrine: 0,
            by: 0,
            from: None
        }
    )));
    // Its holder, a Clans player, earns Honor from it.
    let honor = |w: &World| w.conquest.as_ref().unwrap().honor.points(0);
    let before = honor(&w);
    run(&mut w, 31, &mut log);
    assert!(honor(&w) > before, "Honor from a held Shrine");
    // Another side retakes it once the holder is gone.
    w.regiments
        .take_damage(w.regiments.resolve(mine).unwrap(), 100_000);
    spawn(&mut w, 1, SOLDIERS, shrine.0, shrine.1 + 2);
    run(&mut w, u32::from(CAPTURE_SECS) + 2, &mut log);
    assert_eq!(w.shrines()[0].holder, Some(1));
}

#[test]
fn fog_banks_start_on_low_ground_and_drift() {
    let mut w = world(false, None, GutFogLevel::Heavy);
    let banks = w.gut_fog.banks().to_vec();
    assert_eq!(banks.len(), 4);
    assert!(
        banks
            .iter()
            .all(|b| b.at == at((40, 40)) || b.at == at((80, 80)))
    );
    assert!(w.gut_fog.covers(banks[0].at));
    let edge = banks[0].at + FxVec2::from_ints(BANK_TILES + 2, 0);
    assert!(!w.gut_fog.covers(edge) || banks.iter().any(|b| b.at != banks[0].at));
    let mut log = Vec::new();
    run(&mut w, 400, &mut log);
    let moved = (w.gut_fog.banks().iter())
        .zip(&banks)
        .any(|(a, b)| a.to != b.to || a.at != b.at);
    assert!(moved, "a bank set off within its longest wait");
    let none = world(false, None, GutFogLevel::Off);
    assert!(none.gut_fog.banks().is_empty());
}
