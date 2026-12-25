//! Starting a match: the unit tables, the kinds of match, and building the
//! world and everything drawn of it afresh.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gc_map::FieldMap;
use gc_match::battle::{Battle, Party, party_name};
use gc_match::{battle, terrain_view};
use gc_platform::tagged_alloc::Tag;
use gc_platform::{logln, tagged_alloc};
use gc_sim::structures::Breaker;
use gc_sim::{PlayerId, UnitStats};
use gc_ui::Network;
use gc_ui::lobby::{GameMode, MatchStart, SlotKind};
use glam::Vec2;

use super::*;
use crate::convert::from_fx_vec;
use crate::making::{Brief, Land, Made, Restaged};
use crate::map_keys::{MapKey, battle_map, preset_of};
use crate::past::Winding;
use crate::puppets::Puppets;

/// A table of regiment types as the game names, draws and prices them.
/// Field Battles and the sandbox play with the Field Battle units, Conquest
/// with its own (`GameData::conquest_units`), whose ids number another
/// table.
pub(crate) struct UnitTable {
    /// As the simulation sees them (the sandbox may have tuned them).
    pub(crate) stats: Vec<UnitStats>,
    /// As built, before any sandbox tuning.
    data_stats: Vec<UnitStats>,
    pub(crate) names: Vec<String>,
    /// Each type's faction, as the AI names them.
    pub(crate) factions: Vec<gc_ai::Faction>,
    /// Each type's cost in a Field Battle army.
    pub(crate) points: Vec<u32>,
    /// Each type's soldier model, if it has one (none without art).
    pub(crate) models: Vec<Option<usize>>,
    /// Each type's place in an arranged army, from its class; empty for the
    /// Field types, which have none (their stats decide).
    pub(crate) roles: Vec<gc_sim::arrange::Role>,
    /// Each type's blows on buildings, from its class; empty for the Field
    /// types, which are all plain regiments.
    pub(crate) breakers: Vec<Breaker>,
    /// Which types are undead (the Concord's dead); empty for the Field
    /// types, where the Concord's never-routing troops are its dead.
    pub(crate) undead: Vec<bool>,
    /// Which types are heroes, for a Field Battle army; empty for the
    /// Field types, which have none.
    pub(crate) heroes: Vec<gc_ai::army::HeroType>,
}

impl UnitTable {
    /// Whether type `unit` is undead: flagged so in Conquest, else it never
    /// routs (living workers never rout either, but only in Conquest).
    pub(crate) fn undead(&self, unit: usize) -> bool {
        self.undead
            .get(unit)
            .copied()
            .unwrap_or_else(|| self.stats.get(unit).is_some_and(|s| s.morale == 0))
    }

    /// What unit type `unit` shoots, as it is drawn.
    pub(crate) fn missile(&self, unit: usize) -> crate::missiles::Missile {
        let breaker = self.breakers.get(unit).copied().unwrap_or_default();
        (self.factions.get(unit)).map_or_else(Default::default, |&f| {
            let heavy = matches!(breaker, Breaker::Siege | Breaker::Artillery);
            crate::missiles::Missile::of(f, heavy, breaker == Breaker::Artillery)
        })
    }

    /// The name of unit type `u`. A replay brings its own unit types, which
    /// may be more than this build has names for.
    pub(crate) fn name(&self, u: gc_sim::UnitId) -> &str {
        self.names.get(usize::from(u)).map_or("Regiment", |n| n)
    }

    /// The portrait cell of type `unit`.
    pub(crate) fn picture(&self, unit: gc_sim::UnitId) -> Option<u16> {
        gc_ui::portraits::cell(self.names.get(usize::from(unit))?)
    }
}

/// The game's own tables, put away while a recording's are in play.
pub(crate) struct OwnTables {
    units: UnitTable,
    buildings: Arc<buildings::Table>,
}

impl UnitTable {
    pub(crate) fn of<'a>(
        units: impl Iterator<Item = &'a gc_data::UnitRecord>,
        models: Option<&gc_assets::model::Models<'_>>,
    ) -> UnitTable {
        let units: Vec<&gc_data::UnitRecord> = units.collect();
        let stats: Vec<UnitStats> = units.iter().map(|u| gc_match::stats_of(u)).collect();
        UnitTable {
            data_stats: stats.clone(),
            stats,
            names: units.iter().map(|u| u.name().to_string()).collect(),
            factions: units.iter().map(|u| u.faction()).collect(),
            points: units.iter().map(|u| u32::from(u.points)).collect(),
            models: models.map_or_else(Vec::new, |m| {
                (units.iter())
                    .map(|u| creeps::model_of(m, u.name()))
                    .collect()
            }),
            roles: Vec::new(),
            breakers: Vec::new(),
            undead: Vec::new(),
            heroes: Vec::new(),
        }
    }

    /// The table `replay` was played on: its own stats, with the names,
    /// models and the rest of this table's types in the order it names
    /// them (see [`replays::places`]). One that names none is as this
    /// table is.
    fn as_recorded(&self, replay: &gc_replay::Replay, roster: usize) -> UnitTable {
        fn pick<T: Clone>(all: &[T], places: &[usize]) -> Vec<T> {
            (places.iter())
                .filter_map(|&i| all.get(i).cloned())
                .collect()
        }
        let as_it_is = || (0..self.names.len()).collect();
        let names = &replay.header.unit_names;
        let places = if names.is_empty() {
            as_it_is()
        } else {
            // `replays::unplayable` has turned away any that has no places.
            replays::places(names, &self.names, roster).unwrap_or_else(as_it_is)
        };
        UnitTable {
            stats: replay.units.clone(),
            data_stats: pick(&self.data_stats, &places),
            names: pick(&self.names, &places),
            factions: pick(&self.factions, &places),
            points: pick(&self.points, &places),
            models: pick(&self.models, &places),
            roles: pick(&self.roles, &places),
            breakers: pick(&self.breakers, &places),
            undead: pick(&self.undead, &places),
            heroes: pick(&self.heroes, &places),
        }
    }
}

