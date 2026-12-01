//! The Ultra detail pack (`assets/detail-ultra.pak`, schema 2 of
//! `gc_assets::detail`): the fifteen surface classes of `assets/detail.pak` at
//! 512 px, real CC0 sets for ten of them and `scripts/gen_detail.py --ultra`
//! for the rest, and a class map for each soldier material. Baked from the
//! images `tools/ground_textures/prepare_detail_ultra.py` and
//! `scripts/gen_detail.py --ultra` write into the shared folder's
//! `detail-ultra/` (`<class>_d.png`, `<class>_n.png`, `classes.ron`, and
//! `units/NN.png` from `tools/ground_textures/unit_classes.py`). See
//! `docs/31-surface-detail.md`.
//!
//! `gc_artbake --detail-ultra --out assets/detail-ultra.pak` bakes it and
//! `--detail-ultra --check` is the CI check, like the ground pack's: the
//! pack and `assets-src/detail-ultra/materials.json` are compared with the
//! manifest, the shared images only where the folder is present.
//!
//! The albedo layer's mips are plain averages. The relief layer's are made
//! here: the tilt (x and y) is averaged as plain values, so it flattens with
//! distance as the Standard pack's does, and the length the averaged normals
//! lose goes into the roughness change (Toksvig), so a far wall is duller and
//! not shinier: it costs the shader nothing.

use std::path::{Path, PathBuf};

use gc_assets::detail::{
    ClassParams, DetailClass, DetailTables, ULTRA_SCHEMA, ULTRA_SIZE, UNIT_SIZE, UltraTables,
    blocks_per_layer, mips_of,
};
use gc_assets::manifest::{Manifest, hash_hex};
use serde::Deserialize;

use crate::manifest::{FORMAT, Stale, manifest_path, read};
use crate::terrain::image_hash;
use crate::textures::{Encoding, Layer, Px, compress, load_png, mip_chain, pixels};

/// Bump when a change to this baker changes the bytes it bakes from the same
/// images.
const BAKER_VERSION: u32 = 1;

/// How much of what a normal mip lost goes into the roughness change.
const TOKSVIG: f32 = 0.5;

pub const DEFAULT_OUT: &str = "assets/detail-ultra.pak";
pub const CONFIG: &str = "detail-ultra/materials.json";
const SHARED_DIR: &str = "detail-ultra";
const CLASSES_RON: &str = "classes.ron";

#[derive(Deserialize)]
struct Classes {
    side: u32,
    unit_maps: usize,
    classes: Vec<ClassConfig>,
}

#[derive(Deserialize)]
struct ClassConfig {
    name: String,
    depth: f32,
    rows: f32,
    phase: f32,
    jitter: f32,
    vary: f32,
    normal: f32,
    unit_tiles: f32,
}

pub fn images_dir(shared: &Path) -> PathBuf {
    shared.join(SHARED_DIR)
}

fn classes(dir: &Path) -> Result<Classes, String> {
    let path = dir.join(CLASSES_RON);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let cfg: Classes = ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if cfg.side != ULTRA_SIZE {
        return Err(format!(
            "{}: side {}, the pack's is {ULTRA_SIZE}",
            path.display(),
            cfg.side
        ));
    }
    let names: Vec<&str> = cfg.classes.iter().map(|c| c.name.as_str()).collect();
    let want: Vec<&str> = DetailClass::ALL.iter().map(|c| c.name()).collect();
    if names != want {
        return Err(format!(
            "{}: classes {names:?}, the pack's are {want:?}",
            path.display()
        ));
    }
    Ok(cfg)
}

fn unit_name(n: usize) -> String {
    format!("units/{n:02}.png")
}

/// Every image the pack is baked from, and `classes.ron`.
fn sources(cfg: &Classes) -> Vec<String> {
    let mut all = vec![CLASSES_RON.to_string()];
    for c in &cfg.classes {
        all.push(format!("{}_d.png", c.name));
        all.push(format!("{}_n.png", c.name));
    }
    all.extend((0..cfg.unit_maps).map(unit_name));
    all
}

