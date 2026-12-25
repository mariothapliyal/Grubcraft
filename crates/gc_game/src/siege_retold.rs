//! The Siege retold on the end screen (docs/48-siege.md, "Presentation"):
//! the chronicle's Siege moments, weighed, the best dozen of them set out
//! as sentences with their places' names, and a line on how it went.

use gc_match::chronicle::{SiegeFact, SiegeMoment};
use gc_sim::{PlayerId, TICKS_PER_SECOND, Verdict, Win};
use gc_ui::post_game::{SiegeTale, clock};
use glam::Vec2;

use crate::council_ui::fallen_line;
use crate::siege_names::{capital, mid};
use crate::{Running, from_fx_vec};

/// The most moments a retelling keeps, its ending among them.
pub const MOMENTS: usize = 12;

/// A holding as the retelling knows it.
pub struct Place {
    pub name: String,
    pub at: Vec2,
    pub act: u8,
    pub last: bool,
    /// Whether it is ground (and so counts towards an act).
    pub ground: bool,
}

/// What a retelling is made from.
pub struct Told<'a> {
    pub moments: &'a [SiegeMoment],
    pub places: &'a [Place],
    /// The attacking parties.
    pub attackers: u8,
    pub verdict: Option<Verdict>,
    /// Seconds left on the clock at the verdict, if there is a clock and
    /// it had not run out.
    pub left: Option<u32>,
}

