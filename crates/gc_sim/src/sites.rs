//! Frontier sites (docs/47 stage 3, docs/19 "Frontier sites"): places in
//! the fog on a Conquest map that reward whoever goes looking. Each of
//! the map's frontier slots holds one, picked by the match seed (see
//! `gc_game`'s setup): it is a world rule, with no mind of its own.
//!
//! - **First sight.** A player's regiment coming within
//!   [`crate::hamlets::MEET_TILES`] of a site has found it
//!   ([`Event::FirstSight`]), as hamlets are met.
//! - **Ruined waystation.** The first regiment within [`TAKE_TILES`] takes
//!   its cache, [`CACHE`].
//! - **Titan scar.** The first regiment within [`TAKE_TILES`] claims it: its
//!   owner's side sees round it for the rest of the match, as a rumour
//!   lets it (a watch post, dark or not).
//! - **Lost caravan.** A Grubfolk caravan beset by a creep camp, gone
//!   [`CARAVAN_SECS`] after anyone first sees it. Clear the camp and it is
//!   rescued: the clearer gets [`RESCUE_GRUB`] and every hamlet hears of
//!   it ([`Deed::Rescued`]). Rob it ([`crate::Command::Rob`], a regiment
//!   within [`crate::hamlets::TRADE_TILES`]) for [`ROB`], and every hamlet
//!   hears of that instead ([`Deed::Robbed`]).
//! - **Relic barrow.** A strong creep camp whose prize is always a tier-3
//!   item: the camp's own rules, so the site adds only its first sight.
//!
//! The hermit's hollow waits for Tremors (stage 4).

use alloc::vec::Vec;
use gc_fixed::FxVec2;

use crate::events::Event;
use crate::hamlets::{MEET_TILES, Refused, TRADE_TILES};
use crate::regiments::Regiments;
use crate::relations::Deed;
use crate::{
    GRUBFOLK, MAX_PARTIES, PlayerId, RegimentHandle, StateHasher, TICKS_PER_SECOND, UnitId, World,
};

/// How near a regiment takes a cache or claims a scar, in tiles.
pub const TAKE_TILES: i32 = 4;
/// A waystation's cache: Grub, Marrow.
pub const CACHE: (u32, u32) = (150, 40);
/// What a rescued caravan pays its rescuer, in Grub.
pub const RESCUE_GRUB: u32 = 120;
/// What robbing a caravan takes: Grub, Marrow.
pub const ROB: (u32, u32) = (300, 60);
/// How long a caravan waits once first seen, seconds.
pub const CARAVAN_SECS: u32 = 120;
/// The band a lost caravan stands in: fighting nobody (bands past the
/// hamlets'; companies take those after it).
pub const CARAVAN_BAND: u8 = 16;
/// The most sites a map holds (its frontier slots).
pub const MAX_SITES: usize = 8;

/// What fills a frontier slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SiteKind {
    Waystation,
    Caravan,
    Scar,
    Barrow,
}

impl SiteKind {
    pub const ALL: [SiteKind; 4] = [
        SiteKind::Waystation,
        SiteKind::Caravan,
        SiteKind::Scar,
        SiteKind::Barrow,
    ];
}

/// A site as the map and the match seed give it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiteSetup {
    pub at: FxVec2,
    pub kind: SiteKind,
    /// The creep camp at it (a caravan's attackers, a barrow's guard), by
    /// number in [`crate::conquest::ConquestSetup::camps`].
    pub camp: Option<u16>,
    /// A caravan's unit.
    pub caravan: Option<UnitId>,
}

/// A site in play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    pub setup: SiteSetup,
    /// The players who have found it, a bit each.
    pub seen: u8,
    /// Who took its cache, claimed it, or rescued or robbed its caravan.
    pub taken: Option<PlayerId>,
    /// A lost caravan's regiment, while it waits.
    pub caravan: Option<RegimentHandle>,
    /// The tick a seen caravan leaves; 0 before anyone sees it.
    pub leaves: u32,
}

