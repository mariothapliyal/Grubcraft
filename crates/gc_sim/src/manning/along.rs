//! Fighting along a wall (docs/26-fortifications.md, "Fighting along the
//! wall"): the walkway is held piece by piece, and a regiment up there
//! takes it from an enemy the same way.
//!
//! - **Along.** A melee regiment holding a stretch of an enemy's walkway
//!   makes along it, a piece every [`PACE_TICKS`], for the nearest enemy up
//!   there, then for the nearest gate. Any regiment may be sent along the
//!   walkway it stands on.
//! - **Section by section.** Against a piece an enemy holds it fights
//!   that regiment end on, a few wide, at full strength (this is no ladder's
//!   head). Every [`STEP_TICKS`] of it the side having the worse of it gives up a
//!   piece to the other, and is pushed off the wall with its last. The same
//!   goes at the head of a ladder: defenders who are losing there give up
//!   the piece they fight for, and the climbers are up.
//! - **The gate.** While they hold a piece at a gate (or its gatehouse) for
//!   [`WINCH_SECONDS`], unfought, it stands open to everyone, however its
//!   owner sets it, until they are off it.

use super::{Conquest, Hold, MAX_HELD, Phase};
use crate::combat::Block;
use crate::nav::Nav;
use crate::regiments::{RegimentHandle, Regiments};
use crate::stances::Stances;
use crate::structures::StructureHandle;
use crate::veins::foot_reaches;
use crate::{TICKS_PER_SECOND, UnitStats, Vec};
use gc_fixed::{Angle, Fx};

/// Ticks between one piece and the next along a walkway: two a second.
pub const PACE_TICKS: u16 = TICKS_PER_SECOND as u16 / 2;
/// Ticks of fighting between one piece changing hands and the next.
pub const STEP_TICKS: u16 = 5 * TICKS_PER_SECOND as u16;
/// How much the worse of the blows lately, in percent of them all, drives a
/// side off a piece.
pub const DRIVEN_PERCENT: u64 = 8;
/// Seconds a regiment must hold the wall at a gate to open it.
pub const WINCH_SECONDS: u8 = 6;
/// How far along the walkway a regiment looks for an enemy or a gate, in
/// pieces both ways.
const LOOK_PIECES: usize = 64;

impl Conquest {
    /// The wall slots enemies of hold `k` stand on (not those they only
    /// fight for), into a scratch list, which is taken: give it back with
    /// [`Conquest::give_back_foes`].
    pub(super) fn held_against(
        &mut self,
        k: usize,
        regs: &Regiments,
        stances: &Stances,
    ) -> Vec<StructureHandle> {
        let mut foes = core::mem::take(&mut self.manning.foes);
        foes.clear();
        let me = regs.owner[self.manning.holds[k].regiment.index as usize];
        let theirs = (self.manning.holds.iter().enumerate())
            .filter(|&(n, h)| {
                n != k
                    && h.held > 0
                    && regs
                        .resolve(h.regiment)
                        .is_some_and(|j| regs.fights_party(stances, me, j))
            })
            .flat_map(|(_, h)| {
                let contested = regs.climber[h.regiment.index as usize];
                h.tiles[usize::from(contested)..usize::from(h.held)].iter()
            });
        foes.extend(theirs);
        foes
    }

    pub(super) fn give_back_foes(&mut self, foes: Vec<StructureHandle>) {
        self.manning.foes = foes;
    }

    /// Whether regiment slot `r` stands on the same walkway as wall tile
    /// `h`, and so may go to it along the wall.
    fn along_to(&mut self, k: usize, h: StructureHandle) -> bool {
        if self.manning.holds[k].phase != Phase::Holding {
            return false;
        }
        let first = self.manning.holds[k].tiles[0];
        let s = &self.structures;
        let (Some(i), Some(to)) = (s.resolve(first), s.resolve(h)) else {
            return false;
        };
        let stretch = self.walkway_stretch(i);
        let on = stretch.contains(&to);
        self.give_back(stretch);
        on
    }

