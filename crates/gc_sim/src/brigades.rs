//! Brigades: regiments ordered together march as one body (docs/42).
//!
//! A move order may carry a brigade number (see [`crate::Command::MoveTo`]).
//! The regiments of one player sent with the same number are a brigade
//! until they arrive: they share one way there (the track, searched once),
//! each has a place in the body (how far behind the brigade's middle and
//! how far to its side, from where its order sends it), and the brigade's
//! middle (the anchor) walks the track no faster than its hindmost can
//! keep up. So an army sets off together as it stands, forms its shape
//! on the way, files through a narrows row by row and arrives together.
//!
//! A brigade only steers: each tick it gives every member a point a little
//! ahead of its place to walk at (never the place itself, which it would
//! overshoot and turn back for) and a pace, and the regiment marches there
//! as on any move (see `Regiments::step_movement`). A member given any
//! other order, routed or sent after a foe has a target the brigade did
//! not set, and is a member no more. Where the ground is too narrow for a
//! row abreast, the row marches as several, one behind the other (see
//! [`Brigades::pack`]).
//!
//! Nothing here allocates once a match has started.

mod pack;
mod steer;
mod track;

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::{Angle, Fx, FxVec2};

use crate::combat::ELBOW_ROOM;
use crate::formation::middle_of;
use crate::hash::StateHasher;
use crate::nav::{self, Nav};
use crate::orders::{Step, Wait};
use crate::regiments::Regiments;
use crate::{MAX_PARTIES, PlayerId, Terrain, UnitStats};

use track::Brigade;

/// Brigades each player may have on the march at once; a move sent with a
/// brigade number when none is free marches alone.
pub const PER_PARTY: usize = 8;
/// The most regiments in one brigade; more march alone.
pub const MAX_MEMBERS: usize = 64;
/// A player's own group orders number their brigades from 1 to this,
/// each order the next; a computer player commanding the same army
/// numbers its own above it, so the two never share one.
pub const PLAYER_NUMBERS: u16 = 0x7fff;
/// How far ahead of its place a member walks at, in tiles.
const LEAD: Fx = Fx::from_int(6);
/// ... and never nearer ahead of where it is now.
const MIN_LEAD: Fx = Fx::from_int(2);
/// An order to within this of where a member is already going, in tiles,
/// is the same order sent again.
const SAME_PLACE: Fx = Fx::from_int(3);
/// ... to face within this of the way it was to face there (ten
/// degrees, in [`Angle`] units).
const SAME_FACING: u16 = 1820;
/// Regiments further than this from the middle of those ordered, in
/// tiles, march alone.
const JOIN_REACH: Fx = Fx::from_int(20);
/// A march shorter than this, in tiles, is each regiment's own.
const SHORT: Fx = Fx::from_int(14);
/// A member this far behind its place, in tiles, is left behind: the
/// anchor no longer waits for it.
const LEFT_BEHIND: Fx = Fx::from_int(45);
/// Ticks between two looks at how the rows fit the ground.
const REPACK: u32 = 5;
/// ... at this many points, from ahead of the foremost row back.
const PROFILE: usize = 48;
/// A row narrows this far before a narrows, in tiles, and widens again
/// once its rear is through.
const LOOK: Fx = Fx::from_int(8);
/// The ground is measured as far either side of the track as the widest
/// row reaches, between these, in tiles.
const REACH: Fx = Fx::from_int(8);
/// Ticks between a member's looks at whether it can see where it walks.
const SIGHT: u32 = 4;
/// While any regiment of an attack-move brigade has turned aside to fight
/// within this of the anchor, in tiles, the body halts.
pub(crate) const HUNT_NEAR: Fx = Fx::from_int(25);
const WATCH_EVERY: u32 = 20;
/// The track is searched on from its end when the anchor is this near
/// it, in tiles.
const EXTEND: Fx = Fx::from_int(30);

/// In [`Regiments::step_with`]: at its place, in step.
pub(crate) const IN_STEP: u8 = 0x80;
/// A member this much further back along the way than another, in tiles,
/// is behind it (see [`Regiments::leaves_be`]).
pub(crate) const STEP_BEHIND: Fx = Fx::from_int(2);

/// How far before a bridge or a gate on its track a member leaves the body
/// to go through in its own turn, in tiles.
const PASSAGE: Fx = Fx::from_int(16);

/// How long the first member of a brigade waits for a second to join,
/// in ticks, before it is no brigade.
const MUSTER: u8 = 60;

/// A track that sets out more than a third of a turn from the way it
/// comes in (this is the cosine) doubles back: the body would have to
/// turn its whole order about on the way.
const BACK_ON_ITSELF: Fx = Fx::from_ratio(-1, 2);
const QUARTER: Fx = Fx::from_ratio(1, 4);

/// How a regiment stands in its brigade (see [`crate::World::brigade`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrigadeView {
    /// The number its order gave.
    pub number: u16,
    /// Where its order sent it: where it will stand when the brigade
    /// arrives.
    pub goal: FxVec2,
    /// Its place in the body now, once the brigade has found its way.
    pub place: Option<FxVec2>,
    /// At its place, in step with its neighbours.
    pub in_step: bool,
    /// How far behind its place it is along the brigade's way, in tiles
    /// (ahead of it when negative).
    pub behind: Fx,
    /// How it is steering: 0 not yet taken up (marching as it was
    /// ordered), 1 at its lane, 2 at the middle of the way, 3 at the way
    /// just ahead, 4 finding its own way to the brigade.
    pub steering: u8,
}

