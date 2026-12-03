//! Mercenary companies (see [`crate::companies`]) in small Conquest worlds:
//! the price, the hire, upkeep and the cheat, dismissal, the outbid and
//! loyalty, changing hands only out of a fight, and a company gone.

use super::*;
use crate::GRUBFOLK;
use crate::companies::{CompanyKind, CompanySetup, Duty, OUTBID_PERCENT, TERM_SECS};

/// Where the first company camps.
const HOME: (i32, i32) = (64, 96);
/// Where the second camps, far off.
const HOME2: (i32, i32) = (110, 110);

fn company(kind: CompanyKind, home: (i32, i32), honour: u8) -> CompanySetup {
    CompanySetup {
        kind,
        home: at(home),
        captain: SOLDIERS,
        roster: [Some(SOLDIERS), Some(SOLDIERS), None, None],
        honour,
    }
}

/// A village in the middle, a free company of honour `honour` at `HOME`
/// and a second at `HOME2`; player 0 has a hall and soldiers beside the
/// first.
fn company_world(honour: u8) -> (World, RegimentHandle) {
    let mut w = world_full(
        &[(HamletKind::Village, MIDDLE)],
        &[],
        &[],
        &[
            company(CompanyKind::Free, HOME, honour),
            company(CompanyKind::Free, HOME2, 50),
        ],
    );
    let mine = at_hamlet(&mut w, (HOME.0 - 5, HOME.1));
    // Player 1's hall, for supply.
    let hall = Command::SpawnStructure {
        building: 0,
        tile: (110, 10),
        turn: 0,
    };
    assert!(order(&mut w, 1, hall));
    (w, mine)
}

/// Company `k`'s standing regiments.
fn regiments_of(w: &World, k: usize) -> Vec<RegimentHandle> {
    (w.companies()[k].regiments.iter())
        .filter_map(|&h| h.filter(|&h| w.regiments.get(h).is_some()))
        .collect()
}

/// Who owns company `k`'s regiments (all alike).
fn owner_of(w: &World, k: usize) -> PlayerId {
    let owners: Vec<PlayerId> = (regiments_of(w, k).iter())
        .map(|&h| w.regiments.get(h).unwrap().owner)
        .collect();
    assert!(owners.windows(2).all(|p| p[0] == p[1]), "{owners:?}");
    owners[0]
}

fn hire_company(w: &mut World, p: PlayerId, k: u8) -> bool {
    order(w, p, Command::HireCompany { company: k })
}

/// The supply player `p`'s mercenaries take.
fn supply_hired(w: &World, p: PlayerId) -> u32 {
    w.conquest.as_ref().unwrap().economy.hired(p)
}

fn kin_stance(w: &World, k: usize, p: PlayerId) -> Stance {
    w.companies.kin.stance(k, p)
}

#[test]
fn a_company_costs_its_fee_and_first_minute_then_upkeep_each_minute() {
    let (mut w, _) = company_world(50);
    let q = w.hire_company_check(0, 0).unwrap();
    assert_eq!((q.now.grub, q.upkeep.grub), (230 + 92, 92));
    let before = bank(&w, 0).0;
    let tick = w.tick(&[crate::PlayerCommand {
        player: 0,
        command: Command::HireCompany { company: 0 },
    }]);
    assert_eq!(tick.commands_applied, 1);
    assert!((w.events().iter()).any(|e| matches!(
        e,
        Event::CompanyHired {
            company: 0,
            owner: 0
        }
    )));
    assert_eq!(bank(&w, 0).0, before - 322);
    assert_eq!(owner_of(&w, 0), 0, "its regiments are player 0's");
    assert!(matches!(
        w.companies()[0].duty,
        Duty::Serving { owner: 0, .. }
    ));
    assert!(w.bank(0).unwrap().supply_used >= 12, "it takes its supply");
    let mut log = Vec::new();
    run(&mut w, 61, &mut log);
    assert_eq!(bank(&w, 0).0, before - 322 - 92, "a minute's upkeep");
    assert!(!hire_company(&mut w, 1, 0), "a serving company is not free");
}

#[test]
fn a_hire_needs_a_regiment_with_the_company_and_the_coin() {
    let (mut w, _) = company_world(50);
    assert_eq!(w.hire_company_check(0, 1), Err(Refused::Absent));
    let grub = bank(&w, 0).0;
    assert!(w.conquest.as_mut().unwrap().economy.spend(0, grub - 100, 0));
    assert_eq!(w.hire_company_check(0, 0), Err(Refused::TooPoor));
}

