//! A small river world for the Conquest minds' own tests: two towns with a
//! river between them, and one building table and roster for both, so a
//! behaviour can be asked what it wants without playing a match.

use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::breaches::Wear;
use gc_sim::drawn::DrawnPath;
use gc_sim::nav::{BLOCKED, CELLS_PER_TILE};
use gc_sim::scenario::DRILL_UNITS;
use gc_sim::sky::{Spell, Weather, WeatherKind};
use gc_sim::structures::{
    Armour, Breaker, DROP_OFF_GRUB, GATE, LINE, Role, StructureHandle, Trap, WallTwist,
};
use gc_sim::walls::Line;
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, ConquestUnit, Flow, Ground, Mass,
    MatchSetup, PlayerCommand, RegimentHandle, Sky, TICKS_PER_SECOND, UnitStats, Victories, World,
};
use glam::Vec2;

use super::Sense;
use super::kit::{EconomyStyle, Kit, KitBuilding, KitUnit};
use super::strategy::Strategy;
use crate::difficulty::Difficulty;
use crate::perception::Perception;
use crate::personality::Faction;
use crate::river::RiverUse;
use crate::terrain::{Terrain, Water};

/// Tiles along each side.
pub const MAP: i32 = 96;
/// The river's rows: it runs east off the map.
pub const RIVER: core::ops::Range<i32> = 44..48;
/// Where player 0's town and player 1's start, on either bank.
pub const HOME: Vec2 = Vec2::new(48.5, 28.5);
pub const ENEMY: Vec2 = Vec2::new(48.5, 80.5);
/// The river's level, and land well above it and its floodplain, in height
/// units.
const WATER: u16 = 256;
const DRY: u16 = WATER + 300;
const PLAIN: u16 = WATER + 32;

/// Building types, by id.
pub const HALL: u16 = 0;
pub const BRIDGE: u16 = 1;
pub const HOUSE: u16 = 2;
pub const DAM: u16 = 3;
pub const PALISADE: u16 = 4;
pub const STONE: u16 = 5;
pub const BANK: u16 = 6;
pub const CHANNEL: u16 = 7;
pub const GATEHOUSE: u16 = 8;
pub const BARRACKS: u16 = 9;
pub const CASTLE: u16 = 10;
pub const BARRICADE: u16 = 11;

/// Unit types, by id.
pub const WORKER: u16 = 0;
pub const FOOT: u16 = 1;
pub const HEAVY: u16 = 2;
pub const ENGINE: u16 = 3;
pub const ARCHER: u16 = 4;
pub const SPEAR: u16 = 5;

const MINUTE: u32 = 60 * TICKS_PER_SECOND;
/// A hard winter in the fourth quarter of a 16-minute year.
const HARD: &[Spell] = &[
    Spell {
        at: 0,
        weather: Weather::FAIR,
    },
    Spell {
        at: 12 * MINUTE,
        weather: Weather {
            kind: WeatherKind::Snow,
            strength: 255,
            cloud: 255,
            wind: (0, 0),
        },
    },
    Spell {
        at: 16 * MINUTE,
        weather: Weather::FAIR,
    },
];

/// Rain from the start that never stops.
const WET: &[Spell] = &[Spell {
    at: 0,
    weather: Weather {
        kind: WeatherKind::Rain,
        strength: 255,
        cloud: 255,
        wind: (0, 0),
    },
}];

/// How a test's map is laid out.
#[derive(Clone, Copy, Default)]
pub struct Land {
    /// The fords' columns.
    pub fords: &'static [core::ops::Range<i32>],
    /// How many rows of floodplain lie beside the river on each bank (two
    /// at least).
    pub plain: i32,
    /// Whether it has seasons, with a hard winter from 12 minutes.
    pub winter: bool,
    /// Whether it rains all the time.
    pub rain: bool,
    /// Whether it is played in fog of war (for Annihilation).
    pub fog: bool,
}

impl Land {
    /// No ford, and a hard winter.
    pub fn frosty() -> Land {
        Land {
            winter: true,
            ..Land::default()
        }
    }
}

/// The world, and what the minds hold of it.
pub struct Bed {
    pub world: World,
    pub terrain: Terrain,
    pub view: Perception,
    pub kit: Kit,
}

