//! The war council on screen (docs/48-siege.md, "The war council"): the
//! buttons for the viewer's side's four great moves, aiming one, the rings
//! and countdowns of those under way, and the stones and arrows they bring
//! down. The moves are the simulation's (`gc_sim::council`); this only
//! shows them and sends `Command::Council`.

use std::ops::Range;

use gc_render::BoxInstance;
use gc_sim::council::{self, Move, STONES, UnderWay, stone_at, stone_lands};
use gc_sim::events::Event;
use gc_sim::{Command, PlayerId, Refusal, TICKS_PER_SECOND};
use gc_ui::council::{CouncilButton, Form};
use gc_ui::hud::{HudInput, SlotState};
use gc_ui::icons::Icon;
use gc_ui::news::News;
use gc_ui::ui::theme;
use glam::{Vec2, Vec3};

use crate::camp_marks::push_dashed_ring;
use crate::faction_powers::cooling_secs;
use crate::hud::Armed;
use crate::missiles::Missile;
use crate::props::{self, Prop};
use crate::siege_names::mid;
use crate::siege_ui::Beat;
use crate::{Running, buildings, color_of, field, from_fx_vec, fx_vec, spread_hash};

/// How long a stone or an arrow is seen in the air before it lands, ticks,
/// and how far off and how high it comes from, tiles.
const STONE_FLIGHT: f32 = 2.4 * TICKS_PER_SECOND as f32;
const STONE_FROM: f32 = 34.0;
const STONE_ARC: f32 = 17.0;
/// A stone is three blocks turned across one another, so it reads as a rough
/// boulder from any side: size, colour, how far each is turned and how high
/// its foot sits.
const STONE_BLOCKS: [([f32; 3], [u8; 4], f32, f32); 3] = [
    ([0.62, 0.34, 0.5], [92, 86, 78, 0], 0.0, 0.12),
    ([0.5, 0.46, 0.44], [78, 72, 66, 0], 0.8, 0.06),
    ([0.36, 0.6, 0.38], [104, 97, 88, 0], 1.7, 0.0),
];
/// How much larger than its model a stone is drawn: about as large as those
/// blocks.
const STONE_MODEL_SCALE: f32 = 1.6;
const ARROW_FLIGHT: f32 = 1.3 * TICKS_PER_SECOND as f32;
const ARROW_FROM: f32 = 26.0;
const ARROW_ARC: f32 = 8.0;
/// The arrows seen of each second's fall of a storm.
const ARROWS: usize = 40;
/// How hard a stone landing and a mine springing shake the screen.
const STONE_SHAKE: f32 = 0.22;
const MINE_SHAKE: f32 = 0.8;

/// What the viewer's side can call, in the buttons' order.
pub fn moves(attacks: bool) -> [Move; 4] {
    if attacks {
        [
            Move::Bombardment,
            Move::Mine,
            Move::FreshHost,
            Move::GreatAssault,
        ]
    } else {
        [
            Move::ArrowStorm,
            Move::Masons,
            Move::Townsfolk,
            Move::StandFast,
        ]
    }
}

pub fn name(what: Move) -> &'static str {
    match what {
        Move::Bombardment => "Bombardment",
        Move::Mine => "Dig a mine",
        Move::FreshHost => "Fresh host",
        Move::GreatAssault => "Great assault",
        Move::ArrowStorm => "Arrow storm",
        Move::Masons => "Masons",
        Move::Townsfolk => "Townsfolk",
        Move::StandFast => "Stand fast",
    }
}

fn picture(what: Move) -> Icon {
    match what {
        Move::Bombardment => Icon::Fire,
        Move::Mine => Icon::Axe,
        Move::FreshHost => Icon::Flag,
        Move::GreatAssault => Icon::Charge,
        Move::ArrowStorm => Icon::Bow,
        Move::Masons => Icon::Hammer,
        Move::Townsfolk => Icon::Spear,
        Move::StandFast => Icon::Hold,
    }
}