/// Which regiment types the match plays with, and so which game it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Play {
    /// The Field Battle types of `data/units.ron`: the sandbox's default.
    Field,
    /// A lobby Field Battle, on the Conquest roster table so every
    /// faction's full roster can take the field.
    FieldBattle,
    /// The Conquest types, with its economy, workers, HUD and build menu.
    Conquest,
    /// The sandbox on the Conquest roster table, so troops of every faction
    /// can be placed (docs/17-unit-rosters.md). It is still the sandbox: no
    /// Conquest economy, workers, HUD or build menu.
    SandboxRoster,
}

impl Play {
    /// Whether the Conquest roster table is the one in play.
    pub(crate) fn roster_table(self) -> bool {
        self != Play::Field
    }
}

/// What kind of match to start from the menu. (The scripted four-army
/// drill runs only when the game starts straight into a match.)
pub(crate) enum MatchKind {
    /// An empty field, nobody moving unless ordered; on the Conquest roster
    /// table (troops of every faction) when `roster`.
    Sandbox { roster: bool },
    /// A match from the lobby.
    Battle(MatchStart),
    /// A match of this machine's taken up again where its recording stops.
    Continue(Box<Unfinished>),
    /// Watching a saved replay, from its start or a later moment.
    Replay {
        replay: Arc<gc_replay::Replay>,
        from: Option<WatchFrom>,
    },
    /// A battle of a Conquest match fought again on its own ("Restage this
    /// battle", docs/47-the-reach-lives.md, stage 5).
    Restage(Box<Restaging>),
}

/// A saved match that was not played to its end.
pub(crate) struct Unfinished {
    pub(crate) start: MatchStart,
    /// What the computer players' tempers were rolled with.
    pub(crate) roll: u64,
    pub(crate) desk: unfinished::Desk,
    pub(crate) replay: Arc<gc_replay::Replay>,
    /// Its recording's file, which goes on with it.
    pub(crate) path: PathBuf,
}

/// Where in a replay to begin.
pub(crate) struct WatchFrom {
    pub(crate) tick: u32,
    /// The place to look at, in tiles.
    pub(crate) centre: Option<Vec2>,
}

/// A battle to restage: the Conquest match's recording, the battle, and the
/// side this machine takes if it fought there.
pub(crate) struct Restaging {
    pub(crate) replay: Arc<gc_replay::Replay>,
    pub(crate) battle: gc_match::chronicle::Battle,
    pub(crate) side: PlayerId,
}

impl MatchKind {
    /// The lobby's start it is played from.
    pub(crate) fn start(&self) -> Option<&MatchStart> {
        match self {
            MatchKind::Battle(start) => Some(start),
            MatchKind::Continue(c) => Some(&c.start),
            _ => None,
        }
    }

    /// The recording whose ground it is played on.
    pub(crate) fn recording(&self) -> Option<&gc_replay::Replay> {
        match self {
            MatchKind::Replay { replay, .. } => Some(replay),
            MatchKind::Restage(r) => Some(&r.replay),
            MatchKind::Continue(c) => Some(&c.replay),
            MatchKind::Sandbox { .. } | MatchKind::Battle(_) => None,
        }
    }
}

/// The table a match from the lobby is played on.
fn play_of(start: &MatchStart) -> Play {
    if start.settings.mode.has_buildings() {
        Play::Conquest
    } else {
        Play::FieldBattle
    }
}

/// The lobby map `r` was played on.
fn recorded_map(r: &gc_replay::Replay) -> MapKey {
    let choice = r.header.map.map_or(0, usize::from);
    // A restaged battle was played on its Conquest match's map.
    if r.conquest.is_some() || r.header.restaged {
        MapKey::Conquest {
            choice,
            tiles: gc_ui::lobby::conquest_map_tiles(choice, r.map_tiles),
            seed: gc_ui::lobby::conquest_map_seed(choice, r.seed),
        }
    } else {
        MapKey::Field(FieldMap::new(choice, r.map_tiles, r.seed, r.teams.len()))
    }
}

/// The battle being recorded, and where it is saved.
pub(crate) struct Recording {
    pub(crate) recorder: gc_replay::Recorder,
    pub(crate) saver: gc_replay::saver::Saver,
    /// The tick it was last saved at, if it has been.
    pub(crate) saved_at: Option<u32>,
}

impl Recording {
    /// Record a match that is about to begin, in a file of its own in `dir`
    /// named for the time and its `mode`.
    pub(crate) fn new(recorder: gc_replay::Recorder, dir: &Path, mode: &str) -> Recording {
        replays::prune(dir, replays::KEEP - 1);
        let path = replays::new_path(dir, replays::now(), mode);
        Recording::into_file(recorder, path)
    }

    /// Go on recording into the file at `path`.
    pub(crate) fn into_file(recorder: gc_replay::Recorder, path: PathBuf) -> Recording {
        Recording {
            saver: gc_replay::saver::Saver::new(recorder.replay(), path),
            saved_at: Some(recorder.replay().ticks).filter(|&t| t > 0),
            recorder,
        }
    }
}

/// A replay being watched.
pub(crate) struct Watching {
    pub(crate) replay: Arc<gc_replay::Replay>,
    pub(crate) title: String,
    /// The first tick whose state differs from the recording's, if any:
    /// the replay was made with other rules (docs/10-replays.md).
    pub(crate) diverged_at: Option<u32>,
    /// While it is wound on to a later tick.
    pub(crate) winding: Option<Winding>,
}

impl Watching {
    /// Whether the world at `tick` has played the whole recording.
    pub(crate) fn over(&self, tick: u32) -> bool {
        tick >= self.replay.ticks
    }
}

