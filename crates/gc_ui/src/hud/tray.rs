//! The tray at the bottom: the selected regiments' cards, their kit and
//! stats.

use crate::draw::{Color, DrawList, Rect, fit, text_height, text_width};
use crate::hud::data::{
    Card, CardState, HudData, HudEvent, HudInput, Selection, ShapeChip, SlotState, Stats,
};
use crate::hud::slots::{slot_colors, slot_face};
use crate::hud::tips::{Tip, strength_text};
use crate::hud::{
    Hud, HudLayout, LINE, ink_meter, island, luma, mercenary_lines, muted_ink, raised, rgb,
};
use crate::icons::Icon;
use crate::skin::Fade;
use crate::ui::theme;
use crate::{conquest, icons, orders, portraits};

const CARD_MIN_W: i32 = 48;

const CARD_MAX_W: i32 = 84;

pub(super) const CARD_GAP: i32 = 4;

/// Room inside the tray's island at each side and above and below what it
/// holds.
pub(super) const TRAY_SIDE: i32 = 10;

pub(super) const TRAY_TOP: i32 = 18;

const TRAY_FOOT: i32 = 8;

/// A lone selection's panel: banner, name, bars and orders.
const SELECTION_W: i32 = 340;

/// The four stat chips beside it, two by two.
const CHIP_W: i32 = 100;

const CHIP_H: i32 = 46;

const CHIPS_W: i32 = 2 * CHIP_W + 6;

/// The narrowest card of the two-row tray.
const SMALL_CARD_W: i32 = 36;

/// The parley panel's width in the tray.
const PARLEY_W: i32 = 520;

/// Two clicks on a card within this long are a double-click.
const DOUBLE_CLICK_MS: u64 = 400;

const WIDGET_CARD: u32 = 4 << 24;

const WIDGET_SHAPE: u32 = 13 << 24;

/// The health bar's fill: hit points left of those at full strength.
pub(super) fn health_frac((left, full): (u32, u32)) -> f32 {
    left as f32 / full.max(1) as f32
}

/// Army shape chips' tooltips use this and their place.
const TIP_SHAPE: u32 = 110;

const TIP_STAT: u32 = 170;

const TIP_ABILITY: u32 = 180;

/// A tick on health bar `r` at the breaking point, `percent` of full
/// strength (docs/05, "Morale"): the regiment can't rout above it. Nothing
/// for 0 or 100.
fn break_mark(draw: &mut DrawList, r: Rect, percent: u8) {
    if percent == 0 || percent >= 100 {
        return;
    }
    let inner = r.inset(2);
    let x = inner.x + inner.w * i32::from(percent) / 100;
    draw.rect(Rect::new(x - 1, r.y - 1, 3, r.h + 2), theme::EDGE);
    draw.rect(Rect::new(x, r.y - 1, 1, r.h + 2), theme::LINEN);
}

/// How the cards stand in the tray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CardRows {
    pub(super) w: i32,
    h: i32,
    pub(super) cols: usize,
    pub(super) shown: usize,
    /// Two rows of small cards: portrait and bars alone.
    pub(super) small: bool,
}

/// `n` cards in at most `width` by `height`: one row of full cards while
/// they fit, else two rows of small ones, the rest left to a "+N".
pub(super) fn card_rows(width: i32, height: i32, n: usize) -> Option<CardRows> {
    let count = n as i32;
    if n == 0 || width < SMALL_CARD_W {
        return None;
    }
    if count * (CARD_MIN_W + CARD_GAP) - CARD_GAP <= width {
        let w = ((width + CARD_GAP) / count - CARD_GAP).min(64);
        return Some(CardRows {
            w,
            h: height.min(CARD_MAX_W * 3 / 2),
            cols: n,
            shown: n,
            small: false,
        });
    }
    let half = (count + 1) / 2;
    let w = ((width + CARD_GAP) / half - CARD_GAP).clamp(SMALL_CARD_W, CARD_MIN_W);
    let cols = half.min((width + CARD_GAP) / (w + CARD_GAP)).max(1) as usize;
    Some(CardRows {
        w,
        h: (height - CARD_GAP) / 2,
        cols,
        shown: n.min(cols * 2),
        small: true,
    })
}

