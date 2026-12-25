//! The place the camera is over: how it rings, the beds of bases, hamlets
//! and the wild by day and night, and single calls from them now and then.

use super::men::{between, chance};
use super::{BedMix, FEN, Fires, GALE, HABITAT_FILL, LandMix, PRI_ARROWS, Sounds, WIND, bed_of};
use gc_audio::{Room, SoundId};
use gc_sim::{TICKS_PER_SECOND, World};
use glam::Vec2;

/// A building the viewer knows of, as it is heard.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub at: Vec2,
    /// Its faction, as [`SoundId::home`] numbers them.
    pub faction: u8,
    /// Finished, lived or worked in, and in sight now.
    pub busy: bool,
    /// A gate or gatehouse.
    pub gate: bool,
    /// A forge or a place soldiers are made.
    pub works: bool,
}

/// The lands' slots (see [`super::land_slot`]) that shape the place.
const MEADOW: usize = 0;
const HIGHLAND: usize = 3;
const WASTE: usize = 4;

/// How places sound: dense woods, high moor, a valley, the waste, a fen.
const fn room(size: f32, bright: f32, wet: f32, echo: f32) -> Room {
    Room {
        size,
        bright,
        wet,
        echo,
    }
}
const WOODED: Room = room(0.15, 0.1, 0.5, 0.04);
const UPLAND: Room = room(0.6, 0.45, 0.4, 0.45);
const VALLEY: Room = room(0.7, 0.4, 0.42, 0.5);
const HOLLOW: Room = room(0.45, 0.4, 0.35, 0.2);
const MARSH: Room = room(0.05, 0.15, 0.3, 0.02);
/// Buildings within this many tiles count, and this many are a full street.
const WALLS_REACH: f32 = 20.0;
const WALLS_FULL: f32 = 8.0;
/// A street's brightness and wetness added, and the size it tends to.
const WALLS_BRIGHT: f32 = 0.35;
const WALLS_WET: f32 = 0.2;
const WALLS_SIZE: f32 = 0.35;
/// The share of its wetness a place keeps seen from far out.
const FAR_WET: f32 = 0.6;
/// A place is told in this many steps, so small changes cost nothing.
const ROOM_STEPS: f32 = 20.0;

/// How a base's bed fills with buildings, and its loudest.
const HOME_FILL: f32 = 0.15;
const HOME_MAX: f32 = 0.5;
/// A hamlet's bed at its loudest, and what is left of it at night.
const VILLAGE_LEVEL: f32 = 0.6;
const VILLAGE_NIGHT: f32 = 0.35;
/// The wild's beds at their loudest.
const BIRDS_LEVEL: f32 = 0.6;
const NIGHT_LEVEL: f32 = 0.5;
const GALE_LEVEL: f32 = 0.8;
const TORRENT_LEVEL: f32 = 0.8;
/// The wind (tiles a second) a gale begins at, and how much of the breeze's
/// bed it takes over from.
const GALE_FROM: f32 = 1.2;
const GALE_TAKES: f32 = 0.7;
/// Rain harder than this, or this many regiments' men fighting near, and the
/// birds are silent.
const HEAVY_RAIN: f32 = 0.6;
const BIRDS_FLEE: f32 = 2.0;

/// Seconds between one far call and the next, from the farm, from the
/// smithy and from a gate.
const WILD_EVERY: (f32, f32) = (5.0, 14.0);
const FARM_EVERY: (f32, f32) = (6.0, 15.0);
const ANVIL_EVERY: (f32, f32) = (3.0, 7.0);
const GATE_EVERY: (f32, f32) = (10.0, 25.0);
/// Far calls come from this far off (of the hearing range), carry this far
/// and are this loud.
const CALL_FAR: (f32, f32) = (0.4, 0.9);
const CALL_REACH: f32 = 1.5;
const CALL_GAIN: f32 = 0.8;
/// How likely a crow is over the dead, against the other calls' shares.
const DEAD_PULL: f32 = 1.0;

