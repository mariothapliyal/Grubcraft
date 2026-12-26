//! Making a match. The long part (the map, the world, the trees, a saved
//! match played on to where it stopped) needs nothing the frame owns and
//! runs on a thread of its own, while the window shows the loading screen
//! (`gc_ui::loading`) and the network is kept up. The short part puts what
//! was made on screen between two frames (`match_setup`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;

use gc_ai::Minds;
use gc_data::GameData;
use gc_map::Map;
use gc_match::{battle, restage, terrain_view};
use gc_platform::logln;
use gc_platform::tagged_alloc::{self, Tag};
use gc_platform::thread::{spawn_named, spawn_scoped_tagged};
use gc_render::{BakedTerrain, BoxInstance};
use gc_replay::Replay;
use gc_sim::{Capacities, MatchSetup, PlayerCommand, PlayerId, UnitStats, World};
use gc_ui::Network;
use gc_ui::draw::MapPicture;
use gc_ui::loading::{Along, Card, Seat};
use gc_ui::lobby::{GameMode, LobbySettings, MatchStart, SlotKind};
use gc_ui::omens::{Omen, OmenSetting};
use glam::Vec2;

use crate::ambient::{Caravans, Hamlets};
use crate::map_keys::{baked_ground, blocked_marks};
use crate::map_picture::MapGround;
use crate::match_setup::{MatchKind, Play, Recording};
use crate::past::Past;
use crate::scenery::{Scenery, SceneryModels};
use crate::{
    MapKey, Running, buildings, conquest, hud, load_tips, make_map, replays, siege_plan,
    team_colors,
};

/// What a match is made from, gathered from the game as it stands.
pub(crate) struct Brief {
    pub(crate) kind: MatchKind,
    pub(crate) play: Play,
    /// Whether it is played over the network.
    pub(crate) networked: bool,
    /// The regiment types it plays with.
    pub(crate) units: Vec<UnitStats>,
    /// Its world's seed.
    pub(crate) seed: u64,
    /// The map on screen, which it is played on unless `new_map` says so.
    pub(crate) map: Arc<Map>,
    pub(crate) map_key: Option<MapKey>,
    pub(crate) new_map: Option<MapKey>,
    /// Whether the map on screen has to be drawn again all the same.
    pub(crate) redraw: bool,
    pub(crate) capacities: Capacities,
    pub(crate) buildings: Arc<buildings::Table>,
    pub(crate) data: GameData<'static>,
    pub(crate) scenery: SceneryModels,
    /// Where it is recorded.
    pub(crate) replays: PathBuf,
    /// A Siege's start before its players were put on two sides, for its
    /// second round.
    pub(crate) siege_start: Option<MatchStart>,
}

/// A match made, for [`Running::install`].
pub(crate) struct Made {
    pub(crate) kind: MatchKind,
    pub(crate) play: Play,
    pub(crate) networked: bool,
    pub(crate) seed: u64,
    pub(crate) map: Arc<Map>,
    /// The lobby map it is drawn from (`None`: from a replay's own ground).
    pub(crate) map_key: Option<MapKey>,
    /// The pictures of the map, unless they are on screen already.
    pub(crate) land: Option<Land>,
    /// The map's fingerprint, for a network match to compare.
    pub(crate) map_hash: Option<u64>,
    /// What to tell the player as it begins: about a replay's map, or the
    /// match's Omen.
    pub(crate) map_note: Option<String>,
    pub(crate) world: World,
    pub(crate) recording: Option<Recording>,
    pub(crate) minds: Minds,
    /// What was seen on the way to where it starts, when that is not its
    /// first tick.
    pub(crate) past: Option<Past>,
    pub(crate) restaged: Option<Restaged>,
    pub(crate) siege_start: Option<MatchStart>,
    /// The map's villages, whole again, and the caravans between them.
    pub(crate) hamlets: Hamlets,
    pub(crate) caravans: Caravans,
}

/// A map's pictures.
pub(crate) struct Land {
    pub(crate) ground: BakedTerrain,
    pub(crate) scenery: Scenery,
    pub(crate) minimap: MapGround,
    pub(crate) blocked: Vec<BoxInstance>,
}

