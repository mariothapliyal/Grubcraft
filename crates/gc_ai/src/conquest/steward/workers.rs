//! Its workers: put to the seeps and veins, moved between them, sent to
//! build, and trained.

use gc_sim::economy::{GRUB_SLOTS, MARROW_SLOTS};
use gc_sim::structures::{BuildingStats, Role, StructureHandle, StructureView, VEINS};
use gc_sim::{Command, RegimentHandle, Resource, TICKS_PER_SECOND};
use glam::Vec2;

use crate::conquest::kit::EconomyStyle;
use crate::conquest::steward::training::trains_fighters;
use crate::conquest::steward::{LOW, Look, QUEUE, SERVE, Steward, gap, grew_from, siegework};
use crate::conquest::{Sense, spymaster};
use crate::orders::Hands as Clicks;
use crate::perception::{Seen, to_fx, to_fx_vec, v2};

/// The most workers it trains while its army is dangerously small (see
/// [`in_danger`]). A worker costs half what a regiment does, so without
/// this every bit of Grub went on the next worker before it came to the
/// price of a regiment, and a Warlord met its first attack with 28 workers
/// and three regiments.
const WORKERS_IN_DANGER: usize = 12;

/// Most workers it keeps.
const MAX_WORKERS: usize = 48;

/// Workers it keeps beyond those its nodes take: builders.
const SPARE_WORKERS: usize = 2;

/// How often a Marrow gatherer may move to Grub.
const REBALANCE_TICKS: u32 = 5 * TICKS_PER_SECOND;

/// Workers the Choir keeps, all builders.
const BUILDERS: usize = 3;

/// How many workers a caravan counts for in the size of its economy: what
/// its Grub is worth against a Clerk's Marrow.
const CARAVAN_WORKERS: usize = 3;

/// One of its own buildings, with its type's stats.
#[derive(Clone, Copy)]
pub(super) struct Mine {
    pub(super) view: StructureView,
    pub(super) stats: BuildingStats,
}

impl Mine {
    pub(super) fn finished(&self) -> bool {
        self.view.finished()
    }
    pub(super) fn at(&self) -> Vec2 {
        v2(self.view.centre())
    }
    /// Its hit points left, percent.
    pub(super) fn hp_percent(&self) -> u32 {
        self.view.hp * 100 / self.view.max_hp.max(1)
    }
    pub(super) fn takes(&self, r: Resource) -> bool {
        self.stats.flags & r.drop_off() != 0
    }
    /// Whether, once finished, it makes the nodes near it worth working:
    /// a drop-off hall, a Hive spreading veins, a Resonator.
    pub(super) fn hub(&self, style: EconomyStyle) -> bool {
        match style {
            EconomyStyle::Shared => self.takes(Resource::Grub),
            EconomyStyle::Veins => self.stats.flags & VEINS != 0 && self.stats.role == Role::Main,
            EconomyStyle::Tuned => self.tunes(Resource::Grub),
            EconomyStyle::Caravans => self.takes(Resource::Marrow) && self.stats.role == Role::Main,
        }
    }
    /// Whether it tunes nodes of `r`.
    fn tunes(&self, r: Resource) -> bool {
        self.stats.tunes.is_some_and(|(t, _)| t == r)
    }
    /// Whether it tunes (or will, once finished) a node of `r` at `p`.
    pub(super) fn reaches(&self, r: Resource, p: Vec2) -> bool {
        self.stats.tunes.is_some_and(|(t, tiles)| {
            t == r && gap(self.view.tile, (self.view.width, self.view.depth), p) <= f32::from(tiles)
        })
    }
}

/// How big its economy is, in workers: those it has, or for the Choir,
/// whose workers only build, the workers its tuned nodes stand for.
pub(super) fn working(s: &Sense, look: &Look) -> usize {
    match s.kit.economy {
        // A tuned node counts as a full node's workers: the thresholds
        // that read this (when to want Marrow, build production, tier up)
        // are tuned to the number of nodes worked, and a tuned seep now
        // brings in about half what five workers do (docs/29, faction
        // rebalance: lowering this left the Choir without Marrow).
        EconomyStyle::Tuned => look
            .served
            .iter()
            .map(|n| match n.1 {
                Resource::Grub => usize::from(GRUB_SLOTS),
                Resource::Marrow => usize::from(MARROW_SLOTS),
            })
            .sum(),
        EconomyStyle::Caravans => look.workers.len() + CARAVAN_WORKERS * look.caravans.len(),
        _ => look.workers.len(),
    }
}

