# Findings: game application (`game-app`)

Line numbers in `crates/gc_game/src/main.rs` in this file are from before that file was split. `docs/codebase/game-app.md` lists where each part went.

Repo main 4827c14, read 2026-12-21. Line numbers are in `crates/gc_game/src/main.rs` unless a file is named. Nothing was built or run, so every time in milliseconds is either quoted from the docs (with its source) or marked as an estimate.

Read in full: `main.rs`, `selection.rs`, `online.rs`, `replays.rs`. Read in large part: `hud.rs` (1 to 2900), `take_command.rs`, `camera.rs`, `conquest_card.rs`, `resolution.rs`, `post_game.rs`, `gc_net/src/lan.rs` pacing. Only headers and call sites: `wall_tool.rs`, `conquest.rs`, `siege_plan.rs`, `fortress.rs`, `coach.rs`, `parley.rs`, `company_ui.rs`. Those bodies were not audited.

## Top 5

1. **GAME-APP-1** Run the simulation and the AI on their own threads with twin worlds. No copying, no new `Clone`, no change to the rules or replays. A slow tick or a 0.6 to 1.9 s AI plan stops costing frames.
2. **GAME-APP-2 and 3** Watch and Restage freeze the window while they replay the match from tick 0. Budget the catch-up now. Then make `World` cloneable, which gives instant Watch, a replay timeline and Continue match.
3. **GAME-APP-4 and 5** Match load blocks the main thread, and a joiner who loads slowly is dropped by the host after 3 seconds.
4. **GAME-APP-6 to 11** The controls RTS players reach for first are missing, and Tab does something harmful offline.
5. **GAME-APP-12 and 13** Every soldier on the map is fully animated each frame, seen or not, and nothing measures or reacts to CPU frame time.

Quick bugs worth fixing this week, all small: GAME-APP-3, 4, 7, 8, 9.

---

### GAME-APP-1 · Simulation and AI minds off the main thread with twin worlds
- **Kind:** performance
- **Payoff:** huge. A slow tick or AI plan no longer drops a frame, and a host's AI no longer holds up every joiner.
- **Effort:** L. Stage 1 (minds) 2 to 3 days. Stage 2 (sim) 3 to 5 days.
- **Risk:** medium. No sim behaviour change, no SIM_VERSION bump. Offline AI orders arrive one tick or more later than now, as they already do online.
- **Confidence:** CONFIRMED for the cause, LIKELY for the design (a prototype would confirm it).
- **Evidence:**
  - Minds tick inside the frame loop at 5657-5659. The tick runs in `step` (7230). Online minds run in `online_turns` (7369-7485). There is no sim thread. docs/10 lines 36, 51 and 52 plan one ("Target").
  - Six-player sim p99 is 6.48 ms with 16.6 ms worst (docs/12:165). The minds are about 0.9 ms p99, with rare ticks over 100 ms when a General plans (docs/12:167, perf-log.md:63). The first plan on a six-player 640-tile map takes 0.6 to 1.9 s on tick 2 (playtest report 2026-12-04, line 40, which saw every later tick under 25 ms in its own runs). At 60 fps the whole frame is 16.7 ms.
  - The host closes turns from its own frame loop (`host_turn`, gc_net lan.rs:2493), so a host stall reaches every player.
  - The World cannot be copied cheaply today: no `Clone`, and `fork_region` (gc_sim fork.rs:227) drops the economy, camps and heroes. It is not `Sync` (a `Cell` in combat.rs:606) but it is `Send`: rehearsals already move one into a thread.
  - Main-thread code names `world.` about 1,174 times in this crate (243 in main.rs, 83 in hud.rs), so a hand-made snapshot type would be a rewrite.
- **Change:** use what lockstep already guarantees: two worlds built from the same setup and given the same commands stay bit-identical.
  - *Stage 1, minds thread.* The thread owns `{ World twin, Minds }`. The main thread sends each tick's final command list. The thread ticks its twin, runs the minds and sends orders back. Offline they join the next tick; the host submits them to `lan`. `self.minds` is used in only about 20 places. The lens, `cycle_mind` and the drop cover become messages.
  - *Stage 2, sim worker.* Two worlds, swapped. Main keeps the front world as `self.world`, so none of the reads change. The worker holds the back world, one tick behind, catches it up, then runs the next tick just before the boundary (lead = recent worst tick) and hands it over. Main swaps, reads `events()`, and returns the old front.
  - Cost: each extra world adds one more sim's CPU on a spare core and 7 to 26 MB of heap. Keep the in-line path for tests, jumps and catch-up.
  - Rejected routes: a compact snapshot (reads are too wide) and ticking between frames (does not fix a plan of 100 ms or more).
  - `Recorder::tick` runs the world itself, so it needs a second entry point that only notes commands and hash.
