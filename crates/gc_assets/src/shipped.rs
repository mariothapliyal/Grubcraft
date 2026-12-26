//! The list of art files that lie beside the game: how the program knows
//! which it needs, that they are the ones it was built with, and which of
//! them a new version changes.
//!
//! An art file is a pack compressed with zstd, in frames of [`FRAME`] bytes
//! of the pack each (the last may be shorter), so several threads can unpack
//! one. Nothing else is in it: `zstd -d` gives the pack back. Each frame ends
//! with a checksum the decoder tests. `gc_artbake --ship` writes the files
//! and the list, one line to a file:
//!
//! ```text
//! ember-units-1 83533248 46851102 9f86d081884c7d65…
//! ```
//!
//! its pack's name, the bytes of the pack, the bytes of the file, and the
//! file's SHA-256. The file is named after its hash too
//! ([`ArtFile::file_name`]), so a changed pack is a new file: an update has
//! to fetch only the names an install lacks, and may delete those the new
//! list does not have.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

/// The list's name, beside the files.
pub const LIST: &str = "art.list";
/// Bytes of the pack in each frame but the last.
pub const FRAME: usize = 16 << 20;

/// One art file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtFile {
    /// Its pack's name, without `.pak`: small letters, digits and hyphens.
    pub name: String,
    /// Bytes of the pack.
    pub unpacked: u64,
    /// Bytes of the file.
    pub packed: u64,
    /// SHA-256 of the file.
    pub hash: [u8; 32],
}

impl ArtFile {
    /// `ember-units-1-9f86d081884c7d65.pak.zst`.
    pub fn file_name(&self) -> String {
        let [a, b, c, d, e, f, g, h, ..] = self.hash;
        let start = u64::from_be_bytes([a, b, c, d, e, f, g, h]);
        alloc::format!("{}-{start:016x}.pak.zst", self.name)
    }

    fn parse(line: &str) -> Option<ArtFile> {
        let mut words = line.split(' ');
        let (name, unpacked, packed, hex) =
            (words.next()?, words.next()?, words.next()?, words.next()?);
        // The name becomes part of a path, and the list may be downloaded.
        let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
        if words.next().is_some() || name.is_empty() || !name.bytes().all(plain) {
            return None;
        }
        let digits = hex.as_bytes();
        if digits.len() != 64
            || !digits
                .iter()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return None;
        }
        let mut hash = [0; 32];
        for (byte, pair) in hash.iter_mut().zip(digits.as_chunks::<2>().0) {
            *byte = u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok()?;
        }
        Some(ArtFile {
            name: name.into(),
            unpacked: unpacked.parse().ok()?,
            packed: packed.parse().ok()?,
            hash,
        })
    }
}

impl fmt::Display for ArtFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {} ", self.name, self.unpacked, self.packed)?;
        self.hash.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

/// The files of a list, or the line (from 1) that is not one or names a pack
/// a second time.
pub fn parse(list: &str) -> Result<Vec<ArtFile>, usize> {
    let mut files: Vec<ArtFile> = Vec::new();
    for (k, line) in list.lines().enumerate() {
        let file = ArtFile::parse(line).ok_or(k + 1)?;
        if files.iter().any(|f| f.name == file.name) {
            return Err(k + 1);
        }
        files.push(file);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;

    #[test]
    fn a_list_reads_back_and_a_bad_line_is_named() {
        let file = |name: &str| ArtFile {
            name: name.into(),
            unpacked: 5_000_000_000,
            packed: 12,
            hash: core::array::from_fn(|k| k as u8 + 9),
        };
        let (a, b) = (file("ember-units-1"), file("wild"));
        let list = format!("{a}\n{b}\n");
        assert_eq!(parse(&list), Ok(alloc::vec![a.clone(), b]));
        assert_eq!(parse(""), Ok(Vec::new()));
        assert_eq!(a.file_name(), "ember-units-1-090a0b0c0d0e0f10.pak.zst");
        let spelled = format!("{a}");
        for bad in [
            "",
            "wild 1 1",
            &spelled,
            &spelled.replace("ember-units-1", "../wild"),
            &spelled.replace("ember-units-1", ""),
            &spelled.replace(" 12 ", " -12 "),
            &spelled.replace("090a", "09"),
            &spelled.replace("090a", "+90a"),
            &format!("{} more", spelled.replace("ember-units-1", "wild")),
        ] {
            assert_eq!(parse(&format!("{a}\n{bad}\n")), Err(2), "{bad:?}");
        }
    }
}
