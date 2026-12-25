//! Taking command of a hero in first person (docs/46, PR A "Eyes").
//!
//! The view: the camera at the hero's own eye, the mouse grabbed for
//! looking, a crosshair and the hero's panel, and a key map where nothing
//! sends an order by accident. On top of it sit the hand controls (docs/46,
//! section 3): W A S D walk relative to the view, Shift sprints, Space
//! sidesteps, the left button strikes (hold for a heavy blow), the right
//! one guards. They become `Steer`, `Strike` and `Guard` commands in
//! [`crate::steer_input`], and the eye is kept ahead of the sim by
//! [`crate::steer_predict`]. Tab frees the mouse and brings the order bar
//! back: the hero is sent one closing `Stop` and stands on autopilot where
//! it is until you give it an order (the first walking steer, guard or blow
//! took command: it erased the hero's queue and march, and any ordinary
//! order given after releases the steering).

use std::time::Duration;

use gc_fixed::{Angle, FxVec2};
use glam::Vec2;
use winit::event::{ElementState, KeyEvent, MouseButton};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::CursorGrabMode;

use gc_platform::logln;
use gc_sim::steering::Gait;
use gc_sim::{Command, PlayerCommand, RegimentHandle, RegimentView};
use gc_ui::Rect;
use gc_ui::ui::theme;

use crate::army_wheel::{self, Release, Slice};
use crate::bound_keys::is_modifier;
use crate::camera::{FollowCamera, RideTarget, ViewTrim};
use crate::person_feel::{self, Fall, Feel, Hit, Lock, Markers, PersonSound};
use crate::person_hud::{self, Guard, Notice};
use crate::person_ranged::{self, Shots};
use crate::selection::Picked;
use crate::steer_input::{self, Button, Key};
use crate::steer_predict;
use crate::view_switch;
use crate::{Ride, Running, TICK, drawn_position, from_fx_vec, fx_to_f32, fx_vec, to_fx};

/// Radians the view turns for one raw mouse count at the standard speed.
const LOOK_PER_COUNT: f32 = 0.0022;
/// The eye's height when the hero has no model to measure.
const EYE_FALLBACK: f32 = 1.4;

/// How hard a fresh hold (stun, trap, cocoon) shakes the screen, in full
/// shakes (see `cinema::CHARGE_HIT`); Reduced screen shake silences it.
const LOCK_SHAKE: f32 = 0.25;
/// And the fall of the hero itself.
const FALL_SHAKE: f32 = 0.5;
/// Said under the crosshair while the view waits at a fallen hero's eye.
const FALLEN_LINE: &str = "Your hero has fallen: revive it at a building, then F6";
/// How far the crosshair's arms open at a confirmed hit, in UI pixels.
const CROSS_OPEN: i32 = 5;

/// What is said when first person waits for a rejoining client to catch up.
const REJOIN_NOTICE: &str = "Catching up with the match: first person comes back after.";

/// The presentation state of first person that is not the camera's, the
/// keys' or the predictor's: the feel layer, damage markers, the death fall
/// and what the hero is held by (docs/46, 4.4 and 4.5).
#[derive(Default)]
pub(crate) struct PersonFx {
    pub feel: Feel,
    pub markers: Markers,
    /// The hero's eye falling after its death, until the view lifts.
    pub fall: Option<Fall>,
    /// The hero held, as its player and unit (a regiment's handle means
    /// nothing once it is dead; the hero record outlives it).
    pub held: Option<(gc_sim::PlayerId, gc_sim::UnitId)>,
    /// The hero that fell, until it stands again (or the match ends): the
    /// hero panel shows its revive timer.
    pub fallen: Option<(gc_sim::PlayerId, gc_sim::UnitId)>,
    /// Where the eye stood last frame, to count the ground it walks.
    pub last_eye: Option<Vec2>,
    /// What holds the hero now.
    pub lock: Lock,
    /// The last aimed blow of the hero that was seen to connect (its tick).
    pub last_hit: u32,
    /// Where the eye stood when the hero fell (the view stays there).
    pub eye_target: Option<RideTarget>,
    /// The hero's own volleys (a ranged hero's reload sweep and hit tell).
    pub shots: Shots,
    /// The card of what the keys do.
    pub card: view_switch::Card,
    /// How far back the view last hung, in tiles (0: at the eye): the next
    /// hero is seen from there too.
    pub back: f32,
}

impl PersonFx {
    /// First person was entered or left: no motion carried over.
    pub fn reset_view(&mut self) {
        self.feel.reset();
        self.markers.clear();
        self.fall = None;
        self.held = None;
        self.last_eye = None;
        self.lock = Lock::Free;
        self.last_hit = 0;
        self.eye_target = None;
        self.shots.clear();
    }

    /// A new match: nothing of the last one stays, the fallen hero too.
    pub fn reset_match(&mut self) {
        self.reset_view();
        self.fallen = None;
    }
}

/// What the keys do, under the view switch, as short phrases that wrap into
/// rows. The switch has the keys that change the view.
const HINT: [&str; 10] = [
    "WASD: walk",
    "Shift: sprint",
    "Space: sidestep",
    "Click: strike (hold: heavy)",
    "Right: guard (crouch)",
    "1 and 2: abilities (click to aim)",
    "Hold Q: army wheel",
    "E: to me",
    "Wheel: nearer, farther",
    "Tab: orders",
];

/// Under the switch once the keys are put away, and in the row under them.
const KEYS_AWAY: &str = "H: show the keys";
const KEYS_SHOWN: &str = "H: hide the keys";

/// Said in the hint, on a row of its own, while a ranged hero's shot let go
/// on the move is held back (the sim refuses shots on the move).
const STAND_STILL: &str = person_ranged::STAND_OR_CROUCH;

/// The hint's phrases packed into rows no wider than `room` pixels
/// (a phrase is never split; one wider than a row gets a row of its own),
/// with `notice` first on a row of its own.
fn hint_rows(room: i32, notice: Option<&str>) -> Vec<String> {
    let mut rows: Vec<String> = notice.map(str::to_string).into_iter().collect();
    let first = rows.len();
    for phrase in HINT {
        if rows.len() == first {
            rows.push(phrase.to_string());
            continue;
        }
        match rows.last_mut() {
            Some(row) if gc_ui::draw::text_width(&format!("{row}    {phrase}"), 1) <= room => {
                row.push_str("    ");
                row.push_str(phrase);
            }
            _ => rows.push(phrase.to_string()),
        }
    }
    rows
}

/// How wide a hint row may be on a UI screen `screen_w` wide, with `pad`
/// inside the panel and a margin of 4 at each edge: no more than a couple of
/// short rows' worth, out of the way of the view.
fn hint_room(screen_w: i32, pad: i32) -> i32 {
    (screen_w - 2 * pad - 8).clamp(0, 720)
}

/// Whether a mouse event is first person's: a press with the mouse grabbed
/// (but not the left click that finishes an armed cast), or the release of a
/// press it took (`down`: left, right, middle), wherever the mouse is by
/// then: after Tab, or with an ability armed meanwhile, that release is not
/// an order, a selection or a cast of the ordinary game's.
fn button_is_persons(
    down: [bool; 3],
    grabbed: bool,
    armed: bool,
    state: ElementState,
    button: MouseButton,
) -> bool {
    let slot = match button {
        MouseButton::Left => 0,
        MouseButton::Right => 1,
        MouseButton::Middle => 2,
        _ => return false,
    };
    if state == ElementState::Released && down[slot] {
        return true;
    }
    grabbed && !(button == MouseButton::Left && armed)
}

/// How long after the window regains focus its first clicks are ignored.
const REFOCUS_GRACE: std::time::Duration = std::time::Duration::from_millis(200);

/// The click that brings the window back into focus is not the hero's: no
/// blow, guard or taking command. Nor does it say where an armed order goes.
/// After focus is gained, mouse presses (and their releases, and a release of
/// a button held from outside) are ignored until every button has been seen
/// released, or [`REFOCUS_GRACE`] has passed.
#[derive(Default, Debug)]
pub struct RefocusGuard {
    since: Option<std::time::Instant>,
    held: [bool; 3],
}

impl RefocusGuard {
    /// The window gained focus at `now`.
    pub fn gained(&mut self, now: std::time::Instant) {
        self.since = Some(now);
        self.held = [false; 3];
    }

    /// Whether this button event is the refocusing click's, to be ignored.
    pub fn swallows(
        &mut self,
        now: std::time::Instant,
        state: ElementState,
        button: MouseButton,
    ) -> bool {
        let Some(since) = self.since else {
            return false;
        };
        let slot = match button {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            MouseButton::Middle => 2,
            _ => return false,
        };
        let late = now.saturating_duration_since(since) >= REFOCUS_GRACE;
        let ignored = match state {
            ElementState::Pressed => !late,
            // The release of an ignored press, however long it was held.
            ElementState::Released => !late || self.held[slot],
        };
        self.held[slot] = ignored && state == ElementState::Pressed;
        if !self.held.contains(&true) && (late || state == ElementState::Released) {
            self.since = None;
        }
        ignored
    }
}

