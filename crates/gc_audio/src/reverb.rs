//! One small shared reverb: four damped combs and two all-passes, in a mono
//! send and a stereo return. All its memory is sized when it is made.

/// The combs' and all-passes' lengths, in seconds. The first and third
/// combs return on the left, the others on the right.
const COMBS: [f32; 4] = [0.0297, 0.0371, 0.0411, 0.0437];
const ALLPASSES: [f32; 2] = [0.0050, 0.0063];
/// Seconds for the tail to fall by 60 dB.
const DECAY: f32 = 0.9;
/// How much of each pass round a comb the highs survive.
const BRIGHT: f32 = 0.45;
/// How loud the tail comes back.
const RETURN: f32 = 0.35;

struct Line {
    buf: Vec<f32>,
    at: usize,
    /// A comb's feedback and the state of the filter in its loop.
    gain: f32,
    low: f32,
}

impl Line {
    fn new(seconds: f32, rate: u32) -> Line {
        Line {
            buf: vec![0.0; ((seconds * rate as f32) as usize).max(1)],
            at: 0,
            gain: 10f32.powf(-3.0 * seconds / DECAY),
            low: 0.0,
        }
    }

    fn step(&mut self) {
        self.at += 1;
        if self.at == self.buf.len() {
            self.at = 0;
        }
    }

    fn comb(&mut self, x: f32) -> f32 {
        let y = self.buf[self.at];
        self.low += BRIGHT * (y - self.low);
        self.buf[self.at] = x + self.low * self.gain;
        self.step();
        y
    }

    fn allpass(&mut self, x: f32) -> f32 {
        let y = self.buf[self.at];
        let v = x + 0.5 * y;
        self.buf[self.at] = v;
        self.step();
        y - 0.5 * v
    }
}

pub(crate) struct Reverb {
    combs: [Line; 4],
    allpasses: [Line; 2],
    /// Frames of tail still to run after the last thing sent.
    ringing: u32,
    tail: u32,
}

impl Reverb {
    pub(crate) fn new(rate: u32) -> Reverb {
        Reverb {
            combs: COMBS.map(|s| Line::new(s, rate)),
            allpasses: ALLPASSES.map(|s| Line::new(s, rate)),
            ringing: 0,
            tail: (DECAY * 1.5 * rate as f32) as u32,
        }
    }

    pub(crate) fn clear(&mut self) {
        for line in self.combs.iter_mut().chain(&mut self.allpasses) {
            line.buf.fill(0.0);
            line.low = 0.0;
        }
        self.ringing = 0;
    }

    /// Add the reverb of `send` (`sent`: whether anything is in it) to the
    /// interleaved stereo `out`. Costs nothing once the tail has died.
    pub(crate) fn run(&mut self, send: &[f32], sent: bool, out: &mut [f32]) {
        if sent {
            self.ringing = self.tail;
        } else if self.ringing == 0 {
            return;
        }
        for (frame, &x) in out.chunks_exact_mut(2).zip(send) {
            let [a, b, c, d] = &mut self.combs;
            let left = a.comb(x) + c.comb(x);
            let right = b.comb(x) + d.comb(x);
            frame[0] += self.allpasses[0].allpass(left) * RETURN;
            frame[1] += self.allpasses[1].allpass(right) * RETURN;
        }
        if !sent {
            self.ringing = self.ringing.saturating_sub(send.len() as u32);
            if self.ringing == 0 {
                self.clear();
            }
        }
    }
}
