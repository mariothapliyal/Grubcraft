//! An allied player's pings, as a computer ally takes them (docs/18-ai.md,
//! "AI allies"): "Attack here" brings its army if the odds allow, "Defend
//! here" and "Danger" bring it to stand by a friend, and "Look here" sends
//! its scout. It says yes or no, and why not, in a line of chat and a ping
//! of its own, and it tells its allies where it goes when it sets out on an
//! attack.
//!
//! This is what it is asked and what it says. The Marshal weighs a call
//! and acts on it (see `Marshal::answer`).

use gc_sim::{PlayerId, TICKS_PER_SECOND};
use glam::Vec2;

use crate::personality::Personality;

/// It speaks of its own accord no more than this often.
const WORDS_EVERY: u32 = 20 * TICKS_PER_SECOND;
/// Its answers come no closer than this: a call between two of them is
/// weighed and acted on all the same.
const ANSWERS_EVERY: u32 = 6 * TICKS_PER_SECOND;
/// It stands by a friend at most this long with no enemy near, on the way
/// there too (longer than the furthest it goes takes, for the bends in the
/// road), and at most the other whoever is still there.
const HOLDS: u32 = 150 * TICKS_PER_SECOND;
const HOLDS_MOST: u32 = 4 * 60 * TICKS_PER_SECOND;
/// Its allies' calls send its army somewhere else this many times in this
/// long: pings one after another would march it to and fro for ever.
const TURNS_MOST: usize = 4;
const TURNS_IN: u32 = 5 * 60 * TICKS_PER_SECOND;
/// Beside its friend with no enemy near for this long, it goes home.
const QUIET: u32 = 20 * TICKS_PER_SECOND;

/// What an ally asks for with a ping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Go and see what is there.
    Look,
    /// Attack there.
    Attack,
    /// Come and defend there, or enemies are there.
    Help,
}

/// An ally's ping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call {
    pub from: PlayerId,
    pub ask: Ask,
    pub at: Vec2,
}

/// The mark a computer ally puts on the map with what it says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    OnMyWay,
    Attack,
}

/// What a computer player tells its allies.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub from: PlayerId,
    pub line: String,
    /// The ping that goes with it, if any, and where.
    pub sign: Option<(Sign, Vec2)>,
}

/// What it has to say, before its temper puts it into words. `usize`s are
/// its regiments, but for [`Say::Towers`].
#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    /// Yes: it attacks there, or comes to help, or has a look.
    Attacking(usize),
    Coming(usize),
    Looking,
    /// Not yet, and why.
    TooFew(usize),
    TooStrong(usize),
    Towers(usize),
    TooFar,
    NoWay,
    OwnGates,
    Beaten,
    NobodyToSend,
    /// Its allies' calls have sent it about enough for now.
    Enough,
    /// Another ground comes first.
    First(String),
    Holding(String),
    /// It turns back for its own base.
    TurningBack,
    /// It sets out on an attack of its own.
    SettingOut(usize),
}

/// How a commander talks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Bold,
    Wary,
    Plain,
}

impl Tone {
    fn of(p: &Personality) -> Tone {
        if p.aggression >= 60 && p.aggression >= p.caution {
            Tone::Bold
        } else if p.caution >= 60 {
            Tone::Wary
        } else {
            Tone::Plain
        }
    }
}

fn regiments(n: usize) -> String {
    match n {
        1 => "1 regiment".into(),
        n => format!("{n} regiments"),
    }
}