impl Told<'_> {
    fn attacks(&self, p: PlayerId) -> bool {
        self.attackers & (1u8.checked_shl(u32::from(p)).unwrap_or(0)) != 0
    }

    /// The last objective's name, as it reads inside a sentence.
    fn keep(&self) -> String {
        (self.places.iter().find(|p| p.last))
            .map_or_else(|| "the Keep".to_string(), |p| mid(&p.name))
    }

    /// The name of the holding nearest a tile.
    fn near(&self, at: (i32, i32)) -> Option<String> {
        let at = Vec2::new(at.0 as f32, at.1 as f32);
        (self.places.iter())
            .min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at)))
            .map(|p| mid(&p.name))
    }

    /// Whether the attackers reached the last objective.
    fn entered(&self) -> bool {
        (self.moments.iter())
            .any(|m| matches!(m.fact, SiegeFact::KeepEntered | SiegeFact::LastMinute))
    }

    /// The moment's sentence and its weight. `before` are the moments
    /// ahead of it.
    fn sentence(&self, m: &SiegeMoment, before: &[SiegeMoment]) -> (String, u32) {
        match m.fact {
            SiegeFact::Taken { holding, by, from } => {
                let name = (self.places.get(usize::from(holding)))
                    .map_or_else(|| "A holding".to_string(), |p| p.name.clone());
                let inside = mid(&name);
                let taken_by_attackers = |m: &SiegeMoment| match m.fact {
                    SiegeFact::Taken { by, .. } => self.attacks(by),
                    _ => false,
                };
                // A hut off the ground (the hidden way's) is a small thing.
                let ground = |h: u8| self.places.get(usize::from(h)).is_some_and(|p| p.ground);
                if !ground(holding) {
                    return if self.attacks(by) {
                        (format!("The attackers took {inside}."), 25)
                    } else if from.is_some() {
                        (format!("The defenders won back {inside}."), 20)
                    } else {
                        (format!("The defenders took {inside}."), 10)
                    };
                }
                if self.attacks(by) {
                    let again = (before.iter()).any(|b| {
                        taken_by_attackers(b)
                            && matches!(b.fact, SiegeFact::Taken { holding: h, .. } if h == holding)
                    });
                    if again {
                        (format!("The attackers took {inside} again."), 45)
                    } else if before.iter().any(|b| {
                        taken_by_attackers(b)
                            && matches!(b.fact, SiegeFact::Taken { holding: h, .. } if ground(h))
                    }) {
                        (capital(&format!("{inside} fell to the attackers.")), 60)
                    } else {
                        let line = format!("{inside} fell, the first ground lost.");
                        (capital(&line), 88)
                    }
                } else if from.is_some() {
                    (format!("The defenders won back {inside}."), 55)
                } else {
                    (format!("The defenders took {inside}."), 15)
                }
            }
            SiegeFact::Breach { at } => {
                let line = match self.near(at) {
                    Some(name) => format!("The wall was breached near {name}."),
                    None => "The wall was breached.".to_string(),
                };
                (line, 75)
            }
            SiegeFact::GateDown { at } => {
                let line = match self.near(at) {
                    Some(name) => format!("The gate near {name} fell."),
                    None => "A gate fell.".to_string(),
                };
                (line, 76)
            }
            SiegeFact::BeaconLit => ("The beacon was lit.".to_string(), 70),
            SiegeFact::ReliefCame { regiments: 0 } => ("The relief never came.".to_string(), 65),
            SiegeFact::ReliefCame { .. } => ("Relief came over the hills.".to_string(), 72),
            SiegeFact::WayFound => ("The attackers found a hidden way in.".to_string(), 62),
            SiegeFact::ActFallen { act } => {
                let fell: Vec<&str> = (self.places.iter())
                    .filter(|p| p.act == act && !p.last && p.ground)
                    .map(|p| p.name.as_str())
                    .collect();
                (format!("{}.", fallen_line(&fell)), 90)
            }
            SiegeFact::KeepEntered => (format!("The attackers broke into {}.", self.keep()), 85),
            SiegeFact::LastMinute => {
                let line = format!("Time ran out with {} still fought for.", self.keep());
                (line, 80)
            }
        }
    }

    /// The sentence the match ended on.
    fn ending(&self, v: Verdict) -> String {
        match v.by {
            Win::Keep => capital(&format!("{} was taken. The siege was over.", self.keep())),
            Win::Clock => "The defenders held out. The siege was over.".to_string(),
            Win::Draw => "Neither side was left to claim the field.".to_string(),
            Win::Surrender if self.attacks(v.holder) => {
                "The defenders conceded. The siege was over.".to_string()
            }
            Win::Surrender => "The attackers conceded. The siege was over.".to_string(),
            _ if self.attacks(v.holder) => "The last of the defenders fell.".to_string(),
            _ => "The attack was broken.".to_string(),
        }
    }

    /// How it went, in a line.
    pub fn verdict_line(&self) -> String {
        let Some(v) = self.verdict else {
            return "The siege so far".to_string();
        };
        let keep = self.keep();
        match (v.by, self.left) {
            (Win::Keep, Some(left)) => {
                capital(&format!("{keep} fell with {} on the clock", clock(left)))
            }
            (Win::Keep, None) => capital(&format!("{keep} fell at the very last")),
            (Win::Clock, _) if self.entered() => "Held to the last minute".to_string(),
            (Win::Clock, _) => "Held until the clock ran out".to_string(),
            (Win::Draw, _) => "Neither side won".to_string(),
            (Win::Surrender, _) if self.attacks(v.holder) => "The defenders conceded".to_string(),
            (Win::Surrender, _) => "The attackers gave up the siege".to_string(),
            _ if self.attacks(v.holder) => "Taken: the defenders were destroyed".to_string(),
            _ => "The attack was thrown back".to_string(),
        }
    }

    /// Whether moment `i` is a holding's taking that the fall of its act,
    /// told the same tick, already says. The first moment always stands.
    fn said_by_its_act(&self, i: usize) -> bool {
        let m = self.moments[i];
        let SiegeFact::Taken { holding, .. } = m.fact else {
            return false;
        };
        let Some(place) = self.places.get(usize::from(holding)) else {
            return false;
        };
        i > 0
            && place.ground
            && !place.last
            && (self.moments.iter()).any(|o| {
                o.tick == m.tick
                    && matches!(o.fact, SiegeFact::ActFallen { act } if act == place.act)
            })
    }

    /// The retelling: the first moment, the ending and the weightiest
    /// between them, [`MOMENTS`] in all at most, in order.
    pub fn tale(&self) -> SiegeTale {
        let mut lines: Vec<(u32, u32, String)> = (self.moments.iter().enumerate())
            .filter(|&(i, _)| !self.said_by_its_act(i))
            .map(|(i, m)| {
                let (text, weight) = self.sentence(m, &self.moments[..i]);
                (m.tick, weight, text)
            })
            .collect();
        if let Some(v) = self.verdict {
            lines.push((v.tick, u32::MAX, self.ending(v)));
        }
        if let Some(first) = lines.first_mut() {
            first.1 = u32::MAX;
        }
        let mut order: Vec<usize> = (0..lines.len()).collect();
        order.sort_by_key(|&i| (std::cmp::Reverse(lines[i].1), i));
        order.truncate(MOMENTS);
        order.sort_unstable();
        SiegeTale {
            verdict: self.verdict_line(),
            moments: order
                .into_iter()
                .map(|i| (lines[i].0 / TICKS_PER_SECOND, lines[i].2.clone()))
                .collect(),
        }
    }
}

