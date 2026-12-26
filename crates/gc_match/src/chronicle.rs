//! What a match was like, for the post-game screen (docs/47-the-reach-lives.md,
//! stage 5): each player's income, army value and supply every
//! [`SAMPLE_SECS`] seconds, the battles fought (deaths grouped by time and
//! place), who killed most, and who ran most often.
//!
//! Only a watcher. It reads the world's public views and the events of each
//! tick after the tick is played, and never changes the world, so it works
//! the same in a match, a replay and online, and nothing here can change a
//! replay. Its lists grow with the match (a sample every ten seconds, a
//! battle now and then), never with each tick.

use std::collections::VecDeque;

use gc_ai::perception::v2;
use gc_sim::economy::{GRUB_LOAD, MARROW_LOAD};
use gc_sim::events::{Event, VolleyId};
use gc_sim::structures::{Role, StructureHandle};
use gc_sim::{MAX_PARTIES, PlayerId, RegimentHandle, TICKS_PER_SECOND, UnitId, World};
use glam::Vec2;

/// Seconds between samples of income, army value and supply.
pub const SAMPLE_SECS: u32 = 10;
/// A death this near a battle under way, in tiles, is part of it.
pub const JOIN_TILES: f32 = 24.0;
/// A battle with no deaths for this many seconds is over.
pub const QUIET_SECS: u32 = 30;
/// Soldiers a battle must cost in all to be kept: fewer is a skirmish.
pub const MIN_LOST: u32 = 20;
/// Watch opens a battle this many seconds before its first death, to see
/// the armies meet.
pub const LEAD_IN_SECS: u32 = 10;
/// A battle's moments are weighed so many seconds at a time.
pub const FURY_SECS: u32 = 4;
/// Regiments this near each other, in tiles, march as one army.
const ARMY_TILES: f32 = 30.0;
/// The most happenings and the most fallen regiments remembered: more than
/// the longest match has, and 100 KB of each.
const MOST_KEPT: usize = 4096;
/// Volleys in the air remembered at once, to know who loosed each one when
/// it lands; more than enough for six armies of archers and towers.
const VOLLEYS: usize = 512;

/// Each player's state at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    /// Ticks since the start of the match.
    pub tick: u32,
    /// Grub and Marrow banked in the last [`SAMPLE_SECS`], as a rate a
    /// minute.
    pub income: [u32; MAX_PARTIES],
    /// What the regiments on the field cost (Grub and Marrow), weighed by
    /// the soldiers left in each; in a Field Battle, soldiers on the field.
    pub army: [u32; MAX_PARTIES],
    /// Supply used.
    pub supply: [u32; MAX_PARTIES],
    /// The middle of each player's biggest gathering of soldiers.
    pub army_at: [Option<Vec2>; MAX_PARTIES],
}

/// One battle: deaths close together in time and place.
#[derive(Clone, Debug, PartialEq)]
pub struct Battle {
    /// Tick of its first and last death.
    pub first: u32,
    pub last: u32,
    /// Where it was fought, in tiles (the middle of its deaths).
    pub centre: Vec2,
    /// How far from the middle its deaths reached, in tiles.
    pub reach: f32,
    /// Soldiers each party lost in it.
    pub lost: [u32; MAX_PARTIES],
    /// The players' regiments that lost soldiers or killed in it.
    pub regiments: Vec<RegimentHandle>,
    /// The moment to picture it at: the tick its deadliest
    /// [`FURY_SECS`] seconds came to an end, where those deaths were, and
    /// how many.
    pub fury: Fury,
    /// The spell of [`FURY_SECS`] now being counted: when it began, and
    /// what it has cost so far.
    pub spell: Fury,
}

/// A few seconds of a battle: the tick they ended on (or, of a spell under
/// way, began on), the soldiers they cost, and the middle of their deaths.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fury {
    pub tick: u32,
    pub killed: u32,
    pub at: Vec2,
}

impl Battle {
    /// Soldiers killed in it, on every side.
    pub fn killed(&self) -> u32 {
        self.lost.iter().sum()
    }

    /// The tick Watch opens it at.
    pub fn watch_from(&self) -> u32 {
        self.first.saturating_sub(LEAD_IN_SECS * TICKS_PER_SECOND)
    }

