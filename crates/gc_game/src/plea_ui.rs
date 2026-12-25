//! Pleas on screen (docs/56-pleas.md): what a hamlet asks of you, as news
//! with an edge alert, a mark on the ground and the minimap, a tooltip there
//! and a band in the hamlet's parley panel. When the grain lies at the camp
//! you cleared, a click on the mark opens the Keep button (`site_ui.rs`).
//! All of it is read from the simulation (`World::plea`).

use gc_render::BoxInstance;
use gc_sim::events::Event;
use gc_sim::hamlets::{RUMOUR_SECS, Refused};
use gc_sim::pleas::{
    FAVOUR_SECS, FREE_SECS, GRAIN_GRUB, GUARD_SECS, Plea, PleaEnd, PleaKind, THANKS_GRUB,
};
use gc_ui::alerts::AlertKind;
use gc_ui::news::News;
use glam::Vec2;

use crate::camp_marks::push_dashed_ring;
use crate::company_ui::clock;
use crate::hamlet_marks::refusal_words;
use crate::{Running, from_fx_vec};

/// The colour of a plea's mark.
pub const COLOR: [u8; 3] = [250, 215, 90];
/// How near its mark a click or the mouse is on it, tiles.
const REACH: f32 = 3.0;

/// What a hamlet asks, in its own words. `who` is the rival a toll is about.
pub fn ask_words(kind: PleaKind, who: &str) -> String {
    match kind {
        PleaKind::SeedGrain => "Creeps took our seed grain. Clear their camp for us.".into(),
        PleaKind::Guard => {
            format!("We are afraid. Stand on our green for {GUARD_SECS} seconds.")
        }
        PleaKind::LeanWinter => "Our stores are empty. Send us a gift of Grub.".into(),
        PleaKind::Toll => format!("{who}'s men live off us. Come and drive them away."),
    }
}

/// What answering brings.
pub fn thanks_words(kind: PleaKind) -> String {
    match kind {
        PleaKind::SeedGrain => format!(
            "They send a Militia regiment, its first {} minutes paid ({THANKS_GRUB} Grub if it can't come)",
            FREE_SECS / 60
        ),
        PleaKind::Guard => format!(
            "They trade with you at Friendly prices for {} minutes",
            FAVOUR_SECS / 60
        ),
        PleaKind::LeanWinter => "The gift counts twice".into(),
        PleaKind::Toll => {
            format!(
                "They show you that rival's base for {RUMOUR_SECS} seconds ({THANKS_GRUB} Grub if it has none)"
            )
        }
    }
}

/// The news line for how a plea ended.
fn end_line(name: &str, kind: PleaKind, end: PleaEnd) -> String {
    match end {
        PleaEnd::Answered => format!("{name} thanks you. {}", thanks_words(kind)),
        PleaEnd::Kept => format!("You kept {name}'s grain (+{GRAIN_GRUB} Grub). They won't forget"),
        PleaEnd::Lapsed => format!("{name} no longer needs your help"),
    }
}

/// The Keep button's tooltip.
pub fn keep_tip(answer: Result<u32, Refused>) -> String {
    match answer {
        Ok(grub) => format!(
            "Keep the grain: {grub} Grub. The hamlet thinks the worse of you and sends no \
             Militia. Leave it, and they fetch it themselves."
        ),
        Err(why) => format!("Keep the grain: {}.", refusal_words(why)),
    }
}

impl Running {
    /// The viewer's plea and the name of the hamlet that asks.
    fn plea(&self) -> Option<(Plea, &'static str)> {
        let plea = self.world.plea(self.sandbox.side)?;
        Some((plea, self.plea_name(&plea)?))
    }

