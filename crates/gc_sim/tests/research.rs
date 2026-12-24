//! Research (docs/51-research.md): what may be studied and when, what it
//! costs and gives back, and what each study does for a side's regiments.

use gc_fixed::{Fx, FxVec2};
use gc_sim::events::Event;
use gc_sim::nav::CELLS_PER_TILE;
use gc_sim::research::Effect;
use gc_sim::scenario::{DRILL_UNITS, NORTH};
use gc_sim::structures::{Armour, NEEDS_POWER, POWERS_FIELD, Role};
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, ConquestUnit, MatchSetup, PlayerCommand,
    Refusal, RegimentHandle, ResearchStats, StructureHandle, TICKS_PER_SECOND, World,
};

const SPEARS: u16 = 0;
const KNIGHTS: u16 = 1;
const BOWS: u16 = 2;

const HALL: u16 = 0;
const FORGE: u16 = 1;
/// The hall's tier 3.
const CASTLE: u16 = 2;
/// Studies while a pylon's power reaches it.
const LAB: u16 = 3;
const PYLON: u16 = 4;

const SECOND: u32 = TICKS_PER_SECOND;

const WEAPONS_1: u8 = 0;
const WEAPONS_2: u8 = 1;
const ARMOUR_1: u8 = 2;
const CHARGE: u8 = 3;
const FLANKS: u8 = 4;

fn table() -> [ResearchStats; 5] {
    let weapons = ResearchStats {
        building: FORGE,
        line: 0,
        level: 1,
        tier: 1,
        cost_grub: 100,
        cost_marrow: 25,
        ticks: 10 * SECOND as u16,
        effect: Effect::Weapons,
    };
    let great = ResearchStats {
        line: 3,
        tier: 3,
        ..weapons
    };
    [
        weapons,
        ResearchStats {
            level: 2,
            ..weapons
        },
        ResearchStats {
            line: 1,
            effect: Effect::Armour,
            ..weapons
        },
        ResearchStats {
            effect: Effect::Charge,
            ..great
        },
        ResearchStats {
            effect: Effect::Flanks,
            ..great
        },
    ]
}

/// A match where two sides have a hall, and `studies` may be studied.
fn world(studies: &[ResearchStats], build_percent: u32) -> World {
    seeded(studies, build_percent, 6)
}

fn seeded(studies: &[ResearchStats], build_percent: u32, seed: u64) -> World {
    let side = 64 * CELLS_PER_TILE as usize;
    let nav = vec![1u8; side * side];
    let mut w = World::new(&MatchSetup {
        seed,
        capacities: Capacities { regiments: 16 },
        units: &DRILL_UNITS,
        map_tiles: 64,
        nav: &nav,
        teams: &[],
        ground: gc_sim::Ground::FLAT,
        champions: false,
        sky: gc_sim::Sky::STILL,
        generals: false,
    });
    let building = |role, tier| BuildingStats {
        role,
        tier,
        hp: 1000,
        armour: Armour::Structure,
        width: 3,
        depth: 3,
        build_ticks: 20,
        upgrades_from: None,
        cost_grub: 0,
        cost_marrow: 0,
        supply: 0,
        flags: 0,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: gc_sim::structures::WallTwist::None,
        trap: gc_sim::structures::Trap::None,
    };
    let units = DRILL_UNITS.map(|_| ConquestUnit {
        trained_at: None,
        ..ConquestUnit::default()
    });
    let mut start = [(0, 0); gc_sim::MAX_PARTIES];
    start[0] = (1000, 500);
    start[1] = (1000, 500);
    assert!(w.conquest(&ConquestSetup {
        buildings: &[
            building(Role::Main, 1),
            building(Role::Tech, 1),
            building(Role::Main, 3),
            BuildingStats {
                flags: NEEDS_POWER,
                ..building(Role::Tech, 1)
            },
            BuildingStats {
                flags: POWERS_FIELD,
                field: 8,
                ..building(Role::Tech, 1)
            },
        ],
        units: &units,
        structures: 16,
        start,
        build_percent,
        research: studies,
        ..ConquestSetup::default()
    }));
    put_up(&mut w, 0, HALL, 4, 56);
    put_up(&mut w, 1, HALL, 56, 56);
    w
}