/// A sound that comes now and then.
#[derive(Clone, Copy, Default)]
struct Timer {
    next: u32,
}

impl Timer {
    /// Whether it is time at `tick`; the next one then comes `every` seconds
    /// later, by `r`.
    fn due(&mut self, tick: u32, every: (f32, f32), r: f32) -> bool {
        let after = (between(every, r) * TICKS_PER_SECOND as f32) as u32;
        let fresh = self.next == 0 || self.next > tick + (every.1 as u32 + 1) * TICKS_PER_SECOND;
        let due = !fresh && tick >= self.next;
        if fresh || due {
            self.next = tick + after;
        }
        due
    }
}

/// What the camera's surroundings sound like, kept between listens.
#[derive(Default)]
pub(super) struct Place {
    /// The buildings as last asked for.
    sites: Vec<Site>,
    /// Each faction's base, and the nearest hamlet, as beds.
    homes: [BedMix; 4],
    village: BedMix,
    /// The nearest hamlet in earshot.
    hamlet: Option<Vec2>,
    /// Whether rivers are over their banks.
    flood: bool,
    /// The room as last sent, in steps.
    room: Option<[u8; 4]>,
    wild: Timer,
    farm: Timer,
    anvil: Timer,
    gate: Timer,
}

impl Place {
    /// Have the room sent again (a new output, or a new match).
    pub(super) fn resend(&mut self) {
        self.room = None;
    }
}

fn towards(from: Room, to: Room, by: f32) -> Room {
    let go = |a: f32, b: f32| a + (b - a) * by.clamp(0.0, 1.0);
    room(
        go(from.size, to.size),
        go(from.bright, to.bright),
        go(from.wet, to.wet),
        go(from.echo, to.echo),
    )
}

/// The share of the ground in earshot that is the land in `slot`.
fn share(land: &LandMix, slot: usize) -> f32 {
    land.lands[slot].level / HABITAT_FILL
}

/// How the place round the camera rings: the lands and woods round it,
/// `walls` buildings close by, and the zoom's `hush`.
fn room_of(land: &LandMix, valley: bool, walls: usize, hush: f32) -> Room {
    let mut r = Room::FIELD;
    r = towards(r, UPLAND, share(land, HIGHLAND));
    if valley {
        r = towards(r, VALLEY, share(land, MEADOW));
    }
    r = towards(r, HOLLOW, share(land, WASTE));
    r = towards(r, MARSH, share(land, FEN));
    r = towards(r, WOODED, land.woods.level);
    let street = (walls as f32 / WALLS_FULL).min(1.0);
    r.size += (WALLS_SIZE - r.size) * street;
    r.bright = (r.bright + WALLS_BRIGHT * street).min(1.0);
    r.wet = (r.wet + WALLS_WET * street).min(1.0) * (FAR_WET + (1.0 - FAR_WET) * hush);
    r
}

fn steps(r: Room) -> [u8; 4] {
    [r.size, r.bright, r.wet, r.echo].map(|v| (v.clamp(0.0, 1.0) * ROOM_STEPS).round() as u8)
}

/// A bed for something `offset` from the listener, heard out to `radius`.
fn toward(offset: Vec2, right: Vec2, radius: f32, level: f32) -> BedMix {
    let near = 1.0 - offset.length() / radius;
    if near <= 0.0 {
        return BedMix::default();
    }
    BedMix {
        level: near * level,
        pan: (offset.dot(right) / (radius * 0.5)).clamp(-1.0, 1.0),
        dull: (1.0 - near) * 0.8,
    }
}

/// What the wild's beds are picked by.
#[derive(Clone, Copy, Default)]
struct Sky {
    /// How light the day is, 0 night to 1 day.
    light: f32,
    rain: f32,
    gale: f32,
    /// Regiments' worth of men fighting near.
    fighting: f32,
}

