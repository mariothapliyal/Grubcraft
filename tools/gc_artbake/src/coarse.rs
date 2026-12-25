//! The far meshes (levels of detail 2 and 3) of a soldier: a small mesh
//! painted in vertex colours averaged from the textures over each vertex's
//! surroundings, with every long thin part (pike, bow, staff) made again as a
//! prism. There are two ways to make one, and the smallest whose picture stays
//! close to level 1's is taken ([`Subject::far_level`]):
//!
//! - parts ([`bake`]): each part of the full mesh its own small shape;
//! - welded ([`weld`]): level 1 welded by position and bones, and simplified
//!   with its colours.
//!
//! A far vertex has no material and is marked coarse
//! ([`ModelVertex::is_coarse`]). Its colour is the albedo outside the team
//! parts (sRGB), its colour alpha the team parts' grey, `team` their share,
//! `uv` roughness and metal in the first and the emitted light (5, 6 and 5
//! bits) in the second, and the tangent's last byte the occlusion.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use gc_assets::model::{COARSE_MARK, ModelVertex, POSITION_SCALE};
use glam::Vec3;

use crate::textures::{Encoding, Layer, TextureConfig};

/// The fifth root of `a` from 0 to 1, by Newton's method: the same on every
/// machine, which a library's `powf` is not promised to be.
fn root5(a: f64) -> f64 {
    let mut y = 1.0f64;
    for _ in 0..64 {
        let y4 = y * y * y * y;
        let next = (4.0 * y + a / y4.max(1e-300)) / 5.0;
        // From above the steps only fall, until they stop moving.
        if next >= y {
            break;
        }
        y = next;
    }
    y
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.040_45 {
        return c / 12.92;
    }
    // x to the 2.4 is x squared times the fifth root of x squared.
    let x = (f64::from(c) + 0.055) / 1.055;
    (x * x * root5(x * x)) as f32
}

/// The sRGB curve at 4097 even steps.
static CURVE: LazyLock<Vec<f32>> = LazyLock::new(|| {
    (0..=4096)
        .map(|k| srgb_to_linear(k as f32 / 4096.0))
        .collect()
});

fn linear_to_srgb(c: f32) -> f32 {
    let above = CURVE.partition_point(|&v| v < c).clamp(1, 4096);
    let (lo, hi) = (CURVE[above - 1], CURVE[above]);
    let t = ((c - lo) / (hi - lo)).clamp(0.0, 1.0);
    (above as f32 - 1.0 + t) / 4096.0
}

/// The linear value of a stored sRGB byte.
fn byte_to_linear(b: u8) -> f32 {
    static BYTES: LazyLock<Vec<f32>> = LazyLock::new(|| {
        (0..=255u8)
            .map(|b| srgb_to_linear(f32::from(b) / 255.0))
            .collect()
    });
    BYTES[usize::from(b)]
}

/// What welds two vertices: position, bones and weights.
type Weld = ([i16; 3], [u8; 4], [u8; 4]);

/// Triangles and vertices a far level may have, and the least diagonal of a
/// thin part's square section, as a share of the model's height (a pixel
/// where the height is that many pixels).
pub(crate) struct Aim {
    pub triangles: usize,
    pub vertices: usize,
    pub thinnest: f32,
    /// Sides of a thin part's prism.
    pub sides: usize,
    /// Whether the models [`SPLIT`] names are split here.
    pub splits: bool,
}

/// The budgets tried for the parts way at levels 2 and 3. The baker takes the
/// first of both ways' whose picture stays within [`LIMITS`] of level 1's, and
/// leaves the level textured where none does.
pub(crate) const AIMS: [[Aim; 4]; 2] = [
    [
        far2(300, 220),
        far2(450, 320),
        far2(650, 460),
        far2(900, 630),
    ],
    [
        far3(120, 90),
        far3(180, 130),
        far3(260, 190),
        far3(400, 290),
    ],
];

const fn far2(triangles: usize, vertices: usize) -> Aim {
    Aim {
        triangles,
        vertices,
        thinnest: 1.0 / 28.0,
        sides: 4,
        splits: false,
    }
}

const fn far3(triangles: usize, vertices: usize) -> Aim {
    Aim {
        triangles,
        vertices,
        thinnest: 1.0 / 18.0,
        sides: 3,
        splits: true,
    }
}

/// The budgets tried for the welded way at levels 2 and 3. A closed surface
/// has about half as many vertices as triangles; a soldier of many small open
/// shells has nearly as many.
pub(crate) const WELD_AIMS: [[Aim; 4]; 2] = [
    [
        far2(450, 450),
        far2(650, 650),
        far2(900, 900),
        far2(1200, 1200),
    ],
    [
        far3(180, 180),
        far3(300, 300),
        far3(450, 450),
        far3(650, 650),
    ],
];

/// The height in pixels levels 2 and 3 are judged at: the most level 2 is
/// drawn at, and near the middle of level 3's range.
const JUDGED_AT: [usize; 2] = [40, 18];

/// Models whose whole bodies are broken into pieces along their bones at level
/// 3 (a horse keeps its trunk, neck, head and legs apart).
const SPLIT: [&str; 2] = ["Mounted Samurai", "The Daimyo"];

/// Models made only the welded way: a roof of many tiles has too many parts.
const WELD_ONLY: [&str; 1] = ["Battering Ram"];

/// Models whose far levels stay textured, each for what a few painted
/// vertices lose of it.
const TEXTURED: [(&str, &str); 9] = [
    ("Chitin Guard", "its shell plates go smooth"),
    ("Oni-Bound", "its weapon becomes a plain bar"),
    (
        "Yabusame Riders",
        "the bow becomes a plank across the rider",
    ),
    ("Debt Collectors", "a thin rod becomes a thick pale bar"),
    ("Monolith", "its spikes and shards go"),
    ("Colossus Maw", "its rings and teeth go"),
    ("The Devourer", "the stripes on its belly go"),
    ("The Whisperer", "its thin legs become bars"),
    ("Shellbacks", "the stripes on its shell go"),
];

/// A part at least this long and at most this thick, against the model's
/// height, is made again as a prism.
const THIN_LENGTH: f32 = 0.3;
const THIN_RADIUS: f32 = 0.04;
/// Pieces a whole body is broken into, at most.
const PIECES: usize = 11;
/// Slices along a part that follow its curve.
const STATIONS: usize = 8;

/// The maps a textured model is painted with, in linear values.
pub(crate) struct Maps {
    albedo: Layer,
    team: Option<Layer>,
    orm: Option<Layer>,
    emissive: Option<Layer>,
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

    /// The average look: shares of one pixel.
    fn mean(&self) -> Look {
        let (l, a) = (&self.look, self.area.max(1e-12));
        Look {
            own: l.own / a,
            grey: l.grey / a,
            team: l.team / a,
            rough: l.rough / a,
            metal: l.metal / a,
            ao: l.ao / a,
            glow: l.glow / a,
        }
    }
}

/// `at` painted with `l`, as a far vertex.
fn encode(at: &ModelVertex, l: &Look, n: Vec3) -> ModelVertex {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    let srgb = |c: f32| byte(linear_to_srgb(c.clamp(0.0, 1.0)));
    let own = l.own / (1.0 - l.team).max(1e-6);
    let glow = l.glow.to_array().map(|c| linear_to_srgb(c.clamp(0.0, 1.0)));
    let q = |c: f32, most: f32| (c * most).round() as u16;
    ModelVertex {
        pos: at.pos,
        team: byte(l.team),
        material: 0,
        bones: at.bones,
        weights: at.weights,
        normal: store_normal(n, COARSE_MARK),
        tangent: [0, 0, 0, (l.ao * 127.0).round() as i8],
        color: [
            srgb(own.x),
            srgb(own.y),
            srgb(own.z),
            byte(if l.team > 0.0 { l.grey / l.team } else { 0.0 }),
        ],
        uv: [
            u16::from(byte(l.rough)) | u16::from(byte(l.metal)) << 8,
            q(glow[0], 31.0) << 11 | q(glow[1], 63.0) << 5 | q(glow[2], 31.0),
        ],
    }
}

fn position(v: &ModelVertex) -> Vec3 {
    Vec3::from(v.pos.map(|c| f32::from(c) / POSITION_SCALE))
}

/// A vertex's normal as it is stored, 127 long.
fn stored_normal(v: &ModelVertex) -> Vec3 {
    Vec3::from([0, 1, 2].map(|c| f32::from(v.normal[c])))
}

/// `n` as a vertex stores it, with `last` in the byte after it.
fn store_normal(n: Vec3, last: u8) -> [i8; 4] {
    let [x, y, z] = n.to_array().map(|c| (c * 127.0).round() as i8);
    [x, y, z, last as i8]
}

