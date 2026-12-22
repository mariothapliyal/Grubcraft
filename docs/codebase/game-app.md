# Area map: the game application (`crates/gc_game`)

Read at main 4827c14, 2026-12-21. This covers everything in `crates/gc_game/src` that is not drawing code. Files whose job is drawing are named only where the frame calls them. Bodies read in full: `main.rs`, `selection.rs`, `online.rs`, `replays.rs`, and most of `hud.rs`, `take_command.rs`, `camera.rs` and `conquest_card.rs`. Files marked (header) were read at module-header level only.

## What this crate is

`gc_game` is the executable. It opens the window, reads input, runs the simulation (`gc_sim::World`), runs the computer players (`gc_ai::Minds`), pumps the network (`gc_net::Lan`), turns the world into instances for `gc_render`, describes the HUD to `gc_ui`, and plays sound through `gc_audio`. All rules live in `gc_sim`. This crate never changes the world except by handing it commands.

About 114,400 lines in all. `main.rs` was 13,259 lines before the split and is 3,416 now. It keeps `Running` (the struct), `Running::frame`, `Sandbox`, `Input`, `Stats`, `main()` and a few shared helpers and constants. Most of the rest moved, unchanged, into the files below. Roughly a third is tests: golden replay recorders, stress scenarios, soak and balance runs.

## Files split out of `main.rs`

Each file starts with a `//!` line saying what it holds. Functions are named where they are now; `main.rs` is the frame and what is left.

| File | What it holds |
|---|---|
| `convert.rs` | Fixed-point and vector conversions, `pose_between` (where a regiment is drawn between two ticks), dotted lines, `digit`, `banner_model`. |
| `options.rs` | The command line: `parse_args`, `Options` and its rules (`conflict`, `starts_a_match`), `usage`. |
| `map_keys.rs` | `MapKey` and `make_map`, which hands a map's ground to the renderer; `LAST_MAP`; the looks a lobby's settings stand for. |
| `scenes.rs` | `stage_siege`, `stage_wall_scene`, `stage_bridge_scene`, `stage_gate_march`: the scenes staged in the sandbox. |
| `sandbox_tools.rs` | `sandbox_tool` and `sandbox_tools_on`; sides, placing (`placement`) and removing regiments and buildings; tuning (`tune`, `tune_key`) and lights (`light_key`). |
| `overlay.rs` | `say` and `draw_news` (the news band), `show_overlay` (the dev overlay), `tuner_text`, the help notes and the window title's figures. |
| `draw_buildings.rs` | `push_buildings`, `push_building_models`, `push_building_ghost`, graves and the reliquary's reach. |
| `draw_field.rs` | Marks and rings, `push_army_standards`, `push_routes`, `push_corpses`, `show_blows`, `push_siege`, `push_arrows`. |
| `draw_life.rs` | `push_scenery`, `wood_piles`, `push_crows`, `push_creatures`, and the hamlets and homes the walkers come from. |
| `news.rs` | `camp_news`, `hamlet_news`, `weather_and_fire_news`: the news lines. |
| `marks.rs` | `leave_marks`: what a tick leaves on the ground, and the news and sounds that go with it. |
| `picking.rs` | What is under the cursor: `ground_along`, `enemy_under_cursor`, `regiment_containing_cursor`, `regiments_in_box`. |
| `orders.rs` | `issue_march`, `issue_attack`, `issue_siege`, `plan_road`, `send_column`, `mark_order`, the previews, `columns_heed_orders`. |
| `groups.rs` | Control groups and locked armies: `lock_army`, `join_army`. |
| `view.rs` | `update_camera`, `toggle_ride`, `toggle_director`, `update_ride`, `film_pace`. |
| `match_setup.rs` | `UnitTable` and `UnitTable::of`, `Play`, `MatchKind`, `Watching`, `restart_match`, the `set_out_*` functions, `watch`. |
| `turns.rs` | `Running::step` (one tick and its watchers), `online_turns`, `check_replay_divergence`, `save_recording`, `judge_battle`, `cover_dropped`. |
| `startup.rs` | `App` and `App::start`, `MemoryTimeline`, and the memory readings taken on the way. |
| `input.rs` | `window_event` and `about_to_wait` (the `ApplicationHandler` for `App`), `mouse_button`, `menu_key`, `run_menu`, `guide_event`, `viewer_event`. |
| `main.rs` | `Running` and `Running::frame`, `choose_resolution`, `Sandbox`, `Input`, `Stats`, `main()`, and the constants and drawing helpers the files share. |

## The shape of it