    /// Count `lost` deaths at `at` towards its deadliest spell.
    fn rage(&mut self, at: Vec2, lost: u32, tick: u32) {
        if tick.saturating_sub(self.spell.tick) >= FURY_SECS * TICKS_PER_SECOND {
            self.spell = Fury {
                tick,
                killed: 0,
                at,
            };
        }
        let s = &mut self.spell;
        s.at = (s.at * s.killed as f32 + at * lost as f32) / (s.killed + lost).max(1) as f32;
        s.killed += lost;
        if s.killed > self.fury.killed {
            self.fury = Fury { tick, ..*s };
        }
    }

    /// The parties that lost soldiers in it.
    pub fn sides(&self) -> impl Iterator<Item = PlayerId> + '_ {
        (0..MAX_PARTIES)
            .filter(|&p| self.lost[p] > 0)
            .map(|p| p as PlayerId)
    }
}

/// What one regiment did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deeds {
    pub regiment: RegimentHandle,
    pub owner: PlayerId,
    pub unit: UnitId,
    /// Enemy soldiers it killed, in melee or with volleys.
    pub kills: u32,
    /// Times it broke and ran.
    pub routs: u32,
    /// Whether it was still on the field at the end (or when last seen).
    pub alive: bool,
}

/// A regiment killed to the last soldier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FallenRegiment {
    pub tick: u32,
    pub owner: PlayerId,
    pub unit: UnitId,
    pub at: Vec2,
}

/// What one hired hero did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeroDeeds {
    pub owner: PlayerId,
    pub unit: UnitId,
    /// The highest level it reached.
    pub level: u8,
    /// Times it fell.
    pub falls: u32,
    /// Whether it lay dead when last seen.
    pub dead: bool,
}

/// Something the whole field heard of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// A river's great flood came.
    GreatFlood,
    /// A dam gave way.
    DamBurst,
    /// The ice broke under an army.
    IceBroke,
    /// A player's building came down: its type.
    BuildingFell { owner: PlayerId, building: u16 },
    /// A hero fell.
    HeroFell { owner: PlayerId, unit: UnitId },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Happening {
    pub tick: u32,
    pub at: Vec2,
    pub what: What,
}

/// A regiment as it stood at the end of the last tick, to place the deaths
/// of one wiped out this tick.
#[derive(Clone, Copy)]
struct Last {
    handle: RegimentHandle,
    owner: PlayerId,
    unit: UnitId,
    at: Vec2,
    foe: Option<RegimentHandle>,
}

/// Something a Siege would be told by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiegeFact {
    /// Holding `holding` was taken `by`, `from` whoever held it.
    Taken {
        holding: u8,
        by: PlayerId,
        from: Option<PlayerId>,
    },
    /// The first stretch of a defender's wall felled, at this tile.
    Breach {
        at: (i32, i32),
    },
    /// The first defender's gate felled, at this tile.
    GateDown {
        at: (i32, i32),
    },
    BeaconLit,
    ReliefCame {
        regiments: u8,
    },
    WayFound,
    ActFallen {
        act: u8,
    },
    /// The attackers first reached the last objective.
    KeepEntered,
    /// The clock ran out with them in it.
    LastMinute,
}

/// A [`SiegeFact`] and the tick it happened on, from the start of the match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiegeMoment {
    pub tick: u32,
    pub fact: SiegeFact,
}

/// One of a defender's walls or gates as the Siege began: a felled one is
/// gone from the world by the time it is told.
#[derive(Clone, Copy)]
struct Work {
    handle: StructureHandle,
    gate: bool,
    at: (i32, i32),
}

/// Seconds left on a clock ending at battle tick `end`, at a verdict
/// given `since` ticks before battle tick `now`; `None` with no clock or
/// none left.
fn clock_left(end: Option<u32>, now: u32, since: u32) -> Option<u32> {
    let left = end?.checked_sub(now.saturating_sub(since))?;
    (left > 0).then_some(left / TICKS_PER_SECOND)
}

/// Ticks in one of the slots a player's income is kept in, a minute's worth.
const RATE_SLOT: u32 = 5 * TICKS_PER_SECOND;
const RATE_SLOTS: usize = 12;
/// A rise in one tick of more than this many workers' loads at once is a
/// lump (an order taken back, a prize), not income.
const LUMP_LOADS: u32 = 4;

/// What each player's workers and tolls brought in over the last minute.
#[derive(Clone, Default)]
struct Rates {
    /// The tick of the first rise it could have seen, and the slot being
    /// filled (tick / [`RATE_SLOT`]).
    since: Option<u32>,
    slot: u32,
    /// Grub and Marrow by slot (round and round) and player.
    slots: [[[u32; 2]; MAX_PARTIES]; RATE_SLOTS],
}