fn texel(layer: &Layer, uv: [f32; 2]) -> [f32; 4] {
    let at = |c: f32| ((c.clamp(0.0, 1.0) * layer.side as f32) as usize).min(layer.side - 1);
    layer.px[at(uv[1]) * layer.side + at(uv[0])]
}

/// What the surface of a triangle is at the weights `w`.
fn surface(v: [&ModelVertex; 3], w: [f32; 3], maps: Option<&Maps>) -> (Look, Vec3) {
    let mix = |f: &dyn Fn(usize) -> f32| f(0) * w[0] + f(1) * w[1] + f(2) * w[2];
    let normal = (0..3)
        .map(|k| stored_normal(v[k]) * w[k])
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
            let albedo = Vec3::from([0, 1, 2].map(|c| mix(&|k| byte_to_linear(v[k].color[c]))));
            let team = mix(&|k| f32::from(v[k].team) / 255.0);
            (albedo, team, 0.7, 0.0, 1.0, Vec3::ZERO)
        }
    };
    let grey = albedo.dot(Vec3::new(0.3, 0.59, 0.11));
    let look = Look {
        own: albedo * (1.0 - team),
        grey: grey * team,
        team,
        rough,
        metal,
        ao,
        glow,
    };
    (look, normal)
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
            let (look, normal) = surface(v, w, maps);
            out.push(Sample {
                pos: p[0] * w[0] + p[1] * w[1] + p[2] * w[2],
                normal,
                bone: v[0].bones[0],
                part: parts[t],
                area: area / AT.len() as f32,
                look,
            });
        }
    }
    out
}

/// Where the game's camera looks from, 8 ways round a model: 50 degrees
/// above it, as (right, up, towards the camera).
fn views() -> [[Vec3; 3]; 8] {
    // The cosine and sine of 50 degrees, and of 45.
    const C: f32 = 0.642_787_6;
    const S: f32 = 0.766_044_44;
    const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const YAWS: [(f32, f32); 8] = [
        (0.0, 1.0),
        (H, H),
        (1.0, 0.0),
        (H, -H),
        (0.0, -1.0),
        (-H, -H),
        (-1.0, 0.0),
        (-H, H),
    ];
    YAWS.map(|(sin, cos)| {
        [
            Vec3::new(cos, 0.0, -sin),
            Vec3::new(-S * sin, C, -S * cos),
            Vec3::new(C * sin, S, C * cos),
        ]
    })
}

/// Every pixel the camera sees of `tris` over `pos` in each of the 8 views,
/// `pixel` across each: the triangle, the weights at the pixel's middle and
/// the direction to the camera.
fn seen(pos: &[Vec3], tris: &[u32], pixel: f32, mut hit: impl FnMut(usize, [f32; 3], Vec3)) {
    let mut buffer: Vec<(f32, u32, [f32; 3])> = Vec::new();
    for [right, up, toward] in views() {
        let at: Vec<Vec3> = pos
            .iter()
            .map(|&p| Vec3::new(p.dot(right) / pixel, p.dot(up) / pixel, p.dot(toward)))
            .collect();
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for &i in tris {
            lo = lo.min(at[i as usize]);
            hi = hi.max(at[i as usize]);
        }
        if lo.x > hi.x {
            return;
        }
        let (x0, y0) = (lo.x.floor(), lo.y.floor());
        let wide = (hi.x - x0).ceil() as usize + 1;
        let high = (hi.y - y0).ceil() as usize + 1;
        raster(&at, tris, Vec3::new(x0, y0, 0.0), (wide, high), &mut buffer);
        for &(_, t, w) in buffer.iter().filter(|c| c.1 != u32::MAX) {
            hit(t as usize, w, toward);
        }
    }
}

/// A pixel of a raster: its depth, the nearest triangle and the weights in it.
type Cell = (f32, u32, [f32; 3]);

/// Fill `buffer`, `size` pixels from `corner`, with the nearest of `tris` over
/// `at` (in pixels, the depth towards the camera) at each pixel's middle.
fn raster(
    at: &[Vec3],
    tris: &[u32],
    corner: Vec3,
    (wide, high): (usize, usize),
    buffer: &mut Vec<Cell>,
) {
    buffer.clear();
    buffer.resize(wide * high, (f32::MIN, u32::MAX, [0.0; 3]));
    for (t, tri) in tris.chunks_exact(3).enumerate() {
        let [a, b, c] = [0, 1, 2].map(|k| at[tri[k] as usize] - corner);
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if area.abs() < 1e-9 {
            continue;
        }
        let columns = a.x.min(b.x).min(c.x) as usize..=a.x.max(b.x).max(c.x) as usize;
        for y in a.y.min(b.y).min(c.y) as usize..=a.y.max(b.y).max(c.y) as usize {
            for x in columns.clone() {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let edge =
                    |p: Vec3, q: Vec3| ((q.x - p.x) * (py - p.y) - (q.y - p.y) * (px - p.x)) / area;
                let w = [edge(b, c), edge(c, a), edge(a, b)];
                if w.iter().any(|&w| w < 0.0) {
                    continue;
                }
                let depth = a.z * w[0] + b.z * w[1] + c.z * w[2];
                let cell = &mut buffer[y * wide + x];
                if depth > cell.0 {
                    *cell = (depth, t as u32, w);
                }
            }
        }
    }
}

/// Pixels to the model's height in [`seen`].
const PIXELS: f32 = 64.0;

/// The surface the camera sees of the mesh `indices`, a sample a pixel.
fn visible(
    verts: &[ModelVertex],
    indices: &[u32],
    maps: Option<&Maps>,
    height: f32,
    part_at: &HashMap<[i16; 3], usize>,
) -> Vec<Sample> {
    let pos: Vec<Vec3> = verts.iter().map(position).collect();
    let mut out = Vec::new();
    seen(&pos, indices, height / PIXELS, |t, w, toward| {
        let i = [0, 1, 2].map(|k| indices[t * 3 + k] as usize);
        let v = i.map(|i| &verts[i]);
        let (look, normal) = surface(v, w, maps);
        out.push(Sample {
            pos: pos[i[0]] * w[0] + pos[i[1]] * w[1] + pos[i[2]] * w[2],
            normal: if normal.dot(toward) < 0.0 {
                -normal
            } else {
                normal
            },
            bone: v[(0..3).max_by(|&a, &b| w[a].total_cmp(&w[b])).unwrap_or(0)].bones[0],
            part: part_at.get(&v[0].pos).copied().unwrap_or(usize::MAX),
            area: 1.0,
            look,
        });
    });
    out
}

/// The mean colour a mesh shows the camera, in linear values: its own albedo
/// and the team parts' grey and share.
#[derive(Clone, Copy, Default)]
struct Mean {
    own: Vec3,
    grey: f32,
    team: f32,
}

impl Mean {
    /// The mean colour in sRGB under a team colour.
    fn drawn(&self, team: Vec3) -> Vec3 {
        let c = self.own + team * (self.grey * 1.25).min(self.team * 1.2);
        Vec3::from(c.to_array().map(linear_to_srgb))
    }
}

fn mean(samples: &[Sample]) -> Mean {
    let mut sum = Sum::default();
    samples.iter().for_each(|s| sum.add(s));
    let a = sum.area.max(1e-12);
    Mean {
        own: sum.look.own / a,
        grey: sum.look.grey / a,
        team: sum.look.team / a,
    }
}

/// The mean colour of the mesh `looks` paints, as [`seen`].
fn shown(pos: &[Vec3], tris: &[u32], looks: &[Look], height: f32) -> Mean {
    let mut sum = Mean::default();
    let mut n = 0.0f32;
    seen(pos, tris, height / PIXELS, |t, w, _| {
        for k in 0..3 {
            let l = &looks[tris[t * 3 + k] as usize];
            sum.own += l.own * w[k];
            sum.grey += l.grey * w[k];
            sum.team += l.team * w[k];
        }
        n += 1.0;
    });
    let n = n.max(1.0);
    Mean {
        own: sum.own / n,
        grey: sum.grey / n,
        team: sum.team / n,
    }
}

