//! The bank of real recordings, `assets/audio/recorded.gcsnd`, laid over the
//! synthesised one ([`gc_audio::Bank::over`]).
//!
//! It is packed from a folder of finished 16-bit WAV files, named after the
//! sound they are: `Clash.wav`, or `Clash-1.wav`, `Clash-2.wav` for its takes.
//! Beds and music loop; everything else plays once. A stereo file stays
//! stereo. The recordings are far too big for git, so the folder is the
//! project's own (`assets/audio/README.md` says where, and where each one
//! came from), and CI can only check that the bank is the one its manifest
//! was written with, and that every sound it holds is known.

use crate::voices::read_wav;
use gc_assets::manifest::{Manifest, hash_hex};
use gc_audio::{Bank, ClipSource, SoundId, write_bank};
use std::path::{Path, PathBuf};

pub const PATH: &str = "assets/audio/recorded.gcsnd";
const HEADER: &str = "Written by `cargo run -p gc_sfx -- --recorded DIR` beside recorded.gcsnd and\n\
    checked by `cargo run -p gc_sfx -- --check` in CI. Do not edit by hand.\n\
    Where each recording comes from: assets/audio/README.md.\n\
    Hashes are XXH3-128.";

struct Take {
    id: SoundId,
    number: u32,
    rate: u32,
    left: Vec<i16>,
    right: Option<Vec<i16>>,
}

/// `Clash-2` as the sound and the take's number.
fn named(stem: &str) -> Option<(SoundId, u32)> {
    let (name, number) = match stem.split_once('-') {
        Some((name, number)) => (name, number.parse().ok()?),
        None => (stem, 0),
    };
    let id = SoundId::ALL
        .into_iter()
        .find(|id| format!("{id:?}") == name)?;
    Some((id, number))
}

/// Pack the WAV files in `dir`.
pub fn pack(dir: &Path) -> Result<(), String> {
    let mut takes = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|e| e != "wav") {
            continue;
        }
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let (id, number) = named(&stem).ok_or_else(|| format!("{stem}: no such sound"))?;
        let bytes = std::fs::read(&path).map_err(|e| format!("{stem}: {e}"))?;
        let (rate, channels, samples) = read_wav(&bytes).map_err(|e| format!("{stem}: {e}"))?;
        let side = |k: usize| samples.iter().skip(k).step_by(channels).copied().collect();
        takes.push(Take {
            id,
            number,
            rate,
            left: side(0),
            right: (channels == 2).then(|| side(1)),
        });
    }
    takes.sort_by_key(|t| (t.id as u8, t.number));
    let sources: Vec<ClipSource> = takes
        .iter()
        .map(|t| ClipSource {
            id: t.id,
            rate: t.rate,
            looped: t.id.is_bed() || t.id.is_music(),
            pcm: &t.left,
            right: t.right.as_deref(),
        })
        .collect();
    let blob = write_bank(&sources);
    let manifest = manifest(&blob)?;
    let out = PathBuf::from(PATH);
    std::fs::write(&out, &blob).map_err(|e| format!("{PATH}: {e}"))?;
    std::fs::write(super::manifest_path(&out), manifest.render(HEADER))
        .map_err(|e| format!("the manifest: {e}"))?;
    println!("wrote {PATH} ({} takes, {} bytes)", takes.len(), blob.len());
    Ok(())
}

fn manifest(blob: &[u8]) -> Result<Manifest, String> {
    let bank = Bank::parse(blob).map_err(|e| format!("{PATH}: {e}"))?;
    let takes = |id: &SoundId| bank.takes(*id).len();
    let mut m = Manifest::new();
    m.set("manifest", "1");
    let sounds = SoundId::ALL.iter().filter(|id| takes(id) > 0).count();
    m.set("sounds", &sounds.to_string());
    let all: usize = SoundId::ALL.iter().map(takes).sum();
    m.set("takes", &all.to_string());
    m.set("bank", &hash_hex(blob));
    m.set("bank_bytes", &blob.len().to_string());
    Ok(m)
}

/// The sounds the committed bank has recordings of, once it is found to be
/// what its manifest says.
pub fn check() -> Result<(), String> {
    let blob = std::fs::read(PATH).map_err(|e| format!("{PATH}: {e}"))?;
    let path = super::manifest_path(Path::new(PATH));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let found = Manifest::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if found == manifest(&blob)? {
        return Ok(());
    }
    Err(format!(
        "{} does not match {PATH}\nRun `cargo run -p gc_sfx -- --recorded DIR` and commit both.",
        path.display()
    ))
}