impl Rates {
    /// Tick `tick` begins: slots a minute old are emptied.
    fn turn_to(&mut self, tick: u32) {
        self.since.get_or_insert(tick);
        let slot = tick / RATE_SLOT;
        let passed = slot.saturating_sub(self.slot).min(RATE_SLOTS as u32);
        for k in 0..passed {
            self.slots[(slot - k) as usize % RATE_SLOTS] = Default::default();
        }
        self.slot = slot;
    }

    fn add(&mut self, p: usize, rise: [u32; 2]) {
        let load = [GRUB_LOAD, MARROW_LOAD];
        let into = &mut self.slots[self.slot as usize % RATE_SLOTS][p];
        for ((sum, rise), load) in into.iter_mut().zip(rise).zip(load) {
            if rise <= LUMP_LOADS * load {
                *sum += rise;
            }
        }
    }
}

/// The chronicle of one match. Feed it every tick with [`Chronicle::observe`].
#[derive(Clone, Default)]
pub struct Chronicle {
    /// Players in the match (world parties after them are left out of the
    /// graphs).
    players: usize,
    pub samples: Vec<Sample>,
    /// Battles over and kept, in the order they ended.
    battles: Vec<Battle>,
    /// Battles still under way.
    open: Vec<Battle>,
    deeds: Vec<Deeds>,
    /// Each regiment slot's place in `deeds`, for the handle it held.
    deeds_at: Vec<Option<(RegimentHandle, usize)>>,
    /// Each player's Grub and Marrow after the last tick (none before the
    /// first, so the starting stores are no income), and what they banked
    /// since the last sample.
    banked: [Option<(u32, u32)>; MAX_PARTIES],
    gained: [u32; MAX_PARTIES],
    rates: Rates,
    /// Who loosed each volley still in the air, oldest first.
    volleys: VecDeque<(VolleyId, RegimentHandle)>,
    /// Every regiment after the last tick, and after this one, by slot.
    last: Vec<Option<Last>>,
    now: Vec<Option<Last>>,
    /// Soldiers each regiment lost this tick to volleys, by handle.
    shot: Vec<(RegimentHandle, u32)>,
    /// A Siege's moments, in the order they happened.
    siege: Vec<SiegeMoment>,
    /// The defenders' walls and gates, once listed.
    works: Option<Vec<Work>>,
    /// Set once the Siege is decided, which ends its moments: the seconds
    /// that were then left on its clock, if it had any to run.
    decided: Option<Option<u32>>,
    fallen: Vec<FallenRegiment>,
    heroes: Vec<HeroDeeds>,
    happenings: Vec<Happening>,
    /// Every building after the last tick: its party, type and middle (one
    /// that has fallen is gone from the world when its event is read).
    standing: Vec<(StructureHandle, PlayerId, u16, Vec2)>,
}

/// The regiment `h` in a list kept by slot, if that slot still holds it.
fn by_slot<T: Copy>(
    list: &[Option<T>],
    h: RegimentHandle,
    handle: impl Fn(&T) -> RegimentHandle,
) -> Option<T> {
    list.get(h.index as usize)
        .copied()
        .flatten()
        .filter(|t| handle(t) == h)
}

impl Chronicle {
    pub fn new(players: usize) -> Chronicle {
        Chronicle {
            players: players.min(MAX_PARTIES),
            ..Chronicle::default()
        }
    }

    pub fn players(&self) -> usize {
        self.players
    }

    /// Take in the tick the world has just played.
    pub fn observe(&mut self, world: &World) {
        let tick = world.tick_count();
        self.bank(world);
        self.now.clear();
        self.now.resize(world.regiments.capacity(), None);
        for r in world.regiments.iter() {
            self.now[r.handle.index as usize] = Some(Last {
                handle: r.handle,
                owner: r.owner,
                unit: r.unit,
                at: v2(r.position),
                foe: world.regiments.foe_of(r.handle),
            });
        }
        self.read_events(world, tick);
        self.read_siege(world, tick);
        self.note_happenings(world, tick);
        std::mem::swap(&mut self.last, &mut self.now);
        self.close_quiet(tick);
        if tick > 0 && tick.is_multiple_of(SAMPLE_SECS * TICKS_PER_SECOND) {
            self.sample(world, tick);
        }
    }