/// Whether first person's sends may go on a network match: not while it is
/// held for a pause, replayed after a rejoin (`catching_up` or `rejoining`,
/// when the host drops them) or standing for a dropped player (`waiting`).
fn sends_allowed(held: bool, catching_up: bool, rejoining: bool, waiting: bool) -> bool {
    !(held || catching_up || rejoining || waiting)
}

/// Whether the game still hears this key (by its default place) in first
/// person: the menu, the pause, chat, the function keys and the modifiers.
fn passes(code: KeyCode) -> bool {
    use KeyCode::*;
    is_modifier(code)
        || matches!(
            code,
            Escape
                | KeyP
                | Pause
                | Enter
                | NumpadEnter
                | F1
                | F2
                | F3
                | F4
                | F5
                | F7
                | F8
                | F9
                | F10
                | F11
                | F12
        )
}

/// Whether 1 and 2 arm the hero's abilities: not with Ctrl (or Cmd) down,
/// when they are the group-save keys.
fn arms_ability(command_down: bool) -> bool {
    !command_down
}

/// The walking key a physical key is, if it is one.
fn walking_key(code: KeyCode) -> Option<Key> {
    Some(match code {
        KeyCode::KeyW => Key::Forward,
        KeyCode::KeyS => Key::Back,
        KeyCode::KeyA => Key::Left,
        KeyCode::KeyD => Key::Right,
        KeyCode::ShiftLeft | KeyCode::ShiftRight => Key::Sprint,
        _ => return None,
    })
}

/// The digit a key is, 1 to 9, as the wheel's group pick takes it.
fn wheel_digit(code: KeyCode) -> Option<usize> {
    const DIGITS: [KeyCode; 9] = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    DIGITS.iter().position(|&d| d == code).map(|i| i + 1)
}

/// An [`Angle`] in radians, as the camera counts them.
fn radians_of(a: Angle) -> f32 {
    f32::from(a.0) / 65536.0 * std::f32::consts::TAU
}

/// A line in the middle of the screen, `top` pixels down.
fn draw_hint_at(draw: &mut gc_ui::DrawList, screen: (i32, i32), line: &str, top: i32) {
    let line = gc_ui::draw::fit(line, 1, screen.0 - 32);
    let w = gc_ui::draw::text_width(&line, 1) + 16;
    let r = gc_ui::Rect::new((screen.0 - w) / 2, top, w, gc_ui::draw::LINE_H + 8);
    draw.shadow(r, 3);
    draw.boxed(r, theme::GROUND, 2);
    draw.text_centered(r, 1, theme::INK, &line);
}

impl Running {
    /// Whether the view is at a hero's eye.
    pub fn in_person(&self) -> bool {
        self.ride
            .as_ref()
            .is_some_and(|ride| ride.camera.is_in_person())
    }

    /// The hero whose eye the view is at.
    pub(crate) fn embodied(&self) -> Option<RegimentHandle> {
        let ride = self.ride.as_ref()?;
        // A hero that has fallen is nobody's to steer: nothing is sent for
        // its corpse while the view waits at its eye.
        (ride.camera.is_in_person() && self.fx.fall.is_none()).then_some(ride.regiment)
    }

    /// F6: step into the selected hero, or step back out.
    pub fn toggle_take_command(&mut self) {
        if self.in_person() {
            self.leave_ride();
            return;
        }
        // A client that rejoined and is still replaying the match is behind
        // the world its hero lives in (and the host's cover mind has it).
        if self.person_gated() {
            return self.refuse(REJOIN_NOTICE.into());
        }
        if !self.menu.settings().hero_view {
            return self.refuse("Hero view (F6) is off: turn it on in Settings, Controls.".into());
        }
        self.director.stop();
        if !self.match_started || self.menu_open || self.showroom.is_some() || self.viewer.is_some()
        {
            return;
        }
        // `GC_TAKE_ANY_HERO` (a dev knob, like `GC_WATCH_FROM`): with nothing
        // selected F6 takes the first hero of either side, so a replay can be
        // watched from a hero's eye (a replay selects nobody of its own).
        let any = std::env::var_os("GC_TAKE_ANY_HERO")
            .and_then(|_| self.world.heroes().find_map(|hero| hero.regiment));
        let Some(h) = self.hero_selected().or(any) else {
            return self.refuse("Select your hero first, then press F6.".into());
        };
        self.enter_hero(h);
    }

    /// How high the feet of the hero `h`, who is at `at`, are drawn: in a
    /// ford, on a river's ice, or up on a deck.
    pub(crate) fn hero_feet(&self, h: RegimentHandle, at: Vec2) -> f32 {
        self.standing().base(at) + self.puppets.lift_of(h)
    }

    /// Put the view at the eye of the hero `h`.
    pub(crate) fn enter_hero(&mut self, h: RegimentHandle) {
        let Some(r) = self.world.regiments.get(h) else {
            return;
        };
        let target = self.ride_target(&r);
        let height = (self.model_height(r.unit))
            .map_or(EYE_FALLBACK, |tall| tall * self.head_of_unit(r.unit).up);
        let fov = f32::from(self.menu.settings().eye_fov);
        let mut camera = FollowCamera::in_person(target, height, fov, |p| self.ground_at(p));
        let tall = self.model_height(r.unit).unwrap_or_default();
        // (A general is drawn bigger, and any hero may become one.)
        let behind = self.head_of_unit(r.unit).behind * crate::GENERAL_SCALE * 1.03;
        camera.keep_out_of(tall * behind);
        camera.stand_at(self.hero_feet(h, target.centre));
        // As the last one was seen.
        camera.set_back(self.fx.back);
        self.ride = Some(Ride {
            regiment: h,
            camera,
        });
        self.person_free = false;
        self.person_buttons_reset();
        // Nothing held from before, and a prediction of this hero alone.
        self.steer_in.release_all();
        self.predict.reset();
        self.person_t = None;
        self.person_lead = Vec2::ZERO;
        self.fx.reset_view();
        self.fx.held = self.world.hero_of(h).map(|hero| (hero.owner, hero.unit));
        // A hero stood again is no longer the fallen one.
        self.fx.fallen = None;
    }

