//! Renders 20 s of a scripted battle that grows from 1 to 40 regiments, and
//! prints how loud steady fights are and what mixing costs.
//!
//! `cargo run --release -p gc_audio --example battle_wav -- assets/audio/sounds.gcsnd OUTDIR`

use gc_audio::mixer::Mixer;
use gc_audio::queue::{Command, Producer, channel};
use gc_audio::scape::{self, Layers, Tally, weight};
use gc_audio::{Bank, Bus, Meter, SoundId};
use std::sync::Arc;
use std::time::Instant;

const RATE: u32 = 48_000;
const TICKS: u32 = 20;

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn play(tx: &Producer, sound: SoundId, gain: f32, pan: f32, dull: f32) {
    later(tx, sound, gain, pan, dull, 0.0);
}

/// [`play`], `delay` seconds from now.
fn later(tx: &Producer, sound: SoundId, gain: f32, pan: f32, dull: f32, delay: f32) {
    if byte(gain) > 0 {
        tx.push(Command::Play {
            sound,
            gain: byte(gain),
            pan: (pan.clamp(-1.0, 1.0) * 127.0) as i8,
            priority: 100,
            dull: byte(dull),
            pitch: 128,
            delay: (delay * 100.0) as u8,
        });
    }
}

fn bed(tx: &Producer, id: SoundId, level: f32, pan: f32, dull: f32) {
    let bed = SoundId::BEDS.iter().position(|&b| b == id).unwrap();
    tx.push(Command::Bed {
        bed: bed as u8,
        level: byte(level),
        pan: (pan.clamp(-1.0, 1.0) * 127.0) as i8,
        dull: byte(dull),
    });
}

/// Regiments engaged `t` seconds in: 1 to 40, doubling steadily.
fn engaged(t: f32) -> usize {
    40f32.powf((t / 17.0).min(1.0)).round() as usize
}

/// Where regiment `k` fights: tiles off, and tiles to the right.
fn place(k: usize) -> (f32, f32) {
    let d = 12.0 + ((k * 37) % 50) as f32;
    let side = if k == 0 { 0.0 } else { d * [0.6, -0.6][k % 2] };
    (d, side)
}

/// The camera at zoom 110: hearing range, and how far the roar carries.
const HEARING: f32 = 138.0;
const REACH: f32 = HEARING * 1.6;

/// What the scripted battle holds `t` seconds in, besides the fighting:
/// feet and riders on the way, charges at 6 and 14 s and routs from 15 s.
fn events(t: f32, n: usize) -> Tally {
    let span = |from: f32, to: f32, v: f32| if t >= from && t < to { v } else { 0.0 };
    let mut tally = Tally {
        routing: span(15.0, 20.0, 0.1 * n as f32),
        ..Tally::default()
    };
    tally.marching[0] = span(0.0, 5.0, 2.0) + span(8.0, 12.0, 4.0);
    tally.marching[1] = span(2.0, 9.0, 2.0);
    tally.trot = span(3.0, 5.0, 1.5);
    tally.gallop = span(5.0, 7.0, 2.0) + span(12.5, 14.5, 3.0);
    for (at, mass) in [(6.0, 2.0), (14.0, 5.0)] {
        if t >= at && t < at + 3.0 {
            tally.crash = tally.crash.max((-(t - at) / 0.7).exp());
            tally.charge = tally.charge.max(if t < at + 1.0 { mass } else { 0.0 });
        }
    }
    tally
}

/// The beds and the music for `n` regiments fighting, plus `extra`.
fn mix(tx: &Producer, n: usize, extra: Tally) {
    let (mut near, mut side, mut far, mut engaged) = (0.0, 0.0, 0.0, 0.0);
    for k in 0..n {
        let (d, s) = place(k);
        let w = 1.0 - d / REACH;
        near += w;
        side += w * s;
        far += w * (1.0 - w);
        engaged += weight(d, REACH);
    }
    let layers = Layers::of(&Tally { engaged, ..extra });
    let pan = side / near / (REACH * 0.5);
    let dull = 0.15 + 0.85 * far / near;
    for (id, level) in layers.beds() {
        bed(tx, id, level, pan, dull);
    }
    bed(tx, SoundId::BedWind, 0.3, 0.0, 0.1);
    tx.push(Command::MusicIntensity(byte(scape::loudness(
        engaged,
        scape::MUSIC_FLOOR_DB,
    ))));
}

