//! Siege (docs/48-siege.md): a war over one piece of land. One side, the
//! defenders, holds it with the map's walls, gates, towers and forts; the
//! other, the attackers, has come to take it. Siege runs on the Conquest
//! world (buildings, training, tiers, upkeep) with these differences:
//!
//! - **The war chest.** Nobody gathers: every player is paid
//!   [`CHEST_GRUB_PER_MIN`] Grub and [`CHEST_MARROW_PER_MIN`] Marrow a
//!   minute, every [`PAY_SECS`] seconds, the attackers
//!   [`SiegeSetup::attacker_percent`] of that, and every holding pays its
//!   holder [`HOLDING_GRUB_PER_MIN`] and [`HOLDING_MARROW_PER_MIN`] on top.
//!   Grub is cut by upkeep as gathered Grub is.
//! - **Holdings** (the map's objectives) are taken as a Shrine is: a side's
//!   standing regiments within [`TAKE_TILES`] for [`TAKE_SECS`] seconds,
//!   with no hostile regiment as near; regiments up on a walkway don't
//!   count. A holding raises its holder's supply cap by
//!   [`SUPPLY_PER_HOLDING`] (from [`SUPPLY_BASE`] up to [`SUPPLY_MAX`];
//!   housing doesn't count in a Siege). When the attackers take one, every
//!   defending regiment loses [`LOST_GROUND_MORALE`] morale, and the first
//!   time they take one that adds time the clock runs [`ADD_SECS`] longer.
//! - **The last objective.** Attackers holding it (taken, then held) for
//!   [`KEEP_HOLD_SECS`] win ([`Win::Keep`]). A hostile regiment there pauses
//!   the hold rather than starting it again; the defenders retaking it
//!   does start it again.
//! - **The clock.** When it runs out, the defenders win ([`Win::Clock`]).
//!   Annihilation still ends the match either way.
//! - **Works.** The map's fortifications are laid finished, at their hit
//!   points, when the match is made ([`SiegeSetup::works`]), and every
//!   defending player shares them: anyone of the defenders mans their walls,
//!   sets their gates and counts as inside their town.
//! - **No new main buildings,** except an attacker's at a forward camp
//!   (within [`FORWARD_CAMP_TILES`] of a holding it holds); at most
//!   [`TOWER_CAP`] towers laid by each player; no gathering, trade, hamlets,
//!   ransom or execution; and the Concord's permanent raised dead take
//!   [`BOUND_SUPPLY`] supply.
//!
//! Decided once a second, everything reserved when the match is made and
//! hashed.

use alloc::vec::Vec;
use gc_fixed::FxVec2;

use crate::events::Event;
use crate::generals::near;
use crate::hash::StateHasher;
use crate::structures::{BuildingId, Role, footprint_centre};
use crate::verdict::{Verdict, Win};
use crate::{Command, MAX_PARTIES, PlayerCommand, PlayerId, TICKS_PER_SECOND};

/// What every player is paid a minute, before the attackers' share.
pub const CHEST_GRUB_PER_MIN: u32 = 3000;
pub const CHEST_MARROW_PER_MIN: u32 = 600;
/// What each player starts with in store.
pub const START_STORE: (u32, u32) = (5000, 1500);
/// The attackers' share of the chest, in percent of the defenders', unless
/// the map says otherwise.
pub const ATTACKER_PERCENT: u32 = 130;
/// How often the chest pays, seconds.
pub const PAY_SECS: u32 = 5;
/// What each holding pays its holder a minute, on top.
pub const HOLDING_GRUB_PER_MIN: u32 = 200;
pub const HOLDING_MARROW_PER_MIN: u32 = 50;
/// The supply cap in a Siege: where it starts, what each holding held adds,
/// and the most it can be.
pub const SUPPLY_BASE: u32 = 120;
pub const SUPPLY_PER_HOLDING: u32 = 10;
pub const SUPPLY_MAX: u32 = 180;
/// Regiments this near a holding take or contest it, tiles.
pub const TAKE_TILES: i32 = 5;
/// How long a side must stand at a holding to take it, seconds.
pub const TAKE_SECS: u8 = 20;
/// What every defending regiment loses, in whole points, when the attackers
/// take a holding.
pub const LOST_GROUND_MORALE: i16 = 10;
/// How much longer the clock runs the first time the attackers take a
/// holding that adds time, seconds.
pub const ADD_SECS: u32 = 180;
/// How long the attackers must hold the last objective to win, seconds.
pub const KEEP_HOLD_SECS: u32 = 120;
/// An attacker may lay a main building this near a holding it holds.
pub const FORWARD_CAMP_TILES: i32 = 16;
/// The most towers each player may lay in a Siege, beyond the map's own.
pub const TOWER_CAP: u8 = 12;
/// What a permanent regiment that otherwise takes no supply (the Concord's
/// Indentured dead) takes in a Siege.
pub const BOUND_SUPPLY: u32 = 3;
/// The most holdings a map may have.
pub const MAX_HOLDINGS: usize = 16;
/// The most works and wall lines a recording keeps (the sim lays whatever
/// fits its pool).
pub const MAX_WORKS: usize = 2048;
pub const MAX_LINES: usize = 1024;

