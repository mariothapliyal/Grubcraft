//! What threatens home, how the army marches, and who is where.

use gc_sim::RegimentHandle;
use gc_sim::structures::Role;
use glam::Vec2;

use crate::conquest::marshal::BATTLE_REACH;
use crate::conquest::{Sense, spymaster};
use crate::orders::{Act, ROUTINE, Want, brigade_group};
use crate::perception::{Perception, Seen, right_of, v2};

/// Enemies within this many tiles of its buildings are a threat to home.
const THREAT: f32 = 30.0;

/// Enemies at an outlying building call the whole army home once they are
/// this share of its soldiers.
const THREAT_SHARE: f32 = 0.25;

/// Enemies at home call it back once they are this share: a lone raider
/// or scout by the hall called a winning army back from every attack, and
/// games of four went undecided.
const HOME_SHARE: f32 = 0.1;

/// The rally point stands this far from home towards the enemy.
const RALLY_OUT: f32 = 16.0;

/// An army on the march that comes no nearer its target than this in
/// [`super::STUCK_TICKS`] (out of battle) can't get at it: close, it knocks down
/// what is in the way; further off, or still no nearer after as long
/// again, it leaves that building be for [`super::GIVE_UP_TICKS`]. Armies at
/// a building across water from them marched to and fro for the rest of
/// the match.
const NEARER: f32 = 4.0;

/// Tiles between regiments marching abreast.
const ABREAST: f32 = 7.0;

/// The most regiments in one row of a march: more form further rows
/// behind (a line of twenty abreast is 140 tiles wide and fits no
/// valley).
const ROW_MOST: usize = 6;

/// Tiles between one row of a march and the next.
const ROW_BEHIND: f32 = 6.0;

/// An attack falls back once the army is down to this share of the
/// soldiers it set out with.
const FALL_BACK_SHARE: f32 = 0.35;

/// How long a regiment `far` tiles off its wall has to walk there, before
/// its time to climb starts: a slow march, and not the straightest.
pub(super) fn walk_ticks(far: f32) -> u32 {
    (far * gc_sim::TICKS_PER_SECOND as f32) as u32
}

/// An enemy regiment worth fighting: not a worker.
/// A creep counts only once it is fighting one of this side's regiments:
/// camps are left to the creeper (see [`super::super::creeper`]), and a camp
/// fighting someone else is their business.
pub(super) fn is_foe(s: &Sense, r: &Seen) -> bool {
    let creep_in_fight = s.view.is_world(r.owner)
        && s.view.hostile(s.party, r.owner)
        && (s.world.regiments.foe_of(r.handle))
            .and_then(|f| s.world.regiments.get(f))
            .is_some_and(|f| f.owner == s.party);
    (s.view.rival(s.party, r.owner) || creep_in_fight) && !s.kit.all_workers.contains(&r.unit)
}

/// The rally point: in front of home, towards the nearest other start.
pub(super) fn rally_point(s: &Sense, home: Vec2) -> Vec2 {
    let toward = super::super::nearest_other_start(s, home).unwrap_or(home + Vec2::Y);
    let p = home + (toward - home).normalize_or(Vec2::Y) * RALLY_OUT;
    s.terrain.clamp(p, 4.0)
}

/// Enemies at its buildings.
pub(super) struct Threat {
    /// Their middle.
    pub(super) at: Vec2,
    /// Some are at a building at home, not an outlying one.
    pub(super) at_home: bool,
    /// Their supply.
    pub(super) supply: f32,
    /// Worth the whole army: a good part of its strength. A few passing by
    /// an outlying building are left to the buildings and the regiments at
    /// the rally point.
    pub(super) serious: bool,
}

/// The enemies it sees at its buildings, if any.
pub(super) fn threat_to_home(s: &Sense, army: &[&Seen], home: Option<Vec2>) -> Option<Threat> {
    let st = s.world.structures()?;
    // Each of its buildings, and whether it is at home (an expansion
    // hall, even the Brood's Hive, is not).
    let mine: Vec<(Vec2, bool)> = st
        .iter()
        .filter(|v| v.owner == s.party)
        .filter(|v| {
            st.buildings()
                .get(usize::from(v.building))
                // Its dams draw the defence like its buildings do.
                .is_none_or(|b| !spymaster::is_works(b.role) || b.role == Role::Dam)
        })
        .map(|v| {
            let at = v2(v.centre());
            (at, home.is_some_and(|h| h.distance(at) <= THREAT))
        })
        .collect();
    let mut at_home = false;
    let near: Vec<&Seen> = s
        .view
        .regiments
        .iter()
        .filter(|r| is_foe(s, r) && !r.broken())
        .filter(|r| {
            let mut close = false;
            for &(b, home) in &mine {
                if b.distance(r.pos) <= THREAT {
                    close = true;
                    at_home |= home;
                }
            }
            close
        })
        .collect();
    let theirs: u32 = near.iter().map(|r| u32::from(r.models)).sum();
    let ours: u32 = army.iter().map(|r| u32::from(r.models)).sum();
    let share = if at_home { HOME_SHARE } else { THREAT_SHARE };
    (!near.is_empty()).then(|| Threat {
        at: centroid(&near),
        at_home,
        supply: s.kit.supply_of(near.iter().copied()),
        serious: theirs as f32 >= share * ours as f32,
    })
}

