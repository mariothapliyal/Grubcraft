//! The 3D world's resolution, chosen as the game runs: full while the GPU
//! keeps up with the frame cap, lower only while it cannot, so a machine with
//! integrated graphics keeps a steady frame rate instead of stuttering, and a
//! machine with room to spare never sees a difference. The interface is
//! always drawn at full resolution; the world is scaled up and sharpened
//! under it (`Renderer::set_world_scale`).
//!
//! It reads the GPU's own time for each frame (`Renderer::gpu_times`), half
//! a second at a time. Where the GPU cannot time its passes the world stays
//! at full resolution.
//!
//! High and Ultra never lower the resolution; the [`Governor`] below is what
//! holds them to the frame time instead. It reads the same windows, and when
//! the frames stay over the target it switches off one of the looks that
//! cost most, the heaviest first, and tells the player which (the Settings
//! screen and the dev overlay show it). It is the same controller in the
//! sense that matters: one reading of the GPU's time, one set of windows,
//! one rule of hysteresis, so the two never act on a frame at once (the
//! game runs the one the preset asks for).

use gc_ui::settings::GraphicsPreset;

/// Frames measured before each decision (about half a second at 60 fps).
pub const WINDOW_FRAMES: u32 = 30;
/// How many windows in a row must show room to spare before the
/// resolution goes back up, so it does not flicker between two steps.
const CALM_WINDOWS: u32 = 4;
/// The most the scale falls, and rises, in one window.
const MOST_DOWN: f32 = 0.15;
const MOST_UP: f32 = 0.05;

/// What a preset asks of the resolution: the lowest scale it goes to, and
/// how much of each frame's time the GPU should be busy for at most.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub floor: f32,
    pub busy: f32,
}

/// What `preset` asks for; `None` for a fixed full resolution (High and
/// Ultra).
pub fn aim(preset: GraphicsPreset) -> Option<Aim> {
    match preset {
        GraphicsPreset::High | GraphicsPreset::Ultra => None,
        // Lower only when the frames fall behind.
        GraphicsPreset::Balanced => Some(Aim {
            floor: 0.7,
            busy: 0.85,
        }),
        // Keep the GPU half idle, for the battery's sake and a cooler laptop.
        GraphicsPreset::Battery => Some(Aim {
            floor: 0.5,
            busy: 0.5,
        }),
    }
}

#[derive(Clone, Debug)]
pub struct AutoResolution {
    scale: f32,
    calm: u32,
}

impl Default for AutoResolution {
    fn default() -> Self {
        AutoResolution {
            scale: 1.0,
            calm: 0,
        }
    }
}

