//! Scratch worlds (engine hooks 5 and 6 in docs/18-ai.md): an empty world on
//! the same map, and a regiment put on the field just as it stands
//! mid-battle. The battle AI rehearses its plans in them.
//!
//! A scratch world shares the match's map (the walkable grid and its portal
//! graph, and the ground's heights, built once when the match starts) instead
//! of building it again, so making one costs little more than its regiment
//! pool. Nothing here runs inside [`World::tick`], so it may allocate.

use alloc::vec::Vec;

use gc_fixed::{Angle, FxVec2, Pcg32};

use crate::combat::Combat;
use crate::formation::MAX_MODELS;
use crate::morale::{self, MoraleState};
use crate::nav::{Nav, NavSnapshot};
use crate::regiments::{RegimentHandle, RegimentView, Regiments};
use crate::sky::SkyState;
use crate::vision::Vision;
use crate::{Formation, PlayerId, Stances, Terrain, UnitId, UnitStats, World, streams};

/// Read-only snapshot of a match's map and round metadata, cheap enough to
/// capture on the main thread and share across rehearsal workers.
#[derive(Clone)]
pub struct ScratchSnapshot {
    tick: u32,
    fogged: bool,
    map_tiles: u32,
    units: Vec<UnitStats>,
    stances: Stances,
    terrain: Terrain,
    sky: SkyState,
    fires: crate::fire::Fires,
    flood: crate::flood::Flood,
    combat_civil: Vec<bool>,
    combat_engines: Vec<Option<crate::siege_kit::Engine>>,
    nav: NavSnapshot,
}

/// A regiment as it stands mid-battle: what [`World::spawn_standing`] puts on
/// the field. Everything here is something a player can see of a regiment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    pub owner: PlayerId,
    pub unit: UnitId,
    /// Centre of the block.
    pub position: FxVec2,
    pub facing: Angle,
    /// Soldiers per rank it was given (kept between 1 and `models`), not
    /// what it may be squeezed to for now in tight ground: it narrows
    /// again by itself there.
    pub files: u16,
    /// Line unless the unit can form this one.
    pub formation: Formation,
    /// Soldiers standing, each at full hit points (at most the unit's full
    /// strength; zero puts nothing on the field).
    pub models: u16,
    /// Morale in points, 0 to 100 (ignored for units that never rout), and
    /// the state it is in.
    pub morale_points: u8,
    pub morale: MoraleState,
    /// Its veteran rank, 0 to 3 (see [`crate::veterancy`]).
    pub rank: u8,
    /// What it fights with of its side's research.
    pub lore: crate::research::Lore,
    /// Hidden from every enemy: standing in cover, it starts unseen by
    /// them. Otherwise everyone has seen it for a while, so it is no
    /// surprise to anyone.
    pub hidden: bool,
    /// Torches lit (they burn only in the dark).
    pub torches: bool,
}

/// Regiment slot `i`, just spawned at full strength, keeps only `models`
/// soldiers (at least one, at most full strength; the rest are gone), stands
/// `files` to a rank and has the experience of veteran `rank`.
pub(crate) fn wear(
    r: &mut Regiments,
    i: usize,
    stats: &crate::UnitStats,
    models: u16,
    files: u16,
    rank: u8,
) {
    let models = models.clamp(1, stats.models);
    r.models[i] = models;
    r.set_frontage(i, files);
    let m = MAX_MODELS as usize;
    r.hp[i * m..][models as usize..m].fill(0);
    r.xp[i] = crate::veterancy::xp_for(rank.min(3));
}

impl Standing {
    /// How the regiment `view` shows stands, `hidden` or not.
    pub fn of(view: &RegimentView, hidden: bool) -> Standing {
        Standing {
            owner: view.owner,
            unit: view.unit,
            position: view.position,
            facing: view.facing,
            files: view.frontage,
            formation: view.formation,
            models: view.models,
            morale_points: view.morale_points,
            morale: view.morale,
            rank: view.rank,
            lore: view.lore,
            hidden,
            torches: view.torches,
        }
    }
}

