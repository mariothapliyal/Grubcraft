//! The models a frame draws and the lists handed to the renderer: how big
//! each model is, whether a figure is seen (or only its shadow), at which
//! level of detail, and one batch per model, level and kind.
//!
//! A figure that stands still (a settled body, a building at rest) is put
//! down as such, and the renderer draws it from a mesh it keeps rather than
//! posing it each frame.

use gc_assets::model::{BONE_TEXELS_PER_ROW, LODS, Models};
use gc_render::{Bend, Cull, Figure, SHADOW_MIN_LOD, Shown, SoldierBatch, SoldierInstance};
use glam::{Vec2, Vec3};

use crate::models::{Action, Pose};
use crate::{ambient, buildings, models};

/// The height of the middle soldier model, in tiles.
fn man_height(models: &Models<'_>) -> Option<f32> {
    let mut heights: Vec<f32> = (models.models.iter())
        .filter(|m| !m.is_still())
        .map(|m| m.height)
        .collect();
    heights.sort_by(f32::total_cmp);
    heights.get(heights.len() / 2).copied()
}

/// How deep into the view a man `height` tiles tall goes down to the last
/// level of detail, where his contact shadow has faded out
/// (`Renderer::set_contact_reach`); `pixel_scale` as for [`Art::begin`].
pub fn contact_reach(height: f32, pixel_scale: f32) -> f32 {
    height * pixel_scale / LOD_PIXELS[LODS - 2]
}

/// The idle pose of a model with no bones to move, when it is the same all
/// the way round: what it is drawn with while it stands still.
fn steady_pose(models: &Models<'_>, clips: &models::Clips, model: usize) -> Option<Pose> {
    if !models.models[model].is_still() {
        return None;
    }
    let clip = clips.clip(model, Action::Idle)?;
    let row = |r: u32| {
        let from = r as usize * BONE_TEXELS_PER_ROW as usize;
        models.bones.get(from..from + 3)
    };
    let first = row(clip.first_row)?;
    (1..clip.frames)
        .all(|f| row(clip.first_row + f) == Some(first))
        .then_some(Pose {
            rows: [clip.first_row as u16; 2],
            blend: 0.0,
        })
}

/// Soldiers drawn at least this many pixels tall use levels of detail 0, 1
/// and 2; smaller ones the last.
const LOD_PIXELS: [f32; LODS - 1] = [100.0, 40.0, 16.0];
/// Screen pixels over which head turns and flinches fade in above the
/// nearest level of detail.
const HEAD_FADE_PIXELS: f32 = 30.0;
/// How far past what his moves reach (`models::posed_reach`) a soldier may
/// be drawn, in tiles: men differ a little in build, and lean and set their
/// feet to the ground.
const REACH_ROOM: f32 = 0.25;

/// How big a model is, for telling whether it is seen and at which level.
#[derive(Clone, Copy, Debug)]
pub struct Size {
    /// Its height in tiles.
    pub height: f32,
    /// A sphere that holds all of it: how far its middle is above where the
    /// model stands, and its radius.
    pub middle: f32,
    pub reach: f32,
}

impl Size {
    /// A soldier `height` tall whose moves reach `reach` from half way up.
    pub fn soldier(height: f32, reach: f32) -> Size {
        Size {
            height,
            middle: height * 0.5,
            reach: reach.max(height) + REACH_ROOM,
        }
    }

    /// A bridge's piece of this size, laid along `bend`. A tile of deck is
    /// a hand thick and a tile wide, so it counts as a tile tall, or it would
    /// be at its coarsest a few tiles from the camera.
    fn bent(self, bend: &Bend) -> Size {
        let stretched = bend.wide.max(bend.deep).max(bend.long).max(1.0);
        let up = bend.high[0].abs().max(bend.high[1].abs());
        Size {
            height: self.height.max(1.0),
            middle: self.middle,
            reach: (self.reach + self.middle.abs()) * stretched + up,
        }
    }

