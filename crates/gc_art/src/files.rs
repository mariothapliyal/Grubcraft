//! The art files that lie beside the game: compressed packs too big to build
//! into it (docs/52, "Shipping the packs beside the game").
//!
//! The program carries the list of those it was built with ([`list`]), and
//! looks for them where the bundles put them ([`folder`]). While the list is
//! empty, as it is until art is first released, a checkout's own packs in
//! `assets/revamp/` are read instead, as they are: a new bake shows at the
//! next start, with nothing to compress and nothing to build.

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use gc_assets::shipped::{self, ArtFile, FRAME};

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
pub struct Aligned {
    words: Vec<u128>,
    len: usize,
}

impl Aligned {
    fn new(len: usize) -> Aligned {
        Aligned {
            words: vec![0; len.div_ceil(16)],
            len,
        }
    }

    /// A copy of a file, or what is wrong with it.
    fn read(path: &Path) -> Result<Aligned, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        Ok(Aligned::copy(&bytes))
    }

    /// A file's length, with only `ranges` of its bytes.
    fn read_part(path: &Path, ranges: &[Range<usize>]) -> Result<Aligned, String> {
        let mut from = File::open(path).map_err(read_fault)?;
        let len = from.metadata().map_err(read_fault)?.len() as usize;
        let mut pack = Aligned::new(len);
        for range in ranges {
            let to = pack.bytes_mut().get_mut(range.clone()).ok_or(DAMAGED)?;
            (from.seek(SeekFrom::Start(range.start as u64))).map_err(read_fault)?;
            from.read_exact(to).map_err(read_fault)?;
        }
        Ok(pack)
    }

    fn copy(bytes: &[u8]) -> Aligned {
        let mut pack = Aligned::new(bytes.len());
        pack.bytes_mut().copy_from_slice(bytes);
        pack
    }

    /// Its bytes for good, for what is read as long as the game runs.
    pub fn keep(self) -> &'static [u8] {
        Box::leak(Box::new(self)).bytes()
    }

    pub fn bytes(&self) -> &[u8] {
        &bytemuck::cast_slice(&self.words)[..self.len]
    }

    fn bytes_mut(&mut self) -> &mut [u8] {
        &mut bytemuck::cast_slice_mut(&mut self.words)[..self.len]
    }
}

impl AsRef<[u8]> for Aligned {
    fn as_ref(&self) -> &[u8] {
        self.bytes()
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
        match opened(name) {
            Some(open) => open.whole(file),
            None => unpack(&folder(), file),
        }
        .map(Some)
    } else {
        let dir = loose().filter(|_| files.is_empty());
        let dir = dir.map(|dir| dir.join(folder_name));
        dir.map_or(Ok(None), |dir| match which {
            Apart::Portraits => loose_portraits(&dir),
            _ => {
                let path = Some(dir.join(format!("{name}.pak"))).filter(|p| p.exists());
                path.map(|p| Aligned::read(&p)).transpose()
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
    Ok(Some(Aligned::copy(&pack)))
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
            let done = Aligned::read(path).and_then(|pack| then(&name, pack.bytes()));
            done.err().map(|why| Fault {
                name: name.into(),
                why,
            })
        })
        .collect()
}

/// The pack `name` of soldiers and buildings again, once [`each`] has read it,
/// but only what lies in `ranges` of it: the rest may be zeros, which take no
/// memory. For taking a few models out of a pack of many.
pub fn part(name: &str, ranges: &[Range<usize>]) -> Result<Aligned, String> {
    let files = list();
    if files.is_empty() {
        let dir = loose().ok_or("no art files")?;
        return Aligned::read_part(&dir.join(format!("{name}.pak")), ranges);
    }
    let file = files.iter().find(|f| f.name == name).ok_or("not listed")?;
    match opened(name) {
        Some(open) => open.part(file, ranges),
        None => unpack(&folder(), file),
    }
}

/// An art file that was whole when it was first unpacked. It stays open as
/// long as the game runs, for models are taken from it all the while, and an
/// update puts other files in its place meanwhile: this one can still be read
/// then, moved or gone.
struct Open {
    file: Mutex<File>,
    /// Where each of its frames starts, and its end.
    starts: Vec<u64>,
}

/// The files open so far, by their names in the list.
fn all_open() -> &'static Mutex<HashMap<String, Arc<Open>>> {
    static OPEN: LazyLock<Mutex<HashMap<String, Arc<Open>>>> = LazyLock::new(Mutex::default);
    &OPEN
}

fn opened(name: &str) -> Option<Arc<Open>> {
    (all_open().lock().expect("the open files"))
        .get(name)
        .cloned()
}

/// Read `file` from `folder` and unpack it, and keep it open.
fn unpack(folder: &Path, file: &ArtFile) -> Result<Aligned, String> {
    let mut from = File::open(folder.join(file.file_name())).map_err(read_fault)?;
    let (pack, starts) = unpack_whole(&mut from, file)?;
    let open = Open {
        file: Mutex::new(from),
        starts,
    };
    (all_open().lock().expect("the open files")).insert(file.name.clone(), Arc::new(open));
    Ok(pack)
}

/// Unpack `file`, which is `from`, a frame to a thread, and say where each
/// frame starts. Damage shows in a frame's checksum; the hash of the whole is
/// for downloads.
fn unpack_whole(from: &mut File, file: &ArtFile) -> Result<(Aligned, Vec<u64>), String> {
    // The size is the list's, so it is no more than was built into the game.
    if from.metadata().map_err(read_fault)?.len() != file.packed {
        return Err(DAMAGED.into());
    }
    let mut bytes = vec![0; file.packed as usize];
    from.seek(SeekFrom::Start(0)).map_err(read_fault)?;
    from.read_exact(&mut bytes).map_err(read_fault)?;
    let mut pack = Aligned::new(file.unpacked as usize);
    let mut starts = vec![0];
    let mut rest = &bytes[..];
    let mut frames = Vec::new();
    for to in pack.bytes_mut().chunks_mut(FRAME) {
        let len = zstd::zstd_safe::find_frame_compressed_size(rest).map_err(|_| DAMAGED)?;
        let (frame, after) = rest.split_at_checked(len).ok_or(DAMAGED)?;
        rest = after;
        starts.push((bytes.len() - rest.len()) as u64);
        frames.push((frame, to));
    }
    if !rest.is_empty() || !unpack_frames(frames) {
        return Err(DAMAGED.into());
    }
    Ok((pack, starts))
}

impl Open {
    /// `file`, which this is, unpacked again.
    fn whole(&self, file: &ArtFile) -> Result<Aligned, String> {
        let mut from = self.file.lock().map_err(|_| DAMAGED)?;
        unpack_whole(&mut from, file).map(|(pack, _)| pack)
    }