    /// A Siege's moments of this tick.
    fn read_siege(&mut self, world: &World, tick: u32) {
        let Some(view) = world.siege_view() else {
            return;
        };
        if self.decided.is_some() {
            return;
        }
        // The deciding tick is still read; nothing after it is.
        if let Some(v) = world.verdict() {
            let clock = view.clock_end.filter(|_| !view.extra_time);
            let since = tick.saturating_sub(v.tick);
            self.decided = Some(clock_left(clock, world.battle_ticks(), since));
        }
        let works = self.works.get_or_insert_with(|| {
            let Some(structures) = world.structures() else {
                return Vec::new();
            };
            let buildings = structures.buildings();
            (structures.iter())
                .filter(|s| view.defends(s.owner))
                .filter_map(|s| {
                    let gate = s.gate.is_some();
                    let wall = buildings
                        .get(usize::from(s.building))
                        .is_some_and(|b| b.role == Role::Wall);
                    (gate || wall).then_some(Work {
                        handle: s.handle,
                        gate,
                        at: s.tile,
                    })
                })
                .collect()
        });
        let told =
            |list: &[SiegeMoment], same: fn(&SiegeFact) -> bool| list.iter().any(|m| same(&m.fact));
        for e in world.events() {
            let fact = match *e {
                Event::HoldingTaken { holding, by, from } => SiegeFact::Taken { holding, by, from },
                Event::Fallen { structure } => {
                    let Some(w) = works.iter().find(|w| w.handle == structure) else {
                        continue;
                    };
                    let at = w.at;
                    if w.gate {
                        if told(&self.siege, |f| matches!(f, SiegeFact::GateDown { .. })) {
                            continue;
                        }
                        SiegeFact::GateDown { at }
                    } else {
                        if told(&self.siege, |f| matches!(f, SiegeFact::Breach { .. })) {
                            continue;
                        }
                        SiegeFact::Breach { at }
                    }
                }
                Event::BeaconLit { .. } => SiegeFact::BeaconLit,
                Event::ReliefCame { regiments, .. } => SiegeFact::ReliefCame { regiments },
                Event::WayFound { .. } => SiegeFact::WayFound,
                Event::ActFallen { act } => SiegeFact::ActFallen { act },
                Event::LastMinute => SiegeFact::LastMinute,
                _ => continue,
            };
            self.siege.push(SiegeMoment { tick, fact });
        }
        if !told(&self.siege, |f| matches!(f, SiegeFact::KeepEntered)) && world.in_the_keep() {
            let fact = SiegeFact::KeepEntered;
            self.siege.push(SiegeMoment { tick, fact });
        }
    }

    /// Seconds left on a decided Siege's clock when it was decided, if it
    /// had a clock that had not run out.
    pub fn siege_left(&self) -> Option<u32> {
        self.decided.flatten()
    }

    /// A Siege's moments, in the order they happened.
    pub fn siege_moments(&self) -> &[SiegeMoment] {
        &self.siege
    }

    /// The Grub and Marrow player `p` takes in a minute, going by the last
    /// one, without lumps such as an order taken back. A young match counts
    /// what time there has been.
    pub fn income_rate(&self, p: PlayerId, tick: u32) -> [u32; 2] {
        let minute = 60 * TICKS_PER_SECOND;
        let seen = tick.saturating_sub(self.rates.since.unwrap_or(tick));
        let seen = seen.clamp(minute / 3, minute);
        [0, 1].map(|which| {
            let slots = self.rates.slots.iter();
            let sum: u32 = slots
                .filter_map(|s| s.get(usize::from(p)).map(|g| g[which]))
                .sum();
            sum * minute / seen
        })
    }

    /// Count what each player banked this tick: any rise in their Grub and
    /// Marrow (spending only ever lowers them).
    fn bank(&mut self, world: &World) {
        let Some(economy) = world.economy() else {
            return;
        };
        self.rates.turn_to(world.tick_count());
        for p in 0..self.players {
            let (grub, marrow) = economy.store(p as PlayerId);
            if let Some((was_grub, was_marrow)) = self.banked[p] {
                let rise = [
                    grub.saturating_sub(was_grub),
                    marrow.saturating_sub(was_marrow),
                ];
                self.gained[p] += rise[0] + rise[1];
                self.rates.add(p, rise);
            }
            self.banked[p] = Some((grub, marrow));
        }
    }

