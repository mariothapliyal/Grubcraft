//! Titan Events, Shrines and Gut Fog in real use (docs/47-the-reach-lives.md,
//! stage 4), on a real grown Medium Conquest map at Swift tempo and the real
//! game data:
//!
//! - a regiment of player 0's takes a Shrine; one of player 1's walks up and
//!   holds the taking back while both stand there; player 0 walks off and
//!   player 1 takes it from them;
//! - the first Tremor's beacon stands a minute before it, a regiment idling
//!   on the site steps off when it opens, and the Bloodseep is then a node
//!   with Grub in it;
//! - heavy Gut Fog has four banks that drift between low-ground points;
//! - then two General computer players play the same map from the start
//!   with Titan Events on: they take Shrines, march on the open Bloodseep and
//!   gather from it.

use gc_fixed::FxVec2;
use gc_sim::events::Event;
use gc_sim::gut_fog::{GutFogLevel, HEAVY_BANKS};
use gc_sim::shrines::{CAPTURE_SECS, CAPTURE_TILES};
use gc_sim::sites::{SiteKind, TAKE_TILES};
use gc_sim::titan::{BEACON_SECS, FORETELL_SECS, SEEP_TILES};
use gc_sim::{TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{MapSize, Tempo};

use super::arena;
use super::camps::{beside, tiles};
use super::mercenaries::play;
use super::{Report, Scenario};
use crate::conquest::{self, LandOptions};
use crate::headless::{Headless, Real};
use gc_data::Faction;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "titan",
    about: "take, contest and retake a Shrine, a Tremor's beacon and Bloodseep, Gut Fog banks drifting, computer players on Shrines and Bloodseeps",
    budget_ms: 90_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
/// A map with a hermit's hollow among its sites.
const SEED: u64 = 0x7175;
/// Another map for the computer players.
const OTHER_SEED: u64 = 0x7174;
/// How many matches the hermit's map gets for someone to pay him.
const HERMIT_TRIES: u64 = 4;
/// How long the computer players play, seconds (the first Tremor is at
/// 9:00 at Swift tempo).
const AI_SECS: u32 = 13 * 60;

fn game(real: &Real) -> Headless<'_> {
    on_map(real, SEED, SEED)
}

fn fresh(game: &Headless, land: LandOptions) -> World {
    let plan = game.plan_with(Tempo::Swift, Victories::BOTH, land);
    let mut world = game.world(&plan);
    game.open(&mut world, World::tick);
    world
}

fn run(real: &Real, report: &mut Report) {
    let game = game(real);
    let mut world = fresh(&game, LandOptions::TITAN);
    report.metric("shrines", world.shrines().len());
    report.metric("bloodseep sites", world.titan().seeps().count());
    report.check("the map has Shrines", !world.shrines().is_empty());
    report.check(
        "the map has Bloodseep sites",
        world.titan().seeps().count() >= 3,
    );
    shrine(real, report, &mut world);
    let told = hermit(real, report, &mut world);
    tremor(real, report, &mut world, told);
    fog(report, &game);
    computer_players(report, real);
}

/// The Shrine nearest player 0's start.
fn near_shrine(world: &World) -> Option<usize> {
    let home = world.regiments.iter().find(|r| r.owner == 0)?.position;
    (world.shrines().iter().enumerate())
        .min_by_key(|(_, s)| (s.at - home).length().raw())
        .map(|(k, _)| k)
}

fn shrine(real: &Real, report: &mut Report, world: &mut World) {
    let Some(k) = near_shrine(world) else {
        return;
    };
    let at = world.shrines()[k].at;
    let (Some(by0), Some(by1)) = (
        beside(world, at, CAPTURE_TILES - 2, 0),
        beside(world, at, CAPTURE_TILES - 2, 2),
    ) else {
        report.check("open ground by the Shrine", false);
        return;
    };
    let mine = arena::spawn(world, 0, &[(real.ember_line()[0], by0)], arena::EAST)[0];
    let log = play(world, report, u32::from(CAPTURE_SECS) + 3, &[]);
    report.check(
        "player 0 takes the Shrine in about 20 s",
        world.shrines()[k].holder == Some(0)
            && log.iter().any(|e| {
                matches!(*e, Event::ShrineTaken { shrine, by: 0, from: None } if usize::from(shrine) == k)
            }),
    );
    // Player 0 walks off; a rival comes and takes it from them.
    let away = (0..4).find_map(|d| beside(world, at, 40, d)).unwrap_or(by0);
    play(world, report, 25, &[arena::move_to(0, mine, away)]);
    let gone = world
        .regiments
        .position(mine)
        .map_or(f32::MAX, |p| tiles(p - at));
    report.metric(
        "player 0's regiment from the Shrine, tiles",
        format!("{gone:.0}"),
    );
    arena::spawn(world, 1, &[(real.unit("Skitterlings"), by1)], arena::EAST);
    play(world, report, 3, &[]);
    report.check(
        "a lone rival starts taking a held Shrine",
        matches!(world.shrines()[k].taking, Some((1, _))),
    );
    let log = play(world, report, u32::from(CAPTURE_SECS) + 5, &[]);
    report.check(
        "player 1 takes it from player 0",
        world.shrines()[k].holder == Some(1)
            && log.iter().any(|e| {
                matches!(
                    *e,
                    Event::ShrineTaken {
                        by: 1,
                        from: Some(0),
                        ..
                    }
                )
            }),
    );
    // Player 0 comes back: while both stand there, nobody's taking goes on.
    arena::spawn(world, 0, &[(real.ember_line()[0], by0)], arena::EAST);
    play(world, report, 1, &[]);
    let before = world.shrines()[k].taking;
    play(world, report, 3, &[]);
    report.metric(
        "taking while contested",
        format!("{before:?} -> {:?}", world.shrines()[k].taking),
    );
    report.check(
        "a contested Shrine stays its holder's and nobody takes it",
        world.shrines()[k].holder == Some(1)
            && before.is_none()
            && world.shrines()[k].taking.is_none(),
    );
}

