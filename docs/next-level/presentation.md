# Findings: presentation (soldiers, scenery, buildings, effects, sound)

Line numbers in `crates/gc_game/src/main.rs` in this file are from before that file was split. `docs/codebase/game-app.md` lists where each part went.

Read at main 4827c14, 2026-12-21. Reading only: nothing was built, run or timed. Numbers marked "estimate" are mine and need a measurement.
Nothing here changes how a battle plays out: puppets, effects and sound are never hashed, recorded or sent. No finding needs a SIM_VERSION bump or a replay re-bless.

## Top 5

1. **PRESENTATION-1** The GPU skinning budget holds only about 1,500 to 2,600 bodies at far detail, dead and living and buildings together. Past that, the nearest men lose detail first, and buildings are the first things cut. Share poses between far men, the dead and still models.
2. **PRESENTATION-2** Soldiers snap from move to move, though the engine already has blended, masked pose layers that no battle uses. Turning them on is the biggest visual gain for the least GPU cost.
3. **PRESENTATION-3** Shield wall, brace and charge have no look of their own, and archers play their shot after the arrows have gone. The poses needed are already baked.
4. **PRESENTATION-4** Every man on the map is updated in full, on one thread, every frame, on screen or not. Skip the unseen, cache the constants, then spread over cores.
5. **PRESENTATION-5** Four engaged regiments sound as loud as a hundred. Fix the loudness curve and add march, hoof, crowd and low-end layers.

Urgent, for fairness in multiplayer: **PRESENTATION-6**. The fog of war does not hide bodies, arrows in flight, stuck arrows, crows, dropped standards or fighting sounds.

Answers to the questions in the task: CPU per frame is in 4, 10, 11, 12 and 13; instance size and upload in 13; what limits the look in 1, 2, 3, 7, 8 and 9; sound in 5.

---

### PRESENTATION-1 · The skinning budget runs out in the battles the game is about

- **Kind:** performance (and quality: it removes things from the picture)
- **Payoff:** huge. Big battles keep every man, corpse and building, near men keep their detail, and the pose and skin passes shrink several times over.
- **Effort:** L for shared poses; S for the ordering fix. **Risk:** medium (shader and buffer layout); low for the ordering. **Sim behaviour:** no.
- **Confidence:** CONFIRMED for the budget, the order and the vertex counts. LIKELY for how often a real battle passes it: read `rs.dropped` and `r.lod != r.asked` during the grand battle to confirm.
- **Evidence:**
  - `gc_render/src/soldiers.rs:30` `SKIN_VERTICES` = 4,194,304. Each soldier instance is skinned to its own world-space vertices.
  - Vertex counts read from `assets/models.pak`, 55 unit models, mean at LOD 0/1/2/3: 8,099 / 5,471 / 2,851 / 2,076 (LOD3 median 1,628, range 857 to 5,794). Bodies the budget holds at those means: 518 / 767 / 1,471 / 2,020 (about 2,576 at the LOD3 median).
  - At 1080p a man is about 25 px tall at the default camera distance 110, which is LOD2. He reaches LOD3 (under 16 px) at about 175, where Commander View takes over (`main.rs:425`). So the normal view uses LOD2 almost everywhere.
  - Arithmetic: 1,200 men at LOD2 and 1,000 dead at LOD3 come to about 5.5 M vertices at the means, 4.6 M with the lighter median models. Both are over. 2,000 living and 1,500 dead come to about 8.8 M at the means, and 7.3 M even with everything at LOD3.
  - docs/12 describes the 6,052-soldier grand battle as having up to about 2,000 men in melee at once, with half the field falling in the first minute.
  - `soldiers.rs:1062-1073`: over budget, runs step down LOD0 to 1 first, then 1 to 2, then 2 to 3. The nearest men lose detail before the farthest.
  - `soldiers.rs:1077-1090`: still over, instances are cut from the last run backwards. Buckets are in model order and `build.rs` `join_models` (l.70-82) puts `models.pak` first and `buildings/*.pak` after, so buildings and walls vanish before any soldier.
  - The dev overlay already has the line "N NOT DRAWN: over capacity" (`main.rs:10196`).
