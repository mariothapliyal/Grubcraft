//! The pictures of units and buildings: which cell of the portrait atlas
//! shows which name, and how one is framed. The atlas and its list are baked
//! from the models (`cargo run -p gc_artbake --release -- --portraits`). A
//! name the list lacks has no picture, and is shown by its first letter.

use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

use crate::draw::{Color, DrawList, Rect, text_width};
use crate::hud::rgb;
use crate::ui::theme;

/// The atlas's names, a line a cell, each followed by its model.
pub const LIST: &str = include_str!("../../../assets/portraits.txt");

/// The ground a picture stands on: dark enough for bone and crystal, light
/// enough for black cloth.
pub const PLATE: Color = [118, 104, 88, 255];
/// A picture as it is, and one on a button that can't be pressed.
pub const LIT: Color = [255, 255, 255, 255];
pub const DIMMED: Color = [200, 190, 175, 120];

static CELLS: LazyLock<HashMap<&'static str, u16>> = LazyLock::new(|| {
    (0..)
        .zip(LIST.lines())
        .filter_map(|(cell, line)| Some((line.split('\t').next()?, cell)))
        .collect()
});

/// The names of the cells an atlas has after those of [`LIST`]: the
/// villagers, whom only the revamp's art has pictures of.
static MORE: OnceLock<Vec<String>> = OnceLock::new();

/// The atlas in use has cells for `names` after those of [`LIST`]. Only the
/// first call counts.
pub fn has_more(names: Vec<String>) {
    let _ = MORE.set(names);
}

/// The cell that shows `name`, a unit, a building or a villager.
pub fn cell(name: &str) -> Option<u16> {
    CELLS.get(name).copied().or_else(|| {
        let at = MORE.get()?.iter().position(|n| n == name)?;
        u16::try_from(CELLS.len() + at).ok()
    })
}

/// The picture in `cell`, square and as large as `r` holds, in its middle.
pub fn picture(draw: &mut DrawList, r: Rect, cell: u16, tint: Color) {
    let side = r.w.min(r.h);
    let square = Rect::new(r.x + (r.w - side) / 2, r.y + (r.h - side) / 2, side, side);
    draw.portrait(square, cell, tint);
}

/// The picture in `cell` on its plate, which fills `r`.
pub fn plated(draw: &mut DrawList, r: Rect, cell: u16, tint: Color) {
    ground(draw, r);
    picture(draw, r, cell, tint);
    draw.inner(r, (r.w / 4).max(4) as u32, [0, 0, 0, 120]);
}

/// The light a picture stands in: dusk behind the shoulders, dark at the
/// feet.
fn ground(draw: &mut DrawList, r: Rect) {
    draw.fill(r, 2, 7, PLATE);
}

/// The picture in `cell` on its plate, filling `r`, in a thin frame of
/// colour `color`.
pub fn framed(draw: &mut DrawList, r: Rect, cell: u16, color: [u8; 3]) {
    ground(draw, r);
    picture(draw, r.inset(2), cell, LIT);
    draw.inner(r.inset(2), (r.w / 4).max(4) as u32, [0, 0, 0, 110]);
    draw.outline(r, 3, 2, theme::EDGE);
    draw.outline(r.inset(1), 2, 4, rgb(color));
}

/// `text` with its top left at (`x`, `y`), on a soft patch of `ground`, so
/// that it reads over a picture.
pub fn caption(
    draw: &mut DrawList,
    (x, y): (i32, i32),
    text: &str,
    ink: Color,
    [r, g, b, _]: Color,
) {
    let dark = |v: u8| v / 3;
    let patch = Rect::new(x - 1, y + 3, text_width(text, 1) + 2, 11);
    draw.shade(patch, 5, [dark(r), dark(g), dark(b), 235]);
    draw.text(x, y + 1, 1, [0, 0, 0, 200], text);
    draw.text(x, y, 1, ink, text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_of_the_list_is_one_name_and_one_cell() {
        assert!(LIST.lines().count() > 100);
        assert_eq!(CELLS.len(), LIST.lines().count(), "a name is listed twice");
        assert!(LIST.lines().count() <= crate::draw::PORTRAIT_CELLS as usize);
        for (n, line) in LIST.lines().enumerate() {
            let name = line.split('\t').next().unwrap();
            assert_eq!(cell(name), Some(n as u16), "{name}");
        }
        assert_eq!(cell("No Such Unit"), None);
    }

    #[test]
    fn a_picture_keeps_square_in_a_tall_frame() {
        let mut d = DrawList::default();
        picture(&mut d, Rect::new(10, 10, 40, 100), 3, LIT);
        assert_eq!(d.quads[0].size, [40, 40]);
        assert_eq!(d.quads[0].pos, [10, 40]);
    }
}
