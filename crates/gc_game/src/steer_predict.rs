//! Where the first-person eye is while the sim is still catching up with
//! your keys (docs/46, section 5).
//!
//! Visual only: nothing here reads or writes sim state, and the hero's real
//! position is whatever the sim says. The client keeps the `Steer`s it has
//! sent that no played turn has yet carried (acknowledged by their `seq`),
//! replays them from the authoritative position through a small pace and
//! walkability model, and the eye follows that. The replay covers the span
//! the sim is behind by (the measured send-to-play lag), so a steady walk
//! under lag stays smooth when an ack arrives.
//!
//! Every time here is sim time (seconds of played ticks), so a pause, a
//! hold, a stalled host and the sandbox speed freeze or scale the eye with
//! the sim. The difference between the
//! eye and the replay is eased away at a fixed rate, so a sim that
//! disagrees (a blow that shoved the hero, ground the model did not know)
//! pulls the view home without a jerk, and snaps it only for a long gap or
//! a teleport such as the Ronin dash.

use std::collections::VecDeque;

use gc_sim::RegimentHandle;
use gc_sim::steering::Gait;
use glam::Vec2;

/// The error eases away at this many times a second, and at twice that in
/// melee contact (where the sim shoves the hero about more).
pub const EASE_RATE: f32 = 6.0;
pub const EASE_RATE_CONTACT: f32 = 12.0;
/// An error beyond this many tiles snaps instead of easing.
pub const SNAP_TILES: f32 = 2.0;
/// An authoritative position that moves further than this between two
/// frames is a teleport: the eye goes with it.
pub const TELEPORT_TILES: f32 = 3.0;
/// After the hero casts a blink (the Ronin's Iaijutsu Dash, the Devourer's
/// Burrow Charge), for this long (seconds: the cast's trip to the sim and
/// the turn that plays it) a jump of more than [`BLINK_TILES`] is the blink,
/// however short the aimed line was. A dash aimed two tiles ahead is under
/// [`TELEPORT_TILES`] and would otherwise be eased as if it were a walk.
pub const BLINK_WINDOW: f32 = 2.0;
pub const BLINK_TILES: f32 = 0.8;
/// With nothing in flight the eye follows the drawn hero and loses any
/// leftover offset at this rate.
const SETTLE_RATE: f32 = 12.0;

/// The model's paces, as the sim's (docs/46, 6.2 and 6.4), in percent.
const SIDE_PERCENT: f32 = 0.75;
const BACK_PERCENT: f32 = 0.6;
const SPRINT: f32 = 1.5;
const CONTACT: f32 = 0.6;
const GUARD: f32 = 0.5;
/// A dodge: 2.5 tiles in 6 ticks, then 2 s before the next.
pub const DODGE_TILES: f32 = 2.5;
pub const DODGE_SECS: f32 = 0.3;
pub const DODGE_COOLDOWN_SECS: f32 = 2.0;
/// How much of each new send-to-play lag sample the estimate takes.
const LAG_BLEND: f32 = 0.3;
/// A lag sample beyond this (seconds) is a stall, not a lag.
const LAG_MAX: f32 = 2.0;
/// The model walks in steps no longer than this, so it cannot jump a wall.
const SUBSTEP: f32 = 0.2;

/// One steer, as sent.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Steer {
    seq: u8,
    /// When it was sent, in seconds on the caller's clock.
    at: f32,
    heading: f32,
    face: f32,
    gait: Gait,
}

/// What the caller knows each frame.
pub struct Frame<'a> {
    /// Seconds since the last frame.
    pub dt: f32,
    /// Seconds on the caller's clock (the one `sent` was told).
    pub now: f32,
    /// Where the sim's hero is drawn this frame.
    pub auth: Vec2,
    /// The hero's full pace, tiles a second.
    pub pace: f32,
    /// In melee contact (the sim's 60% pace and the faster easing).
    pub contact: bool,
    /// The guard is up (50% pace).
    pub guard: bool,
    /// The sim refuses the legs (held fast, stunned, cocooned, guard
    /// broken): the eye stays where the sim has the hero, whatever the keys
    /// ask and whatever steers are still in flight.
    pub locked: bool,
    /// What the keys ask for right now: heading and facing in radians and
    /// the gait. `None` for a hero not being walked by hand.
    pub live: Option<(f32, f32, Gait)>,
    /// Whether a regiment of the hero's may stand at a point.
    pub walkable: &'a dyn Fn(Vec2) -> bool,
}

