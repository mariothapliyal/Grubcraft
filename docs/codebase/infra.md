# Map: infrastructure (net, match, replay, map, platform, assets, tools, CI)

For a developer new to this area. Main at 4827c14, 2026-12-21. Paths are from the repository root.
Design docs: `docs/11-networking.md`, `docs/07-world-and-maps.md`, `docs/27-living-land.md`,
`docs/41-finish-living-land.md`, `docs/12-performance.md`, `docs/dependencies.md`,
`docs/release-checklist.md`, `replays/README.md`.

## The crates in one table

| Crate | Lines | Job | Depends on |
|---|---|---|---|
| `gc_net` | 9,930 | LAN play: discovery, lobby, encryption, turns, desync detection, rejoin | `gc_sim`, `gc_ui` (lobby types), `gc_fixed` |
| `gc_match` | 3,829 | A match with no window: set out armies, judge, cover dropped players, restage, chronicle | `gc_ai`, `gc_data`, `gc_map`, `gc_replay`, `gc_sim`, `gc_ui` |
| `gc_replay` | 6,166 | The `.gcr` file, recording, headless playback, golden checks, a command line tool | `gc_sim`, `gc_platform`, `lz4_flex` |
| `gc_map` | 16,205 | Every map: shipped RON, recipes, Classic Wilds, grown "Living Land", Siege stories | `gc_sim`, `gc_fixed` |
| `gc_platform` | 1,823 | Log file, crash reports, memory numbers, tagged allocator, clipboard, atomic files, the updater | small OS crates, `sha2` |
| `gc_assets` | 3,339 | The GRUBPAK container and typed tables read in place | `bytemuck`, `xxhash-rust` |
| `gc_art` | 160 | The art and sound built into the executable, put there by the assembler | nothing (its build script: `gc_assets`) |
| `tools/*` | 18,900 | Art, data and sound bakers, map checker, benchmark | the crates above |

## gc_net

### Modules
- `lan.rs` (the big one): `Lan`, the only type the game uses. `Role` is `Idle`, `Host(Host)` or
  `Client(Client)`. `Host` owns `peers: Vec<Peer>` and, in a match, a `HostGame` with `history` (every
  closed turn), `inbox`, `delay`, `waiting_for`, `ips`. `Client` owns one `Link` and a `ClientGame`
  with the jitter buffer `ready`.
- `link.rs`: `Link`, an ordered reliable message stream over UDP. Everything not yet acknowledged is
  sent again in each packet, so a lost packet costs nothing extra if the next one arrives in time.
- `crypt.rs`: X25519 key exchange, then ChaCha20-Poly1305 on every packet, a counter nonce with replay refusal.
- `joincode.rs`: the short code that carries the host's address and part of its public key.
- `proto.rs`: `PROTOCOL`, `Msg` (encode and decode), packet kinds, the lobby packet.
- `wire.rs`: `Writer`/`Reader` (varints, handles, fixed point) and `write_command`/`read_command`.
- `kit.rs`: chat, pings, surrender votes, player pauses.
- `net.rs`: the `Net` and `Socket` traits. `Udp` is real; `MemoryNet` is a simulated network with its own clock
  and seeded latency, loss, duplication and reordering. All `Lan` tests use it.

### Constants worth knowing
`TURN` 50 ms (one simulation tick), `INPUT_DELAY` 2 turns (1 to 8, adjusted by the host every 20 turns),
`HASH_EVERY` 10 turns, `HASHES_KEPT` 256, `PLAYER_TIMEOUT` 3 s, `HOST_TIMEOUT` 5 s, `RECONNECT_WAIT` 90 s,
`LOAD_TIMEOUT` 60 s, `MAX_PACKET` 1,200 bytes, `MAX_MESSAGE` 1,100 bytes, `MAX_WAITING` 8 strangers,
`MAX_GUESSES` 5 wrong passwords a minute for each address.

