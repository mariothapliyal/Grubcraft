//! Its caravans: the routes, and unsticking one that stopped.

use gc_sim::structures::TRADE_POST;
use gc_sim::{Command, RegimentHandle, TICKS_PER_SECOND, TradePost};
use glam::Vec2;

use crate::conquest::Sense;
use crate::conquest::kit::{EconomyStyle, KitBuilding};
use crate::conquest::steward::workers::in_danger;
use crate::conquest::steward::{Look, QUEUE, SENT_TICKS, Steward, grew_from};
use crate::orders::Hands as Clicks;
use crate::perception::{to_fx, to_fx_vec, v2};

/// Caravans on each trade route the Concord runs.
const PER_ROUTE: usize = 3;

/// Routes it runs from the start, before any tier.
const START_ROUTES: usize = 2;

/// Routes it runs at once at most, one more for each tier after the first.
const MAX_ROUTES: usize = 3;

/// How far from home a neutral trade post is worth running to, in tiles.
const POST_REACH: f32 = 110.0;

/// How far from home it puts a Waystation up when no hamlet is in reach.
const WAYSTATION_RANGE: f32 = 36.0;

/// A caravan sent to a post that is idle again before this is up never set
/// out (the way is shut): the post is given up.
const ROUTE_TICKS: u32 = 15 * TICKS_PER_SECOND;

/// A caravan on the road that hasn't moved this far in this long is stuck
/// (blocked in a ford, or at the end of a path that goes nowhere): it is
/// sent home, and sent out again from there.
const STUCK_TICKS: u32 = 40 * TICKS_PER_SECOND;

const STUCK_TILES: f32 = 4.0;

impl Steward {
    /// The trade posts its caravans run to, nearest home first: the map's
    /// hamlets in reach that no caravan failed to reach, else its own
    /// finished Waystations.
    fn routes(&self, s: &Sense, look: &Look) -> Vec<TradePost> {
        let home = self.home.unwrap_or(Vec2::ZERO);
        let mut routes: Vec<(f32, TradePost)> = s
            .world
            .trade_posts()
            .iter()
            .enumerate()
            .map(|(i, p)| (home.distance(v2(*p)), TradePost::Hamlet(i as u16)))
            .filter(|(d, post)| *d <= POST_REACH && !self.shunned.contains(post))
            .filter(|(_, post)| s.world.is_trade_post(s.party, *post))
            .collect();
        if routes.is_empty() {
            routes = look
                .mine
                .iter()
                .filter(|m| m.finished() && m.stats.flags & TRADE_POST != 0)
                .map(|m| (home.distance(m.at()), TradePost::Structure(m.view.handle)))
                .filter(|(_, post)| !self.shunned.contains(post))
                .collect();
        }
        routes.sort_by(|a, b| a.0.total_cmp(&b.0));
        routes.into_iter().map(|(_, post)| post).collect()
    }

    /// Whether a hamlet is in reach of home and no caravan gave it up.
    fn hamlets(&self, s: &Sense) -> bool {
        let home = self.home.unwrap_or(Vec2::ZERO);
        s.world.trade_posts().iter().enumerate().any(|(i, p)| {
            home.distance(v2(*p)) <= POST_REACH
                && !self.shunned.contains(&TradePost::Hamlet(i as u16))
        })
    }

    /// The Concord's economy: Grub comes by caravan. Idle caravans go to
    /// the nearest trade post with room on its route, and a post a caravan
    /// sent there is idle again from, at once, is given up as shut.
    pub(super) fn run_caravans(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let idle: Vec<RegimentHandle> = s.world.idle_traders(s.party).collect();
        let trips = std::mem::take(&mut self.trips);
        for &(h, post, since) in &trips {
            let set_off = s.now > since + s.reaction + SENT_TICKS;
            if idle.contains(&h) && set_off && !self.shunned.contains(&post) {
                self.shunned.push(post);
            }
        }
        self.trips = trips
            .into_iter()
            .filter(|&(h, _, since)| {
                s.now < since + s.reaction + ROUTE_TICKS
                    && look.caravans.iter().any(|c| c.handle == h)
            })
            .collect();
        self.unstick_caravans(s, clicks, look);
        self.send_caravans(s, clicks, look, &idle);
        self.train_caravans(s, clicks, look);
    }

