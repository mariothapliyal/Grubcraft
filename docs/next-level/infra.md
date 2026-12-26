# Findings: infra (net, match, replay, map, platform, assets, tools, CI)

Main at 4827c14, 2026-12-21. Nothing in the repository was changed. Paths are from the repository root.
"Measured" means timed here or read from CI logs. The rest is from tracing the code.

## Top 5

1. **INFRA-1** (urgent): main's newest build was never published, because a wall-clock timing check failed. Friends still have the 10 December build without the updater.
2. **INFRA-2**: save games, crash recovery and "carry on after the host left" can be built from the recording the game already writes every minute. No snapshot code is needed.
3. **INFRA-3**: take the art out of the executable. The Mac download halves, and a code-only update falls from 460 MB (Mac) or 242 MB (Windows) to roughly 10 to 20 MB.
4. **INFRA-4**: turns only advance when a frame is drawn, so any hitch on the host (AI ticks of 780 to 900 ms measured today) freezes every player.
5. **INFRA-5**: every Conquest map has the same 15 things at the same offsets from each start, and exactly the same share of mountains. That is why maps feel alike.

---

### INFRA-1 · Main's newest build was never published: a noisy timing check blocks releases
- Kind: test/CI
- Payoff: big. Friends get builds when the code is good, not when a shared runner is quick.
- Effort: S, Risk: low. No sim change.
- Confidence: CONFIRMED
- Evidence:
  - `latest.yml` run 50634701447 for 4827c14 (2026-12-20) failed in "Test (Windows x64) / Simulation benchmark and budgets". Drill p99 was 2,172, 2,176 and 2,167 us against a 2,000 us budget in all three tries. Every hash and every other job passed. Publish was skipped (`latest.yml:32-36` needs `ci`).
  - The `latest` release is still 2363838 from 2026-12-10 (checked again today). The updater merged in #507 has reached nobody.
  - Of the last 100 `latest.yml` runs 17 failed. For 10 the failing step is recorded, and 9 of those are this same step (6 Windows, 3 Linux).
  - macOS already only warns (`ci.yml:160`, `--warn-on-time`). The comment at `ci.yml:152-157` says the instruction counts are the real guard.
- Change:
  1. Now: re-run the failed job of run 50634701447.
  2. Pass `--warn-on-time` on Windows as well as macOS. Keep the Linux wall-clock gate on pull requests, and pass the flag there too when `ci.yml` is called from `latest.yml`. Allocations, heap, hashes and callgrind stay hard failures.
  3. The drill is truly close to its budget (2,656 us p99 on this container), so also treat it as a real target for the sim work.
- Verify: `gh run rerun 50634701447 --failed`, then `latest` shows 4827c14. Later, a deliberate 10% slowdown still fails on callgrind.

### INFRA-2 · Continue a match from its recording: saves, crash recovery and host loss without snapshots
**Built:** offline 2026-12-23, with friends and from a list 2026-12-26 (docs/11, Save, load and replays).
- Kind: mechanic
- Payoff: huge. A match can be stopped and picked up another evening, a crash costs at most a minute, and a host who quits no longer ends the game for everyone.
- Effort: L for all of it, M for one machine only. Risk: medium. No sim change (one `FORMAT` bump).
- Confidence: CONFIRMED that the pieces exist and are fast enough.
- Evidence:
  - Every battle is recorded and saved once a minute of game time, when decided and on leaving (`gc_game/src/replays.rs:24`, `main.rs:5678`, `main.rs:8871`), by every machine in a network match.
  - `gc_match/src/restage.rs:25` `world_at` already plays a recording headless to any tick. `Running::step` already takes recorded orders (`main.rs:5641`), and `play_from` already hurries a match on at 200 ticks a frame (`main.rs:5611-5628`).
  - Minds can take over a town as it stands (`conquest_ai.rs:143` `cover_mind`, `gc_match/src/cover.rs`), so AI memory does not have to be saved.
  - Speed, measured today: `conquest-titan-1v1.gcr`, 12,000 ticks, 1.45 s. A 20 minute match of six Warlords with thinking, 16.4 s. So a 40 minute match continues after roughly 10 to 40 s of loading.
  - What is missing: the recording does not hold the lobby (`MatchStart`: levels, names, slots, settings). `Msg::Start` already encodes it (`gc_net/src/proto.rs:448`).
