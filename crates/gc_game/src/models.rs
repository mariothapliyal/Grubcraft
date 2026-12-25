//! Soldier and building models, baked from glTF by `tools/gc_artbake`: those
//! in the art files beside the game ([`gc_art::files`]), joined at the start.
//! Until art is released the older ones of `assets/models.pak` and
//! `assets/buildings/*.pak` are built into the executable too, and stand in
//! for any that are missing.
//! And the choice of which animation frame each soldier shows.

use gc_art::files::{Apart, Fault};
use gc_assets::Pack;
use gc_assets::anim::{Act, JointPose, JointRecord, Mask, ROOT, Role, Weapon};
use gc_assets::detail::Detail;
use gc_assets::ground::Ground;
use gc_assets::model::{ModelTables, ModelVertex, Models, POSITION_SCALE};
use gc_platform::logln;
use gc_render::{LAYER_ADDITIVE, PoseLayer, Renderer};
use glam::{Mat4, Quat, Vec3};

use crate::moves::{MoveClip, Moves, Want};
use crate::puppets::{KillTiming, Kills, Move};
use crate::scenery;

/// The embedded models, if this build has any. The pack is checked when the
/// game starts; a failure means the committed pack is broken, so the game runs
/// with boxes instead.
fn embedded() -> Result<Option<Models<'static>>, String> {
    let Some(bytes) = gc_art::models() else {
        return Ok(None);
    };
    let pack = Pack::parse(bytes).map_err(|e| format!("embedded model pack: {e}"))?;
    let models = Models::from_pack(&pack).map_err(|e| format!("embedded model pack: {e}"))?;
    Ok(Some(models))
}

/// Every model the game draws. It is big, so the game lets go of it once the
/// GPU has the models and `Art` has read what it needs.
pub struct Loaded {
    embedded: Option<Models<'static>>,
    /// Those and the ones beside the game, if there are any, without their
    /// maps: they are bigger than all the rest and only the GPU needs them.
    joined: Option<ModelTables>,
    /// The first material of each art file in `joined`.
    first_material: Vec<(String, usize)>,
    /// The models of the art files that are drawn as scenery (the village's
    /// houses), with their maps.
    pub village: ModelTables,
    /// The art files that are missing or damaged. Their models are drawn as
    /// the embedded ones they replace, if there are any: without those,
    /// soldiers and buildings would be missing from a match.
    pub faults: Vec<Fault>,
}

impl Loaded {
    /// The models, or none at all without a single usable art file.
    pub fn models(&self) -> Option<Models<'_>> {
        (self.joined.as_ref())
            .and_then(|t| t.as_models().ok())
            .or(self.embedded)
    }

    /// Whether there are art files with models, and they go together.
    pub fn joined(&self) -> bool {
        self.joined.is_some()
    }

    /// Give the models to `renderer`, which keeps its own. The maps of the
    /// art files go one file at a time; those that fail now are returned.
    pub fn show(
        &self,
        renderer: &mut Renderer,
        detail: Option<&Detail<'_>>,
    ) -> Result<Vec<Fault>, String> {
        let Some(models) = self.models() else {
            return Ok(Vec::new());
        };
        renderer.set_models(&models, detail)?;
        if self.joined.is_none() {
            return Ok(Vec::new());
        }
        if let Some(embedded) = &self.embedded {
            renderer.set_maps(0, embedded)?;
        }
        // Those that failed the first time are not among `first_material`.
        let spent = |what: &str| { let n: Vec<u64> = gc_render::upload::SPENT.iter().map(|a| a.load(std::sync::atomic::Ordering::Relaxed)).collect();
            logln!("PROBE {what}: texture {} ms (with its hand-overs), hand-over {} ms, calls {}", n[0]/1000, n[1]/1000, n[2]); };
        spent("before maps");
        let began = std::time::Instant::now();
        let mut in_maps = std::time::Duration::ZERO;
        let mut faults = gc_art::files::each(|name, bytes| {
            let t = std::time::Instant::now();
            let done = (|| { let Some((_, first)) = self.first_material.iter().find(|(n, _)| n == name) else {
                return Ok(());
            };
            with_models(bytes, |m| renderer.set_maps(*first, m)) })();
            in_maps += t.elapsed();
            done
        });
        spent("after maps");
        logln!("PROBE maps {:?}, of it giving {:?}, the rest unpacking", began.elapsed(), in_maps);
        // (One that failed the first time is known already.)
        faults.retain(|f| self.first_material.iter().any(|(name, _)| *name == f.name));
        for fault in &faults {
            logln!("grubcraft: art file off: its maps: {fault}");
        }
        Ok(faults)
    }
}

/// Read `bytes`, a model pack, and hand its models to `then`.
fn with_models(
    bytes: &[u8],
    then: impl FnOnce(&Models<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let pack = Pack::parse(bytes).map_err(|e| e.to_string())?;
    then(&Models::from_pack(&pack).map_err(|e| e.to_string())?)
}

/// Load the embedded models and the art files beside the game. A new model
/// takes the place of the embedded one of its name.
pub fn load_all() -> Result<Loaded, String> {
    let embedded = embedded()?;
    let mut tables = ModelTables {
        without_maps: true,
        ..Default::default()
    };
    let mut first_material = Vec::new();
    let mut village = ModelTables::default();
    // Whole packs that do not go together are a mistake in the build, and
    // leave the tables half joined.
    let mut unlike = None;
    let mut join = |name: &str, m: &Models<'_>| {
        if unlike.is_none()
            && let Err(e) = tables.append_over(m)
        {
            unlike = Some(format!("{name}: {e}"));
        }
        tables.materials()
    };
    let faults = gc_art::files::each(|name, bytes| {
        with_models(bytes, |m| {
            if first_material.is_empty()
                && let Some(embedded) = &embedded
            {
                join("the embedded models", embedded);
            }
            let after = join(name, m);
            first_material.push((name.to_string(), after.saturating_sub(m.materials())));
            (m.models.iter())
                .filter(|r| scenery::draws(r.name()))
                .try_for_each(|r| village.append_still(m, r))
                .map_err(|e| e.to_string())
        })
    });
    let unlike = unlike.or_else(|| tables.as_models().err().map(|e| e.to_string()));
    for fault in &faults {
        logln!("grubcraft: art file off: {fault}");
    }
    if let Some(e) = &unlike {
        logln!("grubcraft: art files off: they do not go together: {e}");
    }
    let joined = (unlike.is_none() && !first_material.is_empty()).then_some(tables);
    Ok(Loaded {
        embedded,
        joined,
        first_material,
        village,
        faults,
    })
}

/// [`load_all`] for the tests, which all look at the one copy. The art
/// files' maps are not in it: a test that draws them calls [`Loaded::show`]
/// of [`all`].
#[cfg(test)]
pub fn load() -> Result<Models<'static>, String> {
    all()?.models().ok_or_else(|| "no models".into())
}

#[cfg(test)]
pub fn all() -> Result<&'static Loaded, String> {
    static ALL: std::sync::OnceLock<Result<Loaded, String>> = std::sync::OnceLock::new();
    ALL.get_or_init(load_all).as_ref().map_err(Clone::clone)
}

/// The embedded surface detail textures (`assets/detail.pak`), layered over
/// the models' own. A failure means the committed pack is broken, so the
/// models draw without detail.
pub fn load_detail() -> Result<Detail<'static>, String> {
    let pack = Pack::parse(gc_art::detail()).map_err(|e| format!("embedded detail pack: {e}"))?;
    Detail::from_pack(&pack).map_err(|e| format!("embedded detail pack: {e}"))
}

/// The embedded Ultra surface detail (`assets/detail-ultra.pak`, schema 2:
/// the classes at 512 px and the soldier materials' class maps). It is part
/// of the executable but reaches the GPU only on the Ultra preset. A failure
/// means the committed pack is broken, so Ultra keeps the Standard detail.
pub fn load_detail_ultra() -> Result<Detail<'static>, String> {
    let pack = Pack::parse(gc_art::detail_ultra())
        .map_err(|e| format!("embedded detail-ultra pack: {e}"))?;
    let mut detail =
        Detail::from_pack(&pack).map_err(|e| format!("embedded detail-ultra pack: {e}"))?;
    // The class maps are numbered by the embedded soldiers' materials.
    if gc_art::models().is_none() {
        detail.unit_side = 0;
        detail.unit_classes = &[];
    }
    Ok(detail)
}

/// The embedded Ultra ground textures (`assets/terrain-ultra.pak`) and the
/// Ultra rock and bark kits (`assets/scenery-ultra.pak`, which the renderer
/// appends to the ground's arrays). They are part of the executable but
/// reach the GPU only on the Ultra preset. A failure means a committed pack
/// is broken, so Ultra draws the standard ground.
pub fn load_ground() -> Result<(Ground<'static>, Ground<'static>), String> {
    let pack =
        Pack::parse(gc_art::terrain_ultra()).map_err(|e| format!("embedded ground pack: {e}"))?;
    let ground = Ground::from_pack(&pack).map_err(|e| format!("embedded ground pack: {e}"))?;
    let pack = Pack::parse(gc_art::scenery_ultra())
        .map_err(|e| format!("embedded scenery-ultra pack: {e}"))?;
    let extra =
        Ground::extra_from_pack(&pack).map_err(|e| format!("embedded scenery-ultra pack: {e}"))?;
    Ok((ground, extra))
}

/// The pack `which` beside the game, kept for good, if it is there and the
/// realistic look, the only one to draw it, is on. What is wrong with it goes
/// in `faults`.
fn apart(which: Apart, faults: &mut Vec<Fault>) -> Option<&'static [u8]> {
    if !gc_render::Renderer::realistic() {
        return None;
    }
    let pack = gc_art::files::apart(which).unwrap_or_else(|fault| {
        logln!("grubcraft: art file off: {fault}");
        faults.push(fault);
        None
    });
    pack.map(gc_art::files::Aligned::keep)
}

/// The ground of each faction's land, which the realistic look draws on
/// Ultra; `None` where its art file is not there.
pub fn load_faction_ground(faults: &mut Vec<Fault>) -> Result<Option<Ground<'static>>, String> {
    let Some(bytes) = apart(Apart::FactionGround, faults) else {
        return Ok(None);
    };
    let pack = Pack::parse(bytes).map_err(|e| format!("faction ground pack: {e}"))?;
    Ground::factions_from_pack(&pack)
        .map(Some)
        .map_err(|e| format!("faction ground pack: {e}"))
}

/// Give the renderer the battle effects' picture sheets, if their art file is
/// there. It draws with them in the realistic look.
pub fn set_effect_sheets(
    renderer: &mut gc_render::Renderer,
    faults: &mut Vec<Fault>,
) -> Result<(), String> {
    let Some(bytes) = apart(Apart::Effects, faults) else {
        return Ok(());
    };
    let pack = Pack::parse(bytes).map_err(|e| format!("effect sheets: {e}"))?;
    let sheets =
        gc_assets::effects::Effects::from_pack(&pack).map_err(|e| format!("effect sheets: {e}"))?;
    renderer.set_effect_sheets(sheets)
}

/// What a soldier is doing, which picks the clip he plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Idle,
    Walk,
    Run,
    Attack,
    Attack2,
    Shoot,
    Cheer,
    /// Reeling from a blow.
    Hit,
    /// Guarding against a blow.
    Block,
}

