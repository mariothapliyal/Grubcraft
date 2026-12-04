//! The checks for a Siege story map (docs/48, stage 2): its starts,
//! holdings, works, routes, ramp sites and beats make sense, every
//! holding can be reached, the attackers' camp stands out of reach of the
//! defenders' towers and walls, and every act can be fought more than one
//! way, with a way for a big army and room to deploy before the main line.

use crate::check::{Report, Search};
use crate::map::{Ground, Map};
use gc_map::def::*;

/// Most holdings a map may have (they have their own pool in the sim).
pub const MAX_HOLDINGS: usize = 16;
/// The camp stands at least this far from every tower, gatehouse and wall
/// of the defenders: the longest tower reach (40 tiles) shooting downhill
/// (115%), and the longest-reaching foot on a manned wall (32 tiles, 120%
/// and downhill: 44), with room to spare.
pub const CAMP_CLEAR: i32 = 50;
/// A way a regiment marches in line: the `wide_ways` big-formation width.
pub const BIG_ARMY_WIDTH: i32 = 9;
/// The open ground an army needs before a main line: a disc this wide.
pub const DEPLOY_ACROSS: i32 = 40;
/// Share of the deploying disc that must be walkable, percent.
const DEPLOY_OPEN_PERCENT: usize = 75;
/// A holding's yard: walkable ground within this many tiles of it.
const YARD_RADIUS: i32 = 4;
/// Widths are measured out to this many tiles each side of a route.
const MEASURE: i32 = 30;
/// A route's waypoints are reached within this many tiles (they may
/// stand on a gate or a wall the terrain search can't see).
const NEAR_POINT: i32 = 3;

/// Check `def`'s siege on `map` (built from it). Returns quietly for a map
/// with none.
pub fn siege(def: &MapDef, map: &Map, walk: &[bool], r: &mut Report) {
    let Some(s) = &def.siege else { return };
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
    starts(s, map, walk, r);
    holdings(s, map, walk, r);
    works(s, map, r);
    if r.errors.len() > before {
        return;
    }
    let from: Vec<Search> = (s.attacker_starts.iter())
        .map(|&p| Search::run(map, walk, p, None))
        .collect();
    for h in &s.holdings {
        if from.iter().any(|f| f.to_object(h.at).is_none()) {
            r.err(format!(
                "holding '{}' at {:?} can't be reached from every attackers' camp",
                h.label, h.at
            ));
        }
    }
    camp(s, r);
    routes(s, map, walk, r);
    ramps(s, map, r);
    beats(s, map, walk, r);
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
            if !map.in_bounds(p) || !walk[map.idx(p)] {
                r.err(format!("the {side} start at {p:?} isn't open ground"));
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
        let r2 = YARD_RADIUS * YARD_RADIUS;
        let mut closed = 0;
        for dy in -YARD_RADIUS..=YARD_RADIUS {
            for dx in -YARD_RADIUS..=YARD_RADIUS {
                let q = (h.at.0 + dx, h.at.1 + dy);
                if dx * dx + dy * dy <= r2 && (!map.in_bounds(q) || !walk[map.idx(q)]) {
                    closed += 1;
                }
            }
        }
        if closed > 0 {
            r.err(format!(
                "holding '{}' at {:?} has no yard: {closed} tiles within {YARD_RADIUS} can't be stood on",
                h.label, h.at
            ));
        }
        for w in &s.works {
            if work_tiles(w).iter().any(|&t| dist(t, h.at) <= YARD_RADIUS) {
                r.err(format!(
                    "holding '{}' at {:?} has the {:?} at {:?} in its yard",
                    h.label, h.at, w.kind, w.at
                ));
            }
        }
    }
}

/// The tiles a work stands on, roughly: a line's tiles, or its own.
pub fn work_tiles(w: &WorkDef) -> Vec<Pos> {
    match w.to {
        Some(to) => line_tiles(w.at, to),
        None => vec![w.at],
    }
}

/// The tiles from `a` to `b`, one a step along the longer axis.
pub fn line_tiles(a: Pos, b: Pos) -> Vec<Pos> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let steps = dx.abs().max(dy.abs()).max(1);
    let round = |v: i32| (2 * v + steps).div_euclid(2 * steps);
    (0..=steps)
        .map(|k| (a.0 + round(dx * k), a.1 + round(dy * k)))
        .collect()
}

