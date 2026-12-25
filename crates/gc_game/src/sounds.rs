//! Turns what happens in the match into sound.
//!
//! The simulation knows nothing about audio. After each tick this module
//! reads what the simulation says the tick did (`World::events`) and plays a
//! sound for each: volleys leaving and landing, blows in melee, a regiment
//! wavering, breaking, shattering or rallying. Regiments also shout in their
//! faction's voice (the Ember Clans' war cries, the Brood's shrieks, the Shard
//! Choir's sung chords, the Carrion Concord's moans) as they charge, break
//! and rally, and when their champion wins the duel between the lines.
//! Sounds are placed relative to the listener (the bird's-eye camera's
//! ground point, or the eye when riding with a regiment): quieter with
//! distance (less so when zoomed out), duller with distance (the highs go
//! first) and panned left or right.
//!
//! Under the one-shot sounds run the beds. The battle's (see
//! [`gc_audio::scape`]) grow with the men engaged near the camera, from one
//! regiment to forty: the roar and the clashing, the crowd's voices, marching
//! feet by faction, hooves and a rumble under it all. Wind, water, woods and
//! the lands come from the ground around the camera, so a river on one side
//! or a forest on the other can be heard. One-shots from far off arrive a
//! little late.
//!
//! Round these: the men's own voices ([`men`]), single deeds ([`deeds`]) and
//! the place the camera is over ([`place`]).

mod battle;
mod deeds;
mod men;
mod place;

pub use place::Site;

use crate::camera::Listener;
use crate::from_fx_vec;
use crate::puppets::Hit;
use battle::{Battle, Doing, ROAR_REACH};
use gc_audio::scape::{self, Layers};
use gc_audio::{Audio, Bank, Bus, Cry, SoundId, VOICE_SECONDS, VoiceLine};
use gc_platform::logln;
use gc_render::HitStyle;
use gc_sim::champions::Outcome;
use gc_sim::combat::CHARGE_TICKS;
use gc_sim::events::{Event, VolleyId};
use gc_sim::structures::TowerShot;
use gc_sim::{
    MoraleState, PlayerId, RegimentHandle, Shooter, StructureHandle, TICKS_PER_SECOND, UnitId,
    World,
};
use glam::Vec2;
use men::{Limiter, Men};
use place::Place;
use std::cell::Cell;
use std::time::{Duration, Instant};

/// How far the camera "hears" at the nearest zoom, and extra per unit of
/// camera distance, in tiles.
const HEAR_BASE: f32 = 50.0;
const HEAR_PER_ZOOM: f32 = 0.8;
/// The music's battle level is told to the mixer in this many steps.
const INTENSITY_STEPS: f32 = 40.0;
/// Ticks between blows heard from one regiment.
const BLOW_COOLDOWN: u32 = 3;
/// Every this many ticks an engaged regiment is heard even without a death.
const AMBIENT_EVERY: u32 = 10;

/// Fire carries as far as the hearing range; its crackle fills the bed
/// slowly, since a burning wood is many tiles at once.
const FIRE_FILL: f32 = 0.18;
const FIRE_MAX: f32 = 0.9;
const FIRE_DULL_MIN: f32 = 0.1;
/// A tile catching is heard at most this often (ticks), so a spreading fire
/// is a few whooshes and not a hiss.
const KINDLE_EVERY: u32 = 8;
/// Habitats: the share of the ground a land has fills its bed up to this.
const HABITAT_FILL: f32 = 0.8;
/// Rain fills its bed up to this, a little more under leaves.
const RAIN_LEVEL: f32 = 0.9;
/// Wind (tiles a second, from the sky) that blows the wind bed at its
/// loudest, and how much of the bed a dead calm leaves.
const GALE: f32 = 2.0;
const WIND_LULL: f32 = 0.7;
const WIND_GUST: f32 = 0.6;
/// Fog and snow muffle every sound by up to this much at full strength.
const FOG_MUFFLE: f32 = 0.35;
const SNOW_MUFFLE: f32 = 0.2;
/// Flood: the water bed's share more while the fords are shut.
const FLOOD_SURGE: f32 = 1.4;
/// Sound's pace in tiles a second, for the lateness of far one-shots; those
/// nearer than [`DELAY_FROM`] tiles are on time, and none is later than
/// [`DELAY_MOST`] seconds, or an order would feel late.
const SOUND_SPEED: f32 = 120.0;
const DELAY_FROM: f32 = 25.0;
const DELAY_MOST: f32 = 0.5;
/// A volley is heard as this many releases at least and most, one for each
/// [`MEN_A_RELEASE`] archers, [`RELEASE_STAGGER`] seconds apart.
const RELEASES: (u16, u16) = (3, 6);
const MEN_A_RELEASE: u16 = 6;
/// The releases heard of all the volleys loosed in one tick, but at least
/// one of each.
const RELEASES_A_TICK: usize = 24;
const RELEASE_STAGGER: f32 = 0.07;
/// Arrows are heard going over when their path passes within this share of
/// the hearing range of the camera's ground point, at most once in
/// [`PASS_EVERY`] ticks. The whoosh is at its loudest [`PASS_PEAK`] seconds
/// in.
const PASS_REACH: f32 = 0.15;
const PASS_EVERY: u32 = 10;
const PASS_PEAK: f32 = 0.3;
const PASS_GAIN: f32 = 0.7;
/// The mass in a charge's contact (see [`Voice::mass`]) that crashes at full.
const CRASH_FULL: f32 = 80.0;
/// What is left of a crash's rumble after each tick.
const CRASH_FADE: f32 = 0.93;
/// Blows on soldiers: how far they carry, how many sound a frame, and how
/// loud each kind is.
const HIT_REACH: f32 = 0.6;
pub const HITS_PER_FRAME: usize = 8;
const PRI_HITS: u8 = 90;

/// The ground is listened to every this many ticks.
const LAND_EVERY: u32 = 10;
/// The ground around the camera is sampled on a grid of this many points
/// along a side, out to [`LAND_REACH`] of the hearing range (at most
/// [`LAND_MAX`] tiles): fine enough that a river a few tiles wide is not
/// stepped over.
const LAND_GRID: i32 = 25;
const LAND_REACH: f32 = 0.35;
const LAND_MAX: f32 = 45.0;
/// How much water or woods in earshot (the weighted share of the ground
/// round the camera) fills the bed: a river across part of the view must
/// be heard, so a small share counts for a lot.
const WATER_FILL: f32 = 5.0;
const WOODS_FILL: f32 = 1.6;
/// Wind: a breeze everywhere, more over open ground, more still on a rise
/// (the camera this many tiles above the ground round it is fully exposed).
const WIND_CALM: f32 = 0.2;
const WIND_OPEN: f32 = 0.35;
const WIND_EXPOSED: f32 = 0.3;
const WIND_RISE: f32 = 6.0;
/// The beds fade with zoom: full close to the ground, a hush at the far end.
const BED_ZOOM_FAR: f32 = 300.0;
const BED_ZOOM_FLOOR: f32 = 0.3;

/// Battle cries: how long one is counted as sounding (they run 1 to 1.6
/// s), and how many may sound at once, so a big battle is a roar and not a
/// wall of noise.
const CRY_TICKS: u32 = 32;
const MAX_CRIES: usize = 4;
/// Ticks before the same regiment is heard to cry the same cry again, by
/// [`Cry`]: a charge, a rout, a rally (a champion's victory is no
/// regiment's, and is cheered once a duel).
const CRY_COOLDOWN: [u32; 4] = [
    10 * TICKS_PER_SECOND,
    8 * TICKS_PER_SECOND,
    8 * TICKS_PER_SECOND,
    0,
];
/// Unit voice lines (a selected or ordered regiment's answer, and the barks of
/// the player's own regiments under attack or breaking): one at a time, so a
/// line has the floor for its longest length and a breath after it.
const VOICE_SLOT: f32 = VOICE_SECONDS + 0.1;
/// Seconds before the same kind of acknowledgement may sound again, so
/// clicking over and over doesn't say the same thing over and over: a
/// selection, then an order.
const ACK_COOLDOWN: [f32; 2] = [2.0, 1.5];
/// Seconds between "under attack" barks of any regiment: a short gap for a
/// regiment out of view (the player should hear of it), a long one for
/// regiments on screen, which the player can see; and between routing barks.
const ATTACKED_GAP_FAR: f32 = 5.0;
const ATTACKED_GAP_NEAR: f32 = 15.0;
const ROUTING_GAP: f32 = 2.5;
/// Ticks before the same regiment barks again, by `[under attack, routing]`.
const BARK_COOLDOWN: [u32; 2] = [20 * TICKS_PER_SECOND, 10 * TICKS_PER_SECOND];
/// How loud the acknowledgements and the barks are (of full, before the
/// Unit voices slider).
const ACK_GAIN: f32 = 0.85;
const BARK_GAIN: f32 = 1.0;
/// A cry carries this much further than the hearing range's one.
const CRY_REACH: f32 = 1.3;
/// A regiment on the march starts its charge cry when it is this close
/// (tiles, centre to centre) to an enemy it is heading for: about a
/// second before the blocks meet.
const CHARGE_LEAD: f32 = 7.0;
/// How far off its heading (cosine) an enemy may be to count as headed for.
const CHARGE_AHEAD: f32 = 0.77;
/// Regiments are checked for a charge every this many ticks.
const CHARGE_SCAN_EVERY: u32 = 2;

// Who is cut off first when all 32 voices are busy.
const PRI_ARROWS: u8 = 70;
const PRI_BLOWS: u8 = 100;
const PRI_CHARGE: u8 = 170;
const PRI_CRY: u8 = 200;
const PRI_MORALE: u8 = 220;
const PRI_VOICE: u8 = 240;
const PRI_UI: u8 = 255;
/// How loud the nearest thunder is, of full, with the volume knob at 1.
const THUNDER_GAIN: f32 = 0.7;

/// How long to wait before the first try to reopen a lost sound output, and
/// the most between tries. The wait doubles after each failure, because
/// probing for a device blocks the frame loop for a moment.
const REOPEN_FIRST: Duration = Duration::from_secs(3);
const REOPEN_MAX: Duration = Duration::from_secs(60);

/// Short clicks for the interface.
#[derive(Clone, Copy, Debug)]
pub enum UiSound {
    Select,
    Move,
    Attack,
    /// A countdown that decides the match is running low.
    Countdown,
    /// A study of yours is done.
    Studied,
}

/// What a regiment type sounds like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice {
    pub faction: gc_ai::Faction,
    /// Whether it charges (rather than only shooting).
    pub charges: bool,
    /// Whether it rides: hooves, not feet.
    pub mounted: bool,
    /// Tiles a second.
    pub speed: f32,
    /// How heavy each of its soldiers is: 1 light, more for the heavier.
    pub mass: f32,
}

/// The battle cries still sounding, by the tick each started on: at most
/// [`MAX_CRIES`] at once.
#[derive(Default)]
struct CryCap {
    starts: Vec<u32>,
}

impl CryCap {
    /// Whether [`MAX_CRIES`] are still sounding at `tick`.
    fn full(&mut self, tick: u32) -> bool {
        self.starts.retain(|&start| tick < start + CRY_TICKS);
        self.starts.len() >= MAX_CRIES
    }

    /// Room for one more cry at `tick`? If so, it is counted.
    fn admit(&mut self, tick: u32) -> bool {
        if self.full(tick) {
            return false;
        }
        self.starts.push(tick);
        true
    }
}

/// The rules for unit voice lines: at most one at a time, and cool-downs so
/// that clicking over and over, or a long fight, doesn't repeat them. Times
/// are seconds on any steady clock.
#[derive(Default)]
struct VoiceGate {
    /// When the line now sounding ends.
    free_at: f32,
    /// When a line of each kind (a [`VoiceLine`] as an index) last sounded;
    /// how long it then keeps quiet depends on the next one (see
    /// [`VoiceGate::gap`]).
    last: [Option<f32>; 4],
    /// Which take of each acknowledgement sounds next: they take turns.
    turn: [u8; 2],
}

impl VoiceGate {
    /// Seconds before `line` may sound again once it has (`far`: the regiment
    /// a bark is about is out of view).
    fn gap(line: VoiceLine, far: bool) -> f32 {
        match line {
            VoiceLine::Select | VoiceLine::Order => ACK_COOLDOWN[line as usize],
            VoiceLine::UnderAttack if far => ATTACKED_GAP_FAR,
            VoiceLine::UnderAttack => ATTACKED_GAP_NEAR,
            VoiceLine::Routing => ROUTING_GAP,
        }
    }

    /// Whether `line` may not sound at `now` whatever it is about: one is
    /// sounding, or `line` was said not long ago (judged by the shortest gap
    /// it can have, so a bark about a regiment out of view may still pass).
    fn closed(&self, line: VoiceLine, now: f32) -> bool {
        now < self.free_at || self.too_soon(line, now, true)
    }

    /// Whether `line` last sounded less than its gap ago.
    fn too_soon(&self, line: VoiceLine, now: f32, far: bool) -> bool {
        self.last[line as usize].is_some_and(|at| now - at < VoiceGate::gap(line, far))
    }

    /// Whether `line` may sound at `now` (`far`: the regiment it is about is
    /// out of view). If so, it is counted as sounding and, for an
    /// acknowledgement, the take to play is returned.
    fn admit(&mut self, line: VoiceLine, now: f32, far: bool) -> Option<u8> {
        if self.closed(line, now) || self.too_soon(line, now, far) {
            return None;
        }
        self.last[line as usize] = Some(now);
        self.free_at = now + VOICE_SLOT;
        Some(match line {
            VoiceLine::Select | VoiceLine::Order => {
                let turn = &mut self.turn[line as usize];
                let take = *turn;
                *turn = 1 - take;
                take
            }
            VoiceLine::UnderAttack | VoiceLine::Routing => 0,
        })
    }

