//! Fighting along a wall (docs/26-fortifications.md, "Fighting along the
//! wall"): the walkway is held piece by piece, and a regiment up there
//! takes it from an enemy the same way.
//!
//! - **Along.** A melee regiment holding a stretch of an enemy's walkway
//!   makes along it, a piece every [`PACE_TICKS`], for the nearest enemy up
//!   there, then for the nearest gate. Any regiment may be sent along the
//!   walkway it stands on.
//! - **To where it is needed.** A melee regiment on its own side's wall,
//!   with nobody coming up its own stretch, goes along by itself to the
//!   nearest place enemies climb or stand that no friend holds (see
//!   [`Conquest::threatened`]).
//! - **Hold.** A regiment told to hold keeps to its stretch: none of the
//!   above, unless it is sent.
//! - **Section by section.** Against a piece an enemy holds it fights
//!   that regiment end on, a few wide, at full strength (this is no ladder's
//!   head). Every [`STEP_TICKS`] of it the side having the worse of it gives up a
//!   piece to the other, and is pushed off the wall with its last. The same
//!   goes at the head of a ladder: defenders who are losing there give up
//!   the piece they fight for, and the climbers are up.
//! - **The gate.** While they hold a piece at a gate (or its gatehouse) for
//!   [`WINCH_SECONDS`], unfought, it stands open to everyone, however its
//!   owner sets it, until they are off it.

use super::{Conquest, Hold, MAX_HELD, Manning, Phase};
use crate::combat::Block;
use crate::nav::Nav;
use crate::regiments::{RegimentHandle, Regiments};
use crate::stances::Stances;
use crate::structures::{StructureHandle, Structures};
use crate::veins::foot_reaches;
use crate::{TICKS_PER_SECOND, UnitStats, Vec};
use gc_fixed::{Angle, Fx, FxVec2};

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

impl Structures {
    /// Whether building slot `g` is a finished gate against wall slot `i`.
    pub(super) fn gate_by(&self, g: usize, i: usize) -> bool {
        self.is_gate(g) && self.finished(g) && foot_reaches(self.footprint(g), self.footprint(i), 0)
    }

    /// From the middle of wall slot `i` to the ground beside it: square to
    /// the wall as drawn, or to `along` where it is no drawn line.
    pub(super) fn across(&self, i: usize, along: FxVec2) -> FxVec2 {
        let [x0, y0, x1, y1] = self.line[i];
        let line = match FxVec2::from_ints(i32::from(x1 - x0), i32::from(y1 - y0)) {
            FxVec2::ZERO => along,
            line => line,
        };
        Angle::of_vec(FxVec2::new(line.y * -Fx::ONE, line.x)).to_vec() * Fx::from_ratio(3, 2)
    }
}

