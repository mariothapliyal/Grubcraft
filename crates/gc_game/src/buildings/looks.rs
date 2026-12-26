//! The models of a building: its stages, its worn looks and its crew.

use gc_assets::model::Models;
use gc_data::Faction;
use gc_sim::structures::{Role, TowerShot};
use gc_sim::{BuildingId, BuildingStats, StructureView};
use glam::{Vec2, Vec3};

use crate::buildings::gates::{Leaf, leaf_hinge, long_axis};
use crate::buildings::lines::wall_piece;
use crate::buildings::table::Table;
use crate::buildings::{STAGES, UPGRADE_CREW, centre_of, facing_of, ground_range};

/// A building model's walls are what stands in its lowest share.
const WALL_SHARE: f32 = 0.3;

/// How far outside a building its upgrade crew stand, in tiles.
const CREW_GAP: f32 = 0.4;

/// Percent built at which each stage after the foundation begins.
const STAGE_FROM: [u8; STAGES - 1] = [25, 60, 100];

/// The finished building.
pub(super) const FINISHED: usize = STAGES - 1;

/// The looks a finished building wears as it is hurt, and the share of its
/// hit points each shows below. Its breach look is what a fall leaves, so a
/// standing one never wears it.
const HURT_LOOKS: [&str; 2] = ["Damaged", "Battlements Lost"];
const HURT_BELOW: [f32; 2] = [0.6, 0.3];

/// The stage a tier upgrade shows in its second half: the upgrade nearly
/// done, scaffolding still up.
const UPGRADE_STAGE: usize = 2;

/// Each faction's worker, who builds its buildings, by model name.
fn worker_of(faction: Faction) -> &'static str {
    match faction {
        Faction::EmberClans => "Hands",
        Faction::CarrionConcord => "Ledger Clerk",
        Faction::Choir => "Tuner",
        Faction::Brood => "Gnawer",
    }
}

/// The construction stage a building `built_percent` built shows (0 is the
/// foundation, [`STAGES`] - 1 the finished building).
pub fn stage_of(built_percent: u8) -> usize {
    STAGE_FROM
        .iter()
        .take_while(|&&p| built_percent >= p)
        .count()
}

/// The model name of a building's stage: its own name when finished, and
/// `#1` to `#3` after it for the stages going up.
pub fn stage_name(name: &str, stage: usize) -> String {
    if stage == FINISHED {
        name.to_string()
    } else {
        format!("{name} #{}", stage + 1)
    }
}

/// Which models dress the buildings (docs/21-buildings.md, Models).
pub struct Looks {
    /// By building type, the model of each stage, if it has one.
    pub(super) stages: Vec<[Option<usize>; STAGES]>,
    /// By building type, the looks its finished model wears as it is hurt,
    /// worst last: holed and smashed, and a tower's or gate's top gone.
    hurt: Vec<[Option<usize>; HURT_BELOW.len()]>,
    /// By building type, its faction's worker model.
    pub(super) crews: Vec<Option<usize>>,
    /// By building type, the model of a gate's door leaf (`<Name> Leaf`),
    /// drawn twice and swung open and shut (see [`super::leaf_spots`]).
    leaves: Vec<Option<Leaf>>,
    /// By model, the top of a still model (a building's look) in tiles
    /// above its floor, or `None` for a rigged soldier.
    tops: Vec<Option<f32>>,
    /// By model, how far a still model reaches from its origin, in tiles:
    /// the radius of a sphere that holds all of it however it is turned or
    /// tipped, so a low wide piece is not taken for a small one (0 for a
    /// rigged soldier).
    reach: Vec<f32>,
    /// By model, how far a still model's walls reach from its middle
    /// across and along the map, in tiles: the eaves and roof left out.
    walls: Vec<Option<Vec2>>,
    /// By building type, the kit a bridge is built from, if it is one: its
    /// faction's, or the timber one where the pack lacks that.
    bridge_kits: Vec<Option<crate::bridge_kit::BridgeKit>>,
    /// By building type, the kit of a dam, if the pack has all of it.
    dam_kits: Vec<Option<crate::dam_kit::DamKit>>,
    /// By building type, the kit a drawn wall is built from, if it has one.
    pub(super) wall_kits: Vec<Option<crate::wall_kit::WallKit>>,
    /// By building type, the kit of a siege ramp, if the pack has all of it.
    ramp_kits: Vec<Option<crate::ramp_kit::RampKit>>,
    /// By building type, the kit of a moat or an earth bank, if the pack has
    /// all of it.
    pub(super) ditch_kits: Vec<Option<crate::ditch_kit::DitchKit>>,
    /// While a recording is shown, the building type each of its own is;
    /// empty when they are the game's.
    places: Vec<usize>,
}

