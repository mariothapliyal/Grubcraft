//! Heroes casting by simple rules (docs/44-hero-abilities.md), for every
//! computer player: the Steward's in Conquest and a Field Battle's mind.
//! A hero casts the first of its abilities (the ultimate, then the basic
//! one) that is ready and has a foe to go at, within [`FIGHT_TILES`] for
//! one cast on the hero, within reach for one aimed (and, at a regiment,
//! one the cast would be taken for: Foreclosure waits for a foe below half
//! strength). It never walks off to cast.
//!
//! A Recruit casts at the nearest foe, as soon as it meets one. The other
//! levels put a cast where it takes in most, and keep the ultimate for a
//! moment worth it ([`Good`]).

use gc_sim::abilities::{Aim, CastTarget, Kit};
use gc_sim::{Command, PlayerId, TICKS_PER_SECOND, World};
use glam::Vec2;

use crate::perception::{Perception, Seen, segment_distance, to_fx_vec};

/// How near a foe must be for a hero to cast an ability on itself (a rally,
/// a summons, an aura), in tiles.
pub const FIGHT_TILES: f32 = 8.0;

/// How long after a cast it gives a hero no other, past its reaction time
/// (while the order is on its way, the hero looks ready still).
pub const CAST_AGAIN_TICKS: u32 = 3 * TICKS_PER_SECOND;

/// An ultimate waits until it takes in this many regiments, or a hard
/// fight ([`hard_pressed`]).
const MANY: usize = 3;
/// How far about the hero it weighs the fight, tiles.
const ABOUT: f32 = 25.0;
/// A fight is hard when the foes about the hero have this share of its own
/// side's strength there or more, or the hero is down to this much health.
const HARD: f32 = 0.9;
const HURT: f32 = 0.4;

/// What an ability is good for: whom it takes in, within how many tiles.
#[derive(Clone, Copy, Debug)]
enum Good {
    /// Foes about the point it is aimed at, or the hero.
    Foes(f32),
    /// Foes on the line from the hero through the point, this long.
    Line(f32),
    /// Foes on the line from the hero to the point.
    Path,
    /// Foes running, about the hero.
    Runners(f32),
    /// Its own regiments about the hero.
    Friends(f32),
    /// Anything a hero is fighting: its worth doesn't go by numbers.
    Fight,
}

/// What hero `kit`'s ability `slot` is good for (docs/44, the table of
/// abilities; the reaches are `gc_sim::abilities`').
fn good_for(kit: Kit, slot: u8) -> Good {
    match (kit, slot) {
        // The whole army's, wherever it is: worth it for those here.
        (Kit::Daimyo, _) => Good::Friends(ABOUT),
        (Kit::Queen, 1) => Good::Friends(20.0),
        (Kit::Ronin, 0) => Good::Path,
        (Kit::Refractor, 1) => Good::Line(40.0),
        (Kit::Onmyoji, 1) => Good::Foes(8.0),
        (Kit::Devourer, 0) => Good::Foes(3.0),
        (Kit::Devourer, _) | (Kit::Whisperer, 0) => Good::Foes(5.0),
        (Kit::Whisperer, _) => Good::Runners(20.0),
        (Kit::HollowBell, 1) => Good::Foes(14.0),
        _ => Good::Fight,
    }
}

/// The cast `party`'s hero regiment `me` makes now, if any, at one of the
/// standing foes in `view` that `is_foe` names; `wise`, where and when it
/// does most (see the top of this file).
pub fn cast_for(
    world: &World,
    view: &Perception,
    party: PlayerId,
    me: &Seen,
    is_foe: impl Fn(&Seen) -> bool,
    wise: bool,
) -> Option<Command> {
    let hero = world.hero_of(me.handle)?;
    let kit = hero.kit?.kit;
    let (running, foes): (Vec<&Seen>, Vec<&Seen>) = (view.regiments.iter())
        .filter(|r| is_foe(r) && r.pos.distance(me.pos) <= CONSIDERED)
        .partition(|r| r.broken());
    if foes.is_empty() && running.is_empty() {
        return None;
    }
    // One whose ability is in its volleys fights from as far as it shoots.
    let fight = match kit {
        Kit::Refractor if wise => FIGHT_TILES.max(view.unit(me).range),
        _ => FIGHT_TILES,
    };
    // The nearest foe within `reach` that `fits` (one a cast aimed at it
    // would be taken for).
    let nearest = |reach: f32, fits: &dyn Fn(&Seen) -> bool| {
        (foes.iter())
            .map(|f| (f, f.pos.distance_squared(me.pos)))
            .filter(|&(f, d)| d <= reach * reach && fits(f))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(f, _)| *f)
    };
    for slot in [1, 0] {
        // Locked, cooling, passive, or not for this match: nothing to aim.
        if world.can_cast(party, me.handle, slot).is_err() {
            continue;
        }
        let Some(a) = hero.ability(slot) else {
            continue;
        };
        let reach = f32::from(a.range);
        let good = if wise {
            good_for(kit, slot)
        } else {
            Good::Fight
        };
        // Where it goes, and how many regiments it takes in there.
        let (target, takes) = match a.aim {
            Aim::Hero => {
                let takes = match good {
                    Good::Foes(r) => within(&foes, me.pos, r),
                    Good::Runners(r) => {
                        (running.iter().filter(|f| f.pos.distance(me.pos) <= r)).count()
                    }
                    Good::Friends(r) => (view.regiments.iter())
                        .filter(|f| f.owner == party && !f.broken() && f.engaged)
                        .filter(|f| f.pos.distance(me.pos) <= r)
                        .count(),
                    Good::Line(_) | Good::Path | Good::Fight => MANY,
                };
                // One that takes in runners needs no foe standing by.
                let near = match good {
                    Good::Runners(_) => takes > 0,
                    _ => nearest(fight, &|_| true).is_some(),
                };
                (near.then_some(CastTarget::Hero), takes)
            }
            Aim::Point => match nearest(reach, &|_| true) {
                Some(f) => {
                    let (at, takes) = best_point(&foes, me.pos, f.pos, reach, good);
                    (Some(CastTarget::Point(to_fx_vec(at))), takes)
                }
                None => (None, 0),
            },
            // Only a foe the cast would be taken for (Foreclosure wants
            // one below half strength).
            Aim::Regiment => (
                nearest(reach, &|f| {
                    let t = CastTarget::Regiment(f.handle);
                    world.cast_check(party, me.handle, slot, t).is_ok()
                })
                .map(|f| CastTarget::Regiment(f.handle)),
                MANY,
            ),
        };
        let Some(target) = target else {
            continue;
        };
        // The ultimate waits for its moment; the basic one is soon back.
        if wise && slot == 1 && takes < MANY && !(takes > 0 && hard_pressed(view, party, me, &foes))
        {
            continue;
        }
        if world.cast_check(party, me.handle, slot, target).is_err() {
            continue;
        }
        return Some(Command::Cast {
            regiment: me.handle,
            ability: slot,
            target,
        });
    }
    None
}

