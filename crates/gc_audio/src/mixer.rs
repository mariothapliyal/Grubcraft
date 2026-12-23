//! The mixer: up to 32 sound-effect voices, the ambient beds and two music
//! layers (of a theme the game chooses), mixed to interleaved stereo `f32`. It runs on the audio thread and never allocates
//! or locks: all its memory is sized in [`Mixer::new`], and the main thread
//! talks to it only through the command queue.

use crate::adpcm::Decoder;
use crate::bank::{Bank, Bus, Clip, SoundId};
use crate::queue::{Command, Consumer, DELAY_STEP};
use crate::reverb::Reverb;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Sound-effect voices playing at once.
pub const MAX_VOICES: usize = 32;
/// No single sound may take more voices than this, so a big melee can't push
/// every other sound out.
const MAX_PER_SOUND: usize = 8;
/// Headroom for effects: many voices can add up.
const EFFECT_LEVEL: f32 = 0.35;
const MUSIC_LEVEL: f32 = 0.5;
/// Interface clicks and voices stand over a battle: more than other effects.
const INTERFACE_LEVEL: f32 = 0.6;
const VOICE_LEVEL: f32 = 0.42;
/// Headroom for the ambient beds, which sit under everything else.
const BED_LEVEL: f32 = 0.45;
/// A bed's level, pan and muffling move this fraction of the way to their
/// targets per second.
const BED_RATE: f32 = 1.5;
/// The low-pass cutoff (Hz) for a fully muffled sound (`dull` 255); `dull`
/// 0 is unfiltered, and the cutoff falls smoothly between.
const MUFFLED_CUTOFF: f32 = 450.0;
const CLEAR_CUTOFF: f32 = 16_000.0;
/// A bed is read at two places half a loop apart: each side takes this much
/// of its own and [`WIDE_OTHER`] of the other, so it is wide, not a point.
const WIDE_OWN: f32 = 0.96;
const WIDE_OTHER: f32 = 0.28;
/// The most frames mixed in one pass.
const BLOCK: usize = 1024;
/// Seconds a voice whose place is taken fades out over, so it doesn't click.
const STEAL_FADE: f32 = 0.005;
/// Sounds that can be waiting for their moment to start (see
/// [`Command::Play`]'s `delay`). One more is dropped.
const MAX_WAITING: usize = 64;
/// Added to what a voice's low-pass takes in, far too faint to hear: a clip
/// that ends in silence would leave the filter in subnormal numbers, which
/// many processors work out a hundred times more slowly.
const FILTER_FLOOR: f32 = 1e-18;
/// The most samples bridged when a loop comes round: the decoder starts from
/// silence each time, and until it has caught up with the sound a straight
/// line from the loop's last sample stands in, or a low loop would click.
const LOOP_BRIDGE: u32 = 16;
/// How much of a fully distant sound goes to the reverb.
const REVERB_SEND: f32 = 0.55;
/// How far (dB) music and beds drop under a charge crash, a collapse, a
/// horn or a voice.
const DUCK_DB: f32 = 4.0;
/// Seconds (time constants) the duck takes to come on and to let go.
const DUCK_ATTACK: f32 = 0.03;
const DUCK_RELEASE: f32 = 0.35;

/// Whether music and beds make way for `sound`.
fn ducks(sound: SoundId) -> bool {
    sound.bus() == Bus::Voices
        || matches!(
            sound,
            SoundId::LineCrash
                | SoundId::Collapse
                | SoundId::RoutHorn
                | SoundId::Shatter
                | SoundId::Rally
        )
}

/// Intensity (0..1) moves this fraction of the way to its target per second.
const INTENSITY_RATE: f32 = 0.6;

/// Counters the main thread can read (for the dev overlay).
#[derive(Default)]
pub struct Meter {
    /// Effect voices playing now.
    pub active: AtomicU32,
    /// Sounds that found no free voice and were dropped.
    pub dropped: AtomicU32,
}

/// Position in a clip, with enough state to decode and resample on the fly.
#[derive(Clone, Copy)]
struct Cursor {
    decoder: Decoder,
    next: u32,
    s0: f32,
    s1: f32,
    phase: f32,
    ending: bool,
    finished: bool,
    /// Samples left of the bridge over a loop's join, where it ends and how
    /// much each is short of the next.
    bridge: u32,
    bridge_to: f32,
    bridge_step: f32,
}

impl Cursor {
    /// At the start of a clip, with nothing decoded yet.
    const NEW: Cursor = Cursor {
        decoder: Decoder::new(),
        next: 0,
        s0: 0.0,
        s1: 0.0,
        phase: 0.0,
        ending: false,
        finished: false,
        bridge: 0,
        bridge_to: 0.0,
        bridge_step: 0.0,
    };

    fn start(clip: &Clip) -> Cursor {
        let mut c = Cursor::NEW;
        c.s0 = c.pull(clip).unwrap_or(0.0);
        c.s1 = c.pull(clip).unwrap_or(0.0);
        c
    }

    /// The next stored sample, wrapping if the clip loops.
    fn pull(&mut self, clip: &Clip) -> Option<f32> {
        if self.bridge > 0 {
            self.bridge -= 1;
            return Some(self.bridge_to - self.bridge_step * self.bridge as f32);
        }
        if self.next >= clip.samples {
            return self.come_round(clip);
        }
        let code = self.code(clip);
        Some(self.decode(code))
    }

    /// The first sample of the next time round, if the clip loops: on the
    /// bridge to where the decoder has caught up.
    #[cold]
    fn come_round(&mut self, clip: &Clip) -> Option<f32> {
        if !clip.looped || clip.samples == 0 {
            return None;
        }
        self.decoder = Decoder::new();
        self.next = 0;
        let mut behind = true;
        while behind && self.bridge < LOOP_BRIDGE.min(clip.samples) {
            let code = self.code(clip);
            self.bridge_to = self.decode(code);
            self.bridge += 1;
            // The largest step, up or down: still catching up.
            behind = code & 7 == 7;
        }
        self.bridge_step = (self.bridge_to - self.s1) / self.bridge as f32;
        self.pull(clip)
    }

    /// The 4-bit code at `next`, which must be in the clip.
    fn code(&mut self, clip: &Clip) -> u8 {
        let byte = clip.data[(self.next / 2) as usize];
        self.next += 1;
        if self.next % 2 == 1 {
            byte & 15
        } else {
            byte >> 4
        }
    }

    fn decode(&mut self, code: u8) -> f32 {
        f32::from(self.decoder.decode(code)) * (1.0 / 32768.0)
    }

    /// The next output sample, `step` source samples further on (linear
    /// interpolation). None once the clip has played out.
    fn sample(&mut self, clip: &Clip, step: f32) -> Option<f32> {
        if self.finished {
            return None;
        }
        let out = self.s0 + (self.s1 - self.s0) * self.phase;
        self.phase += step;
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            self.s0 = self.s1;
            match self.pull(clip) {
                Some(v) => self.s1 = v,
                None if self.ending => {
                    self.finished = true;
                    break;
                }
                None => {
                    self.ending = true;
                    self.s1 = 0.0;
                }
            }
        }
        Some(out)
    }
}

