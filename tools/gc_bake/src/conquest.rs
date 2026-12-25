//! Bakes the faction rosters (`data/rosters/*.ron`) into the building,
//! Conquest unit and faction power tables (`gc_data::conquest`): the
//! factions in `Faction` order, and within one the entries in file order.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use gc_data::conquest::{
    self as cq, BuildingRecord, ConquestUnitRecord, PowerRecord, ResearchRecord,
};
use gc_data::{Faction, UnitRecord, WEAPON_DISCIPLINE, tricks};

use crate::rosters::{self, FactionDef, Roster};
use crate::{BakeError, invalid, name_bytes, to_fx, to_ticks, unit_record};

/// The roster files, relative to the data directory, in `Faction` order, with
/// the faction each must name.
pub(crate) const ROSTER_FILES: [(&str, FactionDef); 4] = [
    ("rosters/ember_clans.ron", FactionDef::EmberClans),
    ("rosters/brood.ron", FactionDef::Brood),
    ("rosters/choir.ron", FactionDef::Choir),
    ("rosters/carrion_concord.ron", FactionDef::CarrionConcord),
];

/// The passive ability that gives a unit the discipline trait
/// (`WEAPON_DISCIPLINE`).
const DISCIPLINE_ABILITY: &str = "Formation Discipline";

/// Where each name stands in a table, within one faction.
type Index<'a> = BTreeMap<&'a str, u16>;

/// The tables the rosters bake into.
pub(crate) struct Tables {
    pub buildings: Vec<BuildingRecord>,
    pub units: Vec<ConquestUnitRecord>,
    pub powers: Vec<PowerRecord>,
    pub research: Vec<ResearchRecord>,
}

