//! The Siege's titles (docs/48-siege.md, "Presentation"): a large line in
//! gold, a thin bronze rule and a line under it, lower left, with only a
//! soft dark behind them. The opening flight's captions are set the same way. A Siege's big
//! moments are told by one. A title slides
//! in, holds and fades; it never takes a click or a key, and two that come
//! together are shown one after the other.

use std::collections::VecDeque;

use gc_match::chronicle::SiegeFact;
use gc_sim::events::Event;
use gc_ui::draw::{Color, DrawList, Rect, text_height, text_width, wrap};
use gc_ui::lobby::TimeOfDay;
use gc_ui::skin::Fade;
use gc_ui::ui::theme;

use crate::Running;
use crate::siege_names::capital;

/// Seconds a title takes to come in, stays, and takes to go.
pub const TITLE_IN: f32 = 0.5;
pub const TITLE_HOLD: f32 = 3.0;
pub const TITLE_OUT: f32 = 0.6;
/// How far a title slides as it comes in, in UI pixels.
const SLIDE: f32 = 28.0;
/// Most titles waiting their turn; the oldest waiting is dropped past it.
const WAITING: usize = 4;

/// How solid a title is `age` seconds in, and how far it still has to
/// slide; `None` once it is over.
pub fn title_at(age: f32) -> Option<(f32, f32)> {
    if age >= TITLE_IN + TITLE_HOLD + TITLE_OUT {
        return None;
    }
    let come = (age / TITLE_IN).clamp(0.0, 1.0);
    let go = ((age - TITLE_IN - TITLE_HOLD) / TITLE_OUT).clamp(0.0, 1.0);
    let short = (1.0 - come) * (1.0 - come);
    Some((come.min(1.0 - go), -SLIDE * short))
}

/// The titles showing and waiting.
#[derive(Default)]
pub struct Titles {
    /// The first is showing; its age in seconds is `age`.
    queue: VecDeque<(String, String)>,
    age: f32,
    /// Whether the last frame drew it: it ages only while it is seen.
    seen: bool,
}

impl Titles {
    /// Show `big` with `small` under it, after any already waiting.
    pub fn push(&mut self, big: String, small: String) {
        if self.queue.len() > WAITING {
            self.queue.remove(1);
        }
        self.queue.push_back((big, small));
    }

    /// `dt` seconds go by.
    pub fn advance(&mut self, dt: f32) {
        if !std::mem::take(&mut self.seen) || self.queue.is_empty() {
            return;
        }
        self.age += dt;
        if title_at(self.age).is_none() {
            self.queue.pop_front();
            self.age = 0.0;
        }
    }

    /// Draw the title showing, if one is, its foot `foot` UI pixels down a
    /// screen `screen` wide and tall.
    pub fn draw(&mut self, draw: &mut DrawList, screen: (i32, i32), foot: i32) {
        let Some((big, small)) = self.queue.front() else {
            return;
        };
        self.seen = true;
        if let Some((alpha, slide)) = title_at(self.age) {
            caption(draw, screen, foot, big, small, (alpha, alpha), slide as i32);
        }
    }

    /// Whether the title showing has come in.
    pub fn settled(&self) -> bool {
        self.age >= TITLE_IN
    }

    pub fn clear(&mut self) {
        *self = Titles::default();
    }
}

/// The title a Siege starts on, under its land's name: what the viewer is
/// to do. `dawn` for a siege begun as the light goes, `timed` for one with a
/// clock; `keep` is the last objective's name as it reads inside a sentence.
pub fn start_line(attacker: bool, dawn: bool, timed: bool, keep: &str) -> String {
    match (attacker, dawn, timed) {
        (true, true, true) => "Break the wall before dawn".to_string(),
        (true, false, true) => format!("Take {keep} before the clock runs out"),
        (true, _, false) => format!("Take {keep}"),
        (false, true, true) => "Hold until dawn".to_string(),
        (false, false, true) => "Hold until the clock runs out".to_string(),
        (false, _, false) => format!("Hold {keep}"),
    }
}

/// The title for a beacon lit; `dawn` when its relief waits for the dawn.
pub fn beacon_title(attacker: bool, dawn: bool) -> (String, String) {
    let line = match (attacker, dawn) {
        (true, false) => "The defenders have called for help",
        (true, true) => "Their relief comes with the dawn",
        (false, false) => "Hold on. Relief is coming",
        (false, true) => "Hold until dawn. Relief is coming",
    };
    ("The beacon is lit".to_string(), line.to_string())
}

