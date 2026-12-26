//! Rehearsal: thinking ahead with the real simulation (docs/18-ai.md,
//! "Rehearsal").
//!
//! The estimator is quick but rough. For the decision that matters most,
//! which plan to fight with, the Warlord does what a real general wishes
//! they could: it plays the battle forward in its head under the real
//! rules. Every [`EVERY`] ticks it sets the field out in scratch worlds
//! exactly as it sees it (on the same map, shared rather than rebuilt, with
//! every regiment where it stands, as many soldiers as it shows and the
//! nerve its banner shows: engine hooks 5 and 6), and in each one tries one
//! plan: a doctrine its army can fight with, and whether to wait for the
//! enemy, march on them, or decide that as it goes.
//!
//! The enemy in a scratch world is the commander the Warlord reads it to be
//! ([`crate::reading`]), with its plan made and its line laid out; an enemy
//! not read yet, and any ally, is a sound commander of middling temper
//! starting afresh. Each scratch world runs the real simulation [`HORIZON`]
//! ahead (or until one side has held the field for a few seconds), [`SEEDS`]
//! times with different luck, and is scored by who is left standing and how
//! the fight from there looks to the estimator. The plan with the best
//! average is the one it follows, if it beats the plan it follows now by
//! [`STICK`].
//!
//! It is fair: a scratch world holds only what the mind can see, never the
//! real world's hidden state (orders, wounds, charge and reload timers), and
//! every commander in it sees only what its side would, so a hidden reserve
//! or an ambush still surprises it. It runs on worker threads while the game
//! goes on; the answer is taken [`DELAY`] ticks after it was asked for, so
//! the same battle always plays out the same way on any machine (a machine
//! too slow to finish in time waits for it, except in a game played live,
//! where the answer is taken when it is ready: see [`crate::Minds::live`]).

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use gc_platform::tagged_alloc::Tag;
use gc_platform::thread::{spawn_named, workers_leaving};
use gc_sim::{MoraleState, PlayerCommand, PlayerId, ScratchSnapshot, Standing, World};

use crate::captain::{self, Captain, Doctrine, Plan, Stance};
use crate::difficulty::{Difficulty, Knobs};
use crate::estimator::{self, Approach, Force};
use crate::perception::{Class, Perception, Seen, TICKS, to_fx_vec, vec_angle};
use crate::personality::{DoctrineLikes, Faction, Personality};
use crate::reading::Guess;
use crate::terrain::Terrain;
use crate::{Mind, MindConfig, Minds};

/// How far ahead a rehearsal plays, ticks.
pub const HORIZON: u32 = 90 * TICKS as u32;
/// Ticks from asking for a round of rehearsals to taking its answer.
pub const DELAY: u32 = TICKS as u32;
/// Ticks between rounds.
pub const EVERY: u32 = 10 * TICKS as u32;
/// Rounds of different Warlords start on one of this many beats within
/// [`EVERY`].
pub const BEATS: u32 = 8;
const _: () = assert!(EVERY.is_multiple_of(BEATS));
/// How many times each plan is played, with different luck.
pub const SEEDS: u64 = 6;
/// A plan must beat the one it follows by this much to replace it.
pub const STICK: f32 = 0.1;
/// Cores a round leaves alone, for the render and sim threads.
const SPARE_CORES: usize = 2;
/// A rehearsal stops early once one side has held the field this long.
const DECIDED: u32 = 5 * TICKS as u32;
/// The estimator's view of the fight left at the end counts this much
/// against what has happened by then.
const LOOK_BEYOND: f32 = 0.5;
/// How much a regiment counts for, by its state of mind, per share of its
/// full strength still standing.
const WAVERING: f32 = 0.75;
const ROUTING: f32 = 0.2;

/// What a round of rehearsals decided.
#[derive(Clone, Debug)]
pub struct Verdict {
    /// The tick the field was set out from.
    pub tick: u32,
    pub plan: Plan,
    /// Its score, from about -1.5 (we are swept away) to +1.5 (they are),
    /// and the score of the plan it followed before (if it had one).
    pub score: f32,
    pub before: Option<f32>,
    /// Every plan's score, best first.
    pub plans: Vec<(Plan, f32)>,
}

