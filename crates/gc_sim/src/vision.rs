//! Hiding, spotting and springing ambushes (docs/20-ambushes.md).
//!
//! On a map with cover ([`crate::terrain::Cover`]), every tick works out
//! which parties see each regiment:
//! - its own side and its allies always do;
//! - in the open, in melee, or within [`VOLLEY_REVEAL_TICKS`] of loosing a
//!   volley, everyone does;
//! - with most of its block (four of five points: the centre and the
//!   corners) in a wood, it is seen only by parties with a regiment within
//!   [`WOOD_STILL`] tiles of it, edge to edge ([`WOOD_MOVING`] while it
//!   marches); in tall grass, standing still, within [`GRASS_STILL`];
//! - once seen, it stays seen for [`LINGER_TICKS`] after the last reason.
//!
//! A regiment that makes melee contact with an enemy whose side first saw
//! it less than [`SURPRISE_TICKS`] before springs an **ambush**: the victim
//! loses [`AMBUSH_SHOCK`] morale, is caught off guard for
//! [`OFF_GUARD_TICKS`] (its blows deal [`OFF_GUARD_DAMAGE_PERCENT`]), and
//! its friends within [`RIPPLE_TILES`] lose [`AMBUSH_RIPPLE`]. An ordered
//! volley from hiding costs its target [`VOLLEY_SHOCK`]. Each hidden
//! regiment springs one ambush: after it, the victim's side has it fully in
//! view.
//!
//! Combat asks [`Vision::sees`] before an archer picks a target, holds a
//! hidden archer's fire, and lists the volleys loosed each tick for the
//! volley check; morale (being outnumbered, a router's flight and rally)
//! counts only seen enemies; an attack order needs a seen target, and a
//! chase after a target that goes out of sight becomes a march to where it
//! was last seen.
//!
//! **Dead ground** ([`crate::lines`]): hills and thick woods block sight. A
//! regiment is seen only while an enemy has a clear line to it, or stands
//! within [`EARSHOT`]; blows and volleys give it away as they do in cover.
//! Without fog of war an enemy sees any distance along a clear line. Each
//! regiment is looked at for this once in [`LINES_EVERY`] ticks (as often
//! as for sight in fog of war). Charging out of dead ground springs an
//! ambush too, unless both sides first see each other as it does: it takes
//! somebody watching the victim. Archers in dead ground shoot over the
//! hill at whatever a friend sees, and an army behind a hill is still on
//! the field.
//!
//! **Traits** ([`tricks`]): a [`tricks::SCOUT`] spots what hides from
//! further, a regiment with [`tricks::ANTENNAE`] finds everyone near it,
//! a [`tricks::STEALTHY`] one is spotted from closer, and a
//! [`tricks::TALL`] one can't hide in grass.
//!
//! **In the dark** ([`Air::dark`], late dusk to early dawn) the open
//! hides too: an unlit regiment there is seen only within [`DARK_STILL`]
//! ([`DARK_MOVING`] while it marches), or its cover's distance if that is
//! closer. A regiment with its torches lit ([`crate::Command::Torches`]) is
//! never hidden, and lights the ground within [`TORCH_LIGHT`]: a regiment
//! standing in the open there is seen by everyone, and archers and towers
//! shoot a lit regiment at the weather's range, without the night's cut
//! ([`Vision::lit`]). Out of the dark an ambush springs as out of a wood,
//! but not on a regiment with torches lit, and not when both sides
//! stumble on each other unseen. A regiment hidden only by the dark still
//! counts as on the field ([`Vision::hidden`] is cover's), an archer
//! hidden only by the dark does not hold its fire, and an army is heard in
//! the dark: a regiment hidden only by it can still be ordered against
//! and chased ([`Vision::faces`]).
//!
//! On a map with no cover all of this is switched off, dead ground too:
//! everyone sees everything, nothing is a surprise, nothing is stored or
//! hashed.
//!
//! **Fog of war** (a Conquest match played for a victory, see
//! [`crate::World::conquest`]) adds sight on top. A party sees a regiment
//! only while one of its side's regiments is within [`SIGHT`] of it, or one
//! of its side's buildings within that building's
//! [`sight`](crate::structures::Role::sight), edge to edge, with a clear
//! line to it; cover still hides it within that, and buildings spot into cover as regiments do.
//! Coming into sight over open ground is no surprise: only cover, the
//! dark and dead ground within sight spring ambushes. A
//! building is known to a party once seen, and stays known, even once it is
//! gone, till the party sees the spot again (see [`crate::remembered`]).
//!
//! Sightings are kept for [`MAX_PARTIES`](crate::MAX_PARTIES) parties,
//! the combat grid's owner slots; the sim refuses regiments for parties
//! past that.

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::{Fx, FxVec2};

use crate::combat::{Block, Combat, Whose, placement};
use crate::fire::Fires;
use crate::lines::{self, Hill};
use crate::morale;
use crate::regiments::{RegimentHandle, Regiments};
use crate::room::Room;
use crate::sky::Air;
use crate::structures::{StructureView, Structures};
use crate::terrain::{Cover, Terrain};
use crate::{PlayerId, Stances, StateHasher, TICKS_PER_SECOND, UnitStats, tricks};

/// The most watch posts that aren't buildings: a rumour a player, the
/// beating Heart for every party, the map's Titan scars and its held
/// Shrines.
const WATCHES: usize =
    2 * crate::MAX_PARTIES + crate::sites::MAX_SITES + crate::shrines::MAX_SHRINES;

/// Parties whose sight is tracked.
pub const PARTIES: usize = crate::MAX_PARTIES;
// Ally masks are a byte per party: widen them before raising the limit.
const _: () = assert!(PARTIES <= 8);
/// How far a regiment sees in fog of war, edge to edge, in tiles: an
/// archer's reach and a little more.
pub const SIGHT: Fx = Fx::from_int(32);
/// Spotting distances, edge to edge, in tiles.
pub const GRASS_STILL: Fx = Fx::from_int(3);
pub const WOOD_STILL: Fx = Fx::from_int(4);
pub const WOOD_MOVING: Fx = Fx::from_int(10);
/// Spotting distances in the dark, in the open, edge to edge, in tiles.
pub const DARK_STILL: Fx = Fx::from_int(6);
pub const DARK_MOVING: Fx = Fx::from_int(12);
/// How near, edge to edge, in tiles, a regiment is noticed whatever stands
/// between.
pub const EARSHOT: Fx = Fx::from_int(4);
/// Without fog of war, a regiment is looked at for dead ground once in this
/// many ticks (each on its own tick).
pub const LINES_EVERY: u32 = 8;
/// How far lit torches light the ground round a regiment, edge to edge,
/// in tiles.
pub const TORCH_LIGHT: Fx = Fx::from_int(10);
/// How long a regiment stays seen after the last reason to see it.
pub const LINGER_TICKS: u8 = 3 * TICKS_PER_SECOND as u8;

/// In fog of war, each regiment and building looks round it once in this
/// many ticks (each on its own tick), not every tick: sight is the
/// costliest search in a big match, and a sighting lingers anyway. A
/// stopgap until sight is kept on per-player tile grids, stamped only as
/// things cross tiles (docs/10-architecture.md, "Fog of war").
pub const SIGHT_EVERY: u32 = 4;

/// Whether the thing in `slot` looks round it on `tick` (see
/// [`SIGHT_EVERY`]).
fn looks_now(slot: u32, tick: u32) -> bool {
    slot.wrapping_add(tick).is_multiple_of(SIGHT_EVERY)
}

/// What a regiment last hid in, which says when its charge is an ambush
/// (see [`Vision::springs`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum HidIn {
    Cover = 0,
    Dark = 1,
    DeadGround = 2,
}

