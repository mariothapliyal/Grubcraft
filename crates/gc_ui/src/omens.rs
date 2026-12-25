//! The Omens a Conquest match can be played under (docs/55-omens.md): their
//! names and what the lobby and the loading screen say of them. What each
//! does to a match is the game's (`gc_game::omens`).

use serde::{Deserialize, Serialize};

/// One thing that is different about tonight's match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Omen {
    LongNight,
    HungryRivers,
    DryYear,
    HeavyBreath,
    RestlessTitan,
    FreeYear,
    OldFriends,
    Hunt,
}

impl Omen {
    pub const ALL: [Omen; 8] = [
        Omen::LongNight,
        Omen::HungryRivers,
        Omen::DryYear,
        Omen::HeavyBreath,
        Omen::RestlessTitan,
        Omen::FreeYear,
        Omen::OldFriends,
        Omen::Hunt,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Omen::LongNight => "Long Night",
            Omen::HungryRivers => "Hungry Rivers",
            Omen::DryYear => "Dry Year",
            Omen::HeavyBreath => "Heavy Breath",
            Omen::RestlessTitan => "Restless Titan",
            Omen::FreeYear => "Free Year",
            Omen::OldFriends => "Old Friends",
            Omen::Hunt => "The Hunt",
        }
    }

    /// What it means for a player, in a line or two.
    pub fn tells(self) -> &'static str {
        match self {
            Omen::LongNight => {
                "The sun never rises. Troops see less far; torches help, and give them away."
            }
            Omen::HungryRivers => {
                "Spring all match, and rain without end. When the fords drown, bridges are the only way over."
            }
            Omen::DryYear => {
                "Summer all match, and no rain. Deep water can be waded at the summer fords, and woods burn fast."
            }
            Omen::HeavyBreath => {
                "The Titan breathes out: thick Gut Fog drifts over the low ground."
            }
            Omen::RestlessTitan => {
                "The Tremors come early, and more often. Be ready when the ground opens."
            }
            Omen::FreeYear => "Every mercenary company asks half its price and half its upkeep.",
            Omen::OldFriends => "Every hamlet starts out Friendly to all of you.",
            Omen::Hunt => "The camps are stronger, and pay better.",
        }
    }
}

/// The host's choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OmenSetting {
    #[default]
    None,
    /// One of those that fit the map, by the map's seed.
    ByLot,
    Is(Omen),
}

impl OmenSetting {
    pub const ALL: [OmenSetting; 10] = {
        let mut all = [OmenSetting::None; 10];
        all[1] = OmenSetting::ByLot;
        let mut k = 0;
        while k < Omen::ALL.len() {
            all[k + 2] = OmenSetting::Is(Omen::ALL[k]);
            k += 1;
        }
        all
    };

    /// What the lobby says of it, in one line (nothing with none).
    pub fn brief(self) -> &'static str {
        match self {
            OmenSetting::None => "",
            OmenSetting::ByLot => "One that suits the map, told as the match loads.",
            OmenSetting::Is(omen) => match omen {
                Omen::LongNight => "Dark all match: troops see less far.",
                Omen::HungryRivers => "Rain all match: fords drown, bridges count.",
                Omen::DryYear => "Summer all match: fords open, woods burn.",
                Omen::HeavyBreath => "Thick Gut Fog drifts over the low ground.",
                Omen::RestlessTitan => "The Tremors come early, and more often.",
                Omen::FreeYear => "Mercenary companies at half their price.",
                Omen::OldFriends => "Every hamlet starts out Friendly.",
                Omen::Hunt => "Stronger camps that pay better.",
            },
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            OmenSetting::None => "None",
            OmenSetting::ByLot => "By lot",
            OmenSetting::Is(omen) => omen.name(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::text_width;

    #[test]
    fn the_lobby_lists_each_once_and_its_line_fits() {
        for (k, a) in OmenSetting::ALL.iter().enumerate() {
            assert!(OmenSetting::ALL[..k].iter().all(|b| b.name() != a.name()));
            // The room beside the map's picture, left of the time of day.
            let wide = text_width(a.brief(), 1);
            assert!(wide <= 400, "{}: {wide} wide", a.name());
        }
        assert_eq!(OmenSetting::default(), OmenSetting::None);
    }
}