/// The title for a relief army come.
pub fn relief_title(attacker: bool) -> (String, String) {
    let line = if attacker {
        "Fresh spears are on the field against you"
    } else {
        "Fresh spears are on the field"
    };
    ("Relief has come".to_string(), line.to_string())
}

/// The title for the hidden way found.
pub fn way_title(attacker: bool) -> (String, String) {
    let line = if attacker {
        "Your scouts have found a way through"
    } else {
        "The attackers have found a way through"
    };
    ("A hidden way".to_string(), line.to_string())
}

/// The title for the attackers first reaching the last objective.
pub fn keep_title(attacker: bool, keep: &str) -> (String, String) {
    if attacker {
        let line = format!("Clear {keep} and hold it");
        ("You are in the keep".to_string(), line)
    } else {
        let line = format!("Drive them out of {keep}");
        ("They are in the keep".to_string(), line)
    }
}

/// The title for the clock run out with the attackers in the keep.
pub fn last_minute_title(keep: &str) -> (String, String) {
    let line = capital(&format!("{keep} is still fought for"));
    ("Time is up".to_string(), line)
}

/// An act's fall as a title: what fell, and under it the rest of the
/// news `line`, which begins by saying what fell.
pub fn act_title(title: String, line: &str) -> (String, String) {
    let rest = (line.strip_prefix(&title))
        .and_then(|l| l.strip_prefix(". "))
        .unwrap_or(line)
        .to_string();
    (title, rest)
}

impl Running {
    /// Show a title over the field, after any already waiting.
    pub fn title(&mut self, big: String, small: String) {
        self.titles.push(big, small);
    }

    /// The title a Siege starts on; it waits for the opening flight to end.
    pub(crate) fn siege_start_title(&mut self, hour: TimeOfDay) {
        let Some(view) = self.world.siege_view() else {
            return;
        };
        let written = self.heightmap.siege.as_ref().and_then(|d| d.start_hour);
        let dawn = match written {
            Some(hour) => !(5..17).contains(&hour),
            None => matches!(hour, TimeOfDay::Dusk | TimeOfDay::Night),
        };
        let line = start_line(
            view.attacks(self.sandbox.side),
            dawn,
            view.clock_end.is_some(),
            &self.last_objective_name(),
        );
        self.title(self.siege_place(), line);
    }

    /// The titles this tick's events call for. `old_news` (a rejoin
    /// catching up) is noted and not shown.
    pub(crate) fn siege_title_events(&mut self, old_news: bool) {
        let Some(view) = self.world.siege_view() else {
            return;
        };
        if self.world.verdict().is_some() {
            return;
        }
        let attacker = view.attacks(self.sandbox.side);
        let now = self.world.tick_count();
        let mut titles = Vec::new();
        for e in self.world.events() {
            match *e {
                Event::BeaconLit { beacon, comes, .. } => {
                    let dawn = self.waits_for_dawn(beacon, comes);
                    titles.push(beacon_title(attacker, dawn));
                }
                Event::ReliefCame { regiments, .. } if regiments > 0 => {
                    titles.push(relief_title(attacker));
                }
                Event::WayFound { .. } => titles.push(way_title(attacker)),
                Event::ActFallen { act } => {
                    let (title, line) = self.act_fallen(act);
                    titles.push(act_title(title, &line));
                }
                Event::LastMinute => titles.push(last_minute_title(&self.last_objective_name())),
                _ => {}
            }
        }
        // The chronicle, which has taken this tick in, says when the
        // attackers first got into the last objective.
        let entered = (self.chronicle.siege_moments().iter().rev())
            .find(|m| m.fact == SiegeFact::KeepEntered);
        if entered.is_some_and(|m| m.tick == now) {
            titles.push(keep_title(attacker, &self.last_objective_name()));
        }
        if !old_news {
            for (big, small) in titles {
                self.title(big, small);
            }
        }
    }
}

fn faded(color: Color, alpha: f32) -> Color {
    let a = f32::from(color[3]) * alpha.clamp(0.0, 1.0);
    [color[0], color[1], color[2], a as u8]
}

