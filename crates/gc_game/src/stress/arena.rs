//! A flat test map to paint rivers, woods and thicket on, made by the
//! game's own map maker, played with the real game data (every faction's
//! units and buildings), and the orders the scenarios give on it.

use core::ops::Range;
use std::cell::OnceCell;

use gc_fixed::{Angle, Fx, FxVec2};
use gc_map::Map;
use gc_map::def::{CoverKind, CoverOp, MapDef, Mode, Shape, SizeClass, Symmetry, TerrainOp};
use gc_sim::formation::GroupMember;
use gc_sim::siege::{HoldingKind, HoldingSetup, LineSetup, SiegeSetup, WorkSetup};
use gc_sim::terrain::Cover;
use gc_sim::{
    Capacities, Command, ConquestSetup, MatchSetup, PlayerCommand, PlayerId, RegimentHandle,
    RegimentView, StructureHandle, World,
};

pub(crate) use crate::headless::Real;

/// Dry ground, the water line and a river's bed, in sixteenths of a tile
/// (as a map file writes them): the river is a tile and a half deep, far
/// past wading.
const LAND: i32 = 40;
const WATER_LINE: i32 = 24;
const RIVER_BED: i32 = 0;
const FORD_BED: i32 = 20;

/// A square map `tiles` across, open and flat until painted, made by the
/// game's own map maker (`gc_map`) from a description, as a map file is:
/// the same heights, river banks, woods and thicket rules as a real match.
pub(crate) struct Arena {
    def: MapDef,
    /// The map, made the first time it is asked for; painting after that
    /// is a mistake.
    map: OnceCell<Map>,
    /// Which way the rivers run, if they run at all (see
    /// [`Arena::flowing`]).
    flowing: Option<Angle>,
    /// Highland water: the tiles and the level its water stands at, in
    /// sixteenths of a tile (see [`Arena::high_water`]).
    high: Vec<(Range<i32>, Range<i32>, i32)>,
}

impl Arena {
    pub fn new(tiles: u32) -> Arena {
        Arena {
            def: MapDef {
                name: "Stress arena".into(),
                size: SizeClass::Field(tiles as i32),
                symmetry: Symmetry::None,
                players: 2,
                base: LAND,
                water: WATER_LINE,
                noise: None,
                grown: None,
                terrain: Vec::new(),
                cover: Vec::new(),
                land: Vec::new(),
                objects: Vec::new(),
                rivers: Vec::new(),
                lakes: Vec::new(),
                siege: None,
                set_pieces: Vec::new(),
            },
            map: OnceCell::new(),
            flowing: None,
            high: Vec::new(),
        }
    }

    /// Its rivers run along `way` at a steady pace, as a grown map's do:
    /// they have stretches, rise in rain and flood (docs/39), and carry
    /// debris down to the bridges.
    pub fn flowing(&mut self, way: Angle) {
        assert!(self.map.get().is_none(), "set after the map was made");
        self.flowing = Some(way);
    }

    /// The tiles with x in `xs` and y in `ys` as a map shape.
    fn rect(xs: Range<i32>, ys: Range<i32>) -> Shape {
        assert!(!xs.is_empty() && !ys.is_empty(), "nothing to paint");
        Shape::Rect {
            min: (xs.start, ys.start),
            max: (xs.end, ys.end),
        }
    }

    fn paint(&mut self) -> &mut MapDef {
        assert!(self.map.get().is_none(), "painted after the map was made");
        &mut self.def
    }

    /// Deep water no one wades (a bridge crosses it). Its banks are sheer,
    /// so, as on a real map, the half of each bank tile next to the water
    /// is blocked to the march too.
    pub fn river(&mut self, xs: Range<i32>, ys: Range<i32>) {
        self.water(xs, ys, RIVER_BED);
    }

    /// Water shallow enough to wade (a quarter of a tile deep): a ford,
    /// shut while its river floods.
    pub fn ford(&mut self, xs: Range<i32>, ys: Range<i32>) {
        self.water(xs, ys, FORD_BED);
    }

