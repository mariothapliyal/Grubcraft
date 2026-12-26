//! How the simulation's state is fed to the state hash (review fix R2/T6).
//! A system lists its fields once and uses [`State`] for each, so the hash
//! can't miss one the way a hand-written list can.

use gc_fixed::{Angle, Fx, FxVec2};

use crate::Formation;
use crate::hash::StateHasher;
use crate::morale::MoraleState;
use crate::regiments::{RegimentHandle, Strike};

/// A value that is part of the simulation's state.
pub(crate) trait State: Copy + PartialEq {
    /// Feed the value to the state hash, as little-endian bytes.
    fn hash(&self, h: &mut StateHasher);
}

macro_rules! number {
    ($($t:ty),*) => {$(
        impl State for $t {
            fn hash(&self, h: &mut StateHasher) {
                h.bytes(&self.to_le_bytes());
            }
        }
    )*};
}
number!(u8, u16, u32, u64, i16, i32);

/// [`State`] for a value packed as another `State` value: `encode` gives
/// what it is hashed as. `decode` takes that back, `None` for what no value
/// packs as: only the tests use it.
macro_rules! packed_state {
    ($t:ty: $packed:ty, $encode:expr, $decode:expr) => {
        impl $crate::state::State for $t {
            fn hash(&self, h: &mut $crate::hash::StateHasher) {
                $crate::state::State::hash(&($encode)(*self), h);
            }
        }

        #[cfg(test)]
        impl $crate::state::codec::Codec for $t {
            fn write(&self, out: &mut alloc::vec::Vec<u8>) {
                $crate::state::codec::Codec::write(&($encode)(*self), out);
            }
            fn read(input: &mut &[u8]) -> Option<Self> {
                <$packed as $crate::state::codec::Codec>::read(input).and_then($decode)
            }
        }
    };
}
pub(crate) use packed_state;

impl State for bool {
    fn hash(&self, h: &mut StateHasher) {
        u8::from(*self).hash(h);
    }
}

impl State for Fx {
    fn hash(&self, h: &mut StateHasher) {
        self.raw().hash(h);
    }
}

impl State for FxVec2 {
    fn hash(&self, h: &mut StateHasher) {
        self.x.hash(h);
        self.y.hash(h);
    }
}

impl State for Angle {
    fn hash(&self, h: &mut StateHasher) {
        self.0.hash(h);
    }
}

impl State for RegimentHandle {
    fn hash(&self, h: &mut StateHasher) {
        self.index.hash(h);
        self.generation.hash(h);
    }
}

impl State for core::num::NonZeroU8 {
    fn hash(&self, h: &mut StateHasher) {
        self.get().hash(h);
    }
}

impl<T: State> State for Option<T> {
    fn hash(&self, h: &mut StateHasher) {
        self.is_some().hash(h);
        if let Some(v) = self {
            v.hash(h);
        }
    }
}

impl State for MoraleState {
    fn hash(&self, h: &mut StateHasher) {
        (*self as u8).hash(h);
    }
}

impl State for Strike {
    fn hash(&self, h: &mut StateHasher) {
        (*self as u8).hash(h);
    }
}

impl<T: State, const N: usize> State for [T; N] {
    fn hash(&self, h: &mut StateHasher) {
        for v in self {
            v.hash(h);
        }
    }
}

packed_state!(Formation: u8, |f| f as u8, Formation::from_u8);

/// State written to bytes and read back, for tests: to change a field to
/// some other value, and to check that a value packed in an enum hashes as
/// the bytes it had as a number.
#[cfg(test)]
pub(crate) mod codec {
    use alloc::vec::Vec;

    use super::*;

    pub(crate) trait Codec: State {
        /// Append the bytes [`State::hash`] hashes.
        fn write(&self, out: &mut Vec<u8>);
        /// The value [`Codec::write`] wrote, taken off the front of `input`;
        /// `None` when `input` is short or holds no such value.
        fn read(input: &mut &[u8]) -> Option<Self>;
    }

