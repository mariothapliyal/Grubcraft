//! The Titan Heart: going for it, holding it, and leaving it.

use gc_sim::{HeartPace, TICKS_PER_SECOND};
use glam::Vec2;

use crate::conquest::marshal::aims::near_limit;
use crate::conquest::marshal::siege::{Approach, siege_engine, siege_ground};
use crate::conquest::marshal::threat::{centroid, is_foe, march_at};
use crate::conquest::marshal::{
    ENGAGE, Goal, HEART_SCREEN, Marshal, ODDS_NEEDED, PRESSING, ground,
};
use crate::conquest::spymaster::{WORKS_REACH, friendly};
use crate::conquest::{Sense, spymaster, walls};
use crate::orders::{Act, Want};
use crate::perception::{Seen, v2};

/// Ticks it contests the Titan's Heart, never holding it,
/// before it gives the Heart a rest and raids a base instead.
pub(super) const HEART_PATIENCE: u32 = 10 * 60 * TICKS_PER_SECOND;

/// Enemies of two or more sides with fighters within this many tiles of
/// the Heart, and none holding it, are a brawl there: an army setting out
/// leaves them to it and goes for a base.
const BRAWL_REACH: f32 = 20.0;

/// An attack under way on a base turns back for the Heart only once an
/// enemy has held it this long: in a game of four, someone holds it for a
/// moment every few minutes, and armies that turned back each time never
/// broke a base.
const HEART_ALARM: u32 = 60 * TICKS_PER_SECOND;

/// Regiments holding the Heart stand this far from its middle; the rest
/// screen them further out.
const HEART_RING: f32 = 3.5;

/// Regiments in the Heart's inner ring.
const HEART_HOLDERS: usize = 6;

/// Regiments farther than this from the ground they hold march up to it
/// as one body before each takes its place, in tiles.
const RING_NEAR: f32 = ENGAGE;

/// A Siege's defender weighs a retake against every attacker this near the
/// ground, in tiles: those standing on it and those that would come back
/// for it.
const RETAKE_REACH: f32 = 100.0;

/// How far beyond the works those of a storm still stand, some waiting
/// clear of a gap, in tiles.
const STAND_BACK: f32 = 10.0;

/// Where the enemies at its buildings (`threat`, from [`super::threat_to_home`])
/// keep an army home to defend, if they do: one going for the Heart
/// (`on_heart`) or not, its wave `ready` or not, the Heart standing as
/// `heart` gives it (see [`defends`]).
pub(super) fn keeps_home(
    threat: Option<(Vec2, bool)>,
    on_heart: bool,
    ready: bool,
    heart: impl FnOnce() -> HeartNow,
) -> Option<Vec2> {
    let (at, at_home) = threat?;
    defends(at_home, on_heart, ready, heart).then_some(at)
}

/// How the Titan's Heart stands, as an army weighs going for it (see
/// [`HeartNow::see`]).
#[derive(Clone, Copy, Debug)]
pub(super) struct HeartNow {
    /// Where it is, if it is open, not held by its own side, and worth
    /// going for.
    pub(super) to_take: Option<Vec2>,
    /// An enemy holds it, and that is worth stopping.
    pub(super) enemy_holds: bool,
    pub(super) we_hold: bool,
}

impl HeartNow {
    /// The Heart as `s` shows it, `raiding` or not. A raid leaves the
    /// Heart be (as if it were shut and nobody held it) unless a lone
    /// enemy has held it a while (see [`lone_alarm`]): nobody else will
    /// stop them, and they win.
    pub(super) fn see(s: &Sense, raiding: bool) -> HeartNow {
        let holder = heart_holder(s);
        let enemy = holder.map(|(enemy, _)| enemy);
        let open = ground(s).filter(|h| h.open).map(|h| v2(h.at));
        HeartNow::gated(open, enemy, raiding, || lone_alarm(s, holder))
    }