/// What a move does, for its button.
pub fn tip(what: Move) -> String {
    match what {
        Move::Bombardment => format!(
            "{STONES} stones fall on a circle of ground, {} seconds after you call. They break \
             walls and towers and hurt everyone there, your own men too. Great halls stand.",
            council::WARN_SECS
        ),
        Move::Mine => format!(
            "Dig under a wall. After {} seconds it falls. The defenders hear the digging: foot \
             soldiers of theirs who stand over it for {} seconds stop the mine.",
            council::MINE_SECS,
            council::COUNTERMINE_SECS
        ),
        Move::FreshHost => {
            "New regiments march in at your foremost ground, even past your supply cap.".into()
        }
        Move::GreatAssault => format!(
            "For {} seconds your side's regiments round the point can't rout and march {}% \
             faster.",
            council::RESOLVE_SECS,
            council::ASSAULT_MARCH
        ),
        Move::ArrowStorm => format!(
            "Arrows fall for {} seconds on every enemy in a circle of ground, {} seconds after \
             you call. Siege engines take {}% of the harm.",
            council::STORM_SECS,
            council::WARN_SECS,
            gc_sim::tricks::ENGINE_ARROW_PERCENT
        ),
        Move::Masons => format!(
            "For {} seconds your side's walls, gates and towers round the point are mended. \
             What has fallen stays down.",
            council::MASONS_SECS
        ),
        Move::Townsfolk => {
            "The town takes up arms: new regiments muster in the keep, even past your supply \
             cap."
                .into()
        }
        Move::StandFast => format!(
            "Your side's broken regiments round the point rally, and for {} seconds none there \
             can rout.",
            council::RESOLVE_SECS
        ),
    }
}

/// What holds a move back, or what to do while it is aimed; empty when only
/// its price stands on its button.
pub fn detail(held: Result<(), Refusal>, cooling: u32, armed: bool) -> String {
    match held {
        _ if armed => "Pick a place".into(),
        Err(Refusal::Cooling) => format!("Ready in {} s", cooling_secs(cooling)),
        Ok(()) | Err(Refusal::Price) => String::new(),
        Err(_) => "Not now".into(),
    }
}

/// Why a move can't be called, said when its button is pressed anyway.
fn held_line(what: Move, why: Refusal, cooling: u32) -> String {
    let name = name(what);
    match why {
        Refusal::Cooling => format!(
            "{name} isn't ready again yet: {} s left.",
            cooling_secs(cooling)
        ),
        Refusal::Price => {
            let (grub, marrow) = what.cost();
            format!("{name} costs {grub} Grub and {marrow} Marrow.")
        }
        _ => format!("{name} can't be called now."),
    }
}

/// The news of `what` called: `ours` when the viewer's side called it.
pub fn called_line(what: Move, ours: bool) -> &'static str {
    match (what, ours) {
        (Move::Bombardment, true) => "Your engines open fire",
        (Move::Bombardment, false) => "Stones are coming. Get clear of the ring",
        (Move::Mine, true) => "Your miners start to dig",
        (Move::Mine, false) => "Digging under the wall! Stand foot soldiers over it",
        (Move::FreshHost, true) => "A fresh host has come",
        (Move::FreshHost, false) => "The attackers bring up a fresh host",
        (Move::GreatAssault, true) => "The great assault begins",
        (Move::GreatAssault, false) => "The attackers sound the great assault",
        (Move::ArrowStorm, true) => "Your archers darken the sky",
        (Move::ArrowStorm, false) => "Arrows are coming. Get clear of the ring",
        (Move::Masons, true) => "The masons go to the walls",
        (Move::Masons, false) => "The defenders mend their walls",
        (Move::Townsfolk, true) => "The townsfolk take up arms",
        (Move::Townsfolk, false) => "The town takes up arms against you",
        (Move::StandFast, true) => "Your men stand fast",
        (Move::StandFast, false) => "The defenders stand fast",
    }
}

/// "The Old Wall and the West Farm have fallen", of places by their names.
pub(crate) fn fallen_line(names: &[&str]) -> String {
    match names {
        [] => "The outer ground has fallen".into(),
        [one] => format!("{one} has fallen"),
        [first, rest @ .., last] => {
            let mut line = (*first).to_string();
            for n in rest {
                line += &format!(", {}", mid(n));
            }
            format!("{line} and {} have fallen", mid(last))
        }
    }
}

/// A move under way, for the Siege panel: how long it has to go, and for a
/// mine how far the defenders have dug it out.
pub fn under_way_beat(u: &UnderWay, now: u32) -> Beat {
    let left = cooling_secs(u.until().saturating_sub(now));
    let value = if u.what == Move::Mine && u.dug > 0 {
        format!("{left} s, dug out {}/{}", u.dug, council::COUNTERMINE_SECS)
    } else {
        format!("{left} s")
    };
    let label = match u.what {
        Move::Mine => "Mine",
        what => name(what),
    };
    Beat::new(picture(u.what), label, value, theme::WAVER_INK)
}

