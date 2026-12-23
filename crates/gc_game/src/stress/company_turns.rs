//! Mercenary companies in real use (docs/47-the-reach-lives.md, stage 3,
//! "Mercenary companies"), on a real grown Medium Conquest map and the real
//! game data, which has two companies:
//!
//! - player 0 brings a regiment to a company and hires it: it costs its
//!   price, takes its supply and its regiments are player 0's and march
//!   to their orders;
//! - player 1 attacks it and, mid-battle, outbids player 0 (a company that
//!   would take the offer): the company keeps fighting for player 0 until
//!   the fight is over, then goes back to the Grubfolk, walks to player 1's
//!   regiment standing off, and is theirs when player 1 pays. At no tick do
//!   its regiments answer to two players;
//! - then two General computer players play the same map from the start,
//!   with [`RICH_START`] in hand so that they want a company at once, and
//!   hire, keep, pay or dismiss it; and once more from the usual start,
//!   the Brood against the Choir ([`USUAL_SEED`]), where the coin is short:
//!   they hire one all the same, and pay it or let it go in time.

use gc_sim::companies::{Duty, OUTBID_PERCENT};
use gc_sim::events::Event;
use gc_sim::{Command, PlayerId, RegimentHandle, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{MapSize, Tempo};

use super::arena;
use super::camps::{beside, tiles};
use super::mercenaries::play;
use super::{Report, Scenario};
use crate::conquest;
use crate::headless::{Headless, Real};
use gc_data::Faction;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "company-turns",
    about: "hire a mercenary company, outbid mid-battle, it changes sides only out of the fight, computer players and companies",
    budget_ms: 40_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
const SEED: u64 = 0xc0b1;
/// The usual start's map: its Brood hires early and spends all it has.
const USUAL_SEED: u64 = SEED + 1;
/// How long the computer players play, seconds.
const AI_SECS: u32 = 10 * 60;
/// Grub and Marrow in hand that make a computer player want a company.
const RICH_START: (u32, u32) = (1500, 600);
/// How long player 0's own regiment is given to be off, seconds.
const OFF_SECS: u32 = 15;
/// The longest the turned company is given to come over, seconds.
const TURN_SECS: u32 = 90;

fn game(real: &Real, factions: [Faction; 2], seed: u64) -> Headless<'_> {
    let tiles = MapSize::Medium.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, seed);
    Headless::new(real, map, &factions, seed)
}

/// Company `k`'s standing regiments.
fn regiments_of(world: &World, k: usize) -> Vec<RegimentHandle> {
    (world.companies()[k].regiments.iter().flatten().copied())
        .filter(|&h| world.regiments.get(h).is_some())
        .collect()
}

/// The players company `k`'s regiments answer to (one, unless broken).
fn owners_of(world: &World, k: usize) -> Vec<PlayerId> {
    let mut owners: Vec<PlayerId> = (regiments_of(world, k).iter())
        .filter_map(|&h| world.regiments.get(h).map(|r| r.owner))
        .collect();
    owners.dedup();
    owners
}

fn engaged(world: &World, k: usize) -> bool {
    (regiments_of(world, k).iter()).any(|&h| world.regiments.get(h).is_some_and(|r| r.engaged))
}

fn run(real: &Real, report: &mut Report) {
    let game = game(real, [Faction::EmberClans, Faction::Brood], SEED);
    let mut plan = game.plan(Tempo::Standard, Victories::BOTH);
    plan.start[0] = (5000, 2000);
    plan.start[1] = (5000, 2000);
    let mut world = game.world(&plan);
    game.open(&mut world, World::tick);
    let n = world.companies().len();
    report.metric(
        "companies",
        format!(
            "{:?}",
            (world.companies().iter())
                .map(|c| (c.setup.kind, c.setup.honour))
                .collect::<Vec<_>>()
        ),
    );
    report.check("a Medium map has two companies", n == 2);
    // A company that would take an outbid from a fresh employer: trust 53
    // (the hire) and honour under 47.
    let Some(k) = (0..n).min_by_key(|&k| world.companies()[k].setup.honour) else {
        return;
    };
    hire_and_turn(real, report, &mut world, k);
    computer_players(report, &game, "rich", Some(RICH_START));
    let usual = self::game(real, [Faction::Brood, Faction::Choir], USUAL_SEED);
    computer_players(report, &usual, "usual", None);
}

