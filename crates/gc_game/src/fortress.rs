//! The fortress builder (docs/48-siege.md, stage 6): the fortress a Siege
//! lays on a map without its own works (every Conquest map, grown land
//! among them), in the lobby's size: an Outpost (one ring of wall round
//! the keep), a Castle (a bailey wall round a walled keep) or a Citadel (a
//! town wall, a bailey wall and the keep's).
//!
//! Each ring is laid as the computer players lay a ring round their own
//! town ([`gc_ai::ringwork`]): the fewest wall tiles that, with the
//! cliffs, deep water and map edge, shut the ground the ring keeps (its
//! room round the keep, the bases it houses and the ring inside it) off
//! from everything further out, bending out to stand on a crest. So a ring
//! leans on the land: a cliff or a lake closes a stretch for nothing, and
//! a fortress on a hill has its walls on the brow. Rings are drawn as
//! straight lines (the walls a map lays finished are lines).
//!
//! Gates: the outer ring has a gatehouse facing the attackers' camp and a
//! side gate; each ring inside it has one gate, turned away from the gate
//! of the ring round it (the bailey's to one side, a Citadel's keep's at
//! the back), so whoever breaks in walks round under the walls before the
//! next gate. Towers flank each ring's gate and stand along the walls (12
//! at most, with the forward post's two); a faction whose walls are fed
//! (the Brood's veins, the Choir's power) gets its anchors along each
//! ring.
//!
//! Acts come from the rings: act 1 the forward post on the way in (and the
//! land's Shrines outside the walls); act 2 the yard inside the outer
//! gate (a Citadel's town and its bailey both); act 3 the keep, the last
//! objective. The first defender's hall stands in the keep; the others in
//! the bailey or town round it (an Outpost has them all in its one ring),
//! so each has a part of the fortress of their own to lose. A hall outside
//! the keep gets a ward: the fewest walls that close round its base with
//! the rings standing (a town is walled only by walls near its hall).
//!
//! The keep is the start farthest from the attackers' camp, moved in from
//! the map's edge and onto open ground. Where a ring can't be laid (no
//! ground for it, or no place for its main gate), the plain square
//! fortress is laid instead ([`crate::siege_plan::square`]).
//!
//! It runs on every machine at match start, so it uses only adding,
//! multiplying and square roots on its floats (the same everywhere).

use gc_ai::ringwork::{self, Door, Ground, Site};
use gc_map::{Kind, Map};
use gc_sim::siege::{ATTACKER_PERCENT, BEACON_DELAY_SECS, HoldingKind};
use gc_sim::structures::BuildingId;
use gc_sim::terrain::HIGH_GROUND;
use gc_sim::{PlayerId, Refusal, World};
use gc_ui::lobby::SiegeFortress;

use crate::siege_plan::{
    CAMP_SPACING, EDGE_MARGIN, Holding, Layout, LayoutBeacon, Roles, Side, Work, WorkKind,
};

/// A ring of the fortress, from the keep out: the room it keeps beyond
/// the ring inside it (or round the keep's middle), tiles, and its wall's
/// level.
#[derive(Clone, Copy, Debug)]
struct Ring {
    room: i32,
    level: u8,
}

/// The rings of a fortress of `size` for `defenders` defending players:
/// an outer ring a little wider for each defender past the first.
fn rings(size: SiegeFortress, defenders: usize) -> Vec<Ring> {
    let more = 3 * defenders.saturating_sub(1) as i32;
    match size {
        SiegeFortress::Outpost => vec![Ring {
            room: 13 + 2 * defenders.saturating_sub(1) as i32,
            level: 2,
        }],
        SiegeFortress::Castle => vec![
            Ring { room: 11, level: 3 },
            Ring {
                room: 13 + more,
                level: 2,
            },
        ],
        SiegeFortress::Citadel => vec![
            Ring { room: 11, level: 3 },
            Ring { room: 12, level: 2 },
            Ring {
                room: 14 + more,
                level: 1,
            },
        ],
    }
}

/// The clock of a fortress of `size`, seconds (before the lobby's Clock
/// setting).
pub fn clock_secs(size: SiegeFortress) -> u32 {
    60 * match size {
        SiegeFortress::Outpost => 20,
        SiegeFortress::Castle => 30,
        SiegeFortress::Citadel => 40,
    }
}

