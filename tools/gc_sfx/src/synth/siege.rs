//! The Siege's sounds and music (docs/48-siege.md, stage 7): a breach, a
//! gate going down, holdings changing hands, a beacon catching and a relief
//! army's horns; and the siege theme in three acts that grow into one
//! another. All of it is original, made the way the other effects and
//! themes are (`thud`, `crack`, `debris`, `horn`, `drum` and their kin).

use super::themes::{Moan, bell, choir_note, hz, moan, whisper};
use super::*;

// ---------------------------------------------------------------- effects

/// Rubble pouring: a hiss of band-limited noise that flutters like a
/// stream of gravel and thins out over `from` to `to` seconds.
fn pour(buf: &mut Buf, from: f32, to: f32, amp: f32, seed: u32) {
    let rate = buf.rate;
    let (mut hp, mut lp, mut flutter) = (OnePole::default(), Pole2::default(), OnePole::default());
    let span = to - from;
    buf.at(
        from,
        |t, rng| {
            let n = lp.low(hp.high(rng.noise(), 900.0, rate), 4200.0, rate);
            let f = (0.6 + 5.0 * flutter.low(rng.noise(), 14.0, rate)).clamp(0.1, 1.5);
            amp * n * f * (t / 0.05).min(1.0) * decay(t, 0.9) * ((span - t) / 0.5).clamp(0.0, 1.0)
        },
        span,
        seed,
    );
}

/// A blow of iron on iron: inharmonic partials with fast decays over a
/// click of bright noise.
fn clank(buf: &mut Buf, at: f32, freq: f32, amp: f32, seed: u32) {
    const PARTIALS: [(f32, f32, f32); 4] = [
        (1.0, 1.0, 0.22),
        (2.32, 0.7, 0.14),
        (4.07, 0.5, 0.09),
        (5.9, 0.3, 0.06),
    ];
    let rate = buf.rate;
    let mut hp = OnePole::default();
    buf.at(
        at,
        |t, rng| {
            let ring: f32 = PARTIALS
                .iter()
                .map(|&(r, a, d)| (TAU * freq * r * t).dsin() * a * decay(t, d))
                .sum();
            let click = hp.high(rng.noise(), 2000.0, rate) * decay(t, 0.006);
            amp * (ring * 0.6 + click * 0.8)
        },
        0.8,
        seed,
    );
}

/// A chain running out: small links tinkling, quick and dense at first and
/// slowing as it comes to rest, between `from` and `to` seconds.
fn chain(buf: &mut Buf, from: f32, to: f32, amp: f32, links: u32, seed: u32) {
    let mut rng = Rng(seed);
    for i in 0..links {
        let u = i as f32 / links as f32;
        let when = from + (to - from) * u.dpowf(1.4) + 0.004 * rng.noise();
        let freq = 1800.0 + 2400.0 * (rng.noise() * 0.5 + 0.5);
        let a = amp * (1.0 - 0.75 * u) * (0.5 + 0.5 * (rng.noise() * 0.5 + 0.5));
        let tau = 0.006 + 0.008 * (rng.noise() * 0.5 + 0.5);
        tick(buf, when, freq, a, tau, seed + 1 + i);
    }
}

