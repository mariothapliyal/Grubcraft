//! What a player may do now, asked without doing it: where a building fits,
//! what can be trained, researched, cleared or crossed.

use alloc::vec::Vec;

use gc_fixed::FxVec2;

use crate::{
    BuildingId, PlayerId, Refusal, RegimentHandle, StructureHandle, UnitId, World, conquest, drawn,
    evolve, manning, siege_kit, walls,
};

impl World {
    /// Whether regiment `h` is short of soldiers and of a type that
    /// reinforces (see [`crate::reinforce`]; Conquest only): something trains it
    /// (or the form it evolved from) and it isn't summoned or in a cocoon,
    /// or it is undead (refilled with Tithe). Says nothing of where it
    /// stands.
    pub fn can_reinforce(&self, h: RegimentHandle) -> bool {
        let (Some(c), Some(i)) = (&self.conquest, self.regiments.resolve(h)) else {
            return false;
        };
        c.short_of_men(&self.regiments, &self.units, i)
    }

    /// Where a regiment of player `p`'s at `from` might stand to
    /// reinforce: a few tiles out from the nearest of `p`'s reinforcement
    /// points, on the side facing `from` (Conquest only; `None` with none).
    pub fn reinforce_spot(&self, p: PlayerId, from: FxVec2) -> Option<FxVec2> {
        self.conquest.as_ref()?.reinforce_spot(p, from)
    }

    /// Whether regiment `h` stands where it would be refilled: in reach of
    /// its owner's reinforcement points, or for the Concord's undead of
    /// one of their Reliquaries (see [`crate::tithe`]; Conquest only).
    pub fn refills_here(&self, h: RegimentHandle) -> bool {
        let (Some(c), Some(i)) = (&self.conquest, self.regiments.resolve(h)) else {
            return false;
        };
        c.refills_here(&self.regiments, i)
    }

    /// Where regiment `h` might stand to be refilled (see
    /// [`World::reinforce_spot`]; the undead by a Reliquary). `None` with
    /// nowhere.
    pub fn refill_spot(&self, h: RegimentHandle) -> Option<FxVec2> {
        let (Some(c), Some(i)) = (&self.conquest, self.regiments.resolve(h)) else {
            return None;
        };
        c.refill_spot(&self.regiments, i)
    }

