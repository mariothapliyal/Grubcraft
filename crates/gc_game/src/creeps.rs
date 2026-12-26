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
use gc_sim::camps::{CampSetup, MAX_CAMP_REGIMENTS, MAX_CAMPS};
use gc_sim::companies::{CompanyKind, CompanySetup, MAX_COMPANIES, MAX_ROSTER};
use gc_sim::hamlets::{HamletKind, HamletSetup};
use gc_sim::sites::{MAX_SITES, SiteKind, SiteSetup};

use crate::conquest::tile_centre;

/// The creep types, as named in `data/creeps.ron`.
pub const GUTWORMS: &str = "Gutworms";
pub const BILE_TOADS: &str = "Bile Toads";
pub const MARROW_GOLEMS: &str = "Marrow Golems";
pub const RIB_HARPIES: &str = "Rib Harpies";
pub const OLD_MOUTH: &str = "The Old Mouth";
/// The hamlets' garrisons, Village, Town and Bazaar (also in
/// `data/creeps.ron`).
pub const GARRISONS: [&str; 3] = ["Village Guard", "Town Watch", "Bazaar Guard"];
/// The hamlets' mercenaries, in the order of `gc_sim::hamlets::Hire`: the
/// first is the Concord roster's, the rest are in `data/creeps.ron`.
pub const HIRES: [&str; gc_sim::hamlets::HIRE_KINDS] = [
    "Grubfolk Militia",
    "Grubfolk Slingers",
    "Grubfolk Reeve",
    "Titan-spawn Tamers",
];

/// The faction model each creep wears until it has one of its own.
pub const BORROWED: [(&str, &str); 14] = [
    (GUTWORMS, "Burrowers"),
    (BILE_TOADS, "Spitters"),
    (MARROW_GOLEMS, "Shellbacks"),
    (RIB_HARPIES, "Drone-Moths"),
    (OLD_MOUTH, "Colossus Maw"),
    (GARRISONS[0], "Grubfolk Militia"),
    (GARRISONS[1], "Grubfolk Militia"),
    (GARRISONS[2], "Grubfolk Militia"),
    (HIRES[1], "Crossbow Auditors"),
    (HIRES[2], "The Magnate"),
    (HIRES[3], "Shellbacks"),
    (CARAVAN, "Caravan"),
    (RONIN[0], "Katana Samurai"),
    (RONIN[1], "Yumi Ashigaru"),
];

/// The models made for the creeps, which they wear when the pack has them
/// (the rest go by their own unit's name).
const OWN: [(&str, &str); 6] = [
    (GUTWORMS, "Gutworm"),
    (BILE_TOADS, "Bile Toad"),
    (MARROW_GOLEMS, "Marrow Golem"),
    (HIRES[3], "Marrow Golem"),
    (RIB_HARPIES, "Rib Harpy"),
    (OLD_MOUTH, "Old Mouth"),
];

/// A ronin company's swords and bows (in `data/creeps.ron`).
pub const RONIN: [&str; 2] = ["Ronin Blades", "Ronin Bows"];

/// Every company's captain: the Grubfolk Reeve.
const COMPANY_CAPTAIN: &str = HIRES[2];
/// Each kind of mercenary company's roster under its captain, in the order
/// of [`CompanyKind`]: units by name, a faction's or a creep.
const COMPANY_ROSTERS: [[&str; MAX_ROSTER]; 3] = [
    [HIRES[0], HIRES[0], HIRES[1], HIRES[1]],
    [MARROW_GOLEMS, BILE_TOADS, BILE_TOADS, ""],
    [RONIN[0], RONIN[0], RONIN[1], ""],
];

/// A lost caravan at a frontier site (also in `data/creeps.ron`).
pub const CARAVAN: &str = "Grubfolk Caravan";

/// The model a unit called `name` is drawn with, by `find`: the creep's own
/// if the pack has it, else [`model_name`]'s.
fn model_for<M>(name: &str, find: impl Fn(&str) -> Option<M>) -> Option<M> {
    let own = OWN.iter().find(|(unit, _)| *unit == name);
    find(own.map_or(name, |&(_, own)| own)).or_else(|| find(model_name(name)))
}

