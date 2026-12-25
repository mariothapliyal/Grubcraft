# Weather and sky for the realistic look

Built 2026-12-25 for the graphics revamp (`GC_REAL=1`, at every setting). Render only: the simulation's weather, clock and seasons drive it as before ([30](30-cinematic-lighting.md), [32](32-changing-land.md)). The painted look keeps its world shader unchanged; the new rain and snow in the composite are shared by both.

## The parts

- **The sky dome** (`shaders/weather_sky.wgsl`, `weather.rs`). A 2048 by 512 picture of the whole sky with its clouds marched and lit by the sun: longitude across, the square root of the height up. Each frame makes a 32nd of it again, spread evenly; a cut (a new match, F9) makes it whole. The sky, the water, puddles and wet ground read it with one tap (`sky_color`). A clear sky has fair-weather heaps (`FAIR`), a storm has a dark violet deck that breaks gold toward the sun, and night has the moon with its seas, stars and the Milky Way.
- **The noise** (made once, 512 by 512, four channels) is behind the clouds, their shadows on the land, puddles, snow drifts and fog.
- **The world shader** (`shaders/weather.wgsl`). `weather::apply` renames world.wgsl's `clouds`, `sky_color`, `sky_clouds`, `fs_sky`, `fog_bank`, `snow_blanket` and `light_ground`, and adds new ones under those names, so every caller (ground, water, grass, scenery, soldiers) gets the new weather. A name that is missing or there twice is an error in the tests, not a silent miss. `light_ground` dresses the ground (wet earth, standing water, rain rings, drifts, glinting snow), then calls the old one **once**; two calls to it were about four times slower on Apple.
- **Rain and snow in the air** (`falling_rain`, `falling_snow` in post.wgsl). Five shells round the eye, unrolled about the way the rain falls, so streaks run together toward the ground under a high camera and stand upright for a rider. Streaks past the ground are left out.
- **The light** (`look.rs`). Under `GC_REAL` the Storm look has a low gold sun under a cold deck, and rain, snow and fog keep more of the sun and the hour's colour. Cloud shadows stop at 0.72 so an army under one can still be read.
- **Lightning** lights the cloud itself: `Look::flash` rides in `Globals::sky_horizon.w`.

`--weather rain` and `--weather snow` now open with the ground already soaked or white.

## Hook-in lines

All in the last commit of the branch, so the renderer's owner can take them as they are: `mod weather`, bindings 27 and 28 in the world's layout and group, the `weather` field, one `draw` call at the start of the frame, `look.flash` in `sky_horizon.w` (all `lib.rs`), `weather::apply` in `rock::world_body`, and the wet-earth lines in `soldier_ultra.wgsl` and `world.wgsl`. Bare earth, rope and raw wood on models went pale in rain because wetness made every surface glossy; porous (rough) ones now darken instead.

## Tuning without a rebuild

`GC_SHADERS=DIR` reads `weather.wgsl`, `weather_sky.wgsl` and now `post.wgsl` from `DIR`.

## Real use

Armies must stay readable in every weather, at play height. Fog banks thin with height and leave lanes, the rain's curtains stop at 30 percent, snow covers at most 46 percent of a soldier's upper faces and a quarter of that on team colours, and Clarity turns the banks, curtains and splashes off. Fords, soft ground and faction land keep their own look under snow. Nothing here changes sight, speed or footing; those stay with the simulation.

## Cost

On the cloud's software renderer (not an M4 figure), the same rainy battle at 1280 by 760 on Ultra: 4,608 ms a frame before, 4,260 ms after, which is within its noise. The land's own share rose from 16 to 27 ms; the glow and composite stayed at about 41 ms. The dome's pass was not timed then; `--gpu-times` lists it as "sky" now. GPU memory: 9.4 MB (8.4 the dome, 1 the noise).

## Left to do

- Frame times on the M4 (the cloud machine has no graphics card).
- The sky's drift follows the wind's strength but not its direction.
- Snow keeps no footprints.

## Seasons, hours and the review (2026-12-25)

- **Seen in the running game**: noon, golden hour, dusk, night, overcast and storm; rain, snow and fog; spring, autumn and winter.
- **Dusk** has its own realistic look: rose at the horizon, deep blue overhead, clouds lit the colour of the last sun.
- **Autumn** turns the meadow russet and gold in drifts (`real_grass`), ground and blades alike. **Snow** under a high sun is toned down so its drifts still show.
- **Rain at dusk and night** keeps more of the sky's light, so an army is still seen. The night is its own value (`Look::night`): cloud puts the stars out, and the moon stays the moon.
- **Rain that falls now** (`camera_pos.w`) drives the splashes, rings and curtains; how soaked the ground is (`misc.w`) drives puddles and darkness, so nothing splashes once the rain has stopped, or on a riverbed.
- **The dark dashes in low sun** came from the shafts' march: its jitter was fixed to the ray's direction in cells several pixels long. It is by screen pixel now (`shaft_light`).
- **Changing tier** changes the sky's pipeline too (`OtherLooks::sky`), and Standard does no work for the sky.

