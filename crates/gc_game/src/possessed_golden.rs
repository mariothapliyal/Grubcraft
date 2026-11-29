//! The possessed-hero golden replay (`replays/conquest-heroes-possessed.gcr`,
//! docs/46 6.7): a Conquest match on Ribcage Pass between an Ember Clans
//! side whose Daimyo is played by hand and a Brood side with three
//! regiments, so the recording gives the first-person commands (`Steer`,
//! `Strike`, `Guard`) as a player's client sends them.
//!
//! The host sets the Daimyo (level 1) and the Brood's two Chitin Guard and
//! a Mantid Reapers regiment down in the middle of the map; the Brood
//! attack the hero from the start. The Daimyo then
//!
//! - walks toward them, sprints, and dodges once sideways (`Steer` with the
//!   Walk, Sprint and Dodge gaits, a keepalive every 4 ticks);
//! - on contact, swings once where no foe stands (a whiff), then light
//!   blows and one heavy blow at the nearest (`Strike`), with the guard
//!   raised and lowered between them (`Guard`);
//! - walks out of the lock, which takes the break-out cost, and
//! - casts Rally at itself (`Cast`), as soon as it may.
//!
//! The script asserts that no command is refused, as the other goldens do.
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=conquest-heroes-possessed cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_data::Faction;
use gc_fixed::{Angle, Fx, FxVec2};
use gc_replay::{Recorder, Replay};
use gc_sim::abilities::CastTarget;
use gc_sim::steering::{Gait, Power};
use gc_sim::{
    Command, PlayerCommand, PlayerId, RegimentHandle, TICKS_PER_SECOND, UnitId, Victories, World,
};
use gc_ui::lobby::Tempo;

use crate::conquest;
use crate::conquest_golden::{hero_of, nearest};
use crate::headless::{Headless, Real};

pub const NAME: &str = "conquest-heroes-possessed";
const SEED: u64 = 0x4e52;
const SECONDS: u32 = 75;
const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::Brood];
const SECOND: u32 = TICKS_PER_SECOND;
/// When the host sets the hero and the Brood regiments down.
const START: u32 = 4 * SECOND;
/// What each side opens with, Grub and Marrow.
const STORES: (u32, u32) = (2000, 800);
/// How long the hero walks before it sprints, in ticks after the start.
const WALK_TICKS: u32 = 2 * SECOND;
/// The dodge comes this long into the sprint (the foes close fast).
const DODGE_AFTER: u32 = 6;
/// Contact time spent fighting before the hero walks out of the lock.
const FIGHT_TICKS: u32 = 14 * SECOND;
/// The ability the Daimyo casts, Rally.
const RALLY: u8 = 0;

struct Ids {
    hero: UnitId,
    foes: [UnitId; 3],
    /// Any building, to find open ground with.
    plot: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    /// Walk, sprint and dodge toward the foes, then sprint until in contact.
    Approach,
    /// In contact since this tick: swing, guard, swing.
    Fight(u32),
    /// Walking out of the lock.
    BreakOut,
    /// Out of it, waiting for Rally to be ready, then a little more fight.
    Cast,
}

struct Script {
    ids: Ids,
    middle: (i32, i32),
    stage: Stage,
    /// The steer sequence number, as a client counts them.
    seq: u8,
    whiffed: bool,
    lights: u32,
    heavy: bool,
    dodged: bool,
    /// The guard has been up and come down again.
    guarded: bool,
    guard_up_at: Option<u32>,
    cast: bool,
}

impl Script {
    fn steer(&mut self, hero: RegimentHandle, heading: Angle, face: Angle, gait: Gait) -> Command {
        self.seq = self.seq.wrapping_add(1);
        Command::Steer {
            regiment: hero,
            move_heading: heading,
            face,
            gait,
            seq: self.seq,
        }
    }

