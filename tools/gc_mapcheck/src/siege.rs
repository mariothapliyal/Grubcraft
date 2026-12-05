//! The checks for a Siege story map (docs/48, stage 2): its starts,
//! holdings, works, routes, ramp sites and beats make sense, every
//! holding can be reached, the attackers' camp stands out of reach of the
//! defenders' towers and walls, and every act can be fought more than one
//! way, with a way for a big army and room to deploy before the main line.

use crate::check::{Report, euclid};
use crate::map::{Ground, Map};
use gc_map::def::*;
use gc_map::grown::preset::BIG_FORMATION_TILES;
use gc_sim::terrain::DOWNHILL_RANGE_PERCENT;

/// Most holdings a map may have (they have their own pool in the sim).
const MAX_HOLDINGS: usize = 16;
/// The longest a defending tower reaches on the flat, tiles.
const TOWER_REACH: i32 = 40;
/// The camp stands at least this far from every tower, gatehouse and wall
/// of the defenders: the longest tower reach shooting downhill, with room
/// to spare (the longest-reaching foot on a manned wall, 32 tiles at 120%
/// and downhill, reaches 44).
const CAMP_CLEAR: i32 = TOWER_REACH * DOWNHILL_RANGE_PERCENT / 100 + 4;
/// The open ground an army needs before a main line: a disc this wide.
pub(crate) const DEPLOY_ACROSS: i32 = 40;
/// Share of the deploying disc that must be walkable, percent.
const DEPLOY_OPEN_PERCENT: usize = 75;
/// A holding's yard: walkable ground within this many tiles of it.
const YARD_RADIUS: i32 = 4;
/// Widths are measured out to this many tiles each side of a route.
const MEASURE: i32 = 30;
/// A route's waypoints are reached within this many tiles (they may
/// stand on a gate or a wall the terrain search can't see).
const NEAR_POINT: i32 = 3;

/// Check the siege `s` of `def` on `map` (built from it).
pub fn siege(def: &MapDef, s: &SiegeDef, map: &Map, walk: &[bool], r: &mut Report) {
    let before = r.errors.len();
    if def.symmetry != Symmetry::None {
        r.err("a siege map has no symmetry: its two sides are different land");
    }
    if s.clock_secs == 0 {
        r.err("the siege has no clock");
    }
    if s.start_hour.is_some_and(|h| h > 23) {
        r.err("the start hour is 0 to 23");
    }
    if s.rain_percent.is_some_and(|p| p > 100) {
        r.err("rain is a percent, 0 to 100");
    }
    if !matches!(def.size, SizeClass::Field(_)) {
        r.err("a siege map is Field size");
    }
    starts(s, map, walk, r);
    holdings(s, map, walk, r);
    works(s, map, r);
    overlaps(s, r);
    if r.errors.len() > before {
        return;
    }
    let land = Land::new(map, walk);
    for h in &s.holdings {
        if !s.attacker_starts.iter().all(|&c| land.joined(c, h.at)) {
            r.err(format!(
                "holding '{}' at {:?} can't be reached from every attackers' camp",
                h.label, h.at
            ));
        }
    }
    // The defenders can fall back to their last stand.
    if let Some(last) = s.holdings.iter().find(|h| h.last) {
        for &d in &s.defender_starts {
            if !land.joined(d, last.at) {
                r.err(format!(
                    "the defenders' start at {d:?} can't reach the last objective '{}'",
                    last.label
                ));
            }
        }
    }
    camp(s, r);
    routes(s, &land, r);
    ramps(s, map, walk, r);
    beats(s, &land, r);
    let acts: Vec<usize> = (1..=3)
        .map(|a| s.holdings.iter().filter(|h| h.act == a).count())
        .collect();
    r.notes.push(format!(
        "siege: {} v {} starts, holdings by act {acts:?}, {} works, {} routes, {} beats, {} min on the clock",
        s.attacker_starts.len(),
        s.defender_starts.len(),
        s.works.len(),
        s.routes.len(),
        s.beats.len(),
        s.clock_secs / 60
    ));
}

