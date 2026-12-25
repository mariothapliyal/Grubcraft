//! What a Siege's holdings are called (docs/48-siege.md, "Presentation").
//! A story map names them itself (its holdings' `label`); a fortress laid on
//! other land is named from the land, so the same layout always gets the
//! same names. The simulation knows holdings only by where they are.

use gc_map::def::{BeatDef, SiegeDef};
use gc_sim::siege::{Holding, HoldingKind};
use glam::Vec2;

use crate::from_fx_vec;

/// How far, in tiles, a holding may stand from where its map writes it.
const WRITTEN_REACH: f32 = 2.0;

/// The name the map writes for `holding`: its holding's label there, or for
/// a hut laid where none is written, its hidden way's.
fn written_name(def: &SiegeDef, holding: &Holding) -> Option<String> {
    let at = from_fx_vec(holding.at);
    let away = |(x, y): (i32, i32)| at.distance(Vec2::new(x as f32, y as f32));
    let near = (def.holdings.iter())
        .filter(|h| !h.label.is_empty() && away(h.at) <= WRITTEN_REACH)
        .min_by(|a, b| away(a.at).total_cmp(&away(b.at)));
    if let Some(h) = near {
        return Some(h.label.clone());
    }
    def.beats.iter().find_map(|b| match b {
        BeatDef::HiddenWay { route, hut } if away(*hut) <= WRITTEN_REACH => Some(route.clone()),
        _ => None,
    })
}

/// The compass side `at` lies on from `from` (north is up the map).
fn side_of(at: Vec2, from: Vec2) -> &'static str {
    let d = at - from;
    if d.x.abs() > d.y.abs() {
        if d.x > 0.0 { "East" } else { "West" }
    } else if d.y >= 0.0 {
        "South"
    } else {
        "North"
    }
}

/// The word for a holding by what it is, and for plain ground by its act.
fn noun(h: &Holding) -> &'static str {
    match h.kind {
        HoldingKind::Beacon => "Beacon",
        HoldingKind::Hut { .. } => "Hut",
        HoldingKind::Dam { .. } => "Dam",
        HoldingKind::Ground => match h.act {
            0 | 1 => "Field",
            2 => "Yard",
            _ => "Court",
        },
    }
}

/// Names from the land for every holding: "The Keep" for the last
/// objective, a lone beacon, hut or dam by its kind, else the side of the
/// keep it lies on ("The South Field"), told apart where two would match by
/// how near the keep they are.
fn land_names(holdings: &[Holding]) -> Vec<String> {
    let at = |i: usize| from_fx_vec(holdings[i].at);
    let keep = (holdings.iter().position(|h| h.last)).map_or_else(
        || (0..holdings.len()).map(at).sum::<Vec2>() / holdings.len().max(1) as f32,
        at,
    );
    // Each name's side ("" for none) and noun.
    let parts: Vec<Option<(&str, &str)>> = (holdings.iter().enumerate())
        .map(|(i, h)| {
            (!h.last).then(|| {
                let lone = h.kind != HoldingKind::Ground
                    && (holdings.iter())
                        .filter(|o| !o.last && noun(o) == noun(h))
                        .count()
                        == 1;
                (if lone { "" } else { side_of(at(i), keep) }, noun(h))
            })
        })
        .collect();
    let words = |w: &[&str]| {
        let mut name = "The".to_string();
        for part in w.iter().filter(|p| !p.is_empty()) {
            name.push(' ');
            name.push_str(part);
        }
        name
    };
    (parts.iter().enumerate())
        .map(|(i, p)| {
            let Some((side, noun)) = *p else {
                return "The Keep".to_string();
            };
            let mut alike: Vec<usize> = (0..parts.len()).filter(|&k| parts[k] == *p).collect();
            // Nearest the keep first; ties by where they stand.
            alike.sort_by(|&a, &b| {
                let key = |k: usize| (at(k).distance(keep), at(k).x, at(k).y);
                let (a, b) = (key(a), key(b));
                (a.0.total_cmp(&b.0))
                    .then(a.1.total_cmp(&b.1))
                    .then(a.2.total_cmp(&b.2))
            });
            let rank = alike.iter().position(|&k| k == i).unwrap_or(0);
            let told: &[&str] = match alike.len() {
                1 => &[""],
                2 => &["Near", "Far"],
                3 => &["Near", "Middle", "Far"],
                _ => &[
                    "First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth",
                ],
            };
            words(&[told[rank.min(told.len() - 1)], side, noun])
        })
        .collect()
}

