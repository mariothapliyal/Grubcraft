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
}

impl Quality {
    /// The four lanes of `Globals.quality`: x the tier, y 1 under Clarity,
    /// z and w spare.
    pub(crate) fn lanes(self) -> [f32; 4] {
        [
            self.tier.lane(),
            f32::from(u8::from(self.clarity)),
            0.0,
            0.0,
        ]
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
        };
        assert_eq!(q.lanes(), [1.0, 1.0, 0.0, 0.0]);
    }
}