    /// The Heart at `open` (if it is open) and held by an enemy
    /// (`Some(true)`), by its own side (`Some(false)`) or nobody, with the
    /// raid's gating: `lone` is asked only for a raid that would mind it.
    pub(super) fn gated(
        open: Option<Vec2>,
        enemy: Option<bool>,
        raiding: bool,
        lone: impl FnOnce() -> bool,
    ) -> HeartNow {
        let open = open.filter(|_| enemy != Some(false));
        let enemy_holds = enemy == Some(true);
        let minded = (open.is_some() || enemy_holds) && (!raiding || lone());
        HeartNow {
            to_take: open.filter(|_| minded),
            enemy_holds: enemy_holds && minded,
            we_hold: enemy == Some(false),
        }
    }
}

/// Whether enemies at its buildings (`at_home`, or at an outlying one)
/// keep an army home, one going for the Heart (`on_heart`) or not. Home
/// first, but a threat to outlying buildings doesn't pull the army off the
/// Titan's Heart: a game of armies guarding sprawling bases never ends
/// otherwise. `heart` is asked for only for a threat away from home.
pub(super) fn defends(
    at_home: bool,
    on_heart: bool,
    ready: bool,
    heart: impl FnOnce() -> HeartNow,
) -> bool {
    if at_home {
        return true;
    }
    let heart = heart();
    heart.to_take.is_none() && !heart.we_hold || !(on_heart || heart.enemy_holds || ready)
}

/// Whether the attackers of its own side's ground `h` are taking it back.
pub(super) fn rival_taking(s: &Sense, h: &gc_sim::siege::Holding) -> bool {
    friendly(s, h.holder)
        && h.kind.is_ground()
        && h.taking.is_some_and(|(p, _)| !friendly(s, Some(p)))
}

/// The Siege holding at `at`, if any.
pub(super) fn holding_at<'a>(s: &Sense<'a>, at: Vec2) -> Option<&'a gc_sim::siege::Holding> {
    (s.world.holdings().iter()).find(|h| v2(h.at).distance(at) <= 1.0)
}

/// Whether its side holds the Siege ground at `at`.
pub(super) fn holds_ground(s: &Sense, at: Vec2) -> bool {
    holding_at(s, at).is_some_and(|h| friendly(s, h.holder))
}

pub(super) fn holding_name(h: Option<&gc_sim::siege::Holding>) -> String {
    match h {
        Some(h) if h.last => "the last objective".to_string(),
        Some(h) => format!("the ground of act {}", h.act),
        None => "the ground".to_string(),
    }
}

/// The last objective of a Siege it defends, while the attackers hold it:
/// they win once they have held it a while, so nothing else matters.
pub(super) fn last_stand(s: &Sense) -> Option<Vec2> {
    (s.defending().then(|| siege_ground(s)).flatten())
        .filter(|h| h.last)
        .map(|h| v2(h.at))
}

/// Whether a Siege's defender goes out from its line to take back the
/// ground at `at` with `army` (docs/48, "Computer players"): the last
/// objective always, since losing it loses the Siege; other ground only
/// when the fight there looks winnable, or it holds its line and lets the
/// attackers come on under its towers. Anyone else always goes.
pub(super) fn dares_retake(s: &Sense, army: &[&Seen], at: Vec2) -> bool {
    if !s.defending() || last_stand(s).is_some() {
        return true;
    }
    // Those out of sight count where it guesses they went.
    let theirs: Vec<&Seen> = spymaster::enemy_army(s)
        .filter(|r| spymaster::may_be_within(s, r, at, RETAKE_REACH))
        .collect();
    spymaster::odds(s, army.iter().copied(), theirs) >= ODDS_NEEDED
}

/// Who holds the Heart: `Some(true)` an enemy, `Some(false)` its own side
/// or a friend, `None` nobody.
fn heart_held_by_enemy(s: &Sense) -> Option<bool> {
    heart_holder(s).map(|(enemy, _)| enemy)
}

/// Whether an enemy holds the Heart, and the tick it has held it since. A
/// hold nobody stands on is nobody's, and one of its own that is contested
/// is still to be fought for.
pub(super) fn heart_holder(s: &Sense) -> Option<(bool, u32)> {
    let heart = ground(s)?;
    let (p, since) = heart.held?;
    let enemy = s.view.rival(s.party, p);
    match heart.pace {
        HeartPace::Counting => Some((enemy, since)),
        HeartPace::Contested => enemy.then_some((enemy, since)),
        HeartPace::Slipping => None,
    }
}

