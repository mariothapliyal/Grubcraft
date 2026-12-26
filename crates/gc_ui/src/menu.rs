//! The main menu, Play (host or join), lobby, replays and settings screens.
//! See docs/08-ui-ux.md#menus-and-lobby.

use std::path::PathBuf;

use gc_data::army;

use crate::draw::{LINE_H, MapPicture, Rect, fit, text_width, wrap};
use crate::lobby::{
    AI_LEVELS, Budget, COLORS, Faction, FogSetting, GameMode, LobbySettings, LocalNetwork,
    MAX_ARMY, MAX_PLAYERS, MapSize, MatchStart, NetEvent, Network, OnDrop, Profile, RosterUnit,
    SiegeClock, SiegeFortress, Slot, SlotEdit, SlotKind, Tempo, TimeOfDay, Victory, WeatherSetting,
    YearSetting, army_points, field_map_tiles, fresh_map_seed, map_code, maps_for, parse_map_code,
    team_color, thousands,
};
use crate::omens::OmenSetting;
use crate::portraits;
use crate::remember::{HostMemory, hosted_default};
use crate::settings::{GraphicsStatus, Settings};
use crate::skin::{Fade, PLAIN, Part};
use crate::ui::{ButtonStyle, Ui, theme};

mod saves;
mod settings_pages;
mod skirmish;
mod welcome;

pub use saves::SavedMatch;
use settings_pages::KeysPage;
pub use settings_pages::{FILE_ONLY, Page, ROWS, Row};

/// One team for each lobby slot.
const TEAM_NAMES: [&str; MAX_PLAYERS] =
    ["Team 1", "Team 2", "Team 3", "Team 4", "Team 5", "Team 6"];

/// A Siege's teams: the attackers, then every other team defends.
const SIEGE_TEAM_NAMES: [&str; MAX_PLAYERS] = [
    "Attackers",
    "Defenders",
    "Defenders",
    "Defenders",
    "Defenders",
    "Defenders",
];

/// The team names a lobby shows for `mode`.
fn team_names(mode: GameMode) -> &'static [&'static str; MAX_PLAYERS] {
    if mode == GameMode::Siege {
        &SIEGE_TEAM_NAMES
    } else {
        &TEAM_NAMES
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Main,
    /// A match against the computer, set up and started from one screen.
    Skirmish,
    /// Play with friends: host or join.
    Play,
    Lobby,
    /// The army builder, from the lobby.
    Army,
    /// The saved replays, to watch.
    Replays,
    /// The matches left before their end, to go on with.
    Saves,
    Settings,
    /// Learn: the First Harvest tutorial and the faction primers.
    Learn,
    /// One faction's primer, from Learn.
    Primer,
}

/// The faction and team steppers of a lobby row: wide enough for every name
/// between their arrows (36 pixels each).
const FACTION_W: i32 = 180;
const TEAM_W: i32 = 140;

/// A saved replay, as the Replays screen lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayEntry {
    /// "Field Battle: Red (Mario) v Blue (AI 2)".
    pub title: String,
    /// "Today 6:09 pm, 4:12 long".
    pub detail: String,
    pub path: PathBuf,
    /// Why this build can't play it, if it can't.
    pub unplayable: Option<String>,
}

/// What the game should do after a frame of menu.
#[derive(Debug)]
pub enum MenuAction {
    None,
    /// Close the menu and carry on with the current match.
    Resume,
    /// Go on with the match saved at this path ([`Menu::set_saves`]), alone
    /// or hosting it for the friends who played it.
    Continue {
        path: PathBuf,
        online: bool,
    },
    /// The Surrender item was confirmed: the game calls the surrender vote
    /// (a network battle) or concedes at once (offline).
    Surrender,
    /// Start (or restart) the solo sandbox.
    StartSandbox,
    /// Learn's First Harvest: a Conquest match against a Recruit computer
    /// player, with the tutorial coach on.
    StartTutorial(MatchStart),
    /// The host pressed Start in a lobby.
    StartMatch(MatchStart),
    /// Settings changed; the game should re-read `Menu::settings`.
    SettingsChanged,
    /// The Replays screen opened: the game should look for saved replays
    /// and hand them over with [`Menu::set_replays`].
    ListReplays,
    /// Watch the replay saved at this path.
    WatchReplay(PathBuf),
    /// The Unit viewer button: the game should open the viewer.
    OpenViewer,
    /// The Guide button: the game should open the Guide.
    OpenGuide,
    /// Put this text on the system clipboard (the lobby's Copy button),
    /// then tell the menu whether that worked ([`Menu::copied`]).
    Copy(String),
    /// The main menu's Update button (or Try again after a failed update).
    Update,
    /// Restart now, into the update just installed.
    RestartForUpdate,
    Quit,
}

/// What the main menu says of updates (the game's updater fills it in).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateNote {
    /// A newer build can be installed; the line says which.
    Available(String),
    /// Files of the game are missing or damaged, as the line says, and can
    /// be fetched again.
    Broken(String),
    /// Downloading or installing: the line says how far along.
    Busy(String),
    /// Installed, as the line says; a restart starts it.
    Ready(String),
    /// The last try failed, and why.
    Failed(String),
}

/// The in-match menu's Surrender item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SurrenderItem {
    /// Not offered: no battle, a replay, or the sandbox.
    #[default]
    Hidden,
    /// Offered, and can be used now.
    Ready,
    /// Offered but greyed, with the reason, as the armies still deploy or
    /// the battle is decided.
    Off(&'static str),
}

/// Which map picture a screen wants (see [`Menu::wanted_map_preview`]):
/// the map a lobby's settings pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapPreviewKey {
    /// A Field Battle map: the choice (an index into
    /// [`MAPS`](crate::lobby::MAPS)), its size in tiles
    /// ([`field_map_tiles`]), the map seed and how many play where that
    /// changes the map (three or five round a ring on Measured land), else
    /// 0.
    Field {
        choice: usize,
        tiles: u32,
        seed: u64,
        players: u8,
    },
    /// A Conquest map: the choice (an index into
    /// [`CONQUEST_MAPS`](crate::lobby::CONQUEST_MAPS)), the size a made
    /// map is made at ([`LobbySettings::conquest_tiles`], 0 for a shipped
    /// map) and the seed it is made from
    /// ([`conquest_map_seed`](crate::lobby::conquest_map_seed), 0 for a
    /// shipped map).
    Conquest {
        choice: usize,
        tiles: u32,
        seed: u64,
    },
}

/// "Off", "On" or "On: round 2": what the lobby says of Play both sides.
fn both_sides_name(settings: &LobbySettings) -> &'static str {
    match (settings.play_both, settings.round()) {
        (false, _) => "Off",
        (true, 2) => "On: round 2",
        (true, _) => "On",
    }
}

/// The match's rules in one line, for a guest.
fn rules_summary(s: &LobbySettings) -> String {
    let mut parts = vec![s.mode.name().to_string(), s.map_name().to_string()];
    if s.has_map_size() {
        parts.push(format!("{} map", s.map_size.name()));
    }
    let on_off = |on: bool| if on { "on" } else { "off" };
    match s.mode {
        GameMode::Conquest => {
            parts.push(format!("Tempo: {}", s.tempo.name()));
            parts.push(format!("Victory: {}", s.victory.name()));
            parts.push(format!("Seasons: {}", s.seasons.name()));
            parts.push(format!("Titan Events: {}", on_off(s.titan_events)));
            parts.push(format!("Gut Fog: {}", s.gut_fog.name()));
            if s.omen != OmenSetting::None {
                parts.push(format!("Omen: {}", s.omen.name()));
            }
        }
        GameMode::FieldBattle => {
            parts.push(format!("Points: {}", thousands(s.budget.points())));
            parts.push(format!(
                "Champions before AI battles: {}",
                on_off(s.champions)
            ));
        }
        GameMode::Siege => {
            parts.push(format!("Clock: {}", s.siege_clock.name()));
            if crate::lobby::story_map(s.map).is_none() {
                parts.push(format!("Fortress: {}", s.siege_fortress.name()));
            }
            parts.push(format!("Play both sides: {}", both_sides_name(s)));
        }
    }
    parts.push(format!("On drop: {}", s.on_drop.name()));
    parts.join(" · ")
}

/// The map `settings` pick for `players` players.
pub fn preview_key(settings: &LobbySettings, players: usize) -> MapPreviewKey {
    match settings.mode {
        GameMode::FieldBattle => MapPreviewKey::Field {
            choice: settings.map,
            tiles: field_map_tiles(settings.map_size, players),
            seed: settings.map_seed,
            // (Only where the count changes the map, so a join or leave
            // keeps the picture otherwise.)
            players: match players {
                3 | 5
                    if (crate::lobby::MAPS.get(settings.map))
                        .is_some_and(|m| m.starts_with("Measured")) =>
                {
                    players as u8
                }
                _ => 0,
            },
        },
        GameMode::Conquest | GameMode::Siege => MapPreviewKey::Conquest {
            choice: settings.map,
            tiles: settings.conquest_tiles(),
            seed: crate::lobby::conquest_map_seed(settings.map, settings.map_seed),
        },
    }
}

/// A picture of a map the game made for the lobby.
struct MapPreview {
    key: MapPreviewKey,
    picture: MapPicture,
    /// Start positions, as fractions of the map's side (0 to 1).
    starts: Vec<[f32; 2]>,
}

/// The saved replays: still being looked for, or found. The page on screen
/// goes with the list it pages through.
enum ReplayShelf {
    Loading,
    Loaded {
        /// Newest first.
        entries: Vec<ReplayEntry>,
        page: usize,
    },
}

/// What the map code box says when the host types something that isn't a
/// map code.
const NOT_A_CODE: &str = "Not a map code (16 hex digits)";

/// The menus, talking to the network through `N` ([`LocalNetwork`] for a
/// practice lobby on one machine, `gc_net::Lan` for real LAN play).
pub struct Menu<N: Network = LocalNetwork> {
    screen: Screen,
    net: N,
    settings: Settings,
    settings_path: Option<PathBuf>,
    version: String,
    host: LobbySettings,
    host_password: String,
    address: String,
    join_password: String,
    /// The `address` of the listed game picked on the Play screen.
    selected_game: Option<String>,
    message: Option<(String, bool)>,
    /// Whether the lobby's Copy button put the code on the clipboard, once
    /// the game has tried ([`Menu::copied`]).
    copied: Option<bool>,
    in_match: bool,
    /// The Esc menu's Surrender item: hidden, or shown and either usable
    /// or greyed.
    surrender: SurrenderItem,
    /// The item was clicked once and waits for the second click.
    surrender_sure: bool,
    /// The regiment types the army builder offers.
    roster: Vec<RosterUnit>,
    /// The Army screen's copy of your army while it is open. It starts
    /// again from the lobby's slot each time the screen opens.
    army_draft: Option<Vec<u16>>,
    /// The saved replays, or the wait for them.
    replays: ReplayShelf,
    /// What the map code box holds: the code of the map seed, or what the
    /// host is typing.
    code_entry: String,
    /// The map seed `code_entry` was made from, so the box follows the seed
    /// when it changes (a new map, or a code that was accepted).
    code_for: Option<u64>,
    /// Why the host's last map code was refused.
    code_note: Option<&'static str>,
    /// The map picture the screen on show wants, if it shows one.
    wanted_preview: Option<MapPreviewKey>,
    /// The latest pictures the game made, newest last.
    previews: Vec<MapPreview>,
    /// The Skirmish screen's grid of maps.
    thumbnails: skirmish::Thumbnails,
    /// The first launch's card is over the main menu.
    welcome: bool,
    /// The Settings screen's open page.
    page: Page,
    /// The Controls page's list and what it is in the middle of.
    keys_page: KeysPage,
    /// Letters learnt since the settings were last saved.
    unsaved_letters: bool,
    /// The faction whose primer the Primer screen shows.
    primer_faction: Faction,
    /// What the game says of the graphics it draws (the Settings screen).
    graphics: GraphicsStatus,
    /// The main menu's update line, when there is news.
    update: Option<UpdateNote>,
    /// The matches that can be gone on with.
    saves: saves::Shelf,
    /// Why no match can start ([`Menu::set_no_matches`]).
    no_matches: Option<&'static str>,
}

/// Vertical flow of equally wide rows.
struct Stack {
    x: i32,
    y: i32,
    w: i32,
    gap: i32,
}

impl Stack {
    fn next(&mut self, h: i32) -> Rect {
        let r = Rect::new(self.x, self.y, self.w, h);
        self.y += h + self.gap;
        r
    }

    fn skip(&mut self, h: i32) {
        self.y += h;
    }
}

/// The most map pictures kept: the Skirmish screen's grid and a few more.
const PREVIEWS_KEPT: usize = 20;

/// The height of the main menu's update line.
const UPDATE_STRIP_H: i32 = 44;

/// The main menu's update line, on a strip under its panel (`main`):
/// what the updater says, with Update, Restart now or Try again beside it.
/// The action of a clicked button. With an `unfinished` match, it says what
/// updating may cost.
fn update_strip(
    ui: &mut Ui,
    main: Rect,
    note: &UpdateNote,
    unfinished: bool,
) -> Option<MenuAction> {
    let warned;
    let (text, ink, button) = match note {
        UpdateNote::Available(text) if unfinished => {
            warned = format!("{text}. Finish your match before you update.");
            (
                warned.as_str(),
                theme::INK,
                Some(("Update", MenuAction::Update)),
            )
        }
        UpdateNote::Available(text) => (
            text.as_str(),
            theme::INK,
            Some(("Update", MenuAction::Update)),
        ),
        UpdateNote::Broken(text) => (
            text.as_str(),
            theme::BAD_INK,
            Some(("Fetch them", MenuAction::Update)),
        ),
        UpdateNote::Busy(text) => (text.as_str(), theme::INK_MUTED, None),
        UpdateNote::Ready(text) => (
            text.as_str(),
            theme::GOOD_INK,
            Some(("Restart now", MenuAction::RestartForUpdate)),
        ),
        UpdateNote::Failed(text) => (
            text.as_str(),
            theme::BAD_INK,
            Some(("Try again", MenuAction::Update)),
        ),
    };
    let w = ui.screen.0;
    let strip_w = (main.w + 240).min(w - 24);
    let strip = Rect::new(
        main.x.min(w - strip_w - 12),
        main.y + main.h + 12,
        strip_w,
        UPDATE_STRIP_H,
    );
    ui.panel(strip);
    let button_w = button.as_ref().map(|(label, _)| text_width(label, 1) + 32);
    let room = strip.w - 24 - button_w.map_or(0, |b| b + 12);
    let line = fit(text, 1, room.max(64));
    ui.label(strip.x + 12, strip.y + 15, 1, ink, &line);
    let ((label, action), button_w) = button.zip(button_w)?;
    let r = Rect::new(strip.x + strip.w - 8 - button_w, strip.y + 7, button_w, 30);
    ui.button(r, label, ButtonStyle::Normal, true)
        .then_some(action)
}

/// The left edge of the main menu's column.
const LEFT: i32 = 64;

fn centered(screen: (i32, i32), w: i32, h: i32) -> Rect {
    let w = w.min(screen.0 - 24);
    let h = h.min(screen.1 - 24);
    Rect::new((screen.0 - w) / 2, (screen.1 - h) / 2, w, h)
}

impl<N: Network> Menu<N> {
    pub fn new(
        net: N,
        settings: Settings,
        settings_path: Option<PathBuf>,
        version: &str,
    ) -> Menu<N> {
        // No settings file yet: this is the first launch. The file is written
        // at once, so the card shows this one time.
        let welcome = settings_path.as_ref().is_some_and(|p| !p.exists());
        let host =
            (settings.host.as_ref()).map_or_else(hosted_default, |memory| memory.rules.settings());
        let mut menu = Menu {
            screen: Screen::Main,
            net,
            settings,
            settings_path,
            version: version.to_string(),
            host,
            host_password: String::new(),
            address: String::new(),
            join_password: String::new(),
            selected_game: None,
            message: None,
            copied: None,
            in_match: false,
            surrender: SurrenderItem::Hidden,
            surrender_sure: false,
            roster: Vec::new(),
            army_draft: None,
            replays: ReplayShelf::Loaded {
                entries: Vec::new(),
                page: 0,
            },
            code_entry: String::new(),
            code_for: None,
            code_note: None,
            wanted_preview: None,
            previews: Vec::new(),
            thumbnails: skirmish::Thumbnails::default(),
            welcome,
            page: Page::default(),
            keys_page: KeysPage::default(),
            unsaved_letters: false,
            primer_faction: Faction::EmberClans,
            graphics: GraphicsStatus::default(),
            update: None,
            saves: saves::Shelf::default(),
            no_matches: None,
        };
        if welcome {
            menu.save_settings();
        }
        menu
    }

    /// Start the Host a game card on this map seed (`grubcraft --seed`).
    pub fn set_host_map_seed(&mut self, seed: u64) {
        self.host.map_seed = seed;
    }

    /// The map picture the screen on show would like: the map choice, its
    /// size and the map seed (see [`MapPreviewKey`]).
    /// `None` when no screen shows one. It is worked out while a frame
    /// draws, so ask after [`Menu::frame`]; when it changes the game makes
    /// that map (off the frame loop, it takes a moment) and answers with
    /// [`Menu::set_map_preview`]. Until then a grey box stands in.
    pub fn wanted_map_preview(&self) -> Option<MapPreviewKey> {
        self.wanted_preview
    }

    /// The picture for `key`: the ground, and the start positions as
    /// fractions of the map's side. It shows only while `key` is still the
    /// one wanted, so a late answer for a map nobody is looking at is
    /// harmless.
    pub fn set_map_preview(
        &mut self,
        key: MapPreviewKey,
        picture: MapPicture,
        starts: Vec<[f32; 2]>,
    ) {
        self.previews.retain(|p| p.key != key);
        self.previews.push(MapPreview {
            key,
            picture,
            starts,
        });
        if self.previews.len() > PREVIEWS_KEPT {
            self.previews.remove(0);
        }
    }

    /// The key of the map picture now on screen, if a real one is (not the
    /// grey box).
    pub fn shown_map_preview(&self) -> Option<MapPreviewKey> {
        self.current_preview().map(|p| p.key)
    }

    /// The map picture, if it is for the map now wanted.
    fn current_preview(&self) -> Option<&MapPreview> {
        self.previews
            .iter()
            .find(|p| Some(p.key) == self.wanted_preview)
    }

    /// The regiment types the army builder offers: the game's unit table,
    /// in its order (an army names them by index).
    pub fn set_roster(&mut self, roster: Vec<RosterUnit>) {
        self.roster = roster;
    }

    /// The saved replays for the Replays screen, newest first.
    pub fn set_replays(&mut self, replays: Vec<ReplayEntry>) {
        self.replays = ReplayShelf::Loaded {
            entries: replays,
            page: 0,
        };
    }

    /// The list is on its way: the Replays screen says so instead of
    /// "No replays yet" until [`Menu::set_replays`].
    pub fn replays_loading(&mut self) {
        // The old list would be stale, and a click on it could land on a
        // different replay once the new one arrives.
        self.replays = ReplayShelf::Loading;
    }

    /// Show a problem on the current screen (the Replays screen shows why
    /// a replay wouldn't open).
    pub fn tell(&mut self, text: String) {
        self.message = Some((text, true));
    }

    /// The network the menus talk to.
    pub fn net(&mut self) -> &mut N {
        &mut self.net
    }