    /// Model `model`'s. A still one (a wall, a building, an engine) is held
    /// from where it stands, however it is turned or tipped over: many are
    /// far wider than they are tall.
    fn of(models: &Models<'_>, looks: &buildings::Looks, model: usize) -> Size {
        let record = &models.models[model];
        if record.is_still() {
            Size {
                height: looks.top(model),
                middle: 0.0,
                reach: looks.reach(model),
            }
        } else {
            Size::soldier(record.height, models::posed_reach(models, model))
        }
    }

    /// The same drawn `scale` times as big.
    fn scaled(self, scale: f32) -> Size {
        Size {
            height: self.height * scale,
            middle: self.middle * scale,
            reach: self.reach * scale,
        }
    }
}

/// Soldier models and the lists that draw them, rebuilt every frame.
pub struct Art {
    pub clips: models::Clips,
    /// Which models dress the buildings, stage by stage.
    pub looks: buildings::Looks,
    /// What each building comes down as.
    pub wrecks: crate::wreck::Wrecks,
    /// The small things drawn as models in place of boxes.
    pub props: crate::props::Props,
    /// How big each model is.
    pub sizes: Vec<Size>,
    /// By model, those its men are drawn as ([`Art::dressed`]).
    pub(crate) dress: Vec<Vec<usize>>,
    /// By model, how far ahead of where it stands its front reaches.
    pub fronts: Vec<f32>,
    /// The building models' surfaces, which shots and rams meet.
    pub skins: std::sync::Arc<crate::skin::Skins>,
    /// How tall the middle soldier model is, which the contact shadows fade
    /// by ([`contact_reach`]).
    pub man_height: f32,
    /// By model, the pose of a building, wall or other model with no bones
    /// to move, when it holds one: at rest it is drawn with this and put
    /// down as settled ([`Buckets::push_settled`]).
    pub steady: Vec<Option<Pose>>,
    /// The wild animals' models, by `ambient::wildlife::Species`, each if
    /// the pack has it (a pack without the goat or the hare shows only the
    /// others).
    pub fauna: [Option<usize>; ambient::wildlife::Species::ALL.len()],
    /// How big the animals are drawn.
    pub animals: ambient::sizes::Sizes,
    /// The stag among the deer, if the pack has it.
    pub stag: Option<usize>,
    /// The dove of the ambient birds, if the pack has it.
    pub dove: Option<usize>,
    /// The crow of the battlefield's aftermath, if the pack has it (else
    /// the crows are boxes).
    pub crow: Option<usize>,
    /// The Titan's Heart's model, if the pack has it (else it is boxes).
    pub heart: Option<usize>,
    /// The models of the Shrine, the rally pennant and the frontier sites,
    /// each if the pack has it.
    pub landmarks: crate::landmarks::Landmarks,
    /// The villagers' models, by `ambient::villagers::Kind`, if the pack
    /// has them all.
    pub folk: Option<[usize; 4]>,
    /// The ox cart of the caravans between hamlets, if the pack has it.
    pub cart: Option<usize>,
    /// The insects' models, by `ambient::insects::Kind`, if the pack has
    /// them all.
    pub insects: Option<[usize; 3]>,
    /// This frame's camera, for choosing levels of detail.
    pub view: LodView,
    pub buckets: Buckets,
    /// This frame's ghost (the building being placed): its model and level,
    /// drawn in a batch of its own that casts no shadow.
    pub ghost: Option<(usize, usize, SoldierInstance)>,
    /// Scratch for [`Art::finish`]: the buckets that hold anything.
    full: Vec<(Figure, usize)>,
    pub soldiers: Vec<SoldierInstance>,
    pub batches: Vec<SoldierBatch>,
}

/// `model` and the models of its other dresses: named after it with a letter
/// ("Katana Samurai b"), and on its skeleton, so that they take its poses.
fn dress(models: &Models<'_>, model: usize) -> Vec<usize> {
    let name = models.models[model].name();
    let skeleton = |m| models.anim.fit(m).map(|f| f.skeleton);
    let own = skeleton(model);
    let others = ["b", "c"]
        .into_iter()
        .filter(|_| own.is_some())
        .filter_map(|letter| models.by_name(&format!("{name} {letter}")))
        .filter(|&m| skeleton(m) == own);
    std::iter::once(model).chain(others).collect()
}