- **Change:**
  1. **Quick (S).** Give each `Batch` a class: living, dead, still. When over budget: coarsen dead runs first, then the farthest living, LOD0/1 last. When cutting: dead first, then living from the coarsest run, still models never.
  2. **Shared poses (L).** `origins[]` already tells the vertex shader where an instance's skinned vertices start, so many instances can point at one posed mesh. For bodies asked at LOD2 or 3, for settled dead and for models with one bone (buildings, walls, bridges), pose in model space once per key (model, LOD, frame rows, blend rounded to 1/4). Set a flag bit so `vs_soldier` and the shadow pass apply position, facing, scale and lift. Shared bodies skip the per-man foot fit.
  3. Expected posed meshes: walk loops about 24 a model, idle about 12, one per fight move and progress step; the settled dead at most about 40 end poses a model; buildings one each. That is a few hundred meshes for a whole field, not thousands of bodies.
  4. Keep unique skinning for LOD0/1, matched duels, falling men and pose layers.
  5. Later: re-bake LOD3 toward 600 to 900 vertices with pike shafts protected. The owner held back a LOD shift because it thinned pikes, so show him Retina screenshots first.
- **Verify:** unit test on `prepare` with an over-budget list (order of coarsening and cutting). In `field-8000pt-2v2` with the camera on the melee: `dropped` stays 0, asked and drawn LOD match, GPU pose and skin time falls. Same-seed screenshots before and after at distance 60, 110 and 160.

### PRESENTATION-2 · Moves snap; the blending the engine has is not used in battle

- **Kind:** quality
- **Payoff:** huge. Men flow between idle, walk, run, swing, block and stagger, and can strike or shout while walking. This is what most separates the current look from Total War.
- **Effort:** M. **Risk:** low to medium. **Sim behaviour:** no.
- **Confidence:** CONFIRMED
- **Evidence:**
  - `SoldierInstance.layers` holds 3 pose layers (24 of its 64 bytes). The shader evaluates them with bone masks (`world.wgsl:3749-3764` fitted, `3684` unfitted).
  - The only user is the model viewer: `showroom.rs:146` plays Walk with an attack on `Mask::Upper`. The battle push (`main.rs`, `SoldierInstance` in the `update_on` closure around l.6345) ends in `..Default::default()`, as do all other pushes, so every layer is zero.
  - `soldier_action` (`main.rs:1911-1930`) returns one whole-body action. A change of action swaps the clip within one frame.
  - docs/28 asks for layering, additive flinches and inertialised transitions.
- **Change:**
  1. In `Puppets`, per slot, keep the last pose (rows and blend), the current move key and the time it changed. About 20 bytes a man; no allocation.
  2. On a change of key: base is the new move, layer 0 is the old pose held still, weight 1 to 0 over 0.15 s (0.08 s into a stagger or knock-down). Skip it at LOD3.
  3. A man who is moving while swinging, shooting or shouting: base walk or run, action as a layer on `Mask::Upper`.
  4. Matched kills keep exact timing: blend in over 0.08 s before the first contact frame, never across it.
  - Cost: one extra pose fetch per joint only while a layer has weight. `cs_skin`, usually the larger pass, is unchanged.
- **Verify:** a puppets test that a change of move gives a decaying layer and that no joint jumps more than a set angle in one frame. Film strips at 60 fps for walk to swing and swing to stagger, before and after. GPU pose time in the grand battle.

### PRESENTATION-3 · Shield wall, brace, charge and volleys are not shown on the men

- **Kind:** quality
- **Payoff:** big. The player can see what a regiment is doing without selecting it: shields up, pikes down, a charge coming in, a volley being drawn and loosed.
- **Effort:** M. **Risk:** low. **Sim behaviour:** no. An optional read-only `reload` field in `RegimentView` stays out of the hash.
- **Confidence:** CONFIRMED
- **Evidence:**
  - `Block` (`main.rs`, built around l.5905-5925) carries no formation, braced or charging field, and `soldier_action` tests only routing, shouting, striking, speed and shooting. A shield wall stands in Idle and marches in the plain walk. A charge is the ordinary run.
  - `Move::Guard` is the idle clip (`models.rs:636`). 11 Block clips are baked and held at `BLOCK_DEPTH` 0.25 (`models.rs:136, 664`), but only when a duel partner's blow is parried.
  - `mark_shooting` (`main.rs:7573`) marks a regiment for `SHOOTING_TICKS` = 24 ticks (l.440, 1.2 s) after the volley launches. The Shoot clip then loops at `time * look.rate + phase * 4.0`, a random point of the clip. `Bow_Shoot` is 23 frames at 12 fps, 1.92 s, so each man shows about 60% of it from a random start, after the arrows have left, then snaps to Idle.
