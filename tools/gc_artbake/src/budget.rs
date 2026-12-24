//! What the models' maps may take of the graphics card's memory.
//!
//! The game loads the maps of every model pack at once and keeps them, so
//! their sizes simply add up. The whole game is to run in 6 GB
//! (docs/10-architecture.md); the maps may have a quarter of that. All of
//! today's art takes about 0.2 GB of it. At 1024 texels a side the revamp's
//! two hundred and more materials take about 1 GB, which fits; at 2048 they
//! would take near 4 GB, so that size is for the few models seen closest.

use std::path::Path;

use gc_assets::model::ModelTables;

/// Most bytes of maps all the model packs may hold together.
pub(crate) const MOST: usize = 1536 << 20;
/// GitHub refuses a file bigger than this.
const FILE: usize = 100_000_000;

const MB: f32 = 1_000_000.0;

/// Check the pack just baked for `out` against the budget, with every other
/// model pack of the game if `out` is one of them, and say what is used.
pub(crate) fn check(assets: &Path, out: &Path, t: &ModelTables, len: usize) -> Result<(), String> {
    let mine = size_of_val(t.textures.as_slice());
    let mut all = mine;
    let packs = crate::portraits::packs(assets)?;
    let same = |a: &Path| {
        let folder = |p: &Path| p.parent().and_then(|p| p.canonicalize().ok());
        a.file_name() == out.file_name() && folder(a) == folder(out)
    };
    if packs.iter().any(|p| same(p)) || out.parent() == Some(&assets.join("buildings")) {
        for pack in packs.iter().filter(|p| !same(p)) {
            all += maps(pack)?;
        }
    }
    println!(
        "maps: {:.0} MB in this pack, {:.0} MB in all, of {:.0} MB",
        mine as f32 / MB,
        all as f32 / MB,
        MOST as f32 / MB,
    );
    if len > FILE {
        println!(
            "warning: the pack is {:.0} MB; GitHub takes no file over 100 MB, so split its models \
             over more packs before committing it",
            len as f32 / MB
        );
    }
    within(all)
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

    #[test]
    fn the_games_maps_are_within_their_budget() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let packs = crate::portraits::packs(&assets).unwrap();
        let all: usize = packs.iter().map(|p| maps(p).unwrap()).sum();
        assert!(all > 0);
        within(all).unwrap();
        assert!(within(MOST + 1).unwrap_err().contains("smaller `side`"));
    }
}
