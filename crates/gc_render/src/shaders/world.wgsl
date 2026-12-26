// World shaders: terrain, regiment boxes and soldiers, lit by the sun (with
// its shadow map) and the sky, in linear HDR. post.wgsl adds the glow and
// tone-maps the result for the screen.
//
// Neither pipeline uses a vertex buffer for geometry: terrain vertices are
// generated from the vertex index over a shared chunk grid, and heights come
// from an R16Uint heightmap; regiment boxes are generated from the vertex index.
// Only per-instance data (chunk coords and level of detail, regiment
// transforms) is uploaded.

struct Globals {
    view_proj: mat4x4<f32>,
    // xyz: the eye, w: how hard it rains now (0 to 1)
    camera_pos: vec4<f32>,
    // xyz: direction toward the sun (normalised) or, at night, the moon, w: 1
    // when it is the moon
    sun_dir: vec4<f32>,
    // x: heightmap samples per tile, y: height of the max u16 value in tiles,
    // z: tiles per chunk side, w: quads per chunk side at level 0
    map: vec4<f32>,
    // rgb: fog colour, a: fog density
    fog: vec4<f32>,
    // x: water level in tiles, y: time in seconds, z: the effects clock,
    // w: how soaked the ground is (rain that has fallen)
    misc: vec4<f32>,
    // World to the sun's shadow map (x, y in [-1, 1], z the depth).
    sun_view_proj: mat4x4<f32>,
    // x: how far to push the lookup out along the surface normal (tiles),
    // y: 1 with shadows on, z: where shadows start fading toward the map's
    // edge (`SHADOW_FADE` in shadows.rs), w: see `finer`
    shadow: vec4<f32>,
    // The camera's view backwards, for the sky.
    inv_view_proj: mat4x4<f32>,
    // The `Look` (look.rs). rgb: the sun's light (HDR), a: how much
    // leaves and grass glow with the sun behind them
    sun_color: vec4<f32>,
    // rgb: light from the sky, a: rim light on soldiers and buildings
    sky_ambient: vec4<f32>,
    // rgb: light from the ground, a: how dark cloud shadows are
    ground_ambient: vec4<f32>,
    // rgb: air colour toward the sun (HDR), a: how dry the grass is
    // (`Look::dry`)
    haze: vec4<f32>,
    // x: how quickly the air thins with height, y: ground occlusion strength,
    // z: how thick the air is at the camera, relative to sea level
    // (exp(-x * camera height)), w: how far the woods have turned
    // (`Look::autumn`)
    air: vec4<f32>,
    // rgb: the sky overhead, a: how frozen the water is (`Look::ice`)
    sky_top: vec4<f32>,
    // rgb: the sky at the horizon, a: how much lightning lights it now
    sky_horizon: vec4<f32>,
    // x: how many point lights (lights.rs), y: how much snow lies on the
    // ground (`Look::snow`), z: how many stars show, w: how much of the sky
    // is cloud (`Look::stars`, `Look::cloud`)
    light_meta: vec4<f32>,
    // For each light: xyz position and w radius, then rgb colour (HDR) and
    // w its flicker seed. `2 * MAX_LIGHTS` vectors.
    lights: array<vec4<f32>, 48>,
    // x: the quality tier (0 standard, 1 High, 2 Ultra), y: 1 under Clarity
    // (quality.rs), zw: the corner of the contact field's square, in tiles
    // (contact.rs).
    quality: vec4<f32>,
    // xy: the wind's direction and strength in tiles a second (x east, y
    // south), z: its speed.
    wind: vec4<f32>,
    // x: how far a flood or the melt has raised the water over the map's
    // line, in tiles (zero in a dry summer); y: the highest the water stands
    // anywhere; z: 1 for Ultra's relief from the textures' heights, 0 with
    // the dev switch off, w: the world image's height over 720 lines
    // (both world_ultra.wgsl's relief).
    ext: vec4<f32>,
//#if high
    // x: how many of Ultra's extras the governor has shed (0 to 9, in the
    // order of quality.rs's SHED_ORDER), y: the ceiling on a world colour (HDR
    // scale; 0 for none), z: how thick the mist on the water is (0 to 1),
    // w: how many lights there are in all (`lights_extra`).
    fx: vec4<f32>,
    // The lights past the first 24, for Ultra (the same pairs as `lights`);
    // `fx.w` counts them all.
    lights_extra: array<vec4<f32>, 32>,
    // The ground marks (trample.rs): xy the window's corner in tiles, z the
    // share of them drawn (0 off, 1 on, a half under Clarity), w 1 with Full
    // blood (blood is red) and 0 without (a dark stain in the soil).
    marks: vec4<f32>,
    // Which lights reach where (`lights::cells`): xy the grid's corner in
    // tiles, zw its cells per tile; then two words of bits a cell.
    light_area: vec4<f32>,
    light_cells: array<vec4<u32>, 128>,
    // The Gut Fog's banks (`Renderer::set_gut_fog`): xy the middle, z the
    // reach, w the ground's height there, in tiles; a reach of 0 for none.
    gut: array<vec4<f32>, 4>,
//#endif
};

// Every lit varying a fragment shader reads is `@interpolate(perspective,
// centroid)` (flat ones aside). With multisampling a pixel on the edge of a
// thin triangle is otherwise shaded at a point outside it, where a normal or
// a position can be extrapolated to nonsense or not-a-number, and the glow
// would spread that over the screen. Keep to this for any new varying.

// The prevailing wind blows toward this direction (x east, y south).
const WIND_DIR = vec2<f32>(0.8, 0.6);

// The selection highlight's strength. It is added before tone mapping,
// which flattens it, so it is twice what it was when added after.
const HIGHLIGHT: f32 = 1.6;

// A highlight of 255 (`GHOST_HIGHLIGHT`) colours the model in its team
// colour alone, for `fs_ghost`: a building about to be placed.
const GHOST_FROM: f32 = 254.5 / 255.0;
// A highlight of 254 (`BEACON_HIGHLIGHT`): the team parts give off the team
// colour, as brightly as the tone byte says, and there is no highlight.
const BEACON_FROM: f32 = 253.5 / 255.0;
// The light a beacon's team parts give off at its brightest, in the team
// colour's hue: a dim team colour shines as brightly as a pale one.
const BEACON_LIGHT: f32 = 2.4;
// Added to a textured beacon's brightness (0 to 1) where the tone travels, so
// that it can't be taken for a tone (-1 to 1).
const BEACON_TONE: f32 = 2.0;

fn is_beacon(highlight: f32) -> bool {
    return highlight >= BEACON_FROM && highlight < GHOST_FROM;
}

// The light a beacon's team parts give off, `lit` from 0 to 1 (`team`, the
// team colour, linear).
fn beacon_light(team: vec3<f32>, lit: f32) -> vec3<f32> {
    let most = max(team.r, max(team.g, team.b));
    return team / max(most, 0.05) * lit * BEACON_LIGHT;
}

// A ghost's colour at a pixel (`fs_ghost`): every other pixel is left out, so the ground
// and what stands behind show through without sorting, and the rest is
// `tint`, brighter on the tops and the edges so the outline reads.
fn ghost_shade(clip: vec4<f32>, n: vec3<f32>, world: vec3<f32>, tint: vec3<f32>) -> vec4<f32> {
    let p = vec2<u32>(clip.xy);
    if ((p.x + p.y) & 1u) == 1u {
        discard;
    }
    let v = normalize(g.camera_pos.xyz - world);
    let edge = 1.0 - abs(dot(n, v));
    let up = 0.55 + 0.45 * max(n.y, 0.0);
    return vec4<f32>(tint * (0.45 * up + 1.2 * edge * edge), 1.0);
}

@group(0) @binding(0) var<uniform> g: Globals;

// A texture coordinate's derivatives are taken times this: textures are read
// as finely as the frames gathered over time show them, not as the smaller
// frame drawn would (1 when no frames are gathered).
fn finer() -> f32 {
    return g.shadow.w;
}
@group(0) @binding(1) var heightmap: texture_2d<u32>;
@group(0) @binding(2) var shadow_map: texture_depth_2d;
@group(0) @binding(3) var shadow_sampler: sampler_comparison;
// Fog of war: one texel per tile, 1 in view, about 0.55 seen before, about
// 0.2 never seen. All 1 when the match has no fog.
@group(0) @binding(4) var fog_map: texture_2d<f32>;
// Linear: soft fog edges, the ground tint blended between texels, and the
// ground occlusion.
@group(0) @binding(5) var soft_sampler: sampler;
// The grass colour by the land it grows in (sRGB, alpha 1 where the map has
// lands), a texel per few tiles over the whole map; one clear texel if not.
@group(0) @binding(6) var ground_tint: texture_2d<f32>;
// Rock035, mipmapped (rock_textures in lib.rs): rgb albedo (sRGB, decoded on
// read) with the roughness in alpha, and the OpenGL tangent-space normal.
@group(0) @binding(7) var rock_color: texture_2d<f32>;
@group(0) @binding(8) var rock_normal: texture_2d<f32>;
// Repeating, anisotropic.
@group(0) @binding(9) var rock_sampler: sampler;
// Cliffs, a texel per half tile: 0 on and around every cell soldiers can
// stand on, rising to 1 three cells into ground too steep to climb (set_terrain
// builds it from gc_map's cliff cells). Relief is weighted by it.
@group(0) @binding(10) var cliff_mask: texture_2d<f32>;
// Ground occlusion, a texel per tile baked from the heights (look.rs): 1 on
// open ground, less in valleys and at the foot of slopes.
@group(0) @binding(11) var ground_occlusion: texture_2d<f32>;
// Grass001 (layer 0) and Ground054 (layer 1), mipmapped (ground.rs): rgb
// albedo (sRGB, decoded on read), and the OpenGL tangent-space normals. They
// share rock_sampler.
@group(0) @binding(12) var ground_color: texture_2d_array<f32>;
@group(0) @binding(13) var ground_normal: texture_2d_array<f32>;
// The same for scenery (scenery.wgsl): Bark001 (layer 0), Bark014 (1) and
// Moss002 (2).
@group(0) @binding(14) var scenery_color: texture_2d_array<f32>;
@group(0) @binding(15) var scenery_normal: texture_2d_array<f32>;
// Where a faction's land has spread over the ground (Renderer::set_land), one
// texel a tile: r how much of it is covered, g whose (a `LAND_*` kind), b the
// distance to its nearest source in quarter tiles.
@group(0) @binding(16) var land_map: texture_2d<f32>;
// How the ground has been marked (Renderer::set_scars), one texel a tile: r
// felled, g scorched, b worn by marching and fighting, a soaked to mud by rain.
@group(0) @binding(17) var scar_map: texture_2d<f32>;
// How each tile's ground looks (Terrain::look), one texel a tile: rgb multiplies
// the grass (128 leaves it), a is the `GROUND_*` pattern drawn over it.
@group(0) @binding(18) var ground_look: texture_2d<f32>;
// How far the water stands over the water line, one texel a tile, in tiles:
// r the tile's own level on highland lakes and rivers (Terrain::water_levels)
// with how far the rivers raise it (Renderer::set_river_water), g its own
// level alone. Read without a sampler, so every stage can (soldiers are
// stood in a compute pass).
@group(0) @binding(19) var river_map: texture_2d<f32>;
// The ground's slope at each height sample: the height a sample before less
// the one after, across and down, in tiles (`ground_slopes` in lib.rs).
// Filtered, it gives the smooth ground's normal from one sample.
@group(0) @binding(20) var ground_slope: texture_2d<f32>;
// What the water's looks need from the map, a texel a tile (water_data.rs):
// r how steeply the water's own level falls (white water), gb the current
// there as a vector, a the distance to the nearest dry tile. Filtered.
@group(0) @binding(21) var water_data: texture_2d<f32>;
// What the ground's colour follows beyond height, a texel a tile (ecology.rs):
// r moisture, g sun exposure, b the trees' canopy (and in
// its lowest bit a ditch), a how dry the grass is.
@group(0) @binding(22) var ecology: texture_2d<f32>;
// How much of the sky the trees, rocks and buildings near the camera leave
// open, 2 texels a tile, 1 for all of it (contact.rs).
@group(0) @binding(23) var contact_field: texture_2d<f32>;

//#if high
// The ground's memory of fights (trample.rs): r how deep the earth is trodden
// and rutted, g blood, b scorch, a how fresh. A toroidal map of 128 tiles that
// follows the camera: a tile is at `xz / 128` wrapped, read with the repeating
// rock sampler, and nothing is drawn outside the window `g.marks.xy`.
@group(0) @binding(24) var trample_map: texture_2d<f32>;

//#endif
// The land past the map's edge is the map's own seen in a mirror (beyond.rs):
// what is looked up out there is read where the mirror shows it. The filtered
// maps do it by themselves (`soft_sampler` mirrors); `fold` does it for a
// place read texel by texel, and `fold_tile` for a tile.
fn map_tiles() -> f32 {
    return f32(textureDimensions(heightmap).x - 1u) / g.map.x;
}

fn fold(xz: vec2<f32>) -> vec2<f32> {
    let tiles = map_tiles();
    let q = abs(xz);
    return select(q, 2.0 * tiles - q, q > vec2<f32>(tiles));
}

fn fold_tile(p: vec2<i32>, size: vec2<i32>) -> vec2<i32> {
    let q = select(p, -1 - p, p < vec2<i32>(0));
    return clamp(select(q, 2 * size - 1 - q, q >= size), vec2<i32>(0), size - 1);
}

// Which way, east and south, `xz` is off the map.
fn off_map(xz: vec2<f32>) -> vec2<bool> {
    return (xz < vec2<f32>(0.0)) | (xz > vec2<f32>(map_tiles()));
}

// Tiles past the map's edge at `xz`, 0 on the map.
fn beyond(xz: vec2<f32>) -> f32 {
    let out = max(max(-xz, xz - map_tiles()), vec2<f32>(0.0));
    return max(out.x, out.y);
}

// The faction land map at `xz`. A land by the edge does not go on past it.
fn land_at(xz: vec2<f32>) -> vec4<f32> {
    let land = textureSampleLevel(land_map, soft_sampler, xz / f32(textureDimensions(land_map).x), 0.0);
    return land * vec4<f32>(1.0 - smoothstep(0.0, 3.0, beyond(xz)), 1.0, 1.0, 1.0);
}

// How much of the land past the map's edge the air has taken at `xz`: all of
// it by the time the land ends, so there is no end to see.
fn far_land(xz: vec2<f32>) -> f32 {
    // (A small map is seen in the mirror once: `reach` in beyond.rs.)
    let reach = min(LAND_BEYOND, map_tiles());
    return smoothstep(0.05 * reach, 0.94 * reach, beyond(xz));
}

fn river_texel(p: vec2<i32>) -> vec2<f32> {
    let size = vec2<i32>(textureDimensions(river_map));
    return textureLoad(river_map, clamp(p, vec2<i32>(0, 0), size - vec2<i32>(1, 1)), 0).rg;
}

// The river map at `xz`, eased between tile centres.
fn river_at(xz: vec2<f32>) -> vec2<f32> {
    let s = fold(xz) - vec2<f32>(0.5);
    let i = vec2<i32>(floor(s));
    let f = fract(s);
    return mix(
        mix(river_texel(i), river_texel(i + vec2<i32>(1, 0)), f.x),
        mix(river_texel(i + vec2<i32>(0, 1)), river_texel(i + vec2<i32>(1, 1)), f.x),
        f.y,
    );
}

// What the map baked about the water at `xz`, eased between tile centres
// (water_data.rs).
fn water_data_at(xz: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(water_data));
    let d = textureSampleLevel(water_data, soft_sampler, xz / size, 0.0);
    // The current runs on across the map's edge, and in the mirror's banks.
    return vec4<f32>(d.r, select(d.gb, 1.0 - d.gb, off_map(xz).yx), d.a);
}

// The tile fall that fills the red byte, tiles, and the current that fills
// the green and blue ones, tiles a second (the same numbers water_data.rs
// bakes with).
const FALL_SCALE: f32 = 0.5;
const FLOW_SCALE: f32 = 0.4;
// The distance to the shore the alpha byte holds, in tiles.
const SHORE_REACH: f32 = 32.0;

// How steeply the water's own level falls at `xz`, in tiles a tile, between
// water on both sides: high at a highland river's falls, nothing where a
// swollen river's rise slopes or where the level steps down over a bank.
// Baked a tile for High and Ultra (it was worked out here, with thirty-two
// loads a pixel).
fn water_fall(xz: vec2<f32>) -> f32 {
    return water_data_at(xz).r * FALL_SCALE;
}

// The same, worked out from the live river map and water line, as the
// standard looks (Battery and Balanced) always have: the bake is made once
// at load, and these draw the picture they drew before, floods and all.
fn water_fall_live(xz: vec2<f32>) -> f32 {
    var fall = 0.0;
    for (var k = 0; k < 2; k++) {
        let d = select(vec2<f32>(0.0, 0.5), vec2<f32>(0.5, 0.0), k == 0);
        let a = river_at(xz + d);
        let b = river_at(xz - d);
        let wet = g.misc.x + a.x > height_at(xz + d) && g.misc.x + b.x > height_at(xz - d);
        fall += select(0.0, abs(a.y - b.y), wet);
    }
    return fall;
}

// The water's surface at `xz`: the water line, raised to the tile's own
// level and where a river is up (eased between tile centres, so it steps
// down where a highland river falls).
fn water_surface(xz: vec2<f32>) -> f32 {
    return g.misc.x + river_at(xz).x;
}

// How far the ground at `xz`, `h0` high, is from the bare soil of a shore to
// grass, 0 to 1. The painted look goes by the height alone; the real one by
// how far it stands over the water, or a low plain would be all beach.
fn off_shore(xz: vec2<f32>, h0: f32) -> f32 {
    if REAL {
        return smoothstep(0.12, 0.75, h0 - water_surface(xz));
    }
    return smoothstep(0.16, 0.26, h0 / g.map.y);
}

fn sample_height(p: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(heightmap));
    return f32(textureLoad(heightmap, clamp(p, vec2<i32>(0, 0), size - vec2<i32>(1, 1)), 0).r) * (g.map.y / 65535.0);
}

// The slope map at `xz` (its own numbers), mirrored past the map's edge.
fn slope_at(xz: vec2<f32>) -> vec2<f32> {
    let size = vec2<f32>(textureDimensions(ground_slope));
    let d = textureSampleLevel(ground_slope, soft_sampler, (fold(xz) * g.map.x + 0.5) / size, 0.0).xy;
    return select(d, -d, off_map(xz));
}

// Bilinear terrain height at a position in tiles (x east, z south).
fn height_at(xz: vec2<f32>) -> f32 {
    let s = fold(xz) * g.map.x;
    let i = vec2<i32>(floor(s));
    let f = fract(s);
    let h00 = sample_height(i);
    let h10 = sample_height(i + vec2<i32>(1, 0));
    let h01 = sample_height(i + vec2<i32>(0, 1));
    let h11 = sample_height(i + vec2<i32>(1, 1));
    return mix(mix(h00, h10, f.x), mix(h01, h11, f.x), f.y);
}

// The height of the ripples at `q`: two layers of noise drifting apart.
fn ripple(q: vec2<f32>, t: f32) -> f32 {
    return vnoise(q) + 0.5 * vnoise(q * 2.3 - vec2<f32>(t * 0.5, 0.0));
}

// The surface of water at `xz`: gentle ripples drifting with time, flatter
// the farther away (`calm` is 1 up close, toward 0 far off).
fn water_normal(xz: vec2<f32>, t: f32, calm: f32, drift: vec2<f32>) -> vec3<f32> {
    let e = 0.15;
    let q = xz * 2.2 + vec2<f32>(t * drift.x, t * drift.y);
    let h = ripple(q, t);
    let hx = ripple(q + vec2<f32>(e, 0.0), t);
    let hz = ripple(q + vec2<f32>(0.0, e), t);
    let slope = vec2<f32>(hx - h, hz - h) / e * 0.09 * calm;
    return normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
}

// Dim and drain the colour of ground out of sight. Tile (i, j) is the texel
// at (i, j), so a position in tiles divided by the map size is its uv.
fn seen_at(xz: vec2<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(fog_map));
    return textureSampleLevel(fog_map, soft_sampler, xz / size, 0.0).r;
}

// What is the same for tiles around a place (the bits of calm.rs): how much
// of the ground is in view, its marks, its habitat. There, a lookup moved
// aside by noise finds what one in place does, and the noise is left out.
const CALM_FOG: u32 = 1u;
const CALM_MARKS: u32 = 2u;
const CALM_LOOK: u32 = 4u;

struct Here {
    // How much the tile is in view.
    seen: f32,
    calm: u32,
}

fn here_at(xz: vec2<f32>) -> Here {
    let tile = fold_tile(vec2<i32>(floor(xz)), vec2<i32>(textureDimensions(fog_map)));
    let texel = textureLoad(fog_map, tile, 0);
    return Here(texel.r, u32(texel.g * 255.0 + 0.5));
}

fn is_calm(xz: vec2<f32>, what: u32) -> bool {
    return (here_at(xz).calm & what) != 0u;
}

fn veil(c: vec3<f32>, xz: vec2<f32>) -> vec3<f32> {
    // (Not over the air where the land ends, or its end would show.)
    return mix(out_of_play(shrouded(c, xz), xz), c, far_land(xz));
}

// Past the map's edge, where nobody can go, the ground is a shade darker and
// greyer from above, so the edge of play shows; from a man's height it is
// only more land.
fn out_of_play(c: vec3<f32>, xz: vec2<f32>) -> vec3<f32> {
    let out = beyond(xz);
    if out <= 0.0 {
        return c;
    }
    let k = smoothstep(0.0, 1.2, out) * smoothstep(8.0, 40.0, g.camera_pos.y);
    return mix(c, mix(c, vec3<f32>(luma(c)), 0.3) * 0.8, k);
}

// The realistic look's shade is deep, and at dusk or by night a shroud over
// it would be black: ground out of sight keeps a thin cool mist that lifts
// only what is darker than it, the same at every hour. Ground never seen
// keeps less than half of it, so the two still tell apart.
fn out_of_sight_mist(c: vec3<f32>, seen: f32) -> vec3<f32> {
    if !REAL {
        return c;
    }
    let known = mix(0.45, 1.0, smoothstep(0.15, 0.5, seen)) * (1.0 - smoothstep(0.6, 1.0, seen));
    let light = 0.055 * known;
    // Half the ground's own colour, or a wide field of it looks like water.
    let own = clamp(c / (luma(c) + 1e-4), vec3<f32>(0.6), vec3<f32>(1.5));
    let tint = mix(vec3<f32>(0.9, 1.0, 1.1), own, 0.5);
    return c + tint * light * light / (light + luma(c) + 1e-4);
}

fn shrouded(c: vec3<f32>, xz: vec2<f32>) -> vec3<f32> {
//#if high
    if g.quality.x < 0.5 || g.quality.y > 0.5 {
        let seen = seen_at(xz);
        let out = clamp((1.0 - seen) / 0.8, 0.0, 1.0);
        let grey = vec3<f32>(luma(c));
        return out_of_sight_mist(mix(c, grey, out * 0.5) * (0.1 + 0.9 * seen), seen);
    }
    if REAL {
        // Far off, toward the horizon, the air hides more than the shroud:
        // unexplored hills are pale with it, not black.
        let away = smoothstep(60.0, 200.0, distance(xz, g.camera_pos.xz));
        return mix(veil_alive(c, xz), c, away * 0.85);
    }
    return veil_alive(c, xz);
}

// The shroud as High and Ultra draw it, alive: the same steps of light (the
// colour times 1 in view, about 0.59 where seen before and about 0.28 where
// never seen, which is all the player reads), but the edge between them is looked up through a slow warp,
// so it drifts like mist and not a map's cell edge (by at most 0.35 of a
// tile, under the width the fog map's own filtering already softens it by),
// the light of the shrouded ground breathes by a tenth of itself, and where
// what is in view meets what was seen the edge takes a thin rim of the sun's
// colour. Clarity keeps the plain shroud: competitive readability first.
fn veil_alive(c: vec3<f32>, xz: vec2<f32>) -> vec3<f32> {
    let drift = vec2<f32>(g.misc.y * 0.03, -g.misc.y * 0.02);
    let here = here_at(xz);
    var seen = here.seen;
    if (here.calm & CALM_FOG) == 0u {
        var warp = 0.7 * (vec2<f32>(vnoise(xz * 0.35 + drift), vnoise(xz * 0.35 + vec2<f32>(19.0, 7.0) - drift)) - 0.5);
        if REAL {
            // Its fog map is spread softer, so the edge can wander further:
            // long tongues of mist in place of a circle's rim.
            warp += 3.2 * (vec2<f32>(vnoise(xz * 0.13 - drift), vnoise(xz * 0.13 + vec2<f32>(5.0, 31.0) + drift)) - 0.5);
        }
        seen = seen_at(xz + warp);
    }
    let out = clamp((1.0 - seen) / 0.8, 0.0, 1.0);
    let shroud = 1.0 - smoothstep(0.85, 1.0, seen);
    var breath = 0.0;
    if shroud > 0.0 {
        breath = (vnoise(xz * 0.11 + drift * 2.0) - 0.5) * 0.2 * shroud;
    }
    // (Real shade is deep already: a shroud as dark over it would be black.)
    let least = select(0.1, 0.3, REAL);
    let dark = 1.0 - min((least + (1.0 - least) * seen) * (1.0 + breath), 1.0);
    // The rim: where `seen` crosses between the two ends of the edge.
    let rim = exp(-pow((seen - 0.78) / 0.09, 2.0)) * clamp(luma(g.sun_color.rgb), 0.0, 1.0);
    let warm = g.sun_color.rgb / max(luma(g.sun_color.rgb), 0.05);
    let tinted = mix(c, c * clamp(warm, vec3<f32>(0.6), vec3<f32>(1.5)), rim * 0.55);
    let grey = vec3<f32>(luma(tinted));
    return out_of_sight_mist(mix(tinted, grey, out * 0.5) * (1.0 - dark), seen);
//#else
    let seen = seen_at(xz);
    let out = clamp((1.0 - seen) / 0.8, 0.0, 1.0);
    let grey = vec3<f32>(luma(c));
    return out_of_sight_mist(mix(c, grey, out * 0.5) * (0.1 + 0.9 * seen), seen);
//#endif
}

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

// Smooth value noise, for painterly colour variation without visible cells.
fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    // `hash2` of the four corners (west and east in x and y, and so in z and
    // w a row south), what they share worked out once.
    let x = fract(vec2<f32>(i.x, i.x + 1.0) * 0.1031);
    let y = fract(vec2<f32>(i.y, i.y + 1.0) * 0.1030);
    let s = x.xyxy * (y.xxyy + 33.33) + y.xxyy * (x.xyxy + 33.33);
    let r = x.xyxy + s;
    let h = fract((r + (y.xxyy + s)) * r);
    return mix(mix(h.x, h.y, u.x), mix(h.z, h.w, u.x), u.y);
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(c, vec3<f32>(2.2));
}

// A linear colour's brightness (Rec. 709).
fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// Dry grass: summer's straw and winter's dead grass (linear).
const STRAW = vec3<f32>(0.325, 0.237, 0.056);

fn ambient_light(n: vec3<f32>) -> vec3<f32> {
//#if high
    let hemisphere = mix(g.ground_ambient.rgb, g.sky_ambient.rgb, n.y * 0.5 + 0.5);
    if g.quality.x < 0.5 {
        return hemisphere;
    }
    return hemisphere + sky_directional(n);
}

// High and Ultra: the light of the sky is not the same from every side. Two
// terms that average to nothing over the sphere of directions, so the
// average ambient light is today's two constants (the six looks and the F10
// panel keep their meaning) and only its distribution moves:
//   a band round the horizon, which takes the horizon sky's colour (the
//   amber of a low sun, the grey of a front) where a hemisphere's blend has
//   only the zenith's;
//   a lean toward the sun: a surface turned to it takes more, and warmer,
//   light from the sky near the sun, one turned away less, and cooler.
// (1 - y^2 averages 2/3 over the sphere; x or z of a unit vector, 0.)
const SKY_BAND: f32 = 0.5;
const SKY_LEAN: f32 = 0.22;
fn sky_directional(n: vec3<f32>) -> vec3<f32> {
    let mean = (g.sky_ambient.rgb + g.ground_ambient.rgb) * 0.5;
    let horizon = g.sky_horizon.rgb / max(luma(g.sky_horizon.rgb), 1e-3);
    let band = (1.0 - n.y * n.y) - 0.6666667;
    let sun = g.sun_dir.xyz;
    let lean = dot(n, vec3<f32>(sun.x, 0.0, sun.z));
    let lit = clamp(luma(g.sun_color.rgb), 0.0, 1.0);
    let warm = g.sun_color.rgb / max(luma(g.sun_color.rgb), 1e-3);
    let d = mean * (horizon - 1.0) * (SKY_BAND * band)
        + mean * (1.0 + (warm - 1.0) * 1.5) * (SKY_LEAN * lit * lean);
    return max(d, -hemisphere_floor(n));
}

// What the directional terms may take away at most: they never darken a
// surface by more than the hemisphere gives it.
fn hemisphere_floor(n: vec3<f32>) -> vec3<f32> {
    return mix(g.ground_ambient.rgb, g.sky_ambient.rgb, n.y * 0.5 + 0.5) * 0.6;
}

// Ultra: light the ground sends up to the sides and undersides of things
// stands in the land's colour (a meadow's green, the waste's red) at the
// ground's brightness: only the hue of the ambient light moves.
fn ground_bounce(world: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    if g.quality.x < 1.5 || g.fx.x > 8.5 || textureDimensions(ground_tint).x <= 1u {
        return vec3<f32>(0.0);
    }
    let tiles = f32(textureDimensions(heightmap).x - 1u) / g.map.x;
    let tint = textureSampleLevel(ground_tint, soft_sampler, world.xz / tiles, 0.0);
    let land = srgb_to_linear(tint.rgb);
    let hue = clamp(land / max(luma(land), 0.02), vec3<f32>(0.6), vec3<f32>(1.6));
    let toward = clamp(0.5 - 0.5 * n.y, 0.0, 1.0);
    return g.ground_ambient.rgb * (hue - 1.0) * (0.7 * tint.a * toward);
//#else
    return mix(g.ground_ambient.rgb, g.sky_ambient.rgb, n.y * 0.5 + 0.5);
//#endif
}

// How much of the way to the air's colour a point is, 0 to 1. The air is
// thick low down and thin on the hills (its density falls off with height,
// integrated along the view ray).
fn air_amount(world: vec3<f32>, dist: f32) -> f32 {
    let k = max(g.air.x, 1e-4);
    let dy = world.y - g.camera_pos.y;
    var along = 1.0;
    if abs(dy) > 0.01 {
        along = (1.0 - exp(-k * dy)) / (k * dy);
    }
    return clamp(1.0 - exp(-dist * g.fog.a * g.air.z * along), 0.0, 1.0);
}

//#if high
// Mist that lies on the low ground (High and Ultra): thick at dawn and dusk
// and after rain (`g.fx.z`, from the game's atmosphere), in a layer a couple
// of tiles deep over the water line that thins exponentially upward, so it
// fills the valleys and river bottoms and leaves the rises clear, and stronger
// where the ground holds water (the ecology bake's moisture, red), so it lies
// along rivers and over fens and not over every low field. It drifts in
// patches with the wind. The air it adds along the view ray is worked out
// the way `air_amount` does it, from the eye's height and the point's. It
// never takes more than `BANK_MOST` of a colour (less where the mist is thin,
// by the mist's share of it), so what stands in a bank is still seen. The ecology bake is read in the vertex stage too (particles).
const BANK_DEPTH: f32 = 2.6;
const BANK_DENSITY: f32 = 0.5;
const BANK_MOST: f32 = 0.5;
fn fog_bank(world: vec3<f32>, dist: f32) -> f32 {
    let mist = g.fx.z;
    if mist <= 0.01 {
        return 0.0;
    }
    let k = 1.0 / BANK_DEPTH;
    let base = g.misc.x;
    let a = max(g.camera_pos.y - base, 0.0);
    let b = max(world.y - base, 0.0);
    var along = exp(-k * b);
    let d = a - b;
    if abs(d) > 0.05 {
        along = (exp(-k * b) - exp(-k * a)) / (k * d);
    }
    let moist = textureSampleLevel(ecology, soft_sampler, world.xz / f32(textureDimensions(ecology).x), 0.0).r;
    let wet = smoothstep(0.12, 0.7, moist);
    let drift = g.wind.xy * (g.misc.y * 0.6);
    let p = world.xz * 0.045 - drift;
    let n = vnoise(p) * 0.65 + vnoise(p * 2.3 + vec2<f32>(7.0, 3.0) - drift * 0.5) * 0.35;
    let clump = smoothstep(0.3, 0.75, n);
    let tau = BANK_DENSITY * mist * wet * clump * dist * along;
    // The depth along the ray grows with the distance, so at strategy
    // distances any mist would reach the cap: the cap is the mist's own
    // share of `BANK_MOST` (a third of dawn's at golden hour, not nearly all
    // of it), and the bank is seen through, never over, the units in it.
    return min(1.0 - exp(-tau), BANK_MOST * mist);
}

