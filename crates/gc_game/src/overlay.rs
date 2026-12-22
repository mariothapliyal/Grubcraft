//! Text about the game: the dev overlay, the message line, the sandbox's
//! panel, the help notes and the window title's figures.

use std::time::{Duration, Instant};

use gc_ai::Difficulty;
use gc_match::battle::party_name;
use gc_platform::tagged_alloc::Tag;
use gc_platform::{logln, tagged_alloc};
use gc_sim::Formation;
use gc_ui::Rect;
use gc_ui::draw::{DrawList, LINE_H, text_width, wrap};
use gc_ui::ui::theme;

use crate::convert::mb;
use crate::{
    NORMAL_SPEED, Running, SPEEDS, SandboxPage, army_label, credits, lens, resolution, sandbox,
    sounds,
};

impl Running {
    /// Rebuild the overlay: the sandbox's tuner, and the dev overlay's text
    /// from the current stats window when it is on.
    pub(crate) fn refresh_overlay(&mut self) {
        if !self.overlay {
            self.show_overlay(None);
            return;
        }
        let secs = self.stats.window_start.elapsed().as_secs_f32().max(1e-3);
        let frames = self.stats.window_frames.max(1);
        let fps = self.stats.window_frames as f32 / secs;
        let frame_avg = secs * 1000.0 / frames as f32;
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let ticks = f64::from(self.stats.ticks.max(1));
        let tick_avg = ms(self.stats.tick_time) / ticks;
        let ai_avg = ms(self.stats.ai_time) / ticks;
        let waited_avg = ms(self.stats.tick_waited) / ticks;
        let apart = if self.thread.running() {
            " (own thread)"
        } else {
            ""
        };
        let rs = self.renderer.stats();
        let process = gc_platform::memory::process_memory()
            .current
            .map_or("?".to_string(), |b| format!("{:.1} MB", mb(b as usize)));
        let heap_tags: Vec<String> = Tag::ALL
            .iter()
            .filter(|&&t| tagged_alloc::live_bytes(t) > 0)
            .map(|&t| format!("{} {:.2}", t.name(), mb(tagged_alloc::live_bytes(t))))
            .collect();
        let dropped = if rs.dropped > 0 {
            format!("   {} NOT DRAWN: over capacity", rs.dropped)
        } else {
            String::new()
        };
        let info = self.renderer.adapter_info();
        let governed = self
            .governor
            .held(self.preset())
            .map_or(String::new(), |h| {
                let stays = self.governor.stays_off(self.preset());
                format!(
                    "\ngovern  {}",
                    resolution::held_line(self.preset(), h, stays)
                )
            });
        let gpu_times = self.renderer.gpu_times().map_or(String::new(), |t| {
            let parts: Vec<String> = (t.parts.iter())
                .map(|(name, ms)| format!("{name} {ms:.2}"))
                .collect();
            format!(
                "\ngpu ms  {:.2} a frame, world at {:.0}%: {}",
                t.total,
                self.renderer.world_scale() * 100.0,
                parts.join("  ")
            )
        });
        let text = format!(
            "GRUBCRAFT DEV OVERLAY                          ` or F11 hides\n\
             frame   {fps:5.0} fps   {frame_avg:6.2} ms avg   {:6.2} ms worst\n\
             sim     tick {:<7} {tick_avg:6.3} ms avg   {:6.3} ms worst   {waited_avg:6.3} ms of it in the frame{apart}\n\
             routes  {} portals   {} waiting\n\
             ai      {} computer players   {ai_avg:6.3} ms a tick\n\
             render  {} draw calls   {}/{} chunks   {} boxes   {} soldiers   {}k triangles{dropped}\n\
             field   {} fallen   {} arrows stuck\n\
             memory  process {process}   heap {:.1} MB   gpu {:.1} MB\n\
             heap    {}\n\
             data    {}\n\
             audio   {}\n\
             gpu     {} via {:?}{gpu_times}{governed}",
            ms(self.stats.frame_max),
            self.world.tick_count(),
            ms(self.stats.tick_max),
            self.world.nav().portal_count(),
            self.world.nav().queued(),
            self.minds.iter().count() + self.thread.seated(),
            rs.draw_calls,
            rs.chunks_drawn,
            rs.chunks_total,
            rs.boxes_drawn,
            rs.soldiers_drawn,
            rs.triangles / 1000,
            self.puppets.corpse_count(),
            self.arrows.len(),
            mb(tagged_alloc::total_live_bytes()),
            mb(self.renderer.gpu_bytes() as usize),
            heap_tags.join("  "),
            self.data_label,
            self.sounds
                .as_ref()
                .map_or("off".to_string(), sounds::Sounds::overlay_line),
            info.name,
            info.backend,
        );
        self.show_overlay(Some(&text));
    }

