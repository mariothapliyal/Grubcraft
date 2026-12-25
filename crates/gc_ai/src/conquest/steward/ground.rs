//! Ground it won't send a worker to build on: by a start that is an
//! enemy's for all it knows, and where one of its workers has just died.
//! The Choir, whose next seep needs no hall by it, sent its Tuners one after
//! another to the seeps of an enemy it had not found yet.

use gc_sim::{RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::super::{Sense, other_starts, spymaster};
use super::{Look, Steward};
use crate::perception::{Seen, v2};

/// The ground of a start: its seeps, and what is built by them.
const START_GROUND: f32 = 45.0;
/// It knows whether anyone lives at a start once a regiment of its own has
/// been this near (what it saw there keeps it off, see
/// `Steward::expansion_site`).
const LOOKED: f32 = 20.0;
/// From this tick it takes its chance at one nobody has been to: a level
/// that never scouts would run out of seeps beside an empty start.
const CHANCE: u32 = 15 * 60 * TICKS_PER_SECOND;
/// How far from where a worker died, and for how long, none is sent.
const GRAVE: f32 = 18.0;
const GRAVE_TICKS: u32 = 150 * TICKS_PER_SECOND;
/// Its killers are this near.
const KILLERS: f32 = 20.0;
/// But at home, within this of a hall, they build on.
const HOME: f32 = 24.0;

/// What it knows of the ground (see the module).
#[derive(Clone, Debug, Default)]
pub(super) struct Ground {
    /// The other starts nobody of its own has been to, and no friend's
    /// town stands on.
    unknown: Option<Vec<Vec2>>,
    /// Its workers and where they last stood.
    workers: Vec<(RegimentHandle, Vec2)>,
    /// Where workers died, and until when none is sent there.
    graves: Vec<(Vec2, u32)>,
}

impl Ground {
    /// Take in what has changed since the last think.
    pub(super) fn update(&mut self, s: &Sense, look: &Look, home: Vec2) {
        let unknown = (self.unknown).get_or_insert_with(|| other_starts(s, home).collect());
        let mine = || (s.view.regiments.iter()).filter(|r| r.owner == s.party);
        let friends: Vec<Vec2> = (s.world.structures().into_iter())
            .flat_map(gc_sim::Structures::iter)
            .filter(|v| spymaster::friendly(s, Some(v.owner)))
            .map(|v| v2(v.centre()))
            .collect();
        unknown.retain(|st| {
            s.now < CHANCE
                && mine().all(|r| r.pos.distance(*st) > LOOKED)
                && friends.iter().all(|f| f.distance(*st) > LOOKED)
        });
        self.graves.retain(|g| s.now < g.1);
        for &(h, at) in &self.workers {
            // (Not one the Brood grew into a building.)
            let foe = |r: &&Seen| s.view.rival(s.party, r.owner) && r.pos.distance(at) <= KILLERS;
            if s.view.get(h).is_none() && s.view.regiments.iter().any(|r| foe(&r)) {
                self.graves.push((at, s.now + GRAVE_TICKS));
            }
        }
        self.workers.clear();
        (self.workers).extend(look.workers.iter().map(|w| (w.handle, w.pos)));
    }

    /// Whether `p` is by a start that is an enemy's for all it knows.
    fn enemy_start(&self, p: Vec2) -> bool {
        (self.unknown.iter().flatten()).any(|st| st.distance(p) <= START_GROUND)
    }
}

impl Steward {
    /// Whether a worker died by `p` a while ago, and it is not at home.
    pub(super) fn deadly(&self, look: &Look, p: Vec2) -> bool {
        let halls = || {
            (look.mine.iter())
                .filter(|m| m.finished() && m.stats.role == gc_sim::structures::Role::Main)
        };
        self.ground.graves.iter().any(|g| g.0.distance(p) <= GRAVE)
            && halls().all(|m| m.at().distance(p) > HOME)
    }

    /// Whether to start nothing new at `p`.
    pub(super) fn shuns(&self, look: &Look, p: Vec2) -> bool {
        self.ground.enemy_start(p) || self.deadly(look, p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::testbed::{Bed, ENEMY, FOOT, HOME, Land, WORKER};
    use crate::difficulty::Difficulty;
    use gc_sim::Command;

    /// `st` takes in the ground of `bed`; whether it shuns each of `at`.
    fn shuns<const N: usize>(st: &mut Steward, bed: &Bed, at: [Vec2; N]) -> [bool; N] {
        let s = bed.sense(Difficulty::Veteran);
        let look = st.look(&s).unwrap();
        st.ground.update(&s, &look, HOME);
        at.map(|p| st.shuns(&look, p))
    }

    #[test]
    fn nobody_builds_by_a_start_it_has_not_been_to() {
        let mut bed = Bed::new(Land::default());
        let mut st = Steward::default();
        let by_them = ENEMY + Vec2::new(12.0, -4.0);
        assert_eq!(shuns(&mut st, &bed, [by_them, HOME]), [true, false]);
        // Once it has been there, what it saw is what counts.
        let scout = bed.regiment(0, FOOT, (48, 66));
        assert_eq!(shuns(&mut st, &bed, [by_them]), [false]);
        assert!(bed.order(0, Command::RemoveRegiment { regiment: scout }));
        assert_eq!(shuns(&mut st, &bed, [by_them]), [false]);
    }

    #[test]
    fn nobody_follows_a_worker_to_its_grave_for_a_while() {
        let mut bed = Bed::new(Land::default());
        let mut st = Steward::default();
        let (out, at) = ((88, 30), Vec2::new(86.5, 32.5));
        let lose = |bed: &mut Bed, st: &mut Steward| {
            let w = bed.regiment(0, WORKER, out);
            assert_eq!(shuns(st, bed, [at]), [false]);
            assert!(bed.order(0, Command::RemoveRegiment { regiment: w }));
        };
        // Gone with no enemy near (the Brood's grow into buildings).
        lose(&mut bed, &mut st);
        assert_eq!(shuns(&mut st, &bed, [at]), [false]);
        let foe = bed.regiment(1, FOOT, (88, 36));
        lose(&mut bed, &mut st);
        assert_eq!(shuns(&mut st, &bed, [at, HOME]), [true, false]);
        assert!(bed.order(1, Command::RemoveRegiment { regiment: foe }));
        bed.run(GRAVE_TICKS / TICKS_PER_SECOND + 1);
        assert_eq!(shuns(&mut st, &bed, [at]), [false]);
    }
}