impl AutoResolution {
    #[cfg(test)]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// After a window of frames whose GPU work averaged `gpu_ms`, with
    /// `budget_ms` a frame to draw in (the frame cap's, or the screen's):
    /// the scale to draw the world at next. Pixel work goes with the square
    /// of the scale, but not all of a frame's work is pixels, so each step
    /// is kept small and the next window shows what it did.
    pub fn update(&mut self, gpu_ms: f32, budget_ms: f32, aim: Option<Aim>) -> f32 {
        let Some(aim) = aim.filter(|_| gpu_ms > 0.0 && budget_ms > 0.0) else {
            self.scale = 1.0;
            self.calm = 0;
            return self.scale;
        };
        let target = budget_ms * aim.busy;
        if gpu_ms > target {
            self.calm = 0;
            let fit = self.scale * (target / gpu_ms).sqrt();
            self.scale = fit.max(self.scale - MOST_DOWN);
        } else if gpu_ms < target * 0.7 && self.scale < 1.0 {
            // Room to spare: a step up once it has lasted, if that step
            // would still fit.
            self.calm += 1;
            let up = (self.scale + MOST_UP).min(1.0);
            let after = gpu_ms * (up / self.scale).powi(2);
            if self.calm >= CALM_WINDOWS && after < target {
                self.scale = up;
                self.calm = 0;
            }
        } else {
            self.calm = 0;
        }
        self.scale = self.scale.clamp(aim.floor, 1.0);
        self.scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BALANCED: Option<Aim> = Some(Aim {
        floor: 0.7,
        busy: 0.85,
    });

    #[test]
    fn a_gpu_that_keeps_up_stays_at_full_resolution() {
        let mut r = AutoResolution::default();
        for _ in 0..100 {
            assert_eq!(r.update(12.0, 16.7, BALANCED), 1.0);
        }
    }

    #[test]
    fn a_gpu_that_falls_behind_draws_the_world_smaller_but_not_below_the_floor() {
        let mut r = AutoResolution::default();
        let first = r.update(20.0, 16.7, BALANCED);
        assert!((0.85..1.0).contains(&first), "{first}");
        for _ in 0..20 {
            r.update(40.0, 16.7, BALANCED);
        }
        assert_eq!(r.scale(), 0.7);
    }

    #[test]
    fn it_climbs_back_slowly_once_there_is_room() {
        let mut r = AutoResolution::default();
        r.update(25.0, 16.7, BALANCED);
        let low = r.scale();
        // Three calm windows are not enough to move.
        for _ in 0..CALM_WINDOWS - 1 {
            assert_eq!(r.update(6.0, 16.7, BALANCED), low);
        }
        assert!(r.update(6.0, 16.7, BALANCED) > low);
        for _ in 0..200 {
            r.update(6.0, 16.7, BALANCED);
        }
        assert_eq!(r.scale(), 1.0);
    }

    #[test]
    fn high_and_untimed_gpus_draw_at_full_resolution() {
        let mut r = AutoResolution::default();
        r.update(40.0, 16.7, BALANCED);
        assert_eq!(r.update(40.0, 16.7, None), 1.0);
        r.update(40.0, 16.7, BALANCED);
        assert_eq!(r.update(0.0, 16.7, BALANCED), 1.0);
    }
}

// ---------------------------------------------------------------------------
// The governor: High and Ultra shed looks instead of resolution.

/// What the governor can take away, in the order it does: Ultra's heaviest
/// extras first (the renderer's `SHED_ORDER`), then the Ultra tier itself
/// (down to High's looks), and for High the looks above Balanced's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// This many of Ultra's extras are off (`gc_render::SHED_ORDER`).
    Extras(u8),
    /// Ultra's tier is off: High's looks, with Ultra's ground textures gone.
    High,
    /// High's tier is off: Balanced's picture.
    Standard,
}

/// Windows over the target, in a row, before a look is shed (a second and a
/// half at 60 fps): a hitch of a map loading or a battle's first volley is
/// not a reason.
const HOT_WINDOWS: u32 = 3;
/// The fewest windows between two changes (ten seconds), so a step is judged
/// by what it did before the next one is taken.
const MIN_DWELL: u32 = 20;
/// Windows of room (under `RESTORE_BELOW` of the target) before a look comes
/// back: a minute, then one at a time.
const RESTORE_WINDOWS: u32 = 120;
const RESTORE_BELOW: f32 = 0.6;
/// Shed again within this many windows (twenty seconds) of a look coming
/// back, and it is not given another chance this session.
const RELAPSE_WINDOWS: u32 = 40;
/// The share of the frame's time the GPU may be busy, at most.
const GOVERN_BUSY: f32 = 0.9;

/// The frame-time governor for High and Ultra: a pure state machine, fed one
/// reading of the GPU's average frame time per window (`WINDOW_FRAMES`
/// frames) and answering with how much is shed. Balanced and Battery are
/// not governed (they lower the resolution instead) and always answer 0.
#[derive(Clone, Debug)]
pub struct Governor {
    /// How many steps of the ladder are shed.
    level: u8,
    hot: u32,
    calm: u32,
    /// Windows since the level last changed.
    since_change: u32,
    /// Windows since a look last came back, while that is recent.
    since_restore: Option<u32>,
    /// The lowest level a restore may go back to this session: a look that
    /// was shed again soon after it came back stays off.
    floor: u8,
}

impl Default for Governor {
    fn default() -> Self {
        Governor {
            level: 0,
            hot: 0,
            calm: 0,
            since_change: MIN_DWELL,
            since_restore: None,
            floor: 0,
        }
    }
}

/// How many steps the ladder has for `preset`: Ultra's extras and then its
/// tier, High's tier, none for the others.
pub fn ladder_len(preset: GraphicsPreset) -> u8 {
    match preset {
        GraphicsPreset::Ultra => gc_render::SHED_STEPS + 1,
        GraphicsPreset::High => 1,
        GraphicsPreset::Balanced | GraphicsPreset::Battery => 0,
    }
}

impl Governor {
    /// How many steps are shed.
    pub fn level(&self) -> u8 {
        self.level
    }

