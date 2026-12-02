//! What hamlets sell besides Marrow, in real use (docs/47-the-reach-lives.md,
//! stage 2b), on a real grown Conquest map and the real game data: a
//! regiment of player 0's comes to the map's Bazaar (or a Town) and hires
//! every mercenary it offers, which take supply and pay upkeep each minute;
//! the pool runs dry; a rumour shows an enemy regiment far off in the fog;
//! a hero buys an item and the shop restocks; the Reeve goes after five
//! minutes; and once player 0's Grub is all given away, the rest are warned
//! and leave.

use gc_sim::events::Event;
use gc_sim::hamlets::{HIRE_RULES, HamletKind, REEVE_SECS, RESTOCK_SECS, Refused, UPKEEP_SECS};
use gc_sim::{Command, PlayerCommand, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{MapSize, Tempo};

use super::arena;
use super::camps::{beside, hero_at};
use super::{Report, Scenario};
use crate::conquest;
use crate::headless::{Headless, Real};
use gc_data::Faction;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "mercenaries",
    about: "hire every mercenary at the Bazaar, a rumour in the fog, a hero shops, upkeep unpaid and the mercenaries leave",
    budget_ms: 20_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
const SEED: u64 = 0x6e7c;
/// A rumour's mark: this far from the hamlet, tiles.
const RUMOUR_AT: i32 = 48;

/// A Medium grown map, Ember Clans against the Brood, both rich.
fn rich_world(real: &Real) -> World {
    let tiles = MapSize::Medium.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, SEED);
    let h = Headless::new(real, map, &[Faction::EmberClans, Faction::Brood], SEED);
    // Victory by annihilation: played in fog of war.
    let mut plan = h.plan(Tempo::Standard, Victories::BOTH);
    plan.start[0] = (5000, 2000);
    plan.start[1] = (5000, 2000);
    let mut world = h.world(&plan);
    h.open(&mut world, World::tick);
    world
}

/// `s` seconds, the orders given in the first tick, the events kept.
pub(super) fn play(
    world: &mut World,
    report: &mut Report,
    s: u32,
    orders: &[PlayerCommand],
) -> Vec<Event> {
    let mut log = Vec::new();
    report.tick(world, orders);
    log.extend_from_slice(world.events());
    for _ in 1..s * SECOND {
        report.tick(world, &[]);
        log.extend_from_slice(world.events());
    }
    log
}