/// The building, Conquest unit and faction power tables for the four
/// rosters. `units` is the baked `units.ron`: a roster unit of the same
/// name takes its points.
pub(crate) fn bake_rosters(data_dir: &Path, units: &[UnitRecord]) -> Result<Tables, BakeError> {
    let mut loaded = Vec::new();
    for (path, faction) in ROSTER_FILES {
        let file = data_dir.join(path);
        let text = std::fs::read_to_string(&file).map_err(|e| BakeError::Read(file.clone(), e))?;
        let roster: Roster = ron::from_str(&text).map_err(|e| BakeError::Parse(file.clone(), e))?;
        if roster.faction != faction {
            return Err(invalid(
                &file,
                "faction",
                format!("must be {faction:?}, as the file's place in the pack says"),
            ));
        }
        loaded.push((file, roster));
    }

    // Number every building and unit first: entries refer to each other, in
    // either order, by their place in the whole table.
    let mut building_at: Vec<Index> = Vec::new();
    let mut unit_at: Vec<Index> = Vec::new();
    // The summoned units alone, for what a power may summon.
    let mut summoned_at: Vec<Index> = Vec::new();
    let (mut buildings, mut conquest_units) = (0, 0);
    let (mut building_names, mut unit_names) = (BTreeSet::new(), BTreeSet::new());
    for (file, r) in &loaded {
        let mut here = Index::new();
        for b in &r.buildings {
            if !building_names.insert(b.name.as_str()) {
                return Err(invalid(file, &b.name, "defined twice"));
            }
            here.insert(&b.name, index(file, &b.name, buildings)?);
            buildings += 1;
        }
        building_at.push(here);
        let (mut here, mut summoned) = (Index::new(), Index::new());
        for u in &r.units {
            if !unit_names.insert(u.stats.name.as_str()) {
                return Err(invalid(file, &u.stats.name, "defined twice"));
            }
            let at = index(file, &u.stats.name, conquest_units)?;
            here.insert(&u.stats.name, at);
            if matches!(u.from, rosters::From::Summoned(_)) {
                summoned.insert(&u.stats.name, at);
            }
            conquest_units += 1;
        }
        unit_at.push(here);
        summoned_at.push(summoned);
    }
    // The heroes come after every faction's other units, so adding them
    // moved no unit's place (docs/43-heroes.md).
    for (file, r) in &loaded {
        for h in &r.heroes {
            if !unit_names.insert(h.stats.name.as_str()) {
                return Err(invalid(file, &h.stats.name, "defined twice"));
            }
            index(file, &h.stats.name, conquest_units)?;
            conquest_units += 1;
        }
    }
    // The siege kit comes after the heroes, for the same reason
    // (docs/48-siege.md).
    for (file, r) in &loaded {
        for u in &r.siege_kit {
            if !unit_names.insert(u.stats.name.as_str()) {
                return Err(invalid(file, &u.stats.name, "defined twice"));
            }
            index(file, &u.stats.name, conquest_units)?;
            conquest_units += 1;
        }
    }

    let mut building_records = Vec::with_capacity(buildings);
    let mut unit_records = Vec::with_capacity(conquest_units);
    let mut power_records = Vec::new();
    for (i, (file, r)) in loaded.iter().enumerate() {
        let faction = Faction::from(r.faction);
        for n in &r.starting_buildings {
            if !building_at[i].contains_key(n.as_str()) {
                return Err(invalid(
                    file,
                    "starting_buildings",
                    format!("no building {n}"),
                ));
            }
        }
        for (n, _) in &r.starting_units {
            if !unit_at[i].contains_key(n.as_str()) {
                return Err(invalid(file, "starting_units", format!("no unit {n}")));
            }
        }
        for b in &r.buildings {
            let record = building_record(
                file,
                faction,
                b,
                (&building_at[i], &unit_at[i]),
                &r.starting_buildings,
            )?;
            cq::validate_building(&record, buildings).map_err(|why| invalid(file, &b.name, why))?;
            building_records.push(record);
        }
        for u in &r.units {
            if matches!(u.from, rosters::From::Camp) {
                return Err(invalid(
                    file,
                    &u.stats.name,
                    "only a siege kit piece is from Camp",
                ));
            }
            let record = UnitContext {
                file,
                faction,
                units,
                building_at: &building_at[i],
                unit_at: &unit_at[i],
                starting: &r.starting_units,
                evolutions_at: (r.buildings.iter())
                    .find(|b| b.flags.contains(&rosters::BuildingFlag::Evolutions))
                    .and_then(|b| building_at[i].get(b.name.as_str()).copied()),
            }
            .unit_record(u)?;
            cq::validate_conquest_unit(&record, buildings, conquest_units)
                .map_err(|why| invalid(file, &u.stats.name, why))?;
            unit_records.push(record);
        }
        for a in &r.meter.abilities {
            let record = power_record(
                file,
                faction,
                &r.meter.name,
                a,
                (&building_at[i], &summoned_at[i]),
            )?;
            cq::validate_power(&record, buildings, &unit_records)
                .map_err(|why| invalid(file, &a.name, why))?;
            power_records.push(record);
        }
    }
    for (i, (file, r)) in loaded.iter().enumerate() {
        for h in &r.heroes {
            let record = hero_record(file, Faction::from(r.faction), h, &building_at[i])?;
            cq::validate_conquest_unit(&record, buildings, conquest_units)
                .map_err(|why| invalid(file, &h.stats.name, why))?;
            unit_records.push(record);
        }
    }
    for (i, (file, r)) in loaded.iter().enumerate() {
        for u in &r.siege_kit {
            if !matches!(u.from, rosters::From::Camp) || u.piece.is_none() {
                return Err(invalid(
                    file,
                    &u.stats.name,
                    "a siege kit piece has a piece and is from Camp",
                ));
            }
            let mut record = UnitContext {
                file,
                faction: Faction::from(r.faction),
                units,
                building_at: &building_at[i],
                unit_at: &unit_at[i],
                starting: &r.starting_units,
                evolutions_at: None,
            }
            .unit_record(u)?;
            record.flags |= cq::UNIT_SIEGE_KIT;
            cq::validate_conquest_unit(&record, buildings, conquest_units)
                .map_err(|why| invalid(file, &u.stats.name, why))?;
            unit_records.push(record);
        }
    }
    for (i, b) in building_records.iter().enumerate() {
        cq::validate_upgrade(&building_records, i).map_err(|why| {
            let file = &loaded[usize::from(b.faction)].0;
            invalid(file, b.name(), why)
        })?;
    }
    let mut research = Vec::new();
    for (i, (file, r)) in loaded.iter().enumerate() {
        for l in &r.research {
            study_records(
                file,
                Faction::from(r.faction),
                l,
                &building_at[i],
                &mut research,
            )?;
        }
    }
    for (i, r) in research.iter().enumerate() {
        cq::validate_research(&research, i, &building_records).map_err(|why| {
            let file = &loaded[usize::from(r.faction)].0;
            invalid(file, r.name(), why)
        })?;
    }
    Ok(Tables {
        buildings: building_records,
        units: unit_records,
        powers: power_records,
        research,
    })
}

