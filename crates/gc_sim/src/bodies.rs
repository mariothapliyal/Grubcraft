//! Every soldier a body (option C, docs/28-soldier-combat.md stage 7),
//! stage 1: men near a fight stand where their bodies are pushed to, not
//! only on their slots.
//!
//! A regiment is **asleep** while nothing can push its men: they stand on
//! their slots in its block, as they always have, and nothing is worked out
//! for them. It **wakes** while it fights in melee, charges or is ploughed
//! into, and stays awake [`STAY_AWAKE`] ticks after the last of those.
//! Awake, each man keeps an offset from his slot and how fast it is
//! changing, in the world's frame: the block still marches and turns as a block, carrying him with
//! it, and his offset eases back to nothing ([`DAMP`], [`PULL`]) unless
//! something pushes him off his slot again. When the regiment sleeps the
//! offsets are let go, so it stands exactly on its slots once more.
//!
//! What pushes him, in stage 1: the men of other friendly regiments whose
//! bodies overlap his, shared out by weight (a heavy man moves a light one
//! more than the other way round). His own regiment's men are kept apart
//! by their slots, and enemies don't push yet (stage 2). Who strikes whom
//! in melee goes by where the men stand (see `Combat`'s `man_pos`).
//!
//! Everything is whole-number maths, worked through in slot order, and the
//! awake men's offsets are in the state hash, so lockstep play and replays
//! stay exact. The working lists are reserved when the world is made: past
//! [`MOST_PUSHED`] men a tick, the rest are not pushed that tick.

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::{Angle, Fx, FxVec2};

use crate::combat::{Block, Combat};
use crate::formation;
use crate::regiments::Regiments;
use crate::stances::Stances;
use crate::{Mass, UnitStats};

/// Ticks a regiment stays awake after the last thing that woke it (3 s).
pub const STAY_AWAKE: u8 = 60;
/// How much of a man's drift off his slot carries on each tick, sixteenths.
pub const DAMP: i32 = 12;
/// How hard he is pulled back to his slot each tick: his offset over this.
pub const PULL: i32 = 8;
/// The furthest a man is pushed off his slot, tiles.
pub const MOST_OFF: i32 = 3;
/// Ticks between a regiment's looks for friendly blocks it overlaps.
pub const LOOK_EVERY: u32 = 4;
/// The most men pushed in one tick (see the module docs).
pub const MOST_PUSHED: usize = 4096;
/// A man's body, across: this many tenths of the closer of his file and
/// rank spacing.
pub const BODY_TENTHS: i32 = 8;

/// One man's body: how far off his slot he stands, in 256ths of a tile,
/// and how fast that is changing, in 4096ths of a tile a tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Body {
    pub dx: i16,
    pub dy: i16,
    pub vx: i16,
    pub vy: i16,
}

impl Body {
    /// How far off his slot he stands.
    pub fn offset(self) -> FxVec2 {
        FxVec2::new(
            Fx::from_raw(i32::from(self.dx) << 8),
            Fx::from_raw(i32::from(self.dy) << 8),
        )
    }

    fn velocity(self) -> FxVec2 {
        FxVec2::new(
            Fx::from_raw(i32::from(self.vx) << 4),
            Fx::from_raw(i32::from(self.vy) << 4),
        )
    }

    fn set(&mut self, offset: FxVec2, velocity: FxVec2) {
        let most = Fx::from_int(MOST_OFF);
        let pack = |v: Fx, shift: u32| (v.clamp(-most, most).raw() / (1 << shift)) as i16;
        self.dx = pack(offset.x, 8);
        self.dy = pack(offset.y, 8);
        let fastest = Fx::from_int(4);
        self.vx = (velocity.x.clamp(-fastest, fastest).raw() / 16) as i16;
        self.vy = (velocity.y.clamp(-fastest, fastest).raw() / 16) as i16;
    }
}

/// Weight of a man of `mass`, for sharing out a push.
fn weight(mass: Mass) -> i32 {
    match mass {
        Mass::Light => 1,
        Mass::Medium => 2,
        Mass::Heavy => 4,
    }
}

/// One man who may be pushed this tick, by his place in the tick's order.
#[derive(Clone, Copy, Default)]
struct Man {
    regiment: u16,
    slot: u8,
    /// His owner's party, and his weight (see [`weight`]).
    owner: u8,
    weight: u8,
    radius: i32,
}