fn dist(a: Pos, b: Pos) -> i32 {
    let (dx, dy) = (i64::from(a.0 - b.0), i64::from(a.1 - b.1));
    ((dx * dx + dy * dy) as u64).isqrt() as i32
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
        match (w.kind, w.to) {
            (WorkKind::Wall(level), Some(_)) if !(1..=3).contains(&level) => {
                r.err(format!("{what} is at level {level}, not 1 to 3"));
            }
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
            if let Some(t) = work_tiles(w).into_iter().find(|&t| dist(t, c) < CAMP_CLEAR) {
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
    let open = |k: i32| {
        let q = (
            p.0 + (nx * f64::from(k)).round() as i32,
            p.1 + (ny * f64::from(k)).round() as i32,
        );
        map.in_bounds(q) && walk[map.idx(q)]
    };
    if !open(0) {
        return 0;
    }
    let side = |sign: i32| (1..=MEASURE).take_while(|&k| open(sign * k)).count() as i32;
    1 + side(1) + side(-1)
}

fn routes(s: &SiegeDef, map: &Map, walk: &[bool], r: &mut Report) {
    for route in &s.routes {
        let name = format!("route '{}'", route.label);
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
        if let Err(e) = walk_chain(map, walk, &route.points) {
            r.err(format!("{name} {e}"));
        }
        // Its narrowest along its legs, a few tiles clear of each
        // waypoint (gates and breaches are the works', not the land's).
        let mut narrowest = (i32::MAX, route.points[0]);
        for leg in route.points.windows(2) {
            let (a, b) = (leg[0], leg[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let steps = dx.abs().max(dy.abs());
            for k in NEAR_POINT..=steps - NEAR_POINT {
                let p = (a.0 + dx * k / steps, a.1 + dy * k / steps);
                let w = width_at(map, walk, p, dx, dy);
                if w < narrowest.0 {
                    narrowest = (w, p);
                }
            }
        }
        if narrowest.0 != i32::MAX && narrowest.0 < route.width {
            r.err(format!(
                "{name} is {} tiles wide at {:?}, under the {} written",
                narrowest.0, narrowest.1, route.width
            ));
        }
        if let Some(d) = route.deploy {
            let open = deploy_room(map, walk, d);
            if open < DEPLOY_OPEN_PERCENT {
                r.err(format!(
                    "{name}'s deploying ground at {d:?} is {open}% open, under {DEPLOY_OPEN_PERCENT}% of {DEPLOY_ACROSS} tiles across"
                ));
            }
        }
    }
    for act in 1..=3u8 {
        let ways: Vec<_> = s.routes.iter().filter(|r| r.act == act).collect();
        if ways.iter().filter(|w| !w.gate).count() < 2 {
            r.err(format!(
                "act {act} has {} ways at its works besides the gate, not 2",
                ways.iter().filter(|w| !w.gate).count()
            ));
        }
        if !ways.iter().any(|w| w.width >= BIG_ARMY_WIDTH && !w.hidden) {
            r.err(format!(
                "act {act} has no way {BIG_ARMY_WIDTH} tiles wide for a big army"
            ));
        }
    }
    if !s.routes.iter().any(|w| w.act == 2 && w.deploy.is_some()) {
        r.err(format!(
            "no act 2 route says where an army deploys before the main line ({DEPLOY_ACROSS} tiles across)"
        ));
    }
}

/// The walkable share of a disc [`DEPLOY_ACROSS`] wide round `at`, percent.
pub fn deploy_room(map: &Map, walk: &[bool], at: Pos) -> usize {
    let rad = DEPLOY_ACROSS / 2;
    let (mut open, mut all) = (0, 0);
    for dy in -rad..=rad {
        for dx in -rad..=rad {
            if dx * dx + dy * dy > rad * rad {
                continue;
            }
            all += 1;
            let q = (at.0 + dx, at.1 + dy);
            if map.in_bounds(q) && walk[map.idx(q)] {
                open += 1;
            }
        }
    }
    open * 100 / all.max(1)
}

/// Whether each leg of a chain of points can be walked, each point taken
/// as the nearest open ground within [`NEAR_POINT`].
fn walk_chain(map: &Map, walk: &[bool], points: &[Pos]) -> Result<(), String> {
    for leg in points.windows(2) {
        let from = nearest_open(map, walk, leg[0])
            .ok_or_else(|| format!("point {:?} isn't near open ground", leg[0]))?;
        let search = Search::run(map, walk, from, None);
        if nearest_open(map, walk, leg[1]).is_none_or(|to| search.dist[map.idx(to)] == u32::MAX) {
            return Err(format!("can't be walked from {:?} to {:?}", leg[0], leg[1]));
        }
    }
    Ok(())
}

/// The nearest walkable tile within [`NEAR_POINT`] of `p`.
fn nearest_open(map: &Map, walk: &[bool], p: Pos) -> Option<Pos> {
    let mut best: Option<(i32, Pos)> = None;
    for dy in -NEAR_POINT..=NEAR_POINT {
        for dx in -NEAR_POINT..=NEAR_POINT {
            let q = (p.0 + dx, p.1 + dy);
            if map.in_bounds(q) && walk[map.idx(q)] {
                let d = dx * dx + dy * dy;
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, q));
                }
            }
        }
    }
    best.map(|(_, q)| q)
}

fn ramps(s: &SiegeDef, map: &Map, r: &mut Report) {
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
    }
}

fn beats(s: &SiegeDef, map: &Map, walk: &[bool], r: &mut Report) {
    for beat in &s.beats {
        match beat {
            BeatDef::Beacon {
                holding,
                from,
                road,
                ..
            } => {
                let Some(h) = s.holdings.iter().find(|h| &h.label == holding) else {
                    r.err(format!("the beacon's holding '{holding}' isn't on the map"));
                    continue;
                };
                // The relief army comes in at `from`, marches down its road
                // and must then reach the fight round the holding.
                let mut chain = vec![*from];
                chain.extend(road.iter().copied());
                chain.push(h.at);
                if let Some(p) = chain.iter().find(|&&p| !map.in_bounds(p)) {
                    r.err(format!("the beacon's road point {p:?} is outside the map"));
                } else if let Err(e) = walk_chain(map, walk, &chain) {
                    r.err(format!("the beacon's relief road {e}"));
                }
            }
            BeatDef::HiddenWay { route, .. } => {
                if !s.routes.iter().any(|w| &w.label == route && w.hidden) {
                    r.err(format!("the hidden way '{route}' isn't a hidden route"));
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