/// A line of research, a record for each of its levels.
fn study_records(
    file: &Path,
    faction: Faction,
    l: &rosters::Line,
    building_at: &Index,
    out: &mut Vec<ResearchRecord>,
) -> Result<(), BakeError> {
    let bad = |why: &str| invalid(file, &l.name, why.to_string());
    let building = *(building_at.get(l.at.as_str()))
        .ok_or_else(|| bad(&format!("no building {} studies it", l.at)))?;
    let effect = l.effect as u8;
    for (k, level) in l.levels.iter().enumerate() {
        let number = k as u8 + 1;
        let name = if l.levels.len() > 1 {
            format!("{} {number}", l.name)
        } else {
            l.name.clone()
        };
        out.push(ResearchRecord {
            name: name_bytes(&name).map_err(|why| bad(&why))?,
            building,
            cost_grub: level.cost.grub,
            cost_marrow: level.cost.marrow,
            ticks: to_ticks(level.time).map_err(bad)?,
            faction: faction as u8,
            tier: level.tier,
            // The ones without levels share a line: a side has one.
            line: effect.min(cq::EFFECT_NERVE + 1),
            level: number,
            effect,
            pad: 0,
        });
    }
    Ok(())
}

/// A faction meter's ability. One that says nothing is `built` is not
/// built yet: it is listed, but the game doesn't offer it.
fn power_record(
    file: &Path,
    faction: Faction,
    meter: &str,
    a: &rosters::Ability,
    (building_at, summoned_at): (&Index, &Index),
) -> Result<PowerRecord, BakeError> {
    let bad = |why: &str| invalid(file, &a.name, why.to_string());
    let ticks = |seconds: f64| -> Result<u32, BakeError> {
        if seconds == 0.0 {
            Ok(0)
        } else {
            to_ticks(seconds).map(u32::from).map_err(bad)
        }
    };
    use rosters::Built;
    let summoned = |n: &String| -> Result<u16, BakeError> {
        summoned_at
            .get(n.as_str())
            .copied()
            .ok_or_else(|| bad(&format!("{n} is not a summoned unit")))
    };
    let (effect, arg) = match &a.built {
        None => (cq::POWER_NOT_BUILT, 0),
        Some(Built::Haste(p)) => (cq::POWER_HASTE, u16::from(*p)),
        Some(Built::Shift(n)) => (
            cq::POWER_SHIFT,
            *building_at
                .get(n.as_str())
                .ok_or_else(|| bad(&format!("it shifts to no building {n}")))?,
        ),
        Some(Built::Grant(grub)) => (cq::POWER_GRANT, *grub),
        Some(Built::March(p)) => (cq::POWER_MARCH, u16::from(*p)),
        Some(Built::Steadfast) => (cq::POWER_STEADFAST, whole_tiles(a.radius).map_err(bad)?),
        Some(Built::Summon(n)) => (cq::POWER_SUMMON, summoned(n)?),
        Some(Built::Raise(n)) => (cq::POWER_RAISE, summoned(n)?),
        Some(Built::Hire(n)) => (cq::POWER_HIRE, summoned(n)?),
        Some(Built::Foreclose) => (cq::POWER_FORECLOSE, 0),
        Some(Built::Rule) => return Err(bad("Rule marks a unit or hero ability, not a meter's")),
    };
    let tiles = match effect {
        cq::POWER_RAISE | cq::POWER_HIRE | cq::POWER_FORECLOSE => {
            u8::try_from(whole_tiles(a.radius).map_err(bad)?)
                .map_err(|_| bad("reaches more than 255 tiles"))?
        }
        _ => 0,
    };
    let meter = match cq::METER_NAMES.iter().position(|&n| n == meter) {
        _ if effect == cq::POWER_NOT_BUILT => cq::METER_NOT_BUILT,
        Some(m) if m > 0 => m as u8,
        _ => return Err(bad("its meter is not built yet")),
    };
    // A raising with a duration lasts it; with none, for good.
    let lasts = cq::power_lasts(effect) || effect == cq::POWER_RAISE;
    Ok(PowerRecord {
        name: name_bytes(&a.name).map_err(|why| bad(&why))?,
        cooldown_ticks: ticks(a.cooldown)?,
        duration_ticks: if lasts { ticks(a.duration)? } else { 0 },
        arg,
        faction: faction as u8,
        tier: a.tier,
        cost: u8::try_from(a.cost).map_err(|_| bad("costs more than 255"))?,
        meter,
        effect,
        tiles,
    })
}

