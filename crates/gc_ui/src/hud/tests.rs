use super::*;
use crate::alerts::{Alert, AlertData, AlertKind};
use crate::conquest::{
    QUEUE_SLOT_MAX_W, QueueItem, STRUCT_CARD_W, StructurePanel, TipLine, TipsCard, TopBar,
};
use crate::draw::{LIVE_PICTURE, MapPicture, SOLID};
use crate::group_bar::GroupBar;
use crate::hero::HeroPanel;
use crate::hud::data::{
    Card, GridSlot, HandOverButton, MinimapData, Selection, SlotState, Stats, StatusStrip,
};
use crate::hud::minimap::MapRing;
use crate::hud::slots::{price_parts, slot_key_text};
use crate::hud::tips::{TIP_PAD, strength_text};
use crate::hud::tray::{
    CARD_GAP, SHAPE_CHIP_H, TRAY_SIDE, TRAY_TOP, card_rows, health_frac, shape_chip_rects,
};
use crate::icons::Icon;
use crate::match_kit::KitData;
use crate::orders::{Order, Orders, Wait};
use crate::placer::PlacePicker;
use crate::powers::PowerButton;
use crate::{keys, orders};

const SCREEN: (i32, i32) = (1280, 760);

fn terrain() -> MapPicture {
    MapPicture::plain([40, 90, 40, 255])
}

fn card(id: u32) -> Card {
    Card {
        id,
        name: "Spearmen".into(),
        color: [200, 60, 50],
        models: 40,
        max_models: 60,
        hp: (400, 600),
        morale: 80,
        never_routs: false,
        ..Card::default()
    }
}

/// The Conquest extras a test may add to a frame.
#[derive(Default)]
struct Extras<'a> {
    top: Option<TopBar>,
    structure: Option<StructurePanel<'a>>,
    large: Option<i32>,
    armed: bool,
    view: &'a [[f32; 2]],
    rings: &'a [MapRing],
    hero: Option<HeroPanel<'a>>,
    powers: &'a [PowerButton<'a>],
    picker: Option<PlacePicker<'a>>,
    tips: Option<TipsCard<'a>>,
    handover: Option<HandOverButton<'a>>,
    ransom: Option<HandOverButton<'a>>,
    recruit: Option<HandOverButton<'a>>,
    execute: Option<HandOverButton<'a>>,
    dismiss: Option<HandOverButton<'a>>,
    beacon: Option<HandOverButton<'a>>,
    selection: Option<Selection<'a>>,
    kit: KitData<'a>,
    alerts: &'a [Alert],
    groups: GroupBar<'a>,
    grid: Option<[GridSlot<'a>; GRID_SLOTS]>,
    help: Option<HelpScroll<'a>>,
    status: Option<StatusStrip<'a>>,
}

fn run(hud: &mut Hud, input: HudInput, cards: &[Card]) -> (Vec<HudEvent>, DrawList) {
    run_with(hud, input, cards, Extras::default())
}

fn run_with(
    hud: &mut Hud,
    input: HudInput,
    cards: &[Card],
    extras: Extras,
) -> (Vec<HudEvent>, DrawList) {
    run_on(SCREEN, hud, input, cards, extras)
}

fn run_on(
    screen: (i32, i32),
    hud: &mut Hud,
    input: HudInput,
    cards: &[Card],
    extras: Extras,
) -> (Vec<HudEvent>, DrawList) {
    let t = terrain();
    let grid = extras.grid.unwrap_or_else(|| {
        std::array::from_fn(|i| GridSlot {
            label: "Move",
            detail: "",
            state: match i {
                0 => SlotState::Ready,
                2 => SlotState::Blocked,
                _ => SlotState::Off,
            },
            ..GridSlot::default()
        })
    });
    let data = HudData {
        grid: &grid,
        status: extras.status.unwrap_or_default(),
        selection: extras.selection,
        help: extras.help,
        minimap: MinimapData {
            map_tiles: 256.0,
            picture: &t,
            view: extras.view,
            rings: extras.rings,
            large: extras.large,
            armed: extras.armed,
        },
        cards,
        tray_title: "Selected",
        deployment: None,
        alerts: AlertData {
            alerts: extras.alerts,
            idle_workers: None,
            news: &[],
        },
        groups: extras.groups,
        kit: extras.kit,
        hero: extras.hero,
        top: extras.top,
        structure: extras.structure,
        powers: extras.powers,
        picker: extras.picker,
        tips: extras.tips,
        handover: extras.handover,
        ransom: extras.ransom,
        recruit: extras.recruit,
        execute: extras.execute,
        dismiss: extras.dismiss,
        beacon: extras.beacon,
    };
    let mut draw = DrawList::default();
    let mut events = Vec::new();
    hud.frame(&mut draw, screen, input, &data, &mut events);
    (events, draw)
}

fn vote_extras() -> Extras<'static> {
    Extras {
        kit: KitData {
            vote: Some(crate::match_kit::VoteBanner {
                by: "Ana",
                yes: 1,
                needed: 2,
                secs: 23,
                voted: false,
            }),
            ..KitData::default()
        },
        ..Extras::default()
    }
}

#[test]
fn the_surrender_vote_buttons_send_their_answers_and_keep_the_click() {
    let field = HudLayout::new(SCREEN).field;
    let (panel, yes, no) = crate::match_kit::vote_rects(field);
    for (button, answer) in [(yes, true), (no, false)] {
        let mut hud = Hud::default();
        let at = (button.x + 5, button.y + 5);
        let press = HudInput {
            mouse: at,
            left_pressed: true,
            ..HudInput::default()
        };
        run_with(&mut hud, press, &[], vote_extras());
        let release = HudInput {
            mouse: at,
            left_released: true,
            ..HudInput::default()
        };
        let (events, _) = run_with(&mut hud, release, &[], vote_extras());
        assert_eq!(events, vec![HudEvent::SurrenderVote(answer)]);
    }
    // The banner takes the mouse from the battlefield; elsewhere it is the world's.
    let mut hud = Hud::default();
    run_with(&mut hud, HudInput::default(), &[], vote_extras());
    assert!(hud.wants(SCREEN, (panel.x + 4, panel.y + 4)));
    assert!(!hud.wants(SCREEN, (panel.x + 4, panel.bottom() + 100)));
}

#[test]
fn the_vote_buttons_have_tooltips_after_the_delay_and_no_empty_key_brackets() {
    let field = HudLayout::new(SCREEN).field;
    let (_, yes, _) = crate::match_kit::vote_rects(field);
    let mut hud = Hud::default();
    let at = HudInput {
        mouse: (yes.x + 5, yes.y + 5),
        ..HudInput::default()
    };
    run_with(&mut hud, at, &[], vote_extras());
    assert!(hud.tooltip_rect().is_none(), "not at once");
    let later = HudInput {
        now_ms: TOOLTIP_DELAY_MS + 10,
        ..at
    };
    let (_, d) = run_with(&mut hud, later, &[], vote_extras());
    let tip = hud.tooltip_rect().expect("shown after the delay");
    assert!(tip.right() <= SCREEN.0 && tip.bottom() <= SCREEN.1);
    // The card's title row has the name and no "[]".
    let title: String = d
        .quads
        .iter()
        .filter(|q| {
            q.glyph != crate::draw::SOLID
                && i32::from(q.pos[1]) < tip.y + TIP_PAD + 4
                && tip.contains(i32::from(q.pos[0]), i32::from(q.pos[1]))
        })
        .filter_map(crate::draw::Quad::ch)
        .collect();
    // (The bold name is drawn twice.)
    assert_eq!(title, "VoteyesVoteyes");
}

#[test]
fn a_ping_off_screen_gets_an_edge_badge_that_reports_its_id() {
    let l = HudLayout::new(SCREEN);
    let alerts = [Alert {
        id: 1 << 20,
        kind: AlertKind::Ping,
        at: [-600.0, l.field.y as f32 + 200.0],
        fresh: true,
    }];
    let extras = || Extras {
        alerts: &alerts,
        ..Extras::default()
    };
    let (_, d) = run_with(&mut Hud::default(), HudInput::default(), &[], extras());
    let badge = d.quads.iter().find(|q| q.ch() == Some('P'));
    let badge = badge.expect("a P badge on the left edge");
    assert!(i32::from(badge.pos[0]) < 40);
    let mid = (i32::from(badge.pos[0]) + 3, i32::from(badge.pos[1]) + 3);
    let click = HudInput {
        mouse: mid,
        left_pressed: true,
        left_released: true,
        ..HudInput::default()
    };
    let (events, _) = run_with(&mut Hud::default(), click, &[], extras());
    assert_eq!(events, vec![HudEvent::Alert(1 << 20)]);
}

#[test]
fn the_beacon_button_shows_only_when_a_beacon_may_be_lit_and_sends_its_event() {
    let click = |at: (i32, i32)| HudInput {
        mouse: at,
        left_pressed: true,
        left_released: true,
        ..HudInput::default()
    };
    let may = || Extras {
        beacon: Some(HandOverButton {
            label: "Light the beacon",
            tip: "Light the beacon you hold.",
            lit: true,
        }),
        ..Extras::default()
    };
    let mut hud = Hud::default();
    run_with(&mut hud, HudInput::default(), &[], may());
    let chip = hud.orders_chip.expect("behind its chip");
    let (events, _) = run_with(&mut hud, click((chip.x + 4, chip.y + 4)), &[], may());
    assert!(events.is_empty(), "the chip only opens");
    let at = (chip.right() - 20, TOP_BAR_HEIGHT + 2 + 20);
    assert!(hud.wants(SCREEN, at));
    let (events, _) = run_with(&mut hud, click(at), &[], may());
    assert_eq!(events, vec![HudEvent::LightBeacon]);
    // A click elsewhere puts the panel away, and none is left without one.
    run_with(&mut hud, click((10, 300)), &[], may());
    assert!(!hud.close_orders());
    run_with(&mut hud, HudInput::default(), &[], Extras::default());
    assert_eq!(hud.orders_chip, None);
}

#[test]
fn the_hand_over_button_shows_only_with_allies_and_sends_its_event() {
    // It sits where Place would, left of the Guide button.
    let click = HudInput {
        mouse: (SCREEN.0 - 260 + 10, 12),
        left_pressed: true,
        left_released: true,
        ..HudInput::default()
    };
    let with_ally = Extras {
        handover: Some(HandOverButton {
            label: "Hand over",
            tip: "Give your army to an ally.",
            lit: false,
        }),
        ..Extras::default()
    };
    let (events, _) = run_with(&mut Hud::default(), click, &[], with_ally);
    assert_eq!(events, vec![HudEvent::HandOver]);
    let (events, _) = run_with(&mut Hud::default(), click, &[], Extras::default());
    assert!(events.is_empty());
}

#[test]
fn the_place_button_shows_only_in_the_sandbox_and_opens_the_panel() {
    let place = (SCREEN.0 - 260 + 10, 12);
    let click = HudInput {
        mouse: place,
        left_pressed: true,
        left_released: true,
        ..HudInput::default()
    };
    let sandbox = Extras {
        picker: Some(PlacePicker::default()),
        ..Extras::default()
    };
    let (events, _) = run_with(&mut Hud::default(), click, &[], sandbox);
    assert_eq!(events, vec![HudEvent::TogglePlacer]);
    let (events, _) = run(&mut Hud::default(), click, &[]);
    assert!(events.is_empty(), "no picker, no button");
}

