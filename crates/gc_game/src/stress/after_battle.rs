//! After the battle in real use (docs/47-the-reach-lives.md, stage 5): two
//! General computer players play a Medium Conquest match at Swift tempo
//! with Titan Events on (`restage_golden::source`), and
//!
//! - the chronicle watching it finds what the post-game screen shows:
//!   income, army value and supply for both sides every ten seconds, the
//!   battles they fought (with both sides' losses and the regiments in
//!   each) and the deadliest regiment; watching the recording finds the
//!   same, at a small cost a tick;
//! - its biggest battle between the players is restaged from the recording: every regiment of
//!   the players' that fought or stood by is set down as it stood when
//!   Watch opens the battle (soldiers, frontage, rank, a hero's level and
//!   items), and two Generals fight it, the same again from its orders.

use std::time::{Duration, Instant};

use gc_match::chronicle::{Chronicle, MIN_LOST, SAMPLE_SECS};
use gc_match::restage;
use gc_sim::{TICKS_PER_SECOND, World};

use super::{Report, Scenario};
use crate::headless::Real;
use crate::restage_golden::{self, FACTIONS, RESTAGED_MINUTES, between_players};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "after-battle",
    about: "the post-game screen's graphs, battles and deadliest regiment from two Generals' Conquest match, and its biggest battle restaged",
    budget_ms: 30_000,
    run,
};

