//! Updating the installed game in place from a published zip (docs/10,
//! Updates).
//!
//! The game (`gc_game::updater`) decides what to install and where from;
//! this is the mechanism: download a zip ([`download`]), check it
//! ([`verify`]), unpack it beside the install and swap the new files in
//! ([`Install::apply`]). The running copy keeps going on the old files (both systems
//! let a running program's files be renamed), and the game then starts the
//! new copy and quits. The new copy clears away the old files once it is
//! drawing ([`Install::clean_up`]): until then the old one is still there.
//!
//! Downloading and unpacking use the tools every Mac and Windows 10 PC has
//! (`curl`, and `ditto` on the Mac or `tar` on Windows), as the clipboard
//! uses `pbcopy`: no TLS or zip code goes into the game, and the system's
//! own certificates are used.
//!
//! What moves on each system:
//! - **Mac:** the whole `Grubcraft.app`. The new bundle is unpacked into
//!   `.Grubcraft-update` beside it; the running bundle is renamed to
//!   `.Grubcraft-old.app` and the new one takes its name.
//! - **Windows:** the files of the `Grubcraft` folder one by one
//!   (`grubcraft.exe` with `dxcompiler.dll` and `dxil.dll` beside it, which
//!   must always match). Each file that is replaced is first renamed to
//!   `<name>.old`; if any step fails, every file is put back as it was.
//!   The `.old` files are listed in `.update-old.txt`, and only those are
//!   removed later.
//!
//! The art files beside the game ([`Install::art_dir`]) are named after what
//! is in them, so one that both versions have is never downloaded again: on
//! the Mac it is linked into the new bundle, on Windows it stays where it is
//! ([`Install::apply_with_art`]).

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// `curl`, by its full path where the system has one, so no other `curl`
/// earlier on the PATH is picked up.
fn curl() -> Command {
    tool(if cfg!(target_os = "macos") {
        PathBuf::from("/usr/bin/curl")
    } else if cfg!(windows) {
        system32("curl.exe")
    } else {
        // Only the tests: the game does not update itself on Linux.
        "curl".into()
    })
}

fn system32(name: &str) -> PathBuf {
    let root =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    root.join("System32").join(name)
}

/// A command for a helper tool, without a console window flashing up on
/// Windows (the released exe has none of its own).
fn tool(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.stdin(Stdio::null());
    command
}

/// Where the update rehearsal's stand-in server is
/// (`scripts/update-rehearsal.py`): this computer. Nothing else is asked
/// without HTTPS.
const REHEARSAL: &str = "http://127.0.0.1:";

/// Ask `curl` for `url` over HTTPS only, following GitHub's redirect to its
/// file store, failing on an HTTP error.
fn curl_get(url: &str) -> Command {
    let mut command = curl();
    // First of all: no settings file of curl's, which could send it
    // elsewhere or turn its checks off.
    command.arg("--disable");
    let protocol = if url.starts_with(REHEARSAL) {
        "=http"
    } else {
        "=https"
    };
    command.args([
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        protocol,
    ]);
    command.args(["--connect-timeout", "30"]);
    // Give up on a download that stalls (under 1 KB/s for a minute).
    command.args(["--speed-limit", "1024", "--speed-time", "60"]);
    command.arg(url);
    command
}

/// The text at `url` (a small file: `build.txt`).
pub fn fetch_text(url: &str) -> Result<String, String> {
    let out = curl_get(url)
        .args(["--max-time", "60", "--retry", "3"])
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("could not run curl: {e}"))?;
    if !out.status.success() {
        return Err(curl_error(&out.stderr));
    }
    String::from_utf8(out.stdout).map_err(|_| "the build file is not text".into())
}

/// How often a download is tried again without a byte more coming, and in
/// all, before it is given up.
const FRUITLESS_TRIES: u32 = 5;
const TRIES: u32 = 50;

/// Why [`fetch_part`] ended early.
enum Cut {
    /// The game is closing.
    Stopped,
    /// Trying again won't help (the disk is full, say).
    Hopeless(String),
    /// The connection dropped, or the server had a bad moment.
    Dropped(String),
}

