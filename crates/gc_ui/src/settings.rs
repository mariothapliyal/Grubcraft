//! Player settings, saved as RON in the user's config folder.

use crate::keys::Bindings;
use std::path::{Path, PathBuf};

use gc_platform::logln;
use serde::{Deserialize, Serialize};

use crate::lobby::Faction;
use crate::remember::{HostMemory, SkirmishMemory};

/// How the game spends the GPU (the game's `resolution` module does the
/// resolution part, and the renderer's `Quality` the looks that cost more).
///
/// A new preset goes on the end, and `Deserialize` below turns a name this
/// build does not know (from a file a newer build saved) into the default,
/// so a settings file never fails to load over one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum GraphicsPreset {
    /// Keeps the GPU about half idle, for a laptop's battery and heat: the
    /// 3D world drops to as low as half resolution to do it, and a third of
    /// the dust, sparks and smoke.
    Battery,
    /// Full resolution while the GPU keeps up with the frame cap; the 3D
    /// world drops to as low as 70% only while it cannot, so integrated
    /// graphics keep a steady frame rate. Three quarters of the effects.
    #[default]
    Balanced,
    /// Always full resolution, and every effect. Water with depth, foam
    /// and a current (docs/31-surface-detail.md, "Water, stage 1").
    High,
    /// High, and the looks that cost the most: sparkle and light patterns
    /// on the water, the Ultra textures with their relief, lens ghosts and
    /// the ground's bounce light. Always full resolution; the frame-time
    /// governor (the game's `resolution::Governor`) switches the heaviest
    /// looks off, one at a time, while the frames lag.
    Ultra,
}

impl<'de> Deserialize<'de> for GraphicsPreset {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Name;
        impl serde::de::Visitor<'_> for Name {
            type Value = GraphicsPreset;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a graphics preset name")
            }
            fn visit_str<E>(self, v: &str) -> Result<GraphicsPreset, E> {
                Ok(GraphicsPreset::ALL
                    .into_iter()
                    .find(|g| format!("{g:?}") == v)
                    .unwrap_or_default())
            }
        }
        d.deserialize_identifier(Name)
    }
}

impl GraphicsPreset {
    pub const ALL: [GraphicsPreset; 4] = [
        GraphicsPreset::Battery,
        GraphicsPreset::Balanced,
        GraphicsPreset::High,
        GraphicsPreset::Ultra,
    ];

    /// The presets the settings menu offers on any GPU. Ultra joins them
    /// where the game can hold it to the frame time (the GPU times its
    /// passes and is not a software renderer; `resolution::Capabilities`):
    /// its governor sheds Ultra's heaviest looks when the frames lag. It stays
    /// loadable from the settings file and `--quality ultra` on any GPU.
    pub const MENU: [GraphicsPreset; 3] = [
        GraphicsPreset::Battery,
        GraphicsPreset::Balanced,
        GraphicsPreset::High,
    ];