#[test]
fn an_open_place_panel_keeps_the_mouse_and_a_row_click_reaches_the_game() {
    use crate::placer::{PlaceRow, panel_rect};
    let rows = [PlaceRow {
        name: "Yari Ashigaru",
        ..PlaceRow::default()
    }; 2];
    let picker = PlacePicker {
        open: true,
        rows: &rows,
        ..PlacePicker::default()
    };
    let field = HudLayout::new(SCREEN).field;
    let panel = panel_rect(field, &picker).unwrap();
    let mut hud = Hud::default();
    let extras = || Extras {
        picker: Some(picker),
        ..Extras::default()
    };
    let at = |x, y| HudInput {
        mouse: (x, y),
        ..HudInput::default()
    };
    run_with(&mut hud, at(panel.x + 20, panel.y + 20), &[], extras());
    assert!(hud.wants(SCREEN, (panel.x + 20, panel.y + 20)));
    let row = (panel.x + 60, panel.y + 14 + 26 + 34 + 20);
    let click = HudInput {
        mouse: row,
        left_pressed: true,
        left_released: true,
        ..HudInput::default()
    };
    let (events, _) = run_with(&mut Hud::default(), click, &[], extras());
    assert_eq!(events, vec![HudEvent::PlaceUnit(0)]);
}

#[test]
fn the_ready_button_ends_your_deployment() {
    let l = HudLayout::new(SCREEN);
    let button = (l.grid.x + l.grid.w / 2, l.grid.bottom() - 20);
    let t = terrain();
    let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
    let frame = |ready, input| {
        let data = HudData {
            grid: &grid,
            status: StatusStrip::default(),
            selection: None,
            help: None,
            minimap: MinimapData {
                map_tiles: 256.0,
                picture: &t,
                view: &[],
                rings: &[],
                large: None,
                armed: false,
            },
            cards: &[],
            tray_title: "",
            deployment: Some(DeployStatus {
                seconds_left: 87,
                ready,
            }),
            alerts: AlertData::default(),
            groups: GroupBar::default(),
            kit: KitData::default(),
            hero: None,
            top: None,
            structure: None,
            powers: &[],
            picker: None,
            tips: None,
            handover: None,
            ransom: None,
            recruit: None,
            execute: None,
            dismiss: None,
            beacon: None,
        };
        let (mut draw, mut events) = (DrawList::default(), Vec::new());
        Hud::default().frame(&mut draw, SCREEN, input, &data, &mut events);
        events
    };
    let click = HudInput {
        mouse: button,
        left_pressed: true,
        left_released: true,
        ..HudInput::default()
    };
    assert_eq!(frame(false, click), vec![HudEvent::Ready]);
    assert!(frame(true, click).is_empty(), "already ready");
    assert!(Hud::default().wants(SCREEN, button));
}

#[test]
fn hud_buttons_fire_on_release_over_the_same_button() {
    let l = HudLayout::new(SCREEN);
    let ready = (l.grid.x + l.grid.w / 2, l.grid.bottom() - 20);
    let t = terrain();
    let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
    let mut hud = Hud::default();
    let mut frame = |input| {
        let data = HudData {
            grid: &grid,
            status: StatusStrip::default(),
            selection: None,
            help: None,
            minimap: MinimapData {
                map_tiles: 256.0,
                picture: &t,
                view: &[],
                rings: &[],
                large: None,
                armed: false,
            },
            cards: &[],
            tray_title: "",
            deployment: Some(DeployStatus {
                seconds_left: 87,
                ready: false,
            }),
            alerts: AlertData::default(),
            groups: GroupBar::default(),
            kit: KitData::default(),
            hero: None,
            top: None,
            structure: None,
            powers: &[],
            picker: None,
            tips: None,
            handover: None,
            ransom: None,
            recruit: None,
            execute: None,
            dismiss: None,
            beacon: None,
        };
        let (mut draw, mut events) = (DrawList::default(), Vec::new());
        hud.frame(&mut draw, SCREEN, input, &data, &mut events);
        events
    };
    let at = |mouse, left_pressed, left_released| HudInput {
        mouse,
        left_pressed,
        left_released,
        ..HudInput::default()
    };
    assert!(frame(at(ready, true, false)).is_empty(), "not on press");
    assert!(frame(at(ready, false, false)).is_empty(), "nor while held");
    assert_eq!(frame(at(ready, false, true)), vec![HudEvent::Ready]);
    // Pressed on Ready, released elsewhere: no click, and the next
    // release over Ready is not one either.
    frame(at(ready, true, false));
    assert!(frame(at((5, 5), false, true)).is_empty());
    assert!(frame(at(ready, false, true)).is_empty());
    // Pressed elsewhere, released over Ready.
    frame(at((5, 5), true, false));
    assert!(frame(at(ready, false, true)).is_empty());
}

#[test]
fn a_grid_button_fires_on_release_not_press() {
    let mut hud = Hud::default();
    let l = HudLayout::new(SCREEN);
    let spot = (l.grid.x + 6, l.grid.y + 6);
    let at = |left_pressed, left_released| HudInput {
        mouse: spot,
        left_pressed,
        left_released,
        ..HudInput::default()
    };
    let (ev, _) = run(&mut hud, at(true, false), &[]);
    assert!(ev.is_empty());
    let (ev, _) = run(&mut hud, at(false, true), &[]);
    assert_eq!(ev, vec![HudEvent::Command(0)]);
}

#[test]
fn the_hero_panel_takes_the_mouse_from_the_battlefield() {
    let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
    let t = terrain();
    let hero = HeroPanel {
        name: "The Daimyo",
        role: "Commander",
        color: [200, 60, 50],
        level: 1,
        hp: 10,
        max_hp: 10,
        xp: 0.0,
        abilities: Default::default(),
        items: [None; 3],
        revive_secs: None,
        view: false,
    };
    let data = HudData {
        grid: &grid,
        status: StatusStrip::default(),
        selection: None,
        help: None,
        hero: Some(hero),
        minimap: MinimapData {
            map_tiles: 256.0,
            picture: &t,
            view: &[],
            rings: &[],
            large: None,
            armed: false,
        },
        cards: &[],
        tray_title: "",
        deployment: None,
        alerts: AlertData::default(),
        groups: GroupBar::default(),
        kit: KitData::default(),
        top: None,
        structure: None,
        powers: &[],
        picker: None,
        tips: None,
        handover: None,
        ransom: None,
        recruit: None,
        execute: None,
        dismiss: None,
        beacon: None,
    };
    let l = HudLayout::new(SCREEN);
    let over_panel = (30, l.bar.y - 40);
    let mut hud = Hud::default();
    assert!(!hud.wants(SCREEN, over_panel), "no panel drawn yet");
    let (mut draw, mut events) = (DrawList::default(), Vec::new());
    hud.frame(&mut draw, SCREEN, HudInput::default(), &data, &mut events);
    assert!(hud.wants(SCREEN, over_panel));
    assert!(
        !hud.wants(SCREEN, (600, l.bar.y - 40)),
        "the field beside it"
    );
}

#[test]
fn layout_pieces_do_not_overlap_and_stay_on_screen() {
    for screen in [(1280, 760), (1920, 1080), (1024, 600)] {
        let l = HudLayout::new(screen);
        for r in [l.minimap, l.tray, l.grid] {
            assert!(r.x >= 0 && r.bottom() <= screen.1 && r.right() <= screen.0);
            // A tall window's minimap stands up out of the bar.
            assert!(l.bar.contains(r.x, r.y) || (r == l.minimap && screen.1 >= 900));
        }
        assert!(l.minimap.right() <= l.tray.x);
        assert!(l.tray.right() <= l.grid.x);
    }
}

#[test]
fn minimap_click_jumps_to_that_spot() {
    let mut hud = Hud::default();
    let l = HudLayout::new(SCREEN);
    let mid = (l.minimap.x + l.minimap.w / 2, l.minimap.y + l.minimap.h / 2);
    let (ev, _) = run(
        &mut hud,
        HudInput {
            mouse: mid,
            left_pressed: true,
            ..HudInput::default()
        },
        &[],
    );
    let [x, z] = match ev[0] {
        HudEvent::Jump(p) => p,
        e => panic!("{e:?}"),
    };
    assert!((x - 128.0).abs() < 2.0 && (z - 128.0).abs() < 2.0);
    assert!(hud.wants(SCREEN, (0, 0)));
}

#[test]
fn dragging_follows_the_mouse_off_the_minimap_until_release() {
    let mut hud = Hud::default();
    let l = HudLayout::new(SCREEN);
    let at = |mouse| HudInput {
        mouse,
        ..HudInput::default()
    };
    run(
        &mut hud,
        HudInput {
            left_pressed: true,
            ..at((l.minimap.x + 4, l.minimap.y + 4))
        },
        &[],
    );
    // Far above the bar: the jump is clamped to the map's edge.
    let (ev, _) = run(&mut hud, at((l.minimap.x + 4, 0)), &[]);
    assert_eq!(
        ev,
        vec![HudEvent::Jump([256.0 * 4.0 / l.minimap.w as f32, 0.0])]
    );
    let field = (0, TOP_BAR_HEIGHT + 20);
    assert!(hud.wants(SCREEN, field));
    run(
        &mut hud,
        HudInput {
            left_released: true,
            ..at(field)
        },
        &[],
    );
    assert!(!hud.wants(SCREEN, field));
}

#[test]
fn right_click_on_the_minimap_orders() {
    let mut hud = Hud::default();
    let l = HudLayout::new(SCREEN);
    let (ev, _) = run(
        &mut hud,
        HudInput {
            mouse: (l.minimap.x + 1, l.minimap.y + 1),
            right_pressed: true,
            ..HudInput::default()
        },
        &[],
    );
    assert!(matches!(ev[..], [HudEvent::Order(_)]));
}

#[test]
fn clicks_outside_the_bar_are_the_worlds() {
    let hud = Hud::default();
    assert!(hud.wants(SCREEN, (10, SCREEN.1 - 5)));
    assert!(!hud.wants(SCREEN, (10, 10)));
}

#[test]
fn clicking_a_card_selects_and_double_click_centres() {
    let mut hud = Hud::default();
    let l = HudLayout::new(SCREEN);
    let cards = [card(7), card(9)];
    let click = |ms, shift| HudInput {
        mouse: (l.tray.x + 20, l.tray.y + 40),
        left_pressed: true,
        left_released: true,
        shift,
        now_ms: ms,
        ..HudInput::default()
    };
    let (ev, _) = run(&mut hud, click(1000, false), &cards);
    assert_eq!(ev, vec![HudEvent::Select { id: 7, add: false }]);
    let (ev, _) = run(&mut hud, click(1200, true), &cards);
    assert_eq!(ev, vec![HudEvent::Centre(7)]);
    // Too slow to be a double-click.
    let (ev, _) = run(&mut hud, click(2000, false), &cards);
    assert_eq!(ev.len(), 1);
}

#[test]
fn a_crowd_of_cards_shrinks_then_shows_a_count() {
    let two = card_rows(600, 120, 2).unwrap();
    assert!(!two.small && two.shown == 2);
    let army = card_rows(520, 120, 40).unwrap();
    assert!(army.small && army.cols * 2 == army.shown && army.shown < 40);
    assert!(army.cols as i32 * (army.w + CARD_GAP) - CARD_GAP <= 520);
    assert_eq!(card_rows(10, 120, 5), None);
}

/// Everything drawn as text, a space where the glyphs leave a gap.
fn words(d: &DrawList) -> String {
    let mut s = String::new();
    let mut last: Option<(u16, u16)> = None;
    for q in d.quads.iter().filter(|q| q.glyph != SOLID) {
        let Some(ch) = q.ch() else {
            continue;
        };
        if let Some((end, y)) = last
            && (q.pos[1] != y || q.pos[0] > end + 1)
        {
            s.push(' ');
        }
        s.push(ch);
        last = Some((q.pos[0] + q.size[0], q.pos[1]));
    }
    s
}

fn lone() -> Selection<'static> {
    Selection {
        name: "Grub Spearmen",
        regiments: 1,
        models: 40,
        max_models: 40,
        stats: Some(Stats {
            attack: 30,
            defence: 45,
            defence_more: 10,
            speed: 35,
            ..Stats::default()
        }),
        ..Selection::default()
    }
}

