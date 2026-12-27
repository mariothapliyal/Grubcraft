//! Playing the match: one tick, a network match's turns, what is recorded,
//! and the battle's verdict.

use std::time::{Duration, Instant};

use gc_match::battle::party_name;
use gc_platform::tagged_alloc::Tag;
use gc_platform::{logln, tagged_alloc};
use gc_sim::events::Event;
use gc_sim::{PlayerCommand, PlayerId};
use gc_ui::alerts::AlertKind;
use gc_ui::news::News;

use crate::convert::{angle_vec, from_fx_vec};
use crate::{
    CATCH_UP_BUDGET, DEPLOY_REPLAY_SPEED, MAX_TICKS_PER_FRAME, PLAY_FROM_TICKS_PER_FRAME,
    REJOIN_BUDGET, Running, TICK, color_of, conquest_ai, profile, replays, sounds,
};

/// Turns of a network match taken from the host's clock before the one
/// being played is done.
const TURNS_AHEAD: usize = 3;

/// A network match goes on by itself once no frame has moved it for this
/// long. A minimised window may be asked for no frame at all; the network
/// goes on without one ([`gc_net::Shared`]), but the match here would fall
/// ever further behind.
const UNSEEN_TURNS: Duration = TICK.saturating_mul(2);

impl Running {
    /// The ticks this frame plays, from wherever the match gets them: the
    /// host's turns, the replay being watched, or this machine's own clock.
    /// Returns how many there were.
    pub(crate) fn play_match(&mut self, now: Instant, game_dt: Duration) -> u32 {
        if self.loading.is_some() {
            // The others hear from this machine while it makes its match.
            self.menu.net().pump();
            return 0;
        }
        if self.winding() {
            self.alpha = 1.0;
            return 0;
        }
        let catching_up = self.catching_up();
        let most = self.fast_forward();
        let hurried = catching_up || most.is_some();
        self.seat_match(hurried);
        let ticks = if self.online.is_some() {
            self.online_turns(now)
        } else {
            self.local_ticks(game_dt, most)
        };
        self.hear_allies();
        if ticks > 0 {
            if hurried {
                self.puppets.hurried();
            }
            if self.watching.is_none() && !self.columns.is_empty() {
                self.watch_columns();
            }
            // Tuned stats take effect in the tick after they are sent.
            self.units.stats.clone_from_slice(self.world.units());
            self.judge_battle();
            if self.recording.as_ref().is_some_and(|r| {
                self.world.tick_count() >= r.saved_at.unwrap_or(0) + replays::SAVE_EVERY
            }) {
                self.save_recording();
            }
        }
        // Turns arrive on the host's clock, which stops with them.
        let into_tick = match &self.online {
            Some(o) => o.clock.so_far(now),
            None => self.sim_clock,
        };
        self.alpha = (into_tick.as_secs_f32() / TICK.as_secs_f32()).min(1.0);
        ticks
    }

    /// Keep a network match going while no frame is drawn. When to look
    /// again, if there is one.
    pub(crate) fn play_unseen(&mut self, now: Instant) -> Option<Instant> {
        self.online.as_ref()?;
        if now >= self.played_at + UNSEEN_TURNS {
            self.play_match(now, Duration::ZERO);
            self.played_at = Instant::now();
        }
        Some(self.played_at + UNSEEN_TURNS)
    }

    /// Whether this machine is playing old turns of a network match to
    /// catch up with the others: what happens in them is old news.
    pub(crate) fn catching_up(&mut self) -> bool {
        self.online.is_some() && self.menu.net().catching_up()
    }

    /// `GC_PLAY_FROM`, a dev knob: how many ticks to rush through this
    /// frame, while the match has not come to where it is wanted from.
    fn fast_forward(&mut self) -> Option<u32> {
        let until = self.play_from.filter(|_| {
            self.match_started
                && !self.paused
                && !self.menu_open
                && self.watching.is_none()
                && self.online.is_none()
        })?;
        let left = until.saturating_sub(self.world.tick_count());
        if left <= PLAY_FROM_TICKS_PER_FRAME {
            self.play_from = None;
            if !self.hold_camera {
                self.director.start(&self.camera);
            }
        }
        Some(left.min(PLAY_FROM_TICKS_PER_FRAME))
    }

