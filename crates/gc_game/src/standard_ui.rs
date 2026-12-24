//! Fallen standards on screen (the rule is `gc_sim::standards`): the whole
//! standard planted where its regiment fell or carried behind the one that
//! took it up, the ring and minimap dot under a lying one, its tooltip, the
//! line on a regiment's card, the train button's note and the news. All of
//! it is read from the world; none of it changes play.

use gc_fixed::FxVec2;
use gc_sim::events::Event;
use gc_sim::standards::{HOME_TILES, MOST_TROPHIES, REACH_TILES, Standard, TROPHY_BREAK};
use gc_sim::{PlayerId, RegimentView, TICKS_PER_SECOND, UnitId};
use gc_ui::alerts::AlertKind;
use gc_ui::news::News;
use glam::{Vec2, Vec3};

use gc_match::battle::party_name;

use crate::camp_marks::{nearest, push_dashed_ring};
use crate::convert::{drawn_pose, from_fx_vec};
use crate::scenery::{self, Extra, Model};
use crate::{Running, color_of};

/// How far from a lying standard the mouse still counts as on it, in tiles.
const HOVER_TILES: f32 = 2.0;
/// A carried standard rides this far behind its bearer's centre, in tiles.
const CARRY_BEHIND: f32 = 1.6;
/// A planted one stands a little larger than a shaken regiment's banner, to
/// be found at play height; a carried one smaller, so as not to hide men.
const LYING_SCALE: f32 = 1.3;
const CARRIED_SCALE: f32 = 0.9;
/// The ring under a lying one.
const RING_RADIUS: f32 = 1.0;
const RING_DASHES: usize = 8;

/// Whose a side is, as the viewer counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    Own,
    Ally,
    Enemy,
}

pub fn whose(viewer: PlayerId, p: PlayerId, hostile: bool) -> Whose {
    match (p == viewer, hostile) {
        (true, _) => Whose::Own,
        (false, true) => Whose::Enemy,
        (false, false) => Whose::Ally,
    }
}

/// A rank in words, as the regiment card counts it.
pub fn rank_words(rank: u8) -> String {
    match rank {
        0 | 1 => "Veteran".to_string(),
        r => format!("Veteran rank {r}"),
    }
}

/// "a Veteran", "a Veteran rank 2".
fn a_rank(rank: u8) -> String {
    format!("a {}", rank_words(rank))
}

/// A lying standard the viewer knows of.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub standard: Standard,
    /// The tick it rots.
    pub gone_at: u32,
}

impl Known {
    fn same(&self, s: &Standard) -> bool {
        let k = &self.standard;
        (k.owner, k.unit, k.rank, k.at) == (s.owner, s.unit, s.rank, s.at)
    }
}

/// The lying standards as the viewer's side last saw them. Its own side's
/// are always known (it saw those regiments fall); another's only once its
/// ground has been in sight, and it stays on the screen until that ground
/// is seen without it (or its time is up).
#[derive(Default)]
pub struct Memory {
    viewer: Option<PlayerId>,
    known: Vec<Known>,
}

impl Memory {
    pub fn clear(&mut self) {
        self.known.clear();
    }

    pub fn known(&self) -> &[Known] {
        &self.known
    }

    pub fn look(
        &mut self,
        viewer: PlayerId,
        tick: u32,
        lying: &[Standard],
        friendly: impl Fn(PlayerId) -> bool,
        sees: impl Fn(FxVec2) -> bool,
    ) {
        if self.viewer != Some(viewer) {
            self.known.clear();
            self.viewer = Some(viewer);
        }
        self.known.retain(|k| {
            k.gone_at > tick && (!sees(k.standard.at) || lying.iter().any(|s| k.same(s)))
        });
        for &s in lying.iter().filter(|s| friendly(s.owner) || sees(s.at)) {
            let gone_at = tick + u32::from(s.left) * TICKS_PER_SECOND;
            match self.known.iter_mut().find(|k| k.same(&s)) {
                Some(k) => k.gone_at = gone_at,
                None => self.known.push(Known {
                    standard: s,
                    gone_at,
                }),
            }
        }
    }
}

