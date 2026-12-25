//! What a config leaves to be worked out before its models are baked: how
//! big their maps are in the pack, from the one list all of them share
//! (`assets-src/map-sizes.ron`), and how tall a model is that is to be drawn
//! at the scale of the one it replaces.

use std::collections::BTreeMap;
use std::path::Path;

use gc_assets::model::TEXTURE_SIZE;
use glam::Vec3;
use serde::Deserialize;

use crate::gather::{self, Bones, Colours};
use crate::{Config, Options, Skeleton, open, textures};

const LIST: &str = "map-sizes.ron";
/// A model this much taller or shorter than the one it is sized like, at the
/// same scale, is told of.
const APART: f32 = 0.02;

/// The texels a side of every hand-made model's maps.
#[derive(Deserialize)]
struct MapSizes {
    /// For the folders of maps `sides` does not name.
    usual: u32,
    /// Texels a side, and the folders of maps (their last two names,
    /// "ember/dojo") that have them.
    sides: BTreeMap<u32, Vec<String>>,
    /// Whether their glow layers have half that side
    /// ([`textures::TextureConfig::half_glow`]).
    #[serde(default)]
    half_glow: bool,
}

impl MapSizes {
    fn read(path: &Path) -> Result<MapSizes, String> {
        let named = |e: String| format!("{}: {e}", path.display());
        let text = std::fs::read_to_string(path).map_err(|e| named(e.to_string()))?;
        let list: MapSizes = ron::from_str(&text).map_err(|e| named(e.to_string()))?;
        let mut folders: Vec<&String> = list.sides.values().flatten().collect();
        folders.sort();
        if let Some(twice) = folders.windows(2).find(|f| f[0] == f[1]) {
            return Err(named(format!("{:?} is listed twice", twice[0])));
        }
        for &side in list.sides.keys().chain([&list.usual]) {
            textures::check_side(side).map_err(named)?;
        }
        Ok(list)
    }

    /// The side of the maps beside `albedo`, a source.
    fn side(&self, albedo: &str) -> u32 {
        let path = albedo.split_once(':').map_or(albedo, |(_, p)| p);
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let listed = |name: &String| {
            (folder.strip_suffix(name.as_str()))
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('/'))
        };
        let found = self.sides.iter().find(|(_, f)| f.iter().any(listed));
        found.map_or(self.usual, |(&side, _)| side)
    }
}

/// Give every material that names no side one: a model with `made_lods` the
/// list's, any other [`TEXTURE_SIZE`].
pub(crate) fn set_sides(config: &mut Config, opts: &Options) -> Result<(), String> {
    let mut list = None;
    for m in &mut config.models {
        let Some(t) = m.textures.as_mut().filter(|t| t.side == 0) else {
            continue;
        };
        t.side = if m.made_lods {
            let list = match &list {
                Some(list) => list,
                None => list.insert(MapSizes::read(&opts.repo_src.join(LIST))?),
            };
            t.half_glow |= list.half_glow;
            list.side(&t.albedo)
        } else {
            TEXTURE_SIZE
        };
    }
    Ok(())
}

/// How tall the glTF at `path` is at rest, in its own units.
pub(crate) fn tall(path: &Path) -> Result<f32, String> {
    let named = |e: String| format!("{}: {e}", path.display());
    let src = open(path).map_err(named)?;
    let skel = Skeleton::new(&src.doc);
    let bones = Bones::new(&src, &skel).map_err(named)?;
    let (verts, _) = gather::gather(&src, &skel, &bones, None, Colours::Unread).map_err(named)?;
    let (lo, hi) = (verts.iter().map(|v| bones.at_rest(v)))
        .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let tall = hi.y - lo.y;
    if tall > 1e-6 {
        return Ok(tall);
    }
    Err(named("it has no height".into()))
}