fn hire_and_turn(real: &Real, report: &mut Report, world: &mut World, k: usize) {
    let Some(home) = world.company_at(k) else {
        return;
    };
    // Farmsteads for the supply, both players'.
    for p in [0, 1] {
        let built = farms(real, world, p, home, 2);
        report.check(format!("player {p}'s Farmsteads are up"), built == 2);
    }
    let Some(by) = beside(world, home, 6, 0) else {
        report.check("open ground by the company", false);
        return;
    };
    let unit = real.ember_line()[0];
    let hirer = arena::spawn(world, 0, &[(unit, by)], arena::EAST)[0];
    play(world, report, 2, &[]);

    // The hire.
    let quote = world.hire_company_check(0, k);
    report.metric("hire", format!("{quote:?}"));
    let Ok(q) = quote else {
        report.check("player 0 can hire the company", false);
        return;
    };
    let supply_before = world.bank(0).map_or(0, |b| b.supply_used);
    let grub_before = world.bank(0).map_or(0, |b| b.grub);
    let hire = arena::order(0, Command::HireCompany { company: k as u8 });
    let log = play(world, report, 1, &[hire]);
    let supply_after = world.bank(0).map_or(0, |b| b.supply_used);
    report.metric("supply", format!("{supply_before} -> {supply_after}"));
    report.check(
        "the company is hired, paid for and player 0's",
        log.iter()
            .any(|e| matches!(*e, Event::CompanyHired { company, owner: 0 } if usize::from(company) == k))
            && owners_of(world, k) == [0]
            && world.bank(0).map_or(0, |b| b.grub) + q.now.grub <= grub_before,
    );
    report.check(
        "the company takes its supply",
        supply_after >= supply_before + u32::from(world.companies()[k].setup.kind.rule().supply),
    );
    // It marches to player 0's orders.
    let captain = regiments_of(world, k)[0];
    let from = world.regiments.position(captain).unwrap_or(home);
    let to = beside(world, from, 8, 1).unwrap_or(from);
    let walk = arena::move_to(0, captain, to);
    play(world, report, 8, &[walk]);
    let moved = world
        .regiments
        .position(captain)
        .map_or(0.0, |p| tiles(p - from));
    report.metric("captain moved, tiles", format!("{moved:.1}"));
    report.check("the company marches to player 0's orders", moved > 3.0);

    // Player 0's own regiment goes far off, out of the fight and of the
    // handover's way; player 1 attacks the company and keeps a regiment
    // standing off to take it over.
    let away = beside(world, home, 60, 2).unwrap_or(home);
    play(world, report, OFF_SECS, &[arena::move_to(0, hirer, away)]);
    let at = world.regiments.position(captain).unwrap_or(home);
    let brood = real.unit("Skitterlings");
    let (Some(fighter), Some(bidder)) = (
        raise_by(world, 1, brood, at, 5),
        raise_by(world, 1, brood, at, 18),
    ) else {
        report.check("open ground by the company", false);
        return;
    };
    let p1 = [fighter, bidder];
    let attack = arena::order(
        1,
        Command::Attack {
            regiment: p1[0],
            target: captain,
        },
    );
    play(world, report, 3, &[attack]);
    report.check("the company is in a fight", engaged(world, k));
    let offer = world.outbid_check(1, k);
    report.metric("outbid", format!("{offer:?}"));
    let Ok(price) = offer else {
        report.check("player 1 can outbid", false);
        return;
    };
    report.check(
        "an outbid costs half the fee again",
        price.now.grub > q.now.grub && OUTBID_PERCENT == 150,
    );
    let grub1 = world.bank(1).map_or(0, |b| b.grub);
    let outbid = arena::order(1, Command::Outbid { company: k as u8 });
    let mut log = play(world, report, 1, &[outbid]);
    report.check(
        "the company takes player 1's offer",
        log.iter()
            .any(|e| matches!(*e, Event::CompanyTurned { from: 0, to: 1, .. })),
    );
    // Every tick: one master at a time, never handed over mid-fight.
    let (mut split, mut left_fighting) = (false, false);
    let mut fought_on = 0;
    let mut was = owners_of(world, k);
    for _ in 0..TURN_SECS * SECOND {
        let fighting = engaged(world, k);
        report.tick(world, &[]);
        log.extend_from_slice(world.events());
        let now = owners_of(world, k);
        split |= now.len() > 1;
        if was == [0] && now != was && fighting {
            left_fighting = true;
        }
        if now == [0] && fighting {
            fought_on += 1;
        }
        was = now;
        if matches!(world.companies()[k].duty, Duty::Serving { owner: 1, .. }) {
            break;
        }
    }
    report.metric(
        "fought on for player 0 after the offer, s",
        format!("{:.1}", fought_on as f32 / SECOND as f32),
    );
    report.metric("duty", format!("{:?}", world.companies()[k].duty));
    report.check("no regiment answers to two players", !split);
    report.check("it never changes hands mid-fight", !left_fighting);
    report.check(
        "it left player 0, went back to the Grubfolk and came over to player 1",
        log.iter()
            .any(|e| matches!(*e, Event::CompanyLeft { from: 0, .. }))
            && owners_of(world, k) == [1]
            && world.bank(1).map_or(0, |b| b.grub) + price.now.grub <= grub1,
    );
}