/// A round of rehearsals under way. Dropping it unfinished stops its
/// rehearsals.
pub struct Round {
    /// The tick the field was set out from, and the tick to take the answer.
    pub asked: u32,
    pub due: u32,
    state: Arc<RoundState>,
}

impl Drop for Round {
    fn drop(&mut self) {
        self.state.stop.store(true, Ordering::Relaxed);
    }
}

struct RoundResults {
    scores: Vec<f32>,
    completed: usize,
    panicked: bool,
}

struct RoundState {
    snapshot: ScratchSnapshot,
    capacity: u32,
    brief: Brief,
    plans: Vec<Plan>,
    total: usize,
    next: AtomicUsize,
    remaining: AtomicUsize,
    stop: AtomicBool,
    done: Mutex<RoundResults>,
    cv: Condvar,
}

struct PoolInner {
    queue: Mutex<VecDeque<Arc<RoundState>>>,
    cv: Condvar,
}

struct RehearsalPool {
    inner: Arc<PoolInner>,
    #[cfg(test)]
    workers: usize,
}

static POOL: OnceLock<RehearsalPool> = OnceLock::new();

fn pool() -> &'static RehearsalPool {
    POOL.get_or_init(RehearsalPool::new)
}

impl RehearsalPool {
    fn new() -> RehearsalPool {
        let workers = workers_leaving(SPARE_CORES);
        let inner = Arc::new(PoolInner {
            queue: Mutex::new(VecDeque::new()),
            cv: Condvar::new(),
        });
        for _ in 0..workers {
            let pool = inner.clone();
            spawn_named(Tag::Ai, "ai-rehearsal", move || worker_loop(pool))
                .expect("failed to spawn ai-rehearsal worker");
        }
        RehearsalPool {
            inner,
            #[cfg(test)]
            workers,
        }
    }

    fn submit(&self, round: Arc<RoundState>) {
        {
            let mut q = self.inner.queue.lock().unwrap();
            q.push_back(round);
        }
        self.inner.cv.notify_all();
    }
}

fn worker_loop(pool: Arc<PoolInner>) {
    let mut scratch: Option<World> = None;
    let mut view = Perception::new();
    let mut out: Vec<PlayerCommand> = Vec::new();
    loop {
        let (round, j) = {
            let mut q = pool.queue.lock().unwrap();
            loop {
                if let Some(front) = q.front() {
                    if front.stop.load(Ordering::Relaxed) {
                        q.pop_front();
                        continue;
                    }
                    let j = front.next.fetch_add(1, Ordering::Relaxed);
                    if j < front.total {
                        break (front.clone(), j);
                    }
                    q.pop_front();
                    continue;
                }
                q = pool.cv.wait(q).unwrap();
            }
        };
        let seeds = SEEDS as usize;
        let plan = round.plans[j / seeds];
        let k = (j % seeds) as u64;
        let result = catch_unwind(AssertUnwindSafe(|| {
            if round.stop.load(Ordering::Relaxed) {
                return 0.0;
            }
            let seed = round.brief.seed ^ (k << 32);
            let world = match &mut scratch {
                Some(w) => {
                    w.reset_from(&round.snapshot, round.capacity, seed);
                    w
                }
                None => scratch.insert(World::from_snapshot(&round.snapshot, round.capacity, seed)),
            };
            play(world, &mut view, &mut out, &round.brief, plan, seed)
        }));
        let mut results = round.done.lock().unwrap();
        match result {
            Ok(score) => results.scores[j] = score,
            Err(_) => {
                results.panicked = true;
                scratch = None;
            }
        }
        results.completed += 1;
        let left = round.remaining.fetch_sub(1, Ordering::Release) - 1;
        if left == 0 {
            round.cv.notify_all();
        }
    }
}

/// What every rehearsal of a round shares.
struct Brief {
    party: PlayerId,
    view: Perception,
    terrain: Arc<Terrain>,
    captain: Captain,
    knobs: Knobs,
    persona: &'static Personality,
    /// Who the enemy seems to be, by party.
    foes: Vec<Guess>,
    seed: u64,
}

