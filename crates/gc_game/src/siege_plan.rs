//! How a lobby Siege (docs/48-siege.md) is set out: who attacks and who
//! defends, the land's layout (its works, holdings and camps), and the
//! [`SiegeRecord`] and opening orders every machine makes alike from the
//! lobby's settings, the map and the game data.
//!
//! A story map writes its own layout; on any other map a fortress of the
//! lobby's size is laid on its land by the fortress builder
//! ([`crate::fortress`]): rings of wall round the start farthest from the
//! attackers' camp, laid on the land as the computer players lay theirs.
//! Where no ring can be laid, the plain [`square`] is laid instead: a
//! walled square, gates on every side, towers at the corners and by the
//! main gate, a forward post on the way in, the gate itself to take, the
//! keep to hold, and a beacon behind the keep whose relief army comes in
//! at the map's edge behind the attackers' camp.

use gc_data::conquest::{Class, NONE};
use gc_data::{Faction, GameData};
use gc_fixed::{Angle, FxVec2};
use gc_map::{Kind, Map};
use gc_replay::{ConquestRecord, SiegeRecord};
use gc_sim::council::HostSetup;
use gc_sim::ramps::RampSetup;
use gc_sim::rivers::dams::DAM_WIDTHS;
use gc_sim::siege::{
    ATTACKER_PERCENT, BEACON_DELAY_SECS, BeaconSetup, DamSetup, HoldingKind, HoldingSetup,
    LineSetup, ROAD_POINTS, ReliefSetup, START_STORE, WAY_POINTS, WaySetup, WorkSetup,
};
use gc_sim::structures::{BuildingId, GATE, GROWN, LINE, NEEDS_POWER, POWERS_FIELD, Role, VEINS};
use gc_sim::{Command, MAX_PARTIES, PlayerCommand, PlayerId, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{ATTACKING_TEAM, MatchStart, SiegeClock, SiegeFortress};

use crate::buildings::Table;

/// The clock a map without its own runs, seconds: half an hour.
pub const FORTRESS_CLOCK_SECS: u32 = 30 * 60;
/// Half the side of a fortress's wall square, tiles.
const RING: i32 = 16;
/// How far apart the attackers' camps stand, tiles.
pub(crate) const CAMP_SPACING: i32 = 14;
/// Regiments each side's first army has (and how many of them are siege
/// engines, for an attacker whose faction has one at tier 2).
const FIRST_ARMY: usize = 8;
/// Regiments an attacker's Fresh host brings, and a defender's Townsfolk (see
/// `gc_sim::council`).
const ATTACKERS_HOST: usize = 4;
const DEFENDERS_HOST: usize = 3;
/// Regiments in each defender's relief army.
const RELIEF_ARMY: usize = 6;
/// A relief army comes in this far inside the map's edge, tiles.
pub(crate) const EDGE_MARGIN: i32 = 10;
/// A story map's holding this near a hidden way's hut is the hut, tiles.
const HUT_REACH: i32 = 6;

/// Who attacks and who defends: the lobby's attacking team, and everyone
/// else.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roles {
    pub attackers: Vec<PlayerId>,
    pub defenders: Vec<PlayerId>,
}

impl Roles {
    pub fn of(start: &MatchStart) -> Roles {
        let mut roles = Roles::default();
        for (p, slot) in start.players.iter().enumerate() {
            if slot.team == ATTACKING_TEAM {
                roles.attackers.push(p as PlayerId);
            } else {
                roles.defenders.push(p as PlayerId);
            }
        }
        // Nobody to attack, or nobody to hold: the first player attacks.
        if roles.attackers.is_empty() || roles.defenders.is_empty() {
            let all: Vec<PlayerId> = (0..start.players.len() as PlayerId).collect();
            roles.attackers = all.first().copied().into_iter().collect();
            roles.defenders = all.into_iter().skip(1).collect();
        }
        roles
    }

    /// The attackers as a bitmask.
    pub fn mask(&self) -> u8 {
        self.attackers.iter().fold(0, |m, &p| m | 1 << p)
    }

    /// The sides as the simulation's teams: 0 the attackers', 1 the
    /// defenders', by player.
    pub fn teams(&self) -> Vec<u8> {
        let n = self.attackers.len() + self.defenders.len();
        (0..n as PlayerId)
            .map(|p| u8::from(!self.attackers.contains(&p)))
            .collect()
    }
}

/// The lobby's start with every player on one of the two sides: the
/// attacking team, or the defenders' (so the defenders are all allies).
pub fn sided(start: &MatchStart) -> MatchStart {
    let teams = Roles::of(start).teams();
    let mut start = start.clone();
    for (slot, team) in start.players.iter_mut().zip(teams) {
        slot.team = team;
    }
    start
}

/// A faction-free kind of work, which each player's own faction builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkKind {
    /// A drawn wall at this level (1 to 3).
    Wall(u8),
    Gate,
    Gatehouse,
    Tower,
    /// The player's main building, at tier 2.
    Hall,
    /// Every building the player trains, researches and raises heroes at.
    Base,
    /// One more of the player's first training building (a story map's
    /// barracks), where it stands.
    Barracks,
    /// What feeds the faction's walls and towers, for a faction whose
    /// need it: a Brood Pustule spreading root-veins, a Choir Resonator
    /// powering what stands near it. Nothing for the others.
    Anchor,
}

/// A work of the layout: what, where (a wall runs `at` to `to`), turned
/// how, whose (a defender's seat, or an attacker's for a hall or base) and
/// how sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Work {
    pub kind: WorkKind,
    pub at: (i32, i32),
    pub to: Option<(i32, i32)>,
    pub turn: u8,
    pub side: Side,
    pub seat: u8,
    pub hp_percent: u8,
}

/// Which side a work or a holding is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Attackers,
    Defenders,
}

/// A holding of the layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holding {
    pub at: (i32, i32),
    pub act: u8,
    pub last: bool,
    pub adds_time: bool,
    /// Held by the defenders at the start.
    pub held: bool,
    /// Ground, a beacon, a hidden way's hut or a dam's holding (its way or
    /// dam by its place in [`Layout::ways`] or [`Layout::dams`]).
    pub kind: HoldingKind,
}

/// A beacon of the layout (see [`gc_sim::siege_beats`]): holding
/// `holding`, the relief army coming in at `from` and marching `road`,
/// `delay_secs` after it is lit and not before `hour` if set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutBeacon {
    pub holding: usize,
    pub from: (i32, i32),
    pub road: Vec<(i32, i32)>,
    pub delay_secs: u32,
    pub hour: Option<u8>,
}

/// A hidden way of the layout: shut along the track through `points`,
/// `width` across.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutWay {
    pub points: Vec<(i32, i32)>,
    pub width: u8,
}

/// A dam of the layout, laid by defender seat `seat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutDam {
    pub from: (i32, i32),
    pub to: (i32, i32),
    pub width: u8,
    pub seat: u8,
}

/// A Siege's land: where each side starts, the works and the holdings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub clock_secs: u32,
    pub attacker_percent: u32,
    pub attacker_starts: Vec<(i32, i32)>,
    pub defender_starts: Vec<(i32, i32)>,
    pub holdings: Vec<Holding>,
    pub works: Vec<Work>,
    pub beacons: Vec<LayoutBeacon>,
    pub ways: Vec<LayoutWay>,
    pub dams: Vec<LayoutDam>,
    /// The ramp sites (story maps only): each from its foot to its top.
    pub ramps: Vec<LayoutRamp>,
}

/// A ramp site of the layout (see `gc_sim::ramps`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutRamp {
    pub foot: (i32, i32),
    pub top: (i32, i32),
}

/// The layout of a Siege on `map` (made into `world`) for `roles`: a
/// story map's own ([`story`]), or a fortress of `size` on its land
/// ([`crate::fortress`], asking where player and wall `wall` could stand,
/// else the plain [`square`]).
pub fn layout(
    map: &Map,
    world: &World,
    roles: &Roles,
    size: SiegeFortress,
    wall: Option<(PlayerId, BuildingId)>,
) -> Layout {
    match &map.siege {
        Some(def) => story(map.tiles as i32, def, roles),
        None => {
            crate::fortress::fortress(map, world, roles, size, wall).unwrap_or_else(|| Layout {
                clock_secs: crate::fortress::clock_secs(size),
                ..square(map, roles)
            })
        }
    }
}

