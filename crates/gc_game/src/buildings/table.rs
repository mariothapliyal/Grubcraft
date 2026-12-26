//! The baked buildings as the simulation reads them.

use gc_data::conquest::{self as record, BuildingRecord};
use gc_data::{Faction, GameData};
use gc_sim::structures::{Armour, GATE, LINE, Role, TowerAttack, TowerShot};
use gc_sim::{
    BuildingId, BuildingStats, ConquestSetup, ConquestUnit, PlayerId, Resource, StructureView,
    World,
};

use crate::ambient::town::Part;
use crate::buildings::GATEHOUSE_DECK;
use crate::buildings::lines::{WallLook, bridge_look, dam_look, fieldwork_look, wall_look};
use crate::buildings::manned::wall_stand_height;
use crate::wall_lines::Kind;

/// How many steps back an upgrade chain runs from `stats[i]`, plus one.
fn level_in(stats: &[BuildingStats], i: usize) -> u8 {
    let (mut level, mut at) = (1u8, i);
    // A bounded walk, in case a chain loops.
    while let Some(from) = stats.get(at).and_then(|s| s.upgrades_from) {
        level += 1;
        at = usize::from(from);
        if level >= 8 {
            break;
        }
    }
    level
}

/// A building's stats as the simulation reads them.
pub fn stats_of(b: &BuildingRecord) -> BuildingStats {
    BuildingStats {
        role: match b.role() {
            record::Role::Main => Role::Main,
            record::Role::Outpost => Role::Outpost,
            record::Role::Housing => Role::Housing,
            record::Role::Economy => Role::Economy,
            record::Role::Production => Role::Production,
            record::Role::Tech => Role::Tech,
            record::Role::Heroes => Role::Heroes,
            record::Role::Defence => Role::Defence,
            record::Role::Wall => Role::Wall,
            record::Role::Bridge => Role::Bridge,
            record::Role::Stakes => Role::Stakes,
            record::Role::Barricade => Role::Barricade,
            record::Role::Trap => Role::Trap,
            record::Role::Dam => Role::Dam,
            record::Role::Ramp => Role::Ramp,
            record::Role::Bank => Role::Bank,
            record::Role::Channel => Role::Channel,
        },
        tier: b.tier,
        upgrades_from: (b.upgrades_from != record::NONE).then_some(b.upgrades_from),
        cost_grub: b.cost_grub,
        cost_marrow: b.cost_marrow,
        build_ticks: b.build_ticks,
        hp: b.hp,
        armour: match b.armour() {
            record::Armour::Structure => Armour::Structure,
            record::Armour::Fortified => Armour::Fortified,
            record::Armour::Living => Armour::Living,
        },
        width: b.width,
        depth: b.depth,
        supply: b.supply,
        flags: b.flags,
        attack: (b.attack_range > 0).then(|| TowerAttack {
            range: b.attack_range(),
            damage: b.attack_damage,
            reload_ticks: b.attack_reload_ticks,
            shots: b.attack_shots,
            // Validated when the table is loaded.
            shot: TowerShot::from_u8(b.shot).unwrap_or_default(),
            quirk: gc_sim::structures::Quirk::from_kind(b.quirk, b.trap_unit).unwrap_or_default(),
        }),
        field: b.field_tiles,
        tunes: match b.tunes {
            record::TUNES_SEEPS => Some((Resource::Grub, b.tune_tiles)),
            record::TUNES_VEINS => Some((Resource::Marrow, b.tune_tiles)),
            _ => None,
        },
        links: b.link_tiles,
        // Validated when the table is loaded.
        twist: gc_sim::structures::WallTwist::from_u8(b.twist).unwrap_or_default(),
        // Validated when the table is loaded.
        trap: gc_sim::structures::Trap::from_kind(b.trap, b.trap_unit).unwrap_or_default(),
    }
}

/// What a building type is in the life of a town (see [`Table::town_part`]).
fn part_of(stats: &BuildingStats, faction: Faction, name: &str) -> Part {
    let forge = matches!(
        (faction, name),
        (Faction::EmberClans, "Forge" | "Ember Workshop") | (Faction::Choir, "Forge of Facets")
    );
    let drops = stats.flags
        & (gc_sim::structures::DROP_OFF_GRUB | gc_sim::structures::DROP_OFF_MARROW)
        != 0;
    if stats.flags & gc_sim::structures::GATE != 0 {
        Part::Gate
    } else if stats.role == Role::Defence {
        Part::Tower
    } else if forge {
        Part::Forge
    } else if drops && matches!(stats.role, Role::Economy | Role::Outpost) {
        Part::Store
    } else {
        Part::None
    }
}