#[test]
fn a_company_left_unpaid_twice_walks_turns_hostile_and_its_kin_charge_more() {
    let (mut w, _) = company_world(50);
    let plain = w.hire_company_check(0, 1).map(|q| q.now.grub);
    assert!(hire_company(&mut w, 0, 0));
    let grub = bank(&w, 0).0;
    assert!(w.conquest.as_mut().unwrap().economy.spend(0, grub, 0));
    let mut log = Vec::new();
    run(&mut w, 61, &mut log);
    assert!(log.iter().any(|e| matches!(
        e,
        Event::CompanyUnpaid {
            company: 0,
            owner: 0
        }
    )));
    assert_eq!(owner_of(&w, 0), 0, "warned, still serving");
    run(&mut w, 61, &mut log);
    assert!(log.iter().any(|e| matches!(
        e,
        Event::CompanyLeft {
            company: 0,
            from: 0
        }
    )));
    assert_eq!(owner_of(&w, 0), GRUBFOLK, "it walked");
    run(&mut w, 1, &mut log);
    assert_eq!(kin_stance(&w, 0, 0), Stance::Hostile, "cheated");
    assert_eq!(kin_stance(&w, 1, 0), Stance::Neutral, "its kin only hear");
    // The kin company, met far off, asks a quarter more.
    assert_eq!(plain, Err(Refused::Absent));
    let q = w.company_price(1, 0, 100);
    assert_eq!(q.now.grub, (230 + 92) * 125 / 100);
    assert!(supply_hired(&w, 0) == 0, "its supply is freed");
}

#[test]
fn a_dismissed_company_leaves_out_of_a_fight_and_is_no_cheat() {
    let (mut w, _) = company_world(50);
    assert!(hire_company(&mut w, 0, 0));
    assert!(!order(&mut w, 1, Command::DismissCompany { company: 0 }));
    assert!(order(&mut w, 0, Command::DismissCompany { company: 0 }));
    let mut log = Vec::new();
    run(&mut w, 2, &mut log);
    assert_eq!(owner_of(&w, 0), GRUBFOLK);
    assert_eq!(w.companies()[0].duty, Duty::Free);
    assert_eq!(kin_stance(&w, 0, 0), Stance::Neutral);
    let again = w.hire_company_check(0, 0);
    assert!(again.is_ok(), "for hire again: {again:?}");
}

#[test]
fn a_company_serving_in_a_fight_stays_until_the_fight_is_over() {
    let (mut w, _) = company_world(50);
    assert!(hire_company(&mut w, 0, 0));
    let merc = regiments_of(&w, 0)[0];
    let foe = spawn(&mut w, 1, SOLDIERS, HOME.0 + 3, HOME.1);
    assert!(order(
        &mut w,
        0,
        Command::Attack {
            regiment: merc,
            target: foe,
        }
    ));
    let mut log = Vec::new();
    run(&mut w, 4, &mut log);
    let i = w.regiments.resolve(merc).unwrap();
    assert!(w.regiments.foe(i).is_some(), "engaged");
    assert!(order(&mut w, 0, Command::DismissCompany { company: 0 }));
    let stay = Command::MoveTo {
        regiment: merc,
        target: at(HOME),
        facing: None,
        files: 0,
        pace: Fx::ZERO,
        brigade: 0,
    };
    assert!(!order(&mut w, 0, stay), "leaving, it takes no orders");
    run(&mut w, 3, &mut log);
    assert_eq!(owner_of(&w, 0), 0, "never mid-fight");
    assert!(matches!(
        w.companies()[0].duty,
        Duty::Leaving { from: 0, .. }
    ));
    // The foe falls: it leaves.
    let f = w.regiments.resolve(foe).unwrap();
    w.regiments.take_damage(f, 100_000);
    run(&mut w, 3, &mut log);
    assert_eq!(owner_of(&w, 0), GRUBFOLK);
}

#[test]
fn a_low_honour_company_takes_an_outbid_walks_over_and_the_rival_pays_half_again() {
    let (mut w, mine) = company_world(20);
    assert!(hire_company(&mut w, 0, 0));
    let rival = spawn(&mut w, 1, SOLDIERS, HOME.0 + 6, HOME.1);
    let mut log = Vec::new();
    run(&mut w, 1, &mut log);
    let q = w.outbid_check(1, 0).unwrap();
    assert_eq!(q.now.grub, 230 * OUTBID_PERCENT / 100 + 92);
    // Player 0's soldiers go, so no enemy of player 1 is near.
    let i = w.regiments.resolve(mine).unwrap();
    w.regiments.take_damage(i, 100_000);
    let before = bank(&w, 1).0;
    let tick = w.tick(&[crate::PlayerCommand {
        player: 1,
        command: Command::Outbid { company: 0 },
    }]);
    assert_eq!(tick.commands_applied, 1);
    assert!(w.events().iter().any(|e| matches!(
        e,
        Event::CompanyTurned {
            company: 0,
            from: 0,
            to: 1
        }
    )));
    run(&mut w, 30, &mut log);
    assert_eq!(owner_of(&w, 0), 1, "it came over");
    assert_eq!(bank(&w, 1).0, before - q.now.grub, "paid at the handover");
    assert!(matches!(
        w.companies()[0].duty,
        Duty::Serving { owner: 1, .. }
    ));
    assert!(w.regiments.get(rival).is_some());
}