/// The tick's working lists, reserved when the world is made. Not part of
/// the world's state: they are filled afresh every tick.
pub struct Scratch {
    /// The men who may be pushed, in the tick's order, and where they stand.
    men: Vec<Man>,
    at: Vec<FxVec2>,
    /// The 1-tile cell each man of `men` stands in.
    cell: Vec<(i32, i32)>,
    /// Where each bucket of cells starts in `order`, and its count while
    /// they are counted (see [`bucket`]).
    starts: Vec<u16>,
    next: Vec<u16>,
    /// The men by bucket, in the tick's order within each, and where they
    /// stand, pushed as the pairs are worked through.
    order: Vec<u16>,
    pos: Vec<FxVec2>,
}

impl Scratch {
    pub fn new() -> Scratch {
        Scratch {
            men: Vec::with_capacity(MOST_PUSHED),
            at: Vec::with_capacity(MOST_PUSHED),
            cell: Vec::with_capacity(MOST_PUSHED),
            starts: vec![0; BUCKETS + 1],
            next: Vec::with_capacity(BUCKETS),
            order: Vec::with_capacity(MOST_PUSHED),
            pos: Vec::with_capacity(MOST_PUSHED),
        }
    }
}

impl Default for Scratch {
    fn default() -> Scratch {
        Scratch::new()
    }
}

/// Buckets the men are counted into by the cell they stand in.
const BUCKETS: usize = 4096;

/// The bucket of cell `(x, y)`: cells far apart may share one, so a man
/// looked for in a cell is checked to be in it.
fn bucket((x, y): (i32, i32)) -> usize {
    ((x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77)) as usize >> 20
        & (BUCKETS - 1)
}

/// Wake, ease and push every regiment's men for this tick (see the module
/// docs). Runs after the regiments have marched and before melee.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step(
    regs: &mut Regiments,
    units: &[UnitStats],
    combat: &Combat,
    stances: &Stances,
    tick: u32,
    scratch: &mut Scratch,
) {
    scratch.men.clear();
    scratch.at.clear();
    scratch.cell.clear();
    for i in 0..regs.capacity() {
        if !regs.alive[i] {
            continue;
        }
        let models = regs.models[i];
        // In a fight: only there does where a man stands decide anything.
        let fighting =
            models > 1 && (regs.engaged[i].is_some() || regs.charge[i] > 0 || regs.ploughed[i] > 0);
        if !fighting {
            regs.near_friend[i] = None;
        } else if (tick + i as u32).is_multiple_of(LOOK_EVERY) {
            regs.near_friend[i] = combat
                .friend_overlapped(regs, stances, i)
                .map(|j| regs.handle(j));
        }
        // A one-man block (a hero) stands where his block does.
        let reason = fighting;
        if reason {
            regs.awake[i] = STAY_AWAKE;
        } else if regs.awake[i] > 0 {
            regs.awake[i] -= 1;
            if regs.awake[i] == 0 {
                regs.men_of_mut(i).fill(Body::default());
                continue;
            }
        } else {
            continue;
        }
        // Each man eases back toward his slot.
        for body in regs.men_of_mut(i).iter_mut().take(usize::from(models)) {
            if *body == Body::default() {
                continue;
            }
            let off = body.offset();
            let v = body.velocity() * Fx::from_ratio(DAMP, 16)
                - FxVec2::new(off.x / PULL, off.y / PULL);
            body.set(body.offset() + v, v);
        }
        // Only men standing in the friend's block (or within a body of
        // it) can be pushed by his men.
        let Some(j) = regs.near_friend[i].and_then(|h| regs.resolve(h)) else {
            continue;
        };
        let theirs = Block::of(regs, units, j);
        let stats = &units[regs.unit[i] as usize];
        let (fs, rs) = stats.spacing(regs.formation[i]);
        let radius = (fs.min(rs) * BODY_TENTHS / 20).raw();
        let margin = Fx::from_raw(radius) * 2 + Fx::HALF;
        // Where each slot stands, worked out as `slot_world` does but with
        // the block's turn looked up once.
        let rot = regs.facing[i].wrapping_add(Angle::QUARTER);
        let (c, s) = (rot.cos(), rot.sin());
        let centre = regs.position[i];
        let files = regs.files[i].clamp(1, models.max(1));
        let ranks = i32::from(formation::ranks(files, models));
        let (mut rank, mut file) = (0i32, 0i32);
        for k in 0..models {
            if scratch.men.len() == MOST_PUSHED {
                break;
            }
            let in_rank = if rank == ranks - 1 {
                i32::from(models) - (ranks - 1) * i32::from(files)
            } else {
                i32::from(files)
            };
            let local = FxVec2::new(
                Fx::from_raw((fs * (2 * file - (in_rank - 1))).raw() / 2),
                Fx::from_raw((rs * (2 * rank - (ranks - 1))).raw() / 2),
            );
            file += 1;
            if file == i32::from(files) {
                file = 0;
                rank += 1;
            }
            let slot = centre + FxVec2::new(local.x * c - local.y * s, local.x * s + local.y * c);
            let pos = slot + regs.men_of(i)[usize::from(k)].offset();
            let d = pos - theirs.centre;
            if d.dot(theirs.forward).abs() > theirs.half_depth + margin
                || d.dot(theirs.right).abs() > theirs.half_width + margin
            {
                continue;
            }
            scratch.cell.push((pos.x.floor_int(), pos.y.floor_int()));
            scratch.at.push(pos);
            scratch.men.push(Man {
                regiment: i as u16,
                slot: k as u8,
                owner: regs.owner[i],
                weight: weight(stats.mass) as u8,
                radius,
            });
        }
    }
    push_apart(stances, scratch);
    for (n, &m) in scratch.order.iter().enumerate() {
        let m = usize::from(m);
        let (to, from) = (scratch.pos[n], scratch.at[m]);
        if to == from {
            continue;
        }
        let man = scratch.men[m];
        let body = &mut regs.men_of_mut(usize::from(man.regiment))[usize::from(man.slot)];
        let (offset, v) = (body.offset() + (to - from), body.velocity());
        body.set(offset, v);
    }
}