/// Download `piece` from `url` into the folder `dir`, calling `progress`
/// with the bytes so far a few times a second, and check it. A dropped
/// connection is taken up again where it broke off, and what a try left
/// (even one before the game was closed) is gone on with. Setting `stop` ends
/// the download (and fails it).
pub fn download(
    url: &str,
    piece: &Piece,
    dir: &Path,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    let part = dir.join(piece.part_name());
    let resumed = part.exists();
    get_whole(url, piece, &part, stop, progress)?;
    let mut checked = verify(&part, piece.size, &piece.sha256);
    if checked.is_err() && resumed {
        // What an earlier try left may have been the fault: once more, all
        // of it.
        let _ = fs::remove_file(&part);
        get_whole(url, piece, &part, stop, progress)?;
        checked = verify(&part, piece.size, &piece.sha256);
    }
    if let Err(e) = checked {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    let to = dir.join(&piece.name);
    let _ = fs::remove_file(&to);
    fs::rename(&part, &to).map_err(|e| format!("could not keep the download: {e}"))
}

/// Fetch `piece` from `url` into `part`, on from what is there, until it has
/// its size.
fn get_whole(
    url: &str,
    piece: &Piece,
    part: &Path,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), String> {
    let (mut fruitless, mut tries) = (0, 0);
    loop {
        let had = len(part);
        if had >= piece.size {
            break;
        }
        let why = match fetch_part(url, part, stop, progress) {
            Ok(()) => break,
            Err(Cut::Stopped) => return Err("the download was stopped".into()),
            Err(Cut::Hopeless(why)) => return Err(why),
            Err(Cut::Dropped(why)) => why,
        };
        tries += 1;
        fruitless = if len(part) > had { 0 } else { fruitless + 1 };
        if fruitless == FRUITLESS_TRIES || tries == TRIES {
            return Err(why);
        }
        let until = Instant::now() + Duration::from_secs(u64::from(fruitless) + 1);
        while Instant::now() < until && !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    progress(len(part));
    Ok(())
}

fn len(file: &Path) -> u64 {
    fs::metadata(file).map_or(0, |m| m.len())
}

/// Fetch what `part` lacks of the file at `url`, onto its end.
fn fetch_part(
    url: &str,
    part: &Path,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), Cut> {
    let mut child = curl_get(url)
        .args(["--continue-at", "-"])
        .arg("--output")
        .arg(part)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Cut::Hopeless(format!("could not run curl: {e}")))?;
    let mut stderr = child.stderr.take();
    // A thread reads curl's errors, so a full pipe can't stall it.
    let errors = std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(e) = &mut stderr {
            let _ = e.read_to_end(&mut text);
        }
        text
    });
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if stop.load(Ordering::Relaxed) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Cut::Stopped);
            }
            Ok(None) => {
                progress(len(part));
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(Cut::Hopeless(format!("curl stopped: {e}")));
            }
        }
    };
    let errors = errors.join().unwrap_or_default();
    if status.success() {
        return Ok(());
    }
    let why = curl_error(&errors);
    Err(match status.code() {
        // It could not write: most likely the disk is full.
        Some(23) => Cut::Hopeless(why),
        // The server can't go on from the middle: start over.
        Some(33) => {
            let _ = fs::remove_file(part);
            Cut::Dropped(why)
        }
        _ => Cut::Dropped(why),
    })
}

/// Delete the files in the downloads folder `dir` that are not of `wanted`,
/// whole or in part: what an older update left.
pub fn clear_others(dir: &Path, wanted: &[Piece]) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !(wanted.iter()).any(|p| name == p.name || name == p.part_name()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// How many of the bytes of `pieces` are still to be downloaded into `dir`.
pub fn left_to_fetch(pieces: &[Piece], dir: &Path) -> u64 {
    let left = |p: &Piece| {
        let have = len(&dir.join(&p.name)).max(len(&dir.join(p.part_name())));
        p.size.saturating_sub(have)
    };
    pieces.iter().map(left).sum()
}

/// Bytes free for this user on the disk `dir` is on, if the system says.
#[cfg(not(windows))]
fn free_space(dir: &Path) -> Option<u64> {
    let out = tool("/bin/df").arg("-Pk").arg(dir).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    // Filesystem 1024-blocks Used Available Capacity Mounted-on, of which
    // only the first and the last can hold spaces.
    let line = text.lines().nth(1)?;
    let words: Vec<&str> = line.split_whitespace().collect();
    let percent = words.iter().position(|w| w.ends_with('%'))?;
    let blocks: u64 = words.get(percent.checked_sub(1)?)?.parse().ok()?;
    Some(blocks * 1024)
}

#[cfg(windows)]
fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    // SAFETY: `wide` ends with a zero, and `free` outlives the call; the
    // other two may be null.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

/// The right to change this player's installed game and its downloads: one
/// running copy at a time has it, until this is dropped or the copy ends.
pub struct Claim(#[allow(dead_code)] fs::File);

/// Take the [`Claim`], for which the file `lock` stands. None when it is
/// taken.
pub fn claim(lock: &Path) -> Option<Claim> {
    fs::create_dir_all(lock.parent()?).ok()?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        // Nobody else can open it meanwhile.
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    let file = options.open(lock).ok()?;
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        unsafe extern "C" {
            fn flock(fd: i32, operation: i32) -> i32;
        }
        /// `LOCK_EX | LOCK_NB`, on the Mac and on Linux.
        const NOW_OR_NOT: i32 = 2 | 4;
        // SAFETY: the descriptor is open for as long as `file` is.
        if unsafe { flock(file.as_raw_fd(), NOW_OR_NOT) } != 0 {
            return None;
        }
    }
    Some(Claim(file))
}

/// Fail, in words for the player, unless the disk `dir` is on has `need`
/// bytes free. One that can't be asked is taken to have them.
pub fn check_room(dir: &Path, need: u64) -> Result<(), String> {
    match free_space(dir) {
        Some(free) if free < need => Err(format!(
            "it needs {} MB free on the disk, and there are {}",
            need.div_ceil(1_000_000),
            free / 1_000_000
        )),
        _ => Ok(()),
    }
}

/// curl's own words, or a plain line when it said nothing.
fn curl_error(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let text = text.trim().trim_start_matches("curl: ");
    if text.is_empty() {
        "the download failed".into()
    } else {
        format!("the download failed ({text})")
    }
}

/// The SHA-256 of the file at `path`, in lower-case hex.
fn sha256_file(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let mut hex = String::with_capacity(64);
    for b in hash.finalize() {
        let _ = write!(hex, "{b:02x}");
    }
    Ok(hex)
}

/// Check a downloaded zip: its size in bytes and its SHA-256 (lower-case
/// hex).
pub fn verify(zip: &Path, size: u64, sha256: &str) -> Result<(), String> {
    let got = fs::metadata(zip)
        .map_err(|e| format!("the download is missing: {e}"))?
        .len();
    if got != size {
        return Err(format!(
            "the download is {got} bytes, not the {size} it should be"
        ));
    }
    let sum = sha256_file(zip).map_err(|e| format!("could not read the download: {e}"))?;
    if sum != sha256 {
        return Err("the download does not match its checksum".into());
    }
    Ok(())
}

/// A file to download, and how to know it is whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub name: String,
    pub size: u64,
    /// Lower-case hex.
    pub sha256: String,
}

