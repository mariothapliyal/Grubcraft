//! Plates over regiments: team, unit, strength with its breaking mark and
//! shaken morale at a glance, larger for heroes. The game projects each
//! regiment's banner and asks [`wanted`] which of them to show; [`draw`]
//! places them on the field and draws them. A plate takes no click: what
//! lies under it has the mouse. Docs: docs/08-ui-ux.md#plates-over-regiments.

use crate::draw::{Color, DrawList, Rect, text_width};
use crate::hud::{CardState, rgb};
use crate::icons::{Icon, icon, icon_quads};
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
/// The plate where a regiment was last seen, with room for how long ago.
pub const SEEN: (i32, i32) = (66, 21);
/// The order picture beside a selected regiment's plate.
const ORDER: i32 = 16;
/// Steps a plate takes upward to clear one already placed, at most.
const SHIFTS: i32 = 3;
/// The strength bar on a plate's ink: what is left, what is left of a
/// regiment nearly done, and what is gone.
const STRONG: Color = [146, 190, 82, 255];
const WEAK: Color = [232, 104, 76, 255];
const GONE: Color = [58, 50, 46, 255];
/// The white rag of flight, as on the standard.
const ROUTING: Color = [245, 245, 240, 255];
/// Under this share of its strength a regiment's bar is [`WEAK`].
const WEAK_UNDER: f32 = 0.35;

/// A hero's numbers on its plate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeroPlate {
    pub level: u8,
    pub hp: u32,
}

/// One regiment to plate.
#[derive(Clone, Copy, Debug)]
pub struct Plate {
    /// The regiment's slot, for the game to know whose plate it is.
    pub id: u32,
    /// The point the plate stands on: just over the regiment's banner.
    pub at: (i32, i32),
    pub team: [u8; 3],
    pub icon: Icon,
    /// The unit's portrait cell, shown in the icon's place on a hero's.
    pub picture: Option<u16>,
    /// Strength left, 0 to 1.
    pub health: f32,
    /// The share of full strength under which it can rout, percent; `None`
    /// for one that never does, or whose nerve the viewer can't know.
    pub break_at: Option<u8>,
    /// Its morale, told along the strip. The game leaves out (as steady)
    /// what a standard planted near enough to read already tells.
    pub state: CardState,
    /// Veteran rank, 0 to 3.
    pub rank: u8,
    pub hero: Option<HeroPlate>,
    pub enemy: bool,
    pub selected: bool,
    /// What a selected regiment is doing.
    pub order: Option<Order>,
    pub fighting: bool,
    /// The small plate: the view is pulled far back.
    pub far: bool,
    /// Not a regiment in sight but where one was last seen, this many
    /// seconds ago: a faded plate with the time in place of the strength.
    pub last_seen: Option<u16>,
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
        (false, None) if p.last_seen.is_some() => SEEN,
        (false, None) => NEAR,
    }
}

/// Which plate keeps its place when two meet: the higher. One last seen
/// makes way for those in sight.
fn weight(p: &Plate) -> (bool, bool, bool, bool, i32) {
    let live = p.last_seen.is_none();
    (p.hero.is_some(), p.selected, p.fighting, live, p.at.1)
}

/// About how many quads `p` takes drawn whole.
fn quads(p: &Plate) -> usize {
    let order = p.order.map_or(0, |o| 2 + icon_quads(o.icon()));
    order
        + match (p.hero, p.far) {
            (Some(_), _) => 26,
            (None, true) => 7,
            (None, false) if p.last_seen.is_some() => 14 + icon_quads(p.icon),
            (None, false) => 8 + icon_quads(p.icon) + usize::from(p.rank),
        }
}

/// Fit `plates` (sorted by weight) into `room` quads: once the heavier have
/// used up half of it the rest are small, without their order, and those
/// past the whole of it are left out.
fn thin_out(plates: &mut Vec<Plate>, room: usize) {
    let (mut spent, mut small) = (0, false);
    plates.retain_mut(|p| {
        small |= spent + quads(p) > room / 2;
        if small {
            (p.far, p.order) = (true, None);
        }
        spent += quads(p);
        spent <= room
    });
}