/// By building type, the model of each stage: its own, or for a tower with
/// none its faction's cheapest arrow tower's (until its own is made).
fn stages_of(
    table: &Table,
    models: &Models<'_>,
    wall_kits: &[Option<crate::wall_kit::WallKit>],
) -> Vec<[Option<usize>; STAGES]> {
    let own: Vec<[Option<usize>; STAGES]> = (table.names.iter().zip(&table.stats))
        .zip(wall_kits)
        .map(|((name, stats), kit)| {
            core::array::from_fn(|k| {
                let kit = kit.is_some() || stats.role == Role::Ramp;
                if boxed_line(stats) || stats.is_bridge() || kit {
                    return None;
                }
                // A trap made anew may show one look while it is dug.
                models.by_name(&stage_name(name, k)).or_else(|| {
                    let digging = stats.role == Role::Trap && k != FINISHED;
                    [format!("Stage{}", k + 1), "Digging".into(), "Stage1".into()]
                        .iter()
                        .filter(|_| digging)
                        .find_map(|look| models.by_name(&format!("{name} {look}")))
                })
            })
        })
        .collect();
    let has_model = |j: usize| own.get(j).is_some_and(|o| o.iter().any(Option::is_some));
    let mut stages = own.clone();
    for (i, stats) in table.stats.iter().enumerate() {
        if stats.attack.is_none() || has_model(i) {
            continue;
        }
        // A tower's level 2 looks like its level 1; else the cheapest
        // first-level arrow tower of its faction that has a model of its
        // own.
        let level_1 = stats
            .upgrades_from
            .map(usize::from)
            .filter(|&f| has_model(f));
        let stand_in = level_1.or_else(|| {
            (table.stats.iter().enumerate())
                .filter(|&(j, s)| {
                    table.factions[j] == table.factions[i]
                        && s.upgrades_from.is_none()
                        && s.attack.is_some_and(|a| a.shot == TowerShot::Arrows)
                        && has_model(j)
                })
                .min_by_key(|&(_, s)| u32::from(s.cost_grub) + u32::from(s.cost_marrow))
                .map(|(j, _)| j)
        });
        if let Some(j) = stand_in {
            stages[i] = own[j];
        }
    }
    stages
}

/// The [`HURT_LOOKS`] of the building `name`. Names cut to fit can be shared
/// ("Great H" is a Great Hive and a Great Horoku Tower), so a look has to
/// wear the maps of the building it is of, as every delivered one does.
fn hurt_looks(models: &Models<'_>, name: &str) -> [Option<usize>; HURT_LOOKS.len()] {
    let maps = |m: usize| {
        let r = &models.models[m];
        (models.vertices_of(m).iter())
            .find(|v| v.material != 0)
            .map(|v| r.painted_with(v))
    };
    let whole = models.by_name(name).and_then(maps);
    HURT_LOOKS.map(|look| {
        models
            .by_name(&crate::wall_kit::look_name(name, look))
            .filter(|&m| maps(m) == whole)
    })
}