/// What the mouse on a lying standard reads: the title, then its lines.
/// `owner` is the side's name, `secs` how long it still lies.
pub fn standard_tip(
    unit: &str,
    rank: u8,
    who: Whose,
    owner: &str,
    secs: u32,
) -> (String, Vec<String>) {
    let title = format!("Standard of {unit}, {}", rank_words(rank));
    let mut lines = vec![
        match who {
            Whose::Own => "Yours".to_string(),
            Whose::Ally => format!("Your ally's ({owner})"),
            Whose::Enemy => format!("An enemy's ({owner})"),
        },
        format!("Stand within {REACH_TILES} tiles, out of a fight, to take it up"),
        format!("Bring it within {HOME_TILES} tiles of your main or training building:"),
    ];
    match who {
        Whose::Own => lines.push(format!(
            "the next {unit} you train starts as {}",
            a_rank(rank)
        )),
        Whose::Ally => lines.push(format!(
            "the next {unit} {owner} trains starts as {}",
            a_rank(rank)
        )),
        Whose::Enemy => {
            lines.push("a trophy: your regiments hold out longer".to_string());
            lines.push(format!(
                "(breaking point {TROPHY_BREAK}% lower each, up to {MOST_TROPHIES} trophies)"
            ));
        }
    }
    lines.push(format!("Lies {secs} s more"));
    (title, lines)
}

/// The lines a regiment's card and hover card add: whose standard it
/// carries, what holds it firm or rings it, and the trophies its side has
/// hung.
pub fn notes(
    carried: Option<(&str, u8)>,
    dug_in: Option<bool>,
    rung: bool,
    trophies: u8,
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some((unit, rank)) = carried {
        out.push(format!(
            "Carries the standard of {unit}, {}",
            rank_words(rank)
        ));
    }
    if let Some(rooted) = dug_in {
        out.push(if rooted { "Rooted" } else { "Dug in" }.to_string());
    }
    if rung {
        out.push(format!(
            "Ringing: {} less melee defence",
            gc_sim::tricks::PULSE_DEFENCE
        ));
    }
    if trophies > 0 {
        out.push(format!(
            "Trophies {trophies}: breaking point {}% lower",
            trophies * TROPHY_BREAK
        ));
    }
    out
}

/// The train button's note, from the ranks waiting for that unit: none
/// without one. The highest goes first, as the simulation hands them out.
pub fn train_note(ranks: impl Iterator<Item = u8>) -> Option<String> {
    let (mut count, mut best) = (0, 0);
    for r in ranks {
        count += 1;
        best = best.max(r);
    }
    match count {
        0 => None,
        1 => Some(format!(
            "The next one starts as {}: its standard came home",
            a_rank(best)
        )),
        n => Some(format!(
            "The next {n} start as veterans, the first as {}: their standards came home",
            a_rank(best)
        )),
    }
}

/// The news of one of your side's or an ally's regiments leaving a standard.
pub fn fell_line(who: Whose, unit: &str, owner: &str) -> Option<String> {
    match who {
        Whose::Own => Some(format!("Your {unit} fell: their standard lies there")),
        Whose::Ally => Some(format!(
            "The {unit} of {owner} fell: their standard lies there"
        )),
        Whose::Enemy => None,
    }
}

/// The news of an enemy taking up your standard or an ally's.
pub fn taken_line(owner_is: Whose, by: Whose, unit: &str, owner: &str) -> Option<String> {
    match (owner_is, by) {
        (Whose::Own, Whose::Enemy) => Some(format!("An enemy took up your {unit} standard")),
        (Whose::Ally, Whose::Enemy) => {
            Some(format!("An enemy took up the {unit} standard of {owner}"))
        }
        _ => None,
    }
}

