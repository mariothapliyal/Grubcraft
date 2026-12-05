//! Computer Generals play Sieges to their verdict on every story map
//! (docs/48 stage 5, "Done means"), logging how each one goes.

use gc_ai::Difficulty;
use gc_data::Faction::{self, Brood, CarrionConcord, Choir, EmberClans};
use gc_sim::{PlayerId, TICKS_PER_SECOND, World};
use gc_ui::lobby::{FIRST_STORY_MAP, SIEGE_STORY_MAPS};

use super::{Report, Scenario};
use crate::headless::Real;
use crate::siege_plan;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-survey",
    about: "Generals play every story map to its verdict (slow; by hand only)",
    budget_ms: 3_600_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;

fn log(world: &World, attackers: &[PlayerId], real: &Real) {
    let hs: Vec<String> = world
        .holdings()
        .iter()
        .map(|h| {
            let who = match h.holder {
                Some(p) if attackers.contains(&p) => "A",
                Some(_) => "D",
                None => "-",
            };
            let taking = h.taking.map_or(String::new(), |(p, s)| format!("<{p}:{s}"));
            let kind = match h.kind {
                gc_sim::siege::HoldingKind::Ground => "g",
                gc_sim::siege::HoldingKind::Beacon => "b",
                gc_sim::siege::HoldingKind::Hut { .. } => "h",
                gc_sim::siege::HoldingKind::Dam { .. } => "d",
            };
            format!(
                "{}{}{kind}{who}{taking}",
                h.act,
                if h.last { "*" } else { "" }
            )
        })
        .collect();
    let piece = |unit: u16| {
        (real.data.conquest_units.get(usize::from(unit)))
            .map_or(0, gc_data::ConquestUnitRecord::piece)
    };
    let mut line = format!(
        "  t={:>4}s holdings [{}]",
        world.battle_ticks() / SECOND,
        hs.join(" ")
    );
    for side in [true, false] {
        let regs: Vec<_> = world
            .regiments
            .iter()
            .filter(|r| attackers.contains(&r.owner) == side && r.models > 0)
            .collect();
        let fighters: Vec<_> = regs
            .iter()
            .filter(|r| !world.is_worker(r.handle) && piece(r.unit) == 0)
            .collect();
        let engines = regs.iter().filter(|r| piece(r.unit) != 0).count();
        let working = regs
            .iter()
            .filter(|r| piece(r.unit) != 0 && world.siege_target(r.handle).is_some())
            .count();
        let (mut cx, mut cy) = (0.0, 0.0);
        for r in &fighters {
            cx += crate::fx_to_f32(r.position.x);
            cy += crate::fx_to_f32(r.position.y);
        }
        let n = fighters.len().max(1) as f32;
        let supply: u32 = (0..8u8)
            .filter(|&p| attackers.contains(&p) == side)
            .filter_map(|p| world.bank(p))
            .map(|b| b.supply_used)
            .sum();
        line += &format!(
            " | {} fighters {} at ({:.0},{:.0}) sup {} eng {}/{}",
            if side { "A" } else { "D" },
            fighters.len(),
            cx / n,
            cy / n,
            supply,
            working,
            engines
        );
    }
    let works = world.structures().map_or(String::new(), |st| {
        let table = st.buildings();
        let mut out = Vec::new();
        let mut walls = 0;
        let camps = (st.iter())
            .filter(|v| attackers.contains(&v.owner))
            .filter(|v| table[usize::from(v.building)].role == gc_sim::structures::Role::Main)
            .count();
        out.push(format!("A halls {camps}"));
        for v in st.iter().filter(|v| !attackers.contains(&v.owner)) {
            let b = &table[usize::from(v.building)];
            let kind = if b.flags & gc_sim::structures::GATE != 0 {
                'G'
            } else if b.flags & gc_sim::structures::LINE != 0 {
                walls += 1;
                continue;
            } else if b.role == gc_sim::structures::Role::Defence {
                'T'
            } else {
                continue;
            };
            out.push(format!(
                "{kind}({},{}){}%",
                crate::fx_to_f32(v.centre().x) as i32,
                crate::fx_to_f32(v.centre().y) as i32,
                u64::from(v.hp) * 100 / u64::from(v.max_hp.max(1))
            ));
        }
        format!("walls {walls} {}", out.join(" "))
    });
    line += &format!(" | {works}");
    eprintln!("{line}");
}

fn game(real: &Real, report: &mut Report, k: usize, factions: &[Faction], attackers: usize) {
    let (game, mut world, roles) =
        siege_plan::headless(real, FIRST_STORY_MAP + k, factions, attackers, 11);
    let mut minds = game.minds();
    for i in 0..factions.len() {
        minds.add(game.mind(i, Difficulty::General, 0, None));
    }
    let name = SIEGE_STORY_MAPS[k];
    eprintln!(
        "== {name} {attackers}v{} {:?}",
        factions.len() - attackers,
        factions
    );
    let end = |w: &World| w.siege_view().and_then(|s| s.clock_end).unwrap_or(0);
    let mut cmds = Vec::new();
    let journal = std::env::var_os("SURVEY_JOURNAL").is_some();
    let mut seen = vec![0u32; factions.len()];
    while world.verdict().is_none() && world.battle_ticks() <= end(&world) + SECOND {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        if journal {
            for (p, last) in seen.iter_mut().enumerate() {
                let Some(m) = minds.get(p as PlayerId) else {
                    continue;
                };
                for e in m.journal().entries().filter(|e| e.tick > *last) {
                    eprintln!("    J{p} {:>4}s {}", e.tick / SECOND, e.text);
                }
                if let Some(e) = m.journal().latest() {
                    *last = (*last).max(e.tick);
                }
            }
        }
        if world.battle_ticks().is_multiple_of(90 * SECOND) {
            log(&world, &roles.attackers, real);
        }
    }
    log(&world, &roles.attackers, real);
    let v = world.verdict();
    let won = v.is_some_and(|v| roles.attackers.contains(&v.holder));
    eprintln!(
        "  verdict {:?} after {} s, attackers won {won}",
        v.map(|v| v.by),
        world.battle_ticks() / SECOND
    );
    report.metric(
        format!("{name} {attackers}v{}", factions.len() - attackers),
        format!(
            "{:?} {} s attackers {won}",
            v.map(|v| v.by),
            world.battle_ticks() / SECOND
        ),
    );
}

fn run(real: &Real, report: &mut Report) {
    // Half an hour and more: never in the suite CI runs, only by name.
    if std::env::var("STRESS").ok().as_deref() != Some(SCENARIO.name) {
        report.metric("skipped", "run it by hand: STRESS=siege-survey");
        return;
    }
    let only: Option<usize> = std::env::var("SURVEY_MAP")
        .ok()
        .and_then(|s| s.parse().ok());
    for k in 0..SIEGE_STORY_MAPS.len() {
        if only.is_some_and(|o| o != k) {
            continue;
        }
        game(real, report, k, &[EmberClans, CarrionConcord], 1);
        if std::env::var_os("SURVEY_DUELS").is_none() {
            game(
                real,
                report,
                k,
                &[Choir, Brood, EmberClans, CarrionConcord],
                2,
            );
        }
    }
}
