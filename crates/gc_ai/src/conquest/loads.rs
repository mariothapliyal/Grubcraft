//! Waves with regiments the way won't bear (docs/39-water-engine.md,
//! sections 13 and 14): siege engines won't go into a ford that runs high,
//! and neither they nor heavy cavalry and monsters onto a frozen river. The
//! sim finds each a way round by a bridge or another ford when there is one;
//! where there is none its orders come to nothing, and a brigade it marches
//! in stops with it.
//!
//! So the Marshal takes those out of the body. The wave marches on to the
//! crossing with them behind it; at a ford running high it waits for them,
//! [`WAIT`] at most, short of the water (a Recruit doesn't wait). Then it
//! goes over without them and they go back to the rally point; or, when they
//! are most of it, the attack is called off.

use gc_sim::nav::{Load, tread};
use gc_sim::{RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::fordwatch::{hold_at, short_of};
use super::{Sense, march_load};
use crate::orders::Want;
use crate::perception::{Seen, to_fx_vec, v2};
use crate::river::RiverUse;

/// The longest a wave waits for a ford to fall for its engines, ticks.
const WAIT: u32 = 45 * TICKS_PER_SECOND;
/// The wait starts once the wave's van is this near where it would stand,
/// tiles.
const AT_BANK: f32 = 14.0;
/// Those barred being more than this share of the wave's supply calls it
/// off.
const MOST_BARRED: f32 = 0.5;
/// Wants to go less far than this are no crossing, tiles.
const SHORT: f32 = 6.0;
/// Tiles between regiments waiting on the bank.
const APART: f32 = 5.0;
/// The group of its orders (the Saboteurs' is `u32::MAX - 13`).
const GROUP: u32 = u32::MAX - 14;

/// Which regiments of the wave the way won't bear, and the wait for them.
#[derive(Clone, Debug, Default)]
pub struct Loads {
    /// Those left behind and where they were going, while the way there
    /// stays barred to them and the army is out.
    left: Vec<(RegimentHandle, Vec2)>,
    /// The wave's wait at the bank.
    wait: Option<Wait>,
}

/// What becomes of the wave.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// It goes on (or waits); with a line for the journal, if any.
    On(Option<String>),
    /// It goes on without those newly left behind.
    Without(Vec<RegimentHandle>, String),
    /// Too much of it can't get over: the attack is off.
    Off(String),
}

impl Loads {
    /// Whether `h` has been left behind.
    pub fn left(&self, h: RegimentHandle) -> bool {
        self.left.iter().any(|l| l.0 == h)
    }

    /// Look over `wants`: a regiment of the wave `out` the way won't bear
    /// goes as far as it can, waits or goes back to `rally`, and the rest
    /// wait for it a while if `waits` (see the module docs).
    pub fn watch(
        &mut self,
        s: &Sense,
        out: &[RegimentHandle],
        rally: Vec2,
        waits: bool,
        wants: &mut [Want],
    ) -> Verdict {
        let mut barred: Vec<(usize, &Seen, Load)> = Vec::new();
        let mut going: Vec<(usize, &Seen)> = Vec::new();
        for (k, w) in wants.iter().enumerate() {
            let Some(r) = s.view.get(w.regiment) else {
                continue;
            };
            let Some(to) = w.act.goal(s.view, s.world) else {
                continue;
            };
            let load = march_load(s, r);
            if to.distance(r.pos) > SHORT && shut_to(s, r.pos, to, load) {
                barred.push((k, r, load));
            } else if out.contains(&r.handle) {
                going.push((k, r));
            }
        }
        self.left.retain(|&(h, over)| {
            let r = s.view.get(h).filter(|_| waits);
            r.is_some_and(|r| shut_to(s, r.pos, over, march_load(s, r)))
        });
        if barred.is_empty() {
            self.wait = None;
            return Verdict::On(None);
        }
        let anew: Vec<RegimentHandle> = (barred.iter().map(|b| b.1.handle))
            .filter(|h| !self.left(*h) && out.contains(h))
            .collect();
        // Where the wave would wait: short of the first tile of the
        // foremost's way that won't bear the heaviest of them.
        let heaviest = barred.iter().map(|b| b.2).max().unwrap_or_default();
        let shut = |t: (i32, i32)| {
            let p = to_fx_vec(crate::river::tile_mid(t));
            let nav = s.world.nav();
            (nav.walkable(s.party, p) && !nav.walkable(tread(s.party, heaviest), p)).then_some(())
        };
        let bank = (going.iter())
            .filter_map(|&(k, r)| short_of(s, r, shut).map(|(hold, d, ())| (k, r, hold, d)))
            .min_by(|a, b| a.3.total_cmp(&b.3))
            .map(|(k, _, hold, d)| {
                let over = wants[k].act.goal(s.view, s.world);
                (hold, d, over.unwrap_or(hold))
            });
        let mut note = None;
        if !anew.is_empty() {
            let ice = s.world.flood().ice().thick();
            // Ice bears them no better for waiting.
            if waits && !ice && s.river >= RiverUse::Times && !going.is_empty() {
                let near = bank.filter(|b| b.1 <= AT_BANK);
                let told = self.wait.is_none();
                if let Some((hold, _, over)) = near {
                    self.wait.get_or_insert(Wait {
                        since: s.now,
                        hold,
                        over,
                    });
                }
                match self.wait {
                    None => {
                        // On its way there: they come along behind.
                        follow(s, bank.map(|b| b.0), &going, &barred, wants);
                        return Verdict::On(None);
                    }
                    Some(w) if s.now < w.since + WAIT => {
                        w.hold(s, &going, &barred, wants);
                        return Verdict::On(told.then(|| {
                            "The ford runs too high for our engines: waiting for it to fall"
                                .to_string()
                        }));
                    }
                    Some(_) => {}
                }
            }
            self.wait = None;
            let theirs = (barred.iter().map(|b| b.1)).filter(|r| anew.contains(&r.handle));
            let shut_out = s.kit.supply_of(theirs);
            let rest = s.kit.supply_of(going.iter().map(|g| g.1));
            if waits && shut_out > MOST_BARRED * (shut_out + rest) {
                return Verdict::Off(match ice {
                    true => "The ice won't bear our heavies: staying on our side".to_string(),
                    false => "The ford won't let our engines over: staying on our side".to_string(),
                });
            }
            self.left.extend(
                (barred.iter().filter(|b| anew.contains(&b.1.handle)))
                    .filter_map(|b| Some((b.1.handle, wants[b.0].act.goal(s.view, s.world)?))),
            );
            note = Some(match ice {
                true => "The ice won't bear our heavies: going on without them".to_string(),
                false => "The ford won't let our engines over: going on without them".to_string(),
            });
        }
        // Those left behind go back, or stand where they are.
        for &(k, r, load) in &barred {
            let far = r.pos.distance(rally) > SHORT;
            let home = if far && !shut_to(s, r.pos, rally, load) {
                rally
            } else {
                r.pos
            };
            hold_at(&mut wants[k], home, Vec2::ZERO);
            wants[k].group = GROUP;
        }
        match note {
            Some(note) => Verdict::Without(anew, note),
            None => Verdict::On(None),
        }
    }
}

