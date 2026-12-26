//! Reading baked packs back.

use std::path::Path;

use gc_assets::model::Models;

/// Read `bytes`, a model pack, and hand its models to `then`.
pub(crate) fn with_models<T>(
    bytes: &[u8],
    then: impl FnOnce(&Models<'_>) -> Result<T, String>,
) -> Result<T, String> {
    with_pack(bytes, |pack| {
        then(&Models::from_pack(pack).map_err(|e| e.to_string())?)
    })
}

pub(crate) fn with_pack<T>(
    bytes: &[u8],
    then: impl FnOnce(&gc_assets::Pack<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let store = gc_assets::aligned_copy(bytes);
    let view = &bytemuck::cast_slice::<u128, u8>(&store)[..bytes.len()];
    then(&gc_assets::Pack::parse(view).map_err(|e| e.to_string())?)
}

/// Hand `then` the game's packs of units and siege engines, one at a time,
/// from the art files `scripts/art-files.py fetch` puts in `assets/art`.
pub(crate) fn each_of_units(
    root: &Path,
    mut then: impl FnMut(&Models<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let list = root.join("assets/art.list");
    let text = std::fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?;
    let files = gc_assets::shipped::parse(&text)
        .map_err(|line| format!("{}: line {line} is not an art file", list.display()))?;
    let of_units = |name: &str| name.contains("units") || ["siege", "kept"].contains(&name);
    for file in files.iter().filter(|f| of_units(&f.name)) {
        let path = root.join("assets/art").join(file.file_name());
        let named = |e: String| {
            let path = path.display();
            format!("{path}: {e} (`python3 scripts/art-files.py fetch` downloads it)")
        };
        let packed = std::fs::read(&path).map_err(|e| named(e.to_string()))?;
        let bytes = zstd::stream::decode_all(&packed[..]).map_err(|e| named(e.to_string()))?;
        with_models(&bytes, &mut then).map_err(named)?;
    }
    Ok(())
}