/// A holding as the map writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldingSetup {
    pub at: FxVec2,
    /// Its act, 1 to 3 (the story's order; any holding can be taken any
    /// time).
    pub act: u8,
    /// Whether this is the last objective.
    pub last: bool,
    /// Whether the attackers' first taking of it runs the clock longer.
    pub adds_time: bool,
    /// Who holds it at the start (a defender), if anyone.
    pub holder: Option<PlayerId>,
}

/// A finished building the map lays when the match is made: a wall tile,
/// a gate, a tower, a hall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkSetup {
    pub building: BuildingId,
    /// Its north-west tile.
    pub tile: (i16, i16),
    /// Quarter turns clockwise.
    pub turn: u8,
    pub owner: PlayerId,
    /// Its hit points, in percent of its whole (a weak piece: a culvert, a
    /// breach mended in haste); 100 for a sound one.
    pub hp_percent: u8,
}

/// A finished wall the map lays along a straight line, at any level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineSetup {
    /// A drawn wall (any level of it).
    pub building: BuildingId,
    pub from: (i16, i16),
    pub to: (i16, i16),
    pub owner: PlayerId,
    /// Its hit points, in percent of its whole.
    pub hp_percent: u8,
}

/// What makes a Conquest match a Siege (see [`crate::World::siege`]).
#[derive(Clone, Copy, Debug)]
pub struct SiegeSetup<'a> {
    /// The attacking players, as a bitmask; every other player defends.
    pub attackers: u8,
    /// The clock, in ticks from the start of the battle; 0 for none.
    pub clock_ticks: u32,
    /// The attackers' share of the chest, in percent of the defenders'.
    pub attacker_percent: u32,
    pub holdings: &'a [HoldingSetup],
    /// Laid first, so walls run up to the gates and towers.
    pub works: &'a [WorkSetup],
    pub lines: &'a [LineSetup],
}

/// A holding in play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holding {
    pub at: FxVec2,
    pub act: u8,
    pub last: bool,
    pub adds_time: bool,
    /// Who holds it.
    pub holder: Option<PlayerId>,
    /// Who is taking it, and for how many seconds so far.
    pub taking: Option<(PlayerId, u8)>,
    /// Whether the attackers have taken it before.
    pub taken_once: bool,
}

/// The Siege as the game shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiegeView {
    pub attackers: u8,
    pub defenders: u8,
    /// The battle tick the clock runs out on, if there is one.
    pub clock_end: Option<u32>,
    /// How long the attackers have held the last objective, ticks.
    pub keep_held: u32,
}

/// A Siege in play.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Siege {
    pub(crate) attackers: u8,
    pub(crate) defenders: u8,
    pub(crate) holdings: Vec<Holding>,
    /// The battle tick the clock runs out on; 0 for none.
    pub(crate) clock_end: u32,
    /// Ticks the attackers have held the last objective.
    pub(crate) keep_held: u32,
    pub(crate) attacker_percent: u32,
    /// Towers each player has laid.
    pub(crate) towers_laid: [u8; MAX_PARTIES],
}

impl Siege {
    pub(crate) fn new(setup: &SiegeSetup, players: u8) -> Siege {
        let attackers = setup.attackers & players;
        Siege {
            attackers,
            defenders: players & !attackers,
            holdings: (setup.holdings.iter().take(MAX_HOLDINGS))
                .map(|h| Holding {
                    at: h.at,
                    act: h.act,
                    last: h.last,
                    adds_time: h.adds_time,
                    holder: h.holder.filter(|&p| (players & !attackers) >> p & 1 == 1),
                    taking: None,
                    taken_once: false,
                })
                .collect(),
            clock_end: setup.clock_ticks,
            keep_held: 0,
            attacker_percent: setup.attacker_percent,
            towers_laid: [0; MAX_PARTIES],
        }
    }