impl Piece {
    /// What it is called while it downloads. Its checksum is in the name:
    /// the zips of two builds have the same one, and must not be mixed.
    fn part_name(&self) -> String {
        let sum = self.sha256.get(..16).unwrap_or(&self.sha256);
        format!("{}.{sum}.part", self.name)
    }

    fn is_whole_in(&self, dir: &Path) -> bool {
        verify(&dir.join(&self.name), self.size, &self.sha256).is_ok()
    }
}

/// Which of `pieces` are missing from `dir`, or not what they should be.
pub fn lacking(pieces: &[Piece], dir: &Path) -> Vec<Piece> {
    use std::sync::atomic::AtomicUsize;
    let whole: Vec<AtomicBool> = pieces.iter().map(|_| AtomicBool::new(false)).collect();
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|s| {
        for _ in 0..threads.min(pieces.len()) {
            s.spawn(|| {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    let Some(piece) = pieces.get(k) else { break };
                    whole[k].store(piece.is_whole_in(dir), Ordering::Relaxed);
                }
            });
        }
    });
    (pieces.iter().zip(whole))
        .filter(|(_, whole)| !whole.load(Ordering::Relaxed))
        .map(|(piece, _)| piece.clone())
        .collect()
}

/// Move a file, to another disk if need be.
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)?;
    let _ = fs::remove_file(from);
    Ok(())
}

/// Unpack `zip` into the folder `into` (made if missing).
fn unpack(zip: &Path, into: &Path) -> Result<(), String> {
    fs::create_dir_all(into).map_err(|e| format!("could not make {}: {e}", into.display()))?;
    let mut command = if cfg!(target_os = "macos") {
        // ditto keeps the bundle's permissions and code signature intact.
        let mut c = tool("/usr/bin/ditto");
        c.arg("-x").arg("-k").arg(zip).arg(into);
        c
    } else {
        // Windows 10's own tar (bsdtar) reads zips; Git's GNU tar can't, so
        // the full path.
        let mut c = tool(system32("tar.exe"));
        c.arg("-x").arg("-f").arg(zip).arg("-C").arg(into);
        c
    };
    let out = command
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("could not run the unzip tool: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let why = String::from_utf8_lossy(&out.stderr);
        Err(format!("could not unpack the update ({})", why.trim()))
    }
}

/// How the game is installed: a Mac app bundle, or a folder of files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Bundle,
    Folder,
}

/// The installed game, found from the running executable.
#[derive(Debug)]
pub struct Install {
    /// `Grubcraft.app` (the bundle) or the folder holding `grubcraft.exe`.
    pub root: PathBuf,
    pub layout: Layout,
}

/// The executable's name in the Windows zip.
const WINDOWS_EXE: &str = "grubcraft.exe";
/// The bundle's executable, inside `Contents/MacOS`.
const MAC_EXE: &str = "grubcraft";
/// Beside the bundle: where the new one is unpacked, and the old one goes.
const MAC_STAGE: &str = ".Grubcraft-update";
const MAC_OLD: &str = ".Grubcraft-old.app";
/// In the folder: where the new files are unpacked, and the list of
/// replaced files left to remove.
const FOLDER_STAGE: &str = ".update";
const FOLDER_OLD_LIST: &str = ".update-old.txt";

impl Install {
    /// The install the running executable belongs to.
    pub fn current() -> Result<Install, String> {
        let exe = std::env::current_exe().map_err(|e| format!("could not find the game: {e}"))?;
        // The Mac's real path, past any link. Not on Windows, where it
        // would be a `\\?\` path that tar and the working folder dislike.
        let exe = if cfg!(target_os = "macos") {
            exe.canonicalize().unwrap_or(exe)
        } else {
            exe
        };
        Install::of_exe(&exe, cfg!(target_os = "macos"))
    }

    /// The install holding `exe`: on the Mac (`mac`) the bundle around it,
    /// elsewhere its folder.
    fn of_exe(exe: &Path, mac: bool) -> Result<Install, String> {
        if mac {
            let bundle = exe
                .parent()
                .filter(|p| p.ends_with("Contents/MacOS"))
                .and_then(Path::parent)
                .and_then(Path::parent)
                .filter(|b| b.extension().is_some_and(|e| e == "app"));
            let Some(bundle) = bundle else {
                return Err("the game is not running from Grubcraft.app".into());
            };
            // A quarantined app opened where it was unzipped runs from a
            // read-only copy macOS makes ("App Translocation").
            if bundle
                .components()
                .any(|c| c.as_os_str() == "AppTranslocation")
            {
                return Err("macOS runs this copy read-only. Move Grubcraft.app into \
                            Applications, open it from there, then update"
                    .into());
            }
            Ok(Install {
                root: bundle.to_path_buf(),
                layout: Layout::Bundle,
            })
        } else {
            let root = exe.parent().ok_or("the game's folder is unknown")?;
            Ok(Install {
                root: root.to_path_buf(),
                layout: Layout::Folder,
            })
        }
    }

    /// The folder the install sits in (the bundle's) or is (the folder).
    fn home(&self) -> &Path {
        match self.layout {
            Layout::Bundle => self.root.parent().unwrap_or(&self.root),
            Layout::Folder => &self.root,
        }
    }

