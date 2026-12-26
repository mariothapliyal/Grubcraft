//! The war scroll in the game (docs/54-war-scroll.md): the tale of a match
//! that is over, painted in ink and unrolled down the screen.
//!
//! Its words and map come from the match's chronicle ([`crate::tale`]). Its
//! battles are painted from the match itself: the recording is played back,
//! on a thread of its own, to a few seconds before each battle's deadliest
//! moment; the frame loop then draws those seconds from a painter's place
//! beside the fight, behind the scroll, and photographs the last frame. The
//! painter (`gc_scroll`) works on another thread, so nothing of this holds a
//! frame up.
//!
//! While the past is drawn, what the frame keeps of the match on screen (its
//! world, soldiers, camera, news) is put aside on a [`Stage`] and put back
//! at the end of every frame, so the match itself goes on untouched.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::time::Duration;

use gc_match::rebuild::Rebuild;
use gc_platform::logln;
use gc_platform::tagged_alloc::Tag;
use gc_platform::thread::spawn_named;
use gc_render::{
    Figure, Photograph, SCROLL_SCENES, SCROLL_STRIP, SCROLL_WIDE, ScrollStrip, ScrollView,
};
use gc_replay::Replay;
use gc_scroll::{Photo, Scroll, Tale};
use gc_sim::{TICKS_PER_SECOND, World};
use gc_ui::war_scroll::{ScrollEvent, ScrollPanel};
use glam::{Vec2, Vec3};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::ambient::Ambient;
use crate::atmosphere::{Atmosphere, SkyView};
use crate::camera::RtsCamera;
use crate::convert::from_fx_vec;
use crate::puppets::Puppets;
use crate::tale::{MOST_BATTLES, Shot, Source, tell};
use crate::{NORMAL_SPEED, RUIN_CHECK, Running, TICK, hud, replays};

const _: () = assert!(SCROLL_WIDE as usize == gc_scroll::SHEET);
// (And the end's.)
const _: () = assert!(MOST_BATTLES < SCROLL_SCENES);

/// Strips the painter may be ahead of the screen by: each is 8 MB.
const AHEAD: usize = 2;
/// Seconds for the field to fade away behind it.
const FADE: f32 = 0.7;
/// The past is drawn in frames this long, whatever the screen's own.
const FILM_STEP: Duration = Duration::from_millis(80);
/// How many of them lead up to the photograph: time for the lines to close,
/// men to fall and smoke to rise.
const FILM_FRAMES: u32 = 40;
/// Frames of the same instant after it with nobody on the field: against
/// the last of them the painter sees who stood where, to the pixel.
const BARE_FRAMES: u32 = 5;
/// How fast the scroll unrolls by itself, in its own pixels a second: a
/// reading pace.
const PACE: f32 = 125.0;
/// It fills the window in this many seconds first.
const OPENING: f32 = 2.6;
/// Seconds for a scene's ink to come out.
const INK: f32 = 2.4;
/// How far down the window the unrolled edge hangs.
const HANG: f32 = 0.88;
/// Bare wall above the scroll's head, in its own pixels.
const HEADROOM: f32 = 46.0;
/// Rows the wheel moves the scroll by, a notch, in window pixels.
const WHEEL: f32 = 110.0;

enum Job {
    Write(Box<Tale>),
    /// A scene from its photograph, trimmed against the second one, of the
    /// field with nobody on it.
    Paint(usize, Photo, Option<Photograph>),
    Save(PathBuf),
}

enum Done {
    /// The sheet is written: its height, and each scene's top, foot and
    /// left edge.
    Written(u32, Vec<[f32; 3]>),
    Strip(ScrollStrip),
    Painted(usize),
    Saved(Result<PathBuf, String>),
}

/// The painter's thread: it holds the sheet, and ends with the scroll.
fn paint(jobs: &Receiver<Job>, done: &SyncSender<Done>) -> Option<()> {
    let mut scroll: Option<Scroll> = None;
    for job in jobs {
        match job {
            Job::Write(tale) => {
                let s = Scroll::new(&tale);
                let height = s.canvas.height as u32;
                let scenes = (s.scenes.iter())
                    .map(|a| [a.y as f32, (a.y + a.h) as f32, a.x as f32])
                    .collect();
                done.send(Done::Written(height, scenes)).ok()?;
                for k in 0..ScrollStrip::count(height) {
                    done.send(Done::Strip(ScrollStrip::of(&s.canvas.rgb, k)))
                        .ok()?;
                }
                scroll = Some(s);
            }
            Job::Paint(k, mut photo, bare) => {
                let Some(s) = &mut scroll else { continue };
                if let Some(bare) = &bare {
                    sharpen(&mut photo, bare);
                }
                s.scene(k, &photo);
                if let Some(a) = s.scenes.get(k) {
                    // With the rows the strips repeat of each other.
                    let strip = |y: i32| y.max(0) as u32 / SCROLL_STRIP;
                    for k in strip(a.y - 16)..=strip(a.y + a.h + 16) {
                        done.send(Done::Strip(ScrollStrip::of(&s.canvas.rgb, k)))
                            .ok()?;
                    }
                }
                done.send(Done::Painted(k)).ok()?;
            }
            Job::Save(path) => {
                let saved = (scroll.as_ref())
                    .and_then(Scroll::file)
                    .ok_or_else(|| "it could not be packed".to_string())
                    .and_then(|file| save(&path, &file).map_err(|e| e.to_string()));
                done.send(Done::Saved(saved.map(|()| path))).ok()?;
            }
        }
    }
    Some(())
}

fn save(path: &std::path::Path, file: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    gc_platform::fsutil::write_atomic(path, file)
}

/// Where scrolls are saved: a folder of the game's own among the player's
/// pictures, where they can be found to send on (or beside the settings,
/// when `GRUBCRAFT_SETTINGS` says where those are).
fn pictures_dir() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    match (var("GRUBCRAFT_SETTINGS"), var(home)) {
        (None, Some(home)) => Some(home.join("Pictures").join("Grubcraft")),
        _ => gc_ui::settings::app_dir().map(|d| d.join("pictures")),
    }
}

/// How far the moments have been photographed.
enum Reel {
    /// About to look for the next.
    Next,
    /// The match is being played back to it.
    Winding(Rebuild<()>),
    /// It is on the stage: this many frames more, then the photograph.
    Filming(Box<Stage>, u32),
    /// All taken.
    Out,
}