fn starts(s: &SiegeDef, map: &Map, walk: &[bool], r: &mut Report) {
    if s.attacker_starts.is_empty() || s.defender_starts.is_empty() {
        r.err("each side needs at least one start");
    }
    let sides = [
        ("attackers'", &s.attacker_starts),
        ("defenders'", &s.defender_starts),
    ];
    for (side, list) in sides {
        for &p in list {
            if !open(map, walk, p) {
                r.err(format!("the {side} start at {p:?} isn't open ground"));
            }
            if let Some(w) = s
                .works
                .iter()
                .find(|w| work_tiles(w).iter().any(|&t| euclid(t, p) <= 2))
            {
                r.err(format!(
                    "the {side} start at {p:?} is on the {:?} at {:?}",
                    w.kind, w.at
                ));
            }
        }
    }
}

fn holdings(s: &SiegeDef, map: &Map, walk: &[bool], r: &mut Report) {
    if s.holdings.len() > MAX_HOLDINGS {
        r.err(format!(
            "{} holdings; a map has at most {MAX_HOLDINGS}",
            s.holdings.len()
        ));
    }
    for act in 1..=3 {
        if !s
            .holdings
            .iter()
            .any(|h| h.act == act && h.min_players <= 2)
        {
            r.err(format!("act {act} has no holding in a 1v1"));
        }
    }
    let last: Vec<_> = s.holdings.iter().filter(|h| h.last).collect();
    match last.as_slice() {
        [h] if h.act == 3 && h.min_players <= 2 => {}
        [h] => r.err(format!(
            "the last objective '{}' must be in act 3 and in every match",
            h.label
        )),
        _ => r.err(format!("{} last objectives; a siege has one", last.len())),
    }
    for (i, h) in s.holdings.iter().enumerate() {
        if !(1..=3).contains(&h.act) {
            r.err(format!(
                "holding '{}' is in act {}, not 1 to 3",
                h.label, h.act
            ));
        }
        if h.label.is_empty() {
            r.err(format!("the holding at {:?} has no name", h.at));
        }
        if s.holdings[..i].iter().any(|o| o.label == h.label) {
            r.err(format!("two holdings are called '{}'", h.label));
        }
        if !map.in_bounds(h.at) {
            r.err(format!(
                "holding '{}' at {:?} is outside the map",
                h.label, h.at
            ));
            continue;
        }
        // A yard to stand in: regiments up on a walkway don't count.
        let (open, all) = disc_open(map, walk, h.at, YARD_RADIUS);
        if open < all {
            r.err(format!(
                "holding '{}' at {:?} has no yard: {} tiles within {YARD_RADIUS} can't be stood on",
                h.label,
                h.at,
                all - open
            ));
        }
        for w in &s.works {
            if work_tiles(w)
                .iter()
                .any(|&t| euclid(t, h.at) <= YARD_RADIUS)
            {
                r.err(format!(
                    "holding '{}' at {:?} has the {:?} at {:?} in its yard",
                    h.label, h.at, w.kind, w.at
                ));
            }
        }
    }
}

/// The tiles a work stands on: a line's tiles, or a building's footprint
/// round its centre, as big as the biggest faction's (a Hall or barracks
/// 5 across, a tower 2, a gate 3 along its wall).
pub(crate) fn work_tiles(w: &WorkDef) -> Vec<Pos> {
    let (across, deep) = match (w.kind, w.to) {
        (WorkKind::Wall(_) | WorkKind::Dam, Some(to)) => return line_tiles(w.at, to),
        (WorkKind::Wall(_) | WorkKind::Dam, None) => (1, 1),
        (WorkKind::Hall | WorkKind::Barracks, _) => (5, 5),
        (WorkKind::Tower, _) => return (0..4).map(|k| (w.at.0 + k % 2, w.at.1 + k / 2)).collect(),
        (WorkKind::Gate | WorkKind::Gatehouse, _) if w.turn % 2 == 1 => (3, 1),
        (WorkKind::Gate | WorkKind::Gatehouse, _) => (1, 3),
    };
    let (x0, y0) = (w.at.0 - (across - 1) / 2, w.at.1 - (deep - 1) / 2);
    (0..across * deep)
        .map(|k| (x0 + k % across, y0 + k / across))
        .collect()
}

/// The tiles from `a` to `b`, as the game draws a wall between them.
pub(crate) fn line_tiles(a: Pos, b: Pos) -> Vec<Pos> {
    gc_sim::walls::line_steps(a, b).collect()
}

/// Whether tile `q` is inside the map and can be stood on.
fn open(map: &Map, walk: &[bool], q: Pos) -> bool {
    map.in_bounds(q) && walk[map.idx(q)]
}