- `App` implements winit's `ApplicationHandler` (in `input.rs`). It holds options and an `Option<Running>`. `App::start` (`startup.rs`) builds everything when the window can open.
- `Running` is the game: about 170 fields, one instance, all on the main thread. Everything below hangs off it.
- `Running::frame` (`main.rs`) is the frame. `Running::step` (`turns.rs`) is one simulation tick with everything that watches a tick. `Running::restart_match` (`match_setup.rs`) builds a match.
- `about_to_wait` (`input.rs`) decides pacing: poll and redraw, or wait until the next capped frame, or sleep while the window is hidden.

There is one thread for the frame, the simulation, the minds and the network. The threads that do exist are small: map previews, the replay list, the updater, audio, texture and world-map jobs, and the AI's battle rehearsals (`gc_ai` rehearsal on `gc_platform::thread::workers_leaving(2)`).

## Key types and who owns them

| Type | Where | Owner | What it is |
|---|---|---|---|
| `World` | gc_sim | `Running::world` | All game state. Changes only by `tick(&[PlayerCommand])` and a few setup calls before tick 0. Is `Send`, is not `Sync`, has no `Clone`. |
| `Minds` | gc_ai | `Running::minds` | The computer players. Runs in an offline match and on the host only. |
| `Recorder` | gc_replay | `Running::recorder` | Wraps each tick of a Battle or Restage from tick 0 and keeps its commands and hashes. |
| `MatchKind` | match_setup.rs | argument | `Sandbox`, `Battle(MatchStart)`, `Replay`, `Restage`. What to start. |
| `Play` | match_setup.rs | `Running::play` | `Field`, `FieldBattle`, `Conquest`, `SandboxRoster`. What rules are on. `conquest_match()` asks it. |
| `Watching` | match_setup.rs | `Running::watching` | The replay on show, its divergence state and `jump_to`. |
| `Online` | online.rs | `Running::online` | This machine's view of a network match: chat, pings, desync, `last_turn`. |
| `Menu` | gc_ui | `Running::menu` | Lobby and settings. It also owns the `Lan`: use `self.menu.net()`. |
| `Hud`, `armed`, `build_menu` | hud.rs | `Running::hud` | Half-finished clicks and the armed order or building. `reset()` forgets them. |
| `Selection`, `Picked` | selection.rs | `Running::selected` | Nothing, some regiments, or exactly one building. |
| `Puppets` | puppets.rs | `Running::puppets` | One soldier's drawn position, pose and duel for every regiment slot, and the corpses. |
| `RtsCamera`, `FollowCamera`, `ActiveCamera` | camera.rs | `Running::camera`, `Running::ride` | The bird's-eye camera, and the follow camera used by the ride and first person. `camera_mut()` also stops the director. |
| `Fog`, `Aftermath`, `Scars`, `Land`, `Scenery` | own files | `Running` | What the player's side has seen, and slow-changing pictures of the ground. |
| `Chronicle` | gc_match | `Running` | The match story for the post-game screen, built by `observe` each tick. |
| `UnitTable` | match_setup.rs | two copies | Unit names, models and stats for the Field table and the roster table. |
| `Input` | main.rs | `Running::input` | Raw held keys and buttons. |

## One frame, in order

1. Timing: `dt` clamped to 250 ms, monitor refresh asked once a second, vsync and fullscreen applied.
2. `update_camera`: held keys, screen edges, height easing, the first-person camera, the director.
3. Simulation clock. Online calls `online_turns`, which pumps the network, plays the turns that are due and runs the host's minds. Offline runs up to `MAX_TICKS_PER_FRAME` ticks, each with minds, marching columns, first-person input and then `step`.
4. `step`: copy `prev_positions`, tick the world, then the watchers in a fixed order: chronicle, sounds, ambush alerts, losses, marks and news, felled trees.
5. After ticks: columns, unit stats, `judge_battle`, and a recording saved to disk once a minute.
6. `alpha` for interpolation, the ride, the look grab, camera matrices.
7. World pictures: marks, wall lines, decks, buildings, camps, creatures, scenery.
8. Soldiers: the regiment loop. It moves every soldier's puppet, then pushes those on screen. Then corpses, arrows, routes, standards.
9. Interface: guide, post-game screen, menu, first-person HUD, or `run_hud`.
10. Fog (four times a second), rivers, land, scars, ruins, look and cinema.
11. Ambient life, weather, fires, particles, lights.
12. `renderer.render`, then `choose_resolution`, the overlay, and stats every half second.

## One tick, in order

Offline: the drill if any, minds, `columns_heed_orders`, `person_tick`, human orders appended to `pending`, `step`.

Online: orders go to `lan.submit`, the host closes a turn every 50 ms, each machine plays the same turn, then the host runs its minds and submits what they want for a later turn. A joiner runs no minds.

Replay: `pending` comes from `replay.commands_at(tick)`. Human orders are thrown away. `check_replay_divergence` compares hashes each second.

A jump inside a replay (`Watching::jump_to`) and a rejoin catch-up both run many ticks. The rejoin has a time budget per frame. The jump does not.

