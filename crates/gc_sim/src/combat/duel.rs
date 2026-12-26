//! The soldiers' own duels: who faces whom along two lines, and the rear
//! ranks stepping up.

use gc_fixed::{Fx, Pcg32};

use crate::combat::block::{Block, Side};
use crate::combat::melee::{carry, roll, struck_on};
use crate::combat::round::{
    Edge, Line, Round, last_file_nearer, man_pos, nearest_man, open_side, slot_pos,
};
use crate::combat::{Blow, CROWDED_TURNS, Outcome, REACH};
use crate::nav::Nav;
use crate::regiments::{RegimentHandle, Regiments};
use crate::room::Room;
use crate::{Formation, UnitStats, formation, veterancy};

/// One regiment's melee turn against its foe, as [`duel`] plays it.
pub(super) struct Fight {
    /// The striking regiment and its foe.
    pub(super) i: usize,
    pub(super) j: usize,
    /// The foe's side that faces the striker.
    pub(super) side: Side,
    /// The chance each blow lands, in percent.
    pub(super) hit: u32,
    /// What one blow that lands does, in 1/256 hit points, before its roll.
    pub(super) landed: u64,
}

/// The soldiers of a regiment who strike on its turn (see [`strikers`]):
/// their slots, and each one's share of a whole blow, in percent.
pub(super) struct Strikers {
    slots: [(u16, u8); 2 * formation::MAX_MODELS as usize],
    pub(super) count: usize,
    /// Those striking whole blows (not a spear's second rank).
    pub(super) whole: u16,
    /// For a flank of the foe: whether it is the one by its last file.
    theirs_last_file: bool,
}

impl Strikers {
    fn push(&mut self, slot: u16, share: u8) {
        self.slots[self.count] = (slot, share);
        self.count += 1;
        self.whole += u16::from(share == 100);
    }

    pub(super) fn fighters_percent(&self) -> u64 {
        self.slots[..self.count]
            .iter()
            .map(|&(_, share)| u64::from(share))
            .sum()
    }
}

