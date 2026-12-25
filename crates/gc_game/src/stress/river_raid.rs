//! A General raids a river (docs/39-water-engine.md, section 5, stage 5):
//! on grown land with a river near its start, the computer player tips
//! rafts into the river above a bridge of an enemy's it can see, for five
//! minutes, as the rafts' budget allows. Its workers must come through
//! and its Grub must not go on rafts. It raids [`RAIDS`] times, with other
//! dice, and each raid must do the bridge harm (24 of 24 did, with 59
//! rafts and 33 strikes).

use gc_ai::Difficulty;
use gc_sim::TICKS_PER_SECOND;
use gc_sim::rivers::debris::RAFT_GRUB;

use super::arena::Real;
use super::{Report, Scenario};
use crate::conquest_golden::{Kit, regiments_of};
use crate::river_ai::{
    BRIDGE_X, BRIDGE_Y, Notes, RAID_SECONDS, Raid, SIDES, START_GRUB, raid_set_up,
};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "river-raid",
    about: "a General tips rafts into the river above an enemy bridge it sees, for five minutes, three times over",
    budget_ms: 30_000,
    run,
};

const RAIDS: u64 = 3;
/// The least debris that must go into the river, in each raid and in all
/// of them together: a raft in time is all one raid may get.
const LEAST_PIECES: usize = 1;
const LEAST_IN_ALL: usize = 5;
/// The most workers of its own it may lose, in each raid.
const MOST_DEAD: usize = 2;

fn run(real: &Real, report: &mut Report) {
    let pieces: usize = (0..RAIDS).map(|luck| raid(real, report, luck)).sum();
    report.check(
        format!("at least {LEAST_IN_ALL} pieces went in over all the raids ({pieces})"),
        pieces >= LEAST_IN_ALL,
    );
}

/// One raid; how many pieces it put in the river.
fn raid(real: &Real, report: &mut Report, luck: u64) -> usize {
    let mut raid = raid_set_up(real, Difficulty::General, START_GRUB, luck);
    raid.bridge(1);
    raid.watcher();
    let worker = Kit::of(&real.data, &real.table, SIDES[0]).worker;
    let workers = regiments_of(&raid.world, 0, worker);
    let bridge_hp = |raid: &Raid| -> u32 {
        let s = raid.world.structures().unwrap();
        BRIDGE_X
            .filter_map(|x| s.iter().find(|v| v.tile == (x, BRIDGE_Y)).map(|v| v.hp))
            .sum()
    };
    let full = bridge_hp(&raid);
    let (mut lowest, mut jammed) = (full, false);
    // Its debris going in: a raft it had ordered can still come to nothing.
    let (mut pieces, mut afloat) = (0, 0);
    let mut notes = Notes::default();
    // What the mind earned, second by second (the rises of its Grub); what
    // it spent on rafts is counted from its journal.
    let mut earned = 0u32;
    let mut last_grub = raid.world.bank(0).map_or(0, |b| b.grub);
    let end = RAID_SECONDS * TICKS_PER_SECOND;
    while raid.world.tick_count() < end {
        let cmds = raid.orders();
        if raid.world.tick_count().is_multiple_of(TICKS_PER_SECOND) {
            notes.read(&raid.minds);
            if let Some(bank) = raid.world.bank(0) {
                earned += bank.grub.saturating_sub(last_grub);
                last_grub = bank.grub;
            }
            lowest = lowest.min(bridge_hp(&raid));
            jammed |= raid.world.flood().rivers().jams().any(|j| j.owner == 1);
        }
        report.tick(&mut raid.world, &cmds);
        let now = raid.world.flood().rivers().debris().owned(0);
        pieces += now.saturating_sub(afloat);
        afloat = now;
    }
    notes.read(&raid.minds);
    let dumps = notes.count("Tipping a raft into the river");
    let spent = dumps as u32 * RAFT_GRUB;
    let alive = regiments_of(&raid.world, 0, worker);
    let dead = workers.iter().filter(|h| !alive.contains(h)).count();
    let label = format!("raid {}", luck + 1);
    let figures = [
        ("pieces put in the river", pieces.to_string()),
        ("rafts ordered", dumps.to_string()),
        ("Grub earned (rises, per second)", earned.to_string()),
        ("Grub for the rafts ordered", spent.to_string()),
        ("bridge hp, full / lowest", format!("{full} / {lowest}")),
        ("jam against its bridge", jammed.to_string()),
        ("its debris afloat at the end", afloat.to_string()),
        ("workers lost", format!("{dead} of {}", workers.len())),
    ];
    for (name, value) in figures {
        report.metric(format!("{label}: {name}"), value);
    }
    report.check(
        format!("{label}: at least {LEAST_PIECES} pieces went in ({pieces})"),
        pieces >= LEAST_PIECES,
    );
    report.check(
        format!("{label}: rafts cost no more than 10% of what it earned, and 12 Grub over"),
        spent <= earned * 10 / 100 + RAFT_GRUB,
    );
    report.check(
        format!("{label}: no more than {MOST_DEAD} of its workers died ({dead})"),
        dead <= MOST_DEAD,
    );
    report.check(
        format!("{label}: a strike or a jam on the bridge"),
        lowest < full || jammed,
    );
    pieces
}
