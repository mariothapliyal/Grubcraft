//! A flat list of coloured rectangles, glyphs and pictures, in UI pixels,
//! and the measures of the text they spell.

use crate::keys::fill;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use gc_type::{Face, GlyphCode, STEP};

pub use gc_type::typable;

/// Height of a line of body text, and of the rows the interface is laid out
/// in.
pub const LINE_H: i32 = 16;
/// UI pixels to the em at text scale 1; larger scales are titles.
const BODY_PX: u8 = 15;
/// Titles are this many UI pixels to the em for each step of text scale.
const TITLE_PX: u8 = 15;
/// Pen steps to a UI pixel.
const STEPS: i32 = (1.0 / STEP) as i32;
/// Most quads one frame of UI may use; the rest are dropped.
pub const MAX_QUADS: usize = 8192;
/// Marks a quad as a solid rectangle rather than a glyph.
pub const SOLID: u32 = u32::MAX;
/// Marks a quad that shows the live picture ([`MapPicture`]). It and the
/// portrait codes hold character numbers no character has, so no glyph
/// packs to them.
pub const LIVE_PICTURE: u32 = 0x001F_FFFF;
/// A quad showing cell `n` of the portrait atlas is `PORTRAIT + n`.
pub const PORTRAIT: u32 = 0x001F_0000;
/// Part `n` of the live picture, cut into [`PARTS`] by [`PARTS`], is
/// `LIVE_PART + n`, row by row.
pub const LIVE_PART: u32 = 0x001F_FF00;
pub const PARTS: u32 = 4;
/// Cells the portrait atlas can be numbered up to.
pub const PORTRAIT_CELLS: u32 = LIVE_PART - PORTRAIT;
/// The side of a [`MapPicture`], in pixels.
pub const PICTURE_SIDE: u32 = 512;

/// A square picture made on the CPU (the minimap, a map's preview): straight
/// RGBA, sRGB, [`PICTURE_SIDE`] a side, row by row from the north. `id`
/// changes whenever the pixels do, so the renderer knows to take them again.
#[derive(Clone, Debug)]
pub struct MapPicture {
    pub id: u64,
    pub rgba: Arc<[u8]>,
}

impl MapPicture {
    pub fn new(rgba: Vec<u8>) -> MapPicture {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        debug_assert_eq!(rgba.len(), (PICTURE_SIDE * PICTURE_SIDE * 4) as usize);
        MapPicture {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            rgba: rgba.into(),
        }
    }

    /// A picture of one colour.
    pub fn plain(color: Color) -> MapPicture {
        MapPicture::new(color.repeat((PICTURE_SIDE * PICTURE_SIDE) as usize))
    }
}

pub type Color = [u8; 4];

/// One drawable thing. Same layout the renderer's UI pass reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quad {
    /// Top-left corner, in UI pixels.
    pub pos: [u16; 2],
    /// Size in UI pixels.
    pub size: [u16; 2],
    /// A packed [`GlyphCode`], or [`SOLID`].
    pub glyph: u32,
    pub color: Color,
}

impl Quad {
    /// The character this quad draws; `None` for a rectangle.
    pub fn ch(&self) -> Option<char> {
        GlyphCode::unpack(self.glyph).map(|g| g.ch)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }

    pub fn inset(&self, d: i32) -> Rect {
        Rect::new(
            self.x + d,
            self.y + d,
            (self.w - 2 * d).max(0),
            (self.h - 2 * d).max(0),
        )
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    /// The part of `self` inside `other`, if any.
    pub fn intersect(&self, other: Rect) -> Option<Rect> {
        let (x0, y0) = (self.x.max(other.x), self.y.max(other.y));
        let (x1, y1) = (
            self.right().min(other.right()),
            self.bottom().min(other.bottom()),
        );
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }

    /// Split off `w` pixels from the left: `(left, rest)`.
    pub fn split_left(&self, w: i32) -> (Rect, Rect) {
        let w = w.clamp(0, self.w);
        (
            Rect::new(self.x, self.y, w, self.h),
            Rect::new(self.x + w, self.y, self.w - w, self.h),
        )
    }
}

/// The face and size of text at integer `scale`: body text at 1, and titles
/// in the display face above it.
pub fn face_of(scale: i32) -> (Face, u8) {
    if scale <= 1 {
        (Face::Body, BODY_PX)
    } else {
        (Face::Title, TITLE_PX.saturating_mul(scale.min(8) as u8))
    }
}

/// The pen's movement for one character, in eighths of a UI pixel.
fn steps(ch: char, scale: i32) -> i32 {
    let (face, size) = face_of(scale);
    gc_type::advance(face, size, ch)
}

fn steps_of(text: &str, scale: i32) -> i32 {
    let (face, size) = face_of(scale);
    gc_type::width(face, size, text)
}

/// Width in pixels of `text` at integer text `scale`, rounded up.
pub fn text_width(text: &str, scale: i32) -> i32 {
    let text = &fill(text);
    (steps_of(text, scale) + STEPS - 1) / STEPS
}

pub fn text_height(scale: i32) -> i32 {
    LINE_H * scale
}

/// `text` cut to at most `width` pixels at `scale`, ending in `..` if cut.
pub fn fit(text: &str, scale: i32, width: i32) -> String {
    let text = &*fill(text);
    let room = width.max(0).saturating_mul(STEPS);
    if steps_of(text, scale) <= room {
        return text.to_string();
    }
    let dot = steps('.', scale);
    if 2 * dot > room {
        return ".".repeat((room / dot.max(1)) as usize);
    }
    let mut used = 2 * dot;
    let mut cut = 0;
    for (at, ch) in text.char_indices() {
        used += steps(ch, scale);
        if used > room {
            break;
        }
        cut = at + ch.len_utf8();
    }
    format!("{}..", text[..cut].trim_end())
}

/// The longest end of `text` that is at most `width` pixels at `scale`, for
/// a line being typed: the caret's end must show.
pub fn tail(text: &str, scale: i32, width: i32) -> &str {
    let room = width.max(0).saturating_mul(STEPS);
    let mut used = 0;
    let mut start = text.len();
    for (at, ch) in text.char_indices().rev() {
        used += steps(ch, scale);
        if used > room {
            break;
        }
        start = at;
    }
    &text[start..]
}

/// `text` broken into lines of at most `width` pixels at `scale`, at spaces
/// where it can (a word longer than a line is cut).
pub fn wrap(text: &str, scale: i32, width: i32) -> Vec<String> {
    let text = &*fill(text);
    let room = width.max(0).saturating_mul(STEPS);
    let space = steps(' ', scale);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0;
    for word in text.split_whitespace() {
        let mut word = word;
        loop {
            let gap = if line.is_empty() { 0 } else { space };
            let need = steps_of(word, scale);
            if used + gap + need <= room {
                if gap > 0 {
                    line.push(' ');
                }
                line.push_str(word);
                used += gap + need;
                break;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                used = 0;
                continue;
            }
            // A word wider than the line: cut it, taking at least one
            // character so the loop ends.
            let mut taken = 0;
            let cut = word
                .char_indices()
                .find(|&(at, ch)| {
                    taken += steps(ch, scale);
                    at > 0 && taken > room
                })
                .map_or(word.len(), |(at, _)| at);
            lines.push(word[..cut].to_string());
            word = &word[cut..];
            if word.is_empty() {
                break;
            }
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

#[derive(Default)]
pub struct DrawList {
    pub quads: Vec<Quad>,
    /// The live picture this frame's [`LIVE_PICTURE`] quads show.
    pub live: Option<MapPicture>,
    /// Quads this frame had no room for.
    pub dropped: usize,
}

fn clamp16(v: i32) -> u16 {
    v.clamp(0, i32::from(u16::MAX)) as u16
}

impl DrawList {
    pub fn clear(&mut self) {
        self.quads.clear();
        self.live = None;
        self.dropped = 0;
    }

    fn push(&mut self, q: Quad) {
        if self.quads.len() < MAX_QUADS {
            self.quads.push(q);
        } else {
            self.dropped += 1;
        }
    }

    /// The live picture filling `r`. One picture a frame: the last one
    /// drawn is what every live quad shows.
    pub fn picture(&mut self, r: Rect, picture: &MapPicture) {
        self.show(picture);
        self.image(r, LIVE_PICTURE, [255; 4]);
    }

    /// Part `part` of a live picture made of [`PARTS`] by [`PARTS`]
    /// smaller ones, filling `r`.
    pub fn picture_part(&mut self, r: Rect, picture: &MapPicture, part: u32) {
        self.show(picture);
        self.image(r, LIVE_PART + part.min(PARTS * PARTS - 1), [255; 4]);
    }

    fn show(&mut self, picture: &MapPicture) {
        if self.live.as_ref().is_none_or(|p| p.id != picture.id) {
            self.live = Some(picture.clone());
        }
    }

    /// Cell `cell` of the portrait atlas filling `r`, tinted by `tint`
    /// (white for as it is).
    pub fn portrait(&mut self, r: Rect, cell: u16, tint: Color) {
        self.image(r, PORTRAIT + u32::from(cell), tint);
    }

    /// A picture quad. One that starts off the left or top edge is left
    /// out: its picture would be stretched into what shows.
    fn image(&mut self, r: Rect, code: u32, color: Color) {
        if r.w <= 0 || r.h <= 0 || r.x < 0 || r.y < 0 || color[3] == 0 {
            return;
        }
        self.push(Quad {
            pos: [clamp16(r.x), clamp16(r.y)],
            size: [clamp16(r.w), clamp16(r.h)],
            glyph: code,
            color,
        });
    }

    pub fn rect(&mut self, r: Rect, color: Color) {
        if r.w <= 0 || r.h <= 0 || color[3] == 0 {
            return;
        }
        // Off-screen to the left or top is clipped by clamping the origin.
        let (x, y) = (r.x.max(0), r.y.max(0));
        let (w, h) = (r.w - (x - r.x), r.h - (y - r.y));
        if w <= 0 || h <= 0 {
            return;
        }
        self.push(Quad {
            pos: [clamp16(x), clamp16(y)],
            size: [clamp16(w), clamp16(h)],
            glyph: SOLID,
            color,
        });
    }

    /// An outline `t` pixels thick just inside `r`.
    pub fn border(&mut self, r: Rect, t: i32, color: Color) {
        self.rect(Rect::new(r.x, r.y, r.w, t), color);
        self.rect(Rect::new(r.x, r.bottom() - t, r.w, t), color);
        self.rect(Rect::new(r.x, r.y + t, t, r.h - 2 * t), color);
        self.rect(Rect::new(r.right() - t, r.y + t, t, r.h - 2 * t), color);
    }

    /// Text with its line's top-left at `(x, y)`. Characters the face lacks
    /// show as `?`.
    pub fn text(&mut self, x: i32, y: i32, scale: i32, color: Color, text: &str) {
        self.text_from(x.saturating_mul(STEPS), y, scale, color, text);
    }

    /// [`DrawList::text`] with the pen given in eighths of a pixel.
    fn text_from(&mut self, mut pen: i32, y: i32, scale: i32, color: Color, text: &str) {
        let text = &*fill(text);
        let (face, size) = face_of(scale);
        let height = clamp16(text_height(scale));
        for (ch, steps) in gc_type::set(face, size, text) {
            let at = pen;
            pen = pen.saturating_add(steps);
            if ch.is_whitespace() || at < 0 || y < 0 {
                continue;
            }
            let code = GlyphCode {
                face,
                size,
                ch,
                eighth: (at % STEPS) as u8,
            };
            // The quad is the room the glyph takes, so neighbours meet and
            // never overlap.
            let left = at / STEPS;
            self.push(Quad {
                pos: [clamp16(left), clamp16(y)],
                size: [clamp16(pen / STEPS - left), height],
                glyph: code.pack(),
                color,
            });
        }
    }

    /// A horizontal meter: `track` in `empty`, with `frac` (0 to 1) of it
    /// filled in `color`. A little is always visible when `frac` is above 0.
    pub fn meter(&mut self, track: Rect, frac: f32, color: Color, empty: Color) {
        self.rect(track, empty);
        let w = (track.w as f32 * frac.clamp(0.0, 1.0)).round() as i32;
        let w = if frac > 0.0 { w.max(1) } else { 0 };
        self.rect(Rect::new(track.x, track.y, w, track.h), color);
    }

    /// Text centred in `r`.
    pub fn text_centered(&mut self, r: Rect, scale: i32, color: Color, text: &str) {
        let x = r.x + (r.w - text_width(text, scale)) / 2;
        let y = r.y + (r.h - text_height(scale)) / 2;
        self.text(x, y, scale, color, text);
    }
}

/// `a` blended towards `b` by `t` (0 is `a`, 1 is `b`), alpha kept from `a`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let ch = |i: usize| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8;
    [ch(0), ch(1), ch(2), a[3]]
}

/// Length and gap of a stitch, in pixels.
const STITCH: i32 = 6;
const STITCH_GAP: i32 = 3;

impl DrawList {
    /// A row of embroidery stitches `t` pixels thick just inside `r`: dashes
    /// in madder, woad, weld and wode wool in turn, as along the Bayeux
    /// tapestry's borders.
    pub fn stitched_border(&mut self, r: Rect, t: i32) {
        use crate::ui::theme;
        let dyes = [theme::MADDER, theme::WOAD, theme::WELD, theme::WODE];
        let mut n = 0usize;
        let mut run = |d: &mut DrawList, x: i32, y: i32, len: i32, horizontal: bool| {
            let mut at = 0;
            while at < len {
                let l = STITCH.min(len - at);
                let rect = if horizontal {
                    Rect::new(x + at, y, l, t)
                } else {
                    Rect::new(x, y + at, t, l)
                };
                d.rect(rect, dyes[n % dyes.len()]);
                n += 1;
                at += STITCH + STITCH_GAP;
            }
        };
        run(self, r.x, r.y, r.w, true);
        run(self, r.x, r.y + t, r.h - 2 * t, false);
        run(self, r.x, r.bottom() - t, r.w, true);
        run(self, r.right() - t, r.y + t, r.h - 2 * t, false);
    }

    /// One horizontal row of stitches `t` thick from `x` across `len`.
    pub fn stitch_row(&mut self, x: i32, y: i32, len: i32, t: i32) {
        use crate::ui::theme;
        let dyes = [theme::MADDER, theme::WOAD, theme::WELD, theme::WODE];
        let (mut at, mut n) = (0, 0usize);
        while at < len {
            let l = STITCH.min(len - at);
            self.rect(Rect::new(x + at, y, l, t), dyes[n % dyes.len()]);
            n += 1;
            at += STITCH + STITCH_GAP;
        }
    }

    /// A linen cloth panel: `fill`, a dark ink outline and a stitched strip
    /// just inside it. Returns the room left for content.
    pub fn cloth(&mut self, r: Rect, fill: Color) -> Rect {
        use crate::ui::theme;
        self.rect(r, fill);
        self.border(r, 2, theme::INK);
        self.stitched_border(r.inset(4), 2);
        r.inset(9)
    }

    /// A flat button or card: `fill` with an ink outline `t` thick.
    pub fn boxed(&mut self, r: Rect, fill: Color, t: i32) {
        self.rect(r, fill);
        self.border(r, t, crate::ui::theme::INK);
    }

    /// Text drawn twice, three eighths of a pixel apart, so it reads as
    /// heavier without smearing.
    pub fn text_bold(&mut self, x: i32, y: i32, scale: i32, color: Color, text: &str) {
        self.text(x, y, scale, color, text);
        self.text_from(x.saturating_mul(STEPS) + 3, y, scale, color, text);
    }

    /// A hard drop shadow under `r`, offset down and right by `d`.
    pub fn shadow(&mut self, r: Rect, d: i32) {
        self.rect(Rect::new(r.x + d, r.y + d, r.w, r.h), [20, 12, 6, 90]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersecting_keeps_the_overlap_and_nothing_else() {
        let r = Rect::new(0, 0, 10, 10);
        assert_eq!(
            r.intersect(Rect::new(5, 4, 10, 10)),
            Some(Rect::new(5, 4, 5, 6))
        );
        assert_eq!(
            r.intersect(Rect::new(2, 2, 3, 3)),
            Some(Rect::new(2, 2, 3, 3))
        );
        // Touching edges share no pixels.
        assert_eq!(r.intersect(Rect::new(10, 0, 5, 5)), None);
        assert_eq!(r.intersect(Rect::new(-9, -9, 5, 5)), None);
    }

    #[test]
    fn text_makes_one_quad_per_visible_glyph() {
        let mut d = DrawList::default();
        d.text(10, 20, 2, [255; 4], "a b");
        assert_eq!(d.quads.len(), 2);
        assert_eq!(d.quads[0].ch(), Some('a'));
        assert_eq!(d.quads[0].pos, [10, 20]);
        assert_eq!(d.quads[0].size[1], 32);
        // The last quad ends where the measured text does, or just short.
        let end = i32::from(d.quads[1].pos[0] + d.quads[1].size[0]);
        assert!((10 + text_width("a b", 2) - end) <= 1 && end <= 10 + text_width("a b", 2));
    }

    #[test]
    fn a_character_the_face_lacks_becomes_a_question_mark() {
        let mut d = DrawList::default();
        d.text(0, 0, 1, [255; 4], "\u{e9}\u{4e2d}");
        assert_eq!(d.quads[0].ch(), Some('\u{e9}'));
        assert_eq!(d.quads[1].ch(), Some('?'));
    }

    #[test]
    fn wrap_stays_inside_its_width() {
        let text = "A forward hall at a far seep or vein: a Grub and Marrow drop-off. \
                    Supercalifragilisticexpialidocious, Jos\u{e9}. WWWWWWWWWWWWWWWWWWWWWWWW";
        for scale in [1, 2] {
            for width in [30, 57, 120, 233, 1000] {
                let lines = wrap(text, scale, width);
                for line in &lines {
                    assert!(text_width(line, scale) <= width, "{line:?} in {width}");
                }
                let letters = |s: &str| s.split_whitespace().collect::<String>();
                assert_eq!(letters(&lines.concat()), letters(text));
            }
        }
        assert_eq!(wrap("", 1, 80), vec![String::new()]);
    }

    #[test]
    fn rect_clips_at_the_top_left() {
        let mut d = DrawList::default();
        d.rect(Rect::new(-5, -5, 20, 20), [1, 2, 3, 255]);
        assert_eq!(d.quads[0].pos, [0, 0]);
        assert_eq!(d.quads[0].size, [15, 15]);
        d.rect(Rect::new(-30, 0, 20, 20), [1, 2, 3, 255]);
        assert_eq!(d.quads.len(), 1);
    }

    #[test]
    fn fit_shortens_with_dots_and_cuts_only_between_characters() {
        assert_eq!(fit("short", 1, 100), "short");
        let cut = fit("a very long player name", 1, 70);
        assert!(cut.ends_with("..") && text_width(&cut, 1) <= 70, "{cut:?}");
        let name = "J\u{f3}s\u{e9} \u{141}\u{f3}d\u{17a} \u{2014} \u{e9}\u{e9}\u{e9}";
        for width in 0..160 {
            let cut = fit(name, 1, width);
            assert!(text_width(&cut, 1) <= width, "{cut:?} in {width}");
            assert!(name.starts_with(cut.trim_end_matches('.')) || cut == name);
        }
    }

    #[test]
    fn a_stitched_border_cycles_the_four_dyes_inside_its_rect() {
        use crate::ui::theme;
        let r = Rect::new(10, 10, 100, 40);
        let mut d = DrawList::default();
        d.stitched_border(r, 2);
        assert!(d.quads.len() > 20);
        let colours: std::collections::HashSet<Color> = d.quads.iter().map(|q| q.color).collect();
        for dye in [theme::MADDER, theme::WOAD, theme::WELD, theme::WODE] {
            assert!(colours.contains(&dye));
        }
        for q in &d.quads {
            let q = Rect::new(
                i32::from(q.pos[0]),
                i32::from(q.pos[1]),
                i32::from(q.size[0]),
                i32::from(q.size[1]),
            );
            assert_eq!(q.intersect(r), Some(q));
        }
    }

    #[test]
    fn cloth_returns_the_room_inside_its_stitching() {
        let r = Rect::new(0, 0, 100, 50);
        let mut d = DrawList::default();
        assert_eq!(d.cloth(r, [1; 4]), r.inset(9));
        assert_eq!(
            mix([0, 0, 0, 255], [100, 200, 50, 0], 0.5),
            [50, 100, 25, 255]
        );
    }

    #[test]
    fn quad_count_is_capped() {
        let mut d = DrawList::default();
        for _ in 0..MAX_QUADS + 10 {
            d.rect(Rect::new(0, 0, 1, 1), [1; 4]);
        }
        assert_eq!(d.quads.len(), MAX_QUADS);
        assert_eq!(d.dropped, 10);
        d.clear();
        assert_eq!(d.dropped, 0);
    }

    #[test]
    fn picture_codes_are_no_glyph_and_no_rectangle() {
        for code in [
            LIVE_PICTURE,
            LIVE_PART,
            LIVE_PART + PARTS * PARTS - 1,
            PORTRAIT,
            PORTRAIT + PORTRAIT_CELLS - 1,
        ] {
            assert!(GlyphCode::unpack(code).is_none() && code != SOLID);
        }
        let mut d = DrawList::default();
        let p = MapPicture::plain([1, 2, 3, 255]);
        d.picture(Rect::new(4, 4, 100, 100), &p);
        d.portrait(Rect::new(-1, 4, 10, 10), 3, [255; 4]);
        assert_eq!(d.quads.len(), 1);
        assert_eq!(d.live.map(|l| l.id), Some(p.id));
    }
}
