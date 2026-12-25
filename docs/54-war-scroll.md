# 54 · The war scroll

When a match is decided, a long ink scroll unrolls over the field and tells its story: the map with both armies' marches, the biggest battles painted from the match itself, the heroes, the regiments lost and how it ended. It can be saved as one tall picture. Built 2026-12-26; no simulation change.

## What the player sees

- It opens by itself two seconds after the match is decided (won or lost, alone or in teams, offline or online), and when a replay reaches its end. If the recording can't be played back, the scroll still tells the tale, without the painted battles. The [match report](47-the-reach-lives.md#stage-5--after-the-battle-no-sim-change) is a button away, and has a **War scroll** button back.
- It unrolls at a reader's pace and waits at a battle whose painting isn't done. The wheel, a drag, the arrows, Page Up and Down, Home, End or Space take over.
- **Save picture** writes `Pictures/Grubcraft/War scroll <date>.jpg` (1,440 pixels wide, 3 to 5 MB). Nothing is sent anywhere.
- A Siege with a second round to play opens the report instead, where the next round starts.

## What it tells

`gc_game/src/tale.rs` turns the match's `Chronicle`, map and verdict into a `gc_scroll::Tale`. Every number and name in it comes from the match; the turns of phrase are picked by a seed made from the match, so the same match tells the same tale.

- Up to five battles, in the order they were fought. A battle between players counts for four times its dead against one with the wild when the five are picked.
- Each battle is named after where it was: a hall, a hamlet, a river by its name, the woods, high ground or the open.
- The chronicle was given what the tale needs: each battle's deadliest four seconds (`Fury`), regiments that died to the last soldier, heroes' levels and falls, main buildings that fell, floods, burst dams and broken ice, and where each army stood at every sample.

## How a scene is painted

The scenes are the match, not drawings of it.

1. **Wind.** The recording is played forward on a thread (`gc_match::rebuild`) to 3.2 seconds before the battle's worst moment. Scenes are taken in time order, each wound on from the last.
2. **Stage.** Behind the scroll the past world is swapped for the live one for the length of a frame (`Stage` in `gc_game/src/war_scroll.rs`), so every part of the game draws it as it draws a match: models, blows, blood, weather. What remembers things between frames (news, sounds, effects, the sky, villagers) is swapped with it, so nothing of the past leaks into the match: `Stage::swap` names every field of the game, and a new one does not compile until it is put on one side or the other. The weather is that moment's, at rest. The ground is not: woods felled and earth worn later in the match are felled and worn in the scene too.
3. **Photograph.** The camera stands low beside the two nearest foes, side on to their lines, where nothing is in the way. After 40 frames of 80 milliseconds of game time one is copied out before the interface is drawn. Five more frames of the same instant are drawn with nobody on the field, and the last is copied too: the difference is who stood where.
4. **Paint.** A thread of its own (`gc_scroll`) lays the picture on the paper: the ground in broad pale washes, the figures with a finer brush, in outline and a wash of their side's colour, and what is far off left to the mist.

The match was already over, so nothing is captured or kept while it is played beyond the chronicle.

## The parts

| Part | Where |
|---|---|
| The tale | `gc_game/src/tale.rs` |
| Opening, winding, filming, unrolling, saving | `gc_game/src/war_scroll.rs` |
| The painter: paper, brush, seals, the map, the scenes, the sheet, the JPEG | `gc_scroll` (no GPU, no game types) |
| The hanging sheet with its rollers | `gc_render/src/scroll.rs`, `shaders/scroll.wgsl` |
| The buttons beside it | `gc_ui/src/war_scroll.rs` |

- The sheet reaches the graphics card in strips of 1,000 rows, one a frame at most. Once it hides the whole field, nothing of the field is shaded except while a scene is filmed.
- The JPEG encoder is our own (`gc_scroll/src/jpeg.rs`): the picture files we already read are PNG, and a PNG of the scroll is over 30 MB.
- The tale is set in IM Fell English (`gc_type`'s `Face::Book`).

## Looking at one

```text
OUT=/tmp/match.gcr SIDES=4 SEED=7 cargo test --release -p gc_game record_a_match -- --ignored --nocapture
GRUBCRAFT_SETTINGS=/tmp/test/settings.ron GC_WATCH_FROM=1260 grubcraft --watch /tmp/match.gcr
```

With `GRUBCRAFT_SETTINGS` set, pictures are saved in a `pictures` folder beside that file.
