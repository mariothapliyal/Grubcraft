//! One man: where his place is, how he stands, and what he is doing.

use gc_sim::combat::hit_percent;
use gc_sim::{Mass, RegimentHandle};
use glam::Vec2;

use crate::puppets::{DUEL_GAP, DUEL_LEASH, FALL_GLANCE_LATE, LEASH_BOLD, jitter, unit_hash};

const SPEAR_GAP: f32 = 1.4;

const BIG_GAP: f32 = 1.05;

const SMALL_GAP: f32 = 0.6;

/// How much later each rank behind the front one follows its regiment into a
/// stance or out of one, in seconds, so it ripples back.
const STANCE_RANK_LATE: f32 = 0.07;

/// How a regiment's state shows on its men, but for the blows they deal and
/// take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stance {
    #[default]
    None,
    /// In a shield wall: shields up.
    Guarded,
    /// Spears set against a charge.
    Braced,
    /// Closing on a foe it is about to charge: weapons levelled.
    Charging,
}

/// The stance of a man of rank `rank`, `age` seconds after his regiment went
/// from `was` to `now`.
pub(super) fn stance_at(was: Stance, now: Stance, age: f32, rank: f32) -> Stance {
    if age < rank * STANCE_RANK_LATE {
        was
    } else {
        now
    }
}

/// One regiment as the renderer sees it this frame, already interpolated.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub handle: RegimentHandle,
    /// Unit type, so the fallen keep their model.
    pub unit: u16,
    pub centre: Vec2,
    /// Unit vector of the regiment's facing.
    pub facing: Vec2,
    pub files: u16,
    pub models: u16,
    pub file_spacing: f32,
    pub rank_spacing: f32,
    /// Marching speed in tiles per second.
    pub speed: f32,
    /// Fighting in melee: the front ranks lunge at the enemy.
    pub engaged: bool,
    /// Running away: the ranks come apart.
    pub routing: bool,
    /// Ordered to run.
    pub running: bool,
    /// Out of order from pushing through friends, 0 (in order) to 1 (fully
    /// disordered): the ranks break up, soldiers mill and look about.
    pub disorder: f32,
    /// How much of the block stands under trees, 0 (none) to 1 (all of
    /// it): the ranks loosen there, picking their way between the trunks.
    pub wooded: f32,
    /// Ticks of charge bonus left (`RegimentView::charge`), counting down
    /// from `CHARGE_TICKS` as a charge hits home.
    pub charge: u16,
    /// How hard a charge that ploughed into its ranks still drives it
    /// back: 1 while more than [`super::DENT_EASE_TICKS`] of it are left, falling
    /// to 0 as the regiment holds again (`RegimentView::ploughed`), and
    /// which regiment charged: the line dents where that charge went in.
    pub ploughed: f32,
    pub ploughed_by: Option<RegimentHandle>,
    /// The slot its side's general stands in, if he rides with it.
    pub general: Option<u8>,
    pub fighter: Fighter,
    pub stance: Stance,
}

/// A wall piece a manning regiment stands on: its centre, how high above
/// the ground there its top is, and for a piece longer than a tile (a
/// gatehouse) the half of its length along it, else zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallSlot {
    pub centre: Vec2,
    pub lift: f32,
    pub half: Vec2,
}

/// Across how much of each tile of a piece men sharing it spread, in tiles.
const WALL_SPREAD: f32 = 0.8;

/// How many men a wall slot has room for in one rank: one a tile of its
/// length.
fn slot_room(slot: &WallSlot) -> usize {
    ((slot.half.length() * 2.0).round() as usize).max(1)
}

/// Where soldier `k` of `models` stands on `slots` (never empty): the slots
/// give one place a tile of their length, in order, and soldier `k` takes
/// place `k % places`. Men beyond the places make further ranks. On a
/// single tile they spread along `across` (a unit vector along the wall,
/// across the way they face); on a long slot, across its depth. Also the
/// height of the top there.
pub(super) fn wall_stand(slots: &[WallSlot], k: usize, models: usize, across: Vec2) -> (Vec2, f32) {
    let places: usize = slots.iter().map(slot_room).sum();
    let (place, nth) = (k % places, k / places);
    // How many men share this place.
    let sharing = (models.saturating_sub(place)).div_ceil(places).max(1);
    let step = WALL_SPREAD / sharing as f32;
    let off = (nth as f32 - (sharing - 1) as f32 / 2.0) * step;
    let (mut left, mut slot) = (place, slots[0]);
    for s in slots {
        slot = *s;
        if left < slot_room(s) {
            break;
        }
        left -= slot_room(s);
    }
    let len = slot.half.length();
    if len > 0.0 {
        let along = slot.half / len;
        let tile = left as f32 - (slot_room(&slot) - 1) as f32 / 2.0;
        let side = Vec2::new(-along.y, along.x);
        (slot.centre + along * tile + side * off, slot.lift)
    } else {
        (slot.centre + across * off, slot.lift)
    }
}