    /// Put the tuner or the credits, then `dev` (the dev overlay's text), on
    /// screen.
    fn show_overlay(&mut self, dev: Option<&str>) {
        // The menu covers the field, so the tuner waits behind it.
        let mut text = if self.menu_open {
            String::new()
        } else if self.sandbox.page == SandboxPage::Credits {
            credits::lines().join("\n")
        } else if self.showroom.is_some() || self.post_game.is_some() {
            String::new()
        } else {
            self.tuner_text()
        };
        if self.lens && !self.menu_open {
            let lenses = lens::lenses(&self.minds);
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(&lens::panel(&lenses, |p| party_name(&self.parties, p)));
        }
        if self.atmosphere.panel_open() && !self.menu_open {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(&self.atmosphere.panel_text());
        }
        if let Some(dev) = dev {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(dev);
        }
        let scale = self.window.scale_factor() as f32;
        // Below Conquest's top bar, and the faction power buttons under it.
        let top = if self.match_started && self.showroom.is_none() {
            let powers = if !self.menu_open && self.offered_powers().next().is_some() {
                gc_ui::powers::ROW_BOTTOM
            } else {
                0
            };
            (gc_ui::hud::TOP_BAR_HEIGHT + powers) as f32 * self.ui_scale()
        } else {
            0.0
        };
        self.renderer
            .set_overlay((!text.is_empty()).then_some(text.as_str()), scale, top);
        self.sandbox.dirty = false;
    }

    /// Show a line in the news band for a few seconds.
    pub(crate) fn say(&mut self, message: String) {
        logln!("grubcraft: {message}");
        self.sandbox.message = Some((message, Instant::now()));
        self.sandbox.dirty = true;
    }