- **Verify:** compare the twins' hashes every 10 ticks in debug and soak runs. Goldens stay green untouched. Log the longest frame in a six-player match before and after.

### GAME-APP-2 · Make `World` cloneable: keyframes, replay timeline, instant Watch, Continue match
- **Kind:** quality, mechanic
- **Payoff:** huge. One piece of groundwork unlocks save and continue, rewind in replays, instant Watch, sandbox quick-save, fast rejoin and desync repair.
- **Effort:** L. Clone and keyframes 2 days, timeline 1 day, Continue match 2 to 3 days.
- **Risk:** low for clone and timeline. Medium for save (FORMAT bump). No sim change.
- **Confidence:** CONFIRMED that it is missing and what blocks it.
- **Evidence:** RPL-2 (docs/02:150) asks for seeking, docs/11:163-165 plans multiplayer saves and keyframes, and none is built. Types without `Clone`: `Regiments`, `Nav`, `Search`, `Vision`, `Combat`, `Brigades`, `Champions`, `Events`, `Economy`, `Structures`, `Production`, `bodies::Scratch`. None holds a trait object, lock or raw pointer. Terrain layers are already shared by `Arc`. The sim snapshot (step 6c, issue 59) was parked on 2026-10-16 as "build only if needed" for desyncs. Watch, the timeline and saves are new reasons.
- **Change:**
  1. Derive `Clone` through those types. A copy is 7 to 26 MB of memory, a few milliseconds.
  2. While a replay plays, or in the background after a match, keep a clone every 2 minutes, thinned to about 16. Seeking is then at most 2 minutes of ticks. Add a timeline bar with battles marked, from the `Chronicle`.
  3. *Continue match, cheap version, no byte format needed.* Matches are already saved each minute as a `.gcr`. Rebuild with `Replay::new_world` plus its commands, behind a progress bar. It needs: `Recorder::resume` (`Recorder::new` insists on tick 0), the `MatchStart` saved beside the recording (gc_net already encodes it for the wire), minds seated again through `conquest_ai::cover_mind` and `gc_match::cover::field_mind`, and app state: control groups, armies, columns, camera, explored fog and camp memory. Online, players rejoin through the present rejoin path.
  4. Byte snapshots for quick loads of long games can follow, using the pattern in gc_sim `state.rs`, which today covers only `Regiments`.
- **Verify:** clone at tick N, run both to N+1200, compare hashes, on every golden replay. Save, quit, continue: the hash at the save tick must match the recording.

### GAME-APP-3 · Watch and Restage freeze the game while they replay from the start
- **Kind:** bug
- **Payoff:** big. These are the two buttons on the post-game screen, and late battles make the game look hung.
- **Effort:** S for Watch, M with Restage.
- **Risk:** low. No sim change.
- **Confidence:** CONFIRMED (traced). Length of the freeze is worked out from the docs.
- **Evidence:** `watch_battle` (post_game.rs, near 518) starts the replay and sets `jump_to`. `frame` then runs every tick up to it inside one frame (5593-5609), each through the whole of `step`, including news, marks and sounds. The `catching_up` test that silences sounds covers only online play (7249). Restage calls `fullest`, then `world_at` (gc_match restage.rs:25 and 41), also on the main thread. docs/11:158 puts one minute of big-battle play at 2 to 3 s of catch-up. A battle at minute 40 is then up to 1 to 2 minutes with no picture, and tens of seconds in a light match. Watching an earlier battle starts again from tick 0.
- **Change:** give the jump the rejoin's budget (`CATCH_UP_BUDGET`, 25 ms a frame, 715), its quiet flag and its progress banner. Run Restage's search on a worker thread. GAME-APP-2 then makes both instant.
- **Verify:** Watch the last battle of the longest golden replay: the window answers throughout, with no burst of sound.

