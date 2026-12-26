//! Tooltips: a slot's, a hovered regiment's, and whatever else lies under the
//! mouse.

use crate::draw::{DrawList, Rect, text_width, wrap};
use crate::hud::data::{CardState, HudInput};
use crate::hud::{Hud, TOOLTIP_DELAY_MS, muted_ink, tip_frame};
use crate::match_kit::KitTip;
use crate::orders::{Order, Wait};
use crate::ui::theme;
use crate::{icons, orders};

/// A regiment in the world under the mouse, for the hover card.
#[derive(Clone, Copy, Debug)]
pub struct HoverCard<'a> {
    /// The game's name for this regiment; a new one restarts the delay.
    pub id: u64,
    pub name: &'a str,
    /// Not yours.
    pub enemy: bool,
    pub models: u16,
    pub max_models: u16,
    /// Hit points left and at full strength.
    pub hp: (u32, u32),
    /// It never breaks, so there is no morale to tell.
    pub never_routs: bool,
    pub order: Order,
    pub waiting: Option<Wait>,
    /// Orders queued behind its current one.
    pub queued: u8,
    pub state: CardState,
    /// Why it wavers, as `orders::why` bits.
    pub why: u16,
    /// What its side has studied ("Studied: weapons 2"), or nothing.
    pub studied: &'a str,
    /// What it carries, how it stands and its side's trophies, a line each.
    pub notes: &'a [String],
}

/// A thing in the world under the mouse that is not a regiment (a creep
/// camp, an item on the ground), for its tooltip.
#[derive(Clone, Copy, Debug)]
pub struct WorldTip<'a> {
    /// The game's name for this thing; a new one restarts the delay.
    pub id: u64,
    pub title: &'a str,
    pub lines: &'a [String],
}

/// Padding and row height of a tooltip's box.
pub(super) const TIP_PAD: i32 = 9;

const TIP_ROW: i32 = 18;

/// Whether the mouse has rested on `id` for [`TOOLTIP_DELAY_MS`]; `seen`
/// remembers what it rests on and since when (ms).
fn rested<T: PartialEq + Copy>(seen: &mut Option<(T, u64)>, id: T, now_ms: u64) -> bool {
    let since = match *seen {
        Some((was, since)) if was == id => since,
        _ => {
            *seen = Some((id, now_ms));
            now_ms
        }
    };
    now_ms.wrapping_sub(since) >= TOOLTIP_DELAY_MS
}

/// The size of a tooltip box for `lines` rows up to `width` pixels long.
pub(crate) fn tip_size(width: i32, lines: usize) -> (i32, i32) {
    (
        width + 2 * TIP_PAD,
        lines as i32 * TIP_ROW + 2 * TIP_PAD - 2,
    )
}

/// Where a `w` by `h` tooltip goes beside the mouse: right of it, left of
/// it near the screen's right edge, always wholly on the screen.
fn tip_beside_mouse(screen: (i32, i32), mouse: (i32, i32), w: i32, h: i32) -> Rect {
    let x = if mouse.0 + 16 + w + 4 > screen.0 {
        mouse.0 - 12 - w
    } else {
        mouse.0 + 16
    };
    let x = x.clamp(4, (screen.0 - w - 4).max(4));
    let y = (mouse.1 + 18).clamp(4, (screen.1 - h - 4).max(4));
    Rect::new(x, y, w, h)
}

/// A tooltip's bold title and, under it, `body` in ink, one line each, in
/// the frame `r`. Returns the y of the last line drawn.
pub(crate) fn tip_title_and_lines(
    draw: &mut DrawList,
    r: Rect,
    title: &str,
    body: &[String],
) -> i32 {
    let mut ty = r.y + TIP_PAD - 1;
    draw.text_bold(r.x + TIP_PAD, ty, 1, theme::GOLD, title);
    for line in body {
        ty += TIP_ROW;
        draw.text(r.x + TIP_PAD, ty, 1, theme::INK, line);
    }
    ty
}