/// Whether an open Bloodseep with Grub left is served by no hall of its
/// own and has no enemy seen within 20 tiles: worth a hall at once.
pub(super) fn free_bloodseep(s: &Sense, look: &Look) -> bool {
    let Some(economy) = s.world.economy() else {
        return false;
    };
    (s.world.titan().seeps())
        .filter(|v| v.open)
        .filter(|v| economy.nodes().any(|n| n.index == v.node && n.left > LOW))
        .map(|v| v2(v.at))
        .filter(|&p| look.mine.iter().all(|m| m.at().distance(p) > SERVE))
        .any(|p| spymaster::fighters_near(s, &[p], 20.0).next().is_none())
}

/// Whether the Grub seeps it works are running out.
pub(super) fn running_out(look: &Look) -> bool {
    let grub = (look.served.iter()).filter(|n| n.1 == Resource::Grub);
    let (n, left) = grub.fold((0, 0), |(n, left), g| (n + 1, left + g.3));
    left < LOW * n || n < 2
}

/// Whether its army is smaller than its level ever means to have (see
/// [`super::super::pace::Pace::least_army`]).
pub(super) fn in_danger(s: &Sense, look: &Look) -> bool {
    let least = s.plan.pace.least_army(s.now);
    least > 0.0 && s.kit.supply_of(look.army.iter().copied()) < least
}

impl Steward {
    /// Whether it sent `h` somewhere a moment ago, or on an errand it is
    /// still on: to a hamlet, a frontier site or a company to hire (there,
    /// it waits for the coin).
    pub(super) fn recently_sent(&self, h: RegimentHandle) -> bool {
        self.sent.iter().any(|&(w, _)| w == h)
            || self.trip.as_ref().is_some_and(|t| t.worker == h)
            || self.frontier_trip.as_ref().is_some_and(|t| t.worker == h)
            || self.goal.is_some_and(|g| g.worker == Some(h))
    }

    /// Whether it wants Marrow brought in now: once it trains soldiers or
    /// has tiered up, while it has less than it can soon spend.
    pub(super) fn wants_marrow(&self, s: &Sense, look: &Look) -> bool {
        let banked = s.world.bank(s.party).map_or(0, |b| b.marrow);
        if s.kit.economy == EconomyStyle::Caravans {
            return banked < 3 * s.plan.marrow_enough;
        }
        let started = look.tier >= 2
            || working(s, look) >= 10
            || look
                .mine
                .iter()
                .any(|m| m.finished() && trains_fighters(s, m.view.building));
        started && banked < s.plan.marrow_enough
    }

    /// Idle workers go to the served node that most needs them, the nearest
    /// first; workers sent to one node go in one click.
    pub(super) fn put_to_work(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        if s.kit.economy == EconomyStyle::Tuned {
            return;
        }
        if s.kit.economy == EconomyStyle::Caravans {
            self.run_caravans(s, clicks, look);
        }
        let mut at_node = look.at_node.clone();
        let marrow = self.wants_marrow(s, look);
        let idle: Vec<RegimentHandle> = s
            .world
            .idle_workers(s.party)
            // A worker that only builds (the Choir's Tuner) can't gather.
            .filter(|&h| !self.recently_sent(h) && !s.world.builds_only(h))
            .collect();
        let mut sent: Vec<(u16, Vec<RegimentHandle>)> = Vec::new();
        for h in idle {
            let Some(w) = s.view.get(h) else { continue };
            let room = |&(i, r, _, _): &(u16, Resource, Vec2, u32)| {
                let cap = match r {
                    Resource::Grub => GRUB_SLOTS,
                    Resource::Marrow => MARROW_SLOTS,
                };
                if r == Resource::Marrow && !marrow {
                    return 0;
                }
                i32::from(cap) - i32::from(at_node[usize::from(i)])
            };
            // Most room first (Marrow before Grub when both have room, as
            // it is scarcer), then the nearest.
            let pick = look
                .served
                .iter()
                .filter(|n| room(n) > 0 && !self.is_shut(n.0))
                .min_by(|a, b| {
                    let key = |n: &(u16, Resource, Vec2, u32)| {
                        (n.1 == Resource::Grub, w.pos.distance(n.2) as i32)
                    };
                    key(a).cmp(&key(b))
                })
                // Everything full: queue at the Grub seep with fewest.
                .or_else(|| {
                    look.served
                        .iter()
                        .filter(|n| n.1 == Resource::Grub && !self.is_shut(n.0))
                        .min_by_key(|n| (at_node[usize::from(n.0)], w.pos.distance(n.2) as i32))
                });
            let Some(&(node, ..)) = pick else { continue };
            at_node[usize::from(node)] += 1;
            match sent.iter_mut().find(|(n, _)| *n == node) {
                Some((_, ws)) => ws.push(h),
                None => sent.push((node, vec![h])),
            }
        }
        for (node, ws) in sent {
            if !clicks.free() {
                break;
            }
            for (k, &regiment) in ws.iter().enumerate() {
                let order = Command::Gather { regiment, node };
                if k == 0 {
                    clicks.give(s.now, order);
                } else {
                    clicks.push(s.now, order);
                }
                self.sent.push((regiment, s.now));
            }
        }
    }