### GAME-APP-4 · A joiner who loads slowly is dropped after 3 seconds
- **Kind:** bug
- **Payoff:** big. The friend with the oldest laptop falls out of the match as it starts.
- **Effort:** S
- **Risk:** low
- **Confidence:** CONFIRMED in code. LIKELY for how often (a slow machine on a 640 or 768 map would confirm it).
- **Evidence:** `check_silence` (gc_net lan.rs:1562-1600) treats any player quiet for `PLAYER_TIMEOUT` (3 s, line 62) as gone. "Pause and wait" protects them only once `go_at` is set, which happens after everyone has loaded (1569-1570). `LOAD_TIMEOUT` (60 s, line 73) therefore never gets its chance. A joiner sends nothing while loading, because `pump` and `flush` run in the frame loop and `restart_match` blocks it. So a joiner still loading more than 3 s after its last packet, when the host is already back in its loop, is dropped. The host sends nothing more to it, and it has to use Rejoin by hand. The mirror case: a joiner with "Play on" gives up on a host that loads more than 5 s longer (`client_timeout`, lan.rs:2527). No test in `gc_net/tests` loads slowly.
- **Change:** while `go_at` is `None`, use `LOAD_TIMEOUT` for players who have not reported loaded, and the same on the joiner's side. Then GAME-APP-5 keeps the pump running.
- **Verify:** a `lan_match.rs` case where one joiner is silent for 10 s after the start and then loads.

### GAME-APP-5 · Load a match on a worker thread, with a loading screen
- **Kind:** performance, quality
- **Payoff:** big. No frozen window at match start, and shorter loads.
- **Effort:** L (2 days)
- **Risk:** medium. Setup order must stay the same.
- **Confidence:** CONFIRMED that it is synchronous and in sequence. Gains LIKELY (needs a timer).
- **Evidence:** `run_menu` calls `start_match` (7989), then `restart_match` (7997-8403), all in one frame: map making (about 2 s at 768 tiles, docs/27:293), `show_map` (8469-8504), nav costs worked out twice (8125 and in `show_map`), `World::new` with its nav build, the recorder's copy of every map layer, `ai_terrain`, first hash. The target is 3 s from lobby start to first frame (docs/12:23). Nothing measures it, though a `cold-start` benchmark is listed (docs/12:139).
- **Change:** split into a pure `prepare(MatchKind) -> Prepared` on a worker (map, nav costs, world, recorder, scenery, AI terrain, several of them side by side) and a short `install(Prepared)` on the main thread for GPU uploads. Draw a loading screen with the map picture, the players and who is ready, and keep pumping the network. Work the nav costs out once.
- **Verify:** time stamps in the log for each part. Longest frame during a load under 50 ms.

### GAME-APP-6 · Select by type, sub-groups, and groups of buildings
- **Kind:** quality
- **Payoff:** big. These are the first things an RTS player tries.
- **Effort:** L (2 days for all; double-click alone is S)
- **Risk:** low. App only, no sim change.
- **Confidence:** CONFIRMED missing.
- **Evidence:** docs/08:110 and 113 and quick-reference:96 say double-click by type and Tab sub-groups are not built. Also missing by grep and reading: Ctrl-click by type, select the whole army, select idle army, stealing between control groups. Box select picks up workers along with troops (4632-4657). `Picked` (selection.rs:8) holds only one building, so ten barracks mean ten visits, and buildings cannot go in control groups. An idle-worker key and Space for the last alert exist already.
- **Change:** in order: (1) double-click and Ctrl-click select the type on screen, adding Shift. (2) A box holding any troops leaves workers out. (3) A select-army key. (4) Tab moves through types in the selection and the command grid follows (see GAME-APP-7). (5) `Picked::Structures(Vec)` with production shared across buildings of a kind, shortest queue first, and control groups for buildings. (6) Ctrl+Alt+number steals.
- **Verify:** unit tests in `selection.rs` on plain data. Sub-group key does nothing in a replay or first person.

### GAME-APP-7 · Tab hands you the enemy's side in an offline match
- **Kind:** bug
- **Payoff:** medium. One stray key in a match against the computer clears your selection and gives you the enemy's view and orders.
- **Effort:** S
- **Risk:** low
- **Confidence:** CONFIRMED
- **Evidence:** the guard at 3042 turns the key off only when `online` is set or in some replay cases. 3118 calls `switch_side` (10313) in every other case, including Conquest against the computer. docs/08:113 and quick-reference:78 describe it as a sandbox key.
- **Change:** allow it only in the sandbox, replays and `--drill` runs. In matches give the key to sub-groups. The other sandbox keys are already refused in Conquest (`edit_tool`, 3013-3023); Tab was grouped with the pace keys instead. The pace keys can stay.
- **Verify:** start Conquest against the computer, press Tab: the side stays yours.

