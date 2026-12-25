//! Which of the four factions' roster troops the sandbox can place
//! (docs/08-ui-ux.md#the-place-panel, docs/17-unit-rosters.md).
//!
//! The roster lives in `GameData::conquest_units`, a unit table of its own.
//! The sandbox places any troop of it by running on that table (the Place
//! panel's "All factions" tab). Everything in the table that fights as a
//! regiment is placeable: summoned units (Spectral Samurai, Bound Dead...)
//! and the tier-3 monsters included. What is left out is what is not a
//! regiment to fight with: the workers, which gather and build, and the
//! Carrion Concord's Caravan, which hauls Grub.
//!
//! The table holds no buildings (they have their own, and the sandbox's
//! building tool places those). Its heroes take the field at a level in a
//! Field Battle (docs/43-heroes.md, H3), priced by it.

use gc_data::conquest::UNIT_BUILDS_ONLY;
use gc_data::{ConquestUnitRecord, Faction};

/// Troops the sandbox leaves out by name: not workers by class, yet not
/// regiments to fight with either.
const NOT_REGIMENTS: [&str; 1] = ["Caravan"];

/// Whether the sandbox leaves `unit` out: a worker (it gathers and builds,
/// which needs Conquest's economy) or a caravan (it hauls Grub, it is not a
/// fighting regiment).
pub fn left_out(unit: &ConquestUnitRecord) -> bool {
    unit.worker() || unit.flags & UNIT_BUILDS_ONLY != 0 || NOT_REGIMENTS.contains(&unit.name())
}

/// The table indices of `faction`'s placeable troops, in roster order. A
/// siege kit's engines (a Siege's alone, docs/48) are not troops here.
pub fn placeable(units: &[ConquestUnitRecord], faction: Faction) -> Vec<usize> {
    (0..units.len())
        .filter(|&i| {
            let u = &units[i];
            u.faction() == faction && !left_out(u) && !u.siege_kit()
        })
        .collect()
}

/// The names of `faction`'s troops left out, comma-separated, and how many.
pub fn left_out_names(units: &[ConquestUnitRecord], faction: Faction) -> (usize, String) {
    let names: Vec<&str> = units
        .iter()
        .filter(|u| u.faction() == faction && left_out(u))
        .map(ConquestUnitRecord::name)
        .collect();
    (names.len(), names.join(", "))
}

/// A faction's short name, for the Place panel's chips.
pub fn short_name(faction: Faction) -> &'static str {
    match faction {
        Faction::EmberClans => "Ember",
        Faction::Brood => "Brood",
        Faction::Choir => "Choir",
        Faction::CarrionConcord => "Carrion",
    }
}

/// What a hero costs in a Field Battle army at level 1 unless
/// [`FIELD_HERO_PRICES`] names him (every hero is hired for the same in
/// Conquest); each level past the first adds
/// [`gc_data::army::LEVEL_PERCENT`] of it.
pub const FIELD_HERO_POINTS: u32 = 600;

/// Heroes whose Field Battle price at level 1 is not [`FIELD_HERO_POINTS`],
/// set by what each does alone against three regiments (docs/43-heroes.md,
/// "Field Battle balance with heroes"; Mario's choice, 2026-11-29): the foot
/// duelists who beat three regiments at level 5 cost more, the two who fall
/// to them fastest cost less.
pub const FIELD_HERO_PRICES: [(&str, u32); 4] = [
    ("The Usurer", 900),
    ("The Ronin", 900),
    ("The Queen-in-Waiting", 450),
    ("The Refractor", 450),
];

/// What hero `unit` costs in a Field Battle army at level 1.
pub fn field_hero_points(unit: &ConquestUnitRecord) -> u32 {
    (FIELD_HERO_PRICES.iter())
        .find(|(name, _)| *name == unit.name())
        .map_or(FIELD_HERO_POINTS, |&(_, p)| p)
}

