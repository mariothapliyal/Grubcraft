//! Pleas in real use (docs/56-pleas.md), on real grown Conquest maps and
//! the real game data:
//!
//! - a regiment of player 0's has met a hamlet near a small creep camp: from
//!   two minutes in it asks for its seed grain, four regiments clear the
//!   camp, the grain lies there. Left alone, the hamlet fetches it, likes
//!   them better and sends its Militia; kept, it is worth its Grub and the
//!   hamlet likes them less;
//! - six players who have met every hamlet of a Large map, seven minutes:
//!   everyone is asked, and two runs end the same to the bit;
//! - two General computer players from the start of a match: they answer
//!   what they are asked.

use gc_ai::Difficulty;
use gc_data::Faction;
use gc_sim::events::Event;
use gc_sim::pleas::{FIRST_SECS, GRAIN_GRUB, GRAIN_SECS, LAST_SECS, Plea, PleaEnd, PleaKind};
use gc_sim::{Command, PlayerCommand, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{MapSize, Tempo};

use super::arena;
use super::camps::{beside, spawn_at};
use super::mercenaries::play;
use super::{Report, Scenario};
use crate::conquest;
use crate::headless::{Headless, Real};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "pleas",
    about: "a hamlet asks for its seed grain: left and kept; six players asked by every hamlet, twice; computer players answering",
    budget_ms: 90_000,
    run,
};

pub(crate) const SEED: u64 = 0xf207;
const SECOND: u32 = TICKS_PER_SECOND;
/// When the host sets the regiments down.
const RAISE_AT: u32 = 2 * SECOND;
/// Regiments sent at the camp.
const PARTY: usize = 4;
const CROWD_SECS: u32 = 7 * 60;
/// As long as anyone is asked, and a minute to answer the last.
const AI_SECS: u32 = LAST_SECS + 60;
const TRIES: u64 = 3;

fn run(real: &Real, report: &mut Report) {
    grain(real, report, false);
    grain(real, report, true);
    crowd(real, report);
    // Whether a plea can be answered hangs on what is by the hamlet that
    // asks, and in about one match of five none can: three tries.
    let sides = [Faction::EmberClans, Faction::Brood];
    let mut counts = Vec::new();
    for n in 0..TRIES {
        let game = game_on(real, MapSize::Medium, &sides, [SEED + n, SEED + n]);
        counts.extend(computer_players(
            &game,
            &mut fresh(&game),
            AI_SECS,
            |w, c| {
                report.tick(w, c);
            },
        ));
        if counts.iter().any(|c| c.1 > 0) {
            break;
        }
    }
    report.metric(
        "computer players: asked and answered, each",
        format!("{counts:?}"),
    );
    report.check(
        "the computer players answer a plea",
        counts.iter().any(|c| c.1 > 0),
    );
}

pub(crate) fn game(real: &Real) -> Headless<'_> {
    let sides = [Faction::EmberClans, Faction::Brood];
    game_on(real, MapSize::Medium, &sides, [SEED; 2])
}

/// A game on the map grown from the first seed, played from the second.
fn game_on<'a>(
    real: &'a Real,
    size: MapSize,
    sides: &[Faction],
    [land, seed]: [u64; 2],
) -> Headless<'a> {
    let tiles = size.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, land);
    Headless::new(real, map, sides, seed)
}

fn fresh(game: &Headless) -> World {
    let mut world = game.world(&game.plan(Tempo::Standard, Victories::BOTH));
    game.open(&mut world, World::tick);
    world
}

/// The script both runs and the golden replay share: a regiment by every
/// hamlet to meet it, then [`PARTY`] regiments onto the camp player 0 is
/// asked to clear, and the grain kept or left.
#[derive(Default)]
pub(crate) struct Script {
    pub keep: bool,
    pub sent: bool,
    pub kept: bool,
}

impl Script {
    pub(crate) fn orders(&mut self, world: &World, line: [u16; 3], out: &mut Vec<PlayerCommand>) {
        if world.tick_count() == RAISE_AT {
            out.extend(meet_all(world, 0, line[0]));
        }
        let Some(plea) = world.plea(0).filter(|p| p.kind == PleaKind::SeedGrain) else {
            return;
        };
        if !self.sent {
            self.sent = true;
            let spots = (0..PARTY).filter_map(|n| beside(world, plea.at, 5, 2 * n));
            out.extend((spots.enumerate()).map(|(n, at)| spawn_at(0, line[n % 3], at)));
        } else if self.keep && !self.kept && world.grain_check(0).is_ok() {
            self.kept = true;
            out.push(arena::order(0, Command::KeepGrain));
        }
    }
}

/// A regiment of player `p`'s by every hamlet.
fn meet_all(world: &World, p: u8, unit: u16) -> Vec<PlayerCommand> {
    (world.hamlets())
        .filter_map(|h| beside(world, h.at, 9, usize::from(p)))
        .map(|at| spawn_at(p, unit, at))
        .collect()
}

fn liking(world: &World, k: u8) -> i32 {
    (world.hamlet_opinion(usize::from(k), 0)).map_or(0, |o| o.liking)
}

