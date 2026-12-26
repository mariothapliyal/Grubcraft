//! Every battle saved as a replay, and the list the Replays screen shows
//! (docs/11-networking.md, "Save, load and replays").
//!
//! A battle is recorded from its first tick with `gc_replay::Recorder` and
//! saved to a `replays` folder beside `settings.ron`: once a minute while it
//! lasts, when it is decided, and when you leave it. The newest
//! [`KEEP`] are kept, and older ones of matches that can still be gone on
//! with. A desync report is the same file, saved to
//! `desync-reports` with the tick the worlds parted at.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, UNIX_EPOCH};

use gc_platform::localtime::{self, Civil};
use gc_platform::logln;
use gc_replay::{EXTENSION, Header, Info, Player, Replay};
use gc_sim::{Capacities, TICKS_PER_SECOND};
use gc_ui::ReplayEntry;
use gc_ui::lobby::{NAME_BYTES, cut_to};

use gc_match::battle::Party;

/// Saved replays kept in the folder; older ones are deleted.
pub const KEEP: usize = 50;
/// How many unfinished matches older than those are kept all the same.
const KEEP_SAVES: usize = 20;
/// A battle's recording is saved this often while it is played.
pub const SAVE_EVERY: u32 = 60 * TICKS_PER_SECOND;

/// `name` beside the settings file, or in the working folder.
fn beside_settings(name: &str) -> PathBuf {
    gc_ui::settings::app_dir().map_or_else(|| PathBuf::from(name), |d| d.join(name))
}

pub fn folder() -> PathBuf {
    beside_settings("replays")
}

pub fn desync_folder() -> PathBuf {
    beside_settings("desync-reports")
}

/// Seconds since 1970 now.
pub fn now() -> u64 {
    gc_platform::diag::unix_now()
}

/// When a replay was saved (`at`, seconds since 1970), as the list says it
/// at `now`: "Today 6:09 pm", "Yesterday 9:00 am", "22 Dec, 4:47 pm", with
/// the year for another year's, on the player's own clock. Where the system
/// cannot say the local time, it is UTC and says so.
fn when(at: u64, now: u64) -> String {
    match (localtime::local(at), localtime::local(now)) {
        (Some(then), Some(today)) => {
            // About noon the day before: a day whose clocks change is an
            // hour longer or shorter than 24.
            let since_noon = 43_200 + u64::from(today.hour) * 3600 + u64::from(today.minute) * 60;
            let yesterday = localtime::local(now.saturating_sub(since_noon));
            said(then, today, yesterday.unwrap_or(today))
        }
        _ => format!("{} UTC", date_time(at)),
    }
}

/// When the file at `path` was saved, as the lists say it.
pub fn saved_when(path: &Path) -> Option<String> {
    let at = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let since = at.duration_since(UNIX_EPOCH).ok()?;
    Some(when(since.as_secs(), now()))
}

/// [`when`] for dates already worked out.
fn said(then: Civil, today: Civil, yesterday: Civil) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let hour = match then.hour % 12 {
        0 => 12,
        h => h,
    };
    let half = if then.hour < 12 { "am" } else { "pm" };
    let clock = format!("{hour}:{:02} {half}", then.minute);
    let same = |d: Civil| (d.year, d.month, d.day) == (then.year, then.month, then.day);
    let month = MONTHS[usize::from(then.month.clamp(1, 12) - 1)];
    if same(today) {
        format!("Today {clock}")
    } else if same(yesterday) {
        format!("Yesterday {clock}")
    } else if then.year == today.year {
        format!("{} {month}, {clock}", then.day)
    } else {
        format!("{} {month} {}, {clock}", then.day, then.year)
    }
}

/// `secs` since 1970 as "2026-10-15 21:50" (UTC).
pub fn date_time(secs: u64) -> String {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Howard Hinnant's days-to-civil.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60
    )
}

