//! Updating the installed game in place from a published zip (docs/10,
//! Updates).
//!
//! The game (`gc_game::updater`) decides what to install and where from;
//! this is the mechanism: download a zip ([`download`]), check it
//! ([`verify`]), unpack it beside the install and swap the new files in
//! ([`Install::apply`]). The running copy keeps going on the old files (both systems
//! let a running program's files be renamed), and the game then starts the
//! new copy and quits. The next start clears away the old files
//! ([`Install::clean_up`]).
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
    } else {
        system32("curl.exe")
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

/// Ask `curl` for `url` over HTTPS only, following GitHub's redirect to its
/// file store, failing on an HTTP error.
fn curl_get(url: &str) -> Command {
    let mut command = curl();
    command.args([
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
    ]);
    command.args(["--connect-timeout", "30", "--retry", "3"]);
    // Give up on a download that stalls (under 1 KB/s for a minute).
    command.args(["--speed-limit", "1024", "--speed-time", "60"]);
    command.arg(url);
    command
}

/// The text at `url` (a small file: `build.txt`).
pub fn fetch_text(url: &str) -> Result<String, String> {
    let out = curl_get(url)
        .args(["--max-time", "60"])
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("could not run curl: {e}"))?;
    if !out.status.success() {
        return Err(curl_error(&out.stderr));
    }
    String::from_utf8(out.stdout).map_err(|_| "the build file is not text".into())
}

/// Download `url` to `to`, calling `progress` with the bytes so far a few
/// times a second. Setting `stop` ends the download (and fails it).
pub fn download(
    url: &str,
    to: &Path,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), String> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    }
    let _ = fs::remove_file(to);
    let mut child = curl_get(url)
        .arg("--output")
        .arg(to)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run curl: {e}"))?;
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
                let _ = fs::remove_file(to);
                return Err("the download was stopped".into());
            }
            Ok(None) => {
                progress(fs::metadata(to).map_or(0, |m| m.len()));
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("curl stopped: {e}"));
            }
        }
    };
    let errors = errors.join().unwrap_or_default();
    if !status.success() {
        let _ = fs::remove_file(to);
        return Err(curl_error(&errors));
    }
    progress(fs::metadata(to).map_or(0, |m| m.len()));
    Ok(())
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
                let old = dropped_art(&new.join(self.art_path()), &self.art_dir())
                    .and_then(|dropped| swap_files(&new, &self.root, &dropped))
                    .map_err(|e| denied(&e, &self.root))?;
                let list: String = old.iter().map(|p| format!("{}\n", p.display())).collect();
                // Losing the list only leaves the old files behind.
                let _ =
                    crate::fsutil::write_atomic(&self.root.join(FOLDER_OLD_LIST), list.as_bytes());
                Ok(())
            }
        }
    }

    /// Start the installed game as a new process (after [`Install::apply`]).
    pub fn relaunch(&self) -> Result<(), String> {
        let spawned = match self.layout {
            // `-n`: a new instance, though this one still runs.
            Layout::Bundle => tool("/usr/bin/open").arg("-n").arg(&self.root).spawn(),
            Layout::Folder => tool(self.root.join(WINDOWS_EXE))
                .current_dir(&self.root)
                .spawn(),
        };
        spawned
            .map(drop)
            .map_err(|e| format!("could not start the new version: {e}"))
    }

    /// Remove what an earlier update left: the old bundle or the old files,
    /// and any unpacked update. Whatever is still in use (the previous copy
    /// may still be closing) is left for the next try. True when nothing is
    /// left.
    fn clean_up(&self) -> bool {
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
                // A swap cut short leaves no list, and art files are big.
                for name in files_under(&self.art_dir()).unwrap_or_default() {
                    if name.to_string_lossy().ends_with(".pak.zst.old") {
                        let _ = fs::remove_file(self.art_dir().join(name));
                    }
                }
                let list_path = self.root.join(FOLDER_OLD_LIST);
                let Ok(list) = fs::read_to_string(&list_path) else {
                    return stage_gone;
                };
                let mut left = String::new();
                for line in list.lines() {
                    let old = Path::new(line);
                    // Only files the update renamed, inside the folder.
                    if !old.starts_with(&self.root) || old.extension().is_none_or(|e| e != "old") {
                        continue;
                    }
                    let _ = fs::remove_file(old);
                    if old.exists() {
                        left.push_str(line);
                        left.push('\n');
                    }
                }
                if left.is_empty() {
                    let _ = fs::remove_file(&list_path);
                } else {
                    let _ = crate::fsutil::write_atomic(&list_path, left.as_bytes());
                }
                stage_gone && left.is_empty()
            }
        }
    }

    /// [`Install::clean_up`], tried for half a minute: just after an update
    /// the previous copy may still hold its files. Blocks; call it on a
    /// thread.
    pub fn clean_up_after_update(&self) {
        let until = Instant::now() + Duration::from_secs(30);
        while !self.clean_up() && Instant::now() < until {
            std::thread::sleep(Duration::from_secs(2));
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

/// Swap the bundle `new` in at `root`, moving the running one to `old`.
fn swap_bundle(new: &Path, root: &Path, old: &Path) -> Result<(), String> {
    let _ = fs::remove_dir_all(old);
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

/// Move every file of the folder `new` into `root`, renaming each file it
/// replaces to `<name>.old`, and each of `dropped` too. All or nothing: on
/// an error every file is put back. Returns the `.old` files.
fn swap_files(new: &Path, root: &Path, dropped: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    // What was done: each file moved in, and where the one it replaced went.
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let result = (|| {
        for file in dropped {
            let to = old_name(file);
            if to.exists() {
                fs::remove_file(&to)?;
            }
            fs::rename(file, &to)?;
            done.push((file.clone(), Some(to)));
        }
        for rel in files_under(new)? {
            let dest = root.join(&rel);
            let mut old = None;
            if dest.exists() {
                let to = old_name(&dest);
                // A leftover from an earlier update; if it is still in use
                // this update can't go ahead.
                if to.exists() {
                    fs::remove_file(&to)?;
                }
                fs::rename(&dest, &to)?;
                old = Some(to);
            } else if let Some(dir) = dest.parent() {
                fs::create_dir_all(dir)?;
            }
            // Recorded before the move, so a failed move restores `old`.
            done.push((dest.clone(), old));
            fs::rename(new.join(&rel), &dest)?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(done.into_iter().filter_map(|(_, old)| old).collect()),
        Err(e) => {
            for (dest, old) in done.into_iter().rev() {
                let _ = fs::remove_file(&dest);
                if let Some(old) = old {
                    let _ = fs::rename(&old, &dest);
                }
            }
            Err(e)
        }
    }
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
        assert!(install.clean_up());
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
        assert!(install.clean_up());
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
            assert!(install.clean_up());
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
