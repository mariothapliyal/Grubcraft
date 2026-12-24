//! Every soldier a body (option C, docs/28-soldier-combat.md stage 7),
//! stages 1 to 4: men in a fight, or running from one, stand where their
//! bodies are pushed to, not only on their slots.
//!
//! A regiment is **asleep** while nothing can push its men: they stand on
//! their slots in its block, as they always have, and nothing is worked out
//! for them. It **wakes** while it fights in melee, charges, is run into
//! or routs, and stays awake [`STAY_AWAKE`] ticks after the last of those.
//!
//! **Routs.** A broken regiment on the run keeps no ranks: each man runs
//! for a spot of his own off his slot (see `scatter`), spread out, to one
//! side and some way behind, and is pushed by whoever he runs among. Blows
//! on a rout fall on the man nearest the striker, a straggler first, and
//! volleys on any regiment fall on the men standing under them (see
//! `Combat`'s `nearest_man` and `men_under`).
//! Awake, each man keeps an offset from his slot and how fast it is
//! changing, in the world's frame: the block still marches and turns as a
//! block, carrying him with it, and his offset eases back to nothing
//! ([`DAMP`], [`PULL`]) unless something pushes him off his slot again.
//! When the regiment sleeps the offsets are let go, so it stands exactly on
//! its slots once more.
//!
//! What pushes him: the men of the foe his regiment is locked with, and of
//! the friendly block in a fight his own overlaps most, whose bodies overlap
//! his, shared out by weight (a heavy man moves a light one more than the
//! other way round). His own regiment's men are kept apart by their slots.
//!
//! **Gaps.** When men fall or the line narrows, every man's slot moves; a
//! man who steps up into a dead man's slot sets off from where he stood
//! (`Body::from`), and so does everyone whose slot moved, so the gap stays
//! open until he has walked into it.
//!
//! **Wrapping.** The men of its first [`WRAP_RANKS`] ranks whose slots are
//! past an end of the side of the foe they face (by less than
//! [`WRAP_TILES`]) step round that end, the further past the further down
//! the side round it, unless the regiment is braced, holding, in a shield
//! wall or broken. Who
//! strikes whom in melee goes by where the men stand (see `Combat`'s
//! `man_pos`), and a man round the end strikes while he is within reach of
//! the foe's block.
//!
//! Everything is whole-number maths, worked through in slot order, and the
//! awake men's offsets are in the state hash, so lockstep play and replays
//! stay exact. The working lists are reserved when the world is made: past
//! [`MOST_PUSHED`] men a tick, the rest are not pushed that tick.

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::{Angle, Fx, FxVec2};

use crate::combat::{self, Block, Combat, Side};
use crate::formation;
use crate::regiments::{Regiments, Strike};
use crate::stances::Stances;
use crate::{Mass, UnitStats};

/// Ticks a regiment stays awake after the last thing that woke it (3 s).
pub const STAY_AWAKE: u8 = 60;
/// How much of a man's drift off his slot carries on each tick, sixteenths.
pub const DAMP: i32 = 12;
/// How hard he is pulled back to his slot each tick: his offset over this.
pub const PULL: i32 = 8;
/// The furthest a man is pushed off his slot, tiles.
pub const MOST_OFF: i32 = 3;
/// Ticks between a regiment's looks for friendly blocks it overlaps.
pub const LOOK_EVERY: u32 = 4;
/// The most men pushed in one tick (see the module docs).
pub const MOST_PUSHED: usize = 4096;
/// The ranks of a regiment whose men step round the end of a shorter
/// foe's line (see `Round`).
pub const WRAP_RANKS: i32 = 2;
/// How far past the end of a foe's side a man's slot may be for him to
/// step round it, tiles.
pub const WRAP_TILES: i32 = 3;
/// A man's body, across: this many tenths of the closer of his file and
/// rank spacing.
pub const BODY_TENTHS: i32 = 8;
/// Ticks a charge's men may run on into the foe's after hitting home, at
/// most (2 s)...
pub const RUN_IN_TICKS: u8 = 40;
/// ...slowing each tick by this much of a tile a tick, times the weight
/// of the ranks they run into over their own (see `combat::hold_weight`,
/// `combat::run_weight`): 10 tiles a second each second against their own
/// weight, so heavy horse at the gallop runs on four times as long into a
/// flank as into four close ranks of its own weight.
pub const RUN_STOP: Fx = Fx::from_ratio(1, 40);
/// While a charge's men run on and outweigh the ranks they run into, the
/// regiment hit is driven back for this many ticks more (see
/// `Regiments::ploughed`).
pub const SHOVE_TICKS: u8 = 2;
/// A routing regiment's men scatter as they run (see `scatter`): they
/// stand this much further apart than their slots, as a share of how far
/// each slot is from the middle...
pub const ROUT_SPREAD: Fx = Fx::from_ratio(4, 5);
/// ...each up to this far off that, in tiles, either way...
pub const ROUT_JITTER: Fx = Fx::from_ratio(9, 20);
/// ...and up to this far behind it, in tiles: the slower men straggle.
pub const ROUT_LAG: Fx = Fx::ONE;