### What happens each frame in a network match
1. `Running::frame` (gc_game) calls `online_turns`, which calls `Lan::pump`: read every waiting packet,
   check silence, send what is due.
2. `Lan::submit` queues this machine's orders: into the host's `inbox`, or into the joiner's `outbox`.
3. `Lan::next_turn` hands out a turn once it has come due. On the host, `run_clock` (called by every pump)
   paces from `go_at` on the wall clock and `close_turn` freezes each turn's orders into `history` and sends a `Msg::Bundle` to
   every link. On a joiner, `client_turn` plays from its buffer and keeps one spare turn.
4. The game plays that turn's commands (`online_turn` in gc_game `turns.rs`): on the match's own thread when it
   has one, which plays the tick and takes it to the front a little later, otherwise in the frame with `step`.
   Every 10 ticks the game calls `record_hash`; the host compares hashes in `compare_hashes` and sends
   `Msg::Desync` when a player's world differs.
5. The host's computer players think on the match's thread, and their orders go through `submit` like a person's.

The game holds its `Lan` by `gc_net::Shared`, whose thread also calls `Lan::pump` every 4 ms during a match,
so turns close and packets are answered when no frame is drawn. Up to `MAX_HOST_LAG` (20) turns come due
ahead of the host's own game, or `SLOW_HOST_LAG` (8) once it has been behind for `HITCH_LONGEST` (2 s).

### Dropping, covering and rejoining
- A silent joiner is `lost`; with **Wait** the host holds the match up to 90 s, then `peer_gone`.
- `Lan::uncommanded` lists the places nobody commands. `gc_match::cover::Cover` seats a mind in each and
  removes it once the player is back and caught up.
- A restarted game rejoins through `Lan::rejoin`: same name and same IP address as before. It gets
  `Msg::Start` and the whole `history`, then simulates as fast as `CATCH_UP_BUDGET` (25 ms of each frame) allows.

### Rules that must hold
- Every machine applies the same commands in the same order at the same tick. Only the host closes turns.
- The host overwrites the player number of every order and drops anything that is not
  `Command::is_player_order` (spawning, tuning and removing are for the host and the sandbox).
- A message over `MAX_MESSAGE` must never reach `Link::send`. Release builds do not check it, and the stream is
  in order, so one that cannot fit a packet blocks everything behind it.
- Any change to what travels bumps `PROTOCOL` (75 now). `Msg` tags 0 to 23 and command tags 0 to 73 are used.
- Decoders return `None` for anything malformed and never panic (`garbage_never_panics` in `proto.rs` and `wire.rs`).

## gc_match

- `battle.rs`: `set_out` raises and places a Field Battle army from the lobby, `Battle` judges who holds the
  field, `quick_battle` makes the `--battle` start, `sky_of` turns lobby settings into the weather.
- `play.rs`: `Match`, a battle driven headless. Tests, ladders and tools use it instead of wiring their own.
- `cover.rs`: which dropped players the host's computer plays.
- `restage.rs`: `fullest` and `copy_battle` build "Restage this battle" from a Conquest match's recording. Playing
  a recording to a tick is `gc_replay::Replay::verify_on` (from any world, checking the hashes) or `rebuild.rs`.
- `twin.rs`: the match on a core of its own. Two identical worlds a tick apart: the frame reads the front one, a
  thread plays the next tick on the other and runs the computer players, and the two change places. `Seats` hands
  the computer players over, with the orders they have given and nobody has played. The game's match thread is
  `gc_game/src/match_thread.rs`.
- `rebuild.rs`: a recording played on to a tick on a thread, with its progress, for a replay wound on
  (`gc_game/src/past.rs`). Continue plays its recording on the making thread instead (`making.rs`).
- `chronicle.rs`: watches the world after each tick for the post-game screen. Never changes it.
- `terrain_view.rs`: float views of a map for deployment, AI terrain and grass colour.
- `battle_tables.rs`, `frontage_tests.rs`, `online_tests.rs`: long tables (ignored by default) and whole online
  matches over `MemoryNet`.