- **Change:**
  1. Add `stance: Guarded | Braced | Charging | None` to `Block`, from the regiment's formation, braced and charge state.
  2. Shield wall and brace: a Block pose at `BLOCK_DEPTH` on `Mask::Upper` over idle or walk, easing in over 0.25 s with a small delay per rank so it ripples back.
  3. Charge: the levelled first frames of the attack clip on `Mask::Upper` over the run, from the charge order until contact.
  4. Volleys: a small table of the release fraction for each of the roughly 15 Shoot clips. Remember the last launch tick per regiment and expose the reload time left. Play the clip once so its release frame falls on the launch, with ±0.15 s a man.
  - Needs layers from PRESENTATION-2 for 2 and 3. Item 4 can go first.
- **Verify:** tests on the pure "action from state" function. Screenshots of a pike regiment idle, braced and charging. A film strip showing bows releasing on the launch tick.

### PRESENTATION-4 · Puppets run in full, on one thread, for every man on the map

- **Kind:** performance
- **Payoff:** big. Frees several milliseconds a frame in big battles on the weakest machines, and lets the battle size grow.
- **Effort:** M for steps 1 to 3, M for threads, L for GPU. **Risk:** low, medium, high in that order. **Sim behaviour:** no.
- **Confidence:** CONFIRMED for the structure. LIKELY for the cost: I estimate 0.3 to 0.5 µs a man, so 3.5 to 6 ms at 12,000 against a 1.0 ms budget. Nobody has measured it (PRESENTATION-14).
- **Evidence:**
  - `update_on` (`puppets.rs:2172-2550`) takes `&mut self` and runs man by man. A man at rest costs about 7 calls of `unit_hash` on inputs that never change, two integer divisions for his place in the block, a spring step, a turn, and 5 sin/cos calls.
  - Each man's slot is tested with `firm` (`main.rs:5820-5830`): `standable` plus `clear_line`, a walk along the navigation grid from the block centre (2 cells a tile). It runs per man per frame, although slots only move when the block does.
  - Regiments hidden by fog run the full update with an empty closure (`main.rs`, `if !seen` around l.5976), and so does every regiment in Commander View (around l.6080), where no man is drawn at all.
  - Regiments off screen run the update, the closure and a 12-plane test per man (`view.place`). There is no test of the whole block first.
  - `pair()` (`puppets.rs:1676-1682`) visits all 1,536 regiment slots and refills 32 partner entries for each one not fighting: about 196 KB of writes a frame, even in peace.
- **Change:**
  1. **Do not simulate the unseen.** Tier B for a block that is fogged, outside the camera and shadow volume (grown by 3 tiles), or in Commander View: store its latest `Block`, keep the count of men falling right, skip the rest. When it returns, place men at their slots as `fresh` does, with velocity from the block. Bodies that fall while unseen use the slot position.
  2. **Cache per-slot constants.** Compute the hash values once in `fresh` and store them beside the slot.
  3. **One ground test a block.** `Nav::open_around(owner, centre, tiles)` (`gc_sim/src/nav.rs:1367`) says in one lookup whether nothing is blocked within `tiles` (16 at most). When it is true for the block's radius plus 1, skip both tests for every man. On open ground that removes up to 12,000 grid walks a frame. Blocks wider than that keep today's path.
  4. In `pair()`, clear partners only when a regiment stops fighting.
  5. **Threads.** A small long-lived pool (names and tags through `gc_platform::thread`), one task per few regiments, `chunks_mut(SLOTS)` over each array, last frame's positions read as a snapshot for duels. Each worker owns its instance lists and an event list (footsteps, torches, wall hits) that the main thread replays in regiment order. Keep 1 worker on 4-core machines while the sim shares the main thread.
  6. **GPU, last.** Upload the block, the per-slot constants and events, and do slot, spring and clip time in `cs_pose`. This is the backlog line at docs/12:219. After 1 to 5 it may not be needed.
- **Verify:** PRESENTATION-14's benchmark before and after each step. A test that a block leaving and re-entering view has the right count, no man outside the block and no corpse missing. A test that the parallel and serial paths give equal instance lists.