    fn read_events(&mut self, world: &World, tick: u32) {
        self.shot.clear();
        for e in world.events() {
            match *e {
                Event::Loosed {
                    volley, shooter, ..
                } => {
                    if let Some(r) = shooter.regiment() {
                        if self.volleys.len() == VOLLEYS {
                            self.volleys.pop_front();
                        }
                        self.volleys.push_back((volley, r));
                    }
                }
                Event::Landed {
                    volley,
                    target,
                    lost,
                    ..
                } => {
                    let k = self.volleys.iter().position(|v| v.0 == volley);
                    let shooter = k.and_then(|k| self.volleys.remove(k)).map(|v| v.1);
                    if lost > 0 {
                        // A tower's volley (or one long forgotten) kills
                        // too: nobody's kill, and not the melee foe's.
                        if let Some(shooter) = shooter {
                            self.credit(shooter, u32::from(lost));
                        }
                        self.shot.push((target, u32::from(lost)));
                    }
                }
                Event::Morale { regiment, from, to } if to.broken() && !from.broken() => {
                    if let Some(d) = self.deeds_of(regiment) {
                        d.routs += 1;
                    }
                }
                _ => {}
            }
        }
        // Losses after volleys, so the soldiers a volley killed are not
        // counted again for the melee foe.
        for e in world.events() {
            if let Event::Losses { regiment, lost } = *e {
                self.losses(regiment, u32::from(lost), tick);
            }
        }
    }

    fn happened(&mut self, tick: u32, at: Vec2, what: What) {
        if self.happenings.len() < MOST_KEPT {
            self.happenings.push(Happening { tick, at, what });
        }
    }

    /// The heroes' levels and falls, and what the whole field heard of.
    fn note_happenings(&mut self, world: &World, tick: u32) {
        for h in world.heroes() {
            if usize::from(h.owner) >= self.players {
                continue;
            }
            let known = (self.heroes.iter()).position(|d| (d.owner, d.unit) == (h.owner, h.unit));
            let k = known.unwrap_or_else(|| {
                self.heroes.push(HeroDeeds {
                    owner: h.owner,
                    unit: h.unit,
                    level: h.level,
                    falls: 0,
                    dead: false,
                });
                self.heroes.len() - 1
            });
            let d = &mut self.heroes[k];
            d.level = d.level.max(h.level);
            let fell = h.dead() && !d.dead;
            d.dead = h.dead();
            if fell {
                d.falls += 1;
                let (owner, unit) = (h.owner, h.unit);
                self.happened(tick, v2(h.at), What::HeroFell { owner, unit });
            }
        }
        for e in world.events() {
            let tile = |(x, y): (i32, i32)| Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            match *e {
                Event::GreatFlood { .. } => self.happened(tick, Vec2::ZERO, What::GreatFlood),
                Event::DamBurst { at, .. } => self.happened(tick, tile(at), What::DamBurst),
                // (Once a minute at most: it goes on breaking under an army.)
                Event::IceBroke { at }
                    if !(self.happenings.iter().rev())
                        .take_while(|h| h.tick + 60 * TICKS_PER_SECOND > tick)
                        .any(|h| h.what == What::IceBroke) =>
                {
                    self.happened(tick, tile(at), What::IceBroke);
                }
                Event::Fallen { structure } => {
                    let was = self.standing.iter().find(|s| s.0 == structure);
                    if let Some(&(_, owner, building, at)) = was
                        && usize::from(owner) < self.players
                    {
                        self.happened(tick, at, What::BuildingFell { owner, building });
                    }
                }
                _ => {}
            }
        }
        // (Buildings are few and seldom new: once a second is often enough,
        // and one that rose and fell within it is no loss to the tale.)
        if tick.is_multiple_of(TICKS_PER_SECOND) {
            self.standing.clear();
            if let Some(all) = world.structures() {
                self.standing.extend(all.iter().map(|s| {
                    let half = Vec2::new(f32::from(s.width), f32::from(s.depth)) * 0.5;
                    let at = Vec2::new(s.tile.0 as f32, s.tile.1 as f32) + half;
                    (s.handle, s.owner, s.building, at)
                }));
            }
        }
    }

    /// The deeds of `h`, started the first time it is named.
    fn deeds_of(&mut self, h: RegimentHandle) -> Option<&mut Deeds> {
        if let Some((_, k)) = by_slot(&self.deeds_at, h, |d| d.0) {
            return Some(&mut self.deeds[k]);
        }
        let r = self.find(h)?;
        if usize::from(r.owner) >= self.players {
            return None;
        }
        let slot = h.index as usize;
        if self.deeds_at.len() <= slot {
            self.deeds_at.resize(slot + 1, None);
        }
        self.deeds_at[slot] = Some((h, self.deeds.len()));
        self.deeds.push(Deeds {
            regiment: h,
            owner: r.owner,
            unit: r.unit,
            kills: 0,
            routs: 0,
            alive: true,
        });
        self.deeds.last_mut()
    }

