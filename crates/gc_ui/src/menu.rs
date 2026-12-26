//! The main menu, Play (host or join), lobby, replays and settings screens.
//! See docs/08-ui-ux.md#menus-and-lobby.

use std::path::PathBuf;

use crate::draw::{MapPicture, Rect};
use crate::lobby::{
    Faction, GameMode, LobbySettings, LocalNetwork, MatchStart, NetEvent, Network, Profile,
    RosterUnit, field_map_tiles, fresh_map_seed, map_code, parse_map_code,
};
use crate::remember::hosted_default;
use crate::settings::{GraphicsStatus, Settings};
use crate::ui::{ButtonStyle, Ui, theme};

mod army_page;
mod lobby_page;
mod pages;
mod play;
mod saves;
mod settings_pages;
mod skirmish;
mod welcome;

pub use saves::SavedMatch;
use settings_pages::KeysPage;
pub use settings_pages::{FILE_ONLY, Page, ROWS, Row};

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
    /// The Host card's rules (on new land each time: see
    /// [`Menu::draw_new_land`]).
    host: LobbySettings,
    /// The map seed the Skirmish screen's maps are made from.
    skirmish_seed: u64,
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
    /// The land of the battle being played (its map, size and code), to
    /// play it again or share it.
    playing_on: Option<String>,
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
            skirmish_seed: 0,
            host_password: String::new(),
            address: String::new(),
            join_password: String::new(),
            selected_game: None,
            message: None,
            copied: None,
            in_match: false,
            playing_on: None,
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
        menu.draw_new_land();
        if welcome {
            menu.save_settings();
        }
        menu
    }

    /// Start the Host a game card and the Skirmish screen on this map seed
    /// (`grubcraft --seed`).
    pub fn set_map_seed(&mut self, seed: u64) {
        self.host.map_seed = seed;
        self.skirmish_seed = seed;
    }

    /// New land for the next match hosted and the next skirmish.
    fn draw_new_land(&mut self) {
        self.set_map_seed(fresh_map_seed());
    }

    /// A battle under `settings` has begun: its land is used up, so
    /// whichever of the Host card and the Skirmish screen it came from has
    /// new land next (a map code waiting on the other stays), and the menu
    /// over the match tells its land.
    pub fn battle_began(&mut self, settings: &LobbySettings) {
        for seed in [&mut self.host.map_seed, &mut self.skirmish_seed] {
            if *seed == settings.map_seed {
                *seed = fresh_map_seed();
            }
        }
        let made = settings.made_conquest_map() || settings.mode == GameMode::FieldBattle;
        self.playing_on = made.then(|| {
            format!(
                "{}, {} size, map code {}",
                settings.map_name(),
                settings.map_size.name(),
                map_code(settings.map_seed)
            )
        });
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
        self.playing_on = None;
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
}

#[cfg(test)]
mod tests;
