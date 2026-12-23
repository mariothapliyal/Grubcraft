//! Who and what gets a picture, and how each is framed.

use std::path::Path;

use gc_data::conquest::ConquestUnitRecord;
use gc_data::{GameData, UnitRecord};
use glam::Vec3;

mod built;

#[derive(Clone, Copy, PartialEq)]
pub enum Frame {
    /// Head and shoulders.
    Bust,
    /// All of it.
    Whole,
}

pub enum Part {
    /// A model from the packs, stood at `at` and turned `turn` degrees.
    Model { name: String, at: Vec3, turn: f32 },
    /// A box, for what the game itself draws as boxes.
    Block {
        middle: Vec3,
        size: Vec3,
        turn: f32,
        color: [u8; 3],
        glow: f32,
    },
}

pub struct Subject {
    pub name: String,
    /// How many upgrades led to it, shown as pips.
    pub level: u8,
    /// The model it is named for in the list (its first part's).
    pub model: String,
    pub parts: Vec<Part>,
    pub frame: Frame,
    /// How far it is turned from facing the viewer, in degrees.
    pub yaw: f32,
    /// How far from above it is seen, in degrees.
    pub pitch: f32,
    /// Above 1 stands further off.
    pub zoom: f32,
    /// Moves the frame, in half frames.
    pub shift: [f32; 2],
    /// The team cloth, if not the usual.
    pub cloth: Option<[u8; 3]>,
    /// Multiplies its colours.
    pub wash: [f32; 3],
}

/// What turns a point `degrees` about the vertical.
pub fn turned(degrees: f32) -> impl Fn(Vec3) -> Vec3 {
    let (s, c) = degrees.to_radians().sin_cos();
    move |p| Vec3::new(p.x * c + p.z * s, p.y, p.z * c - p.x * s)
}

/// The faces of a box: corners and normal.
pub fn block(middle: Vec3, size: Vec3, turn: f32) -> [([Vec3; 4], Vec3); 6] {
    let turned = turned(turn);
    let h = size * 0.5;
    let face = |n: Vec3, u: Vec3, v: Vec3| {
        let at = |a: f32, b: f32| middle + turned((n + u * a + v * b) * h);
        (
            [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)],
            turned(n),
        )
    };
    [
        face(Vec3::X, Vec3::Z, Vec3::Y),
        face(Vec3::NEG_X, Vec3::Z, Vec3::Y),
        face(Vec3::Y, Vec3::X, Vec3::Z),
        face(Vec3::NEG_Y, Vec3::X, Vec3::Z),
        face(Vec3::Z, Vec3::X, Vec3::Y),
        face(Vec3::NEG_Z, Vec3::X, Vec3::Y),
    ]
}

/// Every name the rosters give a unit or a building, each once, in the order
/// of the atlas, with whether it is a building and how many upgrades led to it.
fn names(data: &Path) -> Result<Vec<(String, bool, u8)>, String> {
    let baked = gc_bake::bake(data).map_err(|e| e.to_string())?;
    let store = gc_assets::aligned_copy(&baked.pack);
    let view = &bytemuck::cast_slice::<u128, u8>(&store)[..baked.pack.len()];
    let pack = gc_assets::Pack::parse(view).map_err(|e| e.to_string())?;
    let game = GameData::from_pack(&pack).map_err(|e| e.to_string())?;
    let units = game
        .units
        .iter()
        .map(UnitRecord::name)
        .chain(game.creeps.iter().map(UnitRecord::name))
        .chain(game.conquest_units.iter().map(ConquestUnitRecord::name));
    let mut out: Vec<(String, bool, u8)> = Vec::new();
    for name in units {
        if !out.iter().any(|(n, ..)| n == name) {
            out.push((name.to_string(), false, 0));
        }
    }
    for b in game.buildings {
        if out
            .iter()
            .any(|(n, building, _)| n == b.name() && !building)
        {
            return Err(format!(
                "{}: a unit and a building share the name",
                b.name()
            ));
        }
        if !out.iter().any(|(n, ..)| n == b.name()) {
            let mut level = 0;
            let mut from = usize::from(b.upgrades_from);
            while let Some(below) = game.buildings.get(from).filter(|_| level < 3) {
                level += 1;
                from = usize::from(below.upgrades_from);
            }
            out.push((b.name().to_string(), true, level));
        }
    }
    Ok(out)
}