/// What the tray holds of the selection and the cards, and how wide that is.
struct TrayPlan {
    width: i32,
    selection: i32,
    chips: bool,
    cards: Option<CardRows>,
}

fn tray_plan(room: i32, height: i32, data: &HudData, shapes: bool) -> TrayPlan {
    let show_cards = !data.cards.is_empty() && (data.selection.is_none() || data.cards.len() > 1);
    let height = height - if shapes { SHAPE_CHIP_H + 4 } else { 0 } - 18;
    let mut plan = TrayPlan {
        width: 0,
        selection: 0,
        chips: false,
        cards: None,
    };
    if let Some(sel) = &data.selection {
        let many = data.cards.len() > 8;
        plan.selection = match show_cards {
            true if many => 250.min(room * 45 / 100),
            true => 300.min(room * 45 / 100),
            false => SELECTION_W.min(room),
        };
        plan.width = plan.selection;
        if !show_cards && sel.stats.is_some() && plan.selection + 8 + CHIPS_W <= room {
            plan.chips = true;
            // As wide as the lines under the chips need, while there is room.
            let beside = kit_width(sel).clamp(CHIPS_W, room - plan.selection - 8);
            plan.width += 8 + beside;
        }
    }
    if show_cards {
        let gap = if data.selection.is_some() { 10 } else { 0 };
        plan.cards = card_rows(room - plan.selection - gap, height, data.cards.len());
        if let Some(c) = plan.cards {
            let more = format!("  +{}", data.cards.len() - c.shown);
            let title = text_width(data.tray_title, 1) + text_width(&more, 1);
            let cards = c.cols as i32 * (c.w + CARD_GAP) - CARD_GAP;
            plan.width += gap + cards.max(title);
        }
    }
    plan
}

/// How wide the ability names and the research line want to be.
fn kit_width(s: &Selection) -> i32 {
    let names: i32 = (s.abilities.iter())
        .map(|&(name, _)| text_width(name, 1) + text_width(",", 1) + 8)
        .sum();
    names.max(text_width(s.research, 1))
}

/// How wide the army shape chips are with their label.
fn shape_chips_width(chips: &[ShapeChip]) -> i32 {
    let each: i32 = chips.iter().map(|c| text_width(c.label, 1) + 16).sum();
    text_width(SHAPE_LABEL, 1) + 10 + each
}

/// A card of the two-row tray: the portrait over its two bars.
fn draw_small_card(draw: &mut DrawList, r: Rect, c: &Card, hot: bool) {
    let back = if hot { theme::CLOTH_HOT } else { raised() };
    if c.selected {
        draw.shade(r, 7, [255, 176, 84, 120]);
    }
    draw.boxed(r, back, 1);
    if c.selected {
        draw.outline(r, 3, 4, theme::WELD);
    }
    let inner = r.inset(3);
    let portrait = Rect::new(inner.x, inner.y, inner.w, inner.h - 11);
    draw_portrait(draw, portrait, c.color, &c.name, 1);
    if c.engaged {
        draw.border(portrait.inset(2), 2, theme::MADDER);
    }
    if c.state != CardState::Steady {
        let tab = Rect::new(portrait.right() - 11, portrait.y + 1, 10, 14);
        draw.rect(tab, c.state.bar());
        draw.border(tab, 1, theme::EDGE);
        draw.text_centered(tab, 1, theme::EDGE, "!");
    }
    let health = health_frac(c.hp);
    let bar = Rect::new(inner.x, portrait.bottom() + 1, inner.w, 5);
    ink_meter(draw, bar, health, health_color(health));
    break_mark(draw, bar, c.break_at);
    if !c.never_routs {
        let bar = Rect::new(inner.x, bar.bottom(), inner.w, 5);
        ink_meter(draw, bar, f32::from(c.morale) / 100.0, c.state.bar());
    }
}

