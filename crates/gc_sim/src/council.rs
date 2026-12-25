//! A Siege's war council (docs/48-siege.md, "The war council"): the great
//! moves a side buys from its war chest with [`crate::Command::Council`],
//! four for the attackers and four for the defenders.
//!
//! - **Bombardment** (attackers): [`WARN_SECS`] after the call, stones fall
//!   for [`BARRAGE_SECS`] on a circle [`BARRAGE_TILES`] about the point, at
//!   places everyone can work out ([`stone_at`]). Each hurts every regiment,
//!   friend or foe, and every building but a main one where it lands.
//! - **Mine** (attackers): a tunnel dug to an enemy wall. After
//!   [`MINE_SECS`] the pieces within [`MINE_TILES`] of the point fall. The
//!   defenders hear it begin: foot of theirs standing on the ground over it
//!   for [`COUNTERMINE_SECS`] in all break in and end it.
//! - **Fresh host** (attackers) and **Townsfolk** (defenders): the caller's
//!   [`HostSetup`] regiments come at once, over the supply cap if need be:
//!   to the attackers' foremost holding (else their hall), and to the last
//!   objective while the defenders hold it (else their hall).
//! - **Great assault** (attackers): for [`RESOLVE_SECS`] the side's
//!   regiments within [`RESOLVE_TILES`] of the point can't rout and march
//!   [`ASSAULT_MARCH`]% faster.
//! - **Arrow storm** (defenders): [`WARN_SECS`] after the call, arrows for
//!   [`STORM_SECS`] on every enemy within [`BARRAGE_TILES`] of the point;
//!   siege engines take a fifth. Buildings take none.
//! - **Masons** (defenders): for [`MASONS_SECS`] the side's standing walls,
//!   gates and towers within [`MASONS_TILES`] of the point are mended
//!   [`MASONS_PERCENT`]% of their whole a second (half as fast with an
//!   enemy close to a wall). What has fallen stays fallen.
//! - **Stand fast** (defenders): for [`RESOLVE_SECS`] the side's broken
//!   regiments within [`RESOLVE_TILES`] of the point rally and none there
//!   can rout.
//!
//! A move aimed at a point needs one of the caller's side's regiments or
//! holdings within [`AIM_TILES`] of it. Every number is a first guess
//! (nothing in a Siege is balanced by measuring: Mario, 2026-12-05). What is
//! under way is kept in the [`Siege`], decided a tick at a time and hashed.

use alloc::vec::Vec;
use gc_fixed::{Angle, Fx, FxVec2};

use crate::combat::Block;
use crate::events::Event;
use crate::generals::near;
use crate::hash::StateHasher;
use crate::powers;
use crate::siege::Siege;
use crate::structures::{HP_SCALE, Refusal, Role, nearest_point};
use crate::{MAX_PARTIES, PlayerId, TICKS_PER_SECOND, World, morale, tricks};

