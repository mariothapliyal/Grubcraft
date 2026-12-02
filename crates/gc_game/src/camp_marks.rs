//! Creep camps and dropped items on screen: the neutral colours, the marker
//! at each camp's post and where an item lies, their tooltips, and the news
//! lines for a camp cleared and an item taken. All of it is read from the
//! world; none of it changes play.

use gc_render::BoxInstance;
use gc_sim::camps::{CampView, Mood};
use gc_sim::items::{ITEMS, ItemId, SLOTS};
use gc_sim::{GRUBFOLK, PlayerId, TITAN_SPAWN, UnitId};
use gc_ui::conquest::CampMood;
use gc_ui::hero::HeroItem;
use glam::Vec2;

/// The creeps' colour: a sickly bone-ochre, none of the four players'.
pub const CREEP_COLOR: [u8; 3] = [160, 140, 58];
/// The Grubfolk's colour: a muted brown.
pub const GRUBFOLK_COLOR: [u8; 3] = [112, 84, 58];

/// The colour of a party that is nobody's side (the creeps, the Grubfolk).
pub fn neutral_color(owner: PlayerId) -> Option<[u8; 3]> {
    match owner {
        TITAN_SPAWN => Some(CREEP_COLOR),
        GRUBFOLK => Some(GRUBFOLK_COLOR),
        _ => None,
    }
}

/// How far from a camp's post, or an item, the mouse still counts as on it,
/// in tiles.
pub const HOVER_TILES: f32 = 2.5;

/// A camp's marker mood; none once it is cleared.
pub fn mood_of(mood: Mood) -> Option<CampMood> {
    match mood {
        Mood::Asleep => Some(CampMood::Asleep),
        Mood::Awake => Some(CampMood::Awake),
        Mood::Home => Some(CampMood::Home),
        Mood::Cleared => None,
    }
}

/// An item's name and what it gives, as the hero panel shows it.
pub fn item_card(item: ItemId) -> Option<HeroItem<'static>> {
    let i = ITEMS.get(usize::from(item))?;
    Some(HeroItem {
        name: i.name,
        hp: i.hp,
        melee_percent: i.melee_percent,
        missile_percent: i.missile_percent,
        mend: i.mend,
    })
}

/// "1 creep" or "3 creeps".
fn creeps_text(n: u8) -> String {
    if n == 1 {
        "1 creep".to_string()
    } else {
        format!("{n} creeps")
    }
}

/// What the mouse on a camp's marker reads: the title, then its lines.
/// `master` is the name of the player its creeps serve (Foreclose).
pub fn camp_tip(camp: &CampView, master: Option<&str>) -> (String, Vec<String>) {
    let title = if camp.boss { "Boss camp" } else { "Creep camp" };
    let mut lines = vec![format!(
        "{}, loot {} Grub / {} Marrow",
        creeps_text(camp.regiments),
        camp.grub,
        camp.marrow
    )];
    if camp.prize > 0 {
        lines.push(format!("Prize: tier {} item", camp.prize));
    }
    if let Some(name) = master {
        lines.push(format!("Serving {name}"));
    }
    (title.to_string(), lines)
}

/// What the mouse on a dropped item reads: its name, then what it gives.
pub fn item_tip(item: ItemId) -> Option<(String, Vec<String>)> {
    let card = item_card(item)?;
    let mut lines = card.effects();
    lines.push("Walk your hero over it to take it".to_string());
    Some((card.name.to_string(), lines))
}

/// The news line for a camp cleared: the loot to the player who did it, or
/// just the news of who.
pub fn cleared_line(by_you: bool, who: &str, grub: u16, marrow: u16) -> String {
    if by_you {
        format!("You cleared a creep camp: +{grub} Grub, +{marrow} Marrow")
    } else {
        format!("{who} cleared a creep camp")
    }
}

/// The news line for the local hero taking an item.
pub fn took_line(hero: &str, item: &str) -> String {
    format!("Your hero {hero} took {item}")
}

