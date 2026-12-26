//! Research in words (docs/51-research.md): a study's name, what it does
//! with the simulation's own numbers, and what a regiment has of it.

use std::fmt::Write;

use gc_data::ResearchRecord;
use gc_sim::research::{
    ARMOUR_PERCENT, CHARGE_PERCENT, Effect, Lore, MARCH_PERCENT, MENDING_SECONDS, NERVE_BREAK,
    VOLLEYS_PERCENT, WALLS_PERCENT, WEAPONS_PERCENT,
};

/// What `r` does.
pub fn effect_of(r: &ResearchRecord) -> Effect {
    Effect::from_u8(r.effect).unwrap_or_default()
}

/// Its name, with the level if its line has levels: "Folded Steel 2".
pub fn title(name: &str, effect: Effect, level: u8) -> String {
    if effect.leveled() {
        format!("{name} {level}")
    } else {
        name.to_string()
    }
}

/// What every regiment of the side does with `effect` at `level`, as a
/// phrase. A level is counted from none, not added to the one before.
pub fn effect_words(effect: Effect, level: u8) -> String {
    let n = u32::from(level.max(1));
    match effect {
        Effect::Weapons => format!(
            "{}% more damage from blows and volleys",
            u32::from(WEAPONS_PERCENT) * n
        ),
        Effect::Armour => format!(
            "{}% less damage taken from blows, volleys and towers",
            u32::from(ARMOUR_PERCENT) * n
        ),
        Effect::Nerve => format!("breaking point {} lower", u32::from(NERVE_BREAK) * n),
        Effect::Charge => format!("charge bonus {CHARGE_PERCENT}% larger"),
        Effect::Volleys => {
            format!("bows, guns and glass reload {VOLLEYS_PERCENT}% sooner when shooting regiments")
        }
        Effect::March => format!("marches {MARCH_PERCENT}% faster"),
        Effect::Mending => format!(
            "out of a fight, resting wounded regain 1 hit point every {MENDING_SECONDS} s \
             (not on top of a healer's)"
        ),
        Effect::Walls => format!("{WALLS_PERCENT}% more damage to buildings"),
        Effect::Flanks => "hits to the side and rear add only half their extra damage".into(),
    }
}

/// The other study of `table` that study `i` shuts out, if it is one of a
/// pair to choose between.
pub fn rival(table: &[ResearchRecord], i: usize) -> Option<usize> {
    let r = table.get(i)?;
    table
        .iter()
        .enumerate()
        .position(|(k, o)| k != i && (o.building, o.line, o.level) == (r.building, r.line, r.level))
}

/// What a regiment's side has studied, in one short line ("Studied: weapons
/// 2, armour 1, volleys"); empty with nothing.
pub fn lore_line(lore: Lore) -> String {
    let mut out = String::new();
    for effect in Effect::ALL {
        let level = lore.level(effect);
        if level == 0 {
            continue;
        }
        out.push_str(if out.is_empty() { "Studied: " } else { ", " });
        out.push_str(match effect {
            Effect::Weapons => "weapons",
            Effect::Armour => "armour",
            Effect::Nerve => "nerve",
            Effect::Charge => "charge",
            Effect::Volleys => "volleys",
            Effect::March => "pace",
            Effect::Mending => "mending",
            Effect::Walls => "walls",
            Effect::Flanks => "flanks",
        });
        if effect.leveled() {
            let _ = write!(out, " {level}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_names_what_a_side_has_and_nothing_else() {
        assert_eq!(lore_line(Lore::default()), "");
        // Two bits for each leveled effect, then one for each other.
        let lore = Lore(2 | 1 << 2 | 1 << 7);
        assert_eq!(lore.level(Effect::Weapons), 2);
        assert_eq!(lore_line(lore), "Studied: weapons 2, armour 1, volleys");
    }

    #[test]
    fn levels_are_counted_from_none() {
        assert!(effect_words(Effect::Weapons, 3).starts_with("24% more damage"));
        assert!(effect_words(Effect::Armour, 2).starts_with("12% less"));
        assert_eq!(effect_words(Effect::Nerve, 2), "breaking point 6 lower");
    }

    #[test]
    fn each_tier_three_choice_has_one_rival() {
        let data = crate::data::load();
        let pairs = (0..data.research.len())
            .filter(|&i| rival(data.research, i).is_some())
            .count();
        assert_eq!(pairs, 8);
    }
}
