//! The art files that lie beside the game: compressed packs too big to build
//! into it (docs/52, "Shipping the packs beside the game").
//!
//! The program carries the list of those it was built with ([`list`]), and
//! looks for them where the bundles put them ([`folder`]). While the list is
//! empty, as it is until art is first released, a checkout's own packs in
//! `assets/revamp/` are read instead, as they are: a new bake shows at the
//! next start, with nothing to compress and nothing to build.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use gc_assets::shipped::{self, ArtFile, FRAME};
use memmap2::MmapMut;

/// The folder of art files beside the game, or inside its Mac bundle.
pub const FOLDER: &str = "art";
/// The packs that do not join the soldiers and buildings: each has a folder of
/// its own among a checkout's loose ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Apart {
    /// Trees, bushes, grass and rocks, drawn as scenery.
    Plants,
    /// The ground of each faction's land.
    FactionGround,
    /// The battle effects' picture sheets.
    Effects,
    /// The portraits of the new models ([`gc_assets::portraits`]); loose, a
    /// picture and a list of names.
    Portraits,
}

impl Apart {
    const ALL: [Apart; 4] = [
        Apart::Plants,
        Apart::FactionGround,
        Apart::Effects,
        Apart::Portraits,
    ];

    /// Its folder in a checkout, and its file's name there and in the list.
    fn place(self) -> (&'static str, &'static str) {
        match self {
            Apart::Plants => ("plants", "scenery"),
            Apart::FactionGround => ("faction-ground", "faction-ground"),
            Apart::Effects => ("effects", "effects"),
            Apart::Portraits => ("portraits", "portraits"),
        }
    }

    fn has(name: &str) -> bool {
        Apart::ALL.iter().any(|pack| pack.place().1 == name)
    }
}
/// Says where the art files are instead, for tests and odd installs.
const ENV: &str = "GRUBCRAFT_ART";

/// Whether this is a build for players (the bundle scripts say so), which
/// has no checkout to fall back on: a bundle without its art must show it.
pub const BUNDLED: bool = !env!("BUNDLED").is_empty();

/// The files this program was built with.
///
/// # Panics
/// If `assets/art.list` is not a list, which a test here looks for.
pub fn list() -> Vec<ArtFile> {
    shipped::parse(include_str!("../../../assets/art.list")).expect("the art list reads")
}

/// The folder an install keeps its art files in, given its executable.
pub fn folder_of(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    Some(if dir.ends_with("Contents/MacOS") {
        dir.parent()?.join("Resources").join(FOLDER)
    } else {
        dir.join(FOLDER)
    })
}

/// Where this program's art files are: what `GRUBCRAFT_ART` says, else
/// beside the executable, else (a development build) in the checkout, where
/// `scripts/art-files.py` puts them.
pub fn folder() -> PathBuf {
    if let Some(dir) = std::env::var_os(ENV) {
        return dir.into();
    }
    let beside = (std::env::current_exe().ok())
        .and_then(|exe| folder_of(&exe.canonicalize().unwrap_or(exe)))
        .unwrap_or_default();
    let checkout = Path::new(env!("ASSETS")).join(FOLDER);
    if !BUNDLED && !beside.is_dir() && checkout.is_dir() {
        checkout
    } else {
        beside
    }
}

/// An art file that could not be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// The pack's name, as the list has it.
    pub name: String,
    pub why: String,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.why)
    }
}

/// A pack in memory, aligned to be read in place.
///
/// Its pages are asked of the system itself and go back to it when this is
/// dropped. Taken from the heap, the packs of a start left about 1 GB with
/// the game on a Mac, whose allocator keeps big freed blocks for the next.
pub struct Aligned {
    pages: MmapMut,
    len: usize,
}

impl Aligned {
    fn new(len: usize) -> io::Result<Aligned> {
        // (There is no map of nothing.)
        let pages = MmapMut::map_anon(len.max(1))?;
        Ok(Aligned { pages, len })
    }

    /// A copy of a file.
    fn read(path: &Path) -> io::Result<Aligned> {
        let mut file = File::open(path)?;
        let mut copy = Aligned::new(file.metadata()?.len() as usize)?;
        file.read_exact(copy.bytes_mut())?;
        Ok(copy)
    }

    fn copy(bytes: &[u8]) -> io::Result<Aligned> {
        let mut pack = Aligned::new(bytes.len())?;
        pack.bytes_mut().copy_from_slice(bytes);
        Ok(pack)
    }

