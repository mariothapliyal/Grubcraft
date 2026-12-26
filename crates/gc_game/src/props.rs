//! Small things the realistic look draws as textured models in place of
//! their boxes: graves, items, ladders, arrows, standards, rafts and the
//! chips knocked off buildings. A model the pack lacks, and every one with
//! the painted look on, leaves the boxes as they are.

use gc_data::Faction;
use gc_sim::structures::Trap;
use glam::{Vec2, Vec3};

use crate::art::{Art, Size};
use crate::missiles::Missile;
use crate::models::Action;
use crate::scenery::{Extra, Model, facing_of};

/// Dead under one grave from which it shows the middle model, and the large.
const GRAVE_DEAD: [u16; 2] = [4, 10];
/// The grave models are drawn this much of their size, the large one being
/// wider than the longest crossed bones were.
pub const GRAVE_SCALE: f32 = 0.75;
/// How tall a standard model's pole is, in tiles, to size it to a box pole.
pub const STANDARD_POLE: f32 = 7.0;
/// How far a ladder reaches past the top of its wall, in tiles.
pub const LADDER_OVER: f32 = 0.2;
/// The length of the chip models, in tiles.
pub const CHIP_LENGTH: f32 = 0.27;

const GRAVES: [&str; 3] = ["Grave Small", "Grave", "Grave Large"];
const ITEM: &str = "Item";
const TORCH: &str = "Torch Standing";
/// By faction, as [`Faction::ALL`] has them.
const LADDERS: [&str; 4] = ["Ladder", "Ladder Chitin", "Ladder Glass", "Ladder Bone"];
const STANDARDS: [&str; 4] = [
    "Standard",
    "Standard Brood",
    "Standard Choir",
    "Standard Concord",
];
const FALLEN: [&str; 4] = [
    "Standard Fallen",
    "Standard Brood Fallen",
    "Standard Choir Fallen",
    "Standard Concord Fallen",
];
/// What a shaken regiment plants, and the last what is taken from a dead one.
const MORALE: [(Model, &str); 3] = [
    (Model::BannerWavering, "Banner Wavering"),
    (Model::BannerRouting, "Banner Routing"),
    (Model::BannerShattered, "Banner Shattered"),
];
const ARROW: &str = "Shots";
const COCOON: &str = "Cocoon";
const HUSK: &str = "Cocoon Hatched";
const RAFT: &str = "Raft";
/// What stands at a Siege's holdings: at ground, at a beacon that waits and
/// one that has been lit, and at the hut of a hidden way.
const HOLDING: &str = "Holding";
const BEACONS: [&str; 2] = ["Beacon", "Beacon Lit"];
const HUT: &str = "Hidden Way Hut";
/// A trap that has gone off: the pit, the hands, the mine and the nest (by
/// [`Trap::kind`], less one).
const SPRUNG: [&str; 4] = [
    "Spike Pit Sprung",
    "Grave Hands Sprung",
    "Shard Mine Sprung",
    "Burrow Nest Burst",
];
/// By `siege::Style`: timber, stone, bone, crystal and shell.
const CHIPS: [[&str; 3]; 5] = [
    ["Chips Timber1", "Chips Timber2", "Chips Timber3"],
    ["Chips Stone1", "Chips Stone2", "Chips Stone3"],
    ["Chips Bone1", "Chips Bone2", "Chips Bone3"],
    ["Chips Crystal1", "Chips Crystal2", "Chips Crystal3"],
    ["Chips Shell1", "Chips Shell2", "Chips Shell3"],
];

/// Every model name drawn from here.
#[cfg(test)]
pub fn names() -> impl Iterator<Item = &'static str> {
    (GRAVES.into_iter())
        .chain([ITEM, TORCH, ARROW, RAFT, HOLDING, HUT])
        .chain(BEACONS)
        .chain(SPRUNG)
        .chain(Missile::ALL.map(Missile::model))
        .chain(LADDERS)
        .chain(STANDARDS)
        .chain(FALLEN)
        .chain(MORALE.map(|(_, name)| name))
        .chain(CHIPS.into_iter().flatten())
}

