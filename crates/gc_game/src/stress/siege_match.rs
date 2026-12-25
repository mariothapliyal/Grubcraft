//! Computer players fight Sieges out (docs/48): a 1v1 played to its
//! verdict and three more for fifteen minutes, so that every faction
//! attacks once and defends once, a 2v1 to its verdict, an uneven 2v3 and a
//! full 3v3 for ten, the last held to the simulation's heap budget. The attackers go for the
//! holdings act by act and the defenders take back what they lose, every
//! side spends its war chest, supply stays inside the Siege's caps, and the
//! attackers bring a siege train and work the walls with it. In every one
//! the defenders man their walls, and two to one the attackers get up on
//! them (docs/26, "Holding a wall, and losing it").
//!
//! Not every 1v1's attackers take ground, so no single one is held to it,
//! but half of the four are. Over every pair of factions and three seeds
//! (2026-12-23, fifteen minutes each) they took some in 24 of 36, and in 13
//! of those some of it from the defenders: the rest was the first act's open
//! ground, which nobody holds at the start. By attacker: Concord 9 of 9,
//! Ember 8, Brood 6 and Choir 1. The Choir's one is the pair and seed played
//! here, so this scenario does not show how badly it attacks. In ten minutes
//! the 2v3 and the 3v3 take the open ground only.

use std::collections::HashSet;

use gc_ai::Difficulty;
use gc_data::Faction::{self, Brood, CarrionConcord, Choir, EmberClans};
use gc_platform::tagged_alloc::{self, Tag};
use gc_sim::events::Event;
use gc_sim::siege::{SUPPLY_BASE, SUPPLY_MAX};
use gc_sim::{PlayerId, RegimentHandle, TICKS_PER_SECOND, Win, World};
use gc_ui::lobby::SiegeFortress;

use super::{Report, Scenario};
use crate::headless::Real;
use crate::siege_plan;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-match",
    about: "Generals fight a 1v1 Siege to its verdict, three more for fifteen minutes, a 2v1 to its verdict, and a 2v3 and a 3v3 for ten",
    budget_ms: 180_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
/// How long the Sieges after the first are played: one on one, and with
/// more sides. (A train's first blow lands four to ten minutes in, in 7 of
/// 8 3v3s.)
const DUEL_MINUTES: u32 = 15;
const SIDES_MINUTES: u32 = 10;
/// The simulation's heap on a big map, as the Conquest soak holds it to
/// (its walking grid and fog grow with the map's area).
const SIM_HEAP_BUDGET: usize = 48 << 20;

/// What one Siege came to.
#[derive(Default)]
pub(super) struct Played {
    pub(super) taken_by_attackers: usize,
    /// Of those, the ones the defenders held.
    from_defenders: usize,
    retaken: usize,
    /// Every player's supply cap stayed inside the Siege's.
    capped: bool,
    /// The most supply the attackers and the defenders fielded at once.
    peak: [u32; 2],
    pub(super) verdict: Option<gc_sim::Verdict>,
    pub(super) seconds: u32,
    /// The simulation's heap at its peak, bytes (the map's set-up counted
    /// in, so it errs high).
    heap: usize,
    /// The most siege kit pieces the attackers fielded at once (docs/48,
    /// "The siege kit"), blows their pieces struck on the defenders'
    /// fortifications, and whether a siege tower of theirs docked.
    pieces: usize,
    pub(super) engine_blows: usize,
    docked: bool,
    /// The attackers' regiments that got up on a wall, and the defenders'.
    up: [HashSet<RegimentHandle>; 2],
    /// The attackers' finished siege ramp tiles at the end, of the map's
    /// ramp sites' (docs/48, "The siege kit"; none on most maps).
    ramps: (usize, usize),
    /// Main buildings the attackers put up during the match: their
    /// forward camps (docs/48 stage 5b).
    pub(super) forward_halls: usize,
}

/// The attackers' finished main buildings.
fn attackers_halls(world: &World, attacking: impl Fn(PlayerId) -> bool) -> usize {
    world.structures().map_or(0, |s| {
        (s.iter())
            .filter(|v| attacking(v.owner) && v.finished())
            .filter(|v| {
                s.buildings()[usize::from(v.building)].role == gc_sim::structures::Role::Main
            })
            .count()
    })
}

pub(super) fn play(
    real: &Real,
    report: &mut Report,
    choice: usize,
    factions: &[Faction],
    attackers: usize,
    ticks: Option<u32>,
) -> Played {
    let castle = SiegeFortress::Castle;
    play_sized(real, report, (choice, castle), factions, attackers, ticks)
}