/// The tiles within `rad` of `at` that can be stood on, and all of them.
fn disc_open(map: &Map, walk: &[bool], at: Pos, rad: i32) -> (usize, usize) {
    let (mut open_tiles, mut all) = (0, 0);
    for dy in -rad..=rad {
        for dx in -rad..=rad {
            if dx * dx + dy * dy <= rad * rad {
                all += 1;
                open_tiles += usize::from(open(map, walk, (at.0 + dx, at.1 + dy)));
            }
        }
    }
    (open_tiles, all)
}

fn works(s: &SiegeDef, map: &Map, r: &mut Report) {
    if !s
        .works
        .iter()
        .any(|w| w.kind == WorkKind::Hall && w.min_players <= 2)
    {
        r.err("the defenders have no keep (a Hall work) in a 1v1");
    }
    for w in &s.works {
        let what = format!("the {:?} at {:?}", w.kind, w.at);
        if let WorkKind::Wall(level) = w.kind
            && !(1..=3).contains(&level)
        {
            r.err(format!("{what} is at level {level}, not 1 to 3"));
        }
        match (w.kind, w.to) {
            (WorkKind::Wall(_) | WorkKind::Dam, None) => {
                r.err(format!("{what} is a line and needs a `to`"));
            }
            (WorkKind::Wall(_) | WorkKind::Dam, Some(_)) => {}
            (_, Some(_)) => r.err(format!("{what} stands on one tile: no `to`")),
            _ => {}
        }
        if w.turn > 3 {
            r.err(format!("{what} turns {} quarters, not 0 to 3", w.turn));
        }
        if w.hp_percent.is_some_and(|p| !(1..=100).contains(&p)) {
            r.err(format!("{what} has hit points of 1 to 100 percent"));
        }
        // Walls never stand on water (a culvert is dry tiles with the
        // stream piped under); a dam crosses its river.
        for t in work_tiles(w) {
            if !map.in_bounds(t) {
                r.err(format!("{what} reaches outside the map at {t:?}"));
                break;
            }
            let g = map.ground_at(t);
            let wet = map.heights[map.idx(t)] < map.level_of(map.idx(t));
            if w.kind != WorkKind::Dam && (g == Ground::Blocked || wet) {
                r.err(format!("{what} stands on {g:?} ground at {t:?}"));
                break;
            }
        }
        if matches!(w.kind, WorkKind::Gate | WorkKind::Gatehouse) {
            gate_along_its_wall(s, w, &what, r);
        }
        if w.kind == WorkKind::Dam
            && !work_tiles(w)
                .iter()
                .any(|&t| map.in_bounds(t) && map.heights[map.idx(t)] < map.level_of(map.idx(t)))
        {
            r.err(format!("{what} crosses no water"));
        }
    }
}

/// No two works stand on one tile (a wall's segments may share their
/// ends, as a ring's corners do).
fn overlaps(s: &SiegeDef, r: &mut Report) {
    let tiles: Vec<Vec<Pos>> = s.works.iter().map(work_tiles).collect();
    for (i, a) in s.works.iter().enumerate() {
        for (j, b) in s.works.iter().enumerate().skip(i + 1) {
            let walls = matches!(a.kind, WorkKind::Wall(_)) && matches!(b.kind, WorkKind::Wall(_));
            let shared = tiles[i].iter().find(|t| tiles[j].contains(t));
            if let Some(t) = shared
                && !(walls && [a.at, a.to.unwrap_or(a.at)].contains(t))
            {
                r.err(format!(
                    "the {:?} at {:?} and the {:?} at {:?} both stand on {t:?}",
                    a.kind, a.at, b.kind, b.at
                ));
            }
        }
    }
}

/// A gate lies along the wall it stands in, so regiments pass through it
/// across the wall.
fn gate_along_its_wall(s: &SiegeDef, gate: &WorkDef, what: &str, r: &mut Report) {
    // The way the wall runs past the gate: the spread of its tiles nearby.
    let near: Vec<Pos> = (s.works.iter())
        .filter(|w| matches!(w.kind, WorkKind::Wall(_)))
        .flat_map(work_tiles)
        .filter(|&t| euclid(t, gate.at) <= 3)
        .collect();
    let spread = |f: fn(&Pos) -> i32| {
        let v = near.iter().map(f);
        v.clone().max().unwrap_or(0) - v.min().unwrap_or(0)
    };
    if near.is_empty() {
        return;
    }
    let east_west = spread(|p| p.0) >= spread(|p| p.1);
    if east_west != (gate.turn % 2 == 1) {
        r.err(format!(
            "{what} lies across its wall: turn it {} to lay it along a wall running {}",
            if east_west { "1 or 3" } else { "0 or 2" },
            if east_west {
                "east to west"
            } else {
                "north to south"
            }
        ));
    }
}

