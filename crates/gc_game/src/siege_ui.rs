//! The Siege on screen (docs/48-siege.md, "Presentation"): a panel with the
//! clock, which side the viewer is on and each holding with its holder and
//! how far it is taken, a ring on the ground at each holding, and the news
//! of holdings changing hands. All of it is read from the world; none of it
//! changes play.

use gc_render::BoxInstance;
use gc_sim::events::Event;
use gc_sim::siege::{Holding, KEEP_HOLD_SECS, TAKE_SECS, TAKE_TILES};
use gc_sim::{PlayerId, TICKS_PER_SECOND};
use gc_ui::draw::{text_height, text_width};
use gc_ui::ui::theme;
use glam::Vec2;

use crate::camp_marks::push_dashed_ring;
use crate::{Running, color_of, from_fx_vec};

/// A holding nobody holds.
pub const NEUTRAL: [u8; 3] = [150, 150, 150];

/// The dashes of a holding's outer ring, and of the inner one that fills as
/// it is taken.
const RING_DASHES: usize = 16;
const FILL_DASHES: usize = 24;

/// The clock as "m:ss" left, `ticks` ticks from its end (rounded up).
pub fn clock_text(ticks: u32) -> String {
    let secs = ticks.div_ceil(TICKS_PER_SECOND);
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// The names of the holdings, in their own order: "The keep" for the last
/// objective, else "Act N", with a letter A, B, C when an act has several.
pub fn holding_names(holdings: &[Holding]) -> Vec<String> {
    holdings
        .iter()
        .enumerate()
        .map(|(me, h)| {
            if h.last {
                return "The keep".to_string();
            }
            let same: Vec<usize> = (holdings.iter().enumerate())
                .filter(|(_, o)| o.act == h.act && !o.last)
                .map(|(i, _)| i)
                .collect();
            match same.iter().position(|&i| i == me) {
                Some(k) if same.len() > 1 => {
                    format!("Act {}{}", h.act, char::from(b'A' + (k as u8).min(25)))
                }
                _ => format!("Act {}", h.act),
            }
        })
        .collect()
}

/// The holdings' places in the panel: by act, the last objective at the
/// end, ties in the map's order.
pub fn panel_order(holdings: &[Holding]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..holdings.len()).collect();
    order.sort_by_key(|&i| (holdings[i].last, holdings[i].act, i));
    order
}

/// "taking 12/20 s".
pub fn taking_text(secs: u8) -> String {
    format!("taking {}/{TAKE_SECS} s", secs.min(TAKE_SECS))
}

/// "Holding the keep 45/120 s" for `ticks` ticks held.
pub fn keep_text(ticks: u32) -> String {
    let secs = (ticks / TICKS_PER_SECOND).min(KEEP_HOLD_SECS);
    format!("Holding the keep {secs}/{KEEP_HOLD_SECS} s")
}

/// How many of the fill ring's dashes are lit after `secs` of taking.
pub fn fill_dashes(secs: u8) -> usize {
    (usize::from(secs.min(TAKE_SECS)) * FILL_DASHES).div_ceil(usize::from(TAKE_SECS))
}

/// The news line for a holding taken: `by_me` when the viewer took it,
/// `lost` when it was theirs, else by which side (`attackers`) took it and
/// whether from someone (`held`).
pub fn news_line(name: &str, by_me: bool, lost: bool, attackers: bool, held: bool) -> String {
    match (by_me, lost, attackers) {
        (true, _, _) => format!("You took {name}"),
        (false, true, _) => format!("You lost {name}"),
        (false, false, true) => format!("The attackers took {name}"),
        (false, false, false) if held => format!("The defenders retook {name}"),
        (false, false, false) => format!("The defenders took {name}"),
    }
}

impl Running {
    /// Whether player `p` is on the attacking side of the Siege.
    fn attacks(&self, p: PlayerId) -> bool {
        (self.world.siege_view()).is_some_and(|v| v.attackers & (1 << p) != 0)
    }