### GAME-APP-8 · The armed order is lost when the mouse leaves the window
- **Kind:** bug
- **Payoff:** medium. The game starts in a window, and edge scroll sends the mouse to the edge, so placing a building near the window's edge can cancel itself.
- **Effort:** S
- **Risk:** low
- **Confidence:** CONFIRMED
- **Evidence:** `CursorLeft` and `Focused` call `self.hud.reset()` (2883-2912), which sets `armed = None` (hud.rs:325-331). The cursor is only confined in first person (take_command.rs:390). Edge scroll stops too, as `cursor` is `None`. Scrolling down by the edge is switched off during a match (10136-10139).
- **Change:** a `hud.release_buttons()` that clears held buttons only; keep `armed`. Add a "Keep the mouse in the window" setting, on in fullscreen. Allow edge scroll down on the last few pixels below the bar.
- **Verify:** arm a wall, leave the window, come back: still armed, and no stray click.

### GAME-APP-9 · The Execute confirmation can carry into the next match
- **Kind:** bug
- **Payoff:** small, but it skips the one confirmation on an action that cannot be undone.
- **Effort:** S
- **Risk:** low
- **Confidence:** CONFIRMED
- **Evidence:** `execute_armed` holds a deadline in `puppets.time()` (hud.rs:1995-1999). `restart_match` never clears it, and `fresh_puppets` (8416) restarts that clock at 0. Arm it at minute 20, start another match, and until minute 20 one click on Execute goes through at once.
- **Change:** clear it in `restart_match`. GAME-APP-19 removes the whole kind of bug.
- **Verify:** unit test on the reset, or by hand with two matches.

### GAME-APP-10 · Camera feel: easing, zoom to the cursor, bookmarks
- **Kind:** quality
- **Payoff:** big. The camera is touched every second of play.
- **Effort:** M
- **Risk:** low. Offer it as a setting, or tie it to Reduced screen shake.
- **Confidence:** CONFIRMED
- **Evidence:** a wheel notch changes the zoom in one step of 12% (2945) about the screen's centre. Keys and edges pan at one fixed speed, starting and stopping dead (`update_camera`, 10072-10162). `look_at` jumps. Only the ground height is eased. There are no bookmarks.
- **Change:** give `RtsCamera` a target and let the view follow it with a time constant of about 80 ms for zoom and 60 ms for pan. Hold the ground point under the cursor while zooming in. Glide for short jumps, cut for long ones. Four bookmarks. F1 to F12 are all taken outside or inside first person, so pick the keys with GAME-APP-11. Pan speed setting.
- **Verify:** unit tests: the point under the cursor stays put within a pixel; the ease gives the same place at 30 and 144 fps.

### GAME-APP-11 · One action table for keys, then rebinding
- **Kind:** quality, cleanup
- **Payoff:** medium. Known gap (docs/08:218); this adds the route.
- **Effort:** L (2 days)
- **Risk:** low
- **Confidence:** CONFIRMED
- **Evidence:** keys are written in four places that must agree by hand: the match at 2964-3293, `GRID_CODES` (570), `GRID_KEYS` (gc_ui hud.rs:43) and `HELP_GROUPS` (hud.rs:371), plus the Guide's text.
- **Change:** `enum Action` with a table: default key, modifiers, name, group, where it is allowed (match, sandbox, replay, online). The handler looks up the action, and the help list, tooltips and Guide read the same table. The "where allowed" column replaces the `clock_or_side` and `edit_tool` tests and would have caught GAME-APP-7. Rebinding is then a settings page and a map in `settings.ron`. Ship an AZERTY grid preset.
- **Verify:** test that no two actions share a key in one place, and that every action has help text.

