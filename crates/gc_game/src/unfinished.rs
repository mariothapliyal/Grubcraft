//! Going on with a match that was left before its end: "Continue" and
//! "Saved matches" on the main menu, alone or with the friends who played it
//! (whoever goes on with it hosts it: `gc_net::Lan::resume`).
//!
//! Every match is recorded and saved each minute and on the way out, so
//! nothing has to be saved by hand and a crash costs a minute at most. The
//! recording's header also carries what is packed here: who sat where, and
//! what this machine's player had on screen. The world itself is not in the
//! file; the recording is played again to where it stops
//! (`making::play_to`), which is why only the rules it was played by can go
//! on with it.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use gc_platform::logln;
use gc_replay::{Info, Replay};
use gc_sim::{Capacities, RegimentHandle, StructureHandle, TICKS_PER_SECOND};
use gc_ui::lobby::{GameMode, MatchStart, SlotKind};
use gc_ui::post_game::clock;
use gc_ui::{Network, SavedMatch};
use glam::Vec2;

use crate::coach::Tutorial;
use crate::match_setup::{MatchKind, Unfinished};
use crate::{Arc, Running, replays};

/// A match shorter than this isn't worth going on with.
const WORTH_IT: u32 = 60 * TICKS_PER_SECOND;

/// What a player had on screen that the world does not hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Desk {
    /// Where the camera looked, from how far and which way.
    focus: Vec2,
    distance: f32,
    yaw: f32,
    /// Control groups 0 to 9.
    groups: [Vec<RegimentHandle>; 10],
    /// The groups that hold buildings instead. Saved after the rest, so a
    /// desk that stops before them has none.
    buildings: [Vec<StructureHandle>; 10],
    /// The tutorial's step, if one was on: a byte at the very end.
    tutorial: Option<u8>,
}

impl Desk {
    fn write(&self, out: &mut Vec<u8>) {
        for v in [self.focus.x, self.focus.y, self.distance, self.yaw] {
            out.extend(v.to_le_bytes());
        }
        for group in &self.groups {
            out.extend((group.len() as u32).to_le_bytes());
            for h in group {
                out.extend(h.index.to_le_bytes());
                out.extend(h.generation.to_le_bytes());
            }
        }
        for group in &self.buildings {
            out.extend((group.len() as u32).to_le_bytes());
            for h in group {
                out.extend(h.index.to_le_bytes());
                out.extend(h.generation.to_le_bytes());
            }
        }
        out.extend(self.tutorial);
    }

    /// `None` for bytes it did not write.
    fn read(mut bytes: &[u8]) -> Option<Desk> {
        fn take<const N: usize>(from: &mut &[u8]) -> Option<[u8; N]> {
            let (&word, rest) = from.split_first_chunk()?;
            *from = rest;
            Some(word)
        }
        let from = &mut bytes;
        let mut look = [0.0; 4];
        for v in &mut look {
            *v = f32::from_le_bytes(take(from)?);
        }
        if look.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let [x, y, distance, yaw] = look;
        let mut groups: [Vec<RegimentHandle>; 10] = Default::default();
        for group in &mut groups {
            for _ in 0..u32::from_le_bytes(take(from)?) {
                group.push(RegimentHandle {
                    index: u32::from_le_bytes(take(from)?),
                    generation: u16::from_le_bytes(take(from)?),
                });
            }
        }
        let mut buildings: [Vec<StructureHandle>; 10] = Default::default();
        if !from.is_empty() {
            for group in &mut buildings {
                for _ in 0..u32::from_le_bytes(take(from)?) {
                    group.push(StructureHandle {
                        index: u32::from_le_bytes(take(from)?),
                        generation: u16::from_le_bytes(take(from)?),
                    });
                }
            }
        }
        Some(Desk {
            focus: Vec2::new(x, y),
            distance,
            yaw,
            groups,
            buildings,
            tutorial: from.first().copied(),
        })
    }
}