/// A side's starts for `players` of them: the map's in order, shared
/// round when there are more players than starts, a later player on a
/// shared start set [`CAMP_SPACING`] across from it (towards the map's
/// middle on `n` tiles, then away), so their bases don't overlap.
fn side_starts(written: &[(i32, i32)], players: usize, n: i32) -> Vec<(i32, i32)> {
    if written.is_empty() {
        return vec![(n / 2, n / 2); players.max(1)];
    }
    (0..players.max(1))
        .map(|k| {
            let (x, y) = written[k % written.len()];
            let lap = (k / written.len()) as i32;
            let toward = if x < n / 2 { 1 } else { -1 };
            let step = if lap % 2 == 1 { toward } else { -toward };
            let off = (lap + 1) / 2 * CAMP_SPACING * step;
            ((x + off).clamp(8, n - 9), y.clamp(8, n - 9))
        })
        .collect()
}

/// At most `most` of `points`: the first and last kept, the rest spread
/// evenly between them.
fn thinned(points: &[(i32, i32)], most: usize) -> Vec<(i32, i32)> {
    if points.len() <= most || most < 2 {
        return points.iter().copied().take(most).collect();
    }
    let last = points.len() - 1;
    (0..most).map(|k| points[k * last / (most - 1)]).collect()
}

/// A story map's own layout (docs/48, its `siege` block) for `roles`, on
/// `n` tiles a side: its starts shared round each side, its holdings,
/// works and dams for the match's count of players, each defender's hall
/// (the map's for its seat, else at its start) and base, and its beats:
/// beacons on their holdings, hidden ways with their huts and dams whose
/// holding works their spillway.
pub fn story(n: i32, def: &gc_map::def::SiegeDef, roles: &Roles) -> Layout {
    use gc_map::def::{BeatDef, HoldingDef, WorkKind as Written};
    let players = roles.attackers.len() + roles.defenders.len();
    let here = |min: u8| usize::from(min) <= players;
    let defenders = roles.defenders.len().max(1);
    let attacker_starts = side_starts(&def.attacker_starts, roles.attackers.len(), n);
    let defender_starts = side_starts(&def.defender_starts, roles.defenders.len(), n);
    // (`seat` already a defender's, below `defenders`.)
    let defender = |kind, at, to, turn, seat: usize, hp_percent| Work {
        kind,
        at,
        to,
        turn,
        side: Side::Defenders,
        seat: seat as u8,
        hp_percent,
    };
    let mut works = Vec::new();
    // The dams, by their labels.
    let mut dams: Vec<(&str, LayoutDam)> = Vec::new();
    // Each defender's hall: the first the map writes for their seat.
    let mut halls: Vec<Option<(i32, i32)>> = vec![None; defenders];
    for w in def.works.iter().filter(|w| here(w.min_players)) {
        let hp = w.hp_percent.unwrap_or(100).clamp(1, 100);
        let seat = usize::from(w.seat) % defenders;
        match w.kind {
            Written::Wall(level) => {
                works.push(defender(WorkKind::Wall(level), w.at, w.to, 0, seat, hp));
            }
            Written::Gate | Written::Gatehouse => {
                // Its 3 tiles along its wall: north to south at turn 0 or
                // 2, east to west at 1 or 3.
                let (cx, cy) = w.at;
                let (from, to) = if w.turn % 2 == 0 {
                    ((cx, cy - 1), (cx, cy + 1))
                } else {
                    ((cx - 1, cy), (cx + 1, cy))
                };
                let kind = if w.kind == Written::Gatehouse {
                    WorkKind::Gatehouse
                } else {
                    WorkKind::Gate
                };
                works.push(defender(kind, from, Some(to), w.turn % 2, seat, hp));
            }
            Written::Tower => works.push(defender(WorkKind::Tower, w.at, None, 0, seat, hp)),
            Written::Hall => {
                halls[seat].get_or_insert(w.at);
            }
            Written::Barracks => {
                works.push(defender(WorkKind::Barracks, w.at, None, 0, seat, hp));
            }
            Written::Dam => {
                if let Some(to) = w.to {
                    let width = DAM_WIDTHS[0];
                    let seat = seat as u8;
                    dams.push((
                        &w.label,
                        LayoutDam {
                            from: w.at,
                            to,
                            width,
                            seat,
                        },
                    ));
                }
            }
        }
    }
    let hall_of =
        |seat: usize| halls[seat].unwrap_or(defender_starts[seat % defender_starts.len()]);
    // A Brood or Choir defender's walls and towers are fed: an anchor
    // every 8 tiles along each wall and by each tower, a few tiles towards
    // its holder's hall.
    let mut anchors = Vec::new();
    for w in &works {
        let seat = usize::from(w.seat);
        let points: Vec<(i32, i32)> = match w.kind {
            WorkKind::Wall(_) => {
                let steps: Vec<(i32, i32)> =
                    gc_sim::walls::line_steps(w.at, w.to.unwrap_or(w.at)).collect();
                steps.chunks(8).map(|c| c[4.min(c.len() - 1)]).collect()
            }
            WorkKind::Tower => vec![w.at],
            _ => continue,
        };
        let hall = hall_of(seat);
        for p in points {
            let (dx, dy) = ((hall.0 - p.0) as f32, (hall.1 - p.1) as f32);
            let len = dx.hypot(dy).max(1.0);
            let at = (
                p.0 + (3.0 * dx / len).round() as i32,
                p.1 + (3.0 * dy / len).round() as i32,
            );
            anchors.push(defender(WorkKind::Anchor, at, None, 0, seat, 100));
        }
    }
    works.extend(anchors);
    for seat in 0..defenders {
        let at = hall_of(seat);
        works.push(defender(WorkKind::Hall, at, None, 0, seat, 100));
        works.push(defender(WorkKind::Base, at, None, 0, seat, 100));
    }
    for (seat, &at) in attacker_starts.iter().enumerate() {
        for kind in [WorkKind::Hall, WorkKind::Base] {
            works.push(Work {
                side: Side::Attackers,
                ..defender(kind, at, None, 0, seat, 100)
            });
        }
    }
    // The holdings, by their labels.
    let mut holdings: Vec<(&str, Holding)> = (def.holdings.iter())
        .filter(|h| here(h.min_players))
        .map(|h| {
            let holding = Holding {
                at: h.at,
                act: h.act.clamp(1, 3),
                last: h.last,
                adds_time: h.adds_time,
                held: h.held,
                kind: HoldingKind::Ground,
            };
            (h.label.as_str(), holding)
        })
        .collect();
    // A beat's holding is laid whatever the count of players: the one
    // labelled `label`, else `written` (the map's, left out for the
    // count), else a new one at `at` in act `act`.
    fn holding_of<'a>(
        holdings: &mut Vec<(&'a str, Holding)>,
        label: &'a str,
        written: Option<&HoldingDef>,
        (at, act): ((i32, i32), u8),
    ) -> usize {
        if let Some(k) = holdings.iter().position(|(l, _)| *l == label) {
            return k;
        }
        let holding = Holding {
            at: written.map_or(at, |h| h.at),
            act: written.map_or(act, |h| h.act).clamp(1, 3),
            last: written.is_some_and(|h| h.last),
            adds_time: written.is_some_and(|h| h.adds_time),
            held: written.is_some_and(|h| h.held),
            kind: HoldingKind::Ground,
        };
        holdings.push((label, holding));
        holdings.len() - 1
    }
    let written = |label: &str| def.holdings.iter().find(|h| h.label == label);
    let mut beacons = Vec::new();
    let mut ways = Vec::new();
    let edge = |(x, y): (i32, i32)| (x.clamp(3, n - 4), y.clamp(3, n - 4));
    for beat in &def.beats {
        match beat {
            BeatDef::Beacon {
                holding,
                from,
                road,
                delay_secs,
                at_hour,
            } => {
                let Some(h) = written(holding) else {
                    continue;
                };
                let k = holding_of(&mut holdings, holding, Some(h), (h.at, h.act));
                holdings[k].1.kind = HoldingKind::Beacon;
                // The road from where the army comes in, its last point
                // kept: a written road may start at `from` itself.
                let road: Vec<(i32, i32)> =
                    (road.iter().copied()).skip_while(|&p| p == *from).collect();
                beacons.push(LayoutBeacon {
                    holding: k,
                    from: edge(*from),
                    road: thinned(&road, ROAD_POINTS),
                    delay_secs: *delay_secs,
                    hour: *at_hour,
                });
            }
            BeatDef::HiddenWay { route, hut } => {
                let Some(r) = def.routes.iter().find(|r| &r.label == route) else {
                    continue;
                };
                if r.points.len() < 2 {
                    continue;
                }
                let way = ways.len() as u8;
                ways.push(LayoutWay {
                    points: thinned(&r.points, WAY_POINTS),
                    width: r.width.clamp(1, i32::from(u8::MAX)) as u8,
                });
                // The holding written at the hut (within a few tiles), or
                // one laid there.
                // (Never the last objective.)
                let near = (def.holdings.iter()).find(|h| {
                    !h.last
                        && (h.at.0 - hut.0).pow(2) + (h.at.1 - hut.1).pow(2)
                            <= HUT_REACH * HUT_REACH
                });
                let label = near.map_or(route.as_str(), |h| h.label.as_str());
                let act = r.act.saturating_sub(1).max(1);
                let k = holding_of(&mut holdings, label, near, (*hut, act));
                let h = &mut holdings[k].1;
                h.kind = HoldingKind::Hut { way };
                (h.last, h.held, h.adds_time) = (false, false, false);
            }
            BeatDef::DamHolding { dam } => {
                let Some(k) = dams.iter().position(|(l, _)| l == dam) else {
                    continue;
                };
                let d = dams[k].1;
                let mid = ((d.from.0 + d.to.0) / 2, (d.from.1 + d.to.1) / 2);
                let h = holding_of(&mut holdings, dam, written(dam), (mid, 1));
                holdings[h].1.kind = HoldingKind::Dam { dam: k as u8 };
            }
        }
    }
    Layout {
        clock_secs: def.clock_secs.max(60),
        attacker_percent: def.attacker_percent.unwrap_or(ATTACKER_PERCENT),
        attacker_starts,
        defender_starts,
        holdings: holdings.into_iter().map(|(_, h)| h).collect(),
        works,
        beacons,
        ways,
        dams: dams.into_iter().map(|(_, d)| d).collect(),
        ramps: (def.ramp_sites.iter())
            .take(gc_sim::ramps::MAX_RAMPS)
            .map(|r| LayoutRamp {
                foot: r.foot,
                top: r.top,
            })
            .collect(),
    }
}