impl Land {
    pub(crate) fn of(
        map: &Map,
        trees: u64,
        nav: &[u8],
        minimap: MapGround,
        models: &SceneryModels,
    ) -> Land {
        let scenery = Scenery::new(map, trees, models);
        Land {
            ground: baked_ground(map, &scenery.canopy()),
            scenery,
            minimap,
            blocked: blocked_marks(nav, map.tiles),
        }
    }
}

/// The armies of a battle to restage, as they stood at tick `at`.
pub(crate) struct Restaged {
    pub(crate) at: u32,
    pub(crate) orders: Vec<PlayerCommand>,
    /// The side this machine takes.
    pub(crate) me: PlayerId,
}

/// What is being done, in the order it is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Stage {
    Land,
    World,
    /// Playing a recording to where the match starts.
    Playing,
}

impl Stage {
    /// What the loading screen calls it, and the part of the bar it fills.
    fn show(raw: u8, share: f32) -> (&'static str, f32) {
        let (doing, from, to) = match raw {
            0 => ("Raising the land", 0.05, 0.45),
            1 => ("Setting out the field", 0.45, 1.0),
            _ => ("Playing the match so far", 0.0, 1.0),
        };
        (doing, from + (to - from) * share)
    }
}

/// How the making comes along, told by its thread.
#[derive(Default)]
pub(crate) struct News {
    stage: AtomicU8,
    /// How much of the stage is done, in thousandths.
    share: AtomicU32,
    /// Set to have it stop.
    stop: AtomicBool,
    picture: Mutex<Option<MapPicture>>,
    /// The Omen's name and what it does.
    omen: OnceLock<(&'static str, &'static str)>,
}

impl News {
    fn at(&self, stage: Stage) {
        self.share.store(0, Ordering::Relaxed);
        self.stage.store(stage as u8, Ordering::Relaxed);
    }

    fn show(&self, picture: &MapPicture) {
        let mut shown = self.picture.lock().unwrap_or_else(PoisonError::into_inner);
        *shown = Some(picture.clone());
    }

    /// Tick `now` of `to` has been played. Whether to go on.
    fn played(&self, now: u32, to: u32) -> bool {
        let share = u64::from(now) * 1000 / u64::from(to.max(1));
        self.share.store(share as u32, Ordering::Relaxed);
        !self.stop.load(Ordering::Relaxed)
    }
}

/// What stopping says; nobody hears it.
const CALLED_OFF: &str = "called off";

