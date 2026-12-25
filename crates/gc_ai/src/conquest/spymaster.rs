//! The Spymaster (docs/18-ai.md, "Spymaster: perception and belief"): what
//! a Conquest mind believes about each enemy's army. It counts the enemy
//! regiments its side sees now and those it has seen and not seen fall,
//! where it last saw them; it never knows of one it hasn't seen. The
//! battle estimator then weighs that army against its own.

use gc_sim::structures::{BuildingStats, Role, StructureHandle, StructureView, TowerAttack};
use glam::Vec2;

use super::{Sense, steward};
use crate::estimator::{Approach, Force, VOLLEY_PACE, estimate};
use crate::perception::{Seen, TICKS, Tower, fx, v2};
use crate::personality::Faction;

/// How a fight is taken to start, for weighing armies before one: the
/// fronts a little apart, closing at a walk.
const APPROACH: Approach = Approach {
    gap: 15.0,
    closing: 1.5,
};

/// A tower this far beyond its range from a building still shoots into a
/// fight for it, in tiles: an army attacking a base spreads round it.
const TOWER_FIGHT: f32 = 8.0;

/// An enemy building its side has seen and still stands.
pub struct Sighted {
    pub handle: StructureHandle,
    pub at: Vec2,
    pub role: Role,
    /// A gate in a wall (see `gc_sim::gates`).
    pub gate: bool,
    pub owner: u8,
    /// A finished tower's shooting (towers fire, docs/26-fortifications.md).
    pub attack: Option<TowerAttack>,
    /// Hit points it has left.
    pub hp: u32,
    /// Whether its side has seen it (orders reach only buildings seen).
    pub seen: bool,
}

impl Sighted {
    /// How far from its middle a tower shoots, in tiles (0 for a building
    /// that doesn't).
    pub fn range(&self) -> f32 {
        self.attack.map_or(0.0, |a| fx(a.range))
    }

    /// Whether it is a tower that shoots as far as `p`, with `margin`
    /// tiles to spare.
    pub fn reaches(&self, p: Vec2, margin: f32) -> bool {
        self.attack.is_some() && self.at.distance(p) <= self.range() + margin
    }

    /// Hit points a second its volleys take, at the sim's volley pace.
    pub fn dps(&self) -> f32 {
        self.attack.map_or(0.0, |a| {
            f32::from(a.shots) * f32::from(a.damage) * TICKS / f32::from(a.reload_ticks.max(1))
                * VOLLEY_PACE
        })
    }
}

/// Whether `role` is a work rather than a building of a base: a wall or
/// gate, a bridge, dam or siege ramp, stakes, a barricade, a trap, an earth bank or a channel. Those
/// stand out on the approaches, so they say nothing of where a base is or
/// how big.
pub fn is_works(role: Role) -> bool {
    matches!(
        role,
        Role::Wall
            | Role::Bridge
            | Role::Dam
            | Role::Ramp
            | Role::Stakes
            | Role::Barricade
            | Role::Trap
            | Role::Bank
            | Role::Channel
    )
}

/// The channel tiles of its enemies' its side has seen, wet or dry, as
/// `(x, y)`.
pub fn enemy_channels(s: &Sense) -> Vec<(i32, i32)> {
    // (Most matches have none: nothing is looked up then.)
    if s.world.channels().next().is_none() {
        return Vec::new();
    }
    (enemy_sighted(s).iter())
        .filter(|b| b.role == Role::Channel)
        .map(|b| (b.at.x.floor() as i32, b.at.y.floor() as i32))
        .collect()
}

/// The enemy buildings its side has seen that make up their bases: works
/// left out (see [`enemy_sighted`]).
pub fn enemy_buildings(s: &Sense) -> Vec<Sighted> {
    let mut all = enemy_sighted(s);
    all.retain(|b| !is_works(b.role));
    all
}

/// Every enemy building its side has seen, and for all it knows still
/// stands (see `gc_sim::Structures::missed`).
pub fn enemy_sighted(s: &Sense) -> Vec<Sighted> {
    enemy_structures(s, true)
}

