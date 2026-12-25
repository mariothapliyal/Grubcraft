//! Creep camps (docs/47-the-reach-lives.md, stage 1; docs/07, "Creep
//! camps"): Titan-spawn sleeping at their posts round the map, rules and
//! no mind.
//!
//! - **The party.** Creeps are regiments of the [`TITAN_SPAWN`] party,
//!   which fights every player and never the Grubfolk (see
//!   [`Stances::is_world`]). They never rout.
//! - **Asleep.** A camp sleeps at its post until a player's regiment comes
//!   within [`AGGRO_TILES`] of it ([`AGGRO_NIGHT_TILES`] in the dark), or
//!   one of its creeps is hurt while any player's regiment is within
//!   [`LEASH_TILES`]. Then the whole camp wakes.
//! - **Awake.** Each creep goes for the nearest player's regiment within
//!   the leash of the post. A creep that strays past the leash, or a camp
//!   with no foe left inside it, walks home.
//! - **Walking home.** Hurt on the way by a foe inside the leash, or with
//!   one coming within aggro reach, the camp turns and fights again. At
//!   home with no foe inside the leash its creeps heal
//!   [`HEAL_PERCENT`] of their full hit points a second.
//! - **Cleared.** When its last creep falls, the camp's loot goes to the
//!   player whose regiment stood nearest its post when it fell (a camp has
//!   no other way to know who fought it), and it never comes back.
//! - **Foreclose.** The Concord's power hands a camp that isn't awake to
//!   the caster for the power's duration: its creeps are the caster's
//!   regiments, to command as their own. Then they are the camp's again,
//!   their wounds healed (the fallen stay fallen), and walk home; the camp is still there to clear. Should they
//!   all fall in its service, the camp is gone and pays nobody.
//! - **No building near a camp.** Nothing is laid within [`GUARD_TILES`]
//!   of a camp that isn't cleared, and towers never shoot creeps (they
//!   can't reach a tower to answer it).
//!
//! The camps are looked at every [`LOOK_TICKS`]. Everything is reserved
//! when the Conquest starts; the camps are in the state hash.

use alloc::vec::Vec;

use gc_fixed::{Angle, Fx, FxVec2};

use crate::combat::Combat;
use crate::generals::near;
use crate::regiments::{Regiments, hash_handle};
use crate::stances::Stances;
use crate::{PlayerId, RegimentHandle, StateHasher, TICKS_PER_SECOND, TITAN_SPAWN, UnitId};

/// The most regiments one camp has.
pub const MAX_CAMP_REGIMENTS: usize = 4;
/// The most camps a map has.
pub const MAX_CAMPS: usize = 48;
/// A player's regiment this near a camp's post (centre to centre, tiles)
/// wakes it.
pub const AGGRO_TILES: i32 = 12;
/// The same in the dark: creeps sleep sounder at night.
pub const AGGRO_NIGHT_TILES: i32 = 6;
/// How far from its post a camp chases, in tiles: past the reach of any
/// bow, so a camp can always get at what shoots it from its post.
pub const LEASH_TILES: i32 = 32;
/// Nothing is built within this many tiles of a camp not yet cleared
/// (footprint middle to post): its aggro radius and a little, so no
/// building stands among sleeping creeps. Towers never shoot creeps, so
/// none can whittle a camp from beyond its reach.
pub const GUARD_TILES: i32 = AGGRO_TILES + 4;
/// What a creep at home with no foe near heals each second, in percent of
/// its full hit points (all of them in 20 seconds).
pub const HEAL_PERCENT: u32 = 5;
/// How often the camps are looked at: twice a second.
pub const LOOK_TICKS: u32 = TICKS_PER_SECOND / 2;

/// A camp as the map lays it out (see [`crate::ConquestSetup::camps`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CampSetup {
    /// Its post, in tiles.
    pub at: FxVec2,
    /// Its creeps, by unit type in the world's unit table; `None` past the
    /// last.
    pub creeps: [Option<UnitId>; MAX_CAMP_REGIMENTS],
    /// What clearing it pays.
    pub grub: u16,
    pub marrow: u16,
    /// The tier of item it drops (1 to 3), 0 for none.
    pub prize: u8,
    /// The Old Mouth's lair, the map's one boss camp.
    pub boss: bool,
}

/// What a camp is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mood {
    #[default]
    Asleep,
    Awake,
    /// Walking home, or at home after a fight, healing.
    Home,
    /// Its last creep has fallen.
    Cleared,
}