## gc_replay

- `Replay` holds everything needed to play a match with no other data: seed, unit table, map layers (route
  costs, heights, cover, growth, footing, flow, water levels), the Conquest and Siege setup, each tick's
  commands, a state hash every second (every 10 ticks online).
- `Recorder` wraps `World::tick`, or takes note of a tick played elsewhere (`keeping`, `Keeping::look`, `note`).
  `Recorder::resume` goes on with a saved recording. The game saves the recording once a minute of game time, when the battle is
  decided and on leaving (`gc_game/src/replays.rs`). The newest 50 are kept.
- `saver.rs`: the same saves on a thread that is only told what is new. The game's `Recording` (`gc_game/src/match_setup.rs`) uses it; `replays::prune` clears the folder's half-written leftovers over three hours old.
- `Header::resume` (format 76): bytes only the game reads, for "Continue": the match's start (who sat where, the lobby's start and roll, `gc_net::write_start`) and the player's desk (camera, control groups) at the last save (`gc_game/src/unfinished.rs`).
- File: magic `GCRP`, `FORMAT` (76 now), an info block the replay list reads alone, then one LZ4 block.
- `codec.rs` is the file's own command encoding. It has the same fields in the same order as `gc_net::wire`
  but its own tag numbers. Formats 2 to 76 all still load, so tags are only ever added.
- `crates/gc_replay/src/main.rs` is the command line: `info`, `verify`, `bless`, `pin`, `compare`.
- Desync reports are the same file, with each system's own hash for the last 256 checkpoints.
  `gc_replay compare A B` names the first tick and system that differ.
- Playback speed, measured here: ten minutes of a small Conquest match in 1.45 s. A 20 minute match of six
  Warlords, thinking included, runs in about 16 s.

### Goldens
`replays/*.gcr` (32 files) must play back to the same hashes on every machine. `tests/goldens.rs` checks them
(each played by a chain of copies of its world, so a copied world is checked too),
checks that together they use every kind of command, and pins them to `SIM_VERSION`. An intended rules change
runs `scripts/rules-bump.py`, which merges main, takes the next numbers, blesses, pins and tests.
Never bless to hide a Mac and Windows difference.

## gc_map

### The kinds of map
- **Shipped**: `data/maps/*.ron` and `data/maps/siege/*.ron`, read by `def.rs` into a `MapDef`.
- **Recipes**: `recipe.rs`/`battle.rs` (Pass, Ford, Hill, Open for Field Battles) and `conquest.rs` (Teeth, Bowl, Fen).
- **Classic Wilds**: `wilds.rs` and `stamp.rs`, shapes stamped on noise.
- **Grown land** (`grown/`), the default: see below.
- `FieldMap` (choice, tiles, seed, ring) names a Field Battle map; `FIELD_MAPS` is the lobby's list.
  `grown::describe_conquest_preset` makes Conquest land.
- `Map` (`map.rs`) is the finished land: heights (4 samples a tile), cover, thicket, habitats, levels, placed things.
  `sim_nav_costs` gives the simulation its route grid (2 cells a tile); `view.rs` holds the only float code.

### How grown land is made (`grown/mod.rs::grow_uncached`)
1. `shape.rs`: the map's own character (`Nature`), then broad land, hills and mountain country from warped noise; strata benches; crags.
2. `erode.rs`: droplets (70,000 for each 512x512 tiles), then thermal settling.
3. `starts.rs`: starts at the fixed plateaus (Mirrored) or placed near them by search (Measured).
4. `water.rs`: drainage, rivers, lakes, fords, waterfalls. `course.rs` makes a river's line wander. `levels.rs` settles each body's own level.
5. `biome.rs`: five biomes split into habitats, then trees, tall grass and thicket.
6. `ways.rs`: ramps into cut-off pockets, passes where the walk is too long. Up to 8 rounds, settled together with the starts' walks.
7. `refine_starts` (Measured only): move starts until the real walks agree, cut the ways again.
8. `room.rs`: the same building room round each start. `trails.rs` wears paths.

