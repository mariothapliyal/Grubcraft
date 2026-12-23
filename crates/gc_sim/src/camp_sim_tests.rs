//! Foreclose (see [`crate::camps`]) in one small Conquest world: a camp
//! serves the Concord for the power's duration, then walks home whole; a
//! camp spent in its service is gone and pays nobody.

use alloc::vec;

use gc_fixed::{Fx, FxVec2};

use crate::camps::{CampSetup, Mood};
use crate::conquest::ConquestUnit;
use crate::nav::CELLS_PER_TILE;
use crate::powers::{Meter, PowerEffect, PowerStats, PowerTarget};
use crate::scenario::DRILL_UNITS;
use crate::structures::{Armour, Role, Trap, WallTwist};
use crate::test_util::{order, spawn};
use crate::{
    BuildingStats, Capacities, Command, ConquestSetup, MAX_PARTIES, MatchSetup, TICKS_PER_SECOND,
    TITAN_SPAWN, UnitStats, World,
};

const MAP: u32 = 128;
const HALL: u16 = 0;
const SOLDIERS: u16 = 0;
const CREEPS: u16 = 1;
const FORECLOSE: u8 = 0;
const SERVES: u32 = 10;
const POST: (i32, i32) = (90, 90);

fn world() -> World {
    let side = (MAP as i32 * CELLS_PER_TILE) as usize;
    let nav = vec![1u8; side * side];
    let base = DRILL_UNITS[0];
    let units = [
        base,
        UnitStats {
            models: 8,
            files: 4,
            hp_per_model: 20,
            morale: 0,
            ..base
        },
    ];
    let mut w = World::new(&MatchSetup {
        seed: 5,
        capacities: Capacities { regiments: 16 },
        units: &units,
        map_tiles: MAP,
        nav: &nav,
        teams: &[0, 1],
        ground: crate::Ground::FLAT,
        champions: false,
        sky: crate::Sky::STILL,
        generals: false,
    });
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
    let trained = ConquestUnit {
        supply: 2,
        cost_grub: 120,
        trained_at: Some(HALL),
        tier: 1,
        ..ConquestUnit::default()
    };
    let powers = [PowerStats {
        tier: 1,
        cost: 60,
        meter: Meter::Tithe,
        cooldown_ticks: 0,
        duration_ticks: SERVES * TICKS_PER_SECOND,
        effect: PowerEffect::Foreclose { tiles: 12 },
    }];
    let camps = [CampSetup {
        at: FxVec2::from_ints(POST.0, POST.1),
        creeps: [Some(CREEPS), Some(CREEPS), None, None],
        grub: 50,
        marrow: 50,
        prize: 0,
        boss: false,
    }];
    let mut start = [(0, 0); MAX_PARTIES];
    start[0] = (1000, 1000);
    let mut meters = [Meter::NotBuilt; MAX_PARTIES];
    meters[0] = Meter::Tithe;
    assert!(w.conquest(&ConquestSetup {
        buildings: &[hall],
        units: &[trained, ConquestUnit::default()],
        structures: 16,
        start,
        powers: &powers,
        meters,
        camps: &camps,
        ..ConquestSetup::default()
    }));
    let spawn_hall = Command::SpawnStructure {
        building: HALL,
        tile: (10, 10),
        turn: 0,
    };
    assert!(order(&mut w, 0, spawn_hall));
    w.conquest.as_mut().unwrap().tithe.gain(0, 200);
    w
}

fn cast(w: &mut World, x: i32, y: i32) -> bool {
    let target = PowerTarget::Point(FxVec2::from_ints(x, y));
    order(
        w,
        0,
        Command::UsePower {
            power: FORECLOSE,
            target,
        },
    )
}

fn creeps(w: &World) -> impl Iterator<Item = crate::RegimentView> + '_ {
    let post = FxVec2::from_ints(POST.0, POST.1);
    w.regiments
        .iter()
        .filter(move |r| r.unit == CREEPS && (r.position - post).length() < Fx::from_int(40))
}

