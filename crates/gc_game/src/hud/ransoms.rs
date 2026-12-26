//! Handing a regiment to an ally, and prisoners ransomed, taken in or put
//! to death.

use gc_match::battle::party_name;
use gc_sim::PlayerId;

use crate::conquest_card::short_words;
use crate::{Running, sounds};

/// Seconds after a first click on Execute that a second one confirms it.
const EXECUTE_CONFIRM_SECONDS: f32 = 3.0;

impl Running {
    /// The allies `side` could hand its army to: same team, still in it.
    fn allies_of(&self, side: PlayerId) -> Vec<PlayerId> {
        (0..self.parties.len() as PlayerId)
            .filter(|&p| p != side && !self.world.hostile(side, p) && !self.world.is_out(p))
            .collect()
    }

    /// The Hand over button's label, tooltip and whether the army is with
    /// an ally now; `None` when there is nobody to hand it to.
    pub(super) fn handover_text(&self, side: PlayerId) -> Option<(String, String, bool)> {
        if self.watching.is_some() {
            return None;
        }
        let allies = self.allies_of(side);
        let with = self.world.stances().commander(side);
        if allies.is_empty() && with == side {
            return None;
        }
        let next = self.next_commander(side, &allies);
        let name = |p| party_name(&self.parties, p);
        let tip = if next == side {
            format!("Your army is with {}. Click to take it back.", name(with))
        } else if with == side {
            format!(
                "Give your whole army to {}, who then commands it. Click again to cycle, and once more to take it back.",
                name(next)
            )
        } else {
            format!(
                "Your army is with {}. Click to pass it to {}.",
                name(with),
                name(next)
            )
        };
        let label = if with == side {
            "Hand over".to_string()
        } else {
            format!("With {}", name(with))
        };
        Some((label, tip, with != side))
    }

    /// The next lot of `side`'s soldiers an enemy holds prisoner (see
    /// `gc_sim::prisoners`): who holds it, its unit, and its price and size.
    fn next_ransom(&self, side: PlayerId) -> Option<(PlayerId, u16, (u32, u32, u16))> {
        let held = (self.world.prisoners_held().iter()).find(|h| h.owner == side)?;
        let price = self.world.ransom_price(side, held.captor, held.unit)?;
        Some((held.captor, held.unit, price))
    }

    /// The Ransom button's label, tooltip and whether `side` can pay;
    /// `None` while no enemy holds any of their soldiers.
    pub(super) fn ransom_text(&self, side: PlayerId) -> Option<(String, String, bool)> {
        if self.watching.is_some() {
            return None;
        }
        let (from, unit, (grub, marrow, lot)) = self.next_ransom(side)?;
        let held: u32 = (self.world.prisoners_held().iter())
            .filter(|h| h.owner == side)
            .map(|h| u32::from(h.soldiers))
            .sum();
        let name = self
            .units
            .names
            .get(usize::from(unit))
            .map_or("soldiers", String::as_str);
        let cost = if marrow > 0 {
            format!("{grub} Grub and {marrow} Marrow")
        } else {
            format!("{grub} Grub")
        };
        let tip = format!(
            "{} holds {held} of your soldiers prisoner, and they work for them. Click to buy back {lot} {name} for {cost}, paid to {}: they come out at your main building with their rank. Needs the supply for one regiment.",
            party_name(&self.parties, from),
            party_name(&self.parties, from)
        );
        let can = self
            .world
            .bank(side)
            .is_some_and(|b| b.grub >= grub && b.marrow >= marrow)
            && self.world.can_take_back(side, unit);
        Some((format!("Ransom {held}"), tip, can))
    }

    /// The Ransom button: buy back the next lot.
    pub(super) fn ransom_next(&mut self) {
        let side = self.sandbox.side;
        let Some((from, unit, (grub, marrow, _))) = self.next_ransom(side) else {
            return;
        };
        if self.watching.is_some() {
            return;
        }
        let have = self.world.bank(side).map(|b| [b.grub, b.marrow]);
        if let Some(why) = have.and_then(|have| short_words(have, [grub, marrow])) {
            return self.refuse(why);
        }
        self.human_orders.push(gc_sim::PlayerCommand {
            player: side,
            command: gc_sim::Command::Ransom { from, unit },
        });
        self.ui_sound(sounds::UiSound::Move);
    }

    /// The next lot of prisoners `side` holds: whose, its unit, and its
    /// recruiting price and size.
    fn next_recruit(&self, side: PlayerId) -> Option<(PlayerId, u16, (u32, u32, u16))> {
        let held = (self.world.prisoners_held().iter()).find(|h| h.captor == side)?;
        let price = self.world.recruit_price(side, held.owner, held.unit)?;
        Some((held.owner, held.unit, price))
    }

    /// `side`'s stockade holding the most prisoners (the first of those
    /// equal), and how many it holds.
    fn fullest_stockade(&self, side: PlayerId) -> Option<(gc_sim::StructureHandle, u32)> {
        let held = self.world.prisoners_held();
        let mut best: Option<(gc_sim::StructureHandle, u32)> = None;
        for h in held.iter().filter(|h| h.captor == side) {
            let n: u32 = (held.iter())
                .filter(|g| g.captor == side && g.stockade == h.stockade)
                .map(|g| u32::from(g.soldiers))
                .sum();
            if best.is_none_or(|(_, m)| n > m) {
                best = Some((h.stockade, n));
            }
        }
        best
    }

