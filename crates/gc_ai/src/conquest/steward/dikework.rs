//! Keeping floods off the town (docs/39-water-engine.md, section 12).
//!
//! A town with a wall has its stretches on the floodplain raised to stone
//! before any other, since timber lets the water through (see
//! [`Steward::raise_dike`]). A town on the plain with no stone wall at all
//! draws an **earth bank** round its river side: a front between its
//! buildings and the water, and from each end of it back to the high ground
//! (see [`Steward::bank`]). Troops walk over a bank, so it shuts nobody in.

use gc_sim::drawn::DrawnPath;
use gc_sim::structures::{GATE, GROWN, LINE, Role};
use gc_sim::walls::Line;
use gc_sim::{BuildingId, Command, Refusal, TICKS_PER_SECOND};
use glam::Vec2;

use super::engineer::{Order, tile_mid, tile_of};
use super::{Look, Mine, Steward};
use crate::conquest::Sense;
use crate::conquest::floodland::{Floodland, holds_floods};
use crate::cost::{Planner, timed};
use crate::river::RiverUse;

/// How often it looks whether its town wants a bank, and how many times it
/// lays one out (what a worker or a regiment stood on is drawn again, and
/// what an enemy broke).
const BANK_EVERY: u32 = 30 * TICKS_PER_SECOND;
const BANK_TRIES: u8 = 6;
/// Buildings this near home are its town, tiles, each way.
const TOWN: f32 = 20.0;
/// How far round home it looks at the land, tiles.
const LOOK_ROUND: i32 = 28;
/// How far in front of the buildings, and past each end of them, the bank
/// may stand, tiles: nearest first.
const ROOM: [i32; 4] = [2, 3, 4, 1];
/// The longest bank it draws, tiles, and the longest line of one order.
const BANK_MOST: usize = 72;
const LINE_MOST: usize = 30;
/// How often it looks whether a wall wants raising against the river, and
/// the Grub it wants spare first.
const RAISE_EVERY: u32 = 10 * TICKS_PER_SECOND;
const RAISE_SPARE: u32 = 250;

/// The bank it is drawing, and when it looks next.
#[derive(Clone, Debug, Default)]
pub(super) struct Dikework {
    next_bank: u32,
    lines: Vec<Line>,
    tries: u8,
    next_raise: u32,
}

/// A run of tiles in a row, as lines of [`LINE_MOST`] at most.
pub(super) fn lines_of(run: &[(i32, i32)]) -> impl Iterator<Item = Line> + '_ {
    run.chunks(LINE_MOST).map(|c| Line {
        // (A path has two points at least: one tile alone is drawn from
        // corner to corner of itself.)
        path: match c {
            [t] => {
                let c = |v: i32| (2 * v) as i16;
                DrawnPath::new(&[(c(t.0), c(t.1)), (c(t.0) + 1, c(t.1) + 1)], |_| true)
                    .expect("two points")
            }
            _ => DrawnPath::straight(c[0], c[c.len() - 1]),
        },
        width: 1,
        old: false,
    })
}

/// How many tiles of `lines` are still to be laid; `None` where one can't
/// be (someone standing there will move on).
pub(super) fn still_to_lay(s: &Sense, building: BuildingId, lines: &[Line]) -> Option<usize> {
    let mut n = 0;
    for l in lines {
        for t in s.world.line_fits(s.party, building, l).ok()? {
            if !matches!(t.fits, Ok(()) | Err(Refusal::Crowded | Refusal::Price)) {
                return None;
            }
            n += 1;
        }
    }
    Some(n)
}

impl Steward {
    /// The next line of the bank between its town and the river, laid out
    /// when buildings of it stand where a flood would reach them.
    pub(super) fn bank(&mut self, s: &Sense, look: &Look, home: Vec2, spare: u32) -> Option<Order> {
        if s.river < RiverUse::Times {
            return None;
        }
        let b = s.kit.works(Role::Bank)?;
        if self.dikework.lines.is_empty() {
            if s.now < self.dikework.next_bank || self.dikework.tries >= BANK_TRIES {
                return None;
            }
            self.dikework.next_bank = s.now + BANK_EVERY;
            let stone = |m: &Mine| {
                m.stats.role == Role::Wall && m.stats.flags & GATE == 0 && holds_floods(&m.stats)
            };
            if look.mine.iter().any(stone) {
                return None;
            }
            self.dikework.lines = timed(Planner::Ring, || lay_bank(s, look, home, b.id))?;
            self.dikework.tries += 1;
        }
        let cost = u32::from(b.stats.cost_grub);
        while let Some(&line) = self.dikework.lines.first() {
            let tiles = s.world.line_fits(s.party, b.id, &line).unwrap_or_default();
            let n = tiles.iter().filter(|t| t.fits.is_ok()).count() as u32;
            if n > 0 {
                if spare < cost * n {
                    return None;
                }
                let grown = b.stats.flags & GROWN != 0;
                let worker = self.hands(s, look, grown, line.path.ends().0)?;
                self.dikework.lines.remove(0);
                let order = Command::DrawLine {
                    regiment: worker,
                    building: b.id,
                    path: line.path,
                    width: line.width,
                };
                return Some((order, worker));
            }
            self.dikework.lines.remove(0);
        }
        None
    }

