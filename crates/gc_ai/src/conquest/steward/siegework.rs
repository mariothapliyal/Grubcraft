//! The Steward in a Siege (docs/48): the war chest pays every few seconds,
//! so nothing is gathered, traded or hired. It keeps a few workers to build
//! production and mend works, arms until its supply is full, and mends
//! walls, gates and towers the enemy has knocked about: its own, and as a
//! defender those of the side it holds the fortress with.

use gc_sim::structures::{GATE, LINE, Role, StructureHandle};
use gc_sim::{Command, PlayerId};

use super::{Clicks, Look, Steward};
use crate::conquest::Sense;
use crate::perception::v2;

/// Production buildings it keeps to spend the war chest.
pub(super) const PRODUCERS: usize = 5;
/// Workers it keeps: defenders more, to mend the fortress.
const ATTACKER_WORKERS: usize = 5;
const DEFENDER_WORKERS: usize = 9;
/// A work below this share of its hit points, percent, is mended.
const MEND_BELOW: u32 = 80;
/// At most this many workers mending at once.
const MENDERS: usize = 4;
/// Supply left free when it counts itself armed.
const ARMED_SLACK: u32 = 4;

/// In a Siege, whether its side attacks.
pub(super) fn side(s: &Sense) -> Option<bool> {
    Some(s.world.siege_view()?.attacks(s.party))
}

pub(super) fn workers(attacker: bool) -> usize {
    if attacker {
        ATTACKER_WORKERS
    } else {
        DEFENDER_WORKERS
    }
}

/// Whether it still has supply to arm with.
pub(super) fn arming(s: &Sense) -> bool {
    s.world
        .bank(s.party)
        .is_some_and(|b| b.supply_used + ARMED_SLACK < b.supply_cap)
}

impl Steward {
    /// Send free workers to mend damaged walls, gates and towers: its own,
    /// and a defender's allies' too (the defenders share their works).
    pub(super) fn mend_works(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let Some(siege) = s.world.siege_view() else {
            return;
        };
        let Some(structures) = s.world.structures() else {
            return;
        };
        // A worker used up by what it starts can't mend.
        if s.kit.worker().is_none_or(|w| w.unit.consumed) {
            return;
        }
        let table = structures.buildings();
        let ours =
            |owner: PlayerId| owner == s.party || siege.defends(s.party) && siege.defends(owner);
        let mends_works = |b: u16| {
            table.get(usize::from(b)).is_some_and(|b| {
                b.flags & (LINE | GATE) != 0 || matches!(b.role, Role::Defence | Role::Main)
            })
        };
        // What its workers are building or mending now.
        let targets: Vec<StructureHandle> = (look.workers.iter())
            .filter_map(|w| s.world.building_target(w.handle))
            .collect();
        let mut menders = 0;
        let mut hurt = Vec::new();
        for v in structures
            .iter()
            .filter(|v| ours(v.owner) && v.built_percent >= 100)
        {
            let on_it = targets.iter().filter(|&&h| h == v.handle).count();
            menders += on_it;
            let knocked = u64::from(v.hp) * 100 < u64::from(v.max_hp) * u64::from(MEND_BELOW);
            if knocked && on_it == 0 && mends_works(v.building) && !self.mending(v.handle) {
                hurt.push(v);
            }
        }
        // The most knocked about first.
        hurt.sort_by_key(|v| u64::from(v.hp) * 1000 / u64::from(v.max_hp.max(1)));
        for v in hurt.into_iter().take(MENDERS.saturating_sub(menders)) {
            let Some(w) = self.builder(s, look, v2(v.centre())) else {
                return;
            };
            let order = Command::Construct {
                regiment: w,
                structure: v.handle,
            };
            if clicks.give(s.now, order) {
                // Not in `busy`, which reads an order on a finished
                // building as an upgrade.
                self.sent.push((w, s.now));
                self.mends.push((v.handle, s.now));
            }
        }
    }

    /// As a defender, light a beacon its side holds once the attackers
    /// press: they hold ground of the Siege's, or are taking the beacon's.
    pub(super) fn light_beacons(&mut self, s: &Sense, clicks: &mut Clicks) {
        let Some(siege) = s.world.siege_view() else {
            return;
        };
        if !siege.defends(s.party) {
            return;
        }
        let holdings = s.world.holdings();
        let pressed = |at: usize| {
            holdings
                .iter()
                .any(|h| h.kind.is_ground() && h.holder.is_some_and(|p| siege.attacks(p)))
                || holdings
                    .get(at)
                    .and_then(|h| h.taking)
                    .is_some_and(|(p, _)| siege.attacks(p))
        };
        for (k, b) in s.world.siege_beacons().iter().enumerate() {
            if s.world.may_light(s.party, k) && pressed(usize::from(b.setup.holding)) {
                let order = Command::LightBeacon { beacon: k as u8 };
                clicks.give(s.now, order);
                return;
            }
        }
    }

    /// Whether a mending order to building `h` is still on its way.
    fn mending(&self, h: StructureHandle) -> bool {
        self.mends.iter().any(|m| m.0 == h)
    }
}
