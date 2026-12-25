//! The control-group bar over the command bar's left end: a button for the
//! whole army, then a tab for each filled group with its number, the picture
//! of its commonest type, how many it holds, a health line, a red edge
//! while it fights and a lock when it is an army. Docs:
//! docs/08-ui-ux.md#screen-layout-1080p-reference.

use crate::draw::{DrawList, Rect, text_height, text_width};
use crate::hud::{HudEvent, HudInput, ICON_METAL, SlotState, WIDGET_GROUP, slot_face};
use crate::icons::{Icon, icon};
use crate::match_kit::KitTip;
use crate::portraits;
use crate::ui::{Press, theme};

pub const TAB_W: i32 = 52;
pub const TAB_H: i32 = 42;
const GAP: i32 = 3;
const MARGIN: i32 = 8;
const TIP: u32 = 140;

/// One filled control group.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupTab {
    /// Its key, 0 to 9.
    pub key: usize,
    pub icon: Icon,
    /// The portrait cell of its commonest type, shown in the icon's place.
    pub picture: Option<u16>,
    /// How many regiments, or buildings, it holds.
    pub count: usize,
    pub buildings: bool,
    /// Health left, 0 to 1.
    pub health: f32,
    pub fighting: bool,
    /// Locked as a standing army.
    pub army: bool,
    /// The one recalled last.
    pub lit: bool,
}

/// The bar as the game describes it.
#[derive(Clone, Copy, Debug, Default)]
pub struct GroupBar<'a> {
    /// Whether there is an army for the whole-army button to take.
    pub army_button: bool,
    /// The filled groups in the order of the keys, 1 to 9 and then 0.
    pub tabs: &'a [GroupTab],
}

/// Up to `n` boxes of one size in a row, left to right from (`x`, `y`): as
/// many as end at or before `right`.
pub fn row(x: i32, y: i32, (w, h): (i32, i32), gap: i32, right: i32, n: usize) -> Vec<Rect> {
    (0..n as i32)
        .map(|i| Rect::new(x + i * (w + gap), y, w, h))
        .take_while(|r| r.right() <= right)
        .collect()
}

/// Where the bar's boxes go: `n` of them standing on `foot`, from `left`.
pub fn rects(left: i32, foot: i32, right: i32, n: usize) -> Vec<Rect> {
    row(
        left + MARGIN,
        foot - MARGIN - TAB_H,
        (TAB_W, TAB_H),
        GAP,
        right - MARGIN,
        n,
    )
}

/// A small padlock with its top left corner at (`x`, `y`).
fn lock(draw: &mut DrawList, x: i32, y: i32) {
    icon(draw, Rect::new(x, y, 10, 10), Icon::Lock, theme::WELD);
}