#[test]
fn a_high_honour_company_is_loyal() {
    let (mut w, _) = company_world(80);
    assert!(hire_company(&mut w, 0, 0));
    spawn(&mut w, 1, SOLDIERS, HOME.0 + 6, HOME.1);
    let mut log = Vec::new();
    run(&mut w, 1, &mut log);
    assert_eq!(w.outbid_check(1, 0), Err(Refused::Loyal));
    assert!(!order(&mut w, 1, Command::Outbid { company: 0 }));
}

#[test]
fn a_term_runs_out_and_the_company_goes_home_free() {
    let (mut w, _) = company_world(50);
    assert!(hire_company(&mut w, 0, 0));
    let mut log = Vec::new();
    run(&mut w, TERM_SECS + 2, &mut log);
    assert_eq!(owner_of(&w, 0), GRUBFOLK);
    assert_eq!(w.companies()[0].duty, Duty::Free);
    assert_eq!(kin_stance(&w, 0, 0), Stance::Neutral, "no cheat");
}

#[test]
fn a_company_whose_regiments_all_fall_is_gone_and_frees_its_supply() {
    let (mut w, _) = company_world(50);
    assert!(hire_company(&mut w, 0, 0));
    assert!(supply_hired(&w, 0) >= 12);
    for h in regiments_of(&w, 0) {
        let i = w.regiments.resolve(h).unwrap();
        w.regiments.take_damage(i, 100_000);
    }
    let mut log = Vec::new();
    run(&mut w, 2, &mut log);
    assert_eq!(w.companies()[0].duty, Duty::Gone);
    assert_eq!(supply_hired(&w, 0), 0);
    assert_eq!(w.hire_company_check(0, 0), Err(Refused::NoneLeft));
}

#[test]
fn an_attack_on_a_free_company_turns_it_hostile_and_its_kin_wary() {
    let (mut w, mine) = company_world(50);
    let target = regiments_of(&w, 0)[0];
    assert!(order(
        &mut w,
        0,
        Command::Attack {
            regiment: mine,
            target,
        }
    ));
    let mut log = Vec::new();
    run(&mut w, 2, &mut log);
    assert_eq!(kin_stance(&w, 0, 0), Stance::Hostile);
    assert_eq!(kin_stance(&w, 1, 0), Stance::Wary);
    assert_eq!(w.hire_company_check(0, 0), Err(Refused::Hostile));
}

#[test]
fn a_company_dismissed_while_overdue_is_paid_its_minute_or_cheated() {
    for coin in [true, false] {
        let (mut w, _) = company_world(50);
        assert!(hire_company(&mut w, 0, 0));
        let grub = bank(&w, 0).0;
        assert!(w.conquest.as_mut().unwrap().economy.spend(0, grub, 0));
        let mut log = Vec::new();
        run(&mut w, 61, &mut log);
        assert!(matches!(
            w.companies()[0].duty,
            Duty::Serving { overdue: true, .. }
        ));
        if coin {
            w.conquest.as_mut().unwrap().economy.refund(0, 500, 0);
        }
        assert!(order(&mut w, 0, Command::DismissCompany { company: 0 }));
        run(&mut w, 2, &mut log);
        assert_eq!(w.companies()[0].duty, Duty::Free);
        if coin {
            assert_eq!(bank(&w, 0).0, 500 - 92, "the owed minute, paid late");
            assert_eq!(kin_stance(&w, 0, 0), Stance::Neutral);
        } else {
            assert_eq!(kin_stance(&w, 0, 0), Stance::Hostile, "a cheat");
        }
    }
}

#[test]
fn a_company_in_a_fight_cannot_be_hired() {
    let (mut w, _) = company_world(50);
    let merc = regiments_of(&w, 0)[0];
    let foe = spawn(&mut w, 1, SOLDIERS, HOME.0 + 3, HOME.1 + 3);
    assert!(order(
        &mut w,
        1,
        Command::Attack {
            regiment: foe,
            target: merc,
        }
    ));
    let mut log = Vec::new();
    run(&mut w, 4, &mut log);
    assert_eq!(w.hire_company_check(0, 0), Err(Refused::Busy));
}
