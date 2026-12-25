//! What the news panels are told from the world: what decides the match
//! (the banners), what this side has finished (`ledger.rs`) and the turns
//! of the other players' fortunes.

use gc_match::battle::party_name;
use gc_sim::events::Event;
use gc_sim::siege::{EXTRA_SECS, KEEP_HOLD_SECS};
use gc_sim::structures::Role;
use gc_sim::{EXILE_TICKS, HEART_HOLD_TICKS, HeartPace, PlayerId, TICKS_PER_SECOND};
use gc_ui::alerts::AlertKind;
use gc_ui::news::{News, Objective};

use crate::convert::from_fx_vec;
use crate::{Running, buildings, ledger, sounds};

/// Keys of the banners, the same from frame to frame.
const RESULT: u32 = 0;
const ENDED: u32 = 1;
const WAITING: u32 = 2;
const OUT: u32 = 3;
const EXILE: u32 = 4;
const HEART: u32 = 5;
const KEEP: u32 = 6;
const CLOCK: u32 = 7;

/// What has already been said of the match's rulings.
#[derive(Default)]
pub(crate) struct ThroneSeen {
    /// The tick last looked at.
    tick: Option<u32>,
    exiled: u8,
    out: u8,
    heart_open: bool,
    /// How long the Heart had to be held (see [`gc_sim::HEART_WAKES`]).
    heart_hold: u32,
    /// When a main building of the viewer's side last took a blow.
    struck: Option<u32>,
}

/// Blows on a main building after a quiet of this long are news again.
const STRUCK_QUIET: u32 = 30 * TICKS_PER_SECOND;

/// Whether a blow at `now` is news, after the `last` one.
fn struck_anew(last: Option<u32>, now: u32) -> bool {
    last.is_none_or(|t| now < t || now - t > STRUCK_QUIET)
}

fn secs(ticks: u32) -> u32 {
    ticks.div_ceil(TICKS_PER_SECOND)
}

/// How full a bar is, in thousandths.
fn thousandths(part: u32, of: u32) -> u16 {
    (u64::from(part.min(of)) * 1000 / u64::from(of.max(1))) as u16
}

fn banner(key: u32, urgency: u8, kind: AlertKind, text: impl Into<String>) -> Objective {
    Objective {
        key,
        urgency,
        kind: Some(kind),
        text: text.into(),
        ..Objective::default()
    }
}

/// The banner's words for an online match that has stopped here for `why`,
/// which may be a whole sentence.
fn ended_words(why: &str) -> String {
    let why = why.trim_end_matches('.');
    format!("The match is over here: {why}. Esc: menu")
}

/// A battle's outcome as one sentence: it sets its first word apart with
/// two spaces, which wrapped text loses.
pub(crate) fn result_words(outcome: &str) -> String {
    outcome.replacen("  ", ": ", 1)
}

/// The news as the Titan wakes, for the `first` time or once more, and
/// holding its Heart for `hold` ticks wins.
fn waking_words(first: bool, hold: u32) -> String {
    let hold = gc_ai::lens::clock(hold);
    if first {
        format!("The ground groans: the Titan is waking. Holding its Heart for {hold} now wins")
    } else {
        format!("The Titan is nearly awake: holding its Heart for {hold} now wins")
    }
}

/// The banner's words for who holds the Titan's Heart, and how the hold is
/// going.
fn heart_words(mine: bool, ally: bool, holder: &str, pace: HeartPace) -> String {
    let who = match (mine, ally) {
        (true, _) => "You hold".to_string(),
        (_, true) => "Your side holds".to_string(),
        _ => format!("{holder} holds"),
    };
    let going = match pace {
        HeartPace::Counting => "",
        HeartPace::Contested => ": contested, the count waits",
        HeartPace::Slipping => ": the holder has left, the count runs back",
    };
    format!("{who} the Titan's Heart{going}")
}

/// What the news says when your side's study `title` is done.
fn studied_words(title: &str) -> String {
    format!("{title} is studied")
}

/// The news line for regiments out of training.
fn trained_words(name: &str, count: u32, single: bool) -> String {
    match (count, single) {
        (1, true) => format!("{name} ready"),
        (1, false) => format!("{name} regiment ready"),
        (n, true) => format!("{n} {name} ready"),
        (n, false) => format!("{n} {name} regiments ready"),
    }
}