#[test]
fn the_islands_fit_side_by_side_and_the_gaps_are_the_worlds() {
    for screen in [(1280, 720), (1920, 1080)] {
        let layout = HudLayout::new(screen);
        for (n, selected) in [(0, false), (1, true), (7, true), (40, true)] {
            let cards: Vec<Card> = (0..n).map(card).collect();
            let extras = Extras {
                selection: selected.then(lone),
                ..Extras::default()
            };
            let mut hud = Hud::default();
            let (_, d) = run_on(screen, &mut hud, HudInput::default(), &cards, extras);
            let islands = hud.islands().to_vec();
            assert_eq!(
                islands.len(),
                2 + usize::from(selected),
                "{n} on {screen:?}"
            );
            for (i, a) in islands.iter().enumerate() {
                for b in &islands[i + 1..] {
                    assert_eq!(a.intersect(*b), None, "{n} on {screen:?}");
                }
                assert!(a.x >= 0 && a.right() <= screen.0);
            }
            let foot = screen.1 - 4;
            let free = layout.grid_island.x - 4;
            if let Some(tray) = islands.get(2) {
                assert!(tray.right() <= layout.tray.right());
                if n <= 1 {
                    assert!(tray.right() < free, "no wider than its content");
                    assert!(!hud.wants(screen, (free, foot)), "a gap is the world's");
                }
                assert!(hud.wants(screen, (tray.x + 4, foot)));
            } else {
                let middle = (screen.0 / 2, foot);
                assert!(!hud.wants(screen, middle), "nothing selected, no tray");
                assert!(d.quads.iter().all(|q| {
                    let x = i32::from(q.pos[0]);
                    q.is_soft()
                        || i32::from(q.pos[1]) < layout.bar.y - 40
                        || x < layout.map_island.right() + 8
                        || x >= layout.grid_island.x - 8
                }));
            }
            if n == 40 {
                assert!(words(&d).contains('+'), "the rest are counted");
            }
        }
    }
}

fn all_chips() -> Extras<'static> {
    let chip = |label| {
        Some(HandOverButton {
            label,
            tip: "",
            lit: true,
        })
    };
    Extras {
        handover: chip("With Green"),
        ransom: chip("Ransom (120 Grub)"),
        recruit: chip("Recruit 12"),
        execute: chip("Execute 12"),
        dismiss: chip("Dismiss"),
        beacon: chip("Light the beacon"),
        top: Some(TopBar {
            grub: 24_500,
            marrow: 1_250,
            supply_used: 180,
            supply_cap: 200,
            upkeep_percent: 70,
            tithe: Some(250),
            walled: true,
            ..TopBar::default()
        }),
        ..Extras::default()
    }
}

#[test]
fn the_economy_fits_at_1280_whatever_the_faction_the_name_and_the_chips() {
    let base = all_chips().top.unwrap();
    let none = TopBar {
        tithe: None,
        ..base
    };
    let meters = [
        base,
        TopBar {
            honor: Some(100),
            ..none
        },
        TopBar {
            larvae: 12,
            larva_room: 24,
            ..none
        },
        TopBar {
            resonance: 100,
            chords: 12,
            ..none
        },
    ];
    for top in meters {
        for net in [None, Some(("out of sync", theme::BAD_INK))] {
            let extras = Extras {
                top: Some(top),
                status: Some(StatusStrip {
                    mode: "Conquest",
                    side: "Wilhelmina the Unready (Player)",
                    speed: "1.5x",
                    clock_secs: Some(35_999),
                    sky: "Fog: sight 40%, mud by the water",
                    season: "Autumn: harvest",
                    net,
                    ..StatusStrip::default()
                }),
                ..all_chips()
            };
            let mut hud = Hud::default();
            let (_, d) = run_on((1280, 720), &mut hud, HudInput::default(), &[], extras);
            let text = words(&d);
            // The last item there is, so all before it too.
            assert!(text.contains("70%"), "{top:?}: {text}");
        }
    }
}

#[test]
fn a_group_tab_stays_under_the_mouse_when_its_click_brings_the_tray() {
    let tabs = [group_bar::GroupTab {
        key: 1,
        icon: Icon::Sword,
        picture: None,
        count: 7,
        buildings: false,
        health: 1.0,
        fighting: false,
        army: false,
        lit: false,
    }];
    for screen in [(1280, 720), (1920, 1080)] {
        let place = |selection| {
            let extras = Extras {
                selection,
                groups: GroupBar {
                    army_button: true,
                    tabs: &tabs,
                },
                ..Extras::default()
            };
            let mut hud = Hud::default();
            run_on(screen, &mut hud, HudInput::default(), &[card(0)], extras);
            (hud.islands().len(), hud.group_bar().expect("tabs"))
        };
        let mut none = Hud::default();
        let extras = Extras {
            groups: GroupBar {
                army_button: true,
                tabs: &tabs,
            },
            ..Extras::default()
        };
        run_on(screen, &mut none, HudInput::default(), &[], extras);
        assert_eq!(none.islands().len(), 2);
        assert_eq!((3, none.group_bar().unwrap()), place(Some(lone())));

        // A lone hero brings its panel too, which stands on the tabs.
        let extras = Extras {
            selection: Some(lone()),
            hero: Some(HeroPanel {
                name: "The Daimyo",
                role: "Commander",
                color: [200, 60, 50],
                level: 1,
                hp: 10,
                max_hp: 10,
                xp: 0.0,
                abilities: Default::default(),
                items: [None; 3],
                revive_secs: None,
                view: false,
            }),
            groups: GroupBar {
                army_button: true,
                tabs: &tabs,
            },
            ..Extras::default()
        };
        let mut hero = Hud::default();
        run_on(screen, &mut hero, HudInput::default(), &[card(0)], extras);
        let bar = hero.group_bar().unwrap();
        assert_eq!(none.group_bar().unwrap(), bar);
        let cell = hero::item_cell(HudLayout::new(screen).hero_foot().min(bar.y), 0);
        assert!(cell.bottom() < bar.y);
        assert!(
            hero.over.iter().any(|r| r.contains(cell.x, cell.y)),
            "the panel is there"
        );
    }
}

#[test]
fn the_prisoners_panel_keeps_its_clicks_from_what_is_under_it() {
    let screen = (960, 540);
    let powers = ["One", "Two", "Three", "Four"].map(|name| PowerButton {
        name,
        detail: "",
        state: SlotState::Ready,
    });
    let extras = || Extras {
        powers: &powers,
        ..all_chips()
    };
    let mut hud = Hud::default();
    run_on(screen, &mut hud, HudInput::default(), &[], extras());
    hud.orders_open = true;
    run_on(screen, &mut hud, HudInput::default(), &[], extras());
    let panel = hud.orders_panel.expect("open");
    let field = HudLayout::new(screen).field;
    let shared = (0..powers.len())
        .find_map(|i| powers::button_rect(field, i).intersect(panel))
        .expect("the panel hangs over a power");
    let mut fired = Vec::new();
    for y in shared.y..shared.bottom() {
        for (left_pressed, left_released) in [(true, false), (false, true)] {
            let input = HudInput {
                mouse: (shared.x + shared.w / 2, y),
                left_pressed,
                left_released,
                ..HudInput::default()
            };
            fired.extend(run_on(screen, &mut hud, input, &[], extras()).0);
        }
    }
    assert!(fired.contains(&HudEvent::Ransom), "{fired:?}");
    assert!(!fired.iter().any(|e| matches!(e, HudEvent::Power(_))));
    assert!(hud.orders_open);
}

#[test]
fn the_hero_view_button_stands_on_the_panel_and_says_so() {
    let screen = (1280, 720);
    let hero = |view| Extras {
        hero: Some(HeroPanel {
            view,
            name: "The Daimyo",
            role: "hero",
            color: [200, 60, 50],
            level: 3,
            hp: 212,
            max_hp: 340,
            xp: 0.4,
            abilities: Default::default(),
            items: [None; 3],
            revive_secs: None,
        }),
        ..Extras::default()
    };
    let foot = HudLayout::new(screen).hero_foot();
    let r = hero::view_button(foot).expect("there is room");
    assert!(hero::panel_top(foot, true) == r.y && hero::panel_top(foot, false) > r.bottom());
    let click = |hud: &mut Hud, view| {
        let mut fired = Vec::new();
        for (left_pressed, left_released) in [(true, false), (false, true)] {
            let input = HudInput {
                mouse: (r.x + 20, r.y + 10),
                left_pressed,
                left_released,
                ..HudInput::default()
            };
            fired.extend(run_on(screen, hud, input, &[], hero(view)).0);
        }
        fired
    };
    let mut hud = Hud::default();
    assert_eq!(click(&mut hud, true), vec![HudEvent::HeroView]);
    assert!(!click(&mut Hud::default(), false).contains(&HudEvent::HeroView));
}

#[test]
fn the_economy_is_whole_at_1280_with_every_chip_on() {
    let t = terrain();
    let grid = std::array::from_fn(|_| GridSlot::default());
    let extras = all_chips();
    let data = HudData {
        grid: &grid,
        status: StatusStrip {
            mode: "Conquest",
            side: "Red",
            speed: "1x",
            clock_secs: Some(3900),
            sky: "Fog: sight 40%, mud by the water",
            season: "Autumn: harvest",
            ..StatusStrip::default()
        },
        selection: None,
        help: None,
        minimap: MinimapData {
            map_tiles: 256.0,
            picture: &t,
            view: &[],
            rings: &[],
            large: None,
            armed: false,
        },
        cards: &[],
        tray_title: "",
        deployment: None,
        alerts: AlertData {
            alerts: &[],
            idle_workers: None,
            news: &[],
        },
        groups: GroupBar::default(),
        kit: KitData::default(),
        hero: None,
        top: extras.top,
        structure: None,
        powers: &[],
        picker: None,
        tips: None,
        handover: extras.handover,
        ransom: extras.ransom,
        recruit: extras.recruit,
        execute: extras.execute,
        dismiss: extras.dismiss,
        beacon: extras.beacon,
    };
    let mut hud = Hud::default();
    let mut d = DrawList::default();
    hud.frame(
        &mut d,
        (1280, 720),
        HudInput::default(),
        &data,
        &mut Vec::new(),
    );
    let text = words(&d);
    for want in ["24,500", "1,250", "180/200", "250/250", "Walled", "70%"] {
        assert!(text.contains(want), "{want} is missing from {text}");
    }
    // The prisoners' buttons come with their chip.
    assert!(!text.contains("Execute"));
    let chip = hud.orders_chip.expect("one chip");
    let at = (chip.x + 4, chip.y + 4);
    let mut events = Vec::new();
    for (left_pressed, left_released) in [(true, false), (false, true), (false, false)] {
        let input = HudInput {
            mouse: at,
            left_pressed,
            left_released,
            ..HudInput::default()
        };
        d.clear();
        hud.frame(&mut d, (1280, 720), input, &data, &mut events);
    }
    for want in ["Execute 12", "Recruit 12", "Ransom", "Light the beacon"] {
        assert!(words(&d).contains(want), "{want}");
    }
    assert!(hud.close_orders());
}

/// The Scroll, a full tray and grid, and a tooltip. The plates over
/// regiments take what these leave of the list.
#[test]
fn a_full_hud_with_the_scroll_open_leaves_room_for_plates() {
    let mut hud = Hud::default();
    let cards: Vec<Card> = (0..40).map(card).collect();
    let mut notes = vec!["A line of what the computer players are up to now".to_string(); 12];
    notes.push("Placing Yari Ashigaru for Red, 28 soldiers".into());
    let mut quads = 0;
    for now_ms in [0, 5000] {
        let extras = Extras {
            help: Some(HelpScroll {
                notes: &notes,
                sandbox_tools: true,
            }),
            grid: Some(std::array::from_fn(|_| GridSlot {
                label: "The Weeping Colossus",
                price: "300/100",
                state: SlotState::Blocked,
                icon: Icon::Sword,
                tip: "A long line about what this one does, and when it is worth it.",
                lock: Some(2),
                ..GridSlot::default()
            })),
            ..Extras::default()
        };
        let input = HudInput {
            mouse: {
                let r = HudLayout::new((1920, 1080)).grid;
                (r.x + 10, r.y + 10)
            },
            now_ms,
            ..HudInput::default()
        };
        quads = run_on((1920, 1080), &mut hud, input, &cards, extras)
            .1
            .quads
            .len();
    }
    assert!(quads < crate::draw::MAX_QUADS - 3500, "{quads}");
}