    /// Regiment slot `r`, if it holds the walkway wall tile `h` is on, sets
    /// off along it. Whether it did.
    pub(super) fn go_along(&mut self, r: usize, h: StructureHandle, regs: &mut Regiments) -> bool {
        let Some(k) = self.manning.find(r).filter(|_| !regs.climber[r]) else {
            return false;
        };
        if !self.along_to(k, h) {
            return false;
        }
        self.stop_work(r);
        regs.target[r] = None;
        regs.attack_target[r] = None;
        self.manning.holds[k].goal = Some(h);
        true
    }

    /// One tick of hold `k`'s regiment, slot `r`, up on a walkway: it fights
    /// for the piece before it, or goes on along the wall (see the module
    /// docs). Those pushed off the wall go into `off`.
    pub(super) fn along(
        &mut self,
        k: usize,
        r: usize,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        off: &mut Vec<RegimentHandle>,
    ) {
        let steps = regs.steps(r);
        let o = &mut self.manning.holds[k];
        o.clock = o.clock.saturating_add(steps);
        if off.contains(&o.regiment) {
            return;
        }
        if regs.climber[r] {
            self.contest(k, r, regs, stances, off);
            return;
        }
        if o.clock < PACE_TICKS || regs.engaged[r].is_some() || regs.cannot_act(r) {
            return;
        }
        o.clock = 0;
        let Some(next) = self.next_piece(k, r, regs, stances) else {
            return;
        };
        let Some(j) = self.manning.defender(next, k, regs, stances) else {
            let wide = (self.structures.resolve(next)).is_some_and(|i| self.structures.wide(i));
            // Unless friends stand there.
            if self.manning.has_room(next, k, wide, regs) {
                self.step_to(k, r, next, regs);
            }
            return;
        };
        // A piece someone else is fighting it for already is theirs.
        if regs.engaged[j].is_none() {
            self.assail(k, r, next, j, regs, units);
        }
    }

    /// Hold `k`'s regiment, slot `r`, steps along to the free piece `next`
    /// beside its own, giving up those furthest behind that it no longer
    /// needs.
    fn step_to(&mut self, k: usize, r: usize, next: StructureHandle, regs: &mut Regiments) {
        let Some(i) = self.structures.resolve(next) else {
            return;
        };
        let was = self.manning.holds[k];
        let own = &was.tiles[..usize::from(was.held)];
        let want = usize::from(regs.models[r]).clamp(1, MAX_HELD);
        let stretch = self.walkway_stretch(i);
        let s = &self.structures;
        let o = &mut self.manning.holds[k];
        o.tile = next;
        let (mut held, mut room) = (0, 0);
        for &j in &stretch {
            let t = s.handle(j);
            if room < want && (t == next || own.contains(&t)) {
                let foot = s.footprint(j);
                (o.tiles[held], o.at[held]) = (t, foot.map(|v| v as i16));
                held += 1;
                room += super::piece_room(foot);
            }
        }
        o.held = held as u8;
        self.give_back(stretch);
        self.stand(k, r, regs);
    }