/// The scroll on screen.
pub(crate) struct WarScroll {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    /// The sheet's height, once it is written.
    height: Option<f32>,
    /// Each scene's top, foot and left edge.
    places: Vec<[f32; 3]>,
    /// How far each scene's ink has come out, once it is painted.
    ink: Vec<Option<f32>>,
    /// The moments, and the places on the scroll their pictures go, in the
    /// order they happened.
    shots: Vec<(usize, Shot)>,
    /// The one the reel is at.
    shot: usize,
    replay: Option<Arc<Replay>>,
    reel: Reel,
    /// The match as last played back to, to go on from.
    past: Option<World>,
    /// Whether the stage is what the frame is drawing now.
    staged: bool,
    /// The window skipped the frame of the first photograph: the same
    /// instant once more.
    again: bool,
    /// The first photograph, till the second.
    taken: Option<Photo>,
    /// Seconds since the sheet was hung.
    age: f32,
    top: f32,
    unrolled: f32,
    /// It unrolls by itself, until a hand is laid on it.
    by_itself: bool,
    /// Where the reader has wound it to.
    wanted: f32,
    /// The drag under way: where the cursor was last.
    held: Option<f64>,
    saving: bool,
    saved: bool,
    line: String,
    /// What was clicked this frame.
    asked: ScrollEvent,
}

/// The past as it is drawn, in place of the match on screen. Swapped with
/// the game's own for the length of a frame.
struct Stage {
    replay: Arc<Replay>,
    fresh: bool,
    world: World,
    prev_positions: Vec<Option<(gc_sim::RegimentHandle, Vec2, Vec2)>>,
    alpha: f32,
    sim_clock: Duration,
    puppets: Puppets,
    volleys: Vec<crate::motion::Volleys>,
    siege: crate::siege::Siege,
    breaches: crate::siege_ui::Breaches,
    titles: crate::siege_titles::Titles,
    opening: Option<crate::opening::Opening>,
    last_seen: crate::last_seen::LastSeen,
    known: crate::known::Known,
    spells: crate::spells::Spells,
    husks: crate::cocoon::Husks,
    arrows: crate::field::Arrows,
    aftermath: crate::aftermath::Aftermath,
    gate_swings: crate::buildings::GateSwings,
    cinema: crate::cinema::Cinema,
    was_deploying: bool,
    director: crate::director::Director,
    camera: RtsCamera,
    ride: Option<crate::Ride>,
    reveal_all: bool,
    selected: crate::Picked,
    order_marks: Vec<crate::OrderMark>,
    attack_mark: Option<(gc_sim::RegimentHandle, std::time::Instant)>,
    armies: [Option<gc_sim::arrange::Army>; 10],
    speed: usize,
    paused: bool,
    lens: bool,
    show_blocked: bool,
    commander: bool,
    hud: hud::HudState,
    camp_memory: crate::camp_marks::CampMemory,
    hamlet_memory: crate::hamlet_marks::HamletMemory,
    settled_sites: Vec<bool>,
    hired_names: Vec<(gc_sim::RegimentHandle, String)>,
    river_watch: crate::river_watch::RiverWatch,
    sky_news: crate::sky_news::SkyNews,
    debris_told: Option<u32>,
    jam_told: Option<u32>,
    ice_told: Option<u32>,
    sounds: Option<crate::sounds::Sounds>,
    atmosphere: Atmosphere,
    effects: crate::effects::Field,
    lights: crate::lights::Lights,
    haze: crate::haze::Haze,
    ambient: Ambient,
    folk: crate::folk::scene::Word,
    yards: crate::draw_life::Yards,
    ruin_clock: f32,
}

impl Stage {
    fn new(r: &Running, world: World, replay: Arc<Replay>, shot: &Shot) -> Stage {
        let regiments = r.capacities.regiments as usize;
        let was_deploying = world.deploying();
        let atmosphere = r.atmosphere.at_rest(SkyView::of(&world), &r.heightmap);
        let mut ambient = Ambient::new(false, false);
        ambient.hamlets = r.ambient.hamlets.unburnt();
        Stage {
            replay,
            fresh: true,
            camera: stand(r, &world, shot),
            world,
            prev_positions: vec![None; r.prev_positions.len()],
            alpha: 0.0,
            sim_clock: Duration::ZERO,
            puppets: Puppets::new(0, 0),
            volleys: vec![Default::default(); regiments],
            siege: crate::siege::Siege::new(regiments),
            breaches: Default::default(),
            titles: Default::default(),
            opening: None,
            last_seen: Default::default(),
            known: Default::default(),
            spells: Default::default(),
            husks: Default::default(),
            arrows: crate::field::Arrows::new(crate::field::MAX_STUCK),
            aftermath: Default::default(),
            gate_swings: Default::default(),
            cinema: Default::default(),
            was_deploying,
            director: Default::default(),
            ride: None,
            reveal_all: true,
            selected: Default::default(),
            order_marks: Vec::new(),
            attack_mark: None,
            armies: Default::default(),
            speed: NORMAL_SPEED,
            paused: false,
            lens: false,
            show_blocked: false,
            commander: false,
            hud: Default::default(),
            camp_memory: Default::default(),
            hamlet_memory: Default::default(),
            settled_sites: Vec::new(),
            hired_names: Vec::new(),
            river_watch: Default::default(),
            sky_news: Default::default(),
            debris_told: None,
            jam_told: None,
            ice_told: None,
            sounds: None,
            atmosphere,
            effects: crate::effects::Field::new(None),
            lights: Default::default(),
            haze: Default::default(),
            ambient,
            folk: Default::default(),
            yards: Default::default(),
            // What is burnt already is seen to at once.
            ruin_clock: RUIN_CHECK,
        }
    }

