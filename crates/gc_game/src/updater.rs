//! The game updating itself from the "latest" release (docs/10, Updates).
//!
//! The Latest workflow publishes every green build of `main` as the
//! "latest" prerelease, with a small `build.txt` beside the zips: the
//! commit, its time, and each zip's size and SHA-256 ([`Release::parse`]).
//! The main menu reads it (at start, then again after a while), and when it
//! names a newer build than this one offers Update. That downloads, checks
//! and swaps in the zip on a thread (`gc_platform::update`); Restart now
//! starts the new copy and quits.
//!
//! The art files beside the game (`gc_art::files`) stay on a release of
//! their own, `art`, for good. `build.txt` lists the ones the build needs,
//! and the update fetches those this install lacks and a zip without any.
//! The same way back brings a file that was missing or damaged when the game
//! started: the main menu says so and offers to fetch it.
//!
//! Only the zips players download update themselves (`FOLLOWS`).
//! Development builds, and Linux, never do.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gc_art::files::Fault;
use gc_assets::shipped::{self, ArtFile};
use gc_platform::logln;
use gc_platform::update::{self, Install, Piece};
use gc_ui::menu::UpdateNote;

/// How long after a check the main menu checks again.
const RECHECK: Duration = Duration::from_secs(2 * 60 * 60);

/// The repository whose releases the game updates from.
const RELEASES: &str = "https://github.com/mariothapliyal/grubcraft/releases/download";

/// The file beside the zips that describes the build ([`Release::parse`]).
const BUILD_FILE: &str = "build.txt";

/// The release this build follows: the bundle scripts build with
/// `GRUBCRAFT_UPDATES=latest`, the rolling prerelease of `main`. Empty in
/// development builds, which never update.
const FOLLOWS: &str = env!("GRUBCRAFT_UPDATES");

/// The release the art files are on (`scripts/art-files.py`).
const ART: &str = "art";

/// The address of `file` in `release`.
fn url(release: &str, file: &str) -> String {
    format!("{RELEASES}/{release}/{file}")
}

/// The zips this system installs from, the whole game and the game without
/// its art files, or `None` where the game does not update itself (Linux is
/// a development machine only).
fn zip_names() -> Option<[&'static str; 2]> {
    if cfg!(target_os = "macos") {
        Some(["Grubcraft-macOS.zip", "Grubcraft-macOS-without-art.zip"])
    } else if cfg!(windows) {
        Some(["Grubcraft-Windows.zip", "Grubcraft-Windows-without-art.zip"])
    } else {
        None
    }
}

/// An art file as something to download.
fn piece(file: &ArtFile) -> Piece {
    Piece {
        name: file.file_name(),
        size: file.packed,
        sha256: file.hash.iter().map(|b| format!("{b:02x}")).collect(),
    }
}

/// A published build, from its `build.txt`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Release {
    /// The full commit hash.
    commit: String,
    /// The commit's time, seconds since 1970.
    time: u64,
    /// The zips.
    assets: Vec<Piece>,
    /// The art files it needs. Empty when it has none beside it, or lists
    /// one this build cannot read: the whole zip does then.
    art: Vec<Piece>,
}

impl Release {
    /// Read a `build.txt`: one fact a line,
    ///
    /// ```text
    /// commit 2363838...
    /// time 1765370000
    /// file Grubcraft-macOS.zip 459644336 <sha256>
    /// file Grubcraft-Windows.zip 241781526 <sha256>
    /// art ember-units-1 83533248 46851102 <sha256>
    /// ```
    ///
    /// with a line of the art list ([`shipped`]) after each `art`.
    ///
    /// Unknown lines are skipped, so later builds can add some. `None`
    /// without a commit and a time.
    fn parse(text: &str) -> Option<Release> {
        let (mut commit, mut time, mut assets) = (None, None, Vec::new());
        let art: String = (text.lines())
            .filter_map(|line| Some(format!("{}\n", line.strip_prefix("art ")?.trim_end())))
            .collect();
        let art = shipped::parse(&art).unwrap_or_default();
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
                        assets.push(Piece {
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
            art: art.iter().map(piece).collect(),
        })
    }

    /// The zip called `name`.
    fn asset(&self, name: &str) -> Option<&Piece> {
        self.assets.iter().find(|a| a.name == name)
    }

    /// The first seven digits of the commit, as the game shows its own.
    fn short_commit(&self) -> &str {
        &self.commit[..self.commit.len().min(7)]
    }