/// Height of the army shape chips' row.
pub(super) const SHAPE_CHIP_H: i32 = 20;

const SHAPE_LABEL: &str = "Army shape";

/// Under every army shape's tooltip: what ordering regiments together
/// does (docs/42).
const SHAPE_NOTE: &str = "Regiments ordered together march as one body: they form up on the way, \
     take narrow ground in turn and arrive together.";

/// Where the army shape chips sit along `strip`, and where the "Army shape"
/// label goes, if there is room for it. Tries the roomy way first, then
/// drops the label, then squeezes the chips; chips that still do not fit
/// are left off the end.
pub(super) fn shape_chip_rects(strip: Rect, chips: &[ShapeChip]) -> (Option<i32>, Vec<Rect>) {
    const GAP: i32 = 4;
    let mut out = (None, Vec::new());
    for (label, pad) in [(true, 6), (false, 6), (false, 3)] {
        let mut x = strip.x;
        let label_x = label.then_some(x);
        if label {
            x += text_width(SHAPE_LABEL, 1) + 10;
        }
        let mut rects = Vec::with_capacity(chips.len());
        for chip in chips {
            let w = text_width(chip.label, 1) + 2 * pad;
            if x + w > strip.right() {
                break;
            }
            rects.push(Rect::new(x, strip.y, w, strip.h));
            x += w + GAP;
        }
        let all = rects.len() == chips.len();
        if all || pad == 3 {
            out = (label_x, rects);
        }
        if all {
            break;
        }
    }
    out
}

/// A veteran's `rank` (0 to 3) as chevrons, point up, centred on `cx` and
/// stacked upward from `bottom`: each 12 pixels wide and 5 tall, 5 apart.
pub fn draw_chevrons(draw: &mut DrawList, cx: i32, bottom: i32, rank: u8, color: Color) {
    for n in 0..i32::from(rank.min(3)) {
        let y = bottom - 5 * (n + 1);
        for step in 0..6 {
            // Each arm: a 2 by 2 pixel step down and out from the point.
            draw.rect(Rect::new(cx - 1 - step, y + step * 4 / 6, 2, 2), color);
            draw.rect(Rect::new(cx - 1 + step, y + step * 4 / 6, 2, 2), color);
        }
    }
}

/// A pennant: `fill` cloth with a swallowtail point, outlined in ink.
pub(super) fn banner(draw: &mut DrawList, r: Rect, fill: Color) {
    let shape = |draw: &mut DrawList, r: Rect, color: Color| {
        let tail = (r.w * 2 / 3).min(r.h / 2);
        draw.rect(Rect::new(r.x, r.y, r.w, r.h - tail), color);
        for t in 0..tail {
            let half = r.w * (tail - t) / (2 * tail);
            let cx = r.x + r.w / 2;
            draw.rect(
                Rect::new(cx - half, r.y + r.h - tail + t, half * 2, 1),
                color,
            );
        }
    };
    shape(draw, r, theme::EDGE);
    shape(draw, r.inset(1), theme::BRONZE);
    shape(draw, r.inset(3), fill);
    draw.fade(r.inset(3), Fade::Left, [0, 0, 0, 90]);
}

