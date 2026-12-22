//! Golden replays: every recorded battle in `replays/` must still play out
//! exactly as it was recorded. CI runs this on macOS, Windows and Linux, so
//! it also checks that every platform plays them identically (what lets Mac
//! and Windows players share a lockstep match).
//!
//! A failure means the simulation now behaves differently. If that is
//! intended, re-bless the replays in the same pull request and say why:
//! `cargo run --release -p gc_replay -- bless replays`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gc_replay::{Replay, pinned_table};
use gc_sim::{Command, SIM_VERSION, World};

/// Every golden replay, by file.
fn goldens() -> Vec<(PathBuf, Replay)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../replays");
    let files = gc_replay::files_in(&folder).expect("the replays folder");
    assert!(files.len() >= 4, "golden replays missing from {folder:?}");
    files
        .into_iter()
        .map(|file| {
            let replay = Replay::load(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            (file, replay)
        })
        .collect()
}

/// Ticks between the copies in [`plays_by_copies`]: prime, so that over the
/// goldens they are taken at every moment of a second.
const COPY_EVERY: u32 = 97;

/// Play `replay` against its recorded hashes, with the world giving way to
/// a copy of itself on the way, first of all before the first tick. The
/// first tick that didn't go as recorded, or that a copy didn't play like
/// the world it was copied from.
fn plays_by_copies(replay: &Replay) -> Result<(), u32> {
    let recorded = |world: &World| match replay.checkpoint_at(world.tick_count()) {
        Some(hash) if hash != world.state_hash() => Err(world.tick_count()),
        _ => Ok(()),
    };
    let mut world = replay.new_world();
    recorded(&world)?;
    for tick in 0..replay.ticks {
        let commands = replay.commands_at(tick);
        if tick.is_multiple_of(COPY_EVERY) {
            let mut copy = world.clone();
            world.tick(commands);
            copy.tick(commands);
            // What the screen is told of a tick, no hash counts.
            if copy.events() != world.events() || copy.blows() != world.blows() {
                return Err(tick + 1);
            }
            world = copy;
        } else {
            world.tick(commands);
        }
        recorded(&world)?;
    }
    Ok(())
}

/// Every golden plays as it was recorded, even by a chain of copies of its
/// world: what a twin on another core, a replay's bookmarks and a match
/// carried on all lean on.
#[test]
fn golden_replays_play_as_recorded() {
    let mut failures = Vec::new();
    let mut strays = Vec::new();
    for (file, replay) in &goldens() {
        let Err(tick) = plays_by_copies(replay) else {
            continue;
        };
        // Is it the rules, or only the copies?
        match replay.verify() {
            Err(d) => failures.push(format!("{}: {d}", file.display())),
            Ok(_) => strays.push(format!("{}: by tick {tick}", file.display())),
        }
    }
    assert!(
        failures.is_empty(),
        "golden replays no longer play as recorded (re-bless them if this is intended: \
         cargo run --release -p gc_replay -- bless replays):\n{}",
        failures.join("\n")
    );
    assert!(
        strays.is_empty(),
        "a copy of a world doesn't go on as the world itself (is there something a copy \
         has less of, as `Room` in gc_sim keeps it from?):\n{}",
        strays.join("\n")
    );
}

