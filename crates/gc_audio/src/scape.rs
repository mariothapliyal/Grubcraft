//! How loud the layers of a battle are: the game counts what is near the
//! camera and this turns the counts into bed levels.
//!
//! Counts are in regiment equivalents: [`REGIMENT_MEN`] men right by the
//! camera count as one, and men further off as less ([`weight`]).

/// Men that count as one regiment.
pub const REGIMENT_MEN: f32 = 20.0;
/// Regiments engaged at which the battle is as loud as it gets.
pub const FULL_REGIMENTS: f32 = 40.0;
/// Decibels kept for the last two doublings, up to [`FULL_REGIMENTS`].
pub const TOP_DB: f32 = 8.0;
/// How steeply a man counts for less with distance: this many times his
/// nearness (1 at the camera, 0 at the edge of hearing), at most 1. So men in
/// the nearest third of the hearing radius count in full.
const NEAR_FULL: f32 = 1.5;

/// One regiment's loudness, in dB below the most: of the fighting, the music's
/// battle layer, the crowd's voices, and feet and hooves.
pub const ROAR_FLOOR_DB: f32 = -11.0;
pub const MUSIC_FLOOR_DB: f32 = -12.0;
const CROWD_FLOOR_DB: f32 = -24.0;
const FEET_FLOOR_DB: f32 = -13.0;

/// The most of each layer's bed.
const ROAR_LEVEL: f32 = 0.9;
/// The clashing over the roar: a small fight's stands out more, so a lone
/// skirmish is heard over the wind and the music.
const CLASH_SMALL_LEVEL: f32 = 1.2;
const CLASH_LARGE_LEVEL: f32 = 0.85;
/// The crowd's voices.
const CROWD_LEVEL: f32 = 0.7;
/// One faction's marching feet.
const MARCH_LEVEL: f32 = 0.8;
/// Riders' hooves.
const HOOF_LEVEL: f32 = 0.85;
/// The rumble of the greatest battle.
const RUMBLE_LEVEL: f32 = 0.9;

/// Regiments engaged from which the clashing turns from a small fight's to a
/// large one's, and by which it is all a large one's.
const FIGHT_SMALL: f32 = 2.0;
const FIGHT_LARGE: f32 = 12.0;
/// A routing regiment adds this many to the crowd's voices.
const ROUT_VOICES: f32 = 2.0;
/// Regiments engaged below which there is no rumble without a charge.
const RUMBLE_FROM: f32 = 6.0;
/// Regiments' weight of charging mass that rumbles in full.
const CHARGE_FULL: f32 = 4.0;
/// The most the battle's layers add up to (the root of the sum of their
/// squares), so that with all of them up the mix keeps its headroom.
const BUDGET: f32 = 1.75;

/// How much a man `distance` tiles off counts, heard out to `radius`.
pub fn weight(distance: f32, radius: f32) -> f32 {
    ((1.0 - distance / radius) * NEAR_FULL).clamp(0.0, 1.0)
}

/// The level (0 to 1, of amplitude) of a layer for `regiments` of it:
/// `floor_db` for one, rising by the same step for each doubling up to
/// [`TOP_DB`] below full at a quarter of [`FULL_REGIMENTS`], and those last
/// decibels over the last two doublings. Fewer than one fade to nothing.
pub fn loudness(regiments: f32, floor_db: f32) -> f32 {
    let knee = FULL_REGIMENTS / 4.0;
    let amplitude = |db: f32| 10f32.powf(db / 20.0);
    if regiments < 1.0 {
        amplitude(floor_db) * regiments.max(0.0)
    } else if regiments < knee {
        amplitude(floor_db + (-TOP_DB - floor_db) * regiments.log2() / knee.log2())
    } else {
        amplitude(-TOP_DB * (1.0 - (regiments / knee).log2() / 2.0).max(0.0))
    }
}

/// What is happening near the camera, in regiment equivalents.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    /// Fighting.
    pub engaged: f32,
    /// Running from a fight.
    pub routing: f32,
    /// Walking, by faction (Ember Clans, Brood, Shard Choir, Carrion
    /// Concord).
    pub marching: [f32; 4],
    /// Riders moving at a trot and at a gallop, counted by their speed.
    pub trot: f32,
    pub gallop: f32,
    /// Mass charging.
    pub charge: f32,
    /// A crash just heard (0 to 1), dying away.
    pub crash: f32,
}

/// The level of each battle bed, 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layers {
    pub roar: f32,
    pub clash_small: f32,
    pub clash_large: f32,
    pub crowd: f32,
    pub march: [f32; 4],
    pub trot: f32,
    pub gallop: f32,
    pub rumble: f32,
}

