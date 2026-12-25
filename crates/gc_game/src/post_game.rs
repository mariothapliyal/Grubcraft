//! The post-game screen in the game (docs/47-the-reach-lives.md, stage 5):
//! turning the match's chronicle into what `gc_ui::post_game` shows, when
//! the screen opens and closes, and what Watch does.
//!
//! The war scroll (`war_scroll.rs`) opens by itself two seconds after a
//! match is decided (and when a replay reaches its end), once per match, and
//! this screen from it; J opens it again at any time. A Siege with its
//! second round to come opens this screen at once. Back to the field closes it and leaves the match as it was; Main
//! menu closes it and opens the Esc menu; Watch opens a replay of the match
//! at that battle; Restage (a Conquest match's battles) fights it again on
//! its own.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gc_match::battle::{Party, party_name};
use gc_match::chronicle::{Battle, Chronicle, Deeds};
use gc_sim::{PlayerId, TICKS_PER_SECOND, Verdict, Win};
use gc_ui::Screen;
use gc_ui::post_game::{
    BattleRow, MAX_BATTLES, PostGame, PostGameEvent, PostGameScreen, PostPlayer, RoundsCard, clock,
};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::match_setup::WatchFrom;
use crate::{MatchKind, Restaging, Running, color_of, hud};

/// How long after a match is decided the screen opens by itself.
pub const OPEN_AFTER: Duration = Duration::from_secs(2);

fn kills(n: u32) -> String {
    format!("{n} kill{}", if n == 1 { "" } else { "s" })
}

fn unit_name(units: &[String], d: &Deeds) -> String {
    (units.get(usize::from(d.unit))).map_or_else(|| "A regiment".into(), Clone::clone)
}

/// "Ashigaru of Mario: 51 kills".
pub fn deadliest_line(d: &Deeds, parties: &[Party], units: &[String]) -> String {
    format!(
        "{} of {}: {}",
        unit_name(units, d),
        party_name(parties, d.owner),
        kills(d.kills)
    )
}

/// The funny stat: the regiment that broke and ran most, else the biggest
/// brawl by regiments drawn in, else the shortest of the big battles.
pub fn funny_line(
    most_routed: Option<&Deeds>,
    battles: &[&Battle],
    parties: &[Party],
    units: &[String],
) -> Option<String> {
    if let Some(d) = most_routed {
        return Some(format!(
            "The {} regiment of {} broke and ran {} times and {}.",
            unit_name(units, d),
            party_name(parties, d.owner),
            d.routs,
            if d.alive { "lived" } else { "fell" },
        ));
    }
    let secs = |b: &Battle| b.last.saturating_sub(b.first) / TICKS_PER_SECOND;
    // The first of equals, so the order of the list (biggest first) decides.
    let crowded = battles
        .iter()
        .copied()
        .rev()
        .max_by_key(|b| b.regiments.len())
        .filter(|b| b.regiments.len() >= 3);
    if let Some(b) = crowded {
        return Some(format!(
            "The biggest brawl drew in {} regiments, at {}.",
            b.regiments.len(),
            clock(b.first / TICKS_PER_SECOND)
        ));
    }
    let quick = battles.iter().copied().rev().min_by_key(|b| secs(b))?;
    Some(format!(
        "The shortest big battle lasted {} seconds and cost {} soldiers.",
        secs(quick).max(1),
        quick.killed()
    ))
}

/// How a Siege was decided, in words (the other wins say it in the plain
/// "Victory" or "Defeat").
pub fn reason(by: Win) -> Option<&'static str> {
    match by {
        Win::Keep => Some("The attackers held the keep"),
        Win::Clock => Some("The defenders held out"),
        _ => None,
    }
}

/// "Victory", "Defeat" or "<Side> wins" for a decided match, with how a
/// Siege was won after it. `won` is the local side's result, if there is a
/// local side.
pub fn headline(verdict: Option<Verdict>, won: Option<bool>, holder: &str) -> String {
    let base = match (verdict, won) {
        (None, _) => return "The match so far".into(),
        (Some(v), _) if v.by == Win::Draw => return "A draw".into(),
        (Some(_), Some(true)) => "Victory".to_string(),
        (Some(_), Some(false)) => "Defeat".to_string(),
        (Some(_), None) => format!("{holder} wins"),
    };
    match verdict.and_then(|v| reason(v.by)) {
        Some(why) => format!("{base} - {why}"),
        None => base,
    }
}