### GAME-APP-12 · Soldiers nobody can see are fully animated every frame
- **Kind:** performance
- **Payoff:** big in large matches, most of all on the low tier.
- **Effort:** M
- **Risk:** medium. Presentation only, no sim change. The risk is a visible pop when a block comes into view.
- **Confidence:** CONFIRMED that the work is done. LIKELY for the size of the gain (a Tracy capture on a laptop would confirm it).
- **Evidence:** the regiment loop (5858-6402) calls the puppets' `update_on` for every regiment. Enemies in the fog run it in full with a draw that does nothing (5975-5985), and so does the far Commander view (6079-6088). `update_on` (puppets.rs 2172-2830) has no short path for blocks off screen: spring, duel and look for each soldier. Each soldier also calls `firm` (5818-5831), which is a `standable` test and a `clear_line` walk over the nav grid from the block's centre. In a grand battle that is about 6,000 grid walks a frame, 360,000 a second at 60 fps.
- **Change:** (1) Work out once per block and tick if the ground around it is all open, and skip `firm` then. Most blocks stand on open ground. (2) Update blocks that are off screen or in fog every fourth frame with the summed `dt`, staggered by slot. (3) Blocks in the Commander view only need the block's pose; re-seed the soldiers from their slots on the way in. Falls and corpses must still be counted when a block is skipped.
- **Verify:** a headless timer (GAME-APP-13) before and after. Compare still pictures of a battle seen all along: no change.

### GAME-APP-13 · Measure the CPU half of a frame, and shed load when it is slow
- **Kind:** test/CI, performance
- **Payoff:** big. It guards every presentation change after it, and helps the machines that need help most.
- **Effort:** M
- **Risk:** low
- **Confidence:** CONFIRMED
- **Evidence:** docs/12:147 leaves the frame half to be "measured on real machines later". The budgets are 1.0 ms for presentation and 0.5 ms for the interface, and docs/10 gives 0.5 ms for 10,000 puppets, but no CI job checks them. `AutoResolution` and `Governor` (resolution.rs) read GPU time only, so a frame that is slow on the CPU keeps its full crowd, corpses and ambient life.
- **Change:** a `gc_bench` scenario that loads a saved late-game world and runs the gather steps with no GPU: puppets, buildings, scenery, HUD, ambient. Count instructions and gate them like the sim's. Give `Governor` a second input, CPU time without the tick, with steps such as fewer ambient creatures, half-rate far puppets and fewer corpses. The puppets move out of `main.rs` far enough for this once GAME-APP-18 has cut `frame` into phases.
- **Verify:** the benchmark fails when a pass is deliberately doubled.

### GAME-APP-14 · The recording is encoded and written on the frame thread every minute
- **Kind:** performance
- **Payoff:** medium. Removes a hitch once a minute for the whole match.
- **Effort:** S
- **Risk:** low
- **Confidence:** CONFIRMED that it is synchronous. LIKELY for the time: an estimated 10 to 25 ms on a 768 map.
- **Evidence:** `save_recording` (8871) calls `replays::save`, then `Replay::encode` (gc_replay lib.rs:1501), which writes and compresses the whole map each time. On a 768 map that is about 6.5 MB of layers (2.36 MB of nav alone) that have not changed since tick 0. Then a file write.
- **Change:** encode the fixed part once at match start, keep the bytes, and hand the new commands to a background writer thread. On quit, wait for it.
- **Verify:** same bytes as today's encoder in a test. Longest frame at the minute mark.

### GAME-APP-15 · Online movement is timed from when a frame noticed the turn
- **Kind:** quality
- **Payoff:** medium. Smoother marching online, above all below 60 fps.
- **Effort:** S
- **Risk:** low
- **Confidence:** CONFIRMED by arithmetic. LIKELY that players see it, as the soldiers' springs hide part of it.
- **Evidence:** `o.last_turn = now` (7479-7483) restarts the interpolation at the frame that played the turn. The true time is known: `g.go_at + length * handed` on the host and `g.due` on a joiner (lan.rs near 2499 and 2590-2605). At 45 fps the steps come out as 0.44, 0.44, then 0.11 of a tick. Plates, banners and the hero camera have no spring to hide it. Offline carries the remainder in `sim_clock` and is right.
- **Change:** `Lan::next_turn` also returns the instant the turn was due; use it for `last_turn`, clamped to at most one tick ago.
- **Verify:** test with a fake clock at 45 fps: equal steps to within 5%.