/// One man's body: how far off his slot he stands, in 256ths of a tile,
/// and how fast that is changing, in 4096ths of a tile a tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Body {
    pub dx: i16,
    pub dy: i16,
    pub vx: i16,
    pub vy: i16,
    /// The slot he stood in when his regiment's men were last laid out,
    /// plus one, if he has stepped up into another since (0: he hasn't).
    /// The next tick sets him off from there, so he walks into the gap.
    pub from: u8,
}

impl Body {
    /// How far off his slot he stands.
    pub fn offset(self) -> FxVec2 {
        FxVec2::new(
            Fx::from_raw(i32::from(self.dx) << 8),
            Fx::from_raw(i32::from(self.dy) << 8),
        )
    }

    fn velocity(self) -> FxVec2 {
        FxVec2::new(
            Fx::from_raw(i32::from(self.vx) << 4),
            Fx::from_raw(i32::from(self.vy) << 4),
        )
    }

    fn set(&mut self, offset: FxVec2, velocity: FxVec2) {
        let most = Fx::from_int(MOST_OFF);
        let pack = |v: Fx, shift: u32| (v.clamp(-most, most).raw() / (1 << shift)) as i16;
        self.dx = pack(offset.x, 8);
        self.dy = pack(offset.y, 8);
        let fastest = Fx::from_int(4);
        self.vx = (velocity.x.clamp(-fastest, fastest).raw() / 16) as i16;
        self.vy = (velocity.y.clamp(-fastest, fastest).raw() / 16) as i16;
    }
}

/// Weight of a man of `mass` standing or fighting, for sharing out a push,
/// in hundredths of a heft (as a charge's weight, see
/// `combat::run_weight`).
fn weight(mass: Mass) -> u16 {
    (mass.heft() * 100) as u16
}

/// One man who may be pushed this tick, by his place in the tick's order.
#[derive(Clone, Copy, Default)]
struct Man {
    regiment: u16,
    slot: u8,
    /// His weight (see [`weight`]), as heavy as he comes on in a charge's
    /// run-in, or as the ranks behind him hold against one.
    weight: u16,
    radius: i32,
}

/// The tick's working lists, reserved when the world is made. Not part of
/// the world's state: they are filled afresh every tick.
#[derive(Clone)]
pub struct Scratch {
    /// The men who may be pushed, in the tick's order, and where they stand.
    men: Vec<Man>,
    at: Vec<FxVec2>,
    /// The 1-tile cell each man of `men` stands in.
    cell: Vec<(i32, i32)>,
    /// Where each bucket of cells starts in `order`, and its count while
    /// they are counted (see [`bucket`]).
    starts: Vec<u16>,
    next: Vec<u16>,
    /// The men by bucket, in the tick's order within each, and where they
    /// stand, pushed as the pairs are worked through.
    order: Vec<u16>,
    pos: Vec<FxVec2>,
}

impl Scratch {
    pub fn new() -> Scratch {
        Scratch {
            men: Vec::with_capacity(MOST_PUSHED),
            at: Vec::with_capacity(MOST_PUSHED),
            cell: Vec::with_capacity(MOST_PUSHED),
            starts: vec![0; BUCKETS + 1],
            next: Vec::with_capacity(BUCKETS),
            order: Vec::with_capacity(MOST_PUSHED),
            pos: Vec::with_capacity(MOST_PUSHED),
        }
    }

    /// Clear the working lists for a fresh scratch run, keeping their room.
    pub(crate) fn reset(&mut self) {
        self.men.clear();
        self.at.clear();
        self.cell.clear();
        self.starts.fill(0);
        self.next.clear();
        self.order.clear();
        self.pos.clear();
    }
}

impl Default for Scratch {
    fn default() -> Scratch {
        Scratch::new()
    }
}

/// Buckets the men are counted into by the cell they stand in.
const BUCKETS: usize = 4096;

/// The bucket of cell `(x, y)`: cells far apart may share one, so a man
/// looked for in a cell is checked to be in it.
fn bucket((x, y): (i32, i32)) -> usize {
    ((x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77)) as usize >> 20
        & (BUCKETS - 1)
}