/// Every enemy building, `seen` only those its side has seen; unseen
/// ones are known only as a Siege's fortress is (docs/48: an attacker
/// knows the walls it marches on, as the map shows them).
pub fn enemy_structures(s: &Sense, seen: bool) -> Vec<Sighted> {
    sighted(s, |v, _| {
        s.view.rival(s.party, v.owner) && (!seen || v.seen_by(s.party))
    })
}

/// The towers it knows of, anyone's, that shoot at the ground within
/// `about` tiles of `p`: its own side's, and its enemies' it has seen (a
/// besieger's, the fortress's whether it has or not, as
/// [`enemy_structures`] says).
pub fn towers_about(s: &Sense, p: Vec2, about: f32) -> Vec<Tower> {
    let besieging = s.besieging();
    sighted(s, |v, b| {
        b.attack.is_some() && (besieging || v.seen_by(s.party) || !s.view.rival(s.party, v.owner))
    })
    .into_iter()
    .filter(|t| t.reaches(p, about))
    .map(|t| Tower {
        owner: t.owner,
        at: t.at,
        reach: t.range(),
        dps: t.dps(),
        hp: t.hp as f32,
    })
    .collect()
}

/// The buildings `keep` keeps, as it reckons with them.
fn sighted(s: &Sense, keep: impl Fn(&StructureView, &BuildingStats) -> bool) -> Vec<Sighted> {
    let Some(st) = s.world.structures() else {
        return Vec::new();
    };
    let table = st.buildings();
    // One that is gone without its side knowing it still reckons with.
    (st.iter().chain(st.missed(s.party)))
        .filter_map(|v| Some((v, table.get(usize::from(v.building))?)))
        .filter(|(v, b)| keep(v, b))
        .map(|(v, b)| {
            Sighted {
                handle: v.handle,
                at: v2(v.centre()),
                role: b.role,
                gate: b.flags & gc_sim::structures::GATE != 0,
                owner: v.owner,
                // Fog shortens a tower's reach as it does a bow's.
                attack: b.attack.filter(|_| v.finished()).map(|mut a| {
                    a.range = s.view.air.sight(a.range);
                    a
                }),
                hp: v.hp,
                seen: v.seen_by(s.party),
            }
        })
        .collect()
}

/// The enemy fighters in sight now within `reach` of any of `points`.
pub fn fighters_near<'a>(
    s: &'a Sense,
    points: &'a [Vec2],
    reach: f32,
) -> impl Iterator<Item = &'a Seen> + 'a {
    s.view.regiments.iter().filter(move |r| {
        s.view.rival(s.party, r.owner)
            && !r.broken()
            && !s.kit.all_workers.contains(&r.unit)
            && points.iter().any(|p| p.distance(r.pos) <= reach)
    })
}

/// Enemy regiments in sight that fight and have not broken.
pub fn foes_in_sight<'a>(s: &'a Sense) -> impl Iterator<Item = &'a Seen> + Clone {
    (s.view.regiments.iter())
        .filter(|r| s.view.rival(s.party, r.owner) && !r.broken() && fights(s, r))
}

/// How near enemy fighters in sight must be to threaten a small party
/// out on its own (a scout, raiders), tiles.
const DANGER: f32 = 22.0;

/// Where the nearest enemy fighter in sight stands, if those within
/// [`DANGER`] of any of `mine` have more supply than `mine`: a lone enemy
/// no bigger (another side's scout) is let pass, or two scouts would turn
/// each other back for ever.
pub fn outmatched(s: &Sense, mine: &[&Seen]) -> Option<Vec2> {
    let at: Vec<Vec2> = mine.iter().map(|r| r.pos).collect();
    let near: Vec<&Seen> = fighters_near(s, &at, DANGER).collect();
    if s.kit.supply_of(near.iter().copied()) <= s.kit.supply_of(mine.iter().copied()) {
        return None;
    }
    let from = crate::captain::helpers::centroid(mine);
    near.iter()
        .map(|r| r.pos)
        .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
}

/// Every fighting regiment it knows of, of any side: those in sight now
/// and those it remembers, where it last saw them. Workers and the broken
/// don't count.
fn known<'a>(s: &'a Sense) -> impl Iterator<Item = &'a Seen> + 'a {
    s.view
        .regiments
        .iter()
        .chain(s.view.last_seen())
        .filter(|r| !r.broken() && !s.kit.all_workers.contains(&r.unit))
}

