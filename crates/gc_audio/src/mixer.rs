//! The mixer: up to [`MAX_VOICES`] sound-effect voices, the ambient beds and
//! two music layers (of a theme the game chooses), mixed to interleaved
//! stereo `f32`. It runs on the audio thread and never allocates or locks:
//! all its memory is sized in [`Mixer::new`], and the main thread talks to it
//! only through the command queue.
//!
//! A sound with several takes plays one at random, never the last one again,
//! a little faster or slower and louder or softer each time. A sound to one
//! side reaches the far ear later, softer and duller, as in life. Everything
//! but the music goes through one reverb, the place the battle is in, and a
//! compressor that keeps a skirmish and a great battle both clear.

use crate::adpcm::Decoder;
use crate::bank::{Bank, Bus, Clip, SoundId};
use crate::queue::{Command, Consumer, DELAY_STEP};
use crate::reverb::{Reverb, Room};
use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Sound-effect voices playing at once.
pub const MAX_VOICES: usize = 64;
/// No single sound may take more voices than this, so a big melee can't push
/// every other sound out.
const MAX_PER_SOUND: usize = 8;
/// Headroom for effects: many voices can add up.
const EFFECT_LEVEL: f32 = 0.42;
/// How much a take's speed (as a fraction) and loudness (dB) vary, either
/// way, from one time to the next.
const VARY_SPEED: f32 = 0.05;
const VARY_DB: f32 = 1.5;
/// A sound all the way to one side: how much of it the far ear still gets,
/// how much later (seconds) and through what low-pass (Hz).
const FAR_EAR: f32 = 0.22;
const FAR_EAR_LATE: f32 = 0.000_6;
const FAR_EAR_CUTOFF: f32 = 2_200.0;
/// Samples a voice keeps for the far ear: enough for 96 kHz.
const EAR_LINE: usize = 64;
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
/// How much of a sound close by does, and of the battle's beds.
const NEAR_SEND: f32 = 0.16;
const BED_SEND: f32 = 0.10;
/// How much of music and beds goes (4 dB) under a charge crash, a collapse, a
/// horn or a voice.
const DUCK_DEPTH: f32 = 0.37;
/// Seconds (time constants) the duck takes to come on and to let go.
const DUCK_ATTACK: f32 = 0.03;
const DUCK_RELEASE: f32 = 0.35;
/// Seconds (time constant) until crash upon crash stops working; what is
/// said to the player and the rout horn always get their way.
const DUCK_TIRES: f32 = 6.0;

/// The compressor over everything but the music, which plays on over it: how
/// loud it lets things be before it holds them back, how hard, what it gives
/// back after, and how fast (time constants, seconds) it takes hold and lets
/// go.
const SQUEEZE_FROM: f32 = 0.30;
const SQUEEZE: f32 = 0.55;
const SQUEEZE_MAKEUP: f32 = 1.35;
const SQUEEZE_ATTACK: f32 = 0.004;
const SQUEEZE_RELEASE: f32 = 0.22;

/// A din that goes on settles, as an ear gets used to it, so that a long
/// fight leaves room for the music and for its own great moments: from how
/// loud, how much, how far down at most, and how fast (time constants,
/// seconds) it settles and is forgotten. What music and beds make way for
/// ([`ducks`]) breaks through.
const SETTLE_FROM: f32 = 0.16;
const SETTLE: f32 = 0.9;
const SETTLE_MOST: f32 = 0.55;
const SETTLE_ATTACK: f32 = 5.0;
const SETTLE_RELEASE: f32 = 3.0;
/// How much louder a theme's two layers are in the thick of a battle than in a calm.
const MUSIC_BATTLE_LIFT: f32 = 0.4;

/// The limiter after it: no peak passes [`LIMIT`]. It hears everything
/// [`LOOK_AHEAD`] seconds before it is played, so it is already turning down
/// when a peak comes. Its time constants are in seconds, and it holds
/// [`MOST_AHEAD`] frames at most (enough for 96 kHz).
const LIMIT: f32 = 0.82;
const LOOK_AHEAD: f32 = 0.002;
const MOST_AHEAD: usize = 192;
const LIMIT_ATTACK: f32 = 0.000_5;
const LIMIT_RELEASE: f32 = 0.08;