    /// Where `h` stands now, or stood after the last tick if it is gone.
    fn find(&self, h: RegimentHandle) -> Option<Last> {
        by_slot(&self.now, h, |r| r.handle).or_else(|| by_slot(&self.last, h, |r| r.handle))
    }

    fn credit(&mut self, killer: RegimentHandle, n: u32) {
        if let Some(d) = self.deeds_of(killer) {
            d.kills += n;
        }
    }

    /// Regiment `h` lost `lost` soldiers this tick: the volleys' share is
    /// already credited, the rest goes to the foe it was fighting, and the
    /// deaths join a battle.
    fn losses(&mut self, h: RegimentHandle, lost: u32, tick: u32) {
        let Some(victim) = self.find(h) else {
            return;
        };
        let shot = (self.shot.iter())
            .filter(|s| s.0 == h)
            .map(|s| s.1)
            .sum::<u32>();
        let melee = lost.saturating_sub(shot);
        // The foe it fought after the last tick (a regiment wiped out this
        // tick has no foe now).
        let foe = by_slot(&self.last, h, |r| r.handle)
            .and_then(|r| r.foe)
            .or(victim.foe);
        if let Some(f) = foe
            && melee > 0
        {
            self.credit(f, melee);
        }
        let players = self.players;
        if by_slot(&self.now, h, |r| r.handle).is_none() {
            if let Some((_, k)) = by_slot(&self.deeds_at, h, |d| d.0) {
                self.deeds[k].alive = false;
            }
            if usize::from(victim.owner) < players && self.fallen.len() < MOST_KEPT {
                self.fallen.push(FallenRegiment {
                    tick,
                    owner: victim.owner,
                    unit: victim.unit,
                    at: victim.at,
                });
            }
        }
        let owner = usize::from(victim.owner);
        let foe_owner = foe.and_then(|f| self.find(f)).map(|f| usize::from(f.owner));
        // Only fights a player is in: a camp's creeps fighting nobody's
        // regiment is no battle of theirs.
        if owner >= players && foe_owner.is_none_or(|o| o >= players) {
            return;
        }
        self.join(
            victim,
            foe.filter(|_| foe_owner.is_some_and(|o| o < players)),
            lost,
            tick,
        );
    }