/// The two bone texture rows to blend between and how far, or `None` when
/// the model lacks every clip that could stand in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub rows: [u16; 2],
    pub blend: f32,
}

/// A soldier instance's `flags`: the blend toward the second frame, the
/// selection `highlight`, and whether it lies `flat`, as 0 to 255.
pub fn pose_flags(pose: Pose, highlight: u8, flat: bool) -> [u8; 4] {
    [
        (pose.blend * 255.0) as u8,
        highlight,
        u8::from(flat) * 255,
        0,
    ]
}

const ACTIONS: [Action; 9] = [
    Action::Idle,
    Action::Walk,
    Action::Run,
    Action::Attack,
    Action::Attack2,
    Action::Shoot,
    Action::Cheer,
    Action::Hit,
    Action::Block,
];

/// What the move picker is asked for an action.
fn want(action: Action) -> Want {
    let (act, seed) = match action {
        Action::Idle => (Act::Idle, 0),
        Action::Walk => (Act::Walk, 0),
        Action::Run => (Act::Run, 0),
        Action::Attack => (Act::Attack, 0),
        // The model's second attack, or its only one.
        Action::Attack2 => (Act::Attack, 1),
        Action::Shoot => (Act::Shoot, 0),
        Action::Cheer => (Act::Cheer, 0),
        Action::Hit => (Act::Hit, 0),
        Action::Block => (Act::Block, 0),
    };
    Want {
        seed,
        ..Want::new(act)
    }
}

/// How far into the attack clip a parry raises the weapon to meet the blow,
/// and into the block clip a soldier ducks behind his guard.
const PARRY_DEPTH: f32 = 0.35;
const BLOCK_DEPTH: f32 = 0.25;
/// A knockdown spends this much of its time falling, and this much getting
/// up; between the two he lies still.
const DOWN_FALL: f32 = 0.25;
const DOWN_RISE: f32 = 0.35;

/// One model's moves for what soldiers do, picked once.
struct ModelClips {
    /// In the order of `ACTIONS`, which is the enum's.
    actions: [Option<MoveClip>; ACTIONS.len()],
    /// The pick for a duel's parry: a move made for it when the model has
    /// one, else what the picker falls back to (an attack raised partway).
    parry: Option<MoveClip>,
    /// Every move the picker chooses among for an attack, a death, a stagger
    /// (or the hits standing in for one) and a finisher, made for the
    /// model's weapon before those made for any: [`nth`] takes one by a
    /// soldier's look and, for his blows, how many he has struck, so his
    /// blows vary from one to the next and his regiment does not die as one.
    swings: Vec<MoveClip>,
    dies: Vec<MoveClip>,
    /// For each of `dies`, where a man lying at its end has his chest (see
    /// [`Clips::lying_chest`]).
    lying: Vec<Option<glam::Vec2>>,
    staggers: Vec<MoveClip>,
    finishes: Vec<MoveClip>,
    gait: Gait,
    release: f32,
    brace: f32,
    /// Whether its skeleton tells the legs from the upper body, so a move
    /// can be laid on one of them.
    layered: bool,
}

/// How a model covers ground: its height, the tiles one cycle of its walk and
/// of its run carry it, and whether it is a rider and his mount.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gait {
    pub height: f32,
    pub walk: f32,
    pub run: f32,
    pub mounted: bool,
}

/// The ground one cycle of a walk and of a run covers, in heights of the
/// model, by its rig: a man's, then the rigs that move otherwise (a rider
/// and horse; creatures, engines and beasts with no human legs).
const MAN_STRIDE: (f32, f32) = (0.9, 1.9);
const MOUNT_STRIDE: (f32, f32) = (1.2, 2.4);
const SCUTTLE_STRIDE: (f32, f32) = (0.8, 1.4);

fn gait_of(models: &Models<'_>, model: usize) -> Gait {
    let height = models.models[model].height;
    let anim = &models.anim;
    let rig = anim.fit(model).map(|fit| {
        let joints = anim.joints_of(fit.skeleton as usize);
        let feet = joints.iter().any(|j| j.role == Role::FootL as u8);
        let name = &anim.skeletons[fit.skeleton as usize].name;
        (feet, name.starts_with(b"H_"))
    });
    let (walk, run) = match rig {
        Some((true, true)) => MOUNT_STRIDE,
        Some((true, false)) => MAN_STRIDE,
        _ => SCUTTLE_STRIDE,
    };
    Gait {
        height,
        walk: height * walk,
        run: height * run,
        mounted: rig == Some((true, true)),
    }
}

/// How much of its guard a model with a long weapon takes up to brace: half
/// way from level to raised, the point slants up at a rider's chest.
const POLE_BRACE: f32 = 0.45;

/// How far through its shot clip each model looses, read off the clips'
/// poses; 0.5 for any other.
fn release_of(name: &str) -> f32 {
    match name {
        // The bow is held at full draw, then let go.
        "Yumi Ashigaru" | "Yabusame Riders" => 0.73,
        // A gun or a lance of light kicks at once.
        "Crossbow Auditors" | "Prism Lancers" | "The Refractor" => 0.15,
        "Ishibiya" => 0.83,
        "Shellbacks" | "Marrow Golem" | "Monolith" => 0.6,
        "Lantern Wraiths" | "Broodmother Bulk" | "Fire Spirit" | "Spitters" | "Bile Toad"
        | "Skyglass" => 0.55,
        "War Kite" | "Mausoleum Engine" => 0.45,
        _ => 0.5,
    }
}

/// Whether `model`'s skeleton has both legs and an upper body to mask.
fn layered(models: &Models<'_>, model: usize) -> bool {
    let anim = &models.anim;
    anim.fit(model).is_some_and(|fit| {
        let joints = anim.joints_of(fit.skeleton as usize);
        [Mask::Legs, Mask::Upper]
            .iter()
            .all(|&m| joints.iter().any(|j| j.masks & (1 << m as u8) != 0))
    })
}

/// The `k`th of `all`, round and round.
fn nth(all: &[MoveClip], k: u32) -> Option<MoveClip> {
    all.get(k as usize % all.len().max(1)).copied()
}

/// Where a soldier of look `look` starts in a list of moves, salted per
/// list, so that the man whose first blow is a thrust does not also always
/// stagger and fall the same way.
pub(crate) fn by_look(look: u32, salt: u32) -> u32 {
    (crate::puppets::mix(look, 0, 0, salt) * 256.0) as u32
}

const SWING_SALT: u32 = 41;
const STAGGER_SALT: u32 = 42;
const DEATH_SALT: u32 = 43;
pub(crate) const DRESS_SALT: u32 = 44;

/// A matched kill: the killer's and the victim's halves of one move, made
/// together, as long as each other and played as made (not retimed like an
/// attack): started at once and played at one speed, they meet `contact` of
/// the way through. A kill is longer than a swing, since the victim falls
/// and lies still in it; its own length is `frames / fps`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KillPair {
    pub kill: MoveClip,
    pub killed: MoveClip,
    /// How far apart the two men stand, position to position, in tiles (the
    /// world's units, which models are baked in), the victim facing the
    /// killer. Warp both towards this before the contact. It allows for
    /// where each model's feet are drawn from its position (see
    /// [`Body::feet`]), so the two meet as they were made to.
    pub reach: f32,
    /// How far to the killer's left of his facing the victim stands, in
    /// tiles: a staff or lance held to one side draws a man aside of his
    /// position too ([`Body::side`]). Small (up to 0.3 tiles), and not yet
    /// used by the puppets.
    #[allow(
        dead_code,
        reason = "puppets.rs may place its kills by it (docs/28, stage 5)"
    )]
    pub aside: f32,
    /// How far through both halves (0 to 1, as [`MoveClip::at`] counts) the
    /// blow lands.
    pub contact: f32,
}

impl KillPair {
    /// How the puppets time it.
    fn timing(&self) -> KillTiming {
        KillTiming {
            seconds: self.kill.seconds(),
            contact: self.contact,
            reach: self.reach,
        }
    }
}

/// A model posed from a skeleton.
#[derive(Clone, Copy, Debug)]
struct Body {
    skeleton: u32,
    /// How much bigger the model is than its skeleton.
    size: f32,
    /// How far in front of a soldier's position his model's feet (the
    /// skeleton's origin, which its moves are made from) are drawn, in
    /// tiles: the baker centres a model on its rest pose's bounds, so a long
    /// weapon held forward bakes the body behind his position (by 0.66 tiles
    /// for the Yari Ashigaru). A soldier who stands on his feet is drawn
    /// moved forward by `shift`, so for him it is 0; a beast whose skeleton
    /// sits away from its legs keeps the bake's.
    feet: f32,
    /// How far to a soldier's left of his position his feet are drawn, in
    /// tiles, the same way (a staff or lance held to one side).
    side: f32,
    /// How far forward of where the bake centred him he is drawn, so that
    /// he stands on his position ([`Models::feet_shift`]): his feet are then
    /// drawn there, and `feet` is 0.
    shift: f32,
}

/// A kill a model can play.
#[derive(Clone, Copy, Debug)]
struct KillFor {
    /// The model it is played on.
    victim: u32,
    /// How well it fits the killer's weapon (as the move picker scores it).
    fit: u32,
    /// Its index in [`Clips::pairs`].
    id: u16,
}

/// A stored joint pose as a matrix, from the joint's space to its parent's.
fn joint_matrix(p: &JointPose) -> Mat4 {
    use gc_assets::model::f16_value;
    let (lo, hi) = (
        |w: u32| f16_value(w as u16),
        |w: u32| f16_value((w >> 16) as u16),
    );
    let r = Quat::from_xyzw(lo(p[0]), hi(p[0]), lo(p[1]), hi(p[1]));
    let t = Vec3::new(lo(p[2]), hi(p[2]), lo(p[3]));
    Mat4::from_scale_rotation_translation(Vec3::splat(hi(p[3])), r, t)
}

/// Every how many frames of a clip [`posed_reach`] looks.
const REACH_FRAMES: usize = 3;

