//! The interface's two typefaces, both under the SIL Open Font License (the
//! texts are beside the files in `fonts/`): Grenze 700 for titles, Fira Sans
//! Condensed 500 for everything else. `gc_ui` measures with them and
//! `gc_render` draws with them, so what is laid out is what appears.
//!
//! The files are cut down by `scripts/subset_fonts.py`, which also makes the
//! digits tabular. Kerning is left out, so a line's width is the sum of its
//! characters'.

use std::collections::HashMap;
use std::sync::OnceLock;

use ab_glyph_rasterizer::{Point, Rasterizer, point};
use ttf_parser::{GlyphId, OutlineBuilder};

static GRENZE: &[u8] = include_bytes!("../fonts/grenze-700.ttf");
static FIRA: &[u8] = include_bytes!("../fonts/fira-sans-condensed-500.ttf");

/// Advances and pen positions come in steps of this much of a pixel, so they
/// add up exactly and fit in a [`GlyphCode`].
pub const STEP: f32 = 0.125;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// Grenze 700, for titles.
    Title,
    /// Fira Sans Condensed 500, for everything else.
    Body,
}

struct Font {
    face: ttf_parser::Face<'static>,
    /// Character to glyph and advance in font units.
    chars: HashMap<char, (GlyphId, u16)>,
}

impl Font {
    fn parse(data: &'static [u8]) -> Option<Font> {
        let face = ttf_parser::Face::parse(data, 0).ok()?;
        let mut chars = HashMap::new();
        for table in face.tables().cmap?.subtables {
            if !table.is_unicode() {
                continue;
            }
            table.codepoints(|code| {
                if let Some(ch) = char::from_u32(code)
                    && let Some(glyph) = table.glyph_index(code)
                    && let Some(advance) = face.glyph_hor_advance(glyph)
                {
                    chars.insert(ch, (glyph, advance));
                }
            });
        }
        Some(Font { face, chars })
    }

    /// The glyph for `ch`, or for `?` when the face has none.
    fn glyph(&self, ch: char) -> Option<(GlyphId, u16)> {
        self.chars
            .get(&ch)
            .or_else(|| self.chars.get(&'?'))
            .copied()
    }

    /// Pixels per font unit at `size_px` to the em.
    fn scale(&self, size_px: f32) -> f32 {
        size_px / f32::from(self.face.units_per_em())
    }
}

/// The parsed face. `None` only if the built-in file is broken, which the
/// tests rule out; text is then left undrawn rather than crash the game.
fn font(face: Face) -> Option<&'static Font> {
    static FONTS: [OnceLock<Option<Font>>; 2] = [OnceLock::new(), OnceLock::new()];
    let (slot, data) = match face {
        Face::Title => (0, GRENZE),
        Face::Body => (1, FIRA),
    };
    FONTS[slot].get_or_init(|| Font::parse(data)).as_ref()
}

/// Whether the face can draw `ch`.
pub fn has(face: Face, ch: char) -> bool {
    font(face).is_some_and(|f| f.chars.contains_key(&ch))
}

/// Whether a typed or pasted character may go into a name, an address or a
/// chat line: one the body face can show.
pub fn typable(ch: char) -> bool {
    // The soft hyphen is in the face but means "nothing here".
    !ch.is_control() && ch != '\u{ad}' && has(Face::Body, ch)
}

/// How far the pen moves for `ch` at `size_px` to the em, to the nearest
/// [`STEP`]. A character the face lacks takes the room of its `?`.
pub fn advance(face: Face, size_px: f32, ch: char) -> f32 {
    font(face)
        .and_then(|f| Some((f.glyph(ch)?.1, f.scale(size_px))))
        .map_or(0.0, |(units, scale)| {
            (f32::from(units) * scale / STEP).round() * STEP
        })
}

/// The width of a line of text: its characters' advances, added.
pub fn width(face: Face, size_px: f32, text: &str) -> f32 {
    text.chars().map(|c| advance(face, size_px, c)).sum()
}

/// From the baseline up to the top of the tallest characters.
pub fn ascent(face: Face, size_px: f32) -> f32 {
    font(face).map_or(size_px, |f| f32::from(f.face.ascender()) * f.scale(size_px))
}

