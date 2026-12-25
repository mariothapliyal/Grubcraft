//! Pleas (see [`crate::pleas`]): each kind asked, answered, kept or let go.

use super::*;
use crate::camps::CampSetup;
use crate::hamlets::UPKEEP_SECS;
use crate::pleas::*;
use crate::relations::Deed;
use crate::structures::Breaker;

const HALL: (i32, i32) = (40, 60);
const THEIR_HALL: (i32, i32) = (120, 120);
const CAMP: (i32, i32) = (64, 90);

fn camp(creeps: usize) -> CampSetup {
    let mut c = CampSetup {
        at: at(CAMP),
        creeps: [None; 4],
        grub: 0,
        marrow: 0,
        prize: 0,
        boss: false,
    };
    c.creeps[..creeps].fill(Some(GARRISON));
    c
}

/// A village in the middle that player 0 has met, a main building of each
/// player's, and the clock at `second`.
fn plea_world(second: u32, camps: &[CampSetup]) -> World {
    let mut w = world_with(&[(HamletKind::Village, MIDDLE)], camps, &[]);
    for (p, tile) in [(0, HALL), (1, THEIR_HALL)] {
        let hall = Command::SpawnStructure {
            building: 0,
            tile: (tile.0 as i16, tile.1 as i16),
            turn: 0,
        };
        assert!(order(&mut w, p, hall));
    }
    w.hamlets.list[0].known = 0b1;
    w.tick = second * TICKS_PER_SECOND;
    w
}

fn ends(log: &[Event]) -> Vec<(PlayerId, PleaKind, PleaEnd)> {
    log.iter()
        .filter_map(|e| match *e {
            Event::PleaEnded { player, plea, end } => Some((player, plea.kind, end)),
            _ => None,
        })
        .collect()
}

fn clear_camp(w: &mut World, by: PlayerId) {
    let mut log = Vec::new();
    spawn(w, by, SOLDIERS, CAMP.0 - 5, CAMP.1);
    run(w, 1, &mut log);
    for m in w.camps.list[0].members.into_iter().flatten() {
        let i = w.regiments.resolve(m).unwrap();
        w.regiments.take_damage(i, 10_000);
    }
}

/// Asked for its grain at two minutes, with the camp cleared by `by`.
fn grain_world(by: PlayerId) -> (World, Vec<Event>) {
    let mut w = plea_world(FIRST_SECS - 3, &[camp(1)]);
    let mut log = Vec::new();
    run(&mut w, 2, &mut log);
    assert_eq!(w.plea(0), None, "nobody asks before two minutes");
    run(&mut w, 2, &mut log);
    let plea = w.plea(0).expect("asked");
    assert_eq!((plea.kind, plea.at), (PleaKind::SeedGrain, at(CAMP)));
    assert!(
        log.iter()
            .any(|e| matches!(e, Event::PleaMade { player: 0, .. }))
    );
    assert_eq!(w.plea(1), None, "the other has not met it");
    clear_camp(&mut w, by);
    run(&mut w, 2, &mut log);
    (w, log)
}

#[test]
fn the_grain_left_for_the_hamlet_brings_a_militia_with_three_minutes_paid() {
    let (mut w, mut log) = grain_world(0);
    assert!(w.plea(0).unwrap().grain, "it lies there");
    assert!(log.iter().any(|e| matches!(e, Event::GrainFound { .. })));
    let (before, bank_before) = (liking(&w, 0, 0), bank(&w, 0));
    run(&mut w, GRAIN_SECS + 1, &mut log);
    assert_eq!(ends(&log), [(0, PleaKind::SeedGrain, PleaEnd::Answered)]);
    assert_eq!(w.plea(0), None);
    let hired = log.iter().find_map(|e| match *e {
        Event::Hired { regiment, .. } => Some(regiment),
        _ => None,
    });
    let c = *w.contract_of(hired.expect("a Militia")).unwrap();
    assert_eq!((c.owner, c.kind), (0, Hire::Militia));
    assert!((11..=12).contains(&(liking(&w, 0, 0) - before)));
    run(&mut w, FREE_SECS - 5, &mut log);
    assert_eq!(bank(&w, 0), bank_before, "nothing paid yet");
    run(&mut w, 10, &mut log);
    assert_eq!(bank(&w, 0).0, bank_before.0 - c.upkeep.grub);
    assert!(
        w.contract_of(c.regiment).unwrap().due > w.tick + (UPKEEP_SECS - 10) * TICKS_PER_SECOND
    );
}

