//! Fallen standards (see [`crate::standards`]) from the field to the hall,
//! and the troops' abilities that need a Conquest match to work in (see
//! [`crate::tricks`]).

use alloc::vec::Vec;

use gc_fixed::{Fx, FxVec2};

use crate::conquest::ConquestUnit;
use crate::events::Event;
use crate::scenario::DRILL_UNITS;
use crate::test_util::{BARRACKS, conquest, order, seconds, spawn};
use crate::{Command, PlayerId, RegimentHandle, UnitStats, World, standards, tricks, veterancy};

const LINE: u16 = 0;
/// What [`LINE`] cocoons into.
const GROWN: u16 = 1;
const WORKER: u16 = 2;
/// One with the ability under test, and what it raises.
const TRICKY: u16 = 3;
const RAISED: u16 = 4;

fn match_of(tricky: UnitStats) -> World {
    let line = ConquestUnit {
        supply: 2,
        cost_grub: 100,
        trained_at: Some(BARRACKS),
        tier: 1,
        train_ticks: 40,
        ..ConquestUnit::default()
    };
    let grown = ConquestUnit {
        trained_at: None,
        evolves_from: Some(LINE),
        ..line
    };
    let worker = ConquestUnit {
        worker: true,
        ..line
    };
    let raises = ConquestUnit {
        raises: Some(RAISED),
        ..line
    };
    let raised = ConquestUnit {
        trained_at: None,
        ..line
    };
    let foot = UnitStats {
        morale: 0,
        ..DRILL_UNITS[0]
    };
    conquest(&[
        (foot, line),
        (foot, grown),
        (foot, worker),
        (tricky, raises),
        (foot, raised),
    ])
}

fn slot(h: RegimentHandle) -> usize {
    h.index as usize
}

/// Every man of `h` dies in the next tick, a regiment of `rank`.
fn fell(w: &mut World, h: RegimentHandle, rank: u8) {
    w.regiments.xp[slot(h)] = veterancy::xp_for(rank);
    let before = w.standards().unwrap().iter().count();
    w.regiments.take_damage(slot(h), u32::MAX / 2);
    w.tick(&[]);
    assert!(w.regiments.resolve(h).is_none());
    let left = w.standards().unwrap().iter().count() - before;
    assert_eq!(
        left,
        usize::from(rank >= standards::LEAST_RANK),
        "rank {rank}"
    );
}

fn march(w: &mut World, player: u8, regiment: RegimentHandle, x: i32, y: i32) {
    let command = Command::MoveTo {
        regiment,
        target: FxVec2::from_ints(x, y),
        facing: None,
        files: 0,
        pace: Fx::ZERO,
        brigade: 0,
    };
    assert!(order(w, player, command));
}

/// The trophies `player` has hung that count.
fn trophies(w: &World, player: PlayerId) -> u8 {
    (w.conquest.as_ref().unwrap().research)
        .lore(player)
        .trophies()
}

/// A tick at a time for `s` seconds, the standards' events told.
fn told(w: &mut World, s: u32) -> Vec<Event> {
    let mut all = Vec::new();
    for _ in 0..s * crate::TICKS_PER_SECOND {
        w.tick(&[]);
        all.extend((w.events().iter().copied()).filter(|e| {
            matches!(
                e,
                Event::StandardFell { .. }
                    | Event::StandardTaken { .. }
                    | Event::StandardHome { .. }
            )
        }));
    }
    all
}

#[test]
fn a_standard_brought_home_gives_the_next_of_its_kind_the_fallens_rank() {
    // The grown one's rank comes back to the kind it cocooned from.
    for unit in [LINE, GROWN] {
        let mut w = match_of(DRILL_UNITS[0]);
        let veteran = spawn(&mut w, 0, unit, 40, 40);
        let friend = spawn(&mut w, 0, LINE, 40, 50);
        fell(&mut w, veteran, 3);
        // Too far to take it up from where it stands, and not in passing.
        assert!(told(&mut w, 3).is_empty());
        march(&mut w, 0, friend, 40, 41);
        let taken = told(&mut w, 15);
        assert_eq!(
            taken,
            [Event::StandardTaken {
                owner: 0,
                by: 0,
                unit: LINE,
                bearer: friend,
            }]
        );
        assert!(w.standards().unwrap().carried_by(friend).is_some());
        march(&mut w, 0, friend, 18, 18);
        let home = told(&mut w, 25);
        assert!(matches!(
            home[..],
            [Event::StandardHome {
                owner: 0,
                by: 0,
                ..
            }]
        ));
        assert_eq!(w.standards().unwrap().iter().count(), 0);
        assert_eq!(w.standards().unwrap().kept(0).count(), 1);

        let barracks = Command::SpawnStructure {
            building: BARRACKS,
            tile: (30, 10),
            turn: 0,
        };
        assert!(order(&mut w, 0, barracks));
        let structure = (w.structures().unwrap().iter())
            .find(|s| s.tile == (30, 10))
            .unwrap()
            .handle;
        for rank in [3, 0] {
            let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
            let train = Command::Train {
                structure,
                unit: LINE,
            };
            assert!(order(&mut w, 0, train));
            seconds(&mut w, 5);
            let new = (w.regiments.iter())
                .find(|r| !before.contains(&r.handle))
                .unwrap();
            assert_eq!(new.rank, rank);
        }
        assert_eq!(w.standards().unwrap().kept(0).count(), 0);
    }
}