fn order(w: &mut World, player: u8, command: Command) -> bool {
    w.tick(&[PlayerCommand { player, command }])
        .commands_applied
        == 1
}

fn put_up(w: &mut World, player: u8, building: u16, x: i16, y: i16) -> StructureHandle {
    let tile = (x, y);
    assert!(order(
        w,
        player,
        Command::SpawnStructure {
            building,
            tile,
            turn: 0
        }
    ));
    (w.structures().unwrap().iter())
        .find(|v| v.tile == (i32::from(x), i32::from(y)))
        .unwrap()
        .handle
}

fn spawn(w: &mut World, player: u8, unit: u16, x: i32, y: i32) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    assert!(order(
        w,
        player,
        Command::SpawnRegiment {
            unit,
            position: FxVec2::from_ints(x, y),
            facing: NORTH,
        }
    ));
    (w.regiments.iter().map(|r| r.handle))
        .find(|h| !before.contains(h))
        .unwrap()
}

fn run(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.tick(&[]);
    }
}

fn study(w: &mut World, player: u8, structure: StructureHandle, item: u8) -> bool {
    order(w, player, Command::Research { structure, item })
}

fn grub(w: &World) -> u32 {
    w.bank(0).unwrap().grub
}

#[test]
fn a_study_is_paid_for_takes_its_time_and_arms_every_regiment_old_and_new() {
    let mut w = world(&table(), 100);
    let forge = put_up(&mut w, 0, FORGE, 10, 10);
    let old = spawn(&mut w, 0, SPEARS, 20, 20);
    let foe = spawn(&mut w, 1, SPEARS, 50, 50);
    assert!(study(&mut w, 0, forge, WEAPONS_1));
    assert_eq!(grub(&w), 900);
    assert_eq!(w.bank(0).unwrap().marrow, 475);
    run(&mut w, 5 * SECOND);
    let (item, percent) = w.research().unwrap().studying(forge).unwrap();
    assert_eq!(item, WEAPONS_1);
    assert!((49..=51).contains(&percent), "{percent}");
    assert!(!w.research().unwrap().knows(0, WEAPONS_1));

    let mut told = 0;
    for _ in 0..6 * SECOND {
        w.tick(&[]);
        told += (w.events().iter())
            .filter(|e| matches!(e, Event::Researched { owner: 0, item } if *item == WEAPONS_1))
            .count();
    }
    assert_eq!(told, 1, "told once");
    assert_eq!(w.research().unwrap().studying(forge), None);
    let new = spawn(&mut w, 0, SPEARS, 20, 30);
    w.tick(&[]);
    let level = |h: RegimentHandle| w.regiments.get(h).unwrap().lore.level(Effect::Weapons);
    assert_eq!((level(old), level(new), level(foe)), (1, 1, 0));
}

#[test]
fn a_line_goes_level_by_level_and_a_building_studies_one_thing_at_a_time() {
    let mut w = world(&table(), 100);
    let forge = put_up(&mut w, 0, FORGE, 10, 10);
    let second = put_up(&mut w, 0, FORGE, 20, 10);
    let hall = put_up(&mut w, 0, HALL, 30, 10);
    let may = |w: &World, p, h, item| w.can_research(p, h, item);
    assert_eq!(may(&w, 0, forge, WEAPONS_2), Err(Refusal::Unknown));
    assert_eq!(may(&w, 0, forge, 9), Err(Refusal::Unknown), "no such study");
    assert_eq!(may(&w, 0, hall, WEAPONS_1), Err(Refusal::Unknown));
    assert_eq!(may(&w, 1, forge, WEAPONS_1), Err(Refusal::Unknown));
    assert_eq!(may(&w, 0, forge, CHARGE), Err(Refusal::Tier));
    assert!(study(&mut w, 0, forge, WEAPONS_1));
    assert_eq!(may(&w, 0, forge, ARMOUR_1), Err(Refusal::Busy));
    assert_eq!(may(&w, 0, second, WEAPONS_1), Err(Refusal::Busy), "twice");
    assert!(study(&mut w, 0, second, ARMOUR_1), "another line elsewhere");
    run(&mut w, 11 * SECOND);
    assert_eq!(may(&w, 0, forge, WEAPONS_1), Err(Refusal::Unknown), "known");
    assert!(study(&mut w, 0, forge, WEAPONS_2));
    run(&mut w, 11 * SECOND);
    let lore = w.research().unwrap().lore(0);
    assert_eq!(lore.level(Effect::Weapons), 2);
    assert_eq!(lore.level(Effect::Armour), 1);
}

