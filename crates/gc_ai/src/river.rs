//! How the computer players read a river's floods (docs/39-water-engine.md,
//! section 5, "What the computer players do"; stage 5): when a flood's
//! crest reaches a ford, against how long their army takes to get over
//! it, so they cross before it, wait for it to pass and go over on the
//! falling water, or hold a wave short of the ford.
//!
//! A mind reads a front from the river's warning (8 s ahead, 15 s for a
//! Major, 30 s for a catastrophic flood). A General or Warlord also reads
//! it as soon as it sets off where its side has eyes on the river: troops
//! or a building near the stretch it started in ([`SEEN_FROM`]).

use crate::difficulty::Difficulty;
use crate::perception::to_fx_vec;
use gc_sim::rivers::{Band, FALL_SECONDS, Front, HIGH_SECONDS, PLAIN_STEP, Rivers, WADING_DEPTH};
use gc_sim::{TICKS_PER_SECOND, World};
use glam::Vec2;

/// How much a level does with the rivers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum RiverUse {
    /// Keeps off fords the river has shut or a told flood is coming down
    /// on (stage 4), nothing more: the Recruit.
    #[default]
    Reads,
    /// Also times its crossings against told floods, keeps its army off a
    /// floodplain a Major flood is coming down on, and braces a bridge
    /// rafts threaten: the Veteran.
    Times,
    /// Also sees a flood set off upstream where it has eyes, waits for a
    /// crest to pass and crosses on the falling water, and tips rafts and
    /// fells bank woods into the river above enemy bridges: the General.
    Uses,
    /// Also splits a wave to get what fits over between crests, times its
    /// rafts tightly to ride a crest, and tips rafts at armies in a ford
    /// below: the Warlord.
    Masters,
}

impl RiverUse {
    pub fn of(level: Difficulty) -> RiverUse {
        match level {
            Difficulty::Recruit => RiverUse::Reads,
            Difficulty::Veteran => RiverUse::Times,
            Difficulty::General => RiverUse::Uses,
            Difficulty::Warlord => RiverUse::Masters,
        }
    }
}

/// Whether everyone knows of front `f`: the river's own warning has been
/// given, or it is a Major or catastrophic flood, which is told map-wide
/// as soon as it is rolled ([`Band::lead_seconds`] ahead).
pub fn told(f: &Front) -> bool {
    f.warned() || f.band() >= Band::Major
}

/// How near the stretch a flood set off in (its middle) a mind needs
/// troops or a building to see it go before the river's warning, tiles.
pub const SEEN_FROM: f32 = 20.0;

/// The width the minds count a ford, tiles, and the seconds they keep in
/// hand over a crossing's time before a crest.
pub const FORD_WIDTH: u32 = 4;
pub const CREST_MARGIN: u32 = 5;

/// The seconds an army of `regiments` needs before a crest to be sure of
/// getting over a ford: [`crossing_seconds`] on a [`FORD_WIDTH`] ford, and
/// [`CREST_MARGIN`] over.
pub fn crossing_need(regiments: usize) -> u32 {
    crossing_seconds(regiments, FORD_WIDTH) + CREST_MARGIN
}

/// A flood of `band` named in a journal line ("a great flood", "a major
/// flood", "a flood"), with a capital at the start of a sentence.
pub fn flood_name(band: Band, capital: bool) -> &'static str {
    match (band, capital) {
        (Band::Catastrophic, true) => "A great flood",
        (Band::Catastrophic, false) => "a great flood",
        (Band::Major, true) => "A major flood",
        (Band::Major, false) => "a major flood",
        (_, true) => "A flood",
        (_, false) => "a flood",
    }
}

/// The middle of tile `(x, y)`.
pub(crate) fn tile_mid((x, y): (i32, i32)) -> Vec2 {
    Vec2::new(x as f32 + 0.5, y as f32 + 0.5)
}

/// Where front `f` set off: the middle of its first stretch.
fn set_off(rivers: &Rivers, f: &Front) -> Vec2 {
    tile_mid(rivers.middle(f.start()))
}

/// Whether a mind of `level` whose side has eyes at `eyes` sees a flood
/// that set off at `from` and is `told` or not (see [`told`]).
fn sees(told: bool, from: Vec2, level: RiverUse, eyes: impl IntoIterator<Item = Vec2>) -> bool {
    told || level >= RiverUse::Uses && eyes.into_iter().any(|e| e.distance(from) <= SEEN_FROM)
}

