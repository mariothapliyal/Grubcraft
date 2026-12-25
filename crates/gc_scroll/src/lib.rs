//! The war scroll (docs/54-war-scroll.md): the tale of one match, painted in
//! ink on paper as a tall hanging scroll.
//!
//! This crate only paints. It is handed plain data (a [`Tale`]: words, a map,
//! where battles were fought, who fell) and photographs of the battles, and
//! gives back one tall picture, which is both what the game unrolls on screen
//! and what it saves as a file. It knows nothing of the rules or the GPU.
//!
//! * [`canvas`]: paper, brush strokes, washes and lettering.
//! * [`scene`]: a photograph turned into an ink painting.
//! * [`chart`]: the map.
//! * [`sheet`]: where everything goes on the scroll.
//! * [`jpeg`]: the saved file.

pub mod canvas;
pub mod chart;
pub mod jpeg;
mod noise;
pub mod scene;
pub mod sheet;

use glam::Vec2;

pub use sheet::{PAPER, SHEET, Scroll};

/// A dye or a team's colour, sRGB.
pub type Dye = [u8; 3];

/// The pattern woven into the silk the paper is mounted on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Weave {
    /// Overlapping waves.
    #[default]
    Waves,
    /// Six-sided scales.
    Scales,
    /// Diamonds within diamonds.
    Crystals,
    /// Round coins with square holes.
    Coins,
}

/// A photograph: sRGB pixels, row by row from the top.
#[derive(Clone, Debug, Default)]
pub struct Photo {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    /// How far off what each part shows is, 0 (near) to 1 (lost in mist), on
    /// a grid of its own `mist_across` wide. Empty: no mist.
    pub mist: Vec<f32>,
    pub mist_across: usize,
    /// Who stands where, on a grid of its own `figures_across` wide: the
    /// colour of their side, and how surely one of them is there. Buildings
    /// are white. The painter keeps the figures and lets the ground be.
    /// Empty: the whole picture matters alike.
    pub figures: Vec<[u8; 4]>,
    pub figures_across: usize,
}

/// The land the match was fought over, on a square grid, row by row.
#[derive(Clone, Debug, Default)]
pub struct Land {
    pub side: usize,
    /// Height of the ground, in tiles.
    pub height: Vec<f32>,
    /// How deep the water stands there, in tiles (0: dry).
    pub water: Vec<f32>,
    /// Woods, 0 or 1.
    pub wood: Vec<u8>,
    /// Tiles along a side of the map.
    pub tiles: f32,
}

/// A mark on the map. Places are 0 to 1 across and down it.
#[derive(Clone, Debug)]
pub struct Mark {
    pub at: Vec2,
    pub dye: Dye,
    /// Written beside it (may be empty).
    pub name: String,
}

/// The way one army went, oldest place first.
#[derive(Clone, Debug)]
pub struct March {
    pub dye: Dye,
    pub way: Vec<Vec2>,
}

/// One battle.
#[derive(Clone, Debug, Default)]
pub struct Leaf {
    pub heading: String,
    /// "At four minutes, by the ford", under the heading.
    pub when: String,
    pub words: String,
    /// Where on the map.
    pub at: Vec2,
}

/// One hero's deeds.
#[derive(Clone, Debug, Default)]
pub struct Hero {
    pub name: String,
    pub words: String,
    pub dye: Dye,
    pub portrait: Option<Photo>,
    pub dead: bool,
}

/// One player's regiments lost.
#[derive(Clone, Debug, Default)]
pub struct Lost {
    pub name: String,
    pub dye: Dye,
    pub regiments: usize,
    /// "Four of Yari Ashigaru, two of Samurai".
    pub words: String,
}

/// All there is to tell.
#[derive(Clone, Debug, Default)]
pub struct Tale {
    /// Any number: the same one paints the same scroll.
    pub seed: u32,
    /// "The War of the Brackwater".
    pub title: String,
    pub subtitle: String,
    /// One word pressed in red: "Victory".
    pub seal: String,
    pub silk: Dye,
    pub weave: Weave,
    pub opening: String,
    pub land: Option<Land>,
    pub towns: Vec<Mark>,
    pub marches: Vec<March>,
    /// In the order they were fought.
    pub battles: Vec<Leaf>,
    /// What else the field heard of, a line each.
    pub chances: Vec<String>,
    pub heroes: Vec<Hero>,
    /// "The deadliest regiment", and what it did.
    pub honours: Vec<(String, String)>,
    pub lost: Vec<Lost>,
    /// The last scene's words.
    pub ending: String,
    /// The small line at the foot.
    pub colophon: String,
    /// Whether the battles and the end have scenes: places are left bare for
    /// them. Without, the tale is told in words and on the map alone.
    pub pictured: bool,
}
