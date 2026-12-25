//! `gc_mapcheck check [FILE|DIR]...` validates maps (default `data/maps` and
//! `data/maps/siege`);
//! `gc_mapcheck png FILE OUT.png` draws one; `gc_mapcheck gen RECIPE SIZE
//! SEED OUT.ron` writes the map a recipe makes from a seed, so a good one
//! can become a hand-tuned map: a Field Battle recipe (Pass, Ford, Hill or
//! Open, the Wilds as Plains, Mixed or Wild, or grown land as Land-Plains,
//! Land-Mixed or Land-Wild, or with measured fairness as Measured-Plains
//! and so on, `Measured-Wild:3` for three players round a ring, or 5) takes a size in tiles, as
//! do the big Conquest Wilds (Conquest-Plains, Conquest-Mixed or
//! Conquest-Wild, 512 tiles and up); the launch maps (docs/47, stage 7)
//! as the lobby makes them, `HollowLung` or `Marrowfen` (the lobby's
//! spelling, `hollow-lung` or `Hollow Lung`, does too), at 320, 448 or
//! 640 tiles; a Conquest recipe (Teeth, Bowl or
//! Fen) takes Duel, Skirmish or Warfield and rerolls the seed until the
//! checker passes the map; `gc_mapcheck battle AREA ROUTE FEATURE FORT SEED OUT.ron`
//! writes a campaign battle map (FORT is `fort` or `open`).

use gc_map::conquest::{CONQUEST_SIZES, ConquestRecipe};
use gc_map::grown::{Fairness, Preset};
use gc_map::wilds::Wildness;
use gc_mapcheck::{Map, MapDef, check, generate, preview};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn png_cmd(src: &str, out: &str) -> Result<(), String> {
    let map = Map::build(&MapDef::load(Path::new(src))?);
    let (side, rgb) = preview::render(&map, if map.tiles > 192 { 3 } else { 4 });
    std::fs::write(out, preview::png(side, &rgb)).map_err(|e| format!("{out}: {e}"))
}

