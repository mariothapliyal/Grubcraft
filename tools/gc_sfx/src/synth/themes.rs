//! The faction themes: a calm and a battle loop for the Brood, the Shard
//! Choir and the Carrion Concord, and the menus' neutral theme. They are made
//! the way the Clans' loops are (`music_calm` and `music_battle`): additive
//! and plucked-string synthesis laid on a beat grid, with taiko-style drums
//! for the battle layers. A faction's two loops have the same tempo and
//! length, so they play in step and crossfade with battle intensity.

use super::*;

/// A theme's tempo: its beat in seconds and how many beats loop.
#[derive(Clone, Copy)]
pub struct Clock {
    beat: f32,
    beats: f32,
}

impl Clock {
    const fn new(bpm: f32, beats: f32) -> Clock {
        Clock {
            beat: 60.0 / bpm,
            beats,
        }
    }

    /// How long the loop is.
    pub fn seconds(self) -> f32 {
        self.beat * self.beats
    }

    fn buf(self) -> Buf {
        Buf::looping(self.seconds(), MUSIC_RATE)
    }

    /// Seconds at `beat` beats from the start.
    fn at(self, beat: f32) -> f32 {
        beat * self.beat
    }
}

pub const BROOD: Clock = Clock::new(132.0, 32.0);
pub const CHOIR: Clock = Clock::new(72.0, 16.0);
pub const CONCORD: Clock = Clock::new(66.0, 16.0);
pub const MENU: Clock = Clock::new(84.0, 16.0);

/// `semitones` from A4 (440 Hz), in Hz.
fn hz(semitones: f32) -> f32 {
    440.0 * 2f32.powf(semitones / 12.0)
}

// ---------------------------------------------------------------- voices

/// A buzzing drone: two sawtooth-ish voices a hair apart, pulsing at
/// `pulse` Hz, like wings. The Brood's.
fn buzz(b: &mut Buf, c: Clock, beat: f32, beats: f32, freq: f32, amp: f32, pulse: f32) {
    let rate = b.rate;
    let dur = beats * c.beat;
    let (mut p1, mut p2) = (0.0f32, 0.0f32);
    b.at(
        c.at(beat),
        |t, _| {
            p1 += TAU * freq / rate;
            p2 += TAU * freq * 1.006 / rate;
            let wings = 0.65 + 0.35 * (TAU * pulse * t).sin();
            (harmonics(p1, 12, 0.9) + harmonics(p2, 12, 0.9))
                * 0.5
                * wings
                * amp
                * adsr(t, dur * 0.15, dur * 0.25, dur)
        },
        dur,
        0,
    );
}

/// A voice sliding from `from` to `to` Hz over its length, with vibrato and
/// breath: a moan, a keening, a theremin in a cellar.
struct Moan {
    beat: f32,
    beats: f32,
    from: f32,
    to: f32,
    amp: f32,
    harsh: f32,
    seed: u32,
}

fn moan(b: &mut Buf, c: Clock, m: Moan) {
    let rate = b.rate;
    let dur = m.beats * c.beat;
    let mut phase = 0.0f32;
    let mut lp = OnePole::default();
    b.at(
        c.at(m.beat),
        |t, rng| {
            let x = (t / dur).min(1.0);
            let f = m.from + (m.to - m.from) * x * x * (3.0 - 2.0 * x);
            let vib = 1.0 + 0.012 * (TAU * 4.6 * t).sin() * (t * 2.0).min(1.0);
            phase += TAU * f * vib / rate;
            let tone = phase.sin() + m.harsh * harmonics(phase * 2.0, 4, 1.3);
            let breath = lp.low(rng.noise(), f * 4.0, rate) * 0.25;
            m.amp * (tone + breath) * adsr(t, dur * 0.3, dur * 0.4, dur)
        },
        dur,
        m.seed,
    );
}

