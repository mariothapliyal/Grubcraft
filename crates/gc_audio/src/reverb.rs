//! The place a battle is heard in: one shared reverb of eight damped delay
//! lines that feed each other, a few early reflections, and an echo off far
//! hills. It takes a mono send and gives a stereo return. All its memory is
//! sized when it is made.

use crate::mixer::low_pass;

/// The lines' lengths, in seconds: no two share a rhythm, or it rings.
const LINES: [f32; 8] = [
    0.0311, 0.0373, 0.0419, 0.0473, 0.0541, 0.0617, 0.0683, 0.0797,
];
/// The early reflections: when, how loud, and how far to the right.
const EARLY: [(f32, f32, f32); 6] = [
    (0.0113, 0.50, -0.7),
    (0.0179, 0.45, 0.8),
    (0.0267, 0.36, -0.3),
    (0.0353, 0.30, 0.5),
    (0.0487, 0.24, -0.9),
    (0.0631, 0.18, 0.9),
];
/// Seconds to the far hills' echo and back.
const ECHO: f32 = 0.42;
/// How much of one echo comes back in the next.
const ECHO_AGAIN: f32 = 0.38;
/// Seconds until the echoes have fallen by 60 dB.
const ECHO_TAIL: f32 = 3.0;
/// The shortest and the longest time the tail takes to fall by 60 dB.
const DECAY: (f32, f32) = (0.5, 4.5);
/// The highs' cutoff (Hz) in the lines, for the dullest place and the
/// brightest.
const DAMP: (f32, f32) = (1_200.0, 7_500.0);
/// How loud the tail comes back.
const RETURN: f32 = 0.30;
/// A place's sound moves this fraction of the way to the next one's per
/// second.
const MOVE_RATE: f32 = 0.7;

/// How a place sounds. Each value runs from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// How long it rings: open ground 0, a gorge 1.
    pub size: f32,
    /// How much of the highs its walls give back: leaves 0, stone 1.
    pub bright: f32,
    /// How much of every sound it catches.
    pub wet: f32,
    /// How loud the echo off far hills is.
    pub echo: f32,
}

impl Room {
    /// Open ground, where a match begins.
    pub const FIELD: Room = Room {
        size: 0.2,
        bright: 0.35,
        wet: 0.35,
        echo: 0.12,
    };

    /// `by` (0 to 1) of the way from this place to `to`.
    pub fn towards(self, to: Room, by: f32) -> Room {
        let go = |a: f32, b: f32| a + (b - a) * by.clamp(0.0, 1.0);
        Room {
            size: go(self.size, to.size),
            bright: go(self.bright, to.bright),
            wet: go(self.wet, to.wet),
            echo: go(self.echo, to.echo),
        }
    }
}

struct Line {
    buf: Vec<f32>,
    at: usize,
    seconds: f32,
    /// What survives each pass, and the state of the filter in the loop.
    gain: f32,
    low: f32,
}

impl Line {
    fn new(seconds: f32, rate: u32) -> Line {
        Line {
            buf: vec![0.0; ((seconds * rate as f32) as usize).max(1)],
            at: 0,
            seconds,
            gain: 0.0,
            low: 0.0,
        }
    }

    /// The oldest sample, with `x` put in its place.
    fn swap(&mut self, x: f32) -> f32 {
        let y = std::mem::replace(&mut self.buf[self.at], x);
        self.at += 1;
        if self.at == self.buf.len() {
            self.at = 0;
        }
        y
    }
}

pub(crate) struct Reverb {
    rate: u32,
    lines: [Line; 8],
    echo: Line,
    /// The send of the last moments, for the early reflections, and where
    /// each is read from behind the newest. Its length is a power of two.
    early: Vec<f32>,
    early_at: usize,
    taps: [usize; EARLY.len()],
    room: Room,
    target: Room,
    damp: f32,
    /// The state of the filter that keeps the lowest bass out of the tail.
    bass: f32,
    /// Frames of tail still to run after the last thing sent.
    ringing: u32,
    tail: u32,
}

impl Reverb {
    pub(crate) fn new(rate: u32) -> Reverb {
        let frames = |s: f32| (s * rate as f32) as usize;
        let mut reverb = Reverb {
            rate,
            lines: LINES.map(|s| Line::new(s, rate)),
            echo: Line::new(ECHO, rate),
            early: vec![0.0; frames(0.07).next_power_of_two()],
            early_at: 0,
            taps: EARLY.map(|(s, _, _)| frames(s).max(1)),
            room: Room::FIELD,
            target: Room::FIELD,
            damp: 0.0,
            bass: 0.0,
            ringing: 0,
            tail: 0,
        };
        reverb.tune();
        reverb
    }

    /// Glide to the sound of another place.
    pub(crate) fn set_room(&mut self, room: Room) {
        self.target = room;
    }

    /// Be there at once.
    #[cfg(test)]
    pub(crate) fn move_to(&mut self, room: Room) {
        (self.room, self.target) = (room, room);
        self.tune();
    }