### PRESENTATION-5 · Large battles sound no bigger than small ones

- **Kind:** quality
- **Payoff:** big. Scale is felt through sound as much as through the picture, and it costs almost no frame time.
- **Effort:** S for the curve and fades, M to L for new layers. **Risk:** low. **Sim behaviour:** no.
- **Confidence:** CONFIRMED for the numbers. How it sounds is a listening matter: docs/09 says nobody has yet judged it on real speakers.
- **Evidence:**
  - Battle bed gain: `ROAR_FILL` 0.9 and `ROAR_MAX` 0.9 (`sounds.rs:56-57`, `mix_with` l.391). Worked out at zoom 110: 1 engaged regiment 0.59, 2 give 0.83, 4 or more sit at the 0.9 cap. The large clash layer is full at a nearness of 5 (`FIGHT_LARGE`, l.351, 517). Music is full at 4 engaged regiments (`FULL_BATTLE`, l.45, 988).
  - The battle bed is filtered noise with 12 drum hits and 40 pings (`tools/gc_sfx/src/synth.rs:230`). There is no marching, hoof, crowd or low-frequency layer. The charge contact is a synthesised drum roll. Each volley is one release sound.
  - The mixer has 32 voices, 8 of one sound, 8 hit sounds a frame. Beds are mono with a pan. There is no reverb, ducking or distance delay (`gc_audio/src/mixer.rs`).
  - A stolen voice is overwritten at once (`mixer.rs:364`, `play`), which clicks on a loud sound.
- **Change:**
  1. Loudness from a log curve over men engaged, from 1 to about 40 regiments, with the top 8 dB kept for the last two doublings. Same for the large clash layer and music.
  2. New bed layers, each driven by a number the game already has: marching feet per faction (men walking near the camera), hooves (cavalry speed and count), crowd roar (men engaged and routs, from the CC0 cries already in `assets-src/voices`), low rumble under 80 Hz (charge mass and total engaged).
  3. A line-crash one-shot at charge contact, scaled by the mass in `Event::Contact`.
  4. Volleys as 3 to 6 staggered releases by regiment size, plus a pass-over whoosh.
  5. Mixer: a second read head half a loop away for stereo width in beds; one shared small reverb with a send by distance; duck music and beds 3 to 5 dB under charge crashes, collapses and voices; a 5 ms fade when a voice is stolen; delay far one-shots by distance.
  - Bank and manifest are written together by `gc_sfx` (CI runs its `--check`). `SoundId` and `BEDS` are append only.
- **Verify:** mixer tests (no sample step above a limit on a steal, no clipping with all layers up). A test that bed gain still rises between 10 and 40 regiments. Render 20 s of the grand battle to a WAV before and after and have the owner listen.

### PRESENTATION-6 · The fog of war leaks bodies, arrows, crows and fighting sounds

- **Kind:** bug
- **Payoff:** big in Conquest. Today a player can find an army, or follow a fight between two other players, by looking and listening into the fog.
- **Effort:** M. **Risk:** low. **Sim behaviour:** no.
- **Confidence:** CONFIRMED by reading. A screenshot in the sandbox with fog on would close it.
- **Evidence:** the soldier and box shaders do not apply the veil (`fs_soldier`, `world.wgsl:3956`, has no `seen_at`). Only terrain, scenery, particles and contact patches do. The hiding has to be done on the CPU, and these paths have no sight test:
  - bodies: `push_corpses`, `main.rs:9207-9275`. The local named `seen` there means "on screen".
  - every volley in the air: `push_arrows`, `main.rs:10005`.
  - stuck arrows: `self.arrows.landed(...)` at `main.rs:9363` runs before the `world.sees` test at l.9365.
  - crows over the dead: `push_crows`, `main.rs:11519`. Dropped standards around l.10844 are veiled but drawn.
  - blow sounds: `show_blows`, `main.rs:9928`. Its comment says the fog hides the rest, which is true of particles and not of sounds.
  - volley landing sounds: the `Event::Landed` arm, `sounds.rs:1457-1475`, is gated by `heard`, not by sight.
  - Other sounds are already right: the battle roar, clashes, charges and regiment events use `shown(handle)` (`sounds.rs:949-975`). That shows the intent, and leaves only the blow and landing sounds to fix.
  - The intent is clear: `effects.rs`' header, docs/30:67 and docs/34 say effects never give away an army the fog hides, and ground stamps, lights and flashes are filtered (`main.rs:7094-7133`).
