//! A ranged hero in first person (docs/46, 6.5 and 12): the Onmyoji and the
//! Refractor. The pure half: what the crosshair says about the reload (a
//! sweep round its four arms), how truer a crouch makes the shot, which
//! volleys are the hero's own and whether one hurt, and when a near soldier
//! is left undrawn so the eye is never inside one. `take_command.rs` reads
//! the world and draws it.
//!
//! Nothing here changes a rule of the sim: the numbers mirror
//! `combat::aimed_volley` (a crouch adds `STEADY_ACCURACY` points to at most
//! `MAX_ACCURACY`; a shot on the move is refused).

use gc_sim::events::VolleyId;
use gc_sim::steering::{MAX_ACCURACY, STEADY_ACCURACY};
use gc_ui::Rect;
use gc_ui::draw::{text_height, text_width};
use glam::Vec2;

/// Said while a shot let go on the move is held back: the sim refuses an
/// aimed shot to a hero whose legs are going (walking, sprinting, dodging).
pub const STAND_OR_CROUCH: &str = "Stand or crouch to shoot";

/// How long after loosing a volley a ranged hero's regiment is still its
/// own (a volley this old that never landed is forgotten), in ticks.
const FORGET_TICKS: u32 = 30 * gc_sim::TICKS_PER_SECOND;

/// Friendly soldiers this close to the eye (tiles) are not drawn: a soldier
/// shoved through the hero would fill the view (docs/46, 4.6). Well beyond
/// the near plane (0.12) and inside one side of the smallest hero footprint
/// (the Ronin's and Onmyoji's 1.0 by 1.0).
pub const NEAR_EYE_HIDE: f32 = 0.6;

/// The accuracy of a shot the hero would loose now: `base` from the roster,
/// with a crouch's steady points (the sim's `steadied`).
pub fn aim_percent(base: u8, crouch: bool) -> u8 {
    if !crouch {
        return base;
    }
    let more = (u32::from(base) + STEADY_ACCURACY).min(MAX_ACCURACY);
    u32::from(base).max(more) as u8
}

/// The words beside the crosshair: the accuracy, and that it is steady.
pub fn aim_text(base: u8, crouch: bool) -> String {
    let n = aim_percent(base, crouch);
    if crouch {
        format!("Steady {n}%")
    } else {
        format!("Aim {n}%")
    }
}

/// How far the crosshair's arms stand apart for want of aim, in pixels
/// beyond the rest gap: none at 95% (the most any shot has), a few at 70.
/// A crouch tightens it, which is what shows the steadiness.
pub fn spread_px(accuracy: u8) -> i32 {
    (i32::from(100 - accuracy.min(100)) / 10).clamp(0, 4)
}

/// Where the aim words go: right of the crosshair, level with it, clear of
/// the stamina bar (under it) and the arms at their widest.
pub fn aim_rect(cx: i32, cy: i32, text: &str) -> Rect {
    let w = text_width(text, 1) + 8;
    Rect::new(cx + 26, cy - text_height(1) / 2 - 2, w, text_height(1) + 4)
}

/// How far a reload has come, 0 (just loosed) to 1 (ready). `now` is the
/// sim time in ticks (fractional between turns), `last` the tick of the
/// hero's last volley (none seen: ready). The sim keeps the reload private,
/// so this is the unit's reload time from the last volley seen; a Castle
/// Wall's loopholes or an inspiring ability that shorten it show as a
/// sweep that finishes a little late.
pub fn reload_progress(now: f32, last: Option<u32>, reload_ticks: u16) -> f32 {
    let Some(last) = last else {
        return 1.0;
    };
    if reload_ticks == 0 {
        return 1.0;
    }
    ((now - last as f32) / f32::from(reload_ticks)).clamp(0.0, 1.0)
}

/// The crosshair's four arms, clockwise from the top, open `open` pixels for
/// a hit and `spread` for want of aim.
pub fn arms(cx: i32, cy: i32, open: i32, spread: i32) -> [Rect; 4] {
    let out = open + spread;
    [
        Rect::new(cx - 1, cy - 9 - out, 2, 6),
        Rect::new(cx + 4 + out, cy - 1, 6, 2),
        Rect::new(cx - 1, cy + 4 + out, 2, 6),
        Rect::new(cx - 9 - out, cy - 1, 6, 2),
    ]
}