/// Every building type in the game data, as Conquest worlds read them.
pub struct Table {
    pub stats: Vec<BuildingStats>,
    pub(super) names: Vec<String>,
    pub(super) factions: Vec<Faction>,
    /// Each type's level: 1 for a first-level building, one more for each
    /// type it upgrades from.
    levels: Vec<u8>,
    /// Each type's part in the life of a town (`ambient::town`).
    parts: Vec<Part>,
    /// What the sandbox's Conquest world knows of each regiment type. The
    /// sandbox plays with the Field Battle units, which are all plain
    /// regiments (no workers, no supply); Conquest matches use their own
    /// unit table (`conquest::plan`).
    pub(super) units: Vec<ConquestUnit>,
}

/// The kinds of building that joined every faction's list after recordings
/// were first kept, in among the others. Another that does is added here.
const JOINED_SINCE: [Role; 4] = [Role::Dam, Role::Ramp, Role::Bank, Role::Channel];

/// Where in `now` each building type of a recording's table is, if every one
/// has a place and none is left over. A recording keeps no building names,
/// but the types keep their order, so it is this table but for the kinds
/// that had yet to join it.
pub(crate) fn places_of(recorded: &[BuildingStats], now: &[BuildingStats]) -> Option<Vec<usize>> {
    let mut left = recorded.iter().peekable();
    let mut places = Vec::with_capacity(recorded.len());
    for (i, n) in now.iter().enumerate() {
        match left.peek() {
            Some(b) if b.role == n.role || !JOINED_SINCE.contains(&n.role) => {
                left.next();
                places.push(i);
            }
            _ if JOINED_SINCE.contains(&n.role) => {}
            _ => return None,
        }
    }
    left.next().is_none().then_some(places)
}

impl Table {
    pub fn new(data: &GameData) -> Table {
        let stats: Vec<BuildingStats> = data.buildings.iter().map(stats_of).collect();
        let levels = (0..stats.len()).map(|i| level_in(&stats, i)).collect();
        let parts = data
            .buildings
            .iter()
            .zip(&stats)
            .map(|(b, s)| part_of(s, b.faction(), b.name()))
            .collect();
        Table {
            levels,
            parts,
            stats,
            names: data
                .buildings
                .iter()
                .map(|b| b.name().to_string())
                .collect(),
            factions: data.buildings.iter().map(BuildingRecord::faction).collect(),
            units: vec![ConquestUnit::default(); data.units.len()],
        }
    }

    /// The table a recording was played on: its own stats, with this one's
    /// names and the rest at `places` (see [`places_of`]).
    pub(crate) fn as_recorded(&self, stats: &[BuildingStats], places: &[usize]) -> Table {
        Table {
            stats: stats.to_vec(),
            names: places.iter().map(|&i| self.names[i].clone()).collect(),
            factions: places.iter().map(|&i| self.factions[i]).collect(),
            levels: (0..stats.len()).map(|i| level_in(stats, i)).collect(),
            parts: places.iter().map(|&i| self.parts[i]).collect(),
            units: self.units.clone(),
        }
    }

    /// Make `world`, fresh from `World::new`, the sandbox's Conquest world
    /// with these buildings (the sandbox is never recorded).
    pub fn conquer(&self, world: &mut World) {
        let done = world.conquest(&ConquestSetup {
            buildings: &self.stats,
            units: &self.units,
            ..ConquestSetup::default()
        });
        debug_assert!(done, "conquest() on a world that has already begun");
    }

    pub fn len(&self) -> usize {
        self.stats.len()
    }

    /// The building type `step` places on from `id`, wrapping round.
    pub fn step(&self, id: BuildingId, step: i32) -> BuildingId {
        (i32::from(id) + step).rem_euclid(self.len().max(1) as i32) as BuildingId
    }

    /// Building `id`'s faction.
    pub fn faction(&self, id: BuildingId) -> Option<Faction> {
        self.factions.get(usize::from(id)).copied()
    }

    /// `building`'s level: 1 unless it upgrades from another type.
    pub fn level(&self, building: BuildingId) -> u8 {
        self.levels.get(usize::from(building)).copied().unwrap_or(1)
    }

    /// Whether `building` is a wall drawn as a line.
    pub fn is_wall(&self, building: BuildingId) -> bool {
        (self.stats.get(usize::from(building)))
            .is_some_and(|s| s.flags & gc_sim::structures::LINE != 0)
    }

    /// Whether `building` is a bridge (a wall-like line over water).
    pub fn is_bridge(&self, building: BuildingId) -> bool {
        (self.stats.get(usize::from(building))).is_some_and(|s| s.role == Role::Bridge)
    }