- **Change:**
  1. A `seen` bit on `Fallen`, stuck arrows, standards and crow flocks. It is set when `reveal_all || fog.sees_tile(tile)`, tested when the thing appears and then a quarter of the unseen ones each frame. Draw only if set. Once seen, remembered, as buildings are.
  2. Draw an arrow in flight only when the tile under it is in sight.
  3. Gate blow and landing sounds with `reveal_all || fog.sees_tile(tile)` at the place.
- **Verify:** a test that two hidden regiments fighting in the fog give no corpse, arrow, crow or sound to the viewer. A sandbox screenshot before and after. Field Battle without fog must look the same (`sees_tile` is true when there is no fog).

### PRESENTATION-7 · Feet slide: the walk cycle ignores how fast the man moves

- **Kind:** quality
- **Payoff:** medium. Marching armies look planted on the ground, which is what the eye rests on most of a match.
- **Effort:** M. **Risk:** low. **Sim behaviour:** no.
- **Confidence:** CONFIRMED
- **Evidence:** clip time is `time * look.rate + phase * 4.0` (`main.rs:6276`) with rate 0.93 to 1.07 (`models.rs:724`). Walk plays for any speed from 0.25 to 1.25 times the block's speed + 0.3. Walk clips are mostly 16 frames at 12 fps, 1.33 s a cycle. The commonest unit speed is 3.0 tiles/s, so a 1.6-tile man covers 4 tiles, about 2.5 body heights, per cycle. A natural walk is about 0.9. The feet account for about a third of the ground covered. Slowed or wading men keep the same cadence.
- **Change:** store a stride phase per slot and advance it by distance moved divided by stride length (walk 0.9 h, run 1.9 h, per-clip values in a table). Cross-fade walk to run by speed with a layer from PRESENTATION-2. Cap cadence at about 1.6 times the authored rate. At 3 tiles/s this means most units jog, so show the owner a clip before settling the thresholds.
- **Verify:** a test that phase advance times stride equals distance. A side-on film strip with a ground grid.

### PRESENTATION-8 · No banner or strength shown on a regiment that is not shaken or selected

- **Kind:** quality (a design doc item not built)
- **Payoff:** medium to big. At strategy height nothing in the world shows how strong a regiment is or which side is winning.
- **Effort:** M. **Risk:** low; clutter is a matter of taste. **Sim behaviour:** no.
- **Confidence:** CONFIRMED
- **Evidence:** docs/08:155 specifies a banner over every regiment with faction colour, unit icon, a small bar for the count and its morale. `banner_model` (`main.rs:12897`) returns `None` for steady regiments, so only shaken ones get one (l.6042, 10812). Order tabs show for the selection and chevrons for veterans (`gc_game/src/hud.rs:1035-1080`).
- **Change:** a small plate in the UI pass for each visible regiment: team colour, the 12 by 12 icon, a strength bar, a border tinted by morale. `banner_top` and `project_ahead` already place such things. Fade by zoom (absent up close, full at 90 and beyond), merge plates that overlap, and add an Off / Selected / All setting.
- **Verify:** screenshots at 60, 110 and 160 with 20 and 100 regiments. UI vertex count and CPU time within the UI budget.

### PRESENTATION-9 · No contact shadow under soldiers at the normal camera height

- **Kind:** quality
- **Payoff:** medium. Men stop looking pasted on the ground.
- **Effort:** S. **Risk:** low. **Sim behaviour:** no.
- **Confidence:** CONFIRMED for the cut-off. LIKELY for the look: needs a screenshot.
- **Evidence:** `CONTACT_MAX_LOD` = 1 (`soldiers.rs:118`, used at l.1257). At the default distance 110 every man is LOD2, so none has a patch. The comment and docs/30:50 say that farther off a patch is "a pixel". Its radius is 0.34 tile, so at 110 on a 1080p screen it is about 10 px wide.
- **Change:** set `CONTACT_MAX_LOD` to 2 and fade the strength to 0 toward the LOD3 boundary. 4 vertices a man. Decide by the asked LOD, as now.
- **Verify:** screenshot at 110 before and after. GPU time on the low tier.

