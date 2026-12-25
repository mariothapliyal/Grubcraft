//! The men themselves: their cries as they die and strain, bodies falling,
//! horses, and the footfalls and swings of the hero in first person.

use super::{PRI_ARROWS, PRI_BLOWS, PRI_CRY, Sounds, Voice, hash01};
use crate::from_fx_vec;
use gc_audio::SoundId;
use gc_sim::events::Event;
use gc_sim::{RegimentHandle, TICKS_PER_SECOND, World};
use glam::Vec2;

/// Ticks before the same regiment is heard to lose a man again (0.6 s).
const DEATH_COOLDOWN: u32 = TICKS_PER_SECOND * 3 / 5;
/// Ticks between death cries across the field, on average (5 a second), and
/// how many may come at once.
const DEATH_GAP: u32 = TICKS_PER_SECOND / 5;
const DEATH_BURST: u32 = 2;
/// Losing this many at once is heard as two cries.
const DEATHS_TWO: u16 = 3;
/// A second cry comes up to this much later, in seconds.
const DEATH_STAGGER: f32 = 0.5;
/// A death cry's gain, at least and at most.
const DEATH_GAIN: (f32, f32) = (0.6, 0.8);
/// The body lands this long after the cry, in seconds, and how loud.
const FALL_AFTER: (f32, f32) = (0.25, 0.6);
const FALL_GAIN: f32 = 0.4;
/// Dying men are cut off after a charge and before a horn.
const PRI_DEATH: u8 = 120;
/// Places men were last seen to die, kept this long, for the crows.
const DEAD_SPOTS: usize = 8;
const DEAD_FOR: u32 = 90 * TICKS_PER_SECOND;

/// Ticks between neighs, at least (1.5 s), and how often a mounted regiment
/// neighs: in ticks of a charge, and in times it loses men.
const NEIGH_GAP: u32 = TICKS_PER_SECOND * 3 / 2;
const NEIGH_CHARGING: f32 = 0.05;
const NEIGH_LOSING: f32 = 0.33;
const NEIGH_GAIN: f32 = 0.6;

/// The shares of blows heard with a grunt, and of blows turned aside heard
/// cutting the air first, and how loud each is.
const STRAIN_SHARE: f32 = 0.2;
const STRAIN_GAIN: f32 = 0.3;
const SWING_SHARE: f32 = 0.33;
const SWING_GAIN: f32 = 0.35;

/// In first person: a rattle of armour every this many steps, or one more,
/// and a grunt every this many swings.
const RATTLE_EVERY: u32 = 2;
const STRAIN_EVERY: u32 = 3;

/// At most one every `gap` ticks on average, `burst` at once.
#[derive(Clone, Copy, Default)]
pub(super) struct Limiter {
    /// The tick the next one is due, if they came evenly.
    due: u32,
}

impl Limiter {
    pub(super) fn admit(&mut self, tick: u32, gap: u32, burst: u32) -> bool {
        // A replay wound back leaves no debt.
        if self.due > tick + gap * (burst + 1) {
            self.due = tick;
        }
        if self.due >= tick + gap * burst {
            return false;
        }
        self.due = self.due.max(tick) + gap;
        true
    }
}

/// What the men's sounds remember between ticks.
#[derive(Default)]
pub(super) struct Men {
    deaths: Limiter,
    neighs: Limiter,
    /// Where men were seen to die, and when.
    dead: [Option<(Vec2, u32)>; DEAD_SPOTS],
    next_dead: usize,
}

impl Men {
    /// Whether men died within `reach` tiles of `focus` not long ago.
    pub(super) fn dead_near(&self, focus: Vec2, reach: f32, tick: u32) -> bool {
        (self.dead.iter().flatten())
            .any(|&(at, when)| tick.wrapping_sub(when) < DEAD_FOR && at.distance(focus) < reach)
    }

    fn fell(&mut self, at: Vec2, tick: u32) {
        self.dead[self.next_dead] = Some((at, tick));
        self.next_dead = (self.next_dead + 1) % DEAD_SPOTS;
    }
}

/// A number from 0 to 1 that differs by the tick and by `salt`.
pub(super) fn chance(tick: u32, salt: u32) -> f32 {
    crate::puppets::mix(tick, salt, 0, 0)
}

/// From `range.0` to `range.1` by `r` (0 to 1).
pub(super) fn between(range: (f32, f32), r: f32) -> f32 {
    range.0 + (range.1 - range.0) * r
}

/// How many death cries `lost` men at once are heard as (`wiped`: they were
/// the last).
fn cries_for(lost: u16, wiped: bool) -> u32 {
    if lost >= DEATHS_TWO || wiped { 2 } else { 1 }
}

