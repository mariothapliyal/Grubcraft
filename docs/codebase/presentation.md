# Map: presentation (what a match looks and sounds like)

Scope: `crates/gc_game/src` (soldiers, models, buildings, scenery, siege effects, aftermath,
atmosphere, ambient life, battle effects, sounds) and `crates/gc_audio`. The renderer itself
(`crates/gc_render`) is another area; this map covers only what presentation hands to it.

## The one rule

The simulation (`gc_sim`) knows regiments: a position, a facing, a file count, how many men are left,
morale, who is engaged. Everything about a single soldier on screen is made up here, in floats, from
that. Nothing in this area may write to the `World`, and nothing here is hashed, recorded or sent.
A viewer who skips ticks (catching up online, seeking a replay) may see fewer marks, never a
different match. So presentation may use floats, frame time and its own random numbers, and a change
here needs no `SIM_VERSION` bump and no golden replay re-bless.

The reverse also holds: if a picture needs a fact, read it through a view (`RegimentView`,
`StructureView`, `World::events`, `World::volleys`, `World::looks`). Do not reach into sim state.

## Clocks

- Simulation: 20 ticks a second. `Running::step` in `crates/gc_game/src/turns.rs` runs one tick, then reads its events.
- Frame: `alpha` is how far the frame is between two ticks. `drawn_pose` blends a regiment's last two
  positions by it, so a regiment is drawn up to one tick behind the simulation.
- Puppet time (`Puppets::time`): game time, scaled by game speed, still while paused.
- Effects time (`fx_dt`, `fx_speed`): as puppet time, also still behind the offline menu.
- `Sounds::observe` runs once a tick, not once a frame. Blow sounds run once a frame (`show_blows`).

## Data flow of a frame (`Running::frame` in `frame.rs`)

1. Run the ticks that are due. After each: `leave_marks` turns events into arrows, standards, crows,
   shaken buildings, bursts and news, and `Sounds::observe` turns them into sound.
2. `Siege::advance` moves chips, shots and collapses. `settle_decks`, `settle_wall_lines` and
   `note_building_looks` work out how bridges, dams and walls are laid (each keyed by a fold of the
   tiles, so the costly part runs only when a tile is added or lost).
3. `push_buildings` writes building boxes, bars, auras and marks into `self.instances`
   (`BoxInstance`, the cheap untextured cube used all over).
4. `Puppets::advance`, `pair`, `champions`, `generals`: who fights whom, which blows land.
5. `Art::begin` empties the per model, per level buckets (on screen apart from shadow only) and
   takes the camera and cull.
   `push_building_models`, `push_crows`, `push_creatures` fill buckets.
6. `push_scenery` gives `Scenery` its extras (gathering spots, morale banners, fallen standards, felled
   trees, wood piles, hamlets, stumps) and asks it for the frame's trees, rocks and grass.