/// Whether a mind of `level` with eyes at `eyes` sees front `f`.
pub fn front_seen(
    rivers: &Rivers,
    f: &Front,
    level: RiverUse,
    eyes: impl IntoIterator<Item = Vec2>,
) -> bool {
    told(f) || sees(false, set_off(rivers, f), level, eyes)
}

/// The seconds an army of `regiments` takes to get over a ford `width`
/// tiles wide (docs/39, section 6: a raid of 2 to 4 regiments 10 to 16 s
/// on a 4-wide ford, an army of 20 about a minute).
pub fn crossing_seconds(regiments: usize, width: u32) -> u32 {
    4 + 3 * regiments as u32 * 4 / width.max(2)
}

/// A flood coming down on a ford, read off the rivers.
#[derive(Clone, Debug, PartialEq)]
pub struct Crest {
    /// The ford's tiles, as `(column, row)`, sorted by row (with any summer
    /// fords on its stretch, and the deep bed a dam above has bared there),
    /// but for those a bridge spans.
    pub ford: Vec<(i32, i32)>,
    /// The ford's middle, in tiles.
    pub at: Vec2,
    /// The tick its crest reaches the ford, and the tick the water has
    /// fallen off it again.
    pub arrives: u32,
    pub clears: u32,
    pub band: Band,
    /// Whether everyone has been told of it (see [`told`]).
    pub warned: bool,
    /// The middle of the stretch it set off in.
    pub from: Vec2,
}

impl Crest {
    /// How near `p` its ford comes, tiles.
    pub fn distance(&self, p: Vec2) -> f32 {
        (self.ford.iter())
            .map(|&t| tile_mid(t).distance(p))
            .fold(f32::MAX, f32::min)
    }

    /// Whether `p` is on its ford.
    pub fn covers(&self, p: Vec2) -> bool {
        let at = (p.y.floor() as i32, p.x.floor() as i32);
        (self.ford)
            .binary_search_by_key(&at, |&(x, y)| (y, x))
            .is_ok()
    }

    /// Whether, at tick `now`, it reaches its ford within `seconds` (or
    /// has reached it and the water is still up).
    pub fn cuts(&self, now: u32, seconds: u32) -> bool {
        self.arrives <= now + seconds * TICKS_PER_SECOND && now < self.clears
    }

    /// Whole seconds from `now` till its crest reaches the ford (0 once
    /// it has).
    pub fn seconds_to(&self, now: u32) -> u32 {
        self.arrives.saturating_sub(now).div_ceil(TICKS_PER_SECOND)
    }

    /// Whether a mind of `level` whose side has eyes at `eyes` sees it.
    pub fn seen(&self, level: RiverUse, eyes: impl IntoIterator<Item = Vec2>) -> bool {
        sees(self.warned, self.from, level, eyes)
    }
}