/// Wake, lay out, ease and push every regiment's men for this tick (see the
/// module docs). Runs after the regiments have marched and before melee.
pub(crate) fn step(
    regs: &mut Regiments,
    units: &[UnitStats],
    combat: &Combat,
    stances: &Stances,
    tick: u32,
    scratch: &mut Scratch,
) {
    scratch.men.clear();
    scratch.at.clear();
    scratch.cell.clear();
    // A rout's men meet the men of whoever has caught up with it: its
    // `near_friend` this tick (see the loop below).
    for i in 0..regs.capacity() {
        if let Some(j) = regs.alive[i]
            .then(|| regs.foe(i))
            .flatten()
            .filter(|&j| regs.morale_state[j].broken())
        {
            regs.near_friend[j] = Some(regs.handle(i));
        }
    }
    for i in 0..regs.capacity() {
        if !regs.alive[i] {
            continue;
        }
        let models = regs.models[i];
        // A charge running into it (see `run_in`).
        let charger = running_into(regs, i);
        // In a fight: only there does where a man stands decide anything.
        let fighting = models > 1
            && (regs.engaged[i].is_some()
                || regs.charge[i] > 0
                || regs.run_in[i] > 0
                || charger.is_some());
        // Running for their lives, they scatter as they go.
        let routing = models > 1 && regs.morale_state[i].broken() && regs.target[i].is_some();
        // Chased, its men meet their pursuer's (set above, for this tick
        // only).
        let chaser = regs.morale_state[i]
            .broken()
            .then(|| regs.near_friend[i].take())
            .flatten();
        if !fighting {
            regs.near_friend[i] = None;
        } else if (tick + i as u32).is_multiple_of(LOOK_EVERY) {
            regs.near_friend[i] = combat
                .friend_overlapped(regs, stances, i)
                .map(|j| regs.handle(j));
        }
        // A one-man block (a hero) stands where his block does.
        if fighting || routing {
            regs.awake[i] = STAY_AWAKE;
        } else if regs.awake[i] > 0 {
            regs.awake[i] -= 1;
            if regs.awake[i] == 0 {
                regs.men_of_mut(i).fill(Body::default());
            }
        }
        let files = regs.files[i].clamp(1, models.max(1));
        let laid = (regs.laid_models[i], regs.laid_files[i]);
        regs.laid_models[i] = models;
        regs.laid_files[i] = files;
        if regs.awake[i] == 0 {
            continue;
        }
        let stats = &units[regs.unit[i] as usize];
        let (fs, rs) = stats.spacing(regs.formation[i]);
        let rot = regs.facing[i].wrapping_add(Angle::QUARTER);
        let (c, s) = (rot.cos(), rot.sin());
        let turn = |v: FxVec2| FxVec2::new(v.x * c - v.y * s, v.x * s + v.y * c);
        let centre = regs.position[i];
        // Men lost, or the line squeezed or widened: each man sets off from
        // where he stood, so the man behind walks into a gap.
        let changed = laid != (models, files) && laid.0 > 0;
        for k in 0..models {
            let body = regs.men_of(i)[usize::from(k)];
            if !changed && body.from == 0 {
                continue;
            }
            let was = if body.from > 0 {
                u16::from(body.from - 1)
            } else {
                k
            };
            let then = formation::slot_offset(was, laid.1.max(1), laid.0.max(1), fs, rs);
            let now = formation::slot_offset(k, files, models, fs, rs);
            let body = &mut regs.men_of_mut(i)[usize::from(k)];
            body.from = 0;
            let (offset, v) = (body.offset() + turn(then - now), body.velocity());
            body.set(offset, v);
        }
        let radius = (fs.min(rs) * BODY_TENTHS / 20).raw();
        let foe = regs.engaged[i].and_then(|h| regs.resolve(h));
        // Its charge hitting home: its men run on into the foe's at the
        // speed they came, until the bodies they meet stop them.
        let running = regs.run_in[i] > 0 && foe.is_some();
        if running && regs.run_in[i] == RUN_IN_TICKS {
            let j = foe.unwrap_or(i);
            let way = (regs.position[j] - centre).normalized();
            let speed = Fx::from_ratio(
                i32::from(regs.run_speed[i]),
                100 * crate::TICKS_PER_SECOND as i32,
            );
            for body in &mut regs.men_of_mut(i)[..usize::from(models)] {
                let off = body.offset();
                body.set(off, way * speed);
            }
        }
        regs.run_in[i] = if running { regs.run_in[i] - 1 } else { 0 };
        // The men of its first ranks past an end of the foe's side it faces
        // step round it (see `wrap`).
        let foe_block = foe.map(|j| Block::of(regs, units, j));
        let round = foe_block.map(|b| Round::of(&b, centre));
        // Locked shields keep their wall: its men don't leave it.
        let wrapping = round.is_some()
            && !regs.braced[i]
            && !regs.hold[i]
            && regs.formation[i] != crate::Formation::ShieldWall
            && !regs.morale_state[i].broken();
        // Each man eases back toward his slot, or his place round the end,
        // at a walk or a run but never faster than his unit marches.
        let fastest = stats.speed / crate::TICKS_PER_SECOND as i32;
        let mut run = Run::of(regs, units, i, foe, running);
        let (mut rank, mut file) = (0i32, 0i32);
        let ranks = i32::from(formation::ranks(files, models));
        let back = FxVec2::ZERO - regs.facing[i].to_vec();
        let men = &mut regs.men_of_mut(i)[..usize::from(models)];
        for (k, body) in men.iter_mut().enumerate() {
            let at_slot = || {
                let local = local(rank, file, ranks, files, models, fs, rs);
                centre + turn(local)
            };
            let goal = if routing {
                let local = turn(local(rank, file, ranks, files, models, fs, rs));
                scatter(i, k as u16, local, back)
            } else if wrapping && rank < WRAP_RANKS {
                round
                    .and_then(|r| r.wrap(at_slot(), radius))
                    .unwrap_or(FxVec2::ZERO)
            } else {
                FxVec2::ZERO
            };
            file += 1;
            if file == i32::from(files) {
                file = 0;
                rank += 1;
            }
            if *body == Body::default() && goal == FxVec2::ZERO {
                continue;
            }
            let off = body.offset();
            if running {
                // Running on, slowed by the weight he runs into.
                let speed = (body.velocity().dot(run.way) - run.stop).max(Fx::ZERO);
                if speed > Fx::ZERO {
                    run.on = true;
                }
                let v = run.way * speed;
                body.set(off + v, v);
                continue;
            }
            let pull = goal - off;
            let v = body.velocity() * Fx::from_ratio(DAMP, 16)
                + FxVec2::new(pull.x / PULL, pull.y / PULL);
            // No faster than he can run.
            let v = FxVec2::new(v.x.clamp(-fastest, fastest), v.y.clamp(-fastest, fastest));
            body.set(off + v, v);
        }
        // Still running on, and heavier than the ranks run into: they are
        // driven back. Once all its men are stopped, the run-in is over.
        if let (true, Some(j)) = (running, foe) {
            if run.on && run.heavier {
                if regs.ploughed[j] == 0 {
                    // Its ranks are thrown (on a flank or rear the blows
                    // land hard enough already), and the chargers strike
                    // the men they knock aside at once.
                    if run.front {
                        regs.disorder(j);
                    }
                    if regs.strike[i] == Strike::Turn {
                        regs.strike[i] = Strike::Early;
                    }
                }
                regs.ploughed[j] = SHOVE_TICKS;
                regs.ploughed_by[j] = Some(regs.handle(i));
            } else if !run.on {
                regs.run_in[i] = 0;
            }
        }
        // Only men standing in the friend's block, the foe's or a charger's
        // running into it (or within a body of any) can be pushed by their
        // men.
        let friend = (regs.near_friend[i].or(chaser)).and_then(|h| regs.resolve(h));
        let near: [Option<Block>; 3] = [
            foe_block,
            friend.map(|j| Block::of(regs, units, j)),
            charger
                .filter(|&k| Some(k) != foe)
                .map(|k| Block::of(regs, units, k)),
        ];
        if near.iter().all(Option::is_none) {
            continue;
        }
        let margin = Fx::from_raw(radius) * 2 + Fx::HALF;
        // As heavy as they come on, running in; as heavy as the ranks
        // behind them hold, run into; else as heavy as they are.
        let heft = if running {
            regs.run_weight[i]
        } else if let Some(k) = charger {
            let front = Block::of(regs, units, i).side_facing(regs.position[k]) == Side::Front;
            combat::hold_weight(regs, units, i, front)
        } else {
            weight(stats.mass)
        };
        let (mut rank, mut file) = (0i32, 0i32);
        let men = &regs.men_of(i)[..usize::from(models)];
        for (k, man) in men.iter().enumerate() {
            if scratch.men.len() == MOST_PUSHED {
                break;
            }
            let slot = centre + turn(local(rank, file, ranks, files, models, fs, rs));
            file += 1;
            if file == i32::from(files) {
                file = 0;
                rank += 1;
            }
            let pos = slot + man.offset();
            let inside = |b: &Block| {
                let d = pos - b.centre;
                d.dot(b.forward).abs() <= b.half_depth + margin
                    && d.dot(b.right).abs() <= b.half_width + margin
            };
            if !near.iter().flatten().any(inside) {
                continue;
            }
            scratch.cell.push((pos.x.floor_int(), pos.y.floor_int()));
            scratch.at.push(pos);
            scratch.men.push(Man {
                regiment: i as u16,
                slot: k as u8,
                weight: heft,
                radius,
            });
        }
    }
    push_apart(scratch);
    for (n, &m) in scratch.order.iter().enumerate() {
        let m = usize::from(m);
        let (to, from) = (scratch.pos[n], scratch.at[m]);
        if to == from {
            continue;
        }
        let man = scratch.men[m];
        let body = &mut regs.men_of_mut(usize::from(man.regiment))[usize::from(man.slot)];
        let (offset, v) = (body.offset() + (to - from), body.velocity());
        body.set(offset, v);
    }
}