/// The plain square fortress on `map`'s land (see the module docs), where
/// the fortress builder can't lay its rings.
pub fn square(map: &Map, roles: &Roles) -> Layout {
    let n = map.tiles as i32;
    let starts = map.starts();
    let camp = starts.first().copied().unwrap_or((n / 4, n / 4));
    let far = |s: &(i32, i32)| (s.0 - camp.0).pow(2) + (s.1 - camp.1).pow(2);
    let keep = starts
        .iter()
        .copied()
        .max_by_key(far)
        .unwrap_or((3 * n / 4, 3 * n / 4));
    // The square stays on the map, with room round it.
    let margin = RING + 6;
    let keep = (
        keep.0.clamp(margin, n - 1 - margin),
        keep.1.clamp(margin, n - 1 - margin),
    );
    let (dx, dy) = ((keep.0 - camp.0) as f32, (keep.1 - camp.1) as f32);
    let len = dx.hypot(dy).max(1.0);
    let (ux, uy) = (dx / len, dy / len);
    let toward = |from: (i32, i32), tiles: f32| {
        (
            from.0 + (ux * tiles).round() as i32,
            from.1 + (uy * tiles).round() as i32,
        )
    };
    let mut works = Vec::new();
    let defender = |kind, at, to, turn, seat| Work {
        kind,
        at,
        to,
        turn,
        side: Side::Defenders,
        seat,
        hp_percent: 100,
    };
    // The side facing the attackers gets the gatehouse: the one whose
    // outward direction is nearest the way back to the camp.
    let sides: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
    let facing = (0..4)
        .max_by(|&a, &b| {
            let score = |k: usize| -(sides[k].0 as f32 * ux + sides[k].1 as f32 * uy);
            score(a).total_cmp(&score(b))
        })
        .unwrap_or(0);
    let (x0, y0, x1, y1) = (keep.0 - RING, keep.1 - RING, keep.0 + RING, keep.1 + RING);
    for (k, &(ox, oy)) in sides.iter().enumerate() {
        // The side's ends, clockwise, and its gate in the middle (three
        // tiles left open; the game fits the faction's gate in them).
        let (a, b) = match (ox, oy) {
            (0, -1) => ((x0, y0), (x1, y0)),
            (1, 0) => ((x1, y0), (x1, y1)),
            (0, 1) => ((x1, y1), (x0, y1)),
            _ => ((x0, y1), (x0, y0)),
        };
        let mid = ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
        let (sx, sy) = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
        let gate_from = (mid.0 - 2 * sx, mid.1 - 2 * sy);
        let gate_to = (mid.0 + 2 * sx, mid.1 + 2 * sy);
        let seat = k as u8;
        works.push(defender(
            WorkKind::Wall(2),
            a,
            Some((gate_from.0 - sx, gate_from.1 - sy)),
            0,
            seat,
        ));
        works.push(defender(
            WorkKind::Wall(2),
            (gate_to.0 + sx, gate_to.1 + sy),
            Some(b),
            0,
            seat,
        ));
        let kind = if k == facing {
            WorkKind::Gatehouse
        } else {
            WorkKind::Gate
        };
        // A gate is 1 tile across and 3 deep unturned, so it stands in a
        // wall running north to south; turned once for the north and
        // south sides.
        works.push(defender(
            kind,
            gate_from,
            Some(gate_to),
            u8::from(sx != 0),
            seat,
        ));
    }
    // Anchors a little inside the walls, near enough each other that
    // veins and power run all the way round.
    for (k, &(ox, oy)) in sides.iter().enumerate() {
        let (inx, iny) = (-ox, -oy);
        for step in [-12, -4, 4, 12] {
            let along = (oy.abs() * step, ox.abs() * step);
            let at = (
                keep.0 + ox * RING + inx * 3 + along.0,
                keep.1 + oy * RING + iny * 3 + along.1,
            );
            works.push(defender(WorkKind::Anchor, at, None, 0, k as u8));
        }
    }
    // Towers at the corners, inside, and either side of the main gate.
    for (k, &(cx, cy)) in [
        (x0 + 2, y0 + 2),
        (x1 - 4, y0 + 2),
        (x1 - 4, y1 - 4),
        (x0 + 2, y1 - 4),
    ]
    .iter()
    .enumerate()
    {
        works.push(defender(WorkKind::Tower, (cx, cy), None, 0, k as u8));
    }
    let (fx, fy) = sides[facing];
    let gate_mid = (keep.0 + fx * RING, keep.1 + fy * RING);
    for s in [-1, 1] {
        let at = (
            gate_mid.0 - fx * 4 + fy * 6 * s,
            gate_mid.1 - fy * 4 + fx * 6 * s,
        );
        works.push(defender(WorkKind::Tower, at, None, 0, 0));
    }
    // The forward post: a pair of towers on the way in.
    let post = toward(camp, 0.45 * len);
    for s in [-1, 1] {
        let at = (
            post.0 + (-uy * 6.0 * s as f32) as i32,
            post.1 + (ux * 6.0 * s as f32) as i32,
        );
        works.push(defender(WorkKind::Tower, at, None, 0, 1));
    }
    // Every defender's hall and base inside, every attacker's at camp.
    let inner = [(0, 0), (-8, -8), (8, -8), (-8, 8), (8, 8)];
    let defender_starts: Vec<(i32, i32)> = (0..roles.defenders.len().max(1))
        .map(|k| {
            let (ox, oy) = inner[k % inner.len()];
            (keep.0 + ox, keep.1 + oy)
        })
        .collect();
    let (px, py) = (-uy, ux);
    let attacker_starts: Vec<(i32, i32)> = (0..roles.attackers.len().max(1))
        .map(|k| {
            let off = (k as f32 - (roles.attackers.len() as f32 - 1.0) / 2.0) * CAMP_SPACING as f32;
            let at = (
                camp.0 + (px * off).round() as i32,
                camp.1 + (py * off).round() as i32,
            );
            (at.0.clamp(8, n - 9), at.1.clamp(8, n - 9))
        })
        .collect();
    for (k, &at) in defender_starts.iter().enumerate() {
        works.push(defender(WorkKind::Hall, at, None, 0, k as u8));
        works.push(defender(WorkKind::Base, at, None, 0, k as u8));
    }
    for (k, &at) in attacker_starts.iter().enumerate() {
        for kind in [WorkKind::Hall, WorkKind::Base] {
            works.push(Work {
                side: Side::Attackers,
                ..defender(kind, at, None, 0, k as u8)
            });
        }
    }
    let mut holdings = vec![
        Holding {
            at: post,
            act: 1,
            last: false,
            adds_time: true,
            held: true,
            kind: HoldingKind::Ground,
        },
        Holding {
            at: (gate_mid.0 + fx * 7, gate_mid.1 + fy * 7),
            act: 2,
            last: false,
            adds_time: false,
            held: true,
            kind: HoldingKind::Ground,
        },
        Holding {
            at: keep,
            act: 3,
            last: true,
            adds_time: false,
            held: true,
            kind: HoldingKind::Ground,
        },
    ];
    // The land's own Shrines, nearest the way in first, are act 1's other
    // ground.
    let mut shrines: Vec<(i32, i32)> = map.objects_of(Kind::Shrine).map(|o| o.at).collect();
    let off_line = |s: &(i32, i32)| {
        let (sx, sy) = ((s.0 - camp.0) as f32, (s.1 - camp.1) as f32);
        (sx * uy - sy * ux).abs() as i32
    };
    shrines.sort_by_key(off_line);
    for at in shrines.into_iter().take(2) {
        holdings.push(Holding {
            at,
            act: 1,
            last: false,
            adds_time: false,
            held: false,
            kind: HoldingKind::Ground,
        });
    }
    // The beacon: a watch fire behind the keep, its relief army coming in
    // at the map's edge behind the attackers' camp and marching on the
    // main gate through it.
    let beacon_at = (keep.0 - fx * (RING - 6), keep.1 - fy * (RING - 6));
    holdings.push(Holding {
        at: beacon_at,
        act: 3,
        last: false,
        adds_time: false,
        held: true,
        kind: HoldingKind::Beacon,
    });
    let edge = |v: f32| (v.round() as i32).clamp(EDGE_MARGIN, n - 1 - EDGE_MARGIN);
    let behind = |tiles: f32| {
        (
            edge(camp.0 as f32 - ux * tiles),
            edge(camp.1 as f32 - uy * tiles),
        )
    };
    let from = behind(n as f32);
    let beacons = vec![LayoutBeacon {
        holding: holdings.len() - 1,
        from,
        road: vec![camp, post, (gate_mid.0 + fx * 7, gate_mid.1 + fy * 7)],
        delay_secs: BEACON_DELAY_SECS,
        hour: None,
    }];
    Layout {
        clock_secs: FORTRESS_CLOCK_SECS,
        attacker_percent: ATTACKER_PERCENT,
        attacker_starts,
        defender_starts,
        holdings,
        works,
        beacons,
        ways: Vec::new(),
        dams: Vec::new(),
        ramps: Vec::new(),
    }
}