/// Draw the bar between `left` and `right`, standing on `foot`; report
/// clicks, note in `over` what takes the mouse from the battlefield, and
/// hand back where it stands, if there is any of it, and the tooltip asked
/// for.
pub(crate) fn draw(
    draw: &mut DrawList,
    (left, foot, right): (i32, i32, i32),
    input: HudInput,
    press: &mut Press,
    bar: &GroupBar,
    over: &mut Vec<Rect>,
    events: &mut Vec<HudEvent>,
) -> (Option<Rect>, Option<KitTip>) {
    let first = usize::from(bar.army_button);
    let boxes = rects(left, foot, right, first + bar.tabs.len());
    let mut tip = None;
    for (i, &r) in boxes.iter().enumerate() {
        let hot = r.contains(input.mouse.0, input.mouse.1);
        let id = WIDGET_GROUP + i.checked_sub(first).map_or(100, |t| bar.tabs[t].key) as u32;
        let (clicked, _) =
            press.widget(id, r, input.mouse, input.left_pressed, input.left_released);
        over.push(r);
        let tab_lit = i.checked_sub(first).is_some_and(|t| bar.tabs[t].lit);
        slot_face(draw, r, SlotState::Ready, hot || tab_lit, false);
        let Some(tab) = i.checked_sub(first).map(|t| &bar.tabs[t]) else {
            icon(
                draw,
                Rect::new(r.x, r.y + 2, r.w, 24),
                Icon::Flag,
                ICON_METAL,
            );
            let word = "All";
            let x = r.x + (r.w - text_width(word, 1)) / 2;
            draw.text(x, r.bottom() - text_height(1) - 2, 1, theme::INK, word);
            if hot {
                draw.outline(r, 3, 4, theme::WELD_HI);
                tip = Some(KitTip {
                    id: TIP,
                    anchor: r,
                    name: "Whole army".into(),
                    key: crate::keys::label(crate::keys::Action::WholeArmy),
                    text: "Select every fighting regiment of yours.".into(),
                });
            }
            if clicked {
                events.push(HudEvent::Army);
            }
            continue;
        };
        let number = tab.key.to_string();
        draw.text(r.x + 4, r.y + 2, 1, theme::INK, &number);
        // The picture takes the tab's right side and the count goes under
        // the number, two digits or more over the picture's edge; without
        // one, the icon sits over the count.
        let count = tab.count.to_string();
        if let Some(cell) = tab.picture {
            let at = Rect::new(r.right() - 36, r.y + 2, 34, 34);
            portraits::plated(draw, at, cell, portraits::LIT);
            let at = (r.x + 4, r.y + 19);
            portraits::caption(draw, at, &count, theme::LINEN, theme::GROUND);
        } else {
            icon(
                draw,
                Rect::new(r.x + 13, r.y + 2, 24, 20),
                tab.icon,
                ICON_METAL,
            );
            let x = r.x + (r.w - text_width(&count, 1)) / 2;
            draw.text(x, r.y + 20, 1, theme::INK, &count);
        }
        if tab.army {
            draw.rect(Rect::new(r.right() - 13, r.y + 3, 10, 12), theme::GROUND);
            lock(draw, r.right() - 12, r.y + 4);
        }
        let health = if tab.health < 0.35 {
            theme::BAD_INK
        } else {
            theme::GOOD_INK
        };
        let line = Rect::new(r.x + 4, r.bottom() - 6, r.w - 8, 3);
        draw.meter(line, tab.health, health, theme::LINE);
        if tab.fighting {
            draw.outline(r, 3, 5, [226, 70, 44, 255]);
        } else if tab.lit || hot {
            draw.outline(r, 3, 4, theme::WELD_HI);
        }
        if hot {
            let what = match (tab.buildings, tab.count) {
                (true, 1) => "building",
                (true, _) => "buildings",
                (false, 1) => "regiment",
                (false, _) => "regiments",
            };
            let mut text = format!("{} {what}.", tab.count);
            if tab.army {
                text.push_str(" A standing army.");
            }
            text.push_str(" Click to select, twice to go there.");
            tip = Some(KitTip {
                id: TIP + 1 + tab.key as u32,
                anchor: r,
                name: format!("Group {number}"),
                key: number,
                text,
            });
        }
        if clicked {
            events.push(HudEvent::Group(tab.key));
        }
    }
    let area =
        (boxes.first().zip(boxes.last())).map(|(a, b)| Rect::new(a.x, a.y, b.right() - a.x, a.h));
    (area, tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_stops_at_the_room_there_is() {
        let all = rects(0, 540, 1280, 11);
        assert_eq!(all.len(), 11);
        assert!(all.windows(2).all(|w| w[0].right() < w[1].x));
        assert!(all.iter().all(|r| r.bottom() == 532));
        assert_eq!(rects(0, 540, 200, 11).len(), 3);
        assert!(rects(0, 540, 40, 11).is_empty());
    }

    #[test]
    fn an_alert_to_the_south_stands_above_the_bar() {
        use crate::alerts::{self, Alert, AlertData, AlertKind};
        let field = Rect::new(0, 36, 1280, 516);
        let bar = Rect::new(8, 502, 700, TAB_H);
        let mut over = Vec::new();
        alerts::draw(
            &mut DrawList::default(),
            field,
            &[bar],
            HudInput::default(),
            &mut Press::default(),
            AlertData {
                alerts: &[Alert {
                    id: 1,
                    kind: AlertKind::Attack,
                    at: [300.0, 2000.0],
                    fresh: true,
                }],
                idle_workers: None,
                news: &[],
            },
            &mut over,
            &mut Vec::new(),
        );
        assert!(over.len() == 1 && over[0].bottom() < bar.y, "{over:?}");
    }
}
