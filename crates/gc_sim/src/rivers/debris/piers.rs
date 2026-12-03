//! Bridges in the water (docs/39-water-engine.md, section 4; stage 4): a
//! pier stands under every finished bridge tile off the banks. A piece of
//! debris that reaches one jams against it or strikes it and goes on. A
//! jam chokes its stretch's flow and pushes on its tile while the water is
//! up; small jams wash free when it falls. High water strains piers that
//! are already hurt, and catastrophic water sweeps weak spans away. A tile
//! that falls lets its jam go and floats on down as a wreck.

use super::{Blow, Kind, Piece, roll};
use crate::PlayerId;
use crate::rivers::{Band, FLOOD_RISE, Rivers};
use crate::structures::StructureHandle;
use crate::terrain::index_in;

/// Chance in a hundred a piece jams on a pier, by level (plain, braced,
/// reinforced with cutwaters).
pub const JAM_PERCENT: [u64; 3] = [40, 30, 10];
/// What a piece that strikes a pier takes off its tile, in ten-thousandths
/// of the tile's hit points per mass point at a steady river's pace, by
/// level. Four times that in a full flood (the square of the pace).
pub const STRIKE_PER_TEN_THOUSAND: [u32; 3] = [600, 400, 150];
/// The most mass a jam holds; more passes over or round it.
pub const JAM_MOST: u8 = 12;
/// A stretch's outflow each mass point of jam on it holds back, percent.
pub const CHOKE_PER_MASS: u8 = 5;
/// The most a stretch's outflow is held back, percent.
pub const CHOKE_MOST: u8 = 60;
/// What a jam's push takes off a plain tile a second while the water is up
/// a Minor flood, in ten-thousandths of its hit points per mass point
/// (braced two thirds, reinforced a third).
pub const PUSH_PER_TEN_THOUSAND: u32 = 10;
/// How much harder a jam pushes, by the band of the water: Minor, Flood,
/// Major, Catastrophic.
pub const PUSH_STAGE: [u32; 4] = [1, 2, 4, 4];
/// From Major water up, a pier under this much of its tile's hit points
/// (thousandths) is strained.
pub const STRAIN_BELOW: u16 = 750;
/// What straining takes off a tile a second, in ten-thousandths of its
/// hit points, by level.
pub const STRAIN_PER_TEN_THOUSAND: [u32; 3] = [50, 12, 0];
/// Catastrophic water sweeps away a span tile under this much of its hit
/// points (thousandths), by level: reinforced spans stand.
pub const SWEEP_BELOW: [u16; 3] = [500, 250, 0];
/// A blow that sweeps a tile away: all its hit points.
const SWEPT: u32 = 10_000;
/// A jam this heavy or lighter washes free once the water falls back
/// below a Minor flood (it holds in steady water).
pub const WASH_FREE_MASS: u8 = 3;

/// Seconds workers take to pull a piece out of a jam, per mass point
/// (the Clear order, at Standard tempo).
pub const UNJAM_SECONDS: u32 = 4;
/// Grub of timber each piece pulled out of a jam pays.
pub const UNJAM_GRUB: u32 = 1;
/// Seconds a burning jam takes to burn off a mass point (docs/39, "Burning
/// it").
pub const BURN_SECONDS: u8 = 3;
/// What a burning jam takes off the timber deck above it a second, in
/// ten-thousandths of its hit points, whatever its level (fire goes for
/// the deck, not the piers).
pub const DECK_BURN_PER_TEN_THOUSAND: u32 = 100;
/// Where a jammed piece lies: this far from the middle of the tile above
/// the pier towards it, against the pier's upstream face.
const JAMMED_ALONG: gc_fixed::Fx = gc_fixed::Fx::from_raw(26_214);

/// A jam against a bridge's pier, as seen (see [`Rivers::jams`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Jam {
    /// The river tile it lies on (above the pier): where workers clear it
    /// or a Burn order lights it.
    pub at: (i32, i32),
    /// The bridge tile over the pier, and its owner.
    pub deck: StructureHandle,
    pub owner: PlayerId,
    /// Its mass in all.
    pub mass: u8,
    pub burning: bool,
}

/// Where a piece tipped in would fetch up (see [`Rivers::drifts_to`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drift {
    /// The bridge tile over the pier it meets, its owner and pier level.
    pub deck: StructureHandle,
    pub owner: PlayerId,
    pub level: u8,
    /// The pier's river tile.
    pub at: (i32, i32),
    /// Tiles down the river to it, and seconds at the water's pace now.
    pub tiles: u16,
    pub seconds: u32,
}

