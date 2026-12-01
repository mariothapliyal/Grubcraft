//! What the keys and buttons of first person turn into: `Steer`, `Strike`
//! and `Guard` commands for the hero you hold (docs/46, section 3 and 5.6).
//!
//! This is a plain state machine with no window, camera or world in it:
//! events set what is held, and [`SteerInput::pump`] (once a tick) says which
//! commands go out. The stream is the plan's: a `Steer` when the movement
//! intent changes, a keepalive every few ticks while you are moving (or for
//! two seconds after a key, a blow or a guard, so the body keeps turning to
//! the view), nothing while you only look around standing still, and one
//! closing `Stop` when the mouse is let go.

use std::time::Duration;

use gc_fixed::Angle;
use gc_sim::steering::{Gait, Power};
use gc_sim::{Command, RegimentHandle};

/// A moving hero's steer is sent again at least this often (ticks). The
/// sim lets one lapse after 40, so this leaves ten lost sends of slack, and
/// it is also how often the body's facing follows the view.
pub const KEEPALIVE_TICKS: u32 = 4;
/// Facing keeps being sent this long (ticks) after the last key, blow or
/// guard, so an engaged hero that only looks around still turns.
pub const RECENT_TICKS: u32 = 40;
/// A blow held this long (wall-clock time, so neither the sandbox speed nor
/// the pump's rhythm changes it) is a heavy one when let go.
pub const HEAVY_HOLD: Duration = Duration::from_millis(600);
/// A ranged hero may not shoot on the move (the sim refuses a `Strike` while
/// it walks, sprints or dodges): a shot let go with the legs moving is held
/// back and fired as soon as they stop, if that is within this many ticks
/// (half a second).
pub const HELD_SHOT_TICKS: u32 = gc_sim::TICKS_PER_SECOND / 2;
/// "Stand still to shoot" stays in the hint this long (ticks) after a held
/// shot lapsed unfired.
const STAND_STILL_TICKS: u32 = gc_sim::TICKS_PER_SECOND;
/// The move direction must turn by this many angle steps (8 of 256 of a
/// turn) before it is sent ahead of the keepalive.
const HEADING_STEP: u16 = 8 * 256;

/// The keys that walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Forward,
    Back,
    Left,
    Right,
    Sprint,
}

/// The buttons that fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Strike: tap light, hold and let go heavy.
    Strike,
    /// Guard while held.
    Guard,
}

/// The last `Steer` sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sent {
    heading: Angle,
    gait: Gait,
    tick: u32,
}

/// Radians (from +x towards +y, as the camera counts them) as an [`Angle`].
pub fn angle_of(radians: f32) -> Angle {
    let turns = radians / std::f32::consts::TAU;
    Angle((turns.rem_euclid(1.0) * 65536.0).round() as u32 as u16)
}

/// The angle between two [`Angle`]s, 0 to 32768 steps.
fn apart(a: Angle, b: Angle) -> u16 {
    let d = a.0.wrapping_sub(b.0);
    d.min(0u16.wrapping_sub(d))
}

/// What is held, and what has happened since the last pump.
#[derive(Clone, Debug, Default)]
pub struct SteerInput {
    forward: bool,
    back: bool,
    left: bool,
    right: bool,
    sprint: bool,
    /// Sprint and Guard latch on a press instead of following the key
    /// (the settings' hold-or-toggle, default hold).
    sprint_toggle: bool,
    guard_toggle: bool,
    /// Whether the Shift key and the guard button are physically down now,
    /// so a key repeat or a double event flips a latch only once.
    sprint_down: bool,
    guard_down: bool,
    /// The hero cannot act (stunned, cocooned): no blow, no sidestep.
    locked: bool,
    /// The legs are refused (held, cocooned): no sidestep either.
    moves_locked: bool,
    /// Space was pressed since the last pump.
    dodge: bool,
    /// When (on the caller's clock) the Strike button went down, while it
    /// is down.
    strike_down: Option<Duration>,
    /// The Strike button was let go since the last pump, after a hold long
    /// enough to be heavy or not.
    strike_done: Option<bool>,
    /// The hero is a ranged one, who may strike from a crouch (its guard).
    ranged: bool,
    /// The hero is in melee contact: a ranged hero's `Strike` is a melee
    /// blow then, which may be swung on the move.
    contact: bool,
    /// A ranged hero's shot let go on the move, waiting for the legs to
    /// stop: heavy or not, and the last tick it may still go.
    held_shot: Option<(bool, u32)>,
    /// The tick a Dodge sent from here is over (no shot before it).
    dodge_until: u32,
    /// "Stand still to shoot" is in the hint until this tick.
    stand_still_until: u32,
    guard_want: bool,
    guard_sent: bool,
    last: Option<Sent>,
    /// Where the body was last told to face (the closing `Stop` keeps it).
    last_face: Option<Angle>,
    /// Facing keeps going out until this tick.
    active_until: u32,
    seq: u8,
    /// The hero being steered, once anything has been sent for it.
    hero: Option<RegimentHandle>,
    /// Anything sent that the closing `Stop` has not yet answered.
    live: bool,
    /// The tick of the last pump.
    now: u32,
}

impl SteerInput {
    pub fn new() -> SteerInput {
        SteerInput::default()
    }

    /// A walking key went down or up.
    pub fn key(&mut self, key: Key, down: bool) {
        match key {
            Key::Forward => self.forward = down,
            Key::Back => self.back = down,
            Key::Left => self.left = down,
            Key::Right => self.right = down,
            Key::Sprint => {
                let pressed = down && !self.sprint_down;
                self.sprint_down = down;
                if !self.sprint_toggle {
                    self.sprint = down;
                } else if pressed {
                    self.sprint = !self.sprint;
                }
            }
        }
    }

