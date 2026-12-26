//! The hero panel: portrait, level, hit points, experience, the two
//! abilities' ranks and the three item slots. Docs:
//! docs/08-ui-ux.md#screen-layout-1080p-reference, docs/44-hero-abilities.md.
//!
//! Display only. The abilities themselves are used from the command grid
//! (keys A and S), which the game fills from [`HeroPanel::abilities`].
//! Drawn above the bar's left end, over the battlefield.

use crate::draw::{DrawList, LINE_H, Rect, fit, text_height, text_width};
use crate::hud::{
    HERO_ABILITIES, HERO_SLOT_FIRST, draw_portrait, health_color, ink_meter, muted_ink, raised,
};
use crate::icons::{self, Icon};
use crate::keys::{self, Action};
use crate::portraits;
use crate::ui::theme;

const WIDTH: i32 = 284;
const HEIGHT: i32 = 118;
const MARGIN: i32 = 8;
const PORTRAIT: i32 = 56;
const ROW_H: i32 = 24;
const ABILITY_W: i32 = 40;
const ITEM_W: i32 = 24;
const GAP: i32 = 3;
/// The Hero view button on top of the panel, and the room between them.
const VIEW_H: i32 = 30;
const VIEW_GAP: i32 = 4;
const XP_COLOR: [u8; 4] = theme::WOAD;

/// One of a hero's two abilities (the basic one and the ultimate).
#[derive(Clone, Copy, Debug, Default)]
pub struct HeroAbility<'a> {
    /// At most 6 characters, as on a command grid button.
    pub short: &'a str,
    /// Ranks learned; 0 is not learned yet.
    pub rank: u8,
    pub max_rank: u8,
    pub passive: bool,
    /// Seconds until it can be used again; 0 is ready.
    pub cooldown_secs: u32,
    /// How much of the cooldown is still to run, 0 (ready) to 1 (just cast):
    /// the sweep over the button. The sim counts it in ticks, so this is
    /// smooth where `cooldown_secs` is whole seconds.
    pub sweep: f32,
}

/// The sweep's share left for `ticks_left` of a `total_ticks` cooldown, from
/// nothing up to a whole. A cooldown cut short or lengthened by something the
/// sim did stays in range, and no total (a passive, or a cooldown of nothing)
/// is no sweep.
pub fn sweep_of(ticks_left: u32, total_ticks: u32) -> f32 {
    if ticks_left == 0 || total_ticks == 0 {
        return 0.0;
    }
    (ticks_left as f32 / total_ticks as f32).clamp(0.0, 1.0)
}

/// The shaded part of an ability button `cell` for a `sweep` left: the whole
/// button just after a cast, drawing back up to nothing as the cooldown runs
/// out, so what is shaded is the part still to wait. At least a pixel while
/// anything is left.
pub fn sweep_rect(cell: Rect, sweep: f32) -> Rect {
    let inner = cell.inset(2);
    if sweep <= 0.0 {
        return Rect::new(inner.x, inner.y, inner.w, 0);
    }
    let h = (inner.h as f32 * sweep.clamp(0.0, 1.0)).ceil() as i32;
    Rect::new(inner.x, inner.y, inner.w, h.clamp(1, inner.h))
}

impl HeroAbility<'_> {
    /// Whether the command grid button can be pressed.
    pub fn usable(&self) -> bool {
        self.rank > 0 && !self.passive && self.cooldown_secs == 0
    }

    /// The small line under the ability's name on the grid.
    pub fn status(&self) -> String {
        match (self.rank, self.passive, self.cooldown_secs) {
            (0, _, _) => "locked".to_string(),
            (_, true, _) => "auto".to_string(),
            (_, _, 0) => String::new(),
            (_, _, s) => format!("{s}s"),
        }
    }
}

/// `revive_secs` for a fallen hero whose revive is not under way (nothing
/// queued, or waiting its turn): the panel shows "--:--".
pub const NO_REVIVE: u32 = u32::MAX;

/// An item a hero carries: its name and what it gives (a zero gives nothing).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeroItem<'a> {
    pub name: &'a str,
    /// Hit points added.
    pub hp: u16,
    /// Melee damage added, in percent.
    pub melee_percent: u16,
    /// Missile damage added, in percent.
    pub missile_percent: u16,
    /// Hit points mended each second.
    pub mend: u16,
}

