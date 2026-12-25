//! What the models' maps may take of the graphics card's memory.
//!
//! The game loads the maps of every model pack at once and keeps them, so
//! their sizes simply add up. The whole game is to run in 6 GB
//! (docs/10-architecture.md). The packs in git and the revamp's
//! (`assets/revamp`, not in git) have a limit each: what they take today and
//! a little room. A pack that needs more is a choice to make, not an accident.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gc_assets::model::Block;

use crate::Config;

/// Most bytes of maps the packs in git may hold together.
const MOST: usize = 210_000_000;
/// Most the revamp's may. (The game leaves out the maps of the models they
/// replace, so the two do not add up on the card.)
const REVAMP_MOST: usize = 1_700_000_000;
/// GitHub refuses a file bigger than this.
const FILE: usize = 100_000_000;

const MB: f32 = 1_000_000.0;

/// Check the maps of the pack `config` makes for `out` against the budget,
/// with every other model pack it is kept with (the game's in git, or the
/// revamp's) if `out` is one of them, and say what is used.
pub(crate) fn check(assets: &Path, out: &Path, config: &Config) -> Result<(), String> {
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
    let folder = |p: &Path| p.parent().and_then(|p| p.canonicalize().ok());
    let same = |p: &Path| p.file_name() == out.file_name() && folder(p) == folder(out);
    let game = crate::portraits::packs(assets)?;
    let in_game = same(&game[0]) || folder(out) == folder(&assets.join("buildings/any.pak"));
    let in_revamp = folder(out).is_some_and(|f| Some(f) == folder(&assets.join("revamp/any.pak")));
    let (most, beside) = match (in_game, in_revamp) {
        (true, _) => (MOST, game),
        (_, true) => (REVAMP_MOST, revamp(assets)),
        _ => (REVAMP_MOST, Vec::new()),
    };
    for pack in beside.iter().filter(|p| !same(p)) {
        all += maps(pack)?;
    }
    println!(
        "maps: {:.0} MB in this pack, {:.0} MB in all, of {:.0} MB",
        mine as f32 / MB,
        all as f32 / MB,
        most as f32 / MB,
    );
    within(all, most)
}

/// The revamp's model packs, if they are here.
fn revamp(assets: &Path) -> Vec<PathBuf> {
    let files = std::fs::read_dir(assets.join("revamp"));
    (files.into_iter().flatten())
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "pak"))
        .collect()
}

/// Say so when a pack of `len` bytes is too big to commit.
pub(crate) fn warn_of_size(len: usize) {
    if len > FILE {
        println!(
            "warning: the pack is {:.0} MB; GitHub takes no file over 100 MB, so split its models \
             over more packs before committing it",
            len as f32 / MB
        );
    }
}

fn within(all: usize, most: usize) -> Result<(), String> {
    if all <= most {
        return Ok(());
    }
    Err(format!(
        "the models' maps take {:.0} MB of graphics memory, over their {:.0} MB: give some models \
         a smaller `side`, or let more of them share maps",
        all as f32 / MB,
        most as f32 / MB,
    ))
}

/// The bytes of maps in the pack at `path`.
fn maps(path: &Path) -> Result<usize, String> {
    let bytes = crate::manifest::read(path)?;
    crate::portraits::with_models(&bytes, |m| Ok(size_of_val(m.textures)))
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Goes when the renderer reads `Models::material` and
    /// `ModelRecord::first_material` (docs/52-model-deliveries.md): until
    /// then it would paint such models with other models' maps, in silence.
    #[test]
    fn the_games_packs_hold_only_what_the_renderer_draws() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut all = 0;
        for pack in crate::portraits::packs(&assets).unwrap() {
            let bytes = crate::manifest::read(&pack).unwrap();
            let plain = crate::portraits::with_models(&bytes, |m| {
                all += m.materials();
                Ok((0..m.materials()).all(|n| m.material(n).is_plain()))
            });
            assert!(plain.unwrap(), "{}", pack.display());
        }
        assert!(all <= usize::from(u8::MAX), "{all} materials");
    }

    #[test]
    fn the_games_maps_are_within_their_budget() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let total = |packs: &[PathBuf]| -> usize { packs.iter().map(|p| maps(p).unwrap()).sum() };
        let all = total(&crate::portraits::packs(&assets).unwrap());
        assert!(all > 0);
        within(all, MOST).unwrap();
        // (None where the revamp's packs have not been put.)
        within(total(&revamp(&assets)), REVAMP_MOST).unwrap();
        // A new pack among the buildings counts with the rest, however its
        // path is written.
        let config = |models: u32, side: u32| -> Config {
            let maps = format!("textures: Some((albedo: \"repo:a.png\", side: {side}))");
            let one = |k: u32| {
                let maps = maps.replace("a.png", &format!("{}.png", k / 2));
                format!("(name: \"{k}\", source: \"\", height: 1.0, clips: {{}}, {maps})")
            };
            let models: Vec<String> = (0..models).map(one).collect();
            ron::from_str(&format!("(models: [{}])", models.join(","))).unwrap()
        };
        let new = assets.canonicalize().unwrap().join("buildings/new.pak");
        check(&assets, &new, &config(2, 1024)).unwrap();
        // Four 4K materials are 0.27 GB: too much only with the rest.
        let elsewhere = std::env::temp_dir().join("new.pak");
        check(&assets, &elsewhere, &config(8, 4096)).unwrap();
        check(&assets, &new, &config(8, 4096)).unwrap_err();
        let refused = within(MOST + 1, MOST).unwrap_err();
        assert!(refused.contains("smaller `side`"));
    }
}