impl Say {
    /// The line, as `p` says it.
    fn words(&self, p: &Personality) -> String {
        use Tone::{Bold, Plain, Wary};
        let tone = Tone::of(p);
        match (self, tone) {
            (Say::Attacking(n), Bold) => format!("At last! I go in there with {}.", regiments(*n)),
            (Say::Attacking(n), Wary) => {
                format!("Very well, together then: I bring {}.", regiments(*n))
            }
            (Say::Attacking(n), Plain) => format!("Attacking there with {}.", regiments(*n)),
            (Say::Coming(n), Bold) => format!("Leave some for me: {} coming!", regiments(*n)),
            (Say::Coming(n), Wary) => {
                format!("Hold your line. I am coming with {}.", regiments(*n))
            }
            (Say::Coming(n), Plain) => format!("On my way with {}.", regiments(*n)),
            (Say::Looking, _) => "I'll have a look.".into(),
            (Say::TooFew(0), _) => "Not yet: I have no army.".into(),
            (Say::TooFew(n), _) => format!("Not yet: I have only {}.", regiments(*n)),
            (Say::TooStrong(n), Bold) => {
                format!("Not yet, not even I: {} won't do.", regiments(*n))
            }
            (Say::TooStrong(n), _) => {
                format!(
                    "Not yet: they are too strong there for my {}.",
                    regiments(*n)
                )
            }
            (Say::Towers(1), _) => "Not yet: they have a tower there.".into(),
            (Say::Towers(n), _) => format!("Not yet: they have {n} towers there."),
            (Say::TooFar, _) => "Too far: I would come too late.".into(),
            (Say::NoWay, _) => "I can't: I find no way to get at them there.".into(),
            (Say::OwnGates, _) => "I can't: there are enemies at my own buildings.".into(),
            (Say::Beaten, Bold) => "Give me a moment. They will pay for that.".into(),
            (Say::Beaten, _) => "Not now: my army has to gather again.".into(),
            (Say::NobodyToSend, _) => "I have nobody to send for a look.".into(),
            (Say::Enough, _) => "Not now: you have sent me about enough for the moment.".into(),
            (Say::First(what), _) => format!("Not yet: first we take {what}."),
            (Say::Holding(what), _) => format!("I can't: I am holding {what}."),
            (Say::TurningBack, _) => "Enemies at my own buildings: I have to turn back.".into(),
            (Say::SettingOut(n), Bold) => {
                format!("I march here with {}. Come if you dare!", regiments(*n))
            }
            (Say::SettingOut(n), _) => {
                format!("I march here with {}. Come with me.", regiments(*n))
            }
        }
    }
}

/// A call it has taken up.
#[derive(Clone, Copy, Debug)]
struct Held {
    since: u32,
    /// With its friend and no enemy near, since when.
    quiet_since: Option<u32>,
}

/// The calls of one computer player's allies, and what it has to say.
#[derive(Default)]
pub struct Calls {
    /// The latest it hasn't weighed yet.
    asked: Option<Call>,
    held: Option<Held>,
    /// When its allies' calls last sent its army somewhere else, as far
    /// back as [`TURNS_IN`].
    turned: Vec<u32>,
    words: Vec<Word>,
    /// When it last said anything, and last answered.
    spoke: Option<u32>,
    answered: Option<u32>,
}

impl Calls {
    /// An ally calls: it is weighed at the Marshal's next think. A later
    /// call takes the place of one still waiting.
    pub fn hear(&mut self, call: Call) {
        self.asked = Some(call);
    }

    /// The call to weigh now, if any.
    pub(super) fn take(&mut self) -> Option<Call> {
        self.asked.take()
    }

    /// Whether a call may send its army somewhere else now (see
    /// [`TURNS_MOST`]).
    pub(super) fn may_turn(&mut self, now: u32) -> bool {
        self.turned.retain(|&t| now < t + TURNS_IN);
        self.turned.len() < TURNS_MOST
    }

    /// It has said yes to a call that sends its army somewhere else.
    pub(super) fn turn(&mut self, now: u32) {
        self.turned.push(now);
        self.held = None;
        self.hold(now);
    }

    /// It has said yes to a call. One already in hand goes on from when it
    /// was taken up.
    pub(super) fn hold(&mut self, now: u32) {
        self.held.get_or_insert(Held {
            since: now,
            quiet_since: None,
        });
    }

    /// Whether it is about something an ally asked for, and has not been for
    /// longer than [`HOLDS_MOST`].
    pub(super) fn in_hand(&self, now: u32) -> bool {
        self.held.is_some_and(|h| now < h.since + HOLDS_MOST)
    }

    /// It goes about something else. Whether a call was still in hand.
    pub(super) fn drop_it(&mut self) -> bool {
        self.held.take().is_some()
    }

    /// Whether it has done what it was asked, standing by its friend: no
    /// enemy near for a while (`there`: it has come; `enemies`: some are
    /// about), or it has been at it for long enough.
    pub(super) fn done(&mut self, now: u32, there: bool, enemies: bool) -> bool {
        let Some(held) = &mut self.held else {
            return true;
        };
        if there && !enemies {
            held.quiet_since.get_or_insert(now);
        } else {
            held.quiet_since = None;
        }
        let quiet = held.quiet_since.is_some_and(|t| now >= t + QUIET);
        quiet || !enemies && now >= held.since + HOLDS || now >= held.since + HOLDS_MOST
    }