/// The one-shots of a tick of the fighting.
fn one_shots(tx: &Producer, tick: u32, n: usize) {
    for k in 0..n {
        let (d, s) = place(k);
        let w = 1.0 - d / HEARING;
        if (tick + k as u32 * 7).is_multiple_of(10) {
            play(
                tx,
                SoundId::Clash,
                0.6 * w * w,
                s / (HEARING * 0.5),
                1.0 - w,
            );
        }
    }
    if tick % 40 == 20 {
        for i in 0..5 {
            later(tx, SoundId::ArrowRelease, 0.3, -0.3, 0.2, 0.07 * i as f32);
        }
        later(tx, SoundId::ArrowPass, 0.6, 0.0, 0.0, 0.6);
    }
    if tick % 40 == 50 % 40 {
        play(tx, SoundId::ArrowImpact, 0.6, 0.3, 0.2);
    }
}

/// A steady fight of `n` regiments.
fn steady(tx: &Producer, tick: u32, n: usize) {
    mix(tx, n, Tally::default());
    one_shots(tx, tick, n);
}

fn mixer(bank: &'static [u8]) -> (Mixer, Producer) {
    let (tx, rx) = channel(512);
    let bank = Bank::parse(bank).expect("bank");
    (Mixer::new(bank, RATE, rx, Arc::new(Meter::default())), tx)
}

fn render(
    bank: &'static [u8],
    music: bool,
    seconds: u32,
    step: impl Fn(&Producer, u32),
) -> Vec<f32> {
    let (mut mixer, tx) = mixer(bank);
    if music {
        tx.push(Command::MusicVolume(byte(0.7)));
    }
    let mut out = Vec::new();
    let mut chunk = vec![0.0f32; (RATE / TICKS) as usize * 2];
    for tick in 0..seconds * TICKS {
        step(&tx, tick);
        mixer.render(&mut chunk);
        out.extend_from_slice(&chunk);
    }
    out
}

fn write_wav(path: &str, samples: &[f32]) {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + samples.len() * 2);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, b).expect("write wav");
}

/// The time to mix a block of 1024 frames with every bed up, music and all
/// voices busy, in microseconds (median).
fn bench(bank: &'static [u8]) -> f32 {
    let (mut mixer, tx) = mixer(bank);
    tx.push(Command::MusicVolume(255));
    tx.push(Command::MusicIntensity(200));
    for id in SoundId::BEDS {
        bed(&tx, id, 0.8, 0.2, 0.3);
    }
    let mut block = vec![0.0f32; 2048];
    let sounds = [
        SoundId::Charge,
        SoundId::Collapse,
        SoundId::Thunder,
        SoundId::Shatter,
    ];
    let mut times = Vec::new();
    for i in 0..600 {
        if i % 30 == 0 {
            for k in 0..32 {
                play(&tx, sounds[k % 4], 0.5, 0.1, 0.5);
            }
        }
        let start = Instant::now();
        mixer.render(&mut block);
        times.push(start.elapsed().as_secs_f32() * 1e6);
        std::hint::black_box(&block);
    }
    times.sort_by(f32::total_cmp);
    times[times.len() / 2]
}

/// RMS of the mix, in dB of full scale, with `n` regiments fighting and
/// nothing else, once it has settled.
fn loud(bank: &'static [u8], music: bool, n: usize) -> f32 {
    let out = render(bank, music, 24, |tx, tick| steady(tx, tick, n));
    let tail = &out[out.len() - 16 * RATE as usize * 2..];
    10.0 * (tail.iter().map(|s| s * s).sum::<f32>() / tail.len() as f32).log10()
}

fn table(bank: &'static [u8]) {
    for n in [1, 4, 10, 20, 40] {
        println!(
            "{n:>2} regiments: effects {:6.1} dB, with music {:6.1} dB",
            loud(bank, false, n),
            loud(bank, true, n)
        );
    }
}

