//! What the computer players' thinking costs, planner by planner, so a slow
//! tick can be laid at the door of the search that made it
//! (docs/12-performance.md, "Computer players").
//!
//! A planner runs its search inside [`timed`]; [`crate::Minds::tick`] takes
//! what each mind spent and keeps it for the last tick
//! ([`crate::Minds::costs`]). The clock is only ever read out: nothing a
//! mind decides depends on it, so matches stay the same on any machine.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// A part of a mind's thinking worth timing by itself. One may run inside
/// another (every [`Planner::Bridge`] look is part of an
/// [`Planner::Economy`] think), and its time counts in both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Planner {
    /// Looking at the field through its side's eyes.
    Sight,
    /// Reading the enemies' builds, and choosing what to go for.
    Goals,
    /// The Steward's whole think, the Engineer's works included.
    Economy,
    /// Finding ground for a building.
    Placing,
    /// The Engineer's searches: where a bridge, a dam or its ring of walls
    /// would go, and thicket to cut through.
    Bridge,
    Dam,
    Ring,
    Thicket,
    /// The Marshal: the army's goals, marches and battles.
    Army,
}

impl Planner {
    pub const ALL: [Planner; 9] = [
        Planner::Sight,
        Planner::Goals,
        Planner::Economy,
        Planner::Placing,
        Planner::Bridge,
        Planner::Dam,
        Planner::Ring,
        Planner::Thicket,
        Planner::Army,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Planner::Sight => "sight",
            Planner::Goals => "goals",
            Planner::Economy => "economy",
            Planner::Placing => "placing",
            Planner::Bridge => "bridge",
            Planner::Dam => "dam",
            Planner::Ring => "ring",
            Planner::Thicket => "thicket",
            Planner::Army => "army",
        }
    }
}

/// Time spent in each planner, in [`Planner::ALL`]'s order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Costs([Duration; Planner::ALL.len()]);

impl Costs {
    pub fn of(&self, p: Planner) -> Duration {
        self.0[p as usize]
    }

    /// Each planner that took any time, the slowest first.
    pub fn slowest(&self) -> Vec<(Planner, Duration)> {
        let mut all: Vec<_> = (Planner::ALL.into_iter())
            .map(|p| (p, self.of(p)))
            .filter(|(_, t)| !t.is_zero())
            .collect();
        all.sort_by_key(|&(_, t)| std::cmp::Reverse(t));
        all
    }
}

thread_local! {
    /// What the mind thinking on this thread has spent so far this tick.
    static SPENT: Cell<Costs> = const { Cell::new(Costs([Duration::ZERO; Planner::ALL.len()])) };
}

/// Run `think`, counting its time against `planner`.
pub(crate) fn timed<T>(planner: Planner, think: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = think();
    let took = start.elapsed();
    SPENT.with(|s| {
        let mut costs = s.get();
        costs.0[planner as usize] += took;
        s.set(costs);
    });
    out
}

/// What was spent on this thread since this was last asked.
pub(crate) fn take() -> Costs {
    SPENT.with(Cell::take)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_counts_against_the_planner_and_the_one_it_runs_in() {
        take();
        timed(Planner::Economy, || {
            timed(Planner::Bridge, || {
                std::thread::sleep(Duration::from_millis(2));
            });
        });
        let spent = take();
        assert!(spent.of(Planner::Bridge) >= Duration::from_millis(2));
        assert!(spent.of(Planner::Economy) >= spent.of(Planner::Bridge));
        assert_eq!(spent.of(Planner::Army), Duration::ZERO);
        assert_eq!(spent.slowest()[0].0, Planner::Economy);
        assert_eq!(take(), Costs::default(), "taking it starts afresh");
    }

    #[test]
    fn the_planners_are_listed_in_the_order_they_are_kept() {
        for (k, p) in Planner::ALL.into_iter().enumerate() {
            assert_eq!(p as usize, k, "{}", p.name());
        }
    }
}
