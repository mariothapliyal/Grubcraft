//! Parley with a hamlet (docs/08-ui-ux.md, "Parley"): clicking a hamlet's
//! garrison or its green opens a panel beside the command card that says how
//! the hamlet counts you and offers up to four actions on the grid keys: Buy
//! Marrow and Sell Marrow (one lot of 100 Grub), and a gift of 100 or 500
//! Grub. Each button shows its likely answer before you click, from the
//! simulation's own checks (`World::barter_check`, `World::gift_check`), so
//! the answer is a rule you can read, not a dice roll. Nothing pauses and
//! nothing pops up. The orders are `Command::Barter` and `Command::Gift`.
//!
//! It also keeps the peace on the battlefield: a right-click on the garrison
//! of a hamlet that is not Hostile to you only moves your troops there, and
//! an explicit attack on one asks to be clicked twice, with the cost said
//! first.

use std::time::Instant;

use gc_sim::hamlets::{LOT_GRUB, Quote, Refused, TRADE_TILES};
use gc_sim::{Command, PlayerCommand, RegimentHandle};
use gc_ui::hud::{GRID_SLOTS, SlotState};
use gc_ui::icons::Icon;
use gc_ui::parley::ParleyPanel;

use crate::hamlet_marks::{self, ATTACK_WARNING, CONFIRM_SECS};
use crate::{Running, from_fx_vec};

/// The grid slots the actions take: Q, W, E and R.
pub const SLOT_BUY: usize = 0;
pub const SLOT_SELL: usize = 1;
pub const SLOT_GIFT: usize = 2;
pub const SLOT_GIFT_BIG: usize = 3;

/// The lots in the big gift.
const BIG_GIFT_LOTS: u8 = 5;

/// The selected hamlet, and the selection that stood when it was opened (a
/// change of selection closes the panel).
#[derive(Clone, Debug)]
pub struct Parley {
    pub hamlet: usize,
    selection: Vec<RegimentHandle>,
}

/// What one of the four buttons shows, as owned text the grid borrows.
#[derive(Clone, Debug, Default)]
pub struct Answer {
    pub label: &'static str,
    pub detail: String,
    pub tip: String,
    pub state: SlotState,
    pub icon: Icon,
}

/// What the panel and its buttons last showed, and what that was built
/// from: rebuilt only when the sim tick, the open hamlet, the selection or
/// the attack warning change, not every frame.
#[derive(Clone, Debug, Default)]
pub struct ParleyCache {
    tick: u32,
    hamlet: usize,
    warned: bool,
    selection: Vec<RegimentHandle>,
    pub panel: Option<ParleyPanel>,
    pub answers: [Answer; 4],
}

/// The tip for a button the hamlet would refuse.
fn refused_tip(what: &str, why: Refused) -> String {
    format!("{what}: {}.", hamlet_marks::refusal_words(why))
}

impl Running {
    /// The hamlet whose garrison is under the mouse, or whose green the
    /// mouse is on.
    pub fn hamlet_under_cursor(&self) -> Option<usize> {
        if let Some(h) = self.regiment_containing_cursor()
            && let Some(k) = self.world.hamlet_of(h)
        {
            return Some(k);
        }
        let p = self.ground_under_cursor()?;
        hamlet_marks::hamlet_at(self.hamlet_memory.marks(), p)
    }

    /// Open the panel for hamlet `k`.
    pub fn open_parley(&mut self, k: usize) {
        self.parley = Some(Parley {
            hamlet: k,
            selection: self.selected.regiments().to_vec(),
        });
    }

    /// Close the panel when the selection has changed since it opened, or
    /// when there is nothing left to talk to.
    pub fn tend_parley(&mut self) {
        let Some(p) = &self.parley else {
            return;
        };
        let gone = p.hamlet >= self.hamlet_memory.marks().len();
        if gone || p.selection != self.selected.regiments() || self.watching.is_some() {
            self.parley = None;
        }
    }

    /// The name and kind of hamlet `k`.
    fn hamlet_called(&self, k: usize) -> Option<(&'static str, gc_sim::hamlets::HamletKind)> {
        let kind = self.world.hamlets().nth(k)?.kind;
        Some((hamlet_marks::hamlet_name(k, kind), kind))
    }