/// Whether `sound` is one of the battle's own beds, which echo off the land;
/// wind, water and insects are the land.
fn echoes(sound: SoundId) -> bool {
    matches!(
        sound,
        SoundId::BedBattle
            | SoundId::BedClashSmall
            | SoundId::BedClashLarge
            | SoundId::BedCrowd
            | SoundId::BedHoofTrot
            | SoundId::BedHoofGallop
            | SoundId::BedVillage
            | SoundId::BedHomeEmber
            | SoundId::BedHomeBrood
            | SoundId::BedHomeChoir
            | SoundId::BedHomeConcord
    )
}

/// Whether music and beds make way for `sound`.
fn ducks(sound: SoundId) -> bool {
    calls(sound)
        || sound.bus() == Bus::Voices
        || matches!(
            sound,
            SoundId::LineCrash
                | SoundId::Blast
                | SoundId::Collapse
                | SoundId::Shatter
                | SoundId::Rally
        )
}

/// Whether `sound` is meant for the player, who must hear it however loud the
/// battle is. The others that music and beds make way for come thick and fast
/// in a great battle, and tire (see [`DUCK_TIRES`]).
fn calls(sound: SoundId) -> bool {
    sound.is_voice_line() || sound == SoundId::RoutHorn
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
    /// Which of the sound's takes it plays.
    take: u16,
    cursor: Cursor,
    step: f32,
    left: f32,
    right: f32,
    /// What it last played, for the ear it reaches late: `ear` is how many
    /// samples late, the left one if `ear_left`, through a low-pass.
    line: [f32; EAR_LINE],
    line_at: usize,
    ear: usize,
    ear_left: bool,
    ear_alpha: f32,
    ear_lp: f32,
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
    /// How fully music and beds make way for it (0 not at all), and whether
    /// that tires (see [`calls`]).
    duck: f32,
    tires: bool,
    /// Frames left of its fade-out, for a voice whose place was taken.
    fade: u32,
}

/// Playback speed for a pitch byte: 128 is as recorded, 0 an octave down,
/// 255 about an octave up.
fn pitch_ratio(pitch: u8) -> f32 {
    ((f32::from(pitch) - 128.0) / 128.0).exp2()
}

/// Left and right gains for a pan of -1 (left) to 1 (right): the near ear
/// keeps all of it and the far one never quite loses it.
fn pan_gains(pan: f32) -> (f32, f32) {
    let far = |away: f32| 1.0 - (1.0 - FAR_EAR) * away.clamp(0.0, 1.0);
    (far(pan), far(-pan))
}

/// One-pole low-pass coefficient for `cutoff` Hz at output rate `rate`.
pub(crate) fn low_pass(cutoff: f32, rate: u32) -> f32 {
    1.0 - (-TAU * cutoff / rate as f32).exp()
}

/// The same for a `dull` byte.
fn dull_alpha(dull: f32, rate: u32) -> f32 {
    if dull <= 0.0 {
        return 1.0;
    }
    let cutoff = CLEAR_CUTOFF * (MUFFLED_CUTOFF / CLEAR_CUTOFF).powf(dull.min(1.0));
    low_pass(cutoff, rate)
}

/// Which take played last, and the dice for the next.
struct Dice {
    state: u32,
    last: [u16; 256],
}

impl Dice {
    /// 0 up to 1.
    fn roll(&mut self) -> f32 {
        // Xorshift.
        self.state ^= self.state << 13;
        self.state ^= self.state >> 17;
        self.state ^= self.state << 5;
        (self.state >> 8) as f32 / (1u32 << 24) as f32
    }

    /// One of `count` takes of `sound`, not the one before.
    fn take(&mut self, sound: SoundId, count: usize) -> u16 {
        if count < 2 {
            return 0;
        }
        let was = usize::from(self.last[sound as usize]);
        let next = (was + 1 + (self.roll() * (count - 1) as f32) as usize) % count;
        self.last[sound as usize] = next as u16;
        next as u16
    }
}

/// A looping ambient clip with a level, a place and a muffling that glide
/// towards what the game last asked for.
struct BedLayer {
    sound: SoundId,
    clip: Clip<'static>,
    cursor: Cursor,
    step: f32,
    level: f32,
    pan: f32,
    dull: f32,
    target: (f32, f32, f32),
    lp: f32,
    /// The right side of a stereo bed; else the same clip, read half a loop
    /// on, and how much of each side the other takes. Its read head and
    /// filter.
    far_clip: Clip<'static>,
    far: Cursor,
    far_lp: f32,
    own: f32,
    other: f32,
}