    /// Raise a stretch of its own wall to stone where a flood would come
    /// through it on to the land behind: the one nearest the water first.
    pub(super) fn raise_dike(
        &mut self,
        s: &Sense,
        look: &Look,
        home: Vec2,
        spare: u32,
    ) -> Option<Order> {
        if spare < RAISE_SPARE || s.now < self.dikework.next_raise {
            return None;
        }
        self.dikework.next_raise = s.now + RAISE_EVERY;
        let rivers = s.world.flood().rivers();
        let timber: Vec<&Mine> = (look.mine.iter())
            .filter(|m| m.finished() && m.stats.role == Role::Wall && m.stats.flags & LINE != 0)
            .filter(|m| !holds_floods(&m.stats) && m.view.upgrading.is_none())
            .filter(|m| rivers.on_floodplain(m.view.tile.0, m.view.tile.1))
            .collect();
        if timber.is_empty() {
            return None;
        }
        let land = Floodland::round(s.world, s.party, tile_of(home), LOOK_ROUND)?;
        let square = [
            home.x as i32 - LOOK_ROUND,
            home.y as i32 - LOOK_ROUND,
            2 * LOOK_ROUND + 1,
            2 * LOOK_ROUND + 1,
        ];
        let water: Vec<Vec2> = rivers.waterside(square).map(tile_mid).collect();
        let off = |m: &Mine| {
            let d = water.iter().map(|w| w.distance_squared(m.at()));
            d.fold(f32::INFINITY, f32::min)
        };
        let (_, m) = (timber.into_iter())
            .filter(|m| {
                // The land just behind it, toward home.
                let inward = (home - m.at()).normalize_or_zero();
                let behind = tile_of(m.at() + inward * 2.0);
                land.low(behind) && land.floods([behind.0, behind.1, 1, 1])
            })
            .map(|m| (off(m), m))
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let raise = s.world.wall_level(s.party, m.view.handle).ok()?;
        if !raise.afford || spare < raise.grub {
            return None;
        }
        let grown = (s.kit.building(raise.to)).is_some_and(|b| b.stats.flags & GROWN != 0);
        let worker = self.hands(s, look, grown, m.view.tile)?;
        let order = Command::RaiseWall {
            structure: m.view.handle,
            regiment: worker,
        };
        Some((order, worker))
    }
}

/// The bank that keeps a flood off every building of the town with the
/// fewest tiles: along the river side of those a flood would reach, and
/// back from both ends to the high ground. `None` where none does, or
/// all of it is laid.
fn lay_bank(s: &Sense, look: &Look, home: Vec2, bank: BuildingId) -> Option<Vec<Line>> {
    let land = Floodland::round(s.world, s.party, tile_of(home), LOOK_ROUND)?;
    let feet: Vec<[i32; 4]> = (look.mine.iter())
        .filter(|m| (m.at() - home).abs().max_element() <= TOWN && worth_keeping(m.stats.role))
        .map(|m| {
            let (x, y) = m.view.tile;
            [x, y, i32::from(m.view.width), i32::from(m.view.depth)]
        })
        .filter(|&f| land.floods(f))
        .collect();
    let (x0, y0) = (
        feet.iter().map(|f| f[0]).min()?,
        feet.iter().map(|f| f[1]).min()?,
    );
    let (x1, y1) = (
        feet.iter().map(|f| f[0] + f[2] - 1).max()?,
        feet.iter().map(|f| f[1] + f[3] - 1).max()?,
    );
    // Which way the water is: the way to the nearest of it.
    let rivers = s.world.flood().rivers();
    let round = [
        x0 - LOOK_ROUND,
        y0 - LOOK_ROUND,
        x1 - x0 + 2 * LOOK_ROUND,
        y1 - y0 + 2 * LOOK_ROUND,
    ];
    let (dx, dy) = (rivers.waterside(round))
        .map(|(x, y)| (x - x.clamp(x0, x1), y - y.clamp(y0, y1)))
        .min_by_key(|&(dx, dy)| (dx * dx + dy * dy, dx, dy))?;
    // Along the river (`a`, from `a0` to `a1`) and out toward it (`o`).
    let upright = dx.abs() > dy.abs();
    let out = if upright { dx.signum() } else { dy.signum() };
    if out == 0 {
        return None;
    }
    let tile = |a: i32, o: i32| if upright { (o, a) } else { (a, o) };
    let (a0, a1, edge) = match (upright, out > 0) {
        (true, true) => (y0, y1, x1),
        (true, false) => (y0, y1, x0),
        (false, true) => (x0, x1, y1),
        (false, false) => (x0, x1, y0),
    };
    let plain = |t: (i32, i32)| rivers.on_floodplain(t.0, t.1);
    // From the front back to the first tile off the plain.
    let leg = |a: i32, front: i32| {
        let run: Vec<(i32, i32)> = (1..=2 * LOOK_ROUND)
            .map(|k| tile(a, front - out * k))
            .take_while(|&t| plain(t))
            .collect();
        (run.len() < 2 * LOOK_ROUND as usize).then_some(run)
    };
    let mut best: Option<(usize, Vec<Line>)> = None;
    for ahead in ROOM {
        let front = edge + out * ahead;
        for past in ROOM {
            let (from, to) = (a0 - past, a1 + past);
            let (Some(near), Some(far)) = (leg(from, front), leg(to, front)) else {
                continue;
            };
            // (Its ends may lie on high ground already.)
            let mut row: Vec<_> = (from..=to).map(|a| tile(a, front)).collect();
            while row.last().is_some_and(|&t| !plain(t)) {
                row.pop();
            }
            let row = &row[row.iter().position(|&t| plain(t)).unwrap_or(row.len())..];
            let all: Vec<(i32, i32)> = [row, &near, &far].concat();
            if all.len() > BANK_MOST || !land.kept_by(&all, &feet) {
                continue;
            }
            let runs = [row, &near, &far].map(lines_of);
            let lines: Vec<Line> = runs.into_iter().flatten().collect();
            if let Some(n) = still_to_lay(s, bank, &lines)
                && best.as_ref().is_none_or(|b| n < b.0)
            {
                best = Some((n, lines));
            }
        }
    }
    best.filter(|b| b.0 > 0).map(|b| b.1)
}

