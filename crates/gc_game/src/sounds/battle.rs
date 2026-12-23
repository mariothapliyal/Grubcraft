//! The battle's beds: what is moving and fighting near the camera, counted
//! for each layer of [`gc_audio::scape`].

use super::{BedMix, Voice};
use gc_audio::SoundId;
use gc_audio::scape::{self, Layers, REGIMENT_MEN, Tally};

/// How far (as a multiple of the hearing range) the roar of a fight
/// carries: further than any one blow.
pub(super) const ROAR_REACH: f32 = 1.6;
/// Even a roar from right beside the camera is a little dulled; a far one is
/// dull up to this.
const ROAR_DULL_MIN: f32 = 0.15;
/// A regiment faster than this (tiles a second) is all at the gallop; one
/// [`GALLOP_SPAN`] slower all at the trot.
const GALLOP_SPEED: f32 = 7.0;
const GALLOP_SPAN: f32 = 3.0;
/// Riders' speed that counts each of them once: faster ones count for more.
const RIDER_SPEED: f32 = 5.0;

/// Regiments of one kind near the camera, for one layer of the battle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Group {
    /// Regiment equivalents, less for those further off.
    count: f32,
    /// The same, weighted by how far to the right each is (-1 to 1).
    side: f32,
    /// The same, weighted by how far off each is (0 to 1).
    far: f32,
}

impl Group {
    /// `regiments` of men `distance` tiles off, `side` tiles to the right of
    /// the listener (negative: left), heard out to `radius`.
    fn add(&mut self, regiments: f32, distance: f32, side: f32, radius: f32) {
        let w = regiments * scape::weight(distance, radius);
        self.count += w;
        self.side += w * (side / (radius * 0.5)).clamp(-1.0, 1.0);
        self.far += w * (distance / radius).min(1.0);
    }

    /// `level` of this group's sound: towards the side it is on, dull when
    /// far.
    fn at(&self, level: f32) -> BedMix {
        if self.count <= 0.0 {
            return BedMix::default();
        }
        BedMix {
            level,
            pan: self.side / self.count,
            dull: ROAR_DULL_MIN + (1.0 - ROAR_DULL_MIN) * self.far / self.count,
        }
    }
}

/// What is moving and fighting near the camera, this tick.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Battle {
    engaged: Group,
    routing: Group,
    marching: [Group; 4],
    trot: Group,
    gallop: Group,
    charge: Group,
}

/// What one regiment is doing, as the battle's layers hear it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Doing {
    pub models: u16,
    pub engaged: bool,
    pub routing: bool,
    pub marching: bool,
    /// It hit home at a charge in the last few seconds.
    pub charging: bool,
}

impl Battle {
    /// Count a regiment `distance` tiles off and `side` to the right. Feet
    /// and hooves are heard out to `hearing`, the fighting further.
    pub fn add(&mut self, r: Doing, v: Option<Voice>, distance: f32, side: f32, hearing: f32) {
        let men = f32::from(r.models) / REGIMENT_MEN;
        let roar = hearing * ROAR_REACH;
        if r.engaged {
            self.engaged.add(men, distance, side, roar);
        }
        if r.routing {
            self.routing.add(men, distance, side, roar);
        }
        let Some(v) = v else {
            return;
        };
        if r.charging {
            self.charge.add(men * v.mass, distance, side, roar);
        }
        if !r.marching || r.engaged {
            return;
        }
        if v.mounted {
            let riders = men * (v.speed / RIDER_SPEED);
            let gallop = if r.charging || r.routing {
                1.0
            } else {
                (1.0 - (GALLOP_SPEED - v.speed) / GALLOP_SPAN).clamp(0.0, 1.0)
            };
            self.gallop.add(riders * gallop, distance, side, hearing);
            self.trot
                .add(riders * (1.0 - gallop), distance, side, hearing);
        } else {
            self.marching[v.faction.index() % 4].add(men, distance, side, hearing);
        }
    }

    /// Regiments' worth of men fighting near the camera.
    pub fn fighting(&self) -> f32 {
        self.engaged.count
    }

    fn tally(&self, crash: f32) -> Tally {
        Tally {
            engaged: self.engaged.count,
            routing: self.routing.count,
            marching: self.marching.map(|g| g.count),
            trot: self.trot.count,
            gallop: self.gallop.count,
            charge: self.charge.count,
            crash,
        }
    }