/// The predictor.
#[derive(Clone, Debug, Default)]
pub struct Predictor {
    /// Steers a played turn has carried, newest last: the sim is still
    /// walking the last of them while the unacknowledged ones are in
    /// flight. Kept only as far back as the replay reaches.
    acked: VecDeque<Steer>,
    unacked: VecDeque<Steer>,
    /// How long a steer takes from being sent to being played, smoothed.
    lag: Option<f32>,
    /// The hero this predictor follows.
    hero: Option<RegimentHandle>,
    /// A dodge cannot be predicted again before this time.
    dodge_ready: f32,
    shown: Option<Vec2>,
    /// The eye minus the drawn hero, kept while nothing is in flight so a
    /// correction leaves smoothly.
    offset: Vec2,
    last_auth: Option<Vec2>,
    /// A blink is expected until this time (see [`BLINK_WINDOW`]).
    blink_until: f32,
}

/// Whether ability `name` moves its hero in one jump (the sim's `blink`).
pub fn is_blink(name: &str) -> bool {
    matches!(name, "Iaijutsu Dash" | "Burrow Charge")
}

/// `a` is at or before `b` in a sequence that wraps at 256.
fn at_or_before(a: u8, b: u8) -> bool {
    b.wrapping_sub(a) < 128
}

impl Predictor {
    pub fn new() -> Predictor {
        Predictor::default()
    }

    /// The hero has just cast a blink at `now`: the next jump of the drawn
    /// hero is taken whole.
    pub fn blink(&mut self, now: f32) {
        self.blink_until = now + BLINK_WINDOW;
    }

    /// Forget everything (first person was left, or the hero changed).
    pub fn reset(&mut self) {
        *self = Predictor::default();
    }

    /// Follow `hero`: a different one than before starts afresh.
    pub fn follow(&mut self, hero: RegimentHandle) {
        if self.hero != Some(hero) {
            self.reset();
            self.hero = Some(hero);
        }
    }

    /// A `Steer` went out. `can_dodge` is whether a dodge would be
    /// allowed (enough stamina and the sim's cooldown over), so a refused
    /// one is not walked in the model.
    pub fn sent(
        &mut self,
        now: f32,
        seq: u8,
        heading: f32,
        face: f32,
        gait: Gait,
        can_dodge: bool,
    ) {
        let mut gait = gait;
        if gait == Gait::Dodge {
            if can_dodge && now >= self.dodge_ready {
                self.dodge_ready = now + DODGE_COOLDOWN_SECS;
            } else {
                // Refused: it is a steer that stands still.
                gait = Gait::Stop;
            }
        }
        self.unacked.push_back(Steer {
            seq,
            at: now,
            heading,
            face,
            gait,
        });
    }

    /// A played turn carried the steer `seq` (the highest of ours in it) at
    /// `now`: it and every one sent before it are played. How long that one
    /// took to arrive is the lag the replay has to cover.
    pub fn ack(&mut self, now: f32, seq: u8) {
        let mut newest = None;
        while self
            .unacked
            .front()
            .is_some_and(|s| at_or_before(s.seq, seq))
        {
            let s = self.unacked.pop_front().expect("checked");
            newest = Some(s.at);
            self.acked.push_back(s);
        }
        if let Some(at) = newest {
            let sample = (now - at).clamp(0.0, LAG_MAX);
            self.lag = Some(match self.lag {
                Some(l) => l + (sample - l) * LAG_BLEND,
                None => sample,
            });
        }
    }

    /// Forget the played steers the replay no longer reaches back to.
    fn prune(&mut self, now: f32) {
        let from = now - self.lag.unwrap_or(0.0);
        while self.acked.len() >= 2 && self.acked[1].at <= from {
            self.acked.pop_front();
        }
    }