    fn plea_name(&self, plea: &Plea) -> Option<&'static str> {
        (self.hamlet_called(usize::from(plea.hamlet))).map(|(name, _)| name)
    }

    /// What `plea` asks, with the rival named.
    fn plea_words(&self, plea: &Plea) -> String {
        let who = (plea.kind == PleaKind::Toll)
            .then(|| self.parties.get(usize::from(plea.about)))
            .flatten()
            .map_or("A rival", |p| p.name.as_str());
        ask_words(plea.kind, who)
    }

    /// How far along `plea` is and how long is left.
    fn plea_state(&self, plea: &Plea) -> String {
        let left = clock(plea.until.saturating_sub(self.world.tick_count()));
        match plea.kind {
            PleaKind::SeedGrain if plea.grain => format!("They fetch it in {left}"),
            PleaKind::Guard => format!("{} of {GUARD_SECS} s stood, {left} left", plea.stood),
            _ => format!("{left} left"),
        }
    }

    /// What hamlet `k` asks of the viewer now, for its panel.
    pub fn asks_of_you(&self, k: usize) -> Option<String> {
        let (plea, _) = self.plea()?;
        (usize::from(plea.hamlet) == k)
            .then(|| format!("{} ({})", self.plea_words(&plea), self.plea_state(&plea)))
    }

    /// Whether ground point `p` is on the mark of the viewer's plea.
    fn on_plea(&self, p: Vec2) -> Option<(Plea, &'static str)> {
        self.plea()
            .filter(|(plea, _)| from_fx_vec(plea.at).distance(p) <= REACH)
    }

    /// Whether a click now is for the grain a hamlet asked the viewer for.
    /// The troops that cleared the camp often stand on it: a click on one of
    /// them picks it, and a click on it once picked is for the grain.
    pub fn grain_clicked(&self) -> bool {
        let on_grain = (self.ground_under_cursor())
            .and_then(|p| self.on_plea(p))
            .is_some_and(|(plea, _)| plea.grain);
        let ours = self.regiment_containing_cursor().filter(|&h| {
            (self.world.regiments.get(h)).is_some_and(|r| r.owner == self.sandbox.side)
        });
        on_grain && ours.is_none_or(|h| self.selected.regiments().contains(&h))
    }

    /// The tooltip for the mouse on the mark of a plea at `p`.
    pub fn plea_tip(&self, p: Vec2) -> Option<(String, Vec<String>)> {
        let (plea, name) = self.on_plea(p)?;
        if plea.grain {
            let lines = vec![
                self.plea_state(&plea),
                "Leave it for them, or click it to keep it".to_string(),
            ];
            return Some((format!("{name}'s grain"), lines));
        }
        let lines = vec![
            self.plea_words(&plea),
            thanks_words(plea.kind),
            self.plea_state(&plea),
        ];
        Some((format!("{name} asks"), lines))
    }

    /// The plea's mark on the ground: two rings, unlike any other mark.
    pub fn push_plea_mark(&mut self) {
        if let Some((plea, _)) = self.plea() {
            push_mark(&mut self.instances, from_fx_vec(plea.at));
        }
    }

    /// The plea's place for the minimap.
    pub fn plea_dot(&self) -> Option<(Vec2, [u8; 3])> {
        let (plea, _) = self.plea()?;
        Some((from_fx_vec(plea.at), COLOR))
    }

    /// The news of the last tick's pleas, the viewer's own only: what is
    /// asked with an edge alert at the place, how it ended at the hamlet.
    pub fn plea_news(&mut self) -> Vec<News> {
        let side = self.sandbox.side;
        let mut lines = Vec::new();
        for &e in self.world.events() {
            let (plea, end) = match e {
                Event::PleaMade { player, plea } | Event::GrainFound { player, plea }
                    if player == side =>
                {
                    (plea, None)
                }
                Event::PleaEnded { player, plea, end } if player == side => (plea, Some(end)),
                _ => continue,
            };
            let k = usize::from(plea.hamlet);
            let (Some(name), Some(home)) = (self.plea_name(&plea), self.world.hamlets().nth(k))
            else {
                continue;
            };
            let (line, at) = match end {
                Some(end) => (end_line(name, plea.kind, end), home.at),
                None if plea.grain => (
                    format!("{name}: Our grain! We'll come for it. Leave it lying."),
                    plea.at,
                ),
                None => (format!("{name}: {}", self.plea_words(&plea)), plea.at),
            };
            let at = from_fx_vec(at);
            if end.is_none() {
                (self.hud).note(AlertKind::Site, at, self.world.tick_count());
            }
            lines.push(News::new(AlertKind::Site, line).at(at));
        }
        lines
    }
}

fn push_mark(instances: &mut Vec<BoxInstance>, at: Vec2) {
    push_dashed_ring(instances, at, 2.6, 14, [0.5, 0.07, 0.2], COLOR);
    push_dashed_ring(instances, at, 3.4, 18, [0.4, 0.05, 0.12], COLOR);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_plea_says_what_and_what_for() {
        for kind in PleaKind::ALL {
            let ask = ask_words(kind, "Blue");
            assert!((20..=75).contains(&ask.len()), "{ask}");
            assert!(!thanks_words(kind).is_empty());
        }
        assert_eq!(
            ask_words(PleaKind::Toll, "Blue"),
            "Blue's men live off us. Come and drive them away."
        );
        assert_eq!(
            end_line("Ashby", PleaKind::SeedGrain, PleaEnd::Kept),
            "You kept Ashby's grain (+100 Grub). They won't forget"
        );
    }

    #[test]
    fn the_mark_is_two_rings() {
        let mut boxes = Vec::new();
        push_mark(&mut boxes, Vec2::new(10.0, 10.0));
        assert_eq!(boxes.len(), 32);
    }
}