/// A wall stretch felled: the stone gives with a heavy crack and a deep
/// thud, a dark roar of masonry, big blocks landing one after another, and
/// rubble pouring down for the rest of it.
pub fn breach() -> Buf {
    let mut b = Buf::new(1.6, SFX_RATE);
    let rate = b.rate;
    // The blow's end: the stone gives.
    thud(&mut b, 0.0, 1.0, 58.0, 0.2, 700);
    thud(&mut b, 0.09, 0.7, 80.0, 0.12, 701);
    for (i, (at, amp)) in [
        (0.0, 1.0),
        (0.04, 0.8),
        (0.09, 0.9),
        (0.17, 0.6),
        (0.26, 0.45),
    ]
    .into_iter()
    .enumerate()
    {
        crack(&mut b, at, amp, 710 + i as u32);
    }
    for (i, (at, f, amp)) in [(0.02, 150.0, 0.6), (0.12, 105.0, 0.5), (0.3, 190.0, 0.35)]
        .into_iter()
        .enumerate()
    {
        knock(&mut b, at, f, amp, 720 + i as u32);
    }
    // The timber in the wall's core, straining as it goes.
    creak(&mut b, 0.0, 0.55, (110.0, 70.0), 0.5, 19.0, 730);
    // The roar of masonry: a rumble and a rush that darkens as it dies.
    let mut rumble = Pole2::default();
    let mut rush = Pole2::default();
    let mut hp = OnePole::default();
    b.at(
        0.02,
        |t, rng| {
            let n = rng.noise();
            let low = rumble.low(n, 220.0, rate) * 3.0;
            let top = rush.low(
                hp.high(n, 150.0, rate),
                400.0 + 1500.0 * decay(t, 0.5),
                rate,
            );
            (low * 0.7 + top)
                * (t / 0.04).min(1.0)
                * decay(t, 0.45)
                * ((1.5 - t) / 0.5).clamp(0.0, 1.0)
        },
        1.5,
        740,
    );
    // Big blocks landing, each smaller than the last.
    for (i, (at, amp, f, tau)) in [
        (0.30, 0.9, 50.0, 0.18),
        (0.55, 0.7, 44.0, 0.20),
        (0.85, 0.5, 56.0, 0.15),
        (1.15, 0.3, 48.0, 0.12),
    ]
    .into_iter()
    .enumerate()
    {
        thud(&mut b, at, amp, f, tau, 750 + i as u32);
    }
    // Rubble pouring: a stream and the stones in it.
    pour(&mut b, 0.12, 1.55, 0.55, 760);
    debris(&mut b, 0.1, 1.5, 28, 0.5, (160.0, 700.0), 770);
    debris(&mut b, 0.15, 1.58, 140, 0.3, (600.0, 4000.0), 800);
    b
}

/// A gate or gatehouse destroyed: timber splitting and tearing from its
/// hinges, iron clanking, a first low boom, then the leaves hitting the
/// ground with a deeper one, chains running out and dust settling.
pub fn gate_down() -> Buf {
    let mut b = Buf::new(1.8, SFX_RATE);
    // The timber: the bar breaks and the leaves tear away.
    creak(&mut b, 0.0, 0.7, (95.0, 55.0), 0.9, 23.0, 1000);
    creak(&mut b, 0.05, 0.5, (210.0, 140.0), 0.4, 29.0, 1001);
    for (i, (at, f, amp)) in [
        (0.0, 120.0, 0.8),
        (0.06, 170.0, 0.7),
        (0.13, 95.0, 0.9),
        (0.21, 230.0, 0.5),
        (0.30, 140.0, 0.6),
    ]
    .into_iter()
    .enumerate()
    {
        knock(&mut b, at, f, amp, 1010 + i as u32);
    }
    for (i, at) in [0.0, 0.03, 0.08, 0.15, 0.24, 0.33].into_iter().enumerate() {
        crack(&mut b, at, 0.9 - 0.1 * i as f32, 1020 + i as u32);
    }
    // The first boom, and iron clanking as the bands and hinges give.
    thud(&mut b, 0.04, 1.0, 44.0, 0.3, 1030);
    for (i, (at, f, amp)) in [(0.07, 430.0, 0.7), (0.23, 610.0, 0.55), (0.41, 360.0, 0.5)]
        .into_iter()
        .enumerate()
    {
        clank(&mut b, at, f, amp, 1040 + i as u32);
    }
    // The leaves hit the ground: a deeper boom with a knock of oak on top.
    thud(&mut b, 0.62, 1.2, 36.0, 0.42, 1050);
    thud(&mut b, 0.62, 0.6, 72.0, 0.15, 1051);
    knock(&mut b, 0.64, 110.0, 0.5, 1052);
    // Chains running out through the gate's wheels, and the dust settling.
    chain(&mut b, 0.35, 1.5, 0.45, 70, 1100);
    pour(&mut b, 0.7, 1.75, 0.25, 1200);
    debris(&mut b, 0.7, 1.75, 20, 0.3, (200.0, 800.0), 1210);
    b
}

/// A holding changes hands: a bright horn call rising in three notes, short,
/// short and long, doubled an octave up like brass, over a drum.
pub fn holding_taken() -> Buf {
    let mut b = Buf::new(1.2, SFX_RATE);
    for (i, (at, dur, f, amp)) in [
        (0.0, 0.30, 261.6, 0.9),
        (0.28, 0.30, 329.6, 0.95),
        (0.56, 0.62, 392.0, 1.0),
    ]
    .into_iter()
    .enumerate()
    {
        horn(&mut b, at, f, dur, amp, 1300 + i as u32);
        horn(&mut b, at, f * 2.0, dur, amp * 0.35, 1310 + i as u32);
    }
    thud(&mut b, 0.0, 0.5, 70.0, 0.1, 1320);
    thud(&mut b, 0.56, 0.6, 70.0, 0.14, 1321);
    b
}

