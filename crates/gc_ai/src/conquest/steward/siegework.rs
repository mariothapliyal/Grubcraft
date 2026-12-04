//! The Steward in a Siege (docs/48): the war chest pays every few seconds,
//! so nothing is gathered, traded or hired. It keeps a few workers to build
//! production and mend works, arms until its supply is full, and mends
//! walls, gates and towers the enemy has knocked about: its own, and as a
//! defender those of the side it holds the fortress with.

use gc_sim::structures::{GATE, LINE, Role};
use gc_sim::{Command, PlayerId};

use super::{Clicks, Look, Steward};
use crate::conquest::Sense;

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
    let siege = s.world.siege_view()?;
    Some(on(siege.attackers, s.party))
}

fn on(mask: u8, p: PlayerId) -> bool {
    mask.checked_shr(u32::from(p)).is_some_and(|m| m & 1 == 1)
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
        let defender = on(siege.defenders, s.party);
        let ours = |owner: PlayerId| owner == s.party || defender && on(siege.defenders, owner);
        let mending = |h| {
            look.workers
                .iter()
                .filter(|w| s.world.building_target(w.handle) == Some(h))
                .count()
        };
        let mut menders: usize = (structures.iter())
            .filter(|v| ours(v.owner) && v.built_percent >= 100)
            .map(|v| mending(v.handle))
            .sum();
        // The most knocked about first.
        let mut hurt: Vec<_> = (structures.iter())
            .filter(|v| ours(v.owner) && v.built_percent >= 100 && v.max_hp > 0)
            .filter(|v| u64::from(v.hp) * 100 < u64::from(v.max_hp) * u64::from(MEND_BELOW))
            .filter(|v| {
                table.get(usize::from(v.building)).is_some_and(|b| {
                    b.flags & (LINE | GATE) != 0 || matches!(b.role, Role::Defence | Role::Main)
                })
            })
            .filter(|v| !self.is_busy(v.handle) && mending(v.handle) == 0)
            .collect();
        hurt.sort_by_key(|v| u64::from(v.hp) * 1000 / u64::from(v.max_hp));
        for v in hurt {
            if menders >= MENDERS {
                return;
            }
            let at = glam::Vec2::new(
                v.tile.0 as f32 + f32::from(v.width) / 2.0,
                v.tile.1 as f32 + f32::from(v.depth) / 2.0,
            );
            let Some(w) = self.builder(s, look, at) else {
                return;
            };
            if clicks.give(
                s.now,
                Command::Construct {
                    regiment: w,
                    structure: v.handle,
                },
            ) {
                self.sent.push((w, s.now));
                self.busy.push((v.handle, None, s.now));
                menders += 1;
            }
        }
    }
}
