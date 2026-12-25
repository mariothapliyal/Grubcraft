//! What the menus remember between launches: the last Skirmish choices and
//! the last lobby this machine hosted. Kept in [`Settings`](crate::Settings).
//!
//! Choices are saved by their names, so a file from a newer or older build
//! never fails to load over one: a name this build does not know, or a
//! field the file lacks, gives the default.

use serde::{Deserialize, Serialize};

use crate::lobby::{
    AI_LEVELS, Budget, COLORS, DEFAULT_AI_LEVEL, Faction, FogSetting, GameMode, LobbySettings,
    LobbyState, MAX_PLAYERS, MapSize, Network, OnDrop, SiegeClock, SiegeFortress, SlotEdit,
    SlotKind, Tempo, TimeOfDay, Victory, WeatherSetting, YearSetting, maps_for,
};
use crate::omens::OmenSetting;

/// The choice in `all` whose name is `name`, else `default`.
fn named<T: Copy>(all: &[T], name_of: fn(T) -> &'static str, name: &str, default: T) -> T {
    all.iter()
        .copied()
        .find(|&v| name_of(v) == name)
        .unwrap_or(default)
}

/// The last Skirmish screen's choices.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkirmishMemory {
    /// Computer players against you, 1 to 5.
    pub opponents: u8,
    /// Computer players on your side.
    pub allies: u8,
    /// Every computer player's level, an index into [`AI_LEVELS`].
    pub level: u8,
    /// The Conquest map's name; empty for the default.
    pub map: String,
}

impl Default for SkirmishMemory {
    fn default() -> Self {
        SkirmishMemory {
            opponents: 1,
            allies: 0,
            level: DEFAULT_AI_LEVEL,
            map: String::new(),
        }
    }
}

impl SkirmishMemory {
    /// Fix anything out of range: one to five opponents, and no more
    /// players than a match holds.
    pub fn sanitize(&mut self) {
        let most = MAX_PLAYERS as u8 - 1;
        self.opponents = self.opponents.clamp(1, most);
        self.allies = self.allies.min(most - self.opponents);
        self.level = self.level.min(AI_LEVELS.len() as u8 - 1);
    }
}

/// One computer player in the last lobby hosted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedAi {
    /// Its row in the lobby.
    pub slot: u8,
    pub faction: String,
    pub color: u8,
    pub team: u8,
    pub level: u8,
}

/// The match rules of the last lobby hosted, by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedRules {
    pub mode: String,
    pub map: String,
    pub map_seed: u64,
    pub tempo: String,
    pub victory: String,
    pub on_drop: String,
    /// A Field Battle's points.
    pub points: u32,
    pub map_size: String,
    pub champions: bool,
    pub time_of_day: String,
    pub weather: String,
    pub seasons: String,
    pub titan_events: bool,
    pub gut_fog: String,
    pub omen: String,
    pub siege_clock: String,
    pub siege_fortress: String,
    pub play_both: bool,
}

impl Default for SavedRules {
    fn default() -> Self {
        SavedRules::of(&hosted_default())
    }
}

/// The rules a lobby opens on when this machine has never hosted one:
/// Conquest, and everything else as [`LobbySettings`] has it.
pub fn hosted_default() -> LobbySettings {
    let mut s = LobbySettings::default();
    s.set_mode(GameMode::Conquest);
    s
}

impl SavedRules {
    pub fn of(s: &LobbySettings) -> SavedRules {
        SavedRules {
            mode: s.mode.name().into(),
            map: s.map_name().into(),
            map_seed: s.map_seed,
            tempo: s.tempo.name().into(),
            victory: s.victory.name().into(),
            on_drop: s.on_drop.name().into(),
            points: s.budget.points(),
            map_size: s.map_size.name().into(),
            champions: s.champions,
            time_of_day: s.time_of_day.name().into(),
            weather: s.weather.name().into(),
            seasons: s.seasons.name().into(),
            titan_events: s.titan_events,
            gut_fog: s.gut_fog.name().into(),
            omen: s.omen.name().into(),
            siege_clock: s.siege_clock.name().into(),
            siege_fortress: s.siege_fortress.name().into(),
            play_both: s.play_both,
        }
    }