impl Round {
    /// Set out the field as `view` shows it to `mind` and start rehearsing
    /// every plan its army can fight with, against `foes`. `world` lends
    /// its map. None if there is nothing to rehearse.
    pub fn start(
        world: &World,
        view: &Perception,
        terrain: &Arc<Terrain>,
        mind: &Mind,
        foes: Vec<Guess>,
    ) -> Option<Round> {
        let plans = plans_for(view, terrain, mind);
        if plans.is_empty() || view.regiments.is_empty() {
            return None;
        }
        let capacity = view
            .regiments
            .iter()
            .map(|r| r.handle.index + 1)
            .max()
            .unwrap_or(1);
        let seed = u64::from(view.tick) << 8 | u64::from(mind.party);
        let snapshot = world.scratch_snapshot();
        let brief = Brief {
            party: mind.party,
            view: view.clone(),
            terrain: terrain.clone(),
            captain: mind.captain.clone(),
            knobs: Knobs {
                rehearse: false,
                slip_percent: 0,
                ..mind.knobs
            },
            persona: mind.persona,
            foes,
            seed,
        };
        let total = plans.len() * SEEDS as usize;
        let state = Arc::new(RoundState {
            snapshot,
            capacity,
            brief,
            plans,
            total,
            next: AtomicUsize::new(0),
            remaining: AtomicUsize::new(total),
            stop: AtomicBool::new(false),
            done: Mutex::new(RoundResults {
                scores: vec![0.0; total],
                completed: 0,
                panicked: false,
            }),
            cv: Condvar::new(),
        });
        pool().submit(state.clone());
        Some(Round {
            asked: view.tick,
            due: view.tick + DELAY,
            state,
        })
    }

    /// Whether the round's rehearsals are done.
    pub fn ready(&self) -> bool {
        self.state.remaining.load(Ordering::Acquire) == 0
    }

    /// Wait for the round's rehearsals and pick the plan to follow;
    /// `current` is the plan it follows now, which a new one must beat by
    /// [`STICK`] to replace.
    pub fn finish(self, current: Option<Plan>) -> Verdict {
        let scores = {
            let mut results = self.state.done.lock().unwrap();
            while results.completed < self.state.total {
                results = self.state.cv.wait(results).unwrap();
            }
            assert!(!results.panicked, "a rehearsal panicked");
            std::mem::take(&mut results.scores)
        };
        let seeds = SEEDS as usize;
        // Summed in the same order every time, so the same on every machine.
        let mut plans: Vec<(Plan, f32)> = self
            .state
            .plans
            .iter()
            .zip(scores.chunks(seeds))
            .map(|(&plan, mine)| (plan, mine.iter().sum::<f32>() / SEEDS as f32))
            .collect();
        plans.sort_by(|a, b| b.1.total_cmp(&a.1));
        let before = current.and_then(|c| plans.iter().find(|(p, _)| *p == c).map(|(_, s)| *s));
        let (mut plan, mut score) = plans[0];
        if let (Some(c), Some(b)) = (current, before)
            && score < b + STICK
        {
            (plan, score) = (c, b);
        }
        Verdict {
            tick: self.asked,
            plan,
            score,
            before,
            plans,
        }
    }
}

/// The plans worth rehearsing for `mind`'s army in `view`: every doctrine
/// its level knows and its army can fight with (an ambush only where there
/// is cover, before the fighting starts), each waiting, advancing and as it
/// sees fit.
fn plans_for(view: &Perception, terrain: &Terrain, mind: &Mind) -> Vec<Plan> {
    let party = mind.party;
    let (mut line, mut shock, mut ranged) = (0, 0, 0);
    for r in view
        .regiments
        .iter()
        .filter(|r| r.owner == party && !r.broken())
    {
        match view.unit(r).class {
            Class::Line => line += 1,
            Class::Shock => shock += 1,
            Class::Ranged => ranged += 1,
        }
    }
    let mut plans = Vec::new();
    for &doctrine in mind.knobs.doctrines {
        if !captain::fits(doctrine, line, shock, ranged)
            || doctrine == Doctrine::Ambush && !(terrain.has_cover() && mind.captain.may_ambush())
        {
            continue;
        }
        for stance in Stance::ALL {
            plans.push(Plan { doctrine, stance });
        }
    }
    plans
}

