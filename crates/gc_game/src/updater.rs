//! The game updating itself from the "latest" release (docs/10, Updates):
//! a check at start (and again on the main menu after a while), the main
//! menu's Update button, then a download, check and swap on a thread
//! (`gc_platform::update`), and a restart into the new copy.
//!
//! Only the zips players download update themselves: the bundle scripts
//! build with `GRUBCRAFT_UPDATES=latest`. Development builds, and Linux,
//! never do.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gc_platform::logln;
use gc_platform::update::{self, Install, Release};
use gc_ui::menu::UpdateNote;

/// How long after a check the main menu checks again.
const RECHECK: Duration = Duration::from_secs(2 * 60 * 60);

/// Where the updater is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    /// No check yet, or the last found nothing (or failed quietly).
    Idle,
    Checking,
    /// A newer build is published.
    Available(Release),
    /// Downloading: bytes so far, of the whole.
    Downloading(u64, u64),
    /// Checking the download and swapping it in.
    Installing,
    /// Swapped in: the next start is the new build.
    Installed(Install),
    /// The update failed, and why (in words for the player).
    Failed(String),
}

pub struct Updater {
    phase: Arc<Mutex<Phase>>,
    last_check: Option<Instant>,
}

/// Whether this build updates itself: a downloadable zip's build with a
/// known commit, on a system with a published zip.
pub fn enabled() -> bool {
    !env!("GRUBCRAFT_UPDATES").is_empty()
        && env!("GRUBCRAFT_COMMIT") != "local"
        && update::zip_name().is_some()
}

fn build_time() -> u64 {
    env!("GRUBCRAFT_COMMIT_TIME").parse().unwrap_or(0)
}

impl Updater {
    pub fn new() -> Updater {
        Updater {
            phase: Arc::new(Mutex::new(Phase::Idle)),
            last_check: None,
        }
    }

    fn phase(&self) -> Phase {
        self.phase.lock().map_or(Phase::Idle, |p| p.clone())
    }

    fn set(phase: &Mutex<Phase>, to: Phase) {
        if let Ok(mut p) = phase.lock() {
            *p = to;
        }
    }

    /// Look for a newer build on a thread, if none was looked for in a
    /// while and nothing else is under way.
    pub fn check_if_due(&mut self) {
        if !enabled()
            || self.last_check.is_some_and(|t| t.elapsed() < RECHECK)
            || !matches!(self.phase(), Phase::Idle | Phase::Available(_))
        {
            return;
        }
        self.last_check = Some(Instant::now());
        Self::set(&self.phase, Phase::Checking);
        let phase = Arc::clone(&self.phase);
        let started = std::thread::Builder::new()
            .name("update check".into())
            .spawn(move || {
                let url = format!("{}/{}", update::LATEST_URL, update::BUILD_FILE);
                let found = update::fetch_text(&url).and_then(|text| {
                    Release::parse(&text).ok_or_else(|| "the build file is unreadable".into())
                });
                let next = match found {
                    Ok(r) if r.is_newer_than(env!("GRUBCRAFT_COMMIT"), build_time()) => {
                        logln!(
                            "grubcraft: update: {} is newer than this build",
                            r.short_commit()
                        );
                        Phase::Available(r)
                    }
                    Ok(r) => {
                        logln!(
                            "grubcraft: update: up to date (latest is {})",
                            r.short_commit()
                        );
                        Phase::Idle
                    }
                    Err(e) => {
                        // Offline, most likely: say nothing on the menu.
                        logln!("grubcraft: update check: {e}");
                        Phase::Idle
                    }
                };
                Self::set(&phase, next);
            });
        if started.is_err() {
            Self::set(&self.phase, Phase::Idle);
        }
    }

