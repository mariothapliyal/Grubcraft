//! The frontier golden replay (`replays/conquest-frontier-1v1.gcr`): two
//! minutes of Conquest on a grown Medium map, a scripted Ember Clans side
//! against an idle Brood side (docs/47, stage 3). The host sets a Clans
//! regiment down by each of the map's ruined waystation, Titan scar and
//! lost caravan: the first takes the cache, the second claims the scar,
//! and once the third has found the caravan, the Clans rob it (`Rob`,
//! replay format 67).
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=conquest-frontier-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_data::Faction;
use gc_replay::{Recorder, Replay};
use gc_sim::sites::{SiteKind, TAKE_TILES};
use gc_sim::{Command, PlayerCommand, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{MapSize, Tempo};

use crate::conquest;
use crate::headless::{Headless, Real};
use crate::stress::arena::order;
use crate::stress::camps::{beside, spawn_at};

pub const NAME: &str = "conquest-frontier-1v1";
const SEED: u64 = 0xf207;
const MINUTES: u32 = 2;
const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::Brood];
/// When the host sets the regiments down.
const RAISE_AT: u32 = 2 * TICKS_PER_SECOND;

fn site_of(world: &World, kind: SiteKind) -> usize {
    (world.sites().iter())
        .position(|s| s.setup.kind == kind)
        .unwrap_or_else(|| panic!("the map has a {kind:?}"))
}

/// The script's orders this tick; whether the caravan is robbed yet.
fn script(world: &World, regiment: u16, robbed: &mut bool, out: &mut Vec<PlayerCommand>) {
    let caravan = site_of(world, SiteKind::Caravan);
    if world.tick_count() == RAISE_AT {
        for (kind, k) in [(SiteKind::Waystation, 0), (SiteKind::Scar, 1)] {
            let at = world.sites()[site_of(world, kind)].setup.at;
            let by = beside(world, at, TAKE_TILES - 2, k).expect("room by the site");
            out.push(spawn_at(0, regiment, by));
        }
        let wagon = (world.sites()[caravan].caravan)
            .and_then(|h| world.regiments.position(h))
            .expect("the caravan stands");
        out.push(spawn_at(
            0,
            regiment,
            beside(world, wagon, 4, 2).expect("room by it"),
        ));
        return;
    }
    if !*robbed && world.rob_check(0, caravan).is_ok() {
        out.push(order(
            0,
            Command::Rob {
                site: caravan as u8,
            },
        ));
        *robbed = true;
    }
}

/// Play the script through a recorder.
pub fn record() -> Replay {
    let real = Real::load();
    let tiles = MapSize::Medium.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, SEED);
    let game = Headless::new(&real, map, &FACTIONS, SEED);
    let plan = game.plan_with(
        Tempo::Standard,
        Victories::BOTH,
        // Without Titan Events there is no hermit, so one of each of the
        // other four kinds.
        conquest::LandOptions {
            titan: false,
            ..Default::default()
        },
    );
    let mut world = game.world(&plan);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    game.open(&mut world, |w, orders| rec.tick(w, orders));
    let regiment = real.ember_line()[0];
    let mut robbed = false;
    let mut out = Vec::new();
    while world.tick_count() < MINUTES * 60 * TICKS_PER_SECOND {
        out.clear();
        script(&world, regiment, &mut robbed, &mut out);
        let stats = rec.tick(&mut world, &out);
        assert_eq!(
            stats.commands_rejected,
            0,
            "at tick {}: {out:?}",
            world.tick_count() - 1
        );
    }
    assert!(robbed, "the caravan was robbed");
    for kind in [SiteKind::Waystation, SiteKind::Scar] {
        assert_eq!(
            world.sites()[site_of(&world, kind)].taken,
            Some(0),
            "the {kind:?} was taken"
        );
    }
    let mut replay = rec.finish();
    replay.note = format!(
        "{NAME}: Conquest recorded from gc_game's frontier_golden.rs, seed {SEED:#x}, grown \
         {tiles}-tile map; Ember Clans v Brood, scripted: a waystation's cache taken, a Titan \
         scar claimed, a lost caravan found and robbed, {MINUTES} minutes"
    );
    replay
}