/// Each vertex painted with the average of the surface the camera sees
/// nearest it, then all gained until the mesh shows the mean colour of
/// `pixels`. The vertices of the thin parts take their own part's colour, and
/// those `held` no gain: they are drawn wider than they are, and would be
/// black or white where a pole still shows its colour. (Level 3 shows a pixel
/// of it, and needs its share in the whole soldier's colour.)
fn paint(
    mesh: &Skeleton,
    held: &[bool],
    pixels: &[Sample],
    height: f32,
    thinnest: f32,
) -> (Vec<ModelVertex>, Mean) {
    let Skeleton {
        vertices: skeleton,
        triangles: tris,
        poles,
    } = mesh;
    let pos: Vec<Vec3> = skeleton.iter().map(|(v, _)| position(v)).collect();
    let normal: Vec<Vec3> = skeleton
        .iter()
        .map(|(v, _)| stored_normal(v) / 127.0)
        .collect();
    let mut kept = vec![false; skeleton.iter().map(|(_, p)| p + 1).max().unwrap_or(0)];
    skeleton.iter().for_each(|&(_, p)| kept[p] = true);
    let mut thin = vec![false; kept.len()];
    for (&(_, p), &pole) in skeleton.iter().zip(poles) {
        thin[p] |= pole;
    }
    let (far, side) = (thinnest * thinnest * 4.0, thinnest * thinnest);
    let mut sums = vec![Sum::default(); skeleton.len()];
    let mut parts = vec![Sum::default(); kept.len()];
    let mut whole = Sum::default();
    for s in pixels {
        whole.add(s);
        let of_kept = kept.get(s.part) == Some(&true);
        let of_pole = thin.get(s.part) == Some(&true);
        let cost = |k: usize| {
            let (v, part) = &skeleton[k];
            if (of_pole || poles[k]) && *part != s.part {
                return f32::MAX;
            }
            (pos[k] - s.pos).length_squared()
                + if v.bones[0] == s.bone { 0.0 } else { far }
                + if of_kept && *part != s.part { far } else { 0.0 }
                + (1.0 - normal[k].dot(s.normal)) * side
        };
        if let Some(k) = (0..skeleton.len()).min_by(|&a, &b| cost(a).total_cmp(&cost(b))) {
            sums[k].add(s);
            parts[skeleton[k].1].add(s);
        }
    }
    // A vertex nothing is near takes its part's colour.
    let mut looks: Vec<Look> = sums
        .iter()
        .zip(skeleton)
        .map(|(sum, &(_, p))| {
            let sum = [sum, &parts[p], &whole]
                .into_iter()
                .find(|s| s.area > 0.0)
                .unwrap_or(&whole);
            sum.mean()
        })
        .collect();
    let target = mean(pixels);
    let gain = |want: f32, got: f32| if got > 1e-6 { want / got } else { 1.0 };
    for round in 0..10 {
        let got = shown(&pos, tris, &looks, height);
        let own = Vec3::from([0, 1, 2].map(|c| gain(target.own[c], got.own[c])));
        let grey = gain(target.grey, got.grey);
        let team = gain(target.team, got.team);
        // Where the team vertices are full and still show too little, every
        // vertex takes some of the team colour.
        let spread = if round >= 4 && got.team < target.team * 0.95 {
            (target.team - got.team) / (1.0 - got.team).max(1e-6)
        } else {
            0.0
        };
        let tone = target.grey / target.team.max(1e-6);
        // The colour outside the team parts, of the share left to it.
        let shared = gain(1.0 - target.team, 1.0 - got.team);
        for (l, _) in looks.iter_mut().zip(held).filter(|(_, held)| !**held) {
            let rest = if l.team < 1.0 {
                l.own / (1.0 - l.team)
            } else {
                l.own
            };
            let was = if l.team > 0.0 { l.grey / l.team } else { 0.0 };
            let t = (l.team * team).min(1.0);
            let more = (1.0 - t) * spread;
            l.own = (rest * own / shared.max(1e-6)).min(Vec3::ONE) * (1.0 - t - more);
            l.grey = (was * grey / team.max(1e-6)).min(1.0) * t + tone * more;
            l.team = t + more;
        }
    }
    let got = shown(&pos, tris, &looks, height);
    let painted = skeleton
        .iter()
        .zip(&looks)
        .zip(&normal)
        .map(|(((v, _), l), &n)| encode(v, l, n))
        .collect();
    (painted, got)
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

/// Break each part that is a whole body (a quarter of the model's surface, on
/// six bones or more) into pieces along its bones, so a horse keeps its trunk,
/// neck, head and legs apart: the smallest piece joins the neighbour it
/// shares most positions with, while more than [`PIECES`] are left or one is
/// under a twentieth of the part.
fn split_bodies(
    verts: &[ModelVertex],
    indices: &[u32],
    parts: &mut [usize],
    mut count: usize,
) -> usize {
    let tri_area: Vec<f32> = indices
        .chunks_exact(3)
        .map(|t| {
            let p = [0, 1, 2].map(|k| position(&verts[t[k] as usize]));
            (p[1] - p[0]).cross(p[2] - p[0]).length()
        })
        .collect();
    let total: f32 = tri_area.iter().sum();
    let bodies = count;
    for part in 0..bodies {
        let tris: Vec<usize> = (0..parts.len()).filter(|&t| parts[t] == part).collect();
        let area: f32 = tris.iter().map(|&t| tri_area[t]).sum();
        let bone = |t: usize| verts[indices[t * 3] as usize].bones[0];
        let mut pieces: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
        for &t in &tris {
            pieces.entry(bone(t)).or_default().push(t);
        }
        if area < total * 0.25 || pieces.len() < 6 {
            continue;
        }
        let mut pieces: Vec<Vec<usize>> = pieces.into_values().collect();
        loop {
            let size: Vec<f32> = pieces
                .iter()
                .map(|p| p.iter().map(|&t| tri_area[t]).sum())
                .collect();
            let Some(small) = (0..pieces.len()).min_by(|&a, &b| size[a].total_cmp(&size[b])) else {
                break;
            };
            if pieces.len() <= 2 || (pieces.len() <= PIECES && size[small] >= area * 0.05) {
                break;
            }
            let at = |p: &[usize]| -> BTreeSet<[i16; 3]> {
                p.iter()
                    .flat_map(|&t| [0, 1, 2].map(|k| verts[indices[t * 3 + k] as usize].pos))
                    .collect()
            };
            let mine = at(&pieces[small]);
            let shared: Vec<usize> = pieces
                .iter()
                .map(|p| at(p).intersection(&mine).count())
                .collect();
            let into = (0..pieces.len())
                .filter(|&k| k != small)
                .max_by_key(|&k| (shared[k], std::cmp::Reverse(k)))
                .unwrap_or(0);
            let moved = std::mem::take(&mut pieces[small]);
            pieces[into].extend(moved);
            pieces.remove(small);
        }
        for piece in &pieces[1..] {
            piece.iter().for_each(|&t| parts[t] = count);
            count += 1;
        }
    }
    count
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

/// The least radius of a thin part's three sided prism, which makes it at
/// least 0.7 pixel wide from any side where the figure is small: 25 pixels
/// tall at level 2 (which is used up to 40 pixels, where a pole any wider is
/// a beam), and 12 near the far end of level 3's use.
fn least_radius(aim: &Aim, height: f32) -> f32 {
    let pixels = if aim.splits { 12.0 } else { 25.0 };
    height * 0.47 / pixels
}

/// Two half widths of a square cross section of this radius about `line`.
fn square(line: &[Vec3], radius: f32) -> [Vec3; 2] {
    let axis = (line[line.len() - 1] - line[0]).normalize_or(Vec3::Y);
    let other = if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = axis.cross(other).normalize_or(Vec3::X);
    let r = radius * std::f32::consts::FRAC_1_SQRT_2;
    [u * r, axis.cross(u) * r]
}

/// A prism of `sides` (3 or 4) along `line`, `across` its two half widths,
/// each ring boned from the vertex of the part nearest it.
fn prism(
    line: &[Vec3],
    across: [Vec3; 2],
    sides: usize,
    verts: &[ModelVertex],
    part_verts: &[u32],
) -> (Vec<ModelVertex>, Vec<u32>) {
    let (mut out, mut tris) = (Vec::new(), Vec::new());
    let [u, w] = across;
    // The cosine and sine of 120 degrees.
    const C: f32 = -0.5;
    const S: f32 = 0.866_025_4;
    let ring = if sides == 3 {
        let r = std::f32::consts::SQRT_2;
        vec![u * r, (u * C + w * S) * r, (u * C - w * S) * r]
    } else {
        vec![u + w, w - u, -u - w, u - w]
    };
    for &p in line {
        let at = nearest(verts, part_verts, p);
        for &side in &ring {
            let n = side.normalize_or(Vec3::Y);
            let mut v = *at;
            v.pos = (p + side).to_array().map(|c| {
                (c * POSITION_SCALE)
                    .round()
                    .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
            });
            v.normal = store_normal(n, 0);
            out.push(v);
        }
    }
    let at = |k: usize, s: usize| (k * sides + s % sides) as u32;
    for k in 0..line.len() - 1 {
        for s in 0..sides {
            tris.extend([at(k, s), at(k, s + 1), at(k + 1, s + 1)]);
            tris.extend([at(k, s), at(k + 1, s + 1), at(k + 1, s)]);
        }
    }
    let end = line.len() - 1;
    for s in 1..sides - 1 {
        tris.extend([at(0, 0), at(0, s + 1), at(0, s)]);
        tris.extend([at(end, 0), at(end, s), at(end, s + 1)]);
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

/// Vertices and triangles of one shape of a far mesh.
type Shape = (Vec<ModelVertex>, Vec<u32>);

/// The cheapest shape of a part: a prism along its bend if it is long, else
/// the box round it.
fn boxed(
    verts: &[ModelVertex],
    tris: &[u32],
    own: &[Sample],
    height: f32,
    thinnest: f32,
    sides: usize,
) -> Shape {
    match line_of(own, height) {
        Some((mut line, radius, length)) if length > radius.max(thinnest * 0.35) * 5.0 => {
            let mut radius = radius;
            if line.len() > 3 {
                // A bent part (a pair of legs) spreads far from a line of so
                // few points: it is no thicker than a limb.
                radius = radius.min(length * 0.03);
                line = vec![line[0], line[2], line[4]];
            }
            let across = square(&line, radius.max(thinnest * 0.35) * 1.15);
            prism(&line, across, sides, verts, tris)
        }
        _ => {
            let (line, across) = box_of(own, thinnest);
            prism(&line, across, 4, verts, tris)
        }
    }
}

/// The vertices `tris` use in first-use order, and `tris` over those, without
/// the triangles that have no area.
fn compact(verts: &[ModelVertex], tris: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let mut new = vec![u32::MAX; verts.len()];
    let (mut used, mut out) = (Vec::new(), Vec::new());
    for t in tris.chunks_exact(3) {
        if degenerate([0, 1, 2].map(|k| verts[t[k] as usize].pos)) {
            continue;
        }
        for &i in t {
            if new[i as usize] == u32::MAX {
                new[i as usize] = used.len() as u32;
                used.push(i);
            }
            out.push(new[i as usize]);
        }
    }
    (used, out)
}

/// A part simplified to about `want` triangles; none where it cannot be cut
/// that far.
fn cut(verts: &[ModelVertex], tris: &[u32], want: usize) -> Result<Option<Shape>, String> {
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
    let (used, out) = compact(&welded, &simplify(&positions, &body, want)?);
    if out.is_empty() || out.len() / 3 > want * 3 / 2 {
        return Ok(None);
    }
    Ok(Some((
        used.iter().map(|&i| welded[i as usize]).collect(),
        out,
    )))
}

/// Sets of like parts (a model's legs or wings): the same size and length
/// within a tenth, four or more of them. Every other part is alone.
fn sets(order: &[usize], area: &[f32], length: &[f32]) -> Vec<Vec<usize>> {
    let like = |a: f32, b: f32| (a - b).abs() <= 0.1 * a.max(b);
    let mut taken = vec![false; area.len()];
    let mut out = Vec::new();
    for &p in order {
        if taken[p] {
            continue;
        }
        let set: Vec<usize> = order
            .iter()
            .copied()
            .filter(|&q| !taken[q] && like(area[p], area[q]) && like(length[p], length[q]))
            .collect();
        let set = if set.len() >= 4 { set } else { vec![p] };
        set.iter().for_each(|&q| taken[q] = true);
        out.push(set);
    }
    out
}

/// A mesh's parts, by their numbers.
struct Parts {
    tris: Vec<Vec<u32>>,
    samples: Vec<Vec<Sample>>,
    /// The part of the surface at a position.
    at: HashMap<[i16; 3], usize>,
}

impl Parts {
    /// `tri_part` is the part, under `count`, of each triangle of `indices`.
    fn new(
        verts: &[ModelVertex],
        indices: &[u32],
        maps: Option<&Maps>,
        tri_part: &[usize],
        count: usize,
    ) -> Parts {
        let mut out = Parts {
            tris: vec![Vec::new(); count],
            samples: vec![Vec::new(); count],
            at: HashMap::new(),
        };
        for s in samples(verts, indices, maps, tri_part) {
            out.samples[s.part].push(s);
        }
        for (tri, &p) in indices.chunks_exact(3).zip(tri_part) {
            out.tris[p].extend_from_slice(tri);
            for &i in tri {
                out.at.insert(verts[i as usize].pos, p);
            }
        }
        out
    }
}

/// The parts way: the far mesh of the full mesh at `aim`, painted as the
/// camera sees level 1.
///
/// Each part (or set of like parts) first gets its cheapest shape, long thin
/// parts first, then by what the camera sees of it, team parts counted four
/// times; then the shapes are bettered in that order while the budgets last.
fn bake(subject: &Subject<'_>, aim: &Aim) -> Result<Far, String> {
    let &Subject {
        verts,
        indices,
        maps,
        height,
        ..
    } = subject;
    let (mut tri_part, mut parts) = part_of_triangles(verts, indices);
    if aim.splits && SPLIT.contains(&subject.name) {
        parts = split_bodies(verts, indices, &mut tri_part, parts);
    }
    let Parts {
        tris,
        samples: own,
        at,
    } = Parts::new(verts, indices, maps, &tri_part, parts);
    let pixels = visible(verts, subject.reference, maps, height, &at);
    let mut shows = vec![0.0f32; parts];
    let mut team = vec![0.0f32; parts];
    for s in &pixels {
        if s.part < parts {
            shows[s.part] += 1.0;
            team[s.part] += s.look.team;
        }
    }
    for (t, &n) in team.iter_mut().zip(&shows) {
        *t /= n.max(1.0);
    }
    let thin: Vec<_> = own.iter().map(|o| thin_line(o, height)).collect();
    let area: Vec<f32> = own.iter().map(|o| o.iter().map(|s| s.area).sum()).collect();
    let length: Vec<f32> = own
        .iter()
        .map(|o| line_of(o, height).map_or(0.0, |l| l.2))
        .collect();
    // A part under a pixel of the far level in every view is left out.
    let speck = (aim.thinnest * PIXELS).powi(2) * 8.0 * 0.5;
    let mut order: Vec<usize> = (0..parts)
        .filter(|&p| shows[p] >= speck || (team[p] > 0.5 && shows[p] > 0.0))
        .collect();
    let weight = |p: usize| shows[p] * (1.0 + 3.0 * team[p]);
    order.sort_by(|&a, &b| {
        thin[b]
            .is_some()
            .cmp(&thin[a].is_some())
            .then(weight(b).total_cmp(&weight(a)))
            .then(a.cmp(&b))
    });
    let thinnest = aim.thinnest * height;
    let prism_of = |p: usize| match &thin[p] {
        Some((line, radius)) => {
            let across = square(line, radius.max(least_radius(aim, height)));
            prism(line, across, aim.sides, verts, &tris[p])
        }
        None => boxed(verts, &tris[p], &own[p], height, thinnest, aim.sides),
    };

    // (part, shape)
    let mut shapes: Vec<(usize, Shape)> = Vec::new();
    let (mut vertices, mut triangles) = (0, 0);
    for set in sets(&order, &area, &length) {
        let mut made: Vec<(usize, Shape)> = set.iter().map(|&p| (p, prism_of(p))).collect();
        let cost = |m: &[(usize, Shape)]| {
            m.iter()
                .fold((0, 0), |(v, t), s| (v + s.1.0.len(), t + s.1.1.len() / 3))
        };
        let fits =
            |(v, t): (usize, usize)| vertices + v <= aim.vertices && triangles + t <= aim.triangles;
        // A set that does not fit whole is merged two by two.
        let mut group = set.clone();
        while !fits(cost(&made)) && group.len() > 1 {
            let mid =
                |p: usize| own[p].iter().map(|s| s.pos * s.area).sum::<Vec3>() / area[p].max(1e-12);
            let mut left = group.clone();
            let mut pairs = Vec::new();
            let mut merged = Vec::new();
            while let Some(a) = left.pop() {
                let near = (0..left.len()).min_by(|&i, &j| {
                    (mid(left[i]) - mid(a))
                        .length_squared()
                        .total_cmp(&(mid(left[j]) - mid(a)).length_squared())
                });
                let near = near.filter(|&i| (mid(left[i]) - mid(a)).length() < height * 0.2);
                let b = near.map(|i| left.remove(i));
                pairs.push((a, b));
            }
            for (a, b) in pairs {
                let mut both = own[a].clone();
                let mut ids = tris[a].clone();
                if let Some(b) = b {
                    both.extend_from_slice(&own[b]);
                    ids.extend_from_slice(&tris[b]);
                }
                merged.push((a, boxed(verts, &ids, &both, height, thinnest, aim.sides)));
            }
            let same = merged.len() == group.len();
            group = merged.iter().map(|m| m.0).collect();
            made = merged;
            if same {
                break;
            }
        }
        if fits(cost(&made)) {
            let c = cost(&made);
            (vertices, triangles) = (vertices + c.0, triangles + c.1);
            shapes.extend(made);
        }
    }
    let total: f32 = shapes.iter().map(|s| weight(s.0)).sum();
    for (p, shape) in &mut shapes {
        if thin[*p].is_some() {
            continue;
        }
        let share = (weight(*p) / total.max(1e-12) * aim.triangles as f32).round() as usize;
        let (v, t) = (vertices - shape.0.len(), triangles - shape.1.len() / 3);
        let mut want = share.min(aim.triangles - t);
        // Fewer triangles until it fits, down to what a box costs.
        while want >= 12 {
            if let Some(better) = cut(verts, &tris[*p], want)?
                && v + better.0.len() <= aim.vertices
                && t + better.1.len() / 3 <= aim.triangles
            {
                (vertices, triangles) = (v + better.0.len(), t + better.1.len() / 3);
                *shape = better;
                break;
            }
            want = want * 4 / 5;
        }
    }
    let mut mesh = Skeleton::default();
    for (p, shape) in shapes {
        mesh.add(p, shape, thin[p].is_some());
    }
    Ok(mesh.painted(&pixels, height, aim))
}

/// A far mesh before it is painted.
#[derive(Default)]
struct Skeleton {
    /// Each vertex with its part.
    vertices: Vec<(ModelVertex, usize)>,
    triangles: Vec<u32>,
    /// Which vertices are a long thin part's.
    poles: Vec<bool>,
}

impl Skeleton {
    fn add(&mut self, part: usize, (vertices, triangles): Shape, pole: bool) {
        let base = self.vertices.len() as u32;
        self.poles.extend(vertices.iter().map(|_| pole));
        self.vertices
            .extend(vertices.into_iter().map(|v| (v, part)));
        self.triangles.extend(triangles.iter().map(|&i| base + i));
    }

    /// Painted as `pixels` show level 1. Poles hold their colour at level 2.
    fn painted(self, pixels: &[Sample], height: f32, aim: &Aim) -> Far {
        let held: Vec<bool> = self.poles.iter().map(|&p| p && !aim.splits).collect();
        let thinnest = aim.thinnest * height;
        let (vertices, shown) = paint(&self, &held, pixels, height, thinnest);
        Far {
            vertices,
            triangles: self.triangles,
            held,
            reference: mean(pixels),
            shown,
        }
    }
}

/// A vertex half way along an edge, the same from either side of it. Its bones
/// are those of the end that sorts first.
fn middle(a: &ModelVertex, b: &ModelVertex) -> ModelVertex {
    let (a, b) = if (a.pos, a.bones, a.weights) <= (b.pos, b.bones, b.weights) {
        (a, b)
    } else {
        (b, a)
    };
    let mut v = *a;
    let mean = |x: i32, y: i32| (x + y) / 2;
    for c in 0..3 {
        v.pos[c] = mean(a.pos[c].into(), b.pos[c].into()) as i16;
    }
    for c in 0..4 {
        v.normal[c] = mean(a.normal[c].into(), b.normal[c].into()) as i8;
        v.color[c] = mean(a.color[c].into(), b.color[c].into()) as u8;
    }
    for c in 0..2 {
        v.uv[c] = mean(a.uv[c].into(), b.uv[c].into()) as u16;
    }
    v.team = mean(a.team.into(), b.team.into()) as u8;
    v
}

/// Split every edge longer than `longest` whose surface changes colour along
/// it, so that the detail has vertices to live on.
fn subdivide(verts: &mut Vec<ModelVertex>, tris: &mut Vec<u32>, maps: Option<&Maps>, longest: f32) {
    let most = tris.len() * 3;
    let key = |a: [i16; 3], b: [i16; 3]| if a <= b { (a, b) } else { (b, a) };
    for _ in 0..3 {
        let mut marked: BTreeSet<([i16; 3], [i16; 3])> = BTreeSet::new();
        for tri in tris.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| &verts[tri[k] as usize]);
            for k in 0..3 {
                let n = (k + 1) % 3;
                if (position(v[k]) - position(v[n])).length() <= longest {
                    continue;
                }
                // What the eye would see: the colour under a red team.
                let at = |t: f32| {
                    let mut w = [0.0f32; 3];
                    w[k] = 1.0 - t;
                    w[n] = t;
                    let l = surface(v, w, maps).0;
                    let c = l.own + TEAM * (l.grey * 1.25).min(l.team * 1.2);
                    Vec3::from(c.to_array().map(linear_to_srgb))
                };
                let c = [0.05, 0.35, 0.65, 0.95].map(at);
                if (1..4).any(|i| (c[i] - c[0]).length() > 0.18) {
                    marked.insert(key(v[k].pos, v[n].pos));
                }
            }
        }
        if marked.is_empty() || tris.len() >= most {
            break;
        }
        let mut made: HashMap<(u32, u32), u32> = HashMap::new();
        let mut out = Vec::with_capacity(tris.len() * 2);
        for tri in tris.chunks_exact(3) {
            let t = [tri[0], tri[1], tri[2]];
            let mut mid = [None; 3];
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if marked.contains(&key(verts[a as usize].pos, verts[b as usize].pos)) {
                    mid[k] = Some(*made.entry((a.min(b), a.max(b))).or_insert_with(|| {
                        let v = middle(&verts[a as usize], &verts[b as usize]);
                        verts.push(v);
                        verts.len() as u32 - 1
                    }));
                }
            }
            match mid.iter().flatten().count() {
                0 => out.extend(t),
                1 => {
                    let k = (0..3).find(|&k| mid[k].is_some()).unwrap_or(0);
                    let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                    let m = mid[k].unwrap_or(a);
                    out.extend([a, m, c, m, b, c]);
                }
                2 => {
                    // `k` is the edge left whole.
                    let k = (0..3).find(|&k| mid[k].is_none()).unwrap_or(0);
                    let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                    let m = mid[(k + 1) % 3].unwrap_or(b);
                    let n = mid[(k + 2) % 3].unwrap_or(c);
                    out.extend([m, c, n, a, b, m, a, m, n]);
                }
                _ => {
                    let [x, y, z] = [0, 1, 2].map(|k| mid[k].unwrap_or(t[k]));
                    out.extend([t[0], x, z, x, t[1], y, z, y, t[2], x, y, z]);
                }
            }
        }
        *tris = out;
    }
}

/// The welded way: level 1's mesh with colour detail subdivided, welded by
/// position and bones, painted, and simplified with its colours as attributes.
/// None where it cannot be cut to the budget.
fn weld(subject: &Subject<'_>, lod: usize, aim: &Aim) -> Result<Option<Far>, String> {
    let &Subject {
        verts,
        reference,
        maps,
        height,
        ..
    } = subject;
    let (tri_part, count) = part_of_triangles(verts, reference);
    let parts = Parts::new(verts, reference, maps, &tri_part, count);
    let pixels = visible(verts, reference, maps, height, &parts.at);
    // Poles, bows, staffs and blades: a simplifier would break them into
    // dashes, so each is made again as a prism along its own line.
    let mut tris = Vec::new();
    let mut prisms = Vec::new();
    let (mut thin_vertices, mut thin_triangles) = (0, 0);
    for (p, (own, part)) in parts.samples.iter().zip(&parts.tris).enumerate() {
        match thin_line(own, height) {
            Some((line, radius)) => {
                let across = square(&line, radius.max(least_radius(aim, height)));
                let shape = prism(&line, across, 3, verts, part);
                thin_vertices += shape.0.len();
                thin_triangles += shape.1.len() / 3;
                prisms.push((p, shape));
            }
            None => tris.extend_from_slice(part),
        }
    }
    if thin_triangles * 3 > aim.triangles * 2 || thin_vertices * 3 > aim.vertices * 2 {
        return Ok(None);
    }
    let room = (aim.vertices - thin_vertices, aim.triangles - thin_triangles);
    let longest = 2.0 * height / JUDGED_AT[lod - 2] as f32;
    let mut fine = verts.to_vec();
    subdivide(&mut fine, &mut tris, maps, longest);

    let mut welded: Vec<ModelVertex> = Vec::new();
    let mut slot: HashMap<Weld, u32> = HashMap::new();
    let mut body = Vec::new();
    let mut sums: Vec<Sum> = Vec::new();
    let mut part_of: Vec<usize> = Vec::new();
    // The parts by the numbers they had before the poles were taken out and
    // edges split, which the seen surface is numbered by.
    let (now_part, now_parts) = part_of_triangles(&fine, &tris);
    let mut first_number = vec![None; now_parts];
    for (tri, &now) in tris.chunks_exact(3).zip(&now_part) {
        let found = (tri.iter()).find_map(|&i| parts.at.get(&fine[i as usize].pos));
        first_number[now] = first_number[now].or(found.copied());
    }
    for (tri, &now) in tris.chunks_exact(3).zip(&now_part) {
        let p = first_number[now].ok_or("a part of no number")?;
        let v = [0, 1, 2].map(|k| &fine[tri[k] as usize]);
        if degenerate([0, 1, 2].map(|k| v[k].pos)) {
            continue;
        }
        let w = [0, 1, 2].map(|k| {
            *slot
                .entry((v[k].pos, v[k].bones, v[k].weights))
                .or_insert_with(|| {
                    welded.push(*v[k]);
                    sums.push(Sum::default());
                    part_of.push(p);
                    welded.len() as u32 - 1
                })
        });
        let pos = v.map(position);
        let area = (pos[1] - pos[0]).cross(pos[2] - pos[0]).length() * 0.5;
        for k in 0..3 {
            for (near, other) in [(0.8, 0.1), (0.5, 0.25)] {
                let mut bary = [other; 3];
                bary[k] = near;
                let (look, normal) = surface(v, bary, maps);
                sums[w[k] as usize].add(&Sample {
                    pos: pos[k],
                    normal,
                    bone: v[k].bones[0],
                    part: p,
                    area,
                    look,
                });
            }
        }
        body.extend(w);
    }
    let mut attributes = Vec::with_capacity(welded.len() * 8);
    for (v, sum) in welded.iter_mut().zip(&sums) {
        let l = sum.mean();
        let own = l.own / (1.0 - l.team).max(1e-6);
        let n = sum.normal.normalize_or(Vec3::Y);
        v.normal = store_normal(n, 0);
        let srgb = |c: f32| linear_to_srgb(c.clamp(0.0, 1.0));
        let grey = if l.team > 0.0 { l.grey / l.team } else { 0.0 };
        attributes.extend([
            srgb(own.x) * (1.0 - l.team),
            srgb(own.y) * (1.0 - l.team),
            srgb(own.z) * (1.0 - l.team),
            srgb(grey) * l.team,
            l.team,
            n.x,
            n.y,
            n.z,
        ]);
    }
    let positions: Vec<[f32; 3]> = welded.iter().map(|v| position(v).to_array()).collect();
    let adapter = meshopt::VertexDataAdapter::new(bytemuck::cast_slice(&positions), 12, 0)
        .map_err(|e| e.to_string())?;
    let out = meshopt::simplify_with_attributes_and_locks(
        &body,
        &adapter,
        &attributes,
        &[0.35, 0.35, 0.35, 0.3, 0.6, 0.08, 0.08, 0.08],
        32,
        &vec![false; welded.len()],
        room.1 * 3,
        1.0,
        meshopt::SimplifyOptions::Prune | meshopt::SimplifyOptions::Permissive,
        None,
    );
    let (used, triangles) = compact(&welded, &out);
    if triangles.is_empty() || triangles.len() / 3 > room.1 || used.len() > room.0 {
        return Ok(None);
    }
    let mut mesh = Skeleton {
        vertices: (used.iter())
            .map(|&i| (welded[i as usize], part_of[i as usize]))
            .collect(),
        triangles,
        poles: vec![false; used.len()],
    };
    for (p, shape) in prisms {
        mesh.add(p, shape, true);
    }
    Ok(Some(mesh.painted(&pixels, height, aim)))
}

/// The most a channel of a far mesh's mean colour may differ from its
/// reference's, as a share of it (of 20 steps in 255 for a darker channel).
const COLOUR_SHARE: f32 = 0.04;

impl Far {
    /// Whether the mesh's mean colour stays near the reference's under a red
    /// and a blue team.
    fn colour_holds(&self) -> bool {
        [Vec3::new(0.6, 0.05, 0.05), Vec3::new(0.05, 0.1, 0.6)]
            .into_iter()
            .all(|team| {
                let (a, b) = (self.reference.drawn(team), self.shown.drawn(team));
                (0..3).all(|c| (a[c] - b[c]).abs() <= COLOUR_SHARE * a[c].max(20.0 / 255.0))
            })
    }
}

/// How far a far mesh's picture may be from level 1's: the mean colour
/// distance in steps of 255, and the share of covered pixels only one covers.
#[derive(Clone, Copy)]
struct Score {
    colour: f32,
    silhouette: f32,
}

/// The most a picked far mesh may differ, at levels 2 and 3, chosen from
/// pictures of ten unlike models. Within these, ant stripes, a rider and a
/// glass soldier still read at true size; past them a banner loses its sign,
/// a roof its tiles or a round belly goes flat. Level 3 is under half as
/// tall, where one pixel is a larger share of the outline.
const LIMITS: [Score; 2] = [
    Score {
        colour: 15.0,
        silhouette: 0.15,
    },
    Score {
        colour: 15.0,
        silhouette: 0.18,
    },
];

impl Score {
    /// The limit for a model whose textured level scores `today`: a tenth
    /// over that where it is already past `self`.
    fn or_today(self, today: Score) -> Score {
        Score {
            colour: self.colour.max(today.colour * 1.1),
            silhouette: self.silhouette.max(today.silhouette * 1.1),
        }
    }

    fn within(self, most: Score) -> bool {
        self.colour <= most.colour && self.silhouette <= most.silhouette
    }
}

/// Pictures are drawn this many times finer and box filtered down.
const FINER: usize = 4;
/// The ground behind a model and the team colour it is judged in, linear.
const GROUND: Vec3 = Vec3::new(0.09, 0.16, 0.03);
const TEAM: Vec3 = Vec3::new(0.6, 0.05, 0.05);

/// What a mesh is drawn from for a picture: the textured full mesh, or a far
/// mesh painted in its vertices.
#[derive(Clone, Copy)]
struct Model<'a> {
    verts: &'a [ModelVertex],
    tris: &'a [u32],
    maps: Option<&'a Maps>,
    coarse: bool,
}