    /// Its bytes for good, for what is read as long as the game runs.
    pub fn keep(self) -> &'static [u8] {
        Box::leak(Box::new(self)).bytes()
    }

    pub fn bytes(&self) -> &[u8] {
        &self.pages[..self.len]
    }

    fn bytes_mut(&mut self) -> &mut [u8] {
        &mut self.pages[..self.len]
    }
}

/// The packs a checkout keeps loose while nothing is listed, if this is not a
/// build for players.
fn loose() -> Option<PathBuf> {
    let checkout = || Path::new(env!("ASSETS")).join("revamp");
    (!BUNDLED).then(|| std::env::var_os(ENV).map_or_else(checkout, PathBuf::from))
}

/// The pack `which`, or `None` if there is none to have.
pub fn apart(which: Apart) -> Result<Option<Aligned>, Fault> {
    let files = list();
    let (folder_name, name) = which.place();
    let pack = if let Some(file) = files.iter().find(|f| f.name == name) {
        unpack(&folder(), file).map(Some)
    } else {
        let dir = loose().filter(|_| files.is_empty());
        let dir = dir.map(|dir| dir.join(folder_name));
        dir.map_or(Ok(None), |dir| match which {
            Apart::Portraits => loose_portraits(&dir),
            _ => {
                let path = Some(dir.join(format!("{name}.pak"))).filter(|p| p.exists());
                path.map(|p| Aligned::read(&p).map_err(|e| e.to_string()))
                    .transpose()
            }
        })
    };
    pack.map_err(|why| Fault {
        name: name.into(),
        why,
    })
}

/// The pack of the picture and names in `dir`, if they are there.
fn loose_portraits(dir: &Path) -> Result<Option<Aligned>, String> {
    let [png, names] = ["png", "txt"].map(|kind| dir.join(format!("portraits.{kind}")));
    if !png.exists() {
        return Ok(None);
    }
    let png = std::fs::read(png).map_err(|e| e.to_string())?;
    let names = std::fs::read_to_string(names).map_err(|e| format!("its names: {e}"))?;
    let pack = gc_assets::portraits::pack(&png, &names);
    Aligned::copy(&pack).map(Some).map_err(|e| e.to_string())
}

/// Give `then` every pack of soldiers and buildings beside the game in turn,
/// in the list's order, with only one in memory at a time. A file that is
/// missing, damaged or refused by `then` is left out, and named in what this
/// returns.
pub fn each(mut then: impl FnMut(&str, &[u8]) -> Result<(), String>) -> Vec<Fault> {
    let files = list();
    if files.is_empty() {
        return loose().map_or_else(Vec::new, |dir| each_loose(&dir, then));
    }
    let folder = folder();
    (files.iter())
        .filter(|file| !Apart::has(&file.name))
        .filter_map(|file| {
            let pack = unpack(&folder, file);
            let done = pack.and_then(|pack| then(&file.name, pack.bytes()));
            done.err().map(|why| Fault {
                name: file.name.clone(),
                why,
            })
        })
        .collect()
}

/// The same for the packs a checkout keeps loose in `dir`, by name.
fn each_loose(dir: &Path, mut then: impl FnMut(&str, &[u8]) -> Result<(), String>) -> Vec<Fault> {
    let mut paths: Vec<PathBuf> = (std::fs::read_dir(dir).into_iter().flatten())
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "pak"))
        .filter(|p| {
            p.file_stem()
                .is_some_and(|name| !Apart::has(&name.to_string_lossy()))
        })
        .collect();
    paths.sort();
    (paths.iter())
        .filter_map(|path| {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let pack = Aligned::read(path).map_err(|e| e.to_string());
            let done = pack.and_then(|pack| then(&name, pack.bytes()));
            done.err().map(|why| Fault {
                name: name.into(),
                why,
            })
        })
        .collect()
}