/// Where to save a new recording made at `secs`: the date and time come
/// first, so the newest sorts last.
/// Never one already there: a second recording in the same second gets a
/// number.
pub fn new_path(dir: &Path, secs: u64, what: &str) -> PathBuf {
    let stamp = format!(
        "{}-{:02} {what}",
        date_time(secs).replace(':', "-"),
        secs % 60
    );
    (1..)
        .map(|n| match n {
            1 => dir.join(format!("{stamp}.{EXTENSION}")),
            n => dir.join(format!("{stamp} {n}.{EXTENSION}")),
        })
        .find(|p| !p.exists())
        .expect("a free name")
}

/// Save `replay` to `path`, making its folder. A crash while saving leaves
/// the earlier copy, not a torn file.
pub fn save(replay: &Replay, path: &Path) -> Result<(), String> {
    replay.save(path).map_err(|e| e.to_string())
}

/// The replay files in `dir`, oldest first (none if there is no folder).
fn files(dir: &Path) -> Vec<PathBuf> {
    gc_replay::files_in(dir).unwrap_or_default()
}

/// Delete all but the newest `keep` replays in `dir`, and what a game that
/// was killed as it saved left half written. Older matches that can still be
/// gone on with stay, up to [`KEEP_SAVES`] of them.
pub fn prune(dir: &Path, keep: usize) {
    let mut old = files(dir);
    old.truncate(old.len().saturating_sub(keep));
    let mut saves = 0;
    old.reverse();
    old.retain(|path| {
        let save = saves < KEEP_SAVES
            && Replay::read_header(path).is_ok_and(|info| crate::unfinished::is_save(&info));
        saves += usize::from(save);
        !save
    });
    for file in old.into_iter().chain(half_written(dir)) {
        if let Err(e) = std::fs::remove_file(&file) {
            logln!("grubcraft: could not delete {}: {e}", file.display());
        }
    }
}

/// The files `gc_platform::fsutil::write_atomic` was still writing when
/// their game ended: hours old, so no other running game's.
fn half_written(dir: &Path) -> Vec<PathBuf> {
    let partial = format!(".{}.tmp", EXTENSION);
    let left = |e: &std::fs::DirEntry| {
        let age = (e.metadata().and_then(|m| m.modified()).ok()).and_then(|t| t.elapsed().ok());
        e.file_name().to_string_lossy().contains(&partial)
            && age.is_some_and(|a| a > Duration::from_secs(3 * 3600))
    };
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries.filter(left).map(|e| e.path()).collect()
}

/// The sides of a match as a replay header names them.
pub fn players(parties: &[Party]) -> Vec<Player> {
    parties
        .iter()
        .map(|p| Player {
            name: p.name.clone(),
            color: p.color,
            faction: p.faction.map(|f| f.index() as u8),
        })
        .collect()
}

/// Most bytes of a side's name in a replay: a player's name after the
/// longest colour's ("Violet (Mario)").
const SIDE_BYTES: usize = NAME_BYTES + 16;

/// The sides a replay recorded, or none for one recorded without them. The
/// file may come from anyone, so a name too long to show is cut.
pub fn parties(header: &Header) -> Vec<Party> {
    header
        .players
        .iter()
        .map(|p| {
            let mut name = p.name.clone();
            cut_to(&mut name, SIDE_BYTES);
            Party {
                name,
                color: p.color,
                // A number no faction has (a newer build's) reads as unknown.
                faction: p.faction.and_then(gc_ai::Faction::from_u8),
            }
        })
        .collect()
}

/// "Red (Mario) v Blue (AI 2)", sides on one team joined by "and", by the
/// colours they are shown in here.
pub fn title(replay: &Info, colorblind: bool) -> String {
    let mut names = parties(&replay.header);
    if names.is_empty() {
        return replay.note.clone();
    }
    crate::team_colors::repaint(&mut names, colorblind);
    let mut teams: Vec<u8> = replay.teams.clone();
    teams.sort_unstable();
    teams.dedup();
    let sides: Vec<String> = teams
        .iter()
        .map(|&t| {
            let on: Vec<&str> = (replay.teams.iter().zip(&names))
                .filter(|&(&team, _)| team == t)
                .map(|(_, p)| p.name.as_str())
                .collect();
            on.join(" and ")
        })
        .collect();
    sides.join(" v ")
}