    /// Hold-or-toggle for Sprint and Guard (the settings'). A change of
    /// mode lets go of anything latched, so nothing stays on that the new
    /// mode's release cannot reach.
    pub fn set_toggles(&mut self, guard: bool, sprint: bool) {
        if self.guard_toggle != guard {
            self.guard_toggle = guard;
            self.guard_want = self.guard_down && !guard;
        }
        if self.sprint_toggle != sprint {
            self.sprint_toggle = sprint;
            self.sprint = self.sprint_down && !sprint;
        }
    }

    /// The hero cannot act now (stunned or cocooned, from the sim's own
    /// state): a blow or sidestep let go meanwhile is dropped, not sent,
    /// since the sim refuses them. Steers still go, so the body follows
    /// the view when the hold ends.
    pub fn set_locked(&mut self, locked: bool) {
        self.locked = locked;
        if locked {
            self.dodge = false;
            self.strike_down = None;
            self.strike_done = None;
            self.held_shot = None;
        }
    }

    /// The hero cannot move now (held fast, too): a sidestep is dropped.
    pub fn set_moves_locked(&mut self, locked: bool) {
        self.moves_locked = locked;
        if locked {
            self.dodge = false;
        }
    }

    /// Space went down: a sidestep.
    pub fn sidestep(&mut self) {
        if !self.locked && !self.moves_locked {
            self.dodge = true;
        }
    }

    /// Whether the hero held is a ranged one (it may strike while the right
    /// button is down: that is a crouch, not a guard).
    pub fn set_ranged(&mut self, ranged: bool) {
        self.ranged = ranged;
    }

    /// Whether the hero held is in melee contact (a ranged hero's blow is
    /// then a melee one, which it may swing on the move).
    pub fn set_contact(&mut self, contact: bool) {
        self.contact = contact;
    }

    /// Whether the hint should say "stand still to shoot": a ranged hero's
    /// shot was let go on the move and is held back (or lapsed just now).
    pub fn stand_still_hint(&self) -> bool {
        self.now < self.stand_still_until
    }

    /// A fighting button went down or up, at `at` on the caller's wall
    /// clock (how long a blow was held is measured on it).
    pub fn button(&mut self, button: Button, down: bool, at: Duration) {
        match (button, down) {
            (Button::Strike, true) if self.locked => {}
            (Button::Strike, true) => {
                // A melee blow cannot be swung with the guard up (the sim
                // refuses it), so the press is ignored rather than sent.
                if !self.guard_want || self.ranged {
                    self.strike_down = Some(at);
                }
            }
            (Button::Strike, false) => {
                if let Some(since) = self.strike_down.take() {
                    self.strike_done = Some(at.saturating_sub(since) >= HEAVY_HOLD);
                }
            }
            (Button::Guard, down) => {
                let pressed = down && !self.guard_down;
                self.guard_down = down;
                if !self.guard_toggle {
                    self.guard_want = down;
                } else if pressed {
                    self.guard_want = !self.guard_want;
                }
            }
        }
    }

