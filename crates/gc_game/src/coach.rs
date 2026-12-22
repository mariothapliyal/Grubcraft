//! The First Harvest tutorial and the contextual hints (docs/08-ui-ux.md#onboarding).
//!
//! Both read the world and change nothing in it: the game fills in a
//! [`Snapshot`] of what the player's side has and is doing each frame, and
//! this decides what to say. The tutorial is a list of steps, each done when
//! the snapshot shows the player did the thing; the hints are single lines
//! that show for a condition that has held a while, once each per match, in
//! the first few matches only (Settings > Contextual hints turns them off).
//!
//! The game draws what [`Tutorial::card`] and [`Hints::line`] return
//! (`Running::draw_coach`), and F7 skips the tutorial's step (Shift+F7
//! drops the tutorial).

use gc_sim::TICKS_PER_SECOND;
use gc_sim::structures::Role;
use gc_ui::draw::{DrawList, LINE_H, Rect, fit, wrap};
use gc_ui::ui::theme;

use crate::Running;

/// What the player's side has and is doing, read from the world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// The match clock, in seconds.
    pub seconds: u32,
    pub grub: u32,
    pub supply_used: u32,
    pub supply_cap: u32,
    pub workers: u32,
    pub idle_workers: u32,
    /// Workers carrying from a seep or vein.
    pub gathering: u32,
    /// Regiments that are not workers.
    pub army: u32,
    pub army_moving: u32,
    pub army_fighting: u32,
    /// Buildings that train regiments, finished, and including those still
    /// going up.
    pub barracks_done: u32,
    pub barracks_any: u32,
    /// Finished buildings training something now.
    pub training: u32,
    /// An enemy building has been hurt.
    pub enemy_hurt: bool,
}

/// One tutorial step.
#[derive(Clone, Copy, Debug)]
struct Step {
    title: &'static str,
    text: &'static str,
    /// Done when this is true of the snapshot.
    done: fn(&Snapshot) -> bool,
}

/// The tutorial plays the Ember Clans, whose first fighting building is the
/// Dojo (see `data/guide`).
/// The step whose order must be the player's own.
const MARCH_STEP: usize = 4;

const STEPS: [Step; 6] = [
    Step {
        title: "Gather Grub",
        text: "Press F1 to pick a worker, or drag a box round your Hands. Right-click a gold Grub seep: they haul it back to your Clan Hall.",
        done: |s| s.gathering >= 3,
    },
    Step {
        title: "Raise a Dojo",
        text: "With Hands selected press B, pick the Dojo and click open ground near the hall. Four Hands can build it; the rest keep hauling.",
        done: |s| s.barracks_any >= 1,
    },
    Step {
        title: "Wait for it",
        text: "A foundation does nothing until it is finished. Keep every other Hand on the seep, and right-click the foundation to send another to help.",
        done: |s| s.barracks_done >= 1,
    },
    Step {
        title: "Hire a regiment",
        text: "Click the Dojo, then press Q on the grid to hire the first regiment (a queue holds five). It walks out of the front when done.",
        done: |s| s.army >= 1,
    },
    Step {
        title: "March",
        text: "Click your regiment, then right-click the ground to move. Press A and click to advance and fight on the way. Shift queues orders.",
        done: |s| s.army_moving >= 1 || s.army_fighting >= 1,
    },
    Step {
        title: "Break the enemy",
        text: "The enemy base is across the map: march toward it. Right-click an enemy building to attack it: smoke and fire show the damage. Break every main building to win.",
        done: |s| s.enemy_hurt,
    },
];

/// Shown for a moment when the last step is done.
const FINISH: &str = "That is the whole loop: gather, build, train, march, break. Keep playing this match, then read a faction primer under Learn.";
/// How long the closing line stays, ms.
const FINISH_MS: u64 = 25_000;

/// The tutorial: which step the player is on.
#[derive(Clone, Debug, Default)]
pub struct Tutorial {
    step: usize,
    /// When the last step was done (the game's clock, ms).
    finished_at: Option<u64>,
    dropped: bool,
    /// The army stood still since the March step began, so a regiment
    /// walking out to its rally point does not count as the player's order.
    calm: bool,
}

/// What to draw for the tutorial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// "Step 2 of 6: Raise a Dojo".
    pub heading: String,
    pub text: &'static str,
    pub done: usize,
    pub of: usize,
}

impl Tutorial {
    /// Move on past every step the snapshot shows is done, one a frame so
    /// each step is seen.
    pub fn update(&mut self, now_ms: u64, snap: &Snapshot) {
        if self.dropped || self.finished_at.is_some() {
            return;
        }
        if self.step == MARCH_STEP && snap.army_moving + snap.army_fighting == 0 {
            self.calm = true;
        }
        let ordered = self.step != MARCH_STEP || self.calm;
        if ordered && STEPS.get(self.step).is_some_and(|s| (s.done)(snap)) {
            self.advance(now_ms);
        }
    }

