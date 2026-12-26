//! What lies under the mouse, and what is said of it.

use glam::Vec2;

use crate::Running;
use crate::hud::NOWHERE;
use crate::tracks::Eyes;

impl Running {
    /// Whether the mouse may rest on something in the world for a card or
    /// tooltip: a match is on, nothing is over it, and no drag, placing or
    /// menu has hold of it.
    fn can_hover_world(&self) -> bool {
        self.match_started
            && !self.menu_open
            && self.input.cursor.is_some()
            && self.input.left_down.is_none()
            && !self.sandbox.placing
            && !self.hud_wants_mouse()
    }

    /// The creep camp or dropped item under the mouse, for its tooltip: a
    /// name for the thing (a new one restarts the delay), its title and its
    /// lines. Items only where the viewer sees; camps are known from the
    /// start.
    pub(super) fn camp_or_item_under_cursor(&self) -> Option<(u64, String, Vec<String>)> {
        const CAMP: u64 = 1 << 63;
        const ITEM: u64 = 1 << 62;
        const HAMLET: u64 = 1 << 61;
        const HOLDING: u64 = 1 << 55;
        const SITE: u64 = 1 << 60;
        const TITAN: u64 = 1 << 59;
        const LAST_SEEN: u64 = 1 << 57;
        const STANDARD: u64 = 1 << 58;
        const VILLAGER: u64 = 1 << 56;
        const PLEA: u64 = 1 << 52;
        if !self.can_hover_world() {
            return None;
        }
        let p = self.ground_under_cursor()?;
        let items: Vec<_> = self.world.items_on_ground().collect();
        let seen = |at: Vec2| {
            self.reveal_all
                || self
                    .fog
                    .sees_tile((at.x.floor() as i32, at.y.floor() as i32))
        };
        let item = crate::camp_marks::nearest(
            items
                .iter()
                .enumerate()
                .map(|(i, d)| (i, crate::from_fx_vec(d.at)))
                .filter(|&(_, at)| seen(at)),
            p,
            crate::camp_marks::HOVER_TILES,
        );
        if let Some(i) = item {
            let d = items[i];
            let (title, lines) = crate::camp_marks::item_tip(d.item)?;
            let at = crate::from_fx_vec(d.at);
            return Some((
                ITEM | u64::from(d.item) << 32 | (at.x as u64) << 16 | at.y as u64,
                title,
                lines,
            ));
        }
        if let Some((id, title, lines)) = self.last_seen_tip(p) {
            return Some((LAST_SEEN | u64::from(id), title, lines));
        }
        if let Some((k, title, lines)) = self.holding_tip(p) {
            return Some((HOLDING | k as u64, title, lines));
        }
        if let Some((id, name, lines)) = self.villager_tip(p) {
            return Some((VILLAGER | id, name, lines));
        }
        if let Some((title, lines)) = self.plea_tip(p) {
            return Some((PLEA, title, lines));
        }
        if let Some(k) = crate::hamlet_marks::hamlet_at(self.hamlet_memory.marks(), p) {
            let (title, lines) = self.hamlet_tip(k)?;
            return Some((HAMLET | k as u64, title, lines));
        }
        let site = self.site_at(p);
        if let Some(k) = site
            && let Some((title, lines)) = self.site_tip(k)
        {
            return Some((SITE | k as u64, title, lines));
        }
        if let Some((id, title, lines)) = self.titan_tip_at(p) {
            return Some((TITAN | id, title, lines));
        }
        if let Some((id, title, lines)) = self.standard_tip_at(p) {
            return Some((STANDARD | id, title, lines));
        }
        if let Some(tip) = self.node_tip(p, &seen) {
            return Some(tip);
        }
        let camps = self.camp_memory.views();
        let i = crate::camp_marks::camp_at(camps, p)?;
        let c = camps[i];
        let master = c
            .master
            .and_then(|m| self.parties.get(usize::from(m)))
            .map(|party| party.name.as_str());
        let (title, mut lines) = crate::camp_marks::camp_tip(&c, master);
        // A relic barrow's site has no tooltip of its own: its camp's says
        // what it is.
        let barrow = site.and_then(|k| self.world.sites().get(k));
        if barrow.is_some_and(|s| s.setup.kind == gc_sim::sites::SiteKind::Barrow) {
            lines.push(crate::site_marks::barrow_line().to_string());
        }
        Some((CAMP | i as u64, title, lines))
    }

