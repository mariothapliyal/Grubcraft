//! The atlas of portraits drawn from the revamp's models, as a pack: the
//! picture and the name each of its cells shows.

use alloc::vec::Vec;

use crate::{Kind, Pack, PackWriter};

const PICTURE: &str = "portraits/png";
const NAMES: &str = "portraits/names";

/// The pack of a PNG and its cells' names, a line a cell.
pub fn pack(png: &[u8], names: &str) -> Vec<u8> {
    let mut pack = PackWriter::new();
    pack.add(PICTURE, Kind::Blob, png);
    pack.add(NAMES, Kind::Blob, names.as_bytes());
    pack.finish()
}

/// The PNG and the names, or `None` if they are not both there.
pub fn read<'a>(pack: &Pack<'a>) -> Option<(&'a [u8], &'a str)> {
    let png = pack.get_path(PICTURE)?.bytes;
    let names = core::str::from_utf8(pack.get_path(NAMES)?.bytes).ok()?;
    Some((png, names))
}
