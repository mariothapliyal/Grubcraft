//! The creep camps a Conquest map holds (docs/47-the-reach-lives.md,
//! stage 1): which Titan-spawn sleep at each camp site, what clearing it
//! pays, and the models creeps borrow until they have their own.
//!
//! The creeps' unit types come after the roster's in the world's unit table
//! (`data/creeps.ron`, in its order), so adding them moved no roster unit.

use gc_data::GameData;
use gc_fixed::{Fx, FxVec2};
use gc_map::{Kind, Map};
use gc_sim::UnitId;
use gc_sim::camps::{CampSetup, MAX_CAMP_REGIMENTS};

use crate::conquest::tile_centre;

/// The creep types, as named in `data/creeps.ron`.
pub const GUTWORMS: &str = "Gutworms";
pub const BILE_TOADS: &str = "Bile Toads";
pub const MARROW_GOLEMS: &str = "Marrow Golems";
pub const RIB_HARPIES: &str = "Rib Harpies";
pub const OLD_MOUTH: &str = "The Old Mouth";

/// The faction model each creep wears until it has one of its own.
pub const BORROWED: [(&str, &str); 5] = [
    (GUTWORMS, "Burrowers"),
    (BILE_TOADS, "Spitters"),
    (MARROW_GOLEMS, "Shellbacks"),
    (RIB_HARPIES, "Drone-Moths"),
    (OLD_MOUTH, "Colossus Maw"),
];

/// The model name a unit called `name` is drawn with: its own, or for a
/// creep without one the faction model it borrows.
pub fn model_name(name: &str) -> &str {
    BORROWED
        .iter()
        .find(|(creep, _)| *creep == name)
        .map_or(name, |&(_, borrowed)| borrowed)
}

/// Maps this many tiles a side or more (Large) have the Old Mouth.
const OLD_MOUTH_TILES: u32 = 640;

/// How far a small camp's post stands from the contested Marrow vein it
/// guards, in tiles, so its workers' ground stays clear of the creeps.
const VEIN_OFFSET: i32 = 6;

/// What one kind of camp holds and pays.
struct Kind_ {
    creeps: &'static [&'static str],
    grub: u16,
    marrow: u16,
    prize: u8,
    boss: bool,
}

/// A small camp: a vein's golems.
const VEIN_CAMP: Kind_ = Kind_ {
    creeps: &[MARROW_GOLEMS],
    grub: 60,
    marrow: 60,
    prize: 0,
    boss: false,
};
/// A medium camp: the old fort's harpies and worms.
const FORT_CAMP: Kind_ = Kind_ {
    creeps: &[RIB_HARPIES, GUTWORMS, GUTWORMS],
    grub: 150,
    marrow: 40,
    prize: 1,
    boss: false,
};
/// A large camp: the lair's golems and toads.
const LAIR_CAMP: Kind_ = Kind_ {
    creeps: &[MARROW_GOLEMS, BILE_TOADS, GUTWORMS, GUTWORMS],
    grub: 250,
    marrow: 100,
    prize: 2,
    boss: false,
};
/// The Old Mouth and its two golems.
const BOSS_CAMP: Kind_ = Kind_ {
    creeps: &[OLD_MOUTH, MARROW_GOLEMS, MARROW_GOLEMS],
    grub: 400,
    marrow: 200,
    prize: 3,
    boss: true,
};

/// The camp an old Conquest recipe's camp label names (its one creep kind
/// in strength), and a grown map's by its site.
fn kind_of(label: &str) -> Option<Kind_> {
    Some(match label {
        "The old fort" => FORT_CAMP,
        "The lair" => LAIR_CAMP,
        "Bile Toads" => Kind_ {
            creeps: &[BILE_TOADS, BILE_TOADS, GUTWORMS],
            ..FORT_CAMP
        },
        "Marrow Golems" => Kind_ {
            creeps: &[MARROW_GOLEMS, MARROW_GOLEMS],
            ..FORT_CAMP
        },
        // The company camp is a mercenary company's (stage 3), not
        // creeps'; any other label is a medium camp of worms.
        "The company camp" => return None,
        _ => Kind_ {
            creeps: &[GUTWORMS, GUTWORMS],
            ..FORT_CAMP
        },
    })
}

/// The world unit id of the creep called `name`: after every roster unit.
fn creep_id(data: &GameData, name: &str) -> Option<UnitId> {
    let k = data.creeps.iter().position(|c| c.name() == name)?;
    UnitId::try_from(data.conquest_units.len() + k).ok()
}