/// Read `file` from `folder` and unpack it, a frame to a thread. Damage
/// shows in a frame's checksum; the hash of the whole is for downloads.
fn unpack(folder: &Path, file: &ArtFile) -> Result<Aligned, String> {
    let packed = Aligned::read(&folder.join(file.file_name())).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => "missing".to_string(),
        _ => e.to_string(),
    })?;
    let bytes = packed.bytes();
    let damaged = || "damaged".to_string();
    // The size is the list's, so it is no more than was built into the game.
    if bytes.len() as u64 != file.packed {
        return Err(damaged());
    }
    let mut pack = Aligned::new(file.unpacked as usize).map_err(|e| e.to_string())?;
    let mut rest = bytes;
    let mut frames = Vec::new();
    for to in pack.bytes_mut().chunks_mut(FRAME) {
        let len = zstd::zstd_safe::find_frame_compressed_size(rest).map_err(|_| damaged())?;
        let (frame, after) = rest.split_at_checked(len).ok_or_else(damaged)?;
        rest = after;
        frames.push(Mutex::new((frame, to)));
    }
    if !rest.is_empty() {
        return Err(damaged());
    }
    let next = AtomicUsize::new(0);
    let work = || {
        while let Some(frame) = frames.get(next.fetch_add(1, Ordering::Relaxed)) {
            let (from, to) = &mut *frame.lock().expect("each frame is one thread's");
            if zstd::bulk::decompress_to_buffer(from, to).ok() != Some(to.len()) {
                return false;
            }
        }
        true
    };
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let whole = std::thread::scope(|s| {
        let all: Vec<_> = (1..threads.min(frames.len()))
            .map(|_| s.spawn(work))
            .collect();
        let mine = work();
        // Every thread is waited for, whatever the others found.
        (all.into_iter()).fold(mine, |whole, t| t.join().unwrap_or(false) && whole)
    });
    drop(frames);
    whole.then_some(pack).ok_or_else(damaged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_reads_and_the_folder_is_where_the_bundles_put_it() {
        let _ = list();
        let of = |exe| folder_of(Path::new(exe)).unwrap();
        assert_eq!(
            of("/Applications/Grubcraft.app/Contents/MacOS/grubcraft"),
            Path::new("/Applications/Grubcraft.app/Contents/Resources/art")
        );
        assert_eq!(
            of("/games/Grubcraft/grubcraft"),
            Path::new("/games/Grubcraft/art")
        );
    }

    #[test]
    fn a_file_unpacks_and_a_missing_or_damaged_one_says_so() {
        let dir = std::env::temp_dir().join(format!("gc-art-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Two frames and a bit.
        let pack: Vec<u8> = (0..2 * FRAME + 77).map(|k| ((k * k) >> 9) as u8).collect();
        let mut zstd = zstd::bulk::Compressor::new(1).unwrap();
        zstd.include_checksum(true).unwrap();
        let mut bytes = Vec::new();
        for frame in pack.chunks(FRAME) {
            bytes.extend(zstd.compress(frame).unwrap());
        }
        let file = ArtFile {
            name: "wild".into(),
            unpacked: pack.len() as u64,
            packed: bytes.len() as u64,
            hash: [7; 32],
        };
        let why = |file: &ArtFile| unpack(&dir, file).err();
        assert_eq!(why(&file).as_deref(), Some("missing"));
        let path = dir.join(file.file_name());
        std::fs::write(&path, &bytes).unwrap();
        let got = unpack(&dir, &file).unwrap();
        let same = got.bytes() == pack;
        assert!(same, "33 MB, too long to print");
        assert_eq!(got.bytes().as_ptr().align_offset(16), 0);
        // A list that says otherwise of it.
        for unpacked in [file.unpacked - 1, file.unpacked + 1, FRAME as u64, 0] {
            let file = ArtFile {
                unpacked,
                ..file.clone()
            };
            assert_eq!(why(&file).as_deref(), Some("damaged"), "{unpacked}");
        }
        for at in [0, 9, bytes.len() / 2, bytes.len() - 1] {
            bytes[at] ^= 0x40;
            std::fs::write(&path, &bytes).unwrap();
            assert_eq!(why(&file).as_deref(), Some("damaged"), "byte {at}");
            bytes[at] ^= 0x40;
        }
        std::fs::write(&path, &bytes[..bytes.len() - 5]).unwrap();
        assert_eq!(why(&file).as_deref(), Some("damaged"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn loose_packs_come_in_order_and_a_refused_one_is_named() {
        let dir = std::env::temp_dir().join(format!("gc-loose-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["b.pak", "a.pak", "c.pak", "a.manifest", "effects.pak"] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        let mut seen = Vec::new();
        let faults = each_loose(&dir, |name, bytes| {
            seen.push((name.to_string(), String::from_utf8(bytes.to_vec()).unwrap()));
            if name == "b" {
                Err("no good".into())
            } else {
                Ok(())
            }
        });
        let names: Vec<&str> = seen.iter().map(|(n, _)| &**n).collect();
        assert_eq!(names, ["a", "b", "c"]);
        assert_eq!(seen[0].1, "a.pak");
        assert_eq!(faults.len(), 1);
        assert_eq!(faults[0].to_string(), "b: no good");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(each_loose(&dir, |_, _| Ok(())).is_empty());
    }
}