/// The types of faction `f`'s buildings that matter to a Siege.
struct Kit {
    hall: Option<BuildingId>,
    base: Vec<BuildingId>,
    /// Its first training building.
    barracks: Option<BuildingId>,
    tower: Option<BuildingId>,
    gate: Option<BuildingId>,
    gatehouse: Option<BuildingId>,
    /// Its drawn wall's levels, first to last.
    walls: Vec<BuildingId>,
    /// What feeds its walls (see [`WorkKind::Anchor`]).
    anchor: Option<BuildingId>,
    dam: Option<BuildingId>,
}

impl Kit {
    fn of(table: &Table, f: Faction) -> Kit {
        let ids = || (0..table.len() as BuildingId).filter(move |&i| table.faction(i) == Some(f));
        let stats = |i: BuildingId| table.stats[usize::from(i)];
        let first = |role: Role, flag: u16| {
            ids().find(|&i| {
                let s = stats(i);
                s.role == role && s.upgrades_from.is_none() && (flag == 0 || s.flags & flag != 0)
            })
        };
        let up_from = |from: BuildingId| ids().find(|&i| stats(i).upgrades_from == Some(from));
        let mut walls: Vec<BuildingId> = first(Role::Wall, LINE).into_iter().collect();
        while let Some(next) = walls.last().and_then(|&w| up_from(w)) {
            walls.push(next);
        }
        let gate = first(Role::Wall, GATE);
        let feeds = walls.first().map_or(0, |&w| stats(w).flags) & (GROWN | NEEDS_POWER);
        let anchor = (feeds != 0)
            .then(|| {
                let flag = if feeds & GROWN != 0 {
                    VEINS
                } else {
                    POWERS_FIELD
                };
                ids().find(|&i| {
                    let s = stats(i);
                    s.role != Role::Main
                        && s.upgrades_from.is_none()
                        && s.flags & flag != 0
                        && s.field > 0
                })
            })
            .flatten();
        Kit {
            anchor,
            hall: ids().find(|&i| stats(i).role == Role::Main && stats(i).tier == 2),
            base: ids()
                .filter(|&i| {
                    let s = stats(i);
                    s.upgrades_from.is_none()
                        && (s.tier <= 2 && matches!(s.role, Role::Production | Role::Heroes)
                            || s.role == Role::Tech && s.tier == 1)
                })
                .collect(),
            barracks: ids().find(|&i| {
                let s = stats(i);
                s.role == Role::Production && s.tier == 1 && s.upgrades_from.is_none()
            }),
            tower: first(Role::Defence, 0),
            gate,
            gatehouse: gate.and_then(up_from),
            walls,
            dam: first(Role::Dam, 0),
        }
    }
}

/// How far from a gate the Pustules that carry a fortress's veins on stand,
/// in tiles: a column's way in and out stays open.
const GATE_CLEAR: i32 = 5;

/// `owner`'s veins buildings among `works`, as `[x, y, w, d]` and how far
/// their veins spread: those linked to its hall, and the rest.
type Veins = Vec<([i32; 4], i32)>;
fn veins(table: &Table, works: &[WorkSetup], owner: PlayerId) -> (Veins, Veins) {
    let (mut linked, mut rest): (Vec<_>, Vec<_>) = (works.iter())
        .filter(|w| w.owner == owner)
        .map(|w| (w, &table.stats[usize::from(w.building)]))
        .filter(|(_, b)| b.flags & VEINS != 0)
        .map(|(w, b)| {
            let (x, y) = (i32::from(w.tile.0), i32::from(w.tile.1));
            let foot = [x, y, i32::from(b.width), i32::from(b.depth)];
            (b.role == Role::Main, (foot, i32::from(b.field)))
        })
        .partition(|v| v.0);
    let mut next = 0;
    while let Some(&(_, (a, reach))) = linked.get(next) {
        next += 1;
        let (on, off) = (rest.into_iter()).partition(|v| gap_sq(a, v.1.0) <= reach * reach);
        linked.extend::<Vec<_>>(on);
        rest = off;
    }
    let bare = |v: Vec<(bool, _)>| v.into_iter().map(|v| v.1).collect();
    (bare(linked), bare(rest))
}

/// The gap between two footprints `[x, y, w, d]`, edge to edge, squared.
fn gap_sq([ax, ay, aw, ad]: [i32; 4], [bx, by, bw, bd]: [i32; 4]) -> i32 {
    let dx = (ax - (bx + bw)).max(bx - (ax + aw)).max(0);
    let dy = (ay - (by + bd)).max(by - (ay + ad)).max(0);
    dx * dx + dy * dy
}

/// The next gap in `owner`'s veins to close: the footprint they run on
/// from, how far they spread there, and the nearest veins building they
/// don't reach yet, `but` those.
fn next_vein(
    table: &Table,
    works: &[WorkSetup],
    owner: PlayerId,
    but: &[[i32; 4]],
) -> Option<([i32; 4], i32, [i32; 4])> {
    let (linked, rest) = veins(table, works, owner);
    (rest.iter())
        .filter(|r| !but.contains(&r.0))
        .flat_map(|r| linked.iter().map(move |l| (l.0, l.1, r.0)))
        .min_by_key(|&(l, _, r)| gap_sq(l, r))
}

/// The player whose work `w` is.
fn owner_of(w: &Work, roles: &Roles) -> Option<PlayerId> {
    let side = match w.side {
        Side::Attackers => &roles.attackers,
        Side::Defenders => &roles.defenders,
    };
    (!side.is_empty()).then(|| side[usize::from(w.seat) % side.len()])
}