- Change:
  1. `Header` gains `lobby: Option<Vec<u8>>`, the encoded `MatchStart` as opaque bytes, and an "unfinished" test (`result` is `None` and nobody left by choice). `FORMAT` 76.
  2. Main menu: **Continue** when the newest unfinished recording has this build's `SIM_VERSION` and data hash. If it does not, say which build it needs. The updater should warn when an unfinished match exists.
  3. Loading: `restart_match` as normal, then feed `commands_at(tick)` through `step()` with no minds, no sound and no drawing beyond a progress bar. Compare the last checkpoint hash. Then seat a mind at its own level in each AI slot. The new recording is complete because `step()` records.
  4. Network: the host's Continue opens a lobby with the same slots. On start, fill `HostGame.history` from the recording and let each joiner come in by the existing rejoin path (`Lan::rejoin`, `catch_up_to`). Anyone's recording works, so another player can host.
- Verify: a `MemoryNet` test that plays 3 minutes, drops the host, continues from a joiner's recording and ends with equal hashes. A stress scenario that continues a 10 minute Conquest match and checks the last checkpoint.

### INFRA-3 · Take the art out of the executable
- Kind: performance
- Payoff: huge for updates and day to day work. Mac download 460 to about 240 MB; code-only updates about 10 to 20 MB; no 410 MB link for each build of the game.
- Effort: L, Risk: medium. No sim change.
- Confidence: CONFIRMED for the sizes. LIKELY for faster first launch (time it on a clean Mac and Windows PC).
- Evidence:
  - About 400 MB is embedded by `include_bytes!`: `gc_game/src/models.rs:15,24,34,46,49`, `scenery.rs:28`, `sounds.rs:38`, `gc_render/src/surface.rs:17`, `rock.rs:146-148`. The Linux release binary is 425,841,064 bytes; `gc_game`'s object file alone was 409,976,920.
  - `scripts/bundle-macos.sh:27` joins two whole executables with `lipo`, so the Mac app carries the art twice. Zips: 459,644,336 bytes (Mac), 241,781,526 (Windows).
  - Every update downloads the whole zip (`gc_platform/src/update.rs`), although most changes touch no art.
  - docs/12 budgets: executable at most 15 MB (25 hard), install at most 250 MB (400 hard). Both are missed. docs/10 already names memory mapping as the target.
  - `gc_game/build.rs:45-47,70-100` parses and rewrites 320 MB of models on every commit or branch switch, because it watches `.git/HEAD` and `refs/heads`.
  - Nothing in `gc_assets` needs `'static`: `Pack::parse` and every view borrow for `'a`. Only the loaders listed above do.
  - Honest limit: mapping does not lower RAM by itself. The embedded bytes are read-only pages that the system already loads on demand and can drop.
- Done 2026-12-23: `crates/gc_art` embeds the packs with the assembler, so the compiler no longer reads them, and joins the models only when one changes. What is below is still to do; `gc_art`'s functions are the one place to change.
- Change:
  1. Bundle step writes `art-<hash>.pak` (joined models, ground, scenery, detail, sounds) to `Contents/Resources` or beside the exe. Keep the small data pack embedded.
  2. `gc_platform::art::open()` maps it once (`memmap2`, or `mmap`/`MapViewOfFile` by hand) and leaks the mapping, which gives `&'static [u8]`, so the loaders change by one line each. Developer builds map the files in `assets/` directly, which also removes `join_models` from `build.rs` (join at bundle time, or load the 13 packs through `ModelTables`).
  3. Check the name, size and format on start and show a clear message if the file is missing. Hash it only after an update, not at each launch.
  4. `build.txt` gets one line for the art and one for the code. The updater keeps the art when the hash matches. Publish art as its own release asset.
  5. The pre-update builds understand only whole zips, so keep publishing those for a while.
