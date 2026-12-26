//! What the player does: window events, keys and the mouse, the main menu,
//! the Guide and the unit viewer.

use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use gc_audio::VoiceLine;
use gc_platform::logln;
use gc_ui::{MenuAction, Screen, UiInput};
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{Key, KeyCode, PhysicalKey};
use winit::window::WindowId;

use gc_sim::formation::GroupOrder;
use glam::Vec2;

use crate::bound_keys::is_modifier;
use crate::coach::Tutorial;
use crate::convert::{digit, mb, wheel_lines, wheel_rows};
use crate::map_keys::print_memory;
use crate::match_setup::MatchKind;
use crate::sandbox_tools::sandbox_tool;
use crate::site_ui::Loot;
use crate::startup::{App, GPU_TIMES_FROM};
use crate::{
    DOUBLE_TAP, GRID_CODES, Running, SPEEDS, SandboxPage, faction_powers, guide_data, hud, replays,
    selection, sounds, viewer,
};

/// What P leaves `paused` as offline. A replay played to its end stays
/// paused: there is nothing left to play, and the frame loop would only
/// pause it again a tick later.
fn pause_key_offline(paused: bool, replay_over: bool) -> bool {
    replay_over || !paused
}

impl ApplicationHandler for App {
    /// However the game ends, the battle being recorded is saved.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(r) = self.running.as_mut() {
            r.save_recording_now();
            r.menu.keep_letters();
            // Never quit halfway through swapping in an update.
            r.updater.shut_down();
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        if let Err(e) = self.start(event_loop) {
            gc_platform::diag::alert(&format!("Grubcraft could not start: {e}"));
            event_loop.exit();
        }
    }

    /// Raw mouse motion turns the view in first person.
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(r), DeviceEvent::MouseMotion { delta }) = (self.running.as_mut(), event) {
            r.person_look(delta.0 as f32, delta.1 as f32);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(r) = self.running.as_mut() else {
            return;
        };
        // Alt+Enter, or Ctrl+Cmd+F on a Mac, switches fullscreen anywhere.
        // (Held down, its repeats go nowhere.)
        if let WindowEvent::KeyboardInput { event: key, .. } = &event
            && key.state == ElementState::Pressed
            && let PhysicalKey::Code(code) = key.physical_key
            && ((matches!(code, KeyCode::Enter | KeyCode::NumpadEnter) && r.input.alt)
                || (code == KeyCode::KeyF && r.input.ctrl_cmd))
        {
            if !key.repeat {
                let on = !r.menu.settings().fullscreen;
                r.menu.set_fullscreen(on);
            }
            return;
        }
        if r.guide.is_some() && r.guide_event(&event) {
            r.person_release_eaten(&event);
            return;
        }
        if r.post_game.is_some() && r.post_game_event(&event) {
            r.person_release_eaten(&event);
            return;
        }
        if r.opening_event(&event) {
            return;
        }
        if r.reading_scroll() && !r.menu_open && r.war_scroll_event(&event) {
            r.person_release_eaten(&event);
            return;
        }
        if r.menu_open {
            if r.viewer_event(&event) {
                r.person_release_eaten(&event);
                return;
            }
            match &event {
                WindowEvent::MouseInput { state, button, .. } => {
                    r.person_release_eaten(&event);
                    if *button == MouseButton::Left {
                        match state {
                            ElementState::Pressed => r.ui_input.pressed = true,
                            ElementState::Released => r.ui_input.released = true,
                        }
                    }
                    return;
                }
                WindowEvent::KeyboardInput { event: key, .. } => {
                    r.menu_key(key);
                    return;
                }
                WindowEvent::MouseWheel { .. }
                | WindowEvent::PinchGesture { .. }
                | WindowEvent::RotationGesture { .. } => return,
                _ => {}
            }
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                r.renderer.resize(size.width, size.height);
                r.camera.aspect = r.renderer.aspect_ratio();
            }
            WindowEvent::Focused(f) => {
                r.input.focused = f;
                // A skipping click's release may never come.
                r.skip_release = None;
                // So are Alt (as in Alt+Tab), Shift and the rest: plates and
                // orders must not go by a key nobody holds.
                if !f {
                    r.input.alt = false;
                    r.input.shift = false;
                    r.input.command = false;
                    r.input.ctrl_cmd = false;
                }
                // Whatever was down is let go outside the window, unseen;
                // and the click that comes back in is not an order.
                r.person_buttons_reset();
                if f {
                    r.input.refocus.gained(Instant::now());
                }
                r.input.turn = [false; 2];
                r.input.arrows = [false; 4];
                r.sync_look_grab();
                r.talk.ping_press = None;
                // A button let go outside the window never reports it, so a
                // drag under way ends there, with nothing ordered.
                r.hud.release_buttons();
                r.input.clear_from = None;
                r.input.left_down = None;
            }
            WindowEvent::ModifiersChanged(m) => {
                r.input.alt = m.state().alt_key();
                r.input.shift = m.state().shift_key();
                r.input.command = m.state().control_key() || m.state().super_key();
                r.input.ctrl_cmd = m.state().control_key() && m.state().super_key();
            }
            WindowEvent::CursorLeft { .. } => {
                r.input.cursor = None;
                r.hud.release_buttons();
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let (Some(prev), Some(_)) = (r.input.cursor, r.input.middle_down) {
                    let size = r.window.inner_size();
                    let dx = (position.x - prev.x) as f32 / size.width as f32;
                    let dy = (position.y - prev.y) as f32 / size.height as f32;
                    if r.input.alt {
                        r.camera_mut().rotate(dx * 3.0);
                    } else {
                        r.drag_view(-dx, dy);
                    }
                    r.input.middle_dragged = true;
                }
                r.input.cursor = Some(position);
            }
            WindowEvent::MouseWheel { delta, .. } if r.news_wheel(delta) => {}
            // Over the bar the wheel zooms about the middle; a trackpad's
            // scroll there does not pan.
            WindowEvent::MouseWheel {
                delta: MouseScrollDelta::PixelDelta(_),
                ..
            } if r.hud_wants_mouse() => {}
            // While a building is being placed a mouse wheel turns it
            // instead; a trackpad still pans.
            WindowEvent::MouseWheel {
                delta: delta @ MouseScrollDelta::LineDelta(..),
                ..
            } if r.laying().is_some() => {
                let steps = wheel_rows(&mut r.turn_scroll, &delta);
                r.turn_building(-steps);
            }
            // In first person the wheel pulls the view out into third person.
            WindowEvent::MouseWheel { delta, .. } if r.in_person() => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y,
                    MouseScrollDelta::PixelDelta(p) => -(p.y as f32) / 40.0,
                };
                r.person_pull_back(notches);
            }
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(_, y) => r.zoom_at_pointer(0.88f32.powf(y)),
                // Trackpads send pixel deltas: two-finger scroll pans, as in
                // every Mac map app.
                MouseScrollDelta::PixelDelta(p) => {
                    let size = r.window.inner_size();
                    r.drag_view(
                        -p.x as f32 / size.width as f32,
                        p.y as f32 / size.height as f32,
                    );
                }
            },
            WindowEvent::PinchGesture { delta, .. } => {
                r.zoom_at_pointer(1.0 - delta as f32);
            }
            WindowEvent::RotationGesture { delta, .. } => {
                r.camera_mut().rotate(delta.to_radians());
            }
            WindowEvent::MouseInput { state, button, .. } => r.mouse_button(state, button),
            WindowEvent::KeyboardInput { event, .. } => {
                // The chat box takes every key while it is open, Esc
                // included (which closes it, not the menu).
                if r.chat_is_open() {
                    r.chat_key(&event);
                    return;
                }
                r.learn_letter(&event);
                // First person takes its keys ahead of the grid.
                if r.in_person() && r.person_key(&event) {
                    return;
                }
                let down = event.state == ElementState::Pressed;
                if let PhysicalKey::Code(code) = event.physical_key {
                    // The light tuning panel keeps its keys while it is open,
                    // ahead of the sandbox's tools and their refusals.
                    if down
                        && r.atmosphere.panel_open()
                        && r.light_key(code, event.repeat, r.input.shift)
                    {
                        return;
                    }
                    if down && r.tuning_shown() && r.tune_key(code) {
                        return;
                    }
                    // From here on `code` is the key the handler knows the
                    // action by, wherever the player has put it. `raw` is
                    // the key pressed, for what can't be moved.
                    let raw = code;
                    let code = r.bound_code(raw);
                    if !down {
                        r.let_go(raw);
                    }
                    let reload_key = code == KeyCode::KeyR && r.input.shift;
                    // R turns the building being placed (Shift+R the other
                    // way), ahead of the grid's R and the dev reload.
                    if raw == KeyCode::KeyR
                        && down
                        && !event.repeat
                        && !r.input.command
                        && !r.input.alt
                        && r.laying().is_some()
                    {
                        r.turn_building(if r.input.shift { -1 } else { 1 });
                        return;
                    }
                    let grid_key =
                        down && !event.repeat && !r.input.shift && !r.input.command && !r.input.alt;
                    // Tab steps through the types selected; with nothing
                    // selected it is the sandbox's next side.
                    if code == KeyCode::Tab {
                        // Alt, Ctrl or Cmd with it is the system's.
                        if down && !event.repeat && !r.input.alt && !r.input.command {
                            r.tab_key(r.input.shift);
                        }
                        return;
                    }
                    // Saved views: Shift+F2 to F5 goes, with Ctrl it saves.
                    if down
                        && !event.repeat
                        && r.input.shift
                        && !r.input.alt
                        && !r.in_person()
                        && let Some(view) = faction_powers::key_slot(raw)
                    {
                        if r.input.command {
                            r.save_view(view);
                        } else {
                            r.go_to_view(view);
                        }
                        return;
                    }
                    // The sandbox's clock keys would change this machine's
                    // game and nobody else's; its editing tools also change
                    // what a replay plays. Its other tools, the developer's
                    // among them, would be cheating in a match.
                    let clock = matches!(
                        code,
                        KeyCode::Minus
                            | KeyCode::NumpadSubtract
                            | KeyCode::Equal
                            | KeyCode::NumpadAdd
                    );
                    let tool = sandbox_tool(code, r.input.shift, r.conquest_match());
                    // In Conquest B opens the workers' build menu instead.
                    let edit_tool = matches!(
                        code,
                        KeyCode::KeyI
                            | KeyCode::KeyK
                            | KeyCode::Delete
                            | KeyCode::Backspace
                            | KeyCode::KeyT
                    ) || (code == KeyCode::KeyB && !r.conquest_match())
                        || reload_key;
                    // P carries on without a player the match is paused for.
                    if code == KeyCode::KeyP
                        && down
                        && !event.repeat
                        && r.online.is_some()
                        && r.menu.network().paused_for_player()
                    {
                        r.menu.net().carry_on();
                        return;
                    }
                    // Otherwise P pauses a network battle for everyone (and
                    // carries on), by the host's rules.
                    if matches!(code, KeyCode::KeyP | KeyCode::Pause) && r.online.is_some() {
                        if down && !event.repeat {
                            r.pause_key();
                        }
                        return;
                    }
                    // The wall tool owns B (blueprints), O (the ring), [ and ]
                    // (a bridge's or dam's width) and Enter while it is armed,
                    // ahead of the sandbox's tools and their refusals, the
                    // build menu's B and the army shape's O.
                    if grid_key && r.wall_key(raw) {
                        return;
                    }
                    let off = if r.online.is_some() && (clock || tool) {
                        Some("That sandbox tool is off in a network battle.")
                    } else if r.watching.is_some() && (edit_tool || code == KeyCode::KeyF) {
                        Some("That is off while you watch a replay.")
                    } else if r.showroom.is_some() && code == KeyCode::KeyT {
                        // The showroom shows no panel to tune in.
                        Some("The stats panel is off in the showroom.")
                    } else if tool && !r.sandbox_tools() {
                        Some("That sandbox tool is off in a match.")
                    } else {
                        None
                    };
                    if let Some(why) = off {
                        if down && !event.repeat {
                            r.refuse(why.into());
                        }
                        return;
                    }
                    // A building's card or the build menu owns the grid's keys;
                    // what it leaves goes to the battle grid below.
                    if grid_key
                        && let Some(slot) = GRID_CODES.iter().position(|&c| c == code)
                        && r.card_press(slot)
                    {
                        return;
                    }
                    if grid_key && let Some(slot) = faction_powers::key_slot(code) {
                        r.power_press(slot);
                        return;
                    }
                    match code {
                        KeyCode::ArrowUp => r.input.arrows[0] = down,
                        KeyCode::ArrowDown => r.input.arrows[1] = down,
                        KeyCode::ArrowLeft => r.input.arrows[2] = down,
                        KeyCode::ArrowRight => r.input.arrows[3] = down,
                        KeyCode::Comma => r.input.turn[0] = down && !r.input.command,
                        KeyCode::Period => r.input.turn[1] = down && !r.input.command,
                        KeyCode::Home if down => r.camera_mut().reset_rotation(),
                        // Ride with the banner. Chords with Ctrl, Cmd or Alt
                        // are the system's.
                        KeyCode::KeyY if grid_key => r.toggle_ride(),
                        KeyCode::F6 if down && !event.repeat => r.toggle_take_command(),
                        KeyCode::F7 if down && !event.repeat => r.coach_key(r.input.shift),
                        KeyCode::F8 if down && !event.repeat => r.toggle_director(),
                        KeyCode::F11 | KeyCode::Backquote if down && !event.repeat => {
                            r.overlay = !r.overlay;
                            r.refresh_overlay();
                            r.memory_timeline.print();
                            print_memory(&r.renderer);
                        }
                        KeyCode::KeyP | KeyCode::Pause if down && !event.repeat => {
                            let tick = r.world.tick_count();
                            let over = r.watching.as_ref().is_some_and(|w| w.over(tick));
                            r.paused = pause_key_offline(r.paused, over);
                            r.sandbox.dirty = true;
                        }
                        KeyCode::Minus | KeyCode::NumpadSubtract if down => {
                            r.speed = r.speed.saturating_sub(1);
                            r.sandbox.dirty = true;
                        }
                        KeyCode::Equal | KeyCode::NumpadAdd if down => {
                            r.speed = (r.speed + 1).min(SPEEDS.len() - 1);
                            r.sandbox.dirty = true;
                        }
                        KeyCode::KeyI if down && !event.repeat => r.cycle_mind(),
                        KeyCode::KeyB if down && !event.repeat && r.conquest_match() => {
                            r.set_build_menu(!r.hud.build_menu);
                        }
                        KeyCode::KeyB if down && !event.repeat => {
                            r.sandbox.placing = !r.sandbox.placing;
                            // The Place panel follows: open to pick a troop.
                            r.hud.placer = r.sandbox.placing && r.can_place();
                            r.sandbox.building_tool = false;
                            r.hud.armed = None;
                            r.sandbox.dirty = true;
                        }
                        KeyCode::KeyK if down && !event.repeat => r.toggle_building_tool(),
                        KeyCode::BracketLeft if down => r.choose_type(-1),
                        KeyCode::BracketRight if down => r.choose_type(1),
                        KeyCode::Delete | KeyCode::Backspace if down && !event.repeat => {
                            r.delete_key();
                        }
                        KeyCode::KeyT if down && !event.repeat => {
                            r.sandbox.page.toggle(SandboxPage::Tuning);
                            r.input.arrows = [false; 4];
                            r.sandbox.dirty = true;
                        }
                        // Shift+R: the dev tool; plain R is the grid's Formation.
                        KeyCode::KeyR if down && !event.repeat && reload_key => r.reload_data(),
                        // Ctrl+A: the whole army.
                        KeyCode::KeyA
                            if down
                                && !event.repeat
                                && r.input.command
                                && !r.input.alt
                                && !r.input.shift
                                && r.watching.is_none() =>
                        {
                            r.select_whole_army();
                        }
                        // The grid's keys leave Cmd/Ctrl/Alt chords to the system.
                        KeyCode::KeyQ if grid_key => r.battle_press(hud::SLOT_MOVE),
                        KeyCode::KeyW if grid_key => r.battle_press(hud::SLOT_ATTACK),
                        // A advances (attack-move); with a hero selected, A and S
                        // cast its two abilities.
                        KeyCode::KeyA if grid_key => r.battle_press(hud::SLOT_ADVANCE),
                        // F is R's twin (a hero's abilities are on A and S).
                        KeyCode::KeyR | KeyCode::KeyF if grid_key => {
                            r.battle_press(hud::SLOT_FORMATION);
                        }
                        // O opens or shuts a selected dam's spillway.
                        KeyCode::KeyO
                            if down
                                && !event.repeat
                                && !r.input.command
                                && !r.input.alt
                                && !r.input.shift
                                && r.spillway_key() => {}
                        // O picks the army's shape for group orders, Shift+O saves
                        // the selection's own.
                        KeyCode::KeyO
                            if down && !event.repeat && !r.input.command && !r.input.alt =>
                        {
                            // Shift is part of the key here, so not `grid_key`.
                            if r.input.shift {
                                r.save_army_shape();
                            } else {
                                r.cycle_army_shape();
                            }
                        }
                        KeyCode::KeyZ if grid_key => r.battle_press(hud::SLOT_BRACE),
                        KeyCode::KeyS if grid_key => r.battle_press(hud::SLOT_HOLD),
                        KeyCode::KeyD if grid_key => r.battle_press(hud::SLOT_RUN),
                        KeyCode::KeyX if grid_key => r.battle_press(hud::SLOT_TORCHES),
                        KeyCode::KeyE if grid_key => r.battle_press(hud::SLOT_BURN),
                        KeyCode::KeyV if grid_key => r.battle_press(hud::SLOT_FALL_BACK),
                        // C plants stakes in Conquest while the selection can; otherwise
                        // it stays the credits key.
                        KeyCode::KeyC
                            if grid_key && r.conquest_match() && !r.plantable().is_empty() =>
                        {
                            r.battle_press(hud::SLOT_PLANT);
                        }
                        KeyCode::Space if grid_key => r.jump_to_alert(),
                        // F1 finds an idle worker while there is one to find,
                        // and otherwise opens the Marshal's Scroll (like H).
                        KeyCode::F1 if down && !event.repeat => r.f1_key(),
                        KeyCode::F9 if down && !event.repeat => {
                            r.atmosphere.next_preset();
                            r.sandbox.dirty = true;
                        }
                        KeyCode::F12 if down && !event.repeat => {
                            r.atmosphere.next_weather();
                            r.sandbox.dirty = true;
                        }
                        KeyCode::F10 if down && !event.repeat => {
                            r.atmosphere.toggle_panel();
                            // The panel takes the arrow keys while it is open.
                            r.input.arrows = [false; 4];
                            r.sandbox.dirty = true;
                        }
                        _ if raw == KeyCode::KeyC && down && !event.repeat && r.sandbox_tools() => {
                            r.sandbox.page.turn_credits();
                            r.sandbox.dirty = true;
                        }
                        KeyCode::KeyH
                            if down && !event.repeat && r.input.shift && r.sandbox_tools() =>
                        {
                            r.hud.toggle_hero_preview();
                        }
                        KeyCode::KeyH if down && !event.repeat => r.toggle_help(),
                        KeyCode::KeyU if down && !event.repeat => {
                            // A selected wall is raised; otherwise U is the guide.
                            if !r.raise_key() {
                                r.open_guide();
                            }
                        }
                        // The match report (the post-game screen).
                        KeyCode::KeyJ if grid_key => r.post_game_key(),
                        KeyCode::KeyG if down && !event.repeat => {
                            r.show_blocked = !r.show_blocked;
                        }
                        // Seeing through the woods (Shift+V: V is Fall back).
                        KeyCode::KeyV
                            if down && !event.repeat && r.input.shift && r.sandbox_tools() =>
                        {
                            r.reveal_all = !r.reveal_all;
                            r.sandbox.dirty = true;
                        }
                        KeyCode::KeyL if down && !event.repeat => {
                            r.lens = !r.lens;
                            r.sandbox.dirty = true;
                        }
                        KeyCode::KeyM if down && !event.repeat && r.input.shift => {
                            r.hud.big_map = !r.hud.big_map;
                        }
                        KeyCode::KeyM if down && !event.repeat => {
                            if let Some(s) = &mut r.sounds {
                                s.toggle_mute();
                            }
                        }
                        KeyCode::KeyN if down && !event.repeat => {
                            if let Some(s) = &mut r.sounds {
                                s.toggle_music();
                            }
                        }
                        KeyCode::Escape if down && r.hud.close_orders() => {}
                        KeyCode::Escape if down && r.hud.news.log_open() => {
                            r.hud.news.close_log();
                        }
                        KeyCode::Escape if down && r.hud.armed.is_some() => {
                            r.hud.armed = None;
                        }
                        KeyCode::Escape if down && r.hud.big_map => r.hud.big_map = false,
                        KeyCode::Escape if down && r.parley.is_some() => r.parley = None,
                        KeyCode::Escape if down && r.hud.help_open() => r.toggle_help(),
                        KeyCode::Escape if down && r.hud.build_menu => r.set_build_menu(false),
                        // Esc first gets you out of a ride.
                        KeyCode::Escape if down && r.ride.is_some() && !r.in_person() => {
                            r.leave_ride();
                        }
                        KeyCode::Escape
                            if down
                                && (r.sandbox.placing
                                    || r.hud.placer
                                    || r.sandbox.building_tool
                                    || r.sandbox.page != SandboxPage::Panel) =>
                        {
                            r.sandbox.placing = false;
                            r.hud.placer = false;
                            r.sandbox.building_tool = false;
                            r.sandbox.page = SandboxPage::Panel;
                            r.sandbox.dirty = true;
                        }
                        KeyCode::Escape if down && !event.repeat => r.open_menu(),
                        // Enter talks to the team, Shift+Enter to everyone (the
                        // wall tool had Enter first, above).
                        KeyCode::Enter | KeyCode::NumpadEnter
                            if down
                                && !event.repeat
                                && !r.input.command
                                && !r.input.alt
                                && r.online.is_some() =>
                        {
                            r.open_chat(!r.input.shift);
                        }
                        _ if down && !event.repeat && digit(code).is_some() => {
                            r.control_group(digit(code).unwrap());
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                r.frame();
                // From the end of the frame, so that a slow frame is not
                // taken for a window nobody draws.
                r.played_at = Instant::now();
                if r.quit {
                    event_loop.exit();
                }
                match r.stats.frames {
                    1 => r.memory_timeline.mark("frame 1"),
                    2 => r.memory_timeline.mark("frame 2"),
                    10 => r.memory_timeline.mark("frame 10"),
                    120 => r.memory_timeline.mark("frame 120"),
                    // (A trial, never merged: play on with the window minimised.)
                    200 => {
                        if let Ok(how) = std::env::var("GC_NAP") {
                            if how == "awake" {
                                std::mem::forget(gc_platform::awake::Awake::hold("a trial"));
                            }
                            r.window.set_minimized(true);
                            println!("minimised, {how}");
                        }
                    }
                    _ => {}
                }
                let limit = self.opts.as_ref().and_then(|o| o.frames);
                let hidden = self.opts.as_ref().and_then(|o| o.hidden_frames);
                if let (Some(limit), Some(n)) = (limit, hidden) {
                    let from = limit.saturating_sub(n);
                    if r.stats.frames == from {
                        r.hide_window_for_check();
                    } else if r.stats.frames == from + n / 2
                        && let Some(check) = &mut r.hidden_check
                    {
                        r.renderer.wait_idle();
                        check.halfway = gc_platform::memory::process_memory().current;
                    }
                }
                // `GC_STILL_AT`: hold that frame on screen for a few seconds.
                if r.still_at == Some(r.stats.frames) {
                    r.renderer.wait_idle();
                    println!("still at frame {}", r.stats.frames);
                    std::thread::sleep(Duration::from_secs(8));
                }
                // GPU timings count from the 20th frame, past the match's
                // first uploads.
                if r.opts_gpu_times && r.stats.frames == GPU_TIMES_FROM {
                    r.renderer.reset_gpu_times();
                    r.stats.clock.clear();
                }
                if limit.is_some_and(|n| r.stats.frames >= n) {
                    // Log what the driver said about the last frame too: the
                    // smoke run fails on any GPU error in the log.
                    r.check_devices();
                    if r.opts_gpu_times {
                        r.print_gpu_times();
                    }
                    r.memory_timeline.mark("exit");
                    r.print_hidden_window_check();
                    println!("{}", r.stats_line());
                    // For scripts/smoke-run.py: the budget is for the peak.
                    if let Some(peak) = gc_platform::memory::process_memory().peak {
                        println!("peak process memory: {:.1} MB", mb(peak as usize));
                    }
                    r.memory_timeline.print();
                    print_memory(&r.renderer);
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(r) = &mut self.running {
            // Here rather than in the redraw, so a minimised window notices
            // a lost GPU or sound card too.
            r.check_devices();
            if r.quit {
                event_loop.exit();
            }
            let unseen = r.play_unseen(Instant::now());
            // The next frame waits for the later of the pause after a
            // skipped frame and Settings' frame cap (no frames nobody asked
            // for).
            let wait = (r.resume_at.into_iter().chain(r.frame_due))
                .max()
                .filter(|&at| Instant::now() < at);
            match wait {
                Some(at) => {
                    let at = unseen.map_or(at, |u| at.min(u));
                    event_loop.set_control_flow(ControlFlow::WaitUntil(at));
                }
                None => {
                    r.resume_at = None;
                    event_loop.set_control_flow(ControlFlow::Poll);
                    r.window.request_redraw();
                }
            }
        }
    }
}

impl Running {
    /// What a right click means for the selection, on the field or on a
    /// map: at the ground point `plain`, or the order a drag drew.
    pub(crate) fn right_click_order(&mut self, drag: Option<GroupOrder>, plain: Option<Vec2>) {
        // Riding, the ground point lies far behind a soldier clicked
        // on, so a body the ray passes through comes first.
        // A hamlet's garrison that is not Hostile to you is never
        // attacked by a right-click: the order is a move there.
        let body = drag
            .is_none()
            .then(|| self.body_under_cursor(false))
            .flatten()
            .filter(|&h| !self.world.spares(self.sandbox.side, h));
        // A tower picks its target; it has nothing to rally.
        if drag.is_none() && self.tower_right_click(body, plain) {
            return;
        }
        // Your own wall, with regiments that can man it selected
        // (an enemy at the click is attacked instead).
        if drag.is_none()
            && body.is_none()
            && plain.and_then(|p| self.enemy_at(p)).is_none()
            && self.man_right_click(plain)
        {
            return;
        }
        // An enemy's raised wall: the regiments that can climb it do
        // (Ctrl+right-click besieges it instead).
        if drag.is_none()
            && body.is_none()
            && plain.and_then(|p| self.enemy_at(p)).is_none()
            && self.climb_right_click()
        {
            return;
        }
        if body.is_none() && plain.is_some_and(|p| self.conquest_right_click(p)) {
            return;
        }
        let target = body
            .or_else(|| plain.and_then(|p| self.enemy_at(p)))
            .filter(|&h| !self.world.spares(self.sandbox.side, h));
        // Shift queues a move or an attack after the current orders.
        let queue = self.input.shift;
        let mut ordered = false;
        if let Some(target) = target {
            self.issue_attack(target, queue);
            ordered = true;
        } else if let Some(building) = drag
            .is_none()
            .then(|| self.enemy_building_under_cursor())
            .flatten()
        {
            self.issue_siege(building);
        } else if let Some(order) = drag.or_else(|| plain.map(hud::move_order)) {
            // Alt+right-click on the ground: in column of march.
            if drag.is_none() && self.input.alt && !queue && !self.world.deploying() {
                self.issue_column(order);
            } else {
                self.issue_march(order, false, queue);
                ordered = true;
            }
        }
        // A second right-click soon after the first: they run there.
        if ordered && !queue && !self.world.deploying() {
            let now = Instant::now();
            let again = (self.last_right.take())
                .is_some_and(|(t, who)| now - t < DOUBLE_TAP && who == self.selected.regiments());
            if again {
                self.run();
            } else {
                self.last_right = Some((now, self.selected.regiments().to_vec()));
            }
        }
    }

    fn mouse_button(&mut self, state: ElementState, button: MouseButton) {
        // The click that gave the window its focus back is not a blow, nor
        // where an armed order is to go.
        let returning = self.input.refocus.swallows(Instant::now(), state, button);
        let aimed = button == MouseButton::Left
            && self.hud.armed.is_some()
            && !self.hud_wants_mouse()
            && !self.hud.left_captured();
        if returning && (aimed || self.in_person()) {
            return;
        }
        // With the mouse grabbed for looking, a click only finishes an armed
        // cast, aimed with the crosshair.
        if self.person_owns_button(state, button) {
            self.person_button(state, button);
            return;
        }
        match (button, state) {
            (MouseButton::Middle, ElementState::Pressed) => {
                self.input.middle_down = self.input.cursor;
                self.input.middle_dragged = false;
            }
            (MouseButton::Middle, ElementState::Released) => {
                if !self.input.middle_dragged {
                    self.camera_mut().reset_rotation();
                }
                self.input.middle_down = None;
            }
            // The bar at the bottom takes its own clicks.
            // A click that starts on the bar stays the bar's until it ends.
            (MouseButton::Left, ElementState::Pressed) if self.hud_wants_mouse() => {
                self.hud.press_left();
            }
            (MouseButton::Left, ElementState::Released) if self.hud.left_captured() => {
                self.hud.release_left();
            }
            (MouseButton::Right, ElementState::Pressed) if self.hud_wants_mouse() => {
                self.hud.press_right();
            }
            (MouseButton::Right, ElementState::Released) if self.hud.right_captured() => {
                self.hud.release_right();
            }
            // Alt+left pings (a drag opens the wheel); it starts no
            // selection or order.
            (MouseButton::Left, ElementState::Pressed) if self.input.alt && self.match_started => {
                self.input.alt_left = true;
                self.begin_ping();
            }
            (MouseButton::Left, ElementState::Released) if self.input.alt_left => {
                self.input.alt_left = false;
                self.finish_ping();
            }
            (MouseButton::Left, ElementState::Pressed) => {
                self.hud.close_orders();
                // A release missed (focus lost mid-press) is not waited for.
                self.input.alt_left = false;
                self.input.left_down = self.input.cursor;
                // The wall tool: a drag from here draws a curve.
                self.begin_wall_drag();
                // Choosing ground to clear: the drag starts on the ground.
                self.input.clear_from =
                    matches!(self.hud.armed, Some(hud::Armed::Clear | hud::Armed::Fell))
                        .then(|| self.ground_under_cursor())
                        .flatten();
            }
            // Q, W or A was pressed: this click says where (or at whom).
            (MouseButton::Left, ElementState::Released)
                if self.hud.armed.is_some() && !self.hud_wants_mouse() =>
            {
                self.finish_armed_order();
                self.input.left_down = None;
            }
            (MouseButton::Left, ElementState::Released) if self.sandbox.placing => {
                self.place_regiment();
                self.input.left_down = None;
            }
            (MouseButton::Left, ElementState::Released) if self.sandbox.building_tool => {
                self.place_building();
                self.input.left_down = None;
            }
            (MouseButton::Left, ElementState::Released) => {
                let before = self.selected.structures().to_vec();
                let grain = self.grain_clicked();
                if self.input.shift {
                    self.selected.drop_structure();
                } else {
                    self.selected.clear();
                }
                self.parley = None;
                self.rob = None;
                self.company = None;
                if let Some(rect) = self.selection_box() {
                    self.hands.clicks.forget();
                    self.regiments_in_box(rect);
                    let mut boxed = std::mem::take(&mut self.boxed);
                    selection::fighters_first(&mut boxed, |h| self.is_worker(h));
                    self.boxed = boxed;
                    for i in 0..self.boxed.len() {
                        let h = self.boxed[i];
                        self.selected.add(h);
                    }
                } else {
                    // A click on one of your buildings picks it, unless one
                    // of your regiments stands right there (workers crowd
                    // round their hall); elsewhere the nearest regiment.
                    // Riding, a soldier is picked by the ray through its
                    // body, since the ground behind it is far away.
                    let side = self.sandbox.side;
                    let building = self
                        .selected
                        .regiments()
                        .is_empty()
                        .then(|| self.building_under_cursor(|o| o == side))
                        .flatten();
                    let reach = if building.is_some() { 1.5 } else { 6.0 };
                    // A click on a lost caravan's own block offers to rob
                    // it, though the regiment come to rob it stands close.
                    // So does one on the grain a hamlet asked for (see
                    // `grain_clicked`).
                    let loot = if grain {
                        Some(Loot::Grain)
                    } else {
                        self.caravan_at_cursor().map(Loot::Caravan)
                    };
                    // A click on a company's block that is not yours opens
                    // its card.
                    let company = loot.is_none().then(|| self.company_at_cursor()).flatten();
                    // So is a villager, unless it stands in among your
                    // soldiers.
                    let side_at = |h| self.world.regiments.get(h).map(|r| r.owner);
                    let free = loot.is_none() && company.is_none();
                    let villager = (building.is_none() && free)
                        .then(|| self.ground_under_cursor())
                        .flatten()
                        .and_then(|p| self.villager_at(p))
                        .filter(|_| {
                            self.regiment_containing_cursor().and_then(side_at) != Some(side)
                        });
                    let own = (free && villager.is_none())
                        .then(|| self.own_regiment_at_cursor(reach))
                        .flatten();
                    match own {
                        Some(h) => self.click_troop(h),
                        None => {
                            if building.is_none() {
                                self.hands.clicks.forget();
                            }
                            if let Some(loot) = loot {
                                self.offer(loot);
                            } else if let Some(k) = company {
                                self.open_company(k);
                            } else if let Some(b) = building {
                                self.click_building(b, before);
                            } else if let Some((k, v)) = villager {
                                self.talk_to(k, v.who);
                            } else if let Some(k) = self.hamlet_under_cursor() {
                                // Nothing of yours there: the hamlet's
                                // garrison or green opens its parley panel.
                                self.open_parley(k);
                            } else if let Some(k) = self.site_under_cursor() {
                                // A lost caravan offers to be robbed.
                                self.offer(Loot::Caravan(k));
                            }
                        }
                    }
                }
                if !self.selected.is_nothing() {
                    self.ui_sound(sounds::UiSound::Select);
                    self.voice_line(VoiceLine::Select);
                }
                self.input.left_down = None;
            }
            (MouseButton::Right, ElementState::Pressed) => {
                self.input.right_down = self.input.cursor.zip(self.ground_under_cursor());
                self.road.clear();
                self.road_preview = None;
                // While the armies deploy an order places, and a power or
                // wall being aimed takes the right button: no road then.
                let aiming = self
                    .hud
                    .armed
                    .is_some_and(hud::Armed::put_down_by_right_click);
                self.road_on = self.input.command && !aiming && !self.world.deploying();
            }
            (MouseButton::Right, ElementState::Released) => {
                // A right-click puts down a power being aimed, and orders
                // nothing; any other armed order it takes the place of.
                if self
                    .hud
                    .armed
                    .is_some_and(hud::Armed::put_down_by_right_click)
                {
                    self.hud.armed = None;
                    self.input.right_down = None;
                    return;
                }
                self.hud.armed = None;
                // A replay takes no orders, nor turns any down.
                if self.watching.is_some() {
                    self.road.clear();
                    self.input.right_down = None;
                    return;
                }
                // Ctrl+right-drag: the army goes by the road drawn.
                if self.drawing_road() {
                    self.record_road();
                    if self.road_drawn() {
                        self.issue_road(self.input.shift);
                        self.road.clear();
                        self.input.right_down = None;
                        return;
                    }
                }
                self.road.clear();
                let drag = self.drag_order();
                let plain = drag.is_none().then(|| self.ground_under_cursor()).flatten();
                self.right_click_order(drag, plain);
                self.input.right_down = None;
            }
            _ => {}
        }
        // A Clear or Fell drag ends with the button, whether or not its
        // release gave the order (one let go over the bar does not).
        if (button, state) == (MouseButton::Left, ElementState::Released) {
            self.input.clear_from = None;
        }
    }

    /// UI pixels to physical pixels: the display's scale times the player's
    /// UI scale setting, as far as the window has room for it.
    pub(crate) fn ui_scale(&self) -> f32 {
        let asked = self.window.scale_factor() as f32 * self.menu.settings().effective_ui_scale();
        gc_ui::settings::scale_for(asked, self.window.inner_size().into())
    }

    /// The wheel over the open news log scrolls it; false elsewhere.
    fn news_wheel(&mut self, delta: MouseScrollDelta) -> bool {
        if !(self.hud.news.log_open() && self.hud.news.wants(self.ui_cursor())) {
            return false;
        }
        let steps = match delta {
            MouseScrollDelta::LineDelta(_, y) => -y,
            MouseScrollDelta::PixelDelta(p) => -p.y as f32 / 30.0,
        };
        self.hud.news.scroll(steps);
        true
    }

    pub(crate) fn open_menu(&mut self) {
        if self.menu_open {
            return;
        }
        self.menu_open = true;
        // The menu takes the screen; the report can be opened again after.
        self.post_game = None;
        self.close_war_scroll();
        if !self.in_person() {
            self.leave_ride();
        }
        self.sandbox.dirty = true;
        self.menu.show(Screen::Main);
        self.menu.set_in_match(self.match_started);
        self.look_for_unfinished();
        self.menu.set_surrender(gc_ui::SurrenderItem::Hidden);
        let offer = self.surrender_offer();
        self.menu.set_surrender(offer);
        self.talk.chat_box.close();
        self.talk.ping_press = None;
        self.ui.reset();
        self.ui_input = UiInput::default();
        // Drop any half-made drag so it doesn't fire when the menu closes.
        self.input.left_down = None;
        self.input.right_down = None;
        self.input.middle_down = None;
        self.hud.reset();
    }

    fn menu_key(&mut self, key: &winit::event::KeyEvent) {
        if key.state != ElementState::Pressed {
            return;
        }
        self.learn_letter(key);
        // The Controls page is waiting for a key: Esc is its way out, and
        // nothing is typed.
        if self.menu.capturing_key() {
            if let PhysicalKey::Code(code) = key.physical_key
                && !key.repeat
                && !is_modifier(code)
            {
                if code == KeyCode::Escape {
                    self.ui_input.escape = true;
                } else {
                    self.ui_input.key = Some(gc_ui::keys::known(&format!("{code:?}")));
                }
            }
            return;
        }
        if !self.input.command
            && let Some(text) = &key.text
        {
            self.ui_input
                .typed
                .extend(text.chars().filter(|&c| gc_ui::draw::typable(c)));
        }
        // Paste (Cmd+V on a Mac, Ctrl+V elsewhere, by the key's letter so
        // any layout works) types the clipboard's first line into the
        // focused box: a join code, an address. The box keeps only what it
        // can show.
        if self.input.command
            && !key.repeat
            && matches!(&key.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("v"))
        {
            if let Some(text) = gc_platform::clipboard::get()
                && let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty())
            {
                self.ui_input.typed.push_str(line);
            }
            return;
        }
        match key.physical_key {
            PhysicalKey::Code(KeyCode::Backspace) => self.ui_input.backspace = true,
            PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter) => self.ui_input.enter = true,
            PhysicalKey::Code(KeyCode::Escape) if !key.repeat => self.ui_input.escape = true,
            _ => {}
        }
    }

    /// Draw this frame's menu and carry out what it asks for.
    pub(crate) fn run_menu(&mut self) {
        let (screen, scale) = self.ui_screen();
        let mut input = std::mem::take(&mut self.ui_input);
        input.mouse = self.ui_cursor();
        if let Some(listing) = &self.replay_list {
            let arrived = match listing.try_recv() {
                Ok(list) => Some(list),
                // The thread never started or died (the log says which).
                Err(mpsc::TryRecvError::Disconnected) => {
                    logln!("grubcraft: the replay list did not arrive");
                    Some(Vec::new())
                }
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(list) = arrived {
                self.menu.set_replays(list);
                self.replay_list = None;
            }
        }
        self.ui.begin_frame(input, screen);
        if let Some(viewer) = &mut self.viewer {
            // The viewer's panels stand in for the menu while it is open.
            let escape = self.ui.input.escape;
            let leave =
                viewer.panel.frame(&mut self.ui, escape) == gc_ui::viewer::ViewerAction::Back;
            self.ui.end_frame();
            hud::upload_ui(&mut self.renderer, &mut self.ui_quads, &self.ui.draw, scale);
            if leave {
                self.close_viewer();
            }
            return;
        }
        self.updater.check_if_due();
        self.menu.set_update(self.updater.note());
        self.offer_unfinished();
        let action = self.menu.frame(&mut self.ui);
        self.map_previews.poll(&mut self.menu);
        self.ui.end_frame();
        hud::upload_ui(&mut self.renderer, &mut self.ui_quads, &self.ui.draw, scale);
        match action {
            MenuAction::None => {}
            MenuAction::SettingsChanged => {
                self.repaint_parties();
                let s = self.menu.settings();
                if let Some(sounds) = &mut self.sounds {
                    sounds.set_volumes(sounds::Volumes::of_settings(s));
                }
            }
            MenuAction::Resume => self.close_menu(),
            MenuAction::Continue { path, online } => self.continue_match(path, online),
            MenuAction::Surrender => self.surrender_now(),
            MenuAction::Quit => self.quit = true,
            MenuAction::Update => self.updater.install(),
            MenuAction::RestartForUpdate => self.quit = self.updater.restart(),
            MenuAction::StartSandbox => self.start_match(MatchKind::Sandbox { roster: false }),
            MenuAction::OpenViewer => self.open_viewer("start"),
            MenuAction::OpenGuide => self.open_guide(),
            MenuAction::Copy(text) => {
                let ok = gc_platform::clipboard::set(&text);
                if !ok {
                    logln!("grubcraft: could not copy to the clipboard");
                }
                self.menu.copied(ok);
            }
            MenuAction::ListReplays => {
                // A replay being saved now belongs in the list.
                self.save_recording_now();
                self.menu.replays_loading();
                // One read at a time: asking again waits for the one under way.
                if self.replay_list.is_none() {
                    self.replay_list = Some(replays::list_in_background(
                        replays::folder(),
                        self.unit_types(),
                        self.capacities,
                        self.data_hash,
                        self.menu.settings().colorblind_palette,
                    ));
                }
            }
            MenuAction::WatchReplay(path) => match gc_replay::Replay::load(&path) {
                Ok(r) => match self.cannot_show(&r) {
                    None => {
                        logln!("grubcraft: watching {}", path.display());
                        self.start_match(MatchKind::Replay {
                            replay: Arc::new(r),
                            from: None,
                        });
                    }
                    Some(why) => self.menu.tell(why),
                },
                Err(e) => self.menu.tell(format!("Can't open that replay: {e}")),
            },
            MenuAction::StartMatch(setup) => {
                logln!(
                    "grubcraft: starting {} on {} with {} players",
                    setup.settings.mode.name(),
                    setup.settings.map_name(),
                    setup.players.len()
                );
                let conquest = setup.settings.mode.has_buildings();
                self.start_match_then(
                    MatchKind::Battle(setup),
                    if conquest {
                        |r| r.coach_new_match(None, true)
                    } else {
                        |r| r.coach_new_match(None, false)
                    },
                );
            }
            MenuAction::StartTutorial(setup) => {
                logln!("grubcraft: starting the First Harvest tutorial");
                self.start_match_then(MatchKind::Battle(setup), |r| {
                    r.coach_new_match(Some(Tutorial::default()), false);
                });
            }
        }
    }

    /// Open the unit viewer over the menu, on the unit called `unit` (or the
    /// first one with a model, for "start").
    pub(crate) fn open_viewer(&mut self, unit: &str) {
        let Some(entries) = self.viewer_entries.clone() else {
            self.menu
                .tell("The unit viewer needs the 3D models, which did not load.".into());
            return;
        };
        self.leave_ride();
        let heightmap = &self.heightmap;
        let mut viewer = viewer::Viewer::new(
            entries,
            heightmap.tiles as f32,
            |p| heightmap.height_at(p.x, p.y),
            &self.camera,
        );
        if !unit.eq_ignore_ascii_case("start") && !viewer.panel.select_named(unit) {
            logln!("grubcraft: --viewer: no unit named {unit:?}; showing the first");
        }
        self.viewer = Some(viewer);
        // Nothing of the battlefield view carries over.
        self.commander = false;
        self.reset_ui_input();
    }

    /// Open the Guide over whatever is on screen.
    pub(crate) fn open_guide(&mut self) {
        if self.guide.is_none() {
            let mut guide = gc_ui::guide::Guide::new(guide_data::load());
            // New players start with the short illustrated page.
            guide.select_tab(gc_ui::guide::GuideTab::QuickStart);
            self.guide = Some(guide);
        }
        self.guide_scroll = 0.0;
        self.take_over_input();
    }

    /// A full-screen panel (the Guide, the post-game screen) is opening:
    /// forget any click or drag half-made on the field or the bar.
    pub(crate) fn take_over_input(&mut self) {
        self.reset_ui_input();
        // The panel takes the mouse's releases, so a press half-made on the
        // bar or the field would be left held down when it closes.
        self.input.left_down = None;
        self.input.right_down = None;
        self.input.middle_down = None;
        self.input.clear_from = None;
        // An Alt+left ping half-made would leave its wheel up.
        self.input.alt_left = false;
        self.talk.ping_press = None;
        self.hud.reset();
    }

    /// Draw this frame's Guide and close it when asked.
    pub(crate) fn run_guide(&mut self) {
        let (screen, scale) = self.ui_screen();
        let mut input = std::mem::take(&mut self.ui_input);
        input.mouse = self.ui_cursor();
        self.ui.begin_frame(input, screen);
        let event = match &mut self.guide {
            Some(guide) => guide.frame(&mut self.ui),
            None => gc_ui::guide::GuideEvent::None,
        };
        self.ui.end_frame();
        hud::upload_ui(&mut self.renderer, &mut self.ui_quads, &self.ui.draw, scale);
        if event == gc_ui::guide::GuideEvent::Close {
            self.guide = None;
            self.reset_ui_input();
        }
    }

    /// Mouse, wheel and keys while the Guide is open. True when the event is
    /// dealt with: neither the menu nor the battle sees it.
    fn guide_event(&mut self, event: &WindowEvent) -> bool {
        let (screen, _) = self.ui_screen();
        let at = self.ui_cursor();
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
            WindowEvent::MouseWheel { delta, .. } => {
                let rows = wheel_rows(&mut self.guide_scroll, delta);
                if rows != 0
                    && let Some(guide) = &mut self.guide
                {
                    guide.wheel(screen, at, rows);
                }
                true
            }
            WindowEvent::KeyboardInput { event: key, .. } => {
                // Key releases carry on to the battle, so a key held while the
                // Guide opened is not left stuck down.
                if key.state != ElementState::Pressed {
                    return false;
                }
                match key.physical_key {
                    PhysicalKey::Code(KeyCode::ArrowUp) => self.ui_input.up = true,
                    PhysicalKey::Code(KeyCode::ArrowDown) => self.ui_input.down = true,
                    PhysicalKey::Code(KeyCode::ArrowLeft) => self.ui_input.left = true,
                    PhysicalKey::Code(KeyCode::ArrowRight) => self.ui_input.right = true,
                    PhysicalKey::Code(code)
                        if !key.repeat
                            && (code == KeyCode::Escape
                                || self.bound_code(code) == KeyCode::KeyU) =>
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

    /// Forget a half-made click and anything typed or pressed.
    pub(crate) fn reset_ui_input(&mut self) {
        self.ui.reset();
        self.ui_input = UiInput::default();
    }

    /// Leave the unit viewer for the main menu, with the camera as it was.
    fn close_viewer(&mut self) {
        if let Some(viewer) = self.viewer.take() {
            self.camera = viewer.saved_camera().clone();
            self.camera.aspect = self.renderer.aspect_ratio();
        }
        self.reset_ui_input();
    }

    /// Mouse, wheel and keys while the unit viewer is open. True when the
    /// event is dealt with (the menu never sees it).
    fn viewer_event(&mut self, event: &WindowEvent) -> bool {
        let (screen, _) = self.ui_screen();
        let size = self.window.inner_size();
        let cursor = self.input.cursor.unwrap_or_default();
        let at = self.ui_cursor();
        let over_panel = gc_ui::viewer::over_panel(screen, at);
        let Some(viewer) = self.viewer.as_mut() else {
            return false;
        };
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.input.cursor = Some(*position);
                viewer.drag_to((position.x, position.y), (size.width, size.height));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let slot = match button {
                    MouseButton::Left => 0,
                    MouseButton::Right => 1,
                    MouseButton::Middle => 2,
                    _ => return true,
                };
                let down = *state == ElementState::Pressed;
                if slot == 0 {
                    // The panels' buttons use the left button.
                    if down {
                        self.ui_input.pressed = true;
                    } else {
                        self.ui_input.released = true;
                    }
                }
                if down && !over_panel {
                    viewer.press(slot, self.input.shift, (cursor.x, cursor.y));
                } else if !down {
                    viewer.release(slot);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // Over a panel the wheel scrolls it; over the model it zooms.
                if over_panel {
                    let rows = wheel_rows(&mut self.viewer_scroll, delta);
                    if rows != 0 {
                        viewer.panel.wheel(screen, at, rows);
                    }
                } else {
                    viewer.zoom(0.88f32.powf(wheel_lines(delta)));
                }
            }
            WindowEvent::PinchGesture { delta, .. } => viewer.zoom(1.0 - *delta as f32),
            WindowEvent::RotationGesture { delta, .. } => viewer.turn(delta.to_radians()),
            WindowEvent::KeyboardInput { event: key, .. } => {
                if key.state == ElementState::Pressed {
                    match key.physical_key {
                        PhysicalKey::Code(KeyCode::ArrowUp) => self.ui_input.up = true,
                        PhysicalKey::Code(KeyCode::ArrowDown) => self.ui_input.down = true,
                        PhysicalKey::Code(KeyCode::ArrowLeft) => self.ui_input.left = true,
                        PhysicalKey::Code(KeyCode::ArrowRight) => self.ui_input.right = true,
                        PhysicalKey::Code(KeyCode::Home | KeyCode::KeyR) => viewer.reset_view(),
                        _ => self.menu_key(key),
                    }
                }
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn close_menu(&mut self) {
        self.menu_open = false;
        self.sandbox.dirty = true;
        self.renderer.clear_ui();
        self.input.left_down = None;
        self.input.right_down = None;
    }
}

impl Running {
    /// While a Siege's opening flies, any key or click skips it and gives no
    /// order: whether `event` was taken.
    fn opening_event(&mut self, event: &WindowEvent) -> bool {
        if let WindowEvent::MouseInput {
            state: ElementState::Released,
            button,
            ..
        } = event
            && self.skip_release == Some(*button)
        {
            self.skip_release = None;
            return true;
        }
        // Its release was lost if the button goes down again.
        if let WindowEvent::MouseInput {
            state: ElementState::Pressed,
            button,
            ..
        } = event
            && self.skip_release == Some(*button)
        {
            self.skip_release = None;
        }
        if self.opening.is_none() || self.menu_open {
            return false;
        }
        match event {
            WindowEvent::KeyboardInput { event: key, .. } => {
                if key.state == ElementState::Pressed && !key.repeat {
                    self.opening = None;
                }
                true
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *state == ElementState::Pressed {
                    self.opening = None;
                    self.skip_release = Some(*button);
                }
                true
            }
            WindowEvent::MouseWheel { .. }
            | WindowEvent::PinchGesture { .. }
            | WindowEvent::RotationGesture { .. } => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P toggles the pause, except after a replay has played to its end,
    /// where it stays paused.
    #[test]
    fn p_leaves_a_finished_replay_paused() {
        assert!(pause_key_offline(false, false));
        assert!(!pause_key_offline(true, false));
        assert!(pause_key_offline(true, true));
        assert!(pause_key_offline(false, true));
    }
}
