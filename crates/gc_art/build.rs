//! Tell `src/lib.rs` where everything it embeds is. A crate of its own, so
//! that this runs when the art changes and not whenever the game does.

use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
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
    // What players download never looks in the checkout it was built from.
    println!("cargo:rerun-if-env-changed=GRUBCRAFT_BUNDLED");
    let bundled = std::env::var("GRUBCRAFT_BUNDLED").unwrap_or_default();
    println!("cargo:rustc-env=BUNDLED={bundled}");
    // With `/` on Windows too: the assembler reads `\\` as an escape.
    let slashed = assets.display().to_string().replace('\\', "/");
    println!("cargo:rustc-env=ASSETS={slashed}");
}
