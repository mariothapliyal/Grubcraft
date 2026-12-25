//! How big the animals are drawn beside the people.
//!
//! The first models were made large so that they read from play height: a
//! goat stood as tall as a man and a dove was longer than one. The revamp's
//! people are of a man's build, and its animals are drawn to match, a little
//! over life size so that they still show. Only the drawing goes by these:
//! where the animals go and how fast is as before. To have an animal as it
//! was, make its number 1.

use super::wildlife::Species;

/// Times the size each animal's model is baked at.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    pub deer: f32,
    pub goat: f32,
    pub hare: f32,
    pub heron: f32,
    pub boar: f32,
    pub jackal: f32,
    pub dog: f32,
    pub dove: f32,
    pub crow: f32,
}

/// The realistic look's.
const LIFELIKE: Sizes = Sizes {
    deer: 0.75,
    goat: 0.68,
    hare: 0.7,
    heron: 0.62,
    boar: 0.75,
    jackal: 0.75,
    dog: 0.8,
    dove: 0.42,
    crow: 0.5,
};

/// The first look's: as baked.
const AS_MADE: Sizes = Sizes {
    deer: 1.0,
    goat: 1.0,
    hare: 1.0,
    heron: 1.0,
    boar: 1.0,
    jackal: 1.0,
    dog: 1.0,
    dove: 1.0,
    crow: 1.0,
};

impl Sizes {
    pub fn new(realistic: bool) -> Sizes {
        if realistic { LIFELIKE } else { AS_MADE }
    }

    pub fn of(&self, kind: Species) -> f32 {
        match kind {
            Species::Deer => self.deer,
            Species::Goat => self.goat,
            Species::Hare => self.hare,
            Species::Heron => self.heron,
            Species::Boar => self.boar,
            Species::Jackal => self.jackal,
        }
    }
}