/// A pier in the water: the river tile under a finished bridge tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pier {
    tile: u32,
    slot: StructureHandle,
    owner: PlayerId,
    /// 1 plain, 2 braced, 3 reinforced.
    level: u8,
    /// Its tile's hit points left, thousandths.
    left: u16,
}

impl Pier {
    /// The pier under bridge tile `slot`, `owner`'s, at `level`, with
    /// `left` thousandths of its hit points (its river tile is set when
    /// the rivers take it).
    pub(crate) fn new(slot: StructureHandle, owner: PlayerId, level: u8, left: u16) -> Pier {
        Pier {
            tile: 0,
            slot,
            owner,
            level,
            left,
        }
    }

    /// Its level as an index into the tables above.
    fn at(self) -> usize {
        usize::from(self.level.clamp(1, 3) - 1)
    }
}

impl Rivers {
    /// The piers standing now: each finished bridge tile off the banks
    /// (its tile and pier) that stands over running river. Refreshed each
    /// second.
    pub(crate) fn set_piers(
        &mut self,
        decks: impl Iterator<Item = (i32, i32, Pier)>,
        terrain: &crate::terrain::Terrain,
    ) {
        let mut piers = core::mem::take(&mut self.debris.piers);
        piers.clear();
        if self.any() {
            let n = self.side;
            piers.extend(decks.filter_map(|(x, y, pier)| {
                let i = index_in(n, x, y).filter(|&i| self.runs(terrain, i))?;
                Some(Pier {
                    tile: i as u32,
                    ..pier
                })
            }));
            piers.sort_unstable_by_key(|p| p.tile);
        }
        self.debris.piers = piers;
    }

    /// Where a piece tipped into river tile `(x, y)` would drift on the
    /// water as it stands now (the map's water `lift`): the first pier it
    /// would meet within `most` tiles down the river, and how long it
    /// would take to get there. Read only, for the computer players
    /// (docs/39-water-engine.md, section 5); `None` if it meets none, or
    /// `(x, y)` is not running river.
    pub fn drifts_to(
        &self,
        terrain: &crate::terrain::Terrain,
        x: i32,
        y: i32,
        lift: i32,
        most: u16,
    ) -> Option<Drift> {
        let (i, tiles, seconds) =
            self.drift_till(terrain, x, y, lift, most, |i| self.pier_on(i).is_some())?;
        let pier = self.pier_on(i)?;
        Some(Drift {
            deck: pier.slot,
            owner: pier.owner,
            level: pier.level,
            at: self.xy(i),
            tiles,
            seconds,
        })
    }

    /// Whether a piece tipped into river tile `(x, y)` would drift onto a
    /// tile `hits` picks (by `(x, y)`) within `most` tiles down the river,
    /// on the water as it stands now: if so, the tiles and seconds to it.
    /// Read only, as [`Rivers::drifts_to`].
    pub fn drifts_onto(
        &self,
        terrain: &crate::terrain::Terrain,
        x: i32,
        y: i32,
        lift: i32,
        most: u16,
        hits: impl Fn(i32, i32) -> bool,
    ) -> Option<(u16, u32)> {
        let (_, tiles, seconds) = self.drift_till(terrain, x, y, lift, most, |i| {
            let (x, y) = self.xy(i);
            hits(x, y)
        })?;
        Some((tiles, seconds))
    }

    /// Follow a piece from river tile `(x, y)` down the river, at the
    /// water's pace now, to the first tile `stop` picks within `most`
    /// tiles: that tile, the tiles to it and the seconds. None if it
    /// grounds before it gets there.
    fn drift_till(
        &self,
        terrain: &crate::terrain::Terrain,
        x: i32,
        y: i32,
        lift: i32,
        most: u16,
        stop: impl Fn(u32) -> bool,
    ) -> Option<(u32, u16, u32)> {
        let (flow, n) = (terrain.flow_layer(), self.side);
        let mut i = index_in(n, x, y).filter(|&i| self.runs(terrain, i))? as u32;
        // A piece that grounds on the way (a ford too shallow to float it
        // now) gets no further, as in the debris' own drift.
        if self.grounds(terrain, lift, i) {
            return None;
        }
        let mut millis = 0u32;
        for tiles in 1..=most {
            millis += self.millis_over(flow, lift, i);
            i = super::downstream(flow, &self.reach, n, i);
            if i == super::NO_TILE {
                return None;
            }
            if stop(i) {
                return Some((i, tiles, millis.div_ceil(1000)));
            }
            if self.grounds(terrain, lift, i) {
                return None;
            }
        }
        None
    }

