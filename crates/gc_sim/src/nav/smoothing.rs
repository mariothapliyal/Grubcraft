//! Pulling a route tight: waypoints a straight march can do without go.

use gc_fixed::{Fx, FxVec2};

use crate::nav::CLEARANCE;
use crate::nav::grid::Grid;
use crate::nav::search::Search;

/// Longest straight leg smoothing makes, in cells (24 tiles). Checking
/// longer sight lines costs more than the extra waypoints save.
const SMOOTH_REACH: i32 = 48;

/// Smoothing keeps only cells of the chain the search found, and the
/// search runs down the middle of narrow ground, so every route through a
/// ford would cross on its middle line, in single file. Pull each turn of
/// the route toward the straight line between its neighbours instead, as
/// far as keeps the berth the route had there (up to all the way): a
/// block coming from the west crosses on the west side of the ford, one
/// from the east on the east side, each still a berth from the banks.
/// Waypoints before `skip` stay put, as does the last; a turn never moves
/// onto costlier ground than its own or its neighbours'.
pub(super) fn tighten(
    grid: &Grid,
    s: &mut Search,
    skip: usize,
    from: FxVec2,
    n: usize,
    berth: u8,
    out: &mut [FxVec2],
) {
    let mut prev = if skip > 0 { out[skip - 1] } else { from };
    for i in skip..n.saturating_sub(1) {
        let (here, next) = (out[i], out[i + 1]);
        let (a, c, b) = (grid.cell_at(prev), grid.cell_at(here), grid.cell_at(next));
        // The nearest point to the turn on the line from `prev` to `next`.
        let ab = next - prev;
        let len2 = ab.length_sq_raw() as i64;
        let along = i64::from((here - prev).x.raw()) * i64::from(ab.x.raw())
            + i64::from((here - prev).y.raw()) * i64::from(ab.y.raw());
        if len2 == 0 {
            prev = here;
            continue;
        }
        let t = i128::from(along.clamp(0, len2));
        let part = |v: Fx| Fx::from_raw((i128::from(v.raw()) * t / i128::from(len2)) as i32);
        let on_line = FxVec2::new(prev.x + part(ab.x), prev.y + part(ab.y));
        let need = grid.need3(a, c, b, berth);
        let max_cost = grid.cost[a as usize]
            .max(grid.cost[b as usize])
            .max(grid.cost[c as usize]);
        let pull = on_line - here;
        for quarters in [4, 3, 2, 1] {
            let to = here
                + FxVec2::new(
                    Fx::from_raw(pull.x.raw() / 4 * quarters),
                    Fx::from_raw(pull.y.raw() / 4 * quarters),
                );
            if grid.cell_at(to) == c {
                break;
            }
            if grid.legs_keep([prev, to, next], need, max_cost, &mut s.work) {
                out[i] = to;
                break;
            }
        }
        prev = out[i];
    }
}

/// Pull the chain of cells tight: keep only the cells where the straight
/// line from the last kept one would come closer to blocked ground than
/// `berth`, or than the chain itself came between them.
///
/// Lines are checked from where the march really goes: `start_point` for
/// the chain's first cell and `goal_point` for its last (unless it was
/// cut short), the middles of the cells between.
#[allow(clippy::too_many_arguments)]
pub(super) fn smooth(
    grid: &Grid,
    s: &mut Search,
    lead: bool,
    start_point: FxVec2,
    goal_point: FxVec2,
    truncated: bool,
    berth: u8,
    out: &mut [FxVec2],
) -> (usize, bool) {
    let mut n = 0;
    if lead {
        out[0] = grid.centre(s.chain[0]);
        n = 1;
    }
    let len = s.chain.len();
    if len == 1 {
        out[n] = goal_point;
        return (n + 1, false);
    }
    let mut partial = truncated;
    let point = |s: &Search, k: usize| match k {
        0 => start_point,
        k if k == len - 1 && !truncated => goal_point,
        k => grid.centre(s.chain[k]),
    };
    let (mut anchor, mut k) = (0, 1);
    // The least room along the chain from the anchor to `k`, up to `berth`.
    let room = |c: u32| grid.need(c, c, berth);
    let mut least = room(s.chain[0]).min(room(s.chain[1]));
    // What walking the chain costs from its start to the anchor and to
    // `k`: a straight leg is taken only where it costs no more than the
    // chain it replaces, so it cuts corners but never across a wood or a
    // ford the search went round. Each step is priced once, as `k` comes
    // to it (`walked` is the last priced).
    let mut g_anchor = 0u32;
    let mut g_k = chain_step(grid, &s.chain, &mut s.work, 1, berth);
    let mut walked = 1;
    // What walking to `k + 1` costs, once priced.
    let mut next: Option<u32> = None;
    while k < len {
        if k + 1 < len {
            let need = least.min(room(s.chain[k + 1]));
            if grid.span(s.chain[anchor], s.chain[k + 1]) <= SMOOTH_REACH && {
                let g = g_k.saturating_add(chain_step(grid, &s.chain, &mut s.work, k + 1, berth));
                (next, walked) = (Some(g), k + 1);
                let (a, b) = (point(s, anchor), point(s, k + 1));
                let chain = g - g_anchor;
                grid.segment_within(a, b, need, u8::MAX, &mut s.work)
                    && grid.segment_cost(a, b, berth, &mut s.work) <= chain + chain / 32
            } {
                least = need;
                k += 1;
                g_k = next.take().unwrap_or(g_k);
                continue;
            }
        }
        // A leg to the next chain cell was checked between cell centres
        // (as a straight leg between portals may run far): where it starts
        // or ends off-centre, at the regiment or its target, and doesn't
        // hold there, walk it between the centres.
        let (a, b) = (point(s, anchor), point(s, k));
        let mut bridge = [None, None];
        if k == anchor + 1
            && (anchor == 0 || k == len - 1)
            && !grid.segment_within(a, b, CLEARANCE, u8::MAX, &mut s.work)
        {
            let (ca, cb) = (grid.centre(s.chain[anchor]), grid.centre(s.chain[k]));
            bridge = [(a != ca).then_some(ca), (b != cb).then_some(cb)];
        }
        let extra = bridge.iter().flatten().count();
        if n + extra >= out.len() {
            partial = true;
            break;
        }
        for p in bridge.into_iter().flatten() {
            out[n] = p;
            n += 1;
        }
        out[n] = b;
        n += 1;
        anchor = k;
        g_anchor = g_k;
        k += 1;
        if k < len {
            least = room(s.chain[anchor]).min(room(s.chain[k]));
            g_k = match next.take() {
                Some(g) => g,
                None => {
                    walked = k;
                    g_k.saturating_add(chain_step(grid, &s.chain, &mut s.work, k, berth))
                }
            };
        }
    }
    // A route cut short still pays for pricing its whole chain, as when
    // the chain was priced up front.
    for j in walked + 1..len {
        chain_step(grid, &s.chain, &mut s.work, j, berth);
    }
    (n, partial)
}

/// What walking from `chain[k - 1]` to `chain[k]` costs a regiment wanting
/// `berth`: a step, or a straight leg between portals.
fn chain_step(grid: &Grid, chain: &[u32], work: &mut u32, k: usize, berth: u8) -> u32 {
    let (a, b) = (chain[k - 1], chain[k]);
    if grid.span(a, b) == 1 {
        let (ax, ay) = grid.xy(a);
        let (bx, by) = grid.xy(b);
        grid.step_cost(a, b, ax != bx && ay != by, berth)
    } else {
        grid.segment_cost(grid.centre(a), grid.centre(b), berth, work)
    }
}