/// Who of regiment `i` strikes its foe `j` (whose block is `them`) on this
/// turn: only soldiers who touch it (frontage, docs/29-restart-plan.md).
/// Its men along `my_side` whose spot is across from `side` of the foe's
/// block, or within [`REACH`] of its ends, strike (and for spears and pikes on the front, the man behind each
/// at [`crate::SECOND_RANK_PERCENT`]); from the rear, no more than half its
/// front, as men have to turn round. Every striker takes his own width of
/// the foe's side, until the side is full: other regiments striking the
/// same side since the foe's last turn have taken their share already. At
/// a ladder head only `head` strike, head on ([`crate::manning::LADDER_FRONT`],
/// or over a siege tower [`crate::siege_kit::TOWER_FRONT`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn strikers(
    regs: &mut Regiments,
    units: &[UnitStats],
    nav: &Nav,
    i: usize,
    j: usize,
    them: &Block,
    my_side: Side,
    side: Side,
    head: Option<u16>,
) -> Strikers {
    let models = regs.models[i];
    let attacker = &units[regs.unit[i] as usize];
    // A wedge's charge drives the riders behind the point home too, a file
    // each behind every man at the point (docs/05, "Wedge"); the second
    // rank then strikes in full, not at a spear's half.
    let driving =
        my_side == Side::Front && regs.formation[i] == Formation::Wedge && regs.charge[i] > 0;
    let second_rank = my_side == Side::Front && attacker.reach && !driving;
    let theirs_last_file = last_file_nearer(regs, units, j, regs.position[i]);
    let mut out = Strikers {
        slots: [(0, 0); 2 * formation::MAX_MODELS as usize],
        count: 0,
        whole: 0,
        theirs_last_file,
    };
    let mine = Edge::of(
        regs,
        i,
        my_side,
        last_file_nearer(regs, units, i, regs.position[j]),
    );
    let front = mine.files.min(models);
    if let Some(head) = head {
        for k in 0..front.min(head) {
            out.push(k, 100);
        }
        return out;
    }
    // The side, and the corners at its ends: a man just past an end still
    // reaches the end man of it, unless a wall stands between.
    let (axis, extent) = match side {
        Side::Flank => (them.forward, them.half_depth),
        _ => (them.right, them.half_width),
    };
    let room = usize::from(Round::side_of(them, regs.position[i]));
    let (fs, rs) = attacker.spacing(regs.formation[i]);
    let width = if my_side == Side::Flank { rs } else { fs };
    let full = (extent + REACH) * 2;
    let most = if my_side == Side::Rear {
        front.div_ceil(2)
    } else {
        u16::MAX
    };
    let mut taken = Fx::from_raw(i32::from(regs.room_taken[j][room]) << 14);
    let mut strikers = 0;
    // Room for men round the ends: the depth of the sides there.
    let round_extent = match side {
        Side::Flank => them.half_width,
        _ => them.half_depth,
    };
    let round_room = (round_extent * 4 / width.max(Fx::from_ratio(1, 4)))
        .floor_int()
        .max(0);
    let mut round_used = 0;
    // Men fill the room from the one facing the middle of the side outwards,
    // in turn to either hand, so both ends of an overlapping line close in.
    let len = mine.len();
    let along_of =
        |regs: &Regiments, n: u16| (slot_pos(regs, units, i, mine.slot(n)) - them.centre).dot(axis);
    let mid = (0..len)
        .min_by_key(|&n| along_of(regs, n).abs())
        .unwrap_or(0);
    let short = mid.min(len.saturating_sub(1 + mid));
    for m in 0..len {
        if strikers == most || taken + Fx::from_raw(width.raw() / 2) > full {
            break;
        }
        // mid, mid+1, mid-1, mid+2, ... until the shorter hand runs out,
        // then on along the longer one.
        let n = if m <= 2 * short {
            if m % 2 == 1 {
                mid + m.div_ceil(2)
            } else {
                mid - m / 2
            }
        } else if mid + short < len - 1 {
            mid + (m - short)
        } else {
            mid - (m - short)
        };
        let k = mine.slot(n);
        let p = man_pos(regs, units, i, k);
        let along = (p - them.centre).dot(axis);
        if along.abs() > extent + REACH {
            // Stepped round the end (see `bodies`): he strikes the side
            // round it while he is within reach of the block, as many as
            // that side has room for.
            if round_used >= round_room || them.distance_to(p) > REACH {
                continue;
            }
            let corner = them.nearest(p);
            if nav.blocks(regs.tread(i), p, corner) {
                continue;
            }
            round_used += 1;
            strikers += 1;
            out.push(k, 100);
            continue;
        }
        if along.abs() > extent {
            let end = them.centre + axis * if along > Fx::ZERO { extent } else { -extent };
            if nav.blocks(regs.tread(i), p, end) {
                continue;
            }
        }
        taken += width;
        strikers += 1;
        out.push(k, 100);
        if second_rank && k + mine.files < models {
            out.push(k + mine.files, crate::SECOND_RANK_PERCENT as u8);
        }
        if driving {
            let mut behind = k + mine.files;
            while behind < models && out.count < out.slots.len() {
                out.push(behind, 100);
                behind += mine.files;
            }
        }
    }
    // Kept in quarters of a tile, rounded up so the room never grows.
    regs.room_taken[j][room] = u8::try_from((taken.raw() + 16383) >> 14).unwrap_or(u8::MAX);
    // They strike in their order along the line, as before frontage.
    let files = mine.files.max(1);
    out.slots[..out.count].sort_unstable_by_key(|&(k, _)| (k % files, k));
    out
}

/// Regiment `i`, locked with `j`, had hardly anyone able to strike on this
/// turn. After [`CROWDED_TURNS`] of it in a row, free to go round, it
/// looks for a better side to go round to (see [`open_side`]); with none,
/// it counts its turns afresh. A turn braced, holding, on a wall or
/// falling back is not counted and starts the count again, so one let go
/// from those still waits its turns before it leaves its line.
pub(super) fn crowded_out(
    regs: &mut Regiments,
    nav: &Nav,
    i: usize,
    j: usize,
    me: &Block,
    them: &Block,
) {
    if regs.braced[i] || regs.hold[i] || regs.on_wall[i] || regs.falling_back[i] > 0 {
        regs.crowded[i] = 0;
        return;
    }
    regs.crowded[i] = regs.crowded[i].saturating_add(1);
    if regs.crowded[i] < CROWDED_TURNS {
        return;
    }
    // From here it counts ticks on the way round.
    regs.crowded[i] = 0;
    regs.round[i] = open_side(regs, nav, i, j, me, them, false).map(Round::pack);
    if regs.round[i].is_some() {
        // Going round means taking this fight on, as an attack order
        // would: it no longer seeks the spot it was once sent to, which
        // the crowding look would otherwise turn it back to should it
        // lose sight of the foe near there (see `Vision`).
        regs.take_on(i, regs.handle(j));
    }
}