impl World {
    /// An empty world on the same map as this one, sharing its walkable
    /// grid, with the same regiment types and stances (and no champions or
    /// deployment),
    /// its clock at this
    /// world's tick (so staggered checks fall on the same ticks), room for
    /// `capacity` regiments and its own random streams from `seed`.
    pub fn scratch(&self, capacity: u32, seed: u64) -> World {
        let n = capacity.max(1);
        let mut vision = Vision::new(n as usize, &self.terrain, &self.stances);
        // A rehearsal in fog of war is in fog too (without the buildings'
        // watch, as it has no buildings).
        if self.vision.fogged() {
            vision.fog(n as usize, 0, self.map_tiles);
        }
        World {
            tick: self.tick,
            rng: Pcg32::new(seed, streams::WORLD),
            combat_rng: Pcg32::new(seed, streams::COMBAT),
            combat: Combat::new(n as usize).like(&self.combat).untold(),
            body_scratch: crate::bodies::Scratch::new(),
            filing: crate::passages::Filing::default(),
            units: self.units.clone(),
            map_tiles: self.map_tiles,
            nav: self.nav.sharing(n as usize),
            stances: self.stances.clone(),
            terrain: self.terrain.clone(),
            vision,
            // A rehearsal is all battle.
            deploy: crate::deploy::Deployment::default(),
            champions: None,
            generals: None,
            judge: crate::verdict::Judge::default(),
            // A rehearsal tells no one what happens in it.
            events: crate::events::Events::none(),
            scratch: true,
            // Rehearsals are of battles: buildings still block the shared
            // ground, but can't be attacked or put up here.
            conquest: None,
            // Under the same sky, so it sees and shoots as far.
            sky: self.sky.clone(),
            // In the same fires, so it burns as the match does.
            fires: self.fires.clone(),
            // By the same rivers: the water rises and falls in its terrain,
            // and the fords stay as they are on the walkable grid it
            // shares.
            flood: self.flood.clone(),
            stranded: Vec::new(),
            flood_fords: None,
            brigades: crate::brigades::Brigades::new(n as usize),
            prisoners: crate::prisoners::Prisoners::with_capacity(n as usize),
            // Rehearsals have no heroes: one fights as a regiment of one.
            roster: Vec::new(),
            heroes: crate::heroes::Heroes::new(),
            steering: crate::steering::Steering::new(),
            // Creeps copied in are plain regiments here: no camp wakes
            // them in a rehearsal.
            camps: crate::camps::Camps::default(),
            camp_moves: Vec::new(),
            // Garrisons likewise: their bands' foes come with the stances.
            hamlets: crate::hamlets::Hamlets::default(),
            sites: crate::sites::Sites::default(),
            companies: crate::companies::Companies::default(),
            titan: crate::titan::Titan::default(),
            shrines: crate::shrines::Shrines::default(),
            gut_fog: crate::gut_fog::GutFog::seeded(0),
            siege: None,
            hamlet_moves: Vec::new(),
            regiments: Regiments::with_capacity(n),
        }
        .with_air()
    }

    /// Capture a lightweight read-only snapshot of this world's shared map
    /// grids and round metadata so rehearsal workers can initialize or reset
    /// scratch worlds off the main thread.
    pub fn scratch_snapshot(&self) -> ScratchSnapshot {
        ScratchSnapshot {
            tick: self.tick,
            fogged: self.vision.fogged(),
            map_tiles: self.map_tiles,
            units: self.units.clone(),
            stances: self.stances.clone(),
            terrain: self.terrain.clone(),
            sky: self.sky.clone(),
            fires: self.fires.clone(),
            flood: self.flood.clone(),
            combat_civil: self.combat.civil_flags().to_vec(),
            combat_engines: self.combat.engine_flags().to_vec(),
            nav: self.nav.snapshot(),
        }
    }

    /// Build a fresh scratch world from `snap` with room for `capacity`
    /// regiments and random streams seeded from `seed`.
    pub fn from_snapshot(snap: &ScratchSnapshot, capacity: u32, seed: u64) -> World {
        let n = capacity.max(1);
        let mut vision = Vision::new(n as usize, &snap.terrain, &snap.stances);
        if snap.fogged {
            vision.fog(n as usize, 0, snap.map_tiles);
        }
        let mut combat = Combat::new(n as usize).untold();
        combat.reset_untold(n as usize, &snap.combat_civil, &snap.combat_engines);
        World {
            tick: snap.tick,
            rng: Pcg32::new(seed, streams::WORLD),
            combat_rng: Pcg32::new(seed, streams::COMBAT),
            combat,
            body_scratch: crate::bodies::Scratch::new(),
            filing: crate::passages::Filing::default(),
            units: snap.units.clone(),
            map_tiles: snap.map_tiles,
            nav: Nav::from_snapshot(&snap.nav, n as usize),
            stances: snap.stances.clone(),
            terrain: snap.terrain.clone(),
            vision,
            deploy: crate::deploy::Deployment::default(),
            champions: None,
            generals: None,
            judge: crate::verdict::Judge::default(),
            events: crate::events::Events::none(),
            scratch: true,
            conquest: None,
            sky: snap.sky.clone(),
            fires: snap.fires.clone(),
            flood: snap.flood.clone(),
            stranded: Vec::new(),
            flood_fords: None,
            brigades: crate::brigades::Brigades::new(n as usize),
            prisoners: crate::prisoners::Prisoners::with_capacity(n as usize),
            roster: Vec::new(),
            heroes: crate::heroes::Heroes::new(),
            steering: crate::steering::Steering::new(),
            camps: crate::camps::Camps::default(),
            camp_moves: Vec::new(),
            hamlets: crate::hamlets::Hamlets::default(),
            sites: crate::sites::Sites::default(),
            companies: crate::companies::Companies::default(),
            titan: crate::titan::Titan::default(),
            shrines: crate::shrines::Shrines::default(),
            gut_fog: crate::gut_fog::GutFog::seeded(0),
            siege: None,
            hamlet_moves: Vec::new(),
            regiments: Regiments::with_capacity(n),
        }
        .with_air()
    }

