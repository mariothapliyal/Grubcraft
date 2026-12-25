//! Picking the ground: line ends against cliffs and water, high ground, a stand
//! back from a river.

use super::*;

impl Captain {
    /// While forming up or holding, every few seconds: is there better ground
    /// close by to receive the enemy on? It scores the places the line could
    /// stand within reach by cover at its ends, rise over the ground in
    /// front and, with water between the armies, keeping back from the
    /// bank, against the distance to get there; and moves the line if one
    /// is clearly better (docs/18-ai.md, "Using ground").
    pub(super) fn choose_ground(&mut self, ctx: &mut Ctx, ours: &[&Seen], fighting: &[&Seen]) {
        let view = ctx.view;
        let now = view.tick;
        let t = ctx.terrain;
        if !ctx.knobs.ground || now < self.next_ground || self.line_width <= 0.0 {
            return;
        }
        // On a beat of its own, so several AIs don't all look in one tick.
        let phase = u32::from(ctx.party) * 13 % GROUND_TICKS;
        self.next_ground = (now / GROUND_TICKS + 1) * GROUND_TICKS + phase;
        // From where the line is: on the march its place is by the enemy,
        // over the water. (A river a long way ahead is no bank to hold: it
        // marches on, and waits when it comes up to it.)
        let line = if self.posture == Posture::Advance {
            line_centre(&self.members, ours, centroid(ours))
        } else {
            self.anchor
        };
        let river = ground::crossing(t, line, self.enemy_at)
            .filter(|r| self.crossing || r.near < BANK_AHEAD);
        // Over the water it chose to cross: it waits at the next one.
        if river.is_none()
            && self.crossing
            && !self.pressing
            && self.bridgehead.is_none()
            && !ours.iter().any(|r| t.water(r.pos))
        {
            self.crossing = false;
        }
        // Come up to a river on the march: halt here and wait, with its
        // patience new.
        if river.is_some() && self.posture == Posture::Advance && !self.crossing && !self.pressing {
            self.posture = Posture::Hold;
            self.posture_since = now;
            self.standoff_since = now;
            self.anchor = t.clamp(line, 4.0);
            self.leave_cover();
        }
        if river.is_some() != self.river.is_some() && !self.crossing {
            let note = if river.is_some() {
                "Water between us: waiting for them to cross"
            } else {
                "No water between us now"
            };
            ctx.journal.note(now, note.to_string());
        }
        self.river = river;
        if river.is_none() {
            self.baiting = false;
        }
        if !matches!(self.posture, Posture::Form | Posture::Hold)
            || self.front_gap(fighting) < GROUND_GAP
        {
            return;
        }
        let mine = Force::of(view, ours.iter().copied());
        let theirs = Force::of(view, fighting.iter().copied());
        let margin = self.estimate.map_or(0.0, |e| e.margin);
        // Cover is worth more the worse the odds.
        let cover_worth = COVER * (1.0 + 2.0 * (-margin).max(0.0));
        // Behind water, out of reach of archers on the far bank if they
        // shoot better.
        let bank_back = match river {
            Some(r) if theirs.ranged > mine.ranged * 1.15 => {
                BANK_BACK.max(theirs.range - (r.far - r.near) + 3.0)
            }
            _ => BANK_BACK,
        };
        let bank_back = if self.baiting {
            bank_back.max(BAIT_BACK)
        } else {
            bank_back
        };
        let (anchor, forward, enemy_at) = (self.anchor, self.forward, self.enemy_at);
        let (width, depth, rear) = (self.line_width, self.line_depth, self.rear);
        // Where they would come out of the water: wait just behind it, to
        // fall on each regiment as it wades out.
        let wait_at = river
            .and_then(|r| ground::ford(t, anchor, forward, r, FORD_REACH))
            .map(|exit| exit - forward * (bank_back + depth * 0.5));
        let read = ctx.knobs.read_ground;
        let outshot = theirs.outshoots(&mine);
        let hill_worth = HILL * (1.0 + (-margin).max(0.0));
        let our_c = centroid(ours);
        let enemy_front = fighting
            .iter()
            .map(|f| f.pos)
            .min_by(|a, b| a.distance(our_c).total_cmp(&b.distance(our_c)))
            .unwrap_or(enemy_at);
        let score = |p: Vec2| -> Option<(f32, f32, f32)> {
            let line = Line {
                centre: p,
                forward,
                width,
                depth,
            };
            if line.footing(t, rear) < FOOTING {
                return None;
            }
            let mut s = 0.0;
            let mut side = 0.0;
            for (cover, sign) in line.cover(t).into_iter().zip([-1.0, 1.0]) {
                if let Some(k) = cover {
                    let snug = if k <= 2.0 {
                        1.0
                    } else if k <= 4.0 {
                        0.5
                    } else {
                        0.25
                    };
                    s += cover_worth * snug;
                    side += sign;
                }
            }
            let rise = line.rise(t, 12.0).clamp(0.0, 3.0);
            s += HIGH_GROUND * rise;
            // Reading the ground: high enough to fight downhill is worth a
            // great deal more than a gentle rise; and against better
            // archers, trees to catch their arrows.
            if read && line.rise(t, SLOPE_AHEAD) >= ground::DOWNHILL {
                s += hill_worth;
            }
            if read && outshot {
                s += WOODS * line.wooded(t);
            }
            if river.is_some()
                && let Some(c) = ground::crossing(t, p, enemy_at)
                && c.near < bank_back
            {
                s -= (bank_back - c.near) / 4.0;
            }
            // Out of the reach of their towers, and where ours reach the
            // enemy who comes at it.
            let ahead = p + forward * (depth * 0.5 + SLOPE_AHEAD);
            for t in &view.towers {
                if !view.hostile(ctx.party, t.owner) {
                    s += if t.covers(ahead) > 0.0 {
                        OWN_TOWER
                    } else {
                        0.0
                    };
                } else if t.covers(p) > 0.0 {
                    s -= THEIR_TOWER + t.covers(p) / TOWER_DEEP;
                }
            }
            if ctx.low_ground.is_some_and(|low| low(p)) {
                s -= UNDER_A_DAM;
            }
            let moved = p - anchor;
            s -= moved.length() / MOVE_TILES;
            // Ground we reach well before them is ours to take: going
            // forward to it costs no more than going anywhere else.
            let first = read && p.distance(enemy_front) > p.distance(our_c) + FIRST_BY;
            match wait_at {
                // Up to the ford is safe ground: they must cross to reach it.
                Some(w) => s -= p.distance(w) / 5.0,
                None if first => {}
                None => s -= moved.dot(forward).max(0.0) / FORWARD_TILES,
            }
            Some((s, side, rise))
        };
        let right = right_of(forward);
        let mut best = score(anchor).map(|(s, side, rise)| (s + STAY, anchor, side, rise));
        let mut look = |centre: Vec2, wide: f32, ahead: f32, behind: f32, step: f32| {
            let mut back = -ahead;
            while back <= behind {
                let mut across = -wide;
                while across <= wide {
                    let p = centre + right * across - forward * back;
                    if t.inside(p, 6.0)
                        && let Some((s, side, rise)) = score(p)
                        && best.is_none_or(|b| s > b.0)
                    {
                        best = Some((s, p, side, rise));
                    }
                    across += step;
                }
                back += step;
            }
            best
        };
        // A rough look around where the line stands and around the ford,
        // then a closer one around the best place found.
        let mut found = look(
            anchor,
            GROUND_ACROSS,
            GROUND_FORWARD,
            GROUND_BACK,
            GROUND_STEP,
        );
        if let Some(w) = wait_at {
            found = look(w, 8.0, 6.0, 6.0, GROUND_STEP);
        } else if read {
            // And further forward, for a hill to take before they do.
            found = look(anchor, GROUND_ACROSS, HILL_REACH, 0.0, 2.0 * GROUND_STEP);
        }
        let near = GROUND_STEP - 1.0;
        if let Some((_, p, _, _)) = found
            && p != anchor
        {
            found = look(p, near, near, near, 1.0);
        }
        let Some((_, to, side, rise)) = found else {
            return;
        };
        if to != anchor {
            self.anchor = to;
            let what = if side != 0.0 {
                format!(
                    "anchoring the {} on ground nobody crosses",
                    if side > 0.0 { "right" } else { "left" }
                )
            } else if wait_at.is_some() {
                "facing the ford".to_string()
            } else if river.is_some() {
                "standing back from the water".to_string()
            } else if ctx.low_ground.is_some_and(|low| low(anchor) && !low(to)) {
                "off the floodplain below their dam".to_string()
            } else if rise >= 0.5 {
                "the high ground".to_string()
            } else {
                "a better place".to_string()
            };
            let note = format!("Taking ground: {what}");
            // A small step to better ground for the same reason isn't news.
            if note != self.ground_note || to.distance(anchor) > GROUND_NEWS {
                ctx.journal.note(now, note.clone());
                self.ground_note = note;
            }
        }
        if side != self.covered {
            self.covered = side;
            self.relayout = true;
        }
    }