    /// Every field of the game is named here, so that a new one that
    /// remembers something from frame to frame can't be left out unnoticed.
    fn swap(&mut self, r: &mut Running) {
        let Running {
            world,
            prev_positions,
            alpha,
            sim_clock,
            puppets,
            volleys,
            siege,
            breaches,
            titles,
            opening,
            last_seen,
            known,
            spells,
            husks,
            arrows,
            aftermath,
            gate_swings,
            cinema,
            was_deploying,
            director,
            camera,
            ride,
            reveal_all,
            selected,
            order_marks,
            attack_mark,
            armies,
            speed,
            paused,
            lens,
            show_blocked,
            commander,
            hud,
            camp_memory,
            hamlet_memory,
            settled_sites,
            hired_names,
            river_watch,
            sky_news,
            debris_told,
            jam_told,
            ice_told,
            sounds,
            atmosphere,
            effects,
            lights,
            haze,
            ambient,
            folk,
            yards,
            ruin_clock,

            // The ground's own marks are the match's at its end, in the
            // paintings too: the frame changes none of them on the stage.
            scenery: _,
            scars: _,
            tracks: _,
            land: _,
            river_picture: _,

            // Worked out again from the world each frame.
            heightmap: _,
            decks: _,
            decks_key: _,
            dam_layout: _,
            ramp_rows: _,
            ditches: _,
            wall_lines: _,
            wall_anchors: _,
            wall_lines_key: _,
            fog: _,

            // Not of the match, or not touched while a report is up.
            holding_names: _,
            opens: _,
            opening_held: _,
            skip_release: _,
            person_free: _,
            wheel: _,
            predict: _,
            person_t: _,
            person_lead: _,
            fx: _,
            drill: _,
            parties: _,
            battle: _,
            pending: _,
            human_orders: _,
            execute_armed: _,
            zone_look: _,
            said_left_out: _,
            idle_from: _,
            formation_pick: _,
            shown_formation: _,
            group: _,
            group_commands: _,
            last_brigade: _,
            boxed: _,
            control_groups: _,
            army_plan: _,
            road: _,
            road_on: _,
            road_preview: _,
            columns: _,
            last_group_key: _,
            last_right: _,
            hands: _,
            attack_warn: _,
            parley: _,
            parley_cache: _,
            rob: _,
            company: _,
            theme_of_side: _,
            renderer: _,
            talk: _,
            map_key: _,
            minds: _,
            thread: _,
            matches: _,
            units: _,
            own_tables: _,
            other_units: _,
            play: _,
            sandbox: _,
            blocked_marks: _,
            showroom: _,
            chronicle: _,
            post_game: _,
            war_scroll: _,
            viewer_entries: _,
            post_game_targets: _,
            post_game_due: _,
            post_game_auto: _,
            siege_start: _,
            seed: _,
            match_started: _,
            online: _,
            played_at: _,
            recording: _,
            watching: _,
            loading: _,
            shelf: _,
            look_grabbed: _,
            steer_in: _,
            person_down: _,
            window: _,
            start_distance: _,
            person_clock: _,
            instances: _,
            siege_scene: _,
            gate_scene: _,
            wall_scene: _,
            bridge_scene: _,
            art: _,
            art_ahead: _,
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
            replay_list: _,
            map_previews: _,
            wakes: _,
        } = r;
        macro_rules! swap {
            ($($field:ident)*) => {
                $(std::mem::swap(&mut self.$field, $field);)*
            };
        }
        swap!(world prev_positions alpha sim_clock puppets volleys siege breaches titles opening last_seen known spells husks arrows aftermath gate_swings cinema was_deploying director camera ride reveal_all selected order_marks attack_mark armies speed paused lens show_blocked commander hud camp_memory hamlet_memory settled_sites hired_names river_watch sky_news debris_told jam_told ice_told sounds atmosphere effects lights haze ambient folk yards ruin_clock);
    }
}

/// The ground at `p`, and the trees on it.
fn cover_top(r: &Running, p: Vec2) -> f32 {
    let map = &r.heightmap;
    let side = map.tiles as f32 - 1.0;
    let q = p.clamp(Vec2::ZERO, Vec2::splat(side));
    let tile = q.y as usize * map.tiles as usize + q.x as usize;
    let wood = map.is_wood(tile);
    map.height_at(q.x, q.y).max(map.water_at(q.x, q.y)) + if wood { 3.2 } else { 0.0 }
}

/// Where the painter stands for `shot`: low beside the fight, side on to
/// the two lines so both are seen, where nothing is in the way.
fn stand(r: &Running, world: &World, shot: &Shot) -> RtsCamera {
    let near = if shot.wide { 34.0 } else { 22.0 };
    // The regiments thereabouts: where, whose, and how much they matter.
    let field: Vec<(Vec2, gc_sim::PlayerId, f32)> = (world.regiments.iter())
        .filter(|g| !world.is_worker(g.handle) && g.models > 0)
        .map(|g| {
            let in_it = g.engaged || shot.regiments.contains(&g.handle);
            let weight = f32::from(g.models) * if in_it { 1.0 } else { 0.2 };
            (from_fx_vec(g.position), g.owner, weight)
        })
        .filter(|g| g.0.distance(shot.at) < near)
        .collect();
    // The two foes nearest each other and the killing.
    let mut pair = None;
    let mut closest = f32::MAX;
    for (i, a) in field.iter().enumerate() {
        for b in field[i + 1..].iter().filter(|b| world.hostile(a.1, b.1)) {
            let mid = (a.0 + b.0) * 0.5;
            let far = a.0.distance(b.0) + mid.distance(shot.at) * 0.6 - (a.2 + b.2) * 0.04;
            if far < closest {
                closest = far;
                pair = Some((mid, (b.0 - a.0).normalize_or(Vec2::X)));
            }
        }
    }
    let (middle, across) = match pair {
        Some((mid, across)) => (mid.lerp(shot.at, 0.35), across),
        None => (shot.at, Vec2::X),
    };
    let spread = (field.iter().filter(|g| g.0.distance(middle) < 9.0))
        .map(|g| g.0.distance(middle))
        .fold(0.0, f32::max);
    let distance = if shot.wide {
        24.0
    } else {
        (8.5 + spread * 0.55).clamp(9.5, 13.5)
    };
    let mut camera = RtsCamera {
        aspect: r.camera.aspect,
        distance,
        focus_height: r.heightmap.surface_at(middle.x, middle.y) + 0.8,
        ..RtsCamera::new(r.camera.map_size, middle)
    };
    let mut best = f32::MAX;
    let mut found = (0.0, 0.3);
    for k in 0..24 {
        let yaw = k as f32 * std::f32::consts::TAU / 24.0;
        for (steep, pitch) in [15.0f32, 21.0, 29.0, 40.0].into_iter().enumerate() {
            camera.yaw = yaw;
            camera.pitch = pitch.to_radians();
            let eye = camera.eye();
            let look = Vec2::new(camera.forward().x, camera.forward().z).normalize_or(Vec2::Y);
            // The lines side by side, not one behind the other; ground
            // rising behind the eye or over it hides the fight.
            let mut cost = look.dot(across).abs() * 1.3 + steep as f32 * 0.38;
            let side = r.heightmap.tiles as f32;
            if eye.x < 1.0 || eye.z < 1.0 || eye.x > side - 1.0 || eye.z > side - 1.0 {
                cost += 6.0;
            }
            let aim = Vec3::new(middle.x, camera.focus_height, middle.y);
            for i in 0..16 {
                let p = eye.lerp(aim, i as f32 / 18.0);
                let over = cover_top(r, Vec2::new(p.x, p.z)) + 0.6 - p.y;
                if over > 0.0 {
                    cost += 0.5 + over.min(2.0);
                }
            }
            if cost < best {
                best = cost;
                found = (yaw, pitch.to_radians());
            }
        }
    }
    (camera.yaw, camera.pitch) = found;
    camera
}

