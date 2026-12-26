//! The world as others see it, read only: the screen, the computer players
//! and the tests ask here.

use alloc::vec::Vec;

use gc_fixed::{Angle, Fx, FxVec2};

use crate::deploy::Zone;
use crate::generals::Generals;
use crate::nav::Nav;
use crate::structures::Work;
use crate::{
    Air, Ambush, Bank, BuildingId, Challenge, ConquestUnit, Daylight, Economy, General, HeartView,
    PlayerId, Production, Refusal, RegimentHandle, Research, Resource, Stances, StructureHandle,
    Structures, Terrain, TradePost, UnitId, UnitStats, Verdict, WallRaise, Weather, World,
    blueprints, brigades, chords, clearing, combat, economy, events, heroes, lines, passages,
    power, structures, towns, veins, verdict,
};

impl World {
    /// The weather now (see [`crate::sky`]), for drawing it.
    pub fn weather(&self) -> Weather {
        self.sky.weather()
    }

    /// The time of day now (see [`crate::sky`]).
    pub fn daylight(&self) -> Daylight {
        self.sky.daylight(self.tick)
    }

    /// What the sky does in play now: how far troops see and shoot, and how
    /// fast they march.
    pub fn air(&self) -> Air {
        self.sky.air()
    }

    /// Whether player `p` has a walled town (see [`towns`]).
    pub fn walled_town(&self, p: PlayerId) -> bool {
        self.structures().is_some_and(|s| s.towns().walled(p))
    }

    /// Whether a walled town's ground stops at tile `(x, y)` of itself,
    /// with no wall there: a cliff, deep water, the map's edge (see
    /// [`towns`]). For laying out a ring.
    pub fn town_ground_shut(&self, x: i32, y: i32) -> bool {
        towns::shut_ground(&self.nav, &self.terrain, x, y)
    }

    /// The buildings on the field (Conquest only).
    pub fn structures(&self) -> Option<&Structures> {
        Some(&self.conquest.as_ref()?.structures)
    }

    /// The Conquest unit table (empty outside a Conquest match).
    pub fn conquest_units(&self) -> &[ConquestUnit] {
        self.conquest.as_ref().map_or(&[], |c| &c.units)
    }

    /// Whether `point` is where `player`'s undead don't crumble: near one
    /// of their finished Reliquaries or main buildings (see [`crate::tithe`]).
    pub fn keeps_at(&self, player: PlayerId, point: FxVec2) -> bool {
        self.conquest
            .as_ref()
            .is_some_and(|c| c.keeps_at(player, point))
    }

    /// The hamlet nearest `at`, within `tiles` of it, that `player` could
    /// hire militia from: one no enemy of theirs holds (see [`crate::tithe`]).
    pub fn hamlet_near(&self, player: PlayerId, at: FxVec2, tiles: u8) -> Option<FxVec2> {
        (self.conquest.as_ref())?.hamlet_near(&self.regiments, &self.stances, player, at, tiles)
    }

    /// Regiment `h`'s cocoon (see [`crate::evolve`]): ticks left and the unit type
    /// it comes out as, if it is in one.
    pub fn cocoon_of(&self, h: RegimentHandle) -> Option<(u16, UnitId)> {
        self.regiments.cocoon_of(h)
    }

