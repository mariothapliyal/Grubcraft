//! What men on a wall throw down on whoever is at its foot
//! (docs/26-fortifications.md, "Under the wall"): stones, hot oil, bones,
//! whatever their faction has to hand.
//!
//! Every [`DROP_TICKS`] each regiment holding a stretch of walkway, of
//! either side, throws down on the enemy regiment most of its soldiers
//! stand over (within [`DROP_REACH`] of their pieces): one stone a soldier
//! there, [`DROP_HP`] hit points each. They fall as a blast does
//! ([`TowerShot::Blast`]): harder on a packed block, at full weight on a
//! siege weapon, no shield wall turns them, and those crowding beside the
//! target catch some. Those who have climbed onto the wall are fought, not
//! stoned.

use gc_fixed::{Fx, FxVec2};

use crate::combat::{Block, Combat, SHOT_SCALE, Shot};
use crate::conquest::Conquest;
use crate::events::Shooter;
use crate::regiments::Regiments;
use crate::stances::Stances;
use crate::structures::TowerShot;
use crate::vision::Vision;
use crate::{TICKS_PER_SECOND, UnitStats};

/// How often a regiment on a wall throws down (4 s).
pub const DROP_TICKS: u32 = 4 * TICKS_PER_SECOND;
/// What each stone takes, in hit points.
pub const DROP_HP: u32 = 3;
/// How far from a piece's walls its soldiers' stones reach, in tiles:
/// as far as men strike a wall from (and a ram at the gate, and the
/// ladders' feet).
pub const DROP_REACH: Fx = Fx::from_int(2);
/// The most enemies one regiment looks at under its stretch.
const MOST_UNDER: usize = 8;

impl Conquest {
    /// One tick of stones thrown down from the walls. Played beside the
    /// towers, so they land with the volleys.
    pub(crate) fn drops(
        &self,
        combat: &mut Combat,
        regs: &Regiments,
        units: &[UnitStats],
        stances: &Stances,
        vision: &Vision,
        tick: u32,
    ) {
        for (r, pieces) in self.manning.holding(regs) {
            // Regiments take turns by their slot, not all at one tick.
            if !(tick + r as u32 * 7).is_multiple_of(DROP_TICKS)
                || regs.climber[r]
                || regs.models[r] == 0
            {
                continue;
            }
            let owner = regs.owner[r];
            // The enemies under the stretch, with the soldiers over each.
            let mut under = [(0usize, 0u16, FxVec2::ZERO, 0usize); MOST_UNDER];
            let mut n = 0;
            for (piece, men) in pieces {
                let Some(s) = self.structures.resolve(piece) else {
                    continue;
                };
                let block = self.structures.block(s);
                let mut seen = [usize::MAX; MOST_UNDER];
                let mut met = 0;
                let look = block.radius() + DROP_REACH + combat.max_radius() + combat.max_step();
                combat.near_enemies(block.centre, look, owner, |j| {
                    if met == MOST_UNDER
                        || seen[..met].contains(&j)
                        || !regs.alive[j]
                        || regs.models[j] == 0
                        || regs.on_wall[j]
                        || !stances.hostile(owner, regs.owner[j])
                        || !vision.sees(owner, j, regs.owner[j])
                        || !Block::of(regs, units, j).touches(&block, DROP_REACH)
                    {
                        return;
                    }
                    seen[met] = j;
                    met += 1;
                });
                for &j in &seen[..met] {
                    if let Some(u) = under[..n].iter_mut().find(|u| u.0 == j) {
                        u.1 += men;
                    } else if n < MOST_UNDER {
                        under[n] = (j, men, block.centre, s);
                        n += 1;
                    }
                }
            }
            let most = under[..n].iter().max_by_key(|u| (u.1, u.0));
            let Some(&(j, men, from, s)) = most.filter(|u| u.1 > 0) else {
                continue;
            };
            let stones = Shot {
                shooter: Shooter::Tower(self.structures.handle(s)),
                owner,
                from,
                shots: men,
                damage: DROP_HP * SHOT_SCALE,
                accuracy: 100,
                kind: TowerShot::Blast,
                tricks: 0,
            };
            // With every volley in the air they are kept for next time.
            combat.loose(regs, j, stones, tick);
        }
    }
}
