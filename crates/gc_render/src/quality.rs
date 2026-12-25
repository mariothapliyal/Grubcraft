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

/// How much of the realistic look a Graphics preset pays for. Every preset
/// draws the same look; a lighter one draws it smaller, thinner and with
/// coarser maps. Shares are percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spend {
    /// The drawn world's size against the screen's, each way; the frames
    /// gathered over time make up the rest (temporal.rs).
    pub size: u8,
    /// The blades of grass near the camera.
    pub blades: u8,
    /// Grass plants and pebbles.
    pub plants: u8,
    /// How tall a figure or building counts as when its level of detail is
    /// chosen.
    pub figures: u8,
    /// How many times the sides of the sun's shadow map are halved. Every
    /// leafy plant casts the shadow of its coarsest level in a halved one.
    pub shadow_halved: u8,
}

impl Default for Spend {
    fn default() -> Self {
        Spend {
            size: 67,
            blades: 100,
            plants: 100,
            figures: 100,
            shadow_halved: 0,
        }
    }
}

impl Spend {
    /// The share of its size a figure or a plant counts as.
    pub fn detail(&self) -> f32 {
        f32::from(self.figures.max(1)) / 100.0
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
    /// governor"), or a lighter preset of the realistic look does without.
    /// The game draws Ultra held at High's looks as High with `SHED_STEPS`
    /// shed, which keeps the ground's marks off
    /// ([`Quality::trample_gate`]). The order is `SHED_ORDER`.
    pub shed: u8,
    pub spend: Spend,
    /// The tier the preset draws at when nothing is shed: what is costly to
    /// make again is kept for it while the governor holds a lower one.
    pub ceiling: Tier,
}

/// What the weather puts in the air, each 0 to 1: the game sets it from its
/// atmosphere ([`crate::Renderer::set_air`]). The High and Ultra looks read
/// it (fog banks on the water, the rain and snow veils, the waste's dust);
/// all but `zoom` and `eye` run from 0 to 1.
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
    /// How far the eye is above the ground under it, in tiles.
    pub eye: f32,
    /// The camera is a ride or first person: its `zoom` is then only the
    /// strategy camera's nearest (the near shadow square is put ahead of the
    /// eye, not along the view ray).
    pub ride: bool,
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
            eye: if self.eye.is_finite() {
                self.eye.clamp(0.0, 400.0)
            } else {
                0.0
            },
            ride: self.ride,
        }
    }
}

/// The Ultra extras the governor sheds, one more with each step of
/// [`Quality::shed`], the heaviest first: the sun's light in the air (the
/// marched shafts), the near shadow map, the hardening of shadow edges, the
/// bark kits' reach, the ground's
/// relief, the smoke's flow and self-shadow (a second and a third tap on the
/// most overdrawn thing in the game), the extra sixteen of Ultra's forty
/// lights, the leaves' flutter in the wind, the ground's marks (stamps, decay
/// and the reads that show them), the rain's rings on pools, the dapple under the trees, and the
/// sky's extras (lens ghosts, the ground's bounce light, the deepest rain).
/// Past the last the game lowers the tier itself.
pub const SHED_ORDER: [&str; SHED_STEPS as usize] = [
    "sun shafts",
    "near shadow",
    "soft shadows",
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

/// Which of Ultra's shadow looks are drawn (`Quality::shadow_looks`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ShadowLooks {
    /// Shadow edges that harden toward the foot of what casts them.
    pub contact_hardening: bool,
    /// The near shadow map is drawn and read.
    pub near: bool,
    /// The sun's light is marched through the air.
    pub shafts: bool,
}

/// How many extras there are to shed.
pub const SHED_STEPS: u8 = 12;

/// The steps at which Ultra's shadows go (counting from one, as
/// [`SHED_ORDER`] does): the sun's light in the air first, then the near
/// shadow map, then the hardening of shadow edges (they fall back to the
/// fixed soft edge High has).
pub const SHED_SHAFTS_AT: u8 = 1;
pub const SHED_NEAR_AT: u8 = 2;
pub const SHED_PCSS_AT: u8 = 3;

/// The extras before the shaders' own ladder: the shaders count the
/// steps from "bark reach" (`shed_lane`), as they did before the shadows.
pub(crate) const SHED_LEAD: u8 = 3;

/// The step at which the extra lights go (counting from one, as
/// [`SHED_ORDER`] does): the frame's list is back to [`crate::BASE_LIGHTS`].
pub const SHED_LIGHTS_AT: u8 = 7;

/// The step at which the leaves stop fluttering (the vertex shader's high
/// frequency sway) and the one at which the ground's marks stop being
/// stamped, decayed and drawn.
pub const SHED_FLUTTER_AT: u8 = 8;
pub const SHED_MARKS_AT: u8 = 9;

impl Quality {
    /// Whether the preset draws at `tier`, now or once the governor lets it.
    pub(crate) fn may_reach(&self, tier: Tier) -> bool {
        self.tier.max(self.ceiling) >= tier
    }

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

