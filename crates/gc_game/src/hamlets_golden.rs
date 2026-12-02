//! The hamlets golden replay (`replays/conquest-hamlets-1v1.gcr`): four
//! minutes of Conquest on a grown map between a scripted Ember Clans side
//! and an idle Brood side (docs/47, stage 2). The host sets a Clans worker
//! down by the Village nearest the Clans' start and three regiments by
//! another Village. Once the worker has met its Village it buys Marrow
//! three times and sells it once there (`Barter`, replay format 65), and
//! the Clans give the Village a gift (`Gift`). Then the three regiments
//! attack the other Village's guard, hold its green and sack it.
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=conquest-hamlets-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_data::Faction;
use gc_fixed::{Angle, FxVec2};
use gc_replay::{Recorder, Replay};
use gc_sim::hamlets::HamletKind;
use gc_sim::{
    Command, PlayerCommand, PlayerId, RegimentHandle, TICKS_PER_SECOND, UnitId, Victories, World,
};
use gc_ui::lobby::Tempo;

use crate::conquest;
use crate::headless::{Headless, Real};
use crate::stress::camps::beside;

pub const NAME: &str = "conquest-hamlets-1v1";
const SEED: u64 = 0xca4b;
const TILES: u32 = 384;
const MINUTES: u32 = 4;
const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::Brood];
/// When the host sets the worker and the raiders down.
const RAISE_AT: u32 = 2 * TICKS_PER_SECOND;
/// When the raiders are sent in.
const RAID_AT: u32 = 40 * TICKS_PER_SECOND;
/// What each side opens with, Grub and Marrow.
const STORES: (u32, u32) = (3000, 800);

struct Script {
    worker: UnitId,
    raiders: [UnitId; 3],
    /// The Village the Clans trade at, and the one they raid.
    market: usize,
    prey: usize,
    /// The Clans' worker, once set down.
    trader: Option<RegimentHandle>,
    /// Lots bought, sold and given so far.
    deals: u8,
    /// When the next deal is tried.
    next_deal: u32,
    /// Whether the raid is ordered, and whether the green is being held.
    raiding: bool,
    holding: bool,
}

/// The order of the deals: three buys, a sale, then a gift.
const DEALS: u8 = 5;

impl Script {
    fn tick(&mut self, world: &World, out: &mut Vec<PlayerCommand>) {
        let t = world.tick_count();
        let order = |player: PlayerId, command| PlayerCommand { player, command };
        let view = |k: usize| world.hamlets().nth(k).expect("hamlet");
        if t == RAISE_AT {
            let at = beside(world, view(self.market).at, 5, 0).expect("room by the market");
            out.push(order(0, spawn(self.worker, at)));
            for (n, &unit) in self.raiders.iter().enumerate() {
                let at = beside(world, view(self.prey).at, 16 + 6 * n as i32, 2)
                    .expect("room by the prey");
                out.push(order(0, spawn(unit, at)));
            }
            return;
        }
        if t > RAISE_AT && self.trader.is_none() {
            self.trader = (world.regiments.iter())
                .find(|r| r.owner == 0 && r.unit == self.worker)
                .map(|r| r.handle);
            // The worker walks over to the market's middle.
            if let Some(regiment) = self.trader {
                out.push(order(
                    0,
                    Command::MoveTo {
                        regiment,
                        target: view(self.market).at,
                        facing: None,
                        files: 0,
                        brigade: 0,
                        pace: gc_fixed::Fx::ZERO,
                    },
                ));
            }
        }
        // The market: a deal every three seconds.
        // Dealt only when the market answers yes (once the worker has met
        // it and stands within reach).
        let ready = |trader| match self.deals {
            0..=3 => (world.barter_check(0, trader, self.market, self.deals < 3)).is_ok(),
            _ => world.gift_check(0, self.market, 2).is_ok(),
        };
        if let Some(trader) = self.trader
            && self.deals < DEALS
            && t >= self.next_deal
            && ready(trader)
        {
            let k = self.market as u8;
            out.push(order(
                0,
                match self.deals {
                    0..=2 => Command::Barter {
                        trader,
                        hamlet: k,
                        buy: true,
                    },
                    3 => Command::Barter {
                        trader,
                        hamlet: k,
                        buy: false,
                    },
                    _ => Command::Gift { hamlet: k, lots: 2 },
                },
            ));
            self.deals += 1;
            self.next_deal = t + 3 * TICKS_PER_SECOND;
        }
        // The raid: the guard is attacked, then the green is held.
        let raiders: Vec<_> = (world.regiments.iter())
            .filter(|r| r.owner == 0 && self.raiders.contains(&r.unit))
            .map(|r| r.handle)
            .collect();
        let prey = view(self.prey);
        if t == RAID_AT
            && let Some(guard) = prey.garrison
        {
            self.raiding = true;
            for &regiment in &raiders {
                out.push(order(
                    0,
                    Command::Attack {
                        regiment,
                        target: guard,
                    },
                ));
            }
        }
        let guard_gone = prey
            .garrison
            .is_none_or(|g| world.regiments.get(g).is_none());
        if self.raiding && !self.holding && guard_gone && !prey.ruined {
            self.holding = true;
            for &regiment in &raiders {
                out.push(order(
                    0,
                    Command::MoveTo {
                        regiment,
                        target: prey.at,
                        facing: None,
                        files: 0,
                        brigade: 0,
                        pace: gc_fixed::Fx::ZERO,
                    },
                ));
            }
        }
    }
}

