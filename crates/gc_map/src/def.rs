//! The map description: what a map author writes in `data/maps/*.ron`.
//!
//! A map is a few dozen shapes and objects, not a picture: the terrain is a
//! base height with shapes stamped on it, so a Warfield map is a few
//! kilobytes of text and anyone can read why a pass is where it is. Heights
//! are in sixteenths of a tile (16 is one tile of height). Shapes use point
//! coordinates (a tile's corner grid); objects name the tile they stand on.
//!
//! With a symmetry set, the author describes the whole map but only needs to
//! write the shapes and objects of one start's quarter (or half): the loader
//! adds the rotated copies, with owners moved on, so the result is exactly
//! symmetric by construction.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum SizeClass {
    /// 128 × 128 tiles, 2 players.
    Duel,
    /// 192 × 192 tiles, 2 to 3 players.
    Skirmish,
    /// 256 × 256 tiles, 4 players.
    Warfield,
    /// 320 × 320 tiles, 5 to 6 players.
    Grand,
    /// A Field Battle map of this many tiles a side, for 2 to 6 players:
    /// armies and their starts, no economy.
    Field(i32),
}

/// Rules a Conquest map's economy must meet, which the checker enforces
/// and the recipes write to: a start's own seeps and vein lie within
/// `BASE_AREA` tiles of it and its natural expansion beyond that, out to
/// `EXPANSION_AREA`; a map has at least `MIN_BLOODSEEPS` Bloodseep sites
/// and `FRONTIER_SLOTS` frontier slots.
pub const BASE_AREA: i32 = 24;
pub const EXPANSION_AREA: i32 = 60;
pub const MIN_BLOODSEEPS: usize = 3;
pub const FRONTIER_SLOTS: std::ops::RangeInclusive<usize> = 4..=8;

/// The sides a Field map may have, in tiles.
pub const FIELD_TILES: std::ops::RangeInclusive<i32> = 64..=1024;

/// Field Battle maps this many tiles a side and more are the big ones:
/// their starts stand further in (see [`crate::plateaus`]) and the Wilds
/// have room for a middle band and spurs on them.
pub const BIG_MAP_TILES: i32 = 512;

impl SizeClass {
    pub fn tiles(self) -> i32 {
        match self {
            SizeClass::Duel => 128,
            SizeClass::Skirmish => 192,
            SizeClass::Warfield => 256,
            SizeClass::Grand => 320,
            SizeClass::Field(tiles) => tiles,
        }
    }

