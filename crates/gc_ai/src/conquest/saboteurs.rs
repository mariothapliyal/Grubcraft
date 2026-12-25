//! The Saboteurs: two fast regiments the Marshal lends out to break a dam
//! that holds water over its side's heads, or to fill in the place an
//! enemy's moat is fed (docs/39-water-engine.md, sections 10 and 13).
//!
//! A General or Warlord with an army at its rally point looks for an enemy
//! dam it has seen, filling or loaded, or the intake of a moat, within
//! [`REACH`] with no fighter or tower known by it. A dam whose flood would
//! come down on its own buildings is broken only while there is little water
//! behind it: letting a full reservoir go is what the enemy wants. The
//! party knocks its target down and goes back to the army; it runs for it
//! when it is outmatched, and comes back when the army needs it.

use gc_sim::rivers::dams::DAM_CREST;
use gc_sim::structures::{Role, StructureHandle};
use gc_sim::{RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::spymaster::{self, Sighted};
use super::{Sense, march_load};
use crate::orders::{Act, ROUTINE, Want};
use crate::perception::Seen;
use crate::river::{RiverUse, below_dam};

/// Regiments in the party, and the fewest waiting at the rally point for it
/// to go.
const PARTY: usize = 2;
const MIN_WAITING: usize = 5;
/// The farthest from the rally point a target lies, tiles.
const REACH: f32 = 70.0;
/// A target with a rival fighter known this near is left alone, tiles.
const CLEAR: f32 = 20.0;
/// The walk there and the work: twice the way at its pace and this.
const SLACK_SECS: u32 = 90;
/// Ticks between its looks for a target, and between trips.
const LOOK_EVERY: u32 = 10 * TICKS_PER_SECOND;
const COOLDOWN: u32 = 90 * TICKS_PER_SECOND;
/// Within this many tiles of its target it goes for it, not only there.
const AT_TARGET: f32 = 10.0;
/// The most places a moat may be fed at for filling one in to be worth it.
const MOST_INTAKES: usize = 2;
/// The group of its moves (the Pilgrim's is `u32::MAX - 12`).
const GROUP: u32 = u32::MAX - 13;

/// A trip under way.
#[derive(Clone, Copy, Debug)]
struct Trip {
    target: StructureHandle,
    at: Vec2,
    ends: u32,
}

#[derive(Default)]
pub struct Saboteurs {
    regiments: Vec<RegimentHandle>,
    trip: Option<Trip>,
    next: u32,
}

impl Saboteurs {
    /// The regiments it has taken: the army leaves them alone.
    pub fn regiments(&self) -> &[RegimentHandle] {
        &self.regiments
    }

    /// Keep the trip up to date; what is new, for the journal. `waiting`
    /// are the army's regiments at the rally point with nothing to do;
    /// `recall` is set when the army needs them back.
    pub fn update(
        &mut self,
        s: &Sense,
        waiting: &[&Seen],
        rally: Option<Vec2>,
        recall: bool,
    ) -> Option<String> {
        if s.river < RiverUse::Uses {
            return None;
        }
        if let Some(t) = self.trip {
            let standing =
                (s.world.structures()).is_some_and(|st| st.recall(s.party, t.target).is_some());
            let party: Vec<&Seen> = (self.regiments.iter())
                .filter_map(|&h| s.view.get(h))
                .collect();
            let beaten = party.is_empty() || spymaster::outmatched(s, &party).is_some();
            if standing && !beaten && !recall && s.now < t.ends {
                return None;
            }
            self.regiments.clear();
            self.trip = None;
            self.next = s.now + COOLDOWN;
            return (!standing).then(|| "Our raiders have broken their waterworks".to_string());
        }
        if s.now < self.next || recall || waiting.len() < MIN_WAITING {
            return None;
        }
        self.next = s.now + LOOK_EVERY;
        // (A Siege's army has its own business.)
        if s.world.siege_view().is_some() {
            return None;
        }
        let target = target(s, rally?)?;
        let mut free: Vec<&Seen> = (waiting.iter().copied())
            .filter(|r| march_load(s, r) == gc_sim::nav::Load::Foot)
            .collect();
        free.sort_by(|a, b| s.view.pace(b).total_cmp(&s.view.pace(a)));
        free.truncate(PARTY);
        if free.len() < PARTY {
            return None;
        }
        let pace = s.slowest(free.iter().copied());
        let walk = (2.0 * free[0].pos.distance(target.at) / pace) as u32;
        self.regiments = free.iter().map(|r| r.handle).collect();
        self.trip = Some(Trip {
            target: target.handle,
            at: target.at,
            ends: s.now + (walk + SLACK_SECS) * TICKS_PER_SECOND,
        });
        Some(if target.dam {
            "Raiding their dam before it lets its water go".to_string()
        } else {
            "Raiding the head of their moat to run it dry".to_string()
        })
    }

    /// Its regiments' orders.
    pub fn steer(&self, s: &Sense, wants: &mut Vec<Want>) {
        let Some(t) = self.trip else { return };
        for r in self.regiments.iter().filter_map(|&h| s.view.get(h)) {
            wants.push(if r.pos.distance(t.at) <= AT_TARGET {
                Want {
                    regiment: r.handle,
                    act: Act::Siege(t.target),
                    priority: ROUTINE + 1,
                    group: GROUP,
                }
            } else {
                s.walk(r.handle, t.at, ROUTINE, GROUP)
            });
        }
    }
}

/// A waterwork to raid: a dam's tile, or a moat's intake.
#[derive(Clone, Copy, Debug)]
struct Target {
    handle: StructureHandle,
    at: Vec2,
    dam: bool,
}

impl Target {
    fn of(b: &Sighted, dam: bool) -> Target {
        Target {
            handle: b.handle,
            at: b.at,
            dam,
        }
    }
}

/// The waterwork of its enemies' to raid from `from`: the nearest it may.
fn target(s: &Sense, from: Vec2) -> Option<Target> {
    let rivers = s.world.flood().rivers();
    if rivers.dams().is_empty() && s.world.channels().next().is_none() {
        return None;
    }
    let seen = spymaster::enemy_sighted(s);
    let st = s.world.structures()?;
    let mut found: Vec<Target> = Vec::new();
    for (k, d) in rivers.dams().iter().enumerate() {
        let theirs = (s.world.dam_worker(k)).is_some_and(|p| s.view.rival(s.party, p));
        if !theirs || !d.holding() {
            continue;
        }
        let below = below_dam(rivers, d.stretch());
        let ours_below = st.iter().any(|v| {
            let (x, y) = v.tile;
            v.owner == s.party
                && rivers.on_floodplain(x, y)
                && (rivers.stretch_at(x, y)).is_some_and(|t| below.contains(&t))
        });
        if ours_below && rivers.dam_level(k) >= DAM_CREST / 3 {
            continue;
        }
        // Its tile over the river nearest.
        let tile = (seen.iter())
            .filter(|b| d.tiles().contains(&b.handle) && s.terrain.water(b.at))
            .min_by(|a, b| a.at.distance(from).total_cmp(&b.at.distance(from)));
        found.extend(tile.map(|b| Target::of(b, true)));
    }
    let intakes: Vec<&Sighted> = (seen.iter())
        .filter(|b| b.role == Role::Channel)
        .filter(|b| (s.world).channel_fed(b.at.x.floor() as i32, b.at.y.floor() as i32))
        .collect();
    if intakes.len() <= MOST_INTAKES {
        found.extend(intakes.into_iter().map(|b| Target::of(b, false)));
    }
    let foes: Vec<Vec2> = spymaster::enemy_army(s).map(|r| r.pos).collect();
    let quiet = |at: Vec2| {
        foes.iter().all(|f| f.distance(at) > CLEAR)
            && !(seen.iter()).any(|t| t.attack.is_some() && t.reaches(at, 2.0))
    };
    (found.into_iter())
        .filter(|t| t.at.distance(from) <= REACH && quiet(t.at))
        .min_by(|a, b| a.at.distance(from).total_cmp(&b.at.distance(from)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::testbed::{Bed, CHANNEL, FOOT, HOUSE, Land, RIVER};
    use crate::difficulty::Difficulty;

    /// Six regiments waiting by the river, and what the Saboteurs want of
    /// them.
    fn sends(bed: &mut Bed, level: Difficulty) -> Vec<Want> {
        if !bed.view.regiments.iter().any(|r| r.unit == FOOT) {
            for x in 0..6 {
                bed.regiment(0, FOOT, (36 + 4 * x, 36));
            }
        }
        let s = bed.sense(level);
        let waiting: Vec<&Seen> = (s.view.regiments.iter())
            .filter(|r| r.owner == 0 && r.unit == FOOT)
            .collect();
        let mut party = Saboteurs::default();
        let note = party.update(&s, &waiting, Some(Vec2::new(46.0, 36.0)), false);
        assert_eq!(note.is_some(), party.regiments().len() == PARTY);
        let mut wants = Vec::new();
        party.steer(&s, &mut wants);
        wants
    }

    #[test]
    fn a_small_party_goes_for_an_unguarded_dam_that_is_filling() {
        let mut bed = Bed::new(Land {
            plain: 5,
            ..Land::default()
        });
        bed.dam_at(1, 30);
        assert_eq!(sends(&mut bed, Difficulty::Veteran).len(), 0);
        assert_eq!(sends(&mut bed, Difficulty::General).len(), PARTY);
        // Its water would come down on a house of ours once there is much.
        bed.building(0, HOUSE, (60, RIVER.start - 3));
        assert_eq!(sends(&mut bed, Difficulty::General).len(), PARTY);
        while bed.world.flood().rivers().dam_level(0) < DAM_CREST / 2 {
            bed.run(10);
        }
        assert_eq!(sends(&mut bed, Difficulty::General).len(), 0);
    }

    #[test]
    fn it_leaves_a_guarded_one_and_fills_in_a_moats_head() {
        let mut bed = Bed::new(Land::default());
        bed.line(1, CHANNEL, ((60, RIVER.end + 6), (60, RIVER.end)), 1);
        let wants = sends(&mut bed, Difficulty::Warlord);
        assert_eq!(wants.len(), PARTY);
        bed.regiment(1, FOOT, (64, RIVER.end + 8));
        assert_eq!(sends(&mut bed, Difficulty::Warlord).len(), 0, "guarded");
    }
}