### PRESENTATION-10 · The settled dead are posed, tested and copied again every frame

- **Kind:** performance
- **Payoff:** medium, and it grows through a match, when frames are already heaviest.
- **Effort:** M. **Risk:** low. **Sim behaviour:** no.
- **Confidence:** CONFIRMED. The only timing is docs' perf-log: 6,052 fallen 301 µs, 32,768 fallen 1.65 ms, taken 2026-10-16.
- **Evidence:** `push_corpses` (`main.rs:9207`) walks every body (up to 32,768, l.651). For each: two pose evaluations (`puppets.rs:2842-2849`), a ground height, the death clip, the frustum test, two hashes, the wear colour and a 64-byte push.
- **Change:** when a body has settled, write its finished instance to a list for its 16 by 16 tile chunk. Test the chunk, then copy the slice. Only LOD needs choosing, once a chunk. Keep the per-body path for those still falling or sinking. Feeds straight into the shared poses of PRESENTATION-1.
- **Verify:** the "corpses" profile zone. A test that the chunk path gives the same instances as today's.

### PRESENTATION-11 · Scenery is rebuilt, compared and re-uploaded every frame, even with a still camera

- **Kind:** performance
- **Payoff:** medium. Steady CPU and memory traffic on the low tier in every match, busy or quiet.
- **Effort:** M. **Risk:** low. **Sim behaviour:** no.
- **Confidence:** CONFIRMED for the work done. LIKELY for its size (not timed).
- **Evidence:** `gc_game/src/scenery.rs:967-1181` `frame` makes the visible list in two passes each frame. `gc_render/src/scenery.rs:322-376` `set_frame` writes the whole list (28 bytes each, up to 65,536, so 1.8 MB) and compares all still shadow casters byte by byte with last frame's.
- **Change:** keep a key of (view matrix, land version, detail tier). Same key, keep the buffers. Put per-frame extras (banners, moving props) in their own small buffer. Next step: one fixed GPU buffer per chunk, drawn by visible chunk, so moving the camera uploads nothing.
- **Verify:** a counter of bytes uploaded a frame is near 0 with a still camera. Screenshots unchanged after felling a tree and after building.

### PRESENTATION-12 · Buildings are worked out from scratch about 15 times a frame

- **Kind:** performance and cleanup
- **Payoff:** medium in late Conquest, when 6 players have large walled towns.
- **Effort:** M. **Risk:** low. **Sim behaviour:** no.
- **Confidence:** CONFIRMED for the passes. LIKELY for the cost.
- **Evidence:** about 15 separate walks over `Structures::iter` a frame: wall lines, decks (twice), `note_building_looks` (l.11341), gate swings (l.11784), three in `push_building_models` (l.11773-12045), scenery footprints (10780), wood piles (10901), hearths (6730), towns (6815), siege (9977), town sites (12056), walker homes (12086). `manned_slots` (`main.rs:5484-5489`) makes a new `WallSides` for every regiment standing on a wall, every frame, and `WallSides::new` (`buildings.rs:1920`) scans all structures. 20 garrisons on 600 structures is 12,000 visits plus their allocations.
- **Change:** one `StructureFrame` made once a frame (position, role, owner, look, height, seen), keyed by the tile fold the settle steps already use, with one shared `WallSides`. Still pieces keep a cached instance list per structure, rebuilt when its state changes. Moving parts (gate leaves, crews, walkers) stay per frame.
- **Verify:** a test that the cached list equals a fresh one after build, damage, upgrade and collapse. A profile zone around the building work.

### PRESENTATION-13 · Soldier instances are copied three times and carry 24 unused bytes

- **Kind:** performance
- **Payoff:** small on its own. Do it with 2 or 4.
- **Effort:** S to M. **Risk:** low. **Sim behaviour:** no.
- **Confidence:** CONFIRMED
- **Evidence:** the closure pushes 64 bytes to a bucket, `Art::finish` (`main.rs:1789`) copies all buckets to one list, `write_buffer` copies again. 12,000 men are 768 KB a copy; 24 of the 64 bytes are always zero in battle. Fresh `Vec`s are made each frame for threats, fights and towns (`main.rs` about l.6795-6825), walker homes, hamlets, wood piles, wall slots and the runs in `prepare`.
- **Change:** write each bucket straight into the staging buffer through `write_buffer_with`. If PRESENTATION-2 is not built, move `layers` to a side buffer used only by those that need it; if it is, leave them. Turn the per-frame `Vec`s into reused fields. Soldiers are not sorted, so there is no sort to save.
- **Verify:** an allocation count over 100 frames of a quiet and a busy scene.