/// Regiment `fight.i`'s turn in melee: each of its `strikers` strikes the
/// soldier across from him on the foe's side that faces it. A blow lands
/// with the chance to hit, and then takes its damage (times the striker's
/// share), rolled ±25%, off its man; he dies when his hit points run out,
/// and the soldier in the last slot steps up into his place and takes the
/// rest of the blow. Blows are told to `blows`, while it has room.
pub(super) fn duel(
    regs: &mut Regiments,
    units: &[UnitStats],
    nav: &Nav,
    fight: Fight,
    strikers: &Strikers,
    rng: &mut Pcg32,
    mut blows: Option<&mut Room<Blow>>,
) {
    let Fight {
        i,
        j,
        side,
        hit,
        landed,
    } = fight;
    let theirs_last_file = strikers.theirs_last_file;
    struck_on(regs, j, side);
    let ranks_before = formation::ranks(regs.files[j], regs.models[j]);
    // The foe's side facing us, laid out again only when a man falls.
    let mut line = Line::of(regs, units, j, side, theirs_last_file);
    let striker = RegimentHandle {
        index: i as u32,
        generation: regs.generation[i],
    };
    let target = RegimentHandle {
        index: j as u32,
        generation: regs.generation[j],
    };
    // Men running away keep no line: each blow falls on the nearest of
    // them, a straggler first.
    let scattered = regs.morale_state[j].broken();
    for &(k, share) in &strikers.slots[..strikers.count] {
        if regs.models[j] == 0 {
            break;
        }
        let p = man_pos(regs, units, i, k);
        let t = if scattered {
            nearest_man(regs, units, j, p)
        } else {
            line.across_from(p)
        };
        let outcome = if rng.below(100) >= hit {
            Outcome::Parried
        } else {
            let damage = carry(regs, j, roll(landed * u64::from(share) / 100, rng));
            match regs.wound(j, t, damage.min(u64::from(u16::MAX)) as u16) {
                // Too light to cut him, this time: it glanced off.
                0 if damage == 0 => Outcome::Parried,
                0 => Outcome::Wounded,
                men => {
                    veterancy::credit(regs, units, i, regs.unit[j], men, false);
                    // A hero's kills strike fear into the ranks it cuts.
                    if regs.hero_level[i] > 0 {
                        let points = crate::heroes::HERO_SHOCK.saturating_mul(men as i16);
                        crate::morale::shake(regs, j, points, crate::morale::WHY_HERO);
                    }
                    if regs.models[j] > 0 {
                        line = Line::of(regs, units, j, side, theirs_last_file);
                    }
                    Outcome::Killed { men: men as u8 }
                }
            }
        };
        if let Some(list) = blows.as_deref_mut() {
            list.offer(Blow {
                striker,
                striker_slot: k as u8,
                target,
                target_slot: t as u8,
                outcome,
            });
        }
    }
    step_up(regs, units, nav, j, ranks_before);
}

/// A regiment that has lost whole ranks (it had `ranks_before`) steps
/// forward, so its front stays where it was (in melee, in contact). A
/// broken one, cut down as it runs, has no line to hold and stays put, and
/// so does one held fast (a trap, a cocoon).
pub(super) fn step_up(
    regs: &mut Regiments,
    units: &[UnitStats],
    nav: &Nav,
    j: usize,
    ranks_before: u16,
) {
    let ranks_after = formation::ranks(regs.files[j], regs.models[j]);
    if regs.models[j] > 0
        && ranks_after < ranks_before
        && !regs.morale_state[j].broken()
        && !regs.on_wall[j]
        && !regs.held_fast(j)
    {
        let (_, spacing) = units[regs.unit[j] as usize].spacing(regs.formation[j]);
        let step = Fx::from_raw(spacing.raw() * i32::from(ranks_before - ranks_after) / 2);
        let to = regs.position[j] + regs.facing[j].to_vec() * step;
        if !nav.blocks(regs.tread(j), regs.position[j], to) {
            regs.position[j] = to;
        }
    }
}