fn load(path: &Path) -> Result<Layer, String> {
    let img = load_png(path)?;
    let side = ULTRA_SIZE as usize;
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
        px: pixels(&img, Encoding::Linear),
    })
}

/// The mips of a relief layer (see the module's notes), as side and RGBA8
/// texels. Each level keeps the mean normal's three components and the mean
/// roughness change and height, so every level is the mean of the base
/// texels it covers, and the shortening of the mean normal is read from it.
fn relief_chain(layer: Layer, mips: u32) -> Vec<(u32, Vec<u8>)> {
    // x, y, z, roughness change (-0.5 to 0.5), height
    type Acc = [f32; 5];
    let mut side = layer.side;
    let mut level: Vec<Acc> = layer
        .px
        .iter()
        .map(|p: &Px| {
            let (x, y) = (p[0] * 2.0 - 1.0, p[1] * 2.0 - 1.0);
            [
                x,
                y,
                (1.0 - x * x - y * y).max(0.0).sqrt(),
                p[2] - 0.5,
                p[3],
            ]
        })
        .collect();
    let mut out = Vec::new();
    for mip in 0..mips {
        out.push((
            side as u32,
            level
                .iter()
                .flat_map(|a| {
                    let len = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-4);
                    let lost = (1.0 - len) / len.max(0.05);
                    let rough = a[3] + TOKSVIG * lost;
                    [a[0] * 0.5 + 0.5, a[1] * 0.5 + 0.5, rough + 0.5, a[4]]
                        .map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
                })
                .collect(),
        ));
        if mip + 1 == mips {
            break;
        }
        let half = side / 2;
        let mut next = Vec::with_capacity(half * half);
        for y in 0..half {
            for x in 0..half {
                let mut sum = [0.0f32; 5];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let a = level[(y * 2 + dy) * side + x * 2 + dx];
                    for c in 0..5 {
                        sum[c] += a[c] * 0.25;
                    }
                }
                next.push(sum);
            }
        }
        side = half;
        level = next;
    }
    out
}

/// A class's two layers' blocks: albedo and cavity, then relief.
fn bake_class(dir: &Path, name: &str) -> Result<[Vec<[u8; 16]>; 2], String> {
    let mips = mips_of(ULTRA_SIZE);
    let albedo = mip_chain(
        load(&dir.join(format!("{name}_d.png")))?,
        Encoding::Linear,
        mips,
    );
    let relief = relief_chain(load(&dir.join(format!("{name}_n.png")))?, mips);
    Ok([compress(&albedo), compress(&relief)])
}

/// The class map of material `n`: the PNG's red channel.
fn unit_map(dir: &Path, n: usize) -> Result<Vec<u8>, String> {
    let path = dir.join(unit_name(n));
    let img = load_png(&path)?;
    let side = UNIT_SIZE as usize;
    if img.width as usize != side || img.height as usize != side {
        return Err(format!(
            "{}: {} × {} texels, must be {side} × {side}",
            path.display(),
            img.width,
            img.height
        ));
    }
    Ok(img.rgba.chunks_exact(4).map(|p| p[0]).collect())
}