    /// The ticks that have come due by this machine's own clock, now
    /// `game_dt` further on. With `rush`, so many of them whatever the clock
    /// says.
    fn local_ticks(&mut self, game_dt: Duration, rush: Option<u32>) -> u32 {
        // The match stands still behind the menu.
        let running = !self.menu_open && !game_dt.is_zero();
        if running {
            self.sim_clock += game_dt;
            // A replay hurries through the deployment, where time stood still.
            if self.watching.is_some() && self.world.deploying() {
                self.sim_clock += game_dt * (DEPLOY_REPLAY_SPEED - 1);
                self.sim_clock = self.sim_clock.min(TICK * MAX_TICKS_PER_FRAME);
            }
        }
        if let Some(ticks) = rush {
            self.sim_clock = TICK * ticks;
        }
        if self.paused && !self.menu_open {
            self.edit_while_paused();
        }
        let most = rush.unwrap_or(MAX_TICKS_PER_FRAME);
        let mut ticks = 0;
        // How far past the last tick the clock may stand after this. A slow
        // frame at high speed can owe more ticks than one frame may run.
        // Owe less than one: more would have the game run flat out for a
        // long while after the slowdown (even through a pause).
        let mut owed = TICK;
        while self.sim_clock >= TICK && ticks < most {
            let tick = self.world.tick_count();
            if !self.thread.asked() && self.watching.as_ref().is_some_and(|w| w.over(tick)) {
                self.sim_clock = Duration::ZERO;
                self.paused = true;
                self.sandbox.dirty = true;
                self.post_game_soon();
                break;
            }
            if self.thread.running() {
                if !self.thread.asked() {
                    let orders = self.orders_due();
                    self.thread.ask(orders);
                }
                // One not ready is shown a frame late rather than hold this
                // frame up, unless the match falls a whole tick behind.
                if !self.thread.ready() && self.sim_clock < TICK * 2 {
                    owed = TICK * 2;
                    break;
                }
                self.take_tick();
            } else {
                self.pending.clear();
                if let Some(drill) = &mut self.drill {
                    drill.commands_for(&self.world, &mut self.pending);
                    // A side the computer plays takes its orders from its mind.
                    let minds = &self.minds;
                    self.pending.retain(|c| {
                        matches!(c.command, gc_sim::Command::SpawnRegiment { .. })
                            || minds.get(c.player).is_none()
                    });
                }
                self.think();
                let mut orders = self.orders_due();
                self.pending.append(&mut orders);
                self.step();
            }
            // (Nothing left if the replay just stopped itself.)
            self.sim_clock = self.sim_clock.saturating_sub(TICK);
            ticks += 1;
        }
        self.sim_clock = self.sim_clock.min(owed - Duration::from_nanos(1));
        // Due by the next frame: play it meanwhile.
        if running
            && self.thread.running()
            && !self.thread.asked()
            && self.sim_clock + game_dt + self.thread.lead().mul_f32(self.pace()) >= TICK
            && !(self.watching.as_ref()).is_some_and(|w| w.over(self.world.tick_count()))
        {
            let orders = self.orders_due();
            self.thread.ask(orders);
        }
        ticks
    }

    /// The sandbox's placing and removing work with the clock stopped: they
    /// get a tick to themselves, with no computer player thinking and every
    /// order for the troops held until the clock runs.
    fn edit_while_paused(&mut self) {
        if self.watching.is_some()
            || !self.sandbox_tools()
            || self.thread.running()
            || !self.human_orders.iter().any(|c| is_edit(&c.command))
        {
            return;
        }
        let (edits, held): (Vec<_>, Vec<_>) = std::mem::take(&mut self.human_orders)
            .into_iter()
            .partition(|c| is_edit(&c.command));
        self.human_orders = held;
        self.pending.clear();
        self.pending.extend(edits);
        self.step();
    }

    /// The orders for the next tick but the computer players': the
    /// person's, or in a replay everyone's.
    fn orders_due(&mut self) -> Vec<PlayerCommand> {
        let tick = self.world.tick_count();
        // A replay plays its recorded orders and nobody else's.
        if let Some(w) = &self.watching {
            self.human_orders.clear();
            return w.replay.commands_at(tick).to_vec();
        }
        self.columns_heed_orders();
        self.person_tick(tick);
        std::mem::take(&mut self.human_orders)
    }