impl Model<'_> {
    /// The linear colour at the weights `w` of triangle `t`, lit by one sun.
    fn shade(&self, t: usize, w: [f32; 3], toward: Vec3) -> Vec3 {
        let v = [0, 1, 2].map(|k| &self.verts[self.tris[t * 3 + k] as usize]);
        let (colour, mut normal) = if self.coarse {
            let mut colour = Vec3::ZERO;
            let mut normal = Vec3::ZERO;
            for k in 0..3 {
                let team = f32::from(v[k].team) / 255.0;
                let own = Vec3::from([0, 1, 2].map(|c| byte_to_linear(v[k].color[c])));
                let grey = f32::from(v[k].color[3]) / 255.0 * team;
                colour += (own * (1.0 - team) + TEAM * (grey * 1.25).min(team * 1.2)) * w[k];
                normal += stored_normal(v[k]) * w[k];
            }
            (colour, normal.normalize_or(Vec3::Y))
        } else {
            let (l, normal) = surface(v, w, self.maps);
            (l.own + TEAM * (l.grey * 1.25).min(l.team * 1.2), normal)
        };
        if normal.dot(toward) < 0.0 {
            normal = -normal;
        }
        // Towards the sun: high, a little to one side.
        let sun = Vec3::new(0.414, 0.828, 0.377);
        colour * (0.35 + 0.8 * normal.dot(sun).max(0.0))
    }
}