- Verify: `scripts/smoke-run.py` on both systems, `--apply-update` with and without an art change, `size` of the executable, time to menu before and after on a freshly downloaded copy.

### INFRA-4 · Turns and packets move only when a frame is drawn
- Kind: performance
- Payoff: big. A slow frame, a big AI plan or a minimised window on one machine stops hurting the others.
- Effort: M for the timer fix, L for the thread. Risk: medium. No sim change.
- Confidence: CONFIRMED for the coupling and the hitches. LIKELY for a minimised window on Windows (needs one test on a PC).
- Evidence:
  - `Lan::pump`, `submit` and `next_turn` are called only from `online_turns` (`main.rs:7368-7475`), which is called only from `frame()` (`main.rs:5589`), which runs on `RedrawRequested`.
  - The host's bundles are closed while it simulates (`lan.rs:2493` `host_turn`, `lan.rs:2406` `close_turn`). A joiner keeps one spare turn, 50 ms. So a host stall of more than about 100 ms stops everyone.
  - Measured today with `match_speed`, 20 minutes, Large map: the longest AI tick was 781 ms (4 Generals), 800 ms (6 Generals) and 898 ms (6 Warlords), with 12 to 14 ticks over 16.7 ms in the six-player games. A laptop would take longer.
  - `about_to_wait` (`main.rs:3353-3376`) only asks for a redraw. Its own comment expects a minimised window to get no redraw. A minimised joiner is then silent for 3 s and the match pauses for up to 90 s; a minimised host freezes it.
  - The Mac bundle does not opt out of App Nap (no `NSAppSleepDisabled`).
- Change:
  1. Small: in `about_to_wait`, during a network match, call `online_turns` if more than one tick has passed since the last call, and cap `WaitUntil` at the next turn. Hold an activity assertion on the Mac during a network match.
  2. Big: move `Lan` to its own thread (it is already `Send`). It pumps every few ms and closes turns on the wall clock, up to `MAX_HOST_LAG` turns ahead of the host's own simulation. The game thread exchanges orders, closed turns and events through two queues. AI orders simply land in a later turn, as they may today.
- Verify: a `MemoryNet` test where the host takes 900 ms over one tick and a joiner's longest gap between turns stays under 150 ms. On Windows, minimise a joiner for a minute.

### INFRA-5 · Conquest land that does not repeat itself
- Kind: quality
- Payoff: big. New openings and new fights each match, which matters most for a small group of friends who learn maps fast.
- Effort: L (each step stands alone), Risk: medium. No `SIM_VERSION` bump; `MAP_MAKER` and `PROTOCOL` bump. Goldens store their maps, so they do not change.
- Confidence: CONFIRMED
- Evidence, what is constant today:
  - `gc_map/src/conquest.rs:97-133`: `SHARE` is 15 pieces at fixed offsets. The village is always at (-55%, 30%) of the reach, the Shrine at (65%, -15%), the frontier slot straight ahead at (0, 80%), and the guards are always Bile Toads or Marrow Golems. `grown/mod.rs:1545` places them in that order for every start on every map, moving a piece only where the ground refuses it.
  - `grown/mod.rs:306-313`: starts are always `plateaus(n)`, the same fixed places.
  - `grown/mod.rs:193-233`: `Dials::of` is three constant sets. `grown/shape.rs:72` cuts mountains at an exact percentile, so every Mixed map has 30.0% mountain country before clearings. Noise sizes are fixed fractions of the side.
  - `grown/mod.rs:967-976`: Conquest is always Mirrored, one half the turned copy of the other.
  - "Random" picks one of three wildnesses. Only Hollow Lung and Marrowfen have a character of their own (`grown/preset.rs:36`).