/// The floods of Flood band or more on their way to a ford, or over one
/// now, at the world's tick: one for each ford and front (none while no
/// front runs, so it costs nothing on a dry day).
pub fn crests(world: &World) -> Vec<Crest> {
    let rivers = world.flood().rivers();
    // (A front over, the water may still stand over a ford a while.)
    if !(rivers.running() || rivers.shut()) || world.is_scratch() {
        return Vec::new();
    }
    let now = world.tick_count();
    // Each front once: where it set off, and whether it is told.
    let fronts: Vec<(&Front, Vec2, bool)> = (rivers.fronts())
        .map(|f| (f, set_off(rivers, f), told(f)))
        .collect();
    let high = (HIGH_SECONDS + FALL_SECONDS) * TICKS_PER_SECOND;
    let mut out = Vec::new();
    for (s, fords) in &ways_over(rivers) {
        let s = *s;
        // When each crest gets there and falls again.
        let mut coming: Vec<(u32, u32, Band, bool, Vec2)> = (fronts.iter())
            .filter_map(|&(f, from, warned)| {
                let c = rivers.arriving(s, f)?;
                let arrives = now + c.seconds * TICKS_PER_SECOND;
                Some((arrives, arrives + high, Band::of(c.crest), warned, from))
            })
            .filter(|&(_, _, band, ..)| band >= Band::Flood)
            .collect();
        let band = Band::of(rivers.reading(s, 0).rise);
        let up = band >= Band::Flood || fords.iter().any(|&(y, x)| rivers.shuts(x, y));
        if coming.is_empty() && !up {
            continue;
        }
        let ford: Vec<(i32, i32)> = (fords.iter().map(|&(y, x)| (x, y)))
            .filter(|&t| !world.terrain().on_deck(to_fx_vec(tile_mid(t))))
            .collect();
        if ford.is_empty() {
            continue;
        }
        let at = (ford.iter()).fold(Vec2::ZERO, |a, &t| a + tile_mid(t)) / ford.len() as f32;
        // A crest gone by with the water still high over the ford, or the
        // ford still shut: plain to see, and it falls within the time a
        // crest takes to.
        if coming.is_empty() {
            coming.push((now, now + FALL_SECONDS * TICKS_PER_SECOND, band, true, at));
        }
        out.extend(
            (coming.into_iter()).map(|(arrives, clears, band, warned, from)| Crest {
                ford: ford.clone(),
                at,
                arrives,
                clears,
                band,
                warned,
                from,
            }),
        );
    }
    out
}

/// The tiles troops wade over each stretch of river, as `(row, column)`
/// sorted, by stretch: its fords and summer fords, and any deep bed the low
/// water below a dam has bared.
pub fn ways_over(rivers: &Rivers) -> Vec<(usize, Vec<(i32, i32)>)> {
    let mut out: Vec<_> = (rivers.ford_groups())
        .map(|(s, fords)| (s, fords.to_vec()))
        .collect();
    if !rivers.any_bared() {
        return out;
    }
    for (x, y) in rivers.bared_tiles() {
        let Some(s) = rivers.stretch_at(x, y) else {
            continue;
        };
        match out.iter_mut().find(|g| g.0 == s) {
            Some(g) => g.1.push((y, x)),
            None => out.push((s, vec![(y, x)])),
        }
    }
    for (_, tiles) in &mut out {
        tiles.sort_unstable();
        tiles.dedup();
    }
    out
}

/// The widest water [`leads_over`] looks across, tiles.
const WIDEST: i32 = 20;

/// Whether troops can wade from bank to bank over the water tile `t`
/// (straight or slantwise), where `wades` says which deep tiles they can
/// besides the ground's own fords.
pub fn leads_over(
    terrain: &crate::terrain::Terrain,
    t: (i32, i32),
    wades: impl Fn((i32, i32)) -> bool,
) -> bool {
    let lands = |(dx, dy): (i32, i32)| {
        for k in 0..WIDEST {
            let at = (t.0 + dx * k, t.1 + dy * k);
            let p = tile_mid(at);
            if !terrain.water(p) && terrain.walkable(p) {
                return true;
            }
            if terrain.blocked(p) && !wades(at) {
                return false;
            }
        }
        false
    };
    [(1, 0), (0, 1), (1, 1), (1, -1)]
        .iter()
        .any(|&(dx, dy)| lands((dx, dy)) && lands((-dx, -dy)))
}

/// The soonest crest in `crests` a mind of `level` with eyes at `eyes`
/// sees, whose ford lies within `reach` of `p` and which cuts it within
/// `seconds` of `now`.
pub fn cutting(
    crests: &[Crest],
    p: Vec2,
    reach: f32,
    now: u32,
    seconds: u32,
    level: RiverUse,
    eyes: impl Iterator<Item = Vec2> + Clone,
) -> Option<&Crest> {
    (crests.iter())
        .filter(|c| c.cuts(now, seconds) && c.distance(p) <= reach)
        .filter(|c| c.seen(level, eyes.clone()))
        .min_by_key(|c| c.arrives)
}

/// How many stretches below a dam the minds reckon its flood reaches.
pub const DAM_REACH: usize = 6;

/// The stretches the flood of a dam on stretch `s` runs down: `s` and
/// [`DAM_REACH`] below it.
pub fn below_dam(rivers: &Rivers, s: usize) -> Vec<usize> {
    let mut out = vec![s];
    while out.len() <= DAM_REACH {
        match rivers.below(out[out.len() - 1]) {
            Some(b) => out.push(b),
            None => break,
        }
    }
    out
}

