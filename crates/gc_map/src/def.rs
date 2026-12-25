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
    /// On a line: the height at its end `b`, the height running evenly
    /// from `height` at `a`, so a ramp, a causeway, a pass or a switchback
    /// climbs (docs/48). Not used on discs and boxes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<i32>,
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

impl Kind {
    /// How far round it, in tiles, no wood stands: a camp, a Shrine or a
    /// site among trees would never be seen, and what is drawn there and
    /// what the rules hold must agree. `None` where the woods may stand.
    pub fn glade(self) -> Option<i32> {
        match self {
            Kind::Heart | Kind::CreepCamp | Kind::OldMouth => Some(5),
            Kind::Shrine => Some(4),
            Kind::Bloodseep | Kind::FrontierSlot => Some(3),
            Kind::Start
            | Kind::GrubSeep
            | Kind::MarrowVein
            | Kind::Village
            | Kind::Town
            | Kind::Bazaar => None,
        }
    }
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

/// A Siege story map's siege (docs/48): where each side starts, the
/// holdings fought over in acts, the defenders' works laid finished when
/// the match begins, the clock and the story. Every position is a tile;
/// a siege map has no symmetry.
///
/// Sides of any size play one map (1v1 to 3v3 and uneven ones, 1v2, 2v3
/// and the rest): a side's players take its starts in order and share
/// them round when there are more players than starts, works go to the
/// defenders by seat (seat `k` to defender `k` modulo how many there are),
/// and holdings and works tagged with `min_players` appear only in matches
/// with at least that many players in all.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct SiegeDef {
    /// Seconds on the defenders' clock when the match begins.
    pub clock_secs: u32,
    /// The attackers' base income and supply cap as a share of the
    /// defenders', percent (the mode's 130 when left out).
    #[serde(default)]
    pub attacker_percent: Option<u32>,
    /// The attackers' camps, in the order their players take them.
    pub attacker_starts: Vec<Pos>,
    /// The defenders' starts, likewise.
    pub defender_starts: Vec<Pos>,
    #[serde(default)]
    pub holdings: Vec<HoldingDef>,
    #[serde(default)]
    pub works: Vec<WorkDef>,
    /// The opening's lines, shown over the flight along `opening`.
    #[serde(default)]
    pub story: Vec<String>,
    /// The opening flight: the camera's way from the attackers' camp to
    /// the last objective.
    #[serde(default)]
    pub opening: Vec<Pos>,
    /// The hour of the day the match begins at (0 to 23; the sky's own
    /// when left out).
    #[serde(default)]
    pub start_hour: Option<u8>,
    /// Seconds of play an hour of the day lasts (the sky's own when left out).
    #[serde(default)]
    pub hour_secs: Option<u32>,
    /// How wet the map's weather runs, percent of the time it rains (the
    /// sky's own when left out): fords and shallows shut in the rain.
    #[serde(default)]
    pub rain_percent: Option<u8>,
    /// The ways the attackers can go, for the computer players and the
    /// map checker.
    #[serde(default)]
    pub routes: Vec<RouteDef>,
    /// Where a siege ramp may be built up a cliff.
    #[serde(default)]
    pub ramp_sites: Vec<RampSiteDef>,
    /// The map's story beats.
    #[serde(default)]
    pub beats: Vec<BeatDef>,
}

/// A place fought over (the Shrine rule: standing regiments within 5
/// tiles for 20 s, a hostile one within 5 contests it; regiments up on a
/// walkway don't count). Its yard should be at least 8 tiles across.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct HoldingDef {
    pub at: Pos,
    /// The act it belongs to, 1 (the approach) to 3 (the last stand).
    pub act: u8,
    /// The last objective: the attackers win by holding it.
    #[serde(default)]
    pub last: bool,
    /// Whether the attackers' first taking adds time to the clock.
    #[serde(default = "yes")]
    pub adds_time: bool,
    /// It starts held by the defenders (by the defender nearest it).
    #[serde(default)]
    pub held: bool,
    #[serde(default)]
    pub label: String,
    /// The fewest players in a match it appears in (0: always).
    #[serde(default)]
    pub min_players: u8,
}

