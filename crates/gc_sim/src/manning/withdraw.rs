//! Falling back from a wall (docs/26-fortifications.md, "Falling back"):
//! one order ([`Command::LeaveWall`]) sends everyone its player has on, or
//! making for, a wall back to the next one, or to the keep.
//!
//! - **Where.** The nearest other walkway of theirs that lies nearer the
//!   keep (their nearest main building) than the wall they leave; with none
//!   they draw up before the keep, facing it. One with no room on the next
//!   wall goes on to the keep.
//! - **The gate.** The gates of the wall they fall back to (or, bound for
//!   the keep, of the one they leave) let them in as they are set to, and
//!   are Locked behind the last of them: once every one is up on the wall,
//!   or at the keep, or lost, or [`GIVE_UP_TICKS`] have passed.

use super::{Phase, STAIR_TILES};
use crate::conquest::Conquest;
use crate::gates::{GATEWAY, GateMode};
use crate::regiments::{RegimentHandle, Regiments};
use crate::structures::StructureHandle;
use crate::veins::{foot_reaches, within};
use crate::{Command, PlayerCommand, PlayerId, StateHasher, TICKS_PER_SECOND, Vec, World};
use gc_fixed::{Angle, Fx, FxVec2};

/// How long a gate waits for stragglers.
pub const GIVE_UP_TICKS: u32 = 60 * TICKS_PER_SECOND;
/// How far before the keep they draw up, and how far apart, in tiles.
const KEEP_STAND: i32 = 6;
const KEEP_APART: i32 = 9;

/// Those falling back, and the gates to shut behind them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Leaving {
    men: Vec<(PlayerId, RegimentHandle)>,
    gates: Vec<(PlayerId, StructureHandle, u32)>,
}

impl Leaving {
    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if self.gates.is_empty() {
            return;
        }
        h.u32(self.gates.len() as u32);
        for &(p, r) in &self.men {
            h.u8(p);
            h.u32(r.index);
            h.u16(r.generation);
        }
        for &(p, g, by) in &self.gates {
            h.u8(p);
            h.u32(g.index);
            h.u16(g.generation);
            h.u32(by);
        }
    }
}

/// Where a wall's men fall back to (see [`World::fall_back_from`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refuge {
    /// The next wall in: a piece of it.
    Wall(StructureHandle),
    /// The keep.
    Keep(StructureHandle),
}

impl World {
    /// The regiments of `player` a [`Command::LeaveWall`] at wall piece `h`
    /// would send back, and where to; `None` if there are none, or nowhere.
    pub fn fall_back_from(
        &self,
        player: PlayerId,
        h: StructureHandle,
    ) -> Option<(Vec<RegimentHandle>, Refuge)> {
        let c = self.conquest.as_ref()?;
        let (men, refuge, _) = c.fall_back(player, h, &self.regiments)?;
        Some((men, refuge))
    }

    /// [`Command::LeaveWall`]: `player`'s men on the wall piece `h` is part
    /// of fall back (see the module docs). False if there are none.
    pub(crate) fn leave_the_wall(&mut self, player: PlayerId, h: StructureHandle) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        let Some((men, refuge, gates)) = c.fall_back(player, h, &self.regiments) else {
            return false;
        };
        let s = &c.structures;
        let from = s.centre(h.index as usize);
        let keep = s
            .nearest_main(player, from)
            .map(crate::structures::footprint_centre);
        for (n, &regiment) in men.iter().enumerate() {
            let at = self.regiments.position[regiment.index as usize];
            let up = match refuge {
                Refuge::Wall(w) => {
                    let piece = self.piece_near(w, at);
                    self.apply(&PlayerCommand {
                        player,
                        command: Command::ManWall {
                            regiment,
                            structure: piece,
                        },
                    })
                }
                Refuge::Keep(_) => false,
            };
            if up {
                continue;
            }
            let Some(keep) = keep else {
                continue;
            };
            // Drawn up in a row before the keep, facing where they came from.
            let out = Angle::of_vec(from - keep);
            let (ahead, beside) = (out.to_vec(), out.wrapping_add(Angle::QUARTER).to_vec());
            let place = 2 * n as i32 - (men.len() as i32 - 1);
            let target = keep
                + ahead * Fx::from_int(KEEP_STAND)
                + beside * Fx::from_ratio(place * KEEP_APART, 2);
            self.apply(&PlayerCommand {
                player,
                command: Command::MoveTo {
                    regiment,
                    target,
                    facing: Some(out),
                    files: 0,
                    pace: Fx::ZERO,
                    brigade: 0,
                },
            });
        }
        let by = self.tick + GIVE_UP_TICKS;
        if let Some(c) = &mut self.conquest {
            let l = &mut c.manning.leaving;
            l.men.retain(|(_, r)| !men.contains(r));
            l.men.extend(men.iter().map(|&r| (player, r)));
            l.gates.retain(|(_, g, _)| !gates.contains(g));
            l.gates.extend(gates.iter().map(|&g| (player, g, by)));
        }
        true
    }

    /// The piece nearest `at` of the walkway wall piece `w` is part of.
    fn piece_near(&self, w: StructureHandle, at: FxVec2) -> StructureHandle {
        let Some(c) = &self.conquest else {
            return w;
        };
        let s = &c.structures;
        (c.walkway_of(w.index as usize).into_iter())
            .min_by_key(|&i| (s.centre(i) - at).length())
            .map_or(w, |i| s.handle(i))
    }
}