    /// With Marrow piling up, one Marrow gatherer every few seconds moves to the
    /// nearest Grub seep with room: a bank of Marrow buys nothing without
    /// the Grub to go with it.
    pub(super) fn rebalance(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let banked = s.world.bank(s.party).map_or(0, |b| b.marrow);
        if banked < 2 * s.plan.marrow_enough
            || s.now < self.next_rebalance
            || !clicks.free()
            || matches!(s.kit.economy, EconomyStyle::Tuned | EconomyStyle::Caravans)
        {
            return;
        }
        let on_marrow = |n: u16| {
            look.served
                .iter()
                .any(|m| m.0 == n && m.1 == Resource::Marrow)
        };
        let Some(w) = look.workers.iter().find(|w| {
            !self.recently_sent(w.handle) && s.world.gathers_at(w.handle).is_some_and(on_marrow)
        }) else {
            return;
        };
        let Some(&(node, ..)) = look
            .served
            .iter()
            .filter(|n| {
                n.1 == Resource::Grub && look.at_node[usize::from(n.0)] < u16::from(GRUB_SLOTS)
            })
            .min_by_key(|n| w.pos.distance(n.2) as i32)
        else {
            return;
        };
        clicks.give(
            s.now,
            Command::Gather {
                regiment: w.handle,
                node,
            },
        );
        self.sent.push((w.handle, s.now));
        self.next_rebalance = s.now + REBALANCE_TICKS;
    }

    /// Whether an order to building `h` is still on its way.
    pub(super) fn is_busy(&self, h: StructureHandle) -> bool {
        self.busy.iter().any(|b| b.0 == h)
    }

    /// Whether worker `w` may be sent to build: not building or clearing
    /// already, nor on its way to, nor running from the enemy.
    pub(super) fn free(&self, s: &Sense, w: &Seen) -> bool {
        !self.recently_sent(w.handle)
            && !self.runs(w.handle)
            && s.world.building_target(w.handle).is_none()
            && s.world.clearing_of(w.handle).is_none()
            && !w.engaged
    }

    /// The worker to send to build at `at`: the nearest one gathering
    /// Grub with nothing in its hands, else any not building; none while
    /// enemies stand there.
    pub(super) fn builder(&self, s: &Sense, look: &Look, at: Vec2) -> Option<RegimentHandle> {
        if self.raided(s, at) {
            return None;
        }
        let free = |w: &&&Seen| self.free(s, w);
        let near = |a: &&&Seen, b: &&&Seen| a.pos.distance(at).total_cmp(&b.pos.distance(at));
        let grub = |w: &&&Seen| {
            s.world.gathers_at(w.handle).is_some_and(|n| {
                look.served
                    .iter()
                    .any(|x| x.0 == n && x.1 == Resource::Grub)
            }) && s.world.carries(w.handle).is_none()
        };
        look.workers
            .iter()
            .filter(free)
            .filter(grub)
            .min_by(near)
            .or_else(|| look.workers.iter().filter(free).min_by(near))
            .map(|w| w.handle)
    }

