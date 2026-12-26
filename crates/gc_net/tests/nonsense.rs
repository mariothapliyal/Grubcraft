//! Any player can send any order, and `panic = "abort"` would end the game
//! for everyone at once. So every recorded battle is played here with
//! nonsense mixed into its orders: real orders with a few bytes changed,
//! which keep the regiments, buildings and places of the match, and orders
//! read from bytes drawn at random. Nothing may panic, and the test build
//! has overflow checks on.

use std::path::Path;

use gc_fixed::Pcg32;
use gc_net::wire::{Reader, Writer, read_command, write_command};
use gc_replay::Replay;
use gc_sim::{Command, MAX_PARTIES, PlayerCommand};

/// How many ticks of each battle are played.
const TICKS: u32 = 1200;
/// Nonsense orders a tick.
const EACH_TICK: usize = 4;
/// The orders a changed one is made from.
const REAL: usize = 256;

/// `real` with up to three of its bytes changed, if that is still an order.
fn changed(real: &Command, rng: &mut Pcg32) -> Option<Command> {
    let mut w = Writer::new();
    write_command(&mut w, real);
    for _ in 0..=rng.next_u32() % 3 {
        let at = rng.next_u32() as usize % w.buf.len();
        w.buf[at] = byte(rng);
    }
    read_command(&mut Reader::new(&w.buf))
}

/// An order read from bytes drawn at random, if they are one.
fn drawn(rng: &mut Pcg32) -> Option<Command> {
    let bytes: [u8; 64] = std::array::from_fn(|_| byte(rng));
    read_command(&mut Reader::new(&bytes))
}

/// Often a small number, as places in lists are.
fn byte(rng: &mut Pcg32) -> u8 {
    let v = rng.next_u32();
    let small = v & 0x100 == 0;
    if small { v as u8 % 12 } else { v as u8 }
}

#[test]
fn nonsense_orders_never_panic() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../replays");
    let files = gc_replay::files_in(&folder).expect("the replays folder");
    assert!(files.len() >= 4, "golden replays missing from {folder:?}");
    let next = std::sync::atomic::AtomicUsize::new(0);
    let play = || {
        while let Some(file) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let name = file.file_name().unwrap().to_string_lossy();
            // Said first, so that a panic's output names the battle.
            println!("{name}");
            let replay = Replay::load(file).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(orders_heard(&replay) > 0, "{name}: no order was obeyed");
        }
    };
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get().min(4)) {
            s.spawn(play);
        }
    });
}

/// Play `replay` with nonsense mixed in: how many orders were obeyed.
fn orders_heard(replay: &Replay) -> u32 {
    let mut rng = Pcg32::new(0x6e6f_6e73, 1);
    let mut world = replay.new_world();
    let mut real: Vec<Command> = Vec::new();
    let mut orders: Vec<PlayerCommand> = Vec::new();
    let mut heard = 0;
    for tick in 0..replay.ticks.min(TICKS) {
        orders.clear();
        orders.extend_from_slice(replay.commands_at(tick));
        real.extend(orders.iter().map(|o| o.command));
        let old = real.len().saturating_sub(REAL);
        real.drain(..old);
        for _ in 0..EACH_TICK {
            let command = if real.is_empty() || rng.next_u32().is_multiple_of(4) {
                drawn(&mut rng)
            } else {
                changed(&real[rng.next_u32() as usize % real.len()], &mut rng)
            };
            orders.extend(command.map(|command| PlayerCommand {
                player: (rng.next_u32() as usize % MAX_PARTIES) as u8,
                command,
            }));
        }
        heard += world.tick(&orders).commands_applied;
    }
    heard
}
