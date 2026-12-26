//! Grubcraft: Conquest and Field Battle over the deterministic simulation,
//! alone against computer players or with friends over the network. Without
//! a menu the game opens a four-player sandbox drill: you command player 1
//! (red) and the other three wander the map on their own (`--sandbox` starts
//! on an empty field instead, with nobody moving unless you order it).
//!
//! Sandbox: Tab switches which side you command (all four can be ordered).
//! B turns placing on and off: left-click puts down a regiment of the chosen
//! type for that side, facing away from the camera, and [ and ] choose the
//! type. The top bar's Place button (or B) opens a panel listing the types
//! (the Field types, or any faction's roster troops, which starts the
//! sandbox again on the Conquest table) and sides to click
//! (docs/08-ui-ux.md#the-place-panel). K does the same for buildings (the sandbox only): click puts the
//! chosen building down, centred on the cursor, and [ and ] choose which.
//! While a building is being placed (K, or a worker's build menu in Conquest)
//! R, or the mouse wheel instead of zooming, turns it a quarter turn clockwise
//! (Shift+R back), and the ghost and the order carry the turn.
//! Delete (or Backspace) takes the building under the cursor, else the
//! selected regiments, off the field; Shift + Delete clears it. Right-click
//! an enemy building to send the selected regiments against it. In Conquest, with one of your
//! finished towers selected, right-click an enemy regiment to make the tower shoot it first, or open
//! ground to let it choose again. P pauses; - and = slow the game down to a tenth
//! or speed it up to four times. T opens the stats panel for the chosen type:
//! Up and Down pick a stat, Left and Right change it (Shift for ten steps),
//! and regiments on the field change at once (on whichever table the sandbox
//! runs on). Shift+R reloads `data/units.ron` when the game runs from the
//! repository and was built with `--features dev`; on the roster table it
//! says to choose a Field type first, as the roster is baked, not read
//! from disk.
//! H, F1 or the ? Help button in the top bar opens the Marshal's Scroll: the keys
//! in groups, and what each computer player is doing and expects (F1 finds an
//! idle worker instead while a Conquest match has one). C shows the credits for
//! the art. I hands the side you command to the battle AI (Recruit, then
//! Veteran, then General, then back to you).
//!
//! Soldiers are low-poly models (baked from free packs by `gc_artbake`) that
//! walk, run, fight, shoot and fall with their own animations; parts of each
//! take the team colour. Zoom far out and the Commander View replaces them
//! with one block and banner per regiment.
//!
//! The top bar says what you are playing (mode, side, speed, clock) and, in
//! Conquest, your stores. The bottom bar has a minimap (click or drag to move the camera, right-click
//! to send the selection there) and an army tray of regiment cards (click to
//! select, Shift-click to toggle, double-click to centre). The command grid
//! has Q (move), W (attack; on open ground it advances) and A (advance), each
//! followed by a left-click, and R (formation). Hold Shift on a right-click
//! (or the click after Q, W or A) to queue the order after the ones a
//! regiment already has, up to four; an order without Shift replaces them.
//! Badges on the screen edge point at your regiments and buildings under attack,
//! ambushes and routs that are out of view; click one or press Space to look there.
//! Shift+H previews the hero panel with a made-up hero (abilities and all).
//! Orders: left-click one of your regiments to select it, or left-drag a box around
//! several; Shift adds or removes. Right-click the ground to march the
//! selection there side by side, facing the way they travel; right-drag to
//! draw the line they form instead (its length sets their frontage; they face
//! away from the camera side of the line); a big selection forms several
//! lines. Shift+right-click queues a march or an attack behind the current
//! orders. Right-click an enemy regiment to attack it; archers (each army's
//! back two rows) also shoot enemies in range on their own, and blocks that
//! touch fight. R (or F) changes the selection's formation (not while locked in
//! melee): Line, Tight (stronger to hold, cramped for swinging blades),
//! Loose (gaps for blades to swing and arrows to miss) and, for regiments
//! with shields, Shield wall (turns arrows from the front, marches at half
//! pace, never charges). Z braces spears and pikes against a charge (they
//! stand until given another order; Z again lifts them) and V pulls the
//! selection out of its fights in good order: it backs away 8 tiles facing
//! the enemy, who gets one parting blow and doesn't follow. X lights the
//! selection's torches at night (X again puts them out): seen from afar,
//! but they see further and can't be ambushed. Banners show morale: blinking amber is wavering,
//! white is routing (no orders until it rallies), grey is shattered.
//! Regiments find their own way around cliffs and deep water; a selected
//! regiment's route shows as a dotted line, and G shows the ground no
//! regiment can cross.
//! Woods and tall grass hide regiments (docs/20-ambushes.md): enemies your
//! side can't see aren't drawn, yours that the enemy can't see carry a
//! moss-green flag, and a sprung ambush shows an "AMBUSH!" message with a
//! drum and horn. Shift+V in the sandbox shows every regiment, hidden or not.
//! Ctrl (or Cmd) + a number key saves the selection as a control group; the
//! number recalls it (Shift adds it), and pressing it twice quickly centres
//! the camera on it. Ctrl+Shift + a number locks it as an army that keeps
//! its shape on every group order, and Alt + a number sends the selection
//! to join that army.
//!
//! The game opens on the main menu (Play, Sandbox, Replays, Unit viewer,
//! Settings, Guide); Esc brings it back during a match. Play hosts or joins
//! a lobby over the local network (`gc_net`, see `online.rs`), with AI
//! players at Recruit, Veteran, General or Warlord in any slot. Starting it
//! opens a Conquest match (`conquest.rs`) or a Field Battle
//! (`gc_match::battle`), where each side's army, bought from its points
//! budget in the lobby, deploys on its start. The computer players command
//! theirs, and the panel says VICTORY or DEFEAT once a side has won.
//
//! Sound: effects and music play through the default output device; they
//! follow the camera (quieter and panned by distance). M mutes everything, N
//! turns the music off or on. Battle music fades in as regiments engage.
//!
//! Camera: arrow keys / screen edges / two-finger scroll pan; mouse wheel or
//! pinch zooms; Alt + middle-drag, two-finger rotate, or `,` and `.` turn the view;
//! middle-click or Home resets the rotation; ` (backquote) or F11 toggles the
//! dev overlay and prints memory by subsystem;
//! Y, with a regiment selected, rides with it: the camera hangs just above
//! head height behind its rear ranks, looking where it faces, so you feel
//! you are in the line, and selecting and ordering work as usual (in a
//! replay too). Y or Esc again, or any pan, zoom or rotate (arrow keys,
//! screen edges, scrolling, the wheel, a pinch or twist, middle-drag, a click
//! on the minimap), brings back the bird's-eye view over that regiment. A
//! regiment that shatters or is destroyed hands the view back by itself; a
//! routing one is still followed;
//! Esc leaves placing, the stats panel or the credits, and otherwise opens
//! the menu.
//!
//! Flags: `--sandbox` starts on an empty field; `--battle recruit|veteran|general|warlord`
//! starts a Field Battle against one computer player of that level (with
//! `--players N`, against N - 1 of them, each for themselves);
//! `--conquest ribcage_pass|four_teeth|land-mixed|...` starts Conquest on that map (a
//! shipped map's file or a lobby map's name), every other start held by an idle side;
//! `--host` opens a LAN lobby at once and `--join ADDRESS` joins one; `--no-menu` skips the main menu
//! (`--frames` implies it, `--menu` overrides); `--seed N` picks the map seed the Host a game card and a `--battle` start on; `--frames N` quits after N frames
//! and prints a final stats line (for measuring memory on real machines);
//! `--hidden-frames N` (2 or more) leaves the last N of them undrawn, as for a hidden window,
//! and prints how much the process grew meanwhile;
//! `--map NAME|FILE` opens on a shipped map (`ribcage_pass`, `four_teeth`) or
//! a map file instead of the seeded map, to look round it in the sandbox
//! (Field Battles, replays and network matches still play on seeded maps,
//! and switch to one);
//! `--quality battery|balanced|high|ultra` draws this run at that Graphics preset instead
//! of the saved one (not saved: it is for measuring and for screenshots, docs/31-surface-detail.md);
//! `--no-governor` keeps High and Ultra from shedding looks when the frames lag
//! (docs/12-performance.md, "The governor"), for screenshots on a slow GPU;
//! `--overlay` starts with the dev overlay shown; `--no-audio` never opens
//! the sound card; `--no-shadows`, `--no-glow` and `--no-aa` turn off the sun's
//! shadows, the glow around bright light and the anti-aliasing, and
//! `--no-kept-ground` works the ground out afresh every frame even while the
//! camera holds still (to measure what keeping it saves); `--no-still-cache`
//! poses the settled dead and the buildings every frame like anyone else (to
//! compare, and to measure what keeping their meshes saves); `--no-caster-sweep`
//! poses and draws every soldier in the sun's square as one on screen, not only
//! those whose shadow reaches the view (to compare); `--ultra-relief on|off`
//! turns Ultra's relief from the textures' heights (parallax near the eye,
//! cavity occlusion, rock relief) off to compare it in a screenshot (on by
//! default, no effect below Ultra); `--ultra-detail on|off` the same for
//! Ultra's 512 px detail over buildings and units; `--ultra-shadows on|off` the
//! same for Ultra's near shadow map, contact-hardening edges and the sun's light
//! in the air (High's shadows when off); `--haze on|off` the same
//! for High and Ultra's heat haze and shock rings; `--filmic on|off` the same for High and Ultra's
//! hue-keeping film curve and grade table (the plain curve when off; the tuning
//! panel, F10, has the same switch); `GC_MIST_HOUR=H` (a dev knob) lays the
//! mist that hour of the day would (6 is the dawn's thickest); `GC_EYE_NUDGE=DX,DZ` (tiles, a dev knob)
//! moves a hero's first-person eye by that much, to see the parallax shift
//! between two frames; `GC_SHOWROOM_VIEW=SCALE[,YAW[,PITCH[,DX[,DZ[,DY]]]]]` (a dev knob) closes the
//! showroom's camera in on a wall, a roof or an arm (docs/31, "Ultra textures, stage 4"); `--latency 1|2|3` sets
//! frames in flight; `--render-scale F` renders at a
//! fraction of the window's pixels; `--draw all|terrain|blocks|none` turns
//! parts of the frame off to measure what they cost; `--lod 0..3` draws
//! every soldier at one level of detail, to inspect it;
//! `--showroom all|buildings|NAME[,NAME...]` stands the named models (names as in
//! `assets-src/models.ron` and `assets-src/buildings/*.ron`; `all` is every
//! soldier, `buildings` every building stage) in a row on an empty field under a fixed camera,
//! cycling through idle, walk, attack and death, and `--showroom-clip
//! idle|walk|attack|shoot|cheer|die|march|look|kill|finish|blows|reel` holds one clip instead (`march`
//! walks with the attack on the upper body, `look` idles looking round, `kill`
//! plays a half of a matched kill over and over, `finish` a finisher, `blows`
//! a soldier's blows of a fight in turn, `reel` the ways a regiment reels);
//! `--viewer NAME|start` opens the Unit viewer (main menu) on the named unit,
//! or on the first unit with a model; `--fx-demo` sets off every particle
//! effect at the camera's focus in slow motion, and `--fx-still` freezes them
//! at several ages, to look at them.

// A released Windows exe opens no console window beside the game. Its log
// lines still reach a pipe the launcher gives it (the smoke run reads them)
// and always reach the log file; a failed start shows a message box
// (`gc_platform::diag::alert`).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
mod standing;
mod aftermath;
mod ambient;
mod army_shape;
mod army_wheel;
mod art;
mod art_ahead;
mod atmosphere;
#[cfg(test)]
mod balance_gate;
mod bound_keys;
mod bridge_fall;
mod bridge_kit;
mod bridge_span;
mod buildings;
mod camera;
mod camp_marks;
#[cfg(test)]
mod camp_tests;
mod cinema;
mod clearance;
mod clearing;
mod coach;
mod cocoon;
#[cfg(test)]
mod companies_golden;
mod conquest;
mod conquest_ai;
mod conquest_card;
#[cfg(test)]
mod conquest_golden;
#[cfg(test)]
mod conquest_soak;
mod convert;
mod credits;
mod creeps;
mod dam_kit;
mod data;
mod dev_views;
mod director;
mod ditch_kit;
mod draw_buildings;
mod draw_field;
mod draw_life;
mod draw_spells;
#[cfg(test)]
mod duels;
mod effects;
#[cfg(test)]
mod faction_golden;
mod faction_powers;
mod field;
#[cfg(test)]
mod field_balance;
mod fields;
mod fog;
mod folk;
mod footprints;
mod fortress;
mod frame_clock;
#[cfg(test)]
mod frontier_golden;
mod fx_demo;
#[cfg(test)]
mod goldens;
mod ground_look;
mod groups;
mod hamlet_marks;
mod hands;
mod haze;
#[cfg(test)]
mod headless;
mod input;
mod land;
mod ledger;
#[cfg(test)]
mod level_survey;
mod lights;
mod load_tips;
mod making;
mod map_keys;
mod marks;
mod match_setup;
mod match_thread;
mod missiles;
mod news;
mod objectives;
mod opening;
mod options;
mod orders;
mod overlay;
mod parley;
mod past;
mod person_body;
mod person_cast;
mod person_feel;
mod person_hud;
mod person_ranged;
mod picking;
mod plates;
mod plea_ui;
#[cfg(test)]
mod pleas_golden;
mod post_game;
mod power_edge;
#[cfg(test)]
mod presentation_bench;
mod ramp_kit;
mod sandbox_tools;
mod scenes;
mod standard_ui;
mod startup;
mod steer_input;
mod steer_predict;
#[cfg(test)]
mod stress;
mod take_command;
mod tale;
mod team_colors;
mod titan_plan;
mod turns;
mod view;
mod view_switch;
#[cfg(test)]
mod wall_survey;
mod war_scroll;
mod watch;
// The Guide's data (docs/08-ui-ux.md#guide).
mod column;
mod company_ui;
mod council_ui;
#[cfg(test)]
mod dam_golden;
mod drawn_tool;
#[cfg(test)]
mod field_heroes_golden;
mod guide_data;
#[cfg(test)]
mod hamlets_golden;
mod heart;
mod hero_casts;
#[cfg(test)]
mod hero_golden;
mod hud;
mod known;
mod landmarks;
mod last_seen;
mod lens;
mod map_live;
mod map_picture;
mod map_preview;
mod match_kit;
mod mechanics_data;
#[cfg(test)]
mod mercenaries_golden;
#[cfg(test)]
mod moat_scene;
mod models;
mod motion;
mod moves;
mod omens;
mod online;
#[cfg(test)]
mod possessed_golden;
#[cfg(test)]
mod prisoners_golden;
mod profile;
mod props;
mod puppets;
mod replays;
#[cfg(test)]
mod research_golden;
mod research_words;
mod resolution;
#[cfg(test)]
mod restage_golden;
mod ring_tool;
#[cfg(test)]
mod river_ai;
mod river_debris;
#[cfg(test)]
mod river_golden;
mod river_watch;
mod road;
mod roster;
mod rough_snap;
mod sandbox;
mod scars;
mod scenery;
mod selection;
mod showroom;
mod siege;
#[cfg(test)]
mod siege_golden;
#[cfg(test)]
mod siege_kit;
mod siege_names;
mod siege_plan;
mod siege_retold;
mod siege_titles;
mod siege_ui;
mod site_marks;
mod site_ui;
mod skin;
mod sky_news;
mod sounds;
mod spells;
#[cfg(test)]
mod still_pictures;
mod talk;
#[cfg(test)]
mod titan_golden;
mod titan_ui;
mod tracks;
mod unfinished;
mod updater;
mod viewer;
mod wall_hold;
mod wall_kit;
mod wall_lines;
mod wall_tool;
#[cfg(test)]
mod walls_golden;
mod wreck;

use std::sync::Arc;
use std::time::{Duration, Instant};

use gc_ai::Minds;
use gc_audio::VoiceLine;
use gc_match::battle::{Battle, Party};
use gc_platform::logln;
use gc_platform::tagged_alloc::{self, Tag, TaggedAlloc};
use gc_render::{BoxInstance, FrameParams, Renderer, SoldierInstance, UiQuad};
use gc_sim::arrange::Army;
use gc_sim::formation::GroupMember;
use gc_sim::scenario::Drill;
use gc_sim::{
    BuildingId, COLUMN_DEFENCE, COLUMN_FILES, Capacities, Formation, Growth, LOOSE_DEFENCE,
    MoraleState, PlayerCommand, PlayerId, RegimentHandle, TIGHT_DEFENCE, UnitId, UnitStats,
    WEDGE_DEFENCE, WEDGE_RANKS, World,
};
use gc_ui::lobby::MatchStart;
use gc_ui::{Menu, Ui, UiInput};
use glam::{Vec2, Vec3};
use winit::dpi::PhysicalPosition;
use winit::event_loop::{ControlFlow, EventLoop};
use winit::keyboard::KeyCode;
use winit::window::Window;

use art::{Art, Size};
use camera::{FollowCamera, RtsCamera};
use convert::{
    banner_model, drawn_pose, drawn_position, from_fx_vec, fx_to_f32, fx_vec, mb, spread_hash,
    to_fx,
};
use gc_map::Map;
use map_keys::{MapKey, make_map};
use match_setup::{MatchKind, Play, Recording, Restaging, UnitTable, Watching};
use models::Action;
use options::{by_name, parse_args};
use puppets::{Block, Fighter, Puppets, Stance};
use selection::Picked;
use startup::{App, HiddenCheck, MemoryTimeline, SKIPPED_FRAME_PAUSE};
use watch::{firm_ground, in_sight};

#[global_allocator]
static ALLOC: TaggedAlloc = TaggedAlloc;

const TICK: Duration = Duration::from_millis(1000 / gc_sim::TICKS_PER_SECOND as u64);
const HUMAN: PlayerId = 0;
/// The news tells of debris striking our troops at most this often.
const DEBRIS_NEWS_SECONDS: u32 = 10;
/// The news tells of debris jamming on our bridges at most this often.
const JAM_NEWS_SECONDS: u32 = 30;

/// A flood band in a word, for the dam news.
fn band_word(band: gc_sim::rivers::Band) -> &'static str {
    use gc_sim::rivers::Band;
    match band {
        Band::Minor => "minor",
        Band::Flood => "moderate",
        Band::Major => "major",
        Band::Catastrophic => "catastrophic",
    }
}

/// Whether news last told at tick `told` may be told again at tick `now`,
/// at most every `seconds`; if so, `told` becomes `now`.
fn quiet_since(told: &mut Option<u32>, now: u32, seconds: u32) -> bool {
    let quiet = told.is_none_or(|t| now.saturating_sub(t) >= seconds * gc_sim::TICKS_PER_SECOND);
    if quiet {
        *told = Some(now);
    }
    quiet
}
/// Team colours: Ember red, Brood violet, Choir cyan, Concord bone.
const TEAM_COLORS: [[u8; 3]; 4] = [
    [178, 38, 30],
    [104, 52, 140],
    [52, 160, 186],
    [214, 204, 170],
];
const EDGE_SCROLL_PX: f64 = 6.0;
/// Height of a placeholder box soldier, for unit types without a model.
const SOLDIER_HEIGHT: f32 = 0.95;
/// How far above the water line the ground still holds mist (a ford's ramps
/// and a fen's low shores lie within it), how far in from the map's edge it
/// begins, and its colour before the light: pale, for the sun and the sky to
/// colour.
const MIST_BANK: f32 = 0.3;
/// Tiles from the camera's focus a storm's bolt is seen flash and heard.
const THUNDER_REACH: f32 = 160.0;
const MIST_EDGE: f32 = 3.0;
const MIST_TINT: [u8; 3] = [214, 222, 232];
/// A side's general (see `gc_sim::generals`) stands this much taller than
/// his men, in his side's colour lightened by [`GENERAL_LIGHT`].
const GENERAL_SCALE: f32 = 1.15;
/// How far a man finishing one on the ground bends his chest and head down
/// to him, as `SoldierInstance::look` pitches (127 is an eighth of a turn).
const FINISH_PITCH: i8 = 110;
const GENERAL_LIGHT: f32 = 0.35;

