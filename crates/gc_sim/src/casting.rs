//! Faction powers and the meters that pay for them, asked of and used on the
//! world (the rules of each are in [`crate::powers`]).

use gc_fixed::FxVec2;

use crate::powers::Cast;
use crate::{
    Meter, PlayerId, PowerEffect, PowerStats, PowerTarget, Refusal, RegimentHandle,
    StructureHandle, World, camps,
};

impl World {
    /// `player` uses faction power `power` on `target` (see
    /// [`crate::Command::UsePower`]). A regiment shifted stops what it was doing
    /// and looks about it from where it stands now.
    pub(super) fn use_power(&mut self, player: PlayerId, power: u8, target: PowerTarget) -> bool {
        if self.power_silenced(player, target) {
            return false;
        }
        let Some(c) = &mut self.conquest else {
            return false;
        };
        // Foreclose needs a camp to take before it is paid for.
        let foreclose = match (
            c.powers.stats().get(usize::from(power)).map(|p| p.effect),
            target,
        ) {
            (Some(PowerEffect::Foreclose { tiles }), PowerTarget::Point(at)) => {
                match self.camps.foreclosable(&self.regiments, at, tiles) {
                    Some(k) => Some(k),
                    None => return false,
                }
            }
            _ => None,
        };
        let cast = c.use_power(
            &mut self.regiments,
            &self.nav,
            &self.units,
            &self.stances,
            player,
            power,
            target,
            self.tick,
        );
        if let (Cast::Done, Some(k)) = (cast, foreclose) {
            let lasts = (c.powers.stats().get(usize::from(power))).map_or(0, |p| p.duration_ticks);
            let mut slots = [0; camps::MAX_CAMP_REGIMENTS];
            let n = (self.camps).foreclose(
                &mut self.regiments,
                k,
                player,
                self.tick + lasts,
                &mut slots,
            );
            for &i in &slots[..n] {
                self.vision
                    .start(&self.regiments, &self.units, &self.terrain, i);
            }
        }
        if let (Cast::Done, PowerTarget::Shift { regiment, .. }) = (cast, target)
            && let Some(r) = self.regiments.resolve(regiment)
        {
            c.stop_work(r);
            c.leave_wall(&mut self.regiments, r);
            self.vision
                .start(&self.regiments, &self.units, &self.terrain, r);
        }
        // A summoned regiment looks about it from where it stands.
        if let Cast::Raised(h) = cast {
            self.vision.start(
                &self.regiments,
                &self.units,
                &self.terrain,
                h.index as usize,
            );
        }
        cast != Cast::Refused
    }

    /// Whether a power `player` uses on something at `at` would be
    /// silenced by an enemy Bell Tower (see [`crate::towers`]).
    pub fn silenced(&self, player: PlayerId, at: FxVec2) -> bool {
        self.conquest
            .as_ref()
            .is_some_and(|c| c.structures.silenced(&self.stances, player, at))
    }

    /// Whether `player`'s power on `target` would be silenced: what it
    /// lands on (a shift's regiment where it stands) is near an enemy Bell
    /// Tower that has just tolled. A power on the caster never is.
    pub fn power_silenced(&self, player: PlayerId, target: PowerTarget) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        let regiment_at = |h| self.regiments.position(h);
        let at = match target {
            PowerTarget::Caster => None,
            PowerTarget::Structure(h) => c.structures.resolve(h).map(|i| c.structures.centre(i)),
            PowerTarget::Regiment(h) | PowerTarget::Shift { regiment: h, .. } => regiment_at(h),
            PowerTarget::Point(at) => Some(at),
        };
        at.is_some_and(|at| self.silenced(player, at))
    }

    /// Whether faction power `power`, a summons, has room to put its
    /// regiment down round `player`'s Shrine `shrine`: the room check a
    /// use of it is refused by (the Honor and cooldown aside, see
    /// [`World::can_use_power`]). False for any other power.
    pub fn can_summon_at(&self, player: PlayerId, power: u8, shrine: StructureHandle) -> bool {
        self.conquest.as_ref().is_some_and(|c| {
            c.can_summon_at(
                &self.regiments,
                &self.nav,
                &self.units,
                player,
                power,
                shrine,
            )
        })
    }

    /// The faction powers of this Conquest match (none outside one).
    pub fn powers(&self) -> &[PowerStats] {
        self.conquest.as_ref().map_or(&[], |c| c.powers.stats())
    }

    /// Whether `player` could use faction power `power` now, and if not,
    /// why: the check [`crate::Command::UsePower`] makes before its target.
    pub fn can_use_power(&self, player: PlayerId, power: u8) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.can_use_power(player, power, self.tick).map(|_| ())
    }

    /// Ticks until `player` can use faction power `power` again: 0 when it
    /// is ready.
    pub fn power_cooling(&self, player: PlayerId, power: u8) -> u32 {
        self.conquest
            .as_ref()
            .map_or(0, |c| c.powers.cooling(player, power, self.tick))
    }

    /// Ticks left of the haste on building `h` (see [`crate::powers`]).
    pub fn structure_haste(&self, h: StructureHandle) -> u16 {
        self.conquest
            .as_ref()
            .map_or(0, |c| c.structures.haste_left(h))
    }

    /// Ticks left of the haste on regiment `h` (see [`crate::powers`]).
    pub fn regiment_haste(&self, h: RegimentHandle) -> u16 {
        self.regiments.haste_left(h)
    }

    /// Ticks left of regiment `h`'s march (see [`crate::powers`]).
    pub fn regiment_march(&self, h: RegimentHandle) -> u16 {
        self.regiments.march_left(h)
    }

    /// Ticks left that regiment `h` can't rout (see [`crate::powers`]).
    pub fn regiment_steadfast(&self, h: RegimentHandle) -> u16 {
        self.regiments.steadfast_left(h)
    }

    /// Ticks left of regiment `h`'s life as a summoned regiment (see
    /// [`crate::powers`]): 0 for one that isn't summoned.
    pub fn regiment_summoned(&self, h: RegimentHandle) -> u16 {
        self.regiments.summoned_left(h)
    }

    /// `player`'s faction meter in this Conquest match.
    pub fn meter(&self, player: PlayerId) -> Meter {
        (self.conquest.as_ref())
            .and_then(|c| c.meters.get(usize::from(player)).copied())
            .unwrap_or_default()
    }
}