    fn forget(&mut self) {
        *self = VoiceGate::default();
    }
}

/// The Settings sliders, each 0..=100.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volumes {
    pub master: u8,
    pub music: u8,
    pub effects: u8,
    pub voices: u8,
    pub interface: u8,
}

impl Volumes {
    /// The sliders as the player left them in Settings.
    pub fn of_settings(s: &gc_ui::settings::Settings) -> Volumes {
        Volumes {
            master: s.volume_master,
            music: s.volume_music,
            effects: s.volume_effects,
            voices: s.volume_voices,
            interface: s.volume_ui,
        }
    }

    /// What the slider of `bus` does to the sounds on it, 0.0..=1.0.
    fn of(self, bus: Bus) -> f32 {
        slider_gain(match bus {
            Bus::Effects => self.effects,
            Bus::Voices => self.voices,
            Bus::Interface => self.interface,
        })
    }
}

/// What one ambient bed should be doing: how loud, where, how muffled.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct BedMix {
    level: f32,
    pan: f32,
    dull: f32,
}

impl BedMix {
    fn scaled(self, by: f32) -> BedMix {
        BedMix {
            level: self.level * by,
            ..self
        }
    }
}

/// The ambient beds, in [`gc_audio::SoundId::BEDS`] order.
const WIND: usize = 0;
const WATER: usize = 1;
const WOODS: usize = 2;
const BATTLE: usize = 3;
/// The five lands' beds (meadow and valley, forest, fen, highland, waste),
/// one after another.
const LANDS: usize = 4;
const LAND_COUNT: usize = 5;
const RAIN: usize = 9;
const FIRE: usize = 10;
/// The layers over the battle roar (the clashes are [`Layers`]'): rain on
/// armour and the fen's insects.
const RAIN_ARMOUR: usize = 13;
const INSECTS: usize = 14;
/// The fen's slot among the lands' beds (see [`land_slot`]).
const FEN: usize = 2;
/// How loud rain on armour and the fen's insects are at most (of their bed).
const RAIN_ARMOUR_LEVEL: f32 = 0.9;
const INSECT_LEVEL: f32 = 0.9;
/// How far fighting, and rain, quiet the fen's insects.
const INSECT_HUSH_FIGHT: f32 = 0.6;
const INSECT_HUSH_RAIN: f32 = 0.7;

/// The bed that plays `sound`.
fn bed_of(sound: SoundId) -> usize {
    SoundId::BEDS
        .iter()
        .position(|&b| b == sound)
        .expect("a bed")
}

/// How many releases a volley of a regiment of `models` is heard as, one of
/// `volleys` heard loosed in the same tick.
fn releases(models: u16, volleys: usize) -> u16 {
    let share = (RELEASES_A_TICK / volleys.max(1)).max(1);
    let by_size = (models / MEN_A_RELEASE).clamp(RELEASES.0, RELEASES.1);
    by_size.min(share as u16)
}

/// Whether a regiment with `charge` ticks of its charge left hit home in the
/// tick just played. (`braced` spears that turned a charge back are given its
/// weight, but they didn't charge.)
fn hits_home(charge: u16, braced: bool) -> bool {
    // The tick may have counted one off already.
    !braced && charge + 1 >= CHARGE_TICKS
}

/// How late a sound from `distance` tiles off is heard, in seconds.
fn lateness(distance: f32) -> f32 {
    ((distance - DELAY_FROM) / SOUND_SPEED).clamp(0.0, DELAY_MOST)
}

/// Where the path from `from` to `to` comes nearest `focus`: how far along
/// it (0 to 1) and how far off, unless it is at either end or the path is too
/// short to pass over anything.
fn passes(focus: Vec2, from: Vec2, to: Vec2) -> Option<(f32, f32)> {
    let path = to - from;
    let length = path.length_squared();
    if length < 64.0 {
        return None;
    }
    let along = (focus - from).dot(path) / length;
    (0.1..0.9)
        .contains(&along)
        .then(|| (along, (from + path * along - focus).length()))
}

/// The fires in earshot, summed into their bed.
#[derive(Default)]
struct Fires {
    /// Sum of how near each fire is (0 at the edge of earshot, 1 on top).
    near: f32,
    /// The same, weighted by how far to the right each is.
    side: f32,
    /// The same, weighted by how far away each is.
    far: f32,
}

impl Fires {
    /// A fire `distance` tiles off, `side` tiles to the right of the
    /// listener (negative: left), heard out to `radius`.
    fn add(&mut self, distance: f32, side: f32, radius: f32) {
        let near = 1.0 - distance / radius;
        if near > 0.0 {
            self.near += near;
            self.side += near * side;
            self.far += near * (1.0 - near);
        }
    }

    /// What the sum sounds like: louder for more fires, towards the side they
    /// are on, dull when far.
    fn mix(&self, radius: f32) -> BedMix {
        self.summed(radius, FIRE_FILL, FIRE_MAX)
    }

    /// [`mix`](Fires::mix) of anything summed this way, filling by `fill` up
    /// to `most`.
    fn summed(&self, radius: f32, fill: f32, most: f32) -> BedMix {
        if self.near <= 0.0 {
            return BedMix::default();
        }
        BedMix {
            level: (1.0 - (-fill * self.near).exp()).min(most),
            pan: (self.side / self.near / (radius * 0.5)).clamp(-1.0, 1.0),
            dull: FIRE_DULL_MIN + (1.0 - FIRE_DULL_MIN) * self.far / self.near,
        }
    }
}

/// What the ground is at a point, for the beds.
#[derive(Clone, Copy, Debug)]
struct Probe {
    wet: bool,
    wood: bool,
    /// Height above the sea level of the map, in tiles.
    height: f32,
    /// Which land's habitat it is, 0 to [`LAND_COUNT`] (more: none, off the
    /// map).
    land: u8,
}

/// What the ground round the camera sounds like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct LandMix {
    wind: BedMix,
    water: BedMix,
    woods: BedMix,
    /// Each land's habitats, as a share of the ground in earshot.
    lands: [BedMix; LAND_COUNT],
}

/// Which land bed a land is heard as.
fn land_slot(land: gc_map::def::Land) -> u8 {
    use gc_map::def::Land;
    match land {
        Land::Meadow | Land::Valley => 0,
        Land::Forest => 1,
        Land::Fen => 2,
        Land::Highland => 3,
        Land::Waste => 4,
    }
}

/// Wind, water and woods from the ground round `focus`, sampled out to
/// `radius` tiles: each is louder the more of it there is and the nearer it
/// is (weighted by nearness squared), panned towards it. `right` is the
/// camera's right on the ground.
fn land_mix(probe: impl Fn(Vec2) -> Probe, focus: Vec2, right: Vec2, radius: f32) -> LandMix {
    let step = 2.0 * radius / (LAND_GRID - 1) as f32;
    let (mut all, mut wet, mut wood, mut wet_side, mut wood_side, mut height) =
        (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut lands = [0.0f32; LAND_COUNT];
    for iy in 0..LAND_GRID {
        for ix in 0..LAND_GRID {
            let offset = Vec2::new(ix as f32, iy as f32) * step - Vec2::splat(radius);
            let near = 1.0 - offset.length() / radius;
            if near <= 0.0 {
                continue;
            }
            let w = near * near;
            let p = probe(focus + offset);
            let side = offset.dot(right);
            all += w;
            height += w * p.height;
            if let Some(share) = lands.get_mut(usize::from(p.land)) {
                *share += w;
            }
            if p.wet {
                wet += w;
                wet_side += w * side;
            }
            if p.wood {
                wood += w;
                wood_side += w * side;
            }
        }
    }
    if all <= 0.0 {
        return LandMix::default();
    }
    let place = |share: f32, side: f32, fill: f32| {
        let level = (share / all * fill).min(1.0);
        BedMix {
            level,
            pan: if share > 0.0 {
                (side / share / (radius * 0.5)).clamp(-1.0, 1.0)
            } else {
                0.0
            },
            // What there is less of is further away.
            dull: (1.0 - level) * 0.7,
        }
    };
    let water = place(wet, wet_side, WATER_FILL);
    let woods = place(wood, wood_side, WOODS_FILL);
    let exposure = ((probe(focus).height - height / all) / WIND_RISE).clamp(0.0, 1.0);
    let wind = BedMix {
        level: WIND_CALM + WIND_OPEN * (1.0 - woods.level) + WIND_EXPOSED * exposure,
        pan: 0.0,
        dull: 0.1,
    };
    LandMix {
        wind,
        water,
        woods,
        lands: lands.map(|share| BedMix {
            level: share / all * HABITAT_FILL,
            pan: 0.0,
            dull: 0.25,
        }),
    }
}

/// Rain pattering on armour when it rains where there is fighting, and the
/// fen's insects, which fighting and rain quiet. `roar` is the battle bed,
/// `rain` how hard it rains (0 to 1), `fen` the fen bed's share of the
/// ground, and `hush` how much the zoom hushes the ground's beds.
fn weather_layers(roar: BedMix, rain: f32, fen: BedMix, hush: f32) -> [BedMix; 2] {
    let rain = rain.clamp(0.0, 1.0);
    let armour = BedMix {
        level: rain * roar.level.sqrt() * RAIN_ARMOUR_LEVEL,
        dull: roar.dull.max(0.15),
        ..roar
    };
    let insects = BedMix {
        level: fen.level
            * INSECT_LEVEL
            * (1.0 - INSECT_HUSH_FIGHT * roar.level)
            * (1.0 - INSECT_HUSH_RAIN * rain)
            * hush,
        pan: 0.0,
        dull: 0.3,
    };
    [armour, insects]
}

/// How much the beds are heard at this zoom (`distance` of the camera).
fn zoom_hush(distance: f32) -> f32 {
    (1.15 - distance / BED_ZOOM_FAR).clamp(BED_ZOOM_FLOOR, 1.0)
}

/// Steps a bed's level is told in.
const BED_STEPS: f32 = 50.0;

/// The beds as last sent to the mixer, in coarse steps, so a bed that has
/// not changed audibly costs no message.
#[derive(Default)]
struct BedsSent([Option<[i16; 3]>; gc_audio::SoundId::BEDS.len()]);

impl BedsSent {
    /// Whether `mix` differs audibly from what bed `bed` was last set to
    /// (and is noted as sent if so).
    fn changed(&mut self, bed: usize, mix: BedMix) -> bool {
        let q = |v: f32, steps: f32| (v.clamp(-1.0, 1.0) * steps).round() as i16;
        let now = [q(mix.level, BED_STEPS), q(mix.pan, 25.0), q(mix.dull, 25.0)];
        if self.0[bed] == Some(now) {
            return false;
        }
        self.0[bed] = Some(now);
        true
    }

    fn forget(&mut self) {
        self.0 = Default::default();
    }
}

#[derive(Clone, Copy)]
struct Seen {
    handle: RegimentHandle,
    /// Tick before which no further blow is played for it.
    quiet_until: u32,
    /// Ticks before which it is not heard to cry each [`Cry`] again.
    cry_quiet: [u32; 4],
    /// Ticks before which it does not bark again, by [`BARK_COOLDOWN`]'s kinds.
    bark_quiet: [u32; 2],
    /// Tick before which no more of its men are heard dying.
    death_quiet: u32,
    /// Where the player last saw it and what it sounds like.
    last: Option<(Vec2, Voice)>,
    /// What it was at the end of the last tick.
    unit: Option<UnitId>,
}

impl Seen {
    /// Whether this regiment may be heard to cry `kind` at `tick`.
    fn may_cry(&self, kind: Cry, tick: u32) -> bool {
        tick >= self.cry_quiet[kind as usize]
    }

    fn cried(&mut self, kind: Cry, tick: u32) {
        self.cry_quiet[kind as usize] = tick + CRY_COOLDOWN[kind as usize];
    }

    /// [`BARK_COOLDOWN`]'s kind of a bark: under attack or routing.
    fn bark_kind(line: VoiceLine) -> usize {
        usize::from(line == VoiceLine::Routing)
    }

    /// Whether this regiment may be heard to bark `line` at `tick`.
    fn may_bark(&self, line: VoiceLine, tick: u32) -> bool {
        tick >= self.bark_quiet[Seen::bark_kind(line)]
    }

    fn barked(&mut self, line: VoiceLine, tick: u32) {
        let kind = Seen::bark_kind(line);
        self.bark_quiet[kind] = tick + BARK_COOLDOWN[kind];
    }
}

/// How many arrows a volley in the air carries (`Landed` doesn't say), so
/// the loudness of its landing can follow.
type Shots = (VolleyId, u16);

/// What a soldier fights with, for the pitch of the blows he lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weapon {
    Edge,
    /// Spears and pikes.
    Spear,
    /// Big swinging weapons, and the heaviest soldiers.
    Heavy,
}

impl Weapon {
    /// What a unit type fights with, from its stats.
    pub fn of(stats: &gc_sim::UnitStats) -> Weapon {
        Weapon::new(stats.reach, stats.swing_room, stats.mass)
    }

    fn new(reach: bool, swing_room: bool, mass: gc_sim::Mass) -> Weapon {
        if swing_room || mass == gc_sim::Mass::Heavy {
            Weapon::Heavy
        } else if reach {
            Weapon::Spear
        } else {
            Weapon::Edge
        }
    }
}

