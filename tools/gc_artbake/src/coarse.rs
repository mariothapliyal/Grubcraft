//! The far meshes (levels of detail 2 and 3) of a soldier: a small mesh
//! welded by position and bones, painted in vertex colours averaged from the
//! textures over each vertex's surroundings, with every long thin part
//! (pike, bow, staff) made again as a four sided prism.
//!
//! A far vertex has no material and is marked coarse
//! ([`ModelVertex::is_coarse`]). Its colour is the albedo outside the team
//! parts (sRGB), its colour alpha the team parts' grey, `team` their share,
//! `uv` roughness and metal in the first and the emitted light (5, 6 and 5
//! bits) in the second, and the tangent's last byte the occlusion.

use std::collections::HashMap;

use gc_assets::model::{COARSE_MARK, ModelVertex, POSITION_SCALE};
use glam::Vec3;

use crate::textures::{Encoding, Layer, TextureConfig, linear_to_srgb, srgb_to_linear};

/// What welds two vertices: position, bones and weights.
type Weld = ([i16; 3], [u8; 4], [u8; 4]);

/// Triangles and vertices a far level may have, and the least diagonal of a
/// thin part's square section, as a share of the model's height (a pixel
/// where the height is that many pixels).
pub(crate) struct Aim {
    pub triangles: usize,
    pub vertices: usize,
    pub thinnest: f32,
}

/// Levels 2 and 3.
pub(crate) const AIMS: [Aim; 2] = [
    Aim {
        triangles: 400,
        vertices: 260,
        thinnest: 1.0 / 28.0,
    },
    Aim {
        triangles: 120,
        vertices: 90,
        thinnest: 1.0 / 18.0,
    },
];

/// A part at least this long and at most this thick, against the model's
/// height, is made again as a prism.
const THIN_LENGTH: f32 = 0.3;
const THIN_RADIUS: f32 = 0.04;
/// Slices along a part that follow its curve.
const STATIONS: usize = 8;

/// The maps a textured model is painted with, in linear values.
pub(crate) struct Maps {
    pub albedo: Layer,
    pub team: Option<Layer>,
    pub orm: Option<Layer>,
    pub emissive: Option<Layer>,
}

impl Maps {
    pub(crate) fn load(
        cfg: &TextureConfig,
        resolve: impl Fn(&str) -> Result<std::path::PathBuf, String>,
    ) -> Result<Maps, String> {
        let map = |src: &str, enc| crate::textures::load_layer(&resolve(src)?, enc);
        let opt = |src: &Option<String>, enc| src.as_deref().map(|s| map(s, enc)).transpose();
        Ok(Maps {
            albedo: map(&cfg.albedo, Encoding::Srgb)?,
            team: opt(&cfg.team, Encoding::Linear)?,
            orm: opt(&cfg.orm, Encoding::Linear)?,
            emissive: opt(&cfg.emissive, Encoding::Srgb)?,
        })
    }
}

/// What a piece of surface looks like, in linear values.
#[derive(Clone, Copy, Default)]
struct Look {
    /// Albedo times the share that is not team.
    own: Vec3,
    /// The team parts' grey times their share.
    grey: f32,
    team: f32,
    rough: f32,
    metal: f32,
    ao: f32,
    glow: Vec3,
}

#[derive(Clone, Copy)]
struct Sample {
    pos: Vec3,
    normal: Vec3,
    bone: u8,
    part: usize,
    area: f32,
    look: Look,
}

#[derive(Default, Clone, Copy)]
struct Sum {
    look: Look,
    normal: Vec3,
    area: f32,
}

impl Sum {
    fn add(&mut self, s: &Sample) {
        let (l, k, w) = (&mut self.look, &s.look, s.area);
        l.own += k.own * w;
        l.grey += k.grey * w;
        l.team += k.team * w;
        l.rough += k.rough * w;
        l.metal += k.metal * w;
        l.ao += k.ao * w;
        l.glow += k.glow * w;
        self.normal += s.normal * w;
        self.area += w;
    }

