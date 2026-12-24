//! `gc_artbake --check-model DIR`: whether a delivered model is fit to bake,
//! before anyone wires it into the game (docs/52-model-deliveries.md).
//!
//! A delivery is a folder: `<model>_lod0.glb` to `<model>_lod3.glb` with the
//! maps they are painted with. Other looks of the same model (building
//! stages, a damaged state, collapse pieces) are more sets of four levels
//! beside them. It fails a delivery for missing files, joints that are not
//! the current model's, more than four weights a vertex, triangle counts far
//! off their target, holes, and a gate too narrow for the largest unit, and
//! for whatever else the baker or the game would refuse.

mod clearance;
mod holes;
mod maps;
mod subject;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gc_assets::model::{BONES_PER_VERTEX, LODS};
use glam::Vec3;

use crate::gather::{Bones, Colours, gather, gather_level};
use crate::{MOST_VERTICES, Options, ROOM, Skeleton, Source, Vert, open};
pub(crate) use subject::Game;
use subject::{Kind, Subject};

/// What the command line asks of the check.
#[derive(Default)]
pub(crate) struct Ask {
    pub dirs: Vec<PathBuf>,
    /// `--kind`: what the model is, where its folder's name does not say.
    pub kind: Option<String>,
    /// `--like`: the game's model it replaces, by name.
    pub like: Option<String>,
    /// `--triangles`: its own targets, for a model much bigger or smaller
    /// than its kind.
    pub triangles: Option<[usize; LODS]>,
}

/// A level may have this many times its target, or this share of it.
const FAR_OVER: f32 = 1.5;
const FAR_UNDER: f32 = 0.5;
/// A unit's lowest point may lie this far from the ground (tiles).
const GROUND: f32 = 0.05;
/// How far past its footprint a finished building may reach, and one going
/// up with its scaffolding: the game's own test's limits.
const EAVES: f32 = 0.45;
const SCAFFOLD: f32 = 0.6;
/// A texture coordinate may stray this far out of the atlas.
const UV_SLACK: f32 = 1e-3;

/// What the check finds in one delivery.
#[derive(Default)]
struct Findings {
    /// What stops it from being used.
    wrong: Vec<String>,
    /// What its maker should know.
    notes: Vec<String>,
}

impl Findings {
    fn wrong(&mut self, what: impl Into<String>) {
        self.wrong.push(what.into());
    }

    fn note(&mut self, what: impl Into<String>) {
        self.notes.push(what.into());
    }
}

/// One level of detail, gathered.
struct Level {
    verts: Vec<Vert>,
    /// Every corner's place in the rest pose, in the glTF's units.
    rest: Vec<Vec3>,
    indices: Vec<u32>,
}

impl Level {
    fn new(verts: Vec<Vert>, indices: Vec<u32>, bones: &Bones) -> Level {
        let rest = verts.iter().map(|v| bones.at_rest(v)).collect();
        Level {
            verts,
            rest,
            indices,
        }
    }

    fn triangles(&self) -> Vec<[Vec3; 3]> {
        (self.indices.as_chunks::<3>().0.iter())
            .map(|t| t.map(|i| self.rest[i as usize]))
            .collect()
    }

    /// The box round it.
    fn bounds(&self) -> (Vec3, Vec3) {
        (self.rest.iter()).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| {
            (lo.min(p), hi.max(p))
        })
    }
}

pub(crate) fn run(ask: &Ask, root: &Path, opts: &Options) -> Result<(), String> {
    let game = Game::load(root, opts)?;
    let mut failed = 0;
    for dir in &ask.dirs {
        let mut found = Findings::default();
        let summary = delivery(ask, dir, &game, opts, &mut found);
        let verdict = if found.wrong.is_empty() {
            "PASS"
        } else {
            failed += 1;
            "FAIL"
        };
        println!("{verdict} {}", dir.display());
        for line in summary {
            println!("  {line}");
        }
        for w in &found.wrong {
            println!("  WRONG: {w}");
        }
        for n in &found.notes {
            println!("  note: {n}");
        }
    }
    if failed > 0 {
        return Err(format!("{failed} of {} deliveries failed", ask.dirs.len()));
    }
    Ok(())
}

/// What is wrong with the delivery in `dir`.
#[cfg(test)]
pub(crate) fn faults(ask: &Ask, dir: &Path, game: &Game, opts: &Options) -> Vec<String> {
    let mut found = Findings::default();
    delivery(ask, dir, game, opts, &mut found);
    found.wrong
}