/// How much of arm `i` (0 to 3, clockwise from the top) a reload `progress`
/// has lit: the arms fill one after another.
pub fn arm_fill(i: usize, progress: f32) -> f32 {
    (progress.clamp(0.0, 1.0) * 4.0 - i as f32).clamp(0.0, 1.0)
}

/// The lit part of arm `rect` (arm `i`) at `fill`: from the arm's outer end
/// in, at least a pixel once begun.
pub fn arm_lit(rect: Rect, i: usize, fill: f32) -> Rect {
    if fill <= 0.0 {
        return Rect::new(rect.x, rect.y, 0, 0);
    }
    let fill = fill.clamp(0.0, 1.0);
    match i {
        // Top and bottom arms are tall.
        0 | 2 => {
            let h = ((rect.h as f32 * fill).ceil() as i32).clamp(1, rect.h);
            let y = if i == 0 { rect.y } else { rect.bottom() - h };
            Rect::new(rect.x, y, rect.w, h)
        }
        _ => {
            let w = ((rect.w as f32 * fill).ceil() as i32).clamp(1, rect.w);
            let x = if i == 3 { rect.x } else { rect.right() - w };
            Rect::new(x, rect.y, w, rect.h)
        }
    }
}

/// The hero's own volleys, as the world lists them each tick: which are in
/// the air, when the last one left, and whether one that came down hurt.
#[derive(Clone, Debug, Default)]
pub struct Shots {
    mine: Vec<VolleyId>,
    last: Option<u32>,
}

/// What a landing volley was to the hero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    /// Not the hero's.
    Other,
    /// The hero's, and it came down on nothing.
    Missed,
    /// The hero's, and soldiers fell to it.
    Hit,
}

impl Shots {
    /// A fresh match or a new hero: forget everything.
    pub fn clear(&mut self) {
        *self = Shots::default();
    }

    /// The tick the hero's last volley left on, if one was seen.
    pub fn last(&self) -> Option<u32> {
        self.last
    }

    /// A volley in the air this tick, and whether the hero loosed it.
    pub fn seen(&mut self, id: VolleyId, mine: bool) {
        if !mine {
            return;
        }
        if !self.mine.contains(&id) {
            self.mine.push(id);
        }
        self.last = Some(self.last.map_or(id.launch_tick, |l| l.max(id.launch_tick)));
    }

    /// A volley came down having felled `lost` soldiers.
    pub fn landed(&mut self, id: VolleyId, lost: u16) -> Landing {
        let Some(at) = self.mine.iter().position(|v| *v == id) else {
            return Landing::Other;
        };
        self.mine.swap_remove(at);
        if lost > 0 {
            Landing::Hit
        } else {
            Landing::Missed
        }
    }

    /// Forget volleys that never reported a landing (the target gone, the
    /// slot reused): older than [`FORGET_TICKS`] at `now`.
    pub fn prune(&mut self, now: u32) {
        self.mine
            .retain(|v| now.saturating_sub(v.launch_tick) <= FORGET_TICKS);
    }
}

