//! The Siege's captions (docs/48-siege.md, "Presentation"): a large line, a
//! thin bronze rule and a line under it, lower left, with nothing behind
//! them.

use gc_ui::draw::{Color, DrawList, Rect, text_height, text_width, wrap};
use gc_ui::ui::theme;

fn faded(color: Color, alpha: f32) -> Color {
    let a = f32::from(color[3]) * alpha.clamp(0.0, 1.0);
    [color[0], color[1], color[2], a as u8]
}

/// Text over the bare picture: a dark copy a little down and right of it,
/// so it reads on snow as well as at night.
fn lit_text(draw: &mut DrawList, x: i32, y: i32, scale: i32, alpha: f32, color: Color, text: &str) {
    let under = faded(theme::INK, alpha * 0.9);
    let d = scale.max(1);
    draw.text(x + d, y + d, scale, under, text);
    draw.text(x + 1, y + 1, scale, under, text);
    draw.text(x, y, scale, faded(color, alpha), text);
}

/// Set `title` large, a thin bronze rule under it and `body` under that, at
/// the lower left with the body's foot at `foot`. `alpha` is the title's and
/// the body's, `dx` slides both sideways.
pub fn caption(
    draw: &mut DrawList,
    screen: (i32, i32),
    foot: i32,
    title: &str,
    body: &str,
    alpha: (f32, f32),
    dx: i32,
) {
    let left = (screen.0 / 20).max(16);
    let room = (screen.0 * 3 / 5).max(240);
    // A long title steps down a size rather than run off the screen.
    let big = if text_width(title, 4) <= screen.0 - 2 * left {
        4
    } else {
        3
    };
    let lines = wrap(body, 2, room);
    let body_h = text_height(2) * lines.len() as i32;
    let (gap, rule) = (8, 2);
    let top = foot - body_h - gap - rule - gap - text_height(big);
    let x = left + dx;
    lit_text(draw, x, top, big, alpha.0, theme::LINEN_HI, title);
    let width = text_width(title, big).max(220);
    let y = top + text_height(big) + gap;
    draw.rect(
        Rect::new(x + 1, y + 1, width, rule),
        faded(theme::INK, alpha.0 * 0.8),
    );
    draw.rect(Rect::new(x, y, width, rule), faded(theme::WELD, alpha.0));
    let mut y = y + rule + gap;
    for line in &lines {
        lit_text(draw, x, y, 2, alpha.1, theme::LINEN, line);
        y += text_height(2);
    }
}