    fn advance(&mut self, now_ms: u64) {
        self.step += 1;
        if self.step >= STEPS.len() {
            self.finished_at = Some(now_ms);
        }
    }

    /// F7: take the current step as done.
    pub fn skip(&mut self, now_ms: u64) {
        if self.finished_at.is_none() && !self.dropped {
            self.advance(now_ms);
        }
    }

    /// Shift+F7: no more tutorial.
    pub fn drop_it(&mut self) {
        self.dropped = true;
    }

    /// Whether the tutorial has anything to show at `now_ms`.
    pub fn active(&self, now_ms: u64) -> bool {
        !self.dropped
            && self
                .finished_at
                .is_none_or(|t| now_ms.saturating_sub(t) < FINISH_MS)
    }

    /// What to draw now.
    pub fn card(&self, now_ms: u64) -> Option<Card> {
        if !self.active(now_ms) {
            return None;
        }
        Some(match STEPS.get(self.step) {
            Some(s) => Card {
                heading: format!("Step {} of {}: {}", self.step + 1, STEPS.len(), s.title),
                text: s.text,
                done: self.step,
                of: STEPS.len(),
            },
            None => Card {
                heading: "First Harvest done".into(),
                text: FINISH,
                done: STEPS.len(),
                of: STEPS.len(),
            },
        })
    }
}

/// A contextual hint's rule.
#[derive(Clone, Copy, Debug)]
struct Rule {
    text: &'static str,
    /// Must have held this long (seconds) before the hint shows.
    sustained: u32,
    /// The condition.
    when: fn(&Snapshot) -> bool,
}

/// In order of how much they matter: when two hold, the first shows.
const RULES: [Rule; 6] = [
    Rule {
        text: "Workers are idle: press F1 to pick one, then right-click a seep or vein.",
        sustained: 8,
        when: |s| s.seconds >= 12 && s.idle_workers > 0,
    },
    Rule {
        text: "Supply is full: build housing (B) before you train more.",
        sustained: 5,
        when: |s| {
            s.supply_cap > 0 && s.supply_cap < 150 && s.supply_used >= s.supply_cap && s.grub >= 100
        },
    },
    Rule {
        text: "No fighting building yet: press B with workers selected and raise one to hire regiments.",
        sustained: 20,
        when: |s| s.seconds >= 90 && s.barracks_any == 0 && s.grub >= 150,
    },
    Rule {
        text: "Your fighting building is idle: select it and press Q to hire a regiment.",
        sustained: 12,
        when: |s| {
            s.barracks_done > 0 && s.training == 0 && s.grub >= 150 && s.supply_used < s.supply_cap
        },
    },
    Rule {
        text: "Grub is piling up: spend it on regiments, housing or a second building.",
        sustained: 20,
        when: |s| s.seconds >= 120 && s.grub >= 600,
    },
    Rule {
        text: "Your army is standing still: drag a box round it, press A and click toward the enemy.",
        sustained: 45,
        when: |s| s.seconds >= 240 && s.army >= 3 && s.army_moving == 0 && s.army_fighting == 0,
    },
];

/// How long a hint stays at most, ms; and the quiet after one, ms.
const SHOW_MS: u64 = 12_000;
const QUIET_MS: u64 = 15_000;

/// The contextual hints of one match.
#[derive(Clone, Debug, Default)]
pub struct Hints {
    /// Rules already shown this match.
    shown: u32,
    /// The rule on show and when it started (ms).
    active: Option<(usize, u64)>,
    /// When each rule's condition started to hold (ms).
    since: [Option<u64>; RULES.len()],
    /// No new hint before this time (ms).
    quiet_until: u64,
}

impl Hints {
    /// Look at the snapshot; returns the line to show now, if any.
    pub fn line(&mut self, now_ms: u64, snap: &Snapshot) -> Option<&'static str> {
        for (i, rule) in RULES.iter().enumerate() {
            if (rule.when)(snap) {
                self.since[i].get_or_insert(now_ms);
            } else {
                self.since[i] = None;
            }
        }
        if let Some((i, started)) = self.active {
            let over = now_ms.saturating_sub(started) >= SHOW_MS || !(RULES[i].when)(snap);
            if !over {
                return Some(RULES[i].text);
            }
            self.active = None;
            self.quiet_until = now_ms + QUIET_MS;
        }
        if now_ms < self.quiet_until {
            return None;
        }
        let next = RULES.iter().enumerate().find(|&(i, rule)| {
            self.shown & (1 << i) == 0
                && self.since[i]
                    .is_some_and(|t| now_ms.saturating_sub(t) >= u64::from(rule.sustained) * 1000)
        });
        let (i, rule) = next?;
        self.shown |= 1 << i;
        self.active = Some((i, now_ms));
        Some(rule.text)
    }
}

