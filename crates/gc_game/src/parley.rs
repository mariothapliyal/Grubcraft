//! Parley with a hamlet (docs/08-ui-ux.md, "Parley"): clicking a hamlet's
//! garrison or its green opens a panel beside the command card that says how
//! the hamlet counts you and offers up to four actions on the grid keys: Buy
//! Marrow and Sell Marrow (one lot of 100 Grub), and a gift of 100 or 500
//! Grub. Each button shows its likely answer before you click, from the
//! simulation's own checks (`World::barter_check`, `World::gift_check`), so
//! the answer is a rule you can read, not a dice roll. Nothing pauses and
//! nothing pops up. The orders are `Command::Barter` and `Command::Gift`.
//!
//! Below them go what a hamlet sells besides Marrow (docs/47-the-reach-lives.md,
//! stage 2b), each button again showing its answer first (`World::hire_check`,
//! `World::rumour_check`, `World::buy_check`): a row of Hire buttons, one for
//! each mercenary the hamlet offers (`Command::Hire`); Rumour, which arms a
//! click on the ground (`Command::Rumour`); and, at a Town or the Bazaar, the
//! shop's items (`Command::BuyItem`). A mercenary you select shows its
//! contract on its card and a Dismiss button (`Command::Dismiss`).
//! None of it asks the world about a hamlet out of sight: what fog hides is
//! not read, so the buttons only say to bring a regiment near.
//!
//! It also keeps the peace on the battlefield: a right-click on the garrison
//! of a hamlet that is not Hostile to you only moves your troops there, and
//! an explicit attack on one asks to be clicked twice, with the cost said
//! first.

use std::time::Instant;

use gc_sim::hamlets::{
    HamletKind, Hire, HireQuote, LOT_GRUB, Quote, RUMOUR_REACH, RUMOUR_TILES, Refused, TRADE_TILES,
    item_price,
};
use gc_sim::{Command, PlayerCommand, PlayerId, RegimentHandle};
use gc_ui::hud::{GRID_SLOTS, Mercenary, SlotState};
use gc_ui::icons::Icon;
use gc_ui::parley::ParleyPanel;

use crate::folk::talk::Cue;
use crate::hamlet_marks::{self, ATTACK_WARNING, CONFIRM_SECS};
use crate::hud::Armed;
use crate::{Running, buildings, from_fx_vec, fx_vec};

/// The grid slots the actions take: Q, W, E and R.
pub const SLOT_BUY: usize = 0;
pub const SLOT_SELL: usize = 1;
pub const SLOT_GIFT: usize = 2;
pub const SLOT_GIFT_BIG: usize = 3;
/// The second row, A to F: one Hire button for each mercenary on offer.
pub const SLOT_HIRE: usize = 4;
/// The third row: Rumour on Z, then the first three of the shop's items on
/// X, C and V.
pub const SLOT_RUMOUR: usize = 8;
pub const SLOT_SHOP: usize = 9;
/// How many of a shop's items have a button (the Bazaar stocks four).
pub const SHOP_BUTTONS: usize = GRID_SLOTS - SLOT_SHOP;

/// Where a `kind` of hamlet has its Talk button: the last slot, unless the
/// shop fills it.
fn talk_slot(kind: HamletKind) -> Option<usize> {
    (kind.shop().0 < SHOP_BUTTONS).then_some(GRID_SLOTS - 1)
}

/// How brightly the ring of a rumour's reach, and the circle it would show,
/// glow while one is being aimed.
const REACH_GLOW: u8 = 70;
const CIRCLE_GLOW: u8 = 150;

/// The lots in the big gift.
const BIG_GIFT_LOTS: u8 = 5;

/// The selected hamlet, and the selection that stood when it was opened (a
/// change of selection closes the panel).
#[derive(Clone, Debug)]
pub struct Parley {
    pub hamlet: usize,
    selection: Vec<RegimentHandle>,
    /// Who you are talking to; nobody while the market shows.
    pub chat: Option<crate::folk::scene::Conversation>,
}

/// What one of the four buttons shows, as owned text the grid borrows.
#[derive(Clone, Debug, Default)]
pub struct Answer {
    pub label: &'static str,
    pub detail: String,
    pub tip: String,
    pub state: SlotState,
    pub icon: Icon,
    /// The portrait of whom it hires.
    pub picture: Option<u16>,
}