    /// The network, to look at.
    pub fn network(&self) -> &N {
        &self.net
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// Open the menu on a screen (the game uses `Main`).
    pub fn show(&mut self, screen: Screen) {
        self.screen = screen;
        self.message = None;
        self.copied = None;
        // The draft belongs to one visit to the Army screen, and every way
        // onto that screen comes through here.
        self.army_draft = None;
        self.forget_code_entry();
    }

    /// The map code box starts again from the map's own code.
    fn forget_code_entry(&mut self) {
        self.code_for = None;
        self.code_note = None;
    }

    /// Whether the text of a [`MenuAction::Copy`] reached the clipboard, for
    /// the Copy button to say.
    pub fn copied(&mut self, ok: bool) {
        self.copied = Some(ok);
    }

    /// What the game says of the graphics it draws: whether Ultra is offered,
    /// and what the governor has switched off. Set whenever it changes.
    pub fn set_graphics_status(&mut self, status: GraphicsStatus) {
        self.graphics = status;
    }

    /// The main menu's update line: `None` when there is no news. Set every
    /// frame the menu is open.
    pub fn set_update(&mut self, note: Option<UpdateNote>) {
        self.update = note;
    }

    /// Why no match can start (the game's art is missing), or `None`. The
    /// main menu says it and greys every way into a match.
    pub fn set_no_matches(&mut self, why: Option<&'static str>) {
        self.no_matches = why;
    }

    /// Whether a match is running behind the menu, which adds Resume.
    pub fn set_in_match(&mut self, in_match: bool) {
        self.in_match = in_match;
    }

    /// The Esc menu's Surrender item for the match behind the menu. Call it
    /// whenever the menu opens: it also forgets a click waiting to be
    /// confirmed.
    pub fn set_surrender(&mut self, item: SurrenderItem) {
        // Kept as it is (with a first click waiting for the second) while
        // nothing changes; set every frame the menu is open.
        if self.surrender != item {
            self.surrender = item;
            self.surrender_sure = false;
        }
    }

    /// Who this player is, from the settings.
    pub fn profile(&self) -> Profile {
        Profile {
            name: self.settings.player_name.clone(),
            color: self.settings.player_color,
            faction: self.settings.faction,
            version: self.version.clone(),
            pass: 0,
        }
    }

    fn go(&mut self, ui: &mut Ui, screen: Screen) {
        self.show(screen);
        ui.reset();
    }

    /// The host's map code box (`field`) and the button that uses what was
    /// typed (`use_btn`), for a map on `seed`. Returns the new seed when a
    /// different, valid code was entered; a code that isn't one is
    /// ignored, and `code_note` says so.
    fn code_box(&mut self, ui: &mut Ui, field: Rect, use_btn: Rect, seed: u64) -> Option<u64> {
        if self.code_for != Some(seed) {
            self.code_entry = map_code(seed);
            self.code_for = Some(seed);
            self.code_note = None;
        }
        let (changed, submitted) = ui.text_entry(field, &mut self.code_entry, 24, "Map code");
        if changed {
            self.code_note = None;
        }
        let differs = self.code_entry != map_code(seed);
        let used = ui.button(use_btn, "Use", ButtonStyle::Normal, differs);
        if !(used || (submitted && differs)) {
            return None;
        }
        match parse_map_code(&self.code_entry) {
            Some(code) => {
                // The same map typed another way (lower case, no dashes)
                // shows as its tidy code again.
                self.code_for = None;
                (code != seed).then_some(code)
            }
            None => {
                self.code_note = Some(NOT_A_CODE);
                None
            }
        }
    }

    /// The map picture in `r` (square): the ground and the start
    /// positions when the game has made the map `key`, a grey box until
    /// then. Drawing it is what asks the game for that map.
    fn draw_map_preview(&mut self, ui: &mut Ui, r: Rect, key: MapPreviewKey) {
        self.wanted_preview = Some(key);
        let Some(p) = self.current_preview() else {
            ui.draw.rect(r, theme::FIELD_CLOTH);
            ui.draw.text_centered(r, 1, theme::DISABLED_INK, "...");
            ui.draw.border(r, 2, theme::EDGE);
            return;
        };
        ui.draw.picture(r, &p.picture);
        let inner = r.inset(3);
        for s in &p.starts {
            let x = r.x + (s[0] * r.w as f32) as i32;
            let y = r.y + (s[1] * r.h as f32) as i32;
            if inner.contains(x, y) {
                ui.draw
                    .rect(Rect::new(x - 3, y - 3, 7, 7), theme::FIELD_CLOTH);
                ui.draw.rect(Rect::new(x - 2, y - 2, 5, 5), theme::MADDER);
            }
        }
        ui.draw.border(r, 2, theme::EDGE);
    }

    /// Whether the Controls page is waiting for a key.
    pub fn capturing_key(&self) -> bool {
        self.screen == Screen::Settings && self.keys_page.capture.is_some()
    }

    /// Note that the keyboard prints `ch` on `key`. It is kept from the next
    /// save on: a battle is no time to write a file.
    pub fn learn_key(&mut self, key: &str, ch: &str) {
        self.unsaved_letters |= self.settings.keys.learn(key, ch);
    }

    /// The game is closing: keep what [`Menu::learn_key`] noted.
    pub fn keep_letters(&mut self) {
        if self.unsaved_letters {
            self.save_settings();
        }
    }

    /// Switch fullscreen from its keys, and save it at once.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.settings.fullscreen = on;
        self.save_settings();
    }

    /// Keep the way back into the match just joined, for Rejoin.
    fn keep_pass(&mut self) {
        let pass = self.net.pass().map_or(String::new(), |p| format!("{p:x}"));
        if self.settings.last_pass != pass {
            self.settings.last_pass = pass;
            self.save_settings();
        }
    }

    fn save_settings(&mut self) {
        self.settings.sanitize();
        self.unsaved_letters = false;
        if let Some(path) = &self.settings_path
            && let Err(e) = self.settings.save(path)
        {
            gc_platform::logln!(
                "grubcraft: could not save settings to {}: {e}",
                path.display()
            );
        }
    }

    /// Lay out, draw and handle one frame. Call between `Ui::begin_frame`
    /// and `Ui::end_frame`.
    pub fn frame(&mut self, ui: &mut Ui) -> MenuAction {
        self.wanted_preview = None;
        for event in self.net.poll() {
            match event {
                NetEvent::Started(start) => {
                    self.keep_pass();
                    return MenuAction::StartMatch(start);
                }
                NetEvent::Left(why) => {
                    self.show(Screen::Play);
                    self.message = Some((why, true));
                }
            }
        }
        let (w, h) = ui.screen;
        // The main menu shades its own side of the scene.
        if self.screen != Screen::Main || (self.welcome && !self.in_match) {
            ui.draw.rect(Rect::new(0, 0, w, h), theme::SCRIM);
        }
        let mut escape = ui.input.escape;
        if escape && ui.text_focused() {
            ui.reset();
            escape = false;
        }
        match self.screen {
            Screen::Main if self.welcome && !self.in_match && self.no_matches.is_none() => {
                self.welcome_card(ui, escape)
            }
            Screen::Main => self.main_screen(ui, escape),
            Screen::Skirmish => self.skirmish_screen(ui, escape),
            Screen::Play => self.play_screen(ui, escape),
            Screen::Lobby => self.lobby_screen(ui, escape),
            Screen::Army => self.army_screen(ui, escape),
            Screen::Replays => self.replays_screen(ui, escape),
            Screen::Saves => self.saves_screen(ui, escape),
            Screen::Settings => self.settings_screen(ui, escape),
            Screen::Learn => self.learn_screen(ui, escape),
            Screen::Primer => self.primer_screen(ui, escape),
        }
    }