/// One camp in play.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Camp {
    pub(crate) setup: CampSetup,
    pub(crate) members: [Option<RegimentHandle>; MAX_CAMP_REGIMENTS],
    /// Where each creep stands at home.
    homes: [FxVec2; MAX_CAMP_REGIMENTS],
    pub(crate) mood: Mood,
    /// The hit points its creeps had at the last look, to see them hurt.
    hp: u32,
    /// The player whose regiment stood nearest its post at the last look
    /// that found one inside the leash.
    nearest: Option<PlayerId>,
    /// Who cleared it.
    pub(crate) cleared_by: Option<PlayerId>,
    /// The player its creeps serve (Foreclose), and the tick they stop.
    master: Option<(PlayerId, u32)>,
}

/// A camp as the screen and the computer players see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CampView {
    pub at: FxVec2,
    /// Its creeps' unit types, as it was laid out.
    pub creeps: [Option<UnitId>; MAX_CAMP_REGIMENTS],
    pub mood: Mood,
    /// Its creeps still standing.
    pub regiments: u8,
    pub grub: u16,
    pub marrow: u16,
    pub prize: u8,
    pub boss: bool,
    pub cleared_by: Option<PlayerId>,
    /// The player its creeps serve now (Foreclose).
    pub master: Option<PlayerId>,
}

impl CampView {
    /// Whether creeping or Foreclose may take it on: at rest, serving
    /// nobody.
    pub fn takeable(&self) -> bool {
        matches!(self.mood, Mood::Asleep | Mood::Home) && self.master.is_none()
    }
}

/// Every camp of the match.
#[derive(Clone, Debug, Default)]
pub(crate) struct Camps {
    pub(crate) list: Vec<Camp>,
    /// The prizes cleared camps dropped, not yet picked up.
    pub(crate) ground: crate::items::Ground,
}

impl Camps {
    pub(crate) fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub(crate) fn views<'a>(&'a self, regs: &'a Regiments) -> impl Iterator<Item = CampView> + 'a {
        self.list.iter().map(move |c| CampView {
            at: c.setup.at,
            creeps: c.setup.creeps,
            mood: c.mood,
            regiments: c.standing(regs).0,
            grub: c.setup.grub,
            marrow: c.setup.marrow,
            prize: c.setup.prize,
            boss: c.setup.boss,
            cleared_by: c.cleared_by,
            master: c.master.map(|(p, _)| p),
        })
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if self.list.is_empty() {
            return;
        }
        h.u32(self.list.len() as u32);
        for c in &self.list {
            h.u8(c.mood as u8);
            h.u32(c.hp);
            h.u8(c.nearest.unwrap_or(u8::MAX));
            h.u8(c.cleared_by.unwrap_or(u8::MAX));
            let (master, until) = c.master.unwrap_or((u8::MAX, 0));
            h.u8(master);
            h.u32(until);
            for m in c.members {
                hash_handle(h, m);
            }
        }
        self.ground.hash_into(h);
    }
}

impl Camp {
    /// See [`CampView::takeable`].
    pub(crate) fn takeable(&self) -> bool {
        matches!(self.mood, Mood::Asleep | Mood::Home) && self.master.is_none()
    }

    /// Its creeps still standing, and their hit points.
    fn standing(&self, regs: &Regiments) -> (u8, u32) {
        let mut n = 0;
        let mut hp = 0;
        for i in self.creeps(regs) {
            n += 1;
            hp += regs.hp_left(i);
        }
        (n, hp)
    }

    /// The slots of its creeps still standing and still its own (not
    /// serving someone, see Foreclose).
    pub(crate) fn creeps<'a>(&'a self, regs: &'a Regiments) -> impl Iterator<Item = usize> + 'a {
        self.members
            .iter()
            .flatten()
            .filter_map(|&h| regs.resolve(h))
            .filter(|&i| regs.owner[i] == TITAN_SPAWN && regs.models[i] > 0)
    }

    /// Whether any of its creeps is out serving someone (Foreclose).
    pub(crate) fn serving(&self, regs: &Regiments) -> bool {
        (self.members.iter().flatten())
            .filter_map(|&h| regs.resolve(h))
            .any(|i| regs.owner[i] != TITAN_SPAWN && regs.models[i] > 0)
    }

