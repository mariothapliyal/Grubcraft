//! Computer players fight Sieges out (docs/48): a 1v1 played to its
//! verdict and three more for fifteen minutes, so that every faction
//! attacks once and defends once, a 2v1 to its verdict, an uneven 2v3 and a
//! full 3v3 for thirteen, the last held to the simulation's heap budget. The
//! attackers go for the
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
use gc_sim::siege::{EXTRA_SECS, SUPPLY_BASE, SUPPLY_MAX};
use gc_sim::structures::Role;
use gc_sim::{PlayerId, RegimentHandle, TICKS_PER_SECOND, Win, World};
use gc_ui::lobby::SiegeFortress;
use glam::Vec2;

use super::{Report, Scenario};
use crate::convert::from_fx_vec;
use crate::headless::Real;
use crate::siege_plan;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-match",
    about: "Generals fight a 1v1 Siege to its verdict, three more for fifteen minutes, a 2v1 to its verdict, and a 2v3 and a 3v3 for thirteen",
    budget_ms: 200_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
/// How long the Sieges after the first are played: one on one, and with
/// more sides. (A train's first blow lands four to ten minutes in, in 7 of
/// 8 3v3s; in the 2v3 here between ten and thirteen since the balance rules
/// of 2026-12-25.)
const DUEL_MINUTES: u32 = 15;
const SIDES_MINUTES: u32 = 13;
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
    /// The most barracks and their like the attackers had standing at once
    /// over [`FORWARD_FAR`] from every main building they started with.
    pub(super) forward_works: usize,
    /// How often each move of the war council was called, mines that
    /// sprang and were foiled, and acts that fell.
    pub(super) calls: [usize; gc_sim::council::MOVES],
    mines: [usize; 2],
    pub(super) acts_fallen: u8,
}

/// How far from home the attackers' buildings count as forward, in tiles.
const FORWARD_FAR: f32 = 64.0;

