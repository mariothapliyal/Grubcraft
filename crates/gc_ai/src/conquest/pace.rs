//! How hard a level presses (docs/18-ai.md, "What a level promises"): how
//! fast it raises an army, when it first attacks, how big its attacks are
//! and how long it leaves between them. Its habits and tricks
//! ([`super::strategy::Strategy`]) say how well it plays; this says what the
//! player opposite meets, and it is the same whatever its faction, its
//! personality or its opening, which only shade it.

use gc_sim::TICKS_PER_SECOND;

use crate::difficulty::Difficulty;
use crate::personality::Personality;

const MINUTE: f32 = 60.0 * TICKS_PER_SECOND as f32;

/// How far the boldest and the most timid personality move the first
/// attack, minutes either way.
const BOLD_MINUTES: f32 = 1.0;
/// How much sooner an opening that means to attack early does, minutes.
const PRESSURE_MINUTES: f32 = 1.0;
/// The most supply its leave to train mounts up to while it can't use it:
/// an army that was wiped out comes back at the level's pace too, not all
/// at once from a full bank.
const MOST_LEAVE: f32 = 10.0;
/// How much faster it raises fighters in a Siege, where the war chest pays
/// from the first moment and losses come early.
const SIEGE_LEVY: f32 = 2.0;

/// The most [`Pace::least_army`] asks for: enough to hold the first
/// attacks. Asked for more, a Warlord bought nothing but its cheapest
/// spearmen for a quarter of an hour, with 800 Marrow in store and its
/// hall never raised a tier.
const LEAST_MOST: f32 = 20.0;

/// See [`steady_army`].
const STEADY_SHARE: f32 = 0.75;
const STEADY_MOST: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// The supply in fighters it lets itself train a minute; `None` trains
    /// all it can pay for.
    pub levy: Option<Levy>,
    /// The army it means never to be without, as a share of what a Veteran
    /// has raised by then (see [`Pace::least_army`]).
    pub least: f32,
    /// The minute its first attack sets out, for the middling personality.
    pub first_attack: f32,
    /// The least time from the end of one attack to the start of the next,
    /// minutes.
    pub rest: f32,
    /// The army it gathers for an attack, as a share of the usual wave.
    pub wave: f32,
    /// How bad the odds may get before it won't attack however long it has
    /// waited (levels that weigh the odds).
    pub worst_odds: f32,
}

/// How fast a level lets itself raise fighters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levy {
    /// The minute it starts from.
    pub from: f32,
    /// Supply a minute at first, and how much more that is each minute on.
    pub rate: f32,
    pub growth: f32,
}

impl Levy {
    /// The same level's in a Siege (see [`SIEGE_LEVY`]).
    pub fn in_siege(self) -> Levy {
        Levy {
            from: 0.0,
            rate: self.rate * SIEGE_LEVY,
            growth: self.growth * SIEGE_LEVY,
        }
    }

    /// The supply it may train in the ticks from `since` to `now`.
    fn between(&self, since: u32, now: u32) -> f32 {
        let sum = |t: u32| {
            let m = (t as f32 / MINUTE - self.from).max(0.0);
            m * (self.rate + self.growth * m / 2.0)
        };
        sum(now) - sum(since)
    }
}

impl Pace {
    pub fn of(level: Difficulty) -> Pace {
        match level {
            Difficulty::Recruit => Pace {
                levy: Some(Levy {
                    from: 2.0,
                    rate: 2.5,
                    growth: 0.1,
                }),
                least: 0.0,
                first_attack: 10.0,
                rest: 3.0,
                wave: 0.45,
                worst_odds: -1.0,
            },
            Difficulty::Veteran => Pace {
                levy: Some(Levy {
                    from: 2.0,
                    rate: 4.5,
                    growth: 0.3,
                }),
                least: 0.0,
                first_attack: 8.0,
                rest: 2.0,
                wave: 0.75,
                worst_odds: -0.45,
            },
            Difficulty::General => Pace {
                levy: None,
                least: 0.67,
                first_attack: 7.0,
                rest: 1.0,
                wave: 1.0,
                worst_odds: -0.3,
            },
            Difficulty::Warlord => Pace {
                levy: None,
                least: 1.0,
                first_attack: 6.0,
                rest: 0.5,
                wave: 1.0,
                worst_odds: -0.15,
            },
        }
    }