/// How many moves there are.
pub const MOVES: usize = 8;
/// From the call to the first stone or arrow, seconds: time to walk clear.
pub const WARN_SECS: u32 = 6;
/// How long a bombardment falls, and how many stones it is.
pub const BARRAGE_SECS: u32 = 12;
pub const STONES: u32 = 24;
/// The circle a bombardment or an arrow storm falls on, tiles.
pub const BARRAGE_TILES: i32 = 7;
/// What a stone does to each regiment it lands on, and to each building,
/// hit points.
pub const STONE_HP: u32 = 30;
pub const STONE_WALL_HP: u32 = 220;
/// How far a stone's blow reaches: to regiments and to buildings, tiles.
const STONE_REACH: i32 = 2;
const STONE_WALL_REACH: i32 = 1;
/// How long an arrow storm falls, and what it does to a regiment a second,
/// hit points.
pub const STORM_SECS: u32 = 10;
pub const STORM_HP: u32 = 22;
/// What a second of it does to a siege engine: as any arrow.
const ENGINE_STORM_HP: u32 = STORM_HP * tricks::ENGINE_ARROW_PERCENT as u32 / 100;
/// How long a mine is dug, and how far from its point walls fall.
pub const MINE_SECS: u32 = 45;
pub const MINE_TILES: i32 = 1;
/// Defending foot this near a mine's point, on the ground, dig down to it,
/// and how long they need in all, seconds.
pub const COUNTERMINE_TILES: i32 = 4;
pub const COUNTERMINE_SECS: u8 = 10;
/// A mine's point is within this of an enemy wall, tiles.
const MINE_AIM: i32 = 2;
/// How long a great assault or a stand lasts, and how far it reaches.
pub const RESOLVE_SECS: u32 = 45;
pub const RESOLVE_TILES: i32 = 24;
pub const ASSAULT_MARCH: u8 = 25;
/// How long masons work, how far from their point, and what they mend a
/// second, in percent of the whole.
pub const MASONS_SECS: u32 = 20;
pub const MASONS_TILES: i32 = 12;
pub const MASONS_PERCENT: u32 = 2;
/// A move aimed at a point needs its caller's side this near it, tiles.
pub const AIM_TILES: i32 = 24;
/// The most regiments all the players' hosts together may list.
pub const MAX_HOST: usize = 48;
/// The most moves under way at once: every player's every lasting move.
const MAX_UNDER_WAY: usize = MAX_PARTIES * MOVES;

/// A move of the war council.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Move {
    Bombardment = 0,
    Mine = 1,
    FreshHost = 2,
    GreatAssault = 3,
    ArrowStorm = 4,
    Masons = 5,
    Townsfolk = 6,
    StandFast = 7,
}

/// Every move, by its number.
pub const ALL: [Move; MOVES] = [
    Move::Bombardment,
    Move::Mine,
    Move::FreshHost,
    Move::GreatAssault,
    Move::ArrowStorm,
    Move::Masons,
    Move::Townsfolk,
    Move::StandFast,
];

impl Move {
    /// The move numbered `n` (as `self as u8` numbers them).
    pub fn from_u8(n: u8) -> Option<Move> {
        ALL.get(usize::from(n)).copied()
    }

    /// Whether it is the attackers' (else the defenders').
    pub fn attackers(self) -> bool {
        (self as u8) < 4
    }

    /// Its price: (Grub, Marrow). The attackers' are mostly Marrow, which a
    /// siege heaps up, so the council never costs them the army that has to
    /// go through the breach.
    pub fn cost(self) -> (u32, u32) {
        match self {
            Move::Bombardment => (1500, 1500),
            Move::Mine => (1000, 1000),
            Move::FreshHost => (1000, 2000),
            Move::GreatAssault => (500, 1500),
            Move::ArrowStorm => (3000, 300),
            Move::Masons => (2500, 200),
            Move::Townsfolk => (2500, 200),
            Move::StandFast => (2000, 300),
        }
    }

    /// How long before the same player may call it again, seconds.
    pub fn cooldown_secs(self) -> u32 {
        match self {
            Move::Bombardment | Move::ArrowStorm | Move::Masons => 150,
            Move::Mine => 180,
            Move::GreatAssault | Move::StandFast => 240,
            Move::FreshHost | Move::Townsfolk => 300,
        }
    }

    /// Whether it is aimed at a point of the field.
    pub fn aimed(self) -> bool {
        !matches!(self, Move::FreshHost | Move::Townsfolk)
    }

    /// How far round its point it reaches, tiles, if aimed.
    pub fn reach(self) -> Option<i32> {
        match self {
            Move::Bombardment | Move::ArrowStorm => Some(BARRAGE_TILES),
            Move::Mine => Some(COUNTERMINE_TILES),
            Move::GreatAssault | Move::StandFast => Some(RESOLVE_TILES),
            Move::Masons => Some(MASONS_TILES),
            Move::FreshHost | Move::Townsfolk => None,
        }
    }