/// Every look in `dir`, by its name, with the levels it has: the files
/// called `<look>_lod<n>.glb`.
fn looks(dir: &Path, found: &mut Findings) -> BTreeMap<String, [Option<PathBuf>; LODS]> {
    let mut looks: BTreeMap<String, [Option<PathBuf>; LODS]> = BTreeMap::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            found.wrong(format!("the folder can't be read: {e}"));
            return looks;
        }
    };
    let mut files: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    files.sort();
    for path in files {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let Some(stem) = name.strip_suffix(".glb") else {
            continue;
        };
        let level = stem.rsplit_once("_lod").and_then(|(look, n)| {
            // As the baker spells it: "1", not "01".
            let n = (0..LODS).find(|k| k.to_string() == n)?;
            Some((look.to_string(), n))
        });
        match level {
            Some((look, n)) => looks.entry(look).or_default()[n] = Some(path.clone()),
            None => found.wrong(format!(
                "{name} is not named <model>_lod0.glb to <model>_lod3.glb"
            )),
        }
    }
    looks
}

/// Check the delivery in `dir`, and say what it holds.
fn delivery(
    ask: &Ask,
    dir: &Path,
    game: &Game,
    opts: &Options,
    found: &mut Findings,
) -> Vec<String> {
    let looks = looks(dir, found);
    if looks.is_empty() {
        found.wrong("no <model>_lod0.glb to <model>_lod3.glb in it");
        return Vec::new();
    }
    let folder = dir
        .canonicalize()
        .unwrap_or_else(|_| dir.to_path_buf())
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    // The finished model carries the folder's name; the rest are its looks.
    let main = (looks.keys())
        .find(|k| subject::slug(k) == subject::slug(&folder))
        .or_else(|| looks.keys().next().filter(|_| looks.len() == 1))
        .cloned();
    let Some(main) = main else {
        found.wrong(format!(
            "none of its models is named after the folder ({folder}_lod0.glb)"
        ));
        return Vec::new();
    };
    let subject = match game.subject(&folder, ask, dir) {
        Ok(subject) => subject,
        Err(e) => {
            found.wrong(e);
            return Vec::new();
        }
    };
    let mut out = vec![subject.words()];
    let mut painted = maps::Painted::default();
    for (look, files) in &looks {
        let is_main = *look == main;
        for (n, file) in files.iter().enumerate() {
            if file.is_none() {
                found.wrong(format!("{look}_lod{n}.glb is missing"));
            }
        }
        let levels = one_look(look, files, &subject, is_main, opts, &mut painted, found);
        let counts: Vec<String> = (levels.iter())
            .map(|l| {
                l.as_ref()
                    .map_or("none".into(), |l| (l.indices.len() / 3).to_string())
            })
            .collect();
        out.push(format!("{look}: {} triangles", counts.join(" / ")));
        measure(look, &levels, &subject, is_main, game, found);
    }
    out.extend(maps::check(dir, &painted, &subject, found));
    out
}

/// Read a look's levels and check what each glTF says of itself.
fn one_look(
    look: &str,
    files: &[Option<PathBuf>; LODS],
    subject: &Subject<'_>,
    is_main: bool,
    opts: &Options,
    painted: &mut maps::Painted,
    found: &mut Findings,
) -> [Option<Level>; LODS] {
    let mut full: Option<(Skeleton, Bones)> = None;
    let mut out = [const { None }; LODS];
    for (n, file) in files.iter().enumerate() {
        let Some(file) = file else { continue };
        let name = format!("{look}_lod{n}");
        let src = match open(file) {
            Ok(src) => src,
            Err(e) => {
                found.wrong(format!("{name}: {e}"));
                continue;
            }
        };
        meshes(&name, &src, found);
        if subject.kind.is_foliage() && !shaded(&src) {
            found.wrong(format!(
                "{name} has no vertex colours (COLOR_0: red, green and blue the baked shade, \
                 alpha the sway in the wind)"
            ));
        }
        painted.add(&name, file, &src, found);
        if n > 0 && src.doc.animations().next().is_some() {
            found.note(format!("{name} holds clips; only lod0's are read"));
        }
        // The triangles, on lod0's bones; without a lod0, on its own.
        let gathered = match &full {
            Some((skel, bones)) => gather_level(&src, (skel, bones), None, Colours::Unread)
                .map(|(verts, indices)| Level::new(verts, indices, bones)),
            None => {
                let skel = Skeleton::new(&src.doc);
                Bones::new(&src, &skel).and_then(|bones| {
                    let (verts, indices) = gather(&src, &skel, &bones, None, Colours::Unread)?;
                    let level = Level::new(verts, indices, &bones);
                    if n == 0 {
                        if is_main {
                            subject.rig(&name, &src, &skel, &bones, opts, found);
                        }
                        full = Some((skel, bones));
                    }
                    Ok(level)
                })
            }
        };
        match gathered {
            Ok(level) => out[n] = Some(level),
            Err(e) => found.wrong(format!("{name}: {e}")),
        }
    }
    out
}

