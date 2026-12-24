//! What the models' maps may take of the graphics card's memory.
//!
//! The game loads the maps of every model pack at once and keeps them, so
//! their sizes simply add up. The whole game is to run in 6 GB
//! (docs/10-architecture.md); the maps may have a quarter of that. All of
//! today's art takes about 0.2 GB of it. At 1024 texels a side the revamp's
//! two hundred and more materials take about 1 GB, which fits; at 2048 they
//! would take near 4 GB, so that size is for the few models seen closest.

use std::collections::HashSet;
use std::path::Path;

use gc_assets::model::Block;

use crate::Config;

/// Most bytes of maps all the model packs may hold together.
pub(crate) const MOST: usize = 1536 << 20;
/// GitHub refuses a file bigger than this.
const FILE: usize = 100_000_000;

const MB: f32 = 1_000_000.0;

/// Check the maps of the pack `config` makes for `out` against the budget,
/// with every other model pack of the game if `out` is one of them, and say
/// what is used.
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
    let packs = crate::portraits::packs(assets)?;
    let game = same(&packs[0]) || folder(out) == folder(&assets.join("buildings/any.pak"));
    for pack in packs.iter().filter(|p| game && !same(p)) {
        all += maps(pack)?;
    }
    println!(
        "maps: {:.0} MB in this pack, {:.0} MB in all, of {:.0} MB",
        mine as f32 / MB,
        all as f32 / MB,
        MOST as f32 / MB,
    );
    within(all)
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
        let packs = crate::portraits::packs(&assets).unwrap();
        let all: usize = packs.iter().map(|p| maps(p).unwrap()).sum();
        assert!(all > 0);
        within(all).unwrap();
        // A new pack among the buildings counts with the rest, however its
        // path is written.
        let config = |side: u32| -> Config {
            let maps = format!("textures: Some((albedo: \"repo:a.png\", side: {side}))");
            let one = |k: u32| {
                let maps = maps.replace("a.png", &format!("{}.png", k / 2));
                format!("(name: \"{k}\", source: \"\", height: 1.0, clips: {{}}, {maps})")
            };
            let models: Vec<String> = (0..46).map(one).collect();
            ron::from_str(&format!("(models: [{}])", models.join(","))).unwrap()
        };
        let new = assets.canonicalize().unwrap().join("buildings/new.pak");
        check(&assets, &new, &config(1024)).unwrap();
        let elsewhere = std::env::temp_dir().join("new.pak");
        // Twenty-three 4K materials are 1.54 GB: too much only with the rest.
        check(&assets, &elsewhere, &config(4096)).unwrap();
        check(&assets, &new, &config(4096)).unwrap_err();
        assert!(within(MOST + 1).unwrap_err().contains("smaller `side`"));
    }
}