/// How far soldier `model` reaches, in tiles, from half way up its height
/// over where it stands, in any of its own clips or the fight library's
/// moves for its weapon: a moth that hovers, a pike held out and a man
/// thrown by a kill reach well past their height. Each bone's vertices are
/// taken as a ball round their middle, so it is a little generous. 0 for a
/// model that is not posed from a skeleton.
pub fn posed_reach(models: &Models<'_>, model: usize) -> f32 {
    let anim = &models.anim;
    let Some(fit) = anim.fit(model) else {
        return 0.0;
    };
    let fix = |k: usize| {
        let f = &anim.fixes[fit.first_fix as usize + k];
        Mat4::from_cols_array_2d(&[
            [f[0], f[4], f[8], 0.0],
            [f[1], f[5], f[9], 0.0],
            [f[2], f[6], f[10], 0.0],
            [f[3], f[7], f[11], 1.0],
        ])
    };
    let record = &models.models[model];
    let first = record.first_vertex as usize;
    let vertices = &models.vertices[first..first + record.vertex_count as usize];
    let at = |v: &ModelVertex| Vec3::from(v.pos.map(f32::from)) / POSITION_SCALE;
    let bones_of = |v: &ModelVertex| {
        let held = |&(_, w): &(u8, u8)| w > 0;
        (v.bones.into_iter().zip(v.weights).filter(held)).map(|(b, _)| usize::from(b))
    };
    let mut boxes = vec![(Vec3::INFINITY, Vec3::NEG_INFINITY); record.bones as usize];
    for v in vertices {
        for b in bones_of(v) {
            boxes[b] = (boxes[b].0.min(at(v)), boxes[b].1.max(at(v)));
        }
    }
    // Each bone's ball: its middle and its radius.
    let mut balls: Vec<(Vec3, f32)> = (boxes.iter())
        .map(|(lo, hi)| ((*lo + *hi) * 0.5, f32::NEG_INFINITY))
        .collect();
    for v in vertices {
        for b in bones_of(v) {
            balls[b].1 = balls[b].1.max(balls[b].0.distance(at(v)));
        }
    }
    let middle = Vec3::Y * (record.height * 0.5);
    let far = |b: usize, to: Mat4| match balls[b] {
        // No vertex follows this bone.
        (_, radius) if radius < 0.0 => 0.0,
        (at, radius) => {
            to.transform_point3(at).distance(middle) + radius * to.x_axis.truncate().length()
        }
    };
    let skeleton = &anim.skeletons[fit.skeleton as usize];
    let joints = anim.joints_of(fit.skeleton as usize);
    let root = Mat4::from_translation(Vec3::Z * models.feet_shift(model)) * fix(0);
    let posts: Vec<Mat4> = (0..joints.len()).map(|j| fix(1 + j)).collect();
    // The last bone never moves.
    let mut reach = far(joints.len(), Mat4::IDENTITY);
    let mut placed: Vec<Option<Mat4>> = vec![None; joints.len()];
    let own = (models.clips_of(model).iter()).map(|c| (c.first_row, c.frames));
    let library = (anim.moves_of(fit.skeleton as usize))
        .filter(|(_, m)| !m.additive() && [Weapon::Any, fit.weapon()].contains(&m.weapon()))
        .map(|(_, m)| (m.first_row, m.frames));
    for (first, frames) in own.chain(library) {
        for row in (first..first + frames).step_by(REACH_FRAMES) {
            let base = (skeleton.first_pose + row * skeleton.joints) as usize;
            let poses = &anim.frames[base..base + joints.len()];
            placed.fill(None);
            for (j, &post) in posts.iter().enumerate() {
                let to = place_joint(joints, poses, root, &mut placed, j);
                reach = reach.max(far(j, to * post));
            }
        }
    }
    reach
}

/// Joint `j`'s matrix into the model's space, its parents' found first.
fn place_joint(
    joints: &[JointRecord],
    poses: &[JointPose],
    root: Mat4,
    placed: &mut [Option<Mat4>],
    j: usize,
) -> Mat4 {
    if let Some(done) = placed[j] {
        return done;
    }
    let parent = match joints[j].parent {
        ROOT => root,
        p => place_joint(joints, poses, root, placed, usize::from(p)),
    };
    let to = parent * joint_matrix(&poses[j]);
    placed[j] = Some(to);
    to
}

/// Where `model`'s chest joint is in frame `row` of its skeleton's block,
/// from the soldier's position, in tiles: `x` to his left, `y` ahead along
/// his facing (model space's x and z).
/// `shift` is how far forward the model is drawn ([`Models::feet_shift`]).
fn chest_at(
    anim: &gc_assets::anim::Anim<'_>,
    model: usize,
    row: u32,
    shift: f32,
) -> Option<glam::Vec2> {
    let at = joint_at(anim, model, Role::Chest, row)?;
    Some(glam::Vec2::new(at.x, at.z + shift))
}

/// Where `model`'s joint of `role` is in frame `row` of its skeleton's
/// block, in model space, in tiles: the joint's pose composed up to the
/// root, then turned, sized and placed into the model by its fit.
fn joint_at(anim: &gc_assets::anim::Anim<'_>, model: usize, role: Role, row: u32) -> Option<Vec3> {
    let fit = anim.fit(model)?;
    let sk = anim.skeletons.get(fit.skeleton as usize)?;
    let joints = anim.joints_of(fit.skeleton as usize);
    let mut j = joints.iter().position(|j| j.role == role as u8)?;
    let base = (sk.first_pose + row * sk.joints) as usize;
    let mut at = Vec3::ZERO;
    loop {
        at = joint_matrix(anim.frames.get(base + j)?).transform_point3(at);
        match joints.get(j)?.parent {
            ROOT => break,
            parent => j = usize::from(parent),
        }
    }
    let f = anim.fixes.get(fit.first_fix as usize)?;
    let row = |r: usize| f[r] * at.x + f[r + 1] * at.y + f[r + 2] * at.z + f[r + 3];
    Some(Vec3::new(row(0), row(4), row(8)))
}

/// How far a victim's size may be from the one the kill was made for (as a
/// share of the killer's, `PairRecord::victim_size`) for it to still meet.
const KILL_SIZES: core::ops::RangeInclusive<f32> = 0.9..=1.1;

/// How far in front of the killer's origin the finishers made for `weapon`
/// strike the chest of a man lying on his back, in the skeleton's space (the
/// Ember men's metres): a yari's tip is 3.3 m from the hands that hold it, so
/// it stabs from much further out than a katana. These are where the
/// finishers in `ember-men-finishers-1.glb` were made to strike
/// (`design/faction-looks/fight-library/finishers/FINISHERS.md`), and the
/// Oni-Bound's kanabo in `oni-kanabo-1.glb` (`kanabo-1/NOTES.md`; its
/// skeleton is the men's, drawn half as big again). These hold for the
/// Ember men's rig only: a finisher made at another reach, or on another
/// rig, needs its reach in the pack, as a kill's is.
fn finish_reach(weapon: Weapon) -> f32 {
    match weapon {
        Weapon::Spear => 3.38,
        Weapon::AxeMace => 1.0,
        _ => 0.91,
    }
}

/// A finisher: a blow struck down at a man already lying on his back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finisher {
    /// Played once over its own length, as an attack: its blow lands at
    /// `BLOW_AT` of the way through.
    pub strike: MoveClip,
    /// How far in front of the killer's position the lying man's chest
    /// ([`Clips::lying_chest`]) should be, in tiles, allowing for where the
    /// killer's feet are drawn ([`Body::feet`]).
    pub reach: f32,
    /// And how far to the killer's left of his facing ([`Body::side`]).
    pub aside: f32,
}

/// How far a hero's hips go from where they are as he stands idle, and his
/// head from where it is over them, for each frame of a move, in model
/// space, in tiles: a move laid on his upper body alone leaves the hips to
/// the one under it.
struct HeadTrack {
    first_row: u32,
    from_idle: Vec<[Vec3; 2]>,
}

/// Per model, the move for each action, picked once by the move picker
/// (`moves.rs`).
pub struct Clips {
    by_model: Vec<ModelClips>,
    /// Per model posed from a skeleton, its body.
    body: Vec<Option<Body>>,
    /// Per model, the kills it can play on each model, their reach in its
    /// size.
    kills: Vec<Vec<KillFor>>,
    /// Every model's kills, by [`KillFor::id`]: the index the puppets name
    /// one by ([`Move::Kill`], [`crate::puppets::Corpse::kill`]).
    pairs: Vec<KillPair>,
    /// Per model, where his head goes in each blow he may strike: the
    /// heroes' only, for the view from their eyes ([`Clips::head_from_idle`]).
    heads: Vec<Vec<HeadTrack>>,
}

impl Clips {
    pub fn new(models: &Models<'_>) -> Clips {
        let moves = Moves::new(models);
        // How far forward each model is drawn onto its feet.
        let shifts: Vec<f32> = (0..models.models.len())
            .map(|m| models.feet_shift(m))
            .collect();
        let by_model: Vec<ModelClips> = (0..models.models.len())
            .map(|m| {
                // A model that names what it holds plays the moves made for it.
                let weapon = models.anim.weapon_of(m);
                let pick = |w: Want| moves.pick(m, Want { weapon, ..w });
                let choices = |act| {
                    moves.choices(
                        m,
                        Want {
                            weapon,
                            ..Want::new(act)
                        },
                    )
                };
                let dies = choices(Act::Death);
                ModelClips {
                    lying: dies
                        .iter()
                        .map(|d| chest_at(&models.anim, m, d.first_row + d.frames - 1, shifts[m]))
                        .collect(),
                    actions: ACTIONS.map(|a| pick(want(a))),
                    parry: choices(Act::Parry).first().copied(),
                    swings: choices(Act::Attack),
                    dies,
                    staggers: choices(Act::Stagger),
                    finishes: choices(Act::Finish),
                    gait: gait_of(models, m),
                    release: release_of(models.models[m].name()),
                    brace: match weapon {
                        Weapon::Spear | Weapon::Polearm => POLE_BRACE,
                        _ => 1.0,
                    },
                    layered: layered(models, m),
                }
            })
            .collect();
        let anim = &models.anim;
        let body: Vec<Option<Body>> = (0..models.models.len())
            .map(|m| {
                let fit = anim.fit(m)?;
                // The model's first fix sizes and turns the skeleton's space
                // into it, and places it.
                let f = anim.fixes.get(fit.first_fix as usize)?;
                Some(Body {
                    skeleton: fit.skeleton,
                    size: (f[0] * f[0] + f[4] * f[4] + f[8] * f[8]).sqrt(),
                    feet: f[11] + shifts[m],
                    side: f[3],
                    shift: shifts[m],
                })
            })
            .collect();
        // Every kill each model can play on each other one, its reach
        // allowing for where the two men's feet are drawn.
        let (mut kills, mut pairs) = (Vec::with_capacity(body.len()), Vec::new());
        for (m, killer) in body.iter().enumerate() {
            let mut own = Vec::new();
            if let Some(killer) = *killer {
                let weapon = anim.weapon_of(m);
                for p in anim.pairs {
                    let (kill, killed) =
                        (&anim.moves[p.kill as usize], &anim.moves[p.killed as usize]);
                    let Some(fit) = crate::moves::fits(kill.weapon(), weapon, Weapon::Any) else {
                        continue;
                    };
                    if u32::from(kill.skeleton) != killer.skeleton {
                        continue;
                    }
                    for (v, victim) in body.iter().enumerate() {
                        let Some(victim) = *victim else { continue };
                        let reach = p.reach * killer.size + killer.feet + victim.feet;
                        // A rider and a spearman both drawn well behind their
                        // positions would have the killer stand beyond the
                        // victim, and the two turn to face the wrong way.
                        let fits = victim.skeleton == u32::from(killed.skeleton)
                            && KILL_SIZES.contains(&(victim.size / killer.size / p.victim_size))
                            && reach > 0.0;
                        let (true, Ok(id)) = (fits, u16::try_from(pairs.len())) else {
                            continue;
                        };
                        own.push(KillFor {
                            victim: v as u32,
                            fit,
                            id,
                        });
                        pairs.push(KillPair {
                            kill: MoveClip::of_move(kill),
                            killed: MoveClip::of_move(killed),
                            reach,
                            // The victim's left is the killer's right.
                            aside: killer.side + victim.side,
                            contact: p.contact,
                        });
                    }
                }
            }
            kills.push(own);
        }
        let heads = (0..models.models.len())
            .map(|m| {
                if !crate::person_body::is_hero(models.models[m].name()) {
                    return Vec::new();
                }
                let own = &by_model[m];
                let idle = own.actions[Action::Idle as usize];
                let parts = |row| {
                    let hips = joint_at(anim, m, Role::Hips, row).unwrap_or_default();
                    Some([hips, joint_at(anim, m, Role::Head, row)? - hips])
                };
                let Some(still) = idle.and_then(|c| parts(c.first_row)) else {
                    return Vec::new();
                };
                let mut moves: Vec<MoveClip> = (own.swings.iter().copied())
                    .chain(own.finishes.iter().copied())
                    .chain(kills[m].iter().map(|k| pairs[usize::from(k.id)].kill))
                    .filter(|c| !c.additive)
                    .collect();
                moves.sort_by_key(|c| c.first_row);
                moves.dedup_by_key(|c| c.first_row);
                (moves.iter())
                    .map(|c| HeadTrack {
                        first_row: c.first_row,
                        from_idle: (c.first_row..c.first_row + c.frames)
                            .map(|row| {
                                parts(row)
                                    .map_or([Vec3::ZERO; 2], |p| [p[0] - still[0], p[1] - still[1]])
                            })
                            .collect(),
                    })
                    .collect()
            })
            .collect();
        Clips {
            by_model,
            body,
            kills,
            pairs,
            heads,
        }
    }