#[test]
fn one_great_work_shuts_the_other_out_and_only_once_it_is_known() {
    let mut w = world(&table(), 100);
    let forge = put_up(&mut w, 0, FORGE, 10, 10);
    let second = put_up(&mut w, 0, FORGE, 20, 10);
    put_up(&mut w, 0, CASTLE, 30, 10);
    assert!(study(&mut w, 0, forge, CHARGE));
    assert_eq!(w.can_research(0, second, FLANKS), Err(Refusal::Busy));
    assert!(order(&mut w, 0, Command::CallOff { structure: forge }));
    assert_eq!(grub(&w), 1000 - 25, "three quarters back");
    assert!(study(&mut w, 0, second, FLANKS), "a change of mind");
    run(&mut w, 11 * SECOND);
    assert_eq!(w.can_research(0, forge, CHARGE), Err(Refusal::Unknown));
    let lore = w.research().unwrap().lore(0);
    assert!(lore.has(Effect::Flanks) && !lore.has(Effect::Charge));
}

#[test]
fn an_empty_store_or_a_fallen_building_ends_a_study() {
    let mut dear = table();
    dear[0].cost_grub = 1001;
    let mut w = world(&dear, 100);
    let forge = put_up(&mut w, 0, FORGE, 10, 10);
    assert_eq!(w.can_research(0, forge, WEAPONS_1), Err(Refusal::Price));
    assert!(study(&mut w, 0, forge, ARMOUR_1));
    assert!(order(
        &mut w,
        0,
        Command::RemoveStructure { structure: forge }
    ));
    let paid = grub(&w);
    run(&mut w, 11 * SECOND);
    assert_eq!(grub(&w), paid, "nothing back");
    assert!(!w.research().unwrap().knows(0, ARMOUR_1));
    let again = put_up(&mut w, 0, FORGE, 10, 10);
    assert_eq!(w.can_research(0, again, ARMOUR_1), Ok(()));
}

#[test]
fn a_study_waits_while_its_power_is_cut() {
    let mut table = table();
    table[usize::from(WEAPONS_1)].building = LAB;
    let mut w = world(&table, 100);
    let lab = put_up(&mut w, 0, LAB, 10, 10);
    let refused = w.can_research(0, lab, WEAPONS_1);
    assert_eq!(refused, Err(Refusal::Unpowered));
    let pylon = put_up(&mut w, 0, PYLON, 14, 10);
    run(&mut w, 2);
    assert!(study(&mut w, 0, lab, WEAPONS_1));
    run(&mut w, 5 * SECOND);
    assert!(order(
        &mut w,
        0,
        Command::RemoveStructure { structure: pylon }
    ));
    run(&mut w, 2);
    let half = w.research().unwrap().studying(lab);
    assert!(half.is_some_and(|(_, percent)| (48..=52).contains(&percent)));
    run(&mut w, 20 * SECOND);
    assert_eq!(w.research().unwrap().studying(lab), half);
    put_up(&mut w, 0, PYLON, 14, 10);
    run(&mut w, 6 * SECOND);
    assert!(w.research().unwrap().knows(0, WEAPONS_1));
}

/// A number past the table, from anywhere, is nothing known or offered.
#[test]
fn a_study_past_the_table_is_unknown() {
    let mut w = world(&table(), 100);
    let forge = put_up(&mut w, 0, FORGE, 10, 10);
    for item in [5, 63, 64, u8::MAX] {
        assert!(!study(&mut w, 0, forge, item));
        let r = w.research().unwrap();
        assert!(!r.knows(0, item) && !r.next(0, item), "{item}");
    }
}

#[test]
fn a_study_keeps_the_match_tempo_and_is_in_the_state_hash() {
    let mut quick = world(&table(), 50);
    let forge = put_up(&mut quick, 0, FORGE, 10, 10);
    assert!(study(&mut quick, 0, forge, WEAPONS_1));
    run(&mut quick, 5 * SECOND + 1);
    assert!(quick.research().unwrap().knows(0, WEAPONS_1));

    let mut a = world(&table(), 100);
    let forge = put_up(&mut a, 0, FORGE, 10, 10);
    let mut b = a.clone();
    assert_eq!(a.state_hash(), b.state_hash());
    assert!(study(&mut a, 0, forge, WEAPONS_1));
    assert!(study(&mut b, 0, forge, ARMOUR_1));
    assert_ne!(a.state_hash(), b.state_hash());
}

