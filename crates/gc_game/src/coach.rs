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

use gc_sim::structures::Role;
use gc_sim::{HEART_REACH, PlayerId, TICKS_PER_SECOND, World};
use gc_ui::draw::{DrawList, LINE_H, Rect, fit, wrap};
use gc_ui::hud::{HERO_SLOT_FIRST, HudLayout, grid_cell};
use gc_ui::ui::theme;
use glam::{Vec2, Vec3};

use crate::convert::{from_fx_vec, fx_to_f32};
use crate::{Running, buildings};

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
    /// A control group has been made.
    pub grouped: bool,
    /// A hero of yours has used an ability.
    pub hero_cast: bool,
    /// One of your regiments stands on the Titan's Heart.
    pub on_heart: bool,
}

/// Where the things the tutorial points at are: the world's places, and
/// what the command grid offers.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// Your main building.
    pub home: Vec2,
    /// The Grub seep nearest it.
    pub seep: Option<Vec2>,
    /// Your fighting building, finished or not.
    pub barracks: Option<Vec2>,
    pub barracks_selected: bool,
    pub army: Option<Vec2>,
    pub hero: Option<Vec2>,
    pub hero_selected: bool,
    /// Your heroes' building.
    pub shrine: Option<Vec2>,
    pub shrine_selected: bool,
    pub heart: Option<Vec2>,
    /// The enemy's main building.
    pub enemy: Option<Vec2>,
    /// The command grid's labels, empty for a button that is off.
    pub buttons: Vec<String>,
}

/// One thing the tutorial's ring is drawn on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// A point on the ground, in tiles.
    World(Vec2),
    /// A button of the command grid.
    Button(usize),
    /// A point of the map, on the minimap.
    Minimap(Vec2),
}

/// What a step points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aim {
    Seep,
    Build,
    Barracks,
    Hire,
    March,
    Group,
    Hero,
    Heart,
    Enemy,
}

impl Places {
    /// The grid button labelled `label`, if it is on.
    fn button(&self, label: &str) -> Option<Mark> {
        let at = self.buttons.iter().position(|b| b == label)?;
        Some(Mark::Button(at))
    }

    /// Whether the grid button in slot `i` is on.
    fn on(&self, i: usize) -> bool {
        self.buttons.get(i).is_some_and(|b| !b.is_empty())
    }

    /// The way to raise `building`: its button in the open Build menu, the
    /// button that opens the menu, or your hall, where the workers are.
    fn build(&self, building: &str) -> Vec<Mark> {
        let button = self.button(building).or_else(|| self.button("Build"));
        vec![button.unwrap_or(Mark::World(self.home))]
    }

    /// Where the view goes when a step begins.
    fn view(&self, aim: Aim) -> Option<Vec2> {
        let home = Some(self.home);
        match aim {
            Aim::Seep => self.seep.or(home),
            Aim::Build => home,
            Aim::Barracks | Aim::Hire => self.barracks.or(home),
            Aim::March | Aim::Group => self.army.or(self.barracks).or(home),
            Aim::Hero => self.hero.or(self.shrine).or(home),
            Aim::Heart => self.heart.or(home),
            Aim::Enemy => self.enemy.or(home),
        }
    }

    /// Where the rings go now.
    fn marks(&self, aim: Aim) -> Vec<Mark> {
        let world = |p: Option<Vec2>| vec![Mark::World(p.unwrap_or(self.home))];
        // On the ground and on the minimap.
        let both = |p: Vec2| vec![Mark::World(p), Mark::Minimap(p)];
        match aim {
            Aim::Seep => world(self.seep),
            Aim::Build => self.build("Dojo"),
            Aim::Barracks => world(self.barracks),
            Aim::Hire if self.barracks_selected => vec![Mark::Button(0)],
            Aim::Hire => world(self.barracks),
            // Half the way to the enemy.
            Aim::March => both(self.home.lerp(self.enemy.unwrap_or(self.home), 0.5)),
            Aim::Group => world(self.army),
            Aim::Hero => match (self.hero, self.shrine) {
                (Some(_), _) if self.hero_selected => vec![Mark::Button(HERO_SLOT_FIRST)],
                (Some(hero), _) => world(Some(hero)),
                // The first hero for hire, once there is Marrow for one.
                (None, Some(_)) if self.shrine_selected && self.on(0) => vec![Mark::Button(0)],
                (None, Some(shrine)) => world(Some(shrine)),
                (None, None) => self.build("Ancestor Shrine"),
            },
            Aim::Heart => both(self.heart.unwrap_or(self.home)),
            Aim::Enemy => both(self.enemy.unwrap_or(self.home)),
        }
    }
}