    /// The next piece hold `k`'s regiment makes for along the walkway, if
    /// it has anywhere to go: where it was sent, or on an enemy's wall (or
    /// beside an enemy on its own), for a melee regiment, the nearest enemy
    /// up there or gate not yet its own.
    fn next_piece(
        &mut self,
        k: usize,
        r: usize,
        regs: &Regiments,
        stances: &Stances,
    ) -> Option<StructureHandle> {
        let hold = self.manning.holds[k];
        let held = &hold.tiles[..usize::from(hold.held)];
        if hold.goal.is_some_and(|g| held[0] == g) {
            self.manning.holds[k].goal = None;
            return None;
        }
        let from = self.structures.resolve(held[0])?;
        let theirs = stances.hostile(regs.owner[r], self.structures.owner_of(from));
        if hold.goal.is_none() && hold.shoots {
            return None;
        }
        let foes = self.held_against(k, regs, stances);
        let s = &self.structures;
        let to = match hold.goal {
            Some(g) => s.resolve(g).filter(|&i| s.walkway(i)),
            // Its own wall: only at a foe beside it.
            None if !theirs => (foes.iter()).filter_map(|&f| s.resolve(f)).find(|&f| {
                held.iter()
                    .any(|t| foot_reaches(s.footprint(t.index as usize), s.footprint(f), 0))
            }),
            None => {
                let stretch = self.walkway_stretch(from);
                let s = &self.structures;
                let looked = &stretch[..stretch.len().min(LOOK_PIECES)];
                let foe = (looked.iter()).find(|&&i| foes.contains(&s.handle(i)));
                let gate = || {
                    // A gate it holds the wall at already keeps it there.
                    let gates = |i: usize| {
                        s.standing().any(|g| {
                            s.is_gate(g)
                                && s.finished(g)
                                && foot_reaches(s.footprint(g), s.footprint(i), 0)
                        })
                    };
                    let here = held.iter().any(|t| gates(t.index as usize));
                    (looked.iter()).find(|&&i| !here && gates(i))
                };
                let to = foe.or_else(gate).copied();
                self.give_back(stretch);
                to
            }
        };
        self.give_back_foes(foes);
        let to = to?;
        // The way there: outwards from it, the first piece this regiment
        // holds, and the piece before that touching it.
        let stretch = self.walkway_stretch(to);
        let s = &self.structures;
        let at = (stretch.iter()).position(|&i| held.contains(&s.handle(i)));
        let next = at.and_then(|at| {
            let foot = s.footprint(stretch[at]);
            (stretch[..at].iter())
                .find(|&&i| foot_reaches(s.footprint(i), foot, 0))
                .map(|&i| s.handle(i))
        });
        // On the piece it was sent to, but not from its first: done.
        if at == Some(0) {
            self.manning.holds[k].goal = None;
        }
        self.give_back(stretch);
        next
    }

    /// Hold `k`'s regiment, slot `r`, falls on slot `j` for the piece `t` it
    /// holds, beside one of `k`'s own: end on along the wall.
    fn assail(
        &mut self,
        k: usize,
        r: usize,
        t: StructureHandle,
        j: usize,
        regs: &mut Regiments,
        units: &[UnitStats],
    ) {
        let s = &self.structures;
        let Some(i) = s.resolve(t) else {
            return;
        };
        let foot = s.footprint(i);
        let o = &mut self.manning.holds[k];
        let held = usize::from(o.held);
        // From the nearest of its own pieces.
        let Some(near) = (o.tiles[..held].iter())
            .position(|m| foot_reaches(s.footprint(m.index as usize), foot, 0))
        else {
            return;
        };
        let from = s.centre(o.tiles[near].index as usize);
        o.tiles[..held].swap(0, near);
        o.at[..held].swap(0, near);
        let n = (held + 1).min(MAX_HELD);
        o.tiles.copy_within(0..n - 1, 1);
        o.at.copy_within(0..n - 1, 1);
        (o.tiles[0], o.at[0]) = (t, foot.map(|v| v as i16));
        (o.held, o.tile, o.along, o.clock) = (n as u8, t, true, 0);
        regs.formation[r] = crate::Formation::Line;
        regs.leave_fight(r);
        let out = Angle::of_vec(from - s.centre(i));
        let front = crate::siege_kit::head_front(true);
        regs.place(regs.handle(r), from, out.wrapping_add(Angle::HALF), front);
        // Up against the near end of the block it falls on.
        let (them, me) = (Block::of(regs, units, j), Block::of(regs, units, r));
        let end = if (from - them.centre).dot(them.right) < Fx::ZERO {
            them.right * -Fx::ONE
        } else {
            them.right
        };
        regs.position[r] = them.centre + end * (them.half_width + me.half_depth);
        regs.facing[r] = Angle::of_vec(end * -Fx::ONE);
        regs.on_wall[r] = true;
        regs.climber[r] = true;
        regs.towered[r] = true;
    }