/// Make the match `brief` describes. An error is a line for the player.
pub(crate) fn make(brief: Brief, news: &News) -> Result<Made, String> {
    let started = Instant::now();
    let kind = brief.kind;
    news.at(Stage::Land);
    let mut map_key = brief.new_map.or(brief.map_key);
    let mut map = match brief.new_map {
        Some(key) => make_map(key),
        None => brief.map,
    };
    let trees = map_key.map_or(brief.seed, MapKey::trees);
    let mut redraw = brief.redraw || brief.new_map.is_some();
    let mut nav = tagged_alloc::scope(Tag::Map, || map.sim_nav_costs());
    // A replay, and a battle restaged, plays on its recording's ground.
    let mut map_note = None;
    if let Some(r) = kind.recording()
        && !same_ground(r, &map)
    {
        // One whose map this build makes differently (another map maker's,
        // most often) is drawn from the ground it stored, so the soldiers
        // walk on the ground you see.
        map = Arc::new(Map::from_ground(r.map_tiles, &r.setup().ground));
        map_key = None;
        redraw = true;
        nav.clone_from(&r.nav);
        let older = r.header.map_maker.is_none_or(|m| m < gc_map::MAP_MAKER);
        map_note = Some(if older {
            "This replay was recorded on an older map maker: its ground is drawn as it was played, without the land's colours."
        } else {
            "This replay's map is made differently here: its ground is drawn as it was played, without the land's colours."
        });
    }
    let minimap = MapGround::new(&map);
    news.show(&minimap.still);
    let omen = (kind.start()).and_then(|s| crate::omens::of(&s.settings, &map, brief.seed));
    let omen_told = (kind.start()).and_then(|s| crate::omens::told(&s.settings, omen));
    if let Some(told) = omen_told {
        let _ = news.omen.set(told);
    }
    let land_took = started.elapsed();

    news.at(Stage::World);
    let setting = Setting {
        kind: &kind,
        play: brief.play,
        networked: brief.networked,
        units: &brief.units,
        seed: brief.seed,
        omen,
        map: &map,
        nav: &nav,
        capacities: brief.capacities,
        buildings: &brief.buildings,
        data: &brief.data,
        replays: &brief.replays,
    };
    let (played, land, ground, life, map_hash) = std::thread::scope(|s| {
        let land = redraw.then(|| {
            spawn_scoped_tagged(s, Tag::Render, || {
                Land::of(&map, trees, &nav, minimap, &brief.scenery)
            })
        });
        let ground = spawn_scoped_tagged(s, Tag::Ai, || terrain_view::ai_terrain(&map, &nav));
        let life = spawn_scoped_tagged(s, Tag::Render, || {
            let hamlets = Hamlets::new(&map);
            let caravans = Caravans::new(&map, &hamlets);
            (hamlets, caravans)
        });
        let map_hash = (brief.networked).then(|| gc_map::map_hash(&nav, &map.ground()));
        let played = setting.make(news);
        let broke = |_| String::from("the match could not be made");
        let land = land.map(|l| l.join().map_err(broke)).transpose();
        let (ground, life) = (ground.join(), life.join());
        (
            played,
            land,
            ground.map_err(broke),
            life.map_err(broke),
            map_hash,
        )
    });
    let (played, land, ground) = (played?, land?, ground?);
    let (hamlets, caravans) = life?;
    logln!(
        "grubcraft: the match was made in {:.0} ms ({:.0} ms of it the land)",
        started.elapsed().as_secs_f64() * 1000.0,
        land_took.as_secs_f64() * 1000.0
    );
    Ok(Made {
        play: brief.play,
        networked: brief.networked,
        seed: brief.seed,
        map,
        map_key,
        land,
        map_hash,
        map_note: (map_note.map(String::from))
            .or_else(|| omen_told.map(|(name, tells)| format!("{name}. {tells}"))),
        world: played.world,
        recording: played.recording,
        minds: tagged_alloc::scope(Tag::Ai, || Minds::new(ground).live()),
        past: played.past,
        restaged: played.restaged,
        siege_start: brief.siege_start,
        hamlets,
        caravans,
        kind,
    })
}

/// Whether `r` was played on the ground `map` has.
fn same_ground(r: &Replay, map: &Map) -> bool {
    let (shown, stored) = (map.ground(), r.setup().ground);
    r.map_tiles == map.tiles
        && stored.heights == shown.heights
        && stored.water_level == shown.water_level
        && stored.cover == shown.cover
        && (stored.growth.is_empty() || stored.growth == shown.growth)
        && stored.water_levels == shown.water_levels
}

/// What a match's world is made from.
struct Setting<'a> {
    kind: &'a MatchKind,
    play: Play,
    networked: bool,
    units: &'a [UnitStats],
    seed: u64,
    /// The Omen the match is played under.
    omen: Option<Omen>,
    map: &'a Map,
    nav: &'a [u8],
    capacities: Capacities,
    buildings: &'a buildings::Table,
    data: &'a GameData<'static>,
    replays: &'a Path,
}

/// A world, played to where the match starts.
struct Played {
    world: World,
    recording: Option<Recording>,
    past: Option<Past>,
    restaged: Option<Restaged>,
}