impl Looks {
    pub fn new(table: &Table, models: &Models<'_>) -> Looks {
        let scale = gc_assets::model::POSITION_SCALE;
        // A still model's top, and how far its walls (what stands in the
        // lowest part of it) reach from its middle.
        let (tops, walls) = (models.models.iter())
            .map(|m| {
                let first = m.first_vertex as usize;
                let vertices = &models.vertices[first..first + m.vertex_count as usize];
                if !m.is_still() {
                    return (None, None);
                }
                let top = vertices.iter().map(|v| v.pos[1]).max().unwrap_or(0).max(0);
                let low = (f32::from(top) * WALL_SHARE) as i16;
                let half = (vertices.iter().filter(|v| v.pos[1] <= low))
                    .fold(Vec2::ZERO, |h, v| {
                        h.max(Vec2::new(f32::from(v.pos[0]), f32::from(v.pos[2])).abs())
                    });
                (Some(f32::from(top) / scale), Some(half / scale))
            })
            .unzip();
        let reach = (models.models.iter())
            .map(|m| {
                let first = m.first_vertex as usize;
                let vertices = &models.vertices[first..first + m.vertex_count as usize];
                let far = (vertices.iter().filter(|_| m.is_still()))
                    .map(|v| Vec3::from(v.pos.map(f32::from)).length_squared())
                    .fold(0.0, f32::max);
                far.sqrt() / scale
            })
            .collect();
        let wall_kits: Vec<_> = (table.names.iter())
            .map(|name| crate::wall_kit::WallKit::for_wall(models, name))
            .collect();
        Looks {
            // A drawn wall with a model of its own (the Palisade) shows it
            // along its line (`model_spots`); the rest, and stakes and
            // barricades, are drawn as boxes. A bridge has no model of its
            // own: it is built from a kit's pieces (`bridge_kits`), or
            // drawn as boxes without them.
            // A wall built from a kit (`wall_kits`) leaves its one-piece
            // models unused, unless its kit is missing.
            stages: stages_of(table, models, &wall_kits),
            hurt: (table.names.iter())
                .map(|name| hurt_looks(models, name))
                .collect(),
            crews: (table.factions.iter())
                .map(|&f| models.by_name(worker_of(f)))
                .collect(),
            leaves: (table.names.iter())
                .map(|name| {
                    let model = models.by_name(&format!("{name} Leaf"))?;
                    Some(Leaf {
                        model,
                        hinge: leaf_hinge(name),
                    })
                })
                .collect(),
            tops,
            reach,
            walls,
            bridge_kits: {
                let kits = crate::bridge_kit::KITS
                    .map(|name| crate::bridge_kit::BridgeKit::new(models, name));
                (table.stats.iter().zip(&table.factions))
                    .map(|(s, &f)| kits[f as usize].or(kits[0]).filter(|_| s.is_bridge()))
                    .collect()
            },
            dam_kits: (table.names.iter().zip(&table.stats))
                .map(|(name, s)| {
                    s.is_dam()
                        .then(|| crate::dam_kit::DamKit::new(models, name))
                        .flatten()
                })
                .collect(),
            wall_kits,
            ditch_kits: (table.names.iter().zip(&table.stats))
                .map(|(name, s)| {
                    matches!(s.role, Role::Bank | Role::Channel)
                        .then(|| crate::ditch_kit::DitchKit::new(models, name))
                        .flatten()
                })
                .collect(),
            // A ramp's kit is named as the ramp is ("Earth Ramp ...").
            ramp_kits: (table.names.iter().zip(&table.stats))
                .map(|(name, s)| {
                    s.is_ramp()
                        .then(|| crate::ramp_kit::RampKit::new(models, name))
                        .flatten()
                })
                .collect(),
            places: Vec::new(),
        }
    }

    /// Show the types of a recording's table, each of which is this one's at
    /// `places`; none, the game's own.
    pub(crate) fn show_as(&mut self, places: Vec<usize>) {
        self.places = places;
    }

    /// Where building type `building` is in the tables here.
    pub(crate) fn place(&self, building: BuildingId) -> usize {
        let id = usize::from(building);
        self.places.get(id).copied().unwrap_or(id)
    }

    /// The kit that builds siege ramp type `building`, if it is a ramp and
    /// the pack has its pieces.
    pub fn ramp_kit_for(&self, building: BuildingId) -> Option<&crate::ramp_kit::RampKit> {
        self.ramp_kits.get(self.place(building))?.as_ref()
    }

    /// The kit that builds moat or earth bank type `building`, if it is one
    /// and the pack has its pieces.
    pub fn ditch_kit_for(&self, building: BuildingId) -> Option<&crate::ditch_kit::DitchKit> {
        self.ditch_kits.get(self.place(building))?.as_ref()
    }

    /// The kit that builds dam type `building`, if it is a dam and the
    /// pack has its pieces.
    pub fn dam_kit_for(&self, building: BuildingId) -> Option<&crate::dam_kit::DamKit> {
        self.dam_kits.get(self.place(building))?.as_ref()
    }

    /// The kit that builds drawn wall type `building`, if it has one.
    pub fn wall_kit_for(&self, building: BuildingId) -> Option<&crate::wall_kit::WallKit> {
        self.wall_kits.get(self.place(building))?.as_ref()
    }

    /// The kit that builds bridge type `building`, or `None` for another
    /// building (or without a kit, when bridges are boxes).
    pub fn kit_for(&self, building: BuildingId) -> Option<&crate::bridge_kit::BridgeKit> {
        self.bridge_kits.get(self.place(building))?.as_ref()
    }

