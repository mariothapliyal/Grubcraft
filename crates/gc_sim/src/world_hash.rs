//! The world's hash, whole and system by system (see [`crate::StateHasher`]).

use crate::{StateHasher, World};

/// The parts of the simulation's state, in the order [`World::state_hash`]
/// hashes them and [`World::system_hashes`] lists them.
pub const SYSTEMS: [&str; 15] = [
    "clock",
    "random streams",
    "unit stats",
    "regiments",
    "combat",
    "pathfinding",
    "vision",
    "deployment",
    "verdict",
    "champions",
    "generals",
    "structures",
    "economy",
    "production",
    "ground",
];

impl World {
    /// 64-bit hash of the complete simulation state, for desync detection.
    pub fn state_hash(&self) -> u64 {
        let mut h = StateHasher::new();
        for system in 0..SYSTEMS.len() {
            self.hash_system(system, &mut h);
        }
        h.finish()
    }

    /// Each part of [`World::state_hash`] hashed on its own, in the order
    /// of [`SYSTEMS`]: when two machines' worlds part, comparing these
    /// names the system that went first (review fix R12).
    pub fn system_hashes(&self) -> [u64; SYSTEMS.len()] {
        core::array::from_fn(|system| {
            let mut h = StateHasher::new();
            self.hash_system(system, &mut h);
            h.finish()
        })
    }

    /// Feed one of [`SYSTEMS`] into `h`. Matching on the name keeps each
    /// arm tied to its entry: a name with no arm fails every test that
    /// hashes a world.
    fn hash_system(&self, system: usize, h: &mut StateHasher) {
        match SYSTEMS[system] {
            "clock" => {
                h.u32(self.tick);
                self.sky.hash_into(h);
            }
            "random streams" => {
                for rng in [&self.rng, &self.combat_rng] {
                    let (state, inc) = rng.raw_state();
                    h.u64(state);
                    h.u64(inc);
                }
            }
            "unit stats" => {
                h.u32(self.units.len() as u32);
                for u in &self.units {
                    u.hash_into(h);
                }
                // A Field Battle's hero table (Conquest's is hashed with
                // its buildings); none where there are no heroes.
                for u in self.field_units() {
                    u.hash_into(h);
                }
            }
            "regiments" => {
                self.regiments.hash_into(h);
                self.stances.hash_into(h);
                self.brigades.hash_into(&self.regiments, h);
                self.prisoners.hash_into(h);
                self.camps.hash_into(h);
                self.hamlets.hash_into(h);
                self.sites.hash_into(h);
                self.companies.hash_into(h);
                self.titan.hash_into(h);
                self.shrines.hash_into(h);
                self.gut_fog.hash_into(h);
                // Only in a Siege, so other matches hash as they did.
                if let Some(siege) = &self.siege {
                    siege.hash_into(h);
                }
            }
            "combat" => self.combat.hash_into(h),
            "pathfinding" => self.nav.hash_into(h),
            "vision" => self.vision.hash_into(&self.regiments, h),
            "deployment" => self.deploy.hash_into(h),
            "verdict" => self.judge.hash_into(h),
            // Generals are not in Conquest; heroes only once someone has
            // one.
            "generals" => {
                if let Some(generals) = &self.generals {
                    generals.hash_into(h);
                }
                if !self.heroes.is_empty() {
                    self.heroes.hash_into(h);
                }
                self.steering.hash_into(h);
            }
            // Only in matches that allow champions, so other worlds hash as
            // they did before champions existed.
            "champions" => {
                if let Some(champions) = &self.champions {
                    champions.hash_into(h);
                }
            }
            // Only in Conquest, so Field Battles hash as before buildings.
            "structures" => {
                if let Some(conquest) = &self.conquest {
                    conquest.hash_structures(&self.regiments, h);
                }
            }
            "economy" => {
                if let Some(economy) = self.economy() {
                    economy.hash_into(&self.regiments, h);
                }
            }
            "production" => {
                if let Some(c) = &self.conquest {
                    c.production.hash_into(&c.structures, h);
                }
            }
            // Ground changed mid-match: soaked by rain, and land being
            // cleared (only in Conquest).
            "ground" => {
                // Ground the rain has soaked (none in a dry match, which
                // hashes as before).
                if self.terrain.soaked() > 0 {
                    h.u32(self.terrain.soaked());
                }
                // Rubble lying where buildings fell (none until one does).
                for &(i, left) in self.terrain.rubble() {
                    h.u32(i);
                    h.u16(left);
                }
                // Changed only by clearing (in Conquest) and fire (once one
                // has been lit), so other matches hash as before.
                if self.conquest.is_some() || self.fires.ever() {
                    h.u64(self.terrain.changes());
                }
                if let Some(c) = &self.conquest {
                    c.clearing.hash_into(&self.regiments, h);
                }
                if self.fires.ever() {
                    self.fires.hash_into(h);
                }
                // Only while the rivers are up, so a dry match hashes as
                // before.
                let (rise, low) = (self.terrain.rise(), self.terrain.low());
                if rise > 0 || self.flood.seasonal(low) {
                    self.flood.hash_into(rise, low, h);
                }
                // Only while the rivers hold anything.
                self.flood.rivers().hash_into(h);
                self.flood.ice().hash_into(h);
            }
            other => unreachable!("no hash for system {other}"),
        }
    }
}