/// What a hire costs, how long it takes and the supply a hero takes
/// (docs/17-unit-rosters.md, Heroes): the same for every hero.
pub(crate) const HERO_COST: (u16, u16) = (200, 50);
const HERO_HIRE_SECONDS: f64 = 40.0;
const HERO_SUPPLY: u8 = 5;

/// A hero as a Conquest unit: one model, hired at its `hired_at` building
/// (which must be the faction's hero building), at tier 1. Its Field
/// Battle points are its price by the usual rule, Grub and twice the
/// Marrow.
fn hero_record(
    file: &Path,
    faction: Faction,
    h: &rosters::Hero,
    building_at: &Index,
) -> Result<ConquestUnitRecord, BakeError> {
    let name = &h.stats.name;
    let bad = |why: String| invalid(file, name, why);
    if Faction::from(h.stats.faction) != faction {
        return Err(bad("stats.faction differs from the roster's".into()));
    }
    let trained_at = *building_at
        .get(h.hired_at.as_str())
        .ok_or_else(|| bad(format!("hired at unknown building {}", h.hired_at)))?;
    let (grub, marrow) = HERO_COST;
    let stats = unit_record(file, &h.stats, grub + 2 * marrow)?;
    Ok(ConquestUnitRecord {
        stats,
        cost_grub: grub,
        cost_marrow: marrow,
        train_ticks: to_ticks(HERO_HIRE_SECONDS).map_err(|why| bad(why.to_string()))?,
        trained_at,
        evolves_from: cq::NONE,
        flags: cq::UNIT_HERO,
        trade_base: 0,
        trade_tenths: 0,
        tier: 1,
        class: cq::Class::Hero as u8,
        supply: HERO_SUPPLY,
        start_count: 0,
        gather_percent: 100,
        unlocked_at: cq::NONE,
        level_hp: h.per_level.hp,
        level_melee: h.per_level.melee_damage,
        level_missile: h.per_level.missile_damage,
        kit: 0,
    })
}

/// A radius in whole tiles, 1 or more.
fn whole_tiles(radius: f64) -> Result<u16, &'static str> {
    if radius >= 1.0 && radius.fract() == 0.0 && radius <= f64::from(u16::MAX) {
        Ok(radius as u16)
    } else {
        Err("its radius is a whole number of tiles, 1 or more")
    }
}