/// Text over the bare picture: a black copy a little under it, so it reads
/// on snow as well as at night.
fn lit_text(draw: &mut DrawList, x: i32, y: i32, scale: i32, alpha: f32, color: Color, text: &str) {
    let under = faded([0, 0, 0, 210], alpha);
    draw.text(x + 1, y + 2, scale, under, text);
    draw.text(x, y, scale, faded(color, alpha), text);
}

/// Set `title` large, a thin bronze rule under it and `body` under that, at
/// the lower left with the body's foot at `foot`. `alpha` is the title's and
/// the body's, `dx` slides both sideways.
pub fn caption(
    draw: &mut DrawList,
    screen: (i32, i32),
    foot: i32,
    title: &str,
    body: &str,
    alpha: (f32, f32),
    dx: i32,
) {
    let left = (screen.0 / 20).max(16);
    let room = (screen.0 * 3 / 5).max(240);
    // A long title steps down in size rather than run under the panels on
    // the right.
    let fits = |&scale: &i32| text_width(title, scale) <= room;
    let big = [4, 3].into_iter().find(fits).unwrap_or(2);
    let lines = wrap(body, 2, room);
    let body_h = text_height(2) * lines.len() as i32;
    let (gap, rule) = (8, 2);
    let top = foot - body_h - gap - rule - gap - text_height(big);
    let x = left + dx;
    let width = text_width(title, big).max(220);
    let words = (lines.iter().map(|l| text_width(l, 2))).fold(width, i32::max);
    // A soft dark under all of it, as the land behind may be pale.
    let under = Rect::new(x + 10, top + 14, words - 20, foot - top - 20);
    draw.shade(under, 44, faded([0, 0, 0, 150], alpha.0));
    lit_text(draw, x, top, big, alpha.0, theme::GOLD, title);
    let y = top + text_height(big) + gap;
    let line = Rect::new(x, y, words + 40, rule);
    draw.fade(line, Fade::Right, faded(theme::WELD, alpha.0));
    let mut y = y + rule + gap;
    for line in &lines {
        lit_text(draw, x, y, 2, alpha.1, theme::LINEN, line);
        y += text_height(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_comes_in_holds_and_goes() {
        let (alpha, slide) = title_at(0.0).unwrap();
        assert_eq!((alpha, slide), (0.0, -SLIDE));
        assert_eq!(title_at(TITLE_IN + 1.0), Some((1.0, -0.0)));
        let going = title_at(TITLE_IN + TITLE_HOLD + TITLE_OUT / 2.0).unwrap();
        assert!((going.0 - 0.5).abs() < 1e-4);
        assert_eq!(title_at(TITLE_IN + TITLE_HOLD + TITLE_OUT), None);
    }

    #[test]
    fn the_words_fit_the_side_and_the_hour() {
        assert_eq!(start_line(false, true, true, "the Keep"), "Hold until dawn");
        assert_eq!(
            start_line(true, true, true, "the Keep"),
            "Break the wall before dawn"
        );
        assert_eq!(
            start_line(true, false, true, "the Deep Hall"),
            "Take the Deep Hall before the clock runs out"
        );
        assert_eq!(keep_title(false, "the Keep").0, "They are in the keep");
        assert_eq!(keep_title(true, "the Keep").0, "You are in the keep");
        assert_eq!(
            last_minute_title("the Keep").1,
            "The Keep is still fought for"
        );
        let told = act_title(
            "The Old Wall has fallen".into(),
            "The Old Wall has fallen. That ground is yours for good.",
        );
        assert_eq!(told.1, "That ground is yours for good.");
    }

    #[test]
    fn every_title_is_plain_ascii() {
        for (big, small) in [
            beacon_title(true, true),
            beacon_title(false, false),
            relief_title(true),
            relief_title(false),
            way_title(true),
            way_title(false),
        ] {
            assert!(big.is_ascii() && small.is_ascii());
        }
    }

    #[test]
    fn two_titles_show_one_after_the_other() {
        let mut t = Titles::default();
        t.push("One".into(), "a".into());
        t.push("Two".into(), "b".into());
        assert_eq!(t.queue.front().unwrap().0, "One");
        // Undrawn, it waits.
        t.advance(100.0);
        assert_eq!(t.age, 0.0);
        t.seen = true;
        t.advance(TITLE_IN + TITLE_HOLD + TITLE_OUT + 0.01);
        assert_eq!(t.queue.front().unwrap().0, "Two");
        assert_eq!(t.age, 0.0);
        t.seen = true;
        t.advance(100.0);
        assert!(t.queue.is_empty());
    }
}
