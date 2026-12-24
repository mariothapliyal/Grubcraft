//! The bits of [`crate::UnitRecord::tricks`]: the roster abilities that
//! work by themselves in the simulation (`gc_sim::tricks` says what each
//! does; the game checks at compile time that both number them alike).

/// Each such ability as the rosters name it, and its bit.
pub const BY_NAME: [(&str, u32); 21] = [
    ("Terror", 1 << 0),
    ("Dread Light", 1 << 1),
    ("Ride Down", 1 << 2),
    ("Unfeeling", 1 << 3),
    ("Audit", 1 << 4),
    ("Scything Arms", 1 << 5),
    ("Glint", 1 << 6),
    ("Sonic Beam", 1 << 7),
    ("Acid", 1 << 8),
    ("Spore Bomb", 1 << 9),
    ("Screaming Fire", 1 << 10),
    ("Shatter", 1 << 11),
    ("Repossess", 1 << 12),
    ("Swarm Instinct", 1 << 13),
    ("High Watch", 1 << 14),
    ("Mending Ooze", 1 << 15),
    ("Tuning Fork", 1 << 16),
    ("Rocket Salvo", 1 << 17),
    ("Stitched Together", 1 << 18),
    ("Devour", 1 << 19),
    ("Kiai", 1 << 20),
];

/// What a unit is to the abilities of others: heavy foot or cavalry, a
/// monster, in the air, crystal, a siege weapon.
pub const ARMOURED: u32 = 1 << 24;
pub const MONSTER: u32 = 1 << 25;
pub const AIR: u32 = 1 << 26;
pub const CRYSTAL: u32 = 1 << 27;
pub const ENGINE: u32 = 1 << 28;

/// Every bit in use.
pub const ALL: u32 = ((1 << BY_NAME.len()) - 1) | ARMOURED | MONSTER | AIR | CRYSTAL | ENGINE;

/// The bit of the ability called `name`, if it has one.
pub fn bit(name: &str) -> Option<u32> {
    BY_NAME.iter().find(|(n, _)| *n == name).map(|&(_, b)| b)
}
