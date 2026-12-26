//! The command line: the flags and their rules, and the usage message.

use gc_assets::model::LODS;
use gc_render::RendererOptions;
use gc_ui::lobby::MatchStart;

use crate::{camera, conquest, fx_demo, models, showroom};

pub(crate) struct Options {
    pub(crate) seed: u64,
    /// Whether `--seed` was given: the menu starts on it, else on new land.
    pub(crate) seed_given: bool,
    /// A described map to open on (`--map`) instead of the seeded one.
    pub(crate) map: Option<gc_map::MapDef>,
    /// Start on an empty field with nobody moving on their own.
    pub(crate) sandbox: bool,
    /// Time each pass on the GPU and print the averages at exit
    /// (`--gpu-times`, with `--frames`).
    pub(crate) gpu_times: bool,
    /// Never shed looks to hold the frame time (`--no-governor`), for
    /// screenshots and measurements on a GPU too slow to hold them.
    pub(crate) no_governor: bool,
    /// Draw this run at this Graphics preset (`--quality`) instead of the
    /// saved one; it is never saved.
    pub(crate) quality: Option<gc_ui::settings::GraphicsPreset>,
    /// Draw the world at this share of the window's resolution
    /// (`--world-scale`) rather than letting the graphics preset choose.
    pub(crate) world_scale: Option<f32>,
    pub(crate) frames: Option<u64>,
    /// Leave the last this many of the `--frames` undrawn, as for a hidden
    /// window (`--hidden-frames N`; see `Running::hide_window_for_check`).
    pub(crate) hidden_frames: Option<u64>,
    pub(crate) overlay: bool,
    /// Whether to open on the main menu. Defaults to yes, except for
    /// `--frames` runs, which measure the sandbox itself.
    pub(crate) menu: Option<bool>,
    pub(crate) audio: bool,
    /// Start straight into a Field Battle against one AI of this level.
    pub(crate) battle: Option<u8>,
    /// With `--battle`: how many play, each for themselves (2 to 6).
    pub(crate) players: usize,
    /// Start straight into Conquest on this lobby Conquest map.
    pub(crate) conquest: Option<usize>,
    /// Open a LAN lobby at once (`--host`), or join one (`--join ADDRESS`
    /// or join code), with `--password` if it has one.
    pub(crate) host: bool,
    pub(crate) join: Option<String>,
    pub(crate) password: String,
    /// Panic once the game has started, to check that a crash report is
    /// written (`--crash-test`).
    pub(crate) crash_test: bool,
    /// Swap this downloaded zip into the install and quit, as the main
    /// menu's Update does (`--apply-update ZIP`; CI tests the swap with it).
    pub(crate) apply_update: Option<std::path::PathBuf>,
    /// Update to the newest build, as the main menu does, start it and quit
    /// (`--update`).
    pub(crate) update: bool,
    /// Draw every soldier at this level of detail (`--lod N`).
    pub(crate) lod: Option<usize>,
    /// Stand these models in a row to look at (`--showroom`), doing this
    /// (`--showroom-clip`).
    pub(crate) showroom: Option<Vec<usize>>,
    /// Open this recorded battle at once, as a film (`--watch FILE`).
    pub(crate) watch: Option<std::path::PathBuf>,
    /// The time of day and the sky a `--battle` or `--conquest` is played
    /// in, as the lobby would set them (`--time-of-day`, `--sky`).
    time_of_day: Option<gc_ui::lobby::TimeOfDay>,
    sky: Option<gc_ui::lobby::WeatherSetting>,
    /// The Omen a `--conquest` is played under (`--omen NAME`).
    omen: Option<gc_ui::omens::OmenSetting>,
    pub(crate) showroom_clip: Option<showroom::Clip>,
    /// Open the unit viewer at start (`--viewer`): on this unit, or the
    /// first one for "start".
    pub(crate) viewer: Option<String>,
    /// The light and grade every match opens with (`--look golden-hour`), in
    /// place of the lobby's time of day; F9 cycles it.
    pub(crate) look: Option<gc_render::LookPreset>,
    /// The weather every match opens in (`--weather rain|snow|fog`); F12
    /// steps through them.
    pub(crate) weather: Option<gc_render::Weather>,
    /// The season the land is drawn in (`--season spring|summer|autumn|
    /// winter`), whatever the match's year: the picture only.
    pub(crate) season: Option<f32>,
    /// A land whose air lights the whole map (`--air waste`).
    pub(crate) air: Option<gc_map::def::Land>,
    /// How far the camera starts from the ground (`--distance 14..260`).
    pub(crate) distance: Option<f32>,
    /// Set off every effect at the camera's focus (`--fx-demo`, or
    /// `--fx-still` to stop time).
    pub(crate) fx: Option<fx_demo::Mode>,
    /// Open on a siege staged in the sandbox, to look at (`--siege`).
    pub(crate) siege: bool,
    /// Open on regiments marching through every gate in the sandbox,
    /// looking at the `n`th (`--gate-march n`, 0 to 5).
    pub(crate) gate_march: Option<usize>,
    /// `--wall-scene`: a Stone Wall south of a hall, archers manning it.
    pub(crate) wall_scene: bool,
    pub(crate) bridge_scene: bool,
    /// Fell the trees round the camera's focus a few seconds in
    /// (`--fell-demo`), to look at them coming down.
    pub(crate) fell_demo: bool,
    /// Look at the first hamlet (`--hamlet-demo`).
    pub(crate) hamlet_demo: bool,
    pub(crate) render: RendererOptions,
}

