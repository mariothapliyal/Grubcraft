//! Conquest matches from the lobby (docs/06-game-modes.md): the maps, the
//! unit table the simulation plays them with, the [`ConquestSetup`] every
//! machine makes alike from the lobby's settings and the baked data, and
//! the opening the host sends: each side's main building and workers at its
//! start.

use gc_data::conquest::{
    BUILDING_DROP_OFF_GRUB, BUILDING_DROP_OFF_MARROW, Class, ConquestUnitRecord, NONE,
    UNIT_BUILDS_ONLY, UNIT_BURROWS, UNIT_CONSUMED, UNIT_HATCHES, UNIT_UNDEAD,
};
use gc_data::{Faction, GameData};
use gc_fixed::{Angle, Fx, FxVec2};
use gc_map::grown::Preset;
use gc_map::{Kind, Map};
use gc_replay::ConquestRecord;
use gc_sim::Growth::{Thicket, Woods};
use gc_sim::clearing::{ClearStyle, clear_ticks};
use gc_sim::economy::{SEEP_GRUB, VEIN_MARROW};
use gc_sim::gut_fog::GutFogLevel;
use gc_sim::structures::Breaker;
use gc_sim::{
    Command, ConquestSetup, ConquestUnit, MAX_PARTIES, Meter, NodeSetup, PlayerCommand, PlayerId,
    Resource, UnitId, Victories, World,
};
use gc_ui::Settings;
use gc_ui::lobby::{
    COLORS, FogSetting, GameMode, LobbySettings, MatchStart, Slot, SlotKind, Tempo, Victory,
};
use gc_ui::omens::Omen;
use glam::Vec2;

use crate::buildings::{self, Table};

/// The Conquest map the lobby's choice `choice` names, made `tiles` on a
/// side (`gc_ui::lobby::MapSize::conquest_tiles`) from `seed`
/// (`gc_ui::lobby::conquest_map_seed`). The shipped maps come first, in
/// the order the lobby lists them (`gc_ui::lobby::CONQUEST_MAPS`), and
/// keep their own size; then the Classic Wilds maps, then grown land
/// (docs/41): each as wild as the seed picks, then plains, mixed and wild
/// land; last the launch maps (docs/47, stage 7), Hollow Lung and
/// Marrowfen, presets of grown land; past them the Siege story maps
/// (`gc_ui::lobby::SIEGE_MAPS`), which keep their own size. A choice past
/// the end (from another build's lobby or replay) gets the last story
/// map, and a
/// size the made maps don't come in the nearest they do; a
/// replay still plays on the map it stored. (Replays from before the sizes
/// were made at 768.)
#[cfg(test)]
pub fn make_map(choice: usize, tiles: u32, seed: u64) -> Map {
    make_map_noted(choice, tiles, seed).0
}

/// [`super::make_map`], and a line to tell the player if a launch map had no
/// grown land with room for this seed and is the Classic map instead
/// (the map, and so a replay of it, is the same either way).
pub fn make_map_noted(choice: usize, tiles: u32, seed: u64) -> (Map, Option<String>) {
    let shipped = gc_map::SHIPPED.len();
    let lands = gc_map::wilds::Wildness::ALL;
    let per = 1 + lands.len();
    // The launch maps (docs/47, stage 7) come last, one preset of grown
    // land each.
    let launch = Preset::LAUNCH;
    let first_launch = shipped + 2 * per;
    // The Siege story maps (docs/48) after them, each as written.
    debug_assert_eq!(first_launch + launch.len(), gc_ui::lobby::FIRST_STORY_MAP);
    if let Some(k) = choice.checked_sub(gc_ui::lobby::FIRST_STORY_MAP) {
        let (name, text) = gc_map::SIEGE_MAPS[k.min(gc_map::SIEGE_MAPS.len() - 1)];
        let def = gc_map::MapDef::parse(text)
            // The siege maps parse: gc_map's tests check every one.
            .unwrap_or_else(|e| panic!("Siege map {name}: {e:?}"));
        return (Map::from_def(&def), None);
    }
    if let Some(k) = choice.checked_sub(first_launch) {
        let range = gc_map::conquest::WILDS_TILES;
        let tiles = (tiles as i32).clamp(*range.start(), *range.end());
        let def = gc_map::grown::describe_conquest_preset(tiles, seed, lands[0], launch[k])
            .expect("the size is one the made maps come in");
        let note = gc_map::grown::fell_back(&def, launch[k]).then(|| {
            format!(
                "{} had no fitting land for this seed: Classic land instead",
                launch[k].name()
            )
        });
        return (Map::from_def(&def), note);
    }
    let Some(made) = choice.checked_sub(shipped) else {
        let def = gc_map::shipped(gc_map::SHIPPED[choice].0)
            // The shipped maps parse: gc_map's tests check every one.
            .unwrap_or_else(|| panic!("no shipped Conquest map {choice}"));
        return (Map::from_def(&def), None);
    };
    let wildness = match (made % per).checked_sub(1) {
        None => lands[(seed % lands.len() as u64) as usize],
        Some(k) => lands[k],
    };
    let range = gc_map::conquest::WILDS_TILES;
    let tiles = (tiles as i32).clamp(*range.start(), *range.end());
    let def = if made < per {
        gc_map::conquest::describe_wilds(tiles, seed, wildness)
    } else {
        gc_map::grown::describe_conquest(tiles, seed, wildness)
    };
    let def = def.expect("the size is one the made maps come in");
    (Map::from_def(&def), None)
}

/// Each of `players` players' start on `map`, in player order. With every
/// start taken, player `p` has start `p`. A six-start Wilds map with fewer
/// players spreads them round it: its starts run round the map 0 to 5
/// (north-west, north, north-east, then their turned copies south-east,
/// south, south-west), and the players take every other one where they
/// can, so two start across the map, three in a triangle and four in the
/// corners. On a four-start map (a small Wilds map's corners, or The Four
/// Teeth) two players start across the map, at starts 0 and 2.
pub fn player_starts(map: &Map, players: usize) -> Vec<(i32, i32)> {
    const SPREAD: [&[usize]; 6] = [
        &[0],
        &[0, 3],
        &[0, 2, 4],
        &[0, 2, 3, 5],
        &[0, 2, 3, 5, 1],
        &[],
    ];
    let starts = map.starts();
    if players == 0 || players >= starts.len() {
        return starts;
    }
    match starts.len() {
        6 => SPREAD[players - 1].iter().map(|&i| starts[i]).collect(),
        4 if players == 2 => vec![starts[0], starts[2]],
        _ => starts,
    }
}

/// The lobby's Conquest map choice for a shipped map's file name, or for a
/// lobby map's name with only its letters counted (`land-mixed` is
/// "Land: Mixed").
pub fn choice_of(file: &str) -> Option<usize> {
    let all: Vec<usize> = (0..gc_ui::lobby::CONQUEST_MAPS.len()).collect();
    gc_map::SHIPPED
        .iter()
        .position(|&(name, _)| name == file)
        .or_else(|| crate::by_name(&all, |i| gc_ui::lobby::CONQUEST_MAPS[i], file))
}

/// What a study's record is to the simulation.
pub fn study_of(r: &gc_data::ResearchRecord) -> gc_sim::ResearchStats {
    gc_sim::ResearchStats {
        building: r.building,
        line: r.line,
        level: r.level,
        tier: r.tier,
        cost_grub: r.cost_grub,
        cost_marrow: r.cost_marrow,
        ticks: r.ticks,
        // Loading checked it.
        effect: gc_sim::research::Effect::from_u8(r.effect).unwrap_or_default(),
    }
}

/// What a faction power record is to the simulation.
pub fn power_of(p: &gc_data::PowerRecord) -> gc_sim::PowerStats {
    use gc_data::conquest as cq;
    use gc_sim::PowerEffect;
    // Loading checked each argument's range for its effect.
    let small = u8::try_from(p.arg).unwrap_or(u8::MAX);
    gc_sim::PowerStats {
        tier: p.tier,
        cost: p.cost,
        meter: meter_of(p.meter),
        cooldown_ticks: p.cooldown_ticks,
        duration_ticks: p.duration_ticks,
        effect: match p.effect {
            cq::POWER_HASTE => PowerEffect::Haste { percent: small },
            cq::POWER_SHIFT => PowerEffect::Shift { to: p.arg },
            cq::POWER_GRANT => PowerEffect::Grant { grub: p.arg },
            cq::POWER_MARCH => PowerEffect::March { percent: small },
            cq::POWER_STEADFAST => PowerEffect::Steadfast { tiles: p.arg },
            cq::POWER_SUMMON => PowerEffect::Summon { unit: p.arg },
            cq::POWER_RAISE => PowerEffect::Raise {
                unit: p.arg,
                tiles: p.tiles,
            },
            cq::POWER_HIRE => PowerEffect::Hire {
                unit: p.arg,
                tiles: p.tiles,
            },
            cq::POWER_FORECLOSE => PowerEffect::Foreclose { tiles: p.tiles },
            _ => PowerEffect::NotBuilt,
        },
    }
}

/// What a baked `METER_*` is to the simulation (the two number them
/// alike).
fn meter_of(meter: u8) -> Meter {
    Meter::from_u8(meter).unwrap_or_default()
}

/// Faction `f`'s meter: the one its built powers are paid from (none
/// before the game builds one).
pub fn faction_meter(data: &GameData, f: Faction) -> Meter {
    (data.powers.iter())
        .find(|p| p.built() && p.faction() == f)
        .map_or(Meter::NotBuilt, |p| meter_of(p.meter))
}

/// What a Conquest unit record is to the simulation.
pub fn unit_of(u: &ConquestUnitRecord) -> ConquestUnit {
    ConquestUnit {
        breaker: match u.class() {
            Class::Siege => Breaker::Siege,
            Class::Artillery => Breaker::Artillery,
            _ => Breaker::Regiment,
        },
        worker: u.worker(),
        supply: u.supply,
        cost_grub: u.cost_grub,
        cost_marrow: u.cost_marrow,
        train_ticks: u.train_ticks,
        trained_at: (u.trained_at != NONE).then_some(u.trained_at),
        tier: u.tier,
        hatches: u.flags & UNIT_HATCHES != 0,
        consumed: u.flags & UNIT_CONSUMED != 0,
        burrows: u.worker() && u.flags & UNIT_BURROWS != 0,
        builds_only: u.worker() && u.flags & UNIT_BUILDS_ONLY != 0,
        trade_base: u.trade_base,
        trade_tenths: u.trade_tenths,
        cannot_bank: 0,
        clearing: clear_style(u.faction()),
        mans_walls: matches!(
            u.class(),
            Class::Light | Class::Spear | Class::Heavy | Class::Ranged
        ),
        gather_percent: u.gather_percent,
        evolves_from: (u.evolves_from != NONE).then_some(u.evolves_from),
        unlocked_at: (u.unlocked_at != NONE).then_some(u.unlocked_at),
        undead: u.flags & UNIT_UNDEAD != 0,
        hero: u.hero().then_some(gc_sim::heroes::HeroGrowth {
            hp: u.level_hp,
            melee: u.level_melee,
            missile: u.level_missile,
        }),
        // What it summons the table says by name (see `units_of`).
        kit: (u.hero())
            .then(|| gc_sim::abilities::Kit::named(u.name()))
            .flatten()
            .map(|kit| gc_sim::abilities::HeroKit { kit, summons: None }),
        engine: gc_sim::siege_kit::Engine::from_u8(u.piece()),
        kit_twist: gc_sim::siege_kit::KitTwist::from_u8(u.twist()),
        // What its kills raise and where it trains in a Siege the tables
        // say by its faction's buildings (see `units_of`).
        raises: None,
        camp: None,
    }
}

