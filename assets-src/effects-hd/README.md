# Battle effect sheets (graphics revamp)

Animated picture sheets for fire, smoke, dust, bursts, liquids and glass. **Not wired into the game.**
Finished sheets: `/mnt/project-files/assets-src/revamp/effects/<name>/`.

Every sheet is **64 frames, 8 across and 8 down, first frame top left, reading along the rows**. Every picture fades to nothing before its border.
1K sheets have 128-pixel frames; the two 2K sheets have 256. All maps are plain numbers, not colours: load them as linear (not sRGB).
Size is the width and height of one frame in tiles, a starting guess to tune in the game. "Foot" is where the ground sits, up from the frame's lower edge.

| Sheet | Maps | Sheet size | Plays | Frames a second | Size in tiles | Foot |
|---|---|---|---|---|---|---|
| `fire-small` | fire | 1K | loop | 30 | 1.5 | 0.06 |
| `fire-building` | fire | 2K | loop | 30 | 5 | 0.06 |
| `embers` | fire | 1K | loop | 20 | 3 | 0.03 |
| `smoke-column` | light1, light2 | 2K | loop | 24 | 6 | 0.05 |
| `smoke-puff` | light1, light2 | 1K | once | 30 | 2 | none, floats |
| `dust-march` | light1, light2 | 1K | once | 30 | 1.2 | 0.03 |
| `dust-charge` | light1, light2 | 1K | once | 30 | 2.5 | 0.03 |
| `dust-collapse` | light1, light2 | 1K | once | 20 | 8 | 0.15 |
| `burst-rocket` | light1, light2 | 1K | once | 30 | 3 | none, in the air |
| `burst-firepot` | light1, light2 | 1K | once | 30 | 3 | 0.15 |
| `splash-water` | normal | 1K | once | 48 | 1.5 | 0.08 |
| `spray-water` | normal | 1K | once | 48 | 1.5 | 0.08 |
| `splash-acid` | normal | 1K | once | 36 | 1.5 | 0.08 |
| `blood-hit` | normal | 1K | once | 60 | 0.6 | flies to the right |
| `glass-break` | normal | 1K | once | 60 | 1.5 | none, in the air |

## What the maps hold

`_fire`: R flame brightness (put it through the game's `fire_ramp`), G how solid the soot is, B depth, A where anything shows.
Draw as `fire_ramp(R)` added, over soot covering by G.

`_light1`: R, G, B how much light reaches the cloud from the right, from above and from behind; A how solid it is.
`_light2`: R, G, B the same from the left, from below and from the front (the camera's side). A is depth in smoke and dust, and flame brightness in the two bursts.
To light a cloud, turn the sun into the picture's own right, up and toward-camera directions (`s`) and add the sides it shines from:

    let p = max(s, vec3(0.0)); let m = max(-s, vec3(0.0));
    let sun = p.x*p.x*light1.r + p.y*p.y*light1.g + m.z*m.z*light1.b + m.x*m.x*light2.r + m.y*m.y*light2.g + p.z*p.z*light2.b;
    let sky = dot(light1.rgb + light2.rgb, vec3(1.0 / 6.0));
    colour = tint * (sun_colour * sun + sky_colour * sky);

`_normal`: R, G surface direction (0.5 is flat, R right, G up), B thickness, A where anything shows. In `glass-break` B is light to add: glints, bright edges and the flash.
Colour the liquids with the tint: water, acid green, the Brood's ichor or blood.

Depth runs from 0 (back) to 1 (front) through the cloud's own thickness, about one frame deep. Use it to push the surface toward the camera, so a cloud cuts softly into walls and ground.
Mix two neighbouring frames by the fraction of a frame passed; at slow playback they would step otherwise.
`blood-hit` holds about 200 fine drops in one short jet. Show it only where the game shows blood today, and honour the Full blood setting.

## Making them

Blender's fluid simulator does not run in the pip build of Blender used here, so these come from our own small 3D simulator (`gas.py`), and thrown drops and shards (`drops.py`). No outside art.

    python -m venv v && v/bin/pip install numba scipy pillow
    FX_OUT=/tmp/fx v/bin/python effects.py fire-small smoke-column   # smoke, dust, fire: 1 to 8 minutes each
    FX_OUT=/tmp/fx v/bin/python drops.py splash-water embers         # seconds each

`_preview/` shows eight frames of each, lit simply over plain ground.