    /// One tick of the fight for the piece hold `k`'s regiment, slot `r`,
    /// falls on: every [`STEP_TICKS`] whoever is being driven gives up a
    /// piece.
    fn contest(
        &mut self,
        k: usize,
        r: usize,
        regs: &mut Regiments,
        stances: &Stances,
        off: &mut Vec<RegimentHandle>,
    ) {
        let o = self.manning.holds[k];
        let Some(j) = self.manning.defender(o.tile, k, regs, stances) else {
            return;
        };
        if o.clock < STEP_TICKS || regs.engaged[r].is_none() {
            return;
        }
        self.manning.holds[k].clock = 0;
        // Who has had the worse of it lately.
        let (dealt, taken) = (u64::from(regs.pressing[r]), u64::from(regs.pressed[r]));
        let clear = dealt.abs_diff(taken) * 100 >= (dealt + taken) * DRIVEN_PERCENT;
        if clear && dealt > taken {
            let Some(d) = self.manning.find(j) else {
                return;
            };
            self.give_up(d, j, o.tile, regs, off);
            regs.leave_fight(r);
            // (`man_walls` puts it on the piece next tick.)
        } else if clear && taken > dealt && o.along {
            // Thrown back: off the piece it came from too.
            let own = o.tiles[1.min(usize::from(o.held) - 1)];
            self.manning.holds[k].along = false;
            regs.leave_fight(r);
            (regs.climber[r], regs.towered[r]) = (false, false);
            self.drop_piece(k, o.tile);
            self.give_up(k, r, own, regs, off);
        }
    }

    /// Hold `k`'s regiment, slot `r`, gives up piece `t`, and any it cuts
    /// off from most of the rest, and stands on what it has left; with none
    /// left it is pushed off the wall (into `off`).
    fn give_up(
        &mut self,
        k: usize,
        r: usize,
        t: StructureHandle,
        regs: &mut Regiments,
        off: &mut Vec<RegimentHandle>,
    ) {
        self.drop_piece(k, t);
        regs.leave_fight(r);
        self.draw_in(k, r, regs, off);
    }

    /// Hold `k`'s regiment, slot `r`, stands on the most of its pieces that
    /// still join up; with none left it is off the wall (into `off`).
    fn draw_in(&mut self, k: usize, r: usize, regs: &mut Regiments, off: &mut Vec<RegimentHandle>) {
        self.keep_together(k);
        if self.manning.holds[k].held == 0 {
            off.push(regs.handle(r));
        } else {
            self.stand(k, r, regs);
        }
    }

    /// Hold `k`'s regiment, slot `r`, off the pieces it holds that have been
    /// beaten down to gaps (see [`crate::breaches`]): it draws in on the
    /// rest, and is off the wall (into `off`) with none left.
    pub(super) fn leave_gaps(
        &mut self,
        k: usize,
        r: usize,
        regs: &mut Regiments,
        off: &mut Vec<RegimentHandle>,
    ) {
        self.manning.holds[k].along = false;
        (regs.climber[r], regs.towered[r]) = (false, false);
        while let Some(t) = {
            let o = &self.manning.holds[k];
            (o.tiles[..usize::from(o.held)].iter().copied())
                .find(|t| self.structures.gapped[t.index as usize])
        } {
            self.drop_piece(k, t);
        }
        regs.leave_fight(r);
        self.draw_in(k, r, regs, off);
    }

    /// Hold `k` no longer holds piece `t`.
    fn drop_piece(&mut self, k: usize, t: StructureHandle) {
        let o = &mut self.manning.holds[k];
        let held = usize::from(o.held);
        if let Some(n) = o.tiles[..held].iter().position(|&h| h == t) {
            o.tiles.copy_within(n + 1..held, n);
            o.at.copy_within(n + 1..held, n);
            o.held -= 1;
        }
    }