/// `n` as a table index, which must leave `NONE` free.
fn index(file: &Path, entry: &str, n: usize) -> Result<u16, BakeError> {
    u16::try_from(n)
        .ok()
        .filter(|&i| i != cq::NONE)
        .ok_or_else(|| invalid(file, entry, "too many entries"))
}

/// How many times `name` is listed, as a `start_count`.
fn count<'a>(
    file: &Path,
    entry: &str,
    listed: impl Iterator<Item = (&'a str, u8)>,
    name: &str,
) -> Result<u8, BakeError> {
    let total: u32 = listed
        .filter(|&(n, _)| n == name)
        .map(|(_, c)| u32::from(c))
        .sum();
    u8::try_from(total).map_err(|_| invalid(file, entry, "starts with more than 255"))
}

fn building_record(
    file: &Path,
    faction: Faction,
    b: &rosters::Building,
    (building_at, unit_at): (&Index, &Index),
    starting: &[String],
) -> Result<BuildingRecord, BakeError> {
    let bad = |why: String| invalid(file, &b.name, why);
    let (attack_range, attack_damage, attack_reload_ticks, attack_shots) = match &b.attack {
        Some(a) => (
            to_fx(a.range).map_err(|why| bad(format!("attack range {why}")))?,
            a.damage,
            to_ticks(a.reload).map_err(|why| bad(format!("attack reload {why}")))?,
            a.shots,
        ),
        None => (0, 0, 0, 0),
    };
    let upgrades_from = match &b.upgrades_from {
        Some(from) => *building_at
            .get(from.as_str())
            .ok_or_else(|| bad(format!("upgrades unknown building {from}")))?,
        None => cq::NONE,
    };
    let unit_named = |n: &str, what: &str| {
        unit_at
            .get(n)
            .copied()
            .ok_or_else(|| bad(format!("{what} names no unit {n}")))
    };
    let (shot, quirk, raises) = match &b.attack {
        Some(a) => {
            let shot = match a.shot {
                rosters::Shot::Arrows => cq::SHOT_ARROWS,
                rosters::Shot::Bolt => cq::SHOT_BOLT,
                rosters::Shot::Blast => cq::SHOT_BLAST,
            };
            let (quirk, raises) = match &a.quirk {
                rosters::Quirk::None => (cq::QUIRK_NONE, 0),
                rosters::Quirk::Burns => (cq::QUIRK_BURNS, 0),
                rosters::Quirk::Collects => (cq::QUIRK_COLLECTS, 0),
                rosters::Quirk::Raises(n) => (cq::QUIRK_RAISES, unit_named(n, "its tower")?),
                rosters::Quirk::Pierces => (cq::QUIRK_PIERCES, 0),
                rosters::Quirk::Disorders => (cq::QUIRK_DISORDERS, 0),
                rosters::Quirk::Drags => (cq::QUIRK_DRAGS, 0),
                rosters::Quirk::Acid => (cq::QUIRK_ACID, 0),
                rosters::Quirk::Kindles => (cq::QUIRK_KINDLES, 0),
            };
            (shot, quirk, raises)
        }
        None => (cq::SHOT_ARROWS, cq::QUIRK_NONE, 0),
    };
    let (trap, trap_unit) = match &b.trap {
        rosters::Trap::None => (cq::TRAP_NONE, raises),
        rosters::Trap::Pit => (cq::TRAP_PIT, 0),
        rosters::Trap::Hands => (cq::TRAP_HANDS, 0),
        rosters::Trap::Mine => (cq::TRAP_MINE, 0),
        rosters::Trap::Nest(n) => (cq::TRAP_NEST, unit_named(n, "its nest")?),
    };
    Ok(BuildingRecord {
        name: name_bytes(&b.name).map_err(bad)?,
        attack_range,
        hp: b.hp,
        build_ticks: to_ticks(b.build_time).map_err(|why| bad(format!("build_time {why}")))?,
        cost_grub: b.cost.grub,
        cost_marrow: b.cost.marrow,
        upgrades_from,
        attack_damage,
        attack_reload_ticks,
        faction: faction as u8,
        role: building_role(b.role) as u8,
        tier: b.tier,
        armour: building_armour(b.armour) as u8,
        width: b.footprint.0,
        depth: b.footprint.1,
        supply: b.supply,
        flags: b.flags.iter().fold(0, |bits, &f| bits | building_flag(f)),
        attack_shots,
        start_count: count(
            file,
            &b.name,
            starting.iter().map(|n| (n.as_str(), 1)),
            &b.name,
        )?,
        field_tiles: b.field,
        tunes: match &b.tunes {
            Some(t) => match t.node {
                rosters::Node::Seeps => cq::TUNES_SEEPS,
                rosters::Node::Veins => cq::TUNES_VEINS,
            },
            None => cq::TUNES_NOTHING,
        },
        tune_tiles: b.tunes.as_ref().map_or(0, |t| t.tiles),
        link_tiles: b.links,
        twist: match b.twist {
            rosters::Twist::None => cq::TWIST_NONE,
            rosters::Twist::Stones => cq::TWIST_STONES,
            rosters::Twist::Mends => cq::TWIST_MENDS,
            rosters::Twist::Sings => cq::TWIST_SINGS,
            rosters::Twist::Thorns => cq::TWIST_THORNS,
        },
        trap,
        shot,
        trap_unit,
        quirk,
        pad2: 0,
    })
}