/// What a recording's header carries for its match to be gone on with
/// ([`gc_replay::Header::resume`]): how long the start is, the start, and
/// the desk.
fn pack(start: &[u8], desk: &Desk) -> Vec<u8> {
    let mut out = (start.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(start);
    desk.write(&mut out);
    out
}

/// The start's bytes and the desk's.
fn unpack(resume: &[u8]) -> Option<(&[u8], &[u8])> {
    let (&len, rest) = resume.split_first_chunk()?;
    rest.split_at_checked(u32::from_le_bytes(len) as usize)
}

/// What a match goes on from, out of its recording's header.
fn read(resume: &[u8]) -> Option<(MatchStart, u64, Desk)> {
    let (start, desk) = unpack(resume)?;
    let (start, roll) = gc_net::read_start(start)?;
    Some((start, roll, Desk::read(desk).unwrap_or_default()))
}

/// Whether the match of `info` was left before its end, under this build's
/// rules: what is worth keeping longer than a replay.
pub(crate) fn is_save(info: &Info) -> bool {
    let h = &info.header;
    h.result.is_none()
        && h.desync_tick.is_none()
        && info.ticks >= WORTH_IT
        && h.sim_version == Some(gc_sim::SIM_VERSION)
        && !h.resume.is_empty()
}

/// The matches that can be gone on with, newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Found {
    matches: Vec<SavedMatch>,
    /// The one "Continue" goes on with.
    next: Option<usize>,
}

/// The other people in the match `start` began, by name.
fn friends(start: &MatchStart) -> Vec<String> {
    (start.players.iter().enumerate())
        .filter(|&(i, s)| i != start.local_player && s.kind == SlotKind::Human)
        .map(|(_, s)| s.name.clone())
        .collect()
}

/// What decides whether a recording's match can be gone on with here.
struct Here {
    unit_types: replays::UnitTypes,
    capacity: Capacities,
    data_hash: u64,
    /// Whether sides are named by the colour-blind palette's colours.
    colorblind: bool,
}

impl Here {
    /// What the match of `info` goes on from, if it can be gone on with.
    fn open(&self, info: &Info) -> Option<(MatchStart, u64, Desk)> {
        let can = is_save(info)
            && info.header.data_hash == self.data_hash
            && replays::unplayable(info, &self.unit_types, self.capacity).is_none();
        (can.then(|| read(&info.header.resume))?).filter(|(start, ..)| self.fits(start, info))
    }

    /// The match `start` of `info`, recorded in the file `path`, as the menu
    /// lists it.
    fn entry(&self, info: &Info, start: &MatchStart, path: PathBuf) -> SavedMatch {
        let mode = start.settings.mode.name();
        SavedMatch {
            label: format!("{mode}, {}", clock(info.ticks / TICKS_PER_SECOND)),
            title: replays::title(info, self.colorblind),
            detail: match replays::saved_when(&path) {
                Some(when) => format!("{}, {when}", start.settings.map_name()),
                None => start.settings.map_name().into(),
            },
            friends: friends(start),
            path,
        }
    }

    /// Whether `start` can be what the match of `info` began as: a side for
    /// each player, the same kind of match, on the unit table every lobby
    /// match has, and on a map this build makes the same.
    fn fits(&self, start: &MatchStart, info: &Info) -> bool {
        start.players.len() == info.teams.len()
            && start.settings.mode.has_buildings() == info.conquest
            && info.units == self.unit_types.conquest.len()
            && info.header.map_maker == Some(gc_map::MAP_MAKER)
    }

    /// The matches in `dir` that can be gone on with.
    fn all(&self, dir: &Path) -> Found {
        let files = gc_replay::files_in(dir).unwrap_or_default().into_iter();
        let read = |path: PathBuf| Some((Replay::read_header(&path).ok()?, path));
        self.pick(files.rev().filter_map(read))
    }

    /// Those of `matches`, newest first, that can be gone on with. Continue
    /// takes the newest, but not one left behind for a newer match of its
    /// mode: that one has been given up, unless it is asked for.
    fn pick(&self, matches: impl Iterator<Item = (Info, PathBuf)>) -> Found {
        // Each match once: a player who came back to a friend's match has a
        // recording of it from each time, all from its start. The longest
        // got furthest, and one of them that is over ends the match.
        let mut each: Vec<(MatchStart, Info, PathBuf)> = Vec::new();
        for (info, path) in matches.filter(|(info, _)| info.ticks >= WORTH_IT) {
            let Some((start, ..)) = read(&info.header.resume) else {
                continue;
            };
            let same =
                |(s, ..): &&mut (MatchStart, Info, PathBuf)| start.id != 0 && s.id == start.id;
            match each.iter_mut().find(same) {
                Some((_, known, at)) => {
                    let over = |i: &Info| i.header.result.is_some();
                    let further = (over(&info), info.ticks) > (over(known), known.ticks);
                    if further {
                        (*known, *at) = (info, path);
                    }
                }
                None => each.push((start, info, path)),
            }
        }
        let mut found = Found::default();
        let mut since: Vec<GameMode> = Vec::new();
        for (start, info, path) in each {
            let mode = start.settings.mode;
            if self.open(&info).is_some() {
                if found.next.is_none() && !since.contains(&mode) {
                    found.next = Some(found.matches.len());
                }
                found.matches.push(self.entry(&info, &start, path));
            }
            since.push(mode);
        }
        found
    }
}