impl Options {
    /// What a launch with no flags gets.
    fn new() -> Options {
        Options {
            seed: gc_ui::lobby::DEFAULT_MAP_SEED,
            seed_given: false,
            map: None,
            sandbox: false,
            frames: None,
            hidden_frames: None,
            overlay: false,
            gpu_times: false,
            no_governor: false,
            quality: None,
            world_scale: None,
            menu: None,
            audio: true,
            battle: None,
            players: 2,
            time_of_day: None,
            omen: None,
            sky: None,
            conquest: None,
            host: false,
            join: None,
            password: String::new(),
            crash_test: false,
            apply_update: None,
            update: false,
            lod: None,
            showroom: None,
            watch: None,
            showroom_clip: None,
            viewer: None,
            look: None,
            weather: None,
            season: None,
            air: None,
            distance: None,
            fx: None,
            siege: false,
            gate_march: None,
            wall_scene: false,
            bridge_scene: false,
            fell_demo: false,
            hamlet_demo: false,
            render: RendererOptions::default(),
        }
    }

    /// The flags that start a match (or a scene in one) at launch.
    fn starts_a_match(&self) -> bool {
        self.sandbox
            || self.battle.is_some()
            || self.conquest.is_some()
            || self.watch.is_some()
            || self.siege
            || self.wall_scene
            || self.bridge_scene
            || self.gate_march.is_some()
    }

    /// Why the flags given cannot go together, if they cannot.
    fn conflict(&self) -> Option<&'static str> {
        // The hidden frames are the last of `--frames`, after at least one
        // drawn, and there are two of them at least: one reading is taken as
        // the window hides and another halfway through.
        if let Some(n) = self.hidden_frames
            && (n < 2 || self.frames.is_none_or(|frames| n >= frames))
        {
            return Some("--hidden-frames N needs N of 2 or more and --frames greater than N");
        }
        // The showroom is not a match: nothing to fight, host or join.
        if self.showroom.is_some() && (self.starts_a_match() || self.host || self.join.is_some()) {
            return Some("--showroom starts no match");
        }
        // The viewer is over the menu: it is not a match, or the showroom.
        if self.viewer.is_some()
            && (self.starts_a_match()
                || self.host
                || self.join.is_some()
                || self.showroom.is_some())
        {
            return Some("--viewer opens over the main menu, not a match or the showroom");
        }
        None
    }
}

