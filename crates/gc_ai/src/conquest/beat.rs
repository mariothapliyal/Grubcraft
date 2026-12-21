//! When a planner next thinks. Each player's planners keep a beat of their
//! own, so six computer players spread their thinking over the ticks
//! between two thinks and never all plan on the same one.

use gc_sim::{MAX_PARTIES, PlayerId};

/// A planner's clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beat {
    /// When it is next due; `None` before it is first asked.
    next: Option<u32>,
}

impl Beat {
    /// Whether the planner of `party` that thinks every `every` ticks is
    /// due at `now`. The first time it is asked it waits for its party's
    /// place in the round, a tick or two for a planner that thinks often.
    pub fn due(&mut self, party: PlayerId, now: u32, every: u32) -> bool {
        let place = u32::from(party) * every / MAX_PARTIES as u32;
        now >= *self.next.get_or_insert(now + place)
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
    fn six_players_think_on_ticks_of_their_own() {
        const EVERY: u32 = 10;
        let mut beats = [Beat::default(); 6];
        let mut thought = [0u32; 6];
        // A match taken up half way starts them in step no more than one
        // begun from tick 0.
        for now in 5_000..5_000 + 20 * EVERY {
            let mut on_this_tick = 0;
            for (party, beat) in beats.iter_mut().enumerate() {
                if beat.due(party as PlayerId, now, EVERY) {
                    beat.done(now, EVERY);
                    thought[party] += 1;
                    on_this_tick += 1;
                }
            }
            assert!(on_this_tick <= 1, "{on_this_tick} at once at {now}");
        }
        assert_eq!(thought, [20; 6]);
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