    fn stage(&self) -> PathBuf {
        self.home().join(match self.layout {
            Layout::Bundle => MAC_STAGE,
            Layout::Folder => FOLDER_STAGE,
        })
    }

    /// The folder of art files (as `gc_art::files::folder_of` has it).
    pub fn art_dir(&self) -> PathBuf {
        self.root.join(self.art_path())
    }

    /// The same, from the bundle or the folder.
    fn art_path(&self) -> &'static Path {
        Path::new(match self.layout {
            Layout::Bundle => "Contents/Resources/art",
            Layout::Folder => "art",
        })
    }

    /// Unpack `zip` beside the install and swap it in. On failure the
    /// install is left as it was.
    pub fn apply(&self, zip: &Path) -> Result<(), String> {
        self.apply_with(zip, |_| Ok(()))
    }

    /// The same for a `zip` without its art files, which are `art`: those
    /// the install was [`lacking`] are in the folder `fetched`, which is
    /// left as it is, and the rest are the install's own.
    pub fn apply_with_art(
        &self,
        zip: &Path,
        art: &[Piece],
        lacking: &[Piece],
        fetched: &Path,
    ) -> Result<(), String> {
        self.apply_with(zip, |new| self.stage_art(new, art, lacking, fetched))
    }

    fn apply_with(
        &self,
        zip: &Path,
        finish: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        let stage = self.stage();
        let _ = fs::remove_dir_all(&stage);
        let result = unpack(zip, &stage)
            .and_then(|()| finish(&stage.join(self.name_in_zip())))
            .map(|()| settle(&stage))
            .and_then(|()| self.swap_in(&stage));
        let _ = fs::remove_dir_all(&stage);
        result
    }

    /// What the zip calls the bundle or the folder.
    fn name_in_zip(&self) -> &'static str {
        match self.layout {
            Layout::Bundle => "Grubcraft.app",
            Layout::Folder => "Grubcraft",
        }
    }

    /// Put the files `art` in the unpacked install `new`.
    fn stage_art(
        &self,
        new: &Path,
        art: &[Piece],
        lacking: &[Piece],
        fetched: &Path,
    ) -> Result<(), String> {
        let (to, own) = (new.join(self.art_path()), self.art_dir());
        let put = |piece: &Piece| {
            // Only what was asked for: anything else there is a leftover.
            let from = if lacking.contains(piece) {
                fetched
            } else {
                &own
            };
            let (from, to) = (from.join(&piece.name), to.join(&piece.name));
            // Linked, the file is in both and takes no more room, and what
            // was fetched is still there if the swap fails.
            fs::hard_link(&from, &to).or_else(|_| fs::copy(&from, &to).map(drop))
        };
        fs::create_dir_all(&to)
            .and_then(|()| art.iter().try_for_each(put))
            .map_err(|e| format!("could not put the art files together: {e}"))
    }

    /// Put the art files in the folder `fetched` in the place of the
    /// install's own, which are missing or damaged.
    pub fn replace_art(&self, art: &[Piece], fetched: &Path) -> Result<(), String> {
        let dir = self.art_dir();
        let put = |piece: &Piece| {
            let to = dir.join(&piece.name);
            if to.exists() {
                fs::remove_file(&to)?;
            }
            move_file(&fetched.join(&piece.name), &to)
        };
        fs::create_dir_all(&dir)
            .and_then(|()| art.iter().try_for_each(put))
            .map_err(|e| denied(&e, &self.root))
    }

    /// Swap in the unpacked zip at `stage`.
    fn swap_in(&self, stage: &Path) -> Result<(), String> {
        match self.layout {
            Layout::Bundle => {
                let new = stage.join(self.name_in_zip());
                if !new.join("Contents/MacOS").join(MAC_EXE).is_file() {
                    return Err("the update holds no Grubcraft.app".into());
                }
                swap_bundle(&new, &self.root, &self.home().join(MAC_OLD))
            }
            Layout::Folder => {
                let new = stage.join(self.name_in_zip());
                if !new.join(WINDOWS_EXE).is_file() {
                    return Err(format!("the update holds no {WINDOWS_EXE}"));
                }
                dropped_art(&new.join(self.art_path()), &self.art_dir())
                    .and_then(|dropped| swap_files(&new, &self.root, &dropped))
                    .map_err(|e| denied(&e, &self.root))
            }
        }
    }

    /// Start the installed game as a new process (after [`Install::apply`]).
    pub fn relaunch(&self) -> Result<(), String> {
        let spawned = match self.layout {
            // `-n`: a new instance, though this one still runs.
            Layout::Bundle => {
                let mut open = tool("/usr/bin/open");
                open.arg("-n").arg(&self.root);
                // `open` starts it without this copy's environment; only a
                // test run sets another settings folder.
                if let Some(settings) = std::env::var_os("GRUBCRAFT_SETTINGS") {
                    let mut set = std::ffi::OsString::from("GRUBCRAFT_SETTINGS=");
                    set.push(settings);
                    open.arg("--env").arg(set);
                }
                open.spawn()
            }
            Layout::Folder => tool(self.root.join(WINDOWS_EXE))
                .current_dir(&self.root)
                .spawn(),
        };
        spawned
            .map(drop)
            .map_err(|e| format!("could not start the new version: {e}"))
    }

    /// Remove what an earlier update left: the old bundle or the old files,
    /// and any unpacked update. A swap of files that was cut short (the
    /// power went) is taken back instead. Whatever is still in use (the
    /// previous copy may still be closing) is left for the next try. True
    /// when nothing is left. Only with the [`Claim`].
    pub fn clean_up(&self, _: &Claim) -> bool {
        let stage = self.stage();
        let _ = fs::remove_dir_all(&stage);
        let stage_gone = !stage.exists();
        match self.layout {
            Layout::Bundle => {
                let old = self.home().join(MAC_OLD);
                let _ = fs::remove_dir_all(&old);
                stage_gone && !old.exists()
            }
            Layout::Folder => {
                let list_path = self.root.join(FOLDER_OLD_LIST);
                let Ok(list) = fs::read_to_string(&list_path) else {
                    return stage_gone;
                };
                // Only files the update renamed, inside the folder.
                let mut old: Vec<&Path> = (list.lines().map(Path::new))
                    .filter(|p| {
                        p.starts_with(&self.root) && p.extension().is_some_and(|e| e == "old")
                    })
                    .collect();
                // The program was swapped last, and its old file goes last:
                // while that is there, the swap was finished.
                let program = old_name(&self.root.join(WINDOWS_EXE));
                old.sort_by_key(|p| *p == program);
                let finished = program.exists();
                let mut all_gone = true;
                for old in old {
                    if finished && (all_gone || old != program) {
                        let _ = fs::remove_file(old);
                    } else if !finished && old.exists() {
                        let to = old.with_extension("");
                        let _ = fs::remove_file(&to);
                        let _ = fs::rename(old, &to);
                    }
                    all_gone &= !old.exists();
                }
                if all_gone {
                    let _ = fs::remove_file(&list_path);
                }
                stage_gone && all_gone
            }
        }
    }
}