/// Player 0 pays the hermit, if the map has one, and is told where the
/// first Tremor opens a minute before anyone's beacon.
fn hermit(real: &Real, report: &mut Report, world: &mut World) -> bool {
    let Some(site) = world
        .sites()
        .iter()
        .find(|s| s.setup.kind == SiteKind::Hermit)
    else {
        report.metric("hermit", "none on this map");
        return false;
    };
    let at = site.setup.at;
    let Some(by) = beside(world, at, TAKE_TILES - 2, 0) else {
        report.check("open ground by the hermit", false);
        return false;
    };
    arena::spawn(world, 0, &[(real.ember_line()[0], by)], arena::EAST);
    let log = play(world, report, 3, &[]);
    report.check(
        "a regiment by the hermit buys the next Tremor's place",
        world.titan().told(0)
            && !world.titan().told(1)
            && log
                .iter()
                .any(|e| matches!(*e, Event::HermitTold { player: 0, .. })),
    );
    let told = log
        .iter()
        .filter(|e| matches!(e, Event::HermitTold { .. }))
        .count();
    play(world, report, 3, &[]);
    report.check(
        "the hermit is paid once a Tremor",
        told == 1 && world.titan().told(0),
    );
    true
}

fn tremor(real: &Real, report: &mut Report, world: &mut World, told: bool) {
    let Some(first) = world.titan().seeps().next() else {
        return;
    };
    let Some(opens) = first.opens else {
        report.check("the first Bloodseep has a Tremor to come", false);
        return;
    };
    report.metric("first Tremor", super::seconds(Some(opens)));
    // A hermit's word shows the site before the beacon, to player 0 only.
    let beacon = opens - BEACON_SECS * SECOND;
    let early = beacon - FORETELL_SECS * SECOND / 2;
    while world.tick_count() < early {
        report.tick(world, &[]);
    }
    if told {
        let now = world.tick_count();
        report.check(
            "the hermit's word shows the site before the beacon, to its buyer only",
            world.beacon_at(now).is_none()
                && world.foretold(0, now).is_some_and(|s| s.at == first.at)
                && world.foretold(1, now).is_none(),
        );
    }
    while world.tick_count() < beacon {
        report.tick(world, &[]);
    }
    report.tick(world, &[]);
    report.check(
        "the beacon stands a minute before the Tremor",
        world
            .beacon_at(world.tick_count())
            .is_some_and(|b| b.at == first.at),
    );
    // A regiment idling on the site.
    let unit = real.ember_line()[0];
    let squatter = arena::spawn(world, 0, &[(unit, first.at)], arena::EAST)[0];
    let mut log = Vec::new();
    while world.tick_count() < opens + 15 * SECOND {
        report.tick(world, &[]);
        log.extend_from_slice(world.events());
    }
    report.check(
        "the Tremor opens the Bloodseep",
        log.iter()
            .any(|e| matches!(*e, Event::BloodseepOpened { seep: 0, .. })),
    );
    let off = world
        .regiments
        .position(squatter)
        .map_or(f32::MAX, |p| tiles(p - first.at));
    report.metric("squatter from the site, tiles", format!("{off:.1}"));
    report.check(
        "a regiment on the site steps off it",
        off >= SEEP_TILES as f32,
    );
    if told {
        report.check(
            "the hermit's word shows nothing long before the next Tremor",
            world.foretold(0, world.tick_count()).is_none(),
        );
    }
    let node = world
        .economy()
        .and_then(|e| e.nodes().find(|n| n.index == first.node));
    report.check(
        "the open Bloodseep is a node with Grub in it",
        node.is_some_and(|n| n.left > 0 && n.at == first.at),
    );
}

