//! The men of a regiment: each one's hit points, his wounds, and where he
//! stands.

use gc_fixed::{Angle, Fx, FxVec2};

use crate::bodies::Body;
use crate::formation::MAX_MODELS;
use crate::regiments::{ABOUT_FACE_TICKS, Regiments};
use crate::reinforce::Refill;
use crate::{Formation, UnitStats};

impl Regiments {
    /// Take `amount` hit points off the regiment, from the back ranks forward:
    /// the last slot loses hit points first, and each soldier who falls takes
    /// the next one's place in the damage. Returns soldiers lost.
    pub(crate) fn take_damage(&mut self, i: usize, amount: u32) -> u16 {
        self.take_damage_hp(i, amount).0
    }

    /// Slot `i` runs onto points (stakes, a spike pit): it falls into
    /// disorder, `each` hit points for every soldier of its front rank are
    /// taken off it, and it is gone if that leaves nobody.
    pub(crate) fn onto_points(&mut self, i: usize, each: u32) {
        let front = u32::from(self.files[i].min(self.models[i]));
        self.disorder(i);
        self.take_damage(i, each * front);
        if self.models[i] == 0 {
            self.despawn(self.handle(i));
        }
    }

    /// The last `count` soldiers of slot `i` are killed (drowned, say),
    /// never the last one standing: how many.
    pub(crate) fn kill_last(&mut self, i: usize, count: usize) -> u16 {
        let models = usize::from(self.models[i]);
        let count = count.min(models.saturating_sub(1));
        let hp = &self.hp[i * MAX_MODELS as usize..][..models];
        let lost: u32 = hp.iter().rev().take(count).map(|&h| u32::from(h)).sum();
        self.take_damage(i, lost)
    }

    /// Each wounded soldier of slot `i` gets `amount` hit points back, up
    /// to `full`.
    pub(crate) fn mend(&mut self, i: usize, amount: u16, full: u16) {
        let models = usize::from(self.models[i]);
        let general = self.general[i].map(usize::from);
        let hp = &mut self.hp[i * MAX_MODELS as usize..][..models];
        for (k, h) in hp.iter_mut().enumerate() {
            // A general is tougher than his men (see `generals`).
            let full = if general == Some(k) {
                (u32::from(full) * crate::generals::GENERAL_HP_PERCENT / 100)
                    .min(u32::from(u16::MAX)) as u16
            } else {
                full
            };
            if *h < full {
                *h = h.saturating_add(amount).min(full);
            }
        }
    }

    /// A new soldier of `hp` hit points joins slot `i` at the back, up to
    /// its full strength (see [`crate::reinforce`]). A rank that was short
    /// only for want of men widens back towards its frontage, and a wedge
    /// stays three deep.
    pub(crate) fn add_soldier(&mut self, i: usize, hp: u16) {
        let k = self.models[i];
        debug_assert!(k < self.full_models[i].min(MAX_MODELS), "a full regiment");
        if k >= self.full_models[i].min(MAX_MODELS) {
            return;
        }
        self.hp[i * MAX_MODELS as usize + usize::from(k)] = hp;
        self.men[i * MAX_MODELS as usize + usize::from(k)] = Body::default();
        self.models[i] = k + 1;
        if self.files[i] == k && self.files[i] < self.frontage[i] {
            self.files[i] = k + 1;
        }
        self.keep_wedge(i);
    }

    /// A wedge stays a wedge, three deep, as its riders fall or join.
    fn keep_wedge(&mut self, i: usize) {
        if self.formation[i] == Formation::Wedge {
            let files = Formation::Wedge.files(0, self.models[i]);
            (self.files[i], self.frontage[i]) = (files, files);
        }
    }

    /// The last `count` soldiers of slot `i` lose `amount` hit points
    /// each, none of them below one: hurt, not killed (a fall, say).
    pub(crate) fn wound_last(&mut self, i: usize, count: usize, amount: u32) {
        let models = usize::from(self.models[i]);
        let hp = &mut self.hp[i * MAX_MODELS as usize..][..models];
        let mut bled = 0u16;
        for h in hp.iter_mut().rev().take(count) {
            let lose = (*h - 1).min(amount.min(u32::from(u16::MAX)) as u16);
            *h -= lose;
            bled = bled.saturating_add(lose);
        }
        self.bleed(i, bled, 0);
    }