    /// Which of Ultra's shadow looks to draw: none below Ultra, none while
    /// the renderer has not what they need (`ready`: the Ultra shader text,
    /// the near map, shadows on, the dev switch), each gone from its step of
    /// the ladder (shafts first), and Clarity keeps the fixed soft edge and
    /// no light in the air (a shadow's crisp near edge is information, so
    /// the near map stays).
    pub(crate) fn shadow_looks(self, ready: bool) -> ShadowLooks {
        let on = ready && self.tier == Tier::Ultra;
        ShadowLooks {
            contact_hardening: on && self.shed < SHED_PCSS_AT && !self.clarity,
            near: on && self.shed < SHED_NEAR_AT,
            shafts: on && self.shed < SHED_SHAFTS_AT && !self.clarity,
        }
    }

    /// How many extras are shed, as the shaders read it (0 on Standard,
    /// where nothing is shed). It counts from the bark's reach: the shadows'
    /// three steps ahead of it are read from the Ultra shadows' own uniform
    /// (`NearShadow`), so the Standard and High texts, whose thresholds are
    /// these, are what they were.
    pub(crate) fn shed_lane(self) -> f32 {
        if self.tier != Tier::Standard {
            f32::from(self.shed.min(SHED_STEPS).saturating_sub(SHED_LEAD))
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
    fn ultras_shadow_looks_are_ultra_only_and_go_in_the_ladders_order() {
        let q = |tier, clarity, shed| Quality {
            tier,
            clarity,
            shed,
            ..Default::default()
        };
        let all = ShadowLooks {
            contact_hardening: true,
            near: true,
            shafts: true,
        };
        // Below Ultra, or without what they need: nothing, whatever the shed.
        for tier in [Tier::Standard, Tier::High] {
            assert_eq!(q(tier, false, 0).shadow_looks(true), ShadowLooks::default());
        }
        assert_eq!(
            q(Tier::Ultra, false, 0).shadow_looks(false),
            ShadowLooks::default()
        );
        assert_eq!(q(Tier::Ultra, false, 0).shadow_looks(true), all);
        // One step at a time: shafts, then the near map, then the edges.
        let step = |shed| q(Tier::Ultra, false, shed).shadow_looks(true);
        assert_eq!(
            step(SHED_SHAFTS_AT),
            ShadowLooks {
                shafts: false,
                ..all
            }
        );
        assert_eq!(
            step(SHED_NEAR_AT),
            ShadowLooks {
                shafts: false,
                near: false,
                ..all
            }
        );
        assert_eq!(step(SHED_PCSS_AT), ShadowLooks::default());
        assert_eq!(step(SHED_STEPS), ShadowLooks::default());
        // Clarity: the fixed edge and clear air, the near map kept.
        assert_eq!(
            q(Tier::Ultra, true, 0).shadow_looks(true),
            ShadowLooks {
                near: true,
                ..ShadowLooks::default()
            }
        );
    }

    #[test]
    fn clarity_has_its_own_lane() {
        let q = Quality {
            tier: Tier::High,
            clarity: true,
            shed: 0,
            ..Default::default()
        };
        assert_eq!(q.lanes(), [1.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn shedding_counts_above_standard_and_stops_at_the_last_step() {
        let q = |tier, shed| Quality {
            tier,
            clarity: false,
            shed,
            ..Default::default()
        };
        // The shaders count from the bark's reach, after the shadows' three.
        assert_eq!(q(Tier::Ultra, 3).shed_lane(), 0.0);
        assert_eq!(q(Tier::Ultra, 6).shed_lane(), 3.0);
        assert_eq!(
            q(Tier::Ultra, 200).shed_lane(),
            f32::from(SHED_STEPS - SHED_LEAD)
        );
        // High has the Ultra ground's relief to shed in the realistic look.
        assert_eq!(q(Tier::High, 6).shed_lane(), 3.0);
        assert_eq!(q(Tier::Standard, 6).shed_lane(), 0.0);
        assert_eq!(SHED_ORDER.len(), usize::from(SHED_STEPS));
    }

    #[test]
    fn the_marks_gate_stays_shut_from_its_step_down_to_high() {
        let q = |tier, clarity, shed| Quality {
            tier,
            clarity,
            shed,
            ..Default::default()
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
        // (The shaders count from the bark's reach: `shed_lane`.)
        let step = |name: &str| {
            SHED_ORDER
                .iter()
                .position(|n| *n == name)
                .unwrap_or_else(|| panic!("{name} is not on the ladder")) as f32
                + 1.0
                - f32::from(SHED_LEAD)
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
        let lead = f32::from(SHED_LEAD);
        assert_eq!(step("leaf flutter") + lead, f32::from(SHED_FLUTTER_AT));
        assert_eq!(step("ground marks") + lead, f32::from(SHED_MARKS_AT));
        assert_eq!(step("extra lights") + lead, f32::from(SHED_LIGHTS_AT));
        // The three shadow looks go first, in the plan's order.
        assert_eq!(SHED_ORDER[usize::from(SHED_SHAFTS_AT) - 1], "sun shafts");
        assert_eq!(SHED_ORDER[usize::from(SHED_NEAR_AT) - 1], "near shadow");
        assert_eq!(SHED_ORDER[usize::from(SHED_PCSS_AT) - 1], "soft shadows");
        assert_eq!(usize::from(SHED_LEAD), 3);
        assert_eq!(SHED_ORDER[usize::from(SHED_LEAD)], "bark reach");
    }
}
