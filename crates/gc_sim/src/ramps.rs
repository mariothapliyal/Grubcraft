//! Siege ramps (docs/48-siege.md, "The siege kit"): a drawn work of its
//! own, built up a cliff at one of the ramp sites a Siege map writes.
//!
//! Ground heights never change in a match, so each site is written into
//! the map as a sloped apron already climbing the cliff, [`RAMP_WIDTH`]
//! tiles across, and the Siege shuts it to everyone when it is laid (a
//! count of its own on each tile, as a hidden way is shut; a ramp tile
//! being built adds none). An attacker's
//! worker draws a ramp from the site's foot to its top (`Command::BuildWall`
//! or `Command::DrawLine` with the faction's ramp building); it is laid
//! whole, a tile at a time from the foot up, as a bridge goes out from the
//! bank. A finished tile opens its ground, which is already the slope the
//! climbing, downhill and sight rules read. A ramp tile falls to blows like
//! a bridge tile: the ground shuts again, and those on it drop to the foot,
//! hurt and in disorder.

use alloc::vec::Vec;

use crate::brigades::Brigades;
use crate::conquest::{Conquest, overlaps};
use crate::drawn::DrawnPath;
use crate::nav::Nav;
use crate::regiments::Regiments;
use crate::structures::{BuildingStats, LINE, Refusal, Role, Structures};
use crate::walls::{Laying, Line, WallTile, tiles_area};
use crate::{FxVec2, PlayerId, StateHasher, UnitStats};

/// A ramp's width across, in tiles: a column three abreast or the widest
/// monster goes up it.
pub const RAMP_WIDTH: u8 = 5;

/// The most ramp sites a Siege lays.
pub const MAX_RAMPS: usize = 4;

/// How near a drawn ramp's two ends must come to a site's foot and top,
/// in tiles (the larger of across and down).
pub const SNAP_TILES: i32 = 4;

/// Hit points each soldier on a ramp tile that falls loses: as for a
/// bridge tile.
pub const DROP_HP: u32 = crate::bridges::DROP_HP;

/// A ramp site the map writes: a sloped apron from `foot` up to `top`
/// ([`RAMP_WIDTH`] tiles across), shut until a ramp is built on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RampSetup {
    pub foot: (i16, i16),
    pub top: (i16, i16),
}

impl RampSetup {
    /// Its foot and top tiles.
    pub fn ends(&self) -> ((i32, i32), (i32, i32)) {
        let t = |p: (i16, i16)| (i32::from(p.0), i32::from(p.1));
        (t(self.foot), t(self.top))
    }

    /// Its centre line, foot to top.
    pub fn path(&self) -> DrawnPath {
        let (foot, top) = self.ends();
        DrawnPath::straight(foot, top)
    }

    /// Its tiles, ordered from the foot up (a map's checker keeps them
    /// on the map).
    pub fn tiles(&self) -> Vec<(i32, i32)> {
        self.band(RAMP_WIDTH)
    }

    /// The tiles of its middle `width` tiles across, foot to top.
    pub fn band(&self, width: u8) -> Vec<(i32, i32)> {
        // The band, squared off at both ends: no tile reaches more than
        // half a tile past the foot or the top (in half tiles here).
        let (foot, top) = self.ends();
        let half = |t: (i32, i32)| (i64::from(2 * t.0 + 1), i64::from(2 * t.1 + 1));
        let (f, t) = (half(foot), half(top));
        let d = (t.0 - f.0, t.1 - f.1);
        let len = (d.0 * d.0 + d.1 * d.1).isqrt();
        let mut band = self.path().curve().band(width);
        band.retain(|&c| {
            let c = half(c);
            let along = (c.0 - f.0) * d.0 + (c.1 - f.1) * d.1;
            along >= -len && along <= len * len + len
        });
        band
    }

    /// The row of `tiles` (its tiles, see [`RampSetup::tiles`]) right
    /// across the foot, where builders start.
    pub fn foot_row(&self, tiles: &[(i32, i32)]) -> Vec<(i32, i32)> {
        let [foot, _] = self.path().curve().band_ends(tiles);
        foot
    }

    /// The tiles it shuts on a map `tiles` across, in runs along each row.
    pub fn boxes(&self, tiles: u32) -> Vec<[i32; 4]> {
        let on = |v: i32| (0..tiles as i32).contains(&v);
        let mut rows: Vec<(i32, i32)> = (self.tiles().into_iter())
            .filter(|&(x, y)| on(x) && on(y))
            .map(|(x, y)| (y, x))
            .collect();
        rows.sort_unstable();
        rows.dedup();
        crate::flood::runs_of(&rows)
    }

    /// Whether `a` and `b`, the ends of a drawn line, come near its foot
    /// and top (either way round).
    fn drawn_along(&self, a: (i32, i32), b: (i32, i32)) -> bool {
        let near =
            |p: (i32, i32), q: (i32, i32)| (p.0 - q.0).abs().max((p.1 - q.1).abs()) <= SNAP_TILES;
        let (foot, top) = self.ends();
        near(a, foot) && near(b, top) || near(a, top) && near(b, foot)
    }

    /// The middle of its foot, where builders gather and a fallen ramp's
    /// soldiers land.
    pub fn foot_point(&self) -> FxVec2 {
        centre(self.ends().0)
    }

