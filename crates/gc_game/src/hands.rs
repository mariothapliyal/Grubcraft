//! The controls a strategy player reaches for: clicks that take a whole
//! type, the whole army, Tab between types, training shared out over
//! buildings, and what the control-group bar shows. The plain rules are in
//! `selection.rs`.

use std::time::Instant;

use gc_audio::VoiceLine;
use gc_sim::{RegimentHandle, StructureHandle, UnitId};
use gc_ui::Icon;
use gc_ui::group_bar::GroupTab;
use gc_ui::hud::HudLayout;
use glam::{Vec2, Vec3};

use crate::camera::Glide;
use crate::convert::drawn_position;
use crate::selection::{Clicks, Focus, Kind, Picked, Promised};
use crate::{
    DOUBLE_TAP, Running, army_label, buildings, conquest_card, person_hud, selection, sounds,
};

/// What these controls keep between frames; a new match starts it afresh.
#[derive(Default)]
pub(crate) struct Hands {
    pub(crate) clicks: Clicks,
    pub(crate) focus: Focus,
    pub(crate) promised: Promised,
    /// The buildings in control groups 0 to 9: a group holds regiments or
    /// buildings, never both.
    pub(crate) building_groups: [Vec<StructureHandle>; 10],
    pub(crate) glide: Glide,
    /// The saved views: where, how far out and which way.
    pub(crate) views: [Option<(Vec2, f32, f32)>; 4],
}

impl Running {
    /// The type of regiment `h`.
    fn unit_of(&self, h: RegimentHandle) -> Option<UnitId> {
        self.world.regiments.get(h).map(|r| r.unit)
    }

    /// The type Tab has put in focus, if the selection is mixed and it has.
    pub(crate) fn focused_type(&self) -> Option<UnitId> {
        (self.hands.focus).of(self.selected.regiments(), |h| self.unit_of(h))
    }

    /// The regiments the grid, the panel and the hero's abilities are about.
    /// Orders still go to the whole selection.
    pub(crate) fn focused(&self) -> Vec<RegimentHandle> {
        (self.hands.focus).regiments(self.selected.regiments(), |h| self.unit_of(h))
    }

    /// Tab, and Shift+Tab (`back`): the next type in a mixed selection. With
    /// nothing selected it commands the next side, where the sandbox's tools
    /// work.
    pub(crate) fn tab_key(&mut self, back: bool) {
        if self.selected.is_nothing() {
            if self.sandbox_tools() {
                self.switch_side();
            }
            return;
        }
        let regiments = &self.world.regiments;
        let stepped = self.hands.focus.step(
            self.selected.regiments(),
            |h| regiments.get(h).map(|r| r.unit),
            back,
        );
        if stepped {
            // What was armed belonged to the type that was in focus.
            self.hud.armed = None;
            self.set_build_menu(false);
            self.sandbox.dirty = true;
        }
    }

    /// Whether `h` is a Conquest worker.
    pub(crate) fn is_worker(&self, h: RegimentHandle) -> bool {
        self.conquest_match()
            && conquest_card::is_worker(&self.world.regiments, self.data.conquest_units, h)
    }