/// How faction `f`'s workers clear land (docs/32-changing-land.md): the
/// Ember Clans fell and haul (timber pays half again as much, rounded up),
/// the Concord burns it (twice as fast, nothing to haul, scorched ground),
/// the Choir shatters it (thicket as fast as woods, nothing to haul), and
/// the Brood's Gnawers eat it (slower, and scrub feeds them too).
pub fn clear_style(f: Faction) -> ClearStyle {
    match f {
        Faction::EmberClans => ClearStyle {
            pays: [0, 5, 8],
            // They may fell bank woods into the river (docs/39).
            fells: true,
            ..ClearStyle::STANDARD
        },
        Faction::CarrionConcord => ClearStyle {
            pace: [50; 3],
            pays: [0; 3],
            burns: true,
            fells: false,
        },
        Faction::Choir => ClearStyle {
            // Thicket in the time woods take.
            pace: [
                100,
                100,
                (clear_ticks(Woods) * 100 / clear_ticks(Thicket)) as u16,
            ],
            pays: [0; 3],
            burns: false,
            fells: false,
        },
        Faction::Brood => ClearStyle {
            pace: [150; 3],
            pays: [1, 3, 5],
            burns: false,
            fells: false,
        },
    }
}

/// The Conquest unit table of `data`: each record as [`unit_of`] has it,
/// and which drop-offs its faction's buildings lack.
pub fn units_of(data: &GameData) -> Vec<ConquestUnit> {
    let drop_offs = BUILDING_DROP_OFF_GRUB | BUILDING_DROP_OFF_MARROW;
    data.conquest_units
        .iter()
        .map(|u| {
            let has = (data.buildings.iter())
                .filter(|b| b.faction() == u.faction())
                .fold(0, |flags, b| flags | b.flags);
            let mut c = ConquestUnit {
                cannot_bank: !has & drop_offs,
                ..unit_of(u)
            };
            // An engine is trained at its faction's camps in a Siege.
            if c.engine.is_some() {
                c.camp = (data.buildings.iter())
                    .position(|b| {
                        b.faction() == u.faction()
                            && b.role() == gc_data::conquest::Role::Main
                            && b.upgrades_from == gc_data::conquest::NONE
                    })
                    .map(|b| b as gc_sim::structures::BuildingId);
            }
            // A Corpse Flinger raises what its faction's Corpse Catapult
            // raises.
            if c.kit_twist == gc_sim::siege_kit::KitTwist::Raises {
                c.raises = (data.buildings.iter())
                    .find(|b| {
                        b.faction() == u.faction() && b.quirk == gc_data::conquest::QUIRK_RAISES
                    })
                    .map(|b| b.trap_unit);
            }
            // What a hero's ability or a troop's own raises, by its name in
            // the same roster.
            let named = |name: &str| {
                (data.conquest_units.iter())
                    .position(|s| s.faction() == u.faction() && s.name() == name)
                    .map(|s| s as UnitId)
            };
            if let Some(name) = gc_sim::tricks::raises(u.stats.tricks()) {
                c.raises = named(name);
                debug_assert!(c.raises.is_some(), "no {name} for {}", u.name());
            }
            if let Some(k) = &mut c.kit {
                k.summons = k.kit.summons().and_then(named);
            }
            c
        })
        .collect()
}

/// Every Conquest unit type by id: the roster's, then the creep camps'
/// Titan-spawn (see [`crate::creeps`]), which no army buys.
pub(crate) fn unit_records<'a>(
    data: &GameData<'a>,
) -> impl Iterator<Item = &'a gc_data::UnitRecord> + use<'a> {
    (data.conquest_units.iter().map(|u| &u.stats)).chain(data.creeps)
}

/// The battle stats of every Conquest unit type, by unit type: the unit
/// table a Conquest world is made with.
#[cfg(test)]
pub(crate) fn unit_stats(data: &GameData) -> Vec<gc_sim::UnitStats> {
    unit_records(data).map(gc_match::stats_of).collect()
}

/// Grub and Marrow each faction starts with (docs/04-economy.md,
/// "Starting state"). The Clans gather fastest, so they start poorer and
/// the Concord richer, so that first armies come at about the same time
/// (docs/29, even early game).
pub fn start_stores(f: Faction) -> (u32, u32) {
    match f {
        Faction::EmberClans => (250, 0),
        Faction::CarrionConcord => (350, 0),
        Faction::Brood | Faction::Choir => (300, 0),
    }
}

/// Each lobby player's faction, in player order.
pub fn factions(start: &MatchStart) -> Vec<Faction> {
    start.players.iter().map(|s| s.faction).collect()
}

/// `--conquest MAP`: Conquest on the lobby's Conquest map `choice`, you at
/// the first start and an idle side at each of the others, the factions
/// in turn from yours so a four-player map shows all four.
pub fn quick_conquest(choice: usize, settings: &Settings, map_seed: u64) -> MatchStart {
    let lobby = LobbySettings {
        mode: GameMode::Conquest,
        map: choice,
        map_seed,
        // `GC_GUT_FOG=1`, a dev knob: heavy Gut Fog.
        gut_fog: if std::env::var_os("GC_GUT_FOG").is_some() {
            FogSetting::Heavy
        } else {
            FogSetting::Off
        },
        ..LobbySettings::default()
    };
    // `GC_FOES=same`, a dev knob: everyone plays your faction.
    let alike = std::env::var("GC_FOES").is_ok_and(|v| v == "same");
    // `GC_LEVEL=0..3`, another: the computer players' level.
    let level = std::env::var("GC_LEVEL").ok().and_then(|v| v.parse().ok());
    // A made map's size caps its players, as in the lobby.
    let players = lobby.max_players().max(2);
    let slots = (0..players)
        .map(|i| {
            let mut slot = Slot::open(i);
            slot.kind = if i == 0 {
                SlotKind::Human
            } else {
                SlotKind::Ai
            };
            slot.ai_level = level.unwrap_or(slot.ai_level);
            slot.name = if i == 0 {
                settings.player_name.clone()
            } else {
                format!("AI {}", i + 1)
            };
            slot.faction = if alike {
                settings.faction
            } else {
                Faction::ALL[(settings.faction.index() + i) % Faction::ALL.len()]
            };
            slot.color = (settings.player_color + i as u8) % COLORS;
            slot.team = i as u8;
            slot
        })
        .collect();
    MatchStart {
        settings: lobby,
        players: slots,
        local_player: 0,
        seed: None,
        id: 0,
    }
}

/// A Siege on map `choice` of its lobby list against one computer player,
/// this machine's player attacking unless `defend`.
pub fn quick_siege(choice: usize, defend: bool, settings: &Settings, map_seed: u64) -> MatchStart {
    use gc_ui::lobby::{ATTACKING_TEAM, SIEGE_MAPS};
    let mut start = quick_conquest(0, settings, map_seed);
    start.settings.mode = GameMode::Siege;
    start.settings.map = choice.min(SIEGE_MAPS.len() - 1);
    start.players.truncate(2);
    for (i, slot) in start.players.iter_mut().enumerate() {
        slot.team = if (i == 0) != defend {
            ATTACKING_TEAM
        } else {
            ATTACKING_TEAM + 1
        };
    }
    start
}

/// What a Conquest world is made with beyond its battle setup, made alike
/// on every machine from the lobby's settings, the map and the baked data:
/// the world takes its [`ConquestRecord::setup`], and the recording keeps
/// it. `factions` are the players', in player order. The tests' (the
/// game passes the lobby's living-land settings to [`plan_with`]).
#[cfg(test)]
pub fn plan(
    table: &Table,
    data: &GameData,
    map: &Map,
    factions: &[Faction],
    tempo: Tempo,
    victories: Victories,
    seed: u64,
) -> ConquestRecord {
    plan_with(
        table,
        data,
        map,
        factions,
        tempo,
        victories,
        seed,
        LandOptions::default(),
    )
}

/// The lobby's settings for the living land (docs/47, stage 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LandOptions {
    /// The Titan Events happen.
    pub titan: bool,
    pub gut_fog: GutFogLevel,
    pub omen: Option<Omen>,
}

/// None of it (the lobby's defaults are [`LandOptions::of`] its
/// settings): what scripted tests and old recordings play with.
impl Default for LandOptions {
    fn default() -> LandOptions {
        LandOptions {
            titan: false,
            gut_fog: GutFogLevel::Off,
            omen: None,
        }
    }
}

#[cfg(test)]
impl LandOptions {
    /// Titan Events on, no Gut Fog: the lobby's defaults.
    pub const TITAN: LandOptions = LandOptions {
        titan: true,
        gut_fog: GutFogLevel::Off,
        omen: None,
    };
}

impl LandOptions {
    /// The lobby's settings, under `omen`.
    pub fn of(settings: &LobbySettings, omen: Option<Omen>) -> LandOptions {
        LandOptions {
            titan: settings.titan_events,
            gut_fog: match settings.gut_fog {
                FogSetting::Off => GutFogLevel::Off,
                FogSetting::Light => GutFogLevel::Light,
                FogSetting::Heavy => GutFogLevel::Heavy,
            },
            omen,
        }
    }
}

/// [`plan`] with the lobby's living-land settings `land`.
#[allow(clippy::too_many_arguments)]
pub fn plan_with(
    table: &Table,
    data: &GameData,
    map: &Map,
    factions: &[Faction],
    tempo: Tempo,
    victories: Victories,
    seed: u64,
    mut land: LandOptions,
) -> ConquestRecord {
    crate::omens::settle(&mut land);
    let mut start = [(0, 0); MAX_PARTIES];
    let mut meters = [Meter::NotBuilt; MAX_PARTIES];
    for ((s, m), &f) in start.iter_mut().zip(&mut meters).zip(factions) {
        *s = start_stores(f);
        *m = faction_meter(data, f);
    }
    let mut camps = crate::creeps::camps_of(data, map);
    let sites = crate::creeps::sites_of(data, map, seed, land.titan, &mut camps);
    let companies = crate::creeps::companies_of(data, map, seed, &camps);
    let blooms = if land.titan {
        crate::titan_plan::blooms_of(map, &camps)
    } else {
        Vec::new()
    };
    let mut plan = ConquestRecord {
        buildings: table.stats.clone(),
        units: units_of(data),
        structures: ConquestSetup::default().structures,
        nodes: nodes_of(map),
        posts: posts_of(map),
        start,
        gather_percent: tempo.gather_percent(),
        build_percent: tempo.build_percent(),
        victories,
        heart: map
            .objects_of(Kind::Heart)
            .next()
            .map(|o| tile_centre(o.at)),
        powers: (data.powers.iter()).map(power_of).collect(),
        meters,
        research: data.research.iter().map(study_of).collect(),
        camps,
        hamlets: crate::creeps::hamlets_of(data, map),
        hires: crate::creeps::hires_of(data),
        sites,
        companies,
        titan: land.titan,
        bloodseeps: if land.titan {
            crate::titan_plan::bloodseeps_of(map, seed)
        } else {
            Vec::new()
        },
        blooms,
        shrines: crate::titan_plan::shrines_of(map),
        gut_fog: land.gut_fog,
        low: if land.gut_fog == GutFogLevel::Off {
            Vec::new()
        } else {
            crate::titan_plan::low_ground_of(map, seed)
        },
        omen: Default::default(),
        siege: None,
    };
    crate::omens::change(&mut plan, land.omen);
    plan
}

/// What the simulation plays a lobby's Victory setting for.
pub fn victories(v: Victory) -> Victories {
    Victories {
        annihilation: v.annihilation(),
        heart: v.heart(),
    }
}

/// The middle of tile `at`.
pub(crate) fn tile_centre((x, y): (i32, i32)) -> FxVec2 {
    FxVec2::from_ints(x, y) + FxVec2::new(Fx::HALF, Fx::HALF)
}

/// The map's Grub seeps and Marrow veins, in the map's order, each at its
/// tile's centre.
pub fn nodes_of(map: &Map) -> Vec<NodeSetup> {
    map.objects
        .iter()
        .filter_map(|o| {
            let (resource, amount) = match o.kind {
                Kind::GrubSeep => (Resource::Grub, SEEP_GRUB),
                Kind::MarrowVein => (Resource::Marrow, VEIN_MARROW),
                _ => return None,
            };
            Some(NodeSetup {
                resource,
                at: tile_centre(o.at),
                amount,
            })
        })
        .collect()
}