// The Gut Fog, which the painted look draws as puffs (weather.wgsl has the
// realistic look's).
fn gut_fog(c: vec3<f32>, world: vec3<f32>, dist: f32) -> vec3<f32> {
    return c;
}

//#endif
// The air's colour toward `d` where `far` of the land is lost in it: the
// sky's own at the horizon, or the land would end in a band of another colour
// (`fs_sky` turns to the air's colour the same way farther down).
fn far_air(air: vec3<f32>, d: vec3<f32>, far: f32) -> vec3<f32> {
    let k = far * smoothstep(-0.25, -0.02, d.y);
    if k <= 0.0 {
        return air;
    }
    return mix(air, sky_color(normalize(vec3<f32>(d.x, max(d.y, 0.0), d.z)), false), k);
}

// Fade lit colour into the air, which is warmer toward the sun. Its colours
// are in the HDR scale.
fn finish(c: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let to = world - g.camera_pos.xyz;
    let dist = length(to);
    let facing = max(dot(to / max(dist, 1e-3), g.sun_dir.xyz), 0.0);
    let f2 = facing * facing;
    let f4 = f2 * f2;
    let toward = 0.8 * f4 * f4;
//#if high
    var amount = air_amount(world, dist);
    if g.quality.x > 0.5 {
        amount = 1.0 - (1.0 - amount) * (1.0 - fog_bank(world, dist));
    }
    let far = far_land(world.xz);
    amount = max(amount, far);
    let out = mix(gut_fog(c, world, dist), far_air(mix(g.fog.rgb, g.haze.rgb, toward), to / max(dist, 1e-3), far), amount);
    // No world colour past the ceiling before the samples are averaged: one
    // blazing sample would drag its whole pixel to white (docs/30:55). A
    // Globals value, so a display with more headroom can raise it.
    if g.fx.y > 0.0 {
        return min(out, vec3<f32>(g.fx.y));
    }
    return out;
//#else
    let far = far_land(world.xz);
    return mix(c, far_air(mix(g.fog.rgb, g.haze.rgb, toward), to / max(dist, 1e-3), far), max(air_amount(world, dist), far));
//#endif
}

// How hard the wind leans on whatever stands at `xz` right now (0.15 to
// 1): slow patches of stronger wind roll across the map with a travelling
// swell inside them. The scenery's `gust` (scenery.wgsl) sways its vertices
// by this, and the meadow's bands (`meadow_bands`) are drawn from the same
// numbers, so they lie where the blades lean.
fn gust_lean(xz: vec2<f32>) -> f32 {
    let t = g.misc.y;
    let along = dot(xz, WIND_DIR);
    let patches = vnoise(xz * 0.035 - WIND_DIR * t * 0.9);
    let swell = 0.5 + 0.5 * sin(along * 0.45 - t * 1.4);
    return 0.15 + patches * (0.35 + 0.5 * swell);
}

// Soft cloud shadows drifting over the land.
fn clouds(xz: vec2<f32>) -> f32 {
    if g.ground_ambient.a <= 0.0 {
        return 1.0;
    }
    let p = xz * 0.018 + vec2<f32>(0.9, 0.35) * g.misc.y * 0.02;
    let n = vnoise(p) * 0.6 + vnoise(p * 2.3 + vec2<f32>(5.0, 1.0)) * 0.3 + vnoise(p * 5.1) * 0.1;
    return 1.0 - g.ground_ambient.a * smoothstep(0.45, 0.68, n);
}

// A back-light rim that lifts figures off the ground: strongest where the
// sun is behind the figure.
fn rim(n: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let v = normalize(g.camera_pos.xyz - world);
    let edge = 1.0 - max(dot(n, v), 0.0);
    let f = edge * edge * edge;
    let back = 0.35 + 0.65 * max(dot(-v, g.sun_dir.xyz), 0.0);
    let edged = (g.sun_color.rgb * back * 0.6 + g.sky_ambient.rgb) * f * g.sky_ambient.a;
    if REAL {
        // Light thrown back by the bright ground, on the sides that hard sun
        // leaves dark: a commander must read them against the grass.
        return edged + ambient_light(n) * 0.35 + g.sun_color.rgb * (0.03 * (1.0 - 0.6 * n.y));
    }
    return edged;
}

// How much sunlight reaches a surface: 0 in shadow, 1 in full sun. Eight
// filtered taps soften the edge over about three shadow texels, and the
// shadow fades out at the edge of the area the map covers.
fn sunlight_taps(world: vec3<f32>, n: vec3<f32>, taps: u32) -> f32 {
    if g.shadow.y < 0.5 {
        return clouds(world.xz);
    }
    let c = g.sun_view_proj * vec4<f32>(world + n * g.shadow.x, 1.0);
    let edge = max(abs(c.x), abs(c.y));
    if edge >= 1.0 || c.z >= 1.0 {
        return clouds(world.xz);
    }
    let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    // Eight filtered taps spread over a disc about three texels across
    // give a soft edge (a fixed pattern, so a moving shadow does not
    // crawl). Light that only tints (a glow, a particle) takes the one tap
    // in the middle.
    var lit = 0.0;
    if taps == 1u {
        lit = textureSampleCompareLevel(shadow_map, shadow_sampler, uv, c.z);
    } else {
        let reach = SHADOW_SOFTNESS / f32(textureDimensions(shadow_map).x);
        for (var i = 0u; i < 8u; i++) {
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + SHADOW_SPIRAL[i] * reach, c.z);
        }
        lit *= 0.125;
    }
    return mix(lit, 1.0, smoothstep(g.shadow.z, 1.0, edge)) * clouds(world.xz);
}

// The radius of the shadow's soft edge, in shadow-map texels, and eight
// points spread evenly over the unit disc (a sunflower spiral).
const SHADOW_SOFTNESS: f32 = 1.6;
const SHADOW_SPIRAL = array<vec2<f32>, 8>(
    vec2<f32>(0.2500, 0.0000),
    vec2<f32>(-0.3193, 0.2925),
    vec2<f32>(0.0489, -0.5569),
    vec2<f32>(0.4024, 0.5249),
    vec2<f32>(-0.7385, -0.1306),
    vec2<f32>(0.6996, -0.4450),
    vec2<f32>(-0.2340, 0.8705),
    vec2<f32>(-0.4463, -0.8593)
);

// Sunlight with the full soft edge, and with one filtered tap.
fn sunlight(world: vec3<f32>, n: vec3<f32>) -> f32 {
    return sunlight_taps(world, n, 8u);
}

fn sunlight_soft(world: vec3<f32>, n: vec3<f32>) -> f32 {
    return sunlight_taps(world, n, 1u);
}

// Direct sunlight on a surface facing `n`: the cosine term, shadowed.
fn sun_ndl(n: vec3<f32>, world: vec3<f32>) -> f32 {
    let ndl = max(dot(n, g.sun_dir.xyz), 0.0);
    if ndl > 0.0 {
        return ndl * sunlight(world, n);
    }
    return 0.0;
}

//#if high
// The lights that may reach a point, a bit for each: its cell of the grid.
fn lights_at(xz: vec2<f32>) -> vec2<u32> {
    let c = (xz - g.light_area.xy) * g.light_area.zw;
    if g.fx.w < 0.5 || any(c < vec2<f32>(0.0)) || any(c >= vec2<f32>(16.0)) {
        return vec2<u32>(0u);
    }
    let i = u32(c.y) * 16u + u32(c.x);
    let two = g.light_cells[i >> 1u];
    return select(two.xy, two.zw, (i & 1u) == 1u);
}

//#endif
// Light from the lamps, torches and fires round a point (the Rust side picks
// the nearest few; none in daylight). A soft wrapped diffuse so a surface
// edge-on to a lamp still takes some, a smooth fall to nothing at the
// light's radius, and a small flicker. Not shadowed.
fn local_lights(world: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
//#if high
    var near = lights_at(world.xz);
    while (near.x | near.y) != 0u {
        var i: u32;
        if near.x != 0u {
            i = countTrailingZeros(near.x);
            near.x &= near.x - 1u;
        } else {
            i = 32u + countTrailingZeros(near.y);
            near.y &= near.y - 1u;
        }
        var at: vec4<f32>;
        var tint: vec4<f32>;
        if i < 24u {
            at = g.lights[2u * i];
            tint = g.lights[2u * i + 1u];
        } else {
            at = g.lights_extra[2u * (i - 24u)];
            tint = g.lights_extra[2u * (i - 24u) + 1u];
        }
//#else
    let count = u32(g.light_meta.x);
    for (var i = 0u; i < count; i++) {
        let at = g.lights[2u * i];
        let tint = g.lights[2u * i + 1u];
//#endif
        let d = at.xyz - world;
        let dist2 = dot(d, d);
        if dist2 >= at.w * at.w {
            continue;
        }
        let dist = sqrt(dist2);
        let reach = 1.0 - dist / at.w;
        let facing = clamp(dot(n, d / max(dist, 1e-3)) * 0.6 + 0.4, 0.0, 1.0);
        let flicker = 0.9 + 0.1 * sin(g.misc.y * (7.0 + tint.w * 0.04) + tint.w * 3.1);
        sum += tint.rgb * (facing * reach * reach * flicker);
    }
    return sum;
}

// How soaked a surface facing `n` is: the sky's wetness (`misc.w`, from rain
// that has been falling or fell lately), most on what faces up (rain lands
// there and pools), a little less on walls and least on undersides. The ground has
// its own, finer wet (the `soaked` block of `fs_terrain`).
fn drench(n: vec3<f32>) -> f32 {
    return g.misc.w * (0.6 + 0.4 * clamp(n.y, -0.75, 1.0));
}

// How much darker wet cloth, wood, leaves and stone are than dry, at most.
const WET_DARK: f32 = 0.24;

// A model's colour (rgb) and roughness (a) once it is `soaked` (`drench`):
// earth, rope and raw wood drink the rain, so they go darker than cloth and
// never as glossy as wet leather or paint (a sheen would turn them pale). A
// team's own colour keeps half its brightness.
fn soak_model(albedo: vec3<f32>, rough: f32, soaked: f32, team: f32) -> vec4<f32> {
    let porous = smoothstep(0.55, 0.9, rough);
    return vec4<f32>(
        albedo * (1.0 - mix(WET_DARK, 0.52, porous) * soaked * (1.0 - 0.5 * team)),
        mix(rough, mix(min(rough, 0.3), rough * 0.75, porous), soaked * 0.7),
    );
}

// Settled snow's colour (linear), and how much of it lies on a surface facing
// `n`: only on what faces up, and thinner the steeper it is.
const SNOW_ALBEDO = vec3<f32>(0.74, 0.78, 0.86);
// Ice on frozen water (linear).
const ICE_ALBEDO = vec3<f32>(0.485, 0.647, 0.754);
// White water at a fall: churned, a little blue.
const FOAM_ALBEDO = vec3<f32>(0.78, 0.84, 0.86);

// How much of the ground at `xz` lying snow covers (`lying` 0 bare to 1 a
// blanket): patches that grow into a blanket as more lies.
fn snow_blanket(xz: vec2<f32>, lying: f32) -> f32 {
    if lying <= 0.0 {
        return 0.0;
    }
    let edge = mix(1.05, 0.15, lying);
    return smoothstep(edge, edge + 0.12, fbm(xz * 0.35 + vec2<f32>(71.0, 19.0)));
}
// The most snow covers a soldier or a building's top (less than the ground's:
// a team's colour has to stay readable under it).
const SNOW_ON_MODELS: f32 = 0.4;
// And what covers the tops of trees, bushes, rocks and grass.
const SNOW_ON_SCENERY: f32 = 0.7;
// A tile's ground-look alpha byte (Terrain::look): the pattern in its low
// four bits, the snow the Highland keeps on it in its high four. 0 for a
// map with no look.
fn look_byte(tile: vec2<i32>) -> u32 {
    let side = i32(textureDimensions(ground_look).x);
    if side <= 1 {
        return 0u;
    }
    return u32(textureLoad(ground_look, fold_tile(tile, vec2<i32>(side)), 0).a * 255.0 + 0.5);
}
fn look_on(xz: vec2<f32>) -> u32 {
    return look_byte(vec2<i32>(floor(xz)));
}
// Where the habitat at `xz` is looked up: a little aside, by noise, so that
// its borders wander.
fn look_aside(xz: vec2<f32>) -> vec2<f32> {
    if is_calm(xz, CALM_LOOK) {
        return xz;
    }
    return xz + (vec2<f32>(vnoise(xz * 0.3), vnoise(xz * 0.3 + vec2<f32>(23.0, 5.0))) - 0.5) * 2.6
        + (vec2<f32>(vnoise(xz * 1.1), vnoise(xz * 1.1 + vec2<f32>(7.0, 31.0))) - 0.5) * 0.8;
}
// How much snow lies where a look byte is (0 bare to 1 a blanket): the
// weather's, and on the Highland's high ground what it keeps whatever the
// weather, the weather's on top of it.
fn snow_lying(byte: u32) -> f32 {
    let lying = g.light_meta.y;
    let kept = f32(byte >> 4u) / 15.0;
    return min(max(lying, kept) + lying * kept, 1.0);
}
// How much snow settles on a surface facing `n` at `at` (tiles): only on
// what faces up, and thinner the steeper it is.
fn dusting(n: vec3<f32>, at: vec2<f32>) -> f32 {
    return snow_lying(look_on(at)) * smoothstep(0.45, 0.9, n.y);
}

// ------------------------------------------------------- contact occlusion
//
// High and Ultra darken the sky's light, and only that, where trees, rocks,
// bushes and buildings crowd it out (contact.rs fills the field). The ground
// takes it as it is (its height is the drawn one); the scenery takes it
// faded out with its height over its own foot (`model_contact`), so its
// feet sit in it and its top does not. Soldiers, blocks and the textured
// models do not take it (a soldier has its contact quad). The most it
// takes away is `CONTACT_CAP`, half as much under Clarity.

// Tiles a side of the field's square, and the most of the ambient it takes
// (`TILES` and `CAP` of contact.rs).
const CONTACT_TILES: f32 = 256.0;
const CONTACT_CAP: f32 = 0.5;
// The tiles the square's edge fades over (`EDGE` of contact.rs).
const CONTACT_EDGE: f32 = 24.0;

// The ambient light's share left at `xz`: 1 in the open.
fn contact_open(xz: vec2<f32>) -> f32 {
    let uv = (xz - vec2<f32>(g.quality.z, g.quality.w)) / CONTACT_TILES;
    // The square's own edge fades to open over 24 tiles (`EDGE`).
    let inside = smoothstep(0.0, CONTACT_EDGE / CONTACT_TILES, min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y)));
    let open = textureSampleLevel(contact_field, soft_sampler, uv, 0.0).r;
    let share = select(1.0, 0.5, g.quality.y > 0.5);
    return 1.0 - share * (1.0 - max(open, 1.0 - CONTACT_CAP)) * inside;
}

// For ground, whose height is the drawn one.
fn ground_contact(world: vec3<f32>) -> f32 {
    if g.quality.x < 0.5 {
        return 1.0;
    }
    return contact_open(world.xz);
}

// For the scenery: its feet sit in it, and a crown or a bush's top above
// its foot does not. `up` is the height over the model's own foot, which the
// scenery's fragments know (`local.y`), so nothing is read to find the ground.
fn model_contact(world: vec3<f32>, up: f32) -> f32 {
    if g.quality.x < 0.5 {
        return 1.0;
    }
    let open = contact_open(world.xz);
    return mix(open, 1.0, smoothstep(0.08, 0.8, up));
}

// `ao` is the sky light's whole share (the ground's contact too), `emit`
// light the surface gives out on top.
fn shade_ao(albedo: vec3<f32>, n: vec3<f32>, world: vec3<f32>, ao: f32, emit: vec3<f32>) -> vec3<f32> {
    let ndl = sun_ndl(n, world);
//#if high
    return finish(albedo * (g.sun_color.rgb * ndl + (ambient_light(n) + ground_bounce(world, n)) * ao + local_lights(world, n)) + emit, world);
//#else
    return finish(albedo * (g.sun_color.rgb * ndl + ambient_light(n) * ao + local_lights(world, n)) + emit, world);
//#endif
}

//#if high
// `shade_ao` with the sun's share (the cosine term, shadowed) given, for a
// surface that has found its shadow already.
fn shade_ao_sun(albedo: vec3<f32>, n: vec3<f32>, world: vec3<f32>, ao: f32, emit: vec3<f32>, direct: f32) -> vec3<f32> {
    return finish(albedo * (g.sun_color.rgb * direct + (ambient_light(n) + ground_bounce(world, n)) * ao + local_lights(world, n)) + emit, world);
}

//#endif
fn shade(albedo: vec3<f32>, n: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    return shade_ao(albedo, n, world, 1.0, vec3<f32>(0.0));
}

// Textured surfaces: diffuse plus a normalised Blinn-Phong highlight whose
// size follows roughness, metals tinting their highlight by the albedo,
// occlusion darkening the ambient light, and emitted light on top.
fn shade_material(
    albedo: vec3<f32>,
    n: vec3<f32>,
    world: vec3<f32>,
    rough: f32,
    metal: f32,
    ao: f32,
    emit: vec3<f32>,
//#if high
    kernel: f32,
) -> vec3<f32> {
    if g.quality.x > 0.5 {
        return shade_ggx(albedo, n, world, rough, metal, ao, emit, kernel);
    }
//#else
) -> vec3<f32> {
//#endif
    let sun = g.sun_dir.xyz;
    let ndl = sun_ndl(n, world);
    let v = normalize(g.camera_pos.xyz - world);
    let h = normalize(sun + v);
    let power = exp2(11.0 * (1.0 - rough) + 1.0);
    let f0 = mix(vec3<f32>(0.04), albedo, metal);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - max(dot(h, v), 0.0), 5.0);
    let spec = fresnel * pow(max(dot(n, h), 0.0), power) * (power + 8.0) / 25.13;
//#if high
    let ambient = (ambient_light(n) + ground_bounce(world, n)) * ao;
    let diffuse = albedo * (1.0 - metal);
    let c = diffuse * (g.sun_color.rgb * ndl + ambient + local_lights(world, n)) + spec * g.sun_color.rgb * ndl + f0 * ambient * 0.6;
    return finish(c + emit, world);
}

// High and Ultra's textured surfaces (docs/30-cinematic-lighting.md, "Air,
// light and colour"): the sun's highlight is GGX with Smith's visibility (a
// tight core with a long tail, as real metal and varnish have, in place of
// Blinn-Phong's even bell), anti-aliased from how fast the normal turns across
// the pixel so a thin spear's glint does not shimmer; and the sky the surface
// mirrors, which is what a metal is mostly made of, is the analytic sky
// along the reflected ray (its horizon, its zenith and the glow round the sun),
// blurred toward the ambient light by roughness, in place of a flat
// `f0 * ambient * 0.6`. Light is by the mobile split-sum fit (Karis, 2014).
const GGX_MAX: f32 = 16.0;

// The variance of the normal across the pixel (Kaplanyan; Tokuyoshi and
// Kaplanyan). It needs derivatives, so a caller asks for it while control
// flow is uniform and hands the number down: the ground lights itself after
// early returns and per-pixel branches, where a derivative is undefined, and
// passes 0 (its normals are smooth and its detail fades with the mips).
fn normal_kernel(dn: vec3<f32>, dm: vec3<f32>) -> f32 {
    return min(2.0 * 0.25 * (dot(dn, dn) + dot(dm, dm)), 0.18);
}
fn env_brdf(f0: vec3<f32>, rough: f32, ndv: f32) -> vec3<f32> {
    let r = rough * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let a004 = min(r.x * r.x, exp2(-9.28 * ndv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + ab.y;
}

fn sky_probe(r: vec3<f32>, n: vec3<f32>, rough: f32) -> vec3<f32> {
    let sun = g.sun_dir.xyz;
    let up = mix(g.sky_horizon.rgb, g.sky_top.rgb, pow(clamp(r.y, 0.0, 1.0), 0.45))
        + g.sun_color.rgb * (pow(max(dot(r, sun), 0.0), 12.0) * 0.25);
    // Below the horizon a surface sees the ground: the ambient light of the
    // ground, not a second sky.
    let down = g.ground_ambient.rgb * 0.9;
    let probe = mix(down, up, smoothstep(-0.12, 0.22, r.y));
    return mix(probe, ambient_light(n) * 1.1, rough * rough);
}

fn shade_ggx(
    albedo: vec3<f32>,
    n: vec3<f32>,
    world: vec3<f32>,
    rough: f32,
    metal: f32,
    ao: f32,
    emit: vec3<f32>,
    kernel: f32,
) -> vec3<f32> {
    return shade_ggx_sun(albedo, n, world, rough, metal, ao, emit, kernel, sun_ndl(n, world));
}

// `shade_ggx` with the sun's share (the cosine term, shadowed) given.
fn shade_ggx_sun(
    albedo: vec3<f32>,
    n: vec3<f32>,
    world: vec3<f32>,
    rough: f32,
    metal: f32,
    ao: f32,
    emit: vec3<f32>,
    kernel: f32,
    ndl: f32,
) -> vec3<f32> {
    let gloss = gloss_of(albedo, n, world, rough, metal, ao, kernel);
    let ambient = (ambient_light(n) + ground_bounce(world, n)) * ao;
    let diffuse = albedo * (1.0 - metal);
    let c = diffuse * (g.sun_color.rgb * ndl + ambient + local_lights(world, n)) + gloss.spec * g.sun_color.rgb * ndl + gloss.env;
    return finish(c + emit, world);
}

// What a surface mirrors: its highlight, yet to be lit by the sun, and the
// sky.
struct Gloss {
    spec: vec3<f32>,
    env: vec3<f32>,
}

fn gloss_of(albedo: vec3<f32>, n: vec3<f32>, world: vec3<f32>, rough: f32, metal: f32, ao: f32, kernel: f32) -> Gloss {
    let sun = g.sun_dir.xyz;
    let v = normalize(g.camera_pos.xyz - world);
    let h = normalize(sun + v);
    let ndv = max(dot(n, v), 1e-3);
    let ndh = max(dot(n, h), 0.0);
    let vdh = max(dot(v, h), 0.0);
    let geo = max(dot(n, sun), 0.0);
    // `kernel` is the specular anti-aliasing: the variance of the normal
    // across the pixel, which widens the highlight (`normal_kernel`).
    let alpha = max(rough * rough, 0.04);
    let a2 = clamp(alpha * alpha + kernel, 0.0016, 1.0);
    let denom = ndh * ndh * (a2 - 1.0) + 1.0;
    let d = a2 / (3.14159265 * denom * denom);
    let vis = 0.5 / (geo * sqrt(ndv * ndv * (1.0 - a2) + a2) + ndv * sqrt(geo * geo * (1.0 - a2) + a2) + 1e-4);
    let f0 = mix(vec3<f32>(0.04), albedo, metal);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - vdh, 5.0);
    let spec = min(fresnel * (d * vis), vec3<f32>(GGX_MAX));
    let r = reflect(-v, n);
    return Gloss(spec, sky_probe(r, n, rough) * env_brdf(f0, rough, ndv) * ao);
}
//#else
    let ambient = ambient_light(n) * ao;
    let diffuse = albedo * (1.0 - metal);
    let c = diffuse * (g.sun_color.rgb * ndl + ambient + local_lights(world, n)) + spec * g.sun_color.rgb * ndl + f0 * ambient * 0.6;
    return finish(c + emit, world);
}
//#endif

// ---------------------------------------------------------------- relief
//
// The simulation's heightmap draws mountains as straight ramps. Where the
// ground is a cliff no soldier can climb, the renderer adds relief on top:
// crags, spires and uneven crests, and an irregular edge (a horizontal warp
// of the lookup). `cliff_mask` says where: it is built from the same cells
// the simulation's pathfinding blocks for being too steep, and is 0 on every
// other cell, at its border and a cell beyond it, so ground units, buildings
// and scenery stand on (`height_at`, also on the CPU) is untouched. The
// relief is a pure function of the position, the heightmap and the mask,
// so the vertex shader and the per-pixel normal agree, and it only ever
// raises the ground. SMALL_RELIEF, CRAG_RELIEF, SPIRE_RELIEF and WARP come
// from rock.rs, which also bounds the height they can reach (RELIEF_MAX).

// Value noise stretched to use its whole range.
fn nz(p: vec2<f32>) -> f32 {
    return clamp((vnoise(p) - 0.5) * 1.7 + 0.5, 0.0, 1.0);
}

fn fbm(p: vec2<f32>) -> f32 {
    var q = p;
    var a = 0.5;
    var sum = 0.0;
    for (var i = 0; i < 4; i++) {
        sum += a * nz(q);
        q = mat2x2<f32>(1.6, -1.2, 1.2, 1.6) * q + vec2<f32>(7.1, 3.3);
        a *= 0.5;
    }
    return sum / 0.9375;
}

// Sharp-creased noise in 0..1: 1 along ridges, 0 in the creases between.
fn ridged(p: vec2<f32>) -> f32 {
    var q = p;
    var a = 0.6;
    var sum = 0.0;
    for (var i = 0; i < 3; i++) {
        let r = 1.0 - abs(2.0 * nz(q) - 1.0);
        sum += a * r * r;
        q = mat2x2<f32>(1.6, -1.2, 1.2, 1.6) * q + vec2<f32>(3.9, 8.7);
        a *= 0.5;
    }
    return clamp(sum / 0.875, 0.0, 1.0);
}

// How much relief the ground at `xz` gets: 0 off the cliffs, 1 well into
// them. One read.
fn cliff_weight(xz: vec2<f32>) -> f32 {
    let tiles = f32(textureDimensions(cliff_mask).x) * 0.5;
    return smoothstep(0.0, 1.0, textureSampleLevel(cliff_mask, soft_sampler, xz / tiles, 0.0).r);
}

// How much the ground stands above what is around it, from the
// simulation's heights: 0 at a hill's foot, 1 on a mountain, which is
// where peaks grow tall. Only asked where there is relief.
fn mountain_mass(xz: vec2<f32>, h0: f32) -> f32 {
    let r = 8.0;
    let ring = 0.25 * (
        height_at(xz + vec2<f32>(r, 0.0)) + height_at(xz - vec2<f32>(r, 0.0))
        + height_at(xz + vec2<f32>(0.0, r)) + height_at(xz - vec2<f32>(0.0, r))
    );
    return smoothstep(0.8, 3.0, h0 - ring);
}

// The raised parts of the relief before the weight: x small bumps, y crags
// and spires (0..1 each).
fn relief_parts(xz: vec2<f32>) -> vec2<f32> {
    let small = ridged(xz * 0.45 + vec2<f32>(7.3, 1.9));
    let crag = pow(fbm(xz * 0.2 + vec2<f32>(11.0, 5.0)), 1.5);
    let spire = pow(ridged(xz * 0.11 + vec2<f32>(3.7, 9.1)), 3.0);
    return vec2<f32>(small, crag * (CRAG_RELIEF / (CRAG_RELIEF + SPIRE_RELIEF)) + spire * (SPIRE_RELIEF / (CRAG_RELIEF + SPIRE_RELIEF)));
}

// How far the lookup slides, in tiles.
fn relief_warp(xz: vec2<f32>) -> vec2<f32> {
    return (vec2<f32>(nz(xz * 0.3), nz(xz * 0.3 + vec2<f32>(17.0, 41.0))) - 0.5) * (2.0 * WARP);
}

// The drawn height at `p`, where the ground is `h0` (`height_at`), the
// cliff weight `w`, the mountain mass `mass`, the lookup slides by `warp`
// and the raised parts are `parts`: `h0` itself where `w` is 0, and never
// below it.
fn relief_at(p: vec2<f32>, h0: f32, w: f32, mass: f32, warp: vec2<f32>, parts: vec2<f32>) -> f32 {
    let slid = max(height_at(p + warp) - h0, 0.0);
    return h0 + w * (slid + SMALL_RELIEF * parts.x + mass * (CRAG_RELIEF + SPIRE_RELIEF) * parts.y);
}

// The height terrain is drawn at, and scenery stands on: `height_at`,
// except on cliffs. Flat ground costs one mask read.
fn surface_height(xz: vec2<f32>) -> f32 {
    let h0 = height_at(xz);
    let w = cliff_weight(xz);
    if w <= 0.0 {
        return h0;
    }
    return relief_at(xz, h0, w, mountain_mass(xz, h0), relief_warp(xz), relief_parts(xz));
}

// ---------------------------------------------------------------- terrain

// A cut chunk's index carries how far its vertex is lowered above CUT_SHIFT,
// in steps (ground_cut.rs).
const CUT_SHIFT: u32 = 17u;
const CUT_STEP: f32 = 0.65 / 127.0;

struct TerrainOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    // How far a ditch lowers the ground here, tiles.
    @location(1) cut: f32,
};

// Snap `i`, a position along a chunk edge counted in level 0 quads, down to
// the nearest vertex of a neighbour at level `level`.
fn snap_to_level(i: u32, level: u32) -> u32 {
    return (i >> level) << level;
}

// `levels` packs the chunk's level of detail (bits 0-1) and its west, east,
// north and south neighbours' levels (bits 2-3, 4-5, 6-7, 8-9). Level n has
// half the quads per side of level n-1, so its vertices are every second
// vertex of the finer grid. Where a neighbour is coarser, this chunk's edge
// vertices snap onto the neighbour's vertices, so the two edges are the same
// line and leave no crack; the triangles that collapse draw nothing. Bits
// 10-11 say how often a cut chunk's quads are halved again (ground_cut.rs).
@vertex
fn vs_terrain(
    @builtin(vertex_index) vi: u32,
    @location(0) chunk: vec2<u32>,
    @location(1) levels: u32,
) -> TerrainOut {
    let level = levels & 3u;
    let fine = (levels >> 10u) & 3u;
    let full = u32(g.map.w) << fine;
    let quads = full >> level;
    let side = quads + 1u;
    let at = vi & ((1u << CUT_SHIFT) - 1u);
    let ix = at % side;
    let iz = at / side;
    // Position in level 0 quads (or a cut chunk's pieces of them) from the chunk's corner.
    var p = vec2<u32>(ix << level, iz << level);
    let west = (levels >> 2u) & 3u;
    let east = (levels >> 4u) & 3u;
    let north = (levels >> 6u) & 3u;
    let south = (levels >> 8u) & 3u;
    if ix == 0u && west > level {
        p.y = snap_to_level(p.y, west + fine);
    }
    if ix == quads && east > level {
        p.y = snap_to_level(p.y, east + fine);
    }
    if iz == 0u && north > level {
        p.x = snap_to_level(p.x, north + fine);
    }
    if iz == quads && south > level {
        p.x = snap_to_level(p.x, south + fine);
    }
    let chunk_tiles = g.map.z;
    let xz = vec2<f32>(bitcast<vec2<i32>>(chunk)) * chunk_tiles + vec2<f32>(p) * (chunk_tiles / f32(full));
    let cut = f32(vi >> CUT_SHIFT) * CUT_STEP;
    let world = vec3<f32>(xz.x, surface_height(xz) - cut, xz.y);
    var out: TerrainOut;
    out.cut = cut;
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    return out;
}

// Rock035 repeats every 1 / ROCK_SCALE tiles.
const ROCK_SCALE: f32 = 0.2;

struct Rock {
    albedo: vec3<f32>,
    rough: f32,
    n: vec3<f32>,
};