/// The map's frontier sites.
#[derive(Clone, Debug, Default)]
pub struct Sites {
    pub(crate) list: Vec<Site>,
    /// What commands did this tick, told with the second's events.
    told: Vec<Event>,
}

impl Sites {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn list(&self) -> &[Site] {
        &self.list
    }

    /// The claimed scars' watches: whose and where.
    pub(crate) fn watches(&self) -> impl Iterator<Item = (PlayerId, FxVec2)> + '_ {
        (self.list.iter())
            .filter(|s| s.setup.kind == SiteKind::Scar)
            .filter_map(|s| Some((s.taken?, s.setup.at)))
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if self.list.is_empty() {
            return;
        }
        h.u32(self.list.len() as u32);
        for s in &self.list {
            h.u8(s.setup.kind as u8);
            h.u8(s.seen);
            h.u8(s.taken.unwrap_or(u8::MAX));
            crate::regiments::hash_handle(h, s.caravan);
            h.u32(s.leaves);
        }
    }
}

/// The player whose standing regiment (of one of `players`, a bit each)
/// is nearest `at` within `tiles`, if any.
fn nearest_player(regs: &Regiments, at: FxVec2, tiles: i32, players: u8) -> Option<PlayerId> {
    crate::hamlets::nearest_fighting(regs, at, tiles, |r| players >> regs.owner[r] & 1 == 1)
        .map(|r| regs.owner[r])
}

impl World {
    /// Set the map's frontier sites out, a lost caravan on its spot.
    pub(crate) fn lay_out_sites(&mut self, setups: &[SiteSetup]) {
        if setups.is_empty() || !self.stances.is_world(GRUBFOLK) {
            return;
        }
        self.sites.list = (setups.iter().take(MAX_SITES))
            .map(|&setup| Site {
                setup,
                seen: 0,
                taken: None,
                caravan: None,
                leaves: 0,
            })
            .collect();
        self.sites.told = Vec::with_capacity(MAX_SITES);
        for k in 0..self.sites.list.len() {
            let s = self.sites.list[k].setup;
            let (SiteKind::Caravan, Some(unit)) = (s.kind, s.caravan) else {
                continue;
            };
            let (regs, units, nav) = (&mut self.regiments, &self.units, &self.nav);
            let Some(stats) = units.get(usize::from(unit)) else {
                continue;
            };
            let spots = core::iter::once(s.at).chain(crate::powers::rings_round(s.at, 0));
            let Some(spot) = crate::powers::spot_among(regs, nav, stats, GRUBFOLK, spots) else {
                continue;
            };
            let facing = gc_fixed::Angle::ZERO;
            let Some(h) = regs.spawn(GRUBFOLK, unit, spot, facing, stats) else {
                continue;
            };
            if let Some(i) = regs.resolve(h) {
                regs.band[i] = CARAVAN_BAND;
                self.vision
                    .start(&self.regiments, &self.units, &self.terrain, i);
            }
            self.sites.list[k].caravan = Some(h);
        }
    }

    /// The map's frontier sites.
    pub fn sites(&self) -> &[Site] {
        &self.sites.list
    }

    /// A second goes by at the sites (see the module docs).
    pub(crate) fn tend_sites(&mut self) {
        if self.sites.is_empty() {
            return;
        }
        for e in self.sites.told.drain(..) {
            self.events.hamlet(e);
        }
        if !self.tick.is_multiple_of(TICKS_PER_SECOND) {
            return;
        }
        let players = self.stances.players_mask();
        for k in 0..self.sites.list.len() {
            let s = self.sites.list[k];
            let at = s.setup.at;
            // First sight, each player's.
            for p in 0..MAX_PARTIES as PlayerId {
                let bit = 1u8 << p;
                if players & bit == 0 || s.seen & bit != 0 {
                    continue;
                }
                if nearest_player(&self.regiments, at, MEET_TILES, bit).is_some() {
                    self.sites.list[k].seen |= bit;
                    self.events.hamlet(Event::FirstSight {
                        player: p,
                        site: k as u16,
                        at,
                    });
                }
            }
            let s = self.sites.list[k];
            if s.taken.is_some() {
                continue;
            }
            match s.setup.kind {
                SiteKind::Waystation | SiteKind::Scar => {
                    let Some(p) = nearest_player(&self.regiments, at, TAKE_TILES, players) else {
                        continue;
                    };
                    self.sites.list[k].taken = Some(p);
                    let (event, (grub, marrow)) = match s.setup.kind {
                        SiteKind::Waystation => (Event::CacheTaken { player: p, at }, CACHE),
                        _ => (Event::ScarClaimed { player: p, at }, (0, 0)),
                    };
                    if let Some(c) = &mut self.conquest {
                        c.economy.refund(p, grub, marrow);
                    }
                    self.events.hamlet(event);
                }
                SiteKind::Caravan => self.tend_caravan(k),
                SiteKind::Barrow => {}
            }
        }
    }

