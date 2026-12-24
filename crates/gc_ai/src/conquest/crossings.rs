//! The Marshal's watch on new ways over a river (docs/39-water-engine.md,
//! sections 11 and 13): a dam that bares the deep channel in front of its
//! town, or a winter that freezes it, opens a road the town's works never
//! faced. While such a crossing lies on its enemies' way to its home, the
//! army waits behind it instead of at its usual rally point (and the
//! barricades and stakes it puts by its rally point go there too); once the
//! water is back it returns.

use glam::Vec2;

use super::Sense;
use crate::river::{RiverUse, leads_over, tile_mid};

/// Ticks between its looks.
const LOOK_EVERY: u32 = 4 * gc_sim::TICKS_PER_SECOND;
/// The farthest from home a crossing it watches lies, tiles, and as a share
/// of the way to the nearest enemy start.
const WATCH_REACH: f32 = 48.0;
const WATCH_SHARE: f32 = 0.5;
/// A crossing is on the enemy's way if going by it is at most this many
/// times the straight way.
const DETOUR: f32 = 1.25;
/// How far behind the crossing the army waits, tiles, and how near its rally
/// point must be to watch it already.
const BEHIND: f32 = 9.0;
const NEAR_ENOUGH: f32 = 12.0;

/// The new way over the river it watches, if any.
#[derive(Clone, Copy, Debug, Default)]
pub struct Crossings {
    next: u32,
    watched: Option<Watched>,
}

#[derive(Clone, Copy, Debug)]
struct Watched {
    /// The crossing's tile on the enemy's way, and what opened it.
    at: (i32, i32),
    by_ice: bool,
    /// The rally point it left, and the one it took up.
    usual: Vec2,
    post: Vec2,
}

impl Crossings {
    /// Look at the rivers now and then: move `rally` behind a crossing that
    /// has opened on the enemy's way to `home`, or back once it has shut.
    /// What it did, for the journal.
    pub fn watch(&mut self, s: &Sense, home: Vec2, rally: &mut Option<Vec2>) -> Option<String> {
        if s.river < RiverUse::Times || s.now < self.next {
            return None;
        }
        self.next = s.now + LOOK_EVERY;
        let usual = (*rally)?;
        let flood = s.world.flood();
        if let Some(w) = self.watched {
            if flood.passable_deep(w.at.0, w.at.1) {
                return None;
            }
            self.watched = None;
            // (A flood or an enemy's dam may have moved it since.)
            if *rally == Some(w.post) {
                *rally = Some(w.usual);
            }
            return Some(match w.by_ice {
                true => "The ice has broken: back to our usual post".to_string(),
                false => "The river runs deep again: back to our usual post".to_string(),
            });
        }
        let (at, by_ice) = opened(s, home)?;
        let post = post_behind(s, tile_mid(at), home)?;
        if usual.distance(tile_mid(at)) <= NEAR_ENOUGH {
            return None;
        }
        self.watched = Some(Watched {
            at,
            by_ice,
            usual,
            post,
        });
        *rally = Some(post);
        Some(match by_ice {
            true => "The river is frozen thick: watching the way over the ice".to_string(),
            false => "The river has run low below a dam: watching the bared crossing".to_string(),
        })
    }
}

/// The tile of deep river, bared or frozen, by which the way from the
/// nearest enemy start to `home` is shortest, and whether it is ice; none if
/// all lie out of its way or far from home.
fn opened(s: &Sense, home: Vec2) -> Option<((i32, i32), bool)> {
    let flood = s.world.flood();
    let (rivers, ice) = (flood.rivers(), flood.ice());
    if !rivers.any_bared() && !ice.thick() {
        return None;
    }
    let enemy = super::nearest_other_start(s, home)?;
    let way = home.distance(enemy);
    let reach = WATCH_REACH.min(WATCH_SHARE * way);
    let bared = rivers.bared_tiles().map(|t| (t, false));
    let frozen = (ice.tiles())
        .filter(|&(x, y)| ice.bears(x, y))
        .map(|t| (t, true));
    (bared.chain(frozen))
        .map(|(t, by_ice)| {
            let p = tile_mid(t);
            (t, by_ice, p.distance(home), p.distance(enemy))
        })
        .filter(|&(t, _, near, far)| {
            near <= reach
                && near + far <= DETOUR * way
                && s.terrain.walkable(tile_mid(t))
                && leads_over(s.terrain, t, |_| false)
        })
        .min_by(|a, b| (a.2 + a.3).total_cmp(&(b.2 + b.3)))
        .map(|(t, by_ice, ..)| (t, by_ice))
}

/// Dry ground [`BEHIND`] tiles from the crossing at `at` on `home`'s side.
fn post_behind(s: &Sense, at: Vec2, home: Vec2) -> Option<Vec2> {
    let back = (home - at).try_normalize()?;
    let rivers = s.world.flood().rivers();
    let dry = |p: Vec2| {
        let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
        !s.terrain.water(p)
            && rivers
                .stretch_at(x, y)
                .is_none_or(|_| rivers.on_floodplain(x, y))
    };
    (s.terrain).nearest_where(at + back * BEHIND, BEHIND - 2.0, dry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::testbed::{Bed, ENEMY, HOME, Land, RIVER};
    use crate::difficulty::Difficulty;

    #[test]
    fn the_army_waits_behind_a_crossing_the_frost_opened_till_the_thaw() {
        let mut bed = Bed::new(Land::frosty());
        let usual = HOME + Vec2::X * 6.0;
        let mut rally = Some(usual);
        let mut watch = Crossings::default();
        let note = watch.watch(&bed.sense(Difficulty::General), HOME, &mut rally);
        assert_eq!((note, rally), (None, Some(usual)), "deep: nothing to watch");
        bed.freeze();
        let mut easy = Crossings::default();
        let note = easy.watch(&bed.sense(Difficulty::Recruit), HOME, &mut rally);
        assert_eq!(note, None, "a Recruit doesn't mind");
        let note = watch.watch(&bed.sense(Difficulty::General), HOME, &mut rally);
        assert!(note.is_some());
        let post = rally.unwrap();
        let bank = RIVER.start as f32;
        assert!(post.y < bank && post.y > bank - 14.0, "on our bank: {post}");
        bed.thaw();
        let note = watch.watch(&bed.sense(Difficulty::General), HOME, &mut rally);
        assert!(note.is_some());
        assert_eq!(rally, Some(usual));
    }

    #[test]
    fn it_watches_a_bed_a_dam_has_bared() {
        let mut bed = Bed::new(Land::default());
        bed.dam_at(1, 20);
        bed.run(150);
        assert!(bed.world.flood().rivers().any_bared(), "runs low");
        let mut rally = Some(HOME);
        let note = Crossings::default().watch(&bed.sense(Difficulty::Veteran), HOME, &mut rally);
        assert!(note.is_some_and(|n| n.contains("run low")));
        assert!(rally.unwrap().distance(HOME) > 4.0);
    }
}
