//! The Warlord's wheel and "To me!" (docs/46, sections 3 and 7): the pure
//! half. Hold Q in first person and the mouse stops turning the view; its
//! motion moves a virtual cursor instead, and the slice that cursor leans
//! towards is the order given on release. Digits 1 to 9 while it is open
//! pick the control group; E is the "To me!" call. Which orders the slices
//! become, and how they are sent, is `take_command.rs`'s.
//!
//! Nothing here reads a clock, a window or the world: the caller passes the
//! wall-clock time (so neither the sandbox speed nor the tick rate changes
//! the half-second between orders) and whether sending is allowed (not
//! while the match is paused, held, catching up or rejoining).

use std::time::Duration;

use glam::Vec2;

/// Mouse counts the virtual cursor must be from the middle before any slice
/// is chosen: releasing inside it does nothing.
pub const DEADZONE: f32 = 30.0;
/// The furthest the virtual cursor strays from the middle, so turning back
/// towards another slice takes a short flick, not a long drag.
pub const REACH: f32 = 110.0;
/// The shortest wall-clock gap between two orders from the wheel and E.
pub const MIN_GAP: Duration = Duration::from_millis(500);
/// "Every regiment of yours within" this many tiles of the hero is the
/// active group when no control group was recalled.
pub const NEAR_TILES: f32 = 30.0;

/// What the wheel can order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slice {
    /// Move to the hero and keep brigade.
    FollowMe,
    /// Stand fast.
    HoldHere,
    /// Attack-move to the ground point under the crosshair.
    AdvanceToMySight,
    /// Attack the enemy regiment under the crosshair.
    Charge,
    /// Pull back out of the fight in good order.
    FallBack,
    /// Shooters keep away from melee.
    Skirmish,
    /// Spears and pikes set against a charge.
    Brace,
    /// Move to the hero at the run.
    RunToMe,
}

/// The slices clockwise from the top of the wheel.
pub const SLICES: [Slice; 8] = [
    Slice::AdvanceToMySight,
    Slice::Charge,
    Slice::Skirmish,
    Slice::Brace,
    Slice::FallBack,
    Slice::RunToMe,
    Slice::FollowMe,
    Slice::HoldHere,
];

impl Slice {
    /// What the slice says on the wheel and in the status line.
    pub fn label(self) -> &'static str {
        match self {
            Slice::FollowMe => "Follow me",
            Slice::HoldHere => "Hold here",
            Slice::AdvanceToMySight => "Advance to my sight",
            Slice::Charge => "Charge",
            Slice::FallBack => "Fall back",
            Slice::Skirmish => "Skirmish",
            Slice::Brace => "Brace",
            Slice::RunToMe => "Run to me",
        }
    }
}

/// Where slice `i` is drawn, as a unit vector in screen space (y down),
/// slice 0 at the top and the rest clockwise.
pub fn slice_dir(i: usize) -> Vec2 {
    let a = i as f32 * std::f32::consts::TAU / SLICES.len() as f32;
    Vec2::new(a.sin(), -a.cos())
}

/// The slice a virtual cursor `v` (mouse counts, y down) leans towards, if
/// it is out of the dead zone.
pub fn slice_at(v: Vec2) -> Option<Slice> {
    if v.length() < DEADZONE {
        return None;
    }
    let n = SLICES.len() as f32;
    let turn = v.x.atan2(-v.y).rem_euclid(std::f32::consts::TAU);
    let step = std::f32::consts::TAU / n;
    let i = ((turn + step / 2.0) / step) as usize % SLICES.len();
    Some(SLICES[i])
}

/// Whether an order may go now, given when the last one did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permit {
    Go,
    /// Sending is closed (paused, held, catching up, rejoining).
    Closed,
    /// Another order went less than [`MIN_GAP`] ago.
    Limited,
}

/// What letting go of Q came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    /// The wheel was not open.
    Idle,
    /// No slice was chosen (the cursor stayed in the dead zone).
    Nothing,
    /// Sending is closed: nothing is ordered.
    Closed,
    /// Too soon after the last order: nothing is ordered.
    Limited,
    /// Order `slice` of the active group; `group` is the control group the
    /// digits picked, if one was.
    Order { slice: Slice, group: Option<usize> },
}