/// The middle tile of a loaded dam (see [`Rivers::dam_loaded`]) of a player
/// `enemy` says is an enemy, whose flood would come down on the
/// floodplain at `p`. Never for a Recruit.
pub fn enemy_dam_above(
    world: &World,
    p: Vec2,
    level: RiverUse,
    enemy: impl Fn(gc_sim::PlayerId) -> bool,
) -> Option<(i32, i32)> {
    let rivers = world.flood().rivers();
    if level < RiverUse::Times || rivers.dams().is_empty() || world.is_scratch() {
        return None;
    }
    let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
    if !rivers.on_floodplain(x, y) {
        return None;
    }
    let s = rivers.stretch_at(x, y)?;
    (rivers.dams().iter().enumerate())
        .filter(|&(k, _)| world.dam_worker(k).is_some_and(&enemy) && rivers.dam_loaded(k))
        .find(|(_, d)| below_dam(rivers, d.stretch()).contains(&s))
        .map(|(_, d)| d.at())
}

/// How soon before a Major flood reaches a floodplain the minds clear
/// off it, seconds.
pub const OFF_THE_PLAIN: u32 = 60;

/// The Major (or greater) flood that will put the floodplain at `p` under,
/// if `p` is floodplain and a mind of `level` with eyes at `eyes` sees one
/// coming within [`OFF_THE_PLAIN`], or over it now. Never for a Recruit.
pub fn plain_flood(
    world: &World,
    p: Vec2,
    level: RiverUse,
    eyes: impl Iterator<Item = Vec2> + Clone,
) -> Option<Band> {
    let rivers = world.flood().rivers();
    if level < RiverUse::Times || !rivers.running() || world.is_scratch() {
        return None;
    }
    let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
    if !rivers.on_floodplain(x, y) {
        return None;
    }
    let s = rivers.stretch_at(x, y)?;
    let over = rivers.reading(s, 0).rise;
    if Band::of(over) >= Band::Major && over >= Band::Major.crest() {
        return Some(Band::of(over));
    }
    (rivers.fronts())
        .filter(|f| front_seen(rivers, f, level, eyes.clone()))
        .filter_map(|f| rivers.arriving(s, f))
        .filter(|c| c.seconds <= OFF_THE_PLAIN && Band::of(c.crest) >= Band::Major)
        .map(|c| Band::of(c.crest))
        .max()
}

/// The seconds until a flood has the ground at `p` too deep to stand on (0
/// while it has): a ford one of `crests` is coming down on, or floodplain, if
/// a mind of `level` with eyes at `eyes` sees a flood high enough coming (the
/// low ground by the river goes under in most, the high ground in none but
/// the greatest). Never on a bridge.
pub fn drowns<'a>(
    world: &World,
    p: Vec2,
    crests: impl IntoIterator<Item = &'a Crest>,
    level: RiverUse,
    eyes: impl Iterator<Item = Vec2> + Clone,
) -> Option<u32> {
    let rivers = world.flood().rivers();
    let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
    rivers.stretch_at(x, y)?;
    let land = world.terrain();
    if land.on_deck(to_fx_vec(p)) {
        return None;
    }
    if rivers.shuts(x, y) {
        return Some(0);
    }
    if rivers.kept(x, y) {
        return None;
    }
    if !rivers.on_floodplain(x, y) {
        let now = world.tick_count();
        return (crests.into_iter())
            .filter(|c| now < c.clears && c.covers(p))
            .map(|c| c.seconds_to(now))
            .min();
    }
    // As the river shuts it: in bands of height, a wading depth under.
    let above = land.height(to_fx_vec(p)) - i32::from(land.tile_level(x, y));
    let step = i32::from(PLAIN_STEP);
    let need = above - above.rem_euclid(step) + step / 2 + i32::from(WADING_DEPTH);
    let now = i32::from(land.rise()) + rivers.over_plain(x, y)?;
    if now >= need && !rivers.would_keep(x, y, now) {
        return Some(0);
    }
    let still = i32::from(land.rise()) + i32::from(rivers.swell(x, y));
    (rivers.fronts())
        .filter(|f| front_seen(rivers, f, level, eyes.clone()))
        .filter_map(|f| rivers.arriving_on_plain(x, y, f))
        .filter(|c| {
            let high = still + i32::from(c.crest);
            high >= need && !rivers.would_keep(x, y, high)
        })
        .map(|c| c.seconds)
        .min()
}

