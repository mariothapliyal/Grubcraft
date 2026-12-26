//! The Titan golden replay (`replays/conquest-titan-1v1.gcr`): ten minutes
//! of Conquest at Swift tempo on a grown Medium map with Titan Events on and
//! light Gut Fog, a scripted Ember Clans side against an idle Brood side
//! (docs/47, stage 4). The host sets a Clans regiment down by the Shrine
//! nearest the Clans and one by the hermit's hollow (which takes the Shrine
//! and buys the first Tremor's place), and a Brood regiment on the first
//! Bloodseep site before its Tremor, which steps off it when it opens at
//! 9:00. Heartbeats, the beacon and the fog banks' drift all play out in
//! the hashes (replay format 69).
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=conquest-titan-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_data::Faction;
use gc_replay::{Recorder, Replay};
use gc_sim::gut_fog::GutFogLevel;
use gc_sim::sites::{SiteKind, TAKE_TILES};
use gc_sim::titan::SEEP_TILES;
use gc_sim::{PlayerCommand, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{MapSize, Tempo};

use crate::conquest::{self, LandOptions};
use crate::headless::{Headless, Real};
use crate::stress::camps::{beside, spawn_at};

pub const NAME: &str = "conquest-titan-1v1";
/// A map with a hermit's hollow among its sites.
const SEED: u64 = 0x7175;
const MINUTES: u32 = 10;
const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::Brood];
/// When the host sets the Clans regiments down.
const RAISE_AT: u32 = 2 * TICKS_PER_SECOND;
/// When it sets the Brood regiment on the first Bloodseep site.
const SQUAT_AT: u32 = 8 * 60 * TICKS_PER_SECOND;

/// The Shrine nearest the Clans' start.
fn near_shrine(world: &World) -> usize {
    let home = (world.regiments.iter())
        .find(|r| r.owner == 0)
        .expect("the Clans have workers")
        .position;
    (world.shrines().iter().enumerate())
        .min_by_key(|(_, s)| (s.at - home).length().raw())
        .map(|(k, _)| k)
        .expect("the map has Shrines")
}

/// The script's orders this tick.
fn script(world: &World, real: &Real, out: &mut Vec<PlayerCommand>) {
    let regiment = real.ember_line()[0];
    if world.tick_count() == RAISE_AT {
        let shrine = world.shrines()[near_shrine(world)].at;
        let by = beside(world, shrine, 3, 0).expect("room by the Shrine");
        out.push(spawn_at(0, regiment, by));
        let hermit = (world.sites().iter())
            .find(|s| s.setup.kind == SiteKind::Hermit)
            .expect("the map has a hermit")
            .setup
            .at;
        let by = beside(world, hermit, TAKE_TILES - 2, 0).expect("room by the hermit");
        out.push(spawn_at(0, regiment, by));
    }
    if world.tick_count() == SQUAT_AT {
        let seep = world.titan().seeps().next().expect("a Bloodseep site").at;
        out.push(spawn_at(1, real.unit("Skitterlings"), seep));
    }
}

/// Play the script through a recorder.
pub fn record() -> Replay {
    let real = Real::load();
    let tiles = MapSize::Medium.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, SEED);
    let game = Headless::new(&real, map, &FACTIONS, SEED);
    let land = LandOptions {
        titan: true,
        gut_fog: GutFogLevel::Light,
        omen: None,
    };
    let plan = game.plan_with(Tempo::Swift, Victories::BOTH, land);
    let mut world = game.world(&plan);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    game.open(&mut world, |w, orders| rec.tick(w, orders));
    let mut told = false;
    let mut out = Vec::new();
    while world.tick_count() < MINUTES * 60 * TICKS_PER_SECOND {
        out.clear();
        script(&world, &real, &mut out);
        let stats = rec.tick(&mut world, &out);
        assert_eq!(
            stats.commands_rejected,
            0,
            "at tick {}: {out:?}",
            world.tick_count() - 1
        );
        told |= world.titan().told(0);
    }
    assert_eq!(
        world.shrines()[near_shrine(&world)].holder,
        Some(0),
        "the Clans took the Shrine"
    );
    assert!(told, "the hermit told the Clans");
    let first = world.titan().seeps().next().expect("a Bloodseep site");
    assert!(first.open, "the first Tremor opened its Bloodseep");
    let squatter = (world.regiments.iter())
        .filter(|r| r.owner == 1)
        .map(|r| (r.position - first.at).length())
        .min();
    assert!(
        squatter.is_none_or(|d| d >= gc_fixed::Fx::from_int(SEEP_TILES)),
        "the Brood regiment stepped off the site"
    );
    let mut replay = rec.finish();
    replay.note = format!(
        "{NAME}: Conquest recorded from gc_game's titan_golden.rs, seed {SEED:#x}, grown \
         {tiles}-tile map, Swift tempo, Titan Events on, light Gut Fog; Ember Clans v Brood, \
         scripted: a Shrine taken, the hermit paid, a Brood regiment stepping off the first \
         Bloodseep as it opens, {MINUTES} minutes"
    );
    replay
}