## Input path

`window_event` in `App` (`input.rs`) handles, in this order: chat box, menu keys, guide, post-game, unit viewer, first person, then the hard-coded key match for the match. `mouse_button` (`input.rs`) handles clicks. A right click becomes `issue_march`, `issue_attack` or `issue_siege` (`orders.rs`), which push a `PlayerCommand` into `human_orders`. That vector is the only door from a player to the world.

- The command grid is Q W E R / A S D F / Z X C V by physical key (`GRID_CODES` in `main.rs`, `GRID_KEYS` in `gc_ui`).
- The key list is written three times: the match on `KeyCode`, `HELP_GROUPS` in `hud.rs`, and the Guide text.
- `sandbox_tools_on` (`sandbox_tools.rs`) decides which sandbox keys are off online or in replays.
- `mark_order` (`orders.rs`) draws the order's mark at once, before the sim has it. This is what makes a click feel answered.

## Modules by job

**Match setup**
- `conquest.rs`: lobby Conquest maps, camps, sites and hamlets for a match, and tests of them.
- `siege_plan.rs`: who attacks and defends in a lobby Siege and what each starts with.
- `fortress.rs`: lays out the fortress for a Siege.
- `titan_plan.rs`, `creeps.rs`: what a map gives the Titan Events and the creep camps.
- `roster.rs`, `data.rs`: the factions' troops, and the baked data pack.
- `match_kit.rs`, `online.rs`: the online extras and the state of a network match.

**Computer players**
- `conquest_ai.rs`: what each mind knows of the map (`ai_terrain`), and `seat` and `cover_mind`, which build a mind.
- `lens.rs`: draws what a mind is thinking. Reads `Minds` directly.
- The minds themselves are in `gc_ai`. A dropped player's cover is `gc_match::cover`.

**Orders and selection**
- `selection.rs`: `Selection` and `Picked`.
- `army_shape.rs`: the shape a group order takes. `road.rs`: the drawn road. `column.rs`: column of march and its watch.
- `drawn_tool.rs`, `wall_tool.rs`, `ring_tool.rs`: walls and bridges drawn by dragging. `clearing.rs`: the clear-land box.
- `hero_casts.rs`, `faction_powers.rs`: hero abilities and faction powers on the grid.

**HUD glue**
- `hud.rs`: builds the HUD's view of the match each frame and carries out what it returns. `HELP_GROUPS` is the key help.
- `conquest_card.rs`: the command card for a building or worker. It asks the sim if each button is allowed.
- `parley.rs`, `company_ui.rs`, `site_ui.rs`, `siege_ui.rs`, `titan_ui.rs`: cards and panels for hamlets, companies, frontier sites, the siege and the Titan.
- `coach.rs`: the First Harvest tutorial and hints. `sky_news.rs`: weather and fire news lines.
- `post_game.rs`: the post-game screen, Watch and Restage. `credits.rs`, `guide_data.rs`, `mechanics_data.rs`: text.

**First person (docs/46)**
- `take_command.rs`: entering and leaving a hero, the first-person screen and mouse grab.
- `steer_input.rs`: keys and buttons to `Steer`, `Strike` and `Guard` commands.
- `steer_predict.rs`: where the eye is while the sim has yet to catch up.
- `person_cast.rs`, `person_ranged.rs`, `person_feel.rs`, `person_hud.rs`: aiming, ranged heroes, camera feel, HUD pieces.
- `army_wheel.rs`: the Warlord's wheel and "To me!".

**Camera, clock and machine**
- `camera.rs`: `RtsCamera`, `FollowCamera`, `ActiveCamera` and picking rays. `director.rs`: the automatic camera.
- `resolution.rs`: `AutoResolution` and `Governor`. Both are fed GPU time only.
- `replays.rs`: saving, naming and listing recordings. `updater.rs`: self-update. `map_preview.rs`: lobby pictures. `profile.rs`: Tracy zones.
- `sounds.rs`: match events to sound, and the volume settings.

**What the player's side knows**
- `fog.rs`, `river_watch.rs`: the fog picture and the reading of rivers.
- `sandbox.rs`: the live-tuning panel. `viewer.rs`, `showroom.rs`, `fx_demo.rs`: viewing scenes.

## Rules you must not break