/// How far past a ring's kept ground its square of land reaches, tiles:
/// room for the ring to bend out to a crest or round a cliff.
const MARGIN: i32 = 10;
/// The room kept round each defender's hall in the ring that houses it,
/// tiles: its base goes up round it.
const BASE_ROOM: i32 = 8;
/// How far round an inner ring's walls the ring outside it keeps, tiles.
const INNER_ROOM: i32 = 3;
/// How far from the keep's middle the forward post stands beyond the
/// outer ring's room, tiles, and at most this share of the way to the
/// attackers' camp.
const POST_OUT: i32 = 26;
const POST_SHARE: f32 = 0.55;
/// Towers: along a ring at least this far apart, tiles; at most this many
/// in all (the forward post's two among them; `gc_sim::siege::TOWER_CAP`).
const TOWER_SPACING: i32 = 16;
const TOWERS: usize = 12;
/// Anchors (the Brood's Pustules, the Choir's Resonators) along a ring at
/// most this far apart, tiles: near enough for veins and power to run
/// all the way round.
const ANCHOR_SPACING: i32 = 5;
/// How far inside its wall a tower or an anchor stands, tiles.
const INSIDE: i32 = 3;
/// Gates of one ring at least this far apart, tiles.
const GATE_APART: i32 = 10;
/// How far inside its gate a yard's holding is, at most, tiles.
const YARD: i32 = 6;

/// A tile of the map.
type Tile = (i32, i32);

/// A ring laid: its square of land, its layout, its gates (the main gate
/// first) and its wall tiles.
struct Laid {
    site: Site,
    layout: ringwork::Layout,
    doors: Vec<Door>,
    tiles: Vec<(i32, i32)>,
}

impl Laid {
    fn town(&self, t: (i32, i32)) -> bool {
        self.layout.town(&self.site, t)
    }
}