/// A sung "ah": harmonics weighted by two vocal formants, three voices a
/// hair apart, swelling in and out. The Choir's.
fn choir_note(b: &mut Buf, c: Clock, beat: f32, beats: f32, freq: f32, amp: f32) {
    let rate = b.rate;
    let dur = beats * c.beat;
    let weights: Vec<f32> = (1..=14)
        .map(|k| {
            let f = freq * k as f32;
            let formant = |centre: f32, width: f32| (-((f - centre) / width).powi(2)).exp();
            (formant(800.0, 350.0) + 0.6 * formant(1200.0, 400.0) + 0.04) / (k as f32).powf(0.6)
        })
        .collect();
    let mut phases = [0.0f32; 3];
    b.at(
        c.at(beat),
        |t, _| {
            let mut sum = 0.0;
            for (v, phase) in phases.iter_mut().enumerate() {
                let detune = 1.0 + [0.0, 0.004, -0.005][v];
                let vib = 1.0 + 0.004 * (TAU * (4.8 + v as f32 * 0.3) * t).sin();
                *phase += TAU * freq * detune * vib / rate;
                sum += weights
                    .iter()
                    .enumerate()
                    .map(|(k, w)| (*phase * (k + 1) as f32).sin() * w)
                    .sum::<f32>();
            }
            sum * amp * 0.33 * adsr(t, dur * 0.35, dur * 0.35, dur)
        },
        dur,
        0,
    );
}

/// A struck bell or glass: inharmonic partials with their own decays.
fn bell(b: &mut Buf, at: f32, freq: f32, amp: f32, ring: f32) {
    const PARTIALS: [(f32, f32, f32); 5] = [
        (1.0, 1.0, 1.0),
        (2.0, 0.55, 0.7),
        (2.76, 0.5, 0.55),
        (5.4, 0.28, 0.3),
        (8.93, 0.16, 0.2),
    ];
    b.at(
        at,
        |t, _| {
            PARTIALS
                .iter()
                .map(|&(r, a, d)| {
                    let f = freq * r;
                    if f > 7500.0 {
                        0.0
                    } else {
                        (TAU * f * t).sin() * a * decay(t, ring * d)
                    }
                })
                .sum::<f32>()
                * amp
                * (t / 0.003).min(1.0)
        },
        ring * 4.0,
        0,
    );
}

/// A sustained low pad (as the Clans' `pad`, on this theme's clock).
fn pad(b: &mut Buf, c: Clock, beat: f32, beats: f32, freq: f32, amp: f32) {
    let rate = b.rate;
    let dur = beats * c.beat;
    let mut phase = 0.0f32;
    b.at(
        c.at(beat),
        |t, _| {
            phase += TAU * freq / rate;
            harmonics(phase, 5, 1.4) * amp * adsr(t, dur * 0.4, dur * 0.4, dur)
        },
        dur,
        0,
    );
}

/// A breathy flute note (as the Clans' `flute`, on this theme's clock).
fn flute(b: &mut Buf, c: Clock, beat: f32, beats: f32, freq: f32, amp: f32, seed: u32) {
    let rate = b.rate;
    let dur = beats * c.beat;
    let mut phase = 0.0f32;
    let mut lp = OnePole::default();
    b.at(
        c.at(beat),
        |t, rng| {
            let vib = 1.0 + 0.005 * (TAU * 5.0 * t).sin() * ((t - 0.25) * 3.0).clamp(0.0, 1.0);
            phase += TAU * freq * vib / rate;
            let tone = phase.sin() + 0.18 * (phase * 2.0).sin() + 0.06 * (phase * 3.0).sin();
            let breath = lp.low(rng.noise(), freq * 3.0, rate) * 0.35;
            amp * (tone + breath) * adsr(t, 0.14, 0.35, dur)
        },
        dur,
        seed,
    );
}

/// A whisper: a swell of band-limited noise, like wind through a ribcage.
fn whisper(b: &mut Buf, c: Clock, beat: f32, beats: f32, centre: f32, amp: f32, seed: u32) {
    let rate = b.rate;
    let dur = beats * c.beat;
    let (mut hp, mut lp) = (OnePole::default(), Pole2::default());
    b.at(
        c.at(beat),
        |t, rng| {
            let n = lp.low(hp.high(rng.noise(), centre * 0.6, rate), centre * 1.5, rate);
            n * amp * adsr(t, dur * 0.45, dur * 0.45, dur)
        },
        dur,
        seed,
    );
}

/// A sixteenth-note pattern played on a plucked string: `cell` is steps of
/// semitones from A4 (`None` rests), repeated to fill `beats` beats.
fn arpeggio(
    b: &mut Buf,
    c: Clock,
    cell: &[Option<f32>],
    beats: f32,
    (amp, damping): (f32, f32),
    seed: u32,
) {
    let steps = (beats * 4.0) as usize;
    for step in 0..steps {
        if let Some(semi) = cell[step % cell.len()] {
            pluck(
                b,
                c.at(step as f32 * 0.25),
                hz(semi),
                amp,
                damping,
                seed + step as u32,
            );
        }
    }
}