/// How a member is steering.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Mode {
    /// Just joined: marching to where its order sent it until the brigade
    /// takes it up.
    Plain,
    /// At a point ahead of its place.
    Lane,
    /// At the middle of the track ahead of its place (its own lane is out
    /// of sight).
    Centre,
    /// At the middle of the track just ahead of where it is.
    Short,
    /// Nothing of the track in sight: on a route of its own to it.
    Astray,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Phase {
    /// No track yet.
    Gathering,
    Marching,
}

/// Bring those of `list` that `is` holds for to its front. How many.
fn to_front(list: &mut [u32], mut is: impl FnMut(u32) -> bool) -> usize {
    let mut kept = 0;
    for k in 0..list.len() {
        if is(list[k]) {
            list.swap(kept, k);
            kept += 1;
        }
    }
    kept
}

/// Bring to the front of `list`, after its first `kept`, all that
/// `joins` ties to one of those, all it ties to one of them, and so on.
/// How many are at the front then.
fn chain(list: &mut [u32], mut kept: usize, mut joins: impl FnMut(u32, u32) -> bool) -> usize {
    let mut done = 0;
    while done < kept {
        let from = list[done];
        done += 1;
        let first = kept;
        for k in first..list.len() {
            if joins(from, list[k]) {
                list.swap(kept, k);
                kept += 1;
            }
        }
    }
    kept
}

/// Whether a regiment of `owner`'s that turned aside from an attack-move
/// with its brigade `number` fights within [`HUNT_NEAR`] of `at` (not one
/// standing with no way to its quarry: the far side of a wall or deep
/// water). The body halts for one, and its members look as far for a foe.
pub(crate) fn fights_near(regs: &Regiments, owner: PlayerId, number: u16, at: FxVec2) -> bool {
    (0..regs.alive.len()).any(|j| {
        let d = regs.position[j] - at;
        d.x.abs() < HUNT_NEAR
            && d.y.abs() < HUNT_NEAR
            && regs.alive[j]
            && regs.owner[j] == owner
            && (regs.engaged[j].is_some() || regs.reload[j] > 0 || regs.stepped(j))
            && regs.planned(j)
            && {
                let plan = regs.plan(j);
                plan.diverted
                    && matches!(plan.hunt, Some(Step::Move { brigade, .. }) if brigade == number)
            }
    })
}

/// The way to the right of one going `dir`.
pub(crate) fn right_of(dir: FxVec2) -> FxVec2 {
    FxVec2::new(-dir.y, dir.x)
}

/// The brigades on the march, and each regiment's place in its own.
#[derive(Clone)]
pub(crate) struct Brigades {
    /// [`PER_PARTY`] for each party, in turn.
    pool: Vec<Brigade>,
    /// How many of them are in use.
    live: u16,
    /// Per regiment slot. The brigade it marches in: its place in `pool`
    /// plus one, or 0 for none. (On its own, not in [`Member`]: every
    /// brigade looks through all of these every tick.) Until the next
    /// [`Brigades::step`] it may still name the brigade of a regiment that
    /// has died since, whose slot may already hold a new one: read it
    /// through [`Brigades::slot`], which checks the generation.
    of: Vec<u8>,
    /// Per regiment slot: how it stands in its brigade. Means nothing
    /// with none.
    members: Vec<Member>,
    /// Room to work in, kept between ticks; not part of the state.
    list: Vec<u32>,
    room: Vec<[Fx; 2]>,
    leg: Vec<FxVec2>,
}

/// How a regiment stands in its brigade.
#[derive(Clone, Copy)]
struct Member {
    generation: u16,
    mode: Mode,
    /// Looks in a row it has seen nothing of the track.
    lost: u8,
    /// Ticks in a row behind its place and not stepping.
    stall: u8,
    /// Held up last tick by a member in its way: the anchor does not slow
    /// for it (waiting would not bring it on; the one before it moving
    /// does).
    held: bool,
    /// Where its order sent it and how to face there.
    end: FxVec2,
    facing: Option<Angle>,
    /// The pace its order gave it.
    ordered: Fx,
    /// The target and pace the brigade last gave it: with any other, it
    /// has had other orders.
    set: FxVec2,
    paced: Fx,
    /// How far along the track it is.
    arc: Fx,
    /// Its place: how far behind the anchor and how far to the right of
    /// the track, now and where the last look at the ground put it.
    station: Fx,
    side: Fx,
    want_station: Fx,
    want_side: Fx,
    /// The fewest files it narrows to (see [`Regiments::files_floor`]):
    /// as many as the ground about the track has room for.
    floor: u16,
}