    /// Whether `f` stands beyond water the line is waiting behind, from
    /// `r`'s side of it: not to be attacked across the water.
    pub(super) fn beyond_water(&self, terrain: &Terrain, r: &Seen, f: &Seen) -> bool {
        self.river.is_some()
            && !self.crossing
            && !terrain.wet(f.pos)
            && ground::crossing(terrain, r.pos, f.pos).is_some()
    }
}

/// Behind water with nobody coming and nobody fighting for this long, a
/// Captain that reads the ground goes across after all, at a ford the
/// enemy isn't watching (seconds): two armies each waiting for the other
/// to cross would otherwise wait for ever.
pub(super) const RIVER_WAIT: f32 = 45.0;
/// Water further ahead than this isn't one it waits behind, tiles.
const BANK_AHEAD: f32 = 60.0;
/// With no ford left unwatched, it goes straight over in the end when
/// nobody has come on or fought for this long (seconds), and a side that
/// expects to lose after half as long again: rivers wind over the whole of
/// a grown map, and two armies watching each other over one would never
/// fight.
pub(super) const RIVER_TIRED: f32 = 100.0;
/// A ford is unwatched when it comes out at least this far from every
/// enemy regiment, tiles; and worth going for only if it is at most this
/// much further from the army than from the enemy (who must see us go
/// before they move).
const UNWATCHED: f32 = 30.0;
const LEAD: f32 = 20.0;
/// Drawing back to tempt the enemy across, the line stands this far back
/// from the water, tiles: far enough that the ford is no longer watched.
const BAIT_BACK: f32 = 36.0;
/// How often it looks along the bank for a ford to cross at, ticks.
pub(super) const FORD_LOOK_TICKS: u32 = 20;
/// How far along the river it looks for fords, tiles to either side.
const FORD_SCAN: f32 = 90.0;
/// Share of the army across before the bridgehead is held and the line
/// fights on from there.
const ACROSS_SHARE: f32 = 0.75;

