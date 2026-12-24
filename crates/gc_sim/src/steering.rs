//! Taking command of a hero by hand (docs/46, stage B).
//!
//! The three first-person orders ([`crate::Command::Steer`], `Strike` and
//! `Guard`) and the side table that holds what they set. The table is hashed
//! only while it has entries, so a match nobody steers in hashes as it
//! always has, and nothing here is a regiment field.
//!
//! A hero that is *steered* (see [`Steering::steered`]) walks where its
//! player points it, at the pace of its gait, through the same ground, crowd
//! and water rules as a marching regiment; it may do so in melee, at a
//! price. Its blows come from [`crate::Command::Strike`] instead of the
//! automatic ones, and a raised guard turns away what comes at its front.
//! A hero whose player only looks around (face-only steers) is not steered
//! and fights as the autopilot does.

use alloc::vec::Vec;

use gc_fixed::{Angle, Fx, FxVec2};

use crate::heroes::MAX_HEROES;
use crate::regiments::{Regiments, hash_handle};
use crate::stances::Stances;
use crate::{PlayerId, RegimentHandle, StateHasher, TICKS_PER_SECOND, UnitStats, World};

/// How a steered hero's legs move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gait {
    /// Stand (the body may still turn).
    Stop,
    /// Walk at the hero's pace.
    Walk,
    /// Sprint at 150% pace, spending stamina.
    Sprint,
    /// A one-shot sidestep along the move heading (back if none).
    Dodge,
}

/// How hard a steered hero's blow is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    /// Quick: 0.8 s between blows.
    Light,
    /// Held and released: 1.6 times the damage, 1.4 s between blows.
    Heavy,
}

const SECOND: u32 = TICKS_PER_SECOND;

/// A steer lasts this long after it is applied unless it is sent again
/// (2 s: a late turn, a hitch or a poor link must not drop the hero out of
/// first person; the client sends a keepalive every 4 ticks).
pub const STEER_TICKS: u32 = 2 * SECOND;
/// A face-only steer sent this soon after a [`crate::Command::Strike`] or
/// `Guard` still counts as steering (2 s).
pub const RECENT_TICKS: u32 = 2 * SECOND;
/// With no `Strike` for this long its automatic blow comes back (2 s).
pub const AUTO_RESUME_TICKS: u32 = 2 * SECOND;

/// Pace, in percent of the hero's full pace: walking forward, sideways
/// (more than 45 degrees off the facing) and backward (more than 135).
pub const FORWARD_PERCENT: u32 = 100;
pub const SIDE_PERCENT: u32 = 75;
pub const BACK_PERCENT: u32 = 60;
/// A sprint multiplies the pace by this many percent.
pub const SPRINT_PERCENT: u32 = 150;
/// In melee contact the pace is this many percent of what it would be.
pub const CONTACT_PERCENT: u32 = 60;
/// Shouldering through a friend regiment ahead costs this many percent of
/// the pace (docs/46 6.1).
pub const SHOULDER_PERCENT: u32 = 50;
/// With the guard up (or crouching to shoot) the pace is this many percent.
pub const GUARD_PERCENT: u32 = 50;

/// Stamina is kept in hundredths of a point, 0 to [`STAMINA_MAX`], so a
/// tick's regeneration (0.6) and sprint (0.75) are whole numbers.
pub const STAMINA_MAX: u16 = 100 * 100;
/// Regained a tick while neither sprinting nor guarding (12 a second).
pub const REGEN: u16 = 12 * 100 / SECOND as u16;
/// Spent a tick sprinting (15 a second).
pub const SPRINT_DRAIN: u16 = 15 * 100 / SECOND as u16;
/// What a dodge costs (20).
pub const DODGE_COST: u16 = 30 * 100;
/// Stamina does not come back for this many ticks from the start of a dodge
/// (Mario, 2026-11-29: dodge spam kept a hero alive almost for ever).
pub const DODGE_NO_REGEN: u32 = SECOND;
/// A hero out of breath walks until its stamina is back to this (20).
pub const RECOVER: u16 = 20 * 100;