    fn main_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let (w, h) = ui.screen;
        let surrender = self.in_match && self.surrender != SurrenderItem::Hidden;
        let count = 9
            + i32::from(self.in_match)
            + i32::from(surrender)
            + i32::from(self.saves.next().is_some())
            + i32::from(self.saves.more());
        // The update line goes under the panel, between matches. The panel
        // makes room for it only in a window too short to fit it below, so
        // the buttons don't move when the line appears in most windows.
        let show_update = self.update.is_some() && !self.in_match;
        // Short windows lose the line under the name, then room.
        let tall = h >= 560;
        let mark_w = if tall { 440.min(w - 48) } else { 300 };
        let mark = Rect::new(
            LEFT - 26,
            if tall { 34 } else { 8 },
            mark_w,
            mark_w * 130 / 640,
        );
        let head = mark.bottom() + if tall { 52 } else { 6 };
        let below = 36 + i32::from(show_update) * (UPDATE_STRIP_H + 12);
        let step = ((h - below - head) / count).clamp(26, 50);
        let panel = Rect::new(LEFT, head, 380.min(w - 2 * LEFT), count * step);
        let (button_h, gap) = (step - step / 8, step / 8);
        // The scene stays clear at the right; the column stands in shade.
        let shade = Rect::new(0, 0, (w * 3 / 5).max(620), h);
        ui.draw.fade(shade, Fade::Right, [5, 5, 7, 235]);
        ui.draw
            .fade(Rect::new(0, h - 140, w, 140), Fade::Up, [5, 5, 7, 200]);
        ui.draw.inner(Rect::new(0, 0, w, h), 220, [0, 0, 0, 120]);
        ui.draw.sprite(mark, Part::Wordmark, PLAIN);
        if tall {
            ui.label(
                LEFT + 2,
                mark.bottom() + 6,
                1,
                if self.no_matches.is_some() {
                    theme::BAD_INK
                } else {
                    theme::INK_MUTED
                },
                self.no_matches
                    .unwrap_or("Command regiments across the body of a fallen Titan"),
            );
            let line = Rect::new(LEFT, mark.bottom() + 32, 360, 1);
            ui.draw.fade(line, Fade::Right, theme::BRONZE);
        }
        let mut stack = Stack {
            x: panel.x,
            y: panel.y,
            w: panel.w,
            gap,
        };
        let mut action = MenuAction::None;
        let playable = self.no_matches.is_none();
        if self.in_match && ui.menu_item(stack.next(button_h), "Resume", ButtonStyle::Primary, true)
        {
            action = MenuAction::Resume;
        }
        // The match that was left comes first: the way back in.
        if let Some(saved) = self.saves.next() {
            let style = if self.in_match {
                ButtonStyle::Normal
            } else {
                ButtonStyle::Primary
            };
            let r = stack.next(button_h);
            let label = fit(&format!("Continue ({})", saved.label), 2, r.w - 16);
            // One played with friends asks first whether they are coming.
            let (path, alone) = (saved.path.clone(), saved.friends.is_empty());
            if ui.menu_item(r, &label, style, playable) {
                if alone {
                    let online = false;
                    action = MenuAction::Continue { path, online };
                } else {
                    self.saves.page = 0;
                    self.go(ui, Screen::Saves);
                }
            }
        }
        if self.saves.more() {
            let r = stack.next(button_h);
            if ui.menu_item(r, "Saved matches", ButtonStyle::Normal, playable) {
                self.saves.page = 0;
                self.go(ui, Screen::Saves);
            }
        }
        let primary = if self.in_match || self.saves.next().is_some() {
            ButtonStyle::Normal
        } else {
            ButtonStyle::Primary
        };
        if ui.menu_item(stack.next(button_h), "Skirmish", primary, playable) {
            self.go(ui, Screen::Skirmish);
        }
        if ui.menu_item(
            stack.next(button_h),
            "Play with friends",
            ButtonStyle::Normal,
            playable,
        ) {
            self.go(ui, Screen::Play);
        }
        let sandbox = if self.in_match {
            "New sandbox"
        } else {
            "Sandbox"
        };
        if ui.menu_item(stack.next(button_h), sandbox, ButtonStyle::Normal, playable) {
            action = MenuAction::StartSandbox;
        }
        if surrender {
            action = self.surrender_item(ui, stack.next(button_h), action);
        }
        if ui.menu_item(
            stack.next(button_h),
            "Replays",
            ButtonStyle::Normal,
            playable,
        ) {
            self.go(ui, Screen::Replays);
            action = MenuAction::ListReplays;
        }
        if ui.menu_item(stack.next(button_h), "Learn", ButtonStyle::Normal, playable) {
            self.go(ui, Screen::Learn);
        }
        if ui.menu_item(stack.next(button_h), "Guide", ButtonStyle::Normal, true) {
            action = MenuAction::OpenGuide;
        }
        if ui.menu_item(
            stack.next(button_h),
            "Unit viewer",
            ButtonStyle::Normal,
            playable,
        ) {
            action = MenuAction::OpenViewer;
        }
        if ui.menu_item(stack.next(button_h), "Settings", ButtonStyle::Normal, true) {
            self.go(ui, Screen::Settings);
        }
        let quit = if cfg!(target_os = "macos") {
            "Quit"
        } else {
            "Exit"
        };
        if ui.menu_item(stack.next(button_h), quit, ButtonStyle::Normal, true) {
            action = MenuAction::Quit;
        }
        // (A match that can't be gone on with is no reason to wait.)
        let goes_on = self.saves.next().is_some() && self.no_matches.is_none();
        if show_update
            && let Some(note) = &self.update
            && let Some(asked) = update_strip(ui, panel, note, goes_on)
        {
            action = asked;
        }
        let version = format!("Grubcraft {}", self.version);
        let hint = "Esc closes menus";
        // The update line reaches down over them in a short window.
        let clear = !show_update || panel.bottom() + 12 + UPDATE_STRIP_H <= h - 24;
        if clear {
            ui.label(12, h - 24, 1, theme::MUTED, &version);
            ui.label_right(w - 12, h - 24, 1, theme::MUTED, hint);
        }
        // Why a button did nothing (the unit viewer without its models),
        // on the bottom line between the version and the hint.
        let said = self.message.as_ref().map(|(text, _)| &**text);
        if let Some(text) = said.or(self.no_matches.filter(|_| !tall && clear)) {
            let side = 12 + text_width(&version, 1).max(text_width(hint, 1)) + 16;
            let room = (w - 2 * side).max(64);
            let line = Rect::new(0, h - 24, w, 16);
            ui.label_centered(line, 1, theme::BAD_INK, &fit(text, 1, room));
        }
        if escape && self.in_match {
            if self.surrender_sure {
                // Esc first takes the question back.
                self.surrender_sure = false;
            } else {
                action = MenuAction::Resume;
            }
        }
        action
    }

    /// The Surrender button: the first click asks "Sure? Click again",
    /// the second gives up. Greyed (with the reason beside it) while the
    /// armies deploy or the battle is decided. Any other click, or Esc,
    /// takes the question back.
    fn surrender_item(&mut self, ui: &mut Ui, r: Rect, action: MenuAction) -> MenuAction {
        let usable = self.surrender == SurrenderItem::Ready;
        let label = if self.surrender_sure {
            "Sure? Click again"
        } else {
            "Surrender"
        };
        // Never the primary button: Enter must not give up the match.
        let clicked = ui.menu_item(r, label, ButtonStyle::Normal, usable);
        if let SurrenderItem::Off(why) = self.surrender {
            let (mx, my) = ui.input.mouse;
            if r.contains(mx, my) {
                ui.label_centered(
                    Rect::new(0, ui.screen.1 - 48, ui.screen.0, 16),
                    1,
                    theme::MUTED,
                    why,
                );
            }
        } else if self.surrender_sure {
            ui.label_centered(
                Rect::new(0, ui.screen.1 - 48, ui.screen.0, 16),
                1,
                theme::MUTED,
                "Your team gives up and the battle is lost. Esc to cancel.",
            );
        }
        if clicked && usable {
            if self.surrender_sure {
                self.surrender_sure = false;
                return MenuAction::Surrender;
            }
            self.surrender_sure = true;
        } else if ui.input.pressed && !r.contains(ui.input.mouse.0, ui.input.mouse.1) {
            self.surrender_sure = false;
        }
        action
    }

    fn play_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let k = (ui.screen.1 as f32 / 720.0).clamp(0.72, 1.0);
        let sp = |n: i32| (n as f32 * k).round() as i32;
        // Six host rows (map, map code, mode, tempo, victory, password),
        // then the Host and Back buttons, which keep a fixed pixel size. A
        // Siege on a map without its own works has a seventh, its Fortress.
        let fortress =
            self.host.mode == GameMode::Siege && crate::lobby::story_map(self.host.map).is_none();
        let rows = 6 + i32::from(fortress);
        let panel = centered(ui.screen, 880, sp(64 + 74 + rows * 48 + 8) + 124);
        ui.panel(panel);
        ui.header(
            panel,
            "Play with friends",
            "Host a game, or join one on your network.",
        );
        let card_w = (panel.w - 72) / 2;
        let top = panel.y + sp(64);

        // Host card.
        let mut s = Stack {
            x: panel.x + 24,
            y: top,
            w: card_w,
            gap: sp(12),
        };
        ui.label(s.x, s.y, 2, theme::MADDER_INK, "Host a game");
        s.skip(sp(40));
        let hint_y = s.y;
        s.skip(sp(34));
        // The map, a button for another one like it, and the map's code
        // (to type in one a friend shared).
        let map_row = s.next(sp(36));
        let new_w = 96;
        let mut map = self.host.map;
        let map_r = Rect::new(map_row.x, map_row.y, map_row.w - new_w - 8, map_row.h);
        if ui.stepper(map_r, "Map", &mut map, maps_for(self.host.mode)) {
            self.host.map = map;
        }
        let new_r = Rect::new(map_row.right() - new_w, map_row.y, new_w, map_row.h);
        if ui.button(new_r, "New map", ButtonStyle::Normal, true) {
            self.host.map_seed = fresh_map_seed();
        }
        let code_row = s.next(sp(36));
        let use_w = 64;
        let field = Rect::new(code_row.x, code_row.y, code_row.w - use_w - 8, code_row.h);
        let use_r = Rect::new(code_row.right() - use_w, code_row.y, use_w, code_row.h);
        if let Some(seed) = self.code_box(ui, field, use_r, self.host.map_seed) {
            self.host.map_seed = seed;
        }
        let (hint, hint_color) = match self.code_note {
            Some(note) => (note, theme::BAD_INK),
            None => (
                "Friends on your Wi-Fi see it automatically.",
                theme::INK_MUTED,
            ),
        };
        ui.label(s.x, hint_y, 1, hint_color, hint);
        // The map's picture sits beside the three rows below it (mode,
        // tempo and victory); the password has the card's full width under
        // them.
        let pv = 3 * sp(36) + 2 * sp(12);
        let preview_r = Rect::new(s.x + card_w - pv, s.y, pv, pv);
        s.w = card_w - pv - 12;
        let mode_names = GameMode::ALL.map(GameMode::name);
        let mut mode = GameMode::ALL
            .iter()
            .position(|&m| m == self.host.mode)
            .unwrap_or(0);
        if ui.stepper(s.next(sp(36)), "Mode", &mut mode, &mode_names) {
            self.host.set_mode(GameMode::ALL[mode]);
        }
        // A Siege has a clock where the others have a tempo, and its war
        // chest and holdings settle the victory: no Victory row.
        if self.host.mode == GameMode::Siege {
            let names = SiegeClock::ALL.map(SiegeClock::name);
            let mut at = SiegeClock::ALL
                .iter()
                .position(|&c| c == self.host.siege_clock)
                .unwrap_or(0);
            if ui.stepper(s.next(sp(36)), "Siege clock", &mut at, &names) {
                self.host.siege_clock = SiegeClock::ALL[at];
            }
            // The fortress is laid on a map without its own works.
            if fortress {
                let names = SiegeFortress::ALL.map(SiegeFortress::name);
                let mut at = SiegeFortress::ALL
                    .iter()
                    .position(|&f| f == self.host.siege_fortress)
                    .unwrap_or(0);
                if ui.stepper(s.next(sp(36)), "Fortress", &mut at, &names) {
                    self.host.siege_fortress = SiegeFortress::ALL[at];
                }
            }
            let mut both = usize::from(self.host.play_both);
            if ui.stepper(s.next(sp(36)), "Play both sides", &mut both, &["Off", "On"]) {
                self.host.play_both = both == 1;
            }
        } else {
            let tempo_names: Vec<&str> = Tempo::ALL.iter().map(|t| t.name()).collect();
            let mut tempo = Tempo::ALL
                .iter()
                .position(|&t| t == self.host.tempo)
                .unwrap_or(0);
            if ui.stepper(s.next(sp(36)), "Tempo", &mut tempo, &tempo_names) {
                self.host.tempo = Tempo::ALL[tempo];
            }
            let victory_names: Vec<&str> = Victory::ALL.iter().map(|v| v.name()).collect();
            let mut victory = Victory::ALL
                .iter()
                .position(|&v| v == self.host.victory)
                .unwrap_or(0);
            if ui.stepper(s.next(sp(36)), "Victory", &mut victory, &victory_names) {
                self.host.victory = Victory::ALL[victory];
            }
        }
        s.w = card_w;
        let mut password = std::mem::take(&mut self.host_password);
        ui.text_field(s.next(sp(36)), &mut password, 24, "Password (optional)");
        self.host_password = password;
        // A Field Battle map is made for the players in it; the card can't
        // know yet, so it shows the size two players get.
        let key = preview_key(&self.host, 2);
        self.draw_map_preview(ui, preview_r, key);
        s.skip(sp(8));
        let host_btn = Rect::new(s.x, panel.bottom() - sp(64) - 60, card_w, 52);
        if ui.button(host_btn, "Host", ButtonStyle::Primary, true) {
            let me = self.profile();
            match self.net.host(&me, self.host.clone(), &self.host_password) {
                Ok(()) => {
                    // The computer players of the last lobby take their
                    // places again.
                    if let Some(memory) = &self.settings.host {
                        memory.seat(&mut self.net);
                    }
                    self.go(ui, Screen::Lobby);
                }
                Err(e) => self.message = Some((e.to_string(), true)),
            }
        }

        // Join card.
        let mut s = Stack {
            x: panel.x + 48 + card_w,
            y: top,
            w: card_w,
            gap: sp(12),
        };
        ui.label(s.x, s.y, 2, theme::MADDER_INK, "Join a game");
        s.skip(sp(40));
        ui.label(s.x, s.y, 1, theme::INK_MUTED, "Games on your network:");
        s.skip(sp(24));
        let list = Rect::new(s.x, s.y, s.w, sp(112));
        ui.draw.rect(list, theme::FIELD_CLOTH);
        ui.draw.border(list, 2, theme::EDGE);
        let games: Vec<_> = self.net.discovered().to_vec();
        if games.is_empty() {
            ui.label_centered(list, 1, theme::DISABLED_INK, "No games found yet");
        }
        const LISTED: usize = 3;
        for (i, g) in games.iter().take(LISTED).enumerate() {
            let row = Rect::new(
                list.x + 4,
                list.y + 4 + i as i32 * sp(34),
                list.w - 8,
                sp(30),
            );
            if ui.row(
                row,
                self.selected_game.as_deref() == Some(g.address.as_str()),
            ) {
                self.selected_game = Some(g.address.clone());
            }
            let text = format!(
                "{}  {}  {}/{}{}{}",
                g.host,
                g.map,
                g.players,
                g.max_players,
                if g.saved {
                    "  (saved match)"
                } else if g.playing {
                    "  (in progress)"
                } else {
                    ""
                },
                if g.locked { "  (password)" } else { "" }
            );
            let ty = row.y + (row.h - 16) / 2;
            ui.label(row.x + 8, ty, 1, theme::INK, &fit(&text, 1, row.w - 96));
            if !crate::lobby::plays_with(&g.version, &self.version) {
                ui.label_right(row.right() - 8, ty, 1, theme::BAD_INK, &g.version);
            }
        }
        // Games come and go while the player types: the fields below keep
        // the same ids whatever the list shows.
        ui.reserve_ids(LISTED - games.len().min(LISTED));
        s.y = list.bottom() + sp(14);
        let mut address = std::mem::take(&mut self.address);
        if ui.text_field(s.next(sp(36)), &mut address, 40, "Address or join code") {
            self.selected_game = None;
        }
        self.address = address;
        let mut password = std::mem::take(&mut self.join_password);
        ui.text_field(
            s.next(sp(36)),
            &mut password,
            24,
            "Password, if the host set one",
        );
        self.join_password = password;
        let join_btn = Rect::new(s.x, panel.bottom() - sp(64) - 60, card_w, 52);
        // A game that has gone, or fallen off the rows shown, is no longer
        // picked: it would come back unseen if it reappeared.
        let shown = |a: &String| games.iter().take(LISTED).any(|g| &g.address == a);
        if self.selected_game.as_ref().is_some_and(|a| !shown(a)) {
            self.selected_game = None;
        }
        // A game listed without a password is joined without one, whatever
        // is left in the box.
        let picked = self
            .selected_game
            .as_ref()
            .and_then(|a| games.iter().find(|g| &g.address == a));
        let (target, password) = match picked {
            Some(g) if !g.locked => (g.address.clone(), ""),
            Some(g) => (g.address.clone(), self.join_password.as_str()),
            None => (self.address.trim().to_string(), self.join_password.as_str()),
        };
        // After a crash or a restart: back to the last game joined, without
        // finding it again (its password, if any, still goes in the box).
        let last = self.settings.last_game.clone();
        let (join_btn, rejoin_btn) = if last.is_empty() {
            (join_btn, None)
        } else {
            let half = (join_btn.w - 12) / 2;
            (
                Rect::new(join_btn.x, join_btn.y, half, join_btn.h),
                Some(Rect::new(
                    join_btn.right() - half,
                    join_btn.y,
                    half,
                    join_btn.h,
                )),
            )
        };
        // The footer's error box takes these hints' places while it shows.
        if self.message.is_none() {
            if target.is_empty() {
                let hint = "Pick a game above, or type its address.";
                for (i, line) in wrap(hint, 1, join_btn.w).iter().take(2).enumerate() {
                    let y = join_btn.bottom() + 8 + i as i32 * 16;
                    ui.label(join_btn.x, y, 1, theme::INK_MUTED, line);
                }
            }
            if let Some(r) = rejoin_btn {
                let to = fit(&last, 1, r.w);
                ui.label(r.x, r.bottom() + 8, 1, theme::INK_MUTED, &to);
            }
        }
        let mut join_to = None;
        if ui.button(join_btn, "Join", ButtonStyle::Normal, !target.is_empty()) {
            join_to = Some((target, password.to_string()));
        }
        if let Some(r) = rejoin_btn
            && ui.button(r, "Rejoin", ButtonStyle::Normal, true)
        {
            join_to = Some((last.clone(), self.join_password.clone()));
        }
        if let Some((target, password)) = join_to {
            let mut me = self.profile();
            if self.settings.last_game == target {
                // For the host it came from only.
                me.pass = u128::from_str_radix(&self.settings.last_pass, 16).unwrap_or(0);
            }
            match self.net.join(&me, &target, &password) {
                Ok(()) => {
                    if self.settings.last_game != target {
                        self.settings.last_game = target;
                        self.settings.last_pass.clear();
                        self.save_settings();
                    }
                    self.go(ui, Screen::Lobby);
                }
                Err(e) => self.message = Some((e.to_string(), true)),
            }
        }

        // Footer: Back, and beside it why hosting or joining failed, on a
        // light box of its own clear of the Host and Join buttons.
        let back = Rect::new(panel.x + 24, panel.bottom() - 52, 140, 44);
        if let Some((text, is_error)) = &self.message {
            let color = if *is_error {
                theme::BAD_INK
            } else {
                theme::GOOD_INK
            };
            let note = Rect::new(
                back.right() + 16,
                back.y,
                panel.right() - 24 - back.right() - 16,
                back.h,
            );
            ui.draw.rect(note, theme::FIELD_CLOTH);
            ui.draw.border(note, 1, color);
            let room = note.w - 16;
            // Two lines at most, broken at spaces.
            let mut lines = wrap(text, 1, room);
            if lines.len() > 2 {
                lines[1] = fit(&lines[1..].join(" "), 1, room);
                lines.truncate(2);
            }
            let top = note.y + (note.h - lines.len() as i32 * 18 + 2) / 2;
            for (i, line) in lines.iter().enumerate() {
                ui.label(note.x + 8, top + i as i32 * 18, 1, color, line);
            }
        }
        if ui.button(back, "Back", ButtonStyle::Normal, true) || escape {
            self.go(ui, Screen::Main);
        }
        MenuAction::None
    }

    fn lobby_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let Some(lobby) = self.net.lobby().cloned() else {
            self.go(ui, Screen::Play);
            return MenuAction::None;
        };
        let Some(me) = lobby.slots.get(lobby.local_slot) else {
            self.go(ui, Screen::Play);
            return MenuAction::None;
        };
        if lobby.is_host {
            self.remember_lobby();
        }
        let k = (ui.screen.1 as f32 / 720.0).clamp(0.72, 1.0);
        let sp = |n: i32| (n as f32 * k).round() as i32;
        // Header and settings, the map's picture and code, one row per lobby
        // slot, then the footer (three lines of text and the buttons, which
        // keep a fixed pixel size).
        let (row_h, preview_side) = lobby_sizes(ui.screen.1, k);
        let strip_h = preview_side.max(sp(36));
        let row_gap = sp(6);
        let rows_h = MAX_PLAYERS as i32 * (row_h + row_gap);
        let panel = centered(
            ui.screen,
            880,
            sp(64 + 36 + 20 + 4) + strip_h + rows_h + 124,
        );
        ui.panel(panel);
        ui.header(panel, "Lobby", "");
        // Match settings: the host edits, everyone sees.
        let mut settings = lobby.settings.clone();
        let col_w = (panel.w - 48 - 36) / 4;
        let y = panel.y + sp(64);
        let slot_rect = |i: i32| Rect::new(panel.x + 24 + i * (col_w + 12), y, col_w, sp(36));
        // How big the map is has no room in the four columns: it sits in
        // the header, between the title and the build, clear of them
        // (a shipped Conquest map has its own size, and no Size).
        let sized = settings.has_map_size();
        const HEADING: &str = "Match rules";
        ui.label(panel.x + 164, panel.y + 24, 1, theme::MADDER_INK, HEADING);
        let after = panel.x + 164 + text_width(HEADING, 1) + 12;
        let conquest = settings.mode == GameMode::Conquest;
        let size_w = if conquest { 164 } else { 200 };
        let size_r = Rect::new(after, panel.y + 14, size_w, sp(36));
        let omen_x = if sized { size_r.right() + 12 } else { after };
        let omen_r = Rect::new(omen_x, size_r.y, 205, size_r.h);
        // The header's right end: the host (whom the rows below show too,
        // so not in a Conquest match, which has its Omen there) and the
        // build, as much of it as there is room for.
        let mut build = format!("Build {}", lobby.host_version);
        if !conquest {
            // A joiner isn't told whose the lobby is: the first in it hosts,
            // but after a saved match that somebody else went on with.
            let host = if lobby.is_host {
                lobby.slots.get(lobby.local_slot)
            } else {
                lobby.slots.iter().find(|s| s.kind == SlotKind::Human)
            };
            build = format!("Host: {}   {build}", host.map_or("", |s| s.name.as_str()));
        }
        let from = if conquest { omen_r } else { size_r }.right() + 12;
        let end = panel.right() - 24;
        let build = fit(&build, 1, end - from);
        ui.label_right(end, panel.y + 24, 1, theme::INK_MUTED, &build);
        // The footer, after Leave: a Field Battle has Army, then whether
        // champions may duel before a battle with a computer player. A
        // Conquest match has no Army, and which victories count and how
        // fast its seasons turn take the room.
        let start = Rect::new(panel.right() - 24 - 200, panel.bottom() - 56, 200, 48);
        let footer = |x: i32, w: i32| {
            let w = w.min(start.x - 8 - (panel.x + x));
            Rect::new(panel.x + x, panel.bottom() - 52, w, 44)
        };
        // A Conquest match has four settings there, in two rows of two
        // half-height steppers: Victory and Seasons over Titan Events and
        // Gut Fog.
        let half_w = 234.min((start.x - 8 - (panel.x + 172) - 8) / 2);
        let half = |col: i32, row: i32| {
            Rect::new(
                panel.x + 172 + col * (half_w + 8),
                panel.bottom() - 52 + row * 23,
                half_w,
                21,
            )
        };
        let (victory_r, champions_r) = if settings.mode == GameMode::Conquest {
            (half(0, 0), half(1, 0))
        } else {
            (footer(172, 0), footer(24 + 148 + 140 + 12, 320))
        };
        let (titan_r, fog_r) = (half(0, 1), half(1, 1));
        // A Siege has no Army or Victory there: the room after Leave holds
        // the Fortress, on a map without its own works.
        let fortress_r = footer(172, 140);
        let fortress =
            settings.mode == GameMode::Siege && crate::lobby::story_map(settings.map).is_none();
        const CHAMPIONS: &str = "Champions before AI battles";
        let mut changed = false;
        if lobby.is_host {
            let mut map = settings.map;
            // Only the map's name: its column is too narrow for "Map: " and
            // the longer names too.
            if ui.stepper(slot_rect(0), "", &mut map, maps_for(settings.mode)) {
                settings.map = map;
                changed = true;
            }
            let mode_names = GameMode::ALL.map(GameMode::name);
            let mut mode = GameMode::ALL
                .iter()
                .position(|&m| m == settings.mode)
                .unwrap_or(0);
            if ui.stepper(slot_rect(1), "Mode", &mut mode, &mode_names) {
                settings.set_mode(GameMode::ALL[mode]);
                changed = true;
            }
            // Tempo is for Conquest; a Field Battle has a points budget and
            // a Siege a clock (its war chest replaces the starting stores).
            if settings.mode == GameMode::Siege {
                let names = SiegeClock::ALL.map(SiegeClock::name);
                let mut at = SiegeClock::ALL
                    .iter()
                    .position(|&c| c == settings.siege_clock)
                    .unwrap_or(0);
                if ui.stepper(slot_rect(2), "Clock", &mut at, &names) {
                    settings.siege_clock = SiegeClock::ALL[at];
                    changed = true;
                }
            } else if settings.mode == GameMode::FieldBattle {
                let names = Budget::ALL.map(|b| thousands(b.points()));
                let names = names.each_ref().map(String::as_str);
                let mut budget = Budget::ALL
                    .iter()
                    .position(|&b| b == settings.budget)
                    .unwrap_or(0);
                if ui.stepper(slot_rect(2), "Points", &mut budget, &names) {
                    settings.budget = Budget::ALL[budget];
                    changed = true;
                }
            } else {
                let tempo_names: Vec<&str> = Tempo::ALL.iter().map(|t| t.name()).collect();
                let mut tempo = Tempo::ALL
                    .iter()
                    .position(|&t| t == settings.tempo)
                    .unwrap_or(0);
                if ui.stepper(slot_rect(2), "Tempo", &mut tempo, &tempo_names) {
                    settings.tempo = Tempo::ALL[tempo];
                    changed = true;
                }
            }
            let drop_names: Vec<&str> = OnDrop::ALL.iter().map(|d| d.name()).collect();
            let mut on_drop = OnDrop::ALL
                .iter()
                .position(|&d| d == settings.on_drop)
                .unwrap_or(0);
            if ui.stepper(slot_rect(3), "On drop", &mut on_drop, &drop_names) {
                settings.on_drop = OnDrop::ALL[on_drop];
                changed = true;
            }
            if fortress {
                let names = SiegeFortress::ALL.map(SiegeFortress::name);
                let mut at = SiegeFortress::ALL
                    .iter()
                    .position(|&f| f == settings.siege_fortress)
                    .unwrap_or(0);
                if ui.stepper(fortress_r, "Fortress", &mut at, &names) {
                    settings.siege_fortress = SiegeFortress::ALL[at];
                    changed = true;
                }
            }
            if settings.mode == GameMode::Conquest {
                let names: Vec<&str> = Victory::ALL.iter().map(|v| v.name()).collect();
                let mut victory = Victory::ALL
                    .iter()
                    .position(|&v| v == settings.victory)
                    .unwrap_or(0);
                if ui.stepper(victory_r, "Victory", &mut victory, &names) {
                    settings.victory = Victory::ALL[victory];
                    changed = true;
                }
            }
            if sized {
                let names = MapSize::ALL.map(MapSize::name);
                let mut size = MapSize::ALL
                    .iter()
                    .position(|&z| z == settings.map_size)
                    .unwrap_or(0);
                if ui.stepper(size_r, "Size", &mut size, &names) {
                    settings.map_size = MapSize::ALL[size];
                    changed = true;
                }
            }
            if settings.mode == GameMode::Conquest {
                let names = YearSetting::ALL.map(YearSetting::name);
                let mut at = YearSetting::ALL
                    .iter()
                    .position(|&y| y == settings.seasons)
                    .unwrap_or(0);
                if ui.stepper(champions_r, "Seasons", &mut at, &names) {
                    settings.seasons = YearSetting::ALL[at];
                    changed = true;
                }
                let names = OmenSetting::ALL.map(OmenSetting::name);
                let mut at = OmenSetting::ALL
                    .iter()
                    .position(|&o| o == settings.omen)
                    .unwrap_or(0);
                if ui.stepper(omen_r, "Omen", &mut at, &names) {
                    settings.omen = OmenSetting::ALL[at];
                    changed = true;
                }
                let mut on = usize::from(!settings.titan_events);
                if ui.stepper(titan_r, "Titan Events", &mut on, &["On", "Off"]) {
                    settings.titan_events = on == 0;
                    changed = true;
                }
                let names = FogSetting::ALL.map(FogSetting::name);
                let mut at = FogSetting::ALL
                    .iter()
                    .position(|&f| f == settings.gut_fog)
                    .unwrap_or(0);
                if ui.stepper(fog_r, "Gut Fog", &mut at, &names) {
                    settings.gut_fog = FogSetting::ALL[at];
                    changed = true;
                }
            } else if settings.mode == GameMode::Siege {
                // A Siege has no champions' duels: the room holds Play both
                // sides, and says when round 2 is on.
                let mut on = usize::from(settings.play_both);
                let label = if settings.round() == 2 {
                    "Both sides, round 2"
                } else {
                    "Play both sides"
                };
                if ui.stepper(champions_r, label, &mut on, &["Off", "On"]) {
                    settings.play_both = on == 1;
                    changed = true;
                }
            } else {
                changed |= ui.toggle(champions_r, CHAMPIONS, &mut settings.champions);
            }
        } else {
            // Guests read the rules as one summary.
            let room = panel.w - 48;
            let row = Rect::new(panel.x + 24, y, room, sp(36));
            for (i, line) in wrap(&rules_summary(&settings), 1, room)
                .iter()
                .take(2)
                .enumerate()
            {
                ui.label(row.x, row.y + i as i32 * LINE_H + 2, 1, theme::INK, line);
            }
        }

        // The map: its picture (when there is room), its name and its code.
        // The host can ask for a new map or type in a code; everyone sees
        // the code.
        let strip = Rect::new(panel.x + 24, y + sp(36) + sp(10), panel.w - 48, strip_h);
        let (mut x, mut w) = (strip.x, strip.w);
        if preview_side > 0 {
            let occupied = lobby.slots.iter().filter(|s| s.occupied()).count();
            let picture = Rect::new(strip.x, strip.y, preview_side, preview_side);
            let key = preview_key(&settings, occupied);
            self.draw_map_preview(ui, picture, key);
            (x, w) = (strip.x + preview_side + 16, strip.w - preview_side - 16);
            let name = settings.map_name();
            // The time of day has the name row's right end.
            let sky = if strip_h >= 2 * sp(36) + sp(4) {
                TIME_OF_DAY_W
            } else {
                2 * SKY_NARROW_W + 8
            };
            // Big letters, or small ones for a name too long for them
            // ("Measured: Random").
            let name_room = (w - sky - 16).max(0);
            if text_width(name, 2) <= name_room {
                ui.label(x, strip.y, 2, theme::INK, name);
            } else {
                ui.label(x, strip.y + 4, 1, theme::INK, &fit(name, 1, name_room));
            }
            // The red squares on the picture, said once, if there is room
            // over the map code's row.
            if strip.y + 38 + 14 <= strip.bottom() - sp(36) {
                // An Omen says what it does in the place of that.
                let omen = settings.omen_in_play().brief();
                let hint = if !omen.is_empty() {
                    omen
                } else if crate::lobby::story_map(settings.map).is_some()
                    && settings.mode == GameMode::Siege
                {
                    "The map sets the camps and the keep."
                } else {
                    "Red squares are the start positions."
                };
                ui.label(x, strip.y + 38, 1, theme::INK_MUTED, hint);
                // A launch map or a Siege map says what it is, in the rows
                // above the map code that have room for it.
                if let Some(blurb) = crate::lobby::map_blurb(settings.mode, settings.map) {
                    let top = strip.y + 58;
                    let rows = ((strip.bottom() - sp(36) - top) / 16).max(0) as usize;
                    let room = (w - sky - 16).max(64);
                    for (k, line) in wrap(blurb, 1, room).iter().take(rows).enumerate() {
                        ui.label(x, top + 16 * k as i32, 1, theme::INK_MUTED, line);
                    }
                }
            }
        }
        // The light the match is played in: the host picks, everyone sees.
        // Two rows: the time of day over the weather at the strip's right
        // end, the weather on the map code's row. One row (a short screen,
        // no picture): both narrower, side by side at the code row's end.
        let two_rows = strip_h >= 2 * sp(36) + sp(4);
        let field_x = x + text_width("Map code", 1) + 8;
        let code_end = field_x + CODE_BOX_W + 8 + 52 + 8 + 96;
        let sky_w = if two_rows {
            TIME_OF_DAY_W
        } else {
            SKY_NARROW_W.min((strip.right() - code_end) / 2 - 8)
        };
        let time_r = Rect::new(strip.right() - sky_w, strip.y, sky_w, sp(36));
        let weather_r = if two_rows {
            Rect::new(time_r.x, strip.bottom() - sp(36), sky_w, sp(36))
        } else {
            Rect::new(time_r.x - sky_w - 8, strip.y, sky_w, sp(36))
        };
        // Short labels when narrow: the values say what they are.
        let (time_label, weather_label) = if two_rows {
            ("Time of day", "Weather")
        } else {
            ("", "Sky")
        };
        // A map code note takes the code row's right end while it shows,
        // over the steppers that share that row. A note about another map
        // (New map was pressed under it last frame) is gone: the code box
        // below would drop it before drawing, and the steppers must show.
        if self.code_for != Some(settings.map_seed) {
            self.code_note = None;
        }
        let noting = lobby.is_host && self.code_note.is_some();
        if noting && !two_rows {
        } else if lobby.is_host {
            let names = TimeOfDay::ALL.map(TimeOfDay::name);
            let mut at = TimeOfDay::ALL
                .iter()
                .position(|&t| t == settings.time_of_day)
                .unwrap_or(0);
            if ui.stepper(time_r, time_label, &mut at, &names) {
                settings.time_of_day = TimeOfDay::ALL[at];
                changed = true;
            }
        } else {
            let text = format!("Time of day: {}", settings.time_of_day.name());
            ui.label_centered(time_r, 1, theme::INK, &text);
        }
        if noting {
        } else if lobby.is_host {
            let names = WeatherSetting::ALL.map(WeatherSetting::name);
            let mut at = WeatherSetting::ALL
                .iter()
                .position(|&t| t == settings.weather)
                .unwrap_or(0);
            if ui.stepper(weather_r, weather_label, &mut at, &names) {
                settings.weather = WeatherSetting::ALL[at];
                changed = true;
            }
        } else {
            let text = format!("Weather: {}", settings.weather.name());
            ui.label_centered(weather_r, 1, theme::INK, &text);
        }
        let code_r = Rect::new(x, strip.bottom() - sp(36), w, sp(36));
        let text_y = code_r.y + (code_r.h - 16) / 2;
        ui.label(code_r.x, text_y, 1, theme::INK_MUTED, "Map code");
        if lobby.is_host {
            let field = Rect::new(field_x, code_r.y, CODE_BOX_W, code_r.h);
            let use_r = Rect::new(field.right() + 8, code_r.y, 52, code_r.h);
            let new_r = Rect::new(use_r.right() + 8, code_r.y, 96, code_r.h);
            if let Some(seed) = self.code_box(ui, field, use_r, settings.map_seed) {
                settings.map_seed = seed;
                changed = true;
            }
            if ui.button(new_r, "New map", ButtonStyle::Normal, true) {
                settings.map_seed = fresh_map_seed();
                changed = true;
            }
            if let Some(note) = self.code_note {
                let note_x = new_r.right() + 12;
                // The row's right end is the note's while it shows.
                let end = code_r.right();
                ui.label(
                    note_x,
                    text_y,
                    1,
                    theme::BAD_INK,
                    &fit(note, 1, end - note_x),
                );
            }
        } else {
            let code = map_code(settings.map_seed);
            let scale = if code_r.h >= 32 { 2 } else { 1 };
            let code_y = code_r.y + (code_r.h - 16 * scale) / 2;
            ui.label(field_x, code_y, scale, theme::INK, &code);
        }
        if changed {
            self.net.edit_settings(settings);
        }

        // Player rows.
        let rows_top = strip.bottom() + sp(10);
        for (i, slot) in lobby.slots.iter().enumerate() {
            let row = Rect::new(
                panel.x + 24,
                rows_top + i as i32 * (row_h + row_gap),
                panel.w - 48,
                row_h,
            );
            ui.draw.rect(row, theme::CLOTH);
            let is_me = i == lobby.local_slot;
            let swatch_sz = row_h - 16;
            let swatch = Rect::new(row.x + 8, row.y + 8, swatch_sz, swatch_sz);
            let [r, g, b] = team_color(slot.color, self.settings.colorblind_palette).1;
            let editable =
                slot.occupied() && (is_me || (lobby.is_host && slot.kind == SlotKind::Ai));
            if !slot.occupied() {
                ui.draw.rect(swatch, theme::CLOTH_OFF);
            } else if ui.swatch(swatch, [r, g, b, 255], editable) {
                self.net.edit_slot(i, SlotEdit::Color(slot.color + 1));
            }
            let text_y = row.y + (row.h - 16) / 2;
            let name_x = swatch.right() + 12;
            if !slot.occupied() {
                ui.label(name_x, text_y, 1, theme::DISABLED_INK, "Open slot");
                if lobby.is_host
                    && ui.button(
                        Rect::new(row.right() - 148, row.y + 8, 140, row_h - 16),
                        "Add AI",
                        ButtonStyle::Normal,
                        true,
                    )
                {
                    self.net.edit_slot(i, SlotEdit::Kind(SlotKind::Ai));
                }
                continue;
            }
            let you = if is_me { " (you)" } else { "" };
            ui.label(
                name_x,
                text_y,
                1,
                theme::INK,
                &fit(&format!("{}{you}", slot.name), 1, row.x + 242 - name_x),
            );
            let ctl_h = row_h - 16;
            let faction_r = Rect::new(row.x + 250, row.y + 8, FACTION_W, ctl_h);
            let team_r = Rect::new(faction_r.right() + 8, row.y + 8, TEAM_W, ctl_h);
            let status_r = Rect::new(
                team_r.right() + 8,
                row.y + 8,
                row.right() - team_r.right() - 16,
                ctl_h,
            );
            if editable {
                let names: Vec<&str> = Faction::ALL.iter().map(|f| f.name()).collect();
                let mut fi = slot.faction.index();
                if ui.stepper(faction_r, "", &mut fi, &names) {
                    self.net.edit_slot(i, SlotEdit::Faction(Faction::ALL[fi]));
                }
                let mut ti = slot.team as usize;
                if ui.stepper(team_r, "", &mut ti, team_names(lobby.settings.mode)) {
                    self.net.edit_slot(i, SlotEdit::Team(ti as u8));
                }
            } else {
                ui.label_centered(faction_r, 1, theme::INK, slot.faction.name());
                let team = team_names(lobby.settings.mode)[usize::from(slot.team) % MAX_PLAYERS];
                ui.label_centered(team_r, 1, theme::INK, team);
            }
            match slot.kind {
                SlotKind::Ai if lobby.is_host => {
                    // How well it plays, and a way to send it home.
                    let remove_w = 80;
                    let level_r =
                        Rect::new(status_r.x, status_r.y, status_r.w - remove_w - 8, ctl_h);
                    let remove_r =
                        Rect::new(status_r.right() - remove_w, status_r.y, remove_w, ctl_h);
                    let mut level = slot.ai_level as usize;
                    if ui.stepper(level_r, "", &mut level, &AI_LEVELS) {
                        self.net.edit_slot(i, SlotEdit::AiLevel(level as u8));
                    }
                    if ui.button(remove_r, "Remove", ButtonStyle::Normal, true) {
                        self.net.edit_slot(i, SlotEdit::Kind(SlotKind::Open));
                    }
                }
                SlotKind::Human if is_me && !lobby.is_host => {
                    let mut ready = slot.ready;
                    if ui.toggle(status_r, "Ready", &mut ready) {
                        self.net.edit_slot(i, SlotEdit::Ready(ready));
                    }
                }
                _ => {
                    let (text, color) = if slot.kind == SlotKind::Human && is_me && lobby.is_host {
                        ("Host", theme::MADDER_INK)
                    } else if slot.kind == SlotKind::Ai {
                        (
                            AI_LEVELS[slot.ai_level as usize % AI_LEVELS.len()],
                            theme::INK_MUTED,
                        )
                    } else if slot.ready {
                        ("Ready", theme::GOOD_INK)
                    } else {
                        ("Not ready", theme::INK_MUTED)
                    };
                    ui.label_centered(status_r, 1, color, text);
                }
            }
        }

        // Footer: why we can't start, plus the faction hint for you.
        let mut hint = format!(
            "{}: {} to play.",
            me.faction.name(),
            crate::lobby::faction_difficulty(me.faction)
        );
        let field_battle = lobby.settings.mode == GameMode::FieldBattle;
        let mut hint_color = theme::INK_MUTED;
        if field_battle {
            let budget = lobby.settings.budget.points();
            let spent = army_points(&self.roster, &me.army);
            hint += &if me.army.is_empty() {
                "   Army: picked for you (Army to build your own).".to_string()
            } else if spent > budget {
                hint_color = theme::BAD_INK;
                format!(
                    "   Army over budget: {}.",
                    army_summary(&me.army, spent, budget)
                )
            } else {
                format!("   Army: {}.", army_summary(&me.army, spent, budget))
            };
        }
        let footer_y = rows_top + rows_h + sp(4);
        ui.label(panel.x + 24, footer_y, 1, hint_color, &hint);
        let blocker = lobby.start_blocker();
        let mismatch = !lobby.version_mismatches().is_empty();
        let todo = if lobby.is_host {
            "Pick the map and rules, add computer players, then press Start."
        } else {
            "Pick your faction and colour, then tick Ready."
        };
        ui.label(panel.x + 24, footer_y + 22, 1, theme::INK, todo);
        // Why Start is greyed out, right beside it. Or why Start just
        // failed, until a live reason comes up to say why it is greyed out.
        if blocker.is_some() {
            self.message = None;
        }
        let (why, color) = match (&self.message, &blocker) {
            (Some((text, _)), _) => (text.as_str(), theme::BAD_INK),
            (None, Some(why)) if mismatch => (why.as_str(), theme::BAD_INK),
            (None, Some(why)) => (why.as_str(), theme::INK),
            (None, None) => ("Everyone is ready.", theme::GOOD_INK),
        };
        let why = fit(why, 1, panel.w - 48 - text_width(todo, 1) - 24);
        ui.label_right(panel.right() - 24, footer_y + 22, 1, color, &why);
        let mut action = MenuAction::None;
        if let Some((invite, code)) = self.net.invite() {
            // A Copy button for the code, so the host can paste it to
            // friends, then the codes and addresses.
            let copy = Rect::new(panel.x + 24, footer_y + 41, 64, 22);
            let label = match self.copied {
                None => "Copy",
                Some(true) => "Copied",
                Some(false) => "Failed",
            };
            if ui.button(copy, label, ButtonStyle::Normal, true) {
                action = MenuAction::Copy(code.to_string());
            }
            let x = copy.right() + 8;
            let room = panel.right() - 24 - x;
            ui.label(x, footer_y + 44, 1, theme::INK_MUTED, &fit(invite, 1, room));
        }
        let btn_y = panel.bottom() - 52;
        let leave = ui.button(
            Rect::new(panel.x + 24, btn_y, 140, 44),
            "Leave",
            ButtonStyle::Normal,
            true,
        );
        if field_battle
            && ui.button(
                Rect::new(panel.x + 24 + 148, btn_y, 140, 44),
                "Army",
                ButtonStyle::Normal,
                true,
            )
        {
            self.go(ui, Screen::Army);
        }
        if lobby.is_host && ui.button(start, "Start", ButtonStyle::Primary, blocker.is_none()) {
            match self.net.start_match() {
                Ok(start) => action = MenuAction::StartMatch(start),
                Err(e) => self.message = Some((e.to_string(), true)),
            }
        }
        if leave || escape {
            self.net.leave();
            self.go(ui, Screen::Play);
        }
        action
    }

    /// Keep the hosted lobby's rules and computer players for next time.
    fn remember_lobby(&mut self) {
        let Some(memory) = self.net.lobby().map(HostMemory::of) else {
            return;
        };
        if self.settings.host.as_ref() != Some(&memory) {
            self.host = memory.rules.settings();
            self.settings.host = Some(memory);
            self.save_settings();
        }
    }

    /// Spend the lobby's points budget on your faction's regiments
    /// (docs/06-game-modes.md, "Field Battle"). The army lives in your lobby
    /// slot, so the host raises exactly it when the battle starts.
    fn army_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let Some(lobby) = self.net.lobby().cloned() else {
            self.go(ui, Screen::Play);
            return MenuAction::None;
        };
        if lobby.settings.mode != GameMode::FieldBattle {
            self.go(ui, Screen::Lobby);
            return MenuAction::None;
        }
        let Some(me) = lobby.slots.get(lobby.local_slot) else {
            self.go(ui, Screen::Play);
            return MenuAction::None;
        };
        let budget = lobby.settings.budget.points();
        // Edits go from the army as this screen last left it, not as the
        // lobby shows it: a joiner's lobby only catches up when the host
        // echoes the edit, and a second click before then would be lost.
        let mut army = self.army_draft.take().unwrap_or_else(|| me.army.clone());
        let k = (ui.screen.1 as f32 / 720.0).clamp(0.72, 1.0);
        let sp = |n: i32| (n as f32 * k).round() as i32;
        let panel = centered(ui.screen, 900, sp(600));
        ui.panel(panel);
        ui.header(
            panel,
            "Army",
            &fit(
                &format!(
                    "{}, {} points: add regiments, then press Done.",
                    me.faction.name(),
                    thousands(lobby.settings.budget.points())
                ),
                1,
                480,
            ),
        );

        // One row per regiment type of your faction (in two columns): cost,
        // and how many. Types that cost nothing are not for Field Battles.
        let spent = army_points(&self.roster, &army);
        let mut changed = false;
        let row_h = sp(36);
        let top = panel.y + sp(64);
        let col_w = (panel.w - 48 - 16) / 2;
        let mine: Vec<usize> = (0..self.roster.len())
            .filter(|&u| self.roster[u].faction == me.faction && self.roster[u].points > 0)
            .collect();
        let per_col = mine.len().div_ceil(2);
        let mut y = top;
        for (n, &u) in mine.iter().enumerate() {
            let unit = &self.roster[u];
            let (col, line) = (n / per_col.max(1), n % per_col.max(1));
            let row_y = top + line as i32 * (row_h + sp(6));
            let row = Rect::new(
                panel.x + 24 + col as i32 * (col_w + 16),
                row_y,
                col_w,
                row_h,
            );
            y = y.max(row_y + row_h + sp(6));
            ui.draw.rect(row, theme::CLOTH);
            let text_y = row.y + (row.h - 16) / 2;
            let mut name_x = row.x + 10;
            if let Some(cell) = portraits::cell(&unit.name) {
                let at = Rect::new(row.x + 1, row.y + 1, row.h - 2, row.h - 2);
                portraits::plated(&mut ui.draw, at, cell, portraits::LIT);
                name_x = at.right() + 8;
            }
            ui.label(
                name_x,
                text_y,
                1,
                theme::INK,
                &fit(&unit.name, 1, row.x + 196 - name_x),
            );
            let btn = row_h - 12;
            let plus = Rect::new(row.right() - 6 - btn, row.y + 6, btn, btn);
            let count_r = Rect::new(plus.x - 56, row.y, 56, row.h);
            let minus = Rect::new(count_r.x - btn, row.y + 6, btn, btn);
            if unit.hero {
                // A hero is bought once, at a level: + raises it, - lowers
                // it, and at level 1 sends him home.
                let at = army.iter().position(|&e| usize::from(army::unit(e)) == u);
                let level = at.map_or(0, |k| army::level(army[k]).max(1));
                let now = at.map_or(0, |k| army::points(army[k], unit.points));
                let next = army::hero_points(unit.points, level + 1);
                let shown = if level == 0 { unit.points } else { now };
                ui.label(
                    row.x + 200,
                    text_y,
                    1,
                    theme::INK_MUTED,
                    &format!("{} points", thousands(shown)),
                );
                let label = if level == 0 {
                    "-".to_string()
                } else {
                    format!("Lv {level}")
                };
                ui.label_centered(count_r, 1, theme::INK, &label);
                if ui.button(minus, "-", ButtonStyle::Normal, level > 0)
                    && let Some(k) = at
                {
                    if level <= 1 {
                        army.remove(k);
                    } else {
                        army[k] = army::entry(u as u16, level - 1);
                    }
                    changed = true;
                }
                let heroes = army.iter().filter(|&&e| army::level(e) > 0).count();
                let fits = match at {
                    Some(_) => level < army::MAX_LEVEL && spent - now + next <= budget,
                    None => {
                        heroes < army::MAX_HEROES
                            && spent + unit.points <= budget
                            && army.len() < MAX_ARMY
                    }
                };
                if ui.button(plus, "+", ButtonStyle::Normal, fits) {
                    match at {
                        Some(k) => army[k] = army::entry(u as u16, level + 1),
                        // Heroes lead the list, in roster order: the first
                        // is the army's general.
                        None => {
                            let k = army
                                .iter()
                                .position(|&e| {
                                    army::level(e) == 0 || usize::from(army::unit(e)) > u
                                })
                                .unwrap_or(army.len());
                            army.insert(k, army::entry(u as u16, 1));
                        }
                    }
                    changed = true;
                }
                continue;
            }
            ui.label(
                row.x + 200,
                text_y,
                1,
                theme::INK_MUTED,
                &format!("{} points", thousands(unit.points)),
            );
            let count = army.iter().filter(|&&a| a as usize == u).count();
            ui.label_centered(count_r, 1, theme::INK, &count.to_string());
            if ui.button(minus, "-", ButtonStyle::Normal, count > 0) {
                if let Some(at) = army.iter().rposition(|&a| a as usize == u) {
                    army.remove(at);
                }
                changed = true;
            }
            let fits = spent + unit.points <= budget && army.len() < MAX_ARMY;
            if ui.button(plus, "+", ButtonStyle::Normal, fits) {
                // Kept grouped by type, in roster order, after the heroes.
                let at = army
                    .iter()
                    .position(|&a| army::level(a) == 0 && a as usize > u)
                    .unwrap_or(army.len());
                army.insert(at, u as u16);
                changed = true;
            }
        }

        let summary_y = y + sp(8);
        if army.is_empty() {
            ui.label(
                panel.x + 24,
                summary_y,
                1,
                theme::INK_MUTED,
                "No regiments chosen: the Balanced mix will be picked for you.",
            );
        } else {
            let color = if spent > budget {
                theme::BAD_INK
            } else {
                theme::INK
            };
            ui.label(
                panel.x + 24,
                summary_y,
                1,
                color,
                &army_summary(&army, spent, budget),
            );
            if spent > budget {
                ui.label(
                    panel.x + 24,
                    summary_y + 22,
                    1,
                    theme::BAD_INK,
                    "Over budget: the regiments lowest on the list will stay at home.",
                );
            }
        }

        let btn_y = panel.bottom() - 52;
        if ui.button(
            Rect::new(panel.x + 24 + 148, btn_y, 180, 44),
            "Pick for me",
            ButtonStyle::Normal,
            !army.is_empty(),
        ) {
            army.clear();
            changed = true;
        }
        let back = ui.button(
            Rect::new(panel.x + 24, btn_y, 140, 44),
            "Back",
            ButtonStyle::Normal,
            true,
        );
        let done = ui.button(
            Rect::new(panel.right() - 24 - 160, btn_y - 4, 160, 48),
            "Done",
            ButtonStyle::Primary,
            true,
        ) || back;
        if changed {
            self.net
                .edit_slot(lobby.local_slot, SlotEdit::Army(army.clone()));
        }
        if done || escape {
            self.go(ui, Screen::Lobby);
        } else {
            self.army_draft = Some(army);
        }
        MenuAction::None
    }

    /// The saved replays, newest first, a page at a time, each with Watch.
    fn replays_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let k = (ui.screen.1 as f32 / 720.0).clamp(0.72, 1.0);
        let sp = |n: i32| (n as f32 * k).round() as i32;
        let panel = centered(ui.screen, 760, sp(560));
        ui.panel(panel);
        ui.header(
            panel,
            "Replays",
            "Every battle is saved here. Pick one to see it again.",
        );
        let row_h = sp(56);
        let top = panel.y + sp(64);
        let bottom = panel.bottom() - 64;
        let per_page = (((bottom - top) / (row_h + sp(8))).max(1)) as usize;
        let (entries, loading, page): (&[ReplayEntry], bool, usize) = match &self.replays {
            ReplayShelf::Loading => (&[], true, 0),
            ReplayShelf::Loaded { entries, page } => (entries, false, *page),
        };
        let pages = entries.len().div_ceil(per_page).max(1);
        let mut page = page.min(pages - 1);
        let mut action = MenuAction::None;
        if entries.is_empty() {
            let text = if loading {
                "Looking for replays..."
            } else {
                "No replays yet. Play a battle and it will be here to watch."
            };
            // An empty shelf: the message sits in the middle of the cloth.
            let middle = Rect::new(panel.x + 24, top, panel.w - 48, (bottom - top) / 2);
            ui.label_centered(middle, 1, theme::INK_MUTED, text);
        }
        let first = page * per_page;
        let mut y = top;
        for entry in entries.iter().skip(first).take(per_page) {
            let row = Rect::new(panel.x + 24, y, panel.w - 48, row_h);
            ui.draw.rect(row, theme::CLOTH);
            let room = (row.w - 160).max(64);
            ui.label(
                row.x + 12,
                row.y + 10,
                1,
                theme::INK,
                &fit(&entry.title, 1, room),
            );
            let (color, detail) = match &entry.unplayable {
                Some(why) => (theme::BAD_INK, why.as_str()),
                None => (theme::INK_MUTED, entry.detail.as_str()),
            };
            ui.label(
                row.x + 12,
                row.y + row_h - 26,
                1,
                color,
                &fit(detail, 1, room),
            );
            let watch = Rect::new(row.right() - 128, row.y + 8, 116, row_h - 16);
            if ui.button(
                watch,
                "Watch",
                ButtonStyle::Normal,
                entry.unplayable.is_none(),
            ) {
                action = MenuAction::WatchReplay(entry.path.clone());
            }
            y += row_h + sp(8);
        }
        let btn_y = panel.bottom() - 52;
        if let Some((text, _)) = &self.message {
            let room = (panel.w - 48).max(64);
            ui.label(
                panel.x + 24,
                btn_y - 26,
                1,
                theme::BAD_INK,
                &fit(text, 1, room),
            );
        }
        page = saves::pager(ui, panel, btn_y, page, pages);
        if let ReplayShelf::Loaded { page: stored, .. } = &mut self.replays {
            *stored = page;
        }
        let back = ui.button(
            Rect::new(panel.x + 24, btn_y, 140, 44),
            "Back",
            ButtonStyle::Normal,
            true,
        );
        if back || escape {
            self.go(ui, Screen::Main);
        }
        action
    }

    /// A one-on-one Conquest match for practice: this player as `faction`
    /// against a computer player at `ai_level`, on Ribcage Pass (The Four
    /// Teeth for the Concord) in clear
    /// noon light (so a lesson is the same every time).
    fn practice_start(&self, faction: Faction, foe: Faction, ai_level: u8) -> MatchStart {
        let mut settings = LobbySettings::default();
        settings.set_mode(GameMode::Conquest);
        // The Concord's caravans need a hamlet to trade with: The Four Teeth
        // has them, Ribcage Pass does not.
        settings.map = usize::from(faction == Faction::CarrionConcord);
        settings.map_size = MapSize::Small;
        settings.time_of_day = TimeOfDay::Noon;
        settings.weather = WeatherSetting::Fair;
        settings.seasons = YearSetting::Off;
        settings.titan_events = false;
        let mut me = Slot::open(0);
        me.kind = SlotKind::Human;
        me.name.clone_from(&self.settings.player_name);
        me.faction = faction;
        me.color = self.settings.player_color % COLORS;
        me.team = 0;
        me.ready = true;
        me.version.clone_from(&self.version);
        let mut ai = Slot::open(1);
        ai.kind = SlotKind::Ai;
        ai.name = "Computer".into();
        ai.faction = foe;
        ai.color = (me.color + 1) % COLORS;
        ai.team = 1;
        ai.ready = true;
        ai.version.clone_from(&self.version);
        ai.ai_level = ai_level;
        MatchStart {
            settings,
            players: vec![me, ai],
            local_player: 0,
            seed: None,
            id: 0,
        }
    }

    /// One more match has been started, for the contextual hints that end
    /// after the first few ([`crate::settings::HINT_MATCHES`]); saved at once.
    pub fn count_match_for_hints(&mut self) {
        self.settings.hint_matches = self.settings.hint_matches.saturating_add(1);
        self.save_settings();
    }

    /// Learn: the First Harvest tutorial, and a primer for each faction.
    fn learn_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let panel = centered(ui.screen, 760, 520);
        ui.panel(panel);
        ui.header(
            panel,
            "Learn",
            "Start here, then read how your faction plays.",
        );
        let mut action = MenuAction::None;
        let x = panel.x + 24;
        let w = panel.w - 48;
        let mut y = panel.y + 64;
        ui.label(x, y, 2, theme::MADDER_INK, "First Harvest");
        y += 2 * LINE_H + 4;
        let intro = "A guided first match: gather Grub, build, train a regiment, march it, \
                     make a group, use a hero, hold the Titan's Heart and hit the enemy, with \
                     a ring on each thing to click. A Recruit computer plays against you. You \
                     play the Ember Clans.";
        for line in wrap(intro, 1, w) {
            ui.label(x, y, 1, theme::INK, &line);
            y += LINE_H;
        }
        y += 10;
        let start = Rect::new(x, y, 320, 48);
        if ui.button(start, "Start the tutorial", ButtonStyle::Primary, true) {
            let setup = self.practice_start(Faction::EmberClans, Faction::EmberClans, 0);
            action = MenuAction::StartTutorial(setup);
        }
        y += 48 + 30;
        ui.section(x, y, w, "Faction primers");
        y += LINE_H + 8;
        let note = "Six short lessons each on how to play a faction well, and a practice match.";
        ui.label(x, y, 1, theme::INK_MUTED, note);
        y += LINE_H + 12;
        let gap = 12;
        let bw = (w - 3 * gap) / 4;
        // Their crests, in a window tall enough for them.
        let side = panel.bottom() - 60 - LINE_H - 8 - 44 - 6 - y;
        let side = if side >= 40 { side.min(84) } else { 0 };
        for (i, f) in Faction::ALL.iter().enumerate() {
            let at = x + i as i32 * (bw + gap);
            if side > 0 {
                let crest = Rect::new(at + (bw - side) / 2, y, side, side);
                ui.draw.sprite(crest, Part::crest(*f), PLAIN);
            }
            let r = Rect::new(at, y + side + 6, bw, 44);
            if ui.button(r, f.short_name(), ButtonStyle::Normal, true) {
                self.primer_faction = *f;
                self.go(ui, Screen::Primer);
            }
            let hard = crate::lobby::faction_difficulty(*f).to_string();
            ui.label_centered(
                Rect::new(r.x, r.bottom() + 4, r.w, LINE_H),
                1,
                theme::INK_MUTED,
                &fit(&hard, 1, bw),
            );
        }
        let back = Rect::new(panel.x + 24, panel.bottom() - 52, 140, 44);
        if ui.button(back, "Back", ButtonStyle::Normal, true) || escape {
            self.go(ui, Screen::Main);
        }
        action
    }

    /// One faction's primer: six lesson cards, and a practice match.
    fn primer_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let faction = self.primer_faction;
        let primer = crate::primers::primer(faction);
        let panel = centered(ui.screen, 920, 640);
        ui.panel(panel);
        ui.header(panel, faction.name(), primer.tagline);
        let x = panel.x + 24;
        let w = panel.w - 48;
        let gap = 12;
        let card_w = (w - gap) / 2;
        let top = panel.y + 56;
        let foot = panel.bottom() - 64;
        let card_h = ((foot - top - 24 - 2 * gap) / 3).clamp(60, 130);
        let room = card_w - 24;
        for (i, lesson) in primer.lessons.iter().enumerate() {
            let (col, row) = ((i % 2) as i32, (i / 2) as i32);
            let r = Rect::new(
                x + col * (card_w + gap),
                top + row * (card_h + gap),
                card_w,
                card_h,
            );
            ui.draw.boxed(r, theme::GROUND, 1);
            let badge = format!("{}  {}", i + 1, lesson.title);
            ui.label(
                r.x + 12,
                r.y + 8,
                1,
                theme::MADDER_INK,
                &fit(&badge, 1, room),
            );
            for (k, line) in wrap(lesson.text, 1, room).iter().enumerate() {
                let ly = r.y + 8 + LINE_H + 4 + k as i32 * LINE_H;
                if ly + LINE_H > r.bottom() - 2 {
                    break;
                }
                ui.label(r.x + 12, ly, 1, theme::INK, line);
            }
        }
        let goal_y = top + 3 * (card_h + gap);
        let goal = format!("Try this: {}", primer.goal);
        ui.label(x, goal_y, 1, theme::INK, &fit(&goal, 1, w));
        let mut action = MenuAction::None;
        let btn_y = panel.bottom() - 52;
        let back = Rect::new(x, btn_y, 140, 44);
        if ui.button(back, "Back", ButtonStyle::Normal, true) || escape {
            self.go(ui, Screen::Learn);
        }
        let all = Faction::ALL;
        let next = all[(faction.index() + 1) % all.len()];
        let prev = all[(faction.index() + all.len() - 1) % all.len()];
        for (i, (label, f)) in [("< Prev", prev), ("Next >", next)].iter().enumerate() {
            let r = Rect::new(x + 160 + i as i32 * 140, btn_y, 132, 44);
            if ui.button(r, label, ButtonStyle::Normal, true) {
                self.primer_faction = *f;
            }
        }
        let practice = Rect::new(panel.right() - 24 - 280, btn_y, 280, 44);
        if ui.button(practice, "Practice match", ButtonStyle::Primary, true) {
            // Against the next faction round, a Recruit.
            let setup = self.practice_start(faction, next, 0);
            action = MenuAction::StartMatch(setup);
        }
        action
    }
}