#[test]
fn an_enemy_hangs_it_as_a_trophy_and_three_count() {
    let mut w = match_of(DRILL_UNITS[0]);
    let captor = spawn(&mut w, 1, LINE, 106, 106);
    let plain = crate::morale::break_at_now(&w.regiments, slot(captor));
    for n in 1..=4u8 {
        let veteran = spawn(&mut w, 0, LINE, 106, 103);
        fell(&mut w, veteran, 2);
        let all = told(&mut w, 3);
        assert!(
            matches!(
                all[..],
                [
                    Event::StandardTaken {
                        owner: 0,
                        by: 1,
                        ..
                    },
                    Event::StandardHome {
                        owner: 0,
                        by: 1,
                        ..
                    }
                ]
            ),
            "{all:?}"
        );
        assert_eq!(trophies(&w, 1), n.min(3));
    }
    let base = w.regiments.break_at[slot(captor)];
    if base < 100 {
        assert_eq!(
            plain - crate::morale::break_at_now(&w.regiments, slot(captor)),
            3
        );
    }
    assert_eq!(trophies(&w, 0), 0);
}

#[test]
fn it_falls_with_its_bearer_and_rots_in_the_end() {
    let mut w = match_of(DRILL_UNITS[0]);
    let veteran = spawn(&mut w, 0, LINE, 60, 60);
    let bearer = spawn(&mut w, 0, LINE, 60, 63);
    fell(&mut w, veteran, 2);
    told(&mut w, 2);
    march(&mut w, 0, bearer, 60, 75);
    seconds(&mut w, 3);
    let at = w.regiments.position[slot(bearer)];
    assert!((at - FxVec2::from_ints(60, 60)).length() > Fx::from_int(5));
    // Its bearer has no rank to leave one of its own.
    fell(&mut w, bearer, 0);
    seconds(&mut w, 2);
    let s = *w.standards().unwrap().iter().next().unwrap();
    assert!(s.carrier.is_none());
    assert!((s.at - at).length() < Fx::from_int(3));
    seconds(&mut w, u32::from(crate::standards::LIES_SECONDS) + 1);
    assert_eq!(w.standards().unwrap().iter().count(), 0);
}

#[test]
fn workers_the_recruited_and_the_summoned_leave_none() {
    let mut w = match_of(DRILL_UNITS[0]);
    for (unit, summoned, turncoat) in [
        (WORKER, 0, false),
        (RAISED, 0, false),
        (LINE, 1000, false),
        (LINE, 0, true),
    ] {
        let h = spawn(&mut w, 0, unit, 60, 60);
        w.regiments.summoned_left[slot(h)] = summoned;
        w.regiments.turncoat[slot(h)] = turncoat;
        w.regiments.xp[slot(h)] = veterancy::xp_for(3);
        w.regiments.take_damage(slot(h), u32::MAX / 2);
        w.tick(&[]);
        assert_eq!(w.standards().unwrap().iter().count(), 0);
    }
    let veteran = spawn(&mut w, 0, LINE, 60, 60);
    spawn(&mut w, 0, WORKER, 60, 63);
    fell(&mut w, veteran, 2);
    assert!(told(&mut w, 3).is_empty());
}

/// `dead` corpses at (`x`, `y`).
fn bury(w: &mut World, dead: u16, x: i32, y: i32) {
    let tick = w.tick_count();
    let c = w.conquest.as_mut().unwrap();
    c.tithe.lay(FxVec2::from_ints(x, y), dead, tick);
}

fn corpses(w: &World) -> u32 {
    w.conquest
        .as_ref()
        .unwrap()
        .tithe
        .graves()
        .map(|(_, n)| u32::from(n))
        .sum()
}