/// The viewer's side loses a holding: the same call turned over, a falling
/// minor figure in a heavier register, with a low horn under it and slow
/// drums.
pub fn holding_lost() -> Buf {
    let mut b = Buf::new(1.2, SFX_RATE);
    for (i, (at, dur, f, amp)) in [
        (0.0, 0.32, 392.0, 0.95),
        (0.30, 0.32, 311.1, 0.95),
        (0.60, 0.58, 233.1, 1.0),
    ]
    .into_iter()
    .enumerate()
    {
        horn(&mut b, at, f, dur, amp, 1400 + i as u32);
        horn(&mut b, at, f * 0.5, dur, amp * 0.5, 1410 + i as u32);
    }
    thud(&mut b, 0.0, 0.6, 58.0, 0.14, 1420);
    thud(&mut b, 0.6, 0.9, 46.0, 0.25, 1421);
    b
}

/// A beacon lit: fire catching with a whoosh that climbs and falls away, a
/// roar swelling under it with a crackle of pops, and a bell tolling far off.
pub fn beacon_lit() -> Buf {
    let mut b = Buf::new(2.0, SFX_RATE);
    let rate = b.rate;
    // The whoosh: noise whose pass band sweeps up as the flame takes.
    let mut lp = Pole2::default();
    b.at(
        0.0,
        |t, rng| {
            let s = (t / 0.45).min(1.0) * decay((t - 0.45).max(0.0), 0.6);
            let cutoff = 300.0 + 3000.0 * s;
            let swell = (t / 0.3).min(1.0);
            lp.low(rng.noise(), cutoff, rate)
                * swell
                * swell
                * (3.0 - 2.0 * swell)
                * ((1.1 - t) / 0.6).clamp(0.0, 1.0)
                * 1.6
        },
        1.1,
        1500,
    );
    // The roar: a low, fluttering rush that builds and settles.
    let (mut roar, mut flutter) = (Pole2::default(), OnePole::default());
    b.at(
        0.15,
        |t, rng| {
            let f = (0.8 + 6.0 * flutter.low(rng.noise(), 16.0, rate)).clamp(0.2, 1.6);
            let env = (t / 0.6).min(1.0)
                * decay((t - 0.7).max(0.0), 0.7)
                * ((1.8 - t) / 0.4).clamp(0.0, 1.0);
            roar.low(rng.noise(), 650.0, rate) * f * env * 2.2
        },
        1.85,
        1510,
    );
    // Crackle and pops.
    debris(&mut b, 0.25, 1.95, 90, 0.45, (1200.0, 5000.0), 1600);
    for (i, (at, f)) in [(0.5, 700.0), (0.85, 1100.0), (1.3, 900.0)]
        .into_iter()
        .enumerate()
    {
        knock(&mut b, at, f, 0.25, 1700 + i as u32);
    }
    // A bell far off, tolling twice.
    bell(&mut b, 0.55, 247.0, 0.3, 1.1);
    bell(&mut b, 1.3, 247.0, 0.22, 1.0);
    b
}

