//! The plates over regiments (docs/08-ui-ux.md#plates-over-regiments): which
//! regiments this view plates and what each plate says. `gc_ui::plates`
//! places and draws them.

use gc_sim::{MoraleState, RegimentHandle};
use gc_ui::plates::{HeroPlate, Plate, wanted};

use crate::Running;
use crate::hud::{card_state, health, order_of, project_ahead, troop_icon};

/// Past this camera distance the plates are the small ones. In Commander
/// View the flags stand in their place.
const FAR_FROM: f32 = 110.0;

impl Running {
    /// The plates of this frame, on the field `field` of a screen of
    /// `screen` UI pixels, and whose they are, sorted by slot. Only
    /// regiments the viewer's side can see have one: none under fog or
    /// lying hidden in cover.
    pub(crate) fn unit_plates(
        &self,
        view_proj: glam::Mat4,
        screen: (i32, i32),
        field: gc_ui::Rect,
        hovered: Option<RegimentHandle>,
    ) -> (Vec<Plate>, Vec<u32>) {
        let (mut plates, mut plated) = (Vec::new(), Vec::new());
        if self.ride.is_some() || self.commander {
            return (plates, plated);
        }
        let show = self.menu.settings().unit_plates;
        let side = self.sandbox.side;
        let far = self.camera.distance > FAR_FROM;
        let mut selected: Vec<u32> = (self.selected.regiments().iter())
            .map(|h| h.index)
            .collect();
        selected.sort_unstable();
        for r in self.world.regiments.iter() {
            let h = r.handle;
            let mine = r.owner == side;
            if !(mine || self.reveal_all || self.world.sees(side, h)) {
                continue;
            }
            let picked = selected.binary_search(&h.index).is_ok();
            let pointed = picked || hovered == Some(h);
            // Your own lying hidden carry their green flag alone.
            if self.world.hidden(h) && !pointed {
                continue;
            }
            let busy = r.engaged || r.morale != MoraleState::Steady;
            let worker = self.world.is_worker(h);
            if !wanted(show, self.input.alt, pointed, busy, worker) {
                continue;
            }
            let Some([x, y]) = project_ahead(view_proj, self.banner_top(&r), screen) else {
                continue;
            };
            let at = (x as i32, y as i32);
            if !field.contains(at.0, at.1) {
                continue;
            }
            let (left, full) = health(&self.world, h);
            let order = (picked && mine)
                .then(|| self.world.regiments.feedback(h))
                .flatten()
                .map(|f| order_of(f.doing));
            plates.push(Plate {
                at,
                team: crate::color_of(&self.parties, r.owner),
                icon: troop_icon(&self.units.stats[r.unit as usize]),
                picture: self.units.picture(r.unit),
                health: left as f32 / full.max(1) as f32,
                break_at: r.break_at,
                state: card_state(r.morale),
                rank: r.rank,
                hero: self.world.hero_of(h).map(|hero| HeroPlate {
                    level: hero.level,
                    hp: left,
                    max_hp: full,
                }),
                enemy: self.world.hostile(side, r.owner),
                selected: picked,
                order,
                fighting: r.engaged,
                far,
            });
            plated.push(h.index);
        }
        plated.sort_unstable();
        (plates, plated)
    }
}