### GAME-APP-16 · Launch does everything in one line before the first picture
- **Kind:** performance
- **Payoff:** medium. The target is 1 s from launch to menu.
- **Effort:** M
- **Risk:** low
- **Confidence:** CONFIRMED for the order. Times unmeasured.
- **Evidence:** `App::start` (2215-2795) runs in sequence: window, renderer, a 512-tile map, terrain upload, data, every model (about 350 MB), scenery, a world, AI terrain, sound. Settings are read from disk twice. None of the world or AI work is needed for the menu.
- **Change:** draw the menu over a plain backdrop at once. Make the map, load data and unpack models on scoped threads and upload in slices. Build the sandbox world and AI terrain only when a match starts.
- **Verify:** log launch to first menu frame. Add it to the smoke runs as a warning.

### GAME-APP-17 · Gather the buildings once per frame
- **Kind:** performance, cleanup
- **Payoff:** medium in walled late games, small otherwise.
- **Effort:** M
- **Risk:** low
- **Confidence:** CONFIRMED for the count. LIKELY for 0.1 to 0.4 ms a frame with 1,000 wall pieces.
- **Evidence:** about 15 passes over `structures()` a frame, each scanning the 2,048-slot pool and building a full `StructureView` (gc_sim structures.rs:1265-1296). Among them: wall lines (5729), decks (5746), looks (5747), `push_buildings` (5748), footprints (10779), base smoke (6730), homes (6769), towns (6814), town sites (6873), the minimap (hud.rs:1171). About 25 places also repeat the `reveal || fog.sees_tile(...)` test by hand.
- **Change:** one `FieldView` built after the ticks, in kept buffers: buildings with their seen, on-screen and distance flags, and regiments likewise. Every pass reads that. Slow-changing lists (homes, towns, smoke) refresh a few times a second.
- **Verify:** the benchmark in GAME-APP-13. Same pictures.

### GAME-APP-18 · Split `main.rs`
- **Kind:** cleanup
- **Payoff:** big for every later change. 13,292 lines, one 1,684-line `frame`, about 170 fields.
- **Effort:** L, but in 14 small moves
- **Risk:** low if bodies do not change
- **Confidence:** CONFIRMED
- **Evidence and change:** the full plan with line groups, target files and order is under "Splitting main.rs" below.
- **Verify:** each step builds with no change in goldens. `git diff --color-moved` shows only moves.

### GAME-APP-19 · Build per-match state fresh instead of resetting it by hand
- **Kind:** cleanup, bug prevention
- **Payoff:** medium
- **Effort:** M
- **Risk:** low
- **Confidence:** CONFIRMED
- **Evidence:** 8295-8373 resets about 50 fields one at a time. Not reset: `execute_armed` (GAME-APP-9), `order_marks`, `road`, `road_on`, `last_right`, `last_brigade`, `army_plan`. The last six looked harmless when traced, but only by luck.
- **Change:** move them into `struct MatchState` with a `new(...)`, and replace the block with one assignment.
- **Verify:** the compiler: a new field cannot be left out.

### GAME-APP-20 · One path for a tick: offline, online, replay and jump
- **Kind:** cleanup
- **Payoff:** medium. It is also the groundwork for GAME-APP-1.
- **Effort:** M
- **Risk:** medium. The order of commands is part of the recording.
- **Confidence:** CONFIRMED
- **Evidence:** four copies of "fill `pending`, step, check": the offline loop, the replay branch inside it, the `jump_to` loop (5593-5664) and `online_turns` (7369-7485). "Time stands still behind the menu" is worked out five ways. The `catching_up` test is written out about nine times. Recording is created twice (8247-8294) and its header filled twice (8607-8622, 8711-8721). GAME-APP-3's loud jump is a result of this.
- **Change:** `enum TickSource { Local, Lan, Replay }` that gives the next tick's commands, and one `advance(source, budget, heard)` loop.
- **Verify:** goldens, `lan_match.rs`, and a recording of a scripted offline match identical before and after.

