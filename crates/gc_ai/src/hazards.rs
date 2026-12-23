//! Getting regiments clear of what the land does to them: woods on fire
//! (docs/32-changing-land.md, "Woods that burn") and a flood coming down
//! on the ford or the floodplain they are on (docs/39-water-engine.md,
//! section 5). It comes before anything else a mind wants of them, in a
//! Field Battle, a Conquest battle or on the march.
//!
//! The Marshal's ford watch holds a whole wave short of a ford it can't
//! get over in time (`conquest/fordwatch.rs`). This is for the regiment
//! already there: a scout, a raider, reinforcements walking alone, an army
//! resting where it cleared a creep camp, a crossing slower than reckoned.

use gc_sim::rivers::Band;
use gc_sim::terrain::{DEEP_WADING_PERCENT, WADING_SPEED_PERCENT};
use gc_sim::{PlayerId, TICKS_PER_SECOND, World};
use glam::Vec2;

use crate::orders::{Act, Want};
use crate::perception::{Perception, Seen, v2};
use crate::river::{Crest, RiverUse, plain_flood};
use crate::terrain::Terrain;

/// The priority of getting clear: before anything else.
const FLEE: u8 = u8::MAX;
/// How far a regiment caught in burning woods marches away from the fire,
/// in tiles.
const FLEE_FIRE: f32 = 8.0;

/// A place this near a ford's tiles is in it.
const IN_FORD: f32 = 0.75;
/// How far from a ford's tiles a regiment is clear of it.
const CLEAR_OF_FORD: f32 = 2.5;
/// How far along its way a regiment looks for water that will catch it,
/// and how near such water it stops short, tiles.
const LOOK: f32 = 30.0;
const STOP_SHORT: f32 = 4.0;
/// How far it looks for dry ground, tiles.
const DRY_REACH: f32 = 24.0;
/// The seconds it keeps in hand over what its way takes, and before the
/// water comes to where it stands.
const IN_HAND: f32 = 3.0;
const LEAVE_BY: f32 = 30.0;
/// Its pace through a river that is up, as a share of its own.
const WADES: f32 = (WADING_SPEED_PERCENT * DEEP_WADING_PERCENT) as f32 / 10_000.0;

/// What a mind of `party` sees of the land, to get its troops clear of it.
pub(crate) struct Hazards<'a> {
    pub view: &'a Perception,
    pub world: &'a World,
    pub terrain: &'a Terrain,
    pub party: PlayerId,
    /// How much it does with the rivers, and the floods coming down on
    /// fords (see [`crate::river::crests`]).
    pub river: RiverUse,
    pub crests: &'a [Crest],
}

impl Hazards<'_> {
    /// Each of its regiments that `may` and that the land is about to hurt
    /// gets clear, in place of whatever `wants` had for it.
    pub fn get_clear(&self, may: impl Fn(&Seen) -> bool, wants: &mut Vec<Want>) {
        self.flee_fire(&may, wants);
        self.flee_flood(&may, wants);
    }

    /// Its regiments that `may` and are free to march: not fighting,
    /// broken or up on a wall.
    fn free<'s>(&'s self, may: &'s impl Fn(&Seen) -> bool) -> impl Iterator<Item = &'s Seen> {
        let on_wall = |r: &Seen| (self.world.regiments.get(r.handle)).is_some_and(|r| r.on_wall);
        (self.view.regiments.iter())
            .filter(move |r| r.owner == self.party && !r.engaged && !r.broken() && may(r))
            .filter(move |r| !on_wall(r))
    }

    /// Where `w` takes its regiment.
    fn bound_for(&self, w: &Want) -> Option<Vec2> {
        match w.act {
            Act::Move { to, .. } => Some(to),
            Act::Attack(h) => (self.view.regiments.iter())
                .find(|r| r.handle == h)
                .map(|r| r.pos),
            Act::Siege(h) | Act::Climb(h) | Act::Man(h) => {
                let b = self.world.structures()?.get(h)?;
                Some(v2(b.centre()))
            }
            Act::FallBack => None,
        }
    }

    /// Each regiment standing in burning woods marches [`FLEE_FIRE`] tiles
    /// away from the middle of the fire round it.
    fn flee_fire(&self, may: &impl Fn(&Seen) -> bool, wants: &mut Vec<Want>) {
        let fires = self.world.fires();
        if fires.is_empty() {
            return;
        }
        for r in self.free(may).filter(|r| r.in_fire) {
            // The middle of the fire near it: the rows in reach (the fires
            // are sorted by row), then the tiles within reach.
            let reach = r.width.max(r.depth) + 4.0;
            let low = (r.pos.y - reach).floor() as i32;
            let from = fires.partition_point(|b| b.y < low);
            let (mut sum, mut n) = (Vec2::ZERO, 0.0);
            for b in fires[from..]
                .iter()
                .take_while(|b| b.y as f32 <= r.pos.y + reach)
            {
                let at = Vec2::new(b.x as f32 + 0.5, b.y as f32 + 0.5);
                if at.distance_squared(r.pos) <= reach * reach {
                    sum += at;
                    n += 1.0;
                }
            }
            let away = if n > 0.0 {
                (r.pos - sum / n).normalize_or(-r.facing)
            } else {
                -r.facing
            };
            go(r, r.pos + away * FLEE_FIRE, wants);
        }
    }

    /// Each regiment in a ford or on a floodplain that a flood it knows of
    /// will reach before it is across makes for the nearest dry ground,
    /// and one about to walk into such water stops short of it. Never for
    /// a Recruit.
    fn flee_flood(&self, may: &impl Fn(&Seen) -> bool, wants: &mut Vec<Want>) {
        let running = self.world.flood().rivers().running();
        if self.river < RiverUse::Times || self.crests.is_empty() && !running {
            return;
        }
        let eyes: Vec<Vec2> = (self.view.regiments.iter())
            .filter(|r| r.owner == self.party)
            .map(|r| r.pos)
            .collect();
        let crests: Vec<&Crest> = (self.crests.iter())
            .filter(|c| c.seen(self.river, eyes.iter().copied()))
            .collect();
        for r in self.free(may) {
            let near: Vec<&Crest> = (crests.iter().copied())
                .filter(|c| c.distance(r.pos) <= LOOK)
                .collect();
            let floods = Floods {
                near: &near,
                eyes: &eyes,
                all: self,
            };
            let want = wants.iter().find(|w| w.regiment == r.handle);
            if !floods.catch(r, want) {
                continue;
            }
            let dry = |p: Vec2| {
                !self.terrain.water(p)
                    && near.iter().all(|c| c.distance(p) >= CLEAR_OF_FORD)
                    && floods.over(p).is_none()
            };
            if let Some(to) = self.terrain.nearest_where(r.pos, DRY_REACH, dry) {
                go(r, to, wants);
            }
        }
    }
}