/// Where man `k` of routing regiment `i`, whose slot stands `local` off
/// its middle (in the world's frame), runs to off his slot: spread out
/// ([`ROUT_SPREAD`]), a little to one side ([`ROUT_JITTER`]) and some way
/// behind (`back`, [`ROUT_LAG`]), the same for him every tick.
fn scatter(i: usize, k: u16, local: FxVec2, back: FxVec2) -> FxVec2 {
    let roll = |salt: u32| {
        let mut h = (i as u32).wrapping_mul(0x9e37_79b1)
            ^ u32::from(k).wrapping_mul(0x85eb_ca77)
            ^ salt.wrapping_mul(0xc2b2_ae35);
        h ^= h >> 15;
        h = h.wrapping_mul(0x2c1b_3c6d);
        h ^= h >> 12;
        // From -1 up to (not quite) 1.
        Fx::from_raw((h >> 15) as i32 - 65_536)
    };
    let lag = ROUT_LAG * (roll(3) + Fx::ONE) / 2;
    local * ROUT_SPREAD + FxVec2::new(roll(1), roll(2)) * ROUT_JITTER + back * lag
}

/// The charger running into regiment `i` (see `Regiments::run_in`): the one
/// that hit home on it last, while its men run on and it fights `i`.
fn running_into(regs: &Regiments, i: usize) -> Option<usize> {
    let k = regs.ploughed_by[i].and_then(|h| regs.resolve(h))?;
    (regs.run_in[k] > 0 && regs.foe(k) == Some(i)).then_some(k)
}

