//! The interface's portraits: one picture of every unit and building, drawn
//! from the baked models into `assets/portraits.png`, with the name of each
//! cell in `assets/portraits.txt`.
//!
//! `cargo run -p gc_artbake --release -- --portraits` bakes them, and with
//! `--check` it checks that neither the models, the rosters' names nor this
//! baker changed since.

mod bc7;
mod mesh;
mod raster;
mod subjects;

use std::path::{Path, PathBuf};

use gc_assets::manifest::{Manifest, hash_hex};
use gc_assets::model::{ModelTables, Models};
use glam::{Vec2, Vec3};

use crate::manifest::{FORMAT, Stale, manifest_path, read};
use raster::{Canvas, Corner, Maps, Paint, linear_rgb, luma};
use subjects::{Frame, Part, Subject, turned};

/// The side of a cell, `gc_render::PORTRAIT_SIDE`.
pub const CELL: usize = 96;
/// Cells in a row of the atlas.
const COLUMNS: usize = 16;
/// The team's cloth: a warm grey, so one picture serves every player.
const CLOTH: [u8; 3] = [172, 160, 142];

/// The model packs the game joins, in one order on every machine.
pub(crate) fn packs(assets: &Path) -> Result<Vec<PathBuf>, String> {
    let buildings = assets.join("buildings");
    let mut out: Vec<PathBuf> = std::fs::read_dir(&buildings)
        .map_err(|e| format!("{}: {e}", buildings.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "pak"))
        .collect();
    out.sort();
    out.insert(0, assets.join("models.pak"));
    Ok(out)
}