/// How a regiment's soldiers fight, from its unit's stats and state, which
/// decides what their blows do on screen.
#[derive(Clone, Copy, Debug)]
pub struct Fighter {
    /// Melee attack, and melee defence in its formation against blows on
    /// its front and on its flanks or rear.
    pub attack: i32,
    pub defence: i32,
    pub flank_defence: i32,
    /// Percent of the usual share of blows that land: fewer for a wavering
    /// regiment or one without room for its weapons.
    pub sharpness: u32,
    pub shield: bool,
    pub mass: Mass,
    /// Big swinging blades, which hit a guard like a heavier man.
    pub heavy_blade: bool,
    /// Spears and pikes: the second rank fights too, over the shoulders of
    /// the first, and men hold a spear's length from their foe.
    pub reach: bool,
}

impl Default for Fighter {
    fn default() -> Fighter {
        Fighter {
            attack: 0,
            defence: 0,
            flank_defence: 0,
            sharpness: 100,
            shield: false,
            mass: Mass::Medium,
            heavy_blade: false,
            reach: false,
        }
    }
}

impl Fighter {
    /// The chance (0 to 1) a blow gets through a guard of `defence`: the
    /// simulation's chance to hit.
    pub(super) fn lands(&self, defence: i32) -> f32 {
        hit_percent(self.attack, defence) as f32 * self.sharpness as f32 / 10_000.0
    }

    /// The gap this man keeps from his foe, in tiles.
    pub(super) fn gap(&self) -> f32 {
        match () {
            _ if self.reach => SPEAR_GAP,
            _ if self.heavy_blade || self.mass == Mass::Heavy => BIG_GAP,
            _ if self.mass == Mass::Light => SMALL_GAP,
            _ => DUEL_GAP,
        }
    }

    /// Classes of mass a heavy man has over `them`; with `blade`, a big
    /// swinging blade makes its wielder heavy, and one class heavier. None
    /// for lighter men: only monsters, cavalry and great blades bowl men
    /// over.
    pub(super) fn outweighs(&self, them: &Fighter, blade: bool) -> f32 {
        let blade = blade && self.heavy_blade;
        if self.mass < Mass::Heavy && !blade {
            return 0.0;
        }
        (self.mass as i32 + i32::from(blade) - them.mass as i32).max(0) as f32
    }
}

/// A charge's dent in a line (see [`super::Puppets::dent`]), in the line's own
/// frame: where the charger stands and the way it drives, how far either
/// side of it the line gives, where the line starts along that way and how
/// deep it is, and how far it dents at most, in tiles.
pub(super) struct Dent {
    pub(super) from: Vec2,
    pub(super) push: Vec2,
    pub(super) half: f32,
    pub(super) near: f32,
    pub(super) span: f32,
    pub(super) depth: f32,
}

/// One soldier ready to draw.
#[derive(Clone, Copy, Debug)]
pub struct Soldier {
    pub pos: Vec2,
    pub facing: Vec2,
    /// How fast he moved this frame, in tiles per second.
    pub speed: f32,
    /// Moving against the way he faces: giving ground with his face to the
    /// enemy, so he steps backwards.
    pub backing: bool,
    /// In a fighting rank (the front one, and the second for spears),
    /// striking at the enemy.
    pub striking: bool,
    /// Waiting his turn behind the fighting ranks and standing still, and
    /// shouting at the enemy: how many seconds into his shout.
    pub shouting: Option<f32>,
    /// What he is doing in a duel: paired with an enemy soldier and trading
    /// blows, or still reeling from one. `None` out of a duel.
    pub fight: Option<Move>,
    /// A stable value in [0, 1) per soldier, to keep animations out of step.
    pub phase: f32,
    /// A stable value per soldier for his look (`models::look`), which he
    /// keeps when he falls.
    pub look: u8,
    /// His side's general (see [`gc_sim::generals`]), drawn to stand out.
    pub general: bool,
    /// How far he bends to strike down at a man lying at his feet (a
    /// finisher), 0 (not at all) to 1.
    pub stoop: f32,
    /// How high above the ground he stands: on a wall top, else 0.
    pub lift: f32,
    /// Where he turns his head (and chest) on top of his move, for the
    /// detail near the camera: a flinch from a blow, or a look at a comrade
    /// falling beside him.
    pub head: Option<Head>,
    /// The stance he takes: his regiment's, once it has come to his rank.
    pub stance: Stance,
}