    /// How far the head of a hero of `model` is from where it is as he
    /// stands idle, in model space (`x` to his left, `y` up, `z` ahead), in
    /// tiles, when he shows `pose` with `layers` on it. Zero in a move that
    /// is not a blow, and for anyone else.
    pub fn head_from_idle(&self, model: usize, pose: Pose, layers: &[PoseLayer]) -> Vec3 {
        let tracks = self.heads.get(model).map_or(&[][..], Vec::as_slice);
        let at = |row: u16| {
            let row = u32::from(row);
            (tracks.iter())
                .find_map(|t| t.from_idle.get(row.checked_sub(t.first_row)? as usize))
                .copied()
                .unwrap_or_default()
        };
        let part = |b: u8| f32::from(b) / 255.0;
        let mix = |a: [Vec3; 2], b: [Vec3; 2], by: f32| [a[0].lerp(b[0], by), a[1].lerp(b[1], by)];
        let shown = |rows: [u16; 2], blend: f32| mix(at(rows[0]), at(rows[1]), blend);
        let [hips, above] = (layers.iter())
            .filter(|l| l.flags & LAYER_ADDITIVE == 0 && l.mask != Mask::Legs as u8)
            .fold(shown(pose.rows, pose.blend), |under, l| {
                let over = mix(under, shown(l.frames, part(l.blend)), part(l.weight));
                if l.mask == Mask::All as u8 {
                    over
                } else {
                    [under[0], over[1]]
                }
            });
        hips + above
    }

    /// The kills a man of `killer_model` may play on one of `victim_model`
    /// (see [`Clips::kill_pair`]): those that fit best, in a fixed order.
    fn best_kills(
        &self,
        killer_model: usize,
        victim_model: usize,
    ) -> impl Iterator<Item = &KillFor> + '_ {
        let kills = self.kills.get(killer_model).map_or(&[][..], Vec::as_slice);
        let victim = victim_model as u32;
        let best = kills
            .iter()
            .filter(|k| k.victim == victim)
            .map(|k| k.fit)
            .max();
        kills
            .iter()
            .filter(move |k| k.victim == victim && Some(k.fit) == best)
    }

    /// The matched kill a man of `killer_model` plays on one of
    /// `victim_model` (model indices, as for [`Clips::clip`]), if the two
    /// have one made for them and the killer's weapon, and are near enough
    /// one size for it to meet; otherwise `None`, and
    /// the fight plays a plain attack with one of the victim's hits and his
    /// death.
    /// `seed` picks among the kills that fit best (made for the killer's
    /// weapon before made for any). The battle takes them all at once,
    /// through [`Clips::kills_of`]; the tests ask one at a time.
    #[cfg(test)]
    pub fn kill_pair(
        &self,
        killer_model: usize,
        victim_model: usize,
        seed: u32,
    ) -> Option<KillPair> {
        let n = self.best_kills(killer_model, victim_model).count();
        let k = self
            .best_kills(killer_model, victim_model)
            .nth(seed as usize % n.max(1))?;
        Some(self.pairs[usize::from(k.id)])
    }

    /// Every matched kill between the unit types whose models are `units`,
    /// for the puppets: each kill named by its index here, as [`Move::Kill`]
    /// and [`crate::puppets::Corpse::kill`] give it back.
    /// Each unit type's finisher reach goes with them, for its men to
    /// stand that far from a man on the ground they strike down at, and
    /// where its men lying dead have their chests, for them to strike at,
    /// and how much further back its men stand in a duel, to make up for
    /// being drawn forward onto their feet ([`Body::shift`]).
    pub fn kills_of(&self, units: &[Option<usize>]) -> Kills {
        let mut kills = Kills::new(self.pairs.iter().map(KillPair::timing).collect());
        let mut ids = Vec::new();
        for (k, killer) in units.iter().enumerate() {
            let Some(killer) = *killer else { continue };
            if let Some(f) = self.finisher(killer, 0) {
                kills.add_finisher(k as u16, f.reach, f.strike.seconds());
            }
            let chests = (0..=u8::MAX).map(|look| self.lying_chest(killer, look));
            kills.add_chests(k as u16, chests.collect());
            if let Some(body) = self.body.get(killer).copied().flatten() {
                kills.add_stand_off(k as u16, body.shift);
            }
            if self.kills.get(killer).is_none_or(Vec::is_empty) {
                continue;
            }
            for (v, victim) in units.iter().enumerate() {
                let Some(victim) = *victim else { continue };
                ids.clear();
                ids.extend(self.best_kills(killer, victim).map(|k| k.id));
                kills.add(k as u16, v as u16, &ids);
            }
        }
        kills
    }

    /// A half of a matched kill for `model` to show (the showroom): the
    /// killer's half of its first kill, else the victim's half of the first
    /// made for its skeleton.
    pub fn kill_half(&self, model: usize) -> Option<MoveClip> {
        if let Some(k) = self.kills.get(model)?.first() {
            return Some(self.pairs[k.id as usize].kill);
        }
        let mut all = self.kills.iter().flatten();
        let k = all.find(|k| k.victim == model as u32)?;
        Some(self.pairs[k.id as usize].killed)
    }

    /// A finisher for `model`, made for its weapon (else for any), `seed`
    /// picking among them; `None` for a model with none.
    pub fn finisher(&self, model: usize, seed: u32) -> Option<Finisher> {
        let strike = nth(&self.by_model.get(model)?.finishes, seed)?;
        let body = (*self.body.get(model)?)?;
        Some(Finisher {
            strike,
            reach: finish_reach(strike.weapon) * body.size + body.feet,
            aside: body.side,
        })
    }

    /// Where the chest of a man of `model` lying dead (or knocked down,
    /// which ends the same way) is from his position, in tiles at the
    /// model's size: `y` ahead along the facing he fell with (negative when
    /// he fell on his back: about 0.7 tiles behind his feet in an Ember
    /// man's own death, more for a bigger one, 0.3 in the library's, which
    /// keep the hips on the spot; positive in its fall onto the face), `x` to
    /// his left. `look` is his, as for
    /// [`Clips::death`]. A finisher strikes there. `None` for a model with no
    /// death move or not posed from a skeleton.
    pub fn lying_chest(&self, model: usize, look: u8) -> Option<glam::Vec2> {
        let own = self.by_model.get(model)?;
        let k = by_look(u32::from(look), DEATH_SALT) as usize % own.lying.len().max(1);
        *own.lying.get(k)?
    }

    /// How far through `model`'s shot clip it looses.
    pub fn release(&self, model: usize) -> f32 {
        self.by_model[model].release
    }

    /// How much of its guard `model` takes up when it is braced.
    pub fn brace(&self, model: usize) -> f32 {
        self.by_model[model].brace
    }

    /// How `model` covers ground.
    pub fn gait(&self, model: usize) -> Gait {
        self.by_model[model].gait
    }

    /// Whether moves can be laid on `model`'s legs or upper body alone.
    pub fn layered(&self, model: usize) -> bool {
        self.by_model.get(model).is_some_and(|m| m.layered)
    }

    /// How far through matched kill `pair` its blow lands, and how long it
    /// lasts in seconds.
    pub fn contact(&self, pair: u16) -> Option<(f32, f32)> {
        let p = self.pairs.get(usize::from(pair))?;
        Some((p.contact, p.kill.seconds()))
    }

    /// The move `model` plays for `action`.
    pub fn clip(&self, model: usize, action: Action) -> Option<MoveClip> {
        self.by_model.get(model)?.actions[action as usize]
    }

    /// Whether `model` has a move of its own for `action`, not one it falls
    /// back on.
    pub fn has(&self, model: usize, action: Action) -> bool {
        let own = |a: Action| self.clip(model, a).filter(|c| c.act == want(a).act);
        match action {
            Action::Attack2 => {
                own(action).is_some_and(|c| own(Action::Attack).is_none_or(|a| a != c))
            }
            _ => own(action).is_some(),
        }
    }

    /// The pose for `action` `seconds` into its move, looping.
    pub fn pose(&self, model: usize, action: Action, seconds: f32) -> Option<Pose> {
        Some(self.clip(model, action)?.looping(seconds))
    }

    /// The pose `fraction` (0 to 1) of the way through the move for
    /// `action`, played once whatever its length.
    pub fn at(&self, model: usize, action: Action, fraction: f32) -> Option<Pose> {
        Some(self.clip(model, action)?.at(fraction))
    }

    /// The pose `seconds` after falling dead (negative while he still
    /// stands, waiting for the blow), and whether to lay the model flat: see
    /// `fall`. A man who fell to matched kill `kill` plays its victim's
    /// half, which began with his killer's, its contact before the blow.
    /// `look` is his ([`crate::puppets::Soldier::look`]), as for
    /// [`Clips::fight`], so a man knocked down and killed lying lies as he
    /// fell.
    pub fn death(
        &self,
        model: usize,
        seconds: f32,
        kill: Option<u16>,
        look: u8,
    ) -> Option<(Pose, bool)> {
        match kill.and_then(|k| self.pairs.get(usize::from(k))) {
            Some(p) => Some((p.killed.at(seconds / p.killed.seconds() + p.contact), false)),
            None => self.fall(
                model,
                u32::from(look),
                |die| seconds * die.fps,
                seconds >= 0.0,
            ),
        }
    }

    /// The death a man of `model` with `look` dies, if it has any.
    fn die(&self, model: usize, look: u32) -> Option<MoveClip> {
        nth(&self.by_model.get(model)?.dies, by_look(look, DEATH_SALT))
    }

    /// His death move (by `look`) at the frame `frame` picks, held on its
    /// first and last frames, or for a model without one its idle pose,
    /// laid flat when `down`.
    fn fall(
        &self,
        model: usize,
        look: u32,
        frame: impl FnOnce(&MoveClip) -> f32,
        down: bool,
    ) -> Option<(Pose, bool)> {
        match self.die(model, look) {
            Some(die) => Some((die.at_frame(frame(&die)), false)),
            None => Some((self.pose(model, Action::Idle, 0.0)?, down)),
        }
    }

    /// The pose for a soldier's move in a duel, and whether to lay the model
    /// flat (a knockdown on a model with no death clip). `seconds` keeps the
    /// guard's idle loop going, and `look` (his
    /// [`crate::puppets::Soldier::look`]) picks among the moves the model
    /// has for a swing, a stagger and a fall, so the men of a regiment play
    /// different ones.
    pub fn fight(&self, model: usize, fight: Move, seconds: f32, look: u8) -> Option<(Pose, bool)> {
        let look = u32::from(look);
        let standing = |pose: Option<Pose>| Some((pose?, false));
        let own = self.by_model.get(model)?;
        match fight {
            Move::Guard => standing(self.pose(model, Action::Idle, seconds)),
            Move::Cheer => standing(self.pose(model, Action::Cheer, seconds)),
            Move::Kill { pair, at } => {
                standing(Some(self.pairs.get(usize::from(pair))?.kill.at(at)))
            }
            Move::Killed { pair, at } => {
                standing(Some(self.pairs.get(usize::from(pair))?.killed.at(at)))
            }
            // Each blow the next of his attacks; a killing blow his first.
            Move::Swing { at, blow } => {
                let k = blow.map_or(0, |b| b.wrapping_add(by_look(look, SWING_SALT)));
                standing(Some(nth(&own.swings, k)?.at(at)))
            }
            // Struck down with a move made for it, else his first attack.
            Move::Finish { at, seed } => match self.finisher(model, seed) {
                Some(f) => standing(Some(f.strike.at(at))),
                None => standing(self.at(model, Action::Attack, at)),
            },
            Move::Parry(f) => {
                let parry = own.parry?;
                if parry.act == Act::Parry {
                    standing(Some(parry.at(f)))
                } else {
                    // Raise the weapon to meet the blow and recover.
                    standing(Some(parry.at(PARRY_DEPTH * peak(f))))
                }
            }
            // Duck behind the shield and come back up.
            Move::Block(f) => standing(self.at(model, Action::Block, BLOCK_DEPTH * peak(f))),
            // A stagger, or the hit standing in for one.
            Move::Stagger(f) => {
                standing(Some(nth(&own.staggers, by_look(look, STAGGER_SALT))?.at(f)))
            }
            // Fall, lie still a moment and get up: the death move played
            // forward, then back.
            Move::Down(f) => {
                let depth = down_depth(f);
                self.fall(
                    model,
                    look,
                    |die| depth * (die.frames - 1) as f32,
                    depth > 0.5,
                )
            }
        }
    }
}