impl Manning {
    /// Whether another regiment is up against hold `k`'s for a piece of it.
    fn assailed(&self, k: usize, regs: &Regiments) -> bool {
        let mine = &self.holds[k].tiles[..usize::from(self.holds[k].held)];
        (self.holds.iter().enumerate()).any(|(n, h)| {
            n != k
                && h.phase == Phase::Holding
                && regs.climber[h.regiment.index as usize]
                && mine.contains(&h.tile)
        })
    }
}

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

    /// Regiment `h`, told to Hold, goes no further along its wall.
    pub(crate) fn halt_along(&mut self, h: RegimentHandle) {
        if let Some(k) = self.manning.find(h.index as usize) {
            self.manning.holds[k].goal = None;
        }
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
        // (An order, as any other, lifts Hold.)
        regs.hold[r] = false;
        true
    }

    /// One tick of hold `k`'s regiment, slot `r`, up on a walkway: it fights
    /// for the piece before it, or goes on along the wall (see the module
    /// docs). Those pushed off the wall go into `off`. Whether the hold is
    /// gone: with friends in its way it goes down, to climb again where it
    /// was sent.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn along(
        &mut self,
        k: usize,
        r: usize,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        nav: &Nav,
        off: &mut Vec<RegimentHandle>,
    ) -> bool {
        let steps = regs.steps(r);
        let o = &mut self.manning.holds[k];
        o.clock = o.clock.saturating_add(steps);
        if regs.climber[r] {
            self.contest(k, r, regs, stances, off);
            return false;
        }
        if o.clock < PACE_TICKS || regs.engaged[r].is_some() || regs.cannot_act(r) {
            return false;
        }
        o.clock = 0;
        // Someone falling on it, though not yet at blows: it stands.
        if self.manning.assailed(k, regs) {
            return false;
        }
        let Some(next) = self.next_piece(k, r, regs, stances) else {
            return false;
        };
        let Some(j) = self.manning.defender(next, k, regs, stances) else {
            let wide = (self.structures.resolve(next)).is_some_and(|i| self.structures.wide(i));
            if self.manning.has_room(next, k, wide, regs) {
                self.step_to(k, r, next, regs, nav);
                return false;
            }
            // Friends stand there: round them by the ground, if sent past.
            let hold = self.manning.holds[k];
            let Some(goal) = hold.goal else {
                return false;
            };
            self.set_off(r, goal, hold.ladder, None, regs, units, nav);
            return true;
        };
        // One in a fight already, or about to be, is someone else's.
        let busy = regs.engaged[j].is_some()
            || regs.climber[j]
            || (self.manning.find(j)).is_some_and(|d| self.manning.assailed(d, regs));
        if !busy {
            self.assail(k, r, next, j, regs, units);
        }
        false
    }

    /// Hold `k`'s regiment, slot `r`, steps along to the free piece `next`
    /// beside its own, giving up those furthest behind that it no longer
    /// needs. It comes down beside where it stands, on the side it would
    /// have.
    fn step_to(
        &mut self,
        k: usize,
        r: usize,
        next: StructureHandle,
        regs: &mut Regiments,
        nav: &Nav,
    ) {
        let s = &self.structures;
        let Some(i) = s.resolve(next) else {
            return;
        };
        let was = self.manning.holds[k];
        let want = usize::from(regs.models[r]).clamp(1, MAX_HELD);
        let o = &mut self.manning.holds[k];
        o.tile = next;
        let foot = s.footprint(i);
        (o.tiles[0], o.at[0]) = (next, foot.map(|v| v as i16));
        let (mut held, mut room) = (1, super::piece_room(foot));
        // Its own pieces, out from that one.
        let mut from = 0;
        while from < held && room < want && held < MAX_HELD {
            let edge = o.at[from].map(i32::from);
            let more = (0..usize::from(was.held)).find(|&n| {
                !o.tiles[..held].contains(&was.tiles[n])
                    && foot_reaches(was.at[n].map(i32::from), edge, 0)
            });
            let Some(n) = more else {
                from += 1;
                continue;
            };
            (o.tiles[held], o.at[held]) = (was.tiles[n], was.at[n]);
            held += 1;
            room += super::piece_room(was.at[n].map(i32::from));
        }
        o.held = held as u8;
        // A climber came down inside where it is; a wall's own men on the
        // side they were sent from.
        let centre = s.centre(i);
        let across = s.across(i, centre - s.centre(was.tiles[0].index as usize));
        let side = if was.ladder { was.foot } else { was.from };
        let by = |p: FxVec2| (!nav.clear_line(regs.tread(r), side, p), (p - side).length());
        let (a, b) = (centre + across, centre - across);
        let (near, far) = if by(a) <= by(b) { (a, b) } else { (b, a) };
        o.foot = near;
        if was.ladder {
            o.from = far;
        }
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
        let from = self.structures.resolve(held[0])?;
        let theirs = stances.hostile(regs.owner[r], self.structures.owner_of(from));
        if hold.goal.is_none() && (hold.shoots || regs.hold[r]) {
            return None;
        }
        let mut foes = self.held_against(k, regs, stances);
        let s = &self.structures;
        let to = match hold.goal {
            Some(g) => s.resolve(g).filter(|&i| s.walkway(i)),
            // Its own wall: at a foe beside it, or where it is needed.
            None if !theirs => {
                let beside = (foes.iter()).filter_map(|&f| s.resolve(f)).find(|&f| {
                    held.iter()
                        .any(|t| foot_reaches(s.footprint(t.index as usize), s.footprint(f), 0))
                });
                beside.or_else(|| self.threatened(k, r, from, &mut foes, regs, stances))
            }
            None => {
                // A gate it holds the wall at already keeps it there.
                let by_gate = (s.standing()).any(|g| {
                    let by = |t: &StructureHandle| s.gate_by(g, t.index as usize);
                    held.iter().any(by)
                });
                if by_gate && foes.is_empty() {
                    None
                } else {
                    let stretch = self.walkway_stretch(from);
                    let s = &self.structures;
                    let looked = &stretch[..stretch.len().min(LOOK_PIECES)];
                    let foe = (looked.iter()).position(|&i| foes.contains(&s.handle(i)));
                    let gate = || {
                        (s.standing().filter(|_| !by_gate))
                            .filter_map(|g| looked.iter().position(|&i| s.gate_by(g, i)))
                            .min()
                    };
                    let to = foe.or_else(gate).map(|n| looked[n]);
                    self.give_back(stretch);
                    to
                }
            }
        };
        self.give_back_foes(foes);
        let Some(to) = to else {
            // What it was sent to is gone.
            self.manning.holds[k].goal = None;
            return None;
        };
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
        // There, or cut off from there: on its own way again.
        if at.is_none_or(|at| at == 0) {
            self.manning.holds[k].goal = None;
        }
        self.give_back(stretch);
        next
    }

    /// The piece of its own side's walkway, out from wall slot `from`, that
    /// hold `k`'s regiment, slot `r`, is needed at: the nearest one that
    /// enemies are up their ladders at or stand on (`foes`), with none of
    /// its side's melee regiments on it. None while enemies come up its own
    /// stretch.
    fn threatened(
        &mut self,
        k: usize,
        r: usize,
        from: usize,
        foes: &mut Vec<StructureHandle>,
        regs: &Regiments,
        stances: &Stances,
    ) -> Option<usize> {
        let me = regs.owner[r];
        let holds = &self.manning.holds;
        let climbed = holds.iter().filter_map(|h| {
            let j = regs.resolve(h.regiment)?;
            // On its ladders, or up them and fighting for a piece.
            let at = match h.phase {
                Phase::Climbing(_) if h.ladder => h.tile,
                Phase::Holding if regs.climber[j] => h.tiles[0],
                _ => return None,
            };
            regs.fights_party(stances, me, j).then_some(at)
        });
        let own = &holds[k].tiles[..usize::from(holds[k].held)];
        let taken = foes.len();
        foes.extend(climbed);
        if foes[taken..].iter().any(|t| own.contains(t)) {
            return None;
        }
        // Those its side's foot keep already need nobody else.
        foes.retain(|t| {
            !holds.iter().any(|h| {
                !h.shoots
                    && h.tiles[..usize::from(h.held)].contains(t)
                    && !regs.fights_party(stances, me, h.regiment.index as usize)
            })
        });
        if foes.is_empty() {
            return None;
        }
        let stretch = self.walkway_stretch(from);
        let s = &self.structures;
        let to = (stretch.iter().take(LOOK_PIECES))
            .find(|&&i| foes.contains(&s.handle(i)))
            .copied();
        self.give_back(stretch);
        to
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
        if o.clock < STEP_TICKS || regs.engaged[r].is_none() {
            return;
        }
        let Some(j) = self.manning.defender(o.tile, k, regs, stances) else {
            return;
        };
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
        self.break_off(k, r, regs);
        self.drop_piece(k, t);
        self.draw_in(k, r, regs, off);
    }

    /// Hold `k`'s regiment, slot `r`, leaves its fight, and one for a piece
    /// along the wall is off that piece.
    fn break_off(&mut self, k: usize, r: usize, regs: &mut Regiments) {
        let o = &mut self.manning.holds[k];
        let (along, tile) = (o.along, o.tile);
        o.along = false;
        (regs.climber[r], regs.towered[r]) = (false, false);
        regs.leave_fight(r);
        if along {
            self.drop_piece(k, tile);
        }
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
        self.break_off(k, r, regs);
        while let Some(t) = {
            let o = &self.manning.holds[k];
            (o.tiles[..usize::from(o.held)].iter().copied())
                .find(|t| self.structures.gapped[t.index as usize])
        } {
            self.drop_piece(k, t);
        }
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
        for (n, _) in part[..held].iter().enumerate().filter(|p| *p.1 == best.1) {
            o.tiles[kept] = o.tiles[n];
            o.at[kept] = o.at[n];
            kept += 1;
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