/// The selection panel: a banner in the side's colour with the unit's
/// picture, its name and numbers, and bars for health and morale.
fn draw_selection(draw: &mut DrawList, r: Rect, s: &Selection) {
    let banner_rect = Rect::new(r.x, r.y, 50, r.h.min(124));
    banner(draw, banner_rect, rgb(s.color));
    let ink = ink_on(s.color);
    // The banner carries their portrait over their troops' mark, or the mark
    // alone for a mixed selection.
    let (mark, chevrons) = if let Some(cell) = s.picture {
        let side = banner_rect.w - 4;
        let at = Rect::new(banner_rect.x + 2, banner_rect.y + 6, side, side);
        portraits::framed(draw, at, cell, s.color);
        (Rect::new(banner_rect.x + 11, at.bottom() + 6, 28, 22), 92)
    } else {
        (Rect::new(banner_rect.x + 7, banner_rect.y + 10, 36, 36), 61)
    };
    icons::icon(draw, mark, s.icon, ink);
    draw_chevrons(
        draw,
        banner_rect.x + 25,
        banner_rect.y + chevrons,
        s.rank,
        ink,
    );
    let x = banner_rect.right() + 12;
    let w = (r.right() - x).max(0);
    if w < 80 {
        return;
    }
    let mut y = r.y;
    // The name big when it fits, otherwise at normal size.
    if text_width(s.name, 2) <= w {
        draw.text_bold(x, y, 2, theme::LINEN, s.name);
        y += 34;
    } else {
        draw.text_bold(x, y + 8, 1, theme::INK, &fit(s.name, 1, w));
        y += 34;
    }
    let count = if s.regiments > 1 {
        format!("{} regiments, {} soldiers", s.regiments, s.models)
    } else if s.rank > 0 {
        // The rank first, so a narrow panel cuts the count instead.
        format!(
            "Veteran rank {}, {}",
            s.rank,
            strength_text(s.models, s.max_models, s.hp)
        )
    } else {
        strength_text(s.models, s.max_models, s.hp)
    };
    draw.text(x, y - 4, 1, muted_ink(), &fit(&count, 1, w));
    y += 20;

    // Room for the longest word a bar is labelled with, and for "100%".
    let label_w = text_width("Wavering", 1) + 14;
    let pct_w = text_width("100%", 1) + 10;
    let bar_x = x + label_w;
    let bar_w = (w - label_w - pct_w).max(20);
    let health = health_frac(s.hp);
    let bars = [
        ("Health", health, health_color(health), s.break_at),
        (
            s.state.label(),
            f32::from(s.morale) / 100.0,
            s.state.bar(),
            0,
        ),
    ];
    let shown = if s.never_routs { 1 } else { 2 };
    for &(label, frac, color, mark) in &bars[..shown] {
        draw.text_bold(x, y - 3, 1, theme::INK, label);
        let bar = Rect::new(bar_x, y, bar_w, 12);
        ink_meter(draw, bar, frac, color);
        break_mark(draw, bar, mark);
        let pct = format!("{}%", (frac * 100.0).round() as i32);
        draw.text(bar_x + bar_w + 8, y - 3, 1, muted_ink(), &pct);
        y += 22;
    }
    if s.never_routs {
        draw.text(x, y - 3, 1, muted_ink(), "Never routs");
        y += 16;
    }
    // What they are doing, what holds them up, and the rest a line each
    // while the tray has room, what matters most first.
    let mut line = |color: Color, bold: bool, icon: Option<Icon>, text: &str| {
        if y + 14 > r.bottom() {
            return;
        }
        let mut x = x;
        if let Some(icon) = icon {
            icons::icon(draw, Rect::new(x, y - 1, 14, 14), icon, color);
            x += 18;
        }
        let text = fit(text, 1, r.right() - x);
        if bold {
            draw.text_bold(x, y, 1, color, &text);
        } else {
            draw.text(x, y, 1, color, &text);
        }
        y += 16;
    };
    if let Some((icon, text)) = s.orders.shown(s.queued) {
        let ink = if s.state == CardState::Routing {
            theme::BAD_INK
        } else {
            theme::INK
        };
        line(ink, true, Some(icon), &text);
    }
    if s.state != CardState::Steady
        && let Some(why) = orders::why_text(s.why)
    {
        line(s.state.ink(), false, None, &why);
    }
    for note in s.notes {
        line(theme::WOAD_INK, true, None, note);
    }
    if s.general {
        let text = "Your general rides here: guard him";
        line(theme::MADDER_INK, true, None, text);
    }
    if let Some(m) = s.mercenary {
        let (cost, warning) = mercenary_lines(m);
        if let Some(warning) = warning {
            line(theme::MADDER_INK, true, None, warning);
        }
        line(theme::INK, false, None, &cost);
    }
    if !s.abilities.is_empty() {
        let names: Vec<&str> = s.abilities.iter().map(|a| a.0).collect();
        line(theme::WOAD_INK, true, None, &names.join(", "));
    }
    if !s.research.is_empty() {
        line(theme::INK, false, None, s.research);
    }
    if !s.formation.is_empty() {
        let text = format!("Formation: {}", s.formation);
        line(muted_ink(), false, None, &text);
    }
    // What the ground does to them, under it.
    if !s.ground.is_empty() {
        line(muted_ink(), false, None, s.ground);
    }
}

