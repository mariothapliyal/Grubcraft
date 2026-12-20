//! Updating the installed game in place from a published zip (docs/10,
//! Updates).
//!
//! The Latest workflow publishes every green build of `main` as the
//! "latest" prerelease, with a small `build.txt` beside the zips: the
//! commit, its time, and each zip's size and SHA-256 ([`Release::parse`]).
//! The game reads that file, and when it names a newer commit than its own,
//! downloads its zip, checks it, unpacks it beside the install and swaps the
//! new files in. The running copy keeps going on the old files (both systems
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

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Where the "latest" prerelease's files can be downloaded.
pub const LATEST_URL: &str = "https://github.com/mariothapliyal/grubcraft/releases/download/latest";

/// The file beside the zips that describes the build ([`Release::parse`]).
pub const BUILD_FILE: &str = "build.txt";

/// The zip this system installs from, or `None` where the game does not
/// update itself (Linux is a development machine only).
pub fn zip_name() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        Some("Grubcraft-macOS.zip")
    } else if cfg!(windows) {
        Some("Grubcraft-Windows.zip")
    } else {
        None
    }
}

/// One zip of a release, as `build.txt` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    /// Lower-case hex.
    pub sha256: String,
}

/// A published build, from its `build.txt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The full commit hash.
    pub commit: String,
    /// The commit's time, seconds since 1970.
    pub time: u64,
    pub assets: Vec<Asset>,
}

impl Release {
    /// Read a `build.txt`: one fact a line,
    ///
    /// ```text
    /// commit 2363838...
    /// time 1765370000
    /// file Grubcraft-macOS.zip 459644336 <sha256>
    /// file Grubcraft-Windows.zip 241781526 <sha256>
    /// ```
    ///
    /// Unknown lines are skipped, so later builds can add some. `None`
    /// without a commit and a time.
    pub fn parse(text: &str) -> Option<Release> {
        let (mut commit, mut time, mut assets) = (None, None, Vec::new());
        for line in text.lines() {
            let mut words = line.split_whitespace();
            match (words.next(), words.next(), words.next(), words.next()) {
                (Some("commit"), Some(c), None, None) if is_hex(c) => {
                    commit = Some(c.to_ascii_lowercase());
                }
                (Some("time"), Some(t), None, None) => time = t.parse().ok(),
                (Some("file"), Some(name), Some(size), Some(sum))
                    if words.next().is_none() && sum.len() == 64 && is_hex(sum) =>
                {
                    if let Ok(size) = size.parse() {
                        assets.push(Asset {
                            name: name.to_string(),
                            size,
                            sha256: sum.to_ascii_lowercase(),
                        });
                    }
                }
                _ => {}
            }
        }
        Some(Release {
            commit: commit?,
            time: time?,
            assets,
        })
    }