/// A dodge: 2.5 tiles in 0.3 s, then 2 s before the next.
pub const DODGE_TICKS: u32 = 6;
pub const DODGE_COOLDOWN: u32 = 2 * SECOND;
/// After a steered break-out ends, 4 s before another can begin.
pub const BREAKOUT_COOLDOWN: u32 = 4 * SECOND;

/// The aimed blows: wind-up and interval (ticks) of each power, and the
/// heavy one's damage in percent.
pub const LIGHT_WINDUP: u32 = 4;
pub const LIGHT_INTERVAL: u32 = 12;
pub const HEAVY_WINDUP: u32 = 6;
pub const HEAVY_INTERVAL: u32 = 28;
pub const HEAVY_PERCENT: u64 = 160;
/// A ranged hero's heavy shot waits this long (0.6 s) for more accuracy.
pub const HEAVY_SHOT_WAIT: u32 = 12;
/// ... which adds this many accuracy points, to at most [`MAX_ACCURACY`].
pub const STEADY_ACCURACY: u32 = 10;
pub const MAX_ACCURACY: u32 = 95;

/// The guard covers a striker within this far (60 degrees) of the body's
/// facing, in angle steps.
pub const GUARD_ARC: u16 = (65536u32 / 6) as u16;
/// Front melee blows land at this many percent against a raised guard ...
pub const GUARD_MELEE_PERCENT: u64 = 50;
/// ... and front missiles at this many.
pub const GUARD_MISSILE_PERCENT: u64 = 70;
/// A guard broken at zero stamina holds the hero (turn only) this long.
pub const GUARD_BREAK_TICKS: u32 = SECOND;

/// A blow wound up: where it is aimed, how hard, and the tick it lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aimed {
    pub aim: Angle,
    pub power: Power,
    pub at: u32,
}

/// What a steered hero does this tick, worked out before it moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Drive {
    /// Where the legs go and where the body turns to.
    pub heading: Angle,
    pub face: Angle,
    /// Pace, in percent of the hero's full pace; 0 standing.
    pub percent: u32,
    /// A dodge under way, and which way.
    pub dodge: Option<Angle>,
    /// Held (a broken guard): turn only.
    pub held: bool,
    /// Walking out of a lock is not allowed yet (a break-out cooldown).
    pub locked: bool,
}

impl Drive {
    const STILL: Drive = Drive {
        heading: Angle::ZERO,
        face: Angle::ZERO,
        percent: 0,
        dodge: None,
        held: false,
        locked: false,
    };
}

/// One steered hero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub regiment: RegimentHandle,
    pub move_heading: Angle,
    pub face: Angle,
    pub gait: Gait,
    /// The tick the steer lapses to a stop.
    pub until: u32,
    /// The client's sequence number of the last steer applied.
    pub seq: u8,
    stamina: u16,
    /// Out of breath: walking until the stamina is back to [`RECOVER`].
    exhausted: bool,
    pub guard: bool,
    /// The guard is a steadying crouch (a ranged hero's): no block, half
    /// pace, truer shots.
    pub crouch: bool,
    /// A blow wound up.
    pub pending: Option<Aimed>,
    /// The next `Strike` is allowed from this tick.
    pub ready_at: u32,
    /// The last `Strike`, and the last `Strike` or `Guard`, and the last
    /// aimed blow that connected (ticks; 0 for never).
    pub last_strike: u32,
    pub last_action: u32,
    pub last_hit: u32,
    /// Another steered break-out may begin from this tick.
    breakout_ok_at: u32,
    was_breaking: bool,
    /// A dodge runs until this tick, along `dodge_dir`; the next from
    /// `dodge_ready`.
    dodge_until: u32,
    dodge_dir: Angle,
    dodge_ready: u32,
    /// Held (turn only) until this tick, after a broken guard.
    hold_until: u32,
    /// Derived each tick, not state.
    drive: Drive,
}

