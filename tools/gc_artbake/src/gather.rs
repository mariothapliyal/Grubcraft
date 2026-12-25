//! A glTF's skeleton as the baker binds it, and its triangles gathered into
//! one mesh in the model's space.

use std::collections::HashMap;

use gc_assets::detail::DetailTag;
use gc_assets::model::MAX_BONES;
use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::{Image, Skeleton, Source, Vert, detail_tag, rigid_skin, top_weights};

/// A model's bones: its skin's joints and how the mesh is bound to them.
///
/// Exporters may bind a mesh in a different pose from the skeleton's rest
/// pose (a T-pose bind under an A-pose rest). Skinned vertices are kept in
/// the bind pose, seen from the first joint, and each bone's matrices carry
/// its own bind-to-rest difference relative to that, so the shader's
/// weighted blend is exact skinning.
pub(crate) struct Bones {
    /// A model without a skin (a building) never moves: it has no joints, and
    /// every part hangs from the one still bone.
    pub skinned: bool,
    /// The joints' nodes, in skin order.
    pub joints: Vec<usize>,
    /// Every node's place in the rest pose.
    pub rest_globals: Vec<Mat4>,
    bind_space: Mat4,
    /// Per bone, its bind-to-rest difference (the identity when bind and rest
    /// agree, and for the still bone, which comes last).
    pub bind_fix: Vec<Mat4>,
}

impl Bones {
    pub fn new(src: &Source, skel: &Skeleton) -> Result<Bones, String> {
        let get = |b: gltf::Buffer<'_>| src.buffers.get(b.index()).map(Vec::as_slice);
        let rest_globals = skel.globals(&skel.rest);
        let skin = src.doc.skins().next();
        let joints: Vec<usize> = skin
            .iter()
            .flat_map(|s| s.joints().map(|j| j.index()))
            .collect();
        if joints.len() > MAX_BONES as usize {
            return Err(format!("{} bones, more than {MAX_BONES}", joints.len()));
        }
        let inverse_bind: Vec<Mat4> = match skin
            .as_ref()
            .and_then(|s| s.reader(get).read_inverse_bind_matrices())
        {
            Some(r) => r.map(|m| Mat4::from_cols_array_2d(&m)).collect(),
            None => vec![Mat4::IDENTITY; joints.len()],
        };
        let bind_to_rest: Vec<Mat4> = (0..joints.len())
            .map(|b| rest_globals[joints[b]] * inverse_bind[b])
            .collect();
        let bind_space = bind_to_rest.first().copied().unwrap_or(Mat4::IDENTITY);
        let bind_fix = bind_to_rest
            .iter()
            .map(|m| *m * bind_space.inverse())
            .chain([Mat4::IDENTITY])
            .collect();
        Ok(Bones {
            skinned: skin.is_some(),
            joints,
            rest_globals,
            bind_space,
            bind_fix,
        })
    }

    /// Where a stored vertex stands in the rest pose.
    pub fn at_rest(&self, v: &Vert) -> Vec3 {
        v.bones.iter().fold(Vec3::ZERO, |p, &(b, w)| {
            p + self.bind_fix[b as usize].transform_point3(v.pos) * w
        })
    }
}

/// What a glTF's vertex colours (`COLOR_0`) mean.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Colours {
    /// Nothing the baker reads.
    Unread,
    /// The surface classes ([`detail_tag`]).
    Classes,
    /// Baked shade and sway ([`gc_assets::material::SHADED`]).
    Shade,
}

/// Two rigs' rest and bind matrices this close, entry by entry, are the same.
pub(crate) const SAME: f32 = 1e-3;