/// The news of a standard reaching a building: home, or hung as a trophy.
/// `owner` and `by` are the sides' names.
pub fn home_line(
    owner_is: Whose,
    by_is: Whose,
    unit: &str,
    rank: u8,
    owner: &str,
    by: &str,
) -> Option<String> {
    match (owner_is, by_is) {
        (Whose::Own, Whose::Own | Whose::Ally) => Some(format!(
            "The {unit} standard is home: the next you train starts as {}",
            a_rank(rank)
        )),
        (Whose::Own, Whose::Enemy) => Some(format!("{by} hung your {unit} standard as a trophy")),
        (Whose::Ally, Whose::Enemy) => Some(format!(
            "{by} hung the {unit} standard of {owner} as a trophy"
        )),
        (Whose::Enemy, Whose::Own) => Some(format!(
            "You hung the {unit} standard of {owner}: your regiments hold out longer"
        )),
        _ => None,
    }
}

/// [`notes`] for regiment `r` of the world.
pub(crate) fn regiment_notes(
    world: &gc_sim::World,
    names: &[String],
    stats: &[gc_sim::UnitStats],
    r: &RegimentView,
) -> Vec<String> {
    let standards = world.standards();
    let carried = standards.and_then(|s| s.carried_by(r.handle)).map(|s| {
        (
            names.get(usize::from(s.unit)).map_or("", String::as_str),
            s.rank,
        )
    });
    let rooted =
        (stats.get(usize::from(r.unit))).is_some_and(|u| u.tricks & gc_sim::tricks::ROOT != 0);
    notes(
        carried,
        r.dug_in.then_some(rooted),
        r.rung,
        standards.map_or(0, |s| s.trophies(r.owner)),
    )
}

impl Running {
    fn whose_side(&self, p: PlayerId) -> Whose {
        let side = self.sandbox.side;
        whose(side, p, self.world.hostile(side, p))
    }

    /// Look over the lying standards, and mark those known with a ring in
    /// their owner's colour.
    pub(crate) fn push_standard_marks(&mut self) {
        let (side, all) = (self.sandbox.side, self.reveal_all);
        let (world, fog) = (&self.world, &self.fog);
        let lying: Vec<Standard> = (world.standards().into_iter())
            .flat_map(gc_sim::standards::Standards::iter)
            .filter(|s| s.carrier.is_none())
            .copied()
            .collect();
        self.aftermath.fallen.look(
            side,
            world.tick_count(),
            &lying,
            |p| !world.hostile(side, p),
            |at| all || fog.sees_at(from_fx_vec(at)),
        );
        for k in self.aftermath.fallen.known() {
            push_dashed_ring(
                &mut self.instances,
                from_fx_vec(k.standard.at),
                RING_RADIUS,
                RING_DASHES,
                [0.4, 0.05, 0.16],
                color_of(&self.parties, k.standard.owner),
            );
        }
    }

    /// The known lying standards for the minimap, as (spot, colour) pairs.
    pub(crate) fn standard_dots(&self) -> impl Iterator<Item = (Vec2, [u8; 3])> {
        self.aftermath.fallen.known().iter().map(|k| {
            (
                from_fx_vec(k.standard.at),
                color_of(&self.parties, k.standard.owner),
            )
        })
    }

    /// The standards to draw: the known lying ones planted, and each carried
    /// one behind its bearer while the bearer is seen.
    pub(crate) fn standard_extras(&self, ground: impl Fn(Vec2) -> f32) -> Vec<Extra> {
        let extra = |at: Vec2, facing: Vec2, owner: PlayerId, scale: f32| {
            let turn = scenery::turn_of(facing);
            Extra {
                model: Model::BannerWavering,
                at: Vec3::new(at.x, ground(at), at.y),
                turn,
                scale,
                // As a shaken regiment's banner is tinted.
                tint: color_of(&self.parties, owner).map(|c| c / 2),
                phase: turn,
                lean: 0,
                fall: 0,
            }
        };
        let mut out: Vec<Extra> = (self.aftermath.fallen.known().iter())
            .map(|k| {
                let s = &k.standard;
                extra(from_fx_vec(s.at), Vec2::Y, s.owner, LYING_SCALE)
            })
            .collect();
        let side = self.sandbox.side;
        let carried =
            (self.world.standards().into_iter()).flat_map(gc_sim::standards::Standards::iter);
        for s in carried {
            let Some(h) = s.carrier else {
                continue;
            };
            if self.commander || !(self.reveal_all || self.world.sees(side, h)) {
                continue;
            }
            if let Some(r) = self.world.regiments.get(h) {
                let (centre, facing) = drawn_pose(&self.prev_positions, self.alpha, &r);
                let at = centre - facing * CARRY_BEHIND;
                out.push(extra(at, facing, s.owner, CARRIED_SCALE));
            }
        }
        out
    }