    /// The main menu's Update button: download, check and swap in the
    /// newer build on a thread.
    pub fn install(&mut self) {
        let release = match self.phase() {
            Phase::Available(r) => r,
            // "Try again" after a failure: check first.
            Phase::Failed(_) => {
                self.last_check = None;
                Self::set(&self.phase, Phase::Idle);
                self.check_if_due();
                return;
            }
            _ => return,
        };
        let Some(asset) = update::zip_name().and_then(|n| release.asset(n)).cloned() else {
            Self::set(
                &self.phase,
                Phase::Failed("this build has no download for this system".into()),
            );
            return;
        };
        Self::set(&self.phase, Phase::Downloading(0, asset.size));
        let phase = Arc::clone(&self.phase);
        let started = std::thread::Builder::new()
            .name("update".into())
            .spawn(move || {
                let result = (|| {
                    let install = Install::current()?;
                    let zip = download_path(&asset.name)?;
                    let url = format!("{}/{}", update::LATEST_URL, asset.name);
                    logln!("grubcraft: update: downloading {url} to {}", zip.display());
                    update::download(&url, &zip, &mut |done| {
                        Self::set(&phase, Phase::Downloading(done, asset.size));
                    })?;
                    Self::set(&phase, Phase::Installing);
                    let applied = update::verify(&zip, &asset).and_then(|()| install.apply(&zip));
                    let _ = std::fs::remove_file(&zip);
                    applied?;
                    logln!(
                        "grubcraft: update: {} installed in {}",
                        release.short_commit(),
                        install.root.display()
                    );
                    Ok::<_, String>(install)
                })();
                Self::set(
                    &phase,
                    match result {
                        Ok(install) => Phase::Installed(install),
                        Err(e) => {
                            logln!("grubcraft: update failed: {e}");
                            Phase::Failed(e)
                        }
                    },
                );
            });
        if started.is_err() {
            Self::set(
                &self.phase,
                Phase::Failed("could not start the download".into()),
            );
        }
    }

    /// Start the new build. True when it started and this copy should quit.
    pub fn restart(&self) -> bool {
        let Phase::Installed(install) = self.phase() else {
            return false;
        };
        match install.relaunch() {
            Ok(()) => true,
            Err(e) => {
                logln!("grubcraft: update: {e}");
                Self::set(
                    &self.phase,
                    Phase::Failed(format!("{e}. Start Grubcraft again by hand")),
                );
                false
            }
        }
    }

    /// What the main menu shows.
    pub fn note(&self) -> Option<UpdateNote> {
        Some(match self.phase() {
            Phase::Idle | Phase::Checking => return None,
            Phase::Available(r) => UpdateNote::Available(format!(
                "A newer build is out: main @ {}, {}",
                r.short_commit(),
                age(r.time)
            )),
            Phase::Downloading(done, total) => {
                let percent = (done.saturating_mul(100) / total.max(1)).min(100);
                UpdateNote::Busy(format!(
                    "Downloading the update: {percent}% of {} MB",
                    total.div_ceil(1_000_000)
                ))
            }
            Phase::Installing => UpdateNote::Busy("Checking and installing the update...".into()),
            Phase::Installed(_) => UpdateNote::Ready,
            Phase::Failed(e) => UpdateNote::Failed(format!("Update failed: {e}")),
        })
    }
}

/// Where a zip is downloaded: the game's own folder of settings and logs.
fn download_path(name: &str) -> Result<PathBuf, String> {
    gc_ui::settings::app_dir()
        .map(|d| d.join("updates").join(name))
        .ok_or_else(|| "no folder to download into".into())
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
    if !enabled() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("update clean-up".into())
        .spawn(|| {
            if let Ok(install) = Install::current() {
                update::clean_up_patiently(&install, Duration::from_secs(30));
            }
        });
}

/// `grubcraft --apply-update <zip>`: swap the zip into this install and
/// quit, as the Update button does after its download (CI runs this on
/// the zip it built, on the Mac and Windows). Returns the exit code.
pub fn apply_from_command_line(zip: &str) -> i32 {
    let result = Install::current().and_then(|install| {
        install.apply(std::path::Path::new(zip))?;
        Ok(install)
    });
    match result {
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

    #[test]
    fn says_how_old_a_build_is() {
        let now = gc_platform::diag::unix_now();
        assert_eq!(age(now), "made under an hour ago");
        assert_eq!(age(now - 3600), "made 1 hour ago");
        assert_eq!(age(now - 5 * 3600), "made 5 hours ago");
        assert_eq!(age(now - 3 * 86_400), "made 3 days ago");
    }

    #[test]
    fn shows_progress_and_failures() {
        let u = Updater::new();
        assert_eq!(u.note(), None);
        Updater::set(&u.phase, Phase::Downloading(230_000_000, 460_000_000));
        assert_eq!(
            u.note(),
            Some(UpdateNote::Busy(
                "Downloading the update: 50% of 460 MB".into()
            ))
        );
        Updater::set(&u.phase, Phase::Failed("the download failed".into()));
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
