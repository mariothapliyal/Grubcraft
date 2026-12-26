//! A Conquest map's things on land that is never a copy (docs/27, "Conquest
//! land"): what every start has round it, where the Heart stands and what
//! is out in the wild. Nothing is turned round for anyone. Every start gets
//! the same list of things at the same walk, but which way each lies from
//! it is the land's to say: seeps in soft low ground, veins by rock,
//! hamlets by water, Shrines on high ground, Bloodseeps in the waste. What
//! is out in the wild goes where its kind likes best, and of the places it
//! likes, where it is as near to every start as can be.

use gc_fixed::Pcg32;

use super::preset::Preset;
use super::{APART, heart_tile, nearest, scaled, tile_index, walk_or_max};
use crate::def::{BASE_AREA, EXPANSION_AREA, Kind, Object, Pos};
use crate::recipe::start_objects;
use crate::stamp::dist2;

/// Which starts are alike by where they stand, as a group for start `k` of
/// `count` going round the map: a six-start map's middle two (north and
/// south) are nearer the Heart than its corners, on any land.
pub fn start_group(k: usize, count: usize) -> usize {
    usize::from(count == 6 && k % 3 == 1)
}

/// How far apart, in percent of the longer, alike starts' walks to the
/// Heart and to their nearest enemy may be on Conquest land: no two sides
/// of real land are the same, so more than a share's things may be
/// ([`SHARE_SPREAD_PERCENT`]).
pub const PLACE_SPREAD_PERCENT: u32 = 10;

/// How far apart, in percent of the longer, any two starts' walks to the
/// nearest of a share's things may be (the map checker's limit).
pub(super) const SHARE_SPREAD_PERCENT: u32 = 3;

/// How many places with room a piece weighs, drawn at random, before it
/// takes the one its kind likes best: enough to find a reason, few enough
/// that two maps of like land still differ.
const CHOICES: usize = 24;

/// How far apart walks are, in whole percents of the longest.
pub(super) fn percent_apart(walks: impl Iterator<Item = u32> + Clone) -> u32 {
    let hi = u64::from(walks.clone().max().unwrap_or(0));
    let lo = u64::from(walks.min().unwrap_or(0));
    if hi == u64::from(u32::MAX) {
        return 100;
    }
    ((hi - lo) * 100).checked_div(hi).unwrap_or(0) as u32
}

/// [`percent_apart`] between alike starts ([`start_group`]), the worst
/// group's; `walks` has one for each start.
pub(super) fn alike_percent_apart(walks: &[u32]) -> u32 {
    (0..2)
        .map(|g| {
            let alike = (walks.iter().enumerate())
                .filter(move |&(k, _)| start_group(k, walks.len()) == g)
                .map(|(_, &w)| w);
            percent_apart(alike)
        })
        .max()
        .unwrap_or(0)
}

/// The finished land as the starts walk it.
pub(super) struct Walked<'a> {
    pub(super) n: usize,
    pub(super) starts: &'a [Pos],
    /// The walks from each start.
    pub(super) walks: &'a [Vec<u32>],
}

