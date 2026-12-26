//! Bake the game data (`data/*.ron`) into the asset pack embedded in the
//! executable, so a build can never run with stale or mismatched data.

use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let data_dir = manifest_dir.join("../../data");
    println!("cargo:rerun-if-changed={}", data_dir.display());
    for file in gc_bake::DATA_FILES {
        println!("cargo:rerun-if-changed={}", data_dir.join(file).display());
    }

    let baked = match gc_bake::bake(&data_dir) {
        Ok(b) => b,
        Err(e) => {
            // Shows up as a build error pointing at the bad definition.
            eprintln!("error: game data failed to bake: {e}");
            std::process::exit(1);
        }
    };
    // The build's commit, so players can tell builds apart in the lobby
    // (the version gate compares the sim version instead), and its time, so
    // the updater can tell a newer build from an older one (src/updater.rs).
    let head = std::process::Command::new("git")
        .args(["log", "-1", "--abbrev=7", "--format=%h %ct", "HEAD"])
        .current_dir(&manifest_dir)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_default();
    let mut head = head.split_whitespace();
    let commit = head.next().unwrap_or("local");
    let commit_time: u64 = head.next().and_then(|t| t.parse().ok()).unwrap_or(0);
    println!("cargo:rustc-env=GRUBCRAFT_COMMIT={commit}");
    println!("cargo:rustc-env=GRUBCRAFT_COMMIT_TIME={commit_time}");
    // The bundle scripts set GRUBCRAFT_UPDATES (src/updater.rs, Channel):
    // only the zips players download update themselves, never a development
    // build.
    println!("cargo:rerun-if-env-changed=GRUBCRAFT_UPDATES");
    let updates = std::env::var("GRUBCRAFT_UPDATES").unwrap_or_default();
    println!("cargo:rustc-env=GRUBCRAFT_UPDATES={updates}");
    let git_head = manifest_dir.join("../../.git/HEAD");
    if git_head.exists() {
        println!("cargo:rerun-if-changed={}", git_head.display());
        println!(
            "cargo:rerun-if-changed={}",
            manifest_dir.join("../../.git/refs/heads").display()
        );
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out_dir.join("grubcraft.pak"), &baked.pack).expect("write baked pack");

    // The unit viewer's catalog (units and heroes of every roster, in words).
    let catalog = gc_bake::viewer::catalog(&data_dir).expect("unit viewer catalog");
    std::fs::write(
        out_dir.join("viewer_catalog.rs"),
        gc_bake::viewer::catalog_source(&catalog),
    )
    .expect("write viewer catalog");
}