/// The Siege a lobby match is played as: its works made into each
/// player's own faction's buildings, placed where they fit on `world` (a
/// Conquest world not yet begun), with the clock `clock` makes of the
/// layout's.
pub fn plan(
    (table, data): (&Table, &GameData),
    world: &World,
    factions: &[Faction],
    roles: &Roles,
    layout: &Layout,
    clock: SiegeClock,
) -> SiegeRecord {
    let kits: Vec<Kit> = factions.iter().map(|&f| Kit::of(table, f)).collect();
    let mut taken: Vec<[i32; 4]> = Vec::new();
    let mut works = Vec::new();
    let mut lines = Vec::new();
    let size = |b: BuildingId, turn: u8| {
        let s = table.stats[usize::from(b)];
        if turn % 2 == 1 {
            (i32::from(s.depth), i32::from(s.width))
        } else {
            (i32::from(s.width), i32::from(s.depth))
        }
    };
    let overlaps = |taken: &[[i32; 4]], [x, y, w, d]: [i32; 4], gap: i32| {
        taken.iter().any(|&[a, b, c, e]| {
            x - gap < a + c && a < x + w + gap && y - gap < b + e && b < y + d + gap
        })
    };
    // The walls' tiles, kept clear of everything else (walls are laid
    // last, as lines).
    // (and a gate's span, which is walled where the gate doesn't fill it,
    // and a dam's line, a tile either side for its width).
    let spans = (layout.works.iter())
        .filter(|w| {
            matches!(
                w.kind,
                WorkKind::Wall(_) | WorkKind::Gate | WorkKind::Gatehouse
            )
        })
        .flat_map(|w| gc_sim::walls::line_steps(w.at, w.to.unwrap_or(w.at)))
        .map(|(x, y)| [x, y, 1, 1]);
    let gates: Vec<[i32; 4]> = (layout.works.iter())
        .filter(|w| matches!(w.kind, WorkKind::Gate | WorkKind::Gatehouse))
        .flat_map(|w| gc_sim::walls::line_steps(w.at, w.to.unwrap_or(w.at)))
        .map(|(x, y)| [x, y, 1, 1])
        .collect();
    let dams = (layout.dams.iter())
        .flat_map(|d| gc_sim::walls::line_steps(d.from, d.to))
        .map(|(x, y)| [x - 1, y - 1, 3, 3]);
    let walled: Vec<[i32; 4]> = spans.chain(dams).collect();
    // A building of type `b` near `at` (its middle), the first that fits on
    // a widening ring.
    let place = |taken: &mut Vec<[i32; 4]>, b: BuildingId, at: (i32, i32), turn: u8, gap: i32| {
        let (w, d) = size(b, turn);
        let fits = |t: (i32, i32)| {
            let foot = [t.0, t.1, w, d];
            !overlaps(taken, foot, gap)
                && !overlaps(&walled, foot, 0)
                && world.can_build(b, t, turn).is_ok()
        };
        let centre = (at.0 - w / 2, at.1 - d / 2);
        let tile = (0..14).find_map(|r: i32| {
            (-r..=r)
                .flat_map(|oy| (-r..=r).map(move |ox| (ox, oy)))
                .filter(|&(ox, oy)| ox.abs().max(oy.abs()) == r)
                .map(|(ox, oy)| (centre.0 + ox, centre.1 + oy))
                .find(|&t| fits(t))
        })?;
        taken.push([tile.0, tile.1, w, d]);
        Some(tile)
    };
    let tile16 = |t: (i32, i32)| (t.0 as i16, t.1 as i16);
    // Gates and towers first (walls run up to them), then halls and the
    // rest of each base round its hall, then the walls.
    let order = |w: &Work| match w.kind {
        WorkKind::Hall => 0,
        WorkKind::Gate | WorkKind::Gatehouse => 1,
        WorkKind::Anchor => 2,
        WorkKind::Tower => 3,
        WorkKind::Base => 4,
        WorkKind::Barracks => 5,
        WorkKind::Wall(_) => 6,
    };
    let mut sorted: Vec<&Work> = layout.works.iter().collect();
    sorted.sort_by_key(|w| order(w));
    let mut halls: Vec<(PlayerId, (i32, i32))> = Vec::new();
    for w in sorted {
        let Some(mut owner) = owner_of(w, roles) else {
            continue;
        };
        // A gate held by a side without one (the Choir walks through its
        // own walls, and no one else does) goes to the next of its side
        // whose gate stands on its own (not on veins or power the wall's
        // owner's anchors don't give), so its allies have a way out.
        if matches!(w.kind, WorkKind::Gate | WorkKind::Gatehouse)
            && kits
                .get(usize::from(owner))
                .is_some_and(|k| k.gate.is_none())
        {
            let fed = GROWN | NEEDS_POWER;
            let gated = |p: PlayerId| {
                (kits.get(usize::from(p)).and_then(|k| k.gate))
                    .is_some_and(|g| table.stats[usize::from(g)].flags & fed == 0)
            };
            let side = match w.side {
                Side::Attackers => &roles.attackers,
                Side::Defenders => &roles.defenders,
            };
            let from = usize::from(w.seat);
            owner = (0..side.len())
                .map(|k| side[(from + k) % side.len()])
                .find(|&p| gated(p))
                .unwrap_or(owner);
        }
        let Some(kit) = kits.get(usize::from(owner)) else {
            continue;
        };
        let hp_percent = w.hp_percent;
        let mut lay = |taken: &mut Vec<[i32; 4]>, b: BuildingId, at, turn, gap| {
            let tile = place(taken, b, at, turn, gap)?;
            works.push(WorkSetup {
                building: b,
                tile: tile16(tile),
                turn,
                owner,
                hp_percent,
            });
            Some(tile)
        };
        match w.kind {
            WorkKind::Gate | WorkKind::Gatehouse => {
                let to = w.to.unwrap_or(w.at);
                let mid = ((w.at.0 + to.0 + 1) / 2, (w.at.1 + to.1 + 1) / 2);
                let gate = match w.kind {
                    WorkKind::Gatehouse => kit.gatehouse.or(kit.gate),
                    _ => kit.gate,
                };
                let laid = gate.and_then(|g| {
                    // The gate exactly on its span, or not at all: a gate
                    // off the line would leave a hole beside it.
                    let (gw, gd) = size(g, w.turn);
                    let tile = (mid.0 - gw / 2, mid.1 - gd / 2);
                    let fits = !overlaps(&taken, [tile.0, tile.1, gw, gd], 0)
                        && world.can_build(g, tile, w.turn).is_ok();
                    fits.then(|| {
                        taken.push([tile.0, tile.1, gw, gd]);
                        works.push(WorkSetup {
                            building: g,
                            tile: tile16(tile),
                            turn: w.turn,
                            owner,
                            hp_percent,
                        });
                        [tile.0, tile.1, gw, gd]
                    })
                });
                // No gate (the Choir walks through its own walls): the
                // span is walled over; a gate narrower than the span gets
                // wall either side of it.
                if let Some(wall) = kit.walls.get(1).or(kit.walls.first()).copied() {
                    let span: Vec<(i32, i32)> =
                        gc_sim::walls::wall_tiles(w.at, to).unwrap_or_default();
                    let open: Vec<(i32, i32)> = span
                        .into_iter()
                        .filter(|&t| {
                            laid.is_none_or(|[x, y, gw, gd]| {
                                !(x..x + gw).contains(&t.0) || !(y..y + gd).contains(&t.1)
                            })
                        })
                        .collect();
                    for t in open {
                        lines.push(LineSetup {
                            building: wall,
                            from: tile16(t),
                            to: tile16(t),
                            owner,
                            hp_percent,
                        });
                    }
                }
            }
            WorkKind::Tower => {
                if let Some(t) = kit.tower {
                    lay(&mut taken, t, w.at, 0, 1);
                }
            }
            WorkKind::Hall => {
                if let Some(h) = kit.hall
                    && let Some(tile) = lay(&mut taken, h, w.at, 0, 2)
                {
                    let (hw, hd) = size(h, 0);
                    halls.push((owner, (tile.0 + hw / 2, tile.1 + hd / 2)));
                }
            }
            WorkKind::Anchor => {
                if let Some(a) = kit.anchor {
                    lay(&mut taken, a, w.at, 0, 0);
                }
            }
            WorkKind::Base => {
                let near = (halls.iter().rev())
                    .find(|(p, _)| *p == owner)
                    .map_or(w.at, |&(_, at)| at);
                // A Choir or Brood base round its anchors, then the rest.
                if let Some(a) = kit.anchor {
                    for (ox, oy) in [(9, 0), (0, 9), (-9, 0), (0, -9)] {
                        lay(&mut taken, a, (near.0 + ox, near.1 + oy), 0, 0);
                    }
                }
                for &b in &kit.base {
                    lay(&mut taken, b, near, 0, 1);
                }
            }
            WorkKind::Barracks => {
                if let Some(b) = kit.barracks {
                    lay(&mut taken, b, w.at, 0, 1);
                }
            }
            WorkKind::Wall(level) => {
                let wall = kit
                    .walls
                    .get(usize::from(level.clamp(1, 3) - 1))
                    .or(kit.walls.last())
                    .copied();
                if let Some(wall) = wall {
                    lines.push(LineSetup {
                        building: wall,
                        from: tile16(w.at),
                        to: tile16(w.to.unwrap_or(w.at)),
                        owner,
                        hp_percent,
                    });
                }
            }
        }
    }
    // A Brood's veins run on from its hall by one Pustule after another: a
    // wall's own, too far out for that, are joined up by more between, or
    // the wall would wither in the first minute.
    for (k, kit) in kits.iter().enumerate() {
        let owner = k as PlayerId;
        let grown = |&w: &BuildingId| table.stats[usize::from(w)].flags & GROWN != 0;
        let Some(pustule) = kit.anchor.filter(|_| kit.walls.iter().any(grown)) else {
            continue;
        };
        let (w, d) = size(pustule, 0);
        // Those the ground lets no veins get to.
        let mut cut_off: Vec<[i32; 4]> = Vec::new();
        while let Some((from, reach, to)) = next_vein(table, &works, owner, &cut_off) {
            let spot = (from[1] - reach - d..=from[1] + from[3] + reach)
                .flat_map(|y| {
                    (from[0] - reach - w..=from[0] + from[2] + reach).map(move |x| (x, y))
                })
                .map(|(x, y)| [x, y, w, d])
                .filter(|&f| gap_sq(from, f) <= reach * reach && gap_sq(f, to) < gap_sq(from, to))
                .filter(|&f| !overlaps(&taken, f, 0) && !overlaps(&walled, f, 0))
                .filter(|&f| !overlaps(&gates, f, GATE_CLEAR))
                .filter(|f| world.can_build(pustule, (f[0], f[1]), 0).is_ok())
                .min_by_key(|&f| gap_sq(f, to));
            let Some(foot) = spot else {
                cut_off.push(to);
                continue;
            };
            taken.push(foot);
            works.push(WorkSetup {
                building: pustule,
                tile: tile16((foot[0], foot[1])),
                turn: 0,
                owner,
                hp_percent: 100,
            });
        }
    }
    let holder = |h: &Holding| -> Option<PlayerId> {
        // The defender whose start is nearest holds it.
        let start = |k: usize| layout.defender_starts.get(k).copied().unwrap_or(h.at);
        let dist = |k: usize| (start(k).0 - h.at.0).pow(2) + (start(k).1 - h.at.1).pow(2);
        (0..roles.defenders.len())
            .min_by_key(|&k| dist(k))
            .map(|k| roles.defenders[k])
            .filter(|_| h.held)
    };
    SiegeRecord {
        attackers: roles.mask(),
        clock_ticks: clock.of(layout.clock_secs) * TICKS_PER_SECOND,
        attacker_percent: layout.attacker_percent,
        holdings: (layout.holdings.iter())
            .map(|h| HoldingSetup {
                at: crate::conquest::tile_centre(h.at),
                act: h.act,
                last: h.last,
                adds_time: h.adds_time,
                holder: holder(h),
                kind: h.kind,
            })
            .collect(),
        works,
        lines,
        beacons: (layout.beacons.iter())
            .map(|b| {
                let mut road = [FxVec2::ZERO; ROAD_POINTS];
                for (p, &at) in road.iter_mut().zip(&b.road) {
                    *p = crate::conquest::tile_centre(at);
                }
                BeaconSetup {
                    holding: b.holding as u8,
                    from: crate::conquest::tile_centre(b.from),
                    road,
                    road_len: b.road.len().min(ROAD_POINTS) as u8,
                    delay_ticks: b.delay_secs * TICKS_PER_SECOND,
                    hour: b.hour,
                }
            })
            .collect(),
        relief: (0..layout.beacons.len())
            .flat_map(|k| {
                (roles.defenders.iter()).flat_map(move |&owner| {
                    let f = factions.get(usize::from(owner)).copied();
                    let army = f.map(|f| relief_army(data, f)).unwrap_or_default();
                    army.into_iter().map(move |unit| ReliefSetup {
                        beacon: k as u8,
                        owner,
                        unit,
                    })
                })
            })
            .collect(),
        ways: (layout.ways.iter())
            .filter(|w| w.points.len() >= 2)
            .map(|w| {
                let mut points = [(0, 0); WAY_POINTS];
                let len = w.points.len().min(WAY_POINTS);
                for (p, &q) in points.iter_mut().zip(&w.points) {
                    *p = tile16(q);
                }
                WaySetup {
                    points,
                    len: len as u8,
                    width: w.width,
                }
            })
            .collect(),
        dams: (layout.dams.iter())
            .filter_map(|d| {
                let owner = (!roles.defenders.is_empty())
                    .then(|| roles.defenders[usize::from(d.seat) % roles.defenders.len()])?;
                let building = kits.get(usize::from(owner))?.dam?;
                Some(DamSetup {
                    building,
                    from: tile16(d.from),
                    to: tile16(d.to),
                    width: d.width,
                    owner,
                })
            })
            .collect(),
        ramps: (layout.ramps.iter())
            .map(|r| RampSetup {
                foot: tile16(r.foot),
                top: tile16(r.top),
            })
            .collect(),
        hosts: (factions.iter().enumerate())
            .flat_map(|(owner, &f)| {
                let owner = owner as PlayerId;
                let army = if roles.attackers.contains(&owner) {
                    ATTACKERS_HOST
                } else if roles.defenders.contains(&owner) {
                    DEFENDERS_HOST
                } else {
                    0
                };
                (fighters(data, f, army).into_iter()).map(move |unit| HostSetup { owner, unit })
            })
            .collect(),
    }
}