fn gen_cmd(recipe: &str, size: &str, seed: &str, out: &str) -> Result<(), String> {
    let seed = seed.parse().map_err(|_| format!("{seed} isn't a seed"))?;
    // (`Measured-Wild:3`: the land made for that many players.)
    let (recipe, players) = match recipe.split_once(':') {
        Some((recipe, n)) => (recipe, n.parse().map_err(|_| format!("{n} isn't a count"))?),
        None => (recipe, 0),
    };
    let measured = recipe
        .get(..9)
        .is_some_and(|p| p.eq_ignore_ascii_case("measured-"));
    if players != 0 && !(measured && matches!(players, 3 | 5)) {
        return Err(format!(
            "only Measured land is made for a count of players, 3 or 5 (not {recipe}:{players})"
        ));
    }
    let is = |name: &str| name.eq_ignore_ascii_case(recipe);
    // (A launch map by its lobby name too: `Hollow Lung`, `hollow-lung`.)
    let plain = |name: &str| -> String {
        (name.chars())
            .filter(|c| c.is_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let tiles = || {
        size.parse()
            .map_err(|_| format!("{size} isn't a size in tiles"))
    };
    let def = if let Some(field) = gc_map::recipe::Recipe::ALL
        .into_iter()
        .find(|r| is(r.name()))
    {
        gc_map::recipe::describe(field, tiles()?, seed)
    } else if let Some(wild) = Wildness::ALL.into_iter().find(|w| is(w.name())) {
        let tiles = tiles()?;
        if tiles < gc_map::wilds::MIN_TILES {
            return Err(format!(
                "the Wilds are {} tiles or more",
                gc_map::wilds::MIN_TILES
            ));
        }
        gc_map::wilds::describe(tiles, seed, wild)
    } else if let Some((wild, (_, fairness))) = Wildness::ALL
        .into_iter()
        .flat_map(|w| {
            [
                ("Land", Fairness::Mirrored),
                ("Measured", Fairness::Measured),
            ]
            .map(|f| (w, f))
        })
        .find(|(w, (kind, _))| is(&format!("{kind}-{}", w.name())))
    {
        let tiles = tiles()?;
        if tiles < gc_map::grown::MIN_TILES {
            return Err(format!(
                "grown land is {} tiles or more",
                gc_map::grown::MIN_TILES
            ));
        }
        gc_map::grown::describe(tiles, seed, wild, fairness, players)
    } else if let Some(wild) = Wildness::ALL
        .into_iter()
        .find(|w| is(&format!("ConquestLand-{}", w.name())))
    {
        // (The lobby's "Land" Conquest maps.)
        gc_map::grown::describe_conquest(tiles()?, seed, wild)
            .ok_or_else(|| format!("{size} isn't a size the Conquest maps come in"))?
    } else if let Some(wild) = Wildness::ALL
        .into_iter()
        .find(|w| is(&format!("Conquest-{}", w.name())))
    {
        let tiles = tiles()?;
        gc_map::conquest::describe_wilds(tiles, seed, wild).ok_or_else(|| {
            format!(
                "the Conquest Wilds are {} to {} tiles",
                gc_map::conquest::WILDS_TILES.start(),
                gc_map::conquest::WILDS_TILES.end()
            )
        })?
    } else if let Some(preset) = Preset::LAUNCH
        .into_iter()
        .find(|p| plain(p.name()) == plain(recipe))
    {
        // A launch map (docs/47, stage 7), as the lobby makes it.
        gc_map::grown::describe_conquest_preset(tiles()?, seed, Wildness::Plains, preset)
            .ok_or_else(|| format!("{} isn't a size the Conquest maps come in", size))?
    } else if let Some(conquest) = ConquestRecipe::ALL.into_iter().find(|r| is(r.name())) {
        let size = named(&CONQUEST_SIZES, size)?;
        let (used, def) = generate(conquest, size, seed).map_err(|e| e.join("\n"))?;
        if used != seed {
            eprintln!("seed {seed} failed the checker; seed {used} passed");
        }
        def
    } else {
        return Err(format!("no recipe called {recipe}"));
    };
    std::fs::write(out, def.to_ron()).map_err(|e| format!("{out}: {e}"))
}

/// The value of `T` whose `Debug` name is `name`, ignoring case.
fn named<T: std::fmt::Debug + Copy>(all: &[T], name: &str) -> Result<T, String> {
    all.iter()
        .copied()
        .find(|v| format!("{v:?}").eq_ignore_ascii_case(name))
        .ok_or_else(|| {
            let names: Vec<String> = all.iter().map(|v| format!("{v:?}")).collect();
            format!("{name} isn't one of {}", names.join(", "))
        })
}

fn battle_cmd(args: &[String]) -> Result<(), String> {
    use gc_map::battle::{Area, Feature, Region, Route, battle_map};
    let [area, route, feature, fort, seed, out] = args else {
        return Err("battle takes AREA ROUTE FEATURE FORT SEED OUT.ron".into());
    };
    let region = Region {
        area: named(&Area::ALL, area)?,
        route: named(&Route::ALL, route)?,
        feature: named(&Feature::ALL, feature)?,
        fort: match fort.to_ascii_lowercase().as_str() {
            "fort" => true,
            "open" => false,
            _ => return Err(format!("{fort} isn't fort or open")),
        },
    };
    let seed = seed.parse().map_err(|_| format!("{seed} isn't a seed"))?;
    std::fs::write(out, battle_map(region, seed).to_ron()).map_err(|e| format!("{out}: {e}"))
}

fn files(args: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let roots: Vec<PathBuf> = if args.is_empty() {
        // The Conquest maps, and the Siege story maps (docs/48).
        vec!["data/maps".into(), "data/maps/siege".into()]
    } else {
        args.iter().map(PathBuf::from).collect()
    };
    for root in roots {
        if root.is_dir() {
            let entries = match std::fs::read_dir(&root) {
                Ok(e) => e,
                Err(e) => {
                    eprintln!("{}: {e}", root.display());
                    continue;
                }
            };
            let mut found: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "ron"))
                .collect();
            found.sort();
            out.extend(found);
        } else {
            out.push(root);
        }
    }
    out
}

/// A command's result as the exit code, its error printed.
fn exit(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("check") | None => {
            let paths = files(args.get(1..).unwrap_or(&[]));
            if paths.is_empty() {
                eprintln!("no maps found");
                return ExitCode::FAILURE;
            }
            let mut failed = false;
            for path in paths {
                match MapDef::load(&path) {
                    Err(e) => {
                        println!("{e}");
                        failed = true;
                    }
                    Ok(def) => {
                        let r = check(&def);
                        println!("{} ({}) hash {}", r.name, path.display(), r.hash);
                        for n in &r.notes {
                            println!("    {n}");
                        }
                        for w in &r.warnings {
                            println!("  warning: {w}");
                        }
                        for e in &r.errors {
                            println!("  ERROR: {e}");
                        }
                        println!("  {}", if r.ok() { "ok" } else { "FAILED" });
                        failed |= !r.ok();
                    }
                }
            }
            if failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Some("png") if args.len() == 3 => exit(png_cmd(&args[1], &args[2])),
        Some("gen") if args.len() == 5 => exit(gen_cmd(&args[1], &args[2], &args[3], &args[4])),
        Some("battle") => exit(battle_cmd(&args[1..])),
        _ => {
            eprintln!(
                "usage: gc_mapcheck check [FILE|DIR]...\n       gc_mapcheck png FILE OUT.png\n       gc_mapcheck gen RECIPE SIZE SEED OUT.ron\n         (RECIPE: Pass Ford Hill Open, Plains Mixed Wild, Land-* Measured-*, Conquest-* ConquestLand-*, Teeth Bowl Fen, HollowLung Marrowfen)\n       gc_mapcheck battle AREA ROUTE FEATURE fort|open SEED OUT.ron"
            );
            ExitCode::FAILURE
        }
    }
}