    /// The seep or vein at `p`: what it is, what it gives and how to get it.
    fn node_tip(&self, p: Vec2, seen: &dyn Fn(Vec2) -> bool) -> Option<(u64, String, Vec<String>)> {
        const NODE: u64 = 1 << 54;
        const REACH: f32 = 2.5;
        let n = (self.world.economy()?.nodes())
            .filter(|n| seen(crate::from_fx_vec(n.at)))
            .find(|n| crate::from_fx_vec(n.at).distance(p) < REACH)?;
        let (title, for_what) = match (n.resource, n.temporary) {
            (gc_sim::Resource::Grub, true) => {
                ("Spilled Grub", "Grub pays for everything you build.")
            }
            (gc_sim::Resource::Grub, _) => ("Grub seep", "Grub pays for everything you build."),
            (gc_sim::Resource::Marrow, _) => (
                "Marrow vein",
                "Marrow pays for tiers, elite troops, heroes and research.",
            ),
        };
        let left = match n.left {
            0 => "Nearly dry: only dregs are left".to_string(),
            left => format!("{left} of {} left, {} at work", n.full, n.workers),
        };
        let mut lines = vec![for_what.to_string(), left];
        if self.idle_workers(self.sandbox.side).next().is_some() {
            lines.push("Select workers and right-click it to gather".to_string());
        }
        Some((NODE | u64::from(n.index), title.to_string(), lines))
    }

    /// The tracks on the ground under the mouse, for their tooltip: the
    /// last thing asked, after regiments, buildings and everything else.
    pub(super) fn tracks_under_cursor(&self) -> Option<(u64, String, Vec<String>)> {
        const TRACKS: u64 = 1 << 53;
        if !self.can_hover_world()
            || self.hud.armed.is_some()
            || self.pick_building(|_| true).is_some()
        {
            return None;
        }
        let p = self.ground_under_cursor()?;
        let tile = (p.x.floor() as i32, p.y.floor() as i32);
        let eyes = Eyes::new(&self.world, &self.fog, self.sandbox.side, self.reveal_all);
        let (title, lines) =
            (self.tracks).tip(tile, self.world.tick_count(), |tile| eyes.see(tile))?;
        let id = TRACKS | (tile.1 as u64) << 16 | tile.0 as u64;
        Some((id, title, lines))
    }

    /// The regiment in the world the mouse is over, and whether it is an
    /// enemy's: a visible enemy block first, else one of yours. `None` over
    /// the HUD, while dragging a box, or off the window.
    pub(super) fn world_hover(&self) -> Option<(gc_sim::RegimentHandle, bool)> {
        if !self.can_hover_world() {
            return None;
        }
        let side = self.sandbox.side;
        // A block that holds the cursor wins, yours or not; only then the
        // looser pickers.
        let under = self.regiment_containing_cursor();
        let enemy_of = |h: gc_sim::RegimentHandle| {
            // A hamlet's guards are no enemy while it is not Hostile.
            (self.world.regiments.get(h))
                .is_some_and(|r| self.world.stances().fights(side, 0, r.owner, r.band))
        };
        if let Some(h) = under {
            return Some((h, enemy_of(h)));
        }
        (self.enemy_under_cursor().map(|h| (h, enemy_of(h))))
            .or_else(|| self.own_regiment_at_cursor(4.0).map(|h| (h, false)))
    }

    /// The screen in UI pixels, as the menus see it.
    pub fn ui_screen(&self) -> ((i32, i32), f32) {
        let scale = self.ui_scale();
        let size = self.window.inner_size();
        let screen = (
            (size.width as f32 / scale) as i32,
            (size.height as f32 / scale) as i32,
        );
        (screen, scale)
    }

    /// The cursor in UI pixels; off-screen when the mouse has left the window.
    pub fn ui_cursor(&self) -> (i32, i32) {
        let scale = self.ui_scale();
        self.input.cursor.map_or(NOWHERE, |c| {
            ((c.x as f32 / scale) as i32, (c.y as f32 / scale) as i32)
        })
    }

    /// Whether the HUD is drawn this frame (rather than the guide, the
    /// menu or nothing).
    pub fn hud_drawn(&self) -> bool {
        self.guide.is_none()
            && !self.report_up()
            && !self.menu_open
            && self.match_started
            && self.showroom.is_none()
            // First person with the mouse grabbed draws its own screen.
            && !self.look_grabbed
    }

    /// The islands that stand whatever is selected, as shares of the window,
    /// for leaving out what is under them; none when the HUD is not drawn.
    /// (The tray may go before this frame is drawn.)
    pub(crate) fn sure_islands(&self) -> Vec<[f32; 4]> {
        if self.scroll_covers() {
            return vec![[0.0, 0.0, 1.0, 1.0]];
        }
        if !self.hud_drawn() {
            return Vec::new();
        }
        let ((w, h), _) = self.ui_screen();
        let layout = gc_ui::hud::HudLayout::new((w, h));
        [layout.map_island, layout.grid_island]
            .map(|r| {
                let [w, h] = [w.max(1) as f32, h.max(1) as f32];
                [
                    r.x as f32 / w,
                    r.y as f32 / h,
                    r.right() as f32 / w,
                    r.bottom() as f32 / h,
                ]
            })
            .to_vec()
    }

    /// Whether a mouse click now belongs to the HUD, not the battlefield.
    pub fn hud_wants_mouse(&self) -> bool {
        self.match_started
            && !self.menu_open
            && self.hud.wants(self.ui_screen().0, self.ui_cursor())
    }
}