fn yes() -> bool {
    true
}

/// What a work is, whatever faction builds it: the game picks each
/// defender's own building of the kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum WorkKind {
    /// A wall line at level 1 to 3, from `at` to `to`.
    Wall(u8),
    /// A gate in a wall, centred on `at`: 3 tiles along a wall running
    /// north to south at turn 0 or 2, east to west at turn 1 or 3.
    Gate,
    /// A gatehouse in a wall, laid as a gate is.
    Gatehouse,
    /// A tower, 2 tiles across from `at` east and south.
    Tower,
    /// The main building: a keep.
    Hall,
    /// A barracks.
    Barracks,
    /// A dam drawn from `at` to `to`, square across a written river with
    /// a ford in its stretch.
    Dam,
}

/// One of the defenders' works, laid finished when the match begins.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct WorkDef {
    pub kind: WorkKind,
    /// A wall's or a dam's first point; a building's centre (its footprint
    /// is laid round it: the checker allows a Hall or a barracks 5 tiles
    /// across, a tower 2 and a gate or gatehouse 3 along its wall).
    pub at: Pos,
    /// A wall's or a dam's last point.
    #[serde(default)]
    pub to: Option<Pos>,
    /// Quarter turns, for buildings with a front (gates face across their wall).
    #[serde(default)]
    pub turn: u8,
    /// Which defender it goes to (seat `k` to defender `k` modulo how many).
    #[serde(default)]
    pub seat: u8,
    /// Its hit points as a share of full, percent: a weak piece (a culvert,
    /// an old breach mended in haste). Full when left out.
    #[serde(default)]
    pub hp_percent: Option<u8>,
    /// The fewest players in a match it appears in (0: always).
    #[serde(default)]
    pub min_players: u8,
    #[serde(default)]
    pub label: String,
}

/// A way the attackers can go at an act's works: waypoints from their
/// side to the works, marched leg by leg.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RouteDef {
    pub label: String,
    /// The act whose works it reaches.
    pub act: u8,
    pub points: Vec<Pos>,
    /// Its narrowest, in tiles, as the author means it (the checker
    /// measures it and says where it is narrower).
    pub width: i32,
    /// It goes through the gate (the checker wants two ways besides).
    #[serde(default)]
    pub gate: bool,
    /// It is a hidden way, closed to the attackers until found.
    #[serde(default)]
    pub hidden: bool,
    /// The open ground before the works where an army deploys.
    #[serde(default)]
    pub deploy: Option<Pos>,
}

/// Where a siege ramp may be built: a sloped apron written into the
/// ground from its foot to the top of the cliff, 5 tiles wide.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RampSiteDef {
    pub foot: Pos,
    pub top: Pos,
    #[serde(default)]
    pub label: String,
}

/// A story beat (docs/48, "Story beats").
#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum BeatDef {
    /// The holding labelled `holding`, while the defenders hold it, can be
    /// lit once; `delay_secs` later (and not before `at_hour`, if set) a
    /// relief army joins the defenders, coming in from `from` (a map edge)
    /// along `road`.
    Beacon {
        holding: String,
        from: Pos,
        #[serde(default)]
        road: Vec<Pos>,
        #[serde(default = "beacon_delay")]
        delay_secs: u32,
        #[serde(default)]
        at_hour: Option<u8>,
    },
    /// The route labelled `route` is closed to the attackers until they
    /// hold the hut at `hut` for 30 s.
    HiddenWay { route: String, hut: Pos },
    /// The dam laid by the work labelled `dam` is a holding: its holder
    /// works the spillway.
    DamHolding { dam: String },
}

fn beacon_delay() -> u32 {
    360
}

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
    /// A Siege story map's siege (docs/48); none on other maps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub siege: Option<SiegeDef>,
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
            _ if def
                .terrain
                .iter()
                .any(|op| op.to.is_some() && !matches!(op.shape, Shape::Line { .. })) =>
            {
                Err("only a Line stamp slopes: `to` on a Disc or Rect".into())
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
