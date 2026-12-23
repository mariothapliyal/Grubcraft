//! A General's army of 8 regiments faces a weak enemy over a river with
//! one ford, and a squall sends a flood down the river while it waits to
//! cross (docs/39-water-engine.md, section 5, stage 5). It must not be in
//! the ford when the crest gets there: it waits for the crest to pass and
//! crosses on the falling water, and nobody is swept away. Then two
//! regiments are put down in the ford with the crest [`CAUGHT_SECS`] off:
//! they leave it before it shuts.

use gc_ai::{Difficulty, Mind, MindConfig, Minds};
use gc_sim::rivers::Band;
use gc_sim::{RegimentHandle, TICKS_PER_SECOND};

use super::arena::{
    Arena, CATASTROPHIC_SEED, EAST, Real, SOUTH, WEST, centre, grid, spawn, squall,
};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "crest-crossing",
    about: "a General's army waits for a flood's crest to pass a ford, then crosses on the falling water; regiments in the ford get out of its way",
    budget_ms: 3_000,
    run,
};

const TILES: u32 = 96;
const SECOND: u32 = TICKS_PER_SECOND;
/// The river's columns, running south, and the ford across it, in front
/// of the armies.
const RIVER: core::ops::Range<i32> = 46..50;
const FORD: core::ops::Range<i32> = 44..52;
/// Regiments of the General's army (spears and swords: nobody shoots
/// over the water), and of the enemy's, which stands well back from it.
const ARMY: usize = 8;
const ENEMY: usize = 3;
const LIMIT_SECONDS: u32 = 240;
/// How soon after the ford opens again its first regiment must be over.
const OVER_WITHIN: u32 = 20;
/// The share of the army that must be over the river by the end.
const OVER_PERCENT: usize = 75;
/// How far off the crest is when two regiments are put down in the ford.
const CAUGHT_SECS: u32 = 10;

fn run(real: &Real, report: &mut Report) {
    waits(real, report);
    caught(real, report);
}

/// The river and its ford under the squall.
fn river() -> Arena {
    let mut arena = Arena::new(TILES);
    arena.river(RIVER, 0..TILES as i32);
    arena.shelving_ford(RIVER, FORD, 3);
    arena.flowing(SOUTH);
    arena
}

fn general() -> Mind {
    Mind::new(MindConfig {
        party: 0,
        difficulty: Difficulty::General,
        personality: 0,
        seed: 7,
    })
}

/// Two regiments stand in the ford as a told flood comes down on it, with
/// nobody to fight in sight.
fn caught(real: &Real, report: &mut Report) {
    let arena = river();
    let mut world = arena.world_under(real, CATASTROPHIC_SEED, 0, squall());
    let coming = |world: &gc_sim::World| {
        (gc_ai::river::crests(world).iter()).any(|c| c.cuts(world.tick_count(), CAUGHT_SECS))
    };
    while !coming(&world) && world.tick_count() < LIMIT_SECONDS * SECOND {
        report.tick(&mut world, &[]);
    }
    let unit = real.ember_line()[0];
    let mid = (RIVER.start + RIVER.end) / 2;
    let ours = [centre(mid, FORD.start + 2), centre(mid, FORD.end - 2)].map(|at| (unit, at));
    let army = spawn(&mut world, 0, &ours, EAST);
    spawn(&mut world, 1, &[(unit, centre(84, 42))], WEST);
    let mut minds = Minds::new(arena.ai_terrain());
    minds.add(general());
    let (mut shut, mut swept) = (false, 0);
    let mut cmds = Vec::new();
    for _ in 0..2 * CAUGHT_SECS * SECOND {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        shut |= world.flood().rivers().shut();
        swept = swept.max(army.iter().filter(|&&h| world.swept(h)).count());
    }
    report.metric(
        "regiments put in the ford / swept away",
        format!("{} / {swept}", army.len()),
    );
    report.check("the flood shuts the ford they were put in", shut);
    report.check("they leave the ford before it shuts", swept == 0);
}