impl Running {
    /// What the match `kind` is made from, as the game stands.
    pub(crate) fn brief(&self, kind: MatchKind) -> Brief {
        // A Siege is played between two sides, the attacking team and
        // everyone else (docs/48), on every machine alike.
        let siege_start = (kind.start())
            .filter(|s| s.settings.mode == GameMode::Siege)
            .cloned();
        let kind = match (kind, &siege_start) {
            (MatchKind::Battle(_), Some(start)) => MatchKind::Battle(siege_plan::sided(start)),
            (MatchKind::Continue(mut c), Some(start)) => {
                c.start = siege_plan::sided(start);
                MatchKind::Continue(c)
            }
            (kind, _) => kind,
        };
        let play = match &kind {
            MatchKind::Battle(start) => play_of(start),
            MatchKind::Continue(c) => play_of(&c.start),
            MatchKind::Replay { replay, .. } if replay.conquest.is_some() => Play::Conquest,
            // A Field Battle plays on the roster table, and so does a replay
            // of one recorded since it has.
            MatchKind::Replay { replay, .. }
                if !replays::on_roster(
                    &replay.header.unit_names,
                    self.unit_names(true),
                    self.data.conquest_units.len(),
                ) =>
            {
                Play::Field
            }
            MatchKind::Replay { .. } | MatchKind::Restage(_) => Play::FieldBattle,
            // The sandbox may run on the roster table, though it is no
            // Conquest.
            MatchKind::Sandbox { roster: true } => Play::SandboxRoster,
            MatchKind::Sandbox { roster: false } => Play::Field,
        };
        let networked = kind.start().is_some_and(|start| start.seed.is_some());
        let table = self.table_of(play);
        // A network match plays with the game data as built (whatever the
        // sandbox tuned stays in the sandbox).
        let units = if networked {
            &table.data_stats
        } else {
            &table.stats
        };
        // A lobby match plays on the map the lobby picked, its world seeded
        // with the lobby's map seed (the same on every machine). A replay is
        // shown on the map it was played on, made again from its choice (and
        // a Field Battle's size and seed). A described map opened with
        // `--map` is for looking round in the sandbox; the first battle or
        // replay leaves it.
        let (seed, key) = match (&kind, kind.recording()) {
            (MatchKind::Battle(start), _) => (
                start.settings.map_seed,
                Some(battle_map(&start.settings, start.players.len())),
            ),
            (_, Some(r)) => (r.seed, Some(recorded_map(r))),
            (_, None) => (self.seed, None),
        };
        Brief {
            play,
            networked,
            units: units.clone(),
            seed,
            map: self.heightmap.clone(),
            map_key: self.map_key,
            new_map: key.filter(|_| key != self.map_key),
            // The showroom took the field's trees away.
            redraw: self.showroom.is_some(),
            capacities: self.capacities,
            buildings: self.own_buildings().clone(),
            data: self.data,
            scenery: self.scenery_models.clone(),
            replays: replays::folder(),
            siege_start,
            kind,
        }
    }

    /// Put the match `made` on screen in place of the one there.
    pub(crate) fn install(&mut self, made: Made) {
        // The regiment we rode with belongs to the last world: nothing may
        // be sent for it (no closing Stop or Guard) into the new one.
        self.steer_in.reset();
        self.leave_ride();
        self.showroom = None;
        // A recording played with its own tables; the game's come back, the
        // units as they were tuned.
        if let Some(own) = self.own_tables.take() {
            self.units = own.units;
            self.buildings = own.buildings;
            if let Some(art) = &mut self.art {
                art.looks.show_as(Vec::new());
            }
        }
        if self.watching.take().is_some() {
            // The replay lifted the fog itself; a sandbox does not inherit that.
            self.reveal_all = false;
        }
        self.forget_match();
        // The sandbox's own sides, in this machine's palette.
        self.repaint_parties();
        let Made {
            kind,
            play,
            networked,
            seed,
            map,
            map_key,
            land,
            map_hash,
            map_note,
            world,
            recording,
            minds,
            past,
            restaged,
            siege_start,
            hamlets,
            caravans,
        } = made;

        self.use_play(play);
        if networked {
            self.units.stats.clone_from(&self.units.data_stats);
        }
        match &kind {
            MatchKind::Replay { replay, .. } => self.take_tables_of(replay),
            MatchKind::Restage(r) => self.take_tables_of(&r.replay),
            _ => {}
        }
        self.seed = seed;
        self.map_key = map_key;
        self.heightmap = map;
        match land {
            Some(land) => self.show_land(land),
            // A new match on the same map has all its trees again.
            None => self.scenery.regrow(),
        }
        self.world = world;
        self.recording = recording;
        self.minds = minds;
        self.thread.reset();
        // Online they first think after the first turn, which sets out the
        // armies.
        self.thread.given = networked.then(Vec::new);
        self.siege_start = siege_start;
        self.online = match kind.start() {
            Some(start) if networked => Some(online::Online::new(
                self.menu.net().is_host(),
                start.clone(),
            )),
            _ => None,
        };

        // A Siege newly started (not one taken up again, watched or
        // restaged) has its title, and its flight too unless it is the
        // second round of Play both sides.
        let opening = match &kind {
            MatchKind::Battle(s) if s.settings.mode == GameMode::Siege => {
                Some((s.settings.time_of_day, s.settings.first_round.is_none()))
            }
            _ => None,
        };

        self.matches += 1;
        let sandbox = matches!(kind, MatchKind::Sandbox { .. });
        self.sandbox = Sandbox::new(sandbox);
        self.hud.placer = sandbox;
        self.hud.place_tab = u8::from(play.roster_table());
        self.hud.place_faction = 0;
        // Seeing through the woods stays in the sandbox, and the developer's
        // views are switched off with it.
        self.reveal_all &= sandbox;
        // The lobby's time of day lights the match, unless `--look` says.
        let time_of_day = kind.start().map(|s| s.settings.time_of_day);
        self.atmosphere
            .start(preset_of(time_of_day.unwrap_or_default()));
        if let Some(sounds) = &mut self.sounds {
            sounds.new_match(self.heightmap.clone());
        }
        self.fresh_puppets();
        (self.ambient.hamlets, self.ambient.caravans) = (hamlets, caravans);
        match kind {
            MatchKind::Battle(start) if play == Play::Conquest => self.set_out_conquest(&start),
            MatchKind::Battle(start) => self.set_out_battle(&start),
            MatchKind::Continue(c) => self.take_up(*c),
            MatchKind::Replay { replay, from } => self.watch(replay, from),
            MatchKind::Restage(r) => {
                if let Some(restaged) = restaged {
                    self.set_out_restage(&r, restaged);
                }
            }
            MatchKind::Sandbox { .. } => self.start_zoom(camera::DEFAULT_DISTANCE),
        }
        self.new_chronicle();
        if let Some(past) = past {
            self.take_in(past);
        } else if let Some((hour, flight)) = opening.filter(|_| self.opens) {
            if flight {
                self.begin_opening(hour);
            }
            self.siege_start_title(hour);
        }
        if let Some(note) = map_note {
            self.tell(note);
        }
        if let Some(mine) = map_hash {
            self.check_map(mine);
        }
    }