/// The model packs joined, as the game embeds them.
fn models(assets: &Path) -> Result<Vec<u8>, String> {
    let mut joined = ModelTables::default();
    for path in packs(assets)? {
        with_models(&read(&path)?, |m| {
            joined.append(m).map_err(|e| e.to_string())
        })
        .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let mut pack = gc_assets::PackWriter::new();
    joined.write(&mut pack);
    Ok(pack.finish())
}

pub(crate) fn with_models<T>(
    bytes: &[u8],
    then: impl FnOnce(&Models<'_>) -> Result<T, String>,
) -> Result<T, String> {
    with_pack(bytes, |pack| {
        then(&Models::from_pack(pack).map_err(|e| e.to_string())?)
    })
}

pub(crate) fn with_pack<T>(
    bytes: &[u8],
    then: impl FnOnce(&gc_assets::Pack<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let store = gc_assets::aligned_copy(bytes);
    let view = &bytemuck::cast_slice::<u128, u8>(&store)[..bytes.len()];
    then(&gc_assets::Pack::parse(view).map_err(|e| e.to_string())?)
}

/// The maps of material `m`, at full size.
fn maps(models: &Models<'_>, m: usize) -> Maps {
    let record = models.material(m);
    let layer = |l: usize| {
        let side = record.layer_side(l) as usize;
        let at = record.layer(l).start;
        let mut out = vec![[0; 4]; side * side];
        for (k, block) in models.textures[at..at + (side / 4) * (side / 4)]
            .iter()
            .enumerate()
        {
            let (bx, by) = (k % (side / 4) * 4, k / (side / 4) * 4);
            for (t, texel) in bc7::decode(block).into_iter().enumerate() {
                out[(by + t / 4) * side + bx + t % 4] = texel;
            }
        }
        out
    };
    Maps {
        side: record.side as usize,
        albedo: layer(0),
        shade: layer(1),
        emit: layer(2),
        emit_side: record.layer_side(2) as usize,
    }
}

/// Turned three quarters to the side and seen from a little above.
fn view(p: Vec3, (yaw, pitch): (f32, f32)) -> Vec3 {
    let p = turned(yaw)(p);
    let (s, c) = pitch.to_radians().sin_cos();
    Vec3::new(p.x, p.y * c - p.z * s, p.y * s + p.z * c)
}

/// One subject's picture, [`CELL`] a side.
fn draw(
    models: &Models<'_>,
    cache: &mut std::collections::HashMap<usize, Maps>,
    subject: &Subject,
) -> Result<Vec<[u8; 4]>, String> {
    let team = linear_rgb(subject.cloth.unwrap_or(CLOTH));
    let mut triangles: Vec<([Corner; 3], usize, Option<f32>)> = Vec::new();
    let mut head = None;
    for part in &subject.parts {
        match part {
            Part::Model { name, at, turn } => {
                let model = models
                    .by_name(name)
                    .ok_or_else(|| format!("{}: no model {name:?}", subject.name))?;
                let mesh = mesh::posed(models, model);
                head = mesh.head.zip(mesh.hips);
                let turned = turned(*turn);
                for tri in mesh.indices.chunks_exact(3) {
                    let material = match &mesh.vertices[usize::from(tri[0])] {
                        v if v.material == 0 => 0,
                        v => models.models[model].painted_with(v),
                    };
                    let corner = |i: u16| {
                        let v = &mesh.vertices[usize::from(i)];
                        let p = &mesh.posed[usize::from(i)];
                        let plain = linear_rgb([v.color[0], v.color[1], v.color[2]]);
                        let shade = luma(plain).sqrt();
                        let cloth = team * (0.45 + shade * 1.1);
                        Corner {
                            pos: turned(p.pos) + *at,
                            normal: turned(p.normal),
                            uv: Vec2::new(f32::from(v.uv[0]), f32::from(v.uv[1])) / 65535.0,
                            color: plain.lerp(cloth, f32::from(v.team) / 255.0),
                        }
                    };
                    if material > 0 {
                        cache
                            .entry(material)
                            .or_insert_with(|| maps(models, material - 1));
                    }
                    triangles.push((
                        [corner(tri[0]), corner(tri[1]), corner(tri[2])],
                        material,
                        None,
                    ));
                }
            }
            Part::Block {
                middle,
                size,
                color,
                turn,
                glow,
            } => {
                for face in subjects::block(*middle, *size, *turn) {
                    let color = linear_rgb(*color);
                    let corner = |k: usize| Corner {
                        pos: face.0[k],
                        normal: face.1,
                        uv: Vec2::ZERO,
                        color,
                    };
                    let glow = (*glow > 0.0).then_some(*glow);
                    triangles.push(([corner(0), corner(1), corner(2)], 0, glow));
                    triangles.push(([corner(0), corner(2), corner(3)], 0, glow));
                }
            }
        }
    }
    let turn = (subject.yaw, subject.pitch);
    for (corners, ..) in &mut triangles {
        for c in corners {
            c.pos = view(c.pos, turn);
            c.normal = view(c.normal, turn);
            c.color *= Vec3::from(subject.wash);
        }
    }
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for (corners, ..) in &triangles {
        for c in corners {
            low = low.min(c.pos);
            high = high.max(c.pos);
        }
    }
    let whole = (
        Vec2::new(low.x + high.x, low.y + high.y) * 0.5,
        (high.x - low.x).max(high.y - low.y) * 0.5,
    );
    let (mut middle, mut half) = match (subject.frame, head) {
        (Frame::Bust, Some((head, hips))) => {
            let torso = (head.y - hips.y).abs();
            let at = view(head, turn);
            (Vec2::new(at.x, at.y + torso * 0.10), torso * 0.69)
        }
        (Frame::Bust, None) => {
            let half = (high.y - low.y) * 0.3;
            (Vec2::new((low.x + high.x) * 0.5, high.y - half), half)
        }
        (Frame::Whole, _) => whole,
    };
    middle += Vec2::from(subject.shift) * half;
    half *= subject.zoom;
    let mut canvas = Canvas::new(CELL, middle, half * 1.04);
    for (corners, material, glow) in &triangles {
        let paint = match (glow, cache.get(material)) {
            (Some(g), _) => Paint::Glow(*g),
            (None, Some(maps)) if *material > 0 => Paint::Textured {
                maps,
                team,
                wash: Vec3::from(subject.wash),
            },
            _ => Paint::Plain,
        };
        canvas.triangle(corners, &paint);
    }
    canvas.pips(subject.level);
    Ok(canvas.finish())
}

/// The list beside the atlas: a line a cell, its name and its model.
fn list_of(subjects: &[Subject]) -> String {
    (subjects.iter())
        .map(|s| format!("{}\t{}\n", s.name, s.model))
        .collect()
}

/// The atlas's PNG.
fn render(root: &Path, subjects: &[Subject]) -> Result<Vec<u8>, String> {
    let pack = models(&root.join("assets"))?;
    let rows = subjects.len().div_ceil(COLUMNS);
    let width = COLUMNS * CELL;
    let mut atlas = vec![0u8; width * rows * CELL * 4];
    with_models(&pack, |models| {
        let mut cache = Default::default();
        for (n, subject) in subjects.iter().enumerate() {
            let picture = draw(models, &mut cache, subject)?;
            let (x, y) = (n % COLUMNS * CELL, n / COLUMNS * CELL);
            for (row, line) in picture.chunks_exact(CELL).enumerate() {
                let at = ((y + row) * width + x) * 4;
                atlas[at..at + CELL * 4].copy_from_slice(line.as_flattened());
            }
        }
        Ok(())
    })?;
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width as u32, (rows * CELL) as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Best);
    encoder.set_adaptive_filter(png::AdaptiveFilterType::Adaptive);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&atlas).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// What the manifest says: the atlas and its list, and all they were made
/// from.
fn facts(root: &Path, png: &[u8], list: &str) -> Result<Manifest, String> {
    let code = [
        include_str!("mod.rs"),
        include_str!("bc7.rs"),
        include_str!("mesh.rs"),
        include_str!("raster.rs"),
        include_str!("subjects.rs"),
        include_str!("subjects/built.rs"),
    ]
    .concat()
    .replace("\r\n", "\n");
    let mut m = Manifest::new();
    m.set("manifest", FORMAT);
    m.set("pack", &hash_hex(png));
    m.set("pack_bytes", &png.len().to_string());
    m.set("list", &hash_hex(list.as_bytes()));
    m.set("code", &hash_hex(code.as_bytes()));
    let assets = root.join("assets");
    for path in packs(&assets)? {
        let name = path.strip_prefix(&assets).unwrap_or(&path);
        let name = name.display().to_string().replace('\\', "/");
        m.set(&format!("source {name}"), &hash_hex(&read(&path)?));
    }
    Ok(m)
}

pub fn run(root: &Path, out: &Path) -> Result<(), String> {
    let subjects = subjects::all(&root.join("data"))?;
    let png = render(root, &subjects)?;
    let list = list_of(&subjects);
    let header = "Written by `cargo run -p gc_artbake --release -- --portraits` beside portraits.png\n\
        and checked by the same with `--check`. Do not edit by hand. Hashes are XXH3-128.";
    let manifest = facts(root, &png, &list)?.render(header);
    for (path, bytes) in [
        (out.to_path_buf(), png.as_slice()),
        (out.with_extension("txt"), list.as_bytes()),
        (manifest_path(out), manifest.as_bytes()),
    ] {
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    println!(
        "wrote {} ({} KB): {} pictures",
        out.display(),
        png.len() / 1024,
        subjects.len()
    );
    Ok(())
}

/// Check the committed atlas and its list against their manifest and the
/// rosters, without drawing: another machine's maths library may round a
/// pixel the other way, so a fresh bake there need not be these bytes.
pub fn check(root: &Path, out: &Path) -> Result<(), String> {
    let text = |path: &Path| {
        let text =
            String::from_utf8(read(path)?).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok::<_, String>(text.replace("\r\n", "\n"))
    };
    let path = manifest_path(out);
    let then = Manifest::parse(&text(&path)?).map_err(|e| format!("{}: {e}", path.display()))?;
    let list = list_of(&subjects::all(&root.join("data"))?);
    let now = facts(root, &read(out)?, &list)?;
    let mut stale = Stale::new(&then);
    for (key, value) in now.entries() {
        stale.expect(key, key, value.to_string());
    }
    for (key, _) in then.entries().filter(|(key, _)| now.get(key).is_none()) {
        stale
            .found
            .push(format!("{key} is in the manifest but is no more"));
    }
    let beside = out.with_extension("txt");
    if text(&beside)? != list {
        stale
            .found
            .push(format!("{} is not the rosters' names", beside.display()));
    }
    if stale.found.is_empty() {
        println!("{}: up to date", out.display());
        return Ok(());
    }
    Err(format!(
        "{} is stale:\n  {}\nBake again with `cargo run -p gc_artbake --release -- --portraits` and commit the picture, its list and its manifest together.",
        out.display(),
        stale.found.join("\n  "),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two bakes of the same sources are the same bytes.
    #[test]
    fn a_picture_is_drawn_the_same_every_time() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let pack = models(&root.join("assets")).unwrap();
        let subjects = subjects::all(&root.join("data")).unwrap();
        with_models(&pack, |models| {
            let one = draw(models, &mut Default::default(), &subjects[0])?;
            let two = draw(models, &mut Default::default(), &subjects[0])?;
            assert_eq!(one, two);
            assert!(one.iter().filter(|p| p[3] == 255).count() > CELL * CELL / 5);
            assert_eq!(one[0][3], 0, "the ground is clear");
            Ok(())
        })
        .unwrap();
    }
}
