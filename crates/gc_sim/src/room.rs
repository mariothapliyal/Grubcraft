//! A list whose room is part of the rules.

use alloc::vec::Vec;
use core::ops::{Deref, DerefMut};

/// A list with its room reserved up front, that a tick never grows: what
/// comes once it is full is left out. How much room it has therefore tells
/// in the match, and a plain `Vec`'s copy keeps none of what it doesn't
/// use; a copy of this one has as much as the first, so a copied world (see
/// [`crate::World`]) goes on exactly as the one it was copied from.
#[derive(Debug)]
pub(crate) struct Room<T>(Vec<T>);

impl<T> Room<T> {
    /// No room at all: everything is left out.
    pub(crate) const NONE: Room<T> = Room(Vec::new());

    /// Room for `n`.
    pub(crate) fn of(n: usize) -> Room<T> {
        Room(Vec::with_capacity(n))
    }

    pub(crate) fn is_full(&self) -> bool {
        self.0.len() == self.0.capacity()
    }

    /// Put `t` in, if there is room.
    pub(crate) fn offer(&mut self, t: T) {
        if !self.is_full() {
            self.0.push(t);
        }
    }
}

impl<T: Clone> Clone for Room<T> {
    fn clone(&self) -> Room<T> {
        let mut copy = Vec::with_capacity(self.0.capacity());
        copy.extend_from_slice(&self.0);
        Room(copy)
    }
}

impl<T> Deref for Room<T> {
    type Target = Vec<T>;

    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}

impl<T> DerefMut for Room<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        &mut self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_has_the_same_room_and_neither_grows() {
        let mut a: Room<u8> = Room::of(3);
        a.offer(1);
        let mut b = a.clone();
        assert_eq!(b.capacity(), a.capacity());
        for t in 2..9 {
            a.offer(t);
            b.offer(t);
        }
        assert_eq!((&**a, &**b), (&[1, 2, 3][..], &[1, 2, 3][..]));
        assert!(a.is_full() && b.is_full());
        let mut none: Room<u8> = Room::NONE;
        none.offer(1);
        assert!(none.is_empty() && none.clone().is_full());
    }
}