/// Everything that gets a picture, in the order of the atlas.
pub fn all(data: &Path) -> Result<Vec<Subject>, String> {
    Ok(names(data)?
        .into_iter()
        .map(|(name, building, level)| subject(name, building, level))
        .collect())
}

/// Creeps and hirelings that borrow a faction's model, with the cloth and
/// the wash of colour that keep them apart from its owner and each other.
/// The names are those of `gc_game`'s creep table, which a test there holds.
const BORROWED: [(&str, &str, [u8; 3], [f32; 3]); 14] = [
    ("Gutworms", "Burrowers", CAMP, [1.25, 0.70, 0.70]),
    ("Bile Toads", "Spitters", CAMP, [0.65, 1.10, 0.45]),
    ("Marrow Golems", "Shellbacks", CAMP, [1.30, 1.20, 0.85]),
    ("Rib Harpies", "Drone-Moths", CAMP, [1.20, 0.90, 0.55]),
    ("The Old Mouth", "Colossus Maw", CAMP, [0.90, 0.50, 0.60]),
    (
        "Village Guard",
        "Grubfolk Militia",
        [110, 130, 70],
        [0.80, 1.10, 0.70],
    ),
    (
        "Town Watch",
        "Grubfolk Militia",
        [72, 104, 170],
        [0.70, 0.88, 1.40],
    ),
    (
        "Bazaar Guard",
        "Grubfolk Militia",
        [224, 120, 52],
        [1.45, 0.82, 0.55],
    ),
    (
        "Grubfolk Slingers",
        "Crossbow Auditors",
        [160, 104, 62],
        [1.10, 0.95, 0.80],
    ),
    (
        "Grubfolk Reeve",
        "The Magnate",
        [160, 104, 62],
        [1.10, 0.95, 0.80],
    ),
    (
        "Titan-spawn Tamers",
        "Shellbacks",
        [160, 104, 62],
        [0.85, 0.80, 1.15],
    ),
    (
        "Grubfolk Caravan",
        "Caravan",
        [160, 104, 62],
        [1.12, 1.0, 0.82],
    ),
    (
        "Ronin Blades",
        "Katana Samurai",
        [46, 50, 66],
        [0.82, 0.82, 0.90],
    ),
    (
        "Ronin Bows",
        "Yumi Ashigaru",
        [46, 50, 66],
        [0.82, 0.82, 0.90],
    ),
];
/// The cloth of the creep camps.
const CAMP: [u8; 3] = [128, 140, 96];

/// Units shown whole: mounts, beasts, engines and the like, which their head
/// and shoulders would not tell apart.
const WHOLE: &[&str] = &[
    "Battering Ram",
    "Ember Rocket Cart",
    "War Kite",
    "Fire Spirit",
    "Mounted Samurai",
    "Yabusame Riders",
    "Ishibiya",
    "Seiro",
    "Caravan",
    "Mausoleum Engine",
    "Coffin Ram",
    "Bone Belfry",
    "Corpse Flinger",
    "Shardlings",
    "Tuner",
    "Prism Lancers",
    "Harmonic Walkers",
    "Glass Striders",
    "Skyglass",
    "Conductor",
    "Monolith",
    "The Maestro",
    "The Refractor",
    "The Hollow Bell",
    "Resonance Spike",
    "Phase Arch",
    "Shatter Harp",
    "Gnawer",
    "Skitterlings",
    "Chitin Guard",
    "Reclaimer",
    "Spitters",
    "Burrowers",
    "Mantid Reapers",
    "Shellbacks",
    "Drone-Moths",
    "Broodmother Bulk",
    "Colossus Maw",
    "Spawnlings",
    "The Queen-in-Waiting",
    "The Devourer",
    "The Whisperer",
    "Butting Grub",
    "Climbing Hulk",
    "Spitting Gorge",
];