    /// A ford an army can march across: its banks shelve down to it over
    /// `edge` tiles, as a made map's do (the banks of [`Arena::ford`] are
    /// as sheer as the river's it is painted over).
    pub fn shelving_ford(&mut self, xs: Range<i32>, ys: Range<i32>, edge: i32) {
        let shape = Arena::rect(xs, ys);
        self.paint().terrain.push(TerrainOp {
            shape,
            mode: Mode::Set,
            height: FORD_BED,
            edge,
            to: None,
        });
    }

    /// Deep water whose banks shelve down to it over `edge` tiles,
    /// three quarters of a tile deep: nobody wades it, until a dam above runs it low.
    pub fn shelving_river(&mut self, xs: Range<i32>, ys: Range<i32>, edge: i32) {
        let shape = Arena::rect(xs, ys);
        self.paint().terrain.push(TerrainOp {
            shape,
            mode: Mode::Set,
            height: WATER_LINE - 12,
            edge,
            to: None,
        });
    }

    /// Water over a bed at `bed`.
    fn water(&mut self, xs: Range<i32>, ys: Range<i32>, bed: i32) {
        let shape = Arena::rect(xs, ys);
        self.paint().terrain.push(TerrainOp {
            shape,
            mode: Mode::Set,
            height: bed,
            edge: 0,
            to: None,
        });
    }

    /// A flat plateau over the tiles, `height` sixteenths of a tile up,
    /// its sides falling to the plain over `edge` tiles.
    pub fn plateau(&mut self, xs: Range<i32>, ys: Range<i32>, height: i32, edge: i32) {
        let shape = Arena::rect(xs, ys);
        self.paint().terrain.push(TerrainOp {
            shape,
            mode: Mode::Set,
            height,
            edge,
            to: None,
        });
    }

    /// Highland water, as a grown map's (docs/27 stage 5): its bed at
    /// `bed` and its water at its own `level` (sixteenths of a tile), not
    /// the map's line. Paint it on ground higher than `level` all round,
    /// as the map maker keeps it in its banks.
    pub fn high_water(&mut self, xs: Range<i32>, ys: Range<i32>, bed: i32, level: i32) {
        assert!(bed < level && level > WATER_LINE, "not water over its bed");
        self.water(xs.clone(), ys.clone(), bed);
        self.high.push((xs, ys, level));
    }

    /// A hill `height` tiles high with a flat top `r` tiles round `at`,
    /// its sides falling to the plain over `edge` tiles: steep going (a
    /// regiment can climb it, slowly) when that is between 0.6 and 1.2
    /// tiles of rise a tile, a cliff when steeper.
    pub fn hill(&mut self, at: (i32, i32), r: i32, height: i32, edge: i32) {
        self.paint().terrain.push(TerrainOp {
            shape: Shape::Disc { at, r },
            mode: Mode::Raise,
            height: LAND + height * 16,
            edge,
            to: None,
        });
    }

    /// The walking grid's cost of the cell under a point (see
    /// `gc_sim::nav`'s `BLOCKED`, `OPEN`, `STEEP` and `FORD`), the grid
    /// built once.
    pub fn costs(&self) -> impl Fn(FxVec2) -> u8 {
        let map = self.map();
        let side = map.tiles as i32 * gc_sim::nav::CELLS_PER_TILE;
        let costs = map.nav_costs();
        move |p| {
            let cell = |v: Fx| {
                (v * gc_sim::nav::CELLS_PER_TILE)
                    .floor_int()
                    .clamp(0, side - 1)
            };
            costs[(cell(p.y) * side + cell(p.x)) as usize]
        }
    }

    /// The ground as the computer players see it, built from the map as a
    /// match does.
    pub fn ai_terrain(&self) -> gc_ai::Terrain {
        let map = self.map();
        gc_match::terrain_view::ai_terrain(map, &map.nav_costs())
    }

    /// Woods: they hide regiments in them and slow the march.
    pub fn woods(&mut self, xs: Range<i32>, ys: Range<i32>) {
        self.cover(xs, ys, CoverKind::Wood);
    }

    /// Thicket: woods no one marches through.
    pub fn thicket(&mut self, xs: Range<i32>, ys: Range<i32>) {
        self.cover(xs, ys, CoverKind::Thicket);
    }

    fn cover(&mut self, xs: Range<i32>, ys: Range<i32>, kind: CoverKind) {
        let shape = Arena::rect(xs, ys);
        self.paint().cover.push(CoverOp { shape, kind });
    }

