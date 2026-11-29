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

use gc_fixed::{Angle, FxVec2};
use glam::Vec2;
use winit::event::{ElementState, KeyEvent, MouseButton};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::CursorGrabMode;

use gc_platform::logln;
use gc_sim::{Command, PlayerCommand, RegimentHandle, RegimentView};
use gc_ui::Rect;
use gc_ui::ui::theme;

use crate::camera::FollowCamera;
use crate::steer_input::{self, Button, Key};
use crate::steer_predict;
use crate::{Ride, Running, TICK, fx_to_f32, to_fx};

/// Radians the view turns for one raw mouse count at the standard speed.
const LOOK_PER_COUNT: f32 = 0.0022;
/// How high the eye sits, as a share of the model's height.
const EYE_OF_HEIGHT: f32 = 0.9;
/// The eye's height when the hero has no model to measure.
const EYE_FALLBACK: f32 = 1.4;

/// What is said when first person waits for a rejoining client to catch up.
const REJOIN_NOTICE: &str = "Catching up with the match: first person comes back after.";

/// The hint under the top edge, as short phrases that wrap into rows.
const HINT: [&str; 9] = [
    "WASD: walk",
    "Shift: sprint",
    "Space: sidestep",
    "Click: strike (hold: heavy)",
    "Right: guard (crouch)",
    "1 and 2: abilities (click to aim)",
    "Wheel: third person",
    "Tab: orders",
    "F6: leave",
];

/// Said in the hint, on a row of its own, while a ranged hero's shot let go
/// on the move is held back (the sim refuses shots on the move).
const STAND_STILL: &str = "Stand still to shoot";

/// The hint's phrases packed into rows no wider than `max_chars` letters
/// (a phrase is never split; one wider than a row gets a row of its own),
/// with `notice` first on a row of its own.
fn hint_rows(max_chars: usize, notice: Option<&str>) -> Vec<String> {
    let mut rows: Vec<String> = notice.map(str::to_string).into_iter().collect();
    let first = rows.len();
    for phrase in HINT {
        if rows.len() == first {
            rows.push(phrase.to_string());
            continue;
        }
        match rows.last_mut() {
            Some(row) if row.chars().count() + 4 + phrase.chars().count() <= max_chars => {
                row.push_str("    ");
                row.push_str(phrase);
            }
            _ => rows.push(phrase.to_string()),
        }
    }
    rows
}

/// How many letters a hint row may have on a UI screen `screen_w` wide, with
/// `pad` inside the panel and a margin of 4 at each edge.
fn hint_chars(screen_w: i32, pad: i32) -> usize {
    ((screen_w - 2 * pad - 8).max(0) / gc_ui::draw::CELL_W) as usize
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
/// blow, guard or taking command. After focus is gained, mouse presses (and
/// their releases, and a release of a button held from outside) are ignored
/// until every button has been seen released, or [`REFOCUS_GRACE`] has passed.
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
        if now.saturating_duration_since(since) >= REFOCUS_GRACE {
            self.since = None;
            return false;
        }
        match state {
            ElementState::Pressed => self.held[slot] = true,
            ElementState::Released => {
                self.held[slot] = false;
                if !self.held.iter().any(|&d| d) {
                    self.since = None;
                }
            }
        }
        true
    }
}

