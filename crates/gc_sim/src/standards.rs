//! Fallen standards (docs/52-standards.md; docs/next-level/design.md,
//! DESIGN-20): a veteran regiment wiped out in Conquest is not all lost.
//!
//! - **It falls.** A regiment of rank [`LEAST_RANK`] or more that is killed
//!   to the last man leaves its standard where it stood, if its side can
//!   raise its like again: not a hero, a worker, an engine, a company or
//!   anything summoned.
//! - **It is taken up.** Once a second, a regiment standing still out of a
//!   fight within [`REACH_TILES`] takes up the nearest, whoever's it is:
//!   one each. It carries it until it breaks or dies, and then the
//!   standard lies there.
//! - **It comes home.** Within [`HOME_TILES`] of a finished main or
//!   training building of the carrier's side it is home. Brought by its
//!   own side, the next regiment of that kind its owner trains has the
//!   fallen's rank. Brought by an enemy, it hangs there as a trophy: his
//!   regiments' breaking point is [`TROPHY_BREAK`] lower for each, up to
//!   [`MOST_TROPHIES`].
//! - **It rots.** One lying for [`LIES_SECONDS`] in all is gone.
//!
//! All of it is in the state hash. (The trophies are kept in the side's
//! [`crate::research::Lore`], where its regiments' nerve is.)

use alloc::vec::Vec;

use gc_fixed::FxVec2;

use crate::conquest::ConquestUnit;
use crate::events::Event;
use crate::hamlets::nearest_fighting;
use crate::hash::StateHasher;
use crate::regiments::{Regiments, hash_handle};
use crate::structures::{Role, Structures};
use crate::veins::within;
use crate::{PlayerId, RegimentHandle, Stances, TICKS_PER_SECOND, UnitId, World, veterancy};

/// The least rank that leaves a standard. (In a 20-minute match of four
/// Generals 12 of the 108 regiments lost had a rank, and two of them the
/// second.)
pub const LEAST_RANK: u8 = 1;
/// How near a standard (centre to centre, tiles) it is taken up from.
pub const REACH_TILES: i32 = 4;
/// How near a building's edge it is home, in tiles.
pub const HOME_TILES: i32 = 8;
/// Seconds a standard lies on the ground in all before it is gone.
pub const LIES_SECONDS: u16 = 240;
/// The most on the field at once: a further one takes the place of the one
/// that has lain longest.
pub const MOST: usize = 32;
/// The most ranks a side keeps waiting for a regiment to train.
pub const MOST_KEPT: usize = 8;
/// What each trophy lowers its holder's breaking points by, and the most
/// that count.
pub const TROPHY_BREAK: u8 = 1;
pub const MOST_TROPHIES: u8 = 3;

/// A standard on the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standard {
    /// Whose regiment fell, its type and its rank.
    pub owner: PlayerId,
    pub unit: UnitId,
    pub rank: u8,
    /// Where it lies, or its carrier stands.
    pub at: FxVec2,
    pub carrier: Option<RegimentHandle>,
    /// Seconds it can still lie.
    pub left: u16,
}

/// A rank waiting at home for the next regiment of `unit` that is trained.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    pub owner: PlayerId,
    pub unit: UnitId,
    pub rank: u8,
}

/// Every standard of the match.
#[derive(Clone, Debug, Default)]
pub struct Standards {
    pub(crate) list: Vec<Standard>,
    pub(crate) kept: Vec<Kept>,
}

impl Standards {
    pub(crate) fn new() -> Standards {
        Standards {
            list: Vec::with_capacity(MOST),
            kept: Vec::with_capacity(MOST_KEPT * crate::MAX_PLAYERS),
        }
    }

    /// Those on the field, lying or carried.
    pub fn iter(&self) -> impl Iterator<Item = &Standard> {
        self.list.iter()
    }

    /// The ranks waiting at home for `player`'s next regiments.
    pub fn kept(&self, player: PlayerId) -> impl Iterator<Item = &Kept> {
        self.kept.iter().filter(move |k| k.owner == player)
    }

    /// The standard `h` carries.
    pub fn carried_by(&self, h: RegimentHandle) -> Option<&Standard> {
        self.list.iter().find(|s| s.carrier == Some(h))
    }

    fn plant(&mut self, s: Standard) {
        if self.list.len() >= MOST {
            let oldest = (self.list.iter().enumerate())
                .filter(|(_, s)| s.carrier.is_none())
                .min_by_key(|&(k, s)| (s.left, k))
                .map(|(k, _)| k);
            let Some(k) = oldest else {
                return;
            };
            self.list.remove(k);
        }
        self.list.push(s);
    }