- Change, in order of value for effort:
  1. **Shuffle the share**: for each seed pick one of the 8 turns and flips of the contested pieces, and one of a few hand-made layouts. Every start uses the same one, so the equal-walk rule in `shares` still holds. Pick each guard from the creeps that suit the biome there.
  2. **Draw the dials**: `Dials::drawn(wildness, seeds)` with a range for each number (for example mountains 200 to 420 for Mixed, `river_per_mille` 7 to 16) and a noise scale of 0.7 to 1.5.
  3. **Named characters** through the existing `Preset` route: lake country, canyon land, one great ridge with passes, old forest, bone waste, braided delta. Random picks one, and the lobby shows its name beside the preview.
  4. **Move the starts** by the seed, up to about a tenth of the side, in mirrored pairs.
- Verify: `gc_mapcheck` sweeps (`SWEEP=1`) for fairness and room, a count of maps that fall back to Classic (0 of 240 today), a contact sheet of 24 seeds before and after.

### INFRA-6 · Grow maps two to four times faster with the same result
- Kind: performance
- Payoff: big on the largest maps. docs/41 records 3.7 to 5.5 s for a 768 Measured map and about 10 s when it is grown again, against a target of 3 s from lobby to first frame.
- Effort: M, Risk: low. No sim change and no `MAP_MAKER` bump: the land stays the same to the byte.
- Confidence: CONFIRMED for what runs and in what order. LIKELY for the gain (time `grown_load_time` before and after).
- Evidence:
  - docs/41 says most of the time is the full walks over 590,000 tiles. `grown/ways.rs:244` `walk` is a Dijkstra on a `BinaryHeap`.
  - Walks for one six-start Measured map: up to 5 a round for 8 rounds in `open_ways` (`ways.rs:171-179`), 6 plus one for each accepted move in `settle` (`starts.rs:418-478`), 6 in each `true_unfairness` (`mod.rs:663`), and `refine_starts` may repeat all that twice. All one after another on one thread.
  - `grow_fair` (`mod.rs:440-462`) starts the second seed only after the first proves unfair. `describe_conquest_preset` (`mod.rs:950`) tries up to 16 seeds in turn, and about one in five Conquest maps needs a second (docs/41:128).
  - Only `stamp.rs:390` uses threads, and grown land never calls it.
- Change:
  1. Replace the heap in `walk` with a ring of buckets. A step costs at most 14 x 255 / 10 = 357, so 358 buckets do. Shortest distances are unique, so the result cannot differ.
  2. Run the walks of a round on scoped threads, one for each start.
  3. Grow the next seed at the same time on another thread and throw it away if the first will do. Keep the order of preference.
  4. Then thread `fbm` by rows (each value depends only on its place and seed).
- Verify: the pinned fingerprints in `gc_map/src/lib.rs` must not change. Time 768 Measured and 640 Conquest.

### INFRA-7 · One joiner's message can freeze the match for everyone
- Kind: bug
- Payoff: medium. It takes a modified game to do it, but it ends the match for all, and the fix is a few lines.
- Effort: S, Risk: low. No sim change.
- Confidence: CONFIRMED by tracing.
- Evidence:
  - `lan.rs:1166-1176`: `Msg::Loaded { error: Some(why) }` is accepted at any time in a match and becomes `"{name} could not start: {why}"`. `why` has no length limit (`proto.rs:620`), and `pump` takes packets of up to 2,048 bytes (`lan.rs:796`).
  - `peer_gone` calls `tell_everyone` (`lan.rs:1519`), which sends it as a `Msg::Notice`.
  - `link.rs:80-85`: `send` checks the size only with `debug_assert!`. In a release build `packet_from` (`link.rs:151-158`) can never fit it, so it stops at that message with nothing sent. The stream is in order, so no later turn reaches any other joiner.
  - Also in `pump` (`lan.rs:797-808`): any socket error but `WouldBlock` loops again with no limit. An error that stays would hang the frame (LIKELY; it needs a socket that keeps failing).
- Change: accept `Loaded` only while that peer is loading; cut `why` to 200 bytes on a character boundary; make `Link::send` drop and log an oversized message in release too; stop `pump` after 32 errors in a row and after a few thousand packets.
- Verify: a `lan_match` test in which one joiner sends a 1,500 byte `Loaded` error mid-match and the others play on.