    /// Grab the mouse for looking while in first person with nothing else
    /// asking for it, and let it go otherwise (the menu, the chat, the
    /// guide, another window, Tab's order bar). Run every frame.
    pub fn sync_look_grab(&mut self) {
        // The mode drops while this client replays the match it rejoined.
        if self.in_person() && self.person_gated() {
            self.leave_ride();
            self.tell(REJOIN_NOTICE.into());
        }
        // Nothing is steered while the match stands still (a pause, a wait
        // for a dropped player): the mouse is let go and with it every key
        // and blow, so none fires on resume.
        let want = self.in_person()
            && !self.person_blocked()
            && !self.person_free
            && self.input.focused
            && !self.menu_open
            && self.guide.is_none()
            && self.post_game.is_none()
            && !self.chat_is_open()
            && self.match_started
            // The hero fell: the mouse is let go and the view only waits.
            && self.fx.fall.is_none();
        // The wheel goes with the grab: a pause, the menu, Tab or a lost
        // window closes it without an order.
        if !want {
            self.wheel.cancel();
        }
        if want == self.look_grabbed {
            return;
        }
        self.look_grabbed = want;
        if !want {
            // Whatever was held can no longer be let go through the window.
            self.steer_in.release_all();
        }
        if want {
            // Locked where the platform has it, else confined to the
            // window; the raw motion events are read either way.
            let grabbed = self
                .window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined));
            if let Err(e) = grabbed {
                logln!("grubcraft: the mouse could not be grabbed: {e}");
            }
            self.window.set_cursor_visible(false);
            self.input.cursor = None;
            self.hud.reset();
        } else {
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
            self.window.set_cursor_visible(true);
        }
    }

    /// Raw mouse motion, in counts: turn the view while the mouse is grabbed.
    pub fn person_look(&mut self, dx: f32, dy: f32) {
        if !self.look_grabbed {
            return;
        }
        // While the wheel is open the mouse leans on its slices and the
        // view stays where it is.
        if self.wheel.is_open() {
            self.wheel.motion(dx, dy);
            return;
        }
        let settings = self.menu.settings();
        let per_count = LOOK_PER_COUNT * settings.look_scale();
        let up = if settings.look_invert_y { dy } else { -dy };
        // A hit-stop holds the turning back for a few frames (and gives it
        // all back after).
        let (yaw, pitch) = self.fx.feel.look(dx * per_count, up * per_count);
        if let Some(ride) = &mut self.ride {
            ride.camera.look(yaw, pitch);
        }
    }

    /// The wheel while in first person: out pulls the view back into third
    /// person behind the hero, in returns to its eye.
    pub fn person_pull_back(&mut self, notches: f32) {
        if self.fx.fall.is_none()
            && let Some(ride) = &mut self.ride
        {
            ride.camera.pull_back(notches);
        }
    }

    /// A key while in first person. True when it was handled (or swallowed),
    /// so it goes no further. While the mouse is free (Tab) every key but
    /// F6 and Tab is the ordinary game's, so the hero can be given orders.
    /// While it is grabbed, the keys that are not the hero's (WASD, Space,
    /// 1 and 2) and are not the menu's, the pause (P), chat (Enter), the
    /// function keys, Shift, Ctrl, Alt and Super are swallowed.
    pub fn person_key(&mut self, event: &KeyEvent) -> bool {
        let PhysicalKey::Code(code) = event.physical_key else {
            return false;
        };
        let fresh = event.state == ElementState::Pressed && !event.repeat;
        match code {
            KeyCode::F6 => {
                if fresh {
                    self.toggle_take_command();
                }
                return true;
            }
            KeyCode::Tab => {
                if fresh {
                    self.person_free = !self.person_free;
                    self.hud.reset();
                }
                return true;
            }
            // Esc closes the wheel first, and is not the menu's then.
            KeyCode::Escape if self.wheel.is_open() => {
                if fresh {
                    self.wheel.cancel();
                }
                return true;
            }
            _ => {}
        }
        // Digits while the wheel is open pick the control group.
        if self.wheel.is_open()
            && let Some(n) = wheel_digit(code)
        {
            if fresh && self.wheel.pick_group(n) {
                self.tell(format!("Wheel: group {} (release on a slice)", n));
            }
            return true;
        }
        // Q held is the Warlord's wheel; its release (always ours while it
        // is open) gives the order. A release with the wheel shut is, as
        // ever, the ordinary game's.
        if code == KeyCode::KeyQ {
            if event.state == ElementState::Released {
                if self.wheel.is_open() {
                    self.wheel_release();
                    return true;
                }
            } else if self.look_grabbed {
                if fresh {
                    self.wheel.open();
                }
                return true;
            }
        }
        // The walking keys: let go always counts (and stays the ordinary
        // game's); pressed they walk the hero while the mouse is grabbed.
        if let Some(key) = walking_key(code) {
            let down = event.state == ElementState::Pressed && self.look_grabbed;
            if down || event.state == ElementState::Released {
                self.steer_in.key(key, down);
            }
            // Shift is a modifier the rest of the game reads too.
            if key != Key::Sprint && down {
                return true;
            }
        }
        if code == KeyCode::Space && self.look_grabbed && event.state == ElementState::Pressed {
            if fresh {
                self.steer_in.sidestep();
            }
            return true;
        }
        // A key let go is always the ordinary game's, so nothing sticks down.
        if !self.look_grabbed || event.state == ElementState::Released {
            return false;
        }
        match code {
            // The hero's two abilities, aimed with the crosshair.
            // (with Ctrl they stay the group-save keys)
            KeyCode::Digit1 | KeyCode::Digit2 if !arms_ability(self.input.command) => false,
            KeyCode::Digit1 | KeyCode::Digit2 => {
                if fresh && let Some(h) = self.embodied() {
                    self.hero_press(h, u8::from(code == KeyCode::Digit2));
                }
                true
            }
            // "To me!": the active group marches to the hero.
            KeyCode::KeyE => {
                if fresh {
                    self.call_to_me();
                }
                true
            }
            // First person and third.
            KeyCode::KeyV => {
                if fresh
                    && self.fx.fall.is_none()
                    && let Some(ride) = &mut self.ride
                {
                    ride.camera.flip();
                }
                true
            }
            KeyCode::KeyH => {
                if fresh {
                    self.fx.card.toggle();
                }
                true
            }
            // The menu, the pause and chat, the function keys (F1 help and
            // the faction powers among them) and the modifiers are as ever,
            // on whatever keys the player has them.
            _ if passes(self.bound_code(code)) => false,
            // Every other key is swallowed: no order may leave by accident.
            _ => {
                if fresh {
                    self.refuse("Orders: Tab frees the mouse. F6 goes back to the map.".into());
                }
                true
            }
        }
    }

    /// Q went up: give the order the wheel came to, if any.
    fn wheel_release(&mut self) {
        let now = self.person_clock.elapsed();
        let sending = !self.person_blocked();
        match self.wheel.release(now, sending) {
            Release::Order { slice, group } => self.army_order(slice, group, slice.label(), now),
            Release::Limited => self.refuse("One army order every half second".into()),
            Release::Idle | Release::Nothing | Release::Closed => {}
        }
    }

    /// E: "To me!", the active group marches to the hero.
    fn call_to_me(&mut self) {
        let now = self.person_clock.elapsed();
        let sending = !self.person_blocked();
        match self.wheel.permit(now, sending) {
            army_wheel::Permit::Go => self.army_order(Slice::FollowMe, None, "To me!", now),
            army_wheel::Permit::Limited => self.refuse("One army order every half second".into()),
            army_wheel::Permit::Closed => {}
        }
    }

    /// Order the active group (the digits' pick, else the control group last
    /// recalled, else each regiment of yours within 30 tiles of the hero) to
    /// do what `slice` says, through the ordinary order paths: they act on
    /// the selection, so it is the group for the length of the call and the
    /// hero is selected again after. Counts the order for the half-second
    /// limit only if something was sent.
    fn army_order(&mut self, slice: Slice, picked: Option<usize>, call: &str, now: Duration) {
        let Some(hero) = self.embodied() else {
            return;
        };
        let Some(hero_at) = self.world.regiments.position(hero).map(from_fx_vec) else {
            return;
        };
        let side = self.sandbox.side;
        // Orders only reach regiments this side commands (its own, unless
        // handed over; an ally's handed to it), and only from a hero it
        // commands: the sim drops the rest.
        let stances = self.world.stances();
        if !self
            .world
            .regiments
            .get(hero)
            .is_some_and(|r| stances.can_command(side, r.owner))
        {
            return;
        }
        let recalled = self.last_group_key.map(|(n, _)| n);
        let active = {
            let (world, prev, alpha) = (&self.world, &self.prev_positions, self.alpha);
            let mine = |h: RegimentHandle| {
                h != hero
                    && world
                        .regiments
                        .get(h)
                        .is_some_and(|r| stances.can_command(side, r.owner))
            };
            let near = || {
                let items = (world
                    .regiments
                    .iter()
                    .filter(|r| stances.can_command(side, r.owner)))
                .map(|r| (r.handle, drawn_position(prev, alpha, &r)));
                army_wheel::within(hero_at, items, army_wheel::NEAR_TILES)
            };
            army_wheel::active_group(picked, recalled, &self.control_groups, near, mine)
        };
        if active.members.is_empty() {
            let why = match active.group {
                Some(n) => format!("{call}: group {} holds no regiments", crate::army_label(n)),
                None => format!("{call}: none of your regiments within 30 tiles"),
            };
            return self.refuse(why);
        }
        // Where the crosshair points, for the two orders that need it.
        let point = (slice == Slice::AdvanceToMySight)
            .then(|| self.ground_under_cursor())
            .flatten();
        if slice == Slice::AdvanceToMySight && point.is_none() {
            return self.refuse(person_hud::order_notice(Notice::NoGround, 0));
        }
        let foe = (slice == Slice::Charge)
            .then(|| self.enemy_under_cursor())
            .flatten()
            .filter(|&h| {
                (self.world.regiments.get(h)).is_some_and(|r| stances.hostile(side, r.owner))
            });
        if slice == Slice::Charge && foe.is_none() {
            return self.refuse(person_hud::order_notice(Notice::NoEnemy, 0));
        }
        let members = active.members;
        let n = members.len();
        let before = self.human_orders.len();
        let saved = std::mem::replace(&mut self.selected, Picked::from(members.clone()));
        let order = |target: Vec2| gc_sim::formation::GroupOrder {
            target: fx_vec(target),
            facing: None,
            width: None,
            brigade: 0,
        };
        match slice {
            Slice::FollowMe => {
                self.issue_march(order(hero_at), false, false);
                if self.human_orders.len() > before {
                    self.tell(person_hud::order_notice(Notice::Follows, n));
                }
            }
            Slice::RunToMe => {
                self.issue_march(order(hero_at), false, false);
                let marched = self.human_orders.len();
                // run() says why itself when it sends nothing.
                self.run();
                if self.human_orders.len() > marched {
                    self.tell(person_hud::order_notice(Notice::Runs, n));
                }
            }
            Slice::AdvanceToMySight => {
                if let Some(p) = point {
                    self.issue_march(order(p), true, false);
                    if self.human_orders.len() > before {
                        self.tell(person_hud::order_notice(Notice::Advances, n));
                    }
                }
            }
            Slice::Charge => {
                if let Some(target) = foe {
                    self.issue_attack(target, false);
                    if self.human_orders.len() > before {
                        self.tell(person_hud::order_notice(Notice::Charges, n));
                    }
                }
            }
            Slice::HoldHere => self.toggle_hold(),
            Slice::FallBack => self.fall_back(),
            Slice::Skirmish => {
                let units = self.world.units();
                let bows: Vec<_> = (members.iter())
                    .filter(|&&h| {
                        (self.world.regiments.get(h))
                            .is_some_and(|r| units[r.unit as usize].can_skirmish())
                    })
                    .copied()
                    .collect();
                self.selected = Picked::from(bows);
                if !self.toggle_skirmish() {
                    self.refuse("Skirmish: none of them shoot".into());
                }
            }
            Slice::Brace => {
                let units = self.world.units();
                let spears: Vec<_> = (members.iter())
                    .filter(|&&h| {
                        (self.world.regiments.get(h)).is_some_and(|r| units[r.unit as usize].reach)
                    })
                    .copied()
                    .collect();
                self.selected = Picked::from(spears);
                self.toggle_brace();
            }
        }
        self.selected = saved;
        if self.human_orders.len() > before {
            self.wheel.sent(now);
        }
    }

    /// A mouse button while the mouse is grabbed: the left one strikes
    /// (hold for a heavy blow), the right one guards (a crouch for a ranged
    /// hero). (A left click that finishes an armed ability is the cast's,
    /// handled before this.) Also the release of any button whose press
    /// this took, wherever the mouse is by then (Tab, an armed cast), so
    /// that release is never an order of the ordinary game's.
    pub fn person_button(&mut self, state: ElementState, button: MouseButton) {
        let down = state == ElementState::Pressed;
        let at = self.person_clock.elapsed();
        let slot = match button {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            _ => 2,
        };
        self.person_down[slot] = down;
        if slot == 2 {
            // A middle press or release taken here is no camera pan's: a pan
            // begun before first person must not stay stuck to the cursor.
            self.input.middle_down = None;
        }
        match button {
            MouseButton::Left => self.steer_in.button(Button::Strike, down, at),
            MouseButton::Right => {
                if down && self.hud.armed.is_some() {
                    // The right button still cancels an armed ability.
                    self.hud.armed = None;
                } else {
                    self.steer_in.button(Button::Guard, down, at);
                }
            }
            _ => {}
        }
    }

    /// No button is down as far as first person knows (focus was lost, the
    /// menu or guide ate a release, the ride ended or the match restarted),
    /// and no middle-button pan is under way.
    pub(crate) fn person_buttons_reset(&mut self) {
        self.person_down = [false; 3];
        self.input.middle_down = None;
    }

    /// A mouse release that the guide or the menu swallowed: first person's
    /// own record of that button is over.
    pub(crate) fn person_release_eaten(&mut self, event: &winit::event::WindowEvent) {
        if let winit::event::WindowEvent::MouseInput {
            state: ElementState::Released,
            button,
            ..
        } = event
        {
            match button {
                MouseButton::Left => self.person_down[0] = false,
                MouseButton::Right => self.person_down[1] = false,
                MouseButton::Middle => {
                    self.person_down[2] = false;
                    self.input.middle_down = None;
                }
                _ => {}
            }
        }
    }

    /// Whether a mouse event is first person's (see [`button_is_persons`]).
    pub(crate) fn person_owns_button(&self, state: ElementState, button: MouseButton) -> bool {
        button_is_persons(
            self.person_down,
            self.look_grabbed,
            self.hud.armed.is_some(),
            state,
            button,
        )
    }

    /// Send this tick's `Steer`, `Strike` and `Guard` for the hero held.
    /// `tick` is the sender's tick (the sim's offline, the wall clock's
    /// online); the commands join the player's orders for the next turn.
    pub fn person_tick(&mut self, tick: u32) {
        let hero = self.embodied().filter(|_| self.look_grabbed);
        let yaw = self.ride.as_ref().map_or(0.0, |r| r.camera.yaw());
        let mut out = Vec::new();
        if let Some(h) = hero {
            self.predict.follow(h);
            let view = self.world.regiments.get(h);
            let ranged =
                (view.as_ref()).is_some_and(|r| self.units.stats[r.unit as usize].range.raw() > 0);
            self.steer_in.set_ranged(ranged);
            self.steer_in
                .set_contact(view.as_ref().is_some_and(|r| r.engaged));
            let settings = self.menu.settings();
            self.steer_in
                .set_toggles(settings.guard_toggle, settings.sprint_toggle);
            self.steer_in.set_locked(self.fx.lock.acts_locked());
            self.steer_in.set_moves_locked(self.fx.lock.moves_locked());
        }
        self.steer_in.pump(tick, hero, yaw, &mut out);
        // Offline a send is at the start of the tick about to be played;
        // online it is where the frame is between two played turns.
        let into_tick = if self.online.is_some() {
            self.alpha
        } else {
            0.0
        };
        let (side, now) = (self.sandbox.side, self.sim_secs(into_tick));
        let locked = self.fx.lock.moves_locked();
        let calm = self.menu.settings().reduced_shake;
        for command in out {
            match command {
                Command::Steer {
                    regiment,
                    move_heading,
                    face,
                    gait,
                    seq,
                } => {
                    let world_tick = self.world.tick_count();
                    let can_dodge = !locked
                        && self.world.steering_of(regiment).is_none_or(|rec| {
                            rec.stamina() >= 20 && rec.dodge_cooling(world_tick) == 0
                        });
                    // The sim refuses the legs while the hero is held: the
                    // model must not walk what the sim will not.
                    let walked = if locked { Gait::Stop } else { gait };
                    self.predict.sent(
                        now,
                        seq,
                        radians_of(move_heading),
                        radians_of(face),
                        walked,
                        can_dodge,
                    );
                    if gait == Gait::Dodge && can_dodge {
                        self.person_sound(PersonSound::Dodge);
                    }
                }
                Command::Strike { power, .. } => {
                    self.fx
                        .feel
                        .swing(power == gc_sim::steering::Power::Heavy, calm);
                }
                _ => {}
            }
            self.human_orders.push(PlayerCommand {
                player: side,
                command,
            });
        }
        if hero.is_none() {
            self.predict.reset();
        }
    }

    /// The turn in `pending` has been played: the highest of our own
    /// `Steer`s in it is acknowledged, so the eye stops replaying those.
    pub fn person_ack(&mut self) {
        let side = self.sandbox.side;
        let acked = self.pending.iter().rev().find_map(|pc| match pc.command {
            Command::Steer { seq, .. } if pc.player == side => Some(seq),
            _ => None,
        });
        if let Some(seq) = acked {
            // They were in it from its start.
            self.predict.ack(self.sim_secs(-1.0), seq);
        }
    }

    /// Where the first-person eye stood on the last frame, on the ground.
    pub(crate) fn take_eye(&self) -> Option<Vec2> {
        self.fx.last_eye
    }

    /// The hero has cast a jump (a dash, a burrow charge): the eye takes
    /// the next jump of the drawn hero whole, however short.
    pub(crate) fn person_blink(&mut self) {
        let now = self.sim_secs(0.0);
        self.predict.blink(now);
    }

    /// Sim time in seconds: the ticks played, and `into_tick` of the next.
    /// The predictor reads this clock, so a pause, a hold, a stalled host
    /// and the sandbox speed all freeze or scale the eye with the sim.
    fn sim_secs(&self, into_tick: f32) -> f32 {
        (self.world.tick_count() as f32 + into_tick) * TICK.as_secs_f32()
    }

    /// Whether this client may not take command yet: it is replaying the
    /// match it rejoined, and the host drops its steers until it has caught
    /// up (docs/46 section 8).
    fn person_gated(&mut self) -> bool {
        if self.online.is_none() {
            return false;
        }
        let net = self.menu.net();
        net.catching_up() || net.rejoin_progress().is_some()
    }

    /// Whether `tick`'s sends may go: not while the match is held for a
    /// pause, a catching-up player or a dropped player the host waits for
    /// (docs/46, 5.6), so no `Steer` piles up behind the stand-still.
    pub fn person_may_send(&mut self) -> bool {
        match self.online {
            Some(_) => {
                let net = self.menu.net();
                sends_allowed(
                    net.hold().is_some(),
                    net.catching_up(),
                    net.rejoin_progress().is_some(),
                    net.paused_for_player(),
                )
            }
            None => true,
        }
    }

    /// Whether the match stands still for the person (paused, or held for
    /// a pause or a missing player).
    fn person_blocked(&mut self) -> bool {
        self.paused || !self.person_may_send()
    }

    /// Where the first-person eye stands this frame: the drawn hero with
    /// the keys' steers still in flight replayed on it.
    pub(crate) fn predicted_eye(&mut self, r: &RegimentView, drawn: Vec2) -> Vec2 {
        self.predict.follow(r.handle);
        // Sim time, not the frame's: nothing moves while the sim stands still.
        let now = self.sim_secs(self.alpha);
        let dt = self.person_t.map_or(0.0, |t| (now - t).max(0.0));
        self.person_t = Some(now);
        let pace = fx_to_f32(self.units.stats[r.unit as usize].speed);
        let yaw = self.ride.as_ref().map_or(0.0, |ride| ride.camera.yaw());
        let face = steer_input::angle_of(yaw);
        let live = (self.look_grabbed && self.steer_in.walking())
            .then(|| {
                let heading = self.steer_in.heading(face)?;
                Some((radians_of(heading), yaw, self.steer_in.gait()))
            })
            .flatten();
        let guard = (self.world.steering_of(r.handle)).is_some_and(|rec| rec.guard);
        // What holds the hero (the sim's own word): the eye does not walk
        // while the sim refuses the legs, and a fresh hold shakes the view.
        let tick = self.world.tick_count();
        let lock = person_feel::lock_of(
            self.world
                .regiments
                .feedback(r.handle)
                .and_then(|f| f.waiting),
            (self.world.steering_of(r.handle)).is_some_and(|rec| rec.held(tick)),
        );
        if lock.shakes_after(self.fx.lock) {
            let at = from_fx_vec(r.position);
            self.cinema
                .blow(at, at, crate::camera::MIN_DISTANCE, LOCK_SHAKE);
        }
        self.fx.lock = lock;
        let (world, owner) = (&self.world, r.owner);
        let walkable = move |p: Vec2| {
            world
                .nav()
                .walkable(owner, FxVec2::new(to_fx(p.x), to_fx(p.y)))
        };
        let eye = self.predict.frame(&steer_predict::Frame {
            dt,
            now,
            auth: drawn,
            pace,
            contact: r.engaged,
            guard,
            locked: lock.moves_locked(),
            live,
            walkable: &walkable,
        });
        // The body drawn when the view is pulled back goes where the eye is.
        self.person_lead = eye - drawn;
        eye
    }

    /// The feel layer for a frame: the view's bob, sway, kick and sprint
    /// widening laid on the camera, the footfalls sounded, the damage
    /// markers aged. `eye` is where the eye stands this frame.
    pub(crate) fn person_feel(&mut self, dt: f32, eye: Vec2, engaged: bool) {
        let calm = self.menu.settings().reduced_shake;
        let moved = match self.fx.last_eye.replace(eye) {
            // A jump (the Ronin's dash, a snap of the predictor) is no walk.
            Some(last) if last.distance(eye) < 1.5 => last.distance(eye),
            _ => 0.0,
        };
        let sprint = self.steer_in.gait() == Gait::Sprint;
        let walking = self.look_grabbed && self.steer_in.walking() && !self.fx.lock.moves_locked();
        let frame = self
            .fx
            .feel
            .frame(dt, moved, walking && sprint && !engaged, calm);
        if let Some(ride) = &mut self.ride {
            ride.camera.set_trim(frame.trim);
            if frame.thawed != (0.0, 0.0) {
                ride.camera.look(frame.thawed.0, frame.thawed.1);
            }
        }
        self.fx.markers.step(dt);
        self.fx.card.step(dt);
        if walking {
            for _ in 0..frame.footfalls {
                self.person_sound(PersonSound::Footfall {
                    sprint: sprint && !engaged,
                });
            }
        }
    }

    /// One of the hero's own sounds, unless the mixer is closed or this
    /// client is catching up on a match it rejoined.
    pub(crate) fn person_sound(&mut self, sound: PersonSound) {
        let catching_up = self.online.is_some() && self.menu.net().catching_up();
        if let Some(sounds) = self.sounds.as_ref().filter(|_| !catching_up) {
            sounds.person(sound);
        }
    }

    /// The melee blows of the tick just played, as they matter to the hero
    /// held: its own confirmed (the crosshair opens, the view stops for a
    /// moment, a ring), those taken (a marker where they came from and a
    /// kick toward them), and those its guard turned aside (a clink).
    pub(crate) fn person_blows(&mut self) {
        let Some(h) = self.embodied() else {
            return;
        };
        if self.online.is_some() && self.menu.net().catching_up() {
            return;
        }
        let Some(at) = self.world.regiments.position(h).map(from_fx_vec) else {
            return;
        };
        self.person_volleys(h);
        let tick = self.world.tick_count();
        let guard_up = (self.world.steering_of(h))
            .is_some_and(|rec| rec.guard && !rec.crouch && rec.live(tick));
        let yaw = self.ride.as_ref().map_or(0.0, |r| r.camera.yaw());
        let calm = self.menu.settings().reduced_shake;
        let (mut landed, mut blocked) = (false, false);
        for b in self.world.blows() {
            match person_feel::read_blow(b, h, guard_up) {
                Some(Hit::Landed) => landed = true,
                Some(Hit::Took { striker }) => {
                    let from = (self.world.regiments.position(striker)).map_or(at, from_fx_vec);
                    let rel = person_feel::bearing(yaw, at, from);
                    self.fx.markers.push(rel);
                    self.fx.feel.struck(rel, calm);
                }
                Some(Hit::Blocked) => {
                    blocked = true;
                    let from = (self.world.regiments.position(b.striker)).map_or(at, from_fx_vec);
                    self.fx.markers.push(person_feel::bearing(yaw, at, from));
                }
                None => {}
            }
        }
        // One sound each per tick, however many soldiers' blows it was.
        if landed {
            self.fx.feel.landed(calm);
            self.person_sound(PersonSound::HitConfirm);
        }
        if blocked {
            self.person_sound(PersonSound::GuardClink);
        }
    }

    /// A ranged hero's volleys this tick: note which are its own (the
    /// reload sweep counts from the last), and open the crosshair when one
    /// came down and felled soldiers. Cheap for a melee hero: no volley of
    /// its is ever in the list.
    fn person_volleys(&mut self, hero: RegimentHandle) {
        use person_ranged::Landing;
        let now = self.world.tick_count();
        for v in self.world.volleys() {
            self.fx.shots.seen(v.id, v.shooter.regiment() == Some(hero));
        }
        let mut hit = false;
        for e in self.world.events() {
            if let gc_sim::events::Event::Landed { volley, lost, .. } = *e
                && self.fx.shots.landed(volley, lost) == Landing::Hit
            {
                hit = true;
            }
        }
        self.fx.shots.prune(now);
        if hit {
            self.fx.feel.shot_told();
            self.person_sound(PersonSound::HitConfirm);
        }
    }

    /// The ranged hero's numbers for the crosshair: its roster accuracy,
    /// its reload in ticks and whether it is crouched (the guard of a ranged
    /// hero is a steadying crouch). `None` for a melee hero.
    fn ranged_of(&self, hero: RegimentHandle) -> Option<(u8, u16, bool)> {
        let r = self.world.regiments.get(hero)?;
        let stats = &self.units.stats[r.unit as usize];
        if stats.range.raw() <= 0 {
            return None;
        }
        let tick = self.world.tick_count();
        let crouch = (self.world.steering_of(hero))
            .is_some_and(|rec| rec.guard && rec.crouch && rec.live(tick));
        Some((stats.accuracy, stats.reload_ticks, crouch))
    }

    /// Whether the hero held has fallen: its regiment is gone and its record
    /// says dead (so not a match that ended, or a regiment that vanished).
    pub(crate) fn hero_has_fallen(&self) -> bool {
        let Some((owner, unit)) = self.fx.held else {
            return false;
        };
        (self
            .world
            .heroes()
            .find(|h| h.owner == owner && h.unit == unit))
        .is_some_and(gc_sim::heroes::Hero::dead)
    }

    /// The hero held has died: first person ends (nothing more is sent, the
    /// keys and buttons are let go, the wheel shut) but the view stays at the
    /// eye while the body falls, and lifts away after
    /// [`person_feel::DEATH_HOLD_SECS`].
    pub(crate) fn begin_fall(&mut self) {
        // The hero is gone: there is nothing to close, so no Stop or Guard
        // goes out for it, only the keys and blows are forgotten.
        self.steer_in.reset();
        self.person_buttons_reset();
        self.wheel.cancel();
        self.predict.reset();
        self.person_t = None;
        self.person_lead = Vec2::ZERO;
        self.fx.fall = Some(Fall::new());
        self.fx.fallen = self.fx.held;
        self.fx.lock = Lock::Free;
        self.fx.markers.clear();
        // The sway and kicks end; the carry of the view is the fall's now.
        self.fx.feel.reset();
        if let Some(t) = self.fx.eye_target {
            self.cinema
                .blow(t.centre, t.centre, crate::camera::MIN_DISTANCE, FALL_SHAKE);
        }
    }

    /// A frame of the fall: the eye sinks with the body, and after the hold
    /// the view lifts to the bird's-eye camera (revive on the hero panel,
    /// then F6 again).
    pub(crate) fn update_fall(&mut self, dt: f32) {
        let Some(fall) = &mut self.fx.fall else {
            return;
        };
        let over = fall.step(dt);
        let height = self.ride.as_ref().map_or(1.4, |r| r.camera.eye_height());
        // Reduced screen shake: no sink or tip of the view at all.
        let trim: ViewTrim = if self.menu.settings().reduced_shake {
            ViewTrim::default()
        } else {
            fall.pose(height)
        };
        let target = self.fx.eye_target;
        let heightmap = &self.heightmap;
        if let (Some(ride), Some(target)) = (&mut self.ride, target) {
            ride.camera.set_trim(trim);
            ride.camera
                .update(dt, target, |p| crate::ground_of(heightmap, p));
        }
        if over || target.is_none() {
            self.leave_ride();
        }
    }

    /// The first-person screen: a crosshair, the hero's panel and a line of
    /// what the keys do.
    pub fn run_person_hud(&mut self) {
        let (screen, scale) = self.ui_screen();
        self.hud.draw.clear();
        let (cx, cy) = (screen.0 / 2, screen.1 / 2);
        let falling = self.fx.fall.is_some();
        self.draw_edges(screen);
        let cross = |draw: &mut gc_ui::DrawList, r: Rect| {
            draw.rect(Rect::new(r.x - 1, r.y - 1, r.w + 2, r.h + 2), theme::EDGE);
            draw.rect(r, theme::LINEN);
        };
        // The crosshair opens for a moment at a confirmed hit; a fallen
        // hero aims at nothing.
        let open = (self.fx.feel.crosshair_open() * CROSS_OPEN as f32).round() as i32;
        if !falling {
            // A ranged hero's crosshair carries the reload (its arms light
            // one after another) and its aim (the arms stand wider the
            // looser the shot, and a crouch draws them in).
            let ranged = self.embodied().and_then(|h| self.ranged_of(h));
            let (spread, progress) = match ranged {
                Some((accuracy, reload, crouch)) => {
                    let now = self.sim_secs(self.alpha) / TICK.as_secs_f32();
                    (
                        person_ranged::spread_px(person_ranged::aim_percent(accuracy, crouch)),
                        person_ranged::reload_progress(now, self.fx.shots.last(), reload),
                    )
                }
                None => (0, 1.0),
            };
            for (i, r) in person_ranged::arms(cx, cy, open, spread)
                .into_iter()
                .enumerate()
            {
                cross(&mut self.hud.draw, r);
                if progress < 1.0 {
                    // Still reloading: the arm greys, and lights as it fills.
                    self.hud.draw.rect(r, theme::LINE);
                    let lit = person_ranged::arm_lit(r, i, person_ranged::arm_fill(i, progress));
                    self.hud.draw.rect(lit, theme::LINEN);
                }
            }
            if let Some((accuracy, _, crouch)) = ranged {
                let text = person_ranged::aim_text(accuracy, crouch);
                let r = person_ranged::aim_rect(cx, cy, &text);
                self.hud.draw.shadow(r, 2);
                self.hud.draw.boxed(r, theme::EDGE, 2);
                let ink = if crouch { theme::WELD } else { theme::LINEN };
                self.hud.draw.text(r.x + 4, r.y + 2, 1, ink, &text);
            }
        }
        self.draw_markers(screen);
        let panel = match (self.embodied(), self.fx.fallen) {
            (Some(h), _) => crate::hud::hero_panel(&self.world, h, &self.units.names, |p| {
                crate::color_of(&self.parties, p)
            }),
            // The hero fell: its panel counts the revive down.
            (None, Some((player, unit))) if falling => {
                crate::hud::fallen_panel(&self.world, player, unit, &self.units.names, |p| {
                    crate::color_of(&self.parties, p)
                })
            }
            _ => None,
        };
        // A Siege's title stands over the hero's panel.
        let mut over = Vec::new();
        if let Some(panel) = panel {
            gc_ui::hero::draw(&mut self.hud.draw, screen.1, &panel, &mut over);
        }
        let foot = over.first().map_or(screen.1 * 88 / 100, |r| r.y - 16);
        self.titles.draw(&mut self.hud.draw, screen, foot);
        if falling {
            self.draw_alert_text(screen, FALLEN_LINE);
        }
        let pad = 8;
        let gap = 4;
        let third = (self.ride.as_ref()).is_some_and(|r| r.camera.wants_third_person());
        view_switch::draw(&mut self.hud.draw, screen.0, third);
        let notice = (self.steer_in.stand_still_hint()).then_some(STAND_STILL);
        let lines = if self.fx.card.open() {
            let mut rows = hint_rows(hint_room(screen.0, pad), notice);
            rows.push(KEYS_SHOWN.to_string());
            rows
        } else {
            (notice.into_iter().chain([KEYS_AWAY]))
                .map(str::to_string)
                .collect()
        };
        let w = lines
            .iter()
            .map(|t| gc_ui::draw::text_width(t, 1))
            .max()
            .unwrap_or(0);
        let h = gc_ui::draw::text_height(1);
        let rows = lines.len() as i32;
        let panel = Rect::new(
            (screen.0 - w) / 2 - pad,
            view_switch::TOP + view_switch::HEIGHT + 10,
            w + 2 * pad,
            rows * h + (rows - 1) * gap + pad,
        );
        self.hud.draw.shadow(panel, 3);
        self.hud.draw.boxed(panel, theme::GROUND, 2);
        for (i, text) in lines.iter().enumerate() {
            let tw = gc_ui::draw::text_width(text, 1);
            let y = panel.y + pad / 2 + i as i32 * (h + gap);
            self.hud
                .draw
                .text((screen.0 - tw) / 2, y, 1, theme::INK, text);
        }
        self.draw_first_person_banners(screen, panel.bottom() + 6);
        if let Some(h) = self.embodied() {
            // The wheel fills the middle of the screen: the marks under the
            // crosshair wait until it shuts (its order's notice follows).
            if !self.wheel.is_open() && !show_wheel_knob() {
                self.draw_breath(screen, h);
                self.draw_status(screen);
            }
            self.draw_group_strip(screen);
        }
        if show_hud_knob() {
            // Made-up readings, for a screenshot of the marks (a replay
            // cannot walk, guard or give an order).
            self.draw_breath_of(screen, 15, Guard::Up);
            self.draw_status_text(screen, &person_hud::order_notice(Notice::Follows, 3));
            let tile = |label, regiments, hp, morale| person_hud::Tile {
                label,
                regiments,
                hp,
                morale,
            };
            let tiles = [
                tile(1, 3, 0.9, 0.8),
                tile(2, 2, 0.5, 0.6),
                tile(3, 12, 0.2, 0.3),
                tile(4, 1, 1.0, 1.0),
            ];
            self.draw_tiles(screen, &tiles);
        }
        // GC_SHOW_WHEEL=1 holds the wheel open, leaning on Charge, so a
        // headless screenshot can see it (the replay cannot press Q).
        if show_wheel_knob() && !self.wheel.is_open() {
            self.wheel.open();
            self.wheel.motion(60.0, -60.0);
        }
        if self.wheel.is_open() {
            self.draw_wheel(screen);
        }
        crate::hud::upload_ui(
            &mut self.renderer,
            &mut self.ui_quads,
            &self.hud.draw,
            scale,
        );
    }

    /// The stamina bar under the crosshair, and a mark while the guard is up
    /// (a blocking guard, or a ranged hero's crouch). Nothing before the hero
    /// has been steered: the sim has no stamina for it yet.
    fn draw_breath(&mut self, screen: (i32, i32), hero: RegimentHandle) {
        let tick = self.world.tick_count();
        let Some(rec) = self.world.steering_of(hero) else {
            return;
        };
        let guard = match (rec.guard && rec.live(tick), rec.crouch) {
            (false, _) => Guard::Down,
            (true, false) => Guard::Up,
            (true, true) => Guard::Crouch,
        };
        self.draw_breath_of(screen, rec.stamina(), guard);
    }

    fn draw_breath_of(&mut self, screen: (i32, i32), stamina: u8, guard: Guard) {
        let (cx, cy) = (screen.0 / 2, screen.1 / 2);
        let bar = person_hud::stamina_rect(cx, cy);
        let low = person_hud::stamina_low(stamina);
        self.hud.draw.shadow(bar, 2);
        self.hud.draw.rect(bar, theme::EDGE);
        self.hud.draw.meter(
            bar.inset(2),
            f32::from(stamina) / 100.0,
            if low { theme::MADDER } else { theme::WELD },
            theme::LINE,
        );
        // The number as well as the colour, so the warning is not colour alone.
        let text = person_hud::stamina_text(stamina);
        let w = gc_ui::draw::text_width(&text, 1);
        let below = bar.bottom() + 1;
        let back = Rect::new(cx - w / 2 - 3, below, w + 6, gc_ui::draw::text_height(1));
        self.hud.draw.rect(back, theme::EDGE);
        self.hud.draw.text(cx - w / 2, below, 1, theme::TEXT, &text);
        if let Some(word) = guard.word() {
            let r = person_hud::guard_rect(cx, cy, word);
            self.hud.draw.shadow(r, 2);
            self.hud.draw.boxed(r, theme::EDGE, 2);
            let ww = gc_ui::draw::text_width(word, 1);
            self.hud
                .draw
                .text(r.x + (r.w - ww) / 2, r.y + 3, 1, theme::LINEN, word);
        }
    }

    /// The last thing said (what an army order came to), under the crosshair
    /// while it is fresh.
    fn draw_status(&mut self, screen: (i32, i32)) {
        // Why the hero cannot do as asked comes before anything else said.
        if let Some(line) = self.fx.lock.line() {
            return self.draw_alert_text(screen, line);
        }
        // A ranged hero's shot held back for its legs says so under the
        // crosshair, where the eye already is (the hint at the top as well).
        if self.steer_in.stand_still_hint() {
            return self.draw_alert_text(screen, STAND_STILL);
        }
        let now = self.now_ms();
        let message = (self.hud.news.refusal(now).map(str::to_string)).or_else(|| {
            let newest = self.hud.news.strips(now).pop()?;
            Some(newest.news.text.clone())
        });
        if let Some(message) = message {
            self.draw_status_text(screen, &message);
        }
    }

    /// The replay's line and what decides the match, under the hint.
    fn draw_first_person_banners(&mut self, screen: (i32, i32), mut top: i32) {
        let mut lines: Vec<String> = self.replay_line().into_iter().collect();
        let objectives = self.objectives();
        self.hear_countdown(&objectives);
        for o in self.hud.news.banners(&objectives) {
            let time = o
                .left_secs
                .map(|s| format!("  {}:{:02}", s / 60, s % 60))
                .unwrap_or_default();
            lines.push(format!("{}{time}", o.text));
        }
        for line in lines {
            draw_hint_at(&mut self.hud.draw, screen, &line, top);
            top += gc_ui::draw::LINE_H + 12;
        }
    }

    /// A warning line in the status place: red, so it is not read as a
    /// message.
    fn draw_alert_text(&mut self, screen: (i32, i32), message: &str) {
        let text = person_hud::status_text(message, screen.0);
        let r = person_hud::status_rect(screen, &text);
        self.hud.draw.shadow(r, 2);
        self.hud.draw.boxed(r, theme::MADDER, 2);
        self.hud.draw.text(r.x + 8, r.y + 4, 1, theme::LINEN, &text);
    }

    /// The screen's edge: a darkening while the hero is held or has fallen,
    /// and red at low health. Drawn first, under the rest.
    fn draw_edges(&mut self, screen: (i32, i32)) {
        let mut layers = [(0.0f32, 0.0f32, [0u8; 3]); 3];
        let mut n = 0;
        if let Some(fall) = &self.fx.fall {
            // Darker and redder as the body goes down.
            let k = (fall.seconds() / person_feel::FALL_SECS).clamp(0.0, 1.0);
            layers[n] = (0.4 + 0.5 * k, 220.0, [70, 6, 6]);
            n += 1;
        } else if let Some(h) = self.embodied() {
            if let Some((hp, max)) = self.world.health_of(h) {
                let wash = person_feel::low_hp_strength(hp, max);
                layers[n] = (wash, 190.0, [96, 8, 6]);
                n += 1;
            }
            layers[n] = (self.fx.lock.vignette(), 180.0, [12, 10, 34]);
            n += 1;
        }
        for &(strength, most, [r, g, b]) in &layers[..n] {
            let alpha = (most * strength.clamp(0.0, 1.0)).round() as u8;
            if alpha > 0 {
                let whole = Rect::new(0, 0, screen.0, screen.1);
                let depth = person_feel::edge_depth(screen);
                self.hud.draw.inner(whole, depth, [r, g, b, alpha]);
            }
        }
    }

    /// Where blows came from: a red box on the screen's ellipse in that
    /// direction, with a short pointer toward the middle, fading.
    fn draw_markers(&mut self, screen: (i32, i32)) {
        let [r, g, b, _] = theme::MADDER;
        for (rel, strength) in self.fx.markers.iter() {
            let alpha = (255.0 * strength).round() as u8;
            let box_ = person_feel::marker_rect(screen, rel);
            self.hud.draw.rect(box_, [20, 12, 6, alpha]);
            self.hud.draw.rect(box_.inset(2), [r, g, b, alpha]);
            // A pointer from the box toward the crosshair.
            let (dx, dy) = (-rel.sin() * 16.0, rel.cos() * 16.0);
            let tip = Rect::new(
                box_.x + box_.w / 2 - 3 + dx.round() as i32,
                box_.y + box_.h / 2 - 3 + dy.round() as i32,
                6,
                6,
            );
            self.hud.draw.rect(tip, [r, g, b, alpha]);
        }
    }

    fn draw_status_text(&mut self, screen: (i32, i32), message: &str) {
        let text = person_hud::status_text(message, screen.0);
        let r = person_hud::status_rect(screen, &text);
        self.hud.draw.shadow(r, 2);
        self.hud.draw.boxed(r, theme::GROUND, 2);
        self.hud.draw.text(r.x + 8, r.y + 4, 1, theme::INK, &text);
    }

    /// Up to nine control-group tiles along the foot: the key, how many
    /// regiments, and bars for health and morale. The group last recalled is
    /// outlined, as is the one the wheel's digit picked.
    fn draw_group_strip(&mut self, screen: (i32, i32)) {
        let units_alive = |h: RegimentHandle| {
            let (hp, full) = self.world.health_of(h)?;
            let r = self.world.regiments.get(h)?;
            (r.owner == self.sandbox.side).then_some((hp, full, r.morale_points))
        };
        let tiles: Vec<_> = (1..=person_hud::MAX_TILES)
            .filter_map(|n| {
                let members: Vec<_> = self.control_groups[n]
                    .iter()
                    .filter_map(|&h| units_alive(h))
                    .collect();
                person_hud::tile_of(crate::army_label(n), &members)
            })
            .collect();
        self.draw_tiles(screen, &tiles);
    }

    fn draw_tiles(&mut self, screen: (i32, i32), tiles: &[person_hud::Tile]) {
        let rects = person_hud::tile_rects(screen, tiles.len());
        let lit = self.wheel.picked().or(self.last_group_key.map(|(n, _)| n));
        for (t, r) in tiles.iter().zip(rects) {
            self.hud.draw.shadow(r, 2);
            self.hud.draw.boxed(r, theme::GROUND, 2);
            if lit == Some(t.label % 10) {
                self.hud.draw.border(r, 2, theme::WELD);
            }
            self.hud
                .draw
                .text(r.x + 2, r.y + 2, 1, theme::INK, &person_hud::tile_text(t));
            let bar = |y| Rect::new(r.x + 4, y, r.w - 8, 5);
            let y = r.y + 2 + gc_ui::draw::text_height(1) + 2;
            self.hud.draw.meter(
                bar(y),
                t.hp,
                if t.hp < 0.35 {
                    theme::MADDER
                } else {
                    theme::WODE
                },
                theme::LINE,
            );
            self.hud
                .draw
                .meter(bar(y + 7), t.morale, theme::INK_MUTED, theme::LINE);
        }
    }

    /// The wheel: its eight slices round the crosshair, the one the mouse
    /// leans on lit, a dot for the virtual cursor and the group line.
    fn draw_wheel(&mut self, screen: (i32, i32)) {
        let (cx, cy) = (screen.0 / 2, screen.1 / 2);
        let (th, lean) = (gc_ui::draw::text_height(1), self.wheel.leaning());
        for (i, slice) in army_wheel::SLICES.iter().enumerate() {
            let r = person_hud::wheel_slice_rect(screen, i, slice.label());
            let lit = lean == Some(*slice);
            self.hud.draw.shadow(r, 2);
            self.hud
                .draw
                .boxed(r, if lit { theme::WELD } else { theme::GROUND }, 2);
            self.hud.draw.text(
                r.x + person_hud::WHEEL_PAD,
                r.y + person_hud::WHEEL_PAD / 2,
                1,
                if lit { theme::EDGE } else { theme::INK },
                slice.label(),
            );
        }
        let k = self.wheel.cursor() / army_wheel::REACH;
        let (dx, dy) = (cx + (k.x * 80.0) as i32, cy + (k.y * 50.0) as i32);
        self.hud
            .draw
            .rect(Rect::new(dx - 4, dy - 4, 8, 8), theme::EDGE);
        self.hud
            .draw
            .rect(Rect::new(dx - 3, dy - 3, 6, 6), theme::MADDER);
        let line = person_hud::wheel_line(self.wheel.picked(), screen.0);
        let r = person_hud::wheel_line_rect(screen, &line);
        self.hud.draw.shadow(r, 2);
        self.hud.draw.boxed(r, theme::GROUND, 2);
        self.hud
            .draw
            .text(r.x + 8, r.y + (r.h - th) / 2, 1, theme::INK, &line);
    }
}

