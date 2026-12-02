//! What the renderer spends on looks that cost more than the standard
//! picture: the Graphics preset's share of it (docs/31-surface-detail.md,
//! "Water, stage 1"). The game sets it once a frame with
//! [`crate::Renderer::set_quality`]; the shaders read it from
//! `Globals.quality`, so a change takes a frame and rebuilds nothing.

/// The tiers of look, lowest first. Battery and Balanced both draw the
/// standard picture (the tier says nothing about resolution, which the game
/// chooses); High adds the looks that are a few ALU a pixel and one
/// lookup; Ultra adds the ones that cost a little more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    #[default]
    Standard,
    High,
    Ultra,
}

impl Tier {
    /// The value `Globals.quality.x` carries: 0, 1 or 2.
    pub fn lane(self) -> f32 {
        f32::from(self as u8)
    }
}

/// What to draw, set by the game from the Graphics preset and Clarity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Quality {
    pub tier: Tier,
    /// Plain light for competitive play: looks that carry no information
    /// (sparkle, light patterns on the water) are off, and the rest is kept
    /// to what shows where things are.
    pub clarity: bool,
    /// How many of Ultra's heaviest extras the frame-time governor has
    /// switched off, 0 to [`SHED_STEPS`] (docs/12-performance.md, "The
    /// governor"). It means nothing to the shaders below Ultra; the game
    /// draws Ultra held at High's looks as High with `SHED_STEPS` shed, which
    /// keeps the ground's marks off ([`Quality::trample_gate`]). The order is
    /// `SHED_ORDER`.
    pub shed: u8,
}

/// What the weather puts in the air, each 0 to 1: the game sets it from its
/// atmosphere ([`crate::Renderer::set_air`]). The High and Ultra looks read
/// it (fog banks on the water, the rain and snow veils, the waste's dust);
/// all but `zoom` run from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Air {
    /// The mist on the water: thick at dawn and dusk and after rain.
    pub mist: f32,
    /// How hard it rains and snows.
    pub rain: f32,
    pub snow: f32,
    /// The dust the waste's wind carries.
    pub dust: f32,
    /// How far the camera is from what it looks at, in tiles (the strategy
    /// view's zoom; a ride's is a few paces).
    pub zoom: f32,
}

impl Air {
    pub(crate) fn clamped(self) -> Air {
        let c = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        Air {
            mist: c(self.mist),
            rain: c(self.rain),
            snow: c(self.snow),
            dust: c(self.dust),
            zoom: if self.zoom.is_finite() {
                self.zoom.clamp(0.0, 400.0)
            } else {
                0.0
            },
        }
    }
}

/// The Ultra extras the governor sheds, one more with each step of
/// [`Quality::shed`], the heaviest first: the bark kits' reach, the ground's
/// relief, the smoke's flow and self-shadow (a second and a third tap on the
/// most overdrawn thing in the game), the extra sixteen of Ultra's forty
/// lights, the leaves' flutter in the wind, the ground's marks (stamps, decay
/// and the reads that show them), the rain's rings on pools, the dapple under the trees, and the
/// sky's extras (lens ghosts, the ground's bounce light, the deepest rain).
/// Past the last the game lowers the tier itself.
pub const SHED_ORDER: [&str; SHED_STEPS as usize] = [
    "bark reach",
    "ground relief",
    "smoke flow",
    "extra lights",
    "leaf flutter",
    "ground marks",
    "rain rings",
    "canopy dapple",
    "sky extras",
];

/// How many extras there are to shed.
pub const SHED_STEPS: u8 = 9;

/// The step at which the extra lights go (counting from one, as
/// [`SHED_ORDER`] does): the frame's list is back to [`crate::BASE_LIGHTS`].
pub const SHED_LIGHTS_AT: u8 = 4;

/// The step at which the leaves stop fluttering (the vertex shader's high
/// frequency sway) and the one at which the ground's marks stop being
/// stamped, decayed and drawn.
pub const SHED_FLUTTER_AT: u8 = 5;
pub const SHED_MARKS_AT: u8 = 6;

impl Quality {
    /// The four lanes of `Globals.quality`: x the tier, y 1 under Clarity,
    /// z and w the contact field's corner (the renderer writes them).
    pub(crate) fn lanes(self) -> [f32; 4] {
        [
            self.tier.lane(),
            f32::from(u8::from(self.clarity)),
            0.0,
            0.0,
        ]
    }