/// A steady pseudo-random number from 0 to 1 for a point, so the same blow
/// always gets the same pitch but no two neighbours do.
fn hash01(p: Vec2) -> f32 {
    let h = (p.x * 127.1 + p.y * 311.7).sin() * 43_758.545;
    h - h.floor()
}

/// What rain, fog and snow do to the sound, from the weather on screen and
/// how much of it there is (0 to 1): how hard it rains, and how much the air
/// muffles.
pub fn air_of(weather: gc_render::Weather, strength: f32) -> (f32, f32) {
    use gc_render::Weather;
    let s = strength.clamp(0.0, 1.0);
    match weather {
        Weather::Clear => (0.0, 0.0),
        Weather::Rain => (s, 0.0),
        Weather::Snow => (0.0, SNOW_MUFFLE * s),
        Weather::Fog => (0.0, FOG_MUFFLE * s),
    }
}

pub struct Sounds {
    audio: Audio,
    seen: Vec<Option<Seen>>,
    flights: Vec<Shots>,
    focus: Vec2,
    right: Vec2,
    hearing: f32,
    last_intensity: u8,
    muted: bool,
    music_on: bool,
    /// The volume sliders from Settings.
    volumes: Volumes,
    /// The rules for unit voice lines, and the clock they run on.
    voice: VoiceGate,
    clock: f64,
    /// The music theme asked for (see [`SoundId::theme`]).
    theme: u8,
    /// The battle cries still sounding.
    cries: CryCap,
    /// The duel (by the tick it was called) whose winner has been cheered.
    duel_cried: Option<u32>,
    /// True while `observe` only records what it sees: no sound plays.
    hushed: bool,
    /// The ambient beds as last sent, and the ground's three (wind, water,
    /// woods) as last heard, kept between the slower ground listens.
    beds: BedsSent,
    land: LandMix,
    /// The tick the ground was last listened to.
    land_at: Option<u32>,
    /// The map of the match, for its habitats.
    map: Option<std::sync::Arc<gc_map::Map>>,
    /// The fires' crackle as last heard, kept between listens.
    fire: BedMix,
    /// What the sky is doing (see [`Sounds::sky`]): how hard it rains, how
    /// hard the wind blows (tiles a second) and how much the air muffles.
    rain: f32,
    gale: f32,
    muffle: f32,
    /// The tick a tile last caught fire, heard.
    kindled_at: Option<u32>,
    /// The rumble of the last charge to hit home, dying away.
    crash: f32,
    /// The tick arrows were last heard going over.
    passed_at: Option<u32>,
    /// How much the zoom hushes what is near the ground, this tick.
    hush: f32,
    /// Whether the last tick was heard (see [`Sounds::observe`]).
    heard: bool,
    /// Whether the battle stands still (see [`Sounds::set_paused`]).
    paused: bool,
    /// False while no match is on screen (the menu is up): the beds are off.
    live: bool,
    /// The last tick observed, and how light it was (0 night to 1 day).
    tick: u32,
    light: f32,
    /// The men's own sounds, and the place the camera is over.
    men: Men,
    place: Place,
    /// Trees heard felled: the axe's, then the crash's.
    felling: [Limiter; 2],
    /// Steps and swings of the hero held in first person.
    steps: Cell<u32>,
    swings: Cell<u32>,
    /// When the output may next be reopened, and how long to wait after
    /// that if it fails again. Kept after a success, so a stream that dies
    /// again at once still waits.
    reopen: Option<(Instant, Duration)>,
}

fn forget_match(
    seen: &mut [Option<Seen>],
    flights: &mut Vec<Shots>,
    cries: &mut CryCap,
    duel_cried: &mut Option<u32>,
) {
    seen.fill(None);
    flights.clear();
    cries.starts.clear();
    *duel_cried = None;
}

/// Whether a regiment at `at` marching along `heading` (a unit vector) is
/// close enough on a foe at `foe`, and facing it, to start its charge cry.
fn closing_on(at: Vec2, heading: Vec2, foe: Vec2) -> bool {
    let offset = foe - at;
    let d2 = offset.length_squared();
    let ahead = offset.dot(heading);
    // Squared, so no square root for the many far away.
    d2 > 1e-4
        && d2 < CHARGE_LEAD * CHARGE_LEAD
        && ahead >= 0.0
        && ahead * ahead >= CHARGE_AHEAD * CHARGE_AHEAD * d2
}

/// The sound for a holding changing hands, and how loud: the falling call
/// when the viewer's side (`ours`: the viewer and its allies) lost it, the
/// rising one when it took it, and the rising one softer for other sides'.
fn holding_cue(
    ours: impl Fn(PlayerId) -> bool,
    by: PlayerId,
    from: Option<PlayerId>,
) -> (SoundId, f32) {
    if from.is_some_and(&ours) && !ours(by) {
        (SoundId::HoldingLost, 0.85)
    } else if ours(by) {
        (SoundId::HoldingTaken, 0.85)
    } else {
        (SoundId::HoldingTaken, 0.6)
    }
}

/// A Settings slider (0..=100) as a volume, 0.0..=1.0.
fn slider_gain(slider: u8) -> f32 {
    f32::from(slider.min(100)) / 100.0
}

/// The master and music volumes to send to the mixer: the sliders, with M
/// (mute) silencing everything and N (music off) the music alone.
fn levels(master: u8, music: u8, muted: bool, music_on: bool) -> (f32, f32) {
    (
        if muted { 0.0 } else { slider_gain(master) },
        if music_on { slider_gain(music) } else { 0.0 },
    )
}

/// Open the default output with the embedded sound bank.
/// `GC_SOUND_LOG=PATH` (a dev knob, for films) writes the mixer's commands to
/// PATH instead of playing them; see [`Audio::log`].
fn open_audio() -> Result<Audio, gc_audio::AudioError> {
    if let Ok(path) = std::env::var("GC_SOUND_LOG") {
        return Audio::log(&path).map_err(|e| gc_audio::AudioError::Device(e.to_string()));
    }
    let audio = Audio::start(sound_bank()?)?;
    std::thread::spawn(|| warm(gc_art::recorded_sounds()));
    Ok(audio)
}

/// Read a byte of every page of `bytes`, so that the mixer, which has no time
/// to wait for a disk, finds them in memory.
fn warm(bytes: &[u8]) {
    for b in bytes.iter().step_by(4096) {
        std::hint::black_box(*b);
    }
}

/// Every sound of the game: the real recordings, and under them the
/// synthesised sounds nothing was recorded for.
fn sound_bank() -> Result<Bank<'static>, gc_audio::BankError> {
    let made = Bank::parse(gc_art::sounds())?;
    Ok(Bank::parse(gc_art::recorded_sounds())?.over(made))
}

impl Sounds {
    /// Open the sound card and start the music, at the sliders' settings. None (with a note on stderr) if there
    /// is no usable output; the game then runs silently.
    pub fn start(regiment_capacity: usize, volumes: Volumes) -> Option<Sounds> {
        match open_audio() {
            Ok(audio) => {
                logln!(
                    "audio: {} at {} Hz",
                    audio.device_name(),
                    audio.sample_rate()
                );
                let sounds = Sounds {
                    audio,
                    seen: vec![None; regiment_capacity],
                    flights: Vec::with_capacity(256),
                    focus: Vec2::ZERO,
                    right: Vec2::X,
                    hearing: HEAR_BASE,
                    last_intensity: 0,
                    muted: false,
                    music_on: true,
                    volumes,
                    voice: VoiceGate::default(),
                    clock: 0.0,
                    theme: SoundId::MENU_THEME,
                    cries: CryCap::default(),
                    duel_cried: None,
                    hushed: false,
                    beds: BedsSent::default(),
                    land: LandMix::default(),
                    land_at: None,
                    map: None,
                    fire: BedMix::default(),
                    rain: 0.0,
                    gale: 0.0,
                    muffle: 0.0,
                    kindled_at: None,
                    crash: 0.0,
                    passed_at: None,
                    hush: 1.0,
                    heard: true,
                    paused: false,
                    live: true,
                    tick: 0,
                    light: 1.0,
                    men: Men::default(),
                    place: Place::default(),
                    felling: [Limiter::default(); 2],
                    steps: Cell::new(0),
                    swings: Cell::new(0),
                    reopen: None,
                };
                sounds.apply_state();
                Some(sounds)
            }
            Err(e) => {
                logln!("audio off: {e}");
                None
            }
        }
    }

    /// A new match is starting: forget the last one. A fresh world reissues
    /// the same regiment handles, so a leftover cool-down would mute the new
    /// match's blows, and volleys still in the air will never land.
    pub fn new_match(&mut self, map: std::sync::Arc<gc_map::Map>) {
        self.map = Some(map);
        forget_match(
            &mut self.seen,
            &mut self.flights,
            &mut self.cries,
            &mut self.duel_cried,
        );
        self.land = LandMix::default();
        self.land_at = None;
        self.fire = BedMix::default();
        self.kindled_at = None;
        self.passed_at = None;
        self.men = Men::default();
        self.place = Place::default();
        self.felling = [Limiter::default(); 2];
        self.voice.forget();
        self.silence();
    }

    /// Fade every bed out (and forget it was ever sent, so it comes back),
    /// and let nothing still on its way be heard.
    fn silence(&mut self) {
        self.audio.drop_waiting();
        self.crash = 0.0;
        for bed in 0..gc_audio::SoundId::BEDS.len() {
            self.audio.set_bed(bed, 0.0, 0.0, 0.0);
        }
        self.beds.forget();
    }

    /// Set a bed, unless it is already (about) what it was last set to.
    fn set_bed(&mut self, bed: usize, mix: BedMix) {
        // A level too small to be a step is silence, so the bed really stops.
        let mix = if mix.level < 0.5 / BED_STEPS {
            BedMix { level: 0.0, ..mix }
        } else {
            mix
        };
        if self.beds.changed(bed, mix) {
            self.audio.set_bed(bed, mix.level, mix.pan, mix.dull);
        }
    }

    /// The sky this frame: `rain` (0 to 1), `gale` (the wind, tiles a
    /// second), and fog or snow in the air muffling everything by `muffle`
    /// (see [`air_of`]).
    pub fn sky(&mut self, rain: f32, gale: f32, muffle: f32) {
        (self.rain, self.gale, self.muffle) = (rain, gale, muffle);
    }

    /// A frame, `gap` after the last one, is about to be drawn. A film's
    /// frames are further apart on the wall than in the film, so the voices
    /// (and a log) go by this clock.
    pub fn tick_clock(&mut self, gap: Duration) {
        self.clock += gap.as_secs_f64();
        self.audio.set_log_time(self.clock);
    }

    /// Whether a match is on screen. Called once a frame: the beds are
    /// faded out while the menu is up and come back with the next tick.
    pub fn set_live(&mut self, live: bool) {
        if self.live && !live {
            self.silence();
        }
        self.live = live;
    }

    /// Whether the battle stands still: paused, or a replay being wound on.
    /// Called once a frame: the battle's beds stop with the men and come back
    /// with the next tick, and what was still on its way is not heard.
    pub fn set_paused(&mut self, paused: bool) {
        if paused && !self.paused {
            self.audio.drop_waiting();
            self.crash = 0.0;
            for (sound, _) in Layers::default().beds() {
                self.set_bed(bed_of(sound), BedMix::default());
            }
            self.set_bed(RAIN_ARMOUR, BedMix::default());
        }
        self.paused = paused;
    }

    /// Tell a freshly opened output what the player has set: mute, music
    /// on or off, and how much of the battle layer is playing.
    fn apply_state(&self) {
        let (master, music) = levels(
            self.volumes.master,
            self.volumes.music,
            self.muted,
            self.music_on,
        );
        self.audio.set_master_volume(master);
        for bus in Bus::ALL {
            self.audio.set_bus_volume(bus, self.volumes.of(bus));
        }
        self.audio.set_music_theme(self.theme);
        self.audio.set_music_volume(music);
        self.audio
            .set_music_intensity(f32::from(self.last_intensity) / INTENSITY_STEPS);
    }

    /// If the sound card went away (headphones unplugged), open the default
    /// one again, waiting longer after each failed try, keeping the player's
    /// mute and music settings. Call once a frame.
    pub fn reopen_if_lost(&mut self) {
        if !self.audio.stream_lost() {
            return;
        }
        let (at, wait) = self
            .reopen
            .unwrap_or_else(|| (Instant::now(), REOPEN_FIRST));
        if Instant::now() < at {
            return;
        }
        logln!("audio: the output was lost, trying to reopen it");
        match open_audio() {
            Ok(audio) => {
                logln!(
                    "audio: reopened {} at {} Hz",
                    audio.device_name(),
                    audio.sample_rate()
                );
                self.audio = audio;
                // The new output knows none of the beds, nor the place.
                self.beds.forget();
                self.place.resend();
                self.apply_state();
                // A stream that dies again at once waits too, instead of
                // being rebuilt every frame.
                self.reopen = Some((Instant::now() + REOPEN_FIRST, REOPEN_FIRST));
            }
            Err(e) => {
                logln!("audio: could not reopen it ({e}); trying again in {wait:?}");
                self.reopen = Some((Instant::now() + wait, (wait * 2).min(REOPEN_MAX)));
            }
        }
    }