/// A player-facing reason for a failed swap: no write access is the usual
/// one (an install in Program Files or a read-only disk image).
fn denied(e: &io::Error, root: &Path) -> String {
    // EPERM on the Mac: its App Management privacy setting stops one app
    // changing another (EACCES is plain file permissions).
    if cfg!(target_os = "macos") && e.raw_os_error() == Some(1) {
        return "macOS stopped Grubcraft changing itself. Allow Grubcraft in System \
                Settings, Privacy & Security, App Management, then try again"
            .into();
    }
    if e.kind() == io::ErrorKind::PermissionDenied {
        format!(
            "Grubcraft may not change its own files in {}. Move the game to a folder \
             you own (your Desktop or Documents), then update",
            root.display()
        )
    } else {
        format!("could not swap in the new files: {e}")
    }
}

/// Have the disk really hold the files under `dir`, so that the power going
/// just after the swap doesn't leave empty ones. As far as the system lets.
fn settle(dir: &Path) {
    for file in files_under(dir).unwrap_or_default() {
        // Windows wants the right to write for this.
        if let Ok(file) = fs::OpenOptions::new().write(true).open(dir.join(file)) {
            let _ = file.sync_all();
        }
    }
}

/// Have the two paths change places in one step, where the disk can.
#[cfg(target_os = "macos")]
fn exchange(a: &Path, b: &Path) -> io::Result<()> {
    use std::ffi::{CString, c_char};
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn renamex_np(from: *const c_char, to: *const c_char, flags: u32) -> i32;
    }
    const RENAME_SWAP: u32 = 2;
    let (a, b) = (
        CString::new(a.as_os_str().as_bytes())?,
        CString::new(b.as_os_str().as_bytes())?,
    );
    // SAFETY: both are strings that end with a zero and outlive the call.
    match unsafe { renamex_np(a.as_ptr(), b.as_ptr(), RENAME_SWAP) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

#[cfg(not(target_os = "macos"))]
fn exchange(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Swap the bundle `new` in at `root`, moving the running one to `old`.
fn swap_bundle(new: &Path, root: &Path, old: &Path) -> Result<(), String> {
    let _ = fs::remove_dir_all(old);
    // In one step, so there is a Grubcraft.app whenever the power goes.
    if exchange(new, root).is_ok() {
        return fs::rename(new, old).map_err(|e| {
            let _ = exchange(new, root);
            denied(&e, root)
        });
    }
    fs::rename(root, old).map_err(|e| denied(&e, root))?;
    if let Err(e) = fs::rename(new, root) {
        // Put the running bundle back.
        let _ = fs::rename(old, root);
        return Err(denied(&e, root));
    }
    Ok(())
}

/// Every file under `dir`, as paths relative to it.
fn files_under(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut todo = vec![PathBuf::new()];
    while let Some(rel) = todo.pop() {
        for entry in fs::read_dir(dir.join(&rel))? {
            let entry = entry?;
            let rel = rel.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                todo.push(rel);
            } else {
                out.push(rel);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// `path` with `.old` added to its name.
fn old_name(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".old");
    PathBuf::from(name)
}

/// The art files in the folder `own` that the version whose art is in `new`
/// does not have.
fn dropped_art(new: &Path, own: &Path) -> io::Result<Vec<PathBuf>> {
    if !own.is_dir() {
        return Ok(Vec::new());
    }
    let ours = |name: &Path| name.to_string_lossy().ends_with(".pak.zst");
    let names = files_under(own)?.into_iter();
    Ok(names
        .filter(|name| ours(name) && !new.join(name).exists())
        .map(|name| own.join(name))
        .collect())
}

/// Move every file of the folder `new` into `root`, the program last,
/// renaming each file it replaces to `<name>.old`, and each of `dropped` too.
/// All or nothing: on an error every file is put back, and if the power goes
/// the next clean-up does it ([`Install::clean_up`]), by the list of the
/// `.old` files that is written first.
fn swap_files(new: &Path, root: &Path, dropped: &[PathBuf]) -> io::Result<()> {
    let mut files = files_under(new)?;
    files.sort_by_key(|f| f == Path::new(WINDOWS_EXE));
    let replaced = (files.iter().map(|f| root.join(f))).filter(|f| f.exists());
    let mut list = String::new();
    for file in dropped.iter().cloned().chain(replaced) {
        let old = old_name(&file);
        // A leftover from an earlier update; if it is still in use this
        // update can't go ahead.
        if old.exists() {
            fs::remove_file(&old)?;
        }
        list.push_str(&format!("{}\n", old.display()));
    }
    let list_path = root.join(FOLDER_OLD_LIST);
    crate::fsutil::write_durable(&list_path, list.as_bytes())?;

    // What was done: each file moved in, and where the one it replaced went.
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let result = (|| {
        for file in dropped {
            let to = old_name(file);
            fs::rename(file, &to)?;
            done.push((file.clone(), Some(to)));
        }
        for rel in &files {
            let dest = root.join(rel);
            let mut old = None;
            if dest.exists() {
                let to = old_name(&dest);
                fs::rename(&dest, &to)?;
                old = Some(to);
            } else if let Some(dir) = dest.parent() {
                fs::create_dir_all(dir)?;
            }
            // Recorded before the move, so a failed move restores `old`.
            done.push((dest.clone(), old));
            fs::rename(new.join(rel), &dest)?;
        }
        Ok(())
    })();
    if result.is_err() {
        for (dest, old) in done.into_iter().rev() {
            let _ = fs::remove_file(&dest);
            if let Some(old) = old {
                let _ = fs::rename(&old, &dest);
            }
        }
        let _ = fs::remove_file(&list_path);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gc-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The claim, as a test's clean-up holds it.
    fn held(dir: &Path) -> Claim {
        claim(&dir.join("lock")).expect("nobody has it")
    }

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn finds_the_install_from_the_exe() {
        let mac = Install::of_exe(
            Path::new("/Applications/Grubcraft.app/Contents/MacOS/grubcraft"),
            true,
        )
        .unwrap();
        assert_eq!(mac.root, Path::new("/Applications/Grubcraft.app"));
        assert_eq!(mac.layout, Layout::Bundle);
        assert_eq!(mac.home(), Path::new("/Applications"));
        assert!(Install::of_exe(Path::new("/Users/m/target/release/grubcraft"), true).is_err());
        let moved = Path::new(
            "/private/var/folders/x/AppTranslocation/AB/d/Grubcraft.app/Contents/MacOS/grubcraft",
        );
        assert!(
            Install::of_exe(moved, true)
                .unwrap_err()
                .contains("Applications")
        );
        let win = Install::of_exe(Path::new("/games/Grubcraft/grubcraft.exe"), false).unwrap();
        assert_eq!(win.root, Path::new("/games/Grubcraft"));
        assert_eq!(win.home(), Path::new("/games/Grubcraft"));
    }

    #[test]
    fn swaps_the_folder_files_and_cleans_up_after() {
        let dir = temp("folder");
        let root = dir.join("Grubcraft");
        put(&root.join("grubcraft.exe"), "old exe");
        put(&root.join("dxcompiler.dll"), "old dxc");
        put(&root.join("settings-of-mine.txt"), "mine");
        let stage = root.join(FOLDER_STAGE).join("Grubcraft");
        put(&stage.join("grubcraft.exe"), "new exe");
        put(&stage.join("dxcompiler.dll"), "new dxc");
        put(&stage.join("licences/dxc/LICENSE.txt"), "licence");
        let install = Install {
            root: root.clone(),
            layout: Layout::Folder,
        };
        install.swap_in(&root.join(FOLDER_STAGE)).unwrap();
        assert_eq!(read(&root.join("grubcraft.exe")), "new exe");
        assert_eq!(read(&root.join("dxcompiler.dll")), "new dxc");
        assert_eq!(read(&root.join("licences/dxc/LICENSE.txt")), "licence");
        assert_eq!(read(&root.join("grubcraft.exe.old")), "old exe");
        assert_eq!(read(&root.join("settings-of-mine.txt")), "mine");
        // A file the player named .old is not on the list and stays.
        put(&root.join("notes.old"), "keep");
        assert!(install.clean_up(&held(&dir)));
        assert!(!root.join("grubcraft.exe.old").exists());
        assert!(!root.join("dxcompiler.dll.old").exists());
        assert!(!root.join(FOLDER_OLD_LIST).exists());
        assert!(!root.join(FOLDER_STAGE).exists());
        assert_eq!(read(&root.join("notes.old")), "keep");
        assert_eq!(read(&root.join("grubcraft.exe")), "new exe");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_folder_swap_puts_everything_back() {
        let dir = temp("rollback");
        let root = dir.join("Grubcraft");
        put(&root.join("a.dll"), "old a");
        put(&root.join("grubcraft.exe"), "old exe");
        let new = dir.join("new");
        put(&new.join("a.dll"), "new a");
        put(&new.join("grubcraft.exe"), "new exe");
        // `zz/file` sorts last and can't go in: a file named `zz` stands
        // where its folder would.
        put(&new.join("zz/file"), "new");
        put(&root.join("zz"), "in the way");
        assert!(swap_files(&new, &root, &[]).is_err());
        assert_eq!(read(&root.join("a.dll")), "old a");
        assert_eq!(read(&root.join("grubcraft.exe")), "old exe");
        assert!(!root.join("a.dll.old").exists());
        assert!(!root.join("grubcraft.exe.old").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_swap_the_power_cut_short_is_taken_back() {
        let dir = temp("power");
        let root = dir.join("Grubcraft");
        let install = Install {
            root: root.clone(),
            layout: Layout::Folder,
        };
        // As it stands with one art file dropped, one library swapped, and
        // the program next.
        put(&root.join("grubcraft.exe"), "old exe");
        put(&root.join("dxil.dll"), "new dll");
        put(&root.join("dxil.dll.old"), "old dll");
        put(&root.join("art/a.pak.zst.old"), "art");
        let names = [
            "art/a.pak.zst",
            "dxcompiler.dll",
            "dxil.dll",
            "grubcraft.exe",
        ];
        let list: String = (names.iter())
            .map(|n| format!("{}\n", old_name(&root.join(n)).display()))
            .collect();
        put(&root.join("dxcompiler.dll"), "old dxc");
        put(&root.join(FOLDER_OLD_LIST), &list);
        assert!(install.clean_up(&held(&dir)));
        for (name, text) in names.iter().zip(["art", "old dxc", "old dll", "old exe"]) {
            assert_eq!(read(&root.join(name)), text, "{name}");
        }
        assert_eq!(files_under(&root).unwrap().len(), 4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_copy_at_a_time_may_update() {
        let dir = temp("claim");
        let lock = dir.join("new/lock");
        let first = claim(&lock).expect("free");
        assert!(claim(&lock).is_none());
        drop(first);
        assert!(claim(&lock).is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn swaps_the_bundle_and_cleans_up_after() {
        let dir = temp("bundle");
        let root = dir.join("Grubcraft.app");
        put(&root.join("Contents/MacOS/grubcraft"), "old");
        let stage = dir.join(MAC_STAGE);
        put(&stage.join("Grubcraft.app/Contents/MacOS/grubcraft"), "new");
        put(&stage.join("Read me.txt"), "read me");
        let install = Install {
            root: root.clone(),
            layout: Layout::Bundle,
        };
        install.swap_in(&stage).unwrap();
        assert_eq!(read(&root.join("Contents/MacOS/grubcraft")), "new");
        assert_eq!(
            read(&dir.join(MAC_OLD).join("Contents/MacOS/grubcraft")),
            "old"
        );
        assert!(install.clean_up(&held(&dir)));
        assert!(!dir.join(MAC_OLD).exists());
        assert!(!stage.exists());
        assert_eq!(read(&root.join("Contents/MacOS/grubcraft")), "new");
        // A zip without the app changes nothing.
        put(&stage.join("Other.app/Contents/MacOS/grubcraft"), "x");
        assert!(install.swap_in(&stage).is_err());
        assert_eq!(read(&root.join("Contents/MacOS/grubcraft")), "new");
        let _ = fs::remove_dir_all(&dir);
    }

    fn piece(name: &str, text: &str) -> Piece {
        let dir = temp(&format!("piece-{name}"));
        put(&dir.join("x"), text);
        let sha256 = sha256_file(&dir.join("x")).unwrap();
        let _ = fs::remove_dir_all(&dir);
        Piece {
            name: name.into(),
            size: text.len() as u64,
            sha256,
        }
    }

    /// A version with one art file kept, one dropped and one new, over an
    /// install, whichever way it is laid out.
    #[test]
    fn an_update_fetches_only_the_art_an_install_lacks() {
        for layout in [Layout::Bundle, Layout::Folder] {
            let dir = temp(&format!("art-{layout:?}"));
            let (name, exe) = match layout {
                Layout::Bundle => ("Grubcraft.app", "Contents/MacOS/grubcraft"),
                Layout::Folder => ("Grubcraft", "grubcraft.exe"),
            };
            let install = Install {
                root: dir.join(name),
                layout,
            };
            let own = install.art_dir();
            put(&install.root.join(exe), "old");
            put(&own.join("kept-1.pak.zst"), "kept");
            put(&own.join("hurt-1.pak.zst"), "hrut");
            put(&own.join("gone-1.pak.zst"), "gone");
            let art = [
                piece("kept-1.pak.zst", "kept"),
                piece("hurt-1.pak.zst", "hurt"),
                piece("new-1.pak.zst", "new"),
            ];
            let need = lacking(&art, &own);
            assert_eq!(need, art[1..]);

            let fetched = dir.join("fetched");
            put(&fetched.join("hurt-1.pak.zst"), "hurt");
            put(&fetched.join("new-1.pak.zst"), "new");
            let stage = install.stage();
            let new = stage.join(name);
            put(&new.join(exe), "new exe");
            // Left by a download cut short, and not one of those asked for.
            put(&fetched.join("kept-1.pak.zst"), "ke");
            install.stage_art(&new, &art, &need, &fetched).unwrap();
            assert_eq!(lacking(&need, &fetched), [], "kept for another try");
            install.swap_in(&stage).unwrap();
            assert_eq!(read(&install.root.join(exe)), "new exe");
            assert_eq!(lacking(&art, &own), []);
            assert!(!own.join("gone-1.pak.zst").exists());
            assert!(install.clean_up(&held(&dir)));
            let left = files_under(&own).unwrap();
            assert_eq!(left.len(), 3, "{left:?}");

            // A file neither side has fails before anything moves.
            put(&new.join(exe), "newer");
            let more = [piece("lost-1.pak.zst", "lost")];
            assert!(install.stage_art(&new, &more, &more, &fetched).is_err());

            // One damaged later is put back.
            put(&own.join("kept-1.pak.zst"), "kpet");
            fs::remove_file(own.join("new-1.pak.zst")).unwrap();
            let need = lacking(&art, &own);
            assert_eq!(need.len(), 2);
            put(&fetched.join("kept-1.pak.zst"), "kept");
            put(&fetched.join("new-1.pak.zst"), "new");
            install.replace_art(&need, &fetched).unwrap();
            assert_eq!(lacking(&art, &own), []);
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_failed_swap_brings_dropped_art_back() {
        let dir = temp("dropped");
        let (root, new) = (dir.join("Grubcraft"), dir.join("new"));
        put(&root.join("art/gone-1.pak.zst"), "gone");
        put(&new.join("zz/file"), "new");
        put(&root.join("zz"), "in the way");
        let dropped = dropped_art(&new.join("art"), &root.join("art")).unwrap();
        assert_eq!(dropped, [root.join("art/gone-1.pak.zst")]);
        assert!(swap_files(&new, &root, &dropped).is_err());
        assert_eq!(read(&dropped[0]), "gone");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A server on this machine that holds `body` and cuts the connection
    /// after each of `cuts` bytes, one per request, before it serves whole
    /// ones. Returns its address and the first byte each request asked for.
    fn serve(
        body: Vec<u8>,
        cuts: Vec<usize>,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<usize>>>) {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("{REHEARSAL}{}/file", listener.local_addr().unwrap().port());
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let starts = std::sync::Arc::clone(&asked);
        std::thread::spawn(move || {
            let mut cuts = cuts.into_iter();
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut head = Vec::new();
                let mut byte = [0];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap() == 1 {
                    head.push(byte[0]);
                }
                let head = String::from_utf8(head).unwrap();
                let from = (head.lines())
                    .find_map(|l| l.strip_prefix("Range: bytes="))
                    .map_or(0, |r| r.trim_end_matches('-').parse().unwrap());
                starts.lock().unwrap().push(from);
                let rest = &body[from..];
                let status = match from {
                    0 => "200 OK".into(),
                    _ => format!(
                        "206 Partial Content\r\nContent-Range: bytes {from}-{}/{}",
                        body.len() - 1,
                        body.len()
                    ),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    rest.len()
                );
                let _ = stream.write_all(&rest[..cuts.next().unwrap_or(rest.len())]);
            }
        });
        (url, asked)
    }

    #[test]
    fn a_download_goes_on_where_it_was_cut_off() {
        let dir = temp("cut");
        let body: String = (0..12_500).map(|i| format!("{i:08}")).collect();
        let file = piece("game.zip", &body);
        let (url, asked) = serve(body.clone().into_bytes(), vec![40_000, 25_000]);
        let going = AtomicBool::new(false);
        let mut most = 0;
        download(&url, &file, &dir, &going, &mut |n| most = most.max(n)).unwrap();
        assert_eq!(read(&dir.join("game.zip")), body);
        assert_eq!(*asked.lock().unwrap(), [0, 40_000, 65_000]);
        assert_eq!(most, 100_000);
        assert_eq!(files_under(&dir).unwrap().len(), 1, "no part is left");

        // What an earlier run of the game got is gone on with, and only the
        // rest counts as still to come.
        let other = piece("art.zst", &body);
        fs::write(dir.join(other.part_name()), &body[..70_000]).unwrap();
        assert_eq!(left_to_fetch(&[file.clone(), other.clone()], &dir), 30_000);
        download(&url, &other, &dir, &going, &mut |_| ()).unwrap();
        assert_eq!(asked.lock().unwrap().last(), Some(&70_000));
        assert_eq!(read(&dir.join("art.zst")), body);

        // A part with a fault in it is not the end of it.
        fs::write(dir.join(other.part_name()), "x".repeat(100_000)).unwrap();
        download(&url, &other, &dir, &going, &mut |_| ()).unwrap();
        assert_eq!(read(&dir.join("art.zst")), body);

        // An older update's leftovers go.
        for name in ["old.zip.0123456789abcdef.part", "old.zip"] {
            fs::write(dir.join(name), "x").unwrap();
        }
        clear_others(&dir, &[file]);
        assert!(dir.join("game.zip").exists() && !dir.join("art.zst").exists());
        assert!(!dir.join("old.zip").exists());
        assert!(!dir.join("old.zip.0123456789abcdef.part").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_download_is_thrown_away() {
        let dir = temp("damaged");
        let (url, _) = serve(b"not the game".to_vec(), Vec::new());
        let file = piece("bad.zip", "the real one");
        let going = AtomicBool::new(false);
        let e = download(&url, &file, &dir, &going, &mut |_| ()).unwrap_err();
        assert!(e.contains("checksum"), "{e}");
        assert!(files_under(&dir).unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_stand_in_is_asked_without_https() {
        let e = fetch_text("http://example.com/build.txt").unwrap_err();
        assert!(e.to_lowercase().contains("protocol"), "{e}");
    }

    #[test]
    fn a_full_disk_is_said_in_advance() {
        let dir = temp("room");
        assert!(free_space(&dir).is_some_and(|free| free > 0));
        assert_eq!(check_room(&dir, 1), Ok(()));
        let e = check_room(&dir, u64::MAX).unwrap_err();
        assert!(e.contains("MB free on the disk"), "{e}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn checks_size_and_checksum() {
        let dir = temp("verify");
        let zip = dir.join("x.zip");
        fs::write(&zip, b"abc").unwrap();
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_file(&zip).unwrap(), sum);
        assert!(verify(&zip, 3, sum).is_ok());
        assert!(verify(&zip, 4, sum).unwrap_err().contains("bytes"));
        let other = "81380f3eca156d902d6404fd6df9f4b0886f576ff3e18b2cc10d3075ffc9d119";
        assert!(verify(&zip, 3, other).unwrap_err().contains("checksum"));
        let _ = fs::remove_dir_all(&dir);
    }
}