/// How far down a knockdown `f` (0 to 1) through has him: falling, lying
/// still a moment, then getting up.
pub fn down_depth(f: f32) -> f32 {
    (f / DOWN_FALL).min((1.0 - f) / DOWN_RISE).clamp(0.0, 1.0)
}

/// Seconds over which a dying soldier's feet leave the ground's hold.
const FEET_FADE: f32 = 0.3;

/// [`gc_render::SoldierInstance::feet`] for a soldier `share` (0 to 1) of the
/// way to keeping his feet as the move puts them.
pub fn feet_as_posed(share: f32) -> u8 {
    (share.clamp(0.0, 1.0) * f32::from(gc_render::FEET_AS_POSED)).round() as u8
}

/// [`gc_render::SoldierInstance::feet`] for a soldier `seconds` into his
/// death (negative while he still stands, waiting for the blow).
pub fn dying_feet(seconds: f32) -> u8 {
    feet_as_posed(seconds / FEET_FADE)
}

/// Small differences between soldiers of one model, so a regiment does not
/// look cloned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// For the last byte of [`gc_render::SoldierInstance::color`]
    /// ([`gc_render::TONE_NEUTRAL`] leaves him as painted).
    pub tone: u8,
    /// Playback rate of his idle, walk and run loops, 0.93 to 1.07.
    pub rate: f32,
    /// His height, 0.97 to 1.03.
    pub scale: f32,
}

/// The tone byte a unit's body is drawn with: a siege engine, whole or
/// wrecked, has one of its own, which no man is given. Nor is he given the
/// neutral one: the realistic look takes that for a building, without his
/// side's colours.
pub fn tone_of(tone: u8, engine: bool) -> u8 {
    match tone {
        _ if engine => gc_render::TONE_ENGINE,
        gc_render::TONE_ENGINE | gc_render::TONE_NEUTRAL => gc_render::TONE_NEUTRAL + 1,
        tone => tone,
    }
}

/// The look of a soldier whose stable look value is `seed`
/// (`puppets::Soldier::look`).
pub fn look(seed: u8) -> Look {
    let mix = |salt| crate::puppets::mix(u32::from(seed), 0, 0, salt);
    Look {
        tone: seed,
        rate: 0.93 + 0.14 * mix(1),
        scale: 0.97 + 0.06 * mix(2),
    }
}

/// 0 at both ends of `f` (0 to 1), rising to 1 halfway.
fn peak(f: f32) -> f32 {
    1.0 - (2.0 * f - 1.0).abs()
}

