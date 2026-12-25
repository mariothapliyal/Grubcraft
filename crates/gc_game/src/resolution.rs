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

use std::sync::OnceLock;

use gc_render::{Quality, Renderer, Spend, Tier};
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
    // The realistic look draws these two at about half size already, and the
    // renderer no smaller than two fifths.
    let floor = |painted, realistic| {
        if Renderer::realistic() {
            realistic
        } else {
            painted
        }
    };
    match preset {
        GraphicsPreset::High | GraphicsPreset::Ultra => None,
        // Lower only when the frames fall behind.
        GraphicsPreset::Balanced => Some(Aim {
            floor: floor(0.7, 0.75),
            busy: 0.85,
        }),
        // Keep the GPU half idle, for the battery's sake and a cooler laptop.
        GraphicsPreset::Battery => Some(Aim {
            floor: floor(0.5, 0.8),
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
/// The fewest windows between two changes (ten seconds at 60 fps), so a step
/// is judged by what it did before the next one is taken.
const MIN_DWELL: u32 = 20;
/// While the GPU is this far over its target (a share of it), the dwell is
/// only `FAST_DWELL` windows: a window is 30 frames, so at 20 fps the full
/// dwell would be half a minute a step, and a GPU that far over is not
/// waiting on the last step's verdict.
const FAR_OVER: f32 = 1.5;
const FAST_DWELL: u32 = 2;
/// The governor never aims at a frame shorter than this (a 60th of a second):
/// on a 144 or 240 Hz screen a frame at 100 fps is not a lag worth shedding
/// the tier for, and High was never governed before.
const LEAST_BUDGET_MS: f32 = 1000.0 / 60.0;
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
    /// The lowest level a restore may go back to this session, for each
    /// preset (a level means a different step on each ladder): a look that
    /// was shed again soon after it came back stays off.
    floor: [u8; 2],
}

/// Which ladder `preset` is on, for the things kept for each.
fn ladder_slot(preset: GraphicsPreset) -> usize {
    match preset {
        GraphicsPreset::Ultra => 0,
        _ => 1,
    }
}

impl Default for Governor {
    fn default() -> Self {
        Governor {
            level: 0,
            hot: 0,
            calm: 0,
            since_change: MIN_DWELL,
            since_restore: None,
            floor: [0; 2],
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

    /// Whether what is held back stays off for the rest of the session (it
    /// came back, was shed again at once, and is not given another chance).
    pub fn stays_off(&self, preset: GraphicsPreset) -> bool {
        let level = self.level.min(ladder_len(preset));
        level > 0 && level <= self.floor[ladder_slot(preset)]
    }

    /// A new session of play (or a change of preset): nothing is remembered
    /// but the lesson, kept for each preset, that a look which came back and
    /// was shed again stays off.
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
        let target = budget_ms.max(LEAST_BUDGET_MS) * GOVERN_BUSY;
        let slot = ladder_slot(preset);
        self.floor[slot] = self.floor[slot].min(top);
        if gpu_ms > target {
            self.calm = 0;
            self.hot += 1;
            let dwell = if gpu_ms > target * FAR_OVER {
                FAST_DWELL
            } else {
                MIN_DWELL
            };
            if self.hot >= HOT_WINDOWS && self.level < top && self.since_change >= dwell {
                self.level += 1;
                // A look that comes back and goes again within moments is
                // not worth having: it stays off.
                if self.since_restore.take().is_some() {
                    self.floor[slot] = self.floor[slot].max(self.level);
                }
                self.hot = 0;
                self.since_change = 0;
            }
        } else if gpu_ms < target * RESTORE_BELOW && self.level > self.floor[slot] {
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

/// What each preset spends on the realistic look, lightest first.
const BATTERY: Spend = Spend {
    size: 50,
    blades: 0,
    plants: 40,
    figures: 50,
    shadow_halved: 1,
};
const BALANCED: Spend = Spend {
    size: 55,
    blades: 25,
    plants: 60,
    figures: 60,
    shadow_halved: 1,
};
const HIGH: Spend = Spend {
    size: 60,
    blades: 60,
    plants: 80,
    figures: 80,
    shadow_halved: 0,
};

/// What to draw: what `preset` asks for, less what the governor has shed at
/// `level` (Clarity is the caller's to add). Ultra held at High's looks keeps
/// every extra shed (`SHED_STEPS`, which the renderer reads below Ultra only
/// for the ones High also has, the ground's marks), so a look shed four steps
/// earlier does not come back at the most overloaded step.
pub fn drawn(preset: GraphicsPreset, level: u8) -> Quality {
    let at = |level| {
        if let Some(trial) = trial() {
            trial
        } else if Renderer::realistic() {
            realistic(preset, level)
        } else {
            let (tier, shed) = painted(preset, level);
            (tier, shed, Spend::default())
        }
    };
    let (tier, shed, spend) = at(level);
    Quality {
        tier,
        clarity: false,
        shed,
        spend,
        ceiling: at(0).0,
    }
}

/// How many times to halve the sides of the textures at `preset`: with every
/// pack loaded they are most of the GPU memory. They are uploaded once, so
/// this follows the preset the game starts at.
pub fn halve_maps(preset: GraphicsPreset) -> u8 {
    match preset {
        _ if !Renderer::realistic() => 0,
        GraphicsPreset::Battery => 2,
        GraphicsPreset::Balanced => 1,
        GraphicsPreset::High | GraphicsPreset::Ultra => 0,
    }
}

/// `GC_SPEND=SHED,SIZE,BLADES,PLANTS,FIGURES,SHADOW_HALVED` (a dev knob) tries
/// another spend; a shed of 20 or more is that less 20, with Ultra's tier.
fn trial() -> Option<(Tier, u8, Spend)> {
    static TRIAL: OnceLock<Option<(Tier, u8, Spend)>> = OnceLock::new();
    *TRIAL.get_or_init(|| {
        let set = std::env::var("GC_SPEND").ok()?;
        let n: Vec<u8> = set.split(',').map_while(|v| v.parse().ok()).collect();
        let [shed, size, blades, plants, figures, shadow_halved] = n[..] else {
            return None;
        };
        let tier = if shed >= 20 { Tier::Ultra } else { Tier::High };
        let spend = Spend {
            size,
            blades,
            plants,
            figures,
            shadow_halved,
        };
        Some((tier, shed % 20, spend))
    })
}

/// The realistic look is one look at every preset: none falls to Standard's
/// text, which has only the painted one.
fn realistic(preset: GraphicsPreset, level: u8) -> (Tier, u8, Spend) {
    match (preset, level) {
        (GraphicsPreset::Ultra, l) if l <= gc_render::SHED_STEPS => {
            (Tier::Ultra, l, Spend::default())
        }
        (GraphicsPreset::Ultra, _) => (Tier::High, gc_render::SHED_STEPS, HIGH),
        (GraphicsPreset::High, 0) => (Tier::High, 0, HIGH),
        (GraphicsPreset::High, _) | (GraphicsPreset::Balanced, _) => {
            (Tier::High, gc_render::SHED_FLUTTER_AT, BALANCED)
        }
        (GraphicsPreset::Battery, _) => (Tier::High, gc_render::SHED_STEPS, BATTERY),
    }
}

fn painted(preset: GraphicsPreset, level: u8) -> (Tier, u8) {
    match (preset, level) {
        (GraphicsPreset::Ultra, l) if l > gc_render::SHED_STEPS => {
            (Tier::High, gc_render::SHED_STEPS)
        }
        (GraphicsPreset::Ultra, l) => (Tier::Ultra, l),
        (GraphicsPreset::High, 0) => (Tier::High, 0),
        _ => (Tier::Standard, 0),
    }
}

/// The line the Settings screen and the overlay say when the governor has
/// stepped down, so the picture never quietly differs from the preset.
pub fn held_line(preset: GraphicsPreset, held: Held, stays_off: bool) -> String {
    let later = if stays_off {
        "it stays off this session"
    } else {
        "it tries again later"
    };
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
            format!("Ultra has eased down to High's looks to hold the frame rate; {later}.")
        }
        Held::Standard => {
            format!("High has eased down to Balanced's looks to hold the frame rate; {later}.")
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
    /// The GPU reads BC-compressed textures, which Ultra's ground and scenery
    /// packs are (without it Ultra draws without its main extras).
    pub bc: bool,
}

impl Capabilities {
    pub fn probe(timed: bool, software: bool, bc: bool) -> Capabilities {
        Capabilities {
            timed,
            software,
            bc,
        }
    }

    /// Whether the Settings menu offers Ultra: the governor needs the
    /// GPU's own times to hold it to the frame time, a software renderer
    /// could never hold it, and its textures need BC. (`--quality ultra` and a saved setting still work
    /// anywhere, for tests and screenshots.)
    pub fn offers_ultra(self) -> bool {
        self.timed && !self.software && self.bc
    }
}

#[cfg(test)]
mod capability_tests {
    use super::*;

    #[test]
    fn ultra_is_offered_only_on_a_real_gpu_that_times_its_passes() {
        let real = Capabilities::probe(true, false, true);
        assert!(real.offers_ultra());
        assert!(!Capabilities::probe(false, false, true).offers_ultra());
        assert!(!Capabilities::probe(true, true, true).offers_ultra());
        assert!(!Capabilities::probe(true, false, false).offers_ultra());
        assert!(!Capabilities::default().offers_ultra());
    }

    #[test]
    fn what_is_drawn_follows_the_ladder() {
        use gc_render::Tier;
        assert_eq!(painted(GraphicsPreset::Ultra, 0), (Tier::Ultra, 0));
        assert_eq!(painted(GraphicsPreset::Ultra, 3), (Tier::Ultra, 3));
        assert_eq!(
            painted(GraphicsPreset::Ultra, gc_render::SHED_STEPS + 1),
            (Tier::High, gc_render::SHED_STEPS)
        );
        // Ground marks are shed at their step and stay off down the ladder,
        // High's looks included, and a High preset keeps them.
        for level in 0..=gc_render::SHED_STEPS + 1 {
            let (tier, shed) = painted(GraphicsPreset::Ultra, level);
            let marks = gc_render::Quality {
                tier,
                clarity: false,
                shed,
                ..Default::default()
            }
            .trample_gate();
            assert_eq!(
                marks > 0.0,
                level < gc_render::SHED_MARKS_AT,
                "level {level}"
            );
        }
        let (tier, shed) = painted(GraphicsPreset::High, 0);
        assert!(
            gc_render::Quality {
                tier,
                clarity: false,
                shed,
                ..Default::default()
            }
            .trample_gate()
                > 0.0
        );
        assert_eq!(painted(GraphicsPreset::High, 0), (Tier::High, 0));
        assert_eq!(painted(GraphicsPreset::High, 1), (Tier::Standard, 0));
        assert_eq!(painted(GraphicsPreset::Balanced, 4), (Tier::Standard, 0));
    }

    #[test]
    fn a_lighter_preset_of_the_realistic_look_never_costs_more() {
        use gc_render::Tier;
        // Every rung from Ultra untouched down to Battery, the governor's
        // included.
        let steps = (0..=ladder_len(GraphicsPreset::Ultra)).map(|l| (GraphicsPreset::Ultra, l));
        let rungs: Vec<_> = steps
            .chain([
                (GraphicsPreset::High, 1),
                (GraphicsPreset::Balanced, 0),
                (GraphicsPreset::Battery, 0),
            ])
            .map(|(p, l)| realistic(p, l))
            .collect();
        for w in rungs.windows(2) {
            let ((ta, _, a), (tb, _, b)) = (w[0], w[1]);
            assert!(tb <= ta, "{w:?}");
            assert!(
                b.size <= a.size
                    && b.blades <= a.blades
                    && b.plants <= a.plants
                    && b.figures <= a.figures
                    && b.shadow_halved >= a.shadow_halved,
                "{w:?}"
            );
        }
        // None falls to Standard, which has only the painted look, and Ultra
        // is what it was before there was a spend.
        assert!(rungs.iter().all(|r| r.0 >= Tier::High));
        assert_eq!(rungs[0], (Tier::Ultra, 0, Spend::default()));
    }

    #[test]
    fn ultras_shadows_are_shed_one_step_each_and_come_back_in_reverse() {
        use gc_render::{Quality, SHED_NEAR_AT, SHED_PCSS_AT, SHED_SHAFTS_AT, Tier};
        // The renderer reads a look as on while its step is above the shed
        // count: step n is off from a shed of n.
        let on = |shed: u8, at: u8| shed < at;
        for level in 0..=gc_render::SHED_STEPS + 1 {
            let (tier, shed) = painted(GraphicsPreset::Ultra, level);
            let q = Quality {
                tier,
                clarity: false,
                shed,
                ..Default::default()
            };
            // Held at High's looks, every step is shed (and the tier is not
            // Ultra, so the shadows are not drawn at all).
            assert_eq!(q.tier == Tier::Ultra, level <= gc_render::SHED_STEPS);
            assert_eq!(on(q.shed, SHED_SHAFTS_AT), level < SHED_SHAFTS_AT);
            assert_eq!(on(q.shed, SHED_NEAR_AT), level < SHED_NEAR_AT);
            assert_eq!(on(q.shed, SHED_PCSS_AT), level < SHED_PCSS_AT);
        }
        // The governor's first three steps take these, one a step.
        assert_eq!(painted(GraphicsPreset::Ultra, 1), (Tier::Ultra, 1));
        assert!(held_line(GraphicsPreset::Ultra, Held::Extras(1), false).contains("sun shafts"));
    }

    #[test]
    fn the_line_for_the_player_names_what_is_off() {
        let line = held_line(GraphicsPreset::Ultra, Held::Extras(2), false);
        assert!(
            line.contains("sun shafts") && line.contains("near shadow"),
            "{line}"
        );
        assert!(!line.contains("soft shadows"), "{line}");
        // Stage 6's shadows are the heaviest looks: they go first, in the
        // plan's order (shafts, the near map, the hardening edges).
        assert_eq!(
            gc_render::SHED_ORDER[..3],
            ["sun shafts", "near shadow", "soft shadows"]
        );
        assert_eq!(gc_render::SHED_ORDER[3], "bark reach");
        assert_eq!(gc_render::SHED_ORDER[4], "ground relief");
        assert!(
            held_line(GraphicsPreset::Ultra, Held::Extras(3), false).contains("and 1 more"),
            "the third step is counted, not named"
        );
        assert_eq!(gc_render::SHED_ORDER[5], "smoke flow");
        assert_eq!(
            gc_render::SHED_ORDER[usize::from(gc_render::SHED_LIGHTS_AT) - 1],
            "extra lights"
        );
        // The stage 5 looks: leaf flutter, then the ground marks.
        assert_eq!(
            gc_render::SHED_ORDER[usize::from(gc_render::SHED_FLUTTER_AT) - 1],
            "leaf flutter"
        );
        assert_eq!(
            gc_render::SHED_ORDER[usize::from(gc_render::SHED_MARKS_AT) - 1],
            "ground marks"
        );
        const { assert!(gc_render::SHED_FLUTTER_AT < gc_render::SHED_MARKS_AT) };
        assert_eq!(
            gc_render::SHED_ORDER.len(),
            usize::from(gc_render::SHED_STEPS)
        );
        // Every line fits the Settings screen (104 characters of 8 px).
        for n in 0..=gc_render::SHED_STEPS {
            for (p, h) in [
                (GraphicsPreset::Ultra, Held::Extras(n)),
                (GraphicsPreset::Ultra, Held::High),
                (GraphicsPreset::High, Held::Standard),
            ] {
                for stays in [false, true] {
                    let line = held_line(p, h, stays);
                    assert!(line.chars().count() <= 104, "{line}");
                }
            }
        }
        assert!(held_line(GraphicsPreset::Ultra, Held::High, false).contains("High"));
        assert!(held_line(GraphicsPreset::Ultra, Held::High, true).contains("stays off"));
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
        // All of Ultra's extras, then the tier, and no more.
        assert_eq!(last, gc_render::SHED_STEPS + 1);
        assert_eq!(changed_at.len(), usize::from(gc_render::SHED_STEPS) + 1);
        // The first needs only the hot windows; the rest wait out the dwell,
        // which is short for a GPU as far over as this one (60 ms to 15).
        assert_eq!(changed_at[0], HOT_WINDOWS - 1);
        for pair in changed_at.windows(2) {
            assert!(pair[1] - pair[0] >= FAST_DWELL, "{pair:?}");
        }
        assert_eq!(g.held(GraphicsPreset::Ultra), Some(Held::High));
    }

    #[test]
    fn a_gpu_a_little_over_waits_out_the_whole_dwell_between_steps() {
        let mut g = Governor::default();
        let mut last = 0;
        let mut changed_at = Vec::new();
        for w in 0..400u32 {
            // 18 ms against a target of 15: over, but not far over.
            let l = g.update(18.0, BUDGET, GraphicsPreset::Ultra);
            if l != last {
                changed_at.push(w);
                last = l;
            }
        }
        assert_eq!(changed_at.len(), usize::from(gc_render::SHED_STEPS) + 1);
        for pair in changed_at.windows(2) {
            assert!(pair[1] - pair[0] >= MIN_DWELL, "{pair:?}");
        }
    }

    #[test]
    fn a_fast_screen_does_not_shed_a_gpu_that_holds_sixty() {
        // 144 Hz: a 6.9 ms frame, and a GPU that takes 8 ms of it is still
        // well past 100 frames a second, so nothing is shed.
        let mut g = Governor::default();
        for p in [GraphicsPreset::High, GraphicsPreset::Ultra] {
            for _ in 0..500 {
                assert_eq!(g.update(8.0, 1000.0 / 144.0, p), 0);
            }
        }
    }

    #[test]
    fn it_stops_at_the_first_step_that_brings_the_frame_in() {
        // Each look is 1.5 ms over a base of 8, so the frame comes in at 14 ms
        // against a target of 15 once nine of the looks are off (the ladder
        // is thirteen long: twelve looks and the drop to the High tier).
        let mut g = Governor::default();
        let top = ladder_len(GraphicsPreset::Ultra);
        assert_eq!(top, 13);
        for _ in 0..600 {
            let ms = gpu(8.0, 1.5, g.level(), top);
            g.update(ms, BUDGET, GraphicsPreset::Ultra);
        }
        assert_eq!(g.level(), 9);
        assert_eq!(g.held(GraphicsPreset::Ultra), Some(Held::Extras(9)));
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
        let top = ladder_len(GraphicsPreset::Ultra);
        assert_eq!(g.level(), top);
        let mut seen = vec![top];
        for _ in 0..(RESTORE_WINDOWS as usize * (usize::from(top) + 1)) {
            let l = g.update(5.0, BUDGET, GraphicsPreset::Ultra);
            if l != *seen.last().unwrap() {
                seen.push(l);
            }
        }
        assert_eq!(seen, (0..=top).rev().collect::<Vec<u8>>());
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
    fn a_relapse_on_ultra_does_not_hold_high_down() {
        let mut g = Governor::default();
        let ultra = GraphicsPreset::Ultra;
        for _ in 0..HOT_WINDOWS {
            g.update(30.0, BUDGET, ultra);
        }
        for _ in 0..RESTORE_WINDOWS + MIN_DWELL {
            g.update(5.0, BUDGET, ultra);
        }
        for _ in 0..HOT_WINDOWS {
            g.update(30.0, BUDGET, ultra);
        }
        assert_eq!(g.level(), 1);
        assert!(g.stays_off(ultra));
        // The player takes High in the menu: its one step is its own.
        g.start_over();
        let high = GraphicsPreset::High;
        assert!(!g.stays_off(high));
        for _ in 0..HOT_WINDOWS {
            g.update(30.0, BUDGET, high);
        }
        assert_eq!(g.level(), 1);
        assert!(!g.stays_off(high));
        for _ in 0..RESTORE_WINDOWS + MIN_DWELL {
            g.update(5.0, BUDGET, high);
        }
        assert_eq!(g.level(), 0, "High comes back");
        // And back on Ultra the lesson is still there.
        g.start_over();
        for _ in 0..HOT_WINDOWS {
            g.update(30.0, BUDGET, ultra);
        }
        assert_eq!(g.level(), 1);
        assert!(g.stays_off(ultra));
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