impl Running {
    /// The banners for what decides the match, as the viewer's side hears
    /// it, and for a network match that stands still.
    pub(crate) fn objectives(&self) -> Vec<Objective> {
        let mut out = Vec::new();
        if let Some(o) = &self.online {
            if let Some(why) = &o.ended {
                out.push(banner(ENDED, 0, AlertKind::Player, ended_words(why)));
            } else if let Some(mut w) = self.menu.network().waiting() {
                if o.host && self.menu.network().paused_for_player() {
                    w.push_str(". {Pause}: carry on without them");
                }
                out.push(banner(WAITING, 1, AlertKind::Player, w));
            }
        }
        // A replay's own line says that it is over.
        if self.watching.is_none()
            && let Some(outcome) = self.battle.as_ref().and_then(|b| b.outcome.as_deref())
        {
            out.push(banner(RESULT, 2, AlertKind::Player, result_words(outcome)));
        }
        let world = &self.world;
        if world.verdict().is_some() {
            return out;
        }
        let now = world.tick_count();
        let side = self.sandbox.side;
        let me = self.watching.is_none().then_some(side);
        if me.is_some_and(|me| world.is_out(me)) {
            out.push(Objective {
                out: true,
                ..banner(
                    OUT,
                    2,
                    AlertKind::Player,
                    "You are out: your regiments and buildings have left the field",
                )
            });
        }
        if let Some(until) = me.and_then(|me| world.exiled(me)) {
            let left = until.saturating_sub(now);
            out.push(Objective {
                left_secs: Some(secs(left)),
                bar: Some(thousandths(left, EXILE_TICKS)),
                ..banner(
                    EXILE,
                    3,
                    AlertKind::Built,
                    "Your last main building is down: lay one or you are out",
                )
            });
        }
        if let Some(heart) = world.heart()
            && let Some((holder, since)) = heart.held
        {
            let held = now.saturating_sub(since);
            let ally = me.is_some_and(|me| !world.hostile(me, holder));
            let name = party_name(&self.parties, holder);
            let text = heart_words(me == Some(holder), ally, &name, heart.pace);
            out.push(Objective {
                waits: heart.pace != HeartPace::Counting,
                left_secs: Some(secs(heart.hold.saturating_sub(held))),
                bar: Some(thousandths(held, heart.hold)),
                ..banner(HEART, 4, AlertKind::Titan, text)
            });
        }
        if let Some(view) = world.siege_view() {
            let attacks = me.is_some_and(|me| view.attacks(me));
            let holds = (world.holdings().iter())
                .any(|h| h.last && h.holder.is_some_and(|p| view.attacks(p)));
            let keep_of = KEEP_HOLD_SECS * TICKS_PER_SECOND;
            if holds && view.keep_held > 0 {
                let keep = self.last_objective_name();
                let text = if attacks {
                    format!("Your side holds {keep}")
                } else {
                    format!("The attackers hold {keep}")
                };
                out.push(Objective {
                    left_secs: Some(secs(keep_of.saturating_sub(view.keep_held))),
                    bar: Some(thousandths(view.keep_held, keep_of)),
                    ..banner(KEEP, 5, AlertKind::Siege, text)
                });
            }
            if let Some(end) = view.clock_end {
                // Past the clock's end the attackers in the keep fight on.
                let (end, extra) = if view.extra_time {
                    (end + EXTRA_SECS * TICKS_PER_SECOND, true)
                } else {
                    (end, false)
                };
                let text = if extra && attacks {
                    format!("Extra time: stay in {}", self.last_objective_name())
                } else if extra {
                    format!("Extra time: clear {}", self.last_objective_name())
                } else if attacks {
                    format!(
                        "Take {} before the clock runs out",
                        self.last_objective_name()
                    )
                } else if me.is_some_and(|me| view.defends(me)) {
                    "Hold out until the clock runs out".to_string()
                } else {
                    "The Siege clock".to_string()
                };
                out.push(Objective {
                    left_secs: Some(secs(end.saturating_sub(world.battle_ticks()))),
                    ..banner(CLOCK, 6, AlertKind::Siege, text)
                });
            }
        }
        out
    }