#[test]
fn a_full_hud_with_the_large_map_stays_far_under_the_quad_cap() {
    let mut hud = Hud::default();
    let cards: Vec<Card> = (0..40).map(card).collect();
    let rings: Vec<MapRing> = (0..24)
        .map(|i| MapRing {
            at: [(i * 9) as f32, 100.0],
            color: theme::MADDER,
            beat: 0.3,
        })
        .collect();
    let extras = Extras {
        large: Some(0),
        rings: &rings,
        view: &[[10.0, 10.0], [240.0, 20.0], [250.0, 230.0], [5.0, 240.0]],
        ..Extras::default()
    };
    let (_, draw) = run_on((1920, 1080), &mut hud, HudInput::default(), &cards, extras);
    assert_eq!(draw.dropped, 0);
    assert!(
        draw.quads.len() < crate::draw::MAX_QUADS / 2,
        "{}",
        draw.quads.len()
    );
    assert_eq!(
        draw.quads
            .iter()
            .filter(|q| q.glyph == LIVE_PICTURE)
            .count(),
        2
    );
}

#[test]
fn a_tall_window_has_a_larger_minimap_and_the_field_keeps_its_clicks() {
    assert_eq!(HudLayout::new((1280, 720)).minimap.w, BAR_HEIGHT - 16);
    let l = HudLayout::new((1920, 1080));
    assert_eq!((l.minimap.w, l.minimap.bottom()), (200, 1080 - 8));
    assert!(l.tray.x >= l.minimap.right() && l.minimap.y < l.bar.y);
    let big = l.big_map((1920, 1080), 0);
    assert_eq!(big.w, 648);
    assert_eq!(l.field.intersect(big), Some(big));
    // Clear of the power buttons, and inside the field without room.
    let small = HudLayout::new((1280, 720));
    let under = small.big_map((1280, 720), powers::ROW_BOTTOM);
    assert!(
        under.y - 5 >= small.field.y + powers::ROW_BOTTOM,
        "{under:?}"
    );
    assert_eq!(small.field.intersect(under), Some(under));
    let least = HudLayout::new((853, 480));
    let under = least.big_map((853, 480), powers::ROW_BOTTOM);
    assert_eq!(least.field.intersect(under), Some(under));
    assert!(under.y - 5 >= least.field.y + powers::ROW_BOTTOM);
    // Without room for a map of three quarters it covers what is there.
    assert_eq!(least.big_map((853, 480), 100), least.big_map((853, 480), 0));
    let mut hud = Hud::default();
    run_on(
        (1920, 1080),
        &mut hud,
        HudInput::default(),
        &[],
        Extras::default(),
    );
    assert!(hud.wants((1920, 1080), (20, l.minimap.y + 4)));
    assert!(!hud.wants((1920, 1080), (big.x + 4, big.y + 4)));
}

/// One frame of clicks at `mouse` with the large map open or not.
fn map_click(
    mouse: (i32, i32),
    right: bool,
    edit: fn(&mut HudInput),
    extras: Extras,
) -> Vec<HudEvent> {
    let mut input = HudInput {
        mouse,
        left_pressed: !right,
        right_pressed: right,
        ..HudInput::default()
    };
    edit(&mut input);
    run_with(&mut Hud::default(), input, &[], extras).0
}

#[test]
fn clicks_on_a_map_move_aim_order_and_ping() {
    let l = HudLayout::new(SCREEN);
    for large in [false, true] {
        let r = if large {
            l.big_map(SCREEN, 0)
        } else {
            l.minimap
        };
        let mid = (r.x + r.w / 2, r.y + r.h / 2);
        let with = |armed| Extras {
            large: large.then_some(0),
            armed,
            ..Extras::default()
        };
        let near = |p: [f32; 2]| (p[0] - 128.0).abs() < 3.0 && (p[1] - 128.0).abs() < 3.0;
        let ev = map_click(mid, false, |_| {}, with(false));
        assert!(matches!(ev[..], [HudEvent::Jump(p)] if near(p)), "{ev:?}");
        let ev = map_click(mid, false, |_| {}, with(true));
        assert!(matches!(ev[..], [HudEvent::MapAim(p)] if near(p)), "{ev:?}");
        let ev = map_click(mid, false, |i| i.alt = true, with(true));
        assert!(
            matches!(ev[..], [HudEvent::MapPing(p)] if near(p)),
            "{ev:?}"
        );
        // Right click orders (the game reads Shift and what is selected,
        // so a building's rally goes the same way), armed or not.
        for armed in [false, true] {
            let ev = map_click(mid, true, |i| i.shift = true, with(armed));
            assert!(matches!(ev[..], [HudEvent::Order(p)] if near(p)), "{ev:?}");
        }
    }
}

#[test]
fn a_click_on_the_large_map_reaches_nothing_under_it() {
    let lines = [TipLine {
        icon: Icon::Hammer,
        text: "One thing to do after another, at some length, to fill the card up.",
    }; 5];
    let click = |x: i32, y: i32, large: bool| {
        let tips = TipsCard {
            title: "Ember",
            lines: &lines,
            closable: true,
        };
        let extras = Extras {
            large: large.then_some(0),
            tips: Some(tips),
            ..Extras::default()
        };
        map_click((x, y), false, |i| i.left_released = true, extras)
    };
    let big = HudLayout::new(SCREEN).big_map(SCREEN, 0);
    // Where the tips card's close button lies under the map.
    let (x, y) = ((big.y..big.bottom()).step_by(4))
        .flat_map(|y| (big.x..big.right()).step_by(4).map(move |x| (x, y)))
        .find(|&(x, y)| click(x, y, false) == [HudEvent::ToggleTips])
        .expect("the card reaches under the map");
    let ev = click(x, y, true);
    assert!(matches!(ev[..], [HudEvent::Jump(_)]), "{ev:?}");
}

#[test]
fn the_corner_button_opens_and_closes_the_large_map_and_moves_nothing() {
    let l = HudLayout::new(SCREEN);
    for large in [false, true] {
        let r = if large {
            l.big_map(SCREEN, 0)
        } else {
            l.minimap
        };
        let b = map_button(r);
        let ev = map_click(
            (b.x + 4, b.y + 4),
            false,
            |i| i.left_released = true,
            Extras {
                large: large.then_some(0),
                ..Extras::default()
            },
        );
        assert_eq!(ev, vec![HudEvent::ToggleBigMap]);
    }
}

#[test]
fn only_a_ready_or_blocked_button_reports_a_click() {
    let mut hud = Hud::default();
    let l = HudLayout::new(SCREEN);
    let cell_w = (l.grid.w - 3 * GRID_GAP) / GRID_COLS as i32;
    let cell_h = (l.grid.h - 2 * GRID_GAP) / GRID_ROWS as i32;
    let at = |col: i32, row: i32| HudInput {
        mouse: (
            l.grid.x + 6 + col * (cell_w + GRID_GAP),
            l.grid.y + 6 + row * (cell_h + GRID_GAP),
        ),
        left_pressed: true,
        left_released: true,
        ..HudInput::default()
    };
    let (ev, _) = run(&mut hud, at(0, 0), &[]);
    assert_eq!(ev, vec![HudEvent::Command(0)]);
    // The next slot is off in this test, and clicks on it do nothing.
    let (ev, _) = run(&mut hud, at(1, 0), &[]);
    assert!(ev.is_empty());
    let (ev, _) = run(&mut hud, at(3, 2), &[]);
    assert!(ev.is_empty());
    // A blocked one looks off but still reports, so the game can say why.
    let (ev, _) = run(&mut hud, at(2, 0), &[]);
    assert_eq!(ev, vec![HudEvent::Command(2)]);
}

#[test]
fn a_blocked_button_says_what_is_short_and_an_off_one_without_a_name_is_bare() {
    let mut hud = Hud::default();
    let quads = |hud: &mut Hud, slot: GridSlot<'static>| {
        let extras = Extras {
            grid: Some(std::array::from_fn(|i| match i {
                0 => slot.clone(),
                _ => GridSlot::default(),
            })),
            ..Extras::default()
        };
        run_with(hud, HudInput::default(), &[], extras).1.quads
    };
    let slot = |state| GridSlot {
        label: "Farmstead",
        price: "150/20",
        state,
        ..GridSlot::default()
    };
    let ready = quads(&mut hud, slot(SlotState::Ready));
    let off = quads(&mut hud, slot(SlotState::Off));
    let blocked = quads(&mut hud, slot(SlotState::Blocked));
    let short = quads(
        &mut hud,
        GridSlot {
            short: [true, false],
            ..slot(SlotState::Blocked)
        },
    );
    let locked = quads(
        &mut hud,
        GridSlot {
            lock: Some(2),
            ..slot(SlotState::Blocked)
        },
    );
    for (a, b) in [(&ready, &off), (&blocked, &off), (&blocked, &ready)] {
        assert_ne!(a, b);
    }
    assert_ne!(blocked, short);
    assert_ne!(blocked, locked);
    // Only the Grub is short, so the Marrow keeps its colour.
    let inks = price_parts("150/20", [true, false], theme::INK, false);
    assert_eq!(
        inks,
        [
            ("150", theme::BAD_INK),
            ("/", theme::INK),
            ("20", theme::MARROW)
        ]
    );
    // A bare slot draws its faint edge and nothing else.
    let bare = quads(&mut hud, GridSlot::default());
    assert!(bare.len() < off.len());
}

/// Every name a slot can carry, from the rosters: buildings, troops and
/// heroes.
fn roster_names() -> Vec<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/rosters");
    let mut names = Vec::new();
    for file in std::fs::read_dir(dir).expect("rosters") {
        let text = std::fs::read_to_string(file.expect("a roster").path()).expect("text");
        // An entry of a list, not of something inside one.
        names.extend((text.lines()).filter_map(|l| {
            let l = (l.strip_prefix("            name: \""))
                .or_else(|| l.strip_prefix("                name: \""))?;
            Some(l.split_once('"')?.0.to_string())
        }));
    }
    assert!(names.len() > 100, "{}", names.len());
    names
}

#[test]
fn every_name_shows_whole_on_a_grid_button() {
    let cell = (GRID_WIDTH - 3 * GRID_GAP) / GRID_COLS as i32 - 8;
    for name in roster_names() {
        let lines = label_lines(&name, cell);
        assert!(lines.len() <= 2 && lines.iter().all(|l| text_width(l, 1) <= cell));
        let letters = |t: &str| t.replace([' ', '-'], "");
        // The upgrades with a longer name than this are called by their
        // tier on the grid, and a power has a wider button of its own.
        let elsewhere = ["Great ", "Braced ", "Stone-Footed ", "Debt ", "Banner of"];
        if !elsewhere.iter().any(|e| name.starts_with(e)) {
            assert_eq!(letters(&lines.concat()), letters(&name), "{lines:?}");
        }
    }
    for (name, want) in [
        ("Granary", vec!["Granary"]),
        ("Outpost Hall", vec!["Outpost", "Hall"]),
        ("Ember Workshop", vec!["Ember", "Workshop"]),
        ("Vault of Names", vec!["Vault of", "Names"]),
        ("Ember Rocket Cart", vec!["Ember", "Rocket Cart"]),
        ("The Queen-in-Waiting", vec!["The Queen-", "in-Waiting"]),
        ("Gravewardens", vec!["Grave-", "wardens"]),
    ] {
        assert_eq!(label_lines(name, cell), want);
    }
}

#[test]
fn a_name_with_no_room_keeps_its_main_word_and_never_ends_in_dots() {
    // A narrower button than the smallest window has.
    let cell = 55;
    for (name, want) in [
        ("Watchtower", vec!["Watch-", "tower"]),
        ("Ember Workshop", vec!["Work-", "shop"]),
        ("Sanctum of Echoes", vec!["Sanctum"]),
        ("The Undertaker", vec!["Under-", "taker"]),
    ] {
        assert_eq!(label_lines(name, cell), want);
    }
    for name in roster_names() {
        let lines = label_lines(&name, cell);
        assert!(lines.iter().all(|l| !l.ends_with("..")), "{lines:?}");
    }
}