fn waits(real: &Real, report: &mut Report) {
    let arena = river();
    let mut world = arena.world_under(real, CATASTROPHIC_SEED, 0, squall());

    let units = real.ember_line();
    let ours: Vec<_> = (0..ARMY)
        .map(|i| (units[i % 2], grid((22, 40), 4, (6, 8), i)))
        .collect();
    let army = spawn(&mut world, 0, &ours, EAST);
    let theirs: Vec<_> = (0..ENEMY)
        .map(|i| (units[0], grid((84, 42), 1, (6, 8), i)))
        .collect();
    spawn(&mut world, 1, &theirs, WEST);

    let mut minds = Minds::new(arena.ai_terrain());
    minds.add(general());

    let mut band = None;
    let (mut shut_at, mut opened_at) = (None, None);
    let mut swept: Vec<RegimentHandle> = Vec::new();
    // Each regiment's first tick over the river.
    let mut over: Vec<(RegimentHandle, u32)> = Vec::new();
    let mut cmds = Vec::new();
    while world.tick_count() < LIMIT_SECONDS * SECOND {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        let t = world.tick_count();
        let rivers = world.flood().rivers();
        if let Some(f) = rivers.fronts().map(gc_sim::rivers::Front::band).max() {
            band = band.max(Some(f));
        }
        match (rivers.shut(), shut_at, opened_at) {
            (true, None, _) => shut_at = Some(t),
            (false, Some(_), None) => opened_at = Some(t),
            _ => {}
        }
        for &h in &army {
            if world.swept(h) && !swept.contains(&h) {
                swept.push(h);
            }
            let across = (world.regiments.iter())
                .find(|r| r.handle == h)
                .is_some_and(|r| r.position.x.floor_int() >= RIVER.end);
            if across && !over.iter().any(|o| o.0 == h) {
                over.push((h, t));
            }
        }
        if over.len() == army.len() {
            break;
        }
    }
    let journal: Vec<String> = (minds.get(0).unwrap().journal().entries())
        .map(|e| e.text.clone())
        .collect();
    let said = |what: &str| journal.iter().any(|t| t.contains(what));
    let waited = said("waiting for the crest") || said("waiting for the water to fall");
    // Those over before the ford shut, and those over after it opened.
    let before = (over.iter())
        .filter(|o| shut_at.is_none_or(|s| o.1 < s))
        .count();
    let first_after = (over.iter())
        .map(|o| o.1)
        .filter(|&t| opened_at.is_some_and(|o| t >= o))
        .min();

    report.metric("the flood's band", format!("{band:?}"));
    report.metric("the ford shut at", seconds(shut_at));
    report.metric("the ford opened again at", seconds(opened_at));
    report.metric("regiments over before it shut", before);
    report.metric(
        "the first over after it opened, seconds after",
        first_after
            .zip(opened_at)
            .map_or(0, |(f, o)| (f - o) / SECOND),
    );
    report.metric("regiments over in all", over.len());
    report.check(
        "a flood of Flood band or more comes down and shuts the ford",
        band.is_some_and(|b| b >= Band::Flood) && shut_at.is_some(),
    );
    report.check("the General sees the crest coming and waits for it", waited);
    report.check("none of the army is swept away", swept.is_empty());
    report.check(
        format!("it goes over within {OVER_WITHIN} s of the ford opening again"),
        first_after
            .zip(opened_at)
            .is_some_and(|(f, o)| f - o <= OVER_WITHIN * SECOND),
    );
    report.check(
        format!("at least {OVER_PERCENT}% of the army is over the river by the end"),
        over.len() * 100 >= army.len() * OVER_PERCENT,
    );
    if !waited || over.len() * 100 < army.len() * OVER_PERCENT {
        for line in &journal {
            report.metric("journal", line.clone());
        }
    }
}