    /// Whether any key, button or blow in the making is down.
    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.moving() || self.guard_want || self.strike_down.is_some()
    }

    fn moving(&self) -> bool {
        self.forward || self.back || self.left || self.right
    }

    /// Whether the hero is being walked by the keys.
    pub fn walking(&self) -> bool {
        self.moving()
    }

    /// Whether steers are out that a closing `Stop` has not yet answered.
    #[cfg(test)]
    pub fn live(&self) -> bool {
        self.live
    }

    /// The direction the keys walk, relative to the view; `None` standing.
    pub fn heading(&self, yaw: Angle) -> Option<Angle> {
        let ahead = i32::from(self.forward) - i32::from(self.back);
        let right = i32::from(self.right) - i32::from(self.left);
        if ahead == 0 && right == 0 {
            return None;
        }
        // The right-hand side of a view looking along `yaw` is a quarter
        // turn on from it.
        let off = (right as f32).atan2(ahead as f32);
        Some(yaw.wrapping_add(angle_of(off)))
    }

    /// The gait the keys ask for.
    pub fn gait(&self) -> Gait {
        match (self.moving(), self.sprint) {
            (false, _) => Gait::Stop,
            (true, false) => Gait::Walk,
            (true, true) => Gait::Sprint,
        }
    }

    /// Let go of everything (the mouse was freed, focus was lost, the menu
    /// opened): nothing may stay down that its release can no longer reach.
    pub fn release_all(&mut self) {
        self.forward = false;
        self.back = false;
        self.left = false;
        self.right = false;
        self.sprint = false;
        self.sprint_down = false;
        self.guard_down = false;
        self.dodge = false;
        self.strike_down = None;
        self.strike_done = None;
        self.guard_want = false;
        self.held_shot = None;
        self.stand_still_until = 0;
    }

    /// Forget everything, as for a new match: nothing held, nothing sent
    /// (so no closing `Stop` for a hero of the world that is gone), no hero.
    /// The sequence number goes on, so an old `Steer`'s number is never reused.
    pub fn reset(&mut self) {
        self.release_all();
        self.hero = None;
        self.live = false;
        self.guard_sent = false;
        self.last = None;
        self.last_face = None;
        self.active_until = 0;
        self.dodge_until = 0;
    }

    /// The hero being steered, if anything was sent for it that a closing
    /// `Stop` has not answered.
    pub fn live_hero(&self) -> Option<RegimentHandle> {
        self.hero.filter(|_| self.live)
    }

    /// Close the hero held now (a lowered guard if it was up, and a `Stop`),
    /// then forget everything: for stepping out of first person in the same
    /// world, so the hero does not wait for its steering to lapse.
    pub fn finish(&mut self, yaw: f32, out: &mut Vec<Command>) {
        self.close(out, angle_of(yaw));
        self.reset();
    }

    /// The commands to send this tick. `hero` is the regiment held with the
    /// mouse grabbed (`None` otherwise: Tab, a menu, another window, or out
    /// of first person), `yaw` where the view looks, in radians. `now` is
    /// the sender's tick: sim ticks offline, wall-clock ticks online.
    pub fn pump(
        &mut self,
        now: u32,
        hero: Option<RegimentHandle>,
        yaw: f32,
        out: &mut Vec<Command>,
    ) {
        self.now = now;
        let face = angle_of(yaw);
        // A different hero, or none: close the old one with one Stop.
        if self.hero.is_some() && self.hero != hero {
            self.close(out, face);
        }
        let Some(h) = hero else {
            self.release_all();
            return;
        };
        self.hero = Some(h);
        // A toggled sprint ends when the legs stop.
        if self.sprint_toggle && self.sprint && !self.moving() {
            self.sprint = false;
        }
        let mv = self.heading(face);
        let gait = self.gait();
        let heading = mv.unwrap_or(face);
        let guard_edge = self.guard_want != self.guard_sent;
        let dodge = std::mem::take(&mut self.dodge);
        if dodge {
            self.dodge_until = now.wrapping_add(gc_sim::steering::DODGE_TICKS);
        }
        let strike = self.shot_or_held(now, gait, dodge);
        let acting = dodge || guard_edge || strike.is_some();
        if self.moving() || acting || self.guard_want {
            self.active_until = now + RECENT_TICKS;
        }
        let active = now < self.active_until;
        let changed = match self.last {
            None => active,
            Some(last) => {
                last.gait != gait
                    || (gait != Gait::Stop && apart(last.heading, heading) >= HEADING_STEP)
            }
        };
        let due = active
            && self
                .last
                .is_none_or(|l| now.wrapping_sub(l.tick) >= KEEPALIVE_TICKS);
        if dodge {
            // Along the keys, or straight back if none (the sim's rule).
            let way = mv.unwrap_or(face.wrapping_add(Angle::HALF));
            self.steer(out, h, way, face, Gait::Dodge);
            // The ordinary steer follows at once, whatever the dodge left.
            self.last = None;
        } else if changed || due || (acting && self.last.is_none_or(|l| l.tick != now)) {
            self.steer(out, h, heading, face, gait);
        }
        let guard_cmd = Command::Guard {
            regiment: h,
            up: self.guard_want,
        };
        let strike_cmd = strike.map(|heavy| Command::Strike {
            regiment: h,
            aim: face,
            power: if heavy { Power::Heavy } else { Power::Light },
        });
        // A melee blow cannot be swung with the guard up (the sim refuses
        // it): a blow let go in the pump the guard goes up in is sent before
        // the guard, and one let go with the guard already up is dropped.
        let guard_was_up = self.guard_sent;
        if guard_edge {
            self.guard_sent = self.guard_want;
            self.live = true;
            if self.guard_want {
                out.extend(strike_cmd);
                out.push(guard_cmd);
            } else {
                out.push(guard_cmd);
                out.extend(strike_cmd);
            }
        } else if !(guard_was_up && !self.ranged) {
            out.extend(strike_cmd);
        }
    }

    /// The blow let go since the last pump, or a held-back shot whose legs
    /// have now stopped. A ranged hero out of contact may not shoot on the
    /// move: a shot let go walking, sprinting or dodging is held (not sent,
    /// as the sim would refuse it) and goes as soon as the legs stop, within
    /// [`HELD_SHOT_TICKS`]; after that it is dropped.
    fn shot_or_held(&mut self, now: u32, gait: Gait, dodge: bool) -> Option<bool> {
        let fresh = self.strike_done.take();
        if !self.ranged || self.contact {
            self.held_shot = None;
            return fresh;
        }
        let still = gait == Gait::Stop && !dodge && now >= self.dodge_until;
        if let Some(heavy) = fresh {
            if still {
                self.held_shot = None;
                self.stand_still_until = 0;
                return Some(heavy);
            }
            let last = now.wrapping_add(HELD_SHOT_TICKS);
            self.held_shot = Some((heavy, last));
            self.stand_still_until = last.wrapping_add(STAND_STILL_TICKS);
            return None;
        }
        let (heavy, last) = self.held_shot?;
        if now > last {
            self.held_shot = None;
            return None;
        }
        if !still {
            return None;
        }
        self.held_shot = None;
        self.stand_still_until = 0;
        Some(heavy)
    }

    fn steer(
        &mut self,
        out: &mut Vec<Command>,
        h: RegimentHandle,
        heading: Angle,
        face: Angle,
        gait: Gait,
    ) {
        self.seq = self.seq.wrapping_add(1);
        out.push(Command::Steer {
            regiment: h,
            move_heading: heading,
            face,
            gait,
            seq: self.seq,
        });
        self.last_face = Some(face);
        self.last = Some(Sent {
            heading,
            gait,
            tick: self.now,
        });
        self.live = true;
    }

    /// The closing commands: a lowered guard and a `Stop`, once.
    fn close(&mut self, out: &mut Vec<Command>, face: Angle) {
        let Some(h) = self.hero.take() else {
            return;
        };
        if self.live {
            if self.guard_sent {
                out.push(Command::Guard {
                    regiment: h,
                    up: false,
                });
            }
            self.seq = self.seq.wrapping_add(1);
            out.push(Command::Steer {
                regiment: h,
                move_heading: self.last.map_or(face, |l| l.heading),
                face: self.last_face.unwrap_or(face),
                gait: Gait::Stop,
                seq: self.seq,
            });
        }
        self.guard_sent = false;
        self.last = None;
        self.live = false;
        self.active_until = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    const H: RegimentHandle = RegimentHandle {
        index: 3,
        generation: 1,
    };

    fn pump(s: &mut SteerInput, now: u32, hero: Option<RegimentHandle>, yaw: f32) -> Vec<Command> {
        let mut out = Vec::new();
        s.pump(now, hero, yaw, &mut out);
        out
    }

    fn steers(cmds: &[Command]) -> Vec<(Angle, Angle, Gait, u8)> {
        cmds.iter()
            .filter_map(|c| match *c {
                Command::Steer {
                    move_heading,
                    face,
                    gait,
                    seq,
                    ..
                } => Some((move_heading, face, gait, seq)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn angles_quantise_round_and_wrap() {
        assert_eq!(angle_of(0.0), Angle(0));
        assert_eq!(angle_of(std::f32::consts::FRAC_PI_2), Angle::QUARTER);
        assert_eq!(angle_of(std::f32::consts::PI), Angle::HALF);
        assert_eq!(angle_of(-std::f32::consts::FRAC_PI_2), Angle(0xC000));
        assert_eq!(angle_of(std::f32::consts::TAU), Angle(0));
        assert_eq!(angle_of(std::f32::consts::TAU * 3.25), Angle::QUARTER);
    }

    #[test]
    fn standing_and_only_looking_sends_nothing() {
        let mut s = SteerInput::new();
        for t in 0..200 {
            assert!(pump(&mut s, t, Some(H), t as f32 * 0.01).is_empty());
        }
        assert!(!s.live());
    }

    #[test]
    fn walking_is_relative_to_the_view() {
        let mut s = SteerInput::new();
        let yaw = Angle::QUARTER;
        s.key(Key::Forward, true);
        assert_eq!(s.heading(yaw), Some(yaw));
        s.key(Key::Forward, false);
        s.key(Key::Back, true);
        assert_eq!(s.heading(yaw), Some(yaw.wrapping_add(Angle::HALF)));
        s.key(Key::Back, false);
        s.key(Key::Right, true);
        assert_eq!(s.heading(yaw), Some(yaw.wrapping_add(Angle::QUARTER)));
        s.key(Key::Right, false);
        s.key(Key::Left, true);
        assert_eq!(s.heading(yaw), Some(yaw.wrapping_add(Angle(0xC000))));
        // Forward and right is half way between.
        s.key(Key::Right, true);
        s.key(Key::Left, false);
        s.key(Key::Forward, true);
        let d = s.heading(yaw).unwrap().0.wrapping_sub(yaw.0);
        assert!((i32::from(d) - 0x2000).abs() <= 1);
        // Opposite keys cancel.
        s.key(Key::Back, true);
        s.key(Key::Left, true);
        assert_eq!(s.heading(yaw), None);
    }

    #[test]
    fn a_key_sends_at_once_then_keeps_alive_and_stops_on_release() {
        let mut s = SteerInput::new();
        s.key(Key::Forward, true);
        let first = pump(&mut s, 10, Some(H), 0.0);
        assert_eq!(steers(&first), [(Angle(0), Angle(0), Gait::Walk, 1)]);
        // Quiet for the next three ticks, then a keepalive.
        for t in 11..14 {
            assert!(pump(&mut s, t, Some(H), 0.0).is_empty(), "tick {t}");
        }
        let alive = pump(&mut s, 14, Some(H), 0.0);
        assert_eq!(steers(&alive).len(), 1);
        assert_eq!(steers(&alive)[0].3, 2, "seq counts up");
        // Release: a Stop at once.
        s.key(Key::Forward, false);
        let stop = pump(&mut s, 15, Some(H), 0.0);
        assert_eq!(steers(&stop)[0].2, Gait::Stop);
    }

    #[test]
    fn facing_follows_the_view_for_two_seconds_after_a_key_then_goes_quiet() {
        let mut s = SteerInput::new();
        s.key(Key::Forward, true);
        pump(&mut s, 0, Some(H), 0.0);
        s.key(Key::Forward, false);
        pump(&mut s, 1, Some(H), 0.0);
        let mut sent = 0;
        for t in 2..=60 {
            let out = pump(&mut s, t, Some(H), t as f32 * 0.05);
            sent += steers(&out).len();
            if t > 1 + RECENT_TICKS + KEEPALIVE_TICKS {
                assert!(out.is_empty(), "silent after the window, tick {t}");
            }
        }
        assert!(sent >= 8, "face updates went out ({sent})");
        // Every one of them is a Stop that carries the view.
    }

    #[test]
    fn a_turn_of_the_move_direction_is_sent_ahead_of_the_keepalive() {
        let mut s = SteerInput::new();
        s.key(Key::Forward, true);
        pump(&mut s, 0, Some(H), 0.0);
        // A small turn waits for the keepalive; a big one does not.
        assert!(pump(&mut s, 1, Some(H), 0.05).is_empty());
        let out = pump(&mut s, 2, Some(H), 0.5);
        assert_eq!(steers(&out).len(), 1);
    }

    #[test]
    fn sprint_changes_the_gait_at_once() {
        let mut s = SteerInput::new();
        s.key(Key::Forward, true);
        pump(&mut s, 0, Some(H), 0.0);
        s.key(Key::Sprint, true);
        assert_eq!(steers(&pump(&mut s, 1, Some(H), 0.0))[0].2, Gait::Sprint);
        // Shift alone, with no key, is not movement.
        let mut t = SteerInput::new();
        t.key(Key::Sprint, true);
        assert!(pump(&mut t, 0, Some(H), 0.0).is_empty());
    }

    #[test]
    fn space_dodges_along_the_keys_or_back_and_the_steer_follows() {
        let mut s = SteerInput::new();
        s.sidestep();
        let out = pump(&mut s, 0, Some(H), 0.0);
        let st = steers(&out);
        assert_eq!(st.len(), 1);
        assert_eq!(st[0].2, Gait::Dodge);
        assert_eq!(st[0].0, Angle::HALF, "straight back with no key");
        // Holding D: along it, then the ordinary steer next tick.
        let mut s = SteerInput::new();
        s.key(Key::Right, true);
        pump(&mut s, 0, Some(H), 0.0);
        s.sidestep();
        let out = pump(&mut s, 1, Some(H), 0.0);
        assert_eq!(steers(&out)[0].2, Gait::Dodge);
        assert_eq!(steers(&out)[0].0, Angle::QUARTER);
        let next = pump(&mut s, 2, Some(H), 0.0);
        assert_eq!(steers(&next)[0].2, Gait::Walk);
    }

    #[test]
    fn a_tap_is_light_and_a_long_hold_is_heavy_and_both_send_on_release() {
        let mut s = SteerInput::new();
        pump(&mut s, 0, Some(H), 1.0);
        s.button(Button::Strike, true, MS(0));
        // Nothing yet while it is held.
        assert!(pump(&mut s, 1, Some(H), 1.0).is_empty());
        s.button(Button::Strike, false, MS(100));
        let out = pump(&mut s, 2, Some(H), 1.0);
        // A fresh steer first, so the sim has a live record to strike from.
        assert!(matches!(out[0], Command::Steer { .. }));
        assert!(matches!(
            out[1],
            Command::Strike {
                power: Power::Light,
                aim,
                ..
            } if aim == angle_of(1.0)
        ));
        s.button(Button::Strike, true, MS(1000));
        // Pumped rarely or never while it is held (a slow sandbox): the
        // hold is still the wall-clock time between the press and the release.
        pump(&mut s, 3, Some(H), 1.0);
        s.button(Button::Strike, false, MS(1000) + HEAVY_HOLD);
        let out = pump(&mut s, 4, Some(H), 1.0);
        assert!(
            out.iter().any(|c| matches!(
                c,
                Command::Strike {
                    power: Power::Heavy,
                    ..
                }
            )),
            "{out:?}"
        );
        // A hair under it, however many ticks the pump counted, is light.
        s.button(Button::Strike, true, MS(5000));
        s.button(Button::Strike, false, MS(5000) + HEAVY_HOLD - MS(1));
        let out = pump(&mut s, 400, Some(H), 1.0);
        assert!(
            out.iter().any(|c| matches!(
                c,
                Command::Strike {
                    power: Power::Light,
                    ..
                }
            )),
            "{out:?}"
        );
    }

    #[test]
    fn a_ranged_hero_may_strike_from_a_crouch() {
        let strikes = |ranged: bool| {
            let mut s = SteerInput::new();
            s.set_ranged(ranged);
            s.button(Button::Guard, true, MS(0));
            pump(&mut s, 0, Some(H), 0.0);
            s.button(Button::Strike, true, MS(10));
            s.button(Button::Strike, false, MS(60));
            let out = pump(&mut s, 1, Some(H), 0.0);
            out.iter().any(|c| matches!(c, Command::Strike { .. }))
        };
        assert!(strikes(true));
        assert!(!strikes(false));
    }

    fn struck(out: &[Command]) -> Option<Power> {
        out.iter().find_map(|c| match *c {
            Command::Strike { power, .. } => Some(power),
            _ => None,
        })
    }

    #[test]
    fn a_ranged_shot_on_the_move_is_held_and_fires_when_the_legs_stop() {
        let mut s = SteerInput::new();
        s.set_ranged(true);
        s.key(Key::Forward, true);
        pump(&mut s, 0, Some(H), 0.0);
        assert!(!s.stand_still_hint());
        // Let go walking: not sent, and the hint says why.
        s.button(Button::Strike, true, MS(0));
        s.button(Button::Strike, false, MS(50));
        assert_eq!(struck(&pump(&mut s, 1, Some(H), 0.0)), None);
        assert!(s.stand_still_hint());
        assert_eq!(struck(&pump(&mut s, 2, Some(H), 0.0)), None);
        // The keys let go: a Stop, then the shot, in the same pump.
        s.key(Key::Forward, false);
        let out = pump(&mut s, 5, Some(H), 0.0);
        let stop = out.iter().position(|c| {
            matches!(
                c,
                Command::Steer {
                    gait: Gait::Stop,
                    ..
                }
            )
        });
        let shot = out.iter().position(|c| matches!(c, Command::Strike { .. }));
        assert!(stop.is_some() && stop < shot, "{out:?}");
        assert_eq!(struck(&out), Some(Power::Light));
        assert!(!s.stand_still_hint());
        // Once only.
        assert_eq!(struck(&pump(&mut s, 6, Some(H), 0.0)), None);
        // A heavy one held back stays heavy.
        s.key(Key::Forward, true);
        s.key(Key::Sprint, true);
        pump(&mut s, 10, Some(H), 0.0);
        s.button(Button::Strike, true, MS(1000));
        s.button(Button::Strike, false, MS(1000) + HEAVY_HOLD);
        assert_eq!(struck(&pump(&mut s, 11, Some(H), 0.0)), None);
        s.key(Key::Forward, false);
        assert_eq!(struck(&pump(&mut s, 12, Some(H), 0.0)), Some(Power::Heavy));
    }

    #[test]
    fn a_held_shot_lapses_after_half_a_second_of_walking() {
        let mut s = SteerInput::new();
        s.set_ranged(true);
        s.key(Key::Right, true);
        pump(&mut s, 0, Some(H), 0.0);
        s.button(Button::Strike, true, MS(0));
        s.button(Button::Strike, false, MS(10));
        for t in 1..=1 + HELD_SHOT_TICKS + 2 {
            assert_eq!(struck(&pump(&mut s, t, Some(H), 0.0)), None, "tick {t}");
        }
        // Stopped too late: nothing goes, and the notice clears soon after.
        s.key(Key::Right, false);
        assert_eq!(
            struck(&pump(&mut s, 2 + HELD_SHOT_TICKS + 2, Some(H), 0.0)),
            None
        );
        pump(&mut s, 200, Some(H), 0.0);
        assert!(!s.stand_still_hint());
    }

    #[test]
    fn a_ranged_shot_waits_out_a_dodge_and_standing_shots_go_at_once() {
        // Standing: at once.
        let mut s = SteerInput::new();
        s.set_ranged(true);
        pump(&mut s, 0, Some(H), 0.0);
        s.button(Button::Strike, true, MS(0));
        s.button(Button::Strike, false, MS(10));
        assert_eq!(struck(&pump(&mut s, 1, Some(H), 0.0)), Some(Power::Light));
        // Let go with a Dodge: held until the Dodge is over.
        s.sidestep();
        s.button(Button::Strike, true, MS(20));
        s.button(Button::Strike, false, MS(30));
        let t0 = 10;
        assert_eq!(struck(&pump(&mut s, t0, Some(H), 0.0)), None);
        let dodge = gc_sim::steering::DODGE_TICKS;
        for t in t0 + 1..t0 + dodge {
            assert_eq!(struck(&pump(&mut s, t, Some(H), 0.0)), None, "tick {t}");
        }
        assert_eq!(
            struck(&pump(&mut s, t0 + dodge, Some(H), 0.0)),
            Some(Power::Light)
        );
    }

    #[test]
    fn a_melee_blow_and_a_ranged_hero_in_contact_strike_on_the_move() {
        for (ranged, contact) in [(false, false), (true, true)] {
            let mut s = SteerInput::new();
            s.set_ranged(ranged);
            s.set_contact(contact);
            s.key(Key::Forward, true);
            pump(&mut s, 0, Some(H), 0.0);
            s.button(Button::Strike, true, MS(0));
            s.button(Button::Strike, false, MS(10));
            let out = pump(&mut s, 1, Some(H), 0.0);
            assert_eq!(struck(&out), Some(Power::Light), "{ranged} {contact}");
            assert!(!s.stand_still_hint());
        }
    }

    #[test]
    fn guard_goes_on_the_edges_and_a_blow_is_not_sent_under_it() {
        let mut s = SteerInput::new();
        s.button(Button::Guard, true, MS(0));
        let out = pump(&mut s, 0, Some(H), 0.0);
        assert!(
            out.iter()
                .any(|c| matches!(c, Command::Guard { up: true, .. }))
        );
        // Held: no repeated Guard, steers keep coming.
        let again = pump(&mut s, 1, Some(H), 0.0);
        assert!(!again.iter().any(|c| matches!(c, Command::Guard { .. })));
        // A blow while guarded is ignored.
        s.button(Button::Strike, true, MS(0));
        s.button(Button::Strike, false, MS(1));
        let out = pump(&mut s, 2, Some(H), 0.0);
        assert!(!out.iter().any(|c| matches!(c, Command::Strike { .. })));
        s.button(Button::Guard, false, MS(2));
        let out = pump(&mut s, 3, Some(H), 0.0);
        assert!(
            out.iter()
                .any(|c| matches!(c, Command::Guard { up: false, .. }))
        );
    }

    #[test]
    fn freeing_the_mouse_sends_one_stop_and_a_guard_down_then_nothing() {
        let mut s = SteerInput::new();
        s.key(Key::Forward, true);
        s.button(Button::Guard, true, MS(0));
        pump(&mut s, 0, Some(H), 0.0);
        // Tab: no hero for the pump.
        let out = pump(&mut s, 1, None, 0.0);
        assert!(matches!(out[0], Command::Guard { up: false, .. }));
        let st = steers(&out);
        assert_eq!(st.len(), 1);
        assert_eq!(st[0].2, Gait::Stop);
        assert!(!s.live());
        for t in 2..100 {
            assert!(pump(&mut s, t, None, 0.0).is_empty());
        }
        // Keys held through it are let go: coming back sends nothing.
        assert!(!s.busy());
        assert!(pump(&mut s, 100, Some(H), 0.0).is_empty());
    }

    #[test]
    fn a_hero_that_was_never_steered_is_not_stopped() {
        let mut s = SteerInput::new();
        pump(&mut s, 0, Some(H), 0.0);
        assert!(pump(&mut s, 1, None, 0.0).is_empty());
    }

    #[test]
    fn a_blow_let_go_as_the_guard_goes_up_is_sent_before_the_guard() {
        let mut s = SteerInput::new();
        pump(&mut s, 0, Some(H), 0.0);
        s.button(Button::Strike, true, MS(0));
        s.button(Button::Guard, true, MS(5));
        s.button(Button::Strike, false, MS(10));
        let out = pump(&mut s, 1, Some(H), 0.0);
        let strike = out
            .iter()
            .position(|c| matches!(c, Command::Strike { .. }))
            .expect("the blow goes");
        let guard = out
            .iter()
            .position(|c| matches!(c, Command::Guard { up: true, .. }))
            .expect("the guard goes");
        assert!(strike < guard, "{out:?}");
        // Pumped between: the guard is already up, so the blow is dropped.
        let mut s = SteerInput::new();
        pump(&mut s, 0, Some(H), 0.0);
        s.button(Button::Strike, true, MS(0));
        pump(&mut s, 1, Some(H), 0.0);
        s.button(Button::Guard, true, MS(5));
        pump(&mut s, 2, Some(H), 0.0);
        s.button(Button::Strike, false, MS(10));
        let out = pump(&mut s, 3, Some(H), 0.0);
        assert!(!out.iter().any(|c| matches!(c, Command::Strike { .. })));
        // Guard let go with the blow: the blow still follows the guard down.
        let mut s = SteerInput::new();
        s.set_ranged(false);
        s.button(Button::Guard, true, MS(0));
        pump(&mut s, 0, Some(H), 0.0);
        s.button(Button::Guard, false, MS(1));
        s.button(Button::Strike, true, MS(2));
        s.button(Button::Strike, false, MS(3));
        let out = pump(&mut s, 1, Some(H), 0.0);
        let strike = out.iter().position(|c| matches!(c, Command::Strike { .. }));
        let down = out
            .iter()
            .position(|c| matches!(c, Command::Guard { up: false, .. }));
        assert!(down < strike && strike.is_some(), "{out:?}");
    }

    #[test]
    fn a_reset_forgets_the_hero_without_a_stop_and_finish_stops_it() {
        let mut s = SteerInput::new();
        s.key(Key::Forward, true);
        s.button(Button::Guard, true, MS(0));
        pump(&mut s, 0, Some(H), 0.0);
        assert_eq!(s.live_hero(), Some(H));
        let mut closing = Vec::new();
        let mut t = s.clone();
        t.finish(0.0, &mut closing);
        assert!(matches!(closing[0], Command::Guard { up: false, .. }));
        assert_eq!(steers(&closing)[0].2, Gait::Stop);
        assert!(!t.live() && t.live_hero().is_none() && !t.busy());
        // Reset: nothing at all for a new world's pump, whoever it steers.
        s.reset();
        assert!(!s.live() && !s.busy() && s.live_hero().is_none());
        let other = RegimentHandle {
            index: 9,
            generation: 4,
        };
        assert!(pump(&mut s, 1, Some(other), 0.0).is_empty());
        assert!(pump(&mut s, 2, None, 0.0).is_empty());
    }

    #[test]
    fn seq_wraps() {
        let mut s = SteerInput::new();
        s.key(Key::Forward, true);
        let mut last = 0u8;
        for t in 0..300u32 {
            for c in pump(&mut s, t * KEEPALIVE_TICKS, Some(H), 0.0) {
                if let Command::Steer { seq, .. } = c {
                    assert_eq!(seq, last.wrapping_add(1));
                    last = seq;
                }
            }
        }
        assert!(last < 255, "wrapped past 255 ({last})");
    }

    #[test]
    fn sprint_toggle_latches_on_a_press_and_ignores_repeats_and_the_release() {
        let mut s = SteerInput::new();
        s.set_toggles(false, true);
        s.key(Key::Forward, true);
        pump(&mut s, 0, Some(H), 0.0);
        s.key(Key::Sprint, true);
        s.key(Key::Sprint, true); // an OS key repeat
        s.key(Key::Sprint, false); // the release does not end it
        assert_eq!(s.gait(), Gait::Sprint);
        assert_eq!(steers(&pump(&mut s, 1, Some(H), 0.0))[0].2, Gait::Sprint);
        // A second press ends it.
        s.key(Key::Sprint, true);
        s.key(Key::Sprint, false);
        assert_eq!(s.gait(), Gait::Walk);
    }

    #[test]
    fn a_toggled_sprint_ends_when_the_legs_stop() {
        let mut s = SteerInput::new();
        s.set_toggles(false, true);
        s.key(Key::Forward, true);
        s.key(Key::Sprint, true);
        s.key(Key::Sprint, false);
        pump(&mut s, 0, Some(H), 0.0);
        s.key(Key::Forward, false);
        pump(&mut s, 1, Some(H), 0.0);
        s.key(Key::Forward, true);
        assert_eq!(
            s.gait(),
            Gait::Walk,
            "a fresh walk does not start sprinting"
        );
    }

    #[test]
    fn guard_toggle_latches_and_sends_one_up_and_one_down() {
        let mut s = SteerInput::new();
        s.set_toggles(true, false);
        s.button(Button::Guard, true, MS(0));
        s.button(Button::Guard, false, MS(50));
        let up = pump(&mut s, 0, Some(H), 0.0);
        assert!(
            up.iter()
                .any(|c| matches!(c, Command::Guard { up: true, .. }))
        );
        // Still up with the button long since released.
        assert!(
            pump(&mut s, 10, Some(H), 0.0)
                .iter()
                .all(|c| !matches!(c, Command::Guard { .. }))
        );
        s.button(Button::Guard, true, MS(900));
        s.button(Button::Guard, false, MS(950));
        let down = pump(&mut s, 11, Some(H), 0.0);
        assert!(
            down.iter()
                .any(|c| matches!(c, Command::Guard { up: false, .. }))
        );
    }

    #[test]
    fn hold_is_still_the_default() {
        let mut s = SteerInput::new();
        s.button(Button::Guard, true, MS(0));
        assert!(s.busy());
        s.button(Button::Guard, false, MS(10));
        pump(&mut s, 0, Some(H), 0.0);
        s.key(Key::Forward, true);
        s.key(Key::Sprint, true);
        assert_eq!(s.gait(), Gait::Sprint);
        s.key(Key::Sprint, false);
        assert_eq!(s.gait(), Gait::Walk);
    }

    /// Everything that takes the mouse away (Tab, a menu, focus loss, a
    /// pause) pumps with no hero or calls `release_all`; F6 and death
    /// finish or reset. A latched toggle must not survive any of them.
    #[test]
    fn toggles_let_go_when_the_mouse_is_taken_away() {
        let latched = || {
            let mut s = SteerInput::new();
            s.set_toggles(true, true);
            s.key(Key::Forward, true);
            s.key(Key::Sprint, true);
            s.key(Key::Sprint, false);
            s.button(Button::Guard, true, MS(0));
            s.button(Button::Guard, false, MS(10));
            let out = pump(&mut s, 0, Some(H), 0.0);
            assert!(
                out.iter()
                    .any(|c| matches!(c, Command::Guard { up: true, .. }))
            );
            s
        };
        // Tab, menu, focus loss: release_all, then the next pump closes.
        let mut s = latched();
        s.release_all();
        let out = pump(&mut s, 1, Some(H), 0.0);
        assert!(
            out.iter()
                .any(|c| matches!(c, Command::Guard { up: false, .. }))
        );
        assert_eq!(s.gait(), Gait::Stop);
        // No hero (the grab was dropped): the same, and nothing latched.
        let mut s = latched();
        let out = pump(&mut s, 1, None, 0.0);
        assert!(
            out.iter()
                .any(|c| matches!(c, Command::Guard { up: false, .. }))
        );
        assert_eq!(s.gait(), Gait::Stop);
        assert!(!s.busy());
        // F6: finish closes the guard and stops, and forgets the latches.
        let mut s = latched();
        let mut out = Vec::new();
        s.finish(0.0, &mut out);
        assert!(
            out.iter()
                .any(|c| matches!(c, Command::Guard { up: false, .. }))
        );
        assert!(!s.busy() && s.gait() == Gait::Stop);
        // Death: reset sends nothing and forgets the latches.
        let mut s = latched();
        s.reset();
        assert!(!s.busy() && s.gait() == Gait::Stop && s.live_hero().is_none());
        assert!(pump(&mut s, 2, None, 0.0).is_empty());
        // A later press starts from released, not from the old latch.
        s.key(Key::Forward, true);
        assert_eq!(s.gait(), Gait::Walk);
    }

    #[test]
    fn changing_the_mode_lets_go_of_a_latch() {
        let mut s = SteerInput::new();
        s.set_toggles(true, true);
        s.key(Key::Forward, true);
        s.key(Key::Sprint, true);
        s.key(Key::Sprint, false);
        s.button(Button::Guard, true, MS(0));
        s.button(Button::Guard, false, MS(1));
        s.set_toggles(false, false);
        assert_eq!(s.gait(), Gait::Walk);
        assert!(!s.busy() || s.walking());
        let out = pump(&mut s, 0, Some(H), 0.0);
        assert!(
            out.iter()
                .all(|c| !matches!(c, Command::Guard { up: true, .. }))
        );
    }

    #[test]
    fn a_locked_hero_sends_no_blow_and_no_sidestep() {
        let mut s = SteerInput::new();
        s.set_locked(true);
        s.button(Button::Strike, true, MS(0));
        s.button(Button::Strike, false, MS(50));
        s.sidestep();
        let out = pump(&mut s, 0, Some(H), 0.0);
        assert!(out.iter().all(|c| !matches!(c, Command::Strike { .. })));
        assert!(steers(&out).iter().all(|st| st.2 != Gait::Dodge));
        // A blow in the making when the lock fell is dropped too.
        let mut s = SteerInput::new();
        s.button(Button::Strike, true, MS(0));
        s.set_locked(true);
        s.button(Button::Strike, false, MS(50));
        assert!(pump(&mut s, 0, Some(H), 0.0).is_empty());
        // Unlocked, blows go again.
        s.set_locked(false);
        s.button(Button::Strike, true, MS(100));
        s.button(Button::Strike, false, MS(150));
        let out = pump(&mut s, 1, Some(H), 0.0);
        assert!(out.iter().any(|c| matches!(c, Command::Strike { .. })));
    }

    #[test]
    fn a_held_hero_drops_the_sidestep() {
        let mut s = SteerInput::new();
        s.set_moves_locked(true);
        s.sidestep();
        let out = pump(&mut s, 0, Some(H), 0.0);
        assert!(steers(&out).iter().all(|st| st.2 != Gait::Dodge));
        s.set_moves_locked(false);
        s.sidestep();
        let out = pump(&mut s, 1, Some(H), 0.0);
        assert!(steers(&out).iter().any(|st| st.2 == Gait::Dodge));
    }
}