    /// How long it is under way from the call, ticks; 0 for one that is
    /// done at once.
    pub fn lasts(self) -> u32 {
        let secs = match self {
            Move::Bombardment => WARN_SECS + BARRAGE_SECS,
            Move::ArrowStorm => WARN_SECS + STORM_SECS,
            Move::Mine => MINE_SECS,
            Move::GreatAssault | Move::StandFast => RESOLVE_SECS,
            Move::Masons => MASONS_SECS,
            Move::FreshHost | Move::Townsfolk => 0,
        };
        secs * TICKS_PER_SECOND
    }
}

/// One regiment of the host `owner`'s Fresh host or Townsfolk brings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostSetup {
    pub owner: PlayerId,
    pub unit: crate::UnitId,
}

/// A move under way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnderWay {
    pub what: Move,
    pub by: PlayerId,
    pub at: FxVec2,
    /// The tick it was called on.
    pub since: u32,
    /// Seconds the defenders have dug at a mine.
    pub dug: u8,
}

impl UnderWay {
    /// The tick it is over by.
    pub fn until(&self) -> u32 {
        self.since + self.what.lasts()
    }
}

/// The tick stone `k` of the bombardment called on tick `since` lands.
pub fn stone_lands(since: u32, k: u32) -> u32 {
    since + WARN_SECS * TICKS_PER_SECOND + k * (BARRAGE_SECS * TICKS_PER_SECOND) / STONES
}

/// Where stone `k` of the bombardment called at `at` on tick `since`
/// lands: scattered over the whole circle, the same on every machine, so
/// the game can throw it before it lands.
pub fn stone_at(at: FxVec2, since: u32, k: u32) -> FxVec2 {
    // Sunflower seeds: each a golden angle on, the k-th out by the root of
    // its share of the circle; taken in a jumbled order, so they don't
    // spiral outward. (7 and STONES share no factor.)
    let seed = (k * 7 + 3) % STONES;
    let turn = Angle(((seed * 25_033 + since * 7_919) & 0xffff) as u16);
    let share = Fx::from_ratio((2 * seed + 1) as i32, 2 * STONES as i32);
    let out = Fx::from_int(BARRAGE_TILES) * share.sqrt();
    at + turn.to_vec() * out
}

/// The war council in play.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Council {
    /// By player, then move: the first tick it may be called again.
    ready: [[u32; MOVES]; MAX_PARTIES],
    under_way: Vec<UnderWay>,
    hosts: Vec<HostSetup>,
}

impl Council {
    /// The council of a Siege with these `hosts`, its room reserved.
    pub(crate) fn new(hosts: &[HostSetup]) -> Council {
        Council {
            ready: Default::default(),
            under_way: Vec::with_capacity(MAX_UNDER_WAY),
            hosts: hosts.iter().take(MAX_HOST).copied().collect(),
        }
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        for ready in self.ready.iter().flatten() {
            h.u32(*ready);
        }
        h.u32(self.under_way.len() as u32);
        for u in &self.under_way {
            h.u8(u.what as u8);
            h.u8(u.by);
            h.i32(u.at.x.raw());
            h.i32(u.at.y.raw());
            h.u32(u.since);
            h.u8(u.dug);
        }
    }
}

impl World {
    /// The war council's moves under way (none outside a Siege).
    pub fn council_under_way(&self) -> &[UnderWay] {
        self.siege.as_ref().map_or(&[], |s| &s.council.under_way)
    }

    /// Ticks until `player` may call `what` again (0: now).
    pub fn council_cooling(&self, player: PlayerId, what: Move) -> u32 {
        (self.siege.as_ref())
            .and_then(|s| s.council.ready.get(usize::from(player)))
            .map_or(0, |r| r[what as usize].saturating_sub(self.tick))
    }