fn draw_card(draw: &mut DrawList, r: Rect, c: &Card, hot: bool) {
    let back = if hot { theme::CLOTH_HOT } else { raised() };
    if c.selected {
        draw.shade(r, 7, [255, 176, 84, 120]);
    }
    draw.boxed(r, back, 1);
    if c.selected {
        draw.outline(r, 3, 4, theme::WELD);
    }
    let inner = r.inset(5);

    // The portrait, and under it the name, two bars and the count.
    let under = 1 + 16 + 8 + 7 + 14;
    let side = inner.w.min(inner.h - under).max(0);
    let portrait = Rect::new(inner.x, inner.y, inner.w, side);
    draw_portrait(draw, portrait, c.color, &c.name, 2);
    // A madder ring while it fights, a linen line inside the frame so that
    // it shows against a red side's too.
    if c.engaged {
        draw.border(portrait.inset(3), 1, theme::LINEN);
        draw.border(portrait.inset(4), 2, theme::MADDER);
    }
    // What it is doing, in the portrait's top left corner; a shaken one
    // gets an "!" in the opposite corner.
    orders::draw_tab(
        draw,
        Rect::new(portrait.x + 2, portrait.y + 2, 14, 14),
        c.order,
    );
    if c.state == CardState::Wavering {
        let tab = Rect::new(portrait.right() - 14, portrait.y + 2, 12, 14);
        draw.rect(tab, theme::WELD);
        draw.border(tab, 1, theme::EDGE);
        draw.text_centered(tab, 1, theme::EDGE, "!");
    }
    let mut y = portrait.bottom() + 1;
    draw.text(inner.x, y, 1, theme::INK, &fit(&c.name, 1, inner.w));
    y += 16;

    // Health, then morale, then how many there are.
    let health = health_frac(c.hp);
    let bar = Rect::new(inner.x, y, inner.w, 7);
    ink_meter(draw, bar, health, health_color(health));
    break_mark(draw, bar, c.break_at);
    y += 8;
    if !c.never_routs {
        let bar = Rect::new(inner.x, y, inner.w, 7);
        ink_meter(draw, bar, f32::from(c.morale) / 100.0, c.state.bar());
    }
    y += 7;
    if c.state == CardState::Routing {
        let label = Rect::new(portrait.x, portrait.bottom() - 18, portrait.w, 16);
        draw.rect(label, theme::EDGE);
        draw.text_centered(label, 1, theme::LINEN, "ROUT");
    }
    // A veteran's chevrons, in the portrait's bottom right corner (over
    // the ROUT label, if it is running).
    if c.rank > 0 {
        let bottom = if c.state == CardState::Routing {
            portrait.bottom() - 19
        } else {
            portrait.bottom() - 6
        };
        let ink = if portraits::cell(&c.name).is_some() {
            // A dark patch, so the chevrons read over the picture.
            let tall = 5 * i32::from(c.rank.min(3)) + 5;
            let patch = Rect::new(portrait.right() - 20, bottom - tall + 2, 17, tall);
            draw.rect(patch, theme::EDGE);
            theme::LINEN
        } else {
            ink_on(c.color)
        };
        draw_chevrons(draw, portrait.right() - 10, bottom, c.rank, ink);
    }
    let count = c.models.to_string();
    draw.text(
        inner.right() - text_width(&count, 1),
        y,
        1,
        muted_ink(),
        &count,
    );
}

