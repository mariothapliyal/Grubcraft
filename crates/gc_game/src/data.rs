//! The game data pack, baked from `data/*.ron` at build time (see `build.rs`)
//! and embedded in the executable. Art and audio will live in a separate,
//! memory-mapped pack when they arrive.

use gc_assets::{Aligned, Pack};
use gc_data::GameData;

static PACK: &Aligned<[u8]> = &Aligned(*include_bytes!(concat!(env!("OUT_DIR"), "/grubcraft.pak")));

/// The embedded game data. The pack was validated when it was baked, so a
/// failure here means the build itself is broken.
pub fn load() -> GameData<'static> {
    let pack = Pack::parse(&PACK.0).unwrap_or_else(|e| panic!("embedded asset pack: {e}"));
    GameData::from_pack(&pack).unwrap_or_else(|e| panic!("embedded game data: {e}"))
}

/// The atlas of portraits: of the revamp's models where they are to hand and
/// their first cells are those the interface asks for, else of the models in
/// git. Any cells after those (the villagers) are made known to it.
pub fn portraits() -> &'static [u8] {
    match new_portraits() {
        Some(more) => {
            gc_ui::portraits::has_more(more);
            gc_art::new_portraits()
        }
        None => gc_art::portraits(),
    }
}

/// The names the revamp's atlas has after the interface's own, or nothing if
/// it is not to hand or does not begin with those.
fn new_portraits() -> Option<Vec<String>> {
    let mut new = core::str::from_utf8(gc_art::new_portraits_list())
        .ok()?
        .lines();
    for ours in gc_ui::portraits::LIST.lines() {
        if new.next()? != ours.split('\t').next()? {
            return None;
        }
    }
    Some(new.map(str::to_owned).collect())
}

#[cfg(test)]
mod tests {
    use gc_data::UnitRecord;
    use gc_data::conquest::{BuildingRecord, ConquestUnitRecord};

    #[test]
    fn embedded_data_loads() {
        let data = super::load();
        assert!(data.units.len() >= 4);
        assert_ne!(data.hash, [0; 32]);
    }

    /// Every unit and building has a portrait, drawn from the model it wears
    /// in the field. If this fails, bake them again (`cargo run -p
    /// gc_artbake --release -- --portraits`).
    #[test]
    fn every_unit_and_building_has_a_portrait() {
        let data = super::load();
        // The atlas is cut in cells the renderer's size, one for each name.
        for png in [gc_art::portraits(), super::portraits()] {
            let [w, h] = [16, 20].map(|at| u32::from_be_bytes(png[at..at + 4].try_into().unwrap()));
            let side = gc_render::PORTRAIT_SIDE;
            assert_eq!((w % side, h % side), (0, 0), "{w} by {h}");
            assert!((w / side * (h / side)) as usize >= gc_ui::portraits::LIST.lines().count());
        }
        // New pictures there but left out: make them again (`game_atlas.py`
        // of assets-src/portraits), in the order of `assets/portraits.txt`.
        assert!(
            gc_art::new_portraits_list().is_empty()
                || super::portraits().as_ptr() == gc_art::new_portraits().as_ptr()
        );
        let units = (data.units.iter().map(UnitRecord::name))
            .chain(data.creeps.iter().map(UnitRecord::name))
            .chain(data.conquest_units.iter().map(ConquestUnitRecord::name));
        for name in units
            .clone()
            .chain(data.buildings.iter().map(BuildingRecord::name))
        {
            assert!(gc_ui::portraits::cell(name).is_some(), "{name}");
        }
        for name in units {
            let line = gc_ui::portraits::LIST
                .lines()
                .find(|l| l.split('\t').next() == Some(name));
            let model = line.and_then(|l| l.split('\t').nth(1));
            assert_eq!(model, Some(crate::creeps::model_name(name)), "{name}");
        }
    }
}
