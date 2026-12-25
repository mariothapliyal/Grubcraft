//! The bits of [`crate::UnitRecord::tricks`]: the roster abilities that
//! work by themselves in the simulation (`gc_sim::tricks` says what each
//! does; the game checks at compile time that both number them alike).

/// Each such ability as the rosters name it, and its bit.
pub const BY_NAME: [(&str, u64); 31] = [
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
    ("Hunker", 1 << 21),
    ("Root", 1 << 22),
    ("Digest", 1 << 23),
    // The next four bits are the targets' (below).
    ("Interment", 1 << 28),
    ("Sonic Pulse", 1 << 29),
    ("Phase Charge", 1 << 30),
    ("Larva Sac", 1 << 31),
    ("Scout", 1 << 32),
    ("Stealthy", 1 << 33),
    ("Antennae", 1 << 34),
];

/// What a unit is to the abilities of others: heavy foot or cavalry, a
/// monster, in the air, crystal, a siege weapon.
pub const ARMOURED: u64 = 1 << 24;
pub const MONSTER: u64 = 1 << 25;
pub const AIR: u64 = 1 << 26;
pub const CRYSTAL: u64 = 1 << 27;
pub const ENGINE: u64 = 1 << 36;

/// A rider, a monster or a siege weapon: it stands head and shoulders over
/// the grass.
pub const TALL: u64 = 1 << 35;

/// Every bit in use.
pub const ALL: u64 = {
    let mut all = ARMOURED | MONSTER | AIR | CRYSTAL | ENGINE | TALL;
    let mut k = 0;
    while k < BY_NAME.len() {
        all |= BY_NAME[k].1;
        k += 1;
    }
    all
};

/// The bit of the ability called `name`, if it has one.
pub fn bit(name: &str) -> Option<u64> {
    BY_NAME.iter().find(|(n, _)| *n == name).map(|&(_, b)| b)
}