`lay` then places sites, and in Conquest the shares (`conquest::SHARE`, 15 pieces round each north start,
turned for the south) by walking distance. `grow` keeps the last two rasters. `Dials` are the steering numbers:
three sets by `Wildness`, two more by `Preset` (Hollow Lung, Marrowfen), each moved by the seed (`Dials::varied`).

### Rules that must hold
- Whole numbers only outside `view.rs`. A lint and `crates/gc_sim/tests/no_floats.rs` check it.
- The same choice, size and seed must make the same land on every machine. Fingerprints are pinned in the tests of
  `gc_map/src/lib.rs`. A change that alters land bumps `MAP_MAKER` (2 now) and `PROTOCOL`, never `SIM_VERSION`.
- Replays store the map itself, so goldens survive any change here.
- `stamp.rs::roll` and `field.rs::fbm_laid` are the only threaded steps. Threads are safe where each row or start is worked out alone.
- `tools/gc_mapcheck` is the judge of a good map: joined starts, equal walks, counter-routes, room to build, formation width.

### Where the game makes a map
`gc_game/src/map_preview.rs` makes the lobby's map on a worker ahead of time, `LAST_MAP`/`make_map` keep it, and
`battle_map_hash` proves all machines agree. The rest is made by `making::make` (gc_game `making.rs`) on a thread of its
own while the loading screen is up: the land's pictures, route costs, scenery, `World::new`, the AI's terrain, the
recorder. `Running::install` puts it on screen between two frames.

## gc_platform

- `diag.rs`: rotating log, crash report with backtrace (the panic hook runs before the abort).
- `memory.rs`: the footprint the OS reports. `tagged_alloc.rs`: every allocation is charged to a `Tag`; wrap work in
  `scope`, and use `thread.rs` to spawn workers or their memory is charged to `other`.
- `awake.rs`: a Mac slows a game that is not seen; an online match holds an `Awake` so that it doesn't.
- `fsutil.rs`: `write_atomic` (rename, no fsync, safe in the frame loop) and `write_durable` (fsync, settings only).
- `update.rs`: checks, downloads, verifies and installs a build. `gc_game/src/updater.rs` drives it from the menu on a worker.

### The updater, step by step
1. Fetch `build.txt` from the GitHub release `latest` with the system `curl` (HTTPS only, stall limits).
2. If its commit differs and is newer, offer it. Download the platform's zip, check size and SHA-256 from `build.txt`.
3. Unpack beside the game, swap by renaming, put the old one back on failure, start the new game.
4. The next start removes the leftovers.
Trust rests on GitHub over HTTPS and the owner's account. The checksum comes from the same place as the zip, so it
catches damage, not a forged release. CI tests the swap with `--apply-update` on both systems.

## gc_assets and the packs

- `lib.rs`: `Pack::parse` checks a header and a sorted table of contents. Assets are found by a hash of their path.
- `table.rs`: `read_table` casts bytes to a slice of plain records with a schema number. Nothing is copied.
- `model.rs`, `material.rs` (map sizes, seasons, glass: [52](../52-model-deliveries.md)), `anim.rs`, `scenery.rs`, `detail.rs`, `ground.rs`: typed views over packs. `manifest.rs` reads the art lists.
- Everything borrows for a lifetime `'a`. Only the loaders in `gc_game` (`models.rs`, `scenery.rs`, `data.rs`,
  `sounds.rs`) and a few PNGs in `gc_render` say `'static`.
- `gc_art` embeds the art. Its functions (`models()`, `scenery()`, `sounds()` ...) give each file's bytes, aligned
  to 16. The assembler puts the files in the executable (`.incbin`), so the compiler never sees them: with
  `include_bytes!` a release build of the game took 10.5 GB of memory and 7 minutes, and now takes 2 GB and 4.