    /// How far still model `model`'s walls reach from its middle, across
    /// and along the map, in tiles.
    pub fn walls(&self, model: usize) -> Option<Vec2> {
        self.walls.get(model).copied().flatten()
    }

    /// Whether `model` is a still model (a building's look).
    pub fn is_still(&self, model: usize) -> bool {
        self.tops.get(model).is_some_and(Option::is_some)
    }

    /// How tall the look `model` stands above its floor, in tiles: the
    /// foundation is low, the finished building tall.
    pub fn top(&self, model: usize) -> f32 {
        self.tops.get(model).copied().flatten().unwrap_or(0.0)
    }

    /// The radius round its origin that holds all of still model `model`,
    /// in tiles.
    pub fn reach(&self, model: usize) -> f32 {
        self.reach.get(model).copied().unwrap_or(0.0)
    }

    /// The model a building type shows once finished, which its ghost takes
    /// while it is being placed.
    pub fn finished(&self, building: BuildingId) -> Option<usize> {
        self.stage(building, FINISHED)
    }

    pub(super) fn stage(&self, building: BuildingId, stage: usize) -> Option<usize> {
        self.stages.get(self.place(building))?[stage]
    }

    /// The model `s` shows now: its construction stage while it goes up,
    /// and in the second half of a tier upgrade the upgrade nearly done.
    /// `None` draws it as a box.
    pub fn model_of(&self, s: &StructureView) -> Option<usize> {
        if !s.finished() {
            return self.stage(s.building, stage_of(s.built_percent));
        }
        match s.upgrading {
            Some((to, percent)) if percent >= 50 => self
                .stage(to, UPGRADE_STAGE)
                .or_else(|| self.stage(s.building, FINISHED)),
            _ => self.worn(s).or_else(|| self.stage(s.building, FINISHED)),
        }
    }

    /// The hurt look `s` wears, if it is hurt enough for one: the worst it
    /// has.
    fn worn(&self, s: &StructureView) -> Option<usize> {
        let hp = crate::siege::health(s.hp, s.max_hp);
        let looks = self.hurt.get(self.place(s.building))?;
        (looks.iter().zip(HURT_BELOW).rev())
            .filter(|&(_, below)| hp < below)
            .find_map(|(&look, _)| look)
    }

    /// The way `s`'s model faces: its door on the model's +z, south unturned.
    /// A modelled tile of a line (a bridge) runs along it, so its +z points that
    /// way: a bridge's lower lane runs towards higher coordinates and its upper
    /// lane back (see `Conquest::bridge_lanes`), which puts each one's rail on
    /// the outside.
    pub fn facing(&self, s: &StructureView) -> Vec2 {
        (s.line.and_then(|line| wall_piece(line, s.tile)))
            .map_or_else(|| facing_of(s.turn), |p| p.dir)
    }

    /// The door leaf model of gate type `building`, if it has one.
    pub fn leaf_of(&self, building: BuildingId) -> Option<Leaf> {
        *self.leaves.get(self.place(building))?
    }

    /// The door leaf model `s` hangs with the look it shows now, if any: a
    /// finished gate's own, but none while a gatehouse going up over it
    /// shows its nearly-done look, which has its leaves modelled in.
    pub fn leaf_shown(&self, s: &StructureView) -> Option<Leaf> {
        if s.gate.is_none() || !s.finished() {
            return None;
        }
        match s.upgrading {
            Some((to, percent)) if percent >= 50 && self.stage(to, UPGRADE_STAGE).is_some() => None,
            _ => self.leaf_of(s.building),
        }
    }

    /// Where the model `model` of `s` stands, the way it faces and how far
    /// it is lifted to the floor of its footprint, once or more: along its
    /// piece of the line, end to end, for a drawn wall tile (`along`; a
    /// bridge's stands at the tile's middle), else once at the middle of
    /// its footprint.
    pub fn spots(
        &self,
        s: &StructureView,
        model: usize,
        along: bool,
        ground: &impl Fn(f32, f32) -> f32,
    ) -> impl Iterator<Item = (Vec2, Vec2, f32)> {
        // A still model is drawn facing +z, so its length runs along z.
        let len = self.walls(model).map_or(1.0, |w| w.y * 2.0);
        let (lined, once) = match along.then(|| spots_along(s, len)).flatten() {
            Some(spots) => (Some(spots), None),
            None => (
                None,
                Some((centre_of(s.tile, s.width, s.depth), self.facing(s))),
            ),
        };
        let floor = ground_range(ground, s).1;
        (lined.into_iter().flatten().chain(once))
            .map(move |(at, facing)| (at, facing, floor - ground(at.x, at.y)))
    }