### PRESENTATION-14 · Nothing measures or guards the presentation budget

- **Kind:** test/CI
- **Payoff:** medium. It turns every estimate above into a number and stops slow creep. Build it before 4, 10, 11 and 12.
- **Effort:** M. **Risk:** low. **Sim behaviour:** no.
- **Confidence:** CONFIRMED
- **Evidence:** docs/12:61 sets 1.0 ms for puppets and interpolation, and docs/12:134 names a benchmark for puppets; l.147 describes only its headless sim half. The profile zones are "frame", "render", "sim tick" and "corpses", so puppets, scenery, buildings and effects cannot be told apart in a capture.
- **Change:** add zones for pair, puppets, buildings, scenery, effects, ambient and sound. Add a headless run that plays `replays/field-8000pt-2v2.gcr`, calls the puppet, corpse, scenery and building code at 60 fps with a fixed camera, and reports p50 and p99 for each. It needs that code reachable without a window, so take it together with the split of `main.rs`. Gate in CI on instruction counts, as the sim does.
- **Verify:** the run gives the same instance counts twice in a row and appears in the CI budget table.

### PRESENTATION-15 · Docs and comments that no longer match

- **Kind:** docs
- **Payoff:** small. The first one hides PRESENTATION-1 from anyone who trusts it.
- **Effort:** S. **Risk:** low. **Sim behaviour:** no.
- **Confidence:** CONFIRMED
- **Evidence and change:**
  - docs/10 (about l.273 and l.337) says the 4 Mi vertex budget is reached only with thousands of men at LOD0/1, and that a far man has "a few hundred vertices". The packs hold a mean of 2,076 at LOD3.
  - docs/10 (about l.333) says an instance is 36 bytes. It is 64.
  - docs/10 and the comment at `main.rs:648` give a fallen man 24 bytes. It is 28.
  - docs/30:50 and `soldiers.rs:118` say a contact patch is a pixel past LOD1. It is about 10.
  - The comment on `show_blows` (`main.rs:9925`) says the fog hides the rest. It does not hide the sounds.
- **Verify:** read-through. Better, a test that prints pack vertex means and fails if docs' stated budget is passed.

---

## Suggested order

1. S items with quick gains: 6 (fog leak, M but first), 9, the ordering part of 1, the curve and fades of 5.
2. 14, so the rest is measured.
3. 2, then 3, then 7: they share the layer code.
4. 4 steps 1 to 4, 10, 11, 12.
5. 1 shared poses, then threads if the numbers still ask for them.
6. 5 new layers and 8 beside any of these.

## Checked and fine

- `faced_about` looks costly but runs only when a block turns about.
- `foes_near` compares every fighting regiment with every other. With tens of regiments in contact it is small.
- `terrain.on_deck` returns at once on maps with no decks.
- The heavy parts of `settle_wall_lines` and `settle_decks` are keyed by a fold of the tiles, and `set_footprints` detects changes. Only the walk over structures repeats.
- `Siege::look` is an array lookup by index.
- Siege chips, shots and falls are capped (384, 256, 192, 48).
- Ground stamps, lights, flashes, heat, hamlet ruins and wildlife scares are filtered by sight. Particles are hidden in the shader.
- Ambient life reaches about 75 tiles at most and stops in Commander View. Insects hold no state.
- The bone palette (1,048,576 matrices) is not the limiter. Vertices run out long before.
- `update_on` can read a partner's position from this frame or the last, depending on order. It is not visible. It does matter for threads: read a snapshot.
- The audio callback takes no locks and does not allocate.
- `look_of` and the glance at a falling man share hash salt 16. Harmless.
- Boxes are left unveiled on purpose, for remembered buildings and marks.
- Pikes are drawn reaching ahead of the block on purpose (docs/42).
- First-person sounds reuse the battle sounds on purpose, as documented.
- Soldiers are not depth sorted. The depth buffer handles it, and sorting would cost more than it saves.