7. For each regiment: `Aftermath::tend` (grime), build a `Block`, then `Puppets::update_on` with a
   closure that turns each `Soldier` into a `SoldierInstance`. First `set_watched`: a regiment that
   is hidden, out of the camera's and the sun's sight (`watch::in_sight`: its men's extent grown by
   a man's own size and `WATCH_MARGIN`) or drawn as a Commander View block is only kept in place.
   The embodied hero is always watched and never drawn. Models missing from the pack fall back to
   boxes; cocooned regiments are drawn as sacs.
8. `push_corpses`, then `Art::finish` joins the buckets into one instance list with one batch each.
9. `push_arrows`, `push_siege`, routes, army standards, and last the stuck arrows (`Arrows::push`),
   which take whatever box room is left.
10. HUD, fog (`FogView::update`, four times a second), ambient life for the next frame, weather,
    effects. `Field::frame` hands particles over; lights, stamps, flashes and heat are filtered by sight.
11. `Renderer::render` uploads instances, skins every soldier once in compute, then draws.

## Modules

### Soldiers
- `puppets.rs`: `Puppets` owns every man on screen (`puppets/`: `men.rs` one man and his place, `kills.rs`
  kill moves and duels, `fallen.rs`, `dry.rs` keeping out of deep water). Arrays of `regiment capacity x SLOTS` (32), one
  row per regiment slot: position, velocity, facing, partner, act, killing blow, height above ground,
  glance. `Block` is what the frame tells it about a regiment; `Soldier` is what it tells the frame.
  - `pair`: men of the fighting ranks pick the nearest foe across the line and keep him while he is in
    reach. `strike` plays out the blows and queues `Impact`s for `drain_impacts`.
  - `set_watched`: unwatched, `update_on` still lets the fallen fall and keeps every man at his
    slot (the champion at his stance) with the block's velocity, and calls nobody back; watched
    again, its men are placed as when first seen, but walking. The per-man constants (`SlotConst`)
    are hashed once a regiment.
  - `update_on`: spring toward the slot, turn, step, lunge, shout, glance. `firm` and `deck` say where
    a man may stand and how high.
  - `fall`: when a regiment's count drops, picks who dies (the man the sim's blow named, else one with
    a partner), gives the killer a matched kill if the two models have one, and lays a `Fallen`.
  - `corpses`: the ring of the fallen, whole battle, `MAX_CORPSES` in `main.rs`.
  - `Challenge` duels, generals leading, speeches and thrown bodies also live here.
- `models.rs`: loads the models' tables from the art files and hands the renderer their families (`Loaded`, `Shelf`; docs/52, "How it works"). `Clips` answers "which frame rows does this man show":
  `pose` (idle, walk, run, shoot, cheer), `fight` (guard, swing, parry, block, stagger, down, kills),
  `death`. `look` is the small per man difference in tone, speed and size. `KillPair` holds the matched
  kills that fit two models' sizes.
- `motion.rs`: how one move gives way to the next and how feet keep pace. `pose_of` turns a
  `Soldier` and its `Block` into his pose and the layers over it: `compose` chooses what he shows
  (`doing` is the pure choice for a man out of a duel) and `Motion::show` fades it in. A man moving
  while he swings, shoots or shouts walks with his legs and acts with his upper body;
  `Block::stance` (shield wall, brace, charging) puts a guard or a levelled weapon on the upper body,
  rank by rank. `Motion`, one per puppet slot, fades the old pose out over the new through the pose
  layers (the whole body's move and the upper body's each on its own clock), eases him into a run
  and into his stance, and advances his stride by the ground covered. `Volleys` predicts a regiment's next
  launch from its last one and its reload, so a shot's clip releases on it (`models.rs` has the
  release point of each model's shot and each rig's stride).
- `moves.rs`: `MoveClip` and the picker. A want (act, weapon, side) falls back to plainer moves.
  `MoveClip::layer` makes a `PoseLayer`; the showroom uses it.
- `showroom.rs`, `viewer.rs`, `fx_demo.rs`: ways to look at models and effects without a match.
- `cocoon.rs`, `army_shape.rs`: sacs for metamorphosing regiments; where an army's standard stands.

### Buildings and what is laid tile by tile
- `buildings.rs` and the files in `buildings/`: `Table` (`table.rs`, building data by id), `Looks`
  (`looks.rs`, which model a building shows by stage and damage, tops, wall kits, crews), `push`
  (boxes) and health bars, walls and field works tile by tile (`lines.rs`), gate leaves (`gates.rs`),
  Marrow veins (`veins.rs`), auras and rings (`rings.rs`), ghosts (`ghosts.rs`), men on walls and
  ladders (`manned.rs`). `WallSides` (`sides.rs`) says which side of a drawn wall is outside. `shown_to` is the one test of whether a side
  is shown a building (it remembers buildings seen before).
- `known.rs`: `Known`, the buildings as the viewer knows them: those in sight as they are, the rest as
  last seen, even once gone. Draw, pick and mark buildings from it, not from `world.structures()`.
