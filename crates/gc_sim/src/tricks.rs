//! What a troop does that its numbers don't say (docs/17-unit-rosters.md;
//! docs/50-next-level.md, wave 6b): the abilities the rosters give
//! regiments that work by themselves, with no order from the player.
//!
//! [`UnitStats::tricks`] is a set of `u64` bits, as the baked unit tables
//! hold it: the tricks a unit has ([`ABILITIES`]), and what it is to those
//! of others (armoured, a monster, in the air, crystal, tall). The rules
//! run where the thing they change is worked out:
//! - blows and volleys ([`crate::combat`]): [`RIDE_DOWN`], [`SCYTHING`],
//!   [`AUDIT`] and [`GLINT`] hit some targets harder, [`UNFEELING`] feels
//!   the flank and the rear less, and volleys that land leave [`ACID`],
//!   [`SPORES`] or fear ([`SCREAMING`]); a [`SALVO`] bursts over whoever
//!   stands near, friends too, and can't be aimed close;
//! - morale ([`crate::morale`]): enemies near [`TERROR`] or a
//!   [`DREAD_LIGHT`] lose heart each second, whoever [`TERROR`] charges
//!   does at once, and [`SWARM`] feels casualties less and a fallen hero
//!   more;
//! - buildings ([`crate::structures`]): [`SONIC_BEAM`] and [`REPOSSESS`];
//! - sight ([`crate::vision`]): [`HIGH_WATCH`], [`SCOUT`], [`ANTENNAE`],
//!   [`STEALTHY`] and [`TALL`];
//! - once a second here: [`MENDING`] and [`TUNING`] heal, [`STITCHED`] and
//!   [`DEVOUR`] eat, and [`KIAI`] is shouted; and at each death,
//!   [`SHATTER`] bursts.
//!
//! None of them stacks with another regiment's of the same kind: two
//! terrors are no worse than one, and two menders mend no faster.

use gc_fixed::Fx;

use crate::combat::{Block, Combat, REACH, Side, Whose, placement};
use crate::formation::MAX_MODELS;
use crate::heroes::full_hp;
use crate::regiments::Regiments;
use crate::research::{Effect, Lore};
use crate::vision::Vision;
use crate::{Stances, StateHasher, TICKS_PER_SECOND, UnitStats, World, morale};

/// Enemies within [`TERROR_TILES`] lose [`TERROR_DRAIN`] a second, and a
/// regiment it charges [`TERROR_SHOCK`] at once.
pub const TERROR: u64 = 1 << 0;
/// Enemies within [`DREAD_TILES`] lose [`DREAD_DRAIN`] a second.
pub const DREAD_LIGHT: u64 = 1 << 1;
/// Its blows on a broken regiment do [`RIDE_DOWN_PERCENT`].
pub const RIDE_DOWN: u64 = 1 << 2;
/// Blows and shots on its flank and rear do 120% and 140%.
pub const UNFEELING: u64 = 1 << 3;
/// Its volleys do [`AUDIT_PERCENT`] to [`ARMOURED`] targets.
pub const AUDIT: u64 = 1 << 4;
/// Its blows do [`SCYTHING_PERCENT`] to a [`MONSTER`].
pub const SCYTHING: u64 = 1 << 5;
/// Its volleys do [`GLINT_PERCENT`] to targets in the [`AIR`].
pub const GLINT: u64 = 1 << 6;
/// It hits buildings for [`SONIC_PERCENT`].
pub const SONIC_BEAM: u64 = 1 << 7;
/// A regiment its volleys hurt defends worse (see [`hit_by`]).
pub const ACID: u64 = 1 << 8;
/// A regiment its volleys hurt shoots worse (see [`hit_by`]).
pub const SPORES: u64 = 1 << 9;
/// A regiment its volleys hurt loses [`SCREAMING_SHOCK`].
pub const SCREAMING: u64 = 1 << 10;
/// Each of its dead bursts for [`SHATTER_HP`] on the enemies beside it.
pub const SHATTER: u64 = 1 << 11;
/// It takes back [`REPOSSESS_PERCENT`] of the Grub price of what it tears
/// down, blow by blow.
pub const REPOSSESS: u64 = 1 << 12;
/// It feels [`SWARM_CASUALTY_PERCENT`] of its casualties, and
/// [`SWARM_HERO_PERCENT`] of its side's hero falling.
pub const SWARM: u64 = 1 << 13;
/// In fog of war it sees [`HIGH_SIGHT`] tiles.
pub const HIGH_WATCH: u64 = 1 << 14;
/// Friends within [`MENDING_TILES`] who aren't fighting heal.
pub const MENDING: u64 = 1 << 15;
/// Friends of [`CRYSTAL`] within [`TUNING_TILES`] heal.
pub const TUNING: u64 = 1 << 16;
/// Its volleys burst over [`SALVO_BURST`], friends and all, and can't be
/// aimed within [`SALVO_NEAREST`].
pub const SALVO: u64 = 1 << 17;
/// It heals [`STITCHED_HP`] for each corpse it stands on.
pub const STITCHED: u64 = 1 << 18;
/// Every [`DEVOUR_TICKS`] it swallows [`DEVOURED`] of the regiment it
/// fights.
pub const DEVOUR: u64 = 1 << 19;
/// Once it fights, and every [`KIAI_TICKS`] after, it shouts.
pub const KIAI: u64 = 1 << 20;