impl Sky {
    /// Whether the birds keep quiet.
    fn quiet_birds(&self) -> bool {
        self.rain > HEAVY_RAIN || self.fighting > BIRDS_FLEE
    }
}

/// The wild's beds: birds by day, the night's crickets, a gale and a river
/// over its banks.
fn wild_beds(land: &LandMix, sky: Sky, flood: bool) -> [(SoundId, BedMix); 4] {
    let flat = |level| BedMix {
        level,
        pan: 0.0,
        dull: 0.2,
    };
    let birds = if sky.quiet_birds() {
        0.0
    } else {
        sky.light * (land.woods.level + 0.3 * share(land, MEADOW)).min(1.0)
    };
    let night = (1.0 - sky.light) * (1.0 - share(land, WASTE)).max(0.0);
    let gale = ((sky.gale - GALE_FROM) / (GALE - GALE_FROM)).clamp(0.0, 1.0);
    let torrent = if flood { land.water.level.sqrt() } else { 0.0 };
    [
        (SoundId::BedBirds, flat(birds * BIRDS_LEVEL)),
        (SoundId::BedNight, flat(night * NIGHT_LEVEL)),
        (SoundId::BedGale, flat(gale * GALE_LEVEL)),
        (
            SoundId::BedTorrent,
            BedMix {
                level: torrent * TORRENT_LEVEL,
                ..land.water
            },
        ),
    ]
}

/// The far call heard, picked by `r` (0 to 1) from what the land, the light
/// and the dead near by allow; None if nothing lives here.
fn wild_call(land: &LandMix, light: f32, dead: bool, quiet: bool, r: f32) -> Option<SoundId> {
    let (day, night) = (light, 1.0 - light);
    let woods = land.woods.level;
    let high = share(land, HIGHLAND);
    let birds = if quiet { 0.0 } else { 1.0 };
    let pull = if dead { DEAD_PULL } else { 0.0 };
    let calls = [
        (
            SoundId::BirdCall,
            birds * day * (woods + 0.6 * share(land, MEADOW)),
        ),
        (SoundId::Hawk, birds * day * high),
        (SoundId::Crow, 0.8 * share(land, WASTE) + pull),
        (SoundId::Owl, birds * night * (woods + 0.3 * high)),
        (SoundId::Wolf, night * (0.5 * woods + high)),
    ];
    let total: f32 = calls.iter().map(|c| c.1).sum();
    if total < 0.1 {
        return None;
    }
    // Where there is little to call, some turns pass in silence.
    let mut left = r * total.max(0.5);
    calls.into_iter().find_map(|(id, w)| {
        left -= w;
        (left < 0.0).then_some(id)
    })
}

impl Sounds {
    /// Listen to the buildings and hamlets round the camera, and settle how
    /// the place rings. `around` fills in the buildings.
    pub(super) fn listen_around(
        &mut self,
        world: &World,
        around: &mut impl FnMut(&mut Vec<Site>),
        sees: &impl Fn(Vec2) -> bool,
    ) {
        let (focus, right, radius) = (self.focus, self.right, self.hearing);
        self.place.sites.clear();
        around(&mut self.place.sites);
        let mut homes: [Fires; 4] = Default::default();
        let mut walls = 0;
        for s in &self.place.sites {
            let offset = s.at - focus;
            walls += usize::from(offset.length() < WALLS_REACH);
            if s.busy {
                homes[usize::from(s.faction % 4)].add(offset.length(), offset.dot(right), radius);
            }
        }
        self.place.homes = homes.map(|h| h.summed(radius, HOME_FILL, HOME_MAX));
        // The nearest hamlet the viewer sees that nobody has sacked.
        self.place.hamlet = (world.hamlets())
            .filter(|h| !h.ruined && !h.razed && h.sack.is_none())
            .map(|h| crate::from_fx_vec(h.at))
            .filter(|&at| at.distance(focus) < radius && sees(at))
            .min_by(|a, b| {
                a.distance_squared(focus)
                    .total_cmp(&b.distance_squared(focus))
            });
        self.place.village = (self.place.hamlet).map_or(BedMix::default(), |at| {
            toward(at - focus, right, radius, VILLAGE_LEVEL)
        });
        let flood = world.flood();
        self.place.flood = flood.closed() || flood.rivers().flooding();
        let valley = (self.map.as_deref())
            .and_then(|m| crate::ambient::insects::habitat_at(m, focus))
            .is_some_and(|h| h.land() == gc_map::def::Land::Valley);
        let r = room_of(&self.land, valley, walls, self.hush);
        let now = steps(r);
        if self.place.room != Some(now) {
            self.place.room = Some(now);
            self.audio.set_room(r);
        }
    }