    /// What is held back at the current level for `preset`, or `None` when
    /// nothing is.
    pub fn held(&self, preset: GraphicsPreset) -> Option<Held> {
        let level = self.level.min(ladder_len(preset));
        match (preset, level) {
            (_, 0) => None,
            (GraphicsPreset::Ultra, l) if l > gc_render::SHED_STEPS => Some(Held::High),
            (GraphicsPreset::Ultra, l) => Some(Held::Extras(l)),
            (GraphicsPreset::High, _) => Some(Held::Standard),
            _ => None,
        }
    }

    /// A new session of play: nothing is remembered but the lesson that a
    /// look which came back and was shed again stays off.
    pub fn start_over(&mut self) {
        self.level = 0;
        self.hot = 0;
        self.calm = 0;
        self.since_change = MIN_DWELL;
        self.since_restore = None;
    }

    /// After a window whose frames took `gpu_ms` of GPU time on average,
    /// with `budget_ms` a frame to draw in: how many steps to have shed.
    /// A reading of 0 (the GPU cannot time its passes) changes nothing
    /// and sheds nothing.
    pub fn update(&mut self, gpu_ms: f32, budget_ms: f32, preset: GraphicsPreset) -> u8 {
        let top = ladder_len(preset);
        self.level = self.level.min(top);
        self.since_change = self.since_change.saturating_add(1);
        if let Some(w) = &mut self.since_restore {
            *w += 1;
            if *w > RELAPSE_WINDOWS {
                self.since_restore = None;
            }
        }
        if top == 0 || gpu_ms <= 0.0 || budget_ms <= 0.0 {
            self.hot = 0;
            self.calm = 0;
            return self.level;
        }
        let target = budget_ms * GOVERN_BUSY;
        if gpu_ms > target {
            self.calm = 0;
            self.hot += 1;
            if self.hot >= HOT_WINDOWS && self.level < top && self.since_change >= MIN_DWELL {
                self.level += 1;
                // A look that comes back and goes again within moments is
                // not worth having: it stays off.
                if self.since_restore.take().is_some() {
                    self.floor = self.floor.max(self.level);
                }
                self.hot = 0;
                self.since_change = 0;
            }
        } else if gpu_ms < target * RESTORE_BELOW && self.level > self.floor {
            self.hot = 0;
            self.calm += 1;
            if self.calm >= RESTORE_WINDOWS && self.since_change >= MIN_DWELL {
                self.level -= 1;
                self.calm = 0;
                self.since_change = 0;
                self.since_restore = Some(0);
            }
        } else {
            self.hot = 0;
            self.calm = 0;
        }
        self.level
    }
}

/// The tier and extras to draw at: what `preset` asks for, less what the
/// governor has shed at `level`.
pub fn drawn(preset: GraphicsPreset, level: u8) -> (gc_render::Tier, u8) {
    use gc_render::Tier;
    match (preset, level) {
        (GraphicsPreset::Ultra, l) if l > gc_render::SHED_STEPS => (Tier::High, 0),
        (GraphicsPreset::Ultra, l) => (Tier::Ultra, l),
        (GraphicsPreset::High, 0) => (Tier::High, 0),
        (GraphicsPreset::High, _) => (Tier::Standard, 0),
        _ => (Tier::Standard, 0),
    }
}

/// The line the Settings screen and the overlay say when the governor has
/// stepped down, so the picture never quietly differs from the preset.
pub fn held_line(preset: GraphicsPreset, held: Held) -> String {
    match held {
        Held::Extras(n) => {
            let n = usize::from(n).min(gc_render::SHED_ORDER.len());
            let off = &gc_render::SHED_ORDER[..n];
            let what = if n <= 2 {
                off.join(", ")
            } else {
                format!("{}, {} and {} more", off[0], off[1], n - 2)
            };
            format!(
                "{} is easing off to hold the frame rate: {what} off.",
                preset.name()
            )
        }
        Held::High => {
            "Ultra has eased down to High's looks to hold the frame rate; it tries again later."
                .to_string()
        }
        Held::Standard => {
            "High has eased down to Balanced's looks to hold the frame rate; it tries again later."
                .to_string()
        }
    }
}

/// What the GPU and its driver allow, found once at start-up. Pure data and
/// a pure rule, so the menu's offer is testable without a GPU.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// The GPU times its passes (the governor reads nothing without it).
    pub timed: bool,
    /// A software renderer (a CPU standing in for a GPU), where every look
    /// costs far more than on a real one.
    pub software: bool,
}

impl Capabilities {
    pub fn probe(timed: bool, software: bool) -> Capabilities {
        Capabilities { timed, software }
    }

