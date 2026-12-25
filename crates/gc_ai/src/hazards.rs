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

use std::cell::Cell;

use gc_sim::terrain::{DEEP_WADING_PERCENT, WADING_SPEED_PERCENT};
use gc_sim::{PlayerId, World};
use glam::Vec2;

use crate::orders::{ARRIVED, Act, Want};
use crate::perception::{Perception, Seen, to_fx_vec, v2};
use crate::river::{Crest, RiverUse, drowns};
use crate::terrain::Terrain;

/// The priority of getting clear: before anything else.
pub(crate) const FLEE: u8 = u8::MAX;
/// How far a regiment caught in burning woods marches away from the fire,
/// in tiles.
pub(crate) const FLEE_FIRE: f32 = 8.0;

/// How far from a ford's tiles a regiment is clear of it.
const CLEAR_OF_FORD: f32 = 2.5;
/// How far along its way a regiment looks for water that will catch it,
/// tiles.
const LOOK: f32 = 30.0;
/// It stops short of such water once this near, in tiles, or this many
/// seconds from it at its pace (the Marshal's looks are a second apart,
/// and an order takes a moment to reach it).
const STOP_SHORT: f32 = 4.0;
const STOP_SECONDS: f32 = 2.0;
/// How far it looks for dry ground, tiles, how far from an enemy it would
/// rather come out, how much further it goes for that, and how much nearer
/// another place must be than the one it is making for to turn it round.
const DRY_REACH: f32 = 24.0;
const FROM_ENEMIES: f32 = 8.0;
const FURTHER: f32 = 6.0;
const TURNS_BACK: f32 = 3.0;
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
    /// How much it does with the rivers, the floods coming down on fords
    /// (see [`crate::river::crests`]), and where its side has eyes on the
    /// land to see one set off.
    pub river: RiverUse,
    pub crests: &'a [Crest],
    pub eyes: &'a [Vec2],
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
        let rivers = self.world.flood().rivers();
        if self.river < RiverUse::Times || !(rivers.running() || rivers.flooding()) {
            return;
        }
        let crests: Vec<&Crest> = (self.crests.iter())
            .filter(|c| c.seen(self.river, self.eyes.iter().copied()))
            .collect();
        for r in self.free(may) {
            let floods = Floods {
                near: (crests.iter().copied())
                    .filter(|c| c.distance(r.pos) <= LOOK)
                    .collect(),
                all: self,
            };
            let want = wants.iter().find(|w| w.regiment == r.handle);
            match floods.catch(r, want) {
                Some(Caught::Bound) => go(r, r.pos, wants),
                Some(Caught::Within) => {
                    if let Some(to) = floods.dry_ground(r) {
                        go(r, to, wants);
                    }
                }
                None => {}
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

/// How a flood will catch a regiment: where it is, or on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Caught {
    /// In the water's way now.
    Within,
    /// On dry ground, about to walk into it.
    Bound,
}

/// The floods a mind knows of about one regiment.
struct Floods<'a> {
    /// The crests on fords near it.
    near: Vec<&'a Crest>,
    all: &'a Hazards<'a>,
}