impl Captain {
    /// Where to cross the water it waits behind: beyond the far bank of the
    /// ford least watched by the enemy, against the walk there. None if
    /// every ford comes out near them.
    /// Returns where the line will stand and where the ford comes out.
    pub(super) fn bridgehead_at(
        &self,
        ctx: &Ctx,
        ours: &[&Seen],
        fighting: &[&Seen],
    ) -> Option<(Vec2, Vec2)> {
        let t = ctx.terrain;
        let river = self.river?;
        if ctx.view.tick < self.no_ford_until {
            return None;
        }
        let our_c = centroid(ours);
        // Not by a ford the water is shutting: the crossing would be called
        // off as soon as chosen (see `hold_bridgehead`).
        let reach = self.shut_reach();
        let watched = |p: Vec2| {
            fighting
                .iter()
                .map(|f| f.pos.distance(p))
                .fold(f32::MAX, f32::min)
        };
        ground::fords(t, self.anchor, self.forward, river, FORD_SCAN)
            .into_iter()
            // Unwatched, and not much further from us than from them: we
            // get there before they can.
            .filter_map(|f| {
                let theirs = watched(f.exit);
                if theirs < UNWATCHED || theirs + LEAD < f.exit.distance(our_c) {
                    return None;
                }
                if t.ford_shut_near(f.exit, reach)
                    || self.crest_on(ctx, ours, f.exit, reach).is_some()
                {
                    return None;
                }
                let beyond = f.exit + self.forward * (self.line_depth * 0.5 + 3.0);
                let at = t.nearest_walkable(beyond, 6.0).unwrap_or(beyond);
                let score = theirs.min(60.0) - f.entry.distance(our_c) / 3.0;
                Some((score, (at, f.exit)))
            })
            .filter(|(_, (at, _))| !t.wet(*at))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, b)| b)
    }

    /// A flood its line would be caught by crossing at a ford near `p`:
    /// one it sees (see [`crate::river::Crest::seen`]) whose crest reaches
    /// a ford within [`Captain::shut_reach`] of `p` before `ours` could be
    /// over it, with [`crate::river::CREST_MARGIN`] to spare. Never for a Recruit, which
    /// only keeps off the fords the river has shut or is about to.
    pub(super) fn crest_on<'c>(
        &self,
        ctx: &Ctx<'c>,
        ours: &[&Seen],
        p: Vec2,
        reach: f32,
    ) -> Option<&'c crate::river::Crest> {
        use crate::river::{RiverUse, crossing_need, cutting};
        if ctx.knobs.river < RiverUse::Times || ctx.crests.is_empty() {
            return None;
        }
        let need = crossing_need(ours.len());
        let eyes = ours.iter().map(|r| r.pos);
        let (now, level) = (ctx.view.tick, ctx.knobs.river);
        cutting(ctx.crests, p, reach, now, need, level, eyes)
    }

    /// Behind the water, every look: a flood coming down on the fords in
    /// front of the line holds it back till the crest has passed, then it
    /// goes over on the falling water.
    pub(super) fn wait_for_crest(&mut self, ctx: &mut Ctx, ours: &[&Seen]) -> CrestWait {
        let now = ctx.view.tick;
        // A crossing of its own choosing, straight over and nobody in the
        // water yet, is called off for a flood as for a bridgehead's.
        let wading = ours.iter().any(|r| ctx.terrain.water(r.pos));
        let own_crossing = self.crossing && !self.pressing && self.bridgehead.is_none() && !wading;
        let Some(river) = self.river.filter(|_| !self.crossing || own_crossing) else {
            self.awaiting_crest = false;
            self.crest_since = None;
            return CrestWait::Clear;
        };
        // The ford the line would wade: straight ahead over the water.
        // Straight over, it wades wherever the way over leads: any ford
        // near the line.
        let line = if own_crossing {
            line_centre(&self.members, ours, centroid(ours))
        } else {
            self.anchor
        };
        let reach = (river.far + LINE_FORDS).max(self.line_width * 0.5 + LINE_FORDS);
        // The water still over a ford there holds it too, as a crest
        // does: an order into a shut ford goes nowhere.
        if ctx.knobs.river >= crate::river::RiverUse::Times
            && self.awaiting_crest
            && ctx.terrain.ford_shut_near(line, reach)
        {
            return self.hold_for_crest(now);
        }
        if let Some(c) = self.crest_on(ctx, ours, line, reach) {
            if self.tired_of_crests(now) {
                return self.hold_for_crest(now);
            }
            let note = crest_note(c, now);
            if own_crossing {
                self.call_off_crossing(ctx, ours, &note);
            } else if !self.awaiting_crest {
                ctx.journal.note(now, note);
            }
            self.awaiting_crest = true;
            return self.hold_for_crest(now);
        }
        self.crest_since = None;
        if std::mem::take(&mut self.awaiting_crest) {
            ctx.journal.note(
                now,
                "The crest has passed the ford: crossing on the falling water".to_string(),
            );
            return CrestWait::Passed;
        }
        CrestWait::Clear
    }

    /// Held by a flood for [`CREST_PATIENCE`] already: in rain that never
    /// lets up one crest follows another, and it can't wait for the last.
    fn tired_of_crests(&self, now: u32) -> bool {
        (self.crest_since).is_some_and(|s| (now - s) as f32 / TICKS > CREST_PATIENCE)
    }

    /// A flood holds it behind the water, until it is tired of waiting.
    pub(super) fn hold_for_crest(&mut self, now: u32) -> CrestWait {
        self.crest_since.get_or_insert(now);
        if self.tired_of_crests(now) {
            self.awaiting_crest = false;
            return CrestWait::Clear;
        }
        CrestWait::Hold
    }

    /// How near a bridgehead's exit a shut ford tile calls the crossing off
    /// (see [`Captain::hold_bridgehead`]): the river's width and a little,
    /// or [`SHUT_REACH`] at least.
    fn shut_reach(&self) -> f32 {
        self.river
            .map_or(FORD_REACH, |r| r.far - r.near + 4.0)
            .max(SHUT_REACH)
    }

    /// Called back on its way to a bridgehead (the attack it was sent on
    /// is over, see [`Captain::press`]): with nobody in the water or across
    /// yet it goes back to waiting where it stands, rather than wading on
    /// towards the enemy it was pulled away from; with some already in or
    /// over, it finishes the crossing rather than halting in the water.
    /// Weighed before the posture, so the line never holds in the river.
    pub(super) fn called_back(&mut self, ctx: &mut Ctx, ours: &[&Seen]) {
        if self.crossing {
            return;
        }
        let Some((b, _)) = self.bridgehead else {
            // Going straight over, with some in the river.
            self.crossing = self.river.is_some() && ours.iter().any(|r| ctx.terrain.water(r.pos));
            return;
        };
        let (wading, across) = begun(ctx.terrain, ours, b);
        if wading || across > 0 {
            self.crossing = true;
        } else {
            self.call_off_crossing(ctx, ours, "Called back from that ford: waiting again");
        }
    }

    /// The crossing to its bridgehead is off, nobody in the water yet: it
    /// halts where the line stands, waiting behind the water again unless
    /// it is sent to attack (`note` says why).
    fn call_off_crossing(&mut self, ctx: &mut Ctx, ours: &[&Seen], note: &str) {
        let t = ctx.terrain;
        self.drop_bridgehead();
        // Only a crossing it chose itself is called off: one sent to
        // attack still presses on (see `press`), or it would halt at
        // the bank for good.
        self.crossing = self.pressing;
        self.standoff_since = ctx.view.tick;
        self.posture = Posture::Hold;
        self.posture_since = ctx.view.tick;
        self.anchor = t.clamp(line_centre(&self.members, ours, centroid(ours)), 4.0);
        // The cover it read stood by the ground it was crossing to.
        self.leave_cover();
        ctx.journal.note(ctx.view.tick, note.to_string());
    }

    /// Forget the bridgehead, reached or not.
    fn drop_bridgehead(&mut self) {
        self.bridgehead = None;
        self.stop_bridgehead_clocks();
    }

    /// Time spent on something else isn't time spent waiting at it.
    pub(super) fn stop_bridgehead_clocks(&mut self) {
        self.landed_since = None;
        self.bridgehead_quiet_since = None;
    }

    /// Crossing to a bridgehead: the line's place is beyond the ford until
    /// most of the army is across, and it fights on from there.
    /// If the enemy comes to watch the ford before anyone has gone into the
    /// water, it goes back to waiting; one sent to attack (see
    /// [`Captain::press`]) holds a moment and then goes straight on.
    pub(super) fn hold_bridgehead(&mut self, ctx: &mut Ctx, ours: &[&Seen], fighting: &[&Seen]) {
        let Some((b, exit)) = self.bridgehead else {
            return;
        };
        let t = ctx.terrain;
        let (wading, across) = begun(t, ours, b);
        let watched = fighting
            .iter()
            .any(|f| f.pos.distance(exit) < UNWATCHED * 0.7);
        // A flood will reach the ford before the army is over: wait for
        // it to pass, and cross on the falling water.
        // (Sent to attack, it presses on: the shut ford below says so.)
        if !wading
            && across == 0
            && !self.pressing
            && let Some(c) = self.crest_on(ctx, ours, exit, self.shut_reach())
        {
            let note = crest_note(c, ctx.view.tick);
            self.call_off_crossing(ctx, ours, &note);
            self.awaiting_crest = true;
            return;
        }
        // The water is shutting the ford before anyone is in it: not across
        // a river that is about to cut them off.
        let shutting = t.ford_shut_near(exit, self.shut_reach());
        if (watched || shutting) && !wading && across == 0 {
            let cause = if shutting {
                "The river is rising over that ford"
            } else {
                "They have come to watch that ford"
            };
            let then = if self.pressing {
                "pressing on"
            } else {
                "waiting again"
            };
            self.call_off_crossing(ctx, ours, &format!("{cause}: {then}"));
            return;
        }
        // Most stand about the bridgehead and nobody is in the water: they
        // are over, though a loop of the river may lie between them.
        let about = self.line_width * 0.5 + LANDED;
        let near = ours.iter().filter(|r| r.pos.distance(b) < about).count();
        let landed = !wading && near * 2 >= ours.len();
        let now = ctx.view.tick;
        self.landed_since = landed.then(|| self.landed_since.unwrap_or(now));
        let settled = (self.landed_since).is_some_and(|s| (now - s) as f32 / TICKS > LANDED_WAIT);
        if settled || across as f32 >= ours.len() as f32 * ACROSS_SHARE {
            self.drop_bridgehead();
            ctx.journal.note(
                ctx.view.tick,
                "Across the water: forming up on the far bank".to_string(),
            );
            return;
        }
        // Too few ever come together there (cut off, or gone another way),
        // and the enemy may hold a bridgehead of its own and wait as well:
        // in the end it goes on towards them, over the next water without
        // looking for another. Still on the way there, it isn't waiting.
        let quiet = !wading && self.closing <= 1.0 && !ours.iter().any(|r| r.engaged);
        let off = ours.iter().map(|r| r.pos.distance(b)).sum::<f32>() / ours.len().max(1) as f32;
        self.bridgehead_quiet_since = quiet.then_some(match self.bridgehead_quiet_since {
            Some((since, was)) if off > was - NEARER => (since, was),
            _ => (now, off),
        });
        let tired = (self.bridgehead_quiet_since)
            .is_some_and(|(s, _)| (now - s) as f32 / TICKS > RIVER_TIRED);
        if tired {
            self.drop_bridgehead();
            self.no_ford_until = now + (2.0 * RIVER_TIRED * TICKS) as u32;
            // One that expects to lose has waited long enough for them.
            let losing = self.estimate.is_some_and(|e| e.margin < LOSING);
            self.fetching |= losing && !self.pressing;
            ctx.journal.note(
                now,
                "Tired of waiting at the bridgehead: going to them".to_string(),
            );
            return;
        }
        self.anchor = b;
        // Off over the water: cover found on this bank stays behind.
        self.leave_cover();
        if self.posture != Posture::Advance {
            self.posture = Posture::Advance;
            self.posture_since = ctx.view.tick;
        }
    }
}

