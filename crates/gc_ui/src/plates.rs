//! Plates over regiments: team, unit, strength with its breaking mark and
//! morale at a glance, larger for heroes. The game projects each regiment's
//! banner and asks [`wanted`] which of them to show; [`draw`] places them on
//! the field and draws them. A plate takes no click: what lies under it
//! has the mouse. Docs: docs/08-ui-ux.md#plates-over-regiments.

use crate::draw::{DrawList, Rect, text_width};
use crate::hud::{CardState, health_color};
use crate::icons::{Icon, icon};
use crate::orders::Order;
use crate::portraits;
use crate::settings::PlateShow;
use crate::ui::theme;

/// A regiment's plate, far out: the strip and the strength bar alone.
pub const FAR: (i32, i32) = (24, 9);
/// A regiment's plate.
pub const NEAR: (i32, i32) = (46, 21);
/// A hero's plate.
pub const HERO: (i32, i32) = (100, 34);
/// The order picture beside a selected regiment's plate.
const ORDER: i32 = 16;
/// Steps a plate takes upward to clear one already placed, at most.
const SHIFTS: i32 = 3;

/// A hero's numbers on its plate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeroPlate {
    pub level: u8,
    pub hp: u32,
    pub max_hp: u32,
}

/// One regiment to plate.
#[derive(Clone, Copy, Debug)]
pub struct Plate {
    /// The point the plate stands on: just over the regiment's banner.
    pub at: (i32, i32),
    pub team: [u8; 3],
    pub icon: Icon,
    /// The unit's portrait cell, shown in the icon's place.
    pub picture: Option<u16>,
    /// Strength left, 0 to 1.
    pub health: f32,
    /// The share of full strength under which it can rout, percent.
    pub break_at: u8,
    pub state: CardState,
    /// Veteran rank, 0 to 3.
    pub rank: u8,
    pub hero: Option<HeroPlate>,
    pub enemy: bool,
    pub selected: bool,
    /// What a selected regiment is doing.
    pub order: Option<Order>,
    pub fighting: bool,
    /// The view is pulled far back: the small plate.
    pub far: bool,
}

/// Whether a regiment gets a plate under the setting `show`. `alt` is held,
/// `pointed` is selected or under the mouse, `busy` is fighting or shaken,
/// and `worker` regiments show only when pointed at or asked for with Alt.
pub fn wanted(show: PlateShow, alt: bool, pointed: bool, busy: bool, worker: bool) -> bool {
    alt || match show {
        PlateShow::Always => pointed || !worker,
        PlateShow::InFights => pointed || (busy && !worker),
        PlateShow::OnAlt => false,
    }
}

fn size(p: &Plate) -> (i32, i32) {
    match (p.far, p.hero) {
        (true, None) => FAR,
        (_, Some(_)) => HERO,
        (false, None) => NEAR,
    }
}

/// Which plate keeps its place when two meet: the higher.
fn weight(p: &Plate) -> (bool, bool, bool, i32) {
    (p.hero.is_some(), p.selected, p.fighting, p.at.1)
}

fn meets(a: Rect, b: Rect) -> bool {
    a.intersect(b).is_some()
}

/// Where each plate goes on `field`, `None` for one whose regiment is out of
/// it. A plate stays inside the field, and one that would lie on another
/// steps upward to clear it. Sorts `plates` by weight, heaviest first, and
/// answers in that order.
pub fn place(plates: &mut [Plate], field: Rect) -> Vec<Option<Rect>> {
    plates.sort_by_key(|p| std::cmp::Reverse(weight(p)));
    let mut taken: Vec<Rect> = Vec::with_capacity(plates.len());
    plates
        .iter()
        .map(|p| {
            let (w, h) = size(p);
            if !field.contains(p.at.0, p.at.1) || w > field.w || h > field.h {
                return None;
            }
            let x = (p.at.0 - w / 2).clamp(field.x, field.right() - w);
            let y = (p.at.1 - h).clamp(field.y, field.bottom() - h);
            // An order's picture beside it is part of what others clear.
            let tab = p.order.map_or(0, |_| ORDER + 1);
            let mut r = Rect::new(x, y, w + tab, h);
            for _ in 0..SHIFTS {
                let Some(other) = taken.iter().find(|t| meets(r, **t)) else {
                    break;
                };
                let up = other.y - h - 1;
                if up < field.y {
                    break;
                }
                r.y = up;
            }
            taken.push(r);
            Some(Rect::new(r.x, r.y, w, h))
        })
        .collect()
}