/// What one roster's units need to refer to.
struct UnitContext<'a> {
    file: &'a Path,
    faction: Faction,
    /// The baked `units.ron`.
    units: &'a [UnitRecord],
    building_at: &'a Index<'a>,
    unit_at: &'a Index<'a>,
    starting: &'a [(String, u8)],
    /// The roster's building flagged `Evolutions`, if any.
    evolutions_at: Option<u16>,
}

impl UnitContext<'_> {
    fn unit_record(&self, u: &rosters::Unit) -> Result<ConquestUnitRecord, BakeError> {
        let name = &u.stats.name;
        let bad = |why: String| invalid(self.file, name, why);
        if Faction::from(u.stats.faction) != self.faction {
            return Err(bad("stats.faction differs from the roster's".into()));
        }
        let points = self
            .units
            .iter()
            .find(|r| r.name() == name.as_str())
            .map_or(0, |r| r.points);
        let train_ticks = || to_ticks(u.train_time).map_err(|why| bad(format!("train_time {why}")));
        let (trained_at, evolves_from, train_ticks) = match &u.from {
            rosters::From::Building(b) => (
                *self
                    .building_at
                    .get(b.as_str())
                    .ok_or_else(|| bad(format!("trained at unknown building {b}")))?,
                cq::NONE,
                train_ticks()?,
            ),
            rosters::From::Evolves(parent) => (
                cq::NONE,
                *self
                    .unit_at
                    .get(parent.as_str())
                    .ok_or_else(|| bad(format!("evolves from unknown unit {parent}")))?,
                train_ticks()?,
            ),
            rosters::From::Summoned(_) => (cq::NONE, cq::NONE, 0),
            rosters::From::Camp => (cq::NONE, cq::NONE, train_ticks()?),
        };
        let piece = match u.piece {
            None => cq::PIECE_NONE,
            Some(rosters::Piece::Ram) => cq::PIECE_RAM,
            Some(rosters::Piece::Tower) => cq::PIECE_TOWER,
            Some(rosters::Piece::Breaker) => cq::PIECE_BREAKER,
        };
        let twist = match u.twist {
            None => cq::KIT_TWIST_NONE,
            Some(rosters::KitTwist::SpreadsHalf) => cq::KIT_TWIST_SPREADS_HALF,
            Some(rosters::KitTwist::Raises) => cq::KIT_TWIST_RAISES,
            Some(rosters::KitTwist::Acid) => cq::KIT_TWIST_ACID,
            Some(rosters::KitTwist::Phases) => cq::KIT_TWIST_PHASES,
        };
        let mut stats = unit_record(self.file, &u.stats, points)?;
        // A unit that drills in close order has the trait.
        if u.abilities.iter().any(|a| a.name == DISCIPLINE_ABILITY) {
            stats.weapons |= WEAPON_DISCIPLINE;
        }
        stats = stats.with_tricks(tricks_of(u));
        Ok(ConquestUnitRecord {
            stats,
            cost_grub: u.cost.grub,
            cost_marrow: u.cost.marrow,
            train_ticks,
            trained_at,
            evolves_from,
            flags: u.flags.iter().fold(0, |bits, &f| bits | unit_flag(f)),
            trade_base: u.trade.as_ref().map_or(0, |t| t.base),
            trade_tenths: u.trade.as_ref().map_or(0, |t| t.per_tile_tenths),
            tier: u.tier,
            class: unit_class(u.class) as u8,
            supply: u.supply,
            start_count: count(
                self.file,
                name,
                self.starting.iter().map(|(n, c)| (n.as_str(), *c)),
                name,
            )?,
            gather_percent: match u.gather_percent {
                100 => 100,
                p if matches!(u.class, rosters::Class::Worker) && (50..=300).contains(&p) => p,
                p => {
                    return Err(bad(format!(
                        "gather_percent {p}: only a worker has one, 50 to 300"
                    )));
                }
            },
            unlocked_at: if evolves_from == cq::NONE {
                cq::NONE
            } else {
                self.evolutions_at
                    .ok_or_else(|| bad("an evolution with no building flagged Evolutions".into()))?
            },
            level_hp: 0,
            level_melee: 0,
            level_missile: 0,
            kit: u16::from_le_bytes([piece, twist]),
        })
    }
}

