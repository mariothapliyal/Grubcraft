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
    127,
    &[
        ("conquest-companies-1v1", 0xf106c23e580581f7),
        ("conquest-dam-1v1", 0xe4c5dbc242b3229b),
        ("conquest-evolve-tithe-1v1", 0x4db0395ae08c5794),
        ("conquest-frontier-1v1", 0x5ee43589b8ff5bce),
        ("conquest-hamlets-1v1", 0xb5f3155ed8c5eb1c),
        ("conquest-heroes-1v1", 0x8b7adca94aceb6c1),
        ("conquest-heroes-possessed", 0x51f36e6b49941342),
        ("conquest-mercenaries-1v1", 0xaab22f26b2c1f4c7),
        ("conquest-prisoners-1v1", 0xe15cfdd463c07ab5),
        ("conquest-ribcage-1v1", 0x74d7f07d3d19b00b),
        ("conquest-river-1v1", 0x9d104990351aec3f),
        ("conquest-siege-1v1", 0x1e6f708b38dc0c15),
        ("conquest-titan-1v1", 0xdd1b0b270d231080),
        ("field-1v1", 0xd349bf0b3d9d6882),
        ("field-2v2", 0x1ea74cea5081a0b6),
        ("field-8000pt-2v2", 0xdbba3eef4b3d3d31),
        ("field-brace-1v1", 0x15ae65420431768d),
        ("field-brigade-1v1", 0x21a81c07623285af),
        ("field-champions-1v1", 0xb9463ce43b6159c2),
        ("field-deploy-1v1", 0xbcdc81b83382f7b1),
        ("field-fire-1v1", 0x9fc0f36dbf02171b),
        ("field-flood-1v1", 0x1eb1efb9aec4caa5),
        ("field-handover-2v2", 0xdf2fb30d19b2c484),
        ("field-heroes-1v1", 0x33c11fac2d442f09),
        ("field-new-orders-1v1", 0x6b7b1bb628129a85),
        ("field-night-rain-1v1", 0x7d23a993c030007c),
        ("field-orders-1v1", 0x7e9bd03514bbb664),
        ("field-river-storm-1v1", 0x61aa8177e7c933ea),
        ("field-woods-1v1", 0xdb87e4168799fc00),
        ("restaged-1v1", 0xc26705aac4f2bbc1),
        ("sandbox-tuning", 0x242610b725ebca20),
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
