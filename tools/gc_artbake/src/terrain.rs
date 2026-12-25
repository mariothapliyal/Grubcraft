//! The Ultra ground textures (`assets/terrain-ultra.pak`): thirteen
//! materials of two 1,024 px BC7 layers each, and the scenery pack
//! (`assets/scenery-ultra.pak`: four rock kits and three bark kits, the same
//! format, which the renderer appends to the ground's arrays), baked from the layer images
//! `tools/ground_textures/prepare_ultra.py` writes (colour and height, then
//! normal, roughness and occlusion; the shared folder keeps them, since
//! they are 60 MB of PNG). See `gc_assets::ground` and
//! `docs/31-surface-detail.md`.
//!
//! `gc_artbake --terrain --out assets/terrain-ultra.pak` bakes them and
//! `--terrain --check` is the CI check, like the other packs' manifests: the
//! pack and `assets-src/terrain-ultra/materials.json` are compared with the
//! manifest, the shared layer images only where the folder is present.
//!
//! Mips are made here, in linear light: colour and height by averaging, normals
//! as vectors. A normal mip that comes out shorter than one has lost the
//! detail it averaged away, and that goes into the roughness mip instead
//! (Toksvig), so distant ground does not shine at the wrong angle and costs
//! the shader nothing.

use std::path::{Path, PathBuf};

use gc_assets::ground::{
    BLOCKS_PER_LAYER, EXTRA_LAYERS, FACTION_LAYERS, GROUND_SCHEMA, GroundMaterial, GroundTables,
    LAYERS, MIPS, SIDE,
};
use gc_assets::manifest::{Manifest, hash_hex};
use serde::Deserialize;

use crate::manifest::{FORMAT, Stale, manifest_path, read};
use crate::textures::{Encoding, Layer, Px, compress, load_png, mip_chain, pixels};

/// Bump when a change to this baker changes the bytes it bakes from the same
/// images, or what its manifest hashes (2: the layer images by their decoded
/// texels, not their PNG bytes).
const BAKER_VERSION: u32 = 2;

/// How much of what a normal mip lost goes into the roughness mip (squared
/// roughness gains this times the loss over the length kept).
const TOKSVIG: f32 = 0.5;

const LAYERS_RON: &str = "layers.ron";

/// One of the packs this mode bakes.
#[derive(Clone, Copy)]
pub struct Set {
    /// The roster the baker's layer images were prepared from (repo).
    config: &'static str,
    /// The folder of the layer images in the shared folder.
    shared_dir: &'static str,
    /// Materials in the pack.
    layers: usize,
    /// What the manifest calls the baker (and its flag).
    label: &'static str,
    /// The flag that bakes it.
    pub flag: &'static str,
    pub default_out: &'static str,
}

/// `assets/terrain-ultra.pak`: the thirteen ground kits.
const GROUND: Set = Set {
    config: "terrain-ultra/materials.json",
    shared_dir: "terrain-ultra",
    layers: LAYERS,
    label: "terrain",
    flag: "--terrain",
    default_out: "assets/terrain-ultra.pak",
};

/// `assets/scenery-ultra.pak`: four rock kits and three bark kits.
const SCENERY: Set = Set {
    config: "scenery-ultra/materials.json",
    shared_dir: "scenery-ultra",
    layers: EXTRA_LAYERS,
    label: "scenery",
    flag: "--scenery-ultra",
    default_out: "assets/scenery-ultra.pak",
};

/// `assets/revamp/faction-ground/faction-ground.pak`: three kits for each
/// faction's land. Like the revamp's model packs it is not in the repository.
const FACTIONS: Set = Set {
    config: "faction-ground/materials.json",
    shared_dir: "revamp/ground",
    layers: FACTION_LAYERS,
    label: "faction ground",
    flag: "--faction-ground",
    default_out: "assets/revamp/faction-ground/faction-ground.pak",
};

pub const SETS: [&Set; 3] = [&GROUND, &SCENERY, &FACTIONS];

