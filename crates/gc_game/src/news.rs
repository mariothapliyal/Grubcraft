//! News for the feed: camps, hamlets, weather and fire.

use gc_match::battle::party_name;
use gc_ui::alerts::AlertKind;
use gc_ui::news::News;

use crate::convert::{from_fx_vec, fx_to_f32};
use crate::{Running, camp_marks, hamlet_marks};

impl Running {
    /// The news of the last tick's creep camps cleared (the loot, when it
    /// was the viewer's side, and an alert badge where; who did it, when the
    /// camp is in sight) and of items the viewer's heroes took.
    pub(crate) fn camp_news(&mut self) -> Vec<News> {
        let side = self.sandbox.side;
        let tick = self.world.tick_count();
        let mut lines = Vec::new();
        let mut cleared = Vec::new();
        for &e in self.world.events() {
            match e {
                gc_sim::events::Event::CampCleared { camp, by, at } => {
                    let at = from_fx_vec(at);
                    let loot = self.world.camps().nth(usize::from(camp));
                    let (grub, marrow) = loot.map_or((0, 0), |v| (v.grub, v.marrow));
                    if by == Some(side) {
                        self.hud.note(AlertKind::Camp, at, tick);
                        let line = camp_marks::cleared_line(true, "", grub, marrow);
                        lines.push(News::new(AlertKind::Camp, line).at(at));
                        cleared.push((usize::from(camp), at));
                    } else if let Some(by) = by
                        && (self.reveal_all || self.fog.sees_tile((at.x as i32, at.y as i32)))
                    {
                        let who = party_name(&self.parties, by);
                        let line = camp_marks::cleared_line(false, &who, grub, marrow);
                        lines.push(News::new(AlertKind::Camp, line).at(at));
                    }
                }
                gc_sim::events::Event::ItemTaken {
                    hero, owner, item, ..
                } if owner == side => {
                    let name = (self.world.regiments.get(hero))
                        .and_then(|r| self.units.names.get(usize::from(r.unit)));
                    if let (Some(card), Some(name)) = (camp_marks::item_card(item), name) {
                        let line =
                            camp_marks::took_line(name.trim_start_matches("The "), card.name);
                        lines.push(News::new(AlertKind::Hero, line));
                    }
                }
                _ => {}
            }
        }
        for (camp, at) in cleared {
            lines.extend(self.thank_for_camp(camp, at));
        }
        lines
    }

    /// The news of the last tick's hamlet events, only those the viewer can
    /// know: a hamlet they met, one that now counts them differently (one
    /// they have met), a sack they did or can see, and a hamlet they know
    /// raising a guard again.
    pub(crate) fn hamlet_news(&mut self) -> Vec<News> {
        let side = self.sandbox.side;
        let mut lines = Vec::new();
        for &e in self.world.events() {
            use gc_sim::events::Event;
            // The viewer's own mercenaries: hired, unpaid or gone.
            match e {
                Event::Hired {
                    hamlet,
                    owner,
                    regiment,
                    kind,
                } if owner == side => {
                    let k = usize::from(hamlet);
                    if let Some(view) = self.world.hamlets().nth(k) {
                        let name = hamlet_marks::hamlet_name(k, view.kind);
                        let line = hamlet_marks::hired_line(kind, name);
                        lines.push(News::new(AlertKind::Site, line).at(from_fx_vec(view.at)));
                    }
                    if let Some(unit) = self.hired_unit_name(regiment) {
                        let regs = &self.world.regiments;
                        (self.hired_names).retain(|&(h, _)| regs.get(h).is_some());
                        self.hired_names.push((regiment, unit));
                    }
                    continue;
                }
                Event::UpkeepUnpaid { owner, regiment } if owner == side => {
                    let unit = self.hired_unit_name(regiment);
                    let line = hamlet_marks::unpaid_line(unit.as_deref().unwrap_or("A mercenary"));
                    lines.push(News::new(AlertKind::Site, line));
                    continue;
                }
                Event::MercenaryLeft { owner, regiment } if owner == side => {
                    let at = self.hired_names.iter().position(|(h, _)| *h == regiment);
                    let unit = at.map(|i| self.hired_names.swap_remove(i).1);
                    let line = hamlet_marks::left_line(unit.as_deref().unwrap_or("A mercenary"));
                    lines.push(News::new(AlertKind::Site, line));
                    continue;
                }
                _ => {}
            }
            let (k, view) = match e {
                Event::HamletMet { hamlet, .. }
                | Event::HamletStance { hamlet, .. }
                | Event::HamletSacked { hamlet, .. }
                | Event::HamletRaised { hamlet, .. } => (
                    usize::from(hamlet),
                    self.world.hamlets().nth(usize::from(hamlet)),
                ),
                _ => continue,
            };
            let Some(view) = view else {
                continue;
            };
            let name = hamlet_marks::hamlet_name(k, view.kind);
            let met = view.known >> side & 1 != 0;
            let village = from_fx_vec(view.at);
            let told = |line: String| News::new(AlertKind::Site, line).at(village);
            match e {
                Event::HamletMet { players, .. } if players >> side & 1 != 0 => {
                    lines.push(told(hamlet_marks::met_line(name, view.kind)));
                }
                Event::HamletStance { player, stance, .. } if player == side && met => {
                    lines.push(told(hamlet_marks::stance_line(name, stance)));
                }
                Event::HamletSacked {
                    by,
                    grub,
                    marrow,
                    at,
                    ..
                } => {
                    let at = from_fx_vec(at);
                    if by == side {
                        self.folk.sacked = Some((k, None));
                        let line = hamlet_marks::sacked_line(true, "", name, grub, marrow);
                        lines.push(told(line));
                    } else if self.reveal_all || self.fog.sees_tile((at.x as i32, at.y as i32)) {
                        let who = party_name(&self.parties, by);
                        self.folk.sacked = Some((k, Some(who.clone())));
                        let line = hamlet_marks::sacked_line(false, &who, name, grub, marrow);
                        lines.push(told(line));
                    }
                }
                Event::HamletRaised { at, .. } if met => {
                    let at = from_fx_vec(at);
                    if self.reveal_all || self.fog.sees_tile((at.x as i32, at.y as i32)) {
                        lines.push(told(hamlet_marks::raised_line(name)));
                    }
                }
                _ => {}
            }
        }
        lines
    }

    /// A storm, fog or snow coming in or clearing, and woods catching fire
    /// (by lightning or not) near the viewer's troops or base, since the
    /// last tick.
    pub(crate) fn weather_and_fire_news(&mut self, news: &mut Vec<&'static str>) {
        let world = &self.world;
        let side = self.sandbox.side;
        news.extend(self.sky_news.weather(world.weather()));
        let troops = (world.regiments.iter())
            .filter(|r| r.owner == side)
            .map(|r| (fx_to_f32(r.position.x), fx_to_f32(r.position.y)));
        let base = (world
            .structures()
            .into_iter()
            .flat_map(gc_sim::Structures::iter))
        .filter(|b| b.owner == side)
        .map(|b| [b.tile.0, b.tile.1, i32::from(b.width), i32::from(b.depth)]);
        news.extend(
            self.sky_news
                .fires(world.tick_count(), world.fires(), troops, base),
        );
    }
}
