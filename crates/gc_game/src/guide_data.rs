//! The data behind the in-game Guide (docs/08-ui-ux.md#guide).
//!
//! The numbers come from the faction rosters (`data/rosters/*.ron`, the same
//! files the baker turns into the building and Conquest tables); the prose
//! comes from `data/guide/*.ron`, one short paragraph per building and unit
//! (format: docs/17-unit-rosters.md#guide-data). Both are compiled in, and
//! [`load`] joins them into the view models `gc_ui::guide` draws. Nothing is
//! written twice: a cost in the Guide is the cost in the roster.
//!
//! The rosters are read with small, lenient types of our own (unknown fields
//! are ignored) so this file stays independent of the baker's strict ones;
//! the tests below fail if a roster and its guide file drift apart.

use crate::research_words;
use gc_sim::research::Effect;
use gc_sim::tricks::{COUNTER_PERCENT, Kind as FightKind};
use std::collections::HashMap;

use gc_data::Faction;
use gc_ui::Icon;
use gc_ui::guide::{FactionGuide, GuideData, GuideEntry, GuideUpgrade};
use serde::Deserialize;

/// The most characters in a guide summary, so it fits the card without
/// scrolling a long way, and in a tagline.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const MAX_SUMMARY: usize = 350;
#[cfg_attr(not(test), allow(dead_code))]
pub const MAX_TAGLINE: usize = 80;
/// The most characters in one building tip, so the tips card stays short.
#[cfg_attr(not(test), allow(dead_code))]
pub const MAX_TIP: usize = 100;
/// The most characters in a building's blurb, its line on the build menu.
#[cfg_attr(not(test), allow(dead_code))]
pub const MAX_BLURB: usize = 120;

/// Hiring a hero (docs/43-heroes.md), after its price.
const HERO_RULES: &str = "40 s, 5 supply; one hero a tier";
/// How a hero grows, leads and comes back (docs/43-heroes.md).
const HERO_LEVELS: &str = "Levels 1 to 10 from enemies dying within 24 tiles";
const HERO_LEADS: &str =
    "Your regiments within 16 tiles gain morale and hold longer; its fall shakes them";
const HERO_SHOCK_TEXT: &str =
    "Each soldier it kills in melee costs the regiment it struck 4 morale";
const HERO_BREAK_OUT: &str =
    "Ordered away mid-fight, it cuts its way out: nobody can pin it for up to 8 s";
const HERO_REVIVE: &str =
    "At its building, at its level: 65% of the hire price and time at level 1, 15% more a level";
/// docs/44: two abilities, ranked by level.
const HERO_ABILITIES: &str = "Two, on keys {Slot5} and {Slot6}: the first ranks up at levels 1, 4 and 7, the ultimate opens at level 6";

/// Taking command of a hero from its own eye (docs/46-first-person-hero.md).
/// Each line is one row of the hero's Overview card; the numbers are the
/// simulation's (a test pins them).
const FP_ENTER: &str = "Select the hero, press F6 (or its Hero view button). V swaps first and third person, the wheel sets how far back, F6 returns to the map. WASD walk, Shift sprints, Space sidesteps";
const FP_BLOWS: &str = "Left button: tap for a light blow, hold 0.6 s and let go for a heavy one. Right button holds the guard up (pace halves)";
const FP_STAMINA: &str = "100 points: a sprint drains 15 a second, a sidestep costs 30 and then waits 2 s, a winded hero under 20 walks. Resting refills it";
const FP_ARMY: &str = "Hold Q for the wheel: Advance to my sight, Charge, Skirmish, Brace, Fall back, Run to me, Follow me, Hold here. E calls the army to you. Tab gives the mouse back";
const FP_FALL: &str = "When it dies the view sinks, then lifts to the map and first person ends. Revive it at its building, select it and press F6 again";
const FP_HELD: &str = "Stunned, trapped or cocooned, the legs are refused and a red line says why";
const FP_SHOOT: &str = "A ranged hero shoots standing or crouched (right button), not walking. Crouching steadies the aim by 10 points. The crosshair arms light over the reload";
const FP_LATE: &str = "A joiner on a slow link has a late hero: its keys reach the host after a delay, so blows and guards land later than the host's";

// ---- the roster files, as much of them as the Guide reads ----------------

#[derive(Deserialize)]
struct Roster {
    buildings: Vec<RBuilding>,
    units: Vec<RUnit>,
    heroes: Vec<RHero>,
    /// The engines its attackers train at a camp in a Siege (docs/48).
    #[serde(default)]
    siege_kit: Vec<RUnit>,
    /// What its buildings study (docs/51-research.md).
    #[serde(default)]
    research: Vec<RStudy>,
}

/// A line of research: its levels are studied in order.
#[derive(Deserialize)]
struct RStudy {
    name: String,
    at: String,
    effect: REffect,
    levels: Vec<RLevel>,
}

#[derive(Deserialize)]
struct RLevel {
    tier: u8,
    cost: Cost,
    time: f64,
}

/// What a line does, by the simulation's names.
#[derive(Deserialize, Clone, Copy)]
enum REffect {
    Weapons,
    Armour,
    Nerve,
    Charge,
    Volleys,
    March,
    Mending,
    Walls,
    Flanks,
}

impl REffect {
    fn sim(self) -> Effect {
        match self {
            REffect::Weapons => Effect::Weapons,
            REffect::Armour => Effect::Armour,
            REffect::Nerve => Effect::Nerve,
            REffect::Charge => Effect::Charge,
            REffect::Volleys => Effect::Volleys,
            REffect::March => Effect::March,
            REffect::Mending => Effect::Mending,
            REffect::Walls => Effect::Walls,
            REffect::Flanks => Effect::Flanks,
        }
    }
}

impl Roster {
    /// What raising the main building to `tier` costs, as text.
    fn tier_price(&self, tier: u8) -> String {
        self.buildings
            .iter()
            .find(|b| b.role == Role::Main && b.tier == tier)
            .map_or_else(
                || "none".to_string(),
                |b| format!("{}, {}", cost_text(b.cost), secs(b.build_time)),
            )
    }
}

#[derive(Deserialize)]
struct RBuilding {
    name: String,
    role: Role,
    tier: u8,
    #[serde(default)]
    upgrades_from: Option<String>,
    cost: Cost,
    build_time: f64,
    hp: u16,
    armour: Armour,
    footprint: (u8, u8),
    #[serde(default)]
    supply: u8,
    #[serde(default)]
    flags: Vec<BuildingFlag>,
    #[serde(default)]
    attack: Option<Attack>,
    #[serde(default)]
    field: u8,
    #[serde(default)]
    tunes: Option<Tunes>,
    #[serde(default)]
    links: u8,
    effect: String,
}

