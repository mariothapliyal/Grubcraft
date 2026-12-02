//! The parley panel (docs/08-ui-ux.md, "Parley"): what the army tray shows
//! while one of the Grubfolk's hamlets is selected. It says who they are,
//! how they stand with you (a stance word, then liking and trust as one bar
//! each), the two deeds they weigh most, and what a lot of Marrow costs or
//! pays. The buttons are the command grid's, so this draws no buttons of its
//! own. Like the rest of this crate it knows nothing of the simulation: the
//! game fills a [`ParleyPanel`] with words and numbers each frame.

use crate::draw::{CELL_H, CELL_W, Color, DrawList, Rect, fit, mix, wrap};
use crate::ui::theme;

/// What the panel shows for one hamlet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParleyPanel {
    /// The hamlet's name, in bold.
    pub title: String,
    /// What kind of place it is ("Village").
    pub kind: String,
    /// Whether you have met them. Until you have, only the title and a hint
    /// show.
    pub met: bool,
    /// How they count you ("Wary"), and its colour.
    pub stance: String,
    pub stance_color: [u8; 3],
    /// Liking, from -100 to 100, and trust, from 0 to 100.
    pub liking: i32,
    pub trust: i32,
    /// The deeds they weigh most, one sentence each.
    pub reasons: Vec<String>,
    /// The market lines (what a lot of Marrow costs, and what it pays).
    pub quotes: Vec<String>,
    /// A warning in red over everything else (the attack confirmation).
    pub warning: Option<String>,
}

/// Where the bars start, in characters from the column's left edge.
const BAR_AT: i32 = 8;
const BAR_H: i32 = 10;

fn ink_muted() -> Color {
    mix(theme::INK, theme::LINEN, 0.3)
}

/// The filled part of a bar for `value` between `lo` and `hi`: it grows out
/// from the zero line (the track's left edge when `lo` is 0).
pub fn bar_fill(track: Rect, lo: i32, hi: i32, value: i32) -> Rect {
    let span = (hi - lo).max(1);
    let zero = track.x + track.w * (0 - lo).clamp(0, span) / span;
    let at = track.x + track.w * (value.clamp(lo, hi) - lo) / span;
    let (x0, x1) = (zero.min(at), zero.max(at));
    Rect::new(x0, track.y, (x1 - x0).max(i32::from(value != 0)), track.h)
}

/// One labelled bar: `label`, then the track, then the number.
fn labelled_bar(
    draw: &mut DrawList,
    (x, y, w): (i32, i32, i32),
    label: &str,
    (lo, hi): (i32, i32),
    v: i32,
) {
    draw.text(x, y, 1, ink_muted(), label);
    let track = Rect::new(x + BAR_AT * CELL_W, y + (CELL_H - BAR_H) / 2, w, BAR_H);
    draw.rect(track.inset(-1), theme::INK);
    let empty = mix(theme::LINEN, theme::INK, 0.15);
    if lo == 0 {
        // One-way: fills from the left.
        draw.meter(track, v as f32 / hi.max(1) as f32, theme::WODE, empty);
    } else {
        // Two-way: grows out from the zero line in the middle.
        draw.rect(track, empty);
        let color = if v < 0 { theme::MADDER } else { theme::WODE };
        draw.rect(bar_fill(track, lo, hi, v), color);
        let mid = track.x + track.w / 2;
        draw.rect(Rect::new(mid, track.y - 2, 1, track.h + 4), theme::INK);
    }
    let num = format!("{v:+}");
    draw.text(track.right() + 6, y, 1, theme::INK, &num);
}