/// A charge's run-in, for one tick of the charger's men (see
/// [`RUN_STOP`]).
struct Run {
    /// Which way they run, and how much slower each tick.
    way: FxVec2,
    stop: Fx,
    /// Heavier than the ranks they run into, which they hit on the front.
    heavier: bool,
    front: bool,
    /// Whether any of them is still running on, this tick.
    on: bool,
}

impl Run {
    fn of(
        regs: &Regiments,
        units: &[UnitStats],
        i: usize,
        foe: Option<usize>,
        running: bool,
    ) -> Run {
        let Some(j) = foe.filter(|_| running) else {
            return Run {
                way: FxVec2::ZERO,
                stop: Fx::ZERO,
                heavier: false,
                front: false,
                on: false,
            };
        };
        let front = Block::of(regs, units, j).side_facing(regs.position[i]) == Side::Front;
        let (mine, theirs) = (
            i32::from(regs.run_weight[i]),
            i32::from(combat::hold_weight(regs, units, j, front)),
        );
        Run {
            way: (regs.position[j] - regs.position[i]).normalized(),
            stop: Fx::from_raw(
                (i64::from(RUN_STOP.raw()) * i64::from(theirs) / i64::from(mine.max(1))) as i32,
            ),
            heavier: mine > theirs,
            front,
            on: false,
        }
    }
}

/// Where the slot in `rank` and `file` stands in its block, as
/// `formation::slot_offset` has it.
fn local(rank: i32, file: i32, ranks: i32, files: u16, models: u16, fs: Fx, rs: Fx) -> FxVec2 {
    let in_rank = if rank == ranks - 1 {
        i32::from(models) - (ranks - 1) * i32::from(files)
    } else {
        i32::from(files)
    };
    FxVec2::new(
        Fx::from_raw((fs * (2 * file - (in_rank - 1))).raw() / 2),
        Fx::from_raw((rs * (2 * rank - (ranks - 1))).raw() / 2),
    )
}