    /// An explicit attack on `target`. A garrison of a hamlet that is not
    /// Hostile (one the world spares) asks for a second click within [`CONFIRM_SECS`] first, and
    /// says what it costs; anything else goes straight ahead. Whether the
    /// attack may be sent now.
    pub fn confirm_attack(&mut self, target: RegimentHandle) -> bool {
        if !self.world.spares(self.sandbox.side, target) {
            return true;
        }
        let now = Instant::now();
        let again = (self.attack_warn).is_some_and(|(t, at)| {
            t == target && now.duration_since(at).as_secs_f32() <= CONFIRM_SECS
        });
        if again {
            self.attack_warn = None;
            return true;
        }
        self.attack_warn = Some((target, now));
        self.say(ATTACK_WARNING.into());
        false
    }

    /// The warning to show in the panel for hamlet `k`: while an attack on
    /// its garrison waits for its second click.
    fn warning_for(&self, k: usize) -> Option<&'static str> {
        let (target, at) = self.attack_warn?;
        (at.elapsed().as_secs_f32() <= CONFIRM_SECS && self.world.hamlet_of(target) == Some(k))
            .then_some(ATTACK_WARNING)
    }

    /// Who would carry out a trade at hamlet `k`: the nearest of your
    /// workers or caravans within [`TRADE_TILES`] of its middle, one that is
    /// selected before any other. When the hamlet will not deal at all (it
    /// has not met you, it is burnt, it is Hostile) that is the answer;
    /// with nobody near, a trader must come.
    pub fn trader_near(&self, k: usize) -> Result<RegimentHandle, Refused> {
        let side = self.sandbox.side;
        // Out of sight, no trader of yours is near it (and the hamlet's
        // live answer would give the fog away).
        if !self
            .hamlet_memory
            .marks()
            .get(k)
            .is_some_and(|m| m.in_sight)
        {
            return Err(Refused::NoTrader);
        }
        self.world.deal_quote(side, k, true)?;
        let at = self.world.hamlets().nth(k).ok_or(Refused::NoHamlet)?.at;
        let at = from_fx_vec(at);
        let reach = TRADE_TILES as f32;
        let picked = self.selected.regiments();
        // Yours and near, the selected first and then by distance; the sim
        // says which of them are traders.
        let mut near: Vec<(bool, f32, RegimentHandle)> = (self.world.regiments.iter())
            .filter(|r| r.owner == side)
            .map(|r| (from_fx_vec(r.position).distance(at), r.handle))
            .filter(|&(d, _)| d <= reach)
            .map(|(d, h)| (!picked.contains(&h), d, h))
            .collect();
        near.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        near.into_iter()
            .map(|(_, _, h)| h)
            .find(|&h| self.world.barter_check(side, h, k, true) != Err(Refused::NoTrader))
            .ok_or(Refused::NoTrader)
    }

    /// The trader for a trade at hamlet `k` and what the simulation says
    /// the trade would cost, or why not.
    pub fn trader_for(&self, k: usize, buy: bool) -> Result<(RegimentHandle, Quote), Refused> {
        let trader = self.trader_near(k)?;
        let quote = self.world.barter_check(self.sandbox.side, trader, k, buy)?;
        Ok((trader, quote))
    }

    /// Bring the panel and the four buttons up to date for the open hamlet,
    /// rebuilding them only when what they are built from has changed (and
    /// dropping them with the panel).
    pub fn refresh_parley(&mut self) {
        let Some(k) = self.parley.as_ref().map(|p| p.hamlet) else {
            self.parley_cache = None;
            return;
        };
        let (tick, warned) = (self.world.tick_count(), self.warning_for(k).is_some());
        let fresh = self.parley_cache.as_ref().is_some_and(|c| {
            (c.tick, c.hamlet, c.warned) == (tick, k, warned)
                && c.selection == self.selected.regiments()
        });
        if !fresh {
            self.parley_cache = Some(ParleyCache {
                tick,
                hamlet: k,
                warned,
                selection: self.selected.regiments().to_vec(),
                panel: self.parley_panel(),
                answers: self.parley_answers(k),
            });
        }
    }

    /// The four buttons for hamlet `k`, each with its likely answer.
    pub fn parley_answers(&self, k: usize) -> [Answer; 4] {
        let Some((name, _)) = self.hamlet_called(k) else {
            return Default::default();
        };
        let side = self.sandbox.side;
        // One trader for both buttons.
        let trader = self.trader_near(k);
        let trade = |buy: bool| {
            let (label, what) = if buy {
                ("Buy", "Buy Marrow")
            } else {
                ("Sell", "Sell Marrow")
            };
            let answer = trader.and_then(|h| self.world.barter_check(side, h, k, buy));
            match answer {
                Ok(q) => Answer {
                    label,
                    detail: if buy {
                        format!("{} Marrow", q.marrow)
                    } else {
                        format!("{} Grub", q.grub)
                    },
                    tip: format!("{what} at {name}: {}.", hamlet_marks::quote_text(q, buy)),
                    state: SlotState::Ready,
                    icon: if buy { Icon::Marrow } else { Icon::Grub },
                },
                Err(why) => Answer {
                    label,
                    detail: String::new(),
                    tip: refused_tip(what, why),
                    state: SlotState::Blocked,
                    icon: if buy { Icon::Marrow } else { Icon::Grub },
                },
            }
        };
        // Out of sight, a burnt hamlet is known only as last seen.
        let mark = self.hamlet_memory.marks().get(k).copied();
        let gift_check = |lots: u8| match mark {
            Some(m) if !m.in_sight && m.met => {
                if m.ruined() {
                    Err(Refused::Ruined)
                } else {
                    let rich = self
                        .world
                        .bank(side)
                        .is_some_and(|b| b.grub >= u32::from(lots) * LOT_GRUB);
                    if rich { Ok(()) } else { Err(Refused::TooPoor) }
                }
            }
            _ => self.world.gift_check(side, k, lots),
        };
        let gift = |lots: u8, label: &'static str| {
            let grub = u32::from(lots) * LOT_GRUB;
            let what = format!("Gift {grub} Grub");
            match gift_check(lots) {
                Ok(()) => Answer {
                    label,
                    detail: "Grub".into(),
                    tip: format!(
                        "{what} to {name}: they will like you up to {} better (gifts \
                         count for {} at most, fading).",
                        grub / 20,
                        gc_sim::relations::rule(gc_sim::relations::Deed::Gift).liking_cap
                    ),
                    state: SlotState::Ready,
                    icon: Icon::Heart,
                },
                Err(why) => Answer {
                    label,
                    detail: String::new(),
                    tip: refused_tip(&what, why),
                    state: SlotState::Blocked,
                    icon: Icon::Heart,
                },
            }
        };
        [
            trade(true),
            trade(false),
            gift(1, "Gift 100"),
            gift(BIG_GIFT_LOTS, "Gift 500"),
        ]
    }

    /// Put the four buttons over the command grid's first row.
    pub fn parley_grid<'a>(
        answers: &'a [Answer; 4],
        grid: &mut [gc_ui::hud::GridSlot<'a>; GRID_SLOTS],
    ) {
        for (i, a) in answers.iter().enumerate() {
            grid[i] = gc_ui::hud::GridSlot {
                label: a.label,
                detail: &a.detail,
                state: a.state,
                icon: a.icon,
                tip: &a.tip,
            };
        }
    }

    /// A grid key or click while the panel is open: carry out the action,
    /// or say why not. Whether the slot was one of the panel's.
    pub fn parley_press(&mut self, slot: usize) -> bool {
        let Some(k) = self.parley.as_ref().map(|p| p.hamlet) else {
            return false;
        };
        if slot > SLOT_GIFT_BIG || self.watching.is_some() {
            return false;
        }
        let side = self.sandbox.side;
        let command = match slot {
            SLOT_BUY | SLOT_SELL => {
                let buy = slot == SLOT_BUY;
                match self.trader_for(k, buy) {
                    Ok((trader, _)) => Command::Barter {
                        trader,
                        hamlet: k as u8,
                        buy,
                    },
                    Err(why) => {
                        self.say(hamlet_marks::refusal_words(why));
                        return true;
                    }
                }
            }
            _ => {
                let lots = if slot == SLOT_GIFT { 1 } else { BIG_GIFT_LOTS };
                // Out of sight the order just goes (the simulation refuses
                // it if the hamlet has burnt meanwhile): no live answer.
                let seen = (self.hamlet_memory.marks().get(k)).is_some_and(|m| m.in_sight);
                if let (true, Err(why)) = (seen, self.world.gift_check(side, k, lots)) {
                    self.say(hamlet_marks::refusal_words(why));
                    return true;
                }
                Command::Gift {
                    hamlet: k as u8,
                    lots,
                }
            }
        };
        self.human_orders.push(PlayerCommand {
            player: side,
            command,
        });
        self.ui_sound(crate::sounds::UiSound::Select);
        true
    }

    /// The panel's words and numbers for the open hamlet.
    pub fn parley_panel(&self) -> Option<ParleyPanel> {
        let k = self.parley.as_ref()?.hamlet;
        let mark = *self.hamlet_memory.marks().get(k)?;
        let (name, kind) = self.hamlet_called(k)?;
        let mut panel = ParleyPanel {
            title: name.to_string(),
            kind: hamlet_marks::kind_word(kind).to_string(),
            met: mark.met,
            warning: self.warning_for(k).map(str::to_string),
            ..ParleyPanel::default()
        };
        if !mark.met {
            return Some(panel);
        }
        let side = self.sandbox.side;
        let opinion = self.world.hamlet_opinion(k, side)?;
        panel.stance = hamlet_marks::stance_word(opinion.stance).to_string();
        panel.stance_color = hamlet_marks::mark_color(true, false, opinion.stance);
        panel.liking = opinion.liking;
        panel.trust = opinion.trust;
        panel.reasons = opinion
            .reasons
            .iter()
            .flatten()
            .map(|&(deed, points)| hamlet_marks::reason_line(deed, points))
            .collect();
        if panel.reasons.is_empty() {
            panel.reasons.push("They know nothing of you yet".into());
        }
        if mark.ruined() {
            panel.quotes.push(if mark.view.razed {
                "Razed for good: nothing left to trade".into()
            } else {
                "Burnt out: it will rebuild in time".into()
            });
            return Some(panel);
        }
        if !mark.in_sight {
            panel.quotes.push(format!(
                "Out of sight: last seen at {:.1} Grub a Marrow",
                crate::fx_to_f32(mark.view.price)
            ));
            panel
                .quotes
                .push(format!("A trader must stand within {TRADE_TILES} tiles"));
            return Some(panel);
        }
        match (
            self.world.deal_quote(side, k, true),
            self.world.deal_quote(side, k, false),
        ) {
            (Ok(buy), Ok(sell)) => {
                panel
                    .quotes
                    .push(format!("Buy: {} Grub for {} Marrow", buy.grub, buy.marrow));
                panel.quotes.push(format!(
                    "Sell: {} Marrow for {} Grub",
                    sell.marrow, sell.grub
                ));
                panel
                    .quotes
                    .push(format!("A trader must stand within {TRADE_TILES} tiles"));
            }
            (Err(why), _) | (_, Err(why)) => panel.quotes.push(hamlet_marks::refusal_words(why)),
        }
        Some(panel)
    }

    /// The tooltip for the mouse resting on a hamlet's green (no regiment
    /// there): its name and what a click does.
    pub fn hamlet_tip(&self, k: usize) -> Option<(String, Vec<String>)> {
        let mark = *self.hamlet_memory.marks().get(k)?;
        let (name, kind) = self.hamlet_called(k)?;
        let mut lines = Vec::new();
        if mark.met {
            lines.push(format!(
                "{}, counts you {}",
                hamlet_marks::kind_word(kind),
                hamlet_marks::stance_word(mark.stance)
            ));
            if let Some(s) = mark.view.sack {
                let done = hamlet_marks::sack_progress(s.1, self.world.tick_count());
                lines.push(format!("Being sacked: {}%", (done * 100.0) as u32));
            } else if mark.view.razed {
                lines.push("Razed for good".into());
            } else if mark.view.ruined {
                lines.push("Burnt out".into());
            }
            lines.push("Click to parley".into());
        } else {
            lines.push(format!("{}, not yet met", hamlet_marks::kind_word(kind)));
        }
        Some((name.to_string(), lines))
    }
}