/// The map's neutral trade posts, in the map's order, each at its tile's
/// centre: its Villages, Towns and Bazaar, where Concord caravans trade at
/// full rate (`gc_sim::economy`).
pub fn posts_of(map: &Map) -> Vec<FxVec2> {
    map.objects
        .iter()
        .filter(|o| matches!(o.kind, Kind::Village | Kind::Town | Kind::Bazaar))
        .map(|o| tile_centre(o.at))
        .collect()
}

/// A footprint, `[x, y, width, depth]` in tiles.
pub(crate) type Foot = [i32; 4];

/// Whether `p` is within `margin` tiles of footprint `f`.
pub(crate) fn near(f: Foot, p: (f32, f32), margin: f32) -> bool {
    let [x, y, w, d] = f.map(|v| v as f32);
    p.0 > x - margin && p.0 < x + w + margin && p.1 > y - margin && p.1 < y + d + margin
}

fn overlaps(a: Foot, b: Foot, gap: i32) -> bool {
    a[0] < b[0] + b[2] + gap
        && b[0] < a[0] + a[2] + gap
        && a[1] < b[1] + b[3] + gap
        && b[1] < a[1] + a[3] + gap
}

/// The commands that put every side's starting buildings and workers on
/// the field: each faction's buildings and units with a start count, round
/// its start on `map` (player `p` at its start from [`player_starts`]). A
/// building that tunes nodes (the Choir's Resonators) goes where it
/// reaches the nearest node of its kind no other starting one tunes. The host sends
/// them in the match's first turn, as it does a Field Battle's armies;
/// `world` is the match's fresh world, to check the ground with. Works in
/// floats, which is safe because only the host does it.
pub fn opening(
    data: &GameData,
    table: &Table,
    map: &Map,
    world: &World,
    factions: &[Faction],
) -> Vec<PlayerCommand> {
    let starts = player_starts(map, factions.len());
    let mut out = Vec::new();
    let mut taken: Vec<Foot> = Vec::new();
    let mut tuned: Vec<(i32, i32)> = Vec::new();
    for (p, (&faction, &(sx, sy))) in factions.iter().zip(&starts).enumerate() {
        let player = p as PlayerId;
        let centre = (sx as f32 + 0.5, sy as f32 + 0.5);
        let order = |command| PlayerCommand { player, command };
        // The main building on the start, then the rest round it, nearest
        // first.
        let mut first: Option<Foot> = None;
        let mut kinds: Vec<usize> = (0..data.buildings.len())
            .filter(|&i| {
                let b = &data.buildings[i];
                b.faction() == faction && b.start_count > 0
            })
            .collect();
        kinds.sort_by_key(|&i| table.stats[i].role != gc_sim::structures::Role::Main);
        for i in kinds {
            let s = table.stats[i];
            let (w, d) = (i32::from(s.width), i32::from(s.depth));
            for _ in 0..data.buildings[i].start_count {
                let at =
                    |(x, y): (f32, f32)| buildings::tile_for(Vec2::new(x, y), s.width, s.depth);
                let fits = |t: (i32, i32)| {
                    let foot = [t.0, t.1, w, d];
                    !taken.iter().any(|&f| overlaps(f, foot, 1))
                        && world.can_build(i as u16, t, 0).is_ok()
                };
                let tuning = s.tunes.zip(first).and_then(|((resource, tiles), main)| {
                    let tile = tuning_spot(map, main, (resource, tiles), (w, d), &tuned, &fits)?;
                    // Every node it reaches is taken, not just the one it
                    // was sent for.
                    let kind = node_kind(resource);
                    tuned.extend((map.objects.iter()).filter_map(|o| {
                        (o.kind == kind && tunes_node([tile.0, tile.1, w, d], tiles, o.at))
                            .then_some(o.at)
                    }));
                    Some(tile)
                });
                let tile = match (tuning, first) {
                    (Some(tile), _) => Some(tile),
                    (None, None) => Some(at(centre)).filter(|&t| fits(t)),
                    (None, Some(main)) => ring(main, 2).find(|&t| fits(t)),
                }
                .or_else(|| ring([sx, sy, 1, 1], 2).find(|&t| fits(t)));
                let Some(tile) = tile else {
                    continue;
                };
                let foot = [tile.0, tile.1, w, d];
                taken.push(foot);
                first.get_or_insert(foot);
                out.push(order(Command::SpawnStructure {
                    building: i as u16,
                    tile: (tile.0 as i16, tile.1 as i16),
                    turn: 0,
                }));
            }
        }
        // Workers and the rest beside the main building, on the side
        // towards the nearest node, a little apart.
        let main = first.unwrap_or([sx, sy, 1, 1]);
        let mid = (
            main[0] as f32 + main[2] as f32 / 2.0,
            main[1] as f32 + main[3] as f32 / 2.0,
        );
        let toward = map
            .objects
            .iter()
            .filter(|o| matches!(o.kind, Kind::GrubSeep))
            .map(|o| (o.at.0 as f32 + 0.5 - mid.0, o.at.1 as f32 + 0.5 - mid.1))
            .min_by(|a, b| (a.0.hypot(a.1)).total_cmp(&b.0.hypot(b.1)))
            .map_or(0.0, |(dx, dy)| dy.atan2(dx));
        let radius = main[2].max(main[3]) as f32 / 2.0 + 3.0;
        let mut spots: Vec<(f32, f32)> = Vec::new();
        for (u, rec) in data.conquest_units.iter().enumerate() {
            if rec.faction() != faction {
                continue;
            }
            for _ in 0..rec.start_count {
                let spot = (0..64).find_map(|k| {
                    // Out from the side towards the node, alternating left
                    // and right of it, a ring further out each lap.
                    let lap = (k / 16) as f32;
                    let step = k % 16;
                    let turn = if step % 2 == 0 {
                        step / 2
                    } else {
                        -(step + 1) / 2
                    };
                    let angle = toward + turn as f32 * std::f32::consts::TAU / 16.0;
                    let r = radius + 2.5 * lap;
                    let p = (mid.0 + r * angle.cos(), mid.1 + r * angle.sin());
                    let fx = crate::fx_vec(Vec2::new(p.0, p.1));
                    let clear = world.nav().walkable(player, fx)
                        && !taken.iter().any(|&f| near(f, p, 1.5))
                        && spots.iter().all(|s| (s.0 - p.0).hypot(s.1 - p.1) >= 2.0);
                    clear.then_some(p)
                });
                let Some(p) = spot else {
                    continue;
                };
                spots.push(p);
                out.push(order(Command::SpawnRegiment {
                    unit: u as u16,
                    position: crate::fx_vec(Vec2::new(p.0, p.1)),
                    facing: Angle::of_vec(crate::fx_vec(Vec2::from_angle(toward))),
                }));
            }
        }
    }
    out
}

/// How far from its main building a starting building looks for a node to
/// tune, in tiles.
const TUNE_SEARCH_TILES: i32 = 24;

/// For a starting building `w` by `d` tiles that tunes `resource` nodes
/// within `tiles` of its edge: where it goes to tune the node of that kind
/// nearest main building `main` that `tuned` doesn't hold and that is
/// within [`TUNE_SEARCH_TILES`]: the spot nearest the main building of
/// those that `fits`. Worked in half tiles, in whole numbers.
fn tuning_spot(
    map: &Map,
    main: Foot,
    (resource, tiles): (Resource, u8),
    (w, d): (i32, i32),
    tuned: &[(i32, i32)],
    fits: &impl Fn((i32, i32)) -> bool,
) -> Option<(i32, i32)> {
    let kind = node_kind(resource);
    let sq = |x: i32, y: i32| i64::from(x) * i64::from(x) + i64::from(y) * i64::from(y);
    // Main building's centre, and distances from it, in half tiles.
    let mid = (2 * main[0] + main[2], 2 * main[1] + main[3]);
    let from_main = |(x, y): (i32, i32)| sq(x - mid.0, y - mid.1);
    let mut nodes: Vec<(i32, i32)> = (map.objects.iter())
        .filter(|o| o.kind == kind && !tuned.contains(&o.at))
        .map(|o| o.at)
        .filter(|&(x, y)| from_main((2 * x + 1, 2 * y + 1)) <= sq(2 * TUNE_SEARCH_TILES, 0))
        .collect();
    nodes.sort_by_key(|&(x, y)| (from_main((2 * x + 1, 2 * y + 1)), (x, y)));
    let reach = i32::from(tiles);
    nodes.into_iter().find_map(|(nx, ny)| {
        // Every corner whose footprint comes within reach of the node,
        // nearest the main building first.
        (nx - reach - w..=nx + reach + 1)
            .flat_map(|x| (ny - reach - d..=ny + reach + 1).map(move |y| (x, y)))
            .filter(|&(x, y)| tunes_node([x, y, w, d], tiles, (nx, ny)) && fits((x, y)))
            .min_by_key(|&(x, y)| (from_main((2 * x + w, 2 * y + d)), (x, y)))
    })
}

/// The map object for nodes of `resource`.
fn node_kind(resource: Resource) -> Kind {
    match resource {
        Resource::Grub => Kind::GrubSeep,
        Resource::Marrow => Kind::MarrowVein,
    }
}

/// Whether a building on footprint `foot` that tunes nodes within `tiles`
/// of its edge reaches the node on tile `node`: the sim's test, worked in
/// half tiles (a node sits at its tile's centre).
fn tunes_node([x, y, w, d]: Foot, tiles: u8, (nx, ny): (i32, i32)) -> bool {
    let point = (2 * nx + 1, 2 * ny + 1);
    let gap_x = i64::from(point.0.clamp(2 * x, 2 * (x + w)) - point.0);
    let gap_y = i64::from(point.1.clamp(2 * y, 2 * (y + d)) - point.1);
    let reach = 2 * i64::from(tiles);
    gap_x * gap_x + gap_y * gap_y <= reach * reach
}

