//! When a planner next thinks. Each player's planners keep a beat of their
//! own, so six computer players spread their thinking over the ticks
//! between two thinks and never all plan on the same one. The beat is
//! counted from the match's start, so a mind seated in mid-match (for a
//! player who dropped out) falls in with the others.

use gc_sim::{MAX_PARTIES, PlayerId};

/// The first tick minds look at: a match's opening orders take tick 0.
const FIRST_LOOK: u32 = 1;

/// A planner's clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beat {
    /// When it is next due; `None` before it is first asked.
    next: Option<u32>,
}

impl Beat {
    /// Whether the planner of `party` that thinks every `every` ticks is
    /// due at `now`. The first time it is asked it waits for its party's
    /// place in the round, less than `every` ticks.
    pub fn due(&mut self, party: PlayerId, now: u32, every: u32) -> bool {
        let next = self.next.get_or_insert_with(|| {
            let place = FIRST_LOOK + u32::from(party) * every / MAX_PARTIES as u32;
            now + (place + every - now % every) % every
        });
        now >= *next
    }

    /// It has thought at `now`: due again `every` ticks on.
    pub fn done(&mut self, now: u32, every: u32) {
        self.next = Some(now + every);
    }

    /// Due at once, whatever its beat.
    pub fn hurry(&mut self) {
        self.next = Some(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_players_think_on_ticks_of_their_own_whenever_each_sat_down() {
        // Eight ticks is the shortest round with one for each party.
        for every in [8, 10, 20, 40, 60] {
            let mut beats = [Beat::default(); 6];
            let mut thought = [0u32; 6];
            // The third and the last take over sides in mid-match.
            let seated = [1, 1, 1 + 7 * every + 3, 1, 1, 1 + 9 * every + every / 2];
            for now in 1..=30 * every {
                let mut on_this_tick = 0;
                for (party, beat) in beats.iter_mut().enumerate() {
                    if now >= seated[party] && beat.due(party as PlayerId, now, every) {
                        beat.done(now, every);
                        thought[party] += 1;
                        on_this_tick += 1;
                    }
                }
                assert!(on_this_tick <= 1, "{on_this_tick} at once at {now}");
            }
            assert_eq!([0, 1, 3, 4].map(|p| thought[p]), [30; 4]);
            assert!(thought[2] >= 22 && thought[5] >= 20, "{thought:?}");
        }
    }

    #[test]
    fn a_match_begun_from_its_start_waits_only_for_its_place() {
        for (party, first) in [(0, 1), (1, 2), (2, 3), (3, 4), (4, 6), (5, 7)] {
            let mut b = Beat::default();
            let due = (1..).find(|&now| b.due(party, now, 10));
            assert_eq!(due, Some(first), "party {party}");
        }
    }

    #[test]
    fn a_hurried_planner_is_due_at_once() {
        let mut b = Beat::default();
        b.done(100, 20);
        assert!(!b.due(3, 101, 20));
        b.hurry();
        assert!(b.due(3, 101, 20));
    }
}
