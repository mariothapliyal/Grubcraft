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
mod building;
mod caravans;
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
mod growing;
mod heroes;
mod meters;
mod moatwork;
mod powers;
mod ransom;
mod riverwork;
mod shelter;
pub(super) mod siegework;
mod study;
mod training;
mod wallwork;
mod watch;
mod workers;

use gc_sim::structures::{Role, StructureHandle};
use gc_sim::{BuildingId, RegimentHandle, Resource, TICKS_PER_SECOND, TradePost, UnitId};
use glam::Vec2;

use super::Sense;
use super::beat::Beat;
use super::kit::EconomyStyle;
use super::{guarded_posts, marshal, pace};
use crate::orders::Hands as Clicks;
use crate::perception::{Seen, v2};

pub(super) use training::class_slot;
use training::trains_fighters;
use workers::{Mine, in_danger};

/// Ticks between looks.
const THINK_TICKS: u32 = TICKS_PER_SECOND / 2;
/// A node is served by a drop-off within this many tiles of it.
const SERVE: f32 = 22.0;
/// A seep this near a creep camp not yet cleared (tiles) is not built by:
/// the camp guards its ground and a little more.
const GUARDED: f32 = gc_sim::camps::GUARD_TILES as f32 + 4.0;
/// Ticks a lay may take to show on the field before it is tried again.
const LAY_TICKS: u32 = 3 * TICKS_PER_SECOND;
/// Ticks a worker sent somewhere is left alone before it counts as idle.
const SENT_TICKS: u32 = 2 * TICKS_PER_SECOND;
/// The longest an opening's building still to go up comes before arming.
const OPENING_HOLD: u32 = 120 * TICKS_PER_SECOND;
/// Regiments queued per production building.
const QUEUE: usize = 2;
/// One siege or artillery regiment per this many fighters, at most
/// [`training::MAX_BREAKERS`].
const PER_BREAKER: usize = 6;
/// A node with less than this left counts as running out.
const LOW: u32 = 1_500;
/// Supply short of the limit at which it stops arming: it is as armed as
/// it can be.
const ARMED_SLACK: u32 = 8;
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
}

fn grew_from(s: &Sense, building: BuildingId, of: BuildingId) -> bool {
    s.world
        .structures()
        .is_some_and(|t| t.grew_from(building, of))
}
