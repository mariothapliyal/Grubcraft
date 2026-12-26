//! The oriented rectangle a regiment stands in, and what can be asked of two
//! of them.

use gc_fixed::{Angle, Fx, FxVec2};

use crate::combat::FALL_BACK_TICKS;
use crate::nav::Nav;
use crate::regiments::Regiments;
use crate::terrain::Terrain;
use crate::{PlayerId, UnitStats};

/// Whether a point of a regiment's rear edge, stepping back to `behind`,
/// meets the end of the ground: blocked ground, the map's edge, or water
/// behind a regiment standing on dry land (a river bank at its back).
pub(super) fn ground_ends(
    terrain: &Terrain,
    nav: &Nav,
    party: PlayerId,
    map_tiles: u32,
    centre: FxVec2,
    behind: FxVec2,
) -> bool {
    let edge = Fx::from_int(map_tiles as i32);
    let off_map = map_tiles > 0
        && (behind.x < Fx::ZERO || behind.y < Fx::ZERO || behind.x > edge || behind.y > edge);
    off_map || nav.blocked(party, behind) || (terrain.wet(behind) && !terrain.wet(centre))
}

/// Whether regiments `i` and `j` can't lock in melee because one is falling
/// back from the other, which is in front of it, where it backs away in
/// good order (an enemy at its flank or rear catches it). `j`, the one `i`
/// would lock onto, only gets away after the tick it was ordered to fall
/// back: on that tick its foes still hold it, for their parting blow.
pub(super) fn parted(regs: &Regiments, blocks: &[Block], i: usize, j: usize) -> bool {
    // A hero cutting its way out gets away whichever side its foes are on.
    let backs_away = |k: usize, from: usize| {
        regs.breaking_out(k) || blocks[k].side_facing(blocks[from].centre) == Side::Front
    };
    (regs.falling_back[i] > 0 && backs_away(i, j))
        || ((1..FALL_BACK_TICKS).contains(&regs.falling_back[j]) && backs_away(j, i))
}

/// Which side of a regiment something is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Front,
    Flank,
    Rear,
}

impl Side {
    /// Damage multiplier, percent, for blows landing on this side.
    pub const fn damage_percent(self) -> u64 {
        match self {
            Side::Front => 100,
            Side::Flank => 140,
            Side::Rear => 180,
        }
    }
}

/// A regiment's footprint as an oriented rectangle.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Block {
    pub(crate) centre: FxVec2,
    pub(crate) forward: FxVec2,
    pub(crate) right: FxVec2,
    pub(crate) half_width: Fx,
    pub(crate) half_depth: Fx,
}

impl Block {
    /// The point of the block nearest `p` (`p` itself inside it).
    pub(crate) fn nearest(&self, p: FxVec2) -> FxVec2 {
        let d = p - self.centre;
        let x = d
            .dot(self.right)
            .clamp(Fx::ZERO - self.half_width, self.half_width);
        let y = d
            .dot(self.forward)
            .clamp(Fx::ZERO - self.half_depth, self.half_depth);
        self.centre + self.right * x + self.forward * y
    }

    /// How far `p` is from the block (zero inside it).
    pub(crate) fn distance_to(&self, p: FxVec2) -> Fx {
        (p - self.nearest(p)).length()
    }

    pub(crate) fn of(regs: &Regiments, units: &[UnitStats], i: usize) -> Block {
        Block::at(regs, units, i, regs.position[i])
    }

    /// A block lined up with the map's axes: a building's footprint.
    pub(crate) fn square(centre: FxVec2, half_width: Fx, half_depth: Fx) -> Block {
        Block {
            centre,
            forward: FxVec2::new(Fx::ZERO, Fx::ONE),
            right: FxVec2::new(Fx::ONE, Fx::ZERO),
            half_width,
            half_depth,
        }
    }

    /// Regiment `i`'s block if its centre were at `centre`.
    pub(super) fn at(regs: &Regiments, units: &[UnitStats], i: usize, centre: FxVec2) -> Block {
        let stats = &units[regs.unit[i] as usize];
        let (w, d) = stats.block_size_in(regs.formation[i], regs.files[i], regs.models[i]);
        let forward = regs.facing[i].to_vec();
        Block {
            centre,
            forward,
            right: FxVec2::new(-forward.y, forward.x),
            half_width: Fx::from_raw(w.raw() / 2),
            half_depth: Fx::from_raw(d.raw() / 2),
        }
    }