### INFRA-8 · Cut CI from 31 to 38 minutes to about 20
- Kind: test/CI
- Payoff: medium. Every pull request and every release waits for it, and `latest.yml` runs all of it again after each merge.
- Effort: M, Risk: low. No sim change.
- Confidence: CONFIRMED for the times (run 50628134507). LIKELY for the total saved.
- Evidence, in minutes: Windows tests 31.2 (building 14.2), Linux tests 30.0, macOS app 20.3, Windows app 18.3, macOS tests 17.6, Linux smoke 9.5. About 134 job-minutes.
  - Test programs run one after another. The longest: `gc_map` unit tests 144 s on Windows and 101 s on Linux (`every_field_map_joins_its_starts`, `lib.rs:339`, makes 18 x 2 x 4 = 144 maps in one test), `gc_mapcheck` recipes 142 and 105 s, `gc_game` 102 and 77 s.
  - `ci.yml:119` runs all 961 `gc_game` tests a second time to cover the `dev` feature: 3.7 minutes.
  - Linux builds the workspace three times in one job (tests, release Conquest games, dev feature).
- Change:
  1. Use `cargo nextest`, and split the 144-map test by map choice so it spreads over the cores.
  2. Run only the tests that the `dev` feature adds.
  3. Map sweeps in full on Linux only. Windows and macOS check the pinned fingerprints, which is what can differ there.
  4. Split the Linux job into debug tests and release checks (goldens, Conquest, stress, benchmarks) that run side by side.
  5. In `latest.yml`, reuse the pull request's artifacts when the merged tree equals the tree that was tested.
- Verify: the same list of tests by name before and after, and the wall time of three runs.

### INFRA-9 · Rejoin that survives a new address, and catches up at full speed
**Built 2026-12-26** (docs/11, Disconnects and rejoining).
- Kind: bug
- Payoff: medium. A friend whose laptop hops from Wi-Fi to cable can get back in, and waits less.
- Effort: M, Risk: low. No sim change; `PROTOCOL` bump.
- Confidence: CONFIRMED
- Evidence:
  - `lan.rs:1430-1445`: a place is given back only to the same name and the same IP address. A link is also tied to its address, so a new address during a match means the place is lost for good and the computer plays it to the end.
  - Catching up runs at most 25 ms of ticks a frame and still draws each frame (`main.rs:715`, `main.rs:7451`).
  - At today's speed a 40 minute match is roughly 10 to 40 s of simulation. docs/11 still says 2 to 3 s for each minute of play, which is now several times too slow.
- Change: put a random 128-bit token in `Msg::Start`, keep it beside `last_game` in the settings, and accept token or (name and address). While `catching_up()`, draw a progress screen about ten times a second and spend the rest on ticks. Correct docs/11.
- Verify: a `lan_match` test that rejoins from another address with the token, and one that fails without it. Time a 20 minute rejoin.

### INFRA-10 · One command encoding instead of two identical ones
- Kind: cleanup
- Payoff: medium. About 900 lines go, and a new command is written once instead of twice.
- Effort: M, Risk: low. No sim change; `PROTOCOL` bump.
- Confidence: CONFIRMED
- Evidence: `gc_net/src/wire.rs:284-1184` and `gc_replay/src/codec.rs:307-868,1246-1590` write and read some 74 commands by hand. I compared the two token by token with numbers removed: the same fields in the same order with the same primitives. Apart from the player byte, layout and small helpers (`angle`, `trade_post`, `cast_target`), only the tag numbers differ (for example `Concede` 46 and 48). docs/11 keeps them apart so that a protocol change never breaks stored replays.
- Change: that reason protects the file's encoding, which is already append only. So move the replay's `Reader`, `Writer` and `command` to a small `gc_codec` crate (or a module in `gc_sim`) and let `gc_net` use them. The wire is free to change with `PROTOCOL`, so it can take the file's tags. Keep `Msg` and packets in `gc_net`. Check that a steering order stays as small as it is now.
- Verify: all goldens and old-format tests unchanged, `garbage_never_panics` on the shared reader, `lan_match` green.