/// Play `plan` once, with `seed`, on `world` (already reset to the round's
/// snapshot) set out as the brief's view shows the field, and score how it
/// went.
fn play(
    world: &mut World,
    view: &mut Perception,
    out: &mut Vec<PlayerCommand>,
    brief: &Brief,
    plan: Plan,
    seed: u64,
) -> f32 {
    let party = brief.party;
    let start = &brief.view;
    for r in &start.regiments {
        world.spawn_standing(&standing(r), Some(r.handle));
    }
    let mut minds = Minds::sharing(brief.terrain.clone());
    let mut captain = brief.captain.clone();
    captain.follow(plan);
    minds.add(Mind::seat(
        MindConfig {
            party,
            difficulty: Difficulty::Warlord,
            personality: 0,
            seed,
        },
        brief.knobs,
        brief.persona,
        captain,
    ));
    for r in &start.regiments {
        if minds.get(r.owner).is_some() {
            continue;
        }
        // The commander the enemy seems to be, as it stands; anyone else a
        // sound one starting afresh.
        let guess = brief.foes.iter().find(|g| g.party == r.owner);
        minds.add(Mind::seat(
            MindConfig {
                party: r.owner,
                difficulty: Difficulty::General,
                personality: 0,
                seed: seed ^ u64::from(r.owner),
            },
            Knobs {
                slip_percent: 0,
                ..Difficulty::General.knobs()
            },
            guess.map_or(middling(), |g| g.persona),
            guess.map_or_else(Captain::new, |g| g.captain.clone()),
        ));
    }
    let end = world.tick_count() + HORIZON;
    let mut held: Option<(PlayerId, u32)> = None;
    while world.tick_count() < end {
        out.clear();
        minds.tick(world, out);
        world.tick(out);
        if world.tick_count().is_multiple_of(TICKS as u32) {
            view.capture(world);
            held = match (crate::holding_the_field(view), held) {
                (Some(p), Some((q, since))) if p == q => Some((q, since)),
                (Some(p), _) => Some((p, world.tick_count())),
                (None, _) => None,
            };
            if held.is_some_and(|(_, since)| world.tick_count() >= since + DECIDED) {
                break;
            }
        }
    }
    view.capture(world);
    score(start, view, party)
}

/// How a regiment the mind sees stands, to set out in a scratch world.
fn standing(r: &Seen) -> Standing {
    Standing {
        owner: r.owner,
        unit: r.unit,
        position: to_fx_vec(r.pos),
        facing: vec_angle(r.facing),
        files: r.files,
        formation: r.formation,
        models: r.models,
        morale_points: r.morale_points,
        rank: r.rank,
        lore: r.lore,
        morale: r.morale,
        hidden: r.hidden,
        torches: r.torches,
    }
}

/// How the rehearsal went for `party`, from `start` to `end`: the share of
/// its strength it kept less the share the enemy kept, and the estimator's
/// view of the fight still to come.
fn score(start: &Perception, end: &Perception, party: PlayerId) -> f32 {
    let ours = |p: PlayerId| !start.hostile(party, p);
    let worth = |v: &Perception, mine: bool| -> f32 {
        v.regiments
            .iter()
            .filter(|r| ours(r.owner) == mine)
            .map(|r| {
                r.strength()
                    * match r.morale {
                        MoraleState::Steady => 1.0,
                        MoraleState::Wavering => WAVERING,
                        MoraleState::Routing => ROUTING,
                        MoraleState::Shattered => 0.0,
                    }
            })
            .sum()
    };
    let kept = |mine: bool| worth(end, mine) / worth(start, mine).max(1e-3);
    let material = kept(true) - kept(false);
    let standing = |mine: bool| {
        end.regiments
            .iter()
            .filter(move |r| ours(r.owner) == mine && !r.broken())
    };
    let (a, b) = (
        Force::of(end, standing(true)),
        Force::of(end, standing(false)),
    );
    let gap = standing(true)
        .flat_map(|r| standing(false).map(move |f| captain::gap_between(r, f)))
        .fold(f32::MAX, f32::min)
        .clamp(0.0, 200.0);
    let closing = (a.speed + b.speed).max(0.5) * 0.5;
    let beyond = estimator::estimate(&a, &b, Approach { gap, closing }).margin;
    material + LOOK_BEYOND * beyond
}