/// The fighting regiments of `owner` it knows of.
pub fn army_of<'a>(s: &'a Sense, owner: u8) -> impl Iterator<Item = &'a Seen> + 'a {
    known(s).filter(move |r| r.owner == owner)
}

/// The army it weighs an attack on `owner` against: the regiments it knows
/// of, and for a level that reckons on what it hasn't seen
/// ([`super::strategy::Strategy::reckons`]) as many more like them as a
/// steady player would have by now. Weighed against the two regiments it
/// had met, an attack on six looked a sure thing.
pub fn likely_army<'a>(s: &'a Sense, owner: u8) -> Vec<&'a Seen> {
    let mut army: Vec<&Seen> = army_of(s, owner).collect();
    let mut supply = s.kit.supply_of(army.iter().copied());
    if !s.plan.reckons || supply <= 0.0 {
        return army;
    }
    let likely = super::pace::steady_army(s.now);
    let known = army.len();
    for i in 0.. {
        let r = army[i % known];
        supply += s.kit.supply_of([r]);
        if supply > likely {
            break;
        }
        army.push(r);
    }
    army
}

/// Whether it has seen enemy riders or monsters (heavy regiments, which
/// stakes stop and bolt towers answer).
pub fn heavy_foes(s: &Sense) -> bool {
    enemy_army(s).any(|r| s.view.unit(r).stats.mass == gc_sim::Mass::Heavy)
}

/// The fighting regiments of all its enemies that it knows of.
pub fn enemy_army<'a>(s: &'a Sense) -> impl Iterator<Item = &'a Seen> + 'a {
    known(s).filter(|r| s.view.rival(s.party, r.owner))
}

/// The enemies whose army it knows any of.
pub fn enemies(s: &Sense) -> Vec<u8> {
    let mut owners: Vec<u8> = enemy_army(s).map(|r| r.owner).collect();
    owners.sort_unstable();
    owners.dedup();
    owners
}

/// The longest it follows a lost regiment along the way it was going,
/// seconds: past that it could have turned anywhere.
const FOLLOW_SECONDS: f32 = 45.0;
/// How far a lost regiment may have strayed from where it guesses, as a
/// share of the ground it could have covered since.
const STRAY: f32 = 0.5;
/// The farthest it reckons a lost regiment may have strayed, tiles: past
/// it, the guess says nothing.
const MOST_STRAY: f32 = 25.0;

/// Where it guesses a regiment it has lost sight of is now, and how far
/// off that guess may be, tiles: where it was going, at its pace, for a
/// while, and anywhere about that the longer it has been. One in sight
/// is where it is.
pub fn guess(s: &Sense, r: &Seen) -> (Vec2, f32) {
    let Some(at) = s.view.seen_at(r.handle).filter(|&t| t < s.now) else {
        return (r.pos, 0.0);
    };
    let seconds = (s.now - at) as f32 / TICKS;
    let pace = s.view.pace(r);
    let ahead = if r.moving {
        r.facing * pace * seconds.min(FOLLOW_SECONDS)
    } else {
        Vec2::ZERO
    };
    let off = (pace * seconds * STRAY).min(MOST_STRAY);
    (s.terrain.clamp(r.pos + ahead, 0.0), off)
}

/// In a Siege, the fortifications within this many tiles of a holding are
/// its works: what a besieger's siege train is for (docs/48).
pub const WORKS_REACH: f32 = 45.0;

/// Whether `p` is its own side or a friend's.
pub fn friendly(s: &Sense, p: Option<gc_sim::PlayerId>) -> bool {
    p.is_some_and(|p| !s.view.rival(s.party, p))
}

/// The record of regiment `r`'s unit, whoever's it is.
pub fn unit_of<'a>(s: &Sense<'a>, r: &Seen) -> Option<&'a gc_sim::ConquestUnit> {
    s.world.conquest_units().get(usize::from(r.unit))
}

/// Whether regiment `r`, anyone's, fights: no worker, trader or siege
/// engine.
pub fn fights(s: &Sense, r: &Seen) -> bool {
    unit_of(s, r).is_some_and(|u| !u.worker && !u.trades() && u.engine.is_none())
}