    /// Regiment `i`'s block if its centre were at `centre` and it faced
    /// `facing`.
    pub(crate) fn facing(
        regs: &Regiments,
        units: &[UnitStats],
        i: usize,
        centre: FxVec2,
        facing: Angle,
    ) -> Block {
        let forward = facing.to_vec();
        Block {
            forward,
            right: FxVec2::new(-forward.y, forward.x),
            ..Block::at(regs, units, i, centre)
        }
    }

    /// Regiment `i`'s block at `centre` at the frontage it was given,
    /// though it marches narrower now (see [`Regiments::narrowed`]).
    pub(crate) fn drawn_up(
        regs: &Regiments,
        units: &[UnitStats],
        i: usize,
        centre: FxVec2,
    ) -> Block {
        let stats = &units[regs.unit[i] as usize];
        let files = regs.frontage[i].max(regs.files[i]);
        let (w, d) = stats.block_size_in(regs.formation[i], files, regs.models[i]);
        Block {
            half_width: Fx::from_raw(w.raw() / 2),
            half_depth: Fx::from_raw(d.raw() / 2),
            ..Block::at(regs, units, i, centre)
        }
    }

    /// Radius of a circle that holds the block.
    pub(crate) fn radius(&self) -> Fx {
        self.half_width + self.half_depth
    }

    pub(crate) fn extent_along(&self, axis: FxVec2) -> Fx {
        self.half_width * self.right.dot(axis).abs()
            + self.half_depth * self.forward.dot(axis).abs()
    }

    /// Separating-axis test with `gap` of slack between the edges.
    pub(crate) fn touches(&self, other: &Block, gap: Fx) -> bool {
        let d = other.centre - self.centre;
        [self.forward, self.right, other.forward, other.right]
            .iter()
            .all(|&axis| {
                d.dot(axis).abs() <= self.extent_along(axis) + other.extent_along(axis) + gap
            })
    }

    /// How deep the two blocks overlap: the least they would have to move
    /// apart along any of their edges' directions to stop overlapping
    /// (zero when apart).
    pub(super) fn overlap(&self, other: &Block) -> Fx {
        self.overlap_over(other, Fx::ZERO).unwrap_or(Fx::ZERO)
    }

    /// [`Block::overlap`], if it is more than `limit` (which is not
    /// negative): stops at the first axis that shows it isn't, as most
    /// pairs tested are close but not that deep.
    pub(super) fn overlap_over(&self, other: &Block, limit: Fx) -> Option<Fx> {
        debug_assert!(
            limit >= Fx::ZERO,
            "overlap_over needs a limit of zero or more"
        );
        let d = other.centre - self.centre;
        let mut least = Fx::MAX;
        for axis in [self.forward, self.right, other.forward, other.right] {
            let depth = self.extent_along(axis) + other.extent_along(axis) - d.dot(axis).abs();
            if depth <= limit {
                return None;
            }
            least = least.min(depth);
        }
        Some(least)
    }

    /// The shortest way for this block out of `other`, if it is more than
    /// `limit` into it: how deep, and the way (a unit vector; along the
    /// axis when the two are dead level on it). The way for `other` out of
    /// this one is the opposite only when asked the same way round, as
    /// which axis is the shortest of two as short depends on the order.
    pub(super) fn way_out(&self, other: &Block, limit: Fx) -> Option<(Fx, FxVec2)> {
        let d = self.centre - other.centre;
        let mut least = (Fx::MAX, FxVec2::ZERO);
        for axis in [self.forward, self.right, other.forward, other.right] {
            let along = d.dot(axis);
            let depth = self.extent_along(axis) + other.extent_along(axis) - along.abs();
            if depth <= limit {
                return None;
            }
            if depth < least.0 {
                let sign = match along.raw().signum() {
                    0 => Fx::ONE,
                    s => Fx::from_int(s),
                };
                least = (depth, axis * sign);
            }
        }
        Some(least)
    }

    /// The side of this block that faces `point`.
    pub(crate) fn side_facing(&self, point: FxVec2) -> Side {
        let d = point - self.centre;
        let along = d.dot(self.forward);
        let across = d.dot(self.right);
        // Compare |along| / half_depth with |across| / half_width without dividing.
        if (along.abs() * self.half_width).raw() >= (across.abs() * self.half_depth).raw() {
            if along.raw() >= 0 {
                Side::Front
            } else {
                Side::Rear
            }
        } else {
            Side::Flank
        }
    }
}