/// The bits from here to [`ENGINE`] say what a unit is, not what it does.
pub const TARGETS: u32 = 24;
/// Heavy foot or cavalry.
pub const ARMOURED: u64 = 1 << TARGETS;
pub const MONSTER: u64 = 1 << (TARGETS + 1);
pub const AIR: u64 = 1 << (TARGETS + 2);
/// One of the Choir's crystal regiments.
pub const CRYSTAL: u64 = 1 << (TARGETS + 3);
/// A siege weapon or artillery piece: arrows do [`ENGINE_ARROW_PERCENT`]
/// to it and blades [`ENGINE_BLADE_PERCENT`], and its crew never runs (see [`crate::morale`]).
pub const ENGINE: u64 = 1 << (TARGETS + 4);

/// It spots a regiment hidden in cover or the dark from
/// [`SCOUT_PERCENT`] of the usual distance.
pub const SCOUT: u64 = 1 << 32;
/// Hidden, it is spotted only from [`STEALTHY_PERCENT`] of the usual
/// distance, and tall grass hides it on the march too.
pub const STEALTHY: u64 = 1 << 33;
/// It finds whoever hides within [`ANTENNAE_TILES`], however well.
pub const ANTENNAE: u64 = 1 << 34;
/// Riders, monsters and siege weapons: grass doesn't hide them, a wood
/// hides them only from beyond [`TALL_PERCENT`] of the usual distance, and
/// they see, and are seen, over lower rises (see [`crate::lines`]).
pub const TALL: u64 = 1 << 35;

/// What a unit does; the other bits say what it is.
pub const ABILITIES: u64 = ((KIAI << 1) - 1) | SCOUT | STEALTHY | ANTENNAE;

/// Every bit that means something.
pub const ALL: u64 = ABILITIES | ARMOURED | MONSTER | AIR | CRYSTAL | ENGINE | TALL;

/// Set on a hero's shots alone, never on a unit: arrows of its own kind.
const HERO_SHOT: u64 = 1 << 63;