    /// The lobby settings these name.
    pub fn settings(&self) -> LobbySettings {
        let d = hosted_default();
        let mode = named(&GameMode::ALL, GameMode::name, &self.mode, d.mode);
        let mut s = d.clone();
        s.set_mode(mode);
        if let Some(map) = maps_for(mode).iter().position(|&m| m == self.map) {
            s.map = map;
        }
        s.map_seed = self.map_seed;
        s.tempo = named(&Tempo::ALL, Tempo::name, &self.tempo, d.tempo);
        s.victory = named(&Victory::ALL, Victory::name, &self.victory, d.victory);
        s.on_drop = named(&OnDrop::ALL, OnDrop::name, &self.on_drop, d.on_drop);
        s.budget = (Budget::ALL.into_iter())
            .find(|b| b.points() == self.points)
            .unwrap_or(d.budget);
        s.map_size = named(&MapSize::ALL, MapSize::name, &self.map_size, d.map_size);
        s.champions = self.champions;
        s.time_of_day = named(
            &TimeOfDay::ALL,
            TimeOfDay::name,
            &self.time_of_day,
            d.time_of_day,
        );
        s.weather = named(
            &WeatherSetting::ALL,
            WeatherSetting::name,
            &self.weather,
            d.weather,
        );
        s.seasons = named(
            &YearSetting::ALL,
            YearSetting::name,
            &self.seasons,
            d.seasons,
        );
        s.titan_events = self.titan_events;
        s.gut_fog = named(&FogSetting::ALL, FogSetting::name, &self.gut_fog, d.gut_fog);
        s.omen = named(&OmenSetting::ALL, OmenSetting::name, &self.omen, d.omen);
        s.siege_clock = named(
            &SiegeClock::ALL,
            SiegeClock::name,
            &self.siege_clock,
            d.siege_clock,
        );
        s.siege_fortress = named(
            &SiegeFortress::ALL,
            SiegeFortress::name,
            &self.siege_fortress,
            d.siege_fortress,
        );
        s.play_both = self.play_both;
        s
    }
}

/// The last lobby this machine hosted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HostMemory {
    pub rules: SavedRules,
    pub computers: Vec<SavedAi>,
}

impl HostMemory {
    /// What to remember of `lobby`, hosted here.
    pub fn of(lobby: &LobbyState) -> HostMemory {
        let computers = (lobby.slots.iter().enumerate())
            .filter(|(_, s)| s.kind == SlotKind::Ai)
            .map(|(i, s)| SavedAi {
                slot: i as u8,
                faction: s.faction.name().into(),
                color: s.color,
                team: s.team,
                level: s.ai_level,
            })
            .collect();
        HostMemory {
            rules: SavedRules::of(&lobby.settings),
            computers,
        }
    }

    /// Seat the computer players again in a lobby just opened.
    pub fn seat<N: Network>(&self, net: &mut N) {
        for ai in &self.computers {
            let i = usize::from(ai.slot);
            if i == 0 || i >= MAX_PLAYERS {
                continue;
            }
            net.edit_slot(i, SlotEdit::Kind(SlotKind::Ai));
            let faction = named(&Faction::ALL, Faction::name, &ai.faction, Faction::ALL[0]);
            net.edit_slot(i, SlotEdit::Faction(faction));
            net.edit_slot(i, SlotEdit::Team(ai.team));
            net.edit_slot(i, SlotEdit::Color(ai.color % COLORS));
            net.edit_slot(i, SlotEdit::AiLevel(ai.level));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lobby::{LocalNetwork, Profile};

    fn me() -> Profile {
        Profile {
            name: "Alex".into(),
            color: 0,
            faction: Faction::Brood,
            version: "t".into(),
            pass: 0,
        }
    }

    #[test]
    fn a_lobby_is_remembered_whole() {
        let mut net = LocalNetwork::new();
        net.host(&me(), hosted_default(), "").unwrap();
        let mut s = hosted_default();
        s.set_mode(GameMode::Siege);
        s.map_seed = 77;
        s.tempo = Tempo::ALL[2];
        s.champions = false;
        s.titan_events = false;
        s.play_both = true;
        net.edit_settings(s.clone());
        net.edit_slot(2, SlotEdit::Kind(SlotKind::Ai));
        net.edit_slot(2, SlotEdit::Faction(Faction::Choir));
        net.edit_slot(2, SlotEdit::Team(3));
        net.edit_slot(2, SlotEdit::AiLevel(3));
        let memory = HostMemory::of(net.lobby().unwrap());
        assert_eq!(memory.rules.settings(), s);
        let mut again = LocalNetwork::new();
        again.host(&me(), memory.rules.settings(), "").unwrap();
        memory.seat(&mut again);
        assert_eq!(HostMemory::of(again.lobby().unwrap()), memory);
    }

    #[test]
    fn a_new_host_opens_on_conquest_and_unknown_names_give_defaults() {
        assert_eq!(
            HostMemory::default().rules.settings().mode,
            GameMode::Conquest
        );
        let odd = SavedRules {
            mode: "Capture the Flag".into(),
            map: "Nowhere".into(),
            tempo: "Glacial".into(),
            ..SavedRules::default()
        };
        let s = odd.settings();
        assert_eq!(s.mode, GameMode::Conquest);
        assert_eq!(s.map, hosted_default().map);
        assert_eq!(s.tempo, Tempo::Standard);
    }
}