    /// The map as painted.
    pub fn map(&self) -> &Map {
        self.map.get_or_init(|| {
            let mut map = Map::from_def(&self.def);
            if let Some(way) = self.flowing {
                let byte = gc_sim::Flow::byte(way, 2);
                map.flow = (map.heights.iter())
                    .map(|&h| if h < map.water { byte } else { 0 })
                    .collect();
            }
            if !self.high.is_empty() {
                let n = map.tiles as i32;
                map.levels = vec![0; (n * n) as usize];
                for (xs, ys, level) in &self.high {
                    let units = (level * gc_sim::terrain::HEIGHT_UNITS as i32 / 16) as u16;
                    for y in ys.clone() {
                        for x in xs.clone() {
                            map.levels[(y * n + x) as usize] = units;
                        }
                    }
                }
            }
            map
        })
    }

    /// The map and tile `(x, y)`'s place in its rows, if it is on it.
    fn tile(&self, x: i32, y: i32) -> Option<(&Map, usize)> {
        let map = self.map();
        let n = map.tiles as i32;
        ((0..n).contains(&x) && (0..n).contains(&y)).then(|| (map, (y * n + x) as usize))
    }

    /// Whether tile `(x, y)` is under water (its own level's, on highland
    /// water).
    pub fn is_river(&self, x: i32, y: i32) -> bool {
        self.tile(x, y)
            .is_some_and(|(m, t)| m.heights[t] < m.level_of(t))
    }

    /// Whether tile `(x, y)` is woods or thicket.
    pub fn is_woods(&self, x: i32, y: i32) -> bool {
        self.tile(x, y)
            .is_some_and(|(m, t)| m.cover[t] == Cover::Wood as u8)
    }

    /// A two-player Conquest world on this map with every faction's units
    /// and buildings, each player with `stores` Grub and Marrow, nobody
    /// winning however it goes.
    pub fn world(&self, real: &Real, seed: u64, stores: u32) -> World {
        self.world_under(real, seed, stores, gc_sim::Sky::STILL)
    }

    /// [`Arena::world`] under `sky`'s weather.
    pub fn world_under(&self, real: &Real, seed: u64, stores: u32, sky: gc_sim::Sky) -> World {
        self.world_of(real, seed, stores, sky, 2)
    }

    /// [`Arena::world_under`] for `players` players, each on a side of
    /// their own.
    pub fn world_of(
        &self,
        real: &Real,
        seed: u64,
        stores: u32,
        sky: gc_sim::Sky,
        players: usize,
    ) -> World {
        self.world_with(real, seed, stores, sky, &vec![None; players], &[])
    }

    /// A Conquest world on this map with each player's faction meter, from
    /// `factions` (`None` earns none), the factions' powers and the
    /// neutral trade posts (hamlets) `posts`, in tiles, under a still sky.
    pub fn world_for(
        &self,
        real: &Real,
        seed: u64,
        stores: u32,
        factions: &[Option<gc_data::Faction>],
        posts: &[FxVec2],
    ) -> World {
        self.world_with(real, seed, stores, gc_sim::Sky::STILL, factions, posts)
    }

    fn world_with(
        &self,
        real: &Real,
        seed: u64,
        stores: u32,
        sky: gc_sim::Sky,
        factions: &[Option<gc_data::Faction>],
        posts: &[FxVec2],
    ) -> World {
        let players = factions.len();
        let teams: Vec<u8> = (0..players as u8).collect();
        let map = self.map();
        let nav = map.sim_nav_costs();
        let mut world = World::new(&MatchSetup {
            seed,
            capacities: Capacities { regiments: 128 },
            units: &real.units,
            map_tiles: map.tiles,
            nav: &nav,
            teams: &teams,
            ground: map.ground(),
            champions: false,
            sky,
            generals: false,
        });
        let mut start = [(0, 0); gc_sim::MAX_PARTIES];
        let mut meters = [gc_sim::Meter::NotBuilt; gc_sim::MAX_PARTIES];
        for (p, f) in factions.iter().enumerate() {
            start[p] = (stores, stores);
            if let Some(f) = *f {
                meters[p] = crate::conquest::faction_meter(&real.data, f);
            }
        }
        // Without a meter nobody can use a power: leave them out, as the
        // worlds of the scenarios before these were made.
        let powers: Vec<_> = (real.data.powers.iter())
            .filter(|_| factions.iter().any(Option::is_some))
            .map(crate::conquest::power_of)
            .collect();
        // Nor has a side without a faction anything to study.
        let research: Vec<_> = (real.data.research.iter())
            .filter(|_| factions.iter().any(Option::is_some))
            .map(crate::conquest::study_of)
            .collect();
        assert!(world.conquest(&ConquestSetup {
            buildings: &real.table.stats,
            units: &real.conquest_units,
            structures: 1024,
            start,
            posts,
            powers: &powers,
            meters,
            research: &research,
            ..ConquestSetup::default()
        }));
        world
    }
}

