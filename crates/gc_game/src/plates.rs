//! The plates over regiments (docs/08-ui-ux.md#plates-over-regiments): which
//! regiments this view plates and what each plate says. `gc_ui::plates`
//! places and draws them.

use gc_sim::events::{Event, Shooter};
use gc_sim::{MoraleState, RegimentHandle};
use gc_ui::hud::CardState;
use gc_ui::plates::{HeroPlate, Plate, wanted};

use crate::Running;
use crate::hud::{card_state, health, order_shown, project_ahead, troop_icon};

/// Past this camera distance the plates are the small ones. In Commander
/// View the flags stand in their place.
pub(crate) const FAR_FROM: f32 = 110.0;
/// Up to this camera distance the standard a shaken regiment plants reads on
/// the field, and its plate doesn't say the same again.
const STANDARD_READS: f32 = 50.0;
/// Ticks after its last shot, given or taken, that a regiment still counts
/// as fighting: what the slowest engine takes to loose again.
const FIRE_TICKS: u32 = 12 * gc_sim::TICKS_PER_SECOND;

/// When each regiment last shot or was shot at, by slot.
#[derive(Default)]
pub(crate) struct UnderFire(Vec<(u16, u32)>);

impl UnderFire {
    /// Note the shots among the last tick's `events`. Called once a tick.
    pub fn watch(&mut self, events: &[Event], tick: u32) {
        for e in events {
            match *e {
                Event::Loosed {
                    shooter, target, ..
                } => {
                    if let Shooter::Regiment(h) = shooter {
                        self.note(h, tick);
                    }
                    self.note(target, tick);
                }
                Event::Landed { target, .. } => self.note(target, tick),
                Event::Struck { by, .. } => self.note(by, tick),
                _ => {}
            }
        }
    }

    fn note(&mut self, h: RegimentHandle, tick: u32) {
        let slot = h.index as usize;
        if self.0.len() <= slot {
            self.0.resize(slot + 1, (0, u32::MAX));
        }
        self.0[slot] = (h.generation, tick);
    }

    /// Whether `h` shot or was shot at lately. A tick after `tick` (a replay
    /// wound back) is not lately.
    fn lately(&self, h: RegimentHandle, tick: u32) -> bool {
        (self.0.get(h.index as usize)).is_some_and(|&(generation, at)| {
            generation == h.generation
                && tick
                    .checked_sub(at)
                    .is_some_and(|since| since <= FIRE_TICKS)
        })
    }
}

impl Running {
    /// Fill `out` with the plates of this frame, on the field `field` of a
    /// screen of `screen` UI pixels, in the regiments' order. `picked` are
    /// the slots of those selected, sorted. Only regiments the viewer's side
    /// can see have one: none under fog or lying hidden in cover.
    pub(crate) fn unit_plates(
        &self,
        view_proj: glam::Mat4,
        screen: (i32, i32),
        field: gc_ui::Rect,
        hovered: Option<RegimentHandle>,
        picked: &[u32],
        out: &mut Vec<Plate>,
    ) {
        out.clear();
        if self.ride.is_some() || self.commander {
            return;
        }
        let show = self.menu.settings().unit_plates;
        let (side, alt) = (self.sandbox.side, self.input.alt);
        let tick = self.world.tick_count();
        let far = self.camera.distance > FAR_FROM;
        let standards = self.camera.distance <= STANDARD_READS;
        for r in self.world.regiments.iter() {
            let h = r.handle;
            let mine = r.owner == side;
            if !(mine || self.reveal_all || self.world.sees(side, h)) {
                continue;
            }
            let selected = picked.binary_search(&h.index).is_ok();
            let pointed = selected || hovered == Some(h);
            let busy =
                r.engaged || r.morale != MoraleState::Steady || self.hud.under_fire.lately(h, tick);
            let worker = self.world.is_worker(h);
            if !wanted(show, alt, pointed, busy, worker) {
                continue;
            }
            // Your side's lying hidden carry their green flag alone, unless
            // asked for.
            if !(pointed || alt) && !self.world.hostile(side, r.owner) && self.world.hidden(h) {
                continue;
            }
            let Some([x, y]) = project_ahead(view_proj, self.banner_top(&r), screen) else {
                continue;
            };
            let at = (x as i32, y as i32);
            if !field.contains(at.0, at.1) {
                continue;
            }
            let enemy = self.world.stances().fights(side, 0, r.owner, r.band);
            let (left, full) = health(&self.world, h);
            let order = (selected && mine)
                .then(|| self.world.regiments.feedback(h))
                .flatten()
                .map(|f| order_shown(&self.world, h, f.doing));
            out.push(Plate {
                id: h.index,
                at,
                team: crate::color_of(&self.parties, r.owner),
                icon: troop_icon(&self.units.stats[r.unit as usize]),
                picture: self.units.picture(r.unit),
                health: left as f32 / full.max(1) as f32,
                // An enemy's would tell of a general near it, seen or not.
                break_at: Some(r.break_at)
                    .filter(|at| (1..100).contains(at) && (!enemy || self.reveal_all)),
                // Workers plant no standard.
                state: if standards && !worker {
                    CardState::Steady
                } else {
                    card_state(r.morale)
                },
                rank: r.rank,
                hero: (self.world.hero_of(h)).map(|hero| HeroPlate {
                    level: hero.level,
                    hp: left,
                }),
                enemy,
                selected,
                order,
                fighting: busy,
                far,
                last_seen: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shot_marks_both_ends_for_a_while_and_not_the_slots_next_regiment() {
        let h = |index, generation| RegimentHandle { index, generation };
        let mut fire = UnderFire::default();
        fire.note(h(7, 1), 100);
        assert!(fire.lately(h(7, 1), 100 + FIRE_TICKS));
        assert!(!fire.lately(h(7, 1), 101 + FIRE_TICKS));
        // A replay wound back, another regiment in the slot, one never shot.
        assert!(!fire.lately(h(7, 1), 99));
        assert!(!fire.lately(h(7, 2), 100));
        assert!(!fire.lately(h(3, 0), 100));
        assert!(!fire.lately(h(900, 0), 100));
    }
}
