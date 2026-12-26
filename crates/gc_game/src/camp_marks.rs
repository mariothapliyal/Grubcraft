//! Creep camps and dropped items on screen: the neutral colours, the marker
//! at each camp's post and where an item lies, their tooltips, and the news
//! lines for a camp cleared and an item taken. All of it is read from the
//! world; none of it changes play.

use gc_render::BoxInstance;
use gc_sim::camps::{CampView, Mood};
use gc_sim::items::{ITEMS, ItemId};
use gc_sim::{GRUBFOLK, PlayerId, TITAN_SPAWN};
use gc_ui::conquest::CampMood;
use gc_ui::hero::HeroItem;
use glam::Vec2;

use crate::art::Art;
use crate::buildings::plural;
use crate::props::{self, Prop};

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
    format!("{n} {}", plural(usize::from(n), "creep", "creeps"))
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
    if by_you && (grub, marrow) != (0, 0) {
        format!("You cleared a creep camp: +{grub} Grub, +{marrow} Marrow")
    } else if by_you {
        "You cleared a creep camp".to_string()
    } else {
        format!("{who} cleared a creep camp")
    }
}

/// The news line for the local hero taking an item.
pub fn took_line(hero: &str, item: &str) -> String {
    format!("Your hero {hero} took {item}")
}

/// The nearest of `spots` (an index and a place) to `p`, within `radius`
/// tiles.
pub fn nearest(spots: impl Iterator<Item = (usize, Vec2)>, p: Vec2, radius: f32) -> Option<usize> {
    spots
        .map(|(i, at)| (i, at.distance_squared(p)))
        .filter(|&(_, d)| d <= radius * radius)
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
        HOVER_TILES,
    )
}

/// The camps as the viewer last saw them. The world's live camps give away
/// an army under fog (a camp going red, or losing creeps), so the minimap,
/// the rings and the tooltip read this instead: a camp in sight copies the
/// live view, one out of sight keeps what was last seen, and one never seen
/// shows as it was laid out.
#[derive(Clone, Default)]
pub struct CampMemory {
    views: Vec<CampView>,
}

impl CampMemory {
    /// Forget everything (a new match).
    pub fn reset(&mut self) {
        self.views.clear();
    }

    /// Take in the live camps, `seen` saying whether a camp's post is in
    /// sight.
    pub fn update(
        &mut self,
        live: impl Iterator<Item = CampView>,
        seen: impl Fn(&CampView) -> bool,
    ) {
        for (k, c) in live.enumerate() {
            let now = if seen(&c) {
                c
            } else if let Some(&last) = self.views.get(k) {
                last
            } else {
                CampView {
                    mood: Mood::Asleep,
                    regiments: c.creeps.iter().flatten().count() as u8,
                    master: None,
                    cleared_by: None,
                    ..c
                }
            };
            match self.views.get_mut(k) {
                Some(v) => *v = now,
                None => self.views.push(now),
            }
        }
    }

    /// The camps as last seen, in the world's order.
    pub fn views(&self) -> &[CampView] {
        &self.views
    }
}

/// A dashed ring on the ground, `dashes` dashes of `size` (length, height,
/// width) round `centre` at `radius`, each lying along the ring.
pub fn push_dashed_ring(
    instances: &mut Vec<BoxInstance>,
    centre: Vec2,
    radius: f32,
    dashes: usize,
    size: [f32; 3],
    [r, g, b]: [u8; 3],
) {
    // Fine painted strokes in the realistic look, where a block would stand
    // out as one, and none in a picture without the interface.
    let real = gc_render::Renderer::realistic();
    if real && crate::dev_views::bare() {
        return;
    }
    let (size, glow) = if real {
        ([size[0], 0.02, size[2] * 0.45], 110)
    } else {
        (size, 255)
    };
    for k in 0..dashes {
        let along = Vec2::from_angle(std::f32::consts::TAU * k as f32 / dashes as f32);
        instances.push(BoxInstance {
            pos: (centre + along * radius).to_array(),
            facing: along.to_array(),
            size,
            color: [r, g, b, glow],
            lift: 0.01,
        });
    }
}

/// A dashed ring on the ground round a camp's post, in its mood's colour,
/// wider for a boss camp.
pub fn push_camp_ring(instances: &mut Vec<BoxInstance>, at: Vec2, mood: CampMood, boss: bool) {
    let (radius, dashes, length) = if boss { (3.2, 20, 0.7) } else { (1.8, 12, 0.5) };
    push_dashed_ring(
        instances,
        at,
        radius,
        dashes,
        [length, 0.05, 0.14],
        mood.color(),
    );
}

/// A small glowing marker where an item lies: a gem that bobs a little
/// (`time` in seconds) over a flat gold plate. With the item model in
/// `art` (and the ground's height there) it bobs and turns in their place.
pub fn push_item_marker(
    instances: &mut Vec<BoxInstance>,
    art: Option<(&mut Art, f32)>,
    at: Vec2,
    time: f32,
) {
    let bob = 0.04 * (time * 2.5 + at.x + at.y).sin();
    if let Some((art, ground)) = art
        && let Some(model) = art.props.item
    {
        let prop = Prop {
            facing: Vec2::from_angle(time),
            lift: 0.05 + bob,
            ..Prop::at(at)
        };
        if props::put(art, model, prop, ground) {
            return;
        }
    }
    instances.push(BoxInstance {
        pos: at.to_array(),
        facing: [1.0, 0.0],
        size: [0.9, 0.05, 0.9],
        color: [235, 190, 60, 255],
        lift: 0.01,
    });
    // The box's alpha is its glow.
    instances.push(BoxInstance {
        pos: at.to_array(),
        facing: Vec2::from_angle(time).to_array(),
        size: [0.4, 0.4, 0.4],
        color: [255, 235, 140, 230],
        lift: 0.45 + bob,
    });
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
        assert_eq!(cleared_line(true, "", 0, 0), "You cleared a creep camp");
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
    fn a_camp_out_of_sight_keeps_what_was_last_seen() {
        let at = |x: i32| FxVec2::new(Fx::from_int(x), Fx::from_int(10));
        let live = |mood, regiments, master| CampView {
            at: at(5),
            creeps: [Some(1), Some(1), None, None],
            mood,
            regiments,
            master,
            ..camp()
        };
        let mut memory = CampMemory::default();
        // Never seen: as laid out, whatever the live camp is doing.
        memory.update([live(Mood::Awake, 1, Some(2))].into_iter(), |_| false);
        let v = memory.views()[0];
        assert_eq!(
            (v.mood, v.regiments, v.master, v.cleared_by),
            (Mood::Asleep, 2, None, None)
        );
        // In sight: the live view.
        memory.update([live(Mood::Awake, 1, Some(2))].into_iter(), |_| true);
        let v = memory.views()[0];
        assert_eq!((v.mood, v.regiments, v.master), (Mood::Awake, 1, Some(2)));
        // Out of sight again: the last seen, not the live change.
        memory.update([live(Mood::Cleared, 0, None)].into_iter(), |_| false);
        let v = memory.views()[0];
        assert_eq!((v.mood, v.regiments, v.master), (Mood::Awake, 1, Some(2)));
        memory.reset();
        assert!(memory.views().is_empty());
    }
}