/// Whether `unit` is a hero in a Field Battle army, and whether the
/// computer players take it: every ability it has works there (none moves
/// Grub or raises the Tithe's dead).
pub fn hero_type(unit: &ConquestUnitRecord) -> gc_ai::army::HeroType {
    use gc_ai::army::HeroType;
    if !unit.hero() {
        return HeroType::No;
    }
    let kit = crate::conquest::unit_of(unit).kit.map(|k| k.kit);
    match kit {
        Some(k) if (0..2).any(|slot| gc_sim::abilities::needs_conquest(k, slot)) => HeroType::Hero,
        _ => HeroType::Whole,
    }
}

/// What `units[at]` costs in Grub, a Marrow counted as two, with every
/// regiment it evolved from counted in; `cost` gives a row's own Grub and
/// Marrow.
pub fn full_cost(
    units: &[ConquestUnitRecord],
    at: usize,
    cost: impl Fn(usize) -> (u32, u32),
) -> u32 {
    core::iter::successors(Some(at), |&at| {
        Some(usize::from(units[at].evolves_from)).filter(|&from| from < units.len())
    })
    .map(cost)
    .map(|(grub, marrow)| grub + 2 * marrow)
    .sum()
}

/// What `units[at]` costs in a Field Battle army, from its roster cost: three
/// points a Grub and six a Marrow, the same for every faction and with what
/// it evolved from counted in, to the nearest 10 (a Yari Ashigaru regiment is
/// 360; docs/17-unit-rosters.md#field-battle-prices). 0 for a troop a Field
/// Battle army can't take: the ones the sandbox leaves out, summoned
/// troops (a power calls them, nobody buys them), and rams, whose blows harm
/// only buildings: a Field Battle has none.
pub fn field_points(units: &[ConquestUnitRecord], at: usize) -> u32 {
    let unit = &units[at];
    // Nothing to ram, climb or break stands on a Field Battle's ground.
    let ram = unit.stats.tricks() & gc_data::tricks::ENGINE != 0 && unit.stats.range().raw() == 0;
    if left_out(unit) || unit.tier == 0 || unit.piece() != 0 || ram {
        return 0;
    }
    if unit.hero() {
        return field_hero_points(unit);
    }
    let raw = 3 * full_cost(units, at, |i| {
        (units[i].cost_grub.into(), units[i].cost_marrow.into())
    });
    (raw + 5) / 10 * 10
}

/// The tables a Field Battle plays with on the roster table, as the lobby
/// sets one up: its stats, factions and points, which types are heroes,
/// and the Conquest unit table they take the field with (the balance
/// table and the heroes golden; the game builds its own in `main.rs`).
#[cfg(test)]
pub fn field_tables(data: &gc_data::GameData) -> gc_match::Tables {
    gc_match::Tables {
        units: (data.conquest_units.iter())
            .map(|u| gc_match::stats_of(&u.stats))
            .collect(),
        factions: (data.conquest_units.iter())
            .map(|u| u.stats.faction())
            .collect(),
        points: (0..data.conquest_units.len())
            .map(|i| field_points(data.conquest_units, i))
            .collect(),
        heroes: data.conquest_units.iter().map(hero_type).collect(),
        roster: crate::conquest::units_of(data),
    }
}

