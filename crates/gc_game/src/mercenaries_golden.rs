//! The mercenaries golden replay (`replays/conquest-mercenaries-1v1.gcr`):
//! three minutes of Conquest on a grown Medium map between a scripted
//! Ember Clans side and an idle Brood side (docs/47, stage 2b). The host
//! sets a Clans regiment, the Daimyo and two Farmsteads (for supply) down
//! by the map's Bazaar (or a Town). Once the Clans have met it, they hire Militia and Slingers there
//! (`Hire`, replay format 66), buy a rumour of the ground beyond it
//! (`Rumour`), the Daimyo buys an item from its shop (`BuyItem`), and at
//! 1:30 the Militia are dismissed (`Dismiss`).
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=conquest-mercenaries-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_data::Faction;
use gc_replay::{Recorder, Replay};
use gc_sim::events::Event;
use gc_sim::hamlets::{HamletKind, Hire};
use gc_sim::{Command, PlayerCommand, RegimentHandle, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{MapSize, Tempo};

use crate::conquest;
use crate::headless::{Headless, Real};
use crate::stress::arena::order;
use crate::stress::camps::{beside, hero_at, spawn_at};

pub const NAME: &str = "conquest-mercenaries-1v1";
const SEED: u64 = 0x6e7c;
const MINUTES: u32 = 3;
const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::Brood];
/// When the host sets the regiment and the hero down.
const RAISE_AT: u32 = 2 * TICKS_PER_SECOND;
/// When the Militia are dismissed.
const DISMISS_AT: u32 = 90 * TICKS_PER_SECOND;
/// What each side opens with, Grub and Marrow.
const STORES: (u32, u32) = (3000, 800);

/// The steps of the script, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Militia,
    Slingers,
    Rumour,
    Item,
    Dismiss,
    Done,
}

struct Script {
    hamlet: usize,
    regiment: u16,
    hero: u16,
    farm: u16,
    step: Step,
    /// The Militia, once hired.
    militia: Option<RegimentHandle>,
    /// When the next step is tried.
    next: u32,
}

impl Script {
    fn tick(&mut self, world: &World, out: &mut Vec<PlayerCommand>) {
        let t = world.tick_count();
        let k = self.hamlet;
        let at = world.hamlets().nth(k).expect("hamlet").at;
        if t == RAISE_AT {
            let by = beside(world, at, 7, 0).expect("room by the green");
            let hero = beside(world, at, 5, 4).expect("room for the hero");
            out.push(spawn_at(0, self.regiment, by));
            out.push(hero_at(0, self.hero, hero));
            // Two Farmsteads, for the mercenaries' supply.
            for n in [0, 2] {
                let p = beside(world, at, 26, n).expect("room for a Farmstead");
                out.push(order(
                    0,
                    Command::SpawnStructure {
                        building: self.farm,
                        tile: (p.x.floor_int() as i16, p.y.floor_int() as i16),
                        turn: 0,
                    },
                ));
            }
            return;
        }
        for e in world.events() {
            if let Event::Hired {
                owner: 0,
                regiment,
                kind: Hire::Militia,
                ..
            } = *e
            {
                self.militia = Some(regiment);
            }
        }
        if t <= RAISE_AT || t < self.next {
            return;
        }
        let hero = (world.heroes().find(|h| h.owner == 0)).and_then(|h| h.regiment);
        let beyond = beside(world, at, 40, 2).unwrap_or(at);
        // Each step only once the hamlet says yes.
        let command = match self.step {
            Step::Militia | Step::Slingers => {
                let kind = if self.step == Step::Militia {
                    Hire::Militia
                } else {
                    Hire::Slingers
                };
                (world.hire_check(0, k, kind).is_ok()).then_some(Command::Hire {
                    hamlet: k as u8,
                    kind: kind as u8,
                })
            }
            Step::Rumour => (world.rumour_check(0, k, beyond).is_ok()).then_some(Command::Rumour {
                hamlet: k as u8,
                at: beyond,
            }),
            Step::Item => hero.and_then(|hero| {
                let (_, stock) = world.stall(k)?;
                let slot = (0..stock.len()).find(|&s| world.buy_check(0, hero, k, s).is_ok())?;
                Some(Command::BuyItem {
                    hero,
                    hamlet: k as u8,
                    slot: slot as u8,
                })
            }),
            Step::Dismiss => self
                .militia
                .filter(|&m| t >= DISMISS_AT && world.dismiss_check(0, m))
                .map(|regiment| Command::Dismiss { regiment }),
            Step::Done => None,
        };
        if let Some(c) = command {
            out.push(order(0, c));
            self.step = match self.step {
                Step::Militia => Step::Slingers,
                Step::Slingers => Step::Rumour,
                Step::Rumour => Step::Item,
                Step::Item => Step::Dismiss,
                Step::Dismiss | Step::Done => Step::Done,
            };
            self.next = t + 2 * TICKS_PER_SECOND;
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
    plan.start[0] = STORES;
    plan.start[1] = STORES;
    let mut world = game.world(&plan);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    game.open(&mut world, |w, orders| rec.tick(w, orders));
    let find = |kind| world.hamlets().position(|h| h.kind == kind);
    let hamlet = find(HamletKind::Bazaar)
        .or(find(HamletKind::Town))
        .expect("the map has a Town or a Bazaar");
    let mut script = Script {
        hamlet,
        regiment: real.ember_line()[0],
        hero: real.unit("The Daimyo"),
        farm: real.building("Farmstead"),
        step: Step::Militia,
        militia: None,
        next: 0,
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
    assert_eq!(
        script.step,
        Step::Done,
        "every step of the script was taken"
    );
    let mut replay = rec.finish();
    replay.note = format!(
        "{NAME}: Conquest recorded from gc_game's mercenaries_golden.rs, seed {SEED:#x}, grown \
         {tiles}-tile map; Ember Clans v Brood, scripted: Militia and Slingers hired at a hamlet, \
         a rumour bought, the Daimyo buys an item, the Militia dismissed, {MINUTES} minutes"
    );
    replay
}