/// How near [`TERROR`] is felt, edge to edge, in tiles.
pub const TERROR_TILES: i32 = 10;
/// Morale lost, in tenths of a point a second.
pub const TERROR_DRAIN: i32 = 10;
/// Morale points a regiment loses as [`TERROR`] charges home into it.
pub const TERROR_SHOCK: i16 = 10;
pub const DREAD_TILES: i32 = 8;
pub const DREAD_DRAIN: i32 = 15;
pub const RIDE_DOWN_PERCENT: u64 = 150;
pub const AUDIT_PERCENT: u64 = 130;
pub const SCYTHING_PERCENT: u64 = 130;
pub const GLINT_PERCENT: u64 = 150;
pub const SONIC_PERCENT: u64 = 300;
/// Melee defence each coat of acid costs, how many coats stick, and for
/// how long.
pub const ACID_DEFENCE: i32 = 10;
pub const ACID_COATS: u8 = 2;
pub const ACID_TICKS: u16 = 8 * TICKS_PER_SECOND as u16;
/// How true the volleys of a regiment in spores fly, and for how long.
pub const SPORES_PERCENT: u64 = 85;
pub const SPORES_TICKS: u16 = 6 * TICKS_PER_SECOND as u16;
/// Morale points each salvo costs whoever it hurts.
pub const SCREAMING_SHOCK: i16 = 4;
/// Hit points each man of glass that dies takes from an enemy regiment
/// within [`SHATTER_REACH`] of his.
pub const SHATTER_HP: u32 = 3;
pub const SHATTER_REACH: Fx = Fx::from_ratio(3, 2);
/// The most bursts on enemy regiments felt in a tick.
const SHATTER_MOST: usize = 64;
/// The most enemy regiments that hear a shout.
const HEARD_MOST: usize = 16;
/// How much of a building's Grub price tearing all of it down pays.
pub const REPOSSESS_PERCENT: u64 = 50;
/// What it is owed is kept in this many parts of a Grub.
pub(crate) const REPOSSESS_SCALE: u16 = 64;
pub const SWARM_CASUALTY_PERCENT: i32 = 70;
pub const SWARM_HERO_PERCENT: i16 = 150;
/// How far [`HIGH_WATCH`] sees in fog of war, in tiles (others:
/// [`crate::vision::SIGHT`]).
pub const HIGH_SIGHT: Fx = Fx::from_int(44);
pub const SCOUT_PERCENT: i32 = 200;
pub const STEALTHY_PERCENT: i32 = 50;
pub const TALL_PERCENT: i32 = 150;
pub const ANTENNAE_TILES: Fx = Fx::from_int(10);
pub const MENDING_TILES: i32 = 6;
/// Seconds between the hit points [`MENDING`] gives each wounded man.
pub const MENDING_SECONDS: u32 = 5;
pub const TUNING_TILES: i32 = 8;
pub const TUNING_SECONDS: u32 = 4;
/// What arrows do to a siege weapon, in percent: its timber and hide stop
/// most of them. Bolts, blasts, rockets, monsters, heroes and fire do all
/// they do to anyone.
pub const ENGINE_ARROW_PERCENT: u64 = 20;
/// What the blades of men and horses do to a siege weapon, in percent (see
/// [`timber_percent`]).
pub const ENGINE_BLADE_PERCENT: u64 = 50;
pub const SALVO_BURST: Fx = Fx::from_int(3);
/// What a burst does to the regiments beside its target, in percent of
/// what the salvo would do aimed at them.
pub const SALVO_PERCENT: u64 = 50;
pub const SALVO_NEAREST: Fx = Fx::from_int(10);
/// The most regiments beside its target a burst falls on.
pub(crate) const BURST_MOST: usize = 16;
pub const STITCHED_HP: u16 = 10;
/// How far from its middle a corpse is underfoot, in tiles.
pub const STITCHED_TILES: u8 = 2;
/// The most corpses it takes up in a second.
pub const STITCHED_MOST: u16 = 4;
pub const DEVOURED: u16 = 3;
pub const DEVOUR_HP: u16 = 40;
pub const DEVOUR_TICKS: u16 = 20 * TICKS_PER_SECOND as u16;
/// The shout: enemies within [`KIAI_TILES`] lose [`KIAI_SHOCK`] morale and
/// the shouters gain [`KIAI_HEART`].
pub const KIAI_TILES: i32 = 6;
pub const KIAI_SHOCK: i16 = 12;
pub const KIAI_HEART: i16 = 5;
pub const KIAI_TICKS: u16 = 45 * TICKS_PER_SECOND as u16;