/// The model name a unit called `name` is drawn with in a pack that has none
/// of the creeps' own (and in its portrait): its own, or for a creep the
/// faction model it borrows. [`model_of`] is what the field shows.
pub fn model_name(name: &str) -> &str {
    BORROWED
        .iter()
        .find(|(unit, _)| *unit == name)
        .map_or(name, |&(_, borrowed)| borrowed)
}

/// The model of `models` a unit called `name` is drawn with ([`model_for`]).
pub fn model_of(models: &gc_assets::model::Models<'_>, name: &str) -> Option<usize> {
    model_for(name, |n| models.by_name(n))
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
pub(crate) fn creep_id(data: &GameData, name: &str) -> Option<UnitId> {
    let k = data.creeps.iter().position(|c| c.name() == name)?;
    UnitId::try_from(data.conquest_units.len() + k).ok()
}

/// The unit each kind of mercenary is: a roster unit or a creep.
pub fn hires_of(data: &GameData) -> [Option<UnitId>; gc_sim::hamlets::HIRE_KINDS] {
    HIRES.map(|name| unit_id(data, name))
}

/// How many mercenary companies `map` has.
pub fn companies_on(map: &Map) -> usize {
    match map.tiles {
        t if t >= OLD_MOUTH_TILES => 3,
        t if t >= COMPANY_TILES => 2,
        _ => 0,
    }
    .min(MAX_COMPANIES)
}

/// The mercenary companies on `map` (docs/47 stage 3): none on a Small
/// map, two on a Medium and three on a Large. The first camps at the map's
/// company camp, the rest beside its hamlets (towns first, then bazaars,
/// then villages), each clear of the starts and of the camps. Their kinds
/// (one of each, shuffled) and honour (20 to 80) come from the match
/// `seed`.
pub fn companies_of(
    data: &GameData,
    map: &Map,
    seed: u64,
    camps: &[CampSetup],
) -> Vec<CompanySetup> {
    let n = companies_on(map);
    let id = |name: &str| unit_id(data, name);
    let Some(captain) = id(COMPANY_CAPTAIN) else {
        return Vec::new();
    };
    let mut rng = gc_fixed::Pcg32::new(seed, 0xC0A7);
    let mut kinds = CompanyKind::ALL;
    for k in (1..kinds.len()).rev() {
        kinds.swap(k, rng.below(k as u32 + 1) as usize);
    }
    let starts: Vec<(i32, i32)> = map.objects_of(Kind::Start).map(|o| o.at).collect();
    let standable = std::cell::OnceCell::new();
    let rank = |o: &gc_map::Placed| match o.kind {
        // The rank, and how far east of it the company camps.
        Kind::CreepCamp if o.label == "The company camp" => Some((0, 0)),
        Kind::Town => Some((1, COMPANY_GAP)),
        Kind::Bazaar => Some((2, COMPANY_GAP)),
        Kind::Village => Some((3, COMPANY_GAP)),
        _ => None,
    };
    let mut places: Vec<(u8, usize, (i32, i32))> = (map.objects.iter().enumerate())
        .filter_map(|(k, o)| rank(o).map(|(r, gap)| (r, k, (o.at.0 + gap, o.at.1))))
        .collect();
    places.sort_unstable();
    let t = map.tiles as i32 - 1;
    let mut companies: Vec<CompanySetup> = Vec::new();
    for (_, _, (x, y)) in places {
        if companies.len() == n {
            break;
        }
        let Some(post) = clear_of_starts(map, &starts, &standable, (x.clamp(0, t), y.clamp(0, t)))
        else {
            continue;
        };
        let home = tile_centre(post);
        let crowded = (camps.iter().map(|c| c.at))
            .chain(companies.iter().map(|c| c.home))
            .any(|p| (p - home).length_sq_raw() < sq(SITE_CAMPS_APART));
        if crowded {
            continue;
        }
        let kind = kinds[companies.len() % kinds.len()];
        let names = COMPANY_ROSTERS[kind as usize];
        let mut roster = [None; MAX_ROSTER];
        for (slot, name) in roster.iter_mut().zip(names) {
            *slot = (!name.is_empty()).then(|| id(name)).flatten();
        }
        companies.push(CompanySetup {
            kind,
            home,
            captain,
            roster,
            honour: 20 + rng.below(61) as u8,
        });
    }
    companies
}

/// Maps this many tiles a side or more (Medium) have mercenary companies.
const COMPANY_TILES: u32 = 384;
/// How far beside a hamlet's green a company camps, in tiles: as far as
/// it camps when it wanders, clear of the hamlet's fights.
const COMPANY_GAP: i32 = gc_sim::companies::CAMP_TILES;

/// The world unit id of the unit called `name`: a roster unit's, else a
/// creep's.
fn unit_id(data: &GameData, name: &str) -> Option<UnitId> {
    (data.conquest_units.iter().position(|u| u.name() == name))
        .and_then(|k| UnitId::try_from(k).ok())
        .or_else(|| creep_id(data, name))
}

/// The hamlets on `map`, in the order of [`crate::conquest::posts_of`]
/// (hamlet `k` trades at post `k`), each with its kind's garrison.
pub fn hamlets_of(data: &GameData, map: &Map) -> Vec<HamletSetup> {
    map.objects
        .iter()
        .filter_map(|o| {
            let kind = match o.kind {
                Kind::Village => HamletKind::Village,
                Kind::Town => HamletKind::Town,
                Kind::Bazaar => HamletKind::Bazaar,
                _ => return None,
            };
            Some(HamletSetup {
                at: tile_centre(o.at),
                kind,
                garrison: creep_id(data, GARRISONS[kind as usize]),
            })
        })
        .collect()
}

/// The frontier sites on `map` (docs/47 stage 3): what the match `seed`
/// puts in each of its frontier slots, in map order, a kind of each in
/// turn (shuffled) so a map of four slots has one of every kind. The
/// hermit's hollow is only there with Titan Events (`hermit`): it takes a
/// drawn place in the turn, so a map of four slots then lacks one other
/// kind. A guarded kind with no room for its camp gives way to the next
/// unguarded one. A lost caravan's attackers and a relic barrow's guard are camps
/// added to `camps` (none past [`MAX_CAMPS`]).
pub fn sites_of(
    data: &GameData,
    map: &Map,
    seed: u64,
    hermit: bool,
    camps: &mut Vec<CampSetup>,
) -> Vec<SiteSetup> {
    let mut kinds: Vec<SiteKind> = (SiteKind::ALL.into_iter())
        .filter(|&k| k != SiteKind::Hermit)
        .collect();
    let mut rng = gc_fixed::Pcg32::new(seed, 0x5173);
    for k in (1..kinds.len()).rev() {
        kinds.swap(k, rng.below(k as u32 + 1) as usize);
    }
    if hermit {
        let at = rng.below(kinds.len() as u32 + 1) as usize;
        kinds.insert(at, SiteKind::Hermit);
    }
    let caravan = creep_id(data, CARAVAN);
    let starts: Vec<(i32, i32)> = map.objects_of(Kind::Start).map(|o| o.at).collect();
    let standable = std::cell::OnceCell::new();
    let t = map.tiles as i32 - 1;
    let slots = map.objects_of(Kind::FrontierSlot).take(MAX_SITES);
    let mut sites = Vec::new();
    for (n, o) in slots.enumerate() {
        let at = tile_centre(o.at);
        let mut kind = kinds[n % kinds.len()];
        // The caravan's attackers stand off one of its sides; the barrow's
        // guard on it. Each post must be clear of the starts, as every
        // camp's is (see `camps_of`), and [`SITE_CAMPS_APART`] from the
        // other camps; where there is no such post, or no room left for
        // its camp, the slot has the next kind with no guard instead.
        let (guard, offsets): (_, &[(i32, i32)]) = match kind {
            SiteKind::Caravan => (
                CARAVAN_CAMP,
                &[
                    (CARAVAN_GAP, 0),
                    (-CARAVAN_GAP, 0),
                    (0, CARAVAN_GAP),
                    (0, -CARAVAN_GAP),
                ],
            ),
            SiteKind::Barrow => (BARROW_CAMP, &[(0, 0)]),
            _ => (CARAVAN_CAMP, &[]),
        };
        let post = (offsets.iter())
            .map(|&(dx, dy)| ((o.at.0 + dx).clamp(0, t), (o.at.1 + dy).clamp(0, t)))
            .filter_map(|p| clear_of_starts(map, &starts, &standable, p))
            .map(tile_centre)
            .find(|&p| {
                camps
                    .iter()
                    .all(|c| (c.at - p).length_sq_raw() >= sq(SITE_CAMPS_APART))
            });
        let camp = match post {
            _ if offsets.is_empty() => None,
            Some(post) if camps.len() < MAX_CAMPS => {
                camps.push(camp_setup(data, post, guard));
                Some((camps.len() - 1) as u16)
            }
            _ => {
                let mut turn = (1..kinds.len()).map(|k| kinds[(n + k) % kinds.len()]);
                // (One hermit is enough.)
                let fits = |&k: &SiteKind| !guarded(k) && k != SiteKind::Hermit;
                let Some(unguarded) = turn.find(fits) else {
                    continue;
                };
                kind = unguarded;
                None
            }
        };
        sites.push(SiteSetup {
            at,
            kind,
            camp,
            caravan: caravan.filter(|_| kind == SiteKind::Caravan),
        });
    }
    sites
}

/// Whether a site of this kind has a camp by it.
fn guarded(kind: SiteKind) -> bool {
    matches!(kind, SiteKind::Caravan | SiteKind::Barrow)
}

/// A site's camp stands at least this far from any other camp, in tiles:
/// clear of its creeps' homes, if not of their leash (a frontier slot may
/// lie by a vein's camp, and the site still stands).
const SITE_CAMPS_APART: i32 = 12;
/// How far a lost caravan's attackers stand from it, in tiles.
const CARAVAN_GAP: i32 = 5;
/// A lost caravan's attackers: they pay nothing themselves (the caravan
/// pays its rescuer).
const CARAVAN_CAMP: Kind_ = Kind_ {
    creeps: &[GUTWORMS, GUTWORMS],
    grub: 0,
    marrow: 0,
    prize: 0,
    boss: false,
};
/// A relic barrow's guard: a lair's strength, its prize always tier 3.
const BARROW_CAMP: Kind_ = Kind_ {
    grub: 100,
    marrow: 60,
    prize: 3,
    ..LAIR_CAMP
};

/// A camp of kind `k` at `at`.
fn camp_setup(data: &GameData, at: FxVec2, k: Kind_) -> CampSetup {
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
}

/// The creep camps on `map`, in its order: a camp at each creep camp site
/// (not the company camp), the Old Mouth's lair, and a small camp beside
/// each contested Marrow vein (one no start owns), on its side away from
/// the nearest start. Of camps too near each other the site's, Old Mouth's
/// or boss's is kept over a vein's, so the camps are not all in map order.
pub fn camps_of(data: &GameData, map: &Map) -> Vec<CampSetup> {
    let setup = |at: FxVec2, k: Kind_| camp_setup(data, at, k);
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
    let standable = std::cell::OnceCell::new();
    let clear = |post: (i32, i32)| clear_of_starts(map, &starts, &standable, post);
    for (n, o) in map.objects.iter().enumerate() {
        match o.kind {
            Kind::CreepCamp if boss_lair == Some(n) => {
                if let Some(at) = clear(o.at) {
                    camps.push((0, false, setup(tile_centre(at), BOSS_CAMP)));
                }
            }
            Kind::CreepCamp => {
                if let (Some(k), Some(at)) = (kind_of(&o.label), clear(o.at)) {
                    camps.push((1, o.label != MARROW_GOLEMS, setup(tile_centre(at), k)));
                }
            }
            Kind::OldMouth => {
                if let Some(at) = clear(o.at) {
                    camps.push((0, false, setup(tile_centre(at), BOSS_CAMP)));
                }
            }
            Kind::MarrowVein if o.owner.is_none() => {
                let (x, y) = o.at;
                let away = starts
                    .iter()
                    .min_by_key(|s| (s.0 - x).pow(2) + (s.1 - y).pow(2))
                    .map_or((0, 1), |s| ((x - s.0).signum(), (y - s.1).signum()));
                let post = (x + away.0 * VEIN_OFFSET, y + away.1 * VEIN_OFFSET);
                let t = map.tiles as i32 - 1;
                if let Some(at) = clear((post.0.clamp(0, t), post.1.clamp(0, t))) {
                    camps.push((2, false, setup(tile_centre(at), VEIN_CAMP)));
                }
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

/// Camp posts stand at least this far from every start, in tiles. Creeps
/// chase up to their leash from the post, so a camp nearer a start would
/// raid the base (and kill the starting workers).
pub const START_CLEAR: i32 = gc_sim::camps::LEASH_TILES + 8;

/// Where a camp meant for tile `post` stands: `post` if it is `START_CLEAR`
/// tiles from every start, else moved straight away from the nearest start
/// (along start to post; east if they coincide) until it is, clamped to the
/// map and nudged to the nearest standable tile that is still clear. None if
/// no such tile is near, or another start is also too close.
fn clear_of_starts(
    map: &Map,
    starts: &[(i32, i32)],
    standable: &std::cell::OnceCell<Vec<bool>>,
    post: (i32, i32),
) -> Option<(i32, i32)> {
    let d2 =
        |a: (i32, i32), b: (i32, i32)| i64::from(a.0 - b.0).pow(2) + i64::from(a.1 - b.1).pow(2);
    let need = i64::from(START_CLEAR).pow(2);
    let near = *starts.iter().min_by_key(|&&s| d2(s, post))?;
    if d2(near, post) >= need {
        return Some(post);
    }
    let (dx, dy) = match (post.0 - near.0, post.1 - near.1) {
        (0, 0) => (1, 0),
        d => d,
    };
    // Integer length, rounded up, then a tile's margin for rounding.
    let len = i64::from(dx).pow(2) + i64::from(dy).pow(2);
    let mut l = (len as f64).sqrt() as i64;
    while l * l < len {
        l += 1;
    }
    let reach = i64::from(START_CLEAR) + 1;
    let t = map.tiles as i32 - 1;
    let along = |from: i32, d: i32| {
        ((i64::from(from) * l + i64::from(d) * reach).div_euclid(l) as i32).clamp(0, t)
    };
    let moved = (along(near.0, dx), along(near.1, dy));
    let clear = |p: (i32, i32)| starts.iter().all(|&s| d2(s, p) >= need);
    let side = map.tiles as usize;
    let standable = standable.get_or_init(|| {
        let ground = map.tile_ground(&map.sim_nav_costs());
        map.standable(&ground)
    });
    // The nearest standable, clear tile to the moved post (ties by row,
    // then column), searched in growing squares.
    let mut best: Option<(i64, (i32, i32))> = None;
    for r in 0..=NUDGE_TILES {
        for y in (moved.1 - r).max(0)..=(moved.1 + r).min(t) {
            for x in (moved.0 - r).max(0)..=(moved.0 + r).min(t) {
                let p = (x, y);
                if standable.get(y as usize * side + x as usize) == Some(&true) && clear(p) {
                    let d = d2(p, moved);
                    if best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, p));
                    }
                }
            }
        }
        // Everything outside this square is at least `r` away.
        if best.is_some_and(|(bd, _)| bd <= i64::from(r).pow(2)) {
            break;
        }
    }
    best.map(|(_, p)| p)
}

/// How far, in tiles, a moved camp post is nudged to open ground.
const NUDGE_TILES: i32 = 12;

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
    fn a_creep_wears_its_own_model_where_there_is_one() {
        let pack = |names: &'static [&'static str]| {
            move |n: &str| names.iter().find(|&&m| m == n).copied()
        };
        let old = pack(&["Burrowers", "Grubfolk Militia", "Caravan"]);
        let new = pack(&["Burrowers", "Gutworm", "Caravan", "Grubfolk Caravan"]);
        assert_eq!(model_for(GUTWORMS, old), Some("Burrowers"));
        assert_eq!(model_for(GUTWORMS, new), Some("Gutworm"));
        assert_eq!(model_for(CARAVAN, old), Some("Caravan"));
        assert_eq!(model_for(CARAVAN, new), Some("Grubfolk Caravan"));
        assert_eq!(model_for(GARRISONS[1], old), Some("Grubfolk Militia"));
        assert_eq!(model_for("Burrowers", new), Some("Burrowers"));
    }

    #[test]
    fn medium_maps_have_two_companies_large_three_and_small_none() {
        let data = crate::data::load();
        for (size, want) in [
            (gc_ui::lobby::MapSize::Small, 0),
            (gc_ui::lobby::MapSize::Medium, 2),
            (gc_ui::lobby::MapSize::Large, 3),
        ] {
            let tiles = size.conquest_tiles();
            let map = crate::conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, 5);
            let camps = camps_of(&data, &map);
            let companies = companies_of(&data, &map, 9, &camps);
            assert_eq!(companies.len(), want, "{size:?}");
            let mut kinds: Vec<_> = companies.iter().map(|c| c.kind as u8).collect();
            kinds.sort_unstable();
            kinds.dedup();
            assert_eq!(kinds.len(), want, "one of each kind");
            for c in &companies {
                assert!((20..=80).contains(&c.honour));
                assert!(c.roster.iter().flatten().count() >= 3, "{:?}", c.kind);
                let clear = (camps.iter()).all(|camp| (camp.at - c.home).length_sq_raw() >= sq(12));
                assert!(clear, "{:?} camps clear of the creeps", c.kind);
            }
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
    fn every_frontier_slot_is_filled_and_guarded_sites_keep_their_camps_clear() {
        let data = crate::data::load();
        for (tiles, seed) in [(448, 0xf207), (448, 1), (640, 2), (640, 3)] {
            let map = crate::conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, seed);
            let mut camps = camps_of(&data, &map);
            let before = camps.len();
            let sites = sites_of(&data, &map, seed, false, &mut camps);
            let slots = map.objects_of(Kind::FrontierSlot).count();
            assert_eq!(
                sites.len(),
                slots.min(MAX_SITES),
                "{tiles} tiles, seed {seed}"
            );
            let starts: Vec<_> = map
                .objects_of(Kind::Start)
                .map(|o| tile_centre(o.at))
                .collect();
            for s in &sites {
                assert_eq!(s.camp.is_some(), guarded(s.kind), "{:?}", s.kind);
                let Some(c) = s.camp else { continue };
                let c = camps[usize::from(c)];
                assert!(usize::from(s.camp.unwrap()) >= before);
                for &st in &starts {
                    assert!(
                        (c.at - st).length_sq_raw() >= sq(START_CLEAR - 1),
                        "camp by a start"
                    );
                }
                for d in camps.iter().filter(|d| d.at != c.at) {
                    assert!((c.at - d.at).length_sq_raw() >= sq(SITE_CAMPS_APART));
                }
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
            // Moved clear of the starts, as `camps_of` places it.
            let starts: Vec<_> = starts.iter().map(|s| s.at).collect();
            let moved = clear_of_starts(&map, &starts, &Default::default(), o.at)
                .expect("a golem site has room clear of the starts");
            let at = tile_centre(moved);
            assert!(
                camps.iter().any(|c| c.at == at
                    && c.creeps.iter().flatten().count() == 2
                    && c.creeps[0] == Some(golem)),
                "the golem site camp at {:?} was dropped",
                o.at
            );
        }
    }

    #[test]
    fn no_camp_stands_within_a_leash_of_a_start() {
        let data = crate::data::load();
        let grown = gc_map::SHIPPED.len() + 1 + gc_map::wilds::Wildness::ALL.len();
        let clear = sq(START_CLEAR);
        for (choice, tiles) in [(gc_ui::lobby::DEFAULT_CONQUEST_MAP, 384), (grown, 0)] {
            for seed in 1..=6 {
                let map = crate::conquest::make_map(choice, tiles, seed);
                let starts: Vec<_> = map.objects_of(Kind::Start).collect();
                assert!(!starts.is_empty());
                let camps = camps_of(&data, &map);
                println!(
                    "choice {choice} tiles {tiles} seed {seed}: {} camps",
                    camps.len()
                );
                assert!(camps.len() >= 4, "{} camps (seed {seed})", camps.len());
                for c in &camps {
                    for s in &starts {
                        assert!(
                            (c.at - tile_centre(s.at)).length_sq_raw() >= clear,
                            "camp at {:?} too near the start at {:?} (seed {seed})",
                            c.at,
                            s.at
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod hermit_tests {
    use super::*;

    #[test]
    fn the_hermit_comes_only_with_titan_events() {
        let data = crate::data::load();
        let tiles = gc_ui::lobby::MapSize::Medium.conquest_tiles();
        let mut with = 0;
        for seed in [0x7174u64, 0x7175, 0x7176] {
            let map = crate::conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, seed);
            let hermit = |on| {
                let mut camps = camps_of(&data, &map);
                let sites = sites_of(&data, &map, seed, on, &mut camps);
                sites.iter().any(|s| s.kind == SiteKind::Hermit)
            };
            assert!(!hermit(false), "no hermit without Titan Events");
            with += usize::from(hermit(true));
        }
        assert!(with >= 2, "the hermit on {with} of 3 maps");
    }
}
