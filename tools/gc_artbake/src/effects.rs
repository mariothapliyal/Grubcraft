//! `gc_artbake --effects`: the battle effects' picture sheets
//! ([`gc_assets::effects`]) from their PNGs in the project's shared folder
//! (`revamp/effects/NAME/NAME_MAP.png`) into one pack of BC7 maps. The pack
//! is not in the repository yet, as the revamp's model packs are not: copy it
//! to `assets/revamp/effects/`.

use std::path::Path;

use gc_assets::effects::{ACROSS, Effects, FRAMES, Kind, SHEETS, Sheet, Shown, mips_of};

use crate::Image;
use crate::textures::{compress, load_png};

/// Where the pack goes, from the repository's root.
pub const DEFAULT_OUT: &str = "assets/revamp/effects/effects.pak";
/// How solid (of 255) a texel must be to count as showing.
const SHOWS: u8 = 3;

/// Bake every sheet found under `shared`.
pub fn run(shared: &Path, out: &Path) -> Result<(), String> {
    let dir = shared.join("revamp/effects");
    let (mut boxes, mut small, mut large) = (Vec::new(), Vec::new(), Vec::new());
    for sheet in &SHEETS {
        let maps: Vec<Image> = sheet
            .maps()
            .iter()
            .map(|map| {
                let img = load_png(&dir.join(format!("{0}/{0}_{map}.png", sheet.name)))?;
                let side = sheet.side();
                if (img.width as u32, img.height as u32) != (side, side) {
                    return Err(format!("{}: {map} is not {side} square", sheet.name));
                }
                Ok(img)
            })
            .collect::<Result<_, String>>()?;
        // How solid it is: the first map says it for both.
        let cover: Vec<u8> = maps[0].rgba.iter().skip(3).step_by(4).copied().collect();
        boxes.extend(shown(sheet, &cover, &maps));
        for map in &maps {
            let blocks = compress(&mips(sheet, &map.rgba, &cover));
            if sheet.large { &mut large } else { &mut small }.extend(blocks);
        }
        println!("{}", sheet.name);
    }
    let pack = Effects {
        boxes: &boxes,
        small: &small,
        large: &large,
    }
    .write();
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(out, &pack).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("{}: {:.1} MB", out.display(), pack.len() as f64 / 1e6);
    Ok(())
}

/// The part of each picture that shows, a texel wider all round so that
/// filtering finds nothing cut off.
fn shown(sheet: &Sheet, cover: &[u8], maps: &[Image]) -> Vec<Shown> {
    let side = sheet.side() as usize;
    let cell = side / ACROSS;
    (0..FRAMES)
        .map(|f| {
            let (ox, oy) = ((f % ACROSS) * cell, (f / ACROSS) * cell);
            let (mut lo, mut hi) = ([cell; 2], [0; 2]);
            for y in 0..cell {
                for x in 0..cell {
                    let at = (oy + y) * side + ox + x;
                    // A burst's flame, and a pane's glint, can shine where
                    // hardly anything covers.
                    let shines = match sheet.kind {
                        Kind::Burst => maps[1].rgba[at * 4 + 3],
                        Kind::Glass => maps[0].rgba[at * 4 + 2],
                        _ => 0,
                    };
                    if cover[at].max(shines) >= SHOWS {
                        lo = [lo[0].min(x), lo[1].min(y)];
                        hi = [hi[0].max(x + 1), hi[1].max(y + 1)];
                    }
                }
            }
            if hi[0] == 0 {
                return [0; 4];
            }
            let share = |texels: usize| (texels.min(cell) * 255) as f32 / cell as f32;
            [
                share(lo[0].saturating_sub(1)).floor() as u8,
                share(lo[1].saturating_sub(1)).floor() as u8,
                share(hi[0] + 1).ceil() as u8,
                share(hi[1] + 1).ceil() as u8,
            ]
        })
        .collect()
}

/// A map and its mips. What a texel says counts by how solid it is there
/// (nothing is said where nothing shows), and the emptiness round a cloud
/// takes on its nearest edge's values, so an edge has no dark line. The
/// fourth channel is averaged plainly, except the depth of a cloud.
fn mips(sheet: &Sheet, rgba: &[u8], cover: &[u8]) -> Vec<(u32, Vec<u8>)> {
    let mut side = sheet.side() as usize;
    let depth_last = rgba.iter().skip(3).step_by(4).ne(cover.iter()) && sheet.kind == Kind::Smoke;
    // What adds up as light is plain; what describes a surface is weighted.
    let weighted: [bool; 4] = match sheet.kind {
        Kind::Fire => [false, false, true, false],
        Kind::Glass => [true, true, false, false],
        _ => [true, true, true, depth_last],
    };
    let mut px: Vec<[f32; 5]> = rgba
        .chunks_exact(4)
        .zip(cover)
        .map(|(p, &c)| {
            // A little weight everywhere keeps what is there.
            let w = f32::from(c) / 255.0 + 1e-4;
            [
                f32::from(p[0]),
                f32::from(p[1]),
                f32::from(p[2]),
                f32::from(p[3]),
                w,
            ]
        })
        .collect();
    fill_empty(&mut px, side, &weighted);
    let mut out = Vec::new();
    for mip in 0..mips_of(sheet.side()) {
        if mip > 0 {
            let half = side / 2;
            let mut next = Vec::with_capacity(half * half);
            for y in 0..half {
                for x in 0..half {
                    let mut sum = [0.0; 5];
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let p = px[(2 * y + dy) * side + 2 * x + dx];
                        for c in 0..4 {
                            sum[c] += p[c] * if weighted[c] { p[4] } else { 0.25 };
                        }
                        sum[4] += p[4];
                    }
                    for c in 0..4 {
                        if weighted[c] {
                            sum[c] /= sum[4];
                        }
                    }
                    sum[4] *= 0.25;
                    next.push(sum);
                }
            }
            px = next;
            side = half;
        }
        let bytes = (px.iter())
            .flat_map(|p| [0, 1, 2, 3].map(|c| p[c].round().clamp(0.0, 255.0) as u8))
            .collect();
        out.push((side as u32, bytes));
    }
    out
}

/// Spread the values at the clouds' edges a few texels out into the
/// emptiness round them.
fn fill_empty(px: &mut [[f32; 5]], side: usize, weighted: &[bool; 4]) {
    let mut known: Vec<bool> = px.iter().map(|p| p[4] > 0.004).collect();
    for _ in 0..4 {
        let mut found = Vec::new();
        for y in 1..side - 1 {
            for x in 1..side - 1 {
                let at = y * side + x;
                if known[at] {
                    continue;
                }
                let near = [at - 1, at + 1, at - side, at + side];
                let n = near.iter().filter(|&&n| known[n]).count();
                if n > 0 {
                    let mut p = px[at];
                    for c in (0..4).filter(|&c| weighted[c]) {
                        let sum: f32 = near.iter().filter(|&&n| known[n]).map(|&n| px[n][c]).sum();
                        p[c] = sum / n as f32;
                    }
                    found.push((at, p));
                }
            }
        }
        for (at, p) in found {
            px[at] = p;
            known[at] = true;
        }
    }
}