/// Something a regiment did by itself worth telling the players about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Trick {
    /// It shouted ([`KIAI`]).
    Kiai,
    /// It swallowed men of the regiment it fights ([`DEVOUR`]).
    Devour,
}

/// Hash a set of tricks: nothing for none, and the upper half only when it
/// is in use, so what was recorded before it was hashes as it did.
pub(crate) fn hash_into(tricks: u64, h: &mut StateHasher) {
    if tricks != 0 {
        h.u32(tricks as u32);
        if tricks >> 32 != 0 {
            h.u32((tricks >> 32) as u32);
        }
    }
}

impl UnitStats {
    /// Whether it has any of these `tricks`, or is any of these targets.
    pub fn has(&self, tricks: u64) -> bool {
        self.tricks & tricks != 0
    }

    /// Morale points it loses when a hero of its side falls near it, of the
    /// `usual`.
    pub(crate) fn hero_shock(&self, usual: i16) -> i16 {
        if self.has(SWARM) {
            usual * SWARM_HERO_PERCENT / 100
        } else {
            usual
        }
    }

    /// How far it sees in fog of war on a clear day.
    pub fn sight(&self) -> Fx {
        if self.has(HIGH_WATCH) {
            HIGH_SIGHT
        } else {
            crate::vision::SIGHT
        }
    }
}

/// How far [`HIGH_WATCH`] sees what others see from `usual` away.
pub(crate) fn from_on_high(usual: Fx) -> Fx {
    usual * HIGH_SIGHT / crate::vision::SIGHT
}

/// What a blow by `a` (a `hero`?) does to `d`, in percent, for the tricks of
/// both; `broken`: `d` is running.
pub(crate) fn blow_percent(a: &UnitStats, hero: bool, d: &UnitStats, broken: bool) -> u64 {
    let mut percent = 100;
    // Men and horses hack slowly at a siege weapon's timber, but charging
    // horse rides down the crew of one that shoots.
    let ridden_down = d.range > Fx::ZERO && a.can_wedge();
    if d.has(ENGINE) && !hero && !a.has(MONSTER | ENGINE) && !ridden_down {
        percent = ENGINE_BLADE_PERCENT;
    }
    if broken && a.has(RIDE_DOWN) {
        percent = percent * RIDE_DOWN_PERCENT / 100;
    }
    if a.has(SCYTHING) && d.has(MONSTER) {
        percent = percent * SCYTHING_PERCENT / 100;
    }
    percent
}

/// The tricks a shot of `a`'s (a `hero`?) carries to where it lands.
pub(crate) fn of_shot(a: &UnitStats, hero: bool) -> u64 {
    if hero { a.tricks | HERO_SHOT } else { a.tricks }
}

/// What arrows with these `tricks` ([`of_shot`]) do to `d`, in percent: they
/// stick in a siege weapon's timber, but a hero's, a monster's or another
/// siege weapon's shots break it.
pub(crate) fn arrow_percent(tricks: u64, d: &UnitStats) -> u64 {
    if d.has(ENGINE) && tricks & (MONSTER | ENGINE | HERO_SHOT) == 0 {
        ENGINE_ARROW_PERCENT
    } else {
        100
    }
}

/// What a volley by `a` does to `d`, in percent, for the tricks of `a`.
pub(crate) fn volley_percent(a: &UnitStats, d: &UnitStats) -> u64 {
    if a.has(AUDIT) && d.has(ARMOURED) {
        AUDIT_PERCENT
    } else if a.has(GLINT) && d.has(AIR) {
        GLINT_PERCENT
    } else {
        100
    }
}