/// How deep in mist each part of the view is: the painter leaves out what is
/// far off. On a grid `ACROSS` wide, 0 near to 1 far.
fn mist(r: &Running, camera: &RtsCamera) -> Vec<f32> {
    let down = MIST_ACROSS * 9 / 16;
    let (near, far) = (camera.distance * 1.7, camera.distance * 5.0);
    let mut out = Vec::with_capacity(MIST_ACROSS * down);
    for y in 0..down {
        for x in 0..MIST_ACROSS {
            let ndc = Vec2::new(
                (x as f32 + 0.5) / MIST_ACROSS as f32 * 2.0 - 1.0,
                1.0 - (y as f32 + 0.5) / down as f32 * 2.0,
            );
            let (from, way) = camera.ray_through(ndc);
            let mut t = 2.0;
            while t < far {
                let p = from + way * t;
                if p.y < r.heightmap.surface_at(p.x, p.z) {
                    break;
                }
                t += 0.6 + t * 0.03;
            }
            out.push(crate::land::smooth(near, far, t));
        }
    }
    out
}

const MIST_ACROSS: usize = 48;

/// Who the view shows and where, for the painter: every man, beast and
/// building drawn in this frame, in the colour of its side. On a grid
/// [`FIGURES_ACROSS`] wide.
fn figures(r: &Running, camera: &RtsCamera) -> Vec<[u8; 4]> {
    let (across, down) = (FIGURES_ACROSS as f32, FIGURES_ACROSS as f32 * 9.0 / 16.0);
    let mut out = vec![[0; 4]; across as usize * down as usize];
    let Some(art) = &r.art else {
        return out;
    };
    let view = camera.view_proj();
    // Feet, head, breadth, colour, and how far off.
    let mut stand: Vec<(Vec3, Vec3, f32, [u8; 4], f32)> = Vec::new();
    for b in art.batches.iter().filter(|b| b.on_screen) {
        let size = art.sizes[usize::from(b.model)];
        let of = b.first as usize..(b.first + b.count) as usize;
        for s in &art.soldiers[of] {
            let foot = Vec3::new(
                s.pos[0],
                r.heightmap.surface_at(s.pos[0], s.pos[1]) + s.lift,
                s.pos[1],
            );
            let tall = size.height * s.scale;
            let [red, green, blue, _] = s.color;
            let far = camera.eye().distance(foot);
            let (head, broad, colour) = match b.figure {
                Figure::Living => (tall, tall * 0.30, [red, green, blue, 255]),
                Figure::Dead => (tall * 0.12, tall * 0.35, [red, green, blue, 255]),
                Figure::Still => {
                    let broad = (size.reach * s.scale * 0.7).min(tall * 0.9);
                    (tall, broad, [255; 4])
                }
            };
            stand.push((foot, foot + Vec3::Y * head, broad, colour, far));
        }
    }
    // The nearest are laid last.
    stand.sort_by(|a, b| b.4.total_cmp(&a.4));
    let on = |p: Vec3| {
        let c = view * p.extend(1.0);
        (c.w > 0.05).then(|| {
            let ndc = Vec2::new(c.x, c.y) / c.w;
            Vec2::new((ndc.x * 0.5 + 0.5) * across, (0.5 - ndc.y * 0.5) * down)
        })
    };
    for (foot, head, broad, colour, far) in stand {
        let (Some(a), Some(b)) = (on(foot), on(head)) else {
            continue;
        };
        // How many cells a tile is that far off.
        let tile = down * 0.5 * view.row(1).truncate().length() / far.max(0.5);
        let reach = (broad * tile).clamp(0.6, 60.0);
        let (low, high) = (a.min(b) - reach, a.max(b) + reach);
        for y in low.y.max(0.0) as usize..(high.y.min(down - 1.0) + 1.0).max(0.0) as usize {
            for x in low.x.max(0.0) as usize..(high.x.min(across - 1.0) + 1.0).max(0.0) as usize {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let k = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-3)).clamp(0.0, 1.0);
                if p.distance(a.lerp(b, k)) <= reach {
                    out[y * FIGURES_ACROSS + x] = colour;
                }
            }
        }
    }
    out
}

const FIGURES_ACROSS: usize = 640;

/// How surely somebody hides what was `bare` there, 0 to 1. A shadow, the
/// same colour only darker, is nobody.
fn change(seen: [f32; 3], bare: [f32; 3]) -> f32 {
    let apart = (0..3).map(|i| (seen[i] - bare[i]).abs()).sum::<f32>();
    let there = ((apart - 16.0) / 32.0).clamp(0.0, 1.0);
    let (light, ground) = (seen.iter().sum::<f32>(), bare.iter().sum::<f32>());
    let share = light / ground.max(1.0);
    if !(0.12..1.0).contains(&share) {
        return there;
    }
    let off = (0..3)
        .map(|i| (seen[i] - bare[i] * share).abs())
        .sum::<f32>()
        / light.max(1.0);
    there * ((off - 0.10) / 0.12).clamp(0.0, 1.0)
}

