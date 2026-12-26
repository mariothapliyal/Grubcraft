//! `--gpu-times` times the processor's side of a frame too: the match's
//! ticks, the lists of what to draw, and handing them to the GPU, apart from
//! the time spent waiting for the screen or the GPU.

use std::time::Duration;

/// A part of a frame.
#[derive(Clone, Copy)]
pub(crate) enum Part {
    /// Playing the match's ticks, or waiting for its thread.
    Ticks,
    /// Working out everything there is to draw.
    Scene,
    /// The renderer's own work.
    Render,
    /// Waiting for the screen or the GPU: not work.
    Wait,
}

/// How many of the longest frames are listed.
const LONGEST: usize = 12;

const PARTS: [&str; 4] = ["ticks", "scene", "render", "waiting"];

/// Every frame's times since it was last cleared, in microseconds.
#[derive(Default)]
pub(crate) struct FrameClock {
    frames: Vec<[u32; PARTS.len()]>,
    now: [u32; PARTS.len()],
    /// The bytes of art each of them copied to the GPU.
    art: Vec<u64>,
}

impl FrameClock {
    pub(crate) fn add(&mut self, part: Part, time: Duration) {
        self.now[part as usize] += time.as_micros() as u32;
    }

    /// The frame, which copied `art` bytes of models to the GPU, is over.
    pub(crate) fn next(&mut self, art: u64) {
        self.art.push(art);
        self.frames.push(std::mem::take(&mut self.now));
    }

    pub(crate) fn clear(&mut self) {
        self.frames.clear();
        self.art.clear();
    }

    pub(crate) fn print(&self) {
        let frames = self.frames.len();
        if frames == 0 {
            return;
        }
        println!("processor, ms a frame ({frames} frames): mean, median, 99th, worst");
        let line = |name: &str, of: &dyn Fn(&[u32; PARTS.len()]) -> u32| {
            let mut all: Vec<u32> = self.frames.iter().map(of).collect();
            all.sort_unstable();
            let ms = |us: u32| f64::from(us) / 1000.0;
            let mean = all.iter().map(|&t| u64::from(t)).sum::<u64>() / frames as u64;
            println!(
                "  {name:<8} {:>8.2} {:>8.2} {:>8.2} {:>8.2}",
                ms(mean as u32),
                ms(all[frames / 2]),
                ms(all[(frames - 1) * 99 / 100]),
                ms(all[frames - 1])
            );
        };
        for (k, name) in PARTS.iter().enumerate() {
            line(name, &|f| f[k]);
        }
        line("work", &|f| f[..Part::Wait as usize].iter().sum());
        line("frame", &|f| f.iter().sum());
        // The longest, to see whether they come together, or with art.
        let whole = |n: usize| self.frames[n].iter().sum::<u32>();
        let mut longest: Vec<usize> = (0..frames).collect();
        longest.sort_unstable_by_key(|&n| std::cmp::Reverse(whole(n)));
        longest.truncate(LONGEST);
        longest.sort_unstable();
        println!(
            "longest frames: number, ms, ms of them waiting, MB of art copied in the four up to it"
        );
        for n in longest {
            let art: u64 = self.art[n.saturating_sub(3)..=n].iter().sum();
            println!(
                "  {n:<8} {:>8.2} {:>8.2} {:>8.1}",
                f64::from(whole(n)) / 1000.0,
                f64::from(self.frames[n][Part::Wait as usize]) / 1000.0,
                art as f64 / f64::from(1 << 20)
            );
        }
    }
}