/// One tutorial step.
#[derive(Clone, Copy, Debug)]
struct Step {
    title: &'static str,
    text: &'static str,
    /// What its ring is on.
    aim: Aim,
    /// Done when this is true of the snapshot.
    done: fn(&Snapshot) -> bool,
}

/// The step whose order must be the player's own.
const MARCH_STEP: usize = 4;

/// The tutorial plays the Ember Clans, whose first fighting building is the
/// Dojo (see `data/guide`).
const STEPS: [Step; 9] = [
    Step {
        title: "Gather Grub",
        text: "Drag a box round your Hands, or press {IdleWorker} for one at a time. Right-click a gold Grub seep to send three or more: they haul it back to your Clan Hall.",
        aim: Aim::Seep,
        done: |s| s.gathering >= 3,
    },
    Step {
        title: "Raise a Dojo",
        text: "With Hands selected press {BuildMenu}, pick the Dojo and click open ground near the hall. Four Hands can build it; the rest keep hauling.",
        aim: Aim::Build,
        done: |s| s.barracks_any >= 1,
    },
    Step {
        title: "Wait for it",
        text: "A foundation does nothing until it is finished. Keep every other Hand on the seep, and right-click the foundation to send another to help.",
        aim: Aim::Barracks,
        done: |s| s.barracks_done >= 1,
    },
    Step {
        title: "Hire a regiment",
        text: "Click the Dojo, then press {Slot1} on the grid to hire the first regiment (a queue holds five). It walks out of the front when done.",
        aim: Aim::Hire,
        done: |s| s.army >= 1,
    },
    Step {
        title: "March",
        text: "Click your regiment, then right-click the ground to move. Press {Slot5} and click to advance and fight on the way. Shift queues orders.",
        aim: Aim::March,
        done: |s| s.army_moving >= 1 || s.army_fighting >= 1,
    },
    Step {
        title: "Make a group",
        text: "Drag a box round your regiments and press Ctrl+{Group1}. From then on {Group1} picks them at once, wherever you are looking.",
        aim: Aim::Group,
        done: |s| s.grouped,
    },
    Step {
        title: "Use a hero",
        text: "Raise an Ancestor Shrine and hire a hero there (it costs Marrow: send Hands to a Marrow vein). Select the hero and press {Slot5} for an ability. {Coach} skips this.",
        aim: Aim::Hero,
        done: |s| s.hero_cast,
    },
    Step {
        title: "Hold the Heart",
        text: "March your army onto the Titan's Heart. From minute 20, 3 minutes of holding in all wins, and less from minute 30. Enemies on it make the count wait; left empty, it runs back.",
        aim: Aim::Heart,
        done: |s| s.on_heart,
    },
    Step {
        title: "Break the enemy",
        text: "The enemy base is across the map: march toward it. Right-click an enemy building to attack it: smoke and fire show the damage. Break every main building to win.",
        aim: Aim::Enemy,
        done: |s| s.enemy_hurt,
    },
];

/// Shown for a moment when the last step is done.
const FINISH: &str = "That is the whole game: gather, build, train, march, hold, break. Keep playing this match, then read a faction primer under Learn.";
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
    /// The step the view has gone to.
    looked: Option<usize>,
}

/// What to draw for the tutorial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// "Step 2 of 9: Raise a Dojo".
    pub heading: String,
    pub text: &'static str,
    pub done: usize,
    pub of: usize,
}

impl Tutorial {
    /// The tutorial of a match gone on with, at the step it was left at
    /// ([`Self::left_at`]). The view stays where it was left.
    pub fn at_step(step: u8) -> Option<Tutorial> {
        let step = usize::from(step);
        (step < STEPS.len()).then(|| Tutorial {
            step,
            looked: Some(step),
            ..Tutorial::default()
        })
    }

    /// The step the player is on, while there is one to do.
    pub fn left_at(&self) -> Option<u8> {
        (!self.dropped && self.step < STEPS.len()).then_some(self.step as u8)
    }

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