    /// Put in `pending` what the computer players on this thread order for
    /// the next tick. (Nobody, while the match has its own thread.)
    fn think(&mut self) {
        if let Some(mut given) = self.thread.given.take() {
            self.pending.append(&mut given);
            return;
        }
        let start = Instant::now();
        tagged_alloc::scope(Tag::Ai, || self.minds.tick(&self.world, &mut self.pending));
        self.stats.ai_time += start.elapsed();
    }

    /// Remember where every regiment stands, for drawing the way to where
    /// the next tick has it.
    pub(crate) fn remember_places(&mut self) {
        for r in self.world.regiments.iter() {
            self.prev_positions[r.handle.index as usize] =
                Some((r.handle, from_fx_vec(r.position), angle_vec(r.facing)));
        }
    }

    /// Simulate one tick here, with the commands in `pending`.
    pub(crate) fn step(&mut self) {
        gc_platform::diag::set_tick(u64::from(self.world.tick_count()));
        self.remember_places();
        let start = Instant::now();
        profile::zone!("sim tick");
        tagged_alloc::scope(Tag::Sim, || match &mut self.recording {
            Some(rec) => rec.recorder.tick(&mut self.world, &self.pending),
            None => self.world.tick(&self.pending),
        });
        let took = start.elapsed();
        self.stats.tick_waited += took;
        self.after_tick(took);
    }

    /// Tell everyone who watches the ticks, each tick once, of the one that
    /// has just come to the front, played with the orders in `pending`. It
    /// `took` that long, on whichever thread.
    pub(crate) fn after_tick(&mut self, took: Duration) {
        let start = Instant::now();
        self.person_ack();
        // Every tick once, in a match, a replay and online alike.
        if self.battle.is_some() {
            self.chronicle.observe(&self.world);
        }
        // A rejoining player replays the match: the sounds still note what
        // happened but stay quiet, and old ambushes raise no alert.
        let catching_up = self.catching_up();
        let listener = self.active_camera().listener();
        if let Some(sounds) = &mut self.sounds {
            let (world, viewer, reveal) = (&self.world, self.sandbox.side, self.reveal_all);
            let fog = &self.fog;
            let watching = &self.watching;
            let units = &self.units;
            let art = &self.art;
            tagged_alloc::scope(Tag::Audio, || {
                sounds.observe(
                    world,
                    listener,
                    !catching_up,
                    (viewer, watching.is_none()),
                    |h| reveal || world.sees(viewer, h),
                    |h| {
                        reveal
                            || (world.structures().and_then(|s| s.get(h)))
                                .is_some_and(|v| v.seen_by(viewer))
                    },
                    |p| reveal || fog.sees_at(p),
                    |unit| {
                        let i = usize::from(unit);
                        let stats = units.stats.get(i)?;
                        let model = units.models.get(i).copied().flatten();
                        Some(sounds::Voice {
                            faction: *units.factions.get(i)?,
                            // Regiments that only shoot don't charge.
                            charges: stats.range.raw() == 0,
                            mounted: (art.as_ref().zip(model))
                                .is_some_and(|(art, m)| art.clips.gait(m).mounted),
                            speed: crate::fx_to_f32(stats.speed),
                            mass: match stats.mass {
                                gc_sim::Mass::Light => 1.0,
                                gc_sim::Mass::Medium => 1.5,
                                gc_sim::Mass::Heavy => 2.5,
                            },
                        })
                    },
                    |sites| {
                        let shown = crate::buildings::shown_to(&self.buildings, viewer, reveal);
                        sites.extend(
                            (world.structures().into_iter())
                                .flat_map(gc_sim::Structures::iter)
                                .filter(|s| shown(s))
                                .filter_map(|s| {
                                    let look = self.siege.look(s.handle)?;
                                    let c = look.centre();
                                    let tile = (c.x.floor() as i32, c.y.floor() as i32);
                                    let visible = reveal || fog.sees_tile(tile);
                                    Some(sounds::Site {
                                        at: c,
                                        faction: (self.buildings.faction(s.building))
                                            .map_or(0, |f| f.index() as u8),
                                        busy: visible
                                            && look.finished
                                            && crate::ambient::bases::lived_in(look.role),
                                        gate: visible
                                            && look.finished
                                            && look.part == crate::ambient::town::Part::Gate,
                                        works: look.part == crate::ambient::town::Part::Forge
                                            || look.role == gc_sim::structures::Role::Production,
                                    })
                                }),
                        );
                    },
                );
            });
        }
        if !catching_up {
            self.alert_ambushes();
        }
        self.tell_progress(catching_up);
        if self.watching.is_none() {
            self.note_losses();
        }
        self.leave_marks();
        self.fell_scenery();
        let units = &self.units;
        self.tracks.tick(
            &self.world,
            self.heightmap.tiles,
            (&units.stats, &units.roles, &units.breakers),
            // A replay keeps everyone's.
            |p| self.watching.is_some() || !self.world.stances().allied(self.sandbox.side, p),
        );
        if self.watching.is_none() {
            (self.last_seen).tick(&self.world, &self.fog, self.sandbox.side);
        }
        self.check_replay_divergence();
        if self.online.is_some() {
            let tick = self.world.tick_count();
            if tick.is_multiple_of(gc_net::HASH_EVERY) {
                // The recording hashes as often, so it pins a desync's tick.
                let hash = (self.recording.as_ref())
                    .and_then(|r| r.recorder.hash_now())
                    .unwrap_or_else(|| self.world.state_hash());
                self.menu.net().record_hash(tick, hash);
            }
        }
        let took = took + start.elapsed();
        self.stats.tick_time += took;
        self.stats.tick_max = self.stats.tick_max.max(took);
        self.stats.ticks += 1;
    }