    /// The Siege panel: the clock, the viewer's side and each holding, at
    /// the top right under the top bar. Nothing outside a Siege.
    pub(crate) fn draw_siege_panel(&mut self, screen: (i32, i32)) {
        let Some(view) = self.world.siege_view() else {
            return;
        };
        let side = self.sandbox.side;
        let holdings = self.world.holdings();
        let names = holding_names(holdings);
        let who = |p: Option<PlayerId>| match p {
            Some(p) => gc_match::battle::party_name(&self.parties, p),
            None => "nobody".to_string(),
        };

        let clock = view.clock_end.map(|end| {
            let left = end.saturating_sub(self.world.battle_ticks());
            format!("Clock {}", clock_text(left))
        });
        let role = if self.attacks(side) {
            "You attack"
        } else {
            "You defend"
        };
        let head = match &clock {
            Some(c) => format!("{c}   {role}"),
            None => role.to_string(),
        };
        // Each row: the name, a swatch of the holder's colour, the holder
        // and how far a taking has got.
        struct Row {
            name: String,
            swatch: [u8; 3],
            holder: String,
            taking: String,
            last: bool,
        }
        let rows: Vec<Row> = panel_order(holdings)
            .into_iter()
            .map(|i| {
                let h = &holdings[i];
                Row {
                    name: format!("{}:", names[i]),
                    swatch: h.holder.map_or(NEUTRAL, |p| color_of(&self.parties, p)),
                    holder: who(h.holder),
                    taking: h.taking.map_or(String::new(), |(_, s)| taking_text(s)),
                    last: h.last,
                }
            })
            .collect();
        let keep = (holdings
            .iter()
            .any(|h| h.last && h.holder.is_some_and(|p| self.attacks(p)))
            && view.keep_held > 0)
            .then(|| keep_text(view.keep_held));

        let scale = 1;
        let (h, pad) = (text_height(scale), 8);
        let line = h + 6;
        let swatch = h;
        let name_w = rows
            .iter()
            .map(|r| text_width(&r.name, scale))
            .max()
            .unwrap_or(0);
        let mut w = text_width(&head, scale);
        for r in &rows {
            let tail = if r.taking.is_empty() {
                0
            } else {
                8 + text_width(&r.taking, scale)
            };
            let row_w = name_w + 8 + swatch + 4 + text_width(&r.holder, scale) + tail;
            w = w.max(row_w);
        }
        if let Some(k) = &keep {
            w = w.max(text_width(k, scale));
        }
        let lines = 1 + rows.len() as i32 + i32::from(keep.is_some());
        let panel = gc_ui::Rect::new(
            screen.0 - w - 3 * pad,
            gc_ui::hud::TOP_BAR_HEIGHT + pad,
            w + 2 * pad,
            lines * line + pad,
        );
        let draw = &mut self.hud.draw;
        draw.shadow(panel, 3);
        draw.boxed(panel, theme::LINEN, 2);
        let x = panel.x + pad;
        let mut y = panel.y + pad / 2 + 2;
        draw.text_bold(x, y, scale, theme::INK, &head);
        for r in &rows {
            y += line;
            let color = if r.last { theme::MADDER } else { theme::INK };
            draw.text(x, y, scale, color, &r.name);
            let sx = x + name_w + 8;
            let sw = gc_ui::Rect::new(sx, y, swatch, swatch);
            draw.rect(sw, [r.swatch[0], r.swatch[1], r.swatch[2], 255]);
            draw.border(sw, 1, theme::INK);
            let hx = sx + swatch + 4;
            draw.text(hx, y, scale, theme::INK, &r.holder);
            if !r.taking.is_empty() {
                let tx = hx + text_width(&r.holder, scale) + 8;
                draw.text(tx, y, scale, theme::WELD, &r.taking);
            }
        }
        if let Some(k) = &keep {
            y += line;
            draw.text_bold(x, y, scale, theme::MADDER, k);
        }
    }

