//! What a match's Omen changes in the rules (docs/55-omens.md). The lobby
//! names the Omen; most of one only fills in settings a match already has
//! (the sky, the Gut Fog, the camps), and the rest are the numbers here.

use crate::relations::START_LIKING;
use crate::titan::TREMOR_MINUTES;

/// The numbers an Omen may change, those of a match without one as the
/// default. The state hashes the last two only where they differ, so that a
/// match without an Omen hashes as it did before there were any; the
/// Tremors' minutes show in it when one opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OmenRules {
    /// The minutes of the Tremors at Standard tempo (see [`crate::titan`]).
    pub tremor_minutes: [u32; 3],
    /// What the mercenary companies ask, fee and upkeep, in percent.
    pub company_percent: u32,
    /// What every hamlet starts out thinking of every player.
    pub hamlet_liking: i32,
}

impl Default for OmenRules {
    fn default() -> OmenRules {
        OmenRules {
            tremor_minutes: TREMOR_MINUTES,
            company_percent: 100,
            hamlet_liking: START_LIKING,
        }
    }
}