    /// A vertex at `at` with these bones, painted with the average.
    fn vertex(&self, at: &ModelVertex, pos: Vec3, fallback: Vec3) -> ModelVertex {
        let (l, a) = (&self.look, self.area.max(1e-12));
        let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        let srgb = |c: f32| byte(linear_to_srgb(c.clamp(0.0, 1.0)));
        let team = l.team / a;
        let own = l.own / (a - l.team).max(1e-12);
        let glow = (l.glow / a)
            .to_array()
            .map(|c| linear_to_srgb(c.clamp(0.0, 1.0)));
        let q = |c: f32, most: f32| (c * most).round() as u16;
        let n = (self.normal / a).normalize_or(fallback);
        let n = n.to_array().map(|c| (c * 127.0).round() as i8);
        ModelVertex {
            pos: pos.to_array().map(|c| {
                (c * POSITION_SCALE)
                    .round()
                    .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
            }),
            team: byte(team),
            material: 0,
            bones: at.bones,
            weights: at.weights,
            normal: [n[0], n[1], n[2], COARSE_MARK as i8],
            tangent: [0, 0, 0, (l.ao / a * 127.0).round() as i8],
            color: [
                srgb(own.x),
                srgb(own.y),
                srgb(own.z),
                byte(if l.team > 0.0 { l.grey / l.team } else { 0.0 }),
            ],
            uv: [
                u16::from(byte(l.rough / a)) | u16::from(byte(l.metal / a)) << 8,
                q(glow[0], 31.0) << 11 | q(glow[1], 63.0) << 5 | q(glow[2], 31.0),
            ],
        }
    }
}

fn position(v: &ModelVertex) -> Vec3 {
    Vec3::from(v.pos.map(|c| f32::from(c) / POSITION_SCALE))
}

fn texel(layer: &Layer, uv: [f32; 2]) -> [f32; 4] {
    let at = |c: f32| ((c.clamp(0.0, 1.0) * layer.side as f32) as usize).min(layer.side - 1);
    layer.px[at(uv[1]) * layer.side + at(uv[0])]
}