    /// A caravan on the road that has stood still for [`STUCK_TICKS`] (one
    /// locked in a fight it can't win, or chasing a routed enemy into a
    /// corner, is as stuck as one blocked in a ford) breaks off the fight
    /// and is sent home with a plain move, which ends its run; it is idle
    /// there, and sent out again.
    fn unstick_caravans(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let Some(home) = self.home else { return };
        self.drift
            .retain(|d| look.caravans.iter().any(|c| c.handle == d.0));
        for c in &look.caravans {
            let trading = s.world.trades_at(c.handle).is_some();
            let k = self.drift.iter().position(|d| d.0 == c.handle);
            let Some(k) = k else {
                self.drift.push((c.handle, c.pos, s.now));
                continue;
            };
            // Loading at a post or standing idle isn't being stuck.
            let moved = c.pos.distance(self.drift[k].1) >= STUCK_TILES;
            let stuck = !moved && trading && c.moving && s.now >= self.drift[k].2 + STUCK_TICKS;
            // Locked in a fight, it breaks off first.
            let order = if c.engaged {
                Command::FallBack { regiment: c.handle }
            } else {
                Command::MoveTo {
                    regiment: c.handle,
                    target: to_fx_vec(home),
                    facing: None,
                    files: 0,
                    pace: to_fx(0.0),
                    brigade: 0,
                }
            };
            if !stuck || clicks.give(s.now, order) {
                // Moving on, or told to: the clock starts again here.
                if moved || stuck || !trading || !c.moving {
                    self.drift[k] = (c.handle, c.pos, s.now);
                }
            }
        }
    }

    /// Idle caravans take the first route with fewer than [`PER_ROUTE`]
    /// on it, else the one with the fewest.
    fn send_caravans(
        &mut self,
        s: &Sense,
        clicks: &mut Clicks,
        look: &Look,
        idle: &[RegimentHandle],
    ) {
        let routes = self.routes(s, look);
        if routes.is_empty() {
            return;
        }
        let mut on: Vec<usize> = routes
            .iter()
            .map(|&post| {
                look.caravans
                    .iter()
                    .filter(|c| s.world.trades_at(c.handle) == Some(post))
                    .count()
            })
            .collect();
        for &h in idle {
            if self.recently_sent(h) || !clicks.free() {
                continue;
            }
            let pick = on
                .iter()
                .position(|&n| n < PER_ROUTE)
                .or_else(|| (0..on.len()).min_by_key(|&i| on[i]));
            let Some(i) = pick else { return };
            let post = routes[i];
            if clicks.give(s.now, Command::Trade { regiment: h, post }) {
                on[i] += 1;
                self.sent.push((h, s.now));
                self.trips.push((h, post, s.now));
            }
        }
    }

    /// Caravans to train: [`PER_ROUTE`] for each route it runs, up to one
    /// route for each tier, at its main buildings.
    fn train_caravans(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let Some(caravan) = s.kit.caravan() else {
            return;
        };
        if self.routes(s, look).is_empty() {
            return;
        }
        let routes = (START_ROUTES + usize::from(look.tier.max(1)) - 1).min(MAX_ROUTES);
        let want = (PER_ROUTE * routes * usize::from(s.plan.workers_percent))
            .div_ceil(100)
            .max(2);
        let want = if in_danger(s, look) {
            want.min(PER_ROUTE)
        } else {
            want
        };
        let queued = |this: &Steward, p: &gc_sim::production::Production| {
            look.mine
                .iter()
                .flat_map(|m| p.queue_of(m.view.handle))
                .filter(|&&u| s.kit.is_caravan(u))
                .count()
                + this
                    .busy
                    .iter()
                    .filter(|b| b.1.is_some_and(|u| s.kit.is_caravan(u)))
                    .count()
        };
        let Some(p) = s.world.production() else {
            return;
        };
        let Some(mut bank) = s.world.bank(s.party) else {
            return;
        };
        let mut have = look.caravans.len() + queued(self, p);
        for m in look.mine.iter().filter(|m| m.finished()) {
            if have >= want {
                return;
            }
            let trains = caravan
                .unit
                .trained_at
                .is_some_and(|at| grew_from(s, m.view.building, at));
            if !trains || self.queued(p, m.view.handle) >= QUEUE {
                continue;
            }
            if bank.supply_used + u32::from(caravan.unit.supply) > bank.supply_cap {
                return;
            }
            if s.world
                .can_train(s.party, m.view.handle, caravan.id)
                .is_ok()
                && clicks.give(
                    s.now,
                    Command::Train {
                        structure: m.view.handle,
                        unit: caravan.id,
                    },
                )
            {
                have += 1;
                bank.supply_used += u32::from(caravan.unit.supply);
                self.busy.push((m.view.handle, Some(caravan.id), s.now));
            }
        }
    }

    /// A Waystation of its own, when no hamlet is in reach to run to: put
    /// up a stretch from home towards the middle of the map, once.
    pub(super) fn waystation<'k>(
        &self,
        s: &Sense<'k>,
        look: &Look,
    ) -> Option<(&'k KitBuilding, Vec2)> {
        if s.kit.economy != EconomyStyle::Caravans || self.hamlets(s) {
            return None;
        }
        let b = s.kit.waystation()?;
        if look.mine.iter().any(|m| m.view.building == b.id) {
            return None;
        }
        let home = self.home?;
        let middle = s.kit.starts.iter().copied().sum::<Vec2>() / s.kit.starts.len().max(1) as f32;
        let spot = home + (middle - home).normalize_or_zero() * WAYSTATION_RANGE;
        Some((b, spot))
    }
}