impl Conquest {
    /// Every piece with a walkway of the wall slot `i` is part of, on past
    /// its gates (a plain Gate bears nobody).
    fn walkway_of(&self, i: usize) -> Vec<usize> {
        let s = &self.structures;
        let owner = s.owner_of(i);
        let walk = |j: usize| {
            s.shares(s.owner_of(j), owner)
                && (s.walkway(j) || s.is_gate(j))
                && s.finished(j)
                && s.powered(j)
        };
        let (mut out, mut others) = (Vec::new(), Vec::new());
        s.stretch(i, walk, s.slots().max(STAIR_TILES), &mut out, &mut others);
        out.retain(|&j| s.walkway(j));
        out
    }

    /// Who falls back from wall piece `h`, where to, and the gates to shut
    /// behind them.
    fn fall_back(
        &self,
        player: PlayerId,
        h: StructureHandle,
        regs: &Regiments,
    ) -> Option<(Vec<RegimentHandle>, Refuge, Vec<StructureHandle>)> {
        let s = &self.structures;
        let i = s.usable(h, player).filter(|&i| s.walkway(i))?;
        let wall = self.walkway_of(i);
        let on = |t: StructureHandle| s.resolve(t).is_some_and(|j| wall.contains(&j));
        let men: Vec<RegimentHandle> = (self.manning.holds.iter())
            .filter(|o| {
                let theirs = (regs.resolve(o.regiment)).is_some_and(|r| regs.owner[r] == player);
                theirs && !o.ladder && on(o.tile)
            })
            .map(|o| o.regiment)
            .collect();
        if men.is_empty() {
            return None;
        }
        let from = s.centre(i);
        let main = |i: &usize| s.stats_of(*i).role == crate::structures::Role::Main;
        let keep = (s.finished_of(player).filter(main))
            .min_by_key(|&m| ((s.centre(m) - from).length(), m))?;
        let near = |j: usize| (s.centre(j) - s.centre(keep)).length();
        // How near the keep the wall they leave comes: the next one in is
        // nearer all along.
        let out = wall.iter().map(|&j| near(j)).min()?;
        let next = (s.standing())
            .filter(|&j| {
                s.shares(s.owner_of(j), player)
                    && s.walkway(j)
                    && s.finished(j)
                    && s.powered(j)
                    && !wall.contains(&j)
                    && near(j) < out
            })
            .min_by_key(|&j| ((s.centre(j) - from).length(), j));
        let line = match next {
            Some(j) => self.walkway_of(j),
            None => wall,
        };
        let gates = (s.standing())
            .filter(|&g| {
                s.is_gate(g)
                    && s.owner_of(g) == player
                    && s.finished(g)
                    && (line.iter()).any(|&j| foot_reaches(s.footprint(j), s.footprint(g), 0))
            })
            .map(|g| s.handle(g))
            .collect();
        let refuge = next.map_or(Refuge::Keep(s.handle(keep)), |j| Refuge::Wall(s.handle(j)));
        Some((men, refuge, gates))
    }

    /// Once a second: gates whose last man is in are Locked.
    pub(super) fn shut_behind(&mut self, regs: &Regiments, tick: u32) {
        if self.manning.leaving.gates.is_empty() {
            return;
        }
        let mut leaving = core::mem::take(&mut self.manning.leaving);
        let s = &self.structures;
        leaving.men.retain(|&(_, h)| {
            let Some(r) = regs.resolve(h).filter(|&r| !regs.morale_state[r].broken()) else {
                return false;
            };
            let on_way = |k: usize| self.manning.holds[k].phase != Phase::Holding;
            regs.target[r].is_some() || self.manning.find(r).is_some_and(on_way)
        });
        let mut shut = Vec::new();
        leaving.gates.retain(|&(p, g, by)| {
            let Some(i) = s.resolve(g) else {
                return false;
            };
            let foot = s.footprint(i);
            let coming = leaving.men.iter().any(|&(q, _)| q == p);
            let in_the_way = (0..regs.alive.len()).any(|r| {
                regs.alive[r]
                    && !regs.on_wall[r]
                    && s.shares(p, regs.owner[r])
                    && within(foot, regs.position[r], GATEWAY)
            });
            if tick < by && (coming || in_the_way) {
                return true;
            }
            shut.push(i);
            false
        });
        if leaving.gates.is_empty() {
            leaving.men.clear();
        }
        self.manning.leaving = leaving;
        for i in shut {
            self.structures.set_gate(i, GateMode::Locked);
        }
    }
}