/// Trim the figures of `photo` to what is not in `bare`, the same view with
/// nobody in it.
fn sharpen(photo: &mut Photo, bare: &Photograph) {
    if (bare.width, bare.height) != (photo.width, photo.height) {
        return;
    }
    let across = photo.figures_across;
    let down = photo.figures.len() / across;
    let colour = |c: &[u8]| [c[0], c[1], c[2]].map(f32::from);
    for (k, cell) in photo.figures.iter_mut().enumerate() {
        if cell[3] == 0 {
            continue;
        }
        let (x, y) = (k % across, k / across);
        let (x0, x1) = (x * photo.width / across, (x + 1) * photo.width / across);
        let (y0, y1) = (y * photo.height / down, (y + 1) * photo.height / down);
        let (mut most, mut n) = (0.0, 0.0);
        for py in y0..y1.max(y0 + 1) {
            for px in x0..x1.max(x0 + 1) {
                let at = (py * photo.width + px) * 4;
                let (a, b) = (colour(&photo.rgba[at..]), colour(&bare.rgba[at..]));
                most += change(a, b);
                n += 1.0;
            }
        }
        cell[3] = (f32::from(cell[3]) * most / n) as u8;
    }
}

/// How large the sheet is drawn, and its left edge, in a window of this
/// `size` with buttons `side` wide on its right: as wide as leaves them
/// their room.
fn hung(size: (f32, f32), side: f32) -> (f32, f32) {
    let wide = (size.0 - side * 1.15)
        .min(size.1 * 1.16)
        .max(size.0 * 0.4)
        .min(SCROLL_WIDE as f32 * 1.25);
    let left = ((size.0 - wide) * 0.5).min(size.0 - side - wide).max(0.0);
    (left, wide / SCROLL_WIDE as f32)
}

/// A place left to the mist, where a moment couldn't be played back.
fn lost_in_mist() -> Photo {
    Photo {
        width: 16,
        height: 9,
        rgba: [206, 200, 190, 255].repeat(16 * 9),
        mist: vec![1.0; 16 * 9],
        mist_across: 16,
        ..Photo::default()
    }
}

impl WarScroll {
    fn new(
        jobs: Sender<Job>,
        done: Receiver<Done>,
        shots: Vec<(usize, Shot)>,
        replay: Option<Arc<Replay>>,
    ) -> WarScroll {
        WarScroll {
            jobs,
            done,
            height: None,
            places: Vec::new(),
            ink: Vec::new(),
            shots,
            shot: 0,
            replay,
            reel: Reel::Next,
            past: None,
            staged: false,
            again: false,
            taken: None,
            age: 0.0,
            top: -HEADROOM,
            unrolled: 0.0,
            by_itself: true,
            wanted: 0.0,
            held: None,
            saving: false,
            saved: false,
            line: String::new(),
            asked: ScrollEvent::None,
        }
    }

    /// Whether the frame being drawn shows the past standing still, with
    /// nobody on the field, for the second photograph.
    pub(crate) fn bare_stage(&self) -> bool {
        self.staged && matches!(self.reel, Reel::Filming(_, left) if left < BARE_FRAMES)
    }

    fn all_painted(&self) -> bool {
        self.height.is_some() && self.ink.iter().all(Option::is_some)
    }

    /// Lay a hand on it: move it `by` rows (of its own pixels).
    fn wind(&mut self, by: f32) {
        if self.by_itself {
            self.by_itself = false;
            self.wanted = self.top;
        }
        self.wanted += by;
    }

    /// Let it hang and unroll for `dt` more seconds in a window `view` of
    /// its rows tall.
    fn unroll(&mut self, dt: f32, view: f32) {
        let Some(total) = self.height else { return };
        self.age += dt;
        let foot = (total - view * 0.96).max(-HEADROOM);
        if self.by_itself {
            // First down the window, then at a reading pace, waiting at a
            // scene that is not painted yet.
            let full = view * HANG - HEADROOM;
            if self.age < OPENING {
                let t = (self.age / OPENING).clamp(0.0, 1.0);
                self.unrolled = full * (1.0 - (1.0 - t).powi(3));
            } else {
                let wet = (self.places.iter().zip(&self.ink))
                    .find(|(_, ink)| ink.is_none())
                    .map_or(f32::MAX, |(p, _)| p[0] + 40.0);
                let next = self.unrolled + PACE * dt;
                self.unrolled = next.min(wet.max(self.unrolled));
            }
            self.top = (self.unrolled - view * HANG).clamp(-HEADROOM, foot.max(self.top));
        } else {
            self.wanted = self.wanted.clamp(-HEADROOM, foot);
            self.top += (self.wanted - self.top) * (1.0 - (-dt * 11.0).exp());
            let reach = self.top + view * HANG;
            if self.unrolled < reach {
                self.unrolled += (reach - self.unrolled) * (1.0 - (-dt * 7.0).exp());
            }
        }
        self.unrolled = self.unrolled.min(total);
        if self.top >= foot - 40.0 {
            // The foot is in sight: let it down the rest of the way.
            self.unrolled = (self.unrolled + PACE * 4.0 * dt).min(total);
        }
        for (place, ink) in self.places.iter().zip(&mut self.ink) {
            if let Some(ink) = ink
                && self.unrolled > place[0] + 160.0
                && place[1] > self.top
            {
                *ink = (*ink + dt / INK).min(1.0);
            }
        }
    }

    fn view(&self, size: (f32, f32), side: f32) -> ScrollView {
        let (left, scale) = hung(size, side);
        let mut scenes = [[0.0, 0.0, 1.0, 0.0]; SCROLL_SCENES];
        for (s, (place, ink)) in scenes.iter_mut().zip(self.places.iter().zip(&self.ink)) {
            // (Until it is painted its place is bare on the sheet itself.)
            *s = [place[0], place[1], ink.unwrap_or(1.0), place[2]];
        }
        ScrollView {
            left,
            scale,
            top: self.top,
            unrolled: self.unrolled,
            roller: gc_scroll::sheet::ROLLER as f32,
            silk: gc_scroll::sheet::SILK.0 as f32,
            opacity: (self.age / FADE).clamp(0.0, 1.0),
            scenes,
        }
    }

    fn panel(&self) -> ScrollPanel {
        let taken = self.ink.iter().filter(|i| i.is_some()).count();
        let line = if !self.line.is_empty() {
            self.line.clone()
        } else if self.height.is_none() {
            "Grinding the ink...".into()
        } else if !self.all_painted() {
            format!("Painting scene {} of {}...", taken + 1, self.ink.len())
        } else {
            String::new()
        };
        ScrollPanel {
            finished: self.all_painted(),
            saving: self.saving,
            saved: self.saved,
            line,
        }
    }
}