/// How far a crossing to the bridgehead at `b` has begun: whether any of
/// `ours` is in the water (even where the minds now count it shut), and
/// how many are out of it on the far side.
fn begun(t: &Terrain, ours: &[&Seen], b: Vec2) -> (bool, usize) {
    let wading = ours.iter().any(|r| t.water(r.pos));
    let across = ours
        .iter()
        .filter(|r| !t.water(r.pos) && ground::crossing(t, r.pos, b).is_none())
        .count();
    (wading, across)
}

/// How far beyond the water, or either end of its line, it watches the
/// fords for a flood when it crosses straight over, tiles.
const LINE_FORDS: f32 = 24.0;
/// What a look behind the water for a crest comes to (see
/// [`Captain::wait_for_crest`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CrestWait {
    /// No crest in the way.
    Clear,
    /// A crest is coming down on the fords, or the water is still over
    /// them: it holds.
    Hold,
    /// The crest it waited for has passed: it crosses on the falling
    /// water, without waiting out its patience again.
    Passed,
}

/// The journal's line for waiting for crest `c` at tick `now`.
fn crest_note(c: &crate::river::Crest, now: u32) -> String {
    let flood = crate::river::flood_name(c.band, true);
    match c.seconds_to(now) {
        0 => format!("{flood} is over the ford: waiting for the water to fall"),
        s => format!("{flood} reaches the ford in {s} s: waiting for the crest to pass"),
    }
}

