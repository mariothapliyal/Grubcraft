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
//! - **Hermit's hollow** (only with Titan Events, stage 4). A player whose
//!   standing regiment is within [`TAKE_TILES`] of it, while a Tremor is to
//!   come, pays [`HERMIT_GRUB`] (if they have it) and is told where the
//!   next one opens, [`crate::titan::FORETELL_SECS`] before anyone's
//!   beacon ([`crate::World::foretold`]): once a Tremor, again after it.

use alloc::vec::Vec;
use gc_fixed::FxVec2;

use crate::camps::CampSetup;
use crate::events::Event;
use crate::generals::near;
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
/// The band a lost caravan stands in: fighting nobody (the first past the
/// hamlets' bands, 1 to [`crate::hamlets::MAX_HAMLETS`]; companies take
/// those after it).
pub const CARAVAN_BAND: u8 = crate::hamlets::MAX_HAMLETS as u8 + 1;
/// What a hermit asks for the next Tremor's place, in Grub.
pub const HERMIT_GRUB: u32 = 50;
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
    Hermit,
}

impl SiteKind {
    pub const ALL: [SiteKind; 5] = [
        SiteKind::Waystation,
        SiteKind::Caravan,
        SiteKind::Scar,
        SiteKind::Barrow,
        SiteKind::Hermit,
    ];
}

/// A site as the map and the match seed give it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiteSetup {
    pub at: FxVec2,
    pub kind: SiteKind,
    /// The creep camp at it (a caravan's attackers, a barrow's guard), by
    /// number in [`crate::conquest::ConquestSetup::camps`]; in play (in
    /// [`crate::World::sites`]), by number in [`crate::World::camps`], none
    /// if that camp found no room.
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
    /// The tick a seen caravan leaves (none before anyone sees it).
    pub leaves: Option<u32>,
}

impl Site {
    /// Whether player `p` has found it.
    pub fn seen_by(&self, p: PlayerId) -> bool {
        self.seen >> p & 1 == 1
    }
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
            h.u32(s.leaves.unwrap_or(0));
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
    /// `camps` are the match's camp setups, which the sites' camps number.
    pub(crate) fn lay_out_sites(&mut self, setups: &[SiteSetup], camps: &[CampSetup]) {
        if setups.is_empty() || !self.stances.is_world(GRUBFOLK) {
            return;
        }
        self.sites.list = (setups.iter().take(MAX_SITES))
            .map(|&setup| Site {
                setup: SiteSetup {
                    // A camp left out for want of room moves those after it
                    // down: find it among those laid out.
                    camp: (setup.camp)
                        .and_then(|c| camps.get(usize::from(c)))
                        .and_then(|c| self.camps.list.iter().position(|l| l.setup == *c))
                        .map(|i| i as u16),
                    ..setup
                },
                seen: 0,
                taken: None,
                caravan: None,
                leaves: None,
            })
            .collect();
        self.sites.told = Vec::with_capacity(MAX_SITES);
        for k in 0..self.sites.list.len() {
            let s = self.sites.list[k].setup;
            let (SiteKind::Caravan, Some(unit)) = (s.kind, s.caravan) else {
                continue;
            };
            let raised = crate::hamlets::raise(
                &mut self.regiments,
                &self.units,
                &self.nav,
                unit,
                s.at,
                CARAVAN_BAND,
            );
            let Some((h, _)) = raised else {
                continue;
            };
            self.vision.start(
                &self.regiments,
                &self.units,
                &self.terrain,
                h.index as usize,
            );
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
            let at = self.sites.list[k].setup.at;
            // First sight: one pass for every player yet to find it.
            let unseen = players & !self.sites.list[k].seen;
            if unseen != 0 {
                let regs = &self.regiments;
                let met = (0..regs.alive.len())
                    .filter(|&r| {
                        regs.alive[r]
                            && unseen >> regs.owner[r] & 1 == 1
                            && near(regs.position[r], at, MEET_TILES)
                    })
                    .fold(0u8, |m, r| m | 1 << regs.owner[r]);
                self.sites.list[k].seen |= met;
                for p in (0..MAX_PARTIES as PlayerId).filter(|&p| met >> p & 1 == 1) {
                    self.events.hamlet(Event::FirstSight {
                        player: p,
                        site: k as u16,
                        at,
                    });
                }
            }
            let s = self.sites.list[k];
            // (A hermit is never taken: it tells each side once a Tremor.)
            if s.taken.is_some() {
                continue;
            }
            let taker = || nearest_player(&self.regiments, at, TAKE_TILES, players);
            match s.setup.kind {
                SiteKind::Waystation => {
                    let Some(p) = taker() else { continue };
                    self.sites.list[k].taken = Some(p);
                    if let Some(c) = &mut self.conquest {
                        c.economy.refund(p, CACHE.0, CACHE.1);
                    }
                    self.events.hamlet(Event::CacheTaken { player: p, at });
                }
                SiteKind::Scar => {
                    let Some(p) = taker() else { continue };
                    self.sites.list[k].taken = Some(p);
                    self.events.hamlet(Event::ScarClaimed { player: p, at });
                }
                SiteKind::Caravan => self.tend_caravan(k),
                SiteKind::Hermit => self.tend_hermit(at, players),
                SiteKind::Barrow => {}
            }
        }
    }

    /// A hermit's second: each of `players` standing by and not yet told
    /// pays and is told where the next Tremor opens.
    fn tend_hermit(&mut self, at: FxVec2, players: u8) {
        let untold = players & !self.titan.foretold;
        // Nothing to sell once the beacon shows the place to everyone.
        if untold == 0 || self.titan.next_tremor().is_none() || self.beacon_at(self.tick).is_some()
        {
            return;
        }
        let regs = &self.regiments;
        let by = (0..regs.alive.len())
            .filter(|&r| regs.fit(r))
            .filter(|&r| untold >> regs.owner[r] & 1 == 1 && near(regs.position[r], at, TAKE_TILES))
            .fold(0u8, |m, r| m | 1 << regs.owner[r]);
        for p in (0..MAX_PARTIES as PlayerId).filter(|&p| by >> p & 1 == 1) {
            let paid = (self.conquest.as_mut()).is_some_and(|c| c.economy.spend(p, HERMIT_GRUB, 0));
            if paid {
                self.titan.tell(p);
                self.events.hamlet(Event::HermitTold { player: p, at });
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
        match s.leaves {
            None if s.seen != 0 => {
                self.sites.list[k].leaves = Some(self.tick + CARAVAN_SECS * TICKS_PER_SECOND);
            }
            Some(t) if self.tick >= t => {
                self.caravan_leaves(k, None);
                self.events.hamlet(Event::CaravanGone { at });
            }
            _ => {}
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
        self.hamlets.ledger.remember_all(p, deed);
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
