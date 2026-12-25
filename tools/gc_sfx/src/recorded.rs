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

/// A 16-bit PCM WAV: its rate and its one or two channels.
fn read_wav(path: &Path) -> Result<(u32, Vec<i16>, Option<Vec<i16>>), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let u32_at = |at: usize| u32::from(u16_at(at)) | u32::from(u16_at(at + 2)) << 16;
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let (mut at, mut format) = (12, None);
    while at + 8 <= bytes.len() {
        let len = u32_at(at + 4) as usize;
        let body = at + 8;
        let end = (body + len).min(bytes.len());
        match &bytes[at..at + 4] {
            b"fmt " if end - body >= 16 => {
                if u16_at(body + 14) != 16 {
                    return Err("not 16-bit".into());
                }
                format = Some((u16_at(body + 2), u32_at(body + 4)));
            }
            b"data" => {
                let (channels, rate) = format.ok_or("no format before the data")?;
                let samples: Vec<i16> = (bytes[body..end].chunks_exact(2))
                    .map(|b| i16::from_le_bytes([b[0], b[1]]))
                    .collect();
                let side = |k: usize| samples.iter().skip(k).step_by(2).copied().collect();
                return match channels {
                    1 => Ok((rate, samples, None)),
                    2 => Ok((rate, side(0), Some(side(1)))),
                    n => Err(format!("{n} channels")),
                };
            }
            _ => {}
        }
        at = body + len + len % 2;
    }
    Err("no data".into())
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
        let (rate, left, right) = read_wav(&path).map_err(|e| format!("{stem}: {e}"))?;
        takes.push(Take {
            id,
            number,
            rate,
            left,
            right,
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