impl Record {
    fn new(regiment: RegimentHandle, face: Angle, tick: u32) -> Record {
        Record {
            regiment,
            move_heading: face,
            face,
            gait: Gait::Stop,
            until: tick + STEER_TICKS,
            seq: 0,
            stamina: STAMINA_MAX,
            exhausted: false,
            guard: false,
            crouch: false,
            pending: None,
            ready_at: 0,
            last_strike: 0,
            last_action: 0,
            last_hit: 0,
            breakout_ok_at: 0,
            was_breaking: false,
            dodge_until: 0,
            dodge_dir: face,
            dodge_ready: 0,
            hold_until: 0,
            drive: Drive::STILL,
        }
    }

    /// Stamina, 0 to 100.
    pub fn stamina(&self) -> u8 {
        (self.stamina / 100) as u8
    }

    /// Whether the steer has not lapsed at `tick`.
    pub fn live(&self, tick: u32) -> bool {
        tick < self.until
    }

    /// Whether the legs are asked to go at `tick`: a live walking or
    /// sprinting gait, or a dodge under way.
    pub fn walking(&self, tick: u32) -> bool {
        (self.live(tick) && matches!(self.gait, Gait::Walk | Gait::Sprint))
            || tick < self.dodge_until
    }

    /// Whether a dodge is under way at `tick`.
    pub fn dodging(&self, tick: u32) -> bool {
        tick < self.dodge_until
    }

    /// The hero is out of breath (walking until it recovers).
    pub fn winded(&self) -> bool {
        self.exhausted
    }

    /// Ticks until the next dodge is allowed.
    pub fn dodge_cooling(&self, tick: u32) -> u32 {
        self.dodge_ready.saturating_sub(tick)
    }

    /// Ticks until the next steered break-out is allowed.
    pub fn breakout_cooling(&self, tick: u32) -> u32 {
        self.breakout_ok_at.saturating_sub(tick)
    }

    /// Whether it is held (turn only) after a broken guard.
    pub fn held(&self, tick: u32) -> bool {
        tick < self.hold_until
    }

    /// Whether a dodge could start now.
    fn can_dodge(&self, tick: u32) -> bool {
        self.stamina >= DODGE_COST && tick >= self.dodge_ready && tick >= self.hold_until
    }

    /// Whether the hero is steered at `tick`: a live steer that is not a
    /// stop, a dodge under way, a raised guard, or a stop sent within
    /// [`RECENT_TICKS`] of a strike or guard.
    fn steered(&self, tick: u32) -> bool {
        if tick < self.dodge_until {
            return true;
        }
        self.live(tick)
            && (self.gait != Gait::Stop
                || self.guard
                || (self.last_action != 0 && tick < self.last_action + RECENT_TICKS))
    }

    /// Let go at `tick`: no live steer, no guard, no blow wound up, no dodge
    /// under way. Stamina and the cooldowns are kept.
    fn release(&mut self, tick: u32) {
        self.until = self.until.min(tick);
        self.gait = Gait::Stop;
        self.guard = false;
        self.crouch = false;
        self.pending = None;
        self.last_action = 0;
        self.dodge_until = self.dodge_until.min(tick);
    }

    fn hash_into(&self, h: &mut StateHasher) {
        hash_handle(h, Some(self.regiment));
        h.u16(self.move_heading.0);
        h.u16(self.face.0);
        h.u8(self.gait as u8);
        h.u32(self.until);
        h.u8(self.seq);
        h.u16(self.stamina);
        h.u8(u8::from(self.exhausted)
            | u8::from(self.guard) << 1
            | u8::from(self.crouch) << 2
            | u8::from(self.was_breaking) << 3);
        match self.pending {
            Some(p) => {
                h.u8(1);
                h.u16(p.aim.0);
                h.u8(p.power as u8);
                h.u32(p.at);
            }
            None => h.u8(0),
        }
        h.u32(self.ready_at);
        h.u32(self.last_strike);
        h.u32(self.last_action);
        h.u32(self.last_hit);
        h.u32(self.breakout_ok_at);
        h.u32(self.dodge_until);
        h.u16(self.dodge_dir.0);
        h.u32(self.dodge_ready);
        h.u32(self.hold_until);
    }
}

/// The steering side table: every hero that has been steered, in regiment
/// slot order. At most [`MAX_HEROES`] a player, so a handful of entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Steering {
    list: Vec<Record>,
}

impl Steering {
    pub fn new() -> Steering {
        Steering::default()
    }