#[derive(Deserialize)]
struct Layers {
    side: u32,
    layers: Vec<LayerConfig>,
}

#[derive(Deserialize)]
struct LayerConfig {
    name: String,
    mean: [f32; 3],
    chroma: f32,
    own: f32,
    tile: f32,
    normal: f32,
    height_k: f32,
}

/// The layer images' directory: the shared folder's `terrain-ultra` (or `scenery-ultra`).
pub fn layers_dir(shared: &Path, set: &Set) -> PathBuf {
    shared.join(set.shared_dir)
}

fn layers(dir: &Path, set: &Set) -> Result<Layers, String> {
    let path = dir.join(LAYERS_RON);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let layers: Layers = ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if layers.side != SIDE {
        return Err(format!(
            "{}: side {}, the pack's is {SIDE}",
            path.display(),
            layers.side
        ));
    }
    if layers.layers.len() != set.layers {
        return Err(format!(
            "{}: {} layers, the pack holds {}",
            path.display(),
            layers.layers.len(),
            set.layers
        ));
    }
    Ok(layers)
}

/// The hash of a layer image's decoded texels (or, for `layers.ron`, its bytes) (and its size), not of its PNG
/// bytes: another PNG encoder, or another zlib, writes different bytes for the
/// same picture, and the manifest must say "changed" only when the picture did.
pub(crate) fn image_hash(path: &Path) -> Result<String, String> {
    if path.extension().is_none_or(|e| e != "png") {
        return Ok(hash_hex(&read(path)?));
    }
    let img = load_png(path)?;
    let mut data = Vec::with_capacity(img.rgba.len() + 8);
    data.extend_from_slice(&img.width.to_le_bytes());
    data.extend_from_slice(&img.height.to_le_bytes());
    data.extend_from_slice(&img.rgba);
    Ok(hash_hex(&data))
}

/// A layer's two images, by name.
fn image_names(n: usize, name: &str) -> [String; 2] {
    [
        format!("{n:02}_{name}_a.png"),
        format!("{n:02}_{name}_b.png"),
    ]
}

fn load(path: &Path, enc: Encoding) -> Result<Layer, String> {
    let img = load_png(path)?;
    let side = SIDE as usize;
    if img.width as usize != side || img.height as usize != side {
        return Err(format!(
            "{}: {} × {} texels, must be {side} × {side}",
            path.display(),
            img.width,
            img.height
        ));
    }
    Ok(Layer {
        side,
        px: pixels(&img, enc),
    })
}

/// The mips of a normal, roughness and occlusion layer: x and y are a
/// normal's, averaged as vectors with the length lost going into roughness
/// (z is rebuilt by the shader), occlusion is averaged.
fn normal_chain(layer: Layer, mips: u32) -> Vec<(u32, Vec<u8>)> {
    let decode = |p: Px| {
        let (x, y) = (p[0] * 2.0 - 1.0, p[1] * 2.0 - 1.0);
        [x, y, (1.0 - x * x - y * y).max(0.0).sqrt()]
    };
    let mut side = layer.side;
    let mut px = layer.px;
    let mut out = Vec::new();
    for mip in 0..mips {
        out.push((
            side as u32,
            px.iter()
                .flat_map(|p| p.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8))
                .collect(),
        ));
        if mip + 1 == mips {
            break;
        }
        let half = side / 2;
        let mut next = Vec::with_capacity(half * half);
        for y in 0..half {
            for x in 0..half {
                let mut n = [0.0f32; 3];
                let (mut rough2, mut ao) = (0.0, 0.0);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = px[(y * 2 + dy) * side + x * 2 + dx];
                    let d = decode(p);
                    for c in 0..3 {
                        n[c] += d[c] * 0.25;
                    }
                    rough2 += p[2] * p[2] * 0.25;
                    ao += p[3] * 0.25;
                }
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-4);
                let lost = (1.0 - len) / len.max(0.05);
                next.push([
                    n[0] / len * 0.5 + 0.5,
                    n[1] / len * 0.5 + 0.5,
                    (rough2 + TOKSVIG * lost).min(1.0).sqrt(),
                    ao,
                ]);
            }
        }
        side = half;
        px = next;
    }
    out
}