/// Ink that reads on colour `c`: dark on a light one, pale on a dark one.
pub(crate) fn ink_on(c: [u8; 3]) -> Color {
    if luma(c) > 140 {
        theme::EDGE
    } else {
        theme::LINEN
    }
}

/// The picture of `name` in `r`, framed in its side's colour. A name with
/// no picture gets a team-coloured square with its first letter on it, in an
/// ink frame, the letter dark on a light colour.
pub(crate) fn draw_portrait(draw: &mut DrawList, r: Rect, color: [u8; 3], name: &str, scale: i32) {
    if let Some(cell) = portraits::cell(name) {
        portraits::framed(draw, r, cell, color);
        return;
    }
    draw.rect(r, rgb(color));
    if let Some(initial) = name.trim_start_matches("The ").chars().next() {
        let ink = ink_on(color);
        draw.text_centered(r, scale, ink, &initial.to_string());
    }
    draw.border(r, 2, theme::EDGE);
}

/// Green for a healthy meter, red once `frac` drops under about
/// a third.
pub(crate) fn health_color(frac: f32) -> Color {
    if frac < 0.35 {
        [206, 62, 40, 255]
    } else {
        [112, 160, 62, 255]
    }
}

impl Hud {
    /// The army shape chips along `strip`: one button each, the chosen one lit.
    fn shape_chips(
        &mut self,
        draw: &mut DrawList,
        strip: Rect,
        input: HudInput,
        chips: &[ShapeChip],
        events: &mut Vec<HudEvent>,
    ) {
        let (label_x, rects) = shape_chip_rects(strip, chips);
        if let Some(x) = label_x {
            draw.text_bold(
                x,
                strip.y + (strip.h - text_height(1)) / 2,
                1,
                theme::GOLD,
                SHAPE_LABEL,
            );
        }
        for (i, (chip, &rect)) in chips.iter().zip(&rects).enumerate() {
            let over = rect.contains(input.mouse.0, input.mouse.1);
            let (clicked, down) = self.press.widget(
                WIDGET_SHAPE + i as u32,
                rect,
                input.mouse,
                input.left_pressed,
                input.left_released,
            );
            if clicked {
                events.push(HudEvent::ArmyShape(i));
            }
            if over {
                self.tip = Some(Tip {
                    id: TIP_SHAPE + i as u32,
                    anchor: rect,
                    name: format!("Army shape: {}", chip.label),
                    key: "O".to_string(),
                    text: chip.tip.to_string(),
                    note: SHAPE_NOTE.to_string(),
                });
            }
            let state = if chip.on {
                SlotState::Armed
            } else {
                SlotState::Ready
            };
            let (_, text) = slot_colors(state, over);
            slot_face(draw, rect, state, over, down);
            if chip.on {
                let x = rect.x + (rect.w - text_width(chip.label, 1)) / 2;
                draw.text_bold(
                    x,
                    rect.y + (rect.h - text_height(1)) / 2,
                    1,
                    text,
                    chip.label,
                );
            } else {
                draw.text_centered(rect, 1, text, chip.label);
            }
        }
    }