impl Sounds {
    /// `regiment` lost `lost` men: a cry or two and the bodies falling, if
    /// the player sees it. A regiment wiped out is heard where it was last.
    pub(super) fn losses(
        &mut self,
        world: &World,
        regiment: RegimentHandle,
        lost: u16,
        heard: bool,
        shown: &impl Fn(RegimentHandle) -> bool,
        voice: &impl Fn(gc_sim::UnitId) -> Option<Voice>,
    ) {
        let tick = world.tick_count();
        let live = world.regiments.get(regiment);
        // A cocoon opened into a form of fewer soldiers, or a hireling gone
        // home: nobody died.
        let seen = self.seen[regiment.index as usize].filter(|s| s.handle == regiment);
        let changed = |r: &gc_sim::RegimentView| {
            seen.is_some_and(|s| s.unit.is_some_and(|unit| unit != r.unit))
        };
        let gone_home =
            |e: &Event| matches!(*e, Event::MercenaryLeft { regiment: r, .. } if r == regiment);
        if live.as_ref().is_some_and(changed) || world.events().iter().any(gone_home) {
            return;
        }
        let known = match live {
            Some(r) if shown(regiment) => voice(r.unit).map(|v| (from_fx_vec(r.position), v)),
            Some(_) => None,
            None => seen.and_then(|s| s.last),
        };
        let Some((at, v)) = known else {
            return;
        };
        if !heard || lost == 0 {
            return;
        }
        self.men.fell(at, tick);
        self.hushed = false;
        if !self.in_earshot(at, 1.0) {
            return;
        }
        if v.mounted && chance(tick, regiment.index) < NEIGH_LOSING {
            self.neigh(tick, at);
        }
        let seen = self.seen_mut(regiment);
        if tick < seen.death_quiet {
            return;
        }
        seen.death_quiet = tick + DEATH_COOLDOWN;
        let faction = v.faction.index() as u8;
        for i in 0..cries_for(lost, live.is_none()) {
            if !self.men.deaths.admit(tick, DEATH_GAP, DEATH_BURST) {
                break;
            }
            let salt = regiment.index * 4 + i;
            let after = if i == 0 {
                0.0
            } else {
                DEATH_STAGGER * chance(tick, salt + 1)
            };
            let gain = between(DEATH_GAIN, chance(tick, salt + 2));
            let id = SoundId::death(faction);
            self.play_after(id, at, gain, 1.0, PRI_DEATH, 1.0, after);
            let fall = after + between(FALL_AFTER, chance(tick, salt + 3));
            self.play_after(SoundId::BodyFall, at, FALL_GAIN, 1.0, PRI_DEATH, 1.0, fall);
        }
    }

    /// A mounted regiment charging at `at` neighs now and then.
    pub(super) fn charging_horses(&mut self, tick: u32, index: u32, at: Vec2) {
        if chance(tick, index + 17) < NEIGH_CHARGING {
            self.neigh(tick, at);
        }
    }

    fn neigh(&mut self, tick: u32, at: Vec2) {
        if self.in_earshot(at, 1.0) && self.men.neighs.admit(tick, NEIGH_GAP, 1) {
            self.play_at(SoundId::Neigh, at, NEIGH_GAIN, 1.2, PRI_CRY);
        }
    }

    /// The effort behind a blow at `at` by a man of `faction`: now and then
    /// his grunt, and (for one turned aside) the weapon cutting the air.
    pub(super) fn effort(&self, at: Vec2, faction: u8, turned: bool) {
        if hash01(at + Vec2::splat(3.7)) < STRAIN_SHARE {
            let id = SoundId::strain(faction);
            self.play_at(id, at, STRAIN_GAIN, super::HIT_REACH, PRI_BLOWS);
        }
        if turned && hash01(at + Vec2::splat(9.1)) < SWING_SHARE {
            let id = SoundId::Swing;
            self.play_at(id, at, SWING_GAIN, super::HIT_REACH, PRI_BLOWS);
        }
    }

    /// The held hero's foot came down: a step, and now and then his armour.
    pub(super) fn footfall(&self, sprint: bool) {
        let n = self.steps.get().wrapping_add(1);
        self.steps.set(n);
        let (gain, speed) = if sprint { (0.4, 1.1) } else { (0.25, 1.0) };
        self.emit(SoundId::Step, gain, 0.0, PRI_ARROWS, 0.0, speed, 0.0);
        let every = RATTLE_EVERY + u32::from(chance(n / RATTLE_EVERY, 5) < 0.5);
        if n.is_multiple_of(every) {
            let id = SoundId::Rattle;
            self.emit(id, gain * 0.5, 0.0, PRI_ARROWS, 0.0, 1.0, 0.0);
        }
    }

    /// The held hero swung: the weapon through the air, and now and then
    /// his grunt.
    pub(super) fn own_swing(&self, faction: u8) {
        let n = self.swings.get().wrapping_add(1);
        self.swings.set(n);
        self.emit(SoundId::Swing, 0.5, 0.0, PRI_BLOWS, 0.0, 1.0, 0.0);
        if n.is_multiple_of(STRAIN_EVERY) {
            let id = SoundId::strain(faction);
            self.emit(id, 0.45, 0.0, PRI_BLOWS, 0.0, 1.0, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deaths_are_held_to_five_a_second() {
        let mut limiter = Limiter::default();
        let heard = (0..10 * TICKS_PER_SECOND)
            .flat_map(|tick| [tick; 4])
            .filter(|&tick| limiter.admit(tick, DEATH_GAP, DEATH_BURST))
            .count();
        assert!((50..=52).contains(&heard), "{heard}");
        // Wound back, it sounds at once.
        assert!(limiter.admit(0, DEATH_GAP, DEATH_BURST));
    }

    #[test]
    fn more_lost_are_more_cries_and_the_dead_are_remembered_a_while() {
        assert_eq!(cries_for(1, false), 1);
        assert_eq!(cries_for(5, false), 2);
        assert_eq!(cries_for(1, true), 2);
        let mut men = Men::default();
        men.fell(Vec2::new(5.0, 5.0), 100);
        assert!(men.dead_near(Vec2::ZERO, 20.0, 101));
        assert!(!men.dead_near(Vec2::ZERO, 2.0, 101));
        assert!(!men.dead_near(Vec2::ZERO, 20.0, 100 + DEAD_FOR));
    }
}