/// The colour a general is drawn in: his side's, lightened, with his own
/// tone.
fn general_colour([r, g, b]: [u8; 3], tone: u8) -> [u8; 4] {
    let light = |c: u8| (f32::from(c) + (255.0 - f32::from(c)) * GENERAL_LIGHT) as u8;
    [light(r), light(g), light(b), tone]
}
/// Commander View: past this camera distance soldiers give way to one
/// banner block per regiment, and come back below the second distance.
const COMMANDER_IN: f32 = 175.0;
const COMMANDER_OUT: f32 = 160.0;
/// Commander View block height and banner, in tiles.
const COMMANDER_BLOCK_HEIGHT: f32 = 0.6;
const COMMANDER_POLE: [f32; 3] = [0.3, 5.0, 0.3];
const COMMANDER_FLAG: [f32; 3] = [2.6, 1.8, 0.25];
/// How often the dead are counted for ruined hamlets and the crows'
/// bodies, in seconds of effects time.
const RUIN_CHECK: f32 = 1.0;
/// An army's one standard (docs/42, "Standing armies"): a tall pole at
/// its middle with a wide flag, and a bar on the flag for each step of its
/// number (the key it is on).
const ARMY_POLE: [f32; 3] = [0.25, 7.0, 0.25];
const ARMY_FLAG: [f32; 3] = [3.2, 2.0, 0.2];
/// Control group `n`'s name, as the HUD shows it: key 0 is group 10.
fn army_label(n: usize) -> usize {
    (n + 9) % 10 + 1
}

/// The middle of a flag of size `flag` flying from a pole at `pos`, to the
/// right of `facing`.
fn mid_of(pos: Vec2, facing: Vec2, flag: [f32; 3]) -> Vec2 {
    pos + Vec2::new(facing.y, -facing.x) * (flag[0] / 2.0)
}

/// A standard at `pos`: a pole, and a flag of `color` flying from its
/// top to the right of `facing`; or `stand`'s model (with the art and the
/// ground's height there) in their place, its cloth where the flag flies.
/// Gives the flag's middle and how high its foot is lifted, to mark it.
fn push_standard(
    instances: &mut Vec<BoxInstance>,
    stand: Option<(&mut Art, usize, f32, f32)>,
    pos: Vec2,
    facing: Vec2,
    pole: [f32; 3],
    flag: [f32; 3],
    color: [u8; 3],
) -> (Vec2, f32) {
    let mid = mid_of(pos, facing, flag);
    let lift = pole[1] - flag[1];
    if let Some((art, model, ground, lift)) = stand {
        let prop = props::Prop {
            facing,
            scale: pole[1] / props::STANDARD_POLE,
            color,
            lift,
            ..props::Prop::at(pos)
        };
        if props::put(art, model, prop, ground) {
            return (mid, pole[1] - flag[1]);
        }
    }
    instances.push(BoxInstance {
        pos: pos.to_array(),
        facing: facing.to_array(),
        size: pole,
        color: [60, 48, 36, 0],
        lift: 0.0,
    });
    instances.push(BoxInstance {
        pos: mid.to_array(),
        facing: facing.to_array(),
        size: flag,
        color: [color[0], color[1], color[2], 0],
        lift,
    });
    (mid, lift)
}

/// A high-contrast edge on a flag of size `flag` at `mid` and `lift`: a
/// white strip and an ink strip above it and below it.
fn push_edges(
    instances: &mut Vec<BoxInstance>,
    mid: Vec2,
    facing: Vec2,
    flag: [f32; 3],
    lift: f32,
) {
    let strip = flag[1] * 0.12;
    let white = [245, 245, 240, 0];
    let ink = [20, 14, 8, 0];
    for (color, at) in [
        (white, lift + flag[1]),
        (ink, lift + flag[1] + strip),
        (white, lift - strip),
        (ink, lift - 2.0 * strip),
    ] {
        instances.push(BoxInstance {
            pos: mid.to_array(),
            facing: facing.to_array(),
            size: [flag[0], strip, flag[2] * 1.1],
            color,
            lift: at,
        });
    }
}

/// Where the bodies of the fallen lie on the field for a crow to stand on,
/// each where it comes to rest (a man still falling or thrown counts where
/// he will lie), leaving out those sinking to make room for newer dead.
fn lying_bodies(puppets: &Puppets) -> impl Iterator<Item = Vec2> + '_ {
    (puppets.corpses())
        .filter(|c| c.sink == 0.0 && !c.yielded)
        .map(|c| aftermath::body_at(c.rest, c.rest_facing))
}

/// `GC_CAMERA_AT` (a dev knob, for screenshots): where the strategy camera
/// starts. `X,Z[,YAW[,PITCH]]` puts its focus on that tile; `land:NAME[,YAW[,PITCH]]`
/// puts it on the cliffs of that land (`meadow`, `forest`, `fen`, `highland`,
/// `waste`, `valley`) where there are most within 8 tiles, and logs where it
/// looked. YAW and PITCH are degrees; a low PITCH with `--distance` is a view
/// from a hero's eye height (the eye is `distance * sin(PITCH)` tiles up).
fn camera_knob() -> Option<(Option<String>, Vec<f32>)> {
    let v = std::env::var("GC_CAMERA_AT").ok()?;
    let mut parts = v.split(',');
    let first = parts.next()?.trim();
    let nums: Vec<f32> = parts.filter_map(|p| p.trim().parse().ok()).collect();
    if let Some(land) = first.strip_prefix("land:") {
        Some((Some(land.to_ascii_lowercase()), nums))
    } else {
        let x = first.parse().ok()?;
        let mut all = vec![x];
        all.extend(nums);
        Some((None, all))
    }
}

/// The tile of `map` with the most cliff cells of `land` within 8 tiles (a
/// block's centre, stepping 4 tiles), and the count.
fn cliffiest(map: &Map, land: gc_map::def::Land) -> Option<(Vec2, usize)> {
    let tiles = map.tiles as i32;
    let cells = map.cliff_cells();
    let per = gc_sim::nav::CELLS_PER_TILE;
    let side = tiles * per;
    let mut best: Option<(Vec2, usize)> = None;
    for cy in (8..tiles - 8).step_by(4) {
        for cx in (8..tiles - 8).step_by(4) {
            if map.land_at((cy * tiles + cx) as usize) != Some(land) {
                continue;
            }
            let mut n = 0;
            for y in (cy - 8) * per..(cy + 8) * per {
                for x in (cx - 8) * per..(cx + 8) * per {
                    if cells[(y * side + x) as usize] == 1
                        && map.land_at(((y / per) * tiles + x / per) as usize) == Some(land)
                    {
                        n += 1;
                    }
                }
            }
            if best.is_none_or(|(_, b)| n > b) {
                best = Some((Vec2::new(cx as f32 + 0.5, cy as f32 + 0.5), n));
            }
        }
    }
    best
}

/// `GC_EYE_NUDGE=DX,DZ` (a dev knob): tiles added to a hero's first-person
/// eye, to show the Ultra parallax's shift between two frames. Zero unset.
fn eye_nudge() -> Vec2 {
    static NUDGE: std::sync::OnceLock<Vec2> = std::sync::OnceLock::new();
    *NUDGE.get_or_init(|| {
        std::env::var("GC_EYE_NUDGE")
            .ok()
            .and_then(|v| {
                let (x, z) = v.split_once(',')?;
                Some(Vec2::new(x.trim().parse().ok()?, z.trim().parse().ok()?))
            })
            .unwrap_or(Vec2::ZERO)
    })
}

/// Ground height for the cameras: the terrain, or the water's surface where
/// it is deeper than the bed.
fn ground_of(map: &Map, p: Vec2) -> f32 {
    map.surface_at(p.x, p.y)
}

/// While riding, a ray picks a block of soldiers this far outside its edges,
/// and from the ground up to this height (soldiers are up to 1.6 tall, and
/// their banners rise above them), in tiles: from a low camera a ground
/// point is a poor guide.
const RIDE_PICK_MARGIN: f32 = 0.5;
const RIDE_PICK_HEIGHT: f32 = 3.0;
/// The most burning tiles drawn ablaze at once: across a bigger fire,
/// every so many (each also lights the ground).
const MOST_FIRES_DRAWN: usize = 96;
/// Thickness of the ground plate drawn under a selected regiment.
const PLATE_HEIGHT: f32 = 0.05;

/// The mark round a chosen regiment of `size` (width, depth): a bracket at
/// each corner and a line along the front, on the ground.
fn regiment_mark(
    pos: Vec2,
    facing: Vec2,
    size: Vec2,
    color: [u8; 4],
    lift: f32,
    out: &mut Vec<BoxInstance>,
) {
    const THICK: f32 = 0.14;
    let side = Vec2::new(-facing.y, facing.x);
    let half = size / 2.0;
    let arm = (size * 0.3).min(Vec2::splat(1.2));
    let mut piece = |x: f32, z: f32, w: f32, d: f32| {
        out.push(BoxInstance {
            pos: (pos + side * x + facing * z).to_array(),
            facing: facing.to_array(),
            size: [w, PLATE_HEIGHT, d],
            color,
            lift,
        });
    };
    for x in [-1.0, 1.0] {
        for z in [-1.0, 1.0] {
            // The front is one whole line, so only the back has arms across.
            if z < 0.0 {
                piece(x * (half.x - arm.x / 2.0), z * half.y, arm.x, THICK);
            }
            let along = half.y - arm.y / 2.0;
            piece(x * (half.x - THICK / 2.0), z * along, THICK, arm.y);
        }
    }
    piece(0.0, half.y, size.x, THICK);
}
/// The command grid's default keys, slot by slot (`gc_ui::keys::Action`).
const GRID_CODES: [KeyCode; gc_ui::hud::GRID_SLOTS] = [
    KeyCode::KeyQ,
    KeyCode::KeyW,
    KeyCode::KeyE,
    KeyCode::KeyR,
    KeyCode::KeyA,
    KeyCode::KeyS,
    KeyCode::KeyD,
    KeyCode::KeyF,
    KeyCode::KeyZ,
    KeyCode::KeyX,
    KeyCode::KeyC,
    KeyCode::KeyV,
];
/// Dashes of the ragged outline round a regiment out of order: length
/// and spacing, in tiles.
const DISORDER_DASH: f32 = 0.55;
const DISORDER_DASH_SPACING: f32 = 0.9;
const DISORDER_GLOW: u8 = 110;
/// The deployment zone's ring: dash length and spacing, tiles.
const ZONE_DASH: f32 = 1.2;
const ZONE_DASH_SPACING: f32 = 2.0;
/// A right-drag shorter than this on the ground is a click.
const MIN_LINE_TILES: f32 = 2.0;
/// A left-drag shorter than this on screen is a click.
const MIN_BOX_PIXELS: f32 = 6.0;
/// Two presses of a control-group key within this time centre the camera.
const DOUBLE_TAP: Duration = Duration::from_millis(350);
/// A right-click this close to an enemy block's edge, in tiles, attacks it.
const ATTACK_PICK_TILES: f32 = 1.5;
/// How long the marker under an attacked regiment shows.
const ATTACK_MARK: Duration = Duration::from_millis(700);
/// How long a just-given order's ghost plate shows, fading as it goes.
const ORDER_MARK: Duration = Duration::from_millis(800);
/// A route ending this near the mark is the order's own.
const ORDER_ROUTED_TILES: f32 = 2.0;
/// Plate colour of an attack-move (the tint of its route too).
const ORDER_HUNT_COLOR: [u8; 3] = [150, 40, 30];
/// How much lighter a queued order's plate is.
const ORDER_QUEUED_LIFT: u8 = 50;
/// Banner over a shaken regiment: wavering (blinking amber), routing (white)
/// or shattered (grey). Height above the ground and size, in tiles.
const BANNER_LIFT: f32 = 1.9;
const BANNER_SIZE: [f32; 3] = [0.12, 0.8, 0.7];
/// The flag over a regiment of yours that no enemy can see
/// (docs/20-ambushes.md): moss green, above the treetops.
const HIDDEN_FLAG: [f32; 3] = [0.9, 0.5, 0.12];
/// The moss of a standard's cloth, duller than the plain flag's: the cloth
/// is far bigger. In grass, with no treetops to clear, it stands this much as
/// high.
const HIDDEN_CLOTH: [u8; 3] = [82, 120, 58];
const HIDDEN_IN_GRASS: f32 = 0.6;
/// A regiment's burning torches (picture only): one warm light over the
/// block, `TORCH_LIGHT_HEIGHT` tiles up, reaching `TORCH_LIGHT_RADIUS` (what
/// the simulation's torchlight reveals is 10 tiles from the block's edge; the
/// light a little less, since the nearest 24 lights share the frame), one
/// more for every `TORCH_LIGHT_SPACING` tiles of a wide front (at most
/// three); and about a quarter of the soldiers hold a flame at
/// `TORCH_HEIGHT` of their height.
const TORCH_LIGHT_HEIGHT: f32 = 1.4;
const TORCH_LIGHT_RADIUS: f32 = 7.0;
const TORCH_LIGHT_STRENGTH: f32 = 0.8;
const TORCH_LIGHT_SPACING: f32 = 9.0;
const TORCH_HEIGHT: f32 = 0.8;
const TORCH_FIRE: [u8; 3] = [255, 160, 70];
/// How bright a Reliquary's reach rings are.
const RELIQUARY_RING_GLOW: u8 = 110;
/// The Brood's glow at night (their Grub lime, `docs/24`): a faint, small
/// light over each Brood regiment that is not burning torches.
const GRUB_LIME: [u8; 3] = [150, 235, 70];
const GRUB_LIGHT_RADIUS: f32 = 4.0;
const GRUB_LIGHT_STRENGTH: f32 = 0.4;

/// Whether a soldier with this `phase` (a stable number in [0, 1)) carries
/// a lit torch: a quarter of them.
fn torch_bearer(phase: f32) -> bool {
    (phase * 64.0) as u32 & 3 == 0
}
const HIDDEN_LIFT: f32 = 3.4;
const HIDDEN_COLOR: [u8; 4] = [95, 150, 70, 120];
/// Fallen soldiers kept on the field at once: they lie there for the whole
/// battle, and only on a field this full does the oldest sink away. A
/// fallen soldier costs 24 bytes in the puppets and 36 to draw, so this is
/// 768 KB and over five times the 6,052 soldiers of the grand battle
/// (`field-8000pt-2v2`), the biggest we run. The renderer's own room for
/// soldiers (65,536) is the real limit on what can be drawn.
const MAX_CORPSES: usize = 32_768;
/// Boxes kept free of the dead for what each frame draws after them.
const BOX_ROOM_AFTER_CORPSES: usize = 16_384;
/// How much bigger than the model a crow of the aftermath is drawn: the model
/// is the dove's size, a crow is bigger.
const CROW_SCALE: f32 = 1.25;