/// One view of `model`, `pixels` tall for its height: linear colour times
/// coverage and the coverage, over a frame given in fine pixels.
fn picture(
    model: Model<'_>,
    [right, up, toward]: [Vec3; 3],
    pixel: f32,
    corner: Vec3,
    (wide, high): (usize, usize),
) -> Vec<(Vec3, f32)> {
    let fine = pixel / FINER as f32;
    let at: Vec<Vec3> = model
        .verts
        .iter()
        .map(|v| {
            let p = position(v);
            Vec3::new(p.dot(right) / fine, p.dot(up) / fine, p.dot(toward))
        })
        .collect();
    let mut buffer = Vec::new();
    raster(
        &at,
        model.tris,
        corner,
        (wide * FINER, high * FINER),
        &mut buffer,
    );
    let share = 1.0 / (FINER * FINER) as f32;
    let mut out = vec![(Vec3::ZERO, 0.0); wide * high];
    for (i, &(_, t, w)) in buffer.iter().enumerate() {
        if t != u32::MAX {
            let (x, y) = (i % (wide * FINER) / FINER, i / (wide * FINER) / FINER);
            let cell = &mut out[y * wide + x];
            cell.0 += model.shade(t as usize, w, toward) * share;
            cell.1 += share;
        }
    }
    out
}