    /// Leave a network match whose map came out differently from the host's
    /// (`mine` is its fingerprint here). With the same map this machine is
    /// ready once it has drawn a few frames ([`Online::settled`]).
    ///
    /// [`Online::settled`]: crate::online::Online::settled
    fn check_map(&mut self, mine: u64) {
        let lan = self.menu.net();
        let Some(host) = lan.host_map().filter(|host| host.map_hash != mine) else {
            return;
        };
        let why = format!(
            "the map came out differently on this machine (seed {}, map {:016x}, host's {:016x})",
            host.seed, mine, host.map_hash
        );
        lan.loaded(Err(why.clone()));
        if let Some(o) = &mut self.online {
            o.ended = Some(why);
            self.menu.net().leave();
        }
    }

    /// Forget the last match: what was picked, ordered, seen and marked in
    /// it. Every field of the game is named here, so that a new one can't
    /// be left out unnoticed.
    fn forget_match(&mut self) {
        self.person_buttons_reset();
        self.new_chronicle();
        if self.atmosphere.panel_open() {
            self.atmosphere.toggle_panel();
        }
        let Running {
            cinema,
            was_deploying,
            director,
            person_free,
            wheel,
            predict,
            person_t,
            person_lead,
            fx,
            drill,
            parties,
            battle,
            pending,
            human_orders,
            execute_armed,
            zone_look,
            prev_positions,
            alpha,
            said_left_out,
            effects,
            spells,
            husks,
            lights,
            haze,
            ambient,
            arrows,
            siege,
            breaches,
            holding_names,
            titles,
            opening,
            opens: _,
            opening_held: _,
            skip_release,
            gate_swings,
            aftermath,
            ruin_clock,
            decks_key,
            dam_layout,
            ramp_rows,
            wall_lines_key,
            ditches,
            volleys,
            selected,
            idle_from,
            formation_pick,
            shown_formation,
            group,
            group_commands,
            last_brigade,
            boxed,
            control_groups,
            armies,
            army_plan,
            road,
            road_on,
            road_preview,
            columns,
            last_group_key,
            last_right,
            hands,
            attack_mark,
            attack_warn,
            parley,
            parley_cache,
            folk,
            rob,
            company,
            hired_names,
            hamlet_memory,
            order_marks,
            sim_clock,
            speed,
            paused,
            lens,
            show_blocked,
            fog,
            camp_memory,
            settled_sites,
            river_watch,
            river_picture,
            land,
            yards,
            scars,
            tracks,
            known,
            last_seen,
            theme_of_side,
            sky_news,
            debris_told,
            jam_told,
            ice_told,
            renderer,
            hud,
            talk,

            // The new match's own, put in place by `install`.
            heightmap: _,
            map_key: _,
            world: _,
            minds: _,
            thread: _,
            matches: _,
            puppets: _,
            units: _,
            own_tables: _,
            other_units: _,
            play: _,
            sandbox: _,
            blocked_marks: _,
            scenery: _,
            showroom: _,
            chronicle: _,
            post_game: _,
            war_scroll: _,
            post_game_targets: _,
            post_game_due: _,
            post_game_auto: _,
            siege_start: _,
            reveal_all: _,
            seed: _,
            match_started: _,
            online: _,
            recording: _,
            watching: _,
            loading: _,
            shelf: _,
            ride: _,
            look_grabbed: _,
            steer_in: _,
            person_down: _,
            atmosphere: _,

            // Kept from match to match: the window, the player's settings
            // and tools, the art, and room kept from frame to frame.
            window: _,
            start_distance: _,
            camera: _,
            person_clock: _,
            instances: _,
            siege_scene: _,
            gate_scene: _,
            wall_scene: _,
            bridge_scene: _,
            decks: _,
            wall_lines: _,
            wall_anchors: _,
            art: _,
            commander: _,
            buildings: _,
            data: _,
            army_shapes: _,
            last_frame: _,
            started: _,
            input: _,
            stats: _,
            memory_timeline: _,
            hidden_check: _,
            resume_at: _,
            frame_due: _,
            played_at: _,
            fullscreen: _,
            refresh: _,
            overlay: _,
            opts_gpu_times: _,
            quality_override: _,
            auto_resolution: _,
            governor: _,
            governed_preset: _,
            no_governor: _,
            caps: _,
            graphics_told: _,
            occluders: _,
            scenery_models: _,
            viewer: _,
            viewer_scroll: _,
            guide: _,
            guide_scroll: _,
            turn_scroll: _,
            tip_book: _,
            blurb_book: _,
            data_label: _,
            capacities: _,
            menu: _,
            updater: _,
            ui: _,
            ui_input: _,
            ui_quads: _,
            menu_open: _,
            play_from: _,
            hold_camera: _,
            still_at: _,
            fell_at: _,
            coach: _,
            data_hash: _,
            quit: _,
            sounds: _,
            replay_list: _,
            map_previews: _,
            viewer_entries: _,
            // Laid out anew each frame.
            wakes: _,
        } = self;
        hud.forget_news();
        cinema.reset();
        *was_deploying = false;
        director.stop();
        *person_free = false;
        wheel.cancel();
        predict.reset();
        *person_t = None;
        *person_lead = Vec2::ZERO;
        fx.reset_match();
        *drill = None;
        *parties = sandbox_parties();
        *battle = None;
        pending.clear();
        human_orders.clear();
        *execute_armed = None;
        *zone_look = None;
        prev_positions.fill(None);
        *alpha = 0.0;
        *said_left_out = false;
        effects.clear();
        spells.clear();
        husks.clear();
        lights.clear();
        haze.clear();
        ambient.felling.reset();
        ambient.walkers.clear();
        ambient.wildlife.clear();
        ambient.birds.clear();
        ambient.villagers.clear();
        ambient.town.clear();
        *arrows = field::Arrows::new(field::MAX_STUCK);
        siege.clear();
        *breaches = Default::default();
        *holding_names = Default::default();
        titles.clear();
        *opening = None;
        *skip_release = None;
        *gate_swings = Default::default();
        aftermath.clear();
        *ruin_clock = 0.0;
        *decks_key = (0, 0);
        *dam_layout = Default::default();
        *ramp_rows = Default::default();
        *wall_lines_key = 0;
        *ditches = crate::ditch_kit::Ditches::default();
        volleys.fill(Default::default());
        selected.clear();
        *idle_from = None;
        // Regiment handles are given out again: a leftover pick or cool-down
        // would match the new match's regiments.
        *formation_pick = None;
        *shown_formation = None;
        group.clear();
        group_commands.clear();
        *last_brigade = 0;
        boxed.clear();
        *control_groups = Default::default();
        *armies = Default::default();
        *army_plan = None;
        road.clear();
        *road_on = false;
        *road_preview = None;
        columns.clear();
        *last_group_key = None;
        *last_right = None;
        *hands = Default::default();
        *attack_mark = None;
        *attack_warn = None;
        *parley = None;
        *parley_cache = None;
        *folk = Default::default();
        *rob = None;
        *company = None;
        hired_names.clear();
        hamlet_memory.reset();
        order_marks.clear();
        *sim_clock = Duration::ZERO;
        *speed = NORMAL_SPEED;
        *paused = false;
        *lens = false;
        *show_blocked = false;
        fog.reset();
        camp_memory.reset();
        settled_sites.clear();
        river_watch.reset();
        river_picture.reset();
        land.reset();
        *yards = Default::default();
        scars.reset();
        tracks.reset();
        known.reset();
        last_seen.reset();
        *theme_of_side = None;
        // The last match's weather and fires are no news in this one.
        *sky_news = Default::default();
        *talk = Default::default();
        *debris_told = None;
        *jam_told = None;
        *ice_told = None;
        renderer.clear_particles();
        hud.forget_readout();
        hud.big_map = false;
        hud.quad_peak = 0;
    }