    pub(crate) fn attacks(&self, p: PlayerId) -> bool {
        self.attackers
            .checked_shr(u32::from(p))
            .is_some_and(|m| m & 1 == 1)
    }

    pub(crate) fn defends(&self, p: PlayerId) -> bool {
        self.defenders
            .checked_shr(u32::from(p))
            .is_some_and(|m| m & 1 == 1)
    }

    /// How many holdings each player holds.
    pub(crate) fn held(&self) -> [u32; MAX_PARTIES] {
        let mut held = [0; MAX_PARTIES];
        for h in &self.holdings {
            if let Some(n) = h.holder.and_then(|p| held.get_mut(usize::from(p))) {
                *n += 1;
            }
        }
        held
    }

    /// Each player's supply cap now.
    pub(crate) fn supply_caps(&self) -> [u32; MAX_PARTIES] {
        let held = self.held();
        core::array::from_fn(|p| (SUPPLY_BASE + SUPPLY_PER_HOLDING * held[p]).min(SUPPLY_MAX))
    }

    /// Whether `p` may lay a main building at `at`: only an attacker, near
    /// a holding it holds.
    pub(crate) fn may_found(&self, p: PlayerId, at: FxVec2) -> bool {
        self.attacks(p)
            && (self.holdings.iter())
                .any(|h| h.holder == Some(p) && near(h.at, at, FORWARD_CAMP_TILES))
    }

    /// Whether `p` may lay another tower.
    pub(crate) fn may_raise_tower(&self, p: PlayerId) -> bool {
        self.towers_laid
            .get(usize::from(p))
            .is_some_and(|&n| n < TOWER_CAP)
    }

    pub(crate) fn laid_tower(&mut self, p: PlayerId) {
        if let Some(n) = self.towers_laid.get_mut(usize::from(p)) {
            *n = n.saturating_add(1);
        }
    }

    /// What player `p` is paid each [`PAY_SECS`]: (Grub, Marrow).
    pub(crate) fn pay(&self, p: PlayerId, held: u32) -> (u32, u32) {
        let share = if self.attacks(p) {
            self.attacker_percent
        } else {
            100
        };
        let grub = CHEST_GRUB_PER_MIN * share / 100 + HOLDING_GRUB_PER_MIN * held;
        let marrow = CHEST_MARROW_PER_MIN * share / 100 + HOLDING_MARROW_PER_MIN * held;
        (grub * PAY_SECS / 60, marrow * PAY_SECS / 60)
    }

    pub(crate) fn view(&self) -> SiegeView {
        SiegeView {
            attackers: self.attackers,
            defenders: self.defenders,
            clock_end: (self.clock_end > 0).then_some(self.clock_end),
            keep_held: self.keep_held,
        }
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        h.u8(self.attackers);
        h.u8(self.defenders);
        h.u32(self.clock_end);
        h.u32(self.keep_held);
        h.u32(self.attacker_percent);
        for n in self.towers_laid {
            h.u8(n);
        }
        h.u32(self.holdings.len() as u32);
        for s in &self.holdings {
            h.u8(s.holder.unwrap_or(u8::MAX));
            let (p, secs) = s.taking.unwrap_or((u8::MAX, 0));
            h.u8(p);
            h.u8(secs);
            h.u8(u8::from(s.taken_once));
        }
    }
}

impl crate::World {
    /// Make this Conquest match a Siege (see the module docs): lay the
    /// map's works, share them among the defenders, and start the clock.
    /// Only on a Conquest match's own world, before its first tick, once;
    /// returns whether it was done.
    pub fn siege(&mut self, setup: &SiegeSetup) -> bool {
        if self.tick != 0 || self.scratch || self.siege.is_some() {
            return false;
        }
        let players = self.stances.players_mask();
        let siege = Siege::new(setup, players);
        let Some(c) = &mut self.conquest else {
            return false;
        };
        c.economy.count_bound(BOUND_SUPPLY);
        c.structures.share(siege.defenders);
        c.structures.cap_supply(siege.supply_caps());
        let mut cleared = Vec::new();
        for w in setup.works {
            let tile = (i32::from(w.tile.0), i32::from(w.tile.1));
            let fits = usize::from(w.owner) < MAX_PARTIES
                && (c.check(
                    &[],
                    w.building,
                    tile,
                    w.turn,
                    &self.nav,
                    &self.regiments,
                    &self.terrain,
                ))
                .is_ok();
            let laid = fits
                .then(|| {
                    (c.structures).spawn(
                        w.owner,
                        w.building,
                        tile,
                        w.turn,
                        &mut self.nav,
                        &self.regiments,
                    )
                })
                .flatten();
            if let Some(h) = laid {
                c.structures.weaken(h, u32::from(w.hp_percent));
                // A finished building stands on cleared ground.
                cleared.push(
                    c.structures.buildings()[usize::from(w.building)].footprint(tile, w.turn),
                );
            }
        }
        for l in setup
            .lines
            .iter()
            .filter(|l| usize::from(l.owner) < MAX_PARTIES)
        {
            let at = |t: (i16, i16)| (i32::from(t.0), i32::from(t.1));
            c.lay_finished_wall(
                l.owner,
                l.building,
                (at(l.from), at(l.to)),
                u32::from(l.hp_percent),
                &mut self.nav,
                &self.regiments,
                &self.terrain,
            );
            let [x0, x1] = [l.from.0.min(l.to.0), l.from.0.max(l.to.0)].map(i32::from);
            let [y0, y1] = [l.from.1.min(l.to.1), l.from.1.max(l.to.1)].map(i32::from);
            cleared.push([x0, y0, x1 - x0 + 1, y1 - y0 + 1]);
        }
        self.change_ground(cleared.into_iter().flat_map(|[x, y, w, d]| {
            (y..y + d).flat_map(move |y| (x..x + w).map(move |x| (x, y, false)))
        }));
        self.siege = Some(siege);
        true
    }