/// The frame that holds both models in a view: its corner in fine pixels and
/// its size in pixels.
fn frame(models: &[Model<'_>], [right, up, _]: [Vec3; 3], pixel: f32) -> (Vec3, (usize, usize)) {
    let fine = pixel / FINER as f32;
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for m in models {
        for &i in m.tris {
            let p = position(&m.verts[i as usize]);
            let at = Vec3::new(p.dot(right) / fine, p.dot(up) / fine, 0.0);
            lo = lo.min(at);
            hi = hi.max(at);
        }
    }
    let n = FINER as f32;
    let corner = Vec3::new((lo.x / n).floor() * n, (lo.y / n).floor() * n, 0.0);
    let size = |a: f32, b: f32| ((a - b) / n).ceil() as usize + 1;
    (corner, (size(hi.x, corner.x), size(hi.y, corner.y)))
}

/// A picture's pixel over the ground, in sRGB steps of 255.
fn over_ground((colour, cover): (Vec3, f32)) -> Vec3 {
    let c = colour + GROUND * (1.0 - cover);
    Vec3::from(c.to_array().map(|c| linear_to_srgb(c.clamp(0.0, 1.0)))) * 255.0
}

/// The cover of a picture after a half pixel blur, so that an edge moved by
/// part of a pixel counts for little.
fn blurred(cells: &[(Vec3, f32)], (wide, high): (usize, usize)) -> Vec<f32> {
    const SIDE: f32 = 0.125;
    let across = |of: &dyn Fn(usize) -> f32, i: usize, step: usize, k: usize, n: usize| {
        let before = if k > 0 { of(i - step) } else { 0.0 };
        let after = if k + 1 < n { of(i + step) } else { 0.0 };
        of(i) * (1.0 - 2.0 * SIDE) + (before + after) * SIDE
    };
    let rows: Vec<f32> = (0..wide * high)
        .map(|i| across(&|j| cells[j].1, i, 1, i % wide, wide))
        .collect();
    (0..wide * high)
        .map(|i| across(&|j| rows[j], i, wide, i / wide, high))
        .collect()
}

/// The mean colour of `model`'s own pixels in sRGB (0 to 1), seen as
/// [`judge`] sees it and weighted by how much of each pixel it covers.
fn seen_colour(model: Model<'_>, height: f32, pixels: usize) -> Vec3 {
    let pixel = height / pixels as f32;
    let (mut sum, mut cover) = (Vec3::ZERO, 0.0f32);
    for view in views() {
        let (corner, size) = frame(&[model], view, pixel);
        for (colour, c) in picture(model, view, pixel, corner, size) {
            if c > 0.0 {
                let own = (colour / c).to_array();
                sum += Vec3::from(own.map(|v| linear_to_srgb(v.clamp(0.0, 1.0)))) * c;
                cover += c;
            }
        }
    }
    sum / cover.max(1e-6)
}

/// Gain `far`'s vertex colours until its pictures' mean colour is
/// `reference`'s. A mean over the surface is not enough: a few vertices smear
/// black lacing into red plates, and the mix is brighter on screen than the two
/// apart.
fn match_picture(reference: Model<'_>, far: &mut Far, height: f32, pixels: usize) {
    let want = seen_colour(reference, height, pixels);
    for _ in 0..4 {
        let got = seen_colour(far.model(), height, pixels);
        let gain = [0, 1, 2].map(|c| {
            let ratio = srgb_to_linear(want[c]) / srgb_to_linear(got[c]).max(1e-4);
            ratio.clamp(0.5, 1.5)
        });
        let grey = gain[0] * 0.3 + gain[1] * 0.59 + gain[2] * 0.11;
        for (v, _) in (far.vertices.iter_mut().zip(&far.held)).filter(|(_, held)| !**held) {
            for (colour, gain) in v.color.iter_mut().zip(gain) {
                let lit = (byte_to_linear(*colour) * gain).min(1.0);
                *colour = (linear_to_srgb(lit) * 255.0).round() as u8;
            }
            v.color[3] = (f32::from(v.color[3]) * grey).round().min(255.0) as u8;
        }
    }
}

/// The pixels of a picture that belong to something at least two pixels
/// thick.
fn thick(cells: &[(Vec3, f32)], (wide, high): (usize, usize)) -> Vec<bool> {
    let on = |x: usize, y: usize| cells[y * wide + x].1 > 0.25;
    let mut out = vec![false; cells.len()];
    for y in 0..high.saturating_sub(1) {
        for x in 0..wide.saturating_sub(1) {
            if on(x, y) && on(x + 1, y) && on(x, y + 1) && on(x + 1, y + 1) {
                for i in [y * wide + x, y * wide + x + 1] {
                    out[i] = true;
                    out[i + wide] = true;
                }
            }
        }
    }
    out
}

/// The pixels on and beside something thinner than two pixels in a picture,
/// outside what is thicker. A far level draws its poles and blades wider than
/// they are, so that they stay whole, and is not judged there.
fn thin_things(cells: &[(Vec3, f32)], (wide, high): (usize, usize)) -> Vec<bool> {
    let thick = thick(cells, (wide, high));
    let thin: Vec<bool> = (0..cells.len())
        .map(|i| cells[i].1 > 0.0 && !thick[i])
        .collect();
    (0..cells.len())
        .map(|i| {
            let (x, y) = (i % wide, i / wide);
            !thick[i]
                && (y.saturating_sub(1)..(y + 2).min(high))
                    .any(|y| (x.saturating_sub(1)..(x + 2).min(wide)).any(|x| thin[y * wide + x]))
        })
        .collect()
}

/// `far`'s pictures against `reference`'s, `pixels` tall, from 8 ways round.
fn judge(reference: Model<'_>, far: Model<'_>, height: f32, pixels: usize) -> Score {
    let pixel = height / pixels as f32;
    let (mut colour, mut touched) = (0.0f32, 0u32);
    let (mut differ, mut covered) = (0.0f32, 0.0f32);
    for view in views() {
        let (corner, size) = frame(&[reference, far], view, pixel);
        let mut a = picture(reference, view, pixel, corner, size);
        let mut b = picture(far, view, pixel, corner, size);
        for (i, out) in thin_things(&a, size).into_iter().enumerate() {
            if out {
                (a[i], b[i]) = ((Vec3::ZERO, 0.0), (Vec3::ZERO, 0.0));
            }
        }
        for (x, y) in blurred(&a, size).into_iter().zip(blurred(&b, size)) {
            differ += (x - y).abs();
            covered += x.max(y);
        }
        for (a, b) in a.into_iter().zip(b) {
            if a.1 > 0.0 || b.1 > 0.0 {
                colour += ((over_ground(a) - over_ground(b)).length_squared() / 3.0).sqrt();
                touched += 1;
            }
        }
    }
    Score {
        colour: colour / touched.max(1) as f32,
        silhouette: differ / covered.max(1.0),
    }
}

/// A soldier's mesh and maps, which its far levels are made from.
pub(crate) struct Subject<'a> {
    pub name: &'a str,
    pub height: f32,
    pub verts: &'a [ModelVertex],
    /// The full mesh, and level 1's.
    pub indices: &'a [u32],
    pub reference: &'a [u32],
    pub maps: Option<&'a Maps>,
}