#[derive(Deserialize)]
struct Tunes {
    node: Node,
    tiles: u8,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
enum Node {
    Seeps,
    Veins,
    #[serde(other)]
    Other,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Main,
    Outpost,
    Housing,
    Economy,
    Production,
    Tech,
    Heroes,
    Defence,
    Wall,
    Bridge,
    Dam,
    Ramp,
    Stakes,
    Barricade,
    Bank,
    Channel,
    Trap,
    #[serde(other)]
    Other,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
enum Armour {
    Fortified,
    Structure,
    Living,
    #[serde(other)]
    Other,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
enum BuildingFlag {
    DropOffGrub,
    DropOffMarrow,
    PowersField,
    AntiAir,
    Larvae,
    Veins,
    NeedsPower,
    Honor,
    Toll,
    Silences,
    Gate,
    Line,
    Pass,
    Grown,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Attack {
    range: f64,
    damage: u16,
    reload: f64,
    shots: u8,
}

#[derive(Deserialize, Clone, Copy)]
struct Cost {
    grub: u16,
    marrow: u16,
}

/// What a hero costs where its roster names no price, as the baker has it.
fn hire_cost() -> Cost {
    Cost {
        grub: 200,
        marrow: 50,
    }
}

#[derive(Deserialize)]
struct RUnit {
    tier: u8,
    class: Class,
    cost: Cost,
    supply: u8,
    train_time: f64,
    from: From,
    #[serde(default)]
    flags: Vec<Flag>,
    /// A caravan's pay: what marks it out as no fighter.
    #[serde(default)]
    trade: Option<serde::de::IgnoredAny>,
    /// Which piece of the siege kit it is, if any.
    #[serde(default)]
    piece: Option<Piece>,
    abilities: Vec<Ability>,
    stats: Stats,
}

/// A piece of the siege kit (`gc_sim::siege_kit::Engine`).
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
enum Piece {
    Ram,
    Tower,
    Breaker,
}

#[derive(Deserialize)]
struct RHero {
    role: String,
    hired_at: String,
    #[serde(default = "hire_cost")]
    cost: Cost,
    per_level: Growth,
    abilities: Vec<Ability>,
    stats: Stats,
}

#[derive(Deserialize)]
struct Growth {
    hp: u16,
    melee_damage: u16,
    #[serde(default)]
    missile_damage: u16,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Worker,
    Light,
    Spear,
    Heavy,
    Ranged,
    Cavalry,
    Air,
    Artillery,
    Siege,
    Support,
    Monster,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
enum From {
    Building(String),
    Evolves(String),
    Summoned(String),
    /// A siege kit engine: an attacker's main building trains it in a Siege.
    Camp,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
enum Flag {
    Flying,
    AntiAir,
    Crystal,
    Undead,
    Burrows,
    SiegeOnly,
    FriendlyFire,
    DirectFire,
    Detector,
    Terror,
    Hatches,
    Consumed,
    BuildsOnly,
    #[serde(other)]
    Other,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Passive,
    Aura,
    Toggle,
    Active,
    Autocast,
    Order,
    Ultimate,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Ability {
    name: String,
    kind: Kind,
    effect: String,
    #[serde(default)]
    cooldown: f64,
    #[serde(default)]
    range: f64,
    #[serde(default)]
    radius: f64,
    #[serde(default)]
    duration: f64,
    /// Left out, the ability is planned: no rule does it yet.
    #[serde(default)]
    built: Option<Mark>,
}

/// A unit or hero ability's `built` mark (see `gc_bake::rosters::Built`).
#[derive(Deserialize, Clone, Copy)]
enum Mark {
    Rule,
}

#[derive(Deserialize)]
struct Stats {
    name: String,
    models: u16,
    hp_per_model: u16,
    speed: f64,
    melee_attack: u8,
    melee_defence: u8,
    melee_damage: u16,
    charge_bonus: u8,
    #[serde(default)]
    morale: u8,
    #[serde(default)]
    never_routs: bool,
    #[serde(default)]
    ranged: Option<Ranged>,
    #[serde(default)]
    mass: Mass,
    #[serde(default)]
    reach: bool,
    #[serde(default)]
    swing_room: bool,
    #[serde(default)]
    shield: bool,
}

#[derive(Deserialize)]
struct Ranged {
    range: f64,
    damage: u16,
    reload: f64,
    accuracy: u8,
}

#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mass {
    Light,
    #[default]
    Medium,
    Heavy,
}

// ---- the guide files ------------------------------------------------------

/// `data/guide/<faction>.ron`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuideFile {
    pub faction: Faction,
    pub buildings: Vec<BuildingText>,
    pub units: Vec<UnitText>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingText {
    pub name: String,
    /// One line on the build menu's tooltip: what it does, what it unlocks
    /// or trains, and when to build it.
    pub blurb: String,
    pub summary: String,
    /// (what, benefit): the main building's tier upgrade (named by the
    /// building it makes) or "Research".
    #[serde(default)]
    pub notes: Vec<(String, String)>,
    /// Two or three succinct tips on using the building, shown while it is
    /// being placed and behind the info button on its card.
    #[serde(default)]
    pub tips: Vec<TipText>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TipText {
    pub icon: Icon,
    pub text: String,
}

/// A building's tips: (picture, sentence), keyed by the building's name.
pub type TipBook = HashMap<String, Vec<(Icon, String)>>;

fn tips_of(text: &BuildingText) -> Vec<(Icon, String)> {
    text.tips.iter().map(|t| (t.icon, ascii(&t.text))).collect()
}

/// A building's blurb, keyed by the building's name.
pub type BlurbBook = HashMap<String, String>;

/// Every building's blurb, for the build menu's tooltips. Building names are
/// unique across factions (a test checks).
pub fn blurb_book() -> BlurbBook {
    let mut book = BlurbBook::new();
    for src in EMBEDDED.guides {
        let file = parse_guide(src).unwrap_or_else(|e| panic!("data/guide: {e}"));
        for b in &file.buildings {
            book.insert(b.name.clone(), ascii(&b.blurb));
        }
    }
    book
}

/// Every faction's building tips, for the game to show while placing and
/// selecting. Building names are unique across factions (a test checks).
pub fn tip_book() -> TipBook {
    let mut book = TipBook::new();
    for src in EMBEDDED.guides {
        let file = parse_guide(src).unwrap_or_else(|e| panic!("data/guide: {e}"));
        for b in &file.buildings {
            book.insert(b.name.clone(), tips_of(b));
        }
    }
    book
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitText {
    pub name: String,
    pub tagline: String,
    pub summary: String,
}

/// The sources, as text: a roster and a guide file for each faction in
/// [`Faction::ALL`] order.
pub struct Sources<'a> {
    pub rosters: [&'a str; 4],
    pub guides: [&'a str; 4],
}

/// Read a guide file.
fn parse_guide(src: &str) -> Result<GuideFile, String> {
    ron::from_str(src).map_err(|e| e.to_string())
}

/// The files compiled into the executable.
pub const EMBEDDED: Sources<'static> = Sources {
    rosters: [
        include_str!("../../../data/rosters/ember_clans.ron"),
        include_str!("../../../data/rosters/brood.ron"),
        include_str!("../../../data/rosters/choir.ron"),
        include_str!("../../../data/rosters/carrion_concord.ron"),
    ],
    guides: [
        include_str!("../../../data/guide/ember_clans.ron"),
        include_str!("../../../data/guide/brood.ron"),
        include_str!("../../../data/guide/choir.ron"),
        include_str!("../../../data/guide/carrion_concord.ron"),
    ],
};

/// The names on the faction buttons (the Choir is the Shard Choir in the
/// fiction; `Faction::name` says "Choir").
pub fn faction_label(f: Faction) -> &'static str {
    match f {
        Faction::EmberClans => "Ember Clans",
        Faction::Brood => "Brood",
        Faction::Choir => "Shard Choir",
        Faction::CarrionConcord => "Carrion Concord",
    }
}

/// The Guide's content for the game. The files are compiled in and checked
/// by tests, so a failure here means the build itself is broken.
pub fn load() -> GuideData {
    build(&EMBEDDED).unwrap_or_else(|e| panic!("guide data: {e}"))
}

/// Join rosters and guide text into a [`GuideData`].
pub fn build(src: &Sources<'_>) -> Result<GuideData, String> {
    let mut factions = Vec::new();
    let data = crate::data::load();
    let kinds: Kinds = (data.conquest_units.iter())
        .map(|u| (u.name(), gc_match::stats_of(&u.stats).kind()))
        .collect();
    let mut tiers = crate::mechanics_data::TierPrices::new();
    for (i, f) in Faction::ALL.into_iter().enumerate() {
        let roster: Roster = ron::from_str(src.rosters[i])
            .map_err(|e| format!("data/rosters/{}: {e}", faction_label(f)))?;
        let text = parse_guide(src.guides[i])
            .map_err(|e| format!("data/guide/{}: {e}", faction_label(f)))?;
        if text.faction != f {
            return Err(format!(
                "guide file {i} is for {:?}, not {f:?}",
                text.faction
            ));
        }
        tiers.push((
            f.short_name().to_string(),
            roster.tier_price(2),
            roster.tier_price(3),
        ));
        factions.push(faction_guide(f, &roster, &text, &kinds));
    }
    Ok(GuideData {
        factions,
        mechanics: crate::mechanics_data::entries(&tiers),
    })
}

// ---- formatting -----------------------------------------------------------

/// Keep to printable ASCII, which every face and the logs can show.
fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{2013}' | '\u{2014}' => '-',
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{00d7}' => 'x',
            c if (' '..='~').contains(&c) => c,
            _ => '?',
        })
        .collect()
}

pub(crate) fn num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

fn thousands(v: u32) -> String {
    let s = v.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn hire_text(h: &RHero) -> String {
    format!("{}, {HERO_RULES}", cost_text(h.cost))
}

fn cost_text(c: Cost) -> String {
    crate::buildings::price_text(u32::from(c.grub), u32::from(c.marrow))
}

pub(crate) fn tiles(v: impl Into<f64>) -> String {
    format!("{} tiles", num(v.into()))
}

/// Seconds as text: "20 s", or "5 min" when it is whole minutes (two or
/// more).
pub(crate) fn secs(v: impl Into<f64>) -> String {
    let v = v.into();
    if v >= 120.0 && v % 60.0 == 0.0 {
        format!("{} min", num(v / 60.0))
    } else {
        format!("{} s", num(v))
    }
}

fn join(names: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    names
        .into_iter()
        .map(|s| s.as_ref().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn building_flag_text(f: BuildingFlag, b: &RBuilding) -> Option<String> {
    Some(match f {
        BuildingFlag::DropOffGrub => "Grub drop-off".into(),
        BuildingFlag::DropOffMarrow => "Marrow drop-off".into(),
        BuildingFlag::PowersField => format!("Powers buildings within {} tiles", b.field),
        BuildingFlag::AntiAir => "Shoots air".into(),
        BuildingFlag::Larvae => "Holds larvae".into(),
        BuildingFlag::Veins => format!("Spreads root-veins {} tiles", b.field),
        BuildingFlag::NeedsPower => "Needs power".into(),
        BuildingFlag::Honor => "Earns Honor".into(),
        BuildingFlag::Toll => "Earns 1 Grub per 4 damage it deals".into(),
        BuildingFlag::Silences => "Tolls: silences enemy powers within 10 tiles".into(),
        BuildingFlag::Gate if b.upgrades_from.is_some() => {
            "Gatehouse: your side walks through, enemies don't; foot and archers can man its top"
                .into()
        }
        BuildingFlag::Gate => {
            "Gate: your side walks through, enemies don't; select it to set Auto, Locked or Open"
                .into()
        }
        BuildingFlag::Line if b.role == Role::Stakes => {
            "Drawn like a wall at any angle; anyone walks through at half pace, nobody charges through. Spearmen and archers can plant it free".into()
        }
        BuildingFlag::Line if b.role == Role::Barricade => {
            "Drawn like a wall at any angle; blocks walking, and troops of yours within 2 tiles take less damage".into()
        }
        BuildingFlag::Line if b.role == Role::Bank => {
            "Drawn like a wall at any angle; anyone walks over it, and from high ground to high ground it holds a flood half a tile deep off the land behind it".into()
        }
        BuildingFlag::Line if b.role == Role::Channel => {
            "Drawn like a wall at any angle; fills from a river or lake beside it or a full channel tile, and nobody crosses a full one".into()
        }
        BuildingFlag::Line if b.role == Role::Bridge => {
            "Drawn bank to bank across water along a gentle curve, three to five tiles wide ([ and ]); anyone can cross it, regiments take turns and keep to the right when friends come the other way, troops on a tile that falls drop in the river, and logs and rafts coming down jam on or strike its piers (less once braced or reinforced)".into()
        }
        BuildingFlag::Line if b.role == Role::Dam => {
            "Drawn straight across a river with a ford, three or four tiles deep ([ and ]); holds a reservoir that drowns the fords and low ground upstream; O opens the spillway for a flood downstream; it breaks if a tile over the river falls".into()
        }
        BuildingFlag::Line if b.role == Role::Ramp => {
            format!(
                "Siege attackers only: drawn from a ramp site's foot to its top, it is laid across the whole site, {} tiles wide, and built a tile at a time from the foot up; each finished tile opens the slope to anyone, and troops on a tile that falls drop to the foot, hurt",
                gc_sim::ramps::RAMP_WIDTH
            )
        }
        BuildingFlag::Line => {
            "Drawn wall: drag it out as a smooth curve, or click corners for straight sides; paid and built a tile at a time".into()
        }
        BuildingFlag::Pass => {
            "Your side walks through it; without power it drops and anyone can".into()
        }
        BuildingFlag::Grown => {
            "Grown along your root-veins, no Gnawer needed; withers off them".into()
        }
        BuildingFlag::Other => return None,
    })
}

/// A roster flag in words, or `None` for one no rule uses yet (flying,
/// anti-air, detecting, direct fire) or that an ability on the card tells
/// (terror, friendly fire): a card lists only what the battle does.
fn unit_flag_text(f: Flag) -> Option<&'static str> {
    Some(match f {
        Flag::Crystal => "Crystal",
        Flag::Undead => "Undead",
        Flag::Burrows => "Burrows",
        Flag::Hatches => "Hatches from a larva",
        Flag::Consumed => "Used up by what it builds",
        Flag::BuildsOnly => "Builds, does not gather",
        Flag::Flying
        | Flag::AntiAir
        | Flag::SiegeOnly
        | Flag::FriendlyFire
        | Flag::DirectFire
        | Flag::Detector
        | Flag::Terror
        | Flag::Other => return None,
    })
}

/// What a kind of regiment is called on a card.
pub(crate) fn fight_kind_name(kind: FightKind) -> &'static str {
    match kind {
        FightKind::Spears => "Spears",
        FightKind::Swarm => "Light foot",
        FightKind::Swords => "Heavy foot",
        FightKind::Shooters => "Shooters",
        FightKind::Horse => "Cavalry",
        FightKind::Monster => "Monsters",
        FightKind::Engine => "Artillery",
        FightKind::Other => "Heroes and workers",
    }
}

/// The names of the kinds that pass `is`, one after another.
pub(crate) fn kinds_where(is: impl Fn(FightKind) -> bool) -> String {
    join(
        FightKind::ALL
            .into_iter()
            .filter(|&k| is(k))
            .map(fight_kind_name),
    )
}

/// How a regiment fights, from the numbers the battle does use: reach,
/// charge, range and what it does to buildings.
fn how_it_fights(u: &RUnit) -> String {
    let s = &u.stats;
    if u.class == Class::Worker || u.trade.is_some() {
        return "Not a fighter: keep it out of the battle".into();
    }
    // An engine trained at a Siege's camp harms only buildings.
    if let (From::Camp, Some(piece)) = (&u.from, u.piece) {
        let range = s.ranged.as_ref().map_or(0.0, |r| r.range);
        return match piece {
            Piece::Ram => "Strikes only buildings, above all Fortified ones".into(),
            Piece::Tower => "Strikes nobody: it docks at a raised wall and puts foot on it".into(),
            Piece::Breaker => format!("Shoots only at buildings, from {} tiles", num(range)),
        };
    }
    let mut out = Vec::new();
    match &s.ranged {
        Some(r) => out.push(format!("Shoots from {} tiles", num(r.range))),
        None => out.push("Fights hand to hand".into()),
    }
    if s.reach {
        out.push("two ranks strike, and it can brace against a charge ({Slot9})".into());
    }
    // As `UnitStats::can_wedge` counts riders: fast, with a real charge.
    if s.speed >= 5.0 && s.charge_bonus >= 40 {
        out.push("charges hard, so give it room to gallop".into());
    } else if s.charge_bonus >= 30 {
        out.push("hits harder on the charge".into());
    }
    out.push(
        match u.class {
            // `Breaker::percent`, the only thing a class changes.
            Class::Siege => "breaks buildings, above all Fortified ones",
            Class::Artillery => "good against buildings",
            _ => "poor against Fortified buildings",
        }
        .into(),
    );
    if u.class == Class::Air {
        out.push("walks on the ground for now (flight is planned)".into());
    }
    out.join("; ")
}

fn role_name(r: Role) -> &'static str {
    match r {
        Role::Main => "Main building",
        Role::Outpost => "Outpost",
        Role::Housing => "Housing",
        Role::Economy => "Economy building",
        Role::Production => "Production building",
        Role::Tech => "Tech building",
        Role::Heroes => "Hero building",
        Role::Defence => "Defence",
        Role::Wall => "Wall",
        Role::Bridge => "Bridge",
        Role::Dam => "Dam",
        Role::Ramp => "Siege ramp",
        Role::Stakes => "Stakes",
        Role::Barricade => "Barricade",
        Role::Bank => "Earth bank",
        Role::Channel => "Channel",
        Role::Trap => "Trap",
        Role::Other => "Building",
    }
}

fn class_name(c: Class) -> &'static str {
    match c {
        Class::Worker => "Worker",
        Class::Light => "Light",
        Class::Spear => "Spear",
        Class::Heavy => "Heavy",
        Class::Ranged => "Ranged",
        Class::Cavalry => "Cavalry",
        Class::Air => "Air",
        Class::Artillery => "Artillery",
        Class::Siege => "Siege",
        Class::Support => "Support",
        Class::Monster => "Monster",
        Class::Other => "Other",
    }
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Passive => "Passive",
        Kind::Aura => "Aura",
        Kind::Toggle => "Toggle",
        Kind::Active => "Active",
        Kind::Autocast => "Autocast",
        Kind::Order => "Order",
        Kind::Ultimate => "Ultimate",
        Kind::Other => "Ability",
    }
}

type Facts = Vec<(String, String)>;

pub(crate) fn fact(facts: &mut Facts, label: &str, value: impl Into<String>) {
    facts.push((label.to_string(), value.into()));
}

/// The numbers of a regiment or hero, from its stats block.
fn stat_facts(facts: &mut Facts, s: &Stats, hero: bool) {
    if s.models > 1 {
        fact(
            facts,
            "Regiment",
            format!(
                "{} models, {} hp each ({} in all)",
                s.models,
                s.hp_per_model,
                thousands(u32::from(s.models) * u32::from(s.hp_per_model))
            ),
        );
    } else {
        fact(facts, "Hit points", thousands(u32::from(s.hp_per_model)));
    }
    fact(facts, "Speed", format!("{} tiles/s", num(s.speed)));
    fact(
        facts,
        "Melee",
        format!(
            "attack {}, defence {}, damage {}",
            s.melee_attack, s.melee_defence, s.melee_damage
        ),
    );
    if s.charge_bonus > 0 {
        fact(facts, "Charge bonus", format!("+{}%", s.charge_bonus));
    }
    if let Some(r) = &s.ranged {
        fact(
            facts,
            "Ranged",
            format!(
                "range {} tiles, damage {}, a volley every {}, {}% accuracy",
                num(r.range),
                r.damage,
                secs(r.reload),
                r.accuracy
            ),
        );
    }
    if s.never_routs || hero {
        fact(facts, "Morale", "Never routs");
    } else {
        let holds = match gc_sim::morale::grade_break(s.morale) {
            100 => String::new(),
            at => format!(", holds until about {at}% strength"),
        };
        fact(facts, "Morale", format!("{}{holds}", s.morale));
    }
    let mut traits = Vec::new();
    if s.mass != Mass::Medium {
        traits.push(format!("{:?} mass", s.mass));
    }
    if s.reach {
        traits.push("Reach: the second rank fights".into());
    }
    if s.swing_room {
        traits.push("Big swings need room".into());
    }
    if s.shield {
        traits.push("Can form a shield wall".into());
    }
    if !traits.is_empty() {
        fact(facts, "Weapons", join(traits));
    }
}

fn ability_cost(a: &Ability) -> String {
    let mut parts = Vec::new();
    match a.kind {
        Kind::Passive | Kind::Aura => parts.push("always on".to_string()),
        Kind::Toggle => parts.push("switched on and off".to_string()),
        Kind::Order => parts.push("a command".to_string()),
        Kind::Autocast => parts.push("fires by itself".to_string()),
        Kind::Active | Kind::Ultimate | Kind::Other => {}
    }
    if a.cooldown > 0.0 {
        parts.push(format!("cooldown {}", secs(a.cooldown)));
    }
    if a.range > 0.0 {
        parts.push(format!("range {}", tiles(a.range)));
    }
    if a.radius > 0.0 {
        parts.push(format!("radius {}", tiles(a.radius)));
    }
    if a.duration > 0.0 {
        parts.push(format!("lasts {}", secs(a.duration)));
    }
    join(parts)
}

/// The ability cards of a troop: what works first, then what is planned.
fn ability_cards(all: &[Ability], hero: bool) -> impl Iterator<Item = GuideUpgrade> + '_ {
    let built = all.iter().filter(|a| a.built.is_some());
    let planned = all.iter().filter(|a| a.built.is_none());
    built.chain(planned).map(move |a| ability_upgrade(a, hero))
}

fn ability_upgrade(a: &Ability, hero: bool) -> GuideUpgrade {
    if a.built.is_none() {
        // As the Research card says it.
        return GuideUpgrade {
            name: a.name.clone(),
            tag: "Planned".into(),
            cost: "not in the game yet".into(),
            benefit: a.effect.clone(),
            facts: Facts::new(),
        };
    }
    let mut tag = kind_name(a.kind).to_string();
    if hero && a.kind == Kind::Ultimate {
        tag.push_str(" (level 6)");
    }
    let mut facts = Vec::new();
    if hero && a.effect.contains('/') {
        fact(
            &mut facts,
            "Ranks",
            "1/2/3 in the text are the values at ranks 1, 2 and 3",
        );
    }
    GuideUpgrade {
        name: a.name.clone(),
        tag,
        cost: ability_cost(a),
        benefit: a.effect.clone(),
        facts,
    }
}

// ---- the join -------------------------------------------------------------

/// What each unit counts as for who beats whom, as the simulation says.
type Kinds<'a> = HashMap<&'a str, FightKind>;

fn faction_guide(f: Faction, r: &Roster, t: &GuideFile, kinds: &Kinds<'_>) -> FactionGuide {
    let text_b: HashMap<&str, &BuildingText> =
        t.buildings.iter().map(|b| (b.name.as_str(), b)).collect();
    let text_u: HashMap<&str, &UnitText> = t.units.iter().map(|u| (u.name.as_str(), u)).collect();
    let ctx = Ctx {
        r,
        text_u: &text_u,
        kinds,
    };
    let buildings = r
        .buildings
        .iter()
        .map(|b| ctx.building(b, text_b.get(b.name.as_str()).copied()))
        .collect();
    let mut troops: Vec<GuideEntry> = r.units.iter().map(|u| ctx.unit(u)).collect();
    troops.extend(r.heroes.iter().map(|h| ctx.hero(h)));
    troops.extend(r.siege_kit.iter().map(|u| ctx.unit(u)));
    FactionGuide {
        name: faction_label(f).to_string(),
        buildings,
        troops,
    }
}

struct Ctx<'a> {
    r: &'a Roster,
    text_u: &'a HashMap<&'a str, &'a UnitText>,
    kinds: &'a Kinds<'a>,
}