/// The fortress of `size` on `map` (made into `world`) for `roles`, or
/// `None` where a ring can't be laid.
pub fn fortress(
    map: &Map,
    world: &World,
    roles: &Roles,
    size: SiegeFortress,
    wall: Option<(PlayerId, BuildingId)>,
) -> Option<Layout> {
    let n = map.tiles as i32;
    let starts = map.starts();
    let camp = starts.first().copied().unwrap_or((n / 4, n / 4));
    let far = |s: &(i32, i32)| (s.0 - camp.0).pow(2) + (s.1 - camp.1).pow(2);
    let keep = (starts.iter().copied().max_by_key(far)).unwrap_or((3 * n / 4, 3 * n / 4));
    let defenders = roles.defenders.len().max(1);
    let plan = rings(size, defenders);
    // The rings' kept radii from the keep's middle.
    let radii: Vec<i32> = (plan.iter())
        .scan(0, |r, ring| {
            *r += ring.room;
            Some(*r)
        })
        .collect();
    let outer = radii[radii.len() - 1];
    // The fortress stays on the map, with room round its outer ring.
    let margin = (outer + BASE_ROOM + MARGIN + 2).min(n / 2);
    let keep = (
        keep.0.clamp(margin, n - 1 - margin),
        keep.1.clamp(margin, n - 1 - margin),
    );
    // On open ground (the start, moved in from the edge, may be on a
    // cliff), with room for the keep's hall round it.
    let keep = open_near(world, keep, n, KEEP_SHIFT)?;
    // How the land lies for a wall, worked out once for the ground every
    // ring (out to its widest try) and ward is laid on.
    let grid = Grid::of(world, n, wall, keep, outer + ringwork::REACH + 6);
    let ground = |x: i32, y: i32| grid.ground((x, y));
    // Its frame: `u` toward the camp, `p` across.
    let (dx, dy) = ((camp.0 - keep.0) as f32, (camp.1 - keep.1) as f32);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let u = (dx / len, dy / len);
    let p = (-u.1, u.0);
    let at = |dir: (f32, f32), tiles: f32| offset(keep, dir, tiles);
    let mix = |a: f32, b: f32| {
        let (x, y) = (u.0 * a + p.0 * b, u.1 * a + p.1 * b);
        let l = (x * x + y * y).sqrt().max(f32::EPSILON);
        (x / l, y / l)
    };
    // Where each defender's hall stands, and the ring that houses it: the
    // first in the keep; the others round it (an Outpost), or in the
    // bailey (a Castle; a Citadel's second), or in the town (a Citadel's
    // others); to the back and the sides, clear of the mouths of the
    // gates, in this order:
    let (side, back_side, back_other, back) = (
        mix(0.0, 1.0),
        mix(-1.0, 1.0),
        mix(-1.0, -1.0),
        mix(-1.0, 0.0),
    );
    let across = mix(0.0, -1.0);
    let (front_side, front_other) = (mix(1.0, 1.0), mix(1.0, -1.0));
    let order: Vec<(f32, f32)> = match size {
        // The side gate is on `p` (the back corners last: 9 tiles out
        // on a slant is too near the keep's hall).
        SiegeFortress::Outpost => vec![across, back, side, back_other, back_side],
        // The keep's gate is on `-p`, the bailey's side gate on `p`, its
        // gatehouse ahead.
        SiegeFortress::Castle => vec![back_side, back_other, back, front_side, front_other],
        // The town's: the bailey's gate is on `-p` and the town wall's side
        // gate on `p` (a Citadel's second defender is in the bailey, on
        // `p`, clear of its gate on `-p` and the keep's at the back).
        SiegeFortress::Citadel => vec![back_side, back_other, back, front_side, front_other],
    };
    let homes: Vec<((i32, i32), usize)> = (0..defenders)
        .map(|k| {
            if k == 0 {
                return (keep, 0);
            }
            let (ring, dir) = match size {
                SiegeFortress::Outpost => (0, order[(k - 1) % order.len()]),
                SiegeFortress::Castle => (1, order[(k - 1) % order.len()]),
                SiegeFortress::Citadel if k == 1 => (1, side),
                SiegeFortress::Citadel => (2, order[(k - 2) % order.len()]),
            };
            let tiles = match ring {
                // Far enough out of the keep's hall on a slant too.
                0 => (radii[0] - BASE_ROOM - 1).max(9) as f32,
                _ => (radii[ring - 1] + radii[ring]) as f32 / 2.0,
            };
            // On open ground near there (not on a cliff or in a lake).
            let home = at(dir, tiles);
            (open_near(world, home, n, HOME_SHIFT).unwrap_or(home), ring)
        })
        .collect();
    // The gates each ring wants, toward a point far off: the outer ring's
    // gatehouse toward the camp and its side gate across; the others
    // turned away from the ring round them.
    let last = plan.len() - 1;
    let wants = |ring: usize| -> Vec<(f32, f32)> {
        if ring == last {
            return vec![mix(1.0, 0.0), mix(0.0, 1.0)];
        }
        match (plan.len(), ring) {
            (3, 0) => vec![mix(-1.0, 0.0)],
            _ => vec![mix(0.0, -1.0)],
        }
    };
    // Ring `k` round `inner` (the ring inside it), its room round the keep
    // `more` tiles more than planned, ground no wall can stand on gone
    // round (or, with `gaps`, left open: a breach the land makes).
    let lay_ring = |k: usize, inner: Option<&Laid>, more: i32, gaps: bool| -> Option<Laid> {
        let r = radii[k] + more;
        let reach = r + BASE_ROOM + MARGIN;
        let mut site = site_round(
            |x, y| match ground(x, y) {
                Ground::Hard if gaps => Ground::Open,
                g => g,
            },
            keep,
            reach,
        );
        // What it keeps: its room round the keep, the bases it houses
        // with room round them, and the ring inside with room round it.
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r {
                    site.keep_tile((keep.0 + dx, keep.1 + dy));
                }
            }
        }
        for &(home, _) in homes.iter().filter(|h| h.1 <= k) {
            keep_square(&mut site, home, BASE_ROOM);
        }
        if let Some(inner) = inner {
            for &t in &inner.tiles {
                keep_square(&mut site, t, INNER_ROOM);
            }
            for d in &inner.doors {
                keep_square(&mut site, d.step(1), INNER_ROOM);
            }
        }
        site.keep_joined(keep);
        for i in 0..site.ground.len() {
            site.vantage[i] = site.ground[i] == Ground::Open && crest(world, keep, site.tile(i));
        }
        let first = ringwork::lay_lines(&site, None)?;
        // Its gates: the main gate where it wants it, else turned a little
        // further round; a side gate where it wants it, or none.
        let mut doors: Vec<Door> = Vec::new();
        for (w, dir) in wants(k).into_iter().enumerate() {
            let turns: &[(f32, f32)] = if w == 0 {
                &MAIN_GATE_TURNS
            } else {
                &[(1.0, 0.0)]
            };
            let found = turns.iter().find_map(|&(c, s)| {
                let toward = at(turned(dir, c, s), 3.0 * reach as f32);
                gate(&site, &first, toward, &doors)
            });
            match found {
                Some(d) => doors.push(d),
                None if w == 0 => return None,
                None => {}
            }
        }
        // Laid through its gates; a side gate the ring doesn't run
        // through is left out and the ring laid again.
        for _ in 0..2 {
            let mut gated = site.clone();
            for &d in &doors {
                gated.set_door(d);
            }
            let layout = ringwork::lay_lines(&gated, Some(doors[0].mid))?;
            let through = |d: &Door| runs_through(&layout, &gated, *d);
            if !through(&doors[0]) {
                return None;
            }
            if doors.iter().all(through) {
                return Some(Laid {
                    tiles: wall_tiles(&layout),
                    site: gated,
                    layout,
                    doors,
                });
            }
            doors.retain(through);
        }
        None
    };
    let mut laid: Vec<Laid> = Vec::new();
    for k in 0..plan.len() {
        // As planned; else a little tighter or wider, to miss what it
        // can't stand on; else with gaps where the land allows no wall.
        let tries = [(0, false), (-2, false), (3, false), (6, false), (0, true)];
        let ring =
            (tries.into_iter()).find_map(|(more, gaps)| lay_ring(k, laid.last(), more, gaps))?;
        laid.push(ring);
    }
    let outer_ring = &laid[last];
    let main = outer_ring.doors[0];
    let defender_starts: Vec<(i32, i32)> = homes.iter().map(|h| h.0).collect();
    // A work's seat: the defender whose hall is nearest it, so each
    // holds the walls round their own part of the fortress.
    let seat_of = |t: (i32, i32)| -> u8 {
        (defender_starts.iter().enumerate())
            .min_by_key(|(_, s)| (s.0 - t.0).pow(2) + (s.1 - t.1).pow(2))
            .map_or(0, |(k, _)| k as u8)
    };
    let defender = |kind, at, to, turn, seat| Work {
        kind,
        at,
        to,
        turn,
        side: Side::Defenders,
        seat,
        hp_percent: 100,
    };
    // A gate: 1 tile across and 3 deep unturned, standing in a wall that
    // runs north to south; turned once in one running east to west.
    let gate_work = |kind, d: &Door, seat| {
        let [from, _, to] = d.tiles();
        defender(kind, from, Some(to), u8::from(d.out.1 != 0), seat)
    };
    let main_out = main.step(1);
    let mut works = Vec::new();
    // Each wall's ends, owner and inside (where its anchors go).
    let mut fed: Vec<(Tile, Tile, u8, Tile)> = Vec::new();
    for (k, ring) in laid.iter().enumerate() {
        let level = plan[k].level;
        for piece in &ring.layout.pieces {
            let (a, b) = piece.ends();
            let seat = seat_of(((a.0 + b.0) / 2, (a.1 + b.1) / 2));
            works.push(defender(WorkKind::Wall(level), a, Some(b), 0, seat));
            fed.push((a, b, seat, keep));
        }
        for (g, d) in ring.doors.iter().enumerate() {
            // The outer ring's main gate is a gatehouse.
            let kind = if k == last && g == 0 {
                WorkKind::Gatehouse
            } else {
                WorkKind::Gate
            };
            works.push(gate_work(kind, d, seat_of(d.mid)));
        }
    }
    // Each defender's hall outside the keep gets a ward of its own: the
    // fewest walls that close round its base with the rings' walls (and
    // the wards before it) standing, laid as the rings are, with a gate
    // toward the outer gate. Mostly that is a cross wall either side from
    // the ring inside to the ring outside; so every hall has a walled town
    // in reach (`gc_sim::towns::TOWN_REACH`) and the bailey is no open
    // yard.
    let mut standing: Vec<(i32, i32)> = (laid.iter())
        .flat_map(|ring| {
            let gates = ring.doors.iter().flat_map(|d| d.tiles());
            ring.tiles.iter().copied().chain(gates)
        })
        .collect();
    for (k, &(home, ring)) in homes.iter().enumerate().filter(|h| h.1.1 > 0) {
        let Some(ward) = ward(&ground, home, &standing, main_out) else {
            continue;
        };
        let level = plan[ring].level;
        let seat = k as u8;
        for piece in &ward.layout.pieces {
            let (a, b) = piece.ends();
            works.push(defender(WorkKind::Wall(level), a, Some(b), 0, seat));
            fed.push((a, b, seat, home));
        }
        for d in &ward.doors {
            works.push(gate_work(WorkKind::Gate, d, seat));
            standing.extend(d.tiles());
        }
        standing.extend(ward.tiles);
    }
    // Anchors along every wall, its own owner's, near enough each other
    // that veins and power run all the way along it (a Choir wall without
    // power is no wall), inside it: toward the keep, or a ward's hall.
    let mut set: Vec<((i32, i32), u8)> = Vec::new();
    let mut anchors = Vec::new();
    for (a, b, seat, centre) in fed {
        for t in gc_sim::walls::line_steps(a, b) {
            if (set.iter()).all(|&(s, q)| q != seat || apart(s, t) >= ANCHOR_SPACING) {
                set.push((t, seat));
                let at = toward(t, centre, 2);
                anchors.push(defender(WorkKind::Anchor, at, None, 0, seat));
            }
        }
    }
    works.extend(anchors);
    // The forward post: a pair of towers on the way in.
    let post_out = ((outer + POST_OUT) as f32).min(POST_SHARE * len);
    let post = at(u, post_out.max((outer + 12) as f32));
    let mut towers: Vec<(i32, i32)> = [-1.0, 1.0].map(|s| offset(post, p, 6.0 * s)).to_vec();
    // Towers either side of each ring's main gate, outer ring first, then
    // along the walls.
    for ring in laid.iter().rev() {
        let d = ring.doors[0];
        let along = (d.out.1.abs(), d.out.0.abs());
        for s in [-3, 3] {
            let t = d.step(-INSIDE);
            towers.push((t.0 + along.0 * s, t.1 + along.1 * s));
        }
    }
    for ring in laid.iter().rev() {
        for &t in &ring.tiles {
            let at = toward(t, keep, INSIDE);
            if towers.len() < TOWERS && towers.iter().all(|s| apart(*s, at) >= TOWER_SPACING) {
                towers.push(at);
            }
        }
    }
    towers.truncate(TOWERS);
    for &at in &towers {
        works.push(defender(WorkKind::Tower, at, None, 0, seat_of(at)));
    }
    // Every defender's hall and base, every attacker's at the camp.
    let attacker_starts: Vec<(i32, i32)> = (0..roles.attackers.len().max(1))
        .map(|k| {
            let off = (k as f32 - (roles.attackers.len() as f32 - 1.0) / 2.0) * CAMP_SPACING as f32;
            let at = offset(camp, p, off);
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
    // The holdings: act 1 the forward post, act 2 the yard inside the
    // outer gate (and a Citadel's bailey's), act 3 the keep.
    let ground = |at, act, last, adds_time| Holding {
        at,
        act,
        last,
        adds_time,
        held: true,
        kind: HoldingKind::Ground,
    };
    let yard = |k: usize, d: Door| {
        (2..=YARD)
            .rev()
            .map(|s| d.step(-s))
            .find(|&t| laid[k].town(t) && (k == 0 || !laid[k - 1].town(t)))
            .unwrap_or(d.step(-2))
    };
    let mut holdings = vec![
        ground(post, 1, false, true),
        ground(yard(last, main), 2, false, false),
    ];
    if size == SiegeFortress::Citadel {
        holdings.push(ground(yard(1, laid[1].doors[0]), 2, false, false));
    }
    holdings.push(ground(keep, 3, true, false));
    // The land's own Shrines outside the walls, nearest the way in first,
    // are act 1's other ground.
    let mut shrines: Vec<(i32, i32)> = (map.objects_of(Kind::Shrine))
        .map(|o| o.at)
        .filter(|&s| !outer_ring.town(s))
        .collect();
    let off_line = |s: &(i32, i32)| {
        let (sx, sy) = ((s.0 - keep.0) as f32, (s.1 - keep.1) as f32);
        (sx * u.1 - sy * u.0).abs() as i32
    };
    shrines.sort_by_key(off_line);
    for at in shrines.into_iter().take(2) {
        holdings.push(Holding {
            held: false,
            ..ground(at, 1, false, false)
        });
    }
    // The beacon: a watch fire at the back of the keep, its relief army
    // coming in at the map's edge behind the attackers' camp and marching
    // on the main gate.
    let beacon_at = (2..=radii[0] - 4)
        .rev()
        .map(|s| at(mix(-1.0, 0.0), s as f32))
        .find(|&t| laid[0].town(t))
        .unwrap_or(keep);
    holdings.push(Holding {
        kind: HoldingKind::Beacon,
        ..ground(beacon_at, 3, false, false)
    });
    let edge = |v: f32| (v.round() as i32).clamp(EDGE_MARGIN, n - 1 - EDGE_MARGIN);
    let from = (
        edge(camp.0 as f32 + u.0 * n as f32),
        edge(camp.1 as f32 + u.1 * n as f32),
    );
    let beacons = vec![LayoutBeacon {
        holding: holdings.len() - 1,
        from,
        road: vec![camp, post, main.step(7)],
        delay_secs: BEACON_DELAY_SECS,
        hour: None,
    }];
    Some(Layout {
        clock_secs: clock_secs(size),
        attacker_percent: ATTACKER_PERCENT,
        attacker_starts,
        defender_starts,
        holdings,
        works,
        beacons,
        ways: Vec::new(),
        dams: Vec::new(),
        ramps: Vec::new(),
    })
}

/// The ward round a defender's hall at `home` on the land `ground` tells
/// of, with the walls and gates of `standing` up: its walls and its
/// gate toward the outer gate, at `out`. `None` where none is needed (the
/// walls standing close round it already), or none can be laid.
fn ward(
    ground: &impl Fn(i32, i32) -> Ground,
    home: (i32, i32),
    standing: &[(i32, i32)],
    out: (i32, i32),
) -> Option<Laid> {
    // Tight first (inside a walled town's reach, as a computer player's
    // ring is planned); else further round, or round less of its base.
    let reach = ringwork::REACH;
    let tries = [
        (reach, BASE_ROOM),
        (reach + 6, BASE_ROOM),
        (reach, BASE_ROOM - 3),
    ];
    tries
        .into_iter()
        .find_map(|(reach, room)| ward_in(ground, home, standing, out, (reach, room)))
}

/// [`ward`], laid out `reach` tiles round its hall, keeping `room` round
/// it.
fn ward_in(
    ground: &impl Fn(i32, i32) -> Ground,
    home: (i32, i32),
    standing: &[(i32, i32)],
    out: (i32, i32),
    (reach, room): (i32, i32),
) -> Option<Laid> {
    let mut site = site_round(ground, home, reach);
    for &t in standing {
        if let Some(i) = site.index(t) {
            site.ground[i] = Ground::Walled;
        }
    }
    keep_square(&mut site, home, room);
    site.keep_joined(home);
    let first = ringwork::lay_lines(&site, None)?;
    if first.pieces.is_empty() {
        return None;
    }
    // Toward the outer gate, else any way out of it.
    let far = |dx: i32, dy: i32| (home.0 + dx * 4 * reach, home.1 + dy * 4 * reach);
    let towards = [out, far(1, 0), far(0, 1), far(-1, 0), far(0, -1)];
    let door = towards
        .into_iter()
        .find_map(|t| gate(&site, &first, t, &[]))?;
    site.set_door(door);
    let layout = ringwork::lay_lines(&site, Some(door.mid))?;
    runs_through(&layout, &site, door).then(|| Laid {
        tiles: wall_tiles(&layout),
        doors: vec![door],
        site,
        layout,
    })
}

/// Where a gate of the ring `first` laid on `site` goes on the way out
/// toward `toward`: the first place along it that fits, at least
/// [`GATE_APART`] from the gates of `others`.
fn gate(
    site: &Site,
    first: &ringwork::Layout,
    toward: (i32, i32),
    others: &[Door],
) -> Option<Door> {
    // The ways out start from the kept ground the ring keeps in (a
    // straightened line may take the edge off what it was asked to).
    let mut ways = site.clone();
    for i in 0..ways.keep.len() {
        ways.keep[i] &= first.town(site, site.tile(i));
    }
    let way = ringwork::way_out(&ways, first, toward)?;
    ringwork::door_places(way).find(|&d| {
        ringwork::door_fits(site, d) && others.iter().all(|o| apart(o.mid, d.mid) >= GATE_APART)
    })
}

/// The square of land `reach` tiles round `centre`, its ground as
/// `ground` tells.
fn site_round(ground: impl Fn(i32, i32) -> Ground, centre: (i32, i32), reach: i32) -> Site {
    let mut site = Site::new((centre.0 - reach, centre.1 - reach), 2 * reach + 1);
    for i in 0..site.ground.len() {
        let (x, y) = site.tile(i);
        site.ground[i] = ground(x, y);
    }
    site
}

/// Keep the square of tiles `room` round `t` inside the ring.
fn keep_square(site: &mut Site, t: (i32, i32), room: i32) {
    for dy in -room..=room {
        for dx in -room..=room {
            site.keep_tile((t.0 + dx, t.1 + dy));
        }
    }
}

/// Whether the ring `layout` laid on `site` runs through gate `d`: the
/// town behind it, not in front.
fn runs_through(layout: &ringwork::Layout, site: &Site, d: Door) -> bool {
    layout.town(site, d.step(-1)) && !layout.town(site, d.step(1))
}

/// The tile `tiles` from `from` along `dir`, rounded.
fn offset(from: (i32, i32), dir: (f32, f32), tiles: f32) -> (i32, i32) {
    (
        from.0 + (dir.0 * tiles).round() as i32,
        from.1 + (dir.1 * tiles).round() as i32,
    )
}

/// How the land lies for a wall ([`land`]) over a square round the keep,
/// worked out once; outside it, worked out when asked.
struct Grid<'a> {
    world: &'a World,
    n: i32,
    wall: Option<(PlayerId, BuildingId)>,
    origin: (i32, i32),
    side: i32,
    ground: Vec<Ground>,
}