/// How long floods hold it behind the water at most, seconds: longer than
/// a crest takes to pass.
const CREST_PATIENCE: f32 = 90.0;
/// A regiment this far beyond the line's ends has landed, tiles; and with
/// most landed and nobody in the water for this long, seconds, the
/// crossing is done.
const LANDED: f32 = 10.0;
const LANDED_WAIT: f32 = 30.0;
/// An army this much nearer its bridgehead, tiles, is still on its way.
const NEARER: f32 = 2.0;

/// The least distance from where a crossing comes out that a shut ford
/// calls it off, tiles: the river can be wider at the ford than where the
/// line faces it.
const SHUT_REACH: f32 = 12.0;

/// Tiles in front of a line whose ground the other side will stand on to
/// fight it.
const SLOPE_AHEAD: f32 = 6.0;
/// What standing high enough to fight downhill is worth, before odds (a
/// covered end of the line is worth 1).
const HILL: f32 = 0.8;
/// How far forward it looks for a hill to take, tiles; and how much nearer
/// us than the nearest enemy a place must be to be ours to take.
const HILL_REACH: f32 = 40.0;
const FIRST_BY: f32 = 15.0;
/// What a stand is worth for each tower of its own side that reaches the
/// enemy in front of it, and costs for each of theirs that reaches it: a
/// point more for every this many tiles inside its reach, so a line far in
/// draws out of it step by step.
const OWN_TOWER: f32 = 0.7;
const THEIR_TOWER: f32 = 1.0;
const TOWER_DEEP: f32 = 6.0;
/// What a line wholly in a wood is worth against better archers.
const WOODS: f32 = 0.8;