/// A turn of a soldier's upper body on top of his move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Head {
    /// Radians toward his left.
    pub yaw: f32,
    /// Radians down (negative: back).
    pub pitch: f32,
}

/// A dueling soldier's move, with how far through it he is (0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    /// Weapon up, waiting for an opening.
    Guard,
    /// Swinging at his man, `at` of the way through: `blow` counts his
    /// rounds of blows (one more each swing), so each may be another of his
    /// attacks; `None` for a killing blow, always his weapon's first.
    Swing { at: f32, blow: Option<u32> },
    /// Striking down at a man on the ground with a move made for it (a
    /// finisher), `at` through it: its blow lands at `BLOW_AT`. `seed`
    /// picks which of his finishers, the same all through one. (A man
    /// without one swings, bent over him: see [`Soldier::stoop`].)
    Finish { at: f32, seed: u32 },
    /// Turning a blow aside with his weapon.
    Parry(f32),
    /// Catching a blow on his shield.
    Block(f32),
    /// Hit and reeling, which costs him his next swing.
    Stagger(f32),
    /// Knocked off his feet by a charge or a crushing blow, and getting up.
    Down(f32),
    /// A champion who has won his duel.
    Cheer,
    /// Playing his half of matched kill `pair` (an index into the table
    /// given to [`super::Puppets::set_kills`]), `at` of the way through.
    Kill { pair: u16, at: f32 },
    /// A champion playing the victim's half of matched kill `pair`, `at` of
    /// the way through, until he falls.
    Killed { pair: u16, at: f32 },
}

/// What a man's slot gives him: the small differences between men that
/// never change, hashed once when the regiment is first seen rather than
/// for every man every frame.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SlotConst {
    /// How far he stands off his place, before the block's scatter.
    pub(super) jitter: Vec2,
    /// His share of the pace and pull toward his place.
    pub(super) pace: f32,
    /// Where he is in the round of lunges, sways, wandering, looking about
    /// and shouting, so no two men move together.
    pub(super) lunge: f32,
    pub(super) sway: f32,
    pub(super) wander: f32,
    pub(super) drift: f32,
    pub(super) look_about: f32,
    pub(super) shout: f32,
    /// How far from his slot he closes on his man.
    pub(super) leash: f32,
    /// Whether he is one of those who shout while they wait.
    pub(super) shouts: bool,
    /// Keeps his animations out of step.
    pub(super) phase: f32,
    /// How late he looks at a comrade falling.
    pub(super) late: f32,
}

impl SlotConst {
    pub(super) fn of(h: RegimentHandle, k: usize) -> SlotConst {
        let hash = |salt| unit_hash(h, k, salt);
        let tau = core::f32::consts::TAU;
        SlotConst {
            jitter: jitter(h, k),
            pace: 0.9 + 0.2 * hash(1),
            lunge: hash(4),
            sway: hash(6) * tau,
            wander: hash(7) * tau,
            drift: 0.5 + hash(8),
            look_about: hash(9) * tau,
            shout: hash(15),
            leash: DUEL_LEASH + LEASH_BOLD * hash(13),
            shouts: hash(14) < 0.5,
            phase: hash(5),
            late: FALL_GLANCE_LATE * hash(16),
        }
    }
}

/// Where a soldier is drawn on what is under his feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    /// Where he stands, off the rail of a bridge.
    pub at: Vec2,
    /// How high over the ground there.
    pub lift: f32,
    /// It meets the ground without a step (a bridge's deck,
    /// a bank, a ditch): he is as high
    /// as it is at once. Onto the rest (a dam) he climbs.
    pub joined: bool,
}

impl Stand {
    /// On the ground at `at`.
    pub fn ground(at: Vec2) -> Stand {
        Stand {
            at,
            lift: 0.0,
            joined: false,
        }
    }
}