| Pack | MB | Made by |
|---|---|---|
| `assets/models.pak` | 88.8 | `gc_artbake` |
| `assets/buildings/*.pak` (12) | 231.2 | `gc_artbake` |
| `assets/terrain-ultra.pak` | 36.4 | `gc_artbake` |
| `assets/scenery-ultra.pak` | 19.6 | `gc_artbake` |
| `assets/detail-ultra.pak`, `detail.pak` | 14.1, 2.6 | `gc_artbake` |
| `assets/scenery.pak` | 1.2 | `gc_scenebake` |
| `assets/audio/sounds.gcsnd` | 3.3 | `gc_sfx` |
| `assets/portraits.png` (with `.txt`, the name of each cell) | 1.8 | `gc_artbake --portraits` |

Packs are committed, uncompressed, and must match a fresh bake (the CI job "Packs"). `gc_game/build.rs` bakes
`data/` into `grubcraft.pak`, and `gc_art/build.rs` joins the model packs into one 320 MB `models.pak`, only when one
of them has changed.

`gc_artbake` tries far meshes for every skinned model's levels 2 and 3 (`coarse.rs`), two ways: parts (each
part its own small shape, long thin parts as prisms) and welded (level 1's mesh with edges split where its
colour changes, welded by position and bones, simplified with colour and team share as attributes). Each way
has its own ladder of budgets, tried smallest first. Both ways make a long thin part (a pole, a bow, a blade)
as a prism at least 0.7 pixel wide where the figure is 25 (level 2) or 12 (level 3) pixels tall, and at
level 2 it keeps its own colour through the gains below. It draws each
mesh and level 1 with its own rasteriser, 8 ways round from 50 degrees above, at 40 and 18 pixels tall, gains
the vertex colours until the mean colour of the two pictures agrees (`match_picture`), and takes the first
whose colour and outline (compared after a half pixel blur, and not on or beside things under two pixels
thick) stay within `LIMITS`, or within a tenth over what today's textured level scores; a level no mesh passes
stays textured, as do the models `TEXTURED` names. The rasteriser's shading is its own, not the game's
shaders (no normal maps). Models are baked on every core and put together in the file's order.
`GC_FAR_SHEETS=DIR` writes the compared pictures. `SPLIT` and `WELD_ONLY` name the models made by hand-set rules.
The pictures are of the rest pose: nothing here judges a far mesh in motion. Buildings are not cut. `gc_artbake --table --out PACK` prints
every model's triangles and vertices by level.