    /// The tick its first attack may set out.
    pub fn first_attack(&self, persona: &Personality, pressing: bool) -> u32 {
        let bold = (0.5 - persona.aggression()) * 2.0 * BOLD_MINUTES;
        let early = if pressing { PRESSURE_MINUTES } else { 0.0 };
        ((self.first_attack + bold - early) * MINUTE) as u32
    }

    /// The army it means never to be without at tick `now`, in supply: a
    /// Warlord's never falls behind a Veteran's. Below that soldiers come
    /// before more workers and before anything it saves for. (A level with a
    /// [`Levy`] keeps to that.)
    pub fn least_army(&self, now: u32) -> f32 {
        if self.levy.is_some() {
            return 0.0;
        }
        (self.least * veteran_raised(now)).min(LEAST_MOST)
    }

    /// The ticks it rests between attacks.
    pub fn rest(&self) -> u32 {
        (self.rest * MINUTE) as u32
    }
}

/// The supply in fighters a steady player opposite likely has at tick
/// `now`, having lost some on the way: most of what a Veteran has raised.
pub fn steady_army(now: u32) -> f32 {
    (STEADY_SHARE * veteran_raised(now)).min(STEADY_MOST)
}

/// The supply in fighters a Veteran has leave to raise by tick `now`.
fn veteran_raised(now: u32) -> f32 {
    let levy = Pace::of(Difficulty::Veteran).levy;
    levy.map_or(0.0, |l| l.between(0, now))
}

/// The leave to train it has built up under its [`Levy`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Leave {
    supply: f32,
    at: u32,
}

impl Leave {
    /// Count the time up to tick `now`.
    pub fn grow(&mut self, levy: &Levy, now: u32) {
        self.supply = (self.supply + levy.between(self.at, now)).min(MOST_LEAVE);
        self.at = now;
    }

    pub fn allows(&self, supply: u32) -> bool {
        self.supply >= supply as f32
    }

    pub fn spend(&mut self, supply: u32) {
        self.supply -= supply as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_level_presses_harder_than_the_one_below() {
        let all = Difficulty::ALL.map(Pace::of);
        for w in all.windows(2) {
            assert!(w[1].first_attack < w[0].first_attack);
            assert!(w[1].rest < w[0].rest);
            assert!(w[1].wave >= w[0].wave);
            assert!(w[1].worst_odds > w[0].worst_odds);
            if let (Some(a), Some(b)) = (w[0].levy, w[1].levy) {
                assert!(b.between(0, 10 * MINUTE as u32) > 1.5 * a.between(0, 10 * MINUTE as u32));
            } else {
                assert!(w[1].levy.is_none(), "{:?}", w[1]);
            }
        }
    }

    #[test]
    fn leave_to_train_mounts_up_only_so_far() {
        let levy = Pace::of(Difficulty::Recruit).levy.unwrap();
        let mut leave = Leave::default();
        leave.grow(&levy, 2 * MINUTE as u32);
        assert!(!leave.allows(1), "nothing before it starts");
        leave.grow(&levy, 4 * MINUTE as u32);
        assert!(leave.allows(5) && !leave.allows(7), "{leave:?}");
        leave.spend(5);
        leave.grow(&levy, 30 * MINUTE as u32);
        assert!(!leave.allows(MOST_LEAVE as u32 + 1), "{leave:?}");
    }

    /// In a Siege nobody waits two minutes for a first regiment, and a
    /// Veteran can fill its walls again.
    #[test]
    fn a_siege_raises_fighters_from_its_first_minute() {
        for level in [Difficulty::Recruit, Difficulty::Veteran] {
            let levy = Pace::of(level).levy.unwrap();
            let minute = MINUTE as u32;
            assert_eq!(levy.between(0, minute), 0.0);
            assert!(levy.in_siege().between(0, minute) >= 5.0);
            assert!(levy.in_siege().between(0, 10 * minute) > 2.0 * levy.between(0, 10 * minute));
        }
    }
}
