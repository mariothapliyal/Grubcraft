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
use crate::regiments::{RegimentHandle, RegimentView, Regiments};
use crate::vision::Vision;
use crate::{Formation, PlayerId, UnitId, World, streams};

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