    /// The middle of its top.
    pub fn top_point(&self) -> FxVec2 {
        centre(self.ends().1)
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        for v in [self.foot.0, self.foot.1, self.top.0, self.top.1] {
            h.u16(v as u16);
        }
    }
}

/// The middle of tile `t`.
pub(crate) fn centre(t: (i32, i32)) -> FxVec2 {
    let half = |v: i32| gc_fixed::Fx::from_ratio(2 * v + 1, 2);
    FxVec2::new(half(t.0), half(t.1))
}

impl Structures {
    /// Lay a Siege's ramp sites (at most [`MAX_RAMPS`]) and work out their
    /// tiles.
    pub(crate) fn set_ramp_sites(&mut self, sites: &[RampSetup]) {
        self.ramp_sites = sites.iter().take(MAX_RAMPS).copied().collect();
        self.ramp_tiles = self.ramp_sites.iter().map(RampSetup::tiles).collect();
    }

    /// Whether footprint `foot` covers a tile of a ramp site.
    pub(crate) fn on_ramp_site(&self, foot: [i32; 4]) -> bool {
        (self.ramp_tiles.iter().flatten()).any(|&(x, y)| overlaps(foot, [x, y, 1, 1]))
    }

    /// The ramp site whose tiles cover `tile`, if any.
    fn ramp_site_at(&self, tile: (i32, i32)) -> Option<&RampSetup> {
        (self.ramp_sites.iter().zip(&self.ramp_tiles))
            .find(|(_, tiles)| tiles.contains(&tile))
            .map(|(r, _)| r)
    }
}

impl Conquest {
    /// The new tiles of `player`'s ramp `b` drawn along `line`: the whole
    /// of the ramp site whose foot and top the line's ends come near (see
    /// [`SNAP_TILES`]), less the tiles `player`'s ramps already cover, each
    /// with whether it can go up there (nothing else built on it). Only a
    /// Siege's attackers build ramps.
    pub(crate) fn ramp_line(
        &self,
        player: PlayerId,
        b: BuildingStats,
        line: &Line,
    ) -> Result<Laying, Refusal> {
        let s = &self.structures;
        if !s.attacks(player) {
            return Err(Refusal::Rough);
        }
        let (a, z) = line.path.ends();
        let (site, tiles) = (s.ramp_sites.iter().zip(&s.ramp_tiles))
            .find(|(r, _)| r.drawn_along(a, z))
            .ok_or(Refusal::Rough)?;
        let area = tiles_area(tiles);
        let area = [area[0] - 1, area[1] - 1, area[2] + 2, area[3] + 2];
        let mine: Vec<[i32; 4]> = (s.own_in(player, LINE, area))
            .filter(|&i| s.stats_of(i).role == Role::Ramp)
            .map(|i| s.footprint(i))
            .collect();
        let others: Vec<[i32; 4]> = (s.standing())
            .map(|i| s.footprint(i))
            .filter(|&f| overlaps(f, area))
            .collect();
        let plan: Vec<WallTile> = (tiles.iter().copied())
            .filter(|&(x, y)| !mine.iter().any(|&f| overlaps(f, [x, y, 1, 1])))
            .map(|(x, y)| WallTile {
                tile: (x, y),
                fits: if others.iter().any(|&f| overlaps(f, [x, y, 1, 1])) {
                    Err(Refusal::Built)
                } else {
                    Ok(())
                },
            })
            .collect();
        if plan.is_empty() {
            return Err(Refusal::Built);
        }
        Ok(Laying {
            stats: b,
            tiles: plan,
            path: site.path(),
            foot: Some(site.foot_row(tiles)),
            width: RAMP_WIDTH,
        })
    }
}

/// Bring the ground up to date with the ramp tiles finished and fallen
/// since last time (`changes`, drained): a finished tile opens (its site's
/// shut count comes off), a fallen one shuts again, and those standing on
/// it drop to the ramp's foot, hurt and in disorder.
pub(crate) fn settle_ramps(
    changes: &mut Vec<([i32; 4], bool)>,
    structures: &Structures,
    nav: &mut Nav,
    brigades: &mut Brigades,
    regs: &mut Regiments,
    units: &[UnitStats],
) {
    let feet = |on: bool| -> Vec<[i32; 4]> {
        (changes.iter())
            .filter(|c| c.1 == on)
            .map(|c| c.0)
            .collect()
    };
    let (opened, fallen) = (feet(true), feet(false));
    changes.clear();
    if !opened.is_empty() {
        nav.set_built_all(&opened, false, regs);
    }
    if !fallen.is_empty() {
        nav.set_built_all(&fallen, true, regs);
        crate::bridges::drop_from(&fallen, nav, brigades, regs, units, |p| {
            let at = (p.x.floor_int(), p.y.floor_int());
            structures.ramp_site_at(at).map_or(p, RampSetup::foot_point)
        });
    }
}

impl crate::World {
    /// A Siege's ramp sites (empty outside one).
    pub fn ramp_sites(&self) -> &[RampSetup] {
        self.conquest
            .as_ref()
            .map_or(&[], |c| &c.structures.ramp_sites)
    }

    /// The tiles of ramp site `k` (see [`RampSetup::tiles`]), worked out
    /// once when the Siege was laid.
    pub fn ramp_site_tiles(&self, k: usize) -> &[(i32, i32)] {
        (self.conquest.as_ref())
            .and_then(|c| c.structures.ramp_tiles.get(k))
            .map_or(&[], Vec::as_slice)
    }
}