impl Setting<'_> {
    fn make(&self, news: &News) -> Result<Played, String> {
        match self.kind {
            MatchKind::Battle(start) => Ok(self.battle(start)),
            MatchKind::Sandbox { .. } => Ok(Played::fresh(self.sandbox(), None)),
            MatchKind::Continue(c) => {
                news.at(Stage::Playing);
                let me = c.start.local_player as PlayerId;
                let (world, past) = play_to(&c.replay, c.replay.ticks, me, false, news)
                    .map_err(|why| format!("That match can't be continued: {why}"))?;
                let mut recorder = gc_replay::Recorder::resume((*c.replay).clone());
                if self.networked {
                    recorder = for_a_network_match(recorder);
                }
                Ok(Played {
                    recording: Some(Recording::into_file(recorder, c.path.clone())),
                    past: Some(past),
                    ..Played::fresh(world, None)
                })
            }
            MatchKind::Replay { replay, from } => {
                let Some(tick) = from.as_ref().map(|f| f.tick) else {
                    let world = tagged_alloc::scope(Tag::Sim, || replay.new_world());
                    return Ok(Played::fresh(world, None));
                };
                news.at(Stage::Playing);
                let side = replay.header.recorded_by.unwrap_or(0);
                let (world, past) = play_to(replay, tick, side, true, news)
                    .map_err(|why| format!("The replay can't be opened there: {why}"))?;
                Ok(Played {
                    past: Some(past),
                    ..Played::fresh(world, None)
                })
            }
            MatchKind::Restage(r) => {
                news.at(Stage::Playing);
                let to = r.battle.last.min(r.replay.ticks);
                let (at, orders) =
                    restage::fullest(&r.replay, &r.battle, |tick| news.played(tick, to))
                        .ok_or(CALLED_OFF)?;
                let sides = restage::sides(&orders);
                let team = |p: &gc_sim::PlayerId| r.replay.teams.get(usize::from(*p));
                if sides.iter().all(|p| team(p) == team(&sides[0])) {
                    return Err("Only one side's regiments were in that battle: there is nothing to restage.".into());
                }
                let me = if sides.contains(&r.side) {
                    r.side
                } else {
                    sides[0]
                };
                // Set up from its recording (ground, unit and hero tables),
                // as the headless restage is.
                let world = tagged_alloc::scope(Tag::Sim, || {
                    restage::new_world(&r.replay).unwrap_or_else(|| World::new(&self.setup(&[])))
                });
                let note = "A battle restaged from a Conquest match, played on this machine";
                let recorder = gc_replay::Recorder::new(&r.replay.setup(), &world, note);
                Ok(Played {
                    restaged: Some(Restaged { at, orders, me }),
                    ..Played::fresh(
                        world,
                        Some(Recording::new(recorder, self.replays, "Restaged")),
                    )
                })
            }
        }
    }

    fn setup<'b>(&'b self, teams: &'b [u8]) -> MatchSetup<'b> {
        MatchSetup {
            seed: self.seed,
            capacities: self.capacities,
            units: self.units,
            map_tiles: self.map.tiles,
            nav: self.nav,
            teams,
            ground: self.map.ground(),
            champions: false,
            sky: gc_sim::Sky::STILL,
            generals: true,
        }
    }

    fn sandbox(&self) -> World {
        tagged_alloc::scope(Tag::Sim, || {
            let mut world = World::new(&self.setup(&[]));
            if self.play.roster_table() {
                self.field_heroes(&mut world);
            }
            // It has buildings to try. It is never recorded.
            self.buildings.conquer(&mut world);
            world
        })
    }

    /// The heroes a Field Battle on the roster table has, and so has the
    /// sandbox on it.
    fn field_heroes(&self, world: &mut World) {
        let done = world.field_roster(&conquest::units_of(self.data));
        debug_assert!(done, "field_roster() on a world that has already begun");
    }

    fn battle(&self, start: &MatchStart) -> Played {
        let settings = &start.settings;
        let teams: Vec<u8> = start.players.iter().map(|s| s.team).collect();
        let sky = crate::omens::sky(settings, self.seed, self.map, self.omen);
        let setup = MatchSetup {
            champions: battle::champions_allowed(start),
            sky: sky.sky(),
            ..self.setup(&teams)
        };
        let mut world = tagged_alloc::scope(Tag::Sim, || World::new(&setup));
        // A Conquest match: what every machine makes its world with, from
        // the lobby's settings and the game data. All of it before the
        // recorder, which hashes the world as it starts.
        let plan = if self.play == Play::Conquest {
            Some(self.conquer(start, &mut world))
        } else {
            self.field_heroes(&mut world);
            None
        };
        let mode = settings.mode.name();
        let place = if self.networked {
            "over the network"
        } else {
            "on this machine"
        };
        let note = format!("{mode} on {}, played {place}", settings.map_name());
        let mut recorder = gc_replay::Recorder::new(&setup, &world, note);
        if let Some(plan) = plan {
            recorder = recorder.conquest(plan);
        }
        if self.networked {
            recorder = for_a_network_match(recorder);
        }
        Played::fresh(world, Some(Recording::new(recorder, self.replays, mode)))
    }

    /// Make `world` the Conquest (or Siege) one `start` asks for.
    fn conquer(&self, start: &MatchStart, world: &mut World) -> gc_replay::ConquestRecord {
        let settings = &start.settings;
        let siege = settings.mode == GameMode::Siege;
        let factions = conquest::factions(start);
        let mut plan = conquest::plan_with(
            self.buildings,
            self.data,
            self.map,
            &factions,
            settings.tempo,
            conquest::victories(settings.victory),
            self.seed,
            conquest::LandOptions::of(settings, self.omen),
        );
        if siege {
            plan = siege_plan::conquest_plan(plan, start.players.len());
        }
        if !self.networked {
            crate::dev_views::stage_plan(&mut plan);
        }
        tagged_alloc::scope(Tag::Sim, || {
            let done = world.conquest(&plan.setup());
            debug_assert!(done, "conquest() on a world that has already begun");
            // A Siege's works are laid where they fit on the new world.
            if siege {
                plan.siege = siege_plan::begin(
                    (self.buildings, self.data),
                    world,
                    self.map,
                    &factions,
                    &siege_plan::Roles::of(start),
                    (settings.siege_clock, settings.siege_fortress),
                );
                debug_assert!(plan.siege.is_some(), "siege() refused on a new world");
            }
        });
        plan
    }
}