/// The matches the menu offers to go on with, and the search for them.
#[derive(Default)]
pub(crate) struct Shelf {
    found: Found,
    looking: Option<Receiver<Found>>,
}

impl Shelf {
    /// Look again, on a thread of its own (it reads the header of file
    /// after file).
    fn look(&mut self, here: Here) {
        let (say, heard) = channel();
        let started = std::thread::Builder::new()
            .name("unfinished".into())
            .spawn(move || {
                // Nobody listens any more if it was asked again since.
                let _ = say.send(here.all(&replays::folder()));
            });
        if let Err(e) = &started {
            logln!("grubcraft: could not look for unfinished matches: {e}");
        }
        self.looking = started.is_ok().then_some(heard);
    }

    /// The matches found, once the search is over.
    fn poll(&mut self) -> &Found {
        match self.looking.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) | None => {}
            Some(answer) => {
                self.found = answer.unwrap_or_default();
                self.looking = None;
            }
        }
        &self.found
    }
}

impl Running {
    fn here(&self) -> Here {
        Here {
            unit_types: self.unit_types(),
            capacity: self.capacities,
            data_hash: self.data_hash,
            colorblind: self.menu.settings().colorblind_palette,
        }
    }

    /// Find the matches that can be gone on with.
    pub(crate) fn look_for_unfinished(&mut self) {
        let here = self.here();
        self.shelf.look(here);
    }

    /// Whether a match of this machine's is on, and undecided: that one is
    /// resumed, not continued. A network match that has ended for this
    /// machine (the host left, say) can only be continued.
    fn at_play(&self) -> bool {
        self.match_started
            && self.recording.is_some()
            && self.online.as_ref().is_none_or(|o| o.ended.is_none())
            && self.battle.as_ref().is_some_and(|b| b.outcome.is_none())
    }

    /// Tell the menu which matches can be gone on with. The one on screen is
    /// resumed instead.
    pub(crate) fn offer_unfinished(&mut self) {
        let playing = (self.at_play().then_some(self.recording.as_ref()).flatten())
            .map(|r| r.saver.path().to_owned());
        let found = self.shelf.poll();
        let others = (found.matches.iter()).filter(|m| Some(&m.path) != playing.as_ref());
        let next = found.next.filter(|_| playing.is_none());
        self.menu.set_saves(others, next);
    }

    /// Go on with the match saved at `path`: alone, or `online`, hosting it
    /// for the friends who played it.
    pub(crate) fn continue_match(&mut self, path: PathBuf, online: bool) {
        // It may be the match on screen, played on since it was last saved.
        self.save_recording_now();
        let here = self.here();
        let loaded = Replay::load(&path).map_err(|e| e.to_string());
        let unfinished = loaded.and_then(|replay| {
            let (mut start, roll, desk) = (here.open(&replay.info()))
                .ok_or("it is over, or was saved by another version of the game")?;
            if online {
                self.host_again(&start, &replay)?;
                // What makes it a network match.
                start.seed = Some(start.settings.map_seed);
            }
            Ok(Unfinished {
                start,
                roll,
                desk,
                replay: Arc::new(replay),
                path: path.clone(),
            })
        });
        match unfinished {
            Ok(u) => {
                logln!("grubcraft: going on with {}", path.display());
                self.start_match_then(MatchKind::Continue(Box::new(u)), |r| {
                    // As the desk was laid out ([`Running::lay_out`]).
                    let tutorial = r.coach.tutorial.take();
                    r.coach_new_match(tutorial, false);
                });
            }
            Err(why) => (self.menu).tell(format!("That match can't be continued: {why}")),
        }
    }

    /// Open the match of `start` to the friends who played it, from where
    /// its recording stops.
    fn host_again(&mut self, start: &MatchStart, replay: &Replay) -> Result<(), String> {
        // What is on the network now ends with it, as when hosting anew.
        self.menu.net().leave();
        let me = self.menu.profile();
        let password = self.menu.saves_password().to_owned();
        let turns = (0..replay.ticks).map(|t| replay.commands_at(t).to_vec());
        (self.menu.net())
            .resume(&me, start, turns.collect(), &password)
            .map_err(|e| e.to_string())
    }

