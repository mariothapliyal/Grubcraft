# Area map: the game application (`crates/gc_game`)

Read at main 4827c14, 2026-12-21. This covers everything in `crates/gc_game/src` that is not drawing code. Files whose job is drawing are named only where the frame calls them. Bodies read in full: `main.rs`, `selection.rs`, `online.rs`, `replays.rs`, and most of `hud.rs`, `take_command.rs`, `camera.rs` and `conquest_card.rs`. Files marked (header) were read at module-header level only.

## What this crate is

`gc_game` is the executable. It opens the window, reads input, runs the simulation (`gc_sim::World`), runs the computer players (`gc_ai::Minds`), pumps the network (`gc_net::Lan`), turns the world into instances for `gc_render`, describes the HUD to `gc_ui`, and plays sound through `gc_audio`. All rules live in `gc_sim`. This crate never changes the world except by handing it commands.

About 118,400 lines in all. `main.rs` was 13,259 lines before the split and is about 1,550 now. It keeps `Running` (the struct), `Sandbox`, `Input`, `Stats`, `main()` and a few shared helpers and constants. Most of the rest moved, unchanged, into the files below. Roughly a third is tests: golden replay recorders, stress scenarios, soak and balance runs.

## Files split out of `main.rs`

Each file starts with a `//!` line saying what it holds. Functions are named where they are now; `main.rs` is what is left.