/// Tiles round footprint `f` for a building's north-west corner, a ring
/// further out each lap, starting `gap` tiles off: candidates for the
/// opening's extra buildings.
pub(crate) fn ring(f: Foot, gap: i32) -> impl Iterator<Item = (i32, i32)> {
    let [x, y, w, d] = f;
    (0..8).flat_map(move |lap| {
        let r = gap + lap * 2;
        let (x0, y0, x1, y1) = (x - r - 2, y - r - 2, x + w + r, y + d + r);
        (x0..=x1)
            .flat_map(move |tx| [(tx, y0), (tx, y1)])
            .chain((y0 + 1..y1).flat_map(move |ty| [(x0, ty), (x1, ty)]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_sim::{Capacities, MatchSetup, TICKS_PER_SECOND, TradePost};
    use gc_ui::lobby::SHIPPED_CONQUEST_MAPS as SHIPPED_CONQUEST;

    /// The lobby's default size.
    const MEDIUM: u32 = gc_ui::lobby::MapSize::Medium.conquest_tiles();
    const LARGE: u32 = gc_ui::lobby::MapSize::Large.conquest_tiles();

    fn data() -> GameData<'static> {
        crate::data::load()
    }

    /// The clearing twists are the table in docs/32-changing-land.md, and
    /// every faction's workers carry their own.
    #[test]
    fn clearing_styles_match_the_changing_land_doc() {
        let table = [
            (Faction::EmberClans, [100, 100, 100], [0, 5, 8], false, true),
            (
                Faction::CarrionConcord,
                [50, 50, 50],
                [0, 0, 0],
                true,
                false,
            ),
            (Faction::Choir, [100, 100, 53], [0, 0, 0], false, false),
            (Faction::Brood, [150, 150, 150], [1, 3, 5], false, false),
        ];
        for (f, pace, pays, burns, fells) in table {
            let style = ClearStyle {
                pace,
                pays,
                burns,
                fells,
            };
            assert_eq!(clear_style(f), style, "{f:?}");
        }
        // The Choir's thicket takes about the time woods do.
        let choir = clear_style(Faction::Choir);
        let thicket = clear_ticks(Thicket) * choir.pace_on(Thicket);
        let woods = clear_ticks(Woods) * 100;
        assert!(
            thicket.abs_diff(woods) * 100 < woods,
            "{thicket} vs {woods}"
        );
        let data = data();
        for (record, unit) in data.conquest_units.iter().zip(units_of(&data)) {
            assert_eq!(unit.clearing, clear_style(record.faction()));
        }
    }

    /// The client's idea of a gatehouse is the simulation's: a regiment
    /// sent to one stands on a piece the client lifts to its deck and
    /// spreads along its length, with room for as many men as the sim holds.
    #[test]
    fn a_regiment_manning_a_gatehouse_stands_at_the_deck_along_its_length() {
        use crate::buildings::{GATEHOUSE_DECK, wall_slots};
        let data = data();
        let map = make_map(0, 0, 0);
        let factions = [Faction::EmberClans, Faction::EmberClans];
        let (mut world, _, table) = world_on(&map, &factions, Tempo::Standard);
        let house = (0..table.len() as u16)
            .find(|&b| table.name(b) == "Yagura Gatehouse")
            .unwrap();
        let foot = data
            .conquest_units
            .iter()
            .position(|u| {
                u.faction() == Faction::EmberClans
                    && !u.worker()
                    && matches!(u.class(), Class::Light | Class::Spear | Class::Heavy)
            })
            .expect("a foot regiment") as u16;
        let (sx, sy) = map.starts()[0];
        let tile = (-14..14)
            .flat_map(|dy| (-14..14).map(move |dx| (sx + dx, sy + dy)))
            .find(|&t| world.can_build(house, t, 0).is_ok())
            .expect("room for a gatehouse");
        let apply = |world: &mut World, command| {
            world
                .tick(&[PlayerCommand { player: 0, command }])
                .commands_applied
                == 1
        };
        assert!(apply(
            &mut world,
            Command::SpawnStructure {
                building: house,
                tile: (tile.0 as i16, tile.1 as i16),
                turn: 0,
            }
        ));
        let structure = world
            .structures()
            .unwrap()
            .iter()
            .find(|s| s.building == house)
            .unwrap()
            .handle;
        assert!(apply(
            &mut world,
            Command::SpawnRegiment {
                unit: foot,
                position: gc_fixed::FxVec2::from_ints(tile.0 - 4, tile.1 + 1),
                facing: gc_sim::scenario::NORTH,
            }
        ));
        let regiment = world.regiments.iter().last().unwrap().handle;
        assert!(apply(
            &mut world,
            Command::ManWall {
                regiment,
                structure
            }
        ));
        let up = |world: &World| world.regiments.iter().any(|r| r.on_wall);
        for _ in 0..120 * TICKS_PER_SECOND {
            if up(&world) {
                break;
            }
            world.tick(&[]);
        }
        assert!(up(&world), "it never got onto the gatehouse");
        let slots: Vec<_> = wall_slots(&world, &table, regiment).collect();
        assert_eq!(slots.len(), 1);
        let slot = slots[0];
        assert_eq!(slot.lift, GATEHOUSE_DECK);
        let held = world
            .regiments
            .iter()
            .find(|r| r.handle == regiment)
            .unwrap();
        // Room along the piece for the men the sim holds in a rank.
        assert_eq!(slot.half.length() * 2.0, f32::from(held.frontage));
    }

    /// Real use of the Stone Wall's walkway: a regiment sent to man a
    /// stretch stands on the walkway's deck, inside the wall (the side of
    /// its hall), not on top of the logs; ladders against it reach the
    /// logs' top.
    #[test]
    fn a_regiment_manning_a_stone_wall_stands_on_its_walkway_inside() {
        use crate::buildings::{Looks, WallSides, kit_piece, manned_slot};
        use crate::wall_kit::{WALKWAY_BACK, WALKWAY_DECK};
        let data = data();
        let map = make_map(0, 0, 0);
        let factions = [Faction::EmberClans, Faction::EmberClans];
        let (mut world, _, table) = world_on(&map, &factions, Tempo::Standard);
        let models = crate::models::load().unwrap();
        let looks = Looks::new(&table, &models);
        let wall = (0..table.len() as u16)
            .find(|&b| table.name(b) == "Stone Wall")
            .unwrap();
        let foot = (data.conquest_units.iter())
            .position(|u| {
                u.faction() == Faction::EmberClans
                    && !u.worker()
                    && matches!(u.class(), Class::Light | Class::Spear | Class::Heavy)
            })
            .expect("a foot regiment") as u16;
        let (sx, sy) = map.starts()[0];
        // A stretch of three tiles running east, 8 tiles south of the hall.
        let row = (0..20)
            .map(|dy| sy + 8 + dy)
            .find(|&y| (0..3).all(|dx| world.can_build(wall, (sx - 1 + dx, y), 0).is_ok()))
            .expect("room for a wall");
        let apply = |world: &mut World, command| {
            world
                .tick(&[PlayerCommand { player: 0, command }])
                .commands_applied
                == 1
        };
        // The hall, north of where the wall goes: inside is north.
        let hall = (0..table.len() as u16)
            .find(|&b| table.name(b) == "Clan Hall")
            .unwrap();
        let hall_tile = (-14..14)
            .flat_map(|dy| (-14..14).map(move |dx| (sx + dx, sy + dy)))
            .find(|&t| t.1 + 4 < row && world.can_build(hall, t, 0).is_ok())
            .expect("room for a hall");
        assert!(apply(
            &mut world,
            Command::SpawnStructure {
                building: hall,
                tile: (hall_tile.0 as i16, hall_tile.1 as i16),
                turn: 0,
            }
        ));
        for dx in 0..3 {
            assert!(apply(
                &mut world,
                Command::SpawnStructure {
                    building: wall,
                    tile: ((sx - 1 + dx) as i16, row as i16),
                    turn: 0,
                }
            ));
        }
        let structure = (world.structures().unwrap().iter())
            .find(|s| s.building == wall)
            .unwrap()
            .handle;
        assert!(apply(
            &mut world,
            Command::SpawnRegiment {
                unit: foot,
                position: gc_fixed::FxVec2::from_ints(sx, row - 4),
                facing: gc_sim::scenario::NORTH,
            }
        ));
        let regiment = world.regiments.iter().last().unwrap().handle;
        assert!(apply(
            &mut world,
            Command::ManWall {
                regiment,
                structure
            }
        ));
        let up = |world: &World| world.regiments.iter().any(|r| r.on_wall);
        for _ in 0..120 * TICKS_PER_SECOND {
            if up(&world) {
                break;
            }
            world.tick(&[]);
        }
        assert!(up(&world), "it never got onto the Stone Wall");
        let structures = world.structures().unwrap();
        let mut sides = WallSides::new(&world, &table, std::iter::empty());
        let hall_y = hall_tile.1 as f32;

        for &t in world.wall_tiles(regiment) {
            let s = structures.get(t).unwrap();
            let slot = manned_slot(
                &table,
                Some(&looks),
                &mut sides,
                &crate::wall_lines::WallLines::default(),
                &s,
            );
            let (centre, _, _) = kit_piece(&s);
            assert_eq!(slot.lift, WALKWAY_DECK);
            // Behind the logs by the walkway's depth, on the hall's side.
            assert!((slot.centre.distance(centre) - WALKWAY_BACK).abs() < 1e-4);
            assert!(
                slot.centre.y < centre.y && centre.y > hall_y,
                "{slot:?} vs {centre}"
            );
            // Well below the logs' top, which the ladders reach.
            let top = looks.top(looks.wall_kit_for(wall).unwrap().run());
            assert!(top > slot.lift + 0.5, "logs {top}, deck {}", slot.lift);
        }
    }

    /// A fresh Conquest world on `map` for `factions`, and its plan.
    fn world_on(map: &Map, factions: &[Faction], tempo: Tempo) -> (World, ConquestRecord, Table) {
        world_for(map, factions, tempo, Victories::default())
    }

    /// The same, played for `victories` (any at all means fog of war).
    fn world_for(
        map: &Map,
        factions: &[Faction],
        tempo: Tempo,
        victories: Victories,
    ) -> (World, ConquestRecord, Table) {
        let data = data();
        let table = Table::new(&data);
        let stats = unit_stats(&data);
        let nav = map.sim_nav_costs();
        let mut world = World::new(&MatchSetup {
            seed: 11,
            capacities: Capacities::default(),
            units: &stats,
            map_tiles: map.tiles,
            nav: &nav,
            teams: &[],
            ground: map.ground(),
            champions: false,
            sky: gc_sim::Sky::STILL,
            generals: true,
        });
        let plan = plan(&table, &data, map, factions, tempo, victories, 1);
        assert!(world.conquest(&plan.setup()));
        (world, plan, table)
    }

    /// On every Conquest map a Brood player's opening Hive reaches its base's
    /// two seeps and Marrow vein with its root-veins, so Gnawers burrowed
    /// there bring their loads home before any Pustule is grown.
    #[test]
    fn a_brood_hives_veins_reach_its_base_nodes() {
        let data = data();
        // Every shipped map, and a Classic and a grown map of every kind of
        // land.
        for choice in 0..gc_ui::lobby::CONQUEST_MAPS.len() {
            let map = make_map(choice, MEDIUM, 7);
            let starts = map.starts();
            let factions = vec![Faction::Brood; starts.len()];
            let (mut world, _, table) = world_on(&map, &factions, Tempo::Standard);
            let opening = opening(&data, &table, &map, &world, &factions);
            world.tick(&opening);
            for (p, &(x, y)) in starts.iter().enumerate() {
                let start = gc_fixed::FxVec2::from_ints(x, y);
                let mut nodes: Vec<_> = world.economy().unwrap().nodes().collect();
                nodes.sort_by_key(|n| (n.at - start).length_sq_raw());
                for n in &nodes[..3] {
                    assert!(
                        world.on_veins(p as PlayerId, n.at),
                        "map {choice}, player {p}: {n:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_conquest_unit_converts_and_trains_at_its_own_factions_building() {
        let data = data();
        for f in Faction::ALL {
            let workers = data
                .conquest_units
                .iter()
                .filter(|u| u.faction() == f && u.worker())
                .count();
            assert!(workers >= 1, "{f:?} has a worker type");
        }
        for u in data.conquest_units {
            let c = unit_of(u);
            if let Some(b) = c.trained_at {
                let b = &data.buildings[usize::from(b)];
                assert_eq!(
                    b.faction(),
                    u.faction(),
                    "{} trains at {}",
                    u.name(),
                    b.name()
                );
            }
            assert_eq!(c.worker, u.worker());
        }
        assert_eq!(
            unit_stats(&data).len(),
            data.conquest_units.len() + data.creeps.len()
        );
    }

    /// A Siege lists the Conquest maps, then gc_map's story maps in its
    /// order, each made as written.
    #[test]
    fn a_siege_lists_the_conquest_maps_then_the_story_maps() {
        use gc_ui::lobby::{CONQUEST_MAPS, FIRST_STORY_MAP, SIEGE_MAPS};
        assert_eq!(SIEGE_MAPS[..FIRST_STORY_MAP], CONQUEST_MAPS);
        assert_eq!(SIEGE_MAPS.len() - FIRST_STORY_MAP, gc_map::SIEGE_MAPS.len());
        for (k, &(file, _)) in gc_map::SIEGE_MAPS.iter().enumerate() {
            let def = gc_map::siege_map(file).unwrap();
            assert_eq!(SIEGE_MAPS[FIRST_STORY_MAP + k], def.name);
            let map = make_map(FIRST_STORY_MAP + k, MEDIUM, 0xabc);
            assert_eq!(map.name, def.name);
            assert!(map.siege.is_some(), "{file}");
            assert_eq!(
                gc_ui::lobby::conquest_map_tiles(FIRST_STORY_MAP + k, MEDIUM),
                0
            );
        }
    }

    /// The lobby's Conquest maps are gc_map's shipped maps, in its order,
    /// then one Classic Wilds map and one grown map for each choice of land.
    #[test]
    fn the_lobby_lists_the_shipped_maps_then_the_wilds_then_grown_land() {
        use gc_ui::lobby::{CONQUEST_MAP_PLAYERS, CONQUEST_MAPS};
        assert_eq!(gc_map::SHIPPED.len(), SHIPPED_CONQUEST);
        for (i, &(file, _)) in gc_map::SHIPPED.iter().enumerate() {
            assert_eq!(gc_map::shipped(file).unwrap().name, CONQUEST_MAPS[i]);
            assert_eq!(
                make_map(i, MEDIUM, 0).players as usize,
                CONQUEST_MAP_PLAYERS[i]
            );
            assert_eq!(choice_of(file), Some(i));
        }
        assert_eq!(choice_of("land-mixed"), Some(SHIPPED_CONQUEST + 6));
        assert_eq!(choice_of("Classic: Wild"), Some(SHIPPED_CONQUEST + 3));
        assert_eq!(choice_of("nowhere"), None);
        let lands = gc_map::wilds::Wildness::ALL;
        assert_eq!(CONQUEST_MAPS[SHIPPED_CONQUEST], "Classic: Random");
        for (k, land) in lands.iter().enumerate() {
            let name = format!("Classic: {}", land.name());
            assert_eq!(CONQUEST_MAPS[SHIPPED_CONQUEST + 1 + k], name);
        }
        let grown = SHIPPED_CONQUEST + 1 + lands.len();
        assert_eq!(CONQUEST_MAPS[grown], "Land: Random");
        for (k, land) in lands.iter().enumerate() {
            let name = format!("Land: {}", land.name());
            assert_eq!(CONQUEST_MAPS[grown + 1 + k], name);
        }
        // Then the launch maps, always appended (a replay stores the index).
        assert_eq!(CONQUEST_MAPS[grown + 1 + lands.len()], "Hollow Lung");
        assert_eq!(CONQUEST_MAPS[grown + 2 + lands.len()], "Marrowfen");
        assert_eq!(CONQUEST_MAPS.len(), grown + 3 + lands.len());
        assert_eq!(gc_ui::lobby::DEFAULT_CONQUEST_MAP, grown);
        // Classic choices make Classic land, the rest grown land.
        assert!(make_map(SHIPPED_CONQUEST + 1, MEDIUM, 5).habitat.is_empty());
        assert!(!make_map(grown + 1, MEDIUM, 5).habitat.is_empty());
        assert_eq!(CONQUEST_MAP_PLAYERS.len(), CONQUEST_MAPS.len());
        // A Wilds map has six starts at every size, made at the size
        // asked; a choice past the end gets the last, and a size the
        // Wilds don't come in the nearest they do.
        // (The grown land "Land: Wild": the last of that name in the lobby.)
        let land_wild = CONQUEST_MAPS
            .iter()
            .rposition(|name| *name == "Land: Wild")
            .unwrap();
        for size in gc_ui::lobby::MapSize::ALL {
            let tiles = size.conquest_tiles();
            let wild = make_map(land_wild, tiles, 5);
            let starts = if size == gc_ui::lobby::MapSize::Large {
                6
            } else {
                4
            };
            assert_eq!((wild.players, wild.tiles), (starts, tiles));
            assert!(wild.is_conquest());
        }
        // Past the Conquest maps come the Siege story maps; past them, the
        // last of those.
        let last = make_map(gc_ui::lobby::SIEGE_MAPS.len() - 1, MEDIUM, 5).hash();
        assert_eq!(make_map(99, MEDIUM, 5).hash(), last, "never panics");
        assert_eq!(make_map(SHIPPED_CONQUEST, 100, 5).tiles, 320);
        // Replays from before the sizes were on 768-tile maps.
        assert_eq!(make_map(SHIPPED_CONQUEST, 768, 5).tiles, 768);
        // A shipped map keeps its size.
        assert_eq!(make_map(1, MEDIUM, 0).tiles, 256);
    }

    /// A replay stores a launch map's index (a byte), the size and the seed,
    /// and is drawn on the map they make again: the same map each time, a
    /// preset of grown land with its own Heart and Shrines, whatever the
    /// map's number in the lobby's list.
    #[test]
    fn a_replay_redraws_a_launch_map_from_its_stored_choice() {
        // The lobby's names and blurbs are the presets'.
        let first = gc_ui::lobby::CONQUEST_MAPS.len() - Preset::LAUNCH.len();
        for (k, preset) in Preset::LAUNCH.into_iter().enumerate() {
            assert_eq!(gc_ui::lobby::CONQUEST_MAPS[first + k], preset.name());
            assert_eq!(
                gc_ui::lobby::conquest_map_blurb(first + k),
                Some(preset.blurb())
            );
            let choice = choice_of(&preset.name().replace(' ', "-")).unwrap();
            assert_eq!(choice, first + k);
            let map = make_map(choice, MEDIUM, 0xabc);
            // What a recording keeps: the choice as a byte, the tiles and
            // the seed (`conquest_map_tiles`, `conquest_map_seed`).
            let again = make_map(
                usize::from(u8::try_from(choice).unwrap()),
                gc_ui::lobby::conquest_map_tiles(choice, MEDIUM),
                gc_ui::lobby::conquest_map_seed(choice, 0xabc),
            );
            assert_eq!(map.hash(), again.hash(), "{}", preset.name());
            assert!(map.is_conquest() && !map.habitat.is_empty());
            assert_eq!(map.tiles, MEDIUM);
            let shrines = map.objects_of(Kind::Shrine).count();
            if preset.rim_shrines() {
                assert_eq!(shrines, 4, "{}", preset.name());
            }
        }
    }

    /// Fewer players than a Wilds map's six starts are spread round it;
    /// a full map, or a map with fewer starts, keeps the map's order.
    #[test]
    fn players_are_spread_round_the_map() {
        let wild = make_map(SHIPPED_CONQUEST, LARGE, 9);
        let starts = wild.starts();
        assert_eq!(player_starts(&wild, 6), starts);
        assert_eq!(player_starts(&wild, 2), vec![starts[0], starts[3]]);
        assert_eq!(
            player_starts(&wild, 3),
            vec![starts[0], starts[2], starts[4]]
        );
        assert_eq!(
            player_starts(&wild, 4),
            vec![starts[0], starts[2], starts[3], starts[5]]
        );
        let teeth = make_map(1, 0, 0);
        let corners = teeth.starts();
        assert_eq!(player_starts(&teeth, 2), vec![corners[0], corners[2]]);
        assert_eq!(player_starts(&teeth, 4), corners);
        // A Small Wilds map has the four corners: two start across it.
        let small = make_map(SHIPPED_CONQUEST, 320, 9);
        let corners = small.starts();
        assert_eq!(corners.len(), 4);
        let across = player_starts(&small, 2);
        assert_eq!(across, vec![corners[0], corners[2]]);
        assert_eq!(across[0].0 + across[1].0, 320 - 1);
    }

    #[test]
    fn ribcage_pass_has_two_starts_each_with_its_seeps_and_vein() {
        let map = make_map(0, 0, 0);
        assert_eq!(map.players, 2);
        assert_eq!(map.starts().len(), 2);
        assert_eq!(make_map(1, 0, 0).starts().len(), 4);
        let nodes = nodes_of(&map);
        for (sx, sy) in map.starts() {
            let near = |r: Resource| {
                nodes
                    .iter()
                    .filter(|n| n.resource == r)
                    .filter(|n| {
                        let (x, y) = (
                            crate::fx_to_f32(n.at.x) - sx as f32,
                            crate::fx_to_f32(n.at.y) - sy as f32,
                        );
                        x.hypot(y) < 20.0
                    })
                    .count()
            };
            assert!(near(Resource::Grub) >= 2, "two seeps by ({sx}, {sy})");
            assert!(near(Resource::Marrow) >= 1, "a vein by ({sx}, {sy})");
        }
    }

    #[test]
    fn every_faction_opens_with_its_hall_workers_and_stores() {
        let data = data();
        let map = make_map(1, 0, 0);
        let factions = Faction::ALL;
        let (mut world, _, table) = world_on(&map, &factions, Tempo::Standard);
        let opening = opening(&data, &table, &map, &world, &factions);
        let stats = world.tick(&opening);
        assert_eq!(
            stats.commands_applied as usize,
            opening.len(),
            "every command applies"
        );
        for (p, &f) in factions.iter().enumerate() {
            let p = p as PlayerId;
            let s = world.structures().unwrap();
            let mains = s
                .iter()
                .filter(|v| {
                    v.owner == p
                        && table.stats[usize::from(v.building)].role
                            == gc_sim::structures::Role::Main
                })
                .count();
            assert_eq!(mains, 1, "{f:?} has its main building");
            let buildings: usize = data
                .buildings
                .iter()
                .filter(|b| b.faction() == f)
                .map(|b| usize::from(b.start_count))
                .sum();
            assert_eq!(
                s.iter().filter(|v| v.owner == p).count(),
                buildings,
                "{f:?}"
            );
            let units: usize = data
                .conquest_units
                .iter()
                .filter(|u| u.faction() == f)
                .map(|u| usize::from(u.start_count))
                .sum();
            assert_eq!(
                world.regiments.iter().filter(|r| r.owner == p).count(),
                units,
                "{f:?}"
            );
            let bank = world.bank(p).unwrap();
            assert_eq!((bank.grub, bank.marrow), start_stores(f), "{f:?}");
            assert!(bank.supply_cap > 0, "{f:?}'s hall gives supply");
        }
    }

    #[test]
    fn workers_stand_idle_until_they_gather() {
        let data = data();
        let map = make_map(0, 0, 0);
        let factions = [Faction::EmberClans, Faction::CarrionConcord];
        let (mut world, _, table) = world_on(&map, &factions, Tempo::Standard);
        let opening = opening(&data, &table, &map, &world, &factions);
        world.tick(&opening);
        let idle: Vec<_> = world.idle_workers(0).collect();
        let workers = data
            .conquest_units
            .iter()
            .filter(|u| u.faction() == Faction::EmberClans && u.worker())
            .map(|u| usize::from(u.start_count))
            .sum();
        assert_eq!(idle.len(), workers);
        let node = world
            .economy()
            .unwrap()
            .nodes()
            .find(|n| n.resource == Resource::Grub)
            .unwrap()
            .index;
        world.tick(&[PlayerCommand {
            player: 0,
            command: Command::Gather {
                regiment: idle[0],
                node,
            },
        }]);
        let now: Vec<_> = world.idle_workers(0).collect();
        assert_eq!(now.len(), workers - 1);
        assert!(!now.contains(&idle[0]));

        // Each says what it is at; the one with nothing to do says so.
        use crate::hud::order_shown;
        use gc_sim::Doing;
        use gc_ui::orders::Order;
        for doing in [Doing::Holding, Doing::Marching] {
            assert_eq!(order_shown(&world, idle[0], doing), Order::GatheringGrub);
        }
        assert_eq!(order_shown(&world, idle[1], Doing::Holding), Order::Idle);
        assert_eq!(
            order_shown(&world, idle[0], Doing::Fighting),
            Order::Fighting
        );
        assert_eq!(
            order_shown(&world, idle[1], Doing::Marching),
            Order::Marching
        );
    }

    /// The map's Villages, Towns and Bazaar are the trade posts, at their
    /// tile centres in the map's order; the simulation gets them whole,
    /// and every start has a hamlet within a caravan's reach (docs/03).
    #[test]
    fn the_maps_villages_are_the_trade_posts() {
        let grown = gc_ui::lobby::DEFAULT_CONQUEST_MAP;
        for choice in [0, 1, SHIPPED_CONQUEST + 1, grown, grown + 3] {
            let map = make_map(choice, MEDIUM, 3);
            let posts = posts_of(&map);
            let want: Vec<_> = map
                .objects
                .iter()
                .filter(|o| matches!(o.kind, Kind::Village | Kind::Town | Kind::Bazaar))
                .map(|o| tile_centre(o.at))
                .collect();
            assert_eq!(posts, want, "map {choice}");
            let (world, plan, _) = world_on(&map, &[Faction::CarrionConcord], Tempo::Standard);
            assert_eq!(plan.posts, posts);
            assert_eq!(world.trade_posts(), &posts[..]);
            for (sx, sy) in map.starts() {
                let near = posts.iter().any(|p| {
                    let (x, y) = (
                        crate::fx_to_f32(p.x) - sx as f32,
                        crate::fx_to_f32(p.y) - sy as f32,
                    );
                    x.hypot(y) <= 110.0
                });
                assert!(near, "map {choice}: a hamlet within reach of ({sx}, {sy})");
            }
        }
    }

    /// A Concord caravan sent to a hamlet from the opening brings Grub
    /// home; a Clans worker can't trade, and a post that isn't one is
    /// refused.
    #[test]
    fn a_concord_caravan_sent_to_a_hamlet_brings_grub_home() {
        let data = data();
        let map = make_map(0, 0, 0);
        let factions = [Faction::EmberClans, Faction::CarrionConcord];
        let (mut world, _, table) = world_on(&map, &factions, Tempo::Standard);
        let opening = opening(&data, &table, &map, &world, &factions);
        world.tick(&opening);
        let caravan = world.idle_traders(1).next().expect("a Concord caravan");
        assert!(world.trades(caravan));
        let hand = world.idle_workers(0).next().unwrap();
        assert!(!world.trades(hand));
        let (sx, sy) = player_starts(&map, 2)[1];
        let nearest = (0..world.trade_posts().len())
            .min_by_key(|&i| {
                let p = world.trade_posts()[i];
                let (dx, dy) = (p.x.floor_int() - sx, p.y.floor_int() - sy);
                dx * dx + dy * dy
            })
            .unwrap();
        let post = TradePost::Hamlet(nearest as u16);
        assert!(world.is_trade_post(1, post));
        let trade = |player, regiment, post| PlayerCommand {
            player,
            command: Command::Trade { regiment, post },
        };
        let stats = world.tick(&[
            trade(0, hand, post),
            trade(1, caravan, TradePost::Hamlet(999)),
        ]);
        assert_eq!(stats.commands_rejected, 2);
        let stats = world.tick(&[trade(1, caravan, post)]);
        assert_eq!(stats.commands_rejected, 0);
        assert_eq!(world.trades_at(caravan), Some(post));
        let before = world.bank(1).unwrap().grub;
        for _ in 0..(150 * TICKS_PER_SECOND) {
            world.tick(&[]);
        }
        assert!(
            world.bank(1).unwrap().grub > before,
            "its caravan brought Grub home: {before} then {}",
            world.bank(1).unwrap().grub
        );
    }

    /// `--conquest four_teeth` seats four sides, one of each faction, as
    /// a lobby would.
    #[test]
    fn a_quick_conquest_start_is_a_lobby_conquest_start() {
        let start = quick_conquest(1, &Settings::default(), 7);
        assert_eq!(start.settings.mode, GameMode::Conquest);
        assert_eq!(start.settings.map_name(), "The Four Teeth");
        assert_eq!(start.players.len(), 4);
        assert!(start.players.len() <= start.settings.max_players());
        let mut factions = factions(&start);
        factions.sort_by_key(|&f| f as u8);
        assert_eq!(factions, Faction::ALL);
    }

    #[test]
    fn tempo_sets_the_rates() {
        let map = make_map(0, 0, 0);
        let (_, plan, _) = world_on(&map, &[Faction::EmberClans, Faction::Brood], Tempo::Swift);
        let s = plan.setup();
        assert_eq!((s.gather_percent, s.build_percent), (150, 75));
        assert_eq!(s.nodes.len(), nodes_of(&map).len());
        assert!(s.nodes.len() >= 6);
    }

    #[test]
    fn every_conquest_map_has_its_heart_in_the_middle() {
        // The shipped maps, one Classic map and one grown map (each kind is
        // made the same way).
        let grown = gc_ui::lobby::DEFAULT_CONQUEST_MAP;
        for choice in (0..=SHIPPED_CONQUEST).chain([grown]) {
            let map = make_map(choice, MEDIUM, 3);
            let both = Victories::BOTH;
            let data = data();
            let plan = plan(&Table::new(&data), &data, &map, &[], Tempo::Epic, both, 1);
            let at = plan.heart.expect("a Heart");
            let middle = map.tiles as i32 / 2;
            assert!((at.x.floor_int() - middle).abs() <= 2, "{at:?}");
            assert!((at.y.floor_int() - middle).abs() <= 2, "{at:?}");
            assert_eq!(plan.victories, both);
        }
    }

    /// What moves on the Brood's root-veins is drawn: flow along a worked
    /// node on the veins and a cut-off mark on one off them.
    #[test]
    fn flow_and_cuts_are_drawn_on_the_root_veins() {
        let data = data();
        let map = make_map(0, 0, 0);
        let factions = [Faction::Brood, Faction::Brood];
        let (mut world, _, table) = world_on(&map, &factions, Tempo::Standard);
        let opening = opening(&data, &table, &map, &world, &factions);
        world.tick(&opening);
        let team = |p: PlayerId| if p == 0 { [200, 50, 50] } else { [50, 50, 200] };
        let draw = |world: &World| {
            let mut out = Vec::new();
            buildings::push_veins(world, 0, false, true, team, &mut out);
            out
        };
        // Boxes lying within `r` tiles of `at`.
        let near = |out: &[gc_render::BoxInstance], at: gc_fixed::FxVec2, r: f32| {
            let at = crate::from_fx_vec(at);
            out.iter()
                .filter(|b| (glam::Vec2::from(b.pos) - at).length() <= r)
                .count()
        };

        // The veins themselves are the ground's, so nothing is drawn until
        // workers work a node.
        assert!(draw(&world).is_empty());

        // A Gnawer burrowed at a seep on the veins sends flow home (none
        // while it walks there); at one off them, the seep is marked cut
        // off.
        let gnawer = world
            .regiments
            .iter()
            .find(|r| r.owner == 0 && world.burrows(r.handle))
            .expect("a Gnawer")
            .handle;
        let seeps: Vec<_> = world
            .economy()
            .unwrap()
            .nodes()
            .filter(|n| n.resource == Resource::Grub)
            .collect();
        let on = seeps.iter().find(|n| world.on_veins(0, n.at)).unwrap();
        let off = seeps.iter().find(|n| !world.on_veins(0, n.at)).unwrap();
        let work = |world: &mut World, node: u16| {
            world.tick(&[PlayerCommand {
                player: 0,
                command: Command::Gather {
                    regiment: gnawer,
                    node,
                },
            }]);
            assert_eq!(world.gathers_at(gnawer), Some(node));
            // Flow shows only once it is burrowed in at the node.
            for _ in 0..120 * gc_sim::TICKS_PER_SECOND {
                if world.burrowed_at(gnawer) == Some(node) {
                    return;
                }
                world.tick(&[]);
            }
            panic!("the Gnawer never reached node {node}");
        };
        work(&mut world, on.index);
        let flowing = draw(&world);
        assert!(near(&flowing, on.at, 2.0) > 0);
        work(&mut world, off.index);
        let cut = draw(&world);
        let marks = |out: &[gc_render::BoxInstance]| {
            out.iter().filter(|b| b.size == [0.25, 0.1, 1.5]).count()
        };
        assert_eq!(marks(&flowing), 0);
        assert_eq!(marks(&cut), 2, "a cross on the cut-off seep");
        assert!(near(&cut, off.at, 0.1) >= 2);
    }

    /// The Brood's land is drawn from the buildings a side is shown (all of
    /// them with `reveal_all`): none of an enemy's before its Hive is seen.
    #[test]
    fn land_comes_only_from_the_buildings_a_side_is_shown() {
        let data = data();
        let map = make_map(0, 0, 0);
        let factions = [Faction::Brood, Faction::Brood];
        let (mut world, _, table) = world_on(&map, &factions, Tempo::Standard);
        let opening = opening(&data, &table, &map, &world, &factions);
        world.tick(&opening);
        let hive = |p: PlayerId| world.veins().find(|v| v.owner == p).expect("a Hive");
        let (mine, theirs) = (hive(0), hive(1));
        let at = |v: &gc_sim::veins::VeinView| crate::from_fx_vec(v.at);
        let seen = |p: PlayerId| {
            let s = world.structures().unwrap().get(hive(p).building).unwrap();
            s.seen_by(0)
        };
        assert!(seen(0), "you see your own Hive");
        let plain = crate::land::sources(&world, buildings::shown_to(&table, 0, false), &table);
        assert!(plain.iter().any(|s| s.centre == at(&mine)));
        assert_eq!(
            plain.iter().any(|s| s.centre == at(&theirs)),
            seen(1),
            "no land in the fog"
        );
        let all = crate::land::sources(&world, buildings::shown_to(&table, 0, true), &table);
        assert!(all.iter().any(|s| s.centre == at(&theirs)));
        assert!(all.len() > plain.len() || seen(1));
    }

    /// An enemy's building stays as the viewer last saw it, and so does the
    /// land round it: while it goes on being built up, and once it has
    /// fallen, till the viewer sees the spot again.
    #[test]
    fn a_building_out_of_sight_stays_as_last_seen_even_once_it_falls() {
        use gc_sim::{Command, gates::GateMode};
        let data = data();
        let map = make_map(0, 0, 0);
        let factions = [Faction::EmberClans, Faction::EmberClans];
        let fog = Victories {
            annihilation: true,
            heart: false,
        };
        let (mut world, _, table) = world_for(&map, &factions, Tempo::Standard, fog);
        world.tick(&opening(&data, &table, &map, &world, &factions));
        let is_main = |s: &gc_sim::StructureView| {
            s.owner == 1
                && table.stats[usize::from(s.building)].role == gc_sim::structures::Role::Main
        };
        let hall = world.structures().unwrap().iter().find(is_main).unwrap();
        let order = |world: &mut World, player, command| {
            let done = world.tick(&[PlayerCommand { player, command }]);
            assert_eq!(done.commands_applied, 1, "{command:?}");
        };
        let run = |world: &mut World, ticks| (0..ticks).for_each(|_| _ = world.tick(&[]));
        let gate = (0..table.len() as gc_sim::BuildingId).find(|&b| table.is_gate(b));
        let tile = (hall.tile.0 as i16 - 8, hall.tile.1 as i16);
        let put = Command::SpawnStructure {
            building: gate.unwrap(),
            tile,
            turn: 0,
        };
        order(&mut world, 1, put);
        let gate = (world.structures().unwrap().iter())
            .find(|s| s.gate.is_some())
            .unwrap()
            .handle;
        let known = std::cell::RefCell::new(crate::known::Known::default());
        let mut land = crate::land::LandView::default();
        let mut look = |world: &World| {
            let mut known = known.borrow_mut();
            known.look(world, &table, 0, false);
            let spread = land.remembered(world, &known, &table);
            assert_eq!(
                known.covers(buildings::centre_of(hall.tile, 1, 1)),
                known.get(hall.handle).is_some()
            );
            assert_eq!(
                spread.iter().any(|s| s.of == hall.handle),
                known.get(hall.handle).is_some(),
                "the land goes with the building"
            );
            known.get(hall.handle)
        };
        assert_eq!(look(&world), None, "not seen yet");
        let at = gc_fixed::FxVec2::from_ints(hall.tile.0 - 6, hall.tile.1 - 6);
        let come = Command::SpawnRegiment {
            unit: 0,
            position: at,
            facing: gc_fixed::Angle::ZERO,
        };
        order(&mut world, 0, come);
        run(&mut world, 8);
        look(&world).unwrap();
        let scout = (world.regiments.iter())
            .filter(|r| r.owner == 0)
            .max_by_key(|r| r.handle.index)
            .unwrap()
            .handle;
        order(&mut world, 0, Command::RemoveRegiment { regiment: scout });
        // Its gate is thrown open out of sight.
        let handle = hall.handle;
        let mode = GateMode::Open;
        order(
            &mut world,
            1,
            Command::SetGate {
                structure: gate,
                mode,
            },
        );
        run(&mut world, 40);
        let set = |s: gc_sim::StructureView| s.gate.unwrap();
        let now = world.structures().unwrap().get(gate).unwrap();
        assert_eq!(set(now), mode);
        look(&world).unwrap();
        assert_ne!(set(known.borrow().get(gate).unwrap()), mode, "as last seen");
        // It falls out of sight.
        order(
            &mut world,
            1,
            Command::RemoveStructure { structure: handle },
        );
        run(&mut world, 40);
        assert_eq!(look(&world).unwrap().hp, hall.hp);
        // Someone comes and sees.
        order(&mut world, 0, come);
        run(&mut world, 8);
        assert_eq!(look(&world), None);
    }

    /// Every faction's opening spreads land of its own kind: the Brood from
    /// its veins, the Choir from its fields of power, the Clans and the
    /// Concord from their finished buildings.
    #[test]
    fn each_faction_spreads_land_of_its_own_kind() {
        let data = data();
        let map = make_map(0, 0, 0);
        for (faction, kind) in [
            (Faction::Brood, gc_render::LAND_BROOD),
            (Faction::EmberClans, gc_render::LAND_CLANS),
            (Faction::Choir, gc_render::LAND_CHOIR),
            (Faction::CarrionConcord, gc_render::LAND_CONCORD),
        ] {
            let factions = [faction, faction];
            let (mut world, _, table) = world_on(&map, &factions, Tempo::Standard);
            let opening = opening(&data, &table, &map, &world, &factions);
            world.tick(&opening);
            let all = crate::land::sources(&world, buildings::shown_to(&table, 0, true), &table);
            assert!(!all.is_empty(), "{faction:?} spreads no land");
            assert!(all.iter().all(|s| s.kind == kind), "{faction:?}: {all:?}");
        }
    }

    /// A Choir opening tunes the two nearest seeps with its starting
    /// Resonators, and a beam is drawn to each from its Resonator, for the
    /// buildings a side is shown (all with `reveal_all`).
    #[test]
    fn tuning_beams_are_drawn_for_the_resonators_a_side_is_shown() {
        let data = data();
        let map = make_map(0, 0, 0);
        let factions = [Faction::Choir, Faction::Choir];
        let (mut world, _, table) = world_for(&map, &factions, Tempo::Standard, Victories::BOTH);
        let opening = opening(&data, &table, &map, &world, &factions);
        world.tick(&opening);
        world.tick(&[]);
        let draw = |side: PlayerId, reveal_all: bool| {
            let mut out = Vec::new();
            buildings::push_tuning(&world, side, reveal_all, &mut out);
            out
        };
        // Boxes lying within `r` tiles of `at`.
        let near = |out: &[gc_render::BoxInstance], at: gc_fixed::FxVec2, r: f32| {
            let at = crate::from_fx_vec(at);
            out.iter()
                .filter(|b| (glam::Vec2::from(b.pos) - at).length() <= r)
                .count()
        };
        let structures = world.structures().unwrap();
        // Each tuned node, with who owns its tuner and whether `0` has
        // seen it.
        let tuned: Vec<_> = world
            .economy()
            .unwrap()
            .nodes()
            .filter_map(|n| {
                let s = structures.get(n.tuner?)?;
                Some((n.at, s.owner, s.seen_by(0)))
            })
            .collect();
        for p in 0..2 {
            let mine = tuned.iter().filter(|t| t.1 == p).count();
            assert_eq!(mine, 2, "player {p}'s Resonators tune a seep each");
        }

        // A beam ends on each node you tune; the enemy's only with
        // reveal_all.
        let plain = draw(0, false);
        let all = draw(0, true);
        // The first piece of a beam's last segment ends at the node.
        let beam = |out: &[gc_render::BoxInstance], at| near(out, at, 1.6);
        for &(at, owner, _) in &tuned {
            assert!(beam(&all, at) >= 1, "a beam to every node with reveal_all");
            assert_eq!(beam(&plain, at) >= 1, owner == 0, "player {owner}'s beam");
        }
        assert!(
            tuned.iter().any(|t| t.1 == 0 && t.2),
            "you see your own Resonators"
        );
        // Thin, glowing, flat on the ground.
        assert!(
            all.iter()
                .all(|b| b.size[0] < 0.3 && b.size[1] < 0.2 && b.lift < 0.5 && b.color[3] > 100)
        );
        assert!(
            tuned.iter().any(|t| t.1 == 1 && !t.2),
            "the enemy's Resonators start in the fog"
        );
        assert!(all.len() > plain.len(), "the enemy's beams hide");
    }

    /// Fields of power show as rings for your own buildings (everyone's
    /// with `reveal_all`), brighter while a building that needs power is
    /// being placed.
    #[test]
    fn power_fields_are_drawn_as_rings_round_their_buildings() {
        let data = data();
        let map = make_map(0, 0, 0);
        let factions = [Faction::Choir, Faction::Choir];
        let (mut world, _, table) = world_on(&map, &factions, Tempo::Standard);
        let opening = opening(&data, &table, &map, &world, &factions);
        world.tick(&opening);
        let draw = |side: PlayerId, reveal_all: bool, lit: bool| {
            let mut out = Vec::new();
            buildings::push_fields(&world, side, reveal_all, lit, &mut out);
            out
        };
        let fields: Vec<_> = world.power_fields().collect();
        assert!(fields.iter().any(|f| f.owner == 0) && fields.iter().any(|f| f.owner == 1));
        let plain = draw(0, false, false);
        let all = draw(0, true, false);
        let lit = draw(0, false, true);
        assert!(!plain.is_empty() && all.len() > plain.len());
        assert_eq!(lit.len(), plain.len());
        // Only your own buildings' rings, each within its field's reach.
        let around = |out: &[gc_render::BoxInstance], owner: PlayerId| {
            out.iter()
                .filter(|b| {
                    fields.iter().filter(|f| f.owner == owner).any(|f| {
                        let [x, y, w, d] = f.foot.map(|v| v as f32);
                        let at = glam::Vec2::new(x + w / 2.0, y + d / 2.0);
                        (glam::Vec2::from(b.pos) - at).length() <= f.reach as f32 + 6.0
                    })
                })
                .count()
        };
        assert_eq!(around(&plain, 0), plain.len());
        assert_eq!(around(&plain, 1), 0);
        assert_eq!(around(&all, 1), all.len() - plain.len());
        // Faint, flat and thin, and brighter and wider when lit.
        assert!(plain.iter().all(|b| b.size[1] < 0.2 && b.color[3] < 50));
        assert!(lit.iter().all(|b| b.color[3] > 100));
        assert!(lit[0].size[0] > plain[0].size[0]);
    }

    /// How far point `p` lies from the segment `a` to `b`.
    fn off_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
        let d = b - a;
        let t = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        (p - (a + d * t)).length()
    }

    fn resonator_id(table: &Table) -> gc_sim::BuildingId {
        (0..table.len() as gc_sim::BuildingId)
            .find(|&b| table.name(b) == "Resonator")
            .unwrap()
    }

    /// Put finished Resonators of `owner`'s centred on `at` (by the sandbox
    /// spawn command) and let the world settle.
    fn spawn_resonators(world: &mut World, table: &Table, owner: PlayerId, at: &[Vec2]) {
        let building = resonator_id(table);
        let spawns: Vec<_> = at
            .iter()
            .map(|&c| {
                let tile = buildings::tile_for(c, 2, 2);
                PlayerCommand {
                    player: owner,
                    command: Command::SpawnStructure {
                        building,
                        tile: (tile.0 as i16, tile.1 as i16),
                        turn: 0,
                    },
                }
            })
            .collect();
        assert_eq!(world.tick(&spawns).commands_applied, at.len() as u32);
        world.tick(&[]);
        world.tick(&[]);
    }

    /// The seeps `owner`'s buildings tune, as points on the ground.
    fn tuned_seeps(world: &World, owner: PlayerId) -> Vec<Vec2> {
        let all = world.structures().unwrap();
        (world.economy().unwrap().nodes())
            .filter(|n| {
                n.tuner
                    .and_then(|h| all.get(h))
                    .is_some_and(|s| s.owner == owner)
            })
            .map(|n| crate::from_fx_vec(n.at))
            .collect()
    }

    /// Three spots for Resonators of `owner`'s that make a chord round one
    /// of the seeps they tune: the corners of a triangle 5 to 8 tiles out
    /// from it, all free to build on.
    fn chord_spots(world: &World, table: &Table, owner: PlayerId) -> Option<[Vec2; 3]> {
        let id = resonator_id(table);
        let free = |c: Vec2| {
            let t = buildings::tile_for(c, 2, 2);
            world.can_build(id, t, 0).is_ok()
        };
        for seep in tuned_seeps(world, owner) {
            for radius in [7.0f32, 6.0, 5.0, 8.0] {
                for turn in 0..24 {
                    let start = turn as f32 * std::f32::consts::TAU / 72.0;
                    let corners = [0.0f32, 1.0, 2.0].map(|k| {
                        let a = start + k * std::f32::consts::TAU / 3.0;
                        seep + Vec2::new(a.cos(), a.sin()) * radius
                    });
                    if corners.iter().all(|&c| free(c)) {
                        return Some(corners);
                    }
                }
            }
        }
        None
    }

    /// Three spots for Resonators of `owner`'s that link with each other
    /// (10 to 12 tiles apart, in a proper triangle) but with none of its
    /// buildings that link already (at least 15 tiles from each).
    fn lonely_spots(world: &World, table: &Table, owner: PlayerId) -> Option<[Vec2; 3]> {
        let id = resonator_id(table);
        let all = world.structures().unwrap();
        let linkers: Vec<Vec2> = all
            .iter()
            .filter(|s| s.owner == owner && table.stats[usize::from(s.building)].links > 0)
            .map(|s| buildings::centre_of(s.tile, s.width, s.depth))
            .collect();
        let from = *linkers.first()?;
        let (x0, y0) = (from.x as i32, from.y as i32);
        let spots: Vec<Vec2> = (y0 - 45..=y0 + 45)
            .flat_map(|y| (x0 - 45..=x0 + 45).map(move |x| (x, y)))
            .filter(|&t| world.can_build(id, t, 0).is_ok())
            .map(|t| buildings::centre_of(t, 2, 2))
            .filter(|c| linkers.iter().all(|l| (*l - *c).length() >= 15.0))
            .collect();
        let apart = |p: Vec2, q: Vec2| (10.0..=12.0).contains(&(p - q).length());
        for &a in &spots {
            for &b in spots.iter().filter(|&&b| apart(a, b)) {
                let third = spots
                    .iter()
                    .find(|&&c| apart(a, c) && apart(b, c) && (b - a).perp_dot(c - a).abs() > 40.0);
                if let Some(&c) = third {
                    return Some([a, b, c]);
                }
            }
        }
        None
    }

    /// A two-player Choir world, its opening laid and settled.
    fn opened_choir_world() -> (World, Table) {
        let data = data();
        let map = make_map(0, 0, 0);
        let factions = [Faction::Choir, Faction::Choir];
        let (mut world, _, table) = world_for(&map, &factions, Tempo::Standard, Victories::BOTH);
        let opening = opening(&data, &table, &map, &world, &factions);
        world.tick(&opening);
        world.tick(&[]);
        (world, table)
    }

    /// Whether a drawn piece is a chord's edge, not a plain link.
    fn chord_piece(b: &gc_render::BoxInstance) -> bool {
        b.size[0] > 0.2
    }

    /// A Choir world, opened, where each of `owners` has three more
    /// Resonators round one of its seeps. Returns the corners each got.
    fn chord_world(owners: &[PlayerId]) -> (World, Table, Vec<[Vec2; 3]>) {
        let (mut world, table) = opened_choir_world();
        assert!(world.chords().is_empty(), "no chords in the opening");
        let mut spots = Vec::new();
        for &owner in owners {
            let at = chord_spots(&world, &table, owner).expect("room for a chord");
            spawn_resonators(&mut world, &table, owner, &at);
            spots.push(at);
        }
        (world, table, spots)
    }

    /// Chords are drawn along their triangle's edges for the side that has
    /// them (every side's with `reveal_all`, never an enemy's from the fog),
    /// as glowing ribbons a little wider and brighter than tuning beams.
    #[test]
    fn chords_are_drawn_for_your_own_side_and_not_an_enemys_without_reveal_all() {
        let (world, _, spots) = chord_world(&[0, 1]);
        let own = |o: PlayerId| world.chords().iter().filter(move |c| c.owner == o);
        assert!(own(0).count() >= 1 && own(1).count() >= 1);
        // The chords' edges (links that are no chord's edge are drawn too,
        // thinner).
        let draw = |side: PlayerId, reveal_all: bool| {
            let mut out = Vec::new();
            buildings::push_chords(&world, side, reveal_all, &mut out);
            out.retain(chord_piece);
            out
        };
        // Every chord edge of `owner`'s, as a pair of points.
        let edges = |o: PlayerId| {
            own(o)
                .flat_map(|c| {
                    let at = c.at.map(crate::from_fx_vec);
                    [(at[0], at[1]), (at[1], at[2]), (at[2], at[0])]
                })
                .collect::<Vec<_>>()
        };
        let on_edges = |out: &[gc_render::BoxInstance], o: PlayerId| {
            let edges = edges(o);
            out.iter()
                .filter(|b| {
                    let p = Vec2::from(b.pos);
                    edges.iter().any(|&(x, y)| off_segment(p, x, y) < 0.05)
                })
                .count()
        };
        let plain = draw(0, false);
        let all = draw(0, true);
        let theirs = draw(1, false);
        assert!(!plain.is_empty() && !theirs.is_empty());
        // Yours only, unless everything is shown.
        assert_eq!(on_edges(&plain, 0), plain.len());
        assert_eq!(on_edges(&plain, 1), 0);
        assert_eq!(on_edges(&theirs, 1), theirs.len());
        assert_eq!(all.len(), plain.len() + theirs.len());
        assert_eq!(on_edges(&all, 1), theirs.len());
        // The pieces lie along the triangle: every edge of the one we built
        // has a piece within half a segment of its middle, and they run
        // along it.
        let [a, b, c] = spots[0];
        for (x, y) in [(a, b), (b, c), (c, a)] {
            let mid = (x + y) / 2.0;
            let near = |b: &&gc_render::BoxInstance| (Vec2::from(b.pos) - mid).length() <= 1.6;
            let piece = plain.iter().find(near).expect("a piece mid-edge");
            let along = (y - x).normalize();
            assert!(Vec2::from(piece.facing).dot(along).abs() > 0.99);
        }
        // Wider and brighter than a tuning beam, still flat on the ground.
        assert!(
            all.iter()
                .all(|b| b.size[0] > 0.2 && b.size[1] < 0.2 && b.lift < 0.5 && b.color[3] > 160)
        );
        // The sandbox's own side sees nothing of a world with no chords.
        let mut none = Vec::new();
        let map = make_map(0, 0, 0);
        let factions = [Faction::Choir, Faction::Choir];
        let (empty, _, _) = world_for(&map, &factions, Tempo::Standard, Victories::BOTH);
        buildings::push_chords(&empty, 0, true, &mut none);
        assert!(none.is_empty());
    }

    /// An edge two chords share is drawn once.
    #[test]
    fn an_edge_two_chords_share_is_drawn_once() {
        let (mut world, table, spots) = chord_world(&[0]);
        // A fourth Resonator on the far side of the first edge links with
        // its two ends, making a second chord on it.
        let [a, b, c] = spots[0];
        let d = a + b - c;
        spawn_resonators(&mut world, &table, 0, &[d]);
        let chords: Vec<_> = world.chords().iter().filter(|c| c.owner == 0).collect();
        assert!(chords.len() >= 2, "{} chords", chords.len());
        let mut edges: Vec<(u32, u32, f32)> = Vec::new();
        for c in &chords {
            for k in 0..3 {
                let (i, j) = (c.corners[k].index, c.corners[(k + 1) % 3].index);
                let len =
                    (crate::from_fx_vec(c.at[k]) - crate::from_fx_vec(c.at[(k + 1) % 3])).length();
                let key = (i.min(j), i.max(j), len);
                if !edges.iter().any(|e| (e.0, e.1) == (key.0, key.1)) {
                    edges.push(key);
                }
            }
        }
        assert!(edges.len() < 3 * chords.len(), "chords share an edge");
        // As many pieces as the distinct edges need, three tiles each.
        let pieces: usize = edges.iter().map(|e| (e.2 / 3.0).ceil() as usize).sum();
        let mut out = Vec::new();
        buildings::push_chords(&world, 0, false, &mut out);
        out.retain(chord_piece);
        assert_eq!(out.len(), pieces);
    }

    /// Links that are not part of a chord are thin, faint lines between
    /// your Resonators, which a chord then replaces.
    #[test]
    fn links_are_drawn_between_resonators_that_are_not_a_chord() {
        let (mut world, table) = opened_choir_world();
        let [a, b, c] = lonely_spots(&world, &table, 0).expect("room away from the rest");
        let links = |world: &World, side: PlayerId| {
            let mut out = Vec::new();
            buildings::push_chords(world, side, false, &mut out);
            out.retain(|b| !chord_piece(b));
            out
        };
        let on = |out: &[gc_render::BoxInstance], x: Vec2, y: Vec2| {
            out.iter()
                .filter(|b| off_segment(Vec2::from(b.pos), x, y) < 0.05)
                .count()
        };
        let before = links(&world, 0);
        // Two Resonators 12 tiles or so apart link, and are no chord.
        spawn_resonators(&mut world, &table, 0, &[a, b]);
        assert!(world.chords().is_empty());
        let pair = links(&world, 0);
        assert!(on(&pair, a, b) >= 1, "a link between them");
        assert!(pair.len() > before.len());
        assert!(pair.iter().all(|p| p.size[0] < 0.12 && p.color[3] < 100));
        // Yours only.
        assert_eq!(links(&world, 1).len(), 0);
        // The third makes a chord of the three, so no thin link is left on
        // its edges (they are drawn as the chord).
        spawn_resonators(&mut world, &table, 0, &[c]);
        assert!(!world.chords().is_empty());
        let chord = links(&world, 0);
        for (x, y) in [(a, b), (b, c), (c, a)] {
            assert_eq!(on(&chord, x, y), 0, "{x} to {y}");
        }
    }

    /// Chords charge the Resonance meter the top bar shows, for their
    /// owner only.
    #[test]
    fn resonance_charges_in_the_bank_for_the_side_with_chords() {
        let (mut world, _, _) = chord_world(&[0]);
        let mine = world.chords().iter().filter(|c| c.owner == 0).count() as u32;
        let bank = world.bank(0).unwrap();
        assert_eq!((bank.chords, bank.resonance), (mine, 0));
        for _ in 0..gc_sim::TICKS_PER_SECOND * 7 {
            world.tick(&[]);
        }
        let bank = world.bank(0).unwrap();
        assert!(bank.resonance >= 2, "{}", bank.resonance);
        assert_eq!(bank.chords, mine);
        let enemy = world.bank(1).unwrap();
        assert_eq!((enemy.chords, enemy.resonance), (0, 0));
    }

    /// A Resonator inside a chord says so on its card: its tuned seeps
    /// yield more, by the best of their harmonies.
    #[test]
    fn a_resonators_card_carries_its_chords_harmony() {
        let (mut world, table) = opened_choir_world();
        let tuner = |world: &World| {
            let all = world.structures().unwrap();
            all.iter()
                .find(|s| s.owner == 0 && s.finished() && table.name(s.building) == "Resonator")
                .unwrap()
        };
        let card = |world: &World| crate::hud::tuning_of(world, &table, &tuner(world)).unwrap();
        let before = card(&world);
        assert!(before.nodes >= 1);
        assert_eq!(before.harmony, 0);
        let at = chord_spots(&world, &table, 0).expect("room for a chord");
        spawn_resonators(&mut world, &table, 0, &at);
        let after = card(&world);
        assert!(
            (10..=60).contains(&after.harmony),
            "harmony {}",
            after.harmony
        );
        let best = (world.economy().unwrap().nodes())
            .filter(|n| n.tuner == Some(tuner(&world).handle))
            .map(|n| n.harmony)
            .max();
        assert_eq!(best, Some(after.harmony));
        assert!(after.per_minute > before.per_minute);
    }

    /// The baker and the simulation cap power times alike.
    #[test]
    fn power_limits_are_one_limit() {
        use gc_data::conquest as cq;
        use gc_sim::powers as sim;
        assert_eq!(cq::MAX_POWER_TICKS, sim::MAX_POWER_TICKS);
        assert_eq!(cq::MAX_POWER_PERCENT, u16::from(sim::MAX_HASTE));
        assert_eq!(cq::MAX_POWER_TILES, sim::MAX_STEADFAST_TILES);
        for (n, name) in cq::METER_NAMES.iter().enumerate() {
            let meter = Meter::from_u8(n as u8).expect(name);
            assert_eq!(meter_of(n as u8), meter, "{name}");
        }
        assert_eq!(Meter::from_u8(cq::METER_NAMES.len() as u8), None);
        for effect in 0..=cq::POWER_FORECLOSE {
            let p = gc_data::PowerRecord {
                effect,
                arg: 1,
                ..bytemuck::Zeroable::zeroed()
            };
            assert_eq!(power_of(&p).effect.lasts(), cq::power_lasts(effect));
        }
    }

    /// A building a power has hasted glows cyan for the side that may see
    /// it, and only while it is hasted.
    #[test]
    fn hasted_buildings_are_ringed_for_those_who_can_see_them() {
        let (mut world, table, _) = chord_world(&[0]);
        let overclock = data().powers.iter().position(|p| p.name() == "Overclock");
        let power = overclock.expect("the Choir's Overclock") as u8;
        let ring = |world: &World, shown: bool| {
            let mut out = Vec::new();
            let all = world.structures().unwrap().iter().filter(|_| shown);
            buildings::push_haste(world, all, 200, &mut out);
            out
        };
        assert!(ring(&world, true).is_empty(), "nothing hasted yet");
        // Chords charge the Resonance it costs.
        let mut ticks = 0;
        while world.bank(0).unwrap().resonance < 20 {
            world.tick(&[]);
            ticks += 1;
            assert!(ticks < 5 * 60 * gc_sim::TICKS_PER_SECOND, "never charged");
        }
        let all = world.structures().unwrap();
        let resonator = all
            .iter()
            .find(|s| s.owner == 0 && s.finished() && table.name(s.building) == "Resonator");
        let target = resonator.expect("an opening Resonator").handle;
        world.tick(&[PlayerCommand {
            player: 0,
            command: Command::UsePower {
                power,
                target: gc_sim::PowerTarget::Structure(target),
            },
        }]);
        assert!(world.structure_haste(target) > 0);
        let lit = ring(&world, true);
        assert!(!lit.is_empty());
        // Thin, flat, glowing and cyan; a building the viewer can't see
        // isn't ringed.
        assert!(lit.iter().all(|b| b.size[1] < 0.2 && b.color[3] == 200));
        assert!(lit.iter().all(|b| b.color[2] > b.color[0]));
        assert!(ring(&world, false).is_empty());
    }
}