    /// The tray's island, as wide as what it holds; `None` with nothing to
    /// hold.
    pub(super) fn tray(
        &mut self,
        draw: &mut DrawList,
        layout: &HudLayout,
        input: HudInput,
        data: &HudData,
        events: &mut Vec<HudEvent>,
    ) -> Option<Rect> {
        let max = layout.tray;
        let room = max.w - 2 * TRAY_SIDE;
        if room < CARD_MIN_W {
            return None;
        }
        let height = max.h - TRAY_TOP - TRAY_FOOT;
        let shapes = data
            .selection
            .filter(|s| data.cards.len() > 1 && !s.shapes.is_empty());
        let shapes = shapes.filter(|_| data.structure.is_none() && self.parley.is_none());
        let want = if self.parley.is_some() {
            PARLEY_W
        } else if let Some(s) = &data.structure {
            conquest::structure_width(s).max(text_width(data.tray_title, 1))
        } else {
            tray_plan(room, height, data, shapes.is_some()).width
        };
        if want <= 0 {
            return None;
        }
        let chips = shapes.map_or(0, |s| shape_chips_width(s.shapes));
        let w = want.max(chips).min(room);
        let r = Rect::new(max.x, max.y, w + 2 * TRAY_SIDE, max.h);
        island(draw, r);
        let mut inner = Rect::new(r.x + TRAY_SIDE, r.y + TRAY_TOP, w, height);
        if let Some(p) = &self.parley {
            crate::parley::draw(draw, r, p);
            return Some(r);
        }
        if let Some(sel) = shapes {
            let strip = Rect::new(inner.x, inner.y, inner.w, SHAPE_CHIP_H);
            self.shape_chips(draw, strip, input, sel.shapes, events);
            let used = SHAPE_CHIP_H + 4;
            inner = Rect::new(inner.x, inner.y + used, inner.w, inner.h - used);
        }
        if let Some(s) = &data.structure {
            draw.text_bold(inner.x, inner.y - 2, 1, theme::GOLD, data.tray_title);
            let row = Rect::new(inner.x, inner.y + 18, inner.w, inner.h - 18);
            if let Some(t) = conquest::draw_structure(draw, &mut self.press, row, input, s, events)
            {
                self.tip = Some(t.into());
            }
            return Some(r);
        }
        let plan = tray_plan(room, height, data, shapes.is_some());
        let mut cards_x = inner.x;
        if let Some(sel) = &data.selection {
            let panel = Rect::new(inner.x, inner.y, plan.selection.min(inner.w), inner.h);
            // With the chips beside it, what it can do and what it has
            // studied go under them; else they are lines of the panel.
            let under = plan.chips;
            let in_panel = Selection {
                abilities: if under { &[] } else { sel.abilities },
                research: if under { "" } else { sel.research },
                ..*sel
            };
            draw_selection(draw, panel, &in_panel);
            if let Some(stats) = sel.stats.filter(|_| under) {
                let x = panel.right() + 8;
                self.stat_chips(draw, x, inner.y, input, &stats);
                let foot = Rect::new(x, inner.y + 2 * (CHIP_H + 6), inner.right() - x, LINE);
                self.kit_lines(draw, foot, input, sel);
            }
            cards_x = panel.right() + 10;
        }
        let Some(cards) = plan.cards else {
            return Some(r);
        };
        draw.text_bold(cards_x, inner.y - 2, 1, theme::GOLD, data.tray_title);
        for (i, card) in data.cards.iter().take(cards.shown).enumerate() {
            let (col, line) = ((i % cards.cols) as i32, (i / cards.cols) as i32);
            let rect = Rect::new(
                cards_x + col * (cards.w + CARD_GAP),
                inner.y + 18 + line * (cards.h + CARD_GAP),
                cards.w,
                cards.h,
            );
            let hot = rect.contains(input.mouse.0, input.mouse.1);
            let (clicked, _) = self.press.widget(
                WIDGET_CARD + i as u32,
                rect,
                input.mouse,
                input.left_pressed,
                input.left_released,
            );
            if clicked {
                let double = self.last_card_click.is_some_and(|(id, at)| {
                    id == card.id && input.now_ms.wrapping_sub(at) < DOUBLE_CLICK_MS
                });
                self.last_card_click = Some((card.id, input.now_ms));
                // The first click of a double-click already selected it.
                events.push(if double {
                    HudEvent::Centre(card.id)
                } else {
                    HudEvent::Select {
                        id: card.id,
                        add: input.shift,
                    }
                });
            }
            if cards.small {
                draw_small_card(draw, rect, card, hot);
            } else {
                draw_card(draw, rect, card, hot);
            }
        }
        if cards.shown < data.cards.len() {
            let more = format!("+{}", data.cards.len() - cards.shown);
            let x = inner.right() - text_width(&more, 1);
            draw.text_bold(x.max(cards_x), inner.y - 2, 1, theme::WOAD_INK, &more);
        }
        Some(r)
    }

