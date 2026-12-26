//! Going round a fight: which men of a line reach the foe, and the open side
//! a friend can join it at.

use core::num::NonZeroU8;

use gc_fixed::{Fx, FxVec2};

use crate::combat::block::{Block, Side};
use crate::combat::{OPEN_GROUND, REACH};
use crate::nav::Nav;
use crate::regiments::Regiments;
use crate::{PlayerId, UnitStats, formation};

/// A regiment crowded out of its fight going round its foe (see
/// [`open_side`]): from the side of the foe's block it was on to one next
/// to it (sides by [`Round::normal`]), first to the corner between them,
/// so it never walks through the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Round {
    from: u8,
    to: u8,
    pub(super) corner: bool,
}

impl Round {
    /// Packed into a byte that is never zero, so `Option` of it is one byte.
    pub(super) fn pack(self) -> NonZeroU8 {
        NonZeroU8::new(self.from | self.to << 2 | u8::from(self.corner) << 4 | 32)
            .unwrap_or(NonZeroU8::MAX)
    }

    pub(super) fn unpack(code: NonZeroU8) -> Round {
        let code = code.get();
        Round {
            from: code & 3,
            to: code >> 2 & 3,
            corner: code & 16 != 0,
        }
    }

    /// Side `s` of `block` (front, right flank, left flank, rear): the way
    /// out of it, and how far its edge is from the centre.
    fn normal(block: &Block, s: u8) -> (FxVec2, Fx) {
        match s {
            0 => (block.forward, block.half_depth),
            1 => (block.right, block.half_width),
            2 => (block.right * -Fx::ONE, block.half_width),
            _ => (block.forward * -Fx::ONE, block.half_depth),
        }
    }

    /// Which side of `block` the point `p` is beyond, numbered as
    /// [`Round::normal`] (and `Regiments::room_taken`).
    pub(super) fn side_of(block: &Block, p: FxVec2) -> u8 {
        match block.side_facing(p) {
            Side::Front => 0,
            Side::Flank if (p - block.centre).dot(block.right) >= Fx::ZERO => 1,
            Side::Flank => 2,
            Side::Rear => 3,
        }
    }

    /// Where a regiment with block `me` heads for, round the foe's `them`:
    /// the corner, then the middle of the side, a little off its edge.
    pub(super) fn spots(self, them: &Block, me: &Block) -> (FxVec2, FxVec2) {
        let gap = me.half_depth + REACH / 2;
        let (to, edge) = Round::normal(them, self.to);
        let side = them.centre + to * (edge + gap);
        let (from, edge) = Round::normal(them, self.from);
        (side + from * (edge + gap), side)
    }
}

/// Where regiment `i`, crowded out of its fight with `j`, should go round
/// to: a side of `j` next to the one `i` is on, with fewer foes on it than
/// that one, and an open way there by the corner between them. The side
/// with the fewest wins, then the nearer. With none, but nobody else on its
/// own side, it steps square in front of that side. `approaching`: not in
/// the fight yet, it goes round only if friends already fight on its side.
pub(super) fn open_side(
    regs: &Regiments,
    nav: &Nav,
    i: usize,
    j: usize,
    me: &Block,
    them: &Block,
    approaching: bool,
) -> Option<Round> {
    let mine = Round::side_of(them, me.centre);
    let foe = Some(regs.handle(j));
    let mut on = [0u16; 4];
    on[mine as usize] = 1;
    for k in 0..regs.alive.len() {
        if k != i && regs.alive[k] && regs.engaged[k] == foe {
            on[Round::side_of(them, regs.position[k]) as usize] += 1;
        }
    }
    if approaching && on[mine as usize] < 2 {
        // Its own side is free: straight in.
        return None;
    }
    (0..4u8)
        // Next to it: not the same side, nor the one across. Only off a
        // side shared with friends, and only to one that stays emptier
        // once it is there, so nobody swaps back and forth (alone, a short
        // side is as good as any).
        .filter(|&s| {
            s != mine
                && s != 3 - mine
                && on[mine as usize] >= 2
                && on[s as usize] + 2 <= on[mine as usize]
        })
        .filter_map(|s| {
            let round = Round {
                from: mine,
                to: s,
                corner: true,
            };
            let (corner, spot) = round.spots(them, me);
            let open = !nav.blocks(regs.tread(i), me.centre, corner)
                && !nav.blocks(regs.tread(i), corner, spot)
                && room_for(nav, regs.tread(i), me, &[corner, spot]);
            open.then(|| (on[s as usize], (spot - me.centre).length_sq_raw(), round))
        })
        .min_by_key(|&(n, d, _)| (n, d))
        .map(|(.., round)| round)
        .or_else(|| {
            // Alone on its side and still out of it (only a corner meets
            // it): it steps across to face the side square.
            let square = Round {
                from: mine,
                to: mine,
                corner: false,
            };
            let (_, spot) = square.spots(them, me);
            (!approaching
                && on[mine as usize] == 1
                && !nav.blocks(regs.tread(i), me.centre, spot)
                && room_for(nav, regs.tread(i), me, &[spot]))
            .then_some(square)
        })
}

/// Whether regiment `i`'s block (`me`) fits on the ground at each of
/// `spots`: the way round must be wide enough for the block, not just its
/// centre (a narrow pass has no room beside a fight).
fn room_for(nav: &Nav, owner: PlayerId, me: &Block, spots: &[FxVec2]) -> bool {
    let tiles = me
        .half_width
        .min(me.half_depth)
        .floor_int()
        .clamp(1, OPEN_GROUND);
    spots.iter().all(|&p| nav.open_around(owner, p, tiles))
}

