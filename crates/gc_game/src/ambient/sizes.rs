//! How big the animals are drawn beside the people: times the size each one's
//! model is baked at.
//!
//! The first models were made large so that they read from play height: a
//! goat stood as tall as a man and a dove was longer than one. The people are
//! of a man's build now, and the animals are drawn to match, a little over
//! life size so that they still show. Only the drawing goes by these: where
//! the animals go and how fast does not.

use super::wildlife::Species;

pub const DOG: f32 = 0.8;
pub const DOVE: f32 = 0.42;
pub const CROW: f32 = 0.5;

/// The size of a wild animal.
pub fn of(kind: Species) -> f32 {
    match kind {
        Species::Deer | Species::Boar | Species::Jackal => 0.75,
        Species::Goat => 0.68,
        Species::Hare => 0.7,
        Species::Heron => 0.62,
    }
}