/// No foe further than this is looked at: past every ability's reach.
const CONSIDERED: f32 = 48.0;

/// Whether the hero is in a hard fight: as many foes about it as friends
/// (in whole regiments' worth), or badly hurt itself.
fn hard_pressed(view: &Perception, party: PlayerId, me: &Seen, foes: &[&Seen]) -> bool {
    let near = |r: &&&Seen| r.pos.distance(me.pos) <= ABOUT;
    let theirs: f32 = foes.iter().filter(near).map(|f| f.health).sum();
    let ours: f32 = (view.regiments.iter())
        .filter(|r| r.pos.distance(me.pos) <= ABOUT)
        .filter(|r| !r.broken() && !view.hostile(party, r.owner))
        .map(|r| r.health)
        .sum();
    me.health <= HURT || theirs >= ours * HARD
}

/// How many of `foes` stand within `r` tiles of `at`.
fn within(foes: &[&Seen], at: Vec2, r: f32) -> usize {
    foes.iter()
        .filter(|f| f.pos.distance(at) <= r + 0.5 * f.depth)
        .count()
}

/// The point within `reach` of a hero at `me` where an ability `good` for
/// foes takes in most, and how many: on one of them, or between two.
/// `nearest`, the nearest foe's place, unless another is better.
fn best_point(foes: &[&Seen], me: Vec2, nearest: Vec2, reach: f32, good: Good) -> (Vec2, usize) {
    let on_way = |to: Vec2| {
        (foes.iter())
            .filter(|f| segment_distance(f.pos, me, to) <= 1.0 + 0.5 * f.depth)
            .count()
    };
    let takes = |at: Vec2| match good {
        Good::Foes(r) => within(foes, at, r),
        Good::Line(long) => on_way(me + (at - me).normalize_or_zero() * long),
        Good::Path => on_way(at),
        _ => MANY,
    };
    let mut best = (nearest, takes(nearest));
    let near: Vec<Vec2> = foes.iter().map(|f| f.pos).collect();
    let points = (near.iter().enumerate())
        .flat_map(|(i, &a)| near[i..].iter().map(move |&b| (a + b) * 0.5))
        .filter(|p| p.distance(me) <= reach);
    for p in points {
        let n = takes(p);
        if n > best.1 {
            best = (p, n);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best(foes: &[(f32, f32)], reach: f32, good: Good) -> (Vec2, usize) {
        let foes: Vec<Seen> = (foes.iter()).map(|&(x, y)| Seen::stub(0, x, y)).collect();
        let foes: Vec<&Seen> = foes.iter().collect();
        best_point(&foes, Vec2::ZERO, foes[0].pos, reach, good)
    }

    #[test]
    fn a_circle_goes_down_between_two() {
        let foes = [(10.0, -4.0), (10.0, 4.0)];
        assert_eq!(
            best(&foes, 16.0, Good::Foes(5.0)),
            (Vec2::new(10.0, 0.0), 2)
        );
        // Neither the place between them nor the second is in reach.
        let foes = [(10.0, 0.0), (18.0, 0.0)];
        assert_eq!(
            best(&foes, 12.0, Good::Foes(3.0)),
            (Vec2::new(10.0, 0.0), 1)
        );
        // One foe takes the same wherever it is best: the nearest it is.
        assert_eq!(best(&foes, 40.0, Good::Fight).0, Vec2::new(10.0, 0.0));
    }

    #[test]
    fn a_line_goes_through_three() {
        // The nearest stands alone; three stand in a row the other way.
        let foes = [(0.0, 8.0), (10.0, 0.0), (20.0, 0.0), (30.0, 0.0)];
        let (at, takes) = best(&foes, 40.0, Good::Line(40.0));
        assert_eq!((at.y, takes), (0.0, 3));
        // A dash goes no further than where it lands: at the last in reach.
        let (at, takes) = best(&foes, 20.0, Good::Path);
        assert_eq!((at, takes), (Vec2::new(20.0, 0.0), 2));
    }
}
