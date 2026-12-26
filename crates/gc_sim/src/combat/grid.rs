//! Finding who is near: the spatial hash every search of a tick goes through,
//! and the finer one friends keep apart by.

use gc_fixed::{Fx, FxVec2};

use crate::combat::block::Block;
use crate::combat::{
    BUCKETS, Combat, EMPTY, FINE_BUCKETS, FINE_EMPTY, GIVE_GROUND, MAX_CELLS_PER_REGIMENT,
    OPEN_GROUND, OWNER_SLOTS, Placement, REACH, Whose,
};
use crate::nav::Nav;
use crate::regiments::Regiments;
use crate::steering::Steering;
use crate::{PlayerId, Stances, UnitStats, steering};

/// Spatial hash cell edge, in tiles, and bucket count (a power of two).
const CELL_TILES: i32 = 16;

/// A finer hash of each regiment's centre alone (cell edge in tiles, bucket
/// count), for the spacing look, which runs often over short distances.
const FINE_TILES: i32 = 4;

impl Combat {
    /// The radius of the biggest block on the field at the start of this
    /// tick (the circle that holds it).
    pub(crate) fn max_radius(&self) -> Fx {
        self.max_radius
    }

    pub(crate) fn max_step(&self) -> Fx {
        self.max_step
    }

    fn bucket_of(cx: i32, cy: i32) -> usize {
        let h = (cx as u32).wrapping_mul(0x9E37_79B1) ^ (cy as u32).wrapping_mul(0x85EB_CA77);
        (h >> 22) as usize & (BUCKETS - 1)
    }

    fn fine_cell_of(p: FxVec2) -> (i32, i32) {
        (
            p.x.floor_int().div_euclid(FINE_TILES),
            p.y.floor_int().div_euclid(FINE_TILES),
        )
    }

    /// A fine cell packed into 16 bits, a byte a coordinate: cells 256
    /// apart share a key, which a search over a few cells never meets
    /// (the distance check sorts out the rest).
    fn fine_key((cx, cy): (i32, i32)) -> u16 {
        u16::from(cx as u8) | (u16::from(cy as u8) << 8)
    }

    fn fine_bucket_of(key: u16) -> usize {
        let (cx, cy) = (u32::from(key & 0xFF), u32::from(key >> 8));
        let h = cx.wrapping_mul(0x9E37_79B1) ^ cy.wrapping_mul(0x85EB_CA77);
        (h >> 21) as usize & (FINE_BUCKETS - 1)
    }

    /// Call `f(j, squared distance)` for every live regiment a regiment of
    /// `owner`'s in `band` doesn't fight whose centre is within `range` of `p` now, from the finer
    /// hash (filed at the start of the tick, so it allows for `max_step`).
    pub(super) fn each_friend_near(
        &self,
        regs: &Placement,
        (owner, band): (PlayerId, u8),
        p: FxVec2,
        range: Fx,
        mut f: impl FnMut(usize, u64),
    ) {
        let slack = range + self.max_step;
        let (x0, y0) = Self::fine_cell_of(p - FxVec2::new(slack, slack));
        let (x1, y1) = Self::fine_cell_of(p + FxVec2::new(slack, slack));
        let range_sq = i64::from(range.raw()) * i64::from(range.raw());
        for y in y0..=y1 {
            for x in x0..=x1 {
                let key = Self::fine_key((x, y));
                let mut e = self.fine_head[Self::fine_bucket_of(key)];
                while e != FINE_EMPTY {
                    let j = e as usize;
                    e = self.fine_next[j];
                    // Another cell hashed to the same bucket.
                    if self.fine_cell[j] != key
                        || !regs.alive[j]
                        || (regs.stances).fights(owner, band, regs.owner[j], regs.band[j])
                    {
                        continue;
                    }
                    let d = (regs.position[j] - p).length_sq_raw();
                    if d as i64 <= range_sq {
                        f(j, d);
                    }
                }
            }
        }
    }

    /// The cells (x0, y0, x1, y1) a circle touches.
    fn cells(p: FxVec2, radius: Fx) -> (i32, i32, i32, i32) {
        let cell = |v: Fx| v.floor_int().div_euclid(CELL_TILES);
        (
            cell(p.x - radius),
            cell(p.y - radius),
            cell(p.x + radius),
            cell(p.y + radius),
        )
    }