#[test]
fn a_reclaimer_goes_to_the_dead_and_is_paid_for_them() {
    let eater = UnitStats {
        tricks: tricks::DIGEST,
        models: 1,
        files: 1,
        ..DRILL_UNITS[0]
    };
    let mut w = match_of(eater);
    let me = spawn(&mut w, 0, TRICKY, 60, 60);
    bury(&mut w, 10, 60, 68);
    let grub = |w: &World| w.conquest.as_ref().unwrap().economy.store(0).0;
    let before = grub(&w);
    seconds(&mut w, 12);
    assert_eq!((corpses(&w), grub(&w) - before), (0, 20));
    // Told to hold it stays, and with an enemy by them it won't go.
    bury(&mut w, 10, 60, 60);
    assert!(order(
        &mut w,
        0,
        Command::Hold {
            regiment: me,
            on: true
        }
    ));
    seconds(&mut w, 5);
    assert_eq!(corpses(&w), 10);
    assert!(order(
        &mut w,
        0,
        Command::Hold {
            regiment: me,
            on: false
        }
    ));
    let foe = spawn(&mut w, 1, LINE, 60, 50);
    seconds(&mut w, 1);
    assert_eq!(corpses(&w), 10);
    w.regiments.despawn(foe);
    // Whoever falls in the match lies there for it, with no Tithe player.
    let dies = spawn(&mut w, 1, LINE, 60, 60);
    w.regiments.take_damage(slot(dies), u32::MAX / 2);
    w.tick(&[]);
    assert!(corpses(&w) > 10);
}

/// It waits for the water to let it finish its march: the dead by the bank
/// don't call it off.
#[test]
fn a_reclaimer_waiting_at_the_water_leaves_the_dead() {
    let mut w = match_of(UnitStats {
        tricks: tricks::DIGEST,
        models: 1,
        files: 1,
        ..DRILL_UNITS[0]
    });
    let me = spawn(&mut w, 0, TRICKY, 60, 60);
    bury(&mut w, 10, 60, 64);
    let march = crate::orders::Step::Move {
        target: FxVec2::from_ints(60, 40),
        facing: None,
        files: 0,
        pace: Fx::ZERO,
        hunt: false,
        brigade: 0,
    };
    let wait = crate::orders::Wait { march, open: true };
    w.regiments.set_wait(slot(me), Some(wait));
    for _ in 0..2 * crate::TICKS_PER_SECOND {
        w.tick += 1;
        w.digest(slot(me));
    }
    assert!(w.regiments.plan(slot(me)).waits.is_some());
}

#[test]
fn a_mausoleum_raises_the_dead_only_with_an_enemy_near() {
    let mut w = match_of(UnitStats {
        tricks: tricks::INTERMENT,
        models: 1,
        files: 1,
        ..DRILL_UNITS[0]
    });
    spawn(&mut w, 0, TRICKY, 60, 60);
    bury(&mut w, 30, 60, 66);
    let raised = |w: &World| -> Vec<u16> {
        (w.regiments.iter())
            .filter(|r| r.unit == RAISED)
            .map(|r| r.models)
            .collect()
    };
    seconds(&mut w, 3);
    assert!(raised(&w).is_empty());
    let foe = spawn(&mut w, 1, LINE, 60, 85);
    seconds(&mut w, 2);
    assert_eq!(raised(&w), [8]);
    seconds(&mut w, 15);
    assert_eq!(raised(&w).len(), 2);
    w.regiments.despawn(foe);
    seconds(&mut w, 31);
    assert!(raised(&w).is_empty());
}

#[test]
fn a_sac_hatches_where_it_lands() {
    let mut w = match_of(thrower(10));
    spawn(&mut w, 0, TRICKY, 60, 40);
    spawn(&mut w, 1, LINE, 60, 70);
    let mut hatched = None;
    for _ in 0..200 {
        w.tick(&[]);
        hatched = hatched.or((w.regiments.iter()).find(|r| r.unit == RAISED));
    }
    let brood = hatched.expect("a brood");
    assert_eq!(brood.owner, 0);
    assert!((brood.position - FxVec2::from_ints(60, 70)).length() < Fx::from_int(10));
    assert!(w.regiments.summoned_left(brood.handle) > 0);
}

/// One who throws a sac now and then, `damage` a hit.
fn thrower(damage: u16) -> UnitStats {
    UnitStats {
        tricks: tricks::LARVA_SAC,
        models: 1,
        files: 1,
        range: Fx::from_int(40),
        missile_damage: damage,
        reload_ticks: 240,
        accuracy: 100,
        ..DRILL_UNITS[0]
    }
}

#[test]
fn what_a_sac_hatches_does_not_bury_a_fallen_standard() {
    let mut w = match_of(thrower(5000));
    let foe = spawn(&mut w, 1, LINE, 60, 70);
    // One man left, a veteran: the volley that fells him hatches a brood.
    let men = w.regiments.models[slot(foe)];
    w.regiments.kill_last(slot(foe), usize::from(men) - 1);
    w.regiments.xp[slot(foe)] = veterancy::xp_for(2);
    spawn(&mut w, 0, TRICKY, 60, 40);
    for _ in 0..600 {
        w.tick(&[]);
        if w.regiments.resolve(foe).is_none() {
            break;
        }
    }
    assert!(w.regiments.resolve(foe).is_none(), "he fell");
    assert!(
        w.regiments.iter().any(|r| r.unit == RAISED),
        "and it hatched"
    );
    assert_eq!(w.standards().unwrap().iter().count(), 1);
}
