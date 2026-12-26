//! `--table`: a model pack's triangles and vertices, model by model and level
//! by level.

use std::collections::BTreeSet;
use std::path::Path;

use gc_assets::model::{LODS, Models};

use crate::packs::with_models;

/// Print `triangles/vertices/vertices a triangle` for every level.
pub fn print(path: &Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    with_models(&bytes, |m| {
        table(m);
        Ok(())
    })
}

fn table(m: &Models<'_>) {
    let mut sums = [(0usize, 0usize); LODS];
    for r in m.models {
        let mut line = format!("{:<24}", r.name());
        for (lod, &[first, count]) in r.lods.iter().enumerate() {
            let used: BTreeSet<u16> = m.indices[first as usize..(first + count) as usize]
                .iter()
                .copied()
                .collect();
            let (t, v) = (count as usize / 3, used.len());
            sums[lod] = (sums[lod].0 + t, sums[lod].1 + v);
            line += &format!(" | {t:>5} {v:>5} {:.2}", v as f32 / t as f32);
        }
        println!("{line}");
    }
    let n = m.models.len().max(1);
    for (lod, (t, v)) in sums.iter().enumerate() {
        println!(
            "mean of {n}, level {lod}: {} triangles, {} vertices, {:.2} a triangle",
            t / n,
            v / n,
            *v as f32 / (*t).max(1) as f32
        );
    }
}