/// How long the attackers took to win by holding the keep, in seconds:
/// the verdict's tick less the tick the battle started on. `None` if the
/// Siege was not won that way.
pub fn keep_secs(verdict: Verdict, battle_start: u32) -> Option<u32> {
    (verdict.by == Win::Keep).then(|| verdict.tick.saturating_sub(battle_start) / TICKS_PER_SECOND)
}

/// "Mario", "Mario and Luigi", "Mario, Luigi and Wario".
pub fn join_names(names: &[String]) -> String {
    match names {
        [] => "nobody".to_string(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// One round of Play both sides in a line: "Round 1: the attack by Mario
/// took the keep in 7:12." or "... was held off."
pub fn round_line(round: u8, attackers: &str, keep: Option<u32>) -> String {
    match keep {
        Some(secs) => format!(
            "Round {round}: the attack by {attackers} took the keep in {}.",
            clock(secs)
        ),
        None => format!("Round {round}: the attack by {attackers} was held off."),
    }
}

/// One side of Play both sides: its players' names, and how many.
pub struct Side<'a> {
    pub names: &'a str,
    pub players: usize,
}

/// How Play both sides ended, in a line: `first` and `second` are the
/// sides that attacked in round 1 and round 2.
pub fn both_sides_result(
    first: &Side,
    second: &Side,
    one: Option<u32>,
    two: Option<u32>,
) -> String {
    use gc_ui::lobby::{BothSides, decide_both_sides};
    // "Mario wins", "Mario and Luigi win".
    let wins = |side: &Side| {
        let verb = crate::buildings::plural(side.players, "wins", "win");
        format!("{} {verb}", side.names)
    };
    let why = if one.is_some() && two.is_some() {
        "the faster attack"
    } else {
        "only they took the keep"
    };
    match decide_both_sides(one, two) {
        BothSides::First => format!("{}: {why}.", wins(first)),
        BothSides::Second => format!("{}: {why}.", wins(second)),
        BothSides::Draw if one.is_some() => "A draw: both took the same time.".to_string(),
        BothSides::Draw => "A draw: neither side took the keep.".to_string(),
    }
}

/// What the screen shows for `chronicle`, and the battle behind each
/// battle row (for Watch and Restage); the rows offer Restage when
/// `restage` (a Conquest match).
pub fn build(
    chronicle: &Chronicle,
    parties: &[Party],
    colors: impl Fn(PlayerId) -> [u8; 3],
    units: &[String],
    (headline, length_ticks): (String, u32),
    restage: bool,
) -> (PostGame, Vec<Battle>) {
    let n = chronicle.players();
    let players = (0..n as PlayerId)
        .map(|p| PostPlayer {
            name: party_name(parties, p),
            color: colors(p),
        })
        .collect();
    let samples = &chronicle.samples;
    let graph = |pick: fn(&gc_match::chronicle::Sample) -> &[u32]| -> Vec<Vec<u32>> {
        (0..n)
            .map(|p| samples.iter().map(|s| pick(s)[p]).collect())
            .collect()
    };
    let all = chronicle.biggest_battles();
    let shown = &all[..all.len().min(MAX_BATTLES)];
    let battles = shown
        .iter()
        .map(|b| BattleRow {
            start_secs: b.first / TICKS_PER_SECOND,
            killed: b.killed(),
            losses: b
                .sides()
                .map(|p| (party_name(parties, p), b.lost[usize::from(p)]))
                .collect(),
            restage,
        })
        .collect();
    let targets = shown.iter().map(|&b| b.clone()).collect();
    let data = PostGame {
        headline,
        won: None,
        length_secs: length_ticks / TICKS_PER_SECOND,
        players,
        sample_secs: samples.iter().map(|s| s.tick / TICKS_PER_SECOND).collect(),
        graphs: [
            graph(|s| &s.income),
            graph(|s| &s.army),
            graph(|s| &s.supply),
        ],
        battles,
        deadliest: chronicle
            .deadliest()
            .map(|d| deadliest_line(d, parties, units)),
        funny: funny_line(chronicle.most_routed(), &all, parties, units),
        rounds: None,
        tale: None,
        scroll: false,
    };
    (data, targets)
}

impl Running {
    /// A fresh chronicle for a world that has just begun, and the screen
    /// put away.
    pub(crate) fn new_chronicle(&mut self) {
        self.chronicle = Chronicle::new(self.parties.len());
        self.close_war_scroll();
        self.post_game = None;
        self.post_game_targets.clear();
        self.post_game_due = None;
        self.post_game_auto = false;
    }

    /// Whether the match report or the war scroll covers the field.
    pub(crate) fn report_up(&self) -> bool {
        self.post_game.is_some() || self.reading_scroll()
    }

    /// Queue the screen to open by itself, once per match.
    pub(crate) fn post_game_soon(&mut self) {
        if !self.post_game_auto && self.post_game_due.is_none() && !self.report_up() {
            self.post_game_due = Some(Instant::now() + OPEN_AFTER);
        }
    }

    /// Once a frame: open the screen when its time has come and nothing
    /// else is over the battle.
    pub(crate) fn update_post_game(&mut self) {
        let Some(due) = self.post_game_due else {
            return;
        };
        if Instant::now() < due {
            return;
        }
        if self.menu_open || self.guide.is_some() || self.viewer.is_some() || self.chat_is_open() {
            return;
        }
        self.post_game_due = None;
        self.post_game_auto = true;
        // Its tale first, unless there is a second round to go on to.
        let more = (self.rounds_card()).is_some_and(|r| r.next.is_some());
        if self.can_unroll() && !more {
            self.open_war_scroll();
        } else {
            self.open_post_game();
        }
    }

    /// J: open the screen (or put it away, when it is open).
    pub(crate) fn post_game_key(&mut self) {
        if self.post_game.is_some() {
            self.close_post_game();
        } else if !self.menu_open && self.guide.is_none() {
            self.open_post_game();
        }
    }

    /// Open the screen over the battle, from what the chronicle has so far.
    pub(crate) fn open_post_game(&mut self) {
        if self.post_game.is_some() {
            return;
        }
        let Some(battle) = &self.battle else {
            self.refuse("There is no match to report on here.".into());
            return;
        };
        let verdict = self.world.verdict();
        let holder = verdict.map_or_else(String::new, |v| party_name(&self.parties, v.holder));
        let out = self.watching.is_none() && self.world.is_out(self.sandbox.side);
        let headline = if verdict.is_none() && out {
            "You are out".to_string()
        } else {
            headline(verdict, battle.won, &holder)
        };
        let length = verdict.map_or(self.world.tick_count(), |v| v.tick);
        let parties = &self.parties;
        let (data, targets) = build(
            &self.chronicle,
            parties,
            |p| color_of(parties, p),
            &self.units.names,
            (headline, length),
            self.can_restage(),
        );
        let mut data = data;
        data.rounds = self.rounds_card();
        data.tale = self.siege_tale();
        data.scroll = self.can_unroll();
        data.won = (verdict.filter(|v| v.by != Win::Draw)).and(battle.won);
        self.post_game = Some(PostGameScreen::new(data));
        self.post_game_targets = targets;
        self.post_game_due = None;
        // The tuner hides under the report.
        self.sandbox.dirty = true;
        self.take_over_input();
    }

    /// How long this Siege's attackers took to hold the keep, in seconds
    /// (`Some(None)`: they never did). `None` before its verdict.
    fn round_keep_secs(&self) -> Option<Option<u32>> {
        let verdict = self.world.verdict()?;
        let battle_start = self.world.tick_count() - self.world.battle_ticks();
        Some(keep_secs(verdict, battle_start))
    }

    /// A Siege played on both sides: how this round went and, after round
    /// 2, who won. Nothing until the Siege has a verdict.
    fn rounds_card(&self) -> Option<RoundsCard> {
        let start = self.siege_start.as_ref().filter(|s| s.settings.play_both)?;
        let keep = self.round_keep_secs()?;
        let view = self.world.siege_view()?;
        let names = |mask: u8| -> (String, usize) {
            let who: Vec<String> = (0..start.players.len() as PlayerId)
                .filter(|&p| mask & (1 << p) != 0)
                .map(|p| party_name(&self.parties, p))
                .collect();
            (join_names(&who), who.len())
        };
        let (attackers, defenders) = (names(view.attackers), names(view.defenders));
        Some(match start.settings.first_round {
            Some(first) if !first.swapped(view.defenders, start.players.len()) => {
                // Someone joined, left or changed sides after round 1.
                let lines = vec![
                    "The sides changed after round 1, so this round stands alone.".into(),
                    round_line(2, &attackers.0, keep),
                ];
                RoundsCard { lines, next: None }
            }
            Some(first) => {
                // The sides swapped: round 1's attackers defend now.
                let (one, two) = (
                    Side {
                        names: &defenders.0,
                        players: defenders.1,
                    },
                    Side {
                        names: &attackers.0,
                        players: attackers.1,
                    },
                );
                let lines = vec![
                    round_line(1, one.names, first.keep),
                    round_line(2, two.names, keep),
                    both_sides_result(&one, &two, first.keep, keep),
                ];
                RoundsCard { lines, next: None }
            }
            None => {
                let mut lines = vec![
                    round_line(1, &attackers.0, keep),
                    "Round 2: the sides swap, and the faster attack wins.".into(),
                ];
                // Online, the host takes everyone on to it.
                let next = match &self.online {
                    Some(o) if !o.host => {
                        lines.push("The host starts round 2.".into());
                        None
                    }
                    _ => Some("Round 2: swap sides".to_string()),
                };
                RoundsCard { lines, next }
            }
        })
    }

    /// Round 2: back to a lobby with the same settings and players, every
    /// side swapped and round 1's result kept in the settings. Online, the
    /// host takes everyone there ([`gc_net::Lan::next_round`]); on one
    /// machine a lobby is hosted afresh ([`gc_net::Lan::host_next_round`]).
    fn next_siege_round(&mut self) {
        let (Some(start), Some(keep)) = (self.siege_start.clone(), self.round_keep_secs()) else {
            return;
        };
        let Some(view) = self.world.siege_view() else {
            return;
        };
        let mut settings = start.settings;
        settings.begin_round_two(gc_ui::lobby::RoundOne {
            keep,
            attackers: view.attackers,
            players: start.players.len() as u8,
        });
        match self.online.as_ref().map(|o| o.host) {
            Some(true) => {
                if self.menu.net().next_round(settings) {
                    self.back_to_lobby("Round 2: the sides have swapped.");
                }
            }
            Some(false) => {}
            None => {
                let me = self.menu.profile();
                match self
                    .menu
                    .net()
                    .host_next_round(&me, settings, &start.players)
                {
                    Ok(()) => self.back_to_lobby("Round 2: the sides have swapped."),
                    Err(e) => self.refuse(e.to_string()),
                }
            }
        }
    }

    /// The online match is over and its players are back in the lobby for
    /// the next round: the match stops here, and the lobby opens.
    pub(crate) fn back_to_lobby(&mut self, why: &str) {
        if let Some(o) = &mut self.online {
            o.ended = Some(why.to_string());
        }
        self.close_post_game();
        self.open_menu();
        self.menu.show(Screen::Lobby);
    }

    pub(crate) fn close_post_game(&mut self) {
        self.post_game = None;
        self.sandbox.dirty = true;
        self.reset_ui_input();
    }

    /// Draw this frame's screen and carry out what was clicked.
    pub(crate) fn run_post_game(&mut self) {
        let (screen, scale) = self.ui_screen();
        let mut input = std::mem::take(&mut self.ui_input);
        input.mouse = self.ui_cursor();
        self.ui.begin_frame(input, screen);
        let event = match &mut self.post_game {
            Some(p) => p.frame(&mut self.ui),
            None => PostGameEvent::None,
        };
        self.ui.end_frame();
        hud::upload_ui(&mut self.renderer, &mut self.ui_quads, &self.ui.draw, scale);
        match event {
            PostGameEvent::None => {}
            PostGameEvent::Back => self.close_post_game(),
            PostGameEvent::NextRound => self.next_siege_round(),
            PostGameEvent::Scroll => {
                self.close_post_game();
                self.open_war_scroll();
            }
            PostGameEvent::MainMenu => {
                self.close_post_game();
                self.open_menu();
            }
            PostGameEvent::Watch(_) | PostGameEvent::Restage(_) if self.match_still_on() => {
                // Back to the battle, where the line can be read.
                self.close_post_game();
                self.refuse(
                    "The match is still on: Watch and Restage open once it is decided.".into(),
                );
            }
            PostGameEvent::Watch(i) => {
                self.close_post_game();
                self.watch_battle(i);
            }
            PostGameEvent::Restage(i) => {
                self.close_post_game();
                self.restage_battle(i);
            }
        }
    }

    /// Whether a match is being played here and not decided: leaving it
    /// for a replay or a restaged battle would throw it away (and leave a
    /// network match).
    fn match_still_on(&self) -> bool {
        self.watching.is_none() && self.world.verdict().is_none()
    }

    /// Mouse and keys while the screen is open. True when the event is
    /// dealt with: neither the menu nor the battle sees it.
    pub(crate) fn post_game_event(&mut self, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.input.cursor = Some(*position);
                true
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *button == MouseButton::Left {
                    match state {
                        ElementState::Pressed => self.ui_input.pressed = true,
                        ElementState::Released => self.ui_input.released = true,
                    }
                }
                true
            }
            WindowEvent::MouseWheel { .. } => true,
            WindowEvent::KeyboardInput { event: key, .. } => {
                // Key releases carry on to the battle, so a key held while
                // the screen opened is not left stuck down.
                if key.state != ElementState::Pressed {
                    return false;
                }
                match key.physical_key {
                    PhysicalKey::Code(KeyCode::ArrowLeft) => self.ui_input.left = true,
                    PhysicalKey::Code(KeyCode::ArrowRight) => self.ui_input.right = true,
                    PhysicalKey::Code(code)
                        if !key.repeat
                            && (code == KeyCode::Escape
                                || self.bound_code(code) == KeyCode::KeyJ) =>
                    {
                        self.ui_input.escape = true;
                    }
                    _ => {}
                }
                true
            }
            _ => false,
        }
    }

    /// Open a replay of this match at battle `i` of the list shown (ten
    /// seconds before its first death), with the camera on it. Watching a
    /// replay already, jump within it, starting it over first if the
    /// battle is behind us.
    fn watch_battle(&mut self, i: usize) {
        let Some((tick, centre)) =
            (self.post_game_targets.get(i)).map(|b| (b.watch_from(), b.centre))
        else {
            return;
        };
        let replay = match &self.watching {
            Some(w) if tick.min(w.replay.ticks) >= self.world.tick_count() => {
                self.wind_replay(tick);
                self.paused = false;
                self.look_at(centre);
                return;
            }
            Some(w) => Some(w.replay.clone()),
            None => self.saved_recording(),
        };
        if let Some(replay) = replay {
            let from = Some(WatchFrom {
                tick,
                centre: Some(centre),
            });
            self.start_match(MatchKind::Replay { replay, from });
        }
    }

    /// What has been played of this match so far (saved to disk too, as
    /// the menu's Watch would find it); `None` (having said why) if it
    /// can't be watched.
    fn saved_recording(&mut self) -> Option<Arc<gc_replay::Replay>> {
        self.save_recording();
        let Some(replay) = self.recording.as_ref().map(|r| r.recorder.replay().clone()) else {
            self.refuse("This match was not recorded, so it cannot be watched.".into());
            return None;
        };
        if let Some(why) = self.cannot_show(&replay) {
            self.refuse(why);
            return None;
        }
        Some(Arc::new(replay))
    }

    /// Whether this match's battles can be restaged: a Conquest match,
    /// played here or watched.
    fn can_restage(&self) -> bool {
        match &self.watching {
            Some(w) => w.replay.conquest.is_some(),
            None => self.conquest_match() && self.recording.is_some(),
        }
    }

    /// Fight battle `i` of the list shown again on its own: the match is
    /// played back to the second the battle had most soldiers in it, the
    /// players' regiments that fought it or stood by copied as they stood,
    /// and a fresh battle on the same map with only those armies. This
    /// machine takes its own side if it was there (or the first side), and
    /// computer players the rest.
    fn restage_battle(&mut self, i: usize) {
        let Some(battle) = self.post_game_targets.get(i).cloned() else {
            return;
        };
        let replay = match &self.watching {
            Some(w) => w.replay.clone(),
            None => match self.saved_recording() {
                Some(r) => r,
                None => return,
            },
        };
        if replay.conquest.is_none() {
            self.refuse("Only a Conquest match's battles can be restaged.".into());
            return;
        }
        self.start_match(MatchKind::Restage(Box::new(Restaging {
            replay,
            battle,
            side: self.sandbox.side,
        })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_sim::{GRUBFOLK, MAX_PARTIES, RegimentHandle, TITAN_SPAWN};

    #[test]
    fn the_keep_time_runs_from_the_battle_start() {
        let v = |by| Verdict {
            holder: 0,
            tick: 100 * TICKS_PER_SECOND,
            by,
        };
        assert_eq!(keep_secs(v(Win::Keep), 20 * TICKS_PER_SECOND), Some(80));
        assert_eq!(keep_secs(v(Win::Clock), 0), None);
        assert_eq!(keep_secs(v(Win::Keep), 200 * TICKS_PER_SECOND), Some(0));
    }

    #[test]
    fn both_sides_are_named_by_their_players() {
        let names = |n: &[&str]| n.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(join_names(&names(&[])), "nobody");
        assert_eq!(join_names(&names(&["Mario"])), "Mario");
        assert_eq!(join_names(&names(&["Mario", "Luigi"])), "Mario and Luigi");
        assert_eq!(
            join_names(&names(&["Mario", "Luigi", "Wario"])),
            "Mario, Luigi and Wario"
        );
        assert_eq!(
            round_line(1, "Mario", Some(432)),
            "Round 1: the attack by Mario took the keep in 7:12."
        );
        assert_eq!(
            round_line(2, "Brood", None),
            "Round 2: the attack by Brood was held off."
        );
    }

    #[test]
    fn the_result_of_both_sides_names_the_winner() {
        let one = |names| Side { names, players: 1 };
        let r = |a, b| both_sides_result(&one("Mario"), &one("Brood"), a, b);
        assert_eq!(r(Some(300), Some(400)), "Mario wins: the faster attack.");
        assert_eq!(r(Some(500), Some(400)), "Brood wins: the faster attack.");
        assert_eq!(r(Some(500), None), "Mario wins: only they took the keep.");
        assert_eq!(r(None, Some(500)), "Brood wins: only they took the keep.");
        assert_eq!(r(None, None), "A draw: neither side took the keep.");
        assert_eq!(
            both_sides_result(
                &Side {
                    names: "Mario and Luigi",
                    players: 2
                },
                &one("Brood"),
                Some(1),
                None
            ),
            "Mario and Luigi win: only they took the keep."
        );
        assert_eq!(r(Some(5), Some(5)), "A draw: both took the same time.");
    }

    fn parties() -> Vec<Party> {
        ["Red (Mario)", "Blue (Luigi)"]
            .iter()
            .enumerate()
            .map(|(i, n)| Party {
                name: (*n).into(),
                color: [i as u8 * 100, 0, 0],
                faction: None,
            })
            .collect()
    }

    fn units() -> Vec<String> {
        vec!["Ashigaru".into(), "Skitterling".into()]
    }

    fn deeds(unit: u16, owner: PlayerId, kills: u32, routs: u32, alive: bool) -> Deeds {
        Deeds {
            regiment: RegimentHandle {
                index: 0,
                generation: 0,
            },
            owner,
            unit,
            kills,
            routs,
            alive,
        }
    }

    fn battle(first: u32, last: u32, lost: [u32; 3], regiments: usize) -> Battle {
        let mut l = [0; MAX_PARTIES];
        l[..3].copy_from_slice(&lost);
        Battle {
            first,
            last,
            centre: glam::Vec2::new(40.0, 50.0),
            reach: 5.0,
            lost: l,
            regiments: (0..regiments as u32)
                .map(|index| RegimentHandle {
                    index,
                    generation: 0,
                })
                .collect(),
            fury: gc_match::chronicle::Fury::default(),
            spell: gc_match::chronicle::Fury::default(),
        }
    }

    #[test]
    fn world_parties_are_named_and_players_use_their_party() {
        let p = parties();
        assert_eq!(party_name(&p, 0), "Red (Mario)");
        assert_eq!(party_name(&p, TITAN_SPAWN), "Titan-spawn");
        assert_eq!(party_name(&p, GRUBFOLK), "Grubfolk");
        assert_eq!(party_name(&p, 3), "player 4");
    }

    #[test]
    fn the_deadliest_line_names_unit_owner_and_kills() {
        let d = deeds(0, 0, 51, 0, true);
        assert_eq!(
            deadliest_line(&d, &parties(), &units()),
            "Ashigaru of Red (Mario): 51 kills"
        );
        let one = deeds(1, 1, 1, 0, true);
        assert_eq!(
            deadliest_line(&one, &parties(), &units()),
            "Skitterling of Blue (Luigi): 1 kill"
        );
    }

    #[test]
    fn the_funny_line_prefers_the_runaways_then_the_brawl_then_the_quick_fight() {
        let ran = deeds(1, 1, 3, 4, true);
        let fell = deeds(1, 1, 3, 4, false);
        let a = battle(100, 700, [10, 10, 5], 2);
        let b = battle(2000, 2100, [10, 12, 0], 5);
        let list = [&a, &b];
        let p = parties();
        assert_eq!(
            funny_line(Some(&ran), &list, &p, &units()).unwrap(),
            "The Skitterling regiment of Blue (Luigi) broke and ran 4 times and lived."
        );
        assert!(
            funny_line(Some(&fell), &list, &p, &units())
                .unwrap()
                .ends_with("and fell.")
        );
        assert_eq!(
            funny_line(None, &list, &p, &units()).unwrap(),
            "The biggest brawl drew in 5 regiments, at 1:40."
        );
        let small = [&a];
        assert_eq!(
            funny_line(None, &small, &p, &units()).unwrap(),
            "The shortest big battle lasted 30 seconds and cost 25 soldiers."
        );
        assert_eq!(funny_line(None, &[], &p, &units()), None);
    }

    #[test]
    fn the_headline_follows_the_verdict_and_the_local_side() {
        let v = |by| {
            Some(Verdict {
                holder: 1,
                tick: 100,
                by,
            })
        };
        assert_eq!(headline(None, None, ""), "The match so far");
        assert_eq!(headline(v(Win::Field), Some(true), "x"), "Victory");
        assert_eq!(headline(v(Win::Heart), Some(false), "x"), "Defeat");
        assert_eq!(headline(v(Win::Field), None, "Blue"), "Blue wins");
        assert_eq!(headline(v(Win::Draw), Some(false), "x"), "A draw");
    }

    #[test]
    fn a_sieges_headline_says_how_it_was_decided() {
        let v = |by| {
            Some(Verdict {
                holder: 0,
                tick: 100,
                by,
            })
        };
        assert_eq!(reason(Win::Keep), Some("The attackers held the keep"));
        assert_eq!(reason(Win::Clock), Some("The defenders held out"));
        assert_eq!(reason(Win::Heart), None);
        assert_eq!(
            headline(v(Win::Keep), Some(true), "x"),
            "Victory - The attackers held the keep"
        );
        assert_eq!(
            headline(v(Win::Keep), Some(false), "x"),
            "Defeat - The attackers held the keep"
        );
        assert_eq!(
            headline(v(Win::Clock), None, "Blue"),
            "Blue wins - The defenders held out"
        );
    }

    #[test]
    fn an_empty_chronicle_builds_an_empty_screen_of_its_players() {
        let c = Chronicle::new(2);
        let p = parties();
        let (data, targets) = build(
            &c,
            &p,
            |i| [i, 0, 0],
            &units(),
            ("Victory".into(), 1234),
            true,
        );
        assert_eq!(data.players.len(), 2);
        assert_eq!(data.players[1].name, "Blue (Luigi)");
        assert_eq!(data.length_secs, 61);
        assert!(data.battles.is_empty() && targets.is_empty());
        assert!(data.deadliest.is_none() && data.funny.is_none());
        assert!(data.graphs.iter().all(|g| g.len() == 2 && g[0].is_empty()));
    }

    #[test]
    fn samples_become_one_line_per_player_in_seconds() {
        let mut c = Chronicle::new(2);
        for i in 1..=3u32 {
            let mut s = gc_match::chronicle::Sample {
                tick: i * 200,
                ..Default::default()
            };
            s.income[0] = 10 * i;
            s.army[1] = 7 * i;
            s.supply[1] = i;
            c.samples.push(s);
        }
        let (data, _) = build(
            &c,
            &parties(),
            |_| [1, 2, 3],
            &units(),
            (String::new(), 700),
            false,
        );
        assert_eq!(data.sample_secs, vec![10, 20, 30]);
        assert_eq!(data.graphs[0][0], vec![10, 20, 30]);
        assert_eq!(data.graphs[1][1], vec![7, 14, 21]);
        assert_eq!(data.graphs[2][1], vec![1, 2, 3]);
        assert_eq!(data.graphs[0][1], vec![0, 0, 0]);
    }
}