    /// Of the pieces hold `k` holds, only the most that still join up.
    fn keep_together(&mut self, k: usize) {
        let o = &mut self.manning.holds[k];
        let held = usize::from(o.held);
        let mut part = [usize::MAX; MAX_HELD];
        let mut best = (0, 0);
        for n in 0..held {
            if part[n] != usize::MAX {
                continue;
            }
            part[n] = n;
            let mut size = 1;
            loop {
                let grown = (0..held).find(|&m| {
                    part[m] == usize::MAX
                        && (0..held).any(|p| {
                            part[p] == n
                                && foot_reaches(o.at[p].map(i32::from), o.at[m].map(i32::from), 0)
                        })
                });
                let Some(m) = grown else {
                    break;
                };
                part[m] = n;
                size += 1;
            }
            if size > best.0 {
                best = (size, n);
            }
        }
        let mut kept = 0;
        for n in 0..held {
            if part[n] == best.1 {
                o.tiles[kept] = o.tiles[n];
                o.at[kept] = o.at[n];
                kept += 1;
            }
        }
        o.held = kept as u8;
        o.tile = o.tiles[0];
    }

    /// The climbers of hold `k`, slot `r`, whose way is clear after a fight
    /// along the wall: they stand on the piece they fought for and their
    /// own.
    pub(super) fn win_piece(&mut self, k: usize, r: usize, regs: &mut Regiments) {
        let o = &mut self.manning.holds[k];
        (o.along, o.clock) = (false, 0);
        (regs.climber[r], regs.towered[r]) = (false, false);
        self.stand(k, r, regs);
    }

    /// Those pushed off the wall this tick come down at its foot, shaken
    /// into disorder.
    pub(super) fn push_off(
        &mut self,
        off: Vec<RegimentHandle>,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &Nav,
    ) {
        for &h in &off {
            let Some(r) = regs.resolve(h) else {
                continue;
            };
            if let Some(k) = self.manning.find(r) {
                let foot = self.manning.holds[k].foot;
                self.come_down(k, foot, regs, units, nav);
                regs.disorder(r);
            }
        }
        self.manning.off = off;
    }

    /// Once a second: gates an enemy holds the wall at are winched open
    /// ([`WINCH_SECONDS`]), and those it is off again are their owners'.
    pub(super) fn winch_gates(&mut self, regs: &Regiments, stances: &Stances) {
        for g in 0..self.structures.slots() {
            let s = &self.structures;
            if !s.stands(g) || !s.is_gate(g) {
                continue;
            }
            let foot = s.footprint(g);
            let owner = s.owner_of(g);
            let at_winch = |o: &Hold| {
                let Some(r) = regs.resolve(o.regiment) else {
                    return false;
                };
                o.phase == Phase::Holding
                    && !regs.climber[r]
                    && (o.at[..usize::from(o.held)].iter())
                        .any(|&at| foot_reaches(at.map(i32::from), foot, 0))
            };
            // Not while its own side is there too, or they are fighting.
            let (mut foes, mut friends) = (false, false);
            for o in self.manning.holds.iter().filter(|o| at_winch(o)) {
                let r = o.regiment.index as usize;
                if stances.hostile(regs.owner[r], owner) {
                    foes |= regs.engaged[r].is_none();
                } else {
                    friends = true;
                }
            }
            let was = s.winched[g];
            let now = if foes && !friends {
                (was + 1).min(WINCH_SECONDS)
            } else {
                0
            };
            self.structures.winched[g] = now;
            if was < WINCH_SECONDS && now == WINCH_SECONDS {
                let handle = self.structures.handle(g);
                self.structures.seized.push(handle);
            }
        }
    }
}

const _: () = assert!(LOOK_PIECES <= super::STAIR_TILES);