#[test]
fn a_priced_button_has_key_price_and_name_apart() {
    for state in [SlotState::Ready, SlotState::Blocked, SlotState::Off] {
        let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot {
            label: "Ember Workshop",
            price: "1200/300",
            state,
            icon: Icon::Hammer,
            ..GridSlot::default()
        });
        let mut hud = Hud::default();
        let (mut d, layout) = (DrawList::default(), HudLayout::new(SCREEN));
        hud.grid(&mut d, &layout, HudInput::default(), &grid, &mut Vec::new());
        // The first cell's text, line by line.
        let r = layout.grid;
        let cell = Rect::new(r.x, r.y, (r.w - 9) / 4, (r.h - 8) / 3);
        let mut lines: Vec<(u16, String, i32)> = Vec::new();
        for q in &d.quads {
            let (x, y) = (i32::from(q.pos[0]), i32::from(q.pos[1]));
            let Some(ch) = q.ch().filter(|_| cell.contains(x, y)) else {
                continue;
            };
            let right = x + i32::from(q.size[0]);
            assert!(right <= cell.right() - 2 && y + 16 <= cell.bottom());
            match lines.iter_mut().find(|l| l.0 == q.pos[1]) {
                Some(l) => {
                    assert!(x >= l.2, "{ch} is over what is before it");
                    l.1.push(ch);
                    l.2 = right;
                }
                None => lines.push((q.pos[1], ch.to_string(), right)),
            }
        }
        let words: Vec<&str> = lines.iter().map(|l| l.1.as_str()).collect();
        assert_eq!(words, ["Q1200/300", "Ember", "Workshop"]);
    }
}

#[test]
fn text_on_a_greyed_button_is_readable() {
    // The contrast ratio of two colours, as web pages are held to: 4.5
    // for text, 3 for large text and pictures.
    let light = |c: Color| {
        let l = |v: u8| (f32::from(v) / 255.0).powf(2.2);
        0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2]) + 0.05
    };
    let (back, text) = slot_colors(SlotState::Blocked, false);
    let contrast = light(text) / light(back);
    assert!(contrast > 4.4, "{contrast}");
    assert_ne!(back, slot_colors(SlotState::Ready, false).0);
}

#[test]
fn with_nothing_selected_there_is_no_tray() {
    let mut hud = Hud::default();
    let (_, draw) = run(&mut hud, HudInput::default(), &[]);
    assert!(draw.quads.len() > 10);
    assert_eq!(hud.islands().len(), 2);
}

fn top_bar() -> TopBar {
    TopBar {
        grub_rate: 0,
        marrow_rate: 0,
        grub: 1240,
        marrow: 185,
        supply_used: 64,
        supply_cap: 90,
        upkeep_percent: 100,
        larvae: 0,
        larva_room: 0,
        resonance: 0,
        chords: 0,
        honor: None,
        tithe: None,
        walled: false,
        clock_secs: 14 * 60 + 32,
    }
}

/// How many glyphs of `colour` sit inside the top bar.
fn in_top_bar(draw: &DrawList, colour: Color) -> usize {
    draw.quads
        .iter()
        .filter(|q| i32::from(q.pos[1]) < TOP_BAR_HEIGHT && q.color == colour && q.glyph != SOLID)
        .count()
}

/// Values are drawn bold, which is the glyph twice.
fn bold(text: &str) -> usize {
    2 * text.len()
}

/// The top bar's ink text: labels in muted ink, values in ink.
fn text_quads(d: &DrawList) -> usize {
    in_top_bar(d, theme::INK) + in_top_bar(d, muted_ink())
}

fn with_top(top: TopBar) -> Extras<'static> {
    Extras {
        top: Some(top),
        ..Extras::default()
    }
}

#[test]
fn the_top_bar_is_always_there_but_the_economy_only_when_given() {
    let mouse = (400, 5);
    let mut hud = Hud::default();
    let (_, plain) = run(&mut hud, HudInput::default(), &[]);
    assert!(
        plain
            .quads
            .iter()
            .any(|q| q.pos == [0, 0] && q.size == [SCREEN.0 as u16, TOP_BAR_HEIGHT as u16])
    );
    assert!(hud.wants(SCREEN, mouse));
    assert!(hud.wants(SCREEN, (0, TOP_BAR_HEIGHT - 1)));
    assert!(!hud.wants(SCREEN, (400, TOP_BAR_HEIGHT + 4)), "the field");

    let (_, rich) = run_with(&mut hud, HudInput::default(), &[], with_top(top_bar()));
    assert!(
        text_quads(&rich) > text_quads(&plain),
        "Grub, Marrow, Supply"
    );
    assert!(hud.wants(SCREEN, mouse));
}

#[test]
fn supply_at_the_cap_turns_red() {
    let mut hud = Hud::default();
    let mut bar = |top| run_with(&mut hud, HudInput::default(), &[], with_top(top)).1;
    let roomy = bar(top_bar());
    assert_eq!(in_top_bar(&roomy, theme::BAD_INK), 0);
    let full = bar(TopBar {
        supply_used: 90,
        ..top_bar()
    });
    assert_eq!(in_top_bar(&full, theme::BAD_INK), bold("90/90"));
    let taxed = bar(TopBar {
        upkeep_percent: 80,
        ..top_bar()
    });
    assert_eq!(in_top_bar(&taxed, theme::BAD_INK), bold("80%"));
}

#[test]
fn larvae_show_in_the_top_bar_only_with_room_for_them() {
    let mut hud = Hud::default();
    let mut bar = |top| run_with(&mut hud, HudInput::default(), &[], with_top(top)).1;
    let plain = bar(top_bar());
    let brood = bar(TopBar {
        larvae: 2,
        larva_room: 6,
        ..top_bar()
    });
    assert_eq!(
        text_quads(&brood),
        text_quads(&plain) + "Larvae".len() + bold("2/6")
    );
    // None ready: the count turns red.
    let empty = bar(TopBar {
        larvae: 0,
        larva_room: 3,
        ..top_bar()
    });
    assert_eq!(in_top_bar(&empty, theme::BAD_INK), bold("0/3"));
    assert_eq!(in_top_bar(&plain, theme::BAD_INK), 0);
}

#[test]
fn resonance_shows_in_the_top_bar_only_with_a_chord_or_a_charge() {
    let mut hud = Hud::default();
    let mut bar = |top| run_with(&mut hud, HudInput::default(), &[], with_top(top)).1;
    let plain = bar(top_bar());
    let choir = bar(TopBar {
        resonance: 37,
        chords: 2,
        ..top_bar()
    });
    assert_eq!(
        text_quads(&choir),
        text_quads(&plain) + "Resonance".len() + bold("37/100") + "Chords".len() + bold("2")
    );
    // A charge left with no chord standing still shows, without a count.
    let spent = bar(TopBar {
        resonance: 5,
        ..top_bar()
    });
    assert_eq!(
        text_quads(&spent),
        text_quads(&plain) + "Resonance".len() + bold("5/100")
    );
    // A full meter turns green.
    let full = bar(TopBar {
        resonance: 100,
        chords: 1,
        ..top_bar()
    });
    assert_eq!(in_top_bar(&full, theme::GOOD_INK), bold("100/100"));
    assert_eq!(in_top_bar(&plain, theme::GOOD_INK), 0);
}

#[test]
fn honor_shows_in_the_top_bar_for_a_side_with_the_meter_even_at_zero() {
    let mut hud = Hud::default();
    let mut bar = |top| run_with(&mut hud, HudInput::default(), &[], with_top(top)).1;
    let plain = bar(top_bar());
    let clans = bar(TopBar {
        honor: Some(40),
        ..top_bar()
    });
    assert_eq!(
        text_quads(&clans),
        text_quads(&plain) + "Honor".len() + bold("40/100")
    );
    let empty = bar(TopBar {
        honor: Some(0),
        ..top_bar()
    });
    assert_eq!(
        text_quads(&empty),
        text_quads(&plain) + "Honor".len() + bold("0/100")
    );
    // A full meter turns green.
    let full = bar(TopBar {
        honor: Some(100),
        ..top_bar()
    });
    assert_eq!(in_top_bar(&full, theme::GOOD_INK), bold("100/100"));
    assert_eq!(in_top_bar(&clans, theme::GOOD_INK), 0);
}

#[test]
fn tithe_shows_in_the_top_bar_for_a_side_with_the_meter_even_at_zero() {
    let mut hud = Hud::default();
    let mut bar = |top| run_with(&mut hud, HudInput::default(), &[], with_top(top)).1;
    let plain = bar(top_bar());
    let concord = bar(TopBar {
        tithe: Some(40),
        ..top_bar()
    });
    assert_eq!(
        text_quads(&concord),
        text_quads(&plain) + "Tithe".len() + bold("40/250")
    );
    let empty = bar(TopBar {
        tithe: Some(0),
        ..top_bar()
    });
    assert_eq!(
        text_quads(&empty),
        text_quads(&plain) + "Tithe".len() + bold("0/250")
    );
    // A full meter turns green.
    let full = bar(TopBar {
        tithe: Some(250),
        ..top_bar()
    });
    assert_eq!(in_top_bar(&full, theme::GOOD_INK), bold("250/250"));
    assert_eq!(in_top_bar(&concord, theme::GOOD_INK), 0);
}

/// A frame with the mouse at `mouse` and the clock at `now_ms`.
fn hover(hud: &mut Hud, mouse: (i32, i32), now_ms: u64) -> DrawList {
    let input = HudInput {
        mouse,
        now_ms,
        ..HudInput::default()
    };
    run(hud, input, &[]).1
}

#[test]
fn a_hero_abilitys_tooltip_names_its_first_person_key() {
    assert_eq!(slot_key_text(4, Icon::Skill), "G or 1 in F6 view");
    assert_eq!(slot_key_text(5, Icon::Ultimate), "H or 2 in F6 view");
    assert_eq!(slot_key_text(4, Icon::Flag), "G");
    assert_eq!(slot_key_text(0, Icon::Skill), "Q");
    assert!(
        slot_key_text(5, Icon::Ultimate).len() <= 20,
        "a short key hint"
    );
}

#[test]
fn a_tooltip_waits_for_the_mouse_to_rest_then_names_the_button() {
    let mut hud = Hud::default();
    let l = HudLayout::new(SCREEN);
    // The Move button (slot 0), whose label is "Move".
    let spot = (l.grid.x + 10, l.grid.y + 10);
    hover(&mut hud, spot, 1_000);
    assert!(hud.tooltip_rect().is_none(), "not at once");
    hover(&mut hud, spot, 1_000 + TOOLTIP_DELAY_MS - 1);
    assert!(hud.tooltip_rect().is_none(), "not yet");
    let draw = hover(&mut hud, spot, 1_000 + TOOLTIP_DELAY_MS);
    let tip = hud.tooltip_rect().expect("shown after the delay");
    assert!(tip.x >= 0 && tip.y >= 0 && tip.right() <= SCREEN.0 && tip.bottom() <= SCREEN.1);
    assert!(
        !tip.contains(spot.0, spot.1) || tip.y < l.grid.y,
        "clear of the button"
    );
    // The key in brackets is drawn, in the tooltip's heading colour.
    assert!(
        draw.quads
            .windows(3)
            .any(|w| w[0].ch() == Some('[') && w[1].ch() == Some('Q') && w[2].ch() == Some(']'))
    );
    // Moving to another button starts the wait again.
    let other = (l.grid.x + l.grid.w - 10, l.grid.y + 10);
    hover(&mut hud, other, 5_000);
    assert!(hud.tooltip_rect().is_none());
    // Off the buttons: gone.
    hover(&mut hud, (400, 100), 6_000);
    hover(&mut hud, (400, 100), 9_000);
    assert!(hud.tooltip_rect().is_none());
}