    /// [`Regiments::take_damage`], also telling the hit points taken (less
    /// than `amount` when the regiment had fewer left).
    pub(crate) fn take_damage_hp(&mut self, i: usize, mut amount: u32) -> (u16, u32) {
        // Untouchable (see [`crate::abilities`]).
        if self.untouchable_left[i] > 0 {
            return (0, 0);
        }
        let asked = amount;
        let before = self.models[i];
        let hp = &mut self.hp[i * MAX_MODELS as usize..][..MAX_MODELS as usize];
        let mut bled = 0u16;
        while amount > 0 && self.models[i] > 0 {
            let k = self.models[i] as usize - 1;
            if u32::from(hp[k]) > amount {
                hp[k] -= amount as u16;
                bled = bled.saturating_add(amount as u16);
                amount = 0;
            } else {
                amount -= u32::from(hp[k]);
                bled = bled.saturating_add(hp[k]);
                hp[k] = 0;
                if self.general[i] == Some(k as u8) {
                    self.general[i] = None;
                }
                self.models[i] -= 1;
            }
        }
        let lost = before - self.models[i];
        self.bleed(i, bled, lost);
        (lost, asked - amount)
    }

    /// Regiment `i`'s hit points at full strength (at least 1).
    pub(crate) fn full_hp(&self, i: usize, stats: &UnitStats) -> u32 {
        u32::from(self.full_models[i].max(1))
            * (u32::from(stats.hp_per_model.max(1)) + u32::from(self.hp_bonus[i]))
    }

    /// Regiment `i`'s men's bodies, by formation slot (see [`crate::bodies`]).
    pub(crate) fn men_of(&self, i: usize) -> &[Body] {
        &self.men[i * MAX_MODELS as usize..][..MAX_MODELS as usize]
    }

    pub(crate) fn men_of_mut(&mut self, i: usize) -> &mut [Body] {
        &mut self.men[i * MAX_MODELS as usize..][..MAX_MODELS as usize]
    }

    /// Note where every regiment stands at the start of a tick (see
    /// `was_at`).
    pub(crate) fn mark_positions(&mut self) {
        self.was_at.copy_from_slice(&self.position);
    }

    /// Slot `i` is all at once at `to`, not having walked there (put down,
    /// dragged, thrown, washed ashore): nothing it dug or gained on the way
    /// goes with it.
    pub(crate) fn jump_to(&mut self, i: usize, to: FxVec2) {
        self.position[i] = to;
        self.was_at[i] = to;
        self.dug[i] = 0;
    }

    /// How far regiment `i` has moved this tick so far: nothing after a
    /// jump of more than a tile (placed, or swept along).
    pub(crate) fn moved(&self, i: usize) -> FxVec2 {
        let d = self.position[i] - self.was_at[i];
        if d.length_sq_raw() > Fx::ONE.raw() as u64 * Fx::ONE.raw() as u64 {
            FxVec2::ZERO
        } else {
            d
        }
    }

    /// How far soldier `k` of regiment `i` stands off his slot: nothing
    /// while it sleeps (see [`crate::bodies`]).
    pub(crate) fn off_slot(&self, i: usize, k: u16) -> FxVec2 {
        if self.awake[i] == 0 {
            return FxVec2::ZERO;
        }
        self.men[i * MAX_MODELS as usize + usize::from(k).min(MAX_MODELS as usize - 1)].offset()
    }

    /// Soldier `k` of regiment `i`'s hit points.
    pub(crate) fn hp_mut(&mut self, i: usize, k: u8) -> &mut u16 {
        &mut self.hp[i * MAX_MODELS as usize + usize::from(k)]
    }

    /// Soldiers `a` and `b` of regiment `i` change places.
    pub(crate) fn swap_men(&mut self, i: usize, a: u8, b: u8) {
        let base = i * MAX_MODELS as usize;
        self.hp.swap(base + usize::from(a), base + usize::from(b));
        // Each takes his drift off his slot with him, and walks from
        // where he stood.
        self.men.swap(base + usize::from(a), base + usize::from(b));
        self.came_from(i, a, b);
        self.came_from(i, b, a);
    }