    /// Call after every simulation tick. `heard` is false while a rejoining
    /// player replays the match: the tick is still remembered, so nothing
    /// bursts out when play catches up, but it makes no noise. `shown` says
    /// whether the player can see a regiment: one they can't gives nothing
    /// away, though its state is still remembered for when it is revealed.
    /// `sees` says whether the player's side sees a spot: volleys that come
    /// down in the fog land unheard.
    /// `voice` says what a regiment type sounds like (None for a type it
    /// doesn't know: it makes no cries). `known` says whether the player
    /// has seen a building: an unseen tower shoots and tolls unheard.
    /// `around` fills in the buildings the viewer knows of, asked only when
    /// the ground is listened to.
    /// `viewer` is the side the player commands: its regiments bark when
    /// attacked or broken, unless `barks` is off (watching a replay: nobody
    /// is commanding).
    #[allow(clippy::too_many_arguments)]
    pub fn observe(
        &mut self,
        world: &World,
        listener: Listener,
        heard: bool,
        (viewer, barks): (PlayerId, bool),
        shown: impl Fn(RegimentHandle) -> bool,
        known: impl Fn(StructureHandle) -> bool,
        sees: impl Fn(Vec2) -> bool,
        voice: impl Fn(UnitId) -> Option<Voice>,
        mut around: impl FnMut(&mut Vec<Site>),
    ) {
        self.focus = listener.position;
        self.right = listener.right;
        self.hearing = HEAR_BASE + listener.distance * HEAR_PER_ZOOM;
        let tick = world.tick_count();
        self.tick = tick;
        self.light = f32::from(world.daylight().light()) / 1000.0;

        if self.heard && !heard {
            self.audio.drop_waiting();
        }
        self.heard = heard;
        self.hush = zoom_hush(listener.distance);
        self.crash *= CRASH_FADE;
        self.volleys(world, heard, &shown, &known, &sees);
        let now = self.clock as f32;
        self.regiments_told(world, heard, barks, (viewer, now), &shown, &voice);
        self.charges(world, heard, &shown, &voice);
        self.deeds(world, heard, (viewer, barks), &shown, &sees, &voice);
        self.duel(world, heard, &shown, &voice);
        self.siege_told(world, heard, viewer);

        let mut battle = Battle::default();
        for r in world.regiments.iter() {
            let i = r.handle.index as usize;
            let at = from_fx_vec(r.position);
            let in_sight = shown(r.handle);
            self.hushed = !heard || !in_sight;
            let v = voice(r.unit);
            let seen = self.seen_mut(r.handle);
            let quiet_until = seen.quiet_until;
            // For when it is gone: only what the player saw is remembered.
            seen.unit = Some(r.unit);
            seen.last = v.filter(|_| in_sight).map(|v| (at, v));
            // Even a regiment losing nobody is heard now and then.
            if r.engaged
                && tick >= quiet_until
                && (tick + i as u32 * 7).is_multiple_of(AMBIENT_EVERY)
            {
                self.play_at(SoundId::Clash, at, 0.4, 1.0, PRI_BLOWS);
            }
            // What the player can't see makes no part of any bed.
            if self.hushed {
                continue;
            }
            let offset = at - self.focus;
            let doing = Doing {
                models: r.models,
                engaged: r.engaged,
                routing: r.morale.broken(),
                marching: !r.still,
                charging: r.charge > 0 && !r.braced,
            };
            if doing.charging && v.is_some_and(|v| v.mounted) {
                self.charging_horses(tick, r.handle.index, at);
            }
            battle.add(
                doing,
                v,
                offset.length(),
                offset.dot(self.right),
                self.hearing,
            );
        }
        self.hushed = false;
        self.beds_told(world, heard, &battle, &mut around, &sees);
        if heard && self.live && !self.paused {
            self.calls(tick, battle.fighting());
        }

        let intensity = scape::loudness(battle.fighting(), scape::MUSIC_FLOOR_DB);
        let byte = (intensity * INTENSITY_STEPS).round() as u8;
        if byte != self.last_intensity {
            self.last_intensity = byte;
            self.audio.set_music_intensity(intensity);
        }
    }

    /// The beds for this tick: the battle's layers (`battle`, from the
    /// regiments the player can see) and, every [`LAND_EVERY`] ticks,
    /// the wind, water, woods and habitats of the ground around the camera
    /// and the crackle of the fires. The sky sets the rain and the wind's
    /// strength, and a flood the water's. Off while a rejoining player
    /// catches up or no match is on screen.
    fn beds_told(
        &mut self,
        world: &World,
        heard: bool,
        battle: &Battle,
        around: &mut impl FnMut(&mut Vec<Site>),
        sees: &impl Fn(Vec2) -> bool,
    ) {
        let still = Battle::default();
        let battle = if self.paused { &still } else { battle };
        let tick = world.tick_count();
        let on = heard && self.live;
        // The ground is not scanned while the beds are off.
        if on
            && self
                .land_at
                .is_none_or(|at| tick.wrapping_sub(at) >= LAND_EVERY)
        {
            self.land_at = Some(tick);
            self.listen(world);
            self.listen_around(world, around, sees);
        }
        let hush = self.hush;
        let land = self.land;
        let wind_gain = WIND_LULL + WIND_GUST * (self.gale / GALE).min(1.0);
        let water = if world.flood().closed() {
            land.water.scaled(FLOOD_SURGE)
        } else {
            land.water
        };
        let rain = BedMix {
            level: self.rain * RAIN_LEVEL * (1.0 + 0.25 * land.woods.level),
            pan: 0.0,
            dull: 0.1,
        };
        let mut beds = [BedMix::default(); gc_audio::SoundId::BEDS.len()];
        beds[WIND] = land.wind.scaled(wind_gain * (1.0 + 0.3 * self.rain));
        beds[WATER] = water;
        beds[WOODS] = land.woods;
        beds[LANDS..LANDS + LAND_COUNT].copy_from_slice(&land.lands);
        beds[RAIN] = rain;
        beds[FIRE] = self.fire;
        self.place_beds(&mut beds, battle.fighting());
        for mix in &mut beds {
            *mix = mix.scaled(hush);
        }
        // The battle is not hushed with the ground: see [`Battle::beds`].
        for (sound, mix) in battle.beds(self.crash, hush) {
            beds[bed_of(sound)] = mix;
        }
        let [armour, insects] = weather_layers(beds[BATTLE], self.rain, land.lands[FEN], hush);
        beds[RAIN_ARMOUR] = armour;
        beds[INSECTS] = insects;
        for (bed, mix) in beds.into_iter().enumerate() {
            let mix = BedMix {
                level: mix.level.min(1.0),
                dull: (mix.dull + self.muffle).min(1.0),
                ..mix
            };
            self.set_bed(bed, if on { mix } else { BedMix::default() });
        }
    }

    /// Listen to the ground round the camera, and to the fires.
    fn listen(&mut self, world: &World) {
        let terrain = world.terrain();
        let map = self.map.as_deref();
        let radius = (self.hearing * LAND_REACH).min(LAND_MAX);
        self.land = land_mix(
            |p| {
                let at = crate::fx_vec(p);
                Probe {
                    wet: terrain.wet(at),
                    wood: terrain.cover(at) == gc_sim::Cover::Wood,
                    height: terrain.height(at) as f32 / gc_sim::terrain::HEIGHT_UNITS as f32,
                    land: map
                        .and_then(|m| crate::ambient::insects::habitat_at(m, p))
                        .map_or(u8::MAX, |h| land_slot(h.land())),
                }
            },
            self.focus,
            self.right,
            radius,
        );
        let reach = self.hearing;
        let mut fires = Fires::default();
        for burn in world.fires() {
            let at = Vec2::new(burn.x as f32 + 0.5, burn.y as f32 + 0.5);
            let offset = at - self.focus;
            fires.add(offset.length(), offset.dot(self.right), reach);
        }
        self.fire = fires.mix(reach);
    }

    /// The slot noting `handle`'s cool-down: a new one when a regiment has
    /// taken the slot of another.
    fn seen_mut(&mut self, handle: RegimentHandle) -> &mut Seen {
        Sounds::seen_slot(&mut self.seen, handle)
    }

    /// [`seen_mut`](Sounds::seen_mut) on the slots alone, for when the rest
    /// of `self` is in use.
    fn seen_slot(seen: &mut [Option<Seen>], handle: RegimentHandle) -> &mut Seen {
        let slot = &mut seen[handle.index as usize];
        if slot.is_none_or(|s| s.handle != handle) {
            *slot = Some(Seen {
                handle,
                quiet_until: 0,
                cry_quiet: [0; 4],
                bark_quiet: [0; 2],
                death_quiet: 0,
                last: None,
                unit: None,
            });
        }
        slot.as_mut().expect("just filled")
    }

    /// What the tick did to regiments: first contact charges, wavering,
    /// routing and rallying horns, and blows (heard at most once in
    /// [`BLOW_COOLDOWN`] ticks from a regiment). A regiment that is gone (it
    /// was wiped out) makes no sound.
    fn regiments_told(
        &mut self,
        world: &World,
        heard: bool,
        barks: bool,
        (viewer, now): (PlayerId, f32),
        shown: &impl Fn(RegimentHandle) -> bool,
        voice: &impl Fn(UnitId) -> Option<Voice>,
    ) {
        let tick = world.tick_count();
        let barking = heard && barks;
        for e in world.events() {
            match *e {
                Event::Contact { regiment, foe } => {
                    // The one met was attacked (a charge, or a flank). Both
                    // sides get a Contact, so the player's regiment barks
                    // only when the foe came charging and it did not.
                    if let Some(r) = world.regiments.get(regiment) {
                        if barking
                            && r.owner == viewer
                            && r.charge == 0
                            && world
                                .regiments
                                .get(foe)
                                .is_some_and(|f| f.owner != viewer && f.charge > 0)
                        {
                            self.bark(
                                world,
                                regiment,
                                VoiceLine::UnderAttack,
                                (viewer, now),
                                voice,
                            );
                        }
                        self.hushed = !heard || !shown(regiment);
                        let at = from_fx_vec(r.position);
                        self.play_at(SoundId::Charge, at, 1.0, 1.4, PRI_CHARGE);
                        // A charge hitting home crashes, as loud as the mass
                        // that met, of what the player sees. Two chargers
                        // meeting crash once.
                        let other = world.regiments.get(foe).filter(|_| shown(foe));
                        let twin = other.is_some_and(|f| {
                            hits_home(f.charge, f.braced) && foe.index < regiment.index
                        });
                        if hits_home(r.charge, r.braced) && !twin {
                            let mass = [Some(r), other].into_iter().flatten().map(|r| {
                                f32::from(r.models) * voice(r.unit).map_or(1.0, |v| v.mass)
                            });
                            self.line_crash(at, mass.sum());
                        }
                        // Hitting home at speed: a charge, whose cry usually
                        // began as the blocks closed (see `charges`).
                        // (Braced spears that turned a charge back are
                        // given its weight, but they didn't charge.)
                        if r.charge > 0
                            && !r.braced
                            && let Some(v) = voice(r.unit)
                        {
                            self.cry(tick, Some(regiment), v, Cry::Charge, at);
                        }
                    }
                }
                Event::Morale { regiment, from, to } => {
                    if let Some(r) = world.regiments.get(regiment) {
                        self.hushed = !heard || !shown(regiment);
                        let at = from_fx_vec(r.position);
                        self.morale_change(from, to, at);
                        if let Some(v) = voice(r.unit) {
                            match (from, to) {
                                // Breaking, the first time (routing) or the
                                // second (shattered).
                                (_, MoraleState::Routing)
                                | (
                                    MoraleState::Steady | MoraleState::Wavering,
                                    MoraleState::Shattered,
                                ) => {
                                    self.cry(tick, Some(regiment), v, Cry::Rout, at);
                                    if barking {
                                        self.bark(
                                            world,
                                            regiment,
                                            VoiceLine::Routing,
                                            (viewer, now),
                                            voice,
                                        );
                                    }
                                }
                                (MoraleState::Routing, to) if !to.broken() => {
                                    self.cry(tick, Some(regiment), v, Cry::Rally, at);
                                }
                                _ => {}
                            }
                        }
                    }
                }
                Event::Losses { regiment, lost } => {
                    self.losses(world, regiment, lost, heard, shown, voice);
                    if barking && lost > 0 {
                        self.bark(
                            world,
                            regiment,
                            VoiceLine::UnderAttack,
                            (viewer, now),
                            voice,
                        );
                    }
                    let Some(r) = world.regiments.get(regiment).filter(|r| r.engaged) else {
                        continue;
                    };
                    let seen = self.seen_mut(regiment);
                    if tick < seen.quiet_until {
                        continue;
                    }
                    seen.quiet_until = tick + BLOW_COOLDOWN;
                    self.hushed = !heard || !shown(regiment);
                    let gain = 0.55 + 0.15 * f32::from(lost).min(3.0);
                    self.play_at(
                        SoundId::Clash,
                        from_fx_vec(r.position),
                        gain,
                        1.0,
                        PRI_BLOWS,
                    );
                }
                Event::Kindled { x, y } => {
                    // A tile catching is heard where it burns, a few at a
                    // time.
                    let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    if heard
                        && self.in_earshot(at, 1.0)
                        && self
                            .kindled_at
                            .is_none_or(|last| tick.wrapping_sub(last) >= KINDLE_EVERY)
                    {
                        self.kindled_at = Some(tick);
                        self.hushed = false;
                        self.play_at(SoundId::Kindle, at, 0.7, 1.0, PRI_MORALE);
                    }
                }
                _ => {}
            }
        }
        self.hushed = false;
    }

