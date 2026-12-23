//! Creep camps in real use (docs/47-the-reach-lives.md, stage 1), on a
//! real grown Conquest map and the real game data.
//!
//! - **Passing by.** Six regiments march past the camp nearest the map's
//!   middle, at the aggro radius and a few tiles more: it sleeps on.
//! - **Pulled three times.** Mounted Samurai ride into a medium camp's
//!   aggro radius and away past its leash, three times over: each time its
//!   creeps chase no further than the leash, and in the end they stand at
//!   their post, whole.
//! - **Cleared.** Three tier-1 regiments and the Daimyo clear a small camp:
//!   how long it takes and what it costs them.

use gc_data::Faction;
use gc_fixed::{Fx, FxVec2};
use gc_sim::camps::{AGGRO_TILES, CampView, LEASH_TILES, Mood};
use gc_sim::{
    Command, PlayerCommand, PlayerId, RegimentHandle, TICKS_PER_SECOND, TITAN_SPAWN, Victories,
    World,
};
use gc_ui::lobby::Tempo;

use super::arena::{self, Real};
use super::{Report, Scenario};
use crate::conquest;
use crate::headless::Headless;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "camps",
    about: "an army passing a creep camp, a camp pulled to its leash three times, a small camp cleared",
    budget_ms: 40_000,
    run,
};

pub(crate) const SEED: u64 = 0xca4b;
pub(crate) const TILES: u32 = 384;
const SECOND: u32 = TICKS_PER_SECOND;

pub(crate) fn tiles(v: FxVec2) -> f32 {
    v.length().raw() as f32 / Fx::ONE.raw() as f32
}

/// A fresh Conquest match on the real grown map: Ember Clans against the
/// Brood.
pub(crate) fn world(real: &Real, tiles: u32) -> World {
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, SEED);
    let h = Headless::new(real, map, &[Faction::EmberClans, Faction::Brood], SEED);
    let plan = h.plan(Tempo::Standard, Victories::default());
    h.world(&plan)
}

/// The camp nearest the map's middle that `ok` takes.
pub(crate) fn camp(world: &World, ok: impl Fn(&CampView) -> bool) -> Option<(usize, CampView)> {
    let mid = Fx::from_int(TILES as i32 / 2);
    let mid = FxVec2::new(mid, mid);
    (world.camps().enumerate())
        .filter(|(_, c)| ok(c))
        .min_by_key(|(_, c)| (c.at - mid).length_sq_raw())
}

/// Open ground on the map about `r` tiles from `at`, the `k`th way round
/// first.
pub(crate) fn beside(world: &World, at: FxVec2, r: i32, k: usize) -> Option<FxVec2> {
    let dirs = [
        (1, 0),
        (0, 1),
        (-1, 0),
        (0, -1),
        (1, 1),
        (-1, -1),
        (1, -1),
        (-1, 1),
    ];
    (r..r + 12).find_map(|r| {
        (dirs.iter().cycle().skip(k).take(8))
            .map(|(dx, dy)| at + FxVec2::from_ints(dx * r, dy * r))
            .find(|&p| world.nav().walkable(0, p) && world.nav().standable(0, p))
    })
}

/// Player `player` puts down a regiment of `unit` at `at`.
pub(crate) fn spawn_at(player: PlayerId, unit: u16, at: FxVec2) -> PlayerCommand {
    arena::order(
        player,
        Command::SpawnRegiment {
            unit,
            position: at,
            facing: arena::EAST,
        },
    )
}

/// Player `player` puts down the hero `unit` (level 1) at `at`.
pub(crate) fn hero_at(player: PlayerId, unit: u16, at: FxVec2) -> PlayerCommand {
    arena::order(
        player,
        Command::SpawnHero {
            unit,
            position: at,
            facing: arena::EAST,
            level: 1,
        },
    )
}

/// Player 0's `regiment` fights its way to `target`.
pub(crate) fn attack_move(regiment: RegimentHandle, target: FxVec2) -> PlayerCommand {
    arena::order(
        0,
        Command::AttackMove {
            regiment,
            target,
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            brigade: 0,
        },
    )
}

fn run(real: &Real, report: &mut Report) {
    passing_by(real, report);
    pulled(real, report);
    cleared(real, report);
}

fn passing_by(real: &Real, report: &mut Report) {
    let mut world = world(real, TILES);
    let Some((k, c)) = camp(&world, |_| true) else {
        report.check("the map has a creep camp", false);
        return;
    };
    // Six regiments in a line, marching past across the aggro radius's
    // edge: from one side of the camp to the other.
    let off = AGGRO_TILES + 5;
    let (Some(from), Some(to)) = (
        beside(&world, c.at + FxVec2::from_ints(-30, off), 0, 0),
        beside(&world, c.at + FxVec2::from_ints(30, off), 0, 0),
    ) else {
        report.check("open ground to march past the camp", false);
        return;
    };
    let line = real.ember_line();
    let regiments: Vec<_> = (0..6)
        .map(|n| (line[n % 3], from + FxVec2::from_ints(-(n as i32) * 6, 0)))
        .collect();
    let mine = arena::spawn(&mut world, 0, &regiments, arena::EAST);
    let orders: Vec<_> = mine.iter().map(|&r| arena::move_to(0, r, to)).collect();
    report.tick(&mut world, &orders);
    let mut closest = f32::MAX;
    let mut woke = false;
    for _ in 0..60 * SECOND {
        report.tick(&mut world, &[]);
        for &r in &mine {
            if let Some(v) = world.regiments.get(r) {
                closest = closest.min(tiles(v.position - c.at));
            }
        }
        woke |= world.camps().nth(k).is_some_and(|c| c.mood != Mood::Asleep);
    }
    report.metric("closest pass, tiles", format!("{closest:.1}"));
    report.check(
        "an army marching past outside the aggro radius doesn't wake the camp",
        !woke || closest <= AGGRO_TILES as f32,
    );
}

