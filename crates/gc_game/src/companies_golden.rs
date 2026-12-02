//! The companies golden replay (`replays/conquest-companies-1v1.gcr`):
//! three minutes of Conquest on a grown Medium map, scripted Ember Clans
//! against a scripted Brood side (docs/47, stage 3, "Mercenary
//! companies"). The host sets a Clans regiment by the company of least
//! honour and two Farmsteads for each side. The Clans hire it
//! (`HireCompany`) and their regiment walks off; a Brood regiment is set
//! down by the company and outbids them (`Outbid`); the company comes
//! over, and the Brood let it go (`DismissCompany`; replay format 68).
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=conquest-companies-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_data::Faction;
use gc_fixed::FxVec2;
use gc_replay::{Recorder, Replay};
use gc_sim::companies::Duty;
use gc_sim::{Command, PlayerCommand, RegimentHandle, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{MapSize, Tempo};

use crate::conquest;
use crate::headless::{Headless, Real};
use crate::stress::arena::{move_to, order};
use crate::stress::camps::{beside, spawn_at};

pub const NAME: &str = "conquest-companies-1v1";
const SEED: u64 = 0xc0b1;
const MINUTES: u32 = 3;
const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::Brood];
/// When the host sets the regiments down.
const RAISE_AT: u32 = 2 * TICKS_PER_SECOND;
/// How long the Brood keep the company before letting it go, ticks.
const KEEP: u32 = 10 * TICKS_PER_SECOND;

/// Where the script has got to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    #[default]
    Raise,
    Hire,
    Approach,
    Outbid,
    Dismiss {
        at: u32,
    },
    Done,
}

/// The script's state: the company it plays with and the Clans' regiment
/// once raised.
#[derive(Default)]
struct Script {
    step: Step,
    company: usize,
    clans: Option<RegimentHandle>,
}

/// Where company `k` stands: its first standing regiment.
fn company_at(world: &World, k: usize) -> FxVec2 {
    let c = &world.companies()[k];
    (c.regiments.iter().flatten())
        .find_map(|&h| world.regiments.position(h))
        .unwrap_or(c.setup.home)
}

/// The regiment of `player`'s raised at the script's start.
fn raised(world: &World, player: u8, unit: u16) -> Option<RegimentHandle> {
    (world.regiments.iter())
        .find(|r| r.owner == player && r.unit == unit && world.company_of(r.handle).is_none())
        .map(|r| r.handle)
}

/// A spot round `home` a Farmstead fits, well apart from those `taken`.
fn farm_spot(world: &World, farm: u16, home: FxVec2, taken: &[(i32, i32)]) -> Option<(i32, i32)> {
    [24, 30, 36, 42].into_iter().find_map(|r| {
        (0..8).find_map(|n| {
            let at = beside(world, home, r, n)?;
            let tile = (at.x.floor_int(), at.y.floor_int());
            let apart = (taken.iter()).all(|t| (t.0 - tile.0).abs().max((t.1 - tile.1).abs()) >= 8);
            (apart && world.can_build(farm, tile, 0).is_ok()).then_some(tile)
        })
    })
}

/// A spot on the map about `r` tiles from `at`, clear of the Farmsteads
/// at `taken`, for a regiment.
fn open_by(world: &World, at: FxVec2, r: i32, taken: &[(i32, i32)]) -> Option<FxVec2> {
    let edge = MapSize::Medium.conquest_tiles() as i32 - 4;
    (0..8).find_map(|n| {
        let p = beside(world, at, r, n)?;
        let (x, y) = (p.x.floor_int(), p.y.floor_int());
        let inside = (4..edge).contains(&x) && (4..edge).contains(&y);
        let clear = (taken.iter()).all(|t| (t.0 + 1 - x).abs().max((t.1 + 1 - y).abs()) >= 6);
        (inside && clear).then_some(p)
    })
}