fn meets(a: Rect, b: Rect) -> bool {
    a.intersect(b).is_some()
}

/// Where each plate goes on `field`, `None` for one whose regiment is out of
/// it. A plate stays inside the field, and one that would lie on another
/// steps upward to clear it. `plates` are sorted by weight, heaviest first.
fn place(plates: &mut [Plate], field: Rect, islands: &[Rect]) -> Vec<Option<Rect>> {
    let mut taken: Vec<Rect> = Vec::with_capacity(plates.len() + islands.len());
    taken.extend_from_slice(islands);
    plates
        .iter()
        .map(|p| {
            let (w, h) = size(p);
            let hidden = islands.iter().any(|r| r.contains(p.at.0, p.at.1));
            if hidden || !field.contains(p.at.0, p.at.1) || w > field.w || h > field.h {
                return None;
            }
            // An order's picture beside it is part of what others clear.
            let tab = p.order.map_or(0, |_| ORDER + 1);
            let x = (p.at.0 - w / 2).min(field.right() - w - tab).max(field.x);
            let y = (p.at.1 - h).clamp(field.y, field.bottom() - h);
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

/// Place and draw the plates, the heaviest on top, in at most `room` quads.
pub fn draw(
    draw: &mut DrawList,
    plates: &mut Vec<Plate>,
    field: Rect,
    islands: &[Rect],
    room: usize,
) {
    plates.sort_by_key(|p| std::cmp::Reverse(weight(p)));
    thin_out(plates, room);
    let at = place(plates, field, islands);
    for (p, r) in plates.iter().zip(at).rev() {
        let Some(r) = r else { continue };
        if let Some(seconds) = p.last_seen {
            last_seen_plate(draw, r, p, seconds);
            continue;
        }
        match p.hero {
            Some(hero) => hero_plate(draw, r, p, hero),
            None if p.far => far_plate(draw, r, p),
            None => near_plate(draw, r, p),
        }
        if let Some(order) = p.order {
            let tab = Rect::new(r.right() + 1, r.bottom() - ORDER, ORDER, ORDER);
            if tab.right() <= field.right() {
                draw.rect(tab, theme::EDGE);
                draw.rect(tab.inset(1), theme::GROUND);
                icon(draw, tab.inset(2), order.icon(), theme::INK);
            }
        }
    }
}

/// The plate's ground, with a pale edge round a selected one, and a strip
/// along its top: the team's colour, its right part the morale's (yellow
/// wavering, white routing) while shaken.
fn ground(draw: &mut DrawList, r: Rect, p: &Plate) {
    if p.selected {
        draw.rect(r.inset(-1), theme::WELD_HI);
    }
    draw.rect(r, theme::EDGE);
    draw.rect(Rect::new(r.x + 1, r.y + 1, r.w - 2, 3), rgb(p.team));
    let shaken = match p.state {
        CardState::Steady => return,
        CardState::Wavering => theme::WELD_HI,
        CardState::Routing => ROUTING,
    };
    let w = (r.w - 2) * 3 / 5;
    draw.rect(Rect::new(r.right() - 1 - w, r.y + 1, w, 3), shaken);
}

/// The strength bar, with a tick at the breaking point: dark on what is
/// left, pale on what is gone.
fn bar(draw: &mut DrawList, r: Rect, p: &Plate) {
    draw.rect(r, GONE);
    let full = (r.w as f32 * p.health.clamp(0.0, 1.0)).round() as i32;
    let color = if p.health < WEAK_UNDER { WEAK } else { STRONG };
    draw.gloss(Rect::new(r.x, r.y, full, r.h), 0, color);
    if let Some(at) = p.break_at {
        let x = r.w * i32::from(at) / 100;
        let ink = if x < full { theme::EDGE } else { theme::LINEN };
        draw.rect(Rect::new(r.x + x, r.y, 1, r.h), ink);
    }
}

/// The unit's mark on the team's colour.
fn mark(draw: &mut DrawList, r: Rect, p: &Plate) {
    draw.gloss(r, 2, rgb(p.team));
    icon(draw, r.inset(1), p.icon, crate::hud::ink_on(p.team));
}

fn far_plate(draw: &mut DrawList, r: Rect, p: &Plate) {
    ground(draw, r, p);
    bar(draw, Rect::new(r.x + 1, r.y + 5, r.w - 2, 3), p);
}

fn near_plate(draw: &mut DrawList, r: Rect, p: &Plate) {
    ground(draw, r, p);
    mark(draw, Rect::new(r.x + 1, r.y + 4, 16, 16), p);
    bar(draw, Rect::new(r.x + 19, r.y + 7, r.w - 21, 6), p);
    // A veteran's rank, a gold mark a chevron (one quad each, as 300
    // regiments may be plated).
    for n in 0..i32::from(p.rank.min(3)) {
        let pip = Rect::new(r.x + 21 + n * 7, r.y + 15, 4, 3);
        draw.rect(pip, theme::WELD_HI);
    }
}

/// Where a regiment was last seen: its unit and side, washed out, and how
/// long ago. See-through, with a broken look: no strength bar and no strip,
/// so it is never taken for a regiment in sight.
fn last_seen_plate(draw: &mut DrawList, r: Rect, p: &Plate, seconds: u16) {
    let faded = |[r, g, b, _]: Color, a: u8| [r, g, b, a];
    let team = rgb(p.team);
    draw.rect(r, faded(theme::EDGE, 150));
    draw.border(r, 1, faded(team, 170));
    if p.far {
        return;
    }
    let face = Rect::new(r.x + 3, r.y + 3, 15, 15);
    draw.rect(face, faded(team, 110));
    icon(draw, face.inset(1), p.icon, faded(theme::LINEN, 200));
    let ago = format!("{seconds}s ago");
    let x = r.x + 19 + (r.w - 21 - text_width(&ago, 1)) / 2;
    draw.text(x, r.y + 3, 1, faded(theme::LINEN, 235), &ago);
}

fn hero_plate(draw: &mut DrawList, r: Rect, p: &Plate, hero: HeroPlate) {
    if p.enemy {
        draw.rect(r.inset(-2), theme::WELD_HI);
    }
    ground(draw, r, p);
    let face = Rect::new(r.x + 1, r.y + 4, 29, 29);
    match p.picture {
        Some(cell) => {
            draw.rect(face, rgb(p.team));
            portraits::plated(draw, face.inset(1), cell, portraits::LIT);
        }
        None => mark(draw, face, p),
    }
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

    /// About what the fullest HUD, the Scroll open, leaves of the list.
    const ROOM: usize = 3500;

    fn plate(at: (i32, i32)) -> Plate {
        Plate {
            id: 0,
            at,
            team: [200, 40, 30],
            icon: Icon::Sword,
            picture: Some(1),
            health: 0.6,
            break_at: Some(40),
            state: CardState::Wavering,
            rank: 2,
            hero: None,
            enemy: false,
            selected: false,
            order: None,
            fighting: false,
            far: false,
            last_seen: None,
        }
    }

    #[test]
    fn a_plate_stays_on_the_field_and_clear_of_the_top_bar() {
        let mut plates = [plate((2, 40)), plate((1279, 551)), plate((600, 20))];
        plates[1].order = Some(Order::Holding);
        let at = place(&mut plates, FIELD, &[]);
        let shown: Vec<Rect> = (at.into_iter().flatten().zip(&plates))
            .map(|(r, p)| Rect::new(r.x, r.y, r.w + p.order.map_or(0, |_| ORDER + 1), r.h))
            .collect();
        // The one whose regiment is under the top bar has none.
        assert_eq!(shown.len(), 2);
        for r in shown {
            assert_eq!(FIELD.intersect(r), Some(r), "{r:?}");
        }
    }

    #[test]
    fn plates_that_would_meet_step_up_and_the_hero_keeps_its_place() {
        let mut hero = plate((600, 300));
        hero.hero = Some(HeroPlate { level: 3, hp: 412 });
        let mut plates = [hero, plate((605, 302)), plate((600, 300))];
        let at: Vec<Rect> = place(&mut plates, FIELD, &[])
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(at[0].bottom(), 300);
        for (i, a) in at.iter().enumerate() {
            for b in &at[i + 1..] {
                assert!(!meets(*a, *b), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_plate_last_seen_is_faded_tells_the_time_and_makes_way() {
        let mut gone = plate((600, 300));
        gone.last_seen = Some(42);
        let mut list = DrawList::default();
        draw(&mut list, &mut vec![gone], FIELD, &[], ROOM);
        assert!(!list.quads.is_empty());
        assert!(list.quads.iter().all(|q| q.color[3] < 255));
        assert!(list.quads.len() <= quads(&gone));
        assert!(weight(&gone) < weight(&plate((600, 200))));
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
    fn a_crowd_of_plates_shrinks_the_lighter_ones_and_keeps_to_its_share() {
        let mut plates: Vec<Plate> = (0..300)
            .map(|i| {
                let mut p = plate((30 + (i % 30) * 41, 80 + (i / 30) * 40));
                (p.id, p.rank, p.selected) = (i as u32, 3, i < 40);
                p.order = p.selected.then_some(Order::Holding);
                p.hero = (i % 50 == 0).then_some(HeroPlate { level: 9, hp: 1234 });
                p.enemy = i % 2 == 0;
                p
            })
            .collect();
        let mut list = DrawList::default();
        draw(&mut list, &mut plates, FIELD, &[], ROOM);
        assert!(list.quads.len() <= ROOM, "{} quads", list.quads.len());
        // Those selected are whole, and the small ones are the lightest.
        let far = plates.iter().position(|p| p.far).unwrap();
        assert_eq!(plates[..far].iter().filter(|p| p.selected).count(), 40);
        assert!(plates[far..].iter().all(|p| p.far && p.order.is_none()));
    }

    #[test]
    fn a_thousand_regiments_keep_to_the_same_share() {
        let mut plates: Vec<Plate> = (0..1000)
            .map(|i| plate((30 + (i % 30) * 41, 80 + (i / 30) * 12)))
            .collect();
        let mut list = DrawList::default();
        draw(&mut list, &mut plates, FIELD, &[], ROOM);
        assert!(plates.len() > 300 && list.quads.len() <= ROOM);
        draw(&mut list, &mut plates, FIELD, &[], 0);
        assert!(plates.is_empty());
    }

    #[test]
    fn a_plate_costs_no_more_than_it_is_counted_for() {
        for (hero, far, icon) in [
            (true, false, Icon::Sword),
            (false, true, Icon::Sword),
            (false, false, Icon::Sword),
            (false, false, Icon::Spear),
            (false, false, Icon::Bow),
        ] {
            let mut p = plate((600, 300));
            (p.far, p.icon, p.rank, p.selected, p.enemy) = (far, icon, 3, true, true);
            p.hero = hero.then_some(HeroPlate {
                level: 10,
                hp: 12345,
            });
            p.order = Some(Order::Holding);
            let mut list = DrawList::default();
            draw(&mut list, &mut vec![p], FIELD, &[], ROOM);
            assert!(
                list.quads.len() <= quads(&p),
                "{} {}",
                list.quads.len(),
                quads(&p)
            );
        }
    }

    /// The bar is thin, so its parts are held to what the web asks of
    /// graphics: 3 to 1 against the ground, and apart from each other.
    #[test]
    fn the_strength_bar_reads_on_the_plates_ink() {
        use crate::color_check::contrast;
        assert!(contrast(STRONG, theme::EDGE) > 6.0);
        assert!(contrast(WEAK, theme::EDGE) > 4.5);
        assert!(contrast(STRONG, GONE) > 3.0);
        assert!(contrast(WEAK, GONE) > 2.0);
        assert!(contrast(theme::LINEN, GONE) > 4.5);
    }
}