/// Whether first person's sends may go on a network match: not while it is
/// held for a pause, replayed after a rejoin (`catching_up` or `rejoining`,
/// when the host drops them) or standing for a dropped player (`waiting`).
fn sends_allowed(held: bool, catching_up: bool, rejoining: bool, waiting: bool) -> bool {
    !(held || catching_up || rejoining || waiting)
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

/// An [`Angle`] in radians, as the camera counts them.
fn radians_of(a: Angle) -> f32 {
    f32::from(a.0) / 65536.0 * std::f32::consts::TAU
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
        ride.camera.is_in_person().then_some(ride.regiment)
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
            return self.say(REJOIN_NOTICE.into());
        }
        if !self.menu.settings().take_command {
            return self.say("Turn on Take command (preview) in Settings first.".into());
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
            return self.say("Select your hero first, then press F6.".into());
        };
        let Some(r) = self.world.regiments.get(h) else {
            return;
        };
        let target = self.ride_target(&r);
        let height = (self.units.models.get(r.unit as usize).copied().flatten())
            .zip(self.art.as_ref())
            .map_or(EYE_FALLBACK, |(model, art)| {
                art.heights[model] * EYE_OF_HEIGHT
            });
        let fov = f32::from(self.menu.settings().eye_fov);
        let camera = FollowCamera::in_person(target, height, fov, |p| self.ground_at(p));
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
    }

    /// Grab the mouse for looking while in first person with nothing else
    /// asking for it, and let it go otherwise (the menu, the chat, the
    /// guide, another window, Tab's order bar). Run every frame.
    pub fn sync_look_grab(&mut self) {
        // The mode drops while this client replays the match it rejoined.
        if self.in_person() && self.person_gated() {
            self.leave_ride();
            self.say(REJOIN_NOTICE.into());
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
            && !self.chat_is_open()
            && self.match_started;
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
        let settings = self.menu.settings();
        let per_count = LOOK_PER_COUNT * settings.look_scale();
        let up = if settings.look_invert_y { dy } else { -dy };
        if let Some(ride) = &mut self.ride {
            ride.camera.look(dx * per_count, up * per_count);
        }
    }

    /// The wheel while in first person: out pulls the view back into third
    /// person behind the hero, in returns to its eye.
    pub fn person_pull_back(&mut self, notches: f32) {
        if let Some(ride) = &mut self.ride {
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
            _ => {}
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
            // The menu, the pause and chat, the function keys (F1 help and
            // the faction powers among them) and the modifiers are as ever.
            KeyCode::Escape
            | KeyCode::KeyP
            | KeyCode::Pause
            | KeyCode::Enter
            | KeyCode::NumpadEnter
            | KeyCode::F1
            | KeyCode::F2
            | KeyCode::F3
            | KeyCode::F4
            | KeyCode::F5
            | KeyCode::F7
            | KeyCode::F8
            | KeyCode::F9
            | KeyCode::F10
            | KeyCode::F11
            | KeyCode::F12 => false,
            KeyCode::ShiftLeft
            | KeyCode::ShiftRight
            | KeyCode::ControlLeft
            | KeyCode::ControlRight
            | KeyCode::AltLeft
            | KeyCode::AltRight
            | KeyCode::SuperLeft
            | KeyCode::SuperRight => false,
            // The hero's two abilities, aimed with the crosshair.
            // (with Ctrl they stay the group-save keys)
            KeyCode::Digit1 | KeyCode::Digit2 if !arms_ability(self.input.command) => false,
            KeyCode::Digit1 | KeyCode::Digit2 => {
                if fresh && let Some(h) = self.embodied() {
                    self.hero_press(h, u8::from(code == KeyCode::Digit2));
                }
                true
            }
            // Every other key is swallowed: no order may leave by accident.
            _ => {
                if fresh {
                    self.say("Orders: Tab frees the mouse. F6 steps out of first person.".into());
                }
                true
            }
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
        for command in out {
            if let Command::Steer {
                regiment,
                move_heading,
                face,
                gait,
                seq,
            } = command
            {
                let world_tick = self.world.tick_count();
                let can_dodge = self
                    .world
                    .steering_of(regiment)
                    .is_none_or(|rec| rec.stamina() >= 20 && rec.dodge_cooling(world_tick) == 0);
                self.predict.sent(
                    now,
                    seq,
                    radians_of(move_heading),
                    radians_of(face),
                    gait,
                    can_dodge,
                );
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

    /// A played turn is about to be simulated: the highest of our own
    /// `Steer`s in it is acknowledged, so the eye stops replaying those.
    pub fn person_ack(&mut self) {
        let side = self.sandbox.side;
        let acked = self.pending.iter().rev().find_map(|pc| match pc.command {
            Command::Steer { seq, .. } if pc.player == side => Some(seq),
            _ => None,
        });
        if let Some(seq) = acked {
            self.predict.ack(self.sim_secs(0.0), seq);
        }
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
            live,
            walkable: &walkable,
        });
        // The body drawn when the view is pulled back goes where the eye is.
        self.person_lead = eye - drawn;
        eye
    }

    /// The first-person screen: a crosshair, the hero's panel and a line of
    /// what the keys do.
    pub fn run_person_hud(&mut self) {
        let (screen, scale) = self.ui_screen();
        self.hud.draw.clear();
        let (cx, cy) = (screen.0 / 2, screen.1 / 2);
        let cross = |draw: &mut gc_ui::DrawList, r: Rect| {
            draw.rect(Rect::new(r.x - 1, r.y - 1, r.w + 2, r.h + 2), theme::INK);
            draw.rect(r, theme::LINEN);
        };
        for r in [
            Rect::new(cx - 9, cy - 1, 6, 2),
            Rect::new(cx + 4, cy - 1, 6, 2),
            Rect::new(cx - 1, cy - 9, 2, 6),
            Rect::new(cx - 1, cy + 4, 2, 6),
        ] {
            cross(&mut self.hud.draw, r);
        }
        if let Some(h) = self.embodied()
            && let Some(panel) = crate::hud::hero_panel(&self.world, h, &self.units.names, |p| {
                crate::color_of(&self.parties, p)
            })
        {
            let mut over = Vec::new();
            gc_ui::hero::draw(&mut self.hud.draw, screen.1, &panel, &mut over);
        }
        let pad = 8;
        let gap = 4;
        let notice = (self.steer_in.stand_still_hint()).then_some(STAND_STILL);
        let lines = hint_rows(hint_chars(screen.0, pad), notice);
        let w = lines
            .iter()
            .map(|t| gc_ui::draw::text_width(t, 1))
            .max()
            .unwrap_or(0);
        let h = gc_ui::draw::text_height(1);
        let rows = lines.len() as i32;
        let panel = Rect::new(
            (screen.0 - w) / 2 - pad,
            12,
            w + 2 * pad,
            rows * h + (rows - 1) * gap + pad,
        );
        self.hud.draw.shadow(panel, 3);
        self.hud.draw.boxed(panel, theme::LINEN, 2);
        for (i, text) in lines.iter().enumerate() {
            let tw = gc_ui::draw::text_width(text, 1);
            let y = panel.y + pad / 2 + i as i32 * (h + gap);
            self.hud
                .draw
                .text((screen.0 - tw) / 2, y, 1, theme::INK, text);
        }
        crate::hud::upload_ui(
            &mut self.renderer,
            &mut self.ui_quads,
            &self.hud.draw,
            scale,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_ui::settings::Settings;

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
        let rows = hint_rows(hint_chars(screen_w, pad), None);
        for row in &rows {
            let w = gc_ui::draw::text_width(row, 1) + 2 * pad;
            assert!(w <= screen_w, "{row:?} is {w} wide in a {screen_w} screen");
        }
        // Wrapping loses nothing and splits no phrase.
        let joined = rows.join("    ");
        assert_eq!(joined, HINT.join("    "));
        assert!(rows.len() >= 2, "it does wrap here");
        // And at the standard scale it still sits in a line or two.
        assert!(hint_rows(hint_chars(1280, pad), None).len() <= 2);
        // A held-back shot's notice goes first, on a row of its own, and
        // the rest still fits.
        let with = hint_rows(hint_chars(screen_w, pad), Some(STAND_STILL));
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
        // A button held from outside is ignored, then the grace ends it.
        g.gained(ms(1000));
        assert!(g.swallows(ms(1010), Pressed, Right));
        assert!(!g.swallows(ms(1000 + 200), Released, Right));
        assert!(!g.swallows(ms(1210), Pressed, Left));
        // Other buttons are nobody's.
        g.gained(ms(2000));
        assert!(!g.swallows(ms(2001), Pressed, MouseButton::Back));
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