| File | What it holds |
|---|---|
| `convert.rs` | Fixed-point and vector conversions, `pose_between` (where a regiment is drawn between two ticks), dotted lines, `digit`, `banner_model`. |
| `options.rs` | The command line: `parse_args`, `Options` and its rules (`conflict`, `starts_a_match`), `usage`. |
| `map_keys.rs` | `MapKey` and `make_map`, which hands a map's ground to the renderer; `LAST_MAP`; the looks a lobby's settings stand for. |
| `scenes.rs` | `stage_siege`, `stage_wall_scene`, `stage_bridge_scene`, `stage_gate_march`: the scenes staged in the sandbox. |
| `sandbox_tools.rs` | `sandbox_tool` and `sandbox_tools_on`; sides, placing (`placement`) and removing regiments and buildings; tuning (`tune`, `tune_key`) and lights (`light_key`). |
| `overlay.rs` | `post`, `tell` and `refuse` (the news feed and the refusal line), `show_overlay` (the dev overlay), `tuner_text`, the help notes and the window title's figures. |
| `draw_buildings.rs` | `push_buildings`, `push_building_models`, `push_building_ghost`, graves and the reliquary's reach. |
| `draw_field.rs` | Marks and rings, `push_army_standards`, `push_routes`, `push_corpses`, `show_blows`, `push_siege`, `push_arrows`. |
| `draw_life.rs` | `push_scenery`, `wood_piles`, `push_crows`, `push_creatures`, and the hamlets and homes the walkers come from. |
| `news.rs` | `camp_news`, `hamlet_news`, `weather_and_fire_news`: the news. |
| `objectives.rs` | `objectives` (the banners), `tell_progress` (what the ledger found, and others' fortunes). |
| `ledger.rs` | What this side has built, trained, raised and lost since the last tick, as plain data. |
| `marks.rs` | `leave_marks`: what a tick leaves on the ground, and the news and sounds that go with it. |
| `picking.rs` | What is under the cursor: `ground_along`, `enemy_under_cursor`, `regiment_containing_cursor`, `regiments_in_box`. |
| `orders.rs` | `issue_march`, `issue_attack`, `issue_siege`, `plan_road`, `send_column`, `mark_order`, the previews, `columns_heed_orders`. |
| `groups.rs` | Control groups and locked armies: `lock_army`, `join_army`. |
| `view.rs` | `update_camera`, `toggle_ride`, `toggle_director`, `update_ride`, `film_pace`, and the wheel, drag and saved views (`zoom_at_pointer`, `drag_view`, `cut_to`, `save_view`, `go_to_view`). |
| `hands.rs` | `Hands` (double-clicks, the type in focus, buildings in control groups, the camera's glide, saved views), click-to-select-type, `tab_key`, `select_whole_army`, `train_target`, `group_tabs`. |
| `match_setup.rs` | `UnitTable` and `UnitTable::of`, `Play`, `MatchKind`, `Unfinished`, `Recording`, `Watching`, `Running::brief` (what a match is made from), `install` (puts a made match on screen), `forget_match`, the `set_out_*` functions, `take_up` and `watch`. |
| `turns.rs` | `Running::play_match` (the ticks this frame plays), `step` (one tick played here) and `after_tick` (its watchers), `online_turns` and `online_turn`, `check_replay_divergence`, `save_recording`, `judge_battle`, `cover_dropped`, `fast_forward`. |
| `match_thread.rs` | `MatchThread` and `Running::seat_match`, `come_back`, `take_tick`: the match's second world and its thread. |
| `making.rs` | `Brief` (what a match is made from), `make` (the thread's work), `Made` and `Running::install`'s input, `Loading` and `Running::start_match`, `poll_loading`, `run_loading`, and `card`, the loading screen's words. |
| `load_tips.rs` | The tips the loading screen shows, picked by mode and by the date. |
| `past.rs` | `Past` (what the frame gathers while a recording is played on), `Winding`, `Running::wind_replay` and `winding`, and `jump_to`. |
| `unfinished.rs` | "Continue": `Shelf` (the search for the newest match that can be gone on with), `Found`, `Desk`, `packed` and `read` (the recording's `resume` bytes), `continue_match`. |
| `art_ahead.rs` | Which models' art to have read before a frame first draws them (`Ahead`), and `hold_art_of_match`. |
| `frame_clock.rs` | The processor's side of `--gpu-times`: where a frame's time goes, and the longest frames. |
| `startup.rs` | `App` and `App::start`, `MemoryTimeline`, and the memory readings taken on the way. |
| `input.rs` | `window_event` and `about_to_wait` (the `ApplicationHandler` for `App`), `mouse_button`, `menu_key`, `run_menu`, `guide_event`, `viewer_event`. |
| `frame.rs` | `Running::frame`: one frame, from what came in to the picture and the sound. |
| `pacing.rs` | How fast frames come (`frame_rate`, `next_frame_due`), the preset and quality in use, `choose_resolution`, `print_gpu_times`. |
| `block_stance.rs` | `block_of`, `stance_of`, `fighter_of`: what the puppets are told of a regiment. |
| `standards.rs` | `push_standard`, `push_edges`, `regiment_mark`: standards, edges and marks over the regiments. |
| `main.rs` | `Running`, `Sandbox`, `Input`, `Stats`, `main()`, and the constants and drawing helpers the files share. |

## The shape of it

- `App` implements winit's `ApplicationHandler` (in `input.rs`). It holds options and an `Option<Running>`. `App::start` (`startup.rs`) builds everything when the window can open.
- `Running` is the game: about 170 fields, one instance, all on the main thread. Everything below hangs off it.
- `Running::frame` (`frame.rs`) is the frame. `Running::step` (`turns.rs`) plays one simulation tick with everything that watches a tick. `Running::start_match` (`making.rs`) begins a match, a replay or a restaged battle; `Running::install` (`match_setup.rs`) puts the made one on screen.
- `about_to_wait` (`input.rs`) decides pacing: poll and redraw, or wait until the next capped frame, or sleep while the window is hidden.

The frame and the window run on the main thread. Five things run beside it:

- **The match thread** (`gc_match::twin`, `match_thread.rs`). The match has two identical worlds a tick apart. The frame reads the front one; the thread plays the next tick on the other and does the computer players' thinking, and the two change places when the frame takes the tick. `GC_MATCH_THREAD=0` or a single core keeps everything in the frame.
- **The making thread** (`making.rs`). Every match, replay and restaged battle started from the menu is made here (the map, the world, the pictures of the land, the computer players' terrain, and a saved match played on to where it stopped), while the loading screen is up.
- **The war scroll's painter** (`war_scroll.rs`). Lives while the scroll hangs; owns the sheet.
- **The rebuild thread** (`gc_match::rebuild`, `past.rs`). A replay on screen wound on to a later tick.
- **The network thread** (`gc_net::Shared`). During an online match it answers packets and lets the host's turns come due, whatever the frame is doing. The frame still takes the turns and hands over orders.
- **The saver thread** (`gc_replay::saver`). Writes each recording; the frame only says what is new.

Smaller ones: map previews, the replay list, the search for a match to continue (`unfinished.rs`), the updater, audio, texture and world-map jobs, and the AI's battle rehearsals (`gc_ai` rehearsal on `gc_platform::thread::workers_leaving(2)`).

## Key types and who owns them

| Type | Where | Owner | What it is |
|---|---|---|---|
| `World` | gc_sim | `Running::world` | All game state. Changes only by `tick(&[PlayerCommand])` and a few setup calls before tick 0. Is `Clone` and `Send`, not `Sync`: a match's second world and a rebuild's start are copies. |
| `Minds` | gc_ai | `Running::minds` | The computer players. Runs in an offline match and on the host only. |
| `Recording` | match_setup.rs | `Running::recording` | The `Recorder` (wraps each tick of a Battle or Restage and keeps its commands and hashes), its `Saver` and when it was last saved. |
| `MatchThread` | match_thread.rs | `Running::thread` | The match's second world and its thread, or nothing while the frame plays the ticks itself. |
| `Loading` | making.rs | `Running::loading` | A match being made: its thread, the card and the picture the loading screen shows. |
| `MatchKind` | match_setup.rs | argument | `Sandbox`, `Battle(MatchStart)`, `Continue`, `Replay`, `Restage`. What to start. |
| `Play` | match_setup.rs | `Running::play` | `Field`, `FieldBattle`, `Conquest`, `SandboxRoster`. What rules are on. `conquest_match()` asks it. |
| `Watching` | match_setup.rs | `Running::watching` | The replay on show, its divergence state and a wind-on in progress (`winding`). |
| `Online` | online.rs | `Running::online` | This machine's view of a network match: turns, desync, `last_turn`. |
| `Talk` | talk.rs | `Running::talk` | Chat lines and live pings, of people and computer allies, online or not. |
| `Menu` | gc_ui | `Running::menu` | Lobby and settings. It also owns the `Lan`: use `self.menu.net()`. |
| `Hud`, `armed`, `build_menu` | hud.rs | `Running::hud` | Half-finished clicks and the armed order or building. `reset()` forgets them. |
| `Selection`, `Picked` | selection.rs | `Running::selected` | Nothing, some regiments, or buildings of one type. |
| `Puppets` | puppets.rs | `Running::puppets` | One soldier's drawn position, pose and duel for every regiment slot, and the corpses. |
| `RtsCamera`, `FollowCamera`, `ActiveCamera` | camera.rs | `Running::camera`, `Running::ride` | The bird's-eye camera, and the follow camera used by the ride and first person. `camera_mut()` also stops the director and leaves a ride. |
| `Fog`, `Aftermath`, `Scars`, `Land`, `Scenery` | own files | `Running` | What the player's side has seen, and slow-changing pictures of the ground. |
| `Chronicle` | gc_match | `Running` | The match story for the post-game screen, built by `observe` each tick. |
| `UnitTable` | match_setup.rs | two copies | Unit names, models and stats for the Field table and the roster table. |
| `Input` | main.rs | `Running::input` | Raw held keys and buttons. |

## One frame, in order

1. Timing: `dt` clamped to 250 ms, monitor refresh asked once a second, vsync and fullscreen applied.
2. `update_camera`: held keys, screen edges, height easing, the first-person camera, the director. The scenes staged in the sandbox.
3. `poll_loading`: a match that its making thread has finished goes on screen here, between two frames.
4. Simulation clock, `play_match`. While the loading screen is up it only pumps the network. While a replay is being wound on it stands still. Otherwise it seats the match (`seat_match`: on its thread, or in the frame as the moment calls for), then takes the ticks that are due from wherever they come: the host's turns (`online_turns`), the replay, or this machine's clock (`local_ticks`, at most `MAX_TICKS_PER_FRAME`). A tick from the thread is brought to the front (`take_tick`); one the frame plays itself goes through `step`.
5. After ticks: columns, unit stats, `judge_battle`, and a recording saved to disk once a minute of game time.
6. `look_at_own_zone`, the post-game screen's update, the ride, the look grab, `alpha` for interpolation, the camera matrices.
7. World pictures: marks, wall lines, decks, buildings, camps, creatures, scenery.
8. Soldiers: the regiment loop. It moves every soldier's puppet, then pushes those on screen. Then corpses, arrows, routes, standards.
9. Interface, one of: the loading screen (`run_loading`, in the menu's place, and nothing else is drawn), the guide, the post-game screen, the menu, the first-person HUD, or `run_hud`.
10. Fog (four times a second), rivers, land, scars, ruins, look and cinema.
11. Ambient life, weather, fires, particles, lights.
12. `renderer.render`, then `choose_resolution`, the overlay, and stats every half second.

## One tick, in order

On the match's thread (`Twin`, the usual case in a battle): the computer players' orders for the tick come from `Seats` as they were given, then the tick is played on the second world with the orders the frame sent. The frame sends the person's orders (`orders_due`: marching columns, first person, then the human orders), and a replay's recorded orders when one is shown. Nothing on the thread touches the front world.

In the frame, when the match has no thread: the drill if any, minds (`think`), `columns_heed_orders`, `person_tick`, human orders appended to `pending`, then `step`. The frame does this for the sandbox and its tools, when `GC_MATCH_THREAD=0` or there is one core, and for ticks a rejoin catches up.

Offline: the frame asks for each tick as it comes due and takes it when it is ready. A tick not ready in time is shown a frame late, unless the match would fall a whole tick behind: then the frame waits for it.

Online: the host closes a turn every 50 ms (`Lan::next_turn`). `online_turn` pulls due turns into a short queue. With the thread running, the next turn is asked of the thread and taken when it is played, and `TurnClock` shows it on time (or up to 40 ms late, when the thread needed longer). Without the thread (a rejoin catching up, or a match with no thread), a turn is played in the frame with `step`, and the host's minds think after it. Then the host submits the computer players' orders for a later turn (`cover_dropped` first, if someone dropped out). A joiner runs no minds.

Replay: `pending` comes from `replay.commands_at(tick)`. Human orders are thrown away. `check_replay_divergence` compares hashes each second.

`step` runs the watchers in a fixed order after each tick (`after_tick`: person acknowledgements, chronicle, sounds, ambush alerts, losses, marks and news, felled trees, replay divergence). `after_tick` runs for every tick the frame takes, whether the thread played it or `step` did.

A jump inside a replay (`Running::wind_replay`, from the post-game screen's Watch) does not play ticks in the frame at all: a rebuild thread plays the recording on to the tick while the replay stands still under a banner, and the window keeps answering. Continue and a replay opened at a battle do the same on the making thread (`making::play_to`). A rejoin catch-up runs in the frame with a time budget per frame (`CATCH_UP_BUDGET`, 25 ms).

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
- `council_ui.rs`: the war council's buttons, aiming, rings, stones and arrows in flight, and news.
- `fortress.rs`: lays out the fortress for a Siege.
- `titan_plan.rs`, `creeps.rs`: what a map gives the Titan Events and the creep camps.
- `roster.rs`, `data.rs`: the factions' troops, and the baked data pack.
- `match_kit.rs`, `online.rs`: the online extras and the state of a network match.

**Computer players**
- `conquest_ai.rs`: what each mind knows of the map (`ai_terrain`), and `seat` and `cover_mind`, which build a mind.
- `lens.rs`: draws what a mind is thinking. Reads `Minds` directly.
- The minds themselves are in `gc_ai`. A dropped player's cover is `gc_match::cover`.

**Orders and selection**
- `selection.rs`: `Picked` (regiments, or buildings of one type) and the plain rules: `Clicks`, `Focus`, `Promised`, shortest queue, stealing between groups.
- `hands.rs`: the clicks, keys and group bar that use them. `focused()` is what the grid, panel, hero abilities, `Z` and `C` are about; other orders go to the whole selection.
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
- `camera.rs`: `RtsCamera`, `Glide` (the goal the bird's-eye view eases to: pans 60 ms, zooms 80 ms, the ground under the pointer held; empty at rest, so the director, the viewer and a saved match set the camera directly), `FollowCamera`, `ActiveCamera` and picking rays. `director.rs`: the automatic camera.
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
- **Minds run in one place.** Offline, on the match's thread (or in the frame before the tick, when there is none). On the host, after the tick. A joiner must not tick minds.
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
| Add a news line | next to the event in `leave_marks`, or the `*_news` functions, as a `gc_ui::news::News` given to `Running::post` |
| Add a per-match field | the field, `App::start` (`startup.rs`), **and** its line in `Running::forget_match` (`match_setup.rs`), which names every field and does not compile until the new one is named |
| Add a setting | `gc_ui::settings`, the settings screen, then read `self.menu.settings()` where it is used. Most settings are read each frame. Volumes are pushed on `MenuAction::SettingsChanged` in `run_menu` |
| Change what a match starts with | `Running::brief` (`match_setup.rs`) for what it is made from, `making::make` and `Setting` (`making.rs`) for how it is made, then `gc_replay` setup if it changes the world |
| Add a stress scenario | `stress/<name>.rs` and `stress/mod.rs`; run with `STRESS=<name> scripts/pre-pr-check.sh --quick` |
| Add a dev scene | the `--flag` in `options.rs`, and a `stage_*` function in `scenes.rs` called from the top of `Running::frame` |

## Gotchas

- `forget_match` decides, for each field, whether it lives on into the next match. Naming a field there is the decision; the compiler only makes sure someone names it.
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
- `World` can be cloned: a match's second world and a rebuild's start are copies. The frame must not change the world while a tick is asked for of the thread: `come_back` first (it takes that tick, then stops the thread). A rehearsal fights in a scratch world (`World::scratch`), which has no economy, camps or heroes.
- `after_tick` is where sounds, news and marks are decided, and it runs for every tick the frame takes. A jump plays its ticks on a rebuild thread, so none of them is heard or noted.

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
| `gc_match/src/twin.rs` tests (`cargo test --release -p gc_match twin` in CI) | The goldens through a twin, the two worlds agreeing, the computer players' thread, a panic on it. |
| `making.rs`, `unfinished.rs`, `load_tips.rs`, `gc_ui` `loading.rs` | A match goes on where it was left, Continue's eligibility and its resume bytes, the tips, and Esc calling off only a match that can be called off. |
| `gc_net/tests/lan_match.rs`, `order_lag.rs` | Whole lockstep matches over a fake network. None has a player who loads slowly. |

What nothing guards: the CPU time of a frame, launch time, match-load time, the loading screen's frame time, which fields each match resets (`forget_match` makes sure every field is named, not that each choice is right), and the input handler as a whole.