/// Points over every triangle, each with what the surface is there.
fn samples(
    verts: &[ModelVertex],
    indices: &[u32],
    maps: Option<&Maps>,
    parts: &[usize],
) -> Vec<Sample> {
    const AT: [[f32; 3]; 4] = [
        [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
        [2.0 / 3.0, 1.0 / 6.0, 1.0 / 6.0],
        [1.0 / 6.0, 2.0 / 3.0, 1.0 / 6.0],
        [1.0 / 6.0, 1.0 / 6.0, 2.0 / 3.0],
    ];
    let mut out = Vec::with_capacity(indices.len() / 3 * AT.len());
    for (t, tri) in indices.chunks_exact(3).enumerate() {
        let v = [tri[0], tri[1], tri[2]].map(|i| &verts[i as usize]);
        let p = v.map(position);
        let area = (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
        for w in AT {
            let mix = |f: &dyn Fn(usize) -> f32| f(0) * w[0] + f(1) * w[1] + f(2) * w[2];
            let normal = (0..3)
                .map(|k| Vec3::from([0, 1, 2].map(|c| f32::from(v[k].normal[c]))) * w[k])
                .sum::<Vec3>()
                .normalize_or(Vec3::Y);
            let (albedo, team, rough, metal, ao, glow) = match maps {
                Some(m) => {
                    let uv = [0, 1].map(|c| mix(&|k| f32::from(v[k].uv[c]) / 65_535.0));
                    let a = texel(&m.albedo, uv);
                    let team = m.team.as_ref().map_or(0.0, |t| texel(t, uv)[0]);
                    let orm = m.orm.as_ref().map(|o| texel(o, uv));
                    let [ao, rough, metal, _] = orm.unwrap_or([1.0, 0.7, 0.0, 1.0]);
                    let e = m.emissive.as_ref().map_or([0.0; 4], |e| texel(e, uv));
                    let albedo = Vec3::new(a[0], a[1], a[2]);
                    (albedo, team, rough, metal, ao, Vec3::new(e[0], e[1], e[2]))
                }
                None => {
                    let albedo = Vec3::from(
                        [0, 1, 2]
                            .map(|c| mix(&|k| srgb_to_linear(f32::from(v[k].color[c]) / 255.0))),
                    );
                    let team = mix(&|k| f32::from(v[k].team) / 255.0);
                    (albedo, team, 0.7, 0.0, 1.0, Vec3::ZERO)
                }
            };
            let grey = albedo.dot(Vec3::new(0.3, 0.59, 0.11));
            out.push(Sample {
                pos: p[0] * w[0] + p[1] * w[1] + p[2] * w[2],
                normal,
                bone: v[0].bones[0],
                part: parts[t],
                area: area / AT.len() as f32,
                look: Look {
                    own: albedo * (1.0 - team),
                    grey: grey * team,
                    team,
                    rough,
                    metal,
                    ao,
                    glow,
                },
            });
        }
    }
    out
}

/// The part (a set of triangles joined by shared positions) of each triangle,
/// numbered in first-use order.
fn part_of_triangles(verts: &[ModelVertex], indices: &[u32]) -> (Vec<usize>, usize) {
    let mut slot: HashMap<[i16; 3], usize> = HashMap::new();
    let ids: Vec<usize> = indices
        .iter()
        .map(|&i| {
            let n = slot.len();
            *slot.entry(verts[i as usize].pos).or_insert(n)
        })
        .collect();
    let mut parent: Vec<usize> = (0..slot.len()).collect();
    fn root(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for t in ids.chunks_exact(3) {
        let a = root(&mut parent, t[0]);
        for &v in &t[1..] {
            let b = root(&mut parent, v);
            parent[b] = a;
        }
    }
    let mut number: HashMap<usize, usize> = HashMap::new();
    let out = ids
        .chunks_exact(3)
        .map(|t| {
            let r = root(&mut parent, t[0]);
            let n = number.len();
            *number.entry(r).or_insert(n)
        })
        .collect();
    (out, number.len())
}

/// A part's centre line (two points, or more where it curves), the distance
/// from it that most of the surface lies within, and its length.
fn line_of(samples: &[Sample], height: f32) -> Option<(Vec<Vec3>, f32, f32)> {
    let area: f32 = samples.iter().map(|s| s.area).sum();
    if area <= 0.0 {
        return None;
    }
    let mean = samples.iter().map(|s| s.pos * s.area).sum::<Vec3>() / area;
    let axis = main_axis(samples, mean, Vec3::ZERO);
    let along = |p: Vec3| (p - mean).dot(axis);
    let (lo, hi) = samples.iter().fold((f32::MAX, f32::MIN), |(lo, hi), s| {
        (lo.min(along(s.pos)), hi.max(along(s.pos)))
    });
    let length = hi - lo;
    // The centre of each slice, for a part that curves.
    let mut slices = [(Vec3::ZERO, 0.0f32); STATIONS];
    for s in samples {
        let k = (((along(s.pos) - lo) / length * STATIONS as f32) as usize).min(STATIONS - 1);
        // Off the straight axis only.
        let off = s.pos - mean - axis * along(s.pos);
        slices[k].0 += off * s.area;
        slices[k].1 += s.area;
    }
    let off = |k: usize| {
        let (sum, a) = slices[k];
        if a > 0.0 { sum / a } else { Vec3::ZERO }
    };
    let curved = (0..STATIONS).any(|k| off(k).length() > THIN_RADIUS * height * 0.75);
    let stations: Vec<f32> = if curved {
        vec![0.0, 0.25, 0.5, 0.75, 1.0]
    } else {
        vec![0.0, 1.0]
    };
    let line: Vec<Vec3> = stations
        .iter()
        .map(|&t| {
            let bend = if curved {
                let k = ((t * STATIONS as f32) as usize).min(STATIONS - 1);
                off(k)
            } else {
                Vec3::ZERO
            };
            mean + axis * (lo + t * length) + bend
        })
        .collect();
    // How far the surface lies from that line, for most of its area.
    let mut radii: Vec<(f32, f32)> = samples
        .iter()
        .map(|s| {
            let d = line
                .windows(2)
                .map(|w| {
                    let ab = w[1] - w[0];
                    let t =
                        ((s.pos - w[0]).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
                    (s.pos - w[0] - ab * t).length()
                })
                .fold(f32::MAX, f32::min);
            (d, s.area)
        })
        .collect();
    radii.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut seen = 0.0;
    let radius = radii.iter().find_map(|&(d, a)| {
        seen += a;
        (seen >= area * 0.8).then_some(d)
    })?;
    Some((line, radius, length))
}

/// A long thin part's centre line and radius; none for any other part.
fn thin_line(samples: &[Sample], height: f32) -> Option<(Vec<Vec3>, f32)> {
    let (line, radius, length) = line_of(samples, height)?;
    (length >= THIN_LENGTH * height && radius <= THIN_RADIUS * height).then_some((line, radius))
}

/// Two half widths of a square cross section of this radius about `line`.
fn square(line: &[Vec3], radius: f32) -> [Vec3; 2] {
    let axis = (line[line.len() - 1] - line[0]).normalize_or(Vec3::Y);
    let other = if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = axis.cross(other).normalize_or(Vec3::X);
    let r = radius * std::f32::consts::FRAC_1_SQRT_2;
    [u * r, axis.cross(u) * r]
}

/// A four sided prism along `line`, `across` its two half widths, each ring
/// painted and boned from the part nearest it.
fn prism(
    line: &[Vec3],
    across: [Vec3; 2],
    own: &[Sample],
    verts: &[ModelVertex],
    part_verts: &[u32],
) -> (Vec<ModelVertex>, Vec<u32>) {
    const SIDES: usize = 4;
    let (mut out, mut tris) = (Vec::new(), Vec::new());
    let [u, w] = across;
    let mut ring = vec![Sum::default(); line.len()];
    for s in own {
        let near = (0..line.len())
            .min_by(|&a, &b| {
                (line[a] - s.pos)
                    .length_squared()
                    .total_cmp(&(line[b] - s.pos).length_squared())
            })
            .unwrap_or(0);
        ring[near].add(s);
    }
    let mut whole = Sum::default();
    own.iter().for_each(|s| whole.add(s));
    for (k, &p) in line.iter().enumerate() {
        let at = nearest(verts, part_verts, p);
        let sum = if ring[k].area > 0.0 { &ring[k] } else { &whole };
        for side in [u + w, w - u, -u - w, u - w] {
            let n = side.normalize_or(Vec3::Y);
            let mut v = sum.vertex(at, p + side, n);
            let n = n.to_array().map(|c| (c * 127.0).round() as i8);
            v.normal = [n[0], n[1], n[2], COARSE_MARK as i8];
            out.push(v);
        }
    }
    let at = |k: usize, s: usize| (k * SIDES + s % SIDES) as u32;
    for k in 0..line.len() - 1 {
        for s in 0..SIDES {
            tris.extend([at(k, s), at(k, s + 1), at(k + 1, s + 1)]);
            tris.extend([at(k, s), at(k + 1, s + 1), at(k + 1, s)]);
        }
    }
    let end = line.len() - 1;
    for (a, b, c) in [(0, 2, 1), (0, 3, 2)] {
        tris.extend([at(0, a), at(0, b), at(0, c)]);
    }
    for (a, b, c) in [(0, 1, 2), (0, 2, 3)] {
        tris.extend([at(end, a), at(end, b), at(end, c)]);
    }
    (out, tris)
}

fn nearest<'a>(verts: &'a [ModelVertex], among: &[u32], p: Vec3) -> &'a ModelVertex {
    among
        .iter()
        .map(|&i| &verts[i as usize])
        .min_by(|a, b| {
            (position(a) - p)
                .length_squared()
                .total_cmp(&(position(b) - p).length_squared())
        })
        .expect("a part has vertices")
}

/// The direction `samples` spread furthest about `mean`, of those square to
/// `not`, by power iteration.
fn main_axis(samples: &[Sample], mean: Vec3, not: Vec3) -> Vec3 {
    let off = |v: Vec3| v - not * v.dot(not);
    let mut axis = off(Vec3::new(0.577, 0.578, 0.576)).normalize_or(Vec3::X);
    for _ in 0..32 {
        axis = samples
            .iter()
            .map(|s| {
                let d = off(s.pos - mean);
                d * (d.dot(axis) * s.area)
            })
            .sum::<Vec3>()
            .normalize_or(axis);
    }
    axis
}

/// The box round a part along its own axes, narrowed to what most of it
/// reaches: its centre line and half widths.
fn box_of(own: &[Sample], thinnest: f32) -> ([Vec3; 2], [Vec3; 2]) {
    let area: f32 = own.iter().map(|s| s.area).sum();
    let mean = own.iter().map(|s| s.pos * s.area).sum::<Vec3>() / area.max(1e-12);
    let a = main_axis(own, mean, Vec3::ZERO);
    let b = main_axis(own, mean, a);
    let c = a.cross(b);
    let span = |axis: Vec3| {
        own.iter().fold((f32::MAX, f32::MIN), |(lo, hi), s| {
            let t = (s.pos - mean).dot(axis);
            (lo.min(t), hi.max(t))
        })
    };
    let [(alo, ahi), (blo, bhi), (clo, chi)] = [a, b, c].map(span);
    let mid = mean + b * ((blo + bhi) * 0.5) + c * ((clo + chi) * 0.5);
    // What four fifths of the surface reaches from the middle.
    let half = |axis: Vec3| {
        let mut d: Vec<f32> = own.iter().map(|s| (s.pos - mid).dot(axis).abs()).collect();
        d.sort_by(f32::total_cmp);
        d.get(d.len() * 4 / 5)
            .copied()
            .unwrap_or(0.0)
            .max(thinnest * 0.35)
    };
    ([mid + a * alo, mid + a * ahi], [b * half(b), c * half(c)])
}

fn degenerate(p: [[i16; 3]; 3]) -> bool {
    let p = p.map(|c| c.map(i64::from));
    let e = [1, 2].map(|k| [0, 1, 2].map(|c| p[k][c] - p[0][c]));
    let [a, b] = e;
    a[1] * b[2] == a[2] * b[1] && a[2] * b[0] == a[0] * b[2] && a[0] * b[1] == a[1] * b[0]
}

/// Simplify `tris` over `positions` to about `target` triangles, ignoring the
/// topology only if keeping it fails.
fn simplify(positions: &[[f32; 3]], tris: &[u32], target: usize) -> Result<Vec<u32>, String> {
    if tris.len() / 3 <= target {
        return Ok(tris.to_vec());
    }
    let adapter = meshopt::VertexDataAdapter::new(bytemuck::cast_slice(positions), 12, 0)
        .map_err(|e| e.to_string())?;
    let out = meshopt::simplify(
        tris,
        &adapter,
        target * 3,
        0.08,
        meshopt::SimplifyOptions::None,
        None,
    );
    if out.len() / 3 <= target * 5 / 4 {
        return Ok(out);
    }
    Ok(meshopt::simplify_sloppy(
        &out,
        &adapter,
        target * 3,
        1.0,
        None,
    ))
}

/// A part as a mesh of its own of about `want` triangles, painted from its
/// own surface; a box where it cannot be cut that far.
fn part_mesh(
    verts: &[ModelVertex],
    tris: &[u32],
    own: &[Sample],
    want: usize,
    height: f32,
    thinnest: f32,
    cloth: bool,
) -> Result<(Vec<ModelVertex>, Vec<u32>), String> {
    // A long part keeps its bend; any other is a box.
    let boxed = || match line_of(own, height) {
        Some((mut line, radius, length)) if length > radius.max(thinnest * 0.35) * 5.0 => {
            let mut radius = radius;
            if line.len() > 3 {
                // A bent part (a pair of legs) spreads far from a line of so
                // few points: it is no thicker than a limb.
                radius = radius.min(length * 0.03);
                if want < 16 {
                    line = vec![line[0], line[2], line[4]];
                }
            }
            let across = square(&line, radius.max(thinnest * 0.35) * 1.15);
            prism(&line, across, own, verts, tris)
        }
        _ => {
            let (line, across) = box_of(own, thinnest);
            prism(&line, across, own, verts, tris)
        }
    };
    if want == 0 || (want < 16 && !cloth) {
        return Ok(boxed());
    }
    // Welded by position and bones.
    let mut welded: Vec<ModelVertex> = Vec::new();
    let mut seen: HashMap<Weld, u32> = HashMap::new();
    let mut body: Vec<u32> = Vec::new();
    for tri in tris.chunks_exact(3) {
        let w = [tri[0], tri[1], tri[2]].map(|i| {
            let v = verts[i as usize];
            *seen.entry((v.pos, v.bones, v.weights)).or_insert_with(|| {
                welded.push(v);
                welded.len() as u32 - 1
            })
        });
        if w[0] != w[1] && w[1] != w[2] && w[2] != w[0] {
            body.extend(w);
        }
    }
    let positions: Vec<[f32; 3]> = welded.iter().map(|v| position(v).to_array()).collect();
    let out: Vec<u32> = simplify(&positions, &body, want)?
        .chunks_exact(3)
        .filter(|t| !degenerate([0, 1, 2].map(|k| welded[t[k] as usize].pos)))
        .flatten()
        .copied()
        .collect();
    if out.is_empty() || out.len() / 3 > want * 3 / 2 {
        return Ok(boxed());
    }
    let mut new = vec![u32::MAX; welded.len()];
    let mut used: Vec<u32> = Vec::new();
    for &i in &out {
        if new[i as usize] == u32::MAX {
            new[i as usize] = used.len() as u32;
            used.push(i);
        }
    }
    let normals: Vec<Vec3> = used
        .iter()
        .map(|&i| Vec3::from([0, 1, 2].map(|c| f32::from(welded[i as usize].normal[c]) / 127.0)))
        .collect();
    // Each sample paints the kept vertex nearest it, on its own bone and side
    // if there is one.
    let mut sums = vec![Sum::default(); used.len()];
    let mut whole = Sum::default();
    let (far, side) = (thinnest * thinnest * 4.0, thinnest * thinnest);
    for s in own {
        whole.add(s);
        let cost = |k: usize| {
            let i = used[k] as usize;
            (Vec3::from(positions[i]) - s.pos).length_squared()
                + if welded[i].bones[0] == s.bone {
                    0.0
                } else {
                    far
                }
                + (1.0 - normals[k].dot(s.normal)) * side
        };
        if let Some(k) = (0..used.len()).min_by(|&a, &b| cost(a).total_cmp(&cost(b))) {
            sums[k].add(s);
        }
    }
    let painted = used
        .iter()
        .zip(&sums)
        .zip(&normals)
        .map(|((&i, sum), &n)| {
            let v = &welded[i as usize];
            let sum = if sum.area > 0.0 { sum } else { &whole };
            sum.vertex(v, position(v), n)
        })
        .collect();
    Ok((painted, out.iter().map(|&i| new[i as usize]).collect()))
}

/// The far mesh of the full mesh `indices` over `verts` at `aim`: its
/// vertices and triangles. Long thin parts come first, then the parts that
/// take the team colour (flags, cloth), then the rest, largest first, each
/// with its share of the triangles by area, until a budget is spent.
pub(crate) fn bake(
    verts: &[ModelVertex],
    indices: &[u32],
    maps: Option<&Maps>,
    height: f32,
    aim: &Aim,
) -> Result<(Vec<ModelVertex>, Vec<u32>), String> {
    let (tri_part, parts) = part_of_triangles(verts, indices);
    let all = samples(verts, indices, maps, &tri_part);
    let mut own: Vec<Vec<Sample>> = vec![Vec::new(); parts];
    for s in &all {
        own[s.part].push(*s);
    }
    let mut tris: Vec<Vec<u32>> = vec![Vec::new(); parts];
    for (tri, &p) in indices.chunks_exact(3).zip(&tri_part) {
        tris[p].extend_from_slice(tri);
    }
    let area: Vec<f32> = own.iter().map(|o| o.iter().map(|s| s.area).sum()).collect();
    // How much of each part takes the team colour (flags, cloth, trim).
    let team: Vec<f32> = own
        .iter()
        .zip(&area)
        .map(|(o, &a)| o.iter().map(|s| s.look.team * s.area).sum::<f32>() / a.max(1e-12))
        .collect();
    let cloth: Vec<bool> = team.iter().map(|&t| t > 0.5).collect();
    let thin: Vec<_> = own.iter().map(|o| thin_line(o, height)).collect();
    // A speck under a pixel is left out.
    let speck = (height * aim.thinnest).powi(2);
    let mut order: Vec<usize> = (0..parts)
        .filter(|&p| cloth[p] || area[p] >= speck)
        .collect();
    // Team parts count four times their size, so flags are not crowded out.
    let weight = |p: usize| area[p] * (1.0 + 3.0 * team[p]);
    order.sort_by(|&a, &b| {
        thin[b]
            .is_some()
            .cmp(&thin[a].is_some())
            .then(weight(b).total_cmp(&weight(a)))
            .then(a.cmp(&b))
    });
    let total: f32 = order.iter().map(|&p| area[p]).sum();

    let mut out: Vec<ModelVertex> = Vec::new();
    let mut out_tris: Vec<u32> = Vec::new();
    for &p in &order {
        let room = aim.triangles - out_tris.len() / 3;
        let thinnest = aim.thinnest * height;
        let (v, t) = match &thin[p] {
            Some((line, radius)) => {
                let radius = radius.max(aim.thinnest * height * 0.5);
                let across = square(line, radius);
                prism(line, across, &own[p], verts, &tris[p])
            }
            None => {
                let share = (area[p] / total * aim.triangles as f32).round() as usize;
                let want = share.max(if cloth[p] { 8 } else { 12 }).min(room.max(1));
                part_mesh(verts, &tris[p], &own[p], want, height, thinnest, cloth[p])?
            }
        };
        let fits = |v: &[ModelVertex], t: &[u32]| {
            out.len() + v.len() <= aim.vertices && (out_tris.len() + t.len()) / 3 <= aim.triangles
        };
        let (mut v, mut t) = (v, t);
        if !fits(&v, &t) && thin[p].is_none() {
            // A box costs least.
            (v, t) = part_mesh(verts, &tris[p], &own[p], 0, height, thinnest, false)?;
        }
        if !fits(&v, &t) {
            continue;
        }
        let base = out.len() as u32;
        out.extend(v);
        out_tris.extend(t.iter().map(|&i| base + i));
    }
    Ok((out, out_tris))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A closed tube of `rings` x `sides` quads from `a` up to `b`.
    fn tube(
        verts: &mut Vec<ModelVertex>,
        tris: &mut Vec<u32>,
        (a, b): (Vec3, Vec3),
        radius: f32,
        (rings, sides): (usize, usize),
        bone: u8,
    ) {
        let base = verts.len() as u32;
        let up = (b - a).normalize();
        let u = up.any_orthonormal_vector();
        let w = up.cross(u);
        for r in 0..=rings {
            for s in 0..sides {
                let t = s as f32 / sides as f32 * std::f32::consts::TAU;
                let n = u * t.cos() + w * t.sin();
                let p = a.lerp(b, r as f32 / rings as f32) + n * radius;
                verts.push(ModelVertex {
                    pos: p.to_array().map(|c| (c * POSITION_SCALE).round() as i16),
                    normal: [
                        (n.x * 127.0) as i8,
                        (n.y * 127.0) as i8,
                        (n.z * 127.0) as i8,
                        0,
                    ],
                    bones: [bone, 0, 0, 0],
                    weights: [255, 0, 0, 0],
                    color: [200, 100, 50, 255],
                    team: 0,
                    material: 0,
                    tangent: [0; 4],
                    uv: [0; 2],
                });
            }
        }
        let at = |r: usize, s: usize| base + (r * sides + s % sides) as u32;
        for r in 0..rings {
            for s in 0..sides {
                tris.extend([at(r, s), at(r, s + 1), at(r + 1, s + 1)]);
                tris.extend([at(r, s), at(r + 1, s + 1), at(r + 1, s)]);
            }
        }
    }

    #[test]
    fn a_far_mesh_keeps_its_budgets_its_pole_and_its_colour() {
        let (mut verts, mut tris) = (Vec::new(), Vec::new());
        let body = (Vec3::ZERO, Vec3::Y);
        tube(&mut verts, &mut tris, body, 0.2, (40, 48), 0);
        let pole = (Vec3::new(0.4, 0.0, 0.0), Vec3::new(0.4, 1.6, 0.0));
        tube(&mut verts, &mut tris, pole, 0.008, (10, 8), 1);
        for aim in &AIMS {
            let (v, t) = bake(&verts, &tris, None, 1.0, aim).unwrap();
            assert!(t.len() / 3 <= aim.triangles, "{}", t.len() / 3);
            assert!(v.len() <= aim.vertices, "{}", v.len());
            for tri in t.chunks_exact(3) {
                assert!(!degenerate([0, 1, 2].map(|k| v[tri[k] as usize].pos)));
            }
            assert!(v.iter().all(|v| v.is_coarse() && v.bones[0] <= 1));
            // The pole keeps its square section: a face is no narrower than
            // a square's on a diagonal of one pixel.
            let xs = v.iter().filter(|v| v.bones[0] == 1).map(|v| position(v).x);
            let (lo, hi) = xs.fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
            let face = aim.thinnest * std::f32::consts::FRAC_1_SQRT_2;
            assert!(hi - lo >= face * 0.99, "{}", hi - lo);
            let c = v[0].color;
            assert!(c[0].abs_diff(200) <= 1 && c[1].abs_diff(100) <= 1 && c[2].abs_diff(50) <= 1);
        }
    }
}