/// The seconds of the storm `u` with arrows landing within `ticks`.
fn waves(u: &UnderWay, ticks: Range<f32>) -> Range<u32> {
    let first = (u.since + council::WARN_SECS * TICKS_PER_SECOND) as f32;
    let second = |t: f32| (t - first) / TICKS_PER_SECOND as f32;
    // (A wave's arrows land over the second from its start.)
    let from = (second(ticks.start) - 1.0).max(0.0) as u32;
    let to = (second(ticks.end) + 1.0).max(0.0) as u32;
    from..to.min(council::STORM_SECS)
}

/// Where arrow `k` of the storm's `wave` second lands.
fn arrow_at(u: &UnderWay, wave: u32, k: usize) -> (Vec2, f32) {
    let seed = u.since.wrapping_mul(0x9E37_79B9) ^ wave.wrapping_mul(0x85EB_CA6B);
    let turn = Vec2::from_angle(spread_hash(seed, k, 0) * std::f32::consts::PI);
    let out = ((spread_hash(seed, k, 1) + 1.0) * 0.5).sqrt() * council::BARRAGE_TILES as f32;
    // Not all in the same breath.
    let late = (spread_hash(seed, k, 2) + 1.0) * 0.5 * TICKS_PER_SECOND as f32;
    let falls = (u.since + (council::WARN_SECS + wave) * TICKS_PER_SECOND) as f32 + late;
    (from_fx_vec(u.at) + turn * out, falls)
}

impl Running {
    fn council_move(&self, slot: usize) -> Option<Move> {
        let view = self.world.siege_view()?;
        let side = self.sandbox.side;
        let plays = view.attacks(side) || view.defends(side);
        (plays && self.watching.is_none())
            .then(|| moves(view.attacks(side)).get(slot).copied())
            .flatten()
    }

    /// How many council buttons the viewer has.
    pub(crate) fn council_buttons(&self) -> usize {
        if self.council_move(0).is_some() { 4 } else { 0 }
    }

    /// Draw the council's buttons down from `at` (x, y and width), and carry out a click.
    pub(crate) fn run_council(&mut self, at: (i32, i32, i32), form: Form, input: HudInput) {
        let side = self.sandbox.side;
        let (grub, marrow) = (self.world.economy()).map_or((0, 0), |e| e.store(side));
        let now: Vec<(Move, String, String, SlotState, f32)> = (0..self.council_buttons())
            .filter_map(|k| self.council_move(k))
            .map(|m| {
                let held = self.world.may_call(side, m);
                let cooling = self.world.council_cooling(side, m);
                let armed = self.hud.armed == Some(Armed::Council(m as u8));
                let state = match held {
                    _ if armed => SlotState::Armed,
                    Ok(()) => SlotState::Ready,
                    Err(_) => SlotState::Blocked,
                };
                let whole = (m.cooldown_secs() * TICKS_PER_SECOND) as f32;
                (
                    m,
                    detail(held, cooling, armed),
                    tip(m),
                    state,
                    cooling as f32 / whole,
                )
            })
            .collect();
        let buttons: Vec<CouncilButton> = (now.iter())
            .map(|(m, detail, tip, state, resting)| {
                let price: [u32; 2] = m.cost().into();
                CouncilButton {
                    name: name(*m),
                    price,
                    short: [grub < price[0], marrow < price[1]],
                    detail,
                    tip,
                    icon: picture(*m),
                    state: *state,
                    resting: *resting,
                }
            })
            .collect();
        let clicked = (self.hud.council).frame(&mut self.hud.draw, at, form, input, &buttons);
        if let Some(slot) = clicked {
            self.council_press(slot);
        }
    }

    /// A council button pressed: aim its move, call it if it needs no
    /// aiming, or say why it can't be called. Again puts it down.
    fn council_press(&mut self, slot: usize) {
        let Some(what) = self.council_move(slot) else {
            return;
        };
        let side = self.sandbox.side;
        let armed = Armed::Council(what as u8);
        if self.hud.armed == Some(armed) {
            self.hud.armed = None;
        } else if let Err(why) = self.world.may_call(side, what) {
            let cooling = self.world.council_cooling(side, what);
            self.refuse(held_line(what, why, cooling));
        } else if what.aimed() {
            self.hud.armed = Some(armed);
        } else {
            self.orders([Command::Council {
                what: what as u8,
                at: gc_fixed::FxVec2::ZERO,
            }]);
        }
    }