/// The line the interface gives text of this size: the rows it was designed
/// with are 16 pixels for 15-pixel body text and 32 for a 30-pixel title,
/// which is tighter than the faces' own spacing.
pub fn line_height(face: Face, size_px: f32) -> f32 {
    let ratio = match face {
        Face::Title => 32.0 / 30.0,
        Face::Body => 16.0 / 15.0,
    };
    (size_px * ratio).round()
}

/// Where the baseline lies below the top of a line: capitals sit centred in
/// it, which is what centres a label in its button.
pub fn baseline(face: Face, size_px: f32) -> f32 {
    let cap = font(face).map_or(size_px * 0.65, |f| {
        let units = f.face.capital_height().unwrap_or(650);
        f32::from(units) * f.scale(size_px)
    });
    (line_height(face, size_px) + cap) * 0.5
}

/// One glyph's pixels.
pub struct Bitmap {
    /// Of the top-left pixel, from the pen on the baseline; `y` down.
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    /// How much of each pixel the glyph covers, row by row from the top.
    pub coverage: Vec<u8>,
}

/// Draw `ch` at `px` pixels to the em, `shift` of a pixel to the right of the
/// pen. `None` for a character with no ink, such as a space.
pub fn rasterize(face: Face, ch: char, px: f32, shift: f32) -> Option<Bitmap> {
    let f = font(face)?;
    let (glyph, _) = f.glyph(ch)?;
    let bounds = f.face.glyph_bounding_box(glyph)?;
    let scale = f.scale(px);
    let left = (f32::from(bounds.x_min) * scale + shift).floor();
    let right = (f32::from(bounds.x_max) * scale + shift).ceil();
    let top = (-f32::from(bounds.y_max) * scale).floor();
    let bottom = (-f32::from(bounds.y_min) * scale).ceil();
    let (width, height) = ((right - left) as usize, (bottom - top) as usize);
    if width == 0 || height == 0 {
        return None;
    }
    let mut pen = Pen {
        raster: Rasterizer::new(width, height),
        scale,
        x: shift - left,
        y: -top,
        start: point(0.0, 0.0),
        at: point(0.0, 0.0),
    };
    f.face.outline_glyph(glyph, &mut pen)?;
    let mut coverage = vec![0; width * height];
    pen.raster.for_each_pixel(|i, a| {
        if let Some(out) = coverage.get_mut(i) {
            *out = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    });
    Some(Bitmap {
        left: left as i32,
        top: top as i32,
        width: width as u32,
        height: height as u32,
        coverage,
    })
}

/// Turns a glyph's outline, `y` up in font units, into pixels, `y` down.
struct Pen {
    raster: Rasterizer,
    scale: f32,
    x: f32,
    y: f32,
    start: Point,
    at: Point,
}

impl Pen {
    fn map(&self, x: f32, y: f32) -> Point {
        point(x * self.scale + self.x, self.y - y * self.scale)
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.map(x, y);
        self.at = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.map(x, y);
        self.raster.draw_line(self.at, to);
        self.at = to;
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, to) = (self.map(x1, y1), self.map(x, y));
        self.raster.draw_quad(self.at, c, to);
        self.at = to;
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, to) = (self.map(x1, y1), self.map(x2, y2), self.map(x, y));
        self.raster.draw_cubic(self.at, a, b, to);
        self.at = to;
    }

    fn close(&mut self) {
        self.raster.draw_line(self.at, self.start);
        self.at = self.start;
    }
}

/// A glyph as a UI quad carries it: which face, at what size, which character,
/// and how far past the quad's whole-pixel left edge its pen is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphCode {
    pub face: Face,
    /// UI pixels to the em, up to 127.
    pub size: u8,
    pub ch: char,
    /// Eighths of a UI pixel, 0 to 7.
    pub eighth: u8,
}

impl GlyphCode {
    /// 21 bits of character, then the face, 7 of size and 3 of pen. All ones
    /// is no character, so it stays free to mark a solid rectangle.
    pub fn pack(self) -> u32 {
        u32::from(self.ch)
            | u32::from(self.face == Face::Body) << 21
            | u32::from(self.size & 127) << 22
            | u32::from(self.eighth & 7) << 29
    }