/// A relief army's war horns, distant: three hills answer each other with
/// calls, each a chorus of horns a hair apart, and all join in one chord at
/// the end. Darkened and echoed, as over valleys, over a far drum.
pub fn relief_horns() -> Buf {
    let secs = 2.95;
    let mut far = Buf::new(secs, SFX_RATE);
    let rate = far.rate;
    let calls = [
        (0.0, 1.1, 146.8),
        (0.8, 1.1, 220.0),
        (1.45, 0.95, 174.6),
        (2.0, 0.95, 146.8),
        (2.0, 0.95, 220.0),
        (2.0, 0.95, 293.7),
    ];
    for (i, (at, dur, f)) in calls.into_iter().enumerate() {
        for (k, (det, amp)) in [(1.0, 1.0), (1.006, 0.8), (0.993, 0.7)]
            .into_iter()
            .enumerate()
        {
            let start = at + 0.04 * k as f32;
            horn(
                &mut far,
                start,
                f * det,
                dur,
                amp * 0.8,
                1800 + (i * 3 + k) as u32,
            );
        }
    }
    for (i, at) in [0.0, 0.8, 1.45, 2.0].into_iter().enumerate() {
        drum(&mut far, at, 0.35, 55.0, 1900 + i as u32);
    }
    // Darken it (over a distance only the low notes carry), then echo it.
    let mut lp = Pole2::default();
    let dark: Vec<f32> = far.s.iter().map(|&x| lp.low(x, 1400.0, rate)).collect();
    let mut b = Buf::new(secs, SFX_RATE);
    let (d1, d2) = ((0.21 * rate) as usize, (0.43 * rate) as usize);
    for i in 0..dark.len() {
        let echo = |d: usize| if i >= d { dark[i - d] } else { 0.0 };
        b.s[i] = dark[i] + 0.45 * echo(d1) + 0.28 * echo(d2);
    }
    b
}

// ------------------------------------------------------------------ music
//
// E minor, one tune in three tempos. The call (a rising E, G, B and a
// falling A, F sharp) is a horn at first far off and low (act 1: the
// approach, sparse and tense under low drums and a drone); then a plucked
// string ostinato, more drums and the call in the open (act 2: the outer
// works); then sung chords, a driving drum and the call at the top of the
// brass (act 3: the last stand). 72, 96 and 120 beats a minute. Each act has
// a calm layer and a battle layer of the same length, which play in step.

pub const ACT1: Clock = Clock::new(72.0, 16.0);
pub const ACT2: Clock = Clock::new(96.0, 24.0);
pub const ACT3: Clock = Clock::new(120.0, 32.0);

/// Semitones from A4: the notes of E minor the themes use.
const E2: f32 = -29.0;
const B2: f32 = -22.0;
const E3: f32 = -17.0;

/// The call: (beat, beats, semitone from A4), E4 G4 B4 A4 F#4, 8 beats.
const CALL: [(f32, f32, f32); 5] = [
    (0.0, 1.0, -5.0),
    (1.0, 1.0, -2.0),
    (2.0, 3.0, 2.0),
    (5.0, 1.0, 0.0),
    (6.0, 2.0, -3.0),
];

/// The call as a horn, from `beat`, `shift` semitones from where it is
/// written.
fn call(b: &mut Buf, c: Clock, beat: f32, shift: f32, amp: f32, seed: u32) {
    for (i, (at, len, semi)) in CALL.into_iter().enumerate() {
        horn(
            b,
            c.at(beat + at),
            hz(semi + shift),
            len * c.beat,
            amp,
            seed + i as u32,
        );
    }
}

/// A heavy drum with a lower, slower body than the faction themes'.
fn boom(b: &mut Buf, c: Clock, beat: f32, amp: f32, base: f32, seed: u32) {
    drum(b, c.at(beat), amp, base, seed);
}

/// The drone under act 1: E and B low and an octave of E over them.
fn drone(b: &mut Buf, c: Clock, amp: f32) {
    pad(b, c, 0.0, c.beats, hz(E2), 0.5 * amp);
    pad(b, c, 0.0, c.beats, hz(B2), 0.32 * amp);
    pad(b, c, 0.0, c.beats, hz(E3), 0.12 * amp);
}

pub fn act1_calm() -> Buf {
    let c = ACT1;
    let mut b = c.buf();
    drone(&mut b, c, 1.0);
    // A heartbeat of low drums, twice in the loop, and the wind between.
    for (i, beat) in [0.0, 8.0].into_iter().enumerate() {
        boom(&mut b, c, beat, 0.6, 46.0, 3000 + i as u32);
        boom(&mut b, c, beat + 0.5, 0.4, 46.0, 3010 + i as u32);
    }
    whisper(&mut b, c, 8.0, 7.0, 700.0, 0.35, 3020);
    // The call from a far horn, low, and a bell once, further off.
    call(&mut b, c, 4.0, -12.0, 0.28, 3030);
    bell(&mut b, c.at(13.0), hz(E3), 0.14, 1.6);
    b
}