/// How far one regiment's fight right by the camera stands over the wind and
/// the calm music, at the volumes the game starts with (effects 80, music
/// 60), in dB: in all, and in the third of an octave where it is loudest
/// against them.
fn skirmish(bank: &'static [u8]) -> (f32, f32) {
    let volumes = |tx: &Producer, music: f32| {
        tx.push(Command::BusVolume(Bus::Effects, byte(0.8)));
        tx.push(Command::MusicVolume(byte(music)));
    };
    let fight = render(bank, false, 16, |tx, tick| {
        volumes(tx, 0.0);
        steady(tx, tick, 1);
        bed(tx, SoundId::BedWind, 0.0, 0.0, 0.0);
    });
    let rest = render(bank, false, 16, |tx, _| {
        volumes(tx, 0.6);
        bed(tx, SoundId::BedWind, 0.3, 0.0, 0.1);
    });
    let from = 4 * RATE as usize;
    let over = |a: &[f32], b: &[f32]| 20.0 * (rms(a) / rms(b)).log10();
    let best = thirds()
        .map(|hz| over(&band(&fight, hz)[from..], &band(&rest, hz)[from..]))
        .fold(f32::MIN, f32::max);
    (over(&fight[from * 2..], &rest[from * 2..]), best)
}

fn rms(s: &[f32]) -> f32 {
    (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
}

/// The middles of the thirds of an octave from 200 Hz up.
fn thirds() -> impl Iterator<Item = f32> {
    (0..18).map(|k| 200.0 * 2f32.powf(k as f32 / 3.0))
}

/// How far a one-shot stands over the mix of 40 regiments, in dB, in the
/// third of an octave where it is loudest against it: the RMS of its loudest
/// 20 ms against the RMS of the mix.
fn over(bank: &'static [u8], sound: SoundId, gain: f32) -> f32 {
    let at = 12 * TICKS;
    let mix = render(bank, true, 16, |tx, tick| steady(tx, tick, 40));
    let alone = render(bank, false, 16, |tx, tick| {
        if tick == at {
            play(tx, sound, gain, 0.0, 0.0);
        }
    });
    let from = (at * RATE / TICKS) as usize * 2;
    thirds()
        .map(|hz| {
            let (mix, alone) = (band(&mix, hz), band(&alone, hz));
            let loudest = alone[from / 2..from / 2 + RATE as usize]
                .chunks(RATE as usize / 50)
                .map(rms)
                .fold(0.0, f32::max);
            20.0 * (loudest / rms(&mix[from / 2..])).log10()
        })
        .fold(f32::MIN, f32::max)
}

/// The left channel through a band a third of an octave wide at `hz`.
fn band(stereo: &[f32], hz: f32) -> Vec<f32> {
    let w = std::f32::consts::TAU * hz / RATE as f32;
    let alpha = w.sin() / (2.0 * 4.3);
    let (b0, a1, a2) = (alpha, -2.0 * w.cos(), 1.0 - alpha);
    let norm = 1.0 + alpha;
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    stereo
        .iter()
        .step_by(2)
        .map(|&x| {
            let y = (b0 * (x - x2) - a1 * y1 - a2 * y2) / norm;
            (x2, x1, y2, y1) = (x1, x, y1, y);
            y
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, out] = args.as_slice() else {
        panic!("usage: battle_wav BANK OUTDIR");
    };
    let bank: &'static [u8] = Box::leak(std::fs::read(path).expect("read bank").into_boxed_slice());
    for (music, name) in [(false, "sfx"), (true, "full")] {
        let samples = render(bank, music, 20, |tx, tick| {
            let t = tick as f32 / TICKS as f32;
            let n = engaged(t);
            mix(tx, n, events(t, n));
            one_shots(tx, tick, n);
            if tick == 6 * TICKS || tick == 14 * TICKS {
                play(tx, SoundId::Charge, 0.8, 0.0, 0.1);
                play(tx, SoundId::LineCrash, 0.9, 0.0, 0.1);
            }
        });
        write_wav(&format!("{out}/after-{name}.wav"), &samples);
    }
    table(bank);
    let (all, best) = skirmish(bank);
    println!(
        "one regiment: {all:.1} dB over the wind and calm music, {best:.1} dB in its best band"
    );
    for (name, id, gain) in [
        ("click", SoundId::UiSelect, 0.8),
        ("voice", SoundId::EmberSelectA, 0.85),
        ("horn", SoundId::RoutHorn, 0.8),
    ] {
        println!(
            "{name}: {:.1} dB over the 40-regiment mix",
            over(bank, id, gain)
        );
    }
    println!(
        "mixer: {:.0} us per 1024-frame block at {RATE} Hz",
        bench(bank)
    );
}