    /// A lost caravan's second: rescued once its camp is cleared, gone
    /// once its wait is up.
    fn tend_caravan(&mut self, k: usize) {
        let s = self.sites.list[k];
        let Some(h) = s.caravan else {
            return;
        };
        let at = s.setup.at;
        let rescuer = (s.setup.camp)
            .and_then(|c| self.camps.list.get(usize::from(c)))
            .and_then(|c| c.cleared_by);
        if let Some(p) = rescuer {
            if let Some(c) = &mut self.conquest {
                c.economy.refund(p, RESCUE_GRUB, 0);
            }
            self.hamlets_hear(p, Deed::Rescued);
            self.caravan_leaves(k, Some(p));
            self.events.hamlet(Event::CaravanRescued { player: p, at });
            return;
        }
        if self.regiments.resolve(h).is_none() {
            self.sites.list[k].caravan = None;
            return;
        }
        if s.leaves == 0 && s.seen != 0 {
            self.sites.list[k].leaves = self.tick + CARAVAN_SECS * TICKS_PER_SECOND;
        } else if s.leaves != 0 && self.tick >= s.leaves {
            self.caravan_leaves(k, None);
            self.events.hamlet(Event::CaravanGone { at });
        }
    }

    /// Site `k`'s caravan goes on its way (off the field), settled by `by`.
    fn caravan_leaves(&mut self, k: usize, by: Option<PlayerId>) {
        let site = &mut self.sites.list[k];
        site.taken = by.or(site.taken);
        if let Some(h) = site.caravan.take()
            && let Some(i) = self.regiments.resolve(h)
        {
            self.regiments.vanish_from_fight(i);
            self.regiments.despawn(h);
        }
    }

    /// Every hamlet hears of `p`'s deed.
    fn hamlets_hear(&mut self, p: PlayerId, deed: Deed) {
        for h in 0..self.hamlets.list.len() {
            self.hamlets.ledger.remember(h, p, deed, 1);
        }
    }

    /// What robbing site `k`'s caravan would take for `player`, or why
    /// not: a caravan still there, and one of their standing regiments
    /// within [`TRADE_TILES`] of it.
    pub fn rob_check(&self, player: PlayerId, k: usize) -> Result<(u32, u32), Refused> {
        let s = self.sites.list.get(k).ok_or(Refused::NoHamlet)?;
        let i = (s.caravan)
            .and_then(|h| self.regiments.resolve(h))
            .ok_or(Refused::NoneLeft)?;
        let at = self.regiments.position[i];
        if nearest_player(&self.regiments, at, TRADE_TILES, 1 << player).is_none() {
            return Err(Refused::Absent);
        }
        Ok(ROB)
    }

    /// [`crate::Command::Rob`].
    pub(crate) fn rob(&mut self, player: PlayerId, k: u8) -> bool {
        let k = usize::from(k);
        let Ok((grub, marrow)) = self.rob_check(player, k) else {
            return false;
        };
        if let Some(c) = &mut self.conquest {
            c.economy.refund(player, grub, marrow);
        }
        self.hamlets_hear(player, Deed::Robbed);
        let at = self.sites.list[k].setup.at;
        self.caravan_leaves(k, Some(player));
        self.sites.told.push(Event::CaravanRobbed { player, at });
        true
    }
}