fn run(real: &Real, report: &mut Report) {
    let (mut watching, mut worst) = (Duration::ZERO, Duration::ZERO);
    let (source, chronicle) = restage_golden::source(real, |tick| report.tick_with(&mut *tick));
    // What watching costs: the chronicle again over the recording.
    let mut again = Chronicle::new(FACTIONS.len());
    let mut world = source.new_world();
    while world.tick_count() < source.ticks {
        let now = world.tick_count();
        world.tick(source.commands_at(now));
        let began = Instant::now();
        again.observe(&world);
        let took = began.elapsed();
        watching += took;
        worst = worst.max(took);
    }
    report.check(
        "the chronicle of the recording is the chronicle of the match",
        again.samples == chronicle.samples
            && again.biggest_battles() == chronicle.biggest_battles(),
    );
    let ticks = source.ticks;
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
        "the biggest battle between the players names regiments of both",
        between_players(&battles).is_some_and(|b| {
            b.killed() >= MIN_LOST && b.watch_from() < b.first && b.regiments.len() >= 2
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

    restaged(report, &source, &chronicle);
    scroll(real, report, &source, &world, &chronicle);
}

/// The biggest battle set out again from the recording: every regiment as
/// it stood when Watch opens the battle, then fought by computer players.
fn restaged(report: &mut Report, source: &gc_replay::Replay, chronicle: &Chronicle) {
    let Some(battle) = between_players(&chronicle.biggest_battles()).cloned() else {
        report.check("a battle to restage", false);
        return;
    };
    let (at, mut world, orders) = restage_golden::restaged(source, &battle);
    report.metric("restaged from", super::clock(Some(at)));
    let then = source.verify_on(source.new_world(), at, |_| true);
    let then = then
        .expect("it plays out as recorded")
        .expect("not stopped");
    let sides = restage::sides(&orders);
    report.metric("regiments copied", orders.len());
    report.check("both sides' regiments are copied", sides == [0, 1]);
    report.check(
        "no worker or world party is copied",
        orders.iter().all(|o| o.player < 2),
    );
    let stats = report.tick(&mut world, &orders);
    report.check("every copy is set down", stats.commands_rejected == 0);
    // Each regiment stands as it stood: the same unit, soldiers, frontage
    // and rank at the same spot; each hero at its level with its items.
    let key = |r: &gc_sim::RegimentView| -> Kept {
        let at = (r.position.x.raw(), r.position.y.raw());
        ((r.owner, r.unit, r.models, r.files, r.rank), at)
    };
    let mut copied: Vec<_> = world.regiments.iter().map(|r| key(&r)).collect();
    let stood: Vec<_> = (then.regiments.iter())
        .filter(|r| {
            orders.iter().any(|o| {
                matches!(o.command, gc_sim::Command::SpawnCopy { position, unit, .. }
                    if position == r.position && unit == r.unit && o.player == r.owner)
            })
        })
        .map(|r| key(&r))
        .collect();
    // Set down where it stood; a tick of jostling may shift a regiment
    // standing on another's toes a little, and one set down in a melee
    // may lose a few soldiers in it (a sixth at most: one lost 3 of its 24).
    let half = gc_fixed::Fx::ONE.raw() / 2;
    let alike = |a: &Kept, b: &Kept| {
        let (now, then) = (a.0.2, b.0.2);
        (a.0.0, a.0.1, a.0.3, a.0.4) == (b.0.0, b.0.1, b.0.3, b.0.4)
            && (then - then / 6..=then).contains(&now)
            && (a.1.0 - b.1.0).abs() <= half
            && (a.1.1 - b.1.1).abs() <= half
    };
    let as_it_stood = copied.len() == stood.len()
        && (stood.iter()).all(|b| {
            let found = copied.iter().position(|a| alike(a, b));
            found.map(|k| copied.swap_remove(k)).is_some()
        });
    report.check(
        "each regiment stands as it stood, soldiers, frontage and rank",
        as_it_stood,
    );
    let heroes = |w: &World| {
        let mut h: Vec<_> = w
            .heroes()
            .filter(|h| h.regiment.is_some())
            .map(|h| (h.owner, h.unit, h.level, h.items))
            .collect();
        h.sort();
        h
    };
    let copied_heroes = heroes(&world);
    let stood_heroes: Vec<_> = (heroes(&then).into_iter())
        .filter(|h| copied_heroes.iter().any(|c| (c.0, c.1) == (h.0, h.1)))
        .collect();
    report.metric("heroes copied", copied_heroes.len());
    report.check(
        "each hero comes at its level with its items",
        copied_heroes == stood_heroes,
    );
    // Fought by two Generals: both sides are hurt, and it plays back. (Hit
    // points at their lowest, not only soldiers at the end: a side of a few
    // big ones may lose none, and heal once it has won.)
    let mut minds = restage_golden::minds(source, &sides);
    let before: Vec<u32> = (0..2).map(|p| soldiers(&world, p)).collect();
    let health_before: Vec<u32> = (0..2).map(|p| health(&world, p)).collect();
    let mut lowest = health_before.clone();
    let mut cmds = Vec::new();
    let end = world.tick_count() + RESTAGED_MINUTES * 60 * TICKS_PER_SECOND;
    let mut replay_world = restage::new_world(source).expect("a Conquest match");
    replay_world.tick(&orders);
    while world.tick_count() < end {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        replay_world.tick(&cmds);
        for (p, low) in (0..).zip(&mut lowest) {
            *low = health(&world, p).min(*low);
        }
    }
    let after: Vec<u32> = (0..2).map(|p| soldiers(&world, p)).collect();
    report.metric(
        "soldiers in the restaged battle, before and after",
        format!(
            "{} v {} -> {} v {}",
            before[0], before[1], after[0], after[1]
        ),
    );
    report.metric(
        "their hit points, before and at their lowest",
        format!(
            "{} v {} -> {} v {}",
            health_before[0], health_before[1], lowest[0], lowest[1]
        ),
    );
    report.check(
        "the restaged battle is fought: both sides are hurt and soldiers fall",
        (0..2).all(|p| lowest[p] < health_before[p]) && (0..2).any(|p| after[p] < before[p]),
    );
    report.check(
        "the restaged battle plays the same again from its orders",
        replay_world.state_hash() == world.state_hash(),
    );
}

/// A regiment's owner, unit, soldiers, frontage and rank, and where it
/// stands.
type Kept = ((u8, u16, u16, u16, u8), (i32, i32));

fn soldiers(world: &World, p: gc_sim::PlayerId) -> u32 {
    (world.regiments.iter())
        .filter(|r| r.owner == p)
        .map(|r| u32::from(r.models))
        .sum()
}

/// The hit points all of player `p`'s regiments have left.
fn health(world: &World, p: gc_sim::PlayerId) -> u32 {
    (world.regiments.iter())
        .filter(|r| r.owner == p)
        .filter_map(|r| world.health_of(r.handle))
        .map(|(left, _)| left)
        .sum()
}

/// The war scroll of the match (docs/54-war-scroll.md): its tale, the
/// moments it would photograph, and the sheet painted and saved, with a
/// stand-in for the photographs.
fn scroll(
    real: &Real,
    report: &mut Report,
    source: &gc_replay::Replay,
    world: &gc_sim::World,
    chronicle: &Chronicle,
) {
    let map = gc_map::Map::from_ground(source.map_tiles, &source.setup().ground);
    let units: Vec<String> = (crate::conquest::unit_records(&real.data))
        .map(|u| u.name().to_string())
        .collect();
    let began = Instant::now();
    let (tale, shots) = crate::tale::tell(&crate::tale::Source {
        chronicle,
        world,
        map: &map,
        parties: &crate::replays::parties(&source.header),
        units: &units,
        buildings: &real.table,
        won: None,
        me: None,
        portraits: None,
        pictured: true,
    });
    report.metric(
        "telling the war scroll's tale",
        format!("{:.0} ms", began.elapsed().as_secs_f64() * 1e3),
    );
    report.check(
        "the scroll tells of a battle, and each has its moment",
        !tale.battles.is_empty() && shots.len() == tale.battles.len() + 1,
    );
    report.check(
        "every moment is in the match and on the map",
        shots.iter().all(|s| {
            let on = |v: f32| (0.0..map.tiles as f32).contains(&v);
            s.tick <= source.ticks && on(s.at.x) && on(s.at.y)
        }),
    );
    // By their first blow: of two fought at once, the first to begin may be
    // the last to reach its worst, the moment that is pictured.
    let battles = chronicle.biggest_battles();
    let began_at: Vec<u32> = (shots.iter())
        .filter_map(|s| {
            (battles.iter())
                .find(|b| b.fury.tick == s.tick && b.fury.at == s.at)
                .map(|b| b.first)
        })
        .collect();
    report.check(
        "battles are told in the order they were fought",
        began_at.len() + 1 == shots.len() && began_at.is_sorted(),
    );
    let began = Instant::now();
    let mut sheet = gc_scroll::Scroll::new(&tale);
    let written = began.elapsed();
    let photo = gc_scroll::Photo {
        width: 320,
        height: 180,
        rgba: (0..320 * 180u32)
            .flat_map(|k| [(k % 251) as u8, (k % 113) as u8, (k % 71) as u8, 255])
            .collect(),
        ..Default::default()
    };
    for k in 0..sheet.scenes.len() {
        sheet.scene(k, &photo);
    }
    let file = sheet.file();
    report.metric(
        "the scroll written, then painted and saved",
        format!(
            "{} rows in {} ms, {} ms",
            sheet.canvas.height,
            written.as_millis(),
            (began.elapsed() - written).as_millis()
        ),
    );
    report.check("a place for every scene", sheet.scenes.len() == shots.len());
    report.check(
        "the picture is a JPEG",
        file.is_some_and(|f| f.starts_with(&[0xFF, 0xD8]) && f.ends_with(&[0xFF, 0xD9])),
    );
}