    /// The Siege, in a Siege match.
    pub fn siege_view(&self) -> Option<SiegeView> {
        self.siege.as_ref().map(Siege::view)
    }

    /// Whether a Siege allows command `pc` (see the module docs): no
    /// gathering, trade, hamlets, ransom or execution; a main building only
    /// at an attacker's forward camp; at most [`TOWER_CAP`] towers.
    pub(crate) fn siege_allows(&self, pc: &PlayerCommand) -> bool {
        let (Some(siege), Some(c)) = (&self.siege, &self.conquest) else {
            return true;
        };
        match pc.command {
            Command::Gather { .. }
            | Command::Trade { .. }
            | Command::Ransom { .. }
            | Command::Recruit { .. }
            | Command::Execute { .. }
            | Command::Barter { .. }
            | Command::Gift { .. }
            | Command::Hire { .. }
            | Command::Rumour { .. }
            | Command::BuyItem { .. }
            | Command::Rob { .. }
            | Command::HireCompany { .. }
            | Command::Outbid { .. } => false,
            Command::Build {
                building,
                tile,
                turn,
                ..
            } => {
                let Some(b) = c.structures.buildings().get(usize::from(building)) else {
                    return false;
                };
                let tile = (i32::from(tile.0), i32::from(tile.1));
                match b.role {
                    Role::Main | Role::Outpost => {
                        siege.may_found(pc.player, footprint_centre(b.footprint(tile, turn)))
                    }
                    Role::Defence => siege.may_raise_tower(pc.player),
                    _ => true,
                }
            }
            _ => true,
        }
    }

    /// `player` laid a building of type `building` in a Siege: count its
    /// towers.
    pub(crate) fn siege_laid(&mut self, player: PlayerId, building: BuildingId) {
        let tower = (self.conquest.as_ref())
            .and_then(|c| c.structures.buildings().get(usize::from(building)))
            .is_some_and(|b| b.role == Role::Defence);
        if let (true, Some(siege)) = (tower, &mut self.siege) {
            siege.laid_tower(player);
        }
    }

    /// A Siege's holdings (empty outside one).
    pub fn holdings(&self) -> &[Holding] {
        self.siege.as_ref().map_or(&[], |s| &s.holdings)
    }

    /// A second goes by in the Siege (see the module docs).
    pub(crate) fn tend_siege(&mut self) {
        if self.siege.is_none() || !self.tick.is_multiple_of(TICKS_PER_SECOND) || self.deploying() {
            return;
        }
        let n = self.siege.as_ref().map_or(0, |s| s.holdings.len());
        for k in 0..n {
            self.tend_holding(k);
        }
        self.pay_the_chest();
        let caps = self.siege.as_ref().map(Siege::supply_caps);
        if let (Some(c), Some(caps)) = (&mut self.conquest, caps) {
            c.structures.cap_supply(caps);
        }
        self.judge_siege();
    }