pub(crate) fn parse_args() -> Options {
    let mut opts = Options::new();
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--overlay" {
            opts.overlay = true;
            continue;
        }
        if flag == "--gpu-times" {
            opts.gpu_times = true;
            continue;
        }
        if flag == "--no-governor" {
            opts.no_governor = true;
            continue;
        }
        if flag == "--menu" || flag == "--no-menu" {
            opts.menu = Some(flag == "--menu");
            continue;
        }
        if flag == "--sandbox" {
            opts.sandbox = true;
            continue;
        }
        if flag == "--wall-scene" {
            opts.wall_scene = true;
            opts.menu = Some(false);
            continue;
        }
        if flag == "--bridge-scene" {
            opts.bridge_scene = true;
            opts.menu = Some(false);
            continue;
        }
        if flag == "--siege" {
            opts.siege = true;
            opts.menu = Some(false);
            continue;
        }
        if flag == "--host" {
            opts.host = true;
            continue;
        }
        if flag == "--fx-demo" || flag == "--fx-still" || flag == "--marks-demo" {
            opts.fx = Some(match flag.as_str() {
                "--fx-demo" => fx_demo::Mode::Live,
                "--marks-demo" => fx_demo::Mode::Marks,
                _ => fx_demo::Mode::Still,
            });
            continue;
        }
        if flag == "--hamlet-demo" {
            opts.hamlet_demo = true;
            continue;
        }
        if flag == "--fell-demo" {
            opts.fell_demo = true;
            continue;
        }
        if flag == "--update" {
            opts.update = true;
            continue;
        }
        if flag == "--crash-test" {
            opts.crash_test = true;
            continue;
        }
        if flag == "--no-audio" {
            opts.audio = false;
            continue;
        }
        if flag == "--no-shadows" {
            opts.render.shadows = false;
            continue;
        }
        if flag == "--no-aa" {
            opts.render.msaa = 1;
            continue;
        }
        if flag == "--no-kept-ground" {
            opts.render.keep_ground = false;
            continue;
        }
        if flag == "--no-still-cache" {
            opts.render.keep_still = false;
            continue;
        }
        if flag == "--no-caster-sweep" {
            opts.render.sweep_casters = false;
            continue;
        }
        if flag == "--ultra-relief" {
            // `on` or `off`; a value that is neither is a usage error.
            match args.next().as_deref() {
                Some("on") => opts.render.ultra_relief = true,
                Some("off") => opts.render.ultra_relief = false,
                _ => usage(),
            }
            continue;
        }
        if flag == "--ultra-shadows" {
            // `on` or `off`; a value that is neither is a usage error.
            match args.next().as_deref() {
                Some("on") => opts.render.ultra_shadows = true,
                Some("off") => opts.render.ultra_shadows = false,
                _ => usage(),
            }
            continue;
        }
        if flag == "--haze" {
            match args.next().as_deref() {
                Some("on") => opts.render.haze = true,
                Some("off") => opts.render.haze = false,
                _ => usage(),
            }
            continue;
        }
        if flag == "--ultra-detail" {
            match args.next().as_deref() {
                Some("on") => opts.render.ultra_detail = true,
                Some("off") => opts.render.ultra_detail = false,
                _ => usage(),
            }
            continue;
        }
        if flag == "--filmic" {
            match args.next().as_deref() {
                Some("on") => opts.render.filmic = true,
                Some("off") => opts.render.filmic = false,
                _ => usage(),
            }
            continue;
        }
        if flag == "--no-glow" {
            opts.render.glow = false;
            continue;
        }
        let value = args.next().unwrap_or_default();
        let ok = match flag.as_str() {
            "--seed" => match value.parse() {
                Ok(v) => {
                    (opts.seed, opts.seed_given) = (v, true);
                    true
                }
                Err(_) => false,
            },
            "--players" => match value.parse() {
                Ok(v @ 2..=6) => {
                    opts.players = v;
                    true
                }
                _ => false,
            },
            "--map" => {
                let def = gc_map::shipped(&value)
                    .map_or_else(|| gc_map::MapDef::load(std::path::Path::new(&value)), Ok);
                if let Err(e) = &def {
                    eprintln!("--map {value}: not a shipped map, and {e}");
                }
                opts.map = def.ok();
                opts.map.is_some()
            }
            "--join" => {
                opts.join = Some(value);
                true
            }
            "--apply-update" => {
                opts.apply_update = Some(value.into());
                true
            }
            "--password" => {
                opts.password = value;
                true
            }
            "--frames" => value.parse().map(|v| opts.frames = Some(v)).is_ok(),
            "--hidden-frames" => value.parse().map(|v| opts.hidden_frames = Some(v)).is_ok(),
            "--gate-march" => value
                .parse()
                .map(|v| {
                    opts.gate_march = Some(v);
                    opts.menu = Some(false);
                })
                .is_ok(),
            "--conquest" => {
                let choice = conquest::choice_of(&value);
                choice.map(|c| opts.conquest = Some(c)).is_some()
            }
            "--battle" => {
                let level = gc_ui::lobby::AI_LEVELS
                    .iter()
                    .position(|l| l.eq_ignore_ascii_case(&value));
                level.map(|l| opts.battle = Some(l as u8)).is_some()
            }
            "--latency" => match value.parse() {
                Ok(v @ 1..=3) => {
                    opts.render.frame_latency = v;
                    true
                }
                _ => false,
            },
            "--quality" => gc_ui::settings::GraphicsPreset::ALL
                .into_iter()
                .find(|g| g.name().eq_ignore_ascii_case(value.trim()))
                .map(|g| opts.quality = Some(g))
                .is_some(),
            "--world-scale" => match value.parse::<f32>() {
                Ok(v) if (gc_render::MIN_WORLD_SCALE..=1.0).contains(&v) => {
                    opts.world_scale = Some(v);
                    true
                }
                _ => false,
            },
            "--render-scale" => match value.parse::<f32>() {
                Ok(v) if (0.25..=1.0).contains(&v) => {
                    opts.render.render_scale = v;
                    true
                }
                _ => false,
            },
            "--lod" => match value.parse() {
                Ok(v) if v < LODS => {
                    opts.lod = Some(v);
                    true
                }
                _ => false,
            },
            "--watch" if !value.trim().is_empty() => {
                opts.watch = Some(value.trim().into());
                true
            }
            "--showroom" if !value.trim().is_empty() => {
                opts.showroom = Some(showroom_models(&value));
                true
            }
            "--viewer" if !value.trim().is_empty() => {
                opts.viewer = Some(value.trim().to_string());
                true
            }
            "--time-of-day" => by_name(
                &gc_ui::lobby::TimeOfDay::ALL,
                gc_ui::lobby::TimeOfDay::name,
                &value,
            )
            .map(|t| opts.time_of_day = Some(t))
            .is_some(),
            "--omen" => by_name(
                &gc_ui::omens::OmenSetting::ALL,
                gc_ui::omens::OmenSetting::name,
                &value,
            )
            .map(|o| opts.omen = Some(o))
            .is_some(),
            "--sky" => by_name(
                &gc_ui::lobby::WeatherSetting::ALL,
                gc_ui::lobby::WeatherSetting::name,
                &value,
            )
            .map(|w| opts.sky = Some(w))
            .is_some(),
            "--look" => gc_render::LookPreset::from_name(&value)
                .map(|p| opts.look = Some(p))
                .is_some(),
            "--weather" => gc_render::Weather::from_name(&value)
                .map(|w| opts.weather = Some(w))
                .is_some(),
            "--season" => gc_sim::sky::Season::from_name(&value)
                .map(|s| opts.season = Some(s as usize as f32 + 0.5))
                .is_some(),
            "--air" => gc_map::def::Land::ALL
                .into_iter()
                .find(|l| format!("{l:?}").eq_ignore_ascii_case(value.trim()))
                .map(|l| opts.air = Some(l))
                .is_some(),
            "--distance" => match value.parse::<f32>() {
                Ok(v) if (camera::MIN_DISTANCE..=camera::MAX_DISTANCE).contains(&v) => {
                    opts.distance = Some(v);
                    true
                }
                _ => false,
            },
            "--showroom-clip" => showroom::Clip::parse(&value)
                .map(|c| opts.showroom_clip = Some(c))
                .is_some(),
            "--draw" => {
                let (terrain, blocks) = match value.as_str() {
                    "all" => (true, true),
                    "terrain" => (true, false),
                    "blocks" => (false, true),
                    "none" => (false, false),
                    _ => usage(),
                };
                opts.render.draw_terrain = terrain;
                opts.render.draw_blocks = blocks;
                true
            }
            _ => false,
        };
        if !ok {
            usage();
        }
    }
    if opts.showroom_clip.is_some() && opts.showroom.is_none() {
        usage();
    }
    if let Some(why) = opts.conflict() {
        eprintln!("{why}");
        usage();
    }
    if opts.showroom.is_some() {
        // The showroom goes straight into the field.
        opts.menu = Some(false);
    }
    if opts.viewer.is_some() {
        opts.menu = Some(true);
    }
    opts
}

