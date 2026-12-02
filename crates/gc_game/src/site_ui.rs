//! Frontier sites in play (docs/47 stage 3): their marks on the ground and
//! the minimap, their tooltips, the news and the edge alert for what happens
//! at one, and the Rob button. Clicking a lost caravan (with nothing of yours
//! under the mouse) opens the Rob button on the grid's first slot, as a click
//! on a hamlet opens its parley buttons. The button shows its answer first,
//! from the simulation's own check (`World::rob_check`); the order is
//! `Command::Rob`. The words are in `site_marks.rs`.

use gc_sim::events::Event;
use gc_sim::sites::{Site, SiteKind};
use gc_sim::{Command, RegimentHandle};
use gc_ui::hud::{GRID_SLOTS, SlotState};
use gc_ui::icons::Icon;
use glam::Vec2;

use crate::parley::{Answer, SLOT_BUY};
use crate::{Running, from_fx_vec, site_marks};

/// The caravan whose Rob button is open, and the selection that stood when
/// it was opened (a change of selection closes it).
#[derive(Clone, Debug)]
pub struct RobOpen {
    pub site: usize,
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

    /// The site the mouse is on, if any: a caravan's block, else the ground
    /// within a few tiles of a shown site.
    pub fn site_under_cursor(&self) -> Option<usize> {
        if let Some(h) = self.regiment_containing_cursor()
            && let Some((k, _)) = self.shown_sites().find(|(_, s)| s.caravan == Some(h))
        {
            return Some(k);
        }
        let p = self.ground_under_cursor()?;
        let spots = self.shown_sites().map(|(k, s)| (k, self.site_spot(s)));
        site_marks::site_at(spots, p)
    }

    /// The tooltip for the mouse on site `k`: its title and lines. A barrow
    /// has none here (its camp's tooltip says it).
    pub fn site_tip(&self, k: usize) -> Option<(String, Vec<String>)> {
        let s = self.world.sites().get(k)?;
        if s.setup.kind == SiteKind::Barrow {
            return None;
        }
        let secs = site_marks::leaves_in_secs(s.leaves, self.world.tick_count());
        let secs = secs.filter(|_| s.caravan.is_some());
        let (title, mut lines) = site_marks::site_tip(s.setup.kind, s.taken.is_some(), secs);
        if s.setup.kind == SiteKind::Caravan && s.caravan.is_some() {
            lines.push("Click it to rob it".to_string());
        }
        Some((title, lines))
    }

    /// Whether the mouse is on a shown relic barrow, for its camp's tooltip
    /// to say what it is.
    pub fn barrow_under_cursor(&self) -> bool {
        let Some(p) = self.ground_under_cursor() else {
            return false;
        };
        let spots = (self.shown_sites())
            .filter(|(_, s)| s.setup.kind == SiteKind::Barrow)
            .map(|(k, s)| (k, self.site_spot(s)));
        site_marks::site_at(spots, p).is_some()
    }

    /// A mark on the ground at each shown site (dark once taken).
    pub fn push_site_marks(&mut self) {
        let marks: Vec<(Vec2, SiteKind, bool)> = (self.shown_sites())
            .map(|(_, s)| (from_fx_vec(s.setup.at), s.setup.kind, s.taken.is_some()))
            .collect();
        for (at, kind, taken) in marks {
            site_marks::push_mark(&mut self.instances, at, kind, taken);
        }
    }

    /// The shown sites for the minimap, as (spot, colour) pairs.
    pub fn site_dots(&self) -> Vec<(Vec2, [u8; 3])> {
        (self.shown_sites())
            .map(|(_, s)| {
                let color = site_marks::mark_color(s.setup.kind, s.taken.is_some());
                (self.site_spot(s), color)
            })
            .collect()
    }

    /// Open the Rob button for the caravan at site `k`, if one waits there.
    pub fn open_rob(&mut self, k: usize) {
        let waiting = self
            .world
            .sites()
            .get(k)
            .is_some_and(|s| s.caravan.is_some());
        if waiting {
            self.rob = Some(RobOpen {
                site: k,
                selection: self.selected.regiments().to_vec(),
            });
        }
    }

    /// Close the Rob button when the selection has changed since it opened,
    /// or when the caravan is gone.
    pub fn tend_rob(&mut self) {
        if let Some(r) = &self.rob {
            let waiting = (self.world.sites().get(r.site)).is_some_and(|s| s.caravan.is_some());
            if !waiting || r.selection != self.selected.regiments() || self.watching.is_some() {
                self.rob = None;
            }
        }
    }

    /// The Rob button: its tooltip says the loot, the warning and, when the
    /// simulation would refuse, why.
    pub fn rob_answer(&self) -> Option<Answer> {
        let site = self.rob.as_ref()?.site;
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
        })
    }

    /// Put the Rob button on the grid's first slot.
    pub fn rob_grid<'a>(answer: &'a Answer, grid: &mut [gc_ui::hud::GridSlot<'a>; GRID_SLOTS]) {
        grid[SLOT_BUY] = gc_ui::hud::GridSlot {
            label: answer.label,
            detail: &answer.detail,
            state: answer.state,
            icon: answer.icon,
            tip: &answer.tip,
        };
    }

    /// A grid key or click while the Rob button is open: rob the caravan, or
    /// say why not. Whether the slot was the button's.
    pub fn rob_press(&mut self, slot: usize) -> bool {
        let Some(site) = self.rob.as_ref().map(|r| r.site) else {
            return false;
        };
        if slot != SLOT_BUY || self.watching.is_some() {
            return false;
        }
        match self.world.rob_check(self.sandbox.side, site) {
            Ok(_) => self.orders([Command::Rob { site: site as u8 }]),
            Err(why) => self.say(crate::hamlet_marks::refusal_words(why)),
        }
        true
    }

    /// The news of the last tick's site events, only those the viewer can
    /// know: a site found by their side (with an edge alert where), what
    /// they took, claimed, rescued or robbed, and a caravan they had found
    /// going on its way.
    pub fn site_news(&mut self) -> Vec<String> {
        let side = self.sandbox.side;
        let tick = self.world.tick_count();
        let mut lines = Vec::new();
        let events: Vec<Event> = self.world.events().to_vec();
        for e in events {
            match e {
                Event::FirstSight { player, site, at } if player == side => {
                    let kind = self
                        .world
                        .sites()
                        .get(usize::from(site))
                        .map(|s| s.setup.kind);
                    if let Some(kind) = kind {
                        self.hud
                            .note(gc_ui::alerts::AlertKind::Site, from_fx_vec(at), tick);
                        lines.push(site_marks::found_line(kind));
                    }
                }
                Event::CacheTaken { player, .. } if player == side => {
                    lines.push(site_marks::cache_line());
                }
                Event::ScarClaimed { player, .. } if player == side => {
                    lines.push(site_marks::scar_line().to_string());
                }
                Event::CaravanRescued { player, .. } if player == side => {
                    lines.push(site_marks::rescued_line());
                }
                Event::CaravanRobbed { player, .. } if player == side => {
                    lines.push(site_marks::robbed_line());
                }
                Event::CaravanGone { at } => {
                    let known = self.shown_sites().any(|(_, s)| s.setup.at == at);
                    if known {
                        lines.push(site_marks::gone_line().to_string());
                    }
                }
                _ => {}
            }
        }
        lines
    }
}