impl Layers {
    /// The layers of `t`.
    pub fn of(t: &Tally) -> Layers {
        let roar = loudness(t.engaged, ROAR_FLOOR_DB);
        let big = ((t.engaged.max(1.0) / FIGHT_SMALL).log2() / (FIGHT_LARGE / FIGHT_SMALL).log2())
            .clamp(0.0, 1.0);
        let riders = t.trot + t.gallop;
        // The riders are one sound, shared between their two gaits.
        let hooves = loudness(riders, FEET_FLOOR_DB) * HOOF_LEVEL / riders.max(1e-6);
        let mass = ((t.engaged.max(1.0) / RUMBLE_FROM).log2()
            / (FULL_REGIMENTS / RUMBLE_FROM).log2())
        .clamp(0.0, 1.0);
        let charge = (t.charge / CHARGE_FULL).min(1.0);
        let mut l = Layers {
            roar: roar * ROAR_LEVEL,
            clash_small: roar * CLASH_SMALL_LEVEL * (1.0 - big),
            clash_large: roar * CLASH_LARGE_LEVEL * big,
            crowd: loudness(t.engaged + ROUT_VOICES * t.routing, CROWD_FLOOR_DB) * CROWD_LEVEL,
            march: t.marching.map(|m| loudness(m, FEET_FLOOR_DB) * MARCH_LEVEL),
            trot: t.trot * hooves,
            gallop: t.gallop * hooves,
            rumble: mass.max(charge).max(t.crash.min(1.0)) * RUMBLE_LEVEL,
        };
        let power: f32 = l.all().iter().map(|v| v * v).sum();
        if power > BUDGET * BUDGET {
            let by = BUDGET / power.sqrt();
            l.scale(by);
        }
        l
    }

    fn all(&self) -> [f32; 11] {
        let [a, b, c, d] = self.march;
        [
            self.roar,
            self.clash_small,
            self.clash_large,
            self.crowd,
            a,
            b,
            c,
            d,
            self.trot,
            self.gallop,
            self.rumble,
        ]
    }

    fn scale(&mut self, by: f32) {
        for v in [
            &mut self.roar,
            &mut self.clash_small,
            &mut self.clash_large,
            &mut self.crowd,
            &mut self.trot,
            &mut self.gallop,
            &mut self.rumble,
        ]
        .into_iter()
        .chain(&mut self.march)
        {
            *v *= by;
        }
    }

    /// Each layer with the bed that plays it.
    pub fn beds(&self) -> [(crate::SoundId, f32); 11] {
        use crate::SoundId as S;
        let ids = [
            S::BedBattle,
            S::BedClashSmall,
            S::BedClashLarge,
            S::BedCrowd,
            S::BedMarchEmber,
            S::BedMarchBrood,
            S::BedMarchChoir,
            S::BedMarchConcord,
            S::BedHoofTrot,
            S::BedHoofGallop,
            S::BedRumble,
        ];
        let levels = self.all();
        std::array::from_fn(|i| (ids[i], levels[i]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(a: f32) -> f32 {
        20.0 * a.log10()
    }

    fn fighting(engaged: f32) -> Layers {
        Layers::of(&Tally {
            engaged,
            ..Tally::default()
        })
    }

    #[test]
    fn the_curve_keeps_its_top_for_the_last_two_doublings() {
        let at = |n| db(loudness(n, ROAR_FLOOR_DB));
        assert!((at(1.0) - ROAR_FLOOR_DB).abs() < 0.01);
        assert!((at(10.0) + TOP_DB).abs() < 0.01);
        assert!((at(20.0) + TOP_DB / 2.0).abs() < 0.01);
        assert!(at(40.0).abs() < 0.01 && at(80.0).abs() < 0.01);
        assert_eq!(loudness(0.0, ROAR_FLOOR_DB), 0.0);
        let mut last = 0.0;
        for n in 1..=400 {
            let v = loudness(n as f32 * 0.1, ROAR_FLOOR_DB);
            assert!(v > last, "it rises all the way: {n}");
            last = v;
        }
    }

    #[test]
    fn beds_still_rise_between_ten_and_forty_regiments() {
        let (ten, twenty, forty) = (fighting(10.0), fighting(20.0), fighting(40.0));
        let power = |l: &Layers| l.all().iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!(db(power(&twenty) / power(&ten)) > 2.0);
        assert!(db(power(&forty) / power(&twenty)) > 1.5);
        assert!(forty.roar > twenty.roar && twenty.roar > ten.roar);
        assert!(forty.clash_large > ten.clash_large);
    }

    #[test]
    fn nobody_walking_means_no_marching_and_no_hooves() {
        let l = fighting(20.0);
        assert_eq!((l.march, l.trot, l.gallop), ([0.0; 4], 0.0, 0.0));
        let marching = Layers::of(&Tally {
            marching: [0.0, 3.0, 0.0, 0.0],
            gallop: 2.0,
            ..Tally::default()
        });
        assert!(marching.march[1] > 0.1 && marching.march[0] == 0.0);
        assert!(marching.gallop > 0.1 && marching.trot == 0.0);
    }

    #[test]
    fn the_rumble_needs_a_big_battle_or_a_charge() {
        assert_eq!(fighting(1.0).rumble, 0.0);
        assert_eq!(fighting(5.0).rumble, 0.0);
        assert!(fighting(20.0).rumble > 0.3);
        assert!(fighting(40.0).rumble > fighting(20.0).rumble);
        let charge = Layers::of(&Tally {
            charge: 2.0,
            ..Tally::default()
        });
        assert!(charge.rumble > 0.3);
    }

    #[test]
    fn everything_at_once_stays_within_the_budget() {
        let l = Layers::of(&Tally {
            engaged: 40.0,
            routing: 40.0,
            marching: [40.0; 4],
            trot: 20.0,
            gallop: 20.0,
            charge: 40.0,
            crash: 1.0,
        });
        let power: f32 = l.all().iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!(power <= BUDGET + 1e-4);
    }

    #[test]
    fn a_man_counts_in_full_near_by_and_not_at_all_out_of_earshot() {
        assert_eq!(weight(0.0, 100.0), 1.0);
        assert_eq!(weight(20.0, 100.0), 1.0);
        assert!(weight(80.0, 100.0) < 0.4);
        assert_eq!(weight(100.0, 100.0), 0.0);
    }
}