impl Played {
    fn fresh(world: World, recording: Option<Recording>) -> Played {
        Played {
            world,
            recording,
            past: None,
            restaged: None,
        }
    }
}

/// The world of `replay` at tick `to`, and what `side` had seen by then:
/// `all` there was to see, for one who watches the replay.
fn play_to(
    replay: &Replay,
    to: u32,
    side: PlayerId,
    all: bool,
    news: &News,
) -> Result<(World, Past), String> {
    let to = to.min(replay.ticks);
    tagged_alloc::scope(Tag::Sim, || {
        let mut past = Past::new(replay.teams.len(), replay.map_tiles, side);
        past.reveal_all = all;
        let world = replay
            .verify_on(replay.new_world(), to, |world| {
                past.note(world);
                news.played(world.tick_count(), to)
            })
            .map_err(|d| d.to_string())?;
        Ok((world.ok_or(CALLED_OFF)?, past))
    })
}

/// A match being made on its thread.
pub(crate) struct Loading {
    worker: Option<JoinHandle<Result<Made, String>>>,
    news: Arc<News>,
    card: Card,
    picture: Option<MapPicture>,
    /// Whether the main menu was open when it was asked for, to go back to
    /// if it comes to nothing.
    from_menu: bool,
    /// The settings of a new battle, which uses up the menu's map seed.
    battle: Option<LobbySettings>,
    /// What is done once it is on screen.
    then: fn(&mut Running),
}

impl Loading {
    /// The match, once it is made.
    fn poll(&mut self) -> Option<Result<Made, String>> {
        if self.worker.as_ref().is_some_and(|w| !w.is_finished()) {
            return None;
        }
        let made = self.worker.take().and_then(|w| w.join().ok());
        Some(made.unwrap_or_else(|| Err("The match could not be made.".into())))
    }

    /// The loading screen for this frame; true when Cancel was pressed.
    fn screen(&mut self, ui: &mut gc_ui::Ui) -> bool {
        if self.picture.is_none() {
            let mut made = (self.news.picture.lock()).unwrap_or_else(PoisonError::into_inner);
            self.picture = made.take();
        }
        let share = self.news.share.load(Ordering::Relaxed) as f32 / 1000.0;
        let (doing, done) = Stage::show(self.news.stage.load(Ordering::Relaxed), share);
        let along = Along {
            doing,
            done,
            picture: self.picture.as_ref(),
            omen: self.news.omen.get().copied(),
        };
        gc_ui::loading::screen(ui, &self.card, &along)
    }
}