#[test]
fn a_tooltip_waits_again_after_the_hud_was_away() {
    let mut hud = Hud::default();
    let l = HudLayout::new(SCREEN);
    let spot = (l.grid.x + 10, l.grid.y + 10);
    hover(&mut hud, spot, 1_000);
    // The HUD is not run for a while (a menu over it), and the mouse
    // is still on the same button when it comes back.
    hud.forget_hover();
    let back = 1_000 + 10 * TOOLTIP_DELAY_MS;
    hover(&mut hud, spot, back);
    assert!(hud.tooltip_rect().is_none(), "not at once");
    hover(&mut hud, spot, back + TOOLTIP_DELAY_MS);
    assert!(hud.tooltip_rect().is_some());
}

#[test]
fn a_hover_card_waits_again_after_the_hud_was_away() {
    let card = hover_of(7);
    let mut hud = Hud::default();
    let mut draw = DrawList::default();
    let mouse = (400, 100);
    hud.hover_card(&mut draw, SCREEN, mouse, 1_000, Some(&card));
    hud.forget_hover();
    let back = 1_000 + 10 * TOOLTIP_DELAY_MS;
    let card_at = |hud: &mut Hud, draw: &mut DrawList, now| {
        hud.hover_card(draw, SCREEN, mouse, now, Some(&card))
    };
    assert!(card_at(&mut hud, &mut draw, back).is_none(), "not at once");
    assert!(card_at(&mut hud, &mut draw, back + TOOLTIP_DELAY_MS).is_some());
}

#[test]
fn a_tooltip_at_a_screen_corner_stays_on_the_screen() {
    for screen in [(1280, 760), (640, 400), (1920, 1080)] {
        let l = HudLayout::new(screen);
        let t = terrain();
        let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot {
            label: "Fall back",
            tip: "Back out of the fight in good order, taking one parting blow.",
            state: SlotState::Ready,
            ..GridSlot::default()
        });
        let mut hud = Hud::default();
        for now in [0, TOOLTIP_DELAY_MS + 1] {
            let data = HudData {
                grid: &grid,
                status: StatusStrip::default(),
                selection: None,
                help: None,
                hero: None,
                minimap: MinimapData {
                    map_tiles: 256.0,
                    picture: &t,
                    view: &[],
                    rings: &[],
                    large: None,
                    armed: false,
                },
                cards: &[],
                tray_title: "",
                deployment: None,
                alerts: AlertData::default(),
                groups: GroupBar::default(),
                kit: KitData::default(),
                top: None,
                structure: None,
                powers: &[],
                picker: None,
                tips: None,
                handover: None,
                ransom: None,
                recruit: None,
                execute: None,
                dismiss: None,
                beacon: None,
            };
            let input = HudInput {
                // The last button, in the bar's bottom-right corner.
                mouse: (l.grid.right() - 4, l.grid.bottom() - 4),
                now_ms: now,
                ..HudInput::default()
            };
            let (mut draw, mut events) = (DrawList::default(), Vec::new());
            hud.frame(&mut draw, screen, input, &data, &mut events);
        }
        let tip = hud.tooltip_rect().expect("a tooltip");
        assert!(
            tip.x >= 0 && tip.y >= 0 && tip.right() <= screen.0 && tip.bottom() <= screen.1,
            "{tip:?} on {screen:?}"
        );
    }
}

#[test]
fn the_help_button_reports_a_click_and_the_scroll_takes_the_mouse() {
    let mut hud = Hud::default();
    // The button is the right-most thing in the top bar.
    let button = (SCREEN.0 - 30, TOP_BAR_HEIGHT / 2 - 4);
    let click = HudInput {
        mouse: button,
        left_pressed: true,
        left_released: true,
        ..HudInput::default()
    };
    let (ev, _) = run(&mut hud, click, &[]);
    assert_eq!(ev, vec![HudEvent::ToggleHelp]);

    let field_spot = (SCREEN.0 - 100, 150);
    assert!(!hud.wants(SCREEN, field_spot), "scroll closed: the world's");
    let mut data_with_scroll = |notes: &[String]| {
        let t = terrain();
        let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
        let data = HudData {
            grid: &grid,
            status: StatusStrip::default(),
            selection: None,
            help: Some(HelpScroll {
                notes,
                sandbox_tools: true,
            }),
            hero: None,
            minimap: MinimapData {
                map_tiles: 256.0,
                picture: &t,
                view: &[],
                rings: &[],
                large: None,
                armed: false,
            },
            cards: &[],
            tray_title: "",
            deployment: None,
            alerts: AlertData::default(),
            groups: GroupBar::default(),
            kit: KitData::default(),
            top: None,
            structure: None,
            powers: &[],
            picker: None,
            tips: None,
            handover: None,
            ransom: None,
            recruit: None,
            execute: None,
            dismiss: None,
            beacon: None,
        };
        let (mut draw, mut events) = (DrawList::default(), Vec::new());
        hud.frame(&mut draw, SCREEN, HudInput::default(), &data, &mut events);
        draw
    };
    let notes = ["SANDBOX, commanding red (player 1)".to_string()];
    let open = data_with_scroll(&notes);
    assert!(
        hud.wants(SCREEN, field_spot),
        "scroll open: it takes clicks"
    );
    assert!(!hud.wants(SCREEN, (20, 300)), "the field beside it");
    // The title and every group heading are on it.
    assert!(drew(&open, "THE MARSHAL'S SCROLL"));
    for (name, keys) in HELP_GROUPS {
        assert!(drew(&open, name), "{name}");
        for (key, what) in keys {
            let (key, what) = (keys::fill(key), keys::fill(what));
            assert!(
                drew(&open, key.trim()) && drew(&open, &what),
                "{key} {what}"
            );
        }
    }
    assert!(drew(&open, "commanding red"), "the live notes");
}

#[test]
fn a_match_lists_no_sandbox_or_developer_key() {
    let keys = |tools| -> Vec<&str> {
        (help_groups(tools).iter())
            .flat_map(|(_, keys)| *keys)
            .map(|&(k, _)| k)
            .collect()
    };
    let (all, in_match) = (keys(true), keys(false));
    for key in [
        "I",
        "{BuildMenu}",
        "K",
        "'",
        "L",
        "\\",
        "F9",
        "F10",
        "F12",
        "C",
        "Shift+V",
    ] {
        assert!(all.contains(&key), "{key}");
        assert!(!in_match.contains(&key), "{key}");
    }
    // Tab steps through a selection's types in a match, and nothing
    // else; its next side is the sandbox's.
    let tab = |tools| -> Vec<&str> {
        (help_groups(tools).iter())
            .flat_map(|(_, keys)| *keys)
            .filter(|(k, _)| *k == "Tab")
            .map(|&(_, what)| what)
            .collect()
    };
    assert_eq!(tab(false), ["Next type selected (Shift: back)"]);
    assert_eq!(tab(true).len(), 2);
    // The clock and sound keys still work against the computer.
    for key in ["{Pause}", "- =", "{Mute}  {Music}", "F11"] {
        assert!(in_match.contains(&key), "{key}");
    }
}

#[test]
fn help_lists_every_key_once_per_group_and_fits_a_720p_field() {
    for (name, keys) in HELP_GROUPS {
        let mut seen = std::collections::HashSet::new();
        assert!(
            keys.iter().all(|(k, _)| seen.insert(*k)),
            "{name} repeats a key"
        );
    }
    // At 1280x720 the scroll leaves the bar and top bar alone.
    let mut hud = Hud::default();
    let t = terrain();
    let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
    let data = HudData {
        grid: &grid,
        status: StatusStrip::default(),
        selection: None,
        help: Some(HelpScroll {
            sandbox_tools: true,
            ..HelpScroll::default()
        }),
        hero: None,
        minimap: MinimapData {
            map_tiles: 256.0,
            picture: &t,
            view: &[],
            rings: &[],
            large: None,
            armed: false,
        },
        cards: &[],
        tray_title: "",
        deployment: None,
        alerts: AlertData::default(),
        groups: GroupBar::default(),
        kit: KitData::default(),
        top: None,
        structure: None,
        powers: &[],
        picker: None,
        tips: None,
        handover: None,
        ransom: None,
        recruit: None,
        execute: None,
        dismiss: None,
        beacon: None,
    };
    let screen = (1280, 720);
    let (mut draw, mut events) = (DrawList::default(), Vec::new());
    hud.frame(&mut draw, screen, HudInput::default(), &data, &mut events);
    let l = HudLayout::new(screen);
    let scroll = hud
        .over
        .iter()
        .copied()
        .find(|r| r.w > 400 && r.y >= l.top.bottom());
    let scroll = scroll.expect("the scroll");
    assert!(scroll.bottom() <= l.bar.y && scroll.right() <= screen.0 && scroll.x >= 0);
}

#[test]
fn a_mercenary_card_says_its_upkeep_and_warns_when_unpaid() {
    let paid = Mercenary {
        upkeep: (22, 0),
        unpaid: false,
    };
    let (cost, warning) = mercenary_lines(paid);
    assert_eq!(cost, "Mercenary: upkeep 22 Grub a minute");
    assert_eq!(warning, None);
    let late = Mercenary {
        upkeep: (52, 30),
        unpaid: true,
    };
    let (cost, warning) = mercenary_lines(late);
    assert_eq!(cost, "Mercenary: upkeep 52 Grub, 30 Marrow a minute");
    assert_eq!(warning, Some("Unpaid: leaves within a minute"));
    assert_eq!(
        mercenary_lines(Mercenary::default()).0,
        "Mercenary: no upkeep"
    );
    let sel = Selection {
        mercenary: Some(late),
        ..selection()
    };
    let plain = with_selection(Some(selection()), &[]);
    let hired = with_selection(Some(sel), &[]);
    assert!(hired.quads.len() > plain.quads.len());
}

fn selection<'a>() -> Selection<'a> {
    Selection {
        name: "Yari Ashigaru",
        color: [200, 60, 50],
        icon: Icon::Spear,
        regiments: 1,
        models: 40,
        max_models: 60,
        hp: (400, 600),
        morale: 80,
        never_routs: false,
        break_at: 40,
        state: CardState::Steady,
        formation: "Line",
        ground: "In mud: slow, no charges",
        general: false,
        shapes: &[],
        ..Selection::default()
    }
}

/// A frame with `selection` and `cards`; its quads.
fn with_selection(sel: Option<Selection>, cards: &[Card]) -> DrawList {
    let t = terrain();
    let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
    let data = HudData {
        grid: &grid,
        status: StatusStrip::default(),
        selection: sel,
        help: None,
        hero: None,
        minimap: MinimapData {
            map_tiles: 256.0,
            picture: &t,
            view: &[],
            rings: &[],
            large: None,
            armed: false,
        },
        cards,
        tray_title: "Selected",
        deployment: None,
        alerts: AlertData::default(),
        groups: GroupBar::default(),
        kit: KitData::default(),
        top: None,
        structure: None,
        powers: &[],
        picker: None,
        tips: None,
        handover: None,
        ransom: None,
        recruit: None,
        execute: None,
        dismiss: None,
        beacon: None,
    };
    let (mut draw, mut events) = (DrawList::default(), Vec::new());
    Hud::default().frame(&mut draw, SCREEN, HudInput::default(), &data, &mut events);
    draw
}