    /// What needs saying now: the network, who won, the replay's end and the
    /// last message. The keys and the standing information are in the
    /// Marshal's Scroll (`help_notes`).
    fn news_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(o) = &self.online {
            let lan = self.menu.network();
            lines.extend(o.lines(lan.status(), lan.waiting()));
        }
        if let Some(news) = self.battle_news() {
            lines.extend(news.lines().map(str::to_string));
        }
        if let Some(w) = &self.watching {
            let tick = self.world.tick_count();
            lines.push(if w.over(tick) {
                format!(
                    "Replay of {}, over at {}. J: report, Esc: menu",
                    w.title,
                    gc_ai::lens::clock(tick)
                )
            } else {
                format!(
                    "Replay of {}, {} of {}",
                    w.title,
                    gc_ai::lens::clock(tick),
                    gc_ai::lens::clock(w.replay.ticks)
                )
            });
            if let Some(at) = w.diverged_at {
                lines.push(format!(
                    "Plays differently from {} on: made with other rules",
                    gc_ai::lens::clock(at)
                ));
            }
        }
        if let Some((message, _)) = &self.sandbox.message {
            lines.extend(message.lines().map(str::to_string));
        }
        lines
    }

    /// The news in a band in the middle of `room` (where it starts and ends
    /// across the screen), `top` pixels down.
    pub(crate) fn draw_news(&mut self, room: (i32, i32), top: i32) {
        let lines = self.news_lines();
        news_band(&mut self.hud.draw, room, top, &lines);
    }

    /// The sandbox's stats tuner, while it is open.
    fn tuner_text(&self) -> String {
        if !self.tuning_shown() {
            return String::new();
        }
        let sb = &self.sandbox;
        let unit = sb.unit as usize;
        let on_field = self
            .world
            .regiments
            .iter()
            .filter(|r| r.unit == sb.unit)
            .count();
        let mut lines = vec![format!(
            "TUNE {} ({on_field} on the field)   Up/Down: pick   Left/Right: change   T: close",
            self.units.names[unit]
        )];
        let stats = &self.units.stats[unit];
        for (k, t) in sandbox::TUNABLES.iter().enumerate() {
            let mark = if k == sb.row { '>' } else { ' ' };
            lines.push(format!("{mark} {:<15} {}", t.label, (t.show)(stats)));
        }
        lines.join("\n")
    }

    /// The live lines at the foot of the Marshal's Scroll: what the
    /// computer players are doing, what is being placed, the formation.
    /// The keys themselves are `gc_ui::hud::HELP_GROUPS`.
    pub(crate) fn help_notes(&self) -> Vec<String> {
        let sb = &self.sandbox;
        let name = &self.units.names[sb.unit as usize];
        let mut lines = Vec::new();
        let commanding = format!(
            "commanding {} (player {})",
            party_name(&self.parties, sb.side),
            sb.side + 1
        );
        if let Some(w) = &self.watching {
            lines.push(format!("Replay of {}, following {}", w.title, commanding));
            lines.push(if self.reveal_all {
                "Woods: showing everything (Shift+V: only what this side saw)".to_string()
            } else {
                "Woods: Shift+V shows everything".to_string()
            });
            return lines;
        }
        // In a match the computer's plans stay its own.
        if !self.sandbox_tools() {
            let network = if self.online.is_some() {
                " over the network"
            } else {
                ""
            };
            lines.push(format!("{}{network}, {commanding}", self.mode_name()));
            lines.push(self.formation_line());
            lines.push(self.army_shape_line());
            return lines;
        }
        lines.push(format!("SANDBOX, {commanding}"));
        for m in self.minds.iter() {
            lines.push(format!(
                "{}: {}",
                party_name(&self.parties, m.party()),
                m.summary()
            ));
        }
        lines.push(match self.minds.get(sb.side) {
            None => "I: hand this side to the computer".to_string(),
            Some(m) => {
                let next = Difficulty::ALL
                    .get(m.difficulty().index() + 1)
                    .map_or("take it back", |d| d.name());
                let thinking = m
                    .journal()
                    .latest()
                    .map_or(String::new(), |e| format!(": {}", e.text));
                format!("I: {next}. The computer plays this side{thinking}")
            }
        });
        lines.push(if sb.building_tool {
            format!(
                "Placing {}: [ ] choose, R turns, click to place, K stops",
                self.buildings.describe(sb.building)
            )
        } else if sb.placing {
            format!("Placing {name}: [ ] type, click to place, B stops")
        } else {
            format!("B: place regiments ([ ] type: {name})")
        });
        if let (Some(standing), false) = (self.world.structures(), sb.building_tool) {
            lines.push(format!(
                "K: place buildings ({} standing). Right-click an enemy one with regiments selected to attack it",
                standing.len()
            ));
        }
        lines.push(self.formation_line());
        lines.push(self.army_shape_line());
        lines.push(if self.reveal_all {
            "Woods: Shift+V hides what this side can't see (now showing everything)".to_string()
        } else {
            "Woods: Shift+V shows regiments hidden from this side".to_string()
        });
        lines
    }

    /// The selection's formation: `None` with nothing selected, `Some(None)`
    /// when they stand in different ones.
    pub(crate) fn selection_formation(&self) -> Option<Option<Formation>> {
        let mut formations = self
            .selected
            .regiments()
            .iter()
            .filter_map(|&h| self.world.regiments.get(h))
            .map(|r| r.formation);
        let first = formations.next()?;
        Some(formations.all(|f| f == first).then_some(first))
    }

    fn formation_line(&self) -> String {
        match self.selection_formation() {
            None => "R: formation (Line, Tight, Loose, Shield wall) for the selection".into(),
            Some(Some(f)) => format!("Selection stands in {}. R: next formation", f.name()),
            Some(None) => "Selection stands in mixed formations. R: next formation".into(),
        }
    }

    fn army_shape_line(&self) -> String {
        if let Some(n) = self.army_selected() {
            return format!(
                "Army {}: group orders keep its shape. Ctrl+{n} unlocks it, Alt+{n} sends others to join it",
                army_label(n)
            );
        }
        format!(
            "Army shape for group orders: {}. O: next, Shift+O: save the selection's",
            self.army_shapes.choice.label()
        )
    }

    /// " · paused" or " · speed 0.25x"; empty at normal speed.
    fn speed_label(&self) -> String {
        if self.paused {
            " · paused".into()
        } else if self.speed != NORMAL_SPEED {
            format!(" · speed {}x", SPEEDS[self.speed])
        } else {
            String::new()
        }
    }

    pub(crate) fn stats_line(&self) -> String {
        let secs = self.stats.window_start.elapsed().as_secs_f32().max(1e-3);
        let fps = self.stats.window_frames as f32 / secs;
        let tick_ms = if self.stats.ticks > 0 {
            self.stats.tick_time.as_secs_f32() * 1000.0 / self.stats.ticks as f32
        } else {
            0.0
        };
        let mem = gc_platform::memory::process_memory();
        let rs = self.renderer.stats();
        format!(
            "Grubcraft{} · {fps:.0} fps · sim {tick_ms:.3} ms/tick · {} regiments · {} fallen · {} arrows stuck · {}/{} chunks · {} MB process · {} MB heap · {} MB gpu",
            self.speed_label(),
            self.world.regiments.len(),
            self.puppets.corpse_count(),
            self.arrows.len(),
            rs.chunks_drawn,
            rs.chunks_total,
            mem.current
                .map_or("?".into(), |b| format!("{:.1}", mb(b as usize))),
            format_args!("{:.1}", mb(tagged_alloc::total_live_bytes())),
            format_args!("{:.1}", mb(self.renderer.gpu_bytes() as usize)),
        )
    }
}