/// The temper a rehearsal gives a commander it knows nothing about: every
/// trait and every doctrine in the middle.
fn middling() -> &'static Personality {
    static MIDDLING: OnceLock<Personality> = OnceLock::new();
    MIDDLING.get_or_init(|| Personality {
        name: "a sound commander".into(),
        faction: Faction::EmberClans,
        summary: String::new(),
        aggression: 50,
        caution: 50,
        patience: 50,
        cunning: 50,
        opportunism: 50,
        greed: 50,
        honour: 50,
        vengefulness: 50,
        doctrines: DoctrineLikes {
            hold_the_line: 50,
            hammer_and_anvil: 50,
            refused_flank: 50,
            skirmish_screen: 50,
            ambush: 50,
        },
        army: crate::army::Preset::Balanced,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gc_sim::scenario::DRILL_UNITS;
    use gc_sim::{Capacities, Ground, MatchSetup, PlayerCommand, Sky, UnitId, World};
    use glam::Vec2;

    use super::*;
    use crate::army::{deploy, spawn_commands};

    const COMPACT_ARMY: [UnitId; 2] = [0, 0];

    fn skirmish_world(parties: u8, army: &[UnitId]) -> (World, Arc<Terrain>) {
        let mut world = World::new(&MatchSetup {
            seed: 7,
            capacities: Capacities { regiments: 64 },
            units: &DRILL_UNITS,
            map_tiles: 256,
            nav: &[],
            teams: &[],
            ground: Ground::FLAT,
            champions: false,
            sky: Sky::STILL,
            generals: false,
        });
        let terrain = Arc::new(Terrain::open(256));
        let mut out: Vec<PlayerCommand> = Vec::new();
        for p in 0..parties {
            let angle = std::f32::consts::TAU * f32::from(p) / f32::from(parties);
            let dir = Vec2::new(angle.cos(), angle.sin());
            let centre = Vec2::splat(128.0) - dir * 30.0;
            let placed = deploy(&DRILL_UNITS, army, centre, dir, &terrain);
            spawn_commands(p, &placed, &mut out);
        }
        world.tick(&out);
        (world, terrain)
    }

    #[test]
    fn shared_pool_is_bounded_and_deterministic_across_concurrent_warlords() {
        let (world, terrain) = skirmish_world(4, &COMPACT_ARMY);
        let mut view = Perception::new();
        view.capture(&world);

        let mut minds: Vec<Mind> = (0..4)
            .map(|party| {
                Mind::new(MindConfig {
                    party,
                    difficulty: Difficulty::Warlord,
                    personality: usize::from(party),
                    seed: 100 + u64::from(party),
                })
            })
            .collect();

        // Start 4 concurrent Warlord rounds on the shared pool.
        let rounds: Vec<Round> = minds
            .iter_mut()
            .map(|m| {
                Round::start(&world, &view, &terrain, m, Vec::new())
                    .expect("warlord should have plans to rehearse")
            })
            .collect();
        assert_eq!(pool().workers, workers_leaving(SPARE_CORES));

        let verdicts_a: Vec<Verdict> = rounds.into_iter().map(|r| r.finish(None)).collect();

        // Run again and verify bit-for-bit identical verdicts and plan scores.
        let rounds_b: Vec<Round> = minds
            .iter_mut()
            .map(|m| {
                Round::start(&world, &view, &terrain, m, Vec::new())
                    .expect("warlord should have plans to rehearse")
            })
            .collect();
        let verdicts_b: Vec<Verdict> = rounds_b.into_iter().map(|r| r.finish(None)).collect();

        for (a, b) in verdicts_a.iter().zip(&verdicts_b) {
            assert_eq!(a.plan, b.plan);
            assert_eq!(a.score.to_bits(), b.score.to_bits());
            assert_eq!(a.plans.len(), b.plans.len());
            for ((pa, sa), (pb, sb)) in a.plans.iter().zip(&b.plans) {
                assert_eq!(pa, pb);
                assert_eq!(sa.to_bits(), sb.to_bits());
            }
        }
    }

    #[test]
    fn dropping_unfinished_round_cancels_cleanly() {
        let (world, terrain) = skirmish_world(2, &COMPACT_ARMY);
        let mut view = Perception::new();
        view.capture(&world);
        let mind = Mind::new(MindConfig {
            party: 0,
            difficulty: Difficulty::Warlord,
            personality: 0,
            seed: 42,
        });
        let round = Round::start(&world, &view, &terrain, &mind, Vec::new())
            .expect("warlord should have plans");
        let state = round.state.clone();
        drop(round);
        assert!(state.stop.load(Ordering::Relaxed));

        // Pool remains healthy and finishes a subsequent round normally.
        let follow = Round::start(&world, &view, &terrain, &mind, Vec::new())
            .expect("warlord should have plans");
        let verdict = follow.finish(None);
        assert!(!verdict.plans.is_empty());
    }

    /// Measures `Round::start` main-thread latency and verifies that 6
    /// concurrent Warlords share the single bounded pool.
    #[test]
    #[ignore = "benchmark"]
    fn bench_round_start_and_six_warlords() {
        use std::time::Instant;

        let nav = gc_sim::scenario::ribs_map(256);
        let mut world = World::new(&MatchSetup {
            seed: 19,
            capacities: Capacities::default(),
            units: &DRILL_UNITS,
            map_tiles: 256,
            nav: &nav,
            teams: &[],
            ground: Ground::FLAT,
            champions: false,
            sky: Sky::STILL,
            generals: false,
        });
        let terrain = Arc::new(Terrain::open(256));
        let army: [UnitId; 6] = [0, 0, 3, 1, 2, 2];
        let mut out: Vec<PlayerCommand> = Vec::new();
        for p in 0..6 {
            let angle = std::f32::consts::TAU * f32::from(p) / 6.0;
            let dir = Vec2::new(angle.cos(), angle.sin());
            let centre = Vec2::splat(128.0) - dir * 40.0;
            let placed = deploy(&DRILL_UNITS, &army, centre, dir, &terrain);
            spawn_commands(p, &placed, &mut out);
        }
        world.tick(&out);
        let mut view = Perception::new();
        view.capture(&world);

        let minds: Vec<Mind> = (0..6)
            .map(|party| {
                Mind::new(MindConfig {
                    party,
                    difficulty: Difficulty::Warlord,
                    personality: usize::from(party),
                    seed: 200 + u64::from(party),
                })
            })
            .collect();

        // Warm up the pool once.
        let warm = Round::start(&world, &view, &terrain, &minds[0], Vec::new()).unwrap();
        drop(warm);

        let mut start_us = Vec::new();
        let mut rounds = Vec::new();
        for m in &minds {
            let t0 = Instant::now();
            let r = Round::start(&world, &view, &terrain, m, Vec::new()).unwrap();
            start_us.push(t0.elapsed().as_micros());
            rounds.push(r);
        }
        let max_start_us = *start_us.iter().max().unwrap();
        assert_eq!(pool().workers, workers_leaving(SPARE_CORES));

        // Compare `World::scratch` vs `World::reset_from` over 100 iterations.
        let cap = view
            .regiments
            .iter()
            .map(|r| r.handle.index + 1)
            .max()
            .unwrap_or(1);
        let snap = world.scratch_snapshot();
        let t_scratch = Instant::now();
        for k in 0..100u64 {
            let _w = world.scratch(cap, k);
        }
        let scratch_ms = t_scratch.elapsed().as_secs_f64() * 1000.0;

        let mut reused = World::from_snapshot(&snap, cap, 0);
        let t_reset = Instant::now();
        for k in 0..100u64 {
            reused.reset_from(&snap, cap, k);
        }
        let reset_ms = t_reset.elapsed().as_secs_f64() * 1000.0;

        for r in rounds {
            drop(r);
        }
        eprintln!(
            "Round::start (6 Warlords, 256-tile ribs map): max={max_start_us}us, all={start_us:?}, pool_workers={}, 100x World::scratch={scratch_ms:.2}ms vs 100x World::reset_from={reset_ms:.2}ms",
            pool().workers
        );
        assert!(
            max_start_us < 2_000,
            "Round::start exceeded 2 ms budget: {max_start_us} us"
        );
    }
}
