//! The match on a core of its own, so that no frame waits for it.
//!
//! There are two worlds of one match, and both play every tick with the same
//! orders, so they are always the same world a tick apart. The frame reads
//! the one in front, which nobody touches. Behind it a thread plays the next
//! tick on the other; when that is done they change places
//! ([`Twin::take`]), and the thread plays the tick the old front missed.
//! Copying the world instead would cost more than playing a tick twice (an
//! average tick is under a millisecond, and a world is 7 to 26 MB), and the
//! frame would still have to wait for the copy.
//!
//! The computer players think on the same thread, as soon as it has a world
//! to think about, so a slow plan has the rest of the tick to finish in.
//!
//! The two worlds also check each other: whenever the recording takes a
//! state hash, the second world must come to the same one
//! ([`Ticked::parted`]).

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gc_ai::{Minds, Word};
use gc_platform::tagged_alloc::{self, Tag};
use gc_platform::thread::spawn_named;
use gc_replay::{Keeping, Kept};
use gc_sim::{PlayerCommand, TickStats, World};

/// Where the computer players' orders go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orders {
    /// Into the next tick, before the person's: a match on this machine
    /// alone.
    NextTick,
    /// To [`Twin::thoughts`], for a host to send to every machine.
    Out,
}

/// A match's computer players between two ticks, as a twin takes them on
/// and gives them back.
pub struct Seats {
    pub minds: Minds,
    /// The orders they have given since the last tick, which nobody has
    /// had yet; `None` when they have yet to think about the world as it
    /// stands. A mind counts an order it has given as on its way, so these
    /// must still be played (or sent, under [`Orders::Out`]). A twin
    /// leaves out those of a mind no longer among `minds`.
    pub given: Option<Vec<PlayerCommand>>,
}

/// One tick, played.
#[derive(Debug)]
pub struct Ticked {
    /// The orders it was played with, the computer players' first.
    pub commands: Vec<PlayerCommand>,
    pub stats: TickStats,
    /// What the recording keeps of the world after it.
    pub kept: Kept,
    /// How long the tick took, on its own thread.
    pub took: Duration,
    /// How long the computer players last thought.
    pub thought: Duration,
    /// A tick at which the two worlds were no longer the same: a bug in the
    /// simulation, since the same orders must make the same world.
    pub parted: Option<u32>,
}

type OnMinds = Box<dyn FnOnce(&mut Minds, &World) + Send>;

enum Job {
    /// Play the next tick with these orders after the minds' own.
    Tick(Vec<PlayerCommand>),
    /// The world that was in front, a tick behind, and what that tick was
    /// played with.
    Behind(Box<World>, Vec<PlayerCommand>, Option<u64>),
    Minds(OnMinds),
}

enum Done {
    Tick(Box<World>, Ticked),
    Thoughts(Vec<PlayerCommand>),
    Words(Vec<Word>),
}

/// The second world of a match and the thread that plays it.
pub struct Twin {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    /// The thread, which ends with the minds and the orders of theirs it
    /// still holds.
    worker: Option<JoinHandle<(Minds, Vec<PlayerCommand>)>>,
    /// Ticks asked for and not yet taken: one at most.
    asked: bool,
    ready: Option<(Box<World>, Ticked)>,
    thoughts: Vec<PlayerCommand>,
    words: Vec<Word>,
}

/// What the thread owns.
struct Worker {
    minds: Minds,
    orders: Orders,
    keeping: Keeping,
    /// The minds' orders for the next tick.
    thoughts: Vec<PlayerCommand>,
    thought: Duration,
    parted: Option<u32>,
    done: Sender<Done>,
}

