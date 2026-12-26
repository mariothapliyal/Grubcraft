//! Opening the window and everything behind it, and the memory readings
//! taken on the way.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gc_ai::Minds;
use gc_art::files::Apart;
use gc_map::Map;
use gc_match::{battle, terrain_view};
use gc_net::{Lan, Shared};
use gc_platform::tagged_alloc::Tag;
use gc_platform::thread::spawn_named;
use gc_platform::{logln, tagged_alloc};
use gc_render::Renderer;
use gc_sim::{Capacities, MatchSetup, World};
use gc_ui::{Menu, Network, Screen, Settings, Ui, UiInput};
use glam::Vec2;
use winit::dpi::LogicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use super::*;
use crate::art::Art;
use crate::art_ahead::Ahead;
use crate::camera::RtsCamera;
use crate::convert::mb;
use crate::map_keys::{
    baked_ground, battle_map, battle_map_hash, blocked_marks, make_drill, make_map,
};
use crate::map_picture;
use crate::match_setup::{MatchKind, Play, UnitTable, WatchFrom};
use crate::match_thread::MatchThread;
use crate::options::Options;
use crate::puppets::Puppets;
use crate::selection::Picked;

/// Process memory recorded at startup milestones, to see what each costs.
#[derive(Default)]
pub(crate) struct MemoryTimeline(Vec<(&'static str, Option<u64>)>);

/// `--hidden-frames`: when the window was hidden, at which frame, and the
/// process memory then and halfway through. The smoke run judges growth
/// over the second half: on Windows' software GPU the working set is
/// still settling from the drawn frames for a while after they stop
/// (+300 MB over the first hidden frames, November 2026). Each reading
/// waits for the GPU to catch up first ([`gc_render::Renderer::wait_idle`]).
pub(crate) struct HiddenCheck {
    pub(crate) since: Instant,
    pub(crate) from: u64,
    pub(crate) before: Option<u64>,
    pub(crate) halfway: Option<u64>,
}

/// How long the event loop waits after a frame that drew nothing, rather
/// than asking for the next at once: a hidden Mac window skips every frame
/// straight away, which spun a core at thousands of frames a second (see
/// `Renderer::skip`). A 60th of a second keeps the match (and an online
/// game's turns) going at the same pace.
pub(crate) const SKIPPED_FRAME_PAUSE: Duration = Duration::from_millis(16);

/// The frame `--gpu-times` starts its averages from.
pub(crate) const GPU_TIMES_FROM: u64 = 20;

impl MemoryTimeline {
    /// Also logged as it happens, so a run that hangs shows how far it got.
    pub(crate) fn mark(&mut self, stage: &'static str) {
        let current = gc_platform::memory::process_memory().current;
        if let Some(bytes) = current {
            logln!("memory at {stage}: {:.1} MB", mb(bytes as usize));
        }
        self.0.push((stage, current));
    }

    pub(crate) fn print(&self) {
        eprintln!("process memory by stage (MB, change from previous):");
        let mut prev: Option<u64> = None;
        for (stage, bytes) in &self.0 {
            match (bytes, prev) {
                (Some(b), Some(p)) => {
                    let delta = (*b as f64 - p as f64) / (1024.0 * 1024.0);
                    eprintln!("  {stage:<26} {:>8.1}  ({delta:+.1})", mb(*b as usize));
                }
                (Some(b), None) => eprintln!("  {stage:<26} {:>8.1}", mb(*b as usize)),
                (None, _) => eprintln!("  {stage:<26}        ?"),
            }
            prev = *bytes;
        }
    }
}

#[derive(Default)]
pub(crate) struct App {
    pub(crate) opts: Option<Options>,
    pub(crate) running: Option<Running>,
    pub(crate) memory_timeline: MemoryTimeline,
}

impl App {
    pub(crate) fn start(
        &mut self,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let opts = self.opts.as_ref().expect("options");
        let attrs = Window::default_attributes()
            .with_title("Grubcraft")
            .with_inner_size(LogicalSize::new(1280.0, 760.0));
        let window = Arc::new(event_loop.create_window(attrs)?);
        let size = window.inner_size();
        self.memory_timeline.mark("window open");

        // While the graphics get ready, other threads make the first map and
        // read the art. The game opens on the map a two-player battle from a
        // new lobby would be on, or on one opened with `--map`.
        let first_key = battle_map(
            &gc_ui::lobby::LobbySettings {
                map_seed: opts.seed,
                ..Default::default()
            },
            2,
        );
        let given = opts.map.clone();
        let map = spawn_named(Tag::Map, "first map", move || match &given {
            Some(def) => Arc::new(Map::from_def(def)),
            None => make_map(first_key),
        })?;
        let loaded = spawn_named(Tag::Assets, "art", models::load_all)?;

        // The Graphics preset the game starts at picks which of the world
        // shader's two texts its pipelines are made from first (the other is
        // made only if the tier ever needs it).
        let settings = gc_ui::settings::settings_path()
            .as_deref()
            .map_or_else(Settings::default, Settings::load);
        let preset = opts.quality.unwrap_or(settings.graphics);
        let quality = gc_render::Quality {
            clarity: settings.clarity,
            ..crate::resolution::drawn(preset, 0)
        };
        let render_options = gc_render::RendererOptions {
            first_tier: quality.tier,
            halve_maps: crate::resolution::halve_maps(preset),
            ..opts.render
        };
        let mut renderer = tagged_alloc::scope(Tag::Render, || {
            pollster::block_on(Renderer::new(
                window.clone(),
                size.width,
                size.height,
                render_options,
            ))
        })?;
        self.memory_timeline.mark("gpu device + pipelines");
        if let Some(scale) = opts.world_scale {
            renderer.set_world_scale(scale);
        }
        let mut apart_faults = Vec::new();
        // The Graphics preset is known now: on Ultra the ground textures go
        // to the GPU before the first map, not on the first frame of it.
        {
            let factions = models::apart(Apart::FactionGround, &mut apart_faults);
            let factions = factions.as_ref().and_then(|pack| {
                models::faction_ground(pack.bytes())
                    .map_err(|e| logln!("grubcraft: faction ground off: {e}"))
                    .ok()
            });
            renderer.set_ground_pack(
                models::load_ground()
                    .map_err(|e| logln!("grubcraft: Ultra ground off: {e}"))
                    .ok(),
                factions.as_ref(),
            );
            if !renderer.set_ui_portraits(crate::data::load_portraits(&mut apart_faults)) {
                logln!("grubcraft: portraits off: the embedded atlas can't be read");
            }
            renderer.set_detail(
                models::load_detail_ultra()
                    .map_err(|e| logln!("grubcraft: Ultra detail off: {e}"))
                    .ok(),
            );
            let tier = quality.tier;
            if let Err(e) = models::set_effect_sheets(&mut renderer, tier, &mut apart_faults) {
                logln!("grubcraft: effect sheets off: {e}");
            }
            renderer.set_quality(&quality);
        }
        let heightmap = map.join().map_err(|_| "the map could not be made")?;
        self.memory_timeline.mark("map generated");

        let game_data = data::load();
        let detail = models::load_detail()
            .map_err(|e| logln!("grubcraft: surface detail off: {e}"))
            .ok();
        // Kept only until `Art` has read what it needs of them.
        let mut art_faults = Vec::new();
        let loaded = (loaded.join())
            .unwrap_or_else(|_| Err("reading them went wrong".into()))
            .and_then(|mut all| {
                self.memory_timeline.mark("models read");
                art_faults.append(&mut all.faults);
                all.show(&mut renderer, detail.as_ref())?;
                Ok(all)
            })
            .inspect_err(|e| logln!("grubcraft: soldier models off: {e}"))
            .ok();
        // A match with art files missing would have soldiers nobody sees: the
        // menu says so, and starts none.
        let playable = art_faults.is_empty() && loaded.as_ref().is_some_and(models::Loaded::joined);
        let files_off = !art_faults.is_empty();
        let models = loaded.as_ref().and_then(models::Loaded::models);
        let units = UnitTable::of(game_data.units.iter(), models.as_ref());
        let mut other_units = UnitTable::of(conquest::unit_records(&game_data), models.as_ref());
        let creep_count = game_data.creeps.len();
        other_units.roles = (game_data.conquest_units.iter())
            .map(|u| army_shape::role_of(u.class()))
            .chain(std::iter::repeat_n(
                army_shape::role_of(gc_data::conquest::Class::Monster),
                creep_count,
            ))
            .collect();
        other_units.undead = (game_data.conquest_units.iter())
            .map(|u| u.flags & gc_data::conquest::UNIT_UNDEAD != 0)
            .chain(std::iter::repeat_n(false, creep_count))
            .collect();
        other_units.breakers = (game_data.conquest_units.iter())
            .map(|u| conquest::unit_of(u).breaker)
            .chain(std::iter::repeat_n(
                gc_sim::structures::Breaker::Regiment,
                creep_count,
            ))
            .collect();
        // A Field Battle army buys roster troops at points from their cost.
        other_units.points = (0..game_data.conquest_units.len())
            .map(|at| roster::field_points(game_data.conquest_units, at))
            .chain(std::iter::repeat_n(0, creep_count))
            .collect();
        other_units.heroes = (game_data.conquest_units.iter())
            .map(roster::hero_type)
            .chain(std::iter::repeat_n(gc_ai::army::HeroType::No, creep_count))
            .collect();
        let viewer_entries = models.as_ref().map(viewer::Entries::new);
        let building_table = buildings::Table::new(&game_data);
        let art_ahead = (loaded.as_ref().zip(models.as_ref()))
            .map(|(all, models)| {
                let roster = game_data.conquest_units.len();
                Ahead::new(all, models, &building_table, &other_units, roster)
            })
            .unwrap_or_default();
        let art = models.map(|models| Art::new(&models, &building_table, opts.lod));
        let village = loaded.map(|all| all.village);
        art_faults.append(&mut apart_faults);
        self.memory_timeline.mark("models uploaded");
        // gc_data and the lobby list the factions in the same order. A
        // Field Battle plays on the roster table, every faction's full
        // roster; the Army screen hides the types that cost 0 points.
        let roster: Vec<gc_ui::lobby::RosterUnit> = game_data
            .conquest_units
            .iter()
            .zip(&other_units.names)
            .zip(&other_units.points)
            .map(|((u, name), &points)| gc_ui::lobby::RosterUnit {
                name: name.clone(),
                faction: u.faction(),
                points,
                hero: u.hero(),
            })
            .collect();
        let capacities = Capacities::default();
        let nav = tagged_alloc::scope(Tag::Map, || heightmap.sim_nav_costs());
        let blocked_marks = blocked_marks(&nav, heightmap.tiles);
        let scenery_models = scenery::load(&mut renderer, village.as_ref(), &mut art_faults)
            .unwrap_or_else(|e| {
                logln!("grubcraft: scenery off: {e}");
                scenery::SceneryModels::default()
            });
        let scenery = tagged_alloc::scope(Tag::Render, || {
            // The showroom stands on bare ground, with no trees in the way.
            if opts.showroom.is_some() {
                scenery::Scenery::empty(&scenery_models)
            } else {
                scenery::Scenery::new(&heightmap, opts.seed, &scenery_models)
            }
        });
        tagged_alloc::scope(Tag::Render, || {
            renderer.set_terrain(baked_ground(&heightmap, &scenery.canopy()));
        });
        let (world, prev_positions, pending) = tagged_alloc::scope(Tag::Sim, || {
            let mut world = World::new(&MatchSetup {
                seed: opts.seed,
                capacities,
                units: &units.stats,
                map_tiles: heightmap.tiles,
                nav: &nav,
                teams: &[],
                ground: heightmap.ground(),
                champions: false,
                sky: gc_sim::Sky::STILL,
                generals: true,
            });
            // The sandbox is where buildings can be tried so far.
            if opts.sandbox {
                building_table.conquer(&mut world);
            }
            (
                world,
                vec![None; capacities.regiments as usize],
                Vec::with_capacity(1024),
            )
        });
        let drill = (!opts.sandbox && opts.showroom.is_none())
            .then(|| make_drill(opts.seed, heightmap.tiles));
        let minds = tagged_alloc::scope(Tag::Ai, || {
            Minds::new(terrain_view::ai_terrain(&heightmap, &nav)).live()
        });

        let start = heightmap.start_positions().first().copied();
        let start = start.unwrap_or(Vec2::splat(heightmap.tiles as f32 * 0.25));
        let mut camera = RtsCamera::new(heightmap.tiles as f32, start + Vec2::new(10.0, 20.0));
        camera.focus_height = heightmap.height_at(camera.focus.x, camera.focus.y);
        camera.aspect = renderer.aspect_ratio();
        let showroom = art.as_ref().and_then(|a| {
            let models = opts.showroom.clone()?;
            Some(showroom::Showroom::new(
                models,
                &a.heights(),
                Vec2::splat(heightmap.tiles as f32 / 2.0),
                opts.showroom_clip,
            ))
        });

        self.memory_timeline.mark("simulation world");
        let info = renderer.adapter_info();
        gc_platform::diag::set_context(
            "gpu",
            format!("{} ({:?}, {:?})", info.name, info.backend, info.driver),
        );
        gc_platform::diag::set_context("data hash", format!("{:016x}", game_data.short_hash()));
        logln!(
            "grubcraft: {} via {:?}, {}x{} pixels, frame latency {}, render scale {}, draw {}",
            info.name,
            info.backend,
            size.width,
            size.height,
            opts.render.frame_latency,
            opts.render.render_scale,
            match (opts.render.draw_terrain, opts.render.draw_blocks) {
                (true, true) => "all",
                (true, false) => "terrain",
                (false, true) => "blocks",
                (false, false) => "none",
            }
        );
        logln!(
            "grubcraft: game data {:016x}, {} unit types ({})",
            game_data.short_hash(),
            game_data.units.len(),
            game_data
                .units
                .iter()
                .map(gc_data::UnitRecord::name)
                .collect::<Vec<_>>()
                .join(", ")
        );

        assert!(!opts.crash_test, "--crash-test: a deliberate panic");

        let mut hud_state = hud::HudState::default();
        hud_state
            .map
            .set_ground(map_picture::MapGround::new(&heightmap));
        // An empty-field sandbox starts with the Place panel open.
        hud_state.placer = opts.sandbox;
        let settings_path = gc_ui::settings::settings_path();
        let settings = settings_path
            .as_deref()
            .map_or_else(Settings::default, Settings::load);
        let volumes = sounds::Volumes::of_settings(&settings);
        let lan = Lan::new(gc_net::Identity {
            version: online::version(),
            data_hash: game_data.short_hash(),
            map_hash: battle_map_hash,
        });
        let updater = updater::Updater::new(settings.check_for_updates, &art_faults);
        let mut menu = Menu::new(
            Shared::new(lan),
            settings,
            settings_path,
            &online::version(),
        );
        menu.set_roster(roster);
        // (Only a seed asked for: the lobby otherwise keeps the last one.)
        if opts.seed != gc_ui::lobby::DEFAULT_MAP_SEED {
            menu.set_host_map_seed(opts.seed);
        }
        if !playable {
            logln!("grubcraft: models off: no match starts without the art");
            menu.set_no_matches(Some(if !files_off {
                "Matches are off: the art could not be loaded. The log says why."
            } else if updater.can_repair() {
                "Matches are off until the missing art files are back."
            } else {
                "No art, no matches: run scripts/art-files.py fetch."
            }));
        }
        let show_menu = !playable
            || opts.menu.unwrap_or(
                opts.frames.is_none()
                    && opts.battle.is_none()
                    && opts.conquest.is_none()
                    && opts.watch.is_none(),
            );
        let sounds = if opts.audio {
            tagged_alloc::scope(Tag::Audio, || {
                sounds::Sounds::start(capacities.regiments as usize, volumes)
            })
        } else {
            None
        };

        let now = Instant::now();
        let caps = resolution::Capabilities::probe(
            renderer.can_time_passes(),
            renderer.is_software(),
            renderer.reads_bc_textures(),
        );
        self.running = Some(Running {
            window,
            renderer,
            atmosphere: atmosphere::Atmosphere::new(opts.look, opts.air)
                .with_weather(opts.weather)
                .with_season(opts.season),
            cinema: cinema::Cinema::default(),
            was_deploying: false,
            director: director::Director::default(),
            start_distance: opts.distance,
            camera,
            ride: None,
            look_grabbed: false,
            person_free: false,
            steer_in: steer_input::SteerInput::new(),
            wheel: army_wheel::Wheel::new(),
            predict: steer_predict::Predictor::new(),
            person_clock: Instant::now(),
            person_down: [false; 3],
            person_t: None,
            person_lead: Vec2::ZERO,
            fx: take_command::PersonFx::default(),
            heightmap,
            map_key: opts.map.is_none().then_some(first_key),
            world,
            drill,
            minds,
            thread: MatchThread::new(),
            parties: sandbox_parties(),
            battle: None,
            matches: 0,
            pending,
            human_orders: Vec::with_capacity(64),
            execute_armed: None,
            zone_look: None,
            prev_positions,
            alpha: 1.0,
            instances: Vec::with_capacity(gc_render::MAX_BOX_INSTANCES),
            puppets: Puppets::new(capacities.regiments as usize, MAX_CORPSES),
            said_left_out: false,
            effects: effects::Field::new(opts.fx),
            spells: crate::spells::Spells::default(),
            husks: crate::cocoon::Husks::default(),
            wakes: Vec::new(),
            lights: lights::Lights::default(),
            haze: haze::Haze::default(),
            ambient: ambient::Ambient::new(opts.fell_demo, opts.hamlet_demo),
            arrows: field::Arrows::new(field::MAX_STUCK),
            siege: siege::Siege::new(capacities.regiments as usize),
            breaches: siege_ui::Breaches::default(),
            holding_names: Default::default(),
            titles: siege_titles::Titles::default(),
            opening: None,
            // A measured run (`--frames`) has no opening, unless a
            // screenshot asks for one.
            opens: opts.frames.is_none() || std::env::var_os("GC_OPENING_AT").is_some(),
            opening_held: std::env::var("GC_OPENING_AT")
                .ok()
                .and_then(|v| v.parse().ok()),
            skip_release: None,
            gate_swings: buildings::GateSwings::default(),
            aftermath: aftermath::Aftermath::default(),
            ruin_clock: 0.0,
            siege_scene: None,
            gate_scene: None,
            wall_scene: None,
            bridge_scene: None,
            decks: bridge_span::Decks::default(),
            dam_layout: dam_kit::DamLayout::default(),
            ramp_rows: ramp_kit::RampRows::default(),
            decks_key: (0, 0),
            wall_lines: wall_lines::WallLines::default(),
            wall_anchors: wall_lines::Anchors::default(),
            wall_lines_key: 0,
            ditches: ditch_kit::Ditches::default(),
            art,
            art_ahead,
            viewer_entries,
            commander: false,
            volleys: vec![Default::default(); capacities.regiments as usize],
            units,
            own_tables: None,
            other_units,
            play: Play::Field,
            buildings: Arc::new(building_table),
            // The showroom hides the panel (H shows it).
            sandbox: Sandbox {
                ..Sandbox::new(opts.sandbox)
            },
            selected: Picked::default(),
            idle_from: None,
            formation_pick: None,
            shown_formation: None,
            army_shapes: army_shape::shapes_path()
                .map_or_else(army_shape::ArmyShapes::default, |p| {
                    army_shape::ArmyShapes::load(&p)
                }),
            group: Vec::with_capacity(64),
            group_commands: Vec::with_capacity(64),
            last_brigade: 0,
            boxed: Vec::with_capacity(64),
            control_groups: Default::default(),
            armies: Default::default(),
            army_plan: None,
            road: Vec::new(),
            road_on: false,
            road_preview: None,
            columns: Vec::new(),
            last_group_key: None,
            last_right: None,
            hands: Default::default(),
            attack_mark: None,
            attack_warn: None,
            parley: None,
            parley_cache: None,
            folk: Default::default(),
            rob: None,
            company: None,
            hired_names: Vec::new(),
            hamlet_memory: Default::default(),
            order_marks: Vec::new(),
            sim_clock: Duration::ZERO,
            speed: NORMAL_SPEED,
            paused: false,
            last_frame: now,
            started: now,
            input: Input {
                focused: true,
                ..Default::default()
            },
            stats: Stats {
                frames: 0,
                window_frames: 0,
                window_start: now,
                frame_max: Duration::ZERO,
                tick_time: Duration::ZERO,
                tick_max: Duration::ZERO,
                ticks: 0,
                tick_waited: Duration::ZERO,
                ai_time: Duration::ZERO,
                clock: Default::default(),
            },
            overlay: opts.overlay,
            opts_gpu_times: opts.gpu_times,
            quality_override: opts.quality,
            auto_resolution: (opts.world_scale.is_none() && !opts.gpu_times)
                .then(resolution::AutoResolution::default),
            governor: resolution::Governor::default(),
            governed_preset: None,
            no_governor: opts.no_governor,
            caps,
            graphics_told: None,
            lens: false,
            blocked_marks,
            occluders: Vec::new(),
            show_blocked: false,
            scenery,
            scenery_models,
            showroom,
            viewer: None,
            viewer_scroll: 0.0,
            guide: None,
            chronicle: gc_match::chronicle::Chronicle::default(),
            post_game: None,
            war_scroll: None,
            post_game_targets: Vec::new(),
            post_game_due: None,
            siege_start: None,
            post_game_auto: false,
            guide_scroll: 0.0,
            turn_scroll: 0.0,
            tip_book: guide_data::tip_book(),
            blurb_book: guide_data::blurb_book(),
            reveal_all: false,
            fog: Default::default(),
            camp_memory: Default::default(),
            settled_sites: Vec::new(),
            river_watch: Default::default(),
            river_picture: Default::default(),
            land: Default::default(),
            yards: Default::default(),
            scars: Default::default(),
            tracks: Default::default(),
            known: Default::default(),
            last_seen: Default::default(),
            data_label: format!(
                "{:016x}   {} unit types",
                game_data.short_hash(),
                game_data.units.len()
            ),
            memory_timeline: std::mem::take(&mut self.memory_timeline),
            hidden_check: None,
            resume_at: None,
            frame_due: None,
            played_at: Instant::now(),
            refresh: None,
            fullscreen: false,
            seed: opts.seed,
            capacities,
            menu,
            ui: Ui::new(),
            ui_input: UiInput::default(),
            ui_quads: Vec::with_capacity(512),
            hud: hud_state,
            loading: None,
            shelf: unfinished::Shelf::default(),
            menu_open: show_menu,
            updater,
            match_started: !show_menu,
            theme_of_side: None,
            online: None,
            talk: crate::talk::Talk::default(),
            recording: None,
            watching: None,
            still_at: std::env::var("GC_STILL_AT")
                .ok()
                .and_then(|v| v.parse::<u64>().ok()),
            fell_at: std::env::var("GC_FELL_AT")
                .ok()
                .and_then(|v| v.parse::<u64>().ok()),
            play_from: std::env::var("GC_PLAY_FROM")
                .ok()
                .and_then(|v| v.parse::<u32>().ok())
                .map(|s| s.saturating_mul(gc_sim::TICKS_PER_SECOND)),
            hold_camera: std::env::var_os("GC_HOLD_CAMERA").is_some(),
            sky_news: sky_news::SkyNews::default(),
            coach: coach::Coach::default(),
            debris_told: None,
            jam_told: None,
            ice_told: None,
            data_hash: game_data.short_hash(),
            quit: false,
            sounds,
            replay_list: None,
            map_previews: map_preview::MapPreviews::new(),
            data: game_data,
        });
        if let Some(r) = self.running.as_mut() {
            r.fresh_puppets();
            r.repaint_parties();
            r.menu.set_in_match(r.match_started);
            r.look_for_unfinished();
            if !playable {
                return Ok(());
            }
            if let Some(unit) = &opts.viewer {
                r.open_viewer(unit);
            }
            if opts.host || opts.join.is_some() {
                let me = r.menu.profile();
                let result = match &opts.join {
                    Some(addr) => r.menu.net().join(&me, addr, &opts.password),
                    None => r.menu.net().host(
                        &me,
                        gc_ui::lobby::LobbySettings {
                            map_seed: opts.seed,
                            ..Default::default()
                        },
                        &opts.password,
                    ),
                };
                match result {
                    Ok(()) => r.menu.show(Screen::Lobby),
                    Err(e) => logln!("grubcraft: {e}"),
                }
            }
            if let Some(level) = opts.battle {
                let mut setup =
                    battle::quick_battle(level, r.menu.settings(), opts.seed, opts.players);
                opts.set_sky(&mut setup);
                r.start_match_now(MatchKind::Battle(setup));
            }
            if let Some(path) = &opts.watch {
                match gc_replay::Replay::load(path) {
                    Ok(replay) => {
                        match r.cannot_show(&replay) {
                            None => {
                                let replay = Arc::new(replay);
                                let from = watch_from();
                                r.start_match_now(MatchKind::Replay { replay, from });
                            }
                            Some(why) => {
                                logln!("grubcraft: can't watch {}: {why}", path.display());
                                // Main clears the message: tell it once the menu is open.
                                r.open_menu();
                                r.menu.tell(why);
                            }
                        }
                    }
                    Err(e) => {
                        logln!("grubcraft: can't open {}: {e}", path.display());
                        // Main clears the message: tell it once the menu is open.
                        r.open_menu();
                        r.menu.tell(format!("Can't open that replay: {e}"));
                    }
                }
            }
            // `GC_SELF_PLAY=1`: a dev knob, to watch a whole match.
            let self_play = std::env::var_os("GC_SELF_PLAY").is_some_and(|v| v == "1");
            if let Some(choice) = opts.conquest {
                let mut setup = conquest::quick_conquest(choice, r.menu.settings(), opts.seed);
                opts.set_sky(&mut setup);
                if self_play {
                    setup.players[0].kind = gc_ui::lobby::SlotKind::Ai;
                }
                r.start_match_now(MatchKind::Battle(setup));
            }
            // `GC_SIEGE=MAP[:defend]`, a dev knob for screenshots: a Siege
            // against one computer player, on map MAP of the lobby's list.
            if let Ok(knob) = std::env::var("GC_SIEGE") {
                let mut parts = knob.split(':');
                let map = parts.next().and_then(|m| m.parse().ok()).unwrap_or(0);
                let defend = parts.next() == Some("defend");
                let mut setup = conquest::quick_siege(map, defend, r.menu.settings(), opts.seed);
                opts.set_sky(&mut setup);
                if self_play {
                    let me = setup.local_player;
                    setup.players[me].kind = gc_ui::lobby::SlotKind::Ai;
                }
                r.start_match_now(MatchKind::Battle(setup));
            }
            if opts.siege {
                r.start_match_now(MatchKind::Sandbox { roster: true });
                r.siege_scene = Some(0);
            }
            if opts.wall_scene {
                // In a Conquest match (`--conquest`), so its soldiers man walls.
                if opts.conquest.is_none() {
                    let setup = conquest::quick_conquest(0, r.menu.settings(), opts.seed);
                    r.start_match_now(MatchKind::Battle(setup));
                }
                r.wall_scene = Some(0);
            }
            if opts.bridge_scene {
                if opts.conquest.is_none() {
                    let setup = conquest::quick_conquest(0, r.menu.settings(), opts.seed);
                    r.start_match_now(MatchKind::Battle(setup));
                }
                r.bridge_scene = Some((0, [Vec2::ZERO; 2]));
            }
            if let Some(n) = opts.gate_march {
                r.start_match_now(MatchKind::Sandbox { roster: true });
                r.gate_scene = Some((0, n));
            }
        }
        Ok(())
    }
}

/// `GC_WATCH_FROM=SECONDS`: a developer's convenience for looking at a late
/// moment of a long match.
fn watch_from() -> Option<WatchFrom> {
    let secs = std::env::var("GC_WATCH_FROM").ok()?.parse::<u32>().ok()?;
    Some(WatchFrom {
        tick: secs.saturating_mul(gc_sim::TICKS_PER_SECOND),
        centre: None,
    })
}