/// What a blow or a shot landing on this `side` of `d`, whose side knows
/// `lore`, does, in percent.
pub(crate) fn side_percent(d: &UnitStats, lore: Lore, side: Side) -> u64 {
    if !d.has(UNFEELING) && !lore.has(Effect::Flanks) {
        return side.damage_percent();
    }
    match side {
        Side::Front => 100,
        Side::Flank => 120,
        Side::Rear => 140,
    }
}

/// Regiment `j` was hurt by a volley of a unit with `tricks`: what else
/// the volley leaves on it.
pub(crate) fn hit_by(regs: &mut Regiments, j: usize, tricks: u64) {
    if tricks & ACID != 0 {
        regs.acid[j] = if regs.acid_left[j] > 0 {
            (regs.acid[j] + 1).min(ACID_COATS)
        } else {
            1
        };
        regs.acid_left[j] = ACID_TICKS;
    }
    if tricks & SPORES != 0 {
        regs.spores_left[j] = SPORES_TICKS;
    }
    if tricks & SCREAMING != 0 {
        morale::shake(regs, j, SCREAMING_SHOCK, morale::WHY_TERROR);
    }
}

impl Regiments {
    /// Melee defence acid has eaten away from regiment slot `i`.
    pub(crate) fn acid_cost(&self, i: usize) -> i32 {
        if self.acid_left[i] > 0 {
            ACID_DEFENCE * i32::from(self.acid[i])
        } else {
            0
        }
    }

    /// Regiment slot `i` tore `priced` / `full` of its price's worth off a
    /// building (see [`REPOSSESS`]).
    pub(crate) fn repossess(&mut self, i: usize, priced: u64, full: u64) {
        // To the nearest: a building takes hundreds of blows, and rounding
        // each down kept back a twentieth of the pay.
        let full = 100 * full;
        let owed = (priced * REPOSSESS_PERCENT * u64::from(REPOSSESS_SCALE) + full / 2) / full;
        self.repossessed[i] =
            self.repossessed[i].saturating_add(owed.min(u64::from(u16::MAX)) as u16);
    }

    /// How true regiment slot `i` shoots for spores, in percent.
    pub(crate) fn spores_percent(&self, i: usize) -> u64 {
        if self.spores_left[i] > 0 {
            SPORES_PERCENT
        } else {
            100
        }
    }
}

/// Every trick and target among the regiments on the field.
pub(crate) fn in_play(regs: &Regiments, units: &[UnitStats]) -> u64 {
    (0..regs.alive.len())
        .filter(|&i| regs.alive[i])
        .fold(0, |bits, i| bits | units[usize::from(regs.unit[i])].tricks)
}

/// Whether a regiment that isn't broken, of a unit with `trick`, stands
/// within `tiles` of regiment `i`, edge to edge, among `whose`, and counts
/// (`counts`).
fn near(
    regs: &Regiments,
    combat: &Combat,
    units: &[UnitStats],
    stances: &Stances,
    i: usize,
    (trick, tiles, whose): (u64, i32, Whose),
    counts: impl Fn(usize) -> bool,
) -> bool {
    let at = placement!(regs, stances);
    let me = Block::of(regs, units, i);
    let gap = Fx::from_int(tiles);
    let mut found = false;
    let reach = gap + me.radius() + combat.max_radius();
    combat.each_near(&at, me.centre, reach, whose, |j| {
        found = found
            || (j != i
                && regs.models[j] > 0
                && units[usize::from(regs.unit[j])].has(trick)
                && !regs.morale_state[j].broken()
                && counts(j)
                && me.touches(&Block::of(regs, units, j), gap));
    });
    found
}