    /// Your regiments that fight: all but the workers.
    fn fighters(&self) -> impl Iterator<Item = RegimentHandle> + '_ {
        let side = self.sandbox.side;
        (self.world.regiments.iter())
            .filter(move |r| r.owner == side)
            .map(|r| r.handle)
            .filter(|&h| !self.is_worker(h))
    }

    /// Ctrl+A or the bar's All button.
    pub(crate) fn select_whole_army(&mut self) {
        let army: Vec<RegimentHandle> = self.fighters().collect();
        if army.is_empty() {
            self.refuse("You have no army to select.".into());
            return;
        }
        self.selected = Picked::from(army);
        self.picked_up();
    }

    /// The sound and the voice of a new selection.
    fn picked_up(&mut self) {
        self.ui_sound(sounds::UiSound::Select);
        self.voice_line(VoiceLine::Select);
    }

    /// The part of the window the field shows in, in physical pixels.
    fn field_rect(&self) -> (Vec2, Vec2) {
        let (screen, scale) = self.ui_screen();
        let field = HudLayout::new(screen).field;
        let corner = |x: i32, y: i32| Vec2::new(x as f32, y as f32) * scale;
        // Down to the screen's foot: the world shows between the islands.
        (corner(field.x, field.y), corner(field.right(), screen.1))
    }

    /// Whether a point of the world shows on the field.
    fn on_screen(&self, p: Vec3) -> bool {
        let (screen, _) = self.ui_screen();
        crate::hud::project_ahead(self.active_camera().view_proj(), p, screen).is_some_and(
            |[x, y]| {
                let (x, y) = (x as i32, y as i32);
                y >= HudLayout::new(screen).field.y
                    && !self.hud.wants(screen, (x, y))
                    && x >= 0
                    && x < screen.0
                    && y < screen.1
            },
        )
    }

    /// Whether an island of the HUD hides the middle of regiment `h`.
    fn under_island(&self, h: RegimentHandle) -> bool {
        let (screen, _) = self.ui_screen();
        let middle = (self.world.regiments.position(h)).and_then(|p| {
            let p = crate::from_fx_vec(p);
            let at = Vec3::new(p.x, self.heightmap.height_at(p.x, p.y), p.y);
            crate::hud::project_ahead(self.active_camera().view_proj(), at, screen)
        });
        middle.is_some_and(|[x, y]| {
            let islands = self.hud.islands();
            islands.iter().any(|r| r.contains(x as i32, y as i32))
        })
    }

    /// A click on your regiment `h`: it alone (Shift adds or removes it);
    /// with Ctrl, or as the second click on its type, every one of that type
    /// on screen.
    pub(crate) fn click_troop(&mut self, h: RegimentHandle) {
        let Some(unit) = self.unit_of(h) else {
            return;
        };
        let second = (self.hands.clicks).second(Kind::Troop(unit), Instant::now(), DOUBLE_TAP);
        if !second && !self.input.command {
            self.selected.toggle(h);
            return;
        }
        self.regiments_in_box(self.field_rect());
        let shown = (self.boxed.iter())
            .filter(|&&h| !self.under_island(h))
            .filter_map(|&h| Some((h, self.unit_of(h)?)));
        let mut all = selection::of_type(shown, unit);
        // The one clicked may stand at the very edge.
        all.push(h);
        if !self.input.shift {
            self.selected.clear();
        }
        for h in all {
            self.selected.add(h);
        }
    }

    /// The building type of `h`.
    pub(crate) fn building_of(&self, h: StructureHandle) -> Option<gc_sim::BuildingId> {
        self.world.structures()?.get(h).map(|s| s.building)
    }

    /// A click on your building `h`, `before` being the buildings selected
    /// when the button went down: it alone (Shift adds or removes one of the
    /// same type); with Ctrl, or as the second click on its type, every one
    /// of that type on screen.
    pub(crate) fn click_building(&mut self, h: StructureHandle, before: Vec<StructureHandle>) {
        let Some(kind) = self.building_of(h) else {
            return;
        };
        let second = (self.hands.clicks).second(Kind::Building(kind), Instant::now(), DOUBLE_TAP);
        let same = (before.first()).is_some_and(|&b| self.building_of(b) == Some(kind));
        if self.input.shift && same {
            self.selected.select_structures(before);
        } else {
            self.selected.clear();
        }
        if !second && !self.input.command {
            if self.input.shift {
                self.selected.toggle_structure(h);
            } else {
                self.selected.select_structure(h);
            }
            return;
        }
        let side = self.sandbox.side;
        let Some(structures) = self.world.structures() else {
            return;
        };
        let shown: Vec<StructureHandle> = (structures.iter())
            .filter(|s| s.owner == side && s.building == kind)
            .filter(|s| {
                let c = buildings::centre_of(s.tile, s.width, s.depth);
                self.on_screen(Vec3::new(
                    c.x,
                    self.heightmap.height_at(c.x, c.y) + 1.0,
                    c.y,
                ))
            })
            .map(|s| s.handle)
            .collect();
        // The one clicked leads.
        let mut all = vec![h];
        for b in (self.selected.structures().iter().copied()).chain(shown) {
            if !all.contains(&b) {
                all.push(b);
            }
        }
        self.selected.select_structures(all);
    }

    /// Which of the selected buildings a training order for `unit` goes to:
    /// the one with the shortest queue of those that may train it now, else
    /// the leading one (whose refusal is then the one told).
    pub(crate) fn train_target(&self, unit: UnitId) -> Option<StructureHandle> {
        let side = self.sandbox.side;
        let may: Vec<StructureHandle> = (self.selected.structures().iter().copied())
            .filter(|&h| self.world.can_train(side, h, unit).is_ok())
            .collect();
        let now = Instant::now();
        selection::shortest_queue(may.iter().map(|&h| self.queue_length(h, now)))
            .map(|i| may[i])
            .or_else(|| self.selected.structure())
    }

    /// How long `h`'s queue is, counting orders still on their way.
    pub(crate) fn queue_length(&self, h: StructureHandle, now: Instant) -> usize {
        let seen = (self.world.production()).map_or(0, |p| p.queue_of(h).len());
        self.hands.promised.queued(h, seen, now)
    }

    /// What the control-group bar shows: the filled groups, 1 to 9 and then 0.
    pub(crate) fn group_tabs(&self) -> Vec<GroupTab> {
        let side = self.sandbox.side;
        let lit = self.last_group_key.map(|(n, _)| n);
        (1..=10)
            .filter_map(|i| {
                let n = i % 10;
                let mut members = Vec::new();
                let mut units = Vec::new();
                let mut fighting = false;
                for &h in &self.control_groups[n] {
                    let Some(r) = self.world.regiments.get(h).filter(|r| r.owner == side) else {
                        continue;
                    };
                    let (hp, full) = self.world.health_of(h).unwrap_or_default();
                    members.push((hp, full, r.morale_points));
                    units.push(r.unit);
                    fighting |= r.engaged;
                }
                let commonest = selection::commonest(&units);
                let mut picture = commonest.and_then(|u| self.units.picture(u));
                let buildings = members.is_empty();
                if buildings && let Some(structures) = self.world.structures() {
                    let ours = (self.hands.building_groups[n].iter())
                        .filter_map(|&h| structures.get(h))
                        .filter(|s| s.owner == side);
                    for s in ours {
                        members.push((s.hp, s.max_hp, 0));
                        // They show the type of the first.
                        picture = picture
                            .or_else(|| gc_ui::portraits::cell(self.buildings.name(s.building)));
                    }
                }
                let tile = person_hud::tile_of(army_label(n), &members)?;
                let icon = commonest.map_or(Icon::Hammer, |u| {
                    crate::hud::troop_icon(&self.units.stats[usize::from(u)])
                });
                Some(GroupTab {
                    key: n,
                    icon,
                    picture,
                    count: tile.regiments,
                    buildings,
                    health: tile.hp,
                    fighting,
                    army: !buildings && self.armies[n].is_some(),
                    lit: lit == Some(n),
                })
            })
            .collect()
    }

    /// Whether the bar offers the whole army: you have one and give orders.
    pub(crate) fn army_offered(&self) -> bool {
        self.match_started && self.watching.is_none() && self.fighters().next().is_some()
    }

    /// Where a regiment or building of yours in group `n` stands, on average.
    pub(crate) fn group_centre(&self, n: usize) -> Option<Vec2> {
        let regiments = (self.control_groups[n].iter()).filter_map(|&h| {
            let r = self.world.regiments.get(h)?;
            Some(drawn_position(&self.prev_positions, self.alpha, &r))
        });
        let buildings = (self.hands.building_groups[n].iter()).filter_map(|&h| {
            let s = self.world.structures()?.get(h)?;
            Some(buildings::centre_of(s.tile, s.width, s.depth))
        });
        let at: Vec<Vec2> = regiments.chain(buildings).collect();
        (!at.is_empty()).then(|| at.iter().copied().sum::<Vec2>() / at.len() as f32)
    }
}