impl Walked<'_> {
    /// Start `k`'s walk to `p` (`u32::MAX` if there is none).
    pub(super) fn to(&self, k: usize, p: Pos) -> u32 {
        walk_or_max(&self.walks[k], self.n, p)
    }

    /// Each start's walk to `p`.
    pub(super) fn all_to(&self, p: Pos) -> Vec<u32> {
        (0..self.starts.len()).map(|k| self.to(k, p)).collect()
    }

    /// Each start's walk to its nearest other start.
    pub(super) fn rushes(&self) -> Vec<u32> {
        (0..self.starts.len())
            .map(|k| {
                (self.starts.iter().enumerate())
                    .filter(|&(j, _)| j != k)
                    .map(|(_, &s)| self.to(k, s))
                    .min()
                    .unwrap_or(u32::MAX)
            })
            .collect()
    }

    /// Whether alike starts stand about as far from the Heart on `heart`,
    /// and from their nearest enemy, as each other
    /// ([`PLACE_SPREAD_PERCENT`]).
    pub(super) fn well_placed(&self, heart: Pos) -> bool {
        [self.all_to(heart), self.rushes()]
            .iter()
            .all(|walks| alike_percent_apart(walks) <= PLACE_SPREAD_PERCENT)
    }

    /// Where the Heart stands: in its clearing, where alike starts have
    /// the most equal walks to it, or in the very middle if that is as
    /// good (within two percent).
    pub(super) fn heart(&self, fits: &dyn Fn(Pos) -> bool) -> Option<Pos> {
        let middle = heart_tile(self.n);
        let r = scaled(self.n, 12);
        (-r..=r)
            .flat_map(|dy| (-r..=r).map(move |dx| (middle.0 + dx, middle.1 + dy)))
            .filter(|&p| dist2(p, middle) <= r * r && fits(p))
            .map(|p| {
                (
                    alike_percent_apart(&self.all_to(p)).max(2),
                    dist2(p, middle),
                    p,
                )
            })
            .min()
            .map(|(_, _, p)| p)
    }

    /// Every start with its share ([`Preset::share`]), start by start for
    /// each piece in turn. A piece is at the same walk from every start:
    /// about its walk on the Classic maps' open ground, a little more or
    /// less from map to map. `None` if a start has nowhere for one.
    /// `heart` is the walks from the Heart, `fits` says where a thing has
    /// room and `likes` how much a kind of thing likes a place.
    pub(super) fn shares(
        &self,
        heart: &[u32],
        fits: &dyn Fn(Pos) -> bool,
        likes: &dyn Fn(Kind, Pos) -> i32,
        preset: Preset,
        rng: &mut Pcg32,
    ) -> Option<Vec<Object>> {
        let n = self.n as i32;
        // The share's reach, as the Classic maps' clearing.
        let z = scaled(self.n, 60);
        let inside = |p: Pos| (8..n - 8).contains(&p.0) && (8..n - 8).contains(&p.1);
        let cheb = |a: Pos, b: Pos| (a.0 - b.0).abs().max((a.1 - b.1).abs());
        let free = |p: Pos, out: &[Object]| {
            inside(p) && out.iter().all(|o| cheb(o.at, p) >= APART) && fits(p)
        };
        let rush = self.rushes();
        let mut out = start_objects(self.starts);
        // Each start's own things so far, but for the creeps.
        let mut own: Vec<Vec<Pos>> = vec![Vec::new(); self.starts.len()];
        // The last thing that wasn't a camp: its kind, its place on open
        // ground and how far out this map has it.
        let mut before: Option<(Kind, Pos, u32)> = None;
        for piece in preset.share() {
            let guard = piece.kind == Kind::CreepCamp;
            let off = if piece.owned {
                piece.at
            } else {
                (z * piece.at.0 / 100, z * piece.at.1 / 100)
            };
            let (ax, ay) = (off.0.abs(), off.1.abs());
            let base = ax * ax + ay * ay <= BASE_AREA * BASE_AREA;
            // Two of a kind side by side on open ground stay a pair.
            let pair = before.filter(|&(kind, at, _)| {
                kind == piece.kind && !base && dist2(at, off) <= PAIR_REACH * PAIR_REACH
            });
            // Out in the land a piece is up to a tenth nearer or a fifth
            // further than on the last map; the same for every start.
            let far = match pair {
                Some((_, _, far)) => far,
                None if piece.owned || guard => 100,
                None => 90 + rng.below(31),
            };
            // The walk on open ground: ten a step, fourteen a diagonal one,
            // less the step onto it.
            let open = (10 * ax.max(ay) + 4 * ax.min(ay) - 10).max(0) as u32 * far / 100;
            let kept = out.len();
            // A little longer for all where the land makes one go round.
            let spots: Vec<Pos> = (0..=6).find_map(|stretch| {
                let target = open + open * stretch / 20;
                let slack = (target / 100).max(2);
                out.truncate(kept);
                let mut spots = Vec::new();
                for (k, &s) in self.starts.iter().enumerate() {
                    let spot = if guard {
                        // Beyond the field it guards, as seen from home.
                        let field = *own[k].last()?;
                        let (dx, dy) = (field.0 - s.0, field.1 - s.1);
                        let long = dx.abs().max(dy.abs()).max(1);
                        let want = (field.0 + dx * 5 / long, field.1 + dy * 5 / long);
                        let quiet = |p: Pos| {
                            (out.iter())
                                .filter(|o| matches!(o.kind, Kind::Village | Kind::Shrine))
                                .all(|o| cheb(o.at, p) >= CAMP_CLEAR)
                        };
                        nearest(want, 8, &|p| free(p, &out) && quiet(p))?
                    } else {
                        // (Closer together where the land is short of room.)
                        let gap = if base {
                            BASE_GAP
                        } else {
                            z * (28 - 3 * stretch as i32) / 100
                        };
                        // Whether start `k` may have the piece at `p`, a walk
                        // of `d` from it.
                        let suits = |p: Pos, d: u32| {
                            let from_home = dist2(p, s);
                            let area = if !piece.owned {
                                // (Not one more in anyone's base.)
                                from_home > OUT_OF_BASE * OUT_OF_BASE
                            } else if base {
                                from_home <= BASE_AREA * BASE_AREA
                            } else {
                                from_home > OUT_OF_BASE * OUT_OF_BASE
                                    && from_home <= EXPANSION_AREA * EXPANSION_AREA
                            };
                            let apart = match pair.and(own[k].last()) {
                                Some(&last) => (PAIR_GAP..=PAIR_REACH).contains(&cheb(last, p)),
                                None => own[k].iter().all(|&o| cheb(o, p) >= gap),
                            };
                            // The fields fought over and the frontier are on
                            // the Heart's side of home.
                            let forward = piece.owned
                                || !matches!(
                                    piece.kind,
                                    Kind::GrubSeep | Kind::MarrowVein | Kind::FrontierSlot
                                )
                                || heart[tile_index(self.n, p)] <= heart[tile_index(self.n, s)];
                            area
                                && apart
                                && forward
                                && free(p, &out)
                                // Clearly this start's, and a natural
                                // expansion never on an enemy's doorstep.
                                && (0..self.starts.len()).filter(|&j| j != k).all(|j| {
                                    let theirs = u64::from(self.to(j, p));
                                    theirs * 4 >= u64::from(d) * 5
                                        && (!piece.owned
                                            || theirs * 100 >= u64::from(rush[k]) * 82)
                                })
                        };
                        let r = (target / 10) as i32 + 2;
                        let mut places: Vec<Pos> = (-r..=r)
                            .flat_map(|dy| (-r..=r).map(move |dx| (s.0 + dx, s.1 + dy)))
                            .filter(|&p| inside(p))
                            .filter(|&p| {
                                let d = self.to(k, p);
                                d.abs_diff(target) <= slack && suits(p, d)
                            })
                            .collect();
                        let kept = places.len().min(CHOICES);
                        for i in 0..kept {
                            let j = i + rng.below((places.len() - i) as u32) as usize;
                            places.swap(i, j);
                        }
                        places.truncate(kept);
                        // (Of places liked alike, whichever was drawn: they
                        // are in no order.)
                        places
                            .into_iter()
                            .map(|p| (likes(piece.kind, p), p))
                            .max_by_key(|&(like, _)| like)?
                            .1
                    };
                    out.push(Object {
                        kind: piece.kind,
                        at: spot,
                        owner: piece.owned.then_some(k as u8),
                        label: piece.label.into(),
                        once: false,
                    });
                    spots.push(spot);
                }
                Some(spots)
            })?;
            if !guard {
                before = Some((piece.kind, off, far));
                for (mine, spot) in own.iter_mut().zip(spots) {
                    mine.push(spot);
                }
            }
        }
        Some(out)
    }

    /// Whether every start gathers about as much by minutes 5, 10 and 15,
    /// taking the seeps and veins nearest first, as the map checker reckons
    /// it (`gc_mapcheck`'s `income`, here in whole numbers): the base's by
    /// the first minute, another every two minutes after it.
    pub(super) fn even_income(&self, objects: &[Object]) -> bool {
        let gathered: Vec<[u32; 3]> = (self.starts.iter().enumerate())
            .map(|(k, &s)| {
                let mut nodes: Vec<(u32, bool, bool)> = (objects.iter())
                    .filter(|o| matches!(o.kind, Kind::GrubSeep | Kind::MarrowVein))
                    .filter(|o| o.owner.is_none_or(|w| usize::from(w) == k))
                    .map(|o| {
                        let near = dist2(o.at, s) < OUT_OF_BASE * OUT_OF_BASE;
                        (
                            self.to(k, o.at).min(1 << 16),
                            near,
                            o.kind == Kind::MarrowVein,
                        )
                    })
                    .collect();
                nodes.sort_unstable();
                let mut expansions = 0;
                // Each node: the second it comes online, what it gives a
                // minute (hundredths) and what it holds.
                let nodes: Vec<(u32, u32, u32)> = (nodes.into_iter())
                    .map(|(walk, near, vein)| {
                        let (rate, holds) = if vein { (50, 3000) } else { (200, 7500) };
                        if near {
                            (60, rate * 60_000 / (600 + walk), holds)
                        } else {
                            expansions += 1;
                            (60 + 120 * expansions + walk * 8 / 100, rate * 90, holds)
                        }
                    })
                    .collect();
                [5, 10, 15].map(|minutes| {
                    (nodes.iter())
                        .map(|&(online, rate, holds)| {
                            let going = (minutes * 60u32).saturating_sub(online);
                            (going * rate / 6000).min(holds)
                        })
                        .sum()
                })
            })
            .collect();
        (0..3).all(|m| percent_apart(gathered.iter().map(|g| g[m])) <= SHARE_SPREAD_PERCENT)
    }

    /// One of each corner's `places` (Hollow Lung's rim Shrines), such that
    /// the walks to them from the nearest start are as equal as the land
    /// allows. `None` if a corner has none.
    pub(super) fn even_out(&self, places: &[Vec<Pos>]) -> Option<Vec<Pos>> {
        let walked: Vec<Vec<(u32, Pos)>> = (places.iter())
            .map(|corner| {
                (corner.iter())
                    .map(|&p| (self.all_to(p).into_iter().min().unwrap_or(u32::MAX), p))
                    .collect()
            })
            .collect();
        // Each corner's place at about a walk of `target`, and the worst
        // miss.
        let pick = |target: u32| -> Option<(u32, Vec<Pos>)> {
            let near: Option<Vec<(u32, Pos)>> = (walked.iter())
                .map(|corner| (corner.iter()).map(|&(d, p)| (d.abs_diff(target), p)).min())
                .collect();
            let near = near?;
            let worst = near.iter().map(|&(miss, _)| miss).max()?;
            Some((worst, near.into_iter().map(|(_, p)| p).collect()))
        };
        (walked.iter().flatten())
            .filter_map(|&(target, _)| pick(target))
            .min()
            .map(|(_, spots)| spots)
    }
}