/// A sound effect to start: a [`Command::Play`] without its delay.
#[derive(Clone, Copy)]
struct Start {
    sound: SoundId,
    gain: u8,
    pan: i8,
    priority: u8,
    dull: u8,
    pitch: u8,
}

#[derive(Clone, Copy)]
struct Voice {
    sound: SoundId,
    cursor: Cursor,
    step: f32,
    left: f32,
    right: f32,
    /// Priority then gain: who gets stolen from first.
    score: u32,
    /// Start order, to find the oldest.
    age: u32,
    active: bool,
    /// Whether any of it has been mixed yet.
    heard: bool,
    /// Its volume bus (a [`Bus`] as an index).
    bus: usize,
    /// Low-pass coefficient (1.0 = off) and its state: distance takes the
    /// highs off a sound.
    alpha: f32,
    lp: f32,
    /// Frames of the block being mixed before it starts.
    delay: u32,
    /// How much of it goes to the reverb.
    send: f32,
    /// How fully music and beds make way for it (0 not at all).
    duck: f32,
    /// Frames left of its fade-out, for a voice whose place was taken.
    fade: u32,
}

/// Playback speed for a pitch byte: 128 is as recorded, 0 an octave down,
/// 255 about an octave up.
fn pitch_ratio(pitch: u8) -> f32 {
    ((f32::from(pitch) - 128.0) / 128.0).exp2()
}

/// Left and right gains for a pan of -1 (left) to 1 (right).
fn pan_gains(pan: f32) -> (f32, f32) {
    ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0))
}

/// One-pole low-pass coefficient for a `dull` byte at output rate `rate`.
fn dull_alpha(dull: f32, rate: u32) -> f32 {
    if dull <= 0.0 {
        return 1.0;
    }
    let cutoff = CLEAR_CUTOFF * (MUFFLED_CUTOFF / CLEAR_CUTOFF).powf(dull.min(1.0));
    1.0 - (-TAU * cutoff / rate as f32).exp()
}

/// A looping ambient clip with a level, a place and a muffling that glide
/// towards what the game last asked for.
struct BedLayer {
    clip: Clip<'static>,
    cursor: Cursor,
    step: f32,
    level: f32,
    pan: f32,
    dull: f32,
    target: (f32, f32, f32),
    lp: f32,
    /// The second read head, half a loop on, and its filter.
    far: Cursor,
    far_lp: f32,
}

impl BedLayer {
    fn new(clip: &Clip<'static>, rate: u32) -> BedLayer {
        let mut far = Cursor::start(clip);
        for _ in 0..clip.samples / 2 {
            far.sample(clip, 1.0);
        }
        BedLayer {
            clip: *clip,
            cursor: Cursor::start(clip),
            far,
            far_lp: 0.0,
            step: clip.rate as f32 / rate as f32,
            level: 0.0,
            pan: 0.0,
            dull: 0.0,
            target: (0.0, 0.0, 0.0),
            lp: 0.0,
        }
    }

    fn silent(&self) -> bool {
        self.level < 1e-4 && self.target.0 < 1e-4
    }
}

struct MusicLayer {
    clip: Clip<'static>,
    cursor: Cursor,
    step: f32,
}

/// The music playing: a theme's calm layer and its battle layer (the
/// menus' theme has none).
struct Music {
    calm: MusicLayer,
    battle: Option<MusicLayer>,
}

/// Seconds the old theme takes to fade out (and the new one to fade in).
const THEME_FADE: f32 = 1.2;

pub struct Mixer {
    bank: Bank<'static>,
    rate: u32,
    voices: [Voice; MAX_VOICES],
    beds: [Option<BedLayer>; SoundId::BEDS.len()],
    music: Option<Music>,
    music_volume: f32,
    /// The theme playing (or to play when the music starts), the one to
    /// change to once the old one has faded out, and how loud the fade has it.
    theme: u8,
    theme_next: Option<u8>,
    theme_gain: f32,
    intensity: f32,
    intensity_target: f32,
    master: f32,
    /// The gain of each bus ([`Bus`] as an index), applied to every sound on
    /// it as it is mixed.
    buses: [f32; Bus::ALL.len()],
    age: u32,
    commands: Consumer,
    meter: Arc<Meter>,
    /// Stolen voices fading out: room for every voice stolen at once.
    tails: [Voice; MAX_VOICES],
    /// Sounds yet to start, and the frames until they do. They take a voice
    /// only when their time comes.
    waiting: [Option<(Start, u32)>; MAX_WAITING],
    reverb: Reverb,
    /// What the voices of a block send to the reverb.
    send: [f32; BLOCK],
    /// The gain on music and beds now (1: not ducked).
    duck: f32,
}