/// The pack's bytes, baked from the images in `dir`.
pub fn bake(dir: &Path) -> Result<Vec<u8>, String> {
    let cfg = classes(dir)?;
    // One thread a class: the BC7 encode is the slow part.
    let baked: Vec<Result<[Vec<[u8; 16]>; 2], String>> = std::thread::scope(|s| {
        let jobs: Vec<_> = cfg
            .classes
            .iter()
            .map(|c| s.spawn(move || bake_class(dir, &c.name)))
            .collect();
        jobs.into_iter()
            .map(|j| {
                j.join()
                    .unwrap_or_else(|_| Err("baker thread panicked".into()))
            })
            .collect()
    });
    let mut tables = DetailTables::default();
    for class in baked {
        let class = class?;
        for layer in class {
            assert_eq!(layer.len(), blocks_per_layer(ULTRA_SIZE));
            tables.textures.extend_from_slice(&layer);
        }
    }
    let mut unit_classes = Vec::new();
    for n in 0..cfg.unit_maps {
        unit_classes.extend(unit_map(dir, n)?);
    }
    tables.ultra = Some(UltraTables {
        side: ULTRA_SIZE,
        layers_per_class: 2,
        params: cfg
            .classes
            .iter()
            .map(|c| ClassParams {
                depth: c.depth,
                rows: c.rows,
                phase: c.phase,
                jitter: c.jitter,
                vary: c.vary,
                normal: c.normal,
                unit_tiles: c.unit_tiles,
                reserved: 0.0,
            })
            .collect(),
        unit_side: if cfg.unit_maps == 0 { 0 } else { UNIT_SIZE },
        unit_classes,
    });
    let mut pack = gc_assets::PackWriter::new();
    tables.write(&mut pack);
    Ok(pack.finish())
}

/// How many materials the soldier model pack beside `out` (`models.pak`) has,
/// or `None` when it is not there. The class maps are numbered by it: the
/// shader reads the map of material `n` for the model pack's material `n`, so
/// the two counts must be equal (and `unit_classes.py` must list the materials
/// in the order `gc_artbake` bakes them, which only a re-bake of both shows).
fn soldier_materials(out: &Path) -> Result<Option<usize>, String> {
    let path = out.with_file_name("models.pak");
    let Ok(bytes) = std::fs::read(&path) else {
        return Ok(None);
    };
    let mut store = vec![0u128; bytes.len().div_ceil(16)];
    bytemuck::cast_slice_mut::<u128, u8>(&mut store)[..bytes.len()].copy_from_slice(&bytes);
    let view = &bytemuck::cast_slice::<u128, u8>(&store)[..bytes.len()];
    let pack = gc_assets::Pack::parse(view).map_err(|e| format!("{}: {e}", path.display()))?;
    let models = gc_assets::model::Models::from_pack(&pack)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(models.materials()))
}

/// The error for a class map count that is not the model pack's material
/// count.
fn unit_map_mismatch(maps: usize, out: &Path) -> Result<(), String> {
    match soldier_materials(out)? {
        Some(materials) if materials != maps => Err(format!(
            "{maps} unit class maps but models.pak has {materials} materials: the maps are \
             numbered by material, so a textured model added to or taken out of \
             assets-src/models.ron needs unit_classes.py run again and the pack re-baked"
        )),
        _ => Ok(()),
    }
}

fn repo_config(repo_src: &Path) -> Result<Vec<u8>, String> {
    read(&repo_src.join(CONFIG))
}

pub fn run(shared: &Path, repo_src: &Path, out: &Path) -> Result<(), String> {
    let dir = images_dir(shared);
    let bytes = bake(&dir)?;
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    let cfg = classes(&dir)?;
    unit_map_mismatch(cfg.unit_maps, out)?;
    let mut m = Manifest::new();
    m.set("manifest", FORMAT);
    m.set("baker", &format!("gc_artbake detail-ultra {BAKER_VERSION}"));
    m.set("schema", &ULTRA_SCHEMA.to_string());
    m.set("pack", &hash_hex(&bytes));
    m.set("pack_bytes", &bytes.len().to_string());
    m.set(
        &format!("source {CONFIG}"),
        &hash_hex(&repo_config(repo_src)?),
    );
    for name in sources(&cfg) {
        m.set(
            &format!("source shared:{SHARED_DIR}/{name}"),
            &format!("{} not in the repo", image_hash(&dir.join(&name))?),
        );
    }
    let header = "Written by `cargo run -p gc_artbake --release -- --detail-ultra` beside detail-ultra.pak\n\
        and checked by `cargo run -p gc_artbake -- --detail-ultra --check` in CI. Do not edit by hand.\n\
        Hashes are XXH3-128. Sources marked \"not in the repo\" are the images\n\
        tools/ground_textures/prepare_detail_ultra.py, scripts/gen_detail.py --ultra and\n\
        tools/ground_textures/unit_classes.py write into the project's shared folder (detail-ultra/),\n\
        hashed by their decoded texels (another PNG encoder writes other bytes for the same picture);\n\
        CI cannot check them, so a change to one shows only in a re-bake.";
    let path = manifest_path(out);
    std::fs::write(&path, m.render(header)).map_err(|e| format!("{}: {e}", path.display()))?;
    println!(
        "wrote {} ({:.1} MB): {} classes, {ULTRA_SIZE} px, BC7, {} unit class maps",
        out.display(),
        bytes.len() as f64 / 1e6,
        cfg.classes.len(),
        cfg.unit_maps
    );
    Ok(())
}