/// How far ahead of where it stands model `model`'s front reaches at rest.
fn front(models: &Models<'_>, model: usize) -> f32 {
    let far = (models.close_vertices(model))
        .map(|v| v.pos[2])
        .max()
        .unwrap_or(0);
    f32::from(far) / gc_assets::model::POSITION_SCALE + models.feet_shift(model)
}

/// [`Art::dressed`], for when the rest of the art is borrowed.
pub fn dressed(dress: &[Vec<usize>], model: usize, look: u8) -> usize {
    let of = &dress[model];
    of[models::by_look(u32::from(look), models::DRESS_SALT) as usize % of.len()]
}

impl Art {
    /// The art of the model pack `models`, dressing the buildings of
    /// `buildings`, with every soldier at level `force` if given.
    pub fn new(models: &Models<'_>, buildings: &buildings::Table, force: Option<usize>) -> Art {
        let looks = buildings::Looks::new(buildings, models);
        let count = models.models.len();
        let clips = models::Clips::new(models);
        let realistic = gc_render::Renderer::realistic();
        Art {
            props: crate::props::Props::new(|name| models.by_name(name), realistic),
            steady: (0..count).map(|m| steady_pose(models, &clips, m)).collect(),
            man_height: man_height(models).unwrap_or(1.0),
            clips,
            sizes: (0..count).map(|m| Size::of(models, &looks, m)).collect(),
            dress: (0..count).map(|m| dress(models, m)).collect(),
            fronts: (0..count).map(|m| front(models, m)).collect(),
            skins: crate::skin::Skins::new(models, |m| looks.top(m)).into(),
            looks,
            wrecks: crate::wreck::Wrecks::new(buildings, models),
            fauna: ambient::wildlife::Species::ALL.map(|k| models.by_name(k.model())),
            animals: ambient::sizes::Sizes::new(realistic),
            stag: models.by_name("Deer Stag"),
            dove: models.by_name("Dove"),
            crow: models.by_name("Crow"),
            heart: models.by_name(crate::heart::MODEL),
            landmarks: crate::landmarks::Landmarks::new(|name| models.by_name(name)),
            folk: ambient::villagers::Kind::ALL
                .map(|k| models.by_name(k.model()))
                .into_iter()
                .collect::<Option<Vec<_>>>()
                .and_then(|v| v.try_into().ok()),
            cart: models.by_name("Oxcart"),
            insects: ambient::insects::Kind::ALL
                .map(|k| models.by_name(k.model()))
                .into_iter()
                .collect::<Option<Vec<_>>>()
                .and_then(|v| v.try_into().ok()),
            view: LodView {
                eye: Vec3::ZERO,
                forward: Vec3::NEG_Z,
                pixel_scale: 0.0,
                cull: Cull::EVERYTHING,
                force,
            },
            buckets: Buckets {
                of: vec![Vec::new(); count * BUCKETS],
                used: Vec::with_capacity(count * BUCKETS),
                count: 0,
            },
            ghost: None,
            full: Vec::with_capacity(count * BUCKETS),
            soldiers: Vec::with_capacity(gc_render::MAX_SOLDIER_INSTANCES),
            batches: Vec::with_capacity(count * BUCKETS),
        }
    }

    /// Empty the buckets for a frame seen from `eye` looking along `forward`,
    /// where `pixel_scale` is the camera's (`RtsCamera::pixel_scale` for a
    /// viewport of the window's height).
    pub fn begin(&mut self, eye: Vec3, forward: Vec3, pixel_scale: f32, cull: Cull) {
        self.buckets.clear();
        self.ghost = None;
        self.view = LodView {
            eye,
            forward,
            pixel_scale,
            cull,
            force: self.view.force,
        };
    }