fn camp(s: &SiegeDef, r: &mut Report) {
    let shooting = |w: &&WorkDef| {
        matches!(
            w.kind,
            WorkKind::Tower | WorkKind::Gatehouse | WorkKind::Wall(_)
        )
    };
    for &c in &s.attacker_starts {
        for w in s.works.iter().filter(shooting) {
            if let Some(t) = work_tiles(w)
                .into_iter()
                .find(|&t| euclid(t, c) < CAMP_CLEAR)
            {
                r.err(format!(
                    "the attackers' camp at {c:?} is within {CAMP_CLEAR} tiles of the {:?} at {t:?}",
                    w.kind
                ));
                break;
            }
        }
    }
}

/// The walkable run across a route at tile `p`, square to the way
/// `(dx, dy)` it runs, counted out to [`MEASURE`] each side.
fn width_at(map: &Map, walk: &[bool], p: Pos, dx: i32, dy: i32) -> i32 {
    let len = f64::from(dx * dx + dy * dy).sqrt().max(1.0);
    let (nx, ny) = (-f64::from(dy) / len, f64::from(dx) / len);
    let clear = |k: i32| {
        let q = (
            p.0 + (nx * f64::from(k)).round() as i32,
            p.1 + (ny * f64::from(k)).round() as i32,
        );
        open(map, walk, q)
    };
    if !clear(0) {
        return 0;
    }
    let side = |sign: i32| (1..=MEASURE).take_while(|&k| clear(sign * k)).count() as i32;
    1 + side(1) + side(-1)
}