pub fn act1_battle() -> Buf {
    let c = ACT1;
    let mut b = c.buf();
    drone(&mut b, c, 1.1);
    // Low drums every second beat, hard on the bar, and a roll at the end.
    for beat in (0..16).step_by(2) {
        let accent = if beat % 4 == 0 { 1.0 } else { 0.65 };
        boom(&mut b, c, beat as f32, accent, 48.0, 3100 + beat as u32);
    }
    for k in 0..4 {
        boom(
            &mut b,
            c,
            14.0 + 0.5 * k as f32,
            0.45 + 0.12 * k as f32,
            62.0,
            3150 + k,
        );
    }
    // The call, closer, and a semitone leaning on the drone.
    call(&mut b, c, 0.0, -12.0, 0.5, 3200);
    for beat in [4.0, 12.0] {
        pad(&mut b, c, beat, 3.0, hz(E3 + 1.0), 0.22);
    }
    // A slow plucked pulse on the root.
    for beat in (0..16).step_by(4) {
        pluck(
            &mut b,
            c.at(beat as f32),
            hz(E2),
            0.45,
            0.996,
            3300 + beat as u32,
        );
        pluck(
            &mut b,
            c.at(beat as f32 + 2.0),
            hz(B2),
            0.3,
            0.996,
            3310 + beat as u32,
        );
    }
    let m = Moan {
        beat: 12.0,
        beats: 4.0,
        from: hz(-24.0),
        to: hz(-12.0),
        amp: 0.28,
        harsh: 0.5,
        seed: 3400,
    };
    moan(&mut b, c, m);
    b
}

/// The ostinato's roots by the act 2 chords, in eight-beat bars: E minor, C
/// and D.
const ACT2_ROOTS: [f32; 3] = [0.0, -4.0, -2.0];

/// A plucked ostinato in eighths over `beats` beats, its cell moved to each
/// bar's root (`roots` are shifts in semitones from E, a bar of `bar` beats
/// each).
fn ostinato(
    b: &mut Buf,
    c: Clock,
    (roots, bar): (&[f32], f32),
    (amp, damping): (f32, f32),
    seed: u32,
) {
    const CELL: [Option<f32>; 8] = [
        Some(E3),
        None,
        Some(E3),
        Some(-14.0),
        Some(E3),
        None,
        Some(-10.0),
        Some(-12.0),
    ];
    let steps = (c.beats * 2.0) as usize;
    for step in 0..steps {
        let Some(semi) = CELL[step % 8] else { continue };
        let beat = step as f32 * 0.5;
        let shift = roots[((beat / bar) as usize).min(roots.len() - 1)];
        pluck(
            b,
            c.at(beat),
            hz(semi + shift),
            amp,
            damping,
            seed + step as u32,
        );
    }
}

pub fn act2_calm() -> Buf {
    let c = ACT2;
    let mut b = c.buf();
    // Strings under it: a root and fifth that move with the bars.
    for (i, shift) in ACT2_ROOTS.into_iter().enumerate() {
        let beat = i as f32 * 8.0;
        pad(&mut b, c, beat, 9.0, hz(E2 + shift), 0.4);
        pad(&mut b, c, beat, 9.0, hz(B2 + shift), 0.25);
    }
    ostinato(&mut b, c, (&ACT2_ROOTS, 8.0), (0.26, 0.994), 4000);
    // Drums on every second beat, hard on the bar.
    for beat in (0..24).step_by(2) {
        let accent = if beat % 8 == 0 { 0.9 } else { 0.5 };
        boom(&mut b, c, beat as f32, accent, 52.0, 4100 + beat as u32);
    }
    // The call, in the open now, twice; a bell on each new bar.
    call(&mut b, c, 0.0, 0.0, 0.32, 4200);
    call(&mut b, c, 12.0, 0.0, 0.32, 4210);
    for (i, shift) in ACT2_ROOTS.into_iter().enumerate() {
        bell(
            &mut b,
            c.at(i as f32 * 8.0),
            hz(E3 + shift + 12.0),
            0.12,
            1.4,
        );
    }
    b
}