/// The unit types of a defender of faction `f`'s relief army: its first
/// army's fighters, [`RELIEF_ARMY`] of them.
fn relief_army(data: &GameData, f: Faction) -> Vec<u16> {
    fighters(data, f, RELIEF_ARMY)
}

/// `n` fighters of faction `f`'s first army, over and over.
fn fighters(data: &GameData, f: Faction, n: usize) -> Vec<u16> {
    let fighters: Vec<u16> = (first_army(data, f, false).into_iter())
        .filter(|&u| !data.conquest_units[usize::from(u)].worker())
        .collect();
    fighters.into_iter().cycle().take(n).collect()
}

/// Make `world`, fresh from [`World::conquest`], the Siege `roles` play on
/// `map` (see [`layout`] and [`plan`]): its record for the replay, or None
/// if the world refused it.
pub fn begin(
    rules: (&Table, &GameData),
    world: &mut World,
    map: &Map,
    factions: &[Faction],
    roles: &Roles,
    (clock, size): (SiegeClock, SiegeFortress),
) -> Option<SiegeRecord> {
    let wall = defender_wall(rules.0, factions, roles);
    let layout = layout(map, world, roles, size, wall);
    begin_laid(rules, world, factions, roles, &layout, clock)
}

/// [`begin`] with its layout already worked out.
pub fn begin_laid(
    rules: (&Table, &GameData),
    world: &mut World,
    factions: &[Faction],
    roles: &Roles,
    layout: &Layout,
    clock: SiegeClock,
) -> Option<SiegeRecord> {
    let record = plan(rules, world, factions, roles, layout, clock);
    world.siege(&record.setup()).then_some(record)
}

/// The first defender and its first wall: what the fortress builder asks
/// where a wall can stand.
pub(crate) fn defender_wall(
    table: &Table,
    factions: &[Faction],
    roles: &Roles,
) -> Option<(PlayerId, BuildingId)> {
    let &d = roles.defenders.first()?;
    let f = factions.get(usize::from(d))?;
    Some((d, *Kit::of(table, *f).walls.first()?))
}

/// A Conquest plan made a Siege's: everyone starts with the war chest's
/// store, the match is won by Annihilation (and the Siege's own rulings),
/// and there is no gathering, nor anything to trade with, hire or rob.
/// Its [`ConquestRecord::siege`] is filled in once the world is made.
pub fn conquest_plan(mut plan: ConquestRecord, players: usize) -> ConquestRecord {
    for (k, s) in plan.start.iter_mut().enumerate() {
        *s = if k < players.min(MAX_PARTIES) {
            START_STORE
        } else {
            (0, 0)
        };
    }
    plan.victories = Victories {
        annihilation: true,
        heart: false,
    };
    plan.heart = None;
    plan.camps.clear();
    plan.hamlets.clear();
    plan.posts.clear();
    plan.hires = Default::default();
    plan.sites.clear();
    plan.companies.clear();
    plan.titan = false;
    plan.bloodseeps.clear();
    plan.blooms.clear();
    plan.shrines.clear();
    plan.gut_fog = gc_sim::gut_fog::GutFogLevel::Off;
    plan.low.clear();
    plan
}