/// The models, looked up once; `None` for each that stays boxes. By faction
/// where there are four.
#[derive(Clone, Copy, Debug, Default)]
pub struct Props {
    graves: [Option<usize>; 3],
    pub item: Option<usize>,
    pub torch: Option<usize>,
    pub ladders: [Option<usize>; 4],
    pub standards: [Option<usize>; 4],
    pub fallen: [Option<usize>; 4],
    /// As [`MORALE`] has them.
    morale: [Option<usize>; 3],
    pub arrow: Option<usize>,
    /// By [`Missile`].
    pub missiles: [Option<usize>; Missile::ALL.len()],
    /// A soldier of the Brood in his cocoon.
    pub cocoon: Option<usize>,
    /// What he leaves when he hatches.
    pub husk: Option<usize>,
    pub raft: Option<usize>,
    /// The banner and drum at a Siege's ground, in the Clans' own cloth.
    pub holding: Option<usize>,
    /// A Siege's beacon, waiting and lit.
    pub beacons: [Option<usize>; 2],
    pub hut: Option<usize>,
    /// As [`SPRUNG`] has them.
    sprung: [Option<usize>; 4],
    pub chips: [[Option<usize>; 3]; 5],
}

impl Props {
    /// The models `find` has by name; none of them unless `realistic`.
    pub fn new(find: impl Fn(&str) -> Option<usize>, realistic: bool) -> Props {
        if !realistic {
            return Props::default();
        }
        // A faction without its own ladder takes the plain one.
        let plain = find(LADDERS[Faction::EmberClans.index()]);
        Props {
            graves: GRAVES.map(&find),
            item: find(ITEM),
            torch: find(TORCH),
            ladders: LADDERS.map(|n| find(n).or(plain)),
            standards: STANDARDS.map(&find),
            fallen: FALLEN.map(&find),
            morale: MORALE.map(|(_, name)| find(name)),
            arrow: find(ARROW),
            missiles: Missile::ALL.map(|m| find(m.model())),
            cocoon: find(COCOON),
            husk: find(HUSK),
            raft: find(RAFT),
            holding: find(HOLDING),
            beacons: BEACONS.map(&find),
            hut: find(HUT),
            sprung: SPRUNG.map(&find),
            chips: CHIPS.map(|of| of.map(&find)),
        }
    }

    /// What a trap that has gone off looks like.
    pub fn sprung(&self, trap: Trap) -> Option<usize> {
        self.sprung[usize::from(trap.kind()).checked_sub(1)?]
    }

    /// Whether `model`'s origin is its middle, not its foot.
    fn is_centred(&self, model: usize) -> bool {
        [self.arrow, self.raft]
            .into_iter()
            .chain(self.missiles)
            .chain(self.chips.into_iter().flatten())
            .any(|m| m == Some(model))
    }

    /// Scenery's `banner` as a model with team cloth, which scenery's own has
    /// not, and its place; `None` if it is no banner or has no model.
    pub fn banner(&self, banner: &Extra) -> Option<(usize, Prop)> {
        let k = MORALE.iter().position(|&(m, _)| m == banner.model)?;
        let prop = Prop {
            facing: facing_of(banner.turn),
            scale: banner.scale,
            // Scenery's tints are half the colour they show.
            color: banner.tint.map(|c| c.saturating_mul(2)),
            ..Prop::at(Vec2::new(banner.at.x, banner.at.z))
        };
        Some((self.morale[k]?, prop))
    }

    /// The model of a grave of `dead` corpses.
    pub fn grave(&self, dead: u16) -> Option<usize> {
        self.graves[GRAVE_DEAD.iter().filter(|&&n| dead >= n).count()]
    }
}

