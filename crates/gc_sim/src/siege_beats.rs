//! A Siege's story beats (docs/48, "Story beats"), seeded and lockstep-safe
//! as the rest of the Siege is:
//!
//! - **A beacon** ([`BeaconSetup`]): while a defender holds its holding,
//!   any defender may light it once ([`crate::Command::LightBeacon`]).
//!   [`BeaconSetup::delay_ticks`] later, and not before the day's hour if
//!   the map sets one, that defender's relief army ([`ReliefSetup`]) comes
//!   in at the map's edge and marches the beacon's road, fighting what it
//!   meets. The sim raises it, so no player command crosses the network.
//! - **A hidden way** ([`WaySetup`]): its tiles are shut to everyone when
//!   the match is made, and open for good once the attackers have held the
//!   hut beside it ([`HoldingKind::Hut`]) for [`HUT_HOLD_SECS`] after
//!   taking it.
//! - **A dam that is a holding** ([`HoldingKind::Dam`]): the map's dam is
//!   laid finished, and whoever holds the holding by it, and nobody else,
//!   works its spillway.

use alloc::vec::Vec;
use gc_fixed::{Angle, Fx, FxVec2};

use crate::events::Event;
use crate::orders::Step;
use crate::siege::{
    Beacon, BeaconSetup, HUT_HOLD_SECS, HoldingKind, MAX_DAMS, ReliefSetup, Siege, SiegeSetup, Way,
    WaySetup,
};
use crate::{Command, PlayerCommand, PlayerId, TICKS_PER_SECOND, World};

/// Relief regiments come in this many tiles apart.
const RELIEF_SPACING: i32 = 4;
/// And at most this far from where the map brings them in, tiles.
const RELIEF_REACH: i32 = 16;

impl World {
    /// Lay the Siege's beats when the match is made: the map's dams
    /// finished (and each dam holding told where its dam is), and its
    /// hidden ways shut.
    pub(crate) fn lay_beats(&mut self, setup: &SiegeSetup, siege: &mut Siege) {
        for (k, d) in setup.dams.iter().take(MAX_DAMS).enumerate() {
            let at = self.lay_finished_dam(d);
            let ours = HoldingKind::Dam { dam: k as u8 };
            for h in siege.holdings.iter_mut().filter(|h| h.kind == ours) {
                h.dam_at = at;
            }
        }
        let shut: Vec<[i32; 4]> = (siege.ways.iter()).flat_map(|w| w.setup.boxes()).collect();
        if !shut.is_empty() {
            self.nav.set_flooded_all(&shut, true, &self.regiments);
        }
    }

    /// The Siege's beacons (empty outside one).
    pub fn siege_beacons(&self) -> &[Beacon] {
        self.siege.as_ref().map_or(&[], |s| &s.beacons)
    }

    /// The Siege's hidden ways (empty outside one).
    pub fn siege_ways(&self) -> &[Way] {
        self.siege.as_ref().map_or(&[], |s| &s.ways)
    }

    /// Whether `player` may light beacon `beacon` now: a defender, while a
    /// defender holds it, once.
    pub fn may_light(&self, player: PlayerId, beacon: usize) -> bool {
        let Some(siege) = &self.siege else {
            return false;
        };
        let Some(b) = siege.beacons.get(beacon) else {
            return false;
        };
        let held = (siege.holdings.get(usize::from(b.setup.holding)))
            .and_then(|h| h.holder)
            .is_some_and(|p| siege.defends(p));
        siege.defends(player) && held && b.lit.is_none() && !self.deploying()
    }

    /// [`Command::LightBeacon`]: `player` lights beacon `beacon`, and its
    /// relief army is on its way to them.
    pub(crate) fn light_beacon(&mut self, player: PlayerId, beacon: u8) -> bool {
        let k = usize::from(beacon);
        if !self.may_light(player, k) {
            return false;
        }
        let Some(b) = self.siege.as_ref().map(|s| s.beacons[k].setup) else {
            return false;
        };
        let due = self.tick.saturating_add(b.delay_ticks.max(1));
        let comes = b
            .hour
            .map_or(due, |hour| self.sky.not_before_hour(due, hour));
        if let Some(siege) = &mut self.siege {
            siege.beacons[k].lit = Some((player, comes));
        }
        self.events.hamlet(Event::BeaconLit {
            beacon,
            by: player,
            comes,
        });
        true
    }