    /// Clear and reinitialize this scratch world in place from `snap`,
    /// growing buffers only when `capacity` exceeds their current capacity.
    pub fn reset_from(&mut self, snap: &ScratchSnapshot, capacity: u32, seed: u64) {
        let n = capacity.max(1);
        let cap = n as usize;
        self.tick = snap.tick;
        self.rng = Pcg32::new(seed, streams::WORLD);
        self.combat_rng = Pcg32::new(seed, streams::COMBAT);
        self.combat
            .reset_untold(cap, &snap.combat_civil, &snap.combat_engines);
        self.body_scratch.reset();
        self.filing.reset();
        self.units.clone_from(&snap.units);
        self.map_tiles = snap.map_tiles;
        self.nav.reset_sharing(&snap.nav, cap);
        self.stances.clone_from(&snap.stances);
        self.terrain.clone_from(&snap.terrain);
        self.vision.reset(
            cap,
            &self.terrain,
            &self.stances,
            snap.fogged,
            snap.map_tiles,
        );
        self.deploy = crate::deploy::Deployment::default();
        self.champions = None;
        self.generals = None;
        self.judge = crate::verdict::Judge::default();
        self.events = crate::events::Events::none();
        self.scratch = true;
        self.conquest = None;
        self.sky.clone_from(&snap.sky);
        self.fires.clone_from(&snap.fires);
        self.flood.clone_from(&snap.flood);
        self.stranded.clear();
        self.flood_fords = None;
        self.brigades.reset(cap);
        self.prisoners.reset(cap);
        self.roster.clear();
        self.heroes.reset();
        self.steering.reset();
        self.camps = crate::camps::Camps::default();
        self.camp_moves.clear();
        self.hamlets = crate::hamlets::Hamlets::default();
        self.sites = crate::sites::Sites::default();
        self.companies = crate::companies::Companies::default();
        self.titan = crate::titan::Titan::default();
        self.shrines = crate::shrines::Shrines::default();
        self.gut_fog = crate::gut_fog::GutFog::seeded(0);
        self.siege = None;
        self.hamlet_moves.clear();
        self.regiments.reset(n);
        self.set_air();
    }

    /// Put a regiment on the field as `s` describes it, mid-battle (engine
    /// hook 6). With `slot`, it takes that handle (its slot must be free),
    /// so it can be found by the handle it has in another world. It stands
    /// with no orders; a routing or shattered regiment counts as having just
    /// broken; one not `hidden` has been seen by everyone for a while.
    ///
    /// Only on a scratch world: a match's own world changes only by its
    /// players' commands (review fix R21). Returns `None` on a match's own
    /// world, if the unit is unknown, the owner is past
    /// [`MAX_PARTIES`](crate::MAX_PARTIES), there are no soldiers, or there
    /// is no room (or `slot` is taken).
    pub fn spawn_standing(
        &mut self,
        s: &Standing,
        slot: Option<RegimentHandle>,
    ) -> Option<RegimentHandle> {
        let stats = *self.units.get(s.unit as usize)?;
        // The owner is checked before a slot is claimed for it.
        if !self.scratch || s.models == 0 || usize::from(s.owner) >= crate::MAX_PARTIES {
            return None;
        }
        if let Some(h) = slot
            && !self.regiments.claim(h)
        {
            return None;
        }
        let h = self
            .regiments
            .spawn(s.owner, s.unit, s.position, s.facing, &stats)?;
        let r = &mut self.regiments;
        let i = h.index as usize;
        wear(r, i, &stats, s.models, s.files, s.rank);
        r.lore[i] = s.lore.0;
        if stats.can_form(s.formation) {
            r.formation[i] = s.formation;
        }
        if stats.morale > 0 {
            let points = i16::from(s.morale_points).min(i16::from(stats.morale));
            r.morale[i] = points * morale::SCALE;
        }
        r.morale_state[i] = s.morale;
        r.light(h, s.torches);
        if s.morale.broken() {
            r.last_rout[i] = self.tick + 1;
        }
        self.vision
            .start(&self.regiments, &self.units, &self.terrain, i);
        if !s.hidden {
            self.vision.show(i);
        }
        Some(h)
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use crate::scenario::{DRILL_UNITS, Drill, ribs_map};
    use crate::{Capacities, Ground, MatchSetup, World};

    #[test]
    fn scratch_snapshot_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<super::ScratchSnapshot>();
    }