pub fn act2_battle() -> Buf {
    let c = ACT2;
    let mut b = c.buf();
    // Drums on every beat, with a fill leading into each twelfth beat.
    drums(&mut b, c, 12.0, 58.0, 0.85, 4300);
    // Brass chords with the bars, an octave up from the strings'.
    for (i, shift) in ACT2_ROOTS.into_iter().enumerate() {
        let beat = i as f32 * 8.0;
        pad(&mut b, c, beat, 8.0, hz(E3 + shift), 0.5);
        pad(&mut b, c, beat, 8.0, hz(-10.0 + shift), 0.3);
    }
    // The ostinato harder, and rim clicks on the off-beats.
    ostinato(&mut b, c, (&ACT2_ROOTS, 8.0), (0.5, 0.992), 4500);
    for beat in 0..24u32 {
        tick(
            &mut b,
            c.at(beat as f32 + 0.5),
            1800.0,
            0.22,
            0.005,
            4700 + beat,
        );
    }
    call(&mut b, c, 0.0, 0.0, 0.55, 4800);
    call(&mut b, c, 12.0, 0.0, 0.55, 4810);
    b
}

/// Act 3's four chords, eight beats each: E minor, C, D and B (the last,
/// leaning back into E), as semitones from A4.
const ACT3_CHORDS: [[f32; 3]; 4] = [
    [-17.0, -14.0, -10.0],
    [-21.0, -17.0, -14.0],
    [-19.0, -15.0, -12.0],
    [-22.0, -18.0, -15.0],
];

pub fn act3_calm() -> Buf {
    let c = ACT3;
    let mut b = c.buf();
    // Sung chords that overlap into the next, over a low root.
    for (i, chord) in ACT3_CHORDS.iter().enumerate() {
        let beat = i as f32 * 8.0;
        for (k, &semi) in chord.iter().enumerate() {
            choir_note(&mut b, c, beat, 9.0, hz(semi), 0.35 - 0.05 * k as f32);
        }
        pad(&mut b, c, beat, 8.5, hz(chord[0] - 12.0), 0.3);
        bell(&mut b, c.at(beat), hz(chord[2] + 12.0), 0.12, 1.2);
    }
    // A drum on every second beat, hard on the bar, and a pulse on the root.
    for beat in (0..32).step_by(2) {
        let accent = if beat % 8 == 0 { 0.9 } else { 0.5 };
        boom(&mut b, c, beat as f32, accent, 56.0, 5000 + beat as u32);
    }
    for beat in 0..32u32 {
        let root = ACT3_CHORDS[(beat / 8) as usize][0];
        pluck(&mut b, c.at(beat as f32), hz(root), 0.3, 0.995, 5100 + beat);
    }
    // The call, over the first three chords.
    for (i, beat) in [0.0, 8.0, 16.0].into_iter().enumerate() {
        call(&mut b, c, beat, 0.0, 0.35, 5200 + 10 * i as u32);
    }
    b
}

pub fn act3_battle() -> Buf {
    let c = ACT3;
    let mut b = c.buf();
    drums(&mut b, c, 8.0, 60.0, 0.9, 5300);
    // The choir in short, hard chords an octave up, over a brass root.
    for (i, chord) in ACT3_CHORDS.iter().enumerate() {
        let beat = i as f32 * 8.0;
        for (k, &semi) in chord.iter().enumerate() {
            choir_note(
                &mut b,
                c,
                beat,
                5.0,
                hz(semi + 12.0),
                0.38 - 0.06 * k as f32,
            );
        }
        pad(&mut b, c, beat, 8.0, hz(chord[0]), 0.45);
        pad(&mut b, c, beat, 8.0, hz(chord[2]), 0.28);
        bell(&mut b, c.at(beat), hz(chord[2] + 12.0), 0.16, 1.0);
    }
    // A driving ostinato in eighths on each chord's root and fifth.
    for step in 0..64u32 {
        let chord = ACT3_CHORDS[(step / 16) as usize];
        let semi = if step % 4 == 3 { chord[2] } else { chord[0] };
        pluck(
            &mut b,
            c.at(step as f32 * 0.5),
            hz(semi),
            0.5,
            0.992,
            5500 + step,
        );
    }
    // The call at the top of the brass, with a second an octave over it.
    for (i, beat) in [0.0, 8.0, 16.0].into_iter().enumerate() {
        call(&mut b, c, beat, 0.0, 0.6, 5700 + 10 * i as u32);
    }
    call(&mut b, c, 0.0, 12.0, 0.3, 5750);
    call(&mut b, c, 16.0, 12.0, 0.3, 5760);
    let m = Moan {
        beat: 28.0,
        beats: 4.0,
        from: hz(-17.0),
        to: hz(-5.0),
        amp: 0.3,
        harsh: 0.6,
        seed: 5900,
    };
    moan(&mut b, c, m);
    b
}