    pub fn unpack(bits: u32) -> Option<GlyphCode> {
        Some(GlyphCode {
            ch: char::from_u32(bits & 0x1f_ffff)?,
            face: if bits & (1 << 21) == 0 {
                Face::Title
            } else {
                Face::Body
            },
            size: (bits >> 22 & 127) as u8,
            eighth: (bits >> 29) as u8,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const FACES: [Face; 2] = [Face::Title, Face::Body];

    /// Every string literal in the data files.
    fn data_strings(dir: &Path, out: &mut String) {
        for entry in std::fs::read_dir(dir).expect("data folder") {
            let path = entry.expect("data entry").path();
            if path.is_dir() {
                data_strings(&path, out);
            } else if path.extension().is_some_and(|e| e == "ron") {
                let text = std::fs::read_to_string(&path).expect("data file");
                for line in text.lines() {
                    // Odd pieces between quotes are inside them; comments
                    // are not shown to anyone.
                    let line = line.split("//").next().unwrap_or("");
                    out.extend(line.split('"').skip(1).step_by(2));
                }
            }
        }
    }

    #[test]
    fn both_faces_have_every_character_the_game_writes() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut text: String = (' '..='~').collect();
        text.push_str("\u{d7}\u{b7}\u{e9}\u{2013}\u{2014}\u{2018}\u{2019}\u{201c}\u{201d}");
        text.push_str("\u{2022}\u{2026}");
        data_strings(&data, &mut text);
        assert!(text.len() > 2000, "the data files were read");
        for face in FACES {
            for ch in text.chars().filter(|c| !c.is_control()) {
                assert!(has(face, ch), "{face:?} lacks {ch:?}");
            }
        }
    }

    #[test]
    fn the_digits_are_all_one_width() {
        for face in FACES {
            for size in [15.0, 30.0, 45.0] {
                let zero = advance(face, size, '0');
                assert!(zero > 0.0);
                for d in '1'..='9' {
                    assert!((advance(face, size, d) - zero).abs() < 1e-6, "{face:?} {d}");
                }
            }
        }
    }

    #[test]
    fn a_width_is_the_sum_of_its_advances() {
        let text = "Watchtower 175";
        for face in FACES {
            let sum: f32 = text.chars().map(|c| advance(face, 15.0, c)).sum();
            assert!((width(face, 15.0, text) - sum).abs() < 1e-6);
            // Proportional: the body text is narrower than the old 8 pixels
            // a character.
            assert!(sum < 8.0 * text.len() as f32);
            assert!(advance(face, 15.0, 'i') < advance(face, 15.0, 'W'));
        }
    }

    #[test]
    fn a_character_outside_the_face_takes_the_room_of_a_question_mark() {
        assert!(!has(Face::Body, '\u{4e2d}'));
        assert!(
            (advance(Face::Body, 15.0, '\u{4e2d}') - advance(Face::Body, 15.0, '?')).abs() < 1e-6
        );
        assert!(typable('\u{e9}') && typable('\u{142}'));
        assert!(!typable('\u{4e2d}') && !typable('\n') && !typable('\u{ad}'));
    }

    #[test]
    fn a_glyph_has_ink_and_a_space_has_none() {
        let b = rasterize(Face::Body, 'H', 15.0, 0.25).expect("an H");
        assert_eq!(b.coverage.len(), (b.width * b.height) as usize);
        assert!(b.coverage.contains(&255));
        assert!(b.top < 0, "it stands on the baseline");
        assert!(rasterize(Face::Body, ' ', 15.0, 0.0).is_none());
    }

    #[test]
    fn a_glyph_code_packs_and_unpacks() {
        for face in FACES {
            let code = GlyphCode {
                face,
                size: 45,
                ch: '\u{2026}',
                eighth: 7,
            };
            assert_eq!(GlyphCode::unpack(code.pack()), Some(code));
        }
        assert_eq!(GlyphCode::unpack(u32::MAX), None);
    }
}
