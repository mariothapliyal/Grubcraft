//! The post-game screen's chronicle in real use (docs/47-the-reach-lives.md,
//! stage 5): two General computer players play a Medium Conquest match at
//! Swift tempo with Titan Events on, and the chronicle watching it finds
//! what the screen shows: income, army value and supply for both sides
//! every ten seconds, the battles they fought (with both sides' losses and
//! the regiments in each), the deadliest regiment, and what watching costs
//! a tick.

use std::time::{Duration, Instant};

use gc_match::chronicle::{Chronicle, MIN_LOST, SAMPLE_SECS};
use gc_sim::{TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{MapSize, Tempo};

use super::{Report, Scenario};
use crate::conquest::{self, LandOptions};
use crate::headless::{Headless, Real};
use gc_data::Faction;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "chronicle",
    about: "the post-game screen's graphs, battles and deadliest regiment from two Generals' Conquest match",
    budget_ms: 30_000,
    run,
};

const SEED: u64 = 0x7175;
const MINUTES: u32 = 14;

fn run(real: &Real, report: &mut Report) {
    let tiles = MapSize::Medium.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, SEED);
    let factions = [Faction::EmberClans, Faction::Brood];
    let game = Headless::new(real, map, &factions, SEED);
    let plan = game.plan_with(Tempo::Swift, Victories::BOTH, LandOptions::TITAN);
    let mut world = game.world(&plan);
    game.open(&mut world, World::tick);
    let mut minds = game.minds();
    minds.add(game.mind(0, gc_ai::Difficulty::General, 3, None));
    minds.add(game.mind(1, gc_ai::Difficulty::General, 9, None));
    let mut chronicle = Chronicle::new(factions.len());
    let (mut cmds, mut watching, mut worst) = (Vec::new(), Duration::ZERO, Duration::ZERO);
    let start = world.tick_count();
    while world.verdict().is_none() && world.tick_count() < start + MINUTES * 60 * TICKS_PER_SECOND
    {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        let began = Instant::now();
        chronicle.observe(&world);
        let took = began.elapsed();
        watching += took;
        worst = worst.max(took);
    }
    let ticks = world.tick_count();
    report.metric("match played", super::clock(Some(ticks)));
    let per_tick = watching.as_secs_f64() * 1e6 / f64::from(ticks.max(1));
    report.metric(
        "watching a tick, typical and slowest",
        format!("{per_tick:.1} us, {} us", worst.as_micros()),
    );

    let samples = &chronicle.samples;
    let expected = ticks / (SAMPLE_SECS * TICKS_PER_SECOND);
    report.metric("samples", samples.len());
    report.check(
        "a sample every ten seconds",
        samples.len() as u32 == expected,
    );
    let peak = |f: fn(&gc_match::chronicle::Sample) -> [u32; 8], p: usize| {
        samples.iter().map(|s| f(s)[p]).max().unwrap_or(0)
    };
    for p in 0..2 {
        report.metric(
            format!("player {p}'s peak income a minute, army value, supply"),
            format!(
                "{} / {} / {}",
                peak(|s| s.income, p),
                peak(|s| s.army, p),
                peak(|s| s.supply, p)
            ),
        );
    }
    report.check(
        "both sides' income, army value and supply are sampled",
        (0..2).all(|p| {
            peak(|s| s.income, p) > 0 && peak(|s| s.army, p) > 0 && peak(|s| s.supply, p) > 0
        }),
    );
    // World parties (creeps, Grubfolk) stay off the graphs.
    report.check(
        "nobody but the players is on the graphs",
        samples.iter().all(|s| s.army[2..].iter().all(|&a| a == 0)),
    );

    let battles = chronicle.biggest_battles();
    report.metric("battles", battles.len());
    for b in battles.iter().take(3) {
        report.metric(
            format!("battle at {}", super::clock(Some(b.first))),
            format!(
                "{} killed ({} / {}), {} regiments, {:.0} tiles across, {} s",
                b.killed(),
                b.lost[0],
                b.lost[1],
                b.regiments.len(),
                2.0 * b.reach,
                (b.last - b.first) / TICKS_PER_SECOND
            ),
        );
    }
    report.check("the Generals fought a battle", !battles.is_empty());
    report.check(
        "the biggest battle cost both sides soldiers and names regiments of both",
        battles.first().is_some_and(|b| {
            b.lost[0] > 0
                && b.lost[1] > 0
                && b.killed() >= MIN_LOST
                && b.watch_from() < b.first
                && b.regiments.len() >= 2
        }),
    );
    report.check(
        "battles are listed biggest first",
        battles.windows(2).all(|w| w[0].killed() >= w[1].killed()),
    );
    let deadliest = chronicle.deadliest();
    if let Some(d) = deadliest {
        report.metric(
            "deadliest regiment",
            format!("player {}'s unit {}, {} kills", d.owner, d.unit, d.kills),
        );
    }
    report.check(
        "a deadliest regiment with kills",
        deadliest.is_some_and(|d| d.kills > 0 && d.owner < 2),
    );
    // Every soldier killed in the kept battles was someone's kill or a
    // tower's; the regiments' kills never add up to more than all deaths.
    let kills: u32 = chronicle.deeds().iter().map(|d| d.kills).sum();
    let deaths: u32 = battles.iter().map(|b| b.killed()).sum();
    report.metric(
        "kills credited, deaths in battles",
        format!("{kills} / {deaths}"),
    );
    report.check("watching a tick costs under 0.2 ms", per_tick < 200.0);
}