    fn tick(&mut self, world: &World, out: &mut Vec<PlayerCommand>) {
        let t = world.tick_count();
        let order = |player: PlayerId, command| PlayerCommand { player, command };
        let at = |(x, y): (i32, i32)| FxVec2::new(Fx::from_int(x), Fx::from_int(y));
        let open = |near: (i32, i32), taken: &[(i32, i32)]| {
            nearest(world, near, |x, y| {
                world.can_build(self.ids.plot, (x - 1, y - 1), 0).is_ok()
                    && taken
                        .iter()
                        .all(|&(tx, ty)| (tx - x).pow(2) + (ty - y).pow(2) >= 25)
            })
            .expect("open ground")
        };
        if t == START {
            let hero_at = open(self.middle, &[]);
            out.push(order(
                0,
                Command::SpawnHero {
                    unit: self.ids.hero,
                    position: at(hero_at),
                    facing: Angle(0),
                    level: 1,
                },
            ));
            let mut taken = vec![hero_at];
            for (k, unit) in self.ids.foes.into_iter().enumerate() {
                let near = [(24, 0), (-24, 0), (0, 24)][k];
                let spot = open((hero_at.0 + near.0, hero_at.1 + near.1), &taken);
                taken.push(spot);
                out.push(order(
                    1,
                    Command::SpawnRegiment {
                        unit,
                        position: at(spot),
                        facing: Angle(0),
                    },
                ));
            }
            return;
        }
        let Some(hero) = hero_of(world, 0).filter(|_| t > START) else {
            return;
        };
        let Some(me) = world.regiments.get(hero) else {
            return;
        };
        let foes: Vec<_> = world
            .regiments
            .iter()
            .filter(|r| r.owner == 1 && r.models > 0 && self.ids.foes.contains(&r.unit))
            .collect();
        // The Brood hunt the hero, a second at a time, while they can see
        // him (one broken out of the fight may be out of their sight).
        if t.is_multiple_of(SECOND) && world.faces(1, hero) {
            for r in foes.iter().filter(|r| !r.engaged && !r.morale.broken()) {
                out.push(order(
                    1,
                    Command::Attack {
                        regiment: r.handle,
                        target: hero,
                    },
                ));
            }
        }
        let Some(nearest_foe) = foes
            .iter()
            .min_by_key(|r| (r.position - me.position).length_sq_raw())
        else {
            return;
        };
        let toward = Angle::of_vec(nearest_foe.position - me.position);
        let away = toward.wrapping_add(Angle::HALF);
        let side = toward.wrapping_add(Angle(0x4000));
        let rec = world.steering_of(hero).copied();
        let u = t - START;
        let keepalive = u.is_multiple_of(4);
        let cmd = |c| order(0, c);
        match self.stage {
            Stage::Approach => {
                if me.engaged {
                    self.stage = Stage::Fight(t);
                    return;
                }
                if u < WALK_TICKS {
                    if keepalive {
                        let c = self.steer(hero, toward, toward, Gait::Walk);
                        out.push(cmd(c));
                    }
                } else if !self.dodged && u >= WALK_TICKS + DODGE_AFTER {
                    // A sidestep in the middle of the sprint.
                    self.dodged = true;
                    let c = self.steer(hero, side, toward, Gait::Dodge);
                    out.push(cmd(c));
                } else if keepalive {
                    let c = self.steer(hero, toward, toward, Gait::Sprint);
                    out.push(cmd(c));
                }
            }
            Stage::Fight(since) => {
                let Some(rec) = rec else { return };
                // A steer, so the sim finds the hero's record live, every
                // 4 ticks, facing the nearest.
                let ready = rec.pending.is_none() && t >= rec.ready_at && me.engaged;
                let mut steered = false;
                if keepalive {
                    let c = self.steer(hero, toward, toward, Gait::Stop);
                    out.push(cmd(c));
                    steered = true;
                }
                if t >= since + FIGHT_TICKS {
                    if rec.guard {
                        out.push(cmd(Command::Guard {
                            regiment: hero,
                            up: false,
                        }));
                    }
                    self.stage = Stage::BreakOut;
                    return;
                }
                // Guard up for two seconds once the first blows are done,
                // then down for the rest.
                if self.lights >= 2
                    && !self.guarded
                    && self.guard_up_at.is_none()
                    && rec.pending.is_none()
                    && !rec.guard
                {
                    if !steered {
                        let c = self.steer(hero, toward, toward, Gait::Stop);
                        out.push(cmd(c));
                    }
                    out.push(cmd(Command::Guard {
                        regiment: hero,
                        up: true,
                    }));
                    self.guard_up_at = Some(t);
                    return;
                }
                if let Some(up_at) = self.guard_up_at
                    && rec.guard
                    && t >= up_at + 2 * SECOND
                {
                    out.push(cmd(Command::Guard {
                        regiment: hero,
                        up: false,
                    }));
                    self.guarded = true;
                    return;
                }
                if ready && !rec.guard {
                    if !steered {
                        let c = self.steer(hero, toward, toward, Gait::Stop);
                        out.push(cmd(c));
                    }
                    let (aim, power) = if !self.whiffed {
                        // A blow aimed where no foe stands: a whiff. (The
                        // foes' ranks close round a lone hero, so the
                        // widest gap between their men, not just away from
                        // the nearest block.)
                        self.whiffed = true;
                        (
                            clearest(world, foes.iter().map(|r| r.handle), me.position, away),
                            Power::Light,
                        )
                    } else if self.lights >= 4 && !self.heavy {
                        self.heavy = true;
                        (toward, Power::Heavy)
                    } else {
                        self.lights += 1;
                        (toward, Power::Light)
                    };
                    out.push(cmd(Command::Strike {
                        regiment: hero,
                        aim,
                        power,
                    }));
                }
            }
            Stage::BreakOut => {
                // Away from the middle of the foes, until out of contact.
                if !me.engaged {
                    self.stage = Stage::Cast;
                    return;
                }
                if keepalive {
                    let c = self.steer(hero, away, away, Gait::Walk);
                    out.push(cmd(c));
                }
            }
            Stage::Cast => {
                if keepalive && !self.cast {
                    // Keep walking clear while Rally comes ready.
                    let c = self.steer(hero, away, away, Gait::Sprint);
                    out.push(cmd(c));
                }
                if !self.cast
                    && t.is_multiple_of(SECOND)
                    && world.cast_check(0, hero, RALLY, CastTarget::Hero).is_ok()
                    && world.hero_of(hero).is_some_and(|h| h.pending.is_none())
                {
                    self.cast = true;
                    out.push(cmd(Command::Cast {
                        regiment: hero,
                        ability: RALLY,
                        target: CastTarget::Hero,
                    }));
                }
            }
        }
    }
}