    /// Clear every steered hero record, keeping the buffer.
    pub(crate) fn reset(&mut self) {
        self.list.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Whether regiment slot `i` has a record (for sizing the combat grid).
    pub(crate) fn is_steered_slot(&self, regs: &Regiments, i: usize) -> bool {
        !self.list.is_empty() && self.get(regs, i).is_some()
    }

    /// Hero `h`'s record, if it has been steered.
    pub fn of(&self, h: RegimentHandle) -> Option<&Record> {
        self.list.iter().find(|r| r.regiment == h)
    }

    /// The record of regiment slot `i`: of the regiment standing in it now
    /// (a slot's later occupant inherits nothing, whatever its index).
    pub(crate) fn get(&self, regs: &Regiments, i: usize) -> Option<&Record> {
        let h = regs.handle(i);
        self.list.iter().find(|r| r.regiment == h)
    }

    fn get_mut(&mut self, regs: &Regiments, i: usize) -> Option<&mut Record> {
        let h = regs.handle(i);
        self.list.iter_mut().find(|r| r.regiment == h)
    }

    /// Slot `i`'s record, made if it has none (a full stamina, standing,
    /// facing as it does).
    pub(crate) fn ensure(&mut self, regs: &Regiments, i: usize, tick: u32) -> &mut Record {
        let at = match self
            .list
            .binary_search_by_key(&i, |r| r.regiment.index as usize)
        {
            // A record left by an earlier regiment of the slot is replaced.
            Ok(at) if self.list[at].regiment == regs.handle(i) => at,
            Ok(at) => {
                self.list[at] = Record::new(regs.handle(i), regs.facing[i], tick);
                at
            }
            Err(at) => {
                debug_assert!(self.list.len() < 2 * MAX_HEROES * crate::MAX_PARTIES);
                let record = Record::new(regs.handle(i), regs.facing[i], tick);
                self.list.insert(at, record);
                at
            }
        };
        &mut self.list[at]
    }

    /// Drop the records of heroes that are gone.
    pub(crate) fn prune(&mut self, regs: &Regiments) {
        if !self.list.is_empty() {
            self.list.retain(|r| regs.resolve(r.regiment).is_some());
        }
    }

    /// Whether slot `i` is steered at `tick` (see [`Record::steered`]):
    /// the places that read "no target" as "idle" leave it alone.
    pub(crate) fn steered(&self, regs: &Regiments, i: usize, tick: u32) -> bool {
        !self.list.is_empty() && self.get(regs, i).is_some_and(|r| r.steered(tick))
    }

    /// Set slot `i`'s stamina to `points` (0 to 100), for tests.
    #[cfg(test)]
    pub(crate) fn set_stamina(&mut self, regs: &Regiments, i: usize, points: u16) {
        if let Some(r) = self.get_mut(regs, i) {
            r.stamina = points * 100;
        }
    }

    /// Slot `i`'s stamina in hundredths of a point, for tests.
    #[cfg(test)]
    pub(crate) fn stamina_raw(&self, regs: &Regiments, i: usize) -> u16 {
        self.get(regs, i).map_or(0, |r| r.stamina)
    }

    /// Slot `i`'s record, for tests.
    #[cfg(test)]
    pub(crate) fn get_mut_for_test(&mut self, regs: &Regiments, i: usize) -> &mut Record {
        self.get_mut(regs, i).unwrap()
    }

    /// Start slot `i`'s steered break-out cooldown at `tick`, for tests.
    #[cfg(test)]
    pub(crate) fn start_breakout_cooldown(&mut self, regs: &Regiments, i: usize, tick: u32) {
        if let Some(r) = self.get_mut(regs, i) {
            r.breakout_ok_at = tick + BREAKOUT_COOLDOWN;
        }
    }

    /// Whether slot `i` has a live steer, whatever its gait.
    pub(crate) fn live(&self, regs: &Regiments, i: usize, tick: u32) -> bool {
        !self.list.is_empty() && self.get(regs, i).is_some_and(|r| r.live(tick))
    }

    /// Whether slot `i` has an aimed blow or shot wound up.
    pub(crate) fn winding(&self, regs: &Regiments, i: usize) -> bool {
        !self.list.is_empty() && self.get(regs, i).is_some_and(|r| r.pending.is_some())
    }

    /// Whether slot `i`'s legs are asked to go (for a ranged hero, that it
    /// does not shoot on its own).
    pub(crate) fn walking(&self, regs: &Regiments, i: usize, tick: u32) -> bool {
        !self.list.is_empty() && self.get(regs, i).is_some_and(|r| r.walking(tick))
    }

    /// Whether slot `i`'s automatic blow gives way to its aimed ones:
    /// steered, and struck within [`AUTO_RESUME_TICKS`].
    pub(crate) fn aims(&self, regs: &Regiments, i: usize, tick: u32) -> bool {
        !self.list.is_empty()
            && self.get(regs, i).is_some_and(|r| {
                r.steered(tick) && r.last_strike != 0 && tick < r.last_strike + AUTO_RESUME_TICKS
            })
    }

    /// What slot `i` does this tick, if it is steered.
    pub(crate) fn drive_of(&self, regs: &Regiments, i: usize, tick: u32) -> Option<Drive> {
        if self.list.is_empty() {
            return None;
        }
        self.get(regs, i)
            .filter(|r| r.steered(tick))
            .map(|r| r.drive)
    }

    /// Whether slot `i`'s raised guard turns away a blow or shot coming
    /// from `from` (within [`GUARD_ARC`] of the body's facing).
    pub(crate) fn blocks(&self, regs: &Regiments, i: usize, tick: u32, from: FxVec2) -> bool {
        if self.list.is_empty() {
            return false;
        }
        let Some(r) = self.get(regs, i) else {
            return false;
        };
        if !r.guard || r.crouch || !r.live(tick) || tick < r.hold_until {
            return false;
        }
        let at = Angle::of_vec(from - regs.position[i]);
        regs.facing[i].delta_to(at).unsigned_abs() <= GUARD_ARC
    }

    /// Slot `i`'s guard took `prevented` (in 1/256 hit points) off a blow
    /// or shot: half of it comes out of the stamina; at none the guard
    /// breaks and holds the hero.
    pub(crate) fn wear(&mut self, regs: &Regiments, i: usize, tick: u32, prevented: u64) {
        let Some(r) = self.get_mut(regs, i) else {
            return;
        };
        let cost = (prevented * 100 / 256 / 2).min(u64::from(STAMINA_MAX)) as u16;
        r.stamina = r.stamina.saturating_sub(cost);
        if r.stamina == 0 {
            r.guard = false;
            r.exhausted = true;
            r.hold_until = tick + GUARD_BREAK_TICKS;
        }
    }

    /// Whether slot `i` has a blocking guard up (not a crouch) and live.
    pub(crate) fn guarding(&self, regs: &Regiments, i: usize, tick: u32) -> bool {
        !self.list.is_empty()
            && self
                .get(regs, i)
                .is_some_and(|r| r.guard && !r.crouch && r.live(tick))
    }

    /// Whether a legacy break-out (an ordinary move order) of slot `i` is
    /// barred: the hero has been steered and is still breaking out, or its
    /// steered-break-out cooldown has not run down. Otherwise a move order
    /// then a `Steer` would be a free reset of the cooldown.
    pub(crate) fn bars_break_out(&self, regs: &Regiments, i: usize, tick: u32) -> bool {
        !self.list.is_empty()
            && self
                .get(regs, i)
                .is_some_and(|r| r.breakout_cooling(tick) > 0 || regs.breaking_out(i))
    }

    /// Whether slot `i` crouches to shoot (a ranged hero's raised guard).
    pub(crate) fn crouching(&self, regs: &Regiments, i: usize, tick: u32) -> bool {
        !self.list.is_empty()
            && self
                .get(regs, i)
                .is_some_and(|r| r.guard && r.crouch && r.live(tick))
    }

    /// The first blow wound up that lands at `tick` or before, in slot
    /// order: its slot and the blow.
    pub(crate) fn next_due(&self, regs: &Regiments, tick: u32) -> Option<(usize, Aimed)> {
        self.list.iter().find_map(|r| {
            let p = r.pending.filter(|p| p.at <= tick)?;
            Some((regs.resolve(r.regiment)?, p))
        })
    }

    /// Slot `i`'s wound-up blow is over; `hit` if it connected.
    pub(crate) fn spent(&mut self, regs: &Regiments, i: usize, tick: u32, hit: bool) {
        if let Some(r) = self.get_mut(regs, i) {
            r.pending = None;
            if hit {
                r.last_hit = tick;
            }
        }
    }

    /// Once a tick, after the fights are found and before anyone moves:
    /// lapse what has lapsed, spend and regain stamina, and work out what
    /// each steered hero does this tick.
    pub(crate) fn drive_all(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        tick: u32,
    ) {
        for r in &mut self.list {
            let Some(i) = regs.resolve(r.regiment) else {
                continue;
            };
            let live = r.live(tick);
            if !live {
                r.guard = false;
            }
            // A steered break-out ends as soon as the steer walks the hero
            // back within reach of a foe: it is no way to stay untouchable
            // while fighting (the first tick after it begins is its own).
            if live
                && r.walking(tick)
                && regs.breaking_out(i)
                && regs.falling_back[i] < crate::combat::FALL_BACK_TICKS
                && crate::combat::Combat::in_contact(regs, units, stances, i)
            {
                regs.end_break_out(i);
            }
            let breaking = regs.breaking_out(i);
            if r.was_breaking && !breaking {
                r.breakout_ok_at = tick + BREAKOUT_COOLDOWN;
            }
            r.was_breaking = breaking;
            let held = tick < r.hold_until;
            if held {
                r.guard = false;
            }
            let engaged = regs.engaged[i].is_some();
            let legs = live && matches!(r.gait, Gait::Walk | Gait::Sprint);
            // No sprint in melee contact, locked or merely within reach.
            let sprint = legs
                && r.gait == Gait::Sprint
                && !r.exhausted
                && !r.guard
                && !engaged
                && !held
                && !crate::combat::Combat::in_contact(regs, units, stances, i);
            if sprint {
                r.stamina = r.stamina.saturating_sub(SPRINT_DRAIN);
                if r.stamina == 0 {
                    r.exhausted = true;
                }
            } else if !r.guard
                && !(r.dodge_until != 0 && tick < r.dodge_until + DODGE_NO_REGEN - DODGE_TICKS)
            {
                r.stamina = (r.stamina + REGEN).min(STAMINA_MAX);
            }
            if r.exhausted && r.stamina >= RECOVER {
                r.exhausted = false;
            }
            let percent = if !legs || held {
                0
            } else {
                let off = r.face.delta_to(r.move_heading).unsigned_abs();
                let mut p = if off <= 0x2000 {
                    FORWARD_PERCENT
                } else if off <= 0x6000 {
                    SIDE_PERCENT
                } else {
                    BACK_PERCENT
                };
                if sprint {
                    p = p * SPRINT_PERCENT / 100;
                }
                if engaged {
                    p = p * CONTACT_PERCENT / 100;
                }
                if r.guard {
                    p = p * GUARD_PERCENT / 100;
                }
                p
            };
            r.drive = Drive {
                heading: r.move_heading,
                face: r.face,
                percent,
                dodge: (tick < r.dodge_until).then_some(r.dodge_dir),
                held,
                locked: tick < r.breakout_ok_at,
            };
        }
    }

    /// Hash the table: nothing while it is empty, so a match nobody steers
    /// in hashes as it always has, else the count and each entry in slot
    /// order.
    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if self.list.is_empty() {
            return;
        }
        h.u32(self.list.len() as u32);
        for r in &self.list {
            r.hash_into(h);
        }
    }