/// The index below `pool` that `roll` (0 to 1) picks among those `keep`
/// accepts, if any.
pub(super) fn nth_of(pool: usize, roll: f32, keep: impl Fn(usize) -> bool) -> Option<usize> {
    let n = (0..pool).filter(|&k| keep(k)).count();
    (0..pool)
        .filter(|&k| keep(k))
        .nth((roll * n as f32) as usize)
}

/// Local slot position, x to the right and y toward the rear, matching
/// `gc_sim::formation::slot_offset` (a partial rear rank is centred).
pub(super) fn slot_offset(
    k: u16,
    files: u16,
    models: u16,
    file_spacing: f32,
    rank_spacing: f32,
) -> Vec2 {
    let ranks = models.div_ceil(files).max(1);
    let rank = k / files;
    let file = k % files;
    let in_rank = if rank == ranks - 1 {
        models - (ranks - 1) * files
    } else {
        files
    };
    Vec2::new(
        (f32::from(file) - (f32::from(in_rank) - 1.0) / 2.0) * file_spacing,
        (f32::from(rank) - (f32::from(ranks) - 1.0) / 2.0) * rank_spacing,
    )
}

/// How far past the end of a winding bridge a block still bends with it in
/// full, in tiles; it is square twice as far out.
const BEND_REACH: f32 = 3.0;

/// How a block's ranks follow a winding bridge, so a deep column goes round
/// the bend with it rather than sticking out over the water.
pub(super) struct Bend {
    /// The bridge's middle line: where each leg of it starts, the way it
    /// runs and how far along the line that is.
    legs: Vec<(Vec2, Vec2, f32)>,
    /// How far along the line its middle is, and how far to its own right.
    at: f32,
    off: f32,
    /// 1 going the way the line runs, -1 the other way.
    way: f32,
    /// How far it follows: 0 (square, facing across the bridge) to 1.
    share: f32,
}

impl Bend {
    pub(super) fn of(line: &[Vec2], centre: Vec2, facing: Vec2) -> Option<Bend> {
        if line.len() < 2 {
            return None;
        }
        let mut legs = Vec::with_capacity(line.len() - 1);
        let mut best = (f32::INFINITY, 0.0, 0.0, Vec2::ZERO);
        let mut walked = 0.0;
        for (k, leg) in line.windows(2).enumerate() {
            let along = leg[1] - leg[0];
            let long = along.length().max(1e-3);
            let dir = along / long;
            legs.push((leg[0], dir, walked));
            // (Straight on past its ends.)
            let from = if k == 0 { f32::NEG_INFINITY } else { 0.0 };
            let to = if k + 2 == line.len() {
                f32::INFINITY
            } else {
                long
            };
            let t = (centre - leg[0]).dot(dir).clamp(from, to);
            let off = centre - (leg[0] + dir * t);
            if off.length_squared() < best.0 {
                let right = off.dot(Vec2::new(-dir.y, dir.x));
                best = (off.length_squared(), walked + t, right, dir);
            }
            walked += long;
        }
        let (_, at, right, dir) = best;
        let along = facing.dot(dir);
        let way = along.signum();
        // Out beyond its ends the block squares up again.
        let past = (-at).max(at - walked).max(0.0);
        let share =
            ((along.abs() - 0.7) / 0.2).clamp(0.0, 1.0) * (2.0 - past / BEND_REACH).clamp(0.0, 1.0);
        (share > 0.0).then_some(Bend {
            legs,
            at,
            off: right * way,
            way,
            share,
        })
    }

    /// The point `at` along the line (straight on past its ends) and the
    /// way it runs there.
    fn point(&self, at: f32) -> (Vec2, Vec2) {
        let k = self.legs.partition_point(|leg| leg.2 <= at).max(1) - 1;
        let (from, dir, walked) = self.legs[k];
        (from + dir * (at - walked), dir)
    }

    /// Where the man who would stand at `square` in a square block stands:
    /// `local` is his place in it (to its right, and back).
    pub(super) fn put(&self, square: Vec2, local: Vec2) -> Vec2 {
        let at = self.at - local.y * self.way;
        // Rounding the corners of the line off.
        let bent = [-0.5, 0.0, 0.5].map(|d| {
            let (p, dir) = self.point(at + d);
            p + Vec2::new(-dir.y, dir.x) * self.way * (local.x + self.off)
        });
        square.lerp((bent[0] + bent[1] + bent[2]) / 3.0, self.share)
    }
}
