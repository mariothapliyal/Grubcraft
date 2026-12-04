//! The dam golden replay (`replays/conquest-dam-1v1.gcr`): Conquest on
//! grown land with a river by the first start, two scripted Clans sides
//! (docs/39-water-engine.md, section 10). The first raises its hall to
//! tier 2, then two of its workers draw a Stone Weir across the river near
//! its hall (a DrawLine order); the reservoir fills, and once a third full
//! the spillway is opened (a Spillway order), then shut again when it has
//! drained. Then the second side's soldiers hack at a tile of the dam over
//! the river until it breaks.
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=conquest-dam-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_data::Faction;
use gc_replay::{Recorder, Replay};
use gc_sim::rivers::dams::DAM_CREST;
use gc_sim::structures::Role;
use gc_sim::{Command, PlayerCommand, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::Tempo;

use crate::conquest;
use crate::conquest_golden::{Kit, regiments_of};
use crate::headless::{Headless, Real};

pub const NAME: &str = "conquest-dam-1v1";
/// A grown map with a ford 30 tiles from the first start, toward the
/// second (as `river_ai`'s dam test). One seed for the world and the map.
const SEED: u64 = 11;
const MINUTES: u32 = 9;
const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::EmberClans];
/// The first side's stores: enough for tier 2 and the dam at once.
const STORES: (u32, u32) = (2_000, 600);
/// The dam's line, bank to bank, and its walkway (standard, 4 deep): where
/// a General drew one on this map.
const DAM: ((i32, i32), (i32, i32)) = ((63, 99), (63, 104));
const WIDTH: u8 = 4;
/// The tile of it over the river the second side hacks at, and where its
/// soldiers are put down beside it, on the bank.
const HACKED: (i32, i32) = (63, 101);
/// How many regiments hack at the dam, and how far from the hacked tile
/// they are set down, tiles.
const HACKERS: usize = 3;
/// How far from the dam no neutral camp, site or company is set, tiles.
const CLEAR_TILES: i32 = 30;
const HACK_RING: core::ops::RangeInclusive<i32> = 3..=7;
/// When the hall is raised, and when the hackers come.
const RAISE_AT: u32 = 2 * TICKS_PER_SECOND;
const HACK_AT: u32 = 6 * 60 * TICKS_PER_SECOND;

/// The map: grown land at the smallest Conquest size.
fn map() -> gc_map::Map {
    conquest::make_map(GROWN, 0, SEED)
}

const GROWN: usize = gc_map::SHIPPED.len() + 1 + gc_map::wilds::Wildness::ALL.len();

/// What the script has done so far.
#[derive(Default)]
struct Script {
    drawn: bool,
    opened: bool,
    shut: bool,
    hackers: Vec<gc_sim::RegimentHandle>,
}

impl Script {
    /// Both sides' orders this tick.
    fn orders(&mut self, world: &World, kit: &Kit, real: &Real, out: &mut Vec<PlayerCommand>) {
        let t = world.tick_count();
        let st = world.structures().expect("Conquest");
        let order = |player, command| PlayerCommand { player, command };
        if t == RAISE_AT {
            let hall = (st.iter())
                .find(|v| {
                    v.owner == 0 && st.buildings()[usize::from(v.building)].role == Role::Main
                })
                .expect("a hall");
            out.push(order(
                0,
                Command::Upgrade {
                    structure: hall.handle,
                },
            ));
        }
        let tier2 = (st.iter()).any(|v| {
            v.owner == 0
                && v.finished()
                && st.buildings()[usize::from(v.building)].tier >= 2
                && st.buildings()[usize::from(v.building)].role == Role::Main
        });
        if !self.drawn && tier2 {
            self.drawn = true;
            let (a, b) = DAM;
            // The worker nearest the bank the dam starts from.
            let start = tile_middle(a.0, a.1);
            let mut crew = regiments_of(world, 0, kit.worker);
            crew.sort_by_key(|&h| {
                let p = world.regiments.get(h).expect("a worker").position;
                ((p - start).length_sq_raw(), h.index)
            });
            let path = gc_sim::drawn::DrawnPath::straight(a, b);
            out.push(order(
                0,
                Command::DrawLine {
                    regiment: crew.first().copied(),
                    building: real.building("Stone Weir"),
                    path,
                    width: WIDTH,
                },
            ));
        }
        let rivers = world.flood().rivers();
        if let Some(d) = rivers.dams().first() {
            let level = rivers.dam_level(0);
            let tile = d.tiles()[0];
            if !self.opened && level >= DAM_CREST / 3 + DAM_CREST / 10 {
                self.opened = true;
                out.push(order(
                    0,
                    Command::Spillway {
                        structure: tile,
                        open: true,
                    },
                ));
            } else if self.opened && !self.shut && d.open() && level < DAM_CREST / 6 {
                self.shut = true;
                out.push(order(
                    0,
                    Command::Spillway {
                        structure: tile,
                        open: false,
                    },
                ));
            }
        }
        if t == HACK_AT {
            for at in hackers_at(world) {
                out.push(order(
                    1,
                    Command::SpawnRegiment {
                        unit: kit.fighter,
                        position: at,
                        facing: gc_sim::scenario::NORTH,
                    },
                ));
            }
        }
        // Once the hackers see the tile (sight is worked out a moment
        // after they are set down).
        if t > HACK_AT && self.hackers.is_empty() {
            let target = (st.iter())
                .find(|v| v.tile == HACKED && v.seen_by(1))
                .map(|v| v.handle);
            if let Some(structure) = target {
                self.hackers = regiments_of(world, 1, kit.fighter);
                for &regiment in &self.hackers {
                    out.push(order(
                        1,
                        Command::AttackStructure {
                            regiment,
                            structure,
                        },
                    ));
                }
            }
        }
    }
}