    /// A scratch world dirtied by a prior playout and reset via
    /// [`World::reset_from`] produces the exact same [`World::state_hash`] as a
    /// fresh [`World::scratch`] after spawning standing regiments and ticking
    /// for 200 ticks (including across capacity changes and fog of war).
    #[test]
    fn reset_from_matches_fresh_scratch_state_hash() {
        let nav = ribs_map(256);
        let mut world = World::new(&MatchSetup {
            seed: 41,
            capacities: Capacities::default(),
            units: &DRILL_UNITS,
            map_tiles: 256,
            nav: &nav,
            teams: &[0, 1],
            ground: Ground::FLAT,
            champions: false,
            sky: crate::Sky::STILL,
            generals: false,
        });
        let mut drill = Drill::new(13);
        drill.regiments_per_player = 12;
        drill.unit_of = |p, _, _| [0, 1, 2, 3][p as usize % 4];
        let mut commands = Vec::new();
        for _ in 0..400 {
            drill.commands_for(&world, &mut commands);
            world.tick(&commands);
        }

        let standings: Vec<_> = world
            .regiments
            .iter()
            .map(|r| (r.handle, super::Standing::of(&r, false)))
            .collect();
        let cap = standings
            .iter()
            .map(|(h, _)| h.index + 1)
            .max()
            .unwrap_or(1);

        let snap = world.scratch_snapshot();
        // Dirty a reusable scratch world with a different seed, smaller initial
        // capacity (to exercise buffer growth), and active melee/volleys/routes.
        let mut reused = World::from_snapshot(&snap, cap.saturating_sub(4).max(1), 999);
        for (h, s) in standings.iter().take(cap.saturating_sub(4).max(1) as usize) {
            reused.spawn_standing(s, Some(*h));
        }
        let mut dirty_drill = Drill::new(99);
        for _ in 0..120 {
            dirty_drill.commands_for(&reused, &mut commands);
            reused.tick(&commands);
        }

        // Now reset `reused` from `snap` and compare tick-for-tick against a
        // fresh `World::scratch` for 200 ticks.
        let seed = 0x1234_5678_9abc_def0;
        let mut fresh = world.scratch(cap, seed);
        reused.reset_from(&snap, cap, seed);

        for (h, s) in &standings {
            assert_eq!(
                reused.spawn_standing(s, Some(*h)),
                fresh.spawn_standing(s, Some(*h))
            );
        }
        assert_eq!(
            reused.state_hash(),
            fresh.state_hash(),
            "state hash mismatch immediately after spawn_standing"
        );

        let mut play_drill = Drill::new(77);
        for t in 0..200 {
            play_drill.commands_for(&fresh, &mut commands);
            fresh.tick(&commands);
            reused.tick(&commands);
            assert_eq!(
                reused.state_hash(),
                fresh.state_hash(),
                "state hash mismatch after {t} ticks (systems: reused={:?} fresh={:?})",
                reused.system_hashes(),
                fresh.system_hashes()
            );
        }

        // Also test resetting to a smaller capacity than currently allocated.
        let small_cap = (cap / 2).max(1);
        let mut fresh_small = world.scratch(small_cap, seed ^ 1);
        reused.reset_from(&snap, small_cap, seed ^ 1);
        for (h, s) in standings.iter().filter(|(h, _)| h.index < small_cap) {
            assert_eq!(
                reused.spawn_standing(s, Some(*h)),
                fresh_small.spawn_standing(s, Some(*h))
            );
        }
        for t in 0..50 {
            play_drill.commands_for(&fresh_small, &mut commands);
            fresh_small.tick(&commands);
            reused.tick(&commands);
            assert_eq!(
                reused.state_hash(),
                fresh_small.state_hash(),
                "shrunk-capacity state hash mismatch after {t} ticks"
            );
        }
    }
}