impl Subject<'_> {
    /// The far mesh for level `lod` (2 or 3), whose textured mesh is
    /// `textured`: of both ways' budgets, the smallest whose picture passes.
    /// None where the level stays textured.
    pub(crate) fn far_level(&self, lod: usize, textured: &[u32]) -> Result<Option<Far>, String> {
        let &Subject { name, height, .. } = self;
        if TEXTURED.iter().any(|t| t.0 == name) {
            return Ok(None);
        }
        let (i, pixels) = (lod - 2, JUDGED_AT[lod - 2]);
        // The judge draws the mesh the game would draw.
        let reference = Model {
            verts: self.verts,
            tris: self.reference,
            maps: self.maps,
            coarse: false,
        };
        let textured = Model {
            tris: textured,
            ..reference
        };
        let today = judge(reference, textured, height, pixels);
        let limit = LIMITS[i].or_today(today);
        let has = textured.tris.iter().collect::<BTreeSet<_>>().len();
        let note = |what: &str, triangles: usize, vertices: usize, score: Score, end: &str| {
            println!(
                "far {name:<24} level {lod}: {what} {triangles:>4} triangles {vertices:>4} vertices, \
                 colour {:>5.1}, silhouette {:.3}{end}",
                score.colour, score.silhouette,
            );
        };
        note("today", textured.tris.len() / 3, has, today, "");
        let parts = AIMS[i].iter().filter(|_| !WELD_ONLY.contains(&name));
        let mut ways: Vec<(bool, &Aim)> = (WELD_AIMS[i].iter().map(|a| (true, a)))
            .chain(parts.map(|a| (false, a)))
            .collect();
        ways.sort_by_key(|(_, a)| a.triangles);
        let mut tried = Vec::new();
        let mut picked = false;
        for (welds, aim) in ways {
            let far = if welds {
                weld(self, lod, aim)?
            } else {
                Some(bake(self, aim)?)
            };
            let Some(mut far) = far.filter(|f| f.vertices.len() < has) else {
                continue;
            };
            match_picture(reference, &mut far, height, pixels);
            let score = judge(reference, far.model(), height, pixels);
            let holds = far.colour_holds();
            picked = score.within(limit) && holds;
            note(
                if welds { "weld " } else { "parts" },
                far.triangles.len() / 3,
                far.vertices.len(),
                score,
                match (holds, picked) {
                    (false, _) => ", mean off",
                    (_, true) => ", taken",
                    _ => "",
                },
            );
            tried.push(far);
            if picked {
                break;
            }
        }
        if let Some(dir) = std::env::var_os("GC_FAR_SHEETS") {
            let mut models = vec![reference];
            models.extend(tried.iter().map(Far::model));
            let file = format!("{}-l{lod}.png", name.replace(' ', "-"));
            sheet(
                &std::path::Path::new(&dir).join(file),
                &models,
                height,
                pixels,
            )?;
        }
        Ok(tried.pop().filter(|_| picked))
    }
}

