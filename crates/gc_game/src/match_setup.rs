//! Starting a match: the unit tables, the kinds of match, and building the
//! world and everything drawn of it afresh.

use std::sync::Arc;
use std::time::Duration;

use gc_ai::Minds;
use gc_map::{FieldMap, Map};
use gc_match::battle::{Battle, Party, party_name};
use gc_match::{battle, terrain_view};
use gc_platform::tagged_alloc::Tag;
use gc_platform::{logln, tagged_alloc};
use gc_sim::structures::Breaker;
use gc_sim::{MatchSetup, PlayerId, UnitStats, World};
use gc_ui::Network;
use gc_ui::lobby::{GameMode, MatchStart};
use glam::Vec2;

use super::*;
use crate::convert::from_fx_vec;
use crate::map_keys::{MapKey, battle_map, blocked_marks, make_map, preset_of, set_terrain};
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
                    .map(|u| m.by_name(creeps::model_name(u.name())))
                    .collect()
            }),
            roles: Vec::new(),
            breakers: Vec::new(),
            undead: Vec::new(),
            heroes: Vec::new(),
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
    /// A Field Battle from the lobby.
    Battle(MatchStart),
    /// Watching a saved replay.
    Replay(Arc<gc_replay::Replay>),
    /// A battle of a Conquest match fought again on its own ("Restage this
    /// battle", docs/47-the-reach-lives.md, stage 5).
    Restage(Box<Restaging>),
}

/// A battle to restage: the Conquest match's recording, the orders that
/// set its armies out as they stood, the side this machine takes and where
/// the battle was fought (in tiles).
pub(crate) struct Restaging {
    pub(crate) replay: Arc<gc_replay::Replay>,
    pub(crate) orders: Vec<gc_sim::PlayerCommand>,
    pub(crate) me: PlayerId,
    pub(crate) centre: Vec2,
}

impl MatchKind {
    fn is_sandbox(&self) -> bool {
        matches!(self, MatchKind::Sandbox { .. })
    }

    /// The recording a replay plays, or a restaged battle came from.
    fn recording(&self) -> Option<&gc_replay::Replay> {
        match self {
            MatchKind::Replay(r) => Some(r),
            MatchKind::Restage(r) => Some(&r.replay),
            MatchKind::Sandbox { .. } | MatchKind::Battle(_) => None,
        }
    }
}

/// The battle being recorded, and where it is saved.
pub(crate) struct Recording {
    pub(crate) recorder: gc_replay::Recorder,
    pub(crate) saver: gc_replay::saver::Saver,
    /// The tick it was last saved at, if it has been.
    pub(crate) saved_at: Option<u32>,
}

/// A replay being watched.
pub(crate) struct Watching {
    pub(crate) replay: Arc<gc_replay::Replay>,
    pub(crate) title: String,
    /// The unit stats to go back to afterwards.
    stats_before: Vec<UnitStats>,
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
    /// Begin a match from a fresh world: the empty-field sandbox or a Field
    /// Battle from the lobby.
    pub(crate) fn start_match(&mut self, kind: MatchKind) {
        self.camera.face(Vec2::NEG_Y);
        self.restart_match(kind);
        self.match_started = true;
        self.menu.set_in_match(true);
        self.close_menu();
    }