    /// The Recruit and Execute buttons' labels, tooltips and whether each
    /// can be clicked; `None` while `side` holds no prisoners.
    #[allow(clippy::type_complexity)]
    pub(super) fn captor_texts(
        &self,
        side: PlayerId,
    ) -> (
        Option<(String, String, bool)>,
        Option<(String, String, bool)>,
    ) {
        if self.watching.is_some() {
            return (None, None);
        }
        let Some((from, unit, (grub, marrow, lot))) = self.next_recruit(side) else {
            return (None, None);
        };
        let held: u32 = (self.world.prisoners_held().iter())
            .filter(|h| h.captor == side)
            .map(|h| u32::from(h.soldiers))
            .sum();
        let name = self
            .units
            .names
            .get(usize::from(unit))
            .map_or("soldiers", String::as_str);
        let cost = if marrow > 0 {
            format!("{grub} Grub and {marrow} Marrow")
        } else {
            format!("{grub} Grub")
        };
        let tip = format!(
            "You hold {held} prisoners, and they work for you. Click to take {lot} of {}'s {name} into your army for {cost}: they stand up at the stockade with their rank, at half their morale, and are never reinforced. Needs the supply for one regiment.",
            party_name(&self.parties, from)
        );
        let can = self
            .world
            .bank(side)
            .is_some_and(|b| b.grub >= grub && b.marrow >= marrow)
            && self.world.room_for(side, unit);
        let recruit = Some((format!("Recruit {lot}"), tip, can));
        let armed = self
            .execute_armed
            .is_some_and(|until| self.puppets.time() < until);
        let execute = self.fullest_stockade(side).map(|(_, n)| {
            (
                if armed {
                    format!("Sure? Execute {n}")
                } else {
                    format!("Execute {n}")
                },
                format!(
                    "Put the {n} prisoners at your fullest stockade to death (click twice). Their owners can never ransom them, and from then on their regiments never give themselves up to you: they fight to the last."
                ),
                true,
            )
        });
        (recruit, execute)
    }

    /// The Recruit button: take the next lot of prisoners into the army.
    pub(super) fn recruit_next(&mut self) {
        let side = self.sandbox.side;
        let Some((from, unit, (grub, marrow, _))) = self.next_recruit(side) else {
            return;
        };
        if self.watching.is_some() {
            return;
        }
        let have = self.world.bank(side).map(|b| [b.grub, b.marrow]);
        if let Some(why) = have.and_then(|have| short_words(have, [grub, marrow])) {
            return self.refuse(why);
        }
        self.human_orders.push(gc_sim::PlayerCommand {
            player: side,
            command: gc_sim::Command::Recruit { from, unit },
        });
        self.ui_sound(sounds::UiSound::Move);
    }

    /// The Execute button: put the prisoners at the fullest stockade to
    /// death, on a second click within [`EXECUTE_CONFIRM_SECONDS`].
    pub(super) fn execute_fullest(&mut self) {
        let side = self.sandbox.side;
        let Some((stockade, _)) = self.fullest_stockade(side) else {
            return;
        };
        if self.watching.is_some() {
            return;
        }
        // It can't be undone: the first click only asks.
        let now = self.puppets.time();
        if !self.execute_armed.is_some_and(|until| now < until) {
            self.execute_armed = Some(now + EXECUTE_CONFIRM_SECONDS);
            self.ui_sound(sounds::UiSound::Move);
            return;
        }
        self.execute_armed = None;
        self.human_orders.push(gc_sim::PlayerCommand {
            player: side,
            command: gc_sim::Command::Execute { stockade },
        });
        self.ui_sound(sounds::UiSound::Move);
    }

    /// Who a click on Hand over gives the army to: the first ally, then each
    /// next one, then back to `side` itself.
    fn next_commander(&self, side: PlayerId, allies: &[PlayerId]) -> PlayerId {
        let with = self.world.stances().commander(side);
        if with == side {
            return allies.first().copied().unwrap_or(side);
        }
        let next = allies.iter().position(|&a| a == with).map(|i| i + 1);
        next.and_then(|i| allies.get(i)).copied().unwrap_or(side)
    }

    /// The Hand over button: pass the army to the next ally, or take it back.
    pub(super) fn hand_over_next(&mut self) {
        if self.watching.is_some() {
            return;
        }
        let side = self.sandbox.side;
        let to = self.next_commander(side, &self.allies_of(side));
        self.human_orders.push(gc_sim::PlayerCommand {
            player: side,
            command: gc_sim::Command::HandOver { to },
        });
        self.ui_sound(sounds::UiSound::Move);
        let msg = if to == side {
            "You command your army again".to_string()
        } else {
            format!("Your army now answers to {}", party_name(&self.parties, to))
        };
        self.tell(msg);
    }
}