The portraits are drawn on the processor from the model packs and the rosters' names (`cargo run -p gc_artbake
--release -- --portraits`, under 10 seconds). `--check` takes about a second and draws nothing: it compares
`portraits.manifest` with the packs, the names, the baker's source and the picture, so bake again after changing
any of them. One machine bakes the same bytes every time; another's maths library may round a pixel differently,
which is why the check never draws.

## Tools

| Tool | Use |
|---|---|
| `gc_artbake` | Model sources and recipes to model, detail and Ultra packs; the packs to the interface's portraits |
| `gc_scenebake` | Trees, rocks, grass to `scenery.pak` |
| `gc_sfx` | Synthesises and mixes sounds and music into `sounds.gcsnd` |
| `gc_bake` | `data/*.ron` to the data pack; a library that `gc_game/build.rs` calls |
| `gc_bench` | Simulation budgets (`--scenario`), allocation count, final hashes, callgrind baseline in `baseline.json` |
| `gc_mapcheck` | Checks a map file, makes one (`gen`), sweeps every kind in its tests |
| `ground_textures` (Python) | Makes the source pictures for the Ultra ground |

All are used by CI, docs or the build. None is dead.

## Scripts and CI

- `scripts/pre-pr-check.sh`: all the Linux checks a PR gets. `--quick` tests only changed crates.
- `scripts/bench-gate.py`: instruction counts against `baseline.json`, 5% allowed. `bench-retry.sh`: wall-clock budgets, best of three.
- `scripts/rules-bump.py`: take the next `SIM_VERSION`, `FORMAT` or `PROTOCOL`. It edits those lines by exact pattern.
- `scripts/bundle-macos.sh`, `bundle-windows.ps1`: the zips. `smoke-run.py`: runs the real game and reads its memory report.

| Workflow | When | What |
|---|---|---|
| `ci.yml` | PR, and called by the next | lint, tests on three systems, goldens, benchmarks, map check, stress, app builds, smoke runs |
| `latest.yml` | push to main | the whole of `ci.yml`, then replaces the `latest` release |
| `release.yml` | `v*` tag | the same on a versioned release |
| `batch.yml` | every six hours if main moved | balance runs, full map sweeps, real-match screenshots |
| `balance-gate.yml` | PRs touching `scripts/balance-paths` | the balance tournament |
| `deps.yml` | dependency changes, weekly | `cargo deny` |

`latest.yml` publishes only when every CI job passes, so one flaky check stops a release.

## Making common changes

- **A new command**: `gc_sim` `Command`, `is_player_order` if players may give it, `gc_net/src/wire.rs` (write, read, test,
  `PROTOCOL`), `gc_replay/src/codec.rs` (write, read, `FORMAT` and its list), a golden that uses it, then `rules-bump.py --take`.
- **A new network message**: `Msg` in `proto.rs` with the next tag, both directions, a `round_trip` test, `PROTOCOL`. Keep it under `MAX_MESSAGE`.
- **A new map kind**: append to `FIELD_MAPS` or `CONQUEST_MAPS` (replays store the index), never insert.
- **A land change**: bump `MAP_MAKER` and `PROTOCOL`, re-pin the fingerprints, run `gc_mapcheck` tests with `SWEEP=1`.
- **New art**: re-bake, commit the pack, run the Packs check. Each re-bake adds the whole pack to git history.
- **A new dependency**: a row in `docs/dependencies.md`, and `cargo deny` must pass.

## Gotchas that cost time

- `gc_game/build.rs` watches `.git/HEAD` and `.git/refs/heads`, so each commit or branch switch rebuilds `gc_game`.
- `cargo test --release -p gc_game` links a 410 MB test program.
- `World::tick` must not allocate; anything called from it is under `no_alloc_in_tick.rs`.
- `HandOver`, `DeployZone` and other orders are accepted only at some times; a refused order is still recorded.
- A replay's map index points into the lobby's lists, so those lists are append only.
- A joiner's `Msg::Loaded` is accepted at any time in a match, not only while loading.
- `gh release` for `latest` is deleted and made again, so for a minute there is no release.

## Which tests guard what

| Tests | Guard |
|---|---|
| `gc_match/src/twin.rs` (`cargo test --release -p gc_match twin` in CI) | Two worlds of a twin agree, the goldens play through a twin, the computer players' thread ends and panics are passed on |
| `gc_match/src/rebuild.rs`, `gc_replay/src/saver.rs` | A rebuild is the world its recording gives; a save that fails is tried again, not for ever |
| `gc_net/tests/lan_match.rs` | Whole matches over a bad network, drops, rejoin, desync, passwords, forged packets |
| `gc_net/tests/order_lag.rs` | Order to action time under latency and jitter |
| `gc_net/tests/udp.rs` | Real sockets |
| `gc_match/src/online_tests.rs` | A lobby battle with cover and rejoin, worlds identical at the end |
| `gc_replay/tests/goldens.rs` | Rules unchanged, every command covered, version bumps |
| `gc_map/src/lib.rs`, `gc_map/tests/*` | Pinned maps, joined starts, fords, slopes, rivers |
| `tools/gc_mapcheck/tests/*` | Fairness and room on every kind of map (a quarter on a PR, all in the batch) |
| `gc_bench` in CI | Tick budgets, no allocations, heap, identical hashes on three systems |
| `gc_sim/tests/no_floats.rs`, `determinism.rs` | No floats, same hashes |
| `gc_platform/src/update.rs` tests and `--apply-update` | Verify, swap, roll back |