/// A body lying down shows about a third of the height of one standing, so
/// it is drawn this many levels of detail coarser than the living; past the
/// coarsest model, a plain box (10 triangles).
const CORPSE_LOD_BIAS: usize = 1;
/// How much the picture is sharpened in the ride and first person, where
/// ground, bark and cloth are seen a few paces off (`Cinema::sharpen`).
const EYE_LEVEL_SHARPEN: f32 = 0.7;
/// Dots along a selected regiment's route: spacing and size, in tiles.
const ROUTE_DOT_SPACING: f32 = 1.2;
const ROUTE_DOT: [f32; 3] = [0.22, 0.04, 0.22];
const ROUTE_END: [f32; 3] = [0.7, 0.05, 0.7];
const MAX_ROUTE_DOTS: usize = 400;
/// Colour of ground no regiment can cross, when shown (G).
const BLOCKED_COLOR: [u8; 4] = [70, 16, 22, 0];
const BLOCKED_MARK: [f32; 3] = [0.3, 0.04, 0.3];
/// Raised a little so steep ground doesn't hide it.
const BLOCKED_LIFT: f32 = 0.1;
/// How near a building a regiment's centre stands, past half its depth, to
/// be at the wall (the simulation lets its front rank reach about two tiles
/// from it).
const WALL_REACH: f32 = 3.4;
/// How far from the tile they clear workers stand and swing, in tiles.
const CUT_REACH: f32 = 2.4;
/// A building `--siege` puts up: its name, where (from the camera's focus),
/// and its attackers: unit, and how far across and south of it they start.
type SceneBuilding = (&'static str, Vec2, &'static [(&'static str, f32, f32)]);

/// How far off `--siege` looks at its siege.
const SIEGE_SCENE_DISTANCE: f32 = 42.0;
/// How far a ram draws back between its blows, in tiles.
const RAM_DRAW: f32 = 0.5;

/// Blows shown with sparks or wounds in one frame, at most.
const BLOWS_SHOWN: usize = 48;
/// Melee defence from which a soldier's armour rings under a blow.
const ARMOURED_DEFENCE: u8 = 45;

/// Arrows leave the bow and land at about this height above the ground.
const ARROW_HEIGHT: f32 = 0.9;

/// Game speeds the sandbox steps through with - and =, and the normal one.
const SPEEDS: [f32; 6] = [0.1, 0.25, 0.5, 1.0, 2.0, 4.0];
const NORMAL_SPEED: usize = 3;
/// Sides in the sandbox and the drill; Tab cycles through them.
const PLAYERS: u8 = 4;
const TEAM_NAMES: [&str; 4] = ["red", "violet", "cyan", "bone"];
/// How much faster a replay plays the deployment phase.
const DEPLOY_REPLAY_SPEED: u32 = 8;
/// Most ticks run in one frame, so a slow frame can't snowball (4x speed at
/// 30 fps needs about 3).
const MAX_TICKS_PER_FRAME: u32 = 8;
/// Ticks a frame plays while `GC_PLAY_FROM` hurries a match on.
const PLAY_FROM_TICKS_PER_FRAME: u32 = 200;
/// How long a frame may spend simulating when an online match is catching
/// up after a rejoin.
const CATCH_UP_BUDGET: Duration = Duration::from_millis(25);
/// And while it plays the whole match so far, with nothing on screen to do
/// but watch the bar fill: some ten frames a second, the rest of the time
/// spent getting there.
const REJOIN_BUDGET: Duration = Duration::from_millis(90);

const _: () = assert!(gc_data::MAX_MODELS == gc_sim::formation::MAX_MODELS);
// The baked weapon bits and masses mean the same to the simulation.
const _: () = assert!(
    gc_data::WEAPON_REACH == gc_sim::WEAPON_REACH
        && gc_data::WEAPON_SWING_ROOM == gc_sim::WEAPON_SWING_ROOM
        && gc_data::WEAPON_SHIELD == gc_sim::WEAPON_SHIELD
        && gc_data::WEAPON_DISCIPLINE == gc_sim::WEAPON_DISCIPLINE
        && gc_data::MAX_MASS == gc_sim::Mass::Heavy as u8
);
// And so do the tricks, in the order `gc_data` names them.
const _: () = {
    use gc_data::tricks as d;
    use gc_sim::tricks as s;
    let bits = [
        s::TERROR,
        s::DREAD_LIGHT,
        s::RIDE_DOWN,
        s::UNFEELING,
        s::AUDIT,
        s::SCYTHING,
        s::GLINT,
        s::SONIC_BEAM,
        s::ACID,
        s::SPORES,
        s::SCREAMING,
        s::SHATTER,
        s::REPOSSESS,
        s::SWARM,
        s::HIGH_WATCH,
        s::MENDING,
        s::TUNING,
        s::SALVO,
        s::STITCHED,
        s::DEVOUR,
        s::KIAI,
        s::HUNKER,
        s::ROOT,
        s::DIGEST,
        s::INTERMENT,
        s::SONIC_PULSE,
        s::PHASE_CHARGE,
        s::LARVA_SAC,
        s::SCOUT,
        s::STEALTHY,
        s::ANTENNAE,
    ];
    let mut k = 0;
    while k < bits.len() {
        assert!(d::BY_NAME[k].1 == bits[k]);
        k += 1;
    }
    assert!(bits.len() == d::BY_NAME.len() && d::ALL == s::ALL);
    assert!(d::ARMOURED == s::ARMOURED && d::MONSTER == s::MONSTER);
    assert!(d::AIR == s::AIR && d::CRYSTAL == s::CRYSTAL && d::ENGINE == s::ENGINE);
    assert!(d::TALL == s::TALL);
};

/// A road preview: (points, shift, alt, waypoints, the last leg's moves).
type RoadPreview = (usize, bool, bool, Vec<Vec2>, Vec<gc_sim::Command>);

/// Everything that exists once the window and GPU are up.
struct Running {
    window: Arc<Window>,
    renderer: Renderer,
    /// The light the renderer is set to: the look of the match (F9 steps
    /// through them) in the air of the lands, Clarity and the tuning panel.
    atmosphere: atmosphere::Atmosphere,
    /// The picture's screen shake and letterbox bars.
    cinema: cinema::Cinema,
    /// Whether the deployment was still going last frame, to see a battle begin.
    was_deploying: bool,
    /// The camera that finds the fight (F8; starts on for a replay).
    director: director::Director,
    /// How far the camera starts from the ground when `--distance` says.
    start_distance: Option<f32>,
    camera: RtsCamera,
    /// Set while riding with a regiment; that camera is then the one in use.
    ride: Option<Ride>,
    /// Whether the mouse is grabbed for first-person looking (docs/46).
    look_grabbed: bool,
    /// First person with Tab's free mouse and order bar.
    person_free: bool,
    /// What the keys and buttons of first person have asked for.
    steer_in: steer_input::SteerInput,
    /// The Warlord's wheel (hold Q in first person) and its rate limit.
    wheel: army_wheel::Wheel,
    /// Where the first-person eye is while the sim catches up (visual only).
    predict: steer_predict::Predictor,
    /// Wall clock for how long a blow is held.
    person_clock: Instant,
    /// Left, right and middle: whether first person took the press.
    person_down: [bool; 3],
    /// The sim time the eye was last worked out at.
    person_t: Option<f32>,
    /// Where the eye is ahead of the drawn hero (the body goes there when
    /// the view is pulled back).
    person_lead: Vec2,
    /// First person's feel layer, damage markers and death fall.
    fx: take_command::PersonFx,
    heightmap: Arc<Map>,
    /// Which lobby map `heightmap` is; `None` for one opened with `--map`.
    map_key: Option<MapKey>,
    world: World,
    /// Orders the other sides about; None in an empty-field sandbox or a
    /// lobby battle.
    drill: Option<Drill>,
    /// The computer players (lobby AI slots, and sides handed over with I),
    /// except while they are on the match's own `thread`.
    minds: Minds,
    /// What plays the ticks.
    thread: match_thread::MatchThread,
    /// Who plays each side, by party id.
    parties: Vec<Party>,
    /// A lobby Field Battle under way; None in the sandbox and the drill.
    battle: Option<Battle>,
    /// Matches started this run, so each gets its own AI personalities.
    matches: u64,
    /// Commands collected for the next tick (from the drill, the minds and
    /// the human).
    pending: Vec<PlayerCommand>,
    /// Orders from this machine's player, and a new match's deployment.
    human_orders: Vec<PlayerCommand>,
    /// The Execute button was clicked once: a second click before this
    /// moment (in the puppets' seconds) puts the prisoners to death.
    execute_armed: Option<f32>,
    /// A joiner's opening view, waiting for the host's deployment zone: the
    /// way the start faces and the focus it was first given. The host moves a
    /// zone off the start where the ground needs it, and only it knows where.
    zone_look: Option<(Vec2, Vec2)>,
    /// Position and facing at the previous tick, by pool index, for interpolation.
    prev_positions: Vec<Option<(RegimentHandle, Vec2, Vec2)>>,
    /// How far between the last two ticks the last frame drew, 0 to 1.
    /// Picking uses it to aim at what is on screen.
    alpha: f32,
    instances: Vec<BoxInstance>,
    puppets: Puppets,
    /// Whether this match has already logged that a frame left something
    /// out for want of room.
    said_left_out: bool,
    /// Particles collected this frame (dust, sparks, smoke), handed to the
    /// renderer just before it draws.
    effects: effects::Field,
    /// The shapes of the abilities and powers at work.
    spells: spells::Spells,
    /// The split sacs of the Brood's hatchings.
    husks: cocoon::Husks,
    /// What this frame's shots draw behind them in the air.
    wakes: Vec<gc_render::Ribbon>,
    /// The lamps and fires that light the ground at night.
    lights: lights::Lights,
    /// The shimmer over fires and the rings from blasts (High and Ultra).
    haze: haze::Haze,
    /// The living world: trees coming down as land is cleared.
    ambient: ambient::Ambient,
    /// Spent arrows stuck in the ground and the fallen.
    arrows: field::Arrows,
    /// Blows on buildings, shots at them, and buildings coming down.
    siege: siege::Siege,
    /// The breaches and gates lately told, so a run of falling walls is one.
    breaches: siege_ui::Breaches,
    /// This match's holdings' names, once asked for.
    holding_names: std::cell::OnceCell<Vec<String>>,
    /// The Siege's titles, showing and waiting (see [`siege_titles`]).
    titles: siege_titles::Titles,
    /// A Siege's opening flight, while it flies (see [`opening`]).
    opening: Option<opening::Opening>,
    /// Whether matches open with it, and `GC_OPENING_AT`: the second of it
    /// held for a screenshot.
    opens: bool,
    opening_held: Option<f32>,
    /// A mouse button whose press skipped the opening: its release is eaten.
    skip_release: Option<winit::event::MouseButton>,
    /// How far open each gate's door leaves are drawn.
    gate_swings: buildings::GateSwings,
    /// Fallen standards, crows and grime (see [`aftermath`]).
    aftermath: aftermath::Aftermath,
    /// Seconds since the dead were last counted for ruins and the crows'
    /// bodies ([`Running::tend_ruins`]).
    ruin_clock: f32,
    /// How far `--siege` has staged its siege: 0 to place it, 1 to order
    /// the attacks.
    siege_scene: Option<u8>,
    /// How far `--gate-march` has staged its march, and the gate looked at.
    gate_scene: Option<(u8, usize)>,
    /// How far `--wall-scene` has staged its manned wall: 0 to place it,
    /// 1 to send the archers up.
    wall_scene: Option<u8>,
    /// `--bridge-scene`: the step it is at, and where its regiment stands
    /// and marches to, over the bridge (see `stage_bridge_scene`).
    bridge_scene: Option<(u8, [Vec2; 2])>,
    /// How high every bridge's deck is drawn, worked out again only when a
    /// bridge tile is added or lost.
    decks: bridge_span::Decks,
    /// Where each dam tile lies in its dam (see [`dam_kit`]).
    dam_layout: dam_kit::DamLayout,
    /// The rows of the Siege's ramps and how far each is built (see
    /// [`ramp_kit`]), worked out again each frame in sight of a ramp.
    ramp_rows: ramp_kit::RampRows,
    /// The bridge tiles `decks` was worked out for, folded together, and
    /// the dam tiles `dam_layout` was.
    decks_key: (u64, u64),
    /// How the drawn wall, stakes and barricade tiles in sight join their
    /// neighbours (see [`wall_lines`]), each drawing's curve as found, and
    /// what the tiles they were worked out from fold to.
    wall_lines: wall_lines::WallLines,
    wall_anchors: wall_lines::Anchors,
    wall_lines_key: u64,
    /// The moats dug and the banks thrown up (see [`ditch_kit`]).
    ditches: ditch_kit::Ditches,
    /// Soldier models; None if the embedded pack failed to load (boxes then).
    art: Option<Art>,
    /// Which models' art to have read before it is drawn.
    art_ahead: art_ahead::Ahead,
    viewer_entries: Option<viewer::Entries>,
    /// Soldiers have given way to one banner block per regiment (zoomed out).
    commander: bool,
    /// When each regiment last loosed a volley, by pool index.
    volleys: Vec<motion::Volleys>,
    /// The match's regiment types.
    units: UnitTable,
    /// The game's own tables, while a recording is watched or restaged and
    /// `units` and `buildings` are the ones it was played on.
    own_tables: Option<match_setup::OwnTables>,
    /// The regiment types not in play: the Conquest ones in a Field Battle
    /// or the sandbox, the Field Battle ones in Conquest. See
    /// [`Running::use_play`].
    other_units: UnitTable,
    /// Which regiment types are in play, and whether it is Conquest.
    play: Play,
    /// The building types, for Conquest worlds.
    buildings: Arc<buildings::Table>,
    /// The game data as built, which Conquest matches are set up from.
    data: gc_data::GameData<'static>,
    sandbox: Sandbox,
    /// The regiments selected, or the building selected when no regiment is
    /// (Conquest).
    selected: Picked,
    /// Double-clicks, the type in focus, buildings in control groups and the
    /// camera's weight (`hands.rs`).
    hands: hands::Hands,
    /// The idle worker F1 last picked, to go on from there.
    idle_from: Option<u32>,
    /// The formation F last ordered, for which selection and on which tick:
    /// pressing F again soon after cycles on from it, before the orders
    /// have landed.
    formation_pick: Option<(Vec<RegimentHandle>, Formation, u32)>,
    /// The selection's formation as the panel last showed it.
    shown_formation: Option<Option<Formation>>,
    /// The shape a group order arranges the selection in, and your saved ones.
    army_shapes: army_shape::ArmyShapes,
    /// Scratch space for building group orders.
    group: Vec<GroupMember>,
    group_commands: Vec<gc_sim::Command>,
    /// The number the last group order's brigade took (see
    /// [`gc_sim::brigades`]); the next takes the next.
    last_brigade: u16,
    /// Regiments inside a box select, live while dragging.
    boxed: Vec<RegimentHandle>,
    control_groups: [Vec<RegimentHandle>; 10],
    /// The shape each control group locked as an army keeps between
    /// orders, and who holds each place in it
    /// (docs/42-armies-that-march.md, "Standing armies").
    armies: [Option<Army>; 10],
    /// An army's places as the planned group order leaves them, kept when
    /// the order is sent (a drag's preview plans orders never sent).
    army_plan: Option<(usize, Army)>,
    /// The road being drawn with Ctrl+right-drag, as ground points
    /// (docs/42-armies-that-march.md, "Draw the road").
    road: Vec<Vec2>,
    /// The right button went down with Ctrl (Cmd): its drag draws a road,
    /// whether or not Ctrl is still held when it is let go.
    road_on: bool,
    /// The road preview last planned, kept while the road has as many
    /// points and Shift and Alt are as they were: (points, shift, alt,
    /// waypoints, the last leg's moves).
    road_preview: Option<RoadPreview>,
    /// Armies sent in column of march (Alt+right-click), watched until
    /// they deploy (docs/42-armies-that-march.md, "Column of march").
    columns: Vec<column::March>,
    last_group_key: Option<(usize, Instant)>,
    /// When the last right-click order was given, and to whom: a second
    /// one to the same selection soon after runs (see [`Self::run`]).
    last_right: Option<(Instant, Vec<RegimentHandle>)>,
    /// The enemy regiment last ordered attacked, marked on the ground briefly.
    attack_mark: Option<(RegimentHandle, Instant)>,
    /// An attack on a hamlet's garrison that is not Hostile to you, waiting
    /// for its second click: the garrison and when the first click was.
    attack_warn: Option<(RegimentHandle, Instant)>,
    /// The hamlet whose parley panel is open.
    parley: Option<parley::Parley>,
    /// The parley panel and buttons as last built.
    parley_cache: Option<parley::ParleyCache>,
    /// What the Grubfolk have asked of the viewer, and the news they pass
    /// on.
    folk: folk::scene::Word,
    /// The lost caravan, or the hamlet's grain, whose Rob or Keep button is
    /// open.
    rob: Option<site_ui::RobOpen>,
    /// The mercenary company whose card is open.
    company: Option<company_ui::CompanyOpen>,
    /// The names of mercenaries the viewer hired, by regiment, so the news
    /// can name one after it has left.
    hired_names: Vec<(RegimentHandle, String)>,
    /// The hamlets as the viewer last saw them (never the live state under
    /// fog).
    hamlet_memory: hamlet_marks::HamletMemory,
    /// Orders just given, drawn as fading ghost plates from the click on.
    order_marks: Vec<OrderMark>,
    sim_clock: Duration,
    /// Game speed, an index into `SPEEDS`, and whether the game is paused (P).
    speed: usize,
    paused: bool,
    last_frame: Instant,
    started: Instant,
    input: Input,
    stats: Stats,
    memory_timeline: MemoryTimeline,
    /// What `--hidden-frames` measures while the window is hidden.
    hidden_check: Option<HiddenCheck>,
    /// When the next frame is due after one that drew nothing (see
    /// [`SKIPPED_FRAME_PAUSE`]).
    resume_at: Option<Instant>,
    /// When the next frame may start under Settings' frame cap (see
    /// [`Running::next_frame_due`]); `None` when uncapped.
    frame_due: Option<Instant>,
    /// When the match was last looked at: the end of the last frame, or
    /// [`Running::play_unseen`].
    played_at: Instant,
    /// Whether the window was last made fullscreen (it opens windowed).
    fullscreen: bool,
    /// When the screen's refresh rate was last asked for, and the rate
    /// (0 when the OS does not say).
    refresh: Option<(Instant, u32)>,
    /// Whether the dev overlay is showing.
    overlay: bool,
    /// `--gpu-times`: GPU timings are taken all along and printed at exit.
    opts_gpu_times: bool,
    /// `--quality`: the Graphics preset for this run, whatever is saved.
    quality_override: Option<gc_ui::settings::GraphicsPreset>,
    /// The world's resolution as the graphics preset picks it; `None` when
    /// `--world-scale` or `--gpu-times` fixed it.
    auto_resolution: Option<resolution::AutoResolution>,
    /// High and Ultra's frame-time governor (`resolution::Governor`), the
    /// preset it last governed (a new preset starts afresh), and whether
    /// `--no-governor` turned it off.
    governor: resolution::Governor,
    governed_preset: Option<gc_ui::settings::GraphicsPreset>,
    no_governor: bool,
    /// What the GPU allows (`resolution::Capabilities`), and the status last
    /// told to the Settings screen, by what it was made from.
    caps: resolution::Capabilities,
    graphics_told: Option<(gc_ui::settings::GraphicsPreset, u8, bool, bool)>,
    /// Whether the AI lens is showing (L).
    lens: bool,
    /// Marks over ground no regiment can cross, and whether to show them (G).
    blocked_marks: Vec<BoxInstance>,
    /// The occluders of the renderer's contact field, kept between fills.
    occluders: Vec<gc_render::Occluder>,
    show_blocked: bool,
    /// The map's trees and tall grass.
    scenery: scenery::Scenery,
    /// Where the scenery pack's models are, by name.
    scenery_models: scenery::SceneryModels,
    /// The models on show instead of a match, with `--showroom`.
    showroom: Option<showroom::Showroom>,
    /// The unit viewer, over the main menu, while it is open.
    viewer: Option<viewer::Viewer>,
    /// Wheel movement over the viewer's panels not yet worth a whole row.
    viewer_scroll: f32,
    /// The Guide (every building and troop), over the menu or the battle.
    guide: Option<gc_ui::guide::Guide>,
    /// Wheel movement over the Guide not yet worth a whole row.
    guide_scroll: f32,
    /// What this match was like, watched tick by tick (stage 5 of
    /// docs/47-the-reach-lives.md); the post-game screen reads it.
    chronicle: gc_match::chronicle::Chronicle,
    /// The post-game screen, over the battle, while it is open.
    post_game: Option<gc_ui::post_game::PostGameScreen>,
    /// The war scroll over the field, while it hangs there.
    war_scroll: Option<Box<war_scroll::WarScroll>>,
    /// Where each battle row's Watch goes, as of when the screen opened.
    post_game_targets: Vec<gc_match::chronicle::Battle>,
    /// When the screen is to open by itself (a decided match, a replay's
    /// end).
    post_game_due: Option<Instant>,
    /// The lobby's setup of the Siege being played, before its sides were
    /// laid out (Play both sides starts round 2 from it).
    siege_start: Option<MatchStart>,
    /// The screen has opened by itself for this match.
    post_game_auto: bool,
    /// Wheel fractions not yet a whole quarter turn of a building.
    turn_scroll: f32,
    /// Each building's tips, for the HUD's tips card.
    tip_book: guide_data::TipBook,
    /// Each building's blurb, for its line on the build menu.
    blurb_book: guide_data::BlurbBook,
    /// Sandbox: draw regiments hidden from the side you command too (Shift+V).
    reveal_all: bool,
    /// The fog of war on the ground, when the match has it.
    fog: fog::FogView,
    /// The creep camps as the viewer last saw them (never the live state
    /// under fog).
    camp_memory: camp_marks::CampMemory,
    /// Which frontier sites the viewer last saw settled, by site number.
    settled_sites: Vec<bool>,
    /// The rivers' names, and what the viewer has been told of them.
    river_watch: river_watch::RiverWatch,
    /// The rivers' water drawn as high as it stands.
    river_picture: river_watch::RiverPicture,
    land: land::LandView,
    yards: draw_life::Yards,
    /// Turned earth and worn tracks on the ground.
    scars: scars::ScarView,
    /// Where regiments have gone, for a scout to read.
    tracks: tracks::Tracks,
    /// The buildings the viewer is shown, those out of sight as last seen.
    known: known::Known,
    /// Where the enemies out of sight were last seen.
    last_seen: last_seen::LastSeen,
    /// Data hash and size, for the overlay.
    data_label: String,
    seed: u64,
    capacities: Capacities,
    /// Menus: the screens, the immediate-mode UI they draw with, and the
    /// mouse and keys collected since the last frame.
    menu: Menu<gc_net::Shared>,
    /// Looks for a newer build and installs it (the main menu's Update).
    updater: updater::Updater,
    ui: Ui,
    ui_input: UiInput,
    ui_quads: Vec<UiQuad>,
    /// The in-battle bar: minimap and army tray.
    hud: hud::HudState,
    menu_open: bool,
    /// The match being made, with the loading screen up in the menu's place.
    loading: Option<making::Loading>,
    /// The unfinished match the main menu offers to go on with.
    shelf: unfinished::Shelf,
    /// Whether a match has started (the sim is frozen until then).
    match_started: bool,
    /// The music theme of the side being played, and whose it is: worked out
    /// once per match and side ([`App::match_theme`]), not every frame.
    theme_of_side: Option<(PlayerId, u8)>,
    /// A match over the network, whose turns come from the host.
    online: Option<online::Online>,
    /// The match's chat and pings.
    talk: talk::Talk,
    /// The battle being recorded, or the replay being watched.
    recording: Option<Recording>,
    watching: Option<Watching>,
    /// `GC_PLAY_FROM` (seconds, a dev knob like `GC_WATCH_FROM`): play a
    /// live match's first ticks up to this one as fast as the game can, then
    /// turn the director camera on, to measure a match's busy middle (or,
    /// with `GC_HOLD_CAMERA` set, leave the camera where it is, to measure
    /// a still view of it; a replay's too).
    play_from: Option<u32>,
    hold_camera: bool,
    /// `GC_STILL_AT` (a frame number, a dev knob): hold that frame on screen
    /// for a few seconds, so a script can grab the same frame from two runs
    /// to compare them; and run the picture's clock (the wind, the water,
    /// the film grain) by frames, a 30th of a second each, so the two match.
    still_at: Option<u64>,
    /// `GC_FELL_AT` (a frame number, a dev knob): at that frame fell every
    /// tree and bush within 12 tiles of the camera's focus, as a clearing
    /// would, to see the contact field take their shade away.
    fell_at: Option<u64>,
    /// The news line's word on the weather and nearby fires.
    sky_news: sky_news::SkyNews,
    /// The First Harvest tutorial and the contextual hints.
    coach: coach::Coach,
    /// The tick the news last told of debris striking our troops.
    debris_told: Option<u32>,
    /// The tick the news last told of debris jamming on our bridges.
    jam_told: Option<u32>,
    /// The tick the news last told of the river ice breaking under troops.
    ice_told: Option<u32>,
    /// The game data's short hash, for replays.
    data_hash: u64,
    quit: bool,
    /// None with `--no-audio` or when there is no sound output.
    sounds: Option<sounds::Sounds>,
    /// The replay list being read on another thread, until it arrives.
    replay_list: Option<replays::Listing>,
    /// Makes the pictures of maps the menus show, off the frame loop.
    map_previews: map_preview::MapPreviews,
}

/// Riding with one regiment: which one, and the close camera following it.
struct Ride {
    regiment: RegimentHandle,
    camera: FollowCamera,
}

/// `angle` radians as a look's i8, where 127 is `full`.
fn look_angle(angle: f32, full: f32) -> i8 {
    (angle / full * 127.0).round().clamp(-127.0, 127.0) as i8
}

impl Sandbox {
    fn new(placing: bool) -> Sandbox {
        Sandbox {
            side: HUMAN,
            placing,
            unit: 0,
            building_tool: false,
            building_turn: 0,
            building: 0,
            page: SandboxPage::Panel,
            row: 0,
            dirty: true,
        }
    }
}

/// What a formation does, in a line for the panel.
fn formation_hint(f: Formation) -> String {
    match f {
        Formation::Line => "each regiment's own spacing".into(),
        Formation::Tight => format!(
            "closer ranks hold better (+{TIGHT_DEFENCE} defence) but arrows find more marks; big swings are cramped"
        ),
        Formation::Loose => format!(
            "fewer arrows hit, but gaps cost {LOOSE_DEFENCE} defence (not for big swings); spears and shields lose their support"
        ),
        Formation::ShieldWall => {
            "arrows from the front mostly glance off; half pace, no charging, no help on the flanks"
                .into()
        }
        Formation::Column => format!(
            "{COLUMN_FILES} wide, a quarter faster on the march and through gates; no charging, {COLUMN_DEFENCE} less defence if caught"
        ),
        Formation::Wedge => format!(
            "{WEDGE_RANKS} deep: charges hit half again as hard and plough deeper; {WEDGE_DEFENCE} less defence in a standing fight"
        ),
    }
}

/// What the puppets are told of regiment `r`, drawn at `pos` facing
/// `facing` with `under_trees` of its block's points in the woods.
fn block_of(
    r: &gc_sim::RegimentView,
    stats: &UnitStats,
    pos: Vec2,
    facing: Vec2,
    under_trees: i32,
    stance: Stance,
) -> Block {
    let (file_spacing, rank_spacing) = stats.spacing(r.formation);
    Block {
        handle: r.handle,
        unit: r.unit,
        centre: pos,
        facing,
        files: r.files,
        models: r.models,
        file_spacing: fx_to_f32(file_spacing),
        rank_spacing: fx_to_f32(r.rank_spacing(rank_spacing)),
        speed: fx_to_f32(stats.speed),
        engaged: r.engaged,
        routing: r.morale.broken(),
        running: r.running,
        disorder: f32::from(r.disorder) / f32::from(gc_sim::combat::DISORDER_TICKS),
        wooded: under_trees as f32 / gc_sim::terrain::BLOCK_POINTS as f32,
        charge: r.charge,
        ploughed: (f32::from(r.ploughed) / puppets::DENT_EASE_TICKS).min(1.0),
        ploughed_by: r.ploughed_by,
        general: r.general,
        fighter: fighter_of(stats, r),
        stance,
    }
}

/// How a regiment's soldiers fight, for choosing what their blows do on
/// screen: the simulation's numbers for its unit and state.
fn fighter_of(stats: &UnitStats, r: &gc_sim::RegimentView) -> Fighter {
    Fighter {
        attack: i32::from(stats.melee_attack),
        defence: stats.melee_defence_in(r.formation, true, r.still),
        flank_defence: stats.melee_defence_in(r.formation, false, r.still),
        sharpness: (gc_sim::combat::heart_percent(r.morale)
            * stats.weapon_room_percent(r.formation)
            / 100) as u32,
        shield: stats.shield,
        mass: stats.mass,
        heavy_blade: stats.swing_room,
        reach: stats.reach,
    }
}

/// One of the two strikes, so neighbours swing out of step.
fn swing(first: bool) -> Action {
    if first {
        Action::Attack
    } else {
        Action::Attack2
    }
}

/// Regiment `by` as the siege draws its blow on a building; `seen` says
/// whether the viewer can see it, `ground` the height of the ground at a
/// point.
fn attacker_of(
    world: &World,
    units: &UnitTable,
    by: RegimentHandle,
    seen: bool,
    ground: impl Fn(Vec2) -> f32,
) -> Option<siege::Attacker> {
    let r = world.regiments.get(by)?;
    let stats = units.stats.get(usize::from(r.unit))?;
    let breaker = units.breakers.get(usize::from(r.unit)).copied();
    let (frontage, _) = stats.block_size_in(r.formation, r.files, r.models);
    let at = from_fx_vec(r.position);
    Some(siege::Attacker {
        handle: by,
        at,
        ground: ground(at),
        kind: siege::Kind::of(stats.range.raw() > 0, breaker.unwrap_or_default()),
        missile: units.missile(usize::from(r.unit)),
        frontage: fx_to_f32(frontage),
        seen,
    })
}

/// How near its foe, in tiles, a regiment on the attack levels its weapons
/// for the charge.
const CHARGE_SIGHT: f32 = 9.0;

/// How regiment `r`'s state shows on its men.
fn stance_of(world: &World, r: &gc_sim::RegimentView, stats: &UnitStats) -> Stance {
    if r.morale.broken() {
        return Stance::None;
    }
    if r.braced {
        return Stance::Braced;
    }
    if r.formation == Formation::ShieldWall {
        return Stance::Guarded;
    }
    let may_charge = r.moving
        && !r.engaged
        && !r.falling_back
        && stats.range.raw() == 0
        && stats.charge_bonus > 0
        && r.formation.can_charge();
    let closing = may_charge
        && (world.regiments.foe_of(r.handle))
            .and_then(|h| world.regiments.position(h))
            .is_some_and(|foe| {
                let way = from_fx_vec(foe) - from_fx_vec(r.position);
                way.length() <= CHARGE_SIGHT
                    && way.normalize_or_zero().dot(convert::angle_vec(r.facing)) > 0.7
            });
    if closing {
        Stance::Charging
    } else {
        Stance::None
    }
}

/// What the sandbox tools are doing.
struct Sandbox {
    /// The side you select and order (Tab).
    side: PlayerId,
    /// Left-click places regiments of `unit` instead of selecting (B).
    placing: bool,
    /// The type placed and tuned ([ and ]).
    unit: UnitId,
    /// Left-click places buildings of `building` instead of selecting (K);
    /// [ and ] then choose the building.
    building_tool: bool,
    /// Quarter turns clockwise the building being placed is turned (kept
    /// from one placing to the next).
    building_turn: u8,
    building: BuildingId,
    /// What the panel shows: its own text, the stats panel (T) or the
    /// credits (C).
    page: SandboxPage,
    /// The row chosen on the stats panel, kept from one opening to the next.
    row: usize,
    /// The panel needs redrawing.
    dirty: bool,
}

/// The page the sandbox panel is on. Only the stats page takes the arrow
/// keys; the credits take the place of the panel's text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SandboxPage {
    Panel,
    Tuning,
    /// The credits, on this page of them.
    Credits(usize),
}

impl SandboxPage {
    /// Go to page `to`, or back to the panel's own text if it is on already.
    fn toggle(&mut self, to: SandboxPage) {
        *self = if *self == to { SandboxPage::Panel } else { to };
    }

    /// Open the credits, turn to their next page, or close them after the
    /// last.
    fn turn_credits(&mut self) {
        *self = match *self {
            SandboxPage::Credits(k) if k + 1 >= credits::pages().len() => SandboxPage::Panel,
            SandboxPage::Credits(k) => SandboxPage::Credits(k + 1),
            _ => SandboxPage::Credits(0),
        };
    }
}

/// The sandbox's and the drill's four sides, named by colour.
fn sandbox_parties() -> Vec<Party> {
    (0..PLAYERS as usize)
        .map(|p| Party {
            name: TEAM_NAMES[p].to_string(),
            color: TEAM_COLORS[p],
            faction: None,
        })
        .collect()
}

/// A side's colour (a side past the party list borrows a team colour).
fn color_of(parties: &[Party], owner: PlayerId) -> [u8; 3] {
    // The creeps and the Grubfolk are nobody's side: their own colours,
    // whatever the party list holds past the players.
    if let Some(neutral) = camp_marks::neutral_color(owner) {
        return neutral;
    }
    parties
        .get(owner as usize)
        .map_or(TEAM_COLORS[owner as usize % TEAM_COLORS.len()], |p| p.color)
}

/// Radians per second the view turns while `,` or `.` is held.
const KEY_TURN_RATE: f32 = 1.0;

/// An order the player has just given: where, and how it is to be drawn
/// for the first moments.
struct OrderMark {
    regiment: RegimentHandle,
    at: Instant,
    target: Vec2,
    facing: Vec2,
    /// Block width and depth, tiles.
    size: [f32; 2],
    color: [u8; 3],
    /// Shift-queued: no straight line from the regiment, it has a route.
    queued: bool,
}

#[derive(Default)]
struct Input {
    cursor: Option<PhysicalPosition<f64>>,
    focused: bool,
    alt: bool,
    shift: bool,
    /// Ctrl, or Cmd on a Mac.
    command: bool,
    /// Ctrl and Cmd together (the Mac's fullscreen chord with F).
    ctrl_cmd: bool,
    /// The click that refocused the window is not first person's.
    refocus: take_command::RefocusGuard,
    arrows: [bool; 4], // up, down, left, right
    /// `,` turns the view left, `.` right.
    turn: [bool; 2],
    /// Where a left-drag (box select) started.
    left_down: Option<PhysicalPosition<f64>>,
    /// The left button went down with Alt: its release is the ping's
    /// (or nothing's), never a click on the field.
    alt_left: bool,
    /// The ground where a left-drag after the Clear button started.
    clear_from: Option<Vec2>,
    /// Where a right-drag (line order) started: the cursor and the ground under it.
    right_down: Option<(PhysicalPosition<f64>, Vec2)>,
    middle_down: Option<PhysicalPosition<f64>>,
    middle_dragged: bool,
}

struct Stats {
    frames: u64,
    window_frames: u32,
    window_start: Instant,
    /// Longest gap between frames in the current window.
    frame_max: Duration,
    tick_time: Duration,
    tick_max: Duration,
    ticks: u32,
    /// Time frames spent on ticks in this window: playing them, or waiting
    /// for the match's thread.
    tick_waited: Duration,
    /// Time the computer players spent thinking in this window.
    ai_time: Duration,
    /// The processor's time by part of the frame, for `--gpu-times`.
    clock: frame_clock::FrameClock,
}

impl Running {
    /// `--hidden-frames`: draw nothing from now to the last frame, as for a
    /// hidden window. [`Running::print_hidden_window_check`] then tells
    /// `scripts/smoke-run.py` how much the process grew meanwhile (it fails
    /// on growth) and how long it took (it fails if the frames didn't pause).
    fn hide_window_for_check(&mut self) {
        self.renderer.pretend_hidden(true);
        self.renderer.wait_idle();
        self.memory_timeline.mark("window hidden");
        self.hidden_check = Some(HiddenCheck {
            since: Instant::now(),
            from: self.stats.frames,
            before: gc_platform::memory::process_memory().current,
            halfway: None,
        });
    }

    /// Follow Settings' Fullscreen when it changes: borderless over the
    /// whole screen (its own space on a Mac), where the system can show the
    /// game's frames without composing them with the desktop, which saves
    /// the GPU a copy of every frame.
    fn apply_fullscreen(&mut self) {
        let want = self.menu.settings().fullscreen;
        if self.fullscreen != want {
            self.fullscreen = want;
            self.window
                .set_fullscreen(want.then_some(winit::window::Fullscreen::Borderless(None)));
        }
    }

    /// The frames a second the game draws at: `(rate, held)`, where `held`
    /// says V-sync on a screen no faster than Settings' frame cap already
    /// holds the frames to the screen's rate. The rate is 0 when neither a
    /// cap nor V-sync limits it.
    fn frame_rate(&self) -> (u32, bool) {
        let settings = self.menu.settings();
        let cap = u32::from(settings.frame_cap);
        let refresh = self.refresh.map_or(0, |(_, hz)| hz);
        if settings.vsync && refresh > 0 && (cap == 0 || refresh <= cap + 1) {
            (refresh, true)
        } else {
            (cap, false)
        }
    }

    /// When the frame after one starting `now` may start, under Settings'
    /// frame cap (30, 60 or 120 a second, or none): a frame drawn faster than
    /// the cap only heats the GPU. `None` when uncapped, or when V-sync
    /// already holds the frames (see `frame_rate`). Each frame is due a whole
    /// period after the last was, so oversleeping does not drift the rate
    /// down; a frame later than that starts the count again from now.
    fn next_frame_due(&self, now: Instant) -> Option<Instant> {
        let (cap, held) = self.frame_rate();
        // (A film's clock runs ahead of the wall's: it would wait for it.)
        if cap == 0 || held || self.opts_gpu_times || dev_views::filming() {
            return None;
        }
        let period = Duration::from_secs(1) / cap;
        Some(match self.frame_due {
            Some(due) if now < due + period => due + period,
            _ => now + period,
        })
    }

    /// The time each frame has to be drawn in, in milliseconds (a 60th of
    /// a second where nothing limits the rate).
    fn frame_budget_ms(&self) -> f32 {
        let (rate, _) = self.frame_rate();
        1000.0 / if rate == 0 { 60.0 } else { rate as f32 }
    }

    /// The Graphics preset this run draws at: the saved one, or `--quality`.
    fn preset(&self) -> gc_ui::settings::GraphicsPreset {
        self.quality_override
            .unwrap_or(self.menu.settings().graphics)
    }

    /// What to draw of it now: the preset's share less what the governor has
    /// shed, and Clarity.
    fn quality(&self) -> gc_render::Quality {
        gc_render::Quality {
            clarity: self.menu.settings().clarity,
            ..resolution::drawn(self.preset(), self.governor.level())
        }
    }

    /// Every half second, set the world's resolution (Balanced and Battery)
    /// or what is shed (High and Ultra) from the GPU's time for the frames
    /// since (see `resolution`), unless `--world-scale` or `--gpu-times`
    /// fixed it. The GPU is timed only while something reads the times: this,
    /// the dev overlay or `--gpu-times`.
    fn choose_resolution(&mut self) {
        let preset = self.preset();
        let aim = resolution::aim(preset);
        let shown = self.overlay || self.opts_gpu_times;
        let auto = self.auto_resolution.is_some() && aim.is_some();
        let govern = self.auto_resolution.is_some()
            && !self.no_governor
            && resolution::ladder_len(preset) > 0;
        self.renderer.set_gpu_timing(shown || auto || govern, shown);
        if self.governed_preset != Some(preset) {
            self.governed_preset = Some(preset);
            self.governor.start_over();
        }
        let budget = self.frame_budget_ms();
        let Some(auto_resolution) = &mut self.auto_resolution else {
            return;
        };
        if aim.is_none() {
            // High and Ultra: full resolution, at once; the governor sheds
            // looks instead, once a window of frames has been timed.
            let scale = auto_resolution.update(0.0, 0.0, None);
            self.renderer.set_world_scale(scale);
            if govern && preset == gc_ui::settings::GraphicsPreset::Ultra {
                self.renderer.make_ready_for(gc_render::Tier::High);
            }
            if govern
                && self.renderer.gpu_frames() >= resolution::WINDOW_FRAMES
                && let Some(times) = self.renderer.gpu_times()
            {
                let before = self.governor.level();
                let level = self.governor.update(times.total, budget, preset);
                if level != before {
                    logln!(
                        "grubcraft: {} of the looks eased off ({} before): the GPU takes {:.1} ms a frame, and has {budget:.1}",
                        level,
                        before,
                        times.total
                    );
                }
                self.renderer.reset_gpu_times();
            }
            return;
        }
        if self.renderer.gpu_frames() < resolution::WINDOW_FRAMES {
            return;
        }
        let Some(times) = self.renderer.gpu_times() else {
            return;
        };
        let scale = auto_resolution.update(times.total, budget, aim);
        self.renderer.set_world_scale(scale);
        self.renderer.reset_gpu_times();
    }

    /// Tell the Settings screen whether Ultra is offered and what the
    /// governor has switched off, when either has changed.
    fn tell_graphics_status(&mut self) {
        let preset = self.preset();
        let level = self.governor.level();
        let stays = self.governor.stays_off(preset);
        let key = (preset, level, self.caps.offers_ultra(), stays);
        if self.graphics_told == Some(key) {
            return;
        }
        self.graphics_told = Some(key);
        self.menu
            .set_graphics_status(gc_ui::settings::GraphicsStatus {
                realistic: gc_render::Renderer::realistic(),
                ultra_offered: key.2,
                held: self
                    .governor
                    .held(preset)
                    .map(|h| resolution::held_line(preset, h, stays)),
            });
    }

    /// `--gpu-times`: each pass's average GPU time, at exit.
    fn print_gpu_times(&self) {
        let info = self.renderer.adapter_info();
        match self.renderer.gpu_times() {
            Some(t) => {
                let rs = self.renderer.stats();
                let (width, height) = self.renderer.world_size();
                println!(
                    "gpu times on {} via {:?}, world {}x{}: {} draw calls, {} soldiers, {} scenery, {}k triangles",
                    info.name,
                    info.backend,
                    width,
                    height,
                    rs.draw_calls,
                    rs.soldiers_drawn,
                    rs.scenery_drawn,
                    rs.triangles / 1000
                );
                for line in t.lines() {
                    println!("{line}");
                }
                println!(
                    "figures, last frame: {} vertices posed, {} drawn, {} KB of instance data; \
                     {} drawn from {} kept meshes ({} KB)",
                    rs.posed_vertices,
                    rs.figure_vertices,
                    rs.figure_bytes / 1024,
                    rs.kept_figures,
                    rs.kept_meshes,
                    rs.kept_bytes / 1024
                );
            }
            None => println!("gpu times: this GPU cannot time passes"),
        }
        self.stats.clock.print();
    }

    fn print_hidden_window_check(&self) {
        let Some(check) = &self.hidden_check else {
            return;
        };
        self.renderer.wait_idle();
        let after = gc_platform::memory::process_memory().current;
        let figure =
            |bytes: Option<u64>| bytes.map_or("?".into(), |b| format!("{:.1}", mb(b as usize)));
        println!(
            "hidden window: {} frames in {:.1} s, process {} MB before, {} MB halfway, {} MB after",
            self.stats.frames - check.from,
            check.since.elapsed().as_secs_f32(),
            figure(check.before),
            figure(check.halfway),
            figure(after)
        );
    }

    fn ui_sound(&self, sound: sounds::UiSound) {
        if let Some(s) = &self.sounds {
            s.ui(sound);
        }
    }

    /// The selected regiment answers in its faction's voice: "yes?" when it
    /// was just selected, "on it" when it was just ordered. Only the
    /// player's own regiments speak (not a replay's, nor a regiment of
    /// someone else's that is merely picked to look at), and the sound
    /// limits itself to one line at a time.
    fn voice_line(&mut self, line: VoiceLine) {
        if self.watching.is_some() {
            return;
        }
        let side = self.sandbox.side;
        let regiment = self
            .selected
            .regiments()
            .iter()
            .filter_map(|&h| self.world.regiments.get(h))
            .find(|r| r.owner == side);
        let faction = regiment.and_then(|r| self.units.factions.get(usize::from(r.unit)).copied());
        if let (Some(faction), Some(sounds)) = (faction, &mut self.sounds) {
            sounds.acknowledge(line, faction);
        }
    }

    /// How fast the match runs against the clock on the wall.
    fn pace(&self) -> f32 {
        SPEEDS[self.speed] * self.film_pace()
    }

    fn frame(&mut self) {
        profile::zone!("frame");
        let frame_from = Instant::now();
        gc_ui::keys::show(&self.menu.settings().keys);
        // A film (`GC_FILM`, screen.rs in gc_render) is drawn slower than it
        // plays: each frame is a thirtieth (or so) of a second of the match.
        // (An online match keeps to the real clock, which paces its turns.)
        let now = if dev_views::filming() && self.online.is_none() {
            self.last_frame + Duration::from_secs(1) / dev_views::film_rate()
        } else {
            Instant::now()
        };
        let gap = now - self.last_frame;
        if self.stats.frames > 0 {
            self.stats.frame_max = self.stats.frame_max.max(gap);
        }
        let dt = gap.min(Duration::from_millis(250));
        self.last_frame = now;
        if let Some(sounds) = &mut self.sounds {
            sounds.tick_clock(gap);
        }
        // The screen's refresh rate, asked of the OS once a second (it is a
        // display mode query on a Mac), for the frame cap and the budget.
        if self
            .refresh
            .is_none_or(|(at, _)| now.duration_since(at) >= Duration::from_secs(1))
        {
            let hz = (self.window.current_monitor())
                .and_then(|m| m.refresh_rate_millihertz())
                .map_or(0, |mhz| mhz.div_ceil(1000));
            self.refresh = Some((now, hz));
        }
        self.frame_due = self.next_frame_due(now);
        let vsync = self.menu.settings().vsync;
        self.renderer.set_vsync(vsync);
        self.apply_fullscreen();
        self.update_camera(dt.as_secs_f32());
        self.stage_siege();
        self.stage_gate_march();
        self.stage_wall_scene();
        self.stage_bridge_scene();

        // Fixed-rate simulation; render interpolates between the last two
        // ticks. Pause and slow motion scale game time, not the camera.
        let game_dt = if self.paused {
            Duration::ZERO
        } else {
            dt.mul_f32(self.pace())
        };
        self.poll_loading();
        let ticks_from = Instant::now();
        self.play_match(now, game_dt);
        let ticks_took = ticks_from.elapsed();
        self.read_art_ahead();
        self.look_at_buildings();
        self.look_at_own_zone();
        self.update_post_game();
        // (While the war scroll is painted, the rest of the frame draws the
        // past instead of the match: `leave_stage` puts it back.)
        let real_dt = dt;
        let (dt, game_dt) = self.enter_stage(dt, game_dt);
        let alpha = self.alpha;
        // Riding with a regiment: its camera follows where it is drawn now.
        self.update_ride(dt.as_secs_f32());
        self.sync_look_grab();
        self.dev_view();
        let camera = self.active_camera();
        let (view_proj, eye, forward) = (camera.view_proj(), camera.eye(), camera.forward());
        let (scene_focus, scene_distance) = camera.scenery_view();
        let lens_zoom = camera.zoom_distance();
        let pixel_scale = camera.pixel_scale(self.window.inner_size().height as f32);
        // A low camera sees a long strip of ground: spend the shadow map's
        // texels on what is near it.
        self.renderer.set_shadow_range(
            (self.ride.is_some() || self.opening.is_some()).then_some(camera::RIDE_SHADOW_RANGE),
        );

        self.instances.clear();
        self.boxed.clear();
        if let Some(rect) = self.selection_box() {
            self.regiments_in_box(rect);
        }
        if self.drawing_road() {
            self.record_road();
        }
        if self.road_drawn() {
            self.push_road_preview();
        } else if let Some(order) = self.drag_order() {
            self.plan_order(order);
            self.push_order_preview();
        }
        self.push_order_marks();
        // The unit viewer shows one model on a bare field: none of the
        // battlefield is drawn behind it, nor behind the loading screen.
        let viewing = self.viewer.is_some() || self.loading.is_some();
        if !viewing {
            self.settle_wall_lines();
            self.settle_ditches();
            self.push_placement_ghost();
            self.push_building_ghost();
            self.push_wall_ghost();
            self.push_plan_ghosts();
            self.push_clearing_marks();
            self.push_power_aim();
            self.push_rumour_aim();
            self.siege.set_density(self.preset().effects_density());
            // Behind the menu its time stands still, as the particles' do.
            let siege_dt = if self.menu_open && self.online.is_none() {
                0.0
            } else {
                game_dt.as_secs_f32()
            };
            let standing = standing!(self);
            (self.siege).advance(siege_dt, |p| standing.base(p));
            self.settle_decks();
            self.note_building_looks();
            self.push_buildings();
        }
        self.puppets.advance(game_dt.as_secs_f32());
        let world = &self.world;
        self.puppets.pair(|a, b| world.hostile(a, b));
        // The simulation's time, in ticks, interpolated as the regiments are.
        let now = world.tick_count() as f32 - 1.0 + alpha;
        self.puppets.champions(world.challenge(), now);
        self.puppets.generals(world.generals(), now);
        let marked = self
            .attack_mark
            .filter(|(_, at)| at.elapsed() < ATTACK_MARK)
            .map(|(h, _)| h);
        // A selected tower's chosen target stays marked while it holds.
        let tower_target = self.picked_structure().and_then(|h| self.tower_focus(h));
        let cull = self.renderer.cull(view_proj, &self.sure_islands());
        let counts_as = pixel_scale * self.quality().spend.detail();
        if let Some(art) = &mut self.art {
            art.begin(eye, forward, counts_as, cull);
            self.renderer
                .set_contact_reach(art::contact_reach(art.man_height, counts_as));
        }
        if !viewing {
            self.push_building_models();
            self.push_landmarks();
            self.push_graves();
            self.push_sprung();
            self.push_crows();
            self.push_creatures();
        }
        self.mark_shooting();
        if viewing {
            self.renderer.set_scenery_frame(&[], &[]);
        } else {
            self.push_scenery(scene_focus, scene_distance, &cull);
        }
        let viewer = self.sandbox.side;
        if let Some(zone) = self.world.deploy_zone(viewer).filter(|_| !viewing) {
            Self::push_zone_ring(
                &mut self.instances,
                from_fx_vec(zone.center),
                fx_to_f32(zone.radius),
            );
        }
        if !viewing {
            self.push_camp_marks();
            self.push_hamlet_marks();
            self.push_last_seen();
            self.push_site_marks();
            self.push_plea_mark();
            self.push_titan_marks();
            self.push_standard_marks();
            self.push_siege_marks();
            self.push_council_marks();
        }
        // Flags and banners grow as the Commander View pulls back, so they
        // stay readable.
        let zoom = self.banner_zoom();
        let ridden = self.ride.as_ref().map(|ride| ride.regiment);
        // The hero the view is with, and only if it is at his own eye: then
        // his body is drawn round it (see `person_body`).
        let held = self.embodied();
        let third = (self.ride.as_ref()).is_some_and(|r| r.camera.is_third_person());
        let embodied = held.filter(|_| !third);
        let own = embodied.and_then(|h| self.own_body(h));
        let haste_glow = self.haste_glow();
        // From the hero's eye, soldiers of friends within a step of it are
        // not drawn (docs/46, 4.6): one shoved through the hero would fill
        // the view.
        let near_eye = embodied.and(self.take_eye());
        // Soldiers stand only where a regiment of theirs could walk (an
        // open gate is ground to them; a shut one is wall), and in plain
        // walking line of their block's centre: not up a cliff face onto
        // the plateau beside a column marching under it, nor down into the
        // ravine below, nor behind a wall the block stands beside.
        let nav = self.world.nav();
        let firm = |owner, centre: Vec2, extent: f32| firm_ground(nav, owner, centre, extent);
        // Soldiers on a finished bridge stand on its deck, as high as it is
        // drawn there. Most maps have none, and then this is one test of
        // an empty list.
        let world = &self.world;
        let terrain = world.terrain();
        let (decks, hm) = (&self.decks, &self.heightmap);
        let (dams, ditches) = (&self.dam_layout, &self.ditches);
        let standing = standing!(self);
        let wet = |p: Vec2| hm.water_at(p.x, p.y) > hm.height_at(p.x, p.y) && !standing.on_ice(p);
        let deck = |p: Vec2| {
            if !terrain.on_deck(fx_vec(p)) {
                // On an earth bank, down in a ditch, on a frozen river or
                // in a low one: all meet the ground beside them.
                let lift = standing.lift(p);
                return puppets::Stand {
                    lift,
                    joined: lift != 0.0,
                    ..puppets::Stand::ground(p)
                };
            }
            // A dam's walkway stands on the river line plane the dam is
            // drawn on (the surface), not the deck height of a bridge.
            if dams.has_at(p) {
                return puppets::Stand {
                    lift: dam_kit::DAM_TOP + standing.plane_lift(p),
                    ..puppets::Stand::ground(p)
                };
            }
            match decks.footing(p, || wet(p)) {
                Some((at, top)) => puppets::Stand {
                    at,
                    lift: top - standing.base(at),
                    joined: true,
                },
                None => puppets::Stand::ground(p),
            }
        };
        // Footsteps and wear follow the effects clock: none behind the menu
        // or while it stands still.
        let fx_dt = if self.menu_open && self.online.is_none() {
            0.0
        } else {
            game_dt.as_secs_f32() * self.effects.time_scale()
        };
        let marked_out = !self.on_stage() && !dev_views::bare();
        for r in self.world.regiments.iter().take_while(|_| !viewing) {
            // Enemies hidden in woods and tall grass aren't drawn (their
            // soldiers keep marching out of sight, below).
            let seen = self.reveal_all || self.world.sees(viewer, r.handle);
            // Fighting dirties soldiers wherever the fight is, drawn or not.
            self.aftermath
                .tend(r.handle, r.engaged, self.world.is_worker(r.handle), fx_dt);
            let (pos, facing) = drawn_pose(&self.prev_positions, self.alpha, &r);
            // The hero the view is pulled back from is drawn where the eye
            // is, ahead of the sim by what the keys have asked.
            let pos = if held == Some(r.handle) {
                pos + self.person_lead
            } else {
                pos
            };
            let friendly = !self.world.stances().hostile(viewer, r.owner);
            let [cr, cg, cb] = color_of(&self.parties, r.owner);
            let selected =
                self.selected.regiments().contains(&r.handle) || self.boxed.contains(&r.handle);
            let stats = &self.units.stats[r.unit as usize];
            let (file_spacing, rank_spacing) = stats.spacing(r.formation);
            let (file_spacing, rank_spacing) = (fx_to_f32(file_spacing), fx_to_f32(rank_spacing));
            let size = stats.block_size_in(r.formation, r.files, r.models);
            // Looked at where the block is drawn, so its ranks loosen as
            // its drawn corners cross into the trees.
            let under_trees =
                terrain.under_trees(fx_vec(pos), gc_fixed::Angle::of_vec(fx_vec(facing)), size);
            let (width, depth) = (fx_to_f32(size.0), fx_to_f32(size.1));
            // Marks of a regiment on a wall sit on the wall top.
            let up = self.mark_lift(&r);
            let marks = self.instances.len();
            // No plate under the regiment we ride with: the eye is inside it
            // and the plate would fill the view.
            if seen
                && (selected || marked == Some(r.handle) || tower_target == Some(r.handle))
                && ridden != Some(r.handle)
            {
                // Brighter than the team colour, to be seen on any ground.
                let lit = |c: u8| 255 - (255 - c) / 4 * 3;
                let color = if selected {
                    [lit(cr), lit(cg), lit(cb), 255]
                } else {
                    [255, 40, 20, 255]
                };
                let size = Vec2::new(width + 0.5, depth + 0.5);
                regiment_mark(pos, facing, size, color, up, &mut self.instances);
            }
            let stance = stance_of(&self.world, &r, stats);
            let block = block_of(&r, stats, pos, facing, under_trees, stance);
            self.puppets.faced_about(r.handle, r.abouts);
            self.puppets.set_bodies(
                r.handle,
                (self.world.men_off_slot(r.handle))
                    .map(|v| Vec2::new(fx_to_f32(v.x), fx_to_f32(v.y))),
            );
            // Manning a wall, the soldiers stand on its tiles.
            // At the head of a ladder they stand in their block, lifted to
            // the wall top, with ladders against the wall below them.
            let ladder = r
                .climber
                .then(|| buildings::ladder_props(&self.world, &self.buildings, r.handle, pos))
                .flatten();
            if let Some((_, _, top)) = ladder {
                // On a kit wall, the head of the ladder is its runs' top.
                let kit_top = (self.world.wall_tiles(r.handle).first())
                    .and_then(|&t| self.world.structures()?.get(t))
                    .and_then(|s| self.kit_top(&s));
                self.puppets
                    .stand_on_ladder(r.handle, kit_top.unwrap_or(top));
            } else if r.on_wall
                || self.puppets.on_wall(r.handle)
                || self.puppets.on_ladder(r.handle)
            {
                let slots = self.manned_slots(r.handle);
                self.puppets.stand_on_wall(r.handle, slots.into_iter());
            }
            let winding = self.world.winding(r.handle);
            self.puppets
                .wind_along(r.handle, winding.iter().map(|&p| from_fx_vec(p)));
            // Men nobody can see only keep their places (and fall): those
            // hidden, out of sight of camera and sun, or under a Commander
            // View block. The hero whose eye the view is at keeps his
            // puppets whole, or the foe before him loses his partner.
            let extent = self.puppets.extent(&block);
            let watched = seen
                && !self.commander
                && (embodied == Some(r.handle) || {
                    let ground = self.heightmap.height_at(pos.x, pos.y);
                    let up = ground + self.puppets.wall_top(r.handle);
                    let model = self.units.models.get(r.unit as usize).copied().flatten();
                    let body = (model.zip(self.art.as_ref())).map_or(
                        Size::soldier(SOLDIER_HEIGHT, SOLDIER_HEIGHT),
                        |(model, art)| art.sizes[model],
                    );
                    in_sight(&cull, pos, up, extent, body)
                });
            self.puppets.set_watched(r.handle, watched);
            // How workers clear a tile, and where its trees should fall from
            // (the regiment's centre, when the viewer sees it; else straight
            // as they stood), whether or not they are on screen.
            let clearing_style = (self.units.factions.get(usize::from(r.unit)))
                .map_or(ambient::Style::Fell, |&f| ambient::Style::of(f));
            if let Some(tile) = (self.world.clearing_tile_of(r.handle)).filter(|_| !block.routing) {
                let tile_centre = Vec2::new(tile.0 as f32 + 0.5, tile.1 as f32 + 0.5);
                let from = if seen { pos } else { tile_centre };
                self.ambient.felling.cutting(tile, from, clearing_style);
            }
            if let (true, Some((spots, facing, top))) = (seen, ladder) {
                let faction = self.units.factions.get(usize::from(r.unit));
                for at in spots {
                    if let Some(art) = self.art.as_mut()
                        && let Some(model) = faction.and_then(|f| art.props.ladders[f.index()])
                    {
                        let prop = props::Prop {
                            facing,
                            scale: props::ladder_scale(art, model, top),
                            still: true,
                            ..props::Prop::at(at)
                        };
                        let ground = self.heightmap.drawn_height(at.x, at.y);
                        if props::put(art, model, prop, ground) {
                            continue;
                        }
                    }
                    self.instances.push(BoxInstance {
                        pos: at.to_array(),
                        facing: facing.to_array(),
                        size: [0.5, top + 0.2, 0.1],
                        color: [120, 84, 48, 255],
                        lift: 0.0,
                    });
                }
            }
            if !seen {
                self.puppets.update_on(
                    &block,
                    r.owner,
                    game_dt.as_secs_f32(),
                    firm(r.owner, block.centre, extent),
                    deck,
                    |_, _| {},
                );
                continue;
            }
            // Not in a painted scene or a shot with the interface off.
            if block.disorder > 0.0 && marked_out {
                Self::push_disorder_outline(
                    &mut self.instances,
                    pos,
                    facing,
                    width,
                    depth,
                    block.disorder,
                    r.handle.index,
                );
            }
            // A regiment hasted, marching, steadfast, summoned, sung to,
            // eaten by acid or choked by spores glows round its block.
            let auras = [
                (buildings::Aura::Haste, self.world.regiment_haste(r.handle)),
                (buildings::Aura::March, self.world.regiment_march(r.handle)),
                (
                    buildings::Aura::Steadfast,
                    self.world.regiment_steadfast(r.handle),
                ),
                (
                    buildings::Aura::Spectral,
                    self.world.regiment_summoned(r.handle),
                ),
                (buildings::Aura::Sung, u16::from(r.sung)),
                (buildings::Aura::Acid, u16::from(r.acid)),
                (buildings::Aura::Spores, u16::from(r.spored)),
            ];
            // (The realistic look draws them its own way: `spells.rs`.)
            // A worker is no block to frame: a town of them hurried would be a
            // heap of squares. What harms one still shows.
            let worker = self.world.is_worker(r.handle);
            let auras = auras.map(|(aura, left)| {
                let harms = matches!(aura, buildings::Aura::Acid | buildings::Aura::Spores);
                (aura, if worker && !harms { 0 } else { left })
            });
            let old_look = !self.spells.on();
            self.spells.block(
                r.handle,
                spells::Body {
                    at: glam::Vec3::new(pos.x, self.heightmap.height_at(pos.x, pos.y) + up, pos.y),
                    facing,
                    half: Vec2::new(width, depth) * 0.5,
                    // (A hired or a borrowed one keeps its own people's light.)
                    faction: (self.units.factions.get(usize::from(r.unit)).copied())
                        .unwrap_or_else(|| self.faction_of(r.owner)),
                    auras: auras.map(|(_, left)| left),
                    cocoon: self.world.cocoon_of(r.handle).is_some(),
                },
            );
            for (aura, left) in auras {
                if left == 0 || !old_look {
                    continue;
                }
                buildings::push_regiment_aura(
                    aura,
                    pos,
                    facing,
                    (width, depth),
                    haste_glow,
                    &mut self.instances,
                );
            }
            // What flies above them flies as far above a deck, bank or ice.
            let raised = if r.on_wall { 0.0 } else { standing.lift(pos) };
            if !r.on_wall {
                let up = |p| standing.flat_lift(p);
                let everywhere = standing.afloat_anywhere();
                decks.carry(&mut self.instances, marks, &up, &wet, everywhere);
            }
            // Your regiments that no enemy can see carry a moss-green flag
            // above the treetops.
            // (Workers do without, as with the morale banner below: a dozen of
            // them cutting wood would be a dozen flags.)
            if !self.world.hostile(viewer, r.owner)
                && !self.world.is_worker(r.handle)
                && self.world.hidden(r.handle)
            {
                let [wide, high, thick] = HIDDEN_FLAG.map(|v| v * zoom);
                let lift = HIDDEN_LIFT * zoom;
                let faction = self.units.factions.get(usize::from(r.unit));
                let ground = self.heightmap.drawn_height(pos.x, pos.y);
                // The faction's own standard in moss, where it has a model.
                let planted = faction.is_some_and(|f| {
                    let Some(art) = self.art.as_mut() else {
                        return false;
                    };
                    let Some(model) = art.props.standards[f.index()] else {
                        return false;
                    };
                    let wooded = matches!(
                        (self.world.terrain()).growth(pos.x as i32, pos.y as i32),
                        Growth::Woods | Growth::Thicket
                    );
                    let short = if wooded { 1.0 } else { HIDDEN_IN_GRASS };
                    let prop = props::Prop {
                        facing,
                        scale: short * (lift + high) / props::STANDARD_POLE,
                        color: HIDDEN_CLOTH,
                        lift: raised,
                        ..props::Prop::at(pos)
                    };
                    props::put(art, model, prop, ground)
                });
                if !planted {
                    self.instances.push(BoxInstance {
                        pos: pos.to_array(),
                        facing: facing.to_array(),
                        size: [wide, high, thick],
                        color: HIDDEN_COLOR,
                        lift: lift + raised,
                    });
                }
            }
            let blink = self.started.elapsed().as_millis() % 600 < 300;
            // Workers carry no morale banner: they never rout and are not in
            // the battle line.
            let banner = match r.morale {
                _ if self.world.is_worker(r.handle) => None,
                // Drawn as a standard model with the scenery instead.
                m if !self.commander && banner_model(m).is_some_and(|b| self.scenery.draws(b)) => {
                    None
                }
                MoraleState::Steady => None,
                MoraleState::Wavering => blink.then_some([235, 170, 40, 200]),
                MoraleState::Routing => Some([245, 245, 240, 200]),
                MoraleState::Shattered => Some([110, 110, 110, 120]),
            };
            if self.commander {
                // One block per regiment with a tall banner: the flag shows
                // the team, or the morale colour when shaken.
                let first = self.instances.len();
                let shade = if selected { 255 } else { 210 };
                let tint = |c: u8| (u32::from(c) * shade / 255) as u8;
                self.instances.push(BoxInstance {
                    pos: pos.to_array(),
                    facing: facing.to_array(),
                    size: [width, COMMANDER_BLOCK_HEIGHT, depth],
                    color: [tint(cr), tint(cg), tint(cb), if selected { 90 } else { 0 }],
                    lift: 0.0,
                });
                // A pale strip along the front edge shows which way it faces.
                self.instances.push(BoxInstance {
                    pos: (pos + facing * (depth / 2.0 - 0.3)).to_array(),
                    facing: facing.to_array(),
                    size: [width, COMMANDER_BLOCK_HEIGHT + 0.1, 0.6],
                    color: [235, 230, 210, 0],
                    lift: 0.0,
                });
                let flag = banner.unwrap_or([cr, cg, cb, 0]);
                let size = COMMANDER_FLAG.map(|v| v * zoom);
                let faction = self.units.factions.get(usize::from(r.unit));
                let ground = self.heightmap.drawn_height(pos.x, pos.y);
                let stand = faction.and_then(|f| {
                    let art = self.art.as_mut()?;
                    let model = art.props.standards[f.index()]?;
                    Some((art, model, ground, raised))
                });
                // A model's cloth takes the colour only in part, so a
                // strip of it flies above as well.
                if stand.is_some() {
                    self.instances.push(BoxInstance {
                        pos: mid_of(pos, facing, size).to_array(),
                        facing: facing.to_array(),
                        size: [size[0], size[1] * 0.2, size[2]],
                        color: flag,
                        lift: COMMANDER_POLE[1] * zoom + size[1] * 0.3,
                    });
                }
                let (mid, lift) = push_standard(
                    &mut self.instances,
                    stand,
                    pos,
                    facing,
                    COMMANDER_POLE.map(|v| v * zoom),
                    size,
                    [flag[0], flag[1], flag[2]],
                );
                if self.menu.settings().high_contrast_banners {
                    push_edges(&mut self.instances, mid, facing, size, lift);
                }
                // (Its block lies over the banks of a ditch or a low river.)
                for mark in &mut self.instances[first..] {
                    mark.lift += raised.max(0.0);
                }
                // Keep the puppets marching (and falling) out of sight.
                self.puppets.update_on(
                    &block,
                    r.owner,
                    game_dt.as_secs_f32(),
                    firm(r.owner, block.centre, extent),
                    deck,
                    |_, _| {},
                );
                continue;
            }
            if let Some(color) = banner {
                self.instances.push(BoxInstance {
                    pos: pos.to_array(),
                    facing: facing.to_array(),
                    size: BANNER_SIZE,
                    color,
                    lift: BANNER_LIFT + up + raised,
                });
            }
            // A cocooned regiment is drawn as sacs, not its model.
            let cocooned = self.world.regiments.cocoon_of(r.handle).is_some();
            if !cocooned {
                self.husks.hatched(r.handle, self.puppets.time());
            }
            if embodied == Some(r.handle) && (own.is_none() || cocooned) {
                // An eye with no body to draw, or shut in a sac, but its puppets must keep
                // updating or the foe in front of it loses its partner.
                self.puppets.update_on(
                    &block,
                    r.owner,
                    game_dt.as_secs_f32(),
                    firm(r.owner, block.centre, extent),
                    deck,
                    |_, _| {},
                );
                continue;
            }
            let model =
                (self.units.models.get(r.unit as usize).copied().flatten()).filter(|_| !cocooned);
            if let (Some(model), Some(art)) = (model, self.art.as_mut()) {
                let (view, body) = (art.view, art.sizes[model]);
                let buckets = &mut art.buckets;
                let dress = &art.dress;
                let heightmap = &self.heightmap;
                let clips = &art.clips;
                let time = self.puppets.time();
                let highlight = if selected && held != Some(r.handle) {
                    70
                } else {
                    0
                };
                // Torches burn only in the dark.
                let dark = self.world.air().dark;
                let torchlit = r.torches && dark;
                // The tuning panel's multipliers (F10).
                let (torch_light, torch_flames, brood_glow) = (
                    self.atmosphere.extra(atmosphere::Extra::TorchLight),
                    self.atmosphere.extra(atmosphere::Extra::TorchFlames),
                    self.atmosphere.extra(atmosphere::Extra::BroodGlow),
                );
                let brood =
                    self.units.factions.get(usize::from(r.unit)) == Some(&gc_ai::Faction::Brood);
                let effects = &mut self.effects;
                let walked = self.world.terrain();
                // Torches give one warm light over the block, and more along
                // a wide front so a long line is lit all along; the Brood's
                // own glow (in the dark alone, and not over their torches,
                // the brighter light) is a faint lime one.
                let light = if torchlit {
                    let count = ((width / TORCH_LIGHT_SPACING).ceil() as i32).clamp(1, 3);
                    Some((
                        TORCH_FIRE,
                        TORCH_LIGHT_RADIUS,
                        TORCH_LIGHT_STRENGTH * torch_light,
                        count,
                    ))
                } else if brood && dark {
                    Some((
                        GRUB_LIME,
                        GRUB_LIGHT_RADIUS,
                        GRUB_LIGHT_STRENGTH * brood_glow,
                        1,
                    ))
                } else {
                    None
                };
                if let Some((colour, radius, strength, count)) = light {
                    // A flicker of its own for each light that stays with the
                    // regiment, so a march does not make it strobe.
                    let seed = (r.handle.index as u8).wrapping_mul(53)
                        ^ (r.handle.generation as u8).wrapping_mul(7);
                    let side = Vec2::new(facing.y, -facing.x);
                    for i in 0..count {
                        let along = (i as f32 - (count - 1) as f32 / 2.0) * TORCH_LIGHT_SPACING;
                        let at = pos + side * along;
                        effects.regiment_light(
                            glam::Vec3::new(at.x, standing.height(at) + TORCH_LIGHT_HEIGHT, at.y),
                            colour,
                            radius,
                            strength,
                            seed.wrapping_add((i as u8).wrapping_mul(29)),
                        );
                    }
                }
                let dirt = self.aftermath.dirt(r.handle);
                let engine = (self.units.breakers.get(usize::from(r.unit)))
                    .is_some_and(|b| *b != gc_sim::structures::Breaker::Regiment);
                // Soldiers at a building they attack face it: blades close
                // up to the wall and swing at it, archers shoot.
                let own_body = own.filter(|_| held == Some(r.handle));
                let siege = &mut self.siege;
                let wall = (self.world.siege_target(r.handle))
                    .and_then(|h| siege.look(h).copied())
                    .filter(|_| !block.routing && !r.engaged);
                let melee = stats.range.raw() == 0;
                let at_wall = wall
                    .is_some_and(|w| melee && !r.moving && w.gap(pos) <= depth / 2.0 + WALL_REACH);
                let lean = siege.lean(r.handle, at_wall, game_dt.as_secs_f32());
                // A ram draws back between blows and swings in to land each.
                let breaker = self.units.breakers.get(usize::from(r.unit)).copied();
                let ram = siege::Kind::of(!melee, breaker.unwrap_or_default()) == siege::Kind::Ram;
                let draw_back = siege
                    .since_struck(r.handle)
                    .filter(|_| ram && at_wall)
                    .map_or(0.0, |t| {
                        RAM_DRAW * (t.min(1.0) * std::f32::consts::PI).sin()
                    });
                // An engine is long: its nose comes to the wall, not its middle.
                let front = if engine { art.fronts[model] } else { 0.0 };
                if let Some(w) = wall {
                    siege.untouch(r.handle, w.handle);
                }
                let at_walls = wall.is_some() && !melee && siege.shooting(r.handle);
                // Where its volley is, while it stands shooting: none at
                // walls, where its men shoot round and round.
                let keeps = !r.moving && !r.engaged && !block.routing;
                let shot = (self.volleys[r.handle.index as usize].shot(r.handle, now, keeps))
                    .filter(|_| !at_walls);
                let shooting = shot.is_some() || at_walls;
                // Builders at a building going up (or being mended) turn
                // to it and swing their tools.
                let site = (self.world.building_target(r.handle))
                    .and_then(|h| self.world.structures()?.get(h))
                    .filter(|b| !block.routing && (!b.finished() || b.hp < b.max_hp))
                    .map(|b| {
                        let reach = f32::from(b.width.max(b.depth)) / 2.0 + 2.0;
                        (buildings::centre_of(b.tile, b.width, b.depth), reach)
                    });
                // Workers clearing land swing at the tile they are on.
                let cutting = self
                    .world
                    .clearing_tile_of(r.handle)
                    .filter(|_| !block.routing)
                    .map(|tile| {
                        let wood = self.world.terrain().growth(tile.0, tile.1) != Growth::Scrub;
                        (
                            tile,
                            Vec2::new(tile.0 as f32 + 0.5, tile.1 as f32 + 0.5),
                            wood,
                        )
                    });
                self.puppets.update_on(
                    &block,
                    r.owner,
                    game_dt.as_secs_f32(),
                    firm(r.owner, block.centre, extent),
                    deck,
                    |s, motion| {
                        let mut s = s;
                        if let Some(own) = own_body {
                            // Where the eye is, whatever his feet are at.
                            (s.pos, s.facing) = own.pose(s.facing);
                        } else if let Some(eye) = near_eye
                            && friendly
                            && person_ranged::hides_near_eye(eye, s.pos)
                        {
                            return;
                        }
                        // His head turns are from the way the puppets face him.
                        let puppet_facing = s.facing;
                        // At the wall: the ranks step up to it, and the front
                        // one swings.
                        let mut battering = None;
                        if let Some(w) = wall.filter(|_| s.fight.is_none() && s.speed <= 0.6) {
                            if melee && lean > 0.0 {
                                let stand =
                                    siege.stand_at(&w, s.pos, s.facing, lean, front, draw_back);
                                // (His own body stays round his eye.)
                                if own_body.is_none() {
                                    (s.pos, s.facing) = (stand.pos, stand.facing);
                                }
                                if let Some(near) = stand.swing {
                                    battering = Some(near);
                                    siege.touch(r.handle, near);
                                }
                            } else if !melee && shooting && own_body.is_none() {
                                s.facing = (w.centre() - s.pos).normalize_or(s.facing);
                            }
                        }
                        // On what bears him, or on the bed he wades on.
                        let drawn = standing.base(s.pos) + s.lift;
                        let feet = if s.lift > 0.0 {
                            drawn
                        } else {
                            heightmap.height_at(s.pos.x, s.pos.y) + ditches.stand(s.pos)
                        };
                        let at = glam::Vec3::new(s.pos.x, feet, s.pos.y);
                        let Some(spot) = view.place(body, at) else {
                            return;
                        };
                        let toward = if s.backing { -s.facing } else { s.facing };
                        // Beside a deck tile he is at the bridge's rail, over
                        // the water: he stirs neither it nor its bed.
                        let decked = |o: Vec2| walked.on_deck(fx_vec(s.pos + o * 0.7));
                        let at_rail = !decked(Vec2::ZERO)
                            && [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
                                .into_iter()
                                .any(decked);
                        let speed = if at_rail { 0.0 } else { s.speed };
                        effects.footstep(fx_dt, at, toward, speed, |p| {
                            let dry = walked.on_deck(fx_vec(Vec2::new(p.x, p.z)))
                                || standing.on_ice(Vec2::new(p.x, p.z));
                            if dry {
                                f32::MIN
                            } else {
                                let at = fx_vec(Vec2::new(p.x, p.z));
                                heightmap.water_at(p.x, p.z)
                                    + walked.river_level(at) as f32
                                        / gc_sim::terrain::HEIGHT_UNITS as f32
                            }
                        });
                        if torchlit && torch_bearer(s.phase) {
                            let hand = glam::Vec3::new(
                                s.pos.x - s.facing.y * 0.12,
                                drawn + body.height * TORCH_HEIGHT,
                                s.pos.y + s.facing.x * 0.12,
                            );
                            effects.torch(hand, fx_dt * torch_flames);
                        }
                        let look = models::look(s.look);
                        let ([wr, wg, wb], tone) = aftermath::worn([cr, cg, cb], look.tone, dirt);
                        let tone = models::tone_of(tone, engine);
                        // The rate keeps loops out of step; blows are timed by
                        // their own progress, so it leaves fights alone.
                        let seconds = time * look.rate + s.phase * 4.0;
                        // At the site and still: off on the way, they walk.
                        let working = site
                            .filter(|&(c, reach)| {
                                s.fight.is_none() && s.speed <= 0.25 && s.pos.distance(c) <= reach
                            })
                            .map(|(c, _)| c);
                        // At the tile they clear and still: swing at it.
                        let chopping = cutting.filter(|&(_, c, _)| {
                            s.fight.is_none() && s.speed <= 0.25 && s.pos.distance(c) <= CUT_REACH
                        });
                        let working = working.or(chopping.map(|(_, c, _)| c));
                        let facing = (working.filter(|_| own_body.is_none()))
                            .map_or(s.facing, |c| (c - s.pos).normalize_or(s.facing));
                        if let Some((_, c, wood)) = chopping {
                            let tool = at + Vec3::new(facing.x * 0.5, 0.9, facing.y * 0.5);
                            let target = Vec3::new(c.x, heightmap.height_at(c.x, c.y), c.y);
                            effects.chop(fx_dt, tool, facing, wood, clearing_style, target);
                        }
                        let volley = shot.and_then(|at| {
                            let clip = clips.clip(model, Action::Shoot)?;
                            let late = motion::VOLLEY_SPREAD * (2.0 * s.phase - 1.0);
                            motion::shot_frame(at, late, clips.release(model), clip.seconds())
                        });
                        let told = motion::Told {
                            now: time,
                            dt: game_dt.as_secs_f32(),
                            loops: seconds,
                            working: working.is_some() || battering.is_some(),
                            volley,
                            shooting: at_walls,
                            coarse: !spot.blends(),
                        };
                        let Some((pose, layers, flat)) =
                            motion::pose_of(clips, model, &s, &block, &told, motion)
                        else {
                            return;
                        };
                        // A blow bends him: round his own eye, his head stays
                        // where it is and the rest of him moves.
                        if own_body.is_some() {
                            let gone = clips.head_from_idle(model, pose, &layers);
                            let (pos, up) = person_body::hung_from_head(s.pos, facing, gone);
                            s.lift += up + standing.base(s.pos) - standing.base(pos);
                            s.pos = pos;
                        }
                        // Knocked down, his feet go where the fall puts them.
                        let feet = match s.fight {
                            Some(puppets::Move::Down(f)) => {
                                models::feet_as_posed(models::down_depth(f))
                            }
                            _ => 0,
                        };
                        // Finishing a man on the ground, he bends over him
                        // to strike down; else, near the camera, he flinches
                        // or turns his head (not when turned here to a wall,
                        // a tool or a stand on a wall top).
                        let (turn, turn_weight) = match s.head {
                            _ if s.stoop > 0.0 => ([0, FINISH_PITCH], s.stoop),
                            Some(h) if spot.lod == 0 && facing.dot(puppet_facing) > 0.99 => (
                                [
                                    look_angle(h.yaw, std::f32::consts::FRAC_PI_2),
                                    look_angle(h.pitch, std::f32::consts::FRAC_PI_4),
                                ],
                                view.detail(body.height, at),
                            ),
                            _ => ([0, 0], 0.0),
                        };
                        let turn_weight = (turn_weight * 255.0) as u8;
                        // The eye is at the height of a head at its true size.
                        let (color, scale) = if own_body.is_some() {
                            ([wr, wg, wb, tone], 1.0)
                        } else if s.general {
                            (
                                general_colour([wr, wg, wb], tone),
                                look.scale * GENERAL_SCALE,
                            )
                        } else {
                            ([wr, wg, wb, tone], look.scale)
                        };
                        buckets.push(
                            art::dressed(dress, model, s.look),
                            spot,
                            SoldierInstance {
                                pos: s.pos.to_array(),
                                facing: facing.to_array(),
                                frames: pose.rows,
                                flags: models::pose_flags(pose, highlight, flat),
                                color,
                                lift: s.lift,
                                scale,
                                feet,
                                look: turn,
                                look_weight: turn_weight,
                                layers,
                            },
                        );
                    },
                );
                continue;
            }
            let size = [
                (file_spacing * 0.6).min(0.45),
                SOLDIER_HEIGHT,
                (rank_spacing * 0.42).min(0.35),
            ];
            let color = [cr, cg, cb, if selected { 70 } else { 0 }];
            let instances = &mut self.instances;
            let time = self.puppets.time();
            let mut cocoon = (self.art.as_mut())
                .filter(|_| cocooned)
                .and_then(|art| Some((art.props.cocoon?, art, self.husks.sacs(r.handle))));
            let heightmap = &self.heightmap;
            let sac_size = ((file_spacing * 0.7).clamp(0.3, 0.6), SOLDIER_HEIGHT * 0.75);
            self.puppets.update_on(
                &block,
                r.owner,
                game_dt.as_secs_f32(),
                firm(r.owner, block.centre, extent),
                deck,
                |s, _| {
                    if let Some((model, art, sacs)) = &mut cocoon {
                        let ground = heightmap.drawn_height(s.pos.x, s.pos.y);
                        let prop = props::Prop {
                            facing: s.facing,
                            lift: s.lift,
                            scale: cocoon::swell(s.phase, time) * sac_size.0 / 0.6,
                            color: [cr, cg, cb],
                            highlight: color[3],
                            ..props::Prop::at(s.pos)
                        };
                        if props::put(art, *model, prop, ground) {
                            sacs.push(prop);
                            return;
                        }
                    }
                    if cocooned {
                        instances.extend(cocoon::sac(
                            (s.pos, s.facing),
                            s.lift,
                            s.phase,
                            time,
                            sac_size,
                            [cr, cg, cb],
                            color[3],
                        ));
                        return;
                    }
                    instances.push(BoxInstance {
                        pos: s.pos.to_array(),
                        facing: s.facing.to_array(),
                        size,
                        color,
                        lift: s.lift,
                    });
                },
            );
        }
        self.keep_arrows_in_the_fallen();
        self.look_over_the_field();
        let up_close = !self.commander && !viewing;
        if up_close {
            self.push_corpses(&cull);
        }
        self.push_husks(up_close);
        if let (Some(stage), Some(art)) = (&self.viewer, &mut self.art) {
            stage.push(art, &mut self.instances, color_of(&self.parties, HUMAN));
        }
        if let (Some(room), Some(art)) = (&self.showroom, &mut self.art) {
            let heightmap = &self.heightmap;
            let ground = |p: Vec2| heightmap.height_at(p.x, p.y);
            room.push(
                art,
                ground,
                self.puppets.time(),
                color_of(&self.parties, HUMAN),
            );
        }
        if !viewing {
            self.push_arrows(now, fx_dt);
            self.push_council_shots(now, fx_dt);
            self.push_siege(&cull, fx_dt);
            if !self.commander && self.art.as_ref().is_none_or(|a| a.crow.is_none()) {
                let standing = standing!(self);
                let (reveal, fog) = (self.reveal_all, &self.fog);
                self.aftermath.crows(
                    |p| standing.base(p),
                    |at, radius| {
                        cull.sees(at, radius) && (reveal || fog.sees_at(Vec2::new(at.x, at.z)))
                    },
                    &mut self.instances,
                    gc_render::MAX_BOX_INSTANCES - BOX_ROOM_AFTER_CORPSES,
                );
            }
            // (At a hero's eye they are bright slabs in the grass: only while
            // he gives orders.)
            if !self.in_person() || self.person_free {
                self.push_routes();
            }
            self.push_army_standards();
        } else {
            // Blows told while the unit viewer is open show nothing.
            drop(self.siege.take_particles());
        }
        if self.lens && !self.minds.is_empty() && !viewing {
            let lenses = lens::lenses(&self.minds);
            let parties = &self.parties;
            let (world, viewer, reveal) = (&self.world, self.sandbox.side, self.reveal_all);
            lens::push(
                &lenses,
                &self.minds,
                lens::scale_for(lens_zoom),
                |p| color_of(parties, p),
                |h| reveal || world.sees(viewer, h),
                &mut self.instances,
            );
        }
        if self.show_blocked && !viewing {
            self.instances.extend_from_slice(&self.blocked_marks);
        }
        // Last, with what room is left: the field's oldest arrows are the
        // least missed.
        if !self.commander && !viewing {
            self.arrows.push(
                &cull,
                self.fogged_viewer(),
                gc_render::MAX_BOX_INSTANCES,
                self.art.as_mut(),
                &mut self.instances,
            );
        }
        // Every model is in: arrows, standards and chips among them.
        if let Some(art) = &mut self.art {
            art.finish();
            if self.war_scroll.as_ref().is_some_and(|w| w.bare_stage()) {
                art.soldiers.clear();
                art.batches.clear();
            }
        }

        if self.loading.is_some() {
            self.hud.forget_hover();
            self.run_loading();
        } else if self.guide.is_some() {
            self.hud.forget_hover();
            self.run_guide();
        } else if self.post_game.is_some() && !self.menu_open {
            self.hud.forget_hover();
            self.run_post_game();
        } else if self.reading_scroll() && !self.menu_open {
            self.hud.forget_hover();
            self.run_war_scroll();
        } else if self.menu_open {
            self.hud.forget_hover();
            // A network battle goes on behind the menu.
            let offer = self.surrender_offer();
            self.menu.set_surrender(offer);
            self.run_menu();
        } else if self.opening.is_some() {
            self.hud.forget_hover();
            self.run_opening();
        } else if self.look_grabbed {
            self.run_person_hud();
        } else if self.hud_drawn() {
            self.run_hud();
        } else {
            self.hud.forget_hover();
            self.renderer.clear_ui();
        }

        let soft = self.spells.on();
        self.fog.update(
            self.last_frame,
            &mut self.renderer,
            &self.world,
            self.sandbox.side,
            self.heightmap.tiles,
            !self.reveal_all,
            soft,
        );
        // The opening flies over the land whole; what stands on it is still
        // only what the viewer may see.
        self.fog
            .draw_ground(&mut self.renderer, self.opening.is_none());
        self.refresh_camp_memory();
        self.refresh_hamlet_memory();
        self.refresh_settled_sites();
        // The land's own marks are the match's, not the past's.
        let staged = self.on_stage();
        if !staged {
            // (A Siege's opening flight shows the land of all.)
            let revealed = self.walls_revealed();
            let mut all = known::Known::default();
            let known = if revealed && !self.reveal_all {
                all.look(&self.world, &self.buildings, self.sandbox.side, true);
                &all
            } else {
                &self.known
            };
            self.river_picture.update(
                self.last_frame,
                &mut self.renderer,
                &self.world,
                self.heightmap.tiles,
                |tile| self.reveal_all || self.fog.sees_tile(tile),
            );
            self.land.update(
                self.last_frame,
                &mut self.renderer,
                &self.world,
                ((self.sandbox.side, revealed), known),
                self.heightmap.tiles,
                &self.buildings,
            );
        }
        // Dust, sparks and worn ground go with game time: still while paused
        // or behind the menu, slow in slow motion.
        let live = !self.paused && !(self.menu_open && self.online.is_none());
        let pace = if live {
            SPEEDS[self.speed] * self.film_pace()
        } else {
            0.0
        };
        let (side, reveal) = (self.sandbox.side, self.reveal_all);
        let eyes = tracks::Eyes::new(&self.world, &self.fog, side, reveal);
        if !staged {
            self.scars.update(
                self.last_frame,
                &mut self.renderer,
                &self.world,
                (side, reveal),
                (self.heightmap.tiles, pace),
                (&self.tracks, &eyes, self.siege.looks().copied()),
            );
        }
        let fx_speed = pace * self.effects.time_scale();
        self.renderer
            .set_effects_speed(fx_speed * self.stage_haste(real_dt));
        // Only soldiers the viewer sees scare the crows, so they give no
        // one away.
        let (world, viewer, reveal) = (&self.world, self.sandbox.side, self.reveal_all);
        self.aftermath.advance(
            dt.as_secs_f32() * fx_speed,
            (world.regiments.iter())
                .filter(|r| reveal || world.sees(viewer, r.handle))
                .map(|r| from_fx_vec(r.position)),
        );
        self.tend_ruins(
            dt.as_secs_f32() * fx_speed,
            live && !viewing && !self.commander,
            &cull,
        );
        if live && !viewing && !self.commander {
            self.tend_spills(dt.as_secs_f32() * fx_speed, &cull);
            self.tend_beacons(dt.as_secs_f32() * fx_speed, &cull);
        }
        // Blows behind the menu, in Commander View (where the soldiers are
        // blocks) and under the unit viewer show nothing, and don't pile up.
        if viewing || self.commander || !live {
            drop(self.puppets.drain_impacts());
        } else {
            self.show_blows(&cull);
        }
        let density = self.preset().effects_density();
        self.ambient.fell_demo(
            dt.as_secs_f32() * fx_speed,
            &mut self.camera.focus,
            &mut self.scenery,
        );
        // The demo lifts the fog too, so the villagers show.
        if self.ambient.hamlet_demo(&mut self.camera.focus) && self.online.is_none() {
            self.reveal_all = true;
        }
        let heightmap = &self.heightmap;
        let scenery = &self.scenery;
        self.ambient.felling.advance(
            dt.as_secs_f32() * fx_speed,
            &mut self.effects,
            |p| heightmap.height_at(p.x, p.y),
            |tile| scenery.occupied_at(tile),
        );
        for (at, down) in self.ambient.felling.drain_heard() {
            if let Some(sounds) = &mut self.sounds {
                sounds.felled(at, down);
            }
        }
        let (view_focus, view_distance) = self.view_focus();
        let mut sky = atmosphere::SkyView::of(&self.world);
        if self.opening.is_some() {
            sky = opening::film_sky(sky);
        }
        self.atmosphere.follow(sky);
        let mut look = self.atmosphere.look(
            dt.as_secs_f32(),
            heightmap,
            view_focus,
            view_distance,
            self.menu.settings().clarity,
        );
        // The unit viewer shows a model as made, not as the last rain left it.
        if self.viewer.is_some() {
            look = look.bare_land();
        }
        self.renderer.set_look(look);
        self.renderer
            .set_filmic(self.atmosphere.extra(atmosphere::Extra::Filmic) > 0.5);
        let wind = self.atmosphere.wind();
        self.renderer.set_wind([wind.x, wind.y]);
        // (Not from the saddle, where a bank round the eye would fill the
        // screen, nor over the unit viewer.)
        let fogless = self.ride.is_some() || self.viewer.is_some();
        // The simulation moves a bank once a second: the way it has gone
        // since is its next step's share.
        let second = gc_sim::TICKS_PER_SECOND;
        let share =
            ((self.world.tick_count() % second) as f32 + self.alpha).max(0.0) / second as f32;
        let banks = self.world.gut_fog().banks().iter().filter(|_| !fogless);
        let banks = banks.map(|b| {
            let step = crate::fx_to_f32(gc_sim::gut_fog::DRIFT_PACE) * share;
            let at = from_fx_vec(b.at);
            let at = at + (from_fx_vec(b.to) - at).clamp_length_max(step);
            let reach = gc_sim::gut_fog::BANK_TILES as f32;
            [at.x, at.y, reach, self.heightmap.surface_at(at.x, at.y)]
        });
        self.renderer.set_gut_fog(banks);
        // What the weather puts in the air, for the High and Ultra looks
        // (mist banks on the water, the rain and snow veils).
        let (rain, snow) = self.atmosphere.precipitation();
        self.renderer.set_air(gc_render::Air {
            mist: self.atmosphere.mist(),
            rain,
            snow,
            dust: self.atmosphere.dust(),
            // How far the view is from what it looks at, in tiles: the rain
            // the particles draw thins out with it, the veils take over.
            zoom: view_distance,
            eye: self.eye_height(),
            ride: self.ride.is_some() || self.opening.is_some(),
        });
        // The Graphics preset's share of the looks that cost more (the
        // resolution is `choose_resolution`'s).
        let quality = self.quality();
        self.renderer.set_quality(&quality);
        // Battery keeps fewer posed meshes of what stands still.
        let kept = if self.preset() == gc_ui::settings::GraphicsPreset::Battery {
            gc_render::STILL_CACHE_BYTES_BATTERY
        } else {
            gc_render::STILL_CACHE_BYTES
        };
        self.renderer.set_still_cache(kept);
        // The recipes make High's fire and Ultra's flashes by the same tier.
        self.effects.set_tier(quality.tier);
        self.siege.set_marks_tier(quality.tier);
        let sheets = self.renderer.effect_sheets();
        self.effects.set_sheets(sheets);
        self.siege.set_sheets(sheets);
        self.spells.set_on(sheets && self.renderer.spells_ready());
        if let Some(art) = &self.art {
            self.siege.set_skins(art.skins.clone());
        }
        self.renderer
            .set_full_blood(self.menu.settings().full_blood);

        // The water rises in a flood (docs/32-changing-land.md) and drops
        // in a dry summer (docs/38-living-waterways.md).
        let t = self.world.terrain();
        let rise = (t.water_line() - i32::from(t.water_level())) as f32
            / gc_sim::terrain::HEIGHT_UNITS as f32;
        self.renderer
            .set_water_level(self.heightmap.water_level() + rise);
        self.effects.set_flood(rise);
        self.effects.set_ground(look.wet, look.snow);
        // A battle that has just begun draws the bars; blows shook the screen
        // as they came in. Still while paused or behind the menu.
        // A rejoining player's catch-up replays old fights in a rush: they
        // neither shake the screen nor open a battle that began long ago.
        let deploying = self.world.deploying();
        if self.online.is_some() && self.menu.net().catching_up() {
            self.cinema.reset();
        } else if self.was_deploying && !deploying && self.match_started {
            self.cinema.battle_begins();
        }
        self.was_deploying = deploying;
        let settings = self.menu.settings();
        let preset = self.quality_override.unwrap_or(settings.graphics);
        let picture = self.cinema.frame(
            if live { dt.as_secs_f32() } else { 0.0 },
            settings.reduced_shake,
            !settings.clarity,
            self.opening.is_some() || (self.watching.is_some() && self.director.is_on()),
        );
        // Clarity keeps the picture plain: no softened edges, no shafts. The
        // shafts are for the ride camera, where the sky is in view.
        let plain = settings.clarity;
        let riding = self.ride.is_some() || self.opening.is_some();
        let tilt = if settings.tilt_shift && !plain && !riding && self.viewer.is_none() {
            1.0
        } else {
            0.0
        };
        let shafts = (riding && !plain && preset != gc_ui::settings::GraphicsPreset::Battery)
            .then(|| cinema::sun_shafts(view_proj, look.sun_dir()))
            .flatten();
        let picture = gc_render::Cinema {
            tilt,
            shafts: shafts.map_or(0.0, |(_, strength)| strength),
            sun: shafts.map_or([0.5; 2], |(uv, _)| uv),
            // The sharpen is another read of the whole picture, so Battery
            // (which keeps the GPU half idle) goes without it, as without
            // the shafts.
            sharpen: if riding && preset != gc_ui::settings::GraphicsPreset::Battery {
                EYE_LEVEL_SHARPEN
            } else {
                0.0
            },
            ..picture
        };
        self.renderer.set_cinema(picture);
        // Pollen, fireflies, leaves and whirlwinds, where the land has them;
        // not behind the menu or in the unit viewer, where nobody is looking
        // at the field.
        if live && !self.menu_open && self.viewer.is_none() {
            let sun = look.sun_dir().y;
            let (reveal, fog) = (self.reveal_all, &self.fog);
            self.ambient.touches.frame(
                dt.as_secs_f32() * fx_speed,
                view_focus,
                view_distance,
                sun,
                // Rain and snow beat them out of the air.
                match self.atmosphere.weather() {
                    (gc_render::Weather::Rain | gc_render::Weather::Snow, share) => {
                        density * (1.0 - share)
                    }
                    _ => density,
                },
                &self.heightmap,
                |tile| reveal || fog.sees_tile(tile),
                &mut self.effects,
            );
            self.ambient.touches.rises(
                dt.as_secs_f32() * fx_speed,
                view_focus,
                view_distance,
                sun,
                density,
                &self.heightmap,
                |tile| reveal || fog.sees_tile(tile),
                &mut self.effects,
            );
            let hm = &self.heightmap;
            self.ambient.caravans.dust(
                dt.as_secs_f32() * fx_speed,
                look.wet.max(look.snow),
                |p| hm.drawn_height(p.x, p.y),
                |tile| reveal || fog.sees_tile(tile),
                &mut self.effects,
            );
            ambient::caravans::dust_of(
                self.ambient.town.seen(),
                dt.as_secs_f32() * fx_speed,
                look.wet.max(look.snow),
                |p| hm.drawn_height(p.x, p.y),
                |tile| reveal || fog.sees_tile(tile),
                &mut self.effects,
            );
        }
        // Insects follow the effects clock, which stops while paused, so they
        // hang where they are; behind the menu, in the unit viewer and in
        // Commander View they are not drawn.
        if !self.menu_open && self.viewer.is_none() && !self.commander {
            self.ambient.insects.advance(
                self.puppets.time(),
                view_focus,
                view_distance,
                look.sun_dir().y,
                density,
                &self.heightmap,
            );
        } else {
            self.ambient.insects.hush();
        }
        // Smoke from hearths and lit windows on the buildings the viewer
        // sees, near enough to show.
        if live && !self.menu_open && self.viewer.is_none() && view_distance < ambient::bases::REACH
        {
            let sun = look.sun_dir().y;
            let dusk = ambient::touches::dusk_of(sun);
            let (reveal, fog) = (self.reveal_all, &self.fog);
            for s in self.known.iter() {
                let Some(look) = self.siege.look(s.handle) else {
                    continue;
                };
                let centre = look.centre();
                let at = Vec3::new(centre.x, look.base + look.top * 0.5, centre.y);
                if cull.in_view(at, look.top + 6.0)
                    && (reveal || fog.sees_tile((centre.x.floor() as i32, centre.y.floor() as i32)))
                {
                    ambient::bases::emit(
                        look,
                        dt.as_secs_f32() * fx_speed,
                        dusk,
                        view_distance,
                        &mut self.effects,
                    );
                    // Forge sparks, and lanterns on the gates and towers of the
                    // viewer's own walled town (an enemy's ring is not for
                    // them to see closed).
                    // The realistic look lights every gate and tower, which
                    // tells nothing.
                    let walled = gc_render::Renderer::realistic()
                        || (reveal || look.owner == self.sandbox.side)
                            && self.world.walled_town(look.owner);
                    ambient::town::emit(
                        look,
                        walled,
                        dt.as_secs_f32() * fx_speed,
                        dusk,
                        view_distance,
                        &mut self.effects,
                    );
                }
            }
        }
        // Workers walking between buildings, near the camera.
        {
            let showing = live
                && !self.menu_open
                && self.viewer.is_none()
                && view_distance < ambient::walkers::REACH;
            let homes = if showing {
                self.walker_homes(&cull, view_focus)
            } else {
                Vec::new()
            };
            let (hm, scenery) = (&self.heightmap, &self.scenery);
            self.ambient.walkers.advance(
                dt.as_secs_f32() * fx_speed,
                &homes,
                ambient::walkers::open_ground(hm, scenery),
                |a, b| (hm.height_at(b.x, b.y) - hm.height_at(a.x, a.y)).abs(),
            );
        }
        // Deer grazing near the camera, and bolting from soldiers in view.
        {
            let showing = !self.menu_open
                && self.viewer.is_none()
                && !self.commander
                && self.art.as_ref().is_some_and(|a| {
                    a.fauna.iter().any(Option::is_some)
                        || a.dove.is_some()
                        || a.folk.iter().any(Option::is_some)
                        || a.cart.is_some()
                });
            if showing {
                // Deer, goats, hares, herons, boar, jackals and doves stand on
                // ground no building or tree covers, keep away from buildings,
                // and bolt or fly from the soldiers the viewer sees (so unseen
                // armies give nothing away).
                let (world, viewer, reveal) = (&self.world, self.sandbox.side, self.reveal_all);
                // The Grubfolk's own guards worry neither villagers nor
                // carters: `armies` and `strangers` are everybody else.
                let (mut threats, mut fights) = (Vec::new(), Vec::new());
                let (mut armies, mut strangers, mut yours) = (Vec::new(), Vec::new(), Vec::new());
                for r in world.regiments.iter() {
                    if !(reveal || world.sees(viewer, r.handle)) {
                        continue;
                    }
                    let at = from_fx_vec(r.position);
                    threats.push(at);
                    if r.engaged {
                        fights.push(at);
                    }
                    if r.owner != gc_sim::GRUBFOLK {
                        let owner = r.owner;
                        armies.push(ambient::villagers::Army { at, owner });
                        strangers.push(at);
                    }
                    if r.owner == viewer {
                        yours.push(at);
                    }
                }
                let reach = ambient::wildlife::reach(view_distance)
                    + ambient::wildlife::CELL as f32
                    + ambient::wildlife::TAME;
                let towns: Vec<Vec2> = (self.known.iter())
                    .map(|s| buildings::centre_of(s.tile, s.width, s.depth))
                    .filter(|c| c.distance(view_focus) <= reach)
                    .collect();
                let step = if live {
                    dt.as_secs_f32() * fx_speed
                } else {
                    0.0
                };
                let clear = |p: Vec2| {
                    let tile = (p.x.floor() as i32, p.y.floor() as i32);
                    !scenery.occupied_at(tile) && !scenery.standing(tile).any(|s| s.tree)
                };
                let tame = |p: Vec2| {
                    towns
                        .iter()
                        .any(|c| c.distance(p) < ambient::wildlife::TAME)
                };
                self.ambient.wildlife.advance(
                    step,
                    view_focus,
                    view_distance,
                    heightmap,
                    clear,
                    tame,
                    &threats,
                );
                self.ambient.birds.advance(
                    step,
                    view_focus,
                    view_distance,
                    heightmap,
                    clear,
                    tame,
                    &threats,
                );
                let eyes = ambient::Eyes {
                    armies: &strangers,
                    fights: &fights,
                };
                let homes = folk::scene::homes(&self.ambient.hamlets, self.hamlet_memory.marks());
                let light = world.daylight();
                self.ambient.villagers.held =
                    folk::scene::held(self.parley.as_ref(), &homes, &self.ambient.hamlets, &yours);
                self.ambient.villagers.advance(
                    step,
                    view_focus,
                    view_distance,
                    &self.ambient.hamlets,
                    ambient::villagers::Day {
                        armies: &armies,
                        fights: &fights,
                        hour: folk::talk::Hour::of(light.light(), light.rising()),
                        weather: world.weather().kind,
                        stance: &|site, owner| folk::scene::stance(world, &homes, site, owner),
                        gone: &|site| homes[site].is_some_and(|h| h.razed),
                    },
                    |t| scenery.occupied_at(t),
                );
                self.ambient
                    .caravans
                    .advance(step, view_focus, view_distance, eyes, |t| {
                        scenery.occupied_at(t)
                    });
                // Carts by the stores, and between a far store and its hall.
                // (Buildings are the sites' business: `occupied_at` also
                // covers a margin round each, where the carts stand.)
                let mut sites = std::mem::take(&mut self.ambient.town.sites);
                self.town_sites(view_focus, &mut sites);
                self.ambient.town.advance(
                    step,
                    view_focus,
                    eyes,
                    heightmap,
                    &sites,
                    ambient::walkers::open_ground(heightmap, scenery),
                    |t| scenery.occupied_at(t),
                );
                self.ambient.town.sites = sites;
            } else {
                self.ambient.wildlife.hush();
                self.ambient.birds.hush();
                self.ambient.villagers.hush();
                self.ambient.caravans.hush();
                self.ambient.town.hush();
            }
        }
        // Rain, wind and the air's muffling are heard from the weather on
        // screen.
        if let Some(sounds) = &mut self.sounds {
            let (weather, fade) = self.atmosphere.weather();
            let (rain, muffle) = sounds::air_of(weather, fade);
            sounds.sky(rain, self.atmosphere.wind().length(), muffle);
        }
        let struck = self.atmosphere.take_strike();
        // The thunder that arrives is heard even with the flash out of
        // sight, but not while paused, behind the offline menu or in the
        // unit viewer.
        let thunder_volume = self.atmosphere.extra(atmosphere::Extra::ThunderVolume);
        while let Some(loud) = self.atmosphere.take_thunder() {
            if let Some(sounds) = &self.sounds
                && self.viewer.is_none()
                && !self.paused
                && !(self.menu_open && self.online.is_none())
            {
                sounds.thunder(loud, thunder_volume);
            }
        }
        // Rain and snow, the one weather clearing and the one coming in;
        // nobody is looking at the field behind the menu or in the unit
        // viewer.
        if self.viewer.is_none() && !(self.menu_open && self.online.is_none()) {
            let thin = if self.menu.settings().clarity {
                0.4
            } else {
                1.0
            };
            let wind = self.atmosphere.wind();
            // The flash lights the whole sky, but the bolt itself is left
            // out under Clarity (a bright line that blinks in an instant).
            if struck && fx_speed > 0.0 && !self.menu.settings().clarity {
                let (reveal, fog) = (self.reveal_all, &self.fog);
                let side = heightmap.tiles as f32;
                self.effects.strike(
                    view_focus,
                    view_distance,
                    self.view_heading(),
                    |p| heightmap.height_at(p.x, p.y),
                    |p| {
                        p.cmpge(Vec2::ZERO).all()
                            && p.cmplt(Vec2::splat(side)).all()
                            && (reveal || fog.sees_tile((p.x.floor() as i32, p.y.floor() as i32)))
                    },
                );
            }
            // Mist lies on the rivers and pools: not under Clarity, nor from
            // the saddle (a puff round the eye would fill the screen), and
            // only where the viewer sees the water.
            if !self.menu.settings().clarity && self.ride.is_none() {
                let (reveal, fog) = (self.reveal_all, &self.fog);
                let side = heightmap.tiles as f32;
                let eye = self.camera.eye();
                self.effects.mist(
                    dt.as_secs_f32() * fx_speed,
                    density,
                    // The realistic look's own mist (weather.wgsl) lies on the
                    // water already, without puffs that the banks cut.
                    (
                        if gc_render::draws_ground_fog(quality.tier) {
                            0.0
                        } else {
                            self.atmosphere.mist()
                        },
                        MIST_TINT,
                        wind,
                    ),
                    (view_focus, view_distance, Vec2::new(eye.x, eye.z)),
                    |p| heightmap.surface_at(p.x, p.y),
                    |p| {
                        p.cmpge(Vec2::splat(MIST_EDGE)).all()
                            && p.cmplt(Vec2::splat(side - MIST_EDGE)).all()
                            && heightmap.height_at(p.x, p.y)
                                < heightmap.water_at(p.x, p.y) + MIST_BANK
                            && (reveal || fog.sees_tile((p.x.floor() as i32, p.y.floor() as i32)))
                    },
                );
                // Gut Fog: a bank is a patch of the same mist, on any ground,
                // pale and sickly, that follows the bank as it drifts.
                // (The realistic look draws the banks as fog: `set_gut_fog`.)
                let banks = self.world.gut_fog().banks();
                if !banks.is_empty() && !gc_render::draws_ground_fog(quality.tier) {
                    let reach = gc_sim::gut_fog::BANK_TILES as f32;
                    let in_bank = |p: Vec2| {
                        (banks.iter())
                            .any(|b| p.distance_squared(from_fx_vec(b.at)) <= reach * reach)
                    };
                    self.effects.mist(
                        dt.as_secs_f32() * fx_speed,
                        density,
                        (banks.len() as f32, titan_ui::FOG_TINT, Vec2::ZERO),
                        (view_focus, view_distance, Vec2::new(eye.x, eye.z)),
                        |p| heightmap.surface_at(p.x, p.y),
                        |p| {
                            p.cmpge(Vec2::splat(MIST_EDGE)).all()
                                && p.cmplt(Vec2::splat(side - MIST_EDGE)).all()
                                && in_bank(p)
                                && (reveal
                                    || fog.sees_tile((p.x.floor() as i32, p.y.floor() as i32)))
                        },
                    );
                }
            }
            for (weather, amount) in [self.atmosphere.leaving(), self.atmosphere.weather()] {
                self.effects.weather(
                    dt.as_secs_f32() * fx_speed,
                    density * thin,
                    (weather, amount, wind),
                    view_focus,
                    view_distance,
                    |p| heightmap.surface_at(p.x, p.y),
                );
            }
        }
        // Woods on fire (the sim's burning tiles): a blaze on those the
        // viewer sees, near enough to matter, at most `MOST_FIRES_DRAWN` of
        // them (every so many across a big fire); its flames light the
        // ground.
        if fx_speed > 0.0 && !self.world.fires().is_empty() {
            let (reveal, fog) = (self.reveal_all, &self.fog);
            let fire_dt = dt.as_secs_f32() * fx_speed;
            let centre = |b: &gc_sim::Burn| Vec2::new(b.x as f32 + 0.5, b.y as f32 + 0.5);
            let near: Vec<_> = (self.world.fires().iter())
                .filter(|b| {
                    centre(b).distance_squared(view_focus) <= view_distance * view_distance
                        && (reveal || fog.sees_tile((b.x, b.y)))
                })
                .collect();
            // Thinned by a hash of the tile, so a big fire shows no stripes.
            let every = near.len().div_ceil(MOST_FIRES_DRAWN).max(1) as i32;
            for b in near {
                if (b.x * 7 + b.y * 13).rem_euclid(every) != 0 {
                    continue;
                }
                let at = centre(b);
                let tall = match b.growth {
                    gc_sim::Growth::Scrub => 0.8,
                    gc_sim::Growth::Thicket => 3.0,
                    _ => 2.4,
                };
                let ground = heightmap.height_at(at.x, at.y);
                self.effects
                    .blaze(glam::Vec3::new(at.x, ground, at.y), tall, fire_dt);
            }
        }
        // Jams set alight against a bridge's piers (docs/39, "Burning it"):
        // a low blaze on the water where the viewer sees them.
        if fx_speed > 0.0 {
            let (reveal, fog) = (self.reveal_all, &self.fog);
            let fire_dt = dt.as_secs_f32() * fx_speed;
            let standing = standing!(self);
            for p in self.world.flood().rivers().jam_fires() {
                let at = from_fx_vec(p);
                if at.distance_squared(view_focus) > view_distance * view_distance
                    || !(reveal || fog.sees_tile((at.x.floor() as i32, at.y.floor() as i32)))
                {
                    continue;
                }
                let water = standing.water_surface(at);
                self.effects
                    .blaze(glam::Vec3::new(at.x, water, at.y), 1.6, fire_dt);
            }
        }
        // Pools a tower's hit left (burning ground, acid), those the viewer
        // sees, fading out over their last second.
        if fx_speed > 0.0
            && let Some(pools) = self.world.structures().map(gc_sim::Structures::pools)
        {
            let (reveal, fog) = (self.reveal_all, &self.fog);
            let pool_dt = dt.as_secs_f32() * fx_speed;
            let fade = gc_sim::TICKS_PER_SECOND as f32;
            let reach = fx_to_f32(gc_sim::towers::POOL_REACH);
            for pool in pools {
                let at = from_fx_vec(pool.at);
                if at.distance_squared(view_focus) > view_distance * view_distance
                    || !(reveal || fog.sees_tile((at.x.floor() as i32, at.y.floor() as i32)))
                {
                    continue;
                }
                let strength = (f32::from(pool.left) / fade).min(1.0);
                let ground = heightmap.height_at(at.x, at.y);
                self.effects.pool(
                    glam::Vec3::new(at.x, ground, at.y),
                    reach,
                    pool.acid,
                    strength,
                    pool_dt,
                );
            }
        }
        self.draw_spells(dt.as_secs_f32() * fx_speed, viewing, &cull);
        let heightmap = &self.heightmap;
        let particles = self.effects.frame(
            dt.as_secs_f32() * fx_speed,
            density,
            view_focus,
            view_distance,
            |p| heightmap.height_at(p.x, p.y),
        );
        if self.effects.still() {
            self.renderer.clear_particles();
        }
        self.renderer.spawn_particles(&particles);
        // Lit windows and fires light the ground round them once it is
        // dark, but only those the viewer sees now (a point light, unlike a
        // particle, would show a fire in the fog), and not behind the unit
        // viewer or while a rejoining player's catch-up replays old fights.
        let mut glows = self.effects.take_glows();
        glows.extend(self.siege.take_glows());
        let (reveal, fog) = (self.reveal_all, &self.fog);
        let showing =
            self.viewer.is_none() && !(self.online.is_some() && self.menu.net().catching_up());
        if showing {
            lights::in_sight(&mut glows, |tile| reveal || fog.sees_tile(tile));
        } else {
            glows.clear();
        }
        // Bursts of light (Ultra) the viewer sees, with the same sight filter.
        let now_drawn = self.quality();
        let mut flashes = self.effects.take_flashes();
        let mut heats = self.effects.take_heats();
        let sees =
            |p: glam::Vec3| reveal || fog.sees_tile((p.x.floor() as i32, p.z.floor() as i32));
        if showing {
            flashes.retain(|f| sees(f.pos));
            heats.retain(|h| sees(h.pos));
            self.haze.add(flashes.iter().copied());
            // A burst of light is a flash in the eye: none under Clarity or
            // reduced shake, and the big ones are rationed (`Lights::flash`).
            let settings = self.menu.settings();
            if lights::flashes_lit(
                now_drawn.tier == gc_render::Tier::Ultra,
                settings.clarity,
                settings.reduced_shake,
            ) {
                self.lights.flash(flashes);
            }
        } else {
            heats.clear();
        }
        // The ground's memory (High and Ultra): the marks of the feet, blows,
        // blood and fires the viewer sees now. A stamp, like a light, would
        // show an army in the fog, so only those on a tile the viewer sees are
        // kept; the unit viewer and a rejoining player's catch-up make none.
        // The map follows the camera's focus; what it leaves behind is carried
        // into the per-tile scars.
        let mut stamps = self.effects.take_stamps();
        stamps.extend(self.siege.take_stamps());
        effects::in_sight_stamps(
            &mut stamps,
            showing,
            now_drawn.shed >= gc_render::SHED_MARKS_AT,
            |tile| reveal || fog.sees_tile(tile),
        );
        // (Nor does the past leave a second set of its marks.)
        if !staged {
            self.renderer
                .stamp_ground([view_focus.x, view_focus.y], &stamps);
            self.scars.resolve(&self.renderer.take_resolved_marks());
        }
        let lights = self.lights.frame(
            dt.as_secs_f32() * fx_speed,
            glows,
            view_focus,
            view_distance,
            ambient::touches::dusk_of(look.sun_dir().y),
            lights::light_cap(now_drawn.tier == gc_render::Tier::Ultra, now_drawn.shed),
        );
        self.renderer.set_lights(&lights);
        // The air over fires and blasts, bent in the composite (High and
        // Ultra; the renderer draws none under Clarity).
        let bent = self.haze.frame(
            dt.as_secs_f32() * fx_speed,
            &heats,
            view_focus,
            view_distance,
            self.menu.settings().reduced_shake,
        );
        self.renderer.set_distortions(&bent);
        let frame = FrameParams {
            view_proj,
            camera_pos: eye,
            time_seconds: match self.still_at {
                Some(_) => self.stats.frames as f32 / 30.0,
                None => self.atmosphere_seconds(),
            },
        };
        let render_from = Instant::now();
        let outcome = {
            profile::zone!("render");
            tagged_alloc::scope(Tag::Render, || {
                let (soldiers, batches) = match &self.art {
                    Some(a) => (a.soldiers.as_slice(), a.batches.as_slice()),
                    None => (&[][..], &[][..]),
                };
                self.renderer
                    .render(&frame, &self.instances, soldiers, batches)
            })
        };
        if self.opts_gpu_times {
            use frame_clock::Part;
            let (render, waited) = (render_from.elapsed(), self.renderer.waited());
            let clock = &mut self.stats.clock;
            clock.add(Part::Ticks, ticks_took);
            clock.add(Part::Scene, render_from - frame_from - ticks_took);
            clock.add(Part::Render, render.saturating_sub(waited));
            clock.add(Part::Wait, waited);
            clock.next(self.renderer.model_bytes_copied());
        }
        if outcome == gc_render::FrameOutcome::Skipped {
            self.resume_at = Some(Instant::now() + SKIPPED_FRAME_PAUSE);
        } else {
            self.updater.drew();
            self.choose_resolution();
            self.tell_graphics_status();
        }
        self.leave_stage();
        let left_out = self.renderer.stats().dropped;
        if left_out > 0 && !self.said_left_out {
            self.said_left_out = true;
            logln!(
                "grubcraft: a frame had no room for {left_out} figures, boxes or plants, so they \
                 were not drawn (the overlay counts them; said once a match)"
            );
        }
        profile::frame_mark();
        // The panel names the selection's formation, which orders, routs and
        // control groups change.
        let formation = self.selection_formation();
        if formation != self.shown_formation {
            self.shown_formation = formation;
            self.sandbox.dirty = true;
        }
        if self.sandbox.dirty {
            self.refresh_overlay();
        }

        self.stats.frames += 1;
        self.stats.window_frames += 1;
        if self.stats.window_start.elapsed() >= Duration::from_millis(500) {
            self.window.set_title(&self.stats_line());
            // The light panel's values ease as the air does.
            if self.atmosphere.panel_open() {
                self.sandbox.dirty = true;
            }
            // What the minds are thinking changes as the battle goes.
            if !self.minds.is_empty() || self.battle.is_some() {
                self.sandbox.dirty = true;
            }
            if self.overlay || self.sandbox.dirty {
                self.refresh_overlay();
            }
            self.stats.window_frames = 0;
            self.stats.window_start = Instant::now();
            self.stats.frame_max = Duration::ZERO;
            self.stats.tick_time = Duration::ZERO;
            self.stats.tick_max = Duration::ZERO;
            self.stats.ticks = 0;
            self.stats.tick_waited = Duration::ZERO;
            self.stats.ai_time = Duration::ZERO;
        }
    }

    /// The music theme to play: the played side's faction's in a match, the
    /// menus' otherwise. The faction is worked out when a match starts or
    /// the side changes, since finding it may scan every regiment.
    fn music_theme(&mut self) -> u8 {
        if !self.match_started {
            return gc_audio::SoundId::MENU_THEME;
        }
        let side = self.sandbox.side;
        // A Siege plays the theme of its act: it grows as the attackers take
        // the ground, and never falls back when a holding is retaken.
        if let Some(view) = self.world.siege_view() {
            let act = siege_ui::siege_act(self.world.holdings(), |p| view.attacks(p));
            let reached = gc_audio::SoundId::siege_theme(act);
            let theme = self.theme_of_side.map_or(reached, |(_, t)| t.max(reached));
            self.theme_of_side = Some((side, theme));
            return theme;
        }
        match self.theme_of_side {
            Some((of, theme)) if of == side => theme,
            _ => {
                let theme = self.faction_of(side).index() as u8;
                // An empty side (a fresh sandbox) is only guessed at: the
                // guess is not kept, so its first regiment sets the theme.
                let known = self
                    .parties
                    .get(side as usize)
                    .is_some_and(|p| p.faction.is_some())
                    || self.world.regiments.iter().any(|r| r.owner == side);
                if known {
                    self.theme_of_side = Some((side, theme));
                }
                theme
            }
        }
    }

    /// Once a frame: reopen a lost sound output, log what the GPU driver
    /// reported, and if the GPU is gone (nothing can be drawn any more) save
    /// the battle and leave.
    fn check_devices(&mut self) {
        for message in self.renderer.take_gpu_messages() {
            logln!("grubcraft: {message}");
        }
        // The music: the faction's theme in a match (the pause menu keeps
        // it), the neutral one in the main menu.
        let theme = self.music_theme();
        let winding = (self.watching.as_ref()).is_some_and(|w| w.winding.is_some());
        if let Some(sounds) = &mut self.sounds {
            sounds.reopen_if_lost();
            // The menu hushes the wind and the fighting.
            sounds.set_live(self.match_started && !self.menu_open);
            sounds.set_paused(self.paused || winding);
            sounds.set_theme(theme);
        }
        if self.renderer.device_lost() {
            // Quitting saves the battle (`App::exiting`).
            logln!("grubcraft: the GPU is gone; saving the battle and quitting");
            self.quit = true;
        }
    }
}

fn main() {
    gc_platform::diag::attach_terminal();
    // The new look comes with its art: a build that lists none has only the
    // older models, which the painted look was made for.
    gc_render::set_realistic(!gc_art::files::list().is_empty());
    let opts = parse_args();
    if let Some(dir) = gc_ui::settings::app_dir() {
        gc_platform::diag::init(&dir);
    }
    gc_platform::diag::set_context("build", online::version());
    if opts.update {
        std::process::exit(updater::update_from_command_line());
    }
    if let Some(zip) = &opts.apply_update {
        std::process::exit(updater::apply_from_command_line(zip));
    }
    profile::start();
    let event_loop = match EventLoop::new() {
        Ok(el) => el,
        Err(e) => {
            gc_platform::diag::alert(&format!("Grubcraft could not open a window: {e}"));
            std::process::exit(1);
        }
    };
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        opts: Some(opts),
        ..Default::default()
    };
    app.memory_timeline.mark("process start");
    if let Err(e) = event_loop.run_app(&mut app) {
        gc_platform::diag::alert(&format!("Grubcraft stopped: {e}"));
        std::process::exit(1);
    }
}

#[cfg(test)]
mod lod_tests {
    use super::*;

    #[test]
    fn look_angles_fill_the_byte_and_stop_at_its_ends() {
        assert_eq!(
            look_angle(std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2),
            127
        );
        assert_eq!(look_angle(-9.0, 1.0), -127);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_codes_are_the_grids_keys() {
        for (i, code) in GRID_CODES.iter().enumerate() {
            let action = gc_ui::keys::Action::slot(i);
            assert_eq!(format!("{code:?}"), action.default_key());
        }
    }

    #[test]
    fn about_a_quarter_of_the_soldiers_carry_a_torch() {
        let bearers = (0..1000)
            .filter(|i| torch_bearer(*i as f32 / 1000.0))
            .count();
        assert!((200..=300).contains(&bearers), "{bearers}");
    }
}