### GAME-APP-21 · Smaller performance items
- **Kind:** performance
- **Payoff:** small each
- **Effort:** S each
- **Risk:** low
- **Confidence:** as marked
- **Evidence and change:**
  - *`blocked_marks`* (12806; built at 2379, 8142, 8493): one 36-byte box for each blocked nav cell at every map load, for a debug view (`G`, 6454) that draws at most 65,536. On a 768 map an estimated 18 to 25 MB held. Build it when `G` is pressed. CONFIRMED.
  - *Rehearsal threads* run at normal priority (gc_platform thread.rs:10-40) on all but two cores, against the frame on a 4-core laptop. Set a background class on Mac and below-normal on Windows. LIKELY.
  - *`frame_latency`* defaults to 2 (gc_render lib.rs:311). Trying 1 when CPU plus GPU time fits would take up to a frame off mouse response. LIKELY; needs a real machine.
  - *Corpses* (`push_corpses`, 9207-9279) are placed afresh each frame though they never move. The perf log gives 0.3 ms for 6,052 and 1.65 ms for 32,768, all in view. Keep settled ones in map cells with finished instances and cull by cell. CONFIRMED, only worth it late in long matches.
  - *Memory query and window title* every 500 ms in release (7196). Fold into the overlay. CONFIRMED, tiny.
- **Verify:** heap by tag in the overlay, Tracy, and the benchmark in GAME-APP-13.

### GAME-APP-22 · A short message log
- **Kind:** quality
- **Payoff:** medium. News is lost in the busiest moments.
- **Effort:** S
- **Risk:** low
- **Confidence:** CONFIRMED
- **Evidence:** `say` (12377) has one 5-second line; a second message replaces the first. Camp, hamlet, season, weather, siege and refusal lines all share it.
- **Change:** keep the last 30 with their place on the map. Show up to three, with refusals ("You can't build there") apart from news. Click a line to look there. Space steps back through them.
- **Verify:** two events in one tick both show.

### GAME-APP-23 · Small cleanups and stale docs
- **Kind:** cleanup, docs
- **Payoff:** small
- **Effort:** S
- **Risk:** low
- **Confidence:** CONFIRMED
- **Evidence and change:** doc comments sit on the wrong item near 552-560, 12538, 12865 and 12891. `stats.tick_time` covers all of `step`, so the overlay's "sim ms" also counts sounds, news and marks; time `World::tick` alone. Order functions such as `army_order` swap `self.selected` for a moment; pass a slice of handles. The roadmap-gaps list says effects, voices and interface volumes are not applied; they are now (sounds.rs:294-298). Colour-blind palettes and high-contrast banners are saved but still do nothing.
- **Verify:** reading.

---

# Answers to the extra questions

## The frame today, on one thread

| Step | Where | Loops over | Cost |
|---|---|---|---|
| Timing, camera | 5543-5590, 10072 | nothing | tiny |
| Simulation | `step`, 7230 | the sim | p99 6.48 ms with six players, 16.6 ms worst; lands on one frame in three at 60 fps |
| Minds | 5657, or `online_turns` | each AI | about 0.9 ms p99, rare ticks over 100 ms, first plan up to 1.9 s |
| Tick watchers | in `step` | regiments, events | not measured apart from the tick |
| Recording | 8871 | the whole map | once a minute, est. 10 to 25 ms |
| Buildings, scenery, camps | 5729-5776 | buildings, about 15 times a frame | est. 0.1 to 0.4 ms |
| Soldiers | 5858-6402 | **every soldier**, seen or not, with a grid walk each | budget 1.0 ms, not measured in CI. Likely the largest steady cost |
| Corpses and arrows | 9207-9279 | up to 32,768 and 24,576 | 0.56 ms for a grand battle's dead, 2.3 ms worst (perf log) |
| Interface | `run_hud` | buildings, selection; asks the sim about each button every frame | budget 0.5 ms |
| Fog, land, scars | after the UI | map cells, 4 times a second | small |
| Ambient life | 6525-6891 | buildings 4 times, regiments twice, creatures | small, several short-lived `Vec`s |
| Render | `renderer.render` | instances, copied twice more on the way | budget 1.5 ms |

The spikes come from the simulation, the minds and the recording. The steady cost comes from the soldiers. GAME-APP-1 answers the first and GAME-APP-12 the second.

## What it takes to move the simulation

See GAME-APP-1. In short: twin worlds rather than a snapshot. Memory is 7 to 26 MB for each extra world against a 6 GB budget. The sim's 8 MB budget would be read as "per world". An offline click still lands within one tick, plus the lead of a few milliseconds in the rare case where the click falls inside it.

Order of work: GAME-APP-20 (one tick path), then the minds thread, then the sim worker. The minds thread alone removes the worst stalls.

## Splitting main.rs

Child modules can read private fields of `Running`, so whole `impl Running` blocks can move with no change to their bodies.