impl Bed {
    pub fn new(land: Land) -> Bed {
        let river = |y: i32| RIVER.contains(&y);
        let ford = |x: i32, y: i32| river(y) && land.fords.iter().any(|f| f.contains(&x));
        // (Never a cliff at the water's edge.)
        let low = land.plain.max(2);
        let plain = |y: i32| (RIVER.start - low..RIVER.end + low).contains(&y) && !river(y);
        let heights: Vec<u16> = (0..MAP * MAP)
            .map(|i| match (i % MAP, i / MAP) {
                (x, y) if ford(x, y) => WATER - 40,
                (_, y) if river(y) => 100,
                (_, y) if plain(y) => PLAIN,
                _ => DRY,
            })
            .collect();
        let side = MAP * CELLS_PER_TILE;
        let nav: Vec<u8> = (0..side * side)
            .map(|c| {
                let (x, y) = (c % side / CELLS_PER_TILE, c / side / CELLS_PER_TILE);
                match () {
                    () if ford(x, y) => 3,
                    () if river(y) => BLOCKED,
                    () => 1,
                }
            })
            .collect();
        let flow: Vec<u8> = (0..MAP * MAP)
            .map(|i| match river(i / MAP) {
                true => Flow::byte(Angle(0), 2),
                false => 0,
            })
            .collect();
        let units = units();
        let mut world = World::new(&MatchSetup {
            seed: 5,
            capacities: Capacities { regiments: 32 },
            units: &units.map(|u| u.0),
            map_tiles: MAP as u32,
            nav: &nav,
            teams: &[],
            ground: Ground {
                heights: &heights,
                water_level: WATER,
                flow: &flow,
                ..Ground::FLAT
            },
            champions: false,
            sky: match land {
                Land { winter: true, .. } => Sky {
                    spells: HARD,
                    year_ticks: 16 * MINUTE,
                    ..Sky::STILL
                },
                Land { rain: true, .. } => Sky {
                    spells: WET,
                    ..Sky::STILL
                },
                _ => Sky::STILL,
            },
            generals: false,
        });
        let mut start = [(0, 0); gc_sim::MAX_PARTIES];
        start[0] = (5000, 5000);
        start[1] = (5000, 5000);
        let buildings = buildings();
        assert!(world.conquest(&ConquestSetup {
            buildings: &buildings,
            units: &units.map(|u| u.1),
            structures: 512,
            start,
            victories: Victories {
                annihilation: land.fog,
                heart: false,
            },
            ..ConquestSetup::default()
        }));
        let terrain = Terrain::new(&nav, MAP as u32).with_heights(
            heights
                .iter()
                .map(|&h| f32::from(h) / gc_sim::terrain::HEIGHT_UNITS as f32)
                .collect(),
            f32::from(WATER) / gc_sim::terrain::HEIGHT_UNITS as f32,
        );
        let id = |i: usize| u16::try_from(i).unwrap();
        let kit = Kit {
            faction: Faction::EmberClans,
            economy: EconomyStyle::Shared,
            buildings: (buildings.iter().enumerate())
                .map(|(i, &stats)| KitBuilding { id: id(i), stats })
                .collect(),
            units: (units.iter().enumerate())
                .map(|(i, u)| KitUnit {
                    id: id(i),
                    unit: u.1,
                    fighter: !u.1.worker,
                })
                .collect(),
            all_workers: vec![WORKER],
            all_units: units.iter().map(|_| (Faction::EmberClans, 2)).collect(),
            turncoats: Vec::new(),
            starts: vec![HOME, ENEMY],
        };
        let mut bed = Bed {
            world,
            terrain,
            view: Perception::new(),
            kit,
        };
        for (party, at) in [(0, HOME), (1, ENEMY)] {
            bed.building(party, HALL, (at.x as i32 - 1, at.y as i32 - 1));
        }
        bed
    }

    /// Look at the world, as [`crate::Minds::tick`] does.
    pub fn look(&mut self) {
        if self.terrain.stale(self.world.terrain()) {
            self.terrain.follow(self.world.terrain());
        }
        let water = Water::of(&self.world);
        if self.terrain.seen_water() != water {
            self.terrain.read_water(&self.world, water);
        }
        self.view.capture(&self.world);
    }