/// A smaller level's own glTF gathered onto the full level's bones, whose
/// joints it must have, by name, in the same rest pose and bound alike.
pub(crate) fn gather_level(
    src: &Source,
    full: (&Skeleton, &Bones),
    albedo: Option<&Image>,
    colours: Colours,
) -> Result<(Vec<Vert>, Vec<u32>), String> {
    let (full_skel, full) = full;
    let skel = Skeleton::new(&src.doc);
    let mut bones = Bones::new(src, &skel)?;
    if bones.skinned != full.skinned {
        return Err("one of it and lod0 has a skin and the other has none".into());
    }
    // Each of its joints to the full level's bone of that name.
    let mut onto = Vec::with_capacity(bones.joints.len() + 1);
    for (b, &node) in bones.joints.iter().enumerate() {
        let name = &skel.names[node];
        let Some(k) = (full.joints.iter()).position(|&n| full_skel.names[n] == *name) else {
            return Err(format!("joint {name:?} is not in lod0"));
        };
        let rest = (bones.rest_globals[node], full.rest_globals[full.joints[k]]);
        let bind = (
            bones.bind_fix[b] * bones.bind_space,
            full.bind_fix[k] * full.bind_space,
        );
        for ((mine, theirs), what) in [(rest, "rests"), (bind, "is bound")] {
            if !mine.abs_diff_eq(theirs, SAME) {
                return Err(format!("joint {name:?} {what} otherwise than in lod0"));
            }
        }
        onto.push(k as u8);
    }
    onto.push(full.joints.len() as u8);
    bones.bind_space = full.bind_space;
    bones.bind_fix = (onto.iter())
        .map(|&k| full.bind_fix[usize::from(k)])
        .collect();
    let (mut verts, indices) = gather(src, &skel, &bones, albedo, colours)?;
    for v in &mut verts {
        for (b, w) in &mut v.bones {
            if *w > 0.0 {
                *b = onto[usize::from(*b)];
            }
        }
    }
    Ok((verts, indices))
}

