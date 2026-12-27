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
//! has Q (move), T (attack; on open ground it advances) and G (advance), each
//! followed by a left-click, and R (formation). Hold Shift on a right-click
//! (or the click after Q, T or G) to queue the order after the ones a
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
//! regiment's route shows as a dotted line, and \ shows the ground no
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
//! Camera: W A S D / arrow keys / screen edges / two-finger scroll pan; mouse wheel or
//! pinch zooms; Alt + middle-drag, two-finger rotate, or `,` and `.` turn the view;
//! middle-click or Home resets the rotation; ` (backquote) or F11 toggles the
//! dev overlay and prints memory by subsystem;
//! ;, with a regiment selected, rides with it: the camera hangs just above
//! head height behind its rear ranks, looking where it faces, so you feel
//! you are in the line, and selecting and ordering work as usual (in a
//! replay too). ; or Esc again, or any pan, zoom or rotate (W A S D, arrow keys,
//! screen edges, scrolling, the wheel, a pinch or twist, middle-drag, a click
//! on the minimap), brings back the bird's-eye view over that regiment. A
//! regiment that shatters or is destroyed hands the view back by itself; a
//! routing one is still followed;
//! Esc leaves placing, the stats panel or the credits, and otherwise opens
//! the menu.
//!
//! Flags: `--sandbox` starts on an empty field; `--battle
//! recruit|veteran|general|warlord` starts a Field Battle against one computer
//! player of that level (with `--players N`, against N - 1 of them, each for
//! themselves); `--conquest ribcage_pass|four_teeth|land-mixed|...` starts
//! Conquest on that map (a shipped map's file or a lobby map's name), every
//! other start held by an idle side; `--host` opens a LAN lobby at once and
//! `--join ADDRESS` joins one; `--no-menu` skips the main menu (`--frames`
//! implies it, `--menu` overrides); `--seed N` picks the map seed the Host a
//! game card and a `--battle` start on; `--frames N` quits after N frames and
//! prints a final stats line (for measuring memory on real machines);
//! `--hidden-frames N` (2 or more) leaves the last N of them undrawn, as for a
//! hidden window, and prints how much the process grew meanwhile; `--map
//! NAME|FILE` opens on a shipped map (`ribcage_pass`, `four_teeth`) or a map
//! file instead of the seeded map, to look round it in the sandbox (Field
//! Battles, replays and network matches still play on seeded maps, and switch
//! to one); `--quality battery|balanced|high|ultra` draws this run at that
//! Graphics preset instead of the saved one (not saved: it is for measuring and
//! for screenshots, docs/31-surface-detail.md); `--no-governor` keeps High and
//! Ultra from shedding looks when the frames lag (docs/12-performance.md, "The
//! governor"), for screenshots on a slow GPU; `--overlay` starts with the dev
//! overlay shown; `--no-audio` never opens the sound card; `--no-shadows`,
//! `--no-glow` and `--no-aa` turn off the sun's shadows, the glow around bright
//! light and the anti-aliasing, and `--no-kept-ground` works the ground out
//! afresh every frame even while the camera holds still (to measure what
//! keeping it saves); `--no-still-cache` poses the settled dead and the
//! buildings every frame like anyone else (to compare, and to measure what
//! keeping their meshes saves); `--no-caster-sweep` poses and draws every
//! soldier in the sun's square as one on screen, not only those whose shadow
//! reaches the view (to compare); `--ultra-relief on|off` turns Ultra's relief
//! from the textures' heights (parallax near the eye, cavity occlusion, rock
//! relief) off to compare it in a screenshot (on by default, no effect below
//! Ultra); `--ultra-detail on|off` the same for Ultra's 512 px detail over
//! buildings and units; `--ultra-shadows on|off` the same for Ultra's near
//! shadow map, contact-hardening edges and the sun's light in the air (High's
//! shadows when off); `--haze on|off` the same for the heat haze and shock
//! rings; `--filmic on|off` the same for High and Ultra's hue-keeping film
//! curve and grade table (the plain curve when off; the tuning panel, F10, has
//! the same switch); `GC_MIST_HOUR=H` (a dev knob) lays the mist that hour of
//! the day would (6 is the dawn's thickest); `GC_EYE_NUDGE=DX,DZ` (tiles, a dev
//! knob) moves a hero's first-person eye by that much, to see the parallax
//! shift between two frames;
//! `GC_SHOWROOM_VIEW=SCALE[,YAW[,PITCH[,DX[,DZ[,DY]]]]]` (a dev knob) closes
//! the showroom's camera in on a wall, a roof or an arm (docs/31, "Ultra
//! textures, stage 4"); `--latency 1|2|3` sets frames in flight;
//! `--render-scale F` renders at a fraction of the window's pixels; `--draw
//! all|terrain|blocks|none` turns parts of the frame off to measure what they
//! cost; `--lod 0..3` draws every soldier at one level of detail, to inspect
//! it; `--showroom all|buildings|NAME[,NAME...]` stands the named models (names
//! as in `assets-src/models.ron` and `assets-src/buildings/*.ron`; `all` is
//! every soldier, `buildings` every building stage) in a row on an empty field
//! under a fixed camera, cycling through idle, walk, attack and death, and
//! `--showroom-clip
//! idle|walk|attack|shoot|cheer|die|march|look|kill|finish|blows|reel` holds
//! one clip instead (`march` walks with the attack on the upper body, `look`
//! idles looking round, `kill` plays a half of a matched kill over and over,
//! `finish` a finisher, `blows` a soldier's blows of a fight in turn, `reel`
//! the ways a regiment reels); `--viewer NAME|start` opens the Unit viewer
//! (main menu) on the named unit, or on the first unit with a model;
//! `--fx-demo` sets off every particle effect at the camera's focus in slow
//! motion, and `--fx-still` freezes them at several ages, to look at them.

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
mod block_stance;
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
mod column;
#[cfg(test)]
mod companies_golden;
mod company_ui;
mod conquest;
mod conquest_ai;
mod conquest_card;
#[cfg(test)]
mod conquest_golden;
#[cfg(test)]
mod conquest_soak;
mod convert;
mod council_ui;
mod credits;
mod creeps;
#[cfg(test)]
mod dam_golden;
mod dam_kit;
mod data;
mod dev_views;
mod director;
mod ditch_kit;
mod draw_buildings;
mod draw_field;
mod draw_life;
mod draw_spells;
mod drawn_tool;
#[cfg(test)]
mod duels;
mod effects;
#[cfg(test)]
mod faction_golden;
mod faction_powers;
mod field;
#[cfg(test)]
mod field_balance;
#[cfg(test)]
mod field_heroes_golden;
mod fields;
mod fog;
mod folk;
mod footprints;
mod fortress;
mod frame;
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
mod pacing;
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
mod standards;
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
use gc_platform::tagged_alloc::TaggedAlloc;
use gc_render::{BoxInstance, Renderer, UiQuad};
use gc_sim::arrange::Army;
use gc_sim::formation::GroupMember;
use gc_sim::scenario::Drill;
use gc_sim::{
    BuildingId, COLUMN_DEFENCE, COLUMN_FILES, Capacities, Formation, LOOSE_DEFENCE, PlayerCommand,
    PlayerId, RegimentHandle, TIGHT_DEFENCE, UnitId, WEDGE_DEFENCE, WEDGE_RANKS, World,
};
use gc_ui::lobby::MatchStart;
use gc_ui::{Menu, Ui, UiInput};
use glam::Vec2;
use winit::dpi::PhysicalPosition;
use winit::event_loop::{ControlFlow, EventLoop};
use winit::keyboard::KeyCode;
use winit::window::Window;