/// Whether walls or towers of its enemies' still stand within
/// [`WORKS_REACH`] of any Siege ground its side has still to take.
pub fn works_ahead(s: &Sense) -> bool {
    let Some(st) = s.world.structures() else {
        return false;
    };
    let table = st.buildings();
    let holdings = s.world.holdings();
    (st.iter().chain(st.missed(s.party)))
        .filter(|v| s.view.rival(s.party, v.owner))
        .filter(|v| {
            table
                .get(usize::from(v.building))
                .is_some_and(|b| matches!(b.role, Role::Wall | Role::Defence))
        })
        .any(|v| {
            let at = v2(v.centre());
            (holdings.iter())
                .any(|h| !friendly(s, h.holder) && v2(h.at).distance(at) <= WORKS_REACH)
        })
}

/// Whether regiment `r` may be within `reach` tiles of `at`, where it
/// guesses it is if out of sight (see [`guess`]).
pub fn may_be_within(s: &Sense, r: &Seen, at: Vec2, reach: f32) -> bool {
    let (near, off) = guess(s, r);
    near.distance(at) - off <= reach
}

/// How a fight between `ours` and `theirs` would go, from -1 (a rout of
/// ours) through 0 (a coin toss) to +1 (a rout of theirs).
pub fn odds<'a>(
    s: &Sense,
    ours: impl IntoIterator<Item = &'a Seen>,
    theirs: impl IntoIterator<Item = &'a Seen>,
) -> f32 {
    let ours = Force::of(s.view, ours);
    let theirs = Force::of(s.view, theirs);
    estimate(&ours, &theirs, APPROACH).margin
}

/// [`odds`] for a fight at enemy building `at`: the enemy towers among
/// `seen` (its [`enemy_buildings`]) that would reach the fight there shoot
/// with `theirs`.
pub fn odds_at<'a>(
    s: &Sense,
    ours: impl IntoIterator<Item = &'a Seen>,
    theirs: impl IntoIterator<Item = &'a Seen>,
    at: Vec2,
    seen: &[Sighted],
) -> f32 {
    let ours = Force::of(s.view, ours);
    let mut theirs = Force::of(s.view, theirs);
    for t in seen {
        if t.reaches(at, TOWER_FIGHT) {
            theirs = theirs.with_tower(t.dps(), t.range(), t.hp as f32);
        }
    }
    estimate(&ours, &theirs, APPROACH).margin
}

/// The share of `regiments`' hit points in each class: line, shock,
/// ranged.
pub fn classes<'a>(s: &Sense, regiments: impl IntoIterator<Item = &'a Seen>) -> [f32; 3] {
    let mut hp = [0.0f32; 3];
    for r in regiments {
        let u = s.view.unit(r);
        hp[steward::class_slot(u.class)] += f32::from(r.models) * f32::from(u.stats.hp_per_model);
    }
    let all: f32 = hp.iter().sum();
    if all > 0.0 { hp.map(|h| h / all) } else { hp }
}

/// What it believes of one enemy's army, kept for the AI lens to show:
/// nothing here is read back to decide anything.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Belief {
    pub owner: u8,
    /// Its faction, told by the units it has seen.
    pub faction: Option<Faction>,
    /// The supply of the regiments it knows of.
    pub supply: u32,
}

/// What it believes now of every enemy whose army it knows any of.
pub fn beliefs(s: &Sense) -> Vec<Belief> {
    enemies(s)
        .into_iter()
        .map(|owner| Belief {
            owner,
            faction: army_of(s, owner)
                .find_map(|r| s.kit.all_units.get(usize::from(r.unit)))
                .map(|&(f, _)| f),
            supply: s.kit.supply_of(army_of(s, owner)).round() as u32,
        })
        .collect()
}

/// How it reads an enemy's early build, from the buildings its side has
/// seen of theirs: what it answers when it adapts its opening.
/// In order of urgency, the least first: a coming attack is answered
/// before a chance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Read {
    /// Towers by the hall: it means to sit tight.
    Walls,
    /// A second hall early: few soldiers for now.
    Greedy,
    /// A second production building on one hall, early: an attack is
    /// coming soon.
    Rush,
}

