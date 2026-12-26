//! Keeping each regiment of a brigade at its place on the march.

use gc_fixed::{Fx, FxVec2};

use crate::UnitStats;
use crate::brigades::{
    Brigades, JOIN_REACH, LEAD, LEFT_BEHIND, MAX_MEMBERS, MIN_LEAD, Mode, SIGHT,
};
use crate::combat::{Block, OPEN_GROUND};
use crate::nav::Nav;
use crate::regiments::Regiments;

/// How much faster or slower than the anchor a member goes for each tile
/// it is behind or ahead of its place, in tiles a tick.
const GAIN: Fx = Fx::from_ratio(1, 20);

/// ... as is one that has made no headway for this many ticks.
const STALLED: u8 = 100;

/// Looks in a row with nothing of the track in sight before a member
/// finds its way to it by a route of its own.
const LOST: u8 = 5;

/// A member ahead of its place folds in to its lane over the last this
/// many tiles before its place comes level.
const FUNNEL: Fx = Fx::from_int(6);

/// A member comes no nearer behind the block of the member before it in
/// its way than half the room their places leave, or half this, in
/// tiles, slowing over the last of it (by this much pace, in tiles a
/// tick, for each tile of room left).
const FOLLOW: Fx = Fx::ONE;

const FOLLOW_GAIN: Fx = Fx::from_ratio(1, 4);

/// A member coming across to its lane walks at most this many times as
/// fast as one going straight along the track.
const SLANT: Fx = Fx::from_int(2);

impl Brigades {
    /// Whether the anchor waits for member `i`, `behind` its place: not
    /// for one fighting, trapped, left far behind or making no headway.
    pub(super) fn kept_up(&self, regs: &Regiments, i: usize, behind: Fx) -> bool {
        regs.engaged[i].is_none()
            && regs.trapped_left[i] == 0
            && behind < LEFT_BEHIND
            && self.members[i].stall < STALLED
            && self.members[i].mode != Mode::Astray
    }

    /// Give each member of the brigade in `slot` the point it walks at
    /// this tick and its pace.
    pub(super) fn steer(
        &mut self,
        slot: usize,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &mut Nav,
        tick: u32,
    ) {
        let b = self.pool[slot];
        // Where each stands across the track, and its block.
        let mut stand = [(Fx::ZERO, Fx::ZERO, Fx::ZERO); MAX_MEMBERS];
        for (k, &i) in self.list.iter().enumerate() {
            let i = i as usize;
            let across = b.across(self.members[i].arc, regs.position[i]);
            let block = Block::of(regs, units, i);
            stand[k] = (across, block.half_width, block.half_depth);
        }
        for k in 0..self.list.len() {
            let i = self.list[k] as usize;
            let here = regs.position[i];
            let place = b.arc - self.members[i].station;
            let near = self.members[i].arc + MIN_LEAD;
            let full = (place + LEAD).max(near);
            let was = self.members[i].mode;
            if was == Mode::Plain {
                // Taken up: the brigade steers it from now.
                regs.set_seeks_place(i, false);
                regs.target_facing[i] = None;
            }
            // Ahead of its place (the rows are filing), it keeps to where
            // it is across the track and waits, and folds in to its lane
            // as its place comes level: not all into the lane at once,
            // on top of each other.
            let (across, half_width, half_depth) = stand[k];
            let ahead = (self.members[i].arc - place).clamp(Fx::ZERO, FUNNEL);
            let side = self.members[i].side + (across - self.members[i].side) * (ahead / FUNNEL);
            let lane = b.lane(full, side);
            if was == Mode::Plain || (tick + i as u32).is_multiple_of(SIGHT) {
                let sees = |p: FxVec2| nav.clear_line(regs.tread(i), here, p);
                let found = if sees(lane) {
                    Some(Mode::Lane)
                } else if sees(b.at(full).0) {
                    Some(Mode::Centre)
                } else if sees(b.at(near).0) {
                    Some(Mode::Short)
                } else {
                    None
                };
                match found {
                    Some(mode) => {
                        if was == Mode::Astray {
                            // Back by the track, wherever along it.
                            self.members[i].arc =
                                b.project(here, b.tail - LEFT_BEHIND, b.arc + JOIN_REACH);
                        }
                        self.members[i].mode = mode;
                        self.members[i].lost = 0;
                    }
                    None if was == Mode::Astray => {}
                    None => {
                        self.members[i].lost = self.members[i].lost.saturating_add(1);
                        if self.members[i].lost >= LOST || was == Mode::Plain {
                            // By a route of its own to where the body is
                            // (looked for afresh: its way so far led
                            // somewhere else).
                            self.members[i].mode = Mode::Astray;
                            self.members[i].set = b.at(place.clamp(b.start(), b.total())).0;
                            nav.lost(i);
                        } else if was == Mode::Lane {
                            self.members[i].mode = Mode::Centre;
                        }
                    }
                }
            }
            let target = match self.members[i].mode {
                Mode::Lane | Mode::Plain => lane,
                Mode::Centre => b.at(full).0,
                Mode::Short => b.at(near).0,
                Mode::Astray => self.members[i].set,
            };
            let behind = place - self.members[i].arc;
            let pace = if self.kept_up(regs, i, behind) {
                // So fast along the track: faster over the ground when it
                // must also come across to its lane, or it would fall
                // behind doing so and the whole body wait for it.
                let mut along = (b.speed + GAIN * behind).max(Fx::ZERO);
                // Ahead of its place in a narrows, it does not wait there
                // for its place to come up, stopping the way for all
                // behind it: it goes on through (the one before it
                // permitting) and waits beyond.
                if behind < -Fx::ONE && !nav.open_around(regs.tread(i), here, OPEN_GROUND) {
                    along = along.max(b.pace);
                }
                // The anchor in, it closes up to its place as fast as it
                // can.
                if b.arrived() {
                    along = along.max(behind);
                }
                let to = target - here;
                let (run, far) = (to.dot(b.at(self.members[i].arc).1), to.length());
                let slant = if run > Fx::ONE {
                    (far / run).min(SLANT)
                } else {
                    Fx::ONE
                };
                (along * slant).min(regs.carried(i, regs.speed[i]))
            } else {
                regs.carried(i, regs.speed[i])
            };
            // It comes no nearer behind a member in its way than they
            // march (a file held up at a ford closes up no tighter), and
            // no nearer than touching behind any other.
            let mut room = Fx::MAX;
            for (n, &j) in self.list.iter().enumerate() {
                let j = j as usize;
                let (theirs, their_width, their_depth) = stand[n];
                if self.members[j].arc > self.members[i].arc
                    && self.members[j].station < self.members[i].station
                    && (across - theirs).abs() < half_width + their_width
                {
                    let depths = half_depth + their_depth;
                    let gap = self.members[j].arc - self.members[i].arc - depths;
                    // No nearer than half the room their places leave.
                    let least = (self.members[i].station - self.members[j].station - depths)
                        .clamp(Fx::ZERO, FOLLOW)
                        / 2;
                    room = room.min(((gap - least) * FOLLOW_GAIN).max(Fx::ZERO));
                }
            }
            self.members[i].held = room < pace;
            // All of that is over the ground: the pace that goes as far.
            let pace = regs.uncarried(i, pace.min(room));
            regs.target[i] = Some(target);
            regs.pace[i] = pace;
            self.members[i].set = target;
            self.members[i].paced = pace;
        }
    }
}
