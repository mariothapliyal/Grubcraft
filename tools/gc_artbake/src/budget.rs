//! What the models' maps may take of the graphics card's memory.
//!
//! The game loads the maps of every model pack at once and keeps them, so
//! their sizes simply add up. The whole game is to run in 6 GB
//! (docs/10-architecture.md). The packs of a checkout (`assets/revamp`, not in
//! git) have a limit together: what they take today and a little room. A pack
//! that needs more is a choice to make, not an accident.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gc_assets::model::Block;

use crate::Config;

/// Most bytes of maps the game's packs may hold together.
const MOST: usize = 1_700_000_000;

const MB: f32 = 1_000_000.0;

/// Check the maps of the pack `config` makes for `out` against the budget,
/// with the game's other packs if `out` lies among them, and say what is used.
pub(crate) fn check(assets: &Path, out: &Path, config: &Config) -> Result<(), String> {
    let (mine, all) = used(assets, out, config)?;
    println!(
        "maps: {:.0} MB in this pack, {:.0} MB in all, of {:.0} MB",
        mine as f32 / MB,
        all as f32 / MB,
        MOST as f32 / MB,
    );
    within(all)
}

/// The bytes of maps in that pack, and with the others beside it.
fn used(assets: &Path, out: &Path, config: &Config) -> Result<(usize, usize), String> {
    let mut mine = 0;
    let mut seen = HashSet::new();
    for m in &config.models {
        let Some(t) = &m.textures else { continue };
        if seen.insert(format!("{t:?}")) {
            let record = t.record().map_err(|e| format!("{}: {e}", m.name))?;
            mine += record.blocks() * size_of::<Block>();
        }
    }
    let mut all = mine;
    let revamp = assets.join("revamp");
    let folder = |p: &Path| p.canonicalize().ok();
    let among = folder(&revamp).is_some_and(|f| Some(f) == out.parent().and_then(folder));
    if among {
        let others = packs(&revamp).into_iter();
        for pack in others.filter(|p| p.file_name() != out.file_name()) {
            all += maps(&pack)?;
        }
    }
    Ok((mine, all))
}

/// The model packs in `folder`, if it is there.
fn packs(folder: &Path) -> Vec<PathBuf> {
    let files = std::fs::read_dir(folder);
    (files.into_iter().flatten())
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "pak"))
        .collect()
}

fn within(all: usize) -> Result<(), String> {
    if all <= MOST {
        return Ok(());
    }
    Err(format!(
        "the models' maps take {:.0} MB of graphics memory, over their {:.0} MB: give some models \
         a smaller `side`, or let more of them share maps",
        all as f32 / MB,
        MOST as f32 / MB,
    ))
}

/// The bytes of maps in the pack at `path`.
fn maps(path: &Path) -> Result<usize, String> {
    let bytes = crate::manifest::read(path)?;
    crate::packs::with_models(&bytes, |m| Ok(size_of_val(m.textures)))
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use gc_assets::model::{BLOCKS_PER_MATERIAL, ModelTables};

    use super::*;
    use crate::deliveries::Folder;

    /// A pack among the game's counts with the rest, and one elsewhere does
    /// not.
    #[test]
    fn a_pack_counts_with_those_beside_it() {
        let dir = Folder::new("budget");
        let revamp = dir.0.join("revamp");
        std::fs::create_dir_all(&revamp).unwrap();
        let mut pack = gc_assets::PackWriter::new();
        let plain = ModelTables {
            textures: vec![[0; 16]; BLOCKS_PER_MATERIAL],
            ..Default::default()
        };
        plain.write(&mut pack);
        std::fs::write(revamp.join("old.pak"), pack.finish()).unwrap();
        // Two models that share their maps, and one with its own.
        let models: Vec<String> = [1, 1, 2]
            .map(|k| {
                let maps = format!("textures: Some((albedo: \"repo:{k}.png\", side: 512))");
                format!("(name: \"{k}\", source: \"\", height: 1.0, clips: {{}}, {maps})")
            })
            .into();
        let config = ron::from_str(&format!("(models: [{}])", models.join(","))).unwrap();
        let (mine, all) = used(&dir.0, &revamp.join("new.pak"), &config).unwrap();
        assert_eq!(all - mine, BLOCKS_PER_MATERIAL * size_of::<Block>());
        let again = used(&dir.0, &revamp.join("old.pak"), &config).unwrap();
        assert_eq!(again, (mine, mine), "it takes the place of the one there");
        let elsewhere = used(&dir.0, &dir.0.join("new.pak"), &config).unwrap();
        assert_eq!(elsewhere, (mine, mine));
        let one = ron::from_str(&format!("(models: [{}])", models[0])).unwrap();
        assert_eq!(used(&dir.0, &dir.0, &one).unwrap().0 * 2, mine);
        within(MOST).unwrap();
        assert!(within(MOST + 1).unwrap_err().contains("smaller `side`"));
    }
}