    /// Whether the Settings menu offers Ultra: the governor needs the
    /// GPU's own times to hold it to the frame time, and a software renderer
    /// could never hold it. (`--quality ultra` and a saved setting still work
    /// anywhere, for tests and screenshots.)
    pub fn offers_ultra(self) -> bool {
        self.timed && !self.software
    }
}

#[cfg(test)]
mod capability_tests {
    use super::*;

    #[test]
    fn ultra_is_offered_only_on_a_real_gpu_that_times_its_passes() {
        let real = Capabilities::probe(true, false);
        assert!(real.offers_ultra());
        assert!(Capabilities::probe(true, false).offers_ultra());
        assert!(!Capabilities::probe(false, false).offers_ultra());
        assert!(!Capabilities::probe(true, true).offers_ultra());
        assert!(!Capabilities::default().offers_ultra());
    }

    #[test]
    fn what_is_drawn_follows_the_ladder() {
        use gc_render::Tier;
        assert_eq!(drawn(GraphicsPreset::Ultra, 0), (Tier::Ultra, 0));
        assert_eq!(drawn(GraphicsPreset::Ultra, 3), (Tier::Ultra, 3));
        assert_eq!(drawn(GraphicsPreset::Ultra, 6), (Tier::High, 0));
        assert_eq!(drawn(GraphicsPreset::High, 0), (Tier::High, 0));
        assert_eq!(drawn(GraphicsPreset::High, 1), (Tier::Standard, 0));
        assert_eq!(drawn(GraphicsPreset::Balanced, 4), (Tier::Standard, 0));
    }

    #[test]
    fn the_line_for_the_player_names_what_is_off() {
        let line = held_line(GraphicsPreset::Ultra, Held::Extras(2));
        assert!(
            line.contains("bark reach") && line.contains("ground relief"),
            "{line}"
        );
        assert!(!line.contains("rain rings"), "{line}");
        // Every line fits the Settings screen (104 characters of 8 px).
        for n in 0..=7 {
            for (p, h) in [
                (GraphicsPreset::Ultra, Held::Extras(n)),
                (GraphicsPreset::Ultra, Held::High),
                (GraphicsPreset::High, Held::Standard),
            ] {
                assert!(
                    held_line(p, h).chars().count() <= 104,
                    "{}",
                    held_line(p, h)
                );
            }
        }
        assert!(held_line(GraphicsPreset::Ultra, Held::High).contains("High"));
    }
}

#[cfg(test)]
mod governor_tests {
    use super::*;

    const BUDGET: f32 = 16.7;

    /// A GPU whose frame costs `base` plus `step` for each look still on.
    fn gpu(base: f32, step: f32, level: u8, top: u8) -> f32 {
        base + step * f32::from(top - level)
    }

    #[test]
    fn balanced_and_battery_shed_nothing() {
        for preset in [GraphicsPreset::Balanced, GraphicsPreset::Battery] {
            let mut g = Governor::default();
            for _ in 0..500 {
                assert_eq!(g.update(60.0, BUDGET, preset), 0);
            }
            assert_eq!(g.held(preset), None);
        }
    }

    #[test]
    fn a_gpu_with_room_sheds_nothing() {
        let mut g = Governor::default();
        for _ in 0..500 {
            assert_eq!(g.update(11.0, BUDGET, GraphicsPreset::Ultra), 0);
        }
        // Nor does one that cannot time its passes.
        for _ in 0..500 {
            assert_eq!(g.update(0.0, BUDGET, GraphicsPreset::Ultra), 0);
        }
    }

    #[test]
    fn a_hitch_is_not_a_reason() {
        let mut g = Governor::default();
        for _ in 0..HOT_WINDOWS - 1 {
            g.update(40.0, BUDGET, GraphicsPreset::Ultra);
        }
        g.update(10.0, BUDGET, GraphicsPreset::Ultra);
        for _ in 0..HOT_WINDOWS - 1 {
            g.update(40.0, BUDGET, GraphicsPreset::Ultra);
        }
        assert_eq!(g.level(), 0);
    }

    #[test]
    fn it_sheds_in_order_one_step_at_a_time_and_no_faster_than_the_dwell() {
        let mut g = Governor::default();
        let mut last = 0;
        let mut changed_at = Vec::new();
        for w in 0..400u32 {
            let l = g.update(60.0, BUDGET, GraphicsPreset::Ultra);
            assert!(l == last || l == last + 1, "{last} -> {l}");
            if l != last {
                changed_at.push(w);
                last = l;
            }
        }
        // All of Ultra's extras, then the tier: six steps, and no more.
        assert_eq!(last, gc_render::SHED_STEPS + 1);
        assert_eq!(changed_at.len(), 6);
        // The first needs only the hot windows; the rest wait out the dwell.
        assert_eq!(changed_at[0], HOT_WINDOWS - 1);
        for pair in changed_at.windows(2) {
            assert!(pair[1] - pair[0] >= MIN_DWELL, "{pair:?}");
        }
        assert_eq!(g.held(GraphicsPreset::Ultra), Some(Held::High));
    }