    /// The rank the regiment of `unit` that `player` has just trained
    /// starts with, taken from those waiting (the highest first).
    pub(crate) fn claim(&mut self, player: PlayerId, unit: UnitId) -> u8 {
        let best = (self.kept.iter().enumerate())
            .filter(|(_, k)| (k.owner, k.unit) == (player, unit))
            .max_by_key(|&(n, k)| (k.rank, core::cmp::Reverse(n)))
            .map(|(n, _)| n);
        best.map_or(0, |n| self.kept.remove(n).rank)
    }

    /// `owner`'s standard is home: its rank waits for the next of `unit`.
    fn keep(&mut self, owner: PlayerId, unit: UnitId, rank: u8) {
        if self.kept(owner).count() >= MOST_KEPT {
            let least = (self.kept.iter().enumerate())
                .filter(|(_, k)| k.owner == owner)
                .min_by_key(|&(n, k)| (k.rank, n))
                .map(|(n, _)| n);
            if let Some(n) = least {
                self.kept.remove(n);
            }
        }
        self.kept.push(Kept { owner, unit, rank });
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        h.u32(self.list.len() as u32);
        for s in &self.list {
            h.u8(s.owner);
            h.u16(s.unit);
            h.u8(s.rank);
            h.i32(s.at.x.raw());
            h.i32(s.at.y.raw());
            hash_handle(h, s.carrier);
            h.u16(s.left);
        }
        h.u32(self.kept.len() as u32);
        for k in &self.kept {
            h.u8(k.owner);
            h.u16(k.unit);
            h.u8(k.rank);
        }
    }
}

/// The unit type whose training raises the like of `unit` again: itself, or
/// for an evolution what it cocooned from. `None` for one nothing trains,
/// and for heroes, workers, traders and engines, who carry no standard.
fn raised_as(units: &[ConquestUnit], unit: UnitId) -> Option<UnitId> {
    let mut unit = unit;
    // (No chain of evolutions is as long as the table.)
    for _ in 0..units.len() {
        let u = units.get(usize::from(unit))?;
        if u.hero.is_some() || u.worker || u.trades() || u.engine.is_some() {
            return None;
        }
        if u.trained_at.is_some() {
            return Some(unit);
        }
        unit = u.evolves_from?;
    }
    None
}

/// Whether a finished building of `role` is home to a standard.
pub fn takes_home(role: Role) -> bool {
    matches!(role, Role::Main | Role::Production)
}

/// Whether `at` is home for a standard that `by`'s side carries.
fn is_home(st: &Structures, stances: &Stances, by: PlayerId, at: FxVec2) -> bool {
    (0..st.slots()).any(|b| {
        st.stands(b)
            && st.finished(b)
            && takes_home(st.stats_of(b).role)
            && stances.allied(by, st.owner_of(b))
            && within(st.footprint(b), at, HOME_TILES)
    })
}

/// Who takes up the standard that lies at `at` (see [`REACH_TILES`]).
fn finder(
    regs: &Regiments,
    units: &[ConquestUnit],
    stances: &Stances,
    all: &Standards,
    at: FxVec2,
) -> Option<usize> {
    nearest_fighting(regs, at, REACH_TILES, |i| {
        regs.engaged[i].is_none()
            && regs.target[i].is_none()
            && !regs.on_wall[i]
            && regs.summoned_left[i] == 0
            && !stances.is_world(regs.owner[i])
            && (units.get(usize::from(regs.unit[i]))).is_some_and(|u| !u.worker && !u.trades())
            && all.carried_by(regs.handle(i)).is_none()
    })
}

impl World {
    /// The match's standards and the ranks they brought home, if it is
    /// Conquest.
    pub fn standards(&self) -> Option<&Standards> {
        self.conquest.as_ref().map(|c| &c.standards)
    }

    /// The standards that lie on the field, nobody carrying them.
    pub fn lying_standards(&self) -> impl Iterator<Item = &Standard> {
        (self.standards().into_iter())
            .flat_map(Standards::iter)
            .filter(|s| s.carrier.is_none())
    }