    /// The move being aimed.
    fn aimed_move(&self) -> Option<Move> {
        match self.hud.armed {
            Some(Armed::Council(n)) => Move::from_u8(n),
            _ => None,
        }
    }

    /// What to click for the move being aimed.
    pub(crate) fn council_hint(&self) -> Option<String> {
        let what = self.aimed_move()?;
        let place = match what {
            Move::Mine => "pick an enemy wall near your men",
            _ => "pick a place near your men or your ground",
        };
        let name = name(what);
        Some(format!("{name}: {place} - Esc or right-click to cancel"))
    }

    /// The click after choosing a move.
    pub(crate) fn finish_council(&mut self) {
        let Some(what) = self.aimed_move() else {
            self.hud.armed = None;
            return;
        };
        let Some(at) = self.ground_under_cursor().map(fx_vec) else {
            return;
        };
        let side = self.sandbox.side;
        // It may have grown too dear while it was aimed.
        if let Err(why) = self.world.may_call(side, what) {
            self.hud.armed = None;
            let cooling = self.world.council_cooling(side, what);
            self.refuse(held_line(what, why, cooling));
            return;
        }
        if self
            .world
            .council_aim(self.sandbox.side, what, at)
            .is_none()
        {
            self.refuse(match what {
                Move::Mine => "Pick an enemy wall near your men or your ground.".into(),
                _ => "Too far from your men and your ground.".into(),
            });
            return;
        }
        self.orders([Command::Council {
            what: what as u8,
            at,
        }]);
        self.hud.armed = None;
    }

    /// Ring the ground a move being aimed would cover, and the ground of
    /// each one under way.
    pub(crate) fn push_council_marks(&mut self) {
        if let Some(what) = self.aimed_move()
            && let (Some(tiles), Some(at)) = (what.reach(), self.ground_under_cursor())
        {
            // Dim where it can't be called.
            let ok = (self.world)
                .council_aim(self.sandbox.side, what, fx_vec(at))
                .is_some();
            let glow = if ok { 170 } else { 50 };
            buildings::push_aim_ring(at, tiles as f32, glow, &mut self.instances);
        }
        let now = self.world.tick_count();
        for u in self.world.council_under_way() {
            let Some(tiles) = u.what.reach() else {
                continue;
            };
            let color = color_of(&self.parties, u.by);
            let at = from_fx_vec(u.at);
            let (dashes, size) = match u.what {
                Move::GreatAssault | Move::StandFast => (40, [0.3, 0.05, 0.9]),
                Move::Masons => (24, [0.25, 0.05, 0.6]),
                _ => (18, [0.5, 0.08, 1.0]),
            };
            push_dashed_ring(&mut self.instances, at, tiles as f32, dashes, size, color);
            // What is about to fall draws a second ring in on the point.
            let warn = council::WARN_SECS * TICKS_PER_SECOND;
            let waited = now.saturating_sub(u.since);
            let left = match u.what {
                Move::Bombardment | Move::ArrowStorm if waited < warn => {
                    1.0 - waited as f32 / warn as f32
                }
                Move::Mine => (u.until().saturating_sub(now)) as f32 / u.what.lasts() as f32,
                _ => continue,
            };
            let r = tiles as f32 * left;
            push_dashed_ring(&mut self.instances, at, r, dashes, [0.3, 0.05, 0.5], color);
        }
    }

    /// Which way stones and arrows of `by`'s fly to `at`: from where their
    /// own nearest regiments stand off it.
    fn thrown_from(&self, by: PlayerId, at: Vec2) -> Vec2 {
        (self.world.regiments.iter())
            .filter(|r| r.owner == by)
            .map(|r| from_fx_vec(r.position) - at)
            .filter(|d| d.length() > 4.0)
            .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
            .and_then(Vec2::try_normalize)
            .unwrap_or(Vec2::X)
    }