/// The nearest ground to `p` within `reach` tiles that a mind can stand
/// on and that is no floodplain.
pub fn off_the_plain(
    world: &World,
    terrain: &crate::terrain::Terrain,
    p: Vec2,
    reach: i32,
) -> Option<Vec2> {
    let rivers = world.flood().rivers();
    let (cx, cy) = (p.x.floor() as i32, p.y.floor() as i32);
    for r in 1..=reach {
        let best = (-r..=r)
            .flat_map(|d| [(d, -r), (d, r), (-r, d), (r, d)])
            .map(|(dx, dy)| (cx + dx, cy + dy))
            .filter(|&(x, y)| !rivers.on_floodplain(x, y) && rivers.stretch_at(x, y).is_none())
            .map(tile_mid)
            .filter(|&q| terrain.walkable(q) && !terrain.water(q))
            .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
        if best.is_some() {
            return best;
        }
    }
    None
}

/// A Major flood, told, that reaches the ford `ford` at tick `arrives`, for
/// tests.
#[cfg(test)]
pub(crate) fn flood_on(ford: Vec<(i32, i32)>, arrives: u32) -> Crest {
    let n = ford.len() as f32;
    let at = (ford.iter()).fold(Vec2::ZERO, |a, &t| a + tile_mid(t)) / n;
    Crest {
        ford,
        at,
        arrives,
        clears: arrives + (HIGH_SECONDS + FALL_SECONDS) * TICKS_PER_SECOND,
        band: Band::Major,
        warned: true,
        from: Vec2::new(40.0, 40.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_times_follow_the_design() {
        // A raid on a 4-wide ford, and an army of 20 about a minute.
        assert_eq!(crossing_seconds(2, 4), 10);
        assert_eq!(crossing_seconds(4, 4), 16);
        assert_eq!(crossing_seconds(20, 4), 64);
        // A narrow ford is counted 2 wide at least.
        assert_eq!(crossing_seconds(4, 1), crossing_seconds(4, 2));
    }

    fn crest(arrives: u32, warned: bool) -> Crest {
        Crest {
            warned,
            ..flood_on(vec![(10, 10), (11, 10)], arrives)
        }
    }

    #[test]
    fn a_crest_cuts_a_crossing_it_reaches_before_the_army_is_over() {
        let c = crest(30 * TICKS_PER_SECOND, true);
        // 30 s off: a 16 s crossing gets over, a 40 s one doesn't.
        assert!(!c.cuts(0, 16));
        assert!(c.cuts(0, 40));
        // Over the ford now, and till the water falls.
        assert!(c.cuts(40 * TICKS_PER_SECOND, 1));
        assert!(!c.cuts(c.clears, 1));
        assert_eq!(c.seconds_to(0), 30);
    }

    #[test]
    fn only_the_harder_minds_see_a_flood_set_off_before_its_warning() {
        let c = crest(60 * TICKS_PER_SECOND, false);
        let near = [Vec2::new(45.0, 40.0)];
        let far = [Vec2::new(200.0, 40.0)];
        assert!(!c.seen(RiverUse::Times, near));
        assert!(c.seen(RiverUse::Uses, near));
        assert!(!c.seen(RiverUse::Masters, far));
        // Warned, everyone sees it.
        assert!(crest(0, true).seen(RiverUse::Reads, far));
        let all = [c];
        assert!(
            cutting(
                &all,
                Vec2::new(10.0, 10.0),
                5.0,
                0,
                70,
                RiverUse::Uses,
                near.into_iter()
            )
            .is_some()
        );
        assert!(
            cutting(
                &all,
                Vec2::new(10.0, 10.0),
                5.0,
                0,
                70,
                RiverUse::Times,
                near.into_iter()
            )
            .is_none()
        );
        assert!(
            cutting(
                &all,
                Vec2::new(90.0, 10.0),
                5.0,
                0,
                70,
                RiverUse::Uses,
                near.into_iter()
            )
            .is_none()
        );
    }
}