/// Width of the lobby's "Time of day" stepper.
const TIME_OF_DAY_W: i32 = 264;

/// How wide the time of day and the weather are, at most, when the lobby's
/// map strip is a single row and they share it with the map code.
const SKY_NARROW_W: i32 = 200;

/// Width of the lobby's box for the map code.
const CODE_BOX_W: i32 = 180;

/// The lowest a player's row gets, in pixels: a button and its edges.
const LEAST_ROW: i32 = 32;

/// How tall the lobby's player rows are and how big the map picture is
/// (its side in pixels, 0 for none), on a screen `screen_h` tall at scale
/// `k`. The picture gets 96 pixels (scaled) when there is room; the rows
/// give up a little height first, then the picture gets smaller, and on a
/// short screen the picture goes and only the map code row remains, with
/// rows as low as [`LEAST_ROW`].
fn lobby_sizes(screen_h: i32, k: f32) -> (i32, i32) {
    let sp = |n: i32| (n as f32 * k).round() as i32;
    let avail = screen_h - 24;
    // Everything but the rows and the map strip: header, settings, gaps
    // and the footer.
    let fixed = sp(64 + 36 + 20 + 4) + 124;
    let (full_row, min_row, gap) = (sp(56), sp(48), sp(6));
    let total = |row: i32, strip: i32| fixed + strip + MAX_PLAYERS as i32 * (row + gap);
    let code_row = sp(36);
    // The tallest rows that fit under a strip `strip` tall.
    let rows_for = |strip: i32, least: i32| {
        let over = (total(full_row, strip) - avail).max(0);
        let give = (over + MAX_PLAYERS as i32 - 1) / MAX_PLAYERS as i32;
        (full_row - give).max(least)
    };
    let want = sp(96);
    let row = rows_for(want, min_row);
    let side = want - (total(row, want) - avail).max(0);
    if side >= sp(64) {
        (row, side)
    } else {
        (rows_for(code_row, LEAST_ROW), 0)
    }
}