/// Whether every mesh has vertex colours.
fn shaded(src: &Source) -> bool {
    (src.doc.meshes().flat_map(|m| m.primitives()))
        .all(|p| p.get(&gltf::Semantic::Colors(0)).is_some())
}

/// Check what the baker reads of every mesh: its weights, texture
/// coordinates, normals and tangents.
fn meshes(name: &str, src: &Source, found: &mut Findings) {
    use gltf::Semantic;
    let get = |b: gltf::Buffer<'_>| src.buffers.get(b.index()).map(Vec::as_slice);
    let (mut heavy, mut most, mut loose, mut outside) = (0usize, 0usize, 0usize, 0usize);
    let (mut flat, mut all) = (0usize, 0usize);
    let mut lacks = std::collections::BTreeSet::new();
    let joints = |s: gltf::Skin<'_>| s.joints().map(|j| j.index()).collect::<Vec<_>>();
    let mut skins = src.doc.skins().map(joints);
    if let Some(first) = skins.next()
        && skins.any(|s| s != first)
    {
        lacks.insert("skins on different joints; the baker reads the first");
    }
    for node in src.doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        for prim in mesh.primitives() {
            if prim.mode() != gltf::mesh::Mode::Triangles {
                lacks.insert("a mesh that is not made of triangles");
                continue;
            }
            for (what, there) in [
                ("no normals", prim.get(&Semantic::Normals).is_some()),
                ("no tangents", prim.get(&Semantic::Tangents).is_some()),
                (
                    "no texture coordinates",
                    prim.get(&Semantic::TexCoords(0)).is_some(),
                ),
                (
                    "a second UV set",
                    prim.get(&Semantic::TexCoords(1)).is_none(),
                ),
            ] {
                if !there {
                    lacks.insert(what);
                }
            }
            let reader = prim.reader(get);
            for uv in (reader.read_tex_coords(0).into_iter())
                .flat_map(gltf::mesh::util::ReadTexCoords::into_f32)
            {
                let inside = |c: f32| (-UV_SLACK..=1.0 + UV_SLACK).contains(&c);
                outside += usize::from(!(inside(uv[0]) && inside(uv[1])));
            }
            for t in reader.read_tangents().into_iter().flatten() {
                all += 1;
                let long = Vec3::new(t[0], t[1], t[2]).length();
                flat += usize::from(!(0.5..=2.0).contains(&long));
            }
            if node.skin().is_none() {
                continue;
            }
            let mut weights: Vec<usize> = Vec::new();
            for set in 0.. {
                let Some(w) = reader.read_weights(set) else {
                    break;
                };
                for (k, w) in w.into_f32().enumerate() {
                    if k == weights.len() {
                        weights.push(0);
                    }
                    weights[k] += w.iter().filter(|&&w| w > 0.0).count();
                }
            }
            if weights.is_empty() {
                lacks.insert("a skinned mesh without weights");
            }
            heavy += weights.iter().filter(|&&n| n > BONES_PER_VERTEX).count();
            most = most.max(weights.iter().copied().max().unwrap_or(0));
            loose += weights.iter().filter(|&&n| n == 0).count();
        }
    }
    for what in lacks {
        found.wrong(format!("{name} has {what}"));
    }
    if heavy > 0 {
        found.wrong(format!(
            "{name}: {heavy} vertices follow more than {BONES_PER_VERTEX} bones (up to {most})"
        ));
    }
    if loose > 0 {
        found.wrong(format!("{name}: {loose} skinned vertices have no weight"));
    }
    if outside > 0 {
        found.wrong(format!(
            "{name}: {outside} vertices have texture coordinates outside 0 to 1"
        ));
    }
    if flat > 0 {
        // A sliver's corner here and there does no harm.
        let words = format!("{name}: {flat} of {all} vertices have no usable tangent");
        if flat * 100 > all {
            found.wrong(words);
        } else {
            found.note(words);
        }
    }
}