impl Twin {
    /// Set a twin going beside `front`, with the match's computer players
    /// on its thread. Unless they have (`Seats::given`), they think about
    /// `front` first. `keeping` is what the match's recorder wants of each
    /// tick (`Recorder::keeping`).
    ///
    /// # Errors
    ///
    /// The computer players back, when the system has no thread to give:
    /// the match goes on without a twin.
    pub fn start(
        front: &World,
        seats: Seats,
        orders: Orders,
        keeping: Keeping,
    ) -> Result<Twin, Box<Seats>> {
        let (jobs, inbox) = channel();
        let (done, outbox) = channel();
        // They go over once the thread is there, so they are not lost with
        // it.
        let (seat, seated) = channel::<Seats>();
        let back = tagged_alloc::scope(Tag::Sim, || Box::new(front.clone()));
        let run = move || {
            let Seats { minds, given } = seated.recv().expect("sent right after the start");
            Worker {
                minds,
                orders,
                keeping,
                thoughts: Vec::new(),
                thought: Duration::ZERO,
                parted: None,
                done,
            }
            .run(back, given, &inbox)
        };
        let Ok(worker) = spawn_named(Tag::Sim, "match", run) else {
            return Err(Box::new(seats));
        };
        // The thread waits for them, so this can't fail.
        let _ = seat.send(seats);
        Ok(Twin {
            jobs,
            done: outbox,
            worker: Some(worker),
            asked: false,
            ready: None,
            thoughts: Vec::new(),
            words: Vec::new(),
        })
    }

    /// Have the next tick played with `orders` after the minds' own. Only
    /// when the last one asked for has been taken.
    pub fn ask(&mut self, orders: Vec<PlayerCommand>) {
        assert!(!self.asked, "the last tick has not been taken");
        self.asked = true;
        self.send(Job::Tick(orders));
    }

    /// Whether a tick has been asked for and not taken.
    pub fn asked(&self) -> bool {
        self.asked
    }

    /// Whether the tick asked for is played and can be taken without a
    /// wait.
    pub fn ready(&mut self) -> bool {
        while self.ready.is_none() {
            match self.done.try_recv() {
                Ok(done) => self.keep(done),
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => self.fell_over(),
            }
        }
        true
    }

    /// [`Twin::ready`], but give it up to `wait` to be so.
    pub fn ready_within(&mut self, wait: Duration) -> bool {
        let until = Instant::now() + wait;
        while !self.ready() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            match self.done.recv_timeout(left) {
                Ok(done) => self.keep(done),
                Err(RecvTimeoutError::Timeout) => return false,
                Err(RecvTimeoutError::Disconnected) => self.fell_over(),
            }
        }
        true
    }

    /// Bring the tick asked for to the front: `front` becomes the world
    /// after it. Waits for it if it isn't [`Twin::ready`].
    pub fn take(&mut self, front: &mut World) -> Ticked {
        assert!(self.asked, "no tick has been asked for");
        while self.ready.is_none() {
            match self.done.recv() {
                Ok(done) => self.keep(done),
                Err(_) => self.fell_over(),
            }
        }
        let (mut world, ticked) = self.ready.take().expect("just checked");
        self.asked = false;
        debug_assert_eq!(world.tick_count(), front.tick_count() + 1);
        std::mem::swap(front, &mut *world);
        let commands = ticked.commands.clone();
        self.send(Job::Behind(world, commands, ticked.kept.hash));
        ticked
    }

    /// The orders the minds have given since last asked, under
    /// [`Orders::Out`].
    pub fn thoughts(&mut self) -> std::vec::Drain<'_, PlayerCommand> {
        self.keep_all();
        self.thoughts.drain(..)
    }

    /// What the minds have told their allies since last asked
    /// ([`Minds::words`]).
    pub fn words(&mut self) -> Vec<Word> {
        self.keep_all();
        std::mem::take(&mut self.words)
    }

    /// Put away all the thread has sent so far.
    fn keep_all(&mut self) {
        while let Ok(done) = self.done.try_recv() {
            self.keep(done);
        }
    }

    /// Have the thread do `change` to the minds before its next work, with
    /// the world it has then. A mind taken away gives no more orders, not
    /// even those it had ready for the next tick (under [`Orders::Out`]
    /// those are out already, and may still be in [`Twin::thoughts`]).
    pub fn minds(&mut self, change: impl FnOnce(&mut Minds, &World) + Send + 'static) {
        self.send(Job::Minds(Box::new(change)));
    }

    /// End the twin and get the computer players back, with the orders of
    /// theirs that were neither played nor heard ([`Twin::thoughts`]) yet
    /// and what they have said that nobody has heard ([`Twin::words`]).
    /// They have thought about the front as it stands, so this waits for a
    /// plan being made. Only when the last tick asked for has been taken:
    /// it would be lost, and the orders in it. (A match that is over needs
    /// no stop: the thread of a twin that is dropped ends by itself.)
    pub fn stop(self) -> Seats {
        assert!(!self.asked, "the last tick has not been taken");
        let Twin {
            jobs,
            done,
            worker,
            mut thoughts,
            mut words,
            ..
        } = self;
        drop(jobs);
        let worker = worker.expect("it runs until it is stopped");
        let (mut minds, mut given) =
            (worker.join()).unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        given.append(&mut thoughts);
        for done in done.try_iter() {
            match done {
                Done::Thoughts(mut orders) => given.append(&mut orders),
                Done::Words(mut more) => words.append(&mut more),
                Done::Tick(..) => unreachable!("the last tick has been taken"),
            }
        }
        minds.put_back(words);
        Seats {
            minds,
            given: Some(given),
        }
    }

    fn keep(&mut self, done: Done) {
        match done {
            Done::Tick(world, ticked) => self.ready = Some((world, ticked)),
            Done::Thoughts(mut orders) => self.thoughts.append(&mut orders),
            Done::Words(mut words) => self.words.append(&mut words),
        }
    }

    fn send(&mut self, job: Job) {
        if self.jobs.send(job).is_err() {
            self.fell_over();
        }
    }

    /// The thread is gone though nobody stopped it: it panicked, and so
    /// does this one, with the same words (the crash report was written
    /// there).
    fn fell_over(&mut self) -> ! {
        match self.worker.take().map(JoinHandle::join) {
            Some(Err(panic)) => std::panic::resume_unwind(panic),
            _ => panic!("the match's thread ended by itself"),
        }
    }
}