/// "40 of 60 soldiers".
fn soldiers_text(models: u32, max_models: u32) -> String {
    format!("{models} of {max_models} soldiers")
}

/// How much of a regiment is left, in words: its soldiers, or for a single
/// body (a ram, a monster, a hero) its hit points, since "1 of 1" says
/// nothing until it dies.
pub(super) fn strength_text(models: u32, max_models: u32, hp: (u32, u32)) -> String {
    if max_models == 1 {
        format!("{} of {} hit points", hp.0, hp.1)
    } else {
        soldiers_text(models, max_models)
    }
}

/// What a tooltip says, about the button `id` at `anchor`.
#[derive(Clone, Debug)]
pub(super) struct Tip {
    pub(super) id: u32,
    pub(super) anchor: Rect,
    pub(super) name: String,
    pub(super) key: String,
    pub(super) text: String,
    pub(super) note: String,
}

impl From<KitTip> for Tip {
    fn from(t: KitTip) -> Tip {
        Tip {
            id: t.id,
            anchor: t.anchor,
            name: t.name,
            key: t.key,
            text: t.text,
            note: String::new(),
        }
    }
}

impl Hud {
    /// Where the tooltip was drawn this frame, if there is one.
    pub fn tooltip_rect(&self) -> Option<Rect> {
        self.tooltip
    }

    /// Show the tooltip a button asked for once the mouse has rested on it
    /// for [`TOOLTIP_DELAY_MS`]; forget the rest when it moves away.
    pub(super) fn finish_tooltip(
        &mut self,
        draw: &mut DrawList,
        screen: (i32, i32),
        input: HudInput,
    ) {
        self.tooltip = None;
        let Some(tip) = self.tip.take() else {
            self.hover = None;
            return;
        };
        if !rested(&mut self.hover, tip.id, input.now_ms) {
            return;
        }
        const WRAP: i32 = 240;
        const PAD: i32 = TIP_PAD;
        let body: Vec<String> = if tip.text.is_empty() {
            Vec::new()
        } else {
            wrap(&tip.text, 1, WRAP)
        };
        let head = if tip.key.is_empty() {
            tip.name.clone()
        } else {
            format!("{}  [{}]", tip.name, tip.key)
        };
        let widest = body
            .iter()
            .map(String::as_str)
            .chain([head.as_str(), tip.note.as_str()])
            .map(|l| text_width(l, 1))
            .max()
            .unwrap_or(0);
        let lines = 1 + body.len() + usize::from(!tip.note.is_empty());
        let (w, h) = tip_size(widest, lines);
        // Above the button; below it when there is no room above; always
        // wholly on the screen.
        let mut y = tip.anchor.y - h - 6;
        if y < 4 {
            y = tip.anchor.bottom() + 6;
        }
        let x = (tip.anchor.right() - w).clamp(4, (screen.0 - w - 4).max(4));
        let y = y.clamp(4, (screen.1 - h - 4).max(4));
        let r = Rect::new(x, y, w, h);
        tip_frame(draw, r);
        let mut ty = tip_title_and_lines(draw, r, &tip.name, &body);
        if !tip.key.is_empty() {
            let key = format!("[{}]", tip.key);
            draw.text(
                r.right() - PAD - text_width(&key, 1),
                r.y + PAD - 1,
                1,
                theme::WOAD_INK,
                &key,
            );
        }
        if !tip.note.is_empty() {
            ty += TIP_ROW;
            draw.text(r.x + PAD, ty, 1, muted_ink(), &tip.note);
        }
        self.tooltip = Some(r);
    }

