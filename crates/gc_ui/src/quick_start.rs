//! The Guide's Quick Start page: five short steps, each with a small picture,
//! that take a new player from the first workers to a won match.
//! Docs: docs/08-ui-ux.md#guide.
//!
//! Each picture is three of the interface's icons, one leading to the next.

use crate::draw::{Color, DrawList, LINE_H, Rect, fit, text_width, wrap};
use crate::hud::ICON_METAL;
use crate::icons::{self, Icon};
use crate::ui::theme;

/// One step of the page: a title and the line under it.
struct Step {
    title: &'static str,
    text: &'static str,
    /// The step's picture: what leads to what.
    scene: [(Icon, Color); 3],
}

const STEPS: [Step; 6] = [
    Step {
        title: "Gather",
        scene: [
            (Icon::Pitchfork, ICON_METAL),
            (Icon::Grub, theme::GRUB),
            (Icon::Castle, ICON_METAL),
        ],
        text: "Right-click a gold Grub seep with your workers: Grub buys everything. White Marrow veins pay for tiers, elites and heroes.",
    },
    Step {
        title: "Build",
        scene: [
            (Icon::Trowel, ICON_METAL),
            (Icon::Hammer, ICON_METAL),
            (Icon::Tower, ICON_METAL),
        ],
        text: "Press {BuildMenu}, pick a building, click the ground. Woods get cleared first ({Slot6}, then drag, clears ground).",
    },
    Step {
        title: "Train",
        scene: [
            (Icon::Castle, ICON_METAL),
            (Icon::Grub, theme::GRUB),
            (Icon::Host, ICON_METAL),
        ],
        text: "Select a building, press a button to hire (five queue). Heroes: hire one, select it, F6 to play as it, V swaps view.",
    },
    Step {
        title: "Command",
        scene: [
            (Icon::Host, ICON_METAL),
            (Icon::Move, ICON_METAL),
            (Icon::Attack, theme::BAD_INK),
        ],
        text: "Box regiments, right-click to move or attack, Shift to queue. {Slot5} then click advances, fighting on the way. Archers behind.",
    },
    Step {
        title: "Win",
        scene: [
            (Icon::Fight, ICON_METAL),
            (Icon::Castle, theme::BAD_INK),
            (Icon::Trophy, theme::GOLD),
        ],
        text: "Right-click enemy buildings to attack. Break every main building. Hold Shrines and Bloodseeps. {Report}: the match report.",
    },
    Step {
        title: "Team up",
        scene: [
            (Icon::Friends, ICON_METAL),
            (Icon::Flag, theme::GOLD),
            (Icon::Handshake, ICON_METAL),
        ],
        text: "Alt+click pings; computer allies answer. Network: Enter chats team, Shift+Enter all, {Pause} pauses. Dropped? Play with friends, Rejoin. Stopped early? Saved matches.",
    },
];

/// Pixels between steps, and the picture's size at full height.
const GAP: i32 = 8;
const ART_W: i32 = 160;
const ART_H: i32 = 88;
/// Rows shorter than this skip their picture.
const MIN_ART_ROW: i32 = 60;

/// Draw the page into `area`.
pub(crate) fn draw(draw: &mut DrawList, area: Rect) {
    draw.boxed(area, theme::FIELD_CLOTH, 2);
    let inner = area.inset(10);
    draw.text_bold(inner.x, inner.y, 2, theme::MADDER_INK, "Quick start");
    let keys = "Keys can be changed in Settings, Controls.";
    let x = inner.x + text_width("Quick start", 2) + 20;
    let keys = fit(keys, 1, (inner.right() - x).max(0));
    draw.text(x, inner.y + 11, 1, theme::INK_MUTED, &keys);
    let top = inner.y + 2 * LINE_H + 6;
    let n = STEPS.len() as i32;
    let row_h = ((inner.bottom() - top - (n - 1) * GAP) / n).clamp(40, ART_H + 12);
    for (i, step) in STEPS.iter().enumerate() {
        let row = Rect::new(inner.x, top + i as i32 * (row_h + GAP), inner.w, row_h);
        if row.bottom() > inner.bottom() {
            break;
        }
        draw_step(draw, row, i, step);
    }
}