/// The side of a foe's block a regiment faces, for its men to wrap round
/// its ends: a longer line's men past an end step round it, the further
/// past, the further down the foe's flank (or round to its front or rear,
/// for one met on the flank).
#[derive(Clone, Copy)]
struct Round {
    centre: FxVec2,
    /// Along the side faced, and how far its ends are from the middle.
    along: FxVec2,
    extent: Fx,
    /// Out of the side faced, towards the regiment, and how deep the block
    /// is that way from its middle.
    out: FxVec2,
    depth: Fx,
}

impl Round {
    fn of(foe: &Block, at: FxVec2) -> Round {
        let d = at - foe.centre;
        let (x, y) = (d.dot(foe.right), d.dot(foe.forward));
        // On its flank when further out across than along, for its shape.
        let flank = i64::from(x.abs().raw()) * i64::from(foe.half_depth.raw())
            > i64::from(y.abs().raw()) * i64::from(foe.half_width.raw());
        let sign = |v: Fx, w: FxVec2| if v < Fx::ZERO { FxVec2::ZERO - w } else { w };
        if flank {
            Round {
                centre: foe.centre,
                along: foe.forward,
                extent: foe.half_depth,
                out: sign(x, foe.right),
                depth: foe.half_width,
            }
        } else {
            Round {
                centre: foe.centre,
                along: foe.right,
                extent: foe.half_width,
                out: sign(y, foe.forward),
                depth: foe.half_depth,
            }
        }
    }

    /// Where a man of the side facing it, whose slot stands at `slot`, steps
    /// to round an end, off his slot; `None` unless his slot is past an end
    /// by less than [`WRAP_TILES`].
    fn wrap(&self, slot: FxVec2, radius: i32) -> Option<FxVec2> {
        let d = slot - self.centre;
        let (u, n) = (d.dot(self.along), d.dot(self.out));
        let body = Fx::from_raw(radius);
        let past = u.abs() - self.extent - body;
        if past <= Fx::ZERO || past >= Fx::from_int(WRAP_TILES) || n <= Fx::ZERO {
            return None;
        }
        // Beside the end, as far down the side round it as he was past.
        let across = self.extent + body;
        let down = (self.depth - past).max(Fx::ZERO - self.depth);
        let u_goal = if u < Fx::ZERO {
            Fx::ZERO - across
        } else {
            across
        };
        let goal = self.centre + self.along * u_goal + self.out * down;
        Some(goal - slot)
    }
}

