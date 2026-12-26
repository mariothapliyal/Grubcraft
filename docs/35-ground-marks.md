# 35 · Ground marks

The ground remembers what was done on it. Where workers have felled trees the
earth is turned and dark, and where regiments have marched or fought the grass
is trodden into bare tracks that heal over a few minutes. This is idea 2 (the
world that remembers, render side) and the ground half of idea 22 (clearing
land, [32](32-changing-land.md)). Where the Concord burns a tile
clear ([32](32-changing-land.md#faction-twists)) the ground is scorched. Felled trees also leave stumps ([25](25-scenery-models.md#stumps)).

## What is drawn

`gc_game::scars` fills a grid for the renderer, four bytes a tile:

| Byte | What it holds |
|---|---|
| R | felled: turned earth where trees stood (150 for scrub, 255 for woods and thicket) |
| G | scorched: char and ash where the Concord burnt the tile (255 when `Event::Cleared` says `burnt`), and round buildings that burn or fall (less than 255) |
| B | worn: trodden bare, 0 grass to 255 bare dirt |
| A | soaked: mud where rain has soaked the ground soft (255 for each of `Terrain::soaked_tiles`, refreshed when `Terrain::soaked` changes; drawn with the soft ground's mud, [32](32-changing-land.md#rain-soaks-the-ground-stage-2)) |

`Renderer::set_scars` uploads it as an `Rgba8Unorm` texture (binding 17, a
tile each, like the land grid; `None` clears it). The terrain shader reads it
with one fetch a pixel and does nothing where the three channels are under
0.03. Where there is a mark, noise moves its edge so it is ragged rather than
tile-shaped, and the albedo goes toward bare dirt (worn), dark loam (felled) or
char with drifts of grey ash (scorched), with grit; turned and trodden earth also lie in small clods
(the normal is tilted). None of it shows on rock. Land (the Brood's flesh,
tilled Clans fields and so on) draws over marks: a faction's own ground is not
trodden bare.

## Where marks come from

**Felled ground.** `Running::fell_scenery` already hears `Event::Cleared` each
tick to take the trees off; it now hands the same events to
`ScarView::felled`, which sets the tile's R by what stood there (`was`), and its G to 255 if the event
says the tile was `burnt`.
Replays and network games tick a world the same way, so they show it too.

**Worn ground.** A few times a second (every 250 ms) each regiment that is
marching (not standing or turning on the spot) adds a little wear (0.05) and
each that is in a fight a good deal more (0.15), both scaled by game speed and
nothing while paused, in a soft circle round it, a little wider for a bigger
regiment (`0.6 + 0.12 * sqrt(models)` tiles). Roads and favourite routes therefore wear
in over a few passes and a battlefield is churned quickly. Wear heals at 0.004
a second (about four minutes from fully bare, on the clock), in batches every five seconds
so the whole map is not walked each frame. A grid that has gone back to bare
is released (`set_scars(None)`). A match wound on or rejoined shows the paths it
would have worn: `past.rs` keeps the wear (`Wear`) as it plays the missed ticks.

**Raids.** A building under half its hit points chars the ground up to 2.4 tiles
round it, more the worse it burns, and one that falls chars it wholly. It heals in
about four and a half minutes, unlike burnt woods.

It is presentation only, like the land: it reads the world and writes
nothing, nothing is hashed, and it is not part of any replay. It follows the
fog: only regiments the viewing side `sees` wear the ground (`reveal_all`
shows all), so tracks do not reveal an enemy march. Healing runs on wall-clock time
(like the land's growth), so a paused game still heals; building wear goes by game speed instead.

## Tracks

A scout can read where an army went (DESIGN-14). `gc_game::tracks` keeps a
record a tile: the way they went (8 ways), how many passed (weighted men),
whether riders, great beasts or wheels (engines) were among them, whether
they went more than one way, and when. Every regiment of another side that
moves is stamped four times a second of game time, seen or not, on the tiles
its width passes over. Your own side's and your allies' marches leave no
record (they wear the ground as above), so they never blur a stranger's. In
a replay every side's do. Workers, Caravans, fliers and men on a wall leave
none. Each regiment counts once a pass, so a column adds up and regiments
side by side make a wider track, not a deeper one. Passes add up over two
minutes; what went before counts half, so a patrol's path does not grow into
an army.

- **No track:** water, fords, ice, bridges, slopes steep enough to be drawn
  as stone, and tall grass and woods: a trail ends at the tree line, or its
  end would point at men lying in wait. Maps have no road surface, so there is
  no rule for roads.
- **Life on dry grass:** 45 s for a small band (under 15), 60 s for a
  regiment or two, 150 s for a large force (100), 240 s for many (400).
  Riders weigh 2 a man, engines 6, great beasts 8. On mud (soft footing) and
  in snow or winter a track lasts four times as long (16 minutes at most);
  rain washes other ground twice as fast.
- **Sight:** the wear and the words are given only for a tile the viewing side
  sees now. A hidden march shows nothing until the ground comes into sight,
  and the wear goes again when it leaves. In a match without fog the same
  lines of sight count, though the whole field is drawn. A replay with
  everything revealed shows all.
- **Held back 15 s:** a step shows only 15 seconds after it was taken, so the
  ground does not point out men walking unseen in the dark.
- **Words:** resting the mouse on a track gives, for example, "A large force,
  riders among them" and "Heading north, about two minutes ago". Regiments,
  buildings, sites and camps win the mouse. No names, colours or numbers.
- **Clock and saves:** the world's tick, so pausing and speed behave. Tracks
  are not stored: a loaded or wound-on match starts with clean ground.
- **Computer players** do not read tracks.
- **Cost:** about 0.2 ms a stamp round with 200 regiments marching at
  `opt-level = 1` (measured by the ignored test in `tracks/tests.rs`). Records
  are 12 bytes a tile in chunks of 32 by 32 tiles, held only where trodden.

## Cost

One more texture binding (a tile each; 2.4 MB on a 768-tile map), one extra
fetch a pixel, a cheap early-out where nothing is marked, and a small CPU
loop over the regiments four times a second. While regiments march in view
the whole grid is sent each time it changes (up to 2.4 MB four times a
second on the largest map); a settled map sends nothing. The soldiers'
pipeline layout (the ground bindings plus its materials) is now 17 sampled
textures, past the 16 a baseline GPU allows, so the renderer asks for the
adapter's own limit (every desktop GPU we target allows 128 or more).

## On the Conquest map

The marks are drawn in every match that ticks a world, Conquest included: nothing in `ScarView` or the shader looks at the mode. On a Conquest map the felled tiles of a clearing worker, the scorch of a Concord burning, the tracks and fights of armies and the stumps all show on open ground, and the soaked ground of rain does too. A faction's own land (tilled Clans fields, Brood flesh and so on, [33](33-faction-lands.md)) is drawn over the marks. In the realistic look it shows them in its own way: worn tiles as a path of that faction's kind, and scorch as char and ash. In the painted looks ground a faction has made its own is never shown trodden bare or charred. Checked on `--conquest four_teeth` with forced marks on 2026-10-24.

## Not yet

- Scorch that outlives a replay seek or a rejoin: like the other marks it is
  built from the clearing events a machine sees, and the event is the only
  place the burning is kept ([32](32-changing-land.md)).
- Burnt grass tufts: the tufts on a scorched tile still stand green.
- Moving scenery onto the shared detail textures.
- Churn and blood for fights beyond bare wear.
