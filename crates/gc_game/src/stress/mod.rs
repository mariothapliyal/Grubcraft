//! The stress-scenario suite (docs/40-real-play-checks.md): armies of the
//! real game data played through the hard places of real play, a gate, a
//! bridge under fire, a retreat through woods, a computer player attacking
//! walls, with no window. Each scenario says what must hold (its checks)
//! and what it measured (its metrics); the runner times every tick and the
//! whole scenario. A failed check, or a scenario over its time budget,
//! fails the suite, and CI runs it on every pull request.
//!
//! ```text
//! cargo test --release -p gc_game stress_suite -- --ignored --nocapture
//! STRESS=gate cargo test --release -p gc_game stress_suite -- --ignored --nocapture
//! ```
//!
//! Adding a scenario: write a file beside this one with a `pub(super)
//! const SCENARIO: Scenario` and its `run` function, and list it in
//! [`SCENARIOS`]. Build the world with [`arena::Arena`] (a flat map you
//! paint rivers, woods and thicket on) or any map of gc_map, tick it only
//! through [`Report::tick`] so the time is measured (the setting-up
//! helpers `spawn` and `put_up` tick untimed), and end with
//! [`Report::check`] for each thing that must hold. Checks should be on
//! what the simulation decides (ticks, positions, losses), which are the
//! same on every machine; time is held only to the generous budget.

mod abilities;
mod advance_in_line;
mod after_battle;
mod ai_home;
mod ai_ring;
mod ally_calls;
pub(crate) mod arena;
mod big_army;
mod bridge;
mod bridge_flood;
mod bridge_flood_armies;
mod bridge_march;
mod brigade;
pub(crate) mod camps;
mod charges;
mod column_of_march;
mod company_turns;
mod crest_crossing;
mod crossing;
mod dam_burst;
mod dam_walkway;
mod draw_the_road;
mod dropped;
mod evolve_tithe;
mod forest;
mod forest_pass;
mod frontier;
mod gate;
mod gated_towns;
pub(crate) mod hamlets;
mod heroes;
mod high_water;
mod launch_maps;
mod low_water;
mod make_way;
mod mercenaries;
mod moat;
mod mountain;
mod new_orders;
mod orders;
mod possessed;
mod prisoners;
mod rally;
mod reinforce;
mod research;
mod river_match;
mod river_raid;
mod siege_beats;
mod siege_breach;
mod siege_fortress;
mod siege_match;
mod siege_ramp;
mod siege_sally;
mod siege_story;
mod siege_streets;
mod siege_survey;
mod siege_tower;
mod siege_weapons;
mod signatures;
mod titan;
mod town;
mod wall_line;
mod wall_lost;
mod walls;

use std::fmt::Write as _;
use std::time::Instant;

use gc_sim::{PlayerCommand, TickStats, World};

use arena::Real;

/// One scenario of the suite.
pub(crate) struct Scenario {
    /// Short name, for `STRESS=name` and the report.
    pub name: &'static str,
    /// One line on what it plays.
    pub about: &'static str,
    /// The longest the whole scenario may take, in milliseconds of wall
    /// time on a CI runner. Generous: it catches a slowdown of several
    /// times, not noise.
    pub budget_ms: u64,
    /// Plays it on the game data, loaded once for the whole suite.
    pub run: fn(&Real, &mut Report),
}

