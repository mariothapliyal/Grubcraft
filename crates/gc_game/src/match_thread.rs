//! The match on a thread of its own (`gc_match::twin`): it plays every tick
//! and does the computer players' thinking, so no frame waits for either.
//!
//! The frame asks for a tick a little before it is due, and brings it to
//! the front when it is ([`Running::take_tick`]). What needs the computer
//! players here, or ticks back to back, has the thread come back first
//! ([`Running::come_back`]) and plays the ticks itself
//! ([`Running::step`]): the sandbox, a player who drops out of a network
//! match, catching up after a rejoin. Either way the match plays out the
//! same.

use std::time::{Duration, Instant};

use gc_ai::terrain::Terrain;
use gc_ai::{Call, Minds, Word};
use gc_match::twin::{Orders, Seats, Ticked, Twin};
use gc_platform::logln;
use gc_sim::{PlayerCommand, World};

use crate::{Running, TICK};

/// A tick usually played in less than this is waited for in the frame that
/// asked for it, so that a network match shows it no later than it must.
const WAIT_FOR: Duration = Duration::from_millis(3);

/// What plays the ticks of the match on screen.
pub(crate) struct MatchThread {
    twin: Option<Twin>,
    /// What the computer players here have given for the next tick, if
    /// they have thought about it ([`Seats::given`]).
    pub(crate) given: Option<Vec<PlayerCommand>>,
    /// How many computer players are on the thread.
    seated: usize,
    /// How long the thread's last tick took.
    took: Duration,
    /// Whether to use one: this machine has a core for it, and its two
    /// worlds have never parted.
    wanted: bool,
}

impl MatchThread {
    pub(crate) fn new() -> MatchThread {
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        MatchThread {
            twin: None,
            given: None,
            seated: 0,
            took: Duration::ZERO,
            // `GC_MATCH_THREAD=0` plays the ticks in the frame, to compare.
            wanted: cores > 1 && std::env::var("GC_MATCH_THREAD").map_or(true, |v| v != "0"),
        }
    }

    /// Forget the match: another is starting. Its thread ends by itself.
    pub(crate) fn reset(&mut self) {
        self.twin = None;
        self.given = None;
        self.seated = 0;
    }

    pub(crate) fn running(&self) -> bool {
        self.twin.is_some()
    }

    /// Whether a tick has been asked for and not taken.
    pub(crate) fn asked(&self) -> bool {
        self.twin.as_ref().is_some_and(Twin::asked)
    }

    /// How many computer players are on the thread.
    pub(crate) fn seated(&self) -> usize {
        self.seated
    }

    /// How long before a tick is due to ask for it.
    pub(crate) fn lead(&self) -> Duration {
        (self.took * 3 / 2 + Duration::from_millis(1)).min(TICK / 2)
    }

    /// Have the next tick played, with `orders` after the computer
    /// players' own.
    pub(crate) fn ask(&mut self, orders: Vec<PlayerCommand>) {
        if let Some(twin) = &mut self.twin {
            twin.ask(orders);
        }
    }

    /// Whether the tick asked for can be taken without a wait.
    pub(crate) fn ready(&mut self) -> bool {
        self.twin.as_mut().is_some_and(Twin::ready)
    }

    /// Whether the tick just asked for is ready, given a moment if that is
    /// all it usually takes.
    pub(crate) fn soon_ready(&mut self) -> bool {
        let wait = if self.took < WAIT_FOR {
            WAIT_FOR
        } else {
            Duration::ZERO
        };
        (self.twin.as_mut()).is_some_and(|twin| twin.ready_within(wait))
    }

    /// The orders a host's computer players have given since last asked.
    pub(crate) fn thoughts(&mut self) -> Vec<PlayerCommand> {
        (self.twin.as_mut()).map_or_else(Vec::new, |twin| twin.thoughts().collect())
    }

    /// Tell the computer players on the thread, if there is one, that an
    /// ally calls.
    pub(crate) fn hear(&mut self, call: Call) -> bool {
        let Some(twin) = &mut self.twin else {
            return false;
        };
        twin.minds(move |minds, world| minds.hear(world, call));
        true
    }

    /// What the computer players on the thread have told their allies since
    /// last asked.
    pub(crate) fn words(&mut self) -> Vec<Word> {
        self.twin.as_mut().map_or_else(Vec::new, Twin::words)
    }

    /// Bring the tick asked for to the front.
    fn take(&mut self, front: &mut World) -> Option<Ticked> {
        let ticked = self.twin.as_mut()?.take(front);
        self.took = ticked.took;
        if let Some(tick) = ticked.parted {
            // The recording and the other machines have the first world's
            // word for that tick. Which of the two was right nobody can
            // say here, but one world cannot part from itself.
            logln!("grubcraft: BUG: the match's two worlds were not the same after tick {tick}");
            debug_assert!(false, "the two worlds parted at tick {tick}");
            self.wanted = false;
        }
        Some(ticked)
    }
}