/// What a troop costs, in a few words: its Grub and Marrow, or that it is
/// summoned (a power calls it, nobody trains it).
pub fn cost_text(unit: &ConquestUnitRecord) -> String {
    if unit.tier == 0 {
        "summoned".into()
    } else if unit.cost_marrow > 0 {
        format!("{} Grub {} Marrow", unit.cost_grub, unit.cost_marrow)
    } else {
        format!("{} Grub", unit.cost_grub)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_faction_has_troops_to_place_and_only_non_regiments_are_left_out() {
        let data = crate::data::load();
        let mut listed = 0;
        for f in Faction::ALL {
            let ids = placeable(data.conquest_units, f);
            assert!(ids.len() >= 6, "{f:?} lists {} troops", ids.len());
            listed += ids.len();
        }
        let left: Vec<&str> = data
            .conquest_units
            .iter()
            .filter(|u| left_out(u))
            .map(ConquestUnitRecord::name)
            .collect();
        let kit = (data.conquest_units.iter())
            .filter(|u| u.siege_kit())
            .count();
        assert_eq!(kit, 11, "the siege kits' engines");
        assert_eq!(
            listed + left.len() + kit,
            data.conquest_units.len(),
            "every troop is listed, left out or a siege engine"
        );
        assert_eq!(
            left,
            ["Hands", "Gnawer", "Tuner", "Ledger Clerk", "Caravan"],
            "left out: the workers and the caravan"
        );
    }

    /// Every faction can field several troop types in a Field Battle, each
    /// priced from its roster cost.
    #[test]
    fn field_battle_points_come_from_roster_costs() {
        let data = crate::data::load();
        let price = |name: &str| {
            let at = (data.conquest_units.iter())
                .position(|u| u.name() == name)
                .unwrap();
            field_points(data.conquest_units, at)
        };
        assert_eq!(price("Yari Ashigaru"), 360);
        assert_eq!(price("Katana Samurai"), 900);
        // An evolved regiment costs what it grew from too.
        assert_eq!(price("Mantid Reapers"), 540 + price("Chitin Guard"));
        assert_eq!(price("Climbing Hulk"), 0, "no walls to climb");
        assert_eq!(price("Hands"), 0, "workers stay home");
        assert_eq!(
            price("Spectral Samurai"),
            0,
            "summoned troops can't be bought"
        );
        for f in Faction::ALL {
            let n = (data.conquest_units.iter().enumerate())
                .filter(|(at, u)| u.faction() == f && field_points(data.conquest_units, *at) > 0)
                .count();
            assert!(n >= 6, "{f:?} fields {n} types");
        }
    }

    /// Every faction fields its three heroes in a Field Battle, at their
    /// prices; the computer players take the first whose abilities all work
    /// there, at a quarter of their budget.
    #[test]
    fn heroes_are_bought_by_level_and_the_computer_takes_a_whole_one() {
        use gc_ai::army::{HeroType, pick_hero};
        let data = crate::data::load();
        let t = field_tables(&data);
        for f in Faction::ALL {
            let heroes: Vec<usize> = (0..t.heroes.len())
                .filter(|&u| t.factions[u] == f && t.heroes[u] != HeroType::No)
                .collect();
            assert_eq!(heroes.len(), 3, "{f:?}");
            for &u in &heroes {
                let want = field_hero_points(&data.conquest_units[u]);
                assert_eq!(t.points[u], want, "{f:?}");
            }
        }
        for (name, _) in FIELD_HERO_PRICES {
            assert!(
                data.conquest_units
                    .iter()
                    .any(|u| u.hero() && u.name() == name),
                "{name}"
            );
        }
        let name = |e: u16| data.conquest_units[usize::from(gc_data::army::unit(e))].name();
        let pick = |f, budget| pick_hero(&t.points, &t.factions, &t.heroes, f, budget);
        assert_eq!(pick(Faction::EmberClans, 2_000), None);
        let queen = pick(Faction::Brood, 2_000).map(|e| (name(e), gc_data::army::level(e)));
        assert_eq!(
            queen,
            Some(("The Queen-in-Waiting", 1)),
            "450 fits a quarter of 2,000"
        );
        let picked: Vec<(&str, u8)> = Faction::ALL
            .iter()
            .map(|&f| {
                let e = pick(f, 4_000).unwrap();
                (name(e), gc_data::army::level(e))
            })
            .collect();
        assert_eq!(
            picked,
            [
                ("The Daimyo", 5),
                ("The Queen-in-Waiting", 9),
                ("The Refractor", 9),
                ("The Usurer", 1)
            ]
        );
    }

    /// A flat 128-tile world on the roster table, set up as the sandbox on
    /// that table is: the roster's unit stats and the building tool's works.
    fn sandbox_world(data: &gc_data::GameData<'_>) -> gc_sim::World {
        let units: Vec<gc_sim::UnitStats> = data
            .conquest_units
            .iter()
            .map(|u| gc_match::stats_of(&u.stats))
            .collect();
        let map = gc_map::Map::generate(7, 128);
        let nav = map.sim_nav_costs();
        let setup = gc_sim::MatchSetup {
            seed: 7,
            capacities: gc_sim::Capacities::default(),
            units: &units,
            map_tiles: map.tiles,
            nav: &nav,
            teams: &[],
            ground: map.ground(),
            champions: false,
            sky: gc_sim::Sky::STILL,
            generals: true,
        };
        let mut world = gc_sim::World::new(&setup);
        crate::buildings::Table::new(data).conquer(&mut world);
        world
    }

    /// The nearest walkable whole tile to (x, y), as the Place panel only puts
    /// regiments on ground they can stand on.
    fn stand(world: &gc_sim::World, x: i32, y: i32) -> (i32, i32) {
        for r in 0..40 {
            for dy in -r..=r {
                for dx in -r..=r {
                    let at = gc_fixed::FxVec2::from_ints(x + dx, y + dy);
                    if world.nav().walkable(0, at) {
                        return (x + dx, y + dy);
                    }
                }
            }
        }
        panic!("no walkable ground near {x},{y}");
    }

    /// A tile with open ground for ten tiles east and two either side.
    fn open_ground(world: &gc_sim::World) -> (i32, i32) {
        for y in 8..120 {
            for x in 8..100 {
                let open = (-2..=2).all(|dy| {
                    (0..=10).all(|dx| {
                        world
                            .nav()
                            .walkable(0, gc_fixed::FxVec2::from_ints(x + dx, y + dy))
                    })
                });
                if open {
                    return (x, y);
                }
            }
        }
        panic!("no open ground on the test map");
    }

    fn spawn(
        world: &gc_sim::World,
        unit: usize,
        side: u8,
        x: i32,
        y: i32,
        facing: i32,
    ) -> gc_sim::PlayerCommand {
        let (x, y) = stand(world, x, y);
        gc_sim::PlayerCommand {
            player: side,
            command: gc_sim::Command::SpawnRegiment {
                unit: unit as gc_sim::UnitId,
                position: gc_fixed::FxVec2::from_ints(x, y),
                facing: gc_fixed::Angle::of_vec(gc_fixed::FxVec2::from_ints(facing, 0)),
            },
        }
    }

    fn soldiers(world: &gc_sim::World) -> u32 {
        world.regiments.iter().map(|r| u32::from(r.models)).sum()
    }

    /// Every listed troop of every faction can be placed for any side, and
    /// fights without a panic: each meets another faction's troop head on.
    #[test]
    fn every_listed_troop_places_and_fights_on_the_roster_table() {
        let data = crate::data::load();
        let all: Vec<(usize, Faction)> = Faction::ALL
            .iter()
            .flat_map(|&f| {
                placeable(data.conquest_units, f)
                    .into_iter()
                    .map(move |i| (i, f))
            })
            .collect();
        // 38 troops and the 12 heroes (docs/43).
        assert_eq!(all.len(), 50);
        for (n, &(unit, faction)) in all.iter().enumerate() {
            // The foe: the next listed troop of another faction.
            let foe = all
                .iter()
                .cycle()
                .skip(n + 1)
                .find(|(_, f)| *f != faction)
                .unwrap()
                .0;
            let mut world = sandbox_world(&data);
            // Place for different sides (including side 3) to prove no side matters.
            let side = (n % 4) as u8;
            let other = (side + 1) % 4;
            let (x, y) = open_ground(&world);
            let spawns = [
                spawn(&world, unit, side, x, y, 1),
                spawn(&world, foe, other, x + 5, y, -1),
            ];
            world.tick(&spawns);
            assert_eq!(
                world.regiments.iter().count(),
                2,
                "{}",
                data.conquest_units[unit].name()
            );
            let before = soldiers(&world);
            // Each attacks the other, as a click on an enemy would order.
            let handles: Vec<_> = world
                .regiments
                .iter()
                .map(|r| (r.handle, r.owner))
                .collect();
            let attacks: Vec<gc_sim::PlayerCommand> = handles
                .iter()
                .zip(handles.iter().rev())
                .map(
                    |(&(regiment, player), &(target, _))| gc_sim::PlayerCommand {
                        player,
                        command: gc_sim::Command::Attack { regiment, target },
                    },
                )
                .collect();
            world.tick(&attacks);
            for _ in 0..40 * gc_sim::TICKS_PER_SECOND {
                world.tick(&[]);
            }
            // A ram has one body, and wounds no troops.
            if field_points(data.conquest_units, unit) == 0 {
                continue;
            }
            assert!(
                soldiers(&world) < before,
                "{} against {} never fought",
                data.conquest_units[unit].name(),
                data.conquest_units[foe].name()
            );
        }
    }

    /// One troop of each faction, then the whole roster at once, four sides
    /// to the corners, marching on the middle for a minute.
    #[test]
    fn the_whole_roster_fights_in_one_sandbox() {
        let data = crate::data::load();
        let mut world = sandbox_world(&data);
        let mut spawns = Vec::new();
        for (k, &f) in Faction::ALL.iter().enumerate() {
            let (x0, y0) = (12 + 90 * (k as i32 % 2), 12 + 90 * (k as i32 / 2));
            for (j, unit) in placeable(data.conquest_units, f).into_iter().enumerate() {
                spawns.push(spawn(
                    &world,
                    unit,
                    k as u8,
                    x0 + 8 * (j as i32 % 3),
                    y0 + 8 * (j as i32 / 3),
                    1,
                ));
            }
        }
        world.tick(&spawns);
        assert_eq!(world.regiments.iter().count(), spawns.len());
        let orders: Vec<gc_sim::PlayerCommand> = world
            .regiments
            .iter()
            .map(|r| gc_sim::PlayerCommand {
                player: r.owner,
                command: gc_sim::Command::MoveTo {
                    regiment: r.handle,
                    target: gc_fixed::FxVec2::from_ints(64, 64),
                    facing: None,
                    files: 0,
                    pace: gc_fixed::Fx::ZERO,
                    brigade: 0,
                },
            })
            .collect();
        let before = soldiers(&world);
        world.tick(&orders);
        for _ in 0..90 * gc_sim::TICKS_PER_SECOND {
            world.tick(&[]);
        }
        assert!(
            soldiers(&world) < before,
            "the four factions met and fought"
        );
    }

    /// Who beats whom goes by a kind the battle reads from a troop's numbers
    /// (`UnitStats::kind`); it must say the same as the class the roster
    /// gives it, whatever is retuned. Whoever fights alone counts as none.
    #[test]
    fn every_troops_kind_is_its_class() {
        use gc_data::conquest::Class;
        use gc_sim::tricks::Kind;
        for u in crate::data::load().conquest_units {
            let stats = gc_match::stats_of(&u.stats);
            let class = match u.class() {
                Class::Monster => Kind::Monster,
                Class::Artillery => Kind::Engine,
                _ if u.name() == "Mausoleum Engine" => Kind::Engine,
                _ if stats.models == 1 => Kind::Other,
                Class::Spear => Kind::Spears,
                Class::Light => Kind::Swarm,
                Class::Heavy => Kind::Swords,
                Class::Ranged | Class::Air => Kind::Shooters,
                Class::Cavalry => Kind::Horse,
                c => panic!("{} is a {c:?} of many", u.name()),
            };
            assert_eq!(stats.kind(), class, "{}", u.name());
        }
        // The world's own units have no class: `counts_as` says it.
        let kinds: Vec<(&str, Kind)> = (crate::data::load().creeps.iter())
            .map(|u| (u.name(), gc_match::stats_of(u).kind()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("Gutworms", Kind::Swarm),
                ("Bile Toads", Kind::Shooters),
                ("Marrow Golems", Kind::Monster),
                ("Rib Harpies", Kind::Shooters),
                ("The Old Mouth", Kind::Monster),
                ("Village Guard", Kind::Spears),
                ("Town Watch", Kind::Spears),
                ("Bazaar Guard", Kind::Spears),
                ("Grubfolk Slingers", Kind::Shooters),
                ("Grubfolk Reeve", Kind::Other),
                ("Titan-spawn Tamers", Kind::Monster),
                ("Ronin Blades", Kind::Swords),
                ("Ronin Bows", Kind::Shooters),
                ("Grubfolk Caravan", Kind::Other),
            ]
        );
    }
}