/// Drums on every beat, hard on the bar, and a fill leading into each
/// `phrase` beats. `base` is the drums' pitch.
fn drums(b: &mut Buf, c: Clock, phrase: f32, base: f32, amp: f32, seed: u32) {
    let beats = c.beats as u32;
    for beat in 0..beats {
        let accent = if beat % 4 == 0 { 1.0 } else { 0.55 };
        drum(b, c.at(beat as f32), accent * amp, base, seed + beat);
    }
    let mut start = phrase - 2.0;
    let mut k = 0;
    while start < c.beats {
        for i in 0..4 {
            drum(
                b,
                c.at(start + 0.5 * i as f32),
                (0.6 + 0.1 * i as f32) * amp,
                base * 1.3,
                seed + 100 + k * 4 + i,
            );
        }
        drum(b, c.at(start + 1.5), 0.9 * amp, base * 1.1, seed + 200 + k);
        start += phrase;
        k += 1;
    }
}

// ----------------------------------------------------------------- Brood
//
// E phrygian dominant, fast and skittering: a buzzing drone, ticks like
// mandibles and a high plucked chitter (calm); the same hurried under a
// drum, a gnawing bass and tritone stabs (battle).

const E2: f32 = -41.0;
const F2: f32 = -40.0;
const BB3: f32 = -16.0;

pub fn brood_calm() -> Buf {
    let c = BROOD;
    let mut b = c.buf();
    for beat in [0.0, 16.0] {
        buzz(&mut b, c, beat, 16.0, hz(E2), 0.5, 6.5);
        buzz(&mut b, c, beat, 16.0, hz(E2 + 7.0), 0.25, 8.0);
    }
    // The chitter: a sparse cell on a high string, E phrygian dominant.
    let cell = [
        Some(-5.0),
        None,
        Some(-4.0),
        None,
        None,
        Some(-1.0),
        None,
        Some(-5.0),
        None,
        None,
        Some(2.0),
        None,
        Some(0.0),
        None,
        Some(-4.0),
        None,
    ];
    arpeggio(&mut b, c, &cell, 32.0, (0.22, 0.985), 700);
    // Ticks, off the beat, and a keening that climbs over eight beats.
    for beat in 0..32 {
        tick(
            &mut b,
            c.at(beat as f32 + 0.5),
            2200.0 + 300.0 * (beat % 3) as f32,
            0.22,
            0.004,
            900 + beat,
        );
    }
    for (i, (beat, from, to)) in [(4.0, -17.0, -13.0), (20.0, -13.0, -10.0)]
        .into_iter()
        .enumerate()
    {
        let m = Moan {
            beat,
            beats: 8.0,
            from: hz(from),
            to: hz(to),
            amp: 0.2,
            harsh: 0.3,
            seed: 950 + i as u32,
        };
        moan(&mut b, c, m);
    }
    b
}

pub fn brood_battle() -> Buf {
    let c = BROOD;
    let mut b = c.buf();
    drums(&mut b, c, 16.0, 78.0, 0.8, 1000);
    // The swarm's drone, angrier than in the calm layer.
    for beat in [0.0, 16.0] {
        buzz(&mut b, c, beat, 16.0, hz(E2), 0.6, 9.0);
        buzz(&mut b, c, beat, 16.0, hz(E2 + 12.0), 0.3, 11.0);
    }
    // Ticks on every sixteenth, strongest on the beat.
    for step in 0..128u32 {
        let amp = if step % 4 == 0 { 0.32 } else { 0.18 };
        tick(
            &mut b,
            c.at(step as f32 * 0.25),
            2000.0 + 400.0 * (step % 5) as f32,
            amp,
            0.003,
            1200 + step,
        );
    }
    // A gnawing bass in eighths, leaning on the semitone.
    let bass = [E2, E2, F2, E2, E2, F2, E2 + 7.0, F2];
    for step in 0..64u32 {
        pluck(
            &mut b,
            c.at(step as f32 * 0.5),
            hz(bass[step as usize % 8]),
            0.55,
            0.99,
            1400 + step,
        );
    }
    // Tritone stabs every four beats, and a riser at the end of each phrase.
    for beat in (0..32).step_by(4) {
        pad(&mut b, c, beat as f32, 2.0, hz(E2 + 12.0), 0.3);
        pad(&mut b, c, beat as f32, 2.0, hz(BB3), 0.22);
    }
    for (i, beat) in [12.0, 28.0].into_iter().enumerate() {
        let m = Moan {
            beat,
            beats: 4.0,
            from: hz(-17.0),
            to: hz(-5.0),
            amp: 0.3,
            harsh: 0.6,
            seed: 1500 + i as u32,
        };
        moan(&mut b, c, m);
    }
    b
}

