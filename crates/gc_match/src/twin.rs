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

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gc_ai::Minds;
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
}

/// The second world of a match and the thread that plays it.
pub struct Twin {
    jobs: Option<Sender<Job>>,
    done: Receiver<Done>,
    worker: Option<JoinHandle<Minds>>,
    /// Ticks asked for and not yet taken: one at most.
    asked: bool,
    ready: Option<(Box<World>, Ticked)>,
    thoughts: Vec<PlayerCommand>,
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
    /// Set a twin going beside `front`, with the match's `minds` on its
    /// thread. `keeping` is what the match's recorder wants of each tick
    /// (`Recorder::keeping`).
    ///
    /// # Errors
    ///
    /// The minds back, when the system has no thread to give: the match
    /// goes on without a twin.
    pub fn start(
        front: &World,
        minds: Minds,
        orders: Orders,
        keeping: Keeping,
    ) -> Result<Twin, Box<Minds>> {
        let (jobs, inbox) = channel();
        let (done, outbox) = channel();
        // The minds go over once the thread is there, so they are not lost
        // with it.
        let (seats, seated) = channel();
        let back = tagged_alloc::scope(Tag::Sim, || Box::new(front.clone()));
        let run = move || {
            let minds = seated.recv().expect("the minds come right after the start");
            Worker {
                minds,
                orders,
                keeping,
                thoughts: Vec::new(),
                thought: Duration::ZERO,
                parted: None,
                done,
            }
            .run(back, &inbox)
        };
        let Ok(worker) = spawn_named(Tag::Sim, "match", run) else {
            return Err(Box::new(minds));
        };
        // The thread waits for them, so this can't fail.
        let _ = seats.send(minds);
        Ok(Twin {
            jobs: Some(jobs),
            done: outbox,
            worker: Some(worker),
            asked: false,
            ready: None,
            thoughts: Vec::new(),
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
        while let Ok(done) = self.done.try_recv() {
            self.keep(done);
        }
        self.thoughts.drain(..)
    }

    /// Have the thread do `change` to the minds before its next work, with
    /// the world it has then.
    pub fn minds(&mut self, change: impl FnOnce(&mut Minds, &World) + Send + 'static) {
        self.send(Job::Minds(Box::new(change)));
    }

    /// End the twin and get the minds back. A tick asked for and not taken
    /// is lost, so take it first.
    pub fn stop(mut self) -> Minds {
        self.jobs = None;
        let worker = self.worker.take().expect("it runs until it is stopped");
        match worker.join() {
            Ok(minds) => minds,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    }

    fn keep(&mut self, done: Done) {
        match done {
            Done::Tick(world, ticked) => self.ready = Some((world, ticked)),
            Done::Thoughts(mut orders) => self.thoughts.append(&mut orders),
        }
    }

    fn send(&mut self, job: Job) {
        let jobs = self.jobs.as_ref().expect("it runs until it is stopped");
        if jobs.send(job).is_err() {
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
    fn run(mut self, back: Box<World>, inbox: &Receiver<Job>) -> Minds {
        // The world this thread has now; none between giving a tick to the
        // frame and getting the old front back.
        let mut back = Some(back);
        // Jobs that came while it had none.
        let mut waiting = Vec::new();
        if self.orders == Orders::NextTick {
            self.think(back.as_deref().expect("just made"));
        }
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
                (Job::Minds(change), Some(world)) => {
                    let minds = &mut self.minds;
                    tagged_alloc::scope(Tag::Ai, || change(minds, world));
                }
                (Job::Behind(mut world, commands, hash), _) => {
                    world.tick(&commands);
                    if hash.is_some_and(|h| h != world.state_hash()) {
                        self.parted = Some(world.tick_count());
                    }
                    let minds = &mut self.minds;
                    for change in waiting.drain(..) {
                        let change: OnMinds = change;
                        tagged_alloc::scope(Tag::Ai, || change(minds, &world));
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
        self.minds
    }

    /// Have the minds think about `world`, whose next tick is the next to
    /// play.
    fn think(&mut self, world: &World) {
        let start = Instant::now();
        let mut orders = std::mem::take(&mut self.thoughts);
        tagged_alloc::scope(Tag::Ai, || self.minds.tick(world, &mut orders));
        self.thought = start.elapsed();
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
                    let minds = Minds::new(Terrain::open(replay.map_tiles));
                    let mut twin = Twin::start(&front, minds, Orders::NextTick, rec.keeping())
                        .ok()
                        .unwrap();
                    for tick in 0..replay.ticks {
                        twin.ask(replay.commands_at(tick).to_vec());
                        let ticked = twin.take(&mut front);
                        assert_eq!(ticked.parted, None, "{file}");
                        rec.note(&ticked.commands, ticked.kept);
                        assert_eq!(front.tick_count(), tick + 1);
                    }
                    twin.stop();
                    let played = rec.finish();
                    assert_eq!(played.turns, replay.turns, "{file}");
                    assert_eq!(played.checkpoints, replay.checkpoints, "{file}");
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
        };
        let tables = Tables::new(crate::test_data());
        let map = FieldMap::new(0, 256, 9, 4).make();
        Match::new(&start, 9, &map, &tables, false, None)
    }

    /// Computer players on the twin's thread give the orders they would have
    /// given between the frames, on the same ticks.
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
        let mut twin = Twin::start(&front, minds, Orders::NextTick, Keeping::default())
            .ok()
            .unwrap();
        let mut orders = 0;
        for _ in 0..TICKS {
            twin.ask(Vec::new());
            orders += twin.take(&mut front).commands.len();
        }
        assert!(orders > 20, "they fight: {orders} orders");
        assert_eq!(front.state_hash(), plain.world.state_hash());
        assert_eq!(twin.stop().iter().count(), 4);
    }

    /// A host's computer players answer each tick once, and changing who
    /// plays reaches the thread.
    #[test]
    fn a_hosts_minds_send_their_orders_out() {
        let Match {
            world: mut front,
            minds,
            ..
        } = battle();
        let mut alone = battle();
        let mut twin = Twin::start(&front, minds, Orders::Out, Keeping::default())
            .ok()
            .unwrap();
        let (mut sent, mut expected) = (Vec::new(), Vec::new());
        for _ in 0..200 {
            twin.ask(Vec::new());
            assert!(twin.take(&mut front).commands.is_empty());
            alone.play_turn(&[]);
            alone.think(&mut expected);
        }
        twin.minds(|minds, world| {
            assert_eq!(world.tick_count(), 201);
            minds.remove(2);
        });
        // The change comes after every thought asked for so far.
        let done = std::time::Instant::now();
        while sent.len() < expected.len() && done.elapsed() < Duration::from_secs(20) {
            sent.extend(twin.thoughts());
            std::thread::yield_now();
        }
        assert_eq!(sent, expected);
        assert_eq!(twin.stop().iter().count(), 3);
    }

    #[test]
    fn a_panic_on_the_twins_thread_is_the_frames_too() {
        let Match {
            world: mut front,
            minds,
            ..
        } = battle();
        let mut twin = Twin::start(&front, minds, Orders::NextTick, Keeping::default())
            .ok()
            .unwrap();
        twin.minds(|_, _| panic!("a mind lost it"));
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            twin.ask(Vec::new());
            twin.take(&mut front);
        }));
        let words = caught.expect_err("it panics");
        assert_eq!(words.downcast_ref::<&str>(), Some(&"a mind lost it"));
    }
}