/// Where the coach lives on a Running game.
#[derive(Default)]
pub struct Coach {
    pub tutorial: Option<Tutorial>,
    pub hints: Hints,
    /// Hints are on for this match (the setting, and one of the first few).
    pub hints_on: bool,
}

/// Draw the tutorial's card, under the power buttons at the left, and
/// return where it is.
pub fn draw_card(draw: &mut DrawList, card: &Card) -> Rect {
    let x = 12;
    let y = gc_ui::hud::TOP_BAR_HEIGHT + gc_ui::powers::ROW_BOTTOM;
    let w = 360;
    let lines = wrap(card.text, 1, w - 24);
    let h = 12 + LINE_H + 6 + lines.len() as i32 * LINE_H + 8 + 10 + 16 + 6;
    let panel = Rect::new(x, y, w, h);
    draw.shadow(panel, 3);
    draw.boxed(panel, theme::LINEN, 2);
    draw.text_bold(
        x + 12,
        y + 8,
        1,
        theme::MADDER,
        &fit(&card.heading, 1, w - 24),
    );
    for (k, line) in lines.iter().enumerate() {
        draw.text(
            x + 12,
            y + 8 + LINE_H + 6 + k as i32 * LINE_H,
            1,
            theme::INK,
            line,
        );
    }
    // The progress bar, and the skip keys.
    let bar_y = panel.bottom() - 6 - 16 - 10;
    let bar = Rect::new(x + 12, bar_y, w - 24, 6);
    draw.rect(bar, theme::LINEN_DK);
    let filled = bar.w * card.done as i32 / card.of.max(1) as i32;
    draw.rect(Rect::new(bar.x, bar.y, filled, bar.h), theme::MADDER);
    draw.text(
        x + 12,
        bar_y + 10,
        1,
        theme::INK_MUTED,
        "F7 skips a step, Shift+F7 ends it",
    );
    panel
}

impl Running {
    /// What the player's side has and is doing, for the coach.
    pub(crate) fn coach_snapshot(&self) -> Snapshot {
        let side = self.sandbox.side;
        let world = &self.world;
        let mut s = Snapshot {
            seconds: world.tick_count() / TICKS_PER_SECOND,
            ..Snapshot::default()
        };
        if let Some(b) = world.bank(side) {
            s.grub = b.grub;
            s.supply_used = b.supply_used;
            s.supply_cap = b.supply_cap;
        }
        s.idle_workers = self.idle_workers(side).count() as u32;
        for r in world.regiments.iter().filter(|r| r.owner == side) {
            if world.is_worker(r.handle) {
                s.workers += 1;
                s.gathering += u32::from(world.gathers_at(r.handle).is_some());
            } else if !world.trades(r.handle) && world.hero_of(r.handle).is_none() {
                s.army += 1;
                s.army_moving += u32::from(r.moving);
                s.army_fighting += u32::from(r.engaged);
            }
        }
        for b in world
            .structures()
            .into_iter()
            .flat_map(gc_sim::Structures::iter)
        {
            if b.owner == side {
                let role = self
                    .buildings
                    .stats
                    .get(usize::from(b.building))
                    .map(|t| t.role);
                if role == Some(Role::Production) {
                    s.barracks_any += 1;
                    if b.built_percent >= 100 {
                        s.barracks_done += 1;
                        s.training += u32::from(world.training_percent(b.handle).is_some());
                    }
                }
            } else if b.hp < b.max_hp && b.built_percent >= 100 {
                s.enemy_hurt = true;
            }
        }
        s
    }

    /// Run the coach for the frame and draw what it says. Not in a replay,
    /// a menu or the first-person view. Where the tutorial's card is, if it
    /// is up.
    pub(crate) fn draw_coach(&mut self, screen: (i32, i32)) -> Option<Rect> {
        if !self.conquest_match() || self.watching.is_some() {
            return None;
        }
        if self.coach.tutorial.is_none() && !self.coach.hints_on {
            return None;
        }
        let now = self.now_ms();
        let snap = self.coach_snapshot();
        if let Some(t) = &mut self.coach.tutorial {
            t.update(now, &snap);
            if let Some(card) = t.card(now) {
                return Some(draw_card(&mut self.hud.draw, &card));
            }
            self.coach.tutorial = None;
        }
        if self.coach.hints_on
            && self.menu.settings().hints
            && let Some(text) = self.coach.hints.line(now, &snap)
        {
            crate::hud::draw_hint(&mut self.hud.draw, screen, text, 1);
        }
        None
    }