    /// Put the beds of the place into `beds`: bases, the hamlet and the wild,
    /// with `fighting` regiments' worth of men near.
    pub(super) fn place_beds(&self, beds: &mut [BedMix], fighting: f32) {
        let sky = Sky {
            light: self.light,
            rain: self.rain,
            gale: self.gale,
            fighting,
        };
        for (faction, mix) in self.place.homes.into_iter().enumerate() {
            beds[bed_of(SoundId::home(faction as u8))] = mix;
        }
        let day = VILLAGE_NIGHT + (1.0 - VILLAGE_NIGHT) * self.light;
        beds[bed_of(SoundId::BedVillage)] = self.place.village.scaled(day);
        for (id, mix) in wild_beds(&self.land, sky, self.place.flood) {
            beds[bed_of(id)] = mix;
        }
        let gale = beds[bed_of(SoundId::BedGale)].level / GALE_LEVEL;
        beds[WIND] = beds[WIND].scaled(1.0 - GALE_TAKES * gale);
    }

    /// The single calls of this tick, if any is due: from the wild, the
    /// farm, the smithy and the gate. `fighting` as for the beds.
    pub(super) fn calls(&mut self, tick: u32, fighting: f32) {
        self.hushed = false;
        let (focus, radius) = (self.focus, self.hearing);
        let r = |salt| chance(tick, salt);
        let zoom = self.hush;
        if self.place.wild.due(tick, WILD_EVERY, r(101)) && self.rain <= HEAVY_RAIN {
            let dead = self.men.dead_near(focus, radius, tick);
            let quiet = fighting > BIRDS_FLEE;
            if let Some(id) = wild_call(&self.land, self.light, dead, quiet, r(102)) {
                let way = Vec2::from_angle(r(103) * std::f32::consts::TAU);
                let at = focus + way * radius * between(CALL_FAR, r(104));
                self.play_at(id, at, CALL_GAIN * zoom, CALL_REACH, PRI_ARROWS);
            }
        }
        if self.place.farm.due(tick, FARM_EVERY, r(105))
            && self.light > 0.5
            && let Some(at) = self.place.hamlet
        {
            let id = if r(106) < 0.5 {
                SoundId::Hen
            } else {
                SoundId::Cattle
            };
            self.play_at(id, at, 0.7 * zoom, 1.2, PRI_ARROWS);
        }
        if self.place.anvil.due(tick, ANVIL_EVERY, r(107))
            && let Some(at) =
                self.pick_site(r(108), |s| s.busy && s.works && matches!(s.faction, 0 | 3))
        {
            self.play_at(SoundId::Anvil, at, 0.6 * zoom, 1.0, PRI_ARROWS);
        }
        if self.place.gate.due(tick, GATE_EVERY, r(109))
            && let Some(at) = self.pick_site(r(110), |s| s.gate)
        {
            self.play_at(SoundId::Creak, at, 0.5 * zoom, 1.0, PRI_ARROWS);
        }
    }