/// Each pair of friendly men of different regiments whose bodies overlap is
/// pushed apart, once, in a fixed order: a man meets the men after him in
/// his own cell, and those in the cell to his right and the three below.
fn push_apart(scratch: &mut Scratch) {
    if scratch.men.is_empty() {
        scratch.order.clear();
        scratch.pos.clear();
        return;
    }
    // Count the men into buckets by cell, in the tick's order (a counting
    // sort: stable, so the order within a bucket is fixed).
    let Scratch {
        men,
        at,
        cell,
        starts,
        next,
        order,
        pos,
    } = scratch;
    starts.fill(0);
    for &c in cell.iter() {
        starts[bucket(c) + 1] += 1;
    }
    for b in 0..BUCKETS {
        starts[b + 1] += starts[b];
    }
    order.clear();
    order.resize(men.len(), 0);
    pos.clear();
    pos.resize(men.len(), FxVec2::ZERO);
    next.clear();
    next.extend_from_slice(&starts[..BUCKETS]);
    for (m, &c) in cell.iter().enumerate() {
        let b = &mut next[bucket(c)];
        order[usize::from(*b)] = m as u16;
        pos[usize::from(*b)] = at[m];
        *b += 1;
    }
    for a in 0..order.len() {
        let ma = men[usize::from(order[a])];
        let (cx, cy) = cell[usize::from(order[a])];
        for (x, y) in [
            (cx, cy),
            (cx + 1, cy),
            (cx - 1, cy + 1),
            (cx, cy + 1),
            (cx + 1, cy + 1),
        ] {
            let bk = bucket((x, y));
            let from = if (x, y) == (cx, cy) {
                a + 1
            } else {
                usize::from(starts[bk])
            };
            for b in from..usize::from(starts[bk + 1]) {
                let mb_at = usize::from(order[b]);
                if cell[mb_at] != (x, y) {
                    continue;
                }
                let mb = men[mb_at];
                if ma.regiment == mb.regiment {
                    continue;
                }
                let touch = i64::from(ma.radius + mb.radius);
                let t2 = (touch * touch) as u64;
                let mut d = pos[b] - pos[a];
                if d == FxVec2::ZERO {
                    // Two men on one spot part east and west.
                    d = FxVec2::new(Fx::from_raw((touch / 4) as i32), Fx::ZERO);
                }
                let sq = d.length_sq_raw();
                if sq >= t2 {
                    continue;
                }
                // (t² - d²) / (t² + d²) is close to the overlap over the
                // distance while the overlap is small: no square root.
                let k = Fx::from_raw((((t2 - sq) << 16) / (t2 + sq)) as i32);
                let push = d * k;
                let (wa, wb) = (i32::from(ma.weight), i32::from(mb.weight));
                let share = Fx::from_ratio(wb, wa + wb);
                pos[a] = pos[a] - push * share;
                pos[b] += push * (Fx::ONE - share);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAX_MODELS;
    use crate::scenario::DRILL_UNITS;
    use crate::test_util::{spawn, world};

    fn slot(w: &crate::World, h: crate::RegimentHandle, k: u16) -> FxVec2 {
        let r = &w.regiments;
        let i = h.index as usize;
        let (fs, rs) = DRILL_UNITS[r.unit[i] as usize].spacing(r.formation[i]);
        let local = formation::slot_offset(k, r.files[i], r.models[i], fs, rs);
        formation::local_to_world(r.position[i], r.facing[i], local)
    }

    fn men(w: &crate::World, h: crate::RegimentHandle) -> Vec<Body> {
        let i = h.index as usize;
        w.regiments.men_of(i)[..usize::from(w.regiments.models[i])].to_vec()
    }

    #[test]
    fn friends_marching_through_each_other_stay_asleep() {
        let mut w = world(&DRILL_UNITS);
        let a = spawn(&mut w, 0, 0, 40, 40);
        let b = spawn(&mut w, 0, 0, 40, 40);
        for _ in 0..LOOK_EVERY + 2 {
            w.tick(&[]);
        }
        for h in [a, b] {
            assert_eq!(w.regiments.awake[h.index as usize], 0);
        }
    }

    #[test]
    fn a_regiment_on_its_own_sleeps_on_its_slots() {
        let mut w = world(&DRILL_UNITS);
        let h = spawn(&mut w, 0, 0, 40, 40);
        for _ in 0..40 {
            w.tick(&[]);
        }
        assert_eq!(w.regiments.awake[h.index as usize], 0);
        assert!(men(&w, h).iter().all(|&b| b == Body::default()));
    }

    #[test]
    fn friends_fighting_in_each_other_push_their_men_apart() {
        let mut w = world(&DRILL_UNITS);
        let a = spawn(&mut w, 0, 0, 40, 40);
        let b = spawn(&mut w, 0, 0, 40, 40);
        for _ in 0..LOOK_EVERY + 2 {
            // Both have just charged home, so both are in a fight.
            for h in [a, b] {
                w.regiments.charge[h.index as usize] = 5;
            }
            w.tick(&[]);
        }
        for h in [a, b] {
            assert!(
                w.regiments.awake[h.index as usize] > 0,
                "a block in a fight wakes"
            );
        }
        let moved = |h| men(&w, h).iter().filter(|&&m| m != Body::default()).count();
        assert!(
            moved(a) > 0 && moved(b) > 0,
            "men of both are pushed off their slots"
        );
        // Each push is shared out: no man is thrown further than he may be.
        for h in [a, b] {
            for m in men(&w, h) {
                assert!(m.offset().length() <= Fx::from_int(MOST_OFF) * 3 / 2);
            }
        }
    }

    /// A wide line of 24 meets a narrow block of 24 four files wide, head
    /// on: the wide line's men past the narrow block's ends step round it,
    /// and the two sides' men push each other off their slots.
    #[test]
    fn a_longer_line_wraps_round_a_shorter_one() {
        use crate::Command;
        use crate::combat::Block;
        use crate::test_util::order;
        let mut w = world(&DRILL_UNITS);
        let wide = spawn(&mut w, 0, 0, 40, 36);
        let narrow = spawn(&mut w, 1, 0, 40, 44);
        let (a, b) = (wide.index as usize, narrow.index as usize);
        w.regiments.set_frontage(a, 12);
        w.regiments.set_frontage(b, 4);
        w.regiments.facing[b] = w.regiments.facing[b].wrapping_add(gc_fixed::Angle::HALF);
        for (p, regiment, target) in [(0, wide, narrow), (1, narrow, wide)] {
            assert!(order(&mut w, p, Command::Attack { regiment, target }));
        }
        let (mut stepped_round, mut pushed) = (false, false);
        for _ in 0..400 {
            w.tick(&[]);
            if w.regiments.engaged[a].is_none() {
                continue;
            }
            let theirs = Block::of(&w.regiments, &DRILL_UNITS, b);
            let mine = Block::of(&w.regiments, &DRILL_UNITS, a);
            let r = &w.regiments;
            for k in 0..r.files[a].min(r.models[a]) {
                let at = slot(&w, wide, k);
                let past = (at - theirs.centre).dot(theirs.right).abs() > theirs.half_width;
                let forward = r.men_of(a)[usize::from(k)].offset().dot(mine.forward);
                stepped_round |= past && forward > Fx::HALF;
            }
            pushed |= r
                .men_of(b)
                .iter()
                .take(usize::from(r.models[b]))
                .any(|m| *m != Body::default());
            if stepped_round && pushed {
                break;
            }
        }
        assert!(stepped_round, "no man past the end stepped round it");
        assert!(pushed, "the narrow block's men were never pushed");
    }

    #[test]
    fn a_regiment_that_falls_asleep_stands_back_on_its_slots() {
        let mut w = world(&DRILL_UNITS);
        let h = spawn(&mut w, 0, 0, 40, 40);
        let i = h.index as usize;
        w.regiments.awake[i] = 2;
        w.regiments.men_of_mut(i)[0] = Body {
            dx: 200,
            dy: -100,
            vx: 30,
            vy: 0,
            from: 0,
        };
        w.tick(&[]);
        assert_ne!(men(&w, h)[0], Body::default(), "still awake, he eases back");
        w.tick(&[]);
        assert_eq!(w.regiments.awake[i], 0);
        assert!(men(&w, h).iter().all(|&b| b == Body::default()));
    }

    #[test]
    fn the_man_who_steps_up_into_a_gap_walks_into_it() {
        let mut w = world(&DRILL_UNITS);
        let h = spawn(&mut w, 0, 0, 40, 40);
        let i = h.index as usize;
        let last = usize::from(w.regiments.models[i]) - 1;
        w.tick(&[]);
        w.regiments.awake[i] = STAY_AWAKE;
        let stood = slot(&w, h, last as u16) + w.regiments.men_of(i)[last].offset();
        // The man hit stands between one and two and a half tiles from him.
        let k = (0..last as u16)
            .find(|&k| {
                let d = (slot(&w, h, k) - stood).length();
                d > Fx::ONE && d < Fx::from_ratio(5, 2)
            })
            .expect("a man a little way off");
        let hp = w.regiments.hp[i * MAX_MODELS as usize + usize::from(k)];
        assert_eq!(w.regiments.wound(i, k, hp), 1);
        let ku = usize::from(k);
        assert_eq!(w.regiments.men_of(i)[ku].from as usize, last + 1);
        assert_eq!(w.regiments.men_of(i)[last], Body::default());
        // Set off from where he stood, he is still about there after a
        // tick, a way from the gap's slot.
        w.tick(&[]);
        let now = slot(&w, h, k) + w.regiments.men_of(i)[ku].offset();
        assert!((now - stood).length() < Fx::HALF, "{now:?} vs {stood:?}");
        assert!((now - slot(&w, h, k)).length() > Fx::HALF);
        assert_eq!(w.regiments.men_of(i)[ku].from, 0);
    }

    #[test]
    fn bodies_are_hashed_while_awake_only() {
        let mut w = world(&DRILL_UNITS);
        let h = spawn(&mut w, 0, 0, 40, 40);
        let i = h.index as usize;
        let before = w.state_hash();
        w.regiments.men_of_mut(i)[0].dx = 5;
        assert_eq!(
            w.state_hash(),
            before,
            "a sleeping regiment's bodies are let go"
        );
        w.regiments.awake[i] = 1;
        let awake = w.state_hash();
        w.regiments.men_of_mut(i)[0].dx = 6;
        assert_ne!(w.state_hash(), awake);
    }

    /// A regiment that breaks scatters as it runs: its men spread off
    /// their slots, some straggling behind; rallied, they form up again.
    #[test]
    fn a_rout_scatters_and_its_stragglers_trail() {
        use crate::MoraleState;
        let mut w = world(&DRILL_UNITS);
        let h = spawn(&mut w, 0, 0, 40, 40);
        let i = h.index as usize;
        w.regiments.morale_state[i] = MoraleState::Routing;
        w.regiments.target[i] = Some(FxVec2::from_ints(40, 80));
        for _ in 0..40 {
            w.tick(&[]);
        }
        assert!(w.regiments.awake[i] > 0, "a rout wakes");
        let back = FxVec2::ZERO - w.regiments.facing[i].to_vec();
        let men = men(&w, h);
        let off = men
            .iter()
            .filter(|b| b.offset().length() > Fx::HALF)
            .count();
        assert!(off * 2 > men.len(), "only {off} of {} scattered", men.len());
        assert!(
            men.iter().any(|b| b.offset().dot(back) > Fx::HALF),
            "nobody straggles"
        );
    }
}
