//! A match built again from its recording, on a thread of its own: what
//! "Continue" on the main menu goes on from, and what opening a recording
//! at a battle waits for, while the window stays live and shows how far
//! along it is.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;

use gc_platform::tagged_alloc::Tag;
use gc_platform::thread::spawn_named;
use gc_replay::{Divergence, Replay};
use gc_sim::World;

/// A recording being played to one of its ticks. Dropping it stops the
/// work.
pub struct Rebuild {
    replay: Arc<Replay>,
    /// The tick it is played to.
    to: u32,
    now: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    /// The worker, until its world has been taken.
    worker: Option<JoinHandle<Result<Option<World>, Divergence>>>,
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

impl Rebuild {
    /// Start playing `replay` to `tick` (or its end).
    pub fn start(replay: Arc<Replay>, tick: u32) -> Rebuild {
        let to = tick.min(replay.ticks);
        let now = Arc::new(AtomicU32::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let work = {
            let (replay, now, stop) = (replay.clone(), now.clone(), stop.clone());
            move || {
                replay.verify_to(to, |tick| {
                    now.store(tick, Ordering::Relaxed);
                    !stop.load(Ordering::Relaxed)
                })
            }
        };
        let worker = spawn_named(Tag::Sim, "rebuild", work).ok();
        Rebuild {
            replay,
            to,
            now,
            stop,
            worker,
        }
    }

    /// The recording it plays.
    pub fn replay(&self) -> &Arc<Replay> {
        &self.replay
    }

    /// How far along it is, 0 to 1.
    pub fn progress(&self) -> f32 {
        if self.to == 0 {
            return 1.0;
        }
        self.now.load(Ordering::Relaxed) as f32 / self.to as f32
    }

    /// The world at the tick asked for, once it is there; `None` while it
    /// is still being played. Ask no more after the answer.
    pub fn poll(&mut self) -> Option<Result<World, Failed>> {
        if self.worker.as_ref().is_some_and(|w| !w.is_finished()) {
            return None;
        }
        let done = self.worker.take().and_then(|w| w.join().ok());
        Some(match done {
            Some(Ok(Some(world))) => Ok(world),
            Some(Err(d)) => Err(Failed::Differs(d)),
            Some(Ok(None)) | None => Err(Failed::Broke),
        })
    }
}

impl Drop for Rebuild {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_replay::Recorder;
    use gc_sim::scenario::{DRILL_UNITS, Drill, ribs_map};
    use gc_sim::{Capacities, Ground, MatchSetup};
    use std::time::{Duration, Instant};

    /// Ten seconds of the scripted drill, as a recording, and its world.
    fn drill() -> (Replay, World) {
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

    fn wait(rebuild: &mut Rebuild) -> Result<World, Failed> {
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
        let mut rebuild = Rebuild::start(replay.clone(), u32::MAX);
        let back = wait(&mut rebuild).expect("the same match");
        assert_eq!(back.tick_count(), 200);
        assert_eq!(back.state_hash(), world.state_hash());
        // Part of the way.
        let mut rebuild = Rebuild::start(replay.clone(), 90);
        assert_eq!(wait(&mut rebuild).expect("the same").tick_count(), 90);
        assert!(rebuild.progress() > 0.9);
    }

    #[test]
    fn a_recording_that_plays_out_otherwise_says_so() {
        let (mut replay, _) = drill();
        replay.checkpoints[3].1 ^= 1;
        let tick = replay.checkpoints[3].0;
        let mut rebuild = Rebuild::start(Arc::new(replay), u32::MAX);
        match wait(&mut rebuild) {
            Err(Failed::Differs(d)) => assert_eq!(d.tick, tick),
            other => panic!("{:?}", other.err()),
        }
    }
}