// One planar projection of Rock035: its colour and roughness, and its normal
// in whiteout form for a surface whose normal has components `ng2` along the
// two axes of the plane and `ngn` across it. `dx` and `dy` are the plane
// coordinates' screen derivatives. Image rows run down and the normal map's
// green runs up, so callers negate the second plane coordinate.
struct Plane {
    c: vec4<f32>,
    tn: vec3<f32>,
};

fn rock_plane(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, ng2: vec2<f32>, ngn: f32) -> Plane {
    var r: Plane;
    r.c = textureSampleGrad(rock_color, rock_sampler, uv * ROCK_SCALE, dx * ROCK_SCALE, dy * ROCK_SCALE);
    let t = textureSampleGrad(rock_normal, rock_sampler, uv * ROCK_SCALE, dx * ROCK_SCALE, dy * ROCK_SCALE).xyz * 2.0 - 1.0;
    r.tn = vec3<f32>(t.xy + ng2, abs(t.z) * ngn);
    return r;
}

// How light or dark Rock035's albedo is, relative to its mean, as a factor for
// a stone colour: its own colour is near black (mean 0.01 linear), so it gives
// the pattern only. Cliffs and scenery rocks share this, to look alike.
fn rock_pattern(albedo: vec3<f32>) -> f32 {
    let l = luma(albedo);
    return pow(clamp(l / 0.0095, 0.02, 6.0), 0.45);
}

// A detail texture's colour ratio mostly as light and dark: its own hues would
// fight the colour it is laid over. `chroma` is how much of the hue is kept.
fn muted(ratio: vec3<f32>, chroma: f32) -> vec3<f32> {
    return mix(vec3<f32>(luma(ratio)), ratio, chroma);
}

// The rock on a side that faces east or west is taken from elsewhere in its
// texture: with the same place as on one that faces south, the two faces of a
// square corner would mirror each other.
const ROCK_SIDE_SHIFT: f32 = 7.3;

// Triplanar Rock035 at `p` on a surface facing `ng`: the three projections
// weighted by how squarely they face the surface, each normal map blended in
// whiteout style. `dpx` and `dpy` are the screen derivatives of `p`, taken
// by the caller in uniform control flow so that projections can be skipped.
fn rock_surface(p: vec3<f32>, ng: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>) -> Rock {
    var w = pow(abs(ng), vec3<f32>(4.0));
    w = w / (w.x + w.y + w.z);
    var col = vec4<f32>(0.0);
    var nn = vec3<f32>(0.0);
    var used = 0.0;
    if w.x > 0.04 {
        let q = rock_plane(vec2<f32>(p.z + ROCK_SIDE_SHIFT, -p.y), vec2<f32>(dpx.z, -dpx.y), vec2<f32>(dpy.z, -dpy.y), ng.zy, ng.x);
        nn += q.tn.zyx * w.x;
        col += q.c * w.x;
        used += w.x;
    }
    if w.y > 0.04 {
        let q = rock_plane(vec2<f32>(p.x, -p.z), vec2<f32>(dpx.x, -dpx.z), vec2<f32>(dpy.x, -dpy.z), ng.xz, ng.y);
        nn += q.tn.xzy * w.y;
        col += q.c * w.y;
        used += w.y;
    }
    if w.z > 0.04 {
        let q = rock_plane(vec2<f32>(p.x, -p.y), vec2<f32>(dpx.x, -dpx.y), vec2<f32>(dpy.x, -dpy.y), ng.xy, ng.z);
        nn += q.tn.xyz * w.z;
        col += q.c * w.z;
        used += w.z;
    }
    var r: Rock;
    r.albedo = col.rgb / used;
    r.rough = col.a / used;
    r.n = normalize(nn);
    return r;
}

// ---------------------------------------------------------------- ground
//
// The painted palette keeps the large-scale colour (the land's grass, the dry
// ridges, the soil) and the ground textures put the small scale on it, as the
// rock does: a texture's colour relative to its own mean multiplies the
// palette, and its normal map tilts the surface. Each repeats every
// 1 / GROUND_SCALE tiles; a second lookup, turned and stretched, is blended in
// by a slow noise so the repeat is not seen, the blend keeping the texture's
// contrast.

const GROUND_SCALE: f32 = 0.25;
// Linear mean colours of the two albedo maps, to turn them into ratios.
const GRASS_MEAN: vec3<f32> = vec3<f32>(0.0603, 0.1091, 0.0226);
const SOIL_MEAN: vec3<f32> = vec3<f32>(0.3331, 0.2588, 0.1562);

struct GroundLayer {
    ratio: vec3<f32>,
    // The normal map's x and y (z is world +z in the ground's plane), at 0 for flat.
    tilt: vec2<f32>,
};

fn ground_sample(layer: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, mean: vec3<f32>) -> GroundLayer {
    var r: GroundLayer;
    r.ratio = min(textureSampleGrad(ground_color, rock_sampler, uv, layer, dx, dy).rgb / mean, vec3<f32>(3.0));
    r.tilt = textureSampleGrad(ground_normal, rock_sampler, uv, layer, dx, dy).xy * 2.0 - 1.0;
    return r;
}

// How much of the turned lookup `ground_layer` uses at world position `p`
// (x, z): a slow noise, exactly 0 or 1 over much of the ground.
fn ground_blend(p: vec2<f32>) -> f32 {
    return smoothstep(0.3, 0.7, vnoise(p * 0.045 + vec2<f32>(5.0, 17.0)));
}

// The second lookup is turned about 52 degrees and stretched 2.7 times.
const GROUND_TURN: mat2x2<f32> = mat2x2<f32>(0.62, 0.78, -0.78, 0.62);
const GROUND_STRETCH: f32 = 0.37;

// `p` has screen derivatives `dx` and `dy`; `m` is `ground_blend(p)`.
fn ground_layer(layer: i32, mean: vec3<f32>, p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, m: f32) -> GroundLayer {
    // Image rows run down and the normal map's green runs up, so v is -z.
    let flip = vec2<f32>(1.0, -1.0);
    let uv = p * flip * GROUND_SCALE;
    let duv_x = dx * flip * GROUND_SCALE;
    let duv_y = dy * flip * GROUND_SCALE;
    // Where the blend is 0 or 1 only one lookup is needed.
    var a = GroundLayer(vec3<f32>(1.0), vec2<f32>(0.0));
    if m < 1.0 {
        a = ground_sample(layer, uv, duv_x, duv_y, mean);
    }
    var b = GroundLayer(vec3<f32>(1.0), vec2<f32>(0.0));
    if m > 0.0 {
        let turn = GROUND_TURN * GROUND_STRETCH;
        b = ground_sample(layer, turn * uv + vec2<f32>(0.31, 0.57), turn * duv_x, turn * duv_y, mean);
        // Its tilt turns back with it (in the frame whose v runs up, which
        // is the turn itself, not its inverse).
        b.tilt = GROUND_TURN * b.tilt;
    }
    // Variance-preserving blend about the mean (1 for colour, 0 for tilt).
    let k = 1.0 / sqrt((1.0 - m) * (1.0 - m) + m * m);
    var r: GroundLayer;
    r.ratio = max(1.0 + (mix(a.ratio, b.ratio, m) - 1.0) * k, vec3<f32>(0.0));
    r.tilt = mix(a.tilt, b.tilt, m) * k;
    return r;
}

// ---------------------------------------------------------------- habitat ground
//
// What a habitat's ground is like, past the colour it gives the grass: bog
// with pools of black water, mud, flowers in a meadow, heather, gravel, crazed
// crust, ripples of bone dust, and so on. Worked out from the position alone;
// the map decides where (`Terrain::look`). Fine detail fades with `px`, the
// tiles a pixel covers.

struct Habitat {
    albedo: vec3<f32>,
    // 0 none, 1 covers the ground.
    k: f32,
    // 0 dry, 1 standing water: glossy.
    wet: f32,
};

fn habitat_ground(pattern: u32, xz: vec2<f32>, px: f32) -> Habitat {
    var r = Habitat(vec3<f32>(0.0), 0.0, 0.0);
    let fine = 1.0 - smoothstep(0.08, 0.2, px);
    switch pattern {
        case GROUND_BOG: {
            // Hummocks of dark peat between pools of black water.
            let pool = smoothstep(0.5, 0.62, fbm(xz * 0.3 + vec2<f32>(11.0, 4.0)));
            let peat = srgb_to_linear(vec3<f32>(0.2, 0.15, 0.1)) * (0.7 + 0.6 * nz(xz * 1.9));
            r.albedo = mix(peat, srgb_to_linear(vec3<f32>(0.08, 0.12, 0.13)), pool);
            r.k = mix(0.6, 0.92, pool);
            r.wet = pool;
        }
        case GROUND_MUD: {
            // Sodden mud all over, with standing puddles in the hollows.
            // It is the ground that bogs a charge down (`Footing::Soft`), so
            // it has to be plain to see.
            let pool = smoothstep(0.5, 0.65, fbm(xz * 0.45 + vec2<f32>(2.0, 19.0)));
            let churn = mix(1.0, 0.7 + 0.6 * nz(xz * 2.0), fine);
            let mud = srgb_to_linear(vec3<f32>(0.22, 0.17, 0.1)) * churn;
            r.albedo = mix(mud, srgb_to_linear(vec3<f32>(0.1, 0.1, 0.09)), pool * 0.7);
            r.k = mix(0.7, 0.9, pool);
            r.wet = 0.3 + 0.6 * pool;
        }
        case GROUND_DAMP: {
            let m = smoothstep(0.5, 0.7, fbm(xz * 0.4 + vec2<f32>(8.0, 3.0)));
            r.albedo = srgb_to_linear(vec3<f32>(0.2, 0.26, 0.13));
            r.k = m * 0.4;
            r.wet = m * 0.25;
        }
        case GROUND_FLOWERS: {
            // Drifts of flowers: one in the middle of each cell of a grain
            // two thirds of a tile, in the half that fall in a drift, over a
            // faint wash of colour.
            let grain = xz * 1.6;
            let cell = floor(grain);
            let drift = smoothstep(0.3, 0.55, fbm(xz * 0.25 + vec2<f32>(14.0, 6.0)));
            let pick = hash2(cell + vec2<f32>(5.0, 1.0));
            var petal = srgb_to_linear(vec3<f32>(0.95, 0.85, 0.2));
            if pick > 0.66 {
                petal = srgb_to_linear(vec3<f32>(0.95, 0.93, 0.88));
            } else if pick > 0.33 {
                petal = srgb_to_linear(vec3<f32>(0.82, 0.4, 0.66));
            }
            let off = (vec2<f32>(hash2(cell + vec2<f32>(3.0, 9.0)), hash2(cell + vec2<f32>(13.0, 2.0))) - 0.5) * 0.4;
            let bloom = (1.0 - smoothstep(0.1, 0.22, length(fract(grain) - 0.5 - off) * select(1.0, 1.9, REAL))) * select(1.0, 0.7, REAL);
            // The wash is one colour across the drift; only the blooms take
            // their cell's petal, or each cell would show as a tinted square.
            let flower = bloom * step(0.4, hash2(cell)) * (0.5 + 0.5 * fine);
            let wash = srgb_to_linear(vec3<f32>(0.62, 0.6, 0.3));
            r.albedo = mix(wash, petal, smoothstep(0.0, 0.3, flower));
            r.k = max(flower, drift * 0.12) * (0.4 + 0.6 * drift);
        }
        case GROUND_HEATHER: {
            let patch_ = smoothstep(0.45, 0.65, fbm(xz * 0.35 + vec2<f32>(4.0, 13.0)));
            let purple = srgb_to_linear(vec3<f32>(0.42, 0.22, 0.4));
            let dry = srgb_to_linear(vec3<f32>(0.5, 0.42, 0.25));
            r.albedo = mix(dry, purple, patch_);
            r.k = 0.35 + 0.4 * patch_;
        }
        case GROUND_GRAVEL: {
            let stone = srgb_to_linear(vec3<f32>(0.5, 0.46, 0.4));
            let pebble = 0.6 + 0.8 * nz(xz * 3.1);
            r.albedo = stone * pebble * mix(1.0, 0.7, step(0.7, nz(xz * 7.0)) * fine);
            r.k = 0.8;
        }
        case GROUND_CRUST: {
            // Pale crust crazed with dark cracks.
            let crack = crease(xz * 0.9 + vec2<f32>(6.0, 2.0), 0.075) * (0.5 + 0.5 * fine);
            let crust = srgb_to_linear(vec3<f32>(0.62, 0.56, 0.45)) * (0.85 + 0.3 * nz(xz * 1.7));
            r.albedo = mix(crust, srgb_to_linear(vec3<f32>(0.2, 0.17, 0.13)), crack);
            r.k = 0.85;
        }
        case GROUND_RIPPLE: {
            // Bone dust combed into ripples by the wind.
            let rip = 0.5 + 0.5 * sin(dot(xz, vec2<f32>(0.8, 0.6)) * 5.0 + 3.0 * fbm(xz * 0.25));
            r.albedo = srgb_to_linear(vec3<f32>(0.78, 0.74, 0.62)) * (0.85 + 0.2 * mix(0.5, rip, fine));
            r.k = 0.8;
        }
        case GROUND_STRAW: {
            let m = smoothstep(0.35, 0.6, fbm(xz * 0.3 + vec2<f32>(9.0, 5.0)));
            r.albedo = srgb_to_linear(vec3<f32>(0.6, 0.52, 0.3)) * (0.85 + 0.3 * nz(xz * 1.5));
            r.k = m * 0.65;
        }
        case GROUND_LITTER: {
            // Leaf litter and moss under the trees.
            let litter = smoothstep(0.42, 0.62, fbm(xz * 0.6 + vec2<f32>(1.0, 7.0)));
            let moss = smoothstep(0.55, 0.75, fbm(xz * 0.4 + vec2<f32>(17.0, 3.0)));
            let leaf = srgb_to_linear(vec3<f32>(0.3, 0.2, 0.1)) * (0.8 + 0.4 * nz(xz * 2.4));
            r.albedo = mix(leaf, srgb_to_linear(vec3<f32>(0.14, 0.24, 0.1)), moss);
            r.k = max(litter * 0.45, moss * 0.5);
        }
        case GROUND_BONE: {
            r.albedo = srgb_to_linear(vec3<f32>(0.78, 0.74, 0.62)) * (0.8 + 0.3 * nz(xz * 2.5));
            r.k = 0.7;
        }
        case GROUND_MOSS: {
            r.albedo = srgb_to_linear(vec3<f32>(0.12, 0.3, 0.12));
            r.k = smoothstep(0.4, 0.65, fbm(xz * 0.5 + vec2<f32>(5.0, 21.0))) * 0.55;
        }
        default: {}
    }
    return r;
}

// ---------------------------------------------------------------- close-up grit
//
// What bare earth is made of when it is a few paces from the eye: pebbles and
// grit lying on it, each with its own roundness for the light to catch, and a
// dark ring where it settles into the soil. Worked out from the position
// alone (no textures), in cells that stay put as the camera moves, and only
// for ground that a pixel covers less than `GRIT_FAR` tiles of: from a
// commander's height every pixel is wider than that and the whole of it is
// skipped, so the strategy view costs nothing. Three sizes, each fading out
// before its pebbles shrink to a pixel.

struct Grit {
    // The ground's colour with the grit on it.
    albedo: vec3<f32>,
    // Added to the normal's x and z.
    tilt: vec2<f32>,
};

// One size of pebble on `albedo`: a cell `cell` tiles across, `share` of
// them holding one, fading out between `lo` and `hi` tiles a pixel.
fn grit_size(on: Grit, xz: vec2<f32>, px: f32, cell: f32, share: f32, lo: f32, hi: f32, seed: f32) -> Grit {
    var r = on;
    let fade = 1.0 - smoothstep(lo, hi, px);
    if fade <= 0.0 {
        return r;
    }
    let g = xz / cell + seed;
    let c = floor(g);
    // Most cells hold nothing: they cost the one hash.
    if hash2(c + vec2<f32>(3.1, 8.7)) < 1.0 - share {
        return r;
    }
    // The pebble sits off the middle of its cell, inside it.
    let off = (vec2<f32>(hash2(c + vec2<f32>(7.7, 1.3)), hash2(c + vec2<f32>(1.9, 5.5))) - 0.5) * 0.3;
    let radius = 0.14 + 0.12 * hash2(c + vec2<f32>(9.9, 2.2));
    let d = (fract(g) - 0.5 - off) / radius;
    let dd = dot(d, d);
    // The pebble's edge is soft over about a pixel (a pixel is `px` tiles, a
    // radius `cell * radius` of them, and dd is the square of the distance in
    // radii), so a pebble near its fade-out does not shimmer.
    let soft = clamp(2.0 * px / (cell * radius), 0.15, 1.0);
    let present = fade;
    let cover = (1.0 - smoothstep(1.0 - soft, 1.0, dd)) * present;
    // Grey, tan or dark stone, lit like the ground it lies on.
    let stone = mix(vec3<f32>(0.07, 0.066, 0.06), vec3<f32>(0.17, 0.14, 0.105), hash2(c + vec2<f32>(4.4, 6.1)))
        * (0.6 + 0.8 * hash2(c + vec2<f32>(2.7, 3.9)));
    // A dark ring where it settles in, and the dome's own slope.
    let ring = smoothstep(0.8, 1.05, dd) * (1.0 - smoothstep(1.05, 1.6, dd)) * present;
    r.albedo = mix(on.albedo * (1.0 - 0.4 * ring), stone, cover * 0.85);
    r.tilt = on.tilt + d * (0.55 * cover);
    return r;
}

// All three sizes on `albedo`, for bare ground (`soil` 1); turf has a fifth
// of the pebbles and little grain (the caller passes `soil` 0.15 on grass).
fn close_grit(albedo: vec3<f32>, xz: vec2<f32>, px: f32, soil: f32) -> Grit {
    var r = Grit(albedo, vec2<f32>(0.0));
    // Grain in the dirt itself, a few pixels across.
    let grain = 1.0 - smoothstep(0.002, 0.006, px);
    if grain > 0.0 {
        r.albedo = r.albedo * (1.0 + (nz(xz * 53.0) - 0.5) * 0.45 * grain * soil);
    }
    // Crumbs and clods: the surface itself bumpy at a hand's width (the
    // light does the rest).
    let crumb = (1.0 - smoothstep(0.006, 0.014, px)) * soil;
    if crumb > 0.0 {
        let q = xz * 8.0;
        let h0 = nz(q);
        r.tilt = vec2<f32>(h0 - nz(q + vec2<f32>(0.4, 0.0)), h0 - nz(q + vec2<f32>(0.0, 0.4))) * (0.9 * crumb);
        r.albedo = r.albedo * (1.0 + (h0 - 0.5) * 0.3 * crumb);
    }
    r = grit_size(r, xz, px, 0.07, 0.45 * soil, 0.003, 0.0075, 3.0);
    r = grit_size(r, xz, px, 0.2, 0.3 * (0.3 + 0.7 * soil), 0.006, 0.014, 17.0);
    r = grit_size(r, xz, px, 0.4, 0.12 * (0.3 + 0.7 * soil), 0.012, GRIT_FAR, 29.0);
    return r;
}

// The widest pixel (tiles) any of the grit's sizes still shows at.
const GRIT_FAR: f32 = 0.03;
// Grit is for low views, the ride and first person: not past this height of
// the eye above the ground (tiles), so the strategy camera runs none of it.
const GRIT_EYE_HEIGHT: f32 = 6.0;

// ---------------------------------------------------------------- faction lands
//
// Where a faction's land has spread, the ground is that faction's. Each land is
// worked out from the position alone, so there are no textures to tile, and
// the simulation decides where it is; this only draws it. Every land comes in
// by a ragged edge (tongues and islands, not a disc), then:
//   Brood: living flesh with a network of veins, thickest by its source, and a
//     glow that pulses inwards, the way the Grub flows home.
//   Ember Clans: tilled earth in patches of furrows, each field turned its own
//     way, between yards of trodden earth.
//   Shard Choir: frosted lavender ground with pale cracks, glinting crystal
//     dust and faint rings that spread out from its fields of power.
//   Carrion Concord: grey ash, cracked, with flecks of bone.

struct Land {
    albedo: vec3<f32>,
    // 0 bare ground, 1 fully covered.
    cover: f32,
    // Added to the surface normal's x and z, and emitted light (HDR): both
    // are given for full cover and scaled by it in `faction_land`.
    tilt: vec2<f32>,
    glow: vec3<f32>,
    rough: f32,
    // Its look changes with the time (pulses, glints, rings).
    moves: bool,
};

// A function, not a `const`: Metal cannot hold a struct with a vec3 as a
// program-wide constant (it would need a global constructor), and the
// terrain pipeline failed to build on every Mac.
fn no_land() -> Land {
    return Land(vec3<f32>(0.0), 0.0, vec2<f32>(0.0), vec3<f32>(0.0), 1.0, false);
}

// 1 along a crease of the noise `nz` at `p`, 0 off it, `width` wide.
fn crease(p: vec2<f32>, width: f32) -> f32 {
    return 1.0 - smoothstep(0.0, width, abs(nz(p) - 0.5));
}

// 1 along a vein at `p`, 0 off it: the creases of two scales of noise, the
// fine ones half as thick.
fn vein_mask(p: vec2<f32>, width: f32) -> f32 {
    let major = crease(p, width);
    let fine = crease(p * 2.7 + vec2<f32>(3.1, 8.7), width * 0.5);
    return max(major, fine * 0.7);
}

// 1 in a dot at the middle of the cell that `grain` falls in, for the one
// cell in `1 / chance` that hash2 picks, else 0.
fn speck(grain: vec2<f32>, chance: f32, radius: f32) -> f32 {
    return step(1.0 - chance, hash2(floor(grain))) * (1.0 - smoothstep(radius * 0.4, radius, length(fract(grain) - 0.5)));
}

fn brood_land(xz: vec2<f32>, dist: f32) -> Land {
    var l = no_land();
    // Veins, their lines wandering with a warp; thick near the source.
    let warp = vec2<f32>(vnoise(xz * 0.45), vnoise(xz * 0.45 + vec2<f32>(5.2, 1.3))) - 0.5;
    let p = xz * 0.2 + warp * 0.9;
    let width = mix(0.07, 0.035, smoothstep(0.0, 20.0, dist));
    let e = 0.12;
    let vein = vein_mask(p, width);
    let vx = vein_mask(p + vec2<f32>(e * 0.2, 0.0), width);
    let vz = vein_mask(p + vec2<f32>(0.0, e * 0.2), width);
    // Skin: mottled, with soft swellings between the veins.
    let blotch = nz(xz * 0.23);
    var skin = mix(
        srgb_to_linear(vec3<f32>(0.27, 0.12, 0.12)),
        srgb_to_linear(vec3<f32>(0.4, 0.22, 0.19)),
        blotch,
    );
    skin = skin * (0.55 + 0.9 * nz(xz * 0.9));
    l.albedo = mix(skin, srgb_to_linear(vec3<f32>(0.16, 0.05, 0.09)), vein * 0.85);
    let swell = vnoise(xz * 2.2);
    let swell_x = vnoise((xz + vec2<f32>(e, 0.0)) * 2.2);
    let swell_z = vnoise((xz + vec2<f32>(0.0, e)) * 2.2);
    l.tilt = vec2<f32>(vein - vx, vein - vz) * 1.6 + vec2<f32>(swell - swell_x, swell - swell_z) * 0.5;
    // The pulses run inwards (towards smaller distances), each a little off
    // the others' time by place.
    let pulse = 0.5 + 0.5 * sin(dist * 0.7 + g.misc.y * 2.2 + vnoise(xz * 0.35) * 5.0);
    l.glow = vec3<f32>(1.0, 0.16, 0.26) * vein * (0.2 + 0.8 * pulse * pulse) * 1.1;
    l.moves = true;
    // Wet.
    l.rough = 0.45;
    return l;
}

fn clans_land(xz: vec2<f32>, px: f32) -> Land {
    var l = no_land();
    l.rough = 0.95;
    // Fields of about six tiles, each with rows turned its own way; some
    // lie fallow as trodden yards.
    let cell = floor(xz / 6.0);
    let turn = hash2(cell) * 3.14159;
    let along = vec2<f32>(cos(turn), sin(turn));
    let rows = dot(xz, along) * 2.4 * 6.28318;
    let tilled = step(0.4, hash2(cell + vec2<f32>(7.0, 3.0)));
    // Rows finer than a couple of pixels fade out rather than shimmer.
    let fine = 1.0 - smoothstep(0.08, 0.18, px);
    let furrow = 0.5 + 0.5 * sin(rows) * fine;
    let loam = mix(
        srgb_to_linear(vec3<f32>(0.2, 0.12, 0.07)),
        srgb_to_linear(vec3<f32>(0.36, 0.24, 0.13)),
        furrow,
    );
    let yard = mix(
        srgb_to_linear(vec3<f32>(0.34, 0.26, 0.16)),
        srgb_to_linear(vec3<f32>(0.46, 0.38, 0.22)),
        nz(xz * 0.5),
    );
    l.albedo = mix(yard, loam, tilled) * (0.8 + 0.4 * nz(xz * 1.7));
    // Rows rise and fall across the field.
    l.tilt = along * cos(rows) * 0.35 * tilled * fine;
    return l;
}

fn choir_land(xz: vec2<f32>, dist: f32, px: f32) -> Land {
    var l = no_land();
    l.rough = 0.35;
    let frost = mix(
        srgb_to_linear(vec3<f32>(0.4, 0.38, 0.46)),
        srgb_to_linear(vec3<f32>(0.64, 0.61, 0.7)),
        nz(xz * 0.35),
    );
    // Pale cracks between the plates of frost.
    let crack = crease(xz * 0.5 + vec2<f32>(9.1, 2.7), 0.02);
    l.albedo = mix(frost, srgb_to_linear(vec3<f32>(0.75, 0.8, 0.95)), crack * 0.7);
    l.tilt = vec2<f32>(vnoise(xz * 3.1) - 0.5, vnoise(xz * 3.1 + vec2<f32>(4.0, 9.0)) - 0.5) * 0.3;
    // Crystal dust that glints, a few motes a tile, each on its own time.
    let grain = xz * 4.0;
    let glint = speck(grain, 0.1, 0.3) * (1.0 - smoothstep(0.1, 0.25, px)) * (0.5 + 0.5 * sin(g.misc.y * 3.0 + hash2(floor(grain)) * 60.0));
    // Rings spread outwards from the source and die away.
    let ring = smoothstep(0.88, 1.0, sin(dist * 1.1 - g.misc.y * 1.6)) * (1.0 - smoothstep(0.0, 10.0, dist));
    l.moves = true;
    l.glow = vec3<f32>(0.55, 0.75, 1.0) * glint * 1.6 + vec3<f32>(0.3, 0.5, 1.0) * crack * 0.15 + vec3<f32>(0.3, 0.5, 1.0) * ring * 0.2;
    return l;
}

fn concord_land(xz: vec2<f32>, px: f32) -> Land {
    var l = no_land();
    l.rough = 0.92;
    let ash = mix(
        srgb_to_linear(vec3<f32>(0.2, 0.19, 0.19)),
        srgb_to_linear(vec3<f32>(0.4, 0.37, 0.34)),
        nz(xz * 0.4),
    ) * (0.8 + 0.4 * nz(xz * 3.0));
    // The ash has dried and split, with flecks of bone in it.
    let crack = crease(xz * 0.25 + vec2<f32>(1.7, 6.3), 0.03);
    let fleck = speck(xz * 7.0, 0.05, 0.3) * (1.0 - smoothstep(0.06, 0.14, px));
    var albedo = mix(ash, srgb_to_linear(vec3<f32>(0.07, 0.065, 0.065)), crack * 0.7);
    albedo = mix(albedo, srgb_to_linear(vec3<f32>(0.75, 0.72, 0.62)), fleck * 0.8);
    l.albedo = albedo;
    l.tilt = vec2<f32>(0.0, -0.3 * crack);
    return l;
}

// The land at `xz`, if any: `spread` is how much of the tile the land grid
// covers there (bilinear) and `dist` how far in tiles from its nearest
// source, `px` the tiles a pixel spans. A tile's kind is not blended: the
// kind of the most covered of the four nearest tiles is used. `cover` is 0
// where there is none.
fn faction_land(xz: vec2<f32>, spread: f32, dist: f32, px: f32) -> Land {
    let cover = smoothstep(0.2, 0.45, spread + (fbm(xz * 0.3) - 0.5) * 0.5);
    if cover <= 0.0 {
        return no_land();
    }
    let uv = xz / f32(textureDimensions(land_map).x);
    let covers = textureGather(0, land_map, soft_sampler, uv);
    let ids = textureGather(1, land_map, soft_sampler, uv);
    var id = ids.x;
    var most = covers.x;
    if covers.y > most { most = covers.y; id = ids.y; }
    if covers.z > most { most = covers.z; id = ids.z; }
    if covers.w > most { id = ids.w; }
    // (Its yard is over the kind: land.rs.)
    let kind = u32(round(id * 255.0)) & 7u;
    var l: Land;
    switch kind {
        case LAND_CLANS: { l = clans_land(xz, px); }
        case LAND_CHOIR: { l = choir_land(xz, dist, px); }
        case LAND_CONCORD: { l = concord_land(xz, px); }
        default: { l = brood_land(xz, dist); }
    }
    l.cover = cover;
    l.tilt = l.tilt * cover;
    l.glow = l.glow * cover;
    return l;
}

// The ground at a pixel, ready to be lit: what `ground_material` works out
// and `light_ground` lights.
struct GroundMat {
    albedo: vec3<f32>,
    n: vec3<f32>,
    // PLAIN_GROUND for bare, dry ground, lit by `shade`.
    rough: f32,
    ao: f32,
    glow: vec3<f32>,
    // The drawn height, relief and all: the water's depth is measured from it.
    ground: f32,
    // It changes from frame to frame even while nothing else does.
    moves: bool,
    // The ground under deep water, stood in for by `deep_bed`.
    deep: bool,
    // How wet it is, 0 to 1 in sixteenths (a puddle, a bog's pool, mud, wet
    // soil): `light_ground` mirrors the sky in it, High and Ultra only.
    wet: f32,
    // How much of it is open grass, 0 to 1 in sixteenths: the meadow's wind
    // shows on it.
    grass: f32,
};

const PLAIN_GROUND: f32 = 2.0;

// Water so deep that the ground under it shows through only a little is not
// worth working out (`ground_material` is most of a ground pixel's cost):
// `deep_bed` stands in for it. Standard looks stop at 0.45 of a tile, where
// the old water covers all but 8%. High and Ultra's water lets the bed show
// by Beer-Lambert (`WATER_ABSORB`: straight down, blue is 31% through at 0.65
// of a tile and 4% at 1.8), so they stop at 1.8, where the stand-in's
// difference from the real ground is under 4% of the albedo's. A cut
// shallower than that left a visible contour along a gentle bed. Cliffs have
// relief that is not under the water's level.
fn deep_water_depth() -> f32 {
    return select(0.45, 1.8, g.quality.x > 0.5);
}

// Whether the ground at `xz` (whose height is `h0`) is under deep water.
// `g.ext.y` is the highest the water stands anywhere on the map (the line,
// the tiles' own levels and the rivers' greatest rise), so ground more than
// `deep_water_depth()` under it is the only ground to look at the water of:
// a dry pixel costs a comparison, not the river map's four loads.
fn is_deep(xz: vec2<f32>, h0: f32) -> bool {
    if h0 + deep_water_depth() >= g.ext.y {
        return false;
    }
    return water_surface(xz) - h0 > deep_water_depth() && cliff_weight(xz) <= 0.0;
}