    /// Its creeps serving `master` are its own again, healed, and walk
    /// home.
    fn come_home(
        &self,
        regs: &mut Regiments,
        master: PlayerId,
        hp_per_model: impl Fn(UnitId) -> u16,
        moves: &mut Vec<Move>,
    ) {
        for (k, m) in self.members.iter().enumerate() {
            let Some(i) = m
                .and_then(|h| regs.resolve(h))
                .filter(|&i| regs.owner[i] == master && regs.models[i] > 0)
            else {
                continue;
            };
            change_hands(regs, i, TITAN_SPAWN);
            let full = hp_per_model(regs.unit[i]);
            regs.mend(i, full, full);
            moves.push(Move::Return(regs.handle(i), self.homes[k]));
        }
    }
}

/// Regiment slot `i` is `to`'s now: it stops what it was doing, forgets
/// the orders queued for it, and leaves any fight.
fn change_hands(regs: &mut Regiments, i: usize, to: PlayerId) {
    regs.vanish_from_fight(i);
    regs.halt(i);
    regs.fresh(regs.handle(i), None);
    regs.owner[i] = to;
    regs.band[i] = 0;
}

/// Where creep `k` of a camp at `at` stands at home: the first in the
/// middle, the rest round it.
pub(crate) fn home_of(at: FxVec2, k: usize) -> FxVec2 {
    const RING: [(i32, i32); MAX_CAMP_REGIMENTS] = [(0, 0), (6, 2), (-6, 2), (0, -6)];
    let (dx, dy) = RING[k];
    at + FxVec2::new(Fx::from_int(dx), Fx::from_int(dy))
}

/// What a camp's look decided for one of its creeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Move {
    Attack(RegimentHandle, RegimentHandle),
    Home(RegimentHandle, FxVec2),
    /// Back from serving someone (Foreclose): home, and looking about it
    /// afresh as a creep.
    Return(RegimentHandle, FxVec2),
    /// The camp of this number was cleared.
    Cleared(u16),
}

impl Camps {
    /// Set out the camps `setups` on the field: each creep at its home
    /// spot (where `spawn` finds room near it, which becomes its home),
    /// facing south. Creeps with no room are left out, and a camp with none.
    pub(crate) fn lay_out(
        setups: &[CampSetup],
        mut spawn: impl FnMut(UnitId, FxVec2, Angle) -> Option<(RegimentHandle, FxVec2)>,
    ) -> Camps {
        let mut list = Vec::with_capacity(setups.len().min(MAX_CAMPS));
        for s in setups.iter().take(MAX_CAMPS) {
            let mut camp = Camp {
                setup: *s,
                ..Camp::default()
            };
            for (k, unit) in s.creeps.iter().enumerate() {
                let Some(unit) = *unit else { continue };
                if let Some((h, home)) = spawn(unit, home_of(s.at, k), Angle::ZERO) {
                    camp.members[k] = Some(h);
                    camp.homes[k] = home;
                }
            }
            // A camp none of whose creeps found room is no camp at all.
            if camp.members.iter().any(Option::is_some) {
                list.push(camp);
            }
        }
        Camps {
            list,
            ground: crate::items::Ground::new(),
        }
    }