    fn take<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
        let (head, rest) = input.split_first_chunk::<N>()?;
        *input = rest;
        Some(*head)
    }

    macro_rules! number {
        ($($t:ty),*) => {$(
            impl Codec for $t {
                fn write(&self, out: &mut Vec<u8>) {
                    out.extend_from_slice(&self.to_le_bytes());
                }
                fn read(input: &mut &[u8]) -> Option<Self> {
                    take(input).map(<$t>::from_le_bytes)
                }
            }
        )*};
    }
    number!(u8, u16, u32, u64, i16, i32);

    impl Codec for bool {
        fn write(&self, out: &mut Vec<u8>) {
            out.push(u8::from(*self));
        }
        fn read(input: &mut &[u8]) -> Option<Self> {
            match u8::read(input)? {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            }
        }
    }

    impl Codec for Fx {
        fn write(&self, out: &mut Vec<u8>) {
            self.raw().write(out);
        }
        fn read(input: &mut &[u8]) -> Option<Self> {
            i32::read(input).map(Fx::from_raw)
        }
    }

    impl Codec for FxVec2 {
        fn write(&self, out: &mut Vec<u8>) {
            self.x.write(out);
            self.y.write(out);
        }
        fn read(input: &mut &[u8]) -> Option<Self> {
            Some(FxVec2::new(Fx::read(input)?, Fx::read(input)?))
        }
    }

    impl Codec for Angle {
        fn write(&self, out: &mut Vec<u8>) {
            self.0.write(out);
        }
        fn read(input: &mut &[u8]) -> Option<Self> {
            u16::read(input).map(Angle)
        }
    }

    impl Codec for RegimentHandle {
        fn write(&self, out: &mut Vec<u8>) {
            self.index.write(out);
            self.generation.write(out);
        }
        fn read(input: &mut &[u8]) -> Option<Self> {
            Some(RegimentHandle {
                index: u32::read(input)?,
                generation: u16::read(input)?,
            })
        }
    }

    impl Codec for core::num::NonZeroU8 {
        fn write(&self, out: &mut Vec<u8>) {
            self.get().write(out);
        }
        fn read(input: &mut &[u8]) -> Option<Self> {
            core::num::NonZeroU8::new(u8::read(input)?)
        }
    }

    impl<T: Codec> Codec for Option<T> {
        fn write(&self, out: &mut Vec<u8>) {
            self.is_some().write(out);
            if let Some(v) = self {
                v.write(out);
            }
        }
        fn read(input: &mut &[u8]) -> Option<Self> {
            Some(if bool::read(input)? {
                Some(T::read(input)?)
            } else {
                None
            })
        }
    }

    impl Codec for MoraleState {
        fn write(&self, out: &mut Vec<u8>) {
            (*self as u8).write(out);
        }
        fn read(input: &mut &[u8]) -> Option<Self> {
            Some(match u8::read(input)? {
                0 => MoraleState::Steady,
                1 => MoraleState::Wavering,
                2 => MoraleState::Routing,
                3 => MoraleState::Shattered,
                _ => return None,
            })
        }
    }

    impl Codec for Strike {
        fn write(&self, out: &mut Vec<u8>) {
            (*self as u8).write(out);
        }
        fn read(input: &mut &[u8]) -> Option<Self> {
            Some(match u8::read(input)? {
                0 => Strike::Turn,
                1 => Strike::Early,
                2 => Strike::Rest,
                _ => return None,
            })
        }
    }

    impl<T: Codec, const N: usize> Codec for [T; N] {
        fn write(&self, out: &mut Vec<u8>) {
            for v in self {
                v.write(out);
            }
        }
        fn read(input: &mut &[u8]) -> Option<Self> {
            let mut out = [T::read(input)?; N];
            for v in out.iter_mut().skip(1) {
                *v = T::read(input)?;
            }
            Some(out)
        }
    }

    /// A value of `v`'s type that differs from it, for tests that check every
    /// field reaches the state hash: `v`'s bytes with one bit flipped, the
    /// first flip that still reads back as a value.
    pub(crate) fn other<T: Codec>(v: T) -> T {
        let mut bytes = Vec::new();
        v.write(&mut bytes);
        // Room for a value where `v` has none (`None` becoming `Some`), padded
        // with zeros, then with ones for types that can't be zero.
        let flips = bytes.len() * 8;
        for pad in [0, 1] {
            let mut padded = bytes.clone();
            padded.resize(bytes.len() + 16, pad);
            for bit in 0..flips {
                let mut b = padded.clone();
                b[bit / 8] ^= 1 << (bit % 8);
                if let Some(w) = T::read(&mut &b[..])
                    && w != v
                {
                    return w;
                }
            }
        }
        panic!("no other value of this type");
    }

    /// The bytes `v` is written as, once it is checked that it hashes as those
    /// same bytes fed in one at a time, the way a row of `u8` fields is: for
    /// tests that a value packed in an enum keeps the bytes it had as numbers.
    pub(crate) fn written<T: Codec>(v: T) -> Vec<u8> {
        let mut bytes = Vec::new();
        v.write(&mut bytes);
        let mut hashed = StateHasher::new();
        v.hash(&mut hashed);
        let mut by_byte = StateHasher::new();
        for b in &bytes {
            b.hash(&mut by_byte);
        }
        assert_eq!(hashed.finish(), by_byte.finish(), "hashed unlike its bytes");
        bytes
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn round_trip<T: Codec + core::fmt::Debug>(v: T) {
            let mut bytes = Vec::new();
            v.write(&mut bytes);
            let mut input = &bytes[..];
            assert_eq!(T::read(&mut input), Some(v));
            assert!(input.is_empty());
            // Short input reads as nothing.
            assert_eq!(T::read(&mut &bytes[..bytes.len() - 1]), None);
        }

        #[test]
        fn values_read_back_as_written() {
            round_trip(0xa5u8);
            round_trip(-12_345i16);
            round_trip(u64::MAX - 3);
            round_trip(true);
            round_trip(Fx::from_int(-7));
            round_trip(FxVec2::from_ints(3, -4));
            round_trip(Angle(0x8001));
            round_trip(Some(RegimentHandle {
                index: 9,
                generation: 4,
            }));
            round_trip(None::<Angle>);
            round_trip(Formation::Tight);
            round_trip(MoraleState::Shattered);
            round_trip(Strike::Rest);
        }

        #[test]
        fn a_bad_tag_reads_as_nothing() {
            assert_eq!(bool::read(&mut &[2u8][..]), None);
            assert_eq!(MoraleState::read(&mut &[4u8][..]), None);
            assert_eq!(Strike::read(&mut &[9u8][..]), None);
        }
    }
}