/// The nearest of `spots` (an index and a place) to `p`, within
/// [`HOVER_TILES`].
pub fn nearest(spots: impl Iterator<Item = (usize, Vec2)>, p: Vec2) -> Option<usize> {
    spots
        .map(|(i, at)| (i, at.distance_squared(p)))
        .filter(|&(_, d)| d <= HOVER_TILES * HOVER_TILES)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Which camp, if any, the ground point `p` is on: its index among
/// `camps`, skipping cleared ones.
pub fn camp_at(camps: &[CampView], p: Vec2) -> Option<usize> {
    nearest(
        camps
            .iter()
            .enumerate()
            .filter(|(_, c)| c.mood != Mood::Cleared)
            .map(|(i, c)| (i, crate::from_fx_vec(c.at))),
        p,
    )
}

/// A dashed ring on the ground round a camp's post, in its mood's colour,
/// wider for a boss camp.
pub fn push_camp_ring(instances: &mut Vec<BoxInstance>, at: Vec2, mood: CampMood, boss: bool) {
    let radius = if boss { 3.2 } else { 1.8 };
    let [r, g, b] = mood.color();
    let dashes = if boss { 20 } else { 12 };
    for k in 0..dashes {
        let along = Vec2::from_angle(std::f32::consts::TAU * k as f32 / dashes as f32);
        instances.push(BoxInstance {
            pos: (at + along * radius).to_array(),
            facing: along.to_array(),
            size: [if boss { 0.7 } else { 0.5 }, 0.05, 0.14],
            color: [r, g, b, 255],
            lift: 0.01,
        });
    }
}

/// A small glowing marker where an item lies: a gem that bobs a little
/// (`time` in seconds) over a flat gold plate.
pub fn push_item_marker(instances: &mut Vec<BoxInstance>, at: Vec2, time: f32) {
    instances.push(BoxInstance {
        pos: at.to_array(),
        facing: [1.0, 0.0],
        size: [0.9, 0.05, 0.9],
        color: [235, 190, 60, 255],
        lift: 0.01,
    });
    let bob = 0.04 * (time * 2.5 + at.x + at.y).sin();
    // The box's alpha is its glow.
    instances.push(BoxInstance {
        pos: at.to_array(),
        facing: Vec2::from_angle(time).to_array(),
        size: [0.4, 0.4, 0.4],
        color: [255, 235, 140, 230],
        lift: 0.45 + bob,
    });
}

/// The items each hero carried at the last look, to see one taken.
#[derive(Clone, Debug, Default)]
pub struct ItemWatch {
    seen: Vec<(PlayerId, UnitId, [Option<ItemId>; SLOTS])>,
}

impl ItemWatch {
    /// Forget everything (a new match).
    pub fn reset(&mut self) {
        self.seen.clear();
    }

    /// Look at the heroes (owner, type, items) as they are now, and return
    /// each item a hero holds now that it did not at the last look. A hero
    /// first seen is only noted.
    pub fn look(
        &mut self,
        heroes: impl Iterator<Item = (PlayerId, UnitId, [Option<ItemId>; SLOTS])>,
    ) -> Vec<(PlayerId, UnitId, ItemId)> {
        let now: Vec<_> = heroes.collect();
        let mut took: Vec<(PlayerId, UnitId, ItemId)> = Vec::new();
        for &(owner, unit, items) in &now {
            let Some(&(_, _, before)) =
                self.seen.iter().find(|&&(o, u, _)| o == owner && u == unit)
            else {
                continue;
            };
            let count = |slots: &[Option<ItemId>; SLOTS], item| {
                slots.iter().flatten().filter(|&&i| i == item).count()
            };
            for item in items.into_iter().flatten() {
                let already = took.iter().filter(|&&t| t == (owner, unit, item)).count();
                if count(&items, item) > count(&before, item) + already {
                    took.push((owner, unit, item));
                }
            }
        }
        self.seen = now;
        took
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_fixed::{Fx, FxVec2};

    fn camp() -> CampView {
        CampView {
            at: FxVec2::default(),
            creeps: [None; 4],
            mood: Mood::Asleep,
            regiments: 3,
            hp: 100,
            grub: 40,
            marrow: 10,
            prize: 0,
            boss: false,
            cleared_by: None,
            master: None,
        }
    }

    #[test]
    fn the_creeps_and_the_grubfolk_have_colours_no_player_has() {
        let players = [
            [178, 38, 30],
            [104, 52, 140],
            [52, 160, 186],
            [214, 204, 170],
        ];
        assert_eq!(neutral_color(TITAN_SPAWN), Some(CREEP_COLOR));
        assert_eq!(neutral_color(GRUBFOLK), Some(GRUBFOLK_COLOR));
        assert_eq!(neutral_color(0), None);
        assert!(!players.contains(&CREEP_COLOR) && !players.contains(&GRUBFOLK_COLOR));
        assert_ne!(CREEP_COLOR, GRUBFOLK_COLOR);
    }

    #[test]
    fn a_camps_tip_names_its_creeps_loot_prize_and_master() {
        let (title, lines) = camp_tip(&camp(), None);
        assert_eq!(title, "Creep camp");
        assert_eq!(lines, ["3 creeps, loot 40 Grub / 10 Marrow"]);
        let boss = CampView {
            boss: true,
            prize: 2,
            regiments: 1,
            master: Some(1),
            ..camp()
        };
        let (title, lines) = camp_tip(&boss, Some("Brood"));
        assert_eq!(title, "Boss camp");
        assert_eq!(
            lines,
            [
                "1 creep, loot 40 Grub / 10 Marrow",
                "Prize: tier 2 item",
                "Serving Brood"
            ]
        );
    }

    #[test]
    fn an_items_tip_gives_its_name_and_effects() {
        let (name, lines) = item_tip(0).unwrap();
        assert_eq!(name, ITEMS[0].name);
        assert_eq!(lines[0], "+45 hit points");
        assert!(item_tip(200).is_none());
        // Every item says what it gives.
        for id in 0..ITEMS.len() {
            assert!(!item_card(id as ItemId).unwrap().effects().is_empty());
        }
    }

    #[test]
    fn the_news_lines_read_as_asked() {
        assert_eq!(
            cleared_line(true, "Ember", 40, 10),
            "You cleared a creep camp: +40 Grub, +10 Marrow"
        );
        assert_eq!(
            cleared_line(false, "Ember", 40, 10),
            "Ember cleared a creep camp"
        );
        assert_eq!(
            took_line("The Daimyo", "Gutworm Charm"),
            "Your hero The Daimyo took Gutworm Charm"
        );
    }

    #[test]
    fn a_cleared_camp_has_no_marker_and_the_rest_wear_their_mood() {
        assert_eq!(mood_of(Mood::Cleared), None);
        assert_eq!(mood_of(Mood::Awake), Some(CampMood::Awake));
        let mut rings = Vec::new();
        push_camp_ring(&mut rings, Vec2::ZERO, CampMood::Awake, false);
        let small = rings.len();
        push_camp_ring(&mut rings, Vec2::ZERO, CampMood::Awake, true);
        assert!(rings.len() - small > small, "a boss ring is bigger");
        assert!(
            rings
                .iter()
                .all(|b| b.color[..3] == CampMood::Awake.color())
        );
    }

    #[test]
    fn the_mouse_finds_the_nearest_live_camp_within_reach() {
        let at = |x: i32| FxVec2::new(Fx::from_int(x), Fx::from_int(10));
        let camps = [
            CampView {
                at: at(10),
                mood: Mood::Cleared,
                ..camp()
            },
            CampView {
                at: at(30),
                ..camp()
            },
            CampView {
                at: at(31),
                ..camp()
            },
        ];
        assert_eq!(camp_at(&camps, Vec2::new(10.0, 10.0)), None, "cleared");
        assert_eq!(camp_at(&camps, Vec2::new(30.8, 10.0)), Some(2));
        assert_eq!(camp_at(&camps, Vec2::new(40.0, 10.0)), None);
    }

    #[test]
    fn a_hero_taking_an_item_is_noticed_once() {
        let mut w = ItemWatch::default();
        let hero = |items| std::iter::once((0, 5, items));
        assert!(w.look(hero([None; 3])).is_empty(), "first look");
        assert_eq!(w.look(hero([Some(4), None, None])), [(0, 5, 4)]);
        assert!(w.look(hero([Some(4), None, None])).is_empty(), "no change");
        // A second of the same kind is a second taking.
        assert_eq!(w.look(hero([Some(4), Some(4), None])), [(0, 5, 4)]);
        // Giving one up is not news.
        assert!(w.look(hero([Some(4), None, None])).is_empty());
        w.reset();
        assert!(w.look(hero([Some(4), None, None])).is_empty());
    }
}