    /// The abilities of a lone regiment, each with its rule as a tooltip,
    /// and what it has studied, a line each from the top of `at`.
    fn kit_lines(&mut self, draw: &mut DrawList, at: Rect, input: HudInput, s: &Selection) {
        let mut y = at.y;
        let mut x = at.x;
        for (i, &(name, rule)) in s.abilities.iter().enumerate() {
            let comma = if i + 1 < s.abilities.len() { "," } else { "" };
            let word = format!("{name}{comma}");
            let width = text_width(&word, 1);
            if x + width > at.right() {
                draw.text(x, y, 1, muted_ink(), &fit("...", 1, at.right() - x));
                break;
            }
            draw.text_bold(x, y, 1, theme::WOAD_INK, &word);
            let r = Rect::new(x, y - 2, text_width(name, 1), LINE);
            if r.contains(input.mouse.0, input.mouse.1) {
                self.tip = Some(Tip {
                    id: TIP_ABILITY + i as u32,
                    anchor: r,
                    name: name.into(),
                    key: String::new(),
                    text: rule.into(),
                    note: String::new(),
                });
            }
            x += width + 8;
        }
        if !s.abilities.is_empty() {
            y += LINE;
        }
        if !s.research.is_empty() {
            let line = fit(s.research, 1, at.w);
            draw.text(at.x, y, 1, theme::INK, &line);
        }
    }

    /// Attack, defence, range and speed, two by two from (`x`, `y`), with
    /// what the veterancy and the formation add.
    fn stat_chips(&mut self, draw: &mut DrawList, x: i32, y: i32, input: HudInput, s: &Stats) {
        let tiles = |tenths: i32| format!("{}.{}", tenths / 10, (tenths % 10).abs());
        let signed = |v: i32| match v {
            0 => String::new(),
            v => format!("{v:+}"),
        };
        let speed_more = match s.speed_more {
            0 => String::new(),
            v => format!("{}{}", if v < 0 { "-" } else { "+" }, tiles(v.abs())),
        };
        let chips = [
            (
                "Attack",
                s.attack.to_string(),
                match s.damage_more {
                    0 => String::new(),
                    p => format!("+{p}% dmg"),
                },
                "Melee skill, against the enemy's defence. A veteran's blows and arrows also \
                 do more damage.",
                0,
            ),
            (
                "Defence",
                s.defence.to_string(),
                signed(s.defence_more),
                "Melee defence to the front, with what the formation adds or costs.",
                s.defence_more,
            ),
            (
                "Range",
                if s.range == 0 {
                    "none".to_string()
                } else {
                    tiles(s.range)
                },
                String::new(),
                "How far they shoot, in tiles.",
                0,
            ),
            (
                "Speed",
                tiles(s.speed),
                speed_more,
                "Marching speed in tiles a second, with what the formation adds or costs.",
                s.speed_more,
            ),
        ];
        for (i, (label, value, more, tip, sign)) in chips.into_iter().enumerate() {
            let r = Rect::new(
                x + (i as i32 % 2) * (CHIP_W + 6),
                y + (i as i32 / 2) * (CHIP_H + 6),
                CHIP_W,
                CHIP_H,
            );
            draw.boxed(r, raised(), 1);
            draw.text(r.x + 7, r.y + 5, 1, muted_ink(), label);
            draw.text_bold(r.x + 7, r.y + 24, 1, theme::LINEN, &value);
            let ink = if sign < 0 {
                theme::BAD_INK
            } else {
                theme::GOOD_INK
            };
            let at = r.x + 7 + text_width(&value, 1) + 6;
            draw.text(at, r.y + 24, 1, ink, &fit(&more, 1, r.right() - 3 - at));
            if r.contains(input.mouse.0, input.mouse.1) {
                self.tip = Some(Tip {
                    id: TIP_STAT + i as u32,
                    anchor: r,
                    name: label.into(),
                    key: String::new(),
                    text: tip.into(),
                    note: String::new(),
                });
            }
        }
    }
}