/// How near a pair of the same things stand to each other, tiles.
const PAIR_GAP: i32 = 7;
const PAIR_REACH: i32 = 14;
/// Things out past the base stand further from the start than this, tiles
/// (clear of `BASE_AREA` in whole tiles, as the map checker has it).
const OUT_OF_BASE: i32 = BASE_AREA + 1;
/// How far from a hamlet or a Shrine a share's creeps camp, tiles: whoever
/// goes there doesn't wake them.
const CAMP_CLEAR: i32 = 16;
/// How far apart a base's own nodes stand, tiles.
const BASE_GAP: i32 = 11;

/// How near each start is to what is out in the wild so far: for each start
/// a sum over the sites, more for a nearer one.
pub(super) struct Pull(Vec<u32>);

impl Pull {
    pub(super) fn new(starts: usize) -> Pull {
        Pull(vec![0; starts])
    }

    /// The sums with one more site, a walk of `walks` from each start on a
    /// map `n` tiles across.
    fn with(&self, n: usize, walks: &[u32]) -> Vec<u32> {
        let half = n as u64 * 5;
        (self.0.iter().zip(walks))
            .map(|(&sum, &d)| sum + (1000 * half / (half + u64::from(d))) as u32)
            .collect()
    }

    /// Of `choices` (each with its walks from the starts), liked best
    /// first, the one of the better half that leaves alike starts the most
    /// equal, added to the sums.
    pub(super) fn choose(&mut self, n: usize, choices: &[(Pos, Vec<u32>)]) -> Option<Pos> {
        let better = &choices[..choices.len().div_ceil(2)];
        let (_, sums, at) = (better.iter())
            .map(|(p, walks)| {
                let sums = self.with(n, walks);
                (alike_percent_apart(&sums), sums, *p)
            })
            .min_by_key(|&(apart, _, _)| apart)?;
        self.0 = sums;
        Some(at)
    }