#[test]
fn a_selection_shows_a_banner_in_the_sides_colour_with_its_name_and_count() {
    let tray = HudLayout::new(SCREEN).tray;
    let none = with_selection(None, &[]);
    let one = with_selection(Some(selection()), &[card(1)]);
    let in_tray = |d: &DrawList, c: Color| {
        d.quads
            .iter()
            .filter(|q| {
                q.glyph == SOLID
                    && q.color == c
                    && tray.contains(i32::from(q.pos[0]), i32::from(q.pos[1]))
            })
            .count()
    };
    let side = rgb([200, 60, 50]);
    assert_eq!(in_tray(&none, side), 0);
    assert!(
        in_tray(&one, side) > 5,
        "the banner's cloth is in the side's colour"
    );
    assert!(drew(&one, "Yari") && drew(&one, "Ashigaru"));
    assert!(drew(&one, "40of60soldiers"));
    assert!(drew(&one, "Health") && drew(&one, "Morale") && drew(&one, "Formation:Line"));
    // What the ground does to them, when it does something.
    assert!(drew(&one, "Inmud:slow,nocharges"));
    // A mixed selection counts regiments and soldiers.
    let many = Selection {
        name: "3 regiments",
        regiments: 3,
        models: 120,
        ..selection()
    };
    let d = with_selection(Some(many), &[card(1), card(2), card(3)]);
    assert!(drew(&d, "3regiments,120soldiers"));
    // Routing says so on the morale bar's label.
    let broken = Selection {
        state: CardState::Routing,
        ..selection()
    };
    assert!(drew(&with_selection(Some(broken), &[card(1)]), "Routing"));
    // A single body that never routs: its hit points, and no morale.
    let hero = Selection {
        name: "The Daimyo",
        models: 1,
        max_models: 1,
        hp: (300, 340),
        never_routs: true,
        ..selection()
    };
    let d = with_selection(Some(hero), &[card(1)]);
    assert!(drew(&d, "300of340hitpoints") && drew(&d, "88%"));
    assert!(drew(&d, "Neverrouts") && !drew(&d, "Morale"));
}

/// Whether `d` drew `text` (spaces ignored) as a run of glyphs.
fn drew(d: &DrawList, text: &str) -> bool {
    let g: Vec<Option<char>> = text.chars().filter(|c| *c != ' ').map(Some).collect();
    d.quads
        .windows(g.len())
        .any(|w| w.iter().map(crate::draw::Quad::ch).eq(g.iter().copied()))
}

#[test]
fn the_panel_says_what_the_regiment_is_doing_and_why_it_wavers() {
    let base = Selection {
        orders: Orders::One(Order::Marching, None),
        ..selection()
    };
    let d = with_selection(Some(base), &[card(1)]);
    assert!(drew(&d, "Marching") && !drew(&d, "Why:"));
    let waiting = Selection {
        orders: Orders::One(Order::Marching, Some(Wait::Reforming)),
        ..base
    };
    let d = with_selection(Some(waiting), &[card(1)]);
    assert!(drew(&d, "Marching(re-formingranks)"));
    let mixed = Selection {
        orders: Orders::Mixed,
        regiments: 3,
        ..base
    };
    assert!(drew(
        &with_selection(Some(mixed), &[card(1)]),
        "Mixedorders"
    ));
    // Steady regiments give no reasons, wavering ones give two at most.
    let steady = Selection {
        why: orders::why::FLANK,
        ..base
    };
    assert!(!drew(&with_selection(Some(steady), &[card(1)]), "Why:"));
    let shaken = Selection {
        state: CardState::Wavering,
        why: orders::why::FIRE | orders::why::FLANK | orders::why::OUTNUMBERED,
        ..base
    };
    let d = with_selection(Some(shaken), &[card(1)]);
    assert!(drew(&d, "Why:flanked,outnumbered") && !drew(&d, "burning"));
}

#[test]
fn a_card_carries_a_small_order_picture_and_a_wavering_mark() {
    let plain = with_selection(None, &[card(1)]);
    let doing = Card {
        order: Order::Fighting,
        ..card(1)
    };
    let with_icon = with_selection(None, std::slice::from_ref(&doing));
    assert!(
        with_icon.quads != plain.quads,
        "the picture follows the order"
    );
    let shaken = Card {
        state: CardState::Wavering,
        ..doing
    };
    let d = with_selection(None, &[shaken]);
    assert!(drew(&d, "!"));
    assert!(!drew(&with_icon, "!"));
}

fn hover_of(id: u64) -> HoverCard<'static> {
    HoverCard {
        id,
        name: "Yari Ashigaru",
        enemy: false,
        models: 40,
        max_models: 60,
        hp: (400, 600),
        never_routs: false,
        order: Order::Fighting,
        waiting: Some(Wait::Pinned),
        queued: 0,
        state: CardState::Wavering,
        why: orders::why::REAR | orders::why::FLANK | orders::why::FIRE,
        studied: "",
        notes: &[],
    }
}

/// A single body tells its hit points, on the panel and the hover card;
/// one that never routs says so where the morale was.
#[test]
fn a_single_body_tells_its_hit_points() {
    assert_eq!(strength_text(1, 1, (412, 800)), "412 of 800 hit points");
    assert_eq!(strength_text(40, 60, (412, 800)), "40 of 60 soldiers");
    assert!((health_frac((412, 800)) - 0.515).abs() < 1e-3);
    let mut hud = Hud::default();
    let mut draw = DrawList::default();
    let c = HoverCard {
        models: 1,
        max_models: 1,
        hp: (412, 800),
        never_routs: true,
        ..hover_of(7)
    };
    hud.hover_card(&mut draw, SCREEN, (300, 300), 1000, Some(&c));
    let later = 1000 + TOOLTIP_DELAY_MS;
    hud.hover_card(&mut draw, SCREEN, (300, 300), later, Some(&c));
    assert!(drew(&draw, "412of800hitpoints") && drew(&draw, "Neverrouts"));
    assert!(!drew(&draw, "Morale"));
}

#[test]
fn the_hover_card_waits_then_lists_the_order_morale_and_reasons() {
    let mut hud = Hud::default();
    let mut draw = DrawList::default();
    let c = hover_of(7);
    assert!(
        hud.hover_card(&mut draw, SCREEN, (300, 300), 1000, Some(&c))
            .is_none(),
        "not at once"
    );
    let later = 1000 + TOOLTIP_DELAY_MS;
    let r = hud
        .hover_card(&mut draw, SCREEN, (300, 300), later, Some(&c))
        .expect("shown after the delay");
    assert!(r.x >= 0 && r.y >= 0 && r.right() <= SCREEN.0 && r.bottom() <= SCREEN.1);
    assert!(drew(&draw, "YariAshigaru") && !drew(&draw, "(enemy)"));
    assert!(drew(&draw, "40of60soldiers"));
    assert!(drew(&draw, "Fighting(pinned)"));
    assert!(drew(&draw, "Morale:wavering"));
    assert!(drew(&draw, "Why:rearattack,flanked"));
    // A different regiment starts the wait again.
    let mut draw = DrawList::default();
    let other = hover_of(8);
    assert!(
        hud.hover_card(&mut draw, SCREEN, (300, 300), later + 10, Some(&other))
            .is_none()
    );
    // So does leaving, and an enemy is marked as one.
    assert!(
        hud.hover_card(&mut draw, SCREEN, (300, 300), later + 20, None)
            .is_none()
    );
    let foe = HoverCard {
        enemy: true,
        state: CardState::Steady,
        studied: "Studied: armour 1",
        notes: &[],
        ..other
    };
    let t = later + 20;
    hud.hover_card(&mut draw, SCREEN, (300, 300), t, Some(&foe));
    let mut draw = DrawList::default();
    hud.hover_card(&mut draw, SCREEN, (300, 300), t + 400, Some(&foe));
    assert!(drew(&draw, "(enemy)") && drew(&draw, "Morale:steady"));
    assert!(drew(&draw, "Studied:armour1"));
    assert!(
        !drew(&draw, "Why:"),
        "a steady regiment has nothing to explain"
    );
}

#[test]
fn the_hover_card_stays_on_the_screen_at_the_corner() {
    let mut hud = Hud::default();
    let mut draw = DrawList::default();
    let c = hover_of(1);
    hud.hover_card(&mut draw, SCREEN, (SCREEN.0 - 2, SCREEN.1 - 2), 0, Some(&c));
    let r = hud
        .hover_card(
            &mut draw,
            SCREEN,
            (SCREEN.0 - 2, SCREEN.1 - 2),
            TOOLTIP_DELAY_MS,
            Some(&c),
        )
        .expect("shown");
    assert!(r.x >= 0 && r.y >= 0 && r.right() <= SCREEN.0 && r.bottom() <= SCREEN.1);
}

const NAMES: [&str; 8] = [
    "Line", "Deep", "Hammer", "Square", "Plain", "Mine 1", "Mine 2", "Mine 3",
];

fn chips(count: usize, on: usize) -> Vec<ShapeChip<'static>> {
    NAMES[..count]
        .iter()
        .enumerate()
        .map(|(i, &label)| ShapeChip {
            label,
            tip: "A tip.",
            on: i == on,
        })
        .collect()
}

fn army<'a>(shapes: &'a [ShapeChip<'a>]) -> Selection<'a> {
    Selection {
        regiments: 3,
        name: "3 regiments",
        shapes,
        ..selection()
    }
}

#[test]
fn the_army_shape_chips_fit_the_tray_without_covering_the_cards() {
    let all = chips(8, 0);
    for screen in [(1280, 720), (1920, 1080)] {
        let l = HudLayout::new(screen);
        let strip = Rect::new(l.tray.x + 8, l.tray.y + 8, l.tray.w - 16, SHAPE_CHIP_H);
        let (label, rects) = shape_chip_rects(strip, &all);
        assert_eq!(rects.len(), 8, "every chip fits at {screen:?}");
        assert!(label.is_some(), "and the label too");
        for (i, r) in rects.iter().enumerate() {
            assert!(r.x >= strip.x && r.right() <= strip.right());
            assert!(r.y == strip.y && r.bottom() <= l.tray.bottom());
            assert!(rects[i + 1..].iter().all(|o| o.x >= r.right()));
        }
    }
    // A cramped tray (UI scale 150% at 1280 wide) keeps what fits.
    let strip = Rect::new(0, 0, 300, SHAPE_CHIP_H);
    let (_, rects) = shape_chip_rects(strip, &all);
    assert!(rects.len() >= 5 && rects.iter().all(|r| r.right() <= 300));
}

#[test]
fn clicking_an_army_shape_chip_sends_its_place_and_the_row_needs_two_regiments() {
    let shapes = chips(6, 1);
    let l = HudLayout::new(SCREEN);
    let mut hud = Hud::default();
    let extras = Extras {
        selection: Some(army(&shapes)),
        ..Extras::default()
    };
    run_with(
        &mut hud,
        HudInput::default(),
        &[card(1), card(2), card(3)],
        extras,
    );
    let tray = hud.islands()[2];
    let strip = Rect::new(
        tray.x + TRAY_SIDE,
        tray.y + TRAY_TOP,
        tray.w - 2 * TRAY_SIDE,
        SHAPE_CHIP_H,
    );
    assert!(tray.right() <= l.tray.right());
    let (_, rects) = shape_chip_rects(strip, &shapes);
    let at = rects[2];
    let click = HudInput {
        mouse: (at.x + 3, at.y + 3),
        left_pressed: true,
        left_released: true,
        ..HudInput::default()
    };
    let extras = |selection| Extras {
        selection: Some(selection),
        ..Extras::default()
    };
    let cards = [card(1), card(2), card(3)];
    let (ev, _) = run_with(&mut Hud::default(), click, &cards, extras(army(&shapes)));
    assert_eq!(ev, vec![HudEvent::ArmyShape(2)]);
    // Nor does Tab putting one regiment of the three in focus hide it.
    let focused = Selection {
        regiments: 1,
        ..army(&shapes)
    };
    let (ev, _) = run_with(&mut Hud::default(), click, &cards, extras(focused));
    assert_eq!(ev, vec![HudEvent::ArmyShape(2)]);
    // One regiment has no row: the same spot is not a chip.
    let one = Selection {
        regiments: 1,
        ..army(&shapes)
    };
    let (ev, _) = run_with(&mut Hud::default(), click, &cards[..1], extras(one));
    assert!(ev.is_empty());
    // The chosen chip is gold.
    let (_, d) = run_with(
        &mut Hud::default(),
        HudInput::default(),
        &cards,
        extras(army(&shapes)),
    );
    let lit = rects[1];
    assert!(d.quads.iter().any(
        |q| q.color == theme::CHOSEN && lit.contains(i32::from(q.pos[0]), i32::from(q.pos[1]))
    ));
}

#[test]
fn a_hero_items_tooltip_names_it_and_its_effect_after_the_delay() {
    use crate::hero::HeroItem;
    let hero = HeroPanel {
        name: "The Daimyo",
        role: "Commander",
        color: [200, 60, 50],
        level: 1,
        hp: 10,
        max_hp: 10,
        xp: 0.0,
        abilities: Default::default(),
        items: [
            Some(HeroItem {
                name: "Bone Whetstone",
                melee_percent: 15,
                ..HeroItem::default()
            }),
            None,
            None,
        ],
        revive_secs: None,
        view: false,
    };
    let l = HudLayout::new(SCREEN);
    let cell = hero::item_cell(l.bar.y, 0);
    let mouse = (cell.x + 3, cell.y + 3);
    let at = |now_ms| HudInput {
        mouse,
        now_ms,
        ..HudInput::default()
    };
    let mut hud = Hud::default();
    let go = |hud: &mut Hud, now_ms| {
        run_with(
            hud,
            at(now_ms),
            &[],
            Extras {
                hero: Some(hero),
                ..Extras::default()
            },
        )
        .1
    };
    let first = go(&mut hud, 1000);
    assert!(!drew(&first, "+15%meleedamage"), "not at once");
    let later = go(&mut hud, 1000 + TOOLTIP_DELAY_MS + 10);
    assert!(drew(&later, "BoneWhetstone") && drew(&later, "+15%meleedamage"));
}

#[test]
fn a_world_tip_waits_for_the_mouse_to_rest_then_shows_its_lines() {
    let lines = ["3 creeps, loot 40 Grub / 10 Marrow".to_string()];
    let tip = WorldTip {
        id: 1 << 63,
        title: "Creep camp",
        lines: &lines,
    };
    let mut hud = Hud::default();
    let mut draw = DrawList::default();
    assert!(
        hud.world_tip(&mut draw, SCREEN, (300, 300), 0, &tip)
            .is_none()
    );
    let r = hud
        .world_tip(&mut draw, SCREEN, (300, 300), TOOLTIP_DELAY_MS + 1, &tip)
        .expect("shown after the delay");
    assert!(r.x >= 0 && r.right() <= SCREEN.0 && r.bottom() <= SCREEN.1);
    assert!(drew(&draw, "Creepcamp") && drew(&draw, "3creeps,loot40"));
}

fn queue<'a>() -> [QueueItem<'a>; 2] {
    [
        QueueItem {
            name: "Spearmen",
            progress: 40,
        },
        QueueItem {
            name: "Archers",
            progress: 0,
        },
    ]
}