    /// What the menu's stepper cycles through while `current` is chosen:
    /// [`Self::MENU`], with Ultra when the GPU can hold it (`ultra_offered`)
    /// or when that is what is set (from a hand-edited file, or a GPU that
    /// has changed), so the stepper never lies about it.
    pub fn menu_choices(current: GraphicsPreset, ultra_offered: bool) -> &'static [GraphicsPreset] {
        if ultra_offered || current == GraphicsPreset::Ultra {
            &Self::ALL
        } else {
            &Self::MENU
        }
    }

    /// One line for the Settings screen: what the preset costs and what it is
    /// for (at most about 100 characters, the screen's width).
    pub fn describe(self, realistic: bool) -> &'static str {
        if realistic {
            return self.describe_realistic();
        }
        match self {
            GraphicsPreset::Battery => {
                "Battery: half the GPU left idle; the world may draw as low as half size, a third of the effects."
            }
            GraphicsPreset::Balanced => {
                "Balanced: full size while the GPU keeps up, down to 70% if it cannot. Three quarters of the effects."
            }
            GraphicsPreset::High => {
                "High: always sharp, every effect; filmic colour, soft glow, mist and rain. Costs a little more."
            }
            GraphicsPreset::Ultra => {
                "Ultra: High plus relief, bark, rain rings, lens ghosts. For a recent GPU; it eases off if frames lag."
            }
        }
    }

    /// The same for the realistic look, which every preset draws. How fine the
    /// textures are follows the preset the game was started at.
    fn describe_realistic(self) -> &'static str {
        match self {
            GraphicsPreset::Battery => {
                "Battery: no grass blades, few plants, plain shadows, softer picture. Finer textures need a restart."
            }
            GraphicsPreset::Balanced => {
                "Balanced: a little grass, fewer plants, plain shadows. Texture detail changes after a restart."
            }
            GraphicsPreset::High => {
                "High: most of the grass and all the plants, full textures. Texture detail changes after a restart."
            }
            GraphicsPreset::Ultra => {
                "Ultra: everything, with soft shadows and sunbeams. For a recent GPU; it eases off if frames lag."
            }
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            GraphicsPreset::Battery => "Battery",
            GraphicsPreset::Balanced => "Balanced",
            GraphicsPreset::High => "High",
            GraphicsPreset::Ultra => "Ultra",
        }
    }

    /// How much of the battlefield's dust, sparks and smoke to make: all of
    /// it on High and Ultra, a third on Battery.
    pub fn effects_density(self) -> f32 {
        match self {
            GraphicsPreset::Battery => 0.35,
            GraphicsPreset::Balanced => 0.75,
            GraphicsPreset::High | GraphicsPreset::Ultra => 1.0,
        }
    }
}

/// What the game tells the Settings screen about the graphics it is drawing
/// (the menu cannot know: it has no GPU).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphicsStatus {
    /// The game draws the realistic look, whose presets differ in other ways.
    pub realistic: bool,
    /// Ultra is in the Graphics stepper: the GPU times its passes and is not
    /// a software renderer, so the governor can hold it to the frame time.
    pub ultra_offered: bool,
    /// What the governor has switched off while the frames lag, as a line for
    /// the player ("Ultra is easing off: ground relief and rain rings are
    /// off."), or `None` while the picture is as the preset says.
    pub held: Option<String>,
}

/// UI scale steps in percent, as docs/08-ui-ux.md#settings asks (75 to 150).
pub const UI_SCALES: [u16; 6] = [75, 90, 100, 115, 125, 150];
/// The least room, in UI pixels, that every screen fits in.
pub const MIN_SCREEN: (u32, u32) = (853, 480);

/// The scale to draw a window of `size` real pixels at when `asked` is
/// wanted: no larger than leaves it [`MIN_SCREEN`], so no button is ever off
/// the window, and never brought under the smallest step for that.
pub fn scale_for(asked: f32, size: (u32, u32)) -> f32 {
    let most = (size.0 as f32 / MIN_SCREEN.0 as f32).min(size.1 as f32 / MIN_SCREEN.1 as f32);
    asked.min(most.max(f32::from(UI_SCALES[0]) / 100.0))
}

/// Frame caps; 0 means uncapped.
pub const FRAME_CAPS: [u16; 4] = [30, 60, 120, 0];

/// When plates stand over regiments ([`crate::plates`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlateShow {
    Always,
    /// In fights, and over what is selected or under the mouse.
    #[default]
    InFights,
    /// Only while Alt is held.
    OnAlt,
}

impl PlateShow {
    pub const ALL: [PlateShow; 3] = [PlateShow::Always, PlateShow::InFights, PlateShow::OnAlt];

    pub fn name(self) -> &'static str {
        match self {
            PlateShow::Always => "Always",
            PlateShow::InFights => "In fights",
            PlateShow::OnAlt => "Holding Alt",
        }
    }
}

