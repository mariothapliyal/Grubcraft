# battlefield: the high-end look, standalone

Its own small renderer (wgpu), not connected to the game. Nothing here uses the game's art.

- **Fly around:** double-click `Open battlefield.command`, or `./target/release/battlefield --window`.
  W A S D move, Q/E down and up, drag to look, scroll changes speed, Shift faster, Esc closes.
- **Still:** `--cam x,height,z,yaw,pitch,fov --size w,h --ss 2 --out shot.png`
- **Clip:** `--fly path.txt --secs 20 --fps 30 --march 17 --out clip.mp4`; one camera per line in the path file.
- **Timing:** `--prof` prints each pass; `--window --frames 240` flies a set path, prints frames a second and closes.
- `--march s`: marching blocks start s seconds back and halt where the stills show them. `--time t`: the moment a still shows.
- `--skip 0,1,2,3,5,L,P` leaves out trees, grass, rocks, men and buildings, land, smoke. `--lod view,shadow` and `--men a,b` pick simpler models sooner.

## Art
`battlefield-src/` (kept out of git) holds the scans and models. `prep.py` packs the land and plants.
`ingest.py` packs everything in `new/` named `<model>_lod<n>.glb`; skinned models carry their clips in lod0
(`idle`, `march`, `march2`, and `brace` or `guard`); fixed poses are skipped when moving versions exist. Run it again after swapping a folder in `new/`.

## Known gaps
- Memory, graphics included: see `footprint -p <pid>`. About 1.55 GB in the live window, of which roughly 270 MB is
  the GPU's own working space, which grows with the triangles drawn. Next to try: smaller vertices, 1K maps for props.
- The first start after new art compresses it into `battlefield-src/out/bc`, which takes about two minutes.
- Everyone marches with one clip; no fighting, falling or running.
- The far shadow map is redrawn only when the camera has moved far enough.