/// One thing to draw: where its model's origin goes and how it lies.
#[derive(Clone, Copy, Debug)]
pub struct Prop {
    pub pos: Vec2,
    /// The way the model's front (+z) points on the map.
    pub facing: Vec2,
    /// Height of the origin above the ground, in tiles.
    pub lift: f32,
    pub scale: f32,
    /// Radians nose up.
    pub pitch: f32,
    /// The pitch raises its side (+x) and not its nose, for a model that lies
    /// across its facing.
    pub sideways: bool,
    /// Team colour, for the models with team parts.
    pub color: [u8; 3],
    pub highlight: u8,
    /// Whether it keeps its place from frame to frame.
    pub still: bool,
}

impl Prop {
    pub fn at(pos: Vec2) -> Prop {
        Prop {
            pos,
            facing: Vec2::Y,
            lift: 0.0,
            scale: 1.0,
            pitch: 0.0,
            sideways: false,
            color: [255; 3],
            highlight: 0,
            still: false,
        }
    }
}

/// Whether there is room for one more model among this frame's figures.
pub fn room(art: &Art) -> bool {
    art.buckets.len() < gc_render::MAX_SOLDIER_INSTANCES
}

/// Draw `prop` as `model` over ground `ground` high, if it is seen. False
/// when there is no room for it (the caller draws its boxes).
pub fn put(art: &mut Art, model: usize, prop: Prop, ground: f32) -> bool {
    if !room(art) {
        return false;
    }
    // Those centred on their origin are picked by their length, not their
    // height (an arrow is a hair tall); those standing on it by height.
    let reach = art.looks.reach(model) * prop.scale;
    let height = if art.props.is_centred(model) {
        reach * 2.0
    } else {
        art.sizes[model].height * prop.scale
    };
    let size = Size {
        height,
        middle: 0.0,
        reach,
    };
    let at = Vec3::new(prop.pos.x, ground + prop.lift, prop.pos.y);
    let still_pose = art.steady[model].or_else(|| art.clips.pose(model, Action::Idle, 0.0));
    let (Some(spot), Some(pose)) = (art.view.place(size, at), still_pose) else {
        return true;
    };
    let mut flags = crate::models::pose_flags(pose, prop.highlight, false);
    if prop.pitch != 0.0 {
        [flags[2], flags[3]] = gc_render::pitch_bytes(prop.pitch);
        if prop.sideways {
            // A quarter turn round.
            flags[3] += 64;
        }
    }
    let [r, g, b] = prop.color;
    let figure = gc_render::SoldierInstance {
        pos: prop.pos.to_array(),
        facing: prop.facing.to_array(),
        frames: pose.rows,
        flags,
        color: [r, g, b, gc_render::TONE_NEUTRAL],
        lift: prop.lift,
        scale: prop.scale,
        ..Default::default()
    };
    art.buckets.push_building(model, spot, figure, prop.still);
    true
}

/// How large ladder `model` is drawn to reach a little over a wall `top`
/// high, as the box ladders did.
pub fn ladder_scale(art: &Art, model: usize, top: f32) -> f32 {
    (top + LADDER_OVER) / art.looks.top(model).max(0.1)
}

#[cfg(test)]
mod tests {
    use gc_assets::model::{Models, POSITION_SCALE};
    use gc_render::BoxInstance;

    use super::*;
    use crate::field::Arrows;