    /// Point out, at the screen edge, ambushes sprung on this side and its
    /// regiments losing men or breaking in the last tick.
    fn note_losses(&mut self) {
        let side = self.sandbox.side;
        let tick = self.world.tick_count();
        for e in self.world.events() {
            let Event::Ambush(a) = e else { continue };
            if let Some(on) = self
                .world
                .regiments
                .get(a.victim)
                .filter(|r| r.owner == side)
            {
                self.hud.note(
                    gc_ui::alerts::AlertKind::Ambush,
                    from_fx_vec(on.position),
                    tick,
                );
            }
        }
        self.hud.watch(&self.world, side, self.world.events());
    }

    /// Tell the player about an ambush sprung on or by their side in the
    /// last tick (the latest, if several), with a drum roll and a horn.
    fn alert_ambushes(&mut self) {
        let side = self.sandbox.side;
        let name = |u| self.units.name(u);
        let whose = |p: PlayerId| party_name(&self.parties, p) + "'s";
        let news = self.world.events().iter().rev().find_map(|e| {
            let Event::Ambush(a) = e else { return None };
            let by = self.world.regiments.get(a.ambusher)?;
            let on = self.world.regiments.get(a.victim)?;
            let text = if !self.world.hostile(side, on.owner) {
                let how = if a.volley {
                    "shot from hiding at"
                } else {
                    "burst out of hiding on"
                };
                let theirs = if on.owner == side {
                    "your".to_string()
                } else {
                    whose(on.owner)
                };
                format!(
                    "AMBUSH! {} {} {how} {theirs} {}",
                    whose(by.owner),
                    name(by.unit),
                    name(on.unit)
                )
            } else if !self.world.hostile(side, by.owner) {
                let ours = if by.owner == side {
                    "Your".to_string()
                } else {
                    whose(by.owner)
                };
                format!(
                    "AMBUSH! {ours} {} caught {} {} off guard",
                    name(by.unit),
                    whose(on.owner),
                    name(on.unit)
                )
            } else {
                return None;
            };
            Some((text, from_fx_vec(on.position)))
        });
        if let Some((text, at)) = news {
            if let Some(s) = &self.sounds {
                s.ambush(at);
            }
            self.post(News::new(AlertKind::Ambush, text).at(at));
        }
    }