#[test]
fn the_grain_kept_is_a_robbery() {
    let (mut w, mut log) = grain_world(0);
    assert!(!order(&mut w, 1, Command::KeepGrain), "not theirs to keep");
    let (before, grub) = (liking(&w, 0, 0), bank(&w, 0).0);
    assert!(order(&mut w, 0, Command::KeepGrain));
    log.extend_from_slice(w.events());
    assert_eq!(bank(&w, 0).0, grub + GRAIN_GRUB);
    assert!((-20..=-19).contains(&(liking(&w, 0, 0) - before)));
    assert!(!order(&mut w, 0, Command::KeepGrain), "once");
    run(&mut w, GRAIN_SECS + 1, &mut log);
    assert_eq!(ends(&log), [(0, PleaKind::SeedGrain, PleaEnd::Kept)]);
    assert!(!log.iter().any(|e| matches!(e, Event::Hired { .. })));
}

#[test]
fn a_camp_somebody_else_clears_ends_the_plea_with_no_blame() {
    let (w, log) = grain_world(1);
    assert_eq!(ends(&log), [(0, PleaKind::SeedGrain, PleaEnd::Lapsed)]);
    assert!(!w.hamlets.ledger.remembers(0, 0, Deed::Answered));
    assert_eq!(w.hamlets.services.contracts.len(), 0);
}

#[test]
fn a_militia_with_no_supply_for_it_is_paid_in_grub() {
    let (mut w, mut log) = grain_world(0);
    let grub = bank(&w, 0).0;
    // The hall falls: no supply.
    let hall = w.structures().unwrap().iter().find(|s| s.owner == 0);
    let gone = Command::RemoveStructure {
        structure: hall.unwrap().handle,
    };
    assert!(order(&mut w, 0, gone));
    run(&mut w, GRAIN_SECS + 1, &mut log);
    assert_eq!(ends(&log).len(), 1);
    assert_eq!(bank(&w, 0).0, grub + THANKS_GRUB);
}

#[test]
fn a_big_camp_is_not_named_before_five_minutes() {
    let mut w = plea_world(FIRST_SECS, &[camp(4)]);
    let mut log = Vec::new();
    run(&mut w, 5, &mut log);
    assert_eq!(w.plea(0), None);
    w.tick = BIG_CAMP_SECS * TICKS_PER_SECOND;
    run(&mut w, 2, &mut log);
    assert_eq!(w.plea(0).map(|p| p.kind), Some(PleaKind::SeedGrain));
}

#[test]
fn a_plea_ignored_lapses_and_the_next_comes_after_a_while() {
    let mut w = plea_world(FIRST_SECS, &[camp(1)]);
    let mut log = Vec::new();
    run(&mut w, 2, &mut log);
    let was = w.plea(0).unwrap();
    let before = liking(&w, 0, 0);
    run(&mut w, PleaKind::SeedGrain.lasts_secs() + 2, &mut log);
    assert_eq!(ends(&log), [(0, was.kind, PleaEnd::Lapsed)]);
    assert_eq!(liking(&w, 0, 0), before);
    run(&mut w, GAP_SECS - 10, &mut log);
    assert_eq!(w.plea(0), None);
    run(&mut w, 12, &mut log);
    assert!(w.plea(0).is_some());
    // None from a quarter of an hour.
    let mut late = plea_world(LAST_SECS, &[camp(1)]);
    run(&mut late, 5, &mut log);
    assert_eq!(late.plea(0), None);
}

#[test]
fn a_guard_on_the_green_wins_friendly_prices_for_a_while() {
    let mut w = plea_world(PleaKind::Guard.from_secs(), &[]);
    let mut log = Vec::new();
    run(&mut w, 3, &mut log);
    assert_eq!(w.plea(0), None, "nothing to fear");
    // Player 1, once a raider here, is about.
    w.hamlets.ledger.remember(0, 1, Deed::Raided, 1);
    let raider = spawn(&mut w, 1, SOLDIERS, MIDDLE.0 + 30, MIDDLE.1);
    run(&mut w, 3, &mut log);
    assert_eq!(w.plea(0).map(|p| p.kind), Some(PleaKind::Guard));
    let usual = w.hamlets.quote(0, 0, true).unwrap().marrow;
    spawn(&mut w, 0, SOLDIERS, MIDDLE.0, MIDDLE.1 - 4);
    // An engine stands no guard.
    let kind = core::mem::replace(&mut w.roster[usize::from(SOLDIERS)].breaker, Breaker::Siege);
    run(&mut w, 5, &mut log);
    assert_eq!(w.plea(0).unwrap().stood, 0);
    w.roster[usize::from(SOLDIERS)].breaker = kind;
    run(&mut w, GUARD_SECS - 5, &mut log);
    assert!(w.plea(0).is_some(), "not a minute yet");
    run(&mut w, 8, &mut log);
    assert_eq!(ends(&log), [(0, PleaKind::Guard, PleaEnd::Answered)]);
    assert!(w.favour(0, 0).is_some());
    assert_eq!(stance(&w, 0, 0), Stance::Neutral);
    assert!(w.hamlets.quote(0, 0, true).unwrap().marrow > usual);
    // (With the raider gone, or it would ask for a guard again.)
    w.regiments.despawn(raider);
    // Unless they turn it Wary.
    w.hamlets.ledger.remember(0, 0, Deed::Attacked, 1);
    run(&mut w, 2, &mut log);
    assert!(w.favour(0, 0).is_some());
    assert!(
        w.hamlets
            .quote(0, 0, true)
            .is_none_or(|q| q.marrow <= usual)
    );
    run(&mut w, FAVOUR_SECS + 3, &mut log);
    assert_eq!(w.favour(0, 0), None);
}