/// The models `--showroom` names, or exit with the valid names listed.
fn showroom_models(spec: &str) -> Vec<usize> {
    let loaded = models::load_all().unwrap_or_else(|e| {
        eprintln!("grubcraft: {e}");
        std::process::exit(1);
    });
    let models = loaded.models().unwrap_or_else(|| {
        eprintln!("grubcraft: --showroom: the art files are missing");
        std::process::exit(1);
    });
    showroom::choose(spec, &models).unwrap_or_else(|unknown| {
        let names: Vec<&str> = models
            .models
            .iter()
            .map(gc_assets::model::ModelRecord::name)
            .collect();
        eprintln!(
            "grubcraft: --showroom: no model named {unknown:?}; the models are all, or any of: {}",
            names.join(", ")
        );
        std::process::exit(2);
    })
}

fn usage() -> ! {
    eprintln!(
        "usage: grubcraft [--menu|--no-menu] [--sandbox] [--battle recruit|veteran|general|warlord [--players 2-6]] [--conquest ribcage_pass|four_teeth|land-random|land-mixed|classic-wild|...] [--host] [--join ADDRESS] [--seed N] [--map NAME|FILE] [--frames N] [--hidden-frames N] [--overlay] [--no-audio] [--no-shadows] [--no-glow] [--no-aa] [--no-kept-ground] [--no-still-cache] [--no-caster-sweep] [--ultra-relief on|off] [--ultra-detail on|off] [--ultra-shadows on|off] [--haze on|off] [--filmic on|off] [--latency 1|2|3] \
         [--render-scale 0.25..1] [--world-scale 0.5..1] [--quality battery|balanced|high|ultra] [--gpu-times] [--no-governor] [--draw all|terrain|blocks|none] [--lod 0..3] [--look noon|golden-hour|overcast|storm|dusk|night] [--weather clear|rain|snow|fog] [--season spring|summer|autumn|winter] [--time-of-day golden-hour|noon|dusk|overcast|night] [--sky fair|changing|rain|snow|fog] [--omen by-lot|long-night|dry-year|...] [--air meadow|forest|fen|highland|waste|valley] [--distance 14..260] [--showroom all|buildings|NAME[,NAME...]] [--showroom-clip idle|walk|attack|shoot|cheer|die|march|look|kill|finish|blows|reel] [--viewer NAME|start] [--watch REPLAY_FILE] [--fx-demo] [--fx-still] [--marks-demo] [--apply-update ZIP] [--update]"
    );
    std::process::exit(2);
}