    /// The lying standard under ground point `p`, for its tooltip.
    pub(crate) fn standard_tip_at(&self, p: Vec2) -> Option<(u64, String, Vec<String>)> {
        let known = self.aftermath.fallen.known();
        let spots = (known.iter().enumerate()).map(|(i, k)| (i, from_fx_vec(k.standard.at)));
        let i = nearest(spots, p, HOVER_TILES)?;
        let k = known[i];
        let s = k.standard;
        let secs = (k.gone_at.saturating_sub(self.world.tick_count())).div_ceil(TICKS_PER_SECOND);
        let (title, lines) = standard_tip(
            self.units.name(s.unit),
            s.rank,
            self.whose_side(s.owner),
            &party_name(&self.parties, s.owner),
            secs,
        );
        let id = u64::from(s.owner) << 48 | (s.at.x.raw() as u64) << 24 ^ s.at.y.raw() as u64;
        Some((id & ((1 << 56) - 1), title, lines))
    }

    /// The note on the button that trains `unit`.
    pub(crate) fn kept_note(&self, unit: UnitId) -> Option<String> {
        let kept = self.world.standards()?.kept(self.sandbox.side);
        train_note(kept.filter(|k| k.unit == unit).map(|k| k.rank))
    }

    /// The news of the last tick's standards, only what the viewer can know.
    pub(crate) fn standard_news(&self) -> Vec<News> {
        let mut lines = Vec::new();
        let told = |line: String| News::new(AlertKind::Rout, line);
        for &e in self.world.events() {
            match e {
                Event::StandardFell {
                    owner, unit, at, ..
                } => {
                    let who = self.whose_side(owner);
                    let name = party_name(&self.parties, owner);
                    if let Some(l) = fell_line(who, self.units.name(unit), &name) {
                        lines.push(told(l).at(from_fx_vec(at)));
                    }
                }
                Event::StandardTaken {
                    owner,
                    by,
                    unit,
                    rank,
                } => {
                    let name = party_name(&self.parties, owner);
                    let line = taken_line(
                        self.whose_side(owner),
                        self.whose_side(by),
                        self.units.name(unit),
                        &name,
                    );
                    // Only where the viewer sees the one who took it.
                    let bearer = (self.world.standards().into_iter())
                        .flat_map(gc_sim::standards::Standards::iter)
                        .filter(|s| (s.owner, s.unit, s.rank) == (owner, unit, rank))
                        .filter_map(|s| s.carrier)
                        .find(|&h| self.reveal_all || self.world.sees(self.sandbox.side, h))
                        .and_then(|h| self.world.regiments.get(h));
                    if let (Some(l), Some(r)) = (line, bearer) {
                        lines.push(told(l).at(from_fx_vec(r.position)));
                    }
                }
                Event::StandardHome {
                    owner,
                    by,
                    unit,
                    rank,
                } => {
                    let line = home_line(
                        self.whose_side(owner),
                        self.whose_side(by),
                        self.units.name(unit),
                        rank,
                        &party_name(&self.parties, owner),
                        &party_name(&self.parties, by),
                    );
                    lines.extend(line.map(told));
                }
                _ => {}
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_fixed::Fx;

    fn at(x: i32) -> FxVec2 {
        FxVec2::new(Fx::from_int(x), Fx::from_int(x))
    }

    fn lying(owner: PlayerId, x: i32) -> Standard {
        Standard {
            owner,
            unit: 3,
            rank: 1,
            at: at(x),
            carrier: None,
            left: 100,
        }
    }

    #[test]
    fn your_own_are_always_known_and_a_foes_once_seen() {
        let mut m = Memory::default();
        let both = [lying(0, 10), lying(1, 20)];
        let friendly = |p| p == 0;
        m.look(0, 0, &both, friendly, |_| false);
        assert_eq!(m.known().len(), 1);
        assert_eq!(m.known()[0].standard.owner, 0);
        m.look(0, 1, &both, friendly, |p| p == at(20));
        assert_eq!(m.known().len(), 2);
        // Gone while out of sight: remembered. Seen gone: forgotten.
        m.look(0, 2, &both[..1], friendly, |_| false);
        assert_eq!(m.known().len(), 2);
        m.look(0, 3, &both[..1], friendly, |p| p == at(20));
        assert_eq!(m.known().len(), 1);
        // Another viewer starts afresh, and time rots what is remembered.
        m.look(1, 4, &both, |p| p == 1, |_| false);
        assert_eq!(m.known().len(), 1);
        m.look(1, 100_000, &[], |p| p == 1, |_| false);
        assert!(m.known().is_empty());
    }

    #[test]
    fn the_tip_says_whose_it_is_and_what_it_is_worth() {
        let (title, own) = standard_tip("Yari Spears", 1, Whose::Own, "Red", 90);
        assert_eq!(title, "Standard of Yari Spears, Veteran");
        assert_eq!(own[0], "Yours");
        assert!(own[1].contains("within 4 tiles"));
        assert!(own[2].contains("within 8 tiles"));
        assert_eq!(own[3], "the next Yari Spears you train starts as a Veteran");
        assert_eq!(own.last().unwrap(), "Lies 90 s more");
        let (title, foe) = standard_tip("Yari Spears", 2, Whose::Enemy, "Blue", 5);
        assert!(title.ends_with("Veteran rank 2"));
        assert!(foe[3].starts_with("a trophy"));
        assert!(foe[4].contains("1% lower") && foe[4].contains("up to 3"));
        let (_, ally) = standard_tip("Yari Spears", 1, Whose::Ally, "Blue", 5);
        assert!(ally[3].contains("Blue trains"));
        assert!(title.is_ascii() && foe.iter().all(|l| l.is_ascii()));
    }

    #[test]
    fn the_card_notes_what_it_carries_and_how_it_stands() {
        assert!(notes(None, None, false, 0).is_empty());
        let n = notes(Some(("Yari Spears", 1)), Some(false), true, 2);
        assert_eq!(n[0], "Carries the standard of Yari Spears, Veteran");
        assert_eq!(n[1], "Dug in");
        assert_eq!(n[2], "Ringing: 20 less melee defence");
        assert_eq!(n[3], "Trophies 2: breaking point 2% lower");
        assert_eq!(notes(None, Some(true), false, 0), ["Rooted"]);
    }

    #[test]
    fn the_train_button_says_when_a_standard_came_home() {
        assert_eq!(train_note(std::iter::empty()), None);
        assert_eq!(
            train_note([1].into_iter()).unwrap(),
            "The next one starts as a Veteran: its standard came home"
        );
        let two = train_note([1, 2].into_iter()).unwrap();
        assert!(two.contains("next 2") && two.contains("Veteran rank 2"));
    }

    #[test]
    fn the_news_tells_only_what_concerns_your_side() {
        use Whose::{Ally, Enemy, Own};
        assert!(fell_line(Own, "Yari Spears", "Red").is_some());
        assert_eq!(fell_line(Enemy, "Yari Spears", "Blue"), None);
        assert!(taken_line(Own, Enemy, "Yari Spears", "Red").is_some());
        assert_eq!(taken_line(Own, Own, "Yari Spears", "Red"), None);
        assert_eq!(taken_line(Enemy, Own, "Yari Spears", "Blue"), None);
        let home = |o, b| home_line(o, b, "Yari Spears", 1, "Red", "Blue");
        assert!(home(Own, Own).unwrap().contains("is home"));
        assert!(home(Own, Ally).unwrap().contains("is home"));
        assert!(home(Own, Enemy).unwrap().starts_with("Blue hung your"));
        assert!(home(Enemy, Own).unwrap().starts_with("You hung"));
        assert!(home(Ally, Enemy).is_some());
        assert_eq!(home(Enemy, Enemy), None);
        assert_eq!(home(Ally, Ally), None);
        assert_eq!(whose(0, 0, false), Own);
        assert_eq!(whose(0, 1, false), Ally);
        assert_eq!(whose(0, 1, true), Enemy);
    }
}