    /// Whether `player` may call `what` now, wherever it is aimed: their
    /// side's, in play, rested and paid for.
    pub fn may_call(&self, player: PlayerId, what: Move) -> Result<(), Refusal> {
        let (Some(siege), Some(c)) = (&self.siege, &self.conquest) else {
            return Err(Refusal::Unknown);
        };
        let ours = if what.attackers() {
            siege.attacks(player)
        } else {
            siege.defends(player)
        };
        let out = self.judge.throne().is_some_and(|t| t.is_out(player));
        if !ours || out || self.deploying() {
            return Err(Refusal::Unknown);
        }
        if !what.aimed() && !siege.council.hosts.iter().any(|h| h.owner == player) {
            return Err(Refusal::Unknown);
        }
        if self.council_cooling(player, what) > 0 {
            return Err(Refusal::Cooling);
        }
        let (grub, marrow) = what.cost();
        if !c.economy.can_afford(player, grub, marrow) {
            return Err(Refusal::Price);
        }
        Ok(())
    }

    /// Whether `player`'s `what` may be aimed at `at`: on the map, near
    /// their side ([`AIM_TILES`]), and for a mine by an enemy wall. Where
    /// it then goes (a mine to the middle of the wall piece nearest).
    pub fn council_aim(&self, player: PlayerId, what: Move, at: FxVec2) -> Option<FxVec2> {
        let (Some(siege), Some(c)) = (&self.siege, &self.conquest) else {
            return None;
        };
        if !what.aimed() {
            return Some(at);
        }
        let side = Fx::from_int(self.map_tiles as i32);
        if at.x < Fx::ZERO || at.y < Fx::ZERO || at.x >= side || at.y >= side {
            return None;
        }
        let friend = |p: PlayerId| !self.stances.hostile(player, p);
        let regs = &self.regiments;
        let by_us = siege
            .holdings
            .iter()
            .any(|h| h.holder.is_some_and(friend) && near(h.at, at, AIM_TILES))
            || (0..regs.alive.len()).any(|i| {
                regs.fit(i) && friend(regs.owner[i]) && near(regs.position[i], at, AIM_TILES)
            });
        if !by_us {
            return None;
        }
        if what != Move::Mine {
            return Some(at);
        }
        let s = &c.structures;
        (0..s.slots())
            .filter(|&i| {
                s.stands(i)
                    && s.finished(i)
                    && s.wall_piece(i)
                    && self.stances.hostile(player, s.owner_of(i))
            })
            .map(|i| ((nearest_point(s.footprint(i), at) - at).length_sq_raw(), i))
            .min()
            .filter(|&(gap, _)| {
                let most = Fx::from_int(MINE_AIM).raw() as u64;
                gap <= most * most
            })
            .map(|(_, i)| s.centre(i))
    }

    /// [`crate::Command::Council`]: `player` calls move number `what` at
    /// `at`. Refused, and nothing paid, if they can't.
    pub(crate) fn call_council(&mut self, player: PlayerId, what: u8, at: FxVec2) -> bool {
        let Some(what) = Move::from_u8(what).filter(|&m| self.may_call(player, m).is_ok()) else {
            return false;
        };
        let Some(at) = self.council_aim(player, what, at) else {
            return false;
        };
        let at = match what {
            Move::FreshHost | Move::Townsfolk => match self.bring_host(player, what) {
                Some(at) => at,
                None => return false,
            },
            _ => at,
        };
        let (grub, marrow) = what.cost();
        if let Some(c) = &mut self.conquest {
            c.economy.spend(player, grub, marrow);
        }
        let now = self.tick;
        if let Some(siege) = &mut self.siege {
            siege.council.ready[usize::from(player)][what as usize] =
                now + what.cooldown_secs() * TICKS_PER_SECOND;
            if what.lasts() > 0 && siege.council.under_way.len() < MAX_UNDER_WAY {
                siege.council.under_way.push(UnderWay {
                    what,
                    by: player,
                    at,
                    since: now,
                    dug: 0,
                });
            }
        }
        if matches!(what, Move::GreatAssault | Move::StandFast) {
            self.steel(player, at, what);
        }
        self.events.council_called(what, player, at);
        true
    }