/// Place and draw the plates, the heaviest on top.
pub fn draw(draw: &mut DrawList, plates: &mut [Plate], field: Rect) {
    let at = place(plates, field);
    for (p, r) in plates.iter().zip(at).rev() {
        let Some(r) = r else { continue };
        match p.hero {
            Some(hero) => hero_plate(draw, r, p, hero),
            None if p.far => far_plate(draw, r, p),
            None => near_plate(draw, r, p),
        }
        if let Some(order) = p.order {
            let tab = Rect::new(r.right() + 1, r.bottom() - ORDER, ORDER, ORDER);
            if tab.right() <= field.right() {
                draw.rect(tab, theme::INK);
                draw.rect(tab.inset(1), theme::LINEN);
                icon(draw, tab.inset(2), order.icon(), theme::INK);
            }
        }
    }
}

/// The strip's colour: the team's while steady, the morale's while shaken.
fn strip(p: &Plate) -> [u8; 4] {
    match p.state {
        CardState::Steady => rgb(p.team),
        CardState::Wavering => theme::WELD_HI,
        CardState::Routing => [245, 245, 240, 255],
    }
}

fn rgb(c: [u8; 3]) -> [u8; 4] {
    [c[0], c[1], c[2], 255]
}

/// The plate's ground, with a pale edge round a selected one.
fn ground(draw: &mut DrawList, r: Rect, selected: bool) {
    if selected {
        draw.rect(Rect::new(r.x - 1, r.y - 1, r.w + 2, r.h + 2), theme::LINEN);
    }
    draw.rect(r, theme::INK);
}

/// The strength bar, with a tick at the breaking point.
fn bar(draw: &mut DrawList, r: Rect, p: &Plate) {
    draw.rect(r, theme::LINEN_DK);
    let full = (r.w as f32 * p.health.clamp(0.0, 1.0)).round() as i32;
    draw.rect(Rect::new(r.x, r.y, full, r.h), health_color(p.health));
    if (1..100).contains(&p.break_at) {
        let x = r.x + r.w * i32::from(p.break_at) / 100;
        draw.rect(Rect::new(x, r.y - 1, 1, r.h + 2), theme::INK);
    }
}

/// The unit's picture, or its mark, on the team's colour.
fn portrait(draw: &mut DrawList, r: Rect, p: &Plate) {
    draw.rect(r, rgb(p.team));
    match p.picture {
        Some(cell) => portraits::plated(draw, r.inset(1), cell, portraits::LIT),
        None => icon(draw, r.inset(2), p.icon, crate::hud::ink_on(p.team)),
    }
}

fn far_plate(draw: &mut DrawList, r: Rect, p: &Plate) {
    ground(draw, r, p.selected);
    draw.rect(Rect::new(r.x + 1, r.y + 1, r.w - 2, 3), strip(p));
    bar(draw, Rect::new(r.x + 1, r.y + 5, r.w - 2, 3), p);
}

fn near_plate(draw: &mut DrawList, r: Rect, p: &Plate) {
    ground(draw, r, p.selected);
    draw.rect(Rect::new(r.x + 1, r.y + 1, r.w - 2, 3), strip(p));
    portrait(draw, Rect::new(r.x + 1, r.y + 4, 16, 16), p);
    bar(draw, Rect::new(r.x + 19, r.y + 7, r.w - 21, 6), p);
    // A veteran's rank, a gold mark a chevron (one quad each, as 300
    // regiments may be plated).
    for n in 0..i32::from(p.rank.min(3)) {
        let pip = Rect::new(r.x + 21 + n * 7, r.y + 15, 4, 3);
        draw.rect(pip, theme::WELD_HI);
    }
}

