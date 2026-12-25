//! The Steward: a Conquest mind's economy, production and building
//! (docs/18-ai.md, "Steward"). Every half second it puts idle workers to
//! work at the seeps and veins its halls serve, trains workers until those
//! are full, builds housing before supply runs out, puts up and adds
//! production buildings, tiers up, expands to free seeps, and keeps every
//! production building training towards a balanced army.
//!
//! Each faction's economy ([`EconomyStyle`]) changes which nodes count as
//! served and what it builds to serve more: drop-off halls for the shared
//! economy, Pustules and Hives spreading the root-veins for the Brood, and
//! Resonators and Siphons tuning nodes for the Choir, whose workers only
//! build.

mod bridgework;
mod chords;
mod companies;
mod council;
mod damsites;
mod damwork;
mod dikework;
mod engineer;
mod envoy;
mod frontier;
mod ground;
mod heroes;
mod meters;
mod moatwork;
mod powers;
mod ransom;
mod riverwork;
mod shelter;
pub(super) mod siegework;
mod study;
mod wallwork;
mod watch;

use gc_sim::economy::{GRUB_SLOTS, MARROW_SLOTS, SUPPLY_LIMIT};
use gc_sim::structures::{
    BuildingStats, LINE, Role, StructureHandle, StructureView, TRADE_POST, TowerShot, VEINS,
};
use gc_sim::{BuildingId, Command, RegimentHandle, Resource, TICKS_PER_SECOND, TradePost, UnitId};
use glam::Vec2;

use super::Sense;
use super::beat::Beat;
use super::kit::{EconomyStyle, KitBuilding, KitUnit};
use super::strategy::{Early, Fortify};
use super::{guarded_posts, marshal, menders, pace, placing, sovereign, spymaster};
use crate::cost::{Planner, timed};
use crate::orders::Hands as Clicks;
use crate::perception::{Class, Seen, segment_distance, to_fx, to_fx_vec, v2};

/// Ticks between looks.
const THINK_TICKS: u32 = TICKS_PER_SECOND / 2;
/// A node is served by a drop-off within this many tiles of it.
const SERVE: f32 = 22.0;
/// A seep this near a creep camp not yet cleared (tiles) is not built by:
/// the camp guards its ground and a little more.
const GUARDED: f32 = gc_sim::camps::GUARD_TILES as f32 + 4.0;
/// How far from a hall of its own it expands at most, and how near the way
/// there may pass a camp not yet cleared, tiles.
const EXPAND_REACH: f32 = 130.0;
const CAMP_WAKES: f32 = gc_sim::camps::GUARD_TILES as f32;
/// The fewest workers that count as all its level keeps: fewer is a base
/// that has yet to grow, or lost its workers.
const STAFFED_LEAST: u16 = 8;
/// How long an army it is short of puts off its second base.
const EXPAND_ANYWAY: u32 = 120 * TICKS_PER_SECOND;
/// Ticks a lay may take to show on the field before it is tried again.
const LAY_TICKS: u32 = 3 * TICKS_PER_SECOND;
/// Ticks a worker sent somewhere is left alone before it counts as idle.
const SENT_TICKS: u32 = 2 * TICKS_PER_SECOND;
/// The longest an opening's building still to go up comes before arming.
const OPENING_HOLD: u32 = 120 * TICKS_PER_SECOND;
/// Regiments queued per production building.
const QUEUE: usize = 2;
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
/// Army make-up it aims for, by class: line, shock, ranged.
const MIX: [f32; 3] = [0.5, 0.2, 0.3];
/// With this much of its supply limit used it trains no more of a class
/// this far past its share, nor (but for the line) of a unit that is this
/// much of its army already.
const CHOOSY_FROM: f32 = 0.6;
const OVER_SHARE: f32 = 0.1;
const MOST_OF_A_KIND: f32 = 0.25;
/// How far a level that counters shifts its make-up towards the answer to
/// the enemy army it has seen: its share of each class moves this much of
/// the class it beats into it.
const COUNTER_SHIFT: f32 = 0.5;
/// One siege or artillery regiment per this many fighters, at most
/// [`MAX_BREAKERS`].
const PER_BREAKER: usize = 6;
const MAX_BREAKERS: usize = 3;
/// A Siege attacker's siege train, by piece (ram, siege tower,
/// wall-breaker): one piece per [`PER_PIECE`] fighters, at most this many
/// of each kind. Wall-breakers most: a tower its menders keep up falls
/// only to several shooting at once.
const SIEGE_TRAIN: [usize; 3] = [2, 1, 4];
const PER_PIECE: usize = 3;
/// A node with less than this left counts as running out.
const LOW: u32 = 1_500;
/// The army a level that weighs the odds keeps up before it spends on
/// growth: this much supply a minute of game time, up to the floor.
const ARMY_PER_MINUTE: f32 = 4.0;
const ARMY_FLOOR: f32 = 40.0;
/// Odds against an enemy army it knows of that make it arm.
const OUTMATCHED: f32 = -0.1;
/// The supply of a small regiment: with leave for less, a level that paces
/// itself has nothing to arm with.
const LEVY_LEAST: u8 = 3;
/// Supply short of the limit at which it stops arming: it is as armed as
/// it can be.
const ARMED_SLACK: u32 = 8;
/// How often a Marrow gatherer may move to Grub.
const REBALANCE_TICKS: u32 = 5 * TICKS_PER_SECOND;
/// Workers the Choir keeps, all builders.
const BUILDERS: usize = 3;
/// How far from the main building's middle a Pustule may go to carry the
/// veins on towards a seep: inside the Hive's own veins, so it links.
const RELAY_REACH: f32 = 16.0;
/// Caravans on each trade route the Concord runs.
const PER_ROUTE: usize = 3;
/// Routes it runs from the start, before any tier.
const START_ROUTES: usize = 2;
/// Routes it runs at once at most, one more for each tier after the first.
const MAX_ROUTES: usize = 3;
/// How many workers a caravan counts for in the size of its economy: what
/// its Grub is worth against a Clerk's Marrow.
const CARAVAN_WORKERS: usize = 3;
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
/// Where a fortifying mind puts its bolt tower: this many tiles from home
/// on the way the enemy comes, inside its front wall (8 to 12 out).
const BOLT_OUT: f32 = 5.0;
/// Where it puts its blast tower: this many tiles from home away from the
/// enemy, more than a blast's least reach from the front wall.
const BLAST_BACK: f32 = 4.0;
/// Grub it has in hand beyond a blast tower's price before it puts one up.
const WORKS_SPARE: u32 = 250;

/// A building it ordered laid that hasn't shown on the field yet.
#[derive(Clone, Copy, Debug)]
struct Lay {
    building: BuildingId,
    tile: (i32, i32),
    since: u32,
}

/// What the Steward is up to, for the journal, the lens and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    pub workers: u16,
    pub want_workers: u16,
    pub producers: u8,
    pub tier: u8,
    /// Grub and Marrow set aside for what it wants to build next.
    pub saving: (u32, u32),
}