    /// What a building of this type breaks into as it comes down, if its
    /// pack has the pieces and it stood `finished`: one going up falls as
    /// the little there is of it.
    pub fn wreck(
        &self,
        building: gc_sim::BuildingId,
        finished: bool,
    ) -> Option<&crate::wreck::Wreck> {
        (self.wrecks.at(self.looks.place(building))).filter(|_| finished)
    }

    /// How tall each model is.
    pub fn heights(&self) -> Vec<f32> {
        self.sizes.iter().map(|s| s.height).collect()
    }

    /// The model a man of `model` with `look` is drawn as: one of its few
    /// dresses, alive and dead. He moves as `model` whichever he wears.
    pub fn dressed(&self, model: usize, look: u8) -> usize {
        dressed(&self.dress, model, look)
    }

    /// Where `model` standing at `pos`, `scale` times its size, is drawn, or
    /// none when it is worth no drawing (see [`LodView::place`]).
    pub fn place(&self, model: usize, scale: f32, pos: Vec3) -> Option<Spot> {
        self.view.place(self.sizes[model].scaled(scale), pos)
    }

    /// The same for a piece of a bridge bent by `bend` (see
    /// [`Size::bent`]). A deck's coarsest level is one flat face showing the
    /// dark under its boards, so no piece goes that far down.
    pub fn place_bent(&self, model: usize, bend: &Bend, pos: Vec3) -> Option<Spot> {
        let spot = self.view.place(self.sizes[model].bent(bend), pos)?;
        Some(Spot {
            lod: spot.lod.min(LODS - 2),
            ..spot
        })
    }

    /// Gather the buckets into one instance list with a batch per bucket:
    /// the ghost, then buildings and walls, the living and the dead, as a
    /// full instance buffer drops from the back.
    pub fn finish(&mut self) {
        self.soldiers.clear();
        self.batches.clear();
        if let Some((model, lod, ghost)) = self.ghost {
            self.batches.push(SoldierBatch {
                model: model as u16,
                lod: lod as u8,
                first: 0,
                count: 1,
                shadowless: true,
                on_screen: true,
                figure: Figure::Still,
                far: 0.0,
                settled: false,
            });
            self.soldiers.push(ghost);
        }
        let looks = &self.looks;
        let figure = |k: usize| match k % BUCKETS {
            _ if looks.is_still(k / BUCKETS) => Figure::Still,
            // Of the rest, only the fallen settle.
            of if of >= DEAD => Figure::Dead,
            _ => Figure::Living,
        };
        self.full.clear();
        self.full.extend(
            (self.buckets.used.iter())
                .map(|&k| k as usize)
                .map(|k| (figure(k), k)),
        );
        self.full.sort_unstable();
        let eye = Vec2::new(self.view.eye.x, self.view.eye.z);
        for &(figure, k) in &self.full {
            let b = &self.buckets.of[k];
            let far: f32 = b.iter().map(|s| eye.distance(Vec2::from(s.pos))).sum();
            self.batches.push(SoldierBatch {
                model: (k / BUCKETS) as u16,
                lod: (k % LODS) as u8,
                first: self.soldiers.len() as u32,
                count: b.len() as u32,
                shadowless: false,
                on_screen: (k / LODS).is_multiple_of(2),
                figure,
                far: far / b.len() as f32,
                settled: k % BUCKETS >= SETTLED,
            });
            self.soldiers.extend_from_slice(b);
        }
    }
}

/// Buckets a model has: one per level of detail for those on screen, and as
/// many for those only their shadows show; then as many again for its dead,
/// who give way first when the frame is too full, and as many for those
/// that stand still (its settled dead, or as a building at rest).
const BUCKETS: usize = 6 * LODS;
/// Where a model's dead begin among its buckets, and where those that stand
/// still do.
const DEAD: usize = 2 * LODS;
const SETTLED: usize = 4 * LODS;

/// The bucket of `model`, living, at `spot`.
fn bucket_of(model: usize, spot: Spot) -> usize {
    let cast_only = if spot.on_screen { 0 } else { LODS };
    model * BUCKETS + cast_only + spot.lod
}