    /// What player 0's mind of `level` senses now.
    pub fn sense(&self, level: Difficulty) -> Sense<'_> {
        Sense {
            world: &self.world,
            view: &self.view,
            kit: &self.kit,
            party: 0,
            now: self.view.tick,
            reaction: 4,
            terrain: &self.terrain,
            expand_after: u32::MAX,
            plan: Strategy::of(level),
            focus: None,
            push: None,
            caution: 0.8,
            river: RiverUse::of(level),
            casts_well: false,
        }
    }

    /// Give `party`'s `command`: whether the world took it.
    pub fn order(&mut self, party: u8, command: Command) -> bool {
        let r = self.world.tick(&[PlayerCommand {
            player: party,
            command,
        }]);
        self.look();
        r.commands_applied == 1
    }

    /// A tick with these orders.
    pub fn play(&mut self, orders: &[PlayerCommand]) {
        self.world.tick(orders);
        self.look();
    }

    pub fn run(&mut self, seconds: u32) {
        for _ in 0..seconds * TICKS_PER_SECOND {
            self.world.tick(&[]);
        }
        self.look();
    }

    /// A finished building of `party`'s with its corner at `tile`.
    pub fn building(&mut self, party: u8, building: u16, tile: (i32, i32)) -> StructureHandle {
        let spawn = Command::SpawnStructure {
            building,
            tile: (tile.0 as i16, tile.1 as i16),
            turn: 0,
        };
        assert!(self.order(party, spawn), "{building} at {tile:?}");
        self.at(tile).unwrap()
    }

    /// The structure with its corner at `tile`.
    pub fn at(&self, tile: (i32, i32)) -> Option<StructureHandle> {
        (self.world.structures()?.iter())
            .find(|v| v.tile == tile)
            .map(|v| v.handle)
    }

    /// A fresh regiment of `party`'s of type `unit` on tile `(x, y)`.
    pub fn regiment(&mut self, party: u8, unit: u16, (x, y): (i32, i32)) -> RegimentHandle {
        let before: Vec<_> = self.world.regiments.iter().map(|r| r.handle).collect();
        let half = |v: i32| Fx::from_int(v) + Fx::HALF;
        let spawn = Command::SpawnRegiment {
            unit,
            position: FxVec2::new(half(x), half(y)),
            facing: Angle(0),
        };
        assert!(self.order(party, spawn), "{unit} at {x}, {y}");
        (self.world.regiments.iter().map(|r| r.handle))
            .find(|h| !before.contains(h))
            .unwrap()
    }

    /// Draw `building` from tile `from` to `to` with a worker of `party`'s,
    /// `width` tiles wide, and run till it stands (two minutes at most).
    pub fn line(
        &mut self,
        party: u8,
        building: u16,
        (from, to): ((i32, i32), (i32, i32)),
        width: u8,
    ) {
        // (Beside a channel's first tile: one stood on isn't dug.)
        let by = match (building, from.0 == to.0, from.1 < RIVER.start) {
            (CHANNEL, true, _) => (from.0 + 2, from.1),
            (CHANNEL, false, true) => (from.0, from.1 - 2),
            (CHANNEL, false, false) => (from.0, from.1 + 2),
            _ => from,
        };
        let hand = self.regiment(party, WORKER, by);
        let c = |v: i32| (2 * v + 1) as i16;
        let path = DrawnPath::new(&[(c(from.0), c(from.1)), (c(to.0), c(to.1))], |_| true).unwrap();
        let draw = Command::DrawLine {
            regiment: Some(hand),
            building,
            path,
            width,
        };
        assert!(self.order(party, draw), "{building} from {from:?}");
        let line = Line {
            path,
            width,
            old: false,
        };
        for _ in 0..120 {
            self.run(1);
            let done = |v: gc_sim::StructureView| v.building != building || v.finished();
            if self.world.structures().unwrap().iter().all(done) && self.world.plans().is_empty() {
                // A tile its worker stood on is left out: drawn again.
                let left = self.world.line_fits(party, building, &line);
                if [BANK, PALISADE].contains(&building)
                    && left.is_ok_and(|l| l.iter().any(|t| t.fits.is_ok()))
                {
                    self.order(party, draw);
                    continue;
                }
                // (Channels fill once a second.)
                self.run(2);
                return;
            }
        }
        panic!("{building} never finished");
    }

    /// A wall of `party`'s of pieces of `building` right across the map
    /// along row `y`, with a gate three wide from column `gate`.
    pub fn wall_across(&mut self, party: u8, building: u16, y: i32, gate: i32) -> StructureHandle {
        for x in (0..MAP).filter(|x| !(gate..gate + 3).contains(x)) {
            let spawn = Command::SpawnStructure {
                building,
                tile: (x as i16, y as i16),
                turn: 0,
            };
            let r = self.world.tick(&[PlayerCommand {
                player: party,
                command: spawn,
            }]);
            assert_eq!(r.commands_applied, 1, "{x}, {y}");
        }
        let turned = Command::SpawnStructure {
            building: GATEHOUSE,
            tile: (gate as i16, y as i16),
            turn: 1,
        };
        assert!(self.order(party, turned));
        self.at((gate, y)).unwrap()
    }

    /// Beat the wall tile at `tile` down to `wear` with foot of `party`'s
    /// from `by`, who then go.
    pub fn wear_down(&mut self, party: u8, tile: (i32, i32), by: (i32, i32), wear: Wear) {
        let structure = self.at(tile).unwrap();
        let regiment = self.regiment(party, FOOT, by);
        assert!(self.order(
            party,
            Command::AttackStructure {
                regiment,
                structure
            }
        ));
        for _ in 0..600 * TICKS_PER_SECOND {
            let st = self.world.structures().unwrap();
            if st.get(structure).is_none_or(|v| v.wear == wear) {
                break;
            }
            self.world.tick(&[]);
        }
        assert!(self.order(party, Command::RemoveRegiment { regiment }));
        let st = self.world.structures().unwrap();
        assert_eq!(st.get(structure).map(|v| v.wear), Some(wear));
    }

    /// Dam the river at column `x` for `party`, and wait till it holds.
    pub fn dam_at(&mut self, party: u8, x: i32) {
        self.line(party, DAM, ((x, RIVER.start - 2), (x, RIVER.end + 1)), 3);
        let rivers = self.world.flood().rivers();
        assert!(
            rivers.dams().iter().any(gc_sim::rivers::dams::Dam::holding),
            "holds"
        );
    }

    /// Take the dam's tile at `at` away and run till the dam breaks.
    pub fn breach(&mut self, at: (i32, i32)) {
        let structure = self.at(at).expect("a tile there");
        assert!(self.order(0, Command::RemoveStructure { structure }));
        self.run(3);
    }

    /// Rain on till the ford runs too high for engines, foot wading it yet.
    pub fn raise_the_ford(&mut self) {
        let (x, y) = (48, RIVER.start);
        for _ in 0..600 {
            let rivers = self.world.flood().rivers();
            if rivers.too_high_for_engines(x, y) && !rivers.shuts(x, y) {
                return;
            }
            self.run(1);
        }
        panic!("the ford never rose");
    }

    /// Run into the hard winter till the deep river bears foot.
    pub fn freeze(&mut self) {
        while !self.world.flood().ice().thick() {
            assert!(self.world.tick_count() < 16 * MINUTE, "never freezes");
            self.run(1);
        }
    }

    /// Run on till the ice has gone.
    pub fn thaw(&mut self) {
        while self.world.flood().ice().thick() {
            self.run(1);
        }
    }
}