/// Whether a soldier at `soldier` is left undrawn for an eye at `eye`
/// (friendly soldiers only; the caller says which).
pub fn hides_near_eye(eye: Vec2, soldier: Vec2) -> bool {
    eye.distance_squared(soldier) < NEAR_EYE_HIDE * NEAR_EYE_HIDE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vol(slot: u32, launch_tick: u32) -> VolleyId {
        VolleyId { slot, launch_tick }
    }

    #[test]
    fn a_crouch_adds_the_sims_steady_points_up_to_its_cap() {
        // The Onmyoji's 70 and the Refractor's 80, as `steadied` gives them.
        assert_eq!(aim_percent(70, false), 70);
        assert_eq!(aim_percent(70, true), 80);
        assert_eq!(aim_percent(80, true), 90);
        // Capped at 95, and never lowered.
        assert_eq!(aim_percent(90, true), 95);
        assert_eq!(aim_percent(97, true), 97);
        assert_eq!(aim_text(70, true), "Steady 80%");
        assert_eq!(aim_text(70, false), "Aim 70%");
    }

    #[test]
    fn the_crosshair_tightens_with_aim_and_a_crouch_shows_it() {
        let loose = spread_px(aim_percent(70, false));
        let steady = spread_px(aim_percent(70, true));
        assert!(steady < loose, "{steady} {loose}");
        assert_eq!(spread_px(95), 0);
        assert!(spread_px(0) <= 4);
        let a = arms(100, 100, 0, loose);
        let b = arms(100, 100, 0, steady);
        assert!(a[0].y < b[0].y && a[3].x < b[3].x);
    }

    #[test]
    fn the_reload_is_a_fraction_of_the_units_reload_since_the_last_volley() {
        // The Onmyoji's 2.5 s is 50 ticks.
        assert_eq!(reload_progress(1000.0, None, 50), 1.0);
        assert_eq!(reload_progress(100.0, Some(100), 50), 0.0);
        assert!((reload_progress(125.0, Some(100), 50) - 0.5).abs() < 1e-6);
        // Between ticks the sweep is fractional, not whole seconds.
        assert!(reload_progress(110.5, Some(100), 50) > reload_progress(110.0, Some(100), 50));
        assert_eq!(reload_progress(400.0, Some(100), 50), 1.0);
        // A clock a hair behind the launch (an interpolated frame).
        assert_eq!(reload_progress(99.5, Some(100), 50), 0.0);
        assert_eq!(reload_progress(10.0, Some(0), 0), 1.0);
    }

    #[test]
    fn the_arms_fill_one_after_another_and_stay_inside_their_boxes() {
        assert_eq!(arm_fill(0, 0.0), 0.0);
        assert_eq!(arm_fill(0, 0.25), 1.0);
        assert_eq!(arm_fill(1, 0.25), 0.0);
        assert!((arm_fill(1, 0.375) - 0.5).abs() < 1e-6);
        assert_eq!(arm_fill(3, 1.0), 1.0);
        let boxes = arms(640, 360, 3, 2);
        for (i, r) in boxes.iter().enumerate() {
            assert_eq!(arm_lit(*r, i, 0.0).w * arm_lit(*r, i, 0.0).h, 0);
            for f in [0.05, 0.5, 1.0] {
                let l = arm_lit(*r, i, f);
                assert!(l.w >= 1 && l.h >= 1);
                assert!(l.x >= r.x && l.right() <= r.right());
                assert!(l.y >= r.y && l.bottom() <= r.bottom());
            }
            assert_eq!(arm_lit(*r, i, 1.0), *r);
        }
        // The outer end lights first.
        assert_eq!(arm_lit(boxes[0], 0, 0.1).y, boxes[0].y);
        assert_eq!(arm_lit(boxes[2], 2, 0.1).bottom(), boxes[2].bottom());
    }

    #[test]
    fn the_aim_words_clear_the_arms_and_the_stamina_bar_at_720p() {
        let (cx, cy) = (640, 360);
        let text = aim_text(70, true);
        let r = aim_rect(cx, cy, &text);
        // Beyond the widest arm (a hit open of 5 and the loosest spread).
        let widest = arms(cx, cy, 5, 4)[1];
        assert!(r.x > widest.right());
        let bar = crate::person_hud::stamina_rect(cx, cy);
        assert!(r.bottom() < bar.y || r.x > bar.right());
        assert!(r.right() < 1280 && r.x > 0);
    }

    #[test]
    fn the_refusal_line_fits_under_the_crosshair_at_720p_and_in_a_narrow_window() {
        for screen in [(1280, 720), (854, 480)] {
            let text = crate::person_hud::status_text(STAND_OR_CROUCH, screen.0);
            assert_eq!(text, STAND_OR_CROUCH, "not cut at {screen:?}");
            let r = crate::person_hud::status_rect(screen, &text);
            assert!(r.x >= 0 && r.right() <= screen.0 && r.bottom() <= screen.1);
        }
    }

    #[test]
    fn a_volley_is_the_heros_from_launch_to_landing_and_a_kill_is_a_hit() {
        let mut s = Shots::default();
        s.seen(vol(3, 100), true);
        s.seen(vol(3, 100), true);
        s.seen(vol(5, 101), false);
        assert_eq!(s.last(), Some(100));
        assert_eq!(s.landed(vol(5, 101), 4), Landing::Other);
        assert_eq!(s.landed(vol(3, 100), 0), Landing::Missed);
        // Gone once it landed: a second report is not the hero's.
        assert_eq!(s.landed(vol(3, 100), 2), Landing::Other);
        s.seen(vol(3, 160), true);
        assert_eq!(s.last(), Some(160));
        assert_eq!(s.landed(vol(3, 160), 2), Landing::Hit);
        // A reused slot at another launch tick is a different volley.
        s.seen(vol(3, 200), true);
        assert_eq!(s.landed(vol(3, 100), 2), Landing::Other);
    }

    #[test]
    fn a_volley_that_never_lands_is_forgotten() {
        let mut s = Shots::default();
        s.seen(vol(1, 100), true);
        s.prune(100 + FORGET_TICKS);
        assert_eq!(s.landed(vol(1, 100), 1), Landing::Hit);
        s.seen(vol(2, 100), true);
        s.prune(101 + FORGET_TICKS);
        assert_eq!(s.landed(vol(2, 100), 1), Landing::Other);
        s.clear();
        assert_eq!(s.last(), None);
    }

    #[test]
    fn the_near_eye_cull_leaves_the_near_plane_clear_and_spares_the_distance() {
        let eye = Vec2::new(10.0, 10.0);
        assert!(hides_near_eye(eye, eye));
        assert!(hides_near_eye(eye, eye + Vec2::new(0.59, 0.0)));
        assert!(!hides_near_eye(eye, eye + Vec2::new(0.61, 0.0)));
        // Well clear of the first person near plane (0.12).
        const { assert!(NEAR_EYE_HIDE > 0.12 * 4.0) };
    }

    /// Every field hero's footprint, read from the rosters: a hero is a
    /// single-model regiment whose block is its spacing. The eye stands at
    /// the middle of it and the hero's own body is not drawn in first person
    /// at all, so the eye is never inside a model; what remains is that the
    /// cull for others stays within one side of the block and the near plane
    /// stays inside the block's nearest edge.
    #[test]
    fn the_cull_stays_inside_every_heros_footprint() {
        let rosters = [
            include_str!("../../../data/rosters/ember_clans.ron"),
            include_str!("../../../data/rosters/brood.ron"),
            include_str!("../../../data/rosters/choir.ron"),
            include_str!("../../../data/rosters/carrion_concord.ron"),
        ];
        let mut heroes = Vec::new();
        for text in rosters {
            let mut name = None;
            let (mut models, mut file) = (0, None);
            for line in text.lines().map(str::trim) {
                if let Some(n) = line.strip_prefix("name: \"The ") {
                    name = Some(n.trim_end_matches("\",").to_string());
                    (models, file) = (0, None);
                } else if let Some(v) = line.strip_prefix("models: ") {
                    models = v.trim_end_matches(',').parse().unwrap_or(0);
                } else if let Some(v) = line.strip_prefix("file_spacing: ") {
                    file = v.trim_end_matches(',').parse::<f32>().ok();
                } else if let Some(v) = line.strip_prefix("rank_spacing: ") {
                    let rank = v.trim_end_matches(',').parse::<f32>().ok();
                    if let (Some(n), 1, Some(f), Some(r)) = (&name, models, file, rank) {
                        heroes.push((n.clone(), f, r));
                    }
                }
            }
        }
        for want in ["Daimyo", "Ronin", "Onmyoji", "Refractor", "Devourer"] {
            assert!(heroes.iter().any(|h| h.0 == want), "{want} not found");
        }
        let largest = heroes.iter().map(|h| h.1 * h.2).fold(0.0, f32::max);
        assert!(largest >= 1.75 * 2.5 - 1e-3, "the Devourer is the largest");
        for (name, w, d) in &heroes {
            let half = w.min(*d) / 2.0;
            assert!(
                NEAR_EYE_HIDE <= w.max(*d),
                "{name} {w}x{d}: cull {NEAR_EYE_HIDE}"
            );
            // The eye sits at the centre, so the nearest of its own block's
            // edges is `half` away: far behind the 0.12 near plane.
            assert!(half > 0.12 * 3.0, "{name}");
        }
    }
}