    /// One look at every camp (see the module docs) at tick `now`, `dark`
    /// at night.
    /// What its creeps are to do, and the camps cleared, go in `moves`.
    pub(crate) fn look(
        &mut self,
        regs: &mut Regiments,
        near_foes: &Foes,
        hp_per_model: impl Fn(UnitId) -> u16,
        dark: bool,
        now: u32,
        moves: &mut Vec<Move>,
    ) {
        // Those at home heal once a second.
        let heal = now.is_multiple_of(TICKS_PER_SECOND);
        let aggro = if dark { AGGRO_NIGHT_TILES } else { AGGRO_TILES };
        for (n, camp) in self.list.iter_mut().enumerate() {
            if camp.mood == Mood::Cleared {
                continue;
            }
            let post = camp.setup.at;
            if let Some((master, until)) = camp.master {
                let serving = camp.serving(regs);
                if serving && now < until {
                    continue;
                }
                camp.master = None;
                if serving {
                    camp.come_home(regs, master, &hp_per_model, moves);
                    camp.mood = Mood::Home;
                    camp.hp = camp.standing(regs).1;
                    continue;
                }
                // All fell serving: gone, and nobody cleared it.
                camp.nearest = None;
            }
            let (standing, hp) = camp.standing(regs);
            if standing == 0 {
                camp.mood = Mood::Cleared;
                camp.cleared_by = camp.nearest;
                moves.push(Move::Cleared(n as u16));
                continue;
            }
            let hurt = hp < camp.hp;
            camp.hp = hp;
            // The nearest player's regiment to the post, inside the leash.
            let foe = near_foes.nearest(regs, post, LEASH_TILES);
            if let Some(f) = foe {
                camp.nearest = Some(regs.owner[f]);
            }
            let close = foe.is_some_and(|f| near(regs.position[f], post, aggro));
            match camp.mood {
                Mood::Asleep | Mood::Home => {
                    if close || (hurt && foe.is_some()) {
                        camp.mood = Mood::Awake;
                    } else if camp.mood == Mood::Home && foe.is_none() && heal {
                        let mut slots = [usize::MAX; MAX_CAMP_REGIMENTS];
                        for (slot, i) in slots.iter_mut().zip(camp.creeps(regs)) {
                            *slot = i;
                        }
                        for i in slots.into_iter().filter(|&i| i != usize::MAX) {
                            let full = hp_per_model(regs.unit[i]);
                            let amount = (u32::from(full) * HEAL_PERCENT / 100).max(1) as u16;
                            regs.mend(i, amount, full);
                        }
                    }
                }
                Mood::Awake | Mood::Cleared => {}
            }
            if camp.mood != Mood::Awake {
                continue;
            }
            // Awake: home if any strayed past the leash or no foe is left.
            let strayed = camp
                .creeps(regs)
                .any(|i| !near(regs.position[i], post, LEASH_TILES));
            if strayed || foe.is_none() {
                camp.mood = Mood::Home;
                for (k, m) in camp.members.iter().enumerate() {
                    if let Some(h) = *m
                        && regs
                            .resolve(h)
                            .is_some_and(|i| regs.owner[i] == TITAN_SPAWN)
                    {
                        moves.push(Move::Home(h, camp.homes[k]));
                    }
                }
                continue;
            }
            for &h in camp.members.iter().flatten() {
                let Some(i) = regs.resolve(h) else { continue };
                if regs.owner[i] != TITAN_SPAWN {
                    continue;
                }
                let keeps = regs.attack_target[i]
                    .and_then(|t| regs.resolve(t))
                    .is_some_and(|t| {
                        regs.models[t] > 0
                            && !regs.morale_state[t].broken()
                            && near(regs.position[t], post, LEASH_TILES)
                    });
                if keeps {
                    continue;
                }
                if let Some(t) = near_foes
                    .nearest(regs, regs.position[i], LEASH_TILES * 2)
                    .filter(|&t| near(regs.position[t], post, LEASH_TILES))
                    .or(foe)
                {
                    moves.push(Move::Attack(h, regs.handle(t)));
                }
            }
        }
    }
}

/// The players' fighting regiments a camp's look can go for, with a
/// spatial grid to find them by.
pub(crate) struct Foes<'a> {
    pub(crate) combat: &'a Combat,
    pub(crate) stances: &'a Stances,
}

impl Foes<'_> {
    /// The player's fighting regiment nearest `at` within `tiles` (centre
    /// to centre), lowest slot first among equals.
    fn nearest(&self, regs: &Regiments, at: FxVec2, tiles: i32) -> Option<usize> {
        let r = u64::from(Fx::from_int(tiles).raw().unsigned_abs());
        let mut best: Option<(u64, usize)> = None;
        let slack = Fx::from_int(tiles) + self.combat.max_step();
        self.combat.near_enemies(at, slack, TITAN_SPAWN, |j| {
            if !regs.alive[j]
                || regs.models[j] == 0
                || !self.stances.rival(TITAN_SPAWN, regs.owner[j])
                || regs.morale_state[j].broken()
            {
                return;
            }
            let d = (regs.position[j] - at).length_sq_raw();
            if d <= r * r && best.is_none_or(|b| (d, j) < b) {
                best = Some((d, j));
            }
        });
        best.map(|(_, j)| j)
    }
}