    /// Once a tick: what this side finished and lost, and what became of the
    /// others. Says nothing while catching up.
    pub(crate) fn tell_progress(&mut self, catching_up: bool) {
        self.tell_throne(catching_up);
        self.tell_struck(catching_up);
        self.tell_studied(catching_up);
        let Some(now) = self.holdings_snapshot() else {
            return;
        };
        let tick = now.tick;
        for entry in self.hud.ledger.take(now, catching_up) {
            let name = |u: u16| self.units.names.get(usize::from(u)).map_or("", |n| n);
            let single =
                |u: u16| (self.units.stats.get(usize::from(u))).is_some_and(|s| s.models == 1);
            let (kind, text, at) = match entry {
                ledger::Entry::Built { kind, at } => (
                    AlertKind::Built,
                    format!("{} built", self.buildings.name(kind)),
                    at,
                ),
                ledger::Entry::Trained { unit, count, at } => (
                    AlertKind::Trained,
                    trained_words(name(unit), count, single(unit)),
                    at,
                ),
                ledger::Entry::TierUp { tier, at } => (
                    AlertKind::Built,
                    format!("Your hall has reached tier {tier}"),
                    at,
                ),
                ledger::Entry::HeroFell { unit, at } => {
                    (AlertKind::Hero, format!("{} has fallen", name(unit)), at)
                }
                ledger::Entry::HeroBack { unit, at } => {
                    (AlertKind::Hero, format!("{} is back", name(unit)), at)
                }
            };
            self.hud.note(kind, at.into(), tick);
            self.post(News::new(kind, text).at(at));
        }
    }

    /// News of each study of yours that landed in the last tick; it jumps
    /// to a building of yours that studies it. Others' studies are not told.
    fn tell_studied(&mut self, catching_up: bool) {
        if catching_up {
            return;
        }
        let side = self.sandbox.side;
        let landed: Vec<u8> = (self.world.events().iter())
            .filter_map(|e| match *e {
                Event::Researched { owner, item } if owner == side => Some(item),
                _ => None,
            })
            .collect();
        for item in landed {
            let text = studied_words(&self.study_title(item));
            let at = (self.data.research.get(usize::from(item))).and_then(|r| {
                let structures = self.world.structures()?;
                let b = (structures.iter())
                    .find(|b| b.owner == side && structures.grew_from(b.building, r.building))?;
                Some(buildings::centre_of(b.tile, b.width, b.depth))
            });
            let news = News::new(AlertKind::Built, text);
            let news = match at {
                Some(at) => {
                    self.hud.note(AlertKind::Built, at, self.world.tick_count());
                    news.at(at.to_array())
                }
                None => news,
            };
            self.ui_sound(sounds::UiSound::Studied);
            self.post(news);
        }
    }

    /// News of one of the side's main buildings coming under attack. (Any
    /// building's is an alert too, see [`crate::hud::HudState::watch`].)
    fn tell_struck(&mut self, catching_up: bool) {
        let world = &self.world;
        let struck = world.events().iter().find_map(|e| {
            let Event::Struck { structure, .. } = *e else {
                return None;
            };
            let b = world.structures()?.get(structure)?;
            let stats = self.buildings.stats.get(usize::from(b.building))?;
            (b.owner == self.sandbox.side && stats.role == Role::Main).then_some(b)
        });
        let Some(b) = struck else { return };
        let now = world.tick_count();
        let at = buildings::centre_of(b.tile, b.width, b.depth);
        let name = self.buildings.name(b.building);
        let anew = struck_anew(self.hud.throne.struck, now);
        self.hud.throne.struck = Some(now);
        if anew && !catching_up {
            let text = format!("Your {name} is under attack");
            self.post(News::new(AlertKind::Attack, text).at(at.to_array()));
        }
    }

    /// The side's buildings (but walls, bridges and the like, which go up a
    /// tile at a time), queues, heroes and regiments, in a match with an
    /// economy that is being played.
    fn holdings_snapshot(&self) -> Option<ledger::Snapshot> {
        let world = &self.world;
        let side = self.sandbox.side;
        let structures = world.structures()?;
        let production = world.production()?;
        let main = |kind: u16| {
            (self.buildings.stats.get(usize::from(kind))).is_some_and(|b| b.role == Role::Main)
        };
        let buildings = (structures.iter())
            .filter(|s| s.owner == side && !self.buildings.is_wall(s.building))
            .map(|s| {
                let at = buildings::centre_of(s.tile, s.width, s.depth);
                ledger::Building {
                    key: u64::from(s.handle.index) << 32 | u64::from(s.handle.generation),
                    kind: s.building,
                    finished: s.finished(),
                    upgrading: s.upgrading.is_some(),
                    main: main(s.building),
                    queue: production.queue_of(s.handle).to_vec(),
                    at: at.to_array(),
                }
            })
            .collect();
        let heroes = (world.heroes())
            .filter(|h| h.owner == side)
            .map(|h| ledger::Hero {
                unit: h.unit,
                dead: h.dead(),
                at: from_fx_vec(h.at).to_array(),
            })
            .collect();
        let regiments = (world.regiments.iter())
            .filter(|r| r.owner == side)
            .map(|r| ledger::Regiment {
                key: u64::from(r.handle.index) << 32 | u64::from(r.handle.generation),
                unit: r.unit,
                worker: world.is_worker(r.handle),
                at: from_fx_vec(r.position).to_array(),
            })
            .collect();
        Some(ledger::Snapshot {
            tick: world.tick_count(),
            side,
            tier: structures.tier_of(side),
            buildings,
            heroes,
            regiments,
        })
    }