/// Contextual hints show in this many matches, then stop for good
/// (docs/08-ui-ux.md#onboarding).
pub const HINT_MATCHES: u8 = 3;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub player_name: String,
    /// Index into the lobby's colour list.
    pub player_color: u8,
    pub faction: Faction,
    pub graphics: GraphicsPreset,
    pub ui_scale: u16,
    pub vsync: bool,
    pub frame_cap: u16,
    /// Borderless over the whole screen (lighter on the GPU: the system
    /// need not compose the game with the desktop).
    pub fullscreen: bool,
    /// Plain light for competitive play: no vignette, film grain or heavy
    /// colour grading, in any look.
    pub clarity: bool,
    /// The top and bottom of the view softened, so the field looks like a
    /// table of miniatures (off in Clarity).
    pub tilt_shift: bool,
    /// Wounds drawn heavier and darker (off: the stylised default).
    pub full_blood: bool,
    pub volume_master: u8,
    pub volume_music: u8,
    pub volume_effects: u8,
    pub volume_voices: u8,
    pub volume_ui: u8,
    pub colorblind_palette: bool,
    pub high_contrast_banners: bool,
    pub larger_text: bool,
    pub reduced_shake: bool,
    pub hints: bool,
    /// When regiments show their plates; holding Alt shows them all.
    pub unit_plates: PlateShow,
    /// The bird's-eye camera eases into its pans and zooms.
    pub smooth_camera: bool,
    /// How fast keys and screen edges pan, percent of the standard speed.
    pub pan_speed: u16,
    /// The mouse at the edge of the window pans the camera.
    pub edge_scroll: bool,
    /// How many matches have been started with hints on offer, counted up
    /// to [`HINT_MATCHES`]: contextual hints show in the first few only.
    pub hint_matches: u8,
    /// F6 plays the selected hero in first or third person (docs/46). It was
    /// `take_command`, off by default: a new name, so that files saved with
    /// that off have it on.
    pub hero_view: bool,
    /// Mouse look speed in first person, percent of the standard speed.
    pub look_speed: u16,
    /// Mouse up looks down in first person.
    pub look_invert_y: bool,
    /// First person's vertical field of view, degrees.
    pub eye_fov: u16,
    /// Guard (the right button) toggles on a press instead of being held,
    /// in first person (docs/46, section 3).
    pub guard_toggle: bool,
    /// Sprint (Shift) toggles on a press instead of being held, in first
    /// person.
    pub sprint_toggle: bool,
    /// The address (or join code) of the game this player last joined, for
    /// the Play screen's Rejoin button after a crash or restart; empty for
    /// none. The password is never saved.
    pub last_game: String,
    /// What gets this player's place in that game back from any address
    /// ([`crate::lobby::Network::pass`]), in hexadecimal; empty for none.
    pub last_pass: String,
    /// Look for a newer build of the game on the main menu and offer to
    /// install it (downloaded zips only).
    pub check_for_updates: bool,
    /// The last Skirmish screen's choices (kept by that screen).
    pub skirmish: SkirmishMemory,
    /// The last lobby hosted here, or `None` if there was none (kept by the
    /// lobby).
    pub host: Option<HostMemory>,
    /// The keys the player has moved ([`crate::keys`]).
    pub keys: Bindings,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            player_name: "Player".into(),
            player_color: 0,
            faction: Faction::EmberClans,
            graphics: GraphicsPreset::default(),
            ui_scale: 100,
            vsync: true,
            frame_cap: 60,
            fullscreen: false,
            clarity: false,
            tilt_shift: false,
            full_blood: false,
            volume_master: 80,
            volume_music: 60,
            volume_effects: 80,
            volume_voices: 80,
            volume_ui: 60,
            colorblind_palette: false,
            high_contrast_banners: false,
            larger_text: false,
            reduced_shake: false,
            hints: true,
            unit_plates: PlateShow::default(),
            smooth_camera: true,
            pan_speed: 100,
            edge_scroll: true,
            hint_matches: 0,
            hero_view: true,
            look_speed: 100,
            look_invert_y: false,
            eye_fov: 75,
            guard_toggle: false,
            sprint_toggle: false,
            last_game: String::new(),
            last_pass: String::new(),
            check_for_updates: true,
            skirmish: SkirmishMemory::default(),
            host: None,
            keys: Bindings::default(),
        }
    }
}