    pub fn players(self) -> std::ops::RangeInclusive<u8> {
        match self {
            SizeClass::Duel => 2..=2,
            SizeClass::Skirmish => 2..=3,
            SizeClass::Warfield => 4..=4,
            SizeClass::Grand => 5..=6,
            SizeClass::Field(_) => 2..=6,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Symmetry {
    None,
    /// Turned half a circle about the centre; players 0 and 1 swap places.
    Rot2,
    /// Turned a quarter circle about the centre; players 0 to 3 follow each other round.
    Rot4,
}

impl Symmetry {
    pub fn copies(self) -> usize {
        match self {
            Symmetry::None => 1,
            Symmetry::Rot2 => 2,
            Symmetry::Rot4 => 4,
        }
    }

    /// How many players on each turned copy's owners are: the players
    /// over the copies, so with six players under `Rot2` player 0's copy
    /// belongs to player 3 (at least one, for a file with too few players).
    pub fn owner_step(self, players: u8) -> u32 {
        (u32::from(players.max(1)) / self.copies() as u32).max(1)
    }

    /// A tile and its turned copies on a `tiles`-wide map, in the order the
    /// loader places them (a tile that turns onto itself appears again).
    pub fn tile_copies(self, p: Pos, tiles: i32) -> Vec<Pos> {
        crate::stamp::tile_copies(p, self, tiles)
    }
}

/// A point or tile as (x, y), x to the east and y to the south.
pub type Pos = (i32, i32);

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub enum Shape {
    /// Everything within `r` tiles of a point.
    Disc { at: Pos, r: i32 },
    /// Everything within `half_width` tiles of the line from `a` to `b`.
    Line { a: Pos, b: Pos, half_width: i32 },
    /// Everything between corner points `min` and `max`: the tiles from
    /// `min` up to but not including `max`, square-cornered.
    Rect { min: Pos, max: Pos },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Mode {
    /// Pull the ground to the height.
    Set,
    /// Raise the ground to at least the height.
    Raise,
    /// Lower the ground to at most the height.
    Lower,
}

/// One stamp on the height field.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct TerrainOp {
    pub shape: Shape,
    pub mode: Mode,
    /// In sixteenths of a tile.
    pub height: i32,
    /// Tiles over which the stamp fades into the ground around it; 0 is a hard edge.
    #[serde(default)]
    pub edge: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum CoverKind {
    Grass,
    Wood,
    /// Clears cover again.
    Open,
    /// Woods too dense to march through: blocked to every regiment, as a
    /// cliff is, so a belt of it turns armies to its gaps. Woods to the
    /// simulation's eyes (it hides what stands behind it).
    Thicket,
}

/// What the ground looks like: the land a region of the map belongs to.
/// Drawn (the ground's colour, the minimap) and not a rule: what can be
/// walked, seen or hidden in comes from the heights and the cover.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub enum Land {
    /// Open grassland, the ground everywhere until painted.
    #[default]
    Meadow,
    /// Old forest: dark loam under the trees.
    Forest,
    /// Wet low ground, mud and reeds.
    Fen,
    /// Raised rocky ground and heather, round the mountains.
    Highland,
    /// Pale, bare bone waste.
    Waste,
    /// A river's green valley.
    Valley,
}

impl Land {
    pub const ALL: [Land; 6] = [
        Land::Meadow,
        Land::Forest,
        Land::Fen,
        Land::Highland,
        Land::Waste,
        Land::Valley,
    ];

    /// The land a tile's byte stands for (Meadow for anything unknown).
    pub fn from_u8(b: u8) -> Land {
        Land::ALL.get(usize::from(b)).copied().unwrap_or_default()
    }

    /// The colour of open ground in this land, sRGB: what the renderer
    /// tints the grass with and the maps' pictures draw.
    pub fn colour(self) -> [u8; 3] {
        match self {
            Land::Meadow => [112, 150, 70],
            Land::Forest => [72, 98, 52],
            Land::Fen => [104, 112, 66],
            Land::Highland => [128, 120, 104],
            Land::Waste => [196, 184, 150],
            Land::Valley => [92, 156, 76],
        }
    }
}

/// Paint the land within a shape (the last paint wins).
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct LandOp {
    pub shape: Shape,
    pub land: Land,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct CoverOp {
    pub shape: Shape,
    pub kind: CoverKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Kind {
    /// A player's base centre.
    Start,
    GrubSeep,
    MarrowVein,
    Village,
    Town,
    Bazaar,
    CreepCamp,
    /// The Warfield boss.
    OldMouth,
    Shrine,
    /// The Titan's Heart.
    Heart,
    /// A place where a Tremor can open a new seep.
    Bloodseep,
    /// A slot the match seed fills with a frontier site.
    FrontierSlot,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Object {
    pub kind: Kind,
    pub at: Pos,
    /// The player whose area this belongs to (a start, its own seeps and
    /// vein, its natural expansion). Moved on for each rotated copy.
    #[serde(default)]
    pub owner: Option<u8>,
    /// Free text: which creeps live in a camp, what a Shrine is called.
    #[serde(default)]
    pub label: String,
    /// Placed once, not turned into copies: the Heart in the middle.
    #[serde(default)]
    pub once: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum SetPieceKind {
    /// A hill or ridge a defending line can hold.
    High,
    /// A shallow crossing.
    Ford,
}

/// A place the author says makes a good Field Battle ([07](../../docs/07-world-and-maps.md)).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SetPiece {
    pub kind: SetPieceKind,
    pub at: Pos,
    pub label: String,
}

/// A river the author draws (docs/48, stage 2): a line of points from its
/// source to its mouth, cut into the ground as a channel with gentle banks,
/// its water running along the line. The simulation's water engine reads
/// it as it reads grown land's rivers: stretches, rising fords, fronts,
/// floodplain and dams all work on it.
///
/// The mouth (the last point) must reach the map's edge, still water (a
/// lake, or low ground under the map's water line) or another river, or
/// the water runs nowhere and the simulation ignores the river; the map
/// checker reports it.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RiverDef {
    /// From the source to the mouth, in point coordinates.
    pub points: Vec<Pos>,
    /// Tiles of water across at the source.
    pub width: i32,
    /// Tiles of water across at the mouth, widening evenly along the way;
    /// the source's width when left out.
    #[serde(default)]
    pub mouth: Option<i32>,
    /// The water's own level from each point down to the next, in
    /// sixteenths of a tile, one per point: a river in the hills stands
    /// above the map's water line, in flat reaches with a fall wherever the
    /// level drops. Empty: the map's water line all along. A level never
    /// climbs down the river, and a reach whose banks are lower than its
    /// water drops to them, so the water stays in its banks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<i32>,
    /// Tiles over which the ground beside the river eases down to a gentle
    /// bank; 0 for [`RIVER_VALLEY`].
    #[serde(default)]
    pub valley: i32,
    /// The current, 1 (slow) to 3 (fast); 0 to set it by the river's width
    /// (fast where narrow) and its falls.
    #[serde(default)]
    pub speed: u8,
    /// Shallows across the river where armies can wade.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fords: Vec<FordDef>,
}

/// How many tiles a river's valley reaches by default.
pub const RIVER_VALLEY: i32 = 6;

/// A ford on a river: the bed raised to a fifth of a tile under the water
/// within `r` tiles of `at` (which should lie on the river's line), so it
/// can be waded until a flood shuts it.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FordDef {
    pub at: Pos,
    /// Tiles round `at`; 0 for just wide enough to cross the river (and
    /// at least 3).
    #[serde(default)]
    pub r: i32,
    #[serde(default)]
    pub label: String,
}

/// A lake: still water cut into the ground within a shape. A lake no
/// deeper than [`SHALLOWS_DEPTH`] is shallows, waded as a ford and shut
/// by a flood as fords are.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct LakeDef {
    pub shape: Shape,
    /// The water's own level, in sixteenths of a tile; the map's water line
    /// when left out. A lake above the line must be ringed by higher
    /// ground (the checker says where it leaks).
    #[serde(default)]
    pub level: Option<i32>,
    /// How deep the water is inside the shape, in sixteenths under its
    /// level; 0 for [`LAKE_DEPTH`].
    #[serde(default)]
    pub depth: i32,
    /// Tiles over which the floor rises from that depth to the shore.
    #[serde(default)]
    pub edge: i32,
}

/// How deep a lake is by default, in sixteenths: a tile.
pub const LAKE_DEPTH: i32 = 16;
/// The deepest shallows, in sixteenths: under the nav rules' wading depth
/// (0.35 of a tile).
pub const SHALLOWS_DEPTH: i32 = 5;

/// Rolling ground under the stamps: smooth integer noise, made symmetric
/// by averaging it over the map's rotations.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct Noise {
    pub seed: u32,
    /// From the lowest to the highest ground it adds, in sixteenths of a tile.
    pub amplitude: i32,
    /// Tiles across one swell of the coarsest layer.
    pub scale: i32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct MapDef {
    pub name: String,
    pub size: SizeClass,
    pub symmetry: Symmetry,
    pub players: u8,
    /// Ground height everywhere before any stamp, in sixteenths of a tile.
    pub base: i32,
    /// The water line, in sixteenths of a tile.
    pub water: i32,
    #[serde(default)]
    pub noise: Option<Noise>,
    /// Grown land (Living Land, docs/27) under the stamps instead of the
    /// base and the noise: the loader grows it from this seed.
    #[serde(default)]
    pub grown: Option<crate::grown::Grown>,
    #[serde(default)]
    pub terrain: Vec<TerrainOp>,
    #[serde(default)]
    pub cover: Vec<CoverOp>,
    /// The look of the ground, region by region; Meadow where unpainted.
    #[serde(default)]
    pub land: Vec<LandOp>,
    pub objects: Vec<Object>,
    #[serde(default)]
    pub set_pieces: Vec<SetPiece>,
    /// Running water, cut after the terrain stamps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rivers: Vec<RiverDef>,
    /// Still water, cut after the terrain stamps and before the rivers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lakes: Vec<LakeDef>,
}

impl MapDef {
    pub fn parse(text: &str) -> Result<MapDef, String> {
        let def: MapDef = ron::from_str(text).map_err(|e| e.to_string())?;
        match def.size {
            SizeClass::Field(tiles) if !FIELD_TILES.contains(&tiles) => Err(format!(
                "a Field map is {} to {} tiles a side, not {tiles}",
                FIELD_TILES.start(),
                FIELD_TILES.end()
            )),
            _ if def.grown.is_some() && !(def.rivers.is_empty() && def.lakes.is_empty()) => {
                Err("grown land makes its own water: no rivers or lakes on it".into())
            }
            _ => Ok(def),
        }
    }

    /// The description as RON text, as an author would save it.
    pub fn to_ron(&self) -> String {
        let config = ron::ser::PrettyConfig::new().depth_limit(3);
        // Plain data with no maps or floats: it always serialises.
        ron::ser::to_string_pretty(self, config).unwrap_or_default()
    }

    /// Read and parse a map file; the error names the file.
    pub fn load(path: &std::path::Path) -> Result<MapDef, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        MapDef::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }
}
