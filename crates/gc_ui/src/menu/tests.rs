use super::*;
use gc_data::army;

use crate::draw::{DrawList, SOLID, text_width};
use crate::lobby::{
    AI_LEVELS, Budget, DEFAULT_MAP, DEFAULT_MAP_SEED, DiscoveredGame, LobbyState, MAPS,
    MAX_PLAYERS, MatchStart, NetError, NetEvent, Profile, SiegeClock, SlotEdit, SlotKind,
    TimeOfDay, Victory,
};
use crate::menu::lobby_page::{FACTION_W, LEAST_ROW, TEAM_W, lobby_sizes, team_names};
use crate::remember::HostMemory;
use crate::ui::UiInput;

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
        h.menu.set_map_seed(DEFAULT_MAP_SEED);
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
fn every_new_match_is_on_new_land() {
    let mut h = Harness::new();
    h.menu = Menu::new(LocalNetwork::new(), Settings::default(), None, "0.1.0");
    h.frame(UiInput::default());
    h.click("Skirmish");
    let seed = |h: &mut Harness| match action_of_click(h, "Start") {
        MenuAction::StartMatch(start) => start.settings.map_seed,
        other => panic!("{other:?}"),
    };
    let first = seed(&mut h);
    assert_ne!(first, DEFAULT_MAP_SEED);
    // Still the land on show until the match has begun.
    assert_eq!(seed(&mut h), first);
    assert!(h.has(&map_code(first)));
    h.click("New map");
    let second = seed(&mut h);
    assert_ne!(second, first);
    h.menu.host.map_seed = 5;
    let MenuAction::StartMatch(start) = action_of_click(&mut h, "Start") else {
        panic!("a skirmish starts");
    };
    h.menu.set_in_match(true);
    h.menu.battle_began(&start.settings);
    h.frame(UiInput::default());
    assert_ne!(seed(&mut h), second);
    assert_eq!(h.menu.host.map_seed, 5, "a code typed in for hosting waits");
    h.menu.host.map_seed = fresh_map_seed();
    // Hosting: neither the last lobby's land nor the default one, whether
    // the game was started again or not.
    h.click("Back");
    assert!(h.has(&map_code(second)), "the land being played is told");
    h.menu.set_in_match(false);
    h.frame(UiInput::default());
    h.click("Play with friends");
    h.click_last("Host");
    let hosted = lobby_seed(&h);
    let hosting = h.menu.net.lobby().unwrap().settings.clone();
    let again = Menu::new(LocalNetwork::new(), h.menu.settings.clone(), None, "0.1.0");
    assert_ne!(again.host.map_seed, hosted);
    h.click("Leave");
    assert_eq!(h.menu.host.map_seed, hosted, "a lobby left keeps its code");
    h.menu.battle_began(&hosting);
    assert_ne!(h.menu.host.map_seed, hosted);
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
    // A launch later, from the saved settings: all but the land.
    let mut again = Menu::new(LocalNetwork::new(), h.menu.settings.clone(), None, "0.1.0");
    again.set_map_seed(memory.rules.map_seed);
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
    h.key(|i| i.key = Some(Some("KeyK")));
    assert_eq!(h.menu.settings().keys.key(Action::Slot1), "KeyK");
    // A used one names the other action and waits for Swap.
    h.click("Move");
    h.key(|i| i.key = Some(Some("KeyT")));
    assert!(h.has("T is already Attack."));
    assert_eq!(h.menu.settings().keys.key(Action::Slot1), "KeyK");
    h.click_last("Swap");
    let keys_now = &h.menu.settings().keys;
    assert_eq!(keys_now.key(Action::Slot1), "KeyT");
    assert_eq!(keys_now.key(Action::Slot2), "KeyK");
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
            "Tailscale code K7QD-M2XA (100.101.7.3) - Wi-Fi code 9ABC-DEF0 (192.168.1.20)".into(),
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
    let seed = DEFAULT_MAP_SEED;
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
    assert_eq!(lobby_seed(&h), DEFAULT_MAP_SEED);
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
    assert_eq!(lobby_seed(&h), DEFAULT_MAP_SEED);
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
    let seed = DEFAULT_MAP_SEED;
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
    h.menu.set_map_seed(12345);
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
    for (screen, mode) in crate::text_check::screens()
        .into_iter()
        .flat_map(|s| [GameMode::FieldBattle, GameMode::Conquest, GameMode::Siege].map(|m| (s, m)))
    {
        let mut h = Harness::new();
        h.menu.settings.player_name = "Marshal Ana of t".into();
        h.menu.set_graphics_status(crate::settings::GraphicsStatus {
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
    for (screen, mode) in crate::text_check::screens()
        .into_iter()
        .flat_map(|s| [GameMode::FieldBattle, GameMode::Conquest, GameMode::Siege].map(|m| (s, m)))
    {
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