/// The parties that see a regiment, each a bit set.
#[derive(Clone, Copy, Default)]
struct Spotted {
    /// With somebody within its spotting distance (hiding in cover or the
    /// dark).
    near: u8,
    /// With somebody within sight and a clear line to it.
    far: u8,
    /// With somebody within sight, but the ground between them.
    behind: u8,
}
/// How long loosing a volley keeps a regiment seen by everyone.
pub const VOLLEY_REVEAL_TICKS: u8 = 5 * TICKS_PER_SECOND as u8;
/// Contact made less than this long after the victim's side first saw the
/// attacker springs an ambush.
pub const SURPRISE_TICKS: u16 = 4 * TICKS_PER_SECOND as u16;
/// Morale points the victim of an ambush loses at once.
pub const AMBUSH_SHOCK: i16 = 20;
/// Morale points the victim's friends within [`RIPPLE_TILES`] lose.
pub const AMBUSH_RIPPLE: i16 = 5;
pub const RIPPLE_TILES: i32 = 16;
/// Morale points the target of an ordered volley from hiding loses.
pub const VOLLEY_SHOCK: i16 = 10;
/// How long an ambush's victim is caught off guard, and the damage its
/// blows deal meanwhile, percent.
pub const OFF_GUARD_TICKS: u8 = 6 * TICKS_PER_SECOND as u8;
pub const OFF_GUARD_DAMAGE_PERCENT: u64 = 70;
/// Ambushes remembered per tick, for the game's alerts.
pub const MAX_AMBUSHES: usize = 64;

/// An ambush sprung this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ambush {
    pub ambusher: RegimentHandle,
    pub victim: RegimentHandle,
    /// Sprung with a volley rather than a charge.
    pub volley: bool,
}

/// A building, or a rumour (see [`crate::hamlets`]), as a watcher in fog
/// of war.
#[derive(Clone, Copy)]
struct Post {
    /// The building's slot; none for a rumour.
    slot: Option<usize>,
    owner: PlayerId,
    block: Block,
    /// How far it sees, as the sky lets it, and how far it sees a
    /// regiment in torchlight.
    sight: Fx,
    lit_sight: Fx,
    /// How high its eyes are (see [`lines::Look::eyes`]).
    eyes: Option<i32>,
}

/// Who sees whom. All storage is reserved when the match starts.
#[derive(Clone)]
pub(crate) struct Vision {
    /// The map has cover or the match is in fog of war; otherwise none of
    /// this runs.
    active: bool,
    /// Per party: the parties that share its sight (itself and its allies).
    allies: [u8; PARTIES],
    /// Per slot: the generation of the regiment the state below belongs
    /// to, if any (a new one in the slot starts afresh).
    tracked: Vec<Option<u16>>,
    /// Per slot and party: ticks the party has had the regiment in view,
    /// counting up to [`SURPRISE_TICKS`]; 0 is unseen.
    sighting: Vec<u16>,
    /// Per slot and party: ticks a sighting lingers after the last reason.
    linger: Vec<u8>,
    /// Per slot: ticks a volley keeps it seen by everyone.
    revealed: Vec<u8>,
    /// Per slot: ticks it is still caught off guard.
    off_guard: Vec<u8>,
    /// Per slot: in melee at the end of the last tick.
    was_engaged: Vec<bool>,
    /// Ambushes sprung this tick.
    ambushes: Vec<Ambush>,
    /// Fog of war: sight decides who can look at all.
    fog: bool,
    /// Per slot, in fog of war: the parties with it in sight, or lately
    /// so.
    in_sight: Vec<u8>,
    /// Per slot and party, in fog of war: ticks it stays in sight after
    /// the party's last watcher loses it, so sight does not flicker at the
    /// edge.
    sight_linger: Vec<u8>,
    /// Per slot: placed and not yet looked round, so it
    /// looks on its first tick whatever its turn (see [`SIGHT_EVERY`]).
    unlooked: Vec<bool>,
    /// In fog of war, this tick: each building's owner, footprint and
    /// sight, then each rumour's.
    posts: Vec<Post>,
    /// The live rumours, by whose, where and how far they see (see
    /// [`Vision::hear`]).
    rumours: Vec<(PlayerId, FxVec2, Fx)>,
    /// The middles of the Gut Fog's banks this tick (see
    /// [`crate::gut_fog`]): sight into, out of or within one reaches half
    /// as far.
    banks: Room<FxVec2>,
    /// Per slot, as of the last update: standing in a fog bank.
    in_fog: Vec<bool>,
    /// The same posts by where they stand, in square cells
    /// [`POST_CELL`] tiles across, row by row: cell `k`'s posts are
    /// `by_cell[cell_start[k]..cell_start[k + 1]]`.
    by_cell: Vec<Post>,
    cell_start: Vec<u32>,
    /// Cells a side.
    cells: usize,
    /// The furthest any post sees, and the largest post's radius.
    post_sight: Fx,
    post_radius: Fx,
    /// How far the sky lets anyone see in fog of war (see [`crate::sky`]).
    air: Air,
    /// Per slot, as of the last update: in the dark, carrying lit torches
    /// or standing in their light (see [`Vision::lit`]).
    lit: Vec<bool>,
    /// Per slot, as of the last update: hidden from its enemies by the
    /// dark alone, not by cover.
    dark_only: Vec<bool>,
    /// Per slot, as of the last update: in cover that would hide it.
    in_cover: Vec<bool>,
    /// Per slot: what last hid it from its enemies: the dark or dead
    /// ground if it was lost in it out of their sight, and not in cover
    /// since. Kept while seen or lit, so a charge out of the dark that
    /// torchlight shows at the last is still one (see [`Vision::springs`]).
    hid_in: Vec<HidIn>,
    /// Per slot, as of its last look: the enemy parties the ground hides it
    /// from. In fog of war, only those with somebody near enough to see it
    /// otherwise.
    behind: Vec<u8>,
    /// Without fog of war, this tick: the slots of the regiments that could
    /// see one looked at.
    watchers: Vec<u16>,
    /// Per slot: which of `watchers` last saw it, asked first the next
    /// time. It changes no answer, so it is not hashed.
    seen_by: Vec<u16>,
    /// Per slot, as of this tick's update: touching burning woods (never
    /// hidden), and within a fire's light (lit in the dark). Worked out
    /// from the fires each tick, so neither is hashed (see [`crate::fire`]).
    in_fire: Vec<bool>,
    fire_lit: Vec<bool>,
    /// Any slot is lit (as of the last update).
    any_lit: bool,
    /// The furthest any post sees a lit regiment (see `post_sight`).
    post_lit_sight: Fx,
    /// The [`tricks`] on the field that change what is seen (as of the
    /// last update).
    play: u64,
}

/// How far a regiment with `traits` spots what hides `usual`ly spotted
/// from so far.
fn keenest(traits: u64, usual: Fx) -> Fx {
    let far = if traits & tricks::SCOUT != 0 {
        usual * tricks::SCOUT_PERCENT / 100
    } else {
        usual
    };
    if traits & tricks::ANTENNAE != 0 {
        far.max(tricks::ANTENNAE_TILES)
    } else {
        far
    }
}

/// Whether blocks `a` and `b`, each with its eyes so high above the ground,
/// have a clear line between them: from edge to edge, or from middle to
/// middle.
/// (`hill`: see [`Terrain::clear_line_by`].)
fn clear(
    ground: &Terrain,
    (a, up): (&Block, i32),
    (b, uq): (&Block, i32),
    hill: &mut Hill,
) -> bool {
    let (near, far) = (a.nearest(b.centre), b.nearest(a.centre));
    ground.clear_line_by((near, up), (far, uq), hill)
        || ground.clear_line_by((a.centre, up), (b.centre, uq), hill)
}

/// Whether a regiment of `stats` drawn up as `them` finds `me`, seen so
/// high above the ground, wherever the ground lies between: it has a clear
/// line to it, hears it, or feels it.
fn finds(
    ground: &Terrain,
    me: (&Block, i32),
    (them, stats): (&Block, &UnitStats),
    hill: &mut Hill,
) -> bool {
    let heard = if stats.has(tricks::ANTENNAE) {
        tricks::ANTENNAE_TILES
    } else {
        EARSHOT
    };
    notices(ground, me, (them, lines::eyes_of(stats)), heard, hill)
}

/// Whether what stands as `them` finds `me`, each with its eyes so high
/// above the ground: within `heard`, or by a clear line.
fn notices(
    ground: &Terrain,
    me: (&Block, i32),
    them: (&Block, i32),
    heard: Fx,
    hill: &mut Hill,
) -> bool {
    me.0.touches(them.0, heard) || clear(ground, me, them, hill)
}