/// Whether fighters of two enemy sides hostile to each other stand near
/// the open Heart, as far as it sees.
pub(super) fn brawl_at_heart(s: &Sense) -> bool {
    let Some(h) = ground(s).filter(|h| h.open) else {
        return false;
    };
    let at = v2(h.at);
    let mut sides = s
        .view
        .regiments
        .iter()
        .filter(|r| r.pos.distance(at) <= BRAWL_REACH && !r.broken() && is_foe(s, r))
        .map(|r| r.owner);
    // Allies there together are taking it, not fighting for it.
    sides
        .next()
        .is_some_and(|first| sides.any(|o| s.view.rival(first, o)))
}

/// Whether an enemy has held the Heart (held as `holder` says, from
/// [`heart_holder`]) for [`HEART_ALARM`] or more.
///
/// The alarm comes no sooner once the Titan wakes and a shorter hold wins
/// (but see [`lone_alarm`]): armies that all turned back sooner did no
/// better at ending matches (docs/50-next-level.md, DESIGN-15).
pub(super) fn heart_alarm(s: &Sense, holder: Option<(bool, u32)>) -> bool {
    held_for(s, holder, HEART_ALARM)
}

/// Whether an enemy has held the Heart for `ticks` or more.
fn held_for(s: &Sense, holder: Option<(bool, u32)>, ticks: u32) -> bool {
    holder.is_some_and(|(enemy, since)| enemy && s.world.tick_count() >= since + ticks)
}

/// Whether an attack under way turns for the Heart, standing as `heart`
/// gives it: an enemy holding it a while (against one enemy, at all) wins
/// unless it is stopped, and an army near its fullest goes to hold it.
pub(super) fn heart_comes_first(s: &Sense, heart: HeartNow) -> bool {
    heart_alarm(s, heart_holder(s))
        || heart.enemy_holds && spymaster::enemies(s).len() < 2
        || near_limit(s)
}

/// Whether an enemy has held the Heart a while (see [`heart_alarm`]) and
/// it knows of no other enemy: nobody else will stop them. A third of the
/// hold that wins is a while when that is shorter, or the last hold of all,
/// a minute, would be over before it looked up.
fn lone_alarm(s: &Sense, holder: Option<(bool, u32)>) -> bool {
    let alarm = ground(s).map_or(HEART_ALARM, |h| HEART_ALARM.min(h.hold / 3));
    held_for(s, holder, alarm) && spymaster::enemies(s).len() < 2
}

pub(super) fn we_hold_heart(s: &Sense) -> bool {
    heart_held_by_enemy(s) == Some(false)
}

impl Marshal {
    /// Whether the Heart has become a stalemate to leave for a raid (see
    /// [`Marshal::decide`]): it has gone for the Heart a long while without
    /// holding it, or been beaten back from it `beaten_enough` times, and has
    /// regrouped since it last fell back. Never while it defends its
    /// buildings: the defence keeps the army home, so the raid would not
    /// happen, yet its window would start running out and the stalemate
    /// would be forgotten. It is weighed again once the defence is over. Nor
    /// while it does what an ally asked for.
    pub(super) fn heart_stalemate(&self, now: u32, beaten_enough: impl FnOnce() -> u8) -> bool {
        !matches!(self.goal, Goal::Defend(_) | Goal::Withdraw(_))
            && !self.calls.in_hand(now)
            && now >= self.regroup_until
            && (self
                .contesting_since
                .is_some_and(|t| now >= t + HEART_PATIENCE)
                || self.heart_beaten > 0 && self.heart_beaten >= beaten_enough())
    }