/// The names of `holdings`, in their own order: the story map's (`def`)
/// where it writes one, else from the land. No two are the same.
pub fn holding_names(holdings: &[Holding], def: Option<&SiegeDef>) -> Vec<String> {
    let mut names: Vec<String> = (land_names(holdings).into_iter().zip(holdings))
        .map(|(land, h)| def.and_then(|d| written_name(d, h)).unwrap_or(land))
        .collect();
    for i in 1..names.len() {
        let before = names[..i].iter().filter(|n| **n == names[i]).count();
        if before > 0 {
            names[i] = format!("{} {}", names[i], before + 1);
        }
    }
    names
}

/// `name` as it reads inside a sentence: "the Old Wall".
pub fn mid(name: &str) -> String {
    match name.strip_prefix("The ") {
        Some(rest) => format!("the {rest}"),
        None => name.to_string(),
    }
}

/// `text` with its first letter a capital, for a name that opens a sentence.
pub fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_ascii_uppercase().to_string() + chars.as_str()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_fixed::FxVec2;

    fn holding(x: i32, y: i32, act: u8, last: bool, kind: HoldingKind) -> Holding {
        Holding {
            at: FxVec2::from_ints(x, y),
            act,
            last,
            adds_time: false,
            holder: None,
            since: 0,
            taking: None,
            taken_once: false,
            kind,
            dam_at: None,
            locked: false,
        }
    }

    #[test]
    fn a_fortress_is_named_from_its_land() {
        let ground = HoldingKind::Ground;
        let hs = [
            holding(100, 200, 1, false, ground),
            holding(130, 100, 2, false, ground),
            holding(100, 100, 3, true, ground),
            holding(20, 110, 1, false, HoldingKind::Beacon),
        ];
        assert_eq!(
            holding_names(&hs, None),
            ["The South Field", "The East Yard", "The Keep", "The Beacon"]
        );
    }

    #[test]
    fn two_on_one_side_are_near_and_far() {
        let ground = HoldingKind::Ground;
        let mut hs = vec![
            holding(100, 300, 1, false, ground),
            holding(100, 200, 1, false, ground),
            holding(100, 100, 3, true, ground),
        ];
        assert_eq!(
            holding_names(&hs, None)[..2],
            ["The Far South Field", "The Near South Field"]
        );
        hs.insert(0, holding(100, 250, 1, false, ground));
        assert_eq!(
            holding_names(&hs, None)[..3],
            [
                "The Middle South Field",
                "The Far South Field",
                "The Near South Field"
            ]
        );
    }

    #[test]
    fn a_story_map_names_its_own_and_every_one_of_them() {
        for &(file, _) in gc_map::SIEGE_MAPS {
            let map = gc_map::siege_map(file).expect("a siege map");
            let def = map.siege.as_ref().expect("a siege block");
            let hs: Vec<Holding> = (def.holdings.iter())
                .map(|h| holding(h.at.0, h.at.1, h.act, h.last, HoldingKind::Ground))
                .collect();
            let names = holding_names(&hs, Some(def));
            for (name, written) in names.iter().zip(&def.holdings) {
                assert_eq!(name, &written.label);
                assert!(name.is_ascii(), "{name}");
            }
        }
    }

    #[test]
    fn a_name_reads_inside_a_sentence() {
        assert_eq!(mid("The Old Wall"), "the Old Wall");
        assert_eq!(mid("West Farm"), "West Farm");
        assert_eq!(capital("the Old Wall"), "The Old Wall");
    }
}
