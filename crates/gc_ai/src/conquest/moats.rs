//! Getting an attack over an enemy's moat (docs/39-water-engine.md, section
//! 13). Nobody walks through a full channel, so what lies behind one is
//! reached by the causeway before its gate, or by a place filled in.
//!
//! An attack with a moat before it goes for the gate, whose causeway the
//! sim's own paths lead over. Where no way leads round or over it, one foot
//! regiment fills in the few tiles in its way (striking them, as it would a
//! wall) while the rest, siege kit and all, wait out of the way; then
//! everybody goes by there. A crew that gets nowhere in [`FILL_MOST`] is
//! called off and the attack goes on as if there were no moat. A Recruit
//! doesn't see to it at all.

use std::collections::BTreeSet;

use gc_sim::nav::Load;
use gc_sim::structures::Role;
use gc_sim::{RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::spymaster;
use super::{Sense, march_load};
use crate::orders::{Act, Want};
use crate::perception::{Seen, to_fx_vec};
use crate::river::{RiverUse, tile_mid};

/// The longest a place is worked at, and how long it is then left.
const FILL_MOST: u32 = 120 * TICKS_PER_SECOND;
const REST: u32 = 180 * TICKS_PER_SECOND;
/// The most tiles deep a moat is filled in.
const DEEPEST: usize = 4;
/// The fewest tiles filled in: one side by side with a lone one, so ranks
/// and engines get by.
const FEWEST: usize = 2;
/// How far short of it the rest wait, tiles.
const BACK: f32 = 9.0;
/// Its orders go before the army's own.
const PRIORITY: u8 = 3;

/// The place being filled in.
#[derive(Clone, Debug)]
struct Fill {
    /// Its tiles, the attackers' side first.
    tiles: Vec<(i32, i32)>,
    crew: RegimentHandle,
    /// Where the rest wait, and which way the moat is from there.
    hold: Vec2,
    ahead: Vec2,
    since: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Moats {
    fill: Option<Fill>,
    rest_until: u32,
}

/// How the way to a place stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// No moat lies before it.
    Open,
    /// One does, and there is a way over: by the gate's causeway, round
    /// it, or by a place filled in.
    Over,
    /// `crew` is filling a place in: the rest wait at `hold`, facing
    /// `ahead`.
    Filling {
        crew: RegimentHandle,
        hold: Vec2,
        ahead: Vec2,
    },
}

/// The full channel tiles of its enemies' its side has seen: those a
/// causeway covers too, or without them (`open`).
pub fn full_moats(s: &Sense, open: bool) -> BTreeSet<(i32, i32)> {
    let seen = spymaster::enemy_channels(s);
    if seen.is_empty() {
        return BTreeSet::new();
    }
    let full: BTreeSet<(i32, i32)> = (s.world.channels())
        .filter(|&(_, wet, covered)| wet && !(open && covered))
        .map(|c| c.0)
        .collect();
    seen.into_iter().filter(|t| full.contains(t)).collect()
}

/// The first tile of `moat` on the straight way from `from` to `to`.
pub fn first_on_way(moat: &BTreeSet<(i32, i32)>, from: Vec2, to: Vec2) -> Option<(i32, i32)> {
    if moat.is_empty() {
        return None;
    }
    let steps = (from.distance(to) * 4.0).ceil().max(1.0) as i32;
    (0..=steps)
        .map(|k| from.lerp(to, k as f32 / steps as f32))
        .map(|p| (p.x.floor() as i32, p.y.floor() as i32))
        .find(|t| moat.contains(t))
}

/// A place in a moat: its tiles, and the tile beyond them.
type Place = (Vec<(i32, i32)>, (i32, i32));

/// The tiles to fill in to get through `moat` at `first`, going `step` a
/// tile at a time, and the tile beyond.
fn column(moat: &BTreeSet<(i32, i32)>, first: (i32, i32), step: (i32, i32)) -> Option<Place> {
    let at = |k: i32| (first.0 + step.0 * k, first.1 + step.1 * k);
    let deep = (0..=DEEPEST as i32).find(|&k| !moat.contains(&at(k)))?;
    let mut tiles: Vec<_> = (0..deep).map(at).collect();
    if tiles.len() < FEWEST {
        let beside = [1, -1].map(|k| (first.0 + step.1 * k, first.1 + step.0 * k));
        tiles.extend(beside.into_iter().find(|t| moat.contains(t)));
    }
    Some((tiles, at(deep)))
}

impl Moats {
    /// See to a moat between `going` and `at`: the crew's order, if a
    /// place is to be filled in, goes on `wants`.
    pub fn steer(&mut self, s: &Sense, going: &[&Seen], at: Vec2, wants: &mut Vec<Want>) -> Way {
        if s.river < RiverUse::Times || going.is_empty() {
            return Way::Open;
        }
        let moat = full_moats(s, true);
        if moat.is_empty() {
            self.fill = None;
            return Way::Open;
        }
        if let Some(f) = &self.fill {
            let working = going.iter().any(|r| r.handle == f.crew && !r.broken());
            let late = s.now >= f.since + FILL_MOST;
            if late {
                self.rest_until = s.now + REST;
            }
            if late || !working || !f.tiles.iter().any(|t| moat.contains(t)) {
                self.fill = None;
            }
        }
        if self.fill.is_none() {
            let mid = going.iter().map(|r| r.pos).sum::<Vec2>() / going.len() as f32;
            let Some(first) = first_on_way(&moat, mid, at) else {
                return Way::Open;
            };
            if s.now < self.rest_until {
                return Way::Over;
            }
            // Straight through it, the way that goes most toward `at`.
            let d = at - mid;
            let (h, v) = ((d.x.signum() as i32, 0), (0, d.y.signum() as i32));
            let steps = if d.x.abs() > d.y.abs() {
                [h, v]
            } else {
                [v, h]
            };
            let nav = s.world.nav();
            let found = (steps.into_iter())
                .filter_map(|step| Some((step, column(&moat, first, step)?)))
                .min_by_key(|(_, (tiles, _))| tiles.len());
            let Some((step, (tiles, beyond))) = found else {
                return Way::Over;
            };
            let mut foot: Vec<&Seen> = (going.iter().copied())
                .filter(|r| march_load(s, r) == Load::Foot && !r.engaged && !r.broken())
                .collect();
            let near = tile_mid(first);
            foot.sort_by(|a, b| a.pos.distance(near).total_cmp(&b.pos.distance(near)));
            let there = to_fx_vec(tile_mid(beyond));
            let round = |r: &&Seen| nav.joined(s.party, to_fx_vec(r.pos), there);
            let Some(crew) = foot.first().filter(|r| !round(r)) else {
                return Way::Over;
            };
            let ahead = Vec2::new(step.0 as f32, step.1 as f32);
            let hold = near - ahead * BACK;
            self.fill = Some(Fill {
                tiles,
                crew: crew.handle,
                hold: s.terrain.nearest_walkable(hold, 4.0).unwrap_or(crew.pos),
                ahead,
                since: s.now,
            });
        }
        let Some(f) = &self.fill else {
            return Way::Over;
        };
        let next = f.tiles.iter().find(|t| moat.contains(t));
        let target = next.and_then(|&t| {
            let st = s.world.structures()?;
            let mut channels = spymaster::enemy_sighted(s).into_iter();
            let c = channels.find(|b| {
                b.role == Role::Channel && st.recall(s.party, b.handle).is_some_and(|v| v.tile == t)
            })?;
            Some(c.handle)
        });
        let Some(target) = target else {
            return Way::Over;
        };
        wants.push(Want {
            regiment: f.crew,
            act: Act::Siege(target),
            priority: PRIORITY,
            group: 0,
        });
        Way::Filling {
            crew: f.crew,
            hold: f.hold,
            ahead: f.ahead,
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    #![allow(clippy::single_range_in_vec_init)]
    use super::*;
    use crate::conquest::testbed::{Bed, CHANNEL, ENGINE, FOOT, GATEHOUSE, HOUSE, Land, RIVER};
    use crate::difficulty::Difficulty;

    pub const TARGET: Vec2 = Vec2::new(48.5, 56.5);

    /// An enemy house with a moat round it two tiles wide, fed from the
    /// river, and player 0's foot and engine south of it. With `gate`, a
    /// gate stands before the south side.
    pub fn moated(gate: bool) -> (Bed, RegimentHandle, RegimentHandle) {
        let mut bed = Bed::new(Land {
            fords: &[10..14],
            ..Land::default()
        });
        bed.building(1, HOUSE, (48, 56));
        if gate {
            let gate = gc_sim::Command::SpawnStructure {
                building: GATEHOUSE,
                tile: (47, 59),
                turn: 1,
            };
            assert!(bed.order(1, gate));
        }
        let (top, foot) = (RIVER.end, 63);
        for (x0, x1) in [(42, 55), (43, 54)] {
            let low = foot - (x0 - 42);
            bed.line(1, CHANNEL, ((x0, top), (x0, low)), 1);
            bed.line(1, CHANNEL, ((x1, top), (x1, low)), 1);
            bed.line(1, CHANNEL, ((x0 + 1, low), (x1 - 1, low)), 1);
        }
        let foot = bed.regiment(0, FOOT, (48, 70));
        let engine = bed.regiment(0, ENGINE, (52, 72));
        bed.run(2);
        (bed, foot, engine)
    }

    #[test]
    fn a_crew_fills_a_place_in_where_no_way_leads_over() {
        let (mut bed, foot, engine) = moated(false);
        assert!(bed.world.channels().filter(|c| c.1).count() > 40);
        let mut moats = Moats::default();
        let joined = |bed: &Bed| {
            let from = bed.view.get(foot).unwrap().pos;
            let inside = to_fx_vec(Vec2::new(48.5, 58.5));
            let nav = bed.world.nav();
            let engine = gc_sim::nav::tread(0, Load::Engine);
            (
                nav.joined(0, to_fx_vec(from), inside),
                nav.joined(engine, to_fx_vec(from), inside),
            )
        };
        assert_eq!(joined(&bed), (false, false));
        {
            let s = bed.sense(Difficulty::Recruit);
            let going = [s.view.get(foot).unwrap()];
            let way = Moats::default().steer(&s, &going, TARGET, &mut Vec::new());
            assert_eq!(way, Way::Open, "a Recruit doesn't see to it");
        }
        let mut filled = false;
        for k in 0..100 {
            let mut wants = Vec::new();
            let way = {
                let s = bed.sense(Difficulty::Veteran);
                let going = [s.view.get(foot).unwrap(), s.view.get(engine).unwrap()];
                moats.steer(&s, &going, TARGET, &mut wants)
            };
            match way {
                Way::Filling { crew, hold, .. } => {
                    assert_eq!(crew, foot, "not the engine");
                    assert!(hold.y > 66.0, "{hold:?}");
                }
                _ => {
                    assert!(k > 0 && wants.is_empty());
                    filled = true;
                    break;
                }
            }
            let [
                Want {
                    act: Act::Siege(t), ..
                },
            ] = wants[..]
            else {
                panic!("{wants:?}");
            };
            let attack = gc_sim::Command::AttackStructure {
                regiment: foot,
                structure: t,
            };
            if bed.world.siege_target(foot) != Some(t) {
                assert!(bed.order(0, attack));
            }
            bed.run(1);
        }
        assert!(filled, "filled in within {}s", FILL_MOST / TICKS_PER_SECOND);
        assert_eq!(joined(&bed), (true, true), "engines get by there too");
    }

    #[test]
    fn nothing_is_filled_in_where_the_gates_causeway_leads_over() {
        let (mut bed, ..) = moated(true);
        assert!(bed.world.channels().any(|c| c.2), "a causeway");
        // Beside the causeway, a moat still lies before it.
        let foot = bed.regiment(0, FOOT, (44, 70));
        let s = bed.sense(Difficulty::General);
        let mut wants = Vec::new();
        let off = TARGET - Vec2::new(4.0, 0.0);
        let going = [s.view.get(foot).unwrap()];
        let way = Moats::default().steer(&s, &going, off, &mut wants);
        assert_eq!(way, Way::Over);
        assert!(wants.is_empty());
    }

    #[test]
    fn a_crew_that_gets_nowhere_is_called_off() {
        let (bed, foot, _) = moated(false);
        let mut s = bed.sense(Difficulty::General);
        let mut moats = Moats::default();
        let going = [s.view.get(foot).unwrap()];
        let mut look = |s: &Sense| moats.steer(s, &going, TARGET, &mut Vec::new());
        assert!(matches!(look(&s), Way::Filling { .. }));
        s.now += FILL_MOST;
        assert_eq!(look(&s), Way::Over);
        s.now += REST;
        assert!(matches!(look(&s), Way::Filling { .. }), "tried again later");
    }
}