/// Draw the panel in `r` (the army tray's whole box).
pub fn draw(draw: &mut DrawList, r: Rect, p: &ParleyPanel) {
    let inner = r.inset(8);
    if inner.w < 120 || inner.h < CELL_H * 3 {
        return;
    }
    let line = CELL_H + 2;
    let mut y = inner.y - 2;
    let head = format!("{}  -  {}", p.title, p.kind);
    draw.text_bold(inner.x, y, 1, theme::MADDER, &head);
    y += line + 2;
    if !p.met {
        draw.text(inner.x, y, 1, theme::INK, "Not yet met");
        let hint = "Walk a unit up to the green to meet them. Then you can trade and give gifts.";
        let chars = (inner.w / CELL_W).max(10) as usize;
        for l in wrap(hint, chars).iter().take(3) {
            y += line;
            draw.text(inner.x, y, 1, ink_muted(), l);
        }
        return;
    }
    // Two columns when there is room: standing on the left, market on the
    // right.
    let two = inner.w >= 420;
    let left_w = if two { inner.w * 11 / 20 } else { inner.w };
    let chars = (left_w / CELL_W).max(10) as usize;
    let top = y;
    draw.text(inner.x, y, 1, ink_muted(), "Counts you");
    let [r8, g8, b8] = p.stance_color;
    draw.text_bold(
        inner.x + BAR_AT * CELL_W,
        y,
        1,
        [r8, g8, b8, 255],
        &p.stance,
    );
    y += line;
    let bar_w = (left_w - BAR_AT * CELL_W - 5 * CELL_W).clamp(40, 160);
    labelled_bar(draw, (inner.x, y, bar_w), "Liking", (-100, 100), p.liking);
    y += line;
    labelled_bar(draw, (inner.x, y, bar_w), "Trust", (0, 100), p.trust);
    y += line;
    for reason in p.reasons.iter().take(2) {
        draw.text(inner.x, y, 1, theme::INK, &fit(reason, chars));
        y += line;
    }
    if two {
        let x = inner.x + left_w + 12;
        let col = Rect::new(x, top, inner.right() - x, inner.bottom() - top);
        let chars = (col.w / CELL_W).max(10) as usize;
        let mut cy = col.y;
        draw.text_bold(col.x, cy, 1, theme::WOAD, "Market");
        cy += line;
        for q in &p.quotes {
            for l in wrap(q, chars) {
                if cy + CELL_H > inner.bottom() {
                    break;
                }
                draw.text(col.x, cy, 1, theme::INK, &l);
                cy += line;
            }
        }
    } else {
        for q in p.quotes.iter().take(2) {
            if y + CELL_H > inner.bottom() {
                break;
            }
            draw.text(inner.x, y, 1, theme::INK, &fit(q, chars));
            y += line;
        }
    }
    if let Some(w) = &p.warning {
        let chars = (inner.w / CELL_W).max(10) as usize;
        let lines = wrap(w, chars);
        let h = lines.len() as i32 * line + 6;
        let band = Rect::new(inner.x - 4, inner.bottom() - h, inner.w + 8, h);
        draw.rect(band, mix(theme::LINEN, [255, 250, 230, 255], 0.45));
        draw.border(band, 1, theme::MADDER);
        for (i, l) in lines.iter().enumerate() {
            let at = band.y + 3 + i as i32 * line;
            draw.text_bold(band.x + 4, at, 1, theme::MADDER, l);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_grows_out_from_zero() {
        let t = Rect::new(10, 0, 200, 10);
        // Liking: zero is the middle.
        assert_eq!(bar_fill(t, -100, 100, 50), Rect::new(110, 0, 50, 10));
        assert_eq!(bar_fill(t, -100, 100, -50), Rect::new(60, 0, 50, 10));
        assert_eq!(bar_fill(t, -100, 100, 0).w, 0);
        // Trust: zero is the left edge.
        assert_eq!(bar_fill(t, 0, 100, 25), Rect::new(10, 0, 50, 10));
        // Out of range values stop at the ends.
        assert_eq!(bar_fill(t, 0, 100, 500).w, 200);
    }

    #[test]
    fn an_unmet_hamlet_draws_less_than_a_met_one() {
        let mut p = ParleyPanel {
            title: "Millbrook".into(),
            kind: "Village".into(),
            met: true,
            stance: "Wary".into(),
            reasons: vec!["You traded with us".into()],
            quotes: vec!["Buy: 100 Grub for 25 Marrow".into()],
            warning: Some("Attacking makes this hamlet Hostile".into()),
            ..ParleyPanel::default()
        };
        let area = Rect::new(0, 0, 600, 150);
        let mut a = DrawList::default();
        draw(&mut a, area, &p);
        p.met = false;
        let mut b = DrawList::default();
        draw(&mut b, area, &p);
        let (a, b) = (a.quads.len(), b.quads.len());
        assert!(a > b && b > 0, "{a} {b}");
    }
}