/// Play the script through a recorder.
pub fn record() -> Replay {
    let real = Real::load();
    let game = Headless::new(&real, conquest::make_map(0, 0, 0), &FACTIONS, SEED);
    let mut plan = game.plan(Tempo::Swift, Victories::BOTH);
    plan.start[0] = STORES;
    plan.start[1] = STORES;
    let mut world = game.world(&plan);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    game.open(&mut world, |w, orders| rec.tick(w, orders));
    let starts = game.map.starts();
    let middle = (
        (starts[0].0 + starts[1].0) / 2,
        (starts[0].1 + starts[1].1) / 2,
    );
    let mut script = Script {
        ids: Ids {
            hero: real.unit("The Daimyo"),
            foes: [
                real.unit("Chitin Guard"),
                real.unit("Chitin Guard"),
                real.unit("Mantid Reapers"),
            ],
            plot: real.building("Ancestor Shrine"),
        },
        middle,
        stage: Stage::Approach,
        seq: 0,
        whiffed: false,
        lights: 0,
        heavy: false,
        dodged: false,
        guarded: false,
        guard_up_at: None,
        cast: false,
    };
    let mut out = Vec::new();
    while world.tick_count() < SECONDS * SECOND {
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
    let mut replay = rec.finish();
    replay.note = format!(
        "{NAME}: Conquest recorded from gc_game's possessed_golden.rs, seed {SEED:#x}, Ribcage \
         Pass; Ember Clans' Daimyo played by hand (Steer walk, sprint and dodge, Strike light, \
         heavy and a whiff, Guard, a break-out, Cast Rally) against three Brood regiments, \
         {SECONDS} seconds"
    );
    replay
}

/// Of sixteen ways round `at`, the one whose nearest foe soldier within
/// three tiles is furthest off its line, as an angle (`fallback` first, so
/// it wins ties).
fn clearest(
    world: &World,
    foes: impl Iterator<Item = RegimentHandle>,
    at: FxVec2,
    fallback: Angle,
) -> Angle {
    let near: Vec<Angle> = foes
        .flat_map(|h| world.men_at(h))
        .filter(|&p| (p - at).length() < Fx::from_int(3))
        .map(|p| Angle::of_vec(p - at))
        .collect();
    let off = |a: Angle| {
        near.iter()
            .map(|&m| (m.0.wrapping_sub(a.0) as i16).unsigned_abs())
            .min()
            .unwrap_or(u16::MAX)
    };
    (0..16u16)
        .map(|n| fallback.wrapping_add(Angle(n * 0x1000)))
        .max_by_key(|&a| (off(a), core::cmp::Reverse(a.0.wrapping_sub(fallback.0))))
        .unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_sim::events::Event;

    /// The recording gives every first-person command and the things they
    /// do: a walk, a sprint and a dodge, light and heavy blows and a whiff,
    /// a guard, a break-out and a cast.
    #[test]
    fn the_hero_walks_strikes_guards_breaks_out_and_casts() {
        let replay = record();
        let cmds: Vec<Command> = replay
            .turns
            .iter()
            .flat_map(|(_, c)| c.iter())
            .filter(|c| c.player == 0)
            .map(|c| c.command)
            .collect();
        let gaits = |g| {
            cmds.iter()
                .any(|c| matches!(c, Command::Steer { gait, .. } if *gait == g))
        };
        for g in [Gait::Walk, Gait::Sprint, Gait::Dodge, Gait::Stop] {
            assert!(gaits(g), "no {g:?} steer");
        }
        let strikes = |p| {
            cmds.iter()
                .any(|c| matches!(c, Command::Strike { power, .. } if *power == p))
        };
        assert!(strikes(Power::Light) && strikes(Power::Heavy));
        for up in [true, false] {
            assert!(
                cmds.iter()
                    .any(|c| matches!(c, Command::Guard { up: u, .. } if *u == up)),
                "no Guard up={up}"
            );
        }
        let mut world = replay.new_world();
        let (mut whiffs, mut hits, mut casts, mut breakout) = (0, 0, 0, false);
        let mut hero = None;
        for t in 0..replay.info().ticks {
            world.tick(replay.commands_at(t));
            hero = hero.or_else(|| hero_of(&world, 0));
            for e in world.events() {
                match *e {
                    Event::Whiff { .. } => whiffs += 1,
                    Event::Cast { .. } => casts += 1,
                    _ => {}
                }
            }
            hits += world.heroes().filter(|h| h.owner == 0).count();
            if let Some(rec) = hero.and_then(|h| world.steering_of(h)) {
                // A steered break-out that has ended starts its cooldown.
                breakout |= rec.breakout_cooling(world.tick_count()) > 0;
            }
        }
        assert!(hits > 0, "the hero never stood");
        assert!(whiffs >= 1, "no whiff");
        assert!(casts >= 1, "no cast");
        assert!(breakout, "no break-out");
    }
}