fn spawn(unit: UnitId, position: FxVec2) -> Command {
    Command::SpawnRegiment {
        unit,
        position,
        facing: Angle(0),
    }
}

/// Play the script through a recorder.
pub fn record() -> Replay {
    let real = Real::load();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, TILES, SEED);
    let game = Headless::new(&real, map, &FACTIONS, SEED);
    let mut plan = game.plan(Tempo::Standard, Victories::default());
    plan.start[0] = STORES;
    plan.start[1] = STORES;
    let mut world = game.world(&plan);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    game.open(&mut world, |w, orders| rec.tick(w, orders));
    let home = game.map.starts()[0];
    let home = FxVec2::from_ints(home.0, home.1);
    let mut villages: Vec<_> = (world.hamlets().enumerate())
        .filter(|(_, h)| h.kind == HamletKind::Village)
        .map(|(k, h)| (k, (h.at - home).length_sq_raw()))
        .collect();
    villages.sort_by_key(|&(k, d)| (d, k));
    assert!(villages.len() >= 2, "the map has two Villages");
    let mut script = Script {
        worker: real.unit("Hands"),
        raiders: [
            real.unit("Mounted Samurai"),
            real.unit("Yari Ashigaru"),
            real.unit("Yari Ashigaru"),
        ],
        market: villages[0].0,
        prey: villages[1].0,
        trader: None,
        deals: 0,
        next_deal: 0,
        raiding: false,
        holding: false,
    };
    let mut out = Vec::new();
    while world.tick_count() < MINUTES * 60 * TICKS_PER_SECOND {
        out.clear();
        script.tick(&world, &mut out);
        let stats = rec.tick(&mut world, &out);
        assert_eq!(
            stats.commands_rejected,
            0,
            "at tick {}: {out:?}",
            world.tick_count() - 1
        );
    }
    assert_eq!(script.deals, DEALS, "the worker met its market and dealt");
    assert!(
        world.hamlets().nth(script.prey).is_some_and(|h| h.ruined),
        "the raided Village was sacked"
    );
    let mut replay = rec.finish();
    replay.note = format!(
        "{NAME}: Conquest recorded from gc_game's hamlets_golden.rs, seed {SEED:#x}, grown \
         {TILES}-tile map; Ember Clans v Brood, scripted: a worker buys and sells Marrow at a \
         Village and the Clans give it a gift, three regiments sack another Village, \
         {MINUTES} minutes"
    );
    replay
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The worker trades and gives a gift, and the raid sacks its Village.
    #[test]
    fn the_clans_trade_give_and_sack() {
        use gc_sim::events::Event;
        let replay = record();
        let mut world = replay.new_world();
        let mut sacked = false;
        for t in 0..replay.info().ticks {
            world.tick(replay.commands_at(t));
            sacked |=
                (world.events().iter()).any(|e| matches!(e, Event::HamletSacked { by: 0, .. }));
        }
        assert!(sacked);
    }
}