impl<'a> Grid<'a> {
    fn of(
        world: &'a World,
        n: i32,
        wall: Option<(PlayerId, BuildingId)>,
        centre: (i32, i32),
        reach: i32,
    ) -> Grid<'a> {
        let origin = (centre.0 - reach, centre.1 - reach);
        let side = 2 * reach + 1;
        let ground = (0..side * side)
            .map(|i| land(world, n, wall, (origin.0 + i % side, origin.1 + i / side)))
            .collect();
        Grid {
            world,
            n,
            wall,
            origin,
            side,
            ground,
        }
    }

    fn ground(&self, t: (i32, i32)) -> Ground {
        let (x, y) = (t.0 - self.origin.0, t.1 - self.origin.1);
        if (0..self.side).contains(&x) && (0..self.side).contains(&y) {
            self.ground[(y * self.side + x) as usize]
        } else {
            land(self.world, self.n, self.wall, t)
        }
    }
}

/// The tiles of the walls of `layout`, in order.
fn wall_tiles(layout: &ringwork::Layout) -> Vec<(i32, i32)> {
    let mut tiles: Vec<(i32, i32)> = (layout.pieces.iter())
        .flat_map(|piece| {
            let (a, b) = piece.ends();
            gc_sim::walls::line_steps(a, b)
        })
        .collect();
    tiles.dedup();
    tiles
}

