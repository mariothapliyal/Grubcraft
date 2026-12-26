//! Research (`gc_sim::research`, docs/51-research.md), in real use on the
//! real game data.
//!
//! - **The till.** The Clans begin a study at a Forge and call it off: it
//!   costs its price, and three quarters of it come back.
//! - **Steel and plate.** Two Yumi regiments shoot at Bone Pikes for a
//!   while: with the three levels of Folded Steel they take more, and
//!   against pikes with the three levels of Bone Indemnity less.
//! - **Computer players use it.** Four Generals, one of each faction,
//!   play the Four Teeth. One with a small army fights on without, so at
//!   least two have to have studied by the end.

use gc_ai::Difficulty;
use gc_data::Faction::{self, CarrionConcord, EmberClans};
use gc_sim::research::Effect;
use gc_sim::structures::CANCEL_REFUND_PERCENT;
use gc_sim::{Command, PlayerId, StructureHandle, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::Tempo;

use super::arena::{Arena, EAST, Real, WEST, centre, hp, order, put_up, spawn};
use super::{Report, Scenario};
use crate::conquest;
use crate::headless::Headless;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "research",
    about: "studies: the price and the refund, what weapons and armour do in a real fight, and Generals that study",
    budget_ms: 30_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
/// How long the four Generals play.
const MATCH_MINUTES: u32 = 20;
/// How long the bows shoot.
const VOLLEYS: u32 = 25 * SECOND;

fn run(real: &Real, report: &mut Report) {
    till(real, report);
    steel_and_plate(real, report);
    computer_players(real, report);
}

/// Two sides, each with its last main building and the place it studies.
fn arena(real: &Real, seed: u64) -> (World, [StructureHandle; 2]) {
    let factions = [Some(EmberClans), Some(CarrionConcord)];
    let mut world = Arena::new(96).world_for(real, seed, 3000, &factions, &[]);
    let mut place = |p: PlayerId, main: &str, at: &str, x: i32| {
        let sites = [
            (real.building(main), (x, 6), 0),
            (real.building(at), (x, 20), 0),
        ];
        put_up(&mut world, p, &sites)[1]
    };
    let places = [
        place(0, "Daimyo's Citadel", "Forge", 8),
        place(1, "Grand Bourse", "Guildhall", 80),
    ];
    (world, places)
}

/// The study of `effect` at `level` in the building type of `h`.
fn item_of(world: &World, h: StructureHandle, effect: Effect, level: u8) -> u8 {
    let building = (world.structures().and_then(|s| s.get(h))).map(|s| s.building);
    let table = world.research().expect("a Conquest match").table();
    let found = (table.iter())
        .position(|r| Some(r.building) == building && r.effect == effect && r.level == level);
    found.expect("the place studies it") as u8
}

fn till(real: &Real, report: &mut Report) {
    let (mut world, [forge, _]) = arena(real, 71);
    let bank = |w: &World| w.bank(0).map_or((0, 0), |b| (b.grub, b.marrow));
    let item = item_of(&world, forge, Effect::Weapons, 1);
    let r = world.research().expect("research").table()[usize::from(item)];
    let before = bank(&world);
    let study = Command::Research {
        structure: forge,
        item,
    };
    report.tick(&mut world, &[order(0, study)]);
    let begun = bank(&world);
    for _ in 0..10 * SECOND {
        report.tick(&mut world, &[]);
    }
    let under_way = world.research().and_then(|r| r.studying(forge));
    report.tick(
        &mut world,
        &[order(0, Command::CallOff { structure: forge })],
    );
    let after = bank(&world);
    let back = |n: u16| u32::from(n) * CANCEL_REFUND_PERCENT / 100;
    report.metric(
        "Grub and Marrow before, begun, called off",
        format!("{before:?} {begun:?} {after:?}"),
    );
    report.check(
        "a study costs its price, goes on, and gives three quarters back called off",
        begun
            == (
                before.0 - u32::from(r.cost_grub),
                before.1 - u32::from(r.cost_marrow),
            )
            && under_way.is_some_and(|(i, percent)| i == item && percent > 0)
            && after == (begun.0 + back(r.cost_grub), begun.1 + back(r.cost_marrow)),
    );
}

/// What is left of two Bone Pikes regiments in percent, stood in the bows
/// of two Yumi regiments, once each side has the levels of its study.
fn shot(real: &Real, report: &mut Report, weapons: u8, armour: u8) -> u32 {
    let (mut world, places) = arena(real, 72);
    for (p, effect, levels) in [(0, Effect::Weapons, weapons), (1, Effect::Armour, armour)] {
        let structure = places[usize::from(p)];
        for level in 1..=levels {
            let item = item_of(&world, structure, effect, level);
            report.tick(
                &mut world,
                &[order(p, Command::Research { structure, item })],
            );
            for _ in 0..120 * SECOND {
                if world.research().is_some_and(|r| r.knows(p, item)) {
                    break;
                }
                report.tick(&mut world, &[]);
            }
        }
        let lore = world.research().map(|r| r.lore(p)).unwrap_or_default();
        assert_eq!(lore.level(effect), levels, "studied in time");
    }
    let (yumi, pikes) = (real.unit("Yumi Ashigaru"), real.unit("Bone Pikes"));
    let bows = [(yumi, centre(36, 50)), (yumi, centre(36, 64))];
    let bows = spawn(&mut world, 0, &bows, EAST);
    let foes = [(pikes, centre(49, 50)), (pikes, centre(49, 64))];
    let foes = spawn(&mut world, 1, &foes, WEST);
    let left = |w: &World| foes.iter().map(|&h| hp(w, h)).sum::<u32>();
    let full = left(&world);
    let orders: Vec<_> = (bows.iter().zip(&foes))
        .map(|(&regiment, &target)| order(0, Command::Attack { regiment, target }))
        .collect();
    report.tick(&mut world, &orders);
    for _ in 0..VOLLEYS {
        report.tick(&mut world, &[]);
    }
    left(&world) * 1000 / full
}

fn steel_and_plate(real: &Real, report: &mut Report) {
    let plain = shot(real, report, 0, 0);
    let steel = shot(real, report, 3, 0);
    let plate = shot(real, report, 0, 3);
    report.metric(
        "Bone Pikes left under Yumi, per mille: plain, steel 3, plate 3",
        format!("{plain} {steel} {plate}"),
    );
    report.check(
        "three levels of steel take more of the pikes, three of plate save some",
        steel < plain && plain < plate,
    );
}

fn computer_players(real: &Real, report: &mut Report) {
    // (On this seed three study; on one of sixteen tried only one lives to.)
    let game = Headless::new(real, conquest::make_map(1, 0, 8), &Faction::ALL, 7);
    let plan = game.plan(Tempo::Standard, Victories::default());
    let mut world = game.world(&plan);
    game.open(&mut world, |w, orders| report.tick(w, orders));
    let mut minds = game.minds();
    for p in 0..4 {
        minds.add(game.mind(p, Difficulty::General, 3 + 6 * p as u32, None));
    }
    let mut cmds = Vec::new();
    // When each side began its first study.
    let mut first = [None; 4];
    for t in 0..MATCH_MINUTES * 60 * SECOND {
        minds.tick(&world, &mut cmds);
        for c in &cmds {
            if matches!(c.command, Command::Research { .. }) {
                first[usize::from(c.player)].get_or_insert(t);
            }
        }
        report.tick(&mut world, &cmds);
        cmds.clear();
    }
    let mut study = 0;
    for (p, faction) in (0..).zip(Faction::ALL) {
        let research = world.research().expect("research");
        let known = (0..research.table().len())
            .filter(|&i| research.knows(p, i as u8))
            .count();
        let realm = minds.get(p).and_then(|m| m.realm());
        report.metric(
            format!("{faction:?} General: first study, studies, and at the end"),
            format!(
                "{} {known} {}",
                super::seconds(first[usize::from(p)]),
                realm.map_or(String::new(), gc_ai::conquest::Realm::summary)
            ),
        );
        study += u32::from(known > 0);
    }
    report.check("at least two of the four Generals have studied", study >= 2);
}
