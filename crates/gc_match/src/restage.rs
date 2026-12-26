//! "Restage this battle" (docs/47-the-reach-lives.md, stage 5): from a
//! Conquest match's recording, the players' regiments that fought one of
//! its battles, copied as they stood when it began (soldiers, frontage,
//! veteran rank, and each hero's level and items; creeps and hamlet
//! garrisons left out), and a fresh battle on the same map with only those
//! armies.
//!
//! The new battle is an ordinary match without buildings, played on the
//! Conquest match's unit table and hero table (so its troops and heroes are
//! the same ones, not the Field Battle's), and set up by its first turn's
//! [`Command::SpawnCopy`] orders, so it records and plays back like any
//! other match.

use gc_ai::perception::v2;
use gc_replay::Replay;
use gc_sim::{Command, MAX_PARTIES, PlayerCommand, PlayerId, RegimentHandle, World};

use crate::chronicle::Battle;

/// Regiments within this many tiles beyond a battle's reach when it began
/// are copied too: an army standing by is part of the battle.
pub const STANDING_BY_TILES: f32 = 12.0;

/// The moment to restage `battle` of the match `replay` recorded, and the
/// orders that set its armies out as they stood then ([`copy_battle`]): of
/// each second from when Watch opens it to its last death with the most
/// teams there (a long camp fight can be over before the enemy comes),
/// the one when their regiments that fought it had the most soldiers on
/// the field near it (an army that came late is in the fight then). Ties
/// go to the earliest. One pass over the recording, on which `go_on` is asked
/// at every tick; `None` once it says no.
pub fn fullest(
    replay: &Replay,
    battle: &Battle,
    mut go_on: impl FnMut(u32) -> bool,
) -> Option<(u32, Vec<PlayerCommand>)> {
    let from = battle.watch_from().min(replay.ticks);
    let mut world = replay.new_world();
    let near = battle.reach + STANDING_BY_TILES;
    let players = replay.teams.len();
    let (mut best, mut most, mut orders) = (from, (0, 0), Vec::new());
    let second = gc_sim::TICKS_PER_SECOND;
    loop {
        let now = world.tick_count();
        if !go_on(now) {
            return None;
        }
        if now >= from && (now - from).is_multiple_of(second) {
            let mut soldiers = [0u32; MAX_PARTIES];
            for r in (world.regiments.iter())
                .filter(|r| battle.regiments.contains(&r.handle) && !world.is_worker(r.handle))
                .filter(|r| v2(r.position).distance(battle.centre) <= near)
            {
                soldiers[usize::from(r.owner)] += u32::from(r.models);
            }
            let there = &soldiers[..players.min(MAX_PARTIES)];
            let mut teams: Vec<u8> = (there.iter().zip(&replay.teams))
                .filter(|&(&n, _)| n > 0)
                .map(|(_, &team)| team)
                .collect();
            teams.sort_unstable();
            teams.dedup();
            let sides = teams.len();
            let full = (sides, there.iter().sum::<u32>());
            if full > most {
                (best, most) = (now, full);
                orders = copy_battle(&world, players, battle);
            }
        }
        if now >= battle.last.min(replay.ticks) {
            return Some((best, orders));
        }
        world.tick(replay.commands_at(now));
    }
}

/// The orders that put the armies of battle `battle` of the match `world`
/// shows on a fresh field: each of
/// the `players`' regiments that fought in it, or stood within
/// [`STANDING_BY_TILES`] of where it was fought, as it stands now. Workers
/// are left out, and so is every world party (creeps, Grubfolk).
pub fn copy_battle(world: &World, players: usize, battle: &Battle) -> Vec<PlayerCommand> {
    let players = players.min(MAX_PARTIES);
    let near = battle.reach + STANDING_BY_TILES;
    let fought = |h: RegimentHandle| battle.regiments.contains(&h);
    let mut out = Vec::new();
    for r in world.regiments.iter() {
        if usize::from(r.owner) >= players || world.is_worker(r.handle) || r.models == 0 {
            continue;
        }
        let at = v2(r.position);
        if !fought(r.handle) && at.distance(battle.centre) > near {
            continue;
        }
        let hero = world.hero_of(r.handle);
        out.push(PlayerCommand {
            player: r.owner,
            command: Command::SpawnCopy {
                unit: r.unit,
                position: r.position,
                facing: r.facing,
                files: r.files,
                models: r.models,
                rank: r.rank,
                lore: r.lore,
                level: hero.map_or(0, |h| h.level),
                items: hero.map_or([None; gc_sim::items::SLOTS], |h| h.items),
            },
        });
    }
    out
}

/// The parties with a regiment in `orders`.
pub fn sides(orders: &[PlayerCommand]) -> Vec<PlayerId> {
    let mut sides: Vec<PlayerId> = orders.iter().map(|o| o.player).collect();
    sides.sort_unstable();
    sides.dedup();
    sides
}

/// A fresh world for a battle restaged from the Conquest match `replay`:
/// its map, unit table, sides and sky, no buildings or economy, and the
/// Conquest match's hero table for its heroes. `None` for a recording that
/// is no Conquest match.
pub fn new_world(replay: &Replay) -> Option<World> {
    let conquest = replay.conquest.as_ref()?;
    let mut world = World::new(&replay.setup());
    world.field_roster(&conquest.units);
    Some(world)
}