/// The soldiers of a regiment along one side of its block, in order from
/// one end to the other.
#[derive(Clone, Copy)]
pub(super) struct Edge {
    side: Side,
    /// For a flank, which: the end of each rank with the last file, or the
    /// first.
    last_file: bool,
    pub(super) files: u16,
    models: u16,
}

impl Edge {
    pub(super) fn of(regs: &Regiments, i: usize, side: Side, last_file: bool) -> Edge {
        let models = regs.models[i];
        Edge {
            side,
            last_file,
            files: regs.files[i].clamp(1, models.max(1)),
            models,
        }
    }

    fn ranks(&self) -> u16 {
        formation::ranks(self.files, self.models)
    }

    /// How many soldiers stand along it.
    pub(super) fn len(&self) -> u16 {
        match self.side {
            Side::Front => self.files.min(self.models),
            Side::Rear => self.models - (self.ranks() - 1) * self.files,
            Side::Flank => self.ranks(),
        }
    }

    /// The slot of its `n`th soldier.
    pub(super) fn slot(&self, n: u16) -> u16 {
        match self.side {
            Side::Front => n,
            Side::Rear => (self.ranks() - 1) * self.files + n,
            Side::Flank if self.last_file => (n * self.files + self.files - 1).min(self.models - 1),
            Side::Flank => n * self.files,
        }
    }
}

/// Where soldier `k` of regiment `i` stands.
pub(crate) fn slot_pos(regs: &Regiments, units: &[UnitStats], i: usize, k: u16) -> FxVec2 {
    let (fs, rs) = regs.spacing_now(units, i);
    let local = formation::slot_offset(k, regs.files[i], regs.models[i], fs, rs);
    formation::local_to_world(regs.position[i], regs.facing[i], local)
}

/// Where soldier `k` of regiment `i` really stands: his slot, or where his
/// body has been pushed to off it (see [`crate::bodies`]).
pub(crate) fn man_pos(regs: &Regiments, units: &[UnitStats], i: usize, k: u16) -> FxVec2 {
    slot_pos(regs, units, i, k) + regs.off_slot(i, k)
}

/// The soldier of regiment `j` whose body stands nearest `p` (the first
/// in slot order of any as near).
pub(super) fn nearest_man(regs: &Regiments, units: &[UnitStats], j: usize, p: FxVec2) -> u16 {
    (0..regs.models[j])
        .min_by_key(|&t| ((man_pos(regs, units, j, t) - p).length_sq_raw(), t))
        .unwrap_or(0)
}

/// How many of regiment `j`'s soldiers stand under a volley aimed at `at`
/// (its block `block`, as it would stand there, a tile wider each way).
pub(super) fn men_under(
    regs: &Regiments,
    units: &[UnitStats],
    j: usize,
    block: &Block,
    at: FxVec2,
) -> u16 {
    let models = regs.models[j];
    if regs.awake[j] == 0 && block.centre == at {
        return models;
    }
    let (wide, deep) = (block.half_width + Fx::ONE, block.half_depth + Fx::ONE);
    (0..models)
        .filter(|&k| {
            let d = man_pos(regs, units, j, k) - at;
            d.dot(block.right).abs() <= wide && d.dot(block.forward).abs() <= deep
        })
        .count() as u16
}

/// Whether regiment `i`'s flank by its last file is nearer `point` than
/// the one by its first.
pub(super) fn last_file_nearer(
    regs: &Regiments,
    units: &[UnitStats],
    i: usize,
    point: FxVec2,
) -> bool {
    let files = regs.files[i].clamp(1, regs.models[i].max(1));
    let first = slot_pos(regs, units, i, 0);
    let last = slot_pos(regs, units, i, files - 1);
    (last - point).length_sq_raw() < (first - point).length_sq_raw()
}

/// The soldiers along one side of a regiment's block, laid out on the
/// ground, for finding who stands across from a point.
pub(super) struct Line {
    edge: Edge,
    /// The first soldier's spot, and the way to the last one's.
    a: FxVec2,
    along: FxVec2,
}

impl Line {
    pub(super) fn of(
        regs: &Regiments,
        units: &[UnitStats],
        j: usize,
        side: Side,
        last_file: bool,
    ) -> Line {
        let edge = Edge::of(regs, j, side, last_file);
        let a = slot_pos(regs, units, j, edge.slot(0));
        let b = slot_pos(regs, units, j, edge.slot(edge.len().max(1) - 1));
        Line {
            edge,
            a,
            along: b - a,
        }
    }

    /// The soldier across from the point `p`: the one nearest where `p`
    /// falls on the line through the side's ends.
    pub(super) fn across_from(&self, p: FxVec2) -> u16 {
        let n = self.edge.len();
        if n <= 1 {
            return self.edge.slot(0);
        }
        let (along, from_a) = (self.along, p - self.a);
        let dot = i64::from(from_a.x.raw()) * i64::from(along.x.raw())
            + i64::from(from_a.y.raw()) * i64::from(along.y.raw());
        let num = dot * i64::from(n - 1);
        let den = (along.length_sq_raw() as i64).max(1);
        let at = ((2 * num + den) / (2 * den)).clamp(0, i64::from(n - 1));
        self.edge.slot(at as u16)
    }
}