    /// The records of the heroes `keep` names (by slot), for a copy of the
    /// world holding only some of its regiments.
    pub(crate) fn fork(&self, keep: impl Fn(usize) -> bool) -> Steering {
        Steering {
            list: (self.list.iter())
                .filter(|r| keep(r.regiment.index as usize))
                .copied()
                .collect(),
        }
    }
}

/// How far a dodge steps each tick (2.5 tiles over [`DODGE_TICKS`]).
pub(crate) fn dodge_step() -> Fx {
    Fx::from_raw(Fx::from_ratio(5, 2).raw() / DODGE_TICKS as i32)
}

/// `step` at `percent` of its length.
pub(crate) fn percent_of(step: Fx, percent: u32) -> Fx {
    Fx::from_raw((i64::from(step.raw()) * i64::from(percent) / 100) as i32)
}

impl World {
    /// The slot of the hero regiment `h` that `player` may command.
    fn hero_slot(&self, player: PlayerId, h: RegimentHandle) -> Option<usize> {
        let i = self.regiments.resolve(h)?;
        self.heroes.of_regiment(h)?;
        (self.stances.can_command(player, self.regiments.owner[i])).then_some(i)
    }

    /// The hero in slot `i`, steered at last, has the player's hand on it:
    /// whatever it was doing on its own stops. Its queue and attack-move
    /// are forgotten (once, not on every refresh), it leaves its brigade
    /// and no longer marches or hunts.
    fn take_command(&mut self, i: usize) {
        let h = self.regiments.handle(i);
        self.regiments.fresh(h, None);
        self.brigades.drop_member(&mut self.regiments, i);
        let regs = &mut self.regiments;
        regs.halt(i);
        regs.end_round(i);
        regs.home[i] = None;
        regs.run_up[i] = 0;
        regs.about_left[i] = 0;
        regs.held[i] = 0;
        regs.clear[i] = 0;
        regs.hold[i] = false;
        regs.skirmish[i] = false;
        regs.braced[i] = false;
    }

