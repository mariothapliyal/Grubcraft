//! The maps a delivery is painted with.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use gc_assets::material::{CUTOFF, Season};

use super::Findings;
use super::subject::Subject;
use crate::textures::{LARGEST_SIDE, load_png, season_suffix};
use crate::{Image, Source};

/// The least texels a side a delivered map may have.
const LEAST: u32 = 1024;

/// What the glTFs of a delivery say they are painted with.
#[derive(Default)]
pub struct Painted {
    /// The folders their images lie in.
    folders: BTreeSet<PathBuf>,
    /// Whether a material cuts its leaves out of the albedo's alpha.
    cutout: bool,
}

impl Painted {
    /// Read `src`'s materials, `file` being its path.
    pub fn add(&mut self, name: &str, file: &Path, src: &Source, found: &mut Findings) {
        let mut used = BTreeSet::new();
        for prim in src.doc.meshes().flat_map(|m| m.primitives()) {
            used.insert(prim.material().index());
            self.cutout |= prim.material().alpha_mode() == gltf::material::AlphaMode::Mask;
        }
        if used.len() > 1 {
            found.wrong(format!(
                "{name} uses {} materials; a model has one, on one set of maps",
                used.len()
            ));
        }
        let dir = file.parent().unwrap_or(Path::new("."));
        let mut embedded = false;
        for image in src.doc.images() {
            match image.source() {
                gltf::image::Source::Uri { uri, .. } if !uri.starts_with("data:") => {
                    let path = crate::uri_path(dir, uri);
                    if path.is_file() {
                        let folder = path.parent().unwrap_or(dir);
                        let folder = folder.canonicalize();
                        self.folders.extend(folder.ok());
                    } else {
                        found.wrong(format!("{name} is painted with {uri}, which is not there"));
                    }
                }
                _ => embedded = true,
            }
        }
        if embedded {
            found.note(format!(
                "{name} carries images inside it; only the PNG files beside it are read"
            ));
        }
    }
}

/// Check the maps of the delivery in `dir`, and say what they are.
pub fn check(
    dir: &Path,
    painted: &Painted,
    subject: &Subject<'_>,
    found: &mut Findings,
) -> Option<String> {
    // The delivery's own folder, unless its glTFs point at a shared one.
    let folder = match painted.folders.len() {
        0 => dir.to_path_buf(),
        1 => painted.folders.first()?.clone(),
        _ => {
            found.wrong("its maps lie in more than one folder");
            return None;
        }
    };
    let foliage = subject.kind.is_foliage();
    // The maps it should have, then the seasons it may, with their names.
    let mut wanted: Vec<(String, bool, Option<String>)> = [
        ("albedo", true),
        ("normal", true),
        ("orm", true),
        ("team", !foliage),
        ("emissive", false),
        ("glass", false),
    ]
    .map(|(map, needed)| (map.to_string(), needed, None))
    .into();
    wanted.extend(Season::ALL.map(|s| {
        let name = format!("{s:?}").to_lowercase();
        (format!("albedo{}", season_suffix(s)), false, Some(name))
    }));
    // Every map is read whole, as the baker will: a file cut short in the
    // copying has a good header.
    let next = AtomicUsize::new(0);
    let read: Vec<OnceLock<Option<Result<Image, String>>>> =
        wanted.iter().map(|_| OnceLock::new()).collect();
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    let Some((map, ..)) = wanted.get(k) else {
                        break;
                    };
                    let path = folder.join(format!("{map}.png"));
                    let _ = read[k].set(path.is_file().then(|| load_png(&path)));
                }
            });
        }
    });
    let (mut sizes, mut seasons) = (Vec::new(), Vec::new());
    for ((map, needed, season), read) in wanted.into_iter().zip(read) {
        let img = match read.into_inner().flatten() {
            Some(Ok(img)) => img,
            Some(Err(e)) => {
                found.wrong(format!("{map}.png can't be read: {e}"));
                continue;
            }
            None => {
                if needed {
                    found.wrong(format!("{map}.png is missing from {}", folder.display()));
                }
                continue;
            }
        };
        let (w, h) = (img.width, img.height);
        if w != h || !w.is_power_of_two() || !(LEAST..=LARGEST_SIDE).contains(&w) {
            found.wrong(format!(
                "{map}.png is {w} by {h}; maps are square, {LEAST}, 2048 or {LARGEST_SIDE} a side"
            ));
        }
        let leaves = (painted.cutout || foliage) && map.starts_with("albedo");
        let cut = |t: &[u8; 4]| f32::from(t[3]) < CUTOFF * 255.0;
        if leaves && !img.rgba.as_chunks::<4>().0.iter().any(cut) {
            found.wrong(format!(
                "its leaves are cut out, but {map}.png has no see-through texel (alpha under {CUTOFF})"
            ));
        }
        match season {
            Some(name) => seasons.push(name),
            None => sizes.push(format!("{map} {w}")),
        }
    }
    let mut words = format!("maps: {}", sizes.join(", "));
    if !seasons.is_empty() {
        words += &format!("; seasons: {}", seasons.join(", "));
    }
    Some(words)
}