/// A unit's `gc_data::tricks` bits: the abilities it has that the game has
/// built to work by themselves, and what it is to those of others.
fn tricks_of(u: &rosters::Unit) -> u64 {
    let has = |f: rosters::Flag| u.flags.contains(&f);
    let bit = |on: bool, b: u64| if on { b } else { 0 };
    let class = match unit_class(u.class) {
        cq::Class::Heavy => tricks::ARMOURED,
        cq::Class::Cavalry => tricks::ARMOURED | tricks::TALL,
        cq::Class::Monster => tricks::MONSTER | tricks::TALL,
        cq::Class::Siege | cq::Class::Artillery => tricks::ENGINE | tricks::TALL,
        _ => 0,
    };
    (u.abilities.iter())
        .filter(|a| a.built.is_some())
        .filter_map(|a| tricks::bit(&a.name))
        .fold(class, |bits, b| bits | b)
        | bit(has(rosters::Flag::Flying), tricks::AIR)
        | bit(has(rosters::Flag::Crystal), tricks::CRYSTAL)
}

fn building_role(r: rosters::Role) -> cq::Role {
    match r {
        rosters::Role::Main => cq::Role::Main,
        rosters::Role::Outpost => cq::Role::Outpost,
        rosters::Role::Housing => cq::Role::Housing,
        rosters::Role::Economy => cq::Role::Economy,
        rosters::Role::Production => cq::Role::Production,
        rosters::Role::Tech => cq::Role::Tech,
        rosters::Role::Heroes => cq::Role::Heroes,
        rosters::Role::Defence => cq::Role::Defence,
        rosters::Role::Wall => cq::Role::Wall,
        rosters::Role::Bridge => cq::Role::Bridge,
        rosters::Role::Stakes => cq::Role::Stakes,
        rosters::Role::Barricade => cq::Role::Barricade,
        rosters::Role::Trap => cq::Role::Trap,
        rosters::Role::Dam => cq::Role::Dam,
        rosters::Role::Ramp => cq::Role::Ramp,
        rosters::Role::Bank => cq::Role::Bank,
        rosters::Role::Channel => cq::Role::Channel,
    }
}