/// The mouse look speeds the settings screen steps through, percent.
pub const LOOK_SPEEDS: [u16; 6] = [50, 75, 100, 150, 200, 300];
/// The camera pan speeds the settings screen steps through, percent.
pub const PAN_SPEEDS: [u16; 6] = [50, 75, 100, 125, 150, 200];
/// The first-person fields of view it offers, degrees (vertical).
pub const EYE_FOVS: [u16; 5] = [60, 70, 75, 90, 100];

impl Settings {
    /// Mouse look speed as a multiplier, clamped to what the screen offers.
    pub fn look_scale(&self) -> f32 {
        f32::from(
            self.look_speed
                .clamp(LOOK_SPEEDS[0], LOOK_SPEEDS[LOOK_SPEEDS.len() - 1]),
        ) / 100.0
    }

    /// Keyboard and edge pan speed as a multiplier.
    pub fn pan_speed_factor(&self) -> f32 {
        f32::from(
            self.pan_speed
                .clamp(PAN_SPEEDS[0], PAN_SPEEDS[PAN_SPEEDS.len() - 1]),
        ) / 100.0
    }

    /// The UI scale asked for, with Larger text counted in ([`scale_for`]
    /// holds it to what the window has room for).
    pub fn effective_ui_scale(&self) -> f32 {
        let base = f32::from(self.ui_scale.clamp(75, 150)) / 100.0;
        if self.larger_text { base * 1.25 } else { base }
    }

    /// Fix anything out of range (hand-edited files).
    pub fn sanitize(&mut self) {
        self.player_name = self
            .player_name
            .chars()
            .filter(|&c| crate::keys::sayable(c))
            .take(16)
            .collect();
        crate::lobby::cut_name(&mut self.player_name);
        if self.player_name.trim().is_empty() {
            self.player_name = "Player".into();
        }
        self.player_color %= crate::lobby::COLORS;
        self.last_game = (self.last_game.trim().chars())
            .filter(|&c| crate::draw::typable(c))
            .take(64)
            .collect();
        self.last_pass.retain(|c| c.is_ascii_hexdigit());
        self.last_pass.truncate(32);
        self.ui_scale = self.ui_scale.clamp(75, 150);
        self.pan_speed = self
            .pan_speed
            .clamp(PAN_SPEEDS[0], PAN_SPEEDS[PAN_SPEEDS.len() - 1]);
        self.skirmish.sanitize();
        self.keys.sanitize();
        for v in [
            &mut self.volume_master,
            &mut self.volume_music,
            &mut self.volume_effects,
            &mut self.volume_voices,
            &mut self.volume_ui,
        ] {
            *v = (*v).min(100);
        }
    }