/// A heavy squall from 10 to 20 seconds in, after fair weather: on a map
/// whose rivers run ([`Arena::flowing`]) it rolls a flood front whose
/// band the world's seed decides (docs/39).
pub(crate) const SQUALL: &[gc_sim::sky::Spell] = {
    use gc_sim::sky::{Spell, Weather, WeatherKind};
    const SECOND: u32 = gc_sim::TICKS_PER_SECOND;
    &[
        Spell {
            at: 0,
            weather: Weather::FAIR,
        },
        Spell {
            at: 10 * SECOND,
            weather: Weather {
                kind: WeatherKind::Rain,
                strength: 255,
                cloud: 255,
                wind: (0, 0),
            },
        },
        Spell {
            at: 20 * SECOND,
            weather: Weather::FAIR,
        },
    ]
};

/// [`SQUALL`] as the sky of a match.
pub(crate) fn squall() -> gc_sim::Sky<'static> {
    gc_sim::Sky {
        spells: SQUALL,
        ..gc_sim::Sky::STILL
    }
}

/// A world seed whose squall rolls a catastrophic front on an arena with
/// one flowing river and a ford at its head (the scenarios check it does).
pub(crate) const CATASTROPHIC_SEED: u64 = 23;

/// The middle of tile `(x, y)`.
pub(crate) fn centre(x: i32, y: i32) -> FxVec2 {
    FxVec2::new(Fx::from_ratio(2 * x + 1, 2), Fx::from_ratio(2 * y + 1, 2))
}

/// Facing east, south and west.
pub(crate) const EAST: Angle = Angle(0);
pub(crate) const SOUTH: Angle = Angle(0x4000);
pub(crate) const WEST: Angle = Angle(0x8000);

/// Put down `regiments` (unit, where) of `player`'s in one tick, and their
/// handles in the same order. Setting up, so the tick is not timed.
pub(crate) fn spawn(
    world: &mut World,
    player: PlayerId,
    regiments: &[(u16, FxVec2)],
    facing: Angle,
) -> Vec<RegimentHandle> {
    let before: Vec<RegimentHandle> = world.regiments.iter().map(|r| r.handle).collect();
    let orders: Vec<PlayerCommand> = regiments
        .iter()
        .map(|&(unit, position)| PlayerCommand {
            player,
            command: Command::SpawnRegiment {
                unit,
                position,
                facing,
            },
        })
        .collect();
    let stats = world.tick(&orders);
    assert_eq!(
        stats.commands_applied as usize,
        orders.len(),
        "spawn refused"
    );
    // Handles are handed out in order, so the new ones come in the order
    // they were asked for.
    let mut new: Vec<RegimentHandle> = world
        .regiments
        .iter()
        .map(|r| r.handle)
        .filter(|h| !before.contains(h))
        .collect();
    new.sort_unstable_by_key(|h| h.index);
    new
}

/// `army`'s regiments as a group order takes them.
pub(crate) fn members(real: &Real, world: &World, army: &[RegimentHandle]) -> Vec<GroupMember> {
    of(world, army)
        .map(|v| GroupMember::of(&v, &real.units[usize::from(v.unit)]))
        .collect()
}