/// Between them the goldens give every kind of command, so a change to how
/// any of them plays out shows up. A new kind of command fails to compile
/// here until `kind` names it; add the name to `KINDS` too, and this test
/// fails until a golden gives it.
#[test]
fn the_goldens_cover_every_kind_of_command() {
    let kind = |c: &Command| match c {
        Command::SpawnRegiment { .. } => "SpawnRegiment",
        Command::MoveTo { .. } => "MoveTo",
        Command::Attack { .. } => "Attack",
        Command::AttackMove { .. } => "AttackMove",
        Command::Then { .. } => "Then",
        Command::RemoveRegiment { .. } => "RemoveRegiment",
        Command::TuneUnit { .. } => "TuneUnit",
        Command::SetFormation { .. } => "SetFormation",
        Command::DeployZone { .. } => "DeployZone",
        Command::Ready => "Ready",
        Command::SpawnStructure { .. } => "SpawnStructure",
        Command::AttackStructure { .. } => "AttackStructure",
        Command::RemoveStructure { .. } => "RemoveStructure",
        Command::Gather { .. } => "Gather",
        Command::Trade { .. } => "Trade",
        Command::Build { .. } => "Build",
        Command::Clear { .. } => "Clear",
        Command::Fell { .. } => "Fell",
        Command::Dump { .. } => "Dump",
        Command::Construct { .. } => "Construct",
        Command::CallOff { .. } => "CallOff",
        Command::Train { .. } => "Train",
        Command::Untrain { .. } => "Untrain",
        Command::Upgrade { .. } => "Upgrade",
        Command::Rally { .. } => "Rally",
        Command::FallBack { .. } => "FallBack",
        Command::Brace { .. } => "Brace",
        Command::Hold { .. } => "Hold",
        Command::Skirmish { .. } => "Skirmish",
        Command::Run { .. } => "Run",
        Command::HandOver { .. } => "HandOver",
        Command::UsePower { .. } => "UsePower",
        Command::Cast { .. } => "Cast",
        Command::Evolve { .. } => "Evolve",
        Command::Ransom { .. } => "Ransom",
        Command::Recruit { .. } => "Recruit",
        Command::SpawnHero { .. } => "SpawnHero",
        Command::SpawnCopy { .. } => "SpawnCopy",
        Command::Execute { .. } => "Execute",
        Command::Barter { .. } => "Barter",
        Command::Gift { .. } => "Gift",
        Command::Hire { .. } => "Hire",
        Command::Dismiss { .. } => "Dismiss",
        Command::Rumour { .. } => "Rumour",
        Command::BuyItem { .. } => "BuyItem",
        Command::Rob { .. } => "Rob",
        Command::HireCompany { .. } => "HireCompany",
        Command::DismissCompany { .. } => "DismissCompany",
        Command::Outbid { .. } => "Outbid",
        Command::FocusTower { .. } => "FocusTower",
        Command::SetGate { .. } => "SetGate",
        Command::Spillway { .. } => "Spillway",
        Command::LightBeacon { .. } => "LightBeacon",
        Command::BuildWall { .. } => "BuildWall",
        Command::DrawLine { .. } => "DrawLine",
        Command::PlanLine { .. } => "PlanLine",
        Command::PlanWall { .. } => "PlanWall",
        Command::DropPlan { .. } => "DropPlan",
        Command::WorkPlan { .. } => "WorkPlan",
        Command::RaiseWall { .. } => "RaiseWall",
        Command::Torches { .. } => "Torches",
        Command::ManWall { .. } => "ManWall",
        Command::Climb { .. } => "Climb",
        Command::PlantStakes { .. } => "PlantStakes",
        Command::Burn { .. } => "Burn",
        Command::Concede => "Concede",
        Command::Steer { .. } => "Steer",
        Command::Strike { .. } => "Strike",
        Command::Guard { .. } => "Guard",
    };
    const KINDS: [&str; 66] = [
        "SpawnRegiment",
        "MoveTo",
        "Attack",
        "AttackMove",
        "Then",
        "RemoveRegiment",
        "TuneUnit",
        "SetFormation",
        "DeployZone",
        "Ready",
        "SpawnStructure",
        "AttackStructure",
        "RemoveStructure",
        "Gather",
        "Trade",
        "Build",
        "Clear",
        "Fell",
        "Dump",
        "Construct",
        "CallOff",
        "Train",
        "Untrain",
        "Upgrade",
        "Rally",
        "FallBack",
        "Brace",
        "HandOver",
        "UsePower",
        "Cast",
        "Evolve",
        "FocusTower",
        "SetGate",
        "Spillway",
        "LightBeacon",
        "BuildWall",
        "DrawLine",
        "PlanLine",
        "PlanWall",
        "DropPlan",
        "WorkPlan",
        "RaiseWall",
        "Torches",
        "ManWall",
        "Climb",
        "Burn",
        "PlantStakes",
        "Concede",
        "Ransom",
        "Recruit",
        "SpawnHero",
        "Execute",
        "Barter",
        "Gift",
        "Hire",
        "Dismiss",
        "Rumour",
        "BuyItem",
        "Rob",
        "HireCompany",
        "DismissCompany",
        "Outbid",
        "SpawnCopy",
        "Steer",
        "Strike",
        "Guard",
    ];
    let seen: BTreeSet<&str> = goldens()
        .iter()
        .flat_map(|(_, replay)| replay.turns.iter().flat_map(|(_, c)| c))
        .map(|c| kind(&c.command))
        .collect();
    let missing: Vec<&str> = KINDS.into_iter().filter(|k| !seen.contains(k)).collect();
    assert!(missing.is_empty(), "no golden gives {missing:?}");
}