/// Every scenario, in the order they run.
const SCENARIOS: &[Scenario] = &[
    gate::SCENARIO,
    bridge::SCENARIO,
    crest_crossing::SCENARIO,
    orders::SCENARIO,
    forest::SCENARIO,
    walls::SCENARIO,
    forest_pass::SCENARIO,
    crossing::SCENARIO,
    town::SCENARIO,
    big_army::GATE,
    big_army::BRIDGE,
    mountain::SCENARIO,
    bridge_march::SCENARIO,
    bridge_flood::SCENARIO,
    bridge_flood_armies::SCENARIO,
    dam_walkway::SCENARIO,
    dam_burst::SCENARIO,
    low_water::SCENARIO,
    moat::SCENARIO,
    wall_line::SCENARIO,
    wall_lost::SCENARIO,
    ai_ring::SCENARIO,
    ai_home::SCENARIO,
    ally_calls::SCENARIO,
    rally::SCENARIO,
    gated_towns::SCENARIO,
    new_orders::SCENARIO,
    reinforce::SCENARIO,
    river_match::SCENARIO,
    river_raid::SCENARIO,
    brigade::FORD,
    brigade::CORNER,
    brigade::GATE,
    brigade::COLUMN_GATE,
    brigade::BIG_GATE,
    make_way::SCENARIO,
    advance_in_line::SCENARIO,
    draw_the_road::SCENARIO,
    column_of_march::SCENARIO,
    evolve_tithe::SCENARIO,
    charges::SCENARIO,
    heroes::SCENARIO,
    possessed::SCENARIO,
    abilities::SCENARIO,
    signatures::SCENARIO,
    research::SCENARIO,
    dropped::SCENARIO,
    high_water::SCENARIO,
    prisoners::SCENARIO,
    camps::SCENARIO,
    hamlets::SCENARIO,
    mercenaries::SCENARIO,
    frontier::SCENARIO,
    company_turns::SCENARIO,
    titan::SCENARIO,
    after_battle::SCENARIO,
    launch_maps::SCENARIO,
    siege_beats::SCENARIO,
    siege_fortress::SCENARIO,
    siege_match::SCENARIO,
    siege_story::SCENARIO,
    siege_streets::SCENARIO,
    siege_survey::SCENARIO,
    siege_sally::SCENARIO,
    siege_breach::SCENARIO,
    siege_ramp::SCENARIO,
    siege_tower::SCENARIO,
    siege_weapons::SCENARIO,
];

/// What one scenario found: its checks, its metrics and its tick times.
#[derive(Default)]
pub(crate) struct Report {
    checks: Vec<(String, bool)>,
    metrics: Vec<(String, String)>,
    /// Each tick's time, in milliseconds.
    times: Vec<f64>,
}

impl Report {
    /// Tick `world` with `commands`, timing it.
    pub fn tick(&mut self, world: &mut World, commands: &[PlayerCommand]) -> TickStats {
        let stats = self.tick_with(|| world.tick(commands));
        trace(world); // TEMP
        stats
    }

    /// Tick a world through `tick` (a recorder's, say), timing it.
    pub fn tick_with(&mut self, tick: impl FnOnce() -> TickStats) -> TickStats {
        let began = Instant::now();
        let stats = tick();
        self.times.push(began.elapsed().as_secs_f64() * 1000.0);
        stats
    }

    /// Something that must hold.
    pub fn check(&mut self, what: impl Into<String>, ok: bool) {
        self.checks.push((what.into(), ok));
    }

    /// Something measured, for the report.
    pub fn metric(&mut self, what: impl Into<String>, value: impl std::fmt::Display) {
        self.metrics.push((what.into(), value.to_string()));
    }
}

/// Game time `t` in ticks as seconds, or "never".
pub(crate) fn seconds(t: Option<u32>) -> String {
    t.map_or("never".into(), |t| {
        format!("{:.1} s", t as f32 / gc_sim::TICKS_PER_SECOND as f32)
    })
}