    /// Whether `building` is a dam (drawn like a bridge, but straight).
    pub fn is_dam(&self, building: BuildingId) -> bool {
        (self.stats.get(usize::from(building))).is_some_and(|s| s.role == Role::Dam)
    }

    /// Whether `building` is a siege ramp (drawn from a site's foot to its
    /// top, and only by a Siege's attackers).
    pub fn is_ramp(&self, building: BuildingId) -> bool {
        (self.stats.get(usize::from(building))).is_some_and(BuildingStats::is_ramp)
    }

    /// Whether `building` is laid whole or not at all, as the sim lays it
    /// (`BuildingStats::builds_out`): a bridge, a dam or a siege ramp.
    pub fn builds_out(&self, building: BuildingId) -> bool {
        (self.stats.get(usize::from(building))).is_some_and(BuildingStats::builds_out)
    }

    /// Whether `building` is drawn as a deck: a bridge or a dam.
    pub fn is_deck(&self, building: BuildingId) -> bool {
        self.is_bridge(building) || self.is_dam(building)
    }

    /// Whether `building` is a field work: stakes, a barricade, an earth
    /// bank or a channel, drawn with the wall tool but never a wall slab.
    pub fn is_fieldwork(&self, building: BuildingId) -> bool {
        (self.stats.get(usize::from(building))).is_some_and(|s| {
            matches!(
                s.role,
                Role::Stakes | Role::Barricade | Role::Bank | Role::Channel
            )
        })
    }

    /// What `building` is for joining the tiles of drawn lines (see
    /// [`crate::wall_lines`]): a wall, a gate, stakes, a barricade, a bank
    /// or a channel.
    /// `None` for a bridge and for anything not laid along a line.
    pub fn line_kind(&self, building: BuildingId) -> Option<Kind> {
        let stats = self.stats.get(usize::from(building))?;
        match stats.role {
            Role::Bridge | Role::Dam | Role::Ramp => None,
            Role::Stakes if stats.flags & LINE != 0 => Some(Kind::Stakes),
            Role::Barricade if stats.flags & LINE != 0 => Some(Kind::Barricade),
            Role::Bank if stats.flags & LINE != 0 => Some(Kind::Bank),
            Role::Channel if stats.flags & LINE != 0 => Some(Kind::Channel),
            _ if stats.flags & GATE != 0 => Some(Kind::Gate),
            _ if stats.flags & LINE != 0 => Some(Kind::Wall),
            _ => None,
        }
    }

    /// Whether `building` is a hidden trap (seen by its owner alone).
    pub fn is_trap(&self, building: BuildingId) -> bool {
        (self.stats.get(usize::from(building))).is_some_and(|s| s.role == Role::Trap)
    }

    /// The faction's building of the stakes kind, if it has one.
    pub fn stakes_of(&self, faction: Faction) -> Option<BuildingId> {
        (self.stats.iter().zip(&self.factions))
            .position(|(s, &f)| f == faction && s.role == Role::Stakes)
            .map(|i| i as BuildingId)
    }

    /// Whether `building` is a gate or a gatehouse.
    pub fn is_gate(&self, building: BuildingId) -> bool {
        (self.stats.get(usize::from(building)))
            .is_some_and(|s| s.flags & gc_sim::structures::GATE != 0)
    }

    /// What `building` is in the life of a town (`ambient::town`): a gate
    /// or gatehouse, a tower, a forge (the Clans' Forge and Ember Workshop,
    /// the Choir's Forge of Facets), or a store that takes what workers
    /// carry (a Granary, or an expansion hall).
    pub fn town_part(&self, building: BuildingId) -> Part {
        self.parts
            .get(usize::from(building))
            .copied()
            .unwrap_or_default()
    }

    /// Whether `building` is a gatehouse: a gate that upgrades from
    /// another, with a walkway on top.
    pub fn is_gatehouse(&self, building: BuildingId) -> bool {
        (self.stats.get(usize::from(building)))
            .is_some_and(|s| s.flags & gc_sim::structures::GATE != 0 && s.upgrades_from.is_some())
    }

    /// Whether `building` is a wall grown along veins with no worker.
    pub fn is_grown(&self, building: BuildingId) -> bool {
        (self.stats.get(usize::from(building)))
            .is_some_and(|s| s.flags & gc_sim::structures::GROWN != 0)
    }

    /// The gate that goes with the wall `building`: the first gate of its
    /// faction (not a gatehouse), if the faction has one (the Choir has
    /// none).
    pub fn gate_for(&self, building: BuildingId) -> Option<BuildingId> {
        let faction = self.faction(building)?;
        (0..self.stats.len() as BuildingId).find(|&i| {
            self.factions[usize::from(i)] == faction && self.is_gate(i) && !self.is_gatehouse(i)
        })
    }