fn hero_plate(draw: &mut DrawList, r: Rect, p: &Plate, hero: HeroPlate) {
    if p.enemy {
        draw.rect(
            Rect::new(r.x - 2, r.y - 2, r.w + 4, r.h + 4),
            theme::WELD_HI,
        );
    }
    ground(draw, r, p.selected && !p.enemy);
    draw.rect(Rect::new(r.x + 1, r.y + 1, r.w - 2, 3), strip(p));
    portrait(draw, Rect::new(r.x + 1, r.y + 4, 29, 29), p);
    let (x, right) = (r.x + 33, r.right() - 3);
    let level = format!("Lv {}", hero.level);
    draw.text(x, r.y + 6, 1, theme::LINEN, &level);
    let hp = hero.hp.to_string();
    let at = right - text_width(&hp, 1);
    draw.text(at, r.y + 6, 1, theme::LINEN, &hp);
    bar(draw, Rect::new(x, r.y + 24, right - x, 7), p);
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: Rect = Rect::new(0, 36, 1280, 516);

    fn plate(at: (i32, i32)) -> Plate {
        Plate {
            at,
            team: [200, 40, 30],
            icon: Icon::Sword,
            picture: Some(1),
            health: 0.6,
            break_at: 40,
            state: CardState::Steady,
            rank: 2,
            hero: None,
            enemy: false,
            selected: false,
            order: None,
            fighting: false,
            far: false,
        }
    }

    #[test]
    fn a_plate_stays_on_the_field_and_clear_of_the_top_bar() {
        let mut plates = [plate((2, 40)), plate((1279, 551)), plate((600, 20))];
        let at = place(&mut plates, FIELD);
        let shown: Vec<Rect> = at.into_iter().flatten().collect();
        // The one whose regiment is under the top bar has none.
        assert_eq!(shown.len(), 2);
        for r in shown {
            assert_eq!(FIELD.intersect(r), Some(r), "{r:?}");
        }
    }

    #[test]
    fn plates_that_would_meet_step_up_and_the_hero_keeps_its_place() {
        let mut hero = plate((600, 300));
        hero.hero = Some(HeroPlate {
            level: 3,
            hp: 412,
            max_hp: 600,
        });
        let mut plates = [plate((600, 300)), hero, plate((605, 302))];
        let at: Vec<Rect> = place(&mut plates, FIELD).into_iter().flatten().collect();
        assert!(plates[0].hero.is_some());
        assert_eq!(at[0].bottom(), 300);
        for (i, a) in at.iter().enumerate() {
            for b in &at[i + 1..] {
                assert!(!meets(*a, *b), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn the_setting_says_which_regiments_are_plated() {
        use PlateShow::*;
        // Show, alt, pointed, busy, worker.
        assert!(wanted(Always, false, false, false, false));
        assert!(!wanted(Always, false, false, false, true));
        assert!(!wanted(InFights, false, false, false, false));
        assert!(wanted(InFights, false, false, true, false));
        assert!(wanted(InFights, false, true, false, true));
        assert!(!wanted(OnAlt, false, true, true, false));
        assert!(wanted(OnAlt, true, false, false, true));
    }

    #[test]
    fn three_hundred_regiments_leave_the_rest_of_the_hud_its_quads() {
        let mut plates: Vec<Plate> = (0..300)
            .map(|i| {
                let mut p = plate((30 + (i % 30) * 41, 80 + (i / 30) * 40));
                (p.rank, p.selected) = (3, i < 40);
                p.order = p.selected.then_some(Order::Holding);
                p
            })
            .collect();
        let mut list = DrawList::default();
        draw(&mut list, &mut plates, FIELD);
        assert_eq!(list.dropped, 0);
        assert!(list.quads.len() < 5000, "{} quads", list.quads.len());
    }
}