    /// F7: skip the tutorial's step; with Shift, drop the tutorial.
    pub(crate) fn coach_key(&mut self, shift: bool) {
        let now = self.now_ms();
        if let Some(t) = &mut self.coach.tutorial {
            if shift {
                t.drop_it();
            } else {
                t.skip(now);
            }
        }
    }

    /// A match is starting: set the coach for it. `tutorial` for First
    /// Harvest; hints show for the first few matches if the setting is on.
    pub(crate) fn coach_new_match(&mut self, tutorial: bool, counted: bool) {
        let settings = self.menu.settings();
        let hints = settings.hints && settings.hint_matches < gc_ui::settings::HINT_MATCHES;
        self.coach = Coach {
            tutorial: tutorial.then(Tutorial::default),
            hints: Hints::default(),
            hints_on: hints && !tutorial,
        };
        if counted && hints {
            self.menu.count_match_for_hints();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap() -> Snapshot {
        Snapshot {
            seconds: 100,
            supply_cap: 12,
            ..Snapshot::default()
        }
    }

    #[test]
    fn the_tutorial_walks_through_its_steps_in_order() {
        let mut t = Tutorial::default();
        let mut s = snap();
        // Doing a later step's thing first doesn't skip ahead.
        s.barracks_done = 1;
        t.update(0, &s);
        assert_eq!(t.card(0).unwrap().done, 0);
        s.gathering = 5;
        t.update(1, &s);
        s.barracks_any = 1;
        t.update(2, &s);
        t.update(3, &s);
        assert_eq!(t.card(3).unwrap().done, 3);
        s.army = 1;
        t.update(4, &s);
        // Walking out to the rally point is not the player's order.
        s.army_moving = 1;
        t.update(4, &s);
        assert_eq!(t.card(4).unwrap().done, 4);
        s.army_moving = 0;
        t.update(4, &s);
        s.army_moving = 1;
        t.update(5, &s);
        s.enemy_hurt = true;
        t.update(6, &s);
        let card = t.card(7).unwrap();
        assert_eq!(card.heading, "First Harvest done");
        // The closing line goes after a while.
        assert!(t.card(7 + FINISH_MS).is_none());
    }

    #[test]
    fn skip_and_drop() {
        let mut t = Tutorial::default();
        t.skip(0);
        assert_eq!(t.card(0).unwrap().done, 1);
        t.drop_it();
        assert!(t.card(0).is_none() && !t.active(0));
    }

    #[test]
    fn a_hint_waits_for_its_condition_to_hold_and_shows_once() {
        let mut h = Hints::default();
        let mut s = snap();
        s.idle_workers = 2;
        assert_eq!(h.line(0, &s), None);
        assert_eq!(h.line(7_000, &s), None);
        let text = h.line(8_000, &s).expect("idle workers hint");
        assert!(text.contains("idle"));
        // It stays while the cause holds, and goes when it is cured.
        assert_eq!(h.line(9_000, &s), Some(text));
        s.idle_workers = 0;
        assert_eq!(h.line(10_000, &s), None);
        // Not again this match.
        s.idle_workers = 3;
        assert_eq!(h.line(60_000, &s), None);
        assert_eq!(h.line(90_000, &s), None);
    }

    #[test]
    fn a_hint_that_is_cured_before_its_time_never_shows() {
        let mut h = Hints::default();
        let mut s = snap();
        s.idle_workers = 1;
        h.line(0, &s);
        s.idle_workers = 0;
        h.line(5_000, &s);
        s.idle_workers = 1;
        assert_eq!(h.line(9_000, &s), None);
    }

    #[test]
    fn hints_are_spaced_out() {
        let mut h = Hints::default();
        let mut s = snap();
        s.idle_workers = 1;
        s.supply_used = 12;
        s.grub = 200;
        h.line(0, &s);
        let first = h.line(8_000, &s).unwrap();
        assert!(first.contains("idle"));
        s.idle_workers = 0;
        assert_eq!(h.line(9_000, &s), None);
        // The next waits out the quiet after the first.
        assert_eq!(h.line(9_000 + QUIET_MS - 1, &s), None);
        assert!(h.line(9_000 + QUIET_MS, &s).unwrap().contains("Supply"));
    }

    #[test]
    fn the_texts_fit_their_boxes_and_are_plain() {
        for s in &STEPS {
            assert!(s.text.is_ascii() && s.title.is_ascii());
            // The card shows at most six lines of text.
            assert!(wrap(s.text, 1, 336).len() <= 6, "{}", s.title);
        }
        for r in &RULES {
            assert!(r.text.is_ascii());
            // A hint is one line: it must fit a 1280-wide screen.
            assert!(gc_ui::draw::text_width(r.text, 1) < 1000);
        }
        assert!(FINISH.is_ascii() && wrap(FINISH, 1, 336).len() <= 6);
    }
}