- **The world moves only by commands.** Never write to `World` after tick 0. The replay, the network and the hash check all depend on it. Live tuning in the sandbox goes through a command too (`TuneUnit`).
- **Presentation never feeds back.** Puppets, fog pictures and effects may read the world. Nothing they work out may reach a command unless a player asked for it.
- **No floats into the sim.** Convert with `to_fx` and `fx_vec` at the edge, once, when the command is made.
- **Minds run in one place.** Offline before the tick, on the host after it. A joiner must not tick minds.
- **The order of commands in a tick matters** and is part of the recording: drill, minds, columns, first person, then human orders.
- **Setup must be repeatable.** `Replay::new_world` builds the same starting world from a recording. If you add something to match setup, it must be in the replay header, or goldens and rejoins break.
- **No allocation in a tick.** The sim heap is tagged through `tagged_alloc::scope`. Wrap new work in the right `Tag`.
- **Version numbers.** Change how battles play: `gc_sim::SIM_VERSION` and re-bless `replays/` as `replays/README.md` says. Change the recording: `gc_replay::FORMAT`. Change the wire: `gc_net` `PROTOCOL`. Change map making: `gc_map::MAP_MAKER`. The replay and wire codecs for `Command` are two separate copies. A new command needs both.

## Where to make common changes

| You want to | Start at |
|---|---|
| Add a key | the `KeyCode` match in `window_event`, then `HELP_GROUPS`, then docs/08 and the quick reference |
| Add a building or worker button | `conquest_card.rs` for what it says, `hud.rs` for what a click does |
| Add an order | `Command` in gc_sim, both codecs, then `human_orders.push` in the handler |
| Add a news line | next to the event in `leave_marks`, or the `*_news` functions, through `say` |
| Add a per-match field | the field, `App::start` (`startup.rs`), **and** the reset block in `restart_match` (`match_setup.rs`) |
| Add a setting | `gc_ui::settings`, the settings screen, then read `self.menu.settings()` where it is used. Most settings are read each frame. Volumes are pushed on `MenuAction::SettingsChanged` in `run_menu` |
| Change what a match starts with | `restart_match`, then `gc_replay` setup if it changes the world |
| Add a stress scenario | `stress/<name>.rs` and `stress/mod.rs`; run with `STRESS=<name> scripts/pre-pr-check.sh` |
| Add a dev scene | the `--flag` in `options.rs`, and a `stage_*` function in `scenes.rs` called from the top of `Running::frame` |

## Gotchas

- `restart_match` resets fields by hand. A field you forget lives on into the next match. `execute_armed` does today.
- `puppets.time()` restarts from zero with each match. Do not keep a deadline in puppet time across matches.
- `self.hud.reset()` runs when the cursor leaves the window or focus changes. It also forgets the armed order or building.
- `step` runs for replays, jumps and rejoins too. Anything with a sound or a news line must ask if it should be heard. The `catching_up` test covers only online matches.
- `stats.tick_time` covers the whole of `step`, so the overlay's "sim ms" includes sounds, news and marks. `World::tick` alone is less.
- Several functions change `self.selected` for a moment to reuse the order code (`army_order` is one). Do not return early between the two assignments.
- `structures()` returns an iterator that scans the pool and builds a full view of each building. It is called about 15 times a frame.
- `sees` and `fog.sees_tile` need the `reveal` flag. About 25 places build that test by hand.
- `LAST_MAP` (`map_keys.rs`) keeps the last map made, so a second start on the same map is quick. The first start is the slow one.
- The host's frame loop closes everyone's turns. A long frame on the host holds every player.
- Tab and the other sandbox and developer keys work only where `sandbox_tools_on` says: the sandbox, the drill and replays. A new tool key goes in `sandbox_tool` and in the Marshal's Scroll (`HELP_GROUPS`).
- `World` cannot be cloned. `fork_region` copies the soldiers of one area for a rehearsal and drops the economy, camps and heroes.

## Tests and what they guard

| Test | Guards |
|---|---|
| `goldens.rs`, `*_golden.rs`, `restage_golden.rs` | Recorders for `replays/*.gcr`. `gc_replay` replays them and compares hashes. |
| `headless.rs` | The shared Conquest match without a window that the other tests use. |
| `stress/` (about 55 files) | One scenario each: gates, bridges, columns, sieges, heroes, first person. |
| `clearance.rs` | Every passage troops can use on built and grown maps is wide enough. |
| `conquest_soak.rs` | Six computer players, 60 minutes, 640 tiles: tick time, memory, no stuck state. |
| `balance_gate.rs`, `field_balance.rs` | The tournament and the Field Battle table. Batched, not run on each PR. |
| `camp_tests.rs`, `river_ai.rs` | Camps on a real map, and minds keeping their bridges up. |
| Unit tests in `options.rs`, `convert.rs`, `map_keys.rs` and `main.rs` | Options, conversion, map keys, look angles, grid keys. Others sit in `art` (detail levels), `camera`, `selection`, `resolution`, `steer_*`, `replays`, `map_preview`, `online`. |
| `gc_net/tests/lan_match.rs`, `order_lag.rs` | Whole lockstep matches over a fake network. None has a player who loads slowly. |

What nothing guards: the CPU time of a frame, launch time, match-load time, the reset of fields between matches, and the input handler as a whole.