/// A tile `steps` from `t` toward `to` (a diagonal step counts as one).
fn toward(t: (i32, i32), to: (i32, i32), steps: i32) -> (i32, i32) {
    let (ox, oy) = (to.0 - t.0, to.1 - t.1);
    let sx = if 2 * ox.abs() >= oy.abs() {
        ox.signum()
    } else {
        0
    };
    let sy = if 2 * oy.abs() >= ox.abs() {
        oy.signum()
    } else {
        0
    };
    (t.0 + sx * steps, t.1 + sy * steps)
}

/// How tile `t` of `world` (`n` tiles a side) lies for a ring: shut
/// (the map's edge, ground no town crosses), open, or hard where player
/// and wall `wall` couldn't lay a wall (woods are cleared and veins and
/// power come once the works are laid, so those don't count).
fn land(world: &World, n: i32, wall: Option<(PlayerId, BuildingId)>, t: (i32, i32)) -> Ground {
    let off = t.0 < 1 || t.1 < 1 || t.0 >= n - 1 || t.1 >= n - 1;
    if off || world.town_ground_shut(t.0, t.1) {
        return Ground::Shut;
    }
    let Some((player, wall)) = wall else {
        return Ground::Open;
    };
    match world.wall_ground(player, wall, t) {
        Ok(()) | Err(Refusal::Overgrown | Refusal::NoVeins | Refusal::Unpowered) => Ground::Open,
        Err(_) => Ground::Hard,
    }
}

