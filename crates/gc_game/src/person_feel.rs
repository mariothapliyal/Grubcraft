//! The feel of first person: what happens to the view when the hero dies,
//! is held fast, runs, swings, lands a blow or is struck (docs/46, 4.4 and
//! 4.5), and the sounds that go with them.
//!
//! Presentation only: nothing here reads or writes the simulation. Plain
//! state machines and functions with no window, camera or world in them, so
//! each rule has a unit test. `take_command.rs` feeds them each frame and
//! applies what they say to the camera ([`crate::camera::ViewTrim`]), the
//! HUD and the mixer.
//!
//! Under the Reduced screen shake setting there is no motion at all: no
//! bob, sway, kick, hit-stop, sprint widening or shake. The messages and
//! stills that carry information (the damage marker, the vignette, the
//! text) stay.

use std::f32::consts::{PI, TAU};

use gc_sim::RegimentHandle;
use gc_sim::Waiting;
use gc_sim::combat::{Blow, Outcome};
use gc_ui::Rect;
use glam::Vec2;

use crate::camera::ViewTrim;

// ---------------------------------------------------------------------------
// Death

/// After the hero dies the view stays at its eye this long (seconds), then
/// lifts to the bird's-eye camera.
pub const DEATH_HOLD_SECS: f32 = 3.0;
/// How long the eye takes to fall to the ground.
pub const FALL_SECS: f32 = 0.9;
/// How low the eye ends, above the ground, in tiles.
const FALLEN_EYE: f32 = 0.25;
/// How far the view tips up towards the sky as the body goes over, radians.
const FALL_TIP: f32 = 0.55;

/// The eye of a hero that has just died: it falls with the body, and after
/// [`DEATH_HOLD_SECS`] the view lets go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fall {
    t: f32,
}

impl Fall {
    pub fn new() -> Fall {
        Fall::default()
    }

    /// Time on by `dt` seconds. True once the view should lift away.
    pub fn step(&mut self, dt: f32) -> bool {
        self.t += dt.max(0.0);
        self.over()
    }

    /// Seconds since the hero fell.
    pub fn seconds(&self) -> f32 {
        self.t
    }

    /// Whether the hold is over.
    pub fn over(&self) -> bool {
        self.t >= DEATH_HOLD_SECS
    }

    /// How the view is carried down by the fall, for an eye `height` tiles
    /// above the ground: sinking to just above the ground, tipped up. An
    /// ease-out, so the drop is quick and the settling slow.
    pub fn pose(&self, height: f32) -> ViewTrim {
        let k = (self.t / FALL_SECS).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - k) * (1.0 - k);
        ViewTrim {
            lift: -(height - FALLEN_EYE).max(0.0) * ease,
            pitch: FALL_TIP * ease,
            ..ViewTrim::default()
        }
    }
}

// ---------------------------------------------------------------------------
// Held fast, stunned, cocooned

/// Why the hero cannot do as it is asked, from what the simulation says of
/// it (its feedback and its steering record). The sim keeps a stun as a
/// held trap as well, so a stun and a trap read the same here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lock {
    #[default]
    Free,
    /// Held fast (a trap, or a stun): cannot walk.
    Held,
    /// In a cocoon: cannot walk, strike or cast.
    Cocooned,
    /// Guard broken: held to turning only for a moment.
    GuardBroken,
}

/// The lock the hero is under: a cocoon first, then a hold, then a broken
/// guard.
pub fn lock_of(waiting: Option<Waiting>, guard_broken: bool) -> Lock {
    match waiting {
        Some(Waiting::Cocooned(_)) => Lock::Cocooned,
        Some(Waiting::Trapped) => Lock::Held,
        _ if guard_broken => Lock::GuardBroken,
        _ => Lock::Free,
    }
}

impl Lock {
    /// The legs are refused (the predictor must not walk the eye).
    pub fn moves_locked(self) -> bool {
        self != Lock::Free
    }

    /// Blows, sidesteps and casts are refused (the input drops them
    /// instead of sending what the sim would refuse). A hold alone leaves
    /// the arms free, as a trap does.
    pub fn acts_locked(self) -> bool {
        matches!(self, Lock::Cocooned | Lock::GuardBroken)
    }