/// The seed every Siege here plays, unless a check needs more matches.
const SEED: u64 = 11;
/// How many 2v1s it plays at most to see an attacker up on the walls. In
/// about one match in two nobody gets up: of seeds 11 to 18, four had
/// somebody up with hills hiding armies and five without (2026-12-25), and
/// the attackers won all sixteen.
const CLIMB_MATCHES: u64 = 4;

/// [`play`] with a fortress of `fortress` (on a map without its own works).
pub(super) fn play_sized(
    real: &Real,
    report: &mut Report,
    (choice, fortress): (usize, SiegeFortress),
    factions: &[Faction],
    attackers: usize,
    ticks: Option<u32>,
) -> Played {
    let place = (choice, fortress);
    play_seeded(real, report, place, factions, attackers, ticks, SEED)
}

/// [`play_sized`] on the seed `seed`.
fn play_seeded(
    real: &Real,
    report: &mut Report,
    (choice, fortress): (usize, SiegeFortress),
    factions: &[Faction],
    attackers: usize,
    ticks: Option<u32>,
    seed: u64,
) -> Played {
    let before = tagged_alloc::live_bytes(Tag::Sim);
    let (game, mut world, roles) = tagged_alloc::scope(Tag::Sim, || {
        siege_plan::headless_sized(real, choice, factions, attackers, seed, fortress)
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
    let halls_at_start = attackers_halls(&world, attacking);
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
        let piece = |unit: u16| {
            (real.data.conquest_units.get(usize::from(unit)))
                .map_or(0, gc_data::ConquestUnitRecord::piece)
        };
        for e in world.events() {
            match *e {
                Event::HoldingTaken { by, from, .. } => {
                    if attacking(by) {
                        out.taken_by_attackers += 1;
                        out.from_defenders += usize::from(from.is_some_and(|f| !attacking(f)));
                    } else if from.is_some() {
                        out.retaken += 1;
                    }
                }
                Event::Struck { by, .. } => {
                    let engine = (world.regiments.get(by))
                        .is_some_and(|r| attacking(r.owner) && piece(r.unit) != 0);
                    out.engine_blows += usize::from(engine);
                }
                _ => {}
            }
        }
        if world.battle_ticks().is_multiple_of(SECOND) {
            let mut used = [0; 2];
            for p in 0..factions.len() as PlayerId {
                let Some(b) = world.bank(p) else { continue };
                let share = match world.siege_view() {
                    Some(v) if v.attacks(p) => v.attacker_percent,
                    _ => 100,
                };
                let caps = SUPPLY_BASE * share / 100..=SUPPLY_MAX * share / 100;
                out.capped &= caps.contains(&b.supply_cap);
                used[usize::from(!attacking(p))] += b.supply_used;
            }
            for (peak, u) in out.peak.iter_mut().zip(used) {
                *peak = (*peak).max(u);
            }
            for r in world.regiments.iter().filter(|r| world.on_wall(r.handle)) {
                out.up[usize::from(!attacking(r.owner))].insert(r.handle);
            }
            let pieces: Vec<_> = (world.regiments.iter())
                .filter(|r| attacking(r.owner) && piece(r.unit) != 0)
                .map(|r| r.handle)
                .collect();
            out.pieces = out.pieces.max(pieces.len());
            out.docked |= pieces
                .iter()
                .any(|&h| world.dock_of(h).is_some_and(|(_, docked)| docked));
        }
    }
    out.verdict = world.verdict();
    out.seconds = world.battle_ticks() / SECOND;
    let site_tiles = (world.ramp_sites().iter()).map(|r| r.tiles().len()).sum();
    let ramp_tiles = world.structures().map_or(0, |s| {
        (s.iter())
            .filter(|v| attacking(v.owner) && v.finished())
            .filter(|v| s.buildings()[usize::from(v.building)].is_ramp())
            .count()
    });
    out.ramps = (ramp_tiles, site_tiles);
    out.forward_halls = attackers_halls(&world, attacking).saturating_sub(halls_at_start);
    out
}

/// What the attackers of one Siege must have done, besides bringing a
/// siege train.
#[derive(Clone, Copy)]
pub(super) struct Must {
    /// Taken ground.
    pub(super) ground: bool,
    /// Worked the walls with the train.
    pub(super) works: bool,
}

impl Must {
    pub(super) const ALL: Must = Must {
        ground: true,
        works: true,
    };
}

/// What every match reports: the ground taken and given back, the armies
/// fielded, that supply kept inside the Siege's caps, and that the
/// attackers brought a siege train and did what they `must`.
pub(super) fn report_played(report: &mut Report, label: &str, p: &Played, must: Must) {
    let (attacked, retaken) = (p.taken_by_attackers, p.retaken);
    report.metric(
        format!("{label}: holdings taken by the attackers, of them from the defenders"),
        format!("{attacked} / {}", p.from_defenders),
    );
    report.metric(
        format!("{label}: holdings taken back by the defenders"),
        retaken,
    );
    let peak = format!("{} / {}", p.peak[0], p.peak[1]);
    report.metric(format!("{label}: peak supply, attackers / defenders"), peak);
    if must.ground {
        report.check(format!("the {label} attackers take ground"), attacked > 0);
    }
    report.metric(
        format!("{label}: siege kit pieces at most / their blows on the works / a tower docked"),
        format!("{} / {} / {}", p.pieces, p.engine_blows, p.docked),
    );
    report.metric(
        format!("{label}: regiments up on the walls, attackers' / defenders'"),
        format!("{} / {}", p.up[0].len(), p.up[1].len()),
    );
    report.check(
        format!("the {label} defenders man their walls"),
        !p.up[1].is_empty(),
    );
    report.check(
        format!("the {label} attackers bring a siege train"),
        p.pieces >= 2,
    );
    if p.ramps.1 > 0 {
        report.metric(
            format!("{label}: the attackers' ramp tiles built, of the sites'"),
            format!("{} of {}", p.ramps.0, p.ramps.1),
        );
    }
    if must.works {
        report.check(
            format!("the {label} attackers work the walls with their siege train"),
            p.engine_blows > 0,
        );
    }
    report.check(
        format!("supply stays inside the Siege's caps in the {label}"),
        p.capped,
    );
}

fn run(real: &Real, report: &mut Report) {
    let duel = play(real, report, 0, &[EmberClans, CarrionConcord], 1, None);
    let verdict = format!("{:?} after {} s", duel.verdict.map(|v| v.by), duel.seconds);
    report.metric("1v1: verdict", verdict);
    let any = Must {
        ground: false,
        ..Must::ALL
    };
    report_played(report, "1v1", &duel, any);
    report.check(
        "the 1v1 Siege is decided by the clock at the latest",
        duel.verdict.is_some(),
    );
    report.check(
        "it is decided as a Siege is (the keep held, the clock, or a side wiped out)",
        duel.verdict
            .is_some_and(|v| matches!(v.by, Win::Keep | Win::Clock | Win::Annihilation)),
    );

    let mut took = usize::from(duel.taken_by_attackers > 0);
    let minutes = Some(DUEL_MINUTES * 60 * SECOND);
    let pairs = [[Brood, EmberClans], [Choir, Brood], [CarrionConcord, Choir]];
    for pair in pairs {
        let more = play(real, report, 0, &pair, 1, minutes);
        let label = format!("{} v {}", pair[0].name(), pair[1].name());
        report_played(report, &label, &more, any);
        took += usize::from(more.taken_by_attackers > 0);
    }
    report.metric("1v1s where the attackers took ground, of 4", took);
    report.check("the attackers take ground in half of the 1v1s", took >= 2);

    // Two to one, the attackers get to the walls in numbers.
    let sides = [CarrionConcord, CarrionConcord, EmberClans];
    let strong = play(real, report, 0, &sides, 2, None);
    report_played(report, "2v1", &strong, Must::ALL);
    let mut up = strong.up[0].len();
    let mut played = 1;
    while up == 0 && played < CLIMB_MATCHES {
        let castle = (0, SiegeFortress::Castle);
        let seed = SEED + played;
        up = play_seeded(real, report, castle, &sides, 2, None, seed).up[0].len();
        played += 1;
    }
    report.metric("2v1s played until an attacker was up on the walls", played);
    report.check(
        format!("the 2v1 attackers get up on the walls, in one of {CLIMB_MATCHES} matches"),
        up > 0,
    );

    let sides = [Brood, Choir, EmberClans, CarrionConcord, Brood];
    let minutes = Some(SIDES_MINUTES * 60 * SECOND);
    let uneven = play(real, report, 3, &sides, 2, minutes);
    report_played(report, "2v3", &uneven, Must::ALL);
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
    let full = play(real, report, 4, &sides, 3, minutes);
    report_played(report, "3v3", &full, Must::ALL);
    let mb = |b: usize| format!("{:.1} MB", b as f64 / f64::from(1 << 20));
    let heaps = format!(
        "{} / {} / {}",
        mb(duel.heap),
        mb(uneven.heap),
        mb(full.heap)
    );
    report.metric("sim heap at its peak: 1v1 / 2v3 / 3v3", heaps);
    report.check(
        format!("the 3v3's simulation heap within {}", mb(SIM_HEAP_BUDGET)),
        full.heap <= SIM_HEAP_BUDGET,
    );
}