impl Drop for Loading {
    /// Called off: its thread ends by itself, and nobody waits for it.
    fn drop(&mut self) {
        self.news.stop.store(true, Ordering::Relaxed);
    }
}

impl Running {
    /// Begin the match `kind` once its thread has made it, with the loading
    /// screen up meanwhile.
    pub(crate) fn start_match(&mut self, kind: MatchKind) {
        self.start_match_then(kind, |_| {});
    }

    /// [`Running::start_match`], and then do `then`.
    pub(crate) fn start_match_then(&mut self, kind: MatchKind, then: fn(&mut Running)) {
        self.read_art_of(&kind);
        let brief = self.brief(kind);
        // The match on screen stands still from here. It is put away once
        // the next one is there, or gone on with if this comes to nothing.
        self.save_recording();
        let from_menu = self.menu_open;
        self.open_menu();
        if !brief.networked && self.menu.net().in_match() {
            // Starting something else leaves the network match.
            self.menu.net().leave();
        }
        if self.online.take().is_some() {
            self.match_started = false;
            self.menu.set_in_match(false);
        }
        let colorblind = self.menu.settings().colorblind_palette;
        let mut card = card(&brief.kind, colorblind);
        card.tip =
            load_tips::pick(brief.kind.start().map(|s| s.settings.mode), replays::now()).into();
        let battle = match &brief.kind {
            MatchKind::Battle(start) => Some(start.settings.clone()),
            _ => None,
        };
        let news = Arc::new(News::default());
        let told = news.clone();
        let worker = spawn_named(Tag::Sim, "loading", move || make(brief, &told));
        if let Err(e) = &worker {
            logln!("grubcraft: no thread to make the match on: {e}");
        }
        self.ui.reset();
        self.loading = Some(Loading {
            worker: worker.ok(),
            news,
            card,
            picture: None,
            from_menu,
            battle,
            then,
        });
    }

    /// Begin the match `kind` at once, with nothing drawn until it is made:
    /// for a game started straight into one.
    pub(crate) fn start_match_now(&mut self, kind: MatchKind) {
        self.read_art_of(&kind);
        let brief = self.brief(kind);
        match make(brief, &News::default()) {
            Ok(made) => self.begin(made),
            Err(why) => logln!("grubcraft: {why}"),
        }
    }

    /// Once a frame: put the match being made on screen if it is there.
    pub(crate) fn poll_loading(&mut self) {
        let Some(done) = self.loading.as_mut().and_then(Loading::poll) else {
            return;
        };
        let Some(loading) = self.loading.take() else {
            return;
        };
        match done {
            Ok(made) => {
                let began = Instant::now();
                self.begin(made);
                if let Some(settings) = &loading.battle {
                    self.menu.battle_began(settings);
                }
                (loading.then)(self);
                logln!(
                    "grubcraft: and put on screen in {:.0} ms",
                    began.elapsed().as_secs_f64() * 1000.0
                );
            }
            Err(why) => self.back_from(&loading, Some(why)),
        }
    }

    fn begin(&mut self, made: Made) {
        self.camera.face(Vec2::NEG_Y);
        self.install(made);
        self.match_started = true;
        self.menu.set_in_match(true);
        self.close_menu();
    }

    /// Go back to where the match being made was asked for.
    fn back_from(&mut self, loading: &Loading, why: Option<String>) {
        if let Some(why) = &why {
            logln!("grubcraft: {why}");
        }
        // The others would wait for this machine until its time was up.
        if self.menu.net().in_match() {
            self.menu.net().leave();
        }
        if loading.from_menu || !self.match_started {
            if let Some(why) = why {
                self.menu.tell(why);
            }
            // The match that was on screen may be the one to continue now.
            self.look_for_unfinished();
            return;
        }
        self.close_menu();
        if let Some(why) = why {
            self.tell(why);
        }
    }

    /// The loading screen, in the menu's place.
    pub(crate) fn run_loading(&mut self) {
        let (screen, scale) = self.ui_screen();
        let mut input = std::mem::take(&mut self.ui_input);
        input.mouse = self.ui_cursor();
        self.ui.begin_frame(input, screen);
        let called_off = (self.loading.as_mut()).is_some_and(|l| l.screen(&mut self.ui));
        self.ui.end_frame();
        hud::upload_ui(&mut self.renderer, &mut self.ui_quads, &self.ui.draw, scale);
        if called_off && let Some(loading) = self.loading.take() {
            self.back_from(&loading, None);
        }
    }
}