impl Running {
    /// The Siege retold, if this match is one.
    pub(crate) fn siege_tale(&self) -> Option<SiegeTale> {
        let view = self.world.siege_view()?;
        let verdict = self.world.verdict();
        let left = self.chronicle.siege_left();
        let places: Vec<Place> = (self.world.holdings().iter().zip(self.siege_names()))
            .map(|(h, name)| Place {
                name: name.clone(),
                at: from_fx_vec(h.at),
                act: h.act,
                last: h.last,
                ground: h.kind.is_ground(),
            })
            .collect();
        let told = Told {
            moments: self.chronicle.siege_moments(),
            places: &places,
            attackers: view.attackers,
            verdict,
            left,
        };
        Some(told.tale())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places() -> Vec<Place> {
        let place = |name: &str, x: f32, act, last| Place {
            name: name.to_string(),
            at: Vec2::new(x, 0.0),
            act,
            last,
            ground: true,
        };
        vec![
            place("The Dyke", 10.0, 1, false),
            place("West Farm", 20.0, 1, false),
            place("The Keep", 90.0, 3, true),
        ]
    }

    fn at(secs: u32, fact: SiegeFact) -> SiegeMoment {
        SiegeMoment {
            tick: secs * TICKS_PER_SECOND,
            fact,
        }
    }

    fn taken(secs: u32, holding: u8, by: PlayerId, from: Option<PlayerId>) -> SiegeMoment {
        at(secs, SiegeFact::Taken { holding, by, from })
    }

    fn verdict(by: Win, holder: PlayerId, secs: u32) -> Option<Verdict> {
        Some(Verdict {
            holder,
            tick: secs * TICKS_PER_SECOND,
            by,
        })
    }

    #[test]
    fn the_moments_read_as_a_chronicle() {
        let moments = [
            taken(100, 0, 0, Some(1)),
            at(200, SiegeFact::GateDown { at: (19, 0) }),
            taken(300, 0, 1, Some(0)),
            taken(400, 0, 0, Some(1)),
            at(500, SiegeFact::ActFallen { act: 1 }),
        ];
        let places = places();
        let told = Told {
            moments: &moments,
            places: &places,
            attackers: 0b01,
            verdict: verdict(Win::Keep, 0, 842),
            left: Some(400),
        };
        let tale = told.tale();
        assert_eq!(tale.verdict, "The Keep fell with 6:40 on the clock");
        let lines: Vec<&str> = tale.moments.iter().map(|m| m.1.as_str()).collect();
        assert_eq!(
            lines[..4],
            [
                "The Dyke fell, the first ground lost.",
                "The gate near West Farm fell.",
                "The defenders won back the Dyke.",
                "The attackers took the Dyke again.",
            ]
        );
        assert!(lines[4].ends_with("fallen."), "{}", lines[4]);
        // The taking that felled an act is said by the act's fall.
        let both = [
            taken(10, 1, 0, Some(1)),
            taken(20, 0, 0, Some(1)),
            at(20, SiegeFact::ActFallen { act: 1 }),
        ];
        let merged = Told {
            moments: &both,
            ..told
        };
        assert_eq!(merged.tale().moments.len(), 3);
        assert_eq!(tale.moments.last().unwrap().0, 842);
        assert!(lines.iter().all(|l| l.is_ascii()));
    }

    #[test]
    fn a_long_siege_keeps_its_first_its_ending_and_the_weightiest() {
        let mut moments = vec![taken(1, 1, 1, None)];
        for k in 0..30 {
            moments.push(taken(10 + k, 0, (k % 2) as u8, Some(1 - (k % 2) as u8)));
        }
        moments.push(at(100, SiegeFact::KeepEntered));
        let places = places();
        let told = Told {
            moments: &moments,
            places: &places,
            attackers: 0b01,
            verdict: verdict(Win::Clock, 1, 1200),
            left: None,
        };
        let tale = told.tale();
        assert_eq!(tale.moments.len(), MOMENTS);
        assert_eq!(tale.moments[0].0, 1);
        assert_eq!(tale.moments[MOMENTS - 1].0, 1200);
        assert!((tale.moments.iter()).any(|m| m.1 == "The attackers broke into the Keep."));
        assert!(tale.moments.windows(2).all(|w| w[0].0 <= w[1].0));
        assert_eq!(tale.verdict, "Held to the last minute");
    }

    #[test]
    fn a_surrender_is_conceded_not_destroyed() {
        let places = places();
        let told = |holder| Told {
            moments: &[],
            places: &places,
            attackers: 0b01,
            verdict: verdict(Win::Surrender, holder, 600),
            left: Some(100),
        };
        assert_eq!(told(0).tale().verdict, "The defenders conceded");
        assert_eq!(
            told(0).tale().moments[0].1,
            "The defenders conceded. The siege was over."
        );
        assert_eq!(told(1).tale().verdict, "The attackers gave up the siege");
        assert_eq!(
            told(1).tale().moments[0].1,
            "The attackers conceded. The siege was over."
        );
    }

    #[test]
    fn a_hut_is_not_the_first_ground_lost() {
        let mut places = places();
        places[1].ground = false;
        let moments = [taken(10, 1, 0, None), taken(20, 0, 0, Some(1))];
        let told = Told {
            moments: &moments,
            places: &places,
            attackers: 0b01,
            verdict: None,
            left: None,
        };
        assert_eq!(
            told.sentence(&moments[0], &[]).0,
            "The attackers took West Farm."
        );
        assert_eq!(
            told.sentence(&moments[1], &moments[..1]).0,
            "The Dyke fell, the first ground lost."
        );
        assert!(told.sentence(&moments[0], &[]).1 < told.sentence(&moments[1], &[]).1);
    }

    #[test]
    fn only_its_own_acts_ground_is_said_by_an_acts_fall() {
        let mut places = places();
        places[1].ground = false;
        let moments = [
            at(5, SiegeFact::BeaconLit),
            // Act 1's ground, its hut, and the last objective (act 3).
            taken(20, 0, 0, Some(1)),
            taken(20, 1, 0, Some(1)),
            taken(20, 2, 0, Some(1)),
            at(20, SiegeFact::ActFallen { act: 1 }),
        ];
        let told = Told {
            moments: &moments,
            places: &places,
            attackers: 0b01,
            verdict: None,
            left: None,
        };
        let dropped: Vec<usize> = (0..moments.len())
            .filter(|&i| told.said_by_its_act(i))
            .collect();
        assert_eq!(dropped, [1]);
    }

    #[test]
    fn a_match_under_way_has_no_ending() {
        let places = places();
        let told = Told {
            moments: &[],
            places: &places,
            attackers: 0b01,
            verdict: None,
            left: None,
        };
        assert_eq!(told.tale().verdict, "The siege so far");
        assert!(told.tale().moments.is_empty());
    }
}