fn panel<'a>(queue: &'a [QueueItem<'a>]) -> Extras<'a> {
    Extras {
        structure: Some(StructurePanel {
            name: "Clan Hall",
            color: [30, 120, 200],
            hp: 900,
            max_hp: 1200,
            building: None,
            upgrading: Some(("Clan Keep", 25)),
            studying: None,
            makes: "Levy",
            queue,
            larvae: None,
            rooted: None,
            powered: None,
            tuning: None,
            shooting: None,
            gate: None,
            wear: None,
            dam: None,
            tips_open: None,
        }),
        ..Extras::default()
    }
}

/// A point inside queue slot `i` of the tray.
fn queue_slot(i: i32) -> (i32, i32) {
    let row = HudLayout::new(SCREEN).tray.inset(6);
    let step = QUEUE_SLOT_MAX_W + conquest::CARD_GAP;
    (
        row.x + STRUCT_CARD_W + conquest::CARD_GAP + 10 + i * step,
        row.y + 20 + 10,
    )
}

#[test]
fn a_selected_building_replaces_the_cards_with_its_queue() {
    let items = queue();
    let cards = [card(7)];
    let blue = rgb([30, 120, 200]);
    let (_, with_cards) = run(&mut Hud::default(), HudInput::default(), &cards);
    let (_, with_panel) = run_with(
        &mut Hud::default(),
        HudInput::default(),
        &cards,
        panel(&items),
    );
    assert!(!with_cards.quads.iter().any(|q| q.color == blue));
    assert!(with_panel.quads.iter().any(|q| q.color == blue));
    // The regiment's red portrait is gone.
    let red = rgb([200, 60, 50]);
    assert!(with_cards.quads.iter().any(|q| q.color == red));
    assert!(!with_panel.quads.iter().any(|q| q.color == red));
    // A click where the card was selects nothing now.
    let l = HudLayout::new(SCREEN);
    let click = HudInput {
        mouse: (l.tray.x + 20, l.tray.y + 40),
        left_pressed: true,
        left_released: true,
        ..HudInput::default()
    };
    let (ev, _) = run_with(&mut Hud::default(), click, &cards, panel(&items));
    assert!(ev.is_empty(), "{ev:?}");
}

#[test]
fn clicking_a_filled_queue_slot_unqueues_it_and_an_empty_one_does_nothing() {
    let items = queue();
    let mut hud = Hud::default();
    let at = |mouse, left_pressed, left_released| HudInput {
        mouse,
        left_pressed,
        left_released,
        ..HudInput::default()
    };
    let mut frame = |input| run_with(&mut hud, input, &[], panel(&items)).0;
    // Fires on the release, not the press.
    assert!(frame(at(queue_slot(1), true, false)).is_empty());
    assert_eq!(
        frame(at(queue_slot(1), false, true)),
        vec![HudEvent::Unqueue(1)]
    );
    assert_eq!(
        frame(at(queue_slot(0), true, true)),
        vec![HudEvent::Unqueue(0)]
    );
    // Empty slots do nothing.
    assert!(frame(at(queue_slot(2), true, true)).is_empty());
    assert!(frame(at(queue_slot(4), true, true)).is_empty());
    // Pressed on one slot, let go over another: no click.
    frame(at(queue_slot(0), true, false));
    assert!(frame(at(queue_slot(1), false, true)).is_empty());
}

#[test]
fn a_queue_slot_under_the_mouse_says_whom_it_trains() {
    let items = ["Yari Ashigaru", "Yumi Ashigaru"].map(|name| QueueItem { name, progress: 0 });
    let mut hud = Hud::default();
    let mut at = |now_ms| {
        let input = HudInput {
            mouse: queue_slot(1),
            now_ms,
            ..HudInput::default()
        };
        run_with(&mut hud, input, &[], panel(&items)).1
    };
    assert!(!drew(&at(1000), "YumiAshigaru"));
    assert!(drew(&at(1000 + TOOLTIP_DELAY_MS + 10), "YumiAshigaru"));
}

#[test]
fn a_power_button_reports_its_click_and_takes_the_mouse() {
    let buttons = [PowerButton {
        name: "Overclock",
        detail: "20 Resonance",
        state: SlotState::Ready,
    }];
    let extras = || Extras {
        powers: &buttons,
        ..Extras::default()
    };
    let mut hud = Hud::default();
    let top = Some(TopBar::default());
    let field = HudLayout::new(SCREEN).field;
    let spot = (field.x + 60, field.y + 20);
    let click = HudInput {
        mouse: spot,
        left_pressed: true,
        left_released: true,
        ..HudInput::default()
    };
    assert!(!hud.wants(SCREEN, spot), "nothing drawn yet");
    let with_top = || Extras { top, ..extras() };
    let (events, _) = run_with(&mut hud, click, &[], with_top());
    assert_eq!(events, vec![HudEvent::Power(0)]);
    assert!(hud.wants(SCREEN, spot));
    // No powers, no button, and the click is the battlefield's.
    let (events, _) = run_with(&mut hud, click, &[], Extras::default());
    assert!(events.is_empty());
    assert!(!hud.wants(SCREEN, spot));
}

#[test]
fn text_keeps_to_its_place_at_every_scale() {
    use crate::hero::{HeroAbility, HeroItem};
    use crate::match_kit::{ChatLine, LineKind};
    let cards: Vec<Card> = (0..30).map(card).collect();
    let queue = ["Grave-Tide Wardens", "Undertaker", "Boar Riders"]
        .map(|name| QueueItem { name, progress: 40 });
    let chat: Vec<ChatLine> = (0..6)
        .map(|_| ChatLine {
            kind: LineKind::All,
            from: "Marshal Ana of the Marrow".into(),
            color: [200, 60, 50, 255],
            text: "push the left ridge before their second wave comes through the ford".into(),
            born_ms: 0,
        })
        .collect();
    let powers = [
        ("Banner of the Ancestors", "Needs 25 Honor"),
        ("War Horn", "125 s"),
    ]
    .map(|(name, detail)| PowerButton {
        name,
        detail,
        state: SlotState::Ready,
    });
    let ability = |short, rank| HeroAbility {
        short,
        rank,
        max_rank: 3,
        passive: false,
        cooldown_secs: 88,
        sweep: 0.0,
    };
    let hero = HeroPanel {
        name: "The Queen-in-Waiting",
        role: "Commander",
        color: [200, 60, 50],
        level: 3,
        hp: 212,
        max_hp: 340,
        xp: 0.4,
        abilities: [ability("Rally", 2), ability("Banner", 0)],
        items: [Some(HeroItem::default()), None, None],
        revive_secs: None,
        view: true,
    };
    // A hired regiment with everything there is to say about it.
    let hired = Selection {
        name: "Grave-Tide Wardens",
        regiments: 1,
        state: CardState::Wavering,
        why: u16::MAX,
        queued: 2,
        formation: "Shield wall",
        ground: "In the ford: slow, and no charge",
        mercenary: Some(Mercenary {
            upkeep: (40, 8),
            unpaid: true,
        }),
        ..Selection::default()
    };
    let common = || Extras {
        top: Some(TopBar::default()),
        powers: &powers,
        kit: KitData {
            chat: &chat,
            ..KitData::default()
        },
        ..Extras::default()
    };
    // The same with portraits: each window takes the next names of the
    // atlas for its cards and its grid.
    let named = |line: &'static str| line.split('\t').next().unwrap();
    let mut names = crate::portraits::LIST.lines().map(named).cycle();
    let pictured_queue =
        ["Yari Ashigaru", "The Queen-in-Waiting"].map(|name| QueueItem { name, progress: 40 });
    for screen in crate::text_check::screens() {
        let one = Extras {
            selection: Some(hired),
            ..common()
        };
        let hall = Extras {
            hero: Some(hero),
            structure: panel(&queue).structure,
            ..common()
        };
        let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|i| {
            let label = names.next().unwrap();
            GridSlot {
                label,
                detail: if i == 3 { "120/40 a minute" } else { "" },
                price: if i == 3 { "" } else { "400/250" },
                state: [SlotState::Ready, SlotState::Blocked, SlotState::Off][i % 3],
                picture: crate::portraits::cell(label),
                ..GridSlot::default()
            }
        });
        let groups = [1, 40, 100].map(|count| group_bar::GroupTab {
            key: count % 10,
            icon: Icon::Spear,
            picture: grid[0].picture,
            count,
            buildings: false,
            health: 0.5,
            fighting: false,
            army: true,
            lit: false,
        });
        let army: Vec<Card> = (grid.iter().enumerate())
            .map(|(i, slot)| Card {
                name: slot.label.into(),
                rank: 3,
                engaged: i % 2 == 0,
                state: [CardState::Wavering, CardState::Routing][i % 2],
                ..card(i as u32)
            })
            .collect();
        let pictured = |structure| Extras {
            hero: Some(HeroPanel {
                name: "The Daimyo",
                revive_secs: Some(75),
                view: false,
                ..hero
            }),
            structure,
            groups: GroupBar {
                army_button: true,
                tabs: &groups,
            },
            grid: Some(grid.clone()),
            ..common()
        };
        for (what, cards, extras) in [
            ("an army", &cards[..], common()),
            ("six regiments", &cards[..6], common()),
            ("a hired regiment", &cards[..1], one),
            ("a building and a hero", &[], hall),
            ("a pictured army", &army, pictured(None)),
            (
                "a pictured building",
                &[],
                pictured(panel(&pictured_queue).structure),
            ),
        ] {
            let input = HudInput::default();
            let (_, d) = run_on(screen, &mut Hud::default(), input, cards, extras);
            crate::text_check::text_keeps_to_its_place(what, &d, screen);
        }
    }
}