    /// News of the Heart opening and of other players losing their halls or
    /// going out.
    fn tell_throne(&mut self, catching_up: bool) {
        let world = &self.world;
        let now = world.tick_count();
        let me = self.watching.is_none().then_some(self.sandbox.side);
        let players = 0..self.parties.len().min(8) as PlayerId;
        let exiled = (players.clone())
            .filter(|&p| world.exiled(p).is_some())
            .fold(0u8, |m, p| m | 1 << p);
        let out = (players.clone())
            .filter(|&p| world.is_out(p))
            .fold(0u8, |m, p| m | 1 << p);
        let heart = world.heart();
        let heart_open = heart.is_some_and(|h| h.open);
        let heart_hold = heart.map_or(0, |h| h.hold);
        let seen = &self.hud.throne;
        let follows = seen.tick.is_some_and(|t| t + 1 == now);
        let mut news = Vec::new();
        if follows && !catching_up && world.verdict().is_none() {
            if heart_open && !seen.heart_open {
                let hold = gc_ai::lens::clock(heart_hold);
                let text = format!("The Titan's Heart can be held: hold it for {hold} to win");
                let mut opened = News::new(AlertKind::Titan, text);
                opened.at = world.heart().map(|h| from_fx_vec(h.at).to_array());
                news.push(opened);
            }
            if heart_hold < seen.heart_hold {
                let first = seen.heart_hold == HEART_HOLD_TICKS;
                let mut woke = News::new(AlertKind::Titan, waking_words(first, heart_hold));
                woke.at = heart.map(|h| from_fx_vec(h.at).to_array());
                news.push(woke);
            }
            for p in players.filter(|&p| Some(p) != me) {
                let bit = 1u8 << p;
                let name = party_name(&self.parties, p);
                if out & bit != 0 && seen.out & bit == 0 {
                    news.push(News::new(AlertKind::Player, format!("{name} is out")));
                } else if exiled & bit != 0
                    && seen.exiled & bit == 0
                    && let Some(until) = world.exiled(p)
                {
                    let left = gc_ai::lens::clock(until.saturating_sub(now));
                    news.push(News::new(
                        AlertKind::Player,
                        format!("{name} has {left} to lay a main building or is out"),
                    ));
                }
            }
        }
        self.hud.throne = ThroneSeen {
            tick: Some(now),
            exiled,
            out,
            heart_open,
            heart_hold,
            struck: seen.struck,
        };
        for n in news {
            self.post(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finished_study_is_named_in_the_news() {
        assert_eq!(studied_words("Folded Steel 1"), "Folded Steel 1 is studied");
    }

    #[test]
    fn the_words_read_plainly() {
        assert_eq!(
            heart_words(false, false, "Red", HeartPace::Counting),
            "Red holds the Titan's Heart"
        );
        assert_eq!(
            heart_words(true, true, "Red", HeartPace::Contested),
            "You hold the Titan's Heart: contested, the count waits"
        );
        let [(_, two), (_, one)] = gc_sim::HEART_WAKES;
        assert!(waking_words(true, two).ends_with("Holding its Heart for 2:00 now wins"));
        assert!(waking_words(false, one).ends_with("holding its Heart for 1:00 now wins"));
        assert_eq!(
            result_words("DEFEAT  Red holds the field after 7:06"),
            "DEFEAT: Red holds the field after 7:06"
        );
        assert_eq!(
            ended_words("Lost connection to the host."),
            "The match is over here: Lost connection to the host. Esc: menu"
        );
        assert_eq!(
            ended_words("the host left"),
            "The match is over here: the host left. Esc: menu"
        );
        assert_eq!(
            trained_words("Yari Ashigaru", 3, false),
            "3 Yari Ashigaru regiments ready"
        );
        assert_eq!(trained_words("Mokuro", 1, true), "Mokuro ready");
        assert_eq!(secs(1), 1);
        assert!(struck_anew(None, 50));
        assert!(!struck_anew(Some(50), 50 + STRUCK_QUIET));
        assert!(struck_anew(Some(50), 51 + STRUCK_QUIET));
        assert!(struck_anew(Some(500), 20), "another match");
        assert_eq!(thousandths(30, 60), 500);
        assert_eq!(thousandths(90, 60), 1000);
    }
}