    /// Holding `k`'s second.
    fn tend_holding(&mut self, k: usize) {
        let Some(siege) = &self.siege else { return };
        let s = siege.holdings[k];
        let regs = &self.regiments;
        let stances = &self.stances;
        let players = siege.attackers | siege.defenders;
        let mut present = 0u8;
        for i in 0..regs.alive.len() {
            let p = regs.owner[i];
            if regs.fit(i)
                && !regs.on_wall[i]
                && usize::from(p) < MAX_PARTIES
                && players >> p & 1 == 1
                && near(regs.position[i], s.at, TAKE_TILES)
            {
                present |= 1 << p;
            }
        }
        let taker = crate::verdict::one_side(present, stances);
        let held_by_them = |p: PlayerId| s.holder.is_some_and(|h| !stances.hostile(h, p));
        let attackers = siege.attackers;
        let mut taken = None;
        let Some(siege) = &mut self.siege else { return };
        let holding = &mut siege.holdings[k];
        match taker {
            Some(p) if !held_by_them(p) => {
                let secs = match holding.taking {
                    Some((q, secs)) if q == p => secs + 1,
                    _ => 1,
                };
                if secs >= TAKE_SECS {
                    taken = Some((p, holding.holder));
                    holding.holder = Some(p);
                    holding.taking = None;
                } else {
                    holding.taking = Some((p, secs));
                }
            }
            None if present != 0 => {}
            _ => holding.taking = None,
        }
        // The last objective's hold.
        if holding.last {
            let held_by_attackers = holding.holder.is_some_and(|h| attackers >> h & 1 == 1);
            let contested = held_by_attackers
                && present & !attackers != 0
                && (0..MAX_PARTIES as PlayerId)
                    .filter(|&q| present >> q & 1 == 1)
                    .any(|q| {
                        (0..MAX_PARTIES as PlayerId)
                            .filter(|&a| attackers >> a & 1 == 1)
                            .any(|a| stances.hostile(a, q))
                    });
            if !held_by_attackers || taken.is_some() {
                siege.keep_held = 0;
            } else if !contested {
                siege.keep_held += TICKS_PER_SECOND;
            }
        }
        let Some((by, from)) = taken else { return };
        let by_attackers = attackers >> by & 1 == 1;
        if by_attackers && !holding.taken_once {
            holding.taken_once = true;
            if holding.adds_time && siege.clock_end > 0 {
                siege.clock_end += ADD_SECS * TICKS_PER_SECOND;
            }
        }
        (self.events).hamlet(Event::HoldingTaken {
            holding: k as u8,
            by,
            from,
        });
        if by_attackers {
            for i in 0..self.regiments.alive.len() {
                let p = self.regiments.owner[i];
                if self.regiments.alive[i] && siege.defends(p) {
                    crate::morale::shake(
                        &mut self.regiments,
                        i,
                        LOST_GROUND_MORALE,
                        crate::morale::WHY_GROUND,
                    );
                }
            }
        }
    }

    /// Every [`PAY_SECS`] the chest pays every player still in.
    fn pay_the_chest(&mut self) {
        if !self.tick.is_multiple_of(PAY_SECS * TICKS_PER_SECOND) {
            return;
        }
        let (Some(siege), Some(c)) = (&self.siege, &mut self.conquest) else {
            return;
        };
        let held = siege.held();
        for p in 0..MAX_PARTIES as PlayerId {
            let player = (siege.attackers | siege.defenders) >> p & 1 == 1;
            if !player || self.judge.throne().is_some_and(|t| t.is_out(p)) {
                continue;
            }
            let (grub, marrow) = siege.pay(p, held[usize::from(p)]);
            c.economy.earn_grub(p, grub, &self.regiments, &c.units);
            c.economy.refund(p, 0, marrow);
        }
    }

    /// The Siege's rulings: the last objective held long enough, or the
    /// clock run out.
    fn judge_siege(&mut self) {
        let Some(siege) = &self.siege else { return };
        if self.judge.verdict().is_some() {
            return;
        }
        let lowest = |mask: u8| {
            (0..MAX_PARTIES as PlayerId)
                .find(|&p| mask >> p & 1 == 1 && !self.judge.throne().is_some_and(|t| t.is_out(p)))
                .or_else(|| (0..MAX_PARTIES as PlayerId).find(|&p| mask >> p & 1 == 1))
        };
        let battle = self.battle_ticks();
        let verdict = if siege.keep_held >= KEEP_HOLD_SECS * TICKS_PER_SECOND {
            lowest(siege.attackers).map(|holder| (holder, Win::Keep))
        } else if siege.clock_end > 0 && battle >= siege.clock_end {
            lowest(siege.defenders).map(|holder| (holder, Win::Clock))
        } else {
            None
        };
        if let Some((holder, by)) = verdict {
            self.judge.decide(Verdict {
                holder,
                tick: self.tick,
                by,
            });
        }
    }
}