### INFRA-11 · Model textures: a third of the space is nearly empty layers
- Kind: performance
- Payoff: medium. About 50 to 60 MB less GPU memory, download and load work, with no visible change expected.
- Effort: M, Risk: low. No sim change.
- Confidence: CONFIRMED for the sizes (I read every material in the 13 model packs). LIKELY for "no visible change" (needs a side by side).
- Evidence: 185 materials x 3 layers of 128 px BC7 with mips = 194 MB. The `EmissiveMetal` layer (`gc_assets/src/model.rs:91`) is 65 MB of that, and in most materials it has between 26 and about 3,000 different blocks out of 16,384. 37 layers are one single block repeated, 13 MB (all 16 creature materials' normal and emissive layers, and the emissive layer of bridges and wall kits).
- Change: bake `EmissiveMetal` at 64 px into its own texture array (65 to 16 MB) and point constant layers at a shared 4 px one. A larger step for the renderer: upload only the factions in the match, since all four go to the GPU today.
- Verify: showroom pictures of each faction before and after, and the smoke run's memory report.

### INFRA-12 · Updater: three small holes
- Kind: bug
- Payoff: small. Rare, but one of them can leave a friend with no game to start.
- Effort: M, Risk: low. No sim change.
- Confidence: CONFIRMED
- Evidence:
  - `update.rs:486-510` `swap_files` renames each old file to `.old`, then moves the new one in. A power cut or a kill between the two for `grubcraft.exe` leaves no exe. The list of old files is written after the swap, so nothing knows how to undo it.
  - `latest.yml:68-77` deletes the release before it makes the new one and uploads two zips, about 700 MB. For those minutes the check gets a 404, and a download in progress may break. It fails safely and says so.
  - A broken download starts from zero.
- Change: write the list before the first rename and move `grubcraft.exe` last; upload to a draft release and switch over at the end; add `--continue-at -` for a zip whose `build.txt` has not changed. INFRA-3 makes the last one matter much less.
- Verify: extend the `--apply-update` CI test to stop after the first rename and start again.
- On trust: HTTPS to GitHub plus the owner's account is what protects friends. The checksum sits beside the zip, so it catches damage, not a stolen account. For a private game that is reasonable. A signature with a key kept off GitHub would close it.

### INFRA-13 · No test gives the simulation nonsense orders
- Kind: test/CI
- Payoff: small. One bad index in one order handler would crash every player's game at once (`panic = "abort"`, `Cargo.toml:91`), and any joiner can send any order.
- Effort: S, Risk: low. No sim change.
- Confidence: CONFIRMED that there is no such test. I traced about 25 handlers and found no way to panic a release build.
- Evidence: `garbage_never_panics` covers only decoding. `gc_sim/tests/commands.rs` has four hand-written cases. One example a test would find: `HandOver { to: 200 }` reaches `1 << party` on a `u8` (`verdict.rs:207`), which panics in a debug build and wraps in release.
- Change: a seeded test that decodes random bytes to commands (`read_command` already gives in-range types), mixes in real handles, extreme positions and every unit, building and hamlet number, and ticks a Field Battle, a Conquest and a Siege world for a few thousand ticks with overflow checks on.
- Verify: it finds the `HandOver` shift. Fix that with a bounds check, then keep the test.

### INFRA-14 · The once-a-minute save packs the whole map again on the main thread
- Kind: performance
- Payoff: small. One long frame a minute goes away on big maps.
- Effort: S to M, Risk: low. No sim change.
- Confidence: CONFIRMED that it happens. LIKELY for the size of the hitch, by my estimate 15 to 30 ms at 768 tiles.
- Evidence: `main.rs:5676-5680` calls `save_recording`, which calls `Replay::encode` (`gc_replay/src/lib.rs:1501`): it writes every map layer value by value and compresses it. The unpacked body is 2.06 MB at 448 tiles, so about 6 MB at 768. The map never changes during a match.
- Change: compress the map part once and keep it (two LZ4 blocks, a `FORMAT` bump that can share INFRA-2's), or pack on a worker.
- Verify: time `save_recording` in the profiler on a 768 map.

### INFRA-15 · Small tidying
- Kind: cleanup
- Payoff: small
- Effort: S, Risk: low. No sim change.
- Confidence: CONFIRMED
- Evidence and change:
  - `scripts/__pycache__/match-shots.cpython-313.pyc` and `smoke-run.cpython-313.pyc` are tracked. Remove them and add `__pycache__/` to `.gitignore`.
  - `sha2` has no row in `docs/dependencies.md`, which its own rule asks for. docs/11 stops at protocol 60 (it is 64).
  - The repository is 419 MB on GitHub, and each art bake adds whole packs. INFRA-3 could move the packs to release assets later. Do not rewrite history for it.
  - `cpal` 0.16 brings a second copy of the `windows` crate (0.54 beside 0.62). Try the next `cpal` when it is due anyway.
  - Dead constants: `SHALLOWS_DEPTH` and `EXTRA_ROCKS` (gone, December 2026); `Raster` water's `fords` is kept under `allow(dead_code)` for the tests' reports.

---

## What snapshots would take (a question asked)

Do INFRA-2 first; it gives saves and host recovery without them. Snapshots are worth building only for repairing a desync
in place, or for an instant rejoin. docs/11 parks them (issue #59) until desyncs show up in real play.

- **State to save**: everything `World::system_hashes` covers, 15 systems with 52 `hash_into` functions in `gc_sim`.
  Only the regiment pool can be written and read back today (`regiment_fields!`, `gc_sim/src/state.rs`).
  Each other system needs the same treatment: list its fields once and use that for hash, write and read.
- **Not saved**: scratch lists, events, minds. The static map comes from the choice and seed.
- **Check**: load, then compare `system_hashes` with the writer's. A test should do this for every golden halfway through.
- **On the wire**: a message holds 1,100 bytes, so 0.3 to 1 MB needs a chunked, paced transfer beside the turn stream, then the turns since.
- **On disk**: `SIM_VERSION`, data hash and map key in front. Only the build that wrote it may read it.
- **Size of the job**: about 1 to 2 weeks of careful work, and every new system must keep to it.

## Checked and fine

- **Lost packets** cost nothing if the next packet arrives: every packet repeats what is not acknowledged.
- **Hostile packets**: decoding refuses out-of-range lists and whole packets on any error. Replayed packets fail the nonce check. Strangers are limited to 8, before any key work. Wrong passwords are limited to 5 a minute for each address.
- **Hostile lobby edits**: `apply_edit` (`gc_ui/src/lobby.rs:1194`) wraps team, colour and AI level, cuts the army, and lets a joiner change only their own slot.
- **Hostile orders**: the host sets the player number and drops sandbox orders. Handlers look up every index with a check, positions are clamped to the map, arithmetic wraps, drawn walls are at most 32 tiles.
- **Order floods**: 640 waiting orders for each player, 900 bytes of orders a turn.
- **Version gates**: builds with another protocol, rules, data or map hash are refused with a message.
- **Two encodings on purpose**: the reason in docs/11 is sound; INFRA-10 keeps it.
- **Ultra packs embedded again in `gc_render`** (`ground_ultra.rs:341`, `scenery_ultra.rs:127`): tests only, not in the game.
- **`include_bytes!` and RAM**: the art is not copied to the heap. Taking it out will not lower the memory reading by itself.
- **Atomic saves without fsync** in the frame loop: on purpose, and explained in `fsutil.rs`.
- **Tools**: every tool and script is used by CI, the build or the docs.
- **`deny.toml` ignoring RUSTSEC-2026-0620**: the affected code (AVX-512) is not compiled. The exception ends 2027-01-31.
- **Map generation in the lobby**: a worker makes the map ahead, so most matches do not wait for it.
- **Duplicate crates** in `Cargo.lock` come from `winit` 0.30 and `cpal` 0.16, not from choices made here.