/// The side of a cell posts are sorted into, in tiles.
const POST_CELL: i32 = 32;

/// The cell (column, row) of a map `cells` cells across that a point is
/// sorted into; points off the map go to the nearest cell.
fn post_cell(cells: usize, p: FxVec2) -> (usize, usize) {
    let at = |v: Fx| (v.floor_int() / POST_CELL).clamp(0, cells as i32 - 1) as usize;
    (at(p.x), at(p.y))
}

impl Vision {
    pub(crate) fn set_air(&mut self, air: Air) {
        self.air = air;
    }

    /// How far a regiment of `unit` sees in fog of war in this air.
    pub(crate) fn sight(&self, unit: &UnitStats) -> Fx {
        self.air.sight(unit.sight())
    }

    pub(crate) fn new(capacity: usize, terrain: &Terrain, stances: &Stances) -> Vision {
        let active = terrain.has_cover();
        let n = if active { capacity } else { 0 };
        let mut allies = [0u8; PARTIES];
        for (p, mask) in allies.iter_mut().enumerate() {
            for q in 0..PARTIES {
                if !stances.hostile(p as PlayerId, q as PlayerId) {
                    *mask |= 1 << q;
                }
            }
        }
        let mut v = Vision {
            air: Air::CLEAR,
            active,
            allies,
            tracked: Vec::new(),
            sighting: Vec::new(),
            linger: Vec::new(),
            revealed: Vec::new(),
            off_guard: Vec::new(),
            was_engaged: Vec::new(),
            ambushes: Vec::new(),
            fog: false,
            in_sight: Vec::new(),
            sight_linger: Vec::new(),
            unlooked: Vec::new(),
            posts: Vec::new(),
            rumours: Vec::new(),
            banks: Room::NONE,
            in_fog: Vec::new(),
            by_cell: Vec::new(),
            cell_start: Vec::new(),
            cells: 0,
            post_sight: Fx::ZERO,
            post_radius: Fx::ZERO,
            lit: Vec::new(),
            dark_only: Vec::new(),
            in_cover: Vec::new(),
            hid_in: Vec::new(),
            behind: Vec::new(),
            watchers: Vec::new(),
            seen_by: Vec::new(),
            in_fire: Vec::new(),
            fire_lit: Vec::new(),
            any_lit: false,
            post_lit_sight: Fx::ZERO,
            play: 0,
        };
        if active {
            v.reserve(n);
        }
        v
    }

    /// Room for `capacity` regiments' sightings.
    fn reserve(&mut self, capacity: usize) {
        self.tracked = vec![None; capacity];
        self.sighting = vec![0; capacity * PARTIES];
        self.linger = vec![0; capacity * PARTIES];
        self.revealed = vec![0; capacity];
        self.off_guard = vec![0; capacity];
        self.was_engaged = vec![false; capacity];
        self.lit = vec![false; capacity];
        self.dark_only = vec![false; capacity];
        self.in_cover = vec![false; capacity];
        self.hid_in = vec![HidIn::Cover; capacity];
        self.behind = vec![0; capacity];
        self.unlooked = vec![false; capacity];
        self.watchers = Vec::with_capacity(capacity);
        self.seen_by = vec![0; capacity];
        self.in_fire = vec![false; capacity];
        self.fire_lit = vec![false; capacity];
        self.in_fog = vec![false; capacity];
        self.ambushes = Vec::with_capacity(MAX_AMBUSHES);
    }

    /// Play in fog of war from now on, with room for `capacity` regiments
    /// and `buildings` buildings, on a map `map_tiles` across. Only before
    /// the first tick.
    pub(crate) fn fog(&mut self, capacity: usize, buildings: usize, map_tiles: u32) {
        if !self.active {
            self.active = true;
            self.reserve(capacity);
        }
        self.fog = true;
        self.in_sight = vec![0; capacity];
        self.sight_linger = vec![0; capacity * PARTIES];
        // Only looked at without fog.
        self.watchers = Vec::new();
        self.seen_by = Vec::new();
        let posts = buildings + WATCHES;
        self.posts = Vec::with_capacity(posts);
        self.by_cell = Vec::with_capacity(posts);
        self.rumours = Vec::with_capacity(WATCHES);
        self.cells = (map_tiles as usize).div_ceil(POST_CELL as usize).max(1);
        self.cell_start = vec![0; self.cells * self.cells + 1];
    }

    pub(crate) fn fogged(&self) -> bool {
        self.fog
    }

    /// Clear all sight and fog state for a fresh scratch run of `capacity`
    /// regiments, keeping existing heap allocations when they already fit.
    pub(crate) fn reset(
        &mut self,
        capacity: usize,
        terrain: &Terrain,
        stances: &Stances,
        fogged: bool,
        map_tiles: u32,
    ) {
        self.air = Air::CLEAR;
        self.active = terrain.has_cover() || fogged;
        self.allies = [0u8; PARTIES];
        for (p, mask) in self.allies.iter_mut().enumerate() {
            for q in 0..PARTIES {
                if !stances.hostile(p as PlayerId, q as PlayerId) {
                    *mask |= 1 << q;
                }
            }
        }
        if self.active {
            self.tracked.clear();
            self.tracked.resize(capacity, None);
            self.sighting.clear();
            self.sighting.resize(capacity * PARTIES, 0);
            self.linger.clear();
            self.linger.resize(capacity * PARTIES, 0);
            self.revealed.clear();
            self.revealed.resize(capacity, 0);
            self.off_guard.clear();
            self.off_guard.resize(capacity, 0);
            self.was_engaged.clear();
            self.was_engaged.resize(capacity, false);
            self.lit.clear();
            self.lit.resize(capacity, false);
            self.dark_only.clear();
            self.dark_only.resize(capacity, false);
            self.in_cover.clear();
            self.in_cover.resize(capacity, false);
            self.hid_in.clear();
            self.hid_in.resize(capacity, HidIn::Cover);
            self.behind.clear();
            self.behind.resize(capacity, 0);
            self.unlooked.clear();
            self.unlooked.resize(capacity, false);
            self.watchers.clear();
            if !fogged {
                if self.watchers.capacity() < capacity {
                    self.watchers.reserve(capacity - self.watchers.capacity());
                }
                self.seen_by.clear();
                self.seen_by.resize(capacity, 0);
            } else {
                self.seen_by.clear();
            }
            self.in_fire.clear();
            self.in_fire.resize(capacity, false);
            self.fire_lit.clear();
            self.fire_lit.resize(capacity, false);
            self.in_fog.clear();
            self.in_fog.resize(capacity, false);
            self.ambushes.clear();
            if self.ambushes.capacity() < MAX_AMBUSHES {
                self.ambushes
                    .reserve(MAX_AMBUSHES - self.ambushes.capacity());
            }
        } else {
            self.tracked.clear();
            self.sighting.clear();
            self.linger.clear();
            self.revealed.clear();
            self.off_guard.clear();
            self.was_engaged.clear();
            self.lit.clear();
            self.dark_only.clear();
            self.in_cover.clear();
            self.hid_in.clear();
            self.behind.clear();
            self.unlooked.clear();
            self.watchers.clear();
            self.seen_by.clear();
            self.in_fire.clear();
            self.fire_lit.clear();
            self.in_fog.clear();
            self.ambushes.clear();
        }
        self.fog = fogged;
        if fogged {
            self.in_sight.clear();
            self.in_sight.resize(capacity, 0);
            self.sight_linger.clear();
            self.sight_linger.resize(capacity * PARTIES, 0);
            self.posts.clear();
            if self.posts.capacity() < WATCHES {
                self.posts.reserve(WATCHES - self.posts.capacity());
            }
            self.by_cell.clear();
            if self.by_cell.capacity() < WATCHES {
                self.by_cell.reserve(WATCHES - self.by_cell.capacity());
            }
            self.rumours.clear();
            if self.rumours.capacity() < WATCHES {
                self.rumours.reserve(WATCHES - self.rumours.capacity());
            }
            self.cells = (map_tiles as usize).div_ceil(POST_CELL as usize).max(1);
            self.cell_start.clear();
            self.cell_start.resize(self.cells * self.cells + 1, 0);
        } else {
            self.in_sight.clear();
            self.sight_linger.clear();
            self.posts.clear();
            self.by_cell.clear();
            self.rumours.clear();
            self.cells = 0;
            self.cell_start.clear();
        }
        if self.banks.capacity() > 0 {
            self.banks = Room::NONE;
        }
        self.post_sight = Fx::ZERO;
        self.post_radius = Fx::ZERO;
        self.any_lit = false;
        self.post_lit_sight = Fx::ZERO;
        self.play = 0;
    }