    /// The line the HUD says why, and nothing when free.
    pub fn line(self) -> Option<&'static str> {
        match self {
            Lock::Free => None,
            Lock::Held => Some("Held fast: cannot move"),
            Lock::Cocooned => Some("Cocooned: cannot move or act"),
            Lock::GuardBroken => Some("Guard broken: turn only"),
        }
    }

    /// How dark the vignette is, 0 to 1.
    pub fn vignette(self) -> f32 {
        match self {
            Lock::Free => 0.0,
            Lock::Held => 0.6,
            Lock::Cocooned => 0.85,
            Lock::GuardBroken => 0.35,
        }
    }

    /// Whether going from `before` to `self` is a fresh blow to the
    /// hero's footing, worth a short shake.
    pub fn shakes_after(self, before: Lock) -> bool {
        self != Lock::Free && self != before
    }
}

// ---------------------------------------------------------------------------
// The screen edge: vignette and the low-health wash

/// Steps in a stepped edge band.
const BAND_STEPS: i32 = 6;

/// A stepped band round the screen's edge, dark at the rim and clear
/// inside: rectangles with the alpha each is drawn at (0 to `most`, scaled
/// by `strength`, 0 to 1). The HUD draws them in a colour of its choice.
#[cfg(test)]
pub fn edge_bands(screen: (i32, i32), strength: f32, most: f32) -> Vec<(Rect, u8)> {
    let mut out = Vec::new();
    for_each_band(screen, strength, most, |r, a| out.push((r, a)));
    out
}

/// `edge_bands` without the allocation: each band is handed to `f`.
pub fn for_each_band(screen: (i32, i32), strength: f32, most: f32, mut f: impl FnMut(Rect, u8)) {
    let strength = strength.clamp(0.0, 1.0);
    if strength <= 0.0 || screen.0 <= 0 || screen.1 <= 0 {
        return;
    }
    let step = (screen.0.min(screen.1) / 18).max(2);
    for i in 0..BAND_STEPS {
        let fade = 1.0 - i as f32 / BAND_STEPS as f32;
        let alpha = (most * strength * fade * fade).round().clamp(0.0, 255.0) as u8;
        if alpha == 0 {
            continue;
        }
        let o = i * step;
        let (w, h) = (screen.0 - 2 * o, screen.1 - 2 * o);
        if w <= 0 || h <= 0 {
            break;
        }
        f(Rect::new(o, o, w, step.min(h)), alpha);
        f(Rect::new(o, o + h - step.min(h), w, step.min(h)), alpha);
        let inner = h - 2 * step;
        if inner > 0 {
            f(Rect::new(o, o + step, step.min(w), inner), alpha);
            f(
                Rect::new(o + w - step.min(w), o + step, step.min(w), inner),
                alpha,
            );
        }
    }
}

/// How much of the low-health wash shows: none above 35% of full health,
/// full at 10% or less. (A grey wash on the screen edge: the view is
/// drained of colour where the eye is least looking.)
pub fn low_hp_strength(hp: u32, max_hp: u32) -> f32 {
    if max_hp == 0 || hp == 0 {
        return 0.0;
    }
    let frac = hp as f32 / max_hp as f32;
    ((0.35 - frac) / 0.25).clamp(0.0, 1.0)
}

// ---------------------------------------------------------------------------
// The damage marker

/// How long a damage marker shows, in seconds.
pub const MARKER_SECS: f32 = 0.9;
/// Most markers at once.
const MARKERS: usize = 4;
/// A blow within this many radians of a marker refreshes it.
const MARKER_MERGE: f32 = 0.35;

/// Where blows came from, relative to the way the view looks, fading.
#[derive(Clone, Debug, Default)]
pub struct Markers {
    list: Vec<(f32, f32)>,
}