impl Running {
    /// Whether the scroll can be unrolled: the match is decided, or its
    /// replay is over. (Before that it would tell what the other side did.)
    pub(crate) fn can_unroll(&self) -> bool {
        self.battle.is_some()
            && match &self.watching {
                Some(w) => w.over(self.world.tick_count()) || self.world.verdict().is_some(),
                None => self.world.verdict().is_some(),
            }
    }

    /// Unroll the tale of this match over the field.
    pub(crate) fn open_war_scroll(&mut self) {
        if self.war_scroll.is_some() || !self.can_unroll() {
            return;
        }
        let replay = match &self.watching {
            Some(w) => Some(w.replay.clone()),
            None => (self.recording.as_ref()).map(|r| Arc::new(r.recorder.replay().clone())),
        }
        .filter(|r| self.cannot_show(r).is_none());
        let battle = self.battle.as_ref();
        let (tale, shots) = tell(&Source {
            chronicle: &self.chronicle,
            world: &self.world,
            map: &self.heightmap,
            parties: &self.parties,
            units: &self.units.names,
            buildings: &self.buildings,
            won: battle.and_then(|b| b.won),
            me: battle.and_then(|b| b.me),
            portraits: (!self.chronicle.heroes().is_empty())
                .then(|| gc_render::decode_rgba(crate::data::portraits()))
                .flatten(),
            pictured: replay.is_some(),
        });
        let mut shots: Vec<(usize, Shot)> = match &replay {
            Some(_) => shots.into_iter().enumerate().collect(),
            None => Vec::new(),
        };
        shots.sort_by_key(|(_, s)| s.tick);
        let (jobs, to_paint) = channel();
        let (painted, done) = sync_channel(AHEAD);
        // It ends when the scroll is put away: nobody listens any more.
        let painter = spawn_named(Tag::Ui, "war scroll", move || paint(&to_paint, &painted));
        if painter.is_err() || jobs.send(Job::Write(Box::new(tale))).is_err() {
            logln!("grubcraft: no war scroll: its painter could not start");
            self.open_post_game();
            return;
        }
        self.war_scroll = Some(Box::new(WarScroll::new(jobs, done, shots, replay)));
        self.sandbox.dirty = true;
        self.take_over_input();
    }

    /// Roll it up and put it away.
    pub(crate) fn close_war_scroll(&mut self) {
        if let Some(w) = self.war_scroll.take() {
            if matches!(w.reel, Reel::Filming(..)) {
                // The past's smoke is none of the match's.
                self.renderer.clear_particles();
            }
            self.renderer.hang_scroll(None);
            self.sandbox.dirty = true;
            self.reset_ui_input();
        }
    }

    /// The scroll is on screen.
    pub(crate) fn reading_scroll(&self) -> bool {
        self.war_scroll.is_some()
    }

    /// Whether nothing of the field can be seen behind the scroll, nor need
    /// be drawn for a photograph.
    pub(crate) fn scroll_covers(&self) -> bool {
        (self.war_scroll.as_ref()).is_some_and(|w| w.height.is_some() && w.age >= FADE && !w.staged)
            && !self.menu_open
            && self.guide.is_none()
            && self.loading.is_none()
            && self.post_game.is_none()
    }

    /// The window's size and how wide the buttons beside the scroll are, in
    /// its pixels.
    fn scroll_room(&self) -> ((f32, f32), f32) {
        let size = self.window.inner_size();
        let side = gc_ui::war_scroll::SIDE as f32 * self.ui_scale();
        ((size.width as f32, size.height as f32), side)
    }

    /// What is being drawn is the past, for the scroll's painter.
    pub(crate) fn on_stage(&self) -> bool {
        self.war_scroll.as_ref().is_some_and(|w| w.staged)
    }

    /// Once a frame, before anything is drawn: hang what is painted, unroll
    /// it `dt` further, and see to the next moment to photograph.
    fn tend_war_scroll(&mut self, dt: f32) {
        let Some(mut w) = self.war_scroll.take() else {
            return;
        };
        while let Ok(done) = w.done.try_recv() {
            match done {
                Done::Written(height, places) => {
                    if !self.renderer.hang_scroll(Some(height)) {
                        logln!("grubcraft: no war scroll: {height} rows are too many for this GPU");
                        self.open_post_game();
                        return;
                    }
                    w.height = Some(height as f32);
                    w.ink = vec![None; places.len()];
                    w.places = places;
                }
                Done::Strip(strip) => {
                    self.renderer.set_scroll_strip(&strip);
                    // One a frame: they are large.
                    break;
                }
                Done::Painted(k) => {
                    if let Some(ink) = w.ink.get_mut(k) {
                        *ink = Some(0.0);
                    }
                }
                Done::Saved(Ok(path)) => {
                    w.saving = false;
                    w.line = format!("Saved in {}", tail_of(&path));
                    logln!("grubcraft: war scroll saved: {}", path.display());
                    w.saved = true;
                }
                Done::Saved(Err(e)) => {
                    w.saving = false;
                    w.line = format!("Could not save it: {e}");
                }
            }
        }
        self.wind_reel(&mut w);
        let (size, side) = self.scroll_room();
        let (_, scale) = hung(size, side);
        w.unroll(dt, size.1 / scale);
        self.renderer
            .set_scroll_view(w.height.map(|_| w.view(size, side)));
        self.war_scroll = Some(w);
    }