fn pulled(real: &Real, report: &mut Report) {
    let mut world = world(real, TILES);
    let Some((k, c)) = camp(&world, |c| c.regiments >= 3) else {
        report.check("the map has a medium camp", false);
        return;
    };
    let ours: Vec<_> = (world.regiments.iter())
        .filter(|r| r.owner == TITAN_SPAWN && tiles(r.position - c.at) < 12.0)
        .map(|r| (r.handle, r.position))
        .collect();
    let (Some(near), Some(away)) = (
        beside(&world, c.at, AGGRO_TILES - 4, 1),
        beside(&world, c.at, LEASH_TILES + 30, 1),
    ) else {
        report.check("open ground round the camp", false);
        return;
    };
    let riders = arena::spawn(
        &mut world,
        0,
        &[(real.unit("Mounted Samurai"), near)],
        arena::EAST,
    )[0];
    let mut furthest = 0.0f32;
    let mut woke = 0;
    for _ in 0..3 {
        let orders = [arena::move_to(0, riders, near)];
        report.tick(&mut world, &orders);
        let mut awake = false;
        // Back from the last pull's far point first.
        for _ in 0..60 * SECOND {
            report.tick(&mut world, &[]);
            awake |= world.camps().nth(k).is_some_and(|c| c.mood == Mood::Awake);
            if awake {
                break;
            }
        }
        woke += u32::from(awake);
        report.tick(&mut world, &[arena::move_to(0, riders, away)]);
        for _ in 0..40 * SECOND {
            report.tick(&mut world, &[]);
            for &(h, _) in &ours {
                if let Some(v) = world.regiments.get(h) {
                    furthest = furthest.max(tiles(v.position - c.at));
                }
            }
        }
    }
    // Home, and healed.
    for _ in 0..30 * SECOND {
        report.tick(&mut world, &[]);
    }
    let left = world.regiments.get(riders).map_or(0, |v| v.models);
    report.metric("riders left", left);
    report.metric("times woken", woke);
    report.metric("furthest a creep chased, tiles", format!("{furthest:.1}"));
    report.check("the riders woke the camp each time", woke == 3);
    report.check(
        "no creep chased past its leash",
        furthest <= LEASH_TILES as f32 + 8.0,
    );
    let home = ours.iter().all(|&(h, start)| {
        world
            .regiments
            .get(h)
            .is_none_or(|v| tiles(v.position - start) <= 8.0)
    });
    report.check("the creeps end at their post", home);
    let whole = ours.iter().all(|&(h, _)| {
        let (Some(v), Some(hp)) = (world.regiments.get(h), world.regiments.model_hp(h)) else {
            return true;
        };
        let full = real.units[usize::from(v.unit)].hp_per_model;
        hp.iter().all(|&x| x == full)
    });
    report.check("the creeps end whole", whole);
}

fn cleared(real: &Real, report: &mut Report) {
    let mut world = world(real, TILES);
    let Some((k, c)) = camp(&world, |c| c.regiments == 2) else {
        report.check("the map has a small camp", false);
        return;
    };
    let line = real.ember_line();
    let mut orders = Vec::new();
    for (n, &u) in line.iter().enumerate() {
        if let Some(at) = beside(&world, c.at, AGGRO_TILES + 6, 2 * n) {
            orders.push(spawn_at(0, u, at));
        }
    }
    if let Some(at) = beside(&world, c.at, AGGRO_TILES + 8, 1) {
        orders.push(hero_at(0, real.unit("The Daimyo"), at));
    }
    report.tick(&mut world, &orders);
    let mine: Vec<_> = (world.regiments.iter())
        .filter(|r| r.owner == 0)
        .map(|r| r.handle)
        .collect();
    let before = arena::soldiers(&world, &mine);
    let orders: Vec<_> = mine.iter().map(|&r| attack_move(r, c.at)).collect();
    report.tick(&mut world, &orders);
    let mut took = None;
    for t in 0..180 * SECOND {
        report.tick(&mut world, &[]);
        if world
            .camps()
            .nth(k)
            .is_some_and(|c| c.mood == Mood::Cleared)
        {
            took = Some(t);
            break;
        }
    }
    let after = arena::soldiers(&world, &mine);
    report.metric("small camp cleared after", super::seconds(took));
    report.metric("men lost", format!("{} of {before}", before - after));
    report.check(
        "three regiments and a hero clear a small camp",
        took.is_some(),
    );
    report.check(
        "losing at most a fifth of their men",
        (before - after) * 5 <= before,
    );
}