    /// Walk the free worker nearest `at` (see [`Steward::builder`]) to
    /// `stop_short` tiles from it, on its own side: the worker sent, if
    /// the order was given.
    pub(super) fn send_worker(
        &mut self,
        s: &Sense,
        clicks: &mut Clicks,
        look: &Look,
        at: Vec2,
        stop_short: f32,
    ) -> Option<RegimentHandle> {
        self.builder(s, look, at)
            .filter(|&h| !s.world.builds_only(h) && self.walk_worker(s, clicks, h, at, stop_short))
    }

    /// Walk worker `h` to `stop_short` tiles from `at`, on its own side:
    /// whether the order was given.
    pub(super) fn walk_worker(
        &mut self,
        s: &Sense,
        clicks: &mut Clicks,
        h: RegimentHandle,
        at: Vec2,
        stop_short: f32,
    ) -> bool {
        let Some(w) = s.view.get(h) else {
            return false;
        };
        let to = at + (w.pos - at).normalize_or_zero() * stop_short;
        let order = Command::MoveTo {
            regiment: w.handle,
            target: to_fx_vec(to),
            facing: None,
            files: 0,
            pace: to_fx(0.0),
            brigade: 0,
        };
        let given = clicks.give(s.now, order);
        if given {
            self.sent.push((h, s.now));
        }
        given
    }

    /// Workers in training or ordered, across its buildings.
    fn workers_queued(&self, s: &Sense, look: &Look) -> usize {
        let Some(p) = s.world.production() else {
            return 0;
        };
        let ordered = self
            .busy
            .iter()
            .filter(|b| b.1.is_some_and(|u| s.kit.is_worker(u)))
            .count();
        look.mine
            .iter()
            .flat_map(|m| p.queue_of(m.view.handle))
            .filter(|&&u| s.kit.is_worker(u))
            .count()
            + ordered
    }

    pub(super) fn train_workers(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let Some(worker) = s.kit.worker() else { return };
        let marrow = self.wants_marrow(s, look);
        let slots: usize = look
            .served
            .iter()
            .map(|n| match n.1 {
                Resource::Grub => usize::from(GRUB_SLOTS),
                Resource::Marrow if marrow => usize::from(MARROW_SLOTS),
                Resource::Marrow => 0,
            })
            .sum();
        let rising = look
            .mine
            .iter()
            .filter(|m| !m.finished() && m.hub(s.kit.economy))
            .count();
        let want = match (siegework::side(s), s.kit.economy) {
            (Some(attacker), _) => siegework::workers(attacker),
            (None, EconomyStyle::Tuned) => BUILDERS + usize::from(look.tier),
            (None, _) => {
                let want = (slots + SPARE_WORKERS + rising * 4).min(MAX_WORKERS);
                let want = want * usize::from(s.plan.workers_percent) / 100;
                match s.plan.early.worker_cap {
                    Some(cap) => want.min(usize::from(cap)),
                    None => want,
                }
            }
        };
        let want = if in_danger(s, look) {
            want.min(WORKERS_IN_DANGER)
        } else {
            want
        };
        self.ledger.workers = look.workers.len() as u16;
        self.ledger.want_workers = want as u16;
        let mut have = look.workers.len() + self.workers_queued(s, look);
        let Some(p) = s.world.production() else {
            return;
        };
        let Some(mut bank) = s.world.bank(s.party) else {
            return;
        };
        let cost = (worker.unit.cost_grub, worker.unit.cost_marrow);
        if self.must_wait(s, bank, cost, false) {
            return;
        }
        for m in look.mine.iter().filter(|m| m.finished()) {
            if have >= want {
                return;
            }
            let trains = worker
                .unit
                .trained_at
                .is_some_and(|at| grew_from(s, m.view.building, at));
            if !trains || self.queued(p, m.view.handle) >= QUEUE {
                continue;
            }
            if bank.supply_used + u32::from(worker.unit.supply) > bank.supply_cap {
                return;
            }
            if s.world.can_train(s.party, m.view.handle, worker.id).is_ok()
                && clicks.give(
                    s.now,
                    Command::Train {
                        structure: m.view.handle,
                        unit: worker.id,
                    },
                )
            {
                have += 1;
                bank.supply_used += u32::from(worker.unit.supply);
                self.busy.push((m.view.handle, Some(worker.id), s.now));
            }
        }
    }
}