/// A frame's figures by model, level of detail, whether they are on screen
/// and whether they are dead or stand still ([`BUCKETS`]).
pub struct Buckets {
    of: Vec<Vec<SoldierInstance>>,
    /// Those that hold any: a few hundred of some fifty thousand.
    used: Vec<u32>,
    /// Figures in them all.
    count: usize,
}

impl Buckets {
    /// Draw `figure`, a `model`, at `spot`.
    pub fn push(&mut self, model: usize, spot: Spot, figure: SoldierInstance) {
        self.put(bucket_of(model, spot), figure);
    }

    /// Draw one of the fallen.
    pub fn push_dead(&mut self, model: usize, spot: Spot, figure: SoldierInstance) {
        self.put(bucket_of(model, spot) + DEAD, figure);
    }

    /// Draw one that stands still: a building or wall at rest (with its
    /// [`Art::steady`] pose), or a body lying in its last one. It must keep
    /// its pose, its place and its size from frame to frame.
    pub fn push_settled(&mut self, model: usize, spot: Spot, figure: SoldierInstance) {
        self.put(bucket_of(model, spot) + SETTLED, figure);
    }

    /// Draw a building or wall piece, which stands still while it is
    /// `at_rest` (as [`Buckets::push_settled`] needs).
    pub fn push_building(
        &mut self,
        model: usize,
        spot: Spot,
        figure: SoldierInstance,
        at_rest: bool,
    ) {
        if at_rest {
            self.push_settled(model, spot, figure);
        } else {
            self.push(model, spot, figure);
        }
    }

    fn clear(&mut self) {
        for k in self.used.drain(..) {
            self.of[k as usize].clear();
        }
        self.count = 0;
    }

    fn put(&mut self, bucket: usize, figure: SoldierInstance) {
        if self.of[bucket].is_empty() {
            self.used.push(bucket as u32);
        }
        self.of[bucket].push(figure);
        self.count += 1;
    }

    /// How many figures there are so far this frame.
    pub fn len(&self) -> usize {
        self.count
    }
}

/// Where [`LodView`] puts a figure: its level of detail, and whether the
/// camera sees it or only its shadow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub lod: usize,
    pub on_screen: bool,
}

impl Spot {
    /// Whether a soldier here is seen finely enough for his moves to blend.
    /// At the coarsest level, or where only his shadow shows, one pose does.
    pub fn blends(self) -> bool {
        self.on_screen && self.lod + 1 < LODS
    }
}

/// The level of detail for a model `height` tiles tall, `depth` tiles in
/// front of the eye (`pixel_scale` is from `RtsCamera::pixel_scale`).
fn lod_for(height: f32, depth: f32, pixel_scale: f32) -> usize {
    let pixels = height * pixel_scale / depth.max(1.0);
    LOD_PIXELS.iter().take_while(|&&p| pixels < p).count()
}

/// How much of the detail kept for soldiers near the camera (head turns and
/// flinches) shows on one `height` tiles tall at `depth`: none below the
/// nearest level of detail, fading in over [`HEAD_FADE_PIXELS`] above it.
fn head_detail(height: f32, depth: f32, pixel_scale: f32) -> f32 {
    let pixels = height * pixel_scale / depth.max(1.0);
    ((pixels - LOD_PIXELS[0]) / HEAD_FADE_PIXELS).clamp(0.0, 1.0)
}

/// What choosing a level of detail needs from a frame's camera.
#[derive(Clone, Copy)]
pub struct LodView {
    eye: Vec3,
    forward: Vec3,
    pixel_scale: f32,
    /// What the frame draws, for skipping soldiers nobody would see.
    pub cull: Cull,
    /// Every soldier at this level, from `--lod`.
    pub force: Option<usize>,
}

impl LodView {
    /// The level for a model `height` tiles tall standing at `pos`: it
    /// follows how tall the model shows on screen.
    pub fn lod(&self, height: f32, pos: Vec3) -> usize {
        self.force.unwrap_or_else(|| {
            lod_for(height, (pos - self.eye).dot(self.forward), self.pixel_scale)
        })
    }