fn seconds(w: &mut World, s: u32) {
    for _ in 0..s * TICKS_PER_SECOND {
        w.tick(&[]);
    }
}

#[test]
fn a_foreclosed_camp_serves_then_walks_home_whole() {
    let mut w = world();
    assert_eq!(creeps(&w).count(), 2);
    assert!(creeps(&w).all(|r| r.owner == TITAN_SPAWN));
    assert!(!cast(&mut w, 30, 30), "no camp near there");
    assert_eq!(
        w.bank(0).unwrap().tithe,
        200,
        "a refused cast costs nothing"
    );
    assert!(cast(&mut w, POST.0 - 6, POST.1));
    assert_eq!(w.bank(0).unwrap().tithe, 140);
    assert!(creeps(&w).all(|r| r.owner == 0), "they serve the caster");
    assert_eq!(w.camps().next().unwrap().master, Some(0));
    assert!(!cast(&mut w, POST.0, POST.1), "a camp serves one master");
    // The caster marches one off and it is hurt.
    let one = creeps(&w).next().unwrap().handle;
    let go = Command::MoveTo {
        regiment: one,
        target: FxVec2::from_ints(70, 70),
        facing: None,
        files: 0,
        brigade: 0,
        pace: Fx::ZERO,
    };
    assert!(order(&mut w, 0, go));
    let i = w.regiments.resolve(one).unwrap();
    w.regiments.take_damage(i, 30);
    seconds(&mut w, SERVES + 1);
    let camp = w.camps().next().unwrap();
    assert_eq!(camp.master, None);
    assert_eq!(camp.mood, Mood::Home);
    assert!(creeps(&w).all(|r| r.owner == TITAN_SPAWN));
    let hp = w.regiments.model_hp(one).unwrap();
    assert!(hp.iter().all(|&x| x == 20), "home whole: {hp:?}");
}

#[test]
fn a_foreclosed_creep_forgets_its_masters_orders_when_it_goes_home() {
    let mut w = world();
    assert!(cast(&mut w, POST.0 - 6, POST.1));
    let one = creeps(&w).next().unwrap().handle;
    // Late enough that it is still on the way when the time is up.
    seconds(&mut w, SERVES - 2);
    let go = |x: i32| crate::orders::Step::Move {
        target: FxVec2::from_ints(x, 70),
        facing: None,
        files: 0,
        pace: Fx::ZERO,
        hunt: true,
        brigade: 0,
    };
    assert!(order(
        &mut w,
        0,
        Command::AttackMove {
            regiment: one,
            target: FxVec2::from_ints(60, 70),
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            brigade: 0,
        }
    ));
    assert!(order(
        &mut w,
        0,
        Command::Then {
            regiment: one,
            step: go(70),
        }
    ));
    seconds(&mut w, 4);
    assert_eq!(w.camps().next().unwrap().master, None);
    let r = creeps(&w).find(|r| r.handle == one).unwrap();
    assert!(!r.hunting && r.queued == 0, "{r:?}");
    seconds(&mut w, 40);
    let r = creeps(&w).find(|r| r.handle == one).unwrap();
    let strayed = (r.position - FxVec2::from_ints(POST.0, POST.1)).length();
    assert!(strayed < Fx::from_int(8), "{strayed:?} tiles from its post");
}

#[test]
fn a_camp_spent_in_service_is_gone_and_pays_nobody() {
    let mut w = world();
    let enemy = spawn(&mut w, 1, SOLDIERS, 20, 100);
    let _ = enemy;
    assert!(cast(&mut w, POST.0, POST.1));
    let bank = w.bank(0).unwrap();
    let serving: alloc::vec::Vec<_> = creeps(&w).map(|r| r.handle).collect();
    for h in serving {
        let i = w.regiments.resolve(h).unwrap();
        w.regiments.take_damage(i, 10_000);
    }
    seconds(&mut w, 2);
    let camp = w.camps().next().unwrap();
    assert_eq!(camp.mood, Mood::Cleared);
    assert_eq!(camp.cleared_by, None);
    assert_eq!(w.bank(0).unwrap().grub, bank.grub, "no loot");
}