    /// Draw the ground, the minimap and the scenery of the map that has just
    /// become the match's.
    fn show_land(&mut self, land: Land) {
        logln!(
            "grubcraft: switching to {} (seed {:x}, {} tiles)",
            self.map_key.map_or("a replay's own ground", MapKey::name),
            self.seed,
            self.heightmap.tiles
        );
        tagged_alloc::scope(Tag::Render, || {
            self.renderer.set_terrain(land.ground);
        });
        self.hud.map.set_ground(land.minimap);
        self.camera.map_size = self.heightmap.tiles as f32;
        self.blocked_marks = land.blocked;
        self.scenery = land.scenery;
        // The last map's, and what it took to make this one.
        gc_platform::memory::give_back_freed();
    }

    /// What the panel calls a lobby match.
    pub(crate) fn mode_name(&self) -> &'static str {
        if self.conquest_match() {
            "CONQUEST"
        } else {
            "FIELD BATTLE"
        }
    }

    /// New puppets for a new match, with the matched kills of the unit types
    /// it plays with.
    pub(crate) fn fresh_puppets(&mut self) {
        self.said_left_out = false;
        self.puppets = Puppets::new(self.capacities.regiments as usize, MAX_CORPSES);
        self.volleys.fill(Default::default());
        if let Some(art) = &self.art {
            self.puppets
                .set_kills(art.clips.kills_of(&self.units.models));
        }
    }

    /// Whether this is a Conquest match, with its economy, workers, HUD and
    /// build menu. The sandbox on the roster table plays with the same
    /// regiment types but none of that.
    pub(crate) fn conquest_match(&self) -> bool {
        self.play == Play::Conquest
    }

    /// Play with the regiment types of `play`. The table put away keeps what
    /// the sandbox tuned.
    fn use_play(&mut self, play: Play) {
        if self.play.roster_table() != play.roster_table() {
            std::mem::swap(&mut self.units, &mut self.other_units);
        }
        self.play = play;
    }

    /// Each table's regiment types by name, which a replay must match.
    pub(crate) fn unit_types(&self) -> replays::UnitTypes {
        replays::UnitTypes {
            field: self.unit_names(false).to_vec(),
            conquest: self.unit_names(true).to_vec(),
            roster: self.data.conquest_units.len(),
        }
    }

    /// The game's own table in play, also while a recording's is in its
    /// place.
    fn own_units(&self) -> &UnitTable {
        (self.own_tables.as_ref()).map_or(&self.units, |own| &own.units)
    }

    /// The game's own building types, as [`Running::own_units`].
    fn own_buildings(&self) -> &Arc<buildings::Table> {
        (self.own_tables.as_ref()).map_or(&self.buildings, |own| &own.buildings)
    }

    /// Why this build can't show `replay`, if it can't: as the list of
    /// replays says ([`replays::unplayable`]), or its building types aren't
    /// the game's, which only the whole file tells.
    pub(crate) fn cannot_show(&self, replay: &gc_replay::Replay) -> Option<String> {
        replays::unplayable(&replay.info(), &self.unit_types(), self.capacities).or_else(|| {
            let c = replay.conquest.as_ref()?;
            buildings::places_of(&c.buildings, &self.own_buildings().stats)
                .is_none()
                .then(|| "Made with other building data: this build can't show it".into())
        })
    }

    /// Play on with the unit and building tables of `replay`, until the
    /// next match.
    fn take_tables_of(&mut self, replay: &gc_replay::Replay) {
        let units = (self.units).as_recorded(replay, self.data.conquest_units.len());
        let mut buildings = self.buildings.clone();
        if let Some(c) = &replay.conquest
            && let Some(places) = buildings::places_of(&c.buildings, &self.buildings.stats)
        {
            buildings = Arc::new(self.buildings.as_recorded(&c.buildings, &places));
            if let Some(art) = &mut self.art {
                art.looks.show_as(places);
            }
        }
        self.own_tables = Some(OwnTables {
            units: std::mem::replace(&mut self.units, units),
            buildings: std::mem::replace(&mut self.buildings, buildings),
        });
    }

    /// The names of the regiment types of Conquest's table, or the Field
    /// Battle one's.
    fn unit_names(&self, conquest: bool) -> &[String] {
        if conquest == self.play.roster_table() {
            &self.own_units().names
        } else {
            &self.other_units.names
        }
    }

    /// The regiment types a match of `play` is played with.
    fn table_of(&self, play: Play) -> &UnitTable {
        if play.roster_table() == self.play.roster_table() {
            self.own_units()
        } else {
            &self.other_units
        }
    }

    /// Move the camera out to `default` tiles from the ground, or to where
    /// `--distance` said.
    fn start_zoom(&mut self, default: f32) {
        self.camera
            .set_distance(self.start_distance.unwrap_or(default));
        // `GC_CAMERA_AT`, a dev knob for screenshots.
        if let Some((land, nums)) = camera_knob() {
            let (focus, angles) = match land {
                None => (
                    nums.first()
                        .zip(nums.get(1))
                        .map(|(&x, &z)| Vec2::new(x, z)),
                    nums.get(2..).unwrap_or(&[]).to_vec(),
                ),
                Some(name) => {
                    let found = gc_map::def::Land::ALL
                        .into_iter()
                        .find(|l| format!("{l:?}").to_ascii_lowercase() == name)
                        .and_then(|l| cliffiest(&self.heightmap, l));
                    logln!("grubcraft: camera knob, {name}: {found:?}");
                    (found.map(|f| f.0), nums)
                }
            };
            if let Some(focus) = focus {
                self.camera.focus = focus;
            }
            if let Some(&yaw) = angles.first() {
                self.camera.yaw = yaw.to_radians();
            }
            if let Some(&pitch) = angles.get(1) {
                self.camera.pitch = pitch.to_radians();
            }
        }
    }

    /// `GC_FIGHT` (a dev knob, for screenshots): `X,Z,GAP` starts a Field
    /// Battle's two armies GAP tiles apart about that tile, both led by
    /// computer players: Katana and Yari, or the units `GC_FIGHT_MEN` names
    /// ("A,B,C"), against Chitin Guards.
    fn staged_fight(&self, setup: &MatchStart, starts: &mut Vec<Vec2>) -> Option<MatchStart> {
        // (Never against other people.)
        if self.online.is_some() {
            return None;
        }
        let v = std::env::var("GC_FIGHT").ok()?;
        let n: Vec<f32> = v.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        let &[x, z, gap] = &n[..] else { return None };
        let (centre, half) = (Vec2::new(x, z), Vec2::new(0.0, gap / 2.0));
        // North-west, north-east, south-west, south-east, north, south.
        *starts = [-half, -half, half, half, -half, half]
            .map(|o| centre + o)
            .to_vec();
        let mut setup = setup.clone();
        let sides = [
            (
                gc_ui::lobby::Faction::EmberClans,
                std::env::var("GC_FIGHT_MEN")
                    .unwrap_or_else(|_| "Katana Samurai,Yari Ashigaru".into()),
            ),
            // `GC_FIGHT_FOES` names units to face them instead.
            match std::env::var("GC_FIGHT_FOES") {
                Ok(foes) => (gc_ui::lobby::Faction::EmberClans, foes),
                Err(_) => (gc_ui::lobby::Faction::Brood, "Chitin Guard".into()),
            },
        ];
        for (slot, (faction, men)) in setup.players.iter_mut().zip(sides) {
            slot.kind = gc_ui::lobby::SlotKind::Ai;
            let of = |n: &str| self.units.names.iter().position(|u| u == n);
            let men: Vec<u16> = men.split(',').filter_map(|n| Some(of(n)? as u16)).collect();
            // The side is the first unit's own, if units were named.
            slot.faction = (men.first())
                .and_then(|&u| self.units.factions.get(usize::from(u)))
                .map_or(faction, |f| *f);
            slot.army = men.iter().copied().cycle().take(men.len().max(8)).collect();
        }
        Some(setup)
    }

    /// Raise and deploy every side's army for a lobby Field Battle, and put
    /// a mind in charge of each AI player. Armies are a fixed mix from the
    /// faction's roster until production arrives (docs/06-game-modes.md).
    fn set_out_battle(&mut self, setup: &MatchStart) {
        let mut starts = terrain_view::field_starts(&self.heightmap, setup.players.len());
        let staged = self.staged_fight(setup, &mut starts);
        let setup = staged.as_ref().unwrap_or(setup);
        let set = tagged_alloc::scope(Tag::Ai, || {
            battle::set_out(
                setup,
                &self.units.stats,
                &self.units.factions,
                &self.units.points,
                &self.units.heroes,
                &starts,
                self.roll(),
                self.online.as_ref().is_none_or(|o| o.host),
                &mut self.minds,
                &mut self.human_orders,
            )
        });
        self.seat(set.parties, set.me);
        self.tell_minds();
        self.note_match(setup);
        // Look over your army towards the enemy.
        let focus = set.my_start + set.my_forward * 18.0;
        self.camera.focus = focus;
        self.camera.focus_height = self.heightmap.height_at(focus.x, focus.y);
        self.start_zoom(120.0);
        // A joiner who starts in the north looks south, towards the enemy.
        if self.online.is_some() && set.my_forward.y > 0.0 {
            self.camera.face(Vec2::Y);
        }
        // A joiner doesn't deploy: the host's zone, when it arrives, says
        // where the army really stands.
        self.zone_look = self
            .online
            .as_ref()
            .filter(|o| !o.host)
            .map(|_| (set.my_forward, focus));
    }

    /// Once the host's deployment zone for this machine's side arrives, point
    /// a joiner's camera at it, unless they have already moved the view or
    /// the battle has begun without one.
    pub(crate) fn look_at_own_zone(&mut self) {
        let Some((forward, first)) = self.zone_look else {
            return;
        };
        if self.camera.focus != first || self.world.battle_ticks() > 0 {
            self.zone_look = None;
            return;
        }
        let Some(zone) = self.world.deploy_zone(self.sandbox.side) else {
            return;
        };
        self.zone_look = None;
        let focus = from_fx_vec(zone.center) + forward * 18.0;
        self.camera.focus = focus;
        self.camera.focus_height = self.heightmap.height_at(focus.x, focus.y);
    }

    /// What the computer players' tempers are rolled with.
    fn roll(&self) -> u64 {
        self.seed ^ self.matches.wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    /// Seat `parties` for a match, this machine playing `me`, and note them
    /// in the recording.
    fn seat(&mut self, parties: Vec<Party>, me: PlayerId) {
        self.parties = parties;
        self.repaint_parties();
        self.sandbox.side = me;
        self.battle = Some(Battle::new(Some(me)));
        let unit_names = self.units.names.clone();
        if let Some(rec) = &mut self.recording {
            let header = rec.recorder.header_mut();
            header.build = online::version();
            header.data_hash = self.data_hash;
            header.players = replays::players(&team_colors::lobby_colors(&self.parties));
            header.recorded_by = Some(me);
            header.map_maker = Some(gc_map::MAP_MAKER);
            header.unit_names = unit_names;
        }
    }

    /// Show the sides in this machine's team palette.
    pub(crate) fn repaint_parties(&mut self) {
        let colorblind = self.menu.settings().colorblind_palette;
        team_colors::repaint(&mut self.parties, colorblind);
    }

    /// Log which computer player plays which side.
    fn tell_minds(&self) {
        for m in self.minds.iter() {
            let side = party_name(&self.parties, m.party());
            logln!("grubcraft: {} plays {side}", m.summary());
        }
    }

    /// Note in the recording the lobby the match came from, for its map to
    /// be made again and the match to be continued.
    fn note_match(&mut self, setup: &MatchStart) {
        let roll = self.roll();
        let start = self.siege_start.as_ref().unwrap_or(setup);
        if let Some(rec) = &mut self.recording {
            let header = rec.recorder.header_mut();
            header.map = Some(setup.settings.map as u8);
            header.resume = unfinished::packed(start, roll);
        }
    }

    /// Take up a match where its recording stopped: this machine's player
    /// has their side again, and the computer players theirs, as they were.
    /// Whoever else played it over the network, the computer stands in for,
    /// unless it goes on over the network: then the host's machine waits for
    /// them (`Running::cover_dropped` if they never come).
    fn take_up(&mut self, c: Unfinished) {
        let start = &c.start;
        let players = &start.players;
        let me = start.local_player.min(players.len().saturating_sub(1)) as PlayerId;
        self.seat(players.iter().map(battle::party_of).collect(), me);
        tagged_alloc::scope(Tag::Ai, || {
            for (i, slot) in players.iter().enumerate() {
                let i = i as PlayerId;
                if i == me {
                    continue;
                }
                let level = match slot.kind {
                    SlotKind::Ai => gc_ai::Difficulty::from_index(usize::from(slot.ai_level)),
                    _ if self.online.is_some() => continue,
                    _ => gc_match::cover::COVER_LEVEL,
                };
                self.minds.add(if self.play == Play::Conquest {
                    conquest_ai::mind_at(
                        &self.data,
                        &self.buildings,
                        &self.heightmap,
                        &conquest_ai::sides(start),
                        i,
                        level,
                        c.roll,
                    )
                } else {
                    battle::field_mind(i, slot.faction, level, c.roll)
                });
            }
        });
        self.tell_minds();
        self.start_zoom(if gc_render::Renderer::realistic() {
            58.0
        } else {
            80.0
        });
        self.cut_to(self.own_place(me));
        self.lay_out(c.desk);
    }

    /// Where `side`'s main building stands, or else its first regiment.
    pub(crate) fn own_place(&self, side: PlayerId) -> Vec2 {
        let hall = self.world.structures().and_then(|s| {
            let main = |v: &gc_sim::structures::StructureView| {
                (s.buildings().get(usize::from(v.building)))
                    .is_some_and(|b| b.role == gc_sim::structures::Role::Main)
            };
            s.iter().find(|v| v.owner == side && main(v))
        });
        let troops = || {
            let mut all = self.world.regiments.iter();
            all.find(|r| r.owner == side)
                .map(|r| from_fx_vec(r.position))
        };
        (hall.map(|v| from_fx_vec(v.centre())))
            .or_else(troops)
            .unwrap_or(Vec2::splat(self.heightmap.tiles as f32 / 2.0))
    }

    /// Seat every side of a lobby Conquest match and, on the host (or
    /// alone), put each one's start buildings and workers on the field and
    /// a Conquest mind in charge of each AI player (their orders travel in
    /// the turns like anyone's).
    fn set_out_conquest(&mut self, setup: &MatchStart) {
        let me = setup
            .local_player
            .min(setup.players.len().saturating_sub(1)) as PlayerId;
        self.seat(setup.players.iter().map(battle::party_of).collect(), me);
        self.note_match(setup);
        let siege = setup.settings.mode == GameMode::Siege;
        if self.online.as_ref().is_none_or(|o| o.host) {
            self.human_orders.extend(if siege {
                siege_plan::opening(
                    &self.data,
                    &self.world,
                    &conquest::factions(setup),
                    &siege_plan::Roles::of(setup),
                )
            } else {
                conquest::opening(
                    &self.data,
                    &self.buildings,
                    &self.heightmap,
                    &self.world,
                    &conquest::factions(setup),
                )
            });
            let roll = self.roll();
            tagged_alloc::scope(Tag::Ai, || {
                conquest_ai::seat(
                    setup,
                    &self.data,
                    &self.buildings,
                    &self.heightmap,
                    roll,
                    &mut self.minds,
                );
            });
            self.tell_minds();
        }
        // Look over your start; in a Siege, your hall, which stands at
        // the keep or the attackers' camp rather than a start.
        let start = (conquest::player_starts(&self.heightmap, setup.players.len()))
            .get(usize::from(me))
            .filter(|_| !siege)
            .map(|&(x, y)| Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
        let focus = start.unwrap_or_else(|| self.own_place(me));
        self.camera.focus = focus;
        self.camera.focus_height = self.heightmap.height_at(focus.x, focus.y);
        self.start_zoom(if gc_render::Renderer::realistic() {
            58.0
        } else {
            80.0
        });
    }

    /// Seat the sides of a restaged battle as they were named in its
    /// Conquest match, this machine taking `me` and computer players the
    /// rest, and set its armies out as they stood (the first turn's
    /// `SpawnCopy` orders).
    fn set_out_restage(&mut self, r: &Restaging, restaged: Restaged) {
        let Restaged { at, orders, me } = restaged;
        let parties = replays::parties(&r.replay.header);
        self.seat(
            if parties.is_empty() {
                sandbox_parties()
            } else {
                parties
            },
            me,
        );
        if let Some(rec) = &mut self.recording {
            let header = rec.recorder.header_mut();
            header.map = r.replay.header.map;
            header.restaged = true;
        }
        let roll = self.roll();
        for side in gc_match::restage::sides(&orders) {
            if side == me {
                continue;
            }
            let faction = (self.parties.get(usize::from(side)))
                .and_then(|p| p.faction)
                .unwrap_or(gc_data::Faction::EmberClans);
            let level = gc_ai::Difficulty::General;
            (self.minds).add(battle::field_mind(side, faction, level, roll));
        }
        self.tell_minds();
        self.human_orders.extend(orders);
        let centre = r.battle.centre;
        self.camera.focus = centre;
        self.camera.focus_height = self.heightmap.height_at(centre.x, centre.y);
        self.start_zoom(90.0);
        self.tell(format!(
            "The battle of {} restaged: every regiment as it stood at {}.",
            gc_ui::post_game::clock(r.battle.first / gc_sim::TICKS_PER_SECOND),
            gc_ui::post_game::clock(at / gc_sim::TICKS_PER_SECOND)
        ));
    }

    /// Set up watching `replay`: everyone's regiments in view, the sides
    /// named as they were, the camera over the armies.
    fn watch(&mut self, replay: Arc<gc_replay::Replay>, from: Option<WatchFrom>) {
        let parties = replays::parties(&replay.header);
        if !parties.is_empty() {
            self.parties = parties;
        }
        self.repaint_parties();
        self.sandbox.placing = false;
        self.sandbox.side = replay.header.recorded_by.unwrap_or(0);
        self.battle = Some(Battle::new(None));
        self.reveal_all = true;
        // Look over the army of the side followed, as when it was played.
        let side = self.sandbox.side;
        let spawns: Vec<Vec2> = replay
            .turns
            .iter()
            .flat_map(|(_, c)| c)
            .filter_map(|c| match c.command {
                gc_sim::Command::SpawnRegiment { position, .. }
                | gc_sim::Command::SpawnCopy { position, .. }
                    if c.player == side =>
                {
                    Some(from_fx_vec(position))
                }
                _ => None,
            })
            .collect();
        let focus = if spawns.is_empty() {
            Vec2::splat(self.heightmap.tiles as f32 / 2.0)
        } else {
            spawns.iter().sum::<Vec2>() / spawns.len() as f32
        };
        self.camera.focus = focus;
        self.camera.focus_height = self.heightmap.height_at(focus.x, focus.y);
        self.start_zoom(120.0);
        self.watching = Some(Watching {
            title: replays::title(&replay.info(), self.menu.settings().colorblind_palette),
            replay,
            diverged_at: None,
            winding: None,
        });
        if let Some(centre) = from.and_then(|f| f.centre) {
            self.cut_to(centre);
        } else if !self.hold_camera {
            // A replay is a film: the director frames it until the viewer
            // moves.
            self.director.start(&self.camera);
        }
    }
}