    /// The same of the frames that hold `ranges` of the pack alone.
    fn part(&self, file: &ArtFile, ranges: &[Range<usize>]) -> Result<Aligned, String> {
        let mut pack = Aligned::new(file.unpacked as usize);
        let mut frames = Vec::new();
        let mut from = self.file.lock().map_err(|_| DAMAGED)?;
        for (n, to) in pack.bytes_mut().chunks_mut(FRAME).enumerate() {
            let own = n * FRAME..n * FRAME + to.len();
            let holds = |r: &Range<usize>| r.start < own.end && own.start < r.end;
            if !ranges.iter().any(holds) {
                continue;
            }
            let (start, end) = (self.starts[n], self.starts[n + 1]);
            let mut frame = vec![0; (end - start) as usize];
            (from.seek(SeekFrom::Start(start))).map_err(read_fault)?;
            from.read_exact(&mut frame).map_err(read_fault)?;
            frames.push((frame, to));
        }
        drop(from);
        if unpack_frames(frames) {
            Ok(pack)
        } else {
            Err(DAMAGED.into())
        }
    }
}

/// Unpack each frame into its place, a frame to a thread; false when one is
/// damaged.
fn unpack_frames<F: AsRef<[u8]> + Send>(frames: Vec<(F, &mut [u8])>) -> bool {
    let frames: Vec<_> = frames.into_iter().map(Mutex::new).collect();
    let next = AtomicUsize::new(0);
    let work = || {
        while let Some(frame) = frames.get(next.fetch_add(1, Ordering::Relaxed)) {
            let (from, to) = &mut *frame.lock().expect("each frame is one thread's");
            if zstd::bulk::decompress_to_buffer(from.as_ref(), to).ok() != Some(to.len()) {
                return false;
            }
        }
        true
    };
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|s| {
        let all: Vec<_> = (1..threads.min(frames.len()))
            .map(|_| s.spawn(work))
            .collect();
        let mine = work();
        // Every thread is waited for, whatever the others found.
        (all.into_iter()).fold(mine, |whole, t| t.join().unwrap_or(false) && whole)
    })
}

/// What is said of a file that is not as it was packed.
const DAMAGED: &str = "damaged";

fn read_fault(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "missing".into(),
        _ => e.to_string(),
    }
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
        // A part of it has the frames asked for, and no others.
        let open = opened("wild").unwrap();
        assert_eq!(open.starts.last(), Some(&file.packed));
        for ranges in [
            &[5..9, 40..FRAME][..],
            &[FRAME - 1..FRAME, FRAME..FRAME + 1],
            &[],
        ] {
            let got = open.part(&file, ranges).unwrap();
            for (n, frame) in got.bytes().chunks(FRAME).enumerate() {
                let own = n * FRAME;
                let asked = ranges.iter().any(|r| r.start < own + FRAME && r.end > own);
                let same = if asked {
                    frame == &pack[own..][..frame.len()]
                } else {
                    frame.iter().all(|&b| b == 0)
                };
                assert!(same, "frame {n} for {ranges:?}");
            }
        }
        // An update moves it away while the game plays.
        let old = dir.join("wild.old");
        std::fs::rename(&path, &old).unwrap();
        std::fs::remove_file(&old).unwrap();
        let first = open.part(&file, std::slice::from_ref(&(0..9))).unwrap();
        assert!(first.bytes()[..FRAME] == pack[..FRAME], "the first frame");
        assert!(open.whole(&file).unwrap().bytes() == pack, "all of it");
        assert_eq!(why(&file).as_deref(), Some("missing"));
        std::fs::write(&path, &bytes).unwrap();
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
        let part = Aligned::read_part(&dir.join("c.pak"), &[0..1, 3..5]).unwrap();
        assert_eq!(part.bytes(), b"c\0\0ak");
        assert!(Aligned::read_part(&dir.join("c.pak"), &[0..1, 3..6]).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(each_loose(&dir, |_, _| Ok(())).is_empty());
    }
}