    /// The field's graves (see [`crate::tithe`]): where each lies and its
    /// corpses, oldest first. None outside a Conquest match with a Tithe
    /// player.
    pub fn graves(&self) -> impl Iterator<Item = (FxVec2, u16)> + '_ {
        self.conquest.iter().flat_map(|c| c.tithe.graves())
    }

    /// The corpses within `tiles` of `at` (see [`crate::tithe`]).
    pub fn corpses_near(&self, at: FxVec2, tiles: u8) -> u32 {
        self.conquest
            .as_ref()
            .map_or(0, |c| c.tithe.corpses_near(at, tiles))
    }

    /// Grub, Marrow and the nodes (Conquest only).
    pub fn economy(&self) -> Option<&Economy> {
        Some(&self.conquest.as_ref()?.economy)
    }

    /// Player `p`'s store and supply (Conquest only).
    pub fn bank(&self, p: PlayerId) -> Option<Bank> {
        Some(self.conquest.as_ref()?.bank(&self.regiments, p))
    }

    /// Training queues and rally points (Conquest only).
    pub fn production(&self) -> Option<&Production> {
        Some(&self.conquest.as_ref()?.production)
    }

    /// How far the regiment at the front of building `h`'s queue has
    /// trained, in percent (Conquest only).
    pub fn training_percent(&self, h: StructureHandle) -> Option<u8> {
        self.queue_percent(h, 0)
    }

    /// How far regiment `k` of building `h`'s queue has trained, in
    /// percent (Conquest only). Behind the front only units that hatch
    /// train, all at once.
    pub fn queue_percent(&self, h: StructureHandle, k: usize) -> Option<u8> {
        let c = self.conquest.as_ref()?;
        c.production.percent(h, k, &c.units)
    }

    /// Larvae ready in building `h`, if it is one that holds them
    /// (Conquest only).
    pub fn larvae_in(&self, h: StructureHandle) -> Option<u8> {
        let structures = self.structures()?;
        structures.larvae_in(structures.resolve(h)?)
    }

    /// The root-veins buildings linked to a main building (Conquest only).
    pub fn veins(&self) -> impl Iterator<Item = veins::VeinView> + '_ {
        self.structures()
            .into_iter()
            .flat_map(Structures::vein_views)
    }

    /// For a building that regrows on root-veins (a finished Living one):
    /// whether it stands on its owner's linked veins now. `None` for any
    /// other (Conquest only).
    pub fn rooted(&self, h: StructureHandle) -> Option<bool> {
        let s = self.structures()?;
        let i = s.resolve(h)?;
        s.regrows(i).then(|| s.rooted(i))
    }

    /// The brigade regiment `h` marches in and its place in it (see
    /// [`brigades`]), if it marches in one.
    pub fn brigade(&self, h: RegimentHandle) -> Option<brigades::BrigadeView> {
        let i = self.regiments.resolve(h)?;
        self.brigades.view(&self.regiments, i)
    }

    /// Whether regiment `h` is a worker (Conquest only).
    pub fn is_worker(&self, h: RegimentHandle) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        self.regiments.get(h).is_some_and(|r| c.unit(r.unit).worker)
    }

    /// Whether regiment `h` is a worker that burrows in where it gathers
    /// (see [`ConquestUnit::burrows`]).
    pub fn burrows(&self, h: RegimentHandle) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        self.regiments
            .get(h)
            .is_some_and(|r| c.unit(r.unit).burrows)
    }

    /// The node regiment `h` is burrowed at, if it is a worker that burrows
    /// standing at the node it works.
    pub fn burrowed_at(&self, h: RegimentHandle) -> Option<u16> {
        if !self.burrows(h) {
            return None;
        }
        let node = self.gathers_at(h)?;
        let at = *self.economy()?.node_positions().get(usize::from(node))?;
        let reach = u64::from(economy::NODE_REACH.raw().unsigned_abs());
        let here = self.regiments.get(h)?.position;
        ((at - here).length_sq_raw() <= reach * reach).then_some(node)
    }

    /// The linked root-veins building that carries home what `owner`
    /// gathers at `point`: of those whose veins reach it, the nearest.
    pub fn vein_home(&self, owner: PlayerId, point: FxVec2) -> Option<veins::VeinView> {
        self.structures()?.vein_home_view(owner, point)
    }

    /// Whether `point` lies on `owner`'s linked root-veins.
    pub fn on_veins(&self, owner: PlayerId, point: FxVec2) -> bool {
        self.structures().is_some_and(|s| s.on_veins(owner, point))
    }

    /// This tick's chords (Conquest only; see [`chords`]).
    pub fn chords(&self) -> &[chords::Chord] {
        self.structures().map_or(&[], Structures::chords)
    }

    /// This tick's links, each with the harmony of the best chord it is an
    /// edge of (Conquest only; see [`chords`]).
    pub fn links(&self) -> &[chords::Link] {
        self.structures().map_or(&[], Structures::links)
    }

    /// The finished buildings powering a field (Conquest only).
    pub fn power_fields(&self) -> impl Iterator<Item = power::FieldView> + '_ {
        self.structures()
            .into_iter()
            .flat_map(Structures::field_views)
    }

    /// For a building that needs power: whether it has it now. `None` for
    /// any other (Conquest only).
    pub fn powered(&self, h: StructureHandle) -> Option<bool> {
        let s = self.structures()?;
        let i = s.resolve(h)?;
        s.needs_power(i).then(|| s.powered(i))
    }

    /// Whether one of `owner`'s fields of power reaches a building of type
    /// `building` with its north-west tile at `tile`, turned `turn` quarter
    /// turns (Conquest only).
    pub fn power_reaches(
        &self,
        owner: PlayerId,
        building: BuildingId,
        tile: (i32, i32),
        turn: u8,
    ) -> bool {
        self.structures().is_some_and(|s| {
            (s.buildings().get(usize::from(building)))
                .is_some_and(|b| s.power_reaches(owner, b.footprint(tile, turn)))
        })
    }

    /// Whether regiment `h` stands on a wall (see [`crate::manning`]).
    pub fn on_wall(&self, h: RegimentHandle) -> bool {
        self.regiments
            .resolve(h)
            .is_some_and(|i| self.regiments.on_wall[i])
    }

    /// The wall tiles regiment `h` holds, in the order its soldiers stand
    /// on them (soldier `k` on tile `k` modulo their number); empty unless
    /// it is on a wall.
    pub fn wall_tiles(&self, h: RegimentHandle) -> &[StructureHandle] {
        self.conquest
            .as_ref()
            .map_or(&[], |c| c.manning.tiles_of(h))
    }

    /// The pieces of raised wall joined to wall piece `h` that can be
    /// walked along from it, itself first and the nearest along it next.
    pub fn walkway_from(&self, h: StructureHandle) -> Vec<StructureHandle> {
        (self.conquest.as_ref()).map_or(Vec::new(), |c| c.walkway_from(h))
    }

    /// What raising `player`'s wall tile `h` a level would do: the next
    /// level, how many tiles it raises and what that costs, or why it
    /// can't (see [`crate::Command::RaiseWall`]). A side that can't pay gets
    /// [`WallRaise::afford`] false, not a refusal, so the price can still
    /// be shown.
    pub fn wall_level(&self, player: PlayerId, h: StructureHandle) -> Result<WallRaise, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.wall_level(player, h).map(|(raise, _)| raise)
    }

    /// Every side's planned wall tiles (Conquest only), in the order they
    /// were planned (see [`blueprints`]).
    pub fn plans(&self) -> &[blueprints::Plan] {
        self.conquest.as_ref().map_or(&[], |c| c.blueprints.plans())
    }

    /// Whether worker `h` is working its side's plans.
    pub fn works_plans(&self, h: RegimentHandle) -> bool {
        self.conquest
            .as_ref()
            .is_some_and(|c| c.blueprints.workers().contains(&h))
    }

    /// The match's research: its studies, and what each side knows and has
    /// under way (Conquest only).
    pub fn research(&self) -> Option<&Research> {
        Some(&self.conquest.as_ref()?.research)
    }

    /// What worker `h` is clearing, if it is clearing (Conquest only).
    pub fn clearing_of(&self, h: RegimentHandle) -> Option<clearing::ClearingView> {
        let c = self.conquest.as_ref()?;
        let (area, then) = c
            .clearing
            .job_of(&self.regiments, self.regiments.resolve(h)?)?;
        Some(clearing::ClearingView {
            area,
            then: then.map(|p| (p.building, p.tile, p.turn)),
        })
    }

    /// The tile worker `h` is clearing, once work has begun on it and
    /// unless the worker is fighting (Conquest only). The game shows the
    /// felling with it, and checks the worker is at the tile; nothing in
    /// the simulation reads it.
    pub fn clearing_tile_of(&self, h: RegimentHandle) -> Option<(i32, i32)> {
        let c = self.conquest.as_ref()?;
        let side = self.terrain.growth_side();
        c.clearing
            .working_tile(&self.regiments, self.regiments.resolve(h)?, side)
    }

    /// Every building paid for and waiting on its ground being cleared:
    /// its owner, type, north-west tile and quarter turns (Conquest only).
    pub fn pledged(&self) -> impl Iterator<Item = (PlayerId, BuildingId, (i32, i32), u8)> + '_ {
        (self.conquest.iter())
            .flat_map(|c| c.clearing.pledges())
            .map(|p| (p.owner, p.building, p.tile, p.turn))
    }

    /// The node regiment `h` is gathering at, if any (Conquest only): not
    /// a pile laid in the slot of the one it emptied, while it takes that
    /// one's last load home.
    pub fn gathers_at(&self, h: RegimentHandle) -> Option<u16> {
        let i = self.regiments.resolve(h)?;
        self.economy()?.gathers_from(&self.regiments, i)
    }

    /// `player`'s workers with nothing to do (Conquest only): standing
    /// still, unbroken, out of melee, and gathering, building, clearing,
    /// working the plans or attacking nothing.
    pub fn idle_workers(&self, player: PlayerId) -> impl Iterator<Item = RegimentHandle> + '_ {
        self.conquest.iter().flat_map(move |c| {
            self.regiments
                .iter()
                .filter(move |r| {
                    r.owner == player
                        && !r.moving
                        && !r.engaged
                        && !r.morale.broken()
                        && c.units.get(usize::from(r.unit)).is_some_and(|u| u.worker)
                        && !c.blueprints.workers().contains(&r.handle)
                        && (self.regiments.resolve(r.handle))
                            .is_some_and(|i| !c.has_job(&self.regiments, i))
                })
                .map(|r| r.handle)
        })
    }

    /// The map's neutral trade posts, in tiles, by the index
    /// [`TradePost::Hamlet`] names them with (Conquest only).
    pub fn trade_posts(&self) -> &[FxVec2] {
        self.economy().map_or(&[], Economy::posts)
    }

    /// Whether regiment `h` trades (see [`ConquestUnit::trades`]).
    pub fn trades(&self, h: RegimentHandle) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        self.regiments
            .get(h)
            .is_some_and(|r| c.unit(r.unit).trades())
    }

    /// The trade post caravan `h` is working, if it is trading (Conquest
    /// only).
    pub fn trades_at(&self, h: RegimentHandle) -> Option<TradePost> {
        let i = self.regiments.resolve(h)?;
        self.economy()?.trade_of(&self.regiments, i)
    }

    /// What caravan `h` carries, in whole Grub, if it carries any
    /// (Conquest only).
    pub fn cargo(&self, h: RegimentHandle) -> Option<u32> {
        let i = self.regiments.resolve(h)?;
        Some(self.economy()?.cargo_of(&self.regiments, i)).filter(|&g| g > 0)
    }

    /// Whether `post` is a trade post for `player`'s caravans now: the
    /// check [`crate::Command::Trade`] makes of it (Conquest only).
    pub fn is_trade_post(&self, player: PlayerId, post: TradePost) -> bool {
        (self.conquest.as_ref()).is_some_and(|c| c.is_trade_post(player, &self.stances, post))
    }

    /// `player`'s caravans with nothing to do (Conquest only): standing
    /// still, unbroken and out of melee, and trading nowhere.
    pub fn idle_traders(&self, player: PlayerId) -> impl Iterator<Item = RegimentHandle> + '_ {
        self.conquest.iter().flat_map(move |c| {
            self.regiments
                .iter()
                .filter(move |r| {
                    r.owner == player
                        && !r.moving
                        && !r.engaged
                        && !r.morale.broken()
                        && c.unit(r.unit).trades()
                        && self.trades_at(r.handle).is_none()
                })
                .map(|r| r.handle)
        })
    }

    /// What regiment `h` carries, if anything (Conquest only).
    pub fn carries(&self, h: RegimentHandle) -> Option<(Resource, u32)> {
        let i = self.regiments.resolve(h)?;
        self.economy()?.carried(&self.regiments, i)
    }

    /// The building regiment `h` is attacking, if any.
    pub fn siege_target(&self, h: RegimentHandle) -> Option<StructureHandle> {
        self.job_of(h, Work::Attack)
    }

    /// The building regiment `h` is building or mending, if any.
    pub fn building_target(&self, h: RegimentHandle) -> Option<StructureHandle> {
        self.job_of(h, Work::Build)
    }

    fn job_of(&self, h: RegimentHandle, work: Work) -> Option<StructureHandle> {
        let i = self.regiments.resolve(h)?;
        self.structures()?
            .job_of(&self.regiments, i)
            .filter(|&(_, w)| w == work)
            .map(|(s, _)| s)
    }

    /// The match's regiment types, indexed by [`UnitId`].
    pub fn units(&self) -> &[UnitStats] {
        &self.units
    }

    /// Number of ticks simulated so far.
    pub fn tick_count(&self) -> u32 {
        self.tick
    }

    /// [`World::worker_of`] for an order that may name no worker: `None`
    /// when one is named but isn't `player`'s, `Some(None)` when none is.
    pub(super) fn optional_worker(
        &self,
        player: PlayerId,
        h: Option<RegimentHandle>,
    ) -> Option<Option<usize>> {
        match h {
            Some(h) => self.worker_of(player, h).map(Some),
            None => Some(None),
        }
    }

    /// The slot of `player`'s regiment `h`, if it is theirs and not
    /// broken: one they can set to work.
    pub(super) fn worker_of(&self, player: PlayerId, h: RegimentHandle) -> Option<usize> {
        self.regiments.standing(h, player)
    }

    /// Whether the armies are still deploying: time stands still, and only
    /// placing, formations and readiness are accepted (see [`crate::deploy`]).
    pub fn deploying(&self) -> bool {
        self.deploy.active(self.tick)
    }

    /// `player`'s deployment zone, if the match has a deployment phase.
    pub fn deploy_zone(&self, player: PlayerId) -> Option<Zone> {
        self.deploying().then(|| self.deploy.zone(player)).flatten()
    }

    /// Whether `player` has said they are done deploying.
    pub fn deploy_ready(&self, player: PlayerId) -> bool {
        self.deploy.is_ready(player)
    }

    /// Ticks of battle so far: the ticks since deployment ended, or all of
    /// them in a match without one.
    pub fn battle_ticks(&self) -> u32 {
        self.deploy.battle_ticks(self.tick)
    }

    /// Ticks until the battle starts, while deploying.
    pub fn deploy_ticks_left(&self) -> u32 {
        self.deploy.ticks_left(self.tick)
    }

    /// Who fights whom.
    pub fn stances(&self) -> &Stances {
        &self.stances
    }

    /// Whether `a`'s regiments fight `b`'s (see [`Stances::hostile`]).
    pub fn hostile(&self, a: PlayerId, b: PlayerId) -> bool {
        self.stances.hostile(a, b)
    }

    /// Whether this is a rehearsal's world (see [`World::scratch`]):
    /// it sets no flood or flash flood going, and keeps the fords as it
    /// found them.
    pub fn is_scratch(&self) -> bool {
        self.scratch
    }

    /// The ground's heights, water and cover, and what they do in a fight.
    pub fn terrain(&self) -> &Terrain {
        &self.terrain
    }

    /// Whether the match is played in fog of war (see [`crate::vision`]).
    pub fn fog(&self) -> bool {
        self.vision.fogged()
    }

    /// Where `party`'s side looks round from in fog of war, into `out`,
    /// which is cleared first: one [`lines::Look`] for each of the side's
    /// regiments and buildings, reaching as far as it sees straight out
    /// from its longer sides, and for each rumour. The simulation's own
    /// sight is edge to edge, so it reaches a little further at the corners
    /// and less off the short sides.
    pub fn looks(&self, party: PlayerId, out: &mut Vec<lines::Look>) {
        out.clear();
        let friend = |owner| !self.stances.hostile(party, owner);
        let round = |b: combat::Block, sight: Fx, eyes| lines::Look {
            at: b.centre,
            reach: sight + b.half_width.max(b.half_depth),
            eyes,
        };
        let regs = &self.regiments;
        for i in (0..regs.alive.len()).filter(|&i| regs.alive[i] && friend(regs.owner[i])) {
            let unit = &self.units[usize::from(regs.unit[i])];
            out.push(round(
                combat::Block::of(regs, &self.units, i),
                self.vision.sight(unit),
                Some(lines::eyes_of(unit)),
            ));
        }
        let posts = self.vision.posts().filter(|&(owner, ..)| friend(owner));
        out.extend(posts.map(|(_, block, sight, eyes)| round(block, sight, eyes)));
    }

    /// Whether `party` may go after regiment `h`: it sees it, or only the
    /// dark hides it from it (an army is heard in the dark, but not through
    /// fog of war; see [`crate::vision`]).
    pub fn faces(&self, party: PlayerId, h: RegimentHandle) -> bool {
        self.sees(party, h)
            || (!self.deploying()
                && self
                    .regiments
                    .resolve(h)
                    .is_some_and(|i| self.vision.faces(party, i, self.regiments.owner[i])))
    }

    /// Whether regiment `h` is hidden from its enemies by the dark alone,
    /// not by cover (see [`crate::vision`]).
    pub fn in_dark(&self, h: RegimentHandle) -> bool {
        !self.deploying()
            && self
                .regiments
                .resolve(h)
                .is_some_and(|i| self.vision.in_dark(i))
    }

    /// How far each soldier of regiment `h` stands off his slot, in slot
    /// order: nothing while it sleeps, or if `h` is gone (see [`crate::bodies`]).
    pub fn men_off_slot(&self, h: RegimentHandle) -> impl Iterator<Item = FxVec2> + '_ {
        let i = self.regiments.resolve(h);
        let n = i.map_or(0, |i| usize::from(self.regiments.models[i]));
        (0..n).map(move |k| i.map_or(FxVec2::ZERO, |i| self.regiments.off_slot(i, k as u16)))
    }

    /// The middle line of the bridge regiment `h` is on or within a few
    /// tiles of either end of, mouth to mouth, if it bends; empty otherwise.
    pub fn winding(&self, h: RegimentHandle) -> &[FxVec2] {
        self.regiments.resolve(h).map_or(&[], |i| {
            passages::winding(self.nav.passages(), self.regiments.position[i])
        })
    }

    /// Where each soldier of regiment `h` stands, in slot order: his slot,
    /// or where his body has been pushed to off it (see [`crate::bodies`]);
    /// nothing if `h` is gone.
    pub fn men_at(&self, h: RegimentHandle) -> impl Iterator<Item = FxVec2> + '_ {
        let i = self.regiments.resolve(h);
        let n = i.map_or(0, |i| self.regiments.models[i]);
        (0..n).filter_map(move |k| i.map(|i| combat::man_pos(&self.regiments, &self.units, i, k)))
    }

    /// Whether `party`'s side can see regiment `h` (see [`crate::vision`]). Always
    /// true on a map with no cover and no fog of war, and for a party's own
    /// and its allies' regiments; false for a regiment that is gone.
    /// While deploying, no enemy regiment is seen.
    pub fn sees(&self, party: PlayerId, h: RegimentHandle) -> bool {
        self.regiments.resolve(h).is_some_and(|i| {
            let owner = self.regiments.owner[i];
            !(self.deploying() && self.stances.hostile(party, owner))
                && self.vision.sees(party, i, owner)
        })
    }

    /// Whether `party`'s side sees building `v`, or the spot where it stood,
    /// at this moment, as fog of war has it: its own and its allies' always.
    /// (That it has seen it once is [`structures::StructureView::seen_by`].)
    pub fn sees_building(&self, party: PlayerId, v: &structures::StructureView) -> bool {
        self.structures().is_none_or(|s| {
            !s.in_fog()
                || self.vision.sees_building(
                    &self.regiments,
                    &self.combat,
                    &self.units,
                    &self.stances,
                    &self.terrain,
                    s,
                    party,
                    v,
                )
        })
    }

    /// How the battle was decided, once it has been: a side held the field
    /// (see [`verdict`]).
    pub fn verdict(&self) -> Option<Verdict> {
        self.judge.verdict()
    }

    /// The tick Conquest player `party` is out unless it lays a main
    /// building first, while it has none ([`crate::EXILE_TICKS`] after it lost
    /// its last).
    pub fn exiled(&self, party: PlayerId) -> Option<u32> {
        self.judge.throne()?.exiled(party)
    }

    /// Whether `party` has surrendered ([`crate::Command::Concede`]).
    pub fn has_conceded(&self, party: PlayerId) -> bool {
        self.judge.has_conceded(party)
    }

    /// Whether Conquest player `party` is out of the match.
    pub fn is_out(&self, party: PlayerId) -> bool {
        self.judge.throne().is_some_and(|t| t.is_out(party))
    }

    /// The Titan's Heart, in a Conquest match played for it.
    pub fn heart(&self) -> Option<HeartView> {
        self.judge.throne()?.heart(self.battle_ticks())
    }

    /// The party holding the field right now, if one is (see [`verdict`]).
    pub fn holding_the_field(&self) -> Option<PlayerId> {
        // Conquest's rulings don't count it.
        if self.deploying() || self.judge.throne().is_some() {
            return None;
        }
        verdict::holding_the_field(&self.regiments, &self.stances, &self.vision)
    }

    /// Whether cover or the lie of the land hides regiment `h` from every
    /// enemy of its owner (see [`crate::vision`]; being out of reach in fog of war
    /// is not hiding).
    pub fn hidden(&self, h: RegimentHandle) -> bool {
        self.regiments.resolve(h).is_some_and(|i| {
            let owner = self.regiments.owner[i];
            self.vision.hidden(i, owner) || self.vision.in_dead_ground(i, owner)
        })
    }

    /// Whether regiment `h` is caught off guard by an ambush: its blows deal
    /// less damage for a few seconds.
    pub fn caught_off_guard(&self, h: RegimentHandle) -> bool {
        self.regiments
            .resolve(h)
            .is_some_and(|i| self.vision.off_guard(i))
    }

    /// What happened in the last tick, in a fixed order: volleys loosed,
    /// volleys landed, then each regiment's losses, change of heart and
    /// first contact, by slot, then ambushes. None in a rehearsal's scratch
    /// world.
    pub fn events(&self) -> &[events::Event] {
        self.events.list()
    }

    /// The melee blows struck in the last tick, soldier on soldier, in the
    /// order they were struck (docs/28-soldier-combat.md). None in a
    /// rehearsal's scratch world; in a very big battle some may be left out.
    pub fn blows(&self) -> &[combat::Blow] {
        self.combat.blows()
    }

    /// The ambushes sprung in the last tick.
    pub fn ambushes(&self) -> &[Ambush] {
        self.vision.ambushes()
    }

    /// The walkable ground and the route searches in progress.
    pub fn nav(&self) -> &Nav {
        &self.nav
    }

    /// Where a regiment is still headed: the waypoints ahead of it, ending
    /// at its destination. Empty when it is standing, or waiting for a route.
    /// For one marching in a brigade (see [`brigades`]), the turns of the
    /// brigade's way ahead of it; [`World::goal`] is where it goes from the
    /// last of them.
    pub fn route(&self, h: RegimentHandle) -> &[FxVec2] {
        match self.regiments.resolve(h) {
            Some(i) => match self.brigades.way(&self.regiments, i) {
                Some(way) => way,
                None => self.nav.route_ahead(i, self.regiments.target[i]),
            },
            None => &[],
        }
    }

    /// Where a regiment's march ends: the place its order sent it (marching
    /// in a brigade, that is not the point it walks at now). `None` when it
    /// has nowhere to go.
    pub fn goal(&self, h: RegimentHandle) -> Option<FxVec2> {
        let i = self.regiments.resolve(h)?;
        match self.brigades.of(&self.regiments, i) {
            Some((_, end)) => Some(end),
            None => self.regiments.target[i],
        }
    }

    /// The facing regiment `h` was ordered to take where it is going, if
    /// any.
    pub fn goal_facing(&self, h: RegimentHandle) -> Option<Angle> {
        self.regiments.target_facing[self.regiments.resolve(h)?]
    }

    /// Volleys in flight, for drawing arrows.
    pub fn volleys(&self) -> impl Iterator<Item = combat::VolleyView> + '_ {
        self.combat.volleys()
    }

    /// The champions' challenge, once one has been called (it stays after
    /// the duel is over).
    pub fn challenge(&self) -> Option<&Challenge> {
        self.champions.as_ref()?.challenge()
    }

    /// Each side's general, once picked (see [`crate::generals`]): none in
    /// Conquest.
    pub fn generals(&self) -> impl Iterator<Item = &General> {
        self.generals.iter().flat_map(Generals::iter)
    }

    /// Every player's heroes, standing or fallen (see [`heroes`]): hired
    /// in Conquest, or placed in a Field Battle ([`crate::Command::SpawnHero`]).
    pub fn heroes(&self) -> impl Iterator<Item = &heroes::Hero> {
        self.heroes.iter()
    }

    /// Regiment `h`'s hit points left and at full strength (a hero's
    /// with its level's).
    pub fn health_of(&self, h: RegimentHandle) -> Option<(u32, u32)> {
        let i = self.regiments.resolve(h)?;
        let stats = self.units.get(usize::from(self.regiments.unit[i]))?;
        let left = self
            .regiments
            .model_hp(h)?
            .iter()
            .map(|&hp| u32::from(hp))
            .sum();
        Some((left, self.regiments.full_hp(i, stats)))
    }

    /// The hero regiment `h` is, if it is one.
    pub fn hero_of(&self, h: RegimentHandle) -> Option<&heroes::Hero> {
        self.heroes.of_regiment(h)
    }
}
