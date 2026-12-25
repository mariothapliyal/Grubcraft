//! What the interface is made of: dark leather and iron, worn bronze frames,
//! soft shadows and light. Each call is one quad, drawn by the UI pass from
//! `assets/ui-*` (baked by `assets-src/ui/bake_ui.py`) or by arithmetic.
//! The other half of the codes is `crates/gc_render/src/ui_text/skin.rs`.
//! Docs: docs/08-ui-ux.md#visual-style.

use crate::draw::{Color, DrawList, Quad, Rect, SOLID};

/// A look quad's code is `parameter << 21 | FIRST + kind`, in the numbers
/// no character has.
const FIRST: u32 = 0x0011_0000;
const FILL: u32 = 0;
const OUTLINE: u32 = 1;
const SHADE: u32 = 2;
const INNER: u32 = 3;
const FADE: u32 = 4;
const STUFF: u32 = 5;
const FRAME: u32 = 6;
const SPRITE: u32 = 7;
const ICON: u32 = 8;
const ARC: u32 = 9;

/// The skin's parts, in the order of `assets/ui-skin.txt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The great frame of a panel, its corners plated.
    Panel,
    /// A light frame: tooltips, cards, small boxes.
    Tip,
    Button,
    ButtonHot,
    /// A command button's sunk frame in iron, bronze and gold.
    Slot,
    SlotHot,
    SlotGold,
    Map,
    /// The game's name, 640 by 130.
    Wordmark,
    EmberCrest,
    BroodCrest,
    ChoirCrest,
    ConcordCrest,
}

impl Part {
    /// A faction's emblem on a round shield.
    pub fn crest(f: gc_data::Faction) -> Part {
        match f {
            gc_data::Faction::EmberClans => Part::EmberCrest,
            gc_data::Faction::Brood => Part::BroodCrest,
            gc_data::Faction::Choir => Part::ChoirCrest,
            gc_data::Faction::CarrionConcord => Part::ConcordCrest,
        }
    }
}

/// Which way a [`DrawList::fade`] goes from its colour to nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fade {
    /// Full at the left, gone at the right.
    Right,
    Left,
    Down,
    Up,
}

/// White: a part as it was baked.
pub const PLAIN: Color = [255; 4];

impl Quad {
    /// What a look quad draws, one of the kinds above.
    fn kind(&self) -> Option<u32> {
        (self.glyph & 0x001f_ffff)
            .checked_sub(FIRST)
            .filter(|&k| k <= ARC)
    }

    /// Whether this is a shadow, a glow or a wash of light: it has no edge
    /// and may reach outside what it belongs to.
    pub fn is_soft(&self) -> bool {
        matches!(self.kind(), Some(SHADE | FADE | INNER | ARC))
    }

    /// Whether this is a shadow laid under words over a picture.
    #[cfg(test)]
    pub fn is_patch(&self) -> bool {
        self.kind() == Some(SHADE)
    }

    /// Whether this is a filled shape that hides what is under it.
    pub fn is_filled(&self) -> bool {
        let shape = self.glyph == SOLID || matches!(self.kind(), Some(FILL | STUFF));
        shape && self.color[3] > 200
    }
}

impl DrawList {
    fn look(&mut self, r: Rect, kind: u32, param: u32, color: Color) {
        // Off the left or top edge, the quad is cut and what it shows moves
        // in: only shadows and fills are ever drawn there.
        let (x, y) = (r.x.max(0), r.y.max(0));
        let r = Rect::new(x, y, r.right() - x, r.bottom() - y);
        self.quad(r, param << 21 | (FIRST + kind), color);
    }

    /// `r` filled, its corners rounded by `radius` (to 31), getting darker
    /// towards the bottom by `shade` (0 to 7).
    pub fn fill(&mut self, r: Rect, radius: u32, shade: u32, color: Color) {
        self.look(r, FILL, radius.min(31) | shade.min(7) << 5, color);
    }

