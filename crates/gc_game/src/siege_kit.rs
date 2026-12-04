//! The siege kit's models (docs/48 "The siege kit", docs/49): which model
//! names make up the kit. The clearance check that holds them to the
//! passages they must go through and over (docs/40) is in `clearance.rs`.
//!
//! The 15 pieces are baked into two packs, `assets/buildings/siege-kit.pak`
//! (the units, the towers' assembly looks and chunks) and
//! `assets/buildings/siege-ramps.pak` (the ramp kits' pieces). No unit or
//! building in `data/` uses them yet, so the game does not draw them until
//! the Siege rules name them; this module is only the tables the tests (and
//! the rules, later) read.

#![cfg(test)]

/// One faction's siege kit: the model names of its three engines, its
/// siege tower's look names and its ramp kit's prefix.
pub struct Kit {
    pub faction: &'static str,
    /// `None` for the Ember Clans, whose ram (the Battering Ram) is a roster unit.
    pub ram: Option<&'static str>,
    pub tower: &'static str,
    pub wall_breaker: &'static str,
    /// The ramp kit's name, the prefix of all its pieces.
    pub ramp: &'static str,
}

pub const KITS: [Kit; 4] = [
    Kit {
        faction: "Ember Clans",
        ram: None,
        tower: "Seirō",
        wall_breaker: "Ishibiya",
        ramp: "Earth Ramp",
    },
    Kit {
        faction: "Carrion Concord",
        ram: Some("Coffin Ram"),
        tower: "Bone Belfry",
        wall_breaker: "Corpse Flinger",
        ramp: "Bone Ramp",
    },
    Kit {
        faction: "Shard Choir",
        ram: Some("Resonance Spike"),
        tower: "Phase Arch",
        wall_breaker: "Shatter Harp",
        ramp: "Glass Stair",
    },
    Kit {
        faction: "Brood",
        ram: Some("Butting Grub"),
        tower: "Climbing Hulk",
        wall_breaker: "Spitting Gorge",
        ramp: "Resin Ramp",
    },
];

/// The pieces of a ramp kit, by the suffix after the kit's name (the
/// fourth deck piece, the damaged-by-fire one, is named by faction).
pub const RAMP_PIECES: [&str; 11] = [
    "Deck A",
    "Deck B",
    "Deck Broken",
    "",
    "Footing",
    "Frame",
    "Kerb",
    "Kerb Post",
    "Foot",
    "Head",
    "Buttress",
];

/// The suffix of a ramp's fire-damaged deck piece.
pub fn burnt(ramp: &str) -> &'static str {
    match ramp {
        "Glass Stair" => "Deck Cracked",
        "Resin Ramp" => "Deck Withered",
        _ => "Deck Burnt",
    }
}

/// A ramp piece's full model name.
pub fn piece(ramp: &str, suffix: &str) -> String {
    let suffix = if suffix.is_empty() {
        burnt(ramp)
    } else {
        suffix
    };
    format!("{ramp} {suffix}")
}

/// Every unit model of the kit, by name.
pub fn units() -> Vec<&'static str> {
    KITS.iter()
        .flat_map(|k| [k.ram, Some(k.tower), Some(k.wall_breaker)])
        .flatten()
        .collect()
}

/// The names of a tower's assembly looks and chunks.
pub fn tower_parts(tower: &str) -> Vec<String> {
    let mut v: Vec<String> = ["#1", "#2", "#3"]
        .iter()
        .map(|s| format!("{tower} {s}"))
        .collect();
    v.push(format!("{tower} Whole"));
    v.extend((1..=4).map(|i| format!("{tower} Chunk {i}")));
    v
}

/// Whether `name` is one of the kit's still models: a tower's assembly
/// look or chunk, or a ramp kit's piece (none of them dresses a building).
pub fn is_part(name: &str) -> bool {
    KITS.iter().any(|k| {
        tower_parts(k.tower).iter().any(|n| n == name) || name.starts_with(&format!("{} ", k.ramp))
    })
}