/// Put down a regiment of `unit` of `player`'s about `r` tiles from `at`,
/// trying spot after spot.
fn raise_by(
    world: &mut World,
    player: PlayerId,
    unit: u16,
    at: gc_fixed::FxVec2,
    r: i32,
) -> Option<RegimentHandle> {
    for n in 0..8 {
        let Some(p) = beside(world, at, r, n) else {
            continue;
        };
        let before: Vec<_> = world.regiments.iter().map(|r| r.handle).collect();
        let spawn = super::camps::spawn_at(player, unit, p);
        if world.tick(&[spawn]).commands_applied == 1 {
            return world
                .regiments
                .iter()
                .map(|r| r.handle)
                .find(|h| !before.contains(h));
        }
    }
    None
}

/// Put up `count` Farmsteads of `player`'s round `home`, trying spot
/// after spot; how many went up.
pub(crate) fn farms(
    real: &Real,
    world: &mut World,
    player: PlayerId,
    home: gc_fixed::FxVec2,
    count: usize,
) -> usize {
    let farm = real.building("Farmstead");
    let mut built = 0;
    for r in [24, 30, 36, 42] {
        for n in 0..8 {
            if built == count {
                return built;
            }
            let Some(at) = beside(world, home, r, n) else {
                continue;
            };
            let order = arena::order(
                player,
                Command::SpawnStructure {
                    building: farm,
                    tile: (at.x.floor_int() as i16, at.y.floor_int() as i16),
                    turn: 0,
                },
            );
            built += world.tick(&[order]).commands_applied as usize;
        }
    }
    built
}

/// Two General computer players from the start of a fresh match, with
/// `start` in hand (the usual without): the companies they hired.
fn computer_players(report: &mut Report, game: &Headless, name: &str, start: Option<(u32, u32)>) {
    let mut plan = game.plan(Tempo::Standard, Victories::BOTH);
    for bank in &mut plan.start {
        *bank = start.unwrap_or(*bank);
    }
    let mut world = game.world(&plan);
    game.open(&mut world, World::tick);
    let mut minds = game.minds();
    minds.add(game.mind(0, gc_ai::Difficulty::General, 3, None));
    minds.add(game.mind(1, gc_ai::Difficulty::General, 9, None));
    let mut cmds = Vec::new();
    let mut richest = [0u32; 2];
    let starts: Vec<_> = (0..2)
        .filter_map(|p| {
            (world.structures()?.iter())
                .find(|v| v.owner == p)
                .map(|v| gc_fixed::FxVec2::from_ints(v.tile.0, v.tile.1))
        })
        .collect();
    report.metric(
        format!("{name} start: companies from the starts, tiles"),
        format!(
            "{:?}",
            (world.companies().iter())
                .map(|c| starts
                    .iter()
                    .map(|&s| tiles(c.setup.home - s) as i32)
                    .collect::<Vec<_>>())
                .collect::<Vec<_>>()
        ),
    );
    let (mut hired, mut unpaid, mut left, mut turned) = (0, 0, 0, 0);
    for _ in 0..AI_SECS * SECOND {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        for (p, r) in richest.iter_mut().enumerate() {
            *r = (*r).max(world.bank(p as u8).map_or(0, |b| b.grub));
        }
        for e in world.events() {
            match e {
                Event::CompanyHired { .. } => hired += 1,
                Event::CompanyUnpaid { .. } => unpaid += 1,
                Event::CompanyLeft { .. } => left += 1,
                Event::CompanyTurned { .. } => turned += 1,
                _ => {}
            }
        }
    }
    report.metric(
        format!("{name} start: most Grub banked"),
        format!("{richest:?}"),
    );
    report.metric(
        format!("{name} start: companies hired by the computer players"),
        hired,
    );
    report.metric(format!("{name} start: upkeep missed"), unpaid);
    report.metric(format!("{name} start: companies that left"), left);
    report.metric(format!("{name} start: companies outbid"), turned);
    report.check(
        format!("{name} start: the computer players hire a company"),
        hired >= 1,
    );
    report.check(
        format!("{name} start: they miss no company's upkeep"),
        unpaid == 0,
    );
    // A cheat would leave every company dearer to them.
    report.check(
        format!("{name} start: the computer players never cheat a company"),
        (0..2).all(|p| {
            (0..world.companies().len()).all(|k| {
                world.company_quote(p, k).is_some_and(|q| {
                    q.upkeep.grub <= world.companies()[k].setup.kind.rule().upkeep.0
                })
            })
        }),
    );
}