// The ground under deep water, cheaply: the palette's soil going to grass
// on high ground, the dirt fringe and the stone of steep banks (the slope
// map's one lookup gives the normal, as `ground_material` takes it), and
// the mud where rain has soaked, with none of the detail. What
// `ground_material` would have made, to within what the water lets show:
// a river's steep banks run well under its deep water, and measured against
// the full ground without them it was 40% too bright.
fn deep_bed(world: vec3<f32>, h0: f32) -> GroundMat {
    let xz = world.xz;
    let e = 1.0 / g.map.x;
    let d = slope_at(xz);
    let n = normalize(vec3<f32>(d.x, 2.0 * e, d.y));
    let slope = 1.0 - n.y;
    let soil = srgb_to_linear(vec3<f32>(0.42, 0.31, 0.2));
    let grass_in = off_shore(xz, h0);
    var albedo = mix(soil, srgb_to_linear(vec3<f32>(0.4, 0.5, 0.22)), grass_in);
    // Steep ground is dirt, then stone (the same thresholds and colours).
    let rock = smoothstep(0.19, 0.32, slope);
    let fringe = smoothstep(0.1, 0.18, slope) * (1.0 - rock);
    albedo = mix(albedo, soil, fringe * 0.7);
    albedo = mix(albedo, srgb_to_linear(vec3<f32>(0.5, 0.45, 0.38)) * 0.8, rock);
    // The habitat's own ground (bog pools, mud and the like: a river's bed
    // is often one, and its dark patches show through the standard water's
    // 8%), as `ground_material` finds it, its detail left out.
    if g.quality.x < 0.5 && textureDimensions(ground_look).x > 1u {
        let pattern = look_on(look_aside(xz)) & 15u;
        if pattern > 0u {
            let hg = habitat_ground(pattern, xz, 1.0);
            albedo = mix(albedo, hg.albedo, hg.k * (1.0 - rock));
        }
    }
    albedo = albedo * mix(1.0, 0.72, g.misc.w * (1.0 - rock));
    // Mud, where rain has soaked the ground (the scar map's alpha).
    let soak = textureSampleLevel(scar_map, soft_sampler, xz / f32(textureDimensions(scar_map).x), 0.0).a;
    let mud = smoothstep(0.2, 0.55, soak) * smoothstep(0.0, 0.1, soak) * (1.0 - rock);
    albedo = mix(albedo, srgb_to_linear(vec3<f32>(0.18, 0.14, 0.09)), mud * 0.85);
    var m: GroundMat;
    m.albedo = albedo;
    m.n = n;
    m.rough = PLAIN_GROUND;
    m.ao = 1.0;
    m.glow = vec3<f32>(0.0);
    m.ground = h0;
    m.moves = false;
    m.deep = true;
    return m;
}

// The inside of a ditch: bare, damp soil, darker the deeper.
fn cut_face(ground: GroundMat, cut: f32) -> GroundMat {
    var m = ground;
    let k = smoothstep(0.01, 0.07, cut);
    m.albedo = mix(m.albedo, vec3<f32>(0.060, 0.040, 0.024) * mix(1.0, 0.6, smoothstep(0.1, 0.5, cut)), k);
    m.ground -= cut;
    return m;
}

@fragment
fn fs_terrain(in: TerrainOut) -> @location(0) vec4<f32> {
    // Derivatives first, while control flow is uniform.
    let dpx = dpdx(in.world) * finer();
    let dpy = dpdy(in.world) * finer();
    let pixel = max(length(dpx.xz), length(dpy.xz));
    let h0 = height_at(in.world.xz);
    // One call to `light_ground`, whichever ground it is: each call is a copy
    // of all its code, and with two of them Apple's GPU drew this shader
    // three times slower.
    var m: GroundMat;
    if is_deep(in.world.xz, h0) {
        m = deep_bed(in.world, h0);
    } else {
        m = ground_material(in.world, dpx, dpy, h0);
    }
    if in.cut > 0.0 {
        m = cut_face(m, in.cut);
    }
    return light_ground(in.world, m, pixel);
}

// ------------------------------------------------- the ground, a pixel once
//
// What `fs_terrain` makes, worked out once for each pixel, whatever the
// number of triangles in it, from where the ground there is. See
// ground_once.rs.

// Of the ground's triangles: their depth (1 where there are none), and each
// pixel's `TerrainOut.world` as it is, with the way its triangle faces
// (`oct_fold`, 16 bits each).
@group(1) @binding(4) var ground_depth: texture_depth_2d;
@group(1) @binding(5) var<uniform> rays: Rays;
@group(1) @binding(6) var ground_place: texture_2d<u32>;

struct Rays {
    corner: vec4<f32>,
    right: vec4<f32>,
    down: vec4<f32>,
}