/// Run `scenario`, print what it found and say whether it passed.
fn run(scenario: &Scenario, real: &Real, out: &mut String) -> bool {
    let mut report = Report::default();
    let began = Instant::now();
    // A scenario that panics fails, and the rest still run and report.
    let played = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        (scenario.run)(real, &mut report);
    }));
    if let Err(e) = played {
        let why = (e.downcast_ref::<String>().cloned())
            .or_else(|| e.downcast_ref::<&str>().map(ToString::to_string))
            .unwrap_or_default();
        report.check(format!("ran to the end (panicked: {why})"), false);
    }
    let wall_ms = began.elapsed().as_millis() as u64;
    let in_time = wall_ms <= scenario.budget_ms;
    let passed = in_time && report.checks.iter().all(|(_, ok)| *ok);
    let mut times = report.times.clone();
    times.sort_by(f64::total_cmp);
    let at = |q: f64| {
        let i = ((times.len().max(1) - 1) as f64 * q) as usize;
        times.get(i).copied().unwrap_or(0.0)
    };
    let _ = writeln!(
        out,
        "{} {}: {}\n  {} ticks, p50 {:.2} ms, p99 {:.2} ms, max {:.2} ms, total {} ms (budget {} ms{})",
        if passed { "PASS" } else { "FAIL" },
        scenario.name,
        scenario.about,
        report.times.len(),
        at(0.5),
        at(0.99),
        at(1.0),
        wall_ms,
        scenario.budget_ms,
        if in_time { "" } else { ", OVER" },
    );
    for (what, value) in &report.metrics {
        let _ = writeln!(out, "  {what}: {value}");
    }
    for (what, ok) in &report.checks {
        let _ = writeln!(out, "  [{}] {what}", if *ok { "ok" } else { "FAILED" });
    }
    passed
}

/// The whole suite, or the scenario `STRESS` names. Slow in a debug build,
/// so CI runs it in release.
#[test]
#[ignore = "slow in debug builds: CI runs it with --release"]
fn stress_suite() {
    gc_sim::NOPASS.store(
        std::env::var_os("GC_NOPASS").is_some(),
        std::sync::atomic::Ordering::Relaxed,
    ); // TEMP
    let only = std::env::var("STRESS").ok().filter(|s| !s.is_empty());
    let chosen: Vec<&Scenario> = SCENARIOS
        .iter()
        .filter(|s| only.as_deref().is_none_or(|o| o == s.name))
        .collect();
    assert!(
        !chosen.is_empty(),
        "no scenario named {only:?}; there are {:?}",
        SCENARIOS.iter().map(|s| s.name).collect::<Vec<_>>()
    );
    let real = Real::load();
    let mut out = String::new();
    let failed: Vec<&str> = chosen
        .iter()
        .filter(|s| !run(s, &real, &mut out))
        .map(|s| s.name)
        .collect();
    println!("{out}");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/stress");
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(dir.join("report.txt"), &out);
    }
    assert!(failed.is_empty(), "stress scenarios failed: {failed:?}");
}

#[test]
fn scenario_names_are_unique() {
    let mut names: Vec<&str> = SCENARIOS.iter().map(|s| s.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), SCENARIOS.len());
}

/// A tick as game time, `m:ss`; "never" for none.
fn clock(t: Option<u32>) -> String {
    t.map_or("never".into(), |t| {
        let s = t / gc_sim::TICKS_PER_SECOND;
        format!("{}:{:02}", s / 60, s % 60)
    })
}

/// TEMP
fn trace(world: &World) {
    use std::fmt::Write as _;
    use std::io::Write as _;
    let Ok(path) = std::env::var("TRACE") else {
        return;
    };
    let t = world.tick_count();
    if t % 10 != 0 {
        return;
    }
    let mut out = format!("t {t}\n");
    for v in world.regiments.iter() {
        let _ = write!(
            out,
            "r {} {} {:.2} {:.2} {:.0} {} {} {} {} {}",
            v.handle.index,
            v.owner,
            v.position.x.raw() as f32 / 65536.0,
            v.position.y.raw() as f32 / 65536.0,
            f32::from(v.facing.0) * 360.0 / 65536.0,
            v.files,
            v.models,
            v.disorder,
            u8::from(v.engaged),
            u8::from(v.moving)
        );
        for p in world.men_at(v.handle) {
            let (x, y) = (p.x.raw() as f32 / 65536.0, p.y.raw() as f32 / 65536.0);
            let _ = write!(out, " {x:.2},{y:.2}");
        }
        out.push('\n');
    }
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    f.write_all(out.as_bytes()).unwrap();
}