    /// [`DrawList::fill`] with a lit band along the top, as on enamel.
    pub fn gloss(&mut self, r: Rect, radius: u32, color: Color) {
        self.look(r, FILL, radius.min(31) | 3 << 5 | 1 << 8, color);
    }

    /// A rounded outline just inside `r`, `halves` half pixels thick.
    pub fn outline(&mut self, r: Rect, radius: u32, halves: u32, color: Color) {
        self.look(r, OUTLINE, radius.min(31) | halves.min(15) << 5, color);
    }

    /// A soft shadow (or, in a bright colour, a glow) round `r`, gone
    /// `blur` pixels outside it.
    pub fn shade(&mut self, r: Rect, blur: i32, color: Color) {
        self.look(r.inset(-blur), SHADE, blur as u32, color);
    }

    /// `color` at the edges of `r`, gone `depth` pixels in.
    pub fn inner(&mut self, r: Rect, depth: u32, color: Color) {
        self.look(r, INNER, depth.clamp(1, 2047), color);
    }

    /// A glowing crescent on the circle inside the square `r`, its middle
    /// `turn` radians clockwise from the top.
    pub fn arc(&mut self, r: Rect, turn: f32, color: Color) {
        let part = (turn / std::f32::consts::TAU).rem_euclid(1.0) * 1024.0;
        self.look(r, ARC, part.round() as u32 % 1024, color);
    }

    pub fn fade(&mut self, r: Rect, way: Fade, color: Color) {
        self.look(r, FADE, way as u32, color);
    }

    /// `r` in dark leather of about `color`.
    pub fn leather(&mut self, r: Rect, radius: u32, color: Color) {
        self.look(r, STUFF, radius.min(31) << 1, color);
    }

    /// `r` in rough iron of about `color`.
    pub fn iron(&mut self, r: Rect, radius: u32, color: Color) {
        self.look(r, STUFF, radius.min(31) << 1 | 1, color);
    }

    /// A frame round `r`, its corners whole and its sides as long as they
    /// need to be. Nothing is drawn inside it but the shadow it throws.
    pub fn frame(&mut self, r: Rect, part: Part, tint: Color) {
        self.look(r, FRAME, part as u32, tint);
    }

    /// A part drawn whole, stretched to `r`.
    pub fn sprite(&mut self, r: Rect, part: Part, tint: Color) {
        self.look(r, SPRITE, part as u32, tint);
    }

    pub(crate) fn icon_cell(&mut self, r: Rect, cell: u32, color: Color) {
        self.look(r, ICON, cell, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_are_in_the_files_order() {
        let file = include_str!("../../../assets/ui-skin.txt");
        let last = Part::ConcordCrest;
        assert_eq!(file.lines().count(), last as usize + 1);
        for (n, part) in [
            (0, Part::Panel),
            (6, Part::SlotGold),
            (8, Part::Wordmark),
            (12, last),
        ] {
            let name = file.lines().nth(n).unwrap().split('\t').next().unwrap();
            assert_eq!(name, format!("{part:?}"));
            assert_eq!(part as usize, n);
        }
    }

    #[test]
    fn a_look_quad_is_no_character_and_is_cut_at_the_screens_edge() {
        let mut d = DrawList::default();
        d.shade(Rect::new(2, 2, 40, 40), 10, [0, 0, 0, 200]);
        d.frame(Rect::new(10, 10, 80, 80), Part::Tip, PLAIN);
        assert_eq!((d.quads[0].pos, d.quads[0].size), ([0, 0], [52, 52]));
        d.arc(Rect::new(9, 9, 90, 90), -std::f32::consts::FRAC_PI_2, PLAIN);
        assert_eq!(d.quads[2].glyph >> 21, 768, "a quarter turn to the left");
        assert!(d.quads.iter().all(|q| q.ch().is_none()));
    }
}