    /// The card for the regiment in the world under the mouse, once the
    /// mouse has rested on it for [`TOOLTIP_DELAY_MS`]. Call it after
    /// [`Hud::frame`] with `None` whenever the mouse is over the HUD, a menu
    /// or nothing. Returns where the card was drawn.
    pub fn hover_card(
        &mut self,
        draw: &mut DrawList,
        screen: (i32, i32),
        mouse: (i32, i32),
        now_ms: u64,
        card: Option<&HoverCard>,
    ) -> Option<Rect> {
        let Some(c) = card else {
            self.world_hover = None;
            return None;
        };
        if !rested(&mut self.world_hover, c.id, now_ms) {
            return None;
        }
        const PAD: i32 = TIP_PAD;
        const ROW: i32 = TIP_ROW;
        let title = if c.enemy {
            format!("{} (enemy)", c.name)
        } else {
            c.name.to_string()
        };
        let count = strength_text(c.models.into(), c.max_models.into(), c.hp);
        let doing = orders::order_text(c.order, c.waiting, c.queued);
        let morale = if c.never_routs {
            "Never routs".to_string()
        } else {
            format!("Morale: {}", c.state.word())
        };
        let why = if c.state == CardState::Steady {
            None
        } else {
            orders::why_text(c.why)
        };
        let widest = [
            text_width(&title, 1),
            text_width(&count, 1),
            text_width(&doing, 1) + 18,
            text_width(&morale, 1),
            why.as_ref().map_or(0, |w| text_width(w, 1)),
            text_width(c.studied, 1),
        ]
        .into_iter()
        .chain(c.notes.iter().map(|n| text_width(n, 1)))
        .max()
        .unwrap_or(1);
        let lines =
            4 + i32::from(why.is_some()) + i32::from(!c.studied.is_empty()) + c.notes.len() as i32;
        let (w, h) = tip_size(widest, lines as usize);
        let r = tip_beside_mouse(screen, mouse, w, h);
        tip_frame(draw, r);
        let (tx, mut ty) = (r.x + PAD, r.y + PAD - 1);
        draw.text_bold(tx, ty, 1, theme::GOLD, &title);
        ty += ROW;
        draw.text(tx, ty, 1, theme::INK, &count);
        ty += ROW;
        icons::icon(
            draw,
            Rect::new(tx, ty - 1, 14, 14),
            c.order.icon(),
            theme::INK,
        );
        draw.text_bold(tx + 18, ty, 1, theme::INK, &doing);
        ty += ROW;
        draw.text(tx, ty, 1, c.state.ink(), &morale);
        if let Some(why) = why {
            ty += ROW;
            draw.text(tx, ty, 1, muted_ink(), &why);
        }
        if !c.studied.is_empty() {
            ty += ROW;
            draw.text(tx, ty, 1, theme::WOAD_INK, c.studied);
        }
        for note in c.notes {
            ty += ROW;
            draw.text(tx, ty, 1, theme::INK, note);
        }
        Some(r)
    }

    /// The tooltip for a camp or item in the world under the mouse, once the
    /// mouse has rested on it for [`TOOLTIP_DELAY_MS`]. Call it after
    /// [`Hud::frame`] in place of [`Hud::hover_card`] when the mouse is on
    /// one. Returns where it was drawn.
    pub fn world_tip(
        &mut self,
        draw: &mut DrawList,
        screen: (i32, i32),
        mouse: (i32, i32),
        now_ms: u64,
        tip: &WorldTip,
    ) -> Option<Rect> {
        if !rested(&mut self.world_hover, tip.id, now_ms) {
            return None;
        }
        const WRAP: i32 = 272;
        let body: Vec<String> = tip.lines.iter().flat_map(|l| wrap(l, 1, WRAP)).collect();
        let widest = body
            .iter()
            .map(String::as_str)
            .chain([tip.title])
            .map(|l| text_width(l, 1))
            .max()
            .unwrap_or(0);
        let (w, h) = tip_size(widest, 1 + body.len());
        let r = tip_beside_mouse(screen, mouse, w, h);
        tip_frame(draw, r);
        tip_title_and_lines(draw, r, tip.title, &body);
        Some(r)
    }
}
