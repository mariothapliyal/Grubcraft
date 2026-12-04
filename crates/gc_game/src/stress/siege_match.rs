//! Computer players fight Sieges out (docs/48): a 1v1 played to its
//! verdict, an uneven 2v3 for ten minutes, and a full 3v3 for five held to
//! the simulation's heap budget. The attackers go for the
//! holdings act by act and the defenders take back what they lose, every
//! side spends its war chest, and supply stays inside the Siege's caps.

use gc_ai::Difficulty;
use gc_data::Faction::{self, Brood, CarrionConcord, Choir, EmberClans};
use gc_platform::tagged_alloc::{self, Tag};
use gc_sim::events::Event;
use gc_sim::siege::{SUPPLY_BASE, SUPPLY_MAX};
use gc_sim::{PlayerId, TICKS_PER_SECOND, Win, World};

use super::{Report, Scenario};
use crate::headless::Real;
use crate::siege_plan;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-match",
    about: "Generals fight a 1v1 Siege to its verdict, a 2v3 for ten minutes and a 3v3 for five",
    budget_ms: 90_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
/// How long the uneven Siege is played.
const SIDES_MINUTES: u32 = 10;
const FULL_MINUTES: u32 = 5;
/// The simulation's heap on a big map, as the Conquest soak holds it to
/// (its walking grid and fog grow with the map's area).
const SIM_HEAP_BUDGET: usize = 48 << 20;

/// What one Siege came to.
#[derive(Default)]
struct Played {
    taken_by_attackers: usize,
    retaken: usize,
    /// Every player's supply cap stayed inside the Siege's.
    capped: bool,
    /// The most supply the attackers and the defenders fielded at once.
    peak: [u32; 2],
    verdict: Option<gc_sim::Verdict>,
    seconds: u32,
    /// The simulation's heap at its peak, bytes (the map's set-up counted
    /// in, so it errs high).
    heap: usize,
}

fn play(
    real: &Real,
    report: &mut Report,
    choice: usize,
    factions: &[Faction],
    attackers: usize,
    ticks: Option<u32>,
) -> Played {
    let before = tagged_alloc::live_bytes(Tag::Sim);
    let (game, mut world, roles) = tagged_alloc::scope(Tag::Sim, || {
        siege_plan::headless(real, choice, factions, attackers, 11)
    });
    let mut minds = game.minds();
    for i in 0..factions.len() {
        minds.add(game.mind(i, Difficulty::General, 0, None));
    }
    let attacking = |p: PlayerId| roles.attackers.contains(&p);
    // The clock moves on when the attackers first take a holding that adds
    // time, so it is read again every tick.
    let end = |w: &World| w.siege_view().and_then(|s| s.clock_end).unwrap_or(0);
    let mut out = Played {
        capped: true,
        ..Played::default()
    };
    let mut cmds = Vec::new();
    while world.verdict().is_none()
        && world.battle_ticks() <= end(&world) + SECOND
        && ticks.is_none_or(|t| world.battle_ticks() < t)
    {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        tagged_alloc::scope(Tag::Sim, || report.tick(&mut world, &cmds));
        out.heap = out
            .heap
            .max(tagged_alloc::live_bytes(Tag::Sim).saturating_sub(before));
        for e in world.events() {
            if let Event::HoldingTaken { by, from, .. } = *e {
                if attacking(by) {
                    out.taken_by_attackers += 1;
                } else if from.is_some() {
                    out.retaken += 1;
                }
            }
        }
        if world.battle_ticks().is_multiple_of(SECOND) {
            let mut used = [0; 2];
            for p in 0..factions.len() as PlayerId {
                let Some(b) = world.bank(p) else { continue };
                out.capped &= (SUPPLY_BASE..=SUPPLY_MAX).contains(&b.supply_cap);
                used[usize::from(!attacking(p))] += b.supply_used;
            }
            for (peak, u) in out.peak.iter_mut().zip(used) {
                *peak = (*peak).max(u);
            }
        }
    }
    out.verdict = world.verdict();
    out.seconds = world.battle_ticks() / SECOND;
    out
}

fn run(real: &Real, report: &mut Report) {
    let duel = play(real, report, 0, &[EmberClans, CarrionConcord], 1, None);
    report.metric(
        "1v1: verdict",
        format!("{:?} after {} s", duel.verdict.map(|v| v.by), duel.seconds),
    );
    report.metric(
        "1v1: holdings taken by the attackers",
        duel.taken_by_attackers,
    );
    report.metric("1v1: holdings taken back by the defenders", duel.retaken);
    report.metric(
        "1v1: peak supply, attackers / defenders",
        format!("{} / {}", duel.peak[0], duel.peak[1]),
    );
    report.check(
        "the 1v1 Siege is decided by the clock at the latest",
        duel.verdict.is_some(),
    );
    report.check(
        "it is decided as a Siege is (the keep held, the clock, or a side wiped out)",
        duel.verdict
            .is_some_and(|v| matches!(v.by, Win::Keep | Win::Clock | Win::Annihilation)),
    );
    report.check("the 1v1 attackers take ground", duel.taken_by_attackers > 0);
    report.check(
        "supply stays inside the Siege's caps in the 1v1",
        duel.capped,
    );

    let sides = [Brood, Choir, EmberClans, CarrionConcord, Brood];
    let uneven = play(
        real,
        report,
        3,
        &sides,
        2,
        Some(SIDES_MINUTES * 60 * SECOND),
    );
    report.metric(
        "2v3: holdings taken by the attackers",
        uneven.taken_by_attackers,
    );
    report.metric("2v3: holdings taken back by the defenders", uneven.retaken);
    report.metric(
        "2v3: peak supply, attackers / defenders",
        format!("{} / {}", uneven.peak[0], uneven.peak[1]),
    );
    report.check(
        "the 2v3 attackers take ground",
        uneven.taken_by_attackers > 0,
    );
    report.check(
        "supply stays inside the Siege's caps in the 2v3",
        uneven.capped,
    );
    report.check(
        "both sides of the 2v3 field armies",
        uneven.peak.iter().all(|&p| p > 0),
    );

    let sides = [
        Choir,
        CarrionConcord,
        Brood,
        EmberClans,
        Brood,
        CarrionConcord,
    ];
    let full = play(real, report, 4, &sides, 3, Some(FULL_MINUTES * 60 * SECOND));
    let mb = |b: usize| format!("{:.1} MB", b as f64 / f64::from(1 << 20));
    report.metric(
        "3v3: holdings taken by the attackers",
        full.taken_by_attackers,
    );
    report.metric(
        "3v3: peak supply, attackers / defenders",
        format!("{} / {}", full.peak[0], full.peak[1]),
    );
    report.metric(
        "sim heap at its peak: 1v1 / 2v3 / 3v3",
        format!(
            "{} / {} / {}",
            mb(duel.heap),
            mb(uneven.heap),
            mb(full.heap)
        ),
    );
    report.check(
        "supply stays inside the Siege's caps in the 3v3",
        full.capped,
    );
    report.check(
        format!("the 3v3's simulation heap within {}", mb(SIM_HEAP_BUDGET)),
        full.heap <= SIM_HEAP_BUDGET,
    );
}
