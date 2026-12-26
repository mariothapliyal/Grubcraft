//! Mixes a sound log (`GC_SOUND_LOG`, see `Audio::log`) to a WAV file: what
//! the game would have played.
//!
//! `cargo run --release -p gc_audio --example render_log -- BANK[,UNDER] LOG OUT.wav [FROM TO]`
//! (seconds of the log to keep). UNDER is a bank the first is laid over.

mod wav;

use gc_audio::mixer::Mixer;
use gc_audio::queue::{Command, channel};
use gc_audio::{Bank, Meter};
use std::sync::Arc;
use wav::{RATE, write_wav};

/// Frames mixed at a time: as a sound card asks for them.
const BLOCK: usize = 480;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seconds = |i: usize, or: f64| args.get(i).map_or(or, |v| v.parse().expect("seconds"));
    let banks = args[0].split(',').map(|path| {
        let blob: &'static [u8] = std::fs::read(path).expect("bank").leak();
        Bank::parse(blob).expect("bank")
    });
    let bank = banks.reduce(Bank::over).expect("bank");
    let log = std::fs::read_to_string(&args[1]).expect("log");
    let mut lines = log.lines().filter_map(|line| {
        let (at, word) = line.split_once(' ')?;
        Some((
            at.parse::<f64>().ok()?,
            Command::unpack(word.parse().ok()?)?,
        ))
    });
    let last = log
        .lines()
        .filter_map(|l| l.split(' ').next()?.parse().ok());
    let (from, to) = (seconds(3, 0.0), seconds(4, last.fold(0.0, f64::max) + 2.0));

    let (tx, rx) = channel(4096);
    let mut mixer = Mixer::new(bank, RATE, rx, Arc::new(Meter::default()));
    let mut next = lines.next();
    let mut block = [0.0f32; BLOCK * 2];
    let mut pcm: Vec<f32> = Vec::new();
    for k in 0.. {
        let now = (k * BLOCK) as f64 / f64::from(RATE);
        if now >= to {
            break;
        }
        while let Some((_, command)) = next.filter(|(at, _)| *at <= now) {
            assert!(tx.push(command), "the queue is full");
            next = lines.next();
        }
        mixer.render(&mut block);
        if now >= from {
            pcm.extend_from_slice(&block);
        }
    }

    write_wav(&args[2], &pcm);
}