impl Floods<'_> {
    /// The seconds until a flood is over `p` (0 while one is).
    fn over(&self, p: Vec2) -> Option<f32> {
        let Hazards { world, river, .. } = *self.all;
        let eyes = self.all.eyes.iter().copied();
        drowns(world, p, self.near.iter().copied(), river, eyes).map(|s| s as f32)
    }

    /// Whether `p` is under water with no bridge over it.
    fn wet(&self, p: Vec2) -> bool {
        self.all.terrain.water(p) && !self.all.world.terrain().on_deck(to_fx_vec(p))
    }

    /// Whether a flood will catch `r` where it stands, or on its way: to
    /// where `want` sends it, or else along the route it is on.
    fn catch(&self, r: &Seen, want: Option<&Want>) -> Option<Caught> {
        let here = self.over(r.pos);
        let route = self.all.world.route(r.handle);
        let pace = self.all.view.pace(r).max(0.5);
        let short = STOP_SHORT.max(pace * STOP_SECONDS);
        // Sent elsewhere, its new route isn't found yet.
        let anew = (want.and_then(|w| w.act.goal(self.all.view, self.all.world)))
            .filter(|to| route.last().is_none_or(|&end| v2(end).distance(*to) > 4.0));
        let way = match anew {
            Some(to) => self.guess(r, to, short),
            None => route.iter().map(|&p| v2(p)).collect(),
        };
        // (Its new way goes round a ford that is shut.)
        let round = anew.is_some() && here.is_none();
        let (mut from, mut walked, mut seconds) = (r.pos, 0.0, 0.0);
        let mut last = here;
        for p in way {
            let steps = from.distance(p).ceil().max(1.0);
            let step = from.distance(p) / steps;
            for k in 1..=steps as u32 {
                if walked >= LOOK {
                    break;
                }
                let at = from.lerp(p, k as f32 / steps);
                last = self.over(at).filter(|&left| !(round && left <= 0.0));
                walked += step;
                let wades = last.is_some() && self.wet(at);
                seconds += step / if wades { pace * WADES } else { pace };
                if last.is_some_and(|left| seconds + IN_HAND >= left) {
                    return match here {
                        Some(_) => Some(Caught::Within),
                        None => (walked <= short).then_some(Caught::Bound),
                    };
                }
            }
            from = p;
        }
        // On its way out of it in time, or not in it: it goes on. Staying
        // in it, it leaves in good time.
        here.filter(|&left| last.is_some() && left <= LEAVE_BY)
            .map(|_| Caught::Within)
    }

    /// The way `r` will likely take to `to`: straight there, or where that
    /// is over water, by a ford beside it (within `short` tiles, and a
    /// little) that a flood is coming down on.
    fn guess(&self, r: &Seen, to: Vec2, short: f32) -> Vec<Vec2> {
        let now = self.all.view.tick;
        let beside = (self.near.iter())
            .filter(|c| now < c.arrives && c.distance(r.pos) <= short + 1.0)
            .min_by(|a, b| a.distance(r.pos).total_cmp(&b.distance(r.pos)));
        let steps = r.pos.distance(to).ceil().max(1.0) as u32;
        let wet = |k: u32| {
            let at = r.pos.lerp(to, k as f32 / steps as f32);
            self.wet(at)
        };
        match beside {
            Some(c) if (1..=steps).any(wet) => vec![c.at, to],
            _ => vec![to],
        }
    }

    /// The nearest dry ground for `r`, in the water's way: straight there
    /// with no wall or cliff between and no enemy by it, if there is such
    /// a place.
    fn dry_ground(&self, r: &Seen) -> Option<Vec2> {
        let Hazards { view, terrain, .. } = *self.all;
        let party = self.all.party;
        let foes: Vec<Vec2> = (view.regiments.iter())
            .filter(|f| view.hostile(party, f.owner) && !f.broken())
            .map(|f| f.pos)
            .filter(|f| f.distance(r.pos) <= DRY_REACH * 1.5 + FROM_ENEMIES)
            .collect();
        // (An order to a place it has as good as reached isn't sent.)
        let dry = |p: Vec2| {
            !terrain.water(p)
                && p.distance(r.pos) > ARRIVED
                && self.near.iter().all(|c| c.distance(p) >= CLEAR_OF_FORD)
                && self.over(p).is_none()
        };
        // (From a ford already shut, no line is clear.)
        let nav = self.all.world.nav();
        let from = to_fx_vec(r.pos);
        let stuck = !nav.walkable(party, from);
        let good = |p: Vec2| {
            (foes.iter()).all(|f| f.distance(p) > FROM_ENEMIES)
                && (stuck || nav.clear_line(party, from, to_fx_vec(p)))
        };
        let nearest = Cell::new(None);
        let better = terrain.nearest_where(r.pos, DRY_REACH, |p| {
            if !dry(p) {
                return false;
            }
            let first = nearest.get().unwrap_or(p);
            nearest.set(Some(first));
            good(p) || p.distance(r.pos) > first.distance(r.pos) + FURTHER
        });
        let to = better.filter(|&p| good(p)).or(nearest.get())?;
        // Half way over, either bank is as near: it keeps to the one it is
        // making for.
        let bound = (self.all.world.route(r.handle).last().map(|&p| v2(p)))
            .filter(|&p| p.distance(r.pos) <= to.distance(r.pos) + TURNS_BACK && dry(p));
        Some(bound.unwrap_or(to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::river::flood_on;
    use gc_fixed::Angle;
    use gc_sim::nav::{BLOCKED, CELLS_PER_TILE};
    use gc_sim::scenario::DRILL_UNITS;
    use gc_sim::{Capacities, Flow, Ground, MatchSetup, Sky, TICKS_PER_SECOND};

    const MAP: i32 = 48;
    const WATER: u16 = 256;
    /// A river running south, deep but for a ford.
    const RIVER: core::ops::Range<i32> = 20..28;
    const FORD: core::ops::Range<i32> = 20..28;

    /// What each tile of the map is worth: `ford`, `deep` or `land`.
    fn map<T>(side: i32, ford: T, deep: T, land: T) -> Vec<T>
    where
        T: Copy,
    {
        (0..(MAP * side) * (MAP * side))
            .map(|c| {
                let (x, y) = (c % (MAP * side) / side, c / (MAP * side) / side);
                match (RIVER.contains(&x), FORD.contains(&y)) {
                    (true, true) => ford,
                    (true, false) => deep,
                    _ => land,
                }
            })
            .collect()
    }

    /// Whether, and how, a flood `seconds` from the ford catches a regiment
    /// at `at` with orders `to` (or none), and where it gets clear.
    fn caught(at: Vec2, to: Option<Vec2>, seconds: u32) -> (Option<Caught>, Option<Vec2>) {
        let nav = map(CELLS_PER_TILE, 3, BLOCKED, 1);
        let flow = Flow::byte(Angle(1 << 14), 2);
        let world = World::new(&MatchSetup {
            seed: 1,
            capacities: Capacities::default(),
            units: &DRILL_UNITS,
            map_tiles: MAP as u32,
            nav: &nav,
            teams: &[],
            ground: Ground {
                heights: &map(1, WATER - 40, 20, 600),
                water_level: WATER,
                cover: &[],
                growth: &[],
                footing: &[],
                flow: &map(1, flow, flow, 0),
                water_levels: &[],
            },
            champions: false,
            sky: Sky::STILL,
            generals: false,
        });
        let mut view = Perception::new();
        view.capture(&world);
        let heights = map(1, 0.85, 0.1, 2.3);
        let terrain = Terrain::new(&nav, MAP as u32).with_heights(heights, 1.0);
        let tiles = FORD.flat_map(|y| RIVER.map(move |x| (x, y))).collect();
        let crest = flood_on(tiles, seconds * TICKS_PER_SECOND);
        let floods = Floods {
            near: vec![&crest],
            all: &Hazards {
                view: &view,
                world: &world,
                terrain: &terrain,
                party: 0,
                river: RiverUse::Times,
                crests: &[],
                eyes: &[],
            },
        };
        let r = Seen::stub(0, at.x, at.y);
        let mut wants = Vec::new();
        if let Some(to) = to {
            go(&r, to, &mut wants);
        }
        (floods.catch(&r, wants.first()), floods.dry_ground(&r))
    }

    const IN_FORD: Vec2 = Vec2::new(22.5, 24.5);
    const WEST_BANK: Vec2 = Vec2::new(17.5, 24.5);
    const FAR_BANK: Vec2 = Vec2::new(32.5, 24.5);

    #[test]
    fn a_regiment_in_a_ford_with_a_crest_close_leaves_it() {
        let (how, to) = caught(IN_FORD, None, 10);
        assert_eq!(how, Some(Caught::Within));
        let to = to.expect("dry ground close by");
        assert!(to.x < RIVER.start as f32, "the near bank, not {to}");
        // Sent over it too late to get there, too.
        assert_eq!(caught(IN_FORD, Some(FAR_BANK), 4).0, Some(Caught::Within));
        // With the crest far off yet it may stand there.
        assert_eq!(caught(IN_FORD, None, 90).0, None);
    }

    #[test]
    fn one_with_time_to_get_across_goes_on() {
        assert_eq!(caught(IN_FORD, Some(FAR_BANK), 40).0, None);
        assert_eq!(caught(WEST_BANK, Some(FAR_BANK), 60).0, None);
    }

    #[test]
    fn one_on_dry_land_bound_for_the_ford_stops_short_of_it() {
        assert_eq!(caught(WEST_BANK, Some(FAR_BANK), 4).0, Some(Caught::Bound));
        // Sent along its own bank, or a long way from the ford yet, it
        // goes on.
        let along = Vec2::new(17.5, 40.5);
        assert_eq!(caught(WEST_BANK, Some(along), 4).0, None);
        let back = Vec2::new(4.5, 24.5);
        assert_eq!(caught(back, Some(FAR_BANK), 4).0, None);
    }

    #[test]
    fn an_army_gets_off_the_plain_when_a_dams_flood_is_coming() {
        use crate::conquest::testbed::{Bed, FOOT, Land, RIVER as ROWS};
        let mut bed = Bed::new(Land {
            plain: 5,
            ..Land::default()
        });
        bed.dam_at(1, 20);
        while !bed.world.flood().rivers().dam_loaded(0) {
            bed.run(10);
        }
        let r = bed.regiment(0, FOOT, (60, ROWS.start - 2));
        let clears = |bed: &Bed| {
            let mut wants = Vec::new();
            let crests = crate::river::crests(&bed.world);
            Hazards {
                view: &bed.view,
                world: &bed.world,
                terrain: &bed.terrain,
                party: 0,
                river: RiverUse::Times,
                crests: &crests,
                eyes: &[],
            }
            .get_clear(|_| true, &mut wants);
            wants
        };
        assert!(clears(&bed).is_empty(), "none let go yet");
        let structure = bed.world.flood().rivers().dams()[0].tiles()[0];
        let open = gc_sim::Command::Spillway {
            structure,
            open: true,
        };
        assert!(bed.order(1, open));
        let mut wants = clears(&bed);
        while wants.is_empty() {
            let rivers = bed.world.flood().rivers();
            assert!(!rivers.shuts(60, ROWS.start - 2), "caught by it");
            assert!(rivers.running(), "gone by");
            bed.run(1);
            wants = clears(&bed);
        }
        let Some(Act::Move { to, .. }) = wants.first().map(|w| w.act) else {
            panic!("{wants:?}");
        };
        assert_eq!(wants[0].regiment, r);
        let rivers = bed.world.flood().rivers();
        assert!(!rivers.on_floodplain(to.x as i32, to.y as i32), "{to}");
    }
}
