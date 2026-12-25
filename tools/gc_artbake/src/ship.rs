//! `--ship FOLDER --out FOLDER`: the packs of a folder as the compressed
//! files that lie beside the game, and their list ([`gc_assets::shipped`]).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use gc_assets::shipped::{ArtFile, FRAME, LIST};
use sha2::{Digest, Sha256};

/// zstd's highest: slow to pack, but no slower to unpack.
const LEVEL: i32 = 22;

/// `pack` as an art file, its frames made `threads` at a time and each
/// unpacked again to be sure of it.
fn packed(pack: &[u8], threads: usize) -> Result<Vec<u8>, String> {
    let frames: Vec<&[u8]> = pack.chunks(FRAME).collect();
    let next = AtomicUsize::new(0);
    let done = Mutex::new(vec![Vec::new(); frames.len()]);
    let work = || -> std::io::Result<()> {
        let mut zstd = zstd::bulk::Compressor::new(LEVEL)?;
        zstd.include_checksum(true)?;
        loop {
            let k = next.fetch_add(1, Ordering::Relaxed);
            let Some(frame) = frames.get(k) else {
                return Ok(());
            };
            let bytes = zstd.compress(frame)?;
            if zstd::bulk::decompress(&bytes, frame.len())? != *frame {
                return Err(std::io::Error::other("a frame did not unpack to itself"));
            }
            done.lock().expect("packing")[k] = bytes;
        }
    };
    std::thread::scope(|s| {
        let all: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        (all.into_iter()).try_for_each(|t| t.join().expect("packing"))
    })
    .map_err(|e| e.to_string())?;
    Ok(done.into_inner().expect("packing").concat())
}

/// The new portraits' picture, which with the names beside it makes a pack.
const PORTRAITS: &str = "portraits.png";

fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    let bytes = std::fs::read(path)?;
    if path.ends_with(PORTRAITS) {
        let names = std::fs::read_to_string(path.with_extension("txt"))?;
        return Ok(gc_assets::portraits::pack(&bytes, &names));
    }
    Ok(bytes)
}

/// Every pack in `from` and in the folders in it, by name.
fn packs(from: &Path) -> Result<Vec<PathBuf>, String> {
    let named = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let inside = |dir: &Path| -> Result<Vec<PathBuf>, String> {
        std::fs::read_dir(dir)
            .and_then(|all| all.map(|e| e.map(|e| e.path())).collect())
            .map_err(|e| named(dir, e))
    };
    let mut paths = inside(from)?;
    for folder in paths.clone().iter().filter(|p| p.is_dir()) {
        paths.extend(inside(folder)?);
    }
    paths.retain(|p| p.extension().is_some_and(|x| x == "pak") || p.ends_with(PORTRAITS));
    paths.sort_by(|a, b| a.file_stem().cmp(&b.file_stem()));
    if let Some([a, b, ..]) = (paths.windows(2)).find(|p| p[0].file_stem() == p[1].file_stem()) {
        return Err(format!("{} and {}: one name", a.display(), b.display()));
    }
    Ok(paths)
}