    /// The tower the ring tool suggests behind the wall `building`: its
    /// faction's cheapest arrow tower (not a level 2).
    pub fn tower_for(&self, building: BuildingId) -> Option<BuildingId> {
        let faction = self.faction(building)?;
        (0..self.stats.len() as BuildingId)
            .filter(|&i| {
                let s = &self.stats[usize::from(i)];
                self.factions[usize::from(i)] == faction
                    && s.role == Role::Defence
                    && s.upgrades_from.is_none()
                    && s.attack.is_some_and(|a| a.shot == TowerShot::Arrows)
            })
            .min_by_key(|&i| {
                let s = &self.stats[usize::from(i)];
                (s.tier, s.cost_marrow, s.cost_grub)
            })
    }

    /// How high above the ground a man stands on a wall piece of type
    /// `building` (`open`: its door is open to everyone).
    pub fn stand_height(&self, building: BuildingId, open: bool) -> f32 {
        if self.is_gatehouse(building) {
            GATEHOUSE_DECK
        } else {
            wall_stand_height(self.wall_look(building, open))
        }
    }

    /// How a drawn wall of type `building` looks (`open`: its door is open
    /// to everyone).
    pub fn wall_look(&self, building: BuildingId, open: bool) -> WallLook {
        match self.stats.get(usize::from(building)) {
            Some(s) if s.role == Role::Bridge => bridge_look(self.faction(building)),
            Some(s) if s.role == Role::Dam => dam_look(self.faction(building)),
            Some(s)
                if matches!(
                    s.role,
                    Role::Stakes | Role::Barricade | Role::Bank | Role::Channel
                ) =>
            {
                fieldwork_look(s.role, self.faction(building))
            }
            Some(s) => wall_look(self.faction(building), s.flags, self.level(building), open),
            None => WallLook::PLAIN,
        }
    }

    /// A type's name.
    pub fn name(&self, id: BuildingId) -> &str {
        self.names.get(usize::from(id)).map_or("", String::as_str)
    }

    /// The type called `name`.
    #[cfg(test)]
    pub fn named(&self, name: &str) -> BuildingId {
        (self.names.iter().position(|n| n == name))
            .unwrap_or_else(|| panic!("no building called {name}")) as BuildingId
    }

    /// What a worker of `faction` lays from the build menu: every building
    /// of theirs but the main building and its upgrades.
    pub fn buildable(&self, faction: Faction) -> impl Iterator<Item = BuildingId> + Clone + '_ {
        let mut menu: Vec<BuildingId> = (self.stats.iter().zip(&self.factions).enumerate())
            // Upgrades (a wall's next level) go up on what they upgrade.
            .filter(|(_, (s, f))| {
                **f == faction && s.role != Role::Main && s.upgrades_from.is_none()
            })
            .map(|(i, _)| i as BuildingId)
            .collect();
        // Banks and channels are last in the data (so no older building
        // moved) but sit beside the other field works on the menu.
        let role = |b: &BuildingId| self.stats[usize::from(*b)].role;
        if let Some(at) = menu.iter().position(|b| role(b) == Role::Barricade) {
            let water = |b: &BuildingId| matches!(role(b), Role::Bank | Role::Channel);
            let mut rest = menu.split_off(at + 1);
            menu.extend(rest.iter().filter(|b| water(b)));
            rest.retain(|b| !water(b));
            menu.append(&mut rest);
        }
        menu.into_iter()
    }

    /// The main building a worker of `faction` lays to expand: its first
    /// tier, not an upgrade.
    pub fn expansion(&self, faction: Faction) -> Option<BuildingId> {
        (self.stats.iter().zip(&self.factions))
            .position(|(s, &f)| f == faction && s.role == Role::Main && s.upgrades_from.is_none())
            .map(|i| i as BuildingId)
    }

    /// The panel's description of a type: name, faction and size.
    pub fn describe(&self, id: BuildingId) -> String {
        let i = usize::from(id);
        let (Some(name), Some(faction), Some(s)) =
            (self.names.get(i), self.factions.get(i), self.stats.get(i))
        else {
            return "no buildings".to_string();
        };
        format!(
            "{name} ({}, {}x{} tiles, {} hit points)",
            faction.name(),
            s.width,
            s.depth,
            s.hp
        )
    }
}

/// Whether `side` is shown a building: in fog of war, enemy buildings show
/// once seen; with `reveal_all`, everything shows. A hidden trap shows to
/// its owner alone, fog of war or not.
pub fn shown_to(
    table: &Table,
    side: PlayerId,
    reveal_all: bool,
) -> impl Fn(&StructureView) -> bool + Copy + '_ {
    move |s| (reveal_all && !table.is_trap(s.building)) || s.seen_by(side)
}
