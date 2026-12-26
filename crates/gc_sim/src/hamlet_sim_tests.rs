//! Hamlets (see [`crate::hamlets`]) in small Conquest worlds: first
//! contact and passing through, the garrison's fight, the sack and its
//! ruin, the market, gifts, and a garrison reformed after a fight.
//! Mercenary companies are in [`companies`].

mod companies;
mod pleas;

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::{Fx, FxVec2};

use crate::conquest::ConquestUnit;
use crate::events::Event;
use crate::hamlets::{HamletKind, HamletSetup, Hire, REFORM_SECS, RUIN_SECS, Refused};
use crate::nav::CELLS_PER_TILE;
use crate::relations::{START_LIKING, Stance};
use crate::scenario::DRILL_UNITS;
use crate::structures::{Armour, Role, Trap, WallTwist};
use crate::test_util::{order, spawn};
use crate::{
    BuildingStats, Capacities, Command, ConquestSetup, MAX_PARTIES, MatchSetup, PlayerId,
    RegimentHandle, TICKS_PER_SECOND, UnitStats, World,
};

const MAP: u32 = 128;
const SOLDIERS: u16 = 0;
const GARRISON: u16 = 1;
const WORKER: u16 = 2;
const MIDDLE: (i32, i32) = (64, 64);
/// A second hamlet, far from the first.
const FAR: (i32, i32) = (100, 24);

/// A Conquest world on flat ground, players 0 and 1 at war, with `hamlets`
/// (kind, middle), each with a garrison; both players have 1000 Grub and
/// Marrow.
fn world(hamlets: &[(HamletKind, (i32, i32))]) -> World {
    world_with(hamlets, &[], &[])
}

/// As [`world`], with creep camps and frontier sites.
fn world_with(
    hamlets: &[(HamletKind, (i32, i32))],
    camps: &[crate::camps::CampSetup],
    sites: &[crate::sites::SiteSetup],
) -> World {
    world_full(hamlets, camps, sites, &[])
}

/// As [`world_with`], with mercenary companies.
fn world_full(
    hamlets: &[(HamletKind, (i32, i32))],
    camps: &[crate::camps::CampSetup],
    sites: &[crate::sites::SiteSetup],
    companies: &[crate::companies::CompanySetup],
) -> World {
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
        UnitStats {
            models: 4,
            files: 2,
            ..base
        },
    ];
    let mut w = World::new(&MatchSetup {
        seed: 7,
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
    let setups: Vec<HamletSetup> = hamlets
        .iter()
        .map(|&(kind, (x, y))| HamletSetup {
            at: FxVec2::from_ints(x, y),
            kind,
            garrison: Some(GARRISON),
        })
        .collect();
    let posts: Vec<FxVec2> = setups.iter().map(|s| s.at).collect();
    let mut start = [(0, 0); MAX_PARTIES];
    start[0] = (1000, 1000);
    start[1] = (1000, 1000);
    let conquest_units = [
        ConquestUnit::default(),
        ConquestUnit::default(),
        ConquestUnit {
            worker: true,
            ..ConquestUnit::default()
        },
    ];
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
        units: &conquest_units,
        structures: 16,
        posts: &posts,
        start,
        hamlets: &setups,
        hires: [Some(SOLDIERS); crate::hamlets::HIRE_KINDS],
        camps,
        sites,
        companies,
        ..ConquestSetup::default()
    }));
    w
}

fn village() -> World {
    world(&[(HamletKind::Village, MIDDLE)])
}

fn at(p: (i32, i32)) -> FxVec2 {
    FxVec2::from_ints(p.0, p.1)
}

/// Tick `s` seconds with no orders, logging what happens.
fn run(w: &mut World, s: u32, log: &mut Vec<Event>) {
    for _ in 0..s * TICKS_PER_SECOND {
        w.tick(&[]);
        log.extend_from_slice(w.events());
    }
}

fn men(w: &World, h: RegimentHandle) -> u32 {
    w.regiments.get(h).map_or(0, |v| u32::from(v.models))
}