/// Both arrays' blocks for layer `n`: its albedo and height, then its normal.
fn bake_layer(dir: &Path, n: usize, name: &str) -> Result<[Vec<[u8; 16]>; 2], String> {
    let [a, b] = image_names(n, name);
    let albedo = mip_chain(load(&dir.join(a), Encoding::Srgb)?, Encoding::Srgb, MIPS);
    let normal = normal_chain(load(&dir.join(b), Encoding::Linear)?, MIPS);
    Ok([compress(&albedo), compress(&normal)])
}

/// The pack's bytes, baked from the layer images in `dir`.
pub fn bake(dir: &Path, set: &Set) -> Result<Vec<u8>, String> {
    let cfg = layers(dir, set)?;
    // One thread a layer: a layer's BC7 encode is the slow part.
    let baked: Vec<Result<[Vec<[u8; 16]>; 2], String>> = std::thread::scope(|s| {
        let jobs: Vec<_> = cfg
            .layers
            .iter()
            .enumerate()
            .map(|(n, l)| s.spawn(move || bake_layer(dir, n, &l.name)))
            .collect();
        jobs.into_iter()
            .map(|j| {
                j.join()
                    .unwrap_or_else(|_| Err("baker thread panicked".into()))
            })
            .collect()
    });
    let baked = baked.into_iter().collect::<Result<Vec<_>, _>>()?;
    let mut tables = GroundTables::default();
    for array in 0..2 {
        for layer in &baked {
            assert_eq!(layer[array].len(), BLOCKS_PER_LAYER);
            tables.textures.extend_from_slice(&layer[array]);
        }
    }
    tables.materials = cfg
        .layers
        .iter()
        .map(|l| GroundMaterial {
            name: GroundMaterial::name_bytes(&l.name),
            mean: l.mean,
            chroma: l.chroma,
            own: l.own,
            tile: l.tile,
            normal: l.normal,
            height_k: l.height_k,
        })
        .collect();
    let mut pack = gc_assets::PackWriter::new();
    tables.write(&mut pack);
    Ok(pack.finish())
}

/// Every layer image the pack is baked from, and `layers.ron`.
fn sources(cfg: &Layers) -> Vec<String> {
    let mut all = vec![LAYERS_RON.to_string()];
    for (n, l) in cfg.layers.iter().enumerate() {
        all.extend(image_names(n, &l.name));
    }
    all
}

fn repo_config(repo_src: &Path, set: &Set) -> Result<Vec<u8>, String> {
    read(&repo_src.join(set.config))
}

pub fn run(shared: &Path, repo_src: &Path, out: &Path, set: &Set) -> Result<(), String> {
    let dir = layers_dir(shared, set);
    let bytes = bake(&dir, set)?;
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    let cfg = layers(&dir, set)?;
    let mut m = Manifest::new();
    m.set("manifest", FORMAT);
    m.set(
        "baker",
        &format!("gc_artbake {} {BAKER_VERSION}", set.label),
    );
    m.set("schema", &GROUND_SCHEMA.to_string());
    m.set("pack", &hash_hex(&bytes));
    m.set("pack_bytes", &bytes.len().to_string());
    m.set(
        &format!("source {}", set.config),
        &hash_hex(&repo_config(repo_src, set)?),
    );
    for name in sources(&cfg) {
        m.set(
            &format!("source shared:{}/{name}", set.shared_dir),
            &format!("{} not in the repo", image_hash(&dir.join(&name))?),
        );
    }
    let flag = set.flag;
    let header = format!(
        "Written by `cargo run -p gc_artbake --release -- {flag}` beside {}\n\
        and checked by `cargo run -p gc_artbake -- {flag} --check` in CI. Do not edit by hand.\n\
        Hashes are XXH3-128. Sources marked \"not in the repo\" are the layer images\n\
        tools/ground_textures/prepare_ultra.py writes into the project's shared folder ({}/),\n\
        hashed by their decoded texels (another PNG encoder writes other bytes for the same picture);\n\
        CI cannot check them, so a change to one shows only in a re-bake.",
        set.default_out.trim_start_matches("assets/"),
        set.shared_dir,
    );
    let path = manifest_path(out);
    std::fs::write(&path, m.render(&header)).map_err(|e| format!("{}: {e}", path.display()))?;
    println!(
        "wrote {} ({:.1} MB): {} materials, {SIDE} px, BC7",
        out.display(),
        bytes.len() as f64 / 1e6,
        set.layers
    );
    Ok(())
}