    /// The beats' second: hidden ways whose huts the attackers have held
    /// long enough open, and relief armies whose time has come come.
    pub(crate) fn tend_beats(&mut self) {
        let Some(siege) = &mut self.siege else {
            return;
        };
        let held_long = HUT_HOLD_SECS * TICKS_PER_SECOND;
        let mut found = Vec::new();
        for h in &siege.holdings {
            let HoldingKind::Hut { way } = h.kind else {
                continue;
            };
            let ours = h.holder.is_some_and(|p| siege.attacks(p));
            if let Some(w) = siege.ways.get_mut(usize::from(way))
                && ours
                && !w.open
                && self.tick.saturating_sub(h.since) >= held_long
            {
                w.open = true;
                found.push((way, w.setup));
            }
        }
        let due: Vec<usize> = (0..siege.beacons.len())
            .filter(|&k| {
                let b = &siege.beacons[k];
                !b.came && b.lit.is_some_and(|(_, at)| at <= self.tick)
            })
            .collect();
        for &k in &due {
            siege.beacons[k].came = true;
        }
        for (way, w) in found {
            self.open_way(way, &w);
        }
        for k in due {
            self.bring_relief(k);
        }
    }

    /// Hidden way `way` is found: its tiles open to everyone.
    fn open_way(&mut self, way: u8, w: &WaySetup) {
        self.nav.set_flooded_all(&w.boxes(), false, &self.regiments);
        self.events.hamlet(Event::WayFound { way });
    }

    /// Beacon `k`'s relief army comes: the regiments of whoever lit it are
    /// raised where the map brings them in and set marching its road.
    fn bring_relief(&mut self, k: usize) {
        let Some(siege) = &self.siege else { return };
        let b = siege.beacons[k];
        let Some((owner, _)) = b.lit else { return };
        // A defender put out of the match gets no army.
        if self.judge.throne().is_some_and(|t| t.is_out(owner)) {
            return;
        }
        let army: Vec<ReliefSetup> = (siege.relief.iter())
            .filter(|r| usize::from(r.beacon) == k && r.owner == owner)
            .copied()
            .collect();
        let road = road_of(&b.setup, siege);
        let first = road.first().copied().unwrap_or(b.setup.from);
        let facing = Angle::of_vec(first - b.setup.from);
        let spots = self.relief_spots(owner, b.setup.from, army.len());
        let mut came = 0u8;
        for (r, at) in army.iter().zip(spots) {
            if let Some(h) = self.spawn_regiment(owner, r.unit, at, facing) {
                came += 1;
                self.march_road(owner, h, &road);
            }
        }
        self.events.hamlet(Event::ReliefCame {
            beacon: k as u8,
            owner,
            regiments: came,
        });
    }

    /// Up to `n` places a relief regiment of `owner`'s can stand near
    /// `from`, [`RELIEF_SPACING`] apart, nearest first.
    fn relief_spots(&self, owner: PlayerId, from: FxVec2, n: usize) -> Vec<FxVec2> {
        let steps = RELIEF_REACH / RELIEF_SPACING;
        let mut near: Vec<(i32, i32)> = (-steps..=steps)
            .flat_map(|y| (-steps..=steps).map(move |x| (x, y)))
            .collect();
        near.sort_by_key(|&(x, y)| (x * x + y * y, y, x));
        (near.into_iter())
            .map(|(x, y)| from + FxVec2::from_ints(x * RELIEF_SPACING, y * RELIEF_SPACING))
            .filter(|&p| self.nav.standable(owner, p))
            .take(n)
            .collect()
    }

    /// Set relief regiment `h` marching `road`, an attack-move a leg.
    fn march_road(&mut self, owner: PlayerId, h: crate::RegimentHandle, road: &[FxVec2]) {
        let Some((&first, rest)) = road.split_first() else {
            return;
        };
        let order = |command| PlayerCommand {
            player: owner,
            command,
        };
        self.apply(&order(Command::AttackMove {
            regiment: h,
            target: first,
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            brigade: 0,
        }));
        for &target in rest.iter().take(crate::orders::QUEUE_LEN) {
            let step = Step::Move {
                target,
                facing: None,
                files: 0,
                pace: Fx::ZERO,
                hunt: true,
                brigade: 0,
            };
            self.apply(&order(Command::Then { regiment: h, step }));
        }
    }

    /// In a Siege, who works the spillway of the dam the rivers keep at
    /// `at`, if a holding is by it: its holder (`Some(None)` while nobody
    /// holds it). `None` for a dam no holding is by.
    pub(crate) fn dam_holder(&self, at: (i32, i32)) -> Option<Option<PlayerId>> {
        let siege = self.siege.as_ref()?;
        (siege.holdings.iter())
            .find(|h| h.dam_at == Some(at))
            .map(|h| h.holder)
    }
}

/// A beacon's road: its written points, or straight to its holding.
fn road_of(b: &BeaconSetup, siege: &Siege) -> Vec<FxVec2> {
    let written = &b.road[..usize::from(b.road_len).min(b.road.len())];
    if !written.is_empty() {
        return written.to_vec();
    }
    (siege.holdings.get(usize::from(b.holding)))
        .map(|h| alloc::vec![h.at])
        .unwrap_or_default()
}