/// A world where side 0 knows `mine` and side 1 `theirs`, each effect a
/// study of its own that takes no time.
fn knowing(mine: &[Effect], theirs: &[Effect]) -> World {
    seeded_knowing(mine, theirs, 6)
}

fn seeded_knowing(mine: &[Effect], theirs: &[Effect], seed: u64) -> World {
    let all: Vec<_> = (Effect::ALL.into_iter().enumerate())
        .map(|(line, effect)| ResearchStats {
            building: FORGE,
            line: line as u8,
            level: 1,
            tier: 1,
            ticks: 1,
            effect,
            ..ResearchStats::default()
        })
        .collect();
    let mut w = seeded(&all, 100, seed);
    for (p, knows) in [(0u8, mine), (1, theirs)] {
        let forge = put_up(&mut w, p, FORGE, 4 + 50 * i16::from(p), 4);
        // As long over it whatever it learns: when a fight begins tells in
        // whose blows fall first.
        for k in 0..2 {
            if let Some(&e) = knows.get(k) {
                assert!(study(&mut w, p, forge, e as u8));
            }
            run(&mut w, 3 - u32::from(k < knows.len()));
        }
    }
    w
}

/// Side 0's `attacker`s, put 12 tiles (bows) or 4 before side 1's
/// `defender`s, or at their side, and ordered on them.
fn meet(
    w: &mut World,
    attacker: u16,
    defender: u16,
    beside: bool,
) -> (RegimentHandle, RegimentHandle) {
    let gap = if attacker == BOWS { 12 } else { 4 };
    let (x, y) = if beside {
        (32 + gap, 30)
    } else {
        (32, 30 + gap)
    };
    let foe = spawn(w, 1, defender, 32, 30);
    let me = spawn(w, 0, attacker, x, y);
    // It takes the volleys where it stands.
    assert!(order(
        w,
        1,
        Command::Hold {
            regiment: foe,
            on: true
        }
    ));
    assert!(order(
        w,
        0,
        Command::Attack {
            regiment: me,
            target: foe
        }
    ));
    (me, foe)
}

/// Hit points side 1's spears lose to `attacker`s in 20 seconds, over
/// some fights.
fn losses(attacker: u16, mine: &[Effect], theirs: &[Effect], beside: bool) -> u32 {
    (0..20)
        .map(|seed| {
            let mut w = seeded_knowing(mine, theirs, seed);
            run(&mut w, seed as u32 % SECOND);
            let (_, foe) = meet(&mut w, attacker, SPEARS, beside);
            let full = health(&w, foe);
            run(&mut w, 20 * SECOND);
            full - health(&w, foe)
        })
        .sum()
}

fn health(w: &World, h: RegimentHandle) -> u32 {
    let standing = usize::from((w.regiments.get(h)).map_or(0, |r| r.models));
    let hp = w.regiments.model_hp(h).unwrap_or(&[]);
    hp.iter().take(standing).map(|&h| u32::from(h)).sum()
}

#[test]
fn weapons_and_armour_tell_in_blows_and_volleys() {
    for attacker in [SPEARS, BOWS] {
        let plain = losses(attacker, &[], &[], false);
        let armed = losses(attacker, &[Effect::Weapons], &[], false);
        let clad = losses(attacker, &[], &[Effect::Armour], false);
        assert!(
            armed * 100 > plain * 104 && armed * 100 < plain * 112,
            "{armed} {plain}"
        );
        assert!(
            clad * 100 < plain * 97 && clad * 100 > plain * 90,
            "{clad} {plain}"
        );
    }
}

#[test]
fn quicker_volleys_do_more_and_covered_flanks_take_less() {
    let plain = losses(BOWS, &[], &[], false);
    let quick = losses(BOWS, &[Effect::Volleys], &[], false);
    assert!(quick > plain, "{quick} {plain}");
    let caught = losses(BOWS, &[], &[], true);
    let covered = losses(BOWS, &[], &[Effect::Flanks], true);
    assert!(covered < caught, "{covered} {caught}");
}