fn routes(s: &SiegeDef, land: &Land, r: &mut Report) {
    let (map, walk) = (land.map, land.walk);
    for route in &s.routes {
        let name = format!("route '{}'", route.label);
        if !(1..=3).contains(&route.act) {
            r.err(format!("{name} is in act {}, not 1 to 3", route.act));
        }
        if route.points.len() < 2 {
            r.err(format!("{name} needs at least two points"));
            continue;
        }
        if let Some(p) = route.points.iter().find(|&&p| !map.in_bounds(p)) {
            r.err(format!("{name}'s point {p:?} is outside the map"));
            continue;
        }
        // Each leg can be walked (to within a few tiles of its waypoints,
        // which may stand on a gate or a wall).
        if let Err(e) = land.walk_chain(&route.points) {
            r.err(format!("{name} {e}"));
        }
        // Its narrowest along its legs, a few tiles clear of each
        // waypoint that stands at a work (gates and breaches are the
        // works', not the land's) and of its start, and at least at each
        // leg's middle.
        let at_work = |p: Pos| {
            s.works
                .iter()
                .any(|w| work_tiles(w).iter().any(|&t| euclid(t, p) <= NEAR_POINT))
        };
        let mut narrowest = (i32::MAX, route.points[0]);
        for (k, leg) in route.points.windows(2).enumerate() {
            let (a, b) = (leg[0], leg[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let steps = dx.abs().max(dy.abs()).max(1);
            let first = if k == 0 || at_work(a) { NEAR_POINT } else { 0 };
            let last = if at_work(b) {
                steps - NEAR_POINT
            } else {
                steps
            };
            let samples = if first <= last {
                first..=last
            } else {
                steps / 2..=steps / 2
            };
            for i in samples {
                let p = (a.0 + dx * i / steps, a.1 + dy * i / steps);
                let w = width_at(map, walk, p, dx, dy);
                if w < narrowest.0 {
                    narrowest = (w, p);
                }
            }
        }
        if narrowest.0 < route.width {
            r.err(format!(
                "{name} is {} tiles wide at {:?}, under the {} written",
                narrowest.0, narrowest.1, route.width
            ));
        }
        if let Some(d) = route.deploy {
            let (open, all) = disc_open(map, walk, d, DEPLOY_ACROSS / 2);
            let open = open * 100 / all;
            if open < DEPLOY_OPEN_PERCENT {
                r.err(format!(
                    "{name}'s deploying ground at {d:?} is {open}% open, under {DEPLOY_OPEN_PERCENT}% of {DEPLOY_ACROSS} tiles across"
                ));
            }
            // Out of reach of the main line's towers (those near where the
            // route ends; outposts out in the field are taken first).
            let reach = TOWER_REACH * DOWNHILL_RANGE_PERCENT / 100;
            let end = route.points[route.points.len() - 1];
            if let Some(t) = s.works.iter().find(|w| {
                matches!(w.kind, WorkKind::Tower | WorkKind::Gatehouse)
                    && euclid(w.at, end) <= DEPLOY_ACROSS / 2
                    && work_tiles(w).iter().any(|&t| euclid(t, d) < reach)
            }) {
                r.err(format!(
                    "{name}'s deploying ground at {d:?} is in reach of the {:?} at {:?} ({reach} tiles)",
                    t.kind, t.at
                ));
            }
        }
    }
    for act in 1..=3u8 {
        let ways: Vec<_> = s.routes.iter().filter(|r| r.act == act).collect();
        let besides_gate = ways.iter().filter(|w| !w.gate).count();
        if besides_gate < 2 {
            r.err(format!(
                "act {act} has {besides_gate} ways at its works besides the gate, not 2"
            ));
        }
        if !ways
            .iter()
            .any(|w| w.width >= BIG_FORMATION_TILES && !w.hidden)
        {
            r.err(format!(
                "act {act} has no way {BIG_FORMATION_TILES} tiles wide for a big army"
            ));
        }
    }
    if !s.routes.iter().any(|w| w.act == 2 && w.deploy.is_some()) {
        r.err(format!(
            "no act 2 route says where an army deploys before the main line ({DEPLOY_ACROSS} tiles across)"
        ));
    }
}

/// Which stretch of walkable land each tile is in, so whether two places
/// join is one comparison (the terrain search never cuts a corner, so
/// stepping four ways joins the same tiles as its eight).
struct Land<'a> {
    map: &'a Map,
    walk: &'a [bool],
    stretch: Vec<u32>,
}

impl<'a> Land<'a> {
    const NONE: u32 = u32::MAX;

    fn new(map: &'a Map, walk: &'a [bool]) -> Land<'a> {
        let mut stretch = vec![Self::NONE; walk.len()];
        let mut queue = Vec::new();
        let mut next = 0;
        for start in 0..walk.len() {
            if !walk[start] || stretch[start] != Self::NONE {
                continue;
            }
            stretch[start] = next;
            queue.push(start);
            while let Some(i) = queue.pop() {
                let (x, y) = (i as i32 % map.n, i as i32 / map.n);
                for q in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                    if open(map, walk, q) && stretch[map.idx(q)] == Self::NONE {
                        stretch[map.idx(q)] = next;
                        queue.push(map.idx(q));
                    }
                }
            }
            next += 1;
        }
        Land { map, walk, stretch }
    }

    /// The stretch of the open ground nearest `p` (within [`NEAR_POINT`]).
    fn stretch_near(&self, p: Pos) -> Option<u32> {
        nearest_open(self.map, self.walk, p).map(|q| self.stretch[self.map.idx(q)])
    }

    /// Whether regiments can walk between the open ground nearest `a` and
    /// nearest `b`.
    fn joined(&self, a: Pos, b: Pos) -> bool {
        matches!((self.stretch_near(a), self.stretch_near(b)), (Some(x), Some(y)) if x == y)
    }

    /// Whether each leg of a chain of points can be walked, each point
    /// taken as the nearest open ground within [`NEAR_POINT`].
    fn walk_chain(&self, points: &[Pos]) -> Result<(), String> {
        let mut at = None;
        for (k, &p) in points.iter().enumerate() {
            let here = self
                .stretch_near(p)
                .ok_or_else(|| format!("point {p:?} isn't near open ground"))?;
            if at.is_some_and(|a| a != here) {
                return Err(format!("can't be walked from {:?} to {p:?}", points[k - 1]));
            }
            at = Some(here);
        }
        Ok(())
    }
}

/// The nearest walkable tile within [`NEAR_POINT`] of `p`.
fn nearest_open(map: &Map, walk: &[bool], p: Pos) -> Option<Pos> {
    let mut best: Option<(i32, Pos)> = None;
    for dy in -NEAR_POINT..=NEAR_POINT {
        for dx in -NEAR_POINT..=NEAR_POINT {
            let q = (p.0 + dx, p.1 + dy);
            if open(map, walk, q) {
                let d = dx * dx + dy * dy;
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, q));
                }
            }
        }
    }
    best.map(|(_, q)| q)
}

