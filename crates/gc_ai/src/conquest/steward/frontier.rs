//! The Steward on the frontier (docs/47, stage 3, "Computer players"):
//! what it takes from the frontier sites it has seen.
//!
//! - **A waystation's cache or a Titan scar** nobody holds, seen and
//!   within [`REACH`] of home with no enemy army by it: it walks the
//!   nearest free worker there, one at a time. The sim gives the cache or
//!   the scar to whoever stands on it first.
//! - **A lost caravan.** With one of its regiments by a caravan still
//!   there, it robs it when most hamlets it has met are Wary of it or
//!   worse (or it has met none): those it would anger are against it
//!   already. Otherwise it leaves the caravan to the creeper, which
//!   clears the creeps besetting it, as it clears any camp, and so
//!   rescues it.

use gc_sim::relations::Stance;
use gc_sim::sites::SiteKind;
use gc_sim::{Command, RegimentHandle, TICKS_PER_SECOND};

use super::{Clicks, Look, Steward};
use crate::conquest::{Sense, creeper, spymaster};
use crate::perception::v2;

/// How often it thinks about the frontier.
const THINK: u32 = 5 * TICKS_PER_SECOND;
/// The farthest site from home it sends a worker to, tiles.
const REACH: f32 = 80.0;
/// An enemy army this near a site keeps the worker away, tiles.
const UNSAFE: f32 = 20.0;
/// A worker sent is given this long to get there.
const TRIP: u32 = 60 * TICKS_PER_SECOND;

/// A worker on its way to a site.
#[derive(Clone, Copy, Debug)]
pub(super) struct Trip {
    pub(super) worker: RegimentHandle,
    site: usize,
    ends: u32,
}

impl Steward {
    pub(super) fn frontier(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        if s.now < self.next_frontier || s.world.sites().is_empty() {
            return;
        }
        self.next_frontier = s.now + THINK;
        self.rob_caravans(s, clicks);
        let sites = s.world.sites();
        let open = |k: usize| {
            sites.get(k).is_some_and(|site| {
                site.taken.is_none()
                    && matches!(site.setup.kind, SiteKind::Waystation | SiteKind::Scar)
                    && spymaster::fighters_near(s, &[v2(site.setup.at)], UNSAFE)
                        .next()
                        .is_none()
            })
        };
        if let Some(t) = self.frontier_trip {
            if s.view.get(t.worker).is_none() || s.now >= t.ends || !open(t.site) {
                self.frontier_trip = None;
            }
            return;
        }
        let Some(home) = self.home else {
            return;
        };
        let Some((k, at)) = (0..sites.len())
            .filter(|&k| sites[k].seen_by(s.party) && open(k))
            .map(|k| (k, v2(sites[k].setup.at)))
            .filter(|&(_, at)| at.distance(home) <= REACH)
            .min_by(|a, b| a.1.distance(home).total_cmp(&b.1.distance(home)))
        else {
            return;
        };
        if let Some(worker) = self.send_worker(s, clicks, look, at, 0.0) {
            self.frontier_trip = Some(Trip {
                worker,
                site: k,
                ends: s.now + TRIP,
            });
        }
    }

    /// Robs a caravan one of its regiments stands by, when the hamlets
    /// it has met mostly count it Wary or worse.
    fn rob_caravans(&self, s: &Sense, clicks: &mut Clicks) {
        let (mut against, mut met) = (0, 0);
        for (_, _, stance) in creeper::met_hamlets(s) {
            met += 1;
            if stance <= Stance::Wary {
                against += 1;
            }
        }
        if 2 * against < met {
            return;
        }
        if let Some(k) = (0..s.world.sites().len()).find(|&k| s.world.rob_check(s.party, k).is_ok())
        {
            clicks.give(s.now, Command::Rob { site: k as u8 });
        }
    }
}