impl Member {
    const NONE: Member = Member {
        generation: 0,
        mode: Mode::Plain,
        lost: 0,
        stall: 0,
        held: false,
        end: FxVec2::ZERO,
        facing: None,
        ordered: Fx::ZERO,
        set: FxVec2::ZERO,
        paced: Fx::ZERO,
        arc: Fx::ZERO,
        station: Fx::ZERO,
        side: Fx::ZERO,
        want_station: Fx::ZERO,
        want_side: Fx::ZERO,
        floor: 0,
    };
}

impl Brigades {
    pub(crate) fn new(regiments: usize) -> Brigades {
        Brigades {
            pool: vec![Brigade::FREE; MAX_PARTIES * PER_PARTY],
            live: 0,
            of: vec![0; regiments],
            members: vec![Member::NONE; regiments],
            list: Vec::with_capacity(MAX_MEMBERS),
            room: vec![[Fx::ZERO; 2]; PROFILE],
            leg: vec![FxVec2::ZERO; nav::MAX_WAYPOINTS],
        }
    }

    /// The place in `pool` of the brigade regiment slot `i` marches in, if
    /// it marches in one. Not the brigade of one that died in the slot
    /// since the last step, which a regiment raised there in the meantime
    /// (slots are given out again at once) is no member of.
    fn slot(&self, regs: &Regiments, i: usize) -> Option<usize> {
        let tag = *self.of.get(i)?;
        (tag != 0 && self.member_current(regs, i)).then(|| usize::from(tag) - 1)
    }

    /// Whether the regiment in slot `i` is still the one that joined
    /// (alive, and not one raised in the slot since another died there).
    fn member_current(&self, regs: &Regiments, i: usize) -> bool {
        regs.alive[i] && self.members[i].generation == regs.generation[i]
    }

    /// The number of the brigade regiment slot `i` marches in, and where
    /// it is going with it (not the point ahead it walks at now).
    pub(crate) fn of(&self, regs: &Regiments, i: usize) -> Option<(u16, FxVec2)> {
        let slot = self.slot(regs, i)?;
        Some((self.pool[slot].number, self.members[i].end))
    }

    /// How regiment slot `i` stands in its brigade, if it marches in one.
    pub(crate) fn view(&self, regs: &Regiments, i: usize) -> Option<BrigadeView> {
        let b = &self.pool[self.slot(regs, i)?];
        let m = &self.members[i];
        let marching = b.phase == Phase::Marching && m.mode != Mode::Plain;
        Some(BrigadeView {
            number: b.number,
            goal: m.end,
            place: marching.then(|| b.lane(b.arc - m.station, m.side)),
            in_step: regs.step_with[i] & IN_STEP != 0,
            behind: b.arc - m.station - m.arc,
            steering: m.mode as u8,
        })
    }

    /// The turns of its brigade's way still ahead of regiment slot `i`,
    /// once the brigade steers it: not the way's end (the middle of where
    /// the body will stand), from the last turn each goes to its own
    /// place.
    pub(crate) fn way(&self, regs: &Regiments, i: usize) -> Option<&[FxVec2]> {
        let b = &self.pool[self.slot(regs, i)?];
        if b.phase != Phase::Marching || self.members[i].mode == Mode::Plain {
            return None;
        }
        let n = b.len as usize;
        let last = if b.partial { n } else { n - 1 };
        let first = (0..last)
            .find(|&k| b.cum[k] > self.members[i].arc)
            .unwrap_or(last);
        Some(&b.track[first..last])
    }