    /// The models with the realistic look's props among them, or `None` in a
    /// checkout without the art files, whose list is empty: there these tests
    /// have nothing to look at.
    fn models() -> Option<Models<'static>> {
        let models = crate::models::load().unwrap();
        let there = models.by_name(names().next().unwrap()).is_some();
        (there || !gc_art::files::list().is_empty()).then_some(models)
    }

    /// The art of the pack with the realistic look's props.
    fn realistic() -> Option<(Models<'static>, Art)> {
        let models = models()?;
        let table = crate::buildings::Table::new(&crate::data::load());
        let mut art = Art::new(&models, &table, None);
        art.props = Props::new(|n| models.by_name(n), true);
        art.begin(
            Vec3::new(0.0, 20.0, 0.0),
            Vec3::NEG_Y,
            1000.0,
            gc_render::Cull::EVERYTHING,
        );
        Some((models, art))
    }

    /// Where the shader's tip of `flags` puts the model's front, as (ahead,
    /// up): `tipped` and `figure_tip` in world.wgsl.
    fn front(flags: [u8; 4]) -> Vec2 {
        let tip = f32::from(flags[2]) / 255.0 * std::f32::consts::FRAC_PI_2;
        let way = f32::from(flags[3]) / 256.0 * std::f32::consts::TAU;
        Vec2::new(tip.cos(), -way.cos() * tip.sin())
    }

    #[test]
    fn an_arrow_points_along_its_flight() {
        let Some((_models, mut art)) = realistic() else {
            return;
        };
        let model = art.props.arrow.unwrap();
        for pitch in [0.9, 0.0, -1.3] {
            let cull = gc_render::Cull::EVERYTHING;
            art.begin(Vec3::new(0.0, 20.0, 0.0), Vec3::NEG_Y, 1000.0, cull);
            let prop = Prop {
                pitch,
                ..Prop::at(Vec2::ZERO)
            };
            assert!(put(&mut art, model, prop, 0.0));
            art.finish();
            let nose = front(art.soldiers[0].flags);
            assert!(nose.distance(Vec2::from_angle(pitch)) < 0.02, "{nose}");
        }
    }

    #[test]
    fn a_crystal_stands_on_end_with_its_point_up() {
        use crate::ambient::yards::{Placed, Thing};
        let Some((models, mut art)) = realistic() else {
            return;
        };
        for k in 0..3 {
            let model = art.props.chips[crate::siege::Style::Crystal as usize][k].unwrap();
            let points: Vec<Vec3> = (models.vertices_of(model).iter())
                .map(|v| Vec3::from(v.pos.map(f32::from)) / POSITION_SCALE)
                .collect();
            let crystal = Placed {
                thing: Thing::Shard(k as u8),
                at: Vec2::ZERO,
                facing: Vec2::Y,
                scale: 5.0,
            };
            let cull = gc_render::Cull::EVERYTHING;
            art.begin(Vec3::new(0.0, 20.0, 0.0), Vec3::NEG_Y, 1000.0, cull);
            assert!(put(&mut art, model, crystal.prop(), 0.0));
            art.finish();
            let [_, _, tip, way] = art.soldiers[0].flags;
            let tip = f32::from(tip) / 255.0 * std::f32::consts::FRAC_PI_2;
            let way = f32::from(way) / 256.0 * std::f32::consts::TAU;
            let height =
                |p: &Vec3| p.y * tip.cos() - (p.x * way.sin() + p.z * way.cos()) * tip.sin();
            let heights = || points.iter().map(height);
            let (low, high) = (
                heights().fold(f32::MAX, f32::min),
                heights().fold(f32::MIN, f32::max),
            );
            assert!(high - low > 0.17, "{k}: {low} to {high}");
            // The ground hides its foot, and little more.
            let foot = low + crystal.prop().lift / crystal.scale;
            assert!((-0.08..0.0).contains(&foot), "{k}: {foot}");
            // Narrower at the top than in the middle.
            let wide = |from: f32, to: f32| {
                let z = |p: &&Vec3| (from..=to).contains(&((height(p) - low) / (high - low)));
                let (lo, hi) = (points.iter().filter(z))
                    .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.z), h.max(p.z)));
                hi - lo
            };
            assert!(wide(0.95, 1.0) < 0.6 * wide(0.2, 0.8), "{k}");
        }
    }

    #[test]
    fn the_models_point_and_stand_as_they_are_drawn() {
        let Some((models, art)) = realistic() else {
            return;
        };
        let bounds = |m: usize| {
            (models.vertices_of(m).iter()).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), v| {
                let p = Vec3::from(v.pos.map(f32::from)) / POSITION_SCALE;
                (lo.min(p), hi.max(p))
            })
        };
        // Shots lie along the facing, centred on their origin.
        let shot = |m: Missile| art.props.missiles[m as usize];
        for m in [art.props.arrow, shot(Missile::Bolt), shot(Missile::Harpoon)] {
            let (lo, hi) = bounds(m.unwrap());
            let size = hi - lo;
            assert!(size.z > 4.0 * size.x && size.z > 4.0 * size.y, "{size}");
            // (The harpoon's middle is a hand's breadth behind its origin.)
            assert!((lo.z + hi.z).abs() < 0.2);
        }
        for m in art.props.standards {
            let (_, hi) = bounds(m.unwrap());
            // The cloth flies to the model's +x, as the box flag does.
            assert!(hi.x > 3.0 && (hi.y - STANDARD_POLE).abs() < 1.0, "{hi}");
        }
    }

    #[test]
    fn a_shaken_regiments_banner_is_its_teams() {
        let Some((models, art)) = realistic() else {
            return;
        };
        let red = [220, 40, 40];
        let mut banner = Extra {
            model: Model::BannerWavering,
            at: Vec3::new(3.0, 1.0, 5.0),
            turn: 64,
            scale: 0.8,
            tint: red.map(|c| c / 2),
            phase: 0,
            lean: 0,
            fall: 0,
        };
        let (m, prop) = art.props.banner(&banner).unwrap();
        assert_eq!(models.models[m].name(), "Banner Wavering");
        assert_eq!((prop.color, prop.pos), (red, Vec2::new(3.0, 5.0)));
        assert!(prop.facing.distance(Vec2::Y) < 1e-5 && prop.scale == 0.8);
        banner.model = Model::Haystack;
        assert!(art.props.banner(&banner).is_none());
    }

    #[test]
    fn a_ladder_reaches_the_top() {
        let Some((models, art)) = realistic() else {
            return;
        };
        for m in art.props.ladders {
            let m = m.unwrap();
            let high = (models.vertices_of(m).iter())
                .map(|v| f32::from(v.pos[1]) / POSITION_SCALE)
                .fold(0.0, f32::max);
            for top in [1.2, 2.0, 3.5] {
                let scale = ladder_scale(&art, m, top);
                assert!((high * scale - (top + 0.2)).abs() < 0.05, "{high} {top}");
            }
        }
    }

    #[test]
    fn a_missing_model_gives_the_boxes() {
        let models = crate::models::load().unwrap();
        let none = Props::new(|_| None, true);
        let painted = Props::new(|n| models.by_name(n), false);
        for p in [none, painted] {
            assert!(p.arrow.is_none() && p.item.is_none() && p.grave(1).is_none());
        }
        let Some((_models, mut art)) = realistic() else {
            return;
        };
        let mut arrows = Arrows::new(4);
        arrows.stick(Vec2::new(2.0, 2.0), Vec2::X, 0.0, 0.0);
        let mut out: Vec<BoxInstance> = Vec::new();
        let cull = gc_render::Cull::EVERYTHING;
        arrows.push(&cull, None, usize::MAX, Some(&mut art), &mut out);
        assert_eq!((out.len(), art.buckets.len()), (0, 1));
        art.finish();
        // Stuck head down.
        assert!(front(art.soldiers[0].flags).y < -0.8);
        art.props = none;
        arrows.push(&cull, None, usize::MAX, Some(&mut art), &mut out);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn chips_are_of_the_buildings_stuff() {
        use crate::siege::Style;
        for (style, name) in [
            (Style::Timber, "Chips Timber"),
            (Style::Stone, "Chips Stone"),
            (Style::Bone, "Chips Bone"),
            (Style::Crystal, "Chips Crystal"),
            (Style::Shell, "Chips Shell"),
        ] {
            assert!(CHIPS[style as usize].iter().all(|n| n.starts_with(name)));
        }
    }

    #[test]
    fn every_name_is_in_the_pack() {
        let Some(models) = models() else {
            return;
        };
        for n in names() {
            assert!(models.by_name(n).is_some(), "{n}");
        }
    }
}