    /// What `player`'s evolving their regiment `h` into unit type `into`
    /// now would take and give (see [`crate::Command::Evolve`]), or why they
    /// can't.
    pub fn can_evolve(
        &self,
        player: PlayerId,
        h: RegimentHandle,
        into: UnitId,
    ) -> Result<evolve::Evolution, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.can_evolve(&self.regiments, &self.units, player, h, into)
    }

    /// Whether regiment `h` is a worker that builds but does not gather
    /// (see [`crate::ConquestUnit::builds_only`]).
    pub fn builds_only(&self, h: RegimentHandle) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        self.regiments
            .get(h)
            .is_some_and(|r| c.unit(r.unit).builds_only)
    }

    /// Whether `player` could have a worker lay a building of type
    /// `building` at `tile`, turned `turn` quarter turns, now, and if not,
    /// why: the check [`crate::Command::Build`] makes.
    pub fn can_lay(
        &self,
        player: PlayerId,
        building: BuildingId,
        tile: (i32, i32),
        turn: u8,
    ) -> Result<(), Refusal> {
        self.conquest.as_ref().ok_or(Refusal::NoBuildings)?.can_lay(
            player,
            building,
            tile,
            turn,
            &self.nav,
            &self.regiments,
            &self.terrain,
        )
    }

    /// The tiles of a wall of type `building` that `player` would draw
    /// from tile `from` to tile `to`, each with whether it can go up there
    /// now, or why the whole line can't (see [`walls`]). The check
    /// [`crate::Command::BuildWall`] makes: the tiles that can go up do, a wall's
    /// tiles that only wait (see [`walls::passing`]) are planned for its
    /// worker, and the rest are left out.
    pub fn wall_plan(
        &self,
        player: PlayerId,
        building: BuildingId,
        from: (i32, i32),
        to: (i32, i32),
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        self.line_plan(player, building, &walls::Line::straight(from, to))
    }

    /// [`World::wall_plan`] for a line drawn along a path, the check
    /// [`crate::Command::DrawLine`] makes (see [`drawn`]).
    pub fn line_plan(
        &self,
        player: PlayerId,
        building: BuildingId,
        line: &walls::Line,
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        if self.is_dam_building(building) {
            self.dam_site(player, line)?;
        }
        (c.wall_plan(
            player,
            building,
            line,
            &self.nav,
            &self.regiments,
            &self.terrain,
        ))
        .map(|l| l.tiles)
    }

    /// [`World::wall_plan`] without the price or the room left in the
    /// match: the tiles not yet walled, each with whether it could go up
    /// now, for a wall `player` may lay at all. For previews of orders
    /// priced as a whole (the ring tool).
    pub fn wall_fits(
        &self,
        player: PlayerId,
        building: BuildingId,
        from: (i32, i32),
        to: (i32, i32),
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        self.line_fits(player, building, &walls::Line::straight(from, to))
    }

    /// Whether a tile of wall `building` could go up at `tile` for
    /// `player` going by the ground alone, whoever stands there now and
    /// whatever of its own is built there: for laying out a wall to draw
    /// later. The wall's tier and price are not looked at.
    pub fn wall_ground(
        &self,
        player: PlayerId,
        building: BuildingId,
        tile: (i32, i32),
    ) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.wall_tile_ground(player, building, tile, &self.nav, None, &self.terrain)
    }

    /// [`World::wall_fits`] for a line drawn along a path.
    pub fn line_fits(
        &self,
        player: PlayerId,
        building: BuildingId,
        line: &walls::Line,
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        (c.wall_fits(
            player,
            building,
            line,
            &self.nav,
            &self.regiments,
            &self.terrain,
        ))
        .map(|l| l.tiles)
    }

    /// The tiles of a wall `player` would plan from tile `from` to tile
    /// `to` as a blueprint, each with whether it could go up now, or why
    /// the whole line can't be planned: the check [`crate::Command::PlanWall`]
    /// makes (see [`crate::blueprints`]).
    pub fn blueprint(
        &self,
        player: PlayerId,
        building: BuildingId,
        from: (i32, i32),
        to: (i32, i32),
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        self.line_blueprint(player, building, &walls::Line::straight(from, to))
    }

    /// [`World::blueprint`] for a line drawn along a path, the check
    /// [`crate::Command::PlanLine`] makes.
    pub fn line_blueprint(
        &self,
        player: PlayerId,
        building: BuildingId,
        line: &walls::Line,
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        (c.blueprint(
            player,
            building,
            line,
            &self.nav,
            &self.regiments,
            &self.terrain,
        ))
        .map(|l| l.tiles)
    }

    /// Drawn line `id` (a tile's [`crate::structures::StructureView::drawing`]):
    /// its path, width, owner and the seed its look is laid out from. Kept
    /// for the whole match, so the land remembers every line drawn on it.
    pub fn drawing(&self, id: u32) -> Option<drawn::Drawing> {
        (self.conquest.as_ref()).and_then(|c| c.structures.drawings.get(id).copied())
    }

    /// Set down `line` of `owner`'s drawn building `building`, whole, now and
    /// free, wherever the ground lets it. Whether any went up. For scenes and
    /// tests to stage: no command does it, so never in a match others play.
    pub fn stage_line(
        &mut self,
        owner: PlayerId,
        building: BuildingId,
        line: &walls::Line,
    ) -> bool {
        let ground = (&mut self.nav, &self.regiments, &self.terrain);
        (self.conquest.as_mut())
            .is_some_and(|c| c.lay_finished_line(owner, building, line, 100, ground))
    }

    /// Whether regiment `r` may man wall tile `h` (see
    /// [`crate::Command::ManWall`]), or why not.
    pub fn man_check(&self, r: RegimentHandle, h: StructureHandle) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        let i = self.regiments.resolve(r).ok_or(Refusal::Unknown)?;
        c.man_check(self.regiments.owner[i], i, &self.regiments, h)
            .map(|_| ())
    }

    /// Whether regiment `r` may plant stakes of type `building` (see
    /// [`crate::Command::PlantStakes`]), or why not.
    pub fn plant_check(&self, r: RegimentHandle, building: BuildingId) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        let i = self.regiments.resolve(r).ok_or(Refusal::Unknown)?;
        c.plant_check(i, &self.regiments, &self.units, building)
    }

    /// Whether regiment `r` may climb enemy wall tile `h` on ladders (see
    /// [`crate::Command::Climb`]), or why not.
    pub fn climb_check(&self, r: RegimentHandle, h: StructureHandle) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        let i = self.regiments.resolve(r).ok_or(Refusal::Unknown)?;
        let owner = self.regiments.owner[i];
        if !self.may_assault(owner, h) {
            return Err(Refusal::Unknown);
        }
        if c.structures.get(h).is_none() {
            return c.climb_remembered(i, &self.regiments, h);
        }
        c.climb_check(i, &self.regiments, h).map(|_| ())
    }

    /// The wall tile siege tower `r` is sent to, and whether it has docked
    /// there (see [`siege_kit`]), if it is sent to one.
    pub fn dock_of(&self, r: RegimentHandle) -> Option<(StructureHandle, bool)> {
        let c = self.conquest.as_ref()?;
        (c.manning.docks.iter())
            .find(|d| d.tower == r)
            .map(|d| (d.tile, d.phase == manning::DockPhase::Docked))
    }

    /// How many more regiments may go over siege tower `r`: none till it
    /// has docked (see [`siege_kit::TOWER_REGIMENTS`]).
    pub fn dock_room(&self, r: RegimentHandle) -> u8 {
        let Some(c) = self.conquest.as_ref() else {
            return 0;
        };
        (c.manning.docks.iter())
            .find(|d| d.tower == r && d.phase == manning::DockPhase::Docked)
            .map_or(0, |d| siege_kit::TOWER_REGIMENTS.saturating_sub(d.over))
    }

    /// Whether `player`'s regiments may assault building `h`: an enemy's,
    /// and in fog of war only one their side has seen. It may be gone without
    /// their side knowing: they are sent there and find out.
    pub(super) fn may_assault(&self, player: PlayerId, h: StructureHandle) -> bool {
        (self.structures())
            .and_then(|s| s.recall(player, h))
            .is_some_and(|v| self.stances.hostile(player, v.owner))
    }

    /// Whether `player` could have a worker lay a building of type
    /// `building` somewhere now: [`World::can_lay`] without the ground.
    pub fn may_lay(&self, player: PlayerId, building: BuildingId) -> Result<(), Refusal> {
        self.conquest
            .as_ref()
            .ok_or(Refusal::NoBuildings)?
            .may_lay(player, building)
    }

    /// Whether `player`'s buildings of type `building` train regiments of
    /// type `unit` (in a Siege an attacker's camps train the siege kit, see
    /// [`siege_kit`]).
    pub fn trains(&self, player: PlayerId, building: BuildingId, unit: UnitId) -> bool {
        self.conquest
            .as_ref()
            .is_some_and(|c| c.trains(player, building, unit))
    }

    /// Whether `player`'s building `h` could queue a regiment of type `unit`
    /// now, and if not, why: the check [`crate::Command::Train`] makes.
    pub fn can_train(
        &self,
        player: PlayerId,
        h: StructureHandle,
        unit: UnitId,
    ) -> Result<(), Refusal> {
        self.conquest
            .as_ref()
            .ok_or(Refusal::NoBuildings)?
            .can_train(&self.heroes, player, h, unit)
    }

    /// What `player`'s building `h` would upgrade into now, or why it
    /// can't: the check [`crate::Command::Upgrade`] makes.
    pub fn can_upgrade(&self, player: PlayerId, h: StructureHandle) -> Result<BuildingId, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.can_upgrade(player, h).map(|(_, to)| to)
    }

    /// Whether `player`'s building `h` could begin study `item` now, and if
    /// not, why: the check [`crate::Command::Research`] makes.
    pub fn can_research(
        &self,
        player: PlayerId,
        h: StructureHandle,
        item: u8,
    ) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.can_study(player, h, item).map(drop)
    }

    /// Whether a building of type `building` could go up now with its
    /// north-west tile at `tile`, turned `turn` quarter turns, and if not,
    /// why: the check [`crate::Command::SpawnStructure`] makes.
    pub fn can_build(
        &self,
        building: BuildingId,
        tile: (i32, i32),
        turn: u8,
    ) -> Result<(), Refusal> {
        self.conquest.as_ref().ok_or(Refusal::NoBuildings)?.check(
            &[],
            building,
            tile,
            turn,
            &self.nav,
            &self.regiments,
            &self.terrain,
        )
    }

    /// Whether anything grows on the tiles `[x, y, w, d]` that must be
    /// cleared before a building goes up there (see [`crate::clearing`]).
    pub fn overgrown(&self, foot: [i32; 4]) -> bool {
        conquest::overgrown(&self.terrain, foot)
    }

    /// Whether workers have anything to clear in `area`: something grows
    /// there, or debris is jammed against a bridge there (docs/39
    /// section 4).
    pub fn clearable(&self, area: [i32; 4]) -> bool {
        self.overgrown(area) || self.flood.rivers.jammed_in(area)
    }

    /// Whether `player` may tip a raft into tile `(x, y)` now: it is
    /// running river and the player's share of the debris isn't used up
    /// (docs/39 section 3; the price is checked when ordered).
    pub fn takes_raft(&self, player: PlayerId, x: i32, y: i32) -> bool {
        self.flood.rivers.takes_raft(&self.terrain, x, y, player)
    }

    /// Whether land tile `(x, y)` is beside running river, so felling it
    /// drops it in.
    pub fn fells_into(&self, x: i32, y: i32) -> bool {
        self.flood.rivers.fells_into(&self.terrain, x, y)
    }

    /// Whether regiment `h` could be sent to gather at `node`: the check
    /// [`crate::Command::Gather`] makes. A worker whose owner has nowhere to
    /// take what the node yields (the Concord's Clerks, at Grub) is
    /// refused (Conquest only).
    pub fn can_gather(&self, h: RegimentHandle, node: u16) -> bool {
        let Some(r) = self.regiments.resolve(h) else {
            return false;
        };
        (self.conquest.as_ref()).is_some_and(|c| c.can_gather(&self.regiments, r, node))
    }

    /// What `player` would pay now for a regiment of type `unit` (Grub,
    /// Marrow): a fallen hero's revive is priced by its level.
    pub fn price_of(&self, player: PlayerId, unit: UnitId) -> Option<(u32, u32)> {
        Some(self.conquest.as_ref()?.price(&self.heroes, player, unit))
    }
}
