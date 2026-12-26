//! Regiments and heroes taking the field.

use gc_fixed::{Angle, Fx, FxVec2};

use crate::hunting::stand_back;
use crate::nav::Load;
use crate::{
    ConquestUnit, MAX_PARTIES, Mass, Order, PlayerId, RegimentHandle, UnitId, UnitStats, World,
    fork, heroes, items, research, veterancy,
};

/// What a unit type with `stats`, `unit` in Conquest, weighs on the ground
/// (see [`crate::nav::Load`]): siege engines and artillery most, then heavy
/// cavalry and monsters.
pub(super) fn load_of(stats: &UnitStats, unit: Option<&ConquestUnit>) -> Load {
    if stats.mass != Mass::Heavy {
        Load::Foot
    } else if unit.is_some_and(|u| u.engine.is_some() || u.breaker.is_engine()) {
        Load::Engine
    } else {
        Load::Heavy
    }
}

impl World {
    /// [`crate::Command::SpawnHero`]: `player` puts hero `unit` down at
    /// `position`, at `level`.
    pub(super) fn spawn_hero(
        &mut self,
        player: PlayerId,
        unit: UnitId,
        position: FxVec2,
        facing: Angle,
        level: u8,
    ) -> bool {
        let Some(stats) = self.units.get(usize::from(unit)).copied() else {
            return false;
        };
        let Some(growth) = self.roster.get(usize::from(unit)).and_then(|u| u.hero) else {
            return false;
        };
        let kit = self.roster[usize::from(unit)].kit;
        if usize::from(player) >= MAX_PARTIES
            || !(1..=heroes::MAX_LEVEL).contains(&level)
            || self.heroes.check_place(player, unit).is_err()
            || !self.nav.standable(player, position)
        {
            return false;
        }
        if self.deploying() && (self.deploy.zone(player)).is_some_and(|z| !z.contains(position)) {
            return false;
        }
        let Some(h) = (self.regiments).spawn(player, unit, position, facing, &stats) else {
            return false;
        };
        let kit = (growth, kit);
        (self.heroes).raised(&mut self.regiments, &stats, kit, player, unit, h, level);
        self.vision.start(
            &self.regiments,
            &self.units,
            &self.terrain,
            h.index as usize,
        );
        true
    }

    /// [`crate::Command::SpawnRegiment`]: a full-strength regiment of `unit` for
    /// `player`, on ground a soldier can stand on (a regiment set down off
    /// the edge, in deep water or inside a cliff would fall or be stuck
    /// from its first tick) and inside their zone while deploying, if they
    /// have one.
    pub(super) fn spawn_regiment(
        &mut self,
        player: PlayerId,
        unit: UnitId,
        position: FxVec2,
        facing: Angle,
    ) -> Option<RegimentHandle> {
        let stats = self.units.get(usize::from(unit))?;
        if !self.nav.standable(player, position)
            || (self.deploying()
                && (self.deploy.zone(player)).is_some_and(|z| !z.contains(position)))
        {
            return None;
        }
        let h = (self.regiments).spawn(player, unit, position, facing, stats)?;
        // Hidden or seen from the moment it is placed.
        (self.vision).start(
            &self.regiments,
            &self.units,
            &self.terrain,
            h.index as usize,
        );
        Some(h)
    }

    /// [`crate::Command::SpawnCopy`]: a hero raised at `level` with its `items`,
    /// or a regiment of `models` soldiers, `files` to a rank, at veteran
    /// rank `rank`.
    pub(super) fn spawn_copy(
        &mut self,
        player: PlayerId,
        unit: UnitId,
        (position, facing): (FxVec2, Angle),
        (files, models, rank, lore): (u16, u16, u8, research::Lore),
        level: u8,
        items: [Option<items::ItemId>; items::SLOTS],
    ) -> bool {
        if level > 0 {
            if !self.spawn_hero(player, unit, position, facing, level) {
                return false;
            }
            if let Some(h) = self.heroes.find(player, unit).and_then(|h| h.regiment) {
                self.regiments.lore[h.index as usize] = lore.0;
                for item in items.into_iter().flatten() {
                    if usize::from(item) < items::ITEMS.len() {
                        (self.heroes).give(h, item, &mut self.regiments, &self.units, &self.roster);
                    }
                }
            }
            return true;
        }
        let Some(h) = self.spawn_regiment(player, unit, position, facing) else {
            return false;
        };
        let stats = self.units[usize::from(unit)];
        fork::wear(
            &mut self.regiments,
            h.index as usize,
            &stats,
            models,
            files,
            rank,
        );
        self.regiments.lore[h.index as usize] = lore.0;
        true
    }

    /// Put the regiments that finished training this tick on the field,
    /// out of the building's front (its south side as drawn, turned with
    /// it), facing out of it and marching to its rally point.
    pub(super) fn raise_trained(&mut self) {
        let Some(conquest) = &mut self.conquest else {
            return;
        };
        // Taken out and put back, so the list keeps its room.
        let trained = core::mem::take(&mut conquest.production.trained);
        for t in &trained {
            let spawned = self
                .units
                .get(usize::from(t.unit))
                .and_then(|stats| self.regiments.spawn(t.owner, t.unit, t.at, t.facing, stats));
            let Some(h) = spawned else {
                // No room for it: what it cost comes back.
                let (grub, marrow) = conquest.price(&self.heroes, t.owner, t.unit);
                conquest.economy.refund(t.owner, grub, marrow);
                continue;
            };
            // The rank of a fallen one whose standard came home.
            let rank = conquest.standards.claim(t.owner, t.unit);
            self.regiments.xp[h.index as usize] = veterancy::xp_for(rank);
            let u = conquest.unit(t.unit);
            if let Some(growth) = u.hero {
                let stats = &self.units[usize::from(t.unit)];
                let kit = (growth, u.kit);
                (self.heroes).raised(&mut self.regiments, stats, kit, t.owner, t.unit, h, 1);
            }
            self.vision.start(
                &self.regiments,
                &self.units,
                &self.terrain,
                h.index as usize,
            );
            if let Some(target) = t.rally {
                self.regiments.order(
                    h,
                    Order {
                        target,
                        facing: None,
                        files: 0,
                        pace: Fx::ZERO,
                    },
                );
                let i = h.index as usize;
                stand_back(&mut self.regiments, &self.units, &self.nav, &self.combat, i);
            }
        }
        conquest.production.trained = trained;
    }

    /// Deployment: put `player`'s `regiment` straight down at `position`,
    /// inside their zone, on the map and on ground it can stand on.
    pub(super) fn place(
        &mut self,
        player: PlayerId,
        regiment: RegimentHandle,
        position: FxVec2,
        facing: Option<Angle>,
        files: u16,
    ) -> bool {
        let edge = Fx::from_int(self.map_tiles as i32);
        let on_map =
            (Fx::ZERO..=edge).contains(&position.x) && (Fx::ZERO..=edge).contains(&position.y);
        let Some(r) = self.regiments.get(regiment) else {
            return false;
        };
        // Whoever commands the regiment places it, inside its owner's zone.
        let allowed = self.stances.can_command(player, r.owner)
            && on_map
            && self
                .deploy
                .zone(r.owner)
                .is_some_and(|z| z.contains(position))
            && self.nav.walkable(r.owner, position);
        let Some(i) = allowed
            .then(|| {
                self.regiments
                    .place(regiment, position, facing.unwrap_or(r.facing), files)
            })
            .flatten()
        else {
            return false;
        };
        self.vision
            .start(&self.regiments, &self.units, &self.terrain, i);
        true
    }
}