    #[test]
    fn it_stops_at_the_first_step_that_brings_the_frame_in() {
        // Each look is 3 ms over a base of 8, so the frame is 26, 23, 20, 17
        // and then 14 ms against a target of 15: four steps are enough.
        let mut g = Governor::default();
        let top = ladder_len(GraphicsPreset::Ultra);
        for _ in 0..600 {
            let ms = gpu(8.0, 3.0, g.level(), top);
            g.update(ms, BUDGET, GraphicsPreset::Ultra);
        }
        assert_eq!(g.level(), 4);
        assert_eq!(g.held(GraphicsPreset::Ultra), Some(Held::Extras(4)));
    }

    #[test]
    fn it_does_not_flap_when_a_look_that_comes_back_is_too_dear() {
        // With the look on the frame is over the target (17 ms against 15),
        // without it there is room (8 ms): a naive controller would shed and
        // restore for ever.
        let mut g = Governor::default();
        let mut changes = 0;
        let mut last = 0;
        for _ in 0..4000 {
            let ms = if g.level() >= 1 { 8.0 } else { 17.0 };
            let l = g.update(ms, BUDGET, GraphicsPreset::Ultra);
            if l != last {
                changes += 1;
                last = l;
            }
        }
        // One shed, one restore that relapses, and then it stays shed.
        assert_eq!(changes, 3);
        assert_eq!(g.level(), 1);
    }

    #[test]
    fn looks_come_back_slowly_in_reverse_order_when_there_is_room() {
        let mut g = Governor::default();
        for _ in 0..200 {
            g.update(60.0, BUDGET, GraphicsPreset::Ultra);
        }
        assert_eq!(g.level(), 6);
        let mut seen = vec![6];
        for _ in 0..(RESTORE_WINDOWS as usize * 7) {
            let l = g.update(5.0, BUDGET, GraphicsPreset::Ultra);
            if l != *seen.last().unwrap() {
                seen.push(l);
            }
        }
        assert_eq!(seen, vec![6, 5, 4, 3, 2, 1, 0]);
    }

    #[test]
    fn a_look_that_relapses_stays_off_for_the_session() {
        let mut g = Governor::default();
        let p = GraphicsPreset::Ultra;
        // Over until one step is shed.
        for _ in 0..HOT_WINDOWS {
            g.update(30.0, BUDGET, p);
        }
        assert_eq!(g.level(), 1);
        // Room for a minute and more: it comes back.
        for _ in 0..RESTORE_WINDOWS + MIN_DWELL {
            g.update(5.0, BUDGET, p);
        }
        assert_eq!(g.level(), 0);
        // Over again at once: shed, and now never restored, however long
        // the room lasts (and a new match does not forget it).
        for _ in 0..HOT_WINDOWS {
            g.update(30.0, BUDGET, p);
        }
        assert_eq!(g.level(), 1);
        g.start_over();
        for _ in 0..HOT_WINDOWS {
            g.update(30.0, BUDGET, p);
        }
        assert_eq!(g.level(), 1);
        for _ in 0..RESTORE_WINDOWS * 4 {
            g.update(5.0, BUDGET, p);
        }
        assert_eq!(g.level(), 1);
    }

    #[test]
    fn high_sheds_only_its_own_tier_and_a_change_of_preset_clamps() {
        let mut g = Governor::default();
        for _ in 0..200 {
            g.update(60.0, BUDGET, GraphicsPreset::High);
        }
        assert_eq!(g.level(), 1);
        assert_eq!(g.held(GraphicsPreset::High), Some(Held::Standard));
        // Taken to Balanced in the menu, nothing is held.
        assert_eq!(g.update(10.0, BUDGET, GraphicsPreset::Balanced), 0);
        assert_eq!(g.held(GraphicsPreset::Balanced), None);
    }

    #[test]
    fn starting_over_keeps_the_lesson_about_relapses_only() {
        let mut g = Governor::default();
        for _ in 0..200 {
            g.update(60.0, BUDGET, GraphicsPreset::Ultra);
        }
        g.start_over();
        assert_eq!(g.level(), 0);
    }
}