    /// `player`'s host comes: where, or `None` if none of it had room.
    fn bring_host(&mut self, player: PlayerId, what: Move) -> Option<FxVec2> {
        let siege = self.siege.as_ref()?;
        let to = siege
            .muster(player, what == Move::FreshHost)
            .or_else(|| self.main_hall(player))?;
        let foe = siege
            .holdings
            .iter()
            .find(|h| h.last)
            .filter(|_| what == Move::FreshHost)
            .map_or(to, |h| h.at);
        let facing = if foe == to {
            Angle(0)
        } else {
            Angle::of_vec(foe - to)
        };
        let army: Vec<crate::UnitId> = (siege.council.hosts.iter())
            .filter(|h| h.owner == player)
            .map(|h| h.unit)
            .collect();
        let mut came = false;
        for unit in army {
            let Some(stats) = self.units.get(usize::from(unit)) else {
                continue;
            };
            let spots = powers::rings_round(to, 0);
            let spot = powers::spot_among(&self.regiments, &self.nav, stats, player, spots);
            came |= spot.is_some_and(|at| self.spawn_regiment(player, unit, at, facing).is_some());
        }
        came.then_some(to)
    }

    /// The middle of `player`'s first main building standing.
    fn main_hall(&self, player: PlayerId) -> Option<FxVec2> {
        let s = &self.conquest.as_ref()?.structures;
        (0..s.slots())
            .find(|&i| s.stands(i) && s.owner_of(i) == player && s.stats_of(i).role == Role::Main)
            .map(|i| s.centre(i))
    }

    /// The great assault's or the stand's grip on the caller's side's
    /// regiments round `at`.
    fn steel(&mut self, player: PlayerId, at: FxVec2, what: Move) {
        let lasts = (RESOLVE_SECS * TICKS_PER_SECOND) as u16;
        for i in 0..self.regiments.alive.len() {
            let regs = &mut self.regiments;
            if !regs.alive[i]
                || self.stances.hostile(player, regs.owner[i])
                || !near(regs.position[i], at, RESOLVE_TILES)
            {
                continue;
            }
            if what == Move::StandFast {
                morale::rally_now(regs, i);
            } else {
                regs.speed_up(i, lasts, ASSAULT_MARCH);
            }
            regs.steady(i, lasts);
        }
    }

    /// The council's tick: what is under way does its work, and what is
    /// over ends.
    pub(crate) fn tend_council(&mut self) {
        let Some(siege) = &mut self.siege else {
            return;
        };
        if siege.council.under_way.is_empty() {
            return;
        }
        let now = self.tick;
        let mut going = core::mem::take(&mut siege.council.under_way);
        going.retain_mut(|u| {
            let since = now.saturating_sub(u.since);
            match u.what {
                Move::Bombardment => {
                    for k in 0..STONES {
                        if stone_lands(u.since, k) == now {
                            self.stone_falls(stone_at(u.at, u.since, k));
                        }
                    }
                }
                Move::ArrowStorm => {
                    let start = WARN_SECS * TICKS_PER_SECOND;
                    if since >= start
                        && (since - start).is_multiple_of(TICKS_PER_SECOND)
                        && now < u.until()
                    {
                        self.arrows_fall(u.by, u.at);
                    }
                }
                Move::Masons if since.is_multiple_of(TICKS_PER_SECOND) => {
                    self.masons_work(u.by, u.at);
                }
                Move::Mine
                    if since.is_multiple_of(TICKS_PER_SECOND) && self.countermined(u.by, u.at) =>
                {
                    u.dug += 1;
                    if u.dug >= COUNTERMINE_SECS {
                        self.events.hamlet(Event::MineFoiled { at: u.at });
                        return false;
                    }
                }
                _ => {}
            }
            if now < u.until() {
                return true;
            }
            if u.what == Move::Mine {
                self.mine_springs(u.by, u.at);
            }
            false
        });
        if let Some(siege) = &mut self.siege {
            siege.council.under_way = going;
        }
    }