/// Morale regiment `i` loses this second for the horrors near it, in
/// tenths of a point. `play` is what [`in_play`] says. A horror itself
/// fears no other, and nobody one his side can't see.
pub(crate) fn fear(
    regs: &Regiments,
    combat: &Combat,
    units: &[UnitStats],
    stances: &Stances,
    vision: &Vision,
    i: usize,
    play: u64,
) -> i32 {
    if play & (TERROR | DREAD_LIGHT) == 0
        || units[usize::from(regs.unit[i])].has(TERROR | DREAD_LIGHT)
    {
        return 0;
    }
    let foes = Whose::Foes(regs.owner[i], regs.band[i]);
    let near = |trick, tiles| {
        near(regs, combat, units, stances, i, (trick, tiles, foes), |j| {
            vision.sees(regs.owner[i], j, regs.owner[j])
        })
    };
    if play & DREAD_LIGHT != 0 && near(DREAD_LIGHT, DREAD_TILES) {
        DREAD_DRAIN
    } else if play & TERROR != 0 && near(TERROR, TERROR_TILES) {
        TERROR_DRAIN
    } else {
        0
    }
}

impl World {
    /// What regiments' tricks do by themselves this tick, once every blow,
    /// tower and trap has landed and before the tick's dead are buried and
    /// forgotten.
    pub(crate) fn tricks(&mut self) {
        let play = in_play(&self.regiments, &self.units);
        self.shatter();
        for i in 0..self.regiments.alive.len() {
            let regs = &self.regiments;
            if !regs.alive[i] || regs.models[i] == 0 {
                continue;
            }
            let stats = self.units[usize::from(regs.unit[i])];
            if stats.has(KIAI | DEVOUR) {
                self.by_itself(i, &stats);
            }
            if stats.has(REPOSSESS) {
                self.pay_repossessed(i);
            }
            // The rest looks once a second, each regiment on its own tick.
            if (play & (MENDING | TUNING | STITCHED) != 0
                || self.regiments.lore_of(i).has(Effect::Mending))
                && (self.tick + i as u32).is_multiple_of(TICKS_PER_SECOND)
            {
                self.heal(i, &stats, play);
            }
        }
    }

    /// The glass of this tick's dead bursts on every enemy regiment beside
    /// theirs, all at once: whose turn comes first makes no odds, and what
    /// falls to it bursts no further.
    fn shatter(&mut self) {
        let mut hits = [(0usize, 0u32); SHATTER_MOST];
        let mut n = 0;
        for i in 0..self.regiments.alive.len() {
            let regs = &self.regiments;
            if regs.deaths[i] == 0 || !self.units[usize::from(regs.unit[i])].has(SHATTER) {
                continue;
            }
            // (The dead of a regiment wiped out lie where it stood.)
            let me = Block::of(regs, &self.units, i);
            let hp = SHATTER_HP * u32::from(regs.deaths[i]);
            let at = placement!(regs, &self.stances);
            let reach = SHATTER_REACH + me.radius() + self.combat.max_radius();
            let foes = Whose::Foes(regs.owner[i], regs.band[i]);
            self.combat.each_near(&at, me.centre, reach, foes, |j| {
                if n < SHATTER_MOST
                    && regs.models[j] > 0
                    && me.touches(&Block::of(regs, &self.units, j), SHATTER_REACH)
                {
                    hits[n] = (j, hp);
                    n += 1;
                }
            });
        }
        for &(j, hp) in &hits[..n] {
            self.hurt(j, hp);
        }
    }

    /// Regiment `i`'s side is paid the whole Grub it has taken back.
    fn pay_repossessed(&mut self, i: usize) {
        let grub = self.regiments.repossessed[i] / REPOSSESS_SCALE;
        if grub == 0 {
            return;
        }
        self.regiments.repossessed[i] %= REPOSSESS_SCALE;
        let owner = self.regiments.owner[i];
        if let Some(c) = &mut self.conquest {
            c.economy
                .earn_grub(owner, u32::from(grub), &self.regiments, &c.units);
        }
    }