fn hp(w: &World, h: RegimentHandle) -> u32 {
    (w.regiments.model_hp(h)).map_or(0, |hp| hp.iter().map(|&x| u32::from(x)).sum())
}

fn garrison(w: &World, k: usize) -> RegimentHandle {
    w.hamlets().nth(k).unwrap().garrison.unwrap()
}

fn stance(w: &World, k: usize, p: PlayerId) -> Stance {
    w.hamlet_opinion(k, p).unwrap().stance
}

fn liking(w: &World, k: usize, p: PlayerId) -> i32 {
    w.hamlet_opinion(k, p).unwrap().liking
}

/// Player `p`'s soldiers, put down at `from`, attack the garrison of
/// hamlet `k`; the hamlet turns Hostile to them within two seconds.
fn attack_garrison(w: &mut World, k: usize, p: PlayerId, from: (i32, i32)) -> RegimentHandle {
    let g = garrison(w, k);
    let mine = spawn(w, p, SOLDIERS, from.0, from.1);
    assert!(order(
        w,
        p,
        Command::Attack {
            regiment: mine,
            target: g,
        }
    ));
    let mut log = Vec::new();
    run(w, 2, &mut log);
    assert_eq!(stance(w, k, p), Stance::Hostile, "Hostile within 2 s");
    mine
}

/// Kill hamlet `k`'s garrison outright.
fn kill_garrison(w: &mut World, k: usize) {
    let g = garrison(w, k);
    let i = w.regiments.resolve(g).unwrap();
    w.regiments.take_damage(i, 10_000);
}

/// Player `p`'s soldiers attack the garrison of hamlet `k` from `from`,
/// the garrison is killed, and the attacker is marched to the middle of
/// the green to hold it.
fn raid(w: &mut World, k: usize, p: PlayerId, from: (i32, i32)) -> RegimentHandle {
    let raider = attack_garrison(w, k, p, from);
    kill_garrison(w, k);
    let mid = at(MIDDLE);
    assert!(order(
        w,
        p,
        Command::MoveTo {
            regiment: raider,
            target: mid + FxVec2::from_ints(0, -2),
            facing: None,
            files: 0,
            brigade: 0,
            pace: Fx::ZERO,
        }
    ));
    raider
}