@vertex
fn vs_terrain_once(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((vi << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(vi & 2u) * 2.0, 0.0, 1.0);
}

@fragment
fn fs_terrain_mark(@builtin(position) clip: vec4<f32>) -> @builtin(frag_depth) f32 {
    return textureLoad(ground_depth, vec2<i32>(clip.xy), 0);
}

// `ground_place`, drawn with `ground_depth`.
@fragment
fn fs_terrain_under(in: TerrainOut) -> @location(0) vec4<u32> {
    let up = cross(dpdy(in.world), dpdx(in.world));
    // (A part at a time: what comes in is packed closer on Metal than a vector
    // of its own, and it casts only between sizes that are the same.)
    let at = vec3<u32>(bitcast<u32>(in.world.x), bitcast<u32>(in.world.y), bitcast<u32>(in.world.z));
    return vec4<u32>(at, pack_facing(oct_fold(up)));
}

// `pack2x16snorm`, which gave 0 for every triangle here on a Mac.
fn pack_facing(v: vec2<f32>) -> u32 {
    let parts = vec2<u32>(vec2<i32>(round(v * 32767.0))) & vec2<u32>(0xFFFFu);
    return parts.x | (parts.y << 16u);
}

// From the eye to one tile ahead at a pixel.
fn ground_ray(at: vec2<i32>) -> vec3<f32> {
    let px = vec2<f32>(at) + 0.5;
    return rays.corner.xyz + rays.right.xyz * px.x + rays.down.xyz * px.y;
}

// How the ground's place changes from pixel `at` to the next along `step`,
// between the two pixels of a pair as `dpdx` has it, the triangle that `at`
// is in (`from_eye` there, and facing `up`) reaching to both.
fn ground_step(at: vec2<i32>, from_eye: vec3<f32>, up: vec3<f32>, step: vec2<i32>) -> vec3<f32> {
    let side = 1 - 2 * (dot(at, step) & 1);
    let ray = ground_ray(at + step * side);
    let there = ray * (dot(up, from_eye) / dot(up, ray));
    return (there - from_eye) * f32(side);
}

@fragment
fn fs_terrain_once(@builtin(position) clip: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(clip.xy);
    let under = textureLoad(ground_place, at, 0);
    let world = bitcast<vec3<f32>>(under.xyz);
    let up = oct_unfold(unpack2x16snorm(under.w));
    let dpx = ground_step(at, world - g.camera_pos.xyz, up, vec2<i32>(1, 0)) * finer();
    let dpy = ground_step(at, world - g.camera_pos.xyz, up, vec2<i32>(0, 1)) * finer();
    let pixel = max(length(dpx.xz), length(dpy.xz));
    let h0 = height_at(world.xz);
    var m: GroundMat;
    if is_deep(world.xz, h0) {
        m = deep_bed(world, h0);
    } else {
        m = ground_material(world, dpx, dpy, h0);
    }
    return light_ground(world, m, pixel);
}

// ------------------------------------------------------- the kept ground
//
// While the camera, the ground and the weather hold still, what the ground
// is at each pixel does too, and it is most of the ground's cost: the frame
// after they settle stores it (`fs_terrain_keep`) and the frames after that
// read it back (`fs_terrain_kept`), lighting it afresh, so shadows, lights
// and water still move. Each pixel keeps the distance of the ground it
// stored, and a pixel whose ground is at another distance (one a soldier
// stood in front of, say, or a hill behind a hill) works it out as before.
// Ground that changes by itself (a faction's living land, puddles) is never
// stored. See docs/10-architecture.md ("the kept ground").

// Two images, each with the distance of the ground it holds: a pixel's
// fragments (a near slope and the far one behind it) write in no set order,
// so a pixel is read back only where both hold the same ground. A texel is
// written whole. `a` holds the colour as it is, `b` the normal (octahedral,
// 16 bits a component), the roughness and the occlusion (16 bits each) and
// the drawn height.
@group(1) @binding(0) var keep_a: texture_storage_2d<rgba32uint, write>;
@group(1) @binding(1) var keep_b: texture_storage_2d<rgba32uint, write>;
@group(1) @binding(2) var kept_a: texture_2d<u32>;
@group(1) @binding(3) var kept_b: texture_2d<u32>;

// A unit vector folded onto a square (-1 to 1 each way): Cigolle et al.,
// "A Survey of Efficient Representations for Independent Unit Vectors"
// (JCGT, 2014), with y up.
fn oct_fold(n: vec3<f32>) -> vec2<f32> {
    let p = n.xz / (abs(n.x) + abs(n.y) + abs(n.z));
    return select(oct_wrap(p), p, n.y >= 0.0);
}

fn oct_unfold(e: vec2<f32>) -> vec3<f32> {
    let y = 1.0 - abs(e.x) - abs(e.y);
    let xz = select(e, oct_wrap(e), y < 0.0);
    return normalize(vec3<f32>(xz.x, y, xz.y));
}

// The lower half of the sphere folded over the upper's square.
fn oct_wrap(v: vec2<f32>) -> vec2<f32> {
    return (1.0 - abs(v.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), v >= vec2<f32>(0.0));
}

@fragment
fn fs_terrain_keep(in: TerrainOut) -> @location(0) vec4<f32> {
    let dpx = dpdx(in.world) * finer();
    let dpy = dpdy(in.world) * finer();
    let pixel = max(length(dpx.xz), length(dpy.xz));
    // Deep water's ground is never stored, and never read back.
    let h0 = height_at(in.world.xz);
    let deep = is_deep(in.world.xz, h0);
    var m: GroundMat;
    if deep {
        m = deep_bed(in.world, h0);
    } else {
        m = ground_material(in.world, dpx, dpy, h0);
    }
    if in.cut > 0.0 {
        m = cut_face(m, in.cut);
    }
    if !deep && !m.moves {
        let at = vec2<i32>(in.clip.xy);
        let tag = bitcast<u32>(distance(in.world, g.camera_pos.xyz));
        textureStore(keep_a, at, vec4<u32>(tag, bitcast<vec3<u32>>(m.albedo)));
        // High and Ultra put the sixteenths of wet and of grass in the tag's
        // low byte (`fs_terrain_kept` compares the rest, and the distance
        // itself to KEPT_MATCH); Standard's tag is stored whole.
        textureStore(keep_b, at, vec4<u32>(
            select(tag, (tag & 0xFFFFFF00u) | kept_bits(m), g.quality.x > 0.5),
            pack2x16snorm(oct_fold(m.n)),
            pack2x16unorm(vec2<f32>(m.rough / PLAIN_GROUND, m.ao)),
            bitcast<u32>(m.ground),
        ));
    }
    return light_ground(in.world, m, pixel);
}

@fragment
fn fs_terrain_kept(in: TerrainOut) -> @location(0) vec4<f32> {
    let dpx = dpdx(in.world) * finer();
    let dpy = dpdy(in.world) * finer();
    let pixel = max(length(dpx.xz), length(dpy.xz));
    let h0 = height_at(in.world.xz);
    let at = vec2<i32>(in.clip.xy);
    let a = textureLoad(kept_a, at, 0);
    let b = textureLoad(kept_b, at, 0);
    let dist = distance(in.world, g.camera_pos.xyz);
    var m: GroundMat;
    let same = select(a.x == b.x, (a.x >> 8u) == (b.x >> 8u), g.quality.x > 0.5);
    if same && abs(bitcast<f32>(a.x) - dist) <= dist * KEPT_MATCH {
        // Stored ground was not under deep water, so there is no need to ask.
        let rough_ao = unpack2x16unorm(b.z);
        m = GroundMat(
            bitcast<vec3<f32>>(a.yzw),
            oct_unfold(unpack2x16snorm(b.y)),
            rough_ao.x * PLAIN_GROUND,
            rough_ao.y,
            vec3<f32>(0.0),
            bitcast<f32>(b.w),
            false,
            false,
            select(0.0, f32((b.x >> 4u) & 15u) / 15.0, g.quality.x > 0.5),
            select(0.0, f32(b.x & 15u) / 15.0, g.quality.x > 0.5),
        );
    } else if is_deep(in.world.xz, h0) {
        m = deep_bed(in.world, h0);
    } else {
        m = ground_material(in.world, dpx, dpy, h0);
    }
    if in.cut > 0.0 {
        m = cut_face(m, in.cut);
    }
    return light_ground(in.world, m, pixel);
}

// How near, as a share of the distance, a pixel's ground must be to the
// kept ground's to be the same: a few times a float's precision.
const KEPT_MATCH: f32 = 4e-6;

// The wet and the grass of a kept pixel, a sixteenth each (zero in the
// standard tier, whose tag is stored whole and whose wet and grass are 0).
fn kept_bits(m: GroundMat) -> u32 {
    return (u32(m.wet * 15.0 + 0.5) << 4u) | u32(m.grass * 15.0 + 0.5);
}

// ------------------------------------------------------------ living ground
//
// High and Ultra's grass follows what the map knows of its place (the
// `ecology` bake): lush and deeper green where the ground holds water, bleached
// on the dry, sunny rises, mossy and cool in shade, dark under trees, and
// varied over tens of tiles by a warped noise, so a meadow has a watershed
// and not one colour. It shifts only the plain grass and soil; the habitat's
// and the lands' own colours go over it, so a colour that says something
// (mud, bog, a faction's land) is never imitated, and the shifts are small
// beside the gap between a land's grass and another's.

// The varied tint's size: how far the macro noise swings the grass.
const ECO_MACRO: f32 = 1.0;

fn ecology_grass(grass: vec3<f32>, eco: vec3<f32>, xz: vec2<f32>) -> vec3<f32> {
    let moist = eco.x;
    let sun = eco.y;
    let canopy = eco.z;
    var c = grass;
    // Variation over tens of tiles, the lookup warped so it has no grain.
    let warp = vec2<f32>(vnoise(xz * 0.021 + vec2<f32>(3.0, 9.0)), vnoise(xz * 0.021 + vec2<f32>(11.0, 2.0))) - 0.5;
    let macro_a = smoothstep(0.25, 0.75, vnoise(xz * 0.014 + warp * 5.0));
    let macro_b = vnoise(xz * 0.045 + warp * 3.0 + vec2<f32>(40.0, 7.0));
    let hue = mix(vec3<f32>(1.11, 1.04, 0.76), vec3<f32>(0.87, 0.98, 1.13), macro_a);
    c = c * mix(vec3<f32>(1.0), hue * (0.84 + 0.3 * macro_b), ECO_MACRO);
    // Where the ground holds water the grass is deeper and bluer green.
    let lush = smoothstep(0.35, 0.9, moist);
    c = c * mix(vec3<f32>(1.0), vec3<f32>(0.86, 1.1, 0.84), lush * 0.7);
    // Dry, sunny rises are bleached toward straw.
    let bleach = smoothstep(0.4, 0.05, moist) * smoothstep(0.45, 0.85, sun);
    let straw = vec3<f32>(0.34, 0.28, 0.12) * clamp(luma(c) / 0.17, 0.7, 1.25);
    c = mix(c, straw, bleach * 0.6);
    // Shade (turned from the sun, and damp) is mossy and cool.
    let moss = smoothstep(0.42, 0.1, sun) * smoothstep(0.25, 0.6, moist);
    c = c * mix(vec3<f32>(1.0), vec3<f32>(0.8, 0.98, 0.9) * 0.88, moss * 0.7);
    // Under trees: dark, with the litter of leaves in it.
    let litter = vec3<f32>(0.075, 0.055, 0.025) * (0.7 + 0.6 * vnoise(xz * 1.9));
    c = mix(c, litter + c * 0.25, canopy * 0.6);
    return c;
}

// The palette's soil and the grass over it, at the water's edge: dark and
// damp.
fn ecology_soil(albedo: vec3<f32>, soil: vec3<f32>, eco: vec3<f32>) -> vec3<f32> {
    let damp = smoothstep(0.82, 1.0, eco.x);
    return mix(albedo, soil * 0.5, damp * 0.45);
}

// What the ground is at `world`, before it is lit. `dpx` and `dpy` are the
// position's screen derivatives, taken by the caller in uniform control flow.
fn ground_material(world: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>, h0: f32) -> GroundMat {
    let xz = world.xz;
    // The ground's true height, not the mesh's: a coarse chunk's triangles sit
    // a little off it, and colour, lighting and shoreline must not change when
    // a chunk changes level, so all of it is worked out here, per pixel.
    // `ground` has the relief on it; `h0` (the caller's `height_at`) is the
    // simulation's, which colour follows.
    let w = cliff_weight(xz);
    var ground = h0;
    var n: vec3<f32>;
    var parts = vec2<f32>(0.0);
    if w > 0.0 {
        // Cliff: forward differences every 0.12 tile, so the crags show; the
        // warp and the mass are the middle's for all three.
        let e = 0.12;
        let mass = mountain_mass(xz, h0);
        let warp = relief_warp(xz);
        parts = relief_parts(xz);
        ground = relief_at(xz, h0, w, mass, warp, parts);
        let px = xz + vec2<f32>(e, 0.0);
        let pz = xz + vec2<f32>(0.0, e);
        let hx = relief_at(px, height_at(px), cliff_weight(px), mass, warp, relief_parts(px));
        let hz = relief_at(pz, height_at(pz), cliff_weight(pz), mass, warp, relief_parts(pz));
        n = normalize(vec3<f32>(ground - hx, e, ground - hz));
    } else {
        // Smooth ground: the height a sample to either side, differenced,
        // from the slope map (the same as four bilinear heights).
        let e = 1.0 / g.map.x;
        let d = slope_at(xz);
        n = normalize(vec3<f32>(d.x, 2.0 * e, d.y));
    }
    let h = h0 / g.map.y;
    let slope = 1.0 - n.y;
    // How many tiles of ground a pixel covers.
    let pixel = max(length(dpx.xz), length(dpy.xz));
    var grit_tilt = vec2<f32>(0.0);

    // Painted palette: Grub-soaked soil low, grass mid, bone-white ridges high.
    // Albedos are authored in sRGB and converted to linear for lighting.
    let soil = srgb_to_linear(vec3<f32>(0.42, 0.31, 0.2));
    var grass = srgb_to_linear(vec3<f32>(0.4, 0.5, 0.22));
    // The land's own grass, its borders wobbled so they show neither the
    // tint's texels nor the discs the map was painted with. A map without
    // lands has a single clear texel, and nothing to look up.
    if textureDimensions(ground_tint).x > 1u {
        let tiles = f32(textureDimensions(heightmap).x - 1u) / g.map.x;
        let wobble = vec2<f32>(vnoise(xz * 0.07), vnoise(xz * 0.07 + vec2<f32>(37.0, 11.0))) - 0.5;
        let tint = textureSampleLevel(ground_tint, soft_sampler, (xz + wobble * 10.0) / tiles, 0.0);
        grass = mix(grass, srgb_to_linear(tint.rgb), tint.a);
    }
    // The habitat's own grass colour, its borders wobbled the same way. A map
    // without habitats has a single neutral texel, and nothing to look up.
    let look_tiles = f32(textureDimensions(ground_look).x);
    let has_look = textureDimensions(ground_look).x > 1u;
    var look_at = xz;
    var look = 0u;
    if has_look {
        look_at = look_aside(xz);
        look = look_on(look_at);
        let look_mult = textureSampleLevel(ground_look, soft_sampler, look_at / look_tiles, 0.0).rgb;
        grass = grass * look_mult * (255.0 / 128.0);
    }
    // The season on the grass: straw in a dry summer and dead grass in
    // winter, in drifts so a field is never one colour. The land's and the
    // habitat's own shades still show through it.
    let parched = g.haze.w;
    if parched > 0.0 {
        let shade_of = luma(grass) / 0.17;
        let drift = smoothstep(0.2, 0.8, vnoise(xz * 0.11 + vec2<f32>(5.0, 17.0)));
        grass = mix(grass, STRAW * clamp(shade_of, 0.6, 1.3), parched * mix(0.4, 0.65, drift));
    }
    // Living ground (High and Ultra): the grass follows the water, the sun
    // and the trees, under the habitat's and the lands' colours.
    var eco = vec4<f32>(0.0, 0.5, 0.0, 0.5);
    if g.quality.x > 0.5 {
        eco = textureSampleLevel(ecology, soft_sampler, xz / f32(textureDimensions(ecology).x), 0.0);
        if !REAL {
            grass = ecology_grass(grass, eco.rgb, xz);
        }
    }
    if REAL {
        grass = real_grass(grass, eco, xz);
    }
    let dry = srgb_to_linear(vec3<f32>(0.62, 0.55, 0.33));
    let bone = srgb_to_linear(vec3<f32>(0.85, 0.8, 0.68));
    let grass_in = off_shore(xz, h0);
    let dry_in = smoothstep(0.45, 0.6, h);
    var albedo = mix(soil, grass, grass_in);
    albedo = mix(albedo, dry, dry_in);
    albedo = mix(albedo, bone, smoothstep(0.62, 0.78, h));
    // Large-scale painterly variation so flat areas aren't flat colour.
    let v = vnoise(xz * 0.08) * 0.16 + vnoise(xz * 0.5) * 0.08;
    albedo = albedo * (0.88 + v);
    if g.quality.x > 0.5 {
        albedo = ecology_soil(albedo, soil, eco.rgb);
    }
    if REAL {
        albedo = mix(real_earth(albedo), albedo, grass_in * (1.0 - dry_in));
    }

    // Rock: where the surface is steeper than the walkable 0.6 a tile
    // (slope 0.14), its edge broken up by noise, with a dirt fringe around it
    // where the grass gives out. (Gentler ground has no rock, and skips the
    // noise.)
    var jitter = 0.0;
    var rock = 0.0;
    if w > 0.0 || slope > 0.14 {
        jitter = (fbm(xz * 0.9) - 0.5) * 0.06;
        // Ledges and crests inside the cliff zone are rock too.
        rock = max(smoothstep(0.19, 0.32, slope + jitter), smoothstep(0.02, 0.25, w));
    }
    let fringe = smoothstep(0.1, 0.18, slope + jitter) * (1.0 - rock);
    // (What has no weight is not worked out, here and below.)
    if fringe > 0.0 {
        albedo = mix(albedo, soil * (0.75 + 0.5 * vnoise(xz * 2.3)), fringe * 0.7);
    }

    // How much of the pixel is open grass (the meadow's wind shows on it).
    let grass_k = grass_in * (1.0 - dry_in) * (1.0 - fringe * 0.7) * (1.0 - rock);
    var snow_k = 0.0;
    // Grass where the palette is grass, soil elsewhere (dry, bone and the
    // dirt fringe are soil's), the small scale put on the palette. Fully
    // rock ground has none of it.
    var nd = n;
    var wet = 0.0;
    if rock < 1.0 {
        let grassy = grass_in * (1.0 - dry_in) * (1.0 - fringe * 0.7);
        let m = ground_blend(xz);
        var detail = GroundLayer(vec3<f32>(1.0), vec2<f32>(0.0));
        if grassy > 0.02 {
            detail = ground_layer(0, GRASS_MEAN, xz, dpx.xz, dpy.xz, m);
        }
        if grassy < 0.98 {
            let soil_detail = ground_layer(1, SOIL_MEAN, xz, dpx.xz, dpy.xz, m);
            detail = GroundLayer(
                mix(soil_detail.ratio, detail.ratio, grassy),
                mix(soil_detail.tilt, detail.tilt, grassy),
            );
        }
        // Mostly its light and dark: the texture's own hues would fight the land's tint.
        albedo = albedo * muted(detail.ratio, 0.35);
        // The surface, tilted by the ground's normal map (whiteout blend, the
        // map's plane being the ground's).
        // Steeper ground takes less of it, so it cannot turn the normal over.
        nd = normalize(vec3<f32>(n.x + detail.tilt.x * n.y, n.y, n.z + detail.tilt.y * n.y));
        // Pebbles and grit near the eye (nothing is worked out from far off,
        // or from a high camera). Their bumps are put on the normal after
        // the faction lands, which cover them.
        if pixel < GRIT_FAR && g.camera_pos.y - world.y < GRIT_EYE_HEIGHT {
            let bit = close_grit(albedo, xz, pixel, 1.0 - grassy * 0.85);
            albedo = bit.albedo;
            grit_tilt = bit.tilt * n.y;
        }

        // The habitat's ground over it: bog pools, flowers, gravel and the
        // like, the pattern the tile's own (a nearest lookup), its edge ragged
        // by the wobble.
        if has_look {
            let pattern = look & 15u;
            if pattern > 0u {
                let hg = habitat_ground(pattern, xz, pixel);
                albedo = mix(albedo, hg.albedo, hg.k);
                wet = hg.wet;
            }
        }
    }

    // Marks on the ground (and none on rock): mud where rain has soaked it,
    // worn tracks of bare dirt where armies have marched, turned earth where
    // trees were felled, scorch.
    var scar_uv = xz / f32(textureDimensions(scar_map).x);
    if REAL && !is_calm(xz, CALM_MARKS) {
        // A mark is kept by the tile: looked up a little aside, by noise, its
        // edge wanders instead of running straight from tile to tile.
        let aside = vec2<f32>(vnoise(xz * 0.9), vnoise(xz * 0.9 + vec2<f32>(19.0, 7.0))) - 0.5;
        let small = vec2<f32>(vnoise(xz * 2.9 + vec2<f32>(5.0, 31.0)), vnoise(xz * 2.9)) - 0.5;
        scar_uv = (xz + aside * 1.5 + small * 0.6) / f32(textureDimensions(scar_map).x);
    }
    let scar = textureSampleLevel(scar_map, soft_sampler, scar_uv, 0.0);
    if scar.r + scar.g + scar.b + scar.a > 0.03 && rock < 1.0 {
        let keep = 1.0 - rock;
        // Ragged edges: the noise moves where a mark begins, but not into
        // ground that has none of it (r or g of 0).
        let ragged = (nz(xz * 1.3) - 0.5) * 0.5;
        // Soaked ground is the soft ground's mud (`Footing::Soft`), so it
        // reads as a place a charge bogs down.
        let soaked = smoothstep(0.2, 0.55, scar.a + ragged) * smoothstep(0.0, 0.1, scar.a) * keep;
        if soaked > 0.0 {
            let mud = habitat_ground(GROUND_MUD, xz, pixel);
            albedo = mix(albedo, mud.albedo, soaked * mud.k);
            wet = max(wet, soaked * mud.wet);
        }
        let worn = smoothstep(0.25, 0.75, scar.b + ragged) * keep;
        let felled = smoothstep(0.2, 0.55, scar.r + ragged) * smoothstep(0.0, 0.1, scar.r) * keep;
        let burnt = smoothstep(0.2, 0.55, scar.g + ragged) * smoothstep(0.0, 0.1, scar.g) * keep;
        let turned = max(felled, worn * 0.5);
        var grit = 0.7;
        if turned > 0.0 {
            grit += 0.6 * nz(xz * 2.1);
        }
        // Grass is trodden down to bare earth; earth is trodden dark.
        let trod = mix(albedo * 0.42, srgb_to_linear(vec3<f32>(0.37, 0.29, 0.18)), grass_k);
        albedo = mix(albedo, trod * grit, worn * 0.85);
        albedo = mix(albedo, srgb_to_linear(vec3<f32>(0.27, 0.17, 0.1)) * grit, felled);
        if burnt > 0.0 {
            // Char, with drifts of grey ash over it.
            let ash = smoothstep(0.5, 0.75, fbm(xz * 0.55 + vec2<f32>(21.0, 8.0)));
            let char_colour = mix(srgb_to_linear(vec3<f32>(0.11, 0.1, 0.09)), srgb_to_linear(vec3<f32>(0.33, 0.31, 0.28)), ash);
            albedo = mix(albedo, char_colour * (0.6 + 0.8 * nz(xz * 3.1)), burnt);
        }
        wet = wet * (1.0 - max(worn, max(felled, burnt)));
        // Turned earth lies in clods.
        if turned > 0.0 {
            let clod = vec2<f32>(vnoise(xz * 3.3) - 0.5, vnoise(xz * 3.3 + vec2<f32>(6.0, 2.0)) - 0.5);
            nd = normalize(nd + vec3<f32>(clod.x, 0.0, clod.y) * 0.45 * turned);
        }
    }

    // A faction's land over the ground, where it has spread (and the ground
    // is not rock).
    var land_glow = vec3<f32>(0.0);
    var land_rough = 1.0;
    var landed = false;
    var land_k = 0.0;
    var land_moves = false;
    var puddled = false;
    let land = land_at(xz);
    // The noise moves the edge by at most a quarter, so under 0.05 of cover
    // is bare for certain.
    if land.r > 0.05 && rock < 1.0 {
        let keep = 1.0 - rock;
        let l = faction_land(xz, land.r, land.b * 255.0 / 4.0, pixel);
        let k = l.cover * keep;
        land_k = k;
        albedo = mix(albedo, l.albedo, k);
        wet = wet * (1.0 - k);
        nd = normalize(nd + vec3<f32>(l.tilt.x, 0.0, l.tilt.y) * keep);
        land_glow = l.glow * keep;
        land_rough = mix(1.0, l.rough, k);
        landed = k > 0.0;
        land_moves = l.moves && k > 0.0;
    }
    // The grit's bumps, over the ground and under what a land has covered.
    nd = normalize(nd + vec3<f32>(grit_tilt.x, 0.0, grit_tilt.y) * (1.0 - land_k));
    // Rain that has fallen: the earth darkens and shines, and puddles
    // collect in the hollows of flat ground, mirroring the sky. Rock sheds it.
    let soaked = g.misc.w * (1.0 - rock);
    if soaked > 0.0 {
        let flat_ground = 1.0 - smoothstep(0.015, 0.07, slope);
        // Puddles grow with the wet: none before it is well under way.
        let pool = smoothstep(0.78 - 0.2 * g.misc.w, 0.86 - 0.2 * g.misc.w, fbm(xz * 0.3 + vec2<f32>(13.0, 41.0)))
            * smoothstep(0.0, 0.3, g.misc.w) * flat_ground * (1.0 - fringe) * (1.0 - rock);
        albedo = albedo * mix(1.0, 0.72, soaked) * mix(1.0, 0.7, pool);
        if pool > 0.0 {
            nd = normalize(mix(nd, vec3<f32>(0.0, 1.0, 0.0), pool));
            wet = max(wet, pool);
            landed = true;
            // Standard looks mirror the sky here, which moves with the
            // camera, so a puddled pixel is never kept. High and Ultra
            // mirror it in `light_ground` from the wet this leaves, with
            // every other wet ground, and the pixel is kept.
            if g.quality.x < 0.5 {
                let to_eye = normalize(g.camera_pos.xyz - world);
                let r = reflect(-to_eye, nd);
                let mirror = 0.06 + 0.5 * pow(1.0 - max(dot(to_eye, nd), 0.0), 4.0);
                land_glow = land_glow + sky_color(vec3<f32>(r.x, abs(r.y), r.z), false) * mirror * pool;
                puddled = true;
            }
        }
    }
    // Snow that has settled: patches that grow into a blanket as more lies,
    // on ground that is not steep, over the dirt but not bare rock, and never
    // over what the game says with the ground (a faction's land and its glow,
    // soft footing and standing water) nor the riverbed under shallow water.
    let lying = snow_lying(look);
    if lying > 0.0 {
        let clings = 1.0 - smoothstep(0.08, 0.35, slope);
        let blanket = snow_blanket(xz, lying);
        let dry_bed = smoothstep(-0.05, 0.02, ground - water_surface(xz));
        let cover = blanket * clings * (1.0 - rock) * (1.0 - 0.6 * fringe) * (1.0 - land_k)
            * (1.0 - 0.8 * wet) * dry_bed;
        albedo = mix(albedo, SNOW_ALBEDO, cover * 0.92);
        nd = normalize(mix(nd, vec3<f32>(0.0, 1.0, 0.0), cover * 0.5));
        land_rough = mix(land_rough, 1.0, cover);
        snow_k = cover;
    }
    // Standing water shines.
    if wet > 0.0 {
        land_rough = min(land_rough, mix(1.0, 0.25, wet));
        landed = true;
    }

    var m: GroundMat;
    m.ground = ground;
    m.ao = 1.0;
    m.glow = land_glow;
    // A faction's land that pulses or glints, and puddles mirroring the
    // sky, change from frame to frame: they are never kept.
    m.moves = land_moves || puddled;
    if g.quality.x > 0.5 {
        // Sixteenths, so what is kept is what is lit.
        m.wet = floor(clamp(wet, 0.0, 1.0) * 15.0 + 0.5) / 15.0;
        m.grass = floor(clamp(grass_k * (1.0 - land_k) * (1.0 - snow_k) * (1.0 - wet), 0.0, 1.0) * 15.0 + 0.5) / 15.0;
    }
    if rock > 0.0 {
        let r = rock_surface(world, n, dpx, dpy);
        // Strata: bands of colour by height, wobbled sideways.
        let band = vnoise(vec2<f32>(world.y * 1.5 + vnoise(xz * 0.25) * 3.0, 3.0));
        let warm = vnoise(vec2<f32>(world.y * 0.4, 9.0));
        // Rock035's own colour is near black (mean 0.01 linear), so it gives the
        // pattern only: its brightness, relative to its mean, scales a stone
        // colour from the game's palette.
        let pattern = rock_pattern(r.albedo);
        let stone = srgb_to_linear(vec3<f32>(0.5, 0.45, 0.38)) * 0.8;
        var rc = stone * pattern * (0.78 + 0.44 * band) * mix(vec3<f32>(1.0), vec3<f32>(1.14, 0.98, 0.8), warm);
        // Higher stone is paler and cooler.
        rc = rc * mix(vec3<f32>(0.95), vec3<f32>(1.12, 1.14, 1.2), smoothstep(0.4, 0.9, h));
        // Crevices: the low parts of the relief are dark and get less sky.
        // (Steep ground no relief stands on has none of either.)
        let relieved = smoothstep(0.0, 0.2, w);
        let cavity = mix(1.0, mix(0.4, 1.0, smoothstep(0.05, 0.55, parts.x)), relieved);
        let tall = mix(1.0, mix(0.7, 1.0, smoothstep(0.0, 0.6, parts.y)), relieved);
        rc = rc * mix(1.0, cavity, 0.6);
        // Dust and soil settle on the ledges.
        rc = mix(rc, soil * 0.9, smoothstep(0.82, 0.95, n.y) * 0.3);
        // Snow lies on the ledges and crests.
        rc = mix(rc, SNOW_ALBEDO, lying * smoothstep(0.8, 0.95, n.y) * 0.6);
        m.albedo = mix(albedo, rc, rock);
        m.n = normalize(mix(nd, r.n, rock));
        m.rough = mix(1.0, max(r.rough, 0.75), rock);
        m.ao = mix(1.0, cavity * tall, rock);
    } else {
        m.albedo = albedo;
        m.n = nd;
        m.rough = select(PLAIN_GROUND, land_rough, landed);
    }
    return m;
}

// ------------------------------------------------------------------ water
//
// Standard looks (Battery and Balanced) keep the water as it was: one teal,
// a half-covering step at the shore. High and Ultra draw it as a body of
// water: the ground seen through it by how deep it is, a soft edge with a
// wet bank above it and foam running up it, a sky mirror by Fresnel, a
// current carrying the ripples, and silt in a flood (docs/31-surface-
// detail.md, "Water, stage 1"). `g.quality.x` is the tier, 0, 1 or 2.

// How strongly water takes each colour out of light that goes through a
// tile of it: red goes first, so shallows are clear and the deep is teal.
const WATER_ABSORB = vec3<f32>(5.5, 2.4, 1.8);
// The clear water's scattered colour, in a fen and elsewhere, and a flood's
// silt (sRGB, made linear where used).
const WATER_BODY = vec3<f32>(0.16, 0.36, 0.4);
const SILT_BODY = vec3<f32>(0.37, 0.27, 0.17);
// The ripples' pattern slides this far along the current in one cycle of
// the two-phase flow map, in tiles, and a cycle lasts this many seconds.
const FLOW_CYCLE_TILES: f32 = 0.9;
const FLOW_CYCLE_SECONDS: f32 = 1.8;
// How far above the water the bank stays wet, in tiles of height.
const WET_BANK: f32 = 0.16;
// Streaks and flotsam slide with the current in two phases that cross-fade,
// as the ripples do, each phase carried by the current for this long. Never
// time since launch times the current: where the current changes along a
// bank that grows without limit, and the pattern squeezes to noise.
const DRIFT_CYCLE_SECONDS: f32 = 4.0;

// Where the view ray to the ground point `world` crosses the water's
// surface: the point whose ripples, foam, shadow and mirror the pixel
// shows (the ground point itself lies below it, off to the far side).
fn surface_point(world: vec3<f32>, surface: f32) -> vec3<f32> {
    let cam = g.camera_pos.xyz;
    let above = cam.y - surface;
    let down = cam.y - world.y;
    if above < 0.02 || down <= above {
        return vec3<f32>(world.x, surface, world.z);
    }
    return cam + (world - cam) * (above / down);
}

// The ground's own steepness at `xz`, tiles of height a tile, from the
// slope map (the cliffs' relief is not in it).
fn bank_slope(xz: vec2<f32>) -> f32 {
    let d = slope_at(xz);
    return length(d) * g.map.x * 0.5;
}

// How wet the bank is at `xz` where the ground stands `above` (a negative
// `depth`, that is) over the water: soaked at the water's edge, drying
// upward, its top edge ragged.
fn wet_bank(xz: vec2<f32>, depth: f32) -> f32 {
    let ragged = (vnoise(xz * 3.1) - 0.5) * 0.1;
    return smoothstep(-WET_BANK, -0.01, depth + ragged);
}

// The water's colour in clear light, with the land's tint (a fen's brown,
// the highland's cold) and the season's on it. Tint comes from the
// ground-tint map where the map has lands, else the plain teal.
fn water_albedo(xz: vec2<f32>) -> vec3<f32> {
    var a = srgb_to_linear(select(WATER_BODY, vec3<f32>(0.11, 0.24, 0.24), REAL));
    if textureDimensions(ground_tint).x > 1u {
        let tiles = f32(textureDimensions(heightmap).x - 1u) / g.map.x;
        let tint = textureSampleLevel(ground_tint, soft_sampler, xz / tiles, 0.0);
        let land = srgb_to_linear(tint.rgb);
        // The hue of the land's grass, taken at the water's own brightness
        // and a third of the way.
        let hue = land / max(luma(land), 0.02);
        a = a * mix(vec3<f32>(1.0), clamp(hue, vec3<f32>(0.5), vec3<f32>(1.8)), 0.3 * tint.a);
    }
    // Autumn: leaf tannin warms it.
    return a * mix(vec3<f32>(1.0), vec3<f32>(1.35, 1.1, 0.7), 0.5 * g.air.w);
}

// Ripples carried by the current: two copies of the pattern slide down it,
// each fading in and out over a cycle, so the pattern runs on without
// stretching (the flow map's two phases). Stretched along the current, and
// steeper where it is fast.
fn flow_normal(xz: vec2<f32>, flow: vec2<f32>, t: f32, calm: f32) -> vec3<f32> {
    let speed = length(flow);
    let dir = flow / max(speed, 1e-4);
    let side = vec2<f32>(-dir.y, dir.x);
    let e = 0.15;
    let steep = 0.1 * (1.0 + 1.6 * smoothstep(0.15, 0.4, speed)) * calm;
    var n = vec3<f32>(0.0);
    for (var k = 0; k < 2; k++) {
        let ph = fract(t / FLOW_CYCLE_SECONDS + f32(k) * 0.5);
        let w = 1.0 - abs(2.0 * ph - 1.0);
        let q = xz - flow * (ph * FLOW_CYCLE_TILES / (FLOW_SCALE * 0.5));
        // In the current's frame: long along it, short across.
        let f = vec2<f32>(dot(q, dir) * 0.55, dot(q, side)) * 2.2 + vec2<f32>(f32(k) * 17.3, 5.1);
        let h = ripple(f, 0.0);
        let ha = ripple(f + vec2<f32>(e * 0.55, 0.0), 0.0);
        let hb = ripple(f + vec2<f32>(0.0, e), 0.0);
        let slope = vec2<f32>(ha - h, hb - h) / e * steep;
        let sw = dir * (slope.x * 0.55) + side * slope.y;
        n += w * vec3<f32>(-sw.x, 1.0, -sw.y);
    }
    return normalize(n);
}

// The water's depth at `xz` with the ground's heights blurred over a sample
// or two. The sample grid's contours zigzag (a bilinear height's level
// lines are straight in each cell and turn at its edges), and white water
// drawn to them traces the zigzag; blurred, the line runs smooth. Only in
// the shallows, which is where foam lies. `depth` is the unblurred depth at
// `xz` and `surface` the water's.
fn soft_depth(xz: vec2<f32>, surface: f32, depth: f32) -> f32 {
    if depth > 0.8 {
        return depth;
    }
    let d = 0.75 / g.map.x;
    let h = 0.25 * (
        height_at(xz + vec2<f32>(d, d)) + height_at(xz + vec2<f32>(-d, d))
        + height_at(xz + vec2<f32>(d, -d)) + height_at(xz + vec2<f32>(-d, -d))
    );
    return surface - h;
}

// White water along a shore: a band at the waterline that the swash runs
// up and drains from, broken into lace, with (Ultra) a thinner wave behind
// it. `depth` is how deep the water is here (blurred, `soft_depth`),
// `steep` the bank's steepness, `pixel` the tiles one pixel covers. The band
// begins a little off the very edge (the water's own edge is the ground's
// jagged contour, and a white line on it would outline every notch) and
// the lace's fine layers fade as a pixel grows to their size, so nothing
// flickers at a distance.
fn shore_foam(xz: vec2<f32>, depth: f32, steep: f32, pixel: f32, t: f32, ultra: bool) -> f32 {
    // A tenth of a tile of bank, and a few pixels wide when a pixel is more
    // than a few hundredths of a tile: a band of a pixel or two there is a
    // bright line that traces every notch of the water's edge.
    let band = clamp((0.1 + 2.5 * pixel) * steep, 0.03, 0.35);
    let swash = 0.5 + 0.5 * sin(vnoise(xz * 0.45) * 6.283 + t * 1.1);
    let reach = band * (0.4 + 0.9 * swash);
    let coarse = mix(0.5, vnoise(xz * 7.0 + vec2<f32>(t * 0.2, 0.0)), 1.0 - smoothstep(0.07, 0.14, pixel));
    let fine = mix(0.5, vnoise(xz * 17.0 - vec2<f32>(0.0, t * 0.3)), 1.0 - smoothstep(0.03, 0.06, pixel));
    let lace = smoothstep(0.3, 0.62, 0.7 * coarse + 0.3 * fine);
    let lead = smoothstep(0.0, reach * 0.5, depth);
    var f = lead * (1.0 - smoothstep(reach * 0.5, reach, depth)) * (0.55 + 0.45 * lace);
    if ultra {
        let r2 = reach * 2.2;
        let ring = smoothstep(reach * 1.25, r2, depth) * (1.0 - smoothstep(r2, r2 * 1.2, depth));
        f += ring * lace * 0.6 * (1.0 - swash);
    }
    return (clamp(f, 0.0, 1.0)) * select(1.0, 0.35, REAL);
}

// Specks that ride the current (flotsam): a grid slid along with the water
// in two phases that cross-fade (`DRIFT_CYCLE_SECONDS`), a few cells holding
// a speck, gone where a pixel is wider than they are.
fn flotsam(xz: vec2<f32>, flow: vec2<f32>, t: f32, pixel: f32) -> f32 {
    var out = 0.0;
    for (var k = 0; k < 2; k++) {
        let ph = fract(t / DRIFT_CYCLE_SECONDS + f32(k) * 0.5);
        let w = 1.0 - abs(2.0 * ph - 1.0);
        let q = (xz - flow * (ph * DRIFT_CYCLE_SECONDS)) * 3.0 + vec2<f32>(f32(k) * 13.0, f32(k) * 7.0);
        let cell = floor(q);
        let h = hash2(cell);
        let at = vec2<f32>(0.25) + 0.5 * vec2<f32>(hash2(cell + vec2<f32>(7.1, 3.3)), hash2(cell + vec2<f32>(13.7, 1.9)));
        let size = 0.08 + 0.06 * h;
        out += w * (1.0 - smoothstep(size * 0.55, size, distance(fract(q), at))) * step(0.94, h);
    }
    return out * (1.0 - smoothstep(0.03, 0.08, pixel));
}

// Streaks of white water where the current is fast, long along it, carried
// in two phases that cross-fade (`DRIFT_CYCLE_SECONDS`). The across layers
// (3.4 and 8 cycles a tile) fade as a pixel grows to their size.
fn rapids(xz: vec2<f32>, flow: vec2<f32>, t: f32, pixel: f32) -> f32 {
    let speed = length(flow);
    let dir = flow / max(speed, 1e-4);
    let side = vec2<f32>(-dir.y, dir.x);
    let coarse = 1.0 - smoothstep(0.07, 0.14, pixel);
    let fine = 1.0 - smoothstep(0.03, 0.06, pixel);
    var streak = 0.0;
    for (var k = 0; k < 2; k++) {
        let ph = fract(t / DRIFT_CYCLE_SECONDS + f32(k) * 0.5);
        let w = 1.0 - abs(2.0 * ph - 1.0);
        let q = xz - flow * (ph * DRIFT_CYCLE_SECONDS);
        let o = f32(k) * 5.7;
        let n = mix(0.5, vnoise(vec2<f32>(dot(q, dir) * 0.7 + o, dot(q, side) * 3.4)), coarse);
        let n2 = mix(0.5, vnoise(vec2<f32>(dot(q, dir) * 1.9 + 11.0 + o, dot(q, side) * 8.0)), fine);
        streak += w * smoothstep(0.55, 0.85, 0.65 * n + 0.35 * n2);
    }
    return streak * smoothstep(0.22, 0.38, speed);
}

// Light patterns the sun makes on a shallow bed: two warped ridged layers,
// bright where the layers' ridges cross.
fn caustics(xz: vec2<f32>, t: f32) -> f32 {
    let p = xz * 1.3;
    let warp = vec2<f32>(vnoise(p * 0.7 + vec2<f32>(t * 0.05, 0.0)), vnoise(p * 0.7 + vec2<f32>(9.0, -t * 0.04))) - 0.5;
    let a = ridged(p + vec2<f32>(t * 0.1, t * 0.06) + warp * 0.8);
    let b = ridged(mat2x2<f32>(0.8, 0.6, -0.6, 0.8) * p * 1.7 - vec2<f32>(t * 0.07, -t * 0.09));
    return pow(a * b, 1.6);
}

// Sparkle: a hash grid of tiny facets, each tilted its own way, a few of
// them flashing where they reflect the sun to the eye, only round the sun's
// own glitter path; gone at a distance where a facet is less than a pixel.
// Soft discs, not whole cells, and capped so one facet cannot blow out an
// anti-aliased pixel.
fn glitter(xz: vec2<f32>, v: vec3<f32>, wn: vec3<f32>, t: f32, pixel: f32) -> f32 {
    let along = dot(reflect(-v, wn), g.sun_dir.xyz);
    if along < 0.75 {
        return 0.0;
    }
    let q = xz * 6.0;
    let cell = floor(q);
    let h = hash2(cell);
    if h < 0.6 {
        return 0.0;
    }
    let h2 = hash2(cell + vec2<f32>(31.7, 5.3));
    let at = vec2<f32>(0.25) + 0.5 * vec2<f32>(h2, hash2(cell + vec2<f32>(3.1, 17.9)));
    let disc = 1.0 - smoothstep(0.12, 0.3, distance(fract(q), at));
    let facet = normalize(wn + vec3<f32>(h - 0.8, 0.0, h2 - 0.5) * 0.3);
    let spec = pow(max(dot(reflect(-v, facet), g.sun_dir.xyz), 0.0), 120.0);
    let twinkle = smoothstep(0.55, 0.95, 0.5 + 0.5 * sin(t * (2.5 + 4.0 * h) + h2 * 40.0));
    return min(spec * twinkle * disc * 1.6, 0.9) * smoothstep(0.75, 0.95, along) * (1.0 - smoothstep(0.06, 0.14, pixel));
}

struct WaterLights {
    // Light on the water's body from the fires and lamps round it.
    body: vec3<f32>,
    // Their reflections: a streak toward each from where the water mirrors it.
    streak: vec3<f32>,
};

// The lamps' and fires' light on water: the same lights, falls and flicker
// as `local_lights`, and a reflected streak of each (the highlight they
// leave on rippled water, long toward the eye).
fn water_lights(wp: vec3<f32>, wn: vec3<f32>, r: vec3<f32>) -> WaterLights {
    var out: WaterLights;
    out.body = vec3<f32>(0.0);
    out.streak = vec3<f32>(0.0);
//#if high
    var near = lights_at(wp.xz);
    while (near.x | near.y) != 0u {
        var i: u32;
        if near.x != 0u {
            i = countTrailingZeros(near.x);
            near.x &= near.x - 1u;
        } else {
            i = 32u + countTrailingZeros(near.y);
            near.y &= near.y - 1u;
        }
        var at: vec4<f32>;
        var tint: vec4<f32>;
        if i < 24u {
            at = g.lights[2u * i];
            tint = g.lights[2u * i + 1u];
        } else {
            at = g.lights_extra[2u * (i - 24u)];
            tint = g.lights_extra[2u * (i - 24u) + 1u];
        }
//#else
    let count = u32(g.light_meta.x);
    for (var i = 0u; i < count; i++) {
        let at = g.lights[2u * i];
        let tint = g.lights[2u * i + 1u];
//#endif
        let d = at.xyz - wp;
        let dist2 = dot(d, d);
        if dist2 >= at.w * at.w {
            continue;
        }
        let dist = sqrt(dist2);
        let reach = 1.0 - dist / at.w;
        let flicker = 0.9 + 0.1 * sin(g.misc.y * (7.0 + tint.w * 0.04) + tint.w * 3.1);
        let toward = d / max(dist, 1e-3);
        let facing = clamp(dot(wn, toward) * 0.6 + 0.4, 0.0, 1.0);
        out.body += tint.rgb * (facing * reach * reach * flicker);
        out.streak += tint.rgb * (pow(max(dot(r, toward), 0.0), 28.0) * reach * reach * flicker);
    }
    return out;
}

// The water's colour at a pixel whose ground point is `world`, for High and
// Ultra: `c_bed` is the lit ground there, `surface` the water's surface,
// `depth` its depth over the ground, `rv` the river map's texel (its level
// and the level alone) and `pixel` the tiles a pixel covers.
fn water_rebuilt(
    c_bed_lit: vec3<f32>,
    world: vec3<f32>,
    surface: f32,
    depth: f32,
    rv: vec2<f32>,
    pixel: f32,
) -> vec3<f32> {
    let ultra = g.quality.x > 1.5 && g.quality.y < 0.5;
    let t = g.misc.y;
    let xz = world.xz;
    let wp = surface_point(world, surface);
    let to_eye = g.camera_pos.xyz - wp;
    let dist = length(to_eye);
    let v = to_eye / max(dist, 1e-4);
    let up = vec3<f32>(0.0, 1.0, 0.0);
    let wd = water_data_at(xz);
    let steep = bank_slope(xz);

    // A flood: the rivers' rise over their own level, and the map-wide one.
    let swell = max(rv.x - rv.y, 0.0) + g.ext.x;
    let flood = smoothstep(0.03, 0.3, swell);

    // The surface: the current's ripples where the water runs (the map's
    // flow layer, slower toward the banks, doubled in a flood, as the
    // simulation's drift is), the wind's chop on still water.
    let shore = max(wd.a * SHORE_REACH - 0.5, 0.0);
    var flow = (wd.gb * 2.0 - 1.0) * FLOW_SCALE;
    flow = flow * mix(0.3, 1.0, smoothstep(0.0, 1.5, shore)) * mix(1.0, 2.0, smoothstep(0.01, 0.05, swell));
    let speed = length(flow);
    let calm = (1.0 + flood) / (1.0 + dist * 0.04);
    // How far the water runs here, 0 to 1: the two ripple patterns, the
    // current's and the wind's, cross-fade over a band of speeds (they are
    // unrelated, so a switch would be a seam).
    let current = smoothstep(0.01, 0.04, speed);
    var run = vec3<f32>(0.0, 1.0, 0.0);
    var still = vec3<f32>(0.0, 1.0, 0.0);
    if current > 0.0 {
        run = flow_normal(wp.xz, flow, t, calm);
    }
    if current < 1.0 {
        var drift = vec2<f32>(0.35, 0.21);
        if g.wind.z > 0.05 {
            drift = g.wind.xy / g.wind.z * 0.41;
        }
        still = water_normal(wp.xz, t, calm, drift);
    }
    let wn = normalize(mix(still, run, current));

    // Light through the water: each colour fades by the way it goes, red
    // first, so the ground shows clear in the shallows and the deep is the
    // water's own colour. A little of it is there from the edge on (haze),
    // so the shore reads. Silt makes it opaque and brown.
    var bed = c_bed_lit;
    if ultra && depth < 0.9 && pixel < 0.12 {
        let sunny = max(g.sun_dir.y, 0.0) * sunlight_soft(vec3<f32>(world.x, surface, world.z), up);
        // The light patterns are finer than a pixel at a distance: gone by then.
        let fade = 1.0 - smoothstep(0.05, 0.12, pixel);
        bed = bed * (1.0 + 1.6 * caustics(xz, t) * sunny * (1.0 - smoothstep(0.2, 0.9, depth)) * fade);
    }
    let path = distance(world, wp);
    let absorb = WATER_ABSORB * (1.0 + 3.0 * flood);
    let through = exp(-absorb * path);
    let haze = 0.22 * smoothstep(0.0, 0.05, depth) + 0.5 * flood;
    let body_share = max(vec3<f32>(1.0) - through, vec3<f32>(haze));
    // Silt is patchy: slow clouds of paler and darker water.
    let silt = srgb_to_linear(SILT_BODY) * (0.82 + 0.36 * vnoise(wp.xz * 0.5 + vec2<f32>(t * 0.04, 0.0)));
    let albedo = mix(water_albedo(xz), silt, flood);
    let sun = sunlight(wp, wn);
    let r = reflect(-v, wn);
    var body_light = g.sun_color.rgb * max(dot(wn, g.sun_dir.xyz), 0.0) * sun + ambient_light(wn);
    var streak = vec3<f32>(0.0);
    if u32(g.light_meta.x) > 0u {
        let wl = water_lights(wp, wn, r);
        // Water takes little of a lamp's light into its body: most of what
        // shows is the lamp's reflection.
        body_light = body_light + wl.body * 0.3;
        streak = wl.streak;
    }
    let body = finish(albedo * body_light, wp);
    let under = bed * (vec3<f32>(1.0) - body_share) + body * body_share;

    // The mirror: Fresnel (Schlick, from 7% rather than water's 2%: the
    // sky is half of how water looks from above), the sky and the cloud
    // banks in it, half as much in a flood.
    let fresnel = (0.07 + 0.93 * pow(1.0 - max(dot(v, wn), 0.0), 5.0)) * (1.0 - 0.5 * flood);
    let mirrored = vec3<f32>(r.x, abs(r.y), r.z);
    var sky = sky_color(mirrored, false);
    if g.light_meta.w > 0.02 {
        let cl = sky_clouds(mirrored, pow(max(dot(mirrored, g.sun_dir.xyz), 0.0), 3.0));
        sky = mix(sky, cl.rgb, cl.a);
    }
    // The sun's glint, its lobe widened with distance and with the pixel
    // (ripples smaller than a pixel average into a rougher surface) so it
    // does not shimmer, and kept to what bloom can take.
    let power = 500.0 / (1.0 + 25.0 * pixel + 0.01 * dist);
    let lobe = pow(max(dot(r, g.sun_dir.xyz), 0.0), power);
    var glint = g.sun_color.rgb * min(lobe * 4.0 * sqrt(power / 500.0) * sun, 0.5);
    if ultra {
        glint += g.sun_color.rgb * glitter(wp.xz, v, wn, t, pixel) * sun;
    }
    let keep = 1.0 - air_amount(wp, dist);
    var wc = mix(under, finish(sky * 0.8, wp), fresnel) + (glint + streak * 0.8) * keep;

    // White water: the falls, a flood's froth where the rise is steep (the
    // front of a swell), streaks where the current is fast, the swash up
    // the shore, and flotsam. Lit as the water's top.
    var froth = smoothstep(0.08, 0.3, water_fall(xz));
    if swell > 0.04 {
        let d = select(vec2<f32>(0.0, 0.5), vec2<f32>(0.5, 0.0), abs(flow.x) >= abs(flow.y));
        let front = abs((river_at(xz + d).x - river_at(xz + d).y) - (river_at(xz - d).x - river_at(xz - d).y));
        froth = max(froth, smoothstep(0.03, 0.14, front) * (0.55 + 0.45 * vnoise(wp.xz * 3.0 + vec2<f32>(t * 1.3, 0.0))));
        froth = max(froth, 0.35 * flood * rapids(wp.xz, flow, t, pixel));
    }
    if current > 0.0 {
        froth = max(froth, 0.5 * current * rapids(wp.xz, flow, t, pixel));
        if g.quality.y < 0.5 {
            froth = max(froth, 0.8 * current * flotsam(wp.xz, flow, t, pixel) * (1.0 + flood));
        }
    }
    let plain = select(1.0, 0.6, g.quality.y > 0.5);
    let edge = shore_foam(wp.xz, soft_depth(xz, surface, depth), max(steep, 0.15), pixel, t, ultra);
    // Fainter from a distance, where the band is a handful of pixels.
    let far = mix(1.0, 0.6, smoothstep(0.05, 0.15, pixel));
    froth = max(froth, edge * select(0.7, 1.0, ultra) * plain * far);
    if froth > 0.0 {
        let lit_foam = FOAM_ALBEDO * (g.sun_color.rgb * max(g.sun_dir.y, 0.0) * sun + ambient_light(up));
        wc = mix(wc, finish(lit_foam, wp), froth * (1.0 - 0.35 * flood));
    }

    // Frozen water: a pale sheet of ice, as in the standard look (only the
    // shallows freeze), over the bed and the ripples.
    let frozen = g.sky_top.w * (1.0 - smoothstep(0.3, 0.42, depth));
    if frozen > 0.0 {
        let cloudy = 0.8 + 0.35 * vnoise(wp.xz * 0.45 + vec2<f32>(3.0, 29.0));
        let crack = 1.0 - smoothstep(0.0, 0.03, abs(vnoise(wp.xz * 1.7) - 0.5));
        var ice = ICE_ALBEDO * cloudy * (1.0 - 0.35 * crack);
        ice = mix(ice, SNOW_ALBEDO, snow_blanket(wp.xz, g.light_meta.y));
        let lit_ice = ice * (g.sun_color.rgb * max(g.sun_dir.y, 0.0) * sun + ambient_light(up));
        let sheen = sky_color(reflect(-v, up), false) * 0.12;
        wc = mix(wc, finish(lit_ice + sheen, wp), frozen);
    }
    return wc;
}

// The water as the standard looks draw it (Battery and Balanced), as it was
// before the tiers: one teal over the ground, half covering at the shore.
fn water_standard(c_bed: vec3<f32>, world: vec3<f32>, surface: f32, depth: f32) -> vec3<f32> {
    let xz = world.xz;
    let water = srgb_to_linear(vec3<f32>(0.16, 0.36, 0.4));
    let wp = vec3<f32>(world.x, surface, world.z);
    let dist = distance(wp, g.camera_pos.xyz);
    let wn = water_normal(wp.xz, g.misc.y, 1.0 / (1.0 + dist * 0.04), vec2<f32>(0.35, 0.21));
    let v = (g.camera_pos.xyz - wp) / max(dist, 1e-4);
    let sun = sunlight(wp, wn);
    let lit = water * (g.sun_color.rgb * max(dot(wn, g.sun_dir.xyz), 0.0) * sun + ambient_light(wn));
    let r = reflect(-v, wn);
    let mirror = 0.1 + 0.9 * pow(1.0 - max(dot(v, wn), 0.0), 4.0);
    let up = vec3<f32>(r.x, abs(r.y), r.z);
    var sky = sky_color(up, false);
    if g.light_meta.w > 0.02 {
        // The cloud banks mirrored: the only place the sky above the
        // horizon shows from the usual camera.
        let cl = sky_clouds(up, pow(max(dot(up, g.sun_dir.xyz), 0.0), 3.0));
        sky = mix(sky, cl.rgb, cl.a);
    }
    let glint = g.sun_color.rgb * pow(max(dot(r, g.sun_dir.xyz), 0.0), 500.0) * 10.0 * sun;
    var wc = finish(mix(lit, sky * 0.8, mirror) + glint, wp);
    var cover = clamp(0.5 + depth * 1.5, 0.0, 0.92);
    // White water where a highland river falls to the reach below: the
    // surface drops steeply there (docs/27 stage 5). Churned streaks
    // that run with the time, over most of the water.
    let churn = smoothstep(0.08, 0.3, water_fall_live(xz));
    if churn > 0.0 {
        let streak = vnoise(wp.xz * 2.3 + vec2<f32>(g.misc.y * 1.7, g.misc.y * 1.1));
        let froth = churn * (0.55 + 0.45 * smoothstep(0.35, 0.7, streak));
        let up = vec3<f32>(0.0, 1.0, 0.0);
        let lit_foam = FOAM_ALBEDO * (g.sun_color.rgb * max(g.sun_dir.y, 0.0) * sun + ambient_light(up));
        wc = mix(wc, finish(lit_foam, wp), froth);
        cover = mix(cover, 1.0, froth);
    }
    // Frozen water: a pale sheet of ice, cracked and cloudy, with snow
    // lying on it as on the bank. It hides the bed and the ripples, and
    // is lit flat under the water's own shadow. Only the shallows and
    // fords freeze (as in the simulation, where only they can be
    // crossed); deep water stays open, with an icy rim.
    let frozen = g.sky_top.w * (1.0 - smoothstep(0.3, 0.42, depth));
    if frozen > 0.0 {
        let cloudy = 0.8 + 0.35 * vnoise(wp.xz * 0.45 + vec2<f32>(3.0, 29.0));
        let crack = 1.0 - smoothstep(0.0, 0.03, abs(vnoise(wp.xz * 1.7) - 0.5));
        var ice = ICE_ALBEDO * cloudy * (1.0 - 0.35 * crack);
        ice = mix(ice, SNOW_ALBEDO, snow_blanket(wp.xz, g.light_meta.y));
        let up = vec3<f32>(0.0, 1.0, 0.0);
        let lit_ice = ice * (g.sun_color.rgb * max(g.sun_dir.y, 0.0) * sun + ambient_light(up));
        let sheen = sky_color(reflect(-v, up), false) * 0.12;
        wc = mix(wc, finish(lit_ice + sheen, wp), frozen);
        cover = mix(cover, 1.0, frozen);
    }
    return mix(c_bed, wc, cover);
}

//#if high
//#else
// The ground under deep water, lit by the sun through one shadow tap and
// without the fires: the water covers all but a few percent of it.
fn deep_bed_light(m: GroundMat, world: vec3<f32>) -> vec3<f32> {
    let sun = max(dot(m.n, g.sun_dir.xyz), 0.0) * sunlight_soft(world, m.n);
    var c = finish(m.albedo * (g.sun_color.rgb * sun + ambient_light(m.n)), world);
    c = c * ground_shade(world);
    return c;
}
//#endif

// How much of the sky's light the ground at `world` keeps: valleys and the
// feet of slopes get less (fogged ground is the air's colour, not lit
// ground: it keeps less of this).
fn ground_shade(world: vec3<f32>) -> f32 {
    let skyward = textureSampleLevel(ground_occlusion, soft_sampler, world.xz / f32(textureDimensions(ground_occlusion).x), 0.0).r;
    let unfogged = 1.0 - air_amount(world, distance(world, g.camera_pos.xyz));
    return mix(1.0, skyward, g.air.y * unfogged);
}

// ------------------------------------------------- the ground's own light
//
// What High and Ultra add to the ground after the kept read, because it
// moves with the wind, the clock or the camera: the meadow's wind, the sky in
// every wet place, rain on the pools, sun through the canopy.

// The wind's strength for the meadow: 0.3 in a dead calm (the blades still
// sway a little, as the vertices do), 1 at the preview's breeze (0.7 tiles
// a second), more in a storm.
fn meadow_wind() -> f32 {
    return 0.3 + 0.7 * min(sqrt(g.wind.z / 0.7), 1.5);
}

// Where the gusts are strong (0 to 1): `gust_lean` is the maths the grass
// blades' vertices sway by (scenery.wgsl), so these bands lie where the
// blades lean.
fn meadow_bands(xz: vec2<f32>) -> f32 {
    return smoothstep(0.1, 0.55, clamp((gust_lean(xz) - 0.15) / 0.85, 0.0, 1.0));
}

// How strong the bands are at `xz` on ground that is `grass` open grass.
fn meadow_look_bands(xz: vec2<f32>, grass: f32) -> f32 {
    if grass <= 0.0 {
        return 0.0;
    }
    return meadow_bands(xz) * grass * (meadow_wind() * select(1.0, 0.4, g.quality.y > 0.5));
}

struct Meadow {
    albedo: vec3<f32>,
    glow: vec3<f32>,
}

// The wind on open grass: the bands of gust turn the blades to show their
// pale undersides, straw-yellow, a share that grows with the wind. Ultra adds
// a sheen at grazing angles and a glow where the sun is low behind the
// grass. All broad (tens of tiles across), so nothing shimmers; the sheen's
// streaks fade with the pixel's size.
fn meadow_wind_look(
    albedo: vec3<f32>,
    bands: f32,
    n: vec3<f32>,
    world: vec3<f32>,
    pixel: f32,
    shadow: f32,
) -> Meadow {
    var out: Meadow;
    out.glow = vec3<f32>(0.0);
    let pale = albedo * vec3<f32>(1.32, 1.2, 0.78) + vec3<f32>(0.012, 0.009, 0.0);
    out.albedo = mix(albedo, pale, min(bands * 0.45, 0.6));
    if g.quality.x > 1.5 {
        let to_eye = normalize(g.camera_pos.xyz - world);
        let graze = pow(1.0 - max(dot(n, to_eye), 0.0), 3.0);
        let lit = max(dot(n, g.sun_dir.xyz), 0.0) * shadow;
        let fine = 0.6 + 0.4 * vnoise(world.xz * 3.1 + vec2<f32>(g.misc.y * 0.8, 0.0));
        // Its streaks are a third of a tile: gone before a period is only a
        // few pixels.
        let far = 1.0 - smoothstep(0.04, 0.12, pixel);
        let sheen = graze * bands * lit * mix(1.0, fine, far) * 0.22;
        // Backscatter: looking toward a low sun through the grass.
        let toward = max(dot(-to_eye, g.sun_dir.xyz), 0.0);
        let low = 1.0 - smoothstep(0.25, 0.7, g.sun_dir.y);
        let back = pow(toward, 4.0) * low * bands * 0.35;
        out.glow = vec3<f32>(0.5, 0.42, 0.18) * g.sun_color.rgb * (sheen + back) * lit;
    }
    return out;
}

// Rain on a pool: rings spreading from drops, each cell's drops at their own
// times; a tilt for the normal. Ultra's, where the ground is soaked.
fn rain_rings(xz: vec2<f32>, pixel: f32) -> vec2<f32> {
    let cell_size = 0.9;
    let p = xz / cell_size;
    let cell = floor(p);
    let f = fract(p) - 0.5;
    let seed = hash2(cell);
    let t = fract(g.misc.y * (0.6 + 0.5 * hash2(cell + vec2<f32>(7.0, 3.0))) + seed);
    let centre = (vec2<f32>(hash2(cell + vec2<f32>(1.0, 5.0)), hash2(cell + vec2<f32>(9.0, 2.0))) - 0.5) * 0.5;
    let d = f - centre;
    let r = length(d);
    let radius = t * 0.5;
    let ring = exp(-pow((r - radius) * 14.0, 2.0)) * (1.0 - t) * (1.0 - t);
    let way = d / max(r, 1e-3);
    // A ring is about 0.07 tiles across: gone before it is thinner than a
    // pixel can hold steady.
    let fade = 1.0 - smoothstep(0.015, 0.04, pixel);
    return way * ring * fade * 0.35;
}

// The tiles a pixel covers at which the canopy's dapple has faded out.
const DAPPLE_GONE: f32 = 0.25;

// Sun through holes in the leaves, over ground the canopy has shaded
// (Ultra): sparse bright patches that drift a little with the wind. `lit` is
// the sun that reached the ground, 0 under a crown.
fn dapple(xz: vec2<f32>, canopy: f32, lit: f32, pixel: f32) -> f32 {
    let drift = vec2<f32>(g.misc.y * 0.05, g.misc.y * 0.03);
    let a = vnoise(xz * 0.9 + drift);
    let b = vnoise(xz * 2.3 - drift * 2.0 + vec2<f32>(5.0, 1.0));
    let holes = smoothstep(0.62, 0.8, a * 0.65 + b * 0.35);
    let far = 1.0 - smoothstep(0.1, DAPPLE_GONE, pixel);
    return holes * far * canopy * (1.0 - lit);
}

//#if high
// ------------------------------------------------------------ ground marks
//
// What fights leave on the ground (`trample_map`): the earth trodden into
// ruts that catch the light and hold the rain, snow trodden back to soil,
// blood stained into the soil, char under fires.

const MARKS_WINDOW: f32 = 128.0;
// How far the window's edge fades out the marks, in tiles (trample.rs EDGE).
const MARKS_EDGE: f32 = 12.0;
// How deep a full rut is, in tiles: the normal tilts by the map's slope times it.
const RUT_DEPTH: f32 = 0.2;
// Trodden soil's and char's colour (sRGB, made linear where used).
const TROD_SOIL = vec3<f32>(0.31, 0.23, 0.15);
const BLOOD_FRESH = vec3<f32>(0.30, 0.012, 0.008);
const BLOOD_DRIED = vec3<f32>(0.075, 0.02, 0.014);

// The marks at `xz`, faded out toward the window's edge and by the share
// drawn: x trodden, y blood, z scorch, w fresh. All zero outside.
fn marks_fade(xz: vec2<f32>) -> f32 {
    let o = g.marks.xy;
    let inside = min(min(xz.x - o.x, o.x + MARKS_WINDOW - xz.x), min(xz.y - o.y, o.y + MARKS_WINDOW - xz.y));
    return smoothstep(0.0, MARKS_EDGE, inside) * g.marks.z;
}

// What the marks do to the ground's light (`light_ground`, after the kept
// ground is read, so the kept ground does not know of them): `albedo`,
// the normal, how wet it is, its roughness and the share of grass left.
struct Marked {
    albedo: vec3<f32>,
    n: vec3<f32>,
    wet: f32,
    rough: f32,
    grass: f32,
};

fn marked_ground(
    xz: vec2<f32>,
    pixel: f32,
    albedo_in: vec3<f32>,
    n_in: vec3<f32>,
    wet_in: f32,
    rough_in: f32,
    grass_in: f32,
    depth: f32,
) -> Marked {
    var r: Marked;
    r.albedo = albedo_in;
    r.n = n_in;
    r.wet = wet_in;
    r.rough = rough_in;
    r.grass = grass_in;
    // Flat, dry ground only: not on cliffs, not under the water.
    let flat_ground = smoothstep(0.72, 0.9, n_in.y) * (1.0 - smoothstep(-0.02, 0.1, depth));
    let fade = marks_fade(xz);
    if fade <= 0.0 || flat_ground <= 0.0 {
        return r;
    }
    let uv = xz / MARKS_WINDOW;
    let raw = textureSampleLevel(trample_map, rock_sampler, uv, 0.0);
    let mk = raw * fade;
    if mk.x + mk.y + mk.z <= 0.01 {
        return r;
    }
    var albedo = albedo_in;
    // The marks' own grain: a ragged edge, and grit in what is turned up.
    let ragged = (nz(xz * 2.7) - 0.5) * 0.3;
    let grit = 0.75 + 0.5 * nz(xz * 5.3 + vec2<f32>(3.0, 9.0));
    // Rut depth tilts the normal: the slope of the map across a texel (a
    // finer map only helps close to the eye, so it fades as a pixel grows).
    let texel = 1.0 / f32(textureDimensions(trample_map).x);
    let per = 1.0 / (MARKS_WINDOW * texel);
    let fine = 1.0 - smoothstep(0.5 * texel * MARKS_WINDOW, 2.0 * texel * MARKS_WINDOW, pixel);
    var tilt = vec2<f32>(0.0);
    if fine > 0.0 && mk.x > 0.02 {
        let cx = textureSampleLevel(trample_map, rock_sampler, uv + vec2<f32>(texel, 0.0), 0.0).x;
        let cz = textureSampleLevel(trample_map, rock_sampler, uv + vec2<f32>(0.0, texel), 0.0).x;
        tilt = -vec2<f32>(cx - raw.x, cz - raw.x) * per * RUT_DEPTH * select(1.0, 0.22, REAL) * fine * fade;
    }
    // (The realistic look bares the soil only where many have trodden: one
    // man's standing place is pressed grass, not a clod of earth.)
    let trod = mk.x + ragged * smoothstep(0.0, 0.1, mk.x);
    let comp = select(smoothstep(0.03, 0.38, trod), 0.85 * smoothstep(0.12, 1.0, trod), REAL) * flat_ground;
    r.n = normalize(n_in + vec3<f32>(tilt.x, 0.0, tilt.y) * flat_ground);
    // Trodden earth: bare soil in place of grass, a little darker, turned
    // soil lying in grit; wetter while fresh.
    let soil = srgb_to_linear(TROD_SOIL) * grit;
    // Where snow lies, the tracks show the soil under it.
    let snowy = smoothstep(0.35, 0.62, albedo.b) * smoothstep(0.0, 0.05, snow_lying(look_on(xz)));
    let reveal = smoothstep(0.03, 0.3, mk.x) * flat_ground;
    albedo = mix(albedo, soil * 0.8, reveal * snowy * 0.92);
    albedo = mix(albedo, soil, comp * 0.8 * (1.0 - snowy));
    albedo = albedo * (1.0 - 0.3 * comp * mk.w);
    r.grass = grass_in * (1.0 - smoothstep(0.02, 0.35, mk.x * 1.5));
    // Blood: a dark stain soaked into the soil; red and wet while fresh with
    // Full blood, drying brown.
    let stain = smoothstep(0.08, 0.5, mk.y + ragged * smoothstep(0.0, 0.1, mk.y)) * flat_ground;
    if stain > 0.0 {
        if g.marks.w > 0.5 {
            let red = mix(BLOOD_DRIED, BLOOD_FRESH, mk.w);
            albedo = mix(albedo, red * grit, stain * 0.85);
            r.wet = max(r.wet, stain * mk.w * 0.7);
        } else {
            albedo = mix(albedo, albedo * vec3<f32>(0.42, 0.36, 0.34), stain * 0.7);
        }
        r.grass = r.grass * (1.0 - stain * 0.6);
    }
    // Char under fires and fallen walls, with a little grey ash over it.
    let char_k = smoothstep(0.1, 0.55, mk.z + ragged * smoothstep(0.0, 0.1, mk.z)) * flat_ground;
    if char_k > 0.0 {
        let ash = smoothstep(0.55, 0.8, fbm(xz * 0.9 + vec2<f32>(21.0, 8.0))) * (1.0 - mk.z * 0.5);
        let burnt = mix(srgb_to_linear(vec3<f32>(0.1, 0.095, 0.09)), srgb_to_linear(vec3<f32>(0.34, 0.32, 0.29)), ash) * grit;
        albedo = mix(albedo, burnt, char_k * 0.9);
        r.grass = r.grass * (1.0 - char_k);
        r.wet = r.wet * (1.0 - char_k);
    }
    r.albedo = albedo;
    // Ruts hold the rain and shine while fresh.
    let rained = smoothstep(0.1, 0.5, g.misc.w);
    r.wet = max(r.wet, max(comp * rained * 0.9, mk.w * comp * 0.3));
    r.rough = min(r.rough, mix(PLAIN_GROUND, 0.5, mk.w * stain));
    return r;
}

//#endif
// The ground's pixel lit, under its water, through the fog of war. `pixel`
// is the tiles one pixel covers there.
fn light_ground(world: vec3<f32>, m: GroundMat, pixel: f32) -> vec4<f32> {
    let xz = world.xz;
    let ground = m.ground;
    // The water's surface here: the water line, raised to the tile's own
    // level and where a river is up (eased between tile centres, so it
    // steps down where a highland river falls).
    let rv = river_at(xz);
    let surface = g.misc.x + rv.x;
    let depth = surface - ground;
    let tier = g.quality.x;
//#if high
    var albedo = m.albedo;
    var rough = m.rough;
    var wetness = m.wet;
    var n = m.n;
    var emit = vec3<f32>(0.0);
    var bands = 0.0;
    var canopy = 0.0;
    var ringed = n;
    if !m.deep {
        emit = m.glow;
        if depth <= 0.0 && depth > -WET_BANK {
            // The bank above the water is wet: darker, and it takes the
            // sun's highlight.
            let wb = wet_bank(xz, depth) * (1.0 - g.sky_top.w) * (1.0 - 0.5 * g.light_meta.y);
            albedo = albedo * mix(1.0, 0.62, wb);
            rough = min(rough, mix(PLAIN_GROUND, 0.42, wb));
            wetness = max(wetness, wb * 0.6);
        }
        var grass = m.grass;
        if g.marks.z > 0.0 && g.fx.x < 5.5 {
            let marked = marked_ground(xz, pixel, albedo, n, wetness, rough, grass, depth);
            albedo = marked.albedo;
            n = marked.n;
            wetness = marked.wet;
            rough = marked.rough;
            grass = marked.grass;
        }
        bands = meadow_look_bands(xz, grass);
        ringed = n;
        if tier > 1.5 && g.fx.x < 6.5 && g.misc.w > 0.4 && wetness > 0.7 {
            // Rain on the pools.
            let tilt = rain_rings(xz, pixel) * smoothstep(0.4, 0.8, g.misc.w);
            ringed = normalize(n + vec3<f32>(tilt.x, 0.0, tilt.y));
        }
        if tier > 1.5 && g.fx.x < 7.5 && pixel < DAPPLE_GONE {
            canopy = textureSampleLevel(ecology, soft_sampler, xz / f32(textureDimensions(ecology).x), 0.0).b;
        }
    }
    // The sun through one tap, for the meadow's sheen, the canopy's dapple
    // and deep water's ground. (One call for them all, as with the other
    // lights below: each call is a copy of all its code, and copies of the
    // shadows' made the whole ground slower.)
    var soft = 0.0;
    if m.deep || (tier > 1.5 && (bands > 0.0 || canopy > 0.05)) {
        soft = sunlight_soft(world, select(ringed, n, bands > 0.0));
    }
    if bands > 0.0 {
        let meadow = meadow_wind_look(albedo, bands, n, world, pixel, soft);
        albedo = meadow.albedo;
        emit = emit + meadow.glow;
    }
    n = ringed;
    if !m.deep && wetness > 0.0 {
        // Every wet place mirrors the sky, the wetter the more, and a
        // mirror shows the sky instead of what is under it: a puddle
        // is nearly all sky at a graze, mud and the damp bank keep
        // their colour. Half as much under Clarity, where mud has to
        // stay brown.
        let to_eye = normalize(g.camera_pos.xyz - world);
        let r = reflect(-to_eye, n);
        let sky_share = select(1.0, 0.5, g.quality.y > 0.5);
        let graze = pow(1.0 - max(dot(to_eye, n), 0.0), 3.0);
        let mirror = select(0.05 + 0.7 * graze, 0.03 + 0.25 * graze, REAL) * wetness * wetness * sky_share;
        albedo = albedo * (1.0 - mirror);
        var mirrored = sky_color(vec3<f32>(r.x, abs(r.y), r.z), false);
        if REAL {
            mirrored = dulled(mirrored);
        }
        emit = emit + mirrored * mirror;
        // (A low sun's highlight makes a white sheet of every pool: the
        // realistic look leaves them the sky alone.)
        if !REAL {
            rough = min(rough, mix(PLAIN_GROUND, 0.25, wetness));
        }
    }
    // (Where the one tap finds full sun there is no shade to dapple.)
    if canopy > 0.05 && soft < 1.0 {
        let spot = dapple(xz, canopy, soft, pixel);
        emit = emit + albedo * g.sun_color.rgb * max(dot(n, g.sun_dir.xyz), 0.0) * spot * 0.6;
    }
    // Rain on flat ground: a sun behind broken cloud has no highlight, or
    // every pool between here and it is a white sheet. So with the moon, and mostly with a
    // low sun over a bog.
    if REAL && rough < PLAIN_GROUND {
        rough = mix(rough, PLAIN_GROUND, max(max(smoothstep(0.15, 0.45, g.misc.w), g.sun_dir.w), 0.6) * smoothstep(0.75, 0.9, n.y));
    }
    var direct = 0.0;
    var sky = ambient_light(n);
    var open = 1.0;
    var lamps = vec3<f32>(0.0);
    if m.deep {
        // Without the fires: the water covers all but a few percent of it.
        direct = max(dot(n, g.sun_dir.xyz), 0.0) * soft;
    } else {
        direct = sun_ndl(n, world);
        sky += ground_bounce(world, n);
        open = ground_contact(world);
        lamps = local_lights(world, n);
    }
    // The lighting model follows the roughness alone (a glow of any size
    // must not switch plain ground to the highlight's), the glow added
    // to either.
    let glossy = !m.deep && rough <= 1.5;
    if glossy {
        open = m.ao * open;
    }
    var c = albedo * (g.sun_color.rgb * direct + sky * open + lamps);
    if glossy {
        let gloss = gloss_of(albedo, n, world, rough, 0.0, open, 0.0);
        c = c + gloss.spec * g.sun_color.rgb * direct + gloss.env;
    }
    c = finish(c + emit, world) * ground_shade(world);
//#else
    var c: vec3<f32>;
    if m.deep {
        c = deep_bed_light(m, world);
    } else {
        if m.rough > 1.5 {
            c = shade_ao(m.albedo, m.n, world, ground_contact(world), m.glow);
        } else {
            c = shade_material(m.albedo, m.n, world, m.rough, 0.0, m.ao * ground_contact(world), m.glow);
        }
        c = c * ground_shade(world);
    }
//#endif

    // Water below the water level (its own surface is laid over the bed where
    // water.rs draws it).
    if depth > 0.0 && !(WATER_SURFACE && tier > 0.5) {
        if tier < 0.5 {
            c = water_standard(c, world, surface, depth);
        } else {
            c = water_rebuilt(c, world, surface, depth, rv, pixel);
        }
    }
    return vec4<f32>(veil(c, xz), 1.0);
}

// ---------------------------------------------------------------- regiments

struct BlockOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(perspective, centroid) world: vec3<f32>,
    @location(1) @interpolate(perspective, centroid) normal: vec3<f32>,
    @location(2) @interpolate(perspective, centroid) color: vec4<f32>,
};

// Unit box corners: x across the frontage, y up, z along the facing.
const BOX_POS = array<vec3<f32>, 8>(
    vec3<f32>(-0.5, 0.0, -0.5), vec3<f32>(0.5, 0.0, -0.5),
    vec3<f32>(0.5, 1.0, -0.5), vec3<f32>(-0.5, 1.0, -0.5),
    vec3<f32>(-0.5, 0.0, 0.5), vec3<f32>(0.5, 0.0, 0.5),
    vec3<f32>(0.5, 1.0, 0.5), vec3<f32>(-0.5, 1.0, 0.5),
);
// Five faces (no bottom), two triangles each.
const BOX_IDX = array<u32, 30>(
    0u, 2u, 1u, 0u, 3u, 2u, // back
    4u, 5u, 6u, 4u, 6u, 7u, // front
    0u, 4u, 7u, 0u, 7u, 3u, // left
    1u, 2u, 6u, 1u, 6u, 5u, // right
    3u, 7u, 6u, 3u, 6u, 2u, // top
);
const BOX_NORMAL = array<vec3<f32>, 5>(
    vec3<f32>(0.0, 0.0, -1.0), vec3<f32>(0.0, 0.0, 1.0),
    vec3<f32>(-1.0, 0.0, 0.0), vec3<f32>(1.0, 0.0, 0.0),
    vec3<f32>(0.0, 1.0, 0.0),
);

@vertex
fn vs_block(
    @builtin(vertex_index) vi: u32,
    @location(0) pos: vec2<f32>,
    @location(1) facing: vec2<f32>,
    @location(2) size: vec3<f32>,
    @location(3) color: vec4<f32>,
    @location(4) lift: f32,
) -> BlockOut {
    return block_vertex(vi, pos, facing, size, color, lift);
}

fn block_vertex(
    vi: u32,
    pos: vec2<f32>,
    facing: vec2<f32>,
    size: vec3<f32>,
    color: vec4<f32>,
    lift: f32,
) -> BlockOut {
    let corner = BOX_POS[BOX_IDX[vi]];
    let n_local = BOX_NORMAL[vi / 6u];
    let fwd = vec2<f32>(facing.x, facing.y);
    let right = vec2<f32>(-facing.y, facing.x);
    let xz = pos + right * (corner.x * size.x) + fwd * (corner.z * size.z);
    // Drape over the terrain: each column sits on the ground beneath it.
    // A negative height is drawn as positive (see `vs_block_shadow`).
    let ground = ground_at(xz);
    let world = vec3<f32>(xz.x, ground + lift + corner.y * abs(size.y), xz.y);
    var out: BlockOut;
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    let nxz = right * n_local.x + fwd * n_local.z;
    out.normal = normalize(vec3<f32>(nxz.x, n_local.y, nxz.y));
    out.color = color;
    return out;
}

// The boxes' shadows. A box given a negative height (smoke, dust and
// flames) casts none: it is folded away here.
@vertex
fn vs_block_shadow(
    @builtin(vertex_index) vi: u32,
    @location(0) pos: vec2<f32>,
    @location(1) facing: vec2<f32>,
    @location(2) size: vec3<f32>,
    @location(3) color: vec4<f32>,
    @location(4) lift: f32,
) -> BlockOut {
    var out = block_vertex(vi, pos, facing, size, color, lift);
    if size.y < 0.0 {
        // Outside the clip volume (a w of 0 would divide by zero).
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    }
    return out;
}

@fragment
fn fs_block(in: BlockOut) -> @location(0) vec4<f32> {
    // color.a is the selection highlight strength.
    let albedo = srgb_to_linear(in.color.rgb);
    let c = shade(albedo, in.normal, in.world);
    // Not veiled: boxes are what the side is shown (remembered buildings,
    // the building ghost, bars and marks), so they stay readable in fog.
    return vec4<f32>(c + albedo * in.color.a * 0.8, 1.0);
}

// ---------------------------------------------------------------- soldiers
//
// Real soldier models: each vertex follows up to four bones, and the bone
// texture holds, per animation frame, a 3 × 4 matrix per bone that moves a
// vertex from where it is stored into that frame's pose. Each instance names
// two frame rows and how far to blend between them; the vertex blends its
// bones' matrices by their weights (linear blend skinning).
//
// Skinning happens once a frame, in `cs_skin`, before any pass draws: it
// poses every vertex of every soldier the frame draws and keeps its world
// position, normal and tangent. The shadow pass and the world pass then read
// those (`skin_pos`, `skin_shade`) and only transform them. A soldier's
// vertices lie together, `skin_origin[instance] + vertex_index` being the
// first (see `soldiers.rs`). Models painted in vertex colours draw with
// `vs_soldier` and `fs_soldier`; textured ones with `vs_soldier_textured`
// and `fs_soldier_textured`, which read the three layers of the maps their
// models wear (albedo and team mask, normal with occlusion and roughness,
// emitted light with metalness): group 2, a family of models at a time
// (`families.rs`).

@group(1) @binding(0) var<storage, read> skin_pos: array<f32>;
@group(1) @binding(4) var<storage, read> skin_shade: array<u32>;
@group(1) @binding(5) var<storage, read> skin_origin: array<u32>;
// The shared surface detail: two layers (albedo and cavity, relief) per
// class, repeating (`DetailClass` in gc_assets/src/detail.rs).
@group(1) @binding(6) var detail_array: texture_2d_array<f32>;
@group(1) @binding(7) var detail_sampler: sampler;

// The maps of the models being drawn, as sRGB and as linear, and whether they
// are of glass (x).
@group(2) @binding(0) var maps_sampler: sampler;
@group(2) @binding(1) var maps_srgb: texture_2d_array<f32>;
@group(2) @binding(2) var maps_linear: texture_2d_array<f32>;
@group(2) @binding(3) var<uniform> maps_are: vec4<u32>;

// The skinning pass's own bindings, in the same group of its own pipeline.
@group(1) @binding(8) var bones: texture_2d<f32>;
@group(1) @binding(10) var<storage, read> instances: array<u32>;
@group(1) @binding(11) var<storage, read> jobs: Jobs;
@group(1) @binding(12) var<storage, read_write> out_pos: array<f32>;
@group(1) @binding(13) var<storage, read_write> out_shade: array<u32>;
// Every drawn soldier's final bone matrices (three rows of four floats a
// bone), written by `cs_pose` and read by `cs_skin`.
@group(1) @binding(15) var<storage, read_write> palette: array<vec4<f32>>;
// Shared skeletons, their joint poses and each fitted model's fixes (see
// `AnimGpu` in soldiers.rs for the layout), as vectors of four floats.
@group(1) @binding(16) var<storage, read> anim: array<vec4<u32>>;

// A family's vertices, and the threads of the pass that pose figures of it:
// the first, and one past the last (`Turns` in families.rs).
@group(2) @binding(4) var<storage, read> set_vertices: array<SetVertex>;
@group(2) @binding(5) var<uniform> turn: vec2<u32>;

// A model vertex as stored (`ModelVertex`), in words.
struct SetVertex {
    // x and y, 16-bit signed, in 1/4096 tiles
    xy: u32,
    // z likewise; the high half holds the team weight and material plus one
    zw: u32,
    bones: u32,
    weights: u32,
    normal: u32,
    tangent: u32,
    color: u32,
    uv: u32,
};

// A run of soldiers of one model at one level of detail. `run`: their first
// instance, the first vertex of the level's vertices and how many there are,
// and the first output slot. `pose`: the first palette entry of the run's
// first soldier, the model's bones (each soldier has that many entries),
// where the model's fit starts in `anim` (0 for a model posed from bone
// rows), and the run's first soldier counted over the frame. A skinning
// thread belongs to the last job whose slot is at or before it, a posing
// workgroup to the last whose first soldier is.
struct Job {
    run: vec4<u32>,
    pose: vec4<u32>,
};

struct Jobs {
    // x: jobs, y: soldiers posed
    count: vec4<u32>,
    job: array<Job>,
};

struct SoldierIn {
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) instance: u32,
    // The team weight (0 to 255) and the material plus one.
    @location(0) team_material: vec2<u32>,
    // The tangent's last two bytes; the second is the bitangent's handedness.
    @location(1) tangent_w: vec2<f32>,
    @location(2) vcolor: vec4<f32>,
    @location(3) vuv: vec2<f32>,
    // y: selection highlight
    @location(4) flags: vec4<f32>,
    @location(5) team_color: vec4<f32>,
    // The normal's z byte, then the detail classes (four bits each).
    @location(6) detail_classes: vec2<u32>,
//#if high
    // The instance's lift above the ground (the hem is for those on it).
    @location(7) lift: f32,
//#endif
};