use art::Art;
use camera::{FollowCamera, RtsCamera};
use convert::{drawn_position, from_fx_vec, fx_to_f32, fx_vec, spread_hash, to_fx};
use gc_map::Map;
use map_keys::{MapKey, make_map};
use match_setup::{MatchKind, Play, Recording, Restaging, UnitTable, Watching};
use options::{by_name, parse_args};
use puppets::Puppets;
use selection::Picked;
use startup::{App, HiddenCheck, MemoryTimeline};

use block_stance::{attacker_of, swing};
use standards::{army_label, lying_bodies, push_edges, push_standard};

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
/// Tiles from the camera's focus a storm's bolt is seen flash and heard.
const THUNDER_REACH: f32 = 160.0;
/// A side's general (see `gc_sim::generals`) stands this much taller than
/// his men, in his side's colour lightened by `standards::GENERAL_LIGHT`.
const GENERAL_SCALE: f32 = 1.15;
/// Commander View: past this camera distance soldiers give way to one
/// banner block per regiment, and come back below the second distance.
const COMMANDER_IN: f32 = 175.0;
const COMMANDER_OUT: f32 = 160.0;
/// The pole of its banner, in tiles.
const COMMANDER_POLE: [f32; 3] = [0.3, 5.0, 0.3];
/// How often the dead are counted for ruined hamlets and the crows'
/// bodies, in seconds of effects time.
const RUIN_CHECK: f32 = 1.0;
/// An army's one standard (docs/42, "Standing armies"): a tall pole at
/// its middle with a wide flag, and a bar on the flag for each step of its
/// number (the key it is on).
const ARMY_POLE: [f32; 3] = [0.25, 7.0, 0.25];
const ARMY_FLAG: [f32; 3] = [3.2, 2.0, 0.2];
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
/// Thickness of the ground plate drawn under a selected regiment.
const PLATE_HEIGHT: f32 = 0.05;