| Step | New file | What moves (today's lines) |
|---|---|---|
| 1 | `convert.rs` | number and angle helpers, `drawn_pose`, `pose_between` (12832-13038) |
| 2 | `options.rs` | command-line options and their tests (727-1223, 2675-2697, 13154-13208) |
| 3 | `map_keys.rs` | `MapKey`, `make_map`, `LAST_MAP`, `set_terrain` (12610-12803) |
| 4 | `scenes.rs`, `sandbox_tools.rs` | dev scenes (10931-11337); sandbox keys and tuning (10311-10528, 12145-12338) |
| 5 | `overlay.rs` | stats and dev overlay (10164-10309, 12376-12607) |
| 6 | `draw_buildings.rs`, `draw_life.rs`, `draw_field.rs` | (10531-10773, 11339-11410, 11770-12045); (10891-10929, 11412-11768, 12047-12143); (1665-1817, 8990-9279, 10000-10070) |
| 7 | `news.rs`, `marks.rs` | news functions; `leave_marks` cut into news and marks (9295-9765) |
| 8 | `picking.rs` | what is under the cursor (3858-3927, 4446-4470, 4617-4657, 4965-5053, 5460-5540) |
| 9 | `orders.rs`, `groups.rs` | orders (3929-4615, 5055-5458); control groups and armies (4659-4816) |
| 10 | `view.rs` | ride, zoom and camera update (4818-4963, 10072-10162, 12350-12374) |
| 11 | `match_setup.rs` | `UnitTable`, match kinds, `restart_match` (1592-1657, 1996-2087, 7989-8792) |
| 12 | `turns.rs` | `step`, `online_turns`, recording, verdict (7228-7589, 8794-8962) |
| 13 | `startup.rs`, `input.rs` | `App::start`, `main` (2096-2796, 13041-13070); events, mouse, menu keys (2798-3377, 3567-3828, 7591-7985) |
| 14 | `frame.rs` | `frame` cut into `advance_sim`, `gather_field`, `push_regiments`, `run_ui`, `advance_ambience`, `gather_lights`, `submit` (5542-7226) |

Then group the fields, one struct a change: `Clock`, `View`, `Command`, `Picture`, `Pacing`, `Dev`, and `MatchState` (GAME-APP-19). Steps 1 to 13 are mechanical. Step 14 is the first that needs care, because phases share local variables. Do the split when few branches are open, as each step conflicts with anything touching the same lines.

## Duplicated between offline, online and replay

Listed in GAME-APP-20. One difference is on purpose: offline minds run before the tick, the host's run after it. With a minds thread both become the same.

## Input feel

- Click to picture: the order's mark shows on the next frame (`mark_order`). The troops react within one tick, 50 ms, offline. From project memory: online it was measured at 73 to 77 ms for the host and 64 to 229 ms for a joiner.
- What lags or jars: the camera (GAME-APP-10), the renderer's two-frame queue (GAME-APP-21), uneven online steps (GAME-APP-15).
- What is missing: GAME-APP-6 and 11. What surprises: GAME-APP-7 and 8.

## Memory held by the app

The art packs and the renderer dominate and are other areas. In this crate, on a 768 map: `blocked_marks` 18 to 25 MB (waste, GAME-APP-21), the recorder's own copy of the map layers about 6 MB, box instances 2.4 MB, corpses 768 KB, arrows 576 KB, the sim heap 7 to 26 MB. Sharing the map layers by `Arc` between the recorder and `LAST_MAP` would save the 6 MB. The rest is not worth chasing.

---

# Checked and fine

- The world changes only through commands after setup. No presentation code writes to it.
- Rejoin catch-up is budgeted per frame, silent, and shows a banner.
- `write_atomic` skips `fsync` on purpose.
- The replay list and the lobby's map pictures already load on their own threads.
- AI rehearsals are off the main thread and a live game never waits for them.
- Finding the ground under the cursor costs a few microseconds a call.
- The fog picture updates four times a second, not every frame.
- Hidden windows sleep, the frame cap waits instead of spinning, and the first click back into the window gives no order.
- Execute and Recruit are refused while watching a replay.
- `gate_swings` and `shooting` live across matches but correct themselves.
- The ground texture pack is only unpacked on Ultra.
- Volume settings for effects, voices and the interface now work.
- First-person state is cleared on focus loss, menu, death and match change.