fn sacks(log: &[Event]) -> Vec<(PlayerId, u32, u32)> {
    log.iter()
        .filter_map(|e| match *e {
            Event::HamletSacked {
                hamlet: 0,
                by,
                grub,
                marrow,
                ..
            } => Some((by, grub, marrow)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_regiment_marching_through_a_neutral_green_never_engages_the_garrison() {
    let mut w = village();
    let g = garrison(&w, 0);
    let (g_men, base_liking) = (men(&w, g), liking(&w, 0, 0));
    let mine = spawn(&mut w, 0, SOLDIERS, 34, 64);
    let mine_men = men(&w, mine);
    assert!(order(
        &mut w,
        0,
        Command::MoveTo {
            regiment: mine,
            target: FxVec2::from_ints(94, 64),
            facing: None,
            files: 0,
            brigade: 0,
            pace: Fx::ZERO,
        }
    ));
    let mut log = Vec::new();
    run(&mut w, 60, &mut log);
    let v = w.regiments.get(mine).unwrap();
    assert!(v.position.x.floor_int() >= 90, "through to the far side");
    assert_eq!(men(&w, mine), mine_men, "the marcher keeps every man");
    assert_eq!(men(&w, g), g_men, "the garrison keeps every man");
    assert_eq!(stance(&w, 0, 0), Stance::Neutral);
    assert_eq!(liking(&w, 0, 0), base_liking, "nothing done to it");
    assert!(
        log.iter().any(|e| matches!(
            e,
            Event::HamletMet { hamlet: 0, players, .. } if players & 1 == 1
        )),
        "the hamlet is met by the marcher"
    );
}

#[test]
fn an_attack_on_the_garrison_turns_the_hamlet_hostile_and_its_kin_wary() {
    let mut w = world(&[(HamletKind::Village, MIDDLE), (HamletKind::Village, FAR)]);
    let g = garrison(&w, 0);
    let g_hp = hp(&w, g);
    let soldiers = spawn(&mut w, 0, SOLDIERS, 50, 64);
    let mut log = Vec::new();
    assert!(order(
        &mut w,
        0,
        Command::Attack {
            regiment: soldiers,
            target: g,
        }
    ));
    run(&mut w, 2, &mut log);
    assert_eq!(stance(&w, 0, 0), Stance::Hostile, "Hostile within 2 s");
    assert_eq!(stance(&w, 1, 0), Stance::Wary, "the kin hamlet is Wary");
    assert_eq!(
        stance(&w, 0, 1),
        Stance::Neutral,
        "the other player untouched"
    );
    assert_eq!(
        stance(&w, 1, 1),
        Stance::Neutral,
        "the other player untouched"
    );
    run(&mut w, 30, &mut log);
    assert!(hp(&w, g) < g_hp, "the garrison fights back");
    assert!(
        log.iter().any(|e| matches!(
            e,
            Event::HamletStance {
                hamlet: 0,
                player: 0,
                stance: Stance::Hostile
            }
        )),
        "the change of stance is reported"
    );
}

#[test]
fn a_garrison_killed_and_the_green_held_is_sacked_and_the_store_goes_to_the_raider() {
    let mut w = village();
    let before = w.bank(0).unwrap();
    raid(&mut w, 0, 0, (50, 64));
    let mut log = Vec::new();
    run(&mut w, 60, &mut log);
    assert_eq!(sacks(&log), vec![(0, 400, 100)]);
    let after = w.bank(0).unwrap();
    assert_eq!(after.grub, before.grub + 400);
    assert_eq!(after.marrow, before.marrow + 100);
    assert!(w.hamlets().next().unwrap().ruined);
}

#[test]
fn a_worker_holding_the_green_does_not_sack_it() {
    let mut w = village();
    let attacker = attack_garrison(&mut w, 0, 0, (50, 64));
    kill_garrison(&mut w, 0);
    // The attacker stands back, so only the worker is on the green.
    assert!(order(
        &mut w,
        0,
        Command::MoveTo {
            regiment: attacker,
            target: FxVec2::from_ints(20, 64),
            facing: None,
            files: 0,
            brigade: 0,
            pace: Fx::ZERO,
        }
    ));
    let worker = spawn(&mut w, 0, WORKER, 64, 62);
    let mut log = Vec::new();
    run(&mut w, 40, &mut log);
    assert!(sacks(&log).is_empty(), "a worker does not sack");
    assert!(w.regiments.get(worker).is_some());
    assert_eq!(w.bank(0).unwrap().grub, 1000, "no loot");
}

#[test]
fn an_enemy_regiment_near_the_sacker_stops_the_sack_timer() {
    let mut w = village();
    raid(&mut w, 0, 0, (50, 64));
    spawn(&mut w, 1, SOLDIERS, 72, 64);
    let mut log = Vec::new();
    run(&mut w, 40, &mut log);
    assert!(
        sacks(&log).is_empty(),
        "held by the other side near the green"
    );
    assert_eq!(w.bank(0).unwrap().grub, 1000, "no loot");
}

#[test]
fn a_sacked_village_ruins_then_rebuilds_still_hostile_to_its_raider() {
    let mut w = village();
    let raider = raid(&mut w, 0, 0, (50, 64));
    let mut log = Vec::new();
    run(&mut w, 60, &mut log);
    assert_eq!(sacks(&log).len(), 1);
    assert!(w.hamlets().next().unwrap().ruined, "ruined after the sack");
    // The raider marches off, so the green is free to rebuild on.
    assert!(order(
        &mut w,
        0,
        Command::MoveTo {
            regiment: raider,
            target: FxVec2::from_ints(20, 20),
            facing: None,
            files: 0,
            brigade: 0,
            pace: Fx::ZERO,
        }
    ));
    run(&mut w, RUIN_SECS + 5, &mut log);
    let v = w.hamlets().next().unwrap();
    assert!(!v.ruined, "rebuilt");
    assert!(v.garrison.is_some(), "with a new garrison");
    assert!(
        log.iter()
            .any(|e| matches!(e, Event::HamletRaised { hamlet: 0, .. }))
    );
    assert_eq!(
        stance(&w, 0, 0),
        Stance::Hostile,
        "still Hostile to the raider"
    );
}

#[test]
fn a_sacked_bazaar_is_razed_and_never_rebuilds() {
    let mut w = world(&[(HamletKind::Bazaar, MIDDLE)]);
    raid(&mut w, 0, 0, (50, 64));
    let mut log = Vec::new();
    run(&mut w, 60, &mut log);
    assert_eq!(sacks(&log).len(), 1, "sacked");
    run(&mut w, RUIN_SECS + 5, &mut log);
    let v = w.hamlets().next().unwrap();
    assert!(v.razed);
    assert!(!v.ruined);
    assert!(
        !log.iter().any(|e| matches!(e, Event::HamletRaised { .. })),
        "a razed Bazaar is not raised"
    );
}

#[test]
fn a_worker_trades_marrow_at_a_village_and_the_price_rises() {
    let mut w = village();
    let worker = spawn(&mut w, 0, WORKER, 58, 64);
    let quote = w.barter_check(0, worker, 0, true).unwrap();
    assert_eq!((quote.grub, quote.marrow), (100, 25));
    assert!(order(
        &mut w,
        0,
        Command::Barter {
            trader: worker,
            hamlet: 0,
            buy: true,
        }
    ));
    let bank = w.bank(0).unwrap();
    assert_eq!(bank.grub, 900);
    assert_eq!(bank.marrow, 1025);
    // 4 Grub a Marrow, 5% dearer after one lot bought: 4.2.
    let price = w.hamlets().next().unwrap().price;
    let want = Fx::from_ratio(42, 10);
    assert!(
        (price - want).abs() < Fx::from_ratio(1, 100),
        "price {price:?}"
    );
    assert!(liking(&w, 0, 0) > START_LIKING, "trade wins liking");
}

#[test]
fn a_hostile_hamlet_refuses_to_trade_and_an_unknown_one_refuses_too() {
    let mut w = world(&[(HamletKind::Village, MIDDLE), (HamletKind::Village, FAR)]);
    let worker = spawn(&mut w, 0, WORKER, 58, 64);
    let far_worker = spawn(&mut w, 1, WORKER, 10, 10);
    assert_eq!(
        w.barter_check(1, far_worker, 0, true),
        Err(Refused::Unknown),
        "player 1 has never come near"
    );
    attack_garrison(&mut w, 0, 0, (50, 64));
    assert_eq!(w.barter_check(0, worker, 0, true), Err(Refused::Hostile));
}

#[test]
fn ten_lots_of_marrow_cost_a_fifth_to_a_third_more_than_the_first() {
    let mut w = village();
    let worker = spawn(&mut w, 0, WORKER, 58, 64);
    let first = w.barter_check(0, worker, 0, true).unwrap().marrow;
    let mut got = 0;
    for _ in 0..10 {
        got += w.barter_check(0, worker, 0, true).unwrap().marrow;
        assert!(order(
            &mut w,
            0,
            Command::Barter {
                trader: worker,
                hamlet: 0,
                buy: true,
            }
        ));
    }
    assert_eq!(got, 197, "the price rises 5% a lot");
    let dearer = (first * 10 * 100 / got) as i32 - 100;
    assert!((20..=35).contains(&dearer), "{dearer}% dearer per Marrow");
}

#[test]
fn a_gift_of_one_lot_raises_liking_by_five_and_twenty_five_is_the_cap() {
    let mut w = village();
    let _worker = spawn(&mut w, 0, WORKER, 58, 64);
    let base = liking(&w, 0, 0);
    assert!(order(&mut w, 0, Command::Gift { hamlet: 0, lots: 1 }));
    assert_eq!(liking(&w, 0, 0), base + 5);
    for _ in 0..4 {
        assert!(order(&mut w, 0, Command::Gift { hamlet: 0, lots: 1 }));
    }
    assert_eq!(liking(&w, 0, 0), base + 25);
    assert!(order(&mut w, 0, Command::Gift { hamlet: 0, lots: 1 }));
    assert_eq!(liking(&w, 0, 0), base + 25, "capped");
}

#[test]
fn a_garrison_killed_without_a_sack_is_raised_again_after_reform_secs() {
    let mut w = village();
    kill_garrison(&mut w, 0);
    let mut log = Vec::new();
    run(&mut w, REFORM_SECS - 5, &mut log);
    assert!(w.hamlets().next().unwrap().garrison.is_none());
    run(&mut w, 10, &mut log);
    assert!(w.hamlets().next().unwrap().garrison.is_some());
    assert!(
        log.iter()
            .any(|e| matches!(e, Event::HamletRaised { hamlet: 0, .. }))
    );
}

#[test]
fn a_sacked_hamlets_trade_post_is_closed_until_it_is_raised() {
    let mut w = village();
    raid(&mut w, 0, 0, (50, 64));
    let mut log = Vec::new();
    run(&mut w, 60, &mut log);
    assert_eq!(sacks(&log).len(), 1, "sacked");
    assert!(
        w.economy().unwrap().post_closed(0),
        "the ruined post is closed"
    );
    assert_eq!(w.trade_posts().len(), 1, "the post is still listed");
    run(&mut w, RUIN_SECS + 5, &mut log);
    assert!(!w.economy().unwrap().post_closed(0), "reopened when raised");
}

/// Player 0's hall, and their soldiers at `from`, then a second for the
/// hamlet to meet them.
fn at_hamlet(w: &mut World, from: (i32, i32)) -> RegimentHandle {
    // Player 0's hall, for supply.
    let hall = Command::SpawnStructure {
        building: 0,
        tile: (10, 110),
        turn: 0,
    };
    assert!(order(w, 0, hall));
    let mine = spawn(w, 0, SOLDIERS, from.0, from.1);
    let mut log = Vec::new();
    run(w, 1, &mut log);
    mine
}

fn hire(w: &mut World, kind: Hire) -> bool {
    order(
        w,
        0,
        Command::Hire {
            hamlet: 0,
            kind: kind as u8,
        },
    )
}

/// Player 0's regiments not in `but`.
fn hired(w: &World, but: &[RegimentHandle]) -> Vec<RegimentHandle> {
    (w.regiments.iter())
        .filter(|r| r.owner == 0 && !but.contains(&r.handle))
        .map(|r| r.handle)
        .collect()
}

#[test]
fn a_militia_hire_costs_its_fee_and_first_minute_then_upkeep_each_minute() {
    let mut w = village();
    let mine = at_hamlet(&mut w, (58, 64));
    let q = w.hire_check(0, 0, Hire::Militia).unwrap();
    assert_eq!((q.now.grub, q.upkeep.grub), (77, 22));
    let before = w.bank(0).unwrap().grub;
    assert!(hire(&mut w, Hire::Militia));
    assert_eq!(w.bank(0).unwrap().grub, before - 77);
    let merc = hired(&w, &[mine]);
    assert_eq!(merc.len(), 1, "one mercenary on the green");
    assert!(w.contract_of(merc[0]).is_some());
    assert_eq!(w.stall(0).unwrap().0, 1, "one left in the pool");
    let mut log = Vec::new();
    run(&mut w, 61, &mut log);
    assert_eq!(
        w.bank(0).unwrap().grub,
        before - 77 - 22,
        "a minute's upkeep"
    );
    assert!(w.bank(0).unwrap().supply_used >= 3, "it takes supply");
}

#[test]
fn unpaid_upkeep_warns_then_the_mercenary_leaves_without_a_corpse() {
    let mut w = village();
    let mine = at_hamlet(&mut w, (58, 64));
    assert!(hire(&mut w, Hire::Militia));
    let merc = hired(&w, &[mine])[0];
    let grub = w.bank(0).unwrap().grub;
    assert!(w.conquest.as_mut().unwrap().economy.spend(0, grub, 0));
    let mut log = Vec::new();
    run(&mut w, 61, &mut log);
    assert!(
        log.iter()
            .any(|e| matches!(e, Event::UpkeepUnpaid { owner: 0, .. }))
    );
    assert!(w.regiments.get(merc).is_some(), "warned, still here");
    run(&mut w, 60, &mut log);
    assert!(
        log.iter()
            .any(|e| matches!(e, Event::MercenaryLeft { owner: 0, .. }))
    );
    assert!(w.regiments.get(merc).is_none(), "gone");
    assert!(w.contract_of(merc).is_none());
}

#[test]
fn a_missed_minute_is_owed_with_the_next() {
    let mut w = village();
    let mine = at_hamlet(&mut w, (58, 64));
    assert!(hire(&mut w, Hire::Militia));
    let merc = hired(&w, &[mine])[0];
    let grub = w.bank(0).unwrap().grub;
    assert!(w.conquest.as_mut().unwrap().economy.spend(0, grub, 0));
    let mut log = Vec::new();
    run(&mut w, 61, &mut log);
    assert!(w.contract_of(merc).unwrap().overdue, "warned");
    // Enough for one minute, not two: it leaves.
    let economy = &mut w.conquest.as_mut().unwrap().economy;
    economy.refund(0, 30, 0);
    run(&mut w, 60, &mut log);
    assert!(w.regiments.get(merc).is_none(), "one minute is not enough");
}

#[test]
fn a_villages_pool_of_two_runs_dry_and_refills_one_every_three_minutes() {
    let mut w = village();
    at_hamlet(&mut w, (58, 64));
    assert!(hire(&mut w, Hire::Militia));
    assert!(hire(&mut w, Hire::Militia));
    assert_eq!(w.hire_check(0, 0, Hire::Militia), Err(Refused::NoneLeft));
    assert_eq!(
        w.hire_check(0, 0, Hire::Slingers),
        Err(Refused::NoneLeft),
        "a Village hires out no Slingers"
    );
    let mut log = Vec::new();
    run(&mut w, crate::hamlets::POOL_REFILL_SECS + 2, &mut log);
    assert!(w.hire_check(0, 0, Hire::Militia).is_ok());
}

#[test]
fn a_mercenary_is_dismissed_out_of_a_fight_and_a_hire_needs_a_regiment_there() {
    let mut w = village();
    assert_eq!(w.hire_check(0, 0, Hire::Militia), Err(Refused::Unknown));
    let mine = at_hamlet(&mut w, (58, 64));
    assert!(hire(&mut w, Hire::Militia));
    let merc = hired(&w, &[mine])[0];
    assert!(order(&mut w, 0, Command::Dismiss { regiment: merc }));
    let mut log = Vec::new();
    run(&mut w, 1, &mut log);
    assert!(w.regiments.get(merc).is_none());
    // Walk away: no regiment there, no hire.
    let i = w.regiments.resolve(mine).unwrap();
    w.regiments.take_damage(i, 10_000);
    run(&mut w, 1, &mut log);
    assert_eq!(w.hire_check(0, 0, Hire::Militia), Err(Refused::Absent));
}

#[test]
fn a_wary_hamlet_hires_out_nothing() {
    let mut w = world(&[(HamletKind::Village, MIDDLE), (HamletKind::Village, FAR)]);
    at_hamlet(&mut w, (58, 64));
    attack_garrison(&mut w, 1, 0, (92, 24));
    assert_eq!(stance(&w, 0, 0), Stance::Wary, "its kin heard");
    assert_eq!(w.hire_check(0, 0, Hire::Militia), Err(Refused::Wary));
}

#[test]
fn a_rumour_costs_sixty_reaches_sixty_four_tiles_and_comes_once_in_ninety_seconds() {
    let mut w = village();
    at_hamlet(&mut w, (58, 64));
    assert_eq!(
        w.rumour_check(0, 0, at((64 + 70, 64))),
        Err(Refused::TooFar)
    );
    let before = w.bank(0).unwrap().grub;
    assert!(order(
        &mut w,
        0,
        Command::Rumour {
            hamlet: 0,
            at: at((100, 100)),
        }
    ));
    assert_eq!(w.bank(0).unwrap().grub, before - 60);
    assert_eq!(w.rumours().len(), 1);
    assert_eq!(w.rumour_check(0, 0, at((100, 100))), Err(Refused::Busy));
    let mut log = Vec::new();
    run(&mut w, crate::hamlets::RUMOUR_SECS + 1, &mut log);
    assert!(w.rumours().is_empty(), "forgotten");
    run(&mut w, 60, &mut log);
    assert!(w.rumour_check(0, 0, at((100, 100))).is_ok());
}

#[test]
fn a_town_stocks_two_items_and_a_village_none() {
    let mut w = world(&[(HamletKind::Town, MIDDLE), (HamletKind::Village, FAR)]);
    let mut log = Vec::new();
    run(&mut w, 1, &mut log);
    let stock = w.stall(0).unwrap().1;
    assert_eq!(stock.iter().flatten().count(), 2);
    assert_eq!(w.stall(1).unwrap().1.iter().flatten().count(), 0);
}

#[test]
fn a_sack_empties_the_pool() {
    let mut w = village();
    let raider = raid(&mut w, 0, 0, (50, 64));
    let mut log = Vec::new();
    run(&mut w, crate::hamlets::SACK_SECS + 6, &mut log);
    assert_eq!(sacks(&log).len(), 1);
    assert!(w.regiments.get(raider).is_some());
    assert_eq!(w.stall(0).unwrap().0, 0);
}

// Frontier sites (see [`crate::sites`]).

use crate::sites::{CACHE, ROB, SiteKind, SiteSetup};

/// A village in the middle, and one site of `kind` at `SITE` (a caravan's
/// attackers, a garrison-strength camp, five tiles east of it).
fn site_world(kind: SiteKind) -> World {
    let camp = crate::camps::CampSetup {
        at: at((SITE.0 + 5, SITE.1)),
        creeps: [Some(GARRISON), None, None, None],
        grub: 0,
        marrow: 0,
        prize: 0,
        boss: false,
    };
    let guarded = kind == SiteKind::Caravan;
    let site = SiteSetup {
        at: at(SITE),
        kind,
        camp: guarded.then_some(0),
        caravan: guarded.then_some(WORKER),
    };
    let camps = if guarded { vec![camp] } else { Vec::new() };
    world_with(&[(HamletKind::Village, MIDDLE)], &camps, &[site])
}

const SITE: (i32, i32) = (30, 100);

fn bank(w: &World, p: PlayerId) -> (u32, u32) {
    let b = w.bank(p).unwrap();
    (b.grub, b.marrow)
}

#[test]
fn the_first_regiment_at_a_waystation_finds_it_and_takes_its_cache() {
    let mut w = site_world(SiteKind::Waystation);
    let before = bank(&w, 0);
    spawn(&mut w, 1, SOLDIERS, SITE.0 - 15, SITE.1);
    let mut log = Vec::new();
    run(&mut w, 2, &mut log);
    assert_eq!(
        w.sites()[0].seen,
        0b10,
        "found from within the meeting distance"
    );
    assert_eq!(w.sites()[0].taken, None, "too far to take it");
    spawn(&mut w, 0, SOLDIERS, SITE.0 + 2, SITE.1);
    run(&mut w, 2, &mut log);
    assert_eq!(w.sites()[0].taken, Some(0));
    assert_eq!(bank(&w, 0), (before.0 + CACHE.0, before.1 + CACHE.1));
    assert!(
        log.iter()
            .any(|e| matches!(e, Event::CacheTaken { player: 0, .. }))
    );
}

#[test]
fn a_titan_scar_is_claimed_once_and_watched_for_the_match() {
    let mut w = site_world(SiteKind::Scar);
    spawn(&mut w, 1, SOLDIERS, SITE.0, SITE.1 + 2);
    let mut log = Vec::new();
    run(&mut w, 2, &mut log);
    assert_eq!(w.sites()[0].taken, Some(1));
    spawn(&mut w, 0, SOLDIERS, SITE.0 + 2, SITE.1);
    run(&mut w, 2, &mut log);
    assert_eq!(w.sites()[0].taken, Some(1), "the first claim holds");
    assert_eq!(
        w.sites.watches().collect::<Vec<_>>(),
        vec![(1, at(SITE))],
        "its claimer keeps a watch there"
    );
}

#[test]
fn a_lost_caravan_is_rescued_by_clearing_its_attackers() {
    let mut w = site_world(SiteKind::Caravan);
    let caravan = w.sites()[0].caravan.expect("the caravan is on the field");
    let before = (bank(&w, 0), liking(&w, 0, 0));
    spawn(&mut w, 0, SOLDIERS, SITE.0 + 5, SITE.1 - 3);
    let mut log = Vec::new();
    run(&mut w, 1, &mut log);
    let creep = w.camps.list[0].members[0].unwrap();
    let i = w.regiments.resolve(creep).unwrap();
    w.regiments.take_damage(i, 10_000);
    run(&mut w, 3, &mut log);
    assert!(
        log.iter()
            .any(|e| matches!(e, Event::CaravanRescued { player: 0, .. }))
    );
    assert_eq!(w.sites()[0].taken, Some(0));
    assert!(w.regiments.get(caravan).is_none(), "it goes on its way");
    assert_eq!(bank(&w, 0).0, before.0.0 + crate::sites::RESCUE_GRUB);
    assert!(liking(&w, 0, 0) > before.1, "the village hears of it");
}

#[test]
fn a_lost_caravan_robbed_pays_more_and_every_hamlet_hears() {
    let mut w = site_world(SiteKind::Caravan);
    let rob = Command::Rob { site: 0 };
    assert!(!order(&mut w, 0, rob), "nobody of theirs there");
    let before = (bank(&w, 0), liking(&w, 0, 0));
    spawn(&mut w, 0, SOLDIERS, SITE.0 - 4, SITE.1);
    let mut log = Vec::new();
    run(&mut w, 1, &mut log);
    assert_eq!(w.rob_check(0, 0), Ok(ROB));
    assert!(order(&mut w, 0, rob));
    let robbed = |e: &Event| matches!(e, Event::CaravanRobbed { player: 0, .. });
    assert!(
        w.events().iter().any(robbed),
        "told in the tick it was robbed"
    );
    let after = bank(&w, 0);
    assert_eq!((after.0 - before.0.0, after.1 - before.0.1), ROB);
    assert!(liking(&w, 0, 0) < before.1);
    assert!(!order(&mut w, 1, rob), "robbed once");
}

#[test]
fn a_lost_caravan_nobody_saves_goes_two_minutes_after_it_is_seen() {
    let mut w = site_world(SiteKind::Caravan);
    let mut log = Vec::new();
    run(&mut w, 30, &mut log);
    assert!(w.sites()[0].caravan.is_some(), "it waits unseen");
    spawn(&mut w, 1, SOLDIERS, SITE.0 - 15, SITE.1);
    run(&mut w, crate::sites::CARAVAN_SECS - 5, &mut log);
    assert!(w.sites()[0].caravan.is_some());
    run(&mut w, 10, &mut log);
    assert!(w.sites()[0].caravan.is_none());
    assert!(log.iter().any(|e| matches!(e, Event::CaravanGone { .. })));
    assert_eq!(w.sites()[0].taken, None);
}