    /// A regiment's shout: its faction's cry for `kind`, placed at `at`,
    /// unless it is out of earshot or unseen, the same regiment was heard
    /// to cry the same thing not long ago (`regiment`: none for a cry that
    /// is no one regiment's, such as a champion's), or [`MAX_CRIES`] are
    /// already sounding. Returns whether it was played. `hushed` must say
    /// whether the shouter is unheard.
    fn cry(
        &mut self,
        tick: u32,
        regiment: Option<RegimentHandle>,
        voice: Voice,
        kind: Cry,
        at: Vec2,
    ) -> bool {
        if self.hushed || !self.in_earshot(at, CRY_REACH) {
            return false;
        }
        if let Some(h) = regiment
            && !self.seen_mut(h).may_cry(kind, tick)
        {
            return false;
        }
        if !self.cries.admit(tick) {
            return false;
        }
        if let Some(h) = regiment {
            self.seen_mut(h).cried(kind, tick);
        }
        let gain = match kind {
            Cry::Charge => 0.9,
            Cry::Rout | Cry::Rally => 0.8,
            Cry::Victory => 1.0,
        };
        self.play_at_speed(
            SoundId::cry(voice.faction.index() as u8, kind),
            at,
            gain,
            CRY_REACH,
            PRI_CRY,
            1.0,
        );
        true
    }

    /// A regiment on the march that is closing on an enemy it is facing
    /// starts its charge cry a moment before the blocks meet (the events
    /// only tell of the contact itself). A regiment that shouts then is not
    /// heard again at contact: see [`CRY_COOLDOWN`].
    fn charges(
        &mut self,
        world: &World,
        heard: bool,
        shown: &impl Fn(RegimentHandle) -> bool,
        voice: &impl Fn(UnitId) -> Option<Voice>,
    ) {
        let tick = world.tick_count();
        // Nothing a cry could come of: not heard, between scans, or as many
        // cries as may sound already sounding.
        if !heard || !tick.is_multiple_of(CHARGE_SCAN_EVERY) || self.cries.full(tick) {
            return;
        }
        // Who could be charged, gathered once, on the first regiment that
        // might charge.
        let mut foes: Option<Vec<(Vec2, PlayerId)>> = None;
        for r in world.regiments.iter() {
            if !r.moving
                || r.engaged
                || r.falling_back
                || r.morale.broken()
                || !r.formation.can_charge()
            {
                continue;
            }
            let Some(v) = voice(r.unit).filter(|v| v.charges) else {
                continue;
            };
            let at = from_fx_vec(r.position);
            // Only a regiment near the camera, seen, and not just heard to
            // charge is worth the search.
            if !self.in_earshot(at, CRY_REACH)
                || !shown(r.handle)
                || !self.seen_mut(r.handle).may_cry(Cry::Charge, tick)
            {
                continue;
            }
            let foes = foes.get_or_insert_with(|| {
                world
                    .regiments
                    .iter()
                    // Only foes the player can see, so a cry gives none away.
                    .filter(|q| !q.morale.broken() && shown(q.handle))
                    .map(|q| (from_fx_vec(q.position), q.owner))
                    .collect()
            });
            let heading = from_fx_vec(r.facing.to_vec());
            let closing = foes
                .iter()
                .any(|&(foe, owner)| closing_on(at, heading, foe) && world.hostile(r.owner, owner));
            if closing
                && self.cry(tick, Some(r.handle), v, Cry::Charge, at)
                && self.cries.full(tick)
            {
                break;
            }
        }
    }

    /// The winner of the champions' duel has his regiment's side roar, once,
    /// where the duel was fought.
    fn duel(
        &mut self,
        world: &World,
        heard: bool,
        shown: &impl Fn(RegimentHandle) -> bool,
        voice: &impl Fn(UnitId) -> Option<Voice>,
    ) {
        let tick = world.tick_count();
        let Some(c) = world.challenge() else {
            return;
        };
        let Outcome::Killed { winner } = c.outcome(tick) else {
            return;
        };
        if self.duel_cried == Some(c.called) {
            return;
        }
        let champion = c.champions[usize::from(winner)];
        if let Some(v) = world.regiments.get(champion).and_then(|r| voice(r.unit)) {
            self.hushed = !heard || !shown(champion);
            // Marked cheered only once heard, so a camera that comes near
            // in time (or a cap that frees) still gets it.
            if self.cry(tick, None, v, Cry::Victory, from_fx_vec(c.spot)) {
                self.duel_cried = Some(c.called);
            }
            self.hushed = false;
        }
    }

    /// The Siege's news, heard: a horn call when a holding changes hands (the
    /// falling one when the viewer's side loses it), a beacon catching, and
    /// the relief army's horns from the edge it comes in at. None while a
    /// rejoining player catches up.
    fn siege_told(&mut self, world: &World, heard: bool, viewer: PlayerId) {
        if !heard {
            return;
        }
        for e in world.events() {
            match *e {
                Event::HoldingTaken { by, from, .. } => {
                    let (sound, gain) = holding_cue(|p| !world.hostile(viewer, p), by, from);
                    self.emit(sound, gain, 0.0, PRI_MORALE, 0.0, 1.0, 0.0);
                }
                Event::BeaconLit { .. } => {
                    self.emit(SoundId::BeaconLit, 0.8, 0.0, PRI_MORALE, 0.0, 1.0, 0.0);
                }
                Event::ReliefCame {
                    beacon, regiments, ..
                } if regiments > 0 => {
                    let from = world
                        .siege_beacons()
                        .get(usize::from(beacon))
                        .map(|b| from_fx_vec(b.setup.from));
                    self.relief_horns(from);
                }
                _ => {}
            }
        }
    }

    /// The relief army's horns, from `from` (the edge it arrives at) if
    /// known: panned towards it and duller the further the camera is, but
    /// never out of earshot, since they answer across the whole field.
    fn relief_horns(&self, from: Option<Vec2>) {
        let (pan, far) = from.map_or((0.0, 0.0), |at| {
            let offset = at - self.focus;
            (
                (offset.dot(self.right) / (self.hearing * 2.0)).clamp(-1.0, 1.0),
                (offset.length() / (self.hearing * 4.0)).clamp(0.0, 1.0),
            )
        });
        self.emit(
            SoundId::ReliefHorns,
            1.0 - 0.5 * far,
            pan,
            PRI_MORALE,
            0.5 * far,
            1.0,
            0.0,
        );
    }

    /// A volley loosed this tick sounds a twang, if its shooter can be seen
    /// (archers loose from the middle of their ranks); one that came down
    /// sounds its impact, louder for more arrows, wherever it fell.
    fn volleys(
        &mut self,
        world: &World,
        heard: bool,
        shown: &impl Fn(RegimentHandle) -> bool,
        known: &impl Fn(StructureHandle) -> bool,
        sees: &impl Fn(Vec2) -> bool,
    ) {
        let unheard = |shooter: Shooter| {
            !heard
                || match shooter {
                    Shooter::Regiment(h) => !shown(h),
                    Shooter::Tower(t) => !known(t),
                }
        };
        let loosed = (world.events().iter())
            .filter(|e| matches!(e, Event::Loosed { shooter, .. } if !unheard(*shooter)))
            .count();
        for e in world.events() {
            match *e {
                Event::Loosed {
                    volley, shooter, ..
                } => {
                    let flying = world.volleys().find(|v| v.id == volley);
                    let kind = flying.map_or(TowerShot::Arrows, |v| v.kind);
                    self.flights.push((volley, flying.map_or(0, |v| v.shots)));
                    let regiment = shooter.regiment();
                    self.hushed = unheard(shooter);
                    let from = flying.map(|v| from_fx_vec(v.from)).or_else(|| {
                        regiment
                            .and_then(|h| world.regiments.get(h))
                            .map(|r| from_fx_vec(r.position))
                    });
                    if let Some(from) = from {
                        // A tower's bolt or blast is loosed with the siege
                        // engines' heavy launch, a blast lower and louder.
                        match kind {
                            TowerShot::Arrows => {
                                let models = regiment
                                    .and_then(|h| world.regiments.get(h))
                                    .map_or(0, |r| r.models);
                                self.release(from, releases(models, loosed));
                            }
                            TowerShot::Bolt => {
                                self.play_at_speed(
                                    SoundId::SiegeLaunch,
                                    from,
                                    0.7,
                                    1.2,
                                    PRI_ARROWS,
                                    1.3,
                                );
                            }
                            TowerShot::Blast => {
                                self.play_at_speed(
                                    SoundId::SiegeLaunch,
                                    from,
                                    0.9,
                                    1.3,
                                    PRI_ARROWS,
                                    0.85,
                                );
                            }
                        }
                    }
                    if let Some(v) = flying.filter(|_| kind == TowerShot::Arrows) {
                        let flight = v.impact_tick.saturating_sub(v.launch_tick) as f32
                            / TICKS_PER_SECOND as f32;
                        self.arrows_over(
                            world.tick_count(),
                            (from_fx_vec(v.from), from_fx_vec(v.aim)),
                            flight,
                            sees,
                        );
                    }
                }
                // A Bell Tower's bell, heard far off.
                Event::Tolled { structure } => {
                    let Some(st) = world.structures().and_then(|s| s.get(structure)) else {
                        continue;
                    };
                    self.hushed = !heard || !known(structure);
                    let at = crate::buildings::centre_of(st.tile, st.width, st.depth);
                    self.play_at(SoundId::Toll, at, 1.0, 1.5, PRI_MORALE);
                }
                // A shout is the regiment's own battle cry; a man-eater's
                // bite a heavy blow, low.
                Event::Tricked { regiment, trick } => {
                    let Some(r) = world.regiments.get(regiment) else {
                        continue;
                    };
                    self.hushed = !heard || !shown(regiment);
                    let at = from_fx_vec(r.position);
                    match trick {
                        gc_sim::tricks::Trick::Kiai => {
                            self.play_at(SoundId::EmberCharge, at, 1.0, 1.4, PRI_CHARGE);
                        }
                        gc_sim::tricks::Trick::Devour => {
                            self.play_at_speed(SoundId::HitHeavy, at, 1.0, 1.2, PRI_BLOWS, 0.6);
                        }
                        // The dead get up under a low toll; the glass rings
                        // as it throws a line back, and as it leaps.
                        gc_sim::tricks::Trick::Interment => {
                            self.play_at_speed(SoundId::Waver, at, 1.0, 1.0, PRI_BLOWS, 0.6);
                        }
                        gc_sim::tricks::Trick::SonicPulse => {
                            self.play_at_speed(SoundId::ChoirCharge, at, 1.0, 1.4, PRI_CHARGE, 0.7);
                        }
                        gc_sim::tricks::Trick::PhaseCharge => {
                            self.play_at(SoundId::ChoirCharge, at, 1.0, 1.4, PRI_CHARGE);
                        }
                    }
                }
                Event::Landed {
                    volley, at, kind, ..
                } => {
                    let shots = match self.flights.iter().position(|f| f.0 == volley) {
                        Some(k) => self.flights.swap_remove(k).1,
                        None => 0,
                    };
                    let at = from_fx_vec(at);
                    self.hushed = !heard || !sees(at);
                    match kind {
                        TowerShot::Arrows => {
                            let gain = 0.5 + 0.5 * (f32::from(shots) / 16.0).min(1.0);
                            self.play_at(SoundId::ArrowImpact, at, gain, 1.0, PRI_ARROWS);
                        }
                        TowerShot::Bolt => {
                            self.play_at_speed(SoundId::ArrowImpact, at, 1.0, 1.2, PRI_ARROWS, 0.7);
                        }
                        TowerShot::Blast => {
                            self.play_at(SoundId::Blast, at, 0.9, 1.4, PRI_BLOWS);
                        }
                    }
                }
                _ => {}
            }
        }
        self.hushed = false;
    }

    /// A volley leaving from `from`, heard as `count` strings let go one
    /// after another.
    fn release(&self, from: Vec2, count: u16) {
        // The same loudness in all, however many there are.
        let gain = 0.8 * (2.0 / f32::from(count)).sqrt();
        for i in 0..count {
            let spread = hash01(from + Vec2::splat(f32::from(i)));
            let after = RELEASE_STAGGER * (f32::from(i) + 0.6 * spread);
            let speed = 0.92 + 0.16 * spread;
            self.play_after(
                SoundId::ArrowRelease,
                from,
                gain,
                1.0,
                PRI_ARROWS,
                speed,
                after,
            );
        }
    }

    /// Arrows going over the camera: a volley on `path`, `flight` seconds in
    /// the air, that passes near the ground point. `hushed` must say whether
    /// its shooter is unheard.
    fn arrows_over(
        &mut self,
        tick: u32,
        (from, aim): (Vec2, Vec2),
        flight: f32,
        sees: &impl Fn(Vec2) -> bool,
    ) {
        if self.hushed
            || self
                .passed_at
                .is_some_and(|at| tick.wrapping_sub(at) < PASS_EVERY)
        {
            return;
        }
        let Some((along, off)) = passes(self.focus, from, aim) else {
            return;
        };
        let radius = self.hearing * PASS_REACH;
        if off >= radius || !sees(from.lerp(aim, along)) {
            return;
        }
        self.passed_at = Some(tick);
        let gain = PASS_GAIN * (1.0 - off / radius) * self.hush;
        let after = (along * flight - PASS_PEAK).max(0.0);
        self.emit(
            SoundId::ArrowPass,
            gain,
            0.0,
            PRI_ARROWS,
            self.muffle,
            1.0,
            after,
        );
    }