/// How far from where it would stand the keep may move to open ground,
/// tiles, and the room it wants round it there.
const KEEP_SHIFT: i32 = 24;
const KEEP_ROOM: i32 = 3;

/// How far another defender's hall may move to open ground, tiles.
const HOME_SHIFT: i32 = 6;

/// The nearest tile to `t` (on a map `n` tiles a side) with open ground
/// [`KEEP_ROOM`] round it, within `shift`: nearest first, then by row and
/// column, so every machine picks the same.
fn open_near(world: &World, t: (i32, i32), n: i32, shift: i32) -> Option<(i32, i32)> {
    let open = |c: (i32, i32)| {
        (-KEEP_ROOM..=KEEP_ROOM).all(|dy| {
            (-KEEP_ROOM..=KEEP_ROOM)
                .all(|dx| land(world, n, None, (c.0 + dx, c.1 + dy)) != Ground::Shut)
        })
    };
    (0..=shift).find_map(|r| {
        (-r..=r)
            .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| dx.abs().max(dy.abs()) == r)
            .map(|(dx, dy)| (t.0 + dx, t.1 + dy))
            .find(|&c| open(c))
    })
}

/// The turns tried for a ring's main gate, as cosines and sines: none,
/// then 30, 60 and 90 degrees either way.
const MAIN_GATE_TURNS: [(f32, f32); 7] = [
    (1.0, 0.0),
    (0.866_025_4, 0.5),
    (0.866_025_4, -0.5),
    (0.5, 0.866_025_4),
    (0.5, -0.866_025_4),
    (0.0, 1.0),
    (0.0, -1.0),
];

