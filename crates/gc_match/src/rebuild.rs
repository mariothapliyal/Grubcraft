//! A recording played on to a later tick on a thread of its own, while the
//! window stays live and shows how far along it is: how a replay being
//! watched is wound on.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;

use gc_platform::tagged_alloc::Tag;
use gc_platform::thread::spawn_named;
use gc_replay::{Divergence, Replay};
use gc_sim::World;

/// The thread playing it, and what it ends with: nothing if it was told to stop.
type Worker<N> = JoinHandle<Result<Option<(World, N)>, Divergence>>;

/// A recording being played to one of its ticks. `N` is what was noted on
/// the way (the match's chronicle, what a side has explored), which the
/// world alone does not hold. Dropping it stops the work.
pub struct Rebuild<N = ()> {
    /// The ticks it is played from and to.
    ticks: (u32, u32),
    now: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    /// The worker, until its world has been taken.
    worker: Option<Worker<N>>,
}

/// Why there is no world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failed {
    /// The recording plays out otherwise here than where it was made.
    Differs(Divergence),
    /// The thread couldn't start, or fell over.
    Broke,
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Failed::Differs(d) => d.fmt(f),
            Failed::Broke => write!(f, "the recording could not be played"),
        }
    }
}

impl<N: Send + 'static> Rebuild<N> {
    /// Start playing `replay` to `tick` (or its end), calling `note` after
    /// every tick with `notes` and the world. It is played from its start,
    /// or on from the world `from`, which must be of the same match.
    pub fn start(
        replay: Arc<Replay>,
        from: Option<World>,
        tick: u32,
        mut notes: N,
        mut note: impl FnMut(&mut N, &World) + Send + 'static,
    ) -> Rebuild<N> {
        let to = tick.min(replay.ticks);
        let start = from.as_ref().map_or(0, World::tick_count);
        let now = Arc::new(AtomicU32::new(start));
        let stop = Arc::new(AtomicBool::new(false));
        let work = {
            let (now, stop) = (now.clone(), stop.clone());
            move || {
                let from = from.unwrap_or_else(|| replay.new_world());
                let world = replay.verify_on(from, to, |world| {
                    note(&mut notes, world);
                    now.store(world.tick_count(), Ordering::Relaxed);
                    !stop.load(Ordering::Relaxed)
                })?;
                Ok(world.map(|world| (world, notes)))
            }
        };
        let worker = spawn_named(Tag::Sim, "rebuild", work).ok();
        Rebuild {
            ticks: (start, to),
            now,
            stop,
            worker,
        }
    }
}

impl<N> Rebuild<N> {
    /// How far along it is, 0 to 1.
    pub fn progress(&self) -> f32 {
        let (from, to) = self.ticks;
        if to <= from {
            return 1.0;
        }
        (self.now.load(Ordering::Relaxed) - from) as f32 / (to - from) as f32
    }

    /// The world at the tick asked for, once it is there; `None` while it
    /// is still being played. Ask no more after the answer.
    pub fn poll(&mut self) -> Option<Result<(World, N), Failed>> {
        if self.worker.as_ref().is_some_and(|w| !w.is_finished()) {
            return None;
        }
        let done = self.worker.take().and_then(|w| w.join().ok());
        Some(match done {
            Some(Ok(Some(done))) => Ok(done),
            Some(Err(d)) => Err(Failed::Differs(d)),
            Some(Ok(None)) | None => Err(Failed::Broke),
        })
    }
}

impl<N> Drop for Rebuild<N> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use gc_replay::Recorder;
    use gc_sim::scenario::{DRILL_UNITS, Drill, ribs_map};
    use gc_sim::{Capacities, Ground, MatchSetup};
    use std::time::{Duration, Instant};

    /// Ten seconds of the scripted drill, as a recording, and its world.
    pub(crate) fn drill() -> (Replay, World) {
        let nav = ribs_map(64);
        let setup = MatchSetup {
            seed: 7,
            capacities: Capacities { regiments: 64 },
            units: &DRILL_UNITS,
            map_tiles: 64,
            nav: &nav,
            teams: &[0, 1, 0, 1],
            ground: Ground {
                heights: &[],
                water_level: 0,
                cover: &[],
                growth: &[],
                footing: &[],
                flow: &[],
                water_levels: &[],
            },
            champions: false,
            sky: gc_sim::Sky::STILL,
            generals: true,
        };
        let mut drill = Drill::new(7);
        drill.regiments_per_player = 6;
        drill.map_tiles = 64;
        let mut world = World::new(&setup);
        let mut rec = Recorder::new(&setup, &world, "drill");
        let mut commands = Vec::new();
        for _ in 0..200 {
            drill.commands_for(&world, &mut commands);
            rec.tick(&mut world, &commands);
        }
        (rec.finish(), world)
    }

    fn wait<N>(rebuild: &mut Rebuild<N>) -> Result<(World, N), Failed> {
        let start = Instant::now();
        loop {
            if let Some(done) = rebuild.poll() {
                return done;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "it never ends");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_match_is_built_again_as_it_stood() {
        let (replay, world) = drill();
        let replay = Arc::new(replay);
        let mut rebuild = Rebuild::start(replay.clone(), None, u32::MAX, Vec::new(), |seen, w| {
            seen.push(w.tick_count());
        });
        let (back, seen) = wait(&mut rebuild).expect("the same match");
        assert!(seen.into_iter().eq(1..=200), "every tick is noted once");
        assert_eq!(back.tick_count(), 200);
        assert_eq!(back.state_hash(), world.state_hash());
        // Part of the way.
        let mut rebuild = Rebuild::start(replay.clone(), None, 90, (), |(), _| {});
        let (back, ()) = wait(&mut rebuild).expect("the same match");
        assert_eq!(back.tick_count(), 90);
        assert!(rebuild.progress() >= 1.0);
        // And on from there, counted from there.
        let (go, going) = std::sync::mpsc::channel::<()>();
        let mut rebuild = Rebuild::start(replay, Some(back), 200, 0, move |ticks, _| {
            if *ticks == 0 {
                going.recv().expect("told to go on");
            }
            *ticks += 1;
        });
        assert_eq!(rebuild.progress(), 0.0);
        go.send(()).expect("it waits");
        let (back, ticks) = wait(&mut rebuild).expect("the same match");
        assert!(rebuild.progress() >= 1.0);
        assert_eq!(ticks, 110);
        assert_eq!(back.state_hash(), world.state_hash());
    }

    #[test]
    fn a_recording_that_plays_out_otherwise_says_so() {
        let (mut replay, _) = drill();
        replay.checkpoints[3].1 ^= 1;
        let tick = replay.checkpoints[3].0;
        let mut rebuild = Rebuild::start(Arc::new(replay), None, u32::MAX, (), |(), _| {});
        match wait(&mut rebuild) {
            Err(Failed::Differs(d)) => assert_eq!(d.tick, tick),
            other => panic!("{:?}", other.err()),
        }
    }
}