    /// The stones and arrows in the air at `now` (ticks, interpolated).
    pub(crate) fn push_council_shots(&mut self, now: f32, dt: f32) {
        for u in self.world.council_under_way() {
            let at = from_fx_vec(u.at);
            let from = || self.thrown_from(u.by, at);
            match u.what {
                Move::Bombardment => {
                    let back = from();
                    for k in 0..STONES {
                        let left = (stone_lands(u.since, k) as f32 - now) / STONE_FLIGHT;
                        if !(0.0..1.0).contains(&left) {
                            continue;
                        }
                        let to = from_fx_vec(stone_at(u.at, u.since, k));
                        let pos = to + back * STONE_FROM * left;
                        let lift = STONE_ARC * (std::f32::consts::PI * left).sin();
                        let floor = self.heightmap.drawn_height(pos.x, pos.y);
                        let high = Vec3::new(pos.x, floor + lift + 0.3, pos.y);
                        self.effects.fire_trail(high, 0.45, dt);
                        let turn = now * 0.3 + k as f32;
                        if let Some(art) = self.art.as_mut()
                            && let Some(model) = art.props.missiles[Missile::Stone as usize]
                        {
                            let prop = Prop {
                                facing: Vec2::from_angle(turn),
                                lift: lift + 0.3,
                                scale: STONE_MODEL_SCALE,
                                ..Prop::at(pos)
                            };
                            if props::put(art, model, prop, floor) {
                                continue;
                            }
                        }
                        for (size, color, round, up) in STONE_BLOCKS {
                            self.instances.push(BoxInstance {
                                pos: pos.to_array(),
                                facing: Vec2::from_angle(turn + round).to_array(),
                                size,
                                color,
                                lift: lift + up,
                            });
                        }
                    }
                }
                Move::ArrowStorm => {
                    let waves = waves(u, now..now + ARROW_FLIGHT);
                    if waves.is_empty() {
                        continue;
                    }
                    let back = from();
                    for wave in waves {
                        for k in 0..ARROWS {
                            let (to, falls) = arrow_at(u, wave, k);
                            let left = (falls - now) / ARROW_FLIGHT;
                            if !(0.0..1.0).contains(&left) {
                                continue;
                            }
                            let pos = to + back * ARROW_FROM * left;
                            let along = std::f32::consts::PI * left;
                            let lift = ARROW_ARC * along.sin();
                            if let Some(art) = self.art.as_mut()
                                && let Some(model) = art.props.arrow
                            {
                                let climb =
                                    -ARROW_ARC * std::f32::consts::PI / ARROW_FROM * along.cos();
                                let prop = Prop {
                                    facing: -back,
                                    pitch: climb.atan(),
                                    lift,
                                    ..Prop::at(pos)
                                };
                                let floor = self.heightmap.drawn_height(pos.x, pos.y);
                                if props::put(art, model, prop, floor) {
                                    continue;
                                }
                            }
                            self.instances.push(BoxInstance {
                                pos: pos.to_array(),
                                facing: (-back).to_array(),
                                size: field::ARROW_SIZE,
                                color: field::ARROW_COLOR,
                                lift,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// What the council's moves did on the tick just played: stones and
    /// arrows down, a mine sprung.
    pub(crate) fn council_lands(&mut self) {
        let now = self.world.tick_count();
        let (focus, distance) = self.view_focus();
        let hm = &self.heightmap;
        let ground = |p: Vec2| Vec3::new(p.x, hm.height_at(p.x, p.y), p.y);
        for u in self.world.council_under_way() {
            match u.what {
                Move::Bombardment => {
                    // (The world counts the tick on once it is played.)
                    for k in 0..STONES {
                        if stone_lands(u.since, k) + 1 != now {
                            continue;
                        }
                        let p = from_fx_vec(stone_at(u.at, u.since, k));
                        self.effects.blast_landed(ground(p));
                        self.cinema.blow(p, focus, distance, STONE_SHAKE);
                        if let Some(s) = &self.sounds {
                            s.stone_down(p);
                        }
                    }
                }
                Move::ArrowStorm => {
                    let tick = now as f32;
                    let waves = waves(u, tick - 2.0..tick);
                    if waves.is_empty() {
                        continue;
                    }
                    let back = self.thrown_from(u.by, from_fx_vec(u.at));
                    for wave in waves {
                        for k in 0..ARROWS {
                            let (to, falls) = arrow_at(u, wave, k);
                            if falls.ceil() as u32 + 1 != now {
                                continue;
                            }
                            let spot = ground(to);
                            self.arrows.stick(to, -back, spot.y, 0.0);
                            if k % 8 == 0 {
                                self.effects.arrows_landed(spot, 1);
                                if let Some(s) = &self.sounds {
                                    s.arrows_down(to);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        for e in self.world.events() {
            match *e {
                Event::MineSprung { at, .. } => {
                    let p = from_fx_vec(at);
                    for off in [Vec2::ZERO, Vec2::X * 1.5, Vec2::Y * 1.5, -Vec2::ONE] {
                        self.effects.blast_landed(ground(p + off));
                    }
                    self.cinema.blow(p, focus, distance, MINE_SHAKE);
                    if let Some(s) = &self.sounds {
                        s.mine_sprung(p);
                    }
                }
                Event::CouncilCalled { what, at, .. } => {
                    if let Some(s) = &self.sounds {
                        s.council_called(what, from_fx_vec(at));
                    }
                }
                _ => {}
            }
        }
    }

    /// An act's fall told: what fell ("The Old Wall has fallen"), and what
    /// it means to the viewer.
    pub(crate) fn act_fallen(&self, act: u8) -> (String, String) {
        let names = self.siege_names();
        let fell: Vec<&str> = (self.world.holdings().iter().zip(names))
            .filter(|(h, _)| h.act == act && !h.last && h.kind.is_ground())
            .map(|(_, n)| n.as_str())
            .collect();
        let title = fallen_line(&fell);
        let side = self.sandbox.side;
        let attacker = self.world.siege_view().is_some_and(|v| v.attacks(side));
        let line = if attacker {
            format!("{title}. That ground is yours for good.")
        } else {
            format!("{title}. That ground is lost for good. Fall back!")
        };
        (title, line)
    }

    /// The news of the council's moves, of acts fallen and of the clock run
    /// out with the attackers in the keep.
    pub(crate) fn council_news(&self) -> Vec<News> {
        let Some(view) = self.world.siege_view() else {
            return Vec::new();
        };
        let side = self.sandbox.side;
        let attacker = view.attacks(side);
        let told = |line: &str, at: Option<gc_fixed::FxVec2>| {
            let mut news = News::new(gc_ui::alerts::AlertKind::Siege, line.to_string());
            news.at = at.map(|p| from_fx_vec(p).to_array());
            news
        };
        (self.world.events().iter())
            .filter_map(|e| match *e {
                Event::CouncilCalled { what, by, at } => {
                    let ours = view.attacks(by) == attacker;
                    Some(told(called_line(what, ours), Some(at)))
                }
                Event::MineFoiled { at } => Some(told(
                    if attacker {
                        "The defenders broke into your mine"
                    } else {
                        "Your men broke into the mine"
                    },
                    Some(at),
                )),
                Event::MineSprung { at, fell, .. } => Some(told(
                    match (fell, attacker) {
                        (0, _) => "The mine sprang under nothing",
                        (_, true) => "The mine springs. The wall is down!",
                        (_, false) => "A mine has brought the wall down!",
                    },
                    Some(at),
                )),
                Event::ActFallen { act } => Some(told(&self.act_fallen(act).1, None)),
                Event::LastMinute => Some(told(
                    if attacker {
                        "Time is up, but you are in the keep. Hold on!"
                    } else {
                        "Time is up. Drive them from the keep and it is won!"
                    },
                    None,
                )),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_side_has_its_own_four_moves() {
        for attacks in [true, false] {
            for m in moves(attacks) {
                assert_eq!(m.attackers(), attacks, "{m:?}");
                assert!(!tip(m).is_empty());
            }
        }
    }

    #[test]
    fn a_button_says_the_price_or_what_holds_it_back() {
        assert_eq!(detail(Ok(()), 0, false), "");
        assert_eq!(detail(Err(Refusal::Price), 0, false), "");
        assert_eq!(detail(Err(Refusal::Cooling), 21, false), "Ready in 2 s");
        assert_eq!(detail(Ok(()), 0, true), "Pick a place");
    }

    #[test]
    fn an_acts_fall_names_its_places() {
        assert_eq!(fallen_line(&["The Dyke"]), "The Dyke has fallen");
        assert_eq!(
            fallen_line(&["The Dyke", "West Farm", "The Old Wall"]),
            "The Dyke, West Farm and the Old Wall have fallen"
        );
    }

    #[test]
    fn a_storms_arrows_fall_inside_its_ring_while_it_lasts() {
        let u = UnderWay {
            what: Move::ArrowStorm,
            by: 0,
            at: gc_fixed::FxVec2::from_ints(40, 40),
            since: 900,
            dug: 0,
        };
        for wave in 0..council::STORM_SECS {
            for k in 0..ARROWS {
                let (p, falls) = arrow_at(&u, wave, k);
                assert!(p.distance(Vec2::splat(40.0)) <= council::BARRAGE_TILES as f32 + 0.01);
                let warned = (u.since + council::WARN_SECS * TICKS_PER_SECOND) as f32;
                assert!((warned..=u.until() as f32).contains(&falls));
            }
        }
    }
}