/// The roster: a worker, foot, heavy horse and a siege engine.
fn units() -> [(UnitStats, ConquestUnit); 6] {
    let worker = UnitStats {
        models: 1,
        files: 1,
        turn_rate: 180 * 65_536 / 360,
        ..DRILL_UNITS[0]
    };
    let heavy = UnitStats {
        models: 12,
        files: 4,
        mass: Mass::Heavy,
        ..DRILL_UNITS[0]
    };
    let archer = *DRILL_UNITS.iter().find(|u| u.range > Fx::ZERO).unwrap();
    let spear = UnitStats {
        reach: true,
        ..DRILL_UNITS[0]
    };
    let fighter = ConquestUnit {
        supply: 2,
        tier: 1,
        ..ConquestUnit::default()
    };
    let foot = ConquestUnit {
        mans_walls: true,
        ..fighter
    };
    [
        (
            worker,
            ConquestUnit {
                worker: true,
                supply: 1,
                tier: 1,
                clearing: gc_sim::clearing::ClearStyle::STANDARD,
                ..ConquestUnit::default()
            },
        ),
        (DRILL_UNITS[0], foot),
        (heavy, fighter),
        (
            heavy,
            ConquestUnit {
                breaker: Breaker::Siege,
                ..fighter
            },
        ),
        (archer, foot),
        (spear, foot),
    ]
}

fn buildings() -> Vec<BuildingStats> {
    let hall = BuildingStats {
        role: Role::Main,
        tier: 2,
        upgrades_from: None,
        cost_grub: 60,
        cost_marrow: 0,
        build_ticks: 100,
        hp: 600,
        armour: Armour::Structure,
        width: 3,
        depth: 3,
        supply: 100,
        flags: DROP_OFF_GRUB,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: WallTwist::None,
        trap: Trap::None,
    };
    let house = BuildingStats {
        role: Role::Housing,
        tier: 1,
        cost_grub: 10,
        build_ticks: 20,
        hp: 300,
        width: 1,
        depth: 1,
        flags: 0,
        supply: 0,
        ..hall
    };
    let line = |role, upgrades_from| BuildingStats {
        role,
        upgrades_from,
        flags: LINE,
        ..house
    };
    vec![
        hall,
        line(Role::Bridge, None),
        house,
        line(Role::Dam, None),
        line(Role::Wall, None),
        line(Role::Wall, Some(PALISADE)),
        line(Role::Bank, None),
        line(Role::Channel, None),
        BuildingStats {
            role: Role::Wall,
            flags: GATE,
            depth: 3,
            ..house
        },
        BuildingStats {
            role: Role::Production,
            width: 3,
            depth: 3,
            ..house
        },
        line(Role::Wall, Some(STONE)),
        line(Role::Barricade, None),
    ]
}