/// Check the size and shape of a look's levels.
fn measure(
    look: &str,
    levels: &[Option<Level>; LODS],
    subject: &Subject<'_>,
    is_main: bool,
    game: &Game,
    found: &mut Findings,
) {
    let count = |n: usize| levels[n].as_ref().map(|l| l.indices.len() / 3);
    for n in 0..LODS {
        let Some(tris) = count(n) else { continue };
        if let Some(target) = subject.targets.map(|t| t[n]) {
            let share = tris as f32 / target as f32;
            // Only the finished model has a target of its own; its other
            // looks (a stage, a piece) may be as small as they like.
            if share > FAR_OVER || (is_main && share < FAR_UNDER) {
                found.wrong(format!(
                    "{look}_lod{n} has {tris} triangles, far off its target of {target} (if it is \
                     meant to, give its own targets with --triangles)"
                ));
            }
        }
        if n > 0 && count(n - 1).is_some_and(|before| tris > before) {
            found.wrong(format!(
                "{look}_lod{n} has more triangles than lod{}",
                n - 1
            ));
        }
    }
    // As the baker welds them: by what a vertex holds once quantised.
    let distinct: std::collections::HashSet<_> = (levels.iter().flatten())
        .flat_map(|l| &l.verts)
        .map(|v| crate::quantise(v, &[], 0.0, None))
        .collect();
    if distinct.len() > MOST_VERTICES {
        found.wrong(format!(
            "{look}: {} different vertices over its four levels, more than {MOST_VERTICES} \
             (fewer texture seams and hard edges make fewer)",
            distinct.len()
        ));
    }
    let Some(full) = &levels[0] else { return };
    let (lo, hi) = full.bounds();
    let (scale, middle) = subject.placing((lo, hi));
    for (n, level) in levels.iter().enumerate() {
        let Some(level) = level else { continue };
        if !subject.kind.is_foliage() {
            holes::check(&format!("{look}_lod{n}"), n, level, scale, found);
        }
        let (lo, hi) = level.bounds();
        let far = ((lo - middle) * scale)
            .abs()
            .max(((hi - middle) * scale).abs());
        if far.max_element() > ROOM {
            found.wrong(format!(
                "{look}_lod{n} reaches {lo} to {hi}, beyond the {ROOM:.1} tiles from its origin \
                 a position can be stored at"
            ));
        }
    }
    if is_main && subject.kind == Kind::Unit && (lo.y * scale).abs() > GROUND {
        found.note(format!(
            "its lowest point is {:.2} tiles from the ground at rest; feet belong at y = 0",
            lo.y * scale
        ));
    }
    footprint(look, (lo, hi), subject, is_main, found);
    if is_main && subject.walks {
        let wide = (lo.x - middle.x).abs().max((hi.x - middle.x).abs()) * 2.0 * scale;
        if wide > game.widest.0 + clearance::MARGIN {
            found.wrong(format!(
                "it is {wide:.2} tiles across, wider than the {} ({:.2}) every gate, bridge and \
                 dam is measured for",
                game.widest.1, game.widest.0
            ));
        }
    }
    if subject.kind == Kind::Gate && (is_main || look.contains("damage")) {
        doorways(look, levels, subject, game, found);
    }
}

/// Check that a finished building, or one going up, keeps to its footprint.
fn footprint(
    look: &str,
    (lo, hi): (Vec3, Vec3),
    subject: &Subject<'_>,
    is_main: bool,
    found: &mut Findings,
) {
    let going_up = look.contains("stage");
    let Some(b) = (subject.building.as_ref()).filter(|_| is_main || going_up) else {
        return;
    };
    let over = if going_up { SCAFFOLD } else { EAVES };
    let reach = f32::from(b.width.max(b.depth)) / 2.0 + over;
    let far = [lo.x, lo.z, hi.x, hi.z].map(f32::abs);
    let far = far.into_iter().fold(0.0, f32::max);
    if far > reach {
        found.wrong(format!(
            "{look} reaches {far:.2} tiles from its middle; its footprint of {} by {} allows \
             {reach:.2}",
            b.width, b.depth
        ));
    }
}

/// Check that the largest unit fits through a gate, at every level.
fn doorways(
    look: &str,
    levels: &[Option<Level>; LODS],
    subject: &Subject<'_>,
    game: &Game,
    found: &mut Findings,
) {
    for (n, level) in levels.iter().enumerate() {
        let Some(level) = level else { continue };
        let (open, needed) = game.doorway(&level.triangles(), subject.building.as_ref());
        if open < needed {
            found.wrong(format!(
                "{look}_lod{n}'s doorway is {open:.2} tiles wide; the {} needs {needed:.2} (door \
                 leaves are models of their own)",
                game.widest.1
            ));
        } else if n == 0 {
            found.note(format!(
                "{look}'s doorway is {open:.2} tiles wide, {needed:.2} needed"
            ));
        }
    }
}
