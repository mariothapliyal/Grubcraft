//! Playing the match: one tick, a network match's turns, what is recorded,
//! and the battle's verdict.

use std::time::{Duration, Instant};

use gc_match::battle::party_name;
use gc_platform::tagged_alloc::Tag;
use gc_platform::{logln, tagged_alloc};
use gc_sim::events::Event;
use gc_sim::{PlayerCommand, PlayerId};

use crate::convert::{angle_vec, from_fx_vec};
use crate::{
    CATCH_UP_BUDGET, MAX_TICKS_PER_FRAME, Running, SHOOTING_TICKS, TICK, color_of, conquest_ai,
    profile, replays, sounds,
};

impl Running {
    /// Remember where every regiment stands, then simulate one tick with
    /// the commands in `pending`.
    pub(crate) fn step(&mut self) {
        gc_platform::diag::set_tick(u64::from(self.world.tick_count()));
        self.person_ack();
        for r in self.world.regiments.iter() {
            self.prev_positions[r.handle.index as usize] =
                Some((r.handle, from_fx_vec(r.position), angle_vec(r.facing)));
        }
        let t0 = Instant::now();
        profile::zone!("sim tick");
        tagged_alloc::scope(Tag::Sim, || match &mut self.recording {
            Some(rec) => rec.recorder.tick(&mut self.world, &self.pending),
            None => self.world.tick(&self.pending),
        });
        // Every tick once, in a match, a replay and online alike.
        if self.battle.is_some() {
            self.chronicle.observe(&self.world);
        }
        // A rejoining player replays the match: the sounds still note what
        // happened but stay quiet, and old ambushes raise no alert.
        let catching_up = self.online.is_some() && self.menu.net().catching_up();
        let listener = self.active_camera().listener();
        if let Some(sounds) = &mut self.sounds {
            let (world, viewer, reveal) = (&self.world, self.sandbox.side, self.reveal_all);
            let fog = &self.fog;
            let watching = &self.watching;
            let units = &self.units;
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
                        Some(sounds::Voice {
                            faction: *units.factions.get(i)?,
                            // Regiments that only shoot don't charge.
                            charges: units.stats.get(i)?.range.raw() == 0,
                        })
                    },
                );
            });
        }
        if !catching_up {
            self.alert_ambushes();
        }
        if self.watching.is_none() {
            self.note_losses();
        }
        self.leave_marks();
        self.fell_scenery();
        let took = t0.elapsed();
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
        let name = |u: gc_sim::UnitId| self.units.names[u as usize].as_str();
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
            self.say(text);
        }
    }

    /// A network match: send this machine's orders, then simulate every
    /// turn the host has sent that is due. Returns the turns simulated.
    pub(crate) fn online_turns(&mut self, now: Instant) -> u32 {
        let lan = self.menu.net();
        lan.pump(now);
        let events = lan.match_events();
        let in_match = lan.in_match();
        let now_ms = self.now_ms();
        let Some(o) = &mut self.online else {
            return 0;
        };
        let mut new_desync = None;
        let mut reopened = false;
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
                } => o.hear(from, tint(player), team, text, now_ms),
                gc_net::MatchEvent::Ping {
                    player,
                    from,
                    kind,
                    at,
                } => o.ping(from, tint(player), kind, at, now_ms),
                gc_net::MatchEvent::Notice(text) => o.note(text),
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
                    o.ended = Some(why);
                }
                gc_net::MatchEvent::Reopened => reopened = true,
            }
            self.sandbox.dirty = true;
        }
        if reopened {
            self.back_to_lobby("Round 2: the sides have swapped.");
            return 0;
        }
        if let Some(tick) = new_desync {
            let line = self.save_desync_report(tick);
            if let Some(o) = &mut self.online {
                o.report = Some(line);
            }
        }
        self.columns_heed_orders();
        let Some(o) = &mut self.online else {
            return 0;
        };
        if o.ended.is_none() && !in_match {
            o.ended = Some("you left it.".into());
            self.sandbox.dirty = true;
        }
        if o.ended.is_some() {
            self.human_orders.clear();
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
        let mut turns = 0;
        // A player who rejoined replays the match so far as fast as a
        // frame's budget allows.
        let started = Instant::now();
        while turns < MAX_TICKS_PER_FRAME
            || (self.menu.net().catching_up() && started.elapsed() < CATCH_UP_BUDGET)
        {
            let Some(commands) = self.menu.net().next_turn(now) else {
                break;
            };
            self.pending = commands;
            self.step();
            let tick = self.world.tick_count();
            if tick.is_multiple_of(gc_net::HASH_EVERY) {
                // The recording hashes as often, so it pins a desync's tick.
                let hash = (self.recording.as_ref())
                    .and_then(|r| r.recorder.hash_now())
                    .unwrap_or_else(|| self.world.state_hash());
                self.menu.net().record_hash(tick, hash);
            }
            // The computer players think on the host only; their orders
            // reach everyone through the turns like a human's.
            if host {
                self.pending.clear();
                self.cover_dropped();
                let t_ai = Instant::now();
                tagged_alloc::scope(Tag::Ai, || self.minds.tick(&self.world, &mut self.pending));
                self.stats.ai_time += t_ai.elapsed();
                self.menu.net().submit(self.pending.drain(..));
            }
            turns += 1;
        }
        if turns > 0
            && let Some(o) = &mut self.online
        {
            o.last_turn = now;
        }
        turns
    }

    /// On the host of a network match: let the computer play the side of
    /// anyone who dropped out (lost the connection for good, left, or
    /// rejoined and is still catching up), and give it back once they are
    /// here again (`gc_match::cover`). Everyone is told either way. Any
    /// Ready for a side taken over while deploying goes in `pending`, the
    /// orders for the next turn.
    fn cover_dropped(&mut self) {
        let away = self.menu.net().uncommanded();
        let Some(o) = &mut self.online else { return };
        if away == o.cover.covering() {
            return;
        }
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
    }

    /// Note which regiments loosed a volley lately, so their soldiers play
    /// the shooting animation.
    pub(crate) fn mark_shooting(&mut self) {
        self.shooting.fill(false);
        let now = self.world.tick_count();
        for v in self.world.volleys() {
            if v.launch_tick + SHOOTING_TICKS < now {
                continue;
            }
            // Gone, or its slot taken by another regiment, is not shooting.
            if let Some(r) = v
                .shooter
                .regiment()
                .and_then(|h| self.world.regiments.get(h))
            {
                self.shooting[r.handle.index as usize] = true;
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
        self.say(format!(
            "This replay plays differently from {}: it was made with other rules. P carries on.",
            gc_ai::lens::clock(tick)
        ));
    }

    /// Save the battle's recording as it stands.
    pub(crate) fn save_recording(&mut self) {
        let tick = self.world.tick_count();
        let Some(rec) = self.recording.as_mut().filter(|r| r.saved_at != Some(tick)) else {
            return;
        };
        rec.saved_at = Some(tick);
        if let Err(e) = replays::save(rec.recorder.replay(), &rec.path) {
            logln!(
                "grubcraft: could not save the replay {}: {e}",
                rec.path.display()
            );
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

    /// How the battle ended, once it has, and news of the champions and
    /// the generals.
    pub(crate) fn battle_news(&self) -> Option<String> {
        let battle = self.battle.as_ref()?;
        let lines: Vec<&str> = [
            &battle.outcome,
            &battle.champions,
            &battle.generals,
            &battle.throne,
        ]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// Once one side alone has held the field long enough, say who won.
    pub(crate) fn judge_battle(&mut self) {
        let Some(battle) = &mut self.battle else {
            return;
        };
        let decided = battle.judge(&self.world, &self.parties);
        if decided {
            if let Some(outcome) = &battle.outcome {
                logln!("grubcraft: {outcome}");
            }
            self.sandbox.dirty = true;
        }
        if battle.watch_throne(&self.world, &self.parties) {
            self.sandbox.dirty = true;
        }
        if battle.herald(&self.world, &self.parties, &self.units.names) {
            if let Some(news) = &battle.champions {
                logln!("grubcraft: {news}");
            }
            self.sandbox.dirty = true;
        }
        if battle.muster(&self.world, &self.parties) {
            if let Some(news) = &battle.generals {
                logln!("grubcraft: {news}");
            }
            self.sandbox.dirty = true;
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