fn draw_step(d: &mut DrawList, row: Rect, i: usize, step: &Step) {
    d.boxed(row, theme::GROUND, 2);
    let mut x = row.x + 8;
    if row.h >= MIN_ART_ROW {
        let side = row.h - 12;
        let art = Rect::new(x, row.y + 6, side * ART_W / ART_H, side);
        scene(d, art, step.scene);
        x = art.right() + 14;
    }
    // A numbered red badge, then the title.
    let badge = Rect::new(x, row.y + 8, 24, 24);
    d.gloss(badge, 3, theme::PRIMARY);
    d.text_centered(badge, 1, theme::LINEN, &(i + 1).to_string());
    d.text_bold(badge.right() + 8, row.y + 5, 2, theme::INK, step.title);
    let room = row.right() - x - 10;
    let lines = wrap(step.text, 1, room);
    for (k, line) in lines.iter().enumerate() {
        let y = row.y + 12 + 2 * LINE_H + 4 + k as i32 * LINE_H;
        if y + LINE_H > row.bottom() - 2 {
            break;
        }
        d.text(x, y, 1, theme::INK, &fit(line, 1, room));
    }
}

/// Three pictures on a dark plate, an arrow from each to the next.
fn scene(d: &mut DrawList, r: Rect, [a, b, c]: [(Icon, Color); 3]) {
    d.fill(r, 4, 3, theme::CLOTH);
    d.outline(r, 4, 2, theme::LINE);
    let side = (r.h * 48 / 100).min(r.w / 4);
    let y = r.y + (r.h - side) / 2;
    let step = (r.w - side) / 2 - side / 5;
    let middle = r.x + (r.w - side) / 2;
    for (k, (picture, color)) in [a, b, c].into_iter().enumerate() {
        let x = middle + (k as i32 - 1) * step;
        icons::icon(d, Rect::new(x, y, side, side), picture, color);
        if k < 2 {
            let small = side / 3;
            let gap = x + side + (step - side - small) / 2;
            let at = Rect::new(gap, r.y + (r.h - small) / 2, small, small);
            icons::icon(d, at, Icon::Play, theme::INK_MUTED);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_is_short_plain_ascii() {
        for s in &STEPS {
            assert!(
                crate::keys::fill(s.text).len() <= 130,
                "{} is wordy",
                s.title
            );
            assert!(s.text.is_ascii() && s.title.is_ascii());
        }
    }

    #[test]
    fn the_train_step_points_at_the_heros_eye() {
        let t = STEPS.iter().find(|s| s.title == "Train").unwrap();
        assert!(
            t.text.contains("F6"),
            "Quick Start names the first-person key"
        );
    }

    /// No step's text is cut short at the Guide's 720p size: every wrapped
    /// line has room in its row.
    #[test]
    fn every_steps_text_shows_whole_at_720p() {
        // The Guide's panel at 1280x720 (see `guide::layout`): the page
        // spans list and card, 1192 by 552.
        let area = Rect::new(44, 100, 1192, 552);
        let inner = area.inset(10);
        let top = inner.y + 2 * LINE_H + 6;
        let n = STEPS.len() as i32;
        let row_h = ((inner.bottom() - top - (n - 1) * GAP) / n).clamp(40, ART_H + 12);
        let side = row_h - 12;
        let x = 8 + side * ART_W / ART_H + 14;
        let width = inner.w - x - 10;
        let room = (row_h - 12 - 2 * LINE_H - 4 - 2) / LINE_H;
        for s in &STEPS {
            let lines = wrap(s.text, 1, width).len() as i32;
            assert!(lines <= room, "{}: {lines} lines, room for {room}", s.title);
        }
    }

    #[test]
    fn the_page_stays_in_its_area_at_the_guide_size_and_a_small_one() {
        for area in [Rect::new(300, 150, 900, 560), Rect::new(10, 10, 300, 200)] {
            let mut d = DrawList::default();
            draw(&mut d, area);
            assert!(!d.quads.is_empty());
            for q in &d.quads {
                let r = Rect::new(
                    i32::from(q.pos[0]),
                    i32::from(q.pos[1]),
                    i32::from(q.size[0]),
                    i32::from(q.size[1]),
                );
                assert!(area.intersect(r) == Some(r), "{r:?} leaves {area:?}");
            }
        }
    }
}