/// Where a model's frame is drawn closer in or moved: how much of the usual
/// frame it takes, and where its middle goes, in half frames.
const CLOSER: &[(&str, f32, [f32; 2])] = &[
    ("Mounted Samurai", 0.72, [0.0, 0.22]),
    ("Yabusame Riders", 0.74, [0.0, 0.16]),
    ("War Kite", 0.82, [0.0, 0.0]),
    ("Shardlings", 0.66, [0.0, 0.30]),
    ("Tuner", 0.66, [0.0, 0.30]),
    ("Prism Lancers", 0.68, [0.0, 0.28]),
    ("Harmonic Walkers", 0.66, [0.0, 0.30]),
    ("Glass Striders", 0.74, [0.0, 0.18]),
    ("Conductor", 0.68, [0.0, 0.28]),
    ("The Maestro", 0.66, [0.0, 0.32]),
    ("The Refractor", 0.68, [0.0, 0.28]),
    ("The Hollow Bell", 0.85, [0.0, 0.1]),
    ("Skyglass", 0.82, [0.0, 0.0]),
    ("Yari Ashigaru", 1.25, [0.0, -0.1]),
    ("Yumi Ashigaru", 1.45, [0.0, -0.25]),
    ("The Daimyo", 0.80, [0.0, -0.36]),
];

/// Models turned away from the usual angle to show the face.
const TURNED: &[(&str, f32)] = &[("The Daimyo", 22.0)];

/// Washes for models painted so alike that shape alone leaves them close.
const TINTED: &[(&str, [f32; 3])] = &[
    ("Tuner", [1.30, 1.08, 0.72]),
    ("Shardlings", [0.72, 1.00, 1.35]),
    ("Harmonic Walkers", [0.68, 1.18, 0.92]),
    ("The Hollow Bell", [1.20, 0.92, 1.20]),
];

fn model(name: &str, at: [f32; 3], turn: f32) -> Part {
    Part::Model {
        name: name.to_string(),
        at: Vec3::from(at),
        turn,
    }
}

fn subject(name: String, building: bool, level: u8) -> Subject {
    let borrowed = BORROWED.iter().find(|b| b.0 == name);
    let model_name = borrowed.map_or(name.as_str(), |b| b.1).to_string();
    let composed = building.then(|| built::parts(&name)).flatten();
    let whole = building || WHOLE.contains(&model_name.as_str());
    let (parts, wash) = match composed {
        Some((parts, wash)) => (parts, wash),
        None => (
            vec![model(&model_name, [0.0; 3], 0.0)],
            borrowed.map_or_else(
                || {
                    TINTED
                        .iter()
                        .find(|t| t.0 == name)
                        .map_or([1.0; 3], |t| t.1)
                },
                |b| b.3,
            ),
        ),
    };
    let (zoom, shift) = CLOSER
        .iter()
        .find(|c| c.0 == model_name)
        .map_or((1.0, [0.0; 2]), |c| (c.1, c.2));
    Subject {
        model: model_name.clone(),
        parts,
        frame: if whole { Frame::Whole } else { Frame::Bust },
        yaw: match (building, name.ends_with("Ramp") || name == "Glass Stair") {
            (_, true) => -68.0,
            (true, _) => -35.0,
            _ => TURNED
                .iter()
                .find(|t| t.0 == model_name)
                .map_or(-28.0, |t| t.1),
        },
        pitch: if whole { 20.0 } else { -2.0 },
        zoom,
        shift,
        cloth: borrowed.map(|b| b.2),
        wash,
        level,
        name,
    }
}