/// A Timber Bridge of `player` 0's across columns `span`, rows `rows`
/// deep, and each tile with its handle, row by row within each column.
pub(crate) fn timber_bridge(
    real: &Real,
    world: &mut World,
    span: core::ops::RangeInclusive<i32>,
    rows: Range<i32>,
) -> Vec<((i32, i32), StructureHandle)> {
    let bridge = real.building("Timber Bridge");
    let tiles: Vec<_> = span
        .flat_map(|x| rows.clone().map(move |y| (x, y)))
        .collect();
    let deck: Vec<_> = tiles.iter().map(|&t| (bridge, t, 0)).collect();
    tiles.into_iter().zip(put_up(world, 0, &deck)).collect()
}

/// Draw player 0's Stone Weir (Ember's dam) straight across the river,
/// `span` from west to east and its walkway 3 rows deep from `row`, laid
/// by a worker that starts at tile `from`, then lay it untimed (this is
/// the setting up): until it holds and fills to the crest. Returns the
/// tick it was full at, or `None` if it never filled.
pub(crate) fn raise_dam(
    real: &Real,
    world: &mut World,
    span: core::ops::RangeInclusive<i32>,
    row: i32,
    from: (i32, i32),
) -> Option<u32> {
    let worker =
        crate::conquest_golden::Kit::of(&real.data, &real.table, gc_data::Faction::EmberClans)
            .worker;
    let builder = spawn(world, 0, &[(worker, centre(from.0, from.1))], EAST)[0];
    let path = gc_sim::drawn::DrawnPath::straight((*span.start(), row + 1), (*span.end(), row + 1));
    let weir = real.building("Stone Weir");
    let drawn = world.tick(&[order(
        0,
        Command::DrawLine {
            regiment: Some(builder),
            building: weir,
            path,
            width: 3,
        },
    )]);
    if drawn.commands_applied != 1 {
        let why = world.dam_preview(0, weir, &gc_sim::walls::Line::drawn(path, 3));
        panic!("the dam is refused: {why:?}");
    }
    let held = until_ticks(world, 900, |w| {
        w.flood()
            .rivers()
            .dams()
            .first()
            .is_some_and(gc_sim::rivers::dams::Dam::holding)
    });
    assert!(held.is_some(), "the dam is built");
    until_ticks(world, 400, |w| {
        w.flood().rivers().dam_level(0) >= gc_sim::rivers::dams::DAM_CREST
    })
}

/// Tick `world` (untimed) until `done` holds, for at most `limit` game
/// seconds. The tick it held at, if it did.
pub(crate) fn until_ticks(
    world: &mut World,
    limit: u32,
    done: impl Fn(&World) -> bool,
) -> Option<u32> {
    for _ in 0..limit * gc_sim::TICKS_PER_SECOND {
        if done(world) {
            return Some(world.tick_count());
        }
        world.tick(&[]);
    }
    done(world).then(|| world.tick_count())
}

/// Whether `p` is over the river with no standing deck under it.
pub(crate) fn in_water(arena: &Arena, world: &World, p: FxVec2) -> bool {
    let tile = (p.x.floor_int(), p.y.floor_int());
    arena.is_river(tile.0, tile.1) && !(world.structures().unwrap().iter()).any(|v| v.tile == tile)
}

/// Put up player 0's Palisade right across a map of `tiles`, along `row`,
/// with one Gate in it from `gate_x` east (turned a quarter, so its long
/// side runs along the wall); the columns the Gate takes.
pub(crate) fn gated_wall(
    real: &Real,
    world: &mut World,
    tiles: u32,
    row: i32,
    gate_x: i32,
) -> core::ops::Range<i32> {
    let (palisade, gate) = (real.building("Palisade"), real.building("Gate"));
    let stats = &real.table.stats[usize::from(gate)];
    let span = gate_x..gate_x + i32::from(stats.width.max(stats.depth));
    let mut wall: Vec<_> = (0..tiles as i32)
        .filter(|x| !span.contains(x))
        .map(|x| (palisade, (x, row), 0))
        .collect();
    wall.push((gate, (gate_x, row), 1));
    put_up(world, 0, &wall);
    span
}