    /// One of the sites in earshot that `fits`, picked by `r`.
    fn pick_site(&self, r: f32, fits: impl Fn(&Site) -> bool) -> Option<Vec2> {
        let near = |s: &&Site| fits(s) && self.in_earshot(s.at, 1.0);
        let count = self.place.sites.iter().filter(near).count();
        let k = ((r * count as f32) as usize).min(count.saturating_sub(1));
        self.place.sites.iter().filter(near).nth(k).map(|s| s.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn land(slot: usize, woods: f32) -> LandMix {
        let mut land = LandMix::default();
        land.lands[slot].level = HABITAT_FILL;
        land.woods.level = woods;
        land
    }

    #[test]
    fn woods_are_dull_hills_echo_and_streets_ring() {
        let open = room_of(&land(MEADOW, 0.0), false, 0, 1.0);
        assert_eq!(open, Room::FIELD);
        let wood = room_of(&land(MEADOW, 1.0), false, 0, 1.0);
        assert!(wood.bright < open.bright && wood.wet > open.wet);
        let moor = room_of(&land(HIGHLAND, 0.0), false, 0, 1.0);
        assert!(moor.size > open.size && moor.echo > open.echo);
        let vale = room_of(&land(MEADOW, 0.0), true, 0, 1.0);
        assert!(vale.echo > moor.echo);
        let fen = room_of(&land(FEN, 0.0), false, 0, 1.0);
        assert!(fen.size < open.size && fen.bright < open.bright);
        let street = room_of(&land(MEADOW, 0.0), false, 20, 1.0);
        assert!(street.bright > open.bright && street.wet > open.wet);
        let far = room_of(&land(MEADOW, 0.0), false, 0, 0.3);
        assert!(far.wet < open.wet);
    }

    #[test]
    fn calls_suit_the_land_and_the_hour() {
        let heard = |l: &LandMix, light, dead, quiet| {
            let mut ids: Vec<SoundId> = (0..50)
                .filter_map(|i| wild_call(l, light, dead, quiet, i as f32 / 50.0))
                .collect();
            ids.dedup();
            ids
        };
        let wood = land(MEADOW, 1.0);
        assert_eq!(heard(&wood, 1.0, false, false), [SoundId::BirdCall]);
        assert_eq!(
            heard(&wood, 0.0, false, false),
            [SoundId::Owl, SoundId::Wolf]
        );
        assert_eq!(heard(&wood, 1.0, false, true), []);
        assert_eq!(heard(&wood, 1.0, true, true), [SoundId::Crow]);
        assert_eq!(
            heard(&land(HIGHLAND, 0.0), 1.0, false, false),
            [SoundId::Hawk]
        );
        assert_eq!(heard(&land(WASTE, 0.0), 1.0, false, false), [SoundId::Crow]);
    }

    #[test]
    fn the_wild_beds_follow_the_sky() {
        let wood = land(MEADOW, 1.0);
        let level = |sky: Sky, id| {
            let beds = wild_beds(&wood, sky, false);
            beds.iter().find(|b| b.0 == id).expect("a wild bed").1.level
        };
        let noon = Sky {
            light: 1.0,
            ..Sky::default()
        };
        assert!(level(noon, SoundId::BedBirds) > 0.0);
        assert_eq!(level(noon, SoundId::BedNight), 0.0);
        assert!(level(Sky::default(), SoundId::BedNight) > 0.0);
        let fought = Sky {
            fighting: 3.0,
            ..noon
        };
        assert_eq!(level(fought, SoundId::BedBirds), 0.0);
        let blowing = Sky { gale: GALE, ..noon };
        assert!(level(blowing, SoundId::BedGale) > 0.5);
    }

    #[test]
    fn a_timer_waits_then_comes_now_and_then() {
        let mut t = Timer::default();
        let came: Vec<u32> = (1..2000).filter(|&n| t.due(n, (5.0, 14.0), 0.5)).collect();
        assert!(came[0] > 100, "{came:?}");
        assert!(came.windows(2).all(|w| w[1] - w[0] == 190), "{came:?}");
    }
}