/// `v` turned by the angle whose cosine is `c` and sine `s`.
fn turned(v: (f32, f32), c: f32, s: f32) -> (f32, f32) {
    (v.0 * c - v.1 * s, v.0 * s + v.1 * c)
}

/// How far apart tiles `a` and `b` are, counting a diagonal step as one.
fn apart(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

/// Whether a wall at `tile` of a ring round `keep` stands on a crest: the
/// ground three tiles further out lies a fighting step lower (its
/// defenders fight downhill, its archers shoot further), or falls away to
/// ground no town crosses (a cliff, deep water).
fn crest(world: &World, keep: (i32, i32), tile: (i32, i32)) -> bool {
    let (ox, oy) = ((tile.0 - keep.0) as f32, (tile.1 - keep.1) as f32);
    let l = (ox * ox + oy * oy).sqrt();
    if l < 1.0 {
        return false;
    }
    let out = |d: f32| {
        (
            tile.0 + (ox / l * d).round() as i32,
            tile.1 + (oy / l * d).round() as i32,
        )
    };
    let height = |t: (i32, i32)| world.terrain().height(crate::conquest::tile_centre(t));
    let beyond = out(3.0);
    height(tile) - height(beyond) >= HIGH_GROUND
        || (1..=2).any(|d| {
            let t = out(d as f32);
            world.town_ground_shut(t.0, t.1)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Real;
    use gc_data::Faction;
    use gc_sim::{PlayerId, TICKS_PER_SECOND};

    /// The fortress as a picture, for a look by eye:
    /// `FORTRESS=map,size,attackers,defenders cargo test --release -p
    /// gc_game draw_a_fortress -- --ignored --nocapture` (size 0 Outpost,
    /// 1 Castle, 2 Citadel).
    #[test]
    #[ignore = "a picture to look at by hand"]
    fn draw_a_fortress() {
        let spec: Vec<usize> = std::env::var("FORTRESS")
            .unwrap_or_else(|_| "6,1,1,1".into())
            .split(',')
            .map(|v| v.parse().unwrap())
            .collect();
        let size = SiegeFortress::ALL[spec[1]];
        let all = [
            Faction::EmberClans,
            Faction::CarrionConcord,
            Faction::Brood,
            Faction::Choir,
            Faction::EmberClans,
            Faction::Brood,
        ];
        let factions = &all[..spec[2] + spec[3]];
        let real = Real::load();
        let (_, _, mut world, roles) =
            crate::siege_plan::headless_fortress(&real, spec[0], factions, spec[2], 7, size);
        for _ in 0..3 * TICKS_PER_SECOND {
            world.tick(&[]);
        }
        println!("{}", picture(&world, &roles));
    }

    /// The land round the defenders' halls: `#` wall, `G` gate, `T` tower,
    /// `H` hall, `b` another building, `~` ground no town crosses, digits
    /// the holdings' acts.
    fn picture(world: &World, roles: &Roles) -> String {
        let s = world.structures().unwrap();
        let halls: Vec<(i32, i32)> = (s.iter())
            .filter(|v| roles.defenders.contains(&v.owner))
            .filter(|v| {
                s.buildings()[usize::from(v.building)].role == gc_sim::structures::Role::Main
            })
            .map(|v| v.tile)
            .collect();
        let (cx, cy) = halls.first().copied().unwrap_or((64, 64));
        let r = 75;
        let (x0, y0) = (cx - r, cy - r);
        let side = (2 * r + 1) as usize;
        let mut grid = vec![vec![' '; side]; side];
        for (y, row) in grid.iter_mut().enumerate() {
            for (x, c) in row.iter_mut().enumerate() {
                if world.town_ground_shut(x0 + x as i32, y0 + y as i32) {
                    *c = '~';
                } else {
                    *c = '.';
                }
            }
        }
        for v in s.iter() {
            let b = &s.buildings()[usize::from(v.building)];
            use gc_sim::structures::{GATE, Role};
            let seat = roles
                .defenders
                .iter()
                .position(|&d| d == v.owner)
                .unwrap_or(0);
            let c = if b.flags & GATE != 0 {
                'G'
            } else if b.role == Role::Wall {
                ['#', '%', '&', '@', '$'][seat % 5]
            } else if b.role == Role::Defence {
                'T'
            } else if b.role == Role::Main {
                'H'
            } else {
                'b'
            };
            let (w, d) = (v.width, v.depth);
            for dy in 0..i32::from(d) {
                for dx in 0..i32::from(w) {
                    let (x, y) = (v.tile.0 + dx - x0, v.tile.1 + dy - y0);
                    if (0..side as i32).contains(&x) && (0..side as i32).contains(&y) {
                        grid[y as usize][x as usize] = c;
                    }
                }
            }
        }
        for h in world.holdings() {
            let (x, y) = (h.at.x.floor_int() - x0, h.at.y.floor_int() - y0);
            if (0..side as i32).contains(&x) && (0..side as i32).contains(&y) {
                grid[y as usize][x as usize] = char::from(b'0' + h.act);
            }
        }
        // Cropped to the works, with a little land round them.
        let works = |c: char| !matches!(c, '.' | '~');
        let rows: Vec<usize> = (0..side)
            .filter(|&y| grid[y].iter().any(|&c| works(c)))
            .collect();
        let cols: Vec<usize> = (0..side)
            .filter(|&x| grid.iter().any(|row| works(row[x])))
            .collect();
        let (ya, yb) = (
            rows.first().copied().unwrap_or(0),
            rows.last().copied().unwrap_or(0),
        );
        let (xa, xb) = (
            cols.first().copied().unwrap_or(0),
            cols.last().copied().unwrap_or(0),
        );
        let mut out: String = grid[ya.saturating_sub(2)..(yb + 3).min(side)]
            .iter()
            .map(|row| {
                row[xa.saturating_sub(2)..(xb + 3).min(side)]
                    .iter()
                    .collect::<String>()
                    + "\n"
            })
            .collect();
        let towns = s.towns();
        for &p in &roles.defenders {
            out += &format!("defender {p}: walled {}\n", towns.walled(p as PlayerId));
        }
        out
    }
}