impl Captain {
    /// The line standing at `centre`.
    fn line_at(&self, centre: Vec2) -> Line {
        Line {
            centre,
            forward: self.forward,
            width: self.line_width,
            depth: self.line_depth,
        }
    }

    /// Who will fight downhill where the lines meet (Captains that read the
    /// ground only): Greater us, Less them, Equal neither. They meet at our line when
    /// the enemy is coming on, and at theirs otherwise (we would have to go
    /// to them). The side standing [`ground::DOWNHILL`] above the ground in
    /// front of it fights downhill.
    pub(super) fn slope(&self, ctx: &Ctx, fighting: &[&Seen]) -> Ordering {
        if !ctx.knobs.read_ground || fighting.is_empty() {
            return Ordering::Equal;
        }
        let t = ctx.terrain;
        let (line, ahead, ours) = if self.closing > 1.0 {
            (self.anchor, self.forward, true)
        } else {
            let theirs: Vec<&Seen> = fighting
                .iter()
                .copied()
                .filter(|f| self.counts_against(f.owner))
                .collect();
            if theirs.is_empty() {
                return Ordering::Equal;
            }
            (centroid(&theirs), -self.forward, false)
        };
        let rise = t.height(line) - t.height(line + ahead * SLOPE_AHEAD);
        let higher = if rise >= ground::DOWNHILL {
            Ordering::Greater
        } else if rise <= -ground::DOWNHILL {
            Ordering::Less
        } else {
            Ordering::Equal
        };
        if ours { higher } else { higher.reverse() }
    }
}

/// Share of the line in a wood from which it counts as sheltered.
const SHELTER: f32 = 0.5;

impl Captain {
    /// Whether the line stands mostly in a wood, where better archers
    /// can't shoot it to pieces.
    pub(super) fn sheltered(&self, ctx: &Ctx) -> bool {
        self.line_at(self.anchor).wooded(ctx.terrain) >= SHELTER
    }
}