impl Options {
    /// The lobby's time of day, sky and Omen that `--time-of-day`, `--sky`
    /// and `--omen` chose, in a quick match's settings.
    pub(crate) fn set_sky(&self, setup: &mut MatchStart) {
        if let Some(t) = self.time_of_day {
            setup.settings.time_of_day = t;
        }
        if let Some(w) = self.sky {
            setup.settings.weather = w;
        }
        if let Some(o) = self.omen {
            setup.settings.omen = o;
        }
    }
}

/// The thing in `all` whose name is `text`, ignoring case, spaces and dashes.
pub(crate) fn by_name<T: Copy>(all: &[T], name: fn(T) -> &'static str, text: &str) -> Option<T> {
    let key = |s: &str| {
        s.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect::<String>()
    };
    all.iter().copied().find(|&t| key(name(t)) == key(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `--viewer` opens over the main menu, so it refuses every flag that
    /// starts a match or a scene in one (a match would leave the camera on
    /// the viewer's model).
    #[test]
    fn the_viewer_refuses_every_flag_that_starts_a_match() {
        let viewer = || Options {
            viewer: Some("start".into()),
            ..Options::new()
        };
        assert_eq!(viewer().conflict(), None);
        let starts: [fn(&mut Options); 8] = [
            |o| o.sandbox = true,
            |o| o.battle = Some(0),
            |o| o.conquest = Some(0),
            |o| o.watch = Some("a.gcreplay".into()),
            |o| o.siege = true,
            |o| o.wall_scene = true,
            |o| o.bridge_scene = true,
            |o| o.gate_march = Some(0),
        ];
        for start in starts {
            let mut alone = Options::new();
            start(&mut alone);
            assert!(alone.starts_a_match());
            assert_eq!(alone.conflict(), None);
            let mut both = viewer();
            start(&mut both);
            assert!(both.conflict().is_some());
        }
    }

    /// The hidden-window check reads memory as the window hides and again
    /// halfway through, so it needs two hidden frames and one drawn.
    #[test]
    fn hidden_frames_are_two_or_more_and_fewer_than_the_frames() {
        let check = |hidden, frames| Options {
            hidden_frames: Some(hidden),
            frames: Some(frames),
            ..Options::new()
        };
        assert!(check(0, 10).conflict().is_some());
        assert!(check(1, 10).conflict().is_some());
        assert_eq!(check(2, 10).conflict(), None);
        assert_eq!(check(600, 900).conflict(), None);
        assert!(check(10, 10).conflict().is_some());
        let no_frames = Options {
            hidden_frames: Some(600),
            ..Options::new()
        };
        assert!(no_frames.conflict().is_some());
    }
}