    /// Read settings; a missing file gives the defaults. A file that cannot
    /// be read or does not parse also gives the defaults, but is first
    /// copied to `settings.ron.broken` and logged, so one typo or a
    /// half-written file does not silently wipe what the player had.
    pub fn load(path: &Path) -> Settings {
        let mut s = match std::fs::read(path) {
            Ok(bytes) => std::str::from_utf8(&bytes)
                .map_err(|e| e.to_string())
                .and_then(|text| ron::from_str::<Settings>(text).map_err(|e| e.to_string()))
                .unwrap_or_else(|e| {
                    let mut broken = path.as_os_str().to_owned();
                    broken.push(".broken");
                    let kept = match gc_platform::fsutil::write_atomic(Path::new(&broken), &bytes) {
                        Ok(()) => format!("a copy is in {}", Path::new(&broken).display()),
                        Err(e) => format!("the copy failed too: {e}"),
                    };
                    logln!(
                        "grubcraft: {} would not load ({e}); using the defaults, {kept}",
                        path.display()
                    );
                    Settings::default()
                }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => {
                logln!(
                    "grubcraft: cannot read {} ({e}); using the defaults",
                    path.display()
                );
                Settings::default()
            }
        };
        s.sanitize();
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(std::io::Error::other)?;
        gc_platform::fsutil::write_durable(path, text.as_bytes())
    }
}

/// The folder holding settings, replays, logs and crash reports.
pub fn app_dir() -> Option<PathBuf> {
    settings_path().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// Where settings live: `GRUBCRAFT_SETTINGS` if set, else the platform's
/// per-user config folder.
pub fn settings_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("GRUBCRAFT_SETTINGS") {
        return Some(PathBuf::from(p));
    }
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support/Grubcraft/settings.ron"))
    } else if cfg!(windows) {
        var("APPDATA").map(|h| h.join("Grubcraft").join("settings.ron"))
    } else {
        var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".config")))
            .map(|h| h.join("grubcraft").join("settings.ron"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_never_leaves_a_window_too_small_for_the_menus() {
        // Room enough: as asked.
        assert_eq!(scale_for(1.25, (1280, 720)), 1.25);
        assert_eq!(scale_for(1.875, (1920, 1080)), 1.875);
        assert_eq!(scale_for(0.75, (640, 360)), 0.75);
        // The largest setting, or a display at 200%, in a small window.
        assert_eq!(scale_for(1.875, (1280, 720)), 1.5);
        assert_eq!(scale_for(2.0, (1280, 720)), 1.5);
        // A sliver, or a window folded away, still has a scale.
        assert_eq!(scale_for(1.0, (300, 200)), 0.75);
        assert_eq!(scale_for(1.0, (0, 0)), 0.75);
    }

    #[test]
    fn lower_graphics_presets_make_fewer_effects() {
        let d: Vec<f32> = GraphicsPreset::ALL
            .iter()
            .map(|g| g.effects_density())
            .collect();
        assert!(d.windows(2).all(|w| w[0] <= w[1]));
        assert!(d[0] < d[1] && d[1] < d[2]);
        assert_eq!(d[2], 1.0);
        // The ring of particles is sized for 1.0.
        assert!(d.iter().all(|&v| v <= 1.0));
    }

    #[test]
    fn the_menu_offers_ultra_only_where_the_gpu_can_hold_it() {
        let has = |current, offered| {
            GraphicsPreset::menu_choices(current, offered).contains(&GraphicsPreset::Ultra)
        };
        assert!(!has(GraphicsPreset::High, false));
        assert!(!has(GraphicsPreset::Balanced, false));
        assert!(has(GraphicsPreset::High, true));
        // Set from a file on a GPU that cannot hold it, it is still shown.
        assert!(has(GraphicsPreset::Ultra, false));
        assert_eq!(
            GraphicsPreset::menu_choices(GraphicsPreset::Balanced, false),
            &GraphicsPreset::MENU
        );
        assert_eq!(
            GraphicsPreset::menu_choices(GraphicsPreset::High, true),
            &GraphicsPreset::ALL
        );
        // Every menu choice is a preset.
        assert!(
            GraphicsPreset::MENU
                .iter()
                .all(|g| GraphicsPreset::ALL.contains(g))
        );
    }

    #[test]
    fn every_preset_has_a_note_that_fits_the_settings_screen() {
        for g in GraphicsPreset::ALL {
            for note in [false, true].map(|realistic| g.describe(realistic)) {
                assert!(note.starts_with(g.name()), "{note}");
                assert!(note.chars().count() <= 104, "{note}");
            }
        }
    }

    #[test]
    fn presets_load_by_name_and_unknown_ones_give_the_default() {
        let load = |name: &str| {
            let path = temp(&format!("preset_{name}"));
            std::fs::write(&path, format!("(player_name: \"Alex\", graphics: {name})")).unwrap();
            let s = Settings::load(&path);
            let _ = std::fs::remove_file(&path);
            // Not the whole file's defaults: the name survives.
            assert_eq!(s.player_name, "Alex");
            s.graphics
        };
        for g in GraphicsPreset::ALL {
            assert_eq!(load(&format!("{g:?}")), g);
        }
        // A preset a newer build added: this one keeps the rest of the file.
        assert_eq!(load("Extreme"), GraphicsPreset::Balanced);
    }

    #[test]
    fn every_preset_round_trips() {
        for g in GraphicsPreset::ALL {
            let path = temp(&format!("rt_preset_{g:?}"));
            let s = Settings {
                graphics: g,
                ..Default::default()
            };
            s.save(&path).unwrap();
            assert_eq!(Settings::load(&path).graphics, g);
            let _ = std::fs::remove_file(&path);
        }
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("gc_ui_{name}_{}", std::process::id()))
    }

    #[test]
    fn round_trips_through_a_file() {
        let path = temp("rt").join("settings.ron");
        let s = Settings {
            player_name: "Mario".into(),
            ui_scale: 125,
            faction: Faction::Brood,
            ..Default::default()
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn first_person_toggles_default_to_hold_and_round_trip() {
        let d = Settings::default();
        assert!(!d.guard_toggle && !d.sprint_toggle, "hold is the default");
        let path = temp("rt_toggles").join("settings.ron");
        let s = Settings {
            guard_toggle: true,
            sprint_toggle: true,
            reduced_shake: true,
            smooth_camera: false,
            pan_speed: 150,
            ..Default::default()
        };
        s.save(&path).unwrap();
        let back = Settings::load(&path);
        assert!(back.guard_toggle && back.sprint_toggle && back.reduced_shake);
        assert!(!back.smooth_camera && back.pan_speed == 150);
        assert_eq!(back, s);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        // A file from before them loads with both off.
        let old = temp("old_toggles");
        std::fs::write(&old, "(take_command: false, reduced_shake: true)").unwrap();
        let o = Settings::load(&old);
        assert!(o.reduced_shake && !o.guard_toggle && !o.sprint_toggle);
        assert!(o.hero_view, "on, whatever the old switch said");
        let _ = std::fs::remove_file(&old);
    }

    #[test]
    fn remembered_choices_round_trip_and_older_files_get_defaults() {
        let path = temp("rt_memory").join("settings.ron");
        let mut s = Settings {
            edge_scroll: false,
            ..Default::default()
        };
        s.skirmish = SkirmishMemory {
            opponents: 3,
            allies: 2,
            level: 3,
            map: "Marrowfen".into(),
        };
        let mut host = HostMemory::default();
        host.rules.map_seed = 9;
        host.computers.push(crate::remember::SavedAi {
            slot: 1,
            faction: "The Brood".into(),
            color: 1,
            team: 1,
            level: 2,
        });
        s.host = Some(host);
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        // A file from before them, and one with a part of each.
        std::fs::write(&path, "(player_name: \"Alex\")").unwrap();
        let old = Settings::load(&path);
        assert_eq!((old.skirmish, old.host), (SkirmishMemory::default(), None));
        assert!(old.edge_scroll);
        std::fs::write(
            &path,
            "(skirmish: (opponents: 9), host: Some((rules: (mode: \"Siege\"))))",
        )
        .unwrap();
        let part = Settings::load(&path);
        assert_eq!((part.skirmish.opponents, part.skirmish.allies), (5, 0));
        let rules = part.host.unwrap().rules;
        assert_eq!(rules.settings().mode, crate::lobby::GameMode::Siege);
        assert!(rules.titan_events);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn missing_or_broken_files_give_defaults() {
        assert_eq!(Settings::load(&temp("missing")), Settings::default());
        let path = temp("broken");
        std::fs::write(&path, "this is not ron").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        // The broken file is kept for the player to look at.
        let broken = PathBuf::from(format!("{}.broken", path.display()));
        assert_eq!(std::fs::read_to_string(&broken).unwrap(), "this is not ron");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&broken);
    }

    #[test]
    fn older_files_missing_new_fields_still_load() {
        let path = temp("old");
        std::fs::write(&path, "(player_name: \"Alex\")").unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.player_name, "Alex");
        assert_eq!(s.ui_scale, 100);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn sanitize_fixes_hand_edits() {
        let mut s = Settings {
            player_name: "   ".into(),
            ui_scale: 900,
            volume_master: 250,
            player_color: 9,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.player_name, "Player");
        assert_eq!(s.ui_scale, 150);
        assert_eq!(s.volume_master, 100);
        assert_eq!(s.player_color, 9 % crate::lobby::COLORS);
    }

    #[test]
    fn larger_text_scales_the_ui() {
        let s = Settings {
            larger_text: true,
            ..Default::default()
        };
        assert!((s.effective_ui_scale() - 1.25).abs() < 1e-6);
    }
}