    /// The zip called `name`.
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }

    /// The first seven digits of the commit, as the game shows its own.
    pub fn short_commit(&self) -> &str {
        &self.commit[..self.commit.len().min(7)]
    }

    /// Whether this release replaces a build of `commit` (short or full)
    /// made at `time`: a different commit made later. A build of a pull
    /// request's own merge commit is replaced once main moves past it.
    pub fn is_newer_than(&self, commit: &str, time: u64) -> bool {
        let commit = commit.to_ascii_lowercase();
        let same = !commit.is_empty() && self.commit.starts_with(&commit);
        !same && self.time > time
    }
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `curl`, by its full path where the system has one, so no other `curl`
/// earlier on the PATH is picked up.
fn curl() -> Command {
    tool(if cfg!(target_os = "macos") {
        PathBuf::from("/usr/bin/curl")
    } else if cfg!(windows) {
        system32("curl.exe")
    } else {
        PathBuf::from("curl")
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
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
/// times a second.
pub fn download(url: &str, to: &Path, progress: &mut dyn FnMut(u64)) -> Result<(), String> {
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
pub fn sha256_file(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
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
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Check a downloaded zip against what `build.txt` says of it.
pub fn verify(zip: &Path, asset: &Asset) -> Result<(), String> {
    let size = fs::metadata(zip)
        .map_err(|e| format!("the download is missing: {e}"))?
        .len();
    if size != asset.size {
        return Err(format!(
            "the download is {size} bytes, not the {} it should be",
            asset.size
        ));
    }
    let sum = sha256_file(zip).map_err(|e| format!("could not read the download: {e}"))?;
    if sum != asset.sha256 {
        return Err("the download does not match its checksum".into());
    }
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
    } else if cfg!(windows) {
        // Windows 10's own tar (bsdtar) reads zips; Git's GNU tar can't, so
        // the full path.
        let mut c = tool(system32("tar.exe"));
        c.arg("-x").arg("-f").arg(zip).arg("-C").arg(into);
        c
    } else {
        let mut c = tool("unzip");
        c.arg("-q").arg(zip).arg("-d").arg(into);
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub fn of_exe(exe: &Path, mac: bool) -> Result<Install, String> {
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

    /// Unpack `zip` beside the install and swap it in. On failure the
    /// install is left as it was.
    pub fn apply(&self, zip: &Path) -> Result<(), String> {
        let stage = self.stage();
        let _ = fs::remove_dir_all(&stage);
        let result = unpack(zip, &stage).and_then(|()| self.swap_in(&stage));
        let _ = fs::remove_dir_all(&stage);
        result
    }

    /// Swap in the unpacked zip at `stage`.
    fn swap_in(&self, stage: &Path) -> Result<(), String> {
        match self.layout {
            Layout::Bundle => {
                let new = stage.join("Grubcraft.app");
                if !new.join("Contents/MacOS").join(MAC_EXE).is_file() {
                    return Err("the update holds no Grubcraft.app".into());
                }
                swap_bundle(&new, &self.root, &self.home().join(MAC_OLD))
            }
            Layout::Folder => {
                let new = stage.join("Grubcraft");
                if !new.join(WINDOWS_EXE).is_file() {
                    return Err(format!("the update holds no {WINDOWS_EXE}"));
                }
                let old = swap_files(&new, &self.root).map_err(|e| denied(&e, &self.root))?;
                let list: String = old.iter().map(|p| format!("{}\n", p.display())).collect();
                // Losing the list only leaves the old files behind.
                let _ = fs::write(self.root.join(FOLDER_OLD_LIST), list);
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
    /// may still be closing) is left for the next start. True when nothing
    /// is left.
    pub fn clean_up(&self) -> bool {
        let gone = |p: &Path| !p.exists();
        let stage = self.stage();
        let _ = fs::remove_dir_all(&stage);
        let mut clean = gone(&stage);
        match self.layout {
            Layout::Bundle => {
                let old = self.home().join(MAC_OLD);
                let _ = fs::remove_dir_all(&old);
                clean &= gone(&old);
            }
            Layout::Folder => {
                let list_path = self.root.join(FOLDER_OLD_LIST);
                let Ok(list) = fs::read_to_string(&list_path) else {
                    return clean;
                };
                let left: Vec<&str> = list
                    .lines()
                    .filter(|line| {
                        let p = Path::new(line);
                        // Only files the update renamed, inside the folder.
                        let ours =
                            p.starts_with(&self.root) && p.extension().is_some_and(|e| e == "old");
                        if ours {
                            let _ = fs::remove_file(p);
                        }
                        ours && p.exists()
                    })
                    .collect();
                if left.is_empty() {
                    let _ = fs::remove_file(&list_path);
                } else {
                    let _ = fs::write(&list_path, left.join("\n") + "\n");
                    clean = false;
                }
            }
        }
        clean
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

/// Move every file of the folder `new` into `root`, renaming each file it
/// replaces to `<name>.old`. All or nothing: on an error every file is put
/// back. Returns the `.old` files.
fn swap_files(new: &Path, root: &Path) -> io::Result<Vec<PathBuf>> {
    // What was done: each file moved in, and where the one it replaced went.
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let result = (|| {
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
                if let Some(old) = old {
                    let _ = fs::remove_file(&dest);
                    let _ = fs::rename(&old, &dest);
                } else {
                    let _ = fs::remove_file(&dest);
                }
            }
            Err(e)
        }
    }
}

/// Try [`Install::clean_up`] a few times over `patience`: just after an
/// update the previous copy may still hold its files.
pub fn clean_up_patiently(install: &Install, patience: Duration) {
    let until = Instant::now() + patience;
    while !install.clean_up() && Instant::now() < until {
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUM: &str = "81380f3eca156d902d6404fd6df9f4b0886f576ff3e18b2cc10d3075ffc9d119";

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
    fn reads_the_build_file() {
        let text = format!(
            "commit 2363838FBB3438DE415B3DA38A669C0843B4F67\ntime 1765370000\n\
             file Grubcraft-macOS.zip 459644336 {SUM}\nsomething new 1 2\n\
             file Broken.zip lots {SUM}\nfile Short.zip 3 abc\n"
        );
        let r = Release::parse(&text).unwrap();
        assert_eq!(r.commit, "2363838fbb3438de415b3da38a669c0843b4f67");
        assert_eq!(r.short_commit(), "2363838");
        assert_eq!(r.time, 1_765_370_000);
        assert_eq!(r.assets.len(), 1);
        let mac = r.asset("Grubcraft-macOS.zip").unwrap();
        assert_eq!((mac.size, mac.sha256.as_str()), (459_644_336, SUM));
        assert!(r.asset("Grubcraft-Windows.zip").is_none());
        // Without a commit or a time it is no build file.
        assert!(Release::parse("time 5\n").is_none());
        assert!(Release::parse("commit abc\n").is_none());
        assert!(Release::parse("<html>Not Found</html>").is_none());
    }

    #[test]
    fn only_a_later_other_commit_is_newer() {
        let r = Release {
            commit: "2363838fbb3438de".into(),
            time: 1000,
            assets: Vec::new(),
        };
        assert!(r.is_newer_than("ad2d8ac", 900));
        // The same commit, short or full, any case.
        assert!(!r.is_newer_than("2363838", 900));
        assert!(!r.is_newer_than("2363838FBB3438DE", 900));
        // A build made after it (a pull request's build, or main moving on
        // before the release caught up) is not replaced by it.
        assert!(!r.is_newer_than("ad2d8ac", 1000));
        assert!(!r.is_newer_than("ad2d8ac", 1200));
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
        assert!(swap_files(&new, &root).is_err());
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

    #[test]
    fn checks_size_and_checksum() {
        let dir = temp("verify");
        let zip = dir.join("x.zip");
        fs::write(&zip, b"abc").unwrap();
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_file(&zip).unwrap(), sum);
        let good = Asset {
            name: "x.zip".into(),
            size: 3,
            sha256: sum.into(),
        };
        assert!(verify(&zip, &good).is_ok());
        let short = Asset {
            size: 4,
            ..good.clone()
        };
        assert!(verify(&zip, &short).unwrap_err().contains("bytes"));
        let wrong = Asset {
            sha256: SUM.into(),
            ..good
        };
        assert!(verify(&zip, &wrong).unwrap_err().contains("checksum"));
        let _ = fs::remove_dir_all(&dir);
    }
}