struct SoldierOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(perspective, centroid) world: vec3<f32>,
    @location(1) @interpolate(perspective, centroid) normal: vec3<f32>,
    @location(2) @interpolate(perspective, centroid) color: vec3<f32>,
    @location(3) @interpolate(perspective, centroid) highlight: f32,
    // A far mesh's vertex: roughness, metal, occlusion and 1; else zeros.
    @location(4) @interpolate(perspective, centroid) surface: vec4<f32>,
    @location(5) @interpolate(perspective, centroid) glow: vec3<f32>,
    // Its albedo, linear, and how much of it is the team's.
    @location(6) @interpolate(perspective, centroid) albedo: vec4<f32>,
};

struct TexturedOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(perspective, centroid) world: vec3<f32>,
    @location(1) @interpolate(perspective, centroid) normal: vec3<f32>,
    @location(2) @interpolate(perspective, centroid) highlight: f32,
    // World-space tangent; w is the bitangent's handedness.
    @location(3) @interpolate(perspective, centroid) tangent: vec4<f32>,
    @location(4) @interpolate(perspective, centroid) uv: vec2<f32>,
    @location(5) @interpolate(flat) team_color: vec3<f32>,
    // The soldier's tone, from -1 to 1 (0 leaves the model as painted).
    @location(6) @interpolate(flat) tone: f32,
    // The surface detail: two classes (bits 0 to 3 and 4 to 7), the share of
    // the second (8 to 11) and how finely it repeats (12 to 15).
    @location(7) @interpolate(flat) detail: u32,
//#if high
    // The hem's two numbers at the vertex (`hem_at`): the height over his
    // feet and the water's depth there.
    @location(8) @interpolate(perspective, centroid) hem: vec2<f32>,
//#endif
};

// The soldier's tone byte (128 neutral) as -1 to 1.
fn tone_of(byte: f32) -> f32 {
    return clamp((byte * 255.0 - 128.0) / 128.0, -1.0, 1.0);
}

// A man's cloth and lacquer lean to his side's colour (linear), dark cloth
// the most, and none of it is black: sides are told apart by more than their
// banners. `team` is how much of the surface wears the colour already.
fn side_cloth(albedo: vec3<f32>, side: vec3<f32>, metal: f32, team: f32) -> vec3<f32> {
    let l = luma(albedo);
    let hue = min(side / max(luma(side), 0.03), vec3<f32>(3.5));
    let lean = (1.0 - metal) * (1.0 - team) * (1.0 - smoothstep(0.10, 0.40, l));
    return mix(albedo, hue * (l * 1.4 + 0.022), 0.34 * lean) + 0.008 * lean;
}

// A man of glass is stained by his side: his body and the light in it are its
// colour in the main, its brightest facets the least, and dark enough for what
// glints on him to show. White glass would be a ghost of no side at dusk.
fn side_glass(c: vec3<f32>, side: vec3<f32>, team: f32) -> vec3<f32> {
    let hue = min(side / max(luma(side), 0.03), vec3<f32>(3.5));
    let l = luma(c);
    let facet = smoothstep(0.35, 0.8, l);
    let stained = mix(c, hue * l, mix(0.62, 0.25, facet)) * mix(0.42, 0.62, facet);
    return mix(stained, c, team);
}

// Old timber and pitch in a building's shade would be holes in the picture:
// the darkest of its paint (linear) is lifted to where its boards show.
fn weathered(albedo: vec3<f32>, metal: f32) -> vec3<f32> {
    return albedo + (albedo * 0.8 + 0.014) * exp(-luma(albedo) * 28.0) * (1.0 - metal);
}

// A siege engine's tone (TONE_ENGINE in soldiers.rs), which no man has.
const ENGINE_TONE: f32 = -1.0 / 128.0;

fn is_engine(tone: f32) -> bool {
    return REAL && abs(tone - ENGINE_TONE) < 0.002;
}

// A siege engine's timber, rope and hide are as painted; its red lacquer and
// its crew's blue cloth take its side's colour (linear), or a violet cart
// would pass for a red one.
fn engine_paint(albedo: vec3<f32>, side: vec3<f32>) -> vec3<f32> {
    let hue = min(side / max(luma(side), 0.03), vec3<f32>(3.5));
    let lacquer = smoothstep(2.4, 4.5, albedo.r / max(albedo.g, 0.004));
    let blue = smoothstep(1.5, 2.6, albedo.b / max(albedo.r, 0.004));
    return mix(albedo, hue * (luma(albedo) * 1.3 + 0.01), 0.9 * max(lacquer, blue));
}

// What wet ground mirrors of a sky this bright: silt and ripples keep a
// puddle under a breaking sun from shining like snow.
fn dulled(sky: vec3<f32>) -> vec3<f32> {
    return sky / (1.0 + 2.5 * luma(sky));
}

// What a tone does to colour: up to 8% lighter or darker with a faint
// warm or cool shift. Team parts take a third of it.
fn tone_mul(tone: f32) -> vec3<f32> {
    return (1.0 + 0.08 * tone) * (1.0 + tone * vec3<f32>(0.04, 0.015, -0.03));
}

// One bone's final matrix rows from the palette.
fn palette_bone(slot: u32) -> mat3x4<f32> {
    return mat3x4<f32>(palette[slot * 3u], palette[slot * 3u + 1u], palette[slot * 3u + 2u]);
}

fn bone_texel(row: u32, bone: u32, r: u32) -> vec4<f32> {
    return textureLoad(bones, vec2<i32>(i32(bone * 3u + r), i32(row)), 0);
}