/// The creep camps on `map`, in its order: a camp at each creep camp site
/// (not the company camp), the Old Mouth's lair, and a small camp beside
/// each contested Marrow vein (one no start owns), on its side away from
/// the nearest start. Of camps too near each other the site's, Old Mouth's
/// or boss's is kept over a vein's, so the camps are not all in map order.
pub fn camps_of(data: &GameData, map: &Map) -> Vec<CampSetup> {
    let setup = |at: FxVec2, k: Kind_| {
        let mut creeps = [None; MAX_CAMP_REGIMENTS];
        for (slot, name) in creeps.iter_mut().zip(k.creeps) {
            *slot = creep_id(data, name);
        }
        CampSetup {
            at,
            creeps,
            grub: k.grub,
            marrow: k.marrow,
            prize: k.prize,
            boss: k.boss,
        }
    };
    let starts: Vec<(i32, i32)> = map.objects_of(Kind::Start).map(|o| o.at).collect();
    // A large map with no Old Mouth of its own wakes it in the lair
    // nearest its middle.
    let mid = map.tiles as i32 / 2;
    let boss_lair = (map.tiles >= OLD_MOUTH_TILES
        && map.objects_of(Kind::OldMouth).next().is_none())
    .then(|| {
        (map.objects.iter().enumerate())
            .filter(|(_, o)| o.kind == Kind::CreepCamp && o.label == "The lair")
            .min_by_key(|(_, o)| (o.at.0 - mid).pow(2) + (o.at.1 - mid).pow(2))
            .map(|(k, _)| k)
    })
    .flatten();
    // Each candidate with its rank: the Old Mouth and boss camps (0), then
    // sites' (1, richer prizes first, a golem site before a toad site of
    // the same prize: it stands over the start's second vein), then veins' (2).
    let mut camps: Vec<(u8, bool, CampSetup)> = Vec::new();
    for (n, o) in map.objects.iter().enumerate() {
        match o.kind {
            Kind::CreepCamp if boss_lair == Some(n) => {
                camps.push((0, false, setup(tile_centre(o.at), BOSS_CAMP)));
            }
            Kind::CreepCamp => {
                if let Some(k) = kind_of(&o.label) {
                    camps.push((1, o.label != MARROW_GOLEMS, setup(tile_centre(o.at), k)));
                }
            }
            Kind::OldMouth => camps.push((0, false, setup(tile_centre(o.at), BOSS_CAMP))),
            Kind::MarrowVein if o.owner.is_none() => {
                let (x, y) = o.at;
                let away = starts
                    .iter()
                    .min_by_key(|s| (s.0 - x).pow(2) + (s.1 - y).pow(2))
                    .map_or((0, 1), |s| ((x - s.0).signum(), (y - s.1).signum()));
                let post = (x + away.0 * VEIN_OFFSET, y + away.1 * VEIN_OFFSET);
                let t = map.tiles as i32 - 1;
                camps.push((
                    2,
                    false,
                    setup(
                        tile_centre((post.0.clamp(0, t), post.1.clamp(0, t))),
                        VEIN_CAMP,
                    ),
                ));
            }
            _ => {}
        }
    }
    // Camps too near each other would wake together: the first of them
    // (boss, then site by prize, then vein, else the map's order) guards that
    // ground alone. The sort is stable, so the result is deterministic.
    camps.sort_by_key(|(rank, not_golems, c)| (*rank, std::cmp::Reverse(c.prize), *not_golems));
    let mut kept: Vec<CampSetup> = Vec::with_capacity(camps.len());
    for (_, _, c) in camps {
        if kept
            .iter()
            .all(|k| (k.at - c.at).length_sq_raw() >= apart())
        {
            kept.push(c);
        }
    }
    kept
}

fn sq(tiles: i32) -> u64 {
    u64::from(Fx::from_int(tiles).raw().unsigned_abs()).pow(2)
}

/// Camps stand at least this far apart, in tiles: a leash and a little,
/// so waking one never wakes the next.
pub const CAMPS_APART: i32 = gc_sim::camps::LEASH_TILES + 8;

fn apart() -> u64 {
    sq(CAMPS_APART)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_creep_has_a_model_to_wear_and_a_unit_id() {
        let data = crate::data::load();
        for c in data.creeps {
            assert_ne!(
                model_name(c.name()),
                c.name(),
                "{} borrows no model",
                c.name()
            );
            assert!(creep_id(&data, c.name()).is_some());
        }
        for (_, borrowed) in BORROWED {
            assert!(
                data.conquest_units.iter().any(|u| u.name() == borrowed),
                "no {borrowed} to borrow"
            );
        }
    }

    #[test]
    fn grown_conquest_maps_have_camps_with_creeps() {
        let data = crate::data::load();
        let map = crate::conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, 384, 5);
        let camps = camps_of(&data, &map);
        assert!(camps.len() >= 2, "{} camps", camps.len());
        assert!(
            !camps.iter().any(|c| c.boss),
            "no Old Mouth on a 384-tile map"
        );
        let large = crate::conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, 640, 5);
        let boss = camps_of(&data, &large).iter().filter(|c| c.boss).count();
        assert_eq!(boss, 1, "a Large map has the Old Mouth");
        for (i, c) in camps.iter().enumerate() {
            assert!(c.creeps.iter().flatten().count() > 0);
            for d in &camps[i + 1..] {
                assert!((c.at - d.at).length_sq_raw() >= apart(), "camps too close");
            }
        }
    }

    #[test]
    fn each_starts_golem_site_camp_beats_a_vein_camp() {
        let data = crate::data::load();
        let map = crate::conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, 384, 5);
        let camps = camps_of(&data, &map);
        let golem = creep_id(&data, MARROW_GOLEMS).unwrap();
        let starts: Vec<_> = map.objects_of(Kind::Start).collect();
        assert!(!starts.is_empty());
        let sites: Vec<_> = (map.objects.iter())
            .filter(|o| o.kind == Kind::CreepCamp && o.label == "Marrow Golems")
            .collect();
        assert!(!sites.is_empty(), "no golem sites on the map");
        for o in sites {
            let at = tile_centre(o.at);
            assert!(
                camps.iter().any(|c| c.at == at
                    && c.creeps.iter().flatten().count() == 2
                    && c.creeps[0] == Some(golem)),
                "the golem site camp at {:?} was dropped",
                o.at
            );
        }
    }
}