/// The command grid's default keys, slot by slot (`gc_ui::keys::Action`).
const GRID_CODES: [KeyCode; gc_ui::hud::GRID_SLOTS] = [
    KeyCode::KeyQ,
    KeyCode::KeyT,
    KeyCode::KeyE,
    KeyCode::KeyR,
    KeyCode::KeyG,
    KeyCode::KeyH,
    KeyCode::KeyY,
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
/// How bright a Reliquary's reach rings are.
const RELIQUARY_RING_GLOW: u8 = 110;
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
/// Dots along a selected regiment's route: spacing and size, in tiles.
const ROUTE_DOT_SPACING: f32 = 1.2;
const ROUTE_DOT: [f32; 3] = [0.22, 0.04, 0.22];
const ROUTE_END: [f32; 3] = [0.7, 0.05, 0.7];
const MAX_ROUTE_DOTS: usize = 400;
/// Colour of ground no regiment can cross, when shown (\).
const BLOCKED_COLOR: [u8; 4] = [70, 16, 22, 0];
const BLOCKED_MARK: [f32; 3] = [0.3, 0.04, 0.3];
/// Raised a little so steep ground doesn't hide it.
const BLOCKED_LIFT: f32 = 0.1;
/// A building `--siege` puts up: its name, where (from the camera's focus),
/// and its attackers: unit, and how far across and south of it they start.
type SceneBuilding = (&'static str, Vec2, &'static [(&'static str, f32, f32)]);

/// How far off `--siege` looks at its siege.
const SIEGE_SCENE_DISTANCE: f32 = 42.0;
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
    /// The shimmer over fires and the rings from blasts.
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
    /// Soldier models; None if the art could not be read (boxes then).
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
    /// [`startup::SKIPPED_FRAME_PAUSE`]).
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
    /// The frame-time governor (`resolution::Governor`), the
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
    /// Marks over ground no regiment can cross, and whether to show them (\).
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

impl Sandbox {
    fn new(placing: bool) -> Sandbox {
        Sandbox {
            side: HUMAN,
            placing,
            unit: 0,
            count: 1,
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

/// What the sandbox tools are doing.
struct Sandbox {
    /// The side you select and order (Tab).
    side: PlayerId,
    /// Left-click places regiments of `unit` instead of selecting (B).
    placing: bool,
    /// The type placed and tuned ([ and ]).
    unit: UnitId,
    /// Regiments a click puts down, side by side.
    count: usize,
    /// Left-click places buildings of `building` instead of selecting (K);
    /// [ and ] then choose the building.
    building_tool: bool,
    /// Quarter turns clockwise the building being placed is turned (kept
    /// from one placing to the next).
    building_turn: u8,
    building: BuildingId,
    /// What the panel shows: its own text, the stats panel (') or the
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
    use crate::frame::look_angle;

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
    use crate::frame::torch_bearer;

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