/// Where the attackers' finished buildings of `role` stand.
fn attackers_works(world: &World, attacking: impl Fn(PlayerId) -> bool, role: Role) -> Vec<Vec2> {
    world.structures().map_or_else(Vec::new, |s| {
        (s.iter())
            .filter(|v| attacking(v.owner) && v.finished())
            .filter(|v| s.buildings()[usize::from(v.building)].role == role)
            .map(|v| from_fx_vec(v.centre()))
            .collect()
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
    let home = attackers_works(&world, attacking, Role::Main);
    let mut cmds = Vec::new();
    while world.verdict().is_none()
        && world.battle_ticks() <= end(&world) + (EXTRA_SECS + 1) * SECOND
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
                Event::CouncilCalled { what, .. } => out.calls[what as usize] += 1,
                Event::MineSprung { .. } => out.mines[0] += 1,
                Event::MineFoiled { .. } => out.mines[1] += 1,
                Event::ActFallen { act } => out.acts_fallen = act,
                _ => {}
            }
        }
        if world.battle_ticks().is_multiple_of(10 * SECOND) {
            let forward = (attackers_works(&world, attacking, Role::Production).iter())
                .filter(|p| home.iter().all(|h| h.distance(**p) > FORWARD_FAR))
                .count();
            out.forward_works = out.forward_works.max(forward);
        }
        if world.battle_ticks().is_multiple_of(SECOND) {
            let mut used = [0; 2];
            for p in 0..factions.len() as PlayerId {
                let Some(b) = world.bank(p) else { continue };
                let share = match world.siege_view() {
                    Some(v) if v.attacks(p) => v.attacker_percent,
                    // The defenders' run down with their stores.
                    Some(v) => v.stores,
                    None => 100,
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
    out.forward_halls =
        (attackers_works(&world, attacking, Role::Main).len()).saturating_sub(home.len());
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
    let called = (gc_sim::council::ALL.iter())
        .filter(|&&m| p.calls[m as usize] > 0)
        .map(|&m| format!("{m:?} {}", p.calls[m as usize]))
        .collect::<Vec<_>>();
    report.metric(
        format!("{label}: the war council's moves; mines sprung / foiled; acts fallen"),
        format!(
            "{}; {} / {}; {}",
            called.join(", "),
            p.mines[0],
            p.mines[1],
            p.acts_fallen
        ),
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

    report.check(
        "both sides of the 1v1 call on their war council",
        duel.calls[..4].iter().any(|&n| n > 0) && duel.calls[4..].iter().any(|&n| n > 0),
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
    // (Three armies gather for up to three minutes before they storm.)
    let minutes = minutes.map(|m| m + 3 * 60 * SECOND);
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

#[cfg(test)]
mod diary {
    use super::*;
    use std::fmt::Write as _;

    /// Plays whole 1v1 Sieges between Generals, prints a line for each and
    /// writes its diary (every 30 s both sides' stores, supply, losses and
    /// army, with what each mind notes) to `OUT`: every pair of factions on
    /// each of `MAPS` with each of `SEEDS`, or the `ONLY` ones by number,
    /// one a core. `ATTACKER` and `DEFENDER` set their levels by index
    /// (2, a General, by default).
    /// `cargo test --release -p gc_game siege_diary -- --ignored --nocapture`
    #[test]
    #[ignore = "a measuring run, not a check: run it by hand with --release"]
    fn siege_diary() {
        let real = Real::load();
        let all = [EmberClans, CarrionConcord, Brood, Choir];
        let maps: Vec<usize> = var("MAPS", "0")
            .split(',')
            .map(|x| x.parse().unwrap())
            .collect();
        let seeds: Vec<u64> = var("SEEDS", "11")
            .split(',')
            .map(|x| x.parse().unwrap())
            .collect();
        let every: u32 = var("EVERY", "30").parse().unwrap();
        let mut jobs = Vec::new();
        for &m in &maps {
            for &sd in &seeds {
                for a in all {
                    for d in all {
                        if a != d {
                            jobs.push((m, sd, a, d));
                        }
                    }
                }
            }
        }
        if let Ok(only) = std::env::var("ONLY") {
            let k: Vec<usize> = only.split(',').map(|x| x.parse().unwrap()).collect();
            jobs = k.iter().map(|&k| jobs[k]).collect();
        }
        std::fs::create_dir_all(var("OUT", "diary")).unwrap();
        crate::conquest_ai::tests::over_every_core(&jobs, |&(m, sd, a, d)| {
            let (line, text) = diary(&real, m, sd, a, d, every);
            println!("{line}");
            let f = format!(
                "{}/m{m}-s{sd}-{}-{}.txt",
                var("OUT", "diary"),
                a.name(),
                d.name()
            );
            std::fs::write(f.replace(' ', ""), text).unwrap();
        });
    }

    fn var(name: &str, or: &str) -> String {
        std::env::var(name).unwrap_or_else(|_| or.to_string())
    }

    fn diary(
        real: &Real,
        m: usize,
        seed: u64,
        a: Faction,
        d: Faction,
        every: u32,
    ) -> (String, String) {
        let (game, mut world, _) =
            siege_plan::headless_sized(real, m, &[a, d], 1, seed, SiegeFortress::Castle);
        let mut minds = game.minds();
        for (i, side) in ["ATTACKER", "DEFENDER"].into_iter().enumerate() {
            let level = Difficulty::from_index(var(side, "2").parse().unwrap());
            minds.add(game.mind(i, level, 0, None));
        }
        let mut out = String::new();
        let v2 = crate::convert::from_fx_vec;
        for h in world.holdings() {
            let _ = writeln!(
                out,
                "act {} last {} adds {} at {:?} holder {:?} {:?}",
                h.act,
                h.last,
                h.adds_time,
                v2(h.at),
                h.holder,
                h.kind
            );
        }
        let mut cmds = Vec::new();
        let mut seen = [0u32; 2];
        let (mut first, mut keep_best, mut keep) = ([0u32; 4], 0u32, 0u32);
        let mut fell = [0u32; 2];
        let mut last: std::collections::HashMap<RegimentHandle, (u8, u32)> = Default::default();
        let mut peak = [0u32; 2];
        loop {
            let end = world.siege_view().and_then(|s| s.clock_end).unwrap_or(0);
            if world.verdict().is_some() || world.battle_ticks() > end + (EXTRA_SECS + 1) * SECOND {
                break;
            }
            cmds.clear();
            minds.tick(&world, &mut cmds);
            world.tick(&cmds);
            let now = world.battle_ticks();
            let sec = now / SECOND;
            for e in world.events() {
                if let Event::CouncilCalled { .. }
                | Event::MineSprung { .. }
                | Event::MineFoiled { .. }
                | Event::ActFallen { .. }
                | Event::LastMinute = *e
                {
                    let _ = writeln!(out, "{sec:5} == {e:?}");
                }
                if let Event::HoldingTaken {
                    by, from, holding, ..
                } = *e
                {
                    let h = &world.holdings()[usize::from(holding)];
                    let _ = writeln!(
                        out,
                        "{sec:5} ** p{by} takes act {} {:?} last {} from {from:?}",
                        h.act,
                        v2(h.at),
                        h.last
                    );
                    if by == 0 {
                        let k = if h.last {
                            3
                        } else {
                            usize::from(h.act).min(3) - 1
                        };
                        if first[k] == 0 {
                            first[k] = sec;
                        }
                    }
                }
            }
            if now.is_multiple_of(SECOND) {
                let mut nowr: std::collections::HashMap<RegimentHandle, (u8, u32)> =
                    Default::default();
                for r in world.regiments.iter() {
                    if r.owner < 2 {
                        let n = u32::from(r.models);
                        if let Some(&(_, was)) = last.get(&r.handle) {
                            fell[usize::from(r.owner)] += was.saturating_sub(n);
                        }
                        nowr.insert(r.handle, (r.owner, n));
                    }
                }
                for (h, &(o, was)) in &last {
                    if !nowr.contains_key(h) {
                        fell[usize::from(o)] += was;
                    }
                }
                last = nowr;
                let on = world
                    .holdings()
                    .iter()
                    .any(|h| h.last && h.holder == Some(0));
                keep = if on { keep + 1 } else { 0 };
                keep_best = keep_best.max(keep);
                for (p, peak) in (0u8..).zip(&mut peak) {
                    if let Some(b) = world.bank(p) {
                        *peak = (*peak).max(b.supply_used);
                    }
                }
            }
            for p in 0..2u8 {
                if let Some(mind) = minds.get(p) {
                    let from = &mut seen[usize::from(p)];
                    let since = *from;
                    for e in mind.journal().entries().filter(|e| e.tick >= since) {
                        let _ = writeln!(out, "{:5}    p{p}: {}", e.tick / SECOND, e.text);
                        *from = e.tick + 1;
                    }
                }
            }
            if now.is_multiple_of(SECOND * every) {
                let holds: String = world
                    .holdings()
                    .iter()
                    .map(|h| match h.holder {
                        Some(0) => 'A',
                        Some(_) => 'D',
                        None => '.',
                    })
                    .collect();
                let _ = write!(out, "{sec:5} [{holds}] end {} ", end / SECOND);
                for p in 0..2u8 {
                    let b = world.bank(p).unwrap();
                    let mut n = std::collections::BTreeMap::<&str, (u32, u32)>::new();
                    let mut mid = glam::Vec2::ZERO;
                    let mut k = 0.0;
                    for r in world.regiments.iter().filter(|r| r.owner == p) {
                        let name = real
                            .data
                            .conquest_units
                            .get(usize::from(r.unit))
                            .map_or("?", |u| u.name());
                        let e = n.entry(name).or_default();
                        e.0 += 1;
                        e.1 += u32::from(r.models);
                        mid += v2(r.position);
                        k += 1.0;
                    }
                    let _ = write!(
                        out,
                        "| p{p} grub {} mar {} sup {}/{} fell {} at {:.0} ",
                        b.grub,
                        b.marrow,
                        b.supply_used,
                        b.supply_cap,
                        fell[usize::from(p)],
                        if k > 0.0 { mid / k } else { mid }
                    );
                    for (name, (c, m)) in n {
                        let _ = write!(out, "{c} {name}({m}) ");
                    }
                }
                let _ = writeln!(out);
            }
        }
        let line = format!(
            "m{m} s{seed} {:14} v {:14}: {:?} at {:4}s | first act1 {:4} act2 {:4} act3 {:4} last {:4} | keep held {keep_best:3}s | fell {:5}/{:5} | peak sup {}/{}",
            a.name(),
            d.name(),
            world.verdict().map(|v| v.by),
            world.battle_ticks() / SECOND,
            first[0],
            first[1],
            first[2],
            first[3],
            fell[0],
            fell[1],
            peak[0],
            peak[1]
        );
        let _ = writeln!(out, "{line}");
        (line, out)
    }
}