/// The wheel's state: open or not, the virtual cursor, the picked group and
/// when the last order went.
#[derive(Clone, Debug, Default)]
pub struct Wheel {
    open: bool,
    cursor: Vec2,
    group: Option<usize>,
    last_order: Option<Duration>,
}

impl Wheel {
    pub fn new() -> Wheel {
        Wheel::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Q went down: open the wheel with the cursor in the middle.
    pub fn open(&mut self) {
        self.open = true;
        self.cursor = Vec2::ZERO;
        self.group = None;
    }

    /// Esc, or the mouse was let go: close without ordering.
    pub fn cancel(&mut self) {
        self.open = false;
        self.cursor = Vec2::ZERO;
        self.group = None;
    }

    /// Raw mouse motion while open (counts, y down). The view does not turn.
    pub fn motion(&mut self, dx: f32, dy: f32) {
        if !self.open {
            return;
        }
        let v = self.cursor + Vec2::new(dx, dy);
        self.cursor = v.clamp_length_max(REACH);
    }

    /// The virtual cursor, for drawing.
    pub fn cursor(&self) -> Vec2 {
        self.cursor
    }

    /// The slice the cursor is on now.
    pub fn leaning(&self) -> Option<Slice> {
        slice_at(self.cursor)
    }

    /// A digit key while open: pick control group `digit` (1 to 9; the
    /// index into the control groups is the digit). True if taken.
    pub fn pick_group(&mut self, digit: usize) -> bool {
        if !self.open || !(1..=9).contains(&digit) {
            return false;
        }
        self.group = Some(digit);
        true
    }

    /// The group the digits picked.
    pub fn picked(&self) -> Option<usize> {
        self.group
    }

    /// Whether an order may go at wall-clock time `now`.
    pub fn permit(&self, now: Duration, sending: bool) -> Permit {
        if !sending {
            return Permit::Closed;
        }
        match self.last_order {
            Some(t) if now.saturating_sub(t) < MIN_GAP && now >= t => Permit::Limited,
            _ => Permit::Go,
        }
    }

    /// An order went at `now`: the next waits [`MIN_GAP`].
    pub fn sent(&mut self, now: Duration) {
        self.last_order = Some(now);
    }

    /// Q went up: close the wheel and say what it came to. `sending` is
    /// whether first person may send at all just now. This does not count
    /// the order as sent (a charge with no target sends nothing): the
    /// caller calls [`Wheel::sent`] once something went.
    pub fn release(&mut self, now: Duration, sending: bool) -> Release {
        if !self.open {
            return Release::Idle;
        }
        let slice = self.leaning();
        let group = self.group;
        self.cancel();
        let Some(slice) = slice else {
            return Release::Nothing;
        };
        match self.permit(now, sending) {
            Permit::Closed => Release::Closed,
            Permit::Limited => Release::Limited,
            Permit::Go => Release::Order { slice, group },
        }
    }
}

/// The active group: `picked` (the digit just pressed on the wheel), else
/// the control group last recalled, else `near` (your regiments close to
/// the hero). `keep` drops the dead, the hero's own regiment and others'.
/// A picked group that holds nobody is the answer as it stands (the player
/// named it); a recalled one that holds nobody gives way to `near`.
pub fn active_group<T: Copy>(
    picked: Option<usize>,
    recalled: Option<usize>,
    groups: &[Vec<T>],
    near: impl FnOnce() -> Vec<T>,
    keep: impl Fn(T) -> bool,
) -> Active<T> {
    let of = |n: usize| -> Vec<T> {
        (groups.get(n).into_iter().flatten().copied())
            .filter(|&t| keep(t))
            .collect()
    };
    if let Some(n) = picked {
        return Active {
            members: of(n),
            group: Some(n),
        };
    }
    if let Some(n) = recalled {
        let members = of(n);
        if !members.is_empty() {
            return Active {
                members,
                group: Some(n),
            };
        }
    }
    Active {
        members: near().into_iter().filter(|&t| keep(t)).collect(),
        group: None,
    }
}

/// Whom an order goes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Active<T> {
    pub members: Vec<T>,
    /// The control group they came from, if they came from one.
    pub group: Option<usize>,
}