/// A wave waiting short of a ford for its engines.
#[derive(Clone, Copy, Debug)]
struct Wait {
    since: u32,
    /// Where its way goes into the water, a few tiles short, and where it
    /// is going beyond.
    hold: Vec2,
    over: Vec2,
}

impl Wait {
    /// Everyone waits along the bank, but those over already, who stand
    /// where they are.
    fn hold(
        &self,
        s: &Sense,
        going: &[(usize, &Seen)],
        barred: &[(usize, &Seen, Load)],
        wants: &mut [Want],
    ) {
        let ahead = (self.over - self.hold).normalize_or(Vec2::Y);
        let side = Vec2::new(-ahead.y, ahead.x);
        let all = (going.iter().copied()).chain(barred.iter().map(|b| (b.0, b.1)));
        for (i, (k, r)) in all.enumerate() {
            let step = i.div_ceil(2) as f32 * if i % 2 == 0 { APART } else { -APART };
            let spot = self.hold + side * step;
            let at = s.terrain.nearest_walkable(spot, 4.0).unwrap_or(self.hold);
            let beyond = (r.pos - self.hold).dot(ahead) > AT_BANK;
            hold_at(&mut wants[k], if beyond { r.pos } else { at }, ahead);
            wants[k].group = GROUP;
        }
    }
}

/// Those barred come along behind the wave: as far as the bank, or while
/// that is out of sight as far as the foremost's way goes.
fn follow(
    s: &Sense,
    bank: Option<Vec2>,
    going: &[(usize, &Seen)],
    barred: &[(usize, &Seen, Load)],
    wants: &mut [Want],
) {
    let ends = (going.iter()).filter_map(|g| s.world.route(g.1.handle).last().map(|&p| v2(p)));
    let to: Vec<Vec2> = bank.into_iter().chain(ends).collect();
    for &(k, r, load) in barred {
        let way = to.iter().find(|&&to| !shut_to(s, r.pos, to, load));
        hold_at(&mut wants[k], way.copied().unwrap_or(r.pos), Vec2::ZERO);
        wants[k].group = GROUP;
    }
}