    /// How many steers are in flight.
    #[cfg(test)]
    pub fn in_flight(&self) -> usize {
        self.unacked.len()
    }

    /// The pace multiplier of walking along `heading` with the body facing
    /// `face`: 100% within 45 degrees of it, 75% sideways, 60% backwards.
    pub fn direction_factor(heading: f32, face: f32) -> f32 {
        let d = (heading - face).rem_euclid(std::f32::consts::TAU);
        let d = d.min(std::f32::consts::TAU - d);
        if d <= std::f32::consts::FRAC_PI_4 {
            1.0
        } else if d <= 3.0 * std::f32::consts::FRAC_PI_4 {
            SIDE_PERCENT
        } else {
            BACK_PERCENT
        }
    }

    /// Tiles a second for one steer.
    fn speed(f: &Frame, heading: f32, face: f32, gait: Gait) -> f32 {
        let mut v = f.pace * Self::direction_factor(heading, face);
        match gait {
            // Sprint is refused in contact.
            Gait::Sprint if !f.contact => v *= SPRINT,
            Gait::Stop | Gait::Dodge => return 0.0,
            _ => {}
        }
        if f.contact {
            v *= CONTACT;
        }
        if f.guard {
            v *= GUARD;
        }
        v
    }

    /// Move `from` by `distance` tiles along `heading`, in short steps,
    /// sliding along a blocked axis and stopping at a wall.
    fn walk(f: &Frame, from: Vec2, heading: f32, distance: f32) -> Vec2 {
        let dir = Vec2::from_angle(heading);
        let mut p = from;
        let mut left = distance.max(0.0);
        while left > 1e-4 {
            let step = left.min(SUBSTEP);
            left -= step;
            let delta = dir * step;
            let next = p + delta;
            if (f.walkable)(next) {
                p = next;
            } else if delta.x != 0.0 && (f.walkable)(p + Vec2::new(delta.x, 0.0)) {
                p.x += delta.x;
            } else if delta.y != 0.0 && (f.walkable)(p + Vec2::new(0.0, delta.y)) {
                p.y += delta.y;
            } else {
                break;
            }
        }
        p
    }

    /// The authoritative position with what the sim has yet to play
    /// replayed on it: every steer's effect over the last `lag` seconds
    /// (before any ack is known, from the oldest steer in flight).
    fn replay(&self, f: &Frame) -> Vec2 {
        let from = match (self.lag, self.unacked.front()) {
            (Some(l), _) => f.now - l,
            (None, Some(s)) => s.at,
            (None, None) => f.now,
        };
        let steers: Vec<&Steer> = self.acked.iter().chain(self.unacked.iter()).collect();
        let mut p = f.auth;
        // A dodge is the legs' whole business for its 0.3 s, whatever
        // steers follow it.
        let mut busy_until = f32::MIN;
        for (i, s) in steers.iter().enumerate() {
            let end = steers.get(i + 1).map_or(f.now, |n| n.at);
            if s.gait == Gait::Dodge {
                let (a, b) = (s.at.max(from), (s.at + DODGE_SECS).min(f.now));
                busy_until = s.at + DODGE_SECS;
                if b > a {
                    p = Self::walk(f, p, s.heading, DODGE_TILES * (b - a) / DODGE_SECS);
                }
                continue;
            }
            let a = s.at.max(from).max(busy_until);
            if end > a {
                let v = Self::speed(f, s.heading, s.face, s.gait);
                p = Self::walk(f, p, s.heading, v * (end - a));
            }
        }
        p
    }