    /// The tick's fallen leave their standards, and once a second those on
    /// the field are taken up, dropped, brought home or rot. Before the
    /// tick's dead are forgotten.
    pub(crate) fn tend_standards(&mut self) {
        if self.conquest.is_none() {
            return;
        }
        self.plant_fallen();
        if self.tick.is_multiple_of(TICKS_PER_SECOND) {
            self.pass_standards();
        }
    }

    /// The regiments that fell this tick leave their standards.
    fn plant_fallen(&mut self) {
        let Some(c) = &mut self.conquest else {
            return;
        };
        let regs = &self.regiments;
        for i in 0..regs.alive.len() {
            // (Its slot keeps what the last man stood with until another
            // takes it.)
            if regs.deaths[i] == 0 || regs.models[i] > 0 || regs.alive[i] {
                continue;
            }
            let rank = veterancy::rank_of(regs, i);
            let owner = regs.owner[i];
            if rank < LEAST_RANK
                || regs.hero_level[i] > 0
                || regs.summoned_left[i] > 0
                || self.stances.is_world(owner)
            {
                continue;
            }
            let Some(unit) = raised_as(&c.units, regs.unit[i]) else {
                continue;
            };
            let at = regs.position[i];
            c.standards.plant(Standard {
                owner,
                unit,
                rank,
                at,
                carrier: None,
                left: LIES_SECONDS,
            });
            if !self.scratch {
                self.events.standard(Event::StandardFell {
                    regiment: regs.last_handle(i),
                    owner,
                    unit,
                    at,
                });
            }
        }
    }

    /// Each standard's second: carried on, home, dropped, taken up or
    /// rotten.
    fn pass_standards(&mut self) {
        let Some(c) = &mut self.conquest else {
            return;
        };
        let regs = &self.regiments;
        let mut k = 0;
        while k < c.standards.list.len() {
            let mut s = c.standards.list[k];
            // A bearer that broke or fell leaves it where it was last.
            let bearer = (s.carrier.and_then(|h| regs.resolve(h))).filter(|&i| regs.fit(i));
            s.carrier = bearer.map(|i| regs.handle(i));
            if let Some(i) = bearer {
                s.at = regs.position[i];
                let by = regs.owner[i];
                if is_home(&c.structures, &self.stances, by, s.at) {
                    c.standards.list.remove(k);
                    if self.stances.allied(by, s.owner) {
                        c.standards.keep(s.owner, s.unit, s.rank);
                    } else {
                        c.research.hang(by);
                    }
                    if !self.scratch {
                        self.events.standard(Event::StandardHome {
                            owner: s.owner,
                            by,
                            unit: s.unit,
                            rank: s.rank,
                        });
                    }
                    continue;
                }
            } else {
                s.left = s.left.saturating_sub(1);
                if s.left == 0 {
                    c.standards.list.remove(k);
                    continue;
                }
                if let Some(i) = finder(regs, &c.units, &self.stances, &c.standards, s.at) {
                    s.carrier = Some(regs.handle(i));
                    s.at = regs.position[i];
                    if !self.scratch {
                        self.events.standard(Event::StandardTaken {
                            owner: s.owner,
                            by: regs.owner[i],
                            unit: s.unit,
                            bearer: regs.handle(i),
                        });
                    }
                }
            }
            c.standards.list[k] = s;
            k += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lying(left: u16) -> Standard {
        Standard {
            owner: 0,
            unit: 3,
            rank: 2,
            at: FxVec2::ZERO,
            carrier: None,
            left,
        }
    }

    #[test]
    fn a_full_field_forgets_the_one_that_lay_longest() {
        let mut all = Standards::new();
        for k in 0..MOST as u16 {
            all.plant(lying(100 - k));
        }
        all.plant(lying(240));
        assert_eq!(all.iter().count(), MOST);
        assert!(all.iter().all(|s| s.left != 100 - (MOST as u16 - 1)));
    }

    #[test]
    fn the_highest_rank_goes_to_the_next_of_its_kind() {
        let mut all = Standards::new();
        all.keep(0, 3, 2);
        all.keep(0, 3, 3);
        all.keep(1, 3, 3);
        assert_eq!(all.claim(0, 4), 0);
        assert_eq!(all.claim(0, 3), 3);
        assert_eq!(all.claim(0, 3), 2);
        assert_eq!(all.claim(0, 3), 0);
        assert_eq!(all.kept(1).count(), 1);
        for _ in 0..MOST_KEPT + 2 {
            all.keep(0, 5, 2);
        }
        assert_eq!(all.kept(0).count(), MOST_KEPT);
    }
}