    /// Every model `building` is ever drawn with, its kit's told by what
    /// numbers the kit holds.
    #[cfg(test)]
    pub(crate) fn all_of(&self, building: BuildingId) -> Vec<usize> {
        let b = usize::from(building);
        let kits = format!(
            "{:?} {:?} {:?} {:?} {:?}",
            self.bridge_kits[b],
            self.dam_kits[b],
            self.wall_kits[b],
            self.ramp_kits[b],
            self.ditch_kits[b]
        );
        let numbers = kits.split(|c: char| !(c.is_ascii_digit() || c == '.'));
        (self.stages[b]
            .iter()
            .chain(&self.hurt[b])
            .flatten()
            .copied())
        .chain(self.leaves[b].map(|l| l.model))
        .chain(numbers.filter_map(|n| n.parse().ok()))
        .collect()
    }

    /// The worker model of a building type's faction, if it has one.
    pub fn worker_of(&self, building: BuildingId) -> Option<usize> {
        *self.crews.get(self.place(building))?
    }

    /// The worker model shown at work on `s`'s tier upgrade, if any.
    pub fn crew_of(&self, s: &StructureView) -> Option<usize> {
        s.upgrading?;
        self.worker_of(s.building)
    }
}

/// Where the upgrade crew of a `width` by `depth` footprint centred on
/// `centre` stand, and the way each faces: one at the front (south) edge and
/// one on each side, turned to the walls. A long thin footprint (a gate in
/// its wall) has them on its two long sides, as its ends are wall.
pub fn crew_spots(centre: Vec2, width: u8, depth: u8) -> [(Vec2, Vec2); UPGRADE_CREW] {
    let (hw, hd) = (
        f32::from(width) / 2.0 + CREW_GAP,
        f32::from(depth) / 2.0 + CREW_GAP,
    );
    if depth >= width.saturating_mul(3) || width >= depth.saturating_mul(3) {
        let along = long_axis(width, depth);
        // Across the way, to the side of the building.
        let out = Vec2::new(along.y, along.x);
        let (long, thin) = (width.max(depth), width.min(depth));
        let (half_long, half_thin) = (f32::from(long) / 2.0, f32::from(thin) / 2.0);
        return [(1.0, -0.5), (-1.0, 0.5), (1.0, 0.5)].map(|(sign, at)| {
            let spot = out * (sign * (half_thin + CREW_GAP)) + along * (at * half_long);
            (centre + spot, -out * sign)
        });
    }
    [
        (centre + Vec2::new(-hw * 0.3, hd), Vec2::NEG_Y),
        (centre + Vec2::new(hw, hd * 0.2), Vec2::NEG_X),
        (centre + Vec2::new(-hw, -hd * 0.3), Vec2::X),
    ]
}

/// Where the models of a drawn wall tile `s` stand and the way they face:
/// along its piece of the line, as many as it takes to reach end to end
/// (`len` tiles long each; two on a diagonal). `None` for a lone tile.
pub(super) fn spots_along(
    s: &StructureView,
    len: f32,
) -> Option<impl Iterator<Item = (Vec2, Vec2)>> {
    let p = wall_piece(s.line?, s.tile)?;
    // A hair short of a whole extra model leaves a slit, not a doubled
    // stretch.
    let count = (p.len / len.max(0.1) - SPOT_SLACK).ceil().max(1.0);
    let step = (p.len - len).max(0.0) / (count - 1.0).max(1.0);
    let first = -step * (count - 1.0) / 2.0;
    Some((0..count as usize).map(move |k| (p.centre + p.dir * (first + step * k as f32), p.dir)))
}

/// Whether a building drawn as a line is drawn as boxes, never a model:
/// stakes and barricades. Walls (the Palisade), bridges, dams and siege
/// ramps have models (a ramp's, from its kit).
pub(super) fn boxed_line(stats: &BuildingStats) -> bool {
    stats.flags & gc_sim::structures::LINE != 0
        && !matches!(
            stats.role,
            Role::Wall | Role::Bridge | Role::Dam | Role::Ramp
        )
}

/// How much of a model's length a wall piece may come short by before it
/// takes another.
const SPOT_SLACK: f32 = 0.15;