/// Give every model with `sized_like` the height that draws it at the scale
/// the model it names has at its own.
pub(crate) fn set_heights(config: &mut Config, opts: &Options) -> Result<(), String> {
    for m in &mut config.models {
        let Some(like) = &m.sized_like else { continue };
        let named = |e| format!("{}: sized_like: {e}", m.name);
        if m.keep_origin {
            return Err(named("a keep_origin model is sized by scale".into()));
        }
        if !m.nodes.is_empty() {
            return Err(named("some nodes of a file have not its height".into()));
        }
        let of = |src: &str| opts.resolve(src).and_then(|p| tall(&p)).map_err(named);
        let taller = of(&m.source)? / of(like)?;
        if (taller - 1.0).abs() > APART {
            println!(
                "{}: {:.1}% {} than the model it is sized like, so its height is {:.3}, not {}",
                m.name,
                (taller - 1.0).abs() * 100.0,
                if taller > 1.0 { "taller" } else { "shorter" },
                m.height * taller,
                m.height,
            );
        }
        m.height *= taller;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deliveries::{Folder, Mesh};

    #[test]
    fn a_folders_maps_have_the_lists_size() {
        let list = |ron: &str| {
            let dir = Folder::new("sizes");
            let path = dir.0.join(LIST);
            std::fs::write(&path, ron).unwrap();
            MapSizes::read(&path)
        };
        let l = list(r#"(usual: 1024, sides: {2048: ["ember/dojo"], 512: ["scenery/_bones"]})"#);
        let l = l.unwrap();
        let side = |s: &str| l.side(s);
        assert_eq!(side("shared:revamp/ember/dojo/albedo.png"), 2048);
        assert_eq!(
            side("shared:revamp/scenery/fern/../_bones/albedo.png"),
            1024
        );
        assert_eq!(side("shared:revamp/scenery/_bones/albedo.png"), 512);
        assert_eq!(side("shared:revamp/november/dojo/albedo.png"), 1024);
        assert_eq!(side("repo:albedo.png"), 1024);
        let fault = |ron: &str| list(ron).err().unwrap();
        assert!(fault(r"(usual: 1000, sides: {})").contains("side 1000"));
        let twice = r#"(usual: 512, sides: {1024: ["a/b"], 2048: ["a/b"]})"#;
        assert!(fault(twice).contains("listed twice"));
        MapSizes::read(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets-src")
                .join(LIST),
        )
        .unwrap();
    }

    #[test]
    fn a_model_made_anew_keeps_the_scale_of_the_old_one() {
        let dir = Folder::new("heights");
        let block = |tall: f32| Mesh::of(&[[-0.5, 0.0, -0.5, 0.5, tall, 0.5]]);
        block(2.0).write(&dir.0.join("old.glb"), 1);
        block(2.5).write(&dir.0.join("new_lod0.glb"), 1);
        let mut opts = Options::new(&dir.0);
        opts.repo_src.clone_from(&dir.0);
        let height = |more: &str| {
            let mut config: Config = ron::from_str(&format!(
                r#"(models: [(name: "Man", source: "repo:new_lod0.glb", height: 1.2, clips: {{}},
                    made_lods: true, sized_like: Some("repo:old.glb"){more})])"#
            ))
            .unwrap();
            set_heights(&mut config, &opts).map(|()| config.models[0].height)
        };
        assert!((height("").unwrap() - 1.5).abs() < 1e-5);
        assert!(height(", keep_origin: true").unwrap_err().contains("scale"));
        let part = height(r#", nodes: ["Body"]"#);
        assert!(part.unwrap_err().contains("nodes"));
    }

    #[test]
    fn a_change_to_the_list_dates_the_packs_it_sizes() {
        let dir = Folder::new("dated");
        let block = Mesh::of(&[[-0.5, 0.0, -0.5, 0.5, 1.0, 0.5]]);
        dir.levels("hut", &block);
        dir.maps(&["albedo"], 1024);
        // Two looks on one set of maps.
        let look = |name: &str| {
            format!(
                r#"(name: "{name}", source: "repo:hut_lod0.glb", height: 1.0, made_lods: true,
                    keep_origin: true, clips: {{}}, textures: Some((albedo: "repo:albedo.png")))"#
            )
        };
        let models = format!("(models: [{}, {}])", look("Hut"), look("Hut #1"));
        std::fs::write(dir.0.join("huts.ron"), models).unwrap();
        let list = |usual: u32| {
            std::fs::write(dir.0.join(LIST), format!("(usual: {usual}, sides: {{}})")).unwrap();
        };
        let mut opts = Options::new(&dir.0);
        opts.repo_src.clone_from(&dir.0);
        opts.config = dir.0.join("huts.ron");
        opts.out = dir.0.join("huts.pak");
        list(512);
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        crate::run(&opts, &assets).unwrap();
        crate::manifest::check(&opts).unwrap();
        list(1024);
        let stale = || crate::manifest::check(&opts).unwrap_err();
        assert!(stale().contains("the side of repo:albedo.png"));
        crate::run(&opts, &assets).unwrap();
        crate::manifest::check(&opts).unwrap();
        let halved = "(usual: 1024, sides: {}, half_glow: true)";
        std::fs::write(dir.0.join(LIST), halved).unwrap();
        assert!(stale().contains("the side of repo:albedo.png"));
    }
}