    /// [`crate::Command::Steer`].
    pub(crate) fn steer(
        &mut self,
        player: PlayerId,
        h: RegimentHandle,
        move_heading: Angle,
        face: Angle,
        gait: Gait,
        seq: u8,
    ) -> bool {
        let Some(i) = self.hero_slot(player, h) else {
            return false;
        };
        let tick = self.tick;
        let was_steered = self.steering.steered(&self.regiments, i, tick);
        let before = self.steering.get(&self.regiments, i).copied();
        let rec = self.steering.ensure(&self.regiments, i, tick);
        let was_heading = (rec.live(tick) && rec.walking(tick)).then_some(rec.move_heading);
        let mut dodging = false;
        if gait == Gait::Dodge {
            if !rec.can_dodge(tick) || self.regiments.cannot_act(i) || self.regiments.held_fast(i) {
                // Refused: the record it may have just made stays.
                if before.is_none() {
                    self.steering.list.retain(|r| r.regiment != h);
                }
                return false;
            }
            rec.stamina -= DODGE_COST;
            rec.dodge_until = tick + DODGE_TICKS;
            rec.dodge_ready = tick + DODGE_COOLDOWN;
            // The client sends the key direction, or straight back with no
            // keys: the sim takes the heading it is given, whatever gait the
            // hero was in.
            rec.dodge_dir = move_heading;
            dodging = true;
        }
        rec.move_heading = move_heading;
        rec.face = face;
        rec.gait = if dodging { Gait::Stop } else { gait };
        rec.seq = seq;
        rec.until = tick + STEER_TICKS;
        let walks = gait != Gait::Stop;
        let turned = walks && was_heading != Some(move_heading);
        // The first steer that goes anywhere takes the hero out of its
        // orders; a refresh or a face-only stop does not.
        if walks && !was_steered {
            self.take_command(i);
        }
        // A walk to cast is called off only when the steer changes which
        // way it goes (a cast waiting in reach, with no walk, stays).
        if turned && let Some(k) = self.heroes.index_of(h) {
            let hero = self.heroes.get_mut(k);
            if hero.pending.is_some_and(|p| p.toward.is_some()) {
                hero.pending = None;
                self.regiments.target[i] = None;
            }
        }
        true
    }