/// Put up finished buildings of `player`'s, each (building, north-west
/// tile, turn), all in one tick, and their handles in the same order.
/// Setting up, so the tick is not timed.
pub(crate) fn put_up(
    world: &mut World,
    player: PlayerId,
    pieces: &[(u16, (i32, i32), u8)],
) -> Vec<StructureHandle> {
    let orders: Vec<PlayerCommand> = (pieces.iter())
        .map(|&(building, (x, y), turn)| PlayerCommand {
            player,
            command: Command::SpawnStructure {
                building,
                tile: (x as i16, y as i16),
                turn,
            },
        })
        .collect();
    let stats = world.tick(&orders);
    assert_eq!(
        stats.commands_applied as usize,
        pieces.len(),
        "buildings refused"
    );
    let s = world.structures().unwrap();
    (pieces.iter())
        .map(|&(_, tile, _)| {
            (s.iter())
                .find(|v| v.tile == tile && v.owner == player)
                .unwrap()
                .handle
        })
        .collect()
}

/// The structure on tile `at`, if one stands there.
pub(crate) fn structure_at(world: &World, at: (i32, i32)) -> Option<StructureHandle> {
    (world.structures()?.iter())
        .find(|v| v.tile == at)
        .map(|v| v.handle)
}

/// How wide the map of a [`walled_siege`] is, in tiles.
pub(crate) const WALLED_TILES: u32 = 96;

/// A Siege on flat ground: player 0 attacks, and player 1's Stone Wall runs
/// right across the map on row `wall_y`, with player 1's `works` beside it.
pub(crate) fn walled_siege(real: &Real, seed: u64, wall_y: i32, works: &[WorkSetup]) -> World {
    let mut world = Arena::new(WALLED_TILES).world(real, seed, 5_000);
    let laid = world.siege(&SiegeSetup {
        attackers: 1,
        clock_ticks: 0,
        attacker_percent: 130,
        holdings: &[HoldingSetup {
            at: FxVec2::from_ints(88, 88),
            act: 3,
            last: true,
            adds_time: false,
            holder: Some(1),
            kind: HoldingKind::Ground,
        }],
        works,
        lines: &[LineSetup {
            building: real.building("Stone Wall"),
            from: (0, wall_y as i16),
            to: ((WALLED_TILES - 1) as i16, wall_y as i16),
            owner: 1,
            hp_percent: 100,
        }],
        beacons: &[],
        relief: &[],
        ways: &[],
        dams: &[],
        ramps: &[],
        hosts: &[],
    });
    assert!(laid, "the Siege is laid");
    world
}

/// March `regiment` of `player`'s to `to`.
/// Player `player` gives `command`.
pub(crate) fn order(player: PlayerId, command: Command) -> PlayerCommand {
    PlayerCommand { player, command }
}

/// Hit points regiment `h` has left.
pub(crate) fn hp(world: &World, h: RegimentHandle) -> u32 {
    (world.regiments.model_hp(h)).map_or(0, |hp| hp.iter().map(|&x| u32::from(x)).sum())
}

pub(crate) fn move_to(player: PlayerId, regiment: RegimentHandle, to: FxVec2) -> PlayerCommand {
    move_with(player, regiment, to, 0)
}

/// March `regiment` of `player`'s to `to` in the player's brigade
/// `brigade` (0: on its own).
pub(crate) fn move_with(
    player: PlayerId,
    regiment: RegimentHandle,
    to: FxVec2,
    brigade: u16,
) -> PlayerCommand {
    PlayerCommand {
        player,
        command: Command::MoveTo {
            regiment,
            target: to,
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            brigade,
        },
    }
}

/// The regiments of `regiments` still on the field.
pub(crate) fn of<'a>(
    world: &'a World,
    regiments: &'a [RegimentHandle],
) -> impl Iterator<Item = RegimentView> + 'a {
    (world.regiments.iter()).filter(|r| regiments.contains(&r.handle))
}

/// Soldiers alive in `regiments`.
pub(crate) fn soldiers(world: &World, regiments: &[RegimentHandle]) -> u32 {
    of(world, regiments).map(|r| u32::from(r.models)).sum()
}

/// The middle of the `i`th tile of a grid from `origin`, `per_row` across
/// and `step` tiles apart.
pub(crate) fn grid(origin: (i32, i32), per_row: usize, step: (i32, i32), i: usize) -> FxVec2 {
    let (col, row) = ((i % per_row) as i32, (i / per_row) as i32);
    centre(origin.0 + col * step.0, origin.1 + row * step.1)
}