    /// Each battle bed's level, place and muffling; feet and hooves are
    /// hushed by the zoom (`hush`), the fighting is already weighted by it.
    pub fn beds(&self, crash: f32, hush: f32) -> [(SoundId, BedMix); 11] {
        let layers = Layers::of(&self.tally(crash));
        layers.beds().map(|(id, level)| {
            let mix = match id {
                SoundId::BedMarchEmber => self.marching[0].at(level * hush),
                SoundId::BedMarchBrood => self.marching[1].at(level * hush),
                SoundId::BedMarchChoir => self.marching[2].at(level * hush),
                SoundId::BedMarchConcord => self.marching[3].at(level * hush),
                SoundId::BedHoofTrot => self.trot.at(level * hush),
                SoundId::BedHoofGallop => self.gallop.at(level * hush),
                // Too low to have a side, or to be muffled.
                SoundId::BedRumble => BedMix {
                    level,
                    ..BedMix::default()
                },
                SoundId::BedCrowd if self.engaged.count <= 0.0 => self.routing.at(level),
                _ => self.engaged.at(level),
            };
            (id, mix)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn foot(faction: gc_ai::Faction) -> Voice {
        Voice {
            faction,
            charges: true,
            mounted: false,
            speed: 3.0,
            mass: 1.5,
        }
    }

    const FIGHTING: Doing = Doing {
        models: 20,
        engaged: true,
        routing: false,
        marching: false,
        charging: false,
    };

    fn level(beds: &[(SoundId, BedMix)], id: SoundId) -> BedMix {
        beds.iter().find(|b| b.0 == id).expect("a battle bed").1
    }

    #[test]
    fn a_distant_fight_is_a_dull_quiet_roar_and_a_near_one_is_loud() {
        let roar = |distance: f32| {
            let mut battle = Battle::default();
            let v = Some(foot(gc_ai::Faction::EmberClans));
            battle.add(FIGHTING, v, distance, distance, 60.0);
            level(&battle.beds(0.0, 1.0), SoundId::BedBattle)
        };
        let (near, far) = (roar(5.0), roar(90.0));
        assert!(near.level > 3.0 * far.level, "{near:?} against {far:?}");
        assert!(far.dull > 0.8 && near.dull < 0.3, "{near:?} {far:?}");
        assert!(far.pan > 0.0, "the fight is to the right");
    }

    #[test]
    fn the_battle_still_grows_from_ten_regiments_to_forty() {
        let roar = |n: usize| {
            let mut battle = Battle::default();
            for _ in 0..n {
                battle.add(FIGHTING, None, 20.0, 0.0, 100.0);
            }
            level(&battle.beds(0.0, 1.0), SoundId::BedBattle).level
        };
        assert!(roar(1) > 0.1, "one regiment close up is clearly heard");
        assert!(roar(10) < roar(20) && roar(20) < roar(40));
    }

    #[test]
    fn walkers_march_in_their_factions_sound_and_riders_on_hooves() {
        let walking = Doing {
            engaged: false,
            marching: true,
            ..FIGHTING
        };
        let mut battle = Battle::default();
        battle.add(walking, Some(foot(gc_ai::Faction::Choir)), 10.0, 0.0, 100.0);
        let beds = battle.beds(0.0, 1.0);
        assert!(level(&beds, SoundId::BedMarchChoir).level > 0.1);
        for quiet in [
            SoundId::BedMarchEmber,
            SoundId::BedMarchBrood,
            SoundId::BedMarchConcord,
            SoundId::BedHoofTrot,
            SoundId::BedHoofGallop,
            SoundId::BedBattle,
            SoundId::BedRumble,
        ] {
            assert_eq!(level(&beds, quiet).level, 0.0, "{quiet:?}");
        }
        let rider = |speed| {
            let mut battle = Battle::default();
            let v = Voice {
                mounted: true,
                speed,
                ..foot(gc_ai::Faction::EmberClans)
            };
            battle.add(walking, Some(v), 10.0, 0.0, 100.0);
            let beds = battle.beds(0.0, 1.0);
            assert_eq!(level(&beds, SoundId::BedMarchEmber).level, 0.0);
            (
                level(&beds, SoundId::BedHoofTrot).level,
                level(&beds, SoundId::BedHoofGallop).level,
            )
        };
        let (slow, fast) = (rider(4.0), rider(7.0));
        assert!(slow.0 > 0.0 && slow.1 == 0.0);
        assert!(fast.1 > slow.0 && fast.0 == 0.0);
        // Nobody walking: silent feet.
        let mut standing = Battle::default();
        let still = Doing {
            marching: false,
            ..walking
        };
        standing.add(still, Some(foot(gc_ai::Faction::Choir)), 10.0, 0.0, 100.0);
        assert!(standing.beds(0.0, 1.0).iter().all(|b| b.1.level == 0.0));
    }
}