    /// Let go of hero `h`: its steer lapses at once, its raised guard drops
    /// and its wound-up blow is forgotten, so it obeys ordinary orders and
    /// fights as the autopilot does. Its stamina and cooldowns stay (a
    /// release does not refill them). This is what any ordinary order does
    /// (see [`crate::Command::releases_steering`]); a host that takes the
    /// hero from a player (drop cover, a player leaving) may call it at the
    /// same tick on every peer, or send `Steer` with [`Gait::Stop`] and
    /// `Guard` down as commands, which lets go within [`RECENT_TICKS`].
    pub fn release_steering(&mut self, h: RegimentHandle) {
        let Some(i) = self.regiments.resolve(h) else {
            return;
        };
        let tick = self.tick;
        if let Some(r) = self.steering.get_mut(&self.regiments, i) {
            r.release(tick);
        }
    }

    /// [`crate::Command::Guard`].
    pub(crate) fn guard(&mut self, player: PlayerId, h: RegimentHandle, up: bool) -> bool {
        let Some(i) = self.hero_slot(player, h) else {
            return false;
        };
        let tick = self.tick;
        if !up && self.steering.get(&self.regiments, i).is_none() {
            return true;
        }
        if up
            && self
                .steering
                .get(&self.regiments, i)
                .is_some_and(|r| r.held(tick))
        {
            return false;
        }
        let ranged = self.units[usize::from(self.regiments.unit[i])].range.raw() > 0;
        let was_steered = self.steering.steered(&self.regiments, i, tick);
        let rec = self.steering.ensure(&self.regiments, i, tick);
        rec.guard = up;
        rec.crouch = up && ranged;
        // A raised guard (not a ranged hero's crouch) calls off a melee
        // blow still winding: guard up means no Strike (docs/46 6.3).
        if up && !ranged {
            rec.pending = None;
        }
        // Only raising it counts as doing something: a guard let down is
        // not a reason to stay steered.
        if up {
            rec.last_action = tick.max(1);
            rec.until = rec.until.max(tick + STEER_TICKS);
        }
        if up && !was_steered {
            self.take_command(i);
        }
        true
    }

