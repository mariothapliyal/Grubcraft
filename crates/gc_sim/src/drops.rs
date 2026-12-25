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

use gc_fixed::Fx;

use crate::combat::{Block, Combat, SHOT_SCALE, Shot};
use crate::conquest::Conquest;
use crate::events::Shooter;
use crate::manning::MAX_HELD;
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
                || regs.cannot_act(r)
            {
                continue;
            }
            let owner = regs.owner[r];
            // The stretch: each piece, its ground, and the soldiers on it.
            let mut stretch: [Option<(usize, Block, u16)>; MAX_HELD] = [None; MAX_HELD];
            let up = pieces.filter_map(|(piece, men)| {
                let s = self.structures.resolve(piece)?;
                Some((s, self.structures.block(s), men))
            });
            for (slot, piece) in stretch.iter_mut().zip(up) {
                *slot = Some(piece);
            }
            let stretch = || stretch.iter().flatten();
            let Some(&(_, first, _)) = stretch().next() else {
                continue;
            };
            let far = stretch().map(|p| (p.1.centre - first.centre).length() + p.1.radius());
            let look = far.max().unwrap_or_default()
                + DROP_REACH
                + combat.max_radius()
                + combat.max_step();
            // The one most of them stand over, and the first piece it is by.
            let mut most: Option<(u16, usize, usize)> = None;
            combat.near_enemies(first.centre, look, owner, |j| {
                if !regs.alive[j]
                    || regs.models[j] == 0
                    || regs.on_wall[j]
                    || !regs.fights_party(stances, owner, j)
                    || !vision.sees(owner, j, regs.owner[j])
                {
                    return;
                }
                let foe = Block::of(regs, units, j);
                let over = || stretch().filter(|p| foe.touches(&p.1, DROP_REACH));
                let men: u16 = over().map(|p| p.2).sum();
                if men > 0
                    && most.is_none_or(|(n, i, _)| (men, j) > (n, i))
                    && let Some(by) = over().next()
                {
                    most = Some((men, j, by.0));
                }
            });
            let Some((men, j, s)) = most else {
                continue;
            };
            let stones = Shot {
                shooter: Shooter::Tower(self.structures.handle(s)),
                owner,
                from: self.structures.centre(s),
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
