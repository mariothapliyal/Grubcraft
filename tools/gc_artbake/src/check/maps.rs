//! The maps a delivery is painted with.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gc_assets::material::Season;

use super::Findings;
use super::subject::Subject;
use crate::Source;
use crate::textures::{LARGEST_SIDE, season_suffix};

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
                    let path = dir.join(uri.replace("%20", " "));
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

/// A PNG's size, and whether it has an alpha channel, from its header.
fn header(path: &Path) -> Result<(u32, u32, bool), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .map_err(|e| e.to_string())?;
    let info = reader.info();
    let alpha = matches!(
        info.color_type,
        png::ColorType::Rgba | png::ColorType::GrayscaleAlpha
    ) || info.trns.is_some();
    Ok((info.width, info.height, alpha))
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
    let mut sizes = Vec::new();
    for (map, needed) in [
        ("albedo", true),
        ("normal", true),
        ("orm", true),
        ("team", !foliage),
        ("emissive", false),
        ("glass", false),
    ] {
        let path = folder.join(format!("{map}.png"));
        if !path.is_file() {
            if needed {
                found.wrong(format!("{map}.png is missing from {}", folder.display()));
            }
            continue;
        }
        if let Some((side, alpha)) = one(map, &path, found) {
            sizes.push(format!("{map} {side}"));
            if map == "albedo" && painted.cutout && !alpha {
                found.wrong("its leaves are cut out, but albedo.png has no alpha channel");
            }
        }
    }
    let mut seasons = Vec::new();
    for season in Season::ALL {
        let map = format!("albedo{}", season_suffix(season));
        let path = folder.join(format!("{map}.png"));
        if path.is_file()
            && let Some((_, alpha)) = one(&map, &path, found)
        {
            seasons.push(format!("{season:?}").to_lowercase());
            if painted.cutout && !alpha {
                found.wrong(format!(
                    "its leaves are cut out, but {map}.png has no alpha channel"
                ));
            }
        }
    }
    let mut words = format!("maps: {}", sizes.join(", "));
    if !seasons.is_empty() {
        words += &format!("; seasons: {}", seasons.join(", "));
    }
    Some(words)
}

/// A map's side and whether it has alpha, if it is one the baker can read.
fn one(map: &str, path: &Path, found: &mut Findings) -> Option<(u32, bool)> {
    match header(path) {
        Ok((w, h, alpha)) => {
            if w != h || !w.is_power_of_two() || !(LEAST..=LARGEST_SIDE).contains(&w) {
                found.wrong(format!(
                    "{map}.png is {w} by {h}; maps are square, {LEAST}, 2048 or {LARGEST_SIDE} a side"
                ));
            }
            Some((w, alpha))
        }
        Err(e) => {
            found.wrong(format!("{map}.png can't be read: {e}"));
            None
        }
    }
}