    /// A network match: send this machine's orders, then simulate every
    /// turn the host has sent that is due. Returns the turns simulated.
    pub(crate) fn online_turns(&mut self, now: Instant) -> u32 {
        let lan = self.menu.net();
        if (self.online.as_mut()).is_some_and(crate::online::Online::settled) {
            lan.loaded(Ok(()));
        }
        lan.pump();
        let events = lan.match_events();
        let in_match = lan.in_match();
        let now_ms = self.now_ms();
        let Some(o) = &mut self.online else {
            return 0;
        };
        let mut new_desync = None;
        let mut reopened = false;
        let mut notices = Vec::new();
        let mut calls = Vec::new();
        // Whether the match ended for this machine just now.
        let mut over = false;
        let tint = |player| {
            let [r, g, b] = color_of(&self.parties, player);
            [r, g, b, 255]
        };
        for e in events {
            match e {
                gc_net::MatchEvent::Chat {
                    player,
                    from,
                    team,
                    text,
                } => (self.talk).hear(from, tint(player), team, text, now_ms),
                gc_net::MatchEvent::Ping {
                    player,
                    from,
                    kind,
                    at,
                } => (self.talk).ping(from, tint(player), kind, at, now_ms),
                gc_net::MatchEvent::Called { player, kind, at } => calls.push((player, kind, at)),
                gc_net::MatchEvent::Notice(text) => {
                    notices.push(News::new(AlertKind::Player, text.as_str()));
                    o.note(text);
                }
                gc_net::MatchEvent::Desync { tick } => {
                    // A player who rejoined can part again at a later
                    // turn: that turn gets a report of its own.
                    o.desync.get_or_insert(tick);
                    if o.reported_turn != Some(tick) {
                        o.reported_turn = Some(tick);
                        new_desync = Some(tick);
                    }
                }
                gc_net::MatchEvent::Ended(why) => {
                    logln!("grubcraft: {why}");
                    over |= o.ended.is_none();
                    o.ended = Some(why);
                }
                gc_net::MatchEvent::Reopened => reopened = true,
            }
            self.sandbox.dirty = true;
        }
        for n in notices {
            self.post(n);
        }
        for (player, kind, at) in calls {
            self.call_allies(player, kind, at);
        }
        if reopened {
            self.back_to_lobby("Round 2: the sides have swapped.");
            return 0;
        }
        if let Some(tick) = new_desync {
            self.post(News::new(
                AlertKind::Player,
                format!("Out of sync with the host since turn {tick}: this battle may look different on each machine."),
            ));
            let line = self.save_desync_report(tick);
            self.tell(line.clone());
            if let Some(o) = &mut self.online {
                o.report = Some(line);
            }
        }
        self.columns_heed_orders();
        let Some(o) = &mut self.online else {
            return 0;
        };
        if o.ended.is_none() && !in_match {
            over = true;
            o.ended = Some("you left it.".into());
            self.sandbox.dirty = true;
        }
        if o.ended.is_some() {
            self.human_orders.clear();
            if over {
                // It can be gone on with from here, on this machine.
                self.save_recording_now();
                if self.menu_open {
                    self.look_for_unfinished();
                }
            }
            return 0;
        }
        let host = o.host;
        // First person's steers go out on the wall clock's ticks (a turn
        // comes every tick, but not every frame), never during a hold.
        if self.person_may_send() {
            let tick = (self.person_clock.elapsed().as_millis() / TICK.as_millis()) as u32;
            self.person_tick(tick);
        }
        let lan = self.menu.net();
        lan.submit(self.human_orders.drain(..));
        if host {
            self.cover_dropped();
            let heard = self.thread.thoughts();
            self.menu.net().submit(heard);
        }
        // A player who rejoined replays the match so far as fast as a
        // frame's budget allows.
        let started = Instant::now();
        let budget = if self.menu.net().rejoin_progress().is_some() {
            REJOIN_BUDGET
        } else {
            CATCH_UP_BUDGET
        };
        let mut turns = 0;
        while (turns < MAX_TICKS_PER_FRAME || (self.catching_up() && started.elapsed() < budget))
            && self.online_turn(now)
        {
            turns += 1;
        }
        turns
    }