/// Every triangle of `src`, with the bones its corners follow: skinned
/// meshes in their bind pose, the rest where they hang in the rest pose.
/// Colours come from `albedo`, or else the source's own texture, unless
/// `colours` says that the vertices hold their shade.
pub(crate) fn gather(
    src: &Source,
    skel: &Skeleton,
    bones: &Bones,
    albedo: Option<&Image>,
    colours: Colours,
) -> Result<(Vec<Vert>, Vec<u32>), String> {
    let get = |b: gltf::Buffer<'_>| src.buffers.get(b.index()).map(Vec::as_slice);
    let joint_of_node: HashMap<usize, usize> = bones
        .joints
        .iter()
        .enumerate()
        .map(|(b, &n)| (n, b))
        .collect();
    // Parts that hang from no bone use one extra bone that never moves.
    let still_bone = bones.joints.len();

    let mut verts: Vec<Vert> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for node in src.doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        if !(src.only.is_empty() || src.only.iter().any(|n| node.name() == Some(n))) {
            continue;
        }
        let skinned = node.skin().is_some();
        // The bone a rigid part hangs from: the nearest ancestor joint.
        let mut holder = None;
        let mut at = Some(node.index());
        while let Some(i) = at {
            if let Some(&b) = joint_of_node.get(&i) {
                holder = Some(b);
                break;
            }
            at = skel.parent[i];
        }
        for prim in mesh.primitives() {
            if prim.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = prim.reader(get);
            let positions: Vec<Vec3> = reader
                .read_positions()
                .ok_or("primitive without positions")?
                .map(Vec3::from)
                .collect();
            let normals: Vec<Vec3> = match reader.read_normals() {
                Some(n) => n.map(Vec3::from).collect(),
                None => vec![Vec3::Y; positions.len()],
            };
            let uvs: Vec<Vec2> = match reader.read_tex_coords(0) {
                Some(t) => t.into_f32().map(Vec2::from).collect(),
                None => vec![Vec2::ZERO; positions.len()],
            };
            let tangents: Option<Vec<Vec4>> =
                reader.read_tangents().map(|t| t.map(Vec4::from).collect());
            let color_0: Option<Vec<[f32; 4]>> = (colours != Colours::Unread)
                .then(|| reader.read_colors(0))
                .flatten()
                .map(|c| c.into_rgba_f32().collect());
            if colours == Colours::Shade && color_0.is_none() {
                return Err("shaded, but a mesh has no COLOR_0".into());
            }
            // Every vertex's (joint, weight) pairs, from both sets of four an
            // exporter may write.
            let mut influences: Vec<Vec<(u16, f32)>> = Vec::new();
            for set in 0..2 {
                let (Some(j), Some(w)) = (reader.read_joints(set), reader.read_weights(set)) else {
                    break;
                };
                influences.resize(positions.len(), Vec::new());
                for (k, (j, w)) in j.into_u16().zip(w.into_f32()).enumerate() {
                    influences[k].extend(j.into_iter().zip(w));
                }
            }
            let joints = bones.joints.len();
            // A joint without weight is padding, unless there is nothing else.
            let stray = (influences.iter()).find_map(|inf| {
                let idle = inf.iter().all(|&(_, w)| w <= 0.0);
                (inf.iter()).find(|&&(j, w)| usize::from(j) >= joints && (idle || w > 0.0))
            });
            if let Some((j, _)) = stray.filter(|_| skinned) {
                return Err(format!("a vertex follows joint {j} of a skin of {joints}"));
            }
            let material = prim.material();
            let pbr = material.pbr_metallic_roughness();
            let factor = Vec4::from(pbr.base_color_factor());
            let texture = albedo.or_else(|| {
                pbr.base_color_texture()
                    .and_then(|t| src.images.get(t.texture().source().index()))
                    .and_then(|i| i.as_ref())
            });

            let base = verts.len() as u32;
            let mut mirrored = false;
            for k in 0..positions.len() {
                let (follows, to_model) = match influences.get(k) {
                    Some(inf) if skinned => (top_weights(inf), bones.bind_space),
                    _ => {
                        let bone = holder.unwrap_or(still_bone);
                        let to_model =
                            bones.bind_fix[bone].inverse() * bones.rest_globals[node.index()];
                        (rigid_skin(bone as u8), to_model)
                    }
                };
                mirrored = to_model.determinant() < 0.0;
                let tangent = tangents.as_ref().map_or(Vec4::ZERO, |t| {
                    let dir = to_model
                        .transform_vector3(t[k].truncate())
                        .normalize_or_zero();
                    // A mirroring transform flips the bitangent too.
                    let mirrored = to_model.determinant() < 0.0;
                    dir.extend(if (t[k].w < 0.0) != mirrored {
                        -1.0
                    } else {
                        1.0
                    })
                });
                let shade = (color_0.as_ref())
                    .filter(|_| colours == Colours::Shade)
                    .map(|c| Vec4::from(c[k]) * 255.0);
                let mut color = Vec3::splat(255.0) * factor.truncate();
                if let Some(img) = texture {
                    let c = img.sample(uvs[k]);
                    color *= Vec3::new(f32::from(c[0]), f32::from(c[1]), f32::from(c[2])) / 255.0;
                }
                if let Some(shade) = shade {
                    color = shade.truncate();
                }
                verts.push(Vert {
                    pos: to_model.transform_point3(positions[k]),
                    normal: to_model.transform_vector3(normals[k]).normalize_or(Vec3::Y),
                    tangent,
                    uv: uvs[k],
                    color: color.round().to_array().map(|c| c.clamp(0.0, 255.0) as u8),
                    detail: (color_0.as_ref())
                        .filter(|_| colours == Colours::Classes)
                        .map_or(DetailTag::default(), |c| detail_tag(c[k])),
                    sway: shade.map(|s| s.w.round().clamp(0.0, 255.0) as u8),
                    bones: follows,
                });
            }
            let first = indices.len();
            match reader.read_indices() {
                Some(i) => indices.extend(i.into_u32().map(|i| base + i)),
                None => indices.extend(base..verts.len() as u32),
            }
            if let Some(i) = (indices[first..].iter()).find(|&&i| i as usize >= verts.len()) {
                return Err(format!(
                    "a triangle's corner {} is past the mesh's {} vertices",
                    i - base,
                    positions.len()
                ));
            }
            if mirrored {
                // Keep the outside counter-clockwise, as back-face culling expects.
                for tri in indices[first..].as_chunks_mut::<3>().0 {
                    tri.swap(1, 2);
                }
            }
        }
    }
    if indices.is_empty() {
        return Err("no triangles".into());
    }
    Ok((verts, indices))
}