    /// A ring on the ground at each holding in its holder's colour (grey
    /// while nobody holds it), with an inner ring that fills as it is taken.
    pub fn push_siege_marks(&mut self) {
        let out = &mut self.instances;
        for h in self.world.holdings() {
            let at = from_fx_vec(h.at);
            let color = h.holder.map_or(NEUTRAL, |p| color_of(&self.parties, p));
            push_dashed_ring(
                out,
                at,
                TAKE_TILES as f32,
                RING_DASHES,
                [0.6, 0.06, 0.2],
                color,
            );
            let height = if h.last { 2.4 } else { 1.4 };
            out.push(BoxInstance {
                pos: at.to_array(),
                facing: [0.0, 1.0],
                size: [0.35, height, 0.35],
                color: [color[0], color[1], color[2], 0],
                lift: 0.0,
            });
            if let Some((taker, secs)) = h.taking {
                let c = color_of(&self.parties, taker);
                for k in 0..fill_dashes(secs) {
                    let along =
                        Vec2::from_angle(std::f32::consts::TAU * k as f32 / FILL_DASHES as f32);
                    out.push(BoxInstance {
                        pos: (at + along * (TAKE_TILES as f32 - 1.0)).to_array(),
                        facing: along.to_array(),
                        size: [0.3, 0.06, 0.16],
                        color: [c[0], c[1], c[2], 255],
                        lift: 0.01,
                    });
                }
            }
        }
    }

    /// The news of the last tick's holdings taken.
    pub fn siege_news(&self) -> Vec<String> {
        let side = self.sandbox.side;
        let names = holding_names(self.world.holdings());
        let mut lines = Vec::new();
        for &e in self.world.events() {
            if let Event::HoldingTaken { holding, by, from } = e {
                let name = names.get(usize::from(holding)).map_or("a holding", |n| n);
                let line = news_line(
                    name,
                    by == side,
                    from == Some(side),
                    self.attacks(by),
                    from.is_some(),
                );
                lines.push(line);
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_fixed::FxVec2;

    fn holding(act: u8, last: bool) -> Holding {
        Holding {
            at: FxVec2::default(),
            act,
            last,
            adds_time: false,
            holder: None,
            taking: None,
            taken_once: false,
        }
    }

    #[test]
    fn the_clock_reads_minutes_and_seconds_rounded_up() {
        assert_eq!(clock_text(0), "0:00");
        assert_eq!(clock_text(1), "0:01");
        assert_eq!(clock_text(TICKS_PER_SECOND * 125), "2:05");
        assert_eq!(clock_text(TICKS_PER_SECOND * 600), "10:00");
    }

    #[test]
    fn holdings_are_named_by_act_with_a_letter_for_several() {
        let hs = [
            holding(2, false),
            holding(1, false),
            holding(2, false),
            holding(3, true),
        ];
        let names = holding_names(&hs);
        assert_eq!(names, ["Act 2A", "Act 1", "Act 2B", "The keep"]);
        assert_eq!(panel_order(&hs), [1, 0, 2, 3]);
    }

    #[test]
    fn the_progress_lines_count_seconds() {
        assert_eq!(taking_text(12), "taking 12/20 s");
        assert_eq!(taking_text(200), "taking 20/20 s");
        assert_eq!(
            keep_text(TICKS_PER_SECOND * 45),
            "Holding the keep 45/120 s"
        );
        assert_eq!(fill_dashes(0), 0);
        assert_eq!(fill_dashes(TAKE_SECS), FILL_DASHES);
    }

    #[test]
    fn the_news_says_who_took_what() {
        assert_eq!(
            news_line("Act 1", true, false, true, true),
            "You took Act 1"
        );
        assert_eq!(
            news_line("Act 1", false, true, true, true),
            "You lost Act 1"
        );
        assert_eq!(
            news_line("The keep", false, false, true, true),
            "The attackers took The keep"
        );
        assert_eq!(
            news_line("Act 2", false, false, false, true),
            "The defenders retook Act 2"
        );
        assert_eq!(
            news_line("Act 1", false, false, false, false),
            "The defenders took Act 1"
        );
    }
}