- `wall_kit.rs`, `bridge_kit.rs`, `dam_kit.rs`, `ramp_kit.rs`, `siege_kit.rs`: kits of separate pieces.
  Pieces are chosen from the tile alone, so every screen and frame agrees. Each kit file states its
  model space (one unit a tile, which axis is outside).
- `bridge_deck.rs`: deck height per tile. `wall_lines.rs`: how wall tiles join. `cinema.rs` and
  `director.rs`: camera shake and the replay camera, not covered here.
- `siege.rs`: what blows do to buildings. `Siege` keeps a `Look` per building as last drawn, jolts,
  chips, shots in the air, arrows in walls, collapses, rubble, and its own `Effects`.
- `footprints.rs`, `clearance.rs`: tests that models fit the blocks and passages the sim gives them.

### Land and air
- `scenery.rs`: trees, bushes, rocks, grass and "extras". Placement is fixed per map, binned in chunks
  of 16 tiles. `Scenery::frame` culls chunks, picks levels by distance and writes the instance list.
  `set_footprints` and felling keep bit masks of tiles where nothing may stand.
- `scars.rs`: worn, felled, scorched and muddy ground, a grid of four bytes a tile, a few times a second.
- `atmosphere.rs`: the light. A `LookPreset` (or the match's hour), tinted by the lands round the camera,
  then weather, season, Clarity and the F10 panel. Eases everything, so jumps mean a missing ease.
- `effects.rs` (`Field`): names for battle effects (blow, charge, footstep, forge) over
  `gc_render::Effects` recipes. It only collects; the frame hands the list on.
- `field.rs`: volleys in flight (`Flight`) and arrows that stay (`Arrows`, a ring).
- `aftermath.rs`: torn standards, trophies carried by the victor, crows, grime.
- `last_seen.rs`: the marks where enemies went out of sight: rings, faded plates, minimap rings.
- `standard_ui.rs`: the standards that count (gc_sim::standards): planted, carried, ringed, on the minimap, in tooltips, cards and news.
- `fog.rs`: turns `World::looks` into the ground's veil, hills and woods in the way. `FogView::sees_tile` is the test for
  "may the viewer see this now". It reads the painted tiles, so it is cheap.

### Ambient life (`ambient/`)
Doc 34 is the design. Each module keeps its own state, has an `advance`, a `hush` (forget, when nobody
looks) and a `seen` list for the drawing side. `bases` and `town` (smoke, forges, lanterns, carts),
`walkers` (workers between buildings), `wildlife` and `birds` (herds and doves by 20 tile cells),
`hamlets`, `villagers`, `caravans`, `insects`, `piles`, `felling`, `touches` (pollen, leaves, fireflies).
Homes are hashes of the place, so the same herd lives in the same meadow on every visit. All reach only
a few dozen tiles from the camera and stop in Commander View. Soldiers the viewer cannot see never
scare anything, so wildlife cannot give an ambush away.

### Sound
- `sounds.rs` (`Sounds`): listens at the camera's ground point. Hearing range grows with zoom.
  - One shots: volleys, charges, cries (16, per faction), blows by weapon and by what was hit, siege.
    Positional: gain falls with nearness squared, pan by side, highs cut by distance.
  - Far one shots arrive late (`lateness`, at most 0.5 s). A volley is 3 to 6 staggered releases by size
    (fewer when more than four are loosed in one tick),
    with a whoosh when its path passes over the camera; a charge contact plays `LineCrash`, scaled by mass.
  - Beds: 23 loops with a level, pan and muffling told in coarse steps (`BedsSent`). The ground's and the
    sky's: land, water, woods, wind, rain, fire, rain on armour, insects. The battle's (`sounds/battle.rs` counts
    the regiments the viewer sees, `gc_audio::scape::Layers` turns counts into levels): roar, clashes, crowd
    voices, marching feet by faction, hooves at trot and gallop, and a rumble under 80 Hz for big battles and
    charges. Counts are regiment equivalents (20 men), less for those further off; loudness rises by a log
    curve from 1 to 40 with the top 8 dB kept for the last two doublings. A pause hushes the battle's
    beds and drops the one shots still on their way; so do the menu, a new match and winding a replay on.
  - Voices: `VoiceGate` allows one spoken line at a time, with cool downs.
  - Music: the faction's calm and battle loops, crossfaded by the same curve over the men engaged.
- `gc_audio`: `bank.rs` (`SoundId`, embedded ADPCM bank; numbers are stored, only add at the end),
  `queue.rs` (lock free command queue), `mixer.rs` (32 effect voices, at most 8 of one sound, delayed ones
  waiting outside the voices, a 5 ms fade for a stolen voice, beds read at two places for width, music and beds
  ducked 4 dB under crashes, collapses, horns and voices, soft clip, a long din settles), `reverb.rs` (one small shared reverb, fed
  by how far off a sound is), `scape.rs` (the battle's levels), `engine.rs` (`cpal` output, reopened if the
  device goes away).
  `cargo run --release -p gc_audio --example battle_wav -- assets/audio/sounds.gcsnd DIR` renders a growing
  battle to WAVs and prints loudness and the mixer's time a block.
- The bank is made by `tools/gc_sfx`. A recipe edit means rewriting `assets/audio/sounds.gcsnd` and its
  manifest in the same commit; CI re-synthesises and compares. Beds are 16 kHz mono, effects 22 kHz.

## Key types and who owns them

| Type | Owner | Notes |
|---|---|---|
| `Puppets` | `Running` | remade on a new match or a seek |
| `Block`, `Soldier` | built per frame | the interface between frame and puppets |
| `Art` | `Running`, `None` without a pack | (`art.rs`) clips, looks, each model's `Size`, buckets, the frame's `LodView` |
| `SoldierInstance` | `gc_render` | 64 bytes; layout is read by word in `world.wgsl` |
| `PoseLayer` | in the instance | up to three moves on top of the base move, with a joint mask |
| `Motion` | `Puppets`, per slot | last pose shown, the fades, the stride and how far into a run and a stance he is; goes with a man into a gap |
| `BoxInstance` | `Running::instances` | everything without a model, bounded by `MAX_BOX_INSTANCES` |
| `Fallen`, `Corpse` | `Puppets` | stored record, and what it looks like now |
| `scenery::Extra` | rebuilt per frame | anything that moves or stands on top of the fixed scenery |
| `Siege`, `Aftermath`, `Field`, `Arrows`, `Scars` | `Running` | each has `clear` for a new match |

## Invariants

- Presentation never writes to `World`. `update_on` for an unwatched regiment must still run `fall` and
  keep positions, as corpses, pairing, the champions' duel, `wiped` and `surrendered` read them.
- Same place, same look: choose variety from a hash of the tile, building or soldier slot, never from
  a running random number, or a wall changes when you look away. `mix` in `puppets.rs` is the usual hash.
- Do not show what the viewer may not know. Use `World::sees` for regiments, `shown_to` for buildings,
  `FogView::sees_tile` for places. The ground and scenery shaders darken in fog and particles hide
  in it; soldier models and boxes do NOT, so whoever pushes them must filter.
- `reveal_all` (sandbox, replays) switches all sight tests off; keep the `reveal ||` in front.
- Catching up online: effects, sounds and news of old ticks are skipped (`catching_up`).
- Room is shared. Boxes stop at `MAX_BOX_INSTANCES`, soldiers at `MAX_SOLDIER_INSTANCES`, and all
  skinned bodies share `SKIN_VERTICES` and `PALETTE_BONES`. Over the skin budget `budget::fit` in
  `gc_render` coarsens and then thins the shadow-only, the dead, the living and last the buildings,
  farthest first.
- Instance and shader layouts must match: `SoldierInstance` and `INSTANCE_WORDS` in `world.wgsl`.
- `SoundId` numbers, `Bed` order and faction order (`SoundId::cry`) are fixed; append only.
- Kinds, acts, weapons, sides and masks are bytes in the packs (`gc_assets::anim`, `model`). Append only,
  and a schema change means a re-bake.
- Audio thread: `Mixer` must not allocate or lock.

## Common changes

- A new effect for an event: handle it in `leave_marks`, gate it by sight, add a method to `Field`.
- A new pose for a state: put the state in `Block`, choose in `compose` (`motion.rs`) or in the
  fight choice at the end of `Puppets::update_on`, and map it in `Clips::pose` or `Clips::fight`.
  Give a new move its own name in `motion.rs`'s `key`, so changing to it fades.
- A new sound: a recipe in `gc_sfx`, an id at the end of `SoundId` and `SoundId::ALL`, rewrite the bank, play it
  in `sounds.rs`. A new bed also goes at the end of `SoundId::BEDS` with an index constant.
- A new ambient thing: a module with `advance`, `hush`, `seen`; hook it where `wildlife` is; draw it in
  `push_creatures`. Give it a reach and a Commander View stop.
- A new kit: pieces in `assets-src/buildings`, a `*_kit.rs` that maps tiles to pieces, a slot in
  `Looks`, a branch in `push_building_models`.
- Tuning: constants sit at the top of each file with a comment saying what they do; F10 tunes light,
  torches and extras while playing; `--fx-demo`, `--showroom`, `--lod` and `--hamlet-demo` help to look.

## Gotchas that cost time

- A regiment has at most 32 men, and `SLOTS` is baked into every array. Slot index is the man's
  place in the block, not his identity: when men die the last slots empty and men close up.
- Models posed from bone rows, and rigs with no legs-and-upper-body masks (`Clips::layered`), can't
  split a body: a moving man of theirs plays the whole action.
- `Move::Guard` plays the Idle clip. Spear, shield and pike "guards" are tagged Idle, so a fighting
  stance already comes through `Action::Idle`.
- The level of detail follows pixel height, not distance (`LOD_PIXELS`). At the default camera distance of
  110 a man at 1080p is about 25 pixels tall: level 2 of 0 to 3. Judge looks there first.
- Head turns and flinches only show at level 0, and contact patches only at levels 0 and 1.
- Loops run on `time * look.rate + phase * 4`, so they are out of step by design; blows are timed by
  their own progress.
- `Commander View` starts past 175 tiles and ends under 160, to stop flicker at the edge.
- `height_at` is the plain ground, `drawn_height` is the ground or just under deep water (as the shader has it), `surface_at` is the
  water surface where it is wet. Buildings use `drawn_height`; using the wrong one floats or sinks things.
- A dying man is told to `Puppets` before the blow lands: `Fallen::fell` can be in the future.
- Models are drawn standing on their feet, not on their origin, so long weapons shift a body by up to
  0.74 tiles; culling allows for it (`FEET_SHIFT_ROOM`).
- `docs/10` and `docs/12` describe older sizes for corpses and instances. Trust the types.
- Nobody has listened to the newer sounds on real speakers (doc 09 says so). Levels were set by tests.

## Tests that guard this area

- `puppets/tests.rs`: slots match the simulation's, pairing, blows land at the sim's odds, kills line up,
  throws, champions, generals, casualties.
- `models.rs`, `moves.rs`: every model has the clips the game asks for, kill pairs line up, the picker
  still picks what it used to.
- `buildings.rs`, `wall_kit.rs`, `bridge_kit.rs`, `dam_kit.rs`, `ramp_kit.rs`: pieces meet, stages, gates.
- `footprints.rs`, `clearance.rs`: units fit their blocks and passages; `KNOWN` lists accepted misfits.
- `scenery.rs`: culling, levels, felled and built tiles, room limits.
- `sounds.rs`, `gc_audio`: roar and layer curves, gates, the embedded bank is complete, voice stealing,
  bed and theme fades, the soft clip.
- `effects.rs`: marks in fog are dropped, Standard makes no ground marks.
- `ambient/*`: homes are stable, nobody walks through water or walls, alarms and calms.
- CI also runs the model, scenery and sound bakers with `--check`, and `batch.yml` takes real match
  screenshots every six hours.
- Not guarded: frame cost of puppets, how many men were left undrawn, how anything sounds.
