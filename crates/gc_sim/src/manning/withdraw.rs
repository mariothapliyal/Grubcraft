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
use crate::veins::within;
use crate::{Command, PlayerCommand, PlayerId, StateHasher, TICKS_PER_SECOND, Vec, World};
use gc_fixed::{Angle, Fx, FxVec2};

/// How long a gate waits for stragglers.
pub const GIVE_UP_TICKS: u32 = 60 * TICKS_PER_SECOND;
/// How far before the keep they draw up, and how far apart, in tiles.
const KEEP_STAND: i32 = 6;
const KEEP_APART: i32 = 9;

/// One wall's men falling back, and the gates to shut behind them.
#[derive(Clone, Debug)]
pub(crate) struct Withdrawal {
    player: PlayerId,
    men: Vec<RegimentHandle>,
    gates: Vec<StructureHandle>,
    /// The tick it waits for stragglers till.
    by: u32,
}

impl Withdrawal {
    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        h.u8(self.player);
        h.u32(self.by);
        h.u32(self.men.len() as u32);
        for r in &self.men {
            h.u32(r.index);
            h.u16(r.generation);
        }
        h.u32(self.gates.len() as u32);
        for g in &self.gates {
            h.u32(g.index);
            h.u16(g.generation);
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
        let Some(keep) = s.main_near(player, from).map(|m| s.centre(m)) else {
            return false;
        };
        // The pieces of the next wall, and where each is.
        let next: Vec<(StructureHandle, FxVec2)> = match refuge {
            Refuge::Wall(w) => (c.walkway_of(w.index as usize).into_iter())
                .map(|i| (s.handle(i), s.centre(i)))
                .collect(),
            Refuge::Keep(_) => Vec::new(),
        };
        for (n, &regiment) in men.iter().enumerate() {
            let r = regiment.index as usize;
            // It turns its back on whoever it fights up there.
            if self.regiments.on_wall[r] {
                self.regiments.leave_fight(r);
            }
            let at = self.regiments.position[r];
            let piece = next.iter().min_by_key(|&&(_, p)| (p - at).length());
            let up = piece.is_some_and(|&(structure, _)| {
                self.apply(&PlayerCommand {
                    player,
                    command: Command::ManWall {
                        regiment,
                        structure,
                    },
                })
            });
            // As any order of its own would, it drops what it had in hand.
            self.regiments.fresh(regiment, None);
            self.call_off_cast(regiment);
            self.release_steering(regiment);
            if up {
                continue;
            }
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
            let leaving = &mut c.manning.leaving;
            for l in leaving.iter_mut() {
                l.men.retain(|r| !men.contains(r));
                l.gates.retain(|g| !gates.contains(g));
            }
            if !gates.is_empty() {
                leaving.push(Withdrawal {
                    player,
                    men,
                    gates,
                    by,
                });
            }
        }
        true
    }
}

impl Conquest {
    /// Every piece with a walkway of the wall slot `i` is part of, on past
    /// its gates (a plain Gate bears nobody).
    fn walkway_of(&self, i: usize) -> Vec<usize> {
        let s = &self.structures;
        let owner = s.owner_of(i);
        let gate = |j: usize| s.is_gate(j) && s.finished(j) && s.shares(s.owner_of(j), owner);
        let walk = |j: usize| s.walkable_by(j, owner) || gate(j);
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
                // Where it stands, or on its way up, is bound.
                let held = &o.tiles[..usize::from(o.held)];
                theirs
                    && !o.ladder
                    && (held.iter().any(|&t| on(t)) || held.is_empty() && on(o.tile))
            })
            .map(|o| o.regiment)
            .collect();
        if men.is_empty() {
            return None;
        }
        let from = s.centre(i);
        let keep = s.main_near(player, from)?;
        let near = |j: usize| (s.centre(j) - s.centre(keep)).length();
        // How near the keep the wall they leave comes: the next one in is
        // nearer all along.
        let out = wall.iter().map(|&j| near(j)).min()?;
        let next = (s.standing())
            .filter(|&j| s.walkable_by(j, player) && !wall.contains(&j) && near(j) < out)
            .min_by_key(|&j| ((s.centre(j) - from).length(), j));
        let line = match next {
            Some(j) => self.walkway_of(j),
            None => wall,
        };
        let gates = (s.standing())
            .filter(|&g| s.shares(s.owner_of(g), player) && line.iter().any(|&j| s.gate_by(g, j)))
            .map(|g| s.handle(g))
            .collect();
        let refuge = next.map_or(Refuge::Keep(s.handle(keep)), |j| Refuge::Wall(s.handle(j)));
        Some((men, refuge, gates))
    }

    /// Once a second: gates whose last man is in are Locked.
    pub(super) fn shut_behind(&mut self, regs: &Regiments, tick: u32) {
        let mut leaving = core::mem::take(&mut self.manning.leaving);
        leaving.retain_mut(|l| {
            l.men.retain(|&h| {
                let Some(r) = regs.resolve(h).filter(|&r| !regs.morale_state[r].broken()) else {
                    return false;
                };
                let on_way = |k: usize| self.manning.holds[k].phase != Phase::Holding;
                regs.target[r].is_some() || self.manning.find(r).is_some_and(on_way)
            });
            let s = &mut self.structures;
            l.gates.retain(|&g| {
                let Some(i) = s.resolve(g) else {
                    return false;
                };
                let foot = s.footprint(i);
                let in_the_way = || {
                    (0..regs.alive.len()).any(|r| {
                        regs.alive[r]
                            && !regs.on_wall[r]
                            && s.shares(l.player, regs.owner[r])
                            && within(foot, regs.position[r], GATEWAY)
                    })
                };
                let wait = tick < l.by && (!l.men.is_empty() || in_the_way());
                if !wait {
                    s.set_gate(i, GateMode::Locked);
                }
                wait
            });
            !l.gates.is_empty()
        });
        self.manning.leaving = leaving;
    }
}
