//! Frontier sites in play (docs/47 stage 3): their marks on the ground and
//! the minimap, their tooltips, the news and the edge alert for what happens
//! at one, and the Rob button. Clicking a lost caravan (its block, or the
//! ground by it with nothing of yours there) opens the Rob button on the
//! grid's first slot, as a click on a hamlet opens its parley buttons. The button shows its answer first,
//! from the simulation's own check (`World::rob_check`); the order is
//! `Command::Rob`. The words are in `site_marks.rs`.

use gc_sim::events::Event;
use gc_sim::sites::{Site, SiteKind};
use gc_sim::{Command, RegimentHandle};
use gc_ui::hud::{GRID_SLOTS, SlotState};
use gc_ui::icons::Icon;
use gc_ui::news::News;
use glam::Vec2;

use crate::parley::{Answer, SLOT_BUY};
use crate::{Running, from_fx_vec, site_marks};

/// What a click offers to take: the caravan at this site, or the grain a
/// hamlet asked the viewer for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loot {
    Caravan(usize),
    Grain,
}

/// What the Rob (or Keep) button is open for, and the selection that stood when
/// it was opened (a change of selection closes it).
#[derive(Clone, Debug)]
pub struct RobOpen {
    pub loot: Loot,
    selection: Vec<RegimentHandle>,
}