/// Each player's first army and workers, beside their hall on `world`
/// (made a Siege already): the opening orders the host gives in the first
/// tick.
pub fn opening(
    data: &GameData,
    world: &World,
    factions: &[Faction],
    roles: &Roles,
) -> Vec<PlayerCommand> {
    let mut out = Vec::new();
    let Some(structures) = world.structures() else {
        return out;
    };
    for (p, &faction) in factions.iter().enumerate() {
        let player = p as PlayerId;
        let attacker = roles.attackers.contains(&player);
        let main = |b: BuildingId| {
            (structures.buildings().get(usize::from(b))).is_some_and(|b| b.role == Role::Main)
        };
        let Some(hall) = structures
            .iter()
            .find(|s| s.owner == player && main(s.building))
        else {
            continue;
        };
        let mid = hall.centre();
        // Towards the enemy: the defenders' halls for an attacker, and the
        // attackers' for a defender.
        let foe = structures
            .iter()
            .find(|s| roles.attackers.contains(&s.owner) != attacker && main(s.building))
            .map_or(mid, |s| s.centre());
        let facing = Angle::of_vec(foe - mid);
        let units = first_army(data, faction, attacker);
        let mut spots: Vec<FxVec2> = Vec::new();
        let r0 = i32::from(hall.width.max(hall.depth)) / 2 + 4;
        for u in units {
            let spot = (0..96).find_map(|k| {
                let lap = k / 16;
                let a = facing.wrapping_add(Angle((k % 16) as u16 * 0x1000));
                let r = r0 + 3 * lap;
                let p = mid + a.to_vec() * gc_fixed::Fx::from_int(r);
                let clear = world.nav().walkable(player, p)
                    && spots
                        .iter()
                        .all(|s| (*s - p).length() >= gc_fixed::Fx::from_int(3));
                clear.then_some(p)
            });
            let Some(p) = spot else {
                continue;
            };
            spots.push(p);
            out.push(PlayerCommand {
                player,
                command: Command::SpawnRegiment {
                    unit: u,
                    position: p,
                    facing,
                },
            });
        }
    }
    out
}

/// The unit types of faction `f`'s first Siege army: its workers (as many
/// as a Conquest start has, at least four), then [`FIRST_ARMY`] regiments
/// of its cheapest fighting types up to tier 2 in turn, one of them its
/// siege kit's ram for an attacker (docs/48, "The siege kit").
pub fn first_army(data: &GameData, f: Faction, attacker: bool) -> Vec<u16> {
    let ours = || {
        (data.conquest_units.iter().enumerate())
            .filter(move |(_, u)| u.faction() == f)
            .map(|(i, u)| (i as u16, u))
    };
    let mut out: Vec<u16> = Vec::new();
    if let Some((w, rec)) = ours().find(|(_, u)| u.worker()) {
        out.extend(std::iter::repeat_n(w, usize::from(rec.start_count).max(4)));
    }
    let mut fighters: Vec<(u16, u8, u16)> = ours()
        .filter(|(_, u)| {
            !u.worker()
                && !u.hero()
                && u.trained_at != NONE
                && u.unlocked_at == NONE
                && u.evolves_from == NONE
                && u.tier <= 2
                && u.cost_grub > 0
                && !matches!(u.class(), Class::Siege | Class::Artillery)
        })
        .map(|(i, u)| (i, u.tier, u.cost_grub))
        .collect();
    fighters.sort_by_key(|&(i, tier, cost)| (tier, cost, i));
    fighters.truncate(4);
    let engine = (attacker)
        .then(|| {
            ours()
                .find(|(_, u)| u.piece() == gc_data::conquest::PIECE_RAM)
                .map(|(i, _)| i)
        })
        .flatten();
    let fighting = FIRST_ARMY - usize::from(engine.is_some());
    out.extend((0..fighting).filter_map(|k| fighters.get(k % fighters.len().max(1)).map(|f| f.0)));
    out.extend(engine);
    out
}

/// A Siege for headless tests, stress scenarios and the Siege golden:
/// Conquest map `choice` grown at map seed 7 between `factions`, the first
/// `attackers` of them attacking, at match seed `seed`; the game (for its
/// minds), its plan (with the Siege's record), the world set out but not
/// yet given its opening orders, and the roles.
#[cfg(test)]
pub(crate) fn headless_setup<'a>(
    real: &'a crate::headless::Real,
    choice: usize,
    factions: &[Faction],
    attackers: usize,
    seed: u64,
) -> (crate::headless::Headless<'a>, ConquestRecord, World, Roles) {
    headless_fortress(
        real,
        choice,
        factions,
        attackers,
        seed,
        SiegeFortress::Castle,
    )
}

/// [`headless_setup`] with a fortress of `fortress` (on a map without its
/// own works).
#[cfg(test)]
pub(crate) fn headless_fortress<'a>(
    real: &'a crate::headless::Real,
    choice: usize,
    factions: &[Faction],
    attackers: usize,
    seed: u64,
    fortress: SiegeFortress,
) -> (crate::headless::Headless<'a>, ConquestRecord, World, Roles) {
    let (game, mut plan, mut world, roles) =
        headless_world(real, choice, factions, attackers, seed);
    let record = begin(
        (&real.table, &real.data),
        &mut world,
        &game.map,
        factions,
        &roles,
        (SiegeClock::Standard, fortress),
    );
    plan.siege = Some(record.expect("the Siege setup refused"));
    (game, plan, world, roles)
}

/// The world of a Siege on map `choice` before its layout is laid (see
/// [`headless_fortress`]).
#[cfg(test)]
pub(crate) fn headless_world<'a>(
    real: &'a crate::headless::Real,
    choice: usize,
    factions: &[Faction],
    attackers: usize,
    seed: u64,
) -> (crate::headless::Headless<'a>, ConquestRecord, World, Roles) {
    let roles = Roles {
        attackers: (0..attackers as PlayerId).collect(),
        defenders: (attackers as PlayerId..factions.len() as PlayerId).collect(),
    };
    let map = crate::conquest::make_map(choice, 0, 7);
    // A story map's day runs from its own hour, as in a lobby match.
    let sky = map.siege.as_ref().map(|siege| {
        let mut sky = gc_replay::SkyRecord {
            runs: true,
            ..Default::default()
        };
        gc_match::battle::story_hours(&mut sky, siege);
        sky
    });
    let mut game = crate::headless::Headless::new(real, map, factions, seed).sided(&roles.teams());
    if let Some(sky) = sky {
        game = game.with_sky(sky);
    }
    let base = game.plan(gc_ui::lobby::Tempo::Standard, Victories::BOTH);
    let plan = conquest_plan(base, factions.len());
    let world = game.world(&plan);
    (game, plan, world, roles)
}

/// [`headless_setup`]'s Siege after its opening: the game, the world and
/// the roles.
#[cfg(test)]
pub(crate) fn headless<'a>(
    real: &'a crate::headless::Real,
    choice: usize,
    factions: &[Faction],
    attackers: usize,
    seed: u64,
) -> (crate::headless::Headless<'a>, World, Roles) {
    headless_sized(
        real,
        choice,
        factions,
        attackers,
        seed,
        SiegeFortress::Castle,
    )
}

