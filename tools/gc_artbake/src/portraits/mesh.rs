//! A model as the game draws it standing idle: its vertices posed by the
//! first frame of its idle clip, from its bone rows or its skeleton.

use gc_assets::anim::{JointPose, ROOT};
use gc_assets::model::{
    BONE_TEXELS_PER_ROW, ClipKind, ModelVertex, Models, POSITION_SCALE, f16_value,
};
use glam::{Mat4, Quat, Vec3};

/// A stored joint pose as a matrix, from the joint's space to its parent's.
fn joint_matrix(p: &JointPose) -> Mat4 {
    let lo = |w: u32| f16_value(w as u16);
    let hi = |w: u32| f16_value((w >> 16) as u16);
    let r = Quat::from_xyzw(lo(p[0]), hi(p[0]), lo(p[1]), hi(p[1]));
    let t = Vec3::new(lo(p[2]), hi(p[2]), lo(p[3]));
    Mat4::from_scale_rotation_translation(Vec3::splat(hi(p[3])), r.normalize(), t)
}

/// A matrix stored as its top three rows.
fn from_rows(f: &[f32]) -> Mat4 {
    Mat4::from_cols_array_2d(&[
        [f[0], f[4], f[8], 0.0],
        [f[1], f[5], f[9], 0.0],
        [f[2], f[6], f[10], 0.0],
        [f[3], f[7], f[11], 1.0],
    ])
}

/// The model posed: a matrix per bone, and where its head is if its
/// skeleton names one.
struct Pose {
    bones: Vec<Mat4>,
    head: Option<Vec3>,
    hips: Option<Vec3>,
}

fn pose(models: &Models<'_>, model: usize) -> Pose {
    let record = &models.models[model];
    let clip = models
        .clip(model, ClipKind::Idle)
        .or_else(|| models.clips_of(model).first());
    let mut out = Pose {
        bones: vec![Mat4::IDENTITY; record.bones.max(1) as usize],
        head: None,
        hips: None,
    };
    let Some(clip) = clip else {
        return out;
    };
    let anim = &models.anim;
    let Some(fit) = anim.fit(model) else {
        let row = clip.first_row as usize * BONE_TEXELS_PER_ROW as usize;
        for (b, m) in out.bones.iter_mut().enumerate() {
            let mut f = [0.0; 12];
            for (k, v) in f.iter_mut().enumerate() {
                *v = f16_value(models.bones[row + b * 3 + k / 4][k % 4]);
            }
            *m = from_rows(&f);
        }
        return out;
    };
    let fix = |k: usize| from_rows(&anim.fixes[fit.first_fix as usize + k]);
    let skeleton = &anim.skeletons[fit.skeleton as usize];
    let joints = anim.joints_of(fit.skeleton as usize);
    let base = (skeleton.first_pose + clip.first_row * skeleton.joints) as usize;
    let poses = &anim.frames[base..base + joints.len()];
    let root = fix(0);
    let world: Vec<Mat4> = (0..joints.len())
        .map(|j| {
            let mut m = joint_matrix(&poses[j]);
            let mut at = j;
            // Parents first: walk up to the root.
            while joints[at].parent != ROOT {
                at = usize::from(joints[at].parent);
                m = joint_matrix(&poses[at]) * m;
            }
            root * m
        })
        .collect();
    let role = |r: gc_assets::anim::Role| {
        joints
            .iter()
            .position(|j| j.role == r as u8)
            .map(|j| world[j].transform_point3(Vec3::ZERO))
    };
    out.head = role(gc_assets::anim::Role::Head);
    out.hips = role(gc_assets::anim::Role::Hips);
    for (j, m) in world.iter().enumerate() {
        if j < out.bones.len() {
            out.bones[j] = *m * fix(1 + j);
        }
    }
    out
}

/// A vertex where it is drawn, in the model's space.
#[derive(Clone, Copy)]
pub struct Posed {
    pub pos: Vec3,
    pub normal: Vec3,
}

/// A posed model.
pub struct Mesh<'a> {
    pub vertices: &'a [ModelVertex],
    pub posed: Vec<Posed>,
    pub indices: &'a [u16],
    pub head: Option<Vec3>,
    pub hips: Option<Vec3>,
}

pub fn posed<'a>(models: &Models<'a>, model: usize) -> Mesh<'a> {
    let record = &models.models[model];
    let first = record.first_vertex as usize;
    let vertices = &models.vertices[first..first + record.vertex_count as usize];
    let pose = pose(models, model);
    let posed = vertices
        .iter()
        .map(|v| {
            let p = Vec3::from(v.pos.map(f32::from)) / POSITION_SCALE;
            let n = Vec3::new(
                f32::from(v.normal[0]),
                f32::from(v.normal[1]),
                f32::from(v.normal[2]),
            ) / 127.0;
            let mut pos = Vec3::ZERO;
            let mut normal = Vec3::ZERO;
            for (&b, &w) in v.bones.iter().zip(&v.weights) {
                if w > 0 {
                    let m = pose.bones[usize::from(b)];
                    let w = f32::from(w) / 255.0;
                    pos += m.transform_point3(p) * w;
                    normal += m.transform_vector3(n) * w;
                }
            }
            Posed {
                pos,
                normal: normal.normalize_or(Vec3::Y),
            }
        })
        .collect();
    let [start, count] = record.lods[0];
    Mesh {
        vertices,
        posed,
        indices: &models.indices[start as usize..(start + count) as usize],
        head: pose.head,
        hips: pose.hips,
    }
}
