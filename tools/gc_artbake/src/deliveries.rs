//! Tests on deliveries made here: boxes of any shape written as glTFs with
//! their maps, checked and baked as a modeller's would be.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use gc_assets::material::{CUTOUT, SHADED, Season};
use gc_assets::model::Models;
use glam::{Vec3, Vec3Swizzles};

use crate::{Config, Options, bake_pack, check};

/// A folder of files that goes when the test ends.
pub(crate) struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("gc_delivery_{}_{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }

    /// The four levels of `look`, each `cuts` of its boxes finer.
    pub fn levels(&self, look: &str, mesh: &Mesh) {
        for (n, cuts) in [8, 4, 2, 1].into_iter().enumerate() {
            mesh.write(&self.0.join(format!("{look}_lod{n}.glb")), cuts);
        }
    }

    pub fn maps(&self, names: &[&str], side: u32) {
        for name in names {
            let file = std::fs::File::create(self.0.join(format!("{name}.png"))).unwrap();
            let mut enc = png::Encoder::new(file, side, side);
            enc.set_color(png::ColorType::Rgba);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[128, 128, 255, 255].repeat((side * side) as usize))
                .unwrap();
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Closed boxes, on one material.
#[derive(Clone, Default)]
pub(crate) struct Mesh {
    boxes: Vec<(Vec3, Vec3)>,
    /// Names of a chain of joints a tile apart; every vertex follows the
    /// first `follows` of them.
    pub joints: Vec<&'static str>,
    follows: usize,
    colour: Option<[f32; 4]>,
    /// Leave off the faces that look up.
    open: bool,
}

impl Mesh {
    pub fn of(boxes: &[[f32; 6]]) -> Mesh {
        Mesh {
            boxes: (boxes.iter())
                .map(|b| (Vec3::from_slice(&b[..3]), Vec3::from_slice(&b[3..])))
                .collect(),
            follows: 1,
            ..Mesh::default()
        }
    }

    /// Write it, each face cut `cuts` by `cuts`.
    pub fn write(&self, path: &Path, cuts: u32) {
        let (mut verts, mut indices): (Vec<[Vec3; 3]>, Vec<u32>) = (Vec::new(), Vec::new());
        for &(lo, hi) in &self.boxes {
            for face in 0..6 {
                let (axis, up) = (face / 2, face % 2 == 1);
                if self.open && axis == 1 && up {
                    continue;
                }
                let mut normal = Vec3::ZERO;
                normal[axis] = if up { 1.0 } else { -1.0 };
                let u = Vec3::AXES[(axis + 1) % 3];
                let v = normal.cross(u);
                let base = verts.len() as u32;
                for k in 0..(cuts + 1) * (cuts + 1) {
                    let s = (k % (cuts + 1)) as f32 / cuts as f32;
                    let t = (k / (cuts + 1)) as f32 / cuts as f32;
                    let unit = (normal + u * (2.0 * s - 1.0) + v * (2.0 * t - 1.0)) / 2.0 + 0.5;
                    verts.push([lo + unit * (hi - lo), normal, Vec3::new(s, t, 0.0)]);
                }
                for k in 0..cuts * cuts {
                    let a = base + k / cuts * (cuts + 1) + k % cuts;
                    let (b, c, d) = (a + 1, a + cuts + 1, a + cuts + 2);
                    indices.extend([a, b, d, a, d, c]);
                }
            }
        }
        let n = verts.len();
        let mut bin: Vec<u8> = Vec::new();
        let (mut views, mut accessors) = (String::new(), String::new());
        let mut put = |data: &[u8], count: usize, kind: &str, component: u32, more: &str| {
            let at = accessors.matches("bufferView").count();
            let comma = if at == 0 { "" } else { "," };
            let (from, len) = (bin.len(), data.len());
            write!(
                views,
                r#"{comma}{{"buffer":0,"byteOffset":{from},"byteLength":{len}}}"#
            )
            .unwrap();
            write!(
                accessors,
                r#"{comma}{{"bufferView":{at},"componentType":{component},"count":{count},"type":"{kind}"{more}}}"#
            )
            .unwrap();
            bin.extend_from_slice(data);
            at
        };
        let floats = |of: &dyn Fn(usize) -> Vec<f32>| -> Vec<u8> {
            (0..n).flat_map(of).flat_map(f32::to_le_bytes).collect()
        };
        let (lo, hi) = verts.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), v| {
            (lo.min(v[0]), hi.max(v[0]))
        });
        let bounds = format!(r#","min":{:?},"max":{:?}"#, lo.to_array(), hi.to_array());
        let list: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        put(&list, indices.len(), "SCALAR", 5125, "");
        put(
            &floats(&|k| verts[k][0].to_array().into()),
            n,
            "VEC3",
            5126,
            &bounds,
        );
        put(
            &floats(&|k| verts[k][1].to_array().into()),
            n,
            "VEC3",
            5126,
            "",
        );
        put(
            &floats(&|k| vec![verts[k][2].x, verts[k][2].y]),
            n,
            "VEC2",
            5126,
            "",
        );
        let along = |k: usize| verts[k][1].zxy().extend(1.0).to_array().into();
        put(&floats(&along), n, "VEC4", 5126, "");
        let mut holds = r#""POSITION":1,"NORMAL":2,"TEXCOORD_0":3,"TANGENT":4"#.to_string();
        if let Some(c) = self.colour {
            let at = put(&floats(&|_| c.into()), n, "VEC4", 5126, "");
            write!(holds, r#","COLOR_0":{at}"#).unwrap();
        }
        let mut nodes = r#"{"mesh":0,"name":"all"}"#.to_string();
        let mut skin = String::new();
        if !self.joints.is_empty() {
            for set in 0..self.follows.div_ceil(4) {
                let bones: Vec<u8> = (0..n)
                    .flat_map(|_| [0u8, 1, 2, 3].map(|j| j + 4 * set as u8))
                    .collect();
                let at = put(&bones, n, "VEC4", 5121, "");
                let share = |k: usize| {
                    if k < self.follows {
                        1.0 / self.follows as f32
                    } else {
                        0.0
                    }
                };
                let weights = put(
                    &floats(&|_| (0..4).map(|k| share(set * 4 + k)).collect()),
                    n,
                    "VEC4",
                    5126,
                    "",
                );
                write!(holds, r#","JOINTS_{set}":{at},"WEIGHTS_{set}":{weights}"#).unwrap();
            }
            nodes = r#"{"mesh":0,"skin":0,"name":"all"}"#.to_string();
            let count = self.joints.len();
            for (k, name) in self.joints.iter().enumerate() {
                let child = if k + 1 < count {
                    format!(r#","children":[{}]"#, k + 2)
                } else {
                    String::new()
                };
                let up = i32::from(k != 0);
                write!(
                    nodes,
                    r#",{{"name":"{name}","translation":[0,{up},0]{child}}}"#
                )
                .unwrap();
            }
            let binds: Vec<u8> = (0..count)
                .flat_map(|k| glam::Mat4::from_translation(Vec3::Y * -(k as f32)).to_cols_array())
                .flat_map(f32::to_le_bytes)
                .collect();
            let at = put(&binds, count, "MAT4", 5126, "");
            let joints: Vec<usize> = (1..=count).collect();
            skin = format!(r#","skins":[{{"joints":{joints:?},"inverseBindMatrices":{at}}}]"#);
        }
        let roots = if self.joints.is_empty() { "0" } else { "0,1" };
        let mut json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[{roots}]}}],"nodes":[{nodes}],"materials":[{{}}],"meshes":[{{"primitives":[{{"attributes":{{{holds}}},"indices":0,"material":0}}]}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{views}],"accessors":[{accessors}]{skin}}}"#,
            bin.len()
        );
        while json.len() % 4 != 0 {
            json.push(' ');
        }
        let mut out = b"glTF".to_vec();
        let words = |out: &mut Vec<u8>, w: &[usize]| {
            out.extend(w.iter().flat_map(|&w| (w as u32).to_le_bytes()));
        };
        words(&mut out, &[2, 28 + json.len() + bin.len(), json.len()]);
        out.extend(b"JSON");
        out.extend(json.bytes());
        words(&mut out, &[bin.len()]);
        out.extend(b"BIN\0");
        out.extend(bin);
        std::fs::write(path, out).unwrap();
    }
}