// One bone's matrix rows, blended between the instance's two frames.
fn bone_rows(frames: vec2<u32>, bone: u32, t: f32) -> mat3x4<f32> {
    return mat3x4<f32>(
        mix(bone_texel(frames.x, bone, 0u), bone_texel(frames.y, bone, 0u), t),
        mix(bone_texel(frames.x, bone, 1u), bone_texel(frames.y, bone, 1u), t),
        mix(bone_texel(frames.x, bone, 2u), bone_texel(frames.y, bone, 2u), t),
    );
}

// Byte `i` of a word as a signed value, 127 being 1.
fn snorm8(w: u32, i: u32) -> f32 {
    return max(f32(bitcast<i32>(w << (24u - 8u * i)) >> 24u) / 127.0, -1.0);
}

// A point (or normal) of a model's own space, tipped over about its base by
// `t.x` (radians) toward the direction (`t.y`, `t.z`) in the xz plane: a
// tree coming down (scenery.wgsl), a building toppling or a soldier laid on
// his back.
fn tipped(p: vec3<f32>, t: vec3<f32>) -> vec3<f32> {
    let u = t.yz;
    let along = dot(p.xz, u);
    let s = sin(t.x);
    let c = cos(t.x);
    let moved = along * c + p.y * s;
    let flat_xz = p.xz + u * (moved - along);
    return vec3<f32>(flat_xz.x, p.y * c - along * s, flat_xz.y);
}

// How far a soldier or building is tipped over and which way, from its
// instance's `flags` word (`SoldierInstance::flags`): the third byte is the
// tip, 0 (upright) to 255 (lying down), and the fourth the way it falls in
// the model's own space, as a turn from its front (256ths; 0 lays a man
// with no death clip on his back). Returned as `tipped` takes it.
fn instance_tip(flags: u32) -> vec3<f32> {
    return figure_tip(vec2<f32>(f32((flags >> 16u) & 255u), f32(flags >> 24u)) / 255.0);
}

// The same from the two bytes as shares of 255. Most figures stand upright
// (0), and need no way.
fn figure_tip(share: vec2<f32>) -> vec3<f32> {
    if share.x == 0.0 {
        return vec3<f32>(0.0);
    }
    let way = share.y * (255.0 * 6.2831855 / 256.0);
    return vec3<f32>(share.x * 1.5707964, sin(way), cos(way));
}

// A model-space direction, tipped with the instance (`instance_tip`) and
// turned to the soldier's facing. Model space is x to the soldier's left, y
// up, z forward (glTF's convention).
fn turned_dir(d: vec3<f32>, facing: vec2<f32>, tip: vec3<f32>) -> vec3<f32> {
    var l = d;
    if tip.x > 0.0 {
        l = tipped(l, tip);
    }
    let left = vec2<f32>(facing.y, -facing.x);
    let xz = left * l.x + facing * l.z;
    return vec3<f32>(xz.x, l.y, xz.y);
}

// A model-space direction moved by the blended bones, then `turned_dir`.
fn model_dir_to_world(m: mat3x4<f32>, d: vec3<f32>, facing: vec2<f32>, tip: vec3<f32>) -> vec3<f32> {
    return turned_dir(vec3<f32>(dot(m[0].xyz, d), dot(m[1].xyz, d), dot(m[2].xyz, d)), facing, tip);
}

// Words in a `SoldierInstance`.
const INSTANCE_WORDS: u32 = 16u;
// Layers a soldier may play on top of its base move (`PoseLayer`).
const POSE_LAYERS: u32 = 3u;
// Joints a skeleton may have, plus the still bone: one posing thread each.
const POSE_GROUP: u32 = 64u;
// Soldiers posed along the dispatch's first dimension.
const POSE_ROW: u32 = 256u;

// One layer of a soldier's pose: two frame rows, the blend between them and
// how much of the layer shows, on which joints and how.
struct Layer {
    frames: vec2<u32>,
    blend: f32,
    weight: f32,
    mask: u32,
    additive: bool,
};

// Layer `k` of the instance at word `i`: 0 is the base move (its weight is
// one), then `POSE_LAYERS` more.
fn instance_layer(i: u32, k: u32) -> Layer {
    var l: Layer;
    if k == 0u {
        l.frames = vec2<u32>(instances[i + 4u] & 0xffffu, instances[i + 4u] >> 16u);
        l.blend = f32(instances[i + 5u] & 0xffu) / 255.0;
        l.weight = 1.0;
        l.mask = 0u;
        l.additive = false;
        return l;
    }
    let at = i + 9u + (k - 1u) * 2u;
    let info = instances[at + 1u];
    l.frames = vec2<u32>(instances[at] & 0xffffu, instances[at] >> 16u);
    l.blend = f32(info & 0xffu) / 255.0;
    l.weight = f32((info >> 8u) & 0xffu) / 255.0;
    l.mask = (info >> 16u) & 0xffu;
    l.additive = ((info >> 24u) & 1u) != 0u;
    return l;
}

// A joint's pose: rotation, then translation and scale.
struct JointPose {
    r: vec4<f32>,
    ts: vec4<f32>,
};

// Where a skeleton's poses start in `anim`, and its joints (a row's length).
struct Poses {
    at: u32,
    joints: u32,
};

// The two half floats in `w` (low first), decoded by hand: `unpack2x16float`
// needs a capability not every GPU has. No infinities or NaNs are stored.
fn halves(w: vec2<u32>) -> vec4<f32> {
    let h = vec4<u32>(w.x & 0xffffu, w.x >> 16u, w.y & 0xffffu, w.y >> 16u);
    let sign = (h & vec4<u32>(0x8000u)) << vec4<u32>(16u);
    let e = (h >> vec4<u32>(10u)) & vec4<u32>(0x1fu);
    let m = h & vec4<u32>(0x3ffu);
    let normal = bitcast<vec4<f32>>(sign | ((e + vec4<u32>(112u)) << vec4<u32>(23u)) | (m << vec4<u32>(13u)));
    let tiny = vec4<f32>(m) * 5.9604645e-8 * select(vec4<f32>(1.0), vec4<f32>(-1.0), sign != vec4<u32>(0u));
    return select(normal, tiny, e == vec4<u32>(0u));
}

// A joint's pose in frame `row`, from eight half floats.
fn joint_pose(poses: Poses, row: u32, joint: u32) -> JointPose {
    let v = anim[poses.at + row * poses.joints + joint];
    return JointPose(halves(v.xy), halves(v.zw));
}

// Normalised blend of two rotations, the short way round.
fn quat_nlerp(a: vec4<f32>, b: vec4<f32>, t: f32) -> vec4<f32> {
    let b2 = select(b, -b, dot(a, b) < 0.0);
    return normalize(mix(a, b2, t));
}

fn quat_mul(a: vec4<f32>, b: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(
        a.w * b.xyz + b.w * a.xyz + cross(a.xyz, b.xyz),
        a.w * b.w - dot(a.xyz, b.xyz),
    );
}

// A layer's pose of a joint, between its two frames.
fn layer_pose(poses: Poses, l: Layer, joint: u32) -> JointPose {
    let a = joint_pose(poses, l.frames.x, joint);
    let b = joint_pose(poses, l.frames.y, joint);
    return JointPose(quat_nlerp(a.r, b.r, l.blend), mix(a.ts, b.ts, l.blend));
}

// Rotation, translation and uniform scale as a matrix.
fn pose_matrix(p: JointPose) -> mat4x4<f32> {
    let q = p.r;
    let s = p.ts.w;
    let x2 = q.x + q.x;
    let y2 = q.y + q.y;
    let z2 = q.z + q.z;
    let xx = q.x * x2;
    let yy = q.y * y2;
    let zz = q.z * z2;
    let xy = q.x * y2;
    let xz = q.x * z2;
    let yz = q.y * z2;
    let wx = q.w * x2;
    let wy = q.w * y2;
    let wz = q.w * z2;
    return mat4x4<f32>(
        vec4<f32>(1.0 - (yy + zz), xy + wz, xz - wy, 0.0) * s,
        vec4<f32>(xy - wz, 1.0 - (xx + zz), yz + wx, 0.0) * s,
        vec4<f32>(xz + wy, yz - wx, 1.0 - (xx + yy), 0.0) * s,
        vec4<f32>(p.ts.xyz, 1.0),
    );
}

// Three rows of floats in `anim` from `at` as a matrix.
fn anim_matrix(at: u32) -> mat4x4<f32> {
    return transpose(mat4x4<f32>(
        bitcast<vec4<f32>>(anim[at]),
        bitcast<vec4<f32>>(anim[at + 1u]),
        bitcast<vec4<f32>>(anim[at + 2u]),
        vec4<f32>(0.0, 0.0, 0.0, 1.0),
    ));
}

// The job holding thread `n`, counting threads by `run.w` (skinning) or
// soldiers by `pose.w` (posing): the last job starting at or before it.
fn find_job(n: u32, posing: bool) -> u32 {
    var lo = 0u;
    var hi = jobs.count.x;
    while hi - lo > 1u {
        let mid = (lo + hi) / 2u;
        let start = select(jobs.job[mid].run.w, jobs.job[mid].pose.w, posing);
        if start <= n {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    return lo;
}

fn write_palette(slot: u32, m: mat3x4<f32>) {
    palette[slot * 3u] = m[0];
    palette[slot * 3u + 1u] = m[1];
    palette[slot * 3u + 2u] = m[2];
}

// The rows of a matrix (as `bone_rows` returns them).
fn matrix_rows(m: mat4x4<f32>) -> mat3x4<f32> {
    let t = transpose(m);
    return mat3x4<f32>(t[0], t[1], t[2]);
}

var<workgroup> pose_globals: array<mat4x4<f32>, POSE_GROUP>;

// A soldier's rig fixes (see `rig_of` in soldiers.rs): 0 drops the whole
// body, 1 to 3 bend the left leg (upper, lower, foot), 4 to 6 the right,
// 7 to 9 turn chest, neck and head. Each also drops.
const RIG_FIXES: u32 = 10u;
var<workgroup> pose_fix: array<mat4x4<f32>, RIG_FIXES>;
// A joint missing from the rig.
const NO_JOINT: u32 = 255u;

fn translation(t: vec3<f32>) -> mat4x4<f32> {
    return mat4x4<f32>(
        vec4<f32>(1.0, 0.0, 0.0, 0.0),
        vec4<f32>(0.0, 1.0, 0.0, 0.0),
        vec4<f32>(0.0, 0.0, 1.0, 0.0),
        vec4<f32>(t, 1.0),
    );
}

// A turn by `angle` about `axis` (of unit length), right-handed.
fn axis_angle(axis: vec3<f32>, angle: f32) -> mat3x3<f32> {
    let c = cos(angle);
    let s = sin(angle);
    let a = axis;
    let k = 1.0 - c;
    return mat3x3<f32>(
        vec3<f32>(c + a.x * a.x * k, a.y * a.x * k + a.z * s, a.z * a.x * k - a.y * s),
        vec3<f32>(a.x * a.y * k - a.z * s, c + a.y * a.y * k, a.z * a.y * k + a.x * s),
        vec3<f32>(a.x * a.z * k + a.y * s, a.y * a.z * k - a.x * s, c + a.z * a.z * k),
    );
}

// The turn `r` about the point `p`.
fn turn_about(p: vec3<f32>, r: mat3x3<f32>) -> mat4x4<f32> {
    return mat4x4<f32>(vec4<f32>(r[0], 0.0), vec4<f32>(r[1], 0.0), vec4<f32>(r[2], 0.0), vec4<f32>(p - r * p, 1.0));
}

// The shortest turn taking direction `u` onto `w` (both of unit length).
fn turn_onto(u: vec3<f32>, w: vec3<f32>) -> mat3x3<f32> {
    let axis = cross(u, w);
    let sine = length(axis);
    return axis_angle(select(vec3<f32>(0.0, 1.0, 0.0), axis / sine, sine > 1e-7), atan2(sine, dot(u, w)));
}

// Where a soldier looks: yaw about the model's up, then pitch about its left.
fn look_turn(yaw: f32, pitch: f32) -> mat3x3<f32> {
    return axis_angle(vec3<f32>(0.0, 1.0, 0.0), yaw) * axis_angle(vec3<f32>(1.0, 0.0, 0.0), pitch);
}

fn joint_at(j: u32) -> vec3<f32> {
    return pose_globals[j][3].xyz;
}

// The ground where the skinning pass stands a soldier: the terrain, or just
// under the water line.
fn ground_at(xz: vec2<f32>) -> f32 {
    return max(height_at(xz), water_surface(xz) - 0.05);
}

// Byte `k` of `w`, a rig joint.
fn rig_joint(w: u32, k: u32) -> u32 {
    return (w >> (8u * k)) & 0xffu;
}

// How much a leg's foot is planted, from how high its ankle is over the
// soldier's ground, for a leg `reach` long: a rider's or a leaping foot
// is left alone.
fn planted(ankle: f32, reach: f32) -> f32 {
    return 1.0 - smoothstep(0.3 * reach, 0.6 * reach, ankle);
}

// How much of foot IK the soldier at instance word `i` takes (0 for none):
// none for a rig without legs, a model tipped over, lifted or sinking, or as
// much as `SoldierInstance::feet` keeps the feet as posed.
fn feet_weight(i: u32, rig: vec4<u32>) -> f32 {
    let leaning = ((instances[i + 5u] >> 16u) & 0xffu) != 0u;
    let lift = bitcast<f32>(instances[i + 7u]);
    let scale = bitcast<f32>(instances[i + 8u]);
    let legs = rig_joint(rig.x, 0u) != NO_JOINT;
    let on = legs && !leaning && lift == 0.0 && scale > 0.0;
    return select(0.0, 1.0 - f32(instances[i + 15u] >> 24u) / 255.0, on);
}

// How much the soldier at instance word `i` looks round.
fn look_weight(i: u32) -> f32 {
    return f32((instances[i + 15u] >> 16u) & 0xffu) / 255.0;
}

// Bend one leg (its rig word) so its foot rises by `rise` (model units, the
// body already dropped by `drop`), with the knee always forward: turn the
// knee until hip and foot are as far apart as hip and goal, then swing the
// leg at the hip onto the goal. The foot keeps its own turn.
fn bend_leg(leg: u32, first: u32, rise_by: f32, drop: mat4x4<f32>) {
    let hip = (drop * vec4<f32>(joint_at(rig_joint(leg, 0u)), 1.0)).xyz;
    let knee = (drop * vec4<f32>(joint_at(rig_joint(leg, 1u)), 1.0)).xyz;
    let ankle = (drop * vec4<f32>(joint_at(rig_joint(leg, 2u)), 1.0)).xyz;
    let thigh = knee - hip;
    let shin = ankle - knee;
    let lab = length(thigh);
    let lcb = length(shin);
    let reach = lab + lcb;
    let rise = min(rise_by, 0.4 * reach);
    if rise <= 1e-4 || lab < 1e-5 || lcb < 1e-5 || length(ankle - hip) < 1e-5 {
        return;
    }
    let goal = ankle + vec3<f32>(0.0, rise, 0.0);
    let lat = clamp(length(goal - hip), max(abs(lab - lcb) + 1e-4, 0.25 * reach), reach - 1e-4);
    // The knee's hinge: the leg's own bending plane while the knee is
    // forward of the hip-to-foot line, else across the leg, so a straight or
    // overstraightened knee bends forward.
    let ac = normalize(ankle - hip);
    let across = normalize(cross(ac, vec3<f32>(0.0, 0.0, 1.0)) + vec3<f32>(-1e-6, 0.0, 0.0));
    let plane = cross(ac, thigh / lab);
    let hinge = select(across, normalize(plane), dot(plane, across) > 0.05);
    // The knee's turn: |thigh + R(t) shin| = lat, solved as
    // p cos t + q sin t = c, taking the root nearest the plain bend.
    let along = dot(shin, hinge) * hinge;
    let flat = shin - along;
    let p = dot(thigh, flat);
    let q = dot(thigh, cross(hinge, flat));
    let c = 0.5 * (lat * lat - lab * lab - lcb * lcb) - dot(thigh, along);
    let m = max(length(vec2<f32>(p, q)), 1e-9);
    let phi = atan2(q, p);
    let spread = acos(clamp(c / m, -1.0, 1.0));
    let inner = acos(clamp((lab * lab + lcb * lcb - lat * lat) / (2.0 * lab * lcb), -1.0, 1.0));
    let now = atan2(dot(cross(thigh, shin), hinge), dot(thigh, shin));
    let guess = -(3.1415927 - inner) - now;
    let wrap_a = phi + spread - guess;
    let wrap_b = phi - spread - guess;
    let da = abs(atan2(sin(wrap_a), cos(wrap_a)));
    let db = abs(atan2(sin(wrap_b), cos(wrap_b)));
    let turn = select(phi - spread, phi + spread, da < db);
    let knee_turn = turn_about(knee, axis_angle(hinge, turn));
    let bent = (knee_turn * vec4<f32>(ankle, 1.0)).xyz;
    let upper = turn_about(hip, turn_onto(normalize(bent - hip), normalize(goal - hip)));
    let lower = upper * knee_turn;
    pose_fix[first] = upper * drop;
    pose_fix[first + 1u] = lower * drop;
    let foot = (lower * vec4<f32>(ankle, 1.0)).xyz;
    pose_fix[first + 2u] = translation(foot - ankle) * drop;
}

// Work out the rig fixes of the soldier at instance word `i`, once the
// joints' matrices are built: drop the body to the lower foot's ground (never
// raising it) and bend the legs up to their own, then turn chest, neck and
// head to look.
fn fit_rig(i: u32, rig: vec4<u32>, feet: f32, look: f32) {
    let pos = vec2<f32>(bitcast<f32>(instances[i]), bitcast<f32>(instances[i + 1u]));
    let facing = vec2<f32>(bitcast<f32>(instances[i + 2u]), bitcast<f32>(instances[i + 3u]));
    let scale = bitcast<f32>(instances[i + 8u]);
    let extra = instances[i + 15u];

    // Feet: how far each planted foot's ground is above the soldier's.
    var rise = vec2<f32>(0.0);
    if feet > 0.0 {
        let here = ground_at(pos);
        let left = vec2<f32>(facing.y, -facing.x);
        for (var k = 0u; k < 2u; k++) {
            let leg = rig[k];
            let hip = joint_at(rig_joint(leg, 0u));
            let knee = joint_at(rig_joint(leg, 1u));
            let ankle = joint_at(rig_joint(leg, 2u));
            let reach = length(knee - hip) + length(ankle - knee);
            let xz = pos + (left * ankle.x + facing * ankle.z) * scale;
            let dy = clamp((ground_at(xz) - here) / scale, -0.4 * reach, 0.4 * reach);
            rise[k] = dy * planted(ankle.y, reach) * feet;
        }
    }
    let drop_by = min(0.0, min(rise.x, rise.y));
    let drop = translation(vec3<f32>(0.0, drop_by, 0.0));
    for (var f = 0u; f < RIG_FIXES; f++) {
        pose_fix[f] = drop;
    }
    if feet > 0.0 {
        for (var k = 0u; k < 2u; k++) {
            bend_leg(rig[k], 1u + 3u * k, rise[k] - drop_by, drop);
        }
    }

    // Look: shared out over chest, neck and head, each turning by its share
    // more than the one below, so the head ends looking as asked.
    if look <= 0.0 {
        return;
    }
    let yaw = f32(bitcast<i32>(extra << 24u) >> 24u) / 127.0 * 1.5707964 * look;
    let pitch = f32(bitcast<i32>(extra << 16u) >> 24u) / 127.0 * 0.7853982 * look;
    var shares = vec3<f32>(0.3, 0.3, 0.4);
    for (var k = 0u; k < 3u; k++) {
        if rig_joint(rig.z, k) == NO_JOINT {
            shares[k] = 0.0;
        }
    }
    let total = shares.x + shares.y + shares.z;
    if total <= 0.0 {
        return;
    }
    var turned = drop;
    var done = 0.0;
    var was = look_turn(0.0, 0.0);
    for (var k = 0u; k < 3u; k++) {
        let j = rig_joint(rig.z, k);
        if j == NO_JOINT {
            continue;
        }
        done += shares[k] / total;
        let now = look_turn(yaw * done, pitch * done);
        let pivot = (turned * vec4<f32>(joint_at(j), 1.0)).xyz;
        turned = turn_about(pivot, now * transpose(was)) * turned;
        was = now;
        pose_fix[7u + k] = turned;
    }
}

// A model without a fitted skeleton: each bone straight from its frames,
// whole-body layers mixed in.
fn pose_unfitted(i: u32, slot: u32, bone: u32) {
    let base = instance_layer(i, 0u);
    var m = bone_rows(base.frames, bone, base.blend);
    for (var l = 1u; l <= POSE_LAYERS; l++) {
        let layer = instance_layer(i, l);
        if layer.weight > 0.0 && layer.mask == 0u && !layer.additive {
            let o = bone_rows(layer.frames, bone, layer.blend);
            m = mat3x4<f32>(
                mix(m[0], o[0], layer.weight),
                mix(m[1], o[1], layer.weight),
                mix(m[2], o[2], layer.weight),
            );
        }
    }
    write_palette(slot, m);
}

// Build one soldier's final bone matrices, a thread per bone, into the
// palette, where every vertex that follows a bone then reads it.
//
// A model posed from bone rows blends its layers' matrices (a layer it
// cannot hold, an additive one, is skipped). A model fitted to a skeleton
// mixes each joint's pose from its layers (a layer only moves the joints its
// mask covers; an additive layer adds its change on top), builds the joints'
// matrices parent by parent, depth by depth (the roots taking the model's
// `pre`, from the skeleton's space to its own), and ends each with its
// bone's fix: `pre * global * post`.
@compute @workgroup_size(POSE_GROUP)
fn cs_pose(
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) bone: u32,
) {
    let k = group.y * POSE_ROW + group.x;
    // The last row of workgroups runs past the soldiers.
    let live = k < jobs.count.y;
    let job = jobs.job[find_job(k, true)];
    let nth = k - job.pose.w;
    let soldier = job.run.x + nth;
    let bones = job.pose.y;
    let slot = job.pose.x + nth * bones + bone;
    let i = soldier * INSTANCE_WORDS;
    let fit = select(0u, job.pose.z, live);
    let fitted = fit != 0u;

    // Nothing may return before the last barrier below, not even a whole
    // workgroup: Windows' software GPU (WARP) crashes compiling a barrier
    // after a return (see `shaders_validate`), and Direct3D's shader
    // compiler rejects one after a return that depends on the thread (the
    // bone). So a workgroup past the soldiers, or posing an unfitted model,
    // runs through the barriers with nothing to do and leaves after them.
    // FXC cannot see that `rigged` is the same for the whole workgroup, so
    // its barrier stays unconditional.
    // The fit: the skeleton's joints, how deep they nest and where its poses
    // start, then the model's fixes.
    let head = anim[fit];
    let joints_at = head.x;
    let joints = head.y;
    let deepest = select(0u, head.z, fitted);
    let poses = Poses(head.w, joints);
    let joint = anim[joints_at + min(bone, joints - 1u)];
    let parent = joint.x;
    let depth = joint.y;
    let masks = joint.z;

    var local = mat4x4<f32>();
    if fitted && bone < joints {
        let base = instance_layer(i, 0u);
        var p = layer_pose(poses, base, bone);
        for (var l = 1u; l <= POSE_LAYERS; l++) {
            let layer = instance_layer(i, l);
            if layer.weight <= 0.0 || ((masks >> layer.mask) & 1u) == 0u {
                continue;
            }
            let o = layer_pose(poses, layer, bone);
            if layer.additive {
                // The layer's rows hold changes from its first frame.
                let id = vec4<f32>(0.0, 0.0, 0.0, 1.0);
                p.r = normalize(quat_mul(quat_nlerp(id, o.r, layer.weight), p.r));
                p.ts = vec4<f32>(p.ts.xyz + o.ts.xyz * layer.weight, p.ts.w * mix(1.0, o.ts.w, layer.weight));
            } else {
                p.r = quat_nlerp(p.r, o.r, layer.weight);
                p.ts = mix(p.ts, o.ts, layer.weight);
            }
        }
        local = pose_matrix(p);
    }
    // Parents before children: one depth at a time.
    for (var d = 0u; d <= deepest; d++) {
        if fitted && bone < joints && depth == d {
            if parent == 255u {
                pose_globals[bone] = anim_matrix(fit + 2u) * local;
            } else {
                pose_globals[bone] = pose_globals[parent] * local;
            }
        }
        workgroupBarrier();
    }
    // The rig's fixes: the body dropped and the legs bent to stand on the
    // ground, the upper body turned to look.
    let rig = anim[fit + 1u];
    let feet = feet_weight(i, rig);
    let look = look_weight(i);
    let rigged = fitted && (feet > 0.0 || look > 0.0);
    if rigged && bone == 0u {
        fit_rig(i, rig, feet, look);
    }
    workgroupBarrier();
    if !fitted {
        if live && bone < bones {
            pose_unfitted(i, slot, bone);
        }
        return;
    }
    if bone > joints || bone >= bones {
        return;
    }
    if bone == joints {
        // The still bone never moves, but drops with the body.
        var still = translation(vec3<f32>(0.0));
        if rigged {
            still = pose_fix[0];
        }
        write_palette(slot, matrix_rows(still));
        return;
    }
    let post = anim_matrix(fit + 5u + bone * 3u);
    var global = pose_globals[bone];
    if rigged {
        global = pose_fix[(joint.w >> 16u) & 0xffu] * global;
    }
    write_palette(slot, matrix_rows(global * post));
}

// A stored vertex's place in the model, ready for a bone matrix.
fn vertex_point(sv: SetVertex) -> vec4<f32> {
    return vec4<f32>(
        vec3<f32>(
            f32(bitcast<i32>(sv.xy << 16u) >> 16u),
            f32(bitcast<i32>(sv.xy) >> 16u),
            f32(bitcast<i32>(sv.zw << 16u) >> 16u),
        ) / 4096.0,
        1.0,
    );
}

// The blend of the bones a vertex follows, its soldier's from palette entry
// `base`. Most vertices follow one or two; stop at the first empty slot.
fn vertex_bones(base: u32, sv: SetVertex) -> mat3x4<f32> {
    var m = palette_bone(base + (sv.bones & 0xffu)) * (f32(sv.weights & 0xffu) / 255.0);
    for (var b = 1u; b < 4u; b++) {
        let w = f32((sv.weights >> (8u * b)) & 0xffu) / 255.0;
        if w <= 0.0 {
            break;
        }
        m += palette_bone(base + ((sv.bones >> (8u * b)) & 0xffu)) * w;
    }
    return m;
}

// Where a posed point of the model stands for an instance: sized, tipped
// (`instance_tip`), turned to its facing and set at its place, its feet at
// height `feet`.
fn placed(posed: vec3<f32>, pos: vec2<f32>, facing: vec2<f32>, tip: vec3<f32>, feet: f32, scale: f32) -> vec3<f32> {
    var local = posed * scale;
    if tip.x > 0.0 {
        local = tipped(local, tip);
    }
    if tip.x > 1.57 {
        // Lying down (a soldier with no death clip on his back): off the
        // ground by his thickness.
        local.y += 0.12 * scale;
    }
    let left = vec2<f32>(facing.y, -facing.x);
    let xz = pos + left * local.x + facing * local.z;
    return vec3<f32>(xz.x, feet + local.y, xz.y);
}

// Pose one vertex of one soldier and keep it for the passes that draw it.
@compute @workgroup_size(128)
fn cs_skin(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = turn.x + id.x;
    if n >= turn.y {
        return;
    }
    let job = find_job(n, false);
    let run = jobs.job[job].run;
    let run_pose = jobs.job[job].pose;
    let at = n - run.w;
    let soldier = run.x + at / run.z;
    let sv = set_vertices[run.y + at % run.z];

    // The instance (`SoldierInstance`).
    let i = soldier * INSTANCE_WORDS;
    let pos = vec2<f32>(bitcast<f32>(instances[i]), bitcast<f32>(instances[i + 1u]));
    let facing = vec2<f32>(bitcast<f32>(instances[i + 2u]), bitcast<f32>(instances[i + 3u]));
    let flags = instances[i + 5u];
    let lift = bitcast<f32>(instances[i + 7u]);
    let scale = bitcast<f32>(instances[i + 8u]);
    let tip = instance_tip(flags);

    let p = vertex_point(sv);
    let base = run_pose.x + (soldier - run.x) * run_pose.y;
    let m = vertex_bones(base, sv);
    let posed = vec3<f32>(dot(m[0], p), dot(m[1], p), dot(m[2], p));
    let world = placed(posed, pos, facing, tip, ground_at(pos) + lift, scale);
    let normal = normalize(model_dir_to_world(
        m,
        vec3<f32>(snorm8(sv.normal, 0u), snorm8(sv.normal, 1u), snorm8(sv.normal, 2u)),
        facing,
        tip,
    ) + vec3<f32>(0.0, 1e-4, 0.0));
    // Textured models only: the pixel shader renormalises it anyway.
    var tangent = model_dir_to_world(
        m,
        vec3<f32>(snorm8(sv.tangent, 0u), snorm8(sv.tangent, 1u), snorm8(sv.tangent, 2u)),
        facing,
        tip,
    );
    tangent = tangent / max(length(tangent), 1e-6);

    out_pos[n * 3u] = world.x;
    out_pos[n * 3u + 1u] = world.y;
    out_pos[n * 3u + 2u] = world.z;
    out_shade[n * 3u] = pack2x16snorm(normal.xy);
    out_shade[n * 3u + 1u] = pack2x16snorm(vec2<f32>(normal.z, tangent.x));
    out_shade[n * 3u + 2u] = pack2x16snorm(tangent.yz);
}

// ----------------------------------------------------- what stands still
//
// A settled body or a building keeps its pose, so its mesh is posed once, in
// the model's own space, and drawn from then on by `vs_still` and the like,
// which place it as `cs_skin` would (still.rs). Its mesh is made by
// `cs_pose` and `cs_skin_still`, from a job of one figure whose instance
// holds, in its first word (the place, which the pose does not read), the
// vertex the mesh is kept at.

@compute @workgroup_size(128)
fn cs_skin_still(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = turn.x + id.x;
    if n >= turn.y {
        return;
    }
    let job = find_job(n, false);
    let run = jobs.job[job].run;
    let at = n - run.w;
    let sv = set_vertices[run.y + at];
    let p = vertex_point(sv);
    let m = vertex_bones(jobs.job[job].pose.x, sv);
    let posed = vec3<f32>(dot(m[0], p), dot(m[1], p), dot(m[2], p));
    let normal = still_dir(m, sv.normal);
    let tangent = still_dir(m, sv.tangent);

    let slot = instances[run.x * INSTANCE_WORDS] + at;
    out_pos[slot * 3u] = posed.x;
    out_pos[slot * 3u + 1u] = posed.y;
    out_pos[slot * 3u + 2u] = posed.z;
    out_shade[slot * 3u] = pack2x16snorm(normal.xy);
    out_shade[slot * 3u + 1u] = pack2x16snorm(vec2<f32>(normal.z, tangent.x));
    out_shade[slot * 3u + 2u] = pack2x16snorm(tangent.yz);
}

// The height of the ground under each of the frame's instances, once for all
// the vertices `vs_still` draws of it.
@compute @workgroup_size(128)
fn cs_still_ground(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x * INSTANCE_WORDS;
    out_pos[id.x] = ground_at(vec2<f32>(bitcast<f32>(instances[i]), bitcast<f32>(instances[i + 1u])));
}

// A stored normal or tangent moved by the bones, of unit length (or none).
fn still_dir(m: mat3x4<f32>, word: u32) -> vec3<f32> {
    let d = vec3<f32>(snorm8(word, 0u), snorm8(word, 1u), snorm8(word, 2u));
    let l = vec3<f32>(dot(m[0].xyz, d), dot(m[1].xyz, d), dot(m[2].xyz, d));
    return l / max(length(l), 1e-6);
}

struct StillIn {
    @location(0) team_material: vec2<u32>,
    @location(1) tangent_w: vec2<f32>,
    @location(2) vcolor: vec4<f32>,
    @location(3) vuv: vec2<f32>,
    @location(6) detail_classes: vec2<u32>,
    // The figure's instance (`SoldierInstance`).
    @location(4) flags: vec4<f32>,
    @location(5) team_color: vec4<f32>,
    @location(7) lift: f32,
    @location(8) pos: vec2<f32>,
    @location(9) facing: vec2<f32>,
    @location(10) scale: f32,
    // The kept vertex, in the model's own space: its place, then normal.xy,
    // normal.z with tangent.x, and tangent.yz.
    @location(11) kept: vec3<f32>,
    @location(12) shade_a: vec2<f32>,
    @location(13) shade_b: vec2<f32>,
    @location(14) shade_c: vec2<f32>,
    // The ground under the figure (`cs_still_ground`).
    @location(15) ground: f32,
};

// The kept vertex in the world.
fn still_posed(v: StillIn) -> Posed {
    let tip = figure_tip(v.flags.zw);
    var out: Posed;
    out.world = placed(v.kept, v.pos, v.facing, tip, v.ground + v.lift, v.scale);
    out.clip = g.view_proj * vec4<f32>(out.world, 1.0);
    out.normal = normalize(turned_dir(vec3<f32>(v.shade_a, v.shade_b.x), v.facing, tip) + vec3<f32>(0.0, 1e-4, 0.0));
    let tangent = turned_dir(vec3<f32>(v.shade_b.y, v.shade_c), v.facing, tip);
    out.tangent = tangent / max(length(tangent), 1e-6);
    return out;
}

// Position only, for the shadow map.
@vertex
fn vs_still_depth(
    @location(4) flags: vec4<f32>,
    @location(7) lift: f32,
    @location(8) pos: vec2<f32>,
    @location(9) facing: vec2<f32>,
    @location(10) scale: f32,
    @location(11) kept: vec3<f32>,
    @location(15) ground: f32,
) -> @builtin(position) vec4<f32> {
    return g.view_proj * vec4<f32>(placed(kept, pos, facing, figure_tip(flags.zw), ground + lift, scale), 1.0);
}

// A posed vertex in the world.
struct Posed {
    clip: vec4<f32>,
    world: vec3<f32>,
    normal: vec3<f32>,
    tangent: vec3<f32>,
};

// Where `cs_skin` kept the vertex this invocation draws.
fn skin_slot(instance: u32, index: u32) -> u32 {
    return skin_origin[instance] + index;
}

fn skinned_world(slot: u32) -> vec3<f32> {
    return vec3<f32>(skin_pos[slot * 3u], skin_pos[slot * 3u + 1u], skin_pos[slot * 3u + 2u]);
}

// The vertex `cs_skin` kept for this invocation.
fn skinned(v: SoldierIn) -> Posed {
    let slot = skin_slot(v.instance, v.index);
    var out: Posed;
    out.world = skinned_world(slot);
    out.clip = g.view_proj * vec4<f32>(out.world, 1.0);
    let a = unpack2x16snorm(skin_shade[slot * 3u]);
    let b = unpack2x16snorm(skin_shade[slot * 3u + 1u]);
    let c = unpack2x16snorm(skin_shade[slot * 3u + 2u]);
    out.normal = vec3<f32>(a, b.x);
    out.tangent = vec3<f32>(b.y, c);
    return out;
}

// The team colour and tone byte a model is painted with: a beacon's last
// byte is its brightness, so it has no tone.
fn paint_of(highlight: f32, team_color: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(team_color.rgb, select(team_color.a, 128.0 / 255.0, is_beacon(highlight)));
}

// A beacon's light on a vertex painted in vertex colours.
fn light_beacon(
    out: ptr<function, SoldierOut>,
    team_material: vec2<u32>,
    highlight: f32,
    team_color: vec4<f32>,
) {
    if is_beacon(highlight) {
        let team = f32(team_material.x) / 255.0;
        (*out).glow += beacon_light(srgb_to_linear(team_color.rgb), team_color.a) * team;
        (*out).highlight = 0.0;
    }
}

@vertex
fn vs_soldier(v: SoldierIn) -> SoldierOut {
    let paint = paint_of(v.flags.y, v.team_color);
    var out = painted(skinned(v), v.team_material, v.vcolor, v.flags, paint);
    if v.detail_classes.y == COARSE_MARK {
        far_paint(&out, v.team_material, v.tangent_w, v.vcolor, v.vuv, paint);
    }
    light_beacon(&out, v.team_material, v.flags.y, v.team_color);
    return out;
}

@vertex
fn vs_still(v: StillIn) -> SoldierOut {
    let paint = paint_of(v.flags.y, v.team_color);
    var out = painted(still_posed(v), v.team_material, v.vcolor, v.flags, paint);
    if v.detail_classes.y == COARSE_MARK {
        far_paint(&out, v.team_material, v.tangent_w, v.vcolor, v.vuv, paint);
    }
    light_beacon(&out, v.team_material, v.flags.y, v.team_color);
    return out;
}

// A posed vertex of a model painted in vertex colours, as the fragment
// stage takes it.
fn painted(p: Posed, team_material: vec2<u32>, vcolor: vec4<f32>, flags: vec4<f32>, team_color: vec4<f32>) -> SoldierOut {
    var out: SoldierOut;
    out.clip = p.clip;
    out.world = p.world;
    out.normal = p.normal;
    // Team parts take the team colour, keeping the painted light and shade.
    let team = f32(team_material.x) / 255.0;
    let shade_of = dot(vcolor.rgb, vec3<f32>(0.3, 0.59, 0.11));
    let tinted = team_color.rgb * (0.45 + shade_of * 1.1);
    let tone = tone_of(team_color.a);
    out.color = mix(
        vcolor.rgb * tone_mul(tone),
        tinted * tone_mul(tone / 3.0),
        team,
    );
    out.highlight = flags.y;
    if out.highlight >= GHOST_FROM {
        out.color = team_color.rgb;
    }
    return out;
}

// The detail classes byte of a far mesh's vertex (`COARSE_MARK` in
// gc_assets/src/model.rs).
const COARSE_MARK = 255u;

// A far mesh's vertex, coloured as `fs_soldier_textured` colours the surface
// it was averaged from: `vcolor` is the albedo outside the team parts and, in
// alpha, the team parts' grey; `vuv` roughness with metal, and the emitted
// light in 5, 6 and 5 bits (gc_artbake's coarse.rs).
fn far_paint(
    out: ptr<function, SoldierOut>,
    team_material: vec2<u32>,
    tangent_w: vec2<f32>,
    vcolor: vec4<f32>,
    vuv: vec2<f32>,
    team_color: vec4<f32>,
) {
    let team = f32(team_material.x) / 255.0;
    let tone = tone_of(team_color.a);
    let own = srgb_to_linear(vcolor.rgb) * tone_mul(tone);
    let tinted = srgb_to_linear(team_color.rgb) * min(vcolor.a * 1.25, 1.2) * tone_mul(tone / 3.0);
    let a = u32(round(vuv.x * 65535.0));
    let e = u32(round(vuv.y * 65535.0));
    var cloth = own;
    // Men have a tone each; a building has none.
    if REAL {
        let metal = f32(u32(round(vuv.x * 65535.0)) >> 8u) / 255.0;
        if is_engine(tone) {
            cloth = engine_paint(own, srgb_to_linear(team_color.rgb));
        } else if abs(tone) > 0.004 {
            cloth = side_cloth(own, srgb_to_linear(team_color.rgb), metal, 0.0);
        } else {
            cloth = weathered(own, metal);
        }
    }
    (*out).albedo = vec4<f32>(mix(cloth, tinted, team), team);
    (*out).surface = vec4<f32>(f32(a & 255u) / 255.0, f32(a >> 8u) / 255.0, tangent_w.y, 1.0);
    let glow = vec3<f32>(f32(e >> 11u) / 31.0, f32((e >> 5u) & 63u) / 63.0, f32(e & 31u) / 31.0);
    (*out).glow = srgb_to_linear(glow);
}

// Position only, for the shadow map.
@vertex
fn vs_soldier_depth(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) instance: u32,
) -> @builtin(position) vec4<f32> {
    return g.view_proj * vec4<f32>(skinned_world(skin_slot(instance, index)), 1.0);
}