/// March `regiments` to `to` as brigade `brigade` (see
/// [`gc_sim::brigades`]), to stand there facing `face` in rows of
/// [`ROW_MOST`] abreast, at the pace of the slowest; `hunt`: as an
/// attack-move, fighting what they meet on the way.
pub(super) fn march(
    s: &Sense,
    regiments: &[&Seen],
    to: Vec2,
    face: Vec2,
    wants: &mut Vec<Want>,
    brigade: u8,
    hunt: bool,
) {
    march_at(s, regiments, to, face, wants, brigade, hunt, ROUTINE);
}

/// [`march`] at `priority`: a march that mustn't wait on orders a long
/// fight keeps spending (see [`ROUTINE`]) goes above it.
#[allow(clippy::too_many_arguments)]
pub(super) fn march_at(
    s: &Sense,
    regiments: &[&Seen],
    to: Vec2,
    face: Vec2,
    wants: &mut Vec<Want>,
    brigade: u8,
    hunt: bool,
    priority: u8,
) {
    if regiments.is_empty() {
        return;
    }
    let pace = regiments
        .iter()
        .map(|r| s.view.pace(r))
        .fold(f32::MAX, f32::min);
    let right = right_of(face);
    // The foremost fill the first row, and each keeps its place in its
    // row by how far right it stands: nobody crosses another's way.
    let mut order: Vec<&&Seen> = regiments.iter().collect();
    order.sort_by(|a, b| b.pos.dot(face).total_cmp(&a.pos.dot(face)));
    for (row, line) in order.chunks_mut(ROW_MOST).enumerate() {
        line.sort_by(|a, b| a.pos.dot(right).total_cmp(&b.pos.dot(right)));
        let n = line.len() as f32;
        for (i, r) in line.iter().enumerate() {
            let across = (i as f32 - (n - 1.0) / 2.0) * ABREAST;
            let back = row as f32 * ROW_BEHIND;
            let spot = s.terrain.clamp(to + right * across - face * back, 2.0);
            wants.push(Want {
                regiment: r.handle,
                act: Act::Move {
                    to: spot,
                    facing: Some(face),
                    pace,
                    hunt,
                },
                priority,
                group: brigade_group(brigade),
            });
        }
    }
}

/// Since when an army marching on `at` has come no nearer than the
/// nearest it came (by [`NEARER`]), with its middle `d` from it now, kept
/// in `slot` (a fight on the way isn't being held up, so `fighting`
/// restarts the count).
pub(super) fn no_nearer_since(
    slot: &mut Option<(Vec2, f32, u32)>,
    at: Vec2,
    d: f32,
    fighting: bool,
    now: u32,
) -> u32 {
    let (best, since) = match *slot {
        Some((a, best, since)) if a == at && d > best - NEARER => {
            (best, if fighting { now } else { since })
        }
        _ => (d, now),
    };
    *slot = Some((at, best, since));
    since
}

pub(super) fn centroid(rs: &[&Seen]) -> Vec2 {
    crate::captain::helpers::centroid(rs)
}

pub(super) fn centroid_of(view: &Perception, hs: &[RegimentHandle]) -> Option<Vec2> {
    let rs: Vec<&Seen> = hs.iter().filter_map(|h| view.get(*h)).collect();
    (!rs.is_empty()).then(|| centroid(&rs))
}

/// Whether at least half the soldiers of `out` are by the battle at `at`: a
/// few who meet the enemy ahead of the rest, and lose, don't turn the whole
/// army round.
pub(super) fn most_are_at<'a>(out: impl Iterator<Item = &'a Seen>, at: Vec2) -> bool {
    let (mut by, mut all) = (0u32, 0u32);
    for r in out {
        let soldiers = u32::from(r.models);
        all += soldiers;
        if r.pos.distance(at) <= BATTLE_REACH {
            by += soldiers;
        }
    }
    by > 0 && by * 2 >= all
}

/// Whether an attack has cost too much and falls back: down to less than
/// [`FALL_BACK_SHARE`] of the soldiers it set out with (`left` of
/// `set_out_with`), or nobody out on it any more (all pulled out to refill,
/// say), which no share of a tally tells.
pub(super) fn cost_too_much(out: &[RegimentHandle], left: u32, set_out_with: u32) -> bool {
    out.is_empty() || (left as f32) < FALL_BACK_SHARE * set_out_with as f32
}