    /// Add `lost` deaths of `victim` (killed by `foe`, if a player's) to the
    /// battle under way nearest them, or start one.
    fn join(&mut self, victim: Last, foe: Option<RegimentHandle>, lost: u32, tick: u32) {
        let at = victim.at;
        let near = (self.open.iter().enumerate())
            .map(|(k, b)| (k, b.centre.distance(at)))
            .filter(|&(_, d)| d <= JOIN_TILES)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k);
        let k = near.unwrap_or_else(|| {
            self.open.push(Battle {
                first: tick,
                last: tick,
                centre: at,
                reach: 0.0,
                lost: [0; MAX_PARTIES],
                regiments: Vec::new(),
                fury: Fury::default(),
                spell: Fury {
                    tick,
                    ..Fury::default()
                },
            });
            self.open.len() - 1
        });
        let players = self.players;
        let b = &mut self.open[k];
        let before = b.killed() as f32;
        b.centre = (b.centre * before + at * lost as f32) / (before + lost as f32);
        b.reach = b.reach.max(b.centre.distance(at));
        b.last = tick;
        b.rage(at, lost, tick);
        b.lost[usize::from(victim.owner).min(MAX_PARTIES - 1)] += lost;
        let fought = (usize::from(victim.owner) < players).then_some(victim.handle);
        for h in fought.into_iter().chain(foe) {
            if !b.regiments.contains(&h) {
                b.regiments.push(h);
            }
        }
    }

    /// End the battles with no deaths for [`QUIET_SECS`], keeping only the
    /// big ones.
    fn close_quiet(&mut self, tick: u32) {
        let quiet = QUIET_SECS * TICKS_PER_SECOND;
        let mut i = 0;
        while i < self.open.len() {
            if tick.saturating_sub(self.open[i].last) < quiet {
                i += 1;
                continue;
            }
            let b = self.open.swap_remove(i);
            if b.killed() >= MIN_LOST {
                self.battles.push(b);
            }
        }
    }

    fn sample(&mut self, world: &World, tick: u32) {
        let mut s = Sample {
            tick,
            ..Sample::default()
        };
        let per_minute = 60 / SAMPLE_SECS;
        for p in 0..self.players {
            s.income[p] = std::mem::take(&mut self.gained[p]) * per_minute;
            if let Some(b) = world.bank(p as PlayerId) {
                s.supply[p] = b.supply_used;
            }
        }
        let units = world.units();
        for r in world.regiments.iter() {
            let p = usize::from(r.owner);
            if p >= self.players {
                continue;
            }
            let full = units
                .get(usize::from(r.unit))
                .map_or(1, |u| u.models.max(1));
            s.army[p] += match world.price_of(r.owner, r.unit) {
                Some((grub, marrow)) => (grub + marrow) * u32::from(r.models) / u32::from(full),
                None => u32::from(r.models),
            };
        }
        for p in 0..self.players {
            let men =
                |r: &gc_sim::RegimentView| usize::from(r.owner) == p && !world.is_worker(r.handle);
            let army: Vec<(Vec2, f32)> = (world.regiments.iter().filter(men))
                .map(|r| (v2(r.position), f32::from(r.models)))
                .collect();
            s.army_at[p] = gathering(&army);
        }
        self.samples.push(s);
    }

    /// The players' regiments killed to the last soldier, in the order they
    /// fell.
    pub fn fallen(&self) -> &[FallenRegiment] {
        &self.fallen
    }

    /// What each hired hero did, in the order they were first seen.
    pub fn heroes(&self) -> &[HeroDeeds] {
        &self.heroes
    }

    /// What the whole field heard of, in the order it happened.
    pub fn happenings(&self) -> &[Happening] {
        &self.happenings
    }

    /// Every battle kept, the biggest (most soldiers killed) first. One
    /// still under way counts if it is big enough already.
    pub fn biggest_battles(&self) -> Vec<&Battle> {
        let mut list: Vec<&Battle> = (self.battles.iter().chain(&self.open))
            .filter(|b| b.killed() >= MIN_LOST)
            .collect();
        list.sort_by_key(|b| (std::cmp::Reverse(b.killed()), b.first));
        list
    }

    /// The regiment that killed most, if any killed at all.
    pub fn deadliest(&self) -> Option<&Deeds> {
        (self.deeds.iter())
            .filter(|d| d.kills > 0)
            .max_by_key(|d| (d.kills, std::cmp::Reverse(d.regiment.index)))
    }

    /// The regiment that broke and ran most often, at least twice.
    pub fn most_routed(&self) -> Option<&Deeds> {
        (self.deeds.iter())
            .filter(|d| d.routs >= 2)
            .max_by_key(|d| (d.routs, std::cmp::Reverse(d.regiment.index)))
    }

    /// All the regiments' deeds, in the order they were first named.
    pub fn deeds(&self) -> &[Deeds] {
        &self.deeds
    }
}