    /// Soldier now in slot `to` of regiment `i` came from slot `from`: while
    /// it is awake he walks over from there (see [`crate::bodies`]).
    fn came_from(&mut self, i: usize, to: u8, from: u8) {
        let body = &mut self.men[i * MAX_MODELS as usize + usize::from(to)];
        if self.awake[i] > 0 && body.from == 0 {
            body.from = from + 1;
        }
    }

    /// Slot `i` faces about: it turns half round where it stands, and its
    /// men's places turn with it, so the rear rank is the front and every
    /// man keeps his ground (the general then steps back to his post, see
    /// [`crate::generals`]). It then stands
    /// [`ABOUT_FACE_TICKS`] while they turn.
    pub(super) fn face_about(&mut self, i: usize) {
        let n = usize::from(self.models[i]);
        self.facing[i] = self.facing[i].wrapping_add(Angle::HALF);
        self.hp[i * MAX_MODELS as usize..][..n].reverse();
        self.men[i * MAX_MODELS as usize..][..n].reverse();
        // Every man keeps his ground: none walks from another slot.
        for b in &mut self.men[i * MAX_MODELS as usize..][..n] {
            b.from = 0;
        }
        self.general[i] = self.general[i].map(|g| (n - 1 - usize::from(g)) as u8);
        self.about_left[i] = ABOUT_FACE_TICKS;
        self.abouts[i] = self.abouts[i].wrapping_add(1);
        self.run_up[i] = 0;
    }

    /// Take `damage` hit points off soldier `k` of regiment `i`. Each time
    /// that kills the man in slot `k`, the soldier in the last slot steps up
    /// into his place and takes what the blow had to spare. Returns soldiers
    /// lost.
    pub(crate) fn wound(&mut self, i: usize, k: u16, mut damage: u16) -> u16 {
        if self.untouchable_left[i] > 0 {
            return 0;
        }
        let hp = &mut self.hp[i * MAX_MODELS as usize..][..MAX_MODELS as usize];
        let k = k as usize;
        let mut lost = 0;
        let mut bled = 0;
        while damage > 0 && k < self.models[i] as usize {
            if hp[k] > damage {
                hp[k] -= damage;
                bled += damage;
                break;
            }
            damage -= hp[k];
            bled += hp[k];
            let last = self.models[i] as usize - 1;
            // A general who falls is gone; one in the last slot steps up
            // into the gap with everyone else's.
            if self.general[i] == Some(k as u8) {
                self.general[i] = None;
            } else if self.general[i] == Some(last as u8) {
                self.general[i] = Some(k as u8);
            }
            hp[k] = hp[last];
            hp[last] = 0;
            // The man from the last slot steps up into the gap, as his hit
            // points do, taking his drift off his slot with him.
            self.men
                .swap(i * MAX_MODELS as usize + k, i * MAX_MODELS as usize + last);
            self.men[i * MAX_MODELS as usize + last] = Body::default();
            let stepped_up = &mut self.men[i * MAX_MODELS as usize + k];
            if self.awake[i] > 0 && stepped_up.from == 0 {
                stepped_up.from = last as u8 + 1;
            }
            self.models[i] -= 1;
            lost += 1;
        }
        self.bleed(i, bled, lost);
        lost
    }

    /// Books `bled` hit points and `lost` soldiers taken off regiment `i`.
    fn bleed(&mut self, i: usize, bled: u16, lost: u16) {
        self.keep_wedge(i);
        self.files[i] = self.files[i].min(self.models[i]).max(1);
        self.bled[i] = self.bled[i].saturating_add(bled);
        self.losses[i] = self.losses[i].saturating_add(lost);
        // Hurt: no new soldiers until it has stood quiet again.
        if bled > 0 || lost > 0 {
            self.refill[i] = Refill::Idle;
        }
        self.deaths[i] = self.deaths[i].saturating_add(lost);
    }
}