#[derive(Clone, Debug, Default)]
pub struct Steward {
    beat: Beat,
    /// The Envoy's next think, its worker out trading, and its last gift
    /// (see `envoy`).
    next_envoy: u32,
    trip: Option<envoy::Trip>,
    last_gift: u32,
    /// Rumours it has bought.
    rumours: u8,
    /// Its next think about frontier sites, and its worker sent to one
    /// (see `frontier`).
    next_frontier: u32,
    frontier_trip: Option<frontier::Trip>,
    /// Its next think about mercenary companies, the one it is after, and
    /// till when it wants none (see `companies`).
    next_company: u32,
    goal: Option<companies::Goal>,
    company_rest: u32,
    laying: Vec<Lay>,
    /// Workers given an order lately, and when.
    sent: Vec<(RegimentHandle, u32)>,
    /// Seeps with enemies at them a moment ago, and workers told to run
    /// from them, each till a tick; and where the enemies stand (see
    /// `shelter`).
    shut: Vec<(u16, u32)>,
    ran: Vec<(RegimentHandle, u32)>,
    raiders: Vec<Vec2>,
    /// The rally point each production building was last given.
    rallied: Vec<(StructureHandle, Vec2)>,
    pub ledger: Ledger,
    /// The middle of its first main building: home.
    pub home: Option<Vec2>,
    /// Since when an opening's building has come before arming.
    opening_since: Option<u32>,
    /// When a Marrow gatherer may next move to Grub.
    next_rebalance: u32,
    /// When it may next look for a spot, after finding none.
    next_lay: u32,
    /// Orders given to its buildings that haven't landed yet (so it can't
    /// see them in the world): the building, the unit if one is to be
    /// trained, and when.
    busy: Vec<(StructureHandle, Option<UnitId>, u32)>,
    /// Mending orders given in a Siege that haven't landed yet, and when
    /// (see `siegework`).
    mends: Vec<(StructureHandle, u32)>,
    /// The leave to train its level's pace has given it (see [`super::pace`]).
    leave: pace::Leave,
    /// Where it sends no worker (see `ground`).
    ground: ground::Ground,
    /// Nodes it found no spot to tune from.
    untunable: Vec<u16>,
    /// Where one more building that links sings best with the rest, when
    /// it next looks for that, and where none fits (see `chords`).
    corner: Option<Vec2>,
    next_corner: u32,
    misfits: Vec<chords::Misfit>,
    /// It is short of an army: it trains soldiers first, and puts off
    /// timed expansion and new production meanwhile.
    arming: bool,
    /// Caravans sent to a trade post lately, and when.
    trips: Vec<(RegimentHandle, TradePost, u32)>,
    /// Trade posts a caravan never reached.
    shunned: Vec<TradePost>,
    /// Where each caravan on the road last was seen to be, and since when:
    /// one that doesn't move for a long while is stuck.
    drift: Vec<(RegimentHandle, Vec2, u32)>,
    /// The works it puts up against its enemies.
    engineer: engineer::Engineer,
    /// Keeping its bridges standing.
    bridgework: bridgework::Bridgework,
    /// The mending and barring of its walls.
    wallwork: wallwork::Wallwork,
    /// Using the river against its enemies, and bracing its bridges.
    riverwork: riverwork::Riverwork,
    damwork: damwork::Damwork,
    mendwork: damsites::Mendwork,
    dikework: dikework::Dikework,
    moatwork: moatwork::Moatwork,
    /// Heroes it had cast an ability lately, and when.
    cast: Vec<(RegimentHandle, u32)>,
    /// When it next looks to its towers and gates, the target it last gave
    /// each tower and the gates it locked (see [`watch`]).
    next_watch: u32,
    aimed: Vec<(StructureHandle, RegimentHandle)>,
    locked: Vec<StructureHandle>,
    /// Its gates it last saw unlocked.
    unlocked: Vec<StructureHandle>,
    /// When it may next use a power (see [`powers`]).
    next_power: u32,
    /// The tick it may next pay a ransom (see [`ransom`]).
    next_ransom: u32,
    /// When a besieger may next look for a spot at its forward camp (see
    /// `siegework`).
    next_forward: u32,
    /// When it may next look for a spot for a tower by its hall, after one
    /// found none.
    next_tower: u32,
    /// Since when workers have been waiting to set out for a ramp together
    /// (see `siegework`).
    party_since: Option<u32>,
}

/// One of its own buildings, with its type's stats.
#[derive(Clone, Copy)]
struct Mine {
    view: StructureView,
    stats: BuildingStats,
}

impl Mine {
    fn finished(&self) -> bool {
        self.view.finished()
    }
    fn at(&self) -> Vec2 {
        v2(self.view.centre())
    }
    /// Its hit points left, percent.
    fn hp_percent(&self) -> u32 {
        self.view.hp * 100 / self.view.max_hp.max(1)
    }
    fn takes(&self, r: Resource) -> bool {
        self.stats.flags & r.drop_off() != 0
    }
    /// Whether, once finished, it makes the nodes near it worth working:
    /// a drop-off hall, a Hive spreading veins, a Resonator.
    fn hub(&self, style: EconomyStyle) -> bool {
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
    fn reaches(&self, r: Resource, p: Vec2) -> bool {
        self.stats.tunes.is_some_and(|(t, tiles)| {
            t == r && gap(self.view.tile, (self.view.width, self.view.depth), p) <= f32::from(tiles)
        })
    }
}

/// How far `p` is from the edge of the footprint at `tile`, `size` across
/// and deep, in tiles (0 inside it).
fn gap(tile: (i32, i32), size: (u8, u8), p: Vec2) -> f32 {
    let lo = Vec2::new(tile.0 as f32, tile.1 as f32);
    let hi = lo + Vec2::new(f32::from(size.0), f32::from(size.1));
    p.clamp(lo, hi).distance(p)
}

/// What the Steward reads off the field at each look.
struct Look<'a> {
    mine: Vec<Mine>,
    workers: Vec<&'a Seen>,
    army: Vec<&'a Seen>,
    /// Its caravans, broken ones aside.
    caravans: Vec<&'a Seen>,
    /// Workers at each node, by node index.
    at_node: Vec<u16>,
    /// Nodes its finished drop-offs serve: (index, resource, at, left).
    served: Vec<(u16, Resource, Vec2, u32)>,
    tier: u8,
}

impl Steward {
    /// Whether it is short of an army and training soldiers first.
    pub fn arming(&self) -> bool {
        self.arming
    }

    pub fn new() -> Steward {
        Steward::default()
    }

    /// Look and give the economy's orders, sending what it trains to
    /// `rally`. What it decided worth a line in the journal, if anything.
    pub fn think(
        &mut self,
        s: &Sense,
        clicks: &mut Clicks,
        rally: Option<Vec2>,
        front: Option<Vec2>,
        army: &marshal::Errand,
    ) -> Option<String> {
        if !self.beat.due(s.party, s.now, THINK_TICKS) {
            return None;
        }
        self.beat.done(s.now, THINK_TICKS);
        let look = self.look(s)?;
        if self.home.is_none() {
            self.home = look
                .mine
                .iter()
                .find(|m| m.stats.role == Role::Main)
                .map(Mine::at);
        }
        if let Some(home) = self.home {
            self.ground.update(s, &look, home);
        }
        let reaction = s.reaction;
        // A building waiting on its ground being cleared is still being
        // laid, however long that takes.
        let pledged: Vec<_> = s
            .world
            .pledged()
            .filter(|p| p.0 == s.party)
            .map(|(_, b, tile, _)| (b, tile))
            .collect();
        self.laying.retain(|l| {
            (s.now < l.since + reaction + LAY_TICKS || pledged.contains(&(l.building, l.tile)))
                && !look
                    .mine
                    .iter()
                    .any(|m| m.view.building == l.building && m.view.tile == l.tile)
        });
        self.sent
            .retain(|&(_, t)| s.now < t + reaction + SENT_TICKS);
        self.busy.retain(|&(_, _, t)| s.now <= t + reaction);
        self.mends
            .retain(|&(_, t)| s.now < t + reaction + SENT_TICKS);
        if let Some(levy) = s.plan.pace.levy {
            let siege = s.world.siege_view().is_some();
            let levy = if siege { levy.in_siege() } else { levy };
            self.leave.grow(&levy, s.now);
        }
        // What it saved for at its last think (a building, the next tier):
        // the army it trains first while arming, before the build and the
        // tier up that set it again, keeps it back too.
        let saved = std::mem::take(&mut self.ledger.saving);
        self.ledger.tier = look.tier;

        // In a Siege (docs/48) the war chest pays: nothing to gather,
        // trade or hire, and it arms until its supply is full. (Companies,
        // shops, the envoy and frontier sites find nothing in a Siege
        // either; skipping them saves the looking.)
        let siege = siegework::side(s).is_some();
        self.arming = if siege {
            siegework::arming(s)
        } else {
            self.must_arm(s, &look)
        };
        // (In a Siege nobody gathers, and the works want their menders.)
        if !siege {
            self.shelter(s, clicks, &look);
        }
        self.watch(s, clicks, &look);
        // Heroes before the army, which would spend all there is.
        self.hire_heroes(s, clicks, &look);
        self.cast_abilities(s, clicks, &look);
        let note = if siege {
            self.finish_buildings(s, clicks, &look);
            self.build_ramps(s, clicks, &look);
            self.mend_works(s, clicks, &look);
            self.light_beacons(s, clicks);
            self.sit_in_council(s, clicks);
            self.work_the_dams(s, clicks, &look)
        } else {
            // A company, like a hero, before the army spends it all.
            self.save_for_company(s);
            // A dam it found a place for, too: a building it saves for
            // whenever it can't lay one, and it is short of an army most of
            // a match, so after either the dam never came (2 matches in 20
            // with a dam, against 6). Its saving lasts 4 minutes at most.
            self.save_for_dam(s);
            self.save_for_bridge(s);
            self.companies(s, clicks, &look);
            self.shop(s, clicks, &look);
            self.ransom(s, clicks);
            self.put_to_work(s, clicks, &look);
            self.rebalance(s, clicks, &look);
            self.finish_buildings(s, clicks, &look);
            self.count_earnings(s);
            (self.tend_walls(s, clicks, &look))
                .or_else(|| self.tend_bridges(s, clicks, &look))
                .or_else(|| self.work_the_dams(s, clicks, &look))
                .or_else(|| self.work_the_river(s, clicks, &look))
        };
        // Short of an army, soldiers come before more workers, and the
        // money it has goes on them first; but an opening's building still
        // due comes first, or arming would spend what it saves for it.
        // One it can't get up stops holding up the army after a while.
        let due = self.arming && self.opening_due(s, &look);
        let since = *self.opening_since.get_or_insert(s.now);
        if !due {
            self.opening_since = None;
        }
        let soldiers_first = self.arming && !(due && s.now < since + OPENING_HOLD);
        if soldiers_first {
            // A hero or hero building it saves for this think goes first.
            // (Dangerously short of one, it holds nothing back.)
            let for_hero = self.ledger.saving;
            if for_hero == (0, 0) && !in_danger(s, &look) {
                self.ledger.saving = saved;
            }
            self.train_army(s, clicks, &look, rally);
            self.ledger.saving = for_hero;
        }
        self.train_workers(s, clicks, &look);
        self.build(s, clicks, &look, rally, front);
        self.evolve(s, clicks, &look, rally);
        // The Concord's Tithe works in a Siege too.
        self.contracts(s, clicks, &look);
        self.powers(s, clicks, &look, army);
        if !siege {
            self.envoy(s, clicks, &look);
            self.frontier(s, clicks, &look);
        }
        self.tier_up(s, clicks, &look);
        self.study(s, clicks, &look);
        self.raise_towers(s, clicks, &look);
        if !soldiers_first {
            self.train_army(s, clicks, &look, rally);
        }
        self.fortify(s, clicks, &look, rally);
        if let Some(rally) = rally {
            self.rally(s, clicks, &look, rally);
        }
        note
    }