impl Script {
    /// The script's orders this tick.
    fn orders(&mut self, real: &Real, world: &World, out: &mut Vec<PlayerCommand>) {
        let k = self.company;
        let (clans, brood) = (real.ember_line()[0], real.unit("Skitterlings"));
        let now = world.tick_count();
        match self.step {
            Step::Raise if now == RAISE_AT => {
                let home = company_at(world, k);
                let farm = real.building("Farmstead");
                let mut taken: Vec<(i32, i32)> = Vec::new();
                for p in [0u8, 0, 1, 1] {
                    let tile = farm_spot(world, farm, home, &taken).expect("room for a Farmstead");
                    taken.push(tile);
                    out.push(order(
                        p,
                        Command::SpawnStructure {
                            building: farm,
                            tile: (tile.0 as i16, tile.1 as i16),
                            turn: 0,
                        },
                    ));
                }
                out.push(spawn_at(
                    0,
                    clans,
                    open_by(world, home, 6, &taken).expect("room"),
                ));
                self.step = Step::Hire;
            }
            Step::Raise => {}
            Step::Hire => {
                self.clans = self.clans.or_else(|| raised(world, 0, clans));
                if world.hire_company_check(0, k).is_ok() {
                    out.push(order(0, Command::HireCompany { company: k as u8 }));
                    // The Clans walk off, away from the Brood.
                    let home = company_at(world, k);
                    if let Some(c) = self.clans {
                        let away = open_by(world, home, 36, &[]).expect("room");
                        out.push(move_to(0, c, away));
                    }
                    self.step = Step::Approach;
                }
            }
            Step::Approach => {
                // The Clans gone, the Brood come up beside the company.
                let home = company_at(world, k);
                let gone = (self.clans.and_then(|c| world.regiments.position(c)))
                    .is_none_or(|p| (p - home).length() > gc_fixed::Fx::from_int(30));
                if gone {
                    let near = open_by(world, home, 5, &[]).expect("room");
                    out.push(spawn_at(1, brood, near));
                    self.step = Step::Outbid;
                }
            }
            Step::Outbid => {
                if world.outbid_check(1, k).is_ok() {
                    out.push(order(1, Command::Outbid { company: k as u8 }));
                }
                if matches!(world.companies()[k].duty, Duty::Serving { owner: 1, .. }) {
                    self.step = Step::Dismiss { at: now + KEEP };
                }
            }
            Step::Dismiss { at } if now >= at => {
                out.push(order(1, Command::DismissCompany { company: k as u8 }));
                self.step = Step::Done;
            }
            Step::Dismiss { .. } | Step::Done => {}
        }
    }
}

/// Play the script through a recorder.
pub fn record() -> Replay {
    let real = Real::load();
    let tiles = MapSize::Medium.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, SEED);
    let game = Headless::new(&real, map, &FACTIONS, SEED);
    let mut plan = game.plan(Tempo::Standard, Victories::BOTH);
    plan.start[0] = (3000, 1000);
    plan.start[1] = (3000, 1000);
    let mut world = game.world(&plan);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    game.open(&mut world, |w, orders| rec.tick(w, orders));
    let company = (0..world.companies().len())
        .min_by_key(|&k| world.companies()[k].setup.honour)
        .expect("a Medium map has companies");
    let mut script = Script {
        company,
        ..Script::default()
    };
    let mut out = Vec::new();
    while world.tick_count() < MINUTES * 60 * TICKS_PER_SECOND {
        out.clear();
        script.orders(&real, &world, &mut out);
        let stats = rec.tick(&mut world, &out);
        assert_eq!(
            stats.commands_rejected,
            0,
            "at tick {}: {out:?}",
            world.tick_count() - 1
        );
    }
    assert_eq!(script.step, Step::Done, "hired, outbid and let go");
    assert_eq!(world.companies()[company].duty, Duty::Free);
    let mut replay = rec.finish();
    replay.note = format!(
        "{NAME}: Conquest recorded from gc_game's companies_golden.rs, seed {SEED:#x}, grown \
         {tiles}-tile map; Ember Clans v Brood, scripted: a mercenary company hired by the \
         Clans, outbid by the Brood, comes over and is let go, {MINUTES} minutes"
    );
    replay
}
