//! The loading screen: what a match is, who plays it and how far along its
//! making is, while the game makes it. Docs: docs/08-ui-ux.md.

use crate::draw::{Color, MapPicture, Rect, fit, text_height, text_width, wrap};
use crate::ui::{ButtonStyle, Ui, theme};

/// One player of the match being made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    pub name: String,
    pub color: [u8; 3],
    /// "Ember Clans", or "Ember Clans, computer (General)".
    pub plays: String,
    pub team: u8,
}

/// What stays the same while it shows.
#[derive(Clone, Debug, Default)]
pub struct Card {
    /// "Conquest", "Replay".
    pub title: String,
    /// The map's name, and what else tells the match from others.
    pub place: String,
    pub seats: Vec<Seat>,
    pub tip: String,
    /// Whether it can be called off.
    pub cancel: bool,
    /// Whether it may be played under an Omen: room is kept for it.
    pub omen: bool,
}

/// How far along the making is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Along<'a> {
    /// "Raising the land".
    pub doing: &'a str,
    /// 0 to 1.
    pub done: f32,
    /// The land, once it is made.
    pub picture: Option<&'a MapPicture>,
    /// The Omen's name and what it does, once it is known.
    pub omen: Option<(&'a str, &'a str)>,
}

/// The height of a team's heading, and of the bar with its Cancel button.
const HEADING: i32 = 26;
const BAR_ROW: i32 = 40;

/// A player's row with its two lines, and the least with both on one.
fn rows() -> (i32, i32) {
    let (name, plays) = (text_height(2), text_height(1));
    (name + plays + 18, name + 2)
}

/// The teams playing, in order.
fn teams(seats: &[Seat]) -> Vec<u8> {
    let mut teams: Vec<u8> = seats.iter().map(|s| s.team).collect();
    teams.sort_unstable();
    teams.dedup();
    teams
}

/// Draw it over the whole window. True when Cancel (or Esc) was pressed.
/// Call between `Ui::begin_frame` and `Ui::end_frame`.
pub fn screen(ui: &mut Ui, card: &Card, along: &Along) -> bool {
    let (w, h) = ui.screen;
    ui.draw.rect(Rect::new(0, 0, w, h), theme::INK);
    let panel_w = (w - 48).min(1040);
    let panel_h = (h - 48).min(600);
    let panel = Rect::new((w - panel_w) / 2, (h - panel_h) / 2, panel_w, panel_h);
    ui.panel(panel);
    let banner_w = text_width(&card.title, 3) + 40;
    ui.banner(
        panel.x + (panel.w - banner_w) / 2,
        panel.y - 14,
        3,
        &card.title,
    );
    ui.label_centered(
        Rect::new(panel.x + 24, panel.y + 70, panel.w - 48, 20),
        2,
        theme::INK,
        &fit(&card.place, 2, panel.w - 48),
    );

    // The foot: the tip, the bar and what is being done.
    let foot = 24 + BAR_ROW + 16;
    let tip_w = panel.w - 96;
    let tip = wrap(&card.tip, 1, tip_w);
    let line = text_height(1) + 6;
    let tip_h = tip.len() as i32 * line;
    let mut y = panel.bottom() - foot - tip_h;
    for text in &tip {
        let row = Rect::new(panel.x + 48, y, tip_w, line);
        ui.label_centered(row, 1, theme::INK_MUTED, text);
        y += line;
    }
    let middle = Rect::new(
        panel.x + 32,
        panel.y + 106,
        panel.w - 64,
        (panel.bottom() - foot - tip_h - 16 - (panel.y + 106)).max(0),
    );

    let side = middle.h.min(middle.w * 45 / 100);
    let picture = if card.seats.is_empty() {
        Rect::new(middle.x + (middle.w - side) / 2, middle.y, side, side)
    } else {
        Rect::new(middle.x, middle.y, side, side)
    };
    match along.picture {
        Some(map) => ui.draw.picture(picture, map),
        None => ui.draw.rect(picture, theme::FIELD_CLOTH),
    }
    ui.draw.border(picture, 2, theme::INK);
    let list_x = picture.right() + 28;
    let mut list = Rect::new(list_x, middle.y, middle.right() - list_x, middle.h);
    if card.omen {
        // Its name and up to three lines, over the players.
        if let Some((name, tells)) = along.omen {
            ui.label(list.x, list.y, 2, theme::MADDER, &fit(name, 2, list.w));
            let top = list.y + text_height(2) + 4;
            for (k, text) in wrap(tells, 1, list.w).iter().take(3).enumerate() {
                ui.label(list.x, top + k as i32 * line, 1, theme::INK, text);
            }
        }
        let taken = (text_height(2) + 8 + 3 * line).min(list.h);
        list.y += taken;
        list.h -= taken;
    }
    seat_list(ui, list, &card.seats);

    let bar_w = if card.cancel {
        panel.w - 64 - 140
    } else {
        panel.w - 64
    };
    let bar = Rect::new(panel.x + 32, panel.bottom() - 24 - BAR_ROW + 20, bar_w, 14);
    ui.label(bar.x, bar.y - 20, 1, theme::INK, along.doing);
    ui.draw
        .meter(bar, along.done, theme::MADDER, theme::FIELD_CLOTH);
    ui.draw.border(bar, 1, theme::INK);
    let mut called_off = card.cancel && ui.input.escape;
    if card.cancel {
        let r = Rect::new(bar.right() + 20, bar.y - 16, 120, BAR_ROW - 6);
        called_off |= ui.button(r, "Cancel", ButtonStyle::Normal, true);
    }
    called_off
}

