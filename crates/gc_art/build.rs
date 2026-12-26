//! Join the model packs into one, and tell `src/lib.rs` where everything it
//! embeds is. A crate of its own, so that this runs when the art changes and
//! not whenever the game does.

use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let assets = manifest_dir.join("../../assets");
    println!("cargo:rerun-if-changed=build.rs");
    for pack in [
        "detail.pak",
        "detail-ultra.pak",
        "terrain-ultra.pak",
        "scenery-ultra.pak",
        "scenery.pak",
        "audio/sounds.gcsnd",
        "audio/recorded.gcsnd",
        "portraits.png",
    ] {
        println!("cargo:rerun-if-changed={}", assets.join(pack).display());
    }
    // With `/` on Windows too: the assembler reads `\\` as an escape.
    let slashed = |dir: &Path| dir.display().to_string().replace('\\', "/");
    // What players download never looks in the checkout it was built from.
    println!("cargo:rerun-if-env-changed=GRUBCRAFT_BUNDLED");
    let bundled = std::env::var("GRUBCRAFT_BUNDLED").unwrap_or_default();
    println!("cargo:rustc-env=BUNDLED={bundled}");
    println!("cargo:rustc-env=ASSETS={}", slashed(&assets));
    // Every model has a newer one among the art files that lie beside the
    // game, so once those are released (docs/52, "Shipping the packs beside
    // the game") the program goes without the older ones.
    println!("cargo:rustc-check-cfg=cfg(built_in_models)");
    let list = assets.join("art.list");
    println!("cargo:rerun-if-changed={}", list.display());
    let released = std::fs::read_to_string(&list).is_ok_and(|l| !l.trim().is_empty());
    if !released {
        println!("cargo:rustc-cfg=built_in_models");
        let joined = join_models(&assets, &out_dir);
        println!("cargo:rustc-env=JOINED={}", slashed(&joined));
    }
    // A development build with `assets/revamp/LOOSE` (git-ignored) there
    // reads the joined pack from disk as it runs: embedded, it is copied some
    // six times over by a build, a gigabyte and more each time.
    println!("cargo:rustc-check-cfg=cfg(loose_models)");
    if cfg!(unix) && assets.join("revamp/LOOSE").exists() {
        println!("cargo:rustc-cfg=loose_models");
    }
}

/// Join the soldier pack (`assets/models.pak`) and every building pack
/// (`assets/buildings/*.pak`, by name) into the one model pack the game
/// embeds. They are kept apart in the repository because GitHub refuses
/// files over 100 MB, and so each faction's buildings bake on their own.
fn join_models(assets: &Path, out_dir: &Path) -> PathBuf {
    use gc_assets::model::{ModelTables, Models};
    let buildings = assets.join("buildings");
    println!("cargo:rerun-if-changed={}", buildings.display());
    let mut packs = vec![assets.join("models.pak")];
    let mut more: Vec<PathBuf> = std::fs::read_dir(&buildings)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "pak"))
        .collect();
    more.sort();
    packs.extend(more);
    // Load `bytes` as a model pack and hand its models to `then`.
    fn with_models(
        bytes: &[u8],
        then: impl FnOnce(&Models<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        // Tables are read in place, so the bytes must sit 16-byte aligned.
        let store = gc_assets::aligned_copy(bytes);
        let view = &bytemuck::cast_slice::<u128, u8>(&store)[..bytes.len()];
        let pack = gc_assets::Pack::parse(view).map_err(|e| e.to_string())?;
        then(&Models::from_pack(&pack).map_err(|e| e.to_string())?)
    }
    let mut joined = ModelTables::default();
    for path in &packs {
        println!("cargo:rerun-if-changed={}", path.display());
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if let Err(e) = with_models(&bytes, |m| joined.append(m).map_err(|e| e.to_string())) {
            eprintln!("error: {}: {e}", path.display());
            std::process::exit(1);
        }
    }
    let mut pack = gc_assets::PackWriter::new();
    joined.write(&mut pack);
    let bytes = pack.finish();
    // The game turns every model off if the joined pack does not load (too
    // many rows or materials together, say), so fail the build instead.
    if let Err(e) = with_models(&bytes, |_| Ok(())) {
        eprintln!("error: the joined model pack does not load: {e}");
        std::process::exit(1);
    }
    write_afresh(out_dir, "models", &bytes)
}

/// Write a file to embed, under a new name each time: the compiler keeps what
/// it assembled from a path it has seen (an incremental build), whatever the
/// file says now.
fn write_afresh(out_dir: &Path, stem: &str, bytes: &[u8]) -> PathBuf {
    for old in std::fs::read_dir(out_dir).into_iter().flatten().flatten() {
        let name = old.file_name().to_string_lossy().into_owned();
        if name.starts_with(stem) && name.ends_with(".pak") {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let path = out_dir.join(format!("{stem}-{}.pak", now.map_or(0, |t| t.as_millis())));
    std::fs::write(&path, bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    path
}
