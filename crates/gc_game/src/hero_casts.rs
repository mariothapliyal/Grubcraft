//! A real hero's two abilities on the command grid (docs/44): A casts the
//! basic one, S the ultimate. One that needs a place or a foe is aimed with
//! the next click, like a faction power.

use gc_sim::abilities::{Aim, CastTarget};
use gc_sim::{Command, RegimentHandle};

use crate::hud::Armed;
use crate::{Running, buildings, from_fx_vec, fx_vec, person_cast, steer_predict, viewer};

impl Running {
    /// The one regiment in focus, when it is a hero of your side with a kit
    /// of abilities.
    pub fn hero_selected(&self) -> Option<RegimentHandle> {
        let &[h] = self.focused().as_slice() else {
            return None;
        };
        let hero = self.world.hero_of(h)?;
        (hero.kit.is_some()
            && self
                .world
                .stances()
                .can_command(self.sandbox.side, hero.owner))
        .then_some(h)
    }

    /// What each of hero `h`'s two abilities does, from its roster.
    pub fn ability_tips(&self, h: RegimentHandle) -> [&'static str; 2] {
        let none = "A hero ability.";
        let Some(kit) = self.world.hero_of(h).and_then(|hero| hero.kit) else {
            return [none; 2];
        };
        let name = kit.kit.hero_name();
        let entry = viewer::CATALOG.iter().find(|c| c.name == name);
        [0, 1].map(|i| entry.and_then(|c| c.abilities.get(i)).map_or(none, |a| a.2))
    }

    /// Hero `h`'s ability `slot` pressed: cast one that needs no aim, aim
    /// one that does, or say why it can't be cast. Pressing an aimed one
    /// again puts it down.
    pub fn hero_press(&mut self, h: RegimentHandle, slot: u8) {
        if self.hud.armed == Some(Armed::Cast(slot)) {
            self.hud.armed = None;
            return;
        }
        let Some(a) = self.world.hero_of(h).and_then(|hero| hero.ability(slot)) else {
            return;
        };
        if a.passive {
            self.refuse(format!("{} works by itself", a.name));
            return;
        }
        // In a Field Battle, an ability that moves Grub or raises the
        // Tithe's dead has nothing to work on.
        if self.world.can_cast(self.sandbox.side, h, slot) == Err(gc_sim::Refusal::NoBuildings) {
            return self.refuse(format!("{} works only in Conquest", a.name));
        }
        if a.aim == Aim::Hero {
            return self.send_cast(h, slot, CastTarget::Hero);
        }
        // A locked or cooling ability says so at once, before any aiming.
        if let Err(why) = self.world.can_cast(self.sandbox.side, h, slot) {
            return self.refuse(buildings::why(why).into());
        }
        self.hud.armed = Some(Armed::Cast(slot));
        let what = if a.aim == Aim::Point {
            "a place"
        } else {
            "an enemy regiment"
        };
        self.tell(format!(
            "{}: click {what} - Esc or right-click to cancel",
            a.name
        ));
    }

    /// The click after aiming ability `slot`: cast it at what was clicked.
    /// A click on nothing it can aim at leaves it aimed.
    pub fn finish_cast(&mut self, slot: u8) {
        let Some(h) = self.embodied().or_else(|| self.hero_selected()) else {
            self.hud.armed = None;
            return;
        };
        let Some(a) = self.world.hero_of(h).and_then(|hero| hero.ability(slot)) else {
            self.hud.armed = None;
            return;
        };
        let target = match a.aim {
            Aim::Point => self
                .ground_under_cursor()
                .map(|p| CastTarget::Point(fx_vec(p))),
            Aim::Regiment => self.enemy_under_cursor().map(CastTarget::Regiment),
            // Cast at once when pressed, never aimed.
            Aim::Hero => None,
        };
        // A hero steered by hand never walks to cast: the crosshair's point
        // is brought to the edge of reach, and a foe beyond it is told.
        let target = match (target, self.reach_of(h)) {
            (Some(target), Some((hero, true))) => {
                match self.in_reach(hero, target, a.range, a.name) {
                    Ok(t) => Some(t),
                    Err(say) => {
                        self.hud.armed = None;
                        self.refuse(say);
                        return;
                    }
                }
            }
            (target, _) => target,
        };
        if let Some(target) = target {
            self.hud.armed = None;
            if self.embodied() == Some(h) && steer_predict::is_blink(a.name) {
                self.person_blink();
            }
            self.send_cast(h, slot, target);
        }
    }

    /// Where hero `h` stands, and whether it is steered by hand now (a live
    /// steering record: the sim then refuses a cast out of reach).
    fn reach_of(&self, h: RegimentHandle) -> Option<(glam::Vec2, bool)> {
        self.embodied().filter(|e| *e == h)?;
        let at = from_fx_vec(self.world.regiments.position(h)?);
        let live = (self.world.steering_of(h)).is_some_and(|rec| rec.live(self.world.tick_count()));
        Some((at, live))
    }

    /// `target` as it can be sent from a hero at `hero` with `range`: a
    /// point clamped to reach, a regiment out of reach refused with words.
    fn in_reach(
        &self,
        hero: glam::Vec2,
        target: CastTarget,
        range: u8,
        name: &str,
    ) -> Result<CastTarget, String> {
        match target {
            CastTarget::Point(p) => {
                let at = person_cast::point_in_reach(hero, from_fx_vec(p), range);
                Ok(CastTarget::Point(fx_vec(at)))
            }
            CastTarget::Regiment(t) => {
                let there = self.world.regiments.position(t).map(from_fx_vec);
                match there.and_then(|p| person_cast::out_by(hero, p, range)) {
                    Some(by) => Err(person_cast::too_far_text(name, by)),
                    None => Ok(target),
                }
            }
            CastTarget::Hero => Ok(target),
        }
    }

    /// Put down an ability being aimed once its hero is no longer selected.
    pub fn drop_stale_cast(&mut self) {
        if matches!(self.hud.armed, Some(Armed::Cast(_)))
            && (self.embodied().or_else(|| self.hero_selected()).is_none()
                || self.watching.is_some())
        {
            self.hud.armed = None;
        }
    }

    fn send_cast(&mut self, h: RegimentHandle, slot: u8, target: CastTarget) {
        match self.world.cast_check(self.sandbox.side, h, slot, target) {
            Ok(()) => self.orders([Command::Cast {
                regiment: h,
                ability: slot,
                target,
            }]),
            Err(why) => self.refuse(buildings::why(why).into()),
        }
    }
}