/// [`headless`] with a fortress of `fortress` (on a map without its own
/// works).
#[cfg(test)]
pub(crate) fn headless_sized<'a>(
    real: &'a crate::headless::Real,
    choice: usize,
    factions: &[Faction],
    attackers: usize,
    seed: u64,
    fortress: SiegeFortress,
) -> (crate::headless::Headless<'a>, World, Roles) {
    let (game, _, mut world, roles) =
        headless_fortress(real, choice, factions, attackers, seed, fortress);
    let orders = opening(&real.data, &world, factions, &roles);
    let stats = world.tick(&orders);
    assert_eq!(
        stats.commands_applied as usize,
        orders.len(),
        "opening orders refused"
    );
    (game, world, roles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Real;

    /// A Siege on Conquest map `choice` between `factions`, the first
    /// `attackers` of them attacking: the world after its opening, and the
    /// roles.
    fn siege(real: &Real, choice: usize, factions: &[Faction], attackers: usize) -> (World, Roles) {
        let (_, world, roles) = headless(real, choice, factions, attackers, 11);
        (world, roles)
    }

    fn mains(world: &World, p: PlayerId) -> Vec<u8> {
        let s = world.structures().unwrap();
        (s.iter())
            .filter(|v| v.owner == p && v.finished())
            .filter_map(|v| s.buildings().get(usize::from(v.building)))
            .filter(|b| b.role == Role::Main)
            .map(|b| b.tier)
            .collect()
    }

    fn walls(world: &World, p: PlayerId) -> usize {
        let s = world.structures().unwrap();
        (s.iter())
            .filter(|v| v.owner == p)
            .filter(|v| s.buildings()[usize::from(v.building)].flags & LINE != 0)
            .count()
    }

    #[test]
    fn every_side_size_sets_out_a_fortress_bases_and_armies() {
        use Faction::*;
        let real = Real::load();
        for (choice, factions, attackers) in [
            (0, vec![EmberClans, CarrionConcord], 1),
            (0, vec![Brood, EmberClans, Choir], 1),
            (
                3,
                vec![EmberClans, Brood, CarrionConcord, Choir, EmberClans],
                2,
            ),
            (
                4,
                vec![
                    Choir,
                    CarrionConcord,
                    Brood,
                    EmberClans,
                    Brood,
                    CarrionConcord,
                ],
                3,
            ),
        ] {
            let (world, roles) = siege(&real, choice, &factions, attackers);
            let what = format!("map {choice}, {factions:?}");
            for p in 0..factions.len() as PlayerId {
                assert_eq!(
                    mains(&world, p),
                    vec![2],
                    "{what}: player {p}'s hall at tier 2"
                );
                let bank = world.bank(p).unwrap();
                assert!(bank.supply_used > 0, "{what}: player {p}'s first army");
                assert!(bank.grub > 3000, "{what}: player {p}'s war chest");
            }
            let mut world = world;
            for _ in 0..3 * TICKS_PER_SECOND {
                world.tick(&[]);
            }
            let walled: usize = roles.defenders.iter().map(|&p| walls(&world, p)).sum();
            let towns: Vec<bool> = (roles.defenders.iter())
                .map(|&p| world.structures().unwrap().towns().walled(p))
                .collect();
            assert!(walled > 40, "{what}: the defenders' walls: {walled} tiles");
            assert!(
                towns.iter().all(|&t| t),
                "{what}: every defender inside a walled town"
            );
            assert!(world.holdings().iter().any(|h| h.last));
        }
    }

    /// Every fortress of a Brood or Choir defender is fed: 5 seconds in,
    /// with nobody near it, all its walls stand as they were laid.
    #[test]
    fn a_grown_or_powered_fortress_keeps_its_walls() {
        use Faction::*;
        let real = Real::load();
        for fed in [Brood, Choir] {
            for choice in (0..5)
                .chain((0..gc_map::SIEGE_MAPS.len()).map(|k| gc_ui::lobby::FIRST_STORY_MAP + k))
            {
                // (Alone, and sharing the fortress with one of its own.)
                for factions in [&[EmberClans, fed][..], &[EmberClans, fed, fed]] {
                    let (mut world, roles) = siege(&real, choice, factions, 1);
                    world.tick(&[]);
                    // (Some a story map lays worn.)
                    let state = |world: &World| -> (usize, u64) {
                        let s = world.structures().unwrap();
                        let tiles = (s.iter())
                            .filter(|v| roles.defenders.contains(&v.owner))
                            .filter(|v| s.buildings()[usize::from(v.building)].flags & LINE != 0);
                        tiles.fold((0, 0), |(n, hp), v| (n + 1, hp + u64::from(v.hp)))
                    };
                    let laid = state(&world);
                    for _ in 0..5 * TICKS_PER_SECOND {
                        world.tick(&[]);
                    }
                    let now = state(&world);
                    let what = format!("map {choice}, {factions:?}: {laid:?}, then {now:?}");
                    assert!(now.0 == laid.0 && now.1 >= laid.1, "{what}");
                }
            }
        }
    }

    /// Every story map, for 1v1, 2v1, 1v2, 2v3 and 3v3: every player's
    /// hall and first army, the map's walls and gates standing, and its
    /// beats laid (beacons, hidden ways and their huts, dams and theirs).
    #[test]
    fn every_story_map_lays_its_works_and_beats_for_every_side_size() {
        use Faction::*;
        use gc_map::def::BeatDef;
        let real = Real::load();
        let all = [EmberClans, CarrionConcord, Brood, Choir, EmberClans, Brood];
        for (k, &(file, _)) in gc_map::SIEGE_MAPS.iter().enumerate() {
            let def = gc_map::siege_map(file).unwrap().siege.unwrap();
            let choice = gc_ui::lobby::FIRST_STORY_MAP + k;
            for (players, attackers) in [(2, 1), (3, 2), (3, 1), (5, 2), (6, 3)] {
                let factions = &all[..players];
                let (world, roles) = siege(&real, choice, factions, attackers);
                let what = format!("{file}, {attackers}v{}", players - attackers);
                for p in 0..players as PlayerId {
                    assert_eq!(mains(&world, p), vec![2], "{what}: player {p}'s hall");
                    let bank = world.bank(p).unwrap();
                    assert!(bank.supply_used > 0, "{what}: player {p}'s first army");
                }
                // Every wall tile the map writes stands (a dam's are walls
                // too), but where the ground refuses one.
                let walled: usize = roles.defenders.iter().map(|&p| walls(&world, p)).sum();
                let written = (def.works.iter())
                    .filter(|w| usize::from(w.min_players) <= players)
                    .filter(|w| matches!(w.kind, gc_map::def::WorkKind::Wall(_)))
                    .flat_map(|w| gc_sim::walls::line_steps(w.at, w.to.unwrap_or(w.at)))
                    .collect::<std::collections::BTreeSet<_>>()
                    .len();
                assert!(
                    walled + 2 >= written,
                    "{what}: {walled} of the map's {written} wall tiles"
                );
                let s = world.structures().unwrap();
                let gates = (s.iter())
                    .filter(|v| s.buildings()[usize::from(v.building)].flags & GATE != 0)
                    .count();
                // (The Choir walks through its own walls and has no gate.)
                let gated = (def.works.iter())
                    .filter(|w| {
                        use gc_map::def::WorkKind::{Gate, Gatehouse};
                        matches!(w.kind, Gate | Gatehouse)
                    })
                    .filter(|w| usize::from(w.min_players) <= players)
                    .any(|w| {
                        let d = roles.defenders[usize::from(w.seat) % roles.defenders.len()];
                        factions[usize::from(d)] != Choir
                    });
                assert!(gates > 0 || !gated, "{what}: its gates");
                let view = world.siege_view().unwrap();
                assert!(
                    world.holdings().iter().any(|h| h.last),
                    "{what}: the last objective"
                );
                let kinds = |f: fn(HoldingKind) -> bool| {
                    world.holdings().iter().filter(|h| f(h.kind)).count()
                };
                for beat in &def.beats {
                    match beat {
                        BeatDef::Beacon { .. } => assert!(
                            kinds(|k| k == HoldingKind::Beacon) > 0,
                            "{what}: its beacon"
                        ),
                        BeatDef::HiddenWay { .. } => assert!(
                            kinds(|k| matches!(k, HoldingKind::Hut { .. })) > 0,
                            "{what}: its hidden way's hut"
                        ),
                        BeatDef::DamHolding { .. } => assert!(
                            kinds(|k| matches!(k, HoldingKind::Dam { .. })) > 0,
                            "{what}: its dam's holding"
                        ),
                    }
                }
                assert!(view.clock_end.is_some(), "{what}: the clock");
            }
        }
    }

    #[test]
    fn the_defenders_town_is_walled_round_and_they_win_on_the_clock() {
        use Faction::*;
        let real = Real::load();
        let (mut world, roles) = siege(&real, 0, &[CarrionConcord, EmberClans], 1);
        for _ in 0..3 * TICKS_PER_SECOND {
            world.tick(&[]);
        }
        let d = roles.defenders[0];
        assert!(
            world.structures().unwrap().towns().walled(d),
            "the ring closes round the keep"
        );
        let end = world.siege_view().unwrap().clock_end.unwrap();
        while world.verdict().is_none() && world.battle_ticks() <= end + TICKS_PER_SECOND {
            world.tick(&[]);
        }
        let v = world.verdict().expect("decided");
        assert_eq!((v.by, v.holder), (gc_sim::Win::Clock, d));
    }
}