/// What the loading screen says of the match.
fn card(kind: &MatchKind, colorblind: bool) -> Card {
    let seats = |start: &MatchStart| {
        (start.players.iter())
            .map(|slot| {
                let mut party = [battle::party_of(slot)];
                team_colors::repaint(&mut party, colorblind);
                let [party] = party;
                let mut plays = String::from(slot.faction.name());
                if slot.kind == SlotKind::Ai {
                    plays += ", computer (";
                    plays += gc_ai::Difficulty::from_index(usize::from(slot.ai_level)).name();
                    plays += ")";
                }
                Seat {
                    name: party.name,
                    color: party.color,
                    plays,
                    team: slot.team,
                }
            })
            .collect()
    };
    let recorded = |r: &Replay| {
        let mut parties = replays::parties(&r.header);
        team_colors::repaint(&mut parties, colorblind);
        (parties.into_iter().zip(&r.teams))
            .map(|(party, &team)| Seat {
                name: party.name,
                color: party.color,
                plays: party.faction.map_or("", |f| f.name()).into(),
                team,
            })
            .collect()
    };
    let has_omen = |start: &MatchStart| start.settings.omen_in_play() != OmenSetting::None;
    match kind {
        MatchKind::Battle(start) => Card {
            title: start.settings.mode.name().to_uppercase(),
            place: start.settings.map_name().into(),
            seats: seats(start),
            cancel: start.seed.is_none(),
            omen: has_omen(start),
            ..Card::default()
        },
        MatchKind::Continue(c) => Card {
            title: "CONTINUE".into(),
            place: format!(
                "{} on {}, from {}",
                c.start.settings.mode.name(),
                c.start.settings.map_name(),
                gc_ui::post_game::clock(c.replay.ticks / gc_sim::TICKS_PER_SECOND)
            ),
            seats: seats(&c.start),
            cancel: true,
            omen: has_omen(&c.start),
            ..Card::default()
        },
        MatchKind::Replay { replay, .. } => Card {
            title: "REPLAY".into(),
            place: replays::title(&replay.info(), colorblind),
            seats: recorded(replay),
            cancel: true,
            ..Card::default()
        },
        MatchKind::Restage(r) => Card {
            title: "RESTAGED".into(),
            place: format!(
                "The battle of {}",
                gc_ui::post_game::clock(r.battle.first / gc_sim::TICKS_PER_SECOND)
            ),
            seats: recorded(&r.replay),
            cancel: true,
            ..Card::default()
        },
        MatchKind::Sandbox { .. } => Card {
            title: "SANDBOX".into(),
            place: "An empty field to try things on".into(),
            cancel: true,
            ..Card::default()
        },
    }
}