    fn tune(&mut self) {
        let decay = DECAY.0 * (DECAY.1 / DECAY.0).powf(self.room.size);
        for line in &mut self.lines {
            line.gain = 10f32.powf(-3.0 * line.seconds / decay);
        }
        let cutoff = DAMP.0 * (DAMP.1 / DAMP.0).powf(self.room.bright);
        self.damp = low_pass(cutoff, self.rate);
        let tail = if self.room.echo > 0.0 {
            (decay * 1.3).max(ECHO_TAIL)
        } else {
            decay * 1.3
        };
        self.tail = (tail * self.rate as f32) as u32;
    }

    pub(crate) fn clear(&mut self) {
        for line in self.lines.iter_mut().chain([&mut self.echo]) {
            line.buf.fill(0.0);
            line.low = 0.0;
        }
        self.early.fill(0.0);
        self.bass = 0.0;
        self.ringing = 0;
    }

    /// Add the reverb of `send` (`sent`: whether anything is in it) to the
    /// interleaved stereo `out`. Costs nothing once the tail has died.
    pub(crate) fn run(&mut self, send: &[f32], sent: bool, out: &mut [f32]) {
        if self.room != self.target {
            let by = send.len() as f32 / self.rate as f32 * MOVE_RATE;
            self.room = self.room.towards(self.target, by);
            self.tune();
        }
        if sent {
            self.ringing = self.tail;
        } else if self.ringing == 0 {
            return;
        }
        let Room { wet, echo, .. } = self.room;
        let low_cut = low_pass(140.0, self.rate);
        let echo_damp = low_pass(1_800.0, self.rate);
        let size = self.early.len();
        let last = size - 1;
        for (frame, &x) in out.chunks_exact_mut(2).zip(send) {
            self.bass += low_cut * (x - self.bass);
            let x = x - self.bass;

            let (mut left, mut right) = (0.0, 0.0);
            self.early[self.early_at] = x;
            for (&tap, &(_, gain, side)) in self.taps.iter().zip(&EARLY) {
                let y = self.early[(self.early_at + size - tap) & last] * gain;
                left += y * (1.0 - side) * 0.5;
                right += y * (1.0 + side) * 0.5;
            }
            self.early_at = (self.early_at + 1) & last;

            // The hills answer, duller each time.
            let e = &mut self.echo;
            let back = e.buf[e.at];
            e.low += echo_damp * (back - e.low);
            let back = e.low;
            e.swap(x + back * ECHO_AGAIN);
            let x = x + back * echo;
            left += back * echo * 0.5;
            right += back * echo * 0.3;

            // Eight lines, each fed by all of them (a Householder mix, which
            // neither adds nor loses anything).
            let mut y = [0.0f32; 8];
            let mut sum = 0.0;
            for (y, line) in y.iter_mut().zip(&mut self.lines) {
                line.low += self.damp * (line.buf[line.at] - line.low);
                *y = line.low * line.gain;
                sum += *y;
            }
            for (k, (y, line)) in y.iter().zip(&mut self.lines).enumerate() {
                let sign = if k & 2 == 0 { 1.0 } else { -1.0 };
                line.swap(x * 0.5 * sign + y - sum * 0.25);
            }
            left += y[0] - y[1] + y[4] - y[5];
            right += y[2] - y[3] + y[6] - y[7];

            frame[0] += left * wet * RETURN * 2.0;
            frame[1] += right * wet * RETURN * 2.0;
        }
        if !sent {
            self.ringing = self.ringing.saturating_sub(send.len() as u32);
            if self.ringing == 0 {
                self.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How loud `room` still is, `from` seconds after a clap.
    fn left_of(room: Room, from: f32) -> f32 {
        const RATE: u32 = 16_000;
        let mut reverb = Reverb::new(RATE);
        reverb.move_to(room);
        let mut send = vec![0.0; RATE as usize * 6];
        send[0] = 1.0;
        let mut out = vec![0.0; send.len() * 2];
        reverb.run(&send, true, &mut out);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() < 2.0));
        let at = (from * RATE as f32) as usize * 2;
        out[at..at + 3200].iter().map(|s| s * s).sum::<f32>().sqrt()
    }

    #[test]
    fn a_gorge_rings_longer_than_a_field_and_both_die() {
        let gorge = Room {
            size: 1.0,
            bright: 0.8,
            wet: 1.0,
            echo: 0.0,
        };
        let field = Room { size: 0.1, ..gorge };
        assert!(left_of(gorge, 1.0) > 10.0 * left_of(field, 1.0));
        assert!(left_of(gorge, 5.0) < 0.02 * left_of(gorge, 0.1));
    }

    #[test]
    fn hills_answer_and_a_dry_place_does_not() {
        let hills = Room {
            size: 0.0,
            bright: 0.5,
            wet: 1.0,
            echo: 1.0,
        };
        let flat = Room { echo: 0.0, ..hills };
        assert!(left_of(hills, ECHO) > 5.0 * left_of(flat, ECHO));
        assert_eq!(left_of(Room { wet: 0.0, ..hills }, 0.0), 0.0);
    }
}