    /// Play the next turn of a network match, if it is due and ready.
    fn online_turn(&mut self, now: Instant) -> bool {
        // They are taken as they come due even while one is being played,
        // so that the next can be started the moment it is done.
        while let Some(o) = &mut self.online
            && o.turns.len() < TURNS_AHEAD
            && let Some(turn) = self.menu.net().next_turn()
        {
            o.turns.push_back(turn);
        }
        let Some(o) = &mut self.online else {
            return false;
        };
        if !self.thread.running() {
            let Some(turn) = o.turns.pop_front() else {
                return false;
            };
            o.clock.played(turn.due, now);
            self.pending = turn.orders;
            self.step();
            // The computer players think on the host only; their orders
            // reach everyone through the turns like a human's.
            if self.online.as_ref().is_some_and(|o| o.host) {
                self.pending.clear();
                self.thread.given = None;
                self.think();
                self.thread.given = Some(Vec::new());
                self.menu.net().submit(self.pending.drain(..));
            }
            return true;
        }
        let due = match o.playing {
            Some(due) => due,
            None => {
                let Some(turn) = o.turns.pop_front() else {
                    return false;
                };
                o.playing = Some(turn.due);
                self.thread.ask(turn.orders);
                self.thread.soon_ready();
                turn.due
            }
        };
        // With more of them waiting, this one is shown at once.
        if o.turns.is_empty() {
            if !o.clock.begins(due, now) {
                return false;
            }
            if !self.thread.ready() && now.saturating_duration_since(due) < TICK * 2 {
                o.clock.hold();
                return false;
            }
        }
        self.take_tick();
        true
    }

    /// On the host of a network match: let the computer play the side of
    /// anyone who dropped out (lost the connection for good, left, or
    /// rejoined and is still catching up), and give it back once they are
    /// here again (`gc_match::cover`). Everyone is told either way.
    fn cover_dropped(&mut self) {
        let away = self.menu.net().uncommanded();
        let settled = |o: &crate::online::Online| o.cover.settled(&away, &self.world);
        if self.online.as_ref().is_none_or(settled) {
            return;
        }
        // The computer players change seats here.
        self.come_back();
        self.pending.clear();
        let Some(o) = &mut self.online else { return };
        let start = &o.start;
        let conquest = start.settings.mode.has_buildings();
        let sides = conquest_ai::sides(start);
        // The new minds' small choices, different for each match and moment.
        let roll = self.seed ^ (self.matches << 8) ^ (u64::from(self.world.tick_count()) << 32);
        // A player's hero that was being steered by hand is let go as the
        // player drops: its guard down and a Stop (the steer expires on its
        // own after two seconds, which would leave it idle until then).
        for &p in away.iter().filter(|p| !o.cover.covering().contains(p)) {
            for hero in self.world.heroes() {
                let Some(h) = hero.regiment else { continue };
                let owned = (self.world.regiments.get(h)).is_some_and(|r| r.owner == p);
                let tick = self.world.tick_count();
                let Some(rec) = (self.world.steering_of(h))
                    .filter(|rec| owned && (rec.live(tick) || rec.guard))
                else {
                    continue;
                };
                self.pending.push(PlayerCommand {
                    player: p,
                    command: gc_sim::Command::Guard {
                        regiment: h,
                        up: false,
                    },
                });
                self.pending.push(PlayerCommand {
                    player: p,
                    command: gc_sim::Command::Steer {
                        regiment: h,
                        move_heading: rec.move_heading,
                        face: rec.face,
                        gait: gc_sim::steering::Gait::Stop,
                        seq: rec.seq.wrapping_add(1),
                    },
                });
            }
        }
        let (data, table, map) = (&self.data, &self.buildings, &self.heightmap);
        let changes = tagged_alloc::scope(Tag::Ai, || {
            o.cover.follow(
                &away,
                &self.world,
                &mut self.minds,
                &mut self.pending,
                |p| {
                    if conquest {
                        conquest_ai::cover_mind(data, table, map, &sides, p, roll)
                    } else {
                        gc_match::cover::field_mind(start, p, roll)
                    }
                },
            )
        });
        // The person's own name, as their friends know it, not the side's
        // colour that `party_name` puts in front.
        let names: Vec<String> = changes
            .iter()
            .map(|c| {
                let p = usize::from(c.player());
                o.start
                    .players
                    .get(p)
                    .map_or_else(|| party_name(&self.parties, c.player()), |s| s.name.clone())
            })
            .collect();
        for (change, name) in changes.into_iter().zip(names) {
            self.menu
                .net()
                .announce(gc_match::cover::notice(change, &name));
        }
        // Such as a Ready for a side taken over while deploying.
        self.menu.net().submit(self.pending.drain(..));
    }

    /// Note when regiments loosed their volleys, for their soldiers' shots.
    pub(crate) fn mark_shooting(&mut self) {
        for v in self.world.volleys() {
            // Gone, or its slot taken by another regiment, is not shooting.
            if let Some(r) = v
                .shooter
                .regiment()
                .and_then(|h| self.world.regiments.get(h))
                && let Some(stats) = self.units.stats.get(usize::from(r.unit))
            {
                self.volleys[r.handle.index as usize].loosed(
                    r.handle,
                    v.launch_tick,
                    u32::from(stats.reload_ticks),
                );
            }
        }
    }

