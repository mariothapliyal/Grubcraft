//! The game data pack, baked from `data/*.ron` at build time (see `build.rs`)
//! and embedded in the executable. Art and audio will live in a separate,
//! memory-mapped pack when they arrive.

use std::sync::OnceLock;

use gc_art::files::{self, Apart, Fault};
use gc_assets::{Aligned, Pack};
use gc_data::GameData;
use gc_platform::logln;

static PACK: &Aligned<[u8]> = &Aligned(*include_bytes!(concat!(env!("OUT_DIR"), "/grubcraft.pak")));

/// The embedded game data. The pack was validated when it was baked, so a
/// failure here means the build itself is broken.
pub fn load() -> GameData<'static> {
    let pack = Pack::parse(&PACK.0).unwrap_or_else(|e| panic!("embedded asset pack: {e}"));
    GameData::from_pack(&pack).unwrap_or_else(|e| panic!("embedded game data: {e}"))
}

/// The atlas of portraits drawn from the revamp's models, if its art file is
/// there and its first cells are those the interface asks for; any after
/// those (the villagers) are made known to it. What is wrong with the file
/// goes in `faults`.
fn new_portraits(faults: &mut Vec<Fault>) -> Option<&'static [u8]> {
    let why = match files::apart(Apart::Portraits) {
        Ok(None) => return None,
        Ok(Some(pack)) => {
            let pack = Pack::parse(pack.keep()).ok();
            match pack.and_then(|p| gc_assets::portraits::read(&p)) {
                Some((png, names)) => match names_after_ours(names) {
                    Some(more) => {
                        gc_ui::portraits::has_more(more);
                        return Some(png);
                    }
                    None => "not the names this version has",
                },
                None => "not portraits",
            }
            .into()
        }
        Err(fault) => fault.why,
    };
    let fault = Fault {
        name: "portraits".into(),
        why,
    };
    logln!("grubcraft: art file off: {fault}");
    faults.push(fault);
    None
}

/// The names of an atlas's cells after the interface's own, or `None` if it
/// does not begin with those.
fn names_after_ours(names: &str) -> Option<Vec<String>> {
    let mut new = names.lines();
    for ours in gc_ui::portraits::LIST.lines() {
        if new.next()? != ours.split('\t').next()? {
            return None;
        }
    }
    Some(new.map(str::to_owned).collect())
}

static PORTRAITS: OnceLock<&'static [u8]> = OnceLock::new();

/// Find the atlas of portraits to show: the new one, else that of the models
/// in git.
pub fn load_portraits(faults: &mut Vec<Fault>) -> &'static [u8] {
    PORTRAITS.get_or_init(|| new_portraits(faults).unwrap_or_else(gc_art::portraits))
}

/// The atlas [`load_portraits`] found.
pub fn portraits() -> &'static [u8] {
    PORTRAITS.get().copied().unwrap_or_else(gc_art::portraits)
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
    /// in the field. If this fails, add its name and
    /// model to `assets/portraits.txt` and make its picture
    /// (`assets-src/portraits/README.md`).
    #[test]
    fn every_unit_and_building_has_a_portrait() {
        let data = super::load();
        // The atlas is cut in cells the renderer's size, one for each name.
        let mut faults = Vec::new();
        for png in [
            gc_art::portraits(),
            super::new_portraits(&mut faults).unwrap_or_else(gc_art::portraits),
        ] {
            let [w, h] = [16, 20].map(|at| u32::from_be_bytes(png[at..at + 4].try_into().unwrap()));
            let side = gc_render::PORTRAIT_SIDE;
            assert_eq!((w % side, h % side), (0, 0), "{w} by {h}");
            assert!((w / side * (h / side)) as usize >= gc_ui::portraits::LIST.lines().count());
        }
        // New pictures there but left out: make them again (`game_atlas.py`
        // of assets-src/portraits), in the order of `assets/portraits.txt`.
        assert!(faults.is_empty(), "{faults:?}");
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