/// The game's regiment types for each kind of match, by name in table
/// order.
#[derive(Clone, Debug, Default)]
pub struct UnitTypes {
    pub field: Vec<String>,
    /// The roster's, then the creep camps'.
    pub conquest: Vec<String>,
    /// How many of Conquest's are the roster's.
    pub roster: usize,
}

/// Whether a recording that names `names` was played on Conquest's table
/// (`conquest`, its first `roster` types the roster's), as it is or as it
/// was.
pub(crate) fn on_roster(names: &[String], conquest: &[String], roster: usize) -> bool {
    !names.is_empty() && places(names, conquest, roster).is_some()
}

/// Where in `table` each of a recording's unit types `names` is, if the
/// recording can be shown with it. The table may have grown since, at its
/// end or between the first `roster` types and the creep camps' after them
/// (as when the siege crews joined the roster); but no roster type may have
/// moved, for the rest of the game's data goes by their ids.
pub(crate) fn places(names: &[String], table: &[String], roster: usize) -> Option<Vec<usize>> {
    let mut from = 0;
    (names.iter().enumerate())
        .map(|(id, name)| {
            let at = from + table.get(from..)?.iter().position(|n| n == name)?;
            from = at + 1;
            (at == id || at >= roster).then_some(at)
        })
        .collect()
}

/// Why this build can't show `replay`, if it can't: unit ids name entries
/// in the game's unit table (Conquest's own in a Conquest match), so every
/// type it names must be in the game's still (see [`places`]; a file from
/// before the header kept the names can only be checked for the table's
/// size), and the game draws no more regiments than its capacity.
pub fn unplayable(replay: &Info, unit_types: &UnitTypes, capacity: Capacities) -> Option<String> {
    let types = if replay.conquest {
        &unit_types.conquest
    } else {
        &unit_types.field
    };
    let names = &replay.header.unit_names;
    // A Field Battle plays on the roster table too (since the Army picker
    // offered every faction's full roster), so either table will do.
    let same = if names.is_empty() {
        replay.units == types.len()
    } else {
        on_roster(names, &unit_types.conquest, unit_types.roster)
            || (!replay.conquest && unit_types.field.starts_with(names))
    };
    if !same {
        Some("Made with other unit data: this build can't show it".into())
    } else if replay.regiments > capacity.regiments {
        Some("Too many regiments for this build to show".into())
    } else {
        None
    }
}

/// The saved replays in `dir`, newest first, as the Replays screen lists
/// them. One this build can't show (another format, or a unit table of a
/// different size, so its unit ids name other regiments) says why.
pub fn list(
    dir: &Path,
    unit_types: &UnitTypes,
    capacity: Capacities,
    data_hash: u64,
    colorblind: bool,
) -> Vec<ReplayEntry> {
    files(dir)
        .into_iter()
        .rev()
        .map(|path| {
            let saved = saved_when(&path).map_or(String::new(), |when| format!("{when}, "));
            match Replay::read_header(&path) {
                Ok(r) => {
                    let mut detail = format!("{saved}{} long", gc_ai::lens::clock(r.ticks));
                    if r.header.data_hash != 0 && r.header.data_hash != data_hash {
                        detail.push_str(", older game data");
                    }
                    if r.header.sim_version != Some(gc_sim::SIM_VERSION) {
                        detail.push_str(", other rules: may play differently");
                    }
                    ReplayEntry {
                        title: title(&r, colorblind),
                        detail,
                        unplayable: unplayable(&r, unit_types, capacity),
                        path,
                    }
                }
                Err(e) => ReplayEntry {
                    title: path
                        .file_stem()
                        .map_or(String::new(), |n| n.to_string_lossy().into_owned()),
                    detail: String::new(),
                    unplayable: Some(e.to_string()),
                    path,
                },
            }
        })
        .collect()
}