    /// Stand on the Heart: the few nearest it close round its middle, the
    /// rest in a ring further out facing away from it.
    pub(super) fn hold_heart(&mut self, s: &Sense, going: &[&Seen], at: Vec2) {
        // A besieger whose ground is up on a height only ramps reach holds
        // a ramp site's foot first, so its workers can lay one there (see
        // `siegework`); its kit works the rim above meanwhile.
        if s.besieging()
            && let Some(foot) = self.ramp_foot(s, going, at)
        {
            let rest = self.siege_works(s, going, foot);
            self.standing_off = false;
            self.ring(s, &rest, foot);
            return;
        }
        if s.besieging() && self.fills_moat(s, going, at) {
            return;
        }
        let rest = self.siege_works(s, going, at);
        let going = &rest[..];
        // A besieger at walled ground stands off while its siege kit
        // works, then storms the works; once in, it holds the ground.
        if s.besieging() {
            match self.siege_approach(s, going, at) {
                Approach::StandOff(spot) => {
                    self.holders.clear();
                    let face = (at - spot).normalize_or(Vec2::Y);
                    march_at(s, going, spot, face, &mut self.wants, 2, false, PRESSING);
                    return;
                }
                // Storming, it marches in (through a gate or breach if one
                // is open); held up short of the ground, it knocks down
                // the towers, gates and walls in the way.
                Approach::Storm { covered } => {
                    // Those still far off come up as one body meanwhile.
                    let (near, far): (Vec<&Seen>, Vec<&Seen>) = (going.iter()).partition(|r| {
                        !walls::uses(s) || r.pos.distance(at) <= WORKS_REACH + STAND_BACK
                    });
                    if covered || self.storm_held_up(s, &near, at) {
                        let before = self.wants.len();
                        self.holders.clear();
                        self.knock_down(s, &near, at, false);
                        if self.wants.len() > before {
                            if !far.is_empty() {
                                self.ring(s, &far, at);
                            }
                            return;
                        }
                    }
                }
                Approach::Hold => {}
            }
        }
        self.ring(s, going, at);
    }

    /// Stand `going` round `at`: up to [`HEART_HOLDERS`] in a close ring
    /// on it, the rest in a screen about them. Those still far off march
    /// up as one body first: an order apiece for a whole army across the
    /// map ran its orders dry, and a third of it never set off.
    fn ring(&mut self, s: &Sense, going: &[&Seen], at: Vec2) {
        // The places are shared out over the whole army, so they hold
        // still as the body comes up.
        let n = going.len();
        let (mut near, mut fighters, mut engines) = (Vec::new(), Vec::new(), Vec::new());
        // Outside a Siege the Heart is held as it always was: each to its
        // place from wherever it is.
        let siege = s.besieging();
        for &r in going {
            if !siege || r.pos.distance(at) <= RING_NEAR {
                near.push(r);
            } else if siege_engine(s, r) {
                // Siege engines come on at their own pace, apart: in the
                // body they would hold it to theirs.
                engines.push(r);
            } else {
                fighters.push(r);
            }
        }
        for (body, brigade) in [(fighters, 2), (engines, 4)] {
            if !body.is_empty() {
                let face = (at - centroid(&body)).normalize_or(Vec2::Y);
                march_at(
                    s,
                    &body,
                    at,
                    face,
                    &mut self.wants,
                    brigade,
                    false,
                    PRESSING,
                );
            }
        }
        let going = &near[..];
        // Holders keep their places; the nearest others fill any gaps.
        self.holders
            .retain(|h| going.iter().any(|r| r.handle == *h));
        let mut rest: Vec<&Seen> = going
            .iter()
            .copied()
            .filter(|r| !self.holders.contains(&r.handle))
            .collect();
        rest.sort_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)));
        let gaps = HEART_HOLDERS.saturating_sub(self.holders.len());
        self.holders
            .extend(rest.iter().take(gaps).map(|r| r.handle));
        let order = self
            .holders
            .iter()
            .filter_map(|h| going.iter().find(|r| r.handle == *h))
            .chain(rest.iter().skip(gaps));
        for (k, r) in order.enumerate() {
            let (radius, i, of) = if k < HEART_HOLDERS {
                (HEART_RING, k, n.min(HEART_HOLDERS))
            } else {
                (HEART_SCREEN, k - HEART_HOLDERS, n - HEART_HOLDERS)
            };
            let angle = std::f32::consts::TAU * i as f32 / of.max(1) as f32;
            let out = Vec2::from_angle(angle);
            let spot = s.terrain.clamp(at + out * radius, 2.0);
            self.wants.push(Want {
                regiment: r.handle,
                act: Act::Move {
                    to: spot,
                    facing: Some(out),
                    pace: 0.0,
                    hunt: false,
                },
                priority: PRESSING,
                group: 0,
            });
        }
    }
}