fn building_armour(a: rosters::Armour) -> cq::Armour {
    match a {
        rosters::Armour::Structure => cq::Armour::Structure,
        rosters::Armour::Fortified => cq::Armour::Fortified,
        rosters::Armour::Living => cq::Armour::Living,
    }
}

fn building_flag(f: rosters::BuildingFlag) -> u16 {
    match f {
        rosters::BuildingFlag::DropOffGrub => cq::BUILDING_DROP_OFF_GRUB,
        rosters::BuildingFlag::DropOffMarrow => cq::BUILDING_DROP_OFF_MARROW,
        rosters::BuildingFlag::PowersField => cq::BUILDING_POWERS_FIELD,
        rosters::BuildingFlag::NeedsPower => cq::BUILDING_NEEDS_POWER,
        rosters::BuildingFlag::AntiAir => cq::BUILDING_ANTI_AIR,
        rosters::BuildingFlag::Larvae => cq::BUILDING_LARVAE,
        rosters::BuildingFlag::Veins => cq::BUILDING_VEINS,
        rosters::BuildingFlag::Honor => cq::BUILDING_HONOR,
        rosters::BuildingFlag::TradePost => cq::BUILDING_TRADE_POST,
        rosters::BuildingFlag::Toll => cq::BUILDING_TOLL,
        rosters::BuildingFlag::Silences => cq::BUILDING_SILENCES,
        rosters::BuildingFlag::Gate => cq::BUILDING_GATE,
        rosters::BuildingFlag::Line => cq::BUILDING_LINE,
        rosters::BuildingFlag::Pass => cq::BUILDING_PASS,
        rosters::BuildingFlag::Grown => cq::BUILDING_GROWN,
        rosters::BuildingFlag::Tithe => cq::BUILDING_TITHE,
        // Baked onto the evolutions it unlocks.
        rosters::BuildingFlag::Evolutions => 0,
    }
}

fn unit_class(c: rosters::Class) -> cq::Class {
    match c {
        rosters::Class::Worker => cq::Class::Worker,
        rosters::Class::Light => cq::Class::Light,
        rosters::Class::Spear => cq::Class::Spear,
        rosters::Class::Heavy => cq::Class::Heavy,
        rosters::Class::Ranged => cq::Class::Ranged,
        rosters::Class::Cavalry => cq::Class::Cavalry,
        rosters::Class::Air => cq::Class::Air,
        rosters::Class::Artillery => cq::Class::Artillery,
        rosters::Class::Siege => cq::Class::Siege,
        rosters::Class::Support => cq::Class::Support,
        rosters::Class::Monster => cq::Class::Monster,
    }
}

fn unit_flag(f: rosters::Flag) -> u16 {
    match f {
        rosters::Flag::Flying => cq::UNIT_FLYING,
        rosters::Flag::AntiAir => cq::UNIT_ANTI_AIR,
        rosters::Flag::Crystal => cq::UNIT_CRYSTAL,
        rosters::Flag::Undead => cq::UNIT_UNDEAD,
        rosters::Flag::Burrows => cq::UNIT_BURROWS,
        rosters::Flag::BuildsOnly => cq::UNIT_BUILDS_ONLY,
        rosters::Flag::SiegeOnly => cq::UNIT_SIEGE_ONLY,
        rosters::Flag::FriendlyFire => cq::UNIT_FRIENDLY_FIRE,
        rosters::Flag::DirectFire => cq::UNIT_DIRECT_FIRE,
        rosters::Flag::Detector => cq::UNIT_DETECTOR,
        rosters::Flag::Terror => cq::UNIT_TERROR,
        rosters::Flag::Hatches => cq::UNIT_HATCHES,
        rosters::Flag::Consumed => cq::UNIT_CONSUMED,
    }
}