// ------------------------------------------------------------ Shard Choir
//
// A major, bright and crystalline: sung pads over A, F# minor, D and E with
// struck glass (calm); the same under timpani and a quick glass arpeggio
// (battle).

/// The four chords, each four beats: root, third and fifth in semitones from
/// A4 (A, F# minor, D major, E major).
const CHORDS: [[f32; 3]; 4] = [
    [-12.0, -8.0, -5.0],
    [-15.0, -12.0, -8.0],
    [-19.0, -14.0, -10.0],
    [-17.0, -13.0, -10.0],
];

pub fn choir_calm() -> Buf {
    let c = CHOIR;
    let mut b = c.buf();
    for (i, chord) in CHORDS.iter().enumerate() {
        let beat = i as f32 * 4.0;
        for (k, &semi) in chord.iter().enumerate() {
            // Notes overlap into the next chord, so the harmony flows.
            choir_note(&mut b, c, beat, 5.0, hz(semi), 0.35 - 0.05 * k as f32);
        }
        // A low root under it.
        pad(&mut b, c, beat, 4.5, hz(chord[0] - 12.0), 0.25);
    }
    // Struck glass: the chord's top note on the downbeat, and a rising pair.
    for (i, chord) in CHORDS.iter().enumerate() {
        let beat = i as f32 * 4.0;
        bell(&mut b, c.at(beat), hz(chord[2] + 24.0), 0.16, 0.9);
        bell(&mut b, c.at(beat + 2.5), hz(chord[1] + 24.0), 0.1, 0.7);
    }
    b
}

pub fn choir_battle() -> Buf {
    let c = CHOIR;
    let mut b = c.buf();
    drums(&mut b, c, 8.0, 62.0, 0.85, 1600);
    // The choir sings in short, hard chords, an octave up, over a root.
    for (i, chord) in CHORDS.iter().enumerate() {
        let beat = i as f32 * 4.0;
        for (k, &semi) in chord.iter().enumerate() {
            choir_note(
                &mut b,
                c,
                beat,
                3.0,
                hz(semi + 12.0),
                0.38 - 0.06 * k as f32,
            );
        }
        pad(&mut b, c, beat, 4.0, hz(chord[0] - 12.0), 0.4);
    }
    // A quick glass arpeggio up the chord, in sixteenths.
    for step in 0..64u32 {
        let chord = CHORDS[(step / 16) as usize];
        let semi = chord[(step % 3) as usize] + 12.0 * (1 + (step / 3 % 2)) as f32;
        pluck(
            &mut b,
            c.at(step as f32 * 0.25),
            hz(semi),
            0.28,
            0.99,
            1700 + step,
        );
    }
    for (i, chord) in CHORDS.iter().enumerate() {
        bell(&mut b, c.at(i as f32 * 4.0), hz(chord[2] + 24.0), 0.2, 0.8);
    }
    b
}

// --------------------------------------------------------- Carrion Concord
//
// D minor, slow and hollow: a deep drone, a tolling bell, moans rising from
// the ground and whispers (calm); the same under heavy, slow drums with bones
// beating the off-beats (battle).

const D2: f32 = -43.0;

pub fn concord_calm() -> Buf {
    let c = CONCORD;
    let mut b = c.buf();
    pad(&mut b, c, 0.0, 16.0, hz(D2), 0.5);
    pad(&mut b, c, 0.0, 16.0, hz(D2 + 7.0), 0.3);
    pad(&mut b, c, 0.0, 16.0, hz(D2 + 12.0), 0.12);
    // The bell tolls every four beats, a little different each time.
    for (i, semi) in [-19.0f32, -19.0, -17.0, -19.0].into_iter().enumerate() {
        bell(&mut b, c.at(i as f32 * 4.0), hz(semi), 0.3, 2.2);
    }
    // Moans climbing from the ground and falling back, and whispers.
    for (i, (beat, beats, from, to)) in [
        (0.0, 6.0, -31.0, -26.0),
        (6.0, 4.0, -26.0, -29.0),
        (10.0, 6.0, -29.0, -31.0),
    ]
    .into_iter()
    .enumerate()
    {
        let m = Moan {
            beat,
            beats,
            from: hz(from),
            to: hz(to),
            amp: 0.3,
            harsh: 0.5,
            seed: 1800 + i as u32,
        };
        moan(&mut b, c, m);
    }
    for (i, beat) in [2.0, 9.0].into_iter().enumerate() {
        let centre = 1400.0 + 500.0 * i as f32;
        whisper(&mut b, c, beat, 5.0, centre, 0.5, 1900 + i as u32);
    }
    // A few bones, far off.
    for (i, beat) in [3.5f32, 7.5, 11.0, 14.5].into_iter().enumerate() {
        let freq = 1100.0 + 300.0 * i as f32;
        knock(&mut b, c.at(beat), freq, 0.2, 1950 + i as u32);
    }
    b
}