/// The middle of the biggest gathering among regiments standing at these
/// places with so many soldiers each; `None` of none.
fn gathering(army: &[(Vec2, f32)]) -> Option<Vec2> {
    let near = |c: Vec2| {
        (army.iter()).filter(move |(at, _)| at.distance_squared(c) <= ARMY_TILES * ARMY_TILES)
    };
    let (heart, _) = (army.iter())
        .map(|&(c, _)| (c, near(c).map(|r| r.1).sum::<f32>()))
        .reduce(|a, b| if b.1 > a.1 { b } else { a })?;
    let (sum, men) = near(heart).fold((Vec2::ZERO, 0.0), |(s, n), &(at, m)| (s + at * m, n + m));
    Some(if men > 0.0 { sum / men } else { heart })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_left_is_what_it_was_at_the_verdict() {
        let s = TICKS_PER_SECOND;
        assert_eq!(clock_left(Some(100 * s), 60 * s, 0), Some(40));
        // Read later, it is no different.
        assert_eq!(clock_left(Some(100 * s), 90 * s, 30 * s), Some(40));
        assert_eq!(clock_left(Some(100 * s), 100 * s, 0), None);
        assert_eq!(clock_left(Some(100 * s), 130 * s, 0), None);
        assert_eq!(clock_left(None, 60 * s, 0), None);
    }

    #[test]
    fn an_army_is_its_biggest_gathering() {
        let v = Vec2::new;
        assert_eq!(gathering(&[]), None);
        let army = [
            (v(0.0, 0.0), 30.0),
            (v(100.0, 0.0), 20.0),
            (v(110.0, 0.0), 20.0),
        ];
        assert_eq!(gathering(&army), Some(v(105.0, 0.0)));
    }

    #[test]
    fn a_battle_is_pictured_at_its_deadliest_seconds() {
        let mut c = Chronicle::new(2);
        let t = TICKS_PER_SECOND;
        c.join(last(0, 0, 10.0), None, 5, t);
        c.join(last(0, 0, 12.0), None, 12, 10 * t);
        c.join(last(1, 1, 16.0), None, 12, 11 * t);
        c.join(last(0, 0, 10.0), None, 9, 20 * t);
        let fury = c.open[0].fury;
        assert_eq!((fury.tick, fury.killed), (11 * t, 24));
        assert!((fury.at.x - 14.0).abs() < 0.01);
    }

    fn last(index: u32, owner: PlayerId, x: f32) -> Last {
        Last {
            handle: RegimentHandle {
                index,
                generation: 0,
            },
            owner,
            unit: 0,
            at: Vec2::new(x, 0.0),
            foe: None,
        }
    }

    #[test]
    fn income_is_the_last_minutes_and_an_order_taken_back_is_none() {
        let mut c = Chronicle::new(2);
        let t = TICKS_PER_SECOND;
        for tick in 0..120 * t {
            c.rates.turn_to(tick);
            if tick % t == 0 {
                c.rates.add(1, [GRUB_LOAD, 0]);
            }
        }
        // The slot being filled is the twelfth, full on its last tick.
        assert_eq!(c.income_rate(1, 120 * t - 1), [60 * GRUB_LOAD, 0]);
        assert_eq!(c.income_rate(0, 120 * t - 1), [0, 0]);
        c.rates.add(1, [400, 100]);
        assert_eq!(c.income_rate(1, 120 * t - 1), [60 * GRUB_LOAD, 0]);
        // A minute with nothing coming in empties it.
        c.rates.turn_to(181 * t);
        assert_eq!(c.income_rate(1, 181 * t), [0, 0]);
    }

    #[test]
    fn deaths_close_together_are_one_battle_and_far_apart_two() {
        let mut c = Chronicle::new(2);
        let t = TICKS_PER_SECOND;
        c.join(last(0, 0, 10.0), None, 15, t);
        c.join(last(1, 1, 20.0), None, 15, 2 * t);
        c.join(last(2, 1, 100.0), None, 25, 3 * t);
        assert_eq!(c.open.len(), 2);
        assert_eq!(c.open[0].killed(), 30);
        assert_eq!(c.open[0].lost[..2], [15, 15]);
        assert!((c.open[0].centre.x - 15.0).abs() < 0.01);
        assert_eq!(c.open[0].regiments.len(), 2);
        let big = c.biggest_battles();
        assert_eq!(big[0].killed(), 30);
        assert_eq!(big[1].killed(), 25);
    }

    #[test]
    fn a_battle_ends_after_a_quiet_spell_and_a_skirmish_is_dropped() {
        let mut c = Chronicle::new(2);
        let t = TICKS_PER_SECOND;
        c.join(last(0, 0, 10.0), None, 30, t);
        c.join(last(1, 1, 200.0), None, 5, t);
        c.close_quiet(t + QUIET_SECS * t - 1);
        assert_eq!(c.open.len(), 2);
        c.close_quiet(t + QUIET_SECS * t);
        assert!(c.open.is_empty());
        assert_eq!(c.battles.len(), 1, "the five-soldier skirmish is dropped");
        // Deaths at the same spot after it ended start a new battle.
        c.join(last(0, 0, 10.0), None, 30, 100 * t);
        assert_eq!((c.battles.len(), c.open.len()), (1, 1));
        assert_eq!(c.open[0].watch_from(), 100 * t - LEAD_IN_SECS * t);
    }

    #[test]
    fn the_deadliest_and_the_most_routed_are_found() {
        let mut c = Chronicle::new(2);
        c.last = vec![
            Some(last(0, 0, 0.0)),
            Some(last(1, 1, 0.0)),
            Some(last(2, 1, 0.0)),
        ];
        let h = |i| RegimentHandle {
            index: i,
            generation: 0,
        };
        c.credit(h(0), 12);
        c.credit(h(1), 30);
        c.credit(h(0), 5);
        assert_eq!(
            c.deadliest().map(|d| (d.regiment.index, d.kills)),
            Some((1, 30))
        );
        assert!(c.most_routed().is_none());
        for _ in 0..3 {
            c.deeds_of(h(2)).unwrap().routs += 1;
        }
        assert_eq!(c.most_routed().map(|d| d.routs), Some(3));
    }
}