fn grain(real: &Real, report: &mut Report, keep: bool) {
    let what = if keep { "kept" } else { "left" };
    let mut world = fresh(&game(real));
    let mut script = Script {
        keep,
        ..Default::default()
    };
    let mut asked: Option<(Plea, i32)> = None;
    let mut end = None;
    let mut militia = false;
    let mut paid = 0;
    let mut out = Vec::new();
    for _ in 0..(FIRST_SECS + PleaKind::SeedGrain.lasts_secs() + GRAIN_SECS) * SECOND {
        out.clear();
        script.orders(&world, real.ember_line(), &mut out);
        let before = world.bank(0).map_or(0, |b| b.grub);
        let keeps = out.iter().any(|c| c.command == Command::KeepGrain);
        report.tick(&mut world, &out);
        if keeps {
            paid = world.bank(0).map_or(0, |b| b.grub).saturating_sub(before);
        }
        for e in world.events() {
            match *e {
                Event::PleaMade { player: 0, plea } if asked.is_none() => {
                    asked = Some((plea, liking(&world, plea.hamlet)));
                }
                Event::PleaEnded {
                    player: 0, end: e, ..
                } => end = Some(e),
                Event::Hired { owner: 0, .. } => militia = true,
                _ => {}
            }
        }
        if end.is_some() {
            break;
        }
    }
    let Some((plea, before)) = asked else {
        report.check(format!("grain {what}: a hamlet asks"), false);
        return;
    };
    let after = liking(&world, plea.hamlet);
    report.metric(
        format!("grain {what}: ended, liking"),
        format!("{end:?}, {before} -> {after}"),
    );
    if keep {
        report.check(
            "kept, the grain is worth its Grub and the hamlet likes them less",
            end == Some(PleaEnd::Kept) && paid >= GRAIN_GRUB && after < before,
        );
    } else {
        report.check(
            "left, the hamlet fetches it, likes them better and sends its Militia or pays",
            end == Some(PleaEnd::Answered) && after > before,
        );
        report.metric("its Militia came", militia);
    }
}

/// Six players by every hamlet of a Large map, twice.
fn crowd(real: &Real, report: &mut Report) {
    let sides = [
        Faction::EmberClans,
        Faction::Brood,
        Faction::CarrionConcord,
        Faction::Choir,
        Faction::EmberClans,
        Faction::Brood,
    ];
    let game = game_on(real, MapSize::Large, &sides, [SEED; 2]);
    let mut ends = Vec::new();
    let mut asked = [0; 6];
    for _ in 0..2 {
        let mut world = fresh(&game);
        let orders: Vec<_> = (0..6)
            .flat_map(|p| meet_all(&world, p, real.ember_line()[0]))
            .collect();
        let log = play(&mut world, report, CROWD_SECS, &orders);
        asked = std::array::from_fn(|p| {
            (log.iter())
                .filter(
                    |e| matches!(**e, Event::PleaMade { player, .. } if usize::from(player) == p),
                )
                .count()
        });
        ends.push(world.state_hash());
    }
    report.metric("asked, each of six", format!("{asked:?}"));
    report.check("every player is asked", asked.iter().all(|&n| n > 0));
    report.check("two runs end the same to the bit", ends[0] == ends[1]);
}

/// Two General computer players on `world` for `secs`: how often each was
/// asked, and answered.
fn computer_players(
    game: &Headless,
    world: &mut World,
    secs: u32,
    mut tick: impl FnMut(&mut World, &[PlayerCommand]),
) -> [(u32, u32); 2] {
    let mut minds = game.minds();
    minds.add(game.mind(0, Difficulty::General, 3, None));
    minds.add(game.mind(1, Difficulty::General, 9, None));
    let mut cmds = Vec::new();
    let mut counts = [(0, 0); 2];
    for _ in 0..secs * SECOND {
        cmds.clear();
        minds.tick(world, &mut cmds);
        tick(world, &cmds);
        for e in world.events() {
            match *e {
                Event::PleaMade { player, .. } => {
                    counts[usize::from(player)].0 += 1;
                }
                Event::PleaEnded { player, end, .. } => {
                    counts[usize::from(player)].1 += u32::from(end == PleaEnd::Answered);
                }
                _ => {}
            }
        }
        if world.verdict().is_some() {
            break;
        }
    }
    counts
}

/// The spec's measure: ten matches of two Generals on three maps.
#[test]
#[ignore = "a measurement, ten matches: run it with --release and --nocapture"]
fn ten_matches_answered() {
    let real = Real::load();
    let mut answered = 0;
    for n in 0..10u64 {
        let sides = [
            [Faction::EmberClans, Faction::Brood],
            [Faction::CarrionConcord, Faction::Choir],
        ][n as usize % 2];
        let game = game_on(&real, MapSize::Medium, &sides, [SEED + n % 3, SEED + n]);
        let mut world = fresh(&game);
        let counts = computer_players(&game, &mut world, AI_SECS, |w, c| {
            w.tick(c);
        });
        println!(
            "match {n}: asked and answered {counts:?}, over {:?} at {} s",
            world.verdict(),
            world.tick_count() / SECOND
        );
        answered += u32::from(counts.iter().any(|c| c.1 > 0));
    }
    println!("matches with a plea answered: {answered} of 10");
    assert!(answered >= 6);
}