/// "3 regiments, 1,400 of 4,000 points", or "4 regiments and a hero, ..."
/// for `army` (entries as [`gc_data::army`] has them).
fn army_summary(army: &[u16], spent: u32, budget: u32) -> String {
    let heroes = army.iter().filter(|&&e| army::level(e) > 0).count();
    let regiments = army.len() - heroes;
    let heroes = match heroes {
        0 => String::new(),
        1 => " and a hero".to_string(),
        n => format!(" and {n} heroes"),
    };
    let s = if regiments == 1 { "" } else { "s" };
    format!(
        "{regiments} regiment{s}{heroes}, {} of {} points",
        thousands(spent),
        thousands(budget)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(choice: usize, tiles: u32, seed: u64) -> MapPreviewKey {
        MapPreviewKey::Field {
            choice,
            tiles,
            seed,
            players: 0,
        }
    }

    fn seed_of(key: MapPreviewKey) -> u64 {
        match key {
            MapPreviewKey::Field { seed, .. } => seed,
            MapPreviewKey::Conquest { seed, .. } => seed,
        }
    }
    use crate::draw::{DrawList, SOLID};
    use crate::lobby::{
        DEFAULT_MAP, DiscoveredGame, LobbyState, MAPS, MatchStart, NetError, NetEvent, Profile,
        SlotEdit,
    };
    use crate::ui::UiInput;

    struct Harness {
        menu: Menu,
        ui: Ui,
        last: MenuAction,
    }

    /// Where `needle` is drawn (centre of its glyphs), found in the quads.
    fn find_all(draw: &DrawList, needle: &str) -> Vec<(i32, i32)> {
        let mut found = Vec::new();
        let want: Vec<char> = needle.chars().collect();
        let q = &draw.quads;
        'start: for i in 0..q.len() {
            if q[i].glyph == SOLID {
                continue;
            }
            let mut j = i;
            let mut k = 0;
            let mut last_x = None;
            while k < want.len() {
                if want[k] == ' ' {
                    // A space: no quad.
                    k += 1;
                    continue;
                }
                let Some(c) = q.get(j) else { continue 'start };
                if c.ch() != Some(want[k]) || last_x.is_some_and(|x| c.pos[0] <= x) {
                    continue 'start;
                }
                last_x = Some(c.pos[0]);
                j += 1;
                k += 1;
            }
            let (a, b) = (q[i], q[j - 1]);
            let at = (
                (i32::from(a.pos[0]) + i32::from(b.pos[0]) + i32::from(b.size[0])) / 2,
                i32::from(a.pos[1]) + i32::from(a.size[1]) / 2,
            );
            // A title or a button's word is drawn again over its shadow.
            let near = |&(x, y): &(i32, i32)| (x - at.0).abs() <= 1 && (y - at.1).abs() <= 2;
            if !found.last().is_some_and(near) {
                found.push(at);
            }
        }
        found
    }

    fn find_text(draw: &DrawList, needle: &str) -> Option<(i32, i32)> {
        find_all(draw, needle).first().copied()
    }

    impl Harness {
        fn new() -> Harness {
            let mut h = Harness {
                menu: Menu::new(LocalNetwork::new(), Settings::default(), None, "0.1.0"),
                ui: Ui::new(),
                last: MenuAction::None,
            };
            // Most of these tests are of a Field Battle's lobby.
            h.menu.host = LobbySettings::default();
            h.frame(UiInput::default());
            h
        }

        fn frame(&mut self, input: UiInput) -> &MenuAction {
            self.ui.begin_frame(input, (1280, 760));
            self.last = self.menu.frame(&mut self.ui);
            self.ui.end_frame();
            &self.last
        }

        fn text_pos(&self, t: &str) -> (i32, i32) {
            find_text(&self.ui.draw, t).unwrap_or_else(|| panic!("no {t:?} on screen"))
        }

        /// Click the lowest thing labelled `t` (buttons sit under titles).
        fn click_last(&mut self, t: &str) {
            let (x, y) = *find_all(&self.ui.draw, t)
                .last()
                .unwrap_or_else(|| panic!("no {t:?}"));
            self.click_at(x, y);
        }

        fn has(&self, t: &str) -> bool {
            find_text(&self.ui.draw, t).is_some()
        }

        /// Click the thing labelled `t`, then redraw so the new screen shows.
        fn click(&mut self, t: &str) {
            let (x, y) = self.text_pos(t);
            self.click_at(x, y);
        }

        fn click_at(&mut self, x: i32, y: i32) {
            self.frame(UiInput {
                mouse: (x, y),
                pressed: true,
                released: true,
                ..Default::default()
            });
            self.frame(UiInput {
                mouse: (x, y),
                ..Default::default()
            });
        }

        fn key(&mut self, f: impl FnOnce(&mut UiInput)) {
            let mut i = UiInput::default();
            f(&mut i);
            self.frame(i);
            self.frame(UiInput::default());
        }
    }

    #[test]
    fn every_screen_has_a_title_banner_and_a_hint() {
        let mut h = Harness::new();
        assert!(h.has("Command regiments"));
        h.click("Play with friends");
        assert!(h.has("Host a game, or join one"));
        h.click("Back");
        h.click("Skirmish");
        assert!(h.has("against the computer") && h.has("Start"));
        h.click("Back");
        h.click("Replays");
        assert!(h.has("Every battle is saved"));
        h.click("Back");
        h.click("Settings");
        assert!(h.has("Changes are saved when you go back"));
        h.click("Back");
        h.click("Play");
        h.click_last("Host");
        assert_eq!(h.menu.screen(), Screen::Lobby);
        assert!(h.has("Lobby") && h.has("press Start"));
    }

    #[test]
    fn back_is_in_the_same_place_on_every_screen() {
        let mut h = Harness::new();
        let mut spots = Vec::new();
        h.click("Play");
        spots.push(("Play", h.text_pos("Back")));
        h.click("Back");
        h.click("Replays");
        spots.push(("Replays", h.text_pos("Back")));
        h.click("Back");
        h.click("Settings");
        spots.push(("Settings", h.text_pos("Back")));
        // Bottom left of each panel (panels differ in width, so the exact x
        // does; each label sits in a 140 wide button at the panel's edge).
        for (name, (x, y)) in &spots {
            assert!(*x < 440 && *y > 520, "{name}: {x},{y}");
        }
    }

    #[test]
    fn a_greyed_start_says_why_beside_it() {
        let mut h = Harness::new();
        h.click("Play");
        h.click_last("Host");
        assert!(h.has("Add at least one more player"));
        let (rx, ry) = h.text_pos("Add at least one more player");
        let (sx, sy) = *find_all(&h.ui.draw, "Start").last().unwrap();
        // Right-aligned just above the Start button, in the same column.
        assert!(rx + 40 > sx - 100 && ry < sy);
        h.click("Add AI");
        assert!(!h.has("Add at least one more player"));
        assert!(h.has("Everyone is ready."));
    }

    #[test]
    fn join_says_what_it_needs_while_it_is_greyed_out() {
        let mut h = Harness::new();
        h.click("Play");
        assert!(h.has("Pick a game above, or type its address."));
    }

    #[test]
    fn the_menu_draws_cloth_not_the_old_dark_panels() {
        let h = Harness::new();
        let solid: Vec<_> =
            h.ui.draw
                .quads
                .iter()
                .filter(|q| q.glyph == crate::draw::SOLID)
                .map(|q| q.color)
                .collect();
        assert!(!solid.contains(&theme::SCRIM), "the land shows behind it");
    }

    #[test]
    fn main_menu_has_the_expected_buttons() {
        let h = Harness::new();
        for t in [
            "Play with friends",
            "Skirmish",
            "Sandbox",
            "Settings",
            "Exit",
        ] {
            assert!(h.has(t) || h.has("Quit"), "{t}");
        }
        assert!(!h.has("Resume"));
    }

    #[test]
    fn the_replays_screen_lists_replays_to_watch() {
        let mut h = Harness::new();
        let (x, y) = h.text_pos("Replays");
        h.frame(UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        });
        assert!(matches!(h.last, MenuAction::ListReplays));
        h.menu.replays_loading();
        h.frame(UiInput::default());
        assert!(h.has("Looking for replays") && !h.has("No replays yet"));
        h.menu.set_replays(Vec::new());
        h.frame(UiInput::default());
        assert!(h.has("No replays yet"));
        let entry = |n: usize, unplayable: Option<&str>| ReplayEntry {
            title: format!("Battle {n}"),
            detail: format!("detail {n}"),
            path: PathBuf::from(format!("{n}.gcr")),
            unplayable: unplayable.map(str::to_string),
        };
        let mut list: Vec<ReplayEntry> = (1..=12).map(|n| entry(n, None)).collect();
        list[1] = entry(2, Some("Made with other game data"));
        h.menu.set_replays(list);
        h.frame(UiInput::default());
        assert!(h.has("Battle 1") && h.has("detail 1") && h.has("Made with other game data"));
        // One page at a time.
        assert!(!h.has("Battle 12"));
        h.click("Older");
        assert!(h.has("Battle 12") && !h.has("Battle 3"));
        h.click("Newer");
        let (x, y) = *find_all(&h.ui.draw, "Watch").first().unwrap();
        h.frame(UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        });
        assert!(matches!(&h.last, MenuAction::WatchReplay(p) if p == &PathBuf::from("1.gcr")));
        h.menu.tell("Can't open that replay".into());
        h.frame(UiInput::default());
        assert!(h.has("Can't open that replay"));
        h.key(|i| i.escape = true);
        assert_eq!(h.menu.screen(), Screen::Main);
    }

    #[test]
    fn sandbox_and_quit_report_actions() {
        let mut h = Harness::new();
        let (x, y) = h.text_pos("Sandbox");
        h.frame(UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        });
        assert!(matches!(h.last, MenuAction::StartSandbox));
        let quit = if cfg!(target_os = "macos") {
            "Quit"
        } else {
            "Exit"
        };
        let (x, y) = h.text_pos(quit);
        h.frame(UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        });
        assert!(matches!(h.last, MenuAction::Quit));
    }

    #[test]
    fn the_unit_viewer_button_asks_the_game_to_open_the_viewer() {
        let mut h = Harness::new();
        assert!(h.has("Unit viewer"));
        let (x, y) = h.text_pos("Unit viewer");
        h.frame(UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        });
        assert!(matches!(h.last, MenuAction::OpenViewer));
        // The menu stays on the main screen; the game shows the viewer over it.
        assert_eq!(h.menu.screen(), Screen::Main);
    }

    #[test]
    fn a_match_is_two_clicks_from_the_menu() {
        let mut h = Harness::new();
        h.click("Skirmish");
        let start = match action_of_click(&mut h, "Start") {
            MenuAction::StartMatch(start) => start,
            other => panic!("{other:?}"),
        };
        assert_eq!(start.settings.mode, GameMode::Conquest);
        assert_eq!(
            (start.players.len(), start.local_player, start.seed),
            (2, 0, None)
        );
        assert_eq!(start.players[0].kind, SlotKind::Human);
        assert_eq!(start.players[1].kind, SlotKind::Ai);
        assert_ne!(start.players[0].color, start.players[1].color);
        assert_ne!(start.players[0].team, start.players[1].team);
    }

    #[test]
    fn skirmish_remembers_its_choices_and_seats_them() {
        let dir = std::env::temp_dir().join(format!("gc_ui_skirmish_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.ron");
        let mut h = Harness::new();
        h.menu.settings_path = Some(path.clone());
        h.click("Skirmish");
        h.click("Choir");
        h.click("Opponents: 1");
        h.click("Allies: None");
        h.click("Level: Veteran");
        h.click("Marrowfen");
        let start = match action_of_click(&mut h, "Start") {
            MenuAction::StartMatch(start) => start,
            other => panic!("{other:?}"),
        };
        assert_eq!(start.settings.map_name(), "Marrowfen");
        assert_eq!(start.players[0].faction, Faction::Choir);
        let teams: Vec<u8> = start.players.iter().map(|p| p.team).collect();
        assert_eq!(teams, [0, 0, 1, 1]);
        assert!(start.players[1..].iter().all(|p| p.ai_level == 2));
        let saved = Settings::load(&path);
        assert_eq!(saved.faction, Faction::Choir);
        let k = saved.skirmish;
        assert_eq!(
            (k.opponents, k.allies, k.level, k.map.as_str()),
            (2, 1, 2, "Marrowfen")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_hosted_lobby_opens_on_conquest_and_is_remembered() {
        let mut h = Harness::new();
        h.menu = Menu::new(LocalNetwork::new(), Settings::default(), None, "0.1.0");
        h.frame(UiInput::default());
        h.click("Play with friends");
        h.click_last("Host");
        assert_eq!(
            h.menu.net.lobby().unwrap().settings.mode,
            GameMode::Conquest
        );
        h.click("Add AI");
        h.frame(UiInput::default());
        let memory = h.menu.settings().host.clone().unwrap();
        assert_eq!(memory.computers.len(), 1);
        h.click("Leave");
        h.click_last("Host");
        assert_eq!(HostMemory::of(h.menu.net.lobby().unwrap()), memory);
        // A launch later, from the saved settings.
        let mut again = Menu::new(LocalNetwork::new(), h.menu.settings.clone(), None, "0.1.0");
        let me = again.profile();
        again.net.host(&me, again.host.clone(), "").unwrap();
        again.settings.host.clone().unwrap().seat(&mut again.net);
        assert_eq!(HostMemory::of(again.net.lobby().unwrap()), memory);
    }

    #[test]
    fn the_first_launch_card_shows_once() {
        let dir = std::env::temp_dir().join(format!("gc_ui_welcome_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.ron");
        let launch = || {
            let mut h = Harness::new();
            h.menu = Menu::new(
                LocalNetwork::new(),
                Settings::load(&path),
                Some(path.clone()),
                "0.1.0",
            );
            h.frame(UiInput::default());
            h
        };
        let mut h = launch();
        assert!(h.has("Learn to play (10 minutes)") && h.has("I know what I'm doing"));
        assert!(!h.has("Replays"));
        h.click("Play against the computer");
        assert_eq!(h.menu.screen(), Screen::Skirmish);
        h.click("Back");
        assert!(h.has("Replays") && !h.has("Learn to play"));
        // The next launch has a settings file, so there is no card.
        let h = launch();
        assert!(h.has("Replays") && !h.has("Learn to play"));
        // Its first button starts the tutorial.
        let _ = std::fs::remove_dir_all(&dir);
        let mut h = launch();
        assert!(matches!(
            action_of_click(&mut h, "Learn to play (10 minutes)"),
            MenuAction::StartTutorial(_)
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_menu_screen_stays_under_the_quad_limit() {
        let mut h = Harness::new();
        h.click("Skirmish");
        let busy = MapPicture::plain([40, 90, 60, 255]);
        for _ in 0..16 {
            if let Some(key) = h.menu.wanted_map_preview() {
                h.menu.set_map_preview(key, busy.clone(), Vec::new());
            }
            h.frame(UiInput::default());
        }
        assert!(
            h.ui.draw.quads.len() < crate::draw::MAX_QUADS,
            "{}",
            h.ui.draw.quads.len()
        );
        assert!(h.has("Back"), "the last thing drawn is there");
    }

    #[test]
    fn enter_opens_skirmish_from_the_main_menu() {
        let mut h = Harness::new();
        h.key(|i| i.enter = true);
        assert_eq!(h.menu.screen(), Screen::Skirmish);
    }

    #[test]
    fn in_a_match_the_menu_offers_resume_and_escape_resumes() {
        let mut h = Harness::new();
        h.menu.set_in_match(true);
        h.frame(UiInput::default());
        assert!(h.has("Resume"));
        h.frame(UiInput {
            escape: true,
            ..Default::default()
        });
        assert!(matches!(h.last, MenuAction::Resume));
    }

    fn in_match_with(item: SurrenderItem) -> Harness {
        let mut h = Harness::new();
        h.menu.set_in_match(true);
        h.menu.set_surrender(item);
        h.frame(UiInput::default());
        h
    }

    #[test]
    fn surrender_is_offered_only_when_the_game_says_so() {
        assert!(!in_match_with(SurrenderItem::Hidden).has("Surrender"));
        assert!(in_match_with(SurrenderItem::Ready).has("Surrender"));
        let mut h = Harness::new();
        h.menu.set_surrender(SurrenderItem::Ready);
        h.frame(UiInput::default());
        assert!(!h.has("Surrender"), "not outside a match");
    }

    /// The action of the very frame that clicks `t`.
    fn action_of_click(h: &mut Harness, t: &str) -> MenuAction {
        let (x, y) = h.text_pos(t);
        h.frame(UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        });
        let action = std::mem::replace(&mut h.last, MenuAction::None);
        h.frame(UiInput::default());
        action
    }

    fn saved(n: usize, friends: &[&str]) -> SavedMatch {
        SavedMatch {
            path: n.to_string().into(),
            label: "Conquest, 23:40".into(),
            title: format!("Match {n}:"),
            detail: "Today 6:09 pm".into(),
            friends: friends.iter().map(|&f| f.into()).collect(),
        }
    }

    #[test]
    fn any_saved_match_can_be_gone_on_with() {
        let mut h = Harness::new();
        let all: Vec<SavedMatch> = (1..=20).map(|n| saved(n, &[])).collect();
        h.menu.set_saves(all.iter(), Some(0));
        h.frame(UiInput::default());
        h.click("Saved matches");
        assert_eq!(h.menu.screen(), Screen::Saves);
        h.frame(UiInput::default());
        assert!(h.has("Match 1:") && !h.has("Match 20:"));
        assert!(!h.has("With friends"), "nobody else played any of them");
        while h.has("Older") && !h.has("Match 20:") {
            h.click("Older");
            h.frame(UiInput::default());
        }
        // Five to a page: the first on the last page is the sixteenth.
        let action = action_of_click(&mut h, "Continue");
        assert!(
            matches!(&action, MenuAction::Continue { path, online: false } if path.as_os_str() == "16"),
            "{action:?}"
        );
        h.click("Back");
        assert_eq!(h.menu.screen(), Screen::Main);
    }

    #[test]
    fn a_match_with_friends_asks_whether_they_are_coming() {
        let mut h = Harness::new();
        h.menu.set_saves([saved(7, &["Alex"])].iter(), Some(0));
        h.frame(UiInput::default());
        h.click("Continue");
        assert_eq!(h.menu.screen(), Screen::Saves);
        h.frame(UiInput::default());
        for (button, with) in [("With friends", true), ("Alone", false)] {
            let action = action_of_click(&mut h, button);
            assert!(
                matches!(action, MenuAction::Continue { online, .. } if online == with),
                "{button}"
            );
        }
    }

    #[test]
    fn the_main_menu_goes_on_with_an_unfinished_match() {
        let mut h = Harness::new();
        h.frame(UiInput::default());
        assert!(!h.has("Continue"));
        h.menu.set_saves([saved(1, &[])].iter(), Some(0));
        h.menu
            .set_update(Some(UpdateNote::Available("A newer build is out".into())));
        h.frame(UiInput::default());
        assert!(h.has("Continue (Conquest, 23:40)"));
        // Updating may leave it behind, which the update line says.
        assert!(h.has("before you update"));
        assert!(!h.has("Saved matches"), "Continue is all there is");
        assert!(matches!(
            action_of_click(&mut h, "Continue"),
            MenuAction::Continue { path, online: false } if path.as_os_str() == "1"
        ));
        h.menu.set_saves([].iter(), None);
        h.frame(UiInput::default());
        assert!(!h.has("Continue") && !h.has("before you update"));
    }

    #[test]
    fn no_match_starts_while_the_art_is_missing() {
        let mut h = Harness::new();
        h.menu.set_saves([saved(1, &[])].iter(), Some(0));
        h.menu.set_no_matches(Some("Matches are off: no art."));
        h.frame(UiInput::default());
        assert!(h.has("Matches are off"));
        for way in [
            "Continue (Conquest, 23:40)",
            "Skirmish",
            "Play with friends",
            "Sandbox",
            "Replays",
            "Learn",
            "Unit viewer",
        ] {
            assert!(
                matches!(action_of_click(&mut h, way), MenuAction::None),
                "{way}"
            );
            assert_eq!(h.menu.screen, Screen::Main, "{way}");
        }
        h.menu.set_no_matches(None);
        h.frame(UiInput::default());
        h.click("Skirmish");
        assert_eq!(h.menu.screen, Screen::Skirmish);
    }

    #[test]
    fn the_main_menu_offers_updates_between_matches() {
        let mut h = Harness::new();
        assert!(!h.has("Update"), "no news, no line");
        h.menu.set_update(Some(UpdateNote::Available(
            "A newer build is out: main @ abc1234".into(),
        )));
        h.frame(UiInput::default());
        assert!(h.has("main @ abc1234"));
        assert!(matches!(
            action_of_click(&mut h, "Update"),
            MenuAction::Update
        ));
        h.menu
            .set_update(Some(UpdateNote::Busy("Downloading the update: 40%".into())));
        h.frame(UiInput::default());
        assert!(h.has("40%") && !h.has("Try again") && !h.has("Restart now"));
        h.menu
            .set_update(Some(UpdateNote::Broken("Art files are missing".into())));
        h.frame(UiInput::default());
        assert!(matches!(
            action_of_click(&mut h, "Fetch them"),
            MenuAction::Update
        ));
        h.menu
            .set_update(Some(UpdateNote::Failed("Update failed: offline".into())));
        h.frame(UiInput::default());
        assert!(matches!(
            action_of_click(&mut h, "Try again"),
            MenuAction::Update
        ));
        h.menu
            .set_update(Some(UpdateNote::Ready("The update is installed.".into())));
        h.frame(UiInput::default());
        assert!(matches!(
            action_of_click(&mut h, "Restart now"),
            MenuAction::RestartForUpdate
        ));
        // Never over a match.
        h.menu.set_in_match(true);
        h.frame(UiInput::default());
        assert!(!h.has("Restart now"));
        // Clear of the menu's buttons, and on screen, in a short window too.
        for height in [760, 560] {
            h.menu.set_in_match(false);
            h.ui.begin_frame(UiInput::default(), (1024, height));
            h.menu.frame(&mut h.ui);
            h.ui.end_frame();
            let (_, restart) = h.text_pos("Restart now");
            let (_, quit) = h.text_pos(if cfg!(target_os = "macos") {
                "Quit"
            } else {
                "Exit"
            });
            assert!(
                restart > quit + 20 && restart < height - 40,
                "{height}: {restart} {quit}"
            );
        }
    }

    /// Click `t` and say whether that very click's frame asked to surrender.
    fn surrenders_on_click(h: &mut Harness, t: &str) -> bool {
        let (x, y) = h.text_pos(t);
        let surrendered = matches!(
            h.frame(UiInput {
                mouse: (x, y),
                pressed: true,
                released: true,
                ..Default::default()
            }),
            MenuAction::Surrender
        );
        h.frame(UiInput {
            mouse: (x, y),
            ..Default::default()
        });
        surrendered
    }

    #[test]
    fn surrender_takes_a_second_click_to_confirm() {
        let mut h = in_match_with(SurrenderItem::Ready);
        assert!(!surrenders_on_click(&mut h, "Surrender"));
        assert!(h.has("Sure? Click again"));
        assert!(surrenders_on_click(&mut h, "Sure? Click again"));
        // Asked again from the start next time.
        assert!(!h.has("Click again"));
    }

    #[test]
    fn a_click_elsewhere_or_escape_takes_the_question_back() {
        let mut h = in_match_with(SurrenderItem::Ready);
        h.click("Surrender");
        h.frame(UiInput {
            mouse: (5, 5),
            pressed: true,
            released: true,
            ..Default::default()
        });
        h.frame(UiInput::default());
        assert!(!h.has("Click again"));
        h.click("Surrender");
        assert!(h.has("Click again"));
        h.frame(UiInput {
            escape: true,
            ..Default::default()
        });
        assert!(matches!(h.last, MenuAction::None), "Esc only cancels");
        h.frame(UiInput::default());
        assert!(!h.has("Click again"));
        h.frame(UiInput {
            escape: true,
            ..Default::default()
        });
        assert!(matches!(h.last, MenuAction::Resume));
        // Setting the same item each frame keeps the question waiting...
        h.click("Surrender");
        h.menu.set_surrender(SurrenderItem::Ready);
        h.frame(UiInput::default());
        assert!(h.has("Click again"));
        // ...and reopening the menu (hidden, then offered) forgets it.
        h.menu.set_surrender(SurrenderItem::Hidden);
        h.menu.set_surrender(SurrenderItem::Ready);
        h.frame(UiInput::default());
        assert!(!h.has("Click again"));
    }

    #[test]
    fn enter_never_surrenders() {
        let mut h = in_match_with(SurrenderItem::Ready);
        h.click("Surrender");
        h.key(|i| i.enter = true);
        assert!(!matches!(h.last, MenuAction::Surrender));
    }

    #[test]
    fn surrender_is_greyed_while_off_and_says_why_on_hover() {
        let mut h = in_match_with(SurrenderItem::Off("Not while the armies deploy."));
        h.click("Surrender");
        assert!(matches!(h.last, MenuAction::None));
        assert!(!h.has("Click again"), "a greyed item asks nothing");
        let (x, y) = h.text_pos("Surrender");
        h.frame(UiInput {
            mouse: (x, y),
            ..Default::default()
        });
        assert!(h.has("Not while the armies deploy."));
    }

    #[test]
    fn host_flow_reaches_a_lobby_and_starts_a_match_with_ai() {
        let mut h = Harness::new();
        h.click("Play");
        assert_eq!(h.menu.screen(), Screen::Play);
        h.click_last("Host");
        assert_eq!(h.menu.screen(), Screen::Lobby);
        assert!(h.has("Mario") || h.has("Player"));
        assert!(h.has("Add at least one more player"));
        // Start is disabled while alone: clicking it does nothing.
        h.click("Start");
        assert!(!matches!(h.last, MenuAction::StartMatch(_)));
        h.click("Add AI");
        assert!(h.has("AI 2"));
        assert!(h.has("Everyone is ready."));
        // The AI starts as a Veteran; the host can make it a General.
        assert!(h.has("Veteran"));
        h.click("Veteran");
        assert!(h.has("General"));
        // The host picks the light: golden hour, then on to the next.
        let light = |h: &Harness| h.menu.net.lobby().unwrap().settings.time_of_day;
        assert_eq!(light(&h), TimeOfDay::GoldenHour);
        h.click("Golden hour");
        assert_eq!(light(&h), TimeOfDay::Noon);
        // Champions are allowed unless the host says otherwise.
        let champions = |h: &Harness| h.menu.net.lobby().unwrap().settings.champions;
        assert!(champions(&h));
        h.click("Champions before AI battles");
        assert!(!champions(&h));
        let (x, y) = *find_all(&h.ui.draw, "Start").last().unwrap();
        h.frame(UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        });
        match &h.last {
            MenuAction::StartMatch(m) => {
                assert_eq!(m.players.len(), 2);
                assert_eq!(m.local_player, 0);
                assert_eq!(AI_LEVELS[m.players[1].ai_level as usize], "General");
                assert!(!m.settings.champions);
                assert_eq!(m.settings.time_of_day, TimeOfDay::Noon);
            }
            other => panic!("expected StartMatch, got {other:?}"),
        }
    }

    #[test]
    fn the_host_picks_which_conquest_victories_count() {
        let mut h = Harness::new();
        h.click("Play");
        // The host card: both count unless the host says otherwise, and
        // the stepper wraps through the three choices.
        assert!(h.has("Victory: Both"));
        h.click("Victory: Both");
        assert!(h.has("Victory: Annihilation"));
        h.click("Victory: Annihilation");
        assert!(h.has("Victory: Titan's Heart"));
        h.click("Victory: Titan's Heart");
        assert!(h.has("Victory: Both"));
        h.click("Victory: Both");
        h.click_last("Host");
        assert_eq!(h.menu.screen(), Screen::Lobby);
        let victory = |h: &Harness| h.menu.net.lobby().unwrap().settings.victory;
        assert_eq!(victory(&h), Victory::Annihilation);
        // A Field Battle lobby has no Victory row; Conquest does.
        assert!(!h.has("Victory: Annihilation"));
        // The narrow lobby stepper shows just "Field Battle".
        h.click("Field Battle");
        assert!(h.has("Mode: Conquest"));
        assert!(h.has("Victory: Annihilation"));
        h.click("Victory: Annihilation");
        assert_eq!(victory(&h), Victory::Heart);
        assert!(h.has("Victory: Titan's Heart"));
        // It sits in the footer, right of Leave, below the settings row (on
        // the top half of the footer, Titan Events and Gut Fog under it).
        let (vx, vy) = h.text_pos("Victory: Titan's Heart");
        let (lx, ly) = h.text_pos("Leave");
        let (_, my) = h.text_pos("Mode: Conquest");
        let (_, ty) = h.text_pos("Titan Events: On");
        assert!(
            lx < vx && vy > my && vy.abs_diff(ly) < 24 && ty > vy,
            "{vy} {ly} {ty}"
        );
        // A new Conquest lobby is on grown land, made at the lobby's size.
        assert!(h.has("Size:"));
    }

    #[test]
    fn a_siege_lobby_has_a_clock_and_names_its_sides() {
        for name in team_names(GameMode::Siege) {
            assert!(text_width(name, 1) <= TEAM_W - 72, "{name} is cut");
        }
        for f in Faction::ALL {
            assert!(text_width(f.name(), 1) <= FACTION_W - 72, "{f:?} is cut");
        }
        assert_eq!(team_names(GameMode::Siege)[0], "Attackers");
        assert_eq!(team_names(GameMode::Siege)[3], "Defenders");
        assert_eq!(team_names(GameMode::Conquest)[0], "Team 1");
        let mut h = Harness::new();
        h.click("Play");
        h.click_last("Host");
        h.click("Field Battle");
        h.click("Mode: Conquest");
        assert!(h.has("Mode: Siege"));
        assert!(h.has("Clock: Standard"));
        assert!(h.has("Play both sides: Off"));
        // The Conquest-only rows are gone.
        assert!(!h.has("Victory:"));
        assert!(!h.has("Titan Events"));
        assert!(!h.has("Gut Fog"));
        assert!(!h.has("Tempo:"));
        h.click("Clock: Standard");
        let lobby = h.menu.net.lobby().unwrap();
        assert_eq!(lobby.settings.siege_clock, SiegeClock::Long);
        // The lobby has the same option, which the host can turn on.
        assert!(h.has("Play both sides: Off"));
        h.click("Play both sides: Off");
        let lobby = h.menu.net.lobby().unwrap();
        assert!(lobby.settings.play_both);
        assert_eq!(lobby.settings.round(), 1);
    }

    #[test]
    fn a_joiner_sees_which_conquest_victories_count_as_text() {
        let mut local = LocalNetwork::new();
        let settings = LobbySettings {
            mode: GameMode::Conquest,
            victory: Victory::Annihilation,
            ..Default::default()
        };
        let host = Menu::new(LocalNetwork::new(), Settings::default(), None, "0.1.0").profile();
        local.host(&host, settings, "").unwrap();
        let mut lobby = local.lobby().unwrap().clone();
        lobby.is_host = false;
        lobby.slots[1] = {
            let mut s = lobby.slots[0].clone();
            s.name = "Guest".into();
            s
        };
        lobby.local_slot = 1;
        let mut menu = Menu::new(Guest(lobby), Settings::default(), None, "0.1.0");
        let mut ui = Ui::new();
        menu.show(Screen::Lobby);
        ui.begin_frame(UiInput::default(), (1280, 760));
        menu.frame(&mut ui);
        ui.end_frame();
        assert!(find_text(&ui.draw, "Victory: Annihilation").is_some());
        assert!(find_text(&ui.draw, "Tempo: Standard").is_some());
    }

    #[test]
    fn out_of_bounds_local_slot_returns_to_play_without_panicking() {
        let mut local = LocalNetwork::new();
        let settings = LobbySettings {
            mode: GameMode::FieldBattle,
            ..Default::default()
        };
        let host = Menu::new(LocalNetwork::new(), Settings::default(), None, "0.1.0").profile();
        local.host(&host, settings, "").unwrap();
        let mut lobby = local.lobby().unwrap().clone();
        lobby.is_host = false;
        lobby.local_slot = MAX_PLAYERS;

        for screen in [Screen::Lobby, Screen::Army] {
            let mut menu = Menu::new(Guest(lobby.clone()), Settings::default(), None, "0.1.0");
            let mut ui = Ui::new();
            menu.show(screen);
            ui.begin_frame(UiInput::default(), (1280, 760));
            menu.frame(&mut ui);
            ui.end_frame();
            assert_eq!(menu.screen(), Screen::Play, "{screen:?}");
        }
    }

    #[test]
    fn a_new_lobby_starts_the_army_screen_from_its_own_army() {
        let mut h = Harness::new();
        h.menu.set_roster(vec![RosterUnit {
            name: "Yari Ashigaru".into(),
            faction: Faction::EmberClans,
            points: 400,
            hero: false,
        }]);
        h.menu.settings.faction = Faction::EmberClans;
        h.click("Play");
        h.click_last("Host");
        h.click_last("Army");
        let (x, y) = find_all(&h.ui.draw, "+")[0];
        h.click_at(x, y);
        assert!(h.has("1 regiment, 400 of 4,000 points"));
        // The match starts (or the host drops) while the screen is open, so
        // it never sees Done. Later menus start again, in a new lobby.
        h.menu.net().leave();
        h.menu.show(Screen::Main);
        h.frame(UiInput::default());
        h.click("Play");
        h.click_last("Host");
        h.click_last("Army");
        assert_eq!(h.menu.screen(), Screen::Army);
        assert!(h.has("the Balanced mix will be picked for you"));
        assert!(!h.has("1 regiment,"), "the old lobby's draft");
    }

    #[test]
    fn the_army_builder_spends_the_points_budget() {
        let mut h = Harness::new();
        let unit = |name: &str, faction, points| RosterUnit {
            name: name.into(),
            faction,
            points,
            hero: false,
        };
        h.menu.set_roster(vec![
            unit("Yari Ashigaru", Faction::EmberClans, 400),
            unit("Bone Pikes", Faction::CarrionConcord, 400),
            unit("Yumi Ashigaru", Faction::EmberClans, 600),
        ]);
        h.menu.settings.faction = Faction::EmberClans;
        h.click("Play");
        h.click_last("Host");
        assert!(h.has("Points: 4,000"));
        assert!(h.has("Army: picked for you"));
        h.click_last("Army");
        assert_eq!(h.menu.screen(), Screen::Army);
        assert!(h.has("Yari Ashigaru") && h.has("Yumi Ashigaru"));
        assert!(!h.has("Bone Pikes"), "only your faction's regiments");
        assert!(h.has("the Balanced mix will be picked for you"));
        let plus = |h: &Harness| find_all(&h.ui.draw, "+");
        for _ in 0..3 {
            let (x, y) = plus(&h)[0];
            h.click_at(x, y);
        }
        let (x, y) = plus(&h)[1];
        h.click_at(x, y);
        assert!(h.has("4 regiments, 1,800 of 4,000 points"), "spent");
        // One spearmen fewer.
        let (x, y) = find_all(&h.ui.draw, "-")[0];
        h.click_at(x, y);
        assert!(h.has("3 regiments, 1,400 of 4,000 points"));
        h.click_last("Done");
        assert_eq!(h.menu.screen(), Screen::Lobby);
        assert!(h.has("Army: 3 regiments, 1,400 of 4,000 points."));
        h.click("Add AI");
        let (x, y) = *find_all(&h.ui.draw, "Start").last().unwrap();
        h.frame(UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        });
        match &h.last {
            MenuAction::StartMatch(m) => {
                assert_eq!(m.players[0].army, vec![0, 0, 2]);
                assert!(m.players[1].army.is_empty(), "the AI picks its own");
                assert_eq!(m.settings.budget, Budget::Battle);
            }
            other => panic!("expected StartMatch, got {other:?}"),
        }
    }

    /// A hero is bought once, at a level his points rise with, and leads
    /// the list.
    #[test]
    fn the_army_builder_buys_a_hero_at_a_level() {
        let mut h = Harness::new();
        let unit = |name: &str, points, hero| RosterUnit {
            name: name.into(),
            faction: Faction::EmberClans,
            points,
            hero,
        };
        h.menu.set_roster(vec![
            unit("Yari Ashigaru", 400, false),
            unit("The Daimyo", 600, true),
        ]);
        h.menu.settings.faction = Faction::EmberClans;
        h.click("Play");
        h.click_last("Host");
        h.click_last("Army");
        // The regiment's row, then the hero's.
        let plus = |h: &Harness| find_all(&h.ui.draw, "+");
        let (x, y) = plus(&h)[0];
        h.click_at(x, y);
        let (x, y) = plus(&h)[1];
        h.click_at(x, y);
        assert!(h.has("Lv 1") && h.has("600 points"));
        assert!(h.has("1 regiment and a hero, 1,000 of 4,000 points"));
        for _ in 0..4 {
            let (x, y) = plus(&h)[1];
            h.click_at(x, y);
        }
        assert!(h.has("Lv 5") && h.has("960 points"), "15% more a level");
        assert!(h.has("1,360 of 4,000 points"));
        let (x, y) = find_all(&h.ui.draw, "-")[1];
        h.click_at(x, y);
        assert!(h.has("Lv 4"));
        h.click_last("Done");
        let army = h.menu.net.lobby().unwrap().slots[0].army.clone();
        assert_eq!(army, vec![army::entry(1, 4), 0], "the hero first");
    }

    #[test]
    fn a_budget_that_runs_out_stops_the_builder() {
        let mut h = Harness::new();
        h.menu.set_roster(vec![RosterUnit {
            name: "Yari Ashigaru".into(),
            faction: Faction::EmberClans,
            points: 1_500,
            hero: false,
        }]);
        h.menu.settings.faction = Faction::EmberClans;
        h.click("Play");
        h.click_last("Host");
        h.click("Points: 4,000");
        assert!(h.has("Points: 8,000"), "the host steps the budget");
        h.click_last("Army");
        for _ in 0..7 {
            let (x, y) = find_all(&h.ui.draw, "+")[0];
            h.click_at(x, y);
        }
        // 8,000 buys five at 1,500; the sixth doesn't fit.
        assert!(h.has("5 regiments, 7,500 of 8,000 points"));
    }

    #[test]
    fn a_six_player_lobby_fits_all_rows_above_the_footer() {
        for screen in [(1280, 720), (1280, 760), (960, 540)] {
            let mut h = Harness::new();
            h.click("Play");
            h.click_last("Host");
            for _ in 0..MAX_PLAYERS - 1 {
                h.click("Add AI");
            }
            assert!(
                h.menu
                    .net
                    .lobby()
                    .unwrap()
                    .slots
                    .iter()
                    .all(crate::lobby::Slot::occupied)
            );
            h.ui.begin_frame(UiInput::default(), screen);
            h.menu.frame(&mut h.ui);
            h.ui.end_frame();
            assert!(h.has("AI 6"));
            let (_, last_row) = h.text_pos("AI 6");
            let (_, leave) = h.text_pos("Leave");
            let (_, hint) = h.text_pos("Everyone is ready.");
            assert!(last_row < hint && hint < leave, "{screen:?}");
            assert!(leave + 22 <= screen.1, "{screen:?}");
        }
    }

    #[test]
    fn leaving_the_lobby_returns_to_play() {
        let mut h = Harness::new();
        h.click("Play");
        h.click_last("Host");
        h.click("Leave");
        assert_eq!(h.menu.screen(), Screen::Play);
        assert!(h.menu.net.lobby().is_none());
    }

    #[test]
    fn conquest_can_be_hosted_on_its_own_maps() {
        let mut h = Harness::new();
        h.click("Play");
        h.click("Mode:");
        assert!(h.has("Mode: Conquest"));
        assert!(h.has("Map: Land: Random"));
        h.click("Map: Land: Random");
        assert!(h.has("Map: Land: Plains"));
        // Back to Field Battle, on its own first map, and back again.
        h.click("Mode: Conquest");
        assert!(h.has("Mode: Siege"));
        h.click("Mode: Siege");
        assert!(h.has("Map: Measured: Random"));
        h.click("Mode:");
        assert!(h.has("Map: Land: Random"));
        h.click("Map: Land: Random");
        h.click_last("Host");
        assert_eq!(h.menu.screen(), Screen::Lobby);
        let lobby = h.menu.net.lobby().unwrap();
        assert_eq!(lobby.settings.mode, GameMode::Conquest);
        assert_eq!(lobby.settings.map_name(), "Land: Plains");
    }

    #[test]
    fn a_join_error_sits_clear_of_the_host_and_join_buttons() {
        let mut h = Harness::new();
        h.click("Play");
        let (x, y) = h.text_pos("Address or join code");
        h.click_at(x, y);
        type_text(&mut h, "192.168.1.9:7777");
        h.click_last("Join");
        // The error's text sits in the footer row beside Back (44 tall),
        // under the Host and Join buttons, in two lines at most.
        let (_, back_y) = h.text_pos("Back");
        let rows: std::collections::BTreeSet<u16> =
            h.ui.draw
                .quads
                .iter()
                .filter(|q| q.glyph != crate::draw::SOLID && q.color == theme::BAD_INK)
                .map(|q| q.pos[1])
                .collect();
        assert!(!rows.is_empty() && rows.len() <= 2, "{rows:?}");
        assert!(
            rows.iter().all(|&r| (i32::from(r) - back_y).abs() < 22),
            "{rows:?} {back_y}"
        );
    }

    #[test]
    fn learn_starts_the_tutorial_and_shows_the_primers() {
        let mut h = Harness::new();
        h.click("Learn");
        assert_eq!(h.menu.screen(), Screen::Learn);
        assert!(h.has("First Harvest"));
        // A primer for each faction, with a practice match.
        h.click("Brood");
        assert_eq!(h.menu.screen(), Screen::Primer);
        assert!(h.has("Your larvae"));
        h.click("Next >");
        assert!(h.has("Your Resonator") || h.has("Resonance and power"));
        h.click("Back");
        assert_eq!(h.menu.screen(), Screen::Learn);
        let (x, y) = h.text_pos("Start the tutorial");
        h.frame(UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        });
        match std::mem::replace(&mut h.last, MenuAction::None) {
            MenuAction::StartTutorial(setup) => {
                assert_eq!(setup.settings.mode, GameMode::Conquest);
                assert_eq!(setup.players.len(), 2);
                assert_eq!(setup.players[0].faction, Faction::EmberClans);
                assert_eq!(setup.players[1].kind, SlotKind::Ai);
                assert_eq!(setup.players[1].ai_level, 0);
            }
            other => panic!("expected the tutorial, got {other:?}"),
        }
    }

    #[test]
    fn play_screen_explains_that_joining_is_not_built() {
        let mut h = Harness::new();
        h.click("Play");
        assert!(h.has("No games found yet"));
        // Join is disabled until something is typed.
        h.click_last("Join");
        assert!(!h.has("Joining friends"));
        let (x, y) = h.text_pos("Address or join code");
        h.click_at(x, y);
        h.frame(UiInput {
            typed: "192.168.1.9:7777".into(),
            ..Default::default()
        });
        h.frame(UiInput::default());
        assert!(h.has("192.168.1.9:7777"));
        h.click_last("Join");
        assert!(h.has("Joining friends needs networking"));
        assert_eq!(h.menu.screen(), Screen::Play);
    }

    #[test]
    fn settings_changes_are_reported_and_saved_on_back() {
        let dir = std::env::temp_dir().join(format!("gc_ui_menu_{}", std::process::id()));
        let path = dir.join("settings.ron");
        let mut h = Harness::new();
        h.menu.settings_path = Some(path.clone());
        h.click("Settings");
        h.click("Interface");
        h.click("UI scale: 100%");
        assert!(h.menu.settings().ui_scale != 100);
        h.click("Accessibility");
        h.click("Larger text");
        assert!(h.menu.settings().larger_text);
        h.click("Graphics");
        // Clarity is off until asked for, and is saved too.
        assert!(!h.menu.settings().clarity);
        h.click("Clarity: plain light, no grain");
        assert!(h.menu.settings().clarity);
        // Tilt-shift is off until asked for, and is saved.
        assert!(!h.menu.settings().tilt_shift);
        h.click("Tilt-shift: soft top and bottom");
        assert!(h.menu.settings().tilt_shift);
        // Blood is stylised until Full blood is asked for, and is saved.
        assert!(!h.menu.settings().full_blood);
        h.click("Full blood: heavier wounds");
        assert!(h.menu.settings().full_blood);
        h.click("Back");
        assert_eq!(h.menu.screen(), Screen::Main);
        let saved = Settings::load(&path);
        assert!(saved.larger_text && saved.clarity && saved.tilt_shift && saved.full_blood);
        assert_eq!(saved.ui_scale, h.menu.settings().ui_scale);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn typing_a_name_in_settings_updates_the_profile() {
        let mut h = Harness::new();
        h.click("Settings");
        h.click("Interface");
        let (x, y) = h.text_pos("Player");
        h.click_at(x, y);
        // Clicking the text of the field itself: it is the prefilled name.
        h.frame(UiInput {
            backspace: true,
            ..Default::default()
        });
        h.frame(UiInput {
            typed: "x".into(),
            ..Default::default()
        });
        h.frame(UiInput::default());
        let name = h.menu.settings().player_name.clone();
        assert!(name.ends_with('x'), "{name}");
    }

    #[test]
    fn the_controls_page_takes_a_key_warns_of_a_clash_and_swaps() {
        use crate::keys::{self, Action};
        let mut h = Harness::new();
        h.click("Settings");
        h.click("Controls");
        // Esc leaves the key as it was, and the page open.
        h.click("Move");
        assert!(h.menu.capturing_key());
        h.key(|i| i.escape = true);
        assert!(!h.menu.capturing_key());
        assert_eq!(h.menu.screen(), Screen::Settings);
        // A free key is taken at once.
        h.click("Move");
        h.key(|i| i.key = Some(Some("KeyG")));
        assert_eq!(h.menu.settings().keys.key(Action::Slot1), "KeyG");
        // A used one names the other action and waits for Swap.
        h.click("Move");
        h.key(|i| i.key = Some(Some("KeyW")));
        assert!(h.has("W is already Attack."));
        assert_eq!(h.menu.settings().keys.key(Action::Slot1), "KeyG");
        h.click_last("Swap");
        let keys_now = &h.menu.settings().keys;
        assert_eq!(keys_now.key(Action::Slot1), "KeyW");
        assert_eq!(keys_now.key(Action::Slot2), "KeyG");
        // A key nothing can go on says so; one the game used says what for.
        h.click("Move");
        h.key(|i| i.key = Some(None));
        assert!(h.menu.capturing_key() && h.has("Nothing can be put on that key."));
        h.key(|i| i.key = Some(Some("F6")));
        assert!(h.has("F6 was the key for Hero view"));
        h.click("Reset keys to defaults");
        assert!(h.menu.settings().keys.is_default());
        keys::show(&Default::default());
    }

    #[test]
    fn escape_goes_back_one_screen() {
        let mut h = Harness::new();
        h.click("Play");
        h.key(|i| i.escape = true);
        assert_eq!(h.menu.screen(), Screen::Main);
        h.click("Settings");
        assert_eq!(h.menu.screen(), Screen::Settings);
        h.key(|i| i.escape = true);
        assert_eq!(h.menu.screen(), Screen::Main);
    }

    /// A practice network that also hears games on the "LAN".
    #[derive(Default)]
    struct Found {
        inner: LocalNetwork,
        games: Vec<DiscoveredGame>,
        /// What the host's lobby shows for friends to join by, and its code.
        invite: Option<(String, String)>,
    }

    impl Network for Found {
        fn host(&mut self, me: &Profile, s: LobbySettings, pw: &str) -> Result<(), NetError> {
            self.inner.host(me, s, pw)
        }
        fn discovered(&mut self) -> &[DiscoveredGame] {
            &self.games
        }
        fn invite(&self) -> Option<(&str, &str)> {
            self.invite.as_ref().map(|(t, c)| (t.as_str(), c.as_str()))
        }
        fn join(&mut self, me: &Profile, target: &str, pw: &str) -> Result<(), NetError> {
            self.inner.join(me, target, pw)
        }
        fn lobby(&self) -> Option<&LobbyState> {
            self.inner.lobby()
        }
        fn edit_slot(&mut self, slot: usize, edit: SlotEdit) {
            self.inner.edit_slot(slot, edit);
        }
        fn edit_settings(&mut self, s: LobbySettings) {
            self.inner.edit_settings(s);
        }
        fn start_match(&mut self) -> Result<MatchStart, NetError> {
            self.inner.start_match()
        }
        fn leave(&mut self) {
            self.inner.leave();
        }
        fn poll(&mut self) -> Vec<NetEvent> {
            self.inner.poll()
        }
    }

    fn game(n: u8) -> DiscoveredGame {
        DiscoveredGame {
            host: format!("Host{n}"),
            map: "Marsh".into(),
            players: 1,
            max_players: 4,
            version: "0.1.0".into(),
            locked: false,
            playing: false,
            saved: false,
            address: format!("10.0.0.{n}:7777"),
        }
    }

    fn found_frame(menu: &mut Menu<Found>, ui: &mut Ui, input: UiInput) {
        ui.begin_frame(input, (1280, 760));
        menu.frame(ui);
        ui.end_frame();
    }

    #[test]
    fn the_host_copies_the_join_code_from_the_lobby() {
        let net = Found {
            invite: Some((
                "Tailscale code K7QD-M2XA (100.101.7.3) - Wi-Fi code 9ABC-DEF0 (192.168.1.20)"
                    .into(),
                "K7QD-M2XA".into(),
            )),
            ..Found::default()
        };
        let mut menu = Menu::new(net, Settings::default(), None, "0.1.0");
        let mut ui = Ui::new();
        menu.show(Screen::Play);
        found_frame(&mut menu, &mut ui, UiInput::default());
        let click = |ui: &Ui, t: &str| {
            let (x, y) = *find_all(&ui.draw, t).last().unwrap();
            UiInput {
                mouse: (x, y),
                pressed: true,
                released: true,
                ..Default::default()
            }
        };
        let host = click(&ui, "Host");
        found_frame(&mut menu, &mut ui, host);
        found_frame(&mut menu, &mut ui, UiInput::default());
        assert_eq!(menu.screen(), Screen::Lobby);
        assert!(find_text(&ui.draw, "Tailscale code K7QD-M2XA").is_some());
        let copy = click(&ui, "Copy");
        ui.begin_frame(copy, (1280, 760));
        let action = menu.frame(&mut ui);
        ui.end_frame();
        assert!(
            matches!(action, MenuAction::Copy(ref c) if c == "K7QD-M2XA"),
            "{action:?}"
        );
        // The button says what happened once the game has tried.
        menu.copied(false);
        found_frame(&mut menu, &mut ui, UiInput::default());
        assert!(find_text(&ui.draw, "Failed").is_some());
        menu.copied(true);
        found_frame(&mut menu, &mut ui, UiInput::default());
        assert!(find_text(&ui.draw, "Copied").is_some());
        // The whole line still shows, both codes and addresses.
        assert!(find_text(&ui.draw, "(192.168.1.20)").is_some());
    }

    #[test]
    fn a_game_appearing_or_expiring_does_not_move_text_focus() {
        let mut menu = Menu::new(Found::default(), Settings::default(), None, "0.1.0");
        let mut ui = Ui::new();
        menu.show(Screen::Play);
        found_frame(&mut menu, &mut ui, UiInput::default());
        let (x, y) = find_text(&ui.draw, "Address or join code").unwrap();
        let click = UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        };
        found_frame(&mut menu, &mut ui, click);
        let typed = |s: &str| UiInput {
            mouse: (x, y),
            typed: s.into(),
            ..Default::default()
        };
        found_frame(&mut menu, &mut ui, typed("10."));
        // Games appear and expire between keystrokes.
        for games in [1, 3, 0, 2] {
            menu.net.games = (1..=games).map(game).collect();
            found_frame(&mut menu, &mut ui, typed("1"));
        }
        assert_eq!(menu.address, "10.1111");
        assert!(
            menu.join_password.is_empty(),
            "nothing leaked into the password"
        );
        assert!(ui.text_focused());
    }

    #[test]
    fn a_selected_game_is_kept_by_address_when_the_list_changes() {
        let mut menu = Menu::new(Found::default(), Settings::default(), None, "0.1.0");
        let mut ui = Ui::new();
        menu.show(Screen::Play);
        menu.net.games = vec![game(1), game(2)];
        found_frame(&mut menu, &mut ui, UiInput::default());
        let (x, y) = find_text(&ui.draw, "Host2").unwrap();
        let click = UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        };
        found_frame(&mut menu, &mut ui, click);
        assert_eq!(menu.selected_game.as_deref(), Some("10.0.0.2:7777"));
        // The first game expires: the pick is still the same game.
        menu.net.games = vec![game(2)];
        found_frame(&mut menu, &mut ui, UiInput::default());
        assert_eq!(menu.selected_game.as_deref(), Some("10.0.0.2:7777"));
    }

    fn picture_quads(draw: &DrawList) -> usize {
        let live = crate::draw::LIVE_PICTURE;
        draw.quads.iter().filter(|q| q.glyph == live).count()
    }

    fn send_picture(menu: &mut Menu) {
        let key = menu.wanted_map_preview().expect("a picture is wanted");
        let picture = MapPicture::plain([1, 2, 3, 255]);
        menu.set_map_preview(key, picture, vec![[0.25, 0.25], [0.75, 0.75]]);
    }

    /// Type `text` into the focused field.
    fn type_text(h: &mut Harness, text: &str) {
        h.frame(UiInput {
            typed: text.into(),
            ..Default::default()
        });
    }

    fn lobby_seed(h: &Harness) -> u64 {
        h.menu.net.lobby().unwrap().settings.map_seed
    }

    /// Click in the map code box and empty it.
    fn clear_code_box(h: &mut Harness) {
        let code = map_code(lobby_seed(h));
        h.click(&code);
        for _ in 0..24 {
            h.frame(UiInput {
                backspace: true,
                ..Default::default()
            });
        }
    }

    #[test]
    fn the_lobby_shows_the_map_picture_code_and_new_map_button() {
        let mut h = Harness::new();
        h.click("Play");
        h.click_last("Host");
        assert_eq!(h.menu.screen(), Screen::Lobby);
        assert!(h.has("New map") && h.has("Map code") && h.has("0000-0000-6772-7562"));
        // The lobby asks for the map it is on, sized for the players in it.
        let seed = crate::lobby::DEFAULT_MAP_SEED;
        assert_eq!(
            h.menu.wanted_map_preview(),
            Some(field(DEFAULT_MAP, 512, seed))
        );
        // Up to four players share a map, so a new one changes nothing.
        h.click("Add AI");
        assert_eq!(
            h.menu.wanted_map_preview(),
            Some(field(DEFAULT_MAP, 512, seed))
        );
        // Until the game answers there is a grey box, not a picture.
        assert_eq!(picture_quads(&h.ui.draw), 0);
        assert_eq!(h.menu.shown_map_preview(), None);
        send_picture(&mut h.menu);
        h.frame(UiInput::default());
        assert_eq!(
            h.menu.shown_map_preview(),
            Some(field(DEFAULT_MAP, 512, seed))
        );
        assert!(picture_quads(&h.ui.draw) > 0);
        // A picture of some other map arriving does not replace it.
        h.menu
            .set_map_preview(field(1, 512, seed), MapPicture::plain([0; 4]), Vec::new());
        h.frame(UiInput::default());
        assert_eq!(
            h.menu.shown_map_preview(),
            Some(field(DEFAULT_MAP, 512, seed))
        );
    }

    #[test]
    fn the_lobby_picture_follows_the_map_choice_and_seed() {
        let mut h = Harness::new();
        h.click("Play");
        h.click_last("Host");
        // The map stepper (its column cuts the name short).
        h.click("Measured:");
        let seed = |h: &Harness| match h.menu.wanted_map_preview() {
            Some(MapPreviewKey::Field { seed, .. }) => seed,
            other => panic!("{other:?}"),
        };
        let wanted = h.menu.wanted_map_preview().unwrap();
        let MapPreviewKey::Field { choice, .. } = wanted else {
            panic!("{wanted:?}")
        };
        assert_eq!(MAPS[choice], "Measured: Plains");
        let before = seed(&h);
        h.click("New map");
        assert_ne!(seed(&h), before);
        assert_eq!(seed(&h), lobby_seed(&h));
        // Out of the lobby, nothing is wanted.
        h.click("Leave");
        h.click("Back");
        assert_eq!(h.menu.wanted_map_preview(), None);
    }

    #[test]
    fn new_map_in_the_lobby_changes_the_seed_and_the_code() {
        let mut h = Harness::new();
        h.click("Play");
        h.click_last("Host");
        let before = lobby_seed(&h);
        h.click("New map");
        let after = lobby_seed(&h);
        assert_ne!(before, after);
        assert!(h.has(&map_code(after)));
        assert!(!h.has(&map_code(before)));
        h.click("New map");
        assert_ne!(lobby_seed(&h), after);
    }

    #[test]
    fn the_host_types_in_a_map_code() {
        let mut h = Harness::new();
        h.click("Play");
        h.click_last("Host");
        clear_code_box(&mut h);
        type_text(&mut h, "deadbeef01234567");
        // Nothing happens until the code is used.
        assert_eq!(lobby_seed(&h), crate::lobby::DEFAULT_MAP_SEED);
        h.click("Use");
        assert_eq!(lobby_seed(&h), 0xDEAD_BEEF_0123_4567);
        assert!(h.has("DEAD-BEEF-0123-4567"));
        // Enter does it too.
        clear_code_box(&mut h);
        type_text(&mut h, "0000 0000 0000 00ff");
        h.frame(UiInput {
            enter: true,
            ..Default::default()
        });
        assert_eq!(lobby_seed(&h), 0xFF);
        assert!(!h.has("Not a map code"));
    }

    #[test]
    fn a_map_code_that_is_not_one_is_ignored_with_a_message() {
        let mut h = Harness::new();
        h.click("Play");
        h.click_last("Host");
        h.click("Add AI");
        assert!(h.has("Everyone is ready."));
        clear_code_box(&mut h);
        type_text(&mut h, "not a code");
        // Enter in the box submits the code, not the match.
        h.frame(UiInput {
            enter: true,
            ..Default::default()
        });
        assert!(!matches!(h.last, MenuAction::StartMatch(_)));
        assert_eq!(lobby_seed(&h), crate::lobby::DEFAULT_MAP_SEED);
        assert!(h.has("Not a map code"));
        // Typing again takes the message away.
        h.click("not a code");
        type_text(&mut h, "x");
        assert!(!h.has("Not a map code"));
    }

    #[test]
    fn new_map_under_a_map_code_note_keeps_the_sky_steppers() {
        let mut h = Harness::new();
        h.click("Play");
        h.click_last("Host");
        assert!(h.has("Weather"));
        clear_code_box(&mut h);
        type_text(&mut h, "not a code");
        h.frame(UiInput {
            enter: true,
            ..Default::default()
        });
        h.frame(UiInput::default());
        assert!(h.has("Not a map code") && !h.has("Weather"));
        // The frame after New map: the note was about the old map, so the
        // steppers are back at once rather than one frame later.
        h.click("New map");
        assert!(!h.has("Not a map code"));
        assert!(h.has("Weather"));
    }

    #[test]
    fn the_main_menu_says_why_the_unit_viewer_did_not_open() {
        let mut h = Harness::new();
        h.click("Unit viewer");
        // The click's frame asked for the viewer; the game says no.
        let why = "The unit viewer needs the 3D models, which did not load.";
        h.menu.tell(why.into());
        h.frame(UiInput::default());
        assert_eq!(h.menu.screen(), Screen::Main);
        assert!(h.has(why));
        h.click("Settings");
        h.click("Back");
        assert!(!h.has(why));
    }

    #[test]
    fn the_lobby_says_why_start_failed() {
        let mut h = Harness::new();
        h.click("Play");
        h.click_last("Host");
        h.click("Add AI");
        assert!(h.has("Everyone is ready."));
        h.menu.tell("The match has already started.".into());
        h.frame(UiInput::default());
        assert!(h.has("The match has already started."));
        assert!(!h.has("Everyone is ready."));
    }

    #[test]
    fn a_failed_start_gives_way_to_a_live_blocker() {
        let mut h = Harness::new();
        h.click("Play");
        h.click_last("Host");
        h.click("Add AI");
        h.menu.tell("The match has already started.".into());
        h.frame(UiInput::default());
        assert!(h.has("The match has already started."));
        // The lobby changes under it: the line says why Start is greyed
        // out now, and the old failure does not come back after.
        h.click("Remove");
        h.frame(UiInput::default());
        assert!(h.has("Add at least one more player"));
        assert!(!h.has("The match has already started."));
        h.click("Add AI");
        h.frame(UiInput::default());
        assert!(h.has("Everyone is ready."));
        assert!(!h.has("The match has already started."));
    }

    /// A network that takes every join and notes where it went.
    #[derive(Default)]
    struct Joins(Vec<(String, String)>);

    impl Network for Joins {
        fn host(&mut self, _: &Profile, _: LobbySettings, _: &str) -> Result<(), NetError> {
            Ok(())
        }
        fn discovered(&mut self) -> &[DiscoveredGame] {
            &[]
        }
        fn join(&mut self, _: &Profile, target: &str, pw: &str) -> Result<(), NetError> {
            self.0.push((target.into(), pw.into()));
            Ok(())
        }
        fn lobby(&self) -> Option<&LobbyState> {
            None
        }
        fn edit_slot(&mut self, _: usize, _: SlotEdit) {}
        fn edit_settings(&mut self, _: LobbySettings) {}
        fn start_match(&mut self) -> Result<MatchStart, NetError> {
            Err(NetError::Unavailable("joins".into()))
        }
        fn leave(&mut self) {}
        fn poll(&mut self) -> Vec<NetEvent> {
            Vec::new()
        }
    }

    #[test]
    fn rejoin_goes_back_to_the_last_game_joined() {
        let frame = |menu: &mut Menu<Joins>, ui: &mut Ui, input: UiInput| {
            ui.begin_frame(input, (1280, 760));
            menu.frame(ui);
            ui.end_frame();
        };
        let click = |ui: &Ui, t: &str| {
            let (x, y) = *find_all(&ui.draw, t).last().unwrap();
            UiInput {
                mouse: (x, y),
                pressed: true,
                released: true,
                ..Default::default()
            }
        };
        let mut menu = Menu::new(Joins::default(), Settings::default(), None, "0.1.0");
        let mut ui = Ui::new();
        menu.show(Screen::Play);
        frame(&mut menu, &mut ui, UiInput::default());
        // Nothing joined yet: no Rejoin.
        assert!(find_text(&ui.draw, "Rejoin").is_none());
        let (x, y) = find_text(&ui.draw, "Address or join code").unwrap();
        frame(
            &mut menu,
            &mut ui,
            UiInput {
                mouse: (x, y),
                pressed: true,
                released: true,
                ..Default::default()
            },
        );
        frame(
            &mut menu,
            &mut ui,
            UiInput {
                mouse: (x, y),
                typed: "K7QD-M2XA".into(),
                ..Default::default()
            },
        );
        let join = click(&ui, "Join");
        frame(&mut menu, &mut ui, join);
        assert_eq!(menu.net.0, [("K7QD-M2XA".to_string(), String::new())]);
        // Remembered, and offered once back on the Play screen.
        assert_eq!(menu.settings().last_game, "K7QD-M2XA");
        menu.show(Screen::Play);
        menu.address.clear();
        frame(&mut menu, &mut ui, UiInput::default());
        // The Rejoin button, with where it goes under it.
        assert!(find_text(&ui.draw, "K7QD-M2XA").is_some());
        let rejoin = click(&ui, "Rejoin");
        frame(&mut menu, &mut ui, rejoin);
        assert_eq!(menu.net.0.len(), 2);
        assert_eq!(menu.net.0[1].0, "K7QD-M2XA");
    }

    /// A lobby that somebody else hosts.
    struct Guest(LobbyState);

    impl Network for Guest {
        fn host(&mut self, _: &Profile, _: LobbySettings, _: &str) -> Result<(), NetError> {
            Ok(())
        }
        fn discovered(&mut self) -> &[DiscoveredGame] {
            &[]
        }
        fn join(&mut self, _: &Profile, _: &str, _: &str) -> Result<(), NetError> {
            Ok(())
        }
        fn lobby(&self) -> Option<&LobbyState> {
            Some(&self.0)
        }
        fn edit_slot(&mut self, _: usize, _: SlotEdit) {}
        fn edit_settings(&mut self, _: LobbySettings) {}
        fn start_match(&mut self) -> Result<MatchStart, NetError> {
            Err(NetError::Unavailable("guest".into()))
        }
        fn leave(&mut self) {}
        fn poll(&mut self) -> Vec<NetEvent> {
            Vec::new()
        }
    }

    #[test]
    fn a_joiner_sees_the_map_code_and_picture_but_cannot_change_them() {
        let mut local = LocalNetwork::new();
        let settings = LobbySettings {
            map: 2,
            map_seed: 0xABCD_EF01_2345_6789,
            ..Default::default()
        };
        let host = Menu::new(LocalNetwork::new(), Settings::default(), None, "0.1.0").profile();
        local.host(&host, settings, "").unwrap();
        let mut lobby = local.lobby().unwrap().clone();
        lobby.is_host = false;
        lobby.slots[1] = {
            let mut s = lobby.slots[0].clone();
            s.name = "Guest".into();
            s
        };
        lobby.local_slot = 1;
        let mut menu = Menu::new(Guest(lobby), Settings::default(), None, "0.1.0");
        let mut ui = Ui::new();
        menu.show(Screen::Lobby);
        ui.begin_frame(UiInput::default(), (1280, 760));
        menu.frame(&mut ui);
        ui.end_frame();
        assert!(find_text(&ui.draw, "ABCD-EF01-2345-6789").is_some());
        assert!(find_text(&ui.draw, "Map code").is_some());
        assert!(find_text(&ui.draw, "Field Battle · Random: Ford").is_some());
        assert!(find_text(&ui.draw, "New map").is_none());
        assert!(find_text(&ui.draw, "Use").is_none());
        assert_eq!(
            menu.wanted_map_preview(),
            Some(field(2, 512, 0xABCD_EF01_2345_6789))
        );
    }

    #[test]
    fn the_host_card_has_new_map_a_code_box_and_a_picture() {
        let mut h = Harness::new();
        h.click("Play");
        let seed = crate::lobby::DEFAULT_MAP_SEED;
        assert!(h.has("New map") && h.has(&map_code(seed)));
        assert_eq!(
            h.menu.wanted_map_preview(),
            Some(field(DEFAULT_MAP, 512, seed))
        );
        send_picture(&mut h.menu);
        h.frame(UiInput::default());
        assert!(picture_quads(&h.ui.draw) > 0);
        h.click("New map");
        let fresh = h.menu.wanted_map_preview().map(seed_of).unwrap();
        assert_ne!(fresh, seed);
        assert!(h.has(&map_code(fresh)));
        // The new map's picture isn't here yet.
        assert_eq!(picture_quads(&h.ui.draw), 0);
        // A code typed in is used, a junk one is refused.
        h.click(&map_code(fresh));
        for _ in 0..24 {
            h.frame(UiInput {
                backspace: true,
                ..Default::default()
            });
        }
        type_text(&mut h, "0123456789abcdef");
        h.click("Use");
        assert_eq!(
            h.menu.wanted_map_preview().map(seed_of).unwrap(),
            0x0123_4567_89AB_CDEF
        );
        h.click("0123-4567-89AB-CDEF");
        h.frame(UiInput {
            backspace: true,
            ..Default::default()
        });
        h.click("Use");
        assert!(h.has("Not a map code"));
        assert_eq!(
            h.menu.wanted_map_preview().map(seed_of).unwrap(),
            0x0123_4567_89AB_CDEF
        );
        // The hosted lobby is on the chosen map.
        h.click_last("Host");
        assert_eq!(lobby_seed(&h), 0x0123_4567_89AB_CDEF);
    }

    #[test]
    fn a_starting_map_seed_can_be_set_for_the_host_card() {
        let mut h = Harness::new();
        h.menu.set_host_map_seed(12345);
        h.click("Play");
        assert_eq!(
            h.menu.wanted_map_preview(),
            Some(field(DEFAULT_MAP, 512, 12345))
        );
        assert!(h.has(&map_code(12345)));
        h.click_last("Host");
        assert_eq!(lobby_seed(&h), 12345);
    }

    #[test]
    fn the_lobby_fits_with_the_picture_at_every_size() {
        for size in [
            (1280, 760),
            (1280, 720),
            (1024, 600),
            (960, 540),
            (853, 506),
        ] {
            let mut h = Harness::new();
            h.click("Play");
            h.click_last("Host");
            for _ in 0..MAX_PLAYERS - 1 {
                h.click("Add AI");
            }
            for round in 0..2 {
                h.ui.begin_frame(UiInput::default(), size);
                h.menu.frame(&mut h.ui);
                h.ui.end_frame();
                let wanted = h.menu.wanted_map_preview();
                if round == 0 {
                    // Six players: a bigger map.
                    assert!(
                        wanted.is_none_or(|w| matches!(w, MapPreviewKey::Field { tiles: 768, .. })),
                        "{size:?}"
                    );
                    if wanted.is_some() {
                        send_picture(&mut h.menu);
                    }
                } else if wanted.is_some() {
                    assert!(picture_quads(&h.ui.draw) > 0, "{size:?}");
                }
                for q in h.ui.draw.quads.iter().filter(|q| !q.is_soft()) {
                    let right = i32::from(q.pos[0]) + i32::from(q.size[0]);
                    let bottom = i32::from(q.pos[1]) + i32::from(q.size[1]);
                    assert!(right <= size.0 && bottom <= size.1, "{size:?}: {q:?}");
                }
                let (_, last_row) = h.text_pos("AI 6");
                let (_, code) = h.text_pos("Map code");
                let (_, leave) = h.text_pos("Leave");
                assert!(code < last_row && last_row < leave, "{size:?}");
            }
            // The picture is there at the common sizes and goes only on the
            // shortest windows.
            if size.1 >= 600 {
                assert!(h.menu.wanted_map_preview().is_some(), "{size:?}");
            }
        }
    }

    #[test]
    fn lobby_sizes_keep_the_rows_tall_enough_and_the_picture_big_enough() {
        for h in [480, 506, 540, 600, 720, 760, 900, 1080, 1440] {
            let k = (h as f32 / 720.0).clamp(0.72, 1.0);
            let sp = |n: i32| (n as f32 * k).round() as i32;
            let (row, side) = lobby_sizes(h, k);
            let least = if side == 0 { LEAST_ROW } else { sp(48) };
            assert!(row >= least && row <= sp(56), "{h}: rows {row}");
            assert!(
                side == 0 || (sp(64)..=sp(96)).contains(&side),
                "{h}: {side}"
            );
            let total =
                sp(64 + 36 + 20 + 4) + 124 + side.max(sp(36)) + MAX_PLAYERS as i32 * (row + sp(6));
            assert!(total <= h - 24, "{h}: {total} tall");
        }
        // A tall window gets everything at full size.
        let (row, side) = lobby_sizes(1080, 1.0);
        assert_eq!((row, side), (56, 96));
    }

    #[test]
    fn every_screen_draws_inside_the_window() {
        for (size, mode) in [(1280, 760), (853, 506), (1024, 600)]
            .into_iter()
            .flat_map(|size| [GameMode::FieldBattle, GameMode::Conquest].map(|m| (size, m)))
        {
            let mut h = Harness::new();
            h.menu.set_roster(vec![RosterUnit {
                name: "Yari Ashigaru".into(),
                faction: h.menu.settings.faction,
                points: 400,
                hero: false,
            }]);
            h.menu
                .net
                .host(
                    &h.menu.profile(),
                    LobbySettings {
                        mode,
                        ..Default::default()
                    },
                    "",
                )
                .unwrap();
            for screen in [
                Screen::Main,
                Screen::Play,
                Screen::Lobby,
                Screen::Army,
                Screen::Settings,
            ] {
                h.menu.show(screen);
                h.ui.begin_frame(UiInput::default(), size);
                h.menu.frame(&mut h.ui);
                h.ui.end_frame();
                for q in h.ui.draw.quads.iter().filter(|q| !q.is_soft()) {
                    let right = i32::from(q.pos[0]) + i32::from(q.size[0]);
                    let bottom = i32::from(q.pos[1]) + i32::from(q.size[1]);
                    assert!(
                        right <= size.0 && bottom <= size.1,
                        "{screen:?} {size:?} {mode:?} overflows: {q:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn text_keeps_to_its_place_at_every_scale() {
        for (screen, mode) in crate::text_check::screens().into_iter().flat_map(|s| {
            [GameMode::FieldBattle, GameMode::Conquest, GameMode::Siege].map(|m| (s, m))
        }) {
            let mut h = Harness::new();
            h.menu.settings.player_name = "Marshal Ana of t".into();
            h.menu.set_graphics_status(crate::settings::GraphicsStatus {
                realistic: false,
                ultra_offered: true,
                held: Some(
                    "Ultra is easing off to hold the frame rate: ground relief, rain rings and 3 more off.".into(),
                ),
            });
            let settings = LobbySettings {
                mode,
                ..Default::default()
            };
            h.menu.net.host(&h.menu.profile(), settings, "").unwrap();
            for i in 1..MAX_PLAYERS {
                h.menu.net.edit_slot(i, SlotEdit::Kind(SlotKind::Ai));
            }
            for page in [
                Screen::Main,
                Screen::Play,
                Screen::Lobby,
                Screen::Army,
                Screen::Replays,
                Screen::Settings,
                Screen::Learn,
                Screen::Primer,
            ] {
                h.menu.show(page);
                h.ui.begin_frame(UiInput::default(), screen);
                h.menu.frame(&mut h.ui);
                h.ui.end_frame();
                let what = format!("{page:?} for {mode:?}");
                crate::text_check::text_keeps_to_its_place(&what, &h.ui.draw, screen);
                crate::text_check::no_text_is_half_covered(&what, &h.ui.draw, screen);
            }
        }
        // A hosted lobby with its join codes, as friends reach it.
        for (screen, mode) in crate::text_check::screens().into_iter().flat_map(|s| {
            [GameMode::FieldBattle, GameMode::Conquest, GameMode::Siege].map(|m| (s, m))
        }) {
            let net = Found {
                invite: Some((
                    "Tailscale code K7QD-M2XA (100.101.7.3) - Wi-Fi code 9ABC-DEF0 (192.168.1.20)"
                        .into(),
                    "K7QD-M2XA".into(),
                )),
                ..Found::default()
            };
            let mut menu = Menu::new(net, Settings::default(), None, "0.1.0");
            let settings = LobbySettings {
                mode,
                ..Default::default()
            };
            menu.net.host(&menu.profile(), settings, "").unwrap();
            menu.show(Screen::Lobby);
            let mut ui = Ui::new();
            ui.begin_frame(UiInput::default(), screen);
            menu.frame(&mut ui);
            ui.end_frame();
            assert!(find_text(&ui.draw, "Tailscale code").is_some());
            let what = format!("the {mode:?} lobby with codes");
            crate::text_check::text_keeps_to_its_place(&what, &ui.draw, screen);
            crate::text_check::no_text_is_half_covered(&what, &ui.draw, screen);
        }
        for screen in crate::text_check::screens() {
            let check = |h: &mut Harness, what: &str| {
                h.ui.begin_frame(UiInput::default(), screen);
                h.menu.frame(&mut h.ui);
                h.ui.end_frame();
                crate::text_check::text_keeps_to_its_place(what, &h.ui.draw, screen);
                crate::text_check::no_text_is_half_covered(what, &h.ui.draw, screen);
                let foot = (h.ui.draw.quads.iter().filter(|q| !q.is_soft()))
                    .map(|q| i32::from(q.pos[1]) + i32::from(q.size[1]))
                    .max();
                assert!(foot <= Some(screen.1), "{what} at {screen:?}: {foot:?}");
            };
            let mut h = Harness::new();
            let shelf: Vec<_> = (0..12).map(|n| saved(n, &["Alex", "Sam"])).collect();
            h.menu.set_saves(shelf.iter(), Some(0));
            h.menu.show(Screen::Saves);
            check(&mut h, "Saved matches");
            for page in settings_pages::Page::ALL {
                h.menu.show(Screen::Settings);
                h.menu.page = page;
                check(&mut h, &format!("{page:?} settings"));
            }
            for (opponents, allies) in [(1, 0), (2, 3), (5, 0)] {
                h.menu.settings.skirmish.opponents = opponents;
                h.menu.settings.skirmish.allies = allies;
                h.menu.show(Screen::Skirmish);
                check(&mut h, "Skirmish");
            }
            h.menu.show(Screen::Main);
            h.menu.welcome = true;
            check(&mut h, "the welcome card");
            h.menu.welcome = false;
            h.menu
                .set_saves([saved(1, &[]), saved(2, &[])].iter(), Some(0));
            h.menu
                .set_update(Some(UpdateNote::Available("A newer build is out".into())));
            check(&mut h, "the main menu with an update");
            let mut h = in_match_with(SurrenderItem::Ready);
            check(&mut h, "the main menu in a match");
        }
    }
}