pub fn concord_battle() -> Buf {
    let c = CONCORD;
    let mut b = c.buf();
    // Slow, heavy drums: the bar's first and third beats, then a roll.
    for beat in (0..16).step_by(2) {
        let accent = if beat % 4 == 0 { 1.0 } else { 0.7 };
        drum(&mut b, c.at(beat as f32), accent, 52.0, 2000 + beat);
    }
    for (i, start) in [6.0f32, 14.0].into_iter().enumerate() {
        for k in 0..4 {
            drum(
                &mut b,
                c.at(start + 0.5 * k as f32),
                0.5 + 0.12 * k as f32,
                70.0,
                2100 + (i * 4 + k) as u32,
            );
        }
    }
    // Bones beating the off-beats.
    for step in 0..32u32 {
        if step % 2 == 1 || step % 8 == 6 {
            let freq = 1000.0 + 250.0 * (step % 5) as f32;
            knock(&mut b, c.at(step as f32 * 0.5), freq, 0.3, 2200 + step);
        }
    }
    // A heavy plucked ostinato in D minor, and a low brass pad.
    let pattern = [
        D2 + 12.0,
        0.0,
        D2 + 12.0,
        D2 + 15.0,
        D2 + 12.0,
        0.0,
        D2 + 7.0,
        D2 + 8.0,
    ];
    for step in 0..32u32 {
        let semi = pattern[step as usize % 8];
        if semi != 0.0 {
            let at = c.at(step as f32 * 0.5);
            pluck(&mut b, at, hz(semi), 0.5, 0.996, 2300 + step);
        }
    }
    pad(&mut b, c, 0.0, 16.0, hz(D2 + 12.0), 0.5);
    pad(&mut b, c, 0.0, 16.0, hz(D2 + 19.0), 0.3);
    for (i, beat) in [0.0f32, 8.0].into_iter().enumerate() {
        bell(&mut b, c.at(beat), hz(-19.0), 0.3, 2.0);
        let m = Moan {
            beat: beat + 4.0,
            beats: 4.0,
            from: hz(-31.0),
            to: hz(-24.0),
            amp: 0.25,
            harsh: 0.8,
            seed: 2400 + i as u32,
        };
        moan(&mut b, c, m);
    }
    b
}

// ------------------------------------------------------------------ Menu
//
// C major pentatonic, warm and unhurried: a soft drone, a slow plucked
// arpeggio and a flute over it. Not any faction's: one layer, no battle.

pub fn menu() -> Buf {
    let c = MENU;
    let mut b = c.buf();
    pad(&mut b, c, 0.0, 16.0, hz(-33.0), 0.5);
    pad(&mut b, c, 0.0, 16.0, hz(-26.0), 0.3);
    pad(&mut b, c, 0.0, 16.0, hz(-21.0), 0.12);
    // C, E, G, A pentatonic arpeggio, eighths, a step higher in the second
    // half of the loop.
    let cell = [-9.0, -5.0, -2.0, -5.0, -9.0, -5.0, 0.0, -5.0];
    for step in 0..32u32 {
        let semi = cell[step as usize % 8] + if step % 16 >= 8 { 2.0 } else { 0.0 };
        let at = c.at(step as f32 * 0.5);
        pluck(&mut b, at, hz(semi), 0.35, 0.996, 2500 + step);
    }
    // The flute: a slow tune over it.
    for (i, (beat, beats, semi)) in [
        (0.0, 3.0, 3.0),
        (4.0, 2.0, 5.0),
        (6.0, 2.0, 7.0),
        (8.0, 3.0, 10.0),
        (12.0, 4.0, 7.0),
    ]
    .into_iter()
    .enumerate()
    {
        flute(&mut b, c, beat, beats, hz(semi), 0.45, 2600 + i as u32);
    }
    b
}