    /// Whether this release replaces a build of `commit` (short or full)
    /// made at `time`: a different commit made later. A build of a pull
    /// request's own merge commit is replaced once main moves past it.
    fn is_newer_than(&self, commit: &str, time: u64) -> bool {
        let commit = commit.to_ascii_lowercase();
        let same = !commit.is_empty() && self.commit.starts_with(&commit);
        !same && self.time > time
    }
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Where the updater is.
#[derive(Debug)]
enum Phase {
    /// Art files were missing or damaged at the start: these.
    Broken(String),
    /// Nothing to offer: no check yet, nothing newer, or the check failed
    /// (offline, most likely; said in the log only).
    Idle,
    /// A newer build is published.
    Available(Release),
    /// Downloading: bytes so far, of the whole.
    Downloading(u64, u64),
    /// Checking the download and swapping it in.
    Installing,
    /// Done, as this says: the next start is the new build, or has the art.
    Installed(&'static str),
    /// The update failed, and why (in words for the player).
    Failed(String),
}

pub struct Updater {
    /// Off in development builds, on Linux, and with `check_for_updates`
    /// off in the settings.
    on: bool,
    phase: Arc<Mutex<Phase>>,
    last_check: Option<Instant>,
    /// Tells the install thread the game is closing.
    stop: Arc<AtomicBool>,
    /// The install thread, waited for when the game closes.
    worker: Option<JoinHandle<()>>,
    /// The art files that were missing or damaged at the start.
    broken: Option<String>,
}

/// Whether this build can update itself: a downloadable zip's build with a
/// known commit, on a system with a published zip.
fn can_update() -> bool {
    !FOLLOWS.is_empty() && env!("GRUBCRAFT_COMMIT") != "local" && zip_names().is_some()
}

fn build_time() -> u64 {
    env!("GRUBCRAFT_COMMIT_TIME").parse().unwrap_or(0)
}

fn set(phase: &Mutex<Phase>, to: Phase) {
    if let Ok(mut p) = phase.lock() {
        *p = to;
    }
}

/// Look for a newer build than this one.
fn check() -> Result<Option<Release>, String> {
    let text = update::fetch_text(&url(FOLLOWS, BUILD_FILE))?;
    let release = Release::parse(&text).ok_or("the build file is unreadable")?;
    if release.is_newer_than(env!("GRUBCRAFT_COMMIT"), build_time()) {
        logln!(
            "grubcraft: update: {} is newer than this build",
            release.short_commit()
        );
        Ok(Some(release))
    } else {
        logln!(
            "grubcraft: update: up to date (latest is {})",
            release.short_commit()
        );
        Ok(None)
    }
}

/// Download, check and swap in the newest build, reporting progress in
/// `phase`. It reads `build.txt` again first: "latest" is replaced on every
/// push to main, so what the menu offered may be gone by now. `stop` (the
/// game is closing) ends the download; a swap under way always finishes.
fn install(phase: &Mutex<Phase>, stop: &AtomicBool) -> Result<(), String> {
    let install = Install::current()?;
    let release = check()?.ok_or("this build is already the newest")?;
    let [whole, without_art] = zip_names().ok_or("no download for this system")?;
    let dir = downloads()?;
    // Fetch only the art this install lacks, if the release says how.
    let partial = (!release.art.is_empty())
        .then(|| release.asset(without_art))
        .flatten();
    let art = partial.map_or(&[][..], |_| &release.art);
    let zip = (partial.or_else(|| release.asset(whole)))
        .ok_or("this build has no download for this system")?;
    let lacking = update::lacking(art, &install.art_dir());
    logln!(
        "grubcraft: update: fetching {} and {} of {} art files",
        zip.name,
        lacking.len(),
        art.len()
    );
    // The zip first: "latest" may be replaced any minute, the art never is.
    let wanted = [
        (FOLLOWS, std::slice::from_ref(zip), dir.clone()),
        (ART, &lacking[..], dir.join(ART)),
    ];
    fetch(&wanted, phase, stop)?;
    set(phase, Phase::Installing);
    let zip = dir.join(&zip.name);
    let applied = if partial.is_some() {
        install.apply_with_art(&zip, art, &lacking, &dir.join(ART))
    } else {
        install.apply(&zip)
    };
    let _ = std::fs::remove_file(&zip);
    applied?;
    let _ = std::fs::remove_dir_all(dir.join(ART));
    logln!(
        "grubcraft: update: {} installed in {}",
        release.short_commit(),
        install.root.display()
    );
    Ok(())
}

/// Fetch this build's own art files that are missing or damaged, and put
/// them in place.
fn repair(phase: &Mutex<Phase>, stop: &AtomicBool) -> Result<(), String> {
    let install = Install::current()?;
    let art: Vec<Piece> = gc_art::files::list().iter().map(piece).collect();
    let lacking = update::lacking(&art, &install.art_dir());
    logln!("grubcraft: fetching {} art files again", lacking.len());
    let dir = downloads()?.join(ART);
    fetch(&[(ART, &lacking, dir.clone())], phase, stop)?;
    set(phase, Phase::Installing);
    install.replace_art(&lacking, &dir)?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// The folder downloads go in.
fn downloads() -> Result<std::path::PathBuf, String> {
    let dir = gc_ui::settings::app_dir().ok_or("no folder to download into")?;
    Ok(dir.join("updates"))
}

/// Download files from releases into folders and check each. What an earlier
/// try got whole is not fetched again.
fn fetch(
    wanted: &[(&str, &[Piece], std::path::PathBuf)],
    phase: &Mutex<Phase>,
    stop: &AtomicBool,
) -> Result<(), String> {
    let files =
        || (wanted.iter()).flat_map(|(from, all, to)| all.iter().map(move |p| (from, p, to)));
    let total = files().map(|(_, p, _)| p.size).sum();
    let mut before = 0;
    for (release, piece, dir) in files() {
        let to = dir.join(&piece.name);
        if update::verify(&to, piece.size, &piece.sha256).is_err() {
            update::download(&url(release, &piece.name), &to, stop, &mut |done| {
                set(phase, Phase::Downloading(before + done, total));
            })?;
            update::verify(&to, piece.size, &piece.sha256)?;
        }
        before += piece.size;
        set(phase, Phase::Downloading(before, total));
        if stop.load(Ordering::Relaxed) {
            return Err("the game closed".into());
        }
    }
    Ok(())
}

/// Whether the updater is waiting on the player (or on nothing), so a
/// check may start or report: not while an update is under way.
fn waiting(phase: &Phase) -> bool {
    matches!(
        phase,
        Phase::Broken(_) | Phase::Idle | Phase::Available(_) | Phase::Failed(_)
    )
}

/// Where the updater is when there is no newer build: art files that are
/// `broken` stay offered.
fn quiet(broken: Option<&String>) -> Phase {
    broken.map_or(Phase::Idle, |names| Phase::Broken(names.clone()))
}

/// Report what a check found, unless the player clicked Update meanwhile. A
/// failed try at mending the art stays on show until there is a new build.
fn report(phase: &Mutex<Phase>, found: Option<Release>, broken: Option<&String>) {
    let Ok(mut p) = phase.lock() else { return };
    let keep = found.is_none() && broken.is_some() && matches!(*p, Phase::Failed(_));
    if waiting(&p) && !keep {
        *p = found.map_or_else(|| quiet(broken), Phase::Available);
    }
}

impl Updater {
    /// An updater, `wanted` by the settings (`check_for_updates`), and what
    /// was wrong with the art files at the start.
    pub fn new(wanted: bool, faults: &[Fault]) -> Updater {
        // Only an install has files of its own to put back; a checkout
        // fetches them with scripts/art-files.py.
        let fixable =
            gc_art::files::BUNDLED && !gc_art::files::list().is_empty() && zip_names().is_some();
        let broken = (fixable && !faults.is_empty()).then(|| named(faults));
        Updater {
            on: wanted && can_update(),
            phase: Arc::new(Mutex::new(quiet(broken.as_ref()))),
            broken,
            last_check: None,
            stop: Arc::new(AtomicBool::new(false)),
            worker: None,
        }
    }

    /// Whether art files were missing or damaged at the start and the main
    /// menu can fetch them.
    pub fn can_repair(&self) -> bool {
        self.broken.is_some()
    }

    /// Look for a newer build on a thread, if none was looked for in a
    /// while and no update is under way. Call it every menu frame.
    pub fn check_if_due(&mut self) {
        if !self.on
            || self.last_check.is_some_and(|t| t.elapsed() < RECHECK)
            || !self.phase.lock().is_ok_and(|p| waiting(&p))
        {
            return;
        }
        self.last_check = Some(Instant::now());
        let phase = Arc::clone(&self.phase);
        let broken = self.broken.clone();
        let _ = std::thread::Builder::new()
            .name("update check".into())
            .spawn(move || {
                let found = check().unwrap_or_else(|e| {
                    logln!("grubcraft: update check: {e}");
                    None
                });
                report(&phase, found, broken.as_ref());
            });
    }

    /// The main menu's Update button: download, check and swap in the
    /// newest build on a thread, or the art files that were missing or
    /// damaged. After a failure (Try again), check for a build first.
    pub fn install(&mut self) {
        let Ok(mut p) = self.phase.lock() else { return };
        let repairing = self.broken.is_some() && !matches!(*p, Phase::Available(_));
        match &*p {
            Phase::Broken(_) | Phase::Failed(_) if repairing => *p = Phase::Downloading(0, 0),
            Phase::Available(_) => *p = Phase::Downloading(0, 0),
            Phase::Failed(_) => {
                drop(p);
                self.last_check = None;
                self.check_if_due();
                return;
            }
            _ => return,
        }
        drop(p);
        let phase = Arc::clone(&self.phase);
        let stop = Arc::clone(&self.stop);
        let started = std::thread::Builder::new()
            .name("update".into())
            .spawn(move || {
                let done = if repairing {
                    repair(&phase, &stop).map(|()| "The game's art files are back.")
                } else {
                    install(&phase, &stop).map(|()| "The update is installed.")
                };
                let next = match done {
                    Ok(done) => Phase::Installed(done),
                    Err(e) => {
                        logln!("grubcraft: update failed: {e}");
                        Phase::Failed(e)
                    }
                };
                set(&phase, next);
            });
        match started {
            Ok(worker) => self.worker = Some(worker),
            Err(_) => set(
                &self.phase,
                Phase::Failed("could not start the download".into()),
            ),
        }
    }

    /// The game is closing: stop a download, and wait for a swap under way
    /// to finish, so the game is never left half updated.
    pub fn shut_down(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }

    /// Start the new build. True when it started and this copy should quit.
    pub fn restart(&self) -> bool {
        if !self
            .phase
            .lock()
            .is_ok_and(|p| matches!(*p, Phase::Installed(_)))
        {
            return false;
        }
        match Install::current().and_then(|install| install.relaunch()) {
            Ok(()) => true,
            Err(e) => {
                logln!("grubcraft: update: {e}");
                set(
                    &self.phase,
                    Phase::Failed(format!("{e}. Start Grubcraft again by hand")),
                );
                false
            }
        }
    }

    /// What the main menu shows.
    pub fn note(&self) -> Option<UpdateNote> {
        let p = self.phase.lock().ok()?;
        Some(match &*p {
            Phase::Idle => return None,
            Phase::Broken(names) => UpdateNote::Broken(format!(
                "Some of the game's art files are missing or damaged: {names}"
            )),
            Phase::Available(r) => UpdateNote::Available(format!(
                "A newer build is out: main @ {}, {}",
                r.short_commit(),
                age(r.time)
            )),
            Phase::Downloading(_, 0) => UpdateNote::Busy("Starting the download...".into()),
            Phase::Downloading(done, total) => {
                let percent = (done.saturating_mul(100) / total).min(100);
                UpdateNote::Busy(format!(
                    "Downloading the update: {percent}% of {} MB",
                    total.div_ceil(1_000_000)
                ))
            }
            Phase::Installing => UpdateNote::Busy("Checking and installing the update...".into()),
            Phase::Installed(done) => UpdateNote::Ready((*done).into()),
            Phase::Failed(e) => UpdateNote::Failed(format!("Update failed: {e}")),
        })
    }
}

/// The files of `faults` in a line's room: their names, or how many.
fn named(faults: &[Fault]) -> String {
    if faults.len() > 3 {
        return format!("{} files", faults.len());
    }
    let names: Vec<&str> = faults.iter().map(|f| &*f.name).collect();
    names.join(", ")
}

/// How long ago `time` was, roughly ("made 3 hours ago").
fn age(time: u64) -> String {
    let secs = gc_platform::diag::unix_now().saturating_sub(time);
    let (n, unit) = match secs {
        0..3600 => return "made under an hour ago".into(),
        3600..86_400 => (secs / 3600, "hour"),
        _ => (secs / 86_400, "day"),
    };
    format!("made {n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// Clear away what the last update left (the old files), on a thread: the
/// copy that installed this one may still be closing.
pub fn clean_up_after_update() {
    if !can_update() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("update clean-up".into())
        .spawn(|| {
            if let Ok(install) = Install::current() {
                install.clean_up_after_update();
            }
        });
}

/// `grubcraft --apply-update <zip>`: swap the zip into this install and
/// quit, as the Update button does after its download (CI runs this on
/// the zips it built, on the Mac and Windows). One without art files gets
/// this install's. Returns the exit code.
pub fn apply_from_command_line(zip: &std::path::Path) -> i32 {
    let without_art = zip_names().is_some_and(|[_, name]| zip.ends_with(name));
    let apply = |install: &Install| {
        if !without_art {
            return install.apply(zip);
        }
        let art: Vec<Piece> = gc_art::files::list().iter().map(piece).collect();
        install.apply_with_art(zip, &art, &[], std::path::Path::new(""))
    };
    match Install::current().and_then(|install| apply(&install).map(|()| install)) {
        Ok(install) => {
            eprintln!("update applied to {}", install.root.display());
            0
        }
        Err(e) => {
            eprintln!("update failed: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUM: &str = "81380f3eca156d902d6404fd6df9f4b0886f576ff3e18b2cc10d3075ffc9d119";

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
        assert!(r.art.is_empty());
        let mac = r.asset("Grubcraft-macOS.zip").unwrap();
        assert_eq!((mac.size, mac.sha256.as_str()), (459_644_336, SUM));
        assert!(r.asset("Grubcraft-Windows.zip").is_none());
        // Its art files, or none if one is not what this build can read.
        let art = format!("{text}art wild 9 7 {SUM}\nart ember-units-1 5 3 {SUM}\n");
        let r = Release::parse(&art).unwrap();
        let names: Vec<&str> = r.art.iter().map(|p| &*p.name).collect();
        assert_eq!(
            names,
            [
                "wild-81380f3eca156d90.pak.zst",
                "ember-units-1-81380f3eca156d90.pak.zst"
            ]
        );
        assert_eq!((r.art[0].size, &*r.art[0].sha256), (7, SUM));
        let r = Release::parse(&format!("{art}art fen 1 2 3 4\n")).unwrap();
        assert!(r.art.is_empty() && r.assets.len() == 1);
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
            art: Vec::new(),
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
    fn says_how_old_a_build_is() {
        let now = gc_platform::diag::unix_now();
        assert_eq!(age(now), "made under an hour ago");
        assert_eq!(age(now - 3600), "made 1 hour ago");
        assert_eq!(age(now - 5 * 3600), "made 5 hours ago");
        assert_eq!(age(now - 3 * 86_400), "made 3 days ago");
    }

    #[test]
    fn broken_art_stays_offered_until_there_is_a_newer_build() {
        let broken = Some("ember-units-1".to_string());
        let names = broken.as_ref();
        let phase = Mutex::new(quiet(names));
        report(&phase, None, names);
        assert!(matches!(&*phase.lock().unwrap(), Phase::Broken(n) if n == "ember-units-1"));
        // Offline, say: the reason stays.
        set(&phase, Phase::Failed("no".into()));
        report(&phase, None, names);
        assert!(matches!(*phase.lock().unwrap(), Phase::Failed(_)));
        let release = Release::parse("commit abc\ntime 5\n");
        report(&phase, release, names);
        assert!(matches!(*phase.lock().unwrap(), Phase::Available(_)));
        // With nothing broken a failure clears, as ever.
        set(&phase, Phase::Failed("no".into()));
        report(&phase, None, None);
        assert!(matches!(*phase.lock().unwrap(), Phase::Idle));
        // Nor does a check touch an update under way.
        set(&phase, Phase::Installing);
        report(&phase, None, names);
        assert!(matches!(*phase.lock().unwrap(), Phase::Installing));
    }

    #[test]
    fn many_missing_files_are_counted_not_named() {
        let faults = ["ember-units-1", "heads-ember", "wild-1", "wild-2"].map(|name| Fault {
            name: name.into(),
            why: "missing".into(),
        });
        assert_eq!(named(&faults[..2]), "ember-units-1, heads-ember");
        assert_eq!(named(&faults), "4 files");
    }

    #[test]
    fn shows_progress_and_failures() {
        let u = Updater::new(true, &[]);
        assert_eq!(u.note(), None);
        set(&u.phase, Phase::Downloading(230_000_000, 460_000_000));
        assert_eq!(
            u.note(),
            Some(UpdateNote::Busy(
                "Downloading the update: 50% of 460 MB".into()
            ))
        );
        set(&u.phase, Phase::Failed("the download failed".into()));
        assert_eq!(
            u.note(),
            Some(UpdateNote::Failed(
                "Update failed: the download failed".into()
            ))
        );
        // Nothing to restart into.
        assert!(!u.restart());
    }
}