    /// Two lines crashing together at `at`, `mass` between them: louder and
    /// lower for more.
    fn line_crash(&mut self, at: Vec2, mass: f32) {
        let gain = (mass / CRASH_FULL).sqrt().clamp(0.4, 1.0);
        let speed = 1.25 - 0.35 * gain;
        self.play_at_speed(SoundId::LineCrash, at, gain, 1.6, PRI_CHARGE, speed);
        let radius = self.hearing * ROAR_REACH;
        if !self.hushed {
            let near = scape::weight((at - self.focus).length(), radius);
            self.crash = self.crash.max(gain * near);
        }
    }

    fn morale_change(&self, from: MoraleState, to: MoraleState, at: Vec2) {
        match (from, to) {
            (_, MoraleState::Wavering) if !from.broken() => {
                self.play_at(SoundId::Waver, at, 0.8, 1.2, PRI_MORALE);
            }
            (_, MoraleState::Routing) => self.play_at(SoundId::RoutHorn, at, 1.0, 1.8, PRI_MORALE),
            (_, MoraleState::Shattered) => self.play_at(SoundId::Shatter, at, 1.0, 2.0, PRI_MORALE),
            (MoraleState::Routing, _) => self.play_at(SoundId::Rally, at, 1.0, 1.6, PRI_MORALE),
            _ => {}
        }
    }

    /// Whether `at` is within `reach` times the hearing range.
    fn in_earshot(&self, at: Vec2, reach: f32) -> bool {
        (at - self.focus).length() < self.hearing * reach
    }

    /// Play a sound at a map position: quieter with distance from the
    /// camera's ground point, panned by which side of the screen it is on.
    /// `reach` stretches how far it carries (horns carry further than blows).
    fn play_at(&self, sound: SoundId, at: Vec2, gain: f32, reach: f32, priority: u8) {
        self.play_at_speed(sound, at, gain, reach, priority, 1.0);
    }

    /// [`play_at`](Sounds::play_at), played `speed` times as fast (up to an
    /// octave either way).
    fn play_at_speed(
        &self,
        sound: SoundId,
        at: Vec2,
        gain: f32,
        reach: f32,
        priority: u8,
        speed: f32,
    ) {
        self.play_after(sound, at, gain, reach, priority, speed, 0.0);
    }

    /// [`play_at_speed`](Sounds::play_at_speed), `after` seconds from now
    /// (and later still from far off).
    #[allow(clippy::too_many_arguments)]
    fn play_after(
        &self,
        sound: SoundId,
        at: Vec2,
        gain: f32,
        reach: f32,
        priority: u8,
        speed: f32,
        after: f32,
    ) {
        if self.hushed {
            return;
        }
        let radius = self.hearing * reach;
        let offset = at - self.focus;
        let distance = offset.length();
        if distance >= radius {
            return;
        }
        let near = 1.0 - distance / radius;
        let pan = offset.dot(self.right) / (radius * 0.5);
        // The highs go first with distance.
        self.emit(
            sound,
            gain * near * near,
            pan,
            priority,
            (1.0 - near + self.muffle).min(1.0),
            speed,
            after + lateness(distance),
        );
    }

    /// Every sound the game plays goes out here. The volume sliders (Master
    /// included, and mute with it) are the mixer's: it puts each sound on its
    /// bus ([`SoundId::bus`]).
    #[allow(clippy::too_many_arguments)]
    fn emit(
        &self,
        sound: SoundId,
        gain: f32,
        pan: f32,
        priority: u8,
        dull: f32,
        speed: f32,
        delay: f32,
    ) {
        self.audio
            .play_muffled(sound, gain, pan, priority, dull, speed, delay);
    }

    /// A siege's sound, where it happened (see [`crate::siege`]): blows
    /// on walls, siege engines firing and their shots landing, a building
    /// coming down, which carries far.
    pub fn siege(&self, noise: crate::siege::Noise) {
        use crate::siege::Sound;
        let (sound, gain, reach, priority) = match noise.sound {
            Sound::WallHit => (SoundId::WallHit, 0.6, 1.0, PRI_BLOWS),
            Sound::Arrows => (SoundId::ArrowImpact, 0.6, 1.0, PRI_ARROWS),
            Sound::Launch => (SoundId::SiegeLaunch, 0.8, 1.3, PRI_ARROWS),
            Sound::Impact => (SoundId::SiegeImpact, 1.0, 1.5, PRI_MORALE),
            Sound::Collapse => (SoundId::Collapse, 1.0, 2.2, PRI_MORALE),
            // No sounds of their own: the nearest recorded ones, softer.
            Sound::Stone => (SoundId::SiegeImpact, 0.7, 1.0, PRI_BLOWS),
            Sound::Thorn => (SoundId::WallHit, 0.4, 0.8, PRI_BLOWS),
            Sound::Hum => (SoundId::Waver, 0.25, 0.8, PRI_MORALE),
            Sound::Chime => (SoundId::Rally, 0.25, 0.8, PRI_MORALE),
            Sound::Sprung => (SoundId::SiegeImpact, 0.5, 1.0, PRI_BLOWS),
            // A wall or a gate going down carries as far as a collapse.
            Sound::Breach => (SoundId::Breach, 0.9, 2.2, PRI_MORALE),
            Sound::GateDown => (SoundId::GateDown, 1.0, 2.4, PRI_MORALE),
        };
        self.play_at(sound, noise.at, gain, reach, priority);
        match noise.sound {
            // Timbers break in any building's fall.
            Sound::Collapse => self.play_at(SoundId::Timber, noise.at, 0.8, 1.6, PRI_MORALE),
            // Now and then the engine's frame is heard to strain.
            Sound::Launch if hash01(noise.at + Vec2::splat(self.tick as f32 % 97.0)) < 0.35 => {
                self.play_at(SoundId::Creak, noise.at, 0.5, 1.0, PRI_ARROWS);
            }
            _ => {}
        }
    }

    /// A bombardment's stone lands at `at`.
    pub fn stone_down(&self, at: Vec2) {
        let speed = 0.8 + 0.25 * hash01(at);
        self.play_at_speed(SoundId::SiegeImpact, at, 1.0, 2.0, PRI_MORALE, speed);
    }

    /// A few of an arrow storm's arrows land at `at`.
    pub fn arrows_down(&self, at: Vec2) {
        let speed = 0.9 + 0.2 * hash01(at);
        self.play_at_speed(SoundId::ArrowImpact, at, 0.6, 1.4, PRI_ARROWS, speed);
    }

    /// A mine brings a wall down at `at`.
    pub fn mine_sprung(&self, at: Vec2) {
        self.play_at_speed(SoundId::SiegeImpact, at, 1.0, 3.0, PRI_MORALE, 0.6);
        self.play_at(SoundId::Collapse, at, 1.0, 3.0, PRI_MORALE);
    }

    /// A move of the war council is called at `at`.
    pub fn council_called(&self, what: gc_sim::council::Move, at: Vec2) {
        use gc_sim::council::Move;
        let (sound, speed) = match what {
            Move::Bombardment => (SoundId::SiegeLaunch, 0.8),
            Move::ArrowStorm => (SoundId::ArrowRelease, 0.8),
            Move::Mine | Move::Masons => (SoundId::WallHit, 0.7),
            Move::GreatAssault => (SoundId::Charge, 0.85),
            Move::FreshHost | Move::Townsfolk | Move::StandFast => (SoundId::Rally, 0.85),
        };
        self.play_at_speed(sound, at, 1.0, 3.0, PRI_MORALE, speed);
    }

    /// A blow landing on a soldier at `at` (a point on the ground the
    /// camera sees): a ring of steel when it was turned aside, a knock on a
    /// shield, else the sound of what it went into (`style`: flesh, ichor,
    /// glass or bone) under the clang of armour and the thump of a heavy or
    /// crushing blow. The weapon sets the pitch: spears higher, heavy
    /// weapons lower, and a little different for every blow. `faction` is
    /// the striker's, as [`SoundId::strain`] numbers them.
    pub fn blow(
        &self,
        at: Vec2,
        hit: Hit,
        style: HitStyle,
        armoured: bool,
        weapon: Weapon,
        faction: u8,
    ) {
        self.effort(at, faction, matches!(hit, Hit::Parried | Hit::Blocked));
        let jitter = 0.94 + 0.12 * hash01(at);
        let speed = jitter
            * match weapon {
                Weapon::Edge => 1.0,
                Weapon::Spear => 1.15,
                Weapon::Heavy => 0.85,
            };
        let play = |sound, gain| self.play_at_speed(sound, at, gain, HIT_REACH, PRI_HITS, speed);
        match hit {
            Hit::Parried => play(SoundId::HitParry, 0.5),
            Hit::Blocked => play(SoundId::HitBlock, 0.5),
            Hit::Wounded | Hit::Crushed | Hit::Killed => {
                let (body, thump): (f32, f32) = match hit {
                    Hit::Wounded => (0.5, 0.0),
                    Hit::Crushed => (0.65, 0.5),
                    _ => (0.8, 0.6),
                };
                play(
                    match style {
                        HitStyle::Flesh | HitStyle::Ember => SoundId::HitFlesh,
                        HitStyle::Ichor => SoundId::HitIchor,
                        HitStyle::Crystal => SoundId::HitCrystal,
                        HitStyle::Ghost => SoundId::HitBone,
                    },
                    body,
                );
                if armoured {
                    play(SoundId::HitArmour, 0.4);
                }
                // A heavy weapon thumps even when it only wounds.
                let thump = if weapon == Weapon::Heavy {
                    thump.max(0.35)
                } else {
                    thump
                };
                if thump > 0.0 {
                    play(SoundId::HitHeavy, thump);
                }
            }
        }
    }

    /// A sound of the hero held in first person: centred, at the eye. A
    /// clink is the parry's ring of steel and a confirmed blow the clang of
    /// armour (brighter).
    pub fn person(&self, sound: crate::person_feel::PersonSound) {
        use crate::person_feel::PersonSound as P;
        if self.hushed {
            return;
        }
        let (id, gain, speed, priority) = match sound {
            P::Footfall { sprint } => return self.footfall(sprint),
            P::Swing { faction } => return self.own_swing(faction),
            P::GuardClink => (SoundId::HitParry, 0.75, 0.95, PRI_CRY),
            P::HitConfirm => (SoundId::HitArmour, 0.4, 1.15, PRI_CRY),
            P::Dodge => (SoundId::Swing, 0.4, 0.75, PRI_BLOWS),
        };
        self.emit(id, gain, 0.0, priority, 0.0, speed, 0.0);
    }

    /// Thunder, heard everywhere: `loud` (0 to 1) is how near the stroke
    /// was; the further ones come duller (the muffling distance gives).
    /// `volume` is the tuning panel's multiplier: 1 plays the nearest
    /// stroke at `THUNDER_GAIN` of full, leaving room to turn it up.
    pub fn thunder(&self, loud: f32, volume: f32) {
        let loud = loud.clamp(0.0, 1.0);
        self.emit(
            SoundId::Thunder,
            loud * THUNDER_GAIN * volume,
            0.0,
            PRI_CRY,
            1.0 - loud,
            1.0,
            0.0,
        );
    }

    /// An ambush sprung on or by the side you command: a war-drum roll and
    /// a horn, loud wherever the camera is, panned towards it.
    pub fn ambush(&self, at: Vec2) {
        let pan = ((at - self.focus).dot(self.right) / self.hearing.max(1.0)).clamp(-1.0, 1.0);
        self.emit(SoundId::Charge, 1.0, pan, PRI_MORALE, 0.0, 1.0, 0.0);
        self.emit(SoundId::RoutHorn, 0.6, pan, PRI_MORALE, 0.0, 1.0, 0.0);
    }

    /// Interface click: full volume, centred.
    pub fn ui(&self, sound: UiSound) {
        let id = match sound {
            UiSound::Select => SoundId::UiSelect,
            UiSound::Move => SoundId::UiMove,
            UiSound::Attack => SoundId::UiAttack,
            UiSound::Countdown => SoundId::Charge,
            UiSound::Studied => SoundId::Rally,
        };
        self.emit(id, 0.8, 0.0, PRI_UI, 0.0, 1.0, 0.0);
    }

    /// A unit voice line, in `faction`'s voice, for the regiment the player
    /// has just selected ([`VoiceLine::Select`]) or ordered
    /// ([`VoiceLine::Order`]): centred, at most one line at a time, and not
    /// again soon after the last of its kind (see [`VoiceGate`]).
    pub fn acknowledge(&mut self, line: VoiceLine, faction: gc_ai::Faction) {
        let now = self.clock as f32;
        if let Some(take) = self.voice.admit(line, now, false) {
            let id = SoundId::voice(faction.index() as u8, line, take);
            self.emit(id, ACK_GAIN, 0.0, PRI_VOICE, 0.0, 1.0, 0.0);
        }
    }