    /// Answer a call, as `p` would.
    pub(super) fn answer(
        &mut self,
        (from, now): (PlayerId, u32),
        p: &Personality,
        say: &Say,
        sign: Option<(Sign, Vec2)>,
    ) {
        if self.answered.is_some_and(|t| now < t + ANSWERS_EVERY) {
            return;
        }
        self.answered = Some(now);
        self.speak((from, now), p, say, sign);
    }

    /// Tell its allies something of its own accord, unless it spoke
    /// lately.
    pub(super) fn tell(
        &mut self,
        (from, now): (PlayerId, u32),
        p: &Personality,
        say: &Say,
        sign: Option<(Sign, Vec2)>,
    ) {
        if self.spoke.is_none_or(|t| now >= t + WORDS_EVERY) {
            self.speak((from, now), p, say, sign);
        }
    }

    fn speak(
        &mut self,
        (from, now): (PlayerId, u32),
        p: &Personality,
        say: &Say,
        sign: Option<(Sign, Vec2)>,
    ) {
        self.spoke = Some(now);
        self.words.push(Word {
            from,
            line: say.words(p),
            sign,
        });
    }

    /// What it has said since this was last asked.
    pub fn words(&mut self) -> Vec<Word> {
        std::mem::take(&mut self.words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u32 = TICKS_PER_SECOND;

    #[test]
    fn it_stays_by_a_friend_till_the_enemy_is_gone_a_while() {
        let mut c = Calls::default();
        assert!(c.done(0, false, true), "nothing in hand");
        c.hold(0);
        assert!(!c.done(10 * S, false, true));
        // There, and the enemy gone, back, and gone for good.
        assert!(!c.done(30 * S, true, false));
        assert!(!c.done(40 * S, true, true));
        assert!(!c.done(50 * S, true, false));
        assert!(!c.done(69 * S, true, false));
        assert!(c.done(70 * S, true, false));
        // Two minutes on the way, held up there with nothing about, or fighting on for ever.
        assert!(!c.done(120 * S, false, false));
        assert!(c.done(151 * S, false, false));
        assert!(!c.done(200 * S, true, true));
        assert!(c.done(241 * S, true, true));
    }

    #[test]
    fn it_answers_every_call_but_does_not_chatter() {
        let p = &crate::personality::all()[0];
        let mut c = Calls::default();
        let at = Some((Sign::Attack, Vec2::ONE));
        c.answer((1, 0), p, &Say::TooFar, None);
        c.answer((1, S), p, &Say::TooFar, None);
        c.answer((1, 7 * S), p, &Say::Attacking(1), at);
        c.tell((1, 20 * S), p, &Say::SettingOut(3), at);
        c.tell((1, 28 * S), p, &Say::SettingOut(3), at);
        let words = c.words();
        assert_eq!(words.len(), 3, "{words:?}");
        assert!(words[1].line.contains("1 regiment") && !words[1].line.contains("regiments"));
        assert_eq!(words[2].sign, at);
        assert!(c.words().is_empty());
    }

    #[test]
    fn a_string_of_calls_does_not_march_it_about_for_ever() {
        let mut c = Calls::default();
        for i in 0..TURNS_MOST as u32 {
            assert!(c.may_turn(i * S));
            c.turn(i * S);
        }
        assert!(!c.may_turn(10 * S));
        assert!(c.may_turn(TURNS_IN), "the first is long enough ago");
        // Asked again for what it is about, it doesn't start afresh.
        c.turn(0);
        c.hold(200 * S);
        assert!(c.in_hand(HOLDS_MOST - 1) && !c.in_hand(HOLDS_MOST));
        assert!(c.done(HOLDS_MOST, true, true));
    }

    #[test]
    fn every_line_is_short_and_plain() {
        for p in crate::personality::all() {
            for n in [1, 40] {
                let ground = || "the ground of act 3".to_string();
                for say in [
                    Say::Attacking(n),
                    Say::Coming(n),
                    Say::Looking,
                    Say::TooFew(0),
                    Say::TooFew(n),
                    Say::TooStrong(n),
                    Say::Towers(n),
                    Say::TooFar,
                    Say::NoWay,
                    Say::OwnGates,
                    Say::Beaten,
                    Say::NobodyToSend,
                    Say::Enough,
                    Say::First(ground()),
                    Say::Holding(ground()),
                    Say::TurningBack,
                    Say::SettingOut(n),
                ] {
                    let line = say.words(p);
                    // (A chat line over the network is cut at 120.)
                    assert!(line.len() <= 120 && line.is_ascii(), "{line}");
                    let many = line.contains("regiments") || line.contains("towers");
                    assert!(n > 1 || !many, "{line}");
                }
            }
        }
    }
}