/// Where across a screen `width` wide the news has room: from the panel at
/// its left edge, if one is up, to the nearest of those at its right.
pub(crate) fn news_room(
    width: i32,
    left: Option<Rect>,
    right: impl IntoIterator<Item = Rect>,
) -> (i32, i32) {
    let from = left.map_or(0, |r| r.right());
    let to = right.into_iter().map(|r| r.x).fold(width, i32::min);
    // Too little between them to read in: over the panels, then.
    if to - from < 200 {
        (0, width)
    } else {
        (from, to)
    }
}

/// `lines` wrapped and centred in a dark band between `left` and `right`,
/// `top` pixels down the screen; nothing without any.
fn news_band(draw: &mut DrawList, (left, right): (i32, i32), top: i32, lines: &[String]) {
    const PAD: i32 = 10;
    let width = right - left;
    let room = (width * 3 / 5).max(320).min(width - 2 * PAD);
    let rows: Vec<String> = (lines.iter())
        .flat_map(|l| wrap(l, 1, room - 2 * PAD))
        .collect();
    let Some(widest) = rows.iter().map(|r| text_width(r, 1)).max() else {
        return;
    };
    let w = widest + 2 * PAD;
    let step = LINE_H + 2;
    let band = Rect::new(left + (width - w) / 2, top, w, rows.len() as i32 * step + 8);
    draw.rect(band, theme::SCRIM);
    for (k, row) in rows.iter().enumerate() {
        let line = Rect::new(band.x, band.y + 4 + k as i32 * step, w, step);
        draw.text_centered(line, 1, theme::TEXT, row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_news_band_holds_its_lines_on_any_screen() {
        let long = "AMBUSH! Red's Yari Ashigaru burst out of hiding on your Skitterlings, \
                    who had no idea they were being watched from the woods beside the ford"
            .to_string();
        for width in [853, 1280, 1920, 3840] {
            let mut draw = DrawList::default();
            news_band(&mut draw, (0, width), 40, &[]);
            assert!(draw.quads.is_empty(), "no news, no band");
            news_band(&mut draw, (0, width), 40, &[long.clone(), "Paused".into()]);
            let band = draw.quads[0];
            let right = |q: &gc_ui::draw::Quad| i32::from(q.pos[0]) + i32::from(q.size[0]);
            let foot = |q: &gc_ui::draw::Quad| i32::from(q.pos[1]) + i32::from(q.size[1]);
            assert!(right(&band) <= width);
            for q in &draw.quads[1..] {
                assert!(q.pos[0] >= band.pos[0] && right(q) <= right(&band));
                assert!(q.pos[1] >= band.pos[1] && foot(q) <= foot(&band));
            }
        }
    }

    #[test]
    fn the_news_keeps_beside_the_panels_at_its_height() {
        let long = "word ".repeat(80);
        for width in [853, 1280, 1920] {
            let vote = gc_ui::match_kit::vote_rects(Rect::new(0, 36, width, 500)).0;
            let siege = Rect::new(width - 308, 44, 300, 90);
            let card = Rect::new(12, 92, 360, 120);
            for (left, right) in [
                (None, vec![]),
                (None, vec![vote]),
                (None, vec![siege, vote]),
                (Some(card), vec![siege]),
            ] {
                let room = news_room(width, left, right.iter().copied());
                let mut draw = DrawList::default();
                news_band(&mut draw, room, 40, std::slice::from_ref(&long));
                let band = draw.quads[0];
                let (from, to) = (
                    i32::from(band.pos[0]),
                    i32::from(band.pos[0]) + i32::from(band.size[0]),
                );
                if (left, right.len()) == (Some(card), 1) && width == 853 {
                    assert_eq!(room, (0, width), "no room between them");
                    continue;
                }
                assert!(left.is_none_or(|r| r.right() < from), "{width}");
                assert!(right.iter().all(|r| to < r.x), "{width}: {to} {right:?}");
            }
        }
    }
}
