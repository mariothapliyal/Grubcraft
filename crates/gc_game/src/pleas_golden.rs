//! The pleas golden replay (`replays/conquest-pleas-1v1.gcr`): four minutes
//! of Conquest on a grown Medium map, a scripted Ember Clans side against an
//! idle Brood side (docs/56-pleas.md). The host sets a Clans regiment down by
//! every hamlet; two minutes in one asks for its seed grain, four regiments
//! clear the camp, and the Clans keep the grain (`KeepGrain`, replay format
//! 85).
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=conquest-pleas-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_replay::{Recorder, Replay};
use gc_sim::{TICKS_PER_SECOND, Victories};
use gc_ui::lobby::Tempo;

use crate::headless::Real;
use crate::stress::pleas::{SEED, Script, game};

pub const NAME: &str = "conquest-pleas-1v1";
const MINUTES: u32 = 4;

/// Play the script through a recorder.
pub fn record() -> Replay {
    let real = Real::load();
    let game = game(&real);
    let plan = game.plan(Tempo::Standard, Victories::BOTH);
    let mut world = game.world(&plan);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    game.open(&mut world, |w, orders| rec.tick(w, orders));
    let mut script = Script {
        keep: true,
        ..Default::default()
    };
    let mut out = Vec::new();
    while world.tick_count() < MINUTES * 60 * TICKS_PER_SECOND {
        out.clear();
        script.orders(&world, real.ember_line(), &mut out);
        let stats = rec.tick(&mut world, &out);
        assert_eq!(
            stats.commands_rejected,
            0,
            "at tick {}: {out:?}",
            world.tick_count() - 1
        );
    }
    assert!(script.kept, "the grain was kept");
    let mut replay = rec.finish();
    replay.note = format!(
        "{NAME}: Conquest recorded from gc_game's pleas_golden.rs, seed {SEED:#x}, grown Medium \
         map; Ember Clans v Brood, scripted: a hamlet asks for its seed grain, the camp that \
         took it is cleared and the grain kept, {MINUTES} minutes"
    );
    replay
}
