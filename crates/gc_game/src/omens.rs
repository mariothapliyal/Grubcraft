//! What an Omen (docs/55-omens.md) does to a Conquest match: which one the
//! lobby's choice comes to on a map, and the sky and plan it is played with.
//! Every machine works it out for itself from the lobby's settings, the map
//! and the seed.

use gc_fixed::Pcg32;
use gc_match::battle;
use gc_replay::{ConquestRecord, SkyRecord};
use gc_sim::WeatherKind;
use gc_sim::gut_fog::GutFogLevel;
use gc_sim::sky::{at_hour, season_at, seasonal};
use gc_ui::lobby::{GameMode, LobbySettings};
use gc_ui::omens::{Omen, OmenSetting};

use gc_map::{Kind, Map};

/// How long a season lasts that is to last all match.
const ENDLESS: u32 = battle::SKY_TICKS;
/// The Restless Titan's Tremors, for 12, 24 and 36.
const TREMOR_MINUTES: [u32; 3] = [6, 14, 22];
/// What the companies ask in the Free Year, percent.
const COMPANY_PERCENT: u32 = 50;
/// What the hamlets start out thinking of everyone as Old Friends: past the
/// line of Friendly by the gap, so one small slight doesn't undo it.
const LIKING: i32 = 30 + gc_sim::relations::GAP;
/// What a camp pays in the Hunt, percent.
const SPOILS_PERCENT: u32 = 150;
/// The rain of the Hungry Rivers is at least this strong.
const RAIN: u8 = 120;

/// The Omen a match on `map` is played under, if any.
pub fn of(settings: &LobbySettings, map: &Map, seed: u64) -> Option<Omen> {
    if settings.mode != GameMode::Conquest {
        return None;
    }
    match settings.omen {
        OmenSetting::None => None,
        OmenSetting::Is(omen) => fits(omen, map).then_some(omen),
        OmenSetting::ByLot => {
            let all: Vec<Omen> = (Omen::ALL.into_iter()).filter(|&o| fits(o, map)).collect();
            let at = Pcg32::new(seed, 0x03E2).below(all.len() as u32) as usize;
            all.get(at).copied()
        }
    }
}

/// What the loading screen says of the Omen on `map`, name first; nothing
/// for a match that was to have none.
pub fn told(
    settings: &LobbySettings,
    map: &Map,
    seed: u64,
) -> Option<(&'static str, &'static str)> {
    if settings.mode != GameMode::Conquest {
        return None;
    }
    match (settings.omen, of(settings, map, seed)) {
        (OmenSetting::None, _) => None,
        (_, Some(omen)) => Some((omen.name(), omen.tells())),
        (chosen, None) => Some((
            chosen.name(),
            "This map has nothing for it to change, so the match has no Omen.",
        )),
    }
}

/// Whether `omen` changes anything on `map`.
pub fn fits(omen: Omen, map: &Map) -> bool {
    let has = |kinds: &[Kind]| map.objects.iter().any(|o| kinds.contains(&o.kind));
    match omen {
        Omen::LongNight | Omen::DryYear | Omen::HeavyBreath => true,
        Omen::HungryRivers => map.flow.iter().any(|&f| f != 0),
        Omen::RestlessTitan => has(&[Kind::Bloodseep]),
        Omen::FreeYear => crate::creeps::companies_on(map) > 0,
        Omen::OldFriends => has(&[Kind::Village, Kind::Town, Kind::Bazaar]),
        Omen::Hunt => has(&[Kind::CreepCamp, Kind::MarrowVein]),
    }
}

/// The sky of a match under `omen`: the lobby's, but for what it changes.
pub fn sky(settings: &LobbySettings, seed: u64, map: &Map, omen: Option<Omen>) -> SkyRecord {
    let mut sky = battle::sky_of(settings, seed, map);
    match omen {
        Some(Omen::LongNight) => {
            // The hour before dawn: dark by the rules, and still light
            // enough to play a whole match by.
            sky.start = at_hour(5, 30);
            sky.runs = false;
        }
        Some(Omen::HungryRivers) => {
            sky.year_ticks = 4 * ENDLESS;
            sky.spells = seasonal(seed, sky.year_ticks, ENDLESS);
            for s in &mut sky.spells {
                s.weather.kind = WeatherKind::Rain;
                s.weather.strength = s.weather.strength.max(RAIN);
                s.weather.cloud = s.weather.cloud.max(200);
            }
        }
        Some(Omen::DryYear) => {
            sky.year_ticks = 4 * ENDLESS;
            sky.year_from = ENDLESS;
            sky.spells = Vec::new();
            debug_assert!(
                season_at(sky.year_ticks, sky.year_from)
                    .is_some_and(|s| s.season == gc_sim::sky::Season::Summer)
            );
        }
        _ => {}
    }
    sky
}

/// Settings that bring an Omen about before the match is planned.
pub fn settle(land: &mut crate::conquest::LandOptions, omen: Option<Omen>) {
    match omen {
        Some(Omen::HeavyBreath) => land.gut_fog = GutFogLevel::Heavy,
        Some(Omen::RestlessTitan) => land.titan = true,
        _ => {}
    }
}

/// `plan` as `omen` changes it.
pub fn change(plan: &mut ConquestRecord, omen: Option<Omen>) {
    match omen {
        Some(Omen::RestlessTitan) => plan.omen.tremor_minutes = TREMOR_MINUTES,
        Some(Omen::FreeYear) => plan.omen.company_percent = COMPANY_PERCENT,
        Some(Omen::OldFriends) => plan.omen.hamlet_liking = LIKING,
        Some(Omen::Hunt) => {
            for camp in &mut plan.camps {
                // One more of its first creep where there is room (the Old
                // Mouth has company enough), and better spoils.
                let more = camp.creeps[0].filter(|_| !camp.boss);
                if let Some(room) = camp.creeps.iter_mut().find(|c| c.is_none()) {
                    *room = more;
                }
                let paid = |v: u16| (u32::from(v) * SPOILS_PERCENT / 100).min(u16::MAX.into());
                camp.grub = paid(camp.grub) as u16;
                camp.marrow = paid(camp.marrow) as u16;
                camp.prize = (camp.prize + 1).min(3);
            }
        }
        _ => {}
    }
}