/// The list [`list_in_background`] will send.
pub type Listing = mpsc::Receiver<Vec<ReplayEntry>>;

/// [`list`] on a thread of its own: it reads the header of every replay in
/// the folder, which the frame loop shouldn't wait for. The list
/// arrives on the channel; if the thread can't start, the channel closes
/// with nothing sent.
pub fn list_in_background(
    dir: PathBuf,
    unit_types: UnitTypes,
    capacity: Capacities,
    data_hash: u64,
    colorblind: bool,
) -> Listing {
    let (send, listing) = mpsc::channel();
    let started = std::thread::Builder::new()
        .name("replay-list".into())
        .spawn(move || {
            // The receiver is gone if the menu asked again; nobody wants this one.
            let _ = send.send(list(&dir, &unit_types, capacity, data_hash, colorblind));
        });
    if let Err(e) = started {
        logln!("grubcraft: could not start the replay list: {e}");
    }
    listing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_says_when_in_words() {
        let at = |year, month, day, hour, minute| Civil {
            year,
            month,
            day,
            hour,
            minute,
        };
        let today = at(2026, 12, 23, 9, 0);
        let yesterday = at(2026, 12, 22, 9, 0);
        let say = |then| said(then, today, yesterday);
        assert_eq!(say(at(2026, 12, 23, 0, 5)), "Today 12:05 am");
        assert_eq!(say(at(2026, 12, 22, 18, 9)), "Yesterday 6:09 pm");
        assert_eq!(say(at(2026, 12, 2, 16, 47)), "2 Dec, 4:47 pm");
        assert_eq!(say(at(2025, 12, 22, 12, 0)), "22 Dec 2025, 12:00 pm");
    }

    #[test]
    fn dates_read_as_people_write_them() {
        assert_eq!(date_time(0), "1970-01-01 00:00");
        // 2026-10-15 21:50:07 UTC.
        assert_eq!(date_time(1_792_101_007), "2026-10-15 21:50");
        assert_eq!(date_time(951_782_400), "2000-02-29 00:00");
        let p = new_path(Path::new("r"), 1_792_101_007, "Field Battle");
        assert_eq!(p, Path::new("r/2026-10-15 21-50-07 Field Battle.gcr"));
    }

    /// A recording of an empty drill field.
    fn recorder() -> gc_replay::Recorder {
        let units = gc_sim::scenario::DRILL_UNITS;
        let setup = gc_sim::MatchSetup {
            seed: 1,
            capacities: gc_sim::Capacities { regiments: 8 },
            units: &units,
            map_tiles: 32,
            nav: &[],
            teams: &[0, 1],
            ground: gc_sim::Ground::FLAT,
            champions: false,
            sky: gc_sim::Sky::STILL,
            generals: true,
        };
        let world = gc_sim::World::new(&setup);
        gc_replay::Recorder::new(&setup, &world, "test")
    }

    #[test]
    fn only_the_newest_are_kept_and_listed_first() {
        let dir = std::env::temp_dir().join(format!("grubcraft-replays-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let units = gc_sim::scenario::DRILL_UNITS;
        let mut rec = recorder();
        rec.header_mut().players = players(&[
            Party {
                name: "Red (Mario)".into(),
                color: [1, 2, 3],
                faction: Some(gc_ai::Faction::Brood),
            },
            Party {
                name: "Blue (AI 2)".into(),
                color: [4, 5, 6],
                faction: None,
            },
        ]);
        let replay = rec.finish();
        for s in 0..5 {
            save(&replay, &new_path(&dir, 1_792_101_000 + s, "Field Battle")).unwrap();
        }
        // A second recording in the same second gets its own name.
        let again = new_path(&dir, 1_792_101_004, "Field Battle");
        assert!(again.ends_with("2026-10-15 21-50-04 Field Battle 2.gcr"));
        std::fs::write(dir.join("junk.gcr"), b"not a replay").unwrap();
        // One a game was killed over hours ago, and one being written now.
        let (stale, fresh) = (dir.join("a.gcr.tmp7"), dir.join("b.gcr.tmp8"));
        std::fs::write(&fresh, b"half").unwrap();
        let file = std::fs::File::create(&stale).unwrap();
        let long_ago = std::time::SystemTime::now() - Duration::from_secs(4 * 3600);
        file.set_modified(long_ago).unwrap();
        prune(&dir, 3);
        assert!(!stale.exists() && fresh.exists());
        // The recording keeps no unit names, as files from before format
        // 15 don't, so only the table's size is checked.
        let types = |n: usize| UnitTypes {
            field: (0..n).map(|i| format!("unit {i}")).collect(),
            conquest: (0..=n).map(|i| format!("unit {i}")).collect(),
            roster: n + 1,
        };
        let listed = list(&dir, &types(units.len()), Capacities::default(), 0, true);
        assert_eq!(listed.len(), 3, "{listed:?}");
        // "junk" sorts after the dates, so it is the newest.
        assert!(listed[0].unplayable.is_some());
        // Neither side has a lobby colour here, so the palette leaves both.
        assert_eq!(listed[1].title, "Red (Mario) v Blue (AI 2)");
        assert!(
            listed[1]
                .path
                .ends_with("2026-10-15 21-50-04 Field Battle.gcr")
        );
        assert!(listed[1].unplayable.is_none());
        assert_eq!(
            list(
                &dir,
                &types(units.len() + 1),
                Capacities::default(),
                0,
                false
            )[1]
            .unplayable
            .as_deref()
            .map(|s| &s[..10]),
            Some("Made with ")
        );
        let listing = list_in_background(
            dir.clone(),
            types(units.len()),
            Capacities::default(),
            0,
            false,
        );
        let later = listing
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the list arrives");
        assert_eq!(later.len(), listed.len());
        assert_eq!(later[1].title, listed[1].title);
        assert_eq!(later[1].path, listed[1].path);
        let back = parties(&Replay::load(&listed[1].path).unwrap().header);
        assert_eq!(back[0].faction, Some(gc_ai::Faction::Brood));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// An unfinished match older than the replays kept is not thrown away
    /// with them.
    #[test]
    fn an_old_match_that_can_be_gone_on_with_is_kept() {
        let dir = std::env::temp_dir().join(format!("gc-saves-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let save_at = |second: u64, ended: bool| {
            let mut replay = recorder().finish();
            replay.ticks = 60 * gc_sim::TICKS_PER_SECOND;
            replay.header.resume = vec![1];
            replay.header.result = ended.then_some(gc_sim::Verdict {
                holder: 0,
                tick: 9,
                by: gc_sim::Win::Keep,
            });
            let path = new_path(&dir, 1_792_101_000 + second, "Conquest");
            save(&replay, &path).unwrap();
            path
        };
        let (left, over) = (save_at(0, false), save_at(1, true));
        let newest = save_at(2, true);
        prune(&dir, 1);
        assert!(left.exists() && !over.exists() && newest.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_title_names_the_sides_by_the_colours_shown() {
        let side = |name: &str, color: u8| Player {
            name: name.into(),
            color: gc_ui::lobby::team_color(color, false).1,
            faction: None,
        };
        let info = Info {
            header: Header {
                players: vec![side("Red (Mario)", 0), side("Bone (AI 2)", 3)],
                ..Header::default()
            },
            teams: vec![0, 1],
            ..Info::default()
        };
        assert_eq!(title(&info, false), "Red (Mario) v Bone (AI 2)");
        assert_eq!(title(&info, true), "Orange (Mario) v White (AI 2)");
    }

    #[test]
    fn a_long_name_in_a_replay_is_cut() {
        let side = |name: &str| Player {
            name: name.into(),
            color: [1, 2, 3],
            faction: None,
        };
        let longest = format!("Violet ({})", "é".repeat(NAME_BYTES / 2));
        let header = Header {
            players: vec![side(&longest), side(&"é".repeat(5_000))],
            ..Header::default()
        };
        let back = parties(&header);
        assert_eq!(back[0].name, longest);
        assert_eq!(back[1].name, "é".repeat(SIDE_BYTES / 2));
    }

    #[test]
    fn a_replay_with_unit_names_needs_the_same_table() {
        let names = |n: &[&str]| n.iter().map(|&s| s.to_string()).collect::<Vec<_>>();
        let types = UnitTypes {
            field: names(&["Spears", "Bows"]),
            conquest: names(&["Hand"]),
            roster: 1,
        };
        let mut info = Info {
            units: 2,
            header: Header {
                unit_names: names(&["Spears", "Bows"]),
                ..Header::default()
            },
            ..Info::default()
        };
        let caps = Capacities::default();
        assert_eq!(unplayable(&info, &types, caps), None);
        // The same size in another order names other regiments.
        info.header.unit_names = names(&["Bows", "Spears"]);
        assert!(unplayable(&info, &types, caps).is_some());
        // A Conquest replay is checked against Conquest's table.
        info.conquest = true;
        info.units = 1;
        info.header.unit_names = names(&["Hand"]);
        assert_eq!(unplayable(&info, &types, caps), None);
    }

    /// Siege crews joined the roster after some recordings were made, and
    /// moved the creeps' types after it along.
    #[test]
    fn places_finds_the_types_of_a_table_that_has_grown() {
        let names = |n: &[&str]| n.iter().map(|&s| s.to_string()).collect::<Vec<_>>();
        let table = names(&["Hands", "Yari", "Sappers", "Gutworms", "Harpies", "Caravan"]);
        let at = |n: &[&str]| places(&names(n), &table, 3);
        assert_eq!(at(&["Hands", "Yari"]), Some(vec![0, 1]));
        assert_eq!(
            at(&["Hands", "Yari", "Gutworms", "Caravan"]),
            Some(vec![0, 1, 3, 5])
        );
        // A roster type that moved, a changed order and a type since gone.
        assert_eq!(at(&["Hands", "Sappers"]), None);
        assert_eq!(at(&["Hands", "Yari", "Harpies", "Gutworms"]), None);
        assert_eq!(at(&["Hands", "Yari", "Wyrms"]), None);
    }

    /// The golden replays are there to be watched too, and stay so when
    /// the unit tables grow.
    #[test]
    fn every_golden_replay_opens() {
        let data = crate::data::load();
        let name = |u: &gc_data::UnitRecord| u.name().to_string();
        let types = UnitTypes {
            field: data.units.iter().map(name).collect(),
            conquest: crate::conquest::unit_records(&data).map(name).collect(),
            roster: data.conquest_units.len(),
        };
        let buildings = crate::buildings::Table::new(&data).stats;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../replays");
        let goldens = files(&dir);
        assert!(!goldens.is_empty());
        for path in goldens {
            let info = Replay::read_header(&path).unwrap();
            let why = unplayable(&info, &types, Capacities::default());
            assert_eq!(why, None, "{}", path.display());
            let named = info.header.unit_names.len();
            assert!(
                named == info.units || (named == 0 && info.units == types.field.len()),
                "{} names {named} of its {} unit types",
                path.display(),
                info.units
            );
            // Its buildings are found among the game's, and are the same.
            if let Some(c) = &Replay::load(&path).unwrap().conquest {
                let places = crate::buildings::places_of(&c.buildings, &buildings)
                    .unwrap_or_else(|| panic!("{} has lost a building", path.display()));
                for (was, at) in c.buildings.iter().zip(places) {
                    let is = &buildings[at];
                    assert_eq!(
                        (was.tier, was.width, was.depth),
                        (is.tier, is.width, is.depth),
                        "{}: {}",
                        path.display(),
                        data.buildings[at].name()
                    );
                }
            }
        }
    }
}
