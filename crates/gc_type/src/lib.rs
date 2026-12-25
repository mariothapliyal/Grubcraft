//! The interface's two typefaces and the war scroll's own, all under the SIL Open Font License (the
//! texts are beside the files in `fonts/`): Cormorant SC 700 for titles, Fira Sans
//! Condensed 500 for everything else, IM Fell English for the scroll's tale. `gc_ui` measures with them and
//! `gc_render` draws with them, so what is laid out is what appears.
//!
//! The files are cut down by `scripts/subset_fonts.py`, which also makes the
//! digits tabular. Kerning is left out, so a line's width is the sum of its
//! characters'.

use std::collections::HashMap;
use std::sync::OnceLock;

use ab_glyph_rasterizer::{Point, Rasterizer, point};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};

static CORMORANT: &[u8] = include_bytes!("../fonts/cormorant-sc-700.ttf");
static FELL: &[u8] = include_bytes!("../fonts/im-fell-english.ttf");
static FIRA: &[u8] = include_bytes!("../fonts/fira-sans-condensed-500.ttf");

/// Advances and pen positions come in steps of this much of a pixel, so they
/// add up exactly and fit in a [`GlyphCode`].
pub const STEP: f32 = 0.125;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// Cormorant SC 700, for titles.
    Title,
    /// Fira Sans Condensed 500, for everything else.
    Body,
    /// IM Fell English, an old book's hand, for the war scroll
    /// (`gc_scroll`). It is set into pictures only: a [`GlyphCode`] can't
    /// name it.
    Book,
}

/// Characters below this are found in a table: Latin, which is nearly all
/// text. The few above it are in a map.
const FLAT: usize = 0x180;

/// A glyph, and its advance in font units.
type Glyph = (GlyphId, f32);

/// What is read from a face is in font units, of its one weight.
fn units() -> (Size, LocationRef<'static>) {
    (Size::unscaled(), LocationRef::default())
}

struct Font {
    face: FontRef<'static>,
    latin: [Option<Glyph>; FLAT],
    others: HashMap<char, Glyph>,
    /// Drawn for a character the face lacks: its `?`.
    missing: Glyph,
    /// Font units to the em, and up to the top of a capital.
    em: f32,
    capital: f32,
}

impl Font {
    fn parse(data: &'static [u8]) -> Option<Font> {
        let face = FontRef::new(data).ok()?;
        let (size, weight) = units();
        let glyphs = face.glyph_metrics(size, weight);
        let mut latin = [None; FLAT];
        let mut others = HashMap::new();
        for (code, id) in face.charmap().mappings() {
            if let Some(ch) = char::from_u32(code)
                && let Some(advance) = glyphs.advance_width(id)
            {
                match latin.get_mut(code as usize) {
                    Some(slot) => *slot = Some((id, advance)),
                    None => {
                        others.insert(ch, (id, advance));
                    }
                }
            }
        }
        let measures = face.metrics(size, weight);
        Some(Font {
            latin,
            others,
            missing: latin['?' as usize]?,
            em: f32::from(measures.units_per_em),
            capital: measures
                .cap_height
                .unwrap_or(0.66 * f32::from(measures.units_per_em)),
            face,
        })
    }

    fn own(&self, ch: char) -> Option<Glyph> {
        match self.latin.get(ch as usize) {
            Some(&glyph) => glyph,
            None => self.others.get(&ch).copied(),
        }
    }

    /// The glyph for `ch`, or for `?` when the face has none.
    fn glyph(&self, ch: char) -> Glyph {
        self.own(ch).unwrap_or(self.missing)
    }
}

/// The parsed face. `None` only if the built-in file is broken, which the
/// tests rule out; text is then left undrawn rather than crash the game.
fn font(face: Face) -> Option<&'static Font> {
    static FONTS: [OnceLock<Option<Font>>; 3] = [const { OnceLock::new() }; 3];
    let (slot, data) = match face {
        Face::Title => (0, CORMORANT),
        Face::Body => (1, FIRA),
        Face::Book => (2, FELL),
    };
    FONTS[slot].get_or_init(|| Font::parse(data)).as_ref()
}