    /// Have the recording carry what is on screen, before it is saved.
    pub(crate) fn note_desk(&mut self) {
        // The unit viewer borrows the camera.
        let camera = (self.viewer.as_ref()).map_or(&self.camera, |v| v.saved_camera());
        let desk = Desk {
            focus: camera.focus,
            distance: camera.distance,
            yaw: camera.yaw,
            groups: self.control_groups.clone(),
            buildings: self.hands.building_groups.clone(),
            tutorial: self.coach.tutorial.as_ref().and_then(Tutorial::left_at),
        };
        if let Some(rec) = &mut self.recording {
            let header = rec.recorder.header_mut();
            if let Some((start, _)) = unpack(&header.resume) {
                header.resume = pack(start, &desk);
            }
        }
    }

    /// Put the desk back as it was.
    pub(crate) fn lay_out(&mut self, desk: Desk) {
        if desk.distance > 0.0 {
            self.camera.yaw = desk.yaw;
            self.camera.set_distance(desk.distance);
            self.cut_to(desk.focus);
        }
        self.control_groups = desk.groups;
        self.hands.building_groups = desk.buildings;
        self.coach.tutorial = desk.tutorial.and_then(Tutorial::at_step);
    }
}

/// What [`gc_replay::Header::resume`] holds at a match's start, from
/// [`gc_net::write_start`].
pub(crate) fn packed(start: &MatchStart, roll: u64) -> Vec<u8> {
    pack(&gc_net::write_start(start, roll), &Desk::default())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use gc_sim::{Verdict, Win};
    use gc_ui::lobby::{LobbySettings, Slot, SlotKind};

    fn start_of(mode: GameMode) -> MatchStart {
        let slot = |kind| Slot {
            kind,
            ..Slot::open(1)
        };
        MatchStart {
            settings: LobbySettings {
                mode,
                map: 0,
                ..LobbySettings::default()
            },
            players: vec![slot(SlotKind::Human), slot(SlotKind::Ai)],
            local_player: 0,
            seed: None,
            id: 0,
        }
    }

    pub(crate) fn start() -> MatchStart {
        start_of(GameMode::Conquest)
    }

    fn desk() -> Desk {
        let mut desk = Desk {
            focus: Vec2::new(120.5, 88.0),
            distance: 64.0,
            yaw: -0.5,
            ..Desk::default()
        };
        desk.groups[3] = vec![
            RegimentHandle {
                index: 70_000,
                generation: 9,
            },
            RegimentHandle {
                index: 2,
                generation: 1,
            },
        ];
        desk.buildings[5] = vec![StructureHandle {
            index: 90_000,
            generation: 3,
        }];
        desk.tutorial = Some(4);
        desk
    }

    #[test]
    fn what_was_on_screen_comes_back() {
        let bytes = pack(&gc_net::write_start(&start(), 77), &desk());
        let (back, roll, laid) = read(&bytes).expect("readable");
        assert_eq!((back.players, roll), (start().players, 77));
        assert_eq!(laid, desk());
        // Cut short, the match is still there, on a bare desk; cut into the
        // start, it is not.
        let (_, _, laid) = read(&bytes[..bytes.len() - 2]).expect("the start is whole");
        assert_eq!(laid, Desk::default());
        assert!(read(&bytes[..20]).is_none());
        assert!(read(&[]).is_none());
    }

    /// A desk saved without the groups' buildings ends after the regiments.
    #[test]
    fn an_older_desk_still_reads() {
        let mut old = desk();
        old.buildings = Default::default();
        old.tutorial = None;
        let mut bytes = pack(&gc_net::write_start(&start(), 77), &old);
        // Ten empty counts are what the older form does not have.
        bytes.truncate(bytes.len() - 10 * 4);
        let (_, _, laid) = read(&bytes).expect("readable");
        assert_eq!(laid, old);
    }

    /// This build, and a Conquest match five minutes in that it can go on
    /// with.
    fn here_and_open() -> (Here, Info) {
        let names = vec![String::from("Hands")];
        let here = Here {
            unit_types: replays::UnitTypes {
                field: Vec::new(),
                conquest: names.clone(),
                roster: names.len(),
            },
            capacity: Capacities { regiments: 64 },
            data_hash: 5,
            colorblind: false,
        };
        let mut open = Info {
            regiments: 64,
            ticks: 5 * 60 * TICKS_PER_SECOND,
            conquest: true,
            units: 1,
            teams: vec![0, 1],
            ..Info::default()
        };
        open.header.unit_names = names;
        open.header.data_hash = 5;
        open.header.sim_version = Some(gc_sim::SIM_VERSION);
        open.header.map_maker = Some(gc_map::MAP_MAKER);
        open.header.resume = packed(&start(), 1);
        (here, open)
    }

    fn won() -> Option<Verdict> {
        Some(Verdict {
            holder: 0,
            tick: 9,
            by: Win::Keep,
        })
    }

    #[test]
    fn only_an_open_match_of_this_build_is_offered() {
        let (here, open) = here_and_open();
        let saved = |info: &Info| {
            let (start, ..) = here.open(info)?;
            Some(here.entry(info, &start, PathBuf::new()))
        };
        assert_eq!(
            saved(&open).map(|m| m.label).as_deref(),
            Some("Conquest, 5:00")
        );

        let no = |change: fn(&mut Info)| {
            let mut info = open.clone();
            change(&mut info);
            saved(&info).is_none()
        };
        assert!(no(|i| i.header.result = won()));
        assert!(no(|i| i.header.sim_version = Some(gc_sim::SIM_VERSION - 1)));
        assert!(no(|i| i.header.data_hash = 6));
        assert!(no(|i| i.header.desync_tick = Some(40)));
        assert!(no(|i| i.header.resume.clear()));
        assert!(no(|i| i.ticks = 100));
        // Its ground would be drawn from the recording, and the computer
        // players would not know where anyone starts.
        assert!(no(|i| i.header.map_maker = None));
        // A header that doesn't belong to the match it is on.
        assert!(no(|i| i.teams = vec![0, 1, 1]));
        assert!(no(|i| i.conquest = false));
        assert!(no(|i| i.units = 2));
    }

    #[test]
    fn a_newer_match_of_the_same_mode_takes_its_place() {
        let (here, open) = here_and_open();
        let mut over = open.clone();
        over.header.result = won();
        let mut short = over.clone();
        short.ticks = 100;
        let mut battle = over.clone();
        battle.header.resume = packed(&start_of(GameMode::FieldBattle), 1);
        let picked = |newest_first: &[&Info]| {
            let files = (newest_first.iter().enumerate())
                .map(|(i, &info)| (info.clone(), PathBuf::from(i.to_string())));
            let found = here.pick(files);
            found.next.map(|i| found.matches[i].path.clone())
        };
        assert_eq!(picked(&[&open, &over]), Some("0".into()));
        assert_eq!(picked(&[&over, &open]), None, "given up");
        assert_eq!(picked(&[&battle, &open]), Some("1".into()));
        assert_eq!(picked(&[&short, &open]), Some("1".into()));
    }

    #[test]
    fn every_open_match_is_listed_and_a_friends_match_once() {
        let (here, open) = here_and_open();
        let mut over = open.clone();
        over.header.result = won();
        let mut online = start();
        online.players[1] = Slot {
            kind: SlotKind::Human,
            name: "Alex".into(),
            ..Slot::open(1)
        };
        let mut with_alex = open.clone();
        // The same friends on the same land, two evenings.
        online.id = 9;
        with_alex.header.resume = packed(&online, 1);
        let mut another = with_alex.clone();
        online.id = 10;
        another.header.resume = packed(&online, 1);
        // Back in Alex's first match, for a short while.
        let mut shorter = with_alex.clone();
        shorter.ticks -= 600;
        // Alex's match was gone on with later, to its end.
        let mut ended = another.clone();
        ended.header.result = won();
        let newest_first = [&over, &open, &shorter, &with_alex, &ended, &another, &open];
        let files = (newest_first.iter().enumerate())
            .map(|(i, &info)| (info.clone(), PathBuf::from(i.to_string())));
        let found = here.pick(files);
        let listed: Vec<_> = (found.matches.iter())
            .map(|m| (m.path.to_str().unwrap(), m.friends.len()))
            .collect();
        assert_eq!(listed, [("1", 0), ("3", 1), ("6", 0)]);
        assert_eq!(found.matches[1].friends, ["Alex"]);
        assert_eq!(found.next, None, "all given up for the one that is over");
    }
}