    /// [`crate::Command::Strike`].
    pub(crate) fn strike(
        &mut self,
        player: PlayerId,
        h: RegimentHandle,
        aim: Angle,
        power: Power,
    ) -> bool {
        let Some(i) = self.hero_slot(player, h) else {
            return false;
        };
        let tick = self.tick;
        let Some(r) = self.steering.get(&self.regiments, i).copied() else {
            return false;
        };
        let regs = &self.regiments;
        if !r.live(tick)
            // A crouch is a ranged hero's steadying, not a block: it may
            // shoot from it (docs/46 6.5).
            || (r.guard && !r.crouch)
            || r.held(tick)
            || tick < r.ready_at
            || r.pending.is_some()
            || regs.breaking_out(i)
            || regs.cannot_act(i)
            || regs.models[i] == 0
        {
            return false;
        }
        let moving = r.walking(tick);
        let ranged = self.units[usize::from(regs.unit[i])].range.raw() > 0;
        let contact = crate::combat::Combat::in_contact(regs, &self.units, &self.stances, i);
        let (wind, interval) = match (contact, power) {
            (true, Power::Light) => (LIGHT_WINDUP, LIGHT_INTERVAL),
            (true, Power::Heavy) => (HEAVY_WINDUP, HEAVY_INTERVAL),
            // A volley from a ranged hero, gated by its reload.
            // (not while walking, sprinting or dodging: no shooting on the move)
            (false, p) if ranged && regs.reload[i] == 0 && !moving => (
                if p == Power::Heavy {
                    HEAVY_SHOT_WAIT
                } else {
                    0
                },
                1,
            ),
            (false, _) => return false,
        };
        let was_steered = r.steered(tick);
        let rec = self.steering.ensure(&self.regiments, i, tick);
        rec.pending = Some(Aimed {
            aim,
            power,
            at: tick + wind,
        });
        rec.ready_at = tick + interval;
        rec.last_strike = tick.max(1);
        rec.last_action = tick.max(1);
        rec.until = rec.until.max(tick + wind + 1);
        if !was_steered {
            self.take_command(i);
        }
        true
    }

    /// The steering record of hero regiment `h`, if it has been steered:
    /// its stamina and guard, for the first-person view.
    pub fn steering_of(&self, h: RegimentHandle) -> Option<&Record> {
        self.steering.of(h)
    }
}