/// Whether GC_SHOW_HUD is set: a dev knob that draws the stamina bar, the
/// guard mark, a status line and group tiles with made-up readings.
fn show_hud_knob() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GC_SHOW_HUD").is_some_and(|v| v != "0"))
}

/// Whether GC_SHOW_WHEEL is set: a dev knob that draws the wheel open.
fn show_wheel_knob() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GC_SHOW_WHEEL").is_some_and(|v| v != "0"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_ui::settings::Settings;

    #[test]
    fn a_view_reset_keeps_the_fallen_hero_for_its_panel_and_a_new_match_clears_it() {
        let mut fx = PersonFx {
            fall: Some(Fall::new()),
            held: Some((0, 3)),
            fallen: Some((0, 3)),
            lock: Lock::Held,
            ..PersonFx::default()
        };
        fx.markers.push(1.0);
        fx.reset_view();
        assert!(fx.fall.is_none() && fx.held.is_none() && fx.lock == Lock::Free);
        assert!(fx.markers.is_empty());
        assert_eq!(fx.fallen, Some((0, 3)), "its revive timer is still shown");
        fx.reset_match();
        assert_eq!(fx.fallen, None);
    }

    /// The new first-person pieces (docs/46, 4.4 and 4.5) fit a 720p window
    /// at the standard scale and at the largest (150% with larger text).
    #[test]
    fn the_hold_lines_the_fall_line_and_the_markers_fit_at_720p() {
        for (ui_scale, larger_text) in [(100, false), (150, true)] {
            let scale = Settings {
                ui_scale,
                larger_text,
                ..Settings::default()
            }
            .effective_ui_scale();
            let screen = ((1280.0 / scale) as i32, (720.0 / scale) as i32);
            let inside = |r: Rect, what: &str| {
                assert!(
                    r.x >= 0 && r.y >= 0 && r.right() <= screen.0 && r.bottom() <= screen.1,
                    "{what}: {r:?} off a {screen:?} screen"
                );
            };
            let lines = [Lock::Held, Lock::Cocooned, Lock::GuardBroken]
                .iter()
                .filter_map(|l| l.line())
                .chain([FALLEN_LINE]);
            for line in lines {
                let text = person_hud::status_text(line, screen.0);
                // Whole at the standard scale; cut to fit only at the largest.
                if ui_scale == 100 {
                    assert_eq!(text, line);
                }
                inside(person_hud::status_rect(screen, &text), line);
            }
            for i in 0..16 {
                let rel = i as f32 / 16.0 * std::f32::consts::TAU;
                let r = person_feel::marker_rect(screen, rel);
                inside(r, "marker");
                // Never under the hero panel in the bottom-left corner.
                let panel = Rect::new(0, screen.1 - 126, person_hud::PANEL_W + 8, 126);
                assert!(r.intersect(panel).is_none(), "marker {i} on the panel");
            }
        }
    }

    #[test]
    fn the_hint_fits_at_the_largest_ui_scale_in_a_1280_window() {
        let settings = Settings {
            ui_scale: 150,
            larger_text: true,
            ..Settings::default()
        };
        let scale = settings.effective_ui_scale();
        assert!((scale - 1.875).abs() < 1e-4, "the largest scale is {scale}");
        let screen_w = (1280.0 / scale) as i32;
        let pad = 8;
        let rows = hint_rows(hint_room(screen_w, pad), None);
        for row in &rows {
            let w = gc_ui::draw::text_width(row, 1) + 2 * pad;
            assert!(w <= screen_w, "{row:?} is {w} wide in a {screen_w} screen");
        }
        // Wrapping loses nothing and splits no phrase.
        let joined = rows.join("    ");
        assert_eq!(joined, HINT.join("    "));
        assert!(rows.len() >= 2, "it does wrap here");
        // And at the standard scale it still sits in a line or two.
        assert!(hint_rows(hint_room(1280, pad), None).len() <= 2);
        // A held-back shot's notice goes first, on a row of its own, and
        // the rest still fits.
        let with = hint_rows(hint_room(screen_w, pad), Some(STAND_STILL));
        assert_eq!(with[0], STAND_STILL);
        assert_eq!(with[1..], rows[..]);
        for row in &with {
            assert!(gc_ui::draw::text_width(row, 1) + 2 * pad <= screen_w);
        }
    }

    #[test]
    fn sends_wait_for_every_kind_of_stand_still() {
        assert!(sends_allowed(false, false, false, false));
        assert!(!sends_allowed(true, false, false, false), "a pause");
        assert!(!sends_allowed(false, true, false, false), "behind");
        assert!(!sends_allowed(false, false, true, false), "rejoining");
        assert!(
            !sends_allowed(false, false, false, true),
            "waiting for a dropped player"
        );
    }

    #[test]
    fn ctrl_or_cmd_with_1_and_2_is_the_group_save_not_an_ability() {
        assert!(arms_ability(false));
        assert!(!arms_ability(true));
    }

    #[test]
    fn the_click_that_refocuses_is_ignored_with_its_release() {
        use ElementState::{Pressed, Released};
        use MouseButton::{Left, Right};
        use std::time::Instant;
        let t0 = Instant::now();
        let ms = |n| t0 + std::time::Duration::from_millis(n);
        let mut g = RefocusGuard::default();
        // Not armed: nothing is ignored.
        assert!(!g.swallows(ms(0), Pressed, Left));
        g.gained(ms(0));
        assert!(g.swallows(ms(10), Pressed, Left));
        assert!(g.swallows(ms(60), Released, Left));
        // All buttons seen released: later clicks are the hero's.
        assert!(!g.swallows(ms(80), Pressed, Left));
        // The release of an ignored press is ignored however late it comes.
        g.gained(ms(1000));
        assert!(g.swallows(ms(1010), Pressed, Right));
        assert!(g.swallows(ms(1900), Released, Right));
        assert!(!g.swallows(ms(1910), Pressed, Left));
        // One let go outside the window again is not waited for.
        g.gained(ms(3000));
        assert!(g.swallows(ms(3010), Pressed, Left));
        assert!(!g.swallows(ms(3200), Pressed, Left));
        assert!(!g.swallows(ms(3210), Released, Left));
        // A button held from outside is ignored, until the grace ends.
        g.gained(ms(4000));
        assert!(g.swallows(ms(4010), Released, Right));
        g.gained(ms(5000));
        assert!(!g.swallows(ms(5200), Released, Right));
        // Other buttons are nobody's.
        g.gained(ms(6000));
        assert!(!g.swallows(ms(6001), Pressed, MouseButton::Back));
    }

    #[test]
    fn a_release_of_a_press_first_person_took_is_its_own() {
        use ElementState::{Pressed, Released};
        use MouseButton::{Left, Right};
        let none = [false; 3];
        // Grabbed: presses are its, except a click that finishes a cast.
        assert!(button_is_persons(none, true, false, Pressed, Left));
        assert!(!button_is_persons(none, true, true, Pressed, Left));
        assert!(button_is_persons(none, true, true, Pressed, Right));
        // Left held for a heavy blow, 1 armed a cast, Left let go: the
        // release is the blow's, not the cast's.
        assert!(button_is_persons(
            [true, false, false],
            true,
            true,
            Released,
            Left
        ));
        // Tab freed the mouse with Right held: its release is swallowed.
        assert!(button_is_persons(
            [false, true, false],
            false,
            false,
            Released,
            Right
        ));
        assert!(button_is_persons(
            [true, false, false],
            false,
            false,
            Released,
            Left
        ));
        // A press the ordinary game took has its release too.
        assert!(!button_is_persons(none, false, false, Released, Left));
        assert!(!button_is_persons(none, false, false, Pressed, Right));
        // Other buttons are nobody's.
        assert!(!button_is_persons(
            none,
            true,
            false,
            Pressed,
            MouseButton::Back
        ));
    }
}