impl HeroItem<'_> {
    /// What the item gives, one line per effect: "+45 hit points",
    /// "+15% melee damage", "+20% missile damage", "mends 2 hit points a
    /// second".
    pub fn effects(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.hp > 0 {
            lines.push(format!("+{} hit points", self.hp));
        }
        if self.melee_percent > 0 {
            lines.push(format!("+{}% melee damage", self.melee_percent));
        }
        if self.missile_percent > 0 {
            lines.push(format!("+{}% missile damage", self.missile_percent));
        }
        if self.mend > 0 {
            let points = if self.mend == 1 { "point" } else { "points" };
            lines.push(format!("mends {} hit {points} a second", self.mend));
        }
        lines
    }

    /// The effects on one line, for a tooltip's body.
    pub fn effect_text(&self) -> String {
        self.effects().join(", ")
    }
}

/// What to show for the selected hero.
#[derive(Clone, Copy, Debug)]
pub struct HeroPanel<'a> {
    pub name: &'a str,
    /// e.g. "Duelist".
    pub role: &'a str,
    /// Team colour of the portrait.
    pub color: [u8; 3],
    pub level: u8,
    pub hp: u32,
    pub max_hp: u32,
    /// Progress to the next level, 0 to 1.
    pub xp: f32,
    pub abilities: [HeroAbility<'a>; HERO_ABILITIES],
    pub items: [Option<HeroItem<'a>>; 3],
    /// Seconds until the hero can be revived, when dead.
    pub revive_secs: Option<u32>,
    /// The Hero view button stands on the panel: this hero can be played
    /// from its own eye.
    pub view: bool,
}

/// Where item slot `slot` (0 to 2) is, on a screen whose bar starts at
/// `bar_top`.
pub fn item_cell(bar_top: i32, slot: usize) -> Rect {
    let r = panel_rect(bar_top);
    let first = r.x + 10 + HERO_ABILITIES as i32 * (ABILITY_W + GAP) + GAP * 2;
    Rect::new(
        first + slot as i32 * (ITEM_W + GAP),
        r.bottom() - 10 - ROW_H,
        ITEM_W,
        ROW_H,
    )
}

/// The item slot under `mouse` and where it is, for its tooltip: any of the
/// three, empty or full. `None` when the panel is not drawn (too short a
/// screen) or the mouse is elsewhere.
pub fn item_under(bar_top: i32, mouse: (i32, i32)) -> Option<(usize, Rect)> {
    if panel_rect(bar_top).y < 0 {
        return None;
    }
    (0..3)
        .map(|slot| (slot, item_cell(bar_top, slot)))
        .find(|(_, cell)| cell.contains(mouse.0, mouse.1))
}

/// Where the panel sits on a screen whose bar starts at `bar_top`.
fn panel_rect(bar_top: i32) -> Rect {
    Rect::new(MARGIN, bar_top - MARGIN - HEIGHT, WIDTH, HEIGHT)
}

/// Where the panel's top is over a bar that starts at `bar_top`, with its
/// Hero view button or without: the bar's own top when the panel is not
/// drawn (too short a screen).
pub fn panel_top(bar_top: i32, view: bool) -> i32 {
    let y = panel_rect(bar_top).y;
    match view_button(bar_top).filter(|_| view) {
        Some(button) => button.y,
        None if y < 0 => bar_top,
        None => y,
    }
}

/// The whole panel, with its Hero view button or without; `None` when it is
/// not drawn.
pub fn panel(bar_top: i32, view: bool) -> Option<Rect> {
    let r = panel_rect(bar_top);
    let top = panel_top(bar_top, view);
    (r.y >= 0).then(|| Rect::new(r.x, top, r.w, r.bottom() - top))
}

/// Where the Hero view button stands on the panel; `None` on a screen too
/// short for it.
pub fn view_button(bar_top: i32) -> Option<Rect> {
    let r = panel_rect(bar_top);
    (r.y - VIEW_GAP - VIEW_H >= 0).then(|| Rect::new(r.x, r.y - VIEW_GAP - VIEW_H, r.w, VIEW_H))
}

/// How wide the cap of the key `key` is.
pub fn key_width(key: &str) -> i32 {
    text_width(key, 1) + 8
}

/// A key's cap, its left edge at `x`, half way down the button `r`.
pub fn key_cap(draw: &mut DrawList, x: i32, r: Rect, key: &str) {
    let h = LINE_H + 2;
    let cap = Rect::new(x, r.y + (r.h - h) / 2, key_width(key), h);
    draw.boxed(cap, theme::FIELD, 1);
    draw.text_centered(cap, 1, theme::GOLD, key);
}

/// Draw the Hero view button at `r`: `down` is pressed, `hot` has the mouse.
pub fn draw_view_button(draw: &mut DrawList, r: Rect, down: bool, hot: bool) {
    draw.shadow(r, 3);
    let back = match (down, hot) {
        (true, _) => theme::CLOTH_DOWN,
        (_, true) => theme::CLOTH_HOT,
        _ => theme::CLOTH,
    };
    draw.boxed(r, back, 2);
    draw.border(r, 1, theme::GOLD);
    let ink = if hot { theme::LINEN } else { theme::INK };
    let eye = Rect::new(r.x + 10, r.y + (r.h - 18) / 2, 18, 18);
    icons::icon(draw, eye, Icon::Eye, theme::GOLD);
    let ty = r.y + (r.h - text_height(1)) / 2;
    draw.text_bold(eye.right() + 8, ty, 1, ink, "Hero view");
    key_cap(draw, r.right() - 8 - key_width("F6"), r, "F6");
}

/// Draw the panel above a bar that starts at `bar_top`, and note its
/// rectangle in `over` so a click on it is not the battlefield's.
pub fn draw(draw: &mut DrawList, bar_top: i32, hero: &HeroPanel, over: &mut Vec<Rect>) {
    let r = panel_rect(bar_top);
    if r.y < 0 {
        return;
    }
    over.push(r);
    draw.plate(r, theme::GROUND);

    let portrait = Rect::new(r.x + 10, r.y + 10, PORTRAIT, PORTRAIT);
    if let Some(secs) = hero.revive_secs {
        draw.rect(portrait, theme::LINE);
        if let Some(cell) = portraits::cell(hero.name) {
            portraits::picture(draw, portrait, cell, portraits::DIMMED);
        }
        let t = if secs == NO_REVIVE {
            "--:--".to_string()
        } else {
            format!("{}:{:02}", secs / 60, secs % 60)
        };
        for (text, y, ink) in [
            ("DEAD", portrait.y + 20, theme::BAD_INK),
            (&t, portrait.bottom() - 18, theme::INK),
        ] {
            let x = portrait.x + (portrait.w - text_width(text, 1)) / 2;
            portraits::caption(draw, (x, y), text, ink, theme::LINEN_DK);
        }
        draw.border(portrait, 1, theme::EDGE);
    } else {
        draw_portrait(draw, portrait, hero.color, hero.name, 3);
    }

    let x = portrait.right() + 6;
    let w = r.right() - 10 - x;
    draw.text_bold(x, r.y + 9, 1, theme::GOLD, &fit(hero.name, 1, w));
    let sub = format!("Lv {} {}", hero.level, hero.role);
    draw.text(x, r.y + 25, 1, muted_ink(), &fit(&sub, 1, w));
    let hp_frac = hero.hp as f32 / hero.max_hp.max(1) as f32;
    ink_meter(
        draw,
        Rect::new(x, r.y + 42, w, 10),
        hp_frac,
        health_color(hp_frac),
    );
    let hp = if hero.revive_secs.is_some() {
        "Fallen".to_string()
    } else {
        format!("{}/{}", hero.hp, hero.max_hp)
    };
    draw.meter(Rect::new(x, r.y + 54, w, 4), hero.xp, XP_COLOR, theme::LINE);
    draw.text(x, r.y + 58, 1, muted_ink(), &fit(&hp, 1, w));

    // Ranks and cooldowns, then the three item slots.
    let row_y = r.bottom() - 10 - ROW_H;
    let mut cell_x = r.x + 10;
    for (a, key) in hero
        .abilities
        .iter()
        .zip((HERO_SLOT_FIRST..).map(|i| keys::cell_label(Action::slot(i))))
    {
        let cell = Rect::new(cell_x, row_y, ABILITY_W, ROW_H);
        let (back, ink) = match (a.rank, a.cooldown_secs) {
            (0, _) => (theme::CLOTH_OFF, theme::OFF_EDGE),
            (_, 0) => (theme::CLOTH, theme::INK),
            _ => (theme::CLOTH, muted_ink()),
        };
        draw.boxed(cell, back, 2);
        if a.rank > 0 && a.cooldown_secs > 0 {
            // The shade draws back up as the cooldown runs out.
            draw.rect(sweep_rect(cell, a.sweep), [0, 0, 0, 130]);
        }
        draw.text(cell.x + 3, cell.y + 1, 1, theme::GOLD, &key);
        // Short enough to clear the key letter: minutes from 100 seconds.
        let line = if a.rank == 0 {
            "-".to_string()
        } else if a.cooldown_secs >= 100 {
            format!("{}m", a.cooldown_secs.div_ceil(60))
        } else if a.cooldown_secs > 0 {
            format!("{}s", a.cooldown_secs)
        } else {
            format!("{}/{}", a.rank, a.max_rank)
        };
        let tw = text_width(&line, 1);
        draw.text(cell.right() - 3 - tw, cell.y + 1, 1, ink, &line);
        cell_x += ABILITY_W + GAP;
    }
    for (slot, item) in hero.items.iter().enumerate() {
        let cell = item_cell(bar_top, slot);
        // An empty slot is dimmed; a full one is lit and shows its initial.
        let back = match item {
            Some(_) => raised(),
            None => theme::FIELD,
        };
        draw.boxed(cell, back, 2);
        if let Some(initial) = item.and_then(|i| i.name.chars().next()) {
            draw.text_centered(cell, 1, theme::MADDER_INK, &initial.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hero() -> HeroPanel<'static> {
        let ability = |short, rank, passive, cooldown_secs| HeroAbility {
            short,
            rank,
            max_rank: 3,
            passive,
            cooldown_secs,
            sweep: 0.0,
        };
        HeroPanel {
            name: "The Daimyo",
            role: "Commander",
            color: [200, 60, 50],
            level: 3,
            hp: 212,
            max_hp: 340,
            xp: 0.4,
            abilities: [
                ability("Rally", 2, false, 0),
                ability("Banner", 0, false, 0),
            ],
            items: [
                Some(HeroItem {
                    name: "Gutworm Charm",
                    hp: 45,
                    ..HeroItem::default()
                }),
                None,
                None,
            ],
            revive_secs: None,
            view: false,
        }
    }

    #[test]
    fn the_panel_sits_above_the_bar_and_takes_its_clicks() {
        let (mut d, mut over) = (DrawList::default(), Vec::new());
        draw(&mut d, 592, &hero(), &mut over);
        assert_eq!(over.len(), 1);
        let r = over[0];
        assert!(r.bottom() <= 592 && r.x >= 0 && r.right() <= 300);
        assert!(!d.quads.is_empty());
        // Too short a screen for it: nothing is drawn or claimed.
        let (mut d, mut over) = (DrawList::default(), Vec::new());
        draw(&mut d, 60, &hero(), &mut over);
        assert!(d.quads.is_empty() && over.is_empty());
    }

    #[test]
    fn only_a_learned_active_ability_off_cooldown_is_usable() {
        let a = hero().abilities;
        assert!(a[0].usable());
        assert!(!a[1].usable(), "not learned");
        let passive = HeroAbility {
            passive: true,
            ..a[0]
        };
        assert!(!passive.usable());
        let cooling = HeroAbility {
            cooldown_secs: 12,
            ..a[0]
        };
        assert!(!cooling.usable());
        assert_eq!(cooling.status(), "12s");
        assert_eq!(passive.status(), "auto");
        assert_eq!(a[1].status(), "locked");
        assert_eq!(a[0].status(), "");
    }

    #[test]
    fn a_dead_hero_shows_the_revive_time() {
        let mut h = hero();
        h.hp = 0;
        h.revive_secs = Some(84);
        let (mut d, mut over) = (DrawList::default(), Vec::new());
        draw(&mut d, 592, &h, &mut over);
        // "1:24" is four glyphs, drawn.
        let t: Vec<Option<char>> = "1:24".chars().map(Some).collect();
        assert!(
            d.quads
                .windows(4)
                .any(|w| w.iter().map(crate::draw::Quad::ch).eq(t.iter().copied()))
        );
    }

    #[test]
    fn a_fallen_hero_with_no_revive_under_way_shows_dashes_and_fallen() {
        let mut h = hero();
        h.hp = 0;
        h.revive_secs = Some(NO_REVIVE);
        let (mut d, mut over) = (DrawList::default(), Vec::new());
        draw(&mut d, 592, &h, &mut over);
        let has = |text: &str| {
            let t: Vec<Option<char>> = text.chars().map(Some).collect();
            d.quads
                .windows(t.len())
                .any(|w| w.iter().map(crate::draw::Quad::ch).eq(t.iter().copied()))
        };
        assert!(
            has("--:--"),
            "no huge timer for a revive that is not running"
        );
        assert!(has("Fallen"));
        assert!(!has("0/0"));
    }

    #[test]
    fn a_long_cooldown_stays_clear_of_the_key_letter() {
        let mut h = hero();
        h.abilities[0].cooldown_secs = 130;
        let (mut d, mut over) = (DrawList::default(), Vec::new());
        draw(&mut d, 592, &h, &mut over);
        // "3m", not "130s": two glyphs of the text are at most 16px wide.
        let t = [Some('3'), Some('m')];
        assert!(
            d.quads
                .windows(2)
                .any(|w| w[0].ch() == t[0] && w[1].ch() == t[1])
        );
    }

    #[test]
    fn the_sweep_is_the_share_of_the_cooldown_left_and_stays_in_range() {
        assert_eq!(sweep_of(0, 280), 0.0);
        assert_eq!(sweep_of(280, 280), 1.0);
        assert!((sweep_of(70, 280) - 0.25).abs() < 1e-6);
        // Whole seconds hide what ticks show: 19 ticks and 1 tick are both
        // "1s" on the label but not on the sweep.
        assert!(sweep_of(19, 280) > sweep_of(1, 280) * 10.0);
        // A cooldown cut short below what is left, or none at all.
        assert_eq!(sweep_of(300, 280), 1.0);
        assert_eq!(sweep_of(5, 0), 0.0);
    }

    #[test]
    fn the_sweep_shade_shrinks_with_the_cooldown_and_fits_the_button() {
        let cell = Rect::new(10, 10, ABILITY_W, ROW_H);
        let full = sweep_rect(cell, 1.0);
        assert_eq!((full.w, full.h), (ABILITY_W - 4, ROW_H - 4));
        assert_eq!(sweep_rect(cell, 0.0).h, 0);
        let (half, tenth) = (sweep_rect(cell, 0.5), sweep_rect(cell, 0.1));
        assert!(full.h > half.h && half.h > tenth.h && tenth.h >= 1);
        // The last tick of a long cooldown still shows a pixel.
        assert_eq!(sweep_rect(cell, 0.001).h, 1);
        for s in [0.0, 0.3, 1.0, 5.0] {
            let r = sweep_rect(cell, s);
            assert!(r.x >= cell.x && r.right() <= cell.right() && r.bottom() <= cell.bottom());
        }
    }

    #[test]
    fn a_cooling_ability_draws_its_shade_and_a_ready_one_does_not() {
        let quads = |sweep: f32, secs: u32| {
            let mut h = hero();
            h.abilities[0].cooldown_secs = secs;
            h.abilities[0].sweep = sweep;
            let mut d = DrawList::default();
            draw(&mut d, 720, &h, &mut Vec::new());
            d.quads.len()
        };
        assert!(quads(0.5, 10) > quads(0.0, 0));
    }

    #[test]
    fn an_items_effects_read_as_plain_lines() {
        let charm = HeroItem {
            name: "Gutworm Charm",
            hp: 45,
            ..HeroItem::default()
        };
        assert_eq!(charm.effects(), ["+45 hit points"]);
        let plate = HeroItem {
            name: "Golem Plate",
            hp: 70,
            melee_percent: 10,
            mend: 1,
            ..HeroItem::default()
        };
        assert_eq!(
            plate.effect_text(),
            "+70 hit points, +10% melee damage, mends 1 hit point a second"
        );
        let bow = HeroItem {
            name: "Rib Fletchings",
            missile_percent: 20,
            ..HeroItem::default()
        };
        assert_eq!(bow.effects(), ["+20% missile damage"]);
        let flask = HeroItem {
            mend: 5,
            ..HeroItem::default()
        };
        assert_eq!(flask.effects(), ["mends 5 hit points a second"]);
        assert!(HeroItem::default().effects().is_empty());
    }

    #[test]
    fn each_item_slot_is_found_under_the_mouse_and_sits_in_the_panel() {
        let panel = panel_rect(592);
        for slot in 0..3 {
            let cell = item_cell(592, slot);
            assert!(cell.x >= panel.x && cell.right() <= panel.right());
            assert!(cell.bottom() <= panel.bottom());
            let (at, rect) = item_under(592, (cell.x + 2, cell.y + 2)).unwrap();
            assert_eq!((at, rect), (slot, cell));
        }
        assert!(item_under(592, (0, 0)).is_none());
        assert!(
            item_under(60, (20, 20)).is_none(),
            "no panel on a short screen"
        );
    }
}
