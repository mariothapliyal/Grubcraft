//! The Siege golden replay (`replays/conquest-siege-1v1.gcr`): a Siege on
//! the first Conquest map, the Ember Clans attacking the Carrion
//! Concord's fortress (docs/48). Both sides are set out as the lobby sets
//! them (war chest, tier 2, bases, first armies, the defenders' walls and
//! towers), then scripted: the defender lights the beacon at once, the
//! attackers' army marches on the beacon's holding, and the relief army
//! the beacon called comes in at the map's edge and marches its road. On the
//! way both sides call on their war council.
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=conquest-siege-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_data::Faction;
use gc_fixed::Fx;
use gc_replay::{Recorder, Replay};
use gc_sim::council::Move;
use gc_sim::events::Event;
use gc_sim::{Command, PlayerCommand, PlayerId, TICKS_PER_SECOND, World};

use crate::conquest_golden::Kit;
use crate::headless::Real;
use crate::siege_plan;

pub const NAME: &str = "conquest-siege-1v1";
/// One seed for the world and the map.
const SEED: u64 = 7;
const CHOICE: usize = 0;
const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::CarrionConcord];
const ATTACKER: PlayerId = 0;
const DEFENDER: PlayerId = 1;
/// Long enough for the relief to come (six minutes after the beacon is
/// lit) and march a while.
const MINUTES: u32 = 7;
const LIGHT_AT: u32 = 5 * TICKS_PER_SECOND;
const MARCH_AT: u32 = 10 * TICKS_PER_SECOND;
/// When both sides call on their war council: a host each, and a storm of
/// stones and one of arrows by their foremost regiments.
const COUNCIL_AT: u32 = 180 * TICKS_PER_SECOND;

/// Both sides' orders this tick.
fn script(world: &World, kit: &Kit, out: &mut Vec<PlayerCommand>) {
    let t = world.tick_count();
    if t == LIGHT_AT {
        out.push(PlayerCommand {
            player: DEFENDER,
            command: Command::LightBeacon { beacon: 0 },
        });
    }
    let beacon = world.siege_beacons()[0].setup.holding;
    let target = world.holdings()[usize::from(beacon)].at;
    let calls = [
        (ATTACKER, Move::FreshHost),
        (DEFENDER, Move::Townsfolk),
        (ATTACKER, Move::Bombardment),
        (DEFENDER, Move::ArrowStorm),
    ];
    for (k, (player, what)) in calls.into_iter().enumerate() {
        if t == COUNCIL_AT + k as u32 * TICKS_PER_SECOND {
            // Where the player's own foremost regiment stands.
            let at = (world.regiments.iter())
                .filter(|r| r.owner == player && r.unit != kit.worker)
                .map(|r| r.position)
                .min_by_key(|&p| (p - target).length_sq_raw())
                .unwrap_or(target);
            let command = Command::Council {
                what: what as u8,
                at,
            };
            out.push(PlayerCommand { player, command });
        }
    }
    if t == MARCH_AT {
        let army = (world.regiments.iter())
            .filter(|r| r.owner == ATTACKER && r.unit != kit.worker)
            .map(|r| r.handle);
        for regiment in army {
            out.push(PlayerCommand {
                player: ATTACKER,
                command: Command::AttackMove {
                    regiment,
                    target,
                    facing: None,
                    files: 0,
                    pace: Fx::ZERO,
                    brigade: 0,
                },
            });
        }
    }
}

/// Play the script through a recorder.
pub fn record() -> Replay {
    let real = Real::load();
    let (game, plan, mut world, roles) =
        siege_plan::headless_setup(&real, CHOICE, &FACTIONS, 1, SEED);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    let opening = siege_plan::opening(&real.data, &world, &FACTIONS, &roles);
    let stats = rec.tick(&mut world, &opening);
    assert_eq!(
        stats.commands_applied as usize,
        opening.len(),
        "opening refused"
    );
    let kit = Kit::of(&real.data, &real.table, FACTIONS[ATTACKER as usize]);
    let mut out = Vec::new();
    let mut came = 0;
    while world.tick_count() < MINUTES * 60 * TICKS_PER_SECOND {
        out.clear();
        script(&world, &kit, &mut out);
        let stats = rec.tick(&mut world, &out);
        assert_eq!(
            stats.commands_rejected,
            0,
            "at tick {}: {out:?}",
            world.tick_count() - 1
        );
        for e in world.events() {
            if let Event::ReliefCame { regiments, .. } = *e {
                came = regiments;
            }
        }
    }
    assert!(came > 0, "the relief army came");
    let mut replay = rec.finish();
    replay.header.map = Some(CHOICE as u8);
    replay.header.map_maker = Some(gc_map::MAP_MAKER);
    replay.note = format!(
        "{NAME}: Siege recorded from gc_game's siege_golden.rs, seed {SEED}, Conquest map \
         {CHOICE}; Ember Clans attacking the Carrion Concord's fortress: the \
         beacon lit, the attack on its holding, the relief army coming, four moves of the war council; scripted, {MINUTES} minutes"
    );
    replay
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The beacon is lit and its relief army comes.
    #[test]
    fn the_beacon_is_lit_and_its_relief_comes() {
        let replay = record();
        let mut world = replay.new_world();
        let (mut lit, mut came) = (false, 0);
        for t in 0..replay.info().ticks {
            world.tick(replay.commands_at(t));
            for e in world.events() {
                lit |= matches!(e, Event::BeaconLit { by: DEFENDER, .. });
                if let Event::ReliefCame { regiments, .. } = *e {
                    came = regiments;
                }
            }
        }
        assert!(lit, "the defender lit the beacon");
        assert!(came > 0, "its relief army came");
    }
}