    /// A bark of one of the player's own regiments (`regiment`), `line` being
    /// [`VoiceLine::UnderAttack`] or [`VoiceLine::Routing`]: in its faction's
    /// voice, panned towards it, unless it isn't the player's (`viewer`'s),
    /// the sound is off, it barked this way not long ago, or another voice
    /// line is sounding. A regiment out of view (outside the camera's
    /// hearing) is told of sooner than one the player can see.
    fn bark(
        &mut self,
        world: &World,
        regiment: RegimentHandle,
        line: VoiceLine,
        (viewer, now): (PlayerId, f32),
        voice: &impl Fn(UnitId) -> Option<Voice>,
    ) {
        // Most barks are refused: look at the cheap reasons first.
        if self.voice.closed(line, now) {
            return;
        }
        let Some(r) = world.regiments.get(regiment).filter(|r| r.owner == viewer) else {
            return;
        };
        let Some(v) = voice(r.unit) else {
            return;
        };
        let at = from_fx_vec(r.position);
        let far = !self.in_earshot(at, 1.0);
        let tick = world.tick_count();
        let seen = Sounds::seen_slot(&mut self.seen, regiment);
        if !seen.may_bark(line, tick) || self.voice.admit(line, now, far).is_none() {
            return;
        }
        seen.barked(line, tick);
        let side = (at - self.focus).dot(self.right) / self.hearing.max(1.0);
        let id = SoundId::voice(v.faction.index() as u8, line, 0);
        let pan = (side * 0.6).clamp(-0.8, 0.8);
        self.emit(id, BARK_GAIN, pan, PRI_VOICE, 0.0, 1.0, 0.0);
    }

    /// The Settings sliders moved: applies at once.
    pub fn set_volumes(&mut self, volumes: Volumes) {
        // Any settings change comes here, a typed name included.
        if volumes == self.volumes {
            return;
        }
        self.volumes = volumes;
        self.apply_state();
    }

    /// The music theme: a faction's ([`gc_ai::Faction::index`]) while its
    /// match is on, [`SoundId::MENU_THEME`] in the menus. Changing it fades
    /// the old one out and the new one in.
    pub fn set_theme(&mut self, theme: u8) {
        if theme != self.theme {
            self.theme = theme;
            self.audio.set_music_theme(theme);
        }
    }