fn fog(report: &mut Report, game: &Headless) {
    let land = LandOptions {
        titan: false,
        gut_fog: GutFogLevel::Heavy,
    };
    let mut world = fresh(game, land);
    let start: Vec<FxVec2> = world.gut_fog().banks().iter().map(|b| b.at).collect();
    report.check(
        "heavy Gut Fog has four banks",
        start.len() == usize::from(HEAVY_BANKS),
    );
    report.check(
        "a bank covers its own middle",
        start.iter().all(|&p| world.gut_fog().covers(p)),
    );
    // Long enough for every bank to have set off at least once.
    play(&mut world, report, 6 * 60, &[]);
    let moved = (world.gut_fog().banks().iter().zip(&start))
        .filter(|(b, s)| tiles(b.at - **s) > 2.0)
        .count();
    report.metric("banks moved in 6 minutes", moved);
    report.check("the banks drift", moved >= 1);
    report.check(
        "Titan Events off means no Bloodseeps",
        !world.titan().on() && world.titan().seeps().count() == 0,
    );
}

/// What two computer players did with the Titan Events in one match.
#[derive(Default)]
struct Played {
    shrines: u32,
    words: u32,
    near_seep: u32,
    gathered: u32,
    opened: bool,
}

/// Ember Clans against Brood on the map of `seed`, with minds of `mind`.
fn on_map(real: &Real, seed: u64, mind: u64) -> Headless<'_> {
    let tiles = MapSize::Medium.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, seed);
    Headless::new(real, map, &[Faction::EmberClans, Faction::Brood], mind)
}

/// Two General computer players from the start of a fresh match on the
/// hermit's map and on another: big fights can keep both armies busy
/// through one Tremor, so each check needs one of the two matches.
fn computer_players(report: &mut Report, real: &Real) {
    let mut all = Vec::new();
    for seed in [SEED, OTHER_SEED] {
        all.push(play_match(report, &on_map(real, seed, seed), seed));
    }
    // Whether a General has the Grub to spare for the hermit when one of its
    // regiments has nothing better to do hangs on how the match goes: on his
    // map other Generals get their turn too.
    let mut words = all[0].words;
    for mind in 1..HERMIT_TRIES {
        if words == 0 {
            words = play_match(report, &on_map(real, SEED, SEED + mind), SEED + mind).words;
        }
    }
    report.check(
        "the first Tremor opens a Bloodseep",
        all.iter().all(|p| p.opened),
    );
    report.check(
        "the computer players take Shrines",
        all.iter().all(|p| p.shrines >= 1),
    );
    report.check("the computer players buy the hermit's word", words >= 1);
    report.check(
        "the computer players go to the open Bloodseep",
        all.iter().any(|p| p.near_seep >= 30),
    );
    report.check(
        "the computer players gather from it",
        all.iter().any(|p| p.gathered > 0),
    );
}

fn play_match(report: &mut Report, game: &Headless, seed: u64) -> Played {
    let mut world = fresh(game, LandOptions::TITAN);
    let mut minds = game.minds();
    minds.add(game.mind(0, gc_ai::Difficulty::General, 3, None));
    minds.add(game.mind(1, gc_ai::Difficulty::General, 9, None));
    let mut cmds = Vec::new();
    let mut played = Played::default();
    let mut opened = None;
    for _ in 0..AI_SECS * SECOND {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        for e in world.events() {
            match *e {
                Event::ShrineTaken { by, .. } if by < 2 => played.shrines += 1,
                Event::HermitTold { player, .. } if player < 2 => played.words += 1,
                Event::BloodseepOpened { at, node, .. } => opened = Some((at, node)),
                _ => {}
            }
        }
        // Regiment-seconds of the computer players' armies by the open site.
        if let Some((at, _)) = opened
            && world.tick_count().is_multiple_of(SECOND)
        {
            played.near_seep += (world.regiments.iter())
                .filter(|r| r.owner < 2 && tiles(r.position - at) < 20.0)
                .count() as u32;
        }
    }
    played.opened = opened.is_some();
    played.gathered = (opened)
        .and_then(|(_, node)| {
            let n = world.economy()?.nodes().find(|n| n.index == node)?;
            Some(n.full.saturating_sub(n.left))
        })
        .unwrap_or(0);
    for p in 0..2 {
        let Some(mind) = minds.get(p) else { continue };
        let lines: Vec<String> = (mind.journal().entries())
            .filter(|e| e.tick >= 500 * SECOND)
            .map(|e| {
                format!(
                    "{}:{:02} {}",
                    e.tick / SECOND / 60,
                    e.tick / SECOND % 60,
                    e.text
                )
            })
            .collect();
        report.metric(
            format!("{seed:#x}: player {p}'s journal from 8:20"),
            lines.join(" | "),
        );
    }
    report.metric(
        format!("{seed:#x}: Shrines taken, hermit's words, regiment-seconds by the Bloodseep, Grub gathered from it"),
        format!("{} / {} / {} / {}", played.shrines, played.words, played.near_seep, played.gathered),
    );
    played
}