/// A network match hashes as often as the machines compare, and keeps each
/// system's hashes for a desync report.
fn for_a_network_match(recorder: gc_replay::Recorder) -> gc_replay::Recorder {
    recorder
        .checkpoint_every(gc_net::HASH_EVERY)
        .with_system_trail()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest_ai;
    use crate::headless::Real;
    use crate::match_setup::Unfinished;
    use crate::unfinished::packed;
    use gc_ui::lobby::Slot;

    /// Two computer players on the smallest ground of `mode`.
    fn start(mode: GameMode) -> MatchStart {
        let slot = |team| Slot {
            kind: SlotKind::Ai,
            team,
            ..Slot::open(team.into())
        };
        MatchStart {
            settings: LobbySettings {
                mode,
                ..LobbySettings::default()
            },
            players: vec![slot(0), slot(1)],
            local_player: 0,
            seed: None,
            id: 0,
        }
    }

    fn brief(real: &Real, kind: MatchKind, folder: &Path) -> Brief {
        let start = kind.start().expect("a lobby match");
        let settings = &start.settings;
        let play = if settings.mode.has_buildings() {
            Play::Conquest
        } else {
            Play::FieldBattle
        };
        let key = crate::map_keys::battle_map(settings, start.players.len());
        Brief {
            play,
            networked: false,
            units: real.units.clone(),
            seed: settings.map_seed,
            map: make_map(key),
            map_key: Some(key),
            new_map: None,
            redraw: false,
            capacities: Capacities::default(),
            buildings: Arc::new(buildings::Table::new(&real.data)),
            data: real.data,
            scenery: SceneryModels::default(),
            replays: folder.to_path_buf(),
            siege_start: None,
            kind,
        }
    }

    /// A match left half way is made again as it stood, with everything
    /// that happened in it, and goes on being recorded in the same file: a
    /// Field Battle, a Conquest match and a Siege.
    #[test]
    fn a_match_goes_on_where_it_was_left() {
        const LEFT_AT: u32 = 20 * gc_sim::TICKS_PER_SECOND;
        let real = Real::load();
        let folder =
            std::env::temp_dir().join(format!("grubcraft-going-on-{}", std::process::id()));
        for mode in [GameMode::FieldBattle, GameMode::Conquest, GameMode::Siege] {
            let start = start(mode);
            let news = News::default();
            let kind = MatchKind::Battle(start.clone());
            let mut made = make(brief(&real, kind, &folder), &news).expect("made");
            let mut orders = set_out(&real, &start, &mut made);
            let recording = made.recording.as_mut().expect("recorded");
            for _ in 0..LEFT_AT {
                made.minds.tick(&made.world, &mut orders);
                recording.recorder.tick(&mut made.world, &orders);
                orders.clear();
            }
            recording.recorder.header_mut().resume = packed(&start, 7);
            recording.saver.save(recording.recorder.replay());
            recording.saver.flush();

            let path = recording.saver.path().to_path_buf();
            let replay = Arc::new(Replay::load(&path).expect("saved"));
            assert_eq!(replay.ticks, LEFT_AT);
            let kind = MatchKind::Continue(Box::new(Unfinished {
                start,
                roll: 7,
                desk: Default::default(),
                replay,
                path: path.clone(),
            }));
            let mut again = make(brief(&real, kind, &folder), &news).expect("made again");
            assert_eq!(again.world.tick_count(), LEFT_AT);
            assert_eq!(
                again.world.state_hash(),
                made.world.state_hash(),
                "{mode:?}"
            );
            assert!(again.past.is_some());
            let goes_on = again.recording.as_mut().expect("recorded on");
            assert_eq!(goes_on.saver.path(), path);
            for _ in 0..100 {
                made.world.tick(&[]);
                goes_on.recorder.tick(&mut again.world, &[]);
            }
            assert_eq!(
                again.world.state_hash(),
                made.world.state_hash(),
                "{mode:?}"
            );
            goes_on.saver.save(goes_on.recorder.replay());
            goes_on.saver.flush();
            let whole = Replay::load(&path).expect("saved again");
            assert_eq!(whole.ticks, LEFT_AT + 100);
            assert!(whole.verify().is_ok(), "{mode:?}");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The armies or towns on the field, and the computer players in charge
    /// of them.
    fn set_out(real: &Real, start: &MatchStart, made: &mut Made) -> Vec<PlayerCommand> {
        let mut orders = Vec::new();
        let factions = conquest::factions(start);
        if made.play == Play::FieldBattle {
            let units = &real.data.conquest_units;
            battle::set_out(
                start,
                &real.units,
                &(units.iter().map(gc_data::ConquestUnitRecord::faction)).collect::<Vec<_>>(),
                &units
                    .iter()
                    .map(|u| u32::from(u.stats.points))
                    .collect::<Vec<_>>(),
                &[],
                &terrain_view::field_starts(&made.map, start.players.len()),
                7,
                true,
                &mut made.minds,
                &mut orders,
            );
            return orders;
        }
        let table = buildings::Table::new(&real.data);
        orders.extend(if start.settings.mode == GameMode::Siege {
            let roles = siege_plan::Roles::of(start);
            siege_plan::opening(&real.data, &made.world, &factions, &roles)
        } else {
            conquest::opening(&real.data, &table, &made.map, &made.world, &factions)
        });
        conquest_ai::seat(start, &real.data, &table, &made.map, 7, &mut made.minds);
        orders
    }
}