/// How the goldens played under [`SIM_VERSION`] (and were blessed with it).
/// A change that makes them play differently must bump `SIM_VERSION`, so
/// that other builds and old replays know: this table then fails, and is
/// rewritten by `cargo run --release -p gc_replay -- pin` (or by
/// `scripts/rules-bump.py`, which also takes the next free version).
const PINNED: (u32, &[(&str, u64)]) = (
    126,
    &[
        ("conquest-companies-1v1", 0x674e393ed9a511a2),
        ("conquest-dam-1v1", 0xfacbb89942f0d439),
        ("conquest-evolve-tithe-1v1", 0x0d0e8928fa3bc6dd),
        ("conquest-frontier-1v1", 0x11f4fc1d5eb854ec),
        ("conquest-hamlets-1v1", 0x7555151a33339e35),
        ("conquest-heroes-1v1", 0x29ceac81a62d8fc9),
        ("conquest-heroes-possessed", 0xfac8a3cde5c8009a),
        ("conquest-mercenaries-1v1", 0xaab22f26b2c1f4c7),
        ("conquest-prisoners-1v1", 0x690d9cb77e9463c9),
        ("conquest-ribcage-1v1", 0x583686b769e6cb65),
        ("conquest-river-1v1", 0x2e51e3e2a9e6d724),
        ("conquest-siege-1v1", 0xa5cfea957c8caf81),
        ("conquest-titan-1v1", 0xe57ed17635ba0d3b),
        ("field-1v1", 0x25353554e6fd21a2),
        ("field-2v2", 0x967ae290b78b1c84),
        ("field-8000pt-2v2", 0x4382d755fe3fdcf4),
        ("field-brace-1v1", 0xed5e6923aa4baa05),
        ("field-brigade-1v1", 0x95ddf4f4497c2809),
        ("field-champions-1v1", 0xec31c6c151f3db9b),
        ("field-deploy-1v1", 0x48d8b39d4e631e53),
        ("field-fire-1v1", 0x6ea7aa399cf39cbc),
        ("field-flood-1v1", 0x92477263ef332ee3),
        ("field-handover-2v2", 0xf66708aca8e6e08d),
        ("field-heroes-1v1", 0x6fd71db37dc99b37),
        ("field-new-orders-1v1", 0xd68821e21f3ba7b3),
        ("field-night-rain-1v1", 0x1f90ebcdf2d1c412),
        ("field-orders-1v1", 0x710d013d43318d4e),
        ("field-river-storm-1v1", 0x14f05c5069ec1bd5),
        ("field-woods-1v1", 0x05e7ccc5c0390755),
        ("restaged-1v1", 0x2b5bb177c5f55d8d),
        ("sandbox-tuning", 0x740a0d9d29fd4d5a),
    ],
);

#[test]
fn the_sim_version_changes_when_the_goldens_do() {
    let goldens = goldens();
    let table = pinned_table(
        goldens
            .iter()
            .map(|(file, replay)| (file.file_stem().unwrap().to_string_lossy(), replay)),
    );
    assert_eq!(
        PINNED.0, SIM_VERSION,
        "SIM_VERSION changed: bless the goldens, then run \
         `cargo run --release -p gc_replay -- pin`, which writes\n{table}"
    );
    for (file, replay) in &goldens {
        let name = file.file_stem().unwrap().to_string_lossy();
        assert_eq!(
            replay.header.sim_version,
            Some(SIM_VERSION),
            "{name} wasn't blessed under this sim version: \
             cargo run --release -p gc_replay -- bless replays"
        );
        let pinned = PINNED.1.iter().find(|(n, _)| *n == name).map(|&(_, f)| f);
        assert_eq!(
            pinned,
            Some(replay.fingerprint()),
            "{name} plays differently from how it did under sim version {SIM_VERSION} \
             (or is new). If the sim changed, bump gc_sim::SIM_VERSION, bless, and run \
             `cargo run --release -p gc_replay -- pin` (when main took your number first, \
             `python3 scripts/rules-bump.py` catches up); the table now is\n{table}"
        );
    }
}