    /// Work out where the eye is this frame.
    pub fn frame(&mut self, f: &Frame) -> Vec2 {
        self.prune(f.now);
        let ease = |rate: f32| 1.0 - (-f.dt.max(0.0) * rate).exp();
        let jump = self.last_auth.map_or(0.0, |last| last.distance(f.auth));
        let teleported = jump > TELEPORT_TILES || (f.now < self.blink_until && jump > BLINK_TILES);
        if teleported {
            self.blink_until = f32::MIN;
        }
        self.last_auth = Some(f.auth);
        let walking = f
            .live
            .is_some_and(|(_, _, gait)| matches!(gait, Gait::Walk | Gait::Sprint));
        let shown = if teleported {
            self.offset = Vec2::ZERO;
            f.auth
        } else if f.locked || (self.unacked.is_empty() && !walking) {
            // Nothing in flight: the eye is the drawn hero, and what was
            // left of an earlier correction fades.
            self.offset *= (-f.dt.max(0.0) * SETTLE_RATE).exp();
            f.auth + self.offset
        } else {
            let target = self.replay(f);
            let mut p = self.shown.unwrap_or(f.auth + self.offset);
            if let Some((heading, face, gait)) = f.live {
                let v = Self::speed(f, heading, face, gait);
                p = Self::walk(f, p, heading, v * f.dt.max(0.0));
            }
            let err = target - p;
            if err.length() > SNAP_TILES {
                p = target;
            } else {
                let rate = if f.contact {
                    EASE_RATE_CONTACT
                } else {
                    EASE_RATE
                };
                p += err * ease(rate);
            }
            self.offset = p - f.auth;
            p
        };
        self.shown = Some(shown);
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(_: Vec2) -> bool {
        true
    }

    fn frame<'a>(
        dt: f32,
        now: f32,
        auth: Vec2,
        live: Option<(f32, f32, Gait)>,
        walkable: &'a dyn Fn(Vec2) -> bool,
    ) -> Frame<'a> {
        Frame {
            dt,
            now,
            auth,
            pace: 3.0,
            contact: false,
            guard: false,
            locked: false,
            live,
            walkable,
        }
    }

    #[test]
    fn acks_drop_that_seq_and_everything_before_it() {
        let mut p = Predictor::new();
        for seq in 1..=5 {
            p.sent(f32::from(seq), seq, 0.0, 0.0, Gait::Walk, true);
        }
        p.ack(0.0, 3);
        assert_eq!(p.in_flight(), 2);
        // A coalesced pair: acking 5 clears 4 as well.
        p.ack(0.0, 5);
        assert_eq!(p.in_flight(), 0);
        // Acking something already gone does nothing.
        p.ack(0.0, 2);
        assert_eq!(p.in_flight(), 0);
    }

    #[test]
    fn acks_are_right_across_the_wrap() {
        let mut p = Predictor::new();
        for seq in [254u8, 255, 0, 1, 2] {
            p.sent(0.0, seq, 0.0, 0.0, Gait::Walk, true);
        }
        p.ack(0.0, 0);
        assert_eq!(p.in_flight(), 2, "1 and 2 remain");
        // An old ack (254) after the wrap drops nothing.
        p.ack(0.0, 254);
        assert_eq!(p.in_flight(), 2);
    }

    #[test]
    fn replay_walks_the_unacked_steers_from_the_auth_position() {
        let mut p = Predictor::new();
        p.sent(0.0, 1, 0.0, 0.0, Gait::Walk, true);
        // 0.5 s at 3 tiles a second, along +x.
        let at = p.replay(&frame(0.0, 0.5, Vec2::new(10.0, 4.0), None, &open));
        assert!((at - Vec2::new(11.5, 4.0)).length() < 0.01, "{at:?}");
        // A later steer turns it: 0.5 s east then 0.5 s south.
        let mut p = Predictor::new();
        p.sent(0.0, 1, 0.0, 0.0, Gait::Walk, true);
        p.sent(0.5, 2, std::f32::consts::FRAC_PI_2, 0.0, Gait::Walk, true);
        // Facing east, walking south is sideways: 75%.
        let at = p.replay(&frame(0.0, 1.0, Vec2::ZERO, None, &open));
        assert!((at - Vec2::new(1.5, 1.125)).length() < 0.01, "{at:?}");
    }

    #[test]
    fn paces_are_the_sims_ratios() {
        let w: &dyn Fn(Vec2) -> bool = &open;
        let f = frame(0.0, 0.0, Vec2::ZERO, None, w);
        let v = |h: f32, g: Gait| Predictor::speed(&f, h, 0.0, g);
        assert!((v(0.0, Gait::Walk) - 3.0).abs() < 1e-4);
        assert!((v(std::f32::consts::FRAC_PI_2, Gait::Walk) - 2.25).abs() < 1e-4);
        assert!((v(std::f32::consts::PI, Gait::Walk) - 1.8).abs() < 1e-4);
        assert!((v(0.0, Gait::Sprint) - 4.5).abs() < 1e-4);
        assert_eq!(v(0.0, Gait::Stop), 0.0);
        let mut c = frame(0.0, 0.0, Vec2::ZERO, None, w);
        c.contact = true;
        // Contact: 60%, and no sprint.
        assert!((Predictor::speed(&c, 0.0, 0.0, Gait::Walk) - 1.8).abs() < 1e-4);
        assert!((Predictor::speed(&c, 0.0, 0.0, Gait::Sprint) - 1.8).abs() < 1e-4);
        c.contact = false;
        c.guard = true;
        assert!((Predictor::speed(&c, 0.0, 0.0, Gait::Walk) - 1.5).abs() < 1e-4);
    }

    #[test]
    fn a_wall_stops_the_model_and_a_wall_along_one_axis_slides() {
        let wall = |p: Vec2| p.x < 5.0;
        let w: &dyn Fn(Vec2) -> bool = &wall;
        let f = frame(0.0, 0.0, Vec2::ZERO, None, w);
        let at = Predictor::walk(&f, Vec2::new(4.0, 0.0), 0.0, 3.0);
        assert!(at.x < 5.0 && at.x > 4.7, "{at:?}");
        // Diagonal into the wall: x is stopped, y carries on.
        let at = Predictor::walk(&f, Vec2::new(4.9, 0.0), std::f32::consts::FRAC_PI_4, 2.0);
        assert!(at.x < 5.0 && at.y > 1.0, "{at:?}");
    }

    #[test]
    fn a_dodge_is_two_and_a_half_tiles_once_and_a_refused_one_is_not_walked() {
        let mut p = Predictor::new();
        p.sent(0.0, 1, 0.0, 0.0, Gait::Dodge, true);
        let at = p.replay(&frame(0.0, 5.0, Vec2::ZERO, None, &open));
        assert!((at.x - 2.5).abs() < 0.01, "{at:?}");
        // The ordinary steer that follows a tick later does not cut it short.
        let mut n = Predictor::new();
        n.sent(0.0, 1, 0.0, 0.0, Gait::Dodge, true);
        n.sent(0.05, 2, 0.0, 0.0, Gait::Stop, true);
        let at = n.replay(&frame(0.0, 5.0, Vec2::ZERO, None, &open));
        assert!((at.x - 2.5).abs() < 0.01, "{at:?}");
        // Nor does a walk: the legs only start walking when the dodge is done.
        let mut w = Predictor::new();
        w.sent(0.0, 1, 0.0, 0.0, Gait::Dodge, true);
        w.sent(0.05, 2, 0.0, 0.0, Gait::Walk, true);
        let at = w.replay(&frame(0.0, 1.0, Vec2::ZERO, None, &open));
        assert!((at.x - (2.5 + 3.0 * 0.7)).abs() < 0.01, "{at:?}");
        // A second inside the cooldown, or without stamina, does not move.
        let mut q = Predictor::new();
        q.sent(0.0, 1, 0.0, 0.0, Gait::Dodge, true);
        q.sent(1.0, 2, 0.0, 0.0, Gait::Dodge, true);
        let at = q.replay(&frame(0.0, 5.0, Vec2::ZERO, None, &open));
        assert!((at.x - 2.5).abs() < 0.01, "{at:?}");
        let mut r = Predictor::new();
        r.sent(0.0, 1, 0.0, 0.0, Gait::Dodge, false);
        assert_eq!(
            r.replay(&frame(0.0, 5.0, Vec2::ZERO, None, &open)),
            Vec2::ZERO
        );
    }

    #[test]
    fn at_rest_the_eye_is_exactly_the_drawn_hero() {
        let mut p = Predictor::new();
        for i in 0..20 {
            let auth = Vec2::new(i as f32 * 0.1, 3.0);
            let eye = p.frame(&frame(1.0 / 60.0, i as f32 / 60.0, auth, None, &open));
            assert_eq!(eye, auth);
        }
    }

    #[test]
    fn a_locked_hero_is_not_walked_whatever_the_keys_and_steers_say() {
        let mut p = Predictor::new();
        let live = Some((0.0, 0.0, Gait::Walk));
        p.sent(0.0, 1, 0.0, 0.0, Gait::Walk, true);
        p.sent(0.1, 2, 0.0, 0.0, Gait::Dodge, true);
        let mut t = 0.0;
        for _ in 0..30 {
            t += 1.0 / 60.0;
            let mut f = frame(1.0 / 60.0, t, Vec2::new(2.0, 1.0), live, &open);
            f.locked = true;
            // The sim keeps the hero where it is: so does the eye.
            assert_eq!(p.frame(&f), Vec2::new(2.0, 1.0), "t {t}");
        }
    }

    #[test]
    fn walking_leads_the_authoritative_hero_by_what_is_in_flight() {
        let mut p = Predictor::new();
        let live = Some((0.0, 0.0, Gait::Walk));
        // The key goes down; the sim has heard nothing yet (a 150 ms lag),
        // so the auth hero is still at the origin.
        p.sent(0.0, 1, 0.0, 0.0, Gait::Walk, true);
        let mut eye = Vec2::ZERO;
        let mut t = 0.0;
        while t < 0.15 {
            t += 1.0 / 60.0;
            eye = p.frame(&frame(1.0 / 60.0, t, Vec2::ZERO, live, &open));
        }
        assert!(eye.x > 0.4, "the eye moved at once ({eye:?})");
        assert!((eye.x - 3.0 * t).abs() < 0.1);
    }

    #[test]
    fn a_wall_the_model_missed_pulls_the_eye_back_smoothly_not_snapped() {
        let mut p = Predictor::new();
        let w: &dyn Fn(Vec2) -> bool = &open;
        // The sim has heard the steer but the real hero is held by a wall
        // the model does not know about, so it stays put.
        p.sent(0.0, 1, 0.0, 0.0, Gait::Walk, true);
        p.ack(0.016, 1);
        let live = Some((0.0, 0.0, Gait::Walk));
        let mut t = 0.0;
        let mut last = Vec2::ZERO;
        let mut worst_step: f32 = 0.0;
        while t < 1.0 {
            t += 1.0 / 60.0;
            let eye = p.frame(&frame(1.0 / 60.0, t, Vec2::ZERO, live, w));
            worst_step = worst_step.max((eye - last).length());
            last = eye;
        }
        // The eye leads by about pace over rate (0.5 tiles), never snaps.
        assert!(last.x > 0.3 && last.x < 0.7, "{last:?}");
        assert!(worst_step < 0.1, "{worst_step}");
        // Keys up: nothing in flight, the hero still at 0, the eye comes home.
        let mut eyes = Vec::new();
        for _ in 0..90 {
            t += 1.0 / 60.0;
            eyes.push(p.frame(&frame(1.0 / 60.0, t, Vec2::ZERO, None, w)).x);
        }
        assert!(eyes[0] > 0.3, "still out ahead at first");
        assert!(eyes.windows(2).all(|w| w[1] <= w[0] + 1e-5), "monotonic");
        assert!(*eyes.last().unwrap() < 0.01, "home in 1.5 s");
        assert!(
            eyes.windows(2).all(|w| (w[0] - w[1]).abs() < 0.1),
            "no snap on the way"
        );
    }

    #[test]
    fn contact_eases_twice_as_fast() {
        let run = |contact: bool| {
            let mut p = Predictor::new();
            p.shown = Some(Vec2::new(1.0, 0.0));
            p.sent(0.0, 1, 0.0, 0.0, Gait::Stop, true);
            let mut f = frame(0.1, 0.0, Vec2::ZERO, None, &open);
            f.contact = contact;
            p.frame(&f).x
        };
        // One 0.1 s frame: the leftover error of 1.0 shrinks by e^-0.6 or
        // e^-1.2.
        assert!((run(false) - (-0.6f32).exp()).abs() < 0.01);
        assert!((run(true) - (-1.2f32).exp()).abs() < 0.01);
    }

    #[test]
    fn a_long_gap_and_a_teleport_snap() {
        let mut p = Predictor::new();
        // The model says 6 tiles ahead and the sim says 0: beyond the snap.
        p.sent(0.0, 1, 0.0, 0.0, Gait::Walk, true);
        p.frame(&frame(0.0, 0.0, Vec2::ZERO, None, &open));
        let eye = p.frame(&frame(0.016, 2.0, Vec2::ZERO, None, &open));
        assert!((eye.x - 6.0).abs() < 0.1, "snapped to the replay ({eye:?})");
        // A dash: the drawn hero is suddenly 9 tiles away; the eye goes with
        // it, with no offset left over.
        let mut q = Predictor::new();
        q.frame(&frame(0.016, 0.0, Vec2::ZERO, None, &open));
        let away = Vec2::new(9.0, 2.0);
        assert_eq!(q.frame(&frame(0.016, 0.016, away, None, &open)), away);
        assert_eq!(q.frame(&frame(0.016, 0.032, away, None, &open)), away);
    }

    #[test]
    fn a_dash_during_a_walk_snaps_too() {
        let mut p = Predictor::new();
        let live = Some((0.0, 0.0, Gait::Walk));
        p.sent(0.0, 1, 0.0, 0.0, Gait::Walk, true);
        p.frame(&frame(0.016, 0.016, Vec2::new(0.1, 0.0), live, &open));
        p.ack(0.016, 1);
        let away = Vec2::new(12.0, 0.0);
        let eye = p.frame(&frame(0.016, 0.032, away, live, &open));
        assert_eq!(eye, away);
    }

    #[test]
    fn a_short_dash_is_eased_unless_it_was_cast_and_then_it_snaps() {
        // A dash aimed 2.5 tiles ahead jumps under TELEPORT_TILES.
        let hop = |blink: bool, dist: f32| {
            let mut p = Predictor::new();
            p.frame(&frame(0.016, 1.0, Vec2::ZERO, None, &open));
            // Walking, with a steer in flight, so the eye is predicted.
            let live = Some((0.0, 0.0, Gait::Walk));
            p.sent(1.0, 1, 0.0, 0.0, Gait::Walk, true);
            if blink {
                p.blink(1.0);
            }
            let at = Vec2::new(dist, 0.0);
            let eye = p.frame(&frame(0.016, 1.016, at, live, &open));
            (eye.x - at.x).abs()
        };
        // Cast: the eye is at the drawn hero (give or take the steer in
        // flight), whatever the length of the line.
        for d in [1.0, 2.5, 8.0] {
            assert!(hop(true, d) < 0.2, "blink {d}");
        }
        // Not cast, a 1-tile jump is eased: the eye is still behind it.
        assert!(hop(false, 1.0) > 0.3);
        // The Dash's whole range snaps either way.
        assert!(hop(false, 10.0) < 0.2);
    }

    #[test]
    fn a_blink_is_taken_once_and_lapses() {
        let mut p = Predictor::new();
        p.frame(&frame(0.016, 0.0, Vec2::ZERO, None, &open));
        p.blink(0.0);
        let a = Vec2::new(1.5, 0.0);
        assert_eq!(p.frame(&frame(0.016, 0.5, a, None, &open)), a);
        // The window is spent by the first jump: a second small one is not
        // taken whole (here with nothing in flight the eye is auth plus a
        // fading offset, so it still lands on the drawn hero, never beyond).
        let b = Vec2::new(3.0, 0.0);
        let eye = p.frame(&frame(0.016, 0.6, b, None, &open));
        assert!((eye - b).length() < 0.01);
        // A blink never cast within the window does not linger.
        let mut q = Predictor::new();
        q.frame(&frame(0.016, 0.0, Vec2::ZERO, None, &open));
        q.blink(0.0);
        let far = Vec2::new(1.0, 0.0);
        let eye = q.frame(&frame(0.016, BLINK_WINDOW + 1.0, far, None, &open));
        assert!((eye - far).length() < 0.01);
    }

    #[test]
    fn only_the_two_jumping_abilities_blink() {
        assert!(is_blink("Iaijutsu Dash"));
        assert!(is_blink("Burrow Charge"));
        assert!(!is_blink("Kitsune Storm"));
    }

    #[test]
    fn reset_forgets_the_flight() {
        let mut p = Predictor::new();
        p.sent(0.0, 1, 0.0, 0.0, Gait::Walk, true);
        p.frame(&frame(0.016, 0.5, Vec2::ZERO, None, &open));
        p.reset();
        assert_eq!(p.in_flight(), 0);
        let at = Vec2::new(4.0, 4.0);
        assert_eq!(p.frame(&frame(0.016, 1.0, at, None, &open)), at);
    }

    /// A steady walk against a sim `one_way` seconds behind each way: the
    /// client sends a steer every 4 ticks, the sim hears it a one way later
    /// and the ack comes back with the played turn. Returns the eye's error
    /// against the lag-free walk and its worst frame-to-frame jerk, both
    /// after the first second.
    fn lagged_walk(one_way: f32) -> (f32, f32) {
        let lag = one_way * 2.0;
        let dt = 1.0 / 60.0;
        let live = Some((0.0, 0.0, Gait::Walk));
        let mut p = Predictor::new();
        let (mut sent, mut next_send) = (0u8, 0.0f32);
        let mut acks: Vec<(f32, u8)> = Vec::new();
        let (mut eye_was, mut worst_err, mut worst_jerk) = (0.0f32, 0.0f32, 0.0f32);
        for frame_no in 1..=360 {
            let t = frame_no as f32 * dt;
            while next_send <= t {
                sent += 1;
                p.sent(next_send, sent, 0.0, 0.0, Gait::Walk, true);
                acks.push((next_send + lag, sent));
                next_send += 0.2;
            }
            while let Some(&(at, seq)) = acks.first()
                && at <= t
            {
                p.ack(t, seq);
                acks.remove(0);
            }
            // The sim hero starts walking when the first steer is played.
            let auth = Vec2::new(3.0 * (t - lag).max(0.0), 0.0);
            let eye = p.frame(&frame(dt, t, auth, live, &open)).x;
            if t > 1.0 {
                worst_err = worst_err.max((eye - 3.0 * t).abs());
                worst_jerk = worst_jerk.max((eye - eye_was - 3.0 * dt).abs());
            }
            eye_was = eye;
        }
        (worst_err, worst_jerk)
    }

    #[test]
    fn a_steady_walk_under_lag_is_smooth() {
        for one_way in [0.0, 0.15, 0.3] {
            let (err, jerk) = lagged_walk(one_way);
            assert!(err < 0.1, "one way {one_way}: eye error {err}");
            assert!(jerk < 0.03, "one way {one_way}: jerk {jerk}");
        }
    }

    #[test]
    fn a_hero_change_starts_afresh() {
        let (a, b) = (
            RegimentHandle {
                index: 1,
                generation: 1,
            },
            RegimentHandle {
                index: 2,
                generation: 1,
            },
        );
        let mut p = Predictor::new();
        p.follow(a);
        p.sent(0.0, 1, 0.0, 0.0, Gait::Walk, true);
        p.follow(a);
        assert_eq!(p.in_flight(), 1, "the same hero keeps its flight");
        p.follow(b);
        assert_eq!(p.in_flight(), 0);
    }

    #[test]
    fn a_frozen_clock_freezes_the_eye() {
        let mut p = Predictor::new();
        let live = Some((0.0, 0.0, Gait::Walk));
        p.sent(0.0, 1, 0.0, 0.0, Gait::Walk, true);
        let a = p.frame(&frame(0.1, 0.1, Vec2::ZERO, live, &open));
        // Held: no sim time passes, whatever the frames do.
        for _ in 0..30 {
            assert_eq!(p.frame(&frame(0.0, 0.1, Vec2::ZERO, live, &open)), a);
        }
    }
}