/// Compare the committed pack with its manifest, the config the repo holds
/// and the layer images where the shared folder has them.
pub fn check(shared: &Path, repo_src: &Path, out: &Path, set: &Set) -> Result<(), String> {
    let path = manifest_path(out);
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "{}: {e} (run `cargo run -p gc_artbake --release -- {}` to write it)",
            path.display(),
            set.flag
        )
    })?;
    let m = Manifest::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut stale = Stale::new(&m);
    stale.pack(
        out,
        format!("gc_artbake {} {BAKER_VERSION}", set.label),
        GROUND_SCHEMA,
    );
    match repo_config(repo_src, set) {
        Ok(data) => stale.expect(
            set.config,
            &format!("source {}", set.config),
            hash_hex(&data),
        ),
        Err(e) => stale.found.push(e),
    }
    let dir = layers_dir(shared, set);
    let prefix = format!("source shared:{}/", set.shared_dir);
    let (mut compared, mut unchecked) = (0, 0);
    for (key, value) in m.entries() {
        let Some(name) = key.strip_prefix(prefix.as_str()) else {
            continue;
        };
        let path = dir.join(name);
        if !path.exists() {
            unchecked += 1;
            continue;
        }
        match image_hash(&path) {
            Ok(now) => {
                compared += 1;
                let then = value.split(' ').next().unwrap_or_default();
                if now != then {
                    stale
                        .found
                        .push(format!("{name} has changed since the pack was baked"));
                }
            }
            Err(e) => stale.found.push(e),
        }
    }
    println!(
        "{}: {compared} shared sources compared, {unchecked} not checked (not in this checkout)",
        path.display()
    );
    if stale.found.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} is stale:\n  {}\nRe-bake with `cargo run -p gc_artbake --release -- {} --out {}` and commit the pack and its manifest together.",
        out.display(),
        stale.found.join("\n  "),
        set.flag,
        out.display(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layer_has_two_images_in_layer_order() {
        assert_eq!(
            image_names(3, "forest"),
            ["03_forest_a.png", "03_forest_b.png"]
        );
    }

    #[test]
    fn a_flat_normal_keeps_its_roughness_and_a_noisy_one_gains() {
        let side = 8;
        let flat = Layer {
            side,
            px: vec![[0.5, 0.5, 0.4, 0.8]; side * side],
        };
        let chain = normal_chain(flat, 2);
        assert_eq!(chain.len(), 2);
        let last = &chain[1].1;
        assert!((i32::from(last[2]) - 102).abs() <= 1, "roughness {last:?}");
        assert_eq!(last[3], 204);

        // Alternate tilts: the mip's normal is shorter, so it is rougher.
        let tilt = 0.5 + 0.5 * 0.7;
        let noisy = Layer {
            side,
            px: (0..side * side)
                .map(|i| {
                    let x = if i % 2 == 0 { tilt } else { 1.0 - tilt };
                    [x, 0.5, 0.4, 0.8]
                })
                .collect(),
        };
        let chain = normal_chain(noisy, 2);
        assert!(chain[1].1[2] > 130, "roughness {:?}", &chain[1].1[..4]);
    }
}