/// Compare the committed pack with its manifest, the config the repo holds
/// and the images where the shared folder has them.
pub fn check(shared: &Path, repo_src: &Path, out: &Path) -> Result<(), String> {
    let path = manifest_path(out);
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "{}: {e} (run `cargo run -p gc_artbake --release -- --detail-ultra` to write it)",
            path.display()
        )
    })?;
    let m = Manifest::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut stale = Stale::new(&m);
    stale.pack(
        out,
        format!("gc_artbake detail-ultra {BAKER_VERSION}"),
        ULTRA_SCHEMA,
    );
    match repo_config(repo_src) {
        Ok(data) => stale.expect(CONFIG, &format!("source {CONFIG}"), hash_hex(&data)),
        Err(e) => stale.found.push(e),
    }
    if let Err(e) = std::fs::read(out)
        .map_err(|e| format!("{}: {e}", out.display()))
        .and_then(|bytes| {
            let mut store = vec![0u128; bytes.len().div_ceil(16)];
            bytemuck::cast_slice_mut::<u128, u8>(&mut store)[..bytes.len()].copy_from_slice(&bytes);
            let view = &bytemuck::cast_slice::<u128, u8>(&store)[..bytes.len()];
            let pack = gc_assets::Pack::parse(view).map_err(|e| e.to_string())?;
            let detail = gc_assets::detail::Detail::from_pack(&pack).map_err(|e| e.to_string())?;
            unit_map_mismatch(detail.unit_maps(), out)
        })
    {
        stale.found.push(e);
    }
    let dir = images_dir(shared);
    let prefix = format!("source shared:{SHARED_DIR}/");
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
        "{} is stale:\n  {}\nRe-bake with `cargo run -p gc_artbake --release -- --detail-ultra --out {}` and commit the pack and its manifest together.",
        out.display(),
        stale.found.join("\n  "),
        out.display(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_relief_keeps_its_roughness_and_a_noisy_one_gains() {
        let side = 8;
        let flat = Layer {
            side,
            px: vec![[0.5, 0.5, 0.5, 0.25]; side * side],
        };
        let chain = relief_chain(flat, 2);
        assert_eq!(chain.len(), 2);
        let last = &chain[1].1;
        assert!((i32::from(last[2]) - 128).abs() <= 1, "roughness {last:?}");
        assert!((i32::from(last[3]) - 64).abs() <= 1);

        // Alternate tilts: the mean normal is shorter, so it is rougher, and
        // the tilt that is left flattens as plain values do.
        let tilt = 0.5 + 0.5 * 0.7;
        let noisy = Layer {
            side,
            px: (0..side * side)
                .map(|i| {
                    let x = if i % 2 == 0 { tilt } else { 1.0 - tilt };
                    [x, 0.5, 0.5, 0.5]
                })
                .collect(),
        };
        let chain = relief_chain(noisy, 2);
        let last = &chain[1].1;
        assert!(last[2] > 150, "roughness {last:?}");
        assert!((i32::from(last[0]) - 128).abs() <= 1, "tilt {last:?}");
    }

    #[test]
    fn the_unit_maps_are_numbered_in_material_order() {
        assert_eq!(unit_name(3), "units/03.png");
        assert_eq!(unit_name(54), "units/54.png");
    }
}