    /// M: silence or restore everything.
    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.apply_state();
    }

    /// N: music off or on, effects stay.
    pub fn toggle_music(&mut self) {
        self.music_on = !self.music_on;
        self.apply_state();
    }

    /// One line for the dev overlay.
    pub fn overlay_line(&self) -> String {
        format!(
            "{} {} Hz   voices {}/{}   dropped {}   {}{}",
            self.audio.device_name(),
            self.audio.sample_rate(),
            self.audio.voices_active(),
            gc_audio::MAX_VOICES,
            self.audio.sounds_dropped(),
            if self.muted { "MUTED  " } else { "" },
            if self.music_on {
                "music on"
            } else {
                "music off"
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_match_hears_nothing_of_the_last() {
        let handle = RegimentHandle {
            index: 0,
            generation: 1,
        };
        let mut seen = vec![
            Some(Seen {
                handle,
                quiet_until: 900,
                cry_quiet: [900; 4],
                bark_quiet: [0; 2],
                death_quiet: 0,
                last: None,
                unit: None,
            });
            4
        ];
        let mut flights = vec![(
            VolleyId {
                slot: 1,
                launch_tick: 2,
            },
            8,
        )];
        let mut cries = CryCap::default();
        assert!(cries.admit(5));
        let mut duel = Some(40);
        forget_match(&mut seen, &mut flights, &mut cries, &mut duel);
        assert!(seen.iter().all(Option::is_none));
        assert!(cries.starts.is_empty() && duel.is_none());
        assert_eq!(seen.len(), 4, "one slot per regiment stays");
        assert!(flights.is_empty());
    }

    #[test]
    fn only_so_many_cries_sound_at_once() {
        let mut cap = CryCap::default();
        for _ in 0..MAX_CRIES {
            assert!(cap.admit(100));
        }
        assert!(!cap.admit(100), "a fifth at once is left out");
        assert!(!cap.admit(100 + CRY_TICKS - 1), "they are still sounding");
        assert!(cap.admit(100 + CRY_TICKS), "room again once they are over");
    }

    #[test]
    fn a_regiment_is_not_heard_to_cry_the_same_cry_again_at_once() {
        let handle = RegimentHandle {
            index: 3,
            generation: 1,
        };
        let mut seen = Seen {
            handle,
            quiet_until: 0,
            cry_quiet: [0; 4],
            bark_quiet: [0; 2],
            death_quiet: 0,
            last: None,
            unit: None,
        };
        assert!(seen.may_cry(Cry::Charge, 50));
        seen.cried(Cry::Charge, 50);
        assert!(!seen.may_cry(Cry::Charge, 50 + CRY_COOLDOWN[0] - 1));
        assert!(seen.may_cry(Cry::Charge, 50 + CRY_COOLDOWN[0]));
        assert!(seen.may_cry(Cry::Rout, 51), "a rout is another cry");
    }

    #[test]
    fn a_charge_cry_starts_on_the_foe_ahead_and_close() {
        let (at, east) = (Vec2::new(10.0, 10.0), Vec2::X);
        assert!(closing_on(at, east, Vec2::new(15.0, 10.0)), "dead ahead");
        assert!(closing_on(at, east, Vec2::new(15.0, 12.0)), "a little off");
        assert!(!closing_on(at, east, Vec2::new(25.0, 10.0)), "too far");
        assert!(!closing_on(at, east, Vec2::new(5.0, 10.0)), "behind");
        assert!(
            !closing_on(at, east, Vec2::new(10.0, 15.0)),
            "off to the side"
        );
        assert!(!closing_on(at, east, at), "on top of itself");
    }

    fn probe_of(wet: fn(Vec2) -> bool, wood: fn(Vec2) -> bool) -> impl Fn(Vec2) -> Probe {
        move |p| Probe {
            wet: wet(p),
            wood: wood(p),
            height: 0.0,
            land: 0,
        }
    }

    const NONE: fn(Vec2) -> bool = |_| false;

    #[test]
    fn volleys_are_heard_as_three_to_six_releases_by_size() {
        assert_eq!(releases(8, 1), 3);
        assert_eq!(releases(24, 1), 4);
        assert_eq!(releases(32, 1), 5);
        assert_eq!(releases(200, 1), 6);
        // Many volleys at once share the voices there are.
        assert_eq!(releases(200, 12), 2);
        assert_eq!(releases(200, 100), 1);
    }

    #[test]
    fn a_charge_hits_home_in_the_tick_of_its_contact_and_only_then() {
        use gc_fixed::{Angle, FxVec2};
        use gc_sim::{Command, PlayerCommand};
        let mut world = World::new(&gc_sim::MatchSetup {
            seed: 11,
            capacities: gc_sim::Capacities::default(),
            units: &gc_sim::scenario::DRILL_UNITS,
            map_tiles: 256,
            nav: &[],
            teams: &[],
            ground: gc_sim::Ground::FLAT,
            champions: false,
            sky: gc_sim::Sky::STILL,
            generals: false,
        });
        let give = |player, command| PlayerCommand { player, command };
        let place = |unit, y, facing| Command::SpawnRegiment {
            unit,
            position: FxVec2::from_ints(50, y),
            facing: Angle(facing),
        };
        world.tick(&[give(0, place(0, 80, 0xC000)), give(1, place(0, 50, 0x4000))]);
        let of = |world: &World, player| {
            (world.regiments.iter().find(|r| r.owner == player))
                .unwrap()
                .handle
        };
        let (regiment, target) = (of(&world, 0), of(&world, 1));
        world.tick(&[give(0, Command::Attack { regiment, target })]);
        let mut crashes = Vec::new();
        for _ in 0..600 {
            world.tick(&[]);
            for r in world.regiments.iter() {
                let met = world
                    .events()
                    .iter()
                    .any(|e| matches!(e, Event::Contact { regiment, .. } if *regiment == r.handle));
                if hits_home(r.charge, r.braced) {
                    crashes.push((r.handle, met));
                }
            }
            if crashes.len() == 1 && !world.regiments.iter().any(|r| r.charge > 0) {
                break;
            }
        }
        // (The tick after may still pass for it, but brings no contact.)
        crashes.retain(|c| c.1);
        assert_eq!(crashes, [(regiment, true)]);
    }

    #[test]
    fn far_sounds_come_late_but_never_by_much() {
        assert_eq!(lateness(10.0), 0.0);
        assert!(lateness(60.0) > 0.2);
        assert_eq!(lateness(1000.0), DELAY_MOST);
    }

    #[test]
    fn arrows_pass_over_only_between_their_ends() {
        let (from, to) = (Vec2::ZERO, Vec2::new(20.0, 0.0));
        let (along, off) = passes(Vec2::new(10.0, 3.0), from, to).unwrap();
        assert!((along - 0.5).abs() < 1e-4 && (off - 3.0).abs() < 1e-4);
        assert!(passes(Vec2::new(25.0, 0.0), from, to).is_none());
        assert!(passes(Vec2::new(2.0, 0.0), from, Vec2::new(4.0, 0.0)).is_none());
    }

    #[test]
    fn a_river_to_the_right_is_heard_on_the_right() {
        // A stream six tiles wide, 12 tiles east of the camera.
        let probe = probe_of(|p| (p.x - 12.0).abs() < 3.0, NONE);
        let LandMix { water, woods, .. } = land_mix(probe, Vec2::ZERO, Vec2::X, 40.0);
        assert!(water.level > 0.3, "{water:?}");
        assert!(water.pan > 0.1, "it is on the right: {water:?}");
        assert_eq!(woods.level, 0.0);
        // From the other side of the river it is on the left.
        let LandMix { water: flipped, .. } = land_mix(
            probe_of(|p| (p.x - 12.0).abs() < 3.0, NONE),
            Vec2::new(24.0, 0.0),
            Vec2::X,
            40.0,
        );
        assert!(flipped.pan < -0.1, "{flipped:?}");
    }

    #[test]
    fn standing_in_woods_is_louder_than_standing_beside_them() {
        let in_wood = land_mix(probe_of(NONE, |_| true), Vec2::ZERO, Vec2::X, 40.0).woods;
        let beside = land_mix(probe_of(NONE, |p| p.x > 20.0), Vec2::ZERO, Vec2::X, 40.0).woods;
        assert!(in_wood.level > beside.level && beside.level > 0.0);
        assert!(in_wood.dull < beside.dull);
    }

    #[test]
    fn wind_is_stronger_in_the_open_and_on_a_rise() {
        let flat = |wood: bool| {
            move |_: Vec2| Probe {
                wet: false,
                wood,
                height: 0.0,
                land: 0,
            }
        };
        let open = land_mix(flat(false), Vec2::ZERO, Vec2::X, 40.0).wind.level;
        let wooded = land_mix(flat(true), Vec2::ZERO, Vec2::X, 40.0).wind.level;
        // A hill: the camera is at the top.
        let hill = land_mix(
            |p: Vec2| Probe {
                wet: false,
                wood: false,
                height: 10.0 - p.length() * 0.3,
                land: 0,
            },
            Vec2::ZERO,
            Vec2::X,
            40.0,
        )
        .wind
        .level;
        assert!(open > wooded && hill > open, "{wooded} {open} {hill}");
        assert!(wooded > 0.0, "there is always a breeze");
    }

    #[test]
    fn a_land_is_heard_by_its_share_of_the_ground() {
        let half = |p: Vec2| Probe {
            wet: false,
            wood: false,
            height: 0.0,
            land: if p.x > 0.0 { 3 } else { 1 },
        };
        let all = |_: Vec2| Probe {
            wet: false,
            wood: false,
            height: 0.0,
            land: 4,
        };
        let mixed = land_mix(half, Vec2::ZERO, Vec2::X, 40.0);
        let pure = land_mix(all, Vec2::ZERO, Vec2::X, 40.0);
        assert!((pure.lands[4].level - HABITAT_FILL).abs() < 1e-4);
        assert_eq!(pure.lands[1].level, 0.0);
        let (forest, highland) = (mixed.lands[1].level, mixed.lands[3].level);
        assert!(forest > 0.2 && highland > 0.2, "{forest} {highland}");
        assert!((forest + highland - HABITAT_FILL).abs() < 1e-3);
    }

    #[test]
    fn a_big_fire_is_louder_than_a_small_one_and_bounded() {
        let radius = 100.0;
        let fire = |n: usize| {
            let mut f = Fires::default();
            for _ in 0..n {
                f.add(30.0, 30.0, radius);
            }
            f.mix(radius)
        };
        assert!(fire(2).level < fire(20).level);
        assert!(fire(2000).level <= FIRE_MAX);
        assert!(fire(5).pan > 0.0);
    }

    #[test]
    fn the_weather_in_the_air_sets_the_rain_and_the_muffling() {
        use gc_render::Weather;
        assert_eq!(air_of(Weather::Clear, 1.0), (0.0, 0.0));
        assert_eq!(air_of(Weather::Rain, 0.5), (0.5, 0.0));
        let (rain, fog) = air_of(Weather::Fog, 1.0);
        let (_, snow) = air_of(Weather::Snow, 1.0);
        assert!(rain == 0.0 && fog > snow && snow > 0.0);
        assert_eq!(air_of(Weather::Rain, 7.0).0, 1.0);
    }

    #[test]
    fn weapons_are_told_by_their_stats() {
        use gc_sim::Mass;
        assert_eq!(Weapon::new(false, false, Mass::Medium), Weapon::Edge);
        assert_eq!(Weapon::new(true, false, Mass::Light), Weapon::Spear);
        assert_eq!(Weapon::new(true, true, Mass::Medium), Weapon::Heavy);
        assert_eq!(Weapon::new(false, false, Mass::Heavy), Weapon::Heavy);
    }

    #[test]
    fn a_blows_pitch_is_steady_for_a_place_and_varies_between_places() {
        let (a, b) = (Vec2::new(10.0, 4.0), Vec2::new(10.5, 4.2));
        assert_eq!(hash01(a), hash01(a));
        assert_ne!(hash01(a), hash01(b));
        assert!((0.0..1.0).contains(&hash01(a)));
    }

    #[test]
    fn the_beds_fade_as_the_camera_pulls_back() {
        assert_eq!(zoom_hush(14.0), 1.0);
        assert!(zoom_hush(110.0) < 1.0 && zoom_hush(110.0) > zoom_hush(260.0));
        assert_eq!(zoom_hush(10_000.0), BED_ZOOM_FLOOR);
    }

    #[test]
    fn a_bed_is_only_resent_when_it_changes_audibly() {
        let mut sent = BedsSent::default();
        let mix = BedMix {
            level: 0.5,
            pan: 0.2,
            dull: 0.1,
        };
        assert!(sent.changed(1, mix));
        assert!(!sent.changed(
            1,
            BedMix {
                level: 0.505,
                ..mix
            }
        ));
        assert!(sent.changed(1, BedMix { level: 0.6, ..mix }));
        assert!(sent.changed(2, mix), "each bed is its own");
        sent.forget();
        assert!(sent.changed(1, mix), "a new output knows nothing");
    }

    #[test]
    fn sliders_become_volumes() {
        assert_eq!(slider_gain(0), 0.0);
        assert_eq!(slider_gain(50), 0.5);
        assert_eq!(slider_gain(100), 1.0);
        // A hand-edited setting past the end does not boost.
        assert_eq!(slider_gain(200), 1.0);
    }

    #[test]
    fn mute_and_music_off_override_the_sliders() {
        assert_eq!(levels(80, 60, false, true), (0.8, 0.6));
        assert_eq!(levels(80, 60, true, true), (0.0, 0.6));
        assert_eq!(levels(80, 60, false, false), (0.8, 0.0));
        assert_eq!(levels(0, 0, false, true), (0.0, 0.0));
    }

    #[test]
    fn embedded_sound_bank_is_complete() {
        let bank = sound_bank().expect("the embedded sound banks parse");
        bank.require_all().expect("every sound is present");
    }

    #[test]
    fn every_voice_line_fits_its_slot_and_every_theme_is_in_step() {
        let bank = sound_bank().expect("the embedded sound banks parse");
        let seconds = |id: SoundId| {
            let clip = bank.clip(id).expect("in the bank");
            clip.samples as f32 / clip.rate as f32
        };
        for id in SoundId::ALL.into_iter().filter(|id| id.is_voice_line()) {
            assert!(seconds(id) <= VOICE_SECONDS, "{id:?} runs {}s", seconds(id));
        }
        // The factions' themes and the Siege's three acts.
        let themes = (0..SoundId::MENU_THEME).chain((1..=3).map(SoundId::siege_theme));
        for theme in themes {
            let (calm, battle) = SoundId::theme(theme);
            let battle = battle.expect("a theme but the menus' has a battle layer");
            let (a, b) = (bank.clip(calm).unwrap(), bank.clip(battle).unwrap());
            assert_eq!(a.samples, b.samples, "theme {theme}'s layers are in step");
            assert_eq!(a.rate, b.rate);
            assert!(a.looped && b.looped);
        }
        assert!(bank.clip(SoundId::MusicMenu).unwrap().looped);
    }

    /// The times the gate is asked at, and what it says.
    fn said(gate: &mut VoiceGate, line: VoiceLine, now: f32, far: bool) -> bool {
        gate.admit(line, now, far).is_some()
    }

    #[test]
    fn a_holding_lost_sounds_the_falling_call_and_one_won_the_rising() {
        // Players 0 and 1 are the viewer's side, 2 and 3 the other.
        let ours = |p: PlayerId| p < 2;
        let (me, ally, them, other) = (0, 1, 2, 3);
        assert_eq!(holding_cue(ours, them, Some(me)).0, SoundId::HoldingLost);
        assert_eq!(
            holding_cue(ours, them, Some(ally)).0,
            SoundId::HoldingLost,
            "an ally's loss is ours"
        );
        assert_eq!(holding_cue(ours, me, Some(them)).0, SoundId::HoldingTaken);
        assert_eq!(holding_cue(ours, ally, None).0, SoundId::HoldingTaken);
        // A holding changing hands between others is heard, but softer.
        let (sound, gain) = holding_cue(ours, them, Some(other));
        assert_eq!(sound, SoundId::HoldingTaken);
        assert!(gain < holding_cue(ours, me, None).1);
    }

    #[test]
    fn only_one_voice_line_sounds_at_a_time() {
        let mut gate = VoiceGate::default();
        assert!(said(&mut gate, VoiceLine::Select, 10.0, false));
        // Another line while it sounds is left out, whatever it is ...
        assert!(!said(&mut gate, VoiceLine::Order, 10.5, false));
        assert!(!said(&mut gate, VoiceLine::Routing, 10.5, true));
        assert!(!said(&mut gate, VoiceLine::UnderAttack, 10.9, true));
        // ... and the one left out doesn't use up its cool-down.
        assert!(said(&mut gate, VoiceLine::Order, 10.0 + VOICE_SLOT, false));
    }

    #[test]
    fn clicking_over_and_over_does_not_repeat_the_acknowledgement() {
        let mut gate = VoiceGate::default();
        assert!(said(&mut gate, VoiceLine::Select, 0.0, false));
        for k in 1..=8 {
            let now = k as f32 * 0.2;
            assert!(!said(&mut gate, VoiceLine::Select, now, false), "at {now}");
        }
        assert!(said(&mut gate, VoiceLine::Select, ACK_COOLDOWN[0], false));
        // Selecting then ordering is natural: both are heard.
        let mut gate = VoiceGate::default();
        assert!(said(&mut gate, VoiceLine::Select, 0.0, false));
        assert!(said(&mut gate, VoiceLine::Order, VOICE_SLOT, false));
        assert!(!said(&mut gate, VoiceLine::Order, 2.0 * VOICE_SLOT, false));
    }

    #[test]
    fn acknowledgements_take_turns_between_their_two_takes() {
        let mut gate = VoiceGate::default();
        let takes: Vec<u8> = (0..4)
            .map(|k| {
                gate.admit(VoiceLine::Select, k as f32 * 10.0, false)
                    .unwrap()
            })
            .collect();
        assert_eq!(takes, [0, 1, 0, 1]);
        // An order's turn doesn't depend on a selection's.
        assert_eq!(gate.admit(VoiceLine::Order, 100.0, false), Some(0));
    }

    #[test]
    fn a_regiment_out_of_view_is_barked_about_sooner_than_one_on_screen() {
        let mut far = VoiceGate::default();
        assert!(said(&mut far, VoiceLine::UnderAttack, 0.0, true));
        assert!(!said(
            &mut far,
            VoiceLine::UnderAttack,
            ATTACKED_GAP_FAR - 0.1,
            true
        ));
        assert!(said(
            &mut far,
            VoiceLine::UnderAttack,
            ATTACKED_GAP_FAR,
            true
        ));
        let mut near = VoiceGate::default();
        assert!(said(&mut near, VoiceLine::UnderAttack, 0.0, false));
        assert!(!said(
            &mut near,
            VoiceLine::UnderAttack,
            ATTACKED_GAP_FAR,
            false
        ));
        assert!(said(
            &mut near,
            VoiceLine::UnderAttack,
            ATTACKED_GAP_NEAR,
            false
        ));
        const { assert!(ATTACKED_GAP_FAR < ATTACKED_GAP_NEAR) };
    }

    #[test]
    fn a_near_bark_does_not_hold_back_a_far_one_for_its_own_gap() {
        let mut gate = VoiceGate::default();
        assert!(said(&mut gate, VoiceLine::UnderAttack, 0.0, false));
        // A bark about a regiment out of view waits only its own, shorter gap.
        assert!(!said(
            &mut gate,
            VoiceLine::UnderAttack,
            ATTACKED_GAP_FAR - 0.1,
            true
        ));
        assert!(said(
            &mut gate,
            VoiceLine::UnderAttack,
            ATTACKED_GAP_FAR,
            true
        ));
    }

    #[test]
    fn routing_has_its_own_gap_and_a_new_match_clears_the_gate() {
        let mut gate = VoiceGate::default();
        assert!(said(&mut gate, VoiceLine::Routing, 0.0, false));
        assert!(!said(
            &mut gate,
            VoiceLine::Routing,
            ROUTING_GAP - 0.1,
            false
        ));
        // An alarm is another bark: it only waits for the line to end.
        assert!(said(&mut gate, VoiceLine::UnderAttack, VOICE_SLOT, false));
        assert!(said(
            &mut gate,
            VoiceLine::Routing,
            ROUTING_GAP + VOICE_SLOT,
            false
        ));
        gate.forget();
        assert!(said(&mut gate, VoiceLine::Select, 0.0, false));
    }

    #[test]
    fn a_regiment_barks_again_only_after_its_cool_down() {
        let handle = RegimentHandle {
            index: 1,
            generation: 1,
        };
        let seen = Seen {
            handle,
            quiet_until: 0,
            cry_quiet: [0; 4],
            bark_quiet: [0; 2],
            death_quiet: 0,
            last: None,
            unit: None,
        };
        assert_eq!(seen.bark_quiet, [0, 0], "a fresh regiment may bark at once");
        let mut seen = seen;
        assert!(seen.may_bark(VoiceLine::UnderAttack, 0));
        seen.barked(VoiceLine::UnderAttack, 100);
        let wait = 100 + BARK_COOLDOWN[0];
        assert!(!seen.may_bark(VoiceLine::UnderAttack, wait - 1));
        assert!(seen.may_bark(VoiceLine::UnderAttack, wait));
        assert!(
            seen.may_bark(VoiceLine::Routing, 100),
            "each kind has its own"
        );
        // Longer for being attacked (it is attacked all fight) than for
        // breaking (which it does once).
        assert!(BARK_COOLDOWN[0] > BARK_COOLDOWN[1]);
        assert!(BARK_COOLDOWN[1] >= 8 * TICKS_PER_SECOND);
    }

    #[test]
    fn each_slider_sets_the_volume_of_its_own_sounds() {
        let v = Volumes {
            master: 100,
            music: 10,
            effects: 50,
            voices: 25,
            interface: 100,
        };
        assert_eq!(v.of(Bus::Effects), 0.5);
        assert_eq!(v.of(Bus::Voices), 0.25);
        assert_eq!(v.of(Bus::Interface), 1.0);
        let silent = Volumes {
            effects: 0,
            voices: 0,
            interface: 0,
            ..v
        };
        for bus in Bus::ALL {
            assert_eq!(silent.of(bus), 0.0);
        }
        // A hand-edited slider past the end doesn't boost.
        assert_eq!(Volumes { voices: 250, ..v }.of(Bus::Voices), 1.0);
    }

    fn roar(level: f32) -> BedMix {
        BedMix {
            level,
            pan: 0.5,
            dull: 0.05,
        }
    }

    #[test]
    fn rain_on_armour_needs_both_rain_and_fighting() {
        let none = BedMix::default();
        assert_eq!(weather_layers(roar(0.8), 0.0, none, 1.0)[0].level, 0.0);
        assert_eq!(
            weather_layers(BedMix::default(), 1.0, none, 1.0)[0].level,
            0.0
        );
        let drizzle = weather_layers(roar(0.8), 0.3, none, 1.0)[0].level;
        let downpour = weather_layers(roar(0.8), 1.0, none, 1.0)[0].level;
        assert!(0.0 < drizzle && drizzle < downpour && downpour <= 1.0);
        let small_fight = weather_layers(roar(0.2), 1.0, none, 1.0)[0].level;
        assert!(small_fight < downpour, "a bigger fight patters louder");
    }

    #[test]
    fn the_fens_insects_follow_the_fen_and_give_way_to_fighting_and_rain() {
        let fen = BedMix {
            level: 0.8,
            pan: 0.0,
            dull: 0.25,
        };
        let insects = |roar, rain, fen, hush| weather_layers(roar, rain, fen, hush)[1].level;
        let none = BedMix::default();
        let calm = insects(none, 0.0, fen, 1.0);
        assert!(calm > 0.5);
        assert_eq!(insects(none, 0.0, none, 1.0), 0.0, "no fen, no insects");
        let fighting = insects(roar(0.9), 0.0, fen, 1.0);
        let raining = insects(none, 1.0, fen, 1.0);
        assert!(fighting < calm && raining < calm && fighting > 0.0 && raining > 0.0);
        let zoomed_out = insects(none, 0.0, fen, 0.3);
        assert!(
            zoomed_out < calm,
            "the zoom hushes them like the other land beds"
        );
    }

    #[test]
    fn the_ambience_layers_are_beds_in_the_right_places() {
        assert_eq!(SoundId::BEDS[BATTLE], SoundId::BedBattle);
        // None of the battle's is one of the ground's or the sky's.
        let others = [WIND, WATER, WOODS, RAIN, FIRE, RAIN_ARMOUR, INSECTS];
        for (sound, _) in Layers::default().beds() {
            let bed = bed_of(sound);
            assert!(!others.contains(&bed), "{sound:?}");
            assert!(!(LANDS..LANDS + LAND_COUNT).contains(&bed), "{sound:?}");
        }
        assert_eq!(SoundId::BEDS[RAIN_ARMOUR], SoundId::BedRainArmour);
        assert_eq!(SoundId::BEDS[INSECTS], SoundId::BedInsects);
        assert_eq!(SoundId::BEDS[LANDS + FEN], SoundId::BedFen);
        assert_eq!(land_slot(gc_map::def::Land::Fen) as usize, FEN);
    }
}