    /// How far apart alike starts' sums are, in percent.
    pub(super) fn percent_apart(&self) -> u32 {
        alike_percent_apart(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{describe_conquest, grow};
    use super::*;
    use crate::wilds::Wildness;

    /// Conquest land is nobody's turned copy: neither its ground nor where
    /// each start's things lie from it, though every start has the same
    /// things.
    #[test]
    fn no_side_of_conquest_land_is_a_copy() {
        for (tiles, players) in [(320, 4), (640, 6)] {
            let def = describe_conquest(tiles, 3, Wildness::Mixed).unwrap();
            let land = def.grown.expect("grown land, not the Classic map");
            let r = grow(tiles as u32, land);
            let n = tiles as usize;
            assert_eq!(r.starts.len(), players);
            let last = n * n - 1;
            let alike = (0..=last / 2).filter(|&i| r.land[i] == r.land[last - i]);
            assert!(
                alike.count() < last / 3,
                "{tiles}: half the map is the other's copy"
            );
            // Where each start's things lie, turned as its corner is.
            let lie = |k: usize| -> Vec<(Kind, Pos)> {
                let s = r.starts[k];
                let turn = if 2 * k < players { 1 } else { -1 };
                (def.objects[players..]
                    .iter()
                    .skip(k)
                    .step_by(players)
                    .take(8))
                .map(|o| (o.kind, (turn * (o.at.0 - s.0), turn * (o.at.1 - s.1))))
                .collect()
            };
            for k in 1..players {
                let (a, b) = (lie(0), lie(k));
                assert!(a.iter().zip(&b).all(|(a, b)| a.0 == b.0), "the same things");
                let same = a
                    .iter()
                    .zip(&b)
                    .filter(|(a, b)| dist2(a.1, b.1) <= 9)
                    .count();
                assert!(same <= 2, "{tiles}: start {k}'s things lie as start 0's do");
            }
        }
    }

    /// A pair of a kind the starts share goes by where they stand: a
    /// six-start map's middles are alike and its corners are alike.
    #[test]
    fn corners_are_alike_and_so_are_the_middles() {
        let six: Vec<usize> = (0..6).map(|k| start_group(k, 6)).collect();
        assert_eq!(six, [0, 1, 0, 0, 1, 0]);
        assert!((0..4).all(|k| start_group(k, 4) == 0));
        assert_eq!(alike_percent_apart(&[100, 50, 100, 100, 50, 90]), 10);
        assert_eq!(percent_apart([0, u32::MAX].into_iter()), 100);
    }
}