/// Orders for each of `attackers` (of `player`'s) to attack the nearest
/// regiment of `foe`'s.
pub(crate) fn attack_nearest(
    world: &World,
    player: PlayerId,
    attackers: &[RegimentHandle],
    foe: PlayerId,
) -> Vec<PlayerCommand> {
    let foes: Vec<_> = world.regiments.iter().filter(|r| r.owner == foe).collect();
    (world.regiments.iter())
        .filter(|r| attackers.contains(&r.handle))
        .filter_map(|r| {
            let target = foes
                .iter()
                .min_by_key(|f| (f.position - r.position).length_sq_raw())?;
            Some(PlayerCommand {
                player,
                command: Command::Attack {
                    regiment: r.handle,
                    target: target.handle,
                },
            })
        })
        .collect()
}

/// What a march found: when every regiment still on the field stood at
/// its goal, how close that came to the best pace, and the losses.
pub(crate) struct March {
    /// The tick every regiment still on the field was standing within
    /// [`NEAR`] of its goal, or `None` if the limit came first.
    pub done: Option<u32>,
    /// With `done`: the tick the first of them came to stand there for
    /// good.
    pub first: Option<u32>,
    /// The slowest regiment's straight march over open ground, in ticks:
    /// the best the army could do.
    pub ideal: u32,
    /// Soldiers at the start and at the end.
    pub soldiers: (u32, u32),
    /// The longest any regiment stood stuck on its way, in ticks: short of
    /// its goal and getting under [`HEADWAY`] nearer it (walking in place,
    /// waiting its turn, or going round).
    pub stuck: u32,
    /// Regiment-ticks in disorder from crowding into friends (jostling).
    pub disorder: u32,
    /// The limit, in seconds.
    limit: u32,
}

impl March {
    /// The ideal time as a percent of the time taken (100 is a straight
    /// march on open ground with nothing in the way), or 0 if never done.
    pub fn pace_percent(&self) -> u32 {
        self.done.map_or(0, |t| self.ideal * 100 / t.max(1))
    }

    /// Report the march and check it: every regiment there and standing
    /// within the limit, at least `min_pace` percent of the straight
    /// march's pace, and no soldier lost.
    pub fn report(&self, report: &mut super::Report, min_pace: u32) {
        let pace = self.pace_percent();
        report.metric("soldiers", self.soldiers.0);
        report.metric("all arrived and standing", super::seconds(self.done));
        report.metric(
            "straight march on open ground",
            super::seconds(Some(self.ideal)),
        );
        report.metric("pace, percent of the straight march", pace);
        report.metric("longest stuck", super::seconds(Some(self.stuck)));
        report.metric(
            "regiment-seconds in disorder from crowding",
            format!(
                "{:.1}",
                self.disorder as f32 / gc_sim::TICKS_PER_SECOND as f32
            ),
        );
        report.check(
            format!("every regiment arrives and stands within {} s", self.limit),
            self.done.is_some(),
        );
        report.check(
            format!("at least {min_pace}% of the straight march's pace"),
            pace >= min_pace,
        );
        report.check("no soldier lost", self.soldiers.1 == self.soldiers.0);
    }
}

/// How near its goal a regiment must stand to have arrived.
const NEAR: Fx = Fx::from_int(3);
/// Headway a regiment must make for it not to be stuck.
const HEADWAY: Fx = Fx::from_ratio(1, 4);

/// March each of `army` to the goal of the same place in `goals`, ticking
/// (timed) for at most `limit` seconds, calling `each` with the tick after
/// every tick.
pub(crate) fn march(
    real: &Real,
    world: &mut World,
    report: &mut super::Report,
    army: &[RegimentHandle],
    goals: &[FxVec2],
    limit: u32,
    each: impl FnMut(u32, &World),
) -> March {
    march_as(real, world, report, army, goals, 0, limit, each)
}