    /// How much near-camera detail shows on a model `height` tiles tall at
    /// `pos` (see [`head_detail`]); all of it at a forced level (the
    /// caller draws it at the nearest only).
    pub fn detail(&self, height: f32, pos: Vec3) -> f32 {
        match self.force {
            Some(_) => 1.0,
            None => head_detail(height, (pos - self.eye).dot(self.forward), self.pixel_scale),
        }
    }

    /// Where a model as big as `size` standing at `pos` is drawn, or none
    /// when it is worth no drawing: it is neither on screen nor casting a
    /// shadow into it.
    pub fn place(&self, size: Size, pos: Vec3) -> Option<Spot> {
        let height = size.height;
        match self.cull.shown(pos + Vec3::Y * size.middle, size.reach) {
            Shown::Screen => Some(Spot {
                lod: self.lod(height, pos),
                on_screen: true,
            }),
            // Only its shadow shows, and the sun's map draws nothing finer
            // than [`SHADOW_MIN_LOD`]. It may stand beside or behind the eye,
            // where its depth says nothing, so its distance picks the level.
            Shown::ShadowOnly => Some(Spot {
                lod: self.force.unwrap_or_else(|| {
                    lod_for(height, pos.distance(self.eye), self.pixel_scale).max(SHADOW_MIN_LOD)
                }),
                on_screen: false,
            }),
            Shown::Hidden => None,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_regiment_wears_all_its_dresses_and_moves_as_one() {
        let models = models::load().unwrap();
        let dresses: Vec<_> = (0..models.models.len())
            .map(|m| dress(&models, m))
            .collect();
        for (m, of) in dresses.iter().enumerate() {
            assert_eq!(of[0], m);
            for &d in of {
                // A pose is a row of the skeleton's own block.
                let skeleton = |m| models.anim.fit(m).map(|f| f.skeleton);
                assert_eq!(skeleton(d), skeleton(m));
                let worn = (0..=u8::MAX).filter(|&l| dressed(&dresses, m, l) == d);
                assert!(worn.count() > 256 / of.len() / 2);
            }
        }
        if let Some(b) = models.by_name("Katana Samurai b") {
            let own = models.by_name("Katana Samurai").unwrap();
            assert!(dresses[own].contains(&b));
            assert_eq!(dresses[b], [b]);
        }
    }

    use super::*;

    /// A scale of 1 makes `height / distance` the pixel count directly.
    fn lod_at_pixels(pixels: f32) -> usize {
        lod_for(pixels, 1.0, 1.0)
    }

    #[test]
    fn thresholds_pick_the_expected_level() {
        assert_eq!(lod_at_pixels(500.0), 0);
        assert_eq!(lod_at_pixels(100.0), 0);
        assert_eq!(lod_at_pixels(99.9), 1);
        assert_eq!(lod_at_pixels(40.0), 1);
        assert_eq!(lod_at_pixels(39.9), 2);
        assert_eq!(lod_at_pixels(16.0), 2);
        assert_eq!(lod_at_pixels(15.0), 3);
        assert_eq!(lod_at_pixels(0.0), 3);
    }

    #[test]
    fn nearer_is_never_coarser() {
        let mut last = 0;
        for step in 0..2000 {
            let distance = 0.5 + step as f32 * 0.5;
            let lod = lod_for(2.0, distance, 1000.0);
            assert!(lod >= last, "distance {distance}: {lod} after {last}");
            assert!(lod < LODS);
            last = lod;
        }
        assert_eq!(lod_for(2.0, 1.0, 1000.0), 0);
        assert_eq!(last, LODS - 1);
    }

    #[test]
    fn distance_below_one_counts_as_one() {
        assert_eq!(lod_for(50.0, 0.0, 1.0), lod_for(50.0, 1.0, 1.0));
        assert_eq!(lod_for(100.0, 0.25, 1.0), 0);
        assert_eq!(lod_for(39.0, 0.001, 1.0), lod_for(39.0, 1.0, 1.0));
    }

    #[test]
    fn head_turns_fade_in_above_the_nearest_level() {
        assert_eq!(head_detail(LOD_PIXELS[0], 1.0, 1.0), 0.0);
        assert_eq!(head_detail(LOD_PIXELS[0] - 1.0, 1.0, 1.0), 0.0);
        let half = head_detail(LOD_PIXELS[0] + HEAD_FADE_PIXELS / 2.0, 1.0, 1.0);
        assert!((half - 0.5).abs() < 1e-4);
        assert_eq!(head_detail(LOD_PIXELS[0] + HEAD_FADE_PIXELS, 1.0, 1.0), 1.0);
    }

    #[test]
    fn soldiers_at_one_depth_share_a_level_across_the_screen() {
        // At depth 20 a 2-tile model is exactly 100 px: level 0 on the
        // screen's centre line and off to the side alike.
        let view = LodView {
            eye: Vec3::ZERO,
            forward: Vec3::NEG_Z,
            pixel_scale: 1000.0,
            cull: Cull::EVERYTHING,
            force: None,
        };
        assert_eq!(view.lod(2.0, Vec3::new(0.0, 0.0, -20.0)), 0);
        assert_eq!(view.lod(2.0, Vec3::new(12.0, -5.0, -20.0)), 0);
        assert_eq!(view.lod(2.0, Vec3::new(0.0, 0.0, -21.0)), 1);
        let forced = LodView {
            force: Some(3),
            ..view
        };
        assert_eq!(forced.lod(2.0, Vec3::new(0.0, 0.0, -1.0)), 3);
    }

    /// What is put in a bucket comes out as a batch of that model, level and
    /// kind, the unit viewer's figures too: the still ones first, then the
    /// living, then the dead.
    #[test]
    fn every_figure_is_drawn_as_the_model_it_was_put_down_as() {
        let models = models::load().unwrap();
        let table = buildings::Table::new(&crate::data::load());
        let mut art = Art::new(&models, &table, None);
        let still = (0..models.models.len())
            .rfind(|&m| models.models[m].is_still())
            .unwrap();
        let man = models.by_name("Yari Ashigaru").unwrap();
        let shown = crate::showroom::pose(&art.clips, man, None, 0.0).unwrap();
        crate::showroom::stand(&mut art, man, Vec2::ONE, 0.0, 0.0, &shown, [9; 3]);
        let (near, cast) = (
            Spot {
                lod: 1,
                on_screen: true,
            },
            Spot {
                lod: 3,
                on_screen: false,
            },
        );
        art.buckets.push_dead(man, cast, SoldierInstance::default());
        art.buckets.push(still, near, SoldierInstance::default());
        art.buckets.push(man, cast, SoldierInstance::default());
        art.buckets
            .push_settled(man, cast, SoldierInstance::default());
        art.buckets
            .push_settled(still, near, SoldierInstance::default());
        assert_eq!(art.buckets.len(), 6);
        art.finish();
        let got: Vec<_> = (art.batches.iter())
            .map(|b| {
                let model = usize::from(b.model);
                (model, b.lod, b.on_screen, b.figure, b.settled)
            })
            .collect();
        let lod = art
            .view
            .lod(art.sizes[man].height, Vec3::new(1.0, 0.0, 1.0)) as u8;
        assert_eq!(
            got,
            [
                (still, 1, true, Figure::Still, false),
                (still, 1, true, Figure::Still, true),
                (man, lod, true, Figure::Living, false),
                (man, 3, false, Figure::Living, false),
                (man, 3, false, Figure::Dead, false),
                (man, 3, false, Figure::Dead, true),
            ]
        );
    }

    /// The table of skinning jobs holds a batch for every bucket the pack
    /// can fill, and the ghost's.
    #[test]
    fn the_job_table_holds_every_bucket() {
        let models = models::load().unwrap();
        assert!(models.models.len() * BUCKETS < gc_render::MAX_JOBS);
    }
}