    /// Milliseconds a floating piece takes to cross river tile `i`, at
    /// [`Rivers::pace`] (the debris' own drift, so the two agree).
    fn millis_over(&self, flow: &[u8], lift: i32, i: u32) -> u32 {
        let per_tick = self.pace(flow, lift, i).raw().max(1) as u64;
        let one = gc_fixed::Fx::ONE.raw() as u64;
        (1000 * one).div_ceil(per_tick * u64::from(crate::TICKS_PER_SECOND)) as u32
    }

    /// The pier on river tile `i`, if one stands there.
    fn pier_on(&self, i: u32) -> Option<Pier> {
        let piers = &self.debris.piers;
        (piers.binary_search_by_key(&i, |p| p.tile).ok()).map(|k| piers[k])
    }

    /// The mass jammed against the pier on tile `i` (lying on the tile
    /// above it).
    pub(super) fn jam_on(&self, i: u32) -> u8 {
        self.jammed_against(i).map(|p| p.kind.mass()).sum()
    }

    /// The pieces jammed against the pier on tile `i`, first in the pool
    /// first.
    fn jammed_against(&self, i: u32) -> impl Iterator<Item = &Piece> + '_ {
        (self.debris.pieces.iter().flatten()).filter(move |p| p.jammed && p.next == i)
    }

    /// Tile `i`'s `(x, y)`.
    fn xy(&self, i: u32) -> (i32, i32) {
        let n = self.side as u32;
        ((i % n) as i32, (i / n) as i32)
    }

    /// Floating piece `p` (in place `k`) has just come onto tile `p.tile`
    /// from tile `from`: if a pier stands there, it jams on it (true),
    /// lying back against its upstream face, or strikes it and goes on,
    /// with the map's water `lift`.
    pub(super) fn meet_pier(
        &mut self,
        p: &mut Piece,
        from: u32,
        k: usize,
        lift: i32,
        tick: u32,
    ) -> bool {
        let Some(pier) = self.pier_on(p.tile) else {
            return false;
        };
        let mass = p.kind.mass();
        let r = roll(self.seed, tick, (k as u64) << 32 | u64::from(p.tile));
        if r % 100 < JAM_PERCENT[pier.at()] {
            if self.jam_on(p.tile) + mass > JAM_MOST {
                // The jam is full: it passes over or round it.
                return false;
            }
            p.jammed = true;
            self.debris.jammed_on |= crate::events::owner_bit(pier.owner);
            p.next = p.tile;
            p.tile = from;
            p.along = JAMMED_ALONG;
            p.pace = gc_fixed::Fx::ZERO;
            return true;
        }
        // The square of its pace against the river's steady pace there.
        let up = self
            .water_on(lift, p.tile as usize)
            .clamp(0, i32::from(FLOOD_RISE)) as u32;
        let pace = 100 + 100 * up / u32::from(FLOOD_RISE);
        let blow = STRIKE_PER_TEN_THOUSAND[pier.at()] * u32::from(mass) * pace * pace / 10_000;
        self.debris.blows.push((pier.slot, blow));
        false
    }

    /// One second of the piers, with the map's water `lift`: burning jams
    /// burn down and the deck above with them; jams push on their tiles
    /// while the water is up and the small ones wash free when it falls;
    /// each stretch is choked by the jams on it; high water strains hurt
    /// piers and catastrophic water sweeps weak spans away.
    pub(super) fn weigh_piers(&mut self, lift: i32) {
        if !self.debris.fires.is_empty() {
            self.burn_jams();
        }
        self.debris.choke.fill(0);
        for k in 0..self.debris.piers.len() {
            let pier = self.debris.piers[k];
            let i = pier.tile;
            let s = usize::from(self.stretch_of[i as usize]);
            let rise = self.water_on(lift, i as usize);
            let band = (rise >= i32::from(Band::Minor.crest()))
                .then(|| Band::of(u16::try_from(rise).unwrap_or(u16::MAX)));
            let jam = self.jam_on(i);
            if jam > 0 {
                let lifted = self.lift_jam(i, band.is_some());
                match band {
                    // The water falling back loosens a small jam; a bigger
                    // one holds, and waits for the next rise.
                    None if lifted && jam <= WASH_FREE_MASS => self.wash_free(i),
                    None if lifted => self.settle_jam(i),
                    None => {}
                    Some(band) => {
                        let push = PUSH_PER_TEN_THOUSAND
                            * u32::from(jam)
                            * PUSH_STAGE[band as usize]
                            * (3 - pier.at() as u32)
                            / 3;
                        self.debris.blows.push((pier.slot, push.max(1)));
                    }
                }
                if let Some(c) = self.debris.choke.get_mut(s) {
                    *c = c
                        .saturating_add(jam.saturating_mul(CHOKE_PER_MASS))
                        .min(CHOKE_MOST);
                }
            }
            let Some(band) = band else {
                continue;
            };
            if band == Band::Catastrophic && pier.left < SWEEP_BELOW[pier.at()] {
                self.debris.blows.push((pier.slot, SWEPT));
            } else {
                let strain = STRAIN_PER_TEN_THOUSAND[pier.at()];
                if strain > 0 && band >= Band::Major && pier.left < STRAIN_BELOW {
                    self.debris.blows.push((pier.slot, strain));
                }
            }
        }
    }

    /// One second of the burning jams: each burns down a piece at a time
    /// ([`BURN_SECONDS`] a mass point) and the deck above it with it, until
    /// it is gone (or its pier is).
    fn burn_jams(&mut self) {
        let mut fires = core::mem::take(&mut self.debris.fires);
        fires.retain_mut(|fire| {
            let Some(pier) = self.pier_on(fire.pier) else {
                return false;
            };
            let pieces = &mut self.debris.pieces;
            let Some((k, piece)) = (pieces.iter().enumerate()).find_map(|(k, p)| {
                p.filter(|p| p.jammed && p.next == fire.pier)
                    .map(|p| (k, p))
            }) else {
                return false;
            };
            (self.debris.blows).push((pier.slot, DECK_BURN_PER_TEN_THOUSAND));
            // A new piece to burn down (the last one burnt, or pulled
            // out, or gone however it went): it starts from nothing, even
            // one jammed into the same place in the pool, which would
            // otherwise take over the seconds the last one burned and go
            // up at once.
            if usize::from(fire.piece) != k || fire.born != piece.born {
                fire.piece = k as u8;
                fire.born = piece.born;
                fire.seconds = 0;
            }
            fire.seconds += 1;
            if fire.seconds >= BURN_SECONDS * piece.kind.mass() {
                pieces[k] = None;
            }
            true
        });
        self.debris.fires = fires;
    }

    /// Rain puts out every burning jam.
    pub(crate) fn douse_jams(&mut self) {
        self.debris.fires.clear();
    }

    /// Whether the jam on the pier on tile `i` burns.
    fn burns(&self, i: u32) -> bool {
        self.debris.fires.iter().any(|f| f.pier == i)
    }

    /// The tiles the jams that don't burn yet lie on (one a piece), for the
    /// Burn order.
    pub(crate) fn unlit_jams(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        (self.debris.pieces.iter().flatten())
            .filter(|p| p.jammed && !self.burns(p.next))
            .map(|p| self.xy(p.tile))
    }

    /// Sets the jam lying on tile `(x, y)` alight (the Burn order; the
    /// world checks the weather). Whether one lay there unlit.
    pub(crate) fn light_jam(&mut self, x: i32, y: i32) -> bool {
        let Some(i) = index_in(self.side, x, y) else {
            return false;
        };
        let Some(pier) = (self.debris.pieces.iter().flatten())
            .find(|p| p.jammed && p.tile == i as u32 && !self.burns(p.next))
            .map(|p| p.next)
        else {
            return false;
        };
        let fires = &mut self.debris.fires;
        let at = fires.partition_point(|f| f.pier < pier);
        let fire = super::JamFire {
            pier,
            piece: u8::MAX,
            born: 0,
            seconds: 0,
        };
        fires.insert(at, fire);
        true
    }

    /// The jams against the piers standing now, one a pier.
    pub fn jams(&self) -> impl Iterator<Item = Jam> + '_ {
        (self.debris.piers.iter()).filter_map(|pier| {
            let first = self.jammed_against(pier.tile).next()?;
            Some(Jam {
                at: self.xy(first.tile),
                deck: pier.slot,
                owner: pier.owner,
                mass: self.jam_on(pier.tile),
                burning: self.burns(pier.tile),
            })
        })
    }

    /// Where each burning jam is (its first piece), in tiles.
    pub fn jam_fires(&self) -> impl Iterator<Item = gc_fixed::FxVec2> + '_ {
        (self.debris.fires.iter())
            .filter_map(|f| (self.jammed_against(f.pier).next()).map(|p| p.point(self.side)))
    }

    /// The piece in a jam lying on river tile `i` (against the pier below
    /// it) that workers pull out next, and its mass: the first in the
    /// pool.
    fn jammed_at(&self, i: u32) -> Option<(usize, u8)> {
        (self.debris.pieces.iter().enumerate()).find_map(|(k, p)| {
            p.filter(|p| p.jammed && p.tile == i)
                .map(|p| (k, p.kind.mass()))
        })
    }

    /// The mass of the piece workers pull out of a jam lying on tile
    /// `(x, y)` next, if a jam lies there (see [`UNJAM_SECONDS`]).
    pub(crate) fn jam_piece_at(&self, x: i32, y: i32) -> Option<u8> {
        let i = index_in(self.side, x, y)?;
        self.jammed_at(i as u32).map(|(_, mass)| mass)
    }

    /// Whether a jam lies on any tile of `area` (north-west tile, width,
    /// depth).
    pub(crate) fn jammed_in(&self, [x, y, w, d]: [i32; 4]) -> bool {
        (self.debris.pieces.iter().flatten()).any(|p| {
            let (px, py) = self.xy(p.tile);
            p.jammed && (x..x + w).contains(&px) && (y..y + d).contains(&py)
        })
    }

    /// Whether any piece is jammed anywhere (so a worker's area is worth
    /// searching for jams).
    pub(crate) fn any_jam(&self) -> bool {
        (self.debris.pieces.iter().flatten()).any(|p| p.jammed)
    }

    /// Workers pull the piece of `mass` they were working out of the jam
    /// lying on tile `(x, y)` and drag it ashore. Whether it was still the
    /// next to come out (another worker may have pulled it first).
    pub(crate) fn pull_jam(&mut self, x: i32, y: i32, mass: u8) -> bool {
        let Some(i) = index_in(self.side, x, y) else {
            return false;
        };
        let Some((k, _)) = self.jammed_at(i as u32).filter(|&(_, m)| m == mass) else {
            return false;
        };
        self.debris.pieces[k] = None;
        true
    }

    /// The players (a bit each) whose bridges debris jammed on this tick,
    /// told once (and forgotten).
    pub(crate) fn take_jammed(&mut self) -> u8 {
        core::mem::take(&mut self.debris.jammed_on)
    }

    /// Marks the jam on the pier on tile `i` lifted if the water is `up`
    /// there; whether it has been since it jammed.
    fn lift_jam(&mut self, i: u32, up: bool) -> bool {
        let mut lifted = false;
        for p in self.debris.pieces.iter_mut().flatten() {
            if p.jammed && p.next == i {
                p.lifted |= up;
                lifted |= p.lifted;
            }
        }
        lifted
    }

    /// The water fell back from the jam on the pier on tile `i` and it
    /// held: it is no longer lifted.
    fn settle_jam(&mut self, i: u32) {
        for p in self.debris.pieces.iter_mut().flatten() {
            if p.jammed && p.next == i {
                p.lifted = false;
            }
        }
    }

    /// The jam on the pier on tile `i` breaks up and floats on, past it
    /// (put out, if it burned).
    fn wash_free(&mut self, i: u32) {
        self.debris.fires.retain(|f| f.pier != i);
        for p in self.debris.pieces.iter_mut().flatten() {
            if p.jammed && p.next == i {
                p.jammed = false;
                p.lifted = false;
                p.tile = i;
                p.along = gc_fixed::Fx::ZERO;
                p.entered = false;
            }
        }
    }

    /// A bridge tile at `(x, y)` fell on tick `tick`: its jam lets go, and
    /// if it stood over running river its wreck floats on down.
    pub(crate) fn bridge_fell(
        &mut self,
        terrain: &crate::terrain::Terrain,
        x: i32,
        y: i32,
        tick: u32,
    ) {
        let Some(i) = index_in(self.side, x, y).filter(|&i| self.runs(terrain, i)) else {
            return;
        };
        let i = i as u32;
        self.wash_free(i);
        // Nothing on it any more, until the piers are next weighed.
        self.debris.piers.retain(|p| p.tile != i);
        let r = roll(self.seed, tick, u64::from(i) << 2 | 2);
        let wreck = Piece::new(Kind::Wreck, i, super::across(r), false, tick);
        // Some places are kept for wrecks; with all of them taken it sinks.
        self.debris.put(wreck);
    }

    /// What the debris and the water did to bridges this tick, for the
    /// world to apply (and clear).
    pub(crate) fn blows(&mut self) -> &mut alloc::vec::Vec<Blow> {
        &mut self.debris.blows
    }

    /// How much of stretch `s`'s outflow its jams hold back, percent.
    pub(crate) fn choke(&self, s: usize) -> u8 {
        self.debris.choke.get(s).copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{JamFire, Kind, Piece};
    use super::*;

    /// Rivers with one pier, on tile 10, and a fire lit on its jam.
    fn burning() -> Rivers {
        let mut r = Rivers::default();
        let slot = StructureHandle {
            index: 0,
            generation: 0,
        };
        r.debris.piers = alloc::vec![Pier {
            tile: 10,
            ..Pier::new(slot, 0, 1, 1000)
        }];
        r.debris.fires = alloc::vec![JamFire {
            pier: 10,
            piece: u8::MAX,
            born: 0,
            seconds: 0,
        }];
        r
    }

    /// A piece of `kind` jammed against the pier on tile 10.
    fn jammed(kind: Kind) -> Option<Piece> {
        let mut p = Piece::new(kind, 9, 0, false, 0);
        p.next = 10;
        p.jammed = true;
        Some(p)
    }

    /// Seconds of burning the piece in pool place 0 lasts.
    fn seconds_to_burn(r: &mut Rivers) -> u32 {
        let born = r.debris.pieces[0].map(|p| p.born);
        for s in 1..=60 {
            r.burn_jams();
            if r.debris.pieces[0].map(|p| p.born) != born {
                return s;
            }
        }
        panic!("it never burnt down");
    }

    #[test]
    fn a_piece_jammed_where_the_last_burnt_down_burns_its_own_time() {
        let mut r = burning();
        r.debris.pieces = alloc::vec![jammed(Kind::Raft)];
        let raft = u32::from(BURN_SECONDS * Kind::Raft.mass());
        assert_eq!(seconds_to_burn(&mut r), raft);
        // A log jams into the place the raft burnt out of.
        let mut log = jammed(Kind::Log);
        log.as_mut().unwrap().born = 1;
        r.debris.pieces[0] = log;
        let log = u32::from(BURN_SECONDS * Kind::Log.mass());
        assert_eq!(seconds_to_burn(&mut r), log);
    }

    #[test]
    fn a_piece_jammed_where_a_burning_one_was_pulled_burns_its_own_time() {
        let mut r = burning();
        r.side = 16;
        r.debris.pieces = alloc::vec![jammed(Kind::Raft)];
        for _ in 0..8 {
            r.burn_jams();
        }
        // Workers drag the raft out a second before it would burn down.
        assert!(r.pull_jam(9, 0, Kind::Raft.mass()));
        let mut log = jammed(Kind::Log);
        log.as_mut().unwrap().born = 1;
        r.debris.pieces[0] = log;
        let log = u32::from(BURN_SECONDS * Kind::Log.mass());
        assert_eq!(seconds_to_burn(&mut r), log);
    }

    /// However the burning piece's place in the pool was emptied (a piece
    /// floating off the map, or another put in over it, empties one with
    /// no word to the fire), a piece jammed into it burns its own time.
    #[test]
    fn a_piece_jammed_where_a_burning_one_went_any_way_burns_its_own_time() {
        let mut r = burning();
        r.debris.pieces = alloc::vec![jammed(Kind::Raft)];
        for _ in 0..8 {
            r.burn_jams();
        }
        r.debris.pieces[0] = None;
        let mut log = jammed(Kind::Log);
        log.as_mut().unwrap().born = 1;
        r.debris.pieces[0] = log;
        let log = u32::from(BURN_SECONDS * Kind::Log.mass());
        assert_eq!(seconds_to_burn(&mut r), log);
    }
}