/// Whether a bank is drawn for a building of `role`: any that isn't itself
/// a work.
fn worth_keeping(role: Role) -> bool {
    matches!(
        role,
        Role::Main
            | Role::Outpost
            | Role::Housing
            | Role::Economy
            | Role::Production
            | Role::Tech
            | Role::Heroes
            | Role::Defence
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::testbed::{BARRACKS, Bed, HOME, HOUSE, Land, PALISADE, STONE, WORKER};
    use crate::difficulty::Difficulty;

    fn wide() -> Bed {
        Bed::new(Land {
            plain: 12,
            ..Land::default()
        })
    }

    #[test]
    fn a_town_on_the_plain_draws_a_bank_that_keeps_it_dry() {
        let mut bed = wide();
        let feet = [[46, 38, 1, 1], [50, 37, 3, 3]];
        bed.building(0, HOUSE, (46, 38));
        bed.building(0, BARRACKS, (50, 37));
        for k in 0..3 {
            bed.regiment(0, WORKER, (44 + 4 * k, 32));
        }
        let mut st = Steward {
            home: Some(HOME),
            ..Steward::new()
        };
        // A Recruit lets the river come.
        let s = bed.sense(Difficulty::Recruit);
        assert!(st.bank(&s, &st.look(&s).unwrap(), HOME, 2000).is_none());
        let s = bed.sense(Difficulty::Veteran);
        assert!(
            st.bank(&s, &st.look(&s).unwrap(), HOME, 5).is_none(),
            "too dear"
        );
        for _ in 0..60 {
            let s = bed.sense(Difficulty::Veteran);
            let look = st.look(&s).unwrap();
            if let Some((order, _)) = st.bank(&s, &look, HOME, 2000) {
                bed.order(0, order);
            }
            bed.run(5);
        }
        let land = Floodland::round(&bed.world, 0, (48, 38), LOOK_ROUND).unwrap();
        assert!(!feet.iter().any(|&f| land.floods(f)), "kept dry");
        assert!(land.floods([30, 38, 1, 1]));
        // Done, it draws no more.
        let s = bed.sense(Difficulty::Veteran);
        st.dikework.next_bank = 0;
        assert!(st.bank(&s, &st.look(&s).unwrap(), HOME, 2000).is_none());
    }

    #[test]
    fn timber_on_the_floodplain_is_raised_to_stone_first() {
        let mut bed = wide();
        let row = 41;
        bed.line(0, PALISADE, ((40, 20), (52, 20)), 1);
        bed.line(0, PALISADE, ((42, row), (54, row)), 1);
        bed.regiment(0, WORKER, (48, 32));
        let mut st = Steward {
            home: Some(HOME),
            ..Steward::new()
        };
        let s = bed.sense(Difficulty::General);
        let look = st.look(&s).unwrap();
        assert!(st.raise_dike(&s, &look, HOME, 100).is_none(), "too poor");
        let (order, _) = st.raise_dike(&s, &look, HOME, 2000).expect("raises it");
        let Command::RaiseWall { structure, .. } = order else {
            panic!("{order:?}");
        };
        let raised = look.mine.iter().find(|m| m.view.handle == structure);
        assert_eq!(raised.unwrap().view.tile.1, row, "the one by the river");
        assert!(bed.order(0, order));
        bed.run(60);
        // Stone now: the other wall, on high ground, isn't its business.
        let s = bed.sense(Difficulty::General);
        let look = st.look(&s).unwrap();
        assert!(look.mine.iter().any(|m| m.view.building == STONE));
        st.dikework.next_raise = 0;
        assert!(st.raise_dike(&s, &look, HOME, 2000).is_none());
    }
}