/// Write every pack in `from`, and in the folders in it, to `to` as an art
/// file, with the list of them.
pub(crate) fn run(from: &Path, to: &Path) -> Result<(), String> {
    let named = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let packs = packs(from)?;
    if packs.is_empty() {
        return Err(format!("{}: no packs", from.display()));
    }
    std::fs::create_dir_all(to).map_err(|e| named(to, e))?;
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let (mut list, mut unpacked, mut size) = (String::new(), 0, 0);
    for path in &packs {
        let pack = read(path).map_err(|e| named(path, e))?;
        crate::portraits::with_pack(&pack, |_| Ok(()))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let bytes = packed(&pack, threads).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = ArtFile {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            unpacked: pack.len() as u64,
            packed: bytes.len() as u64,
            hash: Sha256::digest(&bytes).into(),
        };
        list += &format!("{file}\n");
        gc_assets::shipped::parse(&list)
            .map_err(|_| format!("{}: not a name for an art file", path.display()))?;
        let out = to.join(file.file_name());
        std::fs::write(&out, &bytes).map_err(|e| named(&out, e))?;
        unpacked += file.unpacked;
        size += file.packed;
    }
    let out = to.join(LIST);
    std::fs::write(&out, list).map_err(|e| named(&out, e))?;
    println!(
        "{} packs of {:.0} MB in {:.0} MB: {}",
        packs.len(),
        unpacked as f64 / 1e6,
        size as f64 / 1e6,
        out.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deliveries::Folder;

    #[test]
    fn packs_ship_as_files_that_unpack_to_them() {
        let dir = Folder::new("ship");
        let (from, to) = (dir.0.join("packs"), dir.0.join("art"));
        std::fs::create_dir_all(&from).unwrap();
        let pack = |bytes: usize| {
            let mut w = gc_assets::PackWriter::new();
            let noise: Vec<u8> = (0..bytes).map(|k| ((k * k) >> 7) as u8).collect();
            w.add("a", gc_assets::Kind::Table, &noise);
            w.finish()
        };
        // One frame, and one and a bit.
        let packs = [("big", pack(FRAME + 5)), ("small", pack(999))];
        for (name, bytes) in &packs {
            std::fs::write(from.join(format!("{name}.pak")), bytes).unwrap();
        }
        std::fs::write(from.join("small.manifest"), "not a pack").unwrap();
        run(&from, &to).unwrap();
        let list = std::fs::read_to_string(to.join(LIST)).unwrap();
        let files = gc_assets::shipped::parse(&list).unwrap();
        assert_eq!(files.len(), 2);
        for (file, (name, pack)) in files.iter().zip(&packs) {
            let bytes = std::fs::read(to.join(file.file_name())).unwrap();
            assert_eq!(file.name, *name);
            assert_eq!(
                (file.unpacked, file.packed),
                (pack.len() as u64, bytes.len() as u64)
            );
            assert_eq!(file.hash, <[u8; 32]>::from(Sha256::digest(&bytes)));
            assert_eq!(zstd::stream::decode_all(&bytes[..]).unwrap(), *pack);
            // A frame can be found and unpacked on its own.
            let first = zstd::zstd_safe::find_frame_compressed_size(&bytes).unwrap();
            let frame = zstd::bulk::decompress(&bytes[..first], FRAME).unwrap();
            assert_eq!(frame, pack[..pack.len().min(FRAME)]);
            // And damage shows.
            let mut hurt = bytes;
            let middle = hurt.len() / 2;
            hurt[middle] ^= 1;
            assert!(zstd::stream::decode_all(&hurt[..]).is_err());
        }
        // The same packs give the same files.
        run(&from, &to).unwrap();
        assert_eq!(std::fs::read_to_string(to.join(LIST)).unwrap(), list);

        std::fs::write(from.join("Big One.pak"), pack(9)).unwrap();
        assert!(run(&from, &to).unwrap_err().contains("Big One"));

        // A pack in a folder of its own ships too, but not under a name that
        // is taken.
        std::fs::remove_file(from.join("Big One.pak")).unwrap();
        std::fs::create_dir(from.join("own")).unwrap();
        std::fs::write(from.join("own/lone.pak"), pack(9)).unwrap();
        run(&from, &to).unwrap();
        let list = std::fs::read_to_string(to.join(LIST)).unwrap();
        assert!(list.contains("lone "));
        std::fs::write(from.join("lone.pak"), pack(9)).unwrap();
        assert!(run(&from, &to).unwrap_err().contains("one name"));
        std::fs::remove_file(from.join("lone.pak")).unwrap();

        // The portraits' picture goes with its names, and not without.
        std::fs::write(from.join("own/portraits.png"), "a picture").unwrap();
        assert!(run(&from, &to).unwrap_err().contains("portraits"));
        std::fs::write(from.join("own/portraits.txt"), "Dojo\n").unwrap();
        run(&from, &to).unwrap();
        let list = std::fs::read_to_string(to.join(LIST)).unwrap();
        let files = gc_assets::shipped::parse(&list).unwrap();
        let file = files.iter().find(|f| f.name == "portraits").unwrap();
        let bytes = std::fs::read(to.join(file.file_name())).unwrap();
        crate::portraits::with_pack(&zstd::stream::decode_all(&bytes[..]).unwrap(), |pack| {
            let (png, names) = gc_assets::portraits::read(pack).unwrap();
            assert_eq!((png, names), (&b"a picture"[..], "Dojo\n"));
            Ok(())
        })
        .unwrap();
    }
}