    /// After a replay tick: if it was a checkpoint and the state no longer
    /// matches the recording, pause and say so once. A replay from older
    /// rules plays on, but it is no longer the battle that was fought.
    pub(crate) fn check_replay_divergence(&mut self) {
        let tick = self.world.tick_count();
        let Some(w) = &mut self.watching else {
            return;
        };
        if w.diverged_at.is_some() {
            return;
        }
        if w.replay
            .checkpoint_at(tick)
            .is_none_or(|h| h == self.world.state_hash())
        {
            return;
        }
        w.diverged_at = Some(tick);
        self.paused = true;
        self.sim_clock = Duration::ZERO;
        self.tell(format!(
            "This replay plays differently from {}: it was made with other rules. P carries on.",
            gc_ai::lens::clock(tick)
        ));
    }

    /// Save the battle's recording as it stands. The match's saver writes
    /// it, while the frames go on.
    pub(crate) fn save_recording(&mut self) {
        let tick = self.world.tick_count();
        self.note_desk();
        let Some(rec) = self.recording.as_mut().filter(|r| r.saved_at != Some(tick)) else {
            return;
        };
        rec.saved_at = Some(tick);
        rec.saver.save(rec.recorder.replay());
    }

    /// Save it, and wait for it to be on the disk.
    pub(crate) fn save_recording_now(&mut self) {
        self.save_recording();
        if let Some(rec) = &mut self.recording {
            rec.saver.flush();
        }
    }

    /// Save what this machine played of a network match as a desync
    /// report, returning a line saying where.
    fn save_desync_report(&mut self, tick: u32) -> String {
        let Some(rec) = &mut self.recording else {
            return "Nothing was recorded to report".into();
        };
        // The recording carries on as a replay once the report is out.
        let report = &rec.recorder.desync_report(tick);
        let who = report.header.recorded_by.map_or(0, |p| u32::from(p) + 1);
        let path = replays::new_path(
            &replays::desync_folder(),
            replays::now(),
            &format!("desync player{who}"),
        );
        let saved = replays::save(report, &path);
        let line = match saved {
            Ok(()) => format!(
                "Saved a desync report for the developers: {}",
                path.display()
            ),
            Err(e) => format!("Could not save the desync report ({e})"),
        };
        logln!("grubcraft: {line}");
        line
    }

    /// Once one side alone has held the field long enough, say who won.
    pub(crate) fn judge_battle(&mut self) {
        let Some(battle) = &mut self.battle else {
            return;
        };
        let mut news = Vec::new();
        let decided = battle.judge(&self.world, &self.parties);
        // A banner stands for the result of a match played (see
        // `Running::objectives`); a replay tells it once.
        if decided
            && self.watching.is_some()
            && let Some(outcome) = &battle.outcome
        {
            let said = crate::objectives::result_words(outcome);
            news.push(News::new(AlertKind::Player, said));
        }
        if battle.herald(&self.world, &self.parties, &self.units.names)
            && let Some(said) = &battle.champions
        {
            news.push(News::new(AlertKind::Hero, said.as_str()));
        }
        let spoken = battle.generals.clone();
        if battle.muster(&self.world, &self.parties) {
            // A line each, and only the ones not said yet.
            let before: Vec<&str> = spoken.iter().flat_map(|s| s.lines()).collect();
            news.extend(
                (battle.generals.iter().flat_map(|s| s.lines()))
                    .filter(|line| !before.contains(line))
                    .map(|line| News::new(AlertKind::Hero, line)),
            );
        }
        for n in news {
            self.post(n);
        }
        if decided {
            self.save_recording();
            // A replay opens the screen at its end instead.
            if self.watching.is_none() {
                self.post_game_soon();
            }
        }
    }
}

/// Whether `command` changes what is on the field rather than ordering it.
fn is_edit(command: &gc_sim::Command) -> bool {
    use gc_sim::Command;
    matches!(
        command,
        Command::SpawnRegiment { .. }
            | Command::SpawnStructure { .. }
            | Command::RemoveRegiment { .. }
            | Command::RemoveStructure { .. }
            | Command::TuneUnit { .. }
    )
}