impl Running {
    /// The sites shown to the viewer's side, by site number.
    pub fn shown_sites(&self) -> impl Iterator<Item = (usize, &Site)> + '_ {
        let (side, all) = (self.sandbox.side, self.reveal_all);
        (self.world.sites().iter().enumerate())
            .filter(move |(_, s)| site_marks::shown(s, side, all))
    }

    /// Where site `s` is on the ground: a caravan where it stands, else the
    /// site's spot.
    fn site_spot(&self, s: &Site) -> Vec2 {
        let caravan = (s.caravan)
            .and_then(|h| self.world.regiments.get(h))
            .map(|r| from_fx_vec(r.position));
        caravan.unwrap_or_else(|| from_fx_vec(s.setup.at))
    }

    /// The site the mouse is on, if any: the ground within a few tiles of
    /// a shown site (a caravan where it stands, so on its block too).
    pub fn site_under_cursor(&self) -> Option<usize> {
        self.site_at(self.ground_under_cursor()?)
    }

    /// The shown site whose waiting caravan's block the mouse is on.
    pub fn caravan_at_cursor(&self) -> Option<usize> {
        let h = self.regiment_containing_cursor()?;
        let (k, _) = self.shown_sites().find(|(_, s)| s.caravan == Some(h))?;
        Some(k)
    }

    /// The shown site at ground point `p`, if any.
    pub fn site_at(&self, p: Vec2) -> Option<usize> {
        let spots = self.shown_sites().map(|(k, s)| (k, self.site_spot(s)));
        site_marks::site_at(spots, p)
    }

    /// Whether site `k` is a lost caravan still waiting.
    fn caravan_waits(&self, k: usize) -> bool {
        (self.world.sites().get(k)).is_some_and(|s| s.caravan.is_some())
    }

    /// The tooltip for the mouse on site `k`: its title and lines. A barrow
    /// has none here (its camp's tooltip says it).
    pub fn site_tip(&self, k: usize) -> Option<(String, Vec<String>)> {
        let s = self.world.sites().get(k)?;
        if s.setup.kind == SiteKind::Barrow {
            return None;
        }
        let kind = s.setup.kind;
        let settled = self.site_settled(k);
        if kind == SiteKind::Caravan && settled && s.caravan.is_none() && s.taken.is_none() {
            let title = site_marks::kind_name(kind).to_string();
            return Some((title, vec!["Gone on its way".to_string()]));
        }
        let secs = site_marks::leaves_in_secs(s.leaves, self.world.tick_count());
        let (title, mut lines) = site_marks::site_tip(kind, settled, secs);
        if kind == SiteKind::Caravan && s.caravan.is_some() {
            lines.push("Click it to rob it".to_string());
        }
        Some((title, lines))
    }

    /// A mark on the ground at each shown site (dark once taken).
    pub fn push_site_marks(&mut self) {
        let (side, all) = (self.sandbox.side, self.reveal_all);
        for (k, s) in self.world.sites().iter().enumerate() {
            if site_marks::shown(s, side, all) {
                let at = from_fx_vec(s.setup.at);
                let settled = self.settled_sites.get(k) == Some(&true);
                site_marks::push_mark(&mut self.instances, at, s.setup.kind, settled);
            }
        }
    }

    /// Whether site `k` was settled when the viewer last saw it: a rival
    /// taking one out of sight is not told.
    pub fn site_settled(&self, k: usize) -> bool {
        self.settled_sites.get(k) == Some(&true)
    }

    /// Look again at the sites in sight.
    pub fn refresh_settled_sites(&mut self) {
        let sites = self.world.sites();
        self.settled_sites.resize(sites.len(), false);
        for (s, known) in sites.iter().zip(&mut self.settled_sites) {
            if self.reveal_all || self.fog.sees_at(from_fx_vec(s.setup.at)) {
                *known = site_marks::settled(s);
            }
        }
    }

    /// The shown sites for the minimap, as (spot, colour) pairs.
    pub fn site_dots(&self) -> Vec<(Vec2, [u8; 3])> {
        (self.shown_sites())
            .map(|(k, s)| {
                let color = site_marks::mark_color(s.setup.kind, self.site_settled(k));
                (self.site_spot(s), color)
            })
            .collect()
    }

    /// Open the Rob button for the caravan at site `k`, if one waits there.
    pub fn open_rob(&mut self, k: usize) {
        self.offer(Loot::Caravan(k));
    }

    /// Open the Keep button for the grain a hamlet asked the viewer for.
    pub fn open_grain(&mut self) {
        self.offer(Loot::Grain);
    }

    fn offer(&mut self, loot: Loot) {
        if self.loot_waits(loot) {
            self.rob = Some(RobOpen {
                loot,
                selection: self.selected.regiments().to_vec(),
            });
        }
    }

    fn loot_waits(&self, loot: Loot) -> bool {
        match loot {
            Loot::Caravan(k) => self.caravan_waits(k),
            Loot::Grain => self.world.grain_check(self.sandbox.side).is_ok(),
        }
    }

    /// Close the Rob button when the selection has changed since it opened,
    /// or when what it is for is gone.
    pub fn tend_rob(&mut self) {
        if let Some(r) = &self.rob
            && (!self.loot_waits(r.loot)
                || r.selection != self.selected.regiments()
                || self.watching.is_some())
        {
            self.rob = None;
        }
    }

    /// The Rob button: its tooltip says the loot, the warning and, when the
    /// simulation would refuse, why.
    pub fn rob_answer(&self) -> Option<Answer> {
        let site = match self.rob.as_ref()?.loot {
            Loot::Caravan(k) => k,
            Loot::Grain => return Some(self.keep_answer()),
        };
        let answer = self.world.rob_check(self.sandbox.side, site);
        Some(Answer {
            label: "Rob",
            detail: match answer {
                Ok((grub, marrow)) => crate::hamlet_marks::cost_short(grub, marrow),
                Err(_) => String::new(),
            },
            tip: site_marks::rob_tip(answer),
            state: if answer.is_ok() {
                SlotState::Ready
            } else {
                SlotState::Blocked
            },
            icon: Icon::Sword,
            picture: None,
        })
    }

    /// The Keep button for a hamlet's grain, with its answer.
    fn keep_answer(&self) -> Answer {
        let answer = self.world.grain_check(self.sandbox.side);
        Answer {
            label: "Keep",
            detail: answer.map_or(String::new(), |g| crate::hamlet_marks::cost_short(g, 0)),
            tip: crate::plea_ui::keep_tip(answer),
            state: if answer.is_ok() {
                SlotState::Ready
            } else {
                SlotState::Blocked
            },
            icon: Icon::Grub,
            picture: None,
        }
    }

    /// Put the Rob button on the grid's first slot.
    pub fn rob_grid<'a>(answer: &'a Answer, grid: &mut [gc_ui::hud::GridSlot<'a>; GRID_SLOTS]) {
        grid[SLOT_BUY] = answer.slot();
    }

    /// A grid key or click while the Rob button is open: rob the caravan, or
    /// say why not. Whether the slot was the button's.
    pub fn rob_press(&mut self, slot: usize) -> bool {
        let Some(loot) = self.rob.as_ref().map(|r| r.loot) else {
            return false;
        };
        if slot != SLOT_BUY || self.watching.is_some() {
            return false;
        }
        let side = self.sandbox.side;
        let order = match loot {
            Loot::Caravan(k) => {
                (self.world.rob_check(side, k)).map(|_| Command::Rob { site: k as u8 })
            }
            Loot::Grain => self.world.grain_check(side).map(|_| Command::KeepGrain),
        };
        match order {
            Ok(order) => self.orders([order]),
            Err(why) => self.refuse(crate::hamlet_marks::refusal_words(why)),
        }
        true
    }

    /// The news of the last tick's site events, only those the viewer can
    /// know: a site found by their side (with an edge alert where), what
    /// they took, claimed, rescued or robbed, and a caravan they had found
    /// going on its way.
    pub fn site_news(&mut self) -> Vec<News> {
        let mut lines: Vec<News> = Vec::new();
        let told = |line: String| News::new(gc_ui::alerts::AlertKind::Site, line);
        if self.world.sites().is_empty() {
            return lines;
        }
        let (side, all) = (self.sandbox.side, self.reveal_all);
        let (world, hud) = (&self.world, &mut self.hud);
        let tick = world.tick_count();
        for &e in world.events() {
            match e {
                Event::FirstSight { player, site, at } if player == side => {
                    if let Some(s) = world.sites().get(usize::from(site)) {
                        hud.note(gc_ui::alerts::AlertKind::Site, from_fx_vec(at), tick);
                        lines.push(told(site_marks::found_line(s.setup.kind)).at(from_fx_vec(at)));
                    }
                }
                Event::CacheTaken { player, .. } if player == side => {
                    lines.push(told(site_marks::cache_line()));
                }
                Event::ScarClaimed { player, .. } if player == side => {
                    lines.push(told(site_marks::scar_line().to_string()));
                }
                Event::CaravanRescued { player, .. } if player == side => {
                    lines.push(told(site_marks::rescued_line()));
                }
                Event::CaravanRobbed { player, .. } if player == side => {
                    lines.push(told(site_marks::robbed_line()));
                }
                Event::CaravanGone { at } => {
                    let known = (world.sites().iter())
                        .any(|s| s.setup.at == at && site_marks::shown(s, side, all));
                    if known {
                        lines.push(told(site_marks::gone_line().to_string()).at(from_fx_vec(at)));
                    }
                }
                _ => {}
            }
        }
        lines
    }
}