/// Whether model `name` is kept for making others from and never drawn
/// alone, so it may lack clips: a horse's coats, and a siege tower whole
/// and damaged on its rig.
#[cfg(test)]
pub(crate) fn never_drawn_alone(name: &str) -> bool {
    let kept = ["Seiro", "Phase Arch", "Bone Belfry", "Climbing Hulk"]
        .iter()
        .filter_map(|tower| name.strip_prefix(tower))
        .any(|look| [" Whole", " Damaged"].contains(&look));
    name.starts_with("Horse ") || kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_assets::model::ClipKind;
    use std::path::{Path, PathBuf};

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    /// The models of a pack in `assets`.
    fn with_older(path: &Path, then: impl FnOnce(&Models<'_>)) {
        let file = std::fs::read(path).expect("the pack");
        let store = gc_assets::aligned_copy(&file);
        let view = &bytemuck::cast_slice::<u128, u8>(&store)[..file.len()];
        with_models(view, |m| {
            then(m);
            Ok(())
        })
        .expect("the pack loads");
    }

    /// The program goes without the older models once `assets/art.list` names
    /// art files, so those must have every one of them. (Until then the older
    /// ones are loaded, and there is nothing to compare.)
    #[test]
    fn every_older_model_is_among_those_the_game_loads() {
        if gc_art::models().is_some() {
            return;
        }
        let models = load().expect("the art files");
        let mut packs = vec![assets().join("models.pak")];
        let buildings = std::fs::read_dir(assets().join("buildings")).expect("the folder");
        packs.extend(buildings.map(|e| e.expect("a file").path()));
        packs.retain(|p| p.extension().is_some_and(|x| x == "pak"));
        assert!(packs.len() > 1);
        for path in packs {
            with_older(&path, |older| {
                for m in older.models {
                    let name = m.name();
                    assert!(models.by_name(name).is_some(), "{name}: no newer model");
                }
            });
        }
    }

    /// The Ultra class maps are numbered by the soldier pack's materials (the
    /// shader reads map `n` for material `n`); a textured model added to or
    /// taken out of models.ron without a new bake of both would shift every
    /// later soldier onto another material's classes.
    #[test]
    fn the_unit_class_maps_are_one_a_soldier_material() {
        let mut materials = 0;
        with_older(&assets().join("models.pak"), |m| materials = m.materials());
        let detail = Pack::parse(gc_art::detail_ultra()).expect("detail-ultra.pak parses");
        let detail = Detail::from_pack(&detail).expect("detail-ultra.pak loads");
        assert_eq!(
            detail.unit_maps(),
            materials,
            "detail-ultra.pak's unit class maps and models.pak's materials differ: \
             re-run tools/ground_textures/unit_classes.py and re-bake --detail-ultra"
        );
    }

    #[test]
    fn looks_stay_in_range_and_vary() {
        let looks: Vec<Look> = (0..=255).map(look).collect();
        assert!(looks.iter().all(|l| (0.93..=1.07).contains(&l.rate)));
        assert!(looks.iter().all(|l| (0.97..=1.03).contains(&l.scale)));
        assert!(looks.iter().any(|l| l.rate < 0.96) && looks.iter().any(|l| l.rate > 1.04));
        assert!(looks.iter().any(|l| l.scale < 0.98) && looks.iter().any(|l| l.scale > 1.02));
    }

    #[test]
    fn embedded_models_load_and_dress_every_unit_type() {
        let models = load().unwrap();
        let data = crate::data::load();
        for u in data.units {
            assert!(
                models.by_name(u.name()).is_some(),
                "no model for {}",
                u.name()
            );
        }
        // The siege kit's engines wear their own models (docs/49).
        for u in data.conquest_units.iter().filter(|u| u.siege_kit()) {
            let m = models.by_name(u.name()).map(|i| &models.models[i]);
            assert!(
                m.is_some_and(|m| !m.is_still()),
                "no model for {}",
                u.name()
            );
        }
    }

    #[test]
    fn actions_are_listed_in_order() {
        for (k, a) in ACTIONS.into_iter().enumerate() {
            assert_eq!(a as usize, k, "{a:?}");
        }
    }

    /// The clips the game picked before the move picker, best first: plain
    /// clips must still play exactly these.
    fn old_candidates(action: Action) -> &'static [ClipKind] {
        use ClipKind::*;
        match action {
            Action::Idle => &[Idle],
            Action::Walk => &[Walk, Run, Idle],
            Action::Run => &[Run, Walk, Idle],
            Action::Attack => &[Attack, Attack2, Idle],
            Action::Attack2 => &[Attack2, Attack, Idle],
            Action::Shoot => &[Shoot, Attack, Idle],
            Action::Cheer => &[Cheer, Idle],
            Action::Hit => &[Hit, Idle],
            Action::Block => &[Block, Idle],
        }
    }

    #[test]
    fn the_picker_plays_the_clips_the_game_always_did() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let rows = |c: Option<MoveClip>| c.map(|c| (c.first_row, c.frames));
        let old = |m, kinds: &[ClipKind]| {
            kinds
                .iter()
                .find_map(|&k| models.clip(m, k))
                .map(|c| (c.first_row, c.frames))
        };
        // A model that names what it holds may play moves made for it
        // instead (see `weapon_moves_are_played_by_the_models_holding_them`).
        let made_for = |m: usize, c: Option<MoveClip>| {
            let weapon = models.anim.weapon_of(m);
            weapon != Weapon::Any && c.is_some_and(|c| c.weapon == weapon)
        };
        for m in 0..models.models.len() {
            for a in ACTIONS {
                let c = clips.clip(m, a);
                if !made_for(m, c) {
                    assert_eq!(rows(c), old(m, old_candidates(a)), "{m} {a:?}");
                }
            }
            let own = &clips.by_model[m];
            // A man's own death stays among his deaths, beside the library's
            // made for any man, unless he holds a weapon that has its own.
            let die = old(m, &[ClipKind::Die]);
            if !own.dies.iter().any(|&d| made_for(m, Some(d))) {
                assert!(
                    die.is_none_or(|die| own.dies.iter().any(|d| (d.first_row, d.frames) == die)),
                    "{m}"
                );
            }
            if !made_for(m, own.parry) {
                assert_eq!(rows(own.parry), old(m, old_candidates(Action::Attack)));
            }
            let stagger = own.staggers.first().copied();
            if !made_for(m, stagger) {
                assert_eq!(rows(stagger), old(m, old_candidates(Action::Hit)));
            }
        }
    }

    /// The culling counts on a soldier's reach: it is past his height where
    /// his clips take him past it, and never so wide that it hides nothing.
    #[test]
    fn a_soldiers_reach_holds_him_in_all_his_clips() {
        let models = load().unwrap();
        let by = |name| models.by_name(name).unwrap();
        let reach = |name| posed_reach(&models, by(name));
        // It hovers far above its own height.
        let glass = &models.models[by("Skyglass")];
        assert!(glass.height < 1.0 && reach("Skyglass") > 2.0);
        let man = &models.models[by("Yari Ashigaru")];
        let (tall, far) = (man.height, reach("Yari Ashigaru"));
        assert!(far > 2.8 && far < 2.0 * tall, "{tall} {far}");
        let is_still = gc_assets::model::ModelRecord::is_still;
        let still = models.models.iter().position(is_still).unwrap();
        assert_eq!(posed_reach(&models, still), 0.0);
        for (m, record) in models.models.iter().enumerate() {
            let far = posed_reach(&models, m);
            assert!(far < 3.0 * record.height.max(1.5), "{m}: {far}");
        }
    }

    #[test]
    fn weapon_moves_are_played_by_the_models_holding_them() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name| models.by_name(name).unwrap();
        let weapon = |name, a| clips.clip(by(name), a).map(|c| (c.act, c.weapon));
        // The Ember men's fight library: katana and spear moves.
        let katana = Some((Act::Attack, Weapon::TwoHanded));
        assert_eq!(weapon("Katana Samurai", Action::Attack), katana);
        assert_eq!(weapon("The Ronin", Action::Attack), katana);
        let spear = Some((Act::Attack, Weapon::Spear));
        assert_eq!(weapon("Yari Ashigaru", Action::Attack), spear);
        let parry = clips.by_model[by("Yari Ashigaru")].parry.unwrap();
        assert_eq!((parry.act, parry.weapon), (Act::Parry, Weapon::Spear));
        // Walking is still the model's own clip; the Oni-Bound swings its
        // kanabo two-handed.
        assert_eq!(
            weapon("Katana Samurai", Action::Walk),
            Some((Act::Walk, Weapon::Any))
        );
        assert_eq!(
            weapon("Oni-Bound", Action::Attack),
            Some((Act::Attack, Weapon::AxeMace))
        );
        let parry = clips.by_model[by("Oni-Bound")].parry.unwrap();
        assert_eq!((parry.act, parry.weapon), (Act::Parry, Weapon::AxeMace));
    }

    #[test]
    fn a_kill_is_picked_for_the_victim_and_the_killers_weapon() {
        let models = load().unwrap();
        let mut clips = Clips::new(&models);
        let any = clips.clip(0, Action::Attack).unwrap();
        // Kill `id` is the one whose killer's half starts at row 10 * (id + 1).
        clips.pairs = (1..=4)
            .map(|n| KillPair {
                kill: MoveClip {
                    first_row: 10 * n,
                    ..any
                },
                killed: any,
                reach: 1.0,
                aside: 0.0,
                contact: 0.3,
            })
            .collect();
        let kill = |victim, fit, row: u32| KillFor {
            victim,
            fit,
            id: (row / 10 - 1) as u16,
        };
        // Model 0 has kills on models 1 and 0 (which of them meet, by
        // skeleton and size, is settled as they are made).
        clips.kills = vec![vec![
            kill(1, 1, 10),
            kill(1, 2, 20),
            kill(1, 2, 30),
            kill(0, 2, 40),
        ]];
        let row = |victim, seed| clips.kill_pair(0, victim, seed).map(|p| p.kill.first_row);
        // The kills made for the weapon beat one made for any; the seed picks.
        assert_eq!(row(1, 0), Some(20));
        assert_eq!(row(1, 1), Some(30));
        assert_eq!(row(0, 5), Some(40));
        // No kill on a victim it has none for, nor by a model without.
        assert_eq!(row(2, 0), None);
        assert_eq!(clips.kill_pair(1, 0, 0), None);
        assert_eq!(clips.kill_pair(99, 0, 0), None);
    }

    #[test]
    fn ember_men_strike_down_at_the_fallen_with_their_own_weapon() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name| models.by_name(name).unwrap();
        let fin = |name, seed| clips.finisher(by(name), seed);
        // Two katana finishers, a stab and a chop, picked by the seed.
        let rows: std::collections::BTreeSet<u32> = (0..6)
            .map(|seed| fin("Katana Samurai", seed).unwrap().strike.first_row)
            .collect();
        assert_eq!(rows.len(), 2);
        let katana = fin("The Ronin", 0).unwrap();
        assert_eq!(
            (katana.strike.act, katana.strike.weapon),
            (Act::Finish, Weapon::TwoHanded)
        );
        // The puppets time and place a man's finishers by his first: they
        // share a length and a reach, and none is drawn aside, which the
        // puppets leave out.
        for m in 0..models.models.len() {
            let lengths: Vec<(f32, f32)> = (0..4)
                .filter_map(|seed| clips.finisher(m, seed))
                .inspect(|f| assert!(f.aside.abs() < 0.05, "model {m}: {f:?}"))
                .map(|f| (f.strike.seconds(), f.reach))
                .collect();
            assert!(
                lengths.windows(2).all(|w| w[0] == w[1]),
                "model {m}: {lengths:?}"
            );
        }
        // And the fight draws them.
        let at = |seed| {
            clips
                .fight(by("Katana Samurai"), Move::Finish { at: 0.5, seed }, 0.0, 0)
                .unwrap()
                .0
        };
        assert_eq!(
            at(0).rows,
            fin("Katana Samurai", 0).unwrap().strike.at(0.5).rows
        );
        let spear = fin("Yari Ashigaru", 0).unwrap();
        assert_eq!(spear.strike.weapon, Weapon::Spear);
        // A man's length or so away for a katana, much further for a yari,
        // in tiles.
        assert!((0.4..0.7).contains(&katana.reach), "{}", katana.reach);
        assert!(spear.reach > 2.0 * katana.reach, "{}", spear.reach);
        // The Oni-Bound pounds his kanabo down from about a man's length,
        // being half as big again; none are made for the other factions yet.
        let oni = fin("Oni-Bound", 0).unwrap();
        assert_eq!(oni.strike.weapon, Weapon::AxeMace);
        assert!((0.6..1.2).contains(&oni.reach), "{}", oni.reach);
        assert_eq!(fin("Bone Pikes", 0), None);
    }

    #[test]
    fn choir_and_concord_men_kill_with_their_own_weapons() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name| models.by_name(name).unwrap();
        // Each foe's kill, made on its own rig, meets an Ember man and any
        // other man on foot, and a pike reaches further than a mace.
        let mut reach = Vec::new();
        for killer in [
            "Bone Pikes",
            "Grubfolk Militia",
            "Gravewardens",
            "Shardlings",
        ] {
            for victim in ["Yari Ashigaru", "Katana Samurai", "Tuner", "Bone Pikes"] {
                let p = clips
                    .kill_pair(by(killer), by(victim), 0)
                    .unwrap_or_else(|| panic!("{killer} on {victim}"));
                assert_eq!(p.kill.frames, p.killed.frames);
                assert!(
                    p.contact > 0.1 && p.contact < 0.4,
                    "{killer}: {}",
                    p.contact
                );
            }
            reach.push(
                clips
                    .kill_pair(by(killer), by("Yari Ashigaru"), 0)
                    .unwrap()
                    .reach,
            );
        }
        assert!(reach[0] > reach[1] && reach[1] > reach[2], "{reach:?}");
        // The showroom shows a foe's own kill.
        let half = clips.kill_half(by("Bone Pikes")).unwrap();
        assert_eq!(half.act, Act::Kill);
    }

    #[test]
    fn katana_and_spear_men_have_matched_kills_on_any_man() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name| models.by_name(name).unwrap();
        let kill = |killer, victim| clips.kill_pair(by(killer), by(victim), 0);
        for (killer, weapon) in [
            ("Katana Samurai", Weapon::TwoHanded),
            ("The Ronin", Weapon::TwoHanded),
            ("Yari Ashigaru", Weapon::Spear),
        ] {
            for victim in ["Yari Ashigaru", "Katana Samurai", "The Ronin"] {
                let p = kill(killer, victim).unwrap_or_else(|| panic!("{killer} on {victim}"));
                assert_eq!((p.kill.act, p.kill.weapon), (Act::Kill, weapon));
                assert_eq!(p.killed.act, Act::Killed);
                assert_eq!(p.kill.frames, p.killed.frames);
                assert!(
                    p.contact > 0.1 && p.contact < 0.4,
                    "{killer}: {}",
                    p.contact
                );
                // A man's length apart for a katana, a spear's for a spear,
                // feet to feet.
                let feet = |name| clips.body[by(name)].unwrap().feet;
                let apart = p.reach - feet(killer) - feet(victim);
                assert!((0.8..2.5).contains(&apart), "{killer}: {apart}");
            }
        }
        // The victims' halves were given to every Choir and Concord man on
        // foot, on rigs of their own that share the men's joints.
        for victim in [
            "The Onmyoji",
            "Yumi Ashigaru",
            "Tuner",
            "Shardlings",
            "Prism Lancers",
            "Conductor",
            "The Maestro",
            "The Refractor",
            "The Hollow Bell",
            "Ledger Clerk",
            "Bone Pikes",
            "Crossbow Auditors",
            "Gravewardens",
            "Lantern Wraiths",
            "The Insolvent",
            "Bound Dead",
            "Grubfolk Militia",
            "The Magnate",
            "The Undertaker",
            "The Usurer",
        ] {
            for killer in ["Katana Samurai", "Yari Ashigaru"] {
                let p = kill(killer, victim).unwrap_or_else(|| panic!("{killer} on {victim}"));
                assert_eq!(p.kill.frames, p.killed.frames);
            }
        }
        // The five katana kills all come up as the seed varies.
        let rows: std::collections::BTreeSet<u32> = (0..5)
            .map(|seed| clips.kill_pair(by("Katana Samurai"), by("Yari Ashigaru"), seed))
            .map(|p| p.unwrap().kill.first_row)
            .collect();
        assert_eq!(rows.len(), 5);
        // The Oni-Bound, on the men's rig but half as big again, kills a man
        // with its kanabo (made on a man two thirds its size), and is too
        // big for a kill made for two men.
        let oni = kill("Oni-Bound", "Yari Ashigaru").unwrap();
        assert_eq!(
            (oni.kill.act, oni.kill.weapon),
            (Act::Kill, Weapon::AxeMace)
        );
        assert!(kill("Oni-Bound", "Tuner").is_some());
        assert_eq!(kill("Katana Samurai", "Oni-Bound"), None);
        assert_eq!(kill("Oni-Bound", "Oni-Bound"), None);
    }

    #[test]
    fn unit_types_get_their_matched_kills_by_index() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name| models.by_name(name);
        // Unit types 0 to 4: a katana man, a spearman, an Oni-Bound, a
        // type with no model and a Bone Pike.
        let units = [
            by("Katana Samurai"),
            by("Yari Ashigaru"),
            by("Oni-Bound"),
            None,
            by("Bone Pikes"),
        ];
        let kills = clips.kills_of(&units);
        // All five katana kills are there to pick, under their indices.
        let rows: std::collections::BTreeSet<u32> = (0..40)
            .filter_map(|n| kills.pick(0, 1, n as f32 / 40.0))
            .map(|(k, _)| clips.pairs[usize::from(k)].kill.first_row)
            .collect();
        assert_eq!(rows.len(), 5, "{rows:?}");
        let seeded = |seed| clips.kill_pair(units[0].unwrap(), units[1].unwrap(), seed);
        assert!((0..5).all(|seed| rows.contains(&seeded(seed).unwrap().kill.first_row)));
        assert!(kills.pick(1, 0, 0.5).is_some());
        assert!(kills.pick(1, 1, 0.5).is_some());
        // The Oni-Bound kills a man with its kanabo.
        assert!(kills.pick(2, 1, 0.5).is_some());
        // None on the Oni-Bound, or by or on a type without a model.
        for (k, v) in [(0, 2), (3, 1), (0, 3)] {
            assert_eq!(kills.pick(k, v, 0.5), None, "{k} on {v}");
        }
        // Katana, spear and kanabo men finish a man on the ground from their
        // own finishers' reach; a Bone Pike has none and bends to strike.
        let reach = |u: usize| clips.finisher(units[u].unwrap(), 0).unwrap().reach;
        assert_eq!(kills.finish_gap(0), reach(0));
        assert_eq!(kills.finish_gap(1), reach(1));
        assert_eq!(kills.finish_gap(2), reach(2));
        assert!(kills.finish_gap(1) > kills.finish_gap(0));
        // His bent swing keeps his stand-off: he is drawn forward onto his
        // feet, a pike having baked him behind his position.
        assert!(kills.stand_off(4) > 0.3);
        assert_eq!(
            kills.finish_gap(4),
            crate::puppets::FINISH_GAP + kills.stand_off(4)
        );
    }

    #[test]
    fn every_model_can_stand_walk_and_fight() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        for (m, r) in models.models.iter().enumerate() {
            if never_drawn_alone(r.name()) {
                continue;
            }
            for a in ACTIONS {
                assert!(clips.pose(m, a, 1.3).is_some(), "{} {a:?}", r.name());
            }
        }
    }

    #[test]
    fn the_bodies_on_rigs_of_their_own_reel_three_ways() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        for name in [
            "Chitin Guard",
            "Broodmother Bulk",
            "Colossus Maw",
            "The Devourer",
            "The Whisperer",
            "Gnawer",
            "Skitterlings",
            "Reclaimer",
            "Spitters",
            "Burrowers",
            "Mantid Reapers",
            "Shellbacks",
            "Drone-Moths",
            "Spawnlings",
            "The Queen-in-Waiting",
            "Mounted Samurai",
            "The Daimyo",
            "Yabusame Riders",
            "Glass Striders",
            "Debt Collectors",
            "Harmonic Walkers",
        ] {
            let m = models.by_name(name).unwrap();
            let own = &clips.by_model[m];
            // His own hit and the two reels made for his rig.
            assert_eq!(own.staggers.len(), 3, "{name}");
            let reel = |look| {
                clips
                    .fight(m, Move::Stagger(0.5), 0.0, look)
                    .unwrap()
                    .0
                    .rows[0]
            };
            // Each of the three comes up by the man's look.
            let reels: std::collections::BTreeSet<_> = (0..=255).map(reel).collect();
            assert_eq!(reels.len(), 3, "{name}");
        }
    }

    #[test]
    fn the_brood_and_the_riders_kill_men_their_own_ways() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name| models.by_name(name).unwrap();
        let kill = |killer, victim| clips.kill_pair(by(killer), by(victim), 0);
        let feet = |name| clips.body[by(name)].unwrap().feet;
        // Each kill, made on the killer's own rig, meets an Ember man and
        // any other man on foot: a Brood insect's though it is drawn half as
        // big again, as it was made on a man two thirds its size.
        let mut apart = Vec::new();
        for killer in [
            "Chitin Guard",
            "Gnawer",
            "Mantid Reapers",
            "Mounted Samurai",
            "The Daimyo",
            "Glass Striders",
        ] {
            for victim in ["Katana Samurai", "The Ronin", "Tuner", "Grubfolk Militia"] {
                let p = kill(killer, victim).unwrap_or_else(|| panic!("{killer} on {victim}"));
                assert_eq!((p.kill.act, p.killed.act), (Act::Kill, Act::Killed));
                assert_eq!(p.kill.frames, p.killed.frames);
                assert!(
                    p.contact > 0.1 && p.contact < 0.4,
                    "{killer}: {}",
                    p.contact
                );
            }
            apart.push(
                kill(killer, "Katana Samurai").unwrap().reach
                    - feet(killer)
                    - feet("Katana Samurai"),
            );
        }
        // An insect or a mounted katana strikes from about a man's length
        // (the horse's head and neck are long), a lance from further, feet
        // to feet.
        for a in &apart[..5] {
            assert!((0.6..1.2).contains(a), "{apart:?}");
        }
        assert!(apart[5] > 1.2 * apart[3], "{apart:?}");
        // A man is no insect, and the Oni-Bound, on the men's rig but half as
        // big again, is too big for a kill made for a man.
        assert_eq!(kill("Katana Samurai", "Chitin Guard"), None);
        assert_eq!(kill("Chitin Guard", "Gnawer"), None);
        assert_eq!(kill("Chitin Guard", "Oni-Bound"), None);
        // The insects meet a yari man too, and now that a spearman is drawn
        // on his feet the mounted cut meets him as well.
        assert!(kill("Chitin Guard", "Yari Ashigaru").is_some());
        assert!(kill("Mounted Samurai", "Bone Pikes").is_some());
        assert!(clips.pairs.iter().all(|p| p.reach > 0.0));
    }

    #[test]
    fn sword_and_shield_men_and_pikes_kill_men_their_ways() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name| models.by_name(name).unwrap();
        // The Gravewardens keep their own mace kill beside the shield set's
        // two and the Bone Pikes their thrust beside the lift, on a man of
        // any faction, made for what they hold; a blow lands well before the
        // man is down.
        for (killer, weapon, n) in [
            ("Gravewardens", Weapon::SwordShield, 3),
            ("Bone Pikes", Weapon::Polearm, 2),
        ] {
            for victim in ["Katana Samurai", "Tuner", "Grubfolk Militia", "Bone Pikes"] {
                let kills = clips.best_kills(by(killer), by(victim)).count();
                assert_eq!(kills, n, "{killer} on {victim}");
                for seed in 0..n as u32 {
                    let p = clips.kill_pair(by(killer), by(victim), seed).unwrap();
                    assert_eq!((p.kill.weapon, p.kill.frames), (weapon, p.killed.frames));
                    assert!((0.2..0.5).contains(&p.contact), "{killer}: {}", p.contact);
                }
            }
        }
    }

    #[test]
    fn walkers_debt_collectors_and_the_big_brood_kill_men() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name| models.by_name(name).unwrap();
        // Each made on its own rig at the man's size it draws beside: a
        // Walker's fork, a Debt Collector's lance from the saddle, the
        // Maw's bite and the Bulk's forelegs, on a man of any faction, the
        // blow landing well before he is down.
        for killer in [
            "Harmonic Walkers",
            "Debt Collectors",
            "Colossus Maw",
            "Broodmother Bulk",
        ] {
            // The small men on the farmers' rig too.
            for victim in [
                "Katana Samurai",
                "Tuner",
                "Grubfolk Militia",
                "Bone Pikes",
                "Hands",
                "The Ronin",
                "Spectral Samurai",
            ] {
                let p = clips
                    .kill_pair(by(killer), by(victim), 0)
                    .unwrap_or_else(|| panic!("{killer} on {victim}"));
                assert_eq!((p.kill.act, p.killed.act), (Act::Kill, Act::Killed));
                assert_eq!(p.kill.frames, p.killed.frames);
                assert!((0.2..0.5).contains(&p.contact), "{killer}: {}", p.contact);
                assert!(p.reach > 0.0, "{killer}: {}", p.reach);
            }
        }
        // Not on one another: an insect is no man.
        assert_eq!(
            clips.kill_pair(by("Colossus Maw"), by("Chitin Guard"), 0),
            None
        );
    }

    #[test]
    fn riders_and_heroes_kill_men_and_riders_die_in_the_saddle() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name: &str| models.by_name(name).unwrap();
        let kills = |killer: &str, victim: &str, n: usize| {
            let (k, v) = (by(killer), by(victim));
            let own = clips.best_kills(k, v).count();
            assert!(own >= n, "{killer} on {victim}: {own}");
            for seed in 0..own as u32 {
                let p = clips.kill_pair(k, v, seed).unwrap();
                assert_eq!((p.kill.act, p.killed.act), (Act::Kill, Act::Killed));
                assert_eq!(p.kill.frames, p.killed.frames);
                assert!((0.1..0.5).contains(&p.contact), "{killer}: {}", p.contact);
            }
        };
        let riders = [
            "Mounted Samurai",
            "The Daimyo",
            "Yabusame Riders",
            "Glass Striders",
            "Debt Collectors",
        ];
        // A rider has two or more ways to kill a man on foot and one to
        // knock another rider down, and falls to swords and spears.
        for rider in riders {
            for man in [
                "Katana Samurai",
                "Yumi Ashigaru",
                "Tuner",
                "Grubfolk Militia",
            ] {
                kills(rider, man, 2);
            }
            for other in riders {
                kills(rider, other, 1);
            }
            for man in [
                "Katana Samurai",
                "Yari Ashigaru",
                "The Ronin",
                "Bone Pikes",
                "Grubfolk Militia",
            ] {
                kills(man, rider, 1);
            }
        }
        // Every hero has a kill of his own.
        for hero in crate::data::load()
            .conquest_units
            .iter()
            .filter(|u| u.hero())
        {
            for man in [
                "Katana Samurai",
                "Tuner",
                "Bone Pikes",
                "Grubfolk Militia",
                "The Usurer",
            ] {
                kills(hero.name(), man, 1);
            }
        }
    }

    #[test]
    fn a_soldier_varies_his_blows_and_his_regiment_its_staggers() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name| models.by_name(name).unwrap();
        let m = by("Katana Samurai");
        let own = &clips.by_model[m];
        // Nine blows made for the katana, and from one to the next he
        // plays another, whatever his look; a killing blow is his first.
        assert_eq!(own.swings.len(), 9);
        assert!(own.swings.iter().all(|c| c.weapon == Weapon::TwoHanded));
        let swing = |blow, look| {
            clips
                .fight(m, Move::Swing { at: 0.0, blow }, 0.0, look)
                .unwrap()
                .0
                .rows[0]
        };
        let first = own.swings[0].first_row as u16;
        for look in [0, 7, 255] {
            for blow in 0..6 {
                assert_ne!(swing(Some(blow), look), swing(Some(blow + 1), look));
            }
            assert_eq!(swing(None, look), first);
        }
        // A stagger and two hits made for the katana: the men of a regiment
        // stagger their own ways.
        assert_eq!(own.staggers.len(), 3);
        assert!(own.staggers.iter().all(|c| c.weapon == Weapon::TwoHanded));
        let reel = |look| {
            clips
                .fight(m, Move::Stagger(0.5), 0.0, look)
                .unwrap()
                .0
                .rows
        };
        let reels: std::collections::HashSet<_> = (0..=255).map(reel).collect();
        assert_eq!(reels.len(), 3);
        // A man knocked down lies as he would lie dead.
        for look in 0..=255 {
            let down = clips.fight(m, Move::Down(0.5), 0.0, look).unwrap().0;
            let dead = clips.death(m, 100.0, None, look).unwrap().0;
            assert_eq!(down.rows, dead.rows, "{look}");
        }
        // A yari man reels his spear's two ways.
        let spear = &clips.by_model[by("Yari Ashigaru")].staggers;
        assert_eq!(spear.len(), 2);
        assert!(spear.iter().all(|c| c.weapon == Weapon::Spear));
        // So do the Gravewardens and the Bone Pikes, with six blows and
        // five, made for what they hold.
        for (name, weapon, blows) in [
            ("Gravewardens", Weapon::SwordShield, 6),
            ("Bone Pikes", Weapon::Polearm, 5),
        ] {
            let own = &clips.by_model[by(name)];
            assert_eq!((own.swings.len(), own.staggers.len()), (blows, 2), "{name}");
            let made_for = |c: &MoveClip| c.weapon == weapon;
            assert!(
                own.swings.iter().chain(&own.staggers).all(made_for),
                "{name}"
            );
        }
        // Every other man of the rig reels his own hit and the library's
        // two, the other factions' too, but not the Lantern Wraiths or the
        // Hollow Bell, who float.
        for name in ["The Ronin", "Grubfolk Militia", "Tuner", "The Onmyoji"] {
            assert_eq!(clips.by_model[by(name)].staggers.len(), 3, "{name}");
        }
        for name in ["Lantern Wraiths", "The Hollow Bell"] {
            assert_eq!(clips.by_model[by(name)].staggers.len(), 1, "{name}");
        }
    }

    #[test]
    fn kills_and_finishers_allow_for_where_the_feet_are_drawn() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name| models.by_name(name).unwrap();
        let feet = |name| clips.body[by(name)].unwrap().feet;
        // A yari held forward bakes the man behind his position, and he is
        // drawn moved forward onto his feet; a beast whose skeleton sits off
        // its legs keeps where the bake put it.
        let shift = |name| clips.body[by(name)].unwrap().shift;
        assert!(shift("Yari Ashigaru") > 0.5 && shift("Bone Pikes") > 0.5);
        assert!(feet("Yari Ashigaru").abs() < 1e-6 && feet("Katana Samurai").abs() < 1e-6);
        assert!(shift("Colossus Maw") == 0.0 && feet("Colossus Maw") > 1.0);
        let reach = |k, v| clips.kill_pair(by(k), by(v), 0).unwrap().reach;
        let gap =
            reach("Yari Ashigaru", "Katana Samurai") - reach("Yari Ashigaru", "Yari Ashigaru");
        let want = feet("Katana Samurai") - feet("Yari Ashigaru");
        assert!((gap - want).abs() < 1e-4, "{gap} {want}");
        // A staff held to one side draws its man aside too; the victim's
        // left is the killer's right.
        let side = |name| clips.body[by(name)].unwrap().side;
        let p = clips
            .kill_pair(by("Katana Samurai"), by("The Refractor"), 0)
            .unwrap();
        assert!(side("The Refractor") > 0.2);
        assert!((p.aside - side("Katana Samurai") - side("The Refractor")).abs() < 1e-4);
        // The finisher's reach is from the killer's position, and a lying
        // man's chest from his, so the blow lands where it was made to.
        let yari = clips.finisher(by("Yari Ashigaru"), 0).unwrap().reach;
        let size = clips.body[by("Yari Ashigaru")].unwrap().size;
        assert!((yari - (3.38 * size + feet("Yari Ashigaru"))).abs() < 1e-4);
    }

    #[test]
    fn a_lying_mans_chest_is_found_where_he_fell() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let by = |name| models.by_name(name).unwrap();
        // Men on foot of every faction die several ways, each lying where he
        // stood (his chest within a man's length of his feet), and one at
        // least falls straight on his back, the chest behind where the feet
        // stood (about 0.3 tiles for the library's deaths, which keep the
        // hips on the spot, 0.7 for the models' own).
        for name in [
            "Katana Samurai",
            "Yari Ashigaru",
            "Bone Pikes",
            "Grubfolk Militia",
            "Shardlings",
            "Tuner",
        ] {
            let m = by(name);
            let body = clips.body[m].unwrap();
            let lying: Vec<_> = clips.by_model[m]
                .lying
                .iter()
                .map(|c| c.unwrap() - glam::vec2(body.side, body.feet))
                .collect();
            assert!(lying.iter().all(|c| c.length() < 1.0), "{name}: {lying:?}");
            assert!(
                lying
                    .iter()
                    .any(|c| (-0.9..-0.2).contains(&c.y) && c.x.abs() < 0.05),
                "{name}: {lying:?}"
            );
        }
        // Standing, the chest is over the feet.
        let m = by("Yari Ashigaru");
        let idle = clips.clip(m, Action::Idle).unwrap();
        let up = chest_at(
            &models.anim,
            m,
            idle.first_row,
            clips.body[m].unwrap().shift,
        )
        .unwrap()
        .y - clips.body[m].unwrap().feet;
        assert!(up.abs() < 0.2, "{up}");
    }

    #[test]
    fn a_heros_head_is_followed_through_his_blows() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let mut heroes = 0;
        for m in 0..models.models.len() {
            let name = models.models[m].name();
            if !crate::person_body::is_hero(name) {
                assert!(clips.heads[m].is_empty(), "{name}");
                continue;
            }
            heroes += 1;
            let idle = clips.pose(m, Action::Idle, 0.0).unwrap();
            assert_eq!(clips.head_from_idle(m, idle, &[]), Vec3::ZERO, "{name}");
            assert!(!clips.heads[m].is_empty(), "{name}");
            for k in &clips.kills[m] {
                let first = clips.pairs[usize::from(k.id)].kill.first_row;
                assert!(clips.heads[m].iter().any(|t| t.first_row == first));
            }
        }
        assert_eq!(heroes, 12);
        // The Undertaker leans well over the man he buries: the pose laid
        // over another by half takes his head half as far.
        let by = |name| models.by_name(name).unwrap();
        let (m, v) = (by("The Undertaker"), by("Katana Samurai"));
        let k = clips.kill_pair(m, v, 0).unwrap();
        let row = (k.kill.first_row..k.kill.first_row + k.kill.frames)
            .map(|r| r as u16)
            .max_by(|&a, &b| {
                let ahead = |r| {
                    let rows = [r, r];
                    clips.head_from_idle(m, Pose { rows, blend: 0.0 }, &[]).z
                };
                ahead(a).total_cmp(&ahead(b))
            })
            .unwrap();
        let bent = Pose {
            rows: [row, row],
            blend: 0.0,
        };
        let gone = clips.head_from_idle(m, bent, &[]);
        assert!(gone.z > 0.15, "{gone}");
        let half = PoseLayer {
            frames: [row, row],
            weight: 128,
            ..Default::default()
        };
        let idle = clips.pose(m, Action::Idle, 0.0).unwrap();
        let part = clips.head_from_idle(m, idle, &[half]);
        assert!((part - gone * 0.5).length() < 0.01, "{part} {gone}");
        // Laid on his upper body alone, it leaves his hips where they were.
        let upper = PoseLayer {
            weight: 255,
            mask: Mask::Upper as u8,
            ..half
        };
        let hips = |row| joint_at(&models.anim, m, Role::Hips, u32::from(row)).unwrap();
        let above = clips.head_from_idle(m, idle, &[upper]);
        let moved = hips(row) - hips(idle.rows[0]);
        assert!(moved.length() > 0.02, "{moved}");
        assert!((above - (gone - moved)).length() < 0.01, "{above} {gone}");
    }

    #[test]
    fn duel_moves_play_their_clips() {
        let models = load().unwrap();
        let clips = Clips::new(&models);
        let m = models.by_name("Grubfolk Militia").unwrap();
        let clip = |k| *models.clip(m, k).unwrap();
        // His death by his look (his own or the library's).
        let die = clips.die(m, 0).unwrap();
        let (duck, hit) = (clip(ClipKind::Block), clip(ClipKind::Hit));
        let rows = |f: Move| clips.fight(m, f, 0.0, 0).unwrap();
        // A knockdown falls, lies on the death clip's last frame, and gets
        // up again; it never lays the model flat when it has a death clip.
        let (start, flat) = rows(Move::Down(0.0));
        assert_eq!((start.rows[0], flat), (die.first_row as u16, false));
        let lying = (die.first_row + die.frames - 1) as u16;
        assert_eq!(rows(Move::Down(0.5)).0.rows, [lying; 2]);
        assert_eq!(rows(Move::Down(1.0)).0.rows[0], die.first_row as u16);
        // A block ducks and comes back up; a stagger plays the hit clip.
        assert_eq!(rows(Move::Block(0.0)).0.rows[0], duck.first_row as u16);
        let low = u32::from(rows(Move::Block(0.5)).0.rows[0]);
        assert!(low > duck.first_row && low < duck.first_row + duck.frames / 2);
        assert_eq!(
            rows(Move::Stagger(1.0)).0.rows,
            [(hit.first_row + hit.frames - 1) as u16; 2]
        );

        // A model without a death clip lies flat while knocked down (every
        // model has one now, so take the Skitterlings' away).
        let bug = models.by_name("Skitterlings").unwrap();
        let mut clips = Clips::new(&models);
        clips.by_model[bug].dies.clear();
        assert!(clips.fight(bug, Move::Down(0.5), 0.0, 0).unwrap().1);
        assert!(!clips.fight(bug, Move::Down(0.05), 0.0, 0).unwrap().1);
    }

    #[test]
    fn loops_wrap_and_deaths_hold() {
        let clip = MoveClip {
            first_row: 10,
            frames: 4,
            fps: 10.0,
            loops: true,
            additive: false,
            mask: gc_assets::anim::Mask::All,
            act: Act::Walk,
            weapon: gc_assets::anim::Weapon::Any,
            side: gc_assets::anim::Side::Any,
        };
        let p = clip.looping(0.35);
        assert_eq!(p.rows, [13, 10]);
        assert!((p.blend - 0.5).abs() < 1e-4);
        assert_eq!(clip.looping(0.4).rows, [10, 11]);
        assert_eq!(clip.looping(-0.05).rows, [13, 10]);

        let models = load().unwrap();
        let clips = Clips::new(&models);
        let m = (0..models.models.len())
            .find(|&m| models.clip(m, ClipKind::Die).is_some())
            .unwrap();
        let die = clips.die(m, 0).unwrap();
        let (end, flat) = clips.death(m, 100.0, None, 0).unwrap();
        assert_eq!(end.rows, [(die.first_row + die.frames - 1) as u16; 2]);
        assert!(!flat);
    }
}