#[test]
fn a_second_guard_leaves_the_first_hamlets_favour() {
    let mut w = plea_world(PleaKind::Guard.from_secs(), &[]);
    let now = w.tick_count();
    let pleas = &mut w.hamlets.pleas;
    pleas.owe(0, 0, now + 900);
    pleas.owe(1, 0, now + 3900);
    assert!(pleas.favours(0, 0) && pleas.favours(1, 0));
    // Again at the first: its own is put off, the other's stays.
    pleas.owe(0, 0, now + 5000);
    assert_eq!(w.favour(0, 0), Some(now + 5000));
    assert_eq!(w.favour(1, 0), Some(now + 3900));
    assert_eq!(w.favour(0, 1), None);
}

#[test]
fn a_gift_in_a_lean_winter_counts_twice() {
    let mut w = plea_world(PleaKind::LeanWinter.from_secs(), &[]);
    let mut log = Vec::new();
    run(&mut w, 2, &mut log);
    assert_eq!(w.plea(0), None);
    let price = &mut w.hamlets.list[0].price;
    *price = *price * 13 / 10;
    run(&mut w, 2, &mut log);
    assert_eq!(w.plea(0).map(|p| p.kind), Some(PleaKind::LeanWinter));
    let before = liking(&w, 0, 0);
    assert!(order(&mut w, 0, Command::Gift { hamlet: 0, lots: 1 }));
    log.extend_from_slice(w.events());
    // Ten for the gift, twelve for the answer.
    assert!((21..=22).contains(&(liking(&w, 0, 0) - before)));
    run(&mut w, 1, &mut log);
    assert_eq!(ends(&log), [(0, PleaKind::LeanWinter, PleaEnd::Answered)]);
}

#[test]
fn a_toll_broken_tells_where_the_rival_lives() {
    let mut w = plea_world(PleaKind::Toll.from_secs() - 10, &[]);
    let rival = spawn(&mut w, 1, SOLDIERS, MIDDLE.0 + 8, MIDDLE.1);
    let mut log = Vec::new();
    run(&mut w, TOLL_SECS - 5, &mut log);
    assert_eq!(w.plea(0), None);
    run(&mut w, 8, &mut log);
    let plea = w.plea(0).unwrap();
    assert_eq!((plea.kind, plea.about), (PleaKind::Toll, 1));
    // Gone, but by nobody's doing: no thanks until somebody comes.
    let i = w.regiments.resolve(rival).unwrap();
    w.regiments.take_damage(i, 10_000);
    run(&mut w, 5, &mut log);
    assert!(ends(&log).is_empty());
    spawn(&mut w, 0, SOLDIERS, MIDDLE.0 - 8, MIDDLE.1);
    run(&mut w, 2, &mut log);
    assert_eq!(ends(&log), [(0, PleaKind::Toll, PleaEnd::Answered)]);
    assert_eq!(w.rumours().len(), 1);
    assert_eq!(w.rumours()[0].owner, 0);
    assert!(crate::generals::near(w.rumours()[0].at, at(THEIR_HALL), 4));
}

#[test]
fn a_sacked_hamlet_asks_nothing_more() {
    let mut w = plea_world(FIRST_SECS, &[camp(1)]);
    let mut log = Vec::new();
    run(&mut w, 2, &mut log);
    assert!(w.plea(0).is_some());
    let now = w.tick;
    w.hamlets.sack(0, 1, now);
    run(&mut w, 2, &mut log);
    assert_eq!(ends(&log), [(0, PleaKind::SeedGrain, PleaEnd::Lapsed)]);
}

#[test]
fn an_attack_on_the_hamlet_ends_its_plea() {
    let mut w = plea_world(FIRST_SECS, &[camp(1)]);
    let mut log = Vec::new();
    run(&mut w, 2, &mut log);
    attack_garrison(&mut w, 0, 0, (50, 64));
    log.extend_from_slice(w.events());
    run(&mut w, 2, &mut log);
    assert_eq!(w.plea(0), None);
    assert!(!w.hamlets.ledger.remembers(0, 0, Deed::Answered));
}