const BLOCK: [f32; 6] = [-0.5, 0.0, -0.5, 0.5, 1.0, 0.5];
const MAPS: [&str; 4] = ["albedo", "normal", "orm", "team"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Bake `ron`, a list of models whose `repo:` files are in `dir`.
fn bake(dir: &Folder, ron: &str) -> Result<Vec<u8>, String> {
    let mut opts = Options::new(&root());
    opts.repo_src.clone_from(&dir.0);
    let config: Config = ron::from_str(&format!("(models: [{ron}])")).map_err(|e| e.to_string())?;
    Ok(bake_pack(&config, &opts)?.0)
}

fn with(bytes: &[u8], then: impl FnOnce(&Models<'_>)) {
    crate::portraits::with_models(bytes, |m| {
        then(m);
        Ok(())
    })
    .unwrap();
}

#[test]
fn levels_made_by_hand_are_baked_as_they_are() {
    let dir = Folder::new("made");
    let mut man = Mesh::of(&[BLOCK]);
    man.joints = vec!["hips", "chest"];
    man.follows = 2;
    dir.levels("man", &man);
    // Level 2 is another shape; it still stands where the full one does.
    let mut far = Mesh::of(&[[-0.25, 0.0, -0.25, 0.25, 0.5, 0.25]]);
    far.joints = vec!["hips"];
    far.write(&dir.0.join("man_lod2.glb"), 2);
    dir.maps(&["albedo", "normal"], 1024);
    let model = r#"(name: "Man", source: "repo:man_lod0.glb", height: 2.0, made_lods: true,
        clips: {}, textures: Some((albedo: "repo:albedo.png", normal: Some("repo:normal.png"), side: 1024)))"#;
    let bytes = bake(&dir, model).unwrap();
    with(&bytes, |m| {
        let r = m.models[0];
        assert_eq!(r.lods.map(|l| l[1] / 3), [768, 192, 48, 12]);
        let top = |lod: usize| {
            let [first, count] = r.lods[lod].map(|n| n as usize);
            let level = m.indices[first..first + count].iter();
            level
                .map(|&i| m.vertices[usize::from(i)].pos[1])
                .max()
                .unwrap()
        };
        // Scaled by the full level: two tiles tall, and half of that.
        assert_eq!([0, 1, 2, 3].map(top), [8192, 8192, 4096, 8192]);
        assert!(m.vertices.iter().all(|v| v.material == 1 && !v.is_coarse()));
        assert_eq!((m.materials(), m.material(0).side), (1, 1024));
        assert_eq!(m.material(0).blocks(), m.textures.len());
    });

    // One of the parts that its files hold, by name.
    let part = |name: &str| model.replace("clips", &format!("nodes: [\"{name}\"], clips"));
    assert_eq!(bake(&dir, &part("all")).unwrap(), bytes);
    assert!(bake(&dir, &part("none")).is_err());

    // What the four files must have in common.
    let mut other = man.clone();
    other.joints = vec!["hips", "tail"];
    other.write(&dir.0.join("man_lod1.glb"), 4);
    let err = bake(&dir, model).unwrap_err();
    assert!(
        err.contains("man_lod1.glb") && err.contains("tail"),
        "{err}"
    );
    man.write(&dir.0.join("man_lod1.glb"), 9);
    let err = bake(&dir, model).unwrap_err();
    assert!(err.contains("more than lod0's 768"), "{err}");
    std::fs::remove_file(dir.0.join("man_lod1.glb")).unwrap();
    assert!(bake(&dir, model).unwrap_err().contains("man_lod1.glb"));
    let unnamed = model.replace("man_lod0.glb", "man.glb");
    assert!(bake(&dir, &unnamed).unwrap_err().contains("_lod0.glb"));
    let neither = model.replace("made_lods: true", "made_lods: false");
    assert!(bake(&dir, &neither).unwrap_err().contains("lod_triangles"));
}

#[test]
fn plants_share_their_maps_and_keep_their_shade_and_sway() {
    let dir = Folder::new("plants");
    let mut oak = Mesh::of(&[BLOCK]);
    oak.colour = Some([0.5, 0.5, 0.5, 1.0]);
    dir.levels("oak", &oak);
    dir.levels("elm", &oak);
    dir.maps(&["albedo", "albedo_autumn", "albedo_snow"], 1024);
    let textures = r#"textures: Some((albedo: "repo:albedo.png", side: 1024, cutout: true,
        shaded: true, seasons: ["Autumn", "Snow"]))"#;
    let tree = |name: &str| {
        format!(
            r#"(name: "{name}", source: "repo:{name}_lod0.glb", height: 1.0, keep_origin: true,
                made_lods: true, clips: {{}}, {textures})"#
        )
    };
    let bytes = bake(&dir, &format!("{}, {}", tree("oak"), tree("elm"))).unwrap();
    with(&bytes, |m| {
        assert_eq!((m.models.len(), m.materials()), (2, 1));
        let r = m.material(0);
        assert_eq!((r.layers(), r.flags), (5, CUTOUT | SHADED));
        assert_eq!(r.season(Season::Snow), Some(4));
        assert!(m.vertices.iter().all(|v| v.color == [128, 128, 128, 255]));
    });

    let classes = tree("oak").replace("made_lods", "detail_tile: Some(1.0), made_lods");
    assert!(bake(&dir, &classes).unwrap_err().contains("COLOR_0"));
    oak.colour = None;
    oak.write(&dir.0.join("elm_lod3.glb"), 1);
    let err = bake(&dir, &tree("elm")).unwrap_err();
    assert!(
        err.contains("elm_lod3.glb") && err.contains("COLOR_0"),
        "{err}"
    );
}