impl Answer {
    /// The answer as a button on the command grid.
    pub fn slot(&self) -> gc_ui::hud::GridSlot<'_> {
        gc_ui::hud::GridSlot {
            label: self.label,
            detail: &self.detail,
            state: self.state,
            icon: self.icon,
            picture: self.picture,
            tip: &self.tip,
            ..Default::default()
        }
    }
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
    chat: Option<crate::folk::scene::Conversation>,
    pub panel: Option<ParleyPanel>,
    pub answers: [Answer; GRID_SLOTS],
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
            chat: None,
        });
    }

    /// Close the panel when the selection has changed since it opened, or
    /// when there is nothing left to talk to.
    pub fn tend_parley(&mut self) {
        if let Some(p) = &self.parley {
            let gone = p.hamlet >= self.hamlet_memory.marks().len();
            if gone || p.selection != self.selected.regiments() || self.watching.is_some() {
                self.parley = None;
            }
        }
        self.drop_stale_rumour();
    }

    /// The name and kind of hamlet `k`.
    pub(crate) fn hamlet_called(&self, k: usize) -> Option<(&'static str, HamletKind)> {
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
        self.refuse(ATTACK_WARNING.into());
        false
    }

    /// The warning to show in the panel for hamlet `k`: while an attack on
    /// its garrison waits for its second click.
    fn warning_for(&self, k: usize) -> Option<&'static str> {
        let (target, at) = self.attack_warn?;
        (at.elapsed().as_secs_f32() <= CONFIRM_SECS && self.world.hamlet_of(target) == Some(k))
            .then_some(ATTACK_WARNING)
    }

    /// Your regiments within [`TRADE_TILES`] of hamlet `k`'s middle, the
    /// selected ones first and then by distance.
    fn own_near(&self, k: usize) -> Vec<RegimentHandle> {
        let side = self.sandbox.side;
        let Some(at) = self.world.hamlets().nth(k).map(|h| from_fx_vec(h.at)) else {
            return Vec::new();
        };
        let reach = TRADE_TILES as f32;
        let picked = self.selected.regiments();
        let mut near: Vec<(bool, f32, RegimentHandle)> = (self.world.regiments.iter())
            .filter(|r| r.owner == side)
            .map(|r| (from_fx_vec(r.position).distance(at), r.handle))
            .filter(|&(d, _)| d <= reach)
            .map(|(d, h)| (!picked.contains(&h), d, h))
            .collect();
        near.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        near.into_iter().map(|(_, _, h)| h).collect()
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
        // Yours and near, the selected first and then by distance; the sim
        // says which of them are traders.
        self.own_near(k)
            .into_iter()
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
        let Some((k, chat)) = self.parley.as_ref().map(|p| (p.hamlet, &p.chat)) else {
            self.parley_cache = None;
            return;
        };
        let (tick, warned) = (self.world.tick_count(), self.warning_for(k).is_some());
        let fresh = self.parley_cache.as_ref().is_some_and(|c| {
            (c.tick, c.hamlet, c.warned) == (tick, k, warned)
                && c.selection == self.selected.regiments()
                && c.chat == *chat
        });
        if !fresh {
            self.parley_cache = Some(ParleyCache {
                tick,
                hamlet: k,
                warned,
                selection: self.selected.regiments().to_vec(),
                panel: self.parley_panel(),
                answers: match chat {
                    Some(_) => self.talk_answers(k),
                    None => self.parley_answers(k),
                },
                chat: chat.clone(),
            });
        }
    }

    /// Every button for hamlet `k`, each with its likely answer: the four
    /// of the first row, then the services (the rest stay blank).
    pub fn parley_answers(&self, k: usize) -> [Answer; GRID_SLOTS] {
        let Some((name, kind)) = self.hamlet_called(k) else {
            return Default::default();
        };
        let mut all: [Answer; GRID_SLOTS] = Default::default();
        for (slot, a) in self.market_answers(k).into_iter().enumerate() {
            all[slot] = a;
        }
        for (i, &hire) in kind.hires().iter().enumerate() {
            all[SLOT_HIRE + i] = self.hire_answer(k, name, hire);
        }
        all[SLOT_RUMOUR] = self.rumour_answer(k, name, kind);
        for slot in 0..kind.shop().0.min(SHOP_BUTTONS) {
            all[SLOT_SHOP + slot] = self.shop_answer(k, name, slot);
        }
        // Talk goes in the last slot left over; where none is (the Bazaar),
        // clicking anybody there talks to them.
        if let Some(slot) = talk_slot(kind) {
            all[slot] = Running::talk_button();
        }
        all
    }

    /// The first row: Buy, Sell and the two gifts, each with its answer.
    fn market_answers(&self, k: usize) -> [Answer; 4] {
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
                    picture: None,
                },
                Err(why) => Answer {
                    label,
                    detail: String::new(),
                    tip: refused_tip(what, why),
                    state: SlotState::Blocked,
                    icon: if buy { Icon::Marrow } else { Icon::Grub },
                    picture: None,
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
                    picture: None,
                },
                Err(why) => Answer {
                    label,
                    detail: String::new(),
                    tip: refused_tip(&what, why),
                    state: SlotState::Blocked,
                    icon: Icon::Heart,
                    picture: None,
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

    /// Put the buttons over the command grid.
    pub fn parley_grid<'a>(
        answers: &'a [Answer; GRID_SLOTS],
        grid: &mut [gc_ui::hud::GridSlot<'a>; GRID_SLOTS],
    ) {
        for (i, a) in answers.iter().enumerate() {
            // The services' slots with nothing to offer leave the grid be.
            if i > SLOT_GIFT_BIG && a.label.is_empty() {
                continue;
            }
            grid[i] = a.slot();
        }
    }

    /// A grid key or click while the panel is open: carry out the action,
    /// or say why not. Whether the slot was one of the panel's.
    pub fn parley_press(&mut self, slot: usize) -> bool {
        let Some(k) = self.parley.as_ref().map(|p| p.hamlet) else {
            return false;
        };
        if self.watching.is_some() {
            return false;
        }
        if self.parley.as_ref().is_some_and(|p| p.chat.is_some()) {
            return self.talk_press(k, slot);
        }
        if slot > SLOT_GIFT_BIG {
            let talk = (self.hamlet_called(k)).and_then(|(_, kind)| talk_slot(kind));
            if talk == Some(slot) {
                self.talk_to(k, 0);
                return true;
            }
            return self.service_press(k, slot);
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
                        self.refuse(hamlet_marks::refusal_words(why));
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
                    self.refuse(hamlet_marks::refusal_words(why));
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
        self.hamlet_moment(
            k,
            if slot > SLOT_SELL {
                Cue::Gift
            } else {
                Cue::Traded
            },
        );
        self.ui_sound(crate::sounds::UiSound::Select);
        true
    }

    /// The hamlet's answer to a request for its services, from what the
    /// viewer knows of it: not met, burnt out, or out of sight (where the
    /// world's own answer would give the fog away) is no.
    fn service_gate(&self, k: usize) -> Result<(), Refused> {
        let m = self.hamlet_memory.marks().get(k).ok_or(Refused::NoHamlet)?;
        if !m.met {
            Err(Refused::Unknown)
        } else if m.ruined() {
            Err(Refused::Ruined)
        } else if !m.in_sight {
            Err(Refused::Absent)
        } else {
            Ok(())
        }
    }

    /// What hiring `hire` at hamlet `k` would cost, or why not.
    fn hire_quote(&self, k: usize, hire: Hire) -> Result<HireQuote, Refused> {
        self.service_gate(k)?;
        self.world.hire_check(self.sandbox.side, k, hire)
    }

    /// The Hire button for `hire` at hamlet `name`.
    fn hire_answer(&self, k: usize, name: &str, hire: Hire) -> Answer {
        let label = hamlet_marks::hire_name(hire);
        let what = format!("Hire {label}");
        let icon = match hire {
            Hire::Militia => Icon::Spear,
            Hire::Slingers => Icon::Bow,
            Hire::Reeve => Icon::Sword,
            Hire::Tamers => Icon::Fight,
        };
        let picture = gc_ui::portraits::cell(crate::creeps::HIRES[hire as usize]);
        // The pool is the world's to say only in sight.
        let pool = self
            .service_gate(k)
            .ok()
            .and_then(|()| self.world.stall(k))
            .map_or(0, |s| s.0);
        match self.hire_quote(k, hire) {
            Ok(q) => Answer {
                label,
                detail: hamlet_marks::cost_short(q.now.grub, q.now.marrow),
                tip: format!(
                    "{what} at {name}: {}.",
                    hamlet_marks::hire_text(hire, q.now, (q.upkeep.grub, q.upkeep.marrow), pool)
                ),
                state: SlotState::Ready,
                icon,
                picture,
            },
            Err(why) => Answer {
                label,
                detail: String::new(),
                tip: refused_tip(&format!("{what} at {name}"), why),
                state: SlotState::Blocked,
                icon,
                picture,
            },
        }
    }

    /// What a rumour from hamlet `k` would cost at `at`, or why not.
    fn rumour_quote(&self, k: usize, at: gc_fixed::FxVec2) -> Result<Quote, Refused> {
        self.service_gate(k)?;
        self.world.rumour_check(self.sandbox.side, k, at)
    }

    /// The Rumour button: its price and what it shows, or the wait until the
    /// next, or why not. Asked at the hamlet's own middle, which is always
    /// in its reach.
    fn rumour_answer(&self, k: usize, name: &str, kind: HamletKind) -> Answer {
        let (label, icon) = ("Rumour", Icon::Book);
        let Some(middle) = self.world.hamlets().nth(k).map(|h| h.at) else {
            return Answer::default();
        };
        let blocked = |why: Refused, detail: String| Answer {
            label,
            detail,
            tip: refused_tip(&format!("Rumour from {name}"), why),
            state: SlotState::Blocked,
            icon,
            picture: None,
        };
        match self.rumour_quote(k, middle) {
            Ok(q) => Answer {
                label,
                detail: hamlet_marks::cost_short(q.grub, q.marrow),
                tip: format!(
                    "Rumour from {name}: {}. Then click the ground.",
                    hamlet_marks::rumour_text(name, q, kind == gc_sim::hamlets::HamletKind::Bazaar)
                ),
                state: if self.hud.armed == Some(Armed::Rumour(k as u8)) {
                    SlotState::Armed
                } else {
                    SlotState::Ready
                },
                icon,
                picture: None,
            },
            Err(Refused::Busy) => {
                let ready = self.world.rumour_ready(self.sandbox.side);
                let secs = hamlet_marks::rumour_wait_secs(ready, self.world.tick_count());
                let mut a = blocked(Refused::Busy, format!("{secs} s"));
                a.tip = format!(
                    "Rumour from {name}: {} ({secs} seconds left).",
                    hamlet_marks::refusal_words(Refused::Busy)
                );
                a
            }
            Err(why) => blocked(why, String::new()),
        }
    }

    /// One of your heroes that could buy shop slot `slot` of hamlet `k`'s
    /// shop, with the world's answer: the selected hero first, else the
    /// nearest within reach. With none, a hero must come.
    fn shop_quote(
        &self,
        k: usize,
        slot: usize,
    ) -> (Option<RegimentHandle>, Result<(u8, Quote), Refused>) {
        if let Err(why) = self.service_gate(k) {
            return (None, Err(why));
        }
        let side = self.sandbox.side;
        let tried = self.own_near(k).into_iter().find_map(|h| {
            let answer = self.world.buy_check(side, h, k, slot);
            (answer != Err(Refused::NoHero)).then_some((Some(h), answer))
        });
        tried.unwrap_or((None, Err(Refused::NoHero)))
    }

    /// The button for shop slot `slot` of hamlet `k`: the item and its price.
    fn shop_answer(&self, k: usize, name: &str, slot: usize) -> Answer {
        let icon = Icon::Skill;
        let (_, answer) = self.shop_quote(k, slot);
        let stocked = (self.service_gate(k).ok())
            .and_then(|()| self.world.stall(k))
            .and_then(|(_, stock)| stock.get(slot).copied().flatten());
        let Some(card) = stocked.and_then(|i| gc_sim::items::ITEMS.get(usize::from(i))) else {
            // Nothing there (sold, or not asked for out of sight).
            let why = answer.err().unwrap_or(Refused::NoneLeft);
            return Answer {
                label: "Sold",
                detail: String::new(),
                tip: refused_tip(&format!("Item at {name}"), why),
                state: SlotState::Blocked,
                icon,
                picture: None,
            };
        };
        let label = hamlet_marks::item_label(card.name);
        let what = format!("Buy {}", card.name);
        match answer {
            Ok((_, q)) => Answer {
                label,
                detail: hamlet_marks::cost_short(q.grub, q.marrow),
                tip: format!(
                    "{what} at {name}: {}, for your hero.",
                    hamlet_marks::cost_text(q.grub, q.marrow)
                ),
                state: SlotState::Ready,
                icon,
                picture: None,
            },
            Err(why) => {
                // Without a hero the list price is all that can be said.
                let (grub, marrow) = item_price(card.tier);
                Answer {
                    label,
                    detail: hamlet_marks::cost_short(grub, marrow),
                    tip: refused_tip(&format!("{what} at {name}"), why),
                    state: SlotState::Blocked,
                    icon,
                    picture: None,
                }
            }
        }
    }

    /// A grid key or click on one of the services' buttons: carry it out or
    /// say why not. Whether the slot had a button.
    fn service_press(&mut self, k: usize, slot: usize) -> bool {
        let Some((_, kind)) = self.hamlet_called(k) else {
            return false;
        };
        let command = if let Some(&hire) = (slot.checked_sub(SLOT_HIRE))
            .filter(|_| slot < SLOT_RUMOUR)
            .and_then(|i| kind.hires().get(i))
        {
            match self.hire_quote(k, hire) {
                Ok(_) => Command::Hire {
                    hamlet: k as u8,
                    kind: hire as u8,
                },
                Err(why) => {
                    self.refuse(hamlet_marks::refusal_words(why));
                    return true;
                }
            }
        } else if slot == SLOT_RUMOUR {
            return self.arm_rumour(k);
        } else if (SLOT_SHOP..SLOT_SHOP + SHOP_BUTTONS.min(kind.shop().0)).contains(&slot) {
            let item = slot - SLOT_SHOP;
            match self.shop_quote(k, item) {
                (Some(hero), Ok(_)) => Command::BuyItem {
                    hero,
                    hamlet: k as u8,
                    slot: item as u8,
                },
                (_, Err(why)) => {
                    self.refuse(hamlet_marks::refusal_words(why));
                    return true;
                }
                (None, Ok(_)) => return true,
            }
        } else {
            return false;
        };
        self.orders([command]);
        true
    }

    /// The Rumour button: arm the click on the ground, or put it down again,
    /// or say why not.
    fn arm_rumour(&mut self, k: usize) -> bool {
        if self.hud.armed == Some(Armed::Rumour(k as u8)) {
            self.hud.armed = None;
            return true;
        }
        let Some(middle) = self.world.hamlets().nth(k).map(|h| h.at) else {
            return true;
        };
        match self.rumour_quote(k, middle) {
            Ok(_) => {
                self.hud.armed = Some(Armed::Rumour(k as u8));
                self.tell("Click the ground to look there.".into());
            }
            Err(why) => self.refuse(hamlet_marks::refusal_words(why)),
        }
        true
    }

    /// The click after the Rumour button: buy the rumour there, or say why
    /// not. Out of reach keeps it armed; any other no puts it down.
    pub fn finish_rumour(&mut self, k: usize) {
        let Some(at) = self.ground_under_cursor() else {
            return;
        };
        let at = fx_vec(at);
        match self.rumour_quote(k, at) {
            Ok(_) => {
                self.orders([Command::Rumour {
                    hamlet: k as u8,
                    at,
                }]);
                self.hud.armed = None;
            }
            Err(why) => {
                self.refuse(hamlet_marks::refusal_words(why));
                if why != Refused::TooFar {
                    self.hud.armed = None;
                }
            }
        }
    }

    /// The hamlet a rumour is being aimed from, while one is.
    fn rumour_hamlet(&self) -> Option<usize> {
        match self.hud.armed {
            Some(Armed::Rumour(k)) => Some(usize::from(k)),
            _ => None,
        }
    }

    /// What to click for a rumour being aimed, with its price or why not at
    /// the mouse, for the screen.
    pub fn rumour_hint(&self) -> Option<String> {
        let k = self.rumour_hamlet()?;
        let (name, _) = self.hamlet_called(k)?;
        let at = self.ground_under_cursor().map(fx_vec);
        let middle = self.world.hamlets().nth(k)?.at;
        Some(hamlet_marks::rumour_hint(
            name,
            self.rumour_quote(k, at.unwrap_or(middle)),
        ))
    }

    /// Ring the reach of a rumour being aimed (none for the Bazaar's) and
    /// the circle it would show at the mouse.
    pub fn push_rumour_aim(&mut self) {
        let Some(k) = self.rumour_hamlet() else {
            return;
        };
        let Some(h) = self.world.hamlets().nth(k) else {
            return;
        };
        if h.kind != gc_sim::hamlets::HamletKind::Bazaar {
            let middle = from_fx_vec(h.at);
            buildings::push_aim_ring(middle, RUMOUR_REACH as f32, REACH_GLOW, &mut self.instances);
        }
        if let Some(at) = self.ground_under_cursor() {
            buildings::push_aim_ring(at, RUMOUR_TILES as f32, CIRCLE_GLOW, &mut self.instances);
        }
    }

    /// The mercenary contract regiment `h` of yours is under, for its card.
    pub fn mercenary_of(&self, h: RegimentHandle) -> Option<Mercenary> {
        let Some(c) = self.world.contract_of(h) else {
            return self.company_contract(h);
        };
        (c.owner == self.sandbox.side).then_some(Mercenary {
            upkeep: (c.upkeep.grub, c.upkeep.marrow),
            unpaid: c.overdue,
        })
    }

    /// The name of regiment `h`'s unit, for the news: while it stands, else
    /// as remembered from when it was hired.
    pub fn hired_unit_name(&self, h: RegimentHandle) -> Option<String> {
        let live = (self.world.regiments.get(h))
            .and_then(|r| self.units.names.get(usize::from(r.unit)))
            .map(|n| n.trim_start_matches("The ").to_string());
        live.or_else(|| {
            (self.hired_names.iter())
                .find(|(g, _)| *g == h)
                .map(|(_, n)| n.clone())
        })
    }

    /// The selected mercenaries of yours.
    fn selected_mercenaries(&self, side: PlayerId) -> Vec<RegimentHandle> {
        (self.selected.regiments().iter().copied())
            .filter(|&h| self.world.contract_of(h).is_some_and(|c| c.owner == side))
            .collect()
    }

    /// The Dismiss button's label, tooltip and whether it can be clicked;
    /// `None` while no mercenary of yours is selected.
    pub fn dismiss_text(&self, side: PlayerId) -> Option<(String, String, bool)> {
        if self.watching.is_some() {
            return None;
        }
        let hired = self.selected_mercenaries(side);
        let companies = self.selected_companies(side);
        let total = hired.len() + companies.len();
        if total == 0 {
            return None;
        }
        let may = !companies.is_empty() || hired.iter().any(|&h| self.world.dismiss_check(side, h));
        let label = if total > 1 {
            format!("Dismiss {total}")
        } else {
            "Dismiss".to_string()
        };
        let tip = if may {
            "Send the selected mercenaries home now. Nothing is refunded.".to_string()
        } else {
            "A mercenary in a fight cannot be dismissed.".to_string()
        };
        Some((label, tip, may))
    }

    /// The Dismiss button: send away each selected mercenary that is out of
    /// a fight.
    pub fn dismiss_selected(&mut self) {
        let side = self.sandbox.side;
        let companies = self.selected_companies(side);
        let go: Vec<Command> = (self.selected_mercenaries(side).into_iter())
            .filter(|&h| self.world.dismiss_check(side, h))
            .map(|regiment| Command::Dismiss { regiment })
            .chain(
                companies
                    .into_iter()
                    .map(|k| Command::DismissCompany { company: k as u8 }),
            )
            .collect();
        if go.is_empty() {
            self.refuse("A mercenary in a fight cannot be dismissed.".into());
        } else {
            self.orders(go);
        }
    }

    /// Put down a rumour being aimed once its panel has closed.
    fn drop_stale_rumour(&mut self) {
        let Some(k) = self.rumour_hamlet() else {
            return;
        };
        if self.parley.as_ref().map(|p| p.hamlet) != Some(k) || self.watching.is_some() {
            self.hud.armed = None;
        }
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
            asks: self.asks_of_you(k),
            ..ParleyPanel::default()
        };
        if !mark.met {
            return Some(panel);
        }
        if let Some(chat) = self.parley.as_ref().and_then(|p| p.chat.as_ref()) {
            self.talk_panel(k, chat, &mut panel);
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
        // In sight and standing: how many it has left to hire out.
        if let Some((pool, _)) = self.world.stall(k) {
            panel.quotes.push(format!("To hire: {pool} left"));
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