    fn look<'a>(&self, s: &Sense<'a>) -> Option<Look<'a>> {
        let structures = s.world.structures()?;
        let economy = s.world.economy()?;
        let table = structures.buildings();
        let mine: Vec<Mine> = structures
            .iter()
            .filter(|v| v.owner == s.party)
            .filter_map(|view| {
                Some(Mine {
                    view,
                    stats: *table.get(usize::from(view.building))?,
                })
            })
            .collect();
        let ours = s.view.regiments.iter().filter(|r| r.owner == s.party);
        let workers: Vec<&Seen> = ours
            .clone()
            .filter(|r| s.kit.is_worker(r.unit) && !r.broken())
            .collect();
        let caravans: Vec<&Seen> = ours
            .clone()
            .filter(|r| s.kit.is_caravan(r.unit) && !r.broken())
            .collect();
        let army: Vec<&Seen> = ours.filter(|r| s.kit.is_fighter(r.unit)).collect();
        let nodes: Vec<_> = economy.nodes().collect();
        let mut at_node = vec![0u16; economy.node_slots()];
        for w in &workers {
            if let Some(n) = s.world.gathers_at(w.handle)
                && let Some(c) = at_node.get_mut(usize::from(n))
            {
                *c += 1;
            }
        }
        let served = nodes
            .iter()
            .filter(|n| n.left > 0)
            .filter(|n| match s.kit.economy {
                EconomyStyle::Shared | EconomyStyle::Caravans => {
                    let at = v2(n.at);
                    mine.iter().any(|m| {
                        m.finished() && m.takes(n.resource) && m.at().distance(at) <= SERVE
                    })
                }
                EconomyStyle::Veins => s.world.on_veins(s.party, n.at),
                EconomyStyle::Tuned => n
                    .tuner
                    .is_some_and(|h| mine.iter().any(|m| m.view.handle == h)),
            })
            .map(|n| (n.index, n.resource, v2(n.at), n.left))
            .collect();
        Some(Look {
            tier: structures.tier_of(s.party),
            mine,
            workers,
            army,
            caravans,
            at_node,
            served,
        })
    }

    /// Whether it sent `h` somewhere a moment ago, or on an errand it is
    /// still on: to a hamlet, a frontier site or a company to hire (there,
    /// it waits for the coin).
    fn recently_sent(&self, h: RegimentHandle) -> bool {
        self.sent.iter().any(|&(w, _)| w == h)
            || self.trip.as_ref().is_some_and(|t| t.worker == h)
            || self.frontier_trip.as_ref().is_some_and(|t| t.worker == h)
            || self.goal.is_some_and(|g| g.worker == Some(h))
    }

    /// Whether it wants Marrow brought in now: once it trains soldiers or
    /// has tiered up, while it has less than it can soon spend.
    fn wants_marrow(&self, s: &Sense, look: &Look) -> bool {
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
    fn put_to_work(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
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
    fn run_caravans(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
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
    fn waystation<'k>(&self, s: &Sense<'k>, look: &Look) -> Option<(&'k KitBuilding, Vec2)> {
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

    /// With Marrow piling up, one Marrow gatherer every few seconds moves to the
    /// nearest Grub seep with room: a bank of Marrow buys nothing without
    /// the Grub to go with it.
    fn rebalance(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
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

    /// A building going up with nobody building it gets the nearest
    /// worker. One growing on its own (a Brood building that used up its
    /// Gnawer) needs nobody.
    fn finish_buildings(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        // A wall goes up tile by tile under one builder: one more worker
        // at most for a line's unfinished tiles, however many there are.
        let is_line = |h: StructureHandle| {
            look.mine
                .iter()
                .any(|m| m.view.handle == h && m.stats.flags & LINE != 0)
        };
        let besieger = siegework::side(s) == Some(true);
        let mut line_manned = self.busy.iter().any(|b| is_line(b.0))
            || look
                .workers
                .iter()
                .any(|w| s.world.building_target(w.handle).is_some_and(is_line));
        // A siege ramp's builders are sent from its foot (see
        // `Steward::build_ramps`).
        for m in look
            .mine
            .iter()
            .filter(|m| !m.finished() && !m.view.growing && !m.stats.is_ramp())
        {
            let line = m.stats.flags & LINE != 0;
            if self.is_busy(m.view.handle) || (line && line_manned) {
                continue;
            }
            let building = look
                .workers
                .iter()
                .any(|w| s.world.building_target(w.handle) == Some(m.view.handle));
            if building
                || besieger && siegework::under_towers(s, m.at())
                || self.raided(s, m.at())
                || !besieger && !line && self.deadly(look, m.at())
            {
                continue;
            }
            let Some(w) = self.builder(s, look, m.at()) else {
                return;
            };
            if clicks.give(
                s.now,
                Command::Construct {
                    regiment: w,
                    structure: m.view.handle,
                },
            ) {
                self.sent.push((w, s.now));
                self.busy.push((m.view.handle, None, s.now));
                line_manned |= line;
            }
        }
    }

    /// Whether an order to building `h` is still on its way.
    fn is_busy(&self, h: StructureHandle) -> bool {
        self.busy.iter().any(|b| b.0 == h)
    }

    /// Regiments queued at building `h`, counting those ordered but not
    /// yet landed.
    fn queued(&self, p: &gc_sim::production::Production, h: StructureHandle) -> usize {
        p.queue_of(h).len()
            + self
                .busy
                .iter()
                .filter(|b| b.0 == h && b.1.is_some())
                .count()
    }

    /// For a besieger, the supply of all it has ordered and queued that
    /// isn't under way yet (the bank counts only what is); 0 for others. It
    /// orders only what there is supply for past that: one waiting for
    /// supply holds up those behind it, and its workers train behind its
    /// siege kit, so at its cap with its workers dead it built nothing
    /// until enough of its army fell.
    fn supply_waiting(&self, s: &Sense, look: &Look) -> u32 {
        let Some(p) = (s.world.production()).filter(|_| siegework::side(s) == Some(true)) else {
            return 0;
        };
        let queued = (look.mine.iter()).flat_map(|m| {
            let h = m.view.handle;
            (p.queue_of(h).iter().enumerate())
                .filter(move |&(k, _)| p.ticks_left(h, k).is_none())
                .map(|(_, &u)| u)
        });
        (queued.chain(self.busy.iter().filter_map(|b| b.1)))
            .filter_map(|u| s.kit.unit(u))
            .map(|k| u32::from(k.unit.supply))
            .sum()
    }

    /// Whether worker `w` may be sent to build: not building or clearing
    /// already, nor on its way to, nor running from the enemy.
    fn free(&self, s: &Sense, w: &Seen) -> bool {
        !self.recently_sent(w.handle)
            && !self.runs(w.handle)
            && s.world.building_target(w.handle).is_none()
            && s.world.clearing_of(w.handle).is_none()
            && !w.engaged
    }

    /// The worker to send to build at `at`: the nearest one gathering
    /// Grub with nothing in its hands, else any not building; none while
    /// enemies stand there.
    fn builder(&self, s: &Sense, look: &Look, at: Vec2) -> Option<RegimentHandle> {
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
    fn send_worker(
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
    fn walk_worker(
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

    fn train_workers(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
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

    /// Whatever it most wants to lay next, if anything: housing before
    /// supply runs out, a first production building, an expansion, more
    /// production.
    fn build(
        &mut self,
        s: &Sense,
        clicks: &mut Clicks,
        look: &Look,
        rally: Option<Vec2>,
        front: Option<Vec2>,
    ) {
        if !self.laying.is_empty() || s.now < self.next_lay {
            return;
        }
        let Some(bank) = s.world.bank(s.party) else {
            return;
        };
        if s.kit.economy == EconomyStyle::Tuned
            && let Some(b) = s.kit.housing()
        {
            self.find_corner(s, look, b);
        }
        // A besieger's forward camp (see `siegework`).
        let forward = self.forward_camp(s, look, rally);
        let rising_supply: u32 = look
            .mine
            .iter()
            .filter(|m| !m.finished())
            .map(|m| u32::from(m.stats.supply))
            .sum();
        let producers: Vec<&Mine> = look
            .mine
            .iter()
            .filter(|m| trains_fighters(s, m.view.building))
            .collect();
        let production = producers
            .iter()
            .filter(|m| m.stats.role != Role::Main)
            .count();
        self.ledger.producers = producers.len() as u8;
        let headroom = 4 + 3 * producers.len() as u32 + self.company_supply(s);
        let cap = bank.supply_cap + rising_supply;
        let workers = working(s, look);
        let marrow = self.wants_marrow(s, look);
        // Housing raises no supply in a Siege.
        let housing = || {
            (s.world.siege_view().is_none()
                && cap < SUPPLY_LIMIT
                && cap < bank.supply_used + headroom)
                .then(|| s.kit.housing())
                .flatten()
                .map(|b| (b, self.housing_spot(s, look, b)))
        };
        // The Choir: a tuner by each node near its buildings not yet tuned,
        // Grub first, Marrow once it wants it; past two tuned nodes, only
        // once it has somewhere to train an army.
        let tune = || {
            if s.kit.economy != EconomyStyle::Tuned || (production == 0 && look.served.len() >= 2) {
                return None;
            }
            [Resource::Grub, Resource::Marrow]
                .into_iter()
                .filter(|&r| r == Resource::Grub || marrow)
                .find_map(|r| Some((s.kit.tuner(r)?, self.tune_site(s, look, r)?)))
        };
        // The Brood: another Hatchery Pit when larvae run short and Grub
        // piles up, one per tier.
        let hatch = || {
            let b = s.kit.hatchery()?;
            let pits = look.mine.iter().filter(|m| m.view.building == b.id).count();
            (s.kit.economy == EconomyStyle::Veins
                && bank.larvae == 0
                && bank.grub >= 2 * u32::from(b.stats.cost_grub) + 200
                && pits < usize::from(look.tier.max(1)))
            .then(|| (b, self.inner_spot(look)))
        };
        let first = || {
            (production == 0 && workers >= usize::from(s.plan.early.workers_first))
                .then(|| self.production_type(s, look))
                .flatten()
                .map(|b| (b, self.inner_spot(look)))
        };
        // The Choir's chords, once it can train: they charge the Resonance
        // its powers cost.
        let sing = || {
            (s.plan.chords && production > 0 && !Steward::sings(s, look))
                .then(|| s.kit.housing())
                .flatten()
                .zip(self.corner)
        };
        // The towers by the hall: its opening's, and its level's.
        let tower = || {
            if s.now < self.next_tower {
                return None;
            }
            let towers = look
                .mine
                .iter()
                .filter(|m| m.stats.role == Role::Defence)
                .count();
            if towers >= usize::from(s.plan.early.towers.max(s.plan.fortifies.towers(s.now))) {
                return None;
            }
            // Against riders or monsters, a bolt tower if it can.
            let bolt = spymaster::heavy_foes(s)
                .then(|| s.kit.tower_of(look.tier, TowerShot::Bolt))
                .flatten();
            Some((
                bolt.or_else(|| s.kit.tower(look.tier))?,
                self.inner_spot(look),
            ))
        };
        // A mind that fortifies in full, once its front wall is drawn, puts
        // up a bolt tower on the way the enemy comes once it has seen riders
        // or monsters, and from tier 2
        // a blast tower behind its hall, out of the way of the fighting at
        // its wall (a blast can't come down close).
        let works = || {
            if s.plan.fortifies != Fortify::Full || self.arming || !self.engineer.walled(s.now) {
                return None;
            }
            let home = self.home?;
            let toward = (super::nearest_other_start(s, home)? - home).try_normalize()?;
            let have = |shot: TowerShot| {
                look.mine
                    .iter()
                    .any(|m| m.stats.attack.is_some_and(|a| a.shot == shot))
            };
            // Neither is worth holding the rest of the build back to save
            // for: each waits until there is Grub for it.
            if spymaster::heavy_foes(s) && !have(TowerShot::Bolt) {
                let b = s.kit.tower_of(look.tier, TowerShot::Bolt)?;
                return (bank.grub >= u32::from(b.stats.cost_grub))
                    .then_some((b, home + toward * BOLT_OUT));
            }
            if look.tier < 2 || have(TowerShot::Blast) {
                return None;
            }
            let b = s.kit.tower_of(look.tier, TowerShot::Blast)?;
            (bank.grub >= u32::from(b.stats.cost_grub) + WORKS_SPARE)
                .then_some((b, home - toward * BLAST_BACK))
        };
        let expand = || {
            let b = match s.kit.economy {
                EconomyStyle::Tuned => s.kit.tuner(Resource::Grub),
                _ => s.kit.expansion(),
            }?;
            if !self.time_to_expand(s, look) {
                return None;
            }
            // With nowhere to put it, no saving up for it either.
            Some((b, self.expansion_site(s, look, self.home?)?))
        };
        // The opening's production buildings after the first go up
        // whatever the workers, and while it is arming.
        let opening_more = production > 0 && production < usize::from(s.plan.early.producers);
        let grown = !self.arming
            && production < usize::from(s.plan.producers_per_tier) * usize::from(look.tier.max(1))
            && (workers >= 8 + 6 * production || self.staffed(s));
        // In a Siege, production enough to spend the war chest on.
        let siege = siegework::side(s).is_some();
        let want_more = if siege {
            production < siegework::producers(bank.grub)
        } else {
            opening_more || grown
        };
        let more = || {
            (!siege)
                .then(|| self.missing_type(s, look))
                .flatten()
                .or_else(|| want_more.then(|| self.production_type(s, look)).flatten())
                .map(|b| (b, self.inner_spot(look)))
        };
        // A Siege's supply comes from holdings, not housing, and it can't
        // expand: production, and what the army needs beside it.
        let wanted: Option<(&KitBuilding, Vec2)> = if siege {
            // Its camp by the front comes before a sixth place to train at
            // home.
            (production < siegework::PRODUCERS)
                .then(more)
                .flatten()
                .or(forward.map(|(b, near, _)| (b, near)))
                .or_else(more)
                .or_else(hatch)
                .or_else(|| self.chamber(s, look))
                .or_else(|| self.hero_hall(s, look))
                .or_else(|| self.study_hall(s, look))
        } else {
            housing()
                // An open Bloodseep nobody holds comes before the rest.
                .or_else(|| free_bloodseep(s, look).then(expand).flatten())
                .or_else(tune)
                .or_else(|| self.waystation(s, look))
                .or_else(first)
                .or_else(sing)
                .or_else(tower)
                .or_else(works)
                .or_else(hatch)
                .or_else(|| self.chamber(s, look))
                .or_else(|| self.hero_hall(s, look))
                .or_else(|| self.study_hall(s, look))
                .or_else(|| self.reliquary(s, look, rally, front))
                .or_else(expand)
                .or_else(more)
        };
        let Some((b, near)) = wanted else { return };
        // Housing doesn't wait for a company to hire, which takes supply,
        // nor somewhere to train.
        let waits = production > 0 && s.kit.housing().is_none_or(|h| h.id != b.id);
        let cost = (b.stats.cost_grub, b.stats.cost_marrow);
        if self.must_wait(s, bank, cost, waits) {
            return;
        }
        // A forward camp's building that can't go up is left a while, so
        // the rest of the build isn't held up behind it.
        let forward = forward.filter(|&(fb, fnear, _)| (fb.id, fnear) == (b.id, near));
        // Nor behind a tower.
        let give_up = |st: &mut Steward| {
            if forward.is_some() {
                st.next_forward = s.now + 10 * LAY_TICKS;
            } else if b.stats.role == Role::Defence {
                st.next_tower = s.now + 10 * LAY_TICKS;
            }
        };
        if s.world.may_lay(s.party, b.id).is_err() {
            // (Housing it lays while it saves for a company: for both.)
            let hire = self.hire_price(s).unwrap_or_default();
            self.ledger.saving = (hire.0.max(cost.0.into()), hire.1.max(cost.1.into()));
            if forward.is_some() {
                give_up(self);
            }
            return;
        }
        let tile = timed(Planner::Placing, || {
            placing::spot_for(s.world, s.party, b.id, &b.stats, near, &self.lanes(s, look))
        });
        let mid = tile.map(|t| {
            let size = Vec2::new(f32::from(b.stats.width), f32::from(b.stats.depth));
            Vec2::new(t.0 as f32, t.1 as f32) + size / 2.0
        });
        if self.corner == Some(near) && !self.corner_holds(s, look, b, mid) {
            return;
        }
        let Some((tile, foot_mid)) = tile.zip(mid) else {
            // Nowhere fits: look again in a while, not every think.
            self.next_lay = s.now + LAY_TICKS;
            give_up(self);
            return;
        };
        // A tuner too far from the node it was put up for would tune
        // nothing: give that node up.
        if let Some((r, tiles)) = b.stats.tunes
            && let Some(n) = self.node_at(s, r, near)
            && gap(tile, (b.stats.width, b.stats.depth), near) > f32::from(tiles)
        {
            self.untunable.push(n);
            return;
        }
        // A forward camp's building must stand by its holding, out of reach
        // of the enemy's towers.
        if forward.is_some_and(|(_, _, (camp, reach))| {
            foot_mid.distance(camp) > reach || siegework::under_towers(s, foot_mid)
        }) {
            give_up(self);
            return;
        }
        if self.raided(s, foot_mid) {
            self.next_lay = s.now + LAY_TICKS;
            give_up(self);
            return;
        }
        let Some(w) = self.builder(s, look, foot_mid) else {
            return;
        };
        let order = Command::Build {
            regiment: w,
            building: b.id,
            tile: (tile.0 as i16, tile.1 as i16),
            turn: 0,
        };
        if clicks.give(s.now, order) {
            self.sent.push((w, s.now));
            self.laying.push(Lay {
                building: b.id,
                tile,
                since: s.now,
            });
            // (What it lays may link: it looks for a corner anew.)
            (self.corner, self.next_corner) = (None, s.now);
        }
    }

    /// Where to put housing: for the Brood, a Pustule carrying the veins
    /// towards the nearest seep they don't reach; for the Choir, a
    /// Resonator by a seep it doesn't tune yet, or where it makes the best
    /// chord with those it has; else at home.
    fn housing_spot(&self, s: &Sense, look: &Look, b: &KitBuilding) -> Vec2 {
        let home = self.home.unwrap_or(Vec2::ZERO);
        let site = match s.kit.economy {
            EconomyStyle::Tuned => {
                let tune = || (b.stats.tunes).and_then(|(r, _)| self.tune_site(s, look, r));
                let sing = || self.corner;
                // The chords that charge its Resonance come before another
                // seep: without them it has no powers.
                if Steward::sings(s, look) {
                    tune().or_else(sing)
                } else {
                    sing().or_else(tune)
                }
            }
            EconomyStyle::Veins if b.stats.flags & VEINS != 0 => s.world.economy().and_then(|e| {
                e.nodes()
                    .filter(|n| n.resource == Resource::Grub && n.left > LOW)
                    .filter(|n| !s.world.on_veins(s.party, n.at))
                    .map(|n| v2(n.at))
                    .filter(|p| p.distance(home) <= RELAY_REACH + 10.0)
                    .min_by(|a, b| a.distance(home).total_cmp(&b.distance(home)))
                    .map(|p| {
                        let d = p.distance(home);
                        home + (p - home) / d.max(1.0) * (d - 4.0).clamp(0.0, RELAY_REACH)
                    })
            }),
            _ => None,
        };
        site.unwrap_or_else(|| self.inner_spot(look))
    }

    /// The Choir's next node of `r` to tune: the nearest to home of those
    /// near its buildings that no tuner works and none of its tuners going
    /// up reaches (a tuner works one node, so a finished one in reach may
    /// already have its own).
    fn tune_site(&self, s: &Sense, look: &Look, r: Resource) -> Option<Vec2> {
        let home = self.home?;
        let economy = s.world.economy()?;
        let guarded = guarded_posts(s);
        let free: Vec<Vec2> = economy
            .nodes()
            .filter(|n| n.resource == r && n.left > LOW / 2)
            .filter(|n| guarded.iter().all(|g| g.distance(v2(n.at)) > GUARDED))
            .filter(|n| !self.untunable.contains(&n.index) && n.tuner.is_none())
            .map(|n| v2(n.at))
            .collect();
        // A tuner going up will work one node, the nearest free one it
        // reaches.
        let claimed: Vec<Vec2> = (look.mine.iter().filter(|m| !m.finished()))
            .filter_map(|m| {
                (free.iter().copied())
                    .filter(|&p| m.reaches(r, p))
                    .min_by(|a, b| a.distance(m.at()).total_cmp(&b.distance(m.at())))
            })
            .collect();
        free.into_iter()
            .filter(|p| !claimed.contains(p))
            .filter(|&p| look.mine.iter().any(|m| m.at().distance(p) <= SERVE))
            .filter(|&p| !self.shuns(look, p))
            .min_by(|a, b| a.distance(home).total_cmp(&b.distance(home)))
    }

    /// The node of `r` at `p`, if one is there.
    fn node_at(&self, s: &Sense, r: Resource, p: Vec2) -> Option<u16> {
        s.world
            .economy()?
            .nodes()
            .find(|n| n.resource == r && v2(n.at).distance(p) < 0.5)
            .map(|n| n.index)
    }

    /// Lanes kept free of buildings: from each hall to the nodes it serves,
    /// and where its walls are still to go up.
    fn lanes(&self, s: &Sense, look: &Look) -> Vec<(Vec2, Vec2)> {
        let mut lanes = self.work_lanes(s, look);
        // And off the walls it has still to draw, and its gate's way.
        lanes.extend(self.engineer.keep_clear());
        lanes
    }

    /// The lanes from each hall to the nodes it serves.
    fn work_lanes(&self, s: &Sense, look: &Look) -> Vec<(Vec2, Vec2)> {
        let mut lanes = Vec::new();
        for m in look.mine.iter().filter(|m| m.hub(s.kit.economy)) {
            for n in &look.served {
                if m.at().distance(n.2) <= SERVE {
                    lanes.push((m.at(), n.2));
                }
            }
        }
        lanes
    }

    /// Where to put a building at home: behind the main building, away
    /// from its seeps and veins.
    fn inner_spot(&self, look: &Look) -> Vec2 {
        let home = self.home.unwrap_or(Vec2::ZERO);
        let near: Vec<Vec2> = look
            .served
            .iter()
            .map(|n| n.2)
            .filter(|p| p.distance(home) <= SERVE)
            .collect();
        if near.is_empty() {
            return home + Vec2::new(0.0, 8.0);
        }
        let mid = near.iter().copied().sum::<Vec2>() / near.len() as f32;
        home - (mid - home).normalize_or(Vec2::Y) * 8.0
    }

    /// The production building to add: one that trains fighters it can't
    /// train yet, else the one that trains the most.
    fn production_type<'k>(&self, s: &Sense<'k>, look: &Look) -> Option<&'k KitBuilding> {
        let can =
            |b: &KitBuilding| b.stats.tier <= look.tier.max(1) && b.stats.upgrades_from.is_none();
        let have = |id: BuildingId| look.mine.iter().any(|m| m.view.building == id);
        // (A workshop that trains only breakers comes once the army is big
        // enough to want one: see `train_army`.)
        let wants_breakers = look.army.len() >= 2 * PER_BREAKER;
        let fighters = |b: &KitBuilding| {
            s.kit
                .trained_at(s.world, b.id)
                .filter(|u| u.fighter && u.unit.tier <= look.tier.max(1))
                .filter(|u| wants_breakers || !is_breaker(u))
                .count()
        };
        let options = s
            .kit
            .buildings
            .iter()
            .filter(|b| b.stats.role == Role::Production && can(b))
            .filter(|b| fighters(b) > 0);
        options
            .clone()
            .filter(|b| !have(b.id))
            .max_by_key(|b| (fighters(b), std::cmp::Reverse(b.stats.cost_grub)))
            .or_else(|| options.max_by_key(|b| (fighters(b), std::cmp::Reverse(b.stats.cost_grub))))
    }

    /// A kind of barracks it could put up now that trains a class of soldier
    /// its own barracks don't. (The Concord's Ossuary trains only pikes:
    /// until its second barracks its army was all pikes.)
    fn missing_type<'k>(&self, s: &Sense<'k>, look: &Look) -> Option<&'k KitBuilding> {
        let classes = |b: BuildingId| {
            let mut has = [false; 3];
            for u in s.kit.trained_at(s.world, b) {
                if u.fighter
                    && u.unit.tier <= 1
                    && !is_breaker(u)
                    && let Some(k) = class_of(s, u.id)
                {
                    has[k] = true;
                }
            }
            has
        };
        let mut has = [false; 3];
        for m in (look.mine.iter()).filter(|m| m.stats.role == Role::Production) {
            let c = classes(m.view.building);
            has = std::array::from_fn(|k| has[k] || c[k]);
        }
        if has == [false; 3] || has == [true; 3] {
            return None;
        }
        (s.kit.buildings.iter())
            .filter(|b| b.stats.role == Role::Production && b.stats.tier <= 1)
            .filter(|b| b.stats.upgrades_from.is_none())
            .find(|b| (classes(b.id).iter().zip(has)).any(|(&new, old)| new && !old))
    }

    /// Whether a building the opening asks for is still to go up: its
    /// towers, its production after the first, or its early expansion.
    fn opening_due(&self, s: &Sense, look: &Look) -> bool {
        let early = s.plan.early;
        if early == Early::USUAL {
            return false;
        }
        let count = |f: &dyn Fn(&Mine) -> bool| look.mine.iter().filter(|m| f(m)).count();
        let towers = count(&|m| m.stats.role == Role::Defence);
        let production =
            count(&|m| m.stats.role != Role::Main && trains_fighters(s, m.view.building));
        let expanding = early.expand_at.is_some_and(|t| s.now >= t) && self.hubs_at_home(s, look);
        towers < usize::from(early.towers)
            || (production > 0 && production < usize::from(early.producers))
            || expanding
    }

    /// Whether every hub it has is at home: it hasn't expanded yet.
    fn hubs_at_home(&self, s: &Sense, look: &Look) -> bool {
        self.home.is_some_and(|home| {
            look.mine
                .iter()
                .filter(|m| m.hub(s.kit.economy))
                .all(|m| m.at().distance(home) <= SERVE)
        })
    }

    /// Whether it is time to expand: its seeps are running out, or the
    /// time has come and they are full.
    fn time_to_expand(&self, s: &Sense, look: &Look) -> bool {
        let grub: Vec<_> = look
            .served
            .iter()
            .filter(|n| n.1 == Resource::Grub)
            .collect();
        // The Choir's tuned seeps need nobody: they are as full as they get.
        // Others count as full with as many on each as their level keeps.
        let keeps = (u16::from(GRUB_SLOTS) - 1) * u16::from(s.plan.workers_percent) / 100;
        let full = s.kit.economy == EconomyStyle::Tuned
            || grub.iter().all(|n| look.at_node[usize::from(n.0)] >= keeps);
        let running_out = running_out(look);
        let time = s.now >= s.expand_after;
        // An opening that expands early does, seeps full or not, once: while
        // every hub it has is at home.
        let early =
            s.plan.early.expand_at.is_some_and(|t| s.now >= t) && self.hubs_at_home(s, look);
        // Nor does being outmatched put its second base off for long: on
        // one base it only falls further behind, and arms for ever.
        let late = s.now >= s.expand_after.saturating_add(EXPAND_ANYWAY)
            && full
            && self.hubs_at_home(s, look)
            && !in_danger(s, look);
        let rising = look
            .mine
            .iter()
            .any(|m| !m.finished() && m.hub(s.kit.economy));
        // Arming puts off growing, but not replacing seeps that run dry, nor
        // taking an open Bloodseep nobody holds.
        !rising
            && (running_out
                || early
                || late
                || (time && full && !self.arming)
                || free_bloodseep(s, look))
    }

    /// The middle of the nearest cluster of Grub seeps no hall of its own
    /// serves, away from any building of anyone else's it has seen and any
    /// enemy in sight.
    fn expansion_site(&self, s: &Sense, look: &Look, home: Vec2) -> Option<Vec2> {
        let economy = s.world.economy()?;
        let structures = s.world.structures()?;
        let theirs: Vec<Vec2> = structures
            .known(s.party)
            .filter(|v| v.owner != s.party)
            .map(|v| v2(v.centre()))
            .collect();
        let foes: Vec<Vec2> = s
            .view
            .regiments
            .iter()
            .filter(|r| s.view.rival(s.party, r.owner))
            .map(|r| r.pos)
            .collect();
        let guarded = guarded_posts(s);
        let hubs: Vec<Vec2> = (look.mine.iter())
            .filter(|m| m.hub(s.kit.economy))
            .map(Mine::at)
            .chain([home])
            .collect();
        let bloodseeps: Vec<Vec2> = (s.world.titan().seeps())
            .filter(|v| v.open)
            .map(|v| v2(v.at))
            .collect();
        let free: Vec<Vec2> = economy
            .nodes()
            .filter(|n| n.resource == Resource::Grub && n.left > LOW)
            .map(|n| v2(n.at))
            .filter(|&p| !look.served.iter().any(|x| x.2 == p))
            .filter(|&p| look.mine.iter().all(|m| m.at().distance(p) > SERVE))
            .filter(|&p| theirs.iter().all(|t| t.distance(p) > SERVE + 6.0))
            .filter(|&p| foes.iter().all(|f| f.distance(p) > 20.0))
            .filter(|&p| !self.shuns(look, p))
            // Nothing is built by a camp not yet cleared.
            .filter(|&p| guarded.iter().all(|g| g.distance(p) > GUARDED))
            .collect();
        // Nor far off, or past a camp: its workers walk there, and the
        // creeps they woke on the way followed them home and killed every
        // worker of the base. With its own seeps running out it has to.
        let safe = |p: Vec2| {
            hubs.iter().any(|&h| {
                h.distance(p) <= EXPAND_REACH
                    && guarded
                        .iter()
                        .all(|&g| segment_distance(g, h, p) > CAMP_WAKES)
            })
        };
        let near: Vec<Vec2> = free.iter().copied().filter(|&p| safe(p)).collect();
        let free = if near.is_empty() && running_out(look) {
            free
        } else {
            near
        };
        free.iter()
            .map(|&p| {
                let cluster: Vec<Vec2> = free
                    .iter()
                    .copied()
                    .filter(|q| q.distance(p) <= 12.0)
                    .collect();
                let mid = cluster.iter().copied().sum::<Vec2>() / cluster.len() as f32;
                // A Bloodseep, gathered twice as fast and full, is worth
                // five seeps.
                let rich = cluster.iter().filter(|q| bloodseeps.contains(q)).count();
                let worth = (cluster.len() + 4 * rich) as f32;
                (p, mid, home.distance(mid) - 25.0 * worth)
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            // A tuner goes by a seep, to tune it; a hall in the middle.
            .map(|(p, mid, _)| match s.kit.economy {
                EconomyStyle::Tuned => p,
                _ => mid,
            })
    }

    /// Tier up when the economy and army can stand the wait.
    fn tier_up(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        if look.tier >= 3 || look.mine.iter().any(|m| m.view.upgrading.is_some()) {
            return;
        }
        let production = look
            .mine
            .iter()
            .any(|m| m.finished() && trains_fighters(s, m.view.building));
        let workers = working(s, look);
        let army = s.kit.supply_of(look.army.iter().copied());
        // In a Siege either side keeps a few workers only (the war chest
        // pays), so their count holds nothing back: its kit and best regiments need
        // the tiers (the Clans' siege kit is all tier 2).
        let siege = siegework::side(s).is_some();
        let ready = production
            && (siege
                || workers >= 12 + 6 * usize::from(look.tier.saturating_sub(1))
                || self.staffed(s))
            && army >= 8.0 * f32::from(look.tier);
        if !ready {
            return;
        }
        let Some(main) = look
            .mine
            .iter()
            .find(|m| m.stats.role == Role::Main && m.finished())
        else {
            return;
        };
        let Some(to) = s.kit.upgrade_of(main.view.building) else {
            return;
        };
        let bank = s.world.bank(s.party);
        let cost = (to.stats.cost_grub, to.stats.cost_marrow);
        if bank.is_some_and(|bank| self.must_wait(s, bank, cost, true)) {
            return;
        }
        if s.world.can_upgrade(s.party, main.view.handle).is_err() {
            if self.ledger.saving == (0, 0) {
                self.ledger.saving = (
                    u32::from(to.stats.cost_grub),
                    u32::from(to.stats.cost_marrow),
                );
            }
            return;
        }
        if !self.is_busy(main.view.handle) {
            self.order_upgrade(s, clicks, main.view.handle);
        }
    }

    /// Whether it has all the workers its level keeps at the seeps it
    /// works. That is under a dozen on one base, which must not hold back
    /// its tier for good where there is nowhere to expand to. (Not while its
    /// opening keeps the workers few to attack early.)
    fn staffed(&self, s: &Sense) -> bool {
        matches!(s.kit.economy, EconomyStyle::Shared | EconomyStyle::Veins)
            && s.plan.early.worker_cap.is_none()
            && self.ledger.workers >= self.ledger.want_workers.max(STAFFED_LEAST)
    }

    /// Order a building up a level and mark it busy.
    fn order_upgrade(&mut self, s: &Sense, clicks: &mut Clicks, h: StructureHandle) {
        if clicks.give(s.now, Command::Upgrade { structure: h }) {
            self.busy.push((h, None, s.now));
        }
    }

    /// A mind that fortifies in full raises its towers to level 2 once
    /// it is at tier 2 and has Grub and Marrow to spare, one at a time and
    /// never while its hall is going up a tier (docs/26 stage 5).
    fn raise_towers(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        if s.plan.fortifies != Fortify::Full || self.arming || look.tier < 2 {
            return;
        }
        // Nothing upgrading, nor ordered up and not yet started (an order
        // on a finished building is an upgrade), and nothing saved for.
        let ordered = |h| (self.busy.iter()).any(|&(b, worker, _)| b == h && worker.is_none());
        if self.ledger.saving != (0, 0)
            || (look.mine.iter())
                .any(|m| m.view.upgrading.is_some() || m.finished() && ordered(m.view.handle))
        {
            return;
        }
        let Some(bank) = s.world.bank(s.party) else {
            return;
        };
        let tower = look.mine.iter().find_map(|m| {
            if m.stats.role != Role::Defence || !m.finished() || self.is_busy(m.view.handle) {
                return None;
            }
            // An unpowered tower can't shoot, raised or not.
            if s.world.powered(m.view.handle) == Some(false) {
                return None;
            }
            let to = s.kit.upgrade_of(m.view.building)?;
            let rich = bank.grub >= u32::from(to.stats.cost_grub) + WORKS_SPARE
                && bank.marrow >= u32::from(to.stats.cost_marrow) * 2;
            (rich && s.world.can_upgrade(s.party, m.view.handle).is_ok()).then_some(m.view.handle)
        });
        if let Some(h) = tower {
            self.order_upgrade(s, clicks, h);
        }
    }

    /// Keep every production building training, towards [`MIX`].
    fn train_army(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look, rally: Option<Vec2>) {
        let Some(p) = s.world.production() else {
            return;
        };
        let Some(mut bank) = s.world.bank(s.party) else {
            return;
        };
        // What it has and has queued.
        let mut tally = Tally::default();
        let besieger = siegework::side(s) == Some(true);
        // Its side's train: with no walls or towers left by any ground still
        // to take it trains no more pieces, and its supply goes on
        // fighters.
        let (most, per) = if besieger {
            let most = if spymaster::works_ahead(s) {
                SIEGE_TRAIN.iter().sum()
            } else {
                0
            };
            (most, PER_PIECE)
        } else {
            (MAX_BREAKERS, PER_BREAKER)
        };
        for r in &look.army {
            tally.count(s, r.unit);
        }
        // A besieger's allies' pieces are its side's train too: two
        // attackers each with a full train spent a fifth of the side's
        // supply on engines.
        if besieger {
            for r in (s.view.regiments.iter())
                .filter(|r| r.owner != s.party && spymaster::friendly(s, Some(r.owner)))
            {
                if let Some(e) = spymaster::unit_of(s, r).and_then(|u| u.engine) {
                    tally.pieces[e.index()] += 1;
                }
            }
        }
        for m in &look.mine {
            for &u in p.queue_of(m.view.handle) {
                tally.count(s, u);
            }
        }
        // And what it ordered that has yet to reach a queue (a piece
        // counted twice for a moment only holds the next one back).
        for &(_, u, _) in &self.busy {
            if let Some(u) = u.filter(|_| besieger) {
                tally.count(s, u);
            }
        }
        // The menders it has, has queued and has ordered.
        let mut tending = (s.view.regiments.iter())
            .filter(|r| r.owner == s.party && menders::is_mender(s, r.unit))
            .count()
            + (look.mine.iter())
                .flat_map(|m| p.queue_of(m.view.handle))
                .filter(|&&u| menders::is_mender(s, u))
                .count()
            + (self.busy.iter())
                .filter(|b| b.1.is_some_and(|u| menders::is_mender(s, u)))
                .count();
        bank.supply_used += self.supply_waiting(s, look) + self.company_supply(s);
        let (save_grub, save_marrow) = self.ledger.saving;
        let save_grub = save_grub + self.rafts_due();
        // Its make-up, of the classes its buildings train.
        let mut mix = self.mix(s);
        // With supply to spare a regiment of any kind beats none (and what
        // it holds back for could be a long time coming).
        let choosy =
            bank.supply_used as f32 >= CHOOSY_FROM * marshal::supply_ceiling(s, bank) as f32;
        let mut types = [1; 3];
        if choosy {
            for (k, share) in mix.iter_mut().enumerate() {
                types[k] = types_trained(s, look, k);
                if types[k] == 0 {
                    *share = 0.0;
                }
            }
        }
        let all: f32 = mix.iter().sum();
        let mix = mix.map(|w| w / all.max(0.01));
        // A besieger trains at the buildings nearest its front first (its
        // forward camp's), so what it trains has least far to walk.
        let mut mine: Vec<&Mine> = look.mine.iter().filter(|m| m.finished()).collect();
        if let Some(front) = rally.filter(|_| besieger) {
            mine.sort_by(|a, b| a.at().distance(front).total_cmp(&b.at().distance(front)));
        }
        // Anyone else at the one that trains what the army is shortest of:
        // under a level's pace the first to buy took all the leave there
        // was, and it was always the one with the cheapest soldiers.
        if !besieger {
            let total = (tally.by_class.iter().sum::<usize>()).max(1) as f32;
            let need = |m: &Mine| {
                (s.kit.units.iter())
                    .filter(|u| u.fighter && u.unit.tier <= look.tier && !is_breaker(u))
                    .filter(|u| s.world.trains(s.party, m.view.building, u.id))
                    .filter_map(|u| class_of(s, u.id))
                    .map(|k| mix[k] - tally.by_class[k] as f32 / total)
                    .fold(-1.0, f32::max)
            };
            mine.sort_by_cached_key(|m| std::cmp::Reverse((need(m) * 1000.0) as i32));
        }
        for m in mine {
            if self.queued(p, m.view.handle) >= QUEUE {
                continue;
            }
            // What the building trains: in a Siege an attacker's main
            // building trains its faction's siege kit too.
            let options: Vec<&KitUnit> = (s.kit.units.iter())
                .filter(|u| s.world.trains(s.party, m.view.building, u.id))
                .filter(|u| u.fighter && u.unit.tier <= look.tier)
                .collect();
            // A mender for every few fighters comes before the next of those.
            let fighters = tally.by_class.iter().sum::<usize>();
            let mender = if s.plan.weighs_odds && tending < menders::wanted(fighters) {
                (s.kit.units.iter())
                    .filter(|u| s.world.trains(s.party, m.view.building, u.id))
                    .find(|u| u.unit.tier <= look.tier && menders::is_mender(s, u.id))
            } else {
                None
            };
            if options.is_empty() && mender.is_none() {
                continue;
            }
            let fighters = fighters + tally.breakers;
            // A besieger's train is counted by its pieces: artillery it
            // fields besides (the Clans' cannon) breaks no gate.
            let have = if besieger {
                tally.pieces.iter().sum()
            } else {
                tally.breakers
            };
            let want_breaker = have < most && fighters >= per * (have + 1);
            let total = fighters.max(1) as f32;
            let deficit = |u: &&KitUnit| -> f32 {
                // A besieger's pieces: the kind furthest short of its
                // share of the train first, none past that share.
                if let Some(e) = u.unit.engine.filter(|_| besieger) {
                    let (have, want) = (tally.pieces[e.index()], SIEGE_TRAIN[e.index()]);
                    return if want_breaker && have < want {
                        1.0 + (want - have) as f32 / 10.0
                    } else {
                        -1.0
                    };
                }
                if is_breaker(u) {
                    return if want_breaker && !besieger { 1.0 } else { -1.0 };
                }
                let Some(k) = class_of(s, u.id) else {
                    return -1.0;
                };
                mix[k] - tally.by_class[k] as f32 / total
            };
            // The class it is shortest of first, the higher tier first
            // within a class; the first it can pay for (so Grub piling up
            // while Marrow runs short still buys regiments). A besieger
            // trains no piece past its share of the siege train.
            // Nor does anyone a breaker past the few an army needs, or
            // more of one class or kind than an army wants: a building
            // that trains only one thing filled armies with rams, rocket
            // carts or moths, whatever they were short of. (Rams hurt no
            // regiment, so they are never bought as cheap fighters.)
            let mut options = options;
            options.retain(|u| {
                if is_breaker(u) || besieger && u.unit.engine.is_some() {
                    deficit(u) > 0.0
                } else {
                    !choosy
                        || deficit(u) > -OVER_SHARE
                            && class_of(s, u.id)
                                .is_some_and(|k| !tally.too_many(s, u.id, mix[k] / types[k] as f32))
                }
            });
            options.sort_by(|a, b| {
                deficit(b)
                    .total_cmp(&deficit(a))
                    .then(b.unit.tier.cmp(&a.unit.tier))
            });
            // What is set aside is kept back only from what it costs: a
            // Grub-only regiment doesn't wait on Marrow saved for a tier.
            let paid = |u: &&KitUnit| {
                let (g, m) = (u32::from(u.unit.cost_grub), u32::from(u.unit.cost_marrow));
                (g == 0 || bank.grub >= g + save_grub) && (m == 0 || bank.marrow >= m + save_marrow)
            };
            // A mender waits for no saving: an army that stands is worth
            // more mended than the next tier a little sooner.
            let in_hand = |u: &&KitUnit| {
                bank.grub >= u.unit.cost_grub.into() && bank.marrow >= u.unit.cost_marrow.into()
            };
            let Some(unit) = mender
                .filter(in_hand)
                .or_else(|| options.into_iter().find(paid))
            else {
                continue;
            };
            let (g, mr) = (
                u32::from(unit.unit.cost_grub),
                u32::from(unit.unit.cost_marrow),
            );
            // A besieger keeps room in its supply for the pieces its train
            // is short of while it may train one (one for every few
            // fighters): with its supply full of fighters it could never
            // replace a lost ram, and its walls would never come down.
            let room = if besieger && want_breaker && unit.unit.engine.is_none() {
                train_room(s, look.tier, &tally.pieces)
            } else {
                0
            };
            if bank.supply_used + u32::from(unit.unit.supply) + room > bank.supply_cap {
                if room > 0 {
                    continue;
                }
                return;
            }
            // As big an army as its level fields for now.
            if !self.may_levy(s, unit.unit.supply) {
                return;
            }
            if s.world.can_train(s.party, m.view.handle, unit.id).is_err() {
                continue;
            }
            if !clicks.give(
                s.now,
                Command::Train {
                    structure: m.view.handle,
                    unit: unit.id,
                },
            ) {
                return;
            }
            self.leave.spend(unit.unit.supply.into());
            bank.grub -= g;
            bank.marrow -= mr;
            bank.supply_used += u32::from(unit.unit.supply);
            if mender.is_some_and(|u| u.id == unit.id) {
                tending += 1;
            }
            tally.count(s, unit.id);
            self.busy.push((m.view.handle, Some(unit.id), s.now));
        }
    }

    /// Whether its level's pace lets it train a regiment of `supply` now
    /// (see [`super::pace`]).
    fn may_levy(&self, s: &Sense, supply: u8) -> bool {
        s.plan.pace.levy.is_none() || self.leave.allows(supply.into())
    }

    /// Whether it must build up its army before anything else: for a level
    /// that weighs the odds, while its army is smaller than what an enemy
    /// could have by now, or would lose to an enemy army it knows of.
    fn must_arm(&self, s: &Sense, look: &Look) -> bool {
        // (Nor is a level that has trained all its pace allows short of an
        // army: it grows meanwhile.)
        if !s.plan.weighs_odds || !self.may_levy(s, LEVY_LEAST) {
            return false;
        }
        // Before a timing push it arms for it.
        let pushing_soon = s.push_phase() == sovereign::PushPhase::Arming;
        // At the supply limit (a Siege's own cap) there is nothing more to
        // arm with.
        if s.world
            .bank(s.party)
            .is_some_and(|b| b.supply_used + ARMED_SLACK >= marshal::supply_ceiling(s, b))
        {
            return false;
        }
        if pushing_soon {
            return true;
        }
        let minutes = s.now as f32 / (60 * TICKS_PER_SECOND) as f32;
        let supply = s.kit.supply_of(look.army.iter().copied());
        if supply < (ARMY_PER_MINUTE * minutes).min(ARMY_FLOOR) {
            return true;
        }
        let ours = look.army.iter().copied();
        spymaster::enemies(s)
            .into_iter()
            .any(|o| spymaster::odds(s, ours.clone(), spymaster::army_of(s, o)) < OUTMATCHED)
    }

    /// The army make-up it aims for: [`MIX`], or for a level that
    /// counters, shifted towards what beats the enemy armies it has seen:
    /// spears and line against riders, riders against archers, archers
    /// against a line.
    fn mix(&self, s: &Sense) -> [f32; 3] {
        if !s.plan.counters {
            return MIX;
        }
        let [line, shock, ranged] = spymaster::classes(s, spymaster::enemy_army(s));
        if line + shock + ranged == 0.0 {
            return MIX;
        }
        // What beats each of theirs: line beats shock, shock beats ranged,
        // ranged beats line.
        let want = [
            MIX[0] + COUNTER_SHIFT * shock,
            MIX[1] + COUNTER_SHIFT * ranged,
            MIX[2] + COUNTER_SHIFT * line,
        ];
        let all: f32 = want.iter().sum();
        want.map(|w| w / all)
    }

    /// Point every production building's rally at `at`.
    fn rally(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look, at: Vec2) {
        self.rallied
            .retain(|(h, _)| look.mine.iter().any(|m| m.view.handle == *h));
        for m in look.mine.iter().filter(|m| m.finished()) {
            if !trains_fighters(s, m.view.building) {
                continue;
            }
            let k = self.rallied.iter().position(|(h, _)| *h == m.view.handle);
            if k.is_some_and(|k| self.rallied[k].1.distance(at) < 4.0) {
                continue;
            }
            if !clicks.give(
                s.now,
                Command::Rally {
                    structure: m.view.handle,
                    at: to_fx_vec(at),
                },
            ) {
                return;
            }
            match k {
                Some(k) => self.rallied[k].1 = at,
                None => self.rallied.push((m.view.handle, at)),
            }
        }
    }
}

/// How big its economy is, in workers: those it has, or for the Choir,
/// whose workers only build, the workers its tuned nodes stand for.
fn working(s: &Sense, look: &Look) -> usize {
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

fn grew_from(s: &Sense, building: BuildingId, of: BuildingId) -> bool {
    s.world
        .structures()
        .is_some_and(|t| t.grew_from(building, of))
}

/// Whether building type `b` trains any fighters.
fn trains_fighters(s: &Sense, b: BuildingId) -> bool {
    s.kit.trained_at(s.world, b).any(|u| u.fighter)
}

/// The supply a besieger's siege train still needs, given the `pieces`
/// of each kind it has (see [`SIEGE_TRAIN`]): what it can train at `tier`.
fn train_room(s: &Sense, tier: u8, pieces: &[usize; 3]) -> u32 {
    (SIEGE_TRAIN.iter().zip(pieces).enumerate())
        .map(|(e, (&want, &have))| {
            let supply = (s.kit.units.iter())
                .filter(|u| u.fighter && u.unit.tier <= tier)
                .filter(|u| u.unit.engine.is_some_and(|k| k.index() == e))
                .map(|u| u32::from(u.unit.supply))
                .max()
                .unwrap_or(0);
            want.saturating_sub(have) as u32 * supply
        })
        .sum()
}

/// The army it has and has queued, in regiments.
#[derive(Default)]
struct Tally {
    /// Its fighters by class: line, shock, ranged.
    by_class: [usize; 3],
    /// Its siege engines and artillery.
    breakers: usize,
    /// A Siege's attacker brings a siege train of the kit's pieces, by
    /// kind: rams, towers, wall-breakers (docs/48, "The siege kit").
    pieces: [usize; 3],
    /// How many of each unit.
    kinds: Vec<(UnitId, usize)>,
}

impl Tally {
    fn count(&mut self, s: &Sense, u: UnitId) {
        let Some(k) = s.kit.unit(u).filter(|k| k.fighter) else {
            return;
        };
        if let Some(e) = k.unit.engine {
            self.pieces[e.index()] += 1;
        }
        if is_breaker(k) {
            self.breakers += 1;
        } else if let Some(class) = class_of(s, u) {
            self.by_class[class] += 1;
        }
        match self.kinds.iter_mut().find(|(kind, _)| *kind == u) {
            Some((_, n)) => *n += 1,
            None => self.kinds.push((u, 1)),
        }
    }

    /// Whether unit `u` is as much of the army as one kind should be:
    /// [`MOST_OF_A_KIND`], or a bit over the `share` its class leaves each
    /// of its kinds where that is more, else an army with one kind of
    /// archer to train stops short. (The line may be all of a kind.)
    fn too_many(&self, s: &Sense, u: UnitId, share: f32) -> bool {
        let have = (self.kinds.iter()).find(|k| k.0 == u).map_or(0, |k| k.1);
        class_of(s, u) != Some(class_slot(Class::Line))
            && have as f32
                >= MOST_OF_A_KIND.max(share + OVER_SHARE)
                    * self.by_class.iter().sum::<usize>() as f32
    }
}

/// The class slot of unit `u` (see [`class_slot`]).
fn class_of(s: &Sense, u: UnitId) -> Option<usize> {
    (s.view.units.get(usize::from(u))).map(|info| class_slot(info.class))
}

/// How many kinds of fighter of class slot `k`, breakers aside, its
/// buildings train.
fn types_trained(s: &Sense, look: &Look, k: usize) -> usize {
    (s.kit.units.iter())
        .filter(|u| u.fighter && u.unit.tier <= look.tier && !is_breaker(u))
        .filter(|u| class_of(s, u.id) == Some(k))
        .filter(|u| {
            (look.mine.iter())
                .any(|m| m.finished() && s.world.trains(s.party, m.view.building, u.id))
        })
        .count()
}

/// A siege engine or artillery: what knocks buildings down.
fn is_breaker(u: &KitUnit) -> bool {
    matches!(
        u.unit.breaker,
        gc_sim::structures::Breaker::Siege | gc_sim::structures::Breaker::Artillery
    )
}

pub(super) fn class_slot(c: Class) -> usize {
    match c {
        Class::Line => 0,
        Class::Shock => 1,
        Class::Ranged => 2,
    }
}

/// Whether an open Bloodseep with Grub left is served by no hall of its
/// own and has no enemy seen within 20 tiles: worth a hall at once.
fn free_bloodseep(s: &Sense, look: &Look) -> bool {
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
fn running_out(look: &Look) -> bool {
    let grub = (look.served.iter()).filter(|n| n.1 == Resource::Grub);
    let (n, left) = grub.fold((0, 0), |(n, left), g| (n + 1, left + g.3));
    left < LOW * n || n < 2
}

/// Whether its army is smaller than its level ever means to have (see
/// [`super::pace::Pace::least_army`]).
fn in_danger(s: &Sense, look: &Look) -> bool {
    let least = s.plan.pace.least_army(s.now);
    least > 0.0 && s.kit.supply_of(look.army.iter().copied()) < least
}