impl Read {
    /// What it does about it, in a few words for the journal.
    pub fn answer_name(self) -> &'static str {
        match self {
            Read::Rush => "a tower and a second production building",
            Read::Greedy => "an early attack",
            Read::Walls => "an expansion of its own",
        }
    }

    /// A few words for the journal and the lens.
    pub fn name(self) -> &'static str {
        match self {
            Read::Rush => "an early attack",
            Read::Greedy => "a fast expansion",
            Read::Walls => "towers and a slow build",
        }
    }
}

/// The seconds of game time by which a build counts as early, for each
/// read: a second production building by 3:30, a second hall or two
/// towers by 5:00. Later, every build has them.
const RUSH_BY: f32 = 210.0;
const GREEDY_BY: f32 = 300.0;
const WALLS_BY: f32 = 300.0;
/// Past this, seconds, there is no early build left to read.
pub const READ_UNTIL: f32 = 300.0;

/// What it has made of one enemy's build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scouted {
    pub owner: u8,
    pub read: Read,
    /// The tick it made it.
    pub at: u32,
}

/// Read the early builds of the enemies whose buildings its side sees now,
/// adding to `reads` (one for each enemy, kept once made). Returns the
/// reads made this time.
pub fn read_builds(s: &Sense, reads: &mut Vec<Scouted>) -> Vec<Scouted> {
    let mut new = Vec::new();
    let seconds = s.now as f32 / TICKS;
    if seconds > READ_UNTIL {
        return new;
    }
    // Halls, production buildings and towers of each enemy it has seen.
    let mut counts: Vec<(u8, [u8; 3])> = Vec::new();
    for b in enemy_buildings(s) {
        let slot = match b.role {
            Role::Main | Role::Outpost => 0,
            Role::Production => 1,
            Role::Defence => 2,
            _ => continue,
        };
        match counts.iter_mut().find(|(o, _)| *o == b.owner) {
            Some((_, c)) => c[slot] += 1,
            None => {
                let mut c = [0; 3];
                c[slot] = 1;
                counts.push((b.owner, c));
            }
        }
    }
    for (owner, [halls, producers, towers]) in counts {
        if reads.iter().any(|r| r.owner == owner) {
            continue;
        }
        let read = if producers >= 2 && halls <= 1 && seconds <= RUSH_BY {
            Read::Rush
        } else if halls >= 2 && seconds <= GREEDY_BY {
            Read::Greedy
        } else if towers >= 2 && seconds <= WALLS_BY {
            Read::Walls
        } else {
            continue;
        };
        let r = Scouted {
            owner,
            read,
            at: s.now,
        };
        reads.push(r);
        new.push(r);
    }
    new
}

/// The read to answer of those made: the most urgent.
pub fn to_answer(reads: &[Scouted]) -> Option<Scouted> {
    reads.iter().copied().max_by_key(|r| r.read)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::testbed::{Bed, FOOT, HOUSE, Land};
    use crate::difficulty::Difficulty;
    use crate::orders::Act;
    use gc_sim::Command;

    /// A mind is told no more than its side sees: an enemy building that
    /// goes out of its sight is still there for it, to be marched on, till
    /// its men see the spot.
    #[test]
    fn a_building_gone_out_of_sight_still_counts() {
        let mut bed = Bed::new(Land {
            fog: true,
            ..Land::default()
        });
        const AT: (i32, i32) = (20, 85);
        let house = bed.building(1, HOUSE, AT);
        let knows = |bed: &Bed| {
            let s = bed.sense(Difficulty::General);
            enemy_buildings(&s).iter().any(|b| b.handle == house)
        };
        bed.run(1);
        assert!(!knows(&bed), "never seen");
        let scout = bed.regiment(0, FOOT, (20, 75));
        bed.run(1);
        assert!(knows(&bed));
        assert!(bed.order(0, Command::RemoveRegiment { regiment: scout }));
        assert!(bed.order(1, Command::RemoveStructure { structure: house }));
        bed.run(5);
        assert!(bed.at(AT).is_none());
        assert!(knows(&bed), "nobody told it");
        assert!(Act::Siege(house).goal(&bed.view, &bed.world).is_some());
        bed.regiment(0, FOOT, (20, 75));
        bed.run(1);
        assert!(!knows(&bed), "now it has seen");
    }
}