    /// Where the view should go now: each step's place, once, as the step
    /// begins.
    pub fn look(&mut self, places: &Places) -> Option<Vec2> {
        let step = STEPS.get(self.step).filter(|_| !self.dropped)?;
        if self.looked == Some(self.step) {
            return None;
        }
        self.looked = Some(self.step);
        places.view(step.aim)
    }

    /// What the step's rings are on now.
    pub fn marks(&self, places: &Places) -> Vec<Mark> {
        match STEPS.get(self.step) {
            Some(step) if !self.dropped => places.marks(step.aim),
            _ => Vec::new(),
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
        text: "Workers are idle: press {IdleWorker} to pick one, then right-click a seep or vein.",
        sustained: 8,
        when: |s| s.seconds >= 12 && s.idle_workers > 0,
    },
    Rule {
        text: "Supply is full: build housing ({BuildMenu}) before you train more.",
        sustained: 5,
        when: |s| {
            s.supply_cap > 0 && s.supply_cap < 150 && s.supply_used >= s.supply_cap && s.grub >= 100
        },
    },
    Rule {
        text: "No fighting building yet: press {BuildMenu} with workers selected and raise one to hire regiments.",
        sustained: 20,
        when: |s| s.seconds >= 90 && s.barracks_any == 0 && s.grub >= 150,
    },
    Rule {
        text: "Your fighting building is idle: select it and press {Slot1} to hire a regiment.",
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
        text: "Your army is standing still: drag a box round it, press {Slot5} and click toward the enemy.",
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
        "{Coach} skips a step, Shift+{Coach} ends it",
    );
    panel
}

/// The places of the world the tutorial points at, for `side`.
pub(crate) fn world_places(world: &World, table: &buildings::Table, side: PlayerId) -> Places {
    let mut places = Places::default();
    for b in world
        .structures()
        .into_iter()
        .flat_map(gc_sim::Structures::iter)
    {
        let at = Vec2::new(
            b.tile.0 as f32 + f32::from(b.width) / 2.0,
            b.tile.1 as f32 + f32::from(b.depth) / 2.0,
        );
        let role = table.stats.get(usize::from(b.building)).map(|t| t.role);
        match role {
            Some(Role::Main) if b.owner == side => places.home = at,
            Some(Role::Main) => places.enemy = places.enemy.or(Some(at)),
            Some(Role::Production) if b.owner == side => places.barracks = Some(at),
            Some(Role::Heroes) if b.owner == side => places.shrine = Some(at),
            _ => {}
        }
    }
    if let Some(economy) = world.economy() {
        places.seep = (economy.nodes())
            .filter(|n| n.resource == gc_sim::Resource::Grub && n.left > 0)
            .map(|n| from_fx_vec(n.at))
            .min_by(|a, b| {
                a.distance_squared(places.home)
                    .total_cmp(&b.distance_squared(places.home))
            });
    }
    places.heart = world.heart().map(|h| from_fx_vec(h.at));
    places
}

/// How far the ring swells at `ms`, in pixels.
fn pulse(ms: u64) -> i32 {
    let turn = (ms % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
    (turn.sin() * 3.0 + 3.0).round() as i32
}

/// An arrow pointing down at `(x, y)`, its tip there.
fn draw_arrow(draw: &mut DrawList, x: i32, y: i32) {
    for i in 0..8 {
        let w = 2 + 2 * i;
        draw.rect(Rect::new(x - w / 2 - 1, y - i - 1, w + 2, 2), theme::INK);
    }
    draw.rect(Rect::new(x - 4, y - 19, 8, 12), theme::INK);
    for i in 0..7 {
        let w = 2 * i + 2;
        draw.rect(Rect::new(x - w / 2, y - i - 2, w, 1), theme::WELD_HI);
    }
    draw.rect(Rect::new(x - 2, y - 17, 4, 9), theme::WELD_HI);
}

/// A pulsing ring of stitches of radius `r` round `(x, y)`, with an arrow
/// over it.
fn draw_ring(draw: &mut DrawList, x: i32, y: i32, r: i32, ms: u64) {
    let r = r + pulse(ms);
    const STITCHES: i32 = 32;
    for k in 0..STITCHES {
        let a = k as f32 / STITCHES as f32 * std::f32::consts::TAU;
        let (px, py) = (
            x + (a.cos() * r as f32).round() as i32,
            y + (a.sin() * r as f32).round() as i32,
        );
        draw.rect(Rect::new(px - 3, py - 3, 6, 6), theme::INK);
        draw.rect(Rect::new(px - 2, py - 2, 4, 4), theme::WELD_HI);
    }
    draw_arrow(draw, x, y - r - 4);
}

/// Draw the tutorial's marks: `at` is where a point of the ground is on the
/// screen, `tiles` the map's side, `big_map` where the large map stands if
/// it is open, `islands` what covers the screen's foot.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_marks(
    draw: &mut DrawList,
    screen: (i32, i32),
    big_map: Option<Rect>,
    islands: &[Rect],
    marks: &[Mark],
    at: impl Fn(Vec2) -> [f32; 2],
    tiles: f32,
    ms: u64,
) {
    let layout = HudLayout::new(screen);
    let field = layout.field;
    let on_map = |m: Rect, p: Vec2| {
        let x = m.x + (p.x / tiles * m.w as f32) as i32;
        let y = m.y + (p.y / tiles * m.h as f32) as i32;
        (x, y)
    };
    for &mark in marks {
        match mark {
            Mark::World(p) => {
                // Off the view, the ring stands at the edge it is past.
                let [x, y] = at(p);
                let x = (x as i32).clamp(field.x + 40, (field.right() - 40).max(field.x + 40));
                // Between the islands it goes down to the screen's foot.
                let around = Rect::new(x - 30, y as i32 - 30, 60, 60);
                let gap = around.bottom() < screen.1
                    && islands.iter().all(|r| r.intersect(around).is_none());
                let low = if gap { screen.1 } else { field.bottom() - 80 };
                let y = (y as i32).clamp(field.y + 60, low.max(field.y + 60));
                // A spot under the large map is ringed on that map.
                match big_map.filter(|m| m.inset(-32).contains(x, y)) {
                    Some(m) => {
                        let (x, y) = on_map(m, p);
                        draw_ring(draw, x, y, 12, ms);
                    }
                    None => draw_ring(draw, x, y, 26, ms),
                }
            }
            Mark::Button(i) => {
                if let Some(cell) = grid_cell(layout.grid, i) {
                    let out = cell.inset(-3 - pulse(ms) / 2);
                    draw.border(out.inset(-1), 5, theme::INK);
                    draw.border(out, 3, theme::WELD_HI);
                    draw_arrow(draw, cell.x + cell.w / 2, out.y - 3);
                }
            }
            Mark::Minimap(p) => {
                let (x, y) = on_map(layout.minimap, p);
                draw_ring(draw, x, y, 7, ms);
            }
        }
    }
}

impl Running {
    /// The tutorial's places now, with the grid's `buttons`.
    fn coach_places(&self, buttons: Vec<String>) -> Places {
        let side = self.sandbox.side;
        let world = &self.world;
        let mut places = world_places(world, &self.buildings, side);
        places.buttons = buttons;
        let picked = self.selected.regiments();
        let selected = (self.selected.structures().first())
            .and_then(|&h| world.structures()?.get(h))
            .filter(|b| b.owner == side)
            .and_then(|b| self.buildings.stats.get(usize::from(b.building)))
            .map(|t| t.role);
        places.barracks_selected = selected == Some(Role::Production);
        places.shrine_selected = selected == Some(Role::Heroes);
        let (mut sum, mut count) = (Vec2::ZERO, 0usize);
        for r in world.regiments.iter().filter(|r| r.owner == side) {
            if world.is_worker(r.handle) || world.trades(r.handle) {
                continue;
            }
            let p = crate::drawn_position(&self.prev_positions, self.alpha, &r);
            if world.hero_of(r.handle).is_some() {
                places.hero = Some(p);
                places.hero_selected = picked == [r.handle];
            } else {
                sum += p;
                count += 1;
            }
        }
        places.army = (count > 0).then(|| sum / count as f32);
        places
    }