impl Camps {
    /// The camp nearest `at` within `tiles` of its post that Foreclose can
    /// take: not cleared, not awake, not serving, with creeps standing.
    pub(crate) fn foreclosable(&self, regs: &Regiments, at: FxVec2, tiles: u8) -> Option<usize> {
        (self.list.iter().enumerate())
            .filter(|(_, c)| {
                c.takeable()
                    && c.creeps(regs).next().is_some()
                    && near(c.setup.at, at, i32::from(tiles))
            })
            .min_by_key(|(k, c)| ((c.setup.at - at).length_sq_raw(), *k))
            .map(|(k, _)| k)
    }

    /// Camp `k`'s creeps serve `player` until tick `until`; the slots of
    /// those handed over go in `out`.
    pub(crate) fn foreclose(
        &mut self,
        regs: &mut Regiments,
        k: usize,
        player: PlayerId,
        until: u32,
        out: &mut [usize; MAX_CAMP_REGIMENTS],
    ) -> usize {
        let camp = &mut self.list[k];
        let mut n = 0;
        for (slot, i) in out.iter_mut().zip(camp.creeps(regs)) {
            *slot = i;
            n += 1;
        }
        for &i in &out[..n] {
            change_hands(regs, i, player);
        }
        camp.master = Some((player, until));
        n
    }
}

impl crate::World {
    /// The camps' look (see the module docs), every [`LOOK_TICKS`], and
    /// what clearing one pays.
    pub(crate) fn tend_camps(&mut self) {
        if self.camps.is_empty() || !self.tick.is_multiple_of(LOOK_TICKS) {
            return;
        }
        let dark = self.daylight().dark();
        let heal = self.tick.is_multiple_of(TICKS_PER_SECOND);
        if heal {
            self.heroes.mend(&mut self.regiments, &self.units);
        }
        if !self.camps.ground.is_empty() {
            (self.heroes).pick_up(
                &mut self.camps.ground,
                &mut self.regiments,
                &self.units,
                &self.roster,
                &mut self.events,
            );
        }
        let mut moves = core::mem::take(&mut self.camp_moves);
        moves.clear();
        let units = &self.units;
        self.camps.look(
            &mut self.regiments,
            &Foes {
                combat: &self.combat,
                stances: &self.stances,
            },
            |unit| units.get(usize::from(unit)).map_or(1, |s| s.hp_per_model),
            dark,
            self.tick,
            &mut moves,
        );
        for &m in &moves {
            match m {
                Move::Attack(h, target) => {
                    self.regiments.attack(h, target);
                }
                Move::Cleared(camp) => self.camp_cleared(camp),
                Move::Home(h, home) | Move::Return(h, home) => {
                    if let (Move::Return(..), Some(i)) = (m, self.regiments.resolve(h)) {
                        self.vision
                            .start(&self.regiments, &self.units, &self.terrain, i);
                    }
                    self.march(
                        h,
                        crate::orders::Step::Move {
                            target: home,
                            facing: Some(Angle::ZERO),
                            files: 0,
                            pace: Fx::ZERO,
                            hunt: false,
                            brigade: 0,
                        },
                    );
                }
            }
        }
        self.camp_moves = moves;
    }

    /// Camp number `camp` was cleared: it drops its prize, pays whoever
    /// cleared it, and may be built near.
    fn camp_cleared(&mut self, camp: u16) {
        let c = &self.camps.list[usize::from(camp)];
        let (s, by) = (c.setup, c.cleared_by);
        self.events.camp_cleared(camp, by, s.at);
        // A camp spent serving a master is gone, prize and all.
        if let Some(item) = by.and_then(|_| crate::items::drop_of(s.prize, camp, self.tick)) {
            // At its first creep's home: open ground, where the post itself
            // may not be.
            let spot = (c.members.iter().zip(c.homes))
                .find_map(|(m, home)| m.map(|_| home))
                .unwrap_or(s.at);
            self.camps.ground.drop_at(item, spot);
        }
        if let Some(c) = &mut self.conquest {
            if let Some(p) = by {
                c.economy.refund(p, u32::from(s.grub), u32::from(s.marrow));
            }
            c.guarded.retain(|&at| at != s.at);
        }
        if let Some(p) = by {
            self.creeps_cleared_near(p, s.at);
        }
    }

    /// The creep camps (Conquest only; none on a map without them).
    pub fn camps(&self) -> impl Iterator<Item = CampView> + '_ {
        self.camps.views(&self.regiments)
    }

    /// The items cleared camps dropped, lying where they fell.
    pub fn items_on_ground(&self) -> impl Iterator<Item = &crate::items::Dropped> {
        self.camps.ground.iter()
    }
}