    pub(super) fn build_grid(
        &mut self,
        regs: &Regiments,
        units: &[UnitStats],
        steering: &Steering,
    ) {
        self.head.fill(EMPTY);
        self.entries = 0;
        self.big.clear();
        // Empty only the buckets filed last tick: cheaper than all of them.
        for i in 0..regs.alive.len() {
            self.fine_head[Self::fine_bucket_of(self.fine_cell[i])] = FINE_EMPTY;
        }
        self.max_radius = Fx::ZERO;
        self.max_step = GIVE_GROUND;
        for i in 0..regs.alive.len() {
            if !regs.alive[i] {
                continue;
            }
            self.blocks[i] = Block::of(regs, units, i);
            self.radius[i] = self.blocks[i].radius();
            self.max_radius = self.max_radius.max(self.radius[i]);
            // A step aside (at most a step, square to the march) adds up
            // to half again.
            self.max_step = self.max_step.max(regs.marched(i, regs.speed[i]) * 3 / 2);
            // A steered hero sprints half again as fast, and dodges.
            if steering.is_steered_slot(regs, i) {
                let sprint = regs.marched(i, regs.speed[i]) * 9 / 4;
                self.max_step = (self.max_step.max(sprint)).max(steering::dodge_step() * 3 / 2);
            }
            let key = Self::fine_key(Self::fine_cell_of(regs.position[i]));
            let b = Self::fine_bucket_of(key);
            self.fine_cell[i] = key;
            self.fine_next[i] = self.fine_head[b];
            self.fine_head[b] = i as u16;
            let (x0, y0, x1, y1) = Self::cells(regs.position[i], self.radius[i] + REACH);
            if ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize > MAX_CELLS_PER_REGIMENT {
                self.big.push(i as u32);
                continue;
            }
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let b =
                        Self::bucket_of(x, y) * OWNER_SLOTS + regs.owner[i] as usize % OWNER_SLOTS;
                    let e = self.entries;
                    self.entries += 1;
                    self.entry_regiment[e] = i as u16;
                    self.entry_next[e] = self.head[b];
                    self.head[b] = e as u32;
                }
            }
        }
    }

    /// Call `f` for every live regiment not owned by `friend` whose footprint
    /// may come within `range` of `p` (a superset: callers check the real
    /// distance and whether it is hostile). A regiment can be visited more
    /// than once.
    pub(crate) fn near_enemies(
        &self,
        p: FxVec2,
        range: Fx,
        friend: PlayerId,
        mut f: impl FnMut(usize),
    ) {
        let (x0, y0, x1, y1) = Self::cells(p, range);
        let skip = friend as usize % OWNER_SLOTS;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let b = Self::bucket_of(x, y) * OWNER_SLOTS;
                for slot in (0..OWNER_SLOTS).filter(|&s| s != skip) {
                    let mut e = self.head[b + slot];
                    while e != EMPTY {
                        f(self.entry_regiment[e as usize] as usize);
                        e = self.entry_next[e as usize];
                    }
                }
            }
        }
        for &j in &self.big {
            f(j as usize);
        }
    }

    /// Call `f` once for every live regiment of `whose` whose centre is within
    /// `range` of `p`, as the grid saw them at the start of this tick. Friends
    /// are the party's own regiments and its allies'.
    pub(crate) fn each_near(
        &self,
        regs: &Placement,
        p: FxVec2,
        range: Fx,
        whose: Whose,
        mut f: impl FnMut(usize),
    ) {
        self.each_near_in(regs, p, range, range, whose, |j, _| f(j));
    }

    /// [`Combat::each_near`], looking only in the grid cells within `cells`
    /// of `p` (which may be less than `range` when the caller knows every
    /// regiment it wants is filed nearer), and telling `f` each one's
    /// squared distance from `p` (raw).
    pub(super) fn each_near_in(
        &self,
        regs: &Placement,
        p: FxVec2,
        cells: Fx,
        range: Fx,
        whose: Whose,
        mut f: impl FnMut(usize, u64),
    ) {
        let (owner, band, friends) = match whose {
            Whose::Enemies(owner) => (owner, None, false),
            Whose::Foes(owner, band) => (owner, Some(band), false),
            Whose::Friends(owner) => (owner, None, true),
        };
        // Enemies can be in any slot but the party's own; friends only in
        // the slots of the party and its allies.
        let slots = if friends {
            regs.stances.friend_slots(owner, OWNER_SLOTS)
        } else {
            !(1 << (owner as usize % OWNER_SLOTS))
        };
        let range_sq = i64::from(range.raw()) * i64::from(range.raw());
        self.each_filed_once(p, cells, slots, regs.alive, |j| {
            let (o, b) = (regs.owner[j], regs.band[j]);
            let wanted = match band {
                Some(band) => regs.stances.fights(owner, band, o, b),
                None => regs.stances.hostile(owner, o) != friends,
            };
            if !wanted {
                return;
            }
            let d = (regs.position[j] - p).length_sq_raw();
            if d as i64 <= range_sq {
                f(j, d);
            }
        });
    }

    /// The enemy regiment, not a worker or caravan, not broken and not of
    /// an owner in mask `banned`, with the lowest slot whose block touches
    /// regiment `i`'s at `gap`, as the grid saw them at the start of this
    /// tick (see [`crate::prisoners`]).
    pub(crate) fn catcher(
        &self,
        at: &Placement,
        regs: &Regiments,
        i: usize,
        gap: Fx,
        banned: u8,
    ) -> Option<usize> {
        let me = self.blocks.get(i)?;
        let range = self.radius[i] + self.max_radius + gap;
        let mut best: Option<usize> = None;
        self.each_near(
            at,
            at.position[i],
            range,
            Whose::Foes(at.owner[i], at.band[i]),
            |j| {
                if best.is_some_and(|b| b < j)
                    || self.civil(regs, j)
                    || regs.morale_state[j].broken()
                    || banned & crate::events::owner_bit(regs.owner[j]) != 0
                {
                    return;
                }
                if self.blocks.get(j).is_some_and(|b| me.touches(b, gap)) {
                    best = Some(j);
                }
            },
        );
        best
    }

    /// Whether a regiment of `i`'s side (its owner's or an ally's), other
    /// than `i`, still fighting (not a worker or caravan, not broken), has
    /// its centre within `range` of `i`'s.
    pub(crate) fn friend_fighting_near(
        &self,
        at: &Placement,
        regs: &Regiments,
        i: usize,
        range: Fx,
    ) -> bool {
        let mut found = false;
        self.each_near(
            at,
            at.position[i],
            range,
            Whose::Friends(at.owner[i]),
            |j| {
                found |= j != i && !self.civil(regs, j) && !regs.morale_state[j].broken();
            },
        );
        found
    }

    /// Call `f` for every other live friend of `i` whose bounding circle
    /// touches `i`'s. Any block overlapping `i`'s shares a point inside `i`'s
    /// circle, and every regiment is filed in each cell its circle touches,
    /// so only the cells under `i`'s own circle need looking in.
    pub(super) fn each_friend_touching(
        &self,
        regs: &Regiments,
        stances: &Stances,
        i: usize,
        mut f: impl FnMut(usize),
    ) {
        let owner = regs.owner[i];
        let slots = stances.friend_slots(owner, OWNER_SLOTS);
        self.each_touching(regs, i, regs.position[i], slots, |j| {
            if !regs.fights(stances, i, j) {
                f(j);
            }
        });
    }

    /// The friendly block regiment `i`'s overlaps deepest at the start of
    /// this tick, if any: only men in the overlap can have their bodies
    /// touch (see [`crate::bodies`]; a body is narrower than the room each
    /// man has).
    pub(crate) fn friend_overlapped(
        &self,
        regs: &Regiments,
        stances: &Stances,
        i: usize,
    ) -> Option<usize> {
        let mut deepest: Option<(Fx, usize)> = None;
        let me = self.blocks[i];
        self.each_friend_touching(regs, stances, i, |j| {
            if let Some(depth) = me.overlap_over(&self.blocks[j], Fx::ZERO)
                && deepest.is_none_or(|(d, _)| depth > d)
            {
                deepest = Some((depth, j));
            }
        });
        deepest.map(|(_, j)| j)
    }

    /// Call `f` for every other live regiment filed under one of the owner
    /// `slots` whose bounding circle touches `i`'s with `i` standing at `p`.
    pub(super) fn each_touching(
        &self,
        regs: &Regiments,
        i: usize,
        p: FxVec2,
        slots: u32,
        mut f: impl FnMut(usize),
    ) {
        // Up on a wall, a regiment touches and is touched by nobody.
        if regs.on_wall[i] {
            return;
        }
        self.each_filed_once(p, self.radius[i], slots, &regs.alive, |j| {
            let r = (self.radius[i] + self.radius[j]).raw() as u64;
            if j != i && !regs.on_wall[j] && (regs.position[j] - p).length_sq_raw() <= r * r {
                f(j);
            }
        });
    }

    /// Call `f` once for every live regiment filed in a grid cell within
    /// `radius` of `p` under one of the owner `slots` (a bit mask), or in
    /// `big`.
    pub(super) fn each_filed_once(
        &self,
        p: FxVec2,
        radius: Fx,
        slots: u32,
        alive: &[bool],
        mut f: impl FnMut(usize),
    ) {
        let search = self.search.get().wrapping_add(1);
        self.search.set(search);
        if search == 0 {
            // Wrapped: forget every old mark so none can match by accident.
            self.seen.iter().for_each(|c| c.set(u32::MAX));
        }
        // Most entries are of regiments already seen in another cell, so
        // this test stays inline in the loops and only new ones call `f`.
        let first = |j: usize| {
            let new = self.seen[j].get() != search && alive[j];
            if new {
                self.seen[j].set(search);
            }
            new
        };
        let (x0, y0, x1, y1) = Self::cells(p, radius);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let b = Self::bucket_of(x, y) * OWNER_SLOTS;
                let mut left = slots & ((1 << OWNER_SLOTS) - 1);
                while left != 0 {
                    let slot = left.trailing_zeros() as usize;
                    left &= left - 1;
                    let mut e = self.head[b + slot];
                    while e != EMPTY {
                        let j = self.entry_regiment[e as usize] as usize;
                        if first(j) {
                            f(j);
                        }
                        e = self.entry_next[e as usize];
                    }
                }
            }
        }
        for &j in &self.big {
            let j = j as usize;
            if first(j) {
                f(j);
            }
        }
    }

    /// Note which grid cells hold regiments that may hold their ground this
    /// tick (see `holder`). Called after [`Combat::before_move`], before
    /// anyone moves.
    pub(crate) fn mark_holders(&mut self, regs: &Regiments, nav: &Nav) {
        self.holder.fill(false);
        self.big_holder = false;
        self.marked.fill(false);
        for i in 0..regs.alive.len() {
            if !regs.alive[i]
                || regs.morale_state[i].broken()
                || regs.on_wall[i]
                || !(regs.engaged[i].is_some()
                    || regs.held[i] > 0
                    || (regs.target[i].is_none() && regs.attack_target[i].is_none())
                    || !nav.open_around(regs.tread(i), regs.position[i], OPEN_GROUND))
            {
                continue;
            }
            self.marked[i] = true;
            let (x0, y0, x1, y1) = Self::cells(regs.position[i], self.radius[i]);
            if ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize > MAX_CELLS_PER_REGIMENT {
                self.big_holder = true;
                continue;
            }
            for y in y0..=y1 {
                for x in x0..=x1 {
                    self.holder[Self::bucket_of(x, y) * OWNER_SLOTS
                        + regs.owner[i] as usize % OWNER_SLOTS] = true;
                }
            }
        }
    }

    /// Whether any regiment noted by [`Combat::mark_holders`] in the owner
    /// slots `slots` may be within `range` of `p`.
    pub(super) fn holder_near(&self, p: FxVec2, range: Fx, slots: u32) -> bool {
        if self.big_holder {
            return true;
        }
        let (x0, y0, x1, y1) = Self::cells(p, range);
        (y0..=y1).any(|y| {
            (x0..=x1).any(|x| {
                let b = Self::bucket_of(x, y) * OWNER_SLOTS;
                (0..OWNER_SLOTS).any(|s| slots & (1 << s) != 0 && self.holder[b + s])
            })
        })
    }
}