/// Those of `items` (a thing and where it stands) within `radius` of `at`.
pub fn within<T>(at: Vec2, items: impl IntoIterator<Item = (T, Vec2)>, radius: f32) -> Vec<T> {
    items
        .into_iter()
        .filter(|(_, p)| p.distance(at) <= radius)
        .map(|(t, _)| t)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: Duration = Duration::from_secs(10);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn leaned(w: &mut Wheel, dx: f32, dy: f32) {
        w.open();
        w.motion(dx, dy);
    }

    #[test]
    fn each_direction_chooses_its_slice_and_the_middle_none() {
        // y is down on the screen: up is negative.
        let r = 60.0;
        let cases = [
            (0.0, -r, Slice::AdvanceToMySight),
            (r, -r, Slice::Charge),
            (r, 0.0, Slice::Skirmish),
            (r, r, Slice::Brace),
            (0.0, r, Slice::FallBack),
            (-r, r, Slice::RunToMe),
            (-r, 0.0, Slice::FollowMe),
            (-r, -r, Slice::HoldHere),
        ];
        for (x, y, want) in cases {
            assert_eq!(slice_at(Vec2::new(x, y)), Some(want), "({x}, {y})");
        }
        assert_eq!(slice_at(Vec2::ZERO), None);
        assert_eq!(slice_at(Vec2::new(DEADZONE - 1.0, 0.0)), None);
        assert_eq!(
            slice_at(Vec2::new(DEADZONE + 1.0, 0.0)),
            Some(Slice::Skirmish)
        );
    }

    #[test]
    fn slices_are_an_eighth_of_a_turn_wide_about_their_centres() {
        for (i, &s) in SLICES.iter().enumerate() {
            let d = slice_dir(i);
            assert_eq!(slice_at(d * 60.0), Some(s));
            // A little either side of the centre is still the slice.
            for off in [-0.35f32, 0.35] {
                let (sin, cos) = off.sin_cos();
                let v = Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos);
                assert_eq!(slice_at(v * 60.0), Some(s), "slice {i} off {off}");
            }
        }
        let mut seen: Vec<_> = SLICES.to_vec();
        seen.dedup();
        assert_eq!(seen.len(), 8);
    }

    #[test]
    fn the_cursor_is_clamped_so_a_flick_back_turns_it() {
        let mut w = Wheel::new();
        w.open();
        w.motion(5000.0, 0.0);
        assert!((w.cursor().length() - REACH).abs() < 0.01);
        assert_eq!(w.leaning(), Some(Slice::Skirmish));
        w.motion(-2.0 * REACH, 0.0);
        assert_eq!(w.leaning(), Some(Slice::FollowMe));
    }

    #[test]
    fn motion_while_closed_does_nothing() {
        let mut w = Wheel::new();
        w.motion(100.0, 0.0);
        assert_eq!(w.cursor(), Vec2::ZERO);
        assert!(!w.pick_group(3));
    }

    #[test]
    fn releasing_on_a_slice_orders_it_and_closes_the_wheel() {
        let mut w = Wheel::new();
        leaned(&mut w, 0.0, -80.0);
        assert!(w.is_open());
        assert_eq!(
            w.release(T0, true),
            Release::Order {
                slice: Slice::AdvanceToMySight,
                group: None
            }
        );
        assert!(!w.is_open());
        assert_eq!(w.release(T0, true), Release::Idle);
    }

    #[test]
    fn releasing_with_no_slice_chosen_does_nothing() {
        let mut w = Wheel::new();
        leaned(&mut w, 5.0, -5.0);
        assert_eq!(w.release(T0, true), Release::Nothing);
        assert!(!w.is_open());
        // And it left the rate limit alone.
        assert_eq!(w.permit(T0, true), Permit::Go);
    }

    #[test]
    fn esc_cancels() {
        let mut w = Wheel::new();
        leaned(&mut w, 0.0, -80.0);
        assert!(w.pick_group(2));
        w.cancel();
        assert!(!w.is_open());
        assert_eq!(w.picked(), None);
        assert_eq!(w.release(T0, true), Release::Idle);
        // Opened again, it starts clean.
        w.open();
        assert_eq!(w.leaning(), None);
        assert_eq!(w.picked(), None);
    }

    #[test]
    fn digits_one_to_nine_pick_the_group_and_release_names_it() {
        let mut w = Wheel::new();
        w.open();
        assert!(!w.pick_group(0));
        assert!(!w.pick_group(10));
        assert!(w.pick_group(4));
        assert!(w.pick_group(7));
        w.motion(0.0, 90.0);
        assert_eq!(
            w.release(T0, true),
            Release::Order {
                slice: Slice::FallBack,
                group: Some(7)
            }
        );
    }

    #[test]
    fn at_most_one_order_per_half_second() {
        let mut w = Wheel::new();
        leaned(&mut w, 0.0, -80.0);
        assert!(matches!(w.release(T0, true), Release::Order { .. }));
        w.sent(T0);
        leaned(&mut w, 0.0, -80.0);
        assert_eq!(w.release(T0 + ms(499), true), Release::Limited);
        // A refused release did not restart the wait.
        leaned(&mut w, 0.0, -80.0);
        assert!(matches!(
            w.release(T0 + ms(500), true),
            Release::Order { .. }
        ));
        // E shares the gap.
        assert_eq!(w.permit(T0 + ms(100), true), Permit::Limited);
        assert_eq!(w.permit(T0 + ms(500), true), Permit::Go);
    }

    #[test]
    fn an_order_that_found_no_target_does_not_start_the_wait() {
        let mut w = Wheel::new();
        leaned(&mut w, 60.0, -60.0);
        assert!(matches!(w.release(T0, true), Release::Order { .. }));
        // The caller sent nothing (no enemy under the crosshair): no `sent`.
        assert_eq!(w.permit(T0 + ms(10), true), Permit::Go);
    }

    #[test]
    fn no_order_when_the_gate_is_closed() {
        let mut w = Wheel::new();
        leaned(&mut w, 0.0, -80.0);
        assert_eq!(w.release(T0, false), Release::Closed);
        assert!(!w.is_open());
        assert_eq!(w.permit(T0, false), Permit::Closed);
        // Closed beats everything else, and a later open works again.
        w.sent(T0);
        assert_eq!(w.permit(T0 + ms(10), false), Permit::Closed);
        leaned(&mut w, 0.0, -80.0);
        assert!(matches!(
            w.release(T0 + ms(600), true),
            Release::Order { .. }
        ));
    }

    #[test]
    fn the_clock_stepping_back_never_locks_the_wheel() {
        let mut w = Wheel::new();
        w.sent(T0);
        assert_eq!(w.permit(T0 - ms(5), true), Permit::Go);
    }

    fn groups() -> Vec<Vec<u32>> {
        let mut g = vec![Vec::new(); 10];
        g[1] = vec![1, 2, 99];
        g[2] = vec![3];
        g[5] = vec![98, 97];
        g
    }

    fn keep(t: u32) -> bool {
        t < 90 && t != 2
    }

    #[test]
    fn the_active_group_is_the_picked_one_first() {
        let a = active_group(Some(2), Some(1), &groups(), || vec![50], keep);
        assert_eq!(
            a,
            Active {
                members: vec![3],
                group: Some(2)
            }
        );
    }

    #[test]
    fn the_active_group_is_the_last_recalled_one_else_the_near_regiments() {
        let a = active_group(None, Some(1), &groups(), || vec![50], keep);
        // The dead (99) and the hero's own (2) are dropped.
        assert_eq!(
            a,
            Active {
                members: vec![1],
                group: Some(1)
            }
        );
        let b = active_group(None, None, &groups(), || vec![50, 51, 2], keep);
        assert_eq!(
            b,
            Active {
                members: vec![50, 51],
                group: None
            }
        );
    }

    #[test]
    fn an_empty_recalled_group_gives_way_but_an_empty_picked_one_does_not() {
        let g = groups();
        let a = active_group(None, Some(5), &g, || vec![50], keep);
        assert_eq!(a.members, vec![50]);
        assert_eq!(a.group, None);
        let b = active_group(Some(5), None, &g, || vec![50], keep);
        assert!(b.members.is_empty());
        assert_eq!(b.group, Some(5));
        let c = active_group(Some(9), None, &g, || vec![50], keep);
        assert!(c.members.is_empty());
    }

    #[test]
    fn near_means_within_thirty_tiles_of_the_hero() {
        let at = Vec2::new(100.0, 100.0);
        let items = [
            (1, Vec2::new(100.0, 130.0)),
            (2, Vec2::new(100.0, 130.1)),
            (3, Vec2::new(80.0, 80.0)),
            (4, Vec2::new(10.0, 10.0)),
        ];
        assert_eq!(within(at, items, NEAR_TILES), vec![1, 3]);
    }
}