fn run(real: &Real, report: &mut Report) {
    let mut world = rich_world(real);
    let find = |kind| world.hamlets().position(|h| h.kind == kind);
    let Some(k) = find(HamletKind::Bazaar).or(find(HamletKind::Town)) else {
        report.check("the map has a Town or a Bazaar", false);
        return;
    };
    let h = world.hamlets().nth(k).unwrap();
    report.metric("hamlet", format!("{:?} {k}", h.kind));
    let Some(by) = beside(&world, h.at, 7, 0) else {
        report.check("open ground by the green", false);
        return;
    };
    // Two Farmsteads for the supply the mercenaries take.
    let farm = real.building("Farmstead");
    let farms: Vec<_> = [0, 2]
        .into_iter()
        .filter_map(|n| beside(&world, h.at, 26, n))
        .map(|p| (farm, (p.x.floor_int(), p.y.floor_int()), 0))
        .collect();
    arena::put_up(&mut world, 0, &farms);
    let mine = arena::spawn(&mut world, 0, &[(real.ember_line()[0], by)], arena::EAST)[0];
    play(&mut world, report, 2, &[]);

    // Every mercenary it offers.
    let supply_before = world.bank(0).map_or(0, |b| b.supply_used);
    let kinds = h.kind.hires();
    let mut hired = Vec::new();
    for &kind in kinds {
        let answer = world.hire_check(0, k, kind);
        let order = arena::order(
            0,
            Command::Hire {
                hamlet: k as u8,
                kind: kind as u8,
            },
        );
        let log = play(&mut world, report, 1, &[order]);
        let got = log.iter().find_map(|e| match *e {
            Event::Hired {
                owner: 0, regiment, ..
            } => Some(regiment),
            _ => None,
        });
        report.metric(format!("hire {kind:?}"), format!("{answer:?}"));
        hired.extend(got.map(|r| (kind, r)));
    }
    report.check(
        "every mercenary it offers is hired",
        hired.len() == kinds.len(),
    );
    let supply: u32 = kinds
        .iter()
        .map(|&k| u32::from(HIRE_RULES[k as usize].supply))
        .sum();
    let supply_after = world.bank(0).map_or(0, |b| b.supply_used);
    report.metric("supply", format!("{supply_before} -> {supply_after}"));
    report.check(
        "the mercenaries take their supply",
        supply_after >= supply_before + supply,
    );
    report.check(
        "the pool is spent after its hires",
        world.stall(k).is_some_and(|(pool, _)| pool == 0)
            && world.hire_check(0, k, kinds[0]) == Err(Refused::NoneLeft),
    );
    let in_reach = hired.iter().all(|&(_, r)| {
        (world.regiments.get(r)).is_some_and(|v| super::camps::tiles(v.position - h.at) <= 14.0)
    });
    report.check("they come out on the green", in_reach);

    // A rumour: an enemy regiment far off in the fog is seen while it lasts.
    let far = beside(&world, h.at, RUMOUR_AT, 2);
    if let Some(far) = far {
        let foe = arena::spawn(
            &mut world,
            1,
            &[(real.unit("Skitterlings"), far)],
            arena::EAST,
        )[0];
        play(&mut world, report, 2, &[]);
        let hidden_before = !world.sees(0, foe);
        let order = arena::order(
            0,
            Command::Rumour {
                hamlet: k as u8,
                at: far,
            },
        );
        play(&mut world, report, 2, &[order]);
        let seen = world.sees(0, foe);
        report.metric("fog of war", world.fog());
        report.check(
            "a rumour shows an enemy regiment hidden in the fog",
            !world.fog() || (hidden_before && seen),
        );
        let mut circles = Vec::new();
        world.sight(0, &mut circles);
        report.check(
            "the rumour's circle is in the side's sight",
            !world.fog() || circles.iter().any(|&(c, _)| (c - far).length_sq_raw() == 0),
        );
        report.check(
            "a second rumour waits its turn",
            world.rumour_check(0, k, far) == Err(Refused::Busy),
        );
    } else {
        report.check("open ground for the rumour's mark", false);
    }

    // A hero buys the dearest item it can.
    let hero_spot = beside(&world, h.at, 5, 4).unwrap_or(by);
    play(
        &mut world,
        report,
        1,
        &[hero_at(0, real.unit("The Daimyo"), hero_spot)],
    );
    let hero = (world.heroes().find(|h| h.owner == 0)).and_then(|h| h.regiment);
    let stock = world.stall(k).map(|(_, s)| s).unwrap_or_default();
    report.metric("stock", format!("{stock:?}"));
    let bought = hero.and_then(|hero| {
        let slot = (0..stock.len()).find(|&s| world.buy_check(0, hero, k, s).is_ok())?;
        let order = arena::order(
            0,
            Command::BuyItem {
                hero,
                hamlet: k as u8,
                slot: slot as u8,
            },
        );
        play(&mut world, report, 1, &[order]);
        Some(slot)
    });
    let carried =
        (world.heroes().find(|h| h.owner == 0)).map_or(0, |h| h.items.iter().flatten().count());
    report.check(
        "a hero at the shop buys an item and carries it",
        bought.is_some() && carried == 1,
    );
    report.check(
        "the slot it bought from is empty until the restock",
        bought.is_some_and(|s| world.stall(k).is_some_and(|(_, st)| st[s].is_none())),
    );

    // Five minutes: upkeep paid each minute, the shop restocks, the Reeve
    // goes.
    let log = play(&mut world, report, RESTOCK_SECS.max(REEVE_SECS) + 2, &[]);
    let unpaid = log
        .iter()
        .filter(|e| matches!(e, Event::UpkeepUnpaid { owner: 0, .. }))
        .count();
    report.check("five minutes of upkeep are paid", unpaid == 0);
    report.check(
        "the shop has restocked",
        bought.is_some_and(|s| world.stall(k).is_some_and(|(_, st)| st[s].is_some())),
    );
    let reeve = hired
        .iter()
        .find(|&&(kind, _)| kind == gc_sim::hamlets::Hire::Reeve);
    report.check(
        "the Reeve has gone after five minutes",
        reeve.is_none_or(|&(_, r)| world.regiments.get(r).is_none()),
    );

    // All its Grub given away (and what its workers bring in after):
    // the rest are warned, then leave.
    let mut log = Vec::new();
    for _ in 0..(3 * UPKEEP_SECS + 2) / 2 {
        let grub = world.bank(0).map_or(0, |b| b.grub);
        let lots = (grub / 100).min(25) as u8;
        let gift = arena::order(
            0,
            Command::Gift {
                hamlet: k as u8,
                lots,
            },
        );
        let orders = if lots > 0 { vec![gift] } else { Vec::new() };
        log.extend(play(&mut world, report, 2, &orders));
    }
    let left = log
        .iter()
        .filter(|e| matches!(e, Event::MercenaryLeft { owner: 0, .. }))
        .count();
    let warned = log
        .iter()
        .any(|e| matches!(e, Event::UpkeepUnpaid { owner: 0, .. }));
    let staying = hired
        .iter()
        .filter(|&&(_, r)| world.regiments.get(r).is_some())
        .count();
    report.metric("Grub after the gifts", world.bank(0).map_or(0, |b| b.grub));
    report.metric("mercenaries left unpaid", left);
    report.check(
        "unpaid mercenaries are warned, then leave",
        warned && left > 0 && staying == 0,
    );
    report.check(
        "the regiment that hired them is still there",
        world.regiments.get(mine).is_some(),
    );
}