    /// Play the match back to the next moment, and put it on the stage.
    fn wind_reel(&mut self, w: &mut WarScroll) {
        let lead = FILM_STEP * FILM_FRAMES;
        let lead = (lead.as_secs_f32() * TICKS_PER_SECOND as f32) as u32;
        let starts = |s: &Shot, r: &Replay| s.tick.min(r.ticks).saturating_sub(lead);
        match std::mem::replace(&mut w.reel, Reel::Out) {
            Reel::Next => {
                let (Some((_, shot)), Some(replay)) = (w.shots.get(w.shot), &w.replay) else {
                    w.past = None;
                    return;
                };
                let tick = starts(shot, replay);
                let past = w.past.take().filter(|p| p.tick_count() <= tick);
                let rebuild = Rebuild::start(replay.clone(), past, tick, (), |(), _| {});
                w.reel = Reel::Winding(rebuild);
            }
            Reel::Winding(mut rebuild) => match (rebuild.poll(), &w.replay) {
                (None, _) => w.reel = Reel::Winding(rebuild),
                (Some(Ok((world, ()))), Some(replay)) => {
                    // The next goes on from where this one ends, unless it
                    // begins before that.
                    let ends = world.tick_count() + lead;
                    if (w.shots.get(w.shot + 1)).is_some_and(|(_, s)| starts(s, replay) < ends) {
                        w.past = Some(world.clone());
                    }
                    let stage = Stage::new(self, world, replay.clone(), &w.shots[w.shot].1);
                    w.reel = Reel::Filming(Box::new(stage), FILM_FRAMES + BARE_FRAMES);
                }
                (Some(why), _) => {
                    if let Err(why) = why {
                        logln!("grubcraft: a scene of the war scroll is left out: {why}");
                    }
                    // (Nor can any later one be played back.)
                    for (place, _) in &w.shots[w.shot..] {
                        let _ = w.jobs.send(Job::Paint(*place, lost_in_mist(), None));
                    }
                }
            },
            filming @ Reel::Filming(..) => w.reel = filming,
            Reel::Out => {}
        }
    }

    /// Before the field is drawn: put the past on the stage, if a moment is
    /// being photographed, `FILM_STEP` further on than last frame. Returns
    /// the length of the frame to draw, on the clock and in the game.
    pub(crate) fn enter_stage(&mut self, dt: Duration, game_dt: Duration) -> (Duration, Duration) {
        self.tend_war_scroll(dt.as_secs_f32());
        // (Nobody sees the scroll behind the menu, and the menu's own
        // backdrop is the match.)
        if self.menu_open || self.guide.is_some() || self.loading.is_some() {
            return (dt, game_dt);
        }
        let Some(mut w) = self.war_scroll.take() else {
            return (dt, game_dt);
        };
        // Not till the field has faded from sight.
        let hidden = w.height.is_some() && w.age > 0.8;
        if let Reel::Filming(stage, left) = &mut w.reel
            && hidden
        {
            stage.swap(self);
            if std::mem::take(&mut stage.fresh) {
                self.fresh_puppets();
                self.renderer.clear_particles();
            }
            if *left > BARE_FRAMES && !w.again {
                self.sim_clock += FILM_STEP;
            }
            while self.sim_clock >= TICK {
                self.sim_clock -= TICK;
                let tick = self.world.tick_count();
                if tick >= stage.replay.ticks {
                    break;
                }
                self.remember_places();
                self.world.tick(stage.replay.commands_at(tick));
                self.leave_marks();
            }
            self.look_at_buildings();
            self.alpha = self.sim_clock.as_secs_f32() / TICK.as_secs_f32();
            *left -= 1;
            if *left == BARE_FRAMES || *left == 0 {
                self.renderer.photograph();
            }
            w.staged = true;
        }
        let (staged, bare) = (w.staged, w.bare_stage() || w.again);
        self.war_scroll = Some(w);
        if staged && bare {
            (Duration::ZERO, Duration::ZERO)
        } else if staged {
            (FILM_STEP, FILM_STEP)
        } else {
            (dt, game_dt)
        }
    }

    /// Whether this frame is drawn with nobody on the field.
    pub(crate) fn bare_stage(&self) -> bool {
        self.war_scroll.as_ref().is_some_and(|w| w.bare_stage())
    }

    /// How much faster the stage's time runs than the clock's, for a frame
    /// that took `real`.
    pub(crate) fn stage_haste(&self, real: Duration) -> f32 {
        if self.bare_stage() {
            0.0
        } else if self.on_stage() {
            FILM_STEP.as_secs_f32() / real.as_secs_f32().max(0.004)
        } else {
            1.0
        }
    }

    /// After the frame is drawn: put the match back, hand the photograph to
    /// the painter, and do what was asked of the scroll.
    pub(crate) fn leave_stage(&mut self) {
        let Some(mut w) = self.war_scroll.take() else {
            return;
        };
        if std::mem::take(&mut w.staged)
            && let Reel::Filming(mut stage, left) = std::mem::replace(&mut w.reel, Reel::Out)
        {
            let picture = self.renderer.take_photograph();
            // The first photograph, or the second that shows the bare field.
            let mut done = false;
            match (picture, w.taken.take()) {
                (Some(p), None) => {
                    w.taken = Some(Photo {
                        width: p.width,
                        height: p.height,
                        rgba: p.rgba,
                        mist: mist(self, &self.camera),
                        mist_across: MIST_ACROSS,
                        figures: figures(self, &self.camera),
                        figures_across: FIGURES_ACROSS,
                    });
                }
                (Some(bare), Some(photo)) => {
                    let place = w.shots[w.shot].0;
                    let _ = w.jobs.send(Job::Paint(place, photo, Some(bare)));
                    done = true;
                }
                (None, taken) => w.taken = taken,
            }
            stage.swap(self);
            if done {
                w.reel = Reel::Next;
                w.shot += 1;
                // (Or it is there already, from before this one.)
                w.past.get_or_insert(stage.world);
                self.renderer.clear_particles();
            } else {
                // (A frame the window skipped takes no photograph.)
                w.again = w.taken.is_none() && left <= BARE_FRAMES;
                let left = match &w.taken {
                    None => left.max(BARE_FRAMES + 1),
                    Some(_) => left.max(1),
                };
                w.reel = Reel::Filming(stage, left);
            }
        }
        let asked = std::mem::take(&mut w.asked);
        self.war_scroll = Some(w);
        match asked {
            ScrollEvent::None => {}
            ScrollEvent::Save => self.save_scroll(),
            ScrollEvent::Back => self.close_war_scroll(),
            ScrollEvent::Report => {
                self.close_war_scroll();
                self.open_post_game();
            }
            ScrollEvent::MainMenu => {
                self.close_war_scroll();
                self.open_menu();
            }
        }
    }

    fn save_scroll(&mut self) {
        let Some(w) = &mut self.war_scroll else {
            return;
        };
        let Some(dir) = pictures_dir() else {
            w.line = "There is no folder to save it in".into();
            return;
        };
        let now = replays::now();
        let stamp = replays::date_time(now).replace(':', "-");
        let path = dir.join(format!("War scroll {stamp}-{:02}.jpg", now % 60));
        w.saving = w.jobs.send(Job::Save(path)).is_ok();
    }

