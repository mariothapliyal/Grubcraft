//! A player drops out of a network Conquest match mid-game and the host's
//! computer plays their side until they rejoin (docs/11-networking.md,
//! "Disconnects and rejoining"). Two Generals play Ribcage Pass; at six
//! minutes side 1's player drops: their side stands idle for half a minute
//! (Wait running out, say), then `gc_match::cover` seats the cover mind,
//! which must pick up the town and army where they stand and go on
//! gathering, building and training. When the player is back the mind is
//! taken out again and the side gets no more orders from it.

use std::time::Instant;

use gc_ai::{Difficulty, Minds};
use gc_data::Faction;
use gc_match::cover::{Change, Cover};
use gc_sim::{PlayerId, TICKS_PER_SECOND, Victories, World};

use super::arena::Real;
use super::{Report, Scenario};
use crate::conquest;
use crate::conquest_ai::temper;
use crate::headless::Headless;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "dropped-player",
    about: "the computer takes over a Conquest side whose player dropped, then gives it back",
    budget_ms: 15_000,
    run,
};

const SEED: u64 = 0xD0_0B5E;
/// Ribcage Pass, a one-on-one.
const MAP: usize = 0;
const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::EmberClans];
const AWAY: PlayerId = 1;
/// Ticks in which every planner of a mind just seated has had its first
/// look: each waits for its place in its round, three seconds at most.
const FIRST_LOOKS: u32 = 5 * TICKS_PER_SECOND;

/// Side `p`'s buildings standing, regiments and soldiers.
fn standing(world: &World, p: PlayerId) -> (usize, usize, usize) {
    let buildings = (world.structures()).map_or(0, |s| s.iter().filter(|v| v.owner == p).count());
    let mine = || world.regiments.iter().filter(|r| r.owner == p);
    let soldiers = mine().map(|r| usize::from(r.models)).sum();
    (buildings, mine().count(), soldiers)
}

fn run(real: &Real, report: &mut Report) {
    let game = Headless::new(real, conquest::make_map(MAP, 0, SEED), &FACTIONS, SEED);
    // Nobody wins: a side put out ends the cover early.
    let victories = Victories {
        annihilation: false,
        heart: false,
    };
    let mut world = game.world(&game.plan(gc_ui::lobby::Tempo::Standard, victories));
    game.open(&mut world, |w, orders| report.tick(w, orders));
    let mut minds = game.minds();
    // The side that stays plays as a Recruit: the check is that the cover
    // keeps the side going, not who wins. Against a General that came on
    // with its whole army, the side fell within the six minutes once the
    // Generals learned to finish a beaten side (2026-12-01).
    for i in 0..FACTIONS.len() {
        let level = if i == usize::from(AWAY) {
            Difficulty::General
        } else {
            Difficulty::Recruit
        };
        minds.add(game.mind(i, level, temper(SEED, i), None));
    }
    let mut cover = Cover::default();
    let mut changes = Vec::new();
    let mut cmds = Vec::new();
    // When the cover mind was seated, and the slowest tick of the minds in
    // its first seconds, by when each of its planners has looked at the town
    // it takes over.
    let mut seated = None;
    let mut first_looks_ms = 0.0f64;
    // The away side's regiments and buildings seen so far, and those that
    // came new while the computer covered it (trained, or put up): its net
    // count can fall under attack whatever it makes.
    let mut seen = std::collections::HashSet::new();
    let mut made = 0usize;
    // Play `seconds` with the places in `away` uncommanded; the away side's
    // orders.
    let mut play = |world: &mut World, minds: &mut Minds, away: &[PlayerId], seconds: u32| {
        let mut orders = 0;
        for _ in 0..seconds * TICKS_PER_SECOND {
            cmds.clear();
            let began = Instant::now();
            let roll = SEED ^ u64::from(world.tick_count());
            let new = cover.follow(away, world, minds, &mut cmds, |p| game.cover_mind(p, roll));
            if new.iter().any(|c| matches!(c, Change::Took(_))) {
                seated = Some(world.tick_count());
            }
            changes.extend(new);
            minds.tick(world, &mut cmds);
            if seated.is_some_and(|t| world.tick_count() < t + FIRST_LOOKS) {
                first_looks_ms = first_looks_ms.max(began.elapsed().as_secs_f64() * 1000.0);
            }
            orders += cmds.iter().filter(|c| c.player == AWAY).count();
            report.tick(world, &cmds);
            let regiments = (world.regiments.iter())
                .filter(|r| r.owner == AWAY)
                .map(|r| (0, r.handle.index, r.handle.generation));
            let buildings = (world.structures().into_iter())
                .flat_map(|st| st.iter().filter(|v| v.owner == AWAY))
                .map(|v| (1, v.handle.index, v.handle.generation));
            for h in regiments.chain(buildings).collect::<Vec<_>>() {
                if seen.insert(h) && away.contains(&AWAY) {
                    made += 1;
                }
            }
            if world.verdict().is_some() {
                break;
            }
        }
        orders
    };

    play(&mut world, &mut minds, &[], 6 * 60);
    // The player drops: their own mind (standing in for them) stops, and
    // for half a minute nobody commands the side.
    minds.remove(AWAY);
    let idle = play(&mut world, &mut minds, &[], 30);
    let before = standing(&world, AWAY);
    let away_orders = play(&mut world, &mut minds, &[AWAY], 6 * 60);
    let after = standing(&world, AWAY);
    let clicks = (minds.get(AWAY))
        .and_then(|m| m.realm())
        .map_or(0, |r| r.clicks().count);
    // Back: the side is theirs again.
    let back = play(&mut world, &mut minds, &[], 10);

    report.metric(
        "side 1 at takeover (buildings, regiments, soldiers)",
        format!("{before:?}"),
    );
    report.metric("six minutes later", format!("{after:?}"));
    report.metric("regiments and buildings made while covered", made);
    report.metric(
        "cover mind's orders / economy clicks",
        format!("{away_orders} / {clicks}"),
    );
    report.metric(
        "slowest tick of the minds in its first 5 seconds",
        format!("{first_looks_ms:.1} ms"),
    );
    report.check("nobody commands the side while it waits", idle == 0);
    report.check(
        "the computer took the side and gave it back",
        changes == [Change::Took(AWAY), Change::Gave(AWAY)],
    );
    report.check(
        "the cover mind gave orders and ran the economy",
        away_orders > 0 && clicks > 0,
    );
    report.check("the side built or trained while covered", made > 0);
    report.check("the side still stands", after.0 > 0);
    report.check("no orders for the side once it is given back", back == 0);
}