    /// Room for `n` fog banks, made when the match starts.
    pub(crate) fn reserve_banks(&mut self, n: usize) {
        self.banks = Room::of(n);
    }

    /// The fog banks stand at `banks` this tick.
    pub(crate) fn drift(&mut self, banks: impl Iterator<Item = FxVec2>) {
        self.banks.clear();
        for at in banks {
            self.banks.offer(at);
        }
    }

    /// Whether `p` lies in a fog bank.
    fn in_bank(&self, p: FxVec2) -> bool {
        let reach = crate::gut_fog::BANK_TILES;
        (self.banks.iter()).any(|&b| crate::generals::near(b, p, reach))
    }

    /// The live rumours, claimed Titan scars, held Shrines and a woken
    /// Titan's beat, for the next update's watch: each lets its owner's
    /// side see so far round its point, dark or not. Only in fog of war.
    pub(crate) fn hear(&mut self, rumours: impl Iterator<Item = (PlayerId, FxVec2, Fx)>) {
        if self.fog {
            self.rumours.clear();
            self.rumours.extend(rumours.take(WATCHES));
        }
    }

    /// In fog of war, as of the last tick: each standing building's owner,
    /// footprint, sight and eyes, then each rumour's.
    pub(crate) fn posts(&self) -> impl Iterator<Item = (PlayerId, Block, Fx, Option<i32>)> + '_ {
        (self.posts.iter()).map(|p| (p.owner, p.block, p.sight, p.eyes))
    }

    /// The parties that share `party`'s sight: itself and its allies.
    pub(crate) fn allies_of(&self, party: PlayerId) -> u8 {
        self.allies.get(usize::from(party)).copied().unwrap_or(0)
    }

    /// Whether `party` sees the regiment in slot `i`, owned by `owner`: in
    /// sight, and not hidden by cover.
    pub(crate) fn sees(&self, party: PlayerId, i: usize, owner: PlayerId) -> bool {
        self.uncovered(party, i, owner)
            && (!self.fog || self.in_sight[i] & (1 << party) != 0 || self.friends(party, owner))
    }

    /// Whether `party` counts the regiment in slot `i`, owned by `owner`,
    /// as facing it on the field: it sees it, or only the dark hides it (in
    /// fog of war, only within its sight; and not behind a hill).
    pub(crate) fn faces(&self, party: PlayerId, i: usize, owner: PlayerId) -> bool {
        self.sees(party, i, owner)
            || (self.in_dark(i)
                && !self.behind(party, i)
                && (!self.fog
                    || (party as usize) < PARTIES && self.in_sight[i] & (1 << party) != 0))
    }

    /// Whether the ground hides the regiment in slot `i` from `party`, as of
    /// its last look.
    fn behind(&self, party: PlayerId, i: usize) -> bool {
        self.active && (party as usize) < PARTIES && self.behind[i] & (1 << party) != 0
    }

    /// Whether the regiment in slot `i` is on the field for `party`: it
    /// faces it, or only a hill hides it.
    pub(crate) fn on_field(&self, party: PlayerId, i: usize, owner: PlayerId) -> bool {
        self.faces(party, i, owner) || (!self.fog && self.behind(party, i) && !self.in_cover[i])
    }

    /// Whether the regiment in slot `i` stands in dead ground no enemy sees
    /// into. Never in fog of war: there it would tell its owner that an
    /// enemy it can't see is near.
    pub(crate) fn in_dead_ground(&self, i: usize, owner: PlayerId) -> bool {
        self.active
            && !self.fog
            && self.behind[i] != 0
            && (0..PARTIES as PlayerId).all(|p| self.friends(p, owner) || !self.sees(p, i, owner))
    }

    /// Whether the regiment in slot `i` is hidden from its enemies by the
    /// dark alone, as of the last update.
    pub(crate) fn in_dark(&self, i: usize) -> bool {
        self.active && self.dark_only[i]
    }

    /// Whether cover leaves the regiment in slot `i`, owned by `owner`, open
    /// to `party` (who may still not have it in sight in fog of war).
    pub(crate) fn uncovered(&self, party: PlayerId, i: usize, owner: PlayerId) -> bool {
        self.friends(party, owner) || self.sighting[i * PARTIES + party as usize] > 0
    }

    /// Whether `party` sees all of `owner`'s regiments, being a friend (or
    /// there being nothing to hide them).
    fn friends(&self, party: PlayerId, owner: PlayerId) -> bool {
        !self.active
            || party as usize >= PARTIES
            || owner as usize >= PARTIES
            || self.allies[owner as usize] & (1 << party) != 0
    }

    /// Whether cover hides the regiment in slot `i` from every party hostile
    /// to its owner (out of sight in fog of war, or hidden only by the
    /// dark or a hill, is not hidden).
    pub(crate) fn hidden(&self, i: usize, owner: PlayerId) -> bool {
        if !self.active || owner as usize >= PARTIES {
            return false;
        }
        // Cover hides; being out of sight in fog of war, in the dark or
        // behind a hill is not hiding.
        if !self.in_cover[i] {
            return false;
        }
        let friends = self.allies[owner as usize];
        (0..PARTIES).all(|p| friends & (1 << p) != 0 || self.sighting[i * PARTIES + p] == 0)
    }

    /// Whether an archer in slot `i`, owned by `owner`, holds its fire at
    /// `party`'s regiments: cover hides it from them (the dark or a hill
    /// alone does not make it hold).
    pub(crate) fn holds_fire(&self, party: PlayerId, i: usize, owner: PlayerId) -> bool {
        self.active && self.in_cover[i] && !self.uncovered(party, i, owner)
    }

    /// Whether the regiment in slot `i` is in the dark and lit, by its own
    /// torches or by standing in their light, as of the last update: it is
    /// shot and seen at the weather's distances, without the night's cut.
    pub(crate) fn lit(&self, i: usize) -> bool {
        // Cleared each update while it isn't dark.
        self.active && self.lit[i]
    }

    /// `distance` (a sight or a range) as far as it reaches in this air, at
    /// a `lit` target or a dark one.
    fn reach(&self, distance: Fx, lit: bool) -> Fx {
        if lit {
            self.air.lit_sight(distance)
        } else {
            self.air.sight(distance)
        }
    }

    /// `distance` (an archer's or tower's range) as far as it reaches at the
    /// regiment in slot `j` in this air: further at a lit one.
    pub(crate) fn reach_at(&self, distance: Fx, j: usize) -> Fx {
        self.reach(distance, self.lit(j))
    }

    /// `distance` as far as it reaches at the furthest target: what a
    /// search for targets must cover (further only while anyone is lit).
    pub(crate) fn reach_any(&self, distance: Fx) -> Fx {
        self.reach(distance, self.active && self.any_lit)
    }

    /// Whether the regiment in slot `i` is caught off guard by an ambush.
    pub(crate) fn off_guard(&self, i: usize) -> bool {
        self.active && self.off_guard[i] > 0
    }

    /// Ambushes sprung in the last tick.
    pub fn ambushes(&self) -> &[Ambush] {
        &self.ambushes
    }

    /// Work out who sees whom after this tick's moves and blows, spring
    /// any ambushes, and end chases after targets gone out of sight.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update(
        &mut self,
        regs: &mut Regiments,
        combat: &Combat,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        fires: &Fires,
        structures: Option<&mut Structures>,
        tick: u32,
    ) {
        if !self.active {
            return;
        }
        self.see_fires(regs, units, fires);
        self.play = tricks::in_play(regs, units);
        self.ambushes.clear();
        self.posts.clear();
        if self.fog
            && let Some(s) = &structures
        {
            // A hidden trap keeps no watch, and nobody sees it from one.
            let watching = s.standing().filter(|&slot| !s.stats_of(slot).hidden());
            self.posts.extend(watching.map(|slot| Post {
                slot: Some(slot),
                owner: s.owner_of(slot),
                block: s.block(slot),
                // As far as the sky lets it see.
                sight: self.air.sight(s.sight(slot)),
                lit_sight: self.air.lit_sight(s.sight(slot)),
                eyes: Some(lines::tower_eyes(s.stats_of(slot).role)),
            }));
            let half = Fx::ONE / 2;
            self.posts
                .extend(self.rumours.iter().map(|&(owner, at, sight)| Post {
                    slot: None,
                    owner,
                    block: Block::square(at, half, half),
                    sight,
                    lit_sight: sight,
                    eyes: None,
                }));
            // A post in a fog bank sees half as far out of it.
            if !self.banks.is_empty() {
                for k in 0..self.posts.len() {
                    if self.in_bank(self.posts[k].block.centre) {
                        let p = &mut self.posts[k];
                        (p.sight, p.lit_sight) = (p.sight / 2, p.lit_sight / 2);
                    }
                }
            }
            self.sort_posts();
        }
        // Timers, and regiments new to their slots.
        for i in 0..regs.alive.len() {
            if !regs.alive[i] {
                self.tracked[i] = None;
                continue;
            }
            if self.tracked[i] != Some(regs.generation[i]) {
                self.start(regs, units, terrain, i);
            }
            self.revealed[i] = self.revealed[i].saturating_sub(1);
            self.off_guard[i] = self.off_guard[i].saturating_sub(1);
            self.in_fog[i] = !self.banks.is_empty() && self.in_bank(regs.position[i]);
        }

        self.light(regs, combat, units, stances);

        // Ambushes, judged on what each side saw before this tick: volleys
        // loosed from hiding, then charges out of it.
        // (A tower that shoots is known to its target's side as it looses,
        // see [`crate::towers`].)
        for &(_, shooter, target) in combat.loosed() {
            let Some(i) = shooter.regiment().and_then(|h| regs.resolve(h)) else {
                continue;
            };
            self.revealed[i] = VOLLEY_REVEAL_TICKS;
            // Out of dead ground only as ordered: archers there shoot by
            // themselves at whatever a friend sees.
            if let Some(j) = regs.resolve(target)
                && (self.hid_in[i] != HidIn::DeadGround || regs.attack_target[i].is_some())
                && self.springs(regs, i, j)
            {
                self.spring(regs, combat, stances, i, j, true);
            }
        }
        for i in 0..regs.alive.len() {
            if !regs.alive[i] {
                continue;
            }
            let engaged = regs.foe(i);
            if let Some(j) = engaged
                && !self.was_engaged[i]
                && self.springs(regs, i, j)
            {
                self.spring(regs, combat, stances, i, j, false);
            }
            self.was_engaged[i] = engaged.is_some();
        }

        // Who sees whom now.
        if !self.fog {
            self.watchers.clear();
            (self.watchers).extend((0..regs.alive.len() as u16).filter(|&i| {
                regs.alive[usize::from(i)] && usize::from(regs.owner[usize::from(i)]) < PARTIES
            }));
        }
        for i in 0..regs.alive.len() {
            if !regs.alive[i] {
                continue;
            }
            let owner = regs.owner[i];
            let friends = (self.allies.get(owner as usize))
                .copied()
                .unwrap_or(u8::MAX);
            let (shade, night) = self.spotting(regs, units, terrain, i);
            let cover = match (shade, night) {
                (Some(c), Some(n)) => Some(c.min(n)),
                (c, n) => c.or(n),
            };
            self.dark_only[i] = shade.is_none() && night.is_some();
            self.in_cover[i] = shade.is_some();
            let exposed = self.exposed(regs, i);
            let fog_now = self.fog && (looks_now(i as u32, tick) || self.unlooked[i]);
            let spotted = match owner as usize {
                o if o < PARTIES => {
                    // A lit regiment is seen as far as by day.
                    let far = fog_now.then_some(self.reach_at(SIGHT, i));
                    self.spotters(regs, combat, units, stances, terrain, i, cover, far)
                }
                _ => Spotted {
                    near: u8::MAX,
                    far: u8::MAX,
                    behind: 0,
                },
            };
            let Spotted { near, far, .. } = spotted;
            if exposed {
                self.behind[i] = 0;
            } else if fog_now {
                self.behind[i] = spotted.behind;
            } else if !self.fog
                && (owner as usize) < PARTIES
                && (self.unlooked[i] || (i as u32).wrapping_add(tick).is_multiple_of(LINES_EVERY))
            {
                self.behind[i] = self.overlooked(regs, units, terrain, structures.as_deref(), i);
                self.unlooked[i] = false;
            }
            let behind = self.behind[i] & !friends;
            if shade.is_some() {
                self.hid_in[i] = HidIn::Cover;
            } else if night.is_some() && near & !friends == 0 {
                self.hid_in[i] = HidIn::Dark;
            } else if behind != 0 {
                self.hid_in[i] = HidIn::DeadGround;
            }
            let direct = if cover.is_some() {
                friends | near
            } else {
                u8::MAX
            } & !behind;
            if fog_now {
                let now = friends | far;
                let mut in_sight = 0;
                for p in 0..PARTIES {
                    let k = i * PARTIES + p;
                    if now & (1 << p) != 0 {
                        self.sight_linger[k] = LINGER_TICKS;
                    } else {
                        self.sight_linger[k] =
                            self.sight_linger[k].saturating_sub(SIGHT_EVERY as u8);
                    }
                    if self.sight_linger[k] > 0 {
                        in_sight |= 1 << p;
                    }
                }
                self.in_sight[i] = in_sight;
                self.unlooked[i] = false;
            }
            // One that came up behind a hill, never in sight, was never
            // seen: nothing lingers.
            if self.fog && behind != 0 {
                let unseen = behind & !self.in_sight[i];
                for p in (0..PARTIES).filter(|p| unseen & (1 << p) != 0) {
                    self.linger[i * PARTIES + p] = 0;
                }
            }
            for p in 0..PARTIES {
                let k = i * PARTIES + p;
                if direct & (1 << p) != 0 {
                    self.linger[k] = LINGER_TICKS;
                } else if self.linger[k] > 0 {
                    self.linger[k] -= 1;
                } else {
                    self.sighting[k] = 0;
                    continue;
                }
                self.sighting[k] = (self.sighting[k] + 1).min(SURPRISE_TICKS);
            }
        }

        if let Some(s) = structures {
            self.look_at_buildings(regs, combat, units, stances, terrain, s, tick);
        }

        // A chase after a target its side no longer sees ends where the
        // target was last seen.
        for i in 0..regs.alive.len() {
            if !regs.alive[i] {
                continue;
            }
            let Some(j) = regs.attack_target[i].and_then(|h| regs.resolve(h)) else {
                continue;
            };
            // One lost in the dark is followed by its sound.
            if self.faces(regs.owner[i], j, regs.owner[j]) {
                continue;
            }
            regs.attack_target[i] = None;
            if regs.target[i].is_some() {
                regs.target[i] = Some(regs.position[j]);
            }
        }
    }

    /// Start tracking the regiment just placed in slot `i`: seen by
    /// everyone if it stands in the open (so a regiment placed in plain
    /// view is no surprise), by its own side only if it starts in cover.
    pub(crate) fn start(
        &mut self,
        regs: &Regiments,
        units: &[UnitStats],
        terrain: &Terrain,
        i: usize,
    ) {
        if !self.active {
            return;
        }
        self.tracked[i] = Some(regs.generation[i]);
        self.in_fog[i] = !self.banks.is_empty() && self.in_bank(regs.position[i]);
        if self.fog {
            self.in_sight[i] = (self.allies.get(regs.owner[i] as usize))
                .copied()
                .unwrap_or(u8::MAX);
            self.sight_linger[i * PARTIES..(i + 1) * PARTIES].fill(0);
        }
        self.unlooked[i] = true;
        self.behind[i] = 0;
        self.revealed[i] = 0;
        self.off_guard[i] = 0;
        self.was_engaged[i] = false;
        // A slot's last regiment's fire is not its own.
        self.in_fire[i] = false;
        self.fire_lit[i] = false;
        // Placed in the dark in the open, it is in plain view as placed.
        let in_open = self.spotting(regs, units, terrain, i).0.is_none();
        self.lit[i] = false;
        self.dark_only[i] = false;
        self.in_cover[i] = !in_open;
        self.hid_in[i] = HidIn::Cover;
        let friends = self
            .allies
            .get(regs.owner[i] as usize)
            .copied()
            .unwrap_or(u8::MAX);
        for p in 0..PARTIES {
            let k = i * PARTIES + p;
            self.sighting[k] = if in_open || friends & (1 << p) != 0 {
                SURPRISE_TICKS
            } else {
                0
            };
            self.linger[k] = 0;
        }
    }

    /// Let every party have seen the regiment in slot `i` for a while, so
    /// it is no surprise to anyone (it stays seen while a reason holds).
    pub(crate) fn show(&mut self, i: usize) {
        if !self.active {
            return;
        }
        let k = i * PARTIES;
        self.sighting[k..k + PARTIES].fill(SURPRISE_TICKS);
        self.linger[k..k + PARTIES].fill(LINGER_TICKS);
        self.behind[i] = 0;
    }

    /// Whether the regiment in slot `i` takes `party` by surprise: that
    /// party first saw it less than [`SURPRISE_TICKS`] ago.
    fn surprises(&self, i: usize, party: PlayerId) -> bool {
        party < PARTIES as u8 && self.sighting[i * PARTIES + party as usize] < SURPRISE_TICKS
    }

    /// Whether regiment `i` springs an ambush on regiment `j` as it shoots
    /// or closes with it: `j`'s side first saw it only just now. Out of the
    /// dark (hidden by it alone) or dead ground at night, not on a regiment
    /// with torches lit, which sees what comes at it; and out of the dark or dead ground, not when
    /// `i`'s side has only just seen `j` too, as both stumble on each
    /// other.
    fn springs(&self, regs: &Regiments, i: usize, j: usize) -> bool {
        if !self.surprises(i, regs.owner[j]) {
            return false;
        }
        let watched = || !self.surprises(j, regs.owner[i]);
        match self.hid_in[i] {
            HidIn::Cover => true,
            // By day (dawn included) the dark is gone, and torches don't
            // burn.
            HidIn::Dark => !self.air.dark || !regs.torches[j] && watched(),
            HidIn::DeadGround => !(self.air.dark && regs.torches[j]) && watched(),
        }
    }

    /// Regiment `i` springs an ambush on regiment `j`.
    fn spring(
        &mut self,
        regs: &mut Regiments,
        combat: &Combat,
        stances: &Stances,
        i: usize,
        j: usize,
        volley: bool,
    ) {
        if volley {
            morale::shake(regs, j, VOLLEY_SHOCK, morale::WHY_AMBUSH);
        } else {
            morale::shake(regs, j, AMBUSH_SHOCK, morale::WHY_AMBUSH);
            self.off_guard[j] = OFF_GUARD_TICKS;
            morale::shake_friends(
                regs,
                combat,
                stances,
                j,
                RIPPLE_TILES,
                AMBUSH_RIPPLE,
                morale::WHY_AMBUSH,
            );
        }
        if self.ambushes.len() < MAX_AMBUSHES {
            self.ambushes.push(Ambush {
                ambusher: regs.handle(i),
                victim: regs.handle(j),
                volley,
            });
        }
        // Sprung: the victim's side knows all about it now, so it springs
        // one ambush, not one per blow or volley.
        let friends = self.allies[regs.owner[j] as usize];
        for p in 0..PARTIES {
            if friends & (1 << p) != 0 {
                self.sighting[i * PARTIES + p] = SURPRISE_TICKS;
                self.linger[i * PARTIES + p] = LINGER_TICKS;
            }
        }
    }

    /// How close, edge to edge, an enemy must come to see regiment `i`: as
    /// its cover lets it hide, and as the dark does (in the dark and
    /// unlit); `None` for either when it doesn't hide it. Neither hides it
    /// while it fights, has just loosed a volley, or carries lit torches in
    /// the dark.
    fn spotting(
        &self,
        regs: &Regiments,
        units: &[UnitStats],
        terrain: &Terrain,
        i: usize,
    ) -> (Option<Fx>, Option<Fx>) {
        if self.exposed(regs, i) || (self.air.dark && regs.torches[i]) {
            return (None, None);
        }
        let traits = &units[usize::from(regs.unit[i])];
        let (stealthy, tall) = (traits.has(tricks::STEALTHY), traits.has(tricks::TALL));
        let b = Block::of(regs, units, i);
        let (c, across, along) = (b.centre, b.right * b.half_width, b.forward * b.half_depth);
        let (mut wood, mut covered) = (0, 0);
        for p in [
            c,
            c + across + along,
            c + across - along,
            c - across + along,
            c - across - along,
        ] {
            match terrain.cover(p) {
                Cover::Wood => {
                    wood += 1;
                    covered += 1;
                }
                Cover::Grass => covered += 1,
                Cover::Open => {}
            }
        }
        let moving = regs.target[i].is_some();
        let cover = if wood >= 4 {
            Some(if moving { WOOD_MOVING } else { WOOD_STILL })
        } else if covered >= 4 && !tall && (!moving || stealthy) {
            // Low as they are, they rustle: twice as far on the march.
            Some(if moving { GRASS_STILL * 2 } else { GRASS_STILL })
        } else {
            None
        };
        let stealthily = |d: Fx| {
            if stealthy {
                d * tricks::STEALTHY_PERCENT / 100
            } else {
                d
            }
        };
        // Standing tall gives nobody away in the dark.
        let cover = cover.map(|d| {
            if tall && !stealthy {
                d * tricks::TALL_PERCENT / 100
            } else {
                stealthily(d)
            }
        });
        let night = (self.air.dark && !self.lit[i]).then_some(if moving {
            DARK_MOVING
        } else {
            DARK_STILL
        });
        (cover, night.map(stealthily))
    }

    /// Whether regiment `i` gives itself away wherever it stands: it
    /// fights, has just loosed a volley or stands in burning woods.
    fn exposed(&self, regs: &Regiments, i: usize) -> bool {
        regs.engaged[i].is_some() || self.revealed[i] > 0 || self.in_fire[i]
    }

    /// Without fog of war: the enemy parties that the ground hides
    /// regiment `i` from (each with regiments or buildings, none of which has a
    /// clear line to it).
    fn overlooked(
        &mut self,
        regs: &Regiments,
        units: &[UnitStats],
        terrain: &Terrain,
        structures: Option<&Structures>,
        i: usize,
    ) -> u8 {
        let friends = self.allies[usize::from(regs.owner[i])];
        let me = Block::of(regs, units, i);
        let eyes = lines::eyes_of(&units[usize::from(regs.unit[i])]);
        let n = self.watchers.len();
        let (mut clear, mut foes) = (0u8, 0u8);
        // Foes stand together, so the same hill mostly hides it from the next.
        let mut hill = Hill::default();
        let first = usize::from(self.seen_by[i]).min(n - 1);
        for w in core::iter::once(first).chain(0..n) {
            let j = usize::from(self.watchers[w]);
            let party = 1u8 << regs.owner[j];
            if friends & party != 0 || clear & party != 0 {
                continue;
            }
            foes |= self.allies[usize::from(regs.owner[j])];
            let them = Block::of(regs, units, j);
            let stats = &units[usize::from(regs.unit[j])];
            if finds(terrain, (&me, eyes), (&them, stats), &mut hill) {
                clear |= self.allies[usize::from(regs.owner[j])];
                self.seen_by[i] = w as u16;
            }
        }
        for (s, slot) in structures
            .iter()
            .flat_map(|s| s.standing().map(move |k| (s, k)))
        {
            let owner = usize::from(s.owner_of(slot));
            let stats = s.stats_of(slot);
            if owner >= PARTIES || (friends | clear) & (1 << owner) != 0 || stats.hidden() {
                continue;
            }
            foes |= self.allies[owner];
            let post = (&s.block(slot), lines::tower_eyes(stats.role));
            if notices(terrain, (&me, eyes), post, EARSHOT, &mut hill) {
                clear |= self.allies[owner];
            }
        }
        // A party with nobody on the field sees no more than those the
        // ground blinds.
        if foes & !clear == 0 {
            0
        } else {
            !friends & !clear
        }
    }

    /// Who touches burning woods, and who stands in a fire's light.
    fn see_fires(&mut self, regs: &Regiments, units: &[UnitStats], fires: &Fires) {
        if fires.burning().is_empty() {
            self.in_fire.fill(false);
            self.fire_lit.fill(false);
            return;
        }
        for i in 0..regs.alive.len() {
            (self.in_fire[i], self.fire_lit[i]) = if regs.alive[i] {
                let (touched, lit) = fires.near(&Block::of(regs, units, i), TORCH_LIGHT);
                (touched > 0, lit)
            } else {
                (false, false)
            };
        }
    }

    /// Whether the regiment in slot `i` touches burning woods, as of the
    /// last update.
    pub(crate) fn in_fire(&self, i: usize) -> bool {
        self.active && self.in_fire[i]
    }

    /// Mark who is lit this tick: in the dark, every regiment with its
    /// torches lit, and every one standing within [`TORCH_LIGHT`] of one
    /// (theirs or anyone's).
    fn light(&mut self, regs: &Regiments, combat: &Combat, units: &[UnitStats], stances: &Stances) {
        self.lit.fill(false);
        self.any_lit = false;
        if !self.air.dark {
            return;
        }
        // In a fire's light (see [`crate::fire`]).
        for (b, &lit) in self.fire_lit.iter().enumerate() {
            if lit {
                self.lit[b] = true;
                self.any_lit = true;
            }
        }
        let at = placement!(regs, stances);
        let lit = &mut self.lit;
        for b in (0..regs.alive.len()).filter(|&b| regs.alive[b] && regs.torches[b]) {
            self.any_lit = true;
            lit[b] = true;
            let torch = Block::of(regs, units, b);
            let reach = TORCH_LIGHT + torch.radius() + combat.max_radius();
            let owner = regs.owner[b];
            for whose in [Whose::Enemies(owner), Whose::Friends(owner)] {
                combat.each_near(&at, torch.centre, reach, whose, |j| {
                    if !lit[j] && torch.touches(&Block::of(regs, units, j), TORCH_LIGHT) {
                        lit[j] = true;
                    }
                });
            }
        }
    }

    /// The parties with a regiment (theirs or an ally's), or in fog of war
    /// a building, within `near` of regiment `i`, edge to edge, as a bit
    /// set; and the same within `far`, both in one search (none for a
    /// distance not given). A building looks no further than its own sight.
    /// Those within `far` that the ground hides it from are told apart.
    #[allow(clippy::too_many_arguments)]
    fn spotters(
        &self,
        regs: &Regiments,
        combat: &Combat,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        i: usize,
        near: Option<Fx>,
        far: Option<Fx>,
    ) -> Spotted {
        let (mut seen_near, mut seen_far, mut behind) = (0u8, 0u8, 0u8);
        let mut hill = Hill::default();
        let eyes = lines::eyes_of(&units[usize::from(regs.unit[i])]);
        // What gives itself away is seen over any hill.
        let level = self.exposed(regs, i);
        // Fog between them halves how far either sees.
        let fogged = self.in_fog[i];
        let in_fog = |j: usize| fogged || self.in_fog[j];
        let half = |d: Option<Fx>, fog: bool| if fog { d.map(|d| d / 2) } else { d };
        // How far off a watcher from on high spots it.
        let higher = far.map(tricks::from_on_high);
        let furthest = if self.play & tricks::HIGH_WATCH != 0 {
            higher
        } else {
            far
        };
        let nearest = near.map(|d| keenest(self.play, d));
        let Some(reach) = half(nearest.max(furthest), fogged) else {
            return Spotted::default();
        };
        let at = placement!(regs, stances);
        let me = Block::of(regs, units, i);
        let looks = |seen: u8, party: usize, them: &Block, d: Option<Fx>| {
            seen & (1 << party) == 0 && d.is_some_and(|d| me.touches(them, d))
        };
        combat.each_near(
            &at,
            me.centre,
            reach + me.radius() + combat.max_radius(),
            Whose::Enemies(regs.owner[i]),
            |j| {
                let party = regs.owner[j] as usize;
                if party >= PARTIES || seen_near & seen_far & (1 << party) != 0 {
                    return;
                }
                let them = Block::of(regs, units, j);
                let fog = in_fog(j);
                let stats = &units[usize::from(regs.unit[j])];
                let near = near.map(|d| keenest(stats.tricks, d));
                let far = if stats.has(tricks::HIGH_WATCH) {
                    higher
                } else {
                    far
                };
                if looks(seen_near, party, &them, half(near, fog)) {
                    seen_near |= self.allies[party];
                }
                if looks(seen_far, party, &them, half(far, fog)) {
                    if level || finds(terrain, (&me, eyes), (&them, stats), &mut hill) {
                        seen_far |= self.allies[party];
                    } else {
                        behind |= self.allies[party];
                    }
                }
            },
        );
        let lit = self.lit(i);
        if let Some(d) = half(near, fogged) {
            (seen_near, _) = self.posts_near(&me, regs.owner[i], d, lit, None, seen_near);
        }
        if let Some(d) = half(far, fogged) {
            let over = (!level).then_some((terrain, eyes));
            let hid;
            (seen_far, hid) = self.posts_near(&me, regs.owner[i], d, lit, over, seen_far);
            behind |= hid;
        }
        Spotted {
            near: seen_near,
            far: seen_far,
            behind: behind & !seen_far,
        }
    }

    /// Sort this tick's posts into their cells (a counting sort into room
    /// reserved at the start).
    fn sort_posts(&mut self) {
        let cells = self.cells;
        let cell = |p: &Post| {
            let (x, y) = post_cell(cells, p.block.centre);
            y * cells + x
        };
        // Count each cell's posts, sum them so each cell holds where its
        // posts end, then fill backwards, leaving where each one starts.
        self.cell_start.fill(0);
        (self.post_sight, self.post_lit_sight, self.post_radius) = (Fx::ZERO, Fx::ZERO, Fx::ZERO);
        for p in &self.posts {
            self.cell_start[cell(p)] += 1;
            self.post_sight = self.post_sight.max(p.sight);
            self.post_lit_sight = self.post_lit_sight.max(p.lit_sight);
            self.post_radius = self.post_radius.max(p.block.radius());
        }
        for k in 1..self.cell_start.len() {
            self.cell_start[k] += self.cell_start[k - 1];
        }
        self.by_cell.clear();
        self.by_cell.extend_from_slice(&self.posts);
        for p in self.posts.iter().rev() {
            let k = cell(p);
            self.cell_start[k] -= 1;
            self.by_cell[self.cell_start[k] as usize] = *p;
        }
    }

    /// The parties hostile to `owner` with a building within `distance` of
    /// `me` (and within its own sight, as far as it sees a `lit` one), edge
    /// to edge; and those with one that would be but for the ground `over`
    /// which it looks at `me`, seen that high above it (none: any line is
    /// clear). `seen` holds those known to see it already, whose buildings
    /// aren't asked.
    #[allow(clippy::too_many_arguments)]
    fn posts_near(
        &self,
        me: &Block,
        owner: PlayerId,
        distance: Fx,
        lit: bool,
        over: Option<(&Terrain, i32)>,
        mut seen: u8,
    ) -> (u8, u8) {
        if self.by_cell.is_empty() {
            return (seen, 0);
        }
        let mut behind = 0u8;
        let mut hill = Hill::default();
        // Only cells a post seeing `me` could stand in.
        let furthest = if lit {
            self.post_lit_sight
        } else {
            self.post_sight
        };
        let reach = distance.min(furthest) + me.radius() + self.post_radius;
        let (x0, y0) = post_cell(self.cells, me.centre - FxVec2::new(reach, reach));
        let (x1, y1) = post_cell(self.cells, me.centre + FxVec2::new(reach, reach));
        for y in y0..=y1 {
            let row = y * self.cells;
            let (from, to) = (self.cell_start[row + x0], self.cell_start[row + x1 + 1]);
            for post in &self.by_cell[from as usize..to as usize] {
                let p = post.owner as usize;
                if p >= PARTIES || seen & (1 << p) != 0 || self.allies[p] & (1 << owner) != 0 {
                    continue;
                }
                // Far off by the centres: no need for the block test.
                let gap = distance.min(if lit { post.lit_sight } else { post.sight });
                let reach = u64::from(
                    (gap + me.radius() + post.block.radius())
                        .raw()
                        .unsigned_abs(),
                );
                if (post.block.centre - me.centre).length_sq_raw() <= reach * reach
                    && me.touches(&post.block, gap)
                {
                    let clear = match (over, post.eyes) {
                        (Some((terrain, high)), Some(eyes)) => {
                            notices(terrain, (me, high), (&post.block, eyes), EARSHOT, &mut hill)
                        }
                        _ => true,
                    };
                    if clear {
                        seen |= self.allies[p];
                    } else {
                        behind |= self.allies[p];
                    }
                }
            }
        }
        (seen, behind & !seen)
    }

    /// Mark who has now seen each building: its side, and any party with a
    /// regiment within [`SIGHT`] of it or a building within its sight. Each
    /// building looks once in [`SIGHT_EVERY`] ticks.
    #[allow(clippy::too_many_arguments)]
    fn look_at_buildings(
        &self,
        regs: &Regiments,
        combat: &Combat,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        structures: &mut Structures,
        tick: u32,
    ) {
        let at = placement!(regs, stances);
        // The parties in play: once all of them have seen a building there
        // is nothing more to look for.
        let present = (0..regs.alive.len())
            .filter(|&i| regs.alive[i])
            .map(|i| regs.owner[i])
            .chain(self.posts.iter().map(|p| p.owner))
            .filter(|&p| (p as usize) < PARTIES)
            .fold(0u8, |m, p| m | 1 << p);
        for post in &self.posts {
            let o = post.owner as usize;
            // A rumour is no building to be seen.
            let Some(slot) = post.slot else {
                continue;
            };
            if o >= PARTIES
                || !looks_now(slot as u32, tick)
                || structures.seen(slot) & present == present
            {
                continue;
            }
            let block = post.block;
            let eyes = lines::tower_eyes(structures.stats_of(slot).role);
            let known = self.allies[o] | structures.seen(slot);
            let foes = [Whose::Enemies(o as PlayerId)];
            let seen = self.who_sees(
                &at, regs, combat, units, terrain, &block, o, eyes, known, &foes,
            );
            structures.mark_seen(slot, seen);
        }
        if structures.remembered.is_empty() {
            return;
        }
        // Those gone: who sees the spot sees it empty. One that has only
        // just gone is looked for at once, so whoever watched it go knows.
        let mut remembered = core::mem::take(&mut structures.remembered);
        remembered.look(|v, fresh| {
            if usize::from(v.owner) >= PARTIES || !(fresh || looks_now(v.handle.index, tick)) {
                return 0;
            }
            let block = crate::structures::foot_block(v.footprint());
            let role = structures.buildings()[usize::from(v.building)].role;
            // (Only those who don't know yet are asked.)
            let known = self.allies[usize::from(v.owner)] | !v.seen;
            let eyes = lines::tower_eyes(role);
            // Someone since at peace with its owner has eyes too.
            let all = [Whose::Enemies(v.owner), Whose::Friends(v.owner)];
            let o = usize::from(v.owner);
            self.who_sees(
                &at, regs, combat, units, terrain, &block, o, eyes, known, &all,
            )
        });
        structures.remembered = remembered;
    }

    /// Whether `party`'s side sees building `v` now (see
    /// [`crate::World::sees_building`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sees_building(
        &self,
        regs: &Regiments,
        combat: &Combat,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        structures: &Structures,
        party: PlayerId,
        v: &StructureView,
    ) -> bool {
        let (o, p) = (usize::from(v.owner), usize::from(party));
        if o >= PARTIES || p >= PARTIES || self.allies[p] & (1 << o) != 0 {
            return true;
        }
        let at = placement!(regs, stances);
        let block = crate::structures::foot_block(v.footprint());
        let eyes = lines::tower_eyes(structures.buildings()[usize::from(v.building)].role);
        // (Only this side is asked.)
        let others = !self.allies[p];
        let all = [Whose::Enemies(v.owner), Whose::Friends(v.owner)];
        let seen = self.who_sees(
            &at, regs, combat, units, terrain, &block, o, eyes, others, &all,
        );
        seen & (1 << p) != 0
    }

    /// The parties in `known`, and those that see `block`, a building's of
    /// `owner`'s (`eyes` high): from a regiment of `whose` within [`SIGHT`]
    /// of it or a building within its sight.
    #[allow(clippy::too_many_arguments)]
    fn who_sees(
        &self,
        at: &crate::combat::Placement,
        regs: &Regiments,
        combat: &Combat,
        units: &[UnitStats],
        terrain: &Terrain,
        block: &Block,
        owner: usize,
        eyes: i32,
        known: u8,
        whose: &[Whose],
    ) -> u8 {
        // Fog round the building, or round the one looking, halves how
        // far it is seen from.
        let fogged = !self.banks.is_empty() && self.in_bank(block.centre);
        let usual = self.air.sight(SIGHT);
        let usual = if fogged { usual / 2 } else { usual };
        let furthest = if self.play & tricks::HIGH_WATCH != 0 {
            tricks::from_on_high(usual)
        } else {
            usual
        };
        let mut seen = known;
        let mut hill = Hill::default();
        for &whose in whose {
            combat.each_near(
                at,
                block.centre,
                furthest + block.radius() + combat.max_radius(),
                whose,
                |j| {
                    let party = regs.owner[j] as usize;
                    let stats = &units[usize::from(regs.unit[j])];
                    let sight = if stats.has(tricks::HIGH_WATCH) {
                        furthest
                    } else {
                        usual
                    };
                    let sight = if !fogged && self.in_fog[j] {
                        sight / 2
                    } else {
                        sight
                    };
                    if party >= PARTIES || seen & (1 << party) != 0 {
                        return;
                    }
                    let them = Block::of(regs, units, j);
                    if block.touches(&them, sight)
                        && finds(terrain, (block, eyes), (&them, stats), &mut hill)
                    {
                        seen |= self.allies[party];
                    }
                },
            );
        }
        // Each building looks as far as its own sight.
        let over = Some((terrain, eyes));
        self.posts_near(block, owner as PlayerId, Fx::MAX, false, over, seen)
            .0
    }

    pub(crate) fn hash_into(&self, regs: &Regiments, h: &mut StateHasher) {
        if !self.active {
            return;
        }
        for i in 0..regs.alive.len() {
            if !regs.alive[i] || self.tracked[i].is_none() {
                continue;
            }
            for k in i * PARTIES..(i + 1) * PARTIES {
                h.u16(self.sighting[k]);
                h.u8(self.linger[k]);
            }
            h.u8(self.revealed[i]);
            h.u8(self.off_guard[i]);
            h.u8(u8::from(self.was_engaged[i]));
            // Read by the next tick's combat (and by `hidden`).
            h.u8(u8::from(self.lit[i])
                | u8::from(self.dark_only[i]) << 1
                | (self.hid_in[i] as u8) << 2
                | u8::from(self.in_cover[i]) << 4
                | u8::from(self.unlooked[i]) << 5);
            h.u8(self.behind[i]);
            if self.fog {
                h.u8(self.in_sight[i]);
                for k in i * PARTIES..(i + 1) * PARTIES {
                    h.u8(self.sight_linger[k]);
                }
            }
        }
    }
}
