//! Mercenary companies in play (docs/47 stage 3): the card that opens when
//! you click a regiment of a company that is not yours, its Hire or Outbid
//! chip, the news of a company hired, unpaid, gone or turned, and the line
//! on a company regiment's hover card. The card is the parley panel (the
//! company's honour on its Trust bar) and the chip takes the grid's first
//! slot, as the Rob button does; each shows its answer first, from the
//! simulation's own check (`World::hire_company_check`, `World::outbid_check`).
//! A company serving you shows its contract on its regiment's card and
//! is dismissed with the Dismiss button, as a hamlet's mercenary is (see
//! `parley.rs`). The orders are `Command::HireCompany`, `Command::Outbid`
//! and `Command::DismissCompany`; the rules are in `gc_sim::companies`.

use gc_match::battle::party_name;
use gc_sim::companies::{CompanyKind, Duty};
use gc_sim::events::Event;
use gc_sim::{Command, PlayerId, RegimentHandle, TICKS_PER_SECOND};
use gc_ui::hud::SlotState;
use gc_ui::icons::Icon;
use gc_ui::news::News;
use gc_ui::parley::ParleyPanel;

use crate::Running;
use crate::hamlet_marks::{cost_short, cost_text, refusal_words};
use crate::parley::{Answer, SLOT_BUY};

/// The company whose card is open, and the selection that stood when it was
/// opened (a change of selection closes it).
#[derive(Clone, Debug)]
pub struct CompanyOpen {
    pub company: usize,
    selection: Vec<RegimentHandle>,
}

/// The kind's plain name: "Free Company", "Titan-spawn Tamers", "Ronin
/// Company".
pub fn kind_name(kind: CompanyKind) -> &'static str {
    match kind {
        CompanyKind::Free => "Free Company",
        CompanyKind::Tamers => "Titan-spawn Tamers",
        CompanyKind::Ronin => "Ronin Company",
    }
}

/// The sim's answer to a hire or an outbid.
type CompanyAnswer = Result<gc_sim::companies::CompanyQuote, gc_sim::hamlets::Refused>;

/// A company's honour in words: 0 to 34 Fickle, 35 to 64 Steady, 65 and up
/// Honourable.
pub fn honour_word(honour: u8) -> &'static str {
    match honour {
        0..=34 => "Fickle",
        35..=64 => "Steady",
        _ => "Honourable",
    }
}