/// What the check says is wrong with `dir`, asked as a `kind`.
fn faults(game: &check::Game, dir: &Folder, kind: &str) -> String {
    let ask = check::Ask {
        kind: Some(kind.into()),
        // The boxes' own.
        triangles: Some([768, 192, 48, 12].map(|n| n * dir_boxes(dir))),
        ..check::Ask::default()
    };
    check::faults(&ask, &dir.0, game, &Options::new(&root())).join("\n")
}

/// How many boxes the full level of a test's delivery has.
fn dir_boxes(dir: &Folder) -> usize {
    let main = dir.0.file_name().unwrap().to_string_lossy();
    let src = crate::open(&dir.0.join(format!("{main}_lod3.glb"))).unwrap();
    let mesh = src.doc.meshes().next().unwrap();
    let prim = mesh.primitives().next().unwrap();
    (prim.indices().unwrap().count() / 36).max(1)
}

#[test]
fn the_check_finds_each_fault_of_a_delivery() {
    let game = check::Game::load(&root(), &Options::new(&root())).unwrap();
    let new = |name: &str, mesh: &Mesh| {
        let dir = Folder::new(name);
        let look = dir.0.file_name().unwrap().to_string_lossy().into_owned();
        dir.levels(&look, mesh);
        dir.maps(&MAPS, 1024);
        (dir, look)
    };
    let block = Mesh::of(&[BLOCK]);

    let (dir, look) = new("rock", &block);
    assert_eq!(faults(&game, &dir, "prop"), "");
    // A plant needs its shade and sway.
    let found = faults(&game, &dir, "plant");
    assert!(found.contains("COLOR_0"), "{found}");
    assert!(found.contains("no see-through texel"), "{found}");
    // Any map there is must be sound, the glass too.
    dir.maps(&["glass"], 512);
    assert!(faults(&game, &dir, "prop").contains("glass.png is 512 by 512"));
    dir.maps(&["glass"], 1024);
    std::fs::remove_file(dir.0.join("orm.png")).unwrap();
    assert!(faults(&game, &dir, "prop").contains("orm.png is missing"));
    dir.maps(&["orm"], 1024);
    let team = std::fs::read(dir.0.join("team.png")).unwrap();
    std::fs::write(dir.0.join("team.png"), &team[..team.len() / 2]).unwrap();
    assert!(faults(&game, &dir, "prop").contains("team.png can't be read"));
    dir.maps(&["team"], 1024);
    let two = dir.0.join(format!("{look}_lod2.glb"));
    let odd = dir.0.join(format!("{look}_lod02.glb"));
    std::fs::rename(&two, &odd).unwrap();
    assert!(faults(&game, &dir, "prop").contains("_lod02.glb is not named"));
    std::fs::rename(&odd, &two).unwrap();
    std::fs::remove_file(dir.0.join(format!("{look}_lod2.glb"))).unwrap();
    assert!(faults(&game, &dir, "prop").contains("_lod2.glb is missing"));
    block.write(&dir.0.join(format!("{look}_lod2.glb")), 12);
    let found = faults(&game, &dir, "prop");
    assert!(found.contains("far off its target"), "{found}");
    assert!(found.contains("more triangles than lod1"), "{found}");

    let mut open = block.clone();
    open.open = true;
    let (dir, _) = new("bucket", &open);
    assert!(faults(&game, &dir, "prop").contains("see-through"));

    let mut heavy = block.clone();
    heavy.joints = vec!["a", "b", "c", "d", "e", "f", "g", "h"];
    heavy.follows = 5;
    let (dir, _) = new("heavy", &heavy);
    let found = faults(&game, &dir, "prop");
    assert!(
        found.contains("follow more than 4 bones (up to 5)"),
        "{found}"
    );

    // Bound to a joint its skin does not have.
    let mut stray = heavy;
    stray.joints = vec!["a", "b"];
    stray.follows = 4;
    let (dir, _) = new("stray", &stray);
    let found = faults(&game, &dir, "prop");
    assert!(found.contains("follows joint 2 of a skin of 2"), "{found}");

    // A ramp's row is five tiles wide, though a ramp is a tile in the rosters.
    for (half, fits) in [(3.0, true), (3.3, false)] {
        let row = Mesh::of(&[[-half, 0.0, -0.5, half, 0.3, 0.5]]);
        let (dir, _) = new("row", &row);
        let ask = check::Ask {
            like: Some("Earth Ramp".into()),
            triangles: Some([768, 192, 48, 12]),
            ..check::Ask::default()
        };
        let found = check::faults(&ask, &dir.0, &game, &Options::new(&root())).join("\n");
        assert_eq!(!found.contains("footprint of 5 by 1"), fits, "{found}");
    }

    // Two posts and a lintel, `wide` apart.
    let gate = |wide: f32| {
        let (near, far) = (wide / 2.0, wide / 2.0 + 0.5);
        Mesh::of(&[
            [-far, 0.0, -0.3, -near, 3.0, 0.3],
            [near, 0.0, -0.3, far, 3.0, 0.3],
            [-far, 3.0, -0.3, far, 3.4, 0.3],
        ])
    };
    let (dir, _) = new("wide-gate", &gate(3.5));
    assert_eq!(faults(&game, &dir, "gate"), "");
    let (dir, _) = new("narrow-gate", &gate(2.0));
    let found = faults(&game, &dir, "gate");
    assert!(found.contains("doorway is 2.00 tiles wide"), "{found}");
}