/// Where slot `k` of regiment `i` stands in its block.
pub(crate) fn slot_world(regs: &Regiments, units: &[UnitStats], i: usize, k: u16) -> FxVec2 {
    let (fs, rs) = units[regs.unit[i] as usize].spacing(regs.formation[i]);
    let local = formation::slot_offset(k, regs.files[i], regs.models[i], fs, rs);
    formation::local_to_world(regs.position[i], regs.facing[i], local)
}

/// Each pair of friendly men of different regiments whose bodies overlap is
/// pushed apart, once, in a fixed order: a man meets the men after him in
/// his own cell, and those in the cell to his right and the three below.
fn push_apart(stances: &Stances, scratch: &mut Scratch) {
    if scratch.men.is_empty() {
        scratch.order.clear();
        scratch.pos.clear();
        return;
    }
    // Count the men into buckets by cell, in the tick's order (a counting
    // sort: stable, so the order within a bucket is fixed).
    let Scratch {
        men,
        at,
        cell,
        starts,
        next,
        order,
        pos,
    } = scratch;
    starts.fill(0);
    for &c in cell.iter() {
        starts[bucket(c) + 1] += 1;
    }
    for b in 0..BUCKETS {
        starts[b + 1] += starts[b];
    }
    order.clear();
    order.resize(men.len(), 0);
    pos.clear();
    pos.resize(men.len(), FxVec2::ZERO);
    next.clear();
    next.extend_from_slice(&starts[..BUCKETS]);
    for (m, &c) in cell.iter().enumerate() {
        let b = &mut next[bucket(c)];
        order[usize::from(*b)] = m as u16;
        pos[usize::from(*b)] = at[m];
        *b += 1;
    }
    for a in 0..order.len() {
        let ma = men[usize::from(order[a])];
        let (cx, cy) = cell[usize::from(order[a])];
        for (x, y) in [
            (cx, cy),
            (cx + 1, cy),
            (cx - 1, cy + 1),
            (cx, cy + 1),
            (cx + 1, cy + 1),
        ] {
            let bk = bucket((x, y));
            let from = if (x, y) == (cx, cy) {
                a + 1
            } else {
                usize::from(starts[bk])
            };
            for b in from..usize::from(starts[bk + 1]) {
                let mb_at = usize::from(order[b]);
                if cell[mb_at] != (x, y) {
                    continue;
                }
                let mb = men[mb_at];
                if ma.regiment == mb.regiment || stances.hostile(ma.owner, mb.owner) {
                    continue;
                }
                let touch = i64::from(ma.radius + mb.radius);
                let t2 = (touch * touch) as u64;
                let mut d = pos[b] - pos[a];
                if d == FxVec2::ZERO {
                    // Two men on one spot part east and west.
                    d = FxVec2::new(Fx::from_raw((touch / 4) as i32), Fx::ZERO);
                }
                let sq = d.length_sq_raw();
                if sq >= t2 {
                    continue;
                }
                // (t² - d²) / (t² + d²) is close to the overlap over the
                // distance while the overlap is small: no square root.
                let k = Fx::from_raw((((t2 - sq) << 16) / (t2 + sq)) as i32);
                let push = d * k;
                let (wa, wb) = (i32::from(ma.weight), i32::from(mb.weight));
                let share = Fx::from_ratio(wb, wa + wb);
                pos[a] = pos[a] - push * share;
                pos[b] += push * (Fx::ONE - share);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAX_MODELS;
    use crate::scenario::DRILL_UNITS;
    use crate::test_util::{spawn, world};

    fn men(w: &crate::World, h: crate::RegimentHandle) -> Vec<Body> {
        let i = h.index as usize;
        w.regiments.men_of(i)[..usize::from(w.regiments.models[i])].to_vec()
    }

    #[test]
    fn friends_marching_through_each_other_stay_asleep() {
        let mut w = world(&DRILL_UNITS);
        let a = spawn(&mut w, 0, 0, 40, 40);
        let b = spawn(&mut w, 0, 0, 40, 40);
        for _ in 0..LOOK_EVERY + 2 {
            w.tick(&[]);
        }
        for h in [a, b] {
            assert_eq!(w.regiments.awake[h.index as usize], 0);
        }
    }

    #[test]
    fn a_regiment_on_its_own_sleeps_on_its_slots() {
        let mut w = world(&DRILL_UNITS);
        let h = spawn(&mut w, 0, 0, 40, 40);
        for _ in 0..40 {
            w.tick(&[]);
        }
        assert_eq!(w.regiments.awake[h.index as usize], 0);
        assert!(men(&w, h).iter().all(|&b| b == Body::default()));
    }

    #[test]
    fn friends_fighting_in_each_other_push_their_men_apart() {
        let mut w = world(&DRILL_UNITS);
        let a = spawn(&mut w, 0, 0, 40, 40);
        let b = spawn(&mut w, 0, 0, 40, 40);
        for _ in 0..LOOK_EVERY + 2 {
            // Both have just been ploughed into, so both are in a fight.
            for h in [a, b] {
                w.regiments.ploughed[h.index as usize] = 5;
            }
            w.tick(&[]);
        }
        for h in [a, b] {
            assert!(
                w.regiments.awake[h.index as usize] > 0,
                "a block in a fight wakes"
            );
        }
        let moved = |h| men(&w, h).iter().filter(|&&m| m != Body::default()).count();
        assert!(
            moved(a) > 0 && moved(b) > 0,
            "men of both are pushed off their slots"
        );
        // Each push is shared out: no man is thrown further than he may be.
        for h in [a, b] {
            for m in men(&w, h) {
                assert!(m.offset().length() <= Fx::from_int(MOST_OFF) * 3 / 2);
            }
        }
    }

    #[test]
    fn a_regiment_that_falls_asleep_stands_back_on_its_slots() {
        let mut w = world(&DRILL_UNITS);
        let h = spawn(&mut w, 0, 0, 40, 40);
        let i = h.index as usize;
        w.regiments.awake[i] = 2;
        w.regiments.men_of_mut(i)[0] = Body {
            dx: 200,
            dy: -100,
            vx: 30,
            vy: 0,
        };
        w.tick(&[]);
        assert_ne!(men(&w, h)[0], Body::default(), "still awake, he eases back");
        w.tick(&[]);
        assert_eq!(w.regiments.awake[i], 0);
        assert!(men(&w, h).iter().all(|&b| b == Body::default()));
    }

    #[test]
    fn the_man_who_steps_up_into_a_gap_keeps_his_own_body() {
        let mut w = world(&DRILL_UNITS);
        let h = spawn(&mut w, 0, 0, 40, 40);
        let i = h.index as usize;
        let last = usize::from(w.regiments.models[i]) - 1;
        w.regiments.awake[i] = STAY_AWAKE;
        let his = Body {
            dx: 77,
            dy: 11,
            vx: 0,
            vy: 0,
        };
        w.regiments.men_of_mut(i)[last] = his;
        let hp = w.regiments.hp[i * MAX_MODELS as usize];
        assert_eq!(w.regiments.wound(i, 0, hp), 1);
        assert_eq!(w.regiments.men_of(i)[0], his);
        assert_eq!(w.regiments.men_of(i)[last], Body::default());
    }

    #[test]
    fn bodies_are_hashed_while_awake_only() {
        let mut w = world(&DRILL_UNITS);
        let h = spawn(&mut w, 0, 0, 40, 40);
        let i = h.index as usize;
        let before = w.state_hash();
        w.regiments.men_of_mut(i)[0].dx = 5;
        assert_eq!(
            w.state_hash(),
            before,
            "a sleeping regiment's bodies are let go"
        );
        w.regiments.awake[i] = 1;
        let awake = w.state_hash();
        w.regiments.men_of_mut(i)[0].dx = 6;
        assert_ne!(w.state_hash(), awake);
    }
}