/// Ticks as "M:SS", rounded up to the second.
pub fn clock(ticks: u32) -> String {
    let secs = ticks.div_ceil(TICKS_PER_SECOND);
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// What a company is up to, for its card: `who` names a player.
pub fn contract_text(duty: Duty, tick: u32, who: impl Fn(PlayerId) -> String) -> String {
    match duty {
        Duty::Free => "Free and for hire".to_string(),
        Duty::Serving {
            owner,
            due,
            overdue,
            ends,
        } => {
            let left = clock(ends.saturating_sub(tick));
            let next = due.saturating_sub(tick).div_ceil(TICKS_PER_SECOND);
            let mut text = format!(
                "Serving {} for {left} more, next upkeep in {next} s",
                who(owner)
            );
            if overdue {
                text.push_str(". Unpaid! Pay or they walk");
            }
            text
        }
        Duty::Leaving { from, to: None } => {
            format!("Leaving {} once out of the fight", who(from))
        }
        Duty::Leaving {
            from,
            to: Some((to, _)),
        } => format!(
            "Leaving {} once out of the fight, then to {}",
            who(from),
            who(to)
        ),
        Duty::Turning { to, .. } => format!("Walking over to {}", who(to)),
        Duty::Gone => "Gone".to_string(),
    }
}

/// The hover card's title for a company regiment: "Ronin Company (company):
/// Free, for hire" or "..., serving Red".
pub fn hover_line(kind: CompanyKind, duty: Duty, who: impl Fn(PlayerId) -> String) -> String {
    let state = match duty {
        Duty::Free => "Free, for hire".to_string(),
        Duty::Serving { owner, .. } => format!("serving {}", who(owner)),
        Duty::Leaving { from, .. } => format!("leaving {}", who(from)),
        Duty::Turning { to, .. } => format!("walking to {}", who(to)),
        Duty::Gone => "gone".to_string(),
    };
    format!("{} (company): {state}", kind_name(kind))
}

/// The news of company event `e` for the viewer `side`, if it concerns them;
/// `who` names a player.
pub fn news_line(
    e: Event,
    kind: CompanyKind,
    side: PlayerId,
    who: impl Fn(PlayerId) -> String,
) -> Option<String> {
    let name = kind_name(kind);
    match e {
        Event::CompanyHired { owner, .. } if owner == side => Some(format!("You hired the {name}")),
        Event::CompanyUnpaid { owner, .. } if owner == side => Some(format!(
            "The {name} is unpaid: pay within a minute or they walk"
        )),
        Event::CompanyLeft { from, .. } if from == side => {
            Some(format!("The {name} left your service"))
        }
        Event::CompanyTurned { from, to, .. } if from == side => Some(format!(
            "The {name} took {}'s coin and will change sides",
            who(to)
        )),
        Event::CompanyTurned { to, .. } if to == side => Some(format!(
            "The {name} took your coin and will come over to you"
        )),
        _ => None,
    }
}

/// Why a company would refuse, in plain words: its own where a hamlet's
/// words would mislead, else the hamlets'.
pub fn company_refusal(why: gc_sim::hamlets::Refused) -> String {
    use gc_sim::hamlets::Refused;
    match why {
        Refused::NoHamlet => "There is no such company".to_string(),
        Refused::Wary => "They are wary of you and will not sign".to_string(),
        Refused::NoneLeft => "None of them is left standing".to_string(),
        Refused::Busy => "They are fighting: wait till it is over".to_string(),
        Refused::Absent => format!(
            "Bring one of your regiments within {} tiles of them",
            gc_sim::companies::PRESENCE_TILES
        ),
        why => refusal_words(why),
    }
}

impl Running {
    /// The company, not serving the viewer, whose regiment's block the mouse
    /// is on.
    pub fn company_at_cursor(&self) -> Option<usize> {
        let k = self.world.company_of(self.regiment_containing_cursor()?)?;
        let c = self.world.companies().get(k)?;
        (c.employer() != Some(self.sandbox.side)).then_some(k)
    }

    /// Open the card for company `k`.
    pub fn open_company(&mut self, k: usize) {
        if k < self.world.companies().len() {
            self.company = Some(CompanyOpen {
                company: k,
                selection: self.selected.regiments().to_vec(),
            });
        }
    }

    /// Close the card when the selection has changed since it opened, or
    /// when the company is yours now.
    pub fn tend_company(&mut self) {
        let side = self.sandbox.side;
        if let Some(o) = &self.company {
            let theirs =
                (self.world.companies().get(o.company)).is_some_and(|c| c.employer() != Some(side));
            if !theirs || o.selection != self.selected.regiments() || self.watching.is_some() {
                self.company = None;
            }
        }
    }

    /// The name of player `p` for a company's words: "you" for the viewer.
    fn company_who(&self, p: PlayerId) -> String {
        if p == self.sandbox.side {
            "you".to_string()
        } else {
            party_name(&self.parties, p)
        }
    }

    /// The name of unit `u`, as the roster lists it.
    fn company_unit(&self, u: gc_sim::UnitId) -> &str {
        let name = self
            .units
            .names
            .get(usize::from(u))
            .map_or("?", |n| n.as_str());
        name.trim_start_matches("The ")
    }

    /// The open card's panel and chip, if a company's card is open.
    pub fn company_card(&self) -> Option<(ParleyPanel, Answer)> {
        let k = self.company.as_ref()?.company;
        Some((self.company_panel(k)?, self.company_answer(k)?))
    }

    /// The card's words for company `k`: its people, its price and its
    /// contract.
    fn company_panel(&self, k: usize) -> Option<ParleyPanel> {
        let side = self.sandbox.side;
        let c = self.world.companies().get(k)?;
        let s = &c.setup;
        let q = self.world.company_quote(side, k)?;
        let roster: Vec<&str> = s
            .roster
            .iter()
            .flatten()
            .map(|&u| self.company_unit(u))
            .collect();
        let tick = self.world.tick_count();
        Some(ParleyPanel {
            speaker: None,
            title: kind_name(s.kind).to_string(),
            kind: "Company".to_string(),
            met: true,
            stance: honour_word(s.honour).to_string(),
            stance_color: [120, 110, 90],
            liking: 0,
            trust: i32::from(s.honour),
            reasons: vec![
                format!("Captain: {}", self.company_unit(s.captain)),
                format!("Sworn: {}", roster.join(", ")),
            ],
            quotes: vec![
                format!("Price now: {}", cost_text(q.now.grub, q.now.marrow)),
                format!(
                    "Upkeep a minute: {}",
                    cost_text(q.upkeep.grub, q.upkeep.marrow)
                ),
                contract_text(c.duty, tick, |p| self.company_who(p)),
            ],
            asks: None,
            warning: None,
        })
    }

    /// What the viewer may offer company `k`: an outbid when another
    /// player has it, else a hire; the sim's answer, and the order.
    fn company_offer(&self, k: usize) -> Option<(bool, CompanyAnswer, Command)> {
        let side = self.sandbox.side;
        let c = self.world.companies().get(k)?;
        let company = k as u8;
        Some(
            if matches!(c.duty, Duty::Serving { owner, .. } if owner != side) {
                (
                    true,
                    self.world.outbid_check(side, k),
                    Command::Outbid { company },
                )
            } else {
                (
                    false,
                    self.world.hire_company_check(side, k),
                    Command::HireCompany { company },
                )
            },
        )
    }

    /// The chip for company `k`: Outbid when another player has it, else
    /// Hire (blocked, with the reason, when it is not for hire).
    fn company_answer(&self, k: usize) -> Option<Answer> {
        let c = self.world.companies().get(k)?;
        let name = kind_name(c.setup.kind);
        let (outbid, answer, _) = self.company_offer(k)?;
        let (label, icon) = if outbid {
            ("Outbid", Icon::Sword)
        } else {
            ("Hire", Icon::Fight)
        };
        let what = format!("{label} the {name}");
        Some(match answer {
            Ok(q) => Answer {
                label,
                detail: cost_short(q.now.grub, q.now.marrow),
                tip: format!(
                    "{what}: {} now, then {} a minute, for {} minutes.{}",
                    cost_text(q.now.grub, q.now.marrow),
                    cost_text(q.upkeep.grub, q.upkeep.marrow),
                    gc_sim::companies::TERM_SECS / 60,
                    if outbid {
                        " They change sides once out of a fight."
                    } else {
                        ""
                    }
                ),
                state: SlotState::Ready,
                icon,
                picture: None,
            },
            Err(why) => Answer {
                label,
                detail: String::new(),
                tip: format!("{what}: {}.", company_refusal(why)),
                state: SlotState::Blocked,
                icon,
                picture: None,
            },
        })
    }

    /// A grid key or click while a company's card is open: hire or outbid,
    /// or say why not. Whether the slot was the chip's.
    pub fn company_press(&mut self, slot: usize) -> bool {
        let Some(k) = self.company.as_ref().map(|o| o.company) else {
            return false;
        };
        if slot != SLOT_BUY || self.watching.is_some() {
            return false;
        }
        let Some((_, answer, command)) = self.company_offer(k) else {
            return true;
        };
        match answer {
            Ok(_) => self.orders([command]),
            Err(why) => self.refuse(company_refusal(why)),
        }
        true
    }

    /// The companies of yours among the selected regiments, each once.
    pub fn selected_companies(&self, side: PlayerId) -> Vec<usize> {
        let mut ks: Vec<usize> = (self.selected.regiments().iter())
            .filter_map(|&h| self.world.company_of(h))
            .filter(|&k| self.world.dismiss_company_check(side, k))
            .collect();
        ks.sort_unstable();
        ks.dedup();
        ks
    }

    /// The contract of the company regiment `h` is in, if it serves the
    /// viewer: its upkeep and whether it is unpaid, for the regiment's card.
    pub fn company_contract(&self, h: RegimentHandle) -> Option<gc_ui::hud::Mercenary> {
        let side = self.sandbox.side;
        let k = self.world.company_of(h)?;
        let Duty::Serving { owner, overdue, .. } = self.world.companies().get(k)?.duty else {
            return None;
        };
        let q = self.world.company_quote(side, k)?.upkeep;
        (owner == side).then_some(gc_ui::hud::Mercenary {
            upkeep: (q.grub, q.marrow),
            unpaid: overdue,
        })
    }

    /// The hover card's title for company regiment `h`, if it is one.
    pub fn company_hover_title(&self, h: RegimentHandle) -> Option<String> {
        let c = self.world.companies().get(self.world.company_of(h)?)?;
        Some(hover_line(c.setup.kind, c.duty, |p| self.company_who(p)))
    }

    /// The news of the last tick's company events that concern the viewer.
    pub fn company_news(&self) -> Vec<News> {
        let side = self.sandbox.side;
        let who = |p| party_name(&self.parties, p);
        let company_of = |e: Event| match e {
            Event::CompanyHired { company, .. }
            | Event::CompanyUnpaid { company, .. }
            | Event::CompanyLeft { company, .. }
            | Event::CompanyTurned { company, .. } => Some(usize::from(company)),
            _ => None,
        };
        (self.world.events().iter().copied())
            .filter_map(|e| {
                let c = self.world.companies().get(company_of(e)?)?;
                let line = news_line(e, c.setup.kind, side, who)?;
                Some(News::new(gc_ui::alerts::AlertKind::Site, line))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(p: PlayerId) -> String {
        format!("P{p}")
    }

    #[test]
    fn honour_has_three_words() {
        assert_eq!(honour_word(0), "Fickle");
        assert_eq!(honour_word(34), "Fickle");
        assert_eq!(honour_word(35), "Steady");
        assert_eq!(honour_word(64), "Steady");
        assert_eq!(honour_word(65), "Honourable");
        assert_eq!(honour_word(100), "Honourable");
    }

    #[test]
    fn a_clock_rounds_up_to_the_second() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(1), "0:01");
        assert_eq!(clock(252 * TICKS_PER_SECOND), "4:12");
    }

    #[test]
    fn the_contract_says_what_the_company_does() {
        let now = 1000;
        let serving = Duty::Serving {
            owner: 1,
            due: now + 33 * TICKS_PER_SECOND,
            overdue: false,
            ends: now + 252 * TICKS_PER_SECOND,
        };
        assert_eq!(contract_text(Duty::Free, now, who), "Free and for hire");
        assert_eq!(
            contract_text(serving, now, who),
            "Serving P1 for 4:12 more, next upkeep in 33 s"
        );
        let Duty::Serving {
            owner, due, ends, ..
        } = serving
        else {
            unreachable!()
        };
        let overdue = Duty::Serving {
            owner,
            due,
            overdue: true,
            ends,
        };
        assert!(contract_text(overdue, now, who).ends_with("Unpaid! Pay or they walk"));
        let leaving = Duty::Leaving {
            from: 1,
            to: Some((2, 0)),
        };
        assert_eq!(
            contract_text(leaving, now, who),
            "Leaving P1 once out of the fight, then to P2"
        );
        let turning = Duty::Turning { to: 2, lapses: 0 };
        assert_eq!(contract_text(turning, now, who), "Walking over to P2");
        assert_eq!(contract_text(Duty::Gone, now, who), "Gone");
        // A term already run out reads as no time left, not a wrapped clock.
        assert!(contract_text(serving, now + 999_999, who).contains("0:00 more"));
    }

    #[test]
    fn the_hover_line_names_the_kind_and_the_employer() {
        assert_eq!(
            hover_line(CompanyKind::Ronin, Duty::Free, who),
            "Ronin Company (company): Free, for hire"
        );
        let serving = Duty::Serving {
            owner: 3,
            due: 0,
            overdue: false,
            ends: 0,
        };
        assert_eq!(
            hover_line(CompanyKind::Tamers, serving, who),
            "Titan-spawn Tamers (company): serving P3"
        );
    }

    #[test]
    fn the_news_tells_only_what_concerns_the_viewer() {
        let hired = Event::CompanyHired {
            company: 0,
            owner: 0,
        };
        let k = CompanyKind::Ronin;
        assert_eq!(
            news_line(hired, k, 0, who).as_deref(),
            Some("You hired the Ronin Company")
        );
        assert_eq!(news_line(hired, k, 1, who), None);
        let left = Event::CompanyLeft {
            company: 1,
            from: 0,
        };
        assert_eq!(
            news_line(left, CompanyKind::Tamers, 0, who).as_deref(),
            Some("The Titan-spawn Tamers left your service")
        );
        let turned = Event::CompanyTurned {
            company: 2,
            from: 0,
            to: 1,
        };
        assert_eq!(
            news_line(turned, k, 0, who).as_deref(),
            Some("The Ronin Company took P1's coin and will change sides")
        );
        assert!(news_line(turned, k, 1, who).unwrap().contains("your coin"));
        assert_eq!(news_line(turned, k, 2, who), None);
    }
}