    /// What the player's side has and is doing, for the coach.
    pub(crate) fn coach_snapshot(&self) -> Snapshot {
        let side = self.sandbox.side;
        let world = &self.world;
        let mut s = Snapshot {
            seconds: world.tick_count() / TICKS_PER_SECOND,
            grouped: self.control_groups.iter().any(|g| !g.is_empty()),
            hero_cast: world
                .heroes()
                .any(|h| h.owner == side && h.ready_at.iter().any(|&t| t > 0)),
            ..Snapshot::default()
        };
        if let Some(heart) = world.heart() {
            let (at, reach) = (from_fx_vec(heart.at), fx_to_f32(HEART_REACH));
            s.on_heart = world.regiments.iter().any(|r| {
                r.owner == side
                    && !world.is_worker(r.handle)
                    && !world.trades(r.handle)
                    && from_fx_vec(r.position).distance(at) <= reach
            });
        }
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
    /// is up. `big_map` is where the large map stands, `buttons` the command
    /// grid's labels, empty for one that is off.
    pub(crate) fn draw_coach(
        &mut self,
        screen: (i32, i32),
        big_map: Option<Rect>,
        buttons: Vec<String>,
    ) -> Option<Rect> {
        if !self.conquest_match() || self.watching.is_some() {
            return None;
        }
        if self.coach.tutorial.is_none() && !self.coach.hints_on {
            return None;
        }
        let now = self.now_ms();
        let snap = self.coach_snapshot();
        if self.coach.tutorial.is_some() {
            let places = self.coach_places(buttons);
            let mut marks = Vec::new();
            let mut card = None;
            let mut look = None;
            if let Some(t) = &mut self.coach.tutorial {
                t.update(now, &snap);
                look = t.look(&places);
                marks = t.marks(&places);
                card = t.card(now);
            }
            if let Some(at) = look {
                self.cut_to(at);
            }
            if let Some(card) = card {
                let (view_proj, ground) = (self.camera.view_proj(), &self.heightmap);
                let islands = self.hud.islands().to_vec();
                draw_marks(
                    &mut self.hud.draw,
                    screen,
                    big_map,
                    &islands,
                    &marks,
                    |p| {
                        let at = Vec3::new(p.x, ground.height_at(p.x, p.y), p.y);
                        crate::hud::project(view_proj, at, screen)
                    },
                    ground.tiles as f32,
                    now,
                );
                return Some(draw_card(&mut self.hud.draw, &card));
            }
            self.coach.tutorial = None;
        }
        if self.coach.hints_on
            && self.menu.settings().hints
            && let Some(text) = self.coach.hints.line(now, &snap)
        {
            return Some(self.draw_hint(screen, text, 1));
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
    pub(crate) fn coach_new_match(&mut self, tutorial: Option<Tutorial>, counted: bool) {
        let settings = self.menu.settings();
        let hints = settings.hints && settings.hint_matches < gc_ui::settings::HINT_MATCHES;
        self.coach = Coach {
            hints_on: hints && tutorial.is_none(),
            tutorial,
            hints: Hints::default(),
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
    fn a_spot_between_the_islands_is_ringed_where_it_is() {
        let screen = (1280, 720);
        let layout = HudLayout::new(screen);
        let islands = [layout.map_island, layout.grid_island];
        let foot = |at: (i32, i32)| {
            let mut draw = DrawList::default();
            let mark = [Mark::World(Vec2::ZERO)];
            let at = |_| [at.0 as f32, at.1 as f32];
            draw_marks(&mut draw, screen, None, &islands, &mark, at, 128.0, 0);
            let low = (draw.quads.iter()).map(|q| i32::from(q.pos[1] + q.size[1]));
            low.max().unwrap()
        };
        // The ring's foot is some thirty pixels under its middle.
        assert!((670..700).contains(&foot((640, 650))));
        // Under an island, and past the screen, it stands above the band.
        assert!(foot((layout.grid.x + 60, 650)) < layout.bar.y);
        assert!(foot((640, 2000)) < layout.bar.y);
    }

    #[test]
    fn a_spot_under_the_large_map_is_ringed_on_the_map() {
        let screen = (1280, 720);
        let big = HudLayout::new(screen).big_map(screen, 60);
        let (cx, cy) = (big.x + big.w / 2, big.y + big.h / 2);
        // The middle of the marks when the ground's point is at `at`.
        let ringed = |big_map, at: (i32, i32)| {
            let mut draw = DrawList::default();
            let mark = [Mark::World(Vec2::new(32.0, 32.0))];
            let at = |_| [at.0 as f32, at.1 as f32];
            draw_marks(&mut draw, screen, big_map, &[], &mark, at, 128.0, 0);
            let xs = draw.quads.iter().map(|q| i32::from(q.pos[0]));
            (xs.clone().min().unwrap() + xs.max().unwrap()) / 2
        };
        assert!((ringed(None, (cx, cy)) - cx).abs() < 6);
        assert!((ringed(Some(big), (cx, cy)) - big.x - big.w / 4).abs() < 6);
        // Beside the map the ring stays on the field.
        let beside = big.right() + 60;
        assert!((ringed(Some(big), (beside, cy)) - beside).abs() < 6);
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
        s.grouped = true;
        t.update(5, &s);
        s.hero_cast = true;
        t.update(5, &s);
        s.on_heart = true;
        t.update(5, &s);
        s.enemy_hurt = true;
        t.update(6, &s);
        let card = t.card(7).unwrap();
        assert_eq!(card.heading, "First Harvest done");
        // The closing line goes after a while.
        assert!(t.card(7 + FINISH_MS).is_none());
    }

    #[test]
    fn every_step_has_something_to_point_at() {
        // With nothing built yet, and with everything.
        let bare = Places {
            home: Vec2::new(10.0, 10.0),
            ..Places::default()
        };
        let full = Places {
            seep: Some(Vec2::new(14.0, 10.0)),
            barracks: Some(Vec2::new(18.0, 10.0)),
            barracks_selected: true,
            army: Some(Vec2::new(20.0, 12.0)),
            hero: Some(Vec2::new(20.0, 14.0)),
            hero_selected: true,
            shrine: Some(Vec2::new(12.0, 18.0)),
            heart: Some(Vec2::new(64.0, 64.0)),
            enemy: Some(Vec2::new(110.0, 110.0)),
            buttons: vec!["Dojo".into()],
            ..bare.clone()
        };
        for places in [&bare, &full] {
            let mut t = Tutorial::default();
            for k in 0..STEPS.len() {
                assert!(t.look(places).is_some(), "step {k} has no view");
                assert!(t.look(places).is_none(), "step {k} looks twice");
                assert!(!t.marks(places).is_empty(), "step {k} has no mark");
                t.skip(0);
            }
            assert!(t.marks(places).is_empty() && t.look(places).is_none());
        }
        assert_eq!(full.marks(Aim::Build), [Mark::Button(0)]);
        // A hero: the way to the shrine, then the hire button once it is lit.
        let shrine = full.shrine.unwrap();
        let mut places = Places {
            buttons: vec!["Dojo".into(), "Ancestor Shrine".into()],
            ..bare.clone()
        };
        assert_eq!(places.marks(Aim::Hero), [Mark::Button(1)]);
        places.shrine = Some(shrine);
        places.shrine_selected = true;
        assert_eq!(places.marks(Aim::Hero), [Mark::Button(0)]);
        places.buttons = vec![String::new(); 2];
        assert_eq!(places.marks(Aim::Hero), [Mark::World(shrine)]);
        assert_eq!(full.marks(Aim::Hero), [Mark::Button(HERO_SLOT_FIRST)]);
    }

    /// The tutorial's own match: every place a step points at is on its map.
    #[test]
    fn the_tutorials_map_has_every_places_step_points_at() {
        let real = crate::headless::Real::load();
        let (world, table) = crate::headless::tutorial_world(&real);
        let places = world_places(&world, &table, 0);
        assert_ne!(places.home, Vec2::ZERO);
        assert!(places.seep.is_some(), "a Grub seep");
        assert!(places.enemy.is_some(), "the enemy's hall");
        assert!(places.heart.is_some(), "the Titan's Heart");
    }

    #[test]
    fn a_tutorial_gone_on_with_is_at_its_step_and_leaves_the_view() {
        let mut t = Tutorial::default();
        t.skip(0);
        t.skip(0);
        assert_eq!(t.left_at(), Some(2));
        let mut back = Tutorial::at_step(2).unwrap();
        assert_eq!(back.card(0), t.card(0));
        assert!(back.look(&Places::default()).is_none());
        // Nothing to go on with once it is over or dropped.
        t.drop_it();
        assert_eq!(t.left_at(), None);
        for _ in 2..STEPS.len() {
            back.skip(0);
        }
        assert_eq!(back.left_at(), None);
        assert!(Tutorial::at_step(STEPS.len() as u8).is_none());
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