impl Worker {
    fn run(
        mut self,
        back: Box<World>,
        given: Option<Vec<PlayerCommand>>,
        inbox: &Receiver<Job>,
    ) -> (Minds, Vec<PlayerCommand>) {
        match given {
            Some(orders) => self.give(orders),
            None => self.think(&back),
        }
        // The world this thread has now; none between giving a tick to the
        // frame and getting the old front back.
        let mut back = Some(back);
        // Changes to the minds that came while it had none.
        let mut waiting = Vec::new();
        while let Ok(job) = inbox.recv() {
            match (job, back.as_deref_mut()) {
                (Job::Tick(mut orders), Some(world)) => {
                    let mut commands = std::mem::take(&mut self.thoughts);
                    commands.append(&mut orders);
                    let start = Instant::now();
                    let stats = world.tick(&commands);
                    let took = start.elapsed();
                    let ticked = Ticked {
                        commands,
                        stats,
                        kept: self.keeping.look(world),
                        took,
                        thought: self.thought,
                        parted: self.parted.take(),
                    };
                    let world = back.take().expect("matched");
                    if self.done.send(Done::Tick(world, ticked)).is_err() {
                        break;
                    }
                }
                (Job::Minds(change), Some(world)) => self.change(change, world),
                (Job::Behind(mut world, commands, hash), _) => {
                    world.tick(&commands);
                    if hash.is_some_and(|h| h != world.state_hash()) {
                        self.parted = Some(world.tick_count());
                    }
                    for change in waiting.drain(..) {
                        self.change(change, &world);
                    }
                    self.think(&world);
                    back = Some(world);
                }
                // The frame gives the old front back before it asks for
                // anything else, but the minds may be spoken to at any time.
                (Job::Minds(change), None) => waiting.push(change),
                (Job::Tick(_), None) => unreachable!("a tick is asked for after the last is taken"),
            }
        }
        (self.minds, self.thoughts)
    }

    fn change(&mut self, change: OnMinds, world: &World) {
        tagged_alloc::scope(Tag::Ai, || change(&mut self.minds, world));
        let given = std::mem::take(&mut self.thoughts);
        self.give(given);
    }

    /// Have the minds think about `world`, whose next tick is the next to
    /// play.
    fn think(&mut self, world: &World) {
        let start = Instant::now();
        let mut orders = Vec::new();
        tagged_alloc::scope(Tag::Ai, || self.minds.tick(world, &mut orders));
        self.thought = start.elapsed();
        let words = self.minds.words();
        if !words.is_empty() {
            let _ = self.done.send(Done::Words(words));
        }
        self.give(orders);
    }