/// [`march`], the moves ordered as their owner's brigade `brigade` (0: each
/// on its own).
#[allow(clippy::too_many_arguments)]
pub(crate) fn march_as(
    real: &Real,
    world: &mut World,
    report: &mut super::Report,
    army: &[RegimentHandle],
    goals: &[FxVec2],
    brigade: u16,
    limit: u32,
    mut each: impl FnMut(u32, &World),
) -> March {
    assert_eq!(army.len(), goals.len());
    let tps = f64::from(gc_sim::TICKS_PER_SECOND);
    let mut ideal = 0;
    let mut orders = Vec::new();
    for (r, &g) in army.iter().zip(goals) {
        let v = of(world, core::slice::from_ref(r))
            .next()
            .expect("on the field");
        // Tiles over tiles a second: the fixed point's scale cancels.
        let (tiles, speed) = (
            (g - v.position).length(),
            real.units[usize::from(v.unit)].speed,
        );
        ideal = ideal.max((f64::from(tiles.raw()) / f64::from(speed.raw().max(1)) * tps) as u32);
        orders.push(move_with(v.owner, *r, g, brigade));
    }
    let start = soldiers(world, army);
    report.tick(world, &orders);
    each(0, world);
    // How near each regiment had come to its goal when it last made
    // headway, and when.
    let mut headway: Vec<(Fx, u32)> = (army.iter().zip(goals))
        .map(|(&r, g)| {
            let at = of(world, &[r]).next().map_or(*g, |v| v.position);
            ((*g - at).length(), 0)
        })
        .collect();
    let mut stuck = 0;
    let (mut done, mut disorder) = (None, 0);
    // Since when each has stood at its goal.
    let mut stood = vec![None; army.len()];
    for t in 1..=limit * gc_sim::TICKS_PER_SECOND {
        report.tick(world, &[]);
        each(t, world);
        disorder += of(world, army).filter(|v| v.disorder > 0).count() as u32;
        // Every regiment still on the field there and standing (losses
        // are checked on their own).
        let (mut alive, mut there) = (0, 0);
        for v in of(world, army) {
            let i = army.iter().position(|&r| r == v.handle).unwrap();
            let left = (goals[i] - v.position).length();
            let near = left <= NEAR;
            alive += 1;
            there += usize::from(!v.moving && near);
            stood[i] = (!v.moving && near).then(|| stood[i].unwrap_or(t));
            let last = &mut headway[i];
            if near || left + HEADWAY < last.0 {
                *last = (left, t);
            }
            stuck = stuck.max(t - last.1);
        }
        if alive > 0 && there == alive {
            done = Some(t);
            break;
        }
    }
    March {
        done,
        first: done.and(stood.iter().flatten().min().copied()),
        ideal,
        soldiers: (start, soldiers(world, army)),
        stuck,
        disorder,
        limit,
    }
}

/// The map maker paints what the scenarios ask for, corners and map
/// edges included: a river exactly as wide as asked and blocked to the
/// march, woods where asked, and thicket blocked too.
#[test]
fn the_arena_paints_what_it_is_asked() {
    let mut arena = Arena::new(64);
    arena.river(30..34, 0..64);
    arena.woods(4..20, 0..64);
    arena.thicket(8..12, 20..25);
    for y in [0, 31, 63] {
        let wet: Vec<i32> = (0..64).filter(|&x| arena.is_river(x, y)).collect();
        assert_eq!(wet, (30..34).collect::<Vec<_>>(), "row {y}");
    }
    for y in [0, 40, 63] {
        let woods: Vec<i32> = (0..64).filter(|&x| arena.is_woods(x, y)).collect();
        assert_eq!(woods, (4..20).collect::<Vec<_>>(), "row {y}");
    }
    let nav = arena.map().nav_costs();
    let cells = gc_sim::nav::CELLS_PER_TILE as usize;
    let side = 64 * cells;
    let cell = |x: usize, y: usize| nav[y * cells * side + x * cells];
    assert_eq!(cell(32, 31), gc_sim::nav::BLOCKED, "the river");
    for (x, y) in [(8, 20), (11, 20), (8, 24), (11, 24)] {
        assert_eq!(
            cell(x, y),
            gc_sim::nav::BLOCKED,
            "the thicket's corner ({x}, {y})"
        );
    }
    assert_ne!(cell(12, 24), gc_sim::nav::BLOCKED, "beside the thicket");
    assert_ne!(cell(15, 40), gc_sim::nav::BLOCKED, "the woods");
    assert_ne!(cell(45, 31), gc_sim::nav::BLOCKED, "open ground");
}