/// Who plays, team by team when players share one, in the middle of `list`.
fn seat_list(ui: &mut Ui, list: Rect, seats: &[Seat]) {
    let teams = teams(seats);
    let shared = teams.len() > 1 && teams.len() < seats.len();
    let headings = if shared { teams.len() as i32 } else { 0 };
    let (full, least) = rows();
    let count = seats.len().max(1) as i32;
    let row = ((list.h - headings * HEADING) / count).clamp(least, full);
    let mut y = list.y + ((list.h - headings * HEADING - count * row) / 2).max(0);
    for (k, team) in teams.iter().enumerate() {
        if shared {
            ui.label(
                list.x,
                y + 4,
                1,
                theme::INK_MUTED,
                &format!("TEAM {}", k + 1),
            );
            y += HEADING;
        }
        for seat in seats.iter().filter(|s| s.team == *team) {
            let [r, g, b] = seat.color;
            let ink: Color = [r, g, b, 255];
            let swatch = Rect::new(list.x, y + 2, 8, row - 8);
            ui.draw.boxed(swatch, ink, 1);
            let x = list.x + 20;
            let room = list.right() - x;
            // Two lines where there is room for them, else one.
            let name = fit(&seat.name, 2, room);
            ui.label(x, y + 1, 2, theme::INK, &name);
            if row >= full {
                let plays = fit(&seat.plays, 1, room);
                ui.label(x, y + 4 + text_height(2), 1, theme::INK_MUTED, &plays);
            } else {
                let at = x + text_width(&name, 2) + 12;
                let left = (list.right() - at).max(0);
                ui.label(at, y + 3, 1, theme::INK_MUTED, &fit(&seat.plays, 1, left));
            }
            y += row;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::SOLID;
    use crate::ui::UiInput;

    fn seats(n: usize, team_of: impl Fn(usize) -> u8) -> Vec<Seat> {
        (0..n)
            .map(|i| Seat {
                name: format!("Red (Mario the {i}th of his name)"),
                color: [200, 40, 40],
                plays: "Gravewarden Concord, Warlord".into(),
                team: team_of(i),
            })
            .collect()
    }

    fn drawn(screen_size: (i32, i32), seats: Vec<Seat>, escape: bool, cancel: bool) -> (Ui, bool) {
        let mut ui = Ui::new();
        let input = UiInput {
            escape,
            ..UiInput::default()
        };
        ui.begin_frame(input, screen_size);
        let card = Card {
            title: "CONQUEST".into(),
            place: "The Ribcage".into(),
            seats,
            tip: "A tip long enough to run over more than one line of the panel. ".repeat(3),
            cancel,
            omen: true,
        };
        let along = Along {
            doing: "Raising the land",
            done: 0.4,
            picture: None,
            omen: Some((
                "Hungry Rivers",
                "Words enough that they run over three lines and more, however wide. ",
            )),
        };
        let called_off = screen(&mut ui, &card, &along);
        ui.end_frame();
        (ui, called_off)
    }

    /// Everything stays on the window, from the smallest to a wide one,
    /// with nobody listed (a sandbox) or six in teams.
    #[test]
    fn it_fits_every_window() {
        for size in [(960, 540), (1280, 720), (1920, 1080), (3440, 1440)] {
            for (n, shared) in [(0, false), (2, false), (6, false), (6, true)] {
                let who = seats(n, |i| if shared { (i % 2) as u8 } else { i as u8 });
                let (ui, _) = drawn(size, who, false, true);
                assert!(ui.draw.quads.len() < crate::draw::MAX_QUADS);
                for q in ui.draw.quads.iter().filter(|q| q.glyph == SOLID) {
                    let far = [q.pos[0] + q.size[0], q.pos[1] + q.size[1]];
                    assert!(
                        i32::from(far[0]) <= size.0 && i32::from(far[1]) <= size.1,
                        "{size:?} with {n} players: a piece reaches {far:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn escape_calls_it_off_only_where_it_can_be() {
        assert!(drawn((1280, 720), Vec::new(), true, true).1);
        assert!(!drawn((1280, 720), Vec::new(), true, false).1);
        assert!(!drawn((1280, 720), Vec::new(), false, true).1);
    }
}
