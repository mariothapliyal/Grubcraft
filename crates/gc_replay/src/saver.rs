//! Saving a match's recording as it is played, on a thread of its own.
//!
//! The recording holds the whole map, so writing it out takes tens of
//! milliseconds: too long for a frame, and it is done every minute. The
//! thread keeps its own copy, made once, and each save only tells it what
//! was played since the last.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use gc_platform::logln;
use gc_platform::tagged_alloc::Tag;
use gc_platform::thread::spawn_named;
use gc_sim::PlayerCommand;

use crate::{Header, Replay};

/// How often a save is tried, and how long after one that failed the next
/// is. On Windows a virus scanner or a backup may hold the file for a
/// moment, and a match's last save has no later one to make up for it.
const TRIES: u32 = 4;
const TRY_AGAIN: Duration = Duration::from_millis(100);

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

enum News {
    Save(Gain),
    /// Say when every save so far is on the disk.
    Flush(Sender<()>),
}

/// What a recording has gained since the last save.
struct Gain {
    header: Header,
    ticks: u32,
    turns: Vec<(u32, Vec<PlayerCommand>)>,
    checkpoints: Vec<(u32, u64)>,
}

impl Saver {
    /// A saver for the match `replay` records, to the file `path`. Nothing
    /// is written until [`Saver::save`]. While there is one, nothing else
    /// in the game may write that file: two writers at once would spoil it.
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

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Save the recording as it stands: `replay` is the one the saver was
    /// made with, further on. Returns at once. Trouble goes in the log.
    pub fn save(&mut self, replay: &Replay) {
        let gain = Gain {
            header: replay.header.clone(),
            ticks: replay.ticks,
            turns: replay.turns[self.turns..].to_vec(),
            checkpoints: replay.checkpoints[self.checkpoints..].to_vec(),
        };
        self.turns = replay.turns.len();
        self.checkpoints = replay.checkpoints.len();
        let told = (self.news.as_ref()).is_some_and(|to| to.send(News::Save(gain)).is_ok());
        if !told {
            write(replay, &self.path);
        }
    }

    /// Wait for every save asked for to be on the disk, as dropping it does.
    pub fn flush(&mut self) {
        let (told, heard) = channel();
        if let Some(news) = &self.news
            && news.send(News::Flush(told)).is_ok()
        {
            // An error is the thread gone, and nothing left to wait for.
            let _ = heard.recv();
        }
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.news = None;
        if let Some(worker) = self.worker.take() {
            // A panic there was reported there.
            let _ = worker.join();
        }
    }
}

fn run(mut replay: Replay, path: &Path, inbox: &Receiver<News>) {
    while let Ok(first) = inbox.recv() {
        // Saves that piled up behind a slow disk are one save.
        let (mut gained, mut waiting) = (false, Vec::new());
        for news in std::iter::once(first).chain(inbox.try_iter()) {
            match news {
                News::Save(gain) => {
                    replay.header = gain.header;
                    replay.ticks = gain.ticks;
                    replay.turns.extend(gain.turns);
                    replay.checkpoints.extend(gain.checkpoints);
                    gained = true;
                }
                News::Flush(to) => waiting.push(to),
            }
        }
        if gained {
            write(&replay, path);
        }
        for to in waiting {
            // Nobody waits any more if this fails.
            let _ = to.send(());
        }
    }
}

/// Flushed to the disk, since no frame waits for it: after a power cut the
/// match can still be gone on with.
fn write(replay: &Replay, path: &Path) {
    let bytes = replay.encode();
    let saved = keep_trying(TRY_AGAIN, || {
        gc_platform::fsutil::write_durable(path, &bytes)
    });
    if let Err(e) = saved {
        logln!(
            "grubcraft: could not save the replay {}: {e}",
            path.display()
        );
    }
}

/// Do `write` until it works, [`TRIES`] times at most and `wait` apart.
fn keep_trying(wait: Duration, mut write: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 1..TRIES {
        if write().is_ok() {
            return Ok(());
        }
        std::thread::sleep(wait);
    }
    write()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_that_fails_is_tried_again_but_not_for_ever() {
        let tries = |fail: u32| {
            let mut tried = 0;
            let saved = keep_trying(Duration::ZERO, || {
                tried += 1;
                if tried <= fail {
                    return Err(io::Error::other("held by a scanner"));
                }
                Ok(())
            });
            (saved.is_ok(), tried)
        };
        assert_eq!(tries(0), (true, 1));
        assert_eq!(tries(TRIES - 1), (true, TRIES));
        assert_eq!(tries(u32::MAX), (false, TRIES));
    }
}