    pub(crate) fn restart_match(&mut self, kind: MatchKind) {
        self.siege_start = match &kind {
            MatchKind::Battle(start) if start.settings.mode == GameMode::Siege => {
                Some(start.clone())
            }
            _ => None,
        };
        // A Siege is played between two sides, the attacking team and
        // everyone else (docs/48), on every machine alike.
        let kind = match kind {
            MatchKind::Battle(start) if start.settings.mode == GameMode::Siege => {
                MatchKind::Battle(siege_plan::sided(&start))
            }
            kind => kind,
        };
        // The regiment we rode with belongs to the last world: nothing may
        // be sent for it (no closing Stop or Guard) into the new one.
        self.steer_in.reset();
        self.person_buttons_reset();
        self.leave_ride();
        self.fx.reset_match();
        // A match started from the showroom's menu leaves it, and the field
        // gets its trees back.
        if self.showroom.take().is_some() {
            self.scenery = tagged_alloc::scope(Tag::Render, || {
                scenery::Scenery::new(&self.heightmap, self.seed, &self.scenery_models)
            });
            self.renderer.set_canopy(&self.scenery.canopy());
        }
        // The last battle's recording is done.
        self.save_recording();
        self.recording = None;
        // The last match's weather and fires are no news in this one.
        self.sky_news = sky_news::SkyNews::default();
        self.debris_told = None;
        self.jam_told = None;
        // A replay played with its own unit table; what was tuned before
        // comes back.
        if let Some(w) = self.watching.take() {
            self.units.stats = w.stats_before;
            // The replay lifted the fog itself; a sandbox does not inherit that.
            self.reveal_all = false;
        }
        // Conquest plays with its own regiment types.
        let conquest = match &kind {
            MatchKind::Battle(setup) => setup.settings.mode.has_buildings(),
            MatchKind::Replay(r) => r.conquest.is_some(),
            MatchKind::Sandbox { .. } | MatchKind::Restage(_) => false,
        };
        // The sandbox may run on the roster table, though it is no Conquest;
        // a Field Battle always does, and so does a replay of one recorded
        // since.
        let roster = match &kind {
            MatchKind::Sandbox { roster } => *roster,
            MatchKind::Battle(_) | MatchKind::Restage(_) => true,
            MatchKind::Replay(r) => r.header.unit_names == self.unit_names(true),
        };
        self.use_play(if conquest {
            Play::Conquest
        } else if matches!(kind, MatchKind::Sandbox { .. }) {
            if roster {
                Play::SandboxRoster
            } else {
                Play::Field
            }
        } else if roster {
            Play::FieldBattle
        } else {
            Play::Field
        });
        let mut stats_before = Vec::new();
        // A network match plays on the host's map, with the game data as
        // built (whatever the sandbox tuned stays in the sandbox).
        let networked = matches!(&kind, MatchKind::Battle(setup) if setup.seed.is_some());
        if !networked && self.menu.net().in_match() {
            // Starting something else leaves the network match.
            self.menu.net().leave();
        }
        if networked {
            self.units.stats.clone_from(&self.units.data_stats);
        }
        // A lobby match plays on the map the lobby picked, its world seeded
        // with the lobby's map seed (the same on every machine). A replay is
        // shown on the map it was played on, made again from its choice (and
        // a Field Battle's size and seed), and plays on the map it stored. A
        // described map opened with `--map` is for looking round in the
        // sandbox; the first battle or replay leaves it.
        let key = match &kind {
            MatchKind::Battle(setup) => Some((
                battle_map(&setup.settings, setup.players.len()),
                setup.settings.map_seed,
            )),
            MatchKind::Replay(_) | MatchKind::Restage(_) => {
                let r = kind
                    .recording()
                    .expect("a replay or a restaged battle has one");
                let choice = r.header.map.map_or(0, usize::from);
                // A restaged battle plays on its Conquest match's map.
                let key = if r.conquest.is_some() || r.header.restaged {
                    MapKey::Conquest {
                        choice,
                        tiles: gc_ui::lobby::conquest_map_tiles(choice, r.map_tiles),
                        seed: gc_ui::lobby::conquest_map_seed(choice, r.seed),
                    }
                } else {
                    MapKey::Field(FieldMap::new(choice, r.map_tiles, r.seed, r.teams.len()))
                };
                Some((key, r.seed))
            }
            MatchKind::Sandbox { .. } => None,
        };
        if let Some((key, seed)) = key {
            self.seed = seed;
            if self.map_key != Some(key) {
                self.use_map(key);
            }
        }
        let mut map_note = None;
        if let MatchKind::Replay(r) = &kind {
            stats_before = std::mem::replace(&mut self.units.stats, r.units.clone());
        }
        self.online = match &kind {
            MatchKind::Battle(start) if networked => Some(online::Online::new(
                self.menu.net().is_host(),
                start.clone(),
            )),
            _ => None,
        };
        let mut nav = tagged_alloc::scope(Tag::Map, || self.heightmap.sim_nav_costs());
        // A restaged battle too plays on its recording's ground.
        if let Some(r) = kind.recording() {
            let (shown, stored) = (self.heightmap.ground(), r.setup().ground);
            // A replay whose map this build makes differently (another map
            // maker's, most often) is drawn from the ground it stored, so
            // the soldiers walk on the ground you see.
            let differs = r.map_tiles != self.heightmap.tiles
                || stored.heights != shown.heights
                || stored.water_level != shown.water_level
                || stored.cover != shown.cover
                || (!stored.growth.is_empty() && stored.growth != shown.growth)
                || stored.water_levels != shown.water_levels;
            if differs {
                let map = Arc::new(Map::from_ground(r.map_tiles, &stored));
                if let Some(key) = self.map_key.take() {
                    self.show_map(key, map);
                    self.blocked_marks = blocked_marks(&r.nav, r.map_tiles);
                }
                nav.clone_from(&r.nav);
                let older = r.header.map_maker.is_none_or(|m| m < gc_map::MAP_MAKER);
                map_note = Some(if older {
                    "This replay was recorded on an older map maker: its ground is drawn as it was played, without the land's colours."
                } else {
                    "This replay's map is made differently here: its ground is drawn as it was played, without the land's colours."
                });
            }
        }
        let (teams, champions): (Vec<u8>, bool) = match &kind {
            MatchKind::Battle(setup) => (
                setup.players.iter().map(|s| s.team).collect(),
                battle::champions_allowed(setup),
            ),
            MatchKind::Restage(r) => (r.replay.teams.clone(), false),
            MatchKind::Sandbox { .. } | MatchKind::Replay(_) => (Vec::new(), false),
        };
        // The sky: the lobby's, or the replay's own; the sandbox's stands
        // still.
        let sky = match &kind {
            MatchKind::Battle(start) => battle::sky_of(&start.settings, self.seed, &self.heightmap),
            MatchKind::Replay(r) => r.sky.clone(),
            MatchKind::Restage(r) => r.replay.sky.clone(),
            MatchKind::Sandbox { .. } => gc_replay::SkyRecord::default(),
        };
        let setup = MatchSetup {
            seed: self.seed,
            capacities: self.capacities,
            units: &self.units.stats,
            map_tiles: self.heightmap.tiles,
            nav: &nav,
            teams: &teams,
            ground: self.heightmap.ground(),
            champions,
            sky: sky.sky(),
            generals: true,
        };
        // A lobby Conquest match: what every machine makes its world with,
        // from the lobby's settings and the game data.
        let plan = match &kind {
            MatchKind::Battle(start) if conquest => {
                let plan = conquest::plan_with(
                    &self.buildings,
                    &self.data,
                    &self.heightmap,
                    &conquest::factions(start),
                    start.settings.tempo,
                    conquest::victories(start.settings.victory),
                    self.seed,
                    conquest::LandOptions::of(&start.settings),
                );
                Some(if start.settings.mode == GameMode::Siege {
                    siege_plan::conquest_plan(plan, start.players.len())
                } else {
                    plan
                })
            }
            _ => None,
        };
        // A restaged battle is set up from its recording (ground, unit and
        // hero tables), as the headless restage is.
        self.world = tagged_alloc::scope(Tag::Sim, || match &kind {
            MatchKind::Replay(r) => r.new_world(),
            MatchKind::Restage(r) => {
                gc_match::restage::new_world(&r.replay).unwrap_or_else(|| World::new(&setup))
            }
            _ => World::new(&setup),
        });
        // A new match on the same map has all its trees again.
        self.scenery.regrow();
        self.ambient.felling.reset();
        // Before the recorder, which hashes the world as it starts.
        let mut plan = plan;
        if let Some(plan) = &mut plan {
            let done = self.world.conquest(&plan.setup());
            debug_assert!(done, "conquest() on a world that has already begun");
            // A Siege's works are laid where they fit on the new world.
            if let MatchKind::Battle(start) = &kind
                && start.settings.mode == GameMode::Siege
            {
                plan.siege = siege_plan::begin(
                    (&self.buildings, &self.data),
                    &mut self.world,
                    &self.heightmap,
                    &conquest::factions(start),
                    &siege_plan::Roles::of(start),
                    (start.settings.siege_clock, start.settings.siege_fortress),
                );
                debug_assert!(plan.siege.is_some(), "siege() refused on a new world");
            }
        } else if roster && !matches!(kind, MatchKind::Replay(_) | MatchKind::Restage(_)) {
            // A Field Battle on the roster table has its heroes, and so
            // does the sandbox on it (a replay or a restaged battle brings
            // its own).
            let done = self.world.field_roster(&conquest::units_of(&self.data));
            debug_assert!(done, "field_roster() on a world that has already begun");
        }
        // The sandbox has buildings to try. It is never recorded (only
        // `Battle` below makes a recorder).
        if kind.is_sandbox() {
            self.buildings.conquer(&mut self.world);
        }
        // Every battle is recorded from its first tick, a restaged one too.
        let recorded = match &kind {
            MatchKind::Battle(start) => {
                let mode = start.settings.mode.name();
                let place = if networked {
                    "over the network"
                } else {
                    "on this machine"
                };
                let note = format!("{mode} on {}, played {place}", start.settings.map_name());
                let recorder = gc_replay::Recorder::new(&setup, &self.world, note);
                let recorder = match plan {
                    Some(plan) => recorder.conquest(plan),
                    None => recorder,
                };
                // A network match hashes as often as the machines compare,
                // and keeps each system's hashes for a desync report.
                Some(if networked {
                    let recorder = recorder.checkpoint_every(gc_net::HASH_EVERY);
                    (recorder.with_system_trail(), mode)
                } else {
                    (recorder, mode)
                })
            }
            MatchKind::Restage(r) => {
                let note = "A battle restaged from a Conquest match, played on this machine";
                let recorder = gc_replay::Recorder::new(&r.replay.setup(), &self.world, note);
                Some((recorder, "Restaged"))
            }
            MatchKind::Sandbox { .. } | MatchKind::Replay(_) => None,
        };
        self.recording = recorded.map(|(recorder, mode)| {
            let dir = replays::folder();
            replays::prune(&dir, replays::KEEP - 1);
            let path = replays::new_path(&dir, replays::now(), mode);
            Recording {
                saver: gc_replay::saver::Saver::new(recorder.replay(), path),
                recorder,
                saved_at: None,
            }
        });
        self.minds = tagged_alloc::scope(Tag::Ai, || {
            Minds::new(terrain_view::ai_terrain(&self.heightmap, &nav)).live()
        });
        self.thread.reset();
        // Online they first think after the first turn, which sets out the
        // armies.
        self.thread.given = networked.then(Vec::new);
        self.matches += 1;
        self.drill = None;
        self.sandbox = Sandbox::new(kind.is_sandbox());
        self.hud.placer = kind.is_sandbox();
        self.hud.place_tab = u8::from(roster);
        self.hud.place_faction = 0;
        // Seeing through the woods stays in the sandbox, and the developer's
        // views are switched off with it.
        self.reveal_all &= kind.is_sandbox();
        self.lens = false;
        self.show_blocked = false;
        if self.atmosphere.panel_open() {
            self.atmosphere.toggle_panel();
        }
        self.fog.reset();
        self.camp_memory.reset();
        self.hamlet_memory.reset();
        self.parley = None;
        self.parley_cache = None;
        // Its deadline counts on the puppets' clock, which starts over, and
        // the Execute it confirms belonged to the last match.
        self.execute_armed = None;
        self.rob = None;
        self.company = None;
        self.hired_names.clear();
        self.attack_warn = None;
        self.river_watch.reset();
        self.river_picture.reset();
        self.cinema.reset();
        self.director.stop();
        self.was_deploying = false;
        self.land.reset();
        // The lobby's time of day lights the match, unless `--look` says.
        let time_of_day = match &kind {
            MatchKind::Battle(start) => start.settings.time_of_day,
            MatchKind::Sandbox { .. } | MatchKind::Replay(_) | MatchKind::Restage(_) => {
                Default::default()
            }
        };
        self.atmosphere.start(preset_of(time_of_day));
        self.scars.reset();
        self.parties = sandbox_parties();
        self.battle = None;
        self.speed = NORMAL_SPEED;
        self.paused = false;
        self.prev_positions.iter_mut().for_each(|p| *p = None);
        self.pending.clear();
        self.human_orders.clear();
        self.selected.clear();
        self.idle_from = None;
        self.hud.forget_readout();
        self.boxed.clear();
        self.control_groups = Default::default();
        self.armies = Default::default();
        self.columns.clear();
        self.road_preview = None;
        self.last_group_key = None;
        self.wheel.cancel();
        // Regiment handles are reissued: a leftover pick or cool-down from
        // the last match would match the new match's regiments.
        self.formation_pick = None;
        self.shown_formation = None;
        self.theme_of_side = None;
        if let Some(sounds) = &mut self.sounds {
            sounds.new_match(self.heightmap.clone());
        }
        self.attack_mark = None;
        self.zone_look = None;
        self.sim_clock = Duration::ZERO;
        self.fresh_puppets();
        self.effects.clear();
        self.lights.clear();
        self.haze.clear();
        self.renderer.clear_particles();
        self.arrows = field::Arrows::new(field::MAX_STUCK);
        self.siege.clear();
        self.aftermath.clear();
        self.ruin_clock = 0.0;
        self.ambient.walkers.clear();
        self.ambient.wildlife.clear();
        self.ambient.birds.clear();
        self.ambient.villagers.clear();
        self.ambient.town.clear();
        self.ambient.hamlets = ambient::Hamlets::new(&self.heightmap);
        self.ambient.caravans = ambient::Caravans::new(&self.heightmap, &self.ambient.hamlets);
        match kind {
            MatchKind::Battle(setup) if conquest => self.set_out_conquest(&setup),
            MatchKind::Battle(setup) => self.set_out_battle(&setup),
            MatchKind::Replay(r) => self.watch(r, stats_before),
            MatchKind::Restage(r) => self.set_out_restage(*r),
            MatchKind::Sandbox { .. } => self.start_zoom(camera::DEFAULT_DISTANCE),
        }
        self.new_chronicle();
        if let Some(note) = map_note {
            self.say(note.into());
        }
        if self.online.is_some() {
            // A joiner checks its map came out the same as the host's
            // before saying it is ready.
            let mine = gc_map::map_hash(&nav, &self.heightmap.ground());
            let lan = self.menu.net();
            let result = match lan.host_map() {
                Some(host) if host.map_hash != mine => Err(format!(
                    "the map came out differently on this machine (seed {}, map {:016x}, host's {:016x})",
                    host.seed, mine, host.map_hash
                )),
                _ => Ok(()),
            };
            lan.loaded(result.clone());
            if let (Err(why), Some(o)) = (result, &mut self.online) {
                o.ended = Some(why);
                self.menu.net().leave();
            }
        }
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
        }
    }

    /// The names of the regiment types of Conquest's table, or the Field
    /// Battle one's.
    fn unit_names(&self, conquest: bool) -> &[String] {
        if conquest == self.play.roster_table() {
            &self.units.names
        } else {
            &self.other_units.names
        }
    }

    /// Make the lobby map `key` names and put it on screen.
    fn use_map(&mut self, key: MapKey) {
        self.map_key = Some(key);
        self.show_map(key, make_map(key));
    }

    /// Draw `map` as the ground, the minimap and the scenery (`key` seeds
    /// the trees). [`Game::use_map`] gives it the map `key` makes; a replay
    /// recorded on an older map maker gives it the map drawn from its
    /// stored ground, and then leaves `map_key` unset so the next match
    /// makes its own map again.
    fn show_map(&mut self, key: MapKey, map: Arc<Map>) {
        self.heightmap = map;
        self.decks_key = (0, 0);
        self.dam_layout = dam_kit::DamLayout::default();
        self.ramp_rows = ramp_kit::RampRows::default();
        self.wall_lines_key = 0;
        logln!(
            "grubcraft: switching to {} (seed {:x}, {} tiles)",
            key.name(),
            self.seed,
            self.heightmap.tiles
        );
        let hm = &self.heightmap;
        tagged_alloc::scope(Tag::Render, || {
            set_terrain(&mut self.renderer, hm);
        });
        // The renderer's land is bare again.
        self.land.reset();
        self.scars.reset();
        self.river_picture.reset();
        self.river_watch.reset();
        self.hud.set_terrain(hm);
        self.camera.map_size = hm.tiles as f32;
        let nav = hm.sim_nav_costs();
        self.blocked_marks = blocked_marks(&nav, hm.tiles);
        // A Conquest map's trees are the same in every match on it, and on
        // every machine; a Field Battle map's follow its seed.
        let trees = match key {
            MapKey::Field(k) => k.seed,
            MapKey::Conquest { choice, seed, .. } => seed ^ choice as u64,
        };
        self.scenery = tagged_alloc::scope(Tag::Render, || {
            scenery::Scenery::new(&self.heightmap, trees, &self.scenery_models)
        });
        self.renderer.set_canopy(&self.scenery.canopy());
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

    /// Raise and deploy every side's army for a lobby Field Battle, and put
    /// a mind in charge of each AI player. Armies are a fixed mix from the
    /// faction's roster until production arrives (docs/06-game-modes.md).
    fn set_out_battle(&mut self, setup: &MatchStart) {
        let set = tagged_alloc::scope(Tag::Ai, || {
            battle::set_out(
                setup,
                &self.units.stats,
                &self.units.factions,
                &self.units.points,
                &self.units.heroes,
                &terrain_view::field_starts(&self.heightmap, setup.players.len()),
                self.seed ^ self.matches.wrapping_mul(0x9E37_79B9_7F4A_7C15),
                self.online.as_ref().is_none_or(|o| o.host),
                &mut self.minds,
                &mut self.human_orders,
            )
        });
        for m in self.minds.iter() {
            logln!(
                "grubcraft: {} plays {}",
                m.summary(),
                party_name(&set.parties, m.party())
            );
        }
        self.seat(set.parties, set.me, setup);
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

    /// Seat `parties` for a lobby match, this machine playing `me`, and
    /// note them in the recording.
    fn seat(&mut self, parties: Vec<Party>, me: PlayerId, setup: &MatchStart) {
        self.parties = parties;
        self.sandbox.side = me;
        self.battle = Some(Battle::new(Some(me)));
        let unit_names = self.units.names.clone();
        if let Some(rec) = &mut self.recording {
            let header = rec.recorder.header_mut();
            header.build = online::version();
            header.data_hash = self.data_hash;
            header.players = replays::players(&self.parties);
            header.recorded_by = Some(me);
            header.map = Some(setup.settings.map as u8);
            header.map_maker = Some(gc_map::MAP_MAKER);
            header.unit_names = unit_names;
        }
    }

    /// Seat every side of a lobby Conquest match and, on the host (or
    /// alone), put each one's start buildings and workers on the field and
    /// a Conquest mind in charge of each AI player (their orders travel in
    /// the turns like anyone's).
    fn set_out_conquest(&mut self, setup: &MatchStart) {
        let me = setup
            .local_player
            .min(setup.players.len().saturating_sub(1)) as PlayerId;
        self.seat(
            setup.players.iter().map(battle::party_of).collect(),
            me,
            setup,
        );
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
            let roll = self.seed ^ self.matches.wrapping_mul(0x9E37_79B9_7F4A_7C15);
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
            for m in self.minds.iter() {
                logln!(
                    "grubcraft: {} plays {}",
                    m.summary(),
                    party_name(&self.parties, m.party())
                );
            }
        }
        // Look over your start; in a Siege, your hall, which stands at
        // the keep or the attackers' camp rather than a start.
        let hall = siege
            .then(|| self.world.structures())
            .flatten()
            .and_then(|s| {
                let main = |v: &gc_sim::structures::StructureView| {
                    (s.buildings().get(usize::from(v.building)))
                        .is_some_and(|b| b.role == gc_sim::structures::Role::Main)
                };
                s.iter().find(|v| v.owner == me && main(v))
            })
            .map(|v| from_fx_vec(v.centre()));
        let focus = hall.or_else(|| {
            (conquest::player_starts(&self.heightmap, setup.players.len()).get(usize::from(me)))
                .map(|&(x, y)| Vec2::new(x as f32 + 0.5, y as f32 + 0.5))
        });
        let focus = focus.unwrap_or(Vec2::splat(self.heightmap.tiles as f32 / 2.0));
        self.camera.focus = focus;
        self.camera.focus_height = self.heightmap.height_at(focus.x, focus.y);
        self.start_zoom(80.0);
    }

    /// Seat the sides of a restaged battle as they were named in its
    /// Conquest match, this machine taking `me` and computer players the
    /// rest, and set its armies out as they stood (the first turn's
    /// `SpawnCopy` orders).
    fn set_out_restage(&mut self, r: Restaging) {
        let parties = replays::parties(&r.replay.header);
        self.parties = if parties.is_empty() {
            sandbox_parties()
        } else {
            parties
        };
        self.sandbox.side = r.me;
        self.battle = Some(Battle::new(Some(r.me)));
        let unit_names = self.units.names.clone();
        if let Some(rec) = &mut self.recording {
            let header = rec.recorder.header_mut();
            header.build = online::version();
            header.data_hash = self.data_hash;
            header.players = replays::players(&self.parties);
            header.recorded_by = Some(r.me);
            header.map = r.replay.header.map;
            header.map_maker = Some(gc_map::MAP_MAKER);
            header.unit_names = unit_names;
            header.restaged = true;
        }
        let roll = self.seed ^ self.matches.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for side in gc_match::restage::sides(&r.orders) {
            if side == r.me {
                continue;
            }
            let faction = (self.parties.get(usize::from(side)))
                .and_then(|p| p.faction)
                .unwrap_or(gc_data::Faction::EmberClans);
            let mind = battle::field_mind(side, faction, gc_ai::Difficulty::General, roll);
            logln!(
                "grubcraft: {} plays {} in the restaged battle",
                mind.summary(),
                party_name(&self.parties, side)
            );
            self.minds.add(mind);
        }
        self.human_orders.extend_from_slice(&r.orders);
        self.camera.focus = r.centre;
        self.camera.focus_height = self.heightmap.height_at(r.centre.x, r.centre.y);
        self.start_zoom(90.0);
    }

    /// Set up watching `replay`: everyone's regiments in view, the sides
    /// named as they were, the camera over the armies.
    fn watch(&mut self, replay: Arc<gc_replay::Replay>, stats_before: Vec<UnitStats>) {
        let parties = replays::parties(&replay.header);
        if !parties.is_empty() {
            self.parties = parties;
        }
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
            title: replays::title(&replay.info()),
            replay,
            stats_before,
            diverged_at: None,
            winding: None,
        });
        // `GC_WATCH_FROM=SECONDS`: a developer's convenience for looking at
        // a late moment of a long match.
        let from = std::env::var("GC_WATCH_FROM").ok();
        if let Some(s) = from.and_then(|v| v.parse::<u32>().ok()) {
            self.wind_replay(s.saturating_mul(gc_sim::TICKS_PER_SECOND));
        }
        // A replay is a film: the director frames it until the viewer moves.
        if !self.hold_camera {
            self.director.start(&self.camera);
        }
    }
}
