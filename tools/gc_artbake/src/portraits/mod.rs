//! The interface's portraits: one picture of every unit and building, drawn
//! from the baked models into `assets/portraits.png`, with the name of each
//! cell in `assets/portraits.txt`.
//!
//! `cargo run -p gc_artbake --release -- --portraits` bakes them, and with
//! `--check` it checks that neither the models, the rosters' names nor this
//! baker changed since.

pub mod bc7;
mod mesh;
mod raster;
mod subjects;

use std::path::{Path, PathBuf};

use gc_assets::manifest::{Manifest, hash_hex};
use gc_assets::model::{BLOCKS_PER_LAYER, BLOCKS_PER_MATERIAL, ModelTables, Models, TEXTURE_SIZE};
use glam::{Vec2, Vec3};

use crate::manifest::{Stale, manifest_path, read};
use raster::{Canvas, Corner, Maps, Paint, linear_rgb};
use subjects::{Frame, Part, Subject};

/// The side of a cell, `gc_render::PORTRAIT_SIDE`.
pub const CELL: usize = 96;
/// Cells in a row of the atlas.
const COLUMNS: usize = 16;
/// The team's cloth: a warm grey, so one picture serves every player.
const CLOTH: [u8; 3] = [172, 160, 142];

/// The model packs joined, as the game embeds them.
fn models(assets: &Path) -> Result<(Vec<u8>, Vec<PathBuf>), String> {
    let mut packs = vec![assets.join("models.pak")];
    let buildings = assets.join("buildings");
    let mut more: Vec<PathBuf> = std::fs::read_dir(&buildings)
        .map_err(|e| format!("{}: {e}", buildings.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "pak"))
        .collect();
    more.sort();
    packs.extend(more);
    let mut joined = ModelTables::default();
    for path in &packs {
        with_models(&read(path)?, |m| {
            joined.append(m).map_err(|e| e.to_string())
        })
        .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let mut pack = gc_assets::PackWriter::new();
    joined.write(&mut pack);
    Ok((pack.finish(), packs))
}

fn with_models<T>(
    bytes: &[u8],
    then: impl FnOnce(&Models<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let store = gc_assets::aligned_copy(bytes);
    let view = &bytemuck::cast_slice::<u128, u8>(&store)[..bytes.len()];
    let pack = gc_assets::Pack::parse(view).map_err(|e| e.to_string())?;
    then(&Models::from_pack(&pack).map_err(|e| e.to_string())?)
}

/// The maps of material `m`, at full size.
fn maps(models: &Models<'_>, m: usize) -> Maps {
    let side = TEXTURE_SIZE as usize;
    let layer = |l: usize| {
        let at = m * BLOCKS_PER_MATERIAL + l * BLOCKS_PER_LAYER;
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
        side,
        albedo: layer(0),
        shade: layer(1),
        emit: layer(2),
    }
}

/// Turned three quarters to the side and seen from a little above.
fn view(p: Vec3, (yaw, pitch): (f32, f32)) -> Vec3 {
    let (s, c) = yaw.to_radians().sin_cos();
    let p = Vec3::new(p.x * c + p.z * s, p.y, p.z * c - p.x * s);
    let (s, c) = pitch.to_radians().sin_cos();
    Vec3::new(p.x, p.y * c - p.z * s, p.y * s + p.z * c)
}

/// One subject's picture, [`CELL`] a side.
fn draw(
    models: &Models<'_>,
    cache: &mut std::collections::HashMap<u8, Maps>,
    subject: &Subject,
) -> Result<Vec<[u8; 4]>, String> {
    let team = linear_rgb(subject.cloth.unwrap_or(CLOTH));
    let mut triangles: Vec<([Corner; 3], u8, Option<f32>)> = Vec::new();
    let mut head = None;
    for part in &subject.parts {
        match part {
            Part::Model { name, at, turn } => {
                let model = models
                    .by_name(name)
                    .ok_or_else(|| format!("{}: no model {name:?}", subject.name))?;
                let mesh = mesh::posed(models, model);
                head = mesh.head.zip(mesh.hips);
                let (s, c) = turn.to_radians().sin_cos();
                let turned = |p: Vec3| Vec3::new(p.x * c + p.z * s, p.y, p.z * c - p.x * s);
                for tri in mesh.indices.chunks_exact(3) {
                    let material = mesh.vertices[usize::from(tri[0])].material;
                    let corner = |i: u16| {
                        let v = &mesh.vertices[usize::from(i)];
                        let p = &mesh.posed[usize::from(i)];
                        let plain = linear_rgb([v.color[0], v.color[1], v.color[2]]);
                        let shade = plain.dot(Vec3::new(0.3, 0.59, 0.11)).sqrt();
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
                            .or_insert_with(|| maps(models, usize::from(material) - 1));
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

/// The atlas's PNG and its list of names.
fn render(root: &Path) -> Result<(Vec<u8>, String), String> {
    let subjects = subjects::all(&root.join("data"))?;
    let (pack, _) = models(&root.join("assets"))?;
    let rows = subjects.len().div_ceil(COLUMNS);
    let width = COLUMNS * CELL;
    let mut atlas = vec![0u8; width * rows * CELL * 4];
    let mut names = String::new();
    with_models(&pack, |models| {
        let mut cache = Default::default();
        for (n, subject) in subjects.iter().enumerate() {
            let picture = draw(models, &mut cache, subject)?;
            let (x, y) = (n % COLUMNS * CELL, n / COLUMNS * CELL);
            for (row, line) in picture.chunks_exact(CELL).enumerate() {
                let at = ((y + row) * width + x) * 4;
                atlas[at..at + CELL * 4].copy_from_slice(line.as_flattened());
            }
            names += &format!("{}\t{}\n", subject.name, subject.model);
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
    Ok((out, names))
}

/// Bump when the manifest's rows change.
const BAKER_VERSION: u32 = 1;

/// The manifest rows that say what the pictures were made from.
fn made_from(root: &Path) -> Result<Vec<(String, String)>, String> {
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
    let mut rows = vec![("code".to_string(), hash_hex(code.as_bytes()))];
    let assets = root.join("assets");
    for path in models(&assets)?.1 {
        let name = path.strip_prefix(&assets).unwrap_or(&path);
        rows.push((
            format!("source {}", name.display().to_string().replace('\\', "/")),
            hash_hex(&read(&path)?),
        ));
    }
    let mut names = String::new();
    for s in subjects::all(&root.join("data"))? {
        names += &format!("{}\t{}\n", s.name, s.model);
    }
    rows.push(("names".to_string(), hash_hex(names.as_bytes())));
    Ok(rows)
}

pub fn run(root: &Path, out: &Path) -> Result<(), String> {
    let (png, names) = render(root)?;
    std::fs::write(out, &png).map_err(|e| format!("{}: {e}", out.display()))?;
    let list = out.with_extension("txt");
    std::fs::write(&list, &names).map_err(|e| format!("{}: {e}", list.display()))?;
    let mut m = Manifest::new();
    m.set("manifest", crate::manifest::FORMAT);
    m.set("baker", &format!("gc_artbake portraits {BAKER_VERSION}"));
    m.set("schema", "1");
    m.set("pack", &hash_hex(&png));
    m.set("pack_bytes", &png.len().to_string());
    m.set("list", &hash_hex(names.as_bytes()));
    for (key, value) in made_from(root)? {
        m.set(&key, &value);
    }
    let header = "Written by `cargo run -p gc_artbake --release -- --portraits` beside portraits.png\n\
        and checked by the same with `--check`. Do not edit by hand. Hashes are XXH3-128.";
    let path = manifest_path(out);
    std::fs::write(&path, m.render(header)).map_err(|e| format!("{}: {e}", path.display()))?;
    println!(
        "wrote {} ({} KB): {} pictures",
        out.display(),
        png.len() / 1024,
        names.lines().count()
    );
    Ok(())
}

/// Check the committed pictures against their manifest, without drawing.
pub fn check(root: &Path, out: &Path) -> Result<(), String> {
    let path = manifest_path(out);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let m = Manifest::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut stale = Stale::new(&m);
    stale.pack(out, format!("gc_artbake portraits {BAKER_VERSION}"), 1);
    let list = std::fs::read_to_string(out.with_extension("txt")).unwrap_or_default();
    stale.expect(
        "portraits.txt hash",
        "list",
        hash_hex(list.replace("\r\n", "\n").as_bytes()),
    );
    for (key, value) in made_from(root)? {
        stale.expect(&key.clone(), &key, value);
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
        let (pack, _) = models(&root.join("assets")).unwrap();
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