fn ramps(s: &SiegeDef, map: &Map, walk: &[bool], r: &mut Report) {
    if s.ramp_sites.len() > gc_sim::ramps::MAX_RAMPS {
        r.err(format!(
            "{} ramp sites, more than the {} a Siege lays",
            s.ramp_sites.len(),
            gc_sim::ramps::MAX_RAMPS
        ));
    }
    let works: Vec<Pos> = s.works.iter().flat_map(work_tiles).collect();
    let mut taken: Vec<Pos> = Vec::new();
    for ramp in &s.ramp_sites {
        let name = format!("ramp site '{}'", ramp.label);
        if !map.in_bounds(ramp.foot) || !map.in_bounds(ramp.top) {
            r.err(format!("{name} reaches outside the map"));
            continue;
        }
        let (foot, top) = (
            map.heights[map.idx(ramp.foot)],
            map.heights[map.idx(ramp.top)],
        );
        if top <= foot {
            r.err(format!(
                "{name} doesn't climb: its top is no higher than its foot"
            ));
        }
        // The game builds the ramp on the band the map wrote, and shuts it
        // until then: a regiment must be able to stand anywhere up its
        // middle three tiles across, foot to top (the outer tiles touch the
        // cliffs at its sides).
        let site = gc_sim::ramps::RampSetup {
            foot: (ramp.foot.0 as i16, ramp.foot.1 as i16),
            top: (ramp.top.0 as i16, ramp.top.1 as i16),
        };
        if let Some(q) = site.band(3).into_iter().find(|&q| !open(map, walk, q)) {
            r.err(format!("{name} has ground no regiment climbs at {q:?}"));
        }
        // Every tile of it on the map, the ramps' alone: no other site's,
        // and no work on it.
        for q in site.tiles() {
            if !map.in_bounds(q) {
                r.err(format!("{name} reaches outside the map at {q:?}"));
            } else if works.contains(&q) {
                r.err(format!("{name} has a work on it at {q:?}"));
            } else if taken.contains(&q) {
                r.err(format!("{name} overlaps another ramp site at {q:?}"));
            }
            taken.push(q);
        }
        // It comes out on top onto open ground, not against a wall: the
        // three tiles past its top in the middle.
        let d = (
            (ramp.top.0 - ramp.foot.0).signum(),
            (ramp.top.1 - ramp.foot.1).signum(),
        );
        let past = (ramp.top.0 + d.0, ramp.top.1 + d.1);
        for k in -1..=1 {
            let q = (past.0 - k * d.1, past.1 + k * d.0);
            if !open(map, walk, q) || works.contains(&q) {
                r.err(format!(
                    "{name} comes out on top against a work or a cliff at {q:?}"
                ));
            }
        }
    }
}

fn beats(s: &SiegeDef, land: &Land, r: &mut Report) {
    for beat in &s.beats {
        match beat {
            BeatDef::Beacon {
                holding,
                from,
                road,
                at_hour,
                ..
            } => {
                if at_hour.is_some_and(|h| h > 23) {
                    r.err("the beacon's hour is 0 to 23");
                }
                let Some(h) = s.holdings.iter().find(|h| &h.label == holding) else {
                    r.err(format!("the beacon's holding '{holding}' isn't on the map"));
                    continue;
                };
                // The relief army comes in at `from`, marches down its road
                // and must then reach the fight round the holding.
                let chain: Vec<Pos> = std::iter::once(*from)
                    .chain(road.iter().copied())
                    .chain([h.at])
                    .collect();
                if let Some(p) = chain.iter().find(|&&p| !land.map.in_bounds(p)) {
                    r.err(format!("the beacon's road point {p:?} is outside the map"));
                } else if let Err(e) = land.walk_chain(&chain) {
                    r.err(format!("the beacon's relief road {e}"));
                }
            }
            BeatDef::HiddenWay { route, hut } => {
                if !s.routes.iter().any(|w| &w.label == route && w.hidden) {
                    r.err(format!("the hidden way '{route}' isn't a hidden route"));
                }
                if land.stretch_near(*hut).is_none() {
                    r.err(format!(
                        "the hidden way's hut at {hut:?} isn't near open ground"
                    ));
                }
            }
            BeatDef::DamHolding { dam } => {
                if !s
                    .works
                    .iter()
                    .any(|w| w.kind == WorkKind::Dam && &w.label == dam)
                {
                    r.err(format!("the dam '{dam}' isn't one of the works"));
                }
            }
        }
    }
}