/// Whether a regiment of its own that weighs `load` can't get from `from`
/// to `to`, where foot can.
fn shut_to(s: &Sense, from: Vec2, to: Vec2, load: Load) -> bool {
    if load == Load::Foot {
        return false;
    }
    let (from, to) = (to_fx_vec(from), to_fx_vec(to));
    let nav = s.world.nav();
    !nav.joined(tread(s.party, load), from, to) && nav.joined(s.party, from, to)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::single_range_in_vec_init)]
    use super::*;
    use crate::conquest::testbed::{Bed, ENGINE, FOOT, HEAVY, HOME, Land, RIVER};
    use crate::difficulty::Difficulty;
    use crate::orders::Act;

    const OVER: Vec2 = Vec2::new(48.5, 60.5);

    /// The wave sent over the river.
    fn march(wave: &[RegimentHandle]) -> Vec<Want> {
        (wave.iter())
            .map(|&regiment| Want {
                regiment,
                act: Act::Move {
                    to: OVER,
                    facing: None,
                    pace: 0.0,
                    hunt: false,
                },
                priority: 1,
                group: 3,
            })
            .collect()
    }

    fn to(w: &Want) -> Vec2 {
        match w.act {
            Act::Move { to, .. } => to,
            _ => panic!("{w:?}"),
        }
    }

    #[test]
    fn heavies_are_left_on_their_bank_when_only_ice_leads_over() {
        let mut bed = Bed::new(Land::frosty());
        bed.freeze();
        let foot: Vec<_> = (0..3)
            .map(|k| bed.regiment(0, FOOT, (40 + 4 * k, 38)))
            .collect();
        let heavy = bed.regiment(0, HEAVY, (56, 38));
        let wave = [foot[0], foot[1], foot[2], heavy];
        let s = bed.sense(Difficulty::General);
        let mut loads = Loads::default();
        let mut wants = march(&wave);
        let verdict = loads.watch(&s, &wave, HOME, true, &mut wants);
        assert!(
            matches!(&verdict, Verdict::Without(left, _) if *left == [heavy]),
            "{verdict:?}"
        );
        assert!(wants[..3].iter().all(|w| to(w) == OVER), "the foot goes on");
        assert_eq!(to(&wants[3]), HOME);
        // Left behind, it is told so once, and still kept on its bank.
        let mut wants = march(&wave);
        let again = loads.watch(&s, &foot, HOME, true, &mut wants);
        assert_eq!(again, Verdict::On(None));
        assert_eq!(to(&wants[3]), HOME);
        // Home again it is still kept out of the wave, till the army is in.
        assert_eq!(
            loads.watch(&s, &foot, HOME, true, &mut []),
            Verdict::On(None)
        );
        assert!(loads.left(heavy));
        loads.watch(&s, &foot, HOME, false, &mut []);
        assert!(!loads.left(heavy));
        // A wave of heavies stays at home.
        let more = [heavy, bed.regiment(0, HEAVY, (62, 38)), foot[0]];
        let s = bed.sense(Difficulty::General);
        let off = Loads::default().watch(&s, &more, HOME, true, &mut march(&more));
        assert!(matches!(off, Verdict::Off(_)), "{off:?}");
    }

    #[test]
    fn foot_and_heavies_go_together_where_a_ford_bears_both() {
        let mut bed = Bed::new(Land {
            fords: &[46..50],
            ..Land::default()
        });
        let wave = [
            bed.regiment(0, FOOT, (44, 38)),
            bed.regiment(0, ENGINE, (50, 38)),
        ];
        let s = bed.sense(Difficulty::General);
        let mut wants = march(&wave);
        let verdict = Loads::default().watch(&s, &wave, HOME, true, &mut wants);
        assert_eq!(verdict, Verdict::On(None));
        assert!(wants.iter().all(|w| to(w) == OVER));
    }

    #[test]
    fn a_wave_waits_for_its_engines_at_a_high_ford_but_not_for_ever() {
        let mut bed = Bed::new(Land {
            fords: &[46..50],
            rain: true,
            ..Land::default()
        });
        let wave = [
            bed.regiment(0, FOOT, (44, 38)),
            bed.regiment(0, FOOT, (48, 38)),
            bed.regiment(0, ENGINE, (52, 38)),
        ];
        bed.raise_the_ford();
        let order = gc_sim::Command::MoveTo {
            regiment: wave[1],
            target: to_fx_vec(OVER),
            facing: None,
            files: 0,
            pace: gc_fixed::Fx::ZERO,
            brigade: 0,
        };
        assert!(bed.order(0, order));
        assert!(!bed.world.route(wave[1]).is_empty(), "foot may wade it");
        let mut loads = Loads::default();
        let mut s = bed.sense(Difficulty::General);
        let mut wants = march(&wave);
        let verdict = loads.watch(&s, &wave, HOME, true, &mut wants);
        assert!(matches!(verdict, Verdict::On(Some(_))), "{verdict:?}");
        let bank = RIVER.start as f32;
        assert!(
            wants.iter().all(|w| to(w).y < bank),
            "short of it: {wants:?}"
        );
        // Still up a minute later: over without them.
        s.now += WAIT;
        let mut wants = march(&wave);
        let verdict = loads.watch(&s, &wave, HOME, true, &mut wants);
        assert!(
            matches!(&verdict, Verdict::Without(left, _) if *left == [wave[2]]),
            "{verdict:?}"
        );
        assert_eq!(to(&wants[0]), OVER);
        assert!(to(&wants[2]).y < bank);
        // A Recruit doesn't wait.
        let s = bed.sense(Difficulty::Recruit);
        let verdict = Loads::default().watch(&s, &wave, HOME, true, &mut march(&wave));
        assert!(matches!(verdict, Verdict::Without(..)), "{verdict:?}");
    }
}