    /// Draw the buttons beside the scroll.
    pub(crate) fn run_war_scroll(&mut self) {
        let (screen, scale) = self.ui_screen();
        let mut input = std::mem::take(&mut self.ui_input);
        input.mouse = self.ui_cursor();
        self.ui.begin_frame(input, screen);
        if let Some(w) = &mut self.war_scroll {
            let asked = gc_ui::war_scroll::frame(&w.panel(), &mut self.ui);
            // (A key may have asked for something already.)
            if asked != ScrollEvent::None {
                w.asked = asked;
            }
        }
        self.ui.end_frame();
        hud::upload_ui(&mut self.renderer, &mut self.ui_quads, &self.ui.draw, scale);
        if self.scroll_covers() {
            self.renderer.set_covered([[0.0, 0.0, 1e6, 1e6]]);
        }
    }

    /// Mouse and keys while the scroll hangs. True when the event is dealt
    /// with.
    pub(crate) fn war_scroll_event(&mut self, event: &WindowEvent) -> bool {
        let (size, side) = self.scroll_room();
        let cursor = self.input.cursor;
        let report = |r: &Running, code| r.bound_code(code) == KeyCode::KeyJ;
        let to_report = matches!(event, WindowEvent::KeyboardInput { event: key, .. }
            if matches!(key.physical_key, PhysicalKey::Code(c) if report(self, c)));
        let Some(w) = &mut self.war_scroll else {
            return false;
        };
        let (_, scale) = hung(size, side);
        let page = size.1 / scale * 0.8;
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(from) = w.held {
                    w.wind((from - position.y) as f32 / scale);
                    w.held = Some(position.y);
                }
                self.input.cursor = Some(*position);
                true
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *button == MouseButton::Left {
                    match state {
                        ElementState::Pressed => {
                            self.ui_input.pressed = true;
                            w.held = (cursor.filter(|c| (c.x as f32) < size.0 - side)).map(|c| c.y);
                        }
                        ElementState::Released => {
                            self.ui_input.released = true;
                            w.held = None;
                        }
                    }
                }
                true
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let rows = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y * WHEEL,
                    MouseScrollDelta::PixelDelta(p) => -p.y as f32,
                };
                w.wind(rows / scale);
                true
            }
            WindowEvent::KeyboardInput { event: key, .. } => {
                if key.state != ElementState::Pressed {
                    return false;
                }
                let PhysicalKey::Code(code) = key.physical_key else {
                    return true;
                };
                match code {
                    KeyCode::ArrowDown => w.wind(WHEEL / scale),
                    KeyCode::ArrowUp => w.wind(-WHEEL / scale),
                    KeyCode::PageDown | KeyCode::Space => w.wind(page),
                    KeyCode::PageUp => w.wind(-page),
                    KeyCode::Home => w.wind(-1e6),
                    KeyCode::End => w.wind(1e6),
                    KeyCode::Escape if !key.repeat => self.ui_input.escape = true,
                    _ if to_report && !key.repeat => w.asked = ScrollEvent::Report,
                    _ => {}
                }
                true
            }
            _ => false,
        }
    }
}

/// The end of a path, short enough to read under a button.
fn tail_of(path: &std::path::Path) -> String {
    let mut parts: Vec<_> = (path.iter().rev().take(3))
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    parts.reverse();
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scroll(scenes: &[[f32; 3]], height: f32) -> WarScroll {
        let (_, done) = channel();
        WarScroll {
            height: Some(height),
            places: scenes.to_vec(),
            ink: vec![None; scenes.len()],
            ..WarScroll::new(channel().0, done, Vec::new(), None)
        }
    }

    #[test]
    fn a_shadow_is_nobody_and_a_soldier_is_somebody() {
        let grass = [90.0, 130.0, 50.0];
        assert_eq!(change(grass, grass), 0.0);
        assert_eq!(change(grass.map(|v| v * 0.5), grass), 0.0);
        assert_eq!(change([120.0, 40.0, 150.0], grass), 1.0);
        assert_eq!(change([230.0, 225.0, 220.0], grass), 1.0);
    }

    #[test]
    fn it_waits_for_its_scenes_and_comes_to_its_foot() {
        let mut w = scroll(&[[3000.0, 3600.0, 130.0]], 8000.0);
        let run = |w: &mut WarScroll, seconds: u32| {
            for _ in 0..seconds * 30 {
                w.unroll(1.0 / 30.0, 1400.0);
            }
        };
        run(&mut w, 60);
        assert!((w.unrolled - 3040.0).abs() < 1.0, "{}", w.unrolled);
        assert!(!w.all_painted());
        w.ink[0] = Some(0.0);
        run(&mut w, 60);
        assert_eq!(w.unrolled, 8000.0);
        assert_eq!(w.ink[0], Some(1.0));
        assert!(w.top > 8000.0 - 1400.0, "the foot is in sight: {}", w.top);
        // A hand winds it back up, and it stays there.
        w.wind(-1e6);
        run(&mut w, 5);
        assert!((w.top + HEADROOM).abs() < 1.0);
        run(&mut w, 20);
        assert!((w.top + HEADROOM).abs() < 1.0);
    }

    #[test]
    fn a_reader_may_run_ahead_of_the_painter() {
        let mut w = scroll(&[[3000.0, 3600.0, 130.0]], 8000.0);
        for _ in 0..90 {
            w.unroll(1.0 / 30.0, 1400.0);
        }
        w.wind(1e6);
        for _ in 0..300 {
            w.unroll(1.0 / 30.0, 1400.0);
        }
        assert_eq!(w.unrolled, 8000.0);
        // The ink still waits for its scene.
        assert_eq!(w.ink[0], None);
        assert_eq!(w.view((1920.0, 1080.0), 200.0).scenes[0][2], 1.0);
    }

    #[test]
    fn it_leaves_the_buttons_their_room() {
        for (size, side) in [
            ((800.0, 600.0), 204.0),
            ((1280.0, 800.0), 204.0),
            ((1920.0, 1080.0), 204.0),
            ((3840.0, 2160.0), 408.0),
            ((3440.0, 1440.0), 204.0),
            ((5120.0, 1440.0), 204.0),
            ((7680.0, 4320.0), 612.0),
        ] {
            let (left, scale) = hung(size, side);
            assert!(left >= 0.0);
            assert!(left + scale * 1440.0 <= size.0 - side + 1.0, "{size:?}");
            assert!(scale > 0.3);
        }
    }
}