    /// A stone lands at `at`: on everyone there, and every building but a
    /// main one.
    fn stone_falls(&mut self, at: FxVec2) {
        for j in 0..self.regiments.alive.len() {
            let regs = &self.regiments;
            if regs.alive[j] && regs.models[j] > 0 {
                let block = Block::of(regs, &self.units, j);
                let spot = Block::square(at, Fx::HALF, Fx::HALF);
                if block.touches(&spot, Fx::from_int(STONE_REACH)) {
                    self.hurt(j, STONE_HP);
                }
            }
        }
        let Some(c) = &mut self.conquest else {
            return;
        };
        let hp = STONE_WALL_HP * HP_SCALE;
        (c.structures).wear_down_all(hp, &mut self.nav, &self.regiments, |s, i| {
            s.stats_of(i).role != Role::Main
                && near(nearest_point(s.footprint(i), at), at, STONE_WALL_REACH)
        });
    }

    /// A second of `by`'s arrow storm on `at`.
    fn arrows_fall(&mut self, by: PlayerId, at: FxVec2) {
        for j in 0..self.regiments.alive.len() {
            let regs = &self.regiments;
            if regs.alive[j]
                && regs.fights_party(&self.stances, by, j)
                && near(regs.position[j], at, BARRAGE_TILES)
            {
                let engine = self.units[usize::from(regs.unit[j])].has(tricks::ENGINE);
                self.hurt(j, if engine { ENGINE_STORM_HP } else { STORM_HP });
            }
        }
    }

    /// A second of `by`'s masons' work round `at`.
    fn masons_work(&mut self, by: PlayerId, at: FxVec2) {
        let Some(c) = &mut self.conquest else {
            return;
        };
        let s = &mut c.structures;
        for i in 0..s.slots() {
            let theirs = s.stands(i) && s.finished(i) && !self.stances.hostile(by, s.owner_of(i));
            let work = theirs && (s.wall_piece(i) || s.stats_of(i).role == Role::Defence);
            if work && s.hurt(i) && near(s.centre(i), at, MASONS_TILES) {
                let hp = s.whole_hp(i) / HP_SCALE * MASONS_PERCENT / 100;
                let hp = if s.under_fire[i] {
                    hp * crate::breaches::UNDER_FIRE_PERCENT / 100
                } else {
                    hp
                };
                s.mend(i, hp.max(1));
            }
        }
    }

    /// Whether foot of `by`'s enemies stand on the ground over the mine at
    /// `at`, steady.
    fn countermined(&self, by: PlayerId, at: FxVec2) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        let regs = &self.regiments;
        (0..regs.alive.len()).any(|i| {
            regs.fit(i)
                && !regs.on_wall[i]
                && self.stances.hostile(by, regs.owner[i])
                && c.unit(regs.unit[i]).mans_walls
                && near(regs.position[i], at, COUNTERMINE_TILES)
        })
    }

    /// `by`'s mine under `at` springs: the wall over it comes down.
    fn mine_springs(&mut self, by: PlayerId, at: FxVec2) {
        let stances = &self.stances;
        let fell = self.conquest.as_mut().map_or(0, |c| {
            (c.structures).wear_down_all(u32::MAX, &mut self.nav, &self.regiments, |s, i| {
                s.wall_piece(i)
                    && stances.hostile(by, s.owner_of(i))
                    && near(nearest_point(s.footprint(i), at), at, MINE_TILES)
            })
        });
        let fell = fell.min(255) as u8;
        self.events.hamlet(Event::MineSprung { by, at, fell });
    }
}

impl Siege {
    /// Where `player`'s host musters on the field: the attackers' foremost
    /// holding nobody is taking from them, or the last objective while the
    /// defenders hold it untroubled.
    fn muster(&self, player: PlayerId, attackers: bool) -> Option<FxVec2> {
        let ours = |p: PlayerId| self.attacks(p) == self.attacks(player);
        (self.holdings.iter())
            .filter(|h| h.kind.is_ground() && h.taking.is_none() && h.holder.is_some_and(ours))
            .filter(|h| attackers != h.last)
            .max_by_key(|h| (h.act, h.since))
            .map(|h| h.at)
    }
}
