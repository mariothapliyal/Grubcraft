//! How a lobby Siege (docs/48-siege.md) is set out: who attacks and who
//! defends, the land's layout (its works, holdings and camps), and the
//! [`SiegeRecord`] and opening orders every machine makes alike from the
//! lobby's settings, the map and the game data.
//!
//! A story map writes its own layout; until a map has one, a fortress is
//! laid on its land ([`fortress`]): a walled square round the start
//! farthest from the attackers' camp, gates on every side, towers at the
//! corners and by the main gate, a forward post on the way in, the gate
//! itself to take, the keep to hold, and a beacon behind the keep whose
//! relief army comes in at the map's edge behind the attackers' camp.

use gc_data::conquest::{Class, NONE};
use gc_data::{Faction, GameData};
use gc_fixed::{Angle, FxVec2};
use gc_map::{Kind, Map};
use gc_replay::{ConquestRecord, SiegeRecord};
use gc_sim::siege::{
    ATTACKER_PERCENT, BEACON_DELAY_SECS, BeaconSetup, DamSetup, HoldingKind, HoldingSetup,
    LineSetup, ROAD_POINTS, ReliefSetup, START_STORE, WAY_POINTS, WaySetup, WorkSetup,
};
use gc_sim::structures::{BuildingId, GATE, GROWN, LINE, NEEDS_POWER, POWERS_FIELD, Role, VEINS};
use gc_sim::{Command, MAX_PARTIES, PlayerCommand, PlayerId, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{ATTACKING_TEAM, MatchStart, SiegeClock};

use crate::buildings::Table;

/// The clock a map without its own runs, seconds: half an hour.
pub const FORTRESS_CLOCK_SECS: u32 = 30 * 60;
/// Half the side of a fortress's wall square, tiles.
const RING: i32 = 16;
/// How far apart the attackers' camps stand, tiles.
const CAMP_SPACING: i32 = 14;
/// Regiments each side's first army has (and how many of them are siege
/// engines, for an attacker whose faction has one at tier 2).
const FIRST_ARMY: usize = 8;
/// Regiments in each defender's relief army.
const RELIEF_ARMY: usize = 6;
/// A relief army comes in this far inside the map's edge, tiles.
const EDGE_MARGIN: i32 = 10;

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
}

/// The layout of a Siege on `map` for `roles`.
pub fn layout(map: &Map, roles: &Roles) -> Layout {
    fortress(map, roles)
}

/// A fortress on `map`'s land (see the module docs).
pub fn fortress(map: &Map, roles: &Roles) -> Layout {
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
        // Along x for the north and south sides, turned for the others.
        works.push(defender(
            kind,
            gate_from,
            Some(gate_to),
            u8::from(sx == 0),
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
    }
}

/// The types of faction `f`'s buildings that matter to a Siege.
struct Kit {
    hall: Option<BuildingId>,
    base: Vec<BuildingId>,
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
            tower: first(Role::Defence, 0),
            gate,
            gatehouse: gate.and_then(up_from),
            walls,
            dam: first(Role::Dam, 0),
        }
    }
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
    // A building of type `b` near `at` (its middle), the first that fits on
    // a widening ring.
    let place = |taken: &mut Vec<[i32; 4]>, b: BuildingId, at: (i32, i32), turn: u8, gap: i32| {
        let (w, d) = size(b, turn);
        let fits = |t: (i32, i32)| {
            let foot = [t.0, t.1, w, d];
            !overlaps(taken, foot, gap) && world.can_build(b, t, turn).is_ok()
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
        WorkKind::Wall(_) => 5,
    };
    let mut sorted: Vec<&Work> = layout.works.iter().collect();
    sorted.sort_by_key(|w| order(w));
    let mut halls: Vec<(PlayerId, (i32, i32))> = Vec::new();
    for w in sorted {
        let Some(owner) = owner_of(w, roles) else {
            continue;
        };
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
    }
}

/// The unit types of a defender of faction `f`'s relief army: its first
/// army's fighters, [`RELIEF_ARMY`] of them.
fn relief_army(data: &GameData, f: Faction) -> Vec<u16> {
    let fighters: Vec<u16> = (first_army(data, f, false).into_iter())
        .filter(|&u| !data.conquest_units[usize::from(u)].worker())
        .collect();
    fighters.into_iter().cycle().take(RELIEF_ARMY).collect()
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
    clock: SiegeClock,
) -> Option<SiegeRecord> {
    let record = plan(rules, world, factions, roles, &layout(map, roles), clock);
    world.siege(&record.setup()).then_some(record)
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
/// of its cheapest fighting types up to tier 2 in turn, one of them a
/// siege engine for an attacker whose faction has one.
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
                .filter(|(_, u)| u.class() == Class::Siege && u.tier <= 2 && u.trained_at != NONE)
                .min_by_key(|(i, u)| (u.cost_grub, *i))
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
    let roles = Roles {
        attackers: (0..attackers as PlayerId).collect(),
        defenders: (attackers as PlayerId..factions.len() as PlayerId).collect(),
    };
    let map = crate::conquest::make_map(choice, 0, 7);
    let game = crate::headless::Headless::new(real, map, factions, seed).sided(&roles.teams());
    let base = game.plan(gc_ui::lobby::Tempo::Standard, Victories::BOTH);
    let mut plan = conquest_plan(base, factions.len());
    let mut world = game.world(&plan);
    let record = begin(
        (&real.table, &real.data),
        &mut world,
        &game.map,
        factions,
        &roles,
        SiegeClock::Standard,
    );
    plan.siege = Some(record.expect("the Siege setup refused"));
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
    let (game, _, mut world, roles) = headless_setup(real, choice, factions, attackers, seed);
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