impl Running {
    /// Have the match played on its thread, or here, as what is going on
    /// now calls for. `hurry`: ticks are to be played back to back, which
    /// goes quicker here.
    pub(crate) fn seat_match(&mut self, hurry: bool) {
        let apart = self.thread.wanted
            && !hurry
            // The sandbox's tools and views look into the computer players.
            && (self.battle.is_some() && (self.watching.is_some() || !self.sandbox_tools()))
            && self.drill.is_none();
        if !apart {
            self.come_back();
        } else if !self.thread.running() {
            let nobody = Minds::new(Terrain::open(1));
            let seats = Seats {
                minds: std::mem::replace(&mut self.minds, nobody),
                given: self.thread.given.take(),
            };
            let (keeping, orders) = (
                (self.recording.as_ref()).map_or_else(Default::default, |r| r.recorder.keeping()),
                if self.online.is_some() {
                    Orders::Out
                } else {
                    Orders::NextTick
                },
            );
            self.thread.seated = seats.minds.iter().count();
            match Twin::start(&self.world, seats, orders, keeping) {
                Ok(twin) => self.thread.twin = Some(twin),
                Err(seats) => {
                    self.thread.wanted = false;
                    self.minds = seats.minds;
                    self.thread.given = seats.given;
                }
            }
        }
    }

    /// End the match's thread, if there is one, and have the computer
    /// players back here. A tick already asked for is played out first.
    pub(crate) fn come_back(&mut self) {
        if self.thread.asked() {
            self.take_tick();
            self.sim_clock = self.sim_clock.saturating_sub(TICK);
        }
        let Some(twin) = self.thread.twin.take() else {
            return;
        };
        self.thread.seated = 0;
        let seats = twin.stop();
        self.minds = seats.minds;
        self.thread.given = seats.given;
        if self.online.is_some()
            && let Some(given) = &mut self.thread.given
        {
            self.menu.net().submit(given.drain(..));
        }
    }

    /// Bring the tick asked for to the front, waiting for it if need be,
    /// and tell everyone who watches the ticks.
    pub(crate) fn take_tick(&mut self) {
        gc_platform::diag::set_tick(u64::from(self.world.tick_count()));
        self.remember_places();
        let start = Instant::now();
        let Some(ticked) = self.thread.take(&mut self.world) else {
            return;
        };
        self.stats.tick_waited += start.elapsed();
        self.stats.ai_time += ticked.thought;
        if let Some(rec) = &mut self.recording {
            rec.recorder.note(&ticked.commands, ticked.kept);
        }
        self.pending = ticked.commands;
        if let Some(o) = &mut self.online
            && let Some(due) = o.playing.take()
        {
            o.clock.played(due, start);
        }
        self.after_tick(ticked.took);
    }
}

#[cfg(test)]
mod tests {
    use gc_ai::{Ask, Call, Difficulty};
    use gc_data::Faction::{Brood, CarrionConcord, EmberClans};
    use glam::Vec2;

    use super::*;
    use crate::conquest;
    use crate::headless::{Headless, Real};

    /// A computer player on the match's thread hears an ally's ping and its
    /// answer comes back to the frame, once, whether the frame asks the
    /// thread for it or has the computer players back first.
    #[test]
    fn an_ally_on_the_thread_answers() {
        let real = Real::load();
        let map = conquest::make_map(1, 0, 5);
        let sides = [EmberClans, EmberClans, CarrionConcord, Brood];
        let game = Headless::new(&real, map, &sides, 5).sided(&[0, 0, 1, 1]);
        let plan = game.plan(gc_ui::lobby::Tempo::Standard, gc_sim::Victories::BOTH);
        for back_first in [false, true] {
            let mut world = game.world(&plan);
            game.open(&mut world, |w, orders| w.tick(orders));
            let mut minds = game.minds();
            minds.add(game.mind(1, Difficulty::General, 7, None));
            let seats = Seats { minds, given: None };
            let mut twin = (Twin::start(&world, seats, Orders::NextTick, Default::default()).ok())
                .expect("a thread");
            let call = Call {
                from: 0,
                ask: Ask::Help,
                at: Vec2::new(60.0, 60.0),
            };
            twin.minds(move |minds, world| minds.hear(world, call));
            for _ in 0..5 * gc_sim::TICKS_PER_SECOND {
                twin.ask(Vec::new());
                twin.take(&mut world);
            }
            let words = if back_first {
                twin.stop().minds.words()
            } else {
                // Its thread may still be at the last tick's thinking.
                let mut words = twin.words();
                words.append(&mut twin.stop().minds.words());
                words
            };
            assert_eq!(words.len(), 1, "{words:?}");
            assert_eq!(words[0].from, 1);
        }
    }
}