#[test]
fn a_resting_regiment_mends_a_hit_point_every_five_seconds() {
    for (knows, regained) in [(&[][..], 0), (&[Effect::Mending][..], 4)] {
        let mut w = knowing(&[], knows);
        let (bows, foe) = meet(&mut w, BOWS, SPEARS, false);
        run(&mut w, 15 * SECOND);
        assert!(order(&mut w, 0, Command::RemoveRegiment { regiment: bows }));
        run(&mut w, 5 * SECOND);
        let worst = |w: &World| {
            let men = usize::from(w.regiments.get(foe).unwrap().models);
            *w.regiments.model_hp(foe).unwrap()[..men]
                .iter()
                .min()
                .unwrap()
        };
        let hurt = worst(&w);
        assert!(hurt + 4 <= DRILL_UNITS[usize::from(SPEARS)].hp_per_model);
        run(&mut w, 20 * SECOND);
        assert_eq!(worst(&w) - hurt, regained);
    }
}

#[test]
fn a_charge_hits_harder_nerve_holds_longer_and_a_march_is_quicker() {
    let mut w = knowing(&[Effect::Charge], &[Effect::Nerve]);
    let mut plain = knowing(&[], &[]);
    let hit = |w: &mut World| {
        let (riders, foe) = {
            let foe = spawn(w, 1, SPEARS, 32, 24);
            (spawn(w, 0, KNIGHTS, 32, 44), foe)
        };
        assert!(order(
            w,
            0,
            Command::Attack {
                regiment: riders,
                target: foe
            }
        ));
        let break_at = w.regiments.get(foe).unwrap().break_at;
        for _ in 0..20 * SECOND {
            w.tick(&[]);
            let r = w.regiments.get(riders).unwrap();
            if r.charge > 0 {
                return (u32::from(r.charge_bonus), break_at);
            }
        }
        panic!("no charge");
    };
    let ((harder, held), (bonus, breaks)) = (hit(&mut w), hit(&mut plain));
    assert!(
        harder * 100 > bonus * 118 && harder * 100 < bonus * 132,
        "{harder} {bonus}"
    );
    assert_eq!(breaks - held, 3);

    let gone = |knows: &[Effect]| {
        let mut w = knowing(knows, &[]);
        let regiment = spawn(&mut w, 0, SPEARS, 10, 40);
        let target = FxVec2::from_ints(60, 40);
        assert!(order(
            &mut w,
            0,
            Command::MoveTo {
                regiment,
                target,
                facing: None,
                files: 0,
                pace: Fx::ZERO,
                brigade: 0
            }
        ));
        let from = w.regiments.position(regiment).unwrap().x;
        run(&mut w, 10 * SECOND);
        w.regiments.position(regiment).unwrap().x - from
    };
    let (plain, quick) = (gone(&[]), gone(&[Effect::March]));
    assert!(quick * Fx::from_int(100) > plain * Fx::from_int(105));
    assert!(quick * Fx::from_int(100) < plain * Fx::from_int(111));
}

#[test]
fn walls_fall_quicker_to_a_side_that_knows_how() {
    let left = |knows: &[Effect]| {
        let mut w = knowing(knows, &[]);
        let structure = put_up(&mut w, 1, FORGE, 30, 30);
        let regiment = spawn(&mut w, 0, SPEARS, 31, 37);
        assert!(order(
            &mut w,
            0,
            Command::AttackStructure {
                regiment,
                structure
            }
        ));
        run(&mut w, 20 * SECOND);
        1000 - w.structures().unwrap().get(structure).unwrap().hp
    };
    let (plain, quick) = (left(&[]), left(&[Effect::Walls]));
    assert!(plain > 5, "{plain}");
    assert!(
        (140..=160).contains(&(quick * 100 / plain)),
        "{quick} {plain}"
    );
}

/// A bow's light arrow gains from a veteran's rank and its side's weapons
/// alike: what they add to it is not rounded away.
#[test]
fn light_arrows_gain_from_weapons_too() {
    assert_eq!(DRILL_UNITS[usize::from(BOWS)].missile_damage, 4);
    let plain = losses(BOWS, &[], &[], false);
    let armed = losses(BOWS, &[Effect::Weapons], &[], false);
    assert!(armed * 100 > plain * 105, "{armed} {plain}");
}
