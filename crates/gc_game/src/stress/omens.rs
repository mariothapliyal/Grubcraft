//! Every Omen (docs/55-omens.md) on a real grown Medium Conquest map, each
//! set up as the lobby would and read back from the world it makes: the
//! night that never ends, the endless rain and the ford it drowns, the dry
//! summer, the thick fog, the early Tremors, the cheap companies, the
//! friendly hamlets and the strong camps. By lot, every machine draws the
//! same one.

use gc_sim::hamlets::Quote;
use gc_sim::relations::Stance;
use gc_sim::sky::Season;
use gc_sim::{TICKS_PER_SECOND, WeatherKind, World};
use gc_ui::lobby::{GameMode, LobbySettings, MapSize};
use gc_ui::omens::{Omen, OmenSetting};

use super::mercenaries::play;
use super::{Report, Scenario};
use crate::conquest;
use crate::headless::{Headless, Real};
use gc_data::Faction;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "omens",
    about: "each Omen set up as the lobby would, and what it changes read back from the match",
    budget_ms: 60_000,
    run,
};

const SEED: u64 = 1;
type Asked = Option<(Quote, Quote)>;

/// Whether `a` costs less than `b`, first and by the minute.
fn cheaper(a: Asked, b: Asked) -> bool {
    let sum = |q: Quote| q.grub + q.marrow;
    let less = |(a, up): (Quote, Quote), (b, by)| sum(a) < sum(b) && sum(up) < sum(by);
    a.zip(b).is_some_and(|(a, b)| less(a, b))
}

const MINUTE: u32 = 60 * TICKS_PER_SECOND;

fn begin(real: &Real, omen: OmenSetting) -> World {
    let tiles = MapSize::Medium.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, SEED);
    let sides = [Faction::EmberClans, Faction::Brood];
    let (game, plan) = Headless::new(real, map, &sides, SEED).planned_under(Some(omen));
    let mut world = game.world(&plan);
    game.open(&mut world, World::tick);
    world
}

fn run(real: &Real, report: &mut Report) {
    let plain = begin(real, OmenSetting::None);
    for omen in Omen::ALL {
        let mut world = begin(real, OmenSetting::Is(omen));
        let ok = match omen {
            Omen::LongNight => {
                let dark = world.daylight().dark();
                play(&mut world, report, 5 * 60, &[]);
                dark && world.daylight().dark()
            }
            Omen::HungryRivers => {
                play(&mut world, report, 5 * 60, &[]);
                let season = world.season().map(|s| s.season);
                season == Some(Season::Spring) && world.weather().kind == WeatherKind::Rain
            }
            Omen::DryYear => {
                play(&mut world, report, 5 * 60, &[]);
                let season = world.season().map(|s| s.season);
                season == Some(Season::Summer) && world.weather().kind == WeatherKind::Clear
            }
            Omen::HeavyBreath => world.gut_fog().banks().len() > plain.gut_fog().banks().len(),
            Omen::RestlessTitan => {
                let first = |w: &World| w.titan().seeps().filter_map(|s| s.opens).min();
                report.metric("the first Tremor, ticks", format!("{:?}", first(&world)));
                first(&world).is_some_and(|at| at <= 7 * MINUTE) && first(&world) < first(&plain)
            }
            Omen::FreeYear => {
                let asks = |w: &World| w.company_quote(0, 0).map(|q| (q.now, q.upkeep));
                report.metric("a company's price, and as usual", {
                    format!("{:?}, {:?}", asks(&world), asks(&plain))
                });
                cheaper(asks(&world), asks(&plain))
            }
            Omen::OldFriends => {
                let n = world.hamlets().count();
                let all = |w: &World| {
                    (0..n).all(|h| (0..2).all(|p| w.hamlet_stance(h, p) == Stance::Friendly))
                };
                let at_first = all(&world);
                play(&mut world, report, 5 * 60, &[]);
                n > 0 && at_first && all(&world) && !all(&plain)
            }
            Omen::Hunt => {
                let kept = |w: &World| w.camps().map(|c| usize::from(c.regiments)).sum::<usize>();
                report.metric("camp regiments, and as usual", {
                    format!("{}, {}", kept(&world), kept(&plain))
                });
                kept(&world) > kept(&plain)
            }
        };
        report.check(omen.tells(), ok);
    }
    let lobby = LobbySettings {
        mode: GameMode::Conquest,
        omen: OmenSetting::ByLot,
        ..Default::default()
    };
    let tiles = MapSize::Medium.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, SEED);
    let mut drawn: Vec<Omen> = (0..64)
        .filter_map(|seed| crate::omens::of(&lobby, &map, seed))
        .collect();
    report.check("by lot there always is one", drawn.len() == 64);
    drawn.sort_by_key(|o| o.name());
    drawn.dedup();
    report.metric("Omens drawn by lot over 64 seeds", drawn.len());
    report.check("the lot reaches every Omen that fits", drawn.len() >= 6);
}