    /// Whether regiment slot `i` already marches in its owner's brigade
    /// `number` to `target` (or near it) to face `facing` there (or
    /// nearly), at `pace` (as [`Regiments::pace_for`] gives it), on an
    /// attack-move or not as `hunt` says: the same order sent again,
    /// which changes nothing. Not one that has been told to stand since.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn marching_to(
        &self,
        regs: &Regiments,
        i: usize,
        number: u16,
        target: FxVec2,
        facing: Option<Angle>,
        pace: Fx,
        hunt: bool,
    ) -> bool {
        self.of(regs, i).is_some_and(|(n, end)| {
            let d = end - target;
            let faces = match (self.members[i].facing, facing) {
                (None, None) => true,
                (Some(a), Some(b)) => (a.0.wrapping_sub(b.0) as i16).unsigned_abs() < SAME_FACING,
                _ => false,
            };
            n == number
                && faces
                && d.x.abs() < SAME_PLACE
                && d.y.abs() < SAME_PLACE
                && self.members[i].ordered == pace
                && self.pool[usize::from(self.of[i]) - 1].hunt == hunt
                && regs.target[i].is_some()
        })
    }

    /// The way the attack-move brigade regiment slot `i` marches in goes
    /// about where it is, if it marches in one.
    pub(crate) fn heading(&self, regs: &Regiments, i: usize) -> Option<FxVec2> {
        let b = &self.pool[self.slot(regs, i)?];
        (b.hunt && b.phase == Phase::Marching && b.len >= 2).then(|| b.at(b.arc).1)
    }

    /// Whether a brigade steers regiment slot `i` now: it walks at the
    /// point its brigade gives it, not to where its order sent it (it may
    /// get to that point and stand a tick with nowhere to go, which is
    /// not the end of its march).
    pub(crate) fn steers(&self, regs: &Regiments, i: usize) -> bool {
        self.slot(regs, i).is_some() && self.members[i].mode != Mode::Plain
    }

    /// Regiment slot `i` has just been sent on a move with brigade
    /// `number` (`hunt`: an attack-move): it joins its owner's brigade of
    /// that number, or starts it. With none free, or the brigade full, it
    /// marches alone.
    pub(crate) fn join(&mut self, regs: &mut Regiments, i: usize, number: u16, hunt: bool) {
        let owner = usize::from(regs.owner[i]);
        let Some(end) = regs.target[i] else {
            return;
        };
        if owner >= MAX_PARTIES || number == 0 || i >= self.of.len() {
            return;
        }
        let own = owner * PER_PARTY..(owner + 1) * PER_PARTY;
        let Some(slot) = (own.clone().find(|&s| self.pool[s].number == number))
            .or_else(|| own.clone().find(|&s| self.pool[s].number == 0))
        else {
            self.leave(regs, i);
            return;
        };
        let tag = slot as u8 + 1;
        // (A slot still tagged for a regiment that died in it is not
        // that brigade's member: this one starts afresh in it.)
        if self.slot(regs, i) != Some(slot) {
            // Counted once its own tag is gone: a dead member's tag left
            // on this very slot, or on another slot since its last step,
            // is no place taken.
            self.leave(regs, i);
            let members = (0..self.of.len())
                .filter(|&k| self.of[k] == tag && self.member_current(regs, k))
                .count();
            // (Nothing of a march it was on before comes with it.)
            self.members[i] = Member::NONE;
            if members >= MAX_MEMBERS {
                return;
            }
        }
        let b = &mut self.pool[slot];
        if b.number == 0 {
            *b = Brigade {
                number,
                ..Brigade::FREE
            };
            self.live += 1;
        }
        b.hunt = hunt;
        b.changed = true;
        b.alone = 0;
        self.of[i] = tag;
        self.members[i].generation = regs.generation[i];
        self.members[i].mode = Mode::Plain;
        self.members[i].lost = 0;
        self.members[i].stall = 0;
        self.members[i].held = false;
        self.members[i].end = end;
        self.members[i].facing = regs.target_facing[i];
        self.members[i].ordered = regs.pace[i];
        self.members[i].set = end;
        self.members[i].paced = regs.pace[i];
    }

    /// Regiment slot `i` is of no brigade from now, keeping whatever
    /// orders it has.
    fn leave(&mut self, regs: &mut Regiments, i: usize) {
        self.of[i] = 0;
        regs.step_with[i] = 0;
        regs.files_floor[i] = 0;
    }

    /// Regiment slot `i` leaves its brigade for good, with no march to go
    /// on with: a hero a player has taken command of (see
    /// [`crate::steering`]). Where [`Brigades::release`] sends a member on
    /// alone to its point, this drops it, and clears the place it kept in
    /// the brigade's step.
    pub(crate) fn drop_member(&mut self, regs: &mut Regiments, i: usize) {
        self.leave(regs, i);
        regs.step_arc[i] = Fx::ZERO;
    }

    /// Regiment slot `i` is in the water: it leaves its brigade, still on
    /// its order (unless it has had another since the brigade last looked).
    /// What it is to do once it is ashore (see [`Regiments::wait_ashore`]),
    /// to be set when it has been halted or sent to the bank.
    pub(crate) fn let_go(&mut self, regs: &mut Regiments, i: usize) -> Option<Wait> {
        let set = self.members[i].set;
        if self.slot(regs, i).is_some() && regs.target[i].is_none_or(|t| t == set) {
            self.release(regs, i);
        }
        regs.wait_ashore(i)
    }

    /// Regiment slot `i` leaves its brigade and marches on alone to where
    /// its order sent it.
    fn release(&mut self, regs: &mut Regiments, i: usize) {
        if self.members[i].mode != Mode::Plain {
            regs.target[i] = Some(self.members[i].end);
            regs.target_facing[i] = self.members[i].facing;
            regs.set_seeks_place(i, true);
            regs.pace[i] = self.members[i].ordered;
        }
        self.leave(regs, i);
    }

    /// The brigade in `slot` is over: its members (in `self.list`) march
    /// on alone.
    fn disband(&mut self, regs: &mut Regiments, slot: usize) {
        for k in 0..self.list.len() {
            let i = self.list[k] as usize;
            self.release(regs, i);
        }
        self.pool[slot].number = 0;
        self.live -= 1;
    }

    /// Gather the members of the brigade in `slot` into `self.list`.
    fn muster(&mut self, slot: usize) {
        let tag = slot as u8 + 1;
        self.list.clear();
        for (i, &t) in self.of.iter().enumerate() {
            if t == tag && self.list.len() < MAX_MEMBERS {
                self.list.push(i as u32);
            }
        }
    }

    /// Steer every brigade for this tick: before the routes are planned
    /// and the regiments step.
    pub(crate) fn step(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &mut Nav,
        terrain: &Terrain,
        tick: u32,
    ) {
        if self.live == 0 {
            return;
        }
        // Who has had other orders, or is no more.
        for i in 0..self.of.len() {
            if self.of[i] == 0 {
                continue;
            }
            if !self.member_current(regs, i) {
                self.leave(regs, i);
                continue;
            }
            // It may get to the point it was given to walk at (coming
            // across to its lane, or at the end of a route of its own to
            // the track): it goes on from there.
            let d = regs.position[i] - self.members[i].set;
            if regs.target[i].is_none()
                && self.members[i].mode != Mode::Plain
                && d.x.abs() < Fx::ONE
                && d.y.abs() < Fx::ONE
            {
                if self.members[i].mode == Mode::Astray {
                    self.members[i].mode = Mode::Short;
                    self.members[i].lost = 0;
                }
                regs.target[i] = Some(self.members[i].set);
            }
            // The anchor in and each making for its own place from the
            // end of the track, it may stop short of the point it was
            // given beside one already standing there: it goes to its
            // own place from where it is.
            if regs.target[i].is_none()
                && self.members[i].mode != Mode::Plain
                && self.pool[usize::from(self.of[i]) - 1].arrived()
            {
                self.release(regs, i);
                continue;
            }
            if regs.target[i] != Some(self.members[i].set) || regs.on_wall[i] {
                // The pace was the brigade's unless whoever gave the new
                // order set one (`step_with` is cleared by an order).
                if regs.step_with[i] != 0 && regs.pace[i] == self.members[i].paced {
                    regs.pace[i] = self.members[i].ordered;
                }
                self.leave(regs, i);
            } else if regs.stride[i].running() {
                // Told to run, it runs on ahead.
                self.release(regs, i);
            }
        }
        // At most one search a tick, among all.
        let mut searched = false;
        for slot in 0..self.pool.len() {
            if self.pool[slot].number != 0 {
                self.march(slot, regs, units, nav, terrain, tick, &mut searched);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn march(
        &mut self,
        slot: usize,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &mut Nav,
        terrain: &Terrain,
        tick: u32,
        searched: &mut bool,
    ) {
        let owner = (slot / PER_PARTY) as PlayerId;
        self.muster(slot);
        if self.list.len() < 2 {
            // The first of a brigade may be alone for a moment: a
            // computer player's orders land one by one, not all on one
            // tick as a player's do, and regiments come to a queued leg
            // as each ends the one before. It marches by its own order
            // while the rest of them come.
            let b = &mut self.pool[slot];
            b.alone = b.alone.saturating_add(1);
            if self.list.is_empty() || b.phase != Phase::Gathering || b.alone > MUSTER {
                self.disband(regs, slot);
            }
            return;
        }
        if self.pool[slot].changed {
            let of = |i: &u32| &self.members[*i as usize];
            let centre = middle_of(self.list.iter().map(|i| of(i).end));
            let pace = (self.list.iter())
                .map(|&i| regs.carried(i as usize, of(&i).ordered))
                .min()
                .unwrap_or(Fx::MAX);
            let b = &mut self.pool[slot];
            b.changed = false;
            b.centre = centre;
            b.pace = pace;
            let moved = centre - b.goal;
            if b.len < 2 || moved.x.abs() >= SAME_PLACE || moved.y.abs() >= SAME_PLACE {
                b.len = 0;
                b.phase = Phase::Gathering;
            } else {
                b.set_frame();
            }
        }
        if self.pool[slot].phase == Phase::Gathering {
            if *searched {
                return;
            }
            *searched = true;
            if !self.gather(slot, owner, regs, units, nav) {
                self.disband(regs, slot);
                return;
            }
        }
        // The track: on from its end as the anchor nears it, and again
        // from the anchor when the ground ahead has changed.
        let b = &self.pool[slot];
        let near_end = b.partial && b.arc + EXTEND > b.total();
        let watch = !*searched
            && (tick + slot as u32).is_multiple_of(WATCH_EVERY)
            && b.arc > b.start()
            && b.arc < b.total()
            && !self.open_ahead(slot, self.tread(owner, regs), nav);
        if (near_end && !*searched) || watch {
            *searched = true;
            if watch {
                let arc = self.pool[slot].arc;
                self.pool[slot].cut(arc);
            }
            if !self.extend(slot, owner, regs, units, nav) {
                self.disband(regs, slot);
                return;
            }
        }
        // Members taken up since the last look.
        let mut fresh = false;
        for k in 0..self.list.len() {
            let i = self.list[k] as usize;
            if self.members[i].mode == Mode::Plain {
                let b = &self.pool[slot];
                self.members[i].arc =
                    b.project(regs.position[i], b.arc - LEFT_BEHIND, b.arc + JOIN_REACH);
                fresh = true;
            }
        }
        if (fresh || (tick + slot as u32).is_multiple_of(REPACK))
            && !self.pack(slot, owner, regs, units, nav, terrain)
        {
            self.disband(regs, slot);
            return;
        }
        self.measure(slot, regs, units);
        // An attack-move halts as a body while one of its own fights
        // near by.
        if self.pool[slot].hunt && (tick + slot as u32).is_multiple_of(SIGHT) {
            let b = &self.pool[slot];
            self.pool[slot].halted = fights_near(regs, owner, b.number, b.at(b.arc).0);
        }
        let b = &mut self.pool[slot];
        b.arc += b.speed;
        if !b.partial {
            // The anchor stops at the end of the track, and each member
            // walks the last of the way to its own place as it comes
            // near where the body has it there, or near the end of the
            // track (the way on from there is its own, not a lane of the
            // track's). Those still filing through a narrows behind keep
            // their turns until they are through, and do not all make
            // for their places at once through each other: once the
            // anchor is in, each goes as it comes out on to open ground
            // in plain sight of its place (and one the body would not
            // wait for goes on alone).
            b.arc = b.arc.min(b.total());
            let b = self.pool[slot];
            let tag = slot as u8 + 1;
            for k in 0..self.list.len() {
                let i = self.list[k] as usize;
                let place = b.total() + (self.members[i].end - b.centre).dot(b.ahead).min(Fx::ZERO);
                let behind = b.arc - self.members[i].station - self.members[i].arc;
                let here = regs.position[i];
                let out = b.arrived()
                    && (!self.kept_up(regs, i, behind)
                        || ((tick + i as u32).is_multiple_of(SIGHT)
                            && nav.open_around(regs.tread(i), here, ELBOW_ROOM)
                            && nav.clear_line(regs.tread(i), here, self.members[i].end)));
                if self.members[i].arc + LEAD >= place || out {
                    self.release(regs, i);
                }
            }
            let of = &self.of;
            self.list.retain(|&i| of[i as usize] == tag);
            if self.list.len() < 2 {
                self.disband(regs, slot);
                return;
            }
        }
        // Over a bridge or through a gate each goes in its own turn (see
        // [`crate::passages`]).
        let b = self.pool[slot];
        let mouth = (0..b.len as usize)
            .find(|&k| b.cum[k] > b.tail && crate::passages::is_mouth(nav.passages(), b.track[k]));
        if let Some(k) = mouth {
            for n in 0..self.list.len() {
                let i = self.list[n] as usize;
                if self.members[i].arc + PASSAGE >= b.cum[k] {
                    self.release(regs, i);
                }
            }
            let of = &self.of;
            self.list.retain(|&i| of[i as usize] == slot as u8 + 1);
            if self.list.len() < 2 {
                self.disband(regs, slot);
                return;
            }
        }
        self.steer(slot, regs, units, nav, tick);
    }

    /// Find the brigade in `slot` its track, from the member nearest the
    /// middle of them all, and tell off its places. Those too far from
    /// the rest march alone. False when it is not to march as a brigade:
    /// there is no way, the way is short or too few are left.
    fn gather(
        &mut self,
        slot: usize,
        owner: PlayerId,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &mut Nav,
    ) -> bool {
        let mid = middle_of(self.list.iter().map(|&i| regs.position[i as usize]));
        // The body is those within reach of the middle, all within
        // reach of one of them, and so on: a big army standing together
        // is one body however wide it stands.
        let near = |a: FxVec2, b: FxVec2| {
            let d = a - b;
            d.x.abs() <= JOIN_REACH && d.y.abs() <= JOIN_REACH
        };
        let at = |i: u32| regs.position[i as usize];
        let kept = to_front(&mut self.list, |i| near(mid, at(i)));
        let kept = chain(&mut self.list, kept, |a, b| near(at(a), at(b)));
        self.keep(regs, kept);
        if kept < 2 {
            return false;
        }
        // Nor does one whose place the ground cuts off from the rest of
        // the body's (the far side of a cliff from them, a march of its
        // own to reach): the places in plain sight of the middle of them
        // all, and of each other from there, are the body's.
        if nav.has_map() {
            let centre = self.pool[slot].centre;
            let tread = self.tread(owner, regs);
            let members = &self.members;
            let end = |i: u32| members[i as usize].end;
            let mut found = to_front(&mut self.list, |i| nav.clear_line(tread, centre, end(i)));
            if found == 0 {
                // The middle itself is no ground to stand on (a building
                // the army was sent at): from the place nearest it.
                let nearest = (0..kept)
                    .min_by_key(|&k| (end(self.list[k]) - centre).length_sq_raw())
                    .unwrap_or(0);
                self.list.swap(0, nearest);
                found = 1;
            }
            let found = chain(&mut self.list, found, |a, b| {
                nav.clear_line(tread, end(a), end(b))
            });
            // (Where most are out of sight of each other the body is
            // being sent among buildings or broken ground, and nobody is
            // cut off from a body that is all together anywhere.)
            let kept = if found * 2 > kept { found } else { kept };
            self.keep(regs, kept);
        }
        let kept = self.list.len();
        if kept < 2 {
            return false;
        }
        let (mut lead, mut least) = (0, u64::MAX);
        for &i in &self.list {
            let i = i as usize;
            let d = (regs.position[i] - mid).length_sq_raw();
            if d < least {
                (lead, least) = (i, d);
            }
        }
        let b = &mut self.pool[slot];
        b.len = 0;
        b.partial = false;
        b.goal = b.centre;
        b.push(regs.position[lead]);
        if !self.extend(slot, owner, regs, units, nav) {
            return false;
        }
        let b = &mut self.pool[slot];
        if b.len < 2 || (!b.partial && b.total() < SHORT) {
            return false;
        }
        b.lead_in();
        if b.at(b.start()).1.dot(b.ahead) < BACK_ON_ITSELF {
            return false;
        }
        b.phase = Phase::Marching;
        b.speed = Fx::ZERO;
        b.halted = false;
        // The anchor starts where nobody is ahead of its place (`pack`
        // puts it there): the body forms as it moves off.
        let mut front = Fx::MIN;
        for k in 0..self.list.len() {
            let i = self.list[k] as usize;
            let b = &self.pool[slot];
            self.members[i].arc = b.project(regs.position[i], -LEFT_BEHIND, LEFT_BEHIND);
            front = front.max(self.members[i].arc);
        }
        self.pool[slot].arc = front;
        true
    }

    /// Keep the first `kept` on the list as the body, in slot order, and
    /// release the rest.
    fn keep(&mut self, regs: &mut Regiments, kept: usize) {
        for k in kept..self.list.len() {
            let i = self.list[k] as usize;
            self.release(regs, i);
        }
        self.list.truncate(kept);
        self.list.sort_unstable();
    }

    /// Search the track of the brigade in `slot` on from its end toward
    /// its goal. False when there is no way on.
    fn extend(
        &mut self,
        slot: usize,
        owner: PlayerId,
        regs: &Regiments,
        units: &[UnitStats],
        nav: &mut Nav,
    ) -> bool {
        // A wide berth, so the way keeps to ground with room for a row
        // where there is any.
        let mut berth = nav::CLEARANCE;
        for &i in &self.list {
            berth = berth.max(regs.berth(units, i as usize));
        }
        let berth = berth.saturating_mul(2).min(nav::MAX_BERTH);
        let tread = self.tread(owner, regs);
        let b = &mut self.pool[slot];
        b.drop_behind(b.tail.min(b.arc) - REACH);
        let from = b.track[b.len as usize - 1];
        let found = if nav.has_map() {
            nav.track(tread, from, b.centre, berth, &mut self.leg)
        } else {
            self.leg[0] = b.centre;
            Some((1, false))
        };
        let Some((n, partial)) = found else {
            return false;
        };
        b.partial = partial;
        for k in 0..n {
            if !b.push(self.leg[k]) {
                // No room for the rest: searched for again further on.
                b.partial = true;
                break;
            }
        }
        if b.len < 2 {
            return false;
        }
        b.goal = b.centre;
        b.set_frame();
        true
    }

    /// What the members in `self.list` walk the map as together: a way the
    /// heaviest of them can take (see [`nav::Load`]).
    fn tread(&self, owner: PlayerId, regs: &Regiments) -> PlayerId {
        let load = (self.list.iter()).map(|&i| regs.load(i as usize)).max();
        nav::tread(owner, load.unwrap_or_default())
    }

    /// Nothing while no brigade is on the march, so a match without any
    /// hashes as it did before there were brigades.
    pub(crate) fn hash_into(&self, regs: &Regiments, h: &mut StateHasher) {
        if self.live == 0 {
            return;
        }
        let vec = |h: &mut StateHasher, v: FxVec2| {
            h.i32(v.x.raw());
            h.i32(v.y.raw());
        };
        for b in &self.pool {
            h.u16(b.number);
            if b.number == 0 {
                continue;
            }
            h.u8(u8::from(b.hunt) | u8::from(b.changed) << 1 | u8::from(b.halted) << 2);
            h.u8(b.phase as u8);
            h.u8(b.alone);
            vec(h, b.goal);
            vec(h, b.centre);
            vec(h, b.ahead);
            for v in [b.pace, b.arc, b.speed, b.tail] {
                h.i32(v.raw());
            }
            h.u8(b.len);
            h.u8(u8::from(b.partial));
            for k in 0..b.len as usize {
                vec(h, b.track[k]);
                h.i32(b.cum[k].raw());
            }
        }
        for i in 0..self.of.len() {
            h.u8(self.of[i]);
            if self.of[i] == 0 {
                continue;
            }
            h.u16(self.members[i].generation);
            h.u8(self.members[i].mode as u8);
            h.u8(self.members[i].lost);
            h.u8(self.members[i].stall);
            h.u8(u8::from(self.members[i].held));
            vec(h, self.members[i].end);
            h.u32(self.members[i].facing.map_or(u32::MAX, |a| u32::from(a.0)));
            vec(h, self.members[i].set);
            for v in [
                self.members[i].ordered,
                self.members[i].paced,
                self.members[i].arc,
                self.members[i].station,
                self.members[i].side,
                self.members[i].want_station,
                self.members[i].want_side,
            ] {
                h.i32(v.raw());
            }
            h.u16(self.members[i].floor);
            h.u8(regs.step_with[i]);
            h.u16(regs.files_floor[i]);
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use gc_fixed::{Fx, FxVec2};

    use crate::scenario::{DRILL_UNITS, NORTH};
    use crate::test_util::{spawn, world};
    use crate::{Command, PlayerCommand};

    /// A regiment raised in the slot of a brigade member that died the
    /// same tick (slots are given out again at once) is of no brigade,
    /// before the next step forgets the dead one as well as after.
    #[test]
    fn a_regiment_raised_in_a_dead_members_slot_is_of_no_brigade() {
        let mut w = world(&DRILL_UNITS);
        let a = spawn(&mut w, 0, 0, 40, 100);
        let b = spawn(&mut w, 0, 0, 52, 100);
        let moves: Vec<_> = [(a, 40), (b, 52)]
            .into_iter()
            .map(|(regiment, x)| PlayerCommand {
                player: 0,
                command: Command::MoveTo {
                    regiment,
                    target: FxVec2::from_ints(x, 30),
                    facing: Some(NORTH),
                    files: 0,
                    pace: Fx::ZERO,
                    brigade: 1,
                },
            })
            .collect();
        w.tick(&moves);
        for _ in 0..10 {
            w.tick(&[]);
        }
        assert!(w.brigade(b).is_some(), "never marched in a brigade");
        let old = w.regiments.resolve(b).unwrap();
        assert!(w.brigades.steers(&w.regiments, old));
        // Killed, and another raised in its slot, before the brigades step.
        assert!(w.regiments.despawn(b));
        let stats = DRILL_UNITS[0].sanitized();
        let raised = (w.regiments)
            .spawn(0, 0, FxVec2::from_ints(52, 100), NORTH, &stats)
            .unwrap();
        let i = w.regiments.resolve(raised).unwrap();
        assert_eq!(i, old, "the slot was not given out again");
        assert!(w.brigade(raised).is_none());
        assert_eq!(w.goal(raised), None);
        assert!(w.route(raised).is_empty());
        assert!(!w.brigades.steers(&w.regiments, i));
        assert_eq!(w.brigades.of(&w.regiments, i), None);
        // Its friend still marches in the brigade.
        assert!(w.brigade(a).is_some());
    }

    /// A full brigade that lost a member, whose slot was given straight
    /// out again, has a place for the regiment raised there: the dead
    /// member's tag left on that slot does not count as one taken.
    #[test]
    fn a_full_brigade_takes_one_raised_in_a_dead_members_slot() {
        use super::{Brigades, MAX_MEMBERS};
        use crate::regiments::Regiments;
        let mut regs = Regiments::with_capacity(MAX_MEMBERS as u32);
        let mut brigades = Brigades::new(MAX_MEMBERS);
        let stats = DRILL_UNITS[0].sanitized();
        let raise = |regs: &mut Regiments, k: usize| {
            let at = FxVec2::from_ints(10 + k as i32 * 2, 100);
            let h = regs.spawn(0, 0, at, NORTH, &stats).unwrap();
            let i = regs.resolve(h).unwrap();
            regs.target[i] = Some(FxVec2::from_ints(10 + k as i32 * 2, 30));
            (h, i)
        };
        let mut last = None;
        for k in 0..MAX_MEMBERS {
            let (h, i) = raise(&mut regs, k);
            brigades.join(&mut regs, i, 1, false);
            assert!(brigades.of(&regs, i).is_some(), "the brigade filled early");
            last = Some(h);
        }
        let dead = last.unwrap();
        let old = regs.resolve(dead).unwrap();
        assert!(regs.despawn(dead));
        let (_, i) = raise(&mut regs, MAX_MEMBERS - 1);
        assert_eq!(i, old, "the slot was not given out again");
        brigades.join(&mut regs, i, 1, false);
        assert!(
            brigades.of(&regs, i).is_some(),
            "turned away from a brigade with a place free"
        );
    }

    /// A full brigade that lost a member since its last step has a place
    /// for a regiment in another slot: the dead member's tag, still on its
    /// own slot until the step forgets it, does not count as one taken.
    #[test]
    fn a_full_brigade_takes_a_joiner_once_a_member_died() {
        use super::{Brigades, MAX_MEMBERS};
        use crate::regiments::Regiments;
        let mut regs = Regiments::with_capacity(MAX_MEMBERS as u32 + 1);
        let mut brigades = Brigades::new(MAX_MEMBERS + 1);
        let stats = DRILL_UNITS[0].sanitized();
        let raise = |regs: &mut Regiments, k: usize| {
            let at = FxVec2::from_ints(10 + k as i32 * 2, 100);
            let h = regs.spawn(0, 0, at, NORTH, &stats).unwrap();
            let i = regs.resolve(h).unwrap();
            regs.target[i] = Some(FxVec2::from_ints(10 + k as i32 * 2, 30));
            (h, i)
        };
        let mut first = None;
        for k in 0..MAX_MEMBERS {
            let (h, i) = raise(&mut regs, k);
            brigades.join(&mut regs, i, 1, false);
            assert!(brigades.of(&regs, i).is_some(), "the brigade filled early");
            first.get_or_insert(h);
        }
        let (_, extra) = raise(&mut regs, MAX_MEMBERS);
        // Full: the extra one marches alone.
        brigades.join(&mut regs, extra, 1, false);
        assert!(brigades.of(&regs, extra).is_none(), "joined a full brigade");
        let dead = first.unwrap();
        let old = regs.resolve(dead).unwrap();
        assert!(regs.despawn(dead));
        assert_ne!(old, extra);
        brigades.join(&mut regs, extra, 1, false);
        assert!(
            brigades.of(&regs, extra).is_some(),
            "turned away from a brigade with a place free"
        );
    }
}