/// Whether the face can draw `ch`.
pub fn has(face: Face, ch: char) -> bool {
    font(face).is_some_and(|f| f.own(ch).is_some())
}

/// Whether a typed or pasted character may go into a name, an address or a
/// chat line: one the body face can show.
pub fn typable(ch: char) -> bool {
    // The soft hyphen is in the face but means "nothing here".
    !ch.is_control() && ch != '\u{ad}' && has(Face::Body, ch)
}

/// Set a line of text at `size` pixels to the em: for each character, what
/// is drawn for it (itself, or `?` when the face lacks it) and how far the
/// pen then moves, in [`STEP`]s to the nearest.
pub fn set(face: Face, size: u8, text: &str) -> impl DoubleEndedIterator<Item = (char, i32)> {
    let font = font(face);
    let steps = font.map_or(0.0, |f| f32::from(size) / (f.em * STEP));
    text.chars().map(move |ch| {
        let own = font.and_then(|f| f.own(ch));
        let units = own.or(font.map(|f| f.missing)).map_or(0.0, |g| g.1);
        let ch = if own.is_some() { ch } else { '?' };
        (ch, (units * steps + 0.5) as i32)
    })
}

/// The width of a line of text in [`STEP`]s.
pub fn width(face: Face, size: u8, text: &str) -> i32 {
    set(face, size, text).map(|(_, steps)| steps).sum()
}

/// How far the pen moves for one character, in [`STEP`]s.
pub fn advance(face: Face, size: u8, ch: char) -> i32 {
    width(face, size, ch.encode_utf8(&mut [0; 4]))
}

/// Where the baseline lies below the top of a line, in pixels: capitals sit
/// centred in it, which is what centres a label in its button. A line is 16
/// pixels for 15-pixel body text and 32 for a 30-pixel title, which is
/// tighter than the faces' own spacing.
pub fn baseline(face: Face, size: u8) -> f32 {
    let line = (u16::from(size) * 16 + 7) / 15;
    let capital = font(face).map_or(0.65, |f| f.capital / f.em);
    (f32::from(line) + capital * f32::from(size)) * 0.5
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
    let (glyph, _) = f.glyph(ch);
    let (size, weight) = units();
    let bounds = f.face.glyph_metrics(size, weight).bounds(glyph)?;
    let scale = px / f.em;
    let left = (bounds.x_min * scale + shift).floor();
    let right = (bounds.x_max * scale + shift).ceil();
    let top = (-bounds.y_max * scale).floor();
    let bottom = (-bounds.y_min * scale).ceil();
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
    let outline = f.face.outline_glyphs().get(glyph)?;
    outline
        .draw(DrawSettings::unhinted(size, weight), &mut pen)
        .ok()?;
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

impl OutlinePen for Pen {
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
            for size in [15, 30, 45] {
                let zero = advance(face, size, '0');
                assert!(zero > 0);
                for d in '1'..='9' {
                    assert_eq!(advance(face, size, d), zero, "{face:?} {d}");
                }
            }
        }
    }

    #[test]
    fn body_text_is_narrow_and_proportional() {
        let wide = |ch| advance(Face::Body, 15, ch) as f32 * STEP;
        assert!(wide('i') < wide('W'));
        let text = "Watchtower 175";
        let width: f32 = text.chars().map(wide).sum();
        assert!(width < 7.5 * text.len() as f32, "{width}");
    }

    #[test]
    fn the_table_and_the_map_agree_with_the_file() {
        for face in FACES {
            let f = font(face).expect("a font");
            assert!(f.others.contains_key(&'\u{2026}'));
            for ch in ['A', '\u{e9}', '\u{17f}', '\u{2014}', '\u{2026}'] {
                assert_eq!(f.own(ch).map(|g| g.0), f.face.charmap().map(ch), "{ch:?}");
            }
        }
    }

    #[test]
    fn a_character_outside_the_face_takes_the_room_of_a_question_mark() {
        assert!(!has(Face::Body, '\u{4e2d}'));
        assert_eq!(
            advance(Face::Body, 15, '\u{4e2d}'),
            advance(Face::Body, 15, '?')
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