    /// Regiment `i` in a fight shouts, or swallows men, when it is ready to
    /// again.
    fn by_itself(&mut self, i: usize, stats: &UnitStats) {
        let regs = &mut self.regiments;
        regs.trick_wait[i] = regs.trick_wait[i].saturating_sub(1);
        if regs.trick_wait[i] > 0 || regs.morale_state[i].broken() || regs.cannot_act(i) {
            return;
        }
        let Some(j) = regs.foe(i) else {
            return;
        };
        if !Block::of(regs, &self.units, i).touches(&Block::of(regs, &self.units, j), REACH) {
            return;
        }
        let trick = if stats.has(KIAI) {
            regs.trick_wait[i] = KIAI_TICKS;
            morale::shift(regs, i, KIAI_HEART);
            let me = Block::of(regs, &self.units, i);
            let gap = Fx::from_int(KIAI_TILES);
            let reach = gap + me.radius() + self.combat.max_radius();
            let foes = Whose::Foes(regs.owner[i], regs.band[i]);
            let mut heard = [0usize; HEARD_MOST];
            let mut n = 0;
            let at = placement!(regs, &self.stances);
            self.combat.each_near(&at, me.centre, reach, foes, |k| {
                if n < HEARD_MOST && me.touches(&Block::of(regs, &self.units, k), gap) {
                    heard[n] = k;
                    n += 1;
                }
            });
            for &k in &heard[..n] {
                morale::shake(regs, k, KIAI_SHOCK, morale::WHY_TERROR);
            }
            Trick::Kiai
        } else {
            // Nobody swallows a monster or a hero, nor the last man.
            if self.units[usize::from(regs.unit[j])].has(MONSTER)
                || regs.hero_level[j] > 0
                || regs.models[j] <= DEVOURED
            {
                return;
            }
            regs.trick_wait[i] = DEVOUR_TICKS;
            let men = regs.kill_last(j, usize::from(DEVOURED));
            let full = full_hp(regs, stats, i);
            regs.mend(i, DEVOUR_HP * men, full);
            Trick::Devour
        };
        if !self.scratch {
            let regiment = self.regiments.handle(i);
            self.events.tricked(regiment, trick);
        }
    }

    /// Regiment `i`'s second: the hit points menders near it give it, and
    /// what it stitches onto itself.
    fn heal(&mut self, i: usize, stats: &UnitStats, play: u64) {
        let regs = &mut self.regiments;
        let full = full_hp(regs, stats, i);
        let second = (self.tick + i as u32) / TICKS_PER_SECOND;
        let friends = Whose::Friends(regs.owner[i]);
        let mended = |trick, tiles| {
            near(
                regs,
                &self.combat,
                &self.units,
                &self.stances,
                i,
                (trick, tiles, friends),
                |_| true,
            )
        };
        let mut hp = 0;
        if second.is_multiple_of(MENDING_SECONDS)
            && regs.engaged[i].is_none()
            && (regs.lore_of(i).has(Effect::Mending)
                || play & MENDING != 0 && mended(MENDING, MENDING_TILES))
        {
            hp += 1;
        }
        if stats.has(CRYSTAL)
            && play & TUNING != 0
            && second.is_multiple_of(TUNING_SECONDS)
            && mended(TUNING, TUNING_TILES)
        {
            hp += 1;
        }
        if stats.has(STITCHED)
            && let Some(c) = &mut self.conquest
        {
            let men = &regs.hp[i * MAX_MODELS as usize..][..usize::from(regs.models[i])];
            let missing = (men.iter())
                .map(|&h| full.saturating_sub(h))
                .max()
                .unwrap_or(0);
            let want = missing.div_ceil(STITCHED_HP).min(STITCHED_MOST);
            hp += STITCHED_HP * c.tithe.dig(regs.position[i], STITCHED_TILES, want);
        }
        if hp > 0 {
            regs.mend(i, hp, full);
        }
    }
}