/// Write `models` side by side, from the front and a side, as a PNG: at true
/// size in the top rows, and three times it below.
fn sheet(
    path: &std::path::Path,
    models: &[Model<'_>],
    height: f32,
    pixels: usize,
) -> Result<(), String> {
    let pixel = height / pixels as f32;
    let view = views()[1];
    let (corner, (w, h)) = frame(models, view, pixel);
    let (w, h) = (w + 4, h + 4);
    let (wide, high) = (w * models.len() * 3, h * 4);
    let ground = over_ground((Vec3::ZERO, 0.0));
    let mut out: Vec<u8> = (0..wide * high)
        .flat_map(|_| ground.to_array().map(|c| c as u8))
        .collect();
    for (k, &m) in models.iter().enumerate() {
        let cells = picture(m, view, pixel, corner, (w - 4, h - 4));
        for (i, &cell) in cells.iter().enumerate() {
            let (x, y) = (i % (w - 4) + 2, h - 3 - i / (w - 4));
            let rgb = over_ground(cell).to_array().map(|c| c as u8);
            let mut put = |x: usize, y: usize| {
                out[(y * wide + x) * 3..][..3].copy_from_slice(&rgb);
            };
            put(k * w * 3 + x, y);
            for (dx, dy) in (0..9).map(|n| (n % 3, n / 3)) {
                put(k * w * 3 + x * 3 + dx, h + y * 3 + dy);
            }
        }
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut png = png::Encoder::new(file, wide as u32, high as u32);
    png.set_color(png::ColorType::Rgb);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()
        .and_then(|mut w| w.write_image_data(&out))
        .map_err(|e| e.to_string())
}

/// A far mesh and the colour it shows against the reference's.
pub(crate) struct Far {
    pub vertices: Vec<ModelVertex>,
    pub triangles: Vec<u32>,
    /// Which vertices hold their colour: at level 2 those of its poles,
    /// bows, staffs and blades.
    held: Vec<bool>,
    reference: Mean,
    shown: Mean,
}

impl Far {
    fn model(&self) -> Model<'_> {
        Model {
            verts: &self.vertices,
            tris: &self.triangles,
            maps: None,
            coarse: true,
        }
    }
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

    /// `tris` as a whole soldier, one tile tall, with no maps.
    fn subject<'a>(verts: &'a [ModelVertex], tris: &'a [u32]) -> Subject<'a> {
        Subject {
            name: "test",
            height: 1.0,
            verts,
            indices: tris,
            reference: tris,
            maps: None,
        }
    }

    #[test]
    fn a_far_mesh_keeps_its_budgets_its_pole_and_its_colour() {
        let (mut verts, mut tris) = (Vec::new(), Vec::new());
        let body = (Vec3::ZERO, Vec3::Y);
        tube(&mut verts, &mut tris, body, 0.2, (40, 48), 0);
        let pole = (Vec3::new(0.4, 0.0, 0.0), Vec3::new(0.4, 1.6, 0.0));
        tube(&mut verts, &mut tris, pole, 0.008, (10, 8), 1);
        for aim in AIMS.iter().map(|ladder| &ladder[1]) {
            let far = bake(&subject(&verts, &tris), aim).unwrap();
            let (v, t) = (far.vertices, far.triangles);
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

    #[test]
    fn a_welded_far_mesh_keeps_a_pole_whole_and_wide() {
        let (mut verts, mut tris) = (Vec::new(), Vec::new());
        tube(
            &mut verts,
            &mut tris,
            (Vec3::ZERO, Vec3::Y),
            0.2,
            (20, 24),
            0,
        );
        let pole = (Vec3::new(0.4, 0.0, 0.0), Vec3::new(0.4, 1.6, 0.0));
        tube(&mut verts, &mut tris, pole, 0.004, (10, 8), 1);
        for (lod, aim) in (2..).zip(WELD_AIMS.iter().map(|ladder| &ladder[0])) {
            let far = weld(&subject(&verts, &tris), lod, aim).unwrap().unwrap();
            let pole = far.vertices.iter().filter(|v| v.bones[0] == 1);
            let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
            for p in pole.map(position) {
                (lo, hi) = (lo.min(p), hi.max(p));
            }
            // The line spans the surface's samples, a little short of its ends.
            assert!(hi.y - lo.y > 1.5, "{}", hi.y - lo.y);
            assert!(
                hi.x - lo.x >= 1.49 * least_radius(aim, 1.0),
                "{}",
                hi.x - lo.x
            );
        }
    }

    #[test]
    fn every_far_mesh_in_the_model_pack_is_in_budget_and_sound() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/models.pak");
        let file = std::fs::read(path).expect("models.pak");
        let store = gc_assets::aligned_copy(&file);
        let view = &bytemuck::cast_slice::<u128, u8>(&store)[..file.len()];
        let pack = gc_assets::Pack::parse(view).expect("models.pak parses");
        let m = gc_assets::model::Models::from_pack(&pack).expect("models.pak loads");
        for r in m.models {
            for (lod, ladder) in (2..).zip(&AIMS) {
                let [first, count] = r.lods[lod];
                let tris = &m.indices[first as usize..(first + count) as usize];
                // Level 3 may draw level 2's mesh, in level 2's budget.
                let [near, many] = r.lods[2];
                let shared = *tris == m.indices[near as usize..(near + many) as usize];
                let ladder = if shared { &AIMS[0] } else { ladder };
                let welded = &WELD_AIMS[usize::from(lod == 3 && !shared)][3];
                let aim = &ladder[ladder.len() - 1];
                let most = (
                    aim.triangles.max(welded.triangles),
                    aim.vertices.max(welded.vertices),
                );
                let at = |i: u16| &m.vertices[(r.first_vertex + u32::from(i)) as usize];
                let used: BTreeSet<u16> = tris.iter().copied().collect();
                let what = format!("{} level {lod}", r.name());
                // A level no small mesh stayed close enough for is textured.
                if !at(tris[0]).is_coarse() {
                    continue;
                }
                assert!(count > 0 && tris.len() / 3 <= most.0, "{what}");
                assert!(used.len() <= most.1, "{what}: {}", used.len());
                for &i in &used {
                    let v = at(i);
                    assert!(v.is_coarse(), "{what}");
                    assert!(v.bones.iter().all(|&b| u32::from(b) < r.bones), "{what}");
                }
                for t in tris.chunks_exact(3) {
                    assert!(!degenerate([0, 1, 2].map(|k| at(t[k]).pos)), "{what}");
                }
            }
        }
    }

    #[test]
    fn a_picture_passes_a_close_far_mesh_and_refuses_a_missing_part() {
        let (mut verts, mut tris) = (Vec::new(), Vec::new());
        let body = (Vec3::ZERO, Vec3::Y);
        tube(&mut verts, &mut tris, body, 0.25, (24, 32), 0);
        let one = tris.len();
        let side = (Vec3::new(0.7, 0.0, 0.0), Vec3::new(0.7, 1.0, 0.0));
        tube(&mut verts, &mut tris, side, 0.25, (24, 32), 0);
        let reference = Model {
            verts: &verts,
            tris: &tris,
            maps: None,
            coarse: false,
        };
        let aim = &AIMS[0][0];
        let far = bake(&subject(&verts, &tris), aim).unwrap();
        for (i, &pixels) in JUDGED_AT.iter().enumerate() {
            let close = judge(reference, far.model(), 1.0, pixels);
            assert!(close.within(LIMITS[i]), "{}", close.silhouette);
            let half = Model {
                tris: &tris[..one],
                ..reference
            };
            assert!(!judge(reference, half, 1.0, pixels).within(LIMITS[i]));
        }
    }

    #[test]
    fn the_fifth_root_gives_the_srgb_curve() {
        for k in 0..=255 {
            let c = k as f32 / 255.0;
            assert!((linear_to_srgb(srgb_to_linear(c)) - c).abs() < 1e-5, "{k}");
        }
    }
}