    /// How much of the ground's marks to show: 0 on Standard, and from the
    /// governor's step [`SHED_MARKS_AT`] on at any tier above it (Ultra held
    /// at High's looks keeps them off: they are not a look the ladder gives
    /// back), half under Clarity, else 1.
    pub fn trample_gate(self) -> f32 {
        match (self.tier, self.clarity) {
            (Tier::Standard, _) => 0.0,
            _ if self.shed >= SHED_MARKS_AT => 0.0,
            (_, true) => 0.5,
            _ => 1.0,
        }
    }

    /// How many extras are shed, as the shaders read it (0 below Ultra,
    /// where nothing is shed).
    pub(crate) fn shed_lane(self) -> f32 {
        if self.tier == Tier::Ultra {
            f32::from(self.shed.min(SHED_STEPS))
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_standard_tier_is_zero_and_the_default() {
        assert_eq!(Quality::default().lanes(), [0.0; 4]);
        assert!(Tier::Standard < Tier::High && Tier::High < Tier::Ultra);
        assert_eq!(Tier::Ultra.lane(), 2.0);
    }

    #[test]
    fn clarity_has_its_own_lane() {
        let q = Quality {
            tier: Tier::High,
            clarity: true,
            shed: 0,
        };
        assert_eq!(q.lanes(), [1.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn shedding_counts_only_on_ultra_and_stops_at_the_last_step() {
        let q = |tier, shed| Quality {
            tier,
            clarity: false,
            shed,
        };
        assert_eq!(q(Tier::Ultra, 3).shed_lane(), 3.0);
        assert_eq!(q(Tier::Ultra, 200).shed_lane(), f32::from(SHED_STEPS));
        assert_eq!(q(Tier::High, 3).shed_lane(), 0.0);
        assert_eq!(SHED_ORDER.len(), usize::from(SHED_STEPS));
    }

    #[test]
    fn the_marks_gate_stays_shut_from_its_step_down_to_high() {
        let q = |tier, clarity, shed| Quality {
            tier,
            clarity,
            shed,
        };
        assert_eq!(q(Tier::Standard, false, 0).trample_gate(), 0.0);
        assert_eq!(q(Tier::High, false, 0).trample_gate(), 1.0);
        assert_eq!(q(Tier::Ultra, true, 0).trample_gate(), 0.5);
        assert_eq!(q(Tier::Ultra, false, SHED_MARKS_AT - 1).trample_gate(), 1.0);
        for shed in SHED_MARKS_AT..=SHED_STEPS {
            assert_eq!(q(Tier::Ultra, false, shed).trample_gate(), 0.0);
            // Ultra held at High's looks (the game's `drawn`) stays shut.
            assert_eq!(q(Tier::High, false, shed).trample_gate(), 0.0);
        }
    }

    #[test]
    fn the_shaders_shed_at_the_steps_of_the_order() {
        // Each shader tests `g.fx.x` (the shed count) against half a step
        // below the step it goes at; a look inserted into `SHED_ORDER` moves
        // the ones after it, and this finds a threshold left behind.
        let step = |name: &str| {
            SHED_ORDER
                .iter()
                .position(|n| *n == name)
                .unwrap_or_else(|| panic!("{name} is not on the ladder")) as f32
                + 1.0
        };
        let world = include_str!("shaders/world.wgsl");
        let scenery = include_str!("shaders/scenery.wgsl");
        let particles = include_str!("shaders/particles.wgsl");
        let post = include_str!("post.rs");
        let checks: [(&str, String, &str); 7] = [
            (scenery, "g.fx.x > {}", "leaf flutter"),
            (particles, "g.quality.x > 1.5 && g.fx.x < {}", "smoke flow"),
            (world, "g.marks.z > 0.0 && g.fx.x < {}", "ground marks"),
            (world, "g.fx.x < {} && g.misc.w", "rain rings"),
            (world, "tier > 1.5 && g.fx.x < {}", "canopy dapple"),
            (world, "g.fx.x > {} ||", "sky extras"),
            (post, "shed_lane() < {}", "sky extras"),
        ]
        .map(|(src, pat, name)| (src, pat.to_string(), name));
        for (src, pat, name) in checks {
            let want = pat.replace("{}", &format!("{:.1}", step(name) - 0.5));
            assert!(src.contains(&want), "{name}: expected `{want}`");
        }
        assert_eq!(step("leaf flutter"), f32::from(SHED_FLUTTER_AT));
        assert_eq!(step("ground marks"), f32::from(SHED_MARKS_AT));
        assert_eq!(step("extra lights"), f32::from(SHED_LIGHTS_AT));
    }
}
