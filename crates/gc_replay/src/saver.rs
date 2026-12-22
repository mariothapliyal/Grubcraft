//! Saving a match's recording as it is played, on a thread of its own.
//!
//! The recording holds the whole map, so writing it out takes tens of
//! milliseconds: too long for a frame, and it is done every minute. The
//! thread keeps its own copy, made once, and each save only tells it what
//! was played since the last.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use gc_platform::logln;
use gc_platform::tagged_alloc::Tag;
use gc_platform::thread::spawn_named;
use gc_sim::PlayerCommand;

use crate::{Header, Replay};

/// Writes one match's recording to its file. Dropping it waits for the last
/// save to be on the disk.
pub struct Saver {
    path: PathBuf,
    news: Option<Sender<News>>,
    /// The thread; none if the system had none to give, and then the saves
    /// are made where they are asked for.
    worker: Option<JoinHandle<()>>,
    /// How much of the recording has been passed on.
    turns: usize,
    checkpoints: usize,
}

/// What a recording has gained since the last save.
struct News {
    header: Header,
    ticks: u32,
    turns: Vec<(u32, Vec<PlayerCommand>)>,
    checkpoints: Vec<(u32, u64)>,
}

impl Saver {
    /// A saver for the match `replay` records, to the file `path`. Nothing
    /// is written until [`Saver::save`].
    pub fn new(replay: &Replay, path: PathBuf) -> Saver {
        let (news, inbox) = channel();
        let (copy, to) = (replay.clone(), path.clone());
        let worker = spawn_named(Tag::Other, "recording", move || run(copy, &to, &inbox)).ok();
        Saver {
            path,
            news: Some(news),
            worker,
            turns: replay.turns.len(),
            checkpoints: replay.checkpoints.len(),
        }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Save the recording as it stands: `replay` is the one the saver was
    /// made with, further on. Returns at once. Trouble goes in the log.
    pub fn save(&mut self, replay: &Replay) {
        let news = News {
            header: replay.header.clone(),
            ticks: replay.ticks,
            turns: replay.turns[self.turns..].to_vec(),
            checkpoints: replay.checkpoints[self.checkpoints..].to_vec(),
        };
        self.turns = replay.turns.len();
        self.checkpoints = replay.checkpoints.len();
        let told =
            (self.worker.is_some()) && (self.news.as_ref()).is_some_and(|to| to.send(news).is_ok());
        if !told {
            write(replay, &self.path);
        }
    }

    /// Wait for every save asked for to be on the disk.
    pub fn finish(mut self) {
        self.wait();
    }

    fn wait(&mut self) {
        self.news = None;
        if let Some(worker) = self.worker.take() {
            // A panic there was reported there.
            let _ = worker.join();
        }
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.wait();
    }
}

fn run(mut replay: Replay, path: &std::path::Path, inbox: &Receiver<News>) {
    while let Ok(first) = inbox.recv() {
        // Saves that piled up behind a slow disk are one save.
        for news in std::iter::once(first).chain(inbox.try_iter()) {
            replay.header = news.header;
            replay.ticks = news.ticks;
            replay.turns.extend(news.turns);
            replay.checkpoints.extend(news.checkpoints);
        }
        write(&replay, path);
    }
}

/// Flushed to the disk, since no frame waits for it: after a power cut the
/// match can still be gone on with.
fn write(replay: &Replay, path: &std::path::Path) {
    if let Err(e) = gc_platform::fsutil::write_durable(path, &replay.encode()) {
        logln!(
            "grubcraft: could not save the replay {}: {e}",
            path.display()
        );
    }
}