impl BedLayer {
    fn new(sound: SoundId, clip: &Clip<'static>, rate: u32) -> BedLayer {
        let right = clip.right();
        let far_clip = right.unwrap_or(*clip);
        let mut far = Cursor::start(&far_clip);
        let (own, other) = if right.is_some() {
            (1.0, 0.0)
        } else {
            for _ in 0..clip.samples / 2 {
                far.sample(clip, 1.0);
            }
            (WIDE_OWN, WIDE_OTHER)
        };
        BedLayer {
            sound,
            far_clip,
            own,
            other,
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
    /// The right side, if the music is stereo.
    right: Option<(Clip<'static>, Cursor)>,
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
    /// How far music and beds make way now (0: not at all).
    duck: f32,
    /// How much of the last seconds a crash asked for that.
    asked: f32,
    /// How loud everything but the music has been over the last seconds.
    din: f32,
    /// The gain that settles it now (1: not settled).
    settle: f32,
    dice: Dice,
    /// How loud everything but the music is, for the compressor.
    loud: f32,
    /// The limiter: the frames it holds back, the peak among them and its
    /// gain now.
    ahead: [[f32; 2]; MOST_AHEAD],
    ahead_at: usize,
    peak: f32,
    limit: f32,
}

impl Mixer {
    /// `rate` is the output device's sample rate.
    pub fn new(bank: Bank<'static>, rate: u32, commands: Consumer, meter: Arc<Meter>) -> Mixer {
        let silent = Voice {
            sound: SoundId::UiSelect,
            take: 0,
            line: [0.0; EAR_LINE],
            line_at: 0,
            ear: 0,
            ear_left: false,
            ear_alpha: 1.0,
            ear_lp: 0.0,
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
            tires: false,
            fade: 0,
        };
        let beds = SoundId::BEDS.map(|id| bank.clip(id).map(|clip| BedLayer::new(id, clip, rate)));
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
            duck: 0.0,
            asked: 0.0,
            din: 0.0,
            settle: 1.0,
            dice: Dice {
                state: 0x9e37_79b9,
                last: [0; 256],
            },
            loud: 0.0,
            ahead: [[0.0; 2]; MOST_AHEAD],
            ahead_at: 0,
            peak: 0.0,
            limit: 1.0,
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
            Command::MusicTheme(v) => self.set_music_theme(SoundId::valid_theme(v)),
            Command::Room {
                size,
                bright,
                wet,
                echo,
            } => {
                let of = |v: u8| f32::from(v) / 255.0;
                self.reverb.set_room(Room {
                    size: of(size),
                    bright: of(bright),
                    wet: of(wet),
                    echo: of(echo),
                });
            }
            Command::StopEffects => {
                for v in self.voices.iter_mut().chain(&mut self.tails) {
                    v.active = false;
                }
                self.waiting.fill(None);
                self.reverb.clear();
                (self.duck, self.asked, self.din) = (0.0, 0.0, 0.0);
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
                right: clip.right().map(|c| (c, Cursor::start(&c))),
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
        let takes = self.bank.takes(sound).len();
        if takes == 0 {
            return;
        }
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
        let take = self.dice.take(sound, takes);
        let clip = self.bank.takes(sound)[usize::from(take)];
        // Never quite the same twice.
        let (speed, louder) = if takes > 1 {
            let mut either = || self.dice.roll() * 2.0 - 1.0;
            let speed = 1.0 + VARY_SPEED * either();
            (speed, 10f32.powf(VARY_DB / 20.0 * either()))
        } else {
            (1.0, 1.0)
        };
        let level = f32::from(gain) / 255.0 * headroom * louder;
        let pan = (f32::from(pan) / 127.0).clamp(-1.0, 1.0);
        let (left, right) = pan_gains(pan);
        let late = (pan.abs() * FAR_EAR_LATE * self.rate as f32) as usize;
        self.age = self.age.wrapping_add(1);
        self.fade_out(i);
        let dull = f32::from(dull) / 255.0;
        self.voices[i] = Voice {
            delay,
            send: NEAR_SEND + dull * (REVERB_SEND - NEAR_SEND),
            // A faint sound asks for less room than a loud one.
            duck: if ducks(sound) {
                (f32::from(gain) / 128.0).min(1.0)
            } else {
                0.0
            },
            tires: !calls(sound),
            fade: 0,
            sound,
            take,
            line: [0.0; EAR_LINE],
            line_at: 0,
            ear: late.min(EAR_LINE - 1),
            ear_left: pan > 0.0,
            ear_alpha: low_pass(
                CLEAR_CUTOFF * (FAR_EAR_CUTOFF / CLEAR_CUTOFF).powf(pan.abs()),
                self.rate,
            ),
            ear_lp: 0.0,
            cursor: Cursor::start(&clip),
            step: clip.rate as f32 / self.rate as f32 * pitch_ratio(pitch) * speed,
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
        for block in out.chunks_mut(BLOCK * 2) {
            self.block(block);
        }
        let active = self.voices.iter().filter(|v| v.active).count();
        self.meter.active.store(active as u32, Ordering::Relaxed);
    }

    /// Mix at most [`BLOCK`] frames.
    fn block(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        let buses = self.buses;
        let seconds = frames as f32 / self.rate as f32;
        self.start_due(frames as u32);
        self.send[..frames].fill(0.0);
        let (crash, call, mut sent) = self.effects(out);

        let glide = (seconds * BED_RATE).min(1.0);
        // Music and beds make way for what must be heard: quickly, and come
        // back slowly.
        self.asked += (crash - self.asked) * (1.0 - (-seconds / DUCK_TIRES).exp());
        if self.asked < 1e-6 {
            self.asked = 0.0;
        }
        let target = call.max(crash - self.asked);
        let tau = if target > self.duck {
            DUCK_ATTACK
        } else {
            DUCK_RELEASE
        };
        let was = 1.0 - DUCK_DEPTH * self.duck;
        self.duck += (target - self.duck) * (1.0 - (-seconds / tau).exp());
        let duck_slope = (1.0 - DUCK_DEPTH * self.duck - was) / frames as f32;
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
            let (left, right) = pan_gains(bed.pan);
            let echo = if echoes(bed.sound) { BED_SEND } else { 0.0 };
            sent |= echo * buses[Bus::Effects as usize] > 0.0;
            // The level ramps across the block, so a change never clicks.
            let slope = (bed.level - from) / frames as f32;
            for (i, (frame, send)) in out.chunks_exact_mut(2).zip(&mut self.send).enumerate() {
                // Looping clips never end.
                let s = bed.cursor.sample(&bed.clip, bed.step).unwrap_or(0.0);
                bed.lp += alpha * (s + FILTER_FLOOR - bed.lp);
                let s = bed.far.sample(&bed.far_clip, bed.step).unwrap_or(0.0);
                bed.far_lp += alpha * (s + FILTER_FLOOR - bed.far_lp);
                let gain = (from + slope * i as f32)
                    * (was + duck_slope * i as f32)
                    * BED_LEVEL
                    * buses[Bus::Effects as usize];
                frame[0] += (bed.own * bed.lp + bed.other * bed.far_lp) * gain * left;
                frame[1] += (bed.own * bed.far_lp + bed.other * bed.lp) * gain * right;
                *send += (bed.lp + bed.far_lp) * gain * echo;
            }
        }
        self.reverb.run(&self.send[..frames], sent, out);
        self.squeeze(out, seconds);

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
            let level = self.music_volume * MUSIC_LEVEL * SQUEEZE_MAKEUP * self.theme_gain;
            // The calm layer thins out as the battle layer comes in.
            let (calm, battle) = if music.battle.is_some() {
                let level = level * (1.0 + MUSIC_BATTLE_LIFT * self.intensity);
                (level * (1.0 - 0.6 * self.intensity), level * self.intensity)
            } else {
                (level, 0.0)
            };
            for (layer, gain) in std::iter::once((&mut music.calm, calm))
                .chain(music.battle.as_mut().map(|l| (l, battle)))
            {
                for (i, frame) in out.chunks_exact_mut(2).enumerate() {
                    // Looping clips never end.
                    let gain = gain * (was + duck_slope * i as f32);
                    let s = layer.cursor.sample(&layer.clip, layer.step).unwrap_or(0.0);
                    let right = match &mut layer.right {
                        Some((clip, cursor)) => cursor.sample(clip, layer.step).unwrap_or(0.0),
                        None => s,
                    };
                    frame[0] += s * gain;
                    frame[1] += right * gain;
                }
            }
        }

        self.limit(out);
    }

    /// Hold back what is too loud and lift the rest, and let a din that goes
    /// on settle (see [`SETTLE`]).
    fn squeeze(&mut self, out: &mut [f32], seconds: f32) {
        let pace = |seconds: f32| 1.0 - (-1.0 / (seconds * self.rate as f32)).exp();
        let (attack, release) = (pace(SQUEEZE_ATTACK), pace(SQUEEZE_RELEASE));
        let tau = if self.loud > self.din {
            SETTLE_ATTACK
        } else {
            SETTLE_RELEASE
        };
        self.din += (self.loud - self.din) * (1.0 - (-seconds / tau).exp());
        let down = (self.din / SETTLE_FROM).max(1.0).powf(-SETTLE);
        let settle = 1.0 - (1.0 - down.max(SETTLE_MOST)) * (1.0 - self.duck);
        // Ramped across the block, so a change never clicks.
        let from = self.settle;
        let slope = (settle - from) / (out.len() / 2) as f32;
        self.settle = settle;
        for (i, frame) in out.chunks_exact_mut(2).enumerate() {
            let now = frame[0].abs().max(frame[1].abs());
            let by = if now > self.loud { attack } else { release };
            self.loud += by * (now + FILTER_FLOOR - self.loud);
            let over = self.loud / SQUEEZE_FROM;
            let gain = if over > 1.0 { over.powf(-SQUEEZE) } else { 1.0 };
            let gain = gain * SQUEEZE_MAKEUP * (from + slope * i as f32);
            frame[0] *= gain;
            frame[1] *= gain;
        }
    }

    /// Let no peak past [`LIMIT`], then the master volume.
    fn limit(&mut self, out: &mut [f32]) {
        let pace = |seconds: f32| 1.0 - (-1.0 / (seconds * self.rate as f32)).exp();
        let (limit_attack, limit_release) = (pace(LIMIT_ATTACK), pace(LIMIT_RELEASE));
        let hold = ((LOOK_AHEAD * self.rate as f32) as usize).clamp(1, MOST_AHEAD);
        for frame in out.chunks_exact_mut(2) {
            let now = frame[0].abs().max(frame[1].abs());
            self.peak = now.max(self.peak - limit_release * self.peak + FILTER_FLOOR);
            let target = (LIMIT / self.peak).min(1.0);
            let by = if target < self.limit {
                limit_attack
            } else {
                limit_release
            };
            self.limit += by * (target - self.limit);
            let out = std::mem::replace(&mut self.ahead[self.ahead_at], [frame[0], frame[1]]);
            self.ahead_at = (self.ahead_at + 1) % hold;
            for (s, held) in frame.iter_mut().zip(out) {
                *s = soft_clip(held * self.limit) * self.master;
            }
        }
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

    /// Add the sound effects to a block of at most [`BLOCK`] frames, and what
    /// they send to the reverb. Returns how much room music and beds should
    /// make for crashes and cries, and for what is said to the player, and
    /// whether anything was sent.
    fn effects(&mut self, out: &mut [f32]) -> (f32, f32, bool) {
        let send = &mut self.send;
        let mut sent = false;

        let buses = self.buses;
        let fade_frames = (STEAL_FADE * self.rate as f32).max(1.0);
        let (mut crash, mut call) = (0.0f32, 0.0f32);
        for (i, v) in self.voices.iter_mut().chain(&mut self.tails).enumerate() {
            if !v.active {
                continue;
            }
            let (left, right) = (v.left * buses[v.bus], v.right * buses[v.bus]);
            let Some(clip) = self.bank.takes(v.sound).get(usize::from(v.take)) else {
                v.active = false;
                continue;
            };
            let wait = std::mem::take(&mut v.delay) as usize;
            v.heard = true;
            let tail = i >= MAX_VOICES;
            if !tail {
                let most = if v.tires { &mut crash } else { &mut call };
                *most = most.max(v.duck * buses[v.bus]);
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
                if v.ear == 0 {
                    frame[0] += s * left;
                    frame[1] += s * right;
                } else {
                    v.line[v.line_at] = s;
                    let late = v.line[(v.line_at + EAR_LINE - v.ear) % EAR_LINE];
                    v.line_at = (v.line_at + 1) % EAR_LINE;
                    v.ear_lp += v.ear_alpha * (late + FILTER_FLOOR - v.ear_lp);
                    let (l, r) = if v.ear_left {
                        (v.ear_lp, s)
                    } else {
                        (s, v.ear_lp)
                    };
                    frame[0] += l * left;
                    frame[1] += r * right;
                }
                *send += s * (left + right) * wet;
            }
        }
        (crash, call, sent)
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

    /// Eight sounds, to fill the voices with.
    const KINDS: [SoundId; 8] = [
        SoundId::ArrowRelease,
        SoundId::ArrowImpact,
        SoundId::Clash,
        SoundId::Charge,
        SoundId::Kindle,
        SoundId::WallHit,
        SoundId::HitArmour,
        SoundId::HitBone,
    ];

    /// Somewhere nothing echoes.
    const DRY: Room = Room {
        size: 0.0,
        bright: 0.0,
        wet: 0.0,
        echo: 0.0,
    };

    fn rig(clip_len: usize) -> (Mixer, Producer, Arc<Meter>) {
        let pcm = tone(clip_len, 1.0, 0.2);
        let calm = tone(4000, 1.0, 0.05);
        let battle = tone(4000, 1.0, 0.4);
        let mut sources: Vec<ClipSource> = KINDS
            .into_iter()
            .map(|id| ClipSource {
                id,
                rate: RATE,
                looped: false,
                pcm: &pcm,
                right: None,
            })
            .collect();
        sources.push(ClipSource {
            id: SoundId::MusicCalm,
            rate: RATE,
            looped: true,
            pcm: &calm,
            right: None,
        });
        sources.push(ClipSource {
            id: SoundId::MusicBattle,
            rate: RATE,
            looped: true,
            pcm: &battle,
            right: None,
        });
        let blob: &'static [u8] = Box::leak(write_bank(&sources).into_boxed_slice());
        let (tx, rx) = channel(256);
        let meter = Arc::new(Meter::default());
        let mut mixer = Mixer::new(Bank::parse(blob).unwrap(), RATE, rx, meter.clone());
        mixer.reverb.move_to(DRY);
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
                right: None,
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

    /// Play out what the limiter still holds.
    fn flush(mixer: &mut Mixer) {
        render(mixer, MOST_AHEAD);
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
        assert!(right > 0.05);
        assert!(left > 0.0 && left < right * 0.3, "{left} against {right}");
        // The near ear hears it first.
        let first = |skip: usize| {
            out.iter()
                .skip(skip)
                .step_by(2)
                .position(|s| s.abs() > 1e-3)
        };
        assert!(first(0) > first(1));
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
        for i in 0..MAX_VOICES {
            tx.push(play(KINDS[i % 8], 100, 0, 50));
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
        flush(&mut mixer);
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
        render(&mut mixer, 48_000); // let the crossfade settle
        let tail = render(&mut mixer, 2000);
        assert!(peak(&tail) > 0.05);
        assert!(mixer.intensity > 0.95);
        tx.push(Command::MusicVolume(0));
        flush(&mut mixer);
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
            right: None,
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
            right: None,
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
                right: None,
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
                right: None,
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
        let muffled = side(1);
        assert!(side(0) < muffled * 0.3, "it is to the right");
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
        flush(&mut mixer);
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
                right: None,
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
            mixer.reverb.move_to(DRY);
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
            flush(&mut mixer);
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
        let mut sources: Vec<ClipSource> = KINDS
            .into_iter()
            .map(|id| ClipSource {
                id,
                rate: RATE,
                looped: false,
                pcm: &pcm,
                right: None,
            })
            .collect();
        sources.push(ClipSource {
            id: SoundId::Collapse,
            rate: RATE,
            looped: false,
            pcm: &quiet,
            right: None,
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
                tx.push(play(KINDS[i % 8], 20, 0, 50));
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
        assert!(taken > 0.03, "something was stolen: {taken}");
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
    fn takes_are_never_played_twice_running() {
        let mut dice = Dice {
            state: 1,
            last: [0; 256],
        };
        let mut seen = [0u32; 3];
        let mut last = 0;
        for _ in 0..300 {
            let take = dice.take(SoundId::Clash, 3);
            assert_ne!(take, last);
            last = take;
            seen[usize::from(take)] += 1;
        }
        assert!(seen.iter().all(|&n| n > 60), "all are heard: {seen:?}");
        assert_eq!(dice.take(SoundId::Rally, 1), 0);
    }

    #[test]
    fn a_far_sound_rings_on_and_the_ring_dies() {
        // How loud the place still is after a clip has ended, for how loud
        // the clip was.
        let ring = |dull: u8, seconds: usize| {
            let (mut mixer, tx, _) = rig(500);
            mixer.reverb.move_to(Room::FIELD);
            tx.push(muffled(SoundId::Clash, dull));
            let clip = peak(&render(&mut mixer, 600));
            render(&mut mixer, 8000 * seconds);
            peak(&render(&mut mixer, 800)) / clip
        };
        let (near, far) = (ring(0, 0), ring(255, 0));
        assert!(near > 0.001 && far > 1.5 * near, "{near} near, {far} far");
        assert_eq!(ring(255, 8), 0.0);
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
            right: None,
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
    fn a_din_that_goes_on_settles_and_the_music_does_not() {
        let (mut mixer, tx) = bed_rig();
        let din = |mixer: &mut Mixer| peak(&render(mixer, RATE as usize));
        for b in 0..4 {
            tx.push(bed(b, 255, 0, 0));
        }
        render(&mut mixer, RATE as usize);
        let early = din(&mut mixer);
        render(&mut mixer, RATE as usize * 25);
        let late = din(&mut mixer);
        assert!(late < early * 0.75, "{early} then {late}");
        assert!(late > early * SETTLE_MOST * 0.9, "{early} then {late}");

        let (mut mixer, tx, _) = rig(2000);
        tx.push(Command::MusicVolume(255));
        render(&mut mixer, RATE as usize);
        let early = din(&mut mixer);
        render(&mut mixer, RATE as usize * 25);
        let late = din(&mut mixer);
        assert!((late / early - 1.0).abs() < 0.02, "{early} then {late}");
    }

    #[test]
    fn crash_upon_crash_stops_working_and_a_horn_does_not() {
        let (mut mixer, tx) = real();
        all_layers(&tx);
        // The most that music and beds make way, and the din comes back up,
        // in the half second after `sound`.
        let mut after = |sound| {
            tx.push(play(sound, 255, 0, 200));
            (0..24).fold((0.0f32, 0.0f32), |(duck, settle), _| {
                render(&mut mixer, 1000);
                (duck.max(mixer.duck), settle.max(mixer.settle))
            })
        };
        // A din long enough to settle; then the first crash breaks through.
        let (_, before) = (0..40).map(|_| after(SoundId::ArrowImpact)).last().unwrap();
        let (first, through) = after(SoundId::LineCrash);
        assert!(before < 0.9, "settled to {before}");
        assert!(first > 0.6 && through > before + 0.05, "{first}, {through}");
        let (last, _) = (0..60).map(|_| after(SoundId::LineCrash)).last().unwrap();
        assert!(last < first * 0.5, "{first} then {last}");
        let (horn, through) = after(SoundId::RoutHorn);
        assert!(horn > 0.8 && through > 0.9, "{horn}, {through}");
    }

    #[test]
    fn only_a_theme_with_a_battle_layer_swells() {
        let (mut mixer, tx, _) = rig(2000);
        tx.push(Command::MusicVolume(120));
        tx.push(Command::MusicIntensity(255));
        render(&mut mixer, RATE as usize * 20);
        let swelled = peak(&render(&mut mixer, RATE as usize));
        mixer.music.as_mut().unwrap().battle = None;
        flush(&mut mixer);
        let plain = peak(&render(&mut mixer, RATE as usize));
        // The two layers at 0.4 and 1, against one at 1.
        let by = swelled / plain / (1.0 + MUSIC_BATTLE_LIFT);
        assert!((1.0..=1.45).contains(&by), "{swelled} against {plain}");
    }

    #[test]
    fn music_and_beds_make_way_for_a_crash_and_come_back() {
        let (mut mixer, tx) = real();
        all_layers(&tx);
        render(&mut mixer, 48_000 * 3);
        assert!(mixer.duck < 0.03);
        tx.push(play(SoundId::Collapse, 255, 0, 200));
        (0..10).for_each(|_| _ = render(&mut mixer, 1024));
        let down = 20.0 * (1.0 - DUCK_DEPTH * mixer.duck).log10();
        assert!((-5.0..=-3.0).contains(&down), "ducked {down} dB");
        (0..200).for_each(|_| _ = render(&mut mixer, 1024));
        assert!(mixer.duck < 0.05, "back: {}", mixer.duck);
    }
}
