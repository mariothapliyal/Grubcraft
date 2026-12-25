//! "Restage this battle" headless (docs/47-the-reach-lives.md, stage 5), and
//! its golden replay (`replays/restaged-1v1.gcr`): two General computer
//! players play twenty minutes of Conquest at Swift tempo on a grown Medium
//! map with Titan Events on; the chronicle finds its battles; the biggest
//! between the two (not a camp's) is
//! set out again on the same map from the moment Watch opens it, every
//! regiment as it stood (its soldiers, frontage, veteran rank, and a hero's
//! level and items), and two General computer players fight it for three
//! minutes. The golden is the restaged battle only (`SpawnCopy`, replay
//! format 70).
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=restaged-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_ai::{Difficulty, Minds};
use gc_data::Faction;
use gc_match::chronicle::{Battle, Chronicle};
use gc_match::restage;
use gc_replay::{Recorder, Replay};
use gc_sim::{PlayerCommand, TICKS_PER_SECOND, TickStats, Victories, World};
use gc_ui::lobby::{MapSize, Tempo};

use crate::conquest::{self, LandOptions};
use crate::headless::{Headless, Real};

pub const NAME: &str = "restaged-1v1";
pub const SEED: u64 = 0x717c;
pub const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::Brood];
/// How long the Conquest match is played, at most.
pub const SOURCE_MINUTES: u32 = 20;
/// How long the restaged battle is played.
pub const RESTAGED_MINUTES: u32 = 3;

/// The Conquest match the battle comes from, recorded, and its chronicle.
/// Each tick goes through `tick` (a stress report's timer, say).
pub fn source(
    real: &Real,
    mut tick: impl FnMut(&mut dyn FnMut() -> TickStats) -> TickStats,
) -> (Replay, Chronicle) {
    let tiles = MapSize::Medium.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, SEED);
    let game = Headless::new(real, map, &FACTIONS, SEED);
    let plan = game.plan_with(Tempo::Swift, Victories::BOTH, LandOptions::TITAN);
    let mut world = game.world(&plan);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    game.open(&mut world, |w, orders| rec.tick(w, orders));
    let mut minds = game.minds();
    minds.add(game.mind(0, Difficulty::General, 3, None));
    minds.add(game.mind(1, Difficulty::General, 9, None));
    let mut chronicle = Chronicle::new(FACTIONS.len());
    let mut cmds = Vec::new();
    let end = SOURCE_MINUTES * 60 * TICKS_PER_SECOND;
    while world.verdict().is_none() && world.tick_count() < end {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        tick(&mut || rec.tick(&mut world, &cmds));
        chronicle.observe(&world);
    }
    let mut replay = rec.finish();
    replay.header.map = Some(gc_ui::lobby::DEFAULT_CONQUEST_MAP as u8);
    (replay, chronicle)
}

/// The moment to restage battle `battle` of the match `replay` recorded,
/// the orders that set it out again, and the world they go into.
pub fn restaged(replay: &Replay, battle: &Battle) -> (u32, World, Vec<PlayerCommand>) {
    let (at, orders) = restage::fullest(replay, battle, |_| true).expect("never stopped");
    let world = restage::new_world(replay).expect("a Conquest match");
    (at, world, orders)
}

/// Computer players for the restaged battle's `sides`.
pub fn minds(replay: &Replay, sides: &[gc_sim::PlayerId]) -> Minds {
    let map = gc_map::Map::from_ground(replay.map_tiles, &replay.setup().ground);
    let mut minds = Minds::new(gc_match::terrain_view::ai_terrain(&map, &replay.nav));
    for &p in sides {
        let faction = FACTIONS[usize::from(p)];
        minds.add(gc_match::battle::field_mind(
            p,
            faction,
            Difficulty::General,
            SEED,
        ));
    }
    minds
}

/// The first of `battles` in which both players lost soldiers: not a fight
/// with a camp.
pub fn between_players<'a>(battles: &[&'a Battle]) -> Option<&'a Battle> {
    (battles.iter().copied()).find(|b| b.lost[0] > 0 && b.lost[1] > 0)
}

/// The source match, its biggest battle between the players restaged and fought for
/// [`RESTAGED_MINUTES`] by computer players, recorded.
pub fn record() -> Replay {
    let real = Real::load();
    let (source, chronicle) = source(&real, |t| t());
    let battle = (between_players(&chronicle.biggest_battles()).cloned())
        .expect("the players fight each other");
    let (_, mut world, orders) = restaged(&source, &battle);
    let sides = restage::sides(&orders);
    let mut minds = minds(&source, &sides);
    let mut rec = Recorder::new(&source.setup(), &world, String::new());
    {
        let header = rec.header_mut();
        header.players = source.header.players.clone();
        header.map = source.header.map;
        header.restaged = true;
    }
    let stats = rec.tick(&mut world, &orders);
    assert_eq!(stats.commands_rejected, 0, "every copy is set down");
    let mut cmds = Vec::new();
    while world.tick_count() < RESTAGED_MINUTES * 60 * TICKS_PER_SECOND {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        rec.tick(&mut world, &cmds);
    }
    let mut replay = rec.finish();
    replay.note = format!(
        "{NAME}: restaged from gc_game's restage_golden.rs: the biggest battle between its players ({} killed, from {}) \
         of a {SOURCE_MINUTES}-minute Conquest match of two Generals, seed {SEED:#x}, Medium grown \
         map, Swift tempo, Titan Events on; Ember Clans v Brood, {} regiments copied, fought by two \
         Generals for {RESTAGED_MINUTES} minutes",
        battle.killed(),
        battle.watch_from() / TICKS_PER_SECOND,
        orders.len()
    );
    replay
}
