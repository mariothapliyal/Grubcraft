# The codebase, area by area

Written 2026-12-22 (NZ) from a read of all of `main` at `4827c14`: about 330,000 lines of Rust and shader code in 14 crates and 7 tools. Start here if you are new to the code. Each page says what an area does, who owns what, how one tick or one frame runs through it, the constants worth knowing, and what breaks if you change it carelessly.

These pages say how the code works **today**. The numbered design documents next door say what the game should be and why. Where the two disagree, the code wins and the design document needs a fix. What is planned next is in [50 · The next level](../50-next-level.md).

| Page | Covers | Crates |
|---|---|---|
| [The game as built](game-as-built.md) | What a player gets today: modes, economy, factions, what is described but not built | all, seen from the chair |
| [Simulation: battle](sim-core.md) | The tick, regiments, soldiers, melee, volleys, morale, orders, hashing | `gc_sim`, `gc_fixed` |
| [Simulation: movement](sim-move.md) | Grids, route search, brigades, bodies, sight, walls and gates underfoot | `gc_sim` |
| [Simulation: Conquest](sim-conquest.md) | Economy, buildings, powers, heroes, camps, hamlets, companies, Titan Events, Siege, rivers | `gc_sim`, `gc_data` |
| [Computer players](ai.md) | Minds, the Steward, Marshal, Captain and Sovereign, how a level differs | `gc_ai` |
| [Game application](game-app.md) | The window, the frame, the match life cycle, input, camera, `main.rs` and the files split out of it | `gc_game` |
| [Presentation](presentation.md) | How soldiers, dead, scenery, buildings, effects and sound are made each frame | `gc_game`, `gc_audio` |
| [Renderer](render.md) | Every pass, buffers, shaders, quality tiers | `gc_render` |
| [Interface](ui.md) | The panel toolkit, HUD, menus, lobby, Guide | `gc_ui`, `gc_type`, `gc_game` |
| [Everything around it](infra.md) | Network play, replays, maps, packs, the updater, bakers, CI, scripts | `gc_net`, `gc_replay`, `gc_map`, `gc_match`, `gc_assets`, `gc_platform`, `tools/*` |

## The whole thing in one page

**One rule explains most of the design.** Every machine in a match runs the same simulation and must reach the same answer, bit for bit. So the simulation uses whole-number maths, never reads a clock, never allocates memory during a tick, and changes only by being handed a list of `PlayerCommand`s for that tick. The network sends commands and never positions. A replay is a list of commands. A computer player is something that makes commands.

```
 mouse, keys ─┐
              ├─> PlayerCommand ─> (network turn) ─> World::tick ─> World ─┬─> views ─> puppets, buildings ─> renderer
 gc_ai minds ─┘                                          20 a second       ├─> events ─> news, sound, effects
                                                                           └─> hash ─> desync check, replay
```

| Side | May | May not |
|---|---|---|
| `gc_sim`, `gc_fixed` | fixed-point maths, seeded random numbers | floats, clocks, hash-map order, allocation in a tick, knowing about players at keyboards |
| `gc_ai` | floats, allocation, its own seeded random numbers | seeing more than its side sees, changing the world except by commands |
| `gc_game`, `gc_render`, `gc_ui`, `gc_audio` | anything | changing the world except by commands |

**One frame** (`Running::frame` in `crates/gc_game/src/frame.rs`): read input, pump the network, take the tick the match's thread has played and ask it for the next, move the camera, pose every soldier from the last two ticks, rebuild the HUD if it changed, hand the renderer its lists, draw. The frame, the window and the network run on the main thread; the match's thread also does the computer players' thinking (`match_thread.rs`, see the game application page). The sandbox, and a player catching up with a network match, play their ticks in the frame.

## Numbers to change when you change rules

| You changed | Bump | Then |
|---|---|---|
| How any battle plays out | `SIM_VERSION` | `cargo run -p gc_replay -- bless replays`, and say why in the pull request |
| What a replay file holds (a command, a match setting, a unit field) | replay `FORMAT` | re-record goldens |
| What goes over the network | `PROTOCOL` | nothing else: builds must match anyway |
| Building footprints or passages | `BUILDING_SCHEMA` | rebake |

`python3 scripts/rules-bump.py` sets all of them ahead of `main`. Only one simulation pull request merges at a time (the `sim-next` label).

## Budgets that fail a pull request

| Budget | Limit | Where |
|---|---|---|
| Simulation tick, grand battle, p99 | 2 ms | `tools/gc_bench` |
| Simulation tick, six-player Conquest on 768 tiles, p99 | 5 ms | `gc_bench --scenario conquest-6p` |
| Simulation heap, grand battle | 8 MB | `gc_bench` |
| Allocations in a tick | 0 | `gc_bench` |
| Whole process | 6 GB | the soak |
| Golden replays | identical hashes | `replays/` |

## Keeping these pages true

Change the page in the same pull request as the code it describes. Do not quote line numbers here, because they go stale in a week; name the function or type.