impl Mixer {
    /// `rate` is the output device's sample rate.
    pub fn new(bank: Bank<'static>, rate: u32, commands: Consumer, meter: Arc<Meter>) -> Mixer {
        let silent = Voice {
            sound: SoundId::UiSelect,
            cursor: Cursor::NEW,
            step: 0.0,
            left: 0.0,
            right: 0.0,
            score: 0,
            age: 0,
            active: false,
            heard: false,
            bus: 0,
            alpha: 1.0,
            lp: 0.0,
            delay: 0,
            send: 0.0,
            duck: 0.0,
            fade: 0,
        };
        let beds = SoundId::BEDS.map(|id| bank.clip(id).map(|clip| BedLayer::new(clip, rate)));
        Mixer {
            bank,
            rate,
            voices: [silent; MAX_VOICES],
            beds,
            music: None,
            music_volume: 0.0,
            theme: 0,
            theme_next: None,
            theme_gain: 1.0,
            intensity: 0.0,
            intensity_target: 0.0,
            master: 1.0,
            buses: [1.0; Bus::ALL.len()],
            age: 0,
            commands,
            meter,
            tails: [silent; MAX_VOICES],
            waiting: [None; MAX_WAITING],
            reverb: Reverb::new(rate),
            send: [0.0; BLOCK],
            duck: 1.0,
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Play {
                sound,
                gain,
                pan,
                priority,
                dull,
                pitch,
                delay,
            } => {
                let start = Start {
                    sound,
                    gain,
                    pan,
                    priority,
                    dull,
                    pitch,
                };
                if delay == 0 {
                    self.play(start, 0);
                } else if let Some(free) = self.waiting.iter_mut().find(|w| w.is_none()) {
                    let frames = f32::from(delay) * DELAY_STEP * self.rate as f32;
                    *free = Some((start, frames as u32));
                } else {
                    self.meter.dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
            Command::DropWaiting => self.waiting.fill(None),
            Command::Bed {
                bed,
                level,
                pan,
                dull,
            } => {
                if let Some(Some(layer)) = self.beds.get_mut(usize::from(bed)) {
                    layer.target = (
                        f32::from(level) / 255.0,
                        f32::from(pan) / 127.0,
                        f32::from(dull) / 255.0,
                    );
                }
            }
            Command::MusicIntensity(v) => self.intensity_target = f32::from(v) / 255.0,
            Command::MusicVolume(v) => self.set_music_volume(f32::from(v) / 255.0),
            Command::MasterVolume(v) => self.master = f32::from(v) / 255.0,
            Command::BusVolume(bus, v) => self.buses[bus as usize] = f32::from(v) / 255.0,
            Command::MusicTheme(v) => self.set_music_theme(v.min(SoundId::MENU_THEME)),
            Command::StopEffects => {
                for v in self.voices.iter_mut().chain(&mut self.tails) {
                    v.active = false;
                }
                self.waiting.fill(None);
                self.reverb.clear();
                for bed in self.beds.iter_mut().flatten() {
                    bed.target.0 = 0.0;
                    bed.level = 0.0;
                }
            }
        }
    }

    fn set_music_volume(&mut self, volume: f32) {
        self.music_volume = volume;
        if volume <= 0.0 {
            self.music = None;
            // A fade under way is over: the new theme is the one to start
            // with next time.
            if let Some(next) = self.theme_next.take() {
                self.theme = next;
            }
            self.theme_gain = 1.0;
        } else if self.music.is_none() {
            self.music = self.load_music(self.theme);
            self.theme_next = None;
            self.theme_gain = 1.0;
        }
    }

    /// Change theme: at once if nothing plays, else after the old one has
    /// faded out.
    fn set_music_theme(&mut self, theme: u8) {
        if self.music.is_none() {
            self.theme = theme;
            self.theme_next = None;
        } else if theme != self.theme {
            self.theme_next = Some(theme);
        } else {
            // Back to the theme that is playing, perhaps mid-fade: it fades
            // up again from where it is, not from its first bar.
            self.theme_next = None;
        }
    }

    /// Theme `theme`'s layers, from the start. None if the bank lacks them.
    fn load_music(&self, theme: u8) -> Option<Music> {
        let layer = |id: SoundId| {
            self.bank.clip(id).map(|clip| MusicLayer {
                clip: *clip,
                cursor: Cursor::start(clip),
                step: clip.rate as f32 / self.rate as f32,
            })
        };
        let (calm, battle) = SoundId::theme(theme);
        Some(Music {
            calm: layer(calm)?,
            battle: match battle {
                Some(id) => Some(layer(id)?),
                None => None,
            },
        })
    }

    /// Start a sound `delay` frames into the block about to be mixed, in a
    /// free voice or in place of one that matters less.
    fn play(&mut self, start: Start, delay: u32) {
        let Start {
            sound,
            gain,
            pan,
            priority,
            dull,
            pitch,
        } = start;
        if sound.is_music() || sound.is_bed() {
            return;
        }
        let Some(clip) = self.bank.clip(sound).copied() else {
            return;
        };
        let score = u32::from(priority) << 8 | u32::from(gain);
        let same = self
            .voices
            .iter()
            .filter(|v| v.active && v.sound == sound)
            .count();
        let slot = if same >= MAX_PER_SOUND {
            // Replace the oldest of its own kind, unless that one matters more.
            self.voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.active && v.sound == sound)
                .min_by_key(|(_, v)| v.age)
                .filter(|(_, oldest)| score >= oldest.score)
                .map(|(i, _)| i)
        } else if let Some(free) = self.voices.iter().position(|v| !v.active) {
            Some(free)
        } else {
            // All busy: take the quietest, least important voice if this beats it.
            let (i, weakest) = self
                .voices
                .iter()
                .enumerate()
                .min_by_key(|(_, v)| (v.score, v.age))
                .expect("at least one voice");
            (score > weakest.score).then_some(i)
        };
        let Some(i) = slot else {
            self.meter.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        };
        let headroom = match sound.bus() {
            Bus::Effects => EFFECT_LEVEL,
            Bus::Voices => VOICE_LEVEL,
            Bus::Interface => INTERFACE_LEVEL,
        };
        let level = f32::from(gain) / 255.0 * headroom;
        let (left, right) = pan_gains(f32::from(pan) / 127.0);
        self.age = self.age.wrapping_add(1);
        self.fade_out(i);
        let dull = f32::from(dull) / 255.0;
        self.voices[i] = Voice {
            delay,
            send: dull * REVERB_SEND,
            // A faint sound asks for less room than a loud one.
            duck: if ducks(sound) {
                (f32::from(gain) / 128.0).min(1.0)
            } else {
                0.0
            },
            fade: 0,
            sound,
            cursor: Cursor::start(&clip),
            step: clip.rate as f32 / self.rate as f32 * pitch_ratio(pitch),
            left: level * left,
            right: level * right,
            score,
            age: self.age,
            active: true,
            heard: false,
            bus: sound.bus() as usize,
            alpha: dull_alpha(dull, self.rate),
            lp: 0.0,
        };
    }

    /// The voice in slot `i` is about to be taken: if it has been heard, it
    /// carries on as a tail that fades out.
    fn fade_out(&mut self, i: usize) {
        let v = self.voices[i];
        if !v.active || !v.heard {
            return;
        }
        // A free tail, or else the one nearest its end.
        let tail = self
            .tails
            .iter_mut()
            .min_by_key(|t| if t.active { t.fade } else { 0 })
            .expect("at least one tail");
        *tail = v;
        tail.fade = (STEAL_FADE * self.rate as f32) as u32;
    }

    /// Fill `out` (interleaved stereo) with the next stretch of sound.
    pub fn render(&mut self, out: &mut [f32]) {
        while let Some(command) = self.commands.pop() {
            self.handle(command);
        }
        out.fill(0.0);
        let frames = out.len() / 2;
        let buses = self.buses;
        let mut duck = 0.0f32;
        for block in out.chunks_mut(BLOCK * 2) {
            duck = duck.max(self.effects(block));
        }

        let seconds = frames as f32 / self.rate as f32;
        let glide = (seconds * BED_RATE).min(1.0);
        // Music and beds make way for what must be heard: quickly, and come
        // back slowly.
        let target = 1.0 - (1.0 - 10f32.powf(-DUCK_DB / 20.0)) * duck.min(1.0);
        let tau = if target < self.duck {
            DUCK_ATTACK
        } else {
            DUCK_RELEASE
        };
        let was = self.duck;
        self.duck += (target - self.duck) * (1.0 - (-seconds / tau).exp());
        let duck_slope = (self.duck - was) / frames as f32;
        for bed in self.beds.iter_mut().flatten() {
            if bed.silent() {
                // Out of earshot: the next fade-in starts where it is told,
                // not from wherever it faded out.
                bed.level = 0.0;
                (bed.pan, bed.dull) = (bed.target.1, bed.target.2);
                (bed.lp, bed.far_lp) = (0.0, 0.0);
                continue;
            }
            let (level, pan, dull) = bed.target;
            let from = bed.level;
            bed.level += (level - bed.level) * glide;
            bed.pan += (pan - bed.pan) * glide;
            bed.dull += (dull - bed.dull) * glide;
            let alpha = dull_alpha(bed.dull, self.rate);
            let pan = bed.pan;
            let (left, right) = pan_gains(pan);
            // The level ramps across the block, so a change never clicks.
            let slope = (bed.level - from) / frames as f32;
            for (i, frame) in out.chunks_exact_mut(2).enumerate() {
                // Looping clips never end.
                let s = bed.cursor.sample(&bed.clip, bed.step).unwrap_or(0.0);
                bed.lp += alpha * (s - bed.lp);
                let s = bed.far.sample(&bed.clip, bed.step).unwrap_or(0.0);
                bed.far_lp += alpha * (s - bed.far_lp);
                let gain = (from + slope * i as f32)
                    * (was + duck_slope * i as f32)
                    * BED_LEVEL
                    * buses[Bus::Effects as usize];
                frame[0] += (WIDE_OWN * bed.lp + WIDE_OTHER * bed.far_lp) * gain * left;
                frame[1] += (WIDE_OWN * bed.far_lp + WIDE_OTHER * bed.lp) * gain * right;
            }
        }

        // A theme change fades the old music out, swaps it, and fades up.
        if let Some(next) = self.theme_next {
            self.theme_gain -= seconds / THEME_FADE;
            if self.theme_gain <= 0.0 {
                self.theme_gain = 0.0;
                self.theme = next;
                self.theme_next = None;
                self.music = self.load_music(next).or(self.music.take());
            }
        } else if self.theme_gain < 1.0 {
            self.theme_gain = (self.theme_gain + seconds / THEME_FADE).min(1.0);
        }
        if let Some(music) = &mut self.music {
            let blend = (seconds * INTENSITY_RATE).min(1.0);
            self.intensity += (self.intensity_target - self.intensity) * blend;
            // All the way there, or a long calm would leave a subnormal gain.
            if (self.intensity_target - self.intensity).abs() < 1e-4 {
                self.intensity = self.intensity_target;
            }
            let level = self.music_volume * MUSIC_LEVEL * self.theme_gain;
            // The calm layer thins out as the battle layer comes in.
            let (calm, battle) = if music.battle.is_some() {
                (level * (1.0 - 0.6 * self.intensity), level * self.intensity)
            } else {
                (level, 0.0)
            };
            for (layer, gain) in std::iter::once((&mut music.calm, calm))
                .chain(music.battle.as_mut().map(|l| (l, battle)))
            {
                for (i, frame) in out.chunks_exact_mut(2).enumerate() {
                    // Looping clips never end.
                    let s = layer.cursor.sample(&layer.clip, layer.step).unwrap_or(0.0)
                        * gain
                        * (was + duck_slope * i as f32);
                    frame[0] += s;
                    frame[1] += s;
                }
            }
        }

        for s in out.iter_mut() {
            *s = soft_clip(*s * self.master);
        }
        let active = self.voices.iter().filter(|v| v.active).count();
        self.meter.active.store(active as u32, Ordering::Relaxed);
    }

    /// Start the waiting sounds whose time comes within the next `frames`.
    fn start_due(&mut self, frames: u32) {
        for k in 0..MAX_WAITING {
            let Some((start, left)) = &mut self.waiting[k] else {
                continue;
            };
            if *left >= frames {
                *left -= frames;
                continue;
            }
            let (start, left) = (*start, *left);
            self.waiting[k] = None;
            self.play(start, left);
        }
    }

    /// Add the sound effects and their reverb to a block of at most [`BLOCK`]
    /// frames. Returns how much room they ask music and beds to make.
    fn effects(&mut self, out: &mut [f32]) -> f32 {
        let frames = out.len() / 2;
        self.start_due(frames as u32);
        let send = &mut self.send[..frames];
        send.fill(0.0);
        let mut sent = false;

        let buses = self.buses;
        let fade_frames = (STEAL_FADE * self.rate as f32).max(1.0);
        let mut duck = 0.0f32;
        for (i, v) in self.voices.iter_mut().chain(&mut self.tails).enumerate() {
            if !v.active {
                continue;
            }
            let (left, right) = (v.left * buses[v.bus], v.right * buses[v.bus]);
            let Some(clip) = self.bank.clip(v.sound) else {
                v.active = false;
                continue;
            };
            let wait = std::mem::take(&mut v.delay) as usize;
            v.heard = true;
            let tail = i >= MAX_VOICES;
            if !tail {
                duck = duck.max(v.duck * buses[v.bus]);
            }
            let wet = v.send * 0.5;
            sent |= wet > 0.0 && left + right > 0.0;
            for (frame, send) in out.chunks_exact_mut(2).zip(send.iter_mut()).skip(wait) {
                let Some(mut s) = v.cursor.sample(clip, v.step) else {
                    v.active = false;
                    break;
                };
                if v.alpha < 1.0 {
                    v.lp += v.alpha * (s + FILTER_FLOOR - v.lp);
                    s = v.lp;
                }
                if tail {
                    if v.fade == 0 {
                        v.active = false;
                        break;
                    }
                    s *= v.fade as f32 / fade_frames;
                    v.fade -= 1;
                }
                frame[0] += s * left;
                frame[1] += s * right;
                *send += s * (left + right) * wet;
            }
        }
        self.reverb.run(send, sent, out);
        duck
    }
}

/// Linear for quiet sounds, rounding off smoothly to ±1 instead of clipping.
fn soft_clip(x: f32) -> f32 {
    let x = x.clamp(-1.5, 1.5);
    x - x * x * x * (4.0 / 27.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bank::{ClipSource, write_bank};
    use crate::queue::{Producer, channel};

    const RATE: u32 = 8000;

    fn tone(n: usize, amp: f32, freq: f32) -> Vec<i16> {
        (0..n)
            .map(|i| ((i as f32 * freq).sin() * amp * 20000.0) as i16)
            .collect()
    }

    fn rig(clip_len: usize) -> (Mixer, Producer, Arc<Meter>) {
        let pcm = tone(clip_len, 1.0, 0.2);
        let calm = tone(4000, 1.0, 0.05);
        let battle = tone(4000, 1.0, 0.4);
        let mut sources: Vec<ClipSource> = [
            SoundId::ArrowRelease,
            SoundId::ArrowImpact,
            SoundId::Clash,
            SoundId::Charge,
        ]
        .into_iter()
        .map(|id| ClipSource {
            id,
            rate: RATE,
            looped: false,
            pcm: &pcm,
        })
        .collect();
        sources.push(ClipSource {
            id: SoundId::MusicCalm,
            rate: RATE,
            looped: true,
            pcm: &calm,
        });
        sources.push(ClipSource {
            id: SoundId::MusicBattle,
            rate: RATE,
            looped: true,
            pcm: &battle,
        });
        let blob: &'static [u8] = Box::leak(write_bank(&sources).into_boxed_slice());
        let (tx, rx) = channel(256);
        let meter = Arc::new(Meter::default());
        let mixer = Mixer::new(Bank::parse(blob).unwrap(), RATE, rx, meter.clone());
        (mixer, tx, meter)
    }

    fn play(sound: SoundId, gain: u8, pan: i8, priority: u8) -> Command {
        Command::Play {
            sound,
            gain,
            pan,
            priority,
            dull: 0,
            pitch: 128,
            delay: 0,
        }
    }

    fn muffled(sound: SoundId, dull: u8) -> Command {
        Command::Play {
            sound,
            gain: 255,
            pan: 0,
            priority: 100,
            dull,
            pitch: 128,
            delay: 0,
        }
    }

    /// A rig whose bank also holds a looping bed of a fast tone (so a
    /// muffled bed is easy to tell from a clear one).
    fn bed_rig() -> (Mixer, Producer) {
        let pcm = tone(2000, 1.0, 1.5);
        let sources: Vec<ClipSource> = SoundId::BEDS
            .into_iter()
            .map(|id| ClipSource {
                id,
                rate: RATE,
                looped: true,
                pcm: &pcm,
            })
            .collect();
        let blob: &'static [u8] = Box::leak(write_bank(&sources).into_boxed_slice());
        let (tx, rx) = channel(64);
        let mixer = Mixer::new(
            Bank::parse(blob).unwrap(),
            RATE,
            rx,
            Arc::new(Meter::default()),
        );
        (mixer, tx)
    }

    fn bed(bed: u8, level: u8, pan: i8, dull: u8) -> Command {
        Command::Bed {
            bed,
            level,
            pan,
            dull,
        }
    }

    fn render(mixer: &mut Mixer, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * 2];
        mixer.render(&mut out);
        out
    }

    fn peak(buf: &[f32]) -> f32 {
        buf.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    #[test]
    fn silent_until_something_plays() {
        let (mut mixer, _tx, meter) = rig(1000);
        assert_eq!(peak(&render(&mut mixer, 512)), 0.0);
        assert_eq!(meter.active.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_sound_plays_then_ends() {
        let (mut mixer, tx, meter) = rig(1000);
        tx.push(play(SoundId::Clash, 255, 0, 100));
        assert!(peak(&render(&mut mixer, 500)) > 0.05);
        assert_eq!(meter.active.load(Ordering::Relaxed), 1);
        render(&mut mixer, 700);
        assert_eq!(meter.active.load(Ordering::Relaxed), 0);
        assert_eq!(peak(&render(&mut mixer, 100)), 0.0);
    }

    #[test]
    fn resamples_to_the_device_rate() {
        // A 1000-sample clip at 8 kHz lasts 2000 frames on a 16 kHz device.
        let (mut mixer, tx, meter) = rig(1000);
        mixer.rate = 16000;
        tx.push(play(SoundId::Clash, 255, 0, 100));
        render(&mut mixer, 1900);
        assert_eq!(meter.active.load(Ordering::Relaxed), 1);
        render(&mut mixer, 200);
        assert_eq!(meter.active.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn pan_favours_one_side() {
        let (mut mixer, tx, _) = rig(1000);
        tx.push(play(SoundId::Clash, 255, 127, 100));
        let out = render(&mut mixer, 500);
        let left = peak(&out.iter().step_by(2).copied().collect::<Vec<_>>());
        let right = peak(&out.iter().skip(1).step_by(2).copied().collect::<Vec<_>>());
        assert_eq!(left, 0.0);
        assert!(right > 0.05);
    }

    #[test]
    fn gain_scales_volume() {
        let (mut loud, tx, _) = rig(1000);
        tx.push(play(SoundId::Clash, 255, 0, 100));
        let (mut quiet, tx2, _) = rig(1000);
        tx2.push(play(SoundId::Clash, 64, 0, 100));
        assert!(peak(&render(&mut loud, 500)) > 3.0 * peak(&render(&mut quiet, 500)));
    }

    #[test]
    fn one_sound_cannot_take_every_voice() {
        let (mut mixer, tx, meter) = rig(4000);
        for _ in 0..20 {
            tx.push(play(SoundId::Clash, 200, 0, 100));
        }
        render(&mut mixer, 64);
        assert_eq!(meter.active.load(Ordering::Relaxed), MAX_PER_SOUND as u32);
    }

    #[test]
    fn full_mixer_drops_quiet_sounds_and_keeps_loud_ones() {
        let (mut mixer, tx, meter) = rig(4000);
        let kinds = [
            SoundId::ArrowRelease,
            SoundId::ArrowImpact,
            SoundId::Clash,
            SoundId::Charge,
        ];
        for i in 0..MAX_VOICES {
            tx.push(play(kinds[i % 4], 100, 0, 50));
        }
        render(&mut mixer, 64);
        assert_eq!(meter.active.load(Ordering::Relaxed), MAX_VOICES as u32);
        // A weaker sound finds no room.
        tx.push(play(SoundId::Clash, 10, 0, 10));
        render(&mut mixer, 64);
        assert_eq!(meter.dropped.load(Ordering::Relaxed), 1);
        // A more important one pushes a weak voice out.
        tx.push(play(SoundId::Clash, 255, 0, 250));
        render(&mut mixer, 64);
        assert_eq!(meter.dropped.load(Ordering::Relaxed), 1);
        assert_eq!(meter.active.load(Ordering::Relaxed), MAX_VOICES as u32);
    }

    #[test]
    fn stop_effects_silences_them() {
        let (mut mixer, tx, meter) = rig(4000);
        tx.push(play(SoundId::Clash, 255, 0, 100));
        render(&mut mixer, 64);
        tx.push(Command::StopEffects);
        assert_eq!(peak(&render(&mut mixer, 64)), 0.0);
        assert_eq!(meter.active.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn music_loops_and_follows_intensity() {
        let (mut mixer, tx, _) = rig(100);
        // Off by default.
        assert_eq!(peak(&render(&mut mixer, 256)), 0.0);
        tx.push(Command::MusicVolume(255));
        let calm = peak(&render(&mut mixer, 6000)); // longer than the 4000-sample loop
        assert!(calm > 0.05, "calm music should play and keep looping");
        tx.push(Command::MusicIntensity(255));
        render(&mut mixer, 16000); // let the crossfade settle
        let tail = render(&mut mixer, 2000);
        assert!(peak(&tail) > 0.05);
        assert!(mixer.intensity > 0.95);
        tx.push(Command::MusicVolume(0));
        assert_eq!(peak(&render(&mut mixer, 256)), 0.0);
    }

    #[test]
    fn a_theme_change_fades_the_old_music_out_and_the_new_one_in() {
        // The Brood's calm layer is a high tone, the menus' a low one with
        // no battle layer.
        let brood = tone(4000, 1.0, 0.4);
        let menu = tone(4000, 1.0, 0.05);
        let calm = tone(4000, 1.0, 0.2);
        let sources = [
            (SoundId::MusicCalm, &calm),
            (SoundId::MusicBattle, &calm),
            (SoundId::MusicBroodCalm, &brood),
            (SoundId::MusicBroodBattle, &brood),
            (SoundId::MusicMenu, &menu),
        ]
        .map(|(id, pcm)| ClipSource {
            id,
            rate: RATE,
            looped: true,
            pcm,
        });
        let blob: &'static [u8] = Box::leak(write_bank(&sources).into_boxed_slice());
        let (tx, rx) = channel(64);
        let mut mixer = Mixer::new(
            Bank::parse(blob).unwrap(),
            RATE,
            rx,
            Arc::new(Meter::default()),
        );
        tx.push(Command::MusicVolume(255));
        assert!(peak(&render(&mut mixer, 2000)) > 0.05);
        tx.push(Command::MusicTheme(1));
        // The old music is still sounding as the fade starts; once it is
        // done the new theme plays at full strength.
        assert!(peak(&render(&mut mixer, 64)) > 0.05);
        assert_eq!(mixer.theme, 0);
        (0..100).for_each(|_| _ = render(&mut mixer, 256));
        assert_eq!(mixer.theme, 1);
        assert!(mixer.theme_next.is_none() && mixer.theme_gain > 0.99);
        assert!(peak(&render(&mut mixer, 2000)) > 0.05);
        // The menu theme has one layer, and battle intensity doesn't add one.
        tx.push(Command::MusicTheme(SoundId::MENU_THEME));
        tx.push(Command::MusicIntensity(255));
        (0..100).for_each(|_| _ = render(&mut mixer, 256));
        assert_eq!(mixer.theme, SoundId::MENU_THEME);
        assert!(mixer.music.as_ref().unwrap().battle.is_none());
        assert!(peak(&render(&mut mixer, 2000)) > 0.05);
        // With the music off, a theme is only remembered, for the next start.
        tx.push(Command::MusicVolume(0));
        tx.push(Command::MusicTheme(2));
        render(&mut mixer, 64);
        assert_eq!(mixer.theme, 2);
        tx.push(Command::MusicVolume(255));
        render(&mut mixer, 64);
        assert!(mixer.music.is_none(), "no clips of theme 2 in this bank");
    }

    fn two_theme_mixer() -> (Producer, Mixer) {
        let brood = tone(4000, 1.0, 0.4);
        let calm = tone(4000, 1.0, 0.2);
        let sources = [
            (SoundId::MusicCalm, &calm),
            (SoundId::MusicBattle, &calm),
            (SoundId::MusicBroodCalm, &brood),
            (SoundId::MusicBroodBattle, &brood),
        ]
        .map(|(id, pcm)| ClipSource {
            id,
            rate: RATE,
            looped: true,
            pcm,
        });
        let blob: &'static [u8] = Box::leak(write_bank(&sources).into_boxed_slice());
        let (tx, rx) = channel(64);
        let mixer = Mixer::new(
            Bank::parse(blob).unwrap(),
            RATE,
            rx,
            Arc::new(Meter::default()),
        );
        (tx, mixer)
    }

    #[test]
    fn turning_the_music_off_mid_fade_settles_on_the_new_theme() {
        let (tx, mut mixer) = two_theme_mixer();
        tx.push(Command::MusicVolume(255));
        render(&mut mixer, 2000);
        tx.push(Command::MusicTheme(1));
        render(&mut mixer, 64);
        assert!(mixer.theme_next.is_some());
        tx.push(Command::MusicVolume(0));
        render(&mut mixer, 64);
        assert!(mixer.theme_next.is_none() && mixer.music.is_none());
        assert_eq!(mixer.theme, 1);
        // Nothing is loaded behind the silence.
        (0..100).for_each(|_| _ = render(&mut mixer, 256));
        assert!(mixer.music.is_none());
    }

    #[test]
    fn going_back_to_the_playing_theme_mid_fade_does_not_restart_it() {
        let (tx, mut mixer) = two_theme_mixer();
        tx.push(Command::MusicVolume(255));
        render(&mut mixer, 2000);
        tx.push(Command::MusicTheme(1));
        render(&mut mixer, 64);
        let gain = mixer.theme_gain;
        assert!(gain < 1.0);
        tx.push(Command::MusicTheme(0));
        render(&mut mixer, 64);
        assert!(mixer.theme_next.is_none());
        assert_eq!(mixer.theme, 0);
        // It fades back up: the cursor was never reloaded.
        assert!(mixer.theme_gain > gain);
        let next = mixer.music.as_ref().unwrap().calm.cursor.next;
        assert!(next > 100, "not restarted");
    }

    #[test]
    fn distance_muffles_a_sound() {
        // A 2.5 kHz tone: well above the muffled cutoff.
        let pcm = tone(2000, 1.0, 2.0);
        let blob: &'static [u8] = Box::leak(
            write_bank(&[ClipSource {
                id: SoundId::Clash,
                rate: RATE,
                looped: false,
                pcm: &pcm,
            }])
            .into_boxed_slice(),
        );
        let heard = |dull| {
            let (tx, rx) = channel(16);
            let mut mixer = Mixer::new(
                Bank::parse(blob).unwrap(),
                RATE,
                rx,
                Arc::new(Meter::default()),
            );
            tx.push(muffled(SoundId::Clash, dull));
            peak(&render(&mut mixer, 500))
        };
        let (clear, far) = (heard(0), heard(255));
        assert!(clear > 0.05);
        assert!(far < clear * 0.5, "far {far} against clear {clear}");
    }

    #[test]
    fn a_muffled_clip_with_a_silent_end_leaves_no_subnormals() {
        let mut pcm = tone(500, 1.0, 0.2);
        pcm.resize(8000, 0);
        let blob: &'static [u8] = Box::leak(
            write_bank(&[ClipSource {
                id: SoundId::Clash,
                rate: RATE,
                looped: false,
                pcm: &pcm,
            }])
            .into_boxed_slice(),
        );
        let (tx, rx) = channel(16);
        let mut mixer = Mixer::new(
            Bank::parse(blob).unwrap(),
            RATE,
            rx,
            Arc::new(Meter::default()),
        );
        tx.push(muffled(SoundId::Clash, 255));
        for _ in 0..790 {
            render(&mut mixer, 10);
            assert!(!mixer.voices[0].lp.is_subnormal());
        }
        assert!(mixer.voices[0].active, "still in its silent end");
    }

    #[test]
    fn pitch_changes_how_long_a_sound_lasts() {
        assert_eq!(pitch_ratio(128), 1.0);
        assert!((pitch_ratio(0) - 0.5).abs() < 1e-6);
        let ended_after = |pitch: u8| {
            let (mut mixer, tx, meter) = rig(1000);
            tx.push(Command::Play {
                sound: SoundId::Clash,
                gain: 255,
                pan: 0,
                priority: 100,
                dull: 0,
                pitch,
                delay: 0,
            });
            let mut frames = 0;
            while frames == 0 || meter.active.load(Ordering::Relaxed) > 0 {
                render(&mut mixer, 50);
                frames += 50;
            }
            frames
        };
        assert!(ended_after(0) > 2 * ended_after(128) - 150);
        assert!(ended_after(255) < ended_after(128) / 2 + 100);
    }

    #[test]
    fn dull_alpha_runs_from_clear_to_muffled() {
        assert_eq!(dull_alpha(0.0, 48_000), 1.0);
        let (mid, far) = (dull_alpha(0.5, 48_000), dull_alpha(1.0, 48_000));
        assert!(1.0 > mid && mid > far && far > 0.0);
    }

    #[test]
    fn a_bed_is_silent_until_told_then_glides_in_and_out() {
        let (mut mixer, tx) = bed_rig();
        assert_eq!(peak(&render(&mut mixer, 512)), 0.0);
        tx.push(bed(1, 255, 0, 0));
        let first = peak(&render(&mut mixer, 64));
        for _ in 0..40 {
            render(&mut mixer, 512);
        }
        let settled = peak(&render(&mut mixer, 512));
        assert!(first < settled * 0.5, "it should fade in, not jump");
        assert!(settled > 0.1);
        tx.push(bed(1, 0, 0, 0));
        for _ in 0..80 {
            render(&mut mixer, 512);
        }
        assert!(peak(&render(&mut mixer, 512)) < 0.01);
    }

    #[test]
    fn a_bed_pans_and_dulls() {
        let (mut mixer, tx) = bed_rig();
        tx.push(bed(3, 255, 127, 255));
        for _ in 0..60 {
            render(&mut mixer, 512);
        }
        let out = render(&mut mixer, 512);
        let side = |skip| {
            peak(
                &out.iter()
                    .skip(skip)
                    .step_by(2)
                    .copied()
                    .collect::<Vec<_>>(),
            )
        };
        assert!(side(0) < 0.02, "left should be empty");
        let muffled = side(1);
        let (mut clear, tx2) = bed_rig();
        tx2.push(bed(3, 255, 127, 0));
        for _ in 0..60 {
            render(&mut clear, 512);
        }
        let open = peak(&render(&mut clear, 512));
        assert!(muffled < open * 0.5, "{muffled} against {open}");
    }

    #[test]
    fn beds_are_not_one_shots_and_stop_effects_silences_them() {
        let (mut mixer, tx) = bed_rig();
        tx.push(muffled(SoundId::BedWind, 0));
        assert_eq!(peak(&render(&mut mixer, 512)), 0.0);
        tx.push(bed(0, 255, 0, 0));
        for _ in 0..40 {
            render(&mut mixer, 512);
        }
        tx.push(Command::StopEffects);
        assert_eq!(peak(&render(&mut mixer, 512)), 0.0);
    }

    #[test]
    fn master_volume_mutes() {
        let (mut mixer, tx, _) = rig(1000);
        tx.push(Command::MasterVolume(0));
        tx.push(play(SoundId::Clash, 255, 0, 100));
        assert_eq!(peak(&render(&mut mixer, 500)), 0.0);
    }

    #[test]
    fn soft_clip_is_gentle() {
        assert!((soft_clip(0.1) - 0.1).abs() < 0.001);
        assert!(soft_clip(1.5) <= 1.0001);
        assert!(soft_clip(10.0) <= 1.0001);
        assert!(soft_clip(-10.0) >= -1.0001);
    }

    #[test]
    fn each_bus_scales_its_own_sounds_even_while_they_play() {
        let pcm = tone(4000, 1.0, 0.2);
        let ids = [
            SoundId::Clash,
            SoundId::EmberSelectA,
            SoundId::EmberCharge,
            SoundId::UiSelect,
            SoundId::BedWind,
        ];
        let sources: Vec<ClipSource> = ids
            .into_iter()
            .map(|id| ClipSource {
                id,
                rate: RATE,
                looped: id == SoundId::BedWind,
                pcm: &pcm,
            })
            .collect();
        let blob: &'static [u8] = Box::leak(write_bank(&sources).into_boxed_slice());
        let loudness = |sound: SoundId, quiet: Option<Bus>| {
            let (tx, rx) = channel(64);
            let mut mixer = Mixer::new(
                Bank::parse(blob).unwrap(),
                RATE,
                rx,
                Arc::new(Meter::default()),
            );
            if sound.is_bed() {
                tx.push(bed(0, 255, 0, 0));
                // Let it fade in.
                for _ in 0..10 {
                    render(&mut mixer, 2000);
                }
            } else {
                tx.push(play(sound, 255, 0, 100));
                render(&mut mixer, 64);
            }
            // The bus moves after the sound has started.
            if let Some(bus) = quiet {
                tx.push(Command::BusVolume(bus, 0));
            }
            peak(&render(&mut mixer, 256))
        };
        for (sound, bus) in [
            (SoundId::Clash, Bus::Effects),
            (SoundId::EmberSelectA, Bus::Voices),
            (SoundId::EmberCharge, Bus::Voices),
            (SoundId::UiSelect, Bus::Interface),
            (SoundId::BedWind, Bus::Effects),
        ] {
            assert_eq!(sound.bus(), bus);
            assert!(loudness(sound, None) > 0.01, "{sound:?} is silent");
            for other in Bus::ALL {
                let want = if other == bus { 0.0 } else { 0.01 };
                let got = loudness(sound, Some(other));
                assert!(
                    if other == bus {
                        got == want
                    } else {
                        got > want
                    },
                    "{sound:?} with {other:?} at 0: {got}"
                );
            }
        }
    }

    #[test]
    fn a_stolen_voice_fades_out_instead_of_clicking() {
        // A slow tone, so any large step is the steal's doing.
        let pcm = tone(8000, 1.0, 0.02);
        let quiet = vec![0i16; 8000];
        let kinds = [
            SoundId::ArrowRelease,
            SoundId::ArrowImpact,
            SoundId::Clash,
            SoundId::Charge,
        ];
        let mut sources: Vec<ClipSource> = kinds
            .into_iter()
            .map(|id| ClipSource {
                id,
                rate: RATE,
                looped: false,
                pcm: &pcm,
            })
            .collect();
        sources.push(ClipSource {
            id: SoundId::Collapse,
            rate: RATE,
            looped: false,
            pcm: &quiet,
        });
        let blob: &'static [u8] = Box::leak(write_bank(&sources).into_boxed_slice());
        // The same mix twice, once with eight voices stolen by silent ones.
        let take = |steal: bool| {
            let (tx, rx) = channel(256);
            let mut mixer = Mixer::new(
                Bank::parse(blob).unwrap(),
                RATE,
                rx,
                Arc::new(Meter::default()),
            );
            for i in 0..MAX_VOICES {
                tx.push(play(kinds[i % 4], 20, 0, 50));
            }
            // To the tone's crest, where a cut would be worst.
            render(&mut mixer, 80);
            if steal {
                for _ in 0..8 {
                    tx.push(play(SoundId::Collapse, 255, 0, 250));
                }
            }
            render(&mut mixer, 200)
        };
        // What the steal took away, sample by sample.
        let gone: Vec<f32> = take(false)
            .iter()
            .zip(take(true))
            .step_by(2)
            .map(|(a, b)| a - b)
            .collect();
        let step = gone
            .windows(2)
            .fold(gone[0].abs(), |m, w| m.max((w[1] - w[0]).abs()));
        let taken = peak(&gone);
        assert!(taken > 0.05, "something was stolen: {taken}");
        assert!(step < taken * 0.1, "a step of {step} in {taken}");
    }

    #[test]
    fn a_delayed_sound_starts_late() {
        let (mut mixer, tx, meter) = rig(1000);
        tx.push(Command::Play {
            sound: SoundId::Clash,
            gain: 255,
            pan: 0,
            priority: 100,
            dull: 0,
            pitch: 128,
            delay: 50,
        });
        // Half a second at 8 kHz, across two mixing blocks.
        assert_eq!(peak(&render(&mut mixer, 3999)), 0.0);
        assert_eq!(meter.active.load(Ordering::Relaxed), 0, "no voice yet");
        assert!(peak(&render(&mut mixer, 500)) > 0.05);
        assert_eq!(meter.active.load(Ordering::Relaxed), 1);
    }

    fn late(sound: SoundId, delay: u8) -> Command {
        Command::Play {
            sound,
            gain: 255,
            pan: 0,
            priority: 200,
            dull: 0,
            pitch: 128,
            delay,
        }
    }

    #[test]
    fn a_waiting_sound_takes_no_voice_until_it_starts() {
        let (mut mixer, tx, meter) = rig(4000);
        for _ in 0..MAX_PER_SOUND {
            tx.push(play(SoundId::Clash, 200, 0, 100));
        }
        for _ in 0..MAX_PER_SOUND {
            tx.push(late(SoundId::Clash, 25));
        }
        render(&mut mixer, 1900);
        let oldest = |m: &Mixer| m.voices.iter().filter(|v| v.active).map(|v| v.age).min();
        assert_eq!(oldest(&mixer), Some(1), "the first still sound");
        // A quarter of a second in, the late ones take their places.
        render(&mut mixer, 200);
        assert_eq!(oldest(&mixer), Some(MAX_PER_SOUND as u32 + 1));
        assert_eq!(meter.dropped.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn dropped_waiting_sounds_never_play_and_the_rest_carry_on() {
        let (mut mixer, tx, _) = rig(500);
        tx.push(play(SoundId::Clash, 255, 0, 100));
        tx.push(late(SoundId::Charge, 50));
        assert!(peak(&render(&mut mixer, 100)) > 0.05);
        tx.push(Command::DropWaiting);
        assert!(peak(&render(&mut mixer, 100)) > 0.05);
        render(&mut mixer, 500);
        assert_eq!(peak(&render(&mut mixer, 8000)), 0.0);
    }

    #[test]
    fn a_voice_taken_before_it_was_heard_leaves_no_blip() {
        let first = |clashes: usize| {
            let (mut mixer, tx, _) = rig(4000);
            for _ in 0..clashes {
                tx.push(play(SoundId::Clash, 100, 0, 100));
            }
            render(&mut mixer, 40)
        };
        assert_eq!(first(MAX_PER_SOUND), first(3 * MAX_PER_SOUND));
    }

    #[test]
    fn a_far_sound_rings_on_and_the_ring_dies() {
        let (mut near, tx, _) = rig(500);
        tx.push(muffled(SoundId::Clash, 0));
        render(&mut near, 600);
        assert_eq!(peak(&render(&mut near, 800)), 0.0, "no send up close");
        let (mut far, tx, _) = rig(500);
        tx.push(muffled(SoundId::Clash, 255));
        render(&mut far, 600);
        assert!(peak(&render(&mut far, 800)) > 0.001, "the reverb's tail");
        render(&mut far, 8000 * 3);
        assert_eq!(peak(&render(&mut far, 800)), 0.0);
    }

    #[test]
    fn a_bed_is_wide() {
        let (mut mixer, tx) = bed_rig();
        tx.push(bed(3, 255, 0, 0));
        render(&mut mixer, 40_000);
        let out = render(&mut mixer, 2000);
        let apart = out
            .chunks_exact(2)
            .fold(0.0f32, |m, f| m.max((f[0] - f[1]).abs()));
        assert!(apart > 0.02, "the sides differ: {apart}");
    }

    /// The real bank, as the game plays it.
    fn real() -> (Mixer, Producer) {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/audio/sounds.gcsnd"
        );
        let blob: &'static [u8] = Box::leak(std::fs::read(path).unwrap().into_boxed_slice());
        let (tx, rx) = channel(512);
        let mixer = Mixer::new(
            Bank::parse(blob).unwrap(),
            48_000,
            rx,
            Arc::new(Meter::default()),
        );
        (mixer, tx)
    }

    #[test]
    fn the_rumble_loops_without_a_click() {
        let (mixer, _tx) = real();
        let clip = mixer.bank.clip(SoundId::BedRumble).unwrap();
        let mut cursor = Cursor::start(clip);
        let mut take =
            |n: u32| -> Vec<f32> { (0..n).map(|_| cursor.sample(clip, 1.0).unwrap()).collect() };
        // Past the first start, which comes up out of silence.
        take(100);
        let round = take(clip.samples);
        let step = round
            .windows(2)
            .fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(step < 0.05, "a step of {step} of a full {}", peak(&round));
    }

    #[test]
    fn the_battle_music_fades_to_nothing_in_a_long_calm() {
        let (mut mixer, tx, _) = rig(500);
        tx.push(Command::MusicVolume(255));
        tx.push(Command::MusicIntensity(255));
        render(&mut mixer, 1024);
        tx.push(Command::MusicIntensity(0));
        // Five minutes at 8 kHz.
        (0..2400).for_each(|_| _ = render(&mut mixer, 1024));
        assert_eq!(mixer.intensity, 0.0);
    }

    #[test]
    fn an_empty_loop_is_silent() {
        let clip = Clip {
            rate: RATE,
            samples: 0,
            looped: true,
            data: &[],
        };
        let mut cursor = Cursor::start(&clip);
        assert!((0..8).all(|_| cursor.sample(&clip, 1.0).unwrap_or(0.0) == 0.0));
    }

    fn all_layers(tx: &Producer) {
        let layers = crate::scape::Layers::of(&crate::scape::Tally {
            engaged: 40.0,
            routing: 8.0,
            marching: [8.0; 4],
            trot: 4.0,
            gallop: 4.0,
            charge: 8.0,
            crash: 1.0,
        });
        for (id, level) in layers.beds() {
            let at = SoundId::BEDS.iter().position(|&b| b == id).unwrap();
            tx.push(bed(at as u8, (level * 255.0) as u8, 0, 0));
        }
    }

    #[test]
    fn everything_up_at_forty_regiments_does_not_clip() {
        let (mut mixer, tx) = real();
        tx.push(Command::MusicVolume(255));
        tx.push(Command::MusicIntensity(255));
        all_layers(&tx);
        let mut loudest = 0.0f32;
        for tick in 0..200 {
            if tick % 10 == 0 {
                for sound in [
                    SoundId::LineCrash,
                    SoundId::Charge,
                    SoundId::Clash,
                    SoundId::Clash,
                    SoundId::ArrowRelease,
                    SoundId::EmberCharge,
                ] {
                    tx.push(play(sound, 200, 0, 100));
                }
            }
            loudest = loudest.max(peak(&render(&mut mixer, 2400)));
        }
        // The limiter is a gentle knee below this: the sum stayed under 1.
        assert!(loudest < soft_clip(1.0), "peak {loudest}");
        assert!(loudest > 0.2);
    }

    #[test]
    fn music_and_beds_make_way_for_a_crash_and_come_back() {
        let (mut mixer, tx) = real();
        all_layers(&tx);
        render(&mut mixer, 48_000 * 3);
        assert!((mixer.duck - 1.0).abs() < 0.01);
        tx.push(play(SoundId::Collapse, 255, 0, 200));
        (0..10).for_each(|_| _ = render(&mut mixer, 1024));
        let down = 20.0 * mixer.duck.log10();
        assert!((-5.0..=-3.0).contains(&down), "ducked {down} dB");
        (0..200).for_each(|_| _ = render(&mut mixer, 1024));
        assert!(mixer.duck > 0.98, "back: {}", mixer.duck);
    }
}