@fragment
fn fs_soldier(in: SoldierOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // Thin double-sided parts (cloaks, blades) light from whichever side shows.
    let n = select(-in.normal, in.normal, front);
    let unit = n / max(length(n), 1e-6);
//#if high
    // Derivatives here, in uniform control flow.
    let kernel = normal_kernel(dpdx(unit), dpdy(unit));
//#endif
    if in.surface.w > 0.5 && in.highlight < GHOST_FROM {
        // The two sides of a far mesh's thin sheet share their vertices, and so
        // one normal, which on one side points away from the eye.
        let away = dot(unit, normalize(g.camera_pos.xyz - in.world)) < FAR_AWAY;
//#if high
        return far_lit(in, select(unit, -unit, away), kernel);
//#else
        return far_lit(in, select(unit, -unit, away));
//#endif
    }
    let dry = srgb_to_linear(in.color);
    // Only falling snow settles on soldiers: they don't stand still long
    // enough on the Highland's peaks to gather what lies there.
    let albedo = mix(dry * (1.0 - WET_DARK * drench(n)), SNOW_ALBEDO, snow_lying(0u) * smoothstep(0.45, 0.9, n.y) * SNOW_ON_MODELS);
    let c = shade(albedo, n, in.world) + albedo * rim(n, in.world);
    // The selection glows as brightly in rain as in the dry.
    return vec4<f32>(c + dry * in.highlight * HIGHLIGHT, 1.0);
}

// The cosine to the eye below which a far mesh's normal is the other side's.
// One bent a little past the outline of a round part stays as it is.
const FAR_AWAY: f32 = -0.25;

// A far mesh's pixel, lit and weathered as `fs_soldier_textured` does.
//#if high
fn far_lit(in: SoldierOut, n: vec3<f32>, kernel: f32) -> vec4<f32> {
//#else
fn far_lit(in: SoldierOut, n: vec3<f32>) -> vec4<f32> {
//#endif
    let dry = in.albedo.rgb;
    let team = in.albedo.a;
    let metal = in.surface.y;
    let soaked = soak_model(dry, in.surface.x, drench(n) * (1.0 - metal), team);
    var albedo = soaked.rgb;
    var rough = soaked.a;
    let dust = dusting(n, in.world.xz) * SNOW_ON_MODELS * (1.0 - metal) * (1.0 - 0.75 * team);
    albedo = mix(albedo, SNOW_ALBEDO, dust);
    rough = mix(rough, 0.9, dust);
//#if high
    let c = shade_material(albedo, n, in.world, rough, metal, in.surface.z, in.glow, kernel) + albedo * rim(n, in.world);
//#else
    let c = shade_material(albedo, n, in.world, rough, metal, in.surface.z, in.glow) + albedo * rim(n, in.world);
//#endif
    return vec4<f32>(c + dry * in.highlight * HIGHLIGHT, 1.0);
}

// A ghost (`GHOST_HIGHLIGHT`), drawn by a pipeline of its own so the
// soldiers' shaders never discard (which would cost them early depth tests).
@fragment
fn fs_ghost(in: SoldierOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let n = select(-in.normal, in.normal, front);
    return ghost_shade(in.clip, n, in.world, srgb_to_linear(in.color));
}

@vertex
fn vs_soldier_textured(v: SoldierIn) -> TexturedOut {
    var out = textured(skinned(v), v.tangent_w, v.vcolor, v.vuv, v.flags, v.team_color, v.detail_classes);
//#if high
    out.hem = hem_at(out.world, v.lift);
//#endif
    return out;
}

@vertex
fn vs_still_textured(v: StillIn) -> TexturedOut {
    var out = textured(still_posed(v), v.tangent_w, v.vcolor, v.vuv, v.flags, v.team_color, v.detail_classes);
//#if high
    out.hem = hem_at(out.world, v.lift);
//#endif
    return out;
}

// A posed vertex of a textured model, as the fragment stage takes it (but
// for the hem).
fn textured(
    p: Posed,
    tangent_w: vec2<f32>,
    vcolor: vec4<f32>,
    vuv: vec2<f32>,
    flags: vec4<f32>,
    team_color: vec4<f32>,
    detail_classes: vec2<u32>,
) -> TexturedOut {
    var out: TexturedOut;
    out.clip = p.clip;
    out.world = p.world;
    out.normal = p.normal;
    out.tangent = vec4<f32>(p.tangent, sign(tangent_w.y));
    out.uv = vuv;
    out.team_color = srgb_to_linear(team_color.rgb);
    out.tone = tone_of(team_color.a);
    out.detail = detail_classes.y | (u32(round(vcolor.a * 255.0)) << 8u);
    out.highlight = flags.y;
    if is_beacon(flags.y) {
        out.highlight = 0.0;
        out.tone = BEACON_TONE + team_color.a;
    }
    return out;
}

// Repeats across the texture atlas for each repeat code, 1 to 15 (`TILES` in
// gc_assets/src/detail.rs: 2, then half again more each step).
const DETAIL_TILES = array<f32, 15>(
    2.0, 3.0, 4.5, 6.8, 10.1, 15.2, 22.8, 34.2, 51.3, 76.9, 115.4, 173.1, 259.7, 389.6, 584.4,
);

// The detail fades out between half this many detail repeats under one pixel
// (32 texels of the 256, a little over mip 5) and all of it: past it the grain
// is averaged to grey, so it is skipped.
const DETAIL_FOOTPRINT: f32 = 32.0 / 256.0;

// The two layers of a detail class (albedo and cavity, relief) at `duv`.
struct DetailSample {
    albedo: vec4<f32>,
    relief: vec4<f32>,
};

fn detail_sample(cls: u32, duv: vec2<f32>, ddx: vec2<f32>, ddy: vec2<f32>) -> DetailSample {
    let layer = i32(cls - 1u) * 2;
    return DetailSample(
        textureSampleGrad(detail_array, detail_sampler, duv, layer, ddx, ddy),
        textureSampleGrad(detail_array, detail_sampler, duv, layer + 1, ddx, ddy),
    );
}

// The three layers of the model's maps at `uv`: colour and team, normal with
// occlusion and roughness, emission with metal.
struct ModelMaps {
    a: vec4<f32>,
    b: vec4<f32>,
    e: vec4<f32>,
};

fn model_maps(uv: vec2<f32>, ddx: vec2<f32>, ddy: vec2<f32>) -> ModelMaps {
    return ModelMaps(
        textureSampleGrad(maps_srgb, maps_sampler, uv, 0, ddx, ddy),
        textureSampleGrad(maps_linear, maps_sampler, uv, 1, ddx, ddy),
        textureSampleGrad(maps_srgb, maps_sampler, uv, 2, ddx, ddy),
    );
}

struct SideWorn {
    albedo: vec3<f32>,
    shine: vec3<f32>,
}

// How the realistic look wears a side's colour: `albedo` and `shine` of a
// surface of the model being drawn. Men have a tone each, a siege
// engine its own and a building none.
fn side_worn(albedo: vec3<f32>, shine: vec3<f32>, side: vec3<f32>, tone: f32, metal: f32, team: f32) -> SideWorn {
    if is_engine(tone) {
        return SideWorn(mix(engine_paint(albedo, side), albedo, team), shine);
    }
    if abs(tone) <= 0.004 {
        return SideWorn(weathered(albedo, metal), shine);
    }
    if maps_are.x != 0u {
        return SideWorn(side_glass(albedo, side, team), side_glass(shine, side, team));
    }
    return SideWorn(side_cloth(albedo, side, metal, team), shine);
}

@fragment
fn fs_soldier_textured(in: TexturedOut) -> @location(0) vec4<f32> {
    let maps = model_maps(in.uv, dpdx(in.uv) * finer(), dpdy(in.uv) * finer());
    let a = maps.a;
    let b = maps.b;
    let e = maps.e;
    // Team parts are painted in greys, light grey (0.8 linear) taking the
    // whole team colour and darker greys (folds, occlusion) less of it.
    let grey = dot(a.rgb, vec3<f32>(0.3, 0.59, 0.11));
    let beacon = max(in.tone - BEACON_TONE, 0.0);
    let tone = select(in.tone, 0.0, in.tone >= BEACON_TONE);
    var albedo = mix(
        a.rgb * tone_mul(tone),
        in.team_color * min(grey * 1.25, 1.2) * tone_mul(tone / 3.0),
        a.a,
    );
    var shine = e.rgb;
    if REAL {
        let worn = side_worn(albedo, shine, in.team_color, tone, e.a, a.a);
        albedo = worn.albedo;
        shine = worn.shine;
    }
    // Surface detail over the baked atlas: the pattern's grain at its own
    // repeat, which shades the colour, leans the normal, shifts the roughness
    // and darkens the cavities. Mips fade it to nothing with distance.
    var nxy = b.xy * 2.0 - 1.0;
    var rough = b.w;
    var ao = b.z;
    let class_a = in.detail & 15u;
    let class_b = (in.detail >> 4u) & 15u;
    let share_b = f32((in.detail >> 8u) & 15u) / 15.0;
    let repeat = (in.detail >> 12u) & 15u;
    let duv = in.uv * DETAIL_TILES[max(repeat, 1u) - 1u];
    let ddx = dpdx(duv);
    let ddy = dpdy(duv);
    // Full strength up close, fading to nothing as a pixel covers more detail.
    let footprint = sqrt(max(dot(ddx, ddx), dot(ddy, ddy)));
    let fade = 1.0 - smoothstep(0.5 * DETAIL_FOOTPRINT, DETAIL_FOOTPRINT, footprint);
    if class_a != 0u && repeat != 0u && fade > 0.0 {
        var d = detail_sample(class_a, duv, ddx, ddy);
        if class_b != 0u && share_b > 0.0 {
            let second = detail_sample(class_b, duv, ddx, ddy);
            d = DetailSample(
                mix(d.albedo, second.albedo, share_b),
                mix(d.relief, second.relief, share_b),
            );
        }
        albedo = albedo * mix(vec3<f32>(1.0), d.albedo.rgb * 2.0, fade);
        ao = ao * mix(1.0, d.albedo.a, fade);
        nxy = nxy + (d.relief.xy * 2.0 - 1.0) * fade;
        rough = clamp(rough + (d.relief.z - 0.5) * fade, 0.04, 1.0);
        nxy = nxy * min(1.0, 0.95 / max(length(nxy), 1e-5));
    }
    let n0 = in.normal;
    let t = normalize(in.tangent.xyz - n0 * dot(n0, in.tangent.xyz) + vec3<f32>(1e-5, 0.0, 0.0));
    let bt = cross(n0, t) * select(-1.0, 1.0, in.tangent.w >= 0.0);
    let nt = vec3<f32>(nxy, sqrt(max(1.0 - dot(nxy, nxy), 0.0)));
    let n = normalize(t * nt.x + bt * nt.y + n0 * nt.z);
//#if high
    // Derivatives here, in uniform control flow (nothing above returns).
    let kernel = normal_kernel(dpdx(n), dpdy(n));
//#endif
    // Rain darkens what it soaks and leaves it glossy (cloth, leather and
    // wood most; metal already shines).
    // Metal is left alone (a rough metal given a tight highlight would glint
    // past the bloom threshold when the sun comes back), and a team colour
    // darkens by half as much so sides stay apart.
//#if high
    // The hem: dust, mud, snow and the river's wet on the lowest part.
    let hem = hem_wear(albedo, rough, in.world, in.hem, a.a, e.a);
    albedo = hem.rgb;
    rough = hem.a;
//#endif
    let dry = albedo;
    let soaked = soak_model(albedo, rough, drench(n) * (1.0 - e.a), a.a);
    albedo = soaked.rgb;
    rough = soaked.a;
    // Snow settles on helmets, shoulders and roofs, and not on metal.
    let dust = dusting(n, in.world.xz) * SNOW_ON_MODELS * (1.0 - e.a) * (1.0 - 0.75 * a.a);
    albedo = mix(albedo, SNOW_ALBEDO, dust);
    rough = mix(rough, 0.9, dust);
    let emitted = shine + beacon_light(in.team_color, beacon) * a.a;
//#if high
    let c = shade_material(albedo, n, in.world, rough, e.a, ao, emitted, kernel) + albedo * rim(n, in.world);
//#else
    let c = shade_material(albedo, n, in.world, rough, e.a, ao, emitted) + albedo * rim(n, in.world);
//#endif
    // The selection glows as brightly in rain as in the dry.
    return vec4<f32>(c + dry * in.highlight * HIGHLIGHT, 1.0);
}

//#if high
// ------------------------------------------------------------- soldier hem
//
// The lowest part of a soldier takes the ground he stands on (High and
// Ultra): dust where the ground is dry and trodden, mud where rain or the
// scar map's soak has made it soft, snow where it lies, and in a river the
// water's wet up to where it meets him (and a little more in a deep river),
// darker and glossy.
//
// The vertex stage finds where each vertex is over his feet (`hem_at`: the
// terrain's height or just under the water line, as `ground_at` stands him,
// and the water's depth), so the fragment stage reads no height or river
// texel to find that most of him is out of reach. A soldier lifted off the
// ground (onto a bridge deck or a wall) has none: the ground under him is
// not the ground he stands on.

// How far up the hem reaches, in tiles (a soldier is 0.95 tall).
const HEM_TOP: f32 = 0.28;
const HEM_DUST = vec3<f32>(0.58, 0.48, 0.34);
const HEM_MUD = vec3<f32>(0.2, 0.14, 0.09);
// How high the wet line stands over the water's own surface, in tiles: a
// soldier is stood just under the water line whatever the river's depth
// (`ground_at`), so the wet is the water's reach to his boots plus what the
// cloth wicks up, more in a deeper river.
const HEM_WET_BASE: f32 = 0.06;
const HEM_WET_WICK: f32 = 0.2;
// The `up` that has no hem (far above any).
const HEM_NONE: f32 = 99.0;

// The hem's numbers for a vertex at `world` of a soldier lifted `lift` off
// the ground: x the height over his feet (`HEM_NONE` when he is lifted), y
// the depth of the water at the vertex.
fn hem_at(world: vec3<f32>, lift: f32) -> vec2<f32> {
    let terrain = height_at(world.xz);
    let surface = water_surface(world.xz);
    // (A man down in a ditch has a `lift` below 0: his feet are there.)
    let up = world.y - max(terrain, surface - 0.05) - min(lift, 0.0);
    return vec2<f32>(select(up, HEM_NONE, lift > 0.001), max(surface - terrain, 0.0));
}

// `metal` (0 to 1) is how much of the surface is metal, which keeps more of
// what it was; `team` is how much of it takes the team colour, which keeps
// nearly all of it, so sides stay apart under mud and dust. `hem` is
// `hem_at`'s. Returns the albedo and the roughness.
fn hem_wear(albedo: vec3<f32>, rough: f32, world: vec3<f32>, hem: vec2<f32>, team: f32, metal: f32) -> vec4<f32> {
    let up = hem.x;
    let depth = hem.y;
    // The wet line, over his feet: where the water meets him, and the wick.
    let ford = select(0.0, HEM_WET_BASE + min(depth, 0.6) * HEM_WET_WICK, depth > 0.02);
    if up > max(HEM_TOP, ford + 0.08) {
        return vec4<f32>(albedo, rough);
    }
    let xz = world.xz;
    var a = albedo;
    var r = rough;
    let own = (1.0 - 0.6 * metal) * (1.0 - 0.8 * team);
    // What lies under the ground, as a ditch's sides do, is no hem.
    let near = smoothstep(HEM_TOP, 0.0, up) * smoothstep(-0.16, -0.06, up);
    let tile = vec2<i32>(xz);
    let scar = textureSampleLevel(scar_map, soft_sampler, xz / f32(textureDimensions(scar_map).x), 0.0);
    var churn = scar.b;
    if g.marks.z > 0.0 {
        churn = max(churn, textureSampleLevel(trample_map, rock_sampler, xz / MARKS_WINDOW, 0.0).x * marks_fade(xz));
    }
    let snow = snow_lying(look_byte(tile)) * (1.0 - smoothstep(0.0, 0.05, depth));
    let soft = clamp(g.misc.w * 0.9 + scar.a, 0.0, 1.0);
    let dry = 1.0 - soft;
    let ragged = 0.75 + 0.5 * vnoise(vec2<f32>(xz.x * 7.0 + world.y * 5.0, xz.y * 7.0));
    let dust = dry * (0.6 + 0.4 * churn) * (1.0 - snow) * pow(near, 0.6) * ragged * own;
    let mud = soft * (0.85 + 0.15 * churn) * (1.0 - snow) * pow(near, 0.6) * ragged * own * 1.3;
    let snowy = snow * smoothstep(0.55, 0.0, up / 0.5) * near * ragged * own * 0.75;
    a = mix(a, srgb_to_linear(HEM_DUST) * (0.5 + 0.5 * luma(a) * 3.0), clamp(dust, 0.0, 0.85));
    a = mix(a, srgb_to_linear(HEM_MUD), clamp(mud, 0.0, 0.92));
    a = mix(a, SNOW_ALBEDO, clamp(snowy, 0.0, 0.7));
    r = mix(r, max(r, 0.85), clamp(dust + snowy, 0.0, 1.0));
    // Standing in the river: wet to the water's height, darker and glossy,
    // with a ring of silt at the line.
    if ford > 0.0 {
        let wobble = (vnoise(vec2<f32>(world.x * 9.0 + g.misc.y * 0.6, world.z * 9.0)) - 0.5) * 0.04;
        let wet = smoothstep(ford + 0.03, ford - 0.03, up + wobble) * own;
        let line = smoothstep(ford - 0.05, ford, up + wobble) * smoothstep(ford + 0.07, ford, up + wobble) * own;
        a = a * mix(1.0, 0.55, wet);
        a = mix(a, srgb_to_linear(HEM_MUD) * 1.2, line * 0.4);
        r = mix(r, min(r, 0.22), wet * 0.8);
    }
    return vec4<f32>(a, r);
}

//#endif
// ---------------------------------------------------------------- contact shadows
//
// Under every soldier a soft dark patch on the ground, so feet sit in the
// grass rather than hover over it, whatever the light: the sun's shadow map
// is too coarse for a soldier's own feet and gone altogether under an
// overcast sky. One four-vertex strip per soldier, drawn after the soldiers.

// How far the patch reaches from the feet (tiles, at scale 1), and its
// darkest.
const CONTACT_RADIUS: f32 = 0.34;
const CONTACT_DARK: f32 = 0.7;

struct ContactIn {
    @builtin(vertex_index) index: u32,
    @location(0) pos: vec2<f32>,
    @location(1) lift: f32,
    @location(2) scale: f32,
};

struct ContactOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(perspective, centroid) uv: vec2<f32>,
    @location(1) @interpolate(flat) strength: f32,
};

@vertex
fn vs_contact(in: ContactIn) -> ContactOut {
    let corner = vec2<f32>(f32(in.index & 1u), f32((in.index >> 1u) & 1u)) * 2.0 - 1.0;
    let xz = in.pos + corner * CONTACT_RADIUS * in.scale;
    let world = vec3<f32>(xz.x, height_at(xz) + 0.015, xz.y);
    var out: ContactOut;
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    out.uv = corner;
    // Fainter the higher the soldier is lifted off the ground, into the air
    // with distance, and out of sight in the fog of war (all measured at
    // the soldier: the patch is too small for them to vary across it).
    let feet = vec3<f32>(in.pos.x, world.y, in.pos.y);
    let air = 1.0 - air_amount(feet, distance(feet, g.camera_pos.xyz));
    // Gone by where a man is drawn at the last level of detail (`g.wind.w`
    // tiles deep, 0 for never).
    var near = 1.0;
    if g.wind.w > 0.0 {
        near = 1.0 - smoothstep(0.7 * g.wind.w, g.wind.w, out.clip.w);
    }
    out.strength = CONTACT_DARK * near * air * seen_at(in.pos) / (1.0 + max(in.lift, 0.0) * 6.0);
    return out;
}

@fragment
fn fs_contact(in: ContactOut) -> @location(0) vec4<f32> {
    let d = dot(in.uv, in.uv);
    let soft = 1.0 - smoothstep(0.0, 1.0, d);
    return vec4<f32>(0.0, 0.0, 0.0, in.strength * soft);
}

// ---------------------------------------------------------------- sky
//
// One triangle over the screen at the far plane, drawn after everything else
// (the depth test keeps it off every pixel something covers, so it shades
// only the pixels it shows). Where nothing is drawn over it (the horizon in a low camera, the void past the map's
// edge) the sky shows: from the horizon colour up to the colour overhead,
// with a glow and a disc round the sun.

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vi: u32) -> SkyOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var out: SkyOut;
    out.ndc = uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    // At the far plane, so only what nothing was drawn over shows it.
    out.clip = vec4<f32>(out.ndc, 1.0, 1.0);
    return out;
}

// The sky's colour looking along `d`, with the sun's disc or without it
// (water mirrors the glow, not the disc: it glints instead).
fn sky_color(d: vec3<f32>, disc: bool) -> vec3<f32> {
    var c = mix(g.sky_horizon.rgb, g.sky_top.rgb, pow(clamp(d.y, 0.0, 1.0), 0.45));
    let s = max(dot(d, g.sun_dir.xyz), 0.0);
    c += g.sun_color.rgb * (pow(s, 12.0) * 0.25 + pow(s, 200.0) * 0.8);
    if disc {
        c += g.sun_color.rgb * smoothstep(0.9993, 0.9997, s) * 8.0;
    }
    return c;
}

// Stars: a sparse grid of points on the sky's sphere, each in its own cell
// at a random place with its own brightness, and a slow twinkle. `d` is a unit
// direction; the cells are about two thirds of a degree wide.
const STAR_SHARE = 0.03;

fn stars(d: vec3<f32>) -> f32 {
    let p = d * 90.0;
    let cell = floor(p);
    let h = hash2(cell.xy + cell.z * vec2<f32>(17.0, 29.0));
    if h > STAR_SHARE {
        return 0.0;
    }
    let off = vec3<f32>(
        hash2(cell.yz + 3.0 * cell.x),
        hash2(cell.zx + 5.0 * cell.y + 11.0),
        hash2(cell.xy + 7.0 * cell.z + 23.0),
    ) * 0.6 + 0.2;
    // The star sits on the sphere, not in its cell's box.
    let dist = length(p - normalize(cell + off) * 90.0);
    let twinkle = 0.75 + 0.25 * sin(g.misc.y * (1.5 + h * 30.0) + h * 600.0);
    return (1.0 - smoothstep(0.04, 0.22, dist)) * (0.35 + 0.65 * h / STAR_SHARE) * twinkle;
}

// Cloud banks: noise on a plane high over the camera (so the clouds shrink
// toward the horizon), drifting on a fixed breeze, lit from the sun's side with
// a darker underside, and thinning into the haze at the horizon.
// Returns the cloud's colour and its opacity.
fn sky_clouds(d: vec3<f32>, sun_side: f32) -> vec4<f32> {
    let cover = g.light_meta.w;
    let up = max(d.y, 0.02);
    let uv = d.xz / (up + 0.3) * 1.4 + WIND_DIR * g.misc.y * 0.012;
    let edge = mix(0.8, 0.22, cover);
    let thick = fbm(uv);
    let density = smoothstep(edge, edge + 0.22, thick)
        * smoothstep(0.02, 0.25, cover)
        * smoothstep(0.0, 0.06, d.y);
    // Lit at the edges and on the sun's side, dark where thick.
    let body = smoothstep(edge + 0.1, edge + 0.4, thick);
    let lit = 0.35 + 0.65 * sun_side;
    let colour = g.sky_horizon.rgb * (1.2 - 0.45 * body) + g.sun_color.rgb * 0.22 * lit * (1.0 - 0.5 * body);
    return vec4<f32>(colour, density * 0.92);
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let far = g.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let d = normalize(far.xyz / far.w - g.camera_pos.xyz);
    var c = sky_color(d, true);
    let sun_side = pow(max(dot(d, g.sun_dir.xyz), 0.0), 3.0);
    // Stars: above the horizon haze, not through cloud, and washed out by
    // the moon's glow round the disc.
    let night = g.light_meta.z;
    if night > 0.0 && d.y > 0.0 {
        let hidden = smoothstep(0.0, 0.06, d.y) * (1.0 - 0.9 * pow(max(dot(d, g.sun_dir.xyz), 0.0), 40.0));
        c += vec3<f32>(0.85, 0.9, 1.0) * stars(d) * night * hidden * 1.6;
    }
    if g.light_meta.w > 0.02 && d.y > 0.0 {
        let cl = sky_clouds(d, sun_side);
        c = mix(c, cl.rgb, cl.a);
    }
    return vec4<f32>(c, 1.0);
}