At low angles the sky under the horizon (past the edge of the map) keeps the
horizon's own light and fades to the air's colour lower down, and clouds lose
their shape in the last few degrees: a hard dark band stood there before.
Rain and snow are drawn after the frames are gathered, so they stay sharp.

## Lands, places and events (2026-12-25)

- **The lands' ground** (`shaders/lands.wgsl`, put in the same way as `weather.wgsl`). The realistic look has its own heather, dried crust, sand ripples, bone, straw and moss; the painted versions read as flat patches in the new light. The Highland's snow thins toward bare tiles instead of ending on their squares, and summer browns the grass half as much.
- **The haze** may never fill a colour channel (`AIR_MOST` in `look.rs`). A channel at 1.0 blew up through the inverse film curve and put a violet halo on far hills.
- **Shrines, the Heart, camps, frontier sites and Bloodseeps** stand in a glade: the trees round them keep off and only a wood's bushes grow there (`Room` in `scenery.rs`). The simulation still has its wood on those tiles, so the bushes say "cover" and go when it is cleared; a thicket nobody can enter keeps its firs; the map generator could open them for real.
- **A Bloodseep** has its own two models. In the minute before a Tremor its seal comes up out of heaving ground under a pillar of sparks; once open it lights the ground red and steams (`tend_spills` in `landmarks.rs`). A pack without the models keeps the amber pillar.
- **Gut Fog** is fog with depth (`gut_fog` in `weather.wgsl`): each bank is a low rolling dome walked through in six steps, only by rays that cross it. It hides at most 74 percent of what stands in it, shows only where the viewer sees the ground, and Clarity turns it off as before. Standard and the painted look keep the puffs.
- **Creeps** wear their own models where the pack has them (`creeps::model_for`), and borrow a faction's where it has not. A **Titan scar** lies 2.4 times its model's size, about the ground it is claimed from.

Dev knobs for pictures: `GC_VIEWS="@NAME[:K],,YAW,PITCH,DISTANCE;..."` looks at a place by name (`dev_views.rs` lists them, and the game prints each one's spot), `GC_VIEW_FROM=FRAME` starts the views later, `GC_GUT_FOG=1` makes heavy Gut Fog, and `GC_SPILL=rising` or `open` shows every Bloodseep so.

## The land past the map's edge (2026-12-25)

The map no longer ends in a void: ground, woods, water and grass go on for 224 tiles past each edge, or the width of a smaller map (`beyond.rs`), the map's own seen in a mirror, so the join has no seam and a river runs on.

- **Nothing is stored for it.** The shaders read the map's textures mirrored (`fold`, `fold_tile`, `slope_at` in `world.wgsl`; `soft_sampler` mirrors by itself). Terrain chunks, tree chunks, water blocks and grass patches are drawn at their real places out there, so culling, levels of detail and shadows work as they do on the map. A chunk west or north of the map has a negative number, sent as `u32` and read back signed.
- **It is only scenery.** The simulation, the minimap and the camera's limits know nothing of it. Buildings, camps, sites and a faction's land are left out (`land_at` ends a land three tiles past the edge).
- **The edge of play** shows from above as ground a shade darker and greyer (`out_of_play`), and not at all from a hero's eyes.
- **The air** thickens outward and has taken all of it before it ends (`far_land`), so there is no end to see. The ground does not rise: the haze and the woods close the view without it.
- A mirrored tree is turned, so it does not read as the same tree.
- **What it costs** (software renderer, a GPU's times are far shorter and **not measured on an M4**; Ultra / High / Balanced / Battery, seconds a frame). A hero at the edge looking out: 1.0 / 0.5 / 0.5 / 0.4 with the void, 3.0 / 2.2 / 2.2 / 2.2 with land. The same hero looking inland: 2.7 / 2.4 / 2.3 / 2.4 before, 3.1 / 2.6 / 2.5 / 2.5 after. From above a corner: 1.9 / 0.7 / 0.7 / 0.7, now 3.9 / 2.2 / 2.4 / 2.3, against 19.5 over a wood in the middle at Ultra, which has not changed. So a view over the edge costs about what any other view does, and no longer less.