/// Play the script through a recorder.
pub fn record() -> Replay {
    let real = Real::load();
    let game = Headless::new(&real, map(), &FACTIONS, SEED);
    let mut plan = game.plan(Tempo::Swift, Victories::BOTH);
    plan.start[0] = STORES;
    // No camp, site or company near the dam: their guards would shoot the
    // workers before the walkway is up.
    let dam = tile_middle(DAM.0.0, DAM.0.1);
    let clear = |at: gc_fixed::FxVec2| (at - dam).length() > gc_fixed::Fx::from_int(CLEAR_TILES);
    plan.camps.retain(|c| clear(c.at));
    plan.sites.retain(|c| clear(c.at));
    plan.companies.retain(|c| clear(c.home));
    let mut world = game.world(&plan);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    game.open(&mut world, |w, orders| rec.tick(w, orders));
    let kit = Kit::of(&real.data, &real.table, FACTIONS[0]);
    let mut script = Script::default();
    let mut out = Vec::new();
    while world.tick_count() < MINUTES * 60 * TICKS_PER_SECOND {
        out.clear();
        script.orders(&world, &kit, &real, &mut out);
        let stats = rec.tick(&mut world, &out);
        assert_eq!(
            stats.commands_rejected,
            0,
            "at tick {}: {out:?}",
            world.tick_count() - 1
        );
    }
    let mut replay = rec.finish();
    replay.header.map = Some(GROWN as u8);
    replay.header.map_maker = Some(gc_map::MAP_MAKER);
    replay.note = format!(
        "{NAME}: Conquest recorded from gc_game's dam_golden.rs, seed {SEED}, grown land; Clans v Clans: a dam drawn, filled, its spillway opened and shut, then broken; scripted, {MINUTES} minutes"
    );
    replay
}

/// Where the hackers are set down: tile middles a soldier can stand on,
/// round [`HACKED`] and at least 3 tiles apart, nearest first.
fn hackers_at(world: &World) -> Vec<gc_fixed::FxVec2> {
    let mut ring: Vec<(i32, (i32, i32))> = Vec::new();
    for dy in -*HACK_RING.end()..=*HACK_RING.end() {
        for dx in -*HACK_RING.end()..=*HACK_RING.end() {
            let d = dx.abs().max(dy.abs());
            if HACK_RING.contains(&d) {
                ring.push((d, (HACKED.0 + dx, HACKED.1 + dy)));
            }
        }
    }
    ring.sort_unstable();
    let mut picked: Vec<(i32, i32)> = Vec::new();
    for (_, (x, y)) in ring {
        let apart = (picked.iter()).all(|q| (q.0 - x).abs().max((q.1 - y).abs()) >= 3);
        if apart && world.nav().standable(1, tile_middle(x, y)) {
            picked.push((x, y));
            if picked.len() == HACKERS {
                break;
            }
        }
    }
    (picked.into_iter())
        .map(|(x, y)| tile_middle(x, y))
        .collect()
}

/// The middle of tile `(x, y)`.
fn tile_middle(x: i32, y: i32) -> gc_fixed::FxVec2 {
    use gc_fixed::{Fx, FxVec2};
    FxVec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dam is drawn, holds, lets its spillway go, and is broken.
    #[test]
    fn a_dam_is_drawn_filled_spilled_and_broken() {
        let replay = record();
        let mut world = replay.new_world();
        let (mut held, mut spilled, mut burst) = (false, false, false);
        for t in 0..replay.info().ticks {
            world.tick(replay.commands_at(t));
            held |= world
                .flood()
                .rivers()
                .dams()
                .iter()
                .any(gc_sim::rivers::dams::Dam::holding);
            for e in world.events() {
                spilled |= matches!(e, gc_sim::events::Event::Spillway { .. });
                burst |= matches!(e, gc_sim::events::Event::DamBurst { .. });
            }
        }
        assert!(held, "the dam held");
        assert!(spilled, "its spillway let a flood go");
        assert!(burst, "and it was broken");
    }
}