    /// Pass on the `orders` the minds have given for the next tick, but none
    /// of a mind that has been taken away since.
    fn give(&mut self, mut orders: Vec<PlayerCommand>) {
        orders.retain(|order| self.minds.get(order.player).is_some());
        match self.orders {
            Orders::NextTick => self.thoughts = orders,
            Orders::Out => {
                if !orders.is_empty() {
                    // Nobody left to hear it is the frame having stopped.
                    let _ = self.done.send(Done::Thoughts(orders));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tables;
    use crate::play::Match;
    use gc_ai::terrain::Terrain;
    use gc_map::FieldMap;
    use gc_replay::{Recorder, Replay};
    use gc_ui::lobby::{Budget, LobbySettings, MapSize, MatchStart, Slot, SlotKind};
    use std::path::Path;

    fn goldens() -> Vec<(String, Replay)> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../replays");
        let files = gc_replay::files_in(&folder).expect("the replays folder");
        assert!(files.len() >= 4, "golden replays missing from {folder:?}");
        let load = |f: &std::path::PathBuf| Replay::load(f).expect("readable");
        files
            .iter()
            .map(|f| (f.display().to_string(), load(f)))
            .collect()
    }

    fn start(front: &World, seats: Seats, orders: Orders, keeping: Keeping) -> Twin {
        (Twin::start(front, seats, orders, keeping).ok()).expect("a thread")
    }

    /// How much of each golden is played through a twin: its first minute,
    /// and in a release build the whole of it. (That a copied world goes on
    /// as the first to the very end is the goldens' own test, in gc_replay.)
    const TICKS_EACH: u32 = if cfg!(debug_assertions) {
        1200
    } else {
        u32::MAX
    };

    /// Every golden plays through a twin exactly as it was recorded, and
    /// what the twin's recorder writes is the recording.
    #[test]
    fn a_match_with_a_twin_is_the_same_match() {
        let goldens = goldens();
        std::thread::scope(|s| {
            for (file, replay) in &goldens {
                s.spawn(move || {
                    let mut front = replay.new_world();
                    let setup = replay.setup();
                    let mut rec = Recorder::new(&setup, &front, replay.note.clone());
                    let seats = Seats {
                        minds: Minds::new(Terrain::open(replay.map_tiles)),
                        given: None,
                    };
                    let mut twin = start(&front, seats, Orders::NextTick, rec.keeping());
                    let end = replay.ticks.min(TICKS_EACH);
                    for tick in 0..end {
                        twin.ask(replay.commands_at(tick).to_vec());
                        let ticked = twin.take(&mut front);
                        assert_eq!(ticked.parted, None, "{file}");
                        rec.note(&ticked.commands, ticked.kept);
                        assert_eq!(front.tick_count(), tick + 1);
                    }
                    twin.stop();
                    let played = rec.finish();
                    let turns = replay.turns.partition_point(|t| t.0 < end);
                    let hashes = replay.checkpoints.partition_point(|c| c.0 <= end);
                    assert_eq!(played.turns, replay.turns[..turns], "{file}");
                    assert_eq!(played.checkpoints, replay.checkpoints[..hashes], "{file}");
                });
            }
        });
    }

    /// Four computer players on a small field.
    fn battle() -> Match {
        let slot = |i: usize| Slot {
            kind: SlotKind::Ai,
            name: format!("AI {i}"),
            team: (i % 2) as u8,
            ..Slot::open(i)
        };
        let start = MatchStart {
            settings: LobbySettings {
                budget: Budget::Skirmish,
                map_size: MapSize::Small,
                ..LobbySettings::default()
            },
            players: (0..4).map(slot).collect(),
            local_player: 0,
            seed: None,
            id: 0,
        };
        let tables = Tables::new(crate::test_data());
        let map = FieldMap::new(0, 256, 9, 4).make();
        Match::new(&start, 9, &map, &tables, false, None)
    }

    /// Computer players on the twin's thread give the orders they would have
    /// given between the frames, on the same ticks, however often the twin
    /// is stopped on the way: to start another at once, or after a tick
    /// played without one.
    #[test]
    fn minds_on_the_twins_thread_give_the_same_orders() {
        const TICKS: u32 = 1200;
        let mut plain = battle();
        for _ in 0..TICKS {
            plain.step(&[]);
        }
        let Match {
            world: mut front,
            minds,
            ..
        } = battle();
        let seats = Seats { minds, given: None };
        let mut twin = start(&front, seats, Orders::NextTick, Keeping::default());
        let mut orders = 0;
        while front.tick_count() < plain.world.tick_count() {
            twin.ask(Vec::new());
            orders += twin.take(&mut front).commands.len();
            if front.tick_count().is_multiple_of(7) {
                let mut seats = twin.stop();
                if front.tick_count().is_multiple_of(2) {
                    let given = seats.given.take().expect("they have thought");
                    orders += given.len();
                    front.tick(&given);
                }
                twin = start(&front, seats, Orders::NextTick, Keeping::default());
            }
        }
        assert!(orders > 20, "they fight: {orders} orders");
        assert_eq!(front.state_hash(), plain.world.state_hash());
        assert_eq!(twin.stop().minds.iter().count(), 4);
    }

    /// A host's computer players answer each tick once, and every order of
    /// theirs is heard or comes back at the end. Changing who plays reaches
    /// the thread.
    #[test]
    fn a_hosts_minds_send_their_orders_out() {
        let Match {
            world: mut front,
            minds,
            ..
        } = battle();
        let mut alone = battle();
        let seats = Seats { minds, given: None };
        let mut twin = start(&front, seats, Orders::Out, Keeping::default());
        let (mut sent, mut expected) = (Vec::new(), Vec::new());
        alone.think(&mut expected);
        for _ in 0..200 {
            twin.ask(Vec::new());
            assert!(twin.take(&mut front).commands.is_empty());
            sent.extend(twin.thoughts());
            alone.play_turn(&[]);
            alone.think(&mut expected);
        }
        assert!(!expected.is_empty(), "they give orders");
        twin.minds(|minds, world| {
            assert_eq!(world.tick_count(), 201);
            minds.remove(2);
        });
        let seats = twin.stop();
        sent.extend(seats.given.expect("they have thought"));
        assert_eq!(sent, expected);
        assert_eq!(seats.minds.iter().count(), 3);
    }

    /// Nobody waits for the thread of a twin that is dropped, in the middle
    /// of anything: it ends by itself.
    #[test]
    fn a_dropped_twins_thread_ends() {
        for taken in [false, true] {
            let Match {
                world: mut front,
                minds,
                ..
            } = battle();
            let seats = Seats { minds, given: None };
            let mut twin = start(&front, seats, Orders::NextTick, Keeping::default());
            twin.ask(Vec::new());
            if taken {
                twin.take(&mut front);
            }
            let worker = twin.worker.take().expect("running");
            drop(twin);
            worker.join().expect("it ends without a panic");
        }
    }

    /// The orders a mind had ready go with it, taken away while a twin runs
    /// or between two.
    #[test]
    fn a_mind_taken_away_gives_no_more_orders() {
        let Match { world, minds, .. } = battle();
        let ready = |player| PlayerCommand {
            player,
            command: gc_sim::Command::Ready,
        };
        let mut seats = Seats {
            minds,
            given: Some(vec![ready(1), ready(2), ready(3)]),
        };
        for orders in [Orders::NextTick, Orders::Out] {
            seats.minds.remove(3);
            let mut twin = start(&world, seats, orders, Keeping::default());
            if orders == Orders::NextTick {
                twin.minds(|minds, _| {
                    minds.remove(2);
                });
            }
            seats = twin.stop();
            assert_eq!(seats.given, Some(vec![ready(1)]), "{orders:?}");
        }
    }

    /// Stopping a twin with a tick under way would lose the orders in it.
    #[test]
    #[should_panic(expected = "has not been taken")]
    fn a_twin_is_not_stopped_with_a_tick_under_way() {
        let Match { world, minds, .. } = battle();
        let seats = Seats { minds, given: None };
        let mut twin = start(&world, seats, Orders::NextTick, Keeping::default());
        twin.ask(Vec::new());
        twin.stop();
    }

    #[test]
    fn a_panic_on_the_twins_thread_is_the_frames_too() {
        let Match {
            world: mut front,
            minds,
            ..
        } = battle();
        let seats = Seats { minds, given: None };
        let mut twin = start(&front, seats, Orders::NextTick, Keeping::default());
        twin.minds(|_, _| panic!("a mind lost it"));
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            twin.ask(Vec::new());
            twin.take(&mut front);
        }));
        let words = caught.expect_err("it panics");
        assert_eq!(words.downcast_ref::<&str>(), Some(&"a mind lost it"));
    }
}
