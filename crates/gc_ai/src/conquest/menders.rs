//! The menders: the troops that heal those standing near them (the
//! Brood's Reclaimer, the Choir's Conductor; `gc_sim::tricks`). They fight
//! poorly, so they are no part of the army: each walks a little behind the
//! part of it that is out, or stands among those waiting at the rally
//! point, and keeps clear of any enemy who comes near. The Steward trains
//! one for every few fighters (see [`wanted`]).

use gc_sim::tricks::{MENDING, TUNING};
use gc_sim::{RegimentHandle, UnitId};
use glam::Vec2;

use super::{Sense, spymaster};
use crate::orders::{ROUTINE, Want};
use crate::perception::Seen;

/// Fighters before the first is worth its supply, and for each more.
const FIRST: usize = 5;
const PER_MORE: usize = 8;
/// The most it keeps.
const MOST: usize = 2;
/// How far behind the regiment it follows it stands, tiles: within reach
/// of its healing, out of the line.
const BEHIND: f32 = 5.0;
/// Nearer its place than this it stays where it is, tiles: whoever stops
/// to rest is healed, so it needn't shuffle after them.
const CLOSE: f32 = 3.0;
/// It sets out after an army no further off than this, tiles: those it
/// waited with at the rally point. Further, it would walk there alone.
const JOINS: f32 = 40.0;
/// An enemy regiment this near sends it back towards home, tiles.
const DANGER: f32 = 14.0;
/// The group of the first one's moves (the Pilgrim's is `u32::MAX - 12`).
const GROUP: u32 = u32::MAX - 20;

/// Whether units of type `u` heal those near them and do little else.
pub fn is_mender(s: &Sense, u: UnitId) -> bool {
    s.kit.unit(u).is_some_and(|k| !k.fighter)
        && (s.view.units.get(usize::from(u))).is_some_and(|i| i.stats.has(MENDING | TUNING))
}

/// How many it wants with `fighters` regiments in its army.
pub fn wanted(fighters: usize) -> usize {
    match fighters.checked_sub(FIRST) {
        Some(more) => (1 + more / PER_MORE).min(MOST),
        None => 0,
    }
}

/// Send each mender to its place by `army`, of which `out` are on an
/// attack; with nobody to follow it waits at `rally`.
pub fn steer(
    s: &Sense,
    army: &[&Seen],
    out: &[RegimentHandle],
    rally: Option<Vec2>,
    wants: &mut Vec<Want>,
) {
    let menders = (s.view.regiments.iter())
        .filter(|r| r.owner == s.party && !r.broken() && is_mender(s, r.unit));
    for (k, r) in menders.enumerate() {
        let near = |at: Vec2| spymaster::fighters_near(s, &[at], DANGER).next().is_some();
        let Some(home) = rally else { return };
        let place = if near(r.pos) {
            home
        } else {
            place(r.pos, army, out, home)
        };
        if r.pos.distance(place) > CLOSE {
            wants.push(s.go(r.handle, place, false, ROUTINE, GROUP - k as u32));
        }
    }
}

/// Where a mender at `from` stands: behind the middle regiment of those
/// `out`, on the side of `home`, or with those waiting at `home`.
fn place(from: Vec2, army: &[&Seen], out: &[RegimentHandle], home: Vec2) -> Vec2 {
    let gone: Vec<Vec2> = (army.iter())
        .filter(|r| out.contains(&r.handle))
        .map(|r| r.pos)
        .collect();
    if gone.is_empty() {
        return home;
    }
    let middle = gone.iter().sum::<Vec2>() / gone.len() as f32;
    let Some(&lead) =
        (gone.iter()).min_by(|a, b| a.distance(middle).total_cmp(&b.distance(middle)))
    else {
        return home;
    };
    if lead.distance(from) > JOINS {
        return home;
    }
    lead + (home - lead).clamp_length_max(BEHIND)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_for_a_small_army_two_for_a_big_one() {
        let asked: Vec<usize> = [0, 4, 5, 12, 13, 40].map(wanted).to_vec();
        assert_eq!(asked, [0, 0, 1, 1, 2, 2]);
    }
}