/// `r` marches to `to` before anything else.
fn go(r: &Seen, to: Vec2, wants: &mut Vec<Want>) {
    wants.retain(|w| w.regiment != r.handle);
    wants.push(Want {
        regiment: r.handle,
        act: Act::Move {
            to,
            facing: None,
            pace: 0.0,
            hunt: false,
        },
        priority: FLEE,
        group: 0,
    });
}

/// The floods a mind knows of about one regiment.
struct Floods<'a> {
    /// The crests on fords near it.
    near: &'a [&'a Crest],
    /// Where its side has troops to see a flood set off.
    eyes: &'a [Vec2],
    all: &'a Hazards<'a>,
}

impl Floods<'_> {
    /// The seconds until a flood is over `p` (0 while one is).
    fn over(&self, p: Vec2) -> Option<f32> {
        let now = self.all.view.tick;
        let ford = (self.near.iter())
            .filter(|c| now < c.clears && c.distance(p) <= IN_FORD)
            .map(|c| c.arrives.saturating_sub(now) as f32 / TICKS_PER_SECOND as f32);
        let eyes = self.eyes.iter().copied();
        let plain: Option<(Band, u32)> = plain_flood(self.all.world, p, self.all.river, eyes);
        ford.chain(plain.map(|(_, s)| s as f32))
            .min_by(f32::total_cmp)
    }

    /// Whether a flood will catch `r` where it stands or on its way, which
    /// is where `want` sends it, or the route it is on.
    fn catch(&self, r: &Seen, want: Option<&Want>) -> bool {
        let here = self.over(r.pos);
        let route = self.all.world.route(r.handle);
        let going = want.and_then(|w| self.all.bound_for(w));
        // Sent elsewhere: its new way isn't found yet, so as the crow flies.
        let anew = going.filter(|to| route.last().is_none_or(|&end| v2(end).distance(*to) > 4.0));
        let way: Vec<Vec2> = match anew {
            Some(to) => vec![to],
            None => route.iter().map(|&p| v2(p)).collect(),
        };
        let pace = self.all.view.pace(r).max(0.5);
        let (mut from, mut walked, mut seconds) = (r.pos, 0.0, 0.0);
        let mut last = here;
        'way: for p in way {
            let length = from.distance(p);
            let steps = length.ceil().max(1.0);
            for k in 1..=steps as u32 {
                if walked >= LOOK {
                    break 'way;
                }
                let at = from.lerp(p, k as f32 / steps);
                last = self.over(at);
                let step = length / steps;
                walked += step;
                seconds += step / if last.is_some() { pace * WADES } else { pace };
                if last.is_some_and(|left| seconds + IN_HAND >= left) {
                    return here.is_some() || walked <= STOP_SHORT;
                }
            }
            from = p;
        }
        // Its new way may go through a ford it stands beside: it waits there
        // for the flood to come, when the ford shuts and the way goes round.
        let beside = |to: Vec2| {
            (self.near.iter()).any(|c| {
                let left = c.arrives.saturating_sub(self.all.view.tick) / TICKS_PER_SECOND;
                (1..=LEAVE_BY as u32).contains(&left)
                    && c.distance(r.pos) <= STOP_SHORT + 1.0
                    && c.at.distance(to) < r.pos.distance(to)
            })
        };
        if anew.is_some_and(beside) {
            return true;
        }
        // On its way out of it in time, or not in it: it goes on. Staying
        // in it, it leaves in good time.
        here.is_some_and(|left| last.is_some() && left <= LEAVE_BY)
    }
}