impl Markers {
    /// A blow from `rel` radians round from straight ahead (positive to the
    /// right, as the camera counts them).
    pub fn push(&mut self, rel: f32) {
        let rel = wrap(rel);
        if let Some(m) = self
            .list
            .iter_mut()
            .find(|m| wrap(m.0 - rel).abs() < MARKER_MERGE)
        {
            *m = (rel, MARKER_SECS);
            return;
        }
        if self.list.len() == MARKERS {
            // The oldest (least life left) makes way.
            let oldest = self
                .list
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.1.total_cmp(&b.1.1))
                .map_or(0, |(i, _)| i);
            self.list.remove(oldest);
        }
        self.list.push((rel, MARKER_SECS));
    }

    pub fn step(&mut self, dt: f32) {
        for m in &mut self.list {
            m.1 -= dt.max(0.0);
        }
        self.list.retain(|m| m.1 > 0.0);
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// Each marker's bearing (radians from straight ahead, to the right
    /// positive) and how strong it still is, 0 to 1.
    pub fn iter(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        self.list
            .iter()
            .map(|&(rel, life)| (rel, (life / MARKER_SECS).clamp(0.0, 1.0)))
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

/// An angle in radians as (-pi, pi].
pub fn wrap(a: f32) -> f32 {
    let r = a.rem_euclid(TAU);
    if r > PI { r - TAU } else { r }
}

/// Where a blow came from, as the marker counts it: the bearing of `from`
/// as seen from `to`, relative to a view looking along `yaw` (the camera's
/// angle: from +x towards +y), positive to the right.
pub fn bearing(yaw: f32, to: Vec2, from: Vec2) -> f32 {
    let d = from - to;
    if d.length_squared() < 1e-6 {
        return 0.0;
    }
    wrap(d.y.atan2(d.x) - yaw)
}

/// The side of the marker's box, in UI pixels.
pub const MARKER_SIZE: i32 = 18;
/// How much of the screen's foot no marker covers, in UI pixels.
const FOOT_CLEAR: i32 = 140;

/// Where a marker for a blow from `rel` sits on a `screen` of UI pixels: on
/// an ellipse round the crosshair, kept wholly on screen.
pub fn marker_rect(screen: (i32, i32), rel: f32) -> Rect {
    let (cx, cy) = (screen.0 as f32 / 2.0, screen.1 as f32 / 2.0);
    let (rx, ry) = (screen.0 as f32 * 0.30, screen.1 as f32 * 0.30);
    let x = cx + rel.sin() * rx;
    let y = cy - rel.cos() * ry;
    let half = MARKER_SIZE / 2;
    // Clear of the hero panel and the group strip along the foot (the
    // panel is 126 tall with its margin), but never above the middle.
    let lowest = (screen.1 - FOOT_CLEAR).max(screen.1 / 2 + 2 * MARKER_SIZE) - MARKER_SIZE;
    Rect::new(
        (x.round() as i32 - half).clamp(0, (screen.0 - MARKER_SIZE).max(0)),
        (y.round() as i32 - half).clamp(0, lowest.max(0)),
        MARKER_SIZE,
        MARKER_SIZE,
    )
}

// ---------------------------------------------------------------------------
// What a melee blow means to the hero

/// What one melee blow was, to the hero held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// The hero's blow wounded or killed.
    Landed,
    /// A blow on the hero wounded or killed.
    Took { striker: RegimentHandle },
    /// A blow on the hero was turned aside while its guard was up.
    Blocked,
}

/// Read one blow of the tick for the hero `hero`, whose guard is up if
/// `guard_up`. A blow the hero struck that wounded is a hit to confirm; a
/// blow on it that wounded is one taken; one that came to nothing with the
/// guard up is a block. (The sim calls a miss, a parry, a block and a
/// glance all "parried", so a block is told by the raised guard.)
pub fn read_blow(b: &Blow, hero: RegimentHandle, guard_up: bool) -> Option<Hit> {
    let wounded = matches!(b.outcome, Outcome::Wounded | Outcome::Killed { .. });
    if b.striker == hero && wounded {
        Some(Hit::Landed)
    } else if b.target == hero && wounded {
        Some(Hit::Took { striker: b.striker })
    } else if b.target == hero && guard_up {
        Some(Hit::Blocked)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// The feel layer

/// Sprint widens the view by this many degrees, over [`SPRINT_FOV_SECS`].
pub const SPRINT_FOV_DEG: f32 = 6.0;
pub const SPRINT_FOV_SECS: f32 = 0.2;
/// The footfall bob, in tiles, and the ground one full cycle of it (two
/// footfalls) covers.
pub const BOB_TILES: f32 = 0.03;
pub const STRIDE_TILES: f32 = 1.5;
/// A confirmed blow stops the view for this long, and not again for
/// [`HIT_STOP_GAP_SECS`] after it.
pub const HIT_STOP_SECS: f32 = 0.05;
pub const HIT_STOP_GAP_SECS: f32 = 0.3;
/// The crosshair stays open this long after a confirmed hit.
pub const HIT_MARK_SECS: f32 = 0.18;
/// Slower than this (tiles a second) the bob fades out.
const BOB_MIN_SPEED: f32 = 0.3;
/// How fast the bob fades in and out, per second.
const BOB_FADE: f32 = 8.0;

/// A spring that kicks away and settles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spring {
    x: f32,
    v: f32,
}

impl Spring {
    const STIFF: f32 = 180.0;
    /// A little under critical damping (about 0.7): one soft overshoot.
    const DAMP: f32 = 18.8;

    fn step(&mut self, dt: f32) {
        // Short steps, so a long frame cannot blow it up.
        let mut left = dt.clamp(0.0, 0.25);
        while left > 0.0 {
            let h = left.min(1.0 / 120.0);
            left -= h;
            self.v += (-Self::STIFF * self.x - Self::DAMP * self.v) * h;
            self.x += self.v * h;
        }
    }
}

/// What the feel layer says for a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// How the view is carried: added to the eye and the lens, never to the
    /// aim.
    pub trim: ViewTrim,
    /// Footfalls this frame (0, 1 or rarely 2).
    pub footfalls: u8,
    /// Mouse look held back during a hit-stop, to apply now it is over.
    pub thawed: (f32, f32),
}

/// The motion of the view in first person.
#[derive(Clone, Debug, Default)]
pub struct Feel {
    /// The sprint widening, degrees now.
    fov: f32,
    /// Cycles walked (one cycle is two footfalls).
    phase: f32,
    bob: f32,
    sway: [Spring; 2],
    kick: [Spring; 2],
    /// Which way the next swing sways.
    swing_right: bool,
    stop: f32,
    stop_gap: f32,
    pending: (f32, f32),
    held: ViewTrim,
    mark: f32,
}

impl Feel {
    /// Forget everything: first person was entered or left.
    pub fn reset(&mut self) {
        *self = Feel::default();
    }

    /// A frame `dt` seconds on. `moved` is how far the eye walked since the
    /// last frame (tiles), `sprinting` whether the legs run, and `calm` the
    /// Reduced screen shake setting: footfalls still count (for the sound)
    /// but nothing moves the view.
    pub fn frame(&mut self, dt: f32, moved: f32, sprinting: bool, calm: bool) -> Frame {
        let dt = dt.max(0.0);
        self.mark = (self.mark - dt).max(0.0);
        self.stop_gap = (self.stop_gap - dt).max(0.0);
        let before = (self.phase * 2.0).floor();
        let mut thawed = (0.0, 0.0);
        // The hit-stop holds the view where it was, then lets the mouse's
        // held-back turning through.
        if self.stop > 0.0 {
            self.stop -= dt;
            if self.stop > 0.0 {
                return Frame {
                    trim: self.held,
                    footfalls: 0,
                    thawed,
                };
            }
            self.stop = 0.0;
            thawed = std::mem::take(&mut self.pending);
        }
        self.phase += moved.max(0.0) / STRIDE_TILES;
        let footfalls = ((self.phase * 2.0).floor() - before).clamp(0.0, 2.0) as u8;
        if calm {
            // Nothing moves, and nothing waits to.
            self.fov = 0.0;
            self.bob = 0.0;
            self.sway = [Spring::default(); 2];
            self.kick = [Spring::default(); 2];
            self.stop = 0.0;
            self.pending = (0.0, 0.0);
            self.held = ViewTrim::default();
            return Frame {
                trim: ViewTrim::default(),
                footfalls,
                thawed,
            };
        }
        let want = if sprinting { SPRINT_FOV_DEG } else { 0.0 };
        let rate = SPRINT_FOV_DEG / SPRINT_FOV_SECS * dt;
        self.fov += (want - self.fov).clamp(-rate, rate);
        let walking = dt > 0.0 && moved / dt > BOB_MIN_SPEED;
        let goal = if walking { 1.0 } else { 0.0 };
        self.bob += (goal - self.bob) * (1.0 - (-dt * BOB_FADE).exp());
        for s in self.sway.iter_mut().chain(self.kick.iter_mut()) {
            s.step(dt);
        }
        // Lowest at a footfall (a whole number of half cycles).
        let dip = 0.5 + 0.5 * (TAU * self.phase * 2.0).cos();
        let trim = ViewTrim {
            yaw: self.sway[0].x + self.kick[0].x,
            pitch: self.sway[1].x + self.kick[1].x,
            lift: -BOB_TILES * self.bob * dip,
            fov: self.fov.to_radians(),
        };
        self.held = trim;
        Frame {
            trim,
            footfalls,
            thawed,
        }
    }

    /// A swing was let go: the view sways with it (a heavy one more),
    /// alternating sides.
    pub fn swing(&mut self, heavy: bool, calm: bool) {
        if calm {
            return;
        }
        let power = if heavy { 0.9 } else { 0.5 };
        let side = if self.swing_right { 1.0 } else { -1.0 };
        self.swing_right = !self.swing_right;
        self.sway[0].v += side * power;
        self.sway[1].v -= power * 0.7;
    }

    /// A blow struck the hero from `rel` radians round from straight ahead
    /// (positive right): the view kicks towards it and dips.
    pub fn struck(&mut self, rel: f32, calm: bool) {
        if calm {
            return;
        }
        let across = rel.sin();
        let side = if across >= 0.0 { 1.0 } else { -1.0 };
        self.kick[0].v += side * (0.3 + 0.7 * across.abs()) * 0.9;
        self.kick[1].v -= 0.5;
    }

    /// The hero's blow was confirmed: the crosshair opens, and the view
    /// stops for [`HIT_STOP_SECS`] (not again at once).
    pub fn landed(&mut self, calm: bool) {
        self.mark = HIT_MARK_SECS;
        if calm || self.stop > 0.0 || self.stop_gap > 0.0 {
            return;
        }
        self.stop = HIT_STOP_SECS;
        self.stop_gap = HIT_STOP_GAP_SECS;
    }

    /// A shot of the hero's came down and hurt: the crosshair opens, and
    /// nothing else (the volley lands seconds after the press, so a stop of
    /// the view would be a stall at no blow).
    pub fn shot_told(&mut self) {
        self.mark = HIT_MARK_SECS;
    }

    /// Whether the view is stopped for a hit now.
    pub fn frozen(&self) -> bool {
        self.stop > 0.0
    }

    /// Mouse look, in the camera's units: what to apply now. Held back
    /// while the view is stopped, and handed back in [`Frame::thawed`].
    pub fn look(&mut self, yaw: f32, pitch: f32) -> (f32, f32) {
        if self.frozen() {
            self.pending.0 += yaw;
            self.pending.1 += pitch;
            (0.0, 0.0)
        } else {
            (yaw, pitch)
        }
    }

    /// How open the crosshair is after a hit, 0 to 1.
    pub fn crosshair_open(&self) -> f32 {
        self.mark / HIT_MARK_SECS
    }
}

// ---------------------------------------------------------------------------
// Sounds

/// A sound of the hero's own, from the existing banks (there are no
/// footstep, dodge or guard samples: see `Sounds::person`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersonSound {
    /// A foot came down; running or walking.
    Footfall { sprint: bool },
    /// A blow on the hero was turned aside by its guard.
    GuardClink,
    /// The hero's blow was confirmed.
    HitConfirm,
    /// A sidestep.
    Dodge,
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: RegimentHandle = RegimentHandle {
        index: 3,
        generation: 1,
    };
    const FOE: RegimentHandle = RegimentHandle {
        index: 9,
        generation: 1,
    };

    fn blow(striker: RegimentHandle, target: RegimentHandle, outcome: Outcome) -> Blow {
        Blow {
            striker,
            striker_slot: 0,
            target,
            target_slot: 0,
            outcome,
        }
    }

    #[test]
    fn the_eye_falls_with_the_body_and_lets_go_after_three_seconds() {
        let mut f = Fall::new();
        assert_eq!(f.pose(1.4), ViewTrim::default());
        assert!(!f.step(1.0));
        let low = f.pose(1.4);
        assert!(
            (low.lift + (1.4 - FALLEN_EYE)).abs() < 1e-4,
            "on the ground by 0.9 s"
        );
        assert!(low.pitch > 0.0, "tipped up to the sky");
        // Quick at first: half way down well before half the time.
        let mut g = Fall::new();
        g.step(FALL_SECS * 0.3);
        assert!(g.pose(1.4).lift < -0.5 * (1.4 - FALLEN_EYE));
        assert!(!f.step(1.9));
        assert!(f.step(0.2), "3 s");
        assert!(f.over());
        assert!((f.seconds() - 3.1).abs() < 1e-4);
    }

    #[test]
    fn a_low_eye_never_falls_upward() {
        let mut f = Fall::new();
        f.step(5.0);
        assert!(f.pose(0.1).lift >= 0.0 - 1e-6);
    }

    #[test]
    fn locks_are_read_from_the_sims_state_cocoon_first() {
        assert_eq!(lock_of(None, false), Lock::Free);
        assert_eq!(lock_of(Some(Waiting::Winded), false), Lock::Free);
        assert_eq!(lock_of(Some(Waiting::Trapped), false), Lock::Held);
        assert_eq!(lock_of(Some(Waiting::Cocooned(40)), false), Lock::Cocooned);
        assert_eq!(lock_of(Some(Waiting::Cocooned(40)), true), Lock::Cocooned);
        assert_eq!(lock_of(Some(Waiting::Trapped), true), Lock::Held);
        assert_eq!(lock_of(None, true), Lock::GuardBroken);
    }

    #[test]
    fn a_lock_says_why_and_locks_what_the_sim_refuses() {
        assert_eq!(Lock::Free.line(), None);
        assert!(!Lock::Free.moves_locked() && !Lock::Free.acts_locked());
        for l in [Lock::Held, Lock::Cocooned, Lock::GuardBroken] {
            assert!(l.moves_locked(), "{l:?}");
            assert!(l.line().is_some() && l.vignette() > 0.0);
        }
        // A trap leaves the arms free; a cocoon and a broken guard do not.
        assert!(!Lock::Held.acts_locked());
        assert!(Lock::Cocooned.acts_locked() && Lock::GuardBroken.acts_locked());
        // Only a fresh lock shakes.
        assert!(Lock::Held.shakes_after(Lock::Free));
        assert!(!Lock::Held.shakes_after(Lock::Held));
        assert!(!Lock::Free.shakes_after(Lock::Held));
    }

    #[test]
    fn edge_bands_fade_inward_and_stay_on_screen() {
        let screen = (1280, 720);
        assert!(edge_bands(screen, 0.0, 200.0).is_empty());
        let bands = edge_bands(screen, 1.0, 200.0);
        assert!(!bands.is_empty());
        for (r, a) in &bands {
            assert!(r.x >= 0 && r.y >= 0 && r.right() <= screen.0 && r.bottom() <= screen.1);
            assert!(*a > 0 && *a <= 200);
        }
        let first = bands[0].1;
        let last = bands[bands.len() - 1].1;
        assert!(first > last, "darker at the rim");
        // Stronger is darker.
        let weak = edge_bands(screen, 0.3, 200.0);
        assert!(weak[0].1 < first);
        // A tiny screen does not panic or leave the screen.
        for (r, _) in edge_bands((40, 30), 1.0, 200.0) {
            assert!(r.right() <= 40 && r.bottom() <= 30);
        }
    }

    #[test]
    fn the_low_health_wash_starts_at_35_percent_and_is_full_at_10() {
        assert_eq!(low_hp_strength(100, 100), 0.0);
        assert_eq!(low_hp_strength(35, 100), 0.0);
        assert!((low_hp_strength(225, 1000) - 0.5).abs() < 1e-4);
        assert_eq!(low_hp_strength(10, 100), 1.0);
        assert_eq!(low_hp_strength(1, 100), 1.0);
        assert_eq!(
            low_hp_strength(0, 100),
            0.0,
            "dead: no wash, the fall takes over"
        );
        assert_eq!(low_hp_strength(5, 0), 0.0);
    }

    #[test]
    fn bearings_are_relative_to_the_view_and_right_is_positive() {
        let me = Vec2::new(10.0, 10.0);
        // Looking along +x: a foe at +x is ahead, at +y to the right.
        assert!(bearing(0.0, me, me + Vec2::X).abs() < 1e-4);
        assert!((bearing(0.0, me, me + Vec2::Y) - PI / 2.0).abs() < 1e-4);
        assert!((bearing(0.0, me, me - Vec2::Y) + PI / 2.0).abs() < 1e-4);
        assert!((bearing(0.0, me, me - Vec2::X).abs() - PI).abs() < 1e-4);
        // Turn the view a quarter: the +y foe is ahead now.
        assert!(bearing(PI / 2.0, me, me + Vec2::Y).abs() < 1e-4);
        assert_eq!(bearing(0.0, me, me), 0.0);
    }

    #[test]
    fn markers_merge_nearby_blows_fade_and_cap_at_four() {
        let mut m = Markers::default();
        m.push(0.1);
        m.push(0.2);
        assert_eq!(m.iter().count(), 1, "one direction, one marker");
        m.step(MARKER_SECS * 0.5);
        let (_, strength) = m.iter().next().unwrap();
        assert!((strength - 0.5).abs() < 1e-3);
        m.push(0.15);
        assert!((m.iter().next().unwrap().1 - 1.0).abs() < 1e-4, "refreshed");
        for i in 0..8 {
            m.push(i as f32 * 0.8 - 3.0);
            m.step(0.01);
        }
        assert!(m.iter().count() <= 4);
        m.step(2.0);
        assert!(m.is_empty());
    }

    #[test]
    fn a_marker_sits_on_the_side_the_blow_came_from_and_on_screen() {
        for screen in [(1280, 720), (1024, 576), (640, 360)] {
            let ahead = marker_rect(screen, 0.0);
            let right = marker_rect(screen, PI / 2.0);
            let left = marker_rect(screen, -PI / 2.0);
            let behind = marker_rect(screen, PI);
            assert!(ahead.y < screen.1 / 2 && behind.y > screen.1 / 2);
            assert!(right.x > screen.0 / 2 && left.x < screen.0 / 2);
            for r in [ahead, right, left, behind, marker_rect(screen, 2.0)] {
                assert!(r.x >= 0 && r.y >= 0 && r.right() <= screen.0 && r.bottom() <= screen.1);
            }
        }
    }

    #[test]
    fn blows_are_read_for_the_hero() {
        let wound = Outcome::Wounded;
        let kill = Outcome::Killed { men: 1 };
        assert_eq!(read_blow(&blow(H, FOE, wound), H, false), Some(Hit::Landed));
        assert_eq!(read_blow(&blow(H, FOE, kill), H, false), Some(Hit::Landed));
        assert_eq!(
            read_blow(&blow(FOE, H, wound), H, false),
            Some(Hit::Took { striker: FOE })
        );
        // Turned aside: a block only with the guard up.
        assert_eq!(
            read_blow(&blow(FOE, H, Outcome::Parried), H, true),
            Some(Hit::Blocked)
        );
        assert_eq!(read_blow(&blow(FOE, H, Outcome::Parried), H, false), None);
        // The hero's own blow turned aside confirms nothing.
        assert_eq!(read_blow(&blow(H, FOE, Outcome::Parried), H, true), None);
        // Strangers' blows are not the hero's.
        assert_eq!(read_blow(&blow(FOE, FOE, wound), H, true), None);
    }

    fn run(f: &mut Feel, secs: f32, speed: f32, sprint: bool, calm: bool) -> Vec<Frame> {
        let dt = 1.0 / 60.0;
        (0..(secs / dt) as usize)
            .map(|_| f.frame(dt, speed * dt, sprint, calm))
            .collect()
    }

    #[test]
    fn sprint_widens_the_lens_six_degrees_in_a_fifth_of_a_second_and_back() {
        let mut f = Feel::default();
        let up = run(&mut f, 0.1, 4.5, true, false);
        let half = up.last().unwrap().trim.fov.to_degrees();
        assert!((half - 3.0).abs() < 0.6, "{half}");
        let up = run(&mut f, 0.15, 4.5, true, false);
        let full = up.last().unwrap().trim.fov.to_degrees();
        assert!((full - SPRINT_FOV_DEG).abs() < 1e-3, "{full}");
        // Never beyond.
        assert!(
            up.iter()
                .all(|fr| fr.trim.fov.to_degrees() <= SPRINT_FOV_DEG + 1e-3)
        );
        let down = run(&mut f, 0.3, 3.0, false, false);
        assert!(down.last().unwrap().trim.fov.abs() < 1e-4);
    }

    #[test]
    fn the_bob_is_three_hundredths_of_a_tile_and_only_while_walking() {
        let mut f = Feel::default();
        let walk = run(&mut f, 3.0, 3.0, false, false);
        let deepest = walk.iter().map(|fr| fr.trim.lift).fold(0.0f32, f32::min);
        assert!((-BOB_TILES - 1e-4..-0.025).contains(&deepest), "{deepest}");
        assert!(
            walk.iter().all(|fr| fr.trim.lift <= 1e-6),
            "never up past the eye"
        );
        let still = run(&mut f, 1.0, 0.0, false, false);
        assert!(still.last().unwrap().trim.lift.abs() < 1e-3);
    }

    #[test]
    fn footfalls_follow_the_ground_covered_two_to_a_stride() {
        let mut f = Feel::default();
        let walk = run(&mut f, 3.0, 3.0, false, false);
        let steps: u32 = walk.iter().map(|fr| u32::from(fr.footfalls)).sum();
        // 9 tiles at 1.5 tiles a cycle: 6 cycles, 12 footfalls.
        assert!((11..=13).contains(&steps), "{steps}");
        // Standing: none.
        let still = run(&mut f, 2.0, 0.0, false, false);
        assert_eq!(
            still.iter().map(|fr| u32::from(fr.footfalls)).sum::<u32>(),
            0
        );
    }

    #[test]
    fn reduced_shake_moves_nothing_but_footfalls_still_sound() {
        let mut f = Feel::default();
        f.swing(true, true);
        f.struck(1.0, true);
        f.landed(true);
        assert!(!f.frozen(), "no hit-stop");
        let frames = run(&mut f, 2.0, 4.5, true, true);
        assert!(frames.iter().all(|fr| fr.trim == ViewTrim::default()));
        assert!(frames.iter().map(|fr| u32::from(fr.footfalls)).sum::<u32>() > 4);
        // Even with motion already under way, turning it on calms at once.
        let mut g = Feel::default();
        g.struck(1.0, false);
        run(&mut g, 0.05, 0.0, false, false);
        let calm = g.frame(0.016, 0.0, false, true);
        assert_eq!(calm.trim, ViewTrim::default());
    }

    #[test]
    fn a_swing_sways_the_view_and_it_settles_alternating_sides() {
        let peak = |f: &mut Feel| {
            let fr = run(f, 0.6, 0.0, false, false);
            fr.iter()
                .map(|x| x.trim.yaw)
                .fold(0.0f32, |a, b| if b.abs() > a.abs() { b } else { a })
        };
        let mut f = Feel::default();
        f.swing(false, false);
        let a = peak(&mut f);
        assert!(a.abs() > 0.01 && a.abs() < 0.08, "a few degrees: {a}");
        f.swing(false, false);
        let b = peak(&mut f);
        assert!(a * b < 0.0, "the next swing sways the other way");
        // A heavy one sways further.
        let mut l = Feel::default();
        l.swing(false, false);
        let light = peak(&mut l).abs();
        let mut h = Feel::default();
        h.swing(true, false);
        assert!(peak(&mut h).abs() > light);
        // And it is over within a second.
        let rest = run(&mut f, 1.0, 0.0, false, false);
        assert!(rest.last().unwrap().trim.yaw.abs() < 0.002);
    }

    #[test]
    fn being_struck_kicks_the_view_toward_the_blow_and_dips_it() {
        let kick = |rel: f32| {
            let mut f = Feel::default();
            f.struck(rel, false);
            let fr = run(&mut f, 0.5, 0.0, false, false);
            let yaw = fr
                .iter()
                .map(|x| x.trim.yaw)
                .fold(0.0f32, |a, b| if b.abs() > a.abs() { b } else { a });
            let pitch = fr.iter().map(|x| x.trim.pitch).fold(0.0f32, f32::min);
            (yaw, pitch)
        };
        let (right, dip) = kick(PI / 2.0);
        let (left, _) = kick(-PI / 2.0);
        assert!(right > 0.01 && right < 0.08, "{right}");
        assert!(left < -0.01);
        assert!(dip < -0.005, "dips: {dip}");
        // From behind, still a small nudge, never a turn-around.
        let (behind, _) = kick(PI * 0.95);
        assert!(behind.abs() < 0.08);
    }

    #[test]
    fn a_confirmed_blow_stops_the_view_for_fifty_milliseconds_and_keeps_the_mouse() {
        let mut f = Feel::default();
        run(&mut f, 0.2, 3.0, false, false);
        f.landed(false);
        assert!(f.frozen());
        assert!((f.crosshair_open() - 1.0).abs() < 1e-4);
        // The mouse is held back, not lost.
        assert_eq!(f.look(0.1, 0.02), (0.0, 0.0));
        assert_eq!(f.look(0.1, 0.0), (0.0, 0.0));
        let fr = f.frame(0.03, 0.1, false, false);
        assert!(f.frozen(), "30 ms in");
        assert_eq!(fr.thawed, (0.0, 0.0));
        assert_eq!(fr.footfalls, 0);
        let fr = f.frame(0.03, 0.1, false, false);
        assert!(!f.frozen(), "over at 50 ms");
        assert!((fr.thawed.0 - 0.2).abs() < 1e-5 && (fr.thawed.1 - 0.02).abs() < 1e-5);
        assert_eq!(f.look(0.1, 0.0), (0.1, 0.0), "free again");
    }

    #[test]
    fn hit_stops_do_not_stutter_a_long_fight() {
        let mut f = Feel::default();
        let (mut starts, mut was) = (0, false);
        // 2 s of frames, a confirmed blow on every one.
        for _ in 0..120 {
            f.landed(false);
            if f.frozen() && !was {
                starts += 1;
            }
            was = f.frozen();
            let _ = f.frame(1.0 / 60.0, 0.0, false, false);
        }
        // One every 0.3 s at the most: 7 in 2 s.
        assert!((1..=7).contains(&starts), "{starts}");
        // The crosshair keeps opening on every confirmed hit.
        assert!(f.crosshair_open() > 0.9);
    }

    #[test]
    fn the_crosshair_closes_again_after_a_hit() {
        let mut f = Feel::default();
        f.landed(true);
        assert!(
            f.crosshair_open() > 0.99,
            "opens even when calm: it is information"
        );
        run(&mut f, 0.3, 0.0, false, true);
        assert_eq!(f.crosshair_open(), 0.0);
    }
}