impl Ctx<'_> {
    fn tagline(&self, name: &str) -> String {
        self.text_u
            .get(name)
            .map_or_else(String::new, |u| ascii(&u.tagline))
    }

    fn main_at(&self, tier: u8) -> Option<&RBuilding> {
        self.r
            .buildings
            .iter()
            .find(|b| b.role == Role::Main && b.tier == tier)
    }

    fn trained_at(&self, building: &str) -> Vec<&RUnit> {
        self.r
            .units
            .iter()
            .filter(|u| matches!(&u.from, From::Building(b) if b == building))
            .collect()
    }

    /// A card for each level of each study done at `building`.
    fn studies<'b>(&'b self, building: &'b str) -> impl Iterator<Item = GuideUpgrade> + 'b {
        let here = self.r.research.iter().filter(move |s| s.at == building);
        here.flat_map(move |s| {
            let effect = s.effect.sim();
            s.levels.iter().zip(1u8..).map(move |(l, level)| {
                let mut facts = Facts::new();
                // The other great work: the choice between the two.
                if !effect.leveled() {
                    let other = (self.r.research.iter())
                        .find(|o| o.at == s.at && !o.effect.sim().leveled() && o.name != s.name);
                    if let Some(other) = other {
                        fact(&mut facts, "Shuts out", other.name.clone());
                    }
                }
                GuideUpgrade {
                    name: research_words::title(&s.name, effect, level),
                    tag: format!("Study, tier {}", l.tier),
                    cost: format!("{}, {}", cost_text(l.cost), secs(l.time)),
                    benefit: format!(
                        "Every regiment you have and raise: {}.",
                        research_words::effect_words(effect, level)
                    ),
                    facts,
                }
            })
        })
    }

    fn evolutions_of(&self, parent: &str) -> Vec<&RUnit> {
        self.r
            .units
            .iter()
            .filter(|u| matches!(&u.from, From::Evolves(p) if p == parent))
            .collect()
    }

    fn has_evolutions(&self) -> bool {
        self.r
            .units
            .iter()
            .any(|u| matches!(u.from, From::Evolves(_)))
    }

    fn unit_summary_facts(&self, u: &RUnit) -> Facts {
        let mut f = Facts::new();
        fact(
            &mut f,
            "Class",
            format!("{}, tier {}", class_name(u.class), u.tier),
        );
        stat_facts(&mut f, &u.stats, false);
        f
    }

    /// What reaching `tier` of the main building unlocks.
    fn unlocks(&self, tier: u8) -> (Vec<&str>, Vec<&str>) {
        let b = self
            .r
            .buildings
            .iter()
            .filter(|b| b.tier == tier && b.role != Role::Main && b.upgrades_from.is_none())
            .map(|b| b.name.as_str())
            .collect();
        let u = self
            .r
            .units
            .iter()
            .filter(|u| {
                u.tier == tier && u.class != Class::Worker && matches!(u.from, From::Building(_))
            })
            .map(|u| u.stats.name.as_str())
            .collect();
        (b, u)
    }

    fn building(&self, b: &RBuilding, text: Option<&BuildingText>) -> GuideEntry {
        let mut facts = Facts::new();
        fact(&mut facts, "Role", role_name(b.role));
        match (b.role, b.upgrades_from.as_deref(), self.main_at(b.tier)) {
            // A gatehouse goes up on its gate, as a tier on the main building.
            (r, Some(from), _) if r == Role::Main || b.flags.contains(&BuildingFlag::Gate) => {
                fact(&mut facts, "Needs", format!("An upgrade of the {from}"));
            }
            // A tower's level 2 goes up on its tower, from its tier on.
            (_, Some(from), Some(main)) => fact(
                &mut facts,
                "Needs",
                format!(
                    "An upgrade of the {from}, with the main building at tier {} ({})",
                    b.tier, main.name
                ),
            ),
            (Role::Main, None, _) => fact(&mut facts, "Needs", "You start with it"),
            (_, _, Some(main)) if b.tier > 1 => fact(
                &mut facts,
                "Needs",
                format!("Main building at tier {} ({})", b.tier, main.name),
            ),
            _ => fact(&mut facts, "Needs", "Nothing: available from the start"),
        }
        fact(&mut facts, "Cost", cost_text(b.cost));
        fact(&mut facts, "Build time", secs(b.build_time));
        fact(&mut facts, "Hit points", thousands(u32::from(b.hp)));
        fact(&mut facts, "Armour", format!("{:?}", b.armour));
        fact(
            &mut facts,
            "Size",
            format!("{} x {} tiles", b.footprint.0, b.footprint.1),
        );
        if b.supply > 0 {
            fact(&mut facts, "Supply", format!("+{}", b.supply));
        }
        let feats: Vec<String> = b
            .flags
            .iter()
            .filter_map(|&f| building_flag_text(f, b))
            .collect();
        if !feats.is_empty() {
            fact(&mut facts, "Features", join(feats));
        }
        if let Some(a) = &b.attack {
            fact(
                &mut facts,
                "Attack",
                format!(
                    "range {} tiles, {} x {} damage every {}",
                    num(a.range),
                    a.shots,
                    a.damage,
                    secs(a.reload)
                ),
            );
        }
        if let Some(t) = &b.tunes {
            let what = match t.node {
                Node::Seeps => "seeps",
                Node::Veins => "veins",
                Node::Other => "nodes",
            };
            fact(
                &mut facts,
                "Tunes",
                format!("{what} within {} tiles", t.tiles),
            );
        }
        if b.links > 0 {
            fact(
                &mut facts,
                "Links",
                format!("with its kind within {} tiles", b.links),
            );
        }

        // Links to other entries.
        let mut links = Facts::new();
        if let Some(from) = &b.upgrades_from {
            fact(&mut links, "Upgrades from", from.clone());
        }
        let next = self
            .r
            .buildings
            .iter()
            .find(|n| n.upgrades_from.as_deref() == Some(&b.name));
        if let Some(n) = next {
            fact(&mut links, "Upgrades to", n.name.clone());
        }
        let trains = self.trained_at(&b.name);
        if !trains.is_empty() {
            fact(
                &mut links,
                "Trains",
                join(trains.iter().map(|u| &u.stats.name)),
            );
        }
        let hires: Vec<&RHero> = self
            .r
            .heroes
            .iter()
            .filter(|h| h.hired_at == b.name)
            .collect();
        if !hires.is_empty() {
            fact(
                &mut links,
                "Hires",
                join(hires.iter().map(|h| &h.stats.name)),
            );
        }
        let evolves = b.role == Role::Tech && self.has_evolutions();
        if evolves {
            let kids: Vec<_> = self
                .r
                .units
                .iter()
                .filter(|u| matches!(u.from, From::Evolves(_)))
                .map(|u| u.stats.name.clone())
                .collect();
            fact(&mut links, "Evolutions", join(kids));
        }
        if b.upgrades_from.is_some() && b.role == Role::Main {
            let (bs, us) = self.unlocks(b.tier);
            if !bs.is_empty() {
                fact(&mut links, "Unlocks (buildings)", join(bs));
            }
            if !us.is_empty() {
                fact(&mut links, "Unlocks (troops)", join(us));
            }
        }
        fact(&mut links, "In the data", ascii(&b.effect));

        // Upgrades tab.
        let notes: HashMap<&str, &str> = text
            .map(|t| {
                t.notes
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        let mut upgrades = Vec::new();
        if let Some(n) = next {
            let mut uf = Facts::new();
            fact(&mut uf, "Hit points", thousands(u32::from(n.hp)));
            if n.supply > 0 {
                fact(&mut uf, "Supply cap", format!("+{}", n.supply));
            }
            fact(&mut uf, "Armour", format!("{:?}", n.armour));
            if n.role == Role::Main {
                let (bs, us) = self.unlocks(n.tier);
                if !bs.is_empty() {
                    fact(&mut uf, "Unlocks buildings", join(bs));
                }
                if !us.is_empty() {
                    fact(&mut uf, "Unlocks troops", join(us));
                }
            }
            fact(&mut uf, "In the data", ascii(&n.effect));
            upgrades.push(GuideUpgrade {
                name: n.name.clone(),
                tag: if n.flags.contains(&BuildingFlag::Gate) {
                    "Gatehouse".into()
                } else {
                    format!("Tier {} upgrade", n.tier)
                },
                cost: format!("{}, {}", cost_text(n.cost), secs(n.build_time)),
                benefit: ascii(notes.get(n.name.as_str()).copied().unwrap_or(&n.effect)),
                facts: uf,
            });
        }
        if let Some(note) = notes.get("Research") {
            upgrades.push(GuideUpgrade {
                name: "Research".into(),
                tag: "Planned".into(),
                cost: "not designed yet".into(),
                benefit: ascii(note),
                facts: Facts::new(),
            });
        }
        upgrades.extend(self.studies(&b.name));
        if evolves {
            for u in self
                .r
                .units
                .iter()
                .filter(|u| matches!(u.from, From::Evolves(_)))
            {
                upgrades.push(self.evolution(u));
            }
        }
        for u in trains {
            upgrades.push(GuideUpgrade {
                name: u.stats.name.clone(),
                tag: format!("Trains, tier {}", u.tier),
                cost: format!(
                    "{}, {}, {} supply",
                    cost_text(u.cost),
                    secs(u.train_time),
                    u.supply
                ),
                benefit: self.tagline(&u.stats.name),
                facts: self.unit_summary_facts(u),
            });
        }
        for h in hires {
            upgrades.push(self.hero_upgrade(h));
        }

        let name = b.name.clone();
        GuideEntry {
            kind: format!("{}, tier {}", role_name(b.role), b.tier),
            tag: format!("T{}", b.tier),
            summary: text.map_or_else(String::new, |t| ascii(&t.summary)),
            tips: text.map_or_else(Vec::new, tips_of),
            facts,
            links,
            upgrades,
            no_upgrades: "Nothing to upgrade or train here.".into(),
            name,
        }
    }

    fn evolution(&self, u: &RUnit) -> GuideUpgrade {
        let parent = match &u.from {
            From::Evolves(p) => p.as_str(),
            _ => "",
        };
        let mut facts = self.unit_summary_facts(u);
        fact(&mut facts, "Evolves from", parent);
        GuideUpgrade {
            name: u.stats.name.clone(),
            tag: format!("Evolution of {parent}"),
            cost: format!(
                "{}, {} in the cocoon",
                cost_text(u.cost),
                secs(u.train_time)
            ),
            benefit: self.tagline(&u.stats.name),
            facts,
        }
    }

    fn hero_upgrade(&self, h: &RHero) -> GuideUpgrade {
        let mut facts = Facts::new();
        fact(&mut facts, "Role", h.role.clone());
        fact(
            &mut facts,
            "Hit points",
            thousands(u32::from(h.stats.hp_per_model)),
        );
        fact(&mut facts, "Hire", hire_text(h));
        GuideUpgrade {
            name: h.stats.name.clone(),
            tag: "Hires, hero".into(),
            cost: format!("hired at the {}", h.hired_at),
            benefit: self.tagline(&h.stats.name),
            facts,
        }
    }

    fn unit(&self, u: &RUnit) -> GuideEntry {
        let name = u.stats.name.clone();
        let summoned = matches!(u.from, From::Summoned(_));
        let mut facts = Facts::new();
        fact(&mut facts, "Class", class_name(u.class));
        if summoned {
            fact(&mut facts, "Cost", "none: summoned, no supply");
        } else {
            fact(&mut facts, "Tier", u.tier.to_string());
            fact(&mut facts, "Cost", cost_text(u.cost));
            fact(&mut facts, "Supply", u.supply.to_string());
            let verb = if matches!(u.from, From::Evolves(_)) {
                "Cocoon time"
            } else {
                "Train time"
            };
            fact(&mut facts, verb, secs(u.train_time));
        }
        stat_facts(&mut facts, &u.stats, false);
        let flags: Vec<&str> = u.flags.iter().filter_map(|&f| unit_flag_text(f)).collect();
        if !flags.is_empty() {
            fact(&mut facts, "Traits", join(flags));
        }

        let mut links = Facts::new();
        match &u.from {
            From::Building(b) => fact(&mut links, "Trained at", b.clone()),
            From::Evolves(p) => {
                let at = self
                    .r
                    .buildings
                    .iter()
                    .find(|b| b.role == Role::Tech)
                    .map_or(String::new(), |b| format!(" (unlocked by the {})", b.name));
                fact(&mut links, "Evolves from", format!("{p}{at}"));
            }
            From::Summoned(by) => fact(&mut links, "Summoned by", by.clone()),
            From::Camp => fact(
                &mut links,
                "Trained at",
                "A main building, by attackers in a Siege",
            ),
        }
        let kids = self.evolutions_of(&name);
        if !kids.is_empty() {
            fact(
                &mut links,
                "Evolves into",
                join(kids.iter().map(|k| &k.stats.name)),
            );
        }
        fact(&mut links, "How it fights", how_it_fights(u));
        let kind = (self.kinds.get(name.as_str()).copied()).unwrap_or(FightKind::Other);
        let beaten = kinds_where(|k| kind.beats(k));
        if !beaten.is_empty() {
            let more = COUNTER_PERCENT - 100;
            fact(
                &mut links,
                "Strong against",
                format!("{beaten} (+{more}% damage)"),
            );
        }
        let beats_it = kinds_where(|k| k.beats(kind));
        if !beats_it.is_empty() {
            fact(&mut links, "Weak against", beats_it);
        }

        let mut upgrades: Vec<GuideUpgrade> = kids.iter().map(|k| self.evolution(k)).collect();
        upgrades.extend(ability_cards(&u.abilities, false));

        let tag = if summoned {
            "summon".to_string()
        } else {
            format!("T{}", u.tier)
        };
        let kind = if summoned {
            format!("Summoned {} regiment", class_name(u.class))
        } else if u.class == Class::Worker {
            format!("Worker, tier {}", u.tier)
        } else {
            format!("{} regiment, tier {}", class_name(u.class), u.tier)
        };
        GuideEntry {
            kind,
            tag,
            summary: self
                .text_u
                .get(name.as_str())
                .map_or_else(String::new, |t| ascii(&t.summary)),
            facts,
            links,
            upgrades,
            tips: Vec::new(),
            no_upgrades: "No evolutions or abilities.".into(),
            name,
        }
    }

    fn hero(&self, h: &RHero) -> GuideEntry {
        let name = h.stats.name.clone();
        let mut facts = Facts::new();
        fact(&mut facts, "Role", h.role.clone());
        fact(&mut facts, "Hired at", h.hired_at.clone());
        fact(&mut facts, "Hire", hire_text(h));
        stat_facts(&mut facts, &h.stats, true);
        let g = &h.per_level;
        let mut per = format!("+{} hp, +{} melee damage", g.hp, g.melee_damage);
        if g.missile_damage > 0 {
            per.push_str(&format!(", +{} missile damage", g.missile_damage));
        }
        fact(&mut facts, "Per level", per);
        fact(&mut facts, "Levels", HERO_LEVELS);
        fact(&mut facts, "Leads", HERO_LEADS);
        fact(&mut facts, "Shock", HERO_SHOCK_TEXT);
        fact(&mut facts, "Break out", HERO_BREAK_OUT);
        fact(&mut facts, "Revive", HERO_REVIVE);
        fact(&mut facts, "Abilities", HERO_ABILITIES);
        fact(&mut facts, "Take command", FP_ENTER);
        fact(&mut facts, "Blows, guard", FP_BLOWS);
        fact(&mut facts, "Stamina", FP_STAMINA);
        if g.missile_damage > 0 {
            fact(&mut facts, "Shooting", FP_SHOOT);
        }
        fact(&mut facts, "Army", FP_ARMY);
        fact(&mut facts, "Held, fallen", format!("{FP_HELD}. {FP_FALL}"));
        fact(&mut facts, "Online", FP_LATE);

        let mut links = Facts::new();
        fact(&mut links, "Hired at", h.hired_at.clone());
        GuideEntry {
            kind: format!("Hero, {}", h.role.to_lowercase()),
            tag: "hero".into(),
            summary: self
                .text_u
                .get(name.as_str())
                .map_or_else(String::new, |t| ascii(&t.summary)),
            facts,
            links,
            upgrades: ability_cards(&h.abilities, true).collect(),
            tips: Vec::new(),
            no_upgrades: "No abilities.".into(),
            name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hero_facts_give_the_sims_numbers() {
        use gc_sim::heroes::*;
        assert!(HERO_LEVELS.contains(&format!("1 to {MAX_LEVEL} ")));
        assert!(HERO_LEVELS.contains(&format!("within {XP_TILES} tiles")));
        assert!(HERO_LEADS.contains(&format!("within {LEAD_TILES} tiles")));
        assert!(HERO_SHOCK_TEXT.contains(&format!("struck {HERO_SHOCK} morale")));
        let pinned = gc_sim::combat::FALL_BACK_TICKS / gc_sim::TICKS_PER_SECOND as u16;
        assert!(HERO_BREAK_OUT.contains(&format!("up to {pinned} s")));
        assert_eq!(LEAD_TILES, FALL_TILES, "one radius in the text");
        let first = REVIVE_PERCENT + REVIVE_LEVEL_PERCENT;
        assert!(HERO_REVIVE.contains(&format!("{first}% of the hire")));
        assert!(HERO_REVIVE.contains(&format!("{REVIVE_LEVEL_PERCENT}% more a level")));
        use gc_sim::abilities::{RANK_LEVELS, ULTIMATE_LEVEL};
        let [a, b, c] = RANK_LEVELS;
        assert!(HERO_ABILITIES.contains(&format!("levels {a}, {b} and {c}")));
        assert!(HERO_ABILITIES.contains(&format!("opens at level {ULTIMATE_LEVEL}")));
    }

    #[test]
    fn the_first_person_rows_give_the_sims_numbers() {
        use gc_sim::steering::*;
        assert!(FP_STAMINA.contains(&format!("{} points", STAMINA_MAX / 100)));
        assert!(FP_STAMINA.contains(&format!(
            "drains {} a second",
            u32::from(SPRINT_DRAIN) * 20 / 100
        )));
        assert!(FP_STAMINA.contains(&format!("costs {}", DODGE_COST / 100)));
        assert!(FP_STAMINA.contains(&format!("waits {} s", DODGE_COOLDOWN / 20)));
        assert!(FP_STAMINA.contains(&format!("under {} walks", RECOVER / 100)));
        assert!(FP_BLOWS.contains("pace halves") && GUARD_PERCENT == 50);
        assert!(FP_SHOOT.contains(&format!("by {} points", gc_sim::steering::STEADY_ACCURACY)));
    }

    #[test]
    fn hero_rows_are_plain_ascii_and_the_ranged_ones_shoot() {
        let mut ranged = 0;
        let mut heroes = 0;
        for f in &load().factions {
            for u in f.troops.iter().filter(|u| u.tag == "hero") {
                heroes += 1;
                ranged += usize::from(u.facts.iter().any(|(l, _)| l == "Shooting"));
                for (l, v) in &u.facts {
                    assert!(
                        v.chars().all(|c| (' '..='~').contains(&c)) && v.len() <= 260,
                        "{}: row {l:?} is not plain or is too long",
                        u.name
                    );
                }
                for want in ["Take command", "Blows, guard", "Stamina", "Army", "Online"] {
                    assert!(u.facts.iter().any(|(l, _)| l == want), "{}: {want}", u.name);
                }
            }
        }
        assert_eq!(heroes, 12);
        assert_eq!(ranged, 2, "the Onmyoji and the Refractor shoot");
    }

    /// The simulation's ability table (`gc_sim::abilities`) and the
    /// rosters name the same two abilities for every hero, with the same
    /// reach, cooldown and kind.
    #[test]
    fn every_heros_abilities_are_the_simulations() {
        use gc_sim::abilities::{Aim, Kit};
        let mut seen = 0;
        for h in rosters().iter().flat_map(|r| &r.heroes) {
            let kit = Kit::named(&h.stats.name).unwrap_or_else(|| panic!("{}", h.stats.name));
            seen += 1;
            for (a, sim) in h.abilities.iter().zip(kit.abilities()) {
                let at = format!("{}: {}", h.stats.name, a.name);
                assert_eq!(a.name, sim.name, "{at}");
                assert_eq!(a.kind == Kind::Passive, sim.passive, "{at}");
                assert_eq!(a.cooldown.round() as u16, sim.cooldown_secs, "{at}");
                let range = a.range.round() as u8;
                assert_eq!(range, sim.range, "{at}: range");
                assert_eq!(sim.aim == Aim::Hero, sim.range == 0, "{at}");
                assert!(sim.short.len() <= 6, "{at}");
            }
            assert_eq!(h.abilities.len(), 2);
        }
        assert_eq!(seen, Kit::ALL.len());
    }

    /// Every regiment says how it fights from its own numbers, and what the
    /// simulation makes it strong and weak against; nothing else does.
    #[test]
    fn every_regiment_says_how_it_fights_and_whom_it_beats() {
        let d = load();
        let troop = |name: &str| {
            let mut all = d.factions.iter().flat_map(|f| &f.troops);
            all.find(|e| e.name == name).unwrap()
        };
        let yari = troop("Yari Ashigaru");
        assert_eq!(
            fact_of(&yari.links, "Strong against"),
            "Cavalry, Monsters (+50% damage)"
        );
        assert_eq!(fact_of(&yari.links, "Weak against"), "Heavy foot");
        let cart = troop("Ember Rocket Cart");
        assert!(cart.links.iter().all(|(l, _)| l != "Strong against"));
        for (f, r) in d.factions.iter().zip(rosters()) {
            let heroes = f
                .troops
                .iter()
                .filter(|e| r.heroes.iter().any(|h| h.stats.name == e.name));
            for e in f.buildings.iter().chain(heroes) {
                for (l, v) in &e.links {
                    assert!(
                        l != "Strong against" && l != "Weak against" && !v.contains("(x"),
                        "{}: {l}: {v}",
                        e.name
                    );
                }
            }
            for u in r.units.iter().chain(&r.siege_kit) {
                let e = f.troops.iter().find(|e| e.name == u.stats.name).unwrap();
                let how = fact_of(&e.links, "How it fights");
                assert!(!how.is_empty(), "{}", e.name);
                // An engine of the siege camp fights no regiment.
                let engine = matches!(u.from, From::Camp);
                assert!(!engine || !how.contains("hand to hand"), "{how}");
            }
        }
    }

    /// Whether a rule of the simulation does what the unit's ability
    /// `name` says. A new `built` mark needs a line here.
    fn has_a_rule(
        name: &str,
        u: &RUnit,
        sim: &gc_sim::ConquestUnit,
        stats: &gc_sim::UnitStats,
        evolves: bool,
    ) -> bool {
        use gc_sim::siege_kit::{Engine, KitTwist};
        use gc_sim::structures::Breaker;
        match name {
            "Gather" => sim.worker && sim.gather_percent > 0,
            "Build" | "Construct" | "Mine" => sim.worker,
            "Grow Structure" => sim.consumed,
            // The loads flow home through the veins.
            "Burrow In" => sim.burrows,
            "Metamorphosis" => evolves,
            "Trade Run" | "Strongbox" => sim.trades(),
            "Brace" | "Pike Wall" => stats.reach,
            "Formation Discipline" => stats.discipline,
            "Wedge" => stats.can_wedge(),
            "Undead" => sim.undead,
            // A time limit, set by whatever calls them.
            "Short-lived" | "Spectral" | "Spirit Flame" | "Hireling" => {
                matches!(u.from, From::Summoned(_))
            }
            "Siege Engine" => sim.breaker == Breaker::Siege,
            "Stout Frame" => stats.has(gc_sim::tricks::ENGINE),
            "Siege Tower" => sim.engine == Some(Engine::Tower),
            "Wall-breaker" => sim.engine == Some(Engine::Breaker),
            "Resonant Blows" => sim.kit_twist == KitTwist::SpreadsHalf,
            "No Bridge" => sim.kit_twist == KitTwist::Phases,
            "Acid Spit" => sim.kit_twist == KitTwist::Acid,
            "Corpse Shot" => sim.kit_twist == KitTwist::Raises,
            _ => gc_data::tricks::bit(name).is_some_and(|b| stats.tricks & b != 0),
        }
    }

    /// An ability marked `built` has a rule behind it, so the Guide can
    /// state it as fact (heroes' are checked against their kit in
    /// `every_heros_abilities_are_the_simulations`, and all are built).
    #[test]
    fn every_built_ability_has_a_rule_behind_it() {
        let data = crate::data::load();
        let sims = crate::conquest::units_of(&data);
        let stats = crate::conquest::unit_stats(&data);
        let (mut built, mut planned) = (0, 0);
        for r in rosters() {
            for u in r.units.iter().chain(&r.siege_kit) {
                let id = (data.conquest_units.iter())
                    .position(|c| c.name() == u.stats.name)
                    .unwrap_or_else(|| panic!("{}", u.stats.name));
                let evolves = sims.iter().any(|s| s.evolves_from == Some(id as u16))
                    || matches!(u.from, From::Evolves(_));
                for a in &u.abilities {
                    if a.built.is_none() {
                        planned += 1;
                        continue;
                    }
                    built += 1;
                    assert!(
                        has_a_rule(&a.name, u, &sims[id], &stats[id], evolves),
                        "{}: {} is marked built with no rule behind it",
                        u.stats.name,
                        a.name
                    );
                }
            }
            for h in &r.heroes {
                for a in &h.abilities {
                    assert!(a.built.is_some(), "{}: {}", h.stats.name, a.name);
                }
            }
        }
        eprintln!("unit abilities: {built} built, {planned} planned");
    }

    /// Abilities the design dropped (docs/44-hero-abilities.md), which no
    /// roster has and no summary may name.
    const DROPPED: [&str; 24] = [
        "Command Aura",
        "Challenge",
        "Wind Cut",
        "Wanderer",
        "Ward Talisman",
        "Divination",
        "Royal Jelly",
        "Pheromone Trail",
        "Gorge eats",
        "Grow makes",
        "Mind-Spore",
        "Hive Sight",
        "Retune",
        "Harmony",
        "Mirror Shield",
        "Lens ",
        "Silence",
        "Echo Step",
        "Hostile Takeover",
        "Bribe",
        "Corpse Explosion",
        "Last Rites",
        "Lien",
        "Collateral",
    ];

    /// A hero's summary names both of its abilities and no other: not
    /// another hero's or troop's, nor a dropped one.
    #[test]
    fn a_heros_summary_names_only_its_own_abilities() {
        let rs = rosters();
        let all: Vec<&str> = rs
            .iter()
            .flat_map(|r| {
                (r.units.iter().flat_map(|u| &u.abilities))
                    .chain(r.heroes.iter().flat_map(|h| &h.abilities))
            })
            .map(|a| a.name.as_str())
            // "Build", "Root" and such are plain words too.
            .filter(|n| n.contains(' '))
            .collect();
        let d = load();
        for (f, r) in d.factions.iter().zip(&rs) {
            for h in &r.heroes {
                let e = f.troops.iter().find(|e| e.name == h.stats.name).unwrap();
                let own: Vec<&str> = h.abilities.iter().map(|a| a.name.as_str()).collect();
                for name in &own {
                    let last = name.rsplit(' ').next().unwrap();
                    assert!(
                        e.summary.contains(name) || e.summary.contains(last),
                        "{}: the summary leaves out {name}",
                        e.name
                    );
                }
                // A summoned unit may carry its summoner's ability name.
                let mut others = all.iter().filter(|n| !own.contains(n));
                let stray = others
                    .find(|n| e.summary.contains(**n))
                    .copied()
                    .or_else(|| DROPPED.into_iter().find(|n| e.summary.contains(n)));
                assert_eq!(stray, None, "{}: {}", e.name, e.summary);
            }
        }
    }

    /// Every Mechanics entry draws inside the real Guide at the smallest
    /// window and at a big one, and scrolling to the end of its card
    /// reaches its last line.
    #[test]
    fn every_mechanics_entry_fits_the_guide_and_scrolls_to_its_end() {
        use gc_ui::guide::{Guide, GuideTab};
        use gc_ui::{Ui, UiInput};

        let data = load();
        let n = data.mechanics.len();
        assert!(n >= 21, "{n} Mechanics entries");
        let mut g = Guide::new(data.clone());
        g.select_tab(GuideTab::Mechanics);
        let mut ui = Ui::new();
        for screen in [(1280, 720), (800, 500)] {
            for i in 0..n {
                g.select(i);
                let mut text = String::new();
                for _ in 0..40 {
                    ui.begin_frame(UiInput::default(), screen);
                    g.frame(&mut ui);
                    ui.end_frame();
                    for q in ui.draw.quads.iter().filter(|q| q.ch().is_some()) {
                        assert!(
                            i32::from(q.pos[0]) + i32::from(q.size[0]) <= screen.0
                                && i32::from(q.pos[1]) + 16 <= screen.1,
                            "{}: a glyph runs off the {screen:?} screen",
                            data.mechanics[i].name
                        );
                    }
                    let mut glyphs: Vec<_> =
                        ui.draw.quads.iter().filter(|q| q.ch().is_some()).collect();
                    glyphs.sort_by_key(|q| (q.pos[1], q.pos[0]));
                    text = glyphs.iter().filter_map(|q| q.ch()).collect();
                    let before = g.scroll();
                    // The wheel over the middle of the card.
                    g.wheel(screen, (screen.0 * 3 / 4, screen.1 / 2), 5);
                    if g.scroll() == before {
                        break;
                    }
                }
                let e = &data.mechanics[i];
                let last = e.links.last().unwrap().1.split(' ').next_back().unwrap();
                assert!(
                    text.contains(last),
                    "{}: the end of its card ({last:?}) is out of reach at {screen:?}",
                    e.name
                );
                g.wheel(screen, (screen.0 * 3 / 4, screen.1 / 2), -1000);
            }
        }
    }

    fn rosters() -> Vec<Roster> {
        EMBEDDED
            .rosters
            .iter()
            .map(|s| ron::from_str(s).expect("roster parses"))
            .collect()
    }

    fn guides() -> Vec<GuideFile> {
        EMBEDDED
            .guides
            .iter()
            .map(|s| parse_guide(s).expect("guide file parses"))
            .collect()
    }

    fn dupes(names: &[&str]) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        names
            .iter()
            .filter(|n| !seen.insert(**n))
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn every_building_and_unit_has_a_guide_entry_and_nothing_is_stale() {
        for ((r, g), f) in rosters().iter().zip(guides()).zip(Faction::ALL) {
            assert_eq!(g.faction, f, "guide files are in faction order");
            let bs: Vec<&str> = r.buildings.iter().map(|b| b.name.as_str()).collect();
            let gb: Vec<&str> = g.buildings.iter().map(|b| b.name.as_str()).collect();
            let us: Vec<&str> = r
                .units
                .iter()
                .map(|u| u.stats.name.as_str())
                .chain(r.heroes.iter().map(|h| h.stats.name.as_str()))
                .chain(r.siege_kit.iter().map(|u| u.stats.name.as_str()))
                .collect();
            let gu: Vec<&str> = g.units.iter().map(|u| u.name.as_str()).collect();
            for (what, roster, guide) in [("building", &bs, &gb), ("unit", &us, &gu)] {
                for n in roster {
                    assert!(guide.contains(n), "{f:?}: no guide entry for {what} {n}");
                }
                for n in guide {
                    assert!(
                        roster.contains(n),
                        "{f:?}: guide entry {n} is not a {what} in the roster"
                    );
                }
                assert!(
                    dupes(guide).is_empty(),
                    "{f:?}: repeated {what} entries {:?}",
                    dupes(guide)
                );
            }
        }
    }

    #[test]
    fn the_tip_book_has_every_building_once() {
        let book = tip_book();
        let total: usize = rosters().iter().map(|r| r.buildings.len()).sum();
        assert_eq!(book.len(), total, "building names repeat across factions");
        for (name, tips) in &book {
            assert!(!tips.is_empty(), "{name} has no tips");
        }
        let blurbs = blurb_book();
        assert_eq!(blurbs.len(), total, "a building has no blurb");
    }

    #[test]
    fn guide_text_is_plain_ascii_and_fits() {
        for g in guides() {
            for b in &g.buildings {
                check_text(&b.name, &b.blurb, MAX_BLURB);
                check_text(&b.name, &b.summary, MAX_SUMMARY);
                assert!(
                    (2..=3).contains(&b.tips.len()),
                    "{}: wants 2 or 3 tips, has {}",
                    b.name,
                    b.tips.len()
                );
                for t in &b.tips {
                    check_text(&b.name, &t.text, MAX_TIP);
                }
                for (what, benefit) in &b.notes {
                    check_text(what, benefit, 220);
                }
            }
            for u in &g.units {
                check_text(&u.name, &u.summary, MAX_SUMMARY);
                check_text(&u.name, &u.tagline, MAX_TAGLINE);
                assert!(
                    u.summary.len() > 60 && u.tagline.len() > 10,
                    "{} is too thin",
                    u.name
                );
            }
        }
    }

    fn check_text(who: &str, text: &str, max: usize) {
        // As shown, with the default keys in place of their names.
        let text = &gc_ui::keys::fill(text);
        assert!(!text.trim().is_empty(), "{who}: empty text");
        assert!(
            text.len() <= max,
            "{who}: {} characters, at most {max}",
            text.len()
        );
        assert!(
            text.chars().all(|c| (' '..='~').contains(&c)),
            "{who}: the font draws only printable ASCII"
        );
        assert!(
            !text.contains("  ") && text == text.trim(),
            "{who}: stray spaces"
        );
    }

    #[test]
    fn notes_name_real_upgrades_and_every_tier_upgrade_has_one() {
        for ((r, g), f) in rosters().iter().zip(guides()).zip(Faction::ALL) {
            for b in &g.buildings {
                let rb = r.buildings.iter().find(|x| x.name == b.name).unwrap();
                let next = r
                    .buildings
                    .iter()
                    .find(|n| n.upgrades_from.as_deref() == Some(&rb.name));
                for (what, _) in &b.notes {
                    let ok = what == "Research" && matches!(rb.role, Role::Tech | Role::Economy)
                        || next.is_some_and(|n| &n.name == what);
                    assert!(
                        ok,
                        "{f:?}: {}'s note {what:?} names nothing it upgrades",
                        b.name
                    );
                }
                if let Some(n) = next {
                    assert!(
                        b.notes.iter().any(|(w, _)| w == &n.name),
                        "{f:?}: {} needs a benefit line for its upgrade {}",
                        b.name,
                        n.name
                    );
                }
                // Research is not designed yet (docs/21-buildings.md): any
                // building whose rules text promises it says so honestly.
                let promises = rb.effect.contains("Researches") || rb.effect.contains("research");
                assert_eq!(
                    b.notes.iter().any(|(w, _)| w == "Research"),
                    promises,
                    "{f:?}: {} research note",
                    b.name
                );
            }
        }
    }

    #[test]
    fn the_guide_joins_every_faction() {
        let d = load();
        assert_eq!(d.factions.len(), 4);
        let names: Vec<_> = d.factions.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            ["Ember Clans", "Brood", "Shard Choir", "Carrion Concord"]
        );
        let rs = rosters();
        for (f, r) in d.factions.iter().zip(&rs) {
            assert_eq!(f.buildings.len(), r.buildings.len());
            assert_eq!(
                f.troops.len(),
                r.units.len() + r.heroes.len() + r.siege_kit.len()
            );
            for e in f.buildings.iter().chain(&f.troops) {
                assert!(!e.summary.is_empty(), "{} has no summary", e.name);
                assert!(
                    !e.facts.is_empty() && !e.links.is_empty(),
                    "{} is bare",
                    e.name
                );
                for u in &e.upgrades {
                    assert!(
                        !u.benefit.is_empty(),
                        "{}: {} has no benefit line",
                        e.name,
                        u.name
                    );
                    assert!(!u.tag.is_empty() && !u.cost.is_empty());
                }
                let all = [&e.name, &e.kind, &e.tag, &e.summary, &e.no_upgrades]
                    .into_iter()
                    .cloned()
                    .chain(e.facts.iter().flat_map(|(a, b)| [a.clone(), b.clone()]))
                    .chain(e.links.iter().flat_map(|(a, b)| [a.clone(), b.clone()]))
                    .chain(e.upgrades.iter().flat_map(|u| {
                        [
                            u.name.clone(),
                            u.tag.clone(),
                            u.cost.clone(),
                            u.benefit.clone(),
                        ]
                        .into_iter()
                        .chain(u.facts.iter().flat_map(|(a, b)| [a.clone(), b.clone()]))
                    }));
                for s in all {
                    assert!(
                        s.chars().all(|c| (' '..='~').contains(&c)),
                        "{}: {s:?} has characters the font cannot draw",
                        e.name
                    );
                    assert!(!s.contains("Other"), "{}: an unknown enum in {s:?}", e.name);
                }
            }
        }
        // Counts to report: 15/10/10/11 buildings, 15/15/11/14 troops.
        let counts: Vec<_> = d
            .factions
            .iter()
            .map(|f| (f.buildings.len(), f.troops.len()))
            .collect();
        eprintln!("guide entries (buildings, troops) per faction: {counts:?}");
    }

    fn find<'a>(d: &'a GuideData, f: usize, tab_buildings: bool, name: &str) -> &'a GuideEntry {
        let fg = &d.factions[f];
        let list = if tab_buildings {
            &fg.buildings
        } else {
            &fg.troops
        };
        list.iter().find(|e| e.name == name).unwrap()
    }

    fn fact_of<'a>(rows: &'a [(String, String)], label: &str) -> &'a str {
        &rows.iter().find(|(l, _)| l == label).unwrap().1
    }

    #[test]
    fn every_study_has_a_guide_card_with_the_datas_numbers() {
        let d = load();
        let data = crate::data::load();
        for r in data.research {
            let f = usize::from(r.faction);
            let building = data.buildings[usize::from(r.building)].name();
            let title = r.name().to_string();
            let page = find(&d, f, true, building);
            let card = (page.upgrades.iter())
                .find(|u| u.name == title)
                .unwrap_or_else(|| panic!("{building}: no {title}"));
            assert_eq!(card.tag, format!("Study, tier {}", r.tier), "{title}");
            let time = secs(f64::from(r.ticks) / f64::from(gc_sim::TICKS_PER_SECOND));
            let price =
                crate::buildings::price_text(u32::from(r.cost_grub), u32::from(r.cost_marrow));
            assert_eq!(card.cost, format!("{price}, {time}"), "{title}");
        }
    }

    #[test]
    fn each_gate_guides_the_player_to_its_gatehouse() {
        let d = load();
        for (f, gate, house) in [
            (0, "Gate", "Yagura Gatehouse"),
            (3, "Iron Gate", "Gate of Debts"),
            (1, "Maw Gate", "Chitin Maw"),
        ] {
            let g = find(&d, f, true, gate);
            assert_eq!(fact_of(&g.links, "Upgrades to"), house);
            let up = g.upgrades.iter().find(|u| u.name == house).unwrap();
            assert_eq!(up.tag, "Gatehouse");
            assert!(
                up.facts
                    .iter()
                    .all(|(l, _)| !l.starts_with("Unlocks") && l != "Supply cap")
            );
            assert!(g.tips.iter().any(|(_, t)| t.contains(house)), "{gate}");
            let h = find(&d, f, true, house);
            assert_eq!(
                fact_of(&h.facts, "Needs"),
                format!("An upgrade of the {gate}")
            );
            assert_eq!(fact_of(&h.links, "Upgrades from"), gate);
            assert!(fact_of(&h.facts, "Features").starts_with("Gatehouse"));
            assert_eq!(fact_of(&h.facts, "Size"), "1 x 3 tiles");
        }
    }

    #[test]
    fn numbers_are_the_rosters_numbers() {
        let d = load();
        let hall = find(&d, 0, true, "Clan Hall");
        assert_eq!(fact_of(&hall.facts, "Cost"), "400 Grub");
        assert_eq!(fact_of(&hall.facts, "Hit points"), "3,000");
        let keep = hall
            .upgrades
            .iter()
            .find(|u| u.name == "Castle Keep")
            .unwrap();
        assert_eq!(keep.cost, "300 Grub, 100 Marrow, 60 s");
        assert_eq!(keep.tag, "Tier 2 upgrade");
        let unlocks = fact_of(&keep.facts, "Unlocks troops");
        assert!(
            unlocks.contains("Katana Samurai") && unlocks.contains("War Kite"),
            "{unlocks}"
        );
        assert!(fact_of(&keep.facts, "Unlocks buildings").contains("Stables"));
        // The Brood's Chrysalis Chamber lists the four evolutions with costs.
        let chrysalis = find(&d, 1, true, "Chrysalis Chamber");
        let evo: Vec<_> = chrysalis
            .upgrades
            .iter()
            .filter(|u| u.tag.starts_with("Evolution"))
            .collect();
        assert_eq!(evo.len(), 4);
        let spit = evo.iter().find(|u| u.name == "Spitters").unwrap();
        assert_eq!(spit.cost, "30 Grub, 15 Marrow, 15 s in the cocoon");
        // A unit.
        let yari = find(&d, 0, false, "Yari Ashigaru");
        assert_eq!(fact_of(&yari.facts, "Cost"), "120 Grub");
        assert_eq!(
            fact_of(&yari.facts, "Regiment"),
            "28 models, 9 hp each (252 in all)"
        );
        assert!(fact_of(&yari.facts, "Weapons").contains("Reach"));
        assert_eq!(fact_of(&yari.links, "Trained at"), "Dojo");
        assert!(fact_of(&yari.links, "How it fights").contains("brace against a charge"));
        assert!(
            yari.upgrades
                .iter()
                .any(|u| u.name == "Brace" && u.tag == "Toggle")
        );
        // Skitterlings evolve into Spitters and Burrowers.
        let skit = find(&d, 1, false, "Skitterlings");
        assert_eq!(fact_of(&skit.links, "Evolves into"), "Spitters, Burrowers");
        assert_eq!(
            skit.upgrades
                .iter()
                .filter(|u| u.tag.starts_with("Evolution"))
                .count(),
            2
        );
        // Heroes carry their ultimate at level 6.
        let daimyo = find(&d, 0, false, "The Daimyo");
        assert!(
            daimyo
                .upgrades
                .iter()
                .any(|u| u.tag == "Ultimate (level 6)")
        );
        assert_eq!(daimyo.upgrades.len(), 2);
        // The Granary's research is still only planned, and says so.
        let granary = find(&d, 0, true, "Granary");
        let research = granary
            .upgrades
            .iter()
            .find(|u| u.name == "Research")
            .unwrap();
        assert_eq!(research.cost, "not designed yet");
        // The Forge lists each level of each line, then the two great works.
        let forge = find(&d, 0, true, "Forge");
        assert_eq!(forge.upgrades.len(), 3 * 3 + 2);
        // A production building lists what it trains.
        let dojo = find(&d, 0, true, "Dojo");
        assert_eq!(dojo.upgrades.len(), 3);
        assert_eq!(
            fact_of(&dojo.links, "Trains"),
            "Yari Ashigaru, Yumi Ashigaru, Katana Samurai"
        );
    }

    #[test]
    fn a_missing_guide_entry_or_broken_file_is_an_error_not_a_panic() {
        let mut bad = Sources { ..EMBEDDED };
        bad.guides[0] = "(oops";
        assert!(build(&bad).is_err());
        let mut swapped = Sources { ..EMBEDDED };
        swapped.guides = [
            EMBEDDED.guides[1],
            EMBEDDED.guides[0],
            EMBEDDED.guides[2],
            EMBEDDED.guides[3],
        ];
        assert!(build(&swapped).unwrap_err().contains("is for"));
    }

    #[test]
    fn formatting_helpers() {
        assert_eq!(thousands(3000), "3,000");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1234567), "1,234,567");
        assert_eq!(num(3.0), "3");
        assert_eq!(num(2.75), "2.75");
        assert_eq!(num(0.5), "0.5");
        assert_eq!(ascii("a\u{2014}b\u{00e9}"), "a-b?");
    }
}
